//! Importing documents, and the details they are filed under.

use crate::{
    classify::{self, title_from_file, Read},
    fault::{Fault, Result},
    people,
    store::{fingerprint, now},
    text::{print_of_words, recognize, Content},
    updates,
};
use rusqlite::{params, Connection, OptionalExtension, Row};
use salus_link::{Answer, Ask, Host, Media, Task, Trouble};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// SQLite holds up to 1 GB in one value. Larger files are mostly imaging.
pub const LARGEST: u64 = 250 << 20;

/// What the reader made of a file, before anything is saved.
pub struct Seen {
    media: &'static str,
    reading: &'static str,
    pages: usize,
    text: Vec<String>,
}

/// Runs without the database, because the reader can take a while.
pub fn look(host: &dyn Host, name: &str, bytes: &[u8]) -> Result<Seen> {
    let media = match recognize(name, bytes)? {
        Content::Pdf => ("application/pdf", Media::Pdf),
        Content::Image(kind) => (kind, Media::Image),
        Content::Words(media, text) => {
            return Ok(Seen {
                media,
                reading: "read",
                pages: 1,
                text: vec![text],
            });
        }
        Content::Other => {
            return Ok(Seen {
                media: "application/octet-stream",
                reading: "not_supported",
                pages: 0,
                text: vec![],
            });
        }
    };
    let trouble = match host.ask(
        Ask::Look {
            media: media.1,
            task: Task::Text,
        },
        bytes,
    ) {
        Ok((Answer::Text { pages: text }, _)) => {
            let words = text.iter().any(|p| p.chars().any(char::is_alphanumeric));
            let reading = if words { "read" } else { "no_text" };
            return Ok(Seen {
                media: media.0,
                reading,
                pages: text.len(),
                text,
            });
        }
        Ok(_) => return Err(Fault::Outside(Trouble::Failed)),
        Err(t) => t,
    };
    // The original is worth keeping even when it cannot be read.
    let reading = match trouble {
        Trouble::Damaged => "damaged",
        Trouble::Protected => "protected",
        Trouble::GaveUp => "gave_up",
        t => return Err(t.into()),
    };
    Ok(Seen {
        media: media.0,
        reading,
        pages: 0,
        text: vec![],
    })
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Imported {
    New {
        document: i64,
    },
    /// The very same file is here already.
    Same {
        document: i64,
    },
}

pub fn find(db: &Connection, sha256: &str) -> Result<Option<i64>> {
    Ok(db
        .query_row("SELECT id FROM document WHERE sha256 = ?1", [sha256], |r| {
            r.get(0)
        })
        .optional()?)
}

/// Saves the original, its words and the proposals in one step, or nothing.
pub fn add(
    db: &mut Connection,
    name: &str,
    bytes: &[u8],
    seen: Seen,
    source: &str,
) -> Result<Imported> {
    let sha256 = fingerprint(bytes);
    if let Some(document) = find(db, &sha256)? {
        return Ok(Imported::Same { document });
    }
    let print = print_of_words(&seen.text);
    let proposal = classify::propose(
        &seen.text,
        name,
        &people::known(db)?,
        OffsetDateTime::now_utc().date(),
    );
    let change = db.transaction()?;
    let twin: Option<i64> = change
        .query_row(
            "SELECT min(id) FROM document WHERE text_sha256 = ?1",
            [&print],
            |r| r.get(0),
        )
        .optional()?
        .flatten();
    change.execute(
        "INSERT INTO document (sha256, original_name, media, size, pages, reading, text_sha256, same_text_as,
                               source, added_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![sha256, name, seen.media, bytes.len() as i64, seen.pages as i64, seen.reading, print, twin, source, now()],
    )?;
    let id = change.last_insert_rowid();
    change.execute(
        "INSERT INTO original (document_id, content) VALUES (?1, ?2)",
        params![id, bytes],
    )?;
    for (i, page) in seen.text.iter().enumerate() {
        change.execute(
            "INSERT INTO words (text, document_id, page) VALUES (?1, ?2, ?3)",
            params![page, id, i as i64 + 1],
        )?;
    }
    let from_name = Read {
        value: title_from_file(name),
        page: None,
        quote: name.into(),
    };
    let title = proposal.title.unwrap_or(from_name);
    state(&change, id, Field::Title, &title.value, Some(&title))?;
    for (field, read) in [
        (Field::Kind, proposal.kind),
        (Field::Date, proposal.date),
        (Field::Person, proposal.person),
    ] {
        if let Some(read) = read {
            state(&change, id, field, &read.value, Some(&read))?;
        }
    }
    propose_visit(&change, id)?;
    index_details(&change, id)?;
    change.commit()?;
    Ok(Imported::New { document: id })
}

/// A visit to the same person on the same day is almost certainly the one.
fn propose_visit(db: &Connection, id: i64) -> Result<()> {
    let mut query = db.prepare(
        "SELECT v.id, d.date FROM document d JOIN visit v ON v.date = d.date AND v.person_id = d.person_id
         WHERE d.id = ?1 AND d.visit_id IS NULL LIMIT 2",
    )?;
    let found: Vec<(i64, String)> = query
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if let [(visit, date)] = found.as_slice() {
        let read = Read {
            value: visit.to_string(),
            page: None,
            quote: date.clone(),
        };
        state(db, id, Field::Visit, &read.value, Some(&read))?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Title,
    Kind,
    Date,
    Person,
    Visit,
    Note,
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Field::Title => "title",
            Field::Kind => "kind",
            Field::Date => "date",
            Field::Person => "person",
            Field::Visit => "visit",
            Field::Note => "note",
        }
    }
}

