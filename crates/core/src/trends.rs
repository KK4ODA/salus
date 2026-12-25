//! Measurements over time. Everything here is arithmetic that a person can check:
//! means, a median, and how many days are behind them. Salus never says whether a
//! number is good, and never that one thing caused another.

use crate::{
    fault::{Fault, Result},
    garmin::METRICS,
    store::now,
    updates::day,
};
use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use time::{Date, Duration};

/// A mean of seven days needs at least this many of them.
const MOST_OF_A_WEEK: usize = 4;
/// What is usual comes from this many days before the last week.
const USUAL: i64 = 84;
const USUAL_NEEDS: usize = 28;
/// Days before and after an event that can be compared.
pub const SPANS: [i64; 3] = [14, 30, 60];

struct Point {
    value: f64,
    from_api: bool,
    /// What Garmin said about this day before.
    before: Option<f64>,
}

type Points = BTreeMap<Date, Point>;

fn points(db: &Connection, metric: &str, from: Date, to: Date) -> Result<Points> {
    let mut query = db.prepare(
        "SELECT r.day, r.value, c.source = 'api',
           (SELECT value FROM reading_before b WHERE b.maker = r.maker AND b.metric = r.metric AND b.day = r.day
            ORDER BY known_at DESC, id DESC LIMIT 1)
         FROM reading r JOIN record c ON c.id = r.record_id
         WHERE r.maker = 'garmin' AND r.metric = ?1 AND r.day BETWEEN ?2 AND ?3",
    )?;
    let mut rows = query.query(params![metric, from.to_string(), to.to_string()])?;
    let mut all = Points::new();
    while let Some(r) = rows.next()? {
        let point = Point {
            value: r.get(1)?,
            from_api: r.get(2)?,
            before: r.get(3)?,
        };
        all.insert(day(&r.get::<_, String>(0)?)?, point);
    }
    Ok(all)
}

#[derive(Debug, PartialEq, Serialize)]
struct Mean {
    value: Option<f64>,
    days: usize,
}

fn mean(points: &Points, from: Date, to: Date) -> Mean {
    if from > to {
        return Mean {
            value: None,
            days: 0,
        };
    }
    let (sum, days) = points
        .range(from..=to)
        .fold((0.0, 0), |(sum, n), (_, p)| (sum + p.value, n + 1));
    Mean {
        value: (days > 0).then(|| round(sum / days as f64)),
        days,
    }
}

fn round(n: f64) -> f64 {
    (n * 1000.0).round() / 1000.0
}

/// The middle, and the range that holds the middle half of the days.
fn usual(points: &Points, from: Date, to: Date) -> Value {
    let mut values: Vec<f64> = points.range(from..=to).map(|(_, p)| p.value).collect();
    if values.len() < USUAL_NEEDS {
        return Value::Null;
    }
    values.sort_by(f64::total_cmp);
    let at = |part: f64| {
        let place = part * (values.len() - 1) as f64;
        let (low, high) = (
            values[place.floor() as usize],
            values[place.ceil() as usize],
        );
        round(low + (high - low) * place.fract())
    };
    json!({ "low": at(0.25), "middle": at(0.5), "high": at(0.75), "days": values.len() })
}

fn days(count: i64) -> Duration {
    Duration::days(count)
}

/// Every measurement between two days, for the charts.
pub fn trends(db: &Connection, from: &str, to: &str) -> Result<Value> {
    let (from, to) = (day(from)?, day(to)?);
    if from > to || to - from > days(366 * 20) {
        return Err(Fault::Invalid);
    }
    let mut metrics = Vec::new();
    for (metric, _) in METRICS {
        let all = points(db, metric, from.min(to - days(USUAL + 6)) - days(6), to)?;
        let Some((latest, _)) = all.last_key_value() else {
            continue;
        };
        let values: Vec<_> = all
            .range(from..)
            .map(|(d, p)| json!([d.to_string(), p.value, p.from_api, p.before]))
            .collect();
        let mut averages = Vec::new();
        let mut d = from;
        while d <= *latest {
            let week = mean(&all, d - days(6), d);
            if week.days >= MOST_OF_A_WEEK {
                averages.push(json!([d.to_string(), week.value]));
            }
            d += days(1);
        }
        let week = mean(&all, to - days(6), to);
        metrics.push(json!({
            "metric": metric,
            "values": values,
            "averages": averages,
            "latest": { "day": latest.to_string(), "value": all[latest].value },
            "week": week,
            "usual": usual(&all, to - days(USUAL + 6), to - days(7)),
        }));
    }
    Ok(json!({
        "metrics": metrics,
        "sessions": sessions(db, from, to)?,
        "events": events(db, from, to)?,
    }))
}

