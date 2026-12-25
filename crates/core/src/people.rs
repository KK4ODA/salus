//! The care team and visits.

use crate::{
    classify::{name_parts, Known},
    fault::{Fault, Result},
    note,
    store::now,
};
use rusqlite::{named_params, params, Connection, Row};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Details {
    pub name: String,
    pub specialty: String,
    pub organization: String,
    pub address: String,
    pub phone: String,
    pub fax: String,
    pub email: String,
    pub website: String,
    pub portal: String,
    pub note: String,
    pub is_pcp: bool,
    pub no_updates: bool,
}

#[derive(Debug, Serialize)]
pub struct Person {
    pub id: i64,
    #[serde(flatten)]
    pub details: Details,
    pub source: String,
    pub changed_at: String,
    pub documents: i64,
    pub visits: i64,
    pub last_visit: Option<String>,
}

fn details(row: &Row) -> rusqlite::Result<Details> {
    Ok(Details {
        name: row.get("name")?,
        specialty: row.get("specialty")?,
        organization: row.get("organization")?,
        address: row.get("address")?,
        phone: row.get("phone")?,
        fax: row.get("fax")?,
        email: row.get("email")?,
        website: row.get("website")?,
        portal: row.get("portal")?,
        note: row.get("note")?,
        is_pcp: row.get("is_pcp")?,
        no_updates: row.get("no_updates")?,
    })
}

