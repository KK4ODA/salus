//! Fetches measurements through the connector, a few windows of days at a time.
//! It can stop anywhere and goes on where it stopped.

use super::{keep, read, Kept, Record};
use crate::{
    fault::{Fault, Result},
    store::{note_event, now, set, setting, unset},
    updates::{day, number},
};
use rusqlite::{params, Connection};
use salus_link::{Kind, Part, Trouble, Want};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use time::{format_description::well_known::Rfc3339, macros::date, Date, Duration, OffsetDateTime};

/// Garmin's longest range for some kinds.
const WINDOW: i64 = 28;
/// The windows always begin at the same days, so that each is stored once.
const ANCHOR: Date = date!(2024 - 01 - 01);
/// In one order.
const AT_ONCE: usize = 8;
/// The first connection asks for this many days.
const FIRST_DAYS: i64 = 365;
pub const HOURS: [i64; 5] = [0, 3, 6, 12, 24];
const USUAL_HOURS: i64 = 6;
/// Garmin still changes recent days when a watch reports late.
pub const RECHECK: [i64; 3] = [7, 14, 30];
/// Say in advance that the key is about to end.
const KEY_WARNING: i64 = 14;

fn start_of(day: Date) -> Date {
    let since = (day - ANCHOR).whole_days();
    ANCHOR + Duration::days(since.div_euclid(WINDOW) * WINDOW)
}

fn last_day(kind: Kind, today: Date) -> Date {
    // Half a day of steps would look like a bad day.
    match kind {
        Kind::Daily => today - Duration::days(1),
        _ => today,
    }
}

/// All windows of a kind, the newest first.
fn windows(kind: Kind, from: Date, today: Date) -> Vec<Date> {
    let last = last_day(kind, today);
    let mut all = Vec::new();
    let mut start = start_of(last);
    while start + Duration::days(WINDOW) > from && start <= last {
        all.push(start);
        start -= Duration::days(WINDOW);
    }
    all
}

pub fn connected(db: &Connection, ends: &str, today: Date) -> Result<()> {
    set(db, "garmin_connected_at", now())?;
    set(db, "garmin_key_ends", ends)?;
    unset(db, "garmin_trouble")?;
    unset(db, "garmin_try_at")?;
    if setting(db, "garmin_from")?.is_none() {
        let from = today - Duration::days(FIRST_DAYS);
        set(db, "garmin_from", from.to_string())?;
    }
    Ok(())
}

pub fn disconnected(db: &Connection) -> Result<()> {
    for name in [
        "garmin_connected_at",
        "garmin_key_ends",
        "garmin_trouble",
        "garmin_try_at",
    ] {
        unset(db, name)?;
    }
    Ok(())
}

/// Whether so many hours have passed. A clock that was set back does not count.
fn passed(at: Option<String>, hours: i64) -> bool {
    let at = at.and_then(|a| OffsetDateTime::parse(&a, &Rfc3339).ok());
    at.is_none_or(|a| {
        let since = OffsetDateTime::now_utc() - a;
        since >= Duration::hours(hours) || since < Duration::ZERO
    })
}

pub fn is_due(db: &Connection) -> Result<bool> {
    let hours = number(db, "garmin_hours", USUAL_HOURS)?;
    let trouble = setting(db, "garmin_trouble")?;
    if hours == 0
        || setting(db, "garmin_connected_at")?.is_none()
        // Nothing but a new key helps here.
        || matches!(trouble.as_deref(), Some("key_rejected" | "no_key"))
    {
        return Ok(false);
    }
    let hours = if trouble.is_some() { 1 } else { hours };
    Ok(passed(setting(db, "garmin_try_at")?, hours))
}

pub fn state(db: &Connection) -> Result<Value> {
    let connected = setting(db, "garmin_connected_at")?;
    let ends = setting(db, "garmin_key_ends")?.filter(|e| !e.is_empty());
    let left = ends
        .as_deref()
        .and_then(|e| day(e).ok())
        .map(|e| (e - OffsetDateTime::now_utc().date()).whole_days());
    let mut query = db.prepare(
        "SELECT kind FROM fetched f WHERE refused = 1
           AND day = (SELECT max(day) FROM fetched WHERE kind = f.kind) ORDER BY kind",
    )?;
    let refused = query.query_map([], |r| r.get::<_, String>(0))?;
    Ok(json!({
        "connected_at": connected,
        "key_ends": ends,
        "key_days": left,
        "key_soon": connected.is_some() && left.is_some_and(|d| d <= KEY_WARNING),
        "hours": number(db, "garmin_hours", USUAL_HOURS)?,
        "recheck_days": number(db, "garmin_recheck_days", RECHECK[0])?,
        "from": setting(db, "garmin_from")?,
        "ok_at": setting(db, "garmin_ok_at")?,
        "try_at": setting(db, "garmin_try_at")?,
        "trouble": setting(db, "garmin_trouble")?,
        "refused": refused.collect::<Result<Vec<_>, _>>()?,
    }))
}