/// Adds a statement and makes it the current one. Earlier ones stay.
fn state(db: &Connection, id: i64, field: Field, value: &str, read: Option<&Read>) -> Result<()> {
    let number = || -> Result<Option<i64>> {
        if value.is_empty() {
            return Ok(None);
        }
        value.parse().map(Some).map_err(|_| Fault::Invalid)
    };
    let changed = match field {
        Field::Title if value.trim().is_empty() => return Err(Fault::Empty),
        Field::Title => db.execute(
            "UPDATE document SET title = ?1 WHERE id = ?2",
            params![value, id],
        )?,
        Field::Kind if !classify::is_kind(value) => return Err(Fault::Invalid),
        Field::Kind => db.execute(
            "UPDATE document SET kind = ?1 WHERE id = ?2",
            params![value, id],
        )?,
        Field::Date if !value.is_empty() && !people::valid_date(value) => {
            return Err(Fault::Invalid)
        }
        Field::Date => db.execute(
            "UPDATE document SET date = ?1 WHERE id = ?2",
            params![value, id],
        )?,
        Field::Person => db.execute(
            "UPDATE document SET person_id = ?1 WHERE id = ?2",
            params![number()?, id],
        )?,
        Field::Visit => db.execute(
            "UPDATE document SET visit_id = ?1 WHERE id = ?2",
            params![number()?, id],
        )?,
        Field::Note => db.execute(
            "UPDATE document SET note = ?1 WHERE id = ?2",
            params![value, id],
        )?,
    };
    if changed == 0 {
        return Err(Fault::NotFound);
    }
    db.execute(
        "INSERT INTO statement (document_id, field, value, origin, page, quote, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            field.name(),
            value,
            if read.is_some() { "read" } else { "you" },
            read.and_then(|r| r.page),
            read.map(|r| &r.quote),
            now()
        ],
    )?;
    Ok(())
}

fn index_details(db: &Connection, id: i64) -> Result<()> {
    db.execute(
        "DELETE FROM words WHERE document_id = ?1 AND page = 0",
        [id],
    )?;
    db.execute(
        "INSERT INTO words (text, document_id, page)
         SELECT concat_ws(char(10), title, original_name, note), id, 0 FROM document WHERE id = ?1",
        [id],
    )?;
    Ok(())
}