pub fn all(db: &Connection) -> Result<Vec<Person>> {
    let mut query = db.prepare(
        "SELECT p.*,
           (SELECT count(*) FROM document WHERE person_id = p.id) AS documents,
           (SELECT count(*) FROM visit WHERE person_id = p.id) AS visits,
           (SELECT max(date) FROM visit WHERE person_id = p.id AND date <= date('now')) AS last_visit
         FROM person p ORDER BY p.is_pcp DESC, p.name COLLATE NOCASE",
    )?;
    let rows = query.query_map([], |r| {
        Ok(Person {
            id: r.get("id")?,
            details: details(r)?,
            source: r.get("source")?,
            changed_at: r.get("changed_at")?,
            documents: r.get("documents")?,
            visits: r.get("visits")?,
            last_visit: r.get("last_visit")?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn known(db: &Connection) -> Result<Vec<Known>> {
    let mut query = db.prepare("SELECT id, name, is_pcp FROM person")?;
    let rows = query.query_map([], |r| {
        Ok(Known {
            id: r.get(0)?,
            name: r.get(1)?,
            is_pcp: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Adds a person, or changes the one with this number.
pub fn save(db: &Connection, id: Option<i64>, d: &Details, source: &str) -> Result<i64> {
    let name = d.name.trim();
    if name.is_empty() {
        return Err(Fault::Empty);
    }
    if d.is_pcp {
        db.execute("UPDATE person SET is_pcp = 0 WHERE id IS NOT ?1", [id])?;
    }
    let values = named_params! {
        ":id": id, ":name": name, ":specialty": d.specialty.trim(), ":organization": d.organization.trim(),
        ":address": d.address.trim(), ":phone": d.phone.trim(), ":fax": d.fax.trim(), ":email": d.email.trim(),
        ":website": d.website.trim(), ":portal": d.portal.trim(), ":note": d.note.trim(), ":is_pcp": d.is_pcp,
        ":no_updates": d.no_updates, ":source": source, ":now": now(),
    };
    Ok(db.query_row(
        "INSERT INTO person (id, name, specialty, organization, address, phone, fax, email, website, portal,
                             note, is_pcp, no_updates, source, added_at, changed_at)
         VALUES (:id, :name, :specialty, :organization, :address, :phone, :fax, :email, :website, :portal,
                 :note, :is_pcp, :no_updates, :source, :now, :now)
         ON CONFLICT (id) DO UPDATE SET
           name = :name, specialty = :specialty, organization = :organization, address = :address, phone = :phone,
           fax = :fax, email = :email, website = :website, portal = :portal, note = :note, is_pcp = :is_pcp,
           no_updates = :no_updates, changed_at = :now
         RETURNING id",
        values,
        |r| r.get(0),
    )?)
}

pub fn remove(db: &Connection, id: i64) -> Result<()> {
    match db.execute("DELETE FROM person WHERE id = ?1", [id])? {
        0 => Err(Fault::NotFound),
        _ => Ok(()),
    }
}

/// An entry of the note, beside the person it seems to be.
#[derive(Debug, Serialize)]
pub struct Candidate {
    #[serde(flatten)]
    pub entry: note::Entry,
    pub existing: Option<i64>,
}

pub fn candidates(db: &Connection, text: &str) -> Result<Vec<Candidate>> {
    let known = known(db)?;
    let same = |name: &str| {
        let parts = name_parts(name);
        let low = name.trim().to_lowercase();
        let mut found = known.iter().filter(|k| {
            k.name.trim().to_lowercase() == low || (parts.is_some() && name_parts(&k.name) == parts)
        });
        // Two people of one name are left for the person to tell apart.
        match (found.next(), found.next()) {
            (Some(one), None) => Some(one.id),
            _ => None,
        }
    };
    Ok(note::read(text)
        .into_iter()
        .map(|entry| Candidate {
            existing: same(&entry.name),
            entry,
        })
        .collect())
}

/// Takes what the note says over what was there, and keeps what it leaves out.
pub fn merge(db: &Connection, id: i64, new: &Details) -> Result<i64> {
    let old = db.query_row("SELECT * FROM person WHERE id = ?1", [id], details)?;
    let pick = |new: &String, old: String| {
        if new.trim().is_empty() {
            old
        } else {
            new.clone()
        }
    };
    let merged = Details {
        name: pick(&new.name, old.name),
        specialty: pick(&new.specialty, old.specialty),
        organization: pick(&new.organization, old.organization),
        address: pick(&new.address, old.address),
        phone: pick(&new.phone, old.phone),
        fax: pick(&new.fax, old.fax),
        email: pick(&new.email, old.email),
        website: pick(&new.website, old.website),
        portal: pick(&new.portal, old.portal),
        note: pick(&new.note, old.note),
        is_pcp: new.is_pcp || old.is_pcp,
        no_updates: old.no_updates,
    };
    save(db, Some(id), &merged, "obsidian")
}

#[derive(Debug, Serialize)]
pub struct Visit {
    pub id: i64,
    pub date: String,
    pub person_id: Option<i64>,
    pub person: Option<String>,
    pub specialty: Option<String>,
    pub reason: String,
    pub note: String,
    pub documents: i64,
    pub time: String,
    pub state: String,
    pub tell: String,
    pub discussed: String,
    pub changes: String,
    pub plan: String,
    pub for_pcp: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct VisitDetails {
    pub date: String,
    pub time: String,
    pub person_id: Option<i64>,
    pub reason: String,
    pub note: String,
    pub calendar_id: Option<String>,
}

/// What the person says about a visit after it, or instead of it.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct After {
    pub state: String,
    pub tell: String,
    pub discussed: String,
    pub changes: String,
    pub plan: String,
    pub for_pcp: String,
}

pub fn visits(db: &Connection) -> Result<Vec<Visit>> {
    let mut query = db.prepare(
        "SELECT v.id, v.date, v.person_id, p.name, p.specialty, v.reason, v.note,
           (SELECT count(*) FROM document WHERE visit_id = v.id),
           v.time, v.state, v.tell, v.discussed, v.changes, v.plan, v.for_pcp
         FROM visit v LEFT JOIN person p ON p.id = v.person_id ORDER BY v.date DESC, v.time DESC, v.id DESC",
    )?;
    let rows = query.query_map([], |r| {
        Ok(Visit {
            id: r.get(0)?,
            date: r.get(1)?,
            person_id: r.get(2)?,
            person: r.get(3)?,
            specialty: r.get(4)?,
            reason: r.get(5)?,
            note: r.get(6)?,
            documents: r.get(7)?,
            time: r.get(8)?,
            state: r.get(9)?,
            tell: r.get(10)?,
            discussed: r.get(11)?,
            changes: r.get(12)?,
            plan: r.get(13)?,
            for_pcp: r.get(14)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn valid_date(text: &str) -> bool {
    time::Date::parse(
        text,
        time::macros::format_description!("[year]-[month]-[day]"),
    )
    .is_ok()
}

pub fn save_visit(db: &Connection, id: Option<i64>, v: &VisitDetails) -> Result<i64> {
    if !valid_date(&v.date) || !(v.time.is_empty() || valid_time(&v.time)) {
        return Err(Fault::Invalid);
    }
    Ok(db.query_row(
        "INSERT INTO visit (id, date, person_id, reason, note, added_at, time, calendar_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT (id) DO UPDATE SET date = ?2, person_id = ?3, reason = ?4, note = ?5, time = ?7
         RETURNING id",
        params![
            id,
            v.date,
            v.person_id,
            v.reason.trim(),
            v.note.trim(),
            now(),
            v.time,
            v.calendar_id
        ],
        |r| r.get(0),
    )?)
}

fn valid_time(text: &str) -> bool {
    time::Time::parse(text, time::macros::format_description!("[hour]:[minute]")).is_ok()
}

pub fn after_visit(db: &Connection, id: i64, a: &After) -> Result<()> {
    let changed = db.execute(
        "UPDATE visit SET state = ?2, tell = ?3, discussed = ?4, changes = ?5, plan = ?6, for_pcp = ?7 WHERE id = ?1",
        params![id, a.state, a.tell, a.discussed.trim(), a.changes.trim(), a.plan.trim(), a.for_pcp.trim()],
    )?;
    match changed {
        0 => Err(Fault::NotFound),
        _ => Ok(()),
    }
}

pub fn remove_visit(db: &Connection, id: i64) -> Result<()> {
    match db.execute("DELETE FROM visit WHERE id = ?1", [id])? {
        0 => Err(Fault::NotFound),
        _ => Ok(()),
    }
}
