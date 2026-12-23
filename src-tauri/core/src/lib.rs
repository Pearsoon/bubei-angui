//! Offline study operations. The host owns scheduling, file selection and UI.
mod banks;
mod office;
pub mod recognition;
mod review;
mod study;

pub use banks::{Question, Summary};
pub use review::{Filter, Review};
pub use office::{read as read_source, Source, Opened, Word};
pub use recognition::{detect_header, Header};
pub use rusqlite::{Error, Result};
pub use study::{Action, Card};

use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

pub struct Store(Connection);
pub type Preferences = (bool, u32, u32); // auto next, tenths of a second, zoom percent

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let mut db = Connection::open(path)?;
        study::migrate(&mut db)?;
        Ok(Self(db))
    }

    pub fn preferences(&self, value: Option<Preferences>) -> Result<Option<Preferences>> {
        if let Some((auto_next, delay, scale)) = value {
            self.0.execute(
                "INSERT OR REPLACE INTO preferences VALUES(1,?1,?2,?3)",
                params![auto_next, delay, scale],
            )?;
            return Ok(value);
        }
        self.0.query_row(
            "SELECT auto_next,delay_tenths,scale FROM preferences WHERE singleton=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        ).optional()
    }

    pub fn overview(&self) -> Result<Vec<Summary>> {
        banks::overview(&self.0)
    }

    pub fn titles(&self) -> Result<Vec<String>> {
        banks::titles(&self.0)
    }

    pub fn import(&mut self, title: &str, rows: &[Question]) -> Result<()> {
        banks::import(&mut self.0, title, rows)
    }

    pub fn select(&self, bank: i64) -> Result<()> {
        banks::select(&self.0, bank)
    }

    pub fn remove(&mut self, bank: i64, title: &str) -> Result<()> {
        banks::remove(&mut self.0, bank, title)
    }

    pub fn set_favorite(&self, bank: i64, mode: &str, id: i64, favorite: bool) -> Result<()> {
        study::set_favorite(&self.0, bank, mode, id, favorite)
    }

    pub fn answer_sheet(&self, bank: i64, mode: &str) -> Result<Vec<u8>> {
        study::answer_sheet(&self.0, bank, mode)
    }

    pub fn practice(&mut self, bank: i64, mode: &str, action: Action) -> Result<Option<Card>> {
        study::act(&mut self.0, bank, mode, action)
    }
}

#[test]
fn invalid_settings_preserve_previous_values() -> Result<()> {
    let db = Store::open(":memory:")?;
    assert_eq!(db.preferences(None)?, None);
    db.preferences(Some((true, 0, 85)))?;
    assert!(db.preferences(Some((false, 31, 85))).is_err());
    assert_eq!(db.preferences(None)?, Some((true, 0, 85)));
    Ok(())
}

#[cfg(test)]
mod benchmarks;
