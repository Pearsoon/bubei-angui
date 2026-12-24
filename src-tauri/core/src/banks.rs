use rusqlite::{params, Connection, Result};
use serde::Serialize;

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
    let mut stmt = db.prepare_cached(
        "WITH daily AS (
            SELECT q.bank, count(*) AS today, sum(a.correct) AS right_today
            FROM attempts a JOIN questions q ON q.id=a.question
            WHERE a.answered_at >= unixepoch('now','localtime','start of day','utc')
              AND a.answered_at < unixepoch('now','localtime','start of day','+1 day','utc')
            GROUP BY q.bank
         )
         SELECT b.id,b.title,s.total,s.done,s.wrong,s.favorites,
                coalesce(h.today,0),coalesce(h.right_today,0),
                EXISTS(SELECT 1 FROM round_progress WHERE bank=b.id AND mode='ordered')
         FROM banks b JOIN bank_stats s ON s.bank=b.id
         LEFT JOIN daily h ON h.bank=b.id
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

pub fn remove(db: &mut Connection, bank: i64, title: &str) -> Result<()> {
    let tx = db.transaction()?;
    // Reject a stale confirmation before deleting a potentially large history.
    tx.query_row("SELECT 1 FROM banks WHERE id=?1 AND title=?2", params![bank, title], |_| Ok(()))?;
    tx.execute("DELETE FROM rounds WHERE bank=?1", [bank])?;
    tx.execute(
        "DELETE FROM attempts WHERE question IN (SELECT id FROM questions WHERE bank=?1)",
        [bank],
    )?;
    tx.execute("DELETE FROM questions WHERE bank=?1", [bank])?;
    tx.execute("DELETE FROM banks WHERE id=?1", [bank])?;
    tx.execute(
        "UPDATE selected SET bank=(SELECT max(id) FROM banks) WHERE bank IS NULL",
        [],
    )?;
    tx.commit()
}

#[cfg(test)]
pub struct Question {
    pub kind: String,
    pub stem: String,
    pub choices: Vec<String>,
    pub answer: i64,
    pub explanation: String,
}

pub(crate) const MAX_QUESTIONS: usize = 10_000;

// A borrowed row can come from a validated draft without copying its strings.
pub(crate) struct Row<'a> {
    pub kind: &'a str,
    pub stem: &'a str,
    pub image: Option<&'a str>,
    pub choices: &'a [String],
    pub answer: i64,
    pub explanation: &'a str,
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

#[cfg(test)]
pub fn import(db: &mut Connection, title: &str, rows: &[Question]) -> Result<()> {
    insert(db, title, rows.iter().map(|q| Row {
        kind: &q.kind, stem: &q.stem, choices: &q.choices, answer: q.answer, explanation: &q.explanation, image: None,
    }))
}

pub(crate) fn insert<'a>(db: &mut Connection, title: &str, rows: impl Iterator<Item=Row<'a>>) -> Result<()> {
    let mut count = 0usize;
    let title = title.trim();
    if !(1..=60).contains(&title.chars().count()) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let tx = db.transaction()?;
    tx.execute("INSERT INTO banks(title) VALUES(?1)", [title])?;
    let bank = tx.last_insert_rowid();
    {
        let mut stmt = tx.prepare(
            "INSERT INTO questions(bank,kind,stem,choices,answer,explanation,image)
                                  VALUES(?1,?2,?3,?4,?5,?6,?7)",
        )?;
        let mut choices = Vec::new();
        for q in rows {
            count += 1;
            if count > MAX_QUESTIONS || q.stem.trim().is_empty()
                || q.choices.iter().any(|s| s.trim().is_empty())
                || !valid_choice(q.kind, q.choices.len(), q.answer)
                || q.kind == "多选题" && q.answer.count_ones() < 2
            {
                return Err(rusqlite::Error::InvalidQuery);
            }
            choices.clear();
            serde_json::to_writer(&mut choices, q.choices).map_err(|_| rusqlite::Error::InvalidQuery)?;
            stmt.execute(params![
                bank,
                q.kind,
                q.stem,
                std::str::from_utf8(&choices).map_err(|_| rusqlite::Error::InvalidQuery)?,
                q.answer,
                q.explanation,
                q.image
            ])?;
        }
    }
    if count == 0 { return Err(rusqlite::Error::InvalidQuery); }
    tx.execute(
        "INSERT INTO bank_stats(bank,total) VALUES(?1,?2)",
        params![bank, count as i64],
    )?;
    select(&tx, bank)?;
    tx.commit()
}
