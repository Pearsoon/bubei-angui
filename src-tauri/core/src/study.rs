use rusqlite::{params, Connection, Error::InvalidQuery, Result, Transaction};
use serde::{Deserialize, Serialize};

pub fn migrate(db: &mut Connection) -> Result<()> {
    db.pragma_update(None, "foreign_keys", true)?;
    let tx = db.transaction()?;
    let migrations = [
        include_str!("init.sql"), include_str!("v2.sql"), include_str!("v3.sql"),
        include_str!("v4.sql"), include_str!("v5.sql"), include_str!("v6.sql"),
        include_str!("v7.sql"), include_str!("v8.sql"),
    ];
    let version = tx.query_row("PRAGMA user_version", [], |r| r.get::<_, usize>(0))?;
    for sql in migrations.get(version..).ok_or(InvalidQuery)? {
        tx.execute_batch(sql)?;
    }
    tx.commit()
}

#[derive(Serialize, Debug)]
pub struct Card {
    pub id: i64,
    pub position: i64,
    pub total: i64,
    kind: String,
    // Answering updates the displayed card in place. Only open/jump need the text.
    #[serde(skip_serializing_if = "Option::is_none")]
    stem: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    choices: Option<String>,
    favorite: bool,
    choice: Option<i64>,
    answer: Option<i64>,
    explanation: Option<String>,
    correct: Option<i64>,
    answered: i64,
    pending: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resume: Option<i64>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    Open,
    Answer { id: i64, choice: i64 },
    Jump { id: i64, position: i64 },
    Read { id: i64, position: Option<i64> },
    Finish { id: i64 },
}

pub fn set_favorite(db: &Connection, bank: i64, mode: &str, id: i64, favorite: bool) -> Result<()> {
    let changed = db.execute(
        "UPDATE questions SET favorite=?4 WHERE bank=?1 AND id=?3 AND EXISTS (
             SELECT 1 FROM rounds WHERE bank=?1 AND mode=?2 AND active=1 AND question=?3
         )",
        params![bank, mode, id, favorite],
    )?;
    if changed != 1 {
        return Err(InvalidQuery);
    }
    Ok(())
}

// One byte per position: questionKinds index << 2 | (0 pending, 1 right, 2 wrong).
pub fn answer_sheet(db: &Connection, bank: i64, mode: &str) -> Result<Vec<u8>> {
    let tx = db.unchecked_transaction()?;
    // Contiguous IDs: scan the rowid range directly. The bank_question index
    // would still require a table lookup per kind. Overlay only visited scores.
    let mut kinds = tx.prepare_cached(
        "SELECT CASE q.kind WHEN '单选题' THEN 0 WHEN '多选题' THEN 4 WHEN '判断题' THEN 8 END
         FROM round_progress s JOIN questions q NOT INDEXED ON q.id BETWEEN s.first_id AND s.first_id+(s.total-1)
         WHERE s.bank=?1 AND s.mode=?2 AND s.first_id IS NOT NULL AND q.bank=s.bank
         ORDER BY q.id",
    )?;
    let mut states = kinds.query_map(params![bank, mode], |r| r.get::<_, u8>(0))?
        .collect::<Result<Vec<_>>>()?;
    if states.is_empty() {
        // Legacy rounds, random and review modes keep their exact saved order.
        let mut stmt = tx.prepare_cached(
            "SELECT CASE q.kind WHEN '单选题' THEN 0 WHEN '多选题' THEN 4 WHEN '判断题' THEN 8 END
                  + CASE WHEN r.choice IS NULL THEN 0 WHEN r.choice=q.answer THEN 1 ELSE 2 END
             FROM rounds r JOIN questions q ON r.question=q.id
             WHERE r.bank=?1 AND r.mode=?2 ORDER BY r.position",
        )?;
        let rows = stmt.query_map(params![bank, mode], |r| r.get(0))?;
        return rows.collect();
    }
    let mut scores = tx.prepare_cached(
        "SELECT r.position,CASE WHEN r.choice=q.answer THEN 1 ELSE 2 END
         FROM rounds r JOIN questions q ON r.question=q.id
         WHERE r.bank=?1 AND r.mode=?2 AND r.choice IS NOT NULL",
    )?;
    let mut rows = scores.query(params![bank, mode])?;
    while let Some(row) = rows.next()? {
        let index = row.get::<_, usize>(0)?.checked_sub(1).ok_or(InvalidQuery)?;
        *states.get_mut(index).ok_or(InvalidQuery)? |= row.get::<_, u8>(1)?;
    }
    Ok(states)
}

