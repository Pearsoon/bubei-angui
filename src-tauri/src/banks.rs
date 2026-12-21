use rusqlite::{params, Connection, Result};
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
pub struct Summary {
    pub id: i64,
    pub title: String,
    pub total: i64,
    pub done: i64,
    pub wrong: i64,
    pub favorites: i64,
    pub today: i64,
    pub correct: i64,
    pub resume: bool,
}

// The selected bank is always first. Each question contributes only once to its bank.
pub fn overview(db: &Connection) -> Result<Vec<Summary>> {
    let mut stmt = db.prepare(
        "WITH daily AS (
            SELECT question, count(*) AS today, sum(correct) AS right_today
            FROM attempts
            WHERE answered_at >= unixepoch('now','localtime','start of day','utc')
              AND answered_at < unixepoch('now','localtime','start of day','+1 day','utc')
            GROUP BY question
         )
         SELECT b.id,b.title,count(*),
                sum(EXISTS(SELECT 1 FROM attempts WHERE question=q.id)),
                sum(q.wrong),sum(q.favorite),
                coalesce(sum(h.today),0),coalesce(sum(h.right_today),0),
                EXISTS(SELECT 1 FROM rounds WHERE bank=b.id AND mode='ordered')
         FROM banks b JOIN questions q ON q.bank=b.id
         LEFT JOIN daily h ON h.question=q.id GROUP BY b.id
         ORDER BY b.id=(SELECT bank FROM selected) DESC,b.id DESC"
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Summary {
            id: r.get(0)?,
            title: r.get(1)?,
            total: r.get(2)?,
            done: r.get(3)?,
            wrong: r.get(4)?,
            favorites: r.get(5)?,
            today: r.get(6)?,
            correct: r.get(7)?,
            resume: r.get(8)?,
        })
    })?;
    rows.collect()
}

pub fn select(db: &Connection, bank: i64) -> Result<()> {
    db.execute("UPDATE selected SET bank=?1", [bank])?;
    Ok(())
}

fn bank_title(title: &str) -> Result<&str> {
    let title = title.trim();
    if !(1..=60).contains(&title.chars().count()) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(title)
}

pub fn rename(db: &Connection, bank: i64, title: &str, new_title: &str) -> Result<()> {
    if db.execute(
        "UPDATE banks SET title=?3 WHERE id=?1 AND title=?2",
        params![bank, title, bank_title(new_title)?],
    )? != 1
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(())
}

pub fn remove(db: &mut Connection, bank: i64, title: &str) -> Result<()> {
    let tx = db.transaction()?;
    tx.execute("DELETE FROM rounds WHERE bank=?1", [bank])?;
    tx.execute(
        "DELETE FROM attempts WHERE question IN (SELECT id FROM questions WHERE bank=?1)",
        [bank],
    )?;
    tx.execute("DELETE FROM questions WHERE bank=?1", [bank])?;
    if tx.execute(
        "DELETE FROM banks WHERE id=?1 AND title=?2",
        params![bank, title],
    )? != 1
    {
        return Err(rusqlite::Error::InvalidQuery);
    }
    tx.execute(
        "UPDATE selected SET bank=(SELECT max(id) FROM banks) WHERE bank IS NULL",
        [],
    )?;
    tx.commit()
}

#[derive(Deserialize)]
pub struct Question {
    pub kind: String,
    pub stem: String,
    pub choices: Vec<String>,
    pub answer: i64,
    pub explanation: String,
}

// Single-choice and true/false use the original zero-based index.
// Multiple-choice uses a bit set, so order never affects grading.
pub fn valid_choice(kind: &str, n: usize, value: i64) -> bool {
    if !(2..=8).contains(&n) {
        return false;
    }
    match kind {
        "多选题" => value > 0 && value < (1 << n),
        "判断题" => n == 2 && (0..2).contains(&value),
        "单选题" => (0..n as i64).contains(&value),
        _ => false,
    }
}

pub fn import(db: &mut Connection, title: &str, rows: &[Question]) -> Result<()> {
    let title = bank_title(title)?;
    if !(1..=10000).contains(&rows.len()) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let tx = db.transaction()?;
    tx.execute("INSERT INTO banks(title) VALUES(?1)", [title])?;
    let bank = tx.last_insert_rowid();
    {
        let mut stmt = tx.prepare(
            "INSERT INTO questions(bank,kind,stem,choices,answer,explanation)
                                  VALUES(?1,?2,?3,?4,?5,?6)",
        )?;
        for q in rows {
            if q.stem.trim().is_empty()
                || q.choices.iter().any(|s| s.trim().is_empty())
                || !valid_choice(&q.kind, q.choices.len(), q.answer)
                || q.kind == "多选题" && q.answer.count_ones() < 2
            {
                return Err(rusqlite::Error::InvalidQuery);
            }
            let choices =
                serde_json::to_string(&q.choices).map_err(|_| rusqlite::Error::InvalidQuery)?;
            stmt.execute(params![
                bank,
                q.kind,
                q.stem,
                choices,
                q.answer,
                q.explanation
            ])?;
        }
    }
    select(&tx, bank)?;
    tx.commit()
}
