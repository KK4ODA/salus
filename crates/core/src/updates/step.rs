//! The way of one update: draft, approved, handed to the person, sent. The
//! states are few so that each one is true: `sent` means that the person said so.

use super::{
    compose::{self, Matter, Titles},
    confirmed, expected, key, lines, recipient, records, told, Line, Recipient, RESULTS, TELLING,
};
use crate::{
    documents, extract,
    fault::{Fault, Result},
    people,
    store::{fingerprint, now, setting},
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;

pub const STYLES: [&str; 5] = ["brief", "standard", "detailed", "results", "own"];

fn state(db: &Connection, id: i64) -> Result<String> {
    Ok(
        db.query_row("SELECT state FROM message WHERE id = ?1", [id], |r| {
            r.get(0)
        })?,
    )
}

fn needs(db: &Connection, id: i64, states: &[&str]) -> Result<()> {
    match states.contains(&state(db, id)?.as_str()) {
        true => Ok(()),
        false => Err(Fault::WrongStep),
    }
}

fn note(db: &Connection, id: i64, what: &str) -> Result<()> {
    db.execute(
        "INSERT INTO message_event (message_id, at, what) VALUES (?1, ?2, ?3)",
        params![id, now(), what],
    )?;
    Ok(())
}

fn visits_of(db: &Connection, id: i64) -> Result<Vec<people::Visit>> {
    let mut query = db.prepare("SELECT visit_id FROM message_visit WHERE message_id = ?1")?;
    let ids: Vec<i64> = query
        .query_map([id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut all = people::visits(db)?;
    all.retain(|v| ids.contains(&v.id));
    // In the order they happened.
    all.reverse();
    Ok(all)
}

/// The unfinished update that holds a visit.
fn open_for(db: &Connection, visit: i64) -> Result<Option<i64>> {
    Ok(db
        .query_row(
            "SELECT m.id FROM message m JOIN message_visit v ON v.message_id = m.id
             WHERE v.visit_id = ?1 AND m.state <> 'sent'",
            [visit],
            |r| r.get(0),
        )
        .optional()?)
}

/// A visit that is part of an unfinished update can not go away under it.
pub fn is_free(db: &Connection, visit: i64) -> Result<()> {
    match open_for(db, visit)? {
        Some(_) => Err(Fault::Unfinished),
        None => Ok(()),
    }
}

/// Begins an update, or returns the one that is already begun for this visit.
pub fn start(db: &mut Connection, visit: i64) -> Result<i64> {
    let who = recipient(db)?;
    if let Some(id) = open_for(db, visit)? {
        return Ok(id);
    }
    let again = !told(db, visit)?.is_empty();
    let style = match again {
        true => "results".into(),
        false => setting(db, "update_style")?.unwrap_or("standard".into()),
    };
    let change = db.transaction()?;
    change.execute(
        "INSERT INTO message (state, style, recipient_id, recipient, practice, portal, subject, body, composed, added_at)
         VALUES ('draft', ?1, ?2, ?3, ?4, ?5, '', '', '', ?6)",
        params![style, who.id, who.name, who.practice, who.portal, now()],
    )?;
    let id = change.last_insert_rowid();
    join(&change, id, &[visit])?;
    collect(&change, id)?;
    write(&change, id)?;
    note(&change, id, "drafted")?;
    change.commit()?;
    Ok(id)
}

fn join(db: &Connection, id: i64, visits: &[i64]) -> Result<()> {
    db.execute("DELETE FROM message_visit WHERE message_id = ?1", [id])?;
    for visit in visits {
        let (state, with_pcp): (String, bool) = db.query_row(
            "SELECT v.state, coalesce(p.is_pcp, 0) FROM visit v LEFT JOIN person p ON p.id = v.person_id WHERE v.id = ?1",
            [visit],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if state == "cancelled" || with_pcp {
            return Err(Fault::Invalid);
        }
        // One visit is never in two unfinished updates, or it could go out twice.
        if open_for(db, *visit)?.is_some_and(|other| other != id) {
            return Err(Fault::Unfinished);
        }
        db.execute(
            "INSERT INTO message_visit (message_id, visit_id) VALUES (?1, ?2)",
            [id, *visit],
        )?;
    }
    match visits {
        [] => Err(Fault::Empty),
        _ => Ok(()),
    }
}

/// What a draft can hold now, and what of it is chosen when nobody has said
/// otherwise: everything that no earlier message held.
fn available(db: &Connection, id: i64) -> Result<Vec<(Line, bool)>> {
    let mut all = Vec::new();
    for visit in visits_of(db, id)? {
        let told = told(db, visit.id)?;
        for line in lines(db, &visit)? {
            match told.get(&key(&line)) {
                Some(true) if line.part != "reason" && line.part != "missing" => {}
                Some(_) => all.push((line, false)),
                None => all.push((line, true)),
            }
        }
    }
    Ok(all)
}

struct File {
    document_id: i64,
    title: String,
    sha256: String,
    attach: bool,
}

fn files(db: &Connection, id: i64) -> Result<Vec<File>> {
    let mut all: Vec<File> = Vec::new();
    for visit in visits_of(db, id)? {
        for r in records(db, visit.id)? {
            if r.kind == "billing" || all.iter().any(|f| f.document_id == r.id) {
                continue;
            }
            let gone = db
                .prepare(
                    "SELECT 1 FROM message_file f JOIN message m ON m.id = f.message_id
                     WHERE f.document_id = ?1 AND f.attached AND m.state = 'sent'",
                )?
                .exists([r.id])?;
            let fits = TELLING.contains(&r.kind.as_str()) || RESULTS.contains(&r.kind.as_str());
            all.push(File {
                document_id: r.id,
                title: r.title,
                sha256: r.sha256,
                attach: fits && !gone,
            });
        }
    }
    Ok(all)
}

/// Takes in what is there now, and keeps what the person chose.
fn collect(db: &Connection, id: i64) -> Result<()> {
    let before = kept(db, id)?;
    db.execute("DELETE FROM message_line WHERE message_id = ?1", [id])?;
    for (i, (l, usual)) in available(db, id)?.into_iter().enumerate() {
        let used = before.iter().find(|b| b.1 == l).map_or(usual, |b| b.2);
        db.execute(
            "INSERT INTO message_line (message_id, position, visit_id, part, text, origin, document_id, page, used)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![id, i as i64, l.visit_id, l.part, l.text, l.origin, l.document_id, l.page, used],
        )?;
    }
    let mut query =
        db.prepare("SELECT document_id, attached FROM message_file WHERE message_id = ?1")?;
    let chosen: HashMap<Option<i64>, bool> = query
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    db.execute("DELETE FROM message_file WHERE message_id = ?1", [id])?;
    for (i, f) in files(db, id)?.into_iter().enumerate() {
        let attached = chosen
            .get(&Some(f.document_id))
            .copied()
            .unwrap_or(f.attach);
        db.execute(
            "INSERT INTO message_file (message_id, position, document_id, title, sha256, attached)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, i as i64, f.document_id, f.title, f.sha256, attached],
        )?;
    }
    let who = recipient(db)?;
    db.execute(
        "UPDATE message SET recipient_id = ?2, recipient = ?3, practice = ?4, portal = ?5 WHERE id = ?1",
        params![id, who.id, who.name, who.practice, who.portal],
    )?;
    Ok(())
}

/// The lines of a draft with their positions, and whether they are used.
fn kept(db: &Connection, id: i64) -> Result<Vec<(i64, Line, bool)>> {
    let mut query = db.prepare(
        "SELECT position, visit_id, part, text, origin, document_id, page, used FROM message_line
         WHERE message_id = ?1 ORDER BY position",
    )?;
    let rows = query.query_map([id], |r| {
        let line = Line {
            visit_id: r.get(1)?,
            part: r.get(2)?,
            text: r.get(3)?,
            origin: r.get(4)?,
            document_id: r.get(5)?,
            page: r.get(6)?,
        };
        Ok((r.get(0)?, line, r.get(7)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Writes the text anew. Changes by hand are lost, so the window asks first.
fn write(db: &Connection, id: i64) -> Result<()> {
    let style: String = db.query_row("SELECT style FROM message WHERE id = ?1", [id], |r| {
        r.get(0)
    })?;
    let visits = visits_of(db, id)?;
    let all = kept(db, id)?;
    let used: Vec<&Line> = all.iter().filter(|l| l.2).map(|l| &l.1).collect();
    let mut titles = Titles::new();
    let mut query = db.prepare("SELECT title, date FROM document WHERE id = ?1")?;
    let mut query_files = db.prepare(
        "SELECT document_id FROM message_file WHERE message_id = ?1 AND attached AND document_id IS NOT NULL ORDER BY position",
    )?;
    let attached: Vec<i64> = query_files
        .query_map([id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for document in used
        .iter()
        .filter_map(|l| l.document_id)
        .chain(attached.iter().copied())
    {
        titles.insert(
            document,
            query.query_row([document], |r| Ok((r.get(0)?, r.get(1)?)))?,
        );
    }
    let waiting: Vec<(i64, String)> = expected(db)?
        .into_iter()
        .filter(|e| e.result.is_none() && !e.dropped && visits.iter().any(|v| v.id == e.visit_id))
        .map(|e| (e.visit_id, e.what))
        .collect();
    let earlier = db.query_row(
        "SELECT max(m.sent_on) FROM message m JOIN message_visit v ON v.message_id = m.id
         WHERE m.state = 'sent' AND v.visit_id IN (SELECT visit_id FROM message_visit WHERE message_id = ?1)",
        [id],
        |r| r.get(0),
    )?;
    let (subject, body) = compose::write(&Matter {
        style: &style,
        template: &compose::template(db, &style)?,
        recipient: &recipient(db)?,
        visits: &visits,
        lines: &used,
        titles: &titles,
        waiting: &waiting,
        files: &attached,
        earlier,
        name: setting(db, "your_name")?.unwrap_or_default(),
    });
    db.execute(
        "UPDATE message SET subject = ?2, body = ?3, composed = ?3 WHERE id = ?1",
        params![id, subject, body],
    )?;
    Ok(())
}

/// What the person can change about a draft. Each leads to a new text.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default)]
pub struct Change {
    pub style: Option<String>,
    pub visits: Option<Vec<i64>>,
    /// Position of a line, and whether to use it.
    pub line: Option<(i64, bool)>,
    /// Position of a file, and whether to attach it.
    pub file: Option<(i64, bool)>,
    /// Take in what came into the archive since.
    pub refresh: bool,
    /// Leaves the words alone, because the person has changed them.
    pub keep_text: bool,
}

pub fn change(db: &mut Connection, id: i64, c: &Change) -> Result<()> {
    needs(db, id, &["draft"])?;
    let change = db.transaction()?;
    if let Some(style) = &c.style {
        if !STYLES.contains(&style.as_str()) {
            return Err(Fault::Invalid);
        }
        change.execute(
            "UPDATE message SET style = ?2 WHERE id = ?1",
            params![id, style],
        )?;
    }
    if let Some(visits) = &c.visits {
        join(&change, id, visits)?;
    }
    if c.visits.is_some() || c.refresh {
        collect(&change, id)?;
    }
    for (sql, choice) in [
        (
            "UPDATE message_line SET used = ?3 WHERE message_id = ?1 AND position = ?2",
            c.line,
        ),
        (
            "UPDATE message_file SET attached = ?3 WHERE message_id = ?1 AND position = ?2",
            c.file,
        ),
    ] {
        if let Some((position, on)) = choice {
            if change.execute(sql, params![id, position, on])? == 0 {
                return Err(Fault::NotFound);
            }
        }
    }
    if !c.keep_text {
        write(&change, id)?;
    }
    Ok(change.commit()?)
}

pub fn save_text(db: &Connection, id: i64, subject: &str, body: &str) -> Result<()> {
    needs(db, id, &["draft"])?;
    db.execute(
        "UPDATE message SET subject = ?2, body = ?3 WHERE id = ?1",
        params![id, subject, body],
    )?;
    Ok(())
}

/// Of exactly the words, the recipient and the files.
fn print(db: &Connection, id: i64) -> Result<String> {
    let mut parts: Vec<String> = db.query_row(
        "SELECT recipient_id, recipient, practice, portal, subject, body FROM message WHERE id = ?1",
        [id],
        |r| {
            let who: Option<i64> = r.get(0)?;
            let mut all = vec![who.unwrap_or_default().to_string()];
            for i in 1..6 {
                all.push(r.get(i)?);
            }
            Ok(all)
        },
    )?;
    let mut query = db.prepare(
        "SELECT f.sha256, d.id IS NOT NULL FROM message_file f LEFT JOIN document d ON d.id = f.document_id
         WHERE f.message_id = ?1 AND f.attached ORDER BY f.position",
    )?;
    let mut rows = query.query([id])?;
    while let Some(r) = rows.next()? {
        if !r.get::<_, bool>(1)? {
            return Err(Fault::Stale);
        }
        parts.push(r.get(0)?);
    }
    // Lengths keep the end of one part from passing as the start of the next.
    let whole: String = parts.iter().map(|p| format!("{}:{p}", p.len())).collect();
    Ok(fingerprint(whole.as_bytes()))
}

fn addressed_to(db: &Connection, id: i64) -> Result<Recipient> {
    Ok(db.query_row(
        "SELECT recipient_id, recipient, practice, portal FROM message WHERE id = ?1",
        [id],
        |r| {
            Ok(Recipient {
                id: r.get::<_, Option<i64>>(0)?.unwrap_or_default(),
                name: r.get(1)?,
                practice: r.get(2)?,
                portal: r.get(3)?,
            })
        },
    )?)
}

/// Spaces and line breaks do not make another statement.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Takes the words that the person sees, so that nothing else gets approved.
pub fn approve(db: &mut Connection, id: i64, subject: &str, body: &str) -> Result<()> {
    if body.trim().is_empty() || subject.trim().is_empty() {
        return Err(Fault::Empty);
    }
    let who = recipient(db)?;
    let change = db.transaction()?;
    save_text(&change, id, subject.trim(), body.trim())?;
    if addressed_to(&change, id)? != who {
        return Err(Fault::Stale);
    }
    if !confirmed(&change, &who)? {
        return Err(Fault::RecipientFirst);
    }
    let words = flat(body);
    for (position, line, _) in kept(&change, id)? {
        change.execute(
            "UPDATE message_line SET shared = ?3 WHERE message_id = ?1 AND position = ?2",
            params![id, position, words.contains(&flat(&line.text))],
        )?;
    }
    let print = print(&change, id)?;
    change.execute(
        "UPDATE message SET state = 'approved', fingerprint = ?2 WHERE id = ?1",
        params![id, print],
    )?;
    note(&change, id, "approved")?;
    Ok(change.commit()?)
}

/// Fails unless this is word for word what was approved, for the same person.
fn still_approved(db: &Connection, id: i64) -> Result<()> {
    needs(db, id, &["approved", "handed"])?;
    let approved: Option<String> =
        db.query_row("SELECT fingerprint FROM message WHERE id = ?1", [id], |r| {
            r.get(0)
        })?;
    if approved != Some(print(db, id)?) || addressed_to(db, id)? != recipient(db)? {
        return Err(Fault::Stale);
    }
    Ok(())
}

/// The approved words, for the clipboard. From here on nobody but the person
/// knows whether the message was sent, so that is written down before.
pub fn hand_over(db: &mut Connection, id: i64, subject_only: bool) -> Result<String> {
    still_approved(db, id)?;
    let (subject, body): (String, String) = db.query_row(
        "SELECT subject, body FROM message WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if subject_only {
        return Ok(subject);
    }
    let change = db.transaction()?;
    change.execute("UPDATE message SET state = 'handed' WHERE id = ?1", [id])?;
    note(&change, id, "copied")?;
    change.commit()?;
    Ok(body)
}

/// The clipboard refused, so nothing was handed over after all.
pub fn not_handed(db: &Connection, id: i64) -> Result<()> {
    let last = db
        .prepare(
            "SELECT 1 FROM message_event WHERE message_id = ?1 AND what = 'copied'
               AND id > coalesce((SELECT max(id) FROM message_event WHERE message_id = ?1 AND what <> 'copied'), 0)
             LIMIT 1 OFFSET 1",
        )?
        .exists([id])?;
    // An earlier copy may have worked.
    if !last {
        db.execute("UPDATE message SET state = 'approved' WHERE id = ?1", [id])?;
    }
    db.execute(
        "DELETE FROM message_event WHERE id = (SELECT max(id) FROM message_event WHERE message_id = ?1)",
        [id],
    )?;
    Ok(())
}

/// Documents to attach, in their order.
pub fn attachments(db: &Connection, id: i64) -> Result<Vec<i64>> {
    still_approved(db, id)?;
    let mut query = db.prepare(
        "SELECT document_id FROM message_file WHERE message_id = ?1 AND attached ORDER BY position",
    )?;
    let rows = query.query_map([id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn add_copy(db: &Connection, id: i64, name: &str) -> Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO message_copy (message_id, name) VALUES (?1, ?2)",
        params![id, name],
    )?;
    Ok(())
}

pub fn copies(db: &Connection, id: i64) -> Result<Vec<String>> {
    let mut query =
        db.prepare("SELECT name FROM message_copy WHERE message_id = ?1 ORDER BY name")?;
    let rows = query.query_map([id], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn forget_copy(db: &Connection, id: i64, name: &str) -> Result<()> {
    db.execute(
        "DELETE FROM message_copy WHERE message_id = ?1 AND name = ?2",
        params![id, name],
    )?;
    Ok(())
}

/// The person says that they sent it.
pub fn sent(db: &mut Connection, id: i64, on: &str, today: &str, reply_wanted: bool) -> Result<()> {
    needs(db, id, &["approved", "handed"])?;
    if super::day(on)? > super::day(today)? {
        return Err(Fault::Invalid);
    }
    let change = db.transaction()?;
    change.execute(
        "UPDATE message SET state = 'sent', sent_on = ?2, reply_wanted = ?3 WHERE id = ?1",
        params![id, on, reply_wanted],
    )?;
    note(&change, id, "sent")?;
    Ok(change.commit()?)
}

/// The person says that they did not send it. The approval stands.
pub fn not_sent(db: &mut Connection, id: i64) -> Result<()> {
    needs(db, id, &["handed", "sent"])?;
    // A later update may build on this one.
    let open = db
        .prepare(
            "SELECT 1 FROM message_visit a JOIN message_visit b ON b.visit_id = a.visit_id
               JOIN message m ON m.id = b.message_id
             WHERE a.message_id = ?1 AND m.id <> ?1 AND (m.id > ?1 OR m.state <> 'sent')",
        )?
        .exists([id])?;
    if open {
        return Err(Fault::Unfinished);
    }
    let change = db.transaction()?;
    change.execute(
        "UPDATE message SET state = 'approved', sent_on = NULL, reply_wanted = 0, reply_on = NULL, reply_id = NULL,
           reply_note = '' WHERE id = ?1",
        [id],
    )?;
    note(&change, id, "not_sent")?;
    Ok(change.commit()?)
}

/// Back to a draft. The approval ends with it.
pub fn edit_again(db: &mut Connection, id: i64) -> Result<()> {
    needs(db, id, &["approved"])?;
    let change = db.transaction()?;
    change.execute(
        "UPDATE message SET state = 'draft', fingerprint = NULL WHERE id = ?1",
        [id],
    )?;
    change.execute(
        "UPDATE message_line SET shared = 0 WHERE message_id = ?1",
        [id],
    )?;
    note(&change, id, "edited")?;
    Ok(change.commit()?)
}

pub fn discard(db: &Connection, id: i64) -> Result<()> {
    needs(db, id, &["draft", "approved"])?;
    if !copies(db, id)?.is_empty() {
        return Err(Fault::Unfinished);
    }
    db.execute("DELETE FROM message WHERE id = ?1", [id])?;
    Ok(())
}

pub fn reply(
    db: &mut Connection,
    id: i64,
    on: &str,
    document: Option<i64>,
    said: &str,
) -> Result<()> {
    needs(db, id, &["sent"])?;
    super::day(on)?;
    let change = db.transaction()?;
    change.execute(
        "UPDATE message SET reply_on = ?2, reply_id = ?3, reply_note = ?4 WHERE id = ?1",
        params![id, on, document, said.trim()],
    )?;
    note(&change, id, "replied")?;
    Ok(change.commit()?)
}

// ---------- showing it ----------

#[derive(Debug, Serialize)]
pub struct ShownLine {
    pub position: i64,
    #[serde(flatten)]
    pub line: Line,
    pub used: bool,
    /// Whether the style has a place for it.
    pub fits: bool,
    pub title: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ShownFile {
    pub position: i64,
    pub document_id: Option<i64>,
    pub title: String,
    pub media: Option<String>,
    pub size: Option<i64>,
    pub attached: bool,
}

#[derive(Debug, Serialize)]
pub struct Said {
    pub document_id: i64,
    pub title: String,
    pub page: i64,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct Update {
    pub id: i64,
    pub state: String,
    pub style: String,
    pub recipient: Recipient,
    /// What `confirm_recipient` takes back.
    pub recipient_print: String,
    pub recipient_confirmed: bool,
    pub subject: String,
    pub body: String,
    pub edited: bool,
    /// The archive has changed since the draft was made.
    pub stale: bool,
    pub sent_on: Option<String>,
    pub reply_wanted: bool,
    pub reply_on: Option<String>,
    pub reply_id: Option<i64>,
    pub reply_note: String,
    pub visits: Vec<people::Visit>,
    pub lines: Vec<ShownLine>,
    pub files: Vec<ShownFile>,
    pub copies: Vec<String>,
    /// What the documents say about who else got them.
    pub said: Vec<Said>,
    pub events: Vec<(String, String)>,
}

pub fn show(db: &Connection, id: i64) -> Result<Update> {
    let who = addressed_to(db, id)?;
    let all = kept(db, id)?;
    let mut update = db.query_row("SELECT * FROM message WHERE id = ?1", [id], |r| {
        let (body, composed): (String, String) = (r.get("body")?, r.get("composed")?);
        Ok(Update {
            id,
            state: r.get("state")?,
            style: r.get("style")?,
            recipient_print: who.print(),
            recipient_confirmed: false,
            recipient: who.clone(),
            subject: r.get("subject")?,
            edited: body != composed,
            body,
            stale: false,
            sent_on: r.get("sent_on")?,
            reply_wanted: r.get("reply_wanted")?,
            reply_on: r.get("reply_on")?,
            reply_id: r.get("reply_id")?,
            reply_note: r.get("reply_note")?,
            visits: vec![],
            lines: vec![],
            files: vec![],
            copies: vec![],
            said: vec![],
            events: vec![],
        })
    })?;
    update.recipient_confirmed = confirmed(db, &who)?;
    update.visits = visits_of(db, id)?;
    update.copies = copies(db, id)?;
    let mut query = db.prepare(
        "SELECT f.position, f.document_id, f.title, d.media, d.size, f.attached FROM message_file f
           LEFT JOIN document d ON d.id = f.document_id WHERE f.message_id = ?1 ORDER BY f.position",
    )?;
    update.files = query
        .query_map([id], |r| {
            Ok(ShownFile {
                position: r.get(0)?,
                document_id: r.get(1)?,
                title: r.get(2)?,
                media: r.get(3)?,
                size: r.get(4)?,
                attached: r.get(5)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    if update.state == "draft" {
        let there: Vec<Line> = available(db, id)?.into_iter().map(|l| l.0).collect();
        let papers: Vec<Option<i64>> = files(db, id)?.iter().map(|f| Some(f.document_id)).collect();
        update.stale = recipient(db).ok() != Some(who)
            || there.iter().ne(all.iter().map(|l| &l.1))
            || papers
                .iter()
                .ne(update.files.iter().map(|f| &f.document_id));
    }
    let template = compose::template(db, &update.style)?;
    for (position, line, used) in all {
        let title = match line.document_id {
            Some(d) => db
                .query_row("SELECT title FROM document WHERE id = ?1", [d], |r| {
                    r.get(0)
                })
                .optional()?,
            None => None,
        };
        let fits = template.contains(&format!("{{{}}}", line.part));
        update.lines.push(ShownLine {
            position,
            line,
            used,
            fits,
            title,
        });
    }
    for visit in &update.visits {
        for r in records(db, visit.id)? {
            for (page, text) in extract::copies(&documents::text(db, r.id)?) {
                update.said.push(Said {
                    document_id: r.id,
                    title: r.title.clone(),
                    page,
                    text,
                });
            }
        }
    }
    let mut query =
        db.prepare("SELECT at, what FROM message_event WHERE message_id = ?1 ORDER BY id")?;
    update.events = query
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(update)
}

/// One line of the history, newest first.
#[derive(Debug, Serialize)]
pub struct Entry {
    pub id: i64,
    pub state: String,
    pub subject: String,
    pub recipient: String,
    pub recipient_id: Option<i64>,
    pub sent_on: Option<String>,
    pub reply_on: Option<String>,
    pub visits: Vec<i64>,
}

pub fn history(db: &Connection) -> Result<Vec<Entry>> {
    let mut of = db.prepare("SELECT visit_id FROM message_visit WHERE message_id = ?1")?;
    let mut query = db.prepare(
        "SELECT id, state, subject, recipient, recipient_id, sent_on, reply_on FROM message ORDER BY id DESC",
    )?;
    let mut all: Vec<Entry> = query
        .query_map([], |r| {
            Ok(Entry {
                id: r.get(0)?,
                state: r.get(1)?,
                subject: r.get(2)?,
                recipient: r.get(3)?,
                recipient_id: r.get(4)?,
                sent_on: r.get(5)?,
                reply_on: r.get(6)?,
                visits: vec![],
            })
        })?
        .collect::<Result<_, _>>()?;
    for entry in &mut all {
        entry.visits = of
            .query_map([entry.id], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
    }
    Ok(all)
}