pub fn change(db: &mut Connection, id: i64, field: Field, value: &str) -> Result<()> {
    let change = db.transaction()?;
    state(&change, id, field, value.trim(), None)?;
    if matches!(field, Field::Person | Field::Date) {
        // A visit that Salus proposed no longer follows from the new details.
        let origin: Option<String> = change
            .query_row(
                "SELECT origin FROM statement WHERE document_id = ?1 AND field = 'visit' ORDER BY id DESC LIMIT 1",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        if origin.as_deref() != Some("you") {
            change.execute("UPDATE document SET visit_id = NULL WHERE id = ?1", [id])?;
            propose_visit(&change, id)?;
        }
    }
    index_details(&change, id)?;
    updates::expect(&change, id)?;
    change.commit()?;
    Ok(())
}

/// Moves documents from the inbox to the library.
pub fn file(db: &mut Connection, ids: &[i64]) -> Result<usize> {
    let change = db.transaction()?;
    let mut count = 0;
    for id in ids {
        count += change.execute(
            "UPDATE document SET filed_at = ?1 WHERE id = ?2 AND filed_at IS NULL",
            params![now(), id],
        )?;
        updates::expect(&change, *id)?;
    }
    change.commit()?;
    Ok(count)
}

pub fn unfile(db: &Connection, id: i64) -> Result<()> {
    match db.execute("UPDATE document SET filed_at = NULL WHERE id = ?1", [id])? {
        0 => Err(Fault::NotFound),
        _ => updates::expect(db, id),
    }
}

/// The words of each page.
pub fn text(db: &Connection, id: i64) -> Result<Vec<String>> {
    let mut query =
        db.prepare("SELECT text FROM words WHERE document_id = ?1 AND page > 0 ORDER BY page")?;
    let rows = query.query_map([id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Removes the original and everything read from it. The copy in the vault goes
/// the next time the vault is open.
pub fn remove(db: &mut Connection, id: i64) -> Result<()> {
    let change = db.transaction()?;
    change.execute(
        "INSERT OR IGNORE INTO vault_leftover (name) SELECT vault_name FROM document WHERE id = ?1 AND vault_name IS NOT NULL",
        [id],
    )?;
    change.execute("DELETE FROM words WHERE document_id = ?1", [id])?;
    if change.execute("DELETE FROM document WHERE id = ?1", [id])? == 0 {
        return Err(Fault::NotFound);
    }
    change.commit()?;
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct Line {
    pub id: i64,
    pub title: String,
    pub kind: String,
    pub date: String,
    pub person_id: Option<i64>,
    pub person: Option<String>,
    pub visit_id: Option<i64>,
    pub filed: bool,
    pub reading: String,
    pub media: String,
    pub same_text_as: Option<i64>,
    pub added_at: String,
}

const LINE: &str =
    "SELECT d.*, p.name AS person FROM document d LEFT JOIN person p ON p.id = d.person_id";

fn line(r: &Row) -> rusqlite::Result<Line> {
    Ok(Line {
        id: r.get("id")?,
        title: r.get("title")?,
        kind: r.get("kind")?,
        date: r.get("date")?,
        person_id: r.get("person_id")?,
        person: r.get("person")?,
        visit_id: r.get("visit_id")?,
        filed: r.get::<_, Option<String>>("filed_at")?.is_some(),
        reading: r.get("reading")?,
        media: r.get("media")?,
        same_text_as: r.get("same_text_as")?,
        added_at: r.get("added_at")?,
    })
}

/// All documents, without their words. The window filters them, which is
/// instant for the tens of thousands that a person could ever have.
pub fn all(db: &Connection) -> Result<Vec<Line>> {
    let mut query = db.prepare(&format!(
        "{LINE} ORDER BY d.date = '', d.date DESC, d.id DESC"
    ))?;
    let rows = query.query_map([], line)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Serialize)]
pub struct Statement {
    pub field: String,
    pub value: String,
    pub origin: String,
    pub page: Option<i64>,
    pub quote: Option<String>,
    pub at: String,
}

#[derive(Debug, Serialize)]
pub struct Whole {
    #[serde(flatten)]
    pub line: Line,
    pub original_name: String,
    pub size: i64,
    pub pages: i64,
    pub note: String,
    pub source: String,
    pub sha256: String,
    pub in_vault: bool,
    pub twin_title: Option<String>,
    /// Oldest first.
    pub statements: Vec<Statement>,
    /// The words of each page.
    pub text: Vec<String>,
}

pub fn one(db: &Connection, id: i64) -> Result<Whole> {
    let mut whole = db.query_row(&format!("{LINE} WHERE d.id = ?1"), [id], |r| {
        Ok(Whole {
            line: line(r)?,
            original_name: r.get("original_name")?,
            size: r.get("size")?,
            pages: r.get("pages")?,
            note: r.get("note")?,
            source: r.get("source")?,
            sha256: r.get("sha256")?,
            in_vault: r.get::<_, Option<String>>("vault_name")?.is_some(),
            twin_title: None,
            statements: vec![],
            text: vec![],
        })
    })?;
    whole.twin_title = db
        .query_row(
            "SELECT title FROM document WHERE id = ?1",
            [whole.line.same_text_as],
            |r| r.get(0),
        )
        .optional()?;
    let mut query =
        db.prepare("SELECT field, value, origin, page, quote, at FROM statement WHERE document_id = ?1 ORDER BY id")?;
    whole.statements = query
        .query_map([id], |r| {
            Ok(Statement {
                field: r.get(0)?,
                value: r.get(1)?,
                origin: r.get(2)?,
                page: r.get(3)?,
                quote: r.get(4)?,
                at: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    whole.text = text(db, id)?;
    Ok(whole)
}

pub struct Original {
    pub name: String,
    pub media: String,
    pub content: Vec<u8>,
}

pub fn original(db: &Connection, id: i64) -> Result<Original> {
    Ok(db.query_row(
        "SELECT d.original_name, d.media, o.content FROM document d JOIN original o ON o.document_id = d.id WHERE d.id = ?1",
        [id],
        |r| Ok(Original { name: r.get(0)?, media: r.get(1)?, content: r.get(2)? }),
    )?)
}
