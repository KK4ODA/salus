//! The encrypted database. Every answer is kept, and every changed value too.

use crate::{
    endpoint::{Endpoint, Window},
    extract::{Reading, Series},
};
use rusqlite::{params, Connection, OptionalExtension, Result};
use sha2::{Digest, Sha256};
use std::path::Path;
use zeroize::Zeroizing;

pub struct Store {
    db: Connection,
}

impl Store {
    pub fn open(path: &Path, key: &[u8; 32]) -> Result<Self> {
        let db = Connection::open(path)?;
        let hex: Zeroizing<String> =
            Zeroizing::new(key.iter().map(|b| format!("{b:02x}")).collect());
        let pragma = Zeroizing::new(format!("PRAGMA key = \"x'{}'\";", hex.as_str()));
        db.execute_batch(&pragma)?;
        db.execute_batch(
            "PRAGMA temp_store = MEMORY;
             PRAGMA journal_mode = WAL;
             CREATE TABLE IF NOT EXISTS answer (
               id INTEGER PRIMARY KEY,
               endpoint TEXT NOT NULL, day_from TEXT NOT NULL, day_to TEXT NOT NULL,
               sha256 BLOB NOT NULL, body BLOB NOT NULL, fetched_at INTEGER NOT NULL,
               UNIQUE (endpoint, day_from, day_to, sha256)) STRICT;
             CREATE TABLE IF NOT EXISTS reading (
               day TEXT NOT NULL, metric TEXT NOT NULL, value REAL NOT NULL, unit TEXT NOT NULL,
               answer_id INTEGER NOT NULL REFERENCES answer(id),
               PRIMARY KEY (day, metric)) STRICT;
             CREATE TABLE IF NOT EXISTS reading_before (
               day TEXT NOT NULL, metric TEXT NOT NULL, value REAL NOT NULL,
               answer_id INTEGER NOT NULL REFERENCES answer(id)) STRICT;
             CREATE TABLE IF NOT EXISTS heart_rate (
               day TEXT PRIMARY KEY, points INTEGER NOT NULL, packed BLOB NOT NULL,
               answer_id INTEGER NOT NULL REFERENCES answer(id)) STRICT;
             CREATE TABLE IF NOT EXISTS finished (
               endpoint TEXT NOT NULL, day_from TEXT NOT NULL, day_to TEXT NOT NULL,
               PRIMARY KEY (endpoint, day_from, day_to)) STRICT;",
        )?;
        Ok(Store { db })
    }

    pub fn is_finished(&self, e: Endpoint, w: Window) -> Result<bool> {
        self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM finished WHERE endpoint=?1 AND day_from=?2 AND day_to=?3)",
            params![e.name(), w.from.to_string(), w.to.to_string()],
            |r| r.get(0),
        )
    }

    /// Saves one answer with everything read from it, or nothing at all.
    #[allow(clippy::too_many_arguments)]
    pub fn save(
        &mut self,
        e: Endpoint,
        w: Window,
        body: &[u8],
        fetched_at: i64,
        readings: &[Reading],
        series: Option<&Series>,
        finished: bool,
    ) -> Result<()> {
        let (from, to) = (w.from.to_string(), w.to.to_string());
        let sha = Sha256::digest(body).to_vec();
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO answer (endpoint, day_from, day_to, sha256, body, fetched_at)
             VALUES (?1,?2,?3,?4,?5,?6)",
            params![e.name(), from, to, sha, body, fetched_at],
        )?;
        let answer: i64 = tx.query_row(
            "SELECT id FROM answer WHERE endpoint=?1 AND day_from=?2 AND day_to=?3 AND sha256=?4",
            params![e.name(), from, to, sha],
            |r| r.get(0),
        )?;
        for r in readings {
            let old: Option<f64> = tx
                .query_row(
                    "SELECT value FROM reading WHERE day=?1 AND metric=?2",
                    params![r.day, r.metric],
                    |row| row.get(0),
                )
                .optional()?;
            if old == Some(r.value) {
                continue;
            }
            if old.is_some() {
                tx.execute(
                    "INSERT INTO reading_before SELECT day, metric, value, answer_id
                     FROM reading WHERE day=?1 AND metric=?2",
                    params![r.day, r.metric],
                )?;
            }
            tx.execute(
                "INSERT OR REPLACE INTO reading VALUES (?1,?2,?3,?4,?5)",
                params![r.day, r.metric, r.value, r.unit, answer],
            )?;
        }
        if let Some(s) = series {
            let packed: Vec<u8> = s
                .points
                .iter()
                .flat_map(|&(at, bpm)| at.to_le_bytes().into_iter().chain([bpm]))
                .collect();
            tx.execute(
                "INSERT OR REPLACE INTO heart_rate VALUES (?1,?2,?3,?4)",
                params![s.day, s.points.len() as i64, packed, answer],
            )?;
        }
        if finished {
            tx.execute(
                "INSERT OR IGNORE INTO finished VALUES (?1,?2,?3)",
                params![e.name(), from, to],
            )?;
        }
        tx.commit()
    }

    pub fn db(&self) -> &Connection {
        &self.db
    }
}
