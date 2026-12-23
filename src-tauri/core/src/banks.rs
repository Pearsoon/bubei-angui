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

pub fn titles(db: &Connection) -> Result<Vec<String>> {
    let mut stmt = db.prepare("SELECT title FROM banks")?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect()
}

pub fn select(db: &Connection, bank: i64) -> Result<()> {
    db.execute("UPDATE selected SET bank=?1", [bank])?;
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

pub(crate) const MAX_QUESTIONS: usize = 10_000;

#[derive(Default)]
pub struct ImportBatch {
    title: String,
    rows: Vec<Question>,
}

impl ImportBatch {
    pub fn push(
        &mut self, title: &str, rows: Vec<Question>, offset: usize, complete: bool,
    ) -> std::result::Result<Option<Vec<Question>>, &'static str> {
        if offset == 0 {
            self.rows.clear();
            self.title.clear();
            self.title.push_str(title);
        }
        if self.rows.len() != offset || self.title != title || !(1..=1024).contains(&rows.len())
            || offset + rows.len() > MAX_QUESTIONS
        {
            *self = Self::default();
            return Err("题目数量异常，请拆分后导入");
        }
        if offset == 0 {
            self.rows = rows;
        } else {
            self.rows.extend(rows);
        }
        Ok(complete.then(|| std::mem::take(&mut self.rows)))
    }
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
    let title = title.trim();
    if !(1..=60).contains(&title.chars().count()) || !(1..=MAX_QUESTIONS).contains(&rows.len()) {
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
    tx.execute(
        "INSERT INTO bank_stats(bank,total) VALUES(?1,?2)",
        params![bank, rows.len() as i64],
    )?;
    select(&tx, bank)?;
    tx.commit()
}
