//! Search over the words of every page, and over people and visits.

use crate::fault::Result;
use rusqlite::{params, Connection};
use serde::Serialize;

/// Marks around a found word. The window turns them into highlights.
pub const OPEN: &str = "\u{2}";
pub const CLOSE: &str = "\u{3}";

#[derive(Debug, Serialize)]
pub struct Hit {
    pub document: i64,
    /// Counted from 1. `None` when the title, note or file name matched.
    pub page: Option<i64>,
    pub title: String,
    pub date: String,
    pub person: Option<String>,
    pub excerpt: String,
    /// Further pages of the same document that match.
    pub more: usize,
}

#[derive(Debug, Serialize)]
pub struct Match {
    pub id: i64,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Found {
    pub documents: Vec<Hit>,
    pub people: Vec<Match>,
    pub visits: Vec<Match>,
}

/// Every word has to occur, the last one may be unfinished. Quotes keep words
/// together. Nothing the person types is read as a search command.
fn expression(typed: &str) -> Option<String> {
    let mut terms = Vec::new();
    for (i, part) in typed.split('"').enumerate() {
        let words = |s: &str| -> Vec<String> {
            s.split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .map(Into::into)
                .collect()
        };
        if i % 2 == 1 {
            let phrase = words(part).join(" ");
            if !phrase.is_empty() {
                terms.push(format!("\"{phrase}\""));
            }
        } else {
            // 4.2 and x-ray are found as neighbours, not as loose parts.
            for word in part.split_whitespace() {
                let inner = words(word).join(" ");
                if !inner.is_empty() {
                    terms.push(format!("\"{inner}\""));
                }
            }
        }
    }
    let last = terms.last_mut()?;
    if !typed.ends_with(['"', ' ']) {
        last.push('*');
    }
    Some(terms.join(" "))
}

pub fn search(db: &Connection, typed: &str, limit: usize) -> Result<Found> {
    let Some(expression) = expression(typed) else {
        return Ok(Found::default());
    };
    let mut found = Found::default();
    let mut query = db.prepare(
        "SELECT w.document_id, w.page, d.title, d.date, p.name, snippet(words, 0, ?2, ?3, '…', 18)
         FROM words w JOIN document d ON d.id = w.document_id LEFT JOIN person p ON p.id = d.person_id
         WHERE words MATCH ?1 ORDER BY bm25(words) * CASE w.page WHEN 0 THEN 3 ELSE 1 END, d.date DESC LIMIT 1000",
    )?;
    let mut rows = query.query(params![expression, OPEN, CLOSE])?;
    while let Some(row) = rows.next()? {
        let document = row.get(0)?;
        if let Some(earlier) = found.documents.iter_mut().find(|h| h.document == document) {
            earlier.more += 1;
        } else if found.documents.len() < limit {
            let page: i64 = row.get(1)?;
            found.documents.push(Hit {
                document,
                page: (page > 0).then_some(page),
                title: row.get(2)?,
                date: row.get(3)?,
                person: row.get(4)?,
                excerpt: row
                    .get::<_, String>(5)?
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
                more: 0,
            });
        }
    }
    let words: Vec<String> = typed
        .to_lowercase()
        .replace('"', " ")
        .split_whitespace()
        .map(Into::into)
        .collect();
    let matches = |sql: &str| -> Result<Vec<Match>> {
        let mut query = db.prepare(sql)?;
        let rows = query.query_map([], |r| {
            Ok((
                Match {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    detail: r.get(2)?,
                },
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut all = Vec::new();
        for row in rows {
            let (m, text) = row?;
            let text = text.to_lowercase();
            if words.iter().all(|w| text.contains(w.as_str())) {
                all.push(m);
            }
        }
        all.truncate(limit);
        Ok(all)
    };
    found.people = matches(
        "SELECT id, name, concat_ws(', ', nullif(specialty, ''), nullif(organization, '')),
           concat_ws(' ', name, specialty, organization, address, phone, fax, email, website, portal, note)
         FROM person ORDER BY name",
    )?;
    found.visits = matches(
        "SELECT v.id, coalesce(nullif(v.reason, ''), 'Visit'), concat_ws(', ', v.date, p.name),
           concat_ws(' ', v.date, v.reason, v.note, p.name, p.specialty, p.organization)
         FROM visit v LEFT JOIN person p ON p.id = v.person_id ORDER BY v.date DESC",
    )?;
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::expression;

    #[test]
    fn typed_text_is_never_a_command() {
        let is = |typed: &str, wanted: &str| {
            assert_eq!(expression(typed).as_deref(), Some(wanted), "{typed}")
        };
        is("ldl chol", r#""ldl" "chol"*"#);
        is("ldl ", r#""ldl""#);
        is("4.2", r#""4 2"*"#);
        is(r#""left heart" mitral"#, r#""left heart" "mitral"*"#);
        is(r#"a" OR b*"#, r#""a" "OR b"*"#);
        is("text:x NEAR(y)", r#""text x" "NEAR y"*"#);
        assert_eq!(expression(" \" * ( "), None);
    }
}