fn sessions(db: &Connection, from: Date, to: Date) -> Result<Vec<Value>> {
    let mut query = db.prepare(
        "SELECT day, time, what, seconds, metres, heart_avg, heart_max FROM session
         WHERE day BETWEEN ?1 AND ?2 ORDER BY day DESC, time DESC",
    )?;
    let rows = query.query_map([from.to_string(), to.to_string()], |r| {
        Ok(json!({
            "day": r.get::<_, String>(0)?, "time": r.get::<_, String>(1)?, "what": r.get::<_, String>(2)?,
            "seconds": r.get::<_, Option<f64>>(3)?, "metres": r.get::<_, Option<f64>>(4)?,
            "heart_avg": r.get::<_, Option<f64>>(5)?, "heart_max": r.get::<_, Option<f64>>(6)?,
        }))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// What the person can compare around: visits that were not cancelled, filed
/// reports of procedures and hospital stays, and their own marks. Newest first.
pub fn events(db: &Connection, from: Date, to: Date) -> Result<Vec<Value>> {
    let mut query = db.prepare(
        "SELECT 'visit' AS source, v.id, v.date AS day,
           coalesce(nullif(v.reason, ''), nullif(p.name, ''), nullif(p.organization, ''), '') AS text
         FROM visit v LEFT JOIN person p ON p.id = v.person_id
         WHERE v.state <> 'cancelled' AND v.date BETWEEN ?1 AND ?2
         UNION ALL
         SELECT 'document', id, date, title FROM document
         WHERE filed_at IS NOT NULL AND kind IN ('procedure', 'discharge') AND date BETWEEN ?1 AND ?2
         UNION ALL
         SELECT 'mark', id, day, text FROM mark WHERE day BETWEEN ?1 AND ?2
         ORDER BY 3 DESC, 1, 2",
    )?;
    let rows = query.query_map([from.to_string(), to.to_string()], |r| {
        Ok(json!({
            "source": r.get::<_, String>(0)?, "id": r.get::<_, i64>(1)?,
            "day": r.get::<_, String>(2)?, "text": r.get::<_, String>(3)?,
        }))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Means of the days before and after a day. The day itself belongs to neither.
pub fn compare(db: &Connection, around: &str, span: i64, today: &str) -> Result<Value> {
    let (around, today) = (day(around)?, day(today)?);
    if !SPANS.contains(&span) || around > today {
        return Err(Fault::Invalid);
    }
    let first = around - days(span);
    // Today is not over yet.
    let last = (around + days(span)).min(today - days(1));
    let after_days = (last - around).whole_days().max(0);
    let mut metrics = Vec::new();
    for (metric, _) in METRICS {
        let all = points(db, metric, first, around + days(span))?;
        let before = mean(&all, first, around - days(1));
        let after = mean(&all, around + days(1), last);
        if before.days + after.days == 0 {
            continue;
        }
        // Fewer than a third of the days say too little.
        let least = (span as usize).div_ceil(3);
        metrics.push(json!({
            "metric": metric,
            "enough": before.days >= least && after.days >= least,
            "before": before, "after": after,
        }));
    }
    Ok(json!({
        "first": first.to_string(), "last": last.to_string(), "after_days": after_days,
        "metrics": metrics,
        "events": events(db, first, last)?,
    }))
}

pub fn save_mark(db: &Connection, on: &str, text: &str) -> Result<i64> {
    let text = text.trim();
    let on = day(on)?;
    if text.is_empty() || text.chars().count() > 200 || text.contains('\n') {
        return Err(Fault::Invalid);
    }
    db.execute(
        "INSERT INTO mark (day, text, added_at) VALUES (?1, ?2, ?3)",
        params![on.to_string(), text, now()],
    )?;
    Ok(db.last_insert_rowid())
}

pub fn remove_mark(db: &Connection, id: i64) -> Result<()> {
    match db.execute("DELETE FROM mark WHERE id = ?1", [id])? {
        0 => Err(Fault::NotFound),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    fn some(values: &[(Date, f64)]) -> Points {
        let point = |value| Point {
            value,
            from_api: false,
            before: None,
        };
        values.iter().map(|(d, v)| (*d, point(*v))).collect()
    }

    #[test]
    fn means_count_only_days_with_a_value() {
        let all = some(&[
            (date!(2026 - 11 - 01), 10.0),
            (date!(2026 - 11 - 03), 20.0),
            (date!(2026 - 11 - 09), 90.0),
        ]);
        let mean = mean(&all, date!(2026 - 11 - 01), date!(2026 - 11 - 07));
        assert_eq!((mean.value, mean.days), (Some(15.0), 2));
    }

    #[test]
    fn what_is_usual_needs_four_weeks() {
        let first = date!(2026 - 01 - 01);
        let month: Vec<_> = (0..29).map(|n| (first + days(n), n as f64)).collect();
        let last = first + days(28);
        assert_eq!(
            usual(&some(&month), first, last),
            json!({ "low": 7.0, "middle": 14.0, "high": 21.0, "days": 29 })
        );
        assert_eq!(usual(&some(&month[..27]), first, last), Value::Null);
    }
}
