//! Measurements from Garmin. They come from the export of the whole account, or
//! day by day from the connector, and end up in the same tables.

pub mod export;
mod read;
pub mod sync;

use crate::{
    fault::{Fault, Result},
    store::{setting, unset},
};
use flate2::{write::DeflateEncoder, Compression};
use read::Found;
use rusqlite::{params, Connection, OptionalExtension};
use salus_link::Kind;
use serde::Serialize;
use serde_json::{json, Value};
use std::io::Write;

const MAKER: &str = "garmin";

/// Every measurement for a day, with the unit in which Salus keeps it.
pub const METRICS: &[(&str, &str)] = &[
    ("resting_heart", "beats per minute"),
    ("lowest_heart", "beats per minute"),
    ("highest_heart", "beats per minute"),
    ("hrv", "ms"),
    ("stress", "0 to 100"),
    ("battery_high", "0 to 100"),
    ("battery_low", "0 to 100"),
    ("sleep", "hours"),
    ("sleep_score", "0 to 100"),
    ("deep_sleep", "hours"),
    ("light_sleep", "hours"),
    ("rem_sleep", "hours"),
    ("awake", "hours"),
    ("nap", "hours"),
    ("bedtime", "hours after midnight"),
    ("wake_time", "hours after midnight"),
    ("sleep_heart", "beats per minute"),
    ("sleep_breathing", "breaths per minute"),
    ("sleep_oxygen", "percent"),
    ("steps", "steps"),
    ("distance", "km"),
    ("moderate_minutes", "minutes"),
    ("vigorous_minutes", "minutes"),
    ("vo2max", "ml/kg/min"),
    ("weight", "kg"),
    ("body_fat", "percent"),
];

struct Record<'a> {
    source: &'static str,
    kind: Kind,
    name: &'a str,
    known_at: &'a str,
    content: &'a Value,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Kept {
    /// Days, nights and sessions that Salus did not have.
    pub added: usize,
    pub changed: usize,
    /// Values that cannot be true and were left out.
    pub odd: usize,
}

impl Kept {
    fn and(&mut self, other: Kept) {
        self.added += other.added;
        self.changed += other.changed;
        self.odd += other.odd;
    }
}

