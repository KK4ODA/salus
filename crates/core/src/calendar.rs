//! Reads appointments from a calendar file (ICS) that the person exported. A
//! calendar holds more than health, so only entries that name the care team or
//! sound like an appointment are shown, and of the others only their number.

use crate::{classify, fault::Result, people};
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::sync::LazyLock;

#[derive(Debug, Default, Serialize)]
pub struct Entry {
    pub calendar_id: String,
    pub title: String,
    pub place: String,
    /// As written in the calendar. Both empty when `utc` is set.
    pub date: String,
    pub time: String,
    /// A moment that only the window can put into this PC's time zone.
    pub utc: Option<String>,
    pub cancelled: bool,
    pub repeats: bool,
    pub person_id: Option<i64>,
    /// The visit that this entry became earlier, or that it seems to be.
    pub visit_id: Option<i64>,
    pub visit_date: Option<String>,
    pub visit_time: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Read {
    pub entries: Vec<Entry>,
    pub others: usize,
}

fn plain(value: &str) -> String {
    let mut out = String::new();
    let mut letters = value.chars();
    while let Some(c) = letters.next() {
        match c {
            '\\' => match letters.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out.trim().chars().take(2000).collect()
}

/// `20261119T094000` as a date and a time.
fn moment(value: &str) -> Option<(String, String)> {
    fn digits(s: Option<&str>) -> Option<&str> {
        s.filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
    }
    let (y, m, d) = (
        digits(value.get(..4))?,
        digits(value.get(4..6))?,
        digits(value.get(6..8))?,
    );
    let date = format!("{y}-{m}-{d}");
    let time = match (digits(value.get(9..11)), digits(value.get(11..13))) {
        (Some(h), Some(min)) => format!("{h}:{min}"),
        _ => String::new(),
    };
    people::valid_date(&date).then_some((date, time))
}

/// The value starts at the first colon that is not inside quotes.
fn parts(line: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    let at = line.find(|c| {
        quoted ^= c == '"';
        c == ':' && !quoted
    })?;
    Some((&line[..at], &line[at + 1..]))
}

fn entries(text: &str) -> Vec<(Entry, String)> {
    // Long lines go on after a line break and a space.
    let text = text
        .replace("\r\n", "\n")
        .replace("\n ", "")
        .replace("\n\t", "");
    let mut all = Vec::new();
    let mut now: Option<(Entry, String)> = None;
    // Alarms inside an appointment have texts of their own.
    let mut inner = 0;
    for line in text.lines() {
        let Some((name, value)) = parts(line) else {
            continue;
        };
        let (name, options) = name.split_once(';').unwrap_or((name, ""));
        let name = name.to_ascii_uppercase();
        match (name.as_str(), value.trim()) {
            ("BEGIN", "VEVENT") => now = Some(Default::default()),
            ("BEGIN", _) if now.is_some() => inner += 1,
            ("END", "VEVENT") => {
                inner = 0;
                all.extend(
                    now.take()
                        .filter(|(e, _)| !e.date.is_empty() || e.utc.is_some()),
                );
            }
            ("END", _) if now.is_some() => inner -= 1,
            _ => {}
        }
        let Some((e, about)) = now.as_mut().filter(|_| inner == 0) else {
            continue;
        };
        match name.as_str() {
            "UID" => e.calendar_id = plain(value),
            // One changed date of a series is an appointment of its own.
            "RECURRENCE-ID" => *about += &format!("\u{1}{}", value.trim()),
            "SUMMARY" => e.title = plain(value),
            "LOCATION" => e.place = plain(value),
            "DESCRIPTION" => *about = format!("{}\n{about}", plain(value)),
            "STATUS" => e.cancelled = value.trim().eq_ignore_ascii_case("CANCELLED"),
            "RRULE" => e.repeats = true,
            "DTSTART" => {
                let Some((date, time)) = moment(value.trim()) else {
                    continue;
                };
                if value.trim().ends_with('Z') && !options.contains("VALUE=DATE") {
                    e.utc = Some(format!("{date}T{time}:00Z"));
                } else {
                    (e.date, e.time) = (date, time);
                }
            }
            _ => {}
        }
    }
    for (e, about) in &mut all {
        if let Some((rest, which)) = about.clone().split_once('\u{1}') {
            e.calendar_id += &format!("/{}", which.trim());
            *about = rest.into();
        }
        if e.title.to_lowercase().starts_with("cancel") {
            e.cancelled = true;
        }
    }
    all
}

/// Appointments since `from`, soonest last.
pub fn read(db: &Connection, text: &str, from: &str) -> Result<Read> {
    static HEALTH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:dr|doctor|physician|clinic|dentist|dental|medical|hospital|cardiolog\w*|dermatolog\w*|endocrin\w*|ophthalmolog\w*|optometr\w*|orthop\w*|neurolog\w*|urolog\w*|gastroenter\w*|oncolog\w*|physical therapy|check-?up|annual physical|blood (?:test|draw|work)|lab work|mri|ct scan|x-?ray|ultrasound|colonoscopy|vaccin\w*|flu shot)\b").unwrap()
    });
    let known = people::known(db)?;
    let practices: Vec<(i64, String)> = db
        .prepare("SELECT id, lower(organization) FROM person WHERE length(organization) > 5")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut out = Read {
        entries: vec![],
        others: 0,
    };
    for (mut e, about) in entries(text) {
        let day = e.utc.as_deref().unwrap_or(&e.date).to_string();
        if day.get(..10).unwrap_or_default() < from {
            out.others += 1;
            continue;
        }
        let whole = format!("{}\n{}\n{about}", e.title, e.place);
        e.person_id = classify::who(&whole, &known).or_else(|| {
            let low = whole.to_lowercase();
            let mut there = practices.iter().filter(|(_, p)| low.contains(p.as_str()));
            match (there.next(), there.next()) {
                (Some(one), None) => Some(one.0),
                _ => None,
            }
        });
        if e.person_id.is_none() && !HEALTH.is_match(&e.title) {
            out.others += 1;
            continue;
        }
        let same = db
            .query_row(
                "SELECT id, date, time FROM visit WHERE calendar_id = ?1 AND ?1 <> ''
                 UNION ALL
                 SELECT id, date, time FROM visit WHERE calendar_id IS NULL AND date = ?2 AND person_id = ?3 LIMIT 1",
                params![e.calendar_id, day.get(..10), e.person_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((id, date, time)) = same {
            (e.visit_id, e.visit_date, e.visit_time) = (Some(id), Some(date), Some(time));
        }
        out.entries.push(e);
    }
    let when = |e: &Entry| e.utc.clone().unwrap_or(format!("{}T{}", e.date, e.time));
    out.entries.sort_by_key(when);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::entries;

    #[test]
    fn understands_common_calendar_files() {
        let all = entries(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Cardiology\\, Dr. O\r\n sei\r\nDTSTART;TZID=\"Eastern: US\":20261119T094000\r\n\
             BEGIN:VALARM\r\nDESCRIPTION:Reminder\r\nEND:VALARM\r\nLOCATION:Suite 4\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:b\r\nDTSTART:20261202T143000Z\r\nSTATUS:CANCELLED\r\nRECURRENCE-ID:20261201T1\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:c\r\nDTSTART;VALUE=DATE:20270108\r\nRRULE:FREQ=YEARLY\r\nEND:VEVENT\r\n\
             BEGIN:VEVENT\r\nUID:d\r\nDTSTART:nonsense\r\nEND:VEVENT\r\nEND:VCALENDAR",
        );
        let e: Vec<_> = all.iter().map(|a| &a.0).collect();
        assert_eq!(e.len(), 3);
        assert_eq!(
            (e[0].title.as_str(), e[0].place.as_str()),
            ("Cardiology, Dr. Osei", "Suite 4")
        );
        assert_eq!(e[1].utc.as_deref(), Some("2026-12-02T14:30:00Z"));
        assert!(e[1].cancelled && e[1].calendar_id == "b/20261201T1");
        assert_eq!((e[2].date.as_str(), e[2].time.as_str()), ("2027-01-08", ""));
        assert!(e[2].repeats);
    }
}