// Only retain the last requested sheet, never a second copy of question text.
pub(crate) struct Sheet {
    bank: i64,
    mode: String,
    version: i64,
    states: Vec<u8>,
}

impl Sheet {
    pub fn read(cache: &mut Option<Self>, db: &Connection, bank: i64, mode: &str) -> Result<Vec<u8>> {
        // Other app instances can write the same SQLite file.
        let version = db.prepare_cached("PRAGMA data_version")?.query_row([], |r| r.get::<_, i64>(0))?;
        if let Some(s) = cache {
            if s.bank == bank && s.mode == mode && s.version == version {
                return Ok(s.states.clone());
            }
        }
        let states = answer_sheet(db, bank, mode)?;
        *cache = Some(Self { bank, mode: mode.into(), version, states: states.clone() });
        Ok(states)
    }

    pub fn update(&mut self, bank: i64, mode: &str, card: &Card) {
        if self.bank == bank && self.mode == mode {
            if let Some(state) = self.states.get_mut((card.position - 1) as usize) {
                *state = (*state & !3) | if card.choice == card.answer { 1 } else { 2 };
            }
        }
    }
}

fn current(db: &Connection, bank: i64, mode: &str, include_text: bool) -> Result<Card> {
    let mut card = db.prepare_cached(
        "SELECT q.id,r.position,s.total,
                CASE WHEN ?3 THEN q.stem END,CASE WHEN ?3 THEN q.choices END,q.favorite,r.choice,
                CASE WHEN r.choice IS NOT NULL THEN q.answer END,
                CASE WHEN r.choice IS NOT NULL THEN q.explanation END,
                CASE WHEN s.answered=s.total THEN s.correct END,
                q.kind,s.answered,CASE WHEN ?3 THEN q.image END
         FROM rounds r JOIN questions q ON q.id=r.question
         JOIN round_progress s ON s.bank=r.bank AND s.mode=r.mode
         WHERE r.mode=?1 AND r.bank=?2 AND r.active=1",
    )?.query_row(
        params![mode, bank, include_text],
        |r| {
            Ok(Card {
                id: r.get(0)?,
                position: r.get(1)?,
                total: r.get(2)?,
                stem: r.get(3)?,
                choices: r.get(4)?,
                favorite: r.get(5)?,
                choice: r.get(6)?,
                answer: r.get(7)?,
                explanation: r.get(8)?,
                correct: r.get(9)?,
                kind: r.get(10)?,
                answered: r.get(11)?,
                image: r.get(12)?,
                pending: None,
                resume: None,
            })
        },
    )?;
    card.pending = next_pending(db, bank, mode, &card)?;
    Ok(card)
}

// Opening the tab previews the active question without replacing a saved bookmark.
fn read(tx: &Transaction<'_>, bank: i64, mode: &str, id: i64, position: Option<i64>) -> Result<Card> {
    let mut card = tx.prepare_cached(
        "SELECT q.id,coalesce(?4,a.position),s.total,q.kind,q.stem,q.image,q.choices,
                q.favorite,q.answer,q.explanation
         FROM rounds a JOIN round_progress s USING(bank,mode)
         LEFT JOIN rounds r ON r.bank=a.bank AND r.mode=a.mode AND r.position=?4
         JOIN questions q ON q.bank=a.bank AND q.id=CASE WHEN ?4 IS NULL THEN a.question
             ELSE coalesce(s.first_id+(?4-1),r.question) END
         WHERE a.bank=?1 AND a.mode=?2 AND a.active=1 AND a.question=?3
           AND (?4 IS NULL OR ?4 BETWEEN 1 AND s.total)",
    )?.query_row(params![bank, mode, id, position], |r| Ok(Card {
        id: r.get(0)?, position: r.get(1)?, total: r.get(2)?, kind: r.get(3)?,
        stem: r.get(4)?, image: r.get(5)?, choices: r.get(6)?, favorite: r.get(7)?,
        answer: r.get(8)?, explanation: r.get(9)?, choice: None, correct: None,
        answered: 0, pending: None, resume: None,
    }))?;
    if position.is_some() {
        tx.prepare_cached(
            "INSERT INTO reading(bank,mode,question) VALUES(?1,?2,?3)
             ON CONFLICT(bank,mode) DO UPDATE SET question=excluded.question",
        )?.execute(params![bank, mode, card.id])?;
    } else {
        card.resume = tx.prepare_cached(
            "SELECT (SELECT CASE WHEN s.first_id IS NOT NULL THEN b.question-s.first_id+1
                    ELSE (SELECT position FROM rounds WHERE bank=?1 AND mode=?2 AND question=b.question) END
             FROM reading b JOIN round_progress s USING(bank,mode)
             WHERE b.bank=?1 AND b.mode=?2 AND b.question<>?3)",
        )?.query_row(params![bank, mode, id], |r| r.get(0))?;
    }
    Ok(card)
}

