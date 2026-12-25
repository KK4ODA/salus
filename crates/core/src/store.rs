//! The encrypted database.

use crate::{
    fault::{Fault, Result},
    keys::{hex, Key},
    updates,
};
use rusqlite::{params, Connection, OptionalExtension, ToSql};
use std::path::Path;
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use zeroize::Zeroizing;

pub const SCHEMA: i64 = 3;

/// What turns version 1 into 2, and so on. A new archive takes every step too, so
/// that old and new ones cannot differ.
const STEPS: &[&str] = &[include_str!("schema-2.sql"), include_str!("schema-3.sql")];

pub fn now() -> String {
    let now = OffsetDateTime::now_utc();
    let now = now.replace_nanosecond(0).expect("0 is a valid nanosecond");
    now.format(&Rfc3339).expect("a time can be written")
}

fn connect(path: &Path, key: &Key) -> Result<Connection> {
    let db = Connection::open(path)?;
    // SQLCipher otherwise writes its own error lines to the console.
    db.execute_batch("PRAGMA cipher_log_level = NONE;")?;
    let statement = Zeroizing::new(format!(
        "PRAGMA key = \"x'{}'\";",
        *Zeroizing::new(hex(&key[..]))
    ));
    db.execute_batch(&statement)?;
    // Working tables stay in memory, and deleted text is overwritten.
    db.execute_batch(
        "PRAGMA temp_store = MEMORY;
         PRAGMA secure_delete = ON;
         PRAGMA foreign_keys = ON;
         PRAGMA synchronous = FULL;",
    )?;
    Ok(db)
}

pub fn create(path: &Path, key: &Key) -> Result<Connection> {
    let db = connect(path, key)?;
    db.execute_batch(include_str!("schema.sql"))?;
    db.pragma_update(None, "user_version", 1)?;
    upgrade(&db, 1)?;
    Ok(db)
}

/// All steps or none, so that a crash leaves an archive that opens.
fn upgrade(db: &Connection, version: i64) -> Result<()> {
    let change = db.unchecked_transaction()?;
    for step in &STEPS[version as usize - 1..] {
        change.execute_batch(step)?;
    }
    if version < 2 {
        updates::expect_all(&change)?;
    }
    change.pragma_update(None, "user_version", SCHEMA)?;
    Ok(change.commit()?)
}

pub fn open(path: &Path, key: &Key) -> Result<Connection> {
    if !path.exists() {
        return Err(Fault::DatabaseDamaged);
    }
    let db = connect(path, key)?;
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    match version {
        SCHEMA => Ok(db),
        1..SCHEMA => {
            upgrade(&db, version)?;
            Ok(db)
        }
        v if v > SCHEMA => Err(Fault::Newer),
        _ => Err(Fault::DatabaseDamaged),
    }
}

/// Reads every page and every original. Returns the number of documents.
pub fn check(db: &Connection) -> Result<i64> {
    let sound = |pragma: &str, fine: &str| -> Result<bool> {
        let mut query = db.prepare(pragma)?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            if row.get::<_, String>(0)? != fine {
                return Ok(false);
            }
        }
        Ok(true)
    };
    if !sound("PRAGMA cipher_integrity_check", "")? || !sound("PRAGMA integrity_check", "ok")? {
        return Err(Fault::DatabaseDamaged);
    }
    let mut query = db.prepare(
        "SELECT d.sha256, o.content FROM document d LEFT JOIN original o ON o.document_id = d.id",
    )?;
    let mut rows = query.query([])?;
    let mut count = 0;
    while let Some(row) = rows.next()? {
        let content = row.get_ref(1)?.as_blob_or_null().ok().flatten();
        if content.map(fingerprint) != Some(row.get(0)?) {
            return Err(Fault::DatabaseDamaged);
        }
        count += 1;
    }
    Ok(count)
}

pub fn fingerprint(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(bytes))
}

pub fn setting(db: &Connection, name: &str) -> Result<Option<String>> {
    Ok(db
        .query_row("SELECT value FROM setting WHERE name = ?1", [name], |r| {
            r.get(0)
        })
        .optional()?)
}

pub fn set(db: &Connection, name: &str, value: impl ToSql) -> Result<()> {
    db.execute(
        "INSERT INTO setting (name, value) VALUES (?1, ?2)
         ON CONFLICT (name) DO UPDATE SET value = excluded.value",
        params![name, value],
    )?;
    Ok(())
}

pub fn unset(db: &Connection, name: &str) -> Result<()> {
    db.execute("DELETE FROM setting WHERE name = ?1", [name])?;
    Ok(())
}

/// Records that something happened. `code` is one of a few fixed words.
pub fn note_event(db: &Connection, code: &'static str) -> Result<()> {
    db.execute(
        "INSERT INTO event (at, code) VALUES (?1, ?2)",
        params![now(), code],
    )?;
    db.execute(
        "DELETE FROM event WHERE id <= (SELECT max(id) FROM event) - 500",
        [],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zeroize::Zeroizing;

    #[test]
    fn brings_an_archive_of_the_first_version_along() {
        let folder = tempfile::tempdir().unwrap();
        let (path, key) = (folder.path().join("records.db"), Zeroizing::new([7; 32]));
        let old = connect(&path, &key).unwrap();
        old.execute_batch(include_str!("schema.sql")).unwrap();
        old.pragma_update(None, "user_version", 1).unwrap();
        old.execute_batch(
            "INSERT INTO person (id, name, organization, is_pcp, source, added_at, changed_at) VALUES (1, 'Dr. Example', 'Sample Clinic', 0, 'you', '', '');
             INSERT INTO visit (id, date, person_id, reason, note, added_at) VALUES (1, '2026-11-19', 1, 'Check-up', 'Mine', '');",
        )
        .unwrap();
        drop(old);
        for _ in 0..2 {
            let db = open(&path, &key).unwrap();
            let version: i64 = db
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            let visit = &crate::people::visits(&db).unwrap()[0];
            assert_eq!(
                (version, visit.reason.as_str(), visit.state.as_str()),
                (SCHEMA, "Check-up", "")
            );
        }
        let db = open(&path, &key).unwrap();
        db.pragma_update(None, "user_version", SCHEMA + 1).unwrap();
        drop(db);
        assert_eq!(open(&path, &key).err(), Some(Fault::Newer));
    }
}
