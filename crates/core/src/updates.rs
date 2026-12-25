//! Telling the primary care physician about specialist visits. Salus drafts the
//! text from filed records and the person's own words, the person approves it,
//! and the person sends it. Nothing here sends anything.

mod compose;
mod step;

pub use compose::{is_template, STANDARD};
pub use step::*;

use crate::{
    documents, extract,
    fault::{Fault, Result},
    people,
    store::{fingerprint, now, set, setting},
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use time::{macros::format_description, Date};

/// Kinds of documents that tell about a visit, and kinds that hold a result.
const TELLING: [&str; 3] = ["visit_summary", "note", "discharge"];
const RESULTS: [&str; 4] = ["lab", "imaging", "pathology", "procedure"];
/// More rows than this are for the attached report.
const MOST_ROWS: usize = 12;
/// Visits this long before the first use are not proposed.
const LOOK_BACK: i64 = 60;

pub fn day(text: &str) -> Result<Date> {
    Date::parse(text, format_description!("[year]-[month]-[day]")).map_err(|_| Fault::Invalid)
}

// ---------- tests that were ordered ----------

/// Notes the tests that a filed document of a visit names. Running it again
/// changes nothing, and what the person dropped stays dropped.
pub fn expect(db: &Connection, document: i64) -> Result<()> {
    let (visit, kind): (Option<i64>, String) = db.query_row(
        "SELECT iif(filed_at IS NULL, NULL, visit_id), kind FROM document WHERE id = ?1",
        [document],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let visit = visit.filter(|_| TELLING.contains(&kind.as_str()));
    db.execute(
        "DELETE FROM expected WHERE source_id = ?1 AND visit_id IS NOT ?2 AND result_id IS NULL AND dropped = 0",
        params![document, visit],
    )?;
    let Some(visit) = visit else { return Ok(()) };
    for (page, what) in extract::ordered(&documents::text(db, document)?) {
        db.execute(
            "INSERT OR IGNORE INTO expected (visit_id, what, source_id, page, added_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![visit, what, document, page, now()],
        )?;
    }
    Ok(())
}

/// For an archive from before there were updates.
pub fn expect_all(db: &Connection) -> Result<()> {
    let mut query = db.prepare(
        "SELECT id FROM document WHERE filed_at IS NOT NULL AND visit_id IS NOT NULL ORDER BY id",
    )?;
    let all: Vec<i64> = query
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    all.into_iter().try_for_each(|id| expect(db, id))
}

#[derive(Clone, Debug, Serialize)]
pub struct Paper {
    pub id: i64,
    pub title: String,
    pub date: String,
    #[serde(skip)]
    pub kind: String,
}

#[derive(Debug, Serialize)]
pub struct Expected {
    pub id: i64,
    #[serde(skip)]
    pub visit_id: i64,
    pub what: String,
    pub source_id: Option<i64>,
    pub page: Option<i64>,
    pub dropped: bool,
    pub result: Option<Paper>,
    /// A filed document that could be the result. Never linked by itself.
    pub maybe: Option<Paper>,
}

fn words(text: &str) -> HashSet<String> {
    const COMMON: [&str; 18] = [
        "test",
        "tests",
        "report",
        "result",
        "results",
        "repeat",
        "weeks",
        "months",
        "days",
        "expected",
        "pending",
        "ordered",
        "within",
        "with",
        "from",
        "left",
        "right",
        "laboratory",
    ];
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| {
            (w.len() > 3 || ["mri", "cbc", "tsh", "ekg", "ecg"].contains(w)) && !COMMON.contains(w)
        })
        .map(Into::into)
        .collect()
}

pub fn expected(db: &Connection) -> Result<Vec<Expected>> {
    let paper = |r: &rusqlite::Row, at: usize| -> rusqlite::Result<Option<Paper>> {
        let id: Option<i64> = r.get(at)?;
        id.map(|id| {
            Ok(Paper {
                id,
                title: r.get(at + 1)?,
                date: r.get(at + 2)?,
                kind: r.get(at + 3)?,
            })
        })
        .transpose()
    };
    let mut query = db.prepare(
        "SELECT e.id, e.visit_id, e.what, e.source_id, e.page, e.dropped, d.id, d.title, d.date, d.kind
         FROM expected e LEFT JOIN document d ON d.id = e.result_id ORDER BY e.id",
    )?;
    let mut all: Vec<Expected> = query
        .query_map([], |r| {
            Ok(Expected {
                id: r.get(0)?,
                visit_id: r.get(1)?,
                what: r.get(2)?,
                source_id: r.get(3)?,
                page: r.get(4)?,
                dropped: r.get(5)?,
                result: paper(r, 6)?,
                maybe: None,
            })
        })?
        .collect::<Result<_, _>>()?;
    // Results since the visit, from the same person or from nobody known.
    let mut query = db.prepare(
        "SELECT d.id, d.title, d.date, d.kind FROM document d JOIN visit v ON v.id = ?1
         WHERE d.filed_at IS NOT NULL AND d.kind IN ('lab', 'imaging', 'pathology', 'procedure') AND d.date >= v.date
           AND (d.person_id IS NULL OR d.person_id = v.person_id)
           AND NOT EXISTS (SELECT 1 FROM expected WHERE result_id = d.id) ORDER BY d.date",
    )?;
    for e in all.iter_mut().filter(|e| e.result.is_none() && !e.dropped) {
        let wanted = words(&e.what);
        let mut fits = query
            .query_map([e.visit_id], |r| paper(r, 0))?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .filter(|p| {
                let of_kind =
                    p.kind == "pathology" && !wanted.is_disjoint(&words("biopsy pathology"));
                of_kind || !wanted.is_disjoint(&words(&p.title))
            });
        // With two that fit, the person has to look.
        if let (Some(one), None) = (fits.next(), fits.next()) {
            e.maybe = Some(one);
        }
    }
    Ok(all)
}

pub fn add_expected(db: &Connection, visit: i64, what: &str) -> Result<()> {
    for what in what.lines().map(str::trim).filter(|w| !w.is_empty()) {
        db.execute(
            "INSERT INTO expected (visit_id, what, added_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (visit_id, what) DO UPDATE SET dropped = 0",
            params![visit, what, now()],
        )?;
    }
    Ok(())
}

pub fn change_expected(db: &Connection, id: i64, result: Option<i64>, dropped: bool) -> Result<()> {
    let changed = db.execute(
        "UPDATE expected SET result_id = ?2, dropped = ?3 WHERE id = ?1",
        params![id, result, dropped],
    )?;
    (changed > 0).then_some(()).ok_or(Fault::NotFound)
}

// ---------- what there is to tell ----------

/// One thing to tell, and where it stands.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub visit_id: i64,
    /// 'reason', 'findings', 'changes', 'tests', 'results', 'plan', 'for_pcp' or 'missing'
    pub part: String,
    pub text: String,
    pub origin: String,
    pub document_id: Option<i64>,
    pub page: Option<i64>,
}

