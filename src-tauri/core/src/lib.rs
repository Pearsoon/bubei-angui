//! Offline study operations. The host owns scheduling, file selection and UI.
mod banks;
mod office;
pub mod recognition;
mod review;
mod study;

pub use banks::Summary;
pub use review::{Filter, Review};
pub use office::{read as read_source, Source, Opened, Word};
pub use rusqlite::{Error, Result};
pub use study::{Action, Card};

use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

pub struct Store {
    conn: Connection,
    sheet: Option<study::Sheet>,
    reading: Option<(i64, String, i64)>,
}
pub type Preferences = (bool, u32, u32, bool); // auto next, delay tenths, zoom percent, shuffle choices

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let mut db = Connection::open(path)?;
        study::migrate(&mut db)?;
        Ok(Self { conn: db, sheet: None, reading: None })
    }

    pub fn preferences(&self, value: Option<Preferences>) -> Result<Option<Preferences>> {
        if let Some((auto_next, delay, scale, shuffle_choices)) = value {
            self.conn.execute(
                "INSERT OR REPLACE INTO preferences VALUES(1,?1,?2,?3,?4)",
                params![auto_next, delay, scale, shuffle_choices],
            )?;
            return Ok(value);
        }
        self.conn.query_row(
            "SELECT auto_next,delay_tenths,scale,shuffle_choices FROM preferences WHERE singleton=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        ).optional()
    }

    pub fn overview(&self) -> Result<Vec<Summary>> {
        banks::overview(&self.conn)
    }

    pub fn select(&self, bank: i64) -> Result<()> {
        banks::select(&self.conn, bank)
    }

    pub fn remove(&mut self, bank: i64, title: &str) -> Result<()> {
        self.sheet = None;
        banks::remove(&mut self.conn, bank, title)?;
        self.reading = None;
        Ok(())
    }

    pub fn set_favorite(&self, bank: i64, mode: &str, id: i64, favorite: bool) -> Result<()> {
        if let Some((b, m, question)) = &self.reading {
            if (*b, m.as_str(), *question) != (bank, mode, id) || self.conn.execute(
                "UPDATE questions SET favorite=?3 WHERE bank=?1 AND id=?2",
                params![bank, id, favorite],
            )? != 1 {
                return Err(Error::InvalidQuery);
            }
            return Ok(());
        }
        study::set_favorite(&self.conn, bank, mode, id, favorite)
    }

    pub fn answer_sheet(&mut self, bank: i64, mode: &str) -> Result<Vec<u8>> {
        study::Sheet::read(&mut self.sheet, &self.conn, bank, mode)
    }

    pub fn practice(&mut self, bank: i64, mode: &str, action: Action) -> Result<Option<Card>> {
        let reset = matches!(action, Action::Open | Action::Finish { .. });
        let answer = matches!(action, Action::Answer { .. });
        let reading = matches!(action, Action::Read { .. });
        if self.reading.is_some() && (answer || matches!(action, Action::Finish { .. })) {
            return Err(Error::InvalidQuery);
        }
        let card = study::act(&mut self.conn, bank, mode, action)?;
        // Only publish changes after the SQLite transaction commits.
        self.reading = card.as_ref().filter(|_| reading).map(|c| (bank, mode.into(), c.id));
        if reset {
            self.sheet = None;
        } else if answer {
            if let (Some(sheet), Some(result)) = (&mut self.sheet, &card) {
                sheet.update(bank, mode, result);
            }
        }
        Ok(card)
    }
}

#[test]
fn invalid_settings_preserve_previous_values() -> Result<()> {
    let db = Store::open(":memory:")?;
    assert_eq!(db.preferences(None)?, None);
    db.preferences(Some((true, 0, 85, true)))?;
    assert!(db.preferences(Some((false, 31, 85, false))).is_err());
    assert_eq!(db.preferences(None)?, Some((true, 0, 85, true)));
    Ok(())
}

#[cfg(test)]
mod benchmarks;