fn next_pending(db: &Connection, bank: i64, mode: &str, card: &Card) -> Result<Option<i64>> {
    if card.choice.is_none() { return Ok(Some(card.position)); }
    if card.answered == card.total { return Ok(None); }
    let mut pos = card.position + 1;
    // Only scan the consecutive answered run. A missing row is also unanswered.
    let mut stmt = db.prepare_cached(
        "SELECT position,choice IS NOT NULL FROM rounds
         WHERE bank=?1 AND mode=?2 AND position>=?3 ORDER BY position",
    )?;
    for _ in 0..2 {
        if pos > card.total { pos = 1; }
        let mut rows = stmt.query(params![bank, mode, pos])?;
        while let Some(row) = rows.next()? {
            if row.get::<_, i64>(0)? != pos || !row.get::<_, bool>(1)? { break; }
            pos += 1;
        }
        if pos <= card.total { break; }
    }
    Ok(Some(pos))
}

fn clear_round(tx: &Transaction<'_>, bank: i64, mode: &str) -> Result<()> {
    tx.execute("DELETE FROM rounds WHERE bank=?1 AND mode=?2", params![bank, mode])?;
    tx.execute("DELETE FROM round_progress WHERE bank=?1 AND mode=?2", params![bank, mode])?;
    Ok(())
}

fn open_round(tx: &Transaction<'_>, bank: i64, mode: &str) -> Result<bool> {
    let (filter, order) = match mode {
        "ordered" => ("1", "id"),
        "random" => ("1", "random()"),
        "wrong" => ("wrong", "id"),
        "favorites" => ("favorite", "id"),
        _ => return Err(InvalidQuery),
    };
    // Only ordered practice resumes; review modes snapshot the current list.
    if mode == "ordered" && tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM round_progress WHERE bank=?1 AND mode=?2)",
        params![bank, mode],
        |row| row.get::<_, bool>(0),
    )? {
        return Ok(true);
    }
    clear_round(tx, bank, mode)?;
    // Imported banks are immutable and normally occupy one contiguous id range.
    // Keep the original snapshot path for older banks with gaps.
    if mode == "ordered" && tx.execute(
        "INSERT INTO round_progress(bank,mode,total,first_id)
         SELECT bank,?2,total,lo FROM (
           SELECT bank,total,
             (SELECT min(id) FROM questions WHERE bank=?1) lo,
             (SELECT max(id) FROM questions WHERE bank=?1) hi
           FROM bank_stats WHERE bank=?1
         ) WHERE hi-lo+1=total",
        params![bank, mode],
    )? == 1 {
        tx.execute(
            "INSERT INTO rounds(bank,mode,position,question,active)
             SELECT bank,mode,1,first_id,1 FROM round_progress WHERE bank=?1 AND mode=?2",
            params![bank, mode],
        )?;
        return Ok(true);
    }
    open_snapshot(tx, bank, mode, filter, order)
}

// The SQL fragments are fixed by open_round, never taken from user input.
fn open_snapshot(tx: &Transaction<'_>, bank: i64, mode: &str, filter: &str, order: &str) -> Result<bool> {
    let total = tx.execute(
        &format!(
            "INSERT INTO rounds(bank,mode,position,question,active)
             SELECT ?1,?2,n,id,n=1 FROM (
                 SELECT id,row_number() OVER(ORDER BY {order}) n FROM questions
                 WHERE bank=?1 AND {filter}
             )"
        ),
        params![bank, mode],
    )?;
    if total == 0 {
        return Ok(false);
    }
    tx.execute(
        "INSERT INTO round_progress(bank,mode,total) VALUES(?1,?2,?3)",
        params![bank, mode, total],
    )?;
    Ok(true)
}

