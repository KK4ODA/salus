//! Readable copies: names and lists for the Cryptomator vault and for a full
//! export. Both can be used without Salus.

use crate::{fault::Result, garmin::unit_sql, store::fingerprint};
use rusqlite::{params, types::ValueRef, Connection};

/// Names that Windows and Cryptomator accept everywhere.
pub fn clean(text: &str, longest: usize) -> String {
    let text: String = text
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect();
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = text.chars().take(longest).collect();
    let text = text.trim_matches([' ', '.']).to_string();
    let stem = text
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    if device {
        format!("{text}_")
    } else {
        text
    }
}

pub struct Named {
    pub id: i64,
    /// Where the copy should lie, with `/` between folders.
    pub name: String,
    pub current: Option<String>,
}

/// Year, then practice or person, then the date and title. The end of the
/// fingerprint keeps two files with the same title apart.
pub fn names(db: &Connection, unfiled_too: bool) -> Result<Vec<Named>> {
    let mut query = db.prepare(
        "SELECT d.id, d.date, d.title, d.original_name, d.sha256, d.vault_name, p.name, p.organization,
           iif(d.filed_at IS NULL, 'Not filed yet/', '')
         FROM document d LEFT JOIN person p ON p.id = d.person_id WHERE d.filed_at IS NOT NULL OR ?1 ORDER BY d.id",
    )?;
    let rows = query.query_map([unfiled_too], |r| {
        let inbox: String = r.get(8)?;
        let (date, title, file, sha): (String, String, String, String) =
            (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?);
        let (person, practice): (Option<String>, Option<String>) = (r.get(6)?, r.get(7)?);
        let year = date.get(..4).unwrap_or("No date");
        let who = practice.filter(|p| !p.is_empty()).or(person);
        let who = who
            .map(|w| clean(&w, 60))
            .filter(|w| !w.is_empty())
            .unwrap_or("No provider".into());
        let ending = file
            .rsplit_once('.')
            .map(|(_, e)| clean(e, 8).to_lowercase())
            .filter(|e| !e.is_empty());
        let title = clean(&title, 80);
        let start = if date.is_empty() {
            title
        } else {
            format!("{date} {title}")
        };
        let ending = ending.map(|e| format!(".{e}")).unwrap_or_default();
        Ok(Named {
            id: r.get(0)?,
            name: format!("{inbox}{year}/{who}/{start} ({}){ending}", &sha[..6]),
            current: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn csv(db: &Connection, sql: &str) -> Result<Vec<u8>> {
    let mut query = db.prepare(sql)?;
    let cell = |v: &str| {
        if v.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", v.replace('"', "\"\""))
        } else {
            v.into()
        }
    };
    let heads: Vec<String> = query.column_names().iter().map(|n| cell(n)).collect();
    let width = heads.len();
    // The mark at the start tells Excel that this is UTF-8.
    let mut out = format!("\u{feff}{}\r\n", heads.join(","));
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let mut cells = Vec::with_capacity(width);
        for i in 0..width {
            cells.push(match row.get_ref(i)? {
                ValueRef::Null => String::new(),
                ValueRef::Integer(n) => n.to_string(),
                ValueRef::Real(n) => n.to_string(),
                ValueRef::Text(t) => cell(&String::from_utf8_lossy(t)),
                ValueRef::Blob(b) => fingerprint(b),
            });
        }
        out += &cells.join(",");
        out += "\r\n";
    }
    Ok(out.into_bytes())
}

/// Lists that explain the copies, given where each document's copy lies.
pub fn lists(db: &Connection, copies: &[(i64, String)]) -> Result<Vec<(&'static str, Vec<u8>)>> {
    db.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS copy (document_id INTEGER PRIMARY KEY, file TEXT NOT NULL);
         DELETE FROM copy;",
    )?;
    for (id, file) in copies {
        db.execute(
            "INSERT INTO copy (document_id, file) VALUES (?1, ?2)",
            params![id, file],
        )?;
    }
    Ok(vec![
        ("READ ME.txt", include_bytes!("read-me.txt").to_vec()),
        (
            "documents.csv",
            csv(
                db,
                "SELECT c.file, d.title, d.kind, d.date, p.name AS person, p.organization AS practice,
                   v.date AS visit_date, v.reason AS visit_reason, d.note, d.original_name, d.sha256, d.size,
                   d.added_at, d.filed_at
                 FROM document d JOIN copy c ON c.document_id = d.id
                   LEFT JOIN person p ON p.id = d.person_id LEFT JOIN visit v ON v.id = d.visit_id ORDER BY d.date, d.id",
            )?,
        ),
        (
            "care-team.csv",
            csv(
                db,
                "SELECT name, specialty, organization AS practice, address, phone, fax, email, website, portal, note,
                   CASE is_pcp WHEN 1 THEN 'yes' ELSE '' END AS primary_care, source
                 FROM person ORDER BY name",
            )?,
        ),
        (
            "visits.csv",
            csv(
                db,
                "SELECT v.date, v.time, p.name AS person, v.reason, v.state, v.discussed, v.changes, v.plan,
                   v.for_pcp, v.note
                 FROM visit v LEFT JOIN person p ON p.id = v.person_id ORDER BY v.date",
            )?,
        ),
        (
            "tests.csv",
            csv(
                db,
                "SELECT v.date AS visit_date, p.name AS person, e.what, r.title AS result, r.date AS result_date,
                   CASE e.dropped WHEN 1 THEN 'yes' ELSE '' END AS not_waited_for
                 FROM expected e JOIN visit v ON v.id = e.visit_id LEFT JOIN person p ON p.id = v.person_id
                   LEFT JOIN document r ON r.id = e.result_id ORDER BY v.date, e.id",
            )?,
        ),
        (
            "updates.csv",
            csv(
                db,
                "SELECT m.recipient, m.practice, m.state, m.sent_on AS marked_sent_on, m.subject, m.body,
                   (SELECT group_concat(title, '; ') FROM message_file WHERE message_id = m.id AND attached) AS attached,
                   m.reply_on, m.reply_note, r.title AS reply
                 FROM message m LEFT JOIN document r ON r.id = m.reply_id ORDER BY m.id",
            )?,
        ),
        (
            "measurements.csv",
            csv(
                db,
                &format!(
                    "SELECT r.day, r.metric AS measurement, r.value, {} AS unit, r.maker,
                       CASE c.source WHEN 'api' THEN 'connection' ELSE 'account export' END AS source,
                       r.known_at
                     FROM reading r JOIN record c ON c.id = r.record_id ORDER BY r.day, r.metric",
                    unit_sql()
                ),
            )?,
        ),
        (
            "exercise.csv",
            csv(
                db,
                "SELECT day, time, what, seconds, metres, heart_avg, heart_max, maker, known_at FROM session
                 ORDER BY day, time",
            )?,
        ),
        (
            "events.csv",
            csv(db, "SELECT day, text, added_at FROM mark ORDER BY day, id")?,
        ),
        (
            "details-history.csv",
            csv(
                db,
                "SELECT c.file, s.field,
                   CASE s.field
                     WHEN 'person' THEN (SELECT name FROM person WHERE id = CAST(s.value AS INTEGER))
                     WHEN 'visit' THEN (SELECT date FROM visit WHERE id = CAST(s.value AS INTEGER))
                     ELSE s.value END AS value,
                   s.origin, s.page, s.quote, s.at
                 FROM statement s JOIN copy c ON c.document_id = s.document_id ORDER BY s.document_id, s.id",
            )?,
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn names_work_on_windows() {
        assert_eq!(clean("a/b\\c:d*?\"<>|\n e. ", 60), "a b c d e");
        assert_eq!(clean("con", 60), "con_");
        assert_eq!(clean("..", 60), "");
        assert_eq!(clean(&"é".repeat(200), 80).chars().count(), 80);
    }
}