impl Line {
    /// Whether this is worth another message. The rest only gives context.
    fn is_news(&self) -> bool {
        !["reason", "missing"].contains(&self.part.as_str())
    }
}

struct Record {
    id: i64,
    title: String,
    kind: String,
    sha256: String,
}

/// Filed documents of a visit, and results of its tests.
fn records(db: &Connection, visit: i64) -> Result<Vec<Record>> {
    let mut query = db.prepare_cached(
        "SELECT id, title, kind, sha256 FROM document
         WHERE filed_at IS NOT NULL
           AND (visit_id = ?1 OR id IN (SELECT result_id FROM expected WHERE visit_id = ?1 AND dropped = 0))
         ORDER BY date = '', date, id",
    )?;
    let rows = query.query_map([visit], |r| {
        Ok(Record {
            id: r.get(0)?,
            title: r.get(1)?,
            kind: r.get(2)?,
            sha256: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn result_lines(record: &Record, pages: &[String]) -> Vec<(Option<i64>, String)> {
    if record.kind == "lab" {
        let values = extract::values(pages);
        if values.rows.is_empty() || values.rows.len() > MOST_ROWS {
            return vec![(None, "see the report".into())];
        }
        let rows = values.rows.into_iter().map(|(p, t)| (Some(p), t));
        let more = values
            .more
            .then(|| (None, "the report holds more than these values".into()));
        return rows.chain(more).collect();
    }
    let found = extract::passages(pages);
    // An impression sums up the findings above it.
    match found.iter().rfind(|p| p.part == "findings") {
        Some(p) => vec![(Some(p.page), p.text.clone())],
        None => vec![(None, "see the report".into())],
    }
}

fn lines(db: &Connection, visit: &people::Visit) -> Result<Vec<Line>> {
    let mut all: Vec<Line> = Vec::new();
    let mut add = |part: &str, text: &str, origin: &str, document_id, page| {
        let text = text.trim();
        let line = Line {
            visit_id: visit.id,
            part: part.into(),
            text: text.into(),
            origin: origin.into(),
            document_id,
            page,
        };
        // Two copies of one summary say everything twice.
        let known = all.iter().any(|l| {
            l.part == part && l.text == text && l.document_id.is_none() == document_id.is_none()
        });
        if !text.is_empty() && !(known && part != "results") {
            all.push(line);
        }
    };
    let records = records(db, visit.id)?;
    let telling = |r: &&Record| TELLING.contains(&r.kind.as_str());
    add("reason", &visit.reason, "you", None, None);
    for r in records.iter().filter(telling) {
        for p in extract::passages(&documents::text(db, r.id)?) {
            // Tests come from the list that the person can correct.
            if p.part != "tests" && !(p.part == "reason" && !visit.reason.is_empty()) {
                add(p.part, &p.text, "document", Some(r.id), Some(p.page));
            }
        }
    }
    add("findings", &visit.discussed, "you", None, None);
    add("changes", &visit.changes, "you", None, None);
    let mut query = db.prepare_cached(
        "SELECT what, source_id, page FROM expected WHERE visit_id = ?1 AND dropped = 0 ORDER BY id",
    )?;
    let mut rows = query.query([visit.id])?;
    while let Some(r) = rows.next()? {
        let source: Option<i64> = r.get(1)?;
        let origin = if source.is_some() { "document" } else { "you" };
        add("tests", &r.get::<_, String>(0)?, origin, source, r.get(2)?);
    }
    for r in records
        .iter()
        .filter(|r| RESULTS.contains(&r.kind.as_str()))
    {
        for (page, text) in result_lines(r, &documents::text(db, r.id)?) {
            add("results", &text, "document", Some(r.id), page);
        }
    }
    add("plan", &visit.plan, "you", None, None);
    add("for_pcp", &visit.for_pcp, "you", None, None);
    if !records.iter().any(|r| telling(&r)) {
        add(
            "missing",
            "I do not have the visit summary yet, so this may be incomplete.",
            "salus",
            None,
            None,
        );
    }
    Ok(all)
}

/// Names one thing to tell: its part, its words, and the report of a result.
type Key = (String, String, Option<i64>);

/// What earlier messages held for this visit, and whether it was told.
fn told(db: &Connection, visit: i64) -> Result<HashMap<Key, bool>> {
    let mut query = db.prepare_cached(
        "SELECT l.part, l.text, iif(l.part = 'results', l.document_id, NULL), max(l.shared) FROM message_line l
           JOIN message m ON m.id = l.message_id WHERE m.state = 'sent' AND l.visit_id = ?1 GROUP BY 1, 2, 3",
    )?;
    let rows = query.query_map([visit], |r| {
        Ok(((r.get(0)?, r.get(1)?, r.get(2)?), r.get(3)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Values of two reports can be the same words, so results count per report.
fn key(line: &Line) -> Key {
    let report = line.document_id.filter(|_| line.part == "results");
    (line.part.clone(), line.text.clone(), report)
}

// ---------- the overview ----------

#[derive(Debug, Serialize)]
pub struct Row {
    #[serde(flatten)]
    pub visit: people::Visit,
    pub stage: &'static str,
    /// The update that is being prepared, or the last one that was sent.
    pub message_id: Option<i64>,
    pub sent_on: Option<String>,
    pub summary: bool,
    pub tests: Vec<Expected>,
}

fn stage(
    db: &Connection,
    row: &Row,
    no_updates: bool,
    today: Date,
    from: &str,
    wait: i64,
) -> Result<&'static str> {
    let v = &row.visit;
    let date = day(&v.date)?;
    if v.state == "cancelled" {
        return Ok("cancelled");
    }
    let open: Option<String> = db
        .query_row(
            "SELECT state FROM message WHERE id = ?1 AND state <> 'sent'",
            [row.message_id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(open) = open {
        return Ok(match open.as_str() {
            "draft" => "draft",
            "approved" => "approved",
            _ => "handed",
        });
    }
    let reply: Option<bool> = db
        .query_row(
            "SELECT reply_wanted AND reply_on IS NULL FROM message WHERE id = ?1",
            [row.message_id],
            |r| r.get(0),
        )
        .optional()?;
    let skip = v.tell == "no" || (no_updates && v.tell != "yes");
    if let Some(waits_for_reply) = reply {
        let told = told(db, v.id)?;
        let news = lines(db, v)?
            .iter()
            .any(|l| l.is_news() && !told.contains_key(&key(l)));
        return Ok(match () {
            _ if news && !skip => "news",
            _ if waits_for_reply => "reply",
            _ if row.tests.iter().any(|t| t.result.is_none() && !t.dropped) => "results",
            _ => "done",
        });
    }
    if skip {
        return Ok("excluded");
    }
    if v.person_id.is_none() {
        return Ok(if v.date.as_str() < from {
            "earlier"
        } else {
            "unclear"
        });
    }
    let happened = row.summary || v.state == "happened";
    if date > today && !happened {
        return Ok("upcoming");
    }
    if v.date.as_str() < from && v.tell != "yes" {
        return Ok("earlier");
    }
    if !happened {
        return Ok("confirm");
    }
    let waited = (today - date).whole_days() >= wait;
    Ok(if row.summary || waited {
        "ready"
    } else {
        "documents"
    })
}

pub fn number(db: &Connection, name: &str, usual: i64) -> Result<i64> {
    Ok(setting(db, name)?
        .and_then(|v| v.parse().ok())
        .unwrap_or(usual))
}

/// Every visit but those to the primary care physician, newest first.
pub fn overview(db: &Connection, today: &str) -> Result<Vec<Row>> {
    let now = day(today)?;
    let from = match setting(db, "update_from")? {
        Some(from) => from,
        None => {
            let from = (now - time::Duration::days(LOOK_BACK)).to_string();
            set(db, "update_from", &from)?;
            from
        }
    };
    let wait = number(db, "update_wait_days", 7)?;
    let mut people = HashMap::<i64, (bool, bool)>::new();
    let mut query = db.prepare("SELECT id, is_pcp, no_updates FROM person")?;
    let mut rows = query.query([])?;
    while let Some(r) = rows.next()? {
        people.insert(r.get(0)?, (r.get(1)?, r.get(2)?));
    }
    let mut tests = HashMap::<i64, Vec<Expected>>::new();
    for e in expected(db)? {
        tests.entry(e.visit_id).or_default().push(e);
    }
    let mut all = Vec::new();
    for visit in people::visits(db)? {
        let (is_pcp, no_updates) = visit
            .person_id
            .and_then(|p| people.get(&p).copied())
            .unwrap_or_default();
        if is_pcp {
            continue;
        }
        let last = db
            .query_row(
                "SELECT m.id, m.sent_on FROM message m JOIN message_visit v ON v.message_id = m.id
                 WHERE v.visit_id = ?1 ORDER BY m.state = 'sent', m.id DESC LIMIT 1",
                [visit.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (message_id, sent_on) = last.unzip();
        let summary = records(db, visit.id)?
            .iter()
            .any(|r| TELLING.contains(&r.kind.as_str()));
        let mut row = Row {
            tests: tests.remove(&visit.id).unwrap_or_default(),
            visit,
            stage: "",
            message_id,
            sent_on: sent_on.flatten(),
            summary,
        };
        row.stage = stage(db, &row, no_updates, now, &from, wait)?;
        all.push(row);
    }
    Ok(all)
}

/// A filed summary of a visit that is not in the archive as a visit.
#[derive(Debug, Serialize)]
pub struct Loose {
    pub id: i64,
    pub title: String,
    pub date: String,
    pub person: String,
}

pub fn loose(db: &Connection) -> Result<Vec<Loose>> {
    let mut query = db.prepare(
        "SELECT d.id, d.title, d.date, p.name FROM document d JOIN person p ON p.id = d.person_id
         WHERE d.filed_at IS NOT NULL AND d.visit_id IS NULL AND d.kind IN ('visit_summary', 'note', 'discharge')
           AND p.is_pcp = 0 AND p.no_updates = 0 AND d.date <> ''
           AND d.date >= (SELECT value FROM setting WHERE name = 'update_from')
         ORDER BY d.date DESC, d.id",
    )?;
    let rows = query.query_map([], |r| {
        Ok(Loose {
            id: r.get(0)?,
            title: r.get(1)?,
            date: r.get(2)?,
            person: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Adds the visit that a document tells about, or finds it, and links the two.
pub fn visit_of(db: &mut Connection, document: i64) -> Result<i64> {
    let (date, person): (String, Option<i64>) = db.query_row(
        "SELECT date, person_id FROM document WHERE id = ?1",
        [document],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let there: Option<i64> = db
        .query_row(
            "SELECT id FROM visit WHERE date = ?1 AND person_id = ?2 ORDER BY id LIMIT 1",
            params![date, person],
            |r| r.get(0),
        )
        .optional()?;
    let visit = match there {
        Some(id) => id,
        None => {
            let details = people::VisitDetails {
                date,
                person_id: Some(person.ok_or(Fault::Invalid)?),
                ..Default::default()
            };
            people::save_visit(db, None, &details)?
        }
    };
    documents::change(db, document, documents::Field::Visit, &visit.to_string())?;
    Ok(visit)
}

// ---------- the recipient ----------

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Recipient {
    pub id: i64,
    pub name: String,
    pub practice: String,
    pub portal: String,
}

impl Recipient {
    fn print(&self) -> String {
        let all = [
            &self.id.to_string(),
            &self.name,
            &self.practice,
            &self.portal,
        ];
        fingerprint(all.map(String::as_str).join("\u{1f}").as_bytes())
    }
}

pub fn recipient(db: &Connection) -> Result<Recipient> {
    let found = db.query_row(
        "SELECT id, name, organization, portal FROM person WHERE is_pcp = 1",
        [],
        |r| {
            Ok(Recipient {
                id: r.get(0)?,
                name: r.get(1)?,
                practice: r.get(2)?,
                portal: r.get(3)?,
            })
        },
    );
    found.optional()?.ok_or(Fault::NoPcp)
}

fn confirmed(db: &Connection, who: &Recipient) -> Result<bool> {
    Ok(setting(db, "recipient_confirmed")? == Some(who.print()))
}

/// The person looked at the name, the practice and the portal, and they are
/// right. Any change to one of them asks again.
pub fn confirm_recipient(db: &Connection, shown: &str) -> Result<()> {
    let who = recipient(db)?;
    if who.print() != shown {
        return Err(Fault::Stale);
    }
    set(db, "recipient_confirmed", shown)
}

/// The web address of a portal, from an entry such as `FollowMyHealth,
/// https://portal.example/login`. Without what follows a question mark.
pub fn portal_address(portal: &str) -> Result<String> {
    let at = portal.find("https://").ok_or(Fault::NoAddress)?;
    let end = |c: char| c.is_whitespace() || ",;?#()<>\"'".contains(c);
    let address = portal[at..].split(end).next().unwrap_or_default();
    Ok(address.trim_end_matches('.').into())
}