fn record_answer(tx: &Transaction<'_>, bank: i64, mode: &str, id: i64, choice: i64) -> Result<()> {
    let answer: i64 = tx.prepare_cached(
        "SELECT q.kind,json_array_length(q.choices),q.answer
         FROM rounds r JOIN questions q ON q.id=r.question
         WHERE r.bank=?1 AND r.mode=?2 AND r.active=1 AND r.question=?3 AND r.choice IS NULL",
    )?.query_row(params![bank, mode, id], |row| {
        let kind = row.get_ref(0)?.as_str().map_err(|_| InvalidQuery)?;
        if !crate::banks::valid_choice(kind, row.get(1)?, choice) { return Err(InvalidQuery); }
        row.get(2)
    })?;
    let correct = answer == choice;
    tx.prepare_cached("INSERT INTO attempts(question,choice,correct) VALUES(?1,?2,?3)")?
        .execute(params![id, choice, correct])?;
    tx.prepare_cached("UPDATE questions SET wrong=?2 WHERE id=?1 AND wrong<>?2")?
        .execute(params![id, !correct])?;
    tx.prepare_cached("UPDATE rounds SET choice=?3 WHERE bank=?1 AND mode=?2 AND active=1")?
        .execute(params![bank, mode, choice])?;
    tx.prepare_cached(
        "UPDATE round_progress SET answered=answered+1, correct=correct+?3
         WHERE bank=?1 AND mode=?2",
    )?.execute(params![bank, mode, correct])?;
    Ok(())
}

fn jump(tx: &Transaction<'_>, bank: i64, mode: &str, id: i64, position: i64) -> Result<()> {
    let cleared = tx.prepare_cached(
        "UPDATE rounds SET active=0 WHERE bank=?1 AND mode=?2 AND active=1 AND question=?3",
    )?.execute(params![bank, mode, id])?;
    if cleared != 1 {
        return Err(InvalidQuery);
    }
    let moved = tx.prepare_cached(
        "UPDATE rounds SET active=1 WHERE bank=?1 AND mode=?2 AND position=?3",
    )?.execute(params![bank, mode, position])?;
    if moved == 0 && tx.prepare_cached(
        "INSERT INTO rounds(bank,mode,position,question,active)
         SELECT bank,mode,?3,first_id+(?3-1),1 FROM round_progress
         WHERE bank=?1 AND mode=?2 AND first_id IS NOT NULL AND ?3 BETWEEN 1 AND total",
    )?.execute(params![bank, mode, position])? != 1 {
        return Err(InvalidQuery);
    }
    Ok(())
}

pub fn act(db: &mut Connection, bank: i64, mode: &str, action: Action) -> Result<Option<Card>> {
    let tx = db.transaction()?;
    let include_text = !matches!(action, Action::Answer { .. });
    match action {
        Action::Open => {
            if !open_round(&tx, bank, mode)? {
                tx.commit()?;
                return Ok(None);
            }
        }
        Action::Answer { id, choice } => record_answer(&tx, bank, mode, id, choice)?,
        Action::Jump { id, position } => jump(&tx, bank, mode, id, position)?,
        Action::Read { id, position } => {
            let card = read(&tx, bank, mode, id, position)?;
            tx.commit()?;
            return Ok(Some(card));
        }
        Action::Finish { id } => {
            let complete: bool = tx.query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM rounds r JOIN round_progress s USING(bank,mode)
                    WHERE r.bank=?1 AND r.mode=?2 AND r.active=1 AND r.question=?3
                      AND r.choice IS NOT NULL AND s.answered=s.total
                 )",
                params![bank, mode, id],
                |row| row.get(0),
            )?;
            if !complete {
                return Err(InvalidQuery);
            }
            clear_round(&tx, bank, mode)?;
            tx.commit()?;
            return Ok(None);
        }
    }
    let card = current(&tx, bank, mode, include_text)?;
    tx.commit()?;
    Ok(Some(card))
}

#[cfg(test)]
mod tests;