/// Stores what a source said, and the values in it. What was said later wins, and
/// the value that it replaces is kept.
fn keep(db: &Connection, record: &Record, found: &Found) -> Result<Kept> {
    let mut content = DeflateEncoder::new(Vec::new(), Compression::default());
    content.write_all(&serde_json::to_vec(record.content)?)?;
    let id: i64 = db.query_row(
        "INSERT INTO record (source, kind, name, rules, known_at, content) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (source, kind, name) DO UPDATE SET rules = excluded.rules, known_at = excluded.known_at,
           content = excluded.content
         RETURNING id",
        params![
            record.source,
            record.kind.name(),
            record.name,
            read::RULES,
            record.known_at,
            content.finish()?
        ],
        |r| r.get(0),
    )?;
    let mut kept = Kept {
        odd: found.odd,
        ..Kept::default()
    };
    let mut old = db.prepare(
        "SELECT value, known_at FROM reading WHERE maker = ?1 AND metric = ?2 AND day = ?3",
    )?;
    let mut write = db.prepare(
        "INSERT OR REPLACE INTO reading (maker, metric, day, value, known_at, record_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    let mut past = db.prepare(
        "INSERT INTO reading_before (maker, metric, day, value, known_at) SELECT ?1, ?2, ?3, ?4, ?5
         WHERE NOT EXISTS (SELECT 1 FROM reading_before
           WHERE maker = ?1 AND metric = ?2 AND day = ?3 AND value = ?4)",
    )?;
    for ((metric, day), value) in &found.values {
        let before: Option<(f64, String)> = old
            .query_row(params![MAKER, metric, day], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let new = params![MAKER, metric, day, value, record.known_at, id];
        match before {
            None => {
                write.execute(new)?;
                kept.added += 1;
            }
            Some((same, _)) if same == *value => {}
            Some((old, at)) if at.as_str() <= record.known_at => {
                past.execute(params![MAKER, metric, day, old, at])?;
                write.execute(new)?;
                kept.changed += 1;
            }
            Some(_) => {
                past.execute(params![MAKER, metric, day, value, record.known_at])?;
            }
        }
    }
    let mut write = db.prepare(
        "INSERT INTO session (maker, number, day, time, what, seconds, metres, heart_avg, heart_max, known_at, record_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT (maker, number) DO UPDATE SET day = excluded.day, time = excluded.time, what = excluded.what,
           seconds = excluded.seconds, metres = excluded.metres, heart_avg = excluded.heart_avg,
           heart_max = excluded.heart_max, known_at = excluded.known_at, record_id = excluded.record_id
         WHERE excluded.known_at >= known_at",
    )?;
    let mut there = db.prepare("SELECT 1 FROM session WHERE maker = ?1 AND number = ?2")?;
    for s in &found.sessions {
        if !there.exists(params![MAKER, s.number])? {
            kept.added += 1;
        }
        write.execute(params![
            MAKER,
            s.number,
            s.day,
            s.time,
            s.what,
            s.seconds,
            s.metres,
            s.heart_avg,
            s.heart_max,
            record.known_at,
            id
        ])?;
    }
    Ok(kept)
}

/// What there is of each measurement, and what is missing.
fn coverage(db: &Connection) -> Result<Vec<Value>> {
    let mut query = db.prepare(
        "SELECT min(day), max(day), count(*), CAST(julianday(max(day)) - julianday(min(day)) AS INTEGER) + 1,
           (SELECT count(*) FROM reading x JOIN record c ON c.id = x.record_id
            WHERE x.maker = ?1 AND x.metric = ?2 AND c.source = 'api')
         FROM reading WHERE maker = ?1 AND metric = ?2 HAVING count(*) > 0",
    )?;
    let mut gap = db.prepare(
        "SELECT date(before, '+1 day'), date(day, '-1 day'), CAST(julianday(day) - julianday(before) AS INTEGER) - 1
         FROM (SELECT day, lag(day) OVER (ORDER BY day) AS before FROM reading WHERE maker = ?1 AND metric = ?2)
         WHERE before IS NOT NULL ORDER BY 3 DESC, day DESC LIMIT 1",
    )?;
    let mut all = Vec::new();
    for (metric, _) in METRICS {
        let of = params![MAKER, metric];
        let row = query.query_row(of, |r| {
            Ok(json!({
                "metric": metric,
                "first": r.get::<_, String>(0)?, "last": r.get::<_, String>(1)?,
                "days": r.get::<_, i64>(2)?, "span": r.get::<_, i64>(3)?, "from_api": r.get::<_, i64>(4)?,
            }))
        });
        let Some(mut row) = row.optional()? else {
            continue;
        };
        let longest = gap.query_row(of, |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        });
        row["gap"] = match longest.optional()? {
            Some((from, to, days)) if days > 0 => {
                json!({ "from": from, "to": to, "days": days })
            }
            _ => Value::Null,
        };
        all.push(row);
    }
    Ok(all)
}

/// Everything that the Garmin page shows.
pub fn status(db: &Connection) -> Result<Value> {
    let count = |sql: &str| -> Result<i64> { Ok(db.query_row(sql, [], |r| r.get(0))?) };
    Ok(json!({
        "connection": sync::state(db)?,
        "coverage": coverage(db)?,
        "sessions": count("SELECT count(*) FROM session")?,
        "changed": count("SELECT count(*) FROM reading_before")?,
        "files": count("SELECT count(*) FROM record WHERE source = 'export'")?,
        "imported_at": setting(db, "garmin_imported_at")?,
    }))
}