/// Everything that this run has not asked for yet, the newest days first.
fn pending(db: &Connection, began: &str, today: Date) -> Result<Vec<(Kind, Date)>> {
    let from = setting(db, "garmin_from")?.ok_or(Fault::Outside(Trouble::NoKey))?;
    let from = day(&from)?;
    let mut query = db.prepare("SELECT kind, day, at, settled, refused FROM fetched")?;
    let rows = query.query_map([], |r| {
        let key: (String, String) = (r.get(0)?, r.get(1)?);
        Ok((
            key,
            (
                r.get::<_, String>(2)?,
                r.get::<_, bool>(3)?,
                r.get::<_, bool>(4)?,
            ),
        ))
    })?;
    let asked: BTreeMap<_, _> = rows.collect::<Result<_, _>>()?;
    let mut all = Vec::new();
    for kind in Kind::ALL {
        let windows = windows(kind, from, today);
        let state = |d: &Date| asked.get(&(kind.name().to_string(), d.to_string()));
        // What Garmin does not give for the newest days, it does not give at all.
        let refused = windows
            .first()
            .and_then(state)
            .is_some_and(|(at, _, refused)| *refused && at.as_str() >= began);
        if refused {
            continue;
        }
        let open = windows
            .into_iter()
            .filter(|d| state(d).is_none_or(|(at, settled, _)| !settled && at.as_str() < began));
        all.extend(open.map(|d| (kind, d)));
    }
    all.sort_by_key(|(_, d)| std::cmp::Reverse(*d));
    Ok(all)
}

pub struct Plan {
    pub began: String,
    pub wants: Vec<Want>,
    /// Windows still to fetch, with these.
    pub left: usize,
    starts: Vec<Date>,
}

/// `began` is what the first step of this run answered.
pub fn plan(db: &Connection, began: Option<String>, today: Date) -> Result<Plan> {
    let began = began.unwrap_or_else(now);
    let mut next = pending(db, &began, today)?;
    let left = next.len();
    next.truncate(AT_ONCE);
    let want = |(kind, start): &(Kind, Date)| {
        let end = *start + Duration::days(WINDOW - 1);
        Want {
            kind: *kind,
            from: start.to_string(),
            to: end.min(last_day(*kind, today)).to_string(),
        }
    };
    Ok(Plan {
        began,
        wants: next.iter().map(want).collect(),
        left,
        starts: next.iter().map(|n| n.1).collect(),
    })
}

/// Stores the answers to a plan. An answer that is no JSON ends the run.
pub fn take(
    db: &mut Connection,
    plan: &Plan,
    parts: &[Part],
    stopped: Option<Trouble>,
    today: Date,
) -> Result<(Kept, Option<Trouble>)> {
    let recheck = number(db, "garmin_recheck_days", RECHECK[0])?;
    let mut stopped = stopped;
    let mut kept = Kept::default();
    let change = db.transaction()?;
    let at = now();
    for ((want, start), part) in plan.wants.iter().zip(&plan.starts).zip(parts) {
        let name = start.to_string();
        let mut refused = false;
        match part {
            Part::Refused => refused = true,
            Part::Body(text) if text.trim().is_empty() => {}
            Part::Body(text) => {
                let Ok(mut content) = serde_json::from_str(text) else {
                    stopped = Some(Trouble::OddAnswer);
                    break;
                };
                read::without_places(&mut content);
                let mut found = read::read(want.kind, &content);
                // Only the days that were asked for.
                let asked = want.from.as_str()..=want.to.as_str();
                found.values.retain(|(_, d), _| asked.contains(&d.as_str()));
                let record = Record {
                    source: "api",
                    kind: want.kind,
                    name: &name,
                    known_at: &at,
                    content: &content,
                };
                kept.and(keep(&change, &record, &found)?);
            }
        }
        let end = *start + Duration::days(WINDOW - 1);
        let settled = !refused && end <= today - Duration::days(recheck);
        change.execute(
            "INSERT OR REPLACE INTO fetched (kind, day, at, settled, refused) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![want.kind.name(), name, at, settled, refused],
        )?;
    }
    set(&change, "garmin_try_at", &at)?;
    change.commit()?;
    Ok((kept, stopped))
}

/// Notes how a step ended.
pub fn finish(db: &Connection, left: usize, stopped: Option<Trouble>) -> Result<()> {
    if let Some(trouble) = stopped {
        let code = serde_json::to_value(trouble)?;
        set(db, "garmin_trouble", code.as_str())?;
        return note_event(db, "garmin_failed");
    }
    if left == 0 {
        unset(db, "garmin_trouble")?;
        set(db, "garmin_ok_at", now())?;
        note_event(db, "garmin_synced")?;
    }
    Ok(())
}

/// Asks for all days again at the next run.
pub fn again(db: &Connection) -> Result<()> {
    db.execute("DELETE FROM fetched", [])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_cover_each_day_once() {
        let today = date!(2026 - 12 - 19);
        for kind in Kind::ALL {
            let from = date!(2026 - 01 - 15);
            let all = windows(kind, from, today);
            assert!(*all.last().unwrap() <= from);
            assert!(
                all[0] <= last_day(kind, today)
                    && all[0] + Duration::days(WINDOW) > today - Duration::days(1)
            );
            assert!(all
                .windows(2)
                .all(|w| w[0] - w[1] == Duration::days(WINDOW)));
        }
        // On the first day of a window there is no finished day in it.
        assert_eq!(start_of(ANCHOR), ANCHOR);
        assert_eq!(windows(Kind::Daily, ANCHOR, ANCHOR), []);
        assert_eq!(windows(Kind::Sleep, ANCHOR, ANCHOR), [ANCHOR]);
        assert_eq!(start_of(date!(2023 - 12 - 31)), date!(2023 - 12 - 04));
    }
}