/// Removes every measurement, not the person's own marks.
pub fn remove(db: &mut Connection) -> Result<()> {
    let change = db.transaction()?;
    change.execute_batch(
        "DELETE FROM reading; DELETE FROM reading_before; DELETE FROM session; DELETE FROM fetched;
         DELETE FROM record;",
    )?;
    for name in ["garmin_imported_at", "garmin_ok_at"] {
        unset(&change, name)?;
    }
    Ok(change.commit()?)
}

/// The unit of each measurement for a list, as an SQL expression.
pub fn unit_sql() -> String {
    let cases = METRICS
        .iter()
        .map(|(metric, unit)| format!(" WHEN '{metric}' THEN '{unit}'"));
    format!("CASE metric{} END", cases.collect::<String>())
}

fn bad_file() -> Fault {
    Fault::NotAnExport
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store;

    fn open() -> (tempfile::TempDir, Connection) {
        let folder = tempfile::tempdir().unwrap();
        let key = zeroize::Zeroizing::new([7; 32]);
        let db = store::create(&folder.path().join("a.db"), &key).unwrap();
        (folder, db)
    }

    fn day(db: &Connection, name: &str, known_at: &str, pulse: i64) -> Kept {
        let content = json!([{ "calendarDate": "2026-11-19", "restingHeartRate": pulse }]);
        let record = Record {
            source: "export",
            kind: Kind::Daily,
            name,
            known_at,
            content: &content,
        };
        keep(db, &record, &read::read(Kind::Daily, &content)).unwrap()
    }

    #[test]
    fn what_was_said_later_wins_and_nothing_is_lost() {
        let (_folder, db) = open();
        let value = || -> f64 {
            db.query_row("SELECT value FROM reading", [], |r| r.get(0))
                .unwrap()
        };
        let past = || -> Vec<f64> {
            let mut q = db
                .prepare("SELECT value FROM reading_before ORDER BY id")
                .unwrap();
            let rows = q.query_map([], |r| r.get(0)).unwrap();
            rows.collect::<Result<_, _>>().unwrap()
        };
        assert_eq!(day(&db, "a", "2026-11-20T00:00:00Z", 53).added, 1);
        assert_eq!(day(&db, "b", "2026-11-22T00:00:00Z", 53), Kept::default());
        assert_eq!(day(&db, "c", "2026-11-21T00:00:00Z", 55).changed, 1);
        assert_eq!((value(), past()), (55.0, vec![53.0]));
        // An older file that comes later.
        assert_eq!(day(&db, "d", "2026-11-01T00:00:00Z", 60), Kept::default());
        assert_eq!(day(&db, "d", "2026-11-01T00:00:00Z", 60), Kept::default());
        assert_eq!((value(), past()), (55.0, vec![53.0, 60.0]));
    }

    #[test]
    fn says_what_is_missing() {
        let (_folder, db) = open();
        let content = json!([1, 2, 9, 10, 12].map(|d| json!({
            "calendarDate": format!("2026-11-{d:02}"), "restingHeartRate": 50
        })));
        let record = Record {
            source: "api",
            kind: Kind::Daily,
            name: "2026-11-01",
            known_at: "2026-12-01T00:00:00Z",
            content: &content,
        };
        keep(&db, &record, &read::read(Kind::Daily, &content)).unwrap();
        assert_eq!(
            coverage(&db).unwrap(),
            [json!({
                "metric": "resting_heart", "first": "2026-11-01", "last": "2026-11-12", "days": 5, "span": 12,
                "from_api": 5, "gap": { "from": "2026-11-03", "to": "2026-11-08", "days": 6 }
            })]
        );
    }

    #[test]
    fn every_measurement_has_a_unit() {
        for (metric, _) in METRICS {
            assert!(read::names().contains(metric), "{metric}");
        }
        assert_eq!(read::names().len(), METRICS.len());
    }
}
