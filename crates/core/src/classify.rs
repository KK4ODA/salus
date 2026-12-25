//! Fixed rules that propose what a document is, its date and who wrote it. Every
//! proposal carries the words it rests on. Where two readings compete, the rules
//! propose nothing.

use regex::Regex;
use serde::Serialize;
use std::{collections::BTreeSet, sync::LazyLock};
use time::{Date, Month};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Read {
    pub value: String,
    /// Counted from 1. `None` when it came from the file name.
    pub page: Option<u32>,
    pub quote: String,
}

#[derive(Default, Debug)]
pub struct Proposal {
    pub kind: Option<Read>,
    pub title: Option<Read>,
    pub date: Option<Read>,
    /// The value is the person's number.
    pub person: Option<Read>,
}

/// Code, words that name such a document in a heading, words that hint at it.
/// The window holds the names people see.
const KINDS: &[(&str, &[&str], &[&str])] = &[
    (
        "visit_summary",
        &[
            "after-visit summary",
            "after visit summary",
            "visit summary",
            "clinical summary",
        ],
        &["what we discussed", "your next steps", "today's visit"],
    ),
    (
        "discharge",
        &["discharge summary", "discharge instructions"],
        &["admission date", "discharge date", "hospital course"],
    ),
    (
        "pathology",
        &[
            "pathology report",
            "surgical pathology",
            "dermatopathology",
            "cytology report",
        ],
        &[
            "gross description",
            "microscopic description",
            "final diagnosis",
            "specimen submitted",
        ],
    ),
    (
        "lab",
        &[
            "laboratory report",
            "laboratory results",
            "lab results",
            "lipid panel",
            "metabolic panel",
            "blood count",
            "test results",
            "blood work",
        ],
        &[
            "reference interval",
            "reference range",
            "specimen",
            "mg/dl",
            "collected",
        ],
    ),
    (
        "imaging",
        &[
            "radiology report",
            "echocardiogram",
            "x-ray",
            "mri",
            "ct scan",
            "computed tomography",
            "ultrasound",
            "mammogram",
            "imaging report",
            "dxa",
        ],
        &["impression", "technique", "comparison", "contrast"],
    ),
    (
        "procedure",
        &[
            "procedure report",
            "operative report",
            "operative note",
            "colonoscopy",
            "endoscopy",
            "procedure note",
        ],
        &["anesthesia", "preoperative", "postoperative", "sedation"],
    ),
    (
        "immunization",
        &[
            "immunization record",
            "vaccination record",
            "immunization history",
            "vaccine administration",
        ],
        &["lot number", "vaccine", "dose 1"],
    ),
    (
        "medication",
        &["medication list", "current medications", "prescription"],
        &["refills", "dispense", "take one tablet", "pharmacy"],
    ),
    (
        "referral",
        &["referral"],
        &["referred to", "referring provider", "reason for referral"],
    ),
    (
        "note",
        &[
            "progress note",
            "clinic note",
            "office visit",
            "consultation",
            "clinic letter",
            "history and physical",
        ],
        &[
            "assessment and plan",
            "chief complaint",
            "history of present illness",
            "review of systems",
            "assessment",
            "dear dr",
        ],
    ),
    (
        "message",
        &["portal message", "secure message"],
        &[
            "you have a new message",
            "sent through",
            "reply to this message",
        ],
    ),
    (
        "billing",
        &[
            "explanation of benefits",
            "statement of account",
            "billing statement",
            "invoice",
        ],
        &[
            "amount due",
            "claim number",
            "deductible",
            "you may owe",
            "balance due",
        ],
    ),
];

pub fn is_kind(code: &str) -> bool {
    code.is_empty() || code == "other" || KINDS.iter().any(|(k, ..)| *k == code)
}

const HEADING_LINES: usize = 12;

fn has(line: &str, phrase: &str) -> bool {
    line.match_indices(phrase).any(|(at, _)| {
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        edge(line[..at].chars().next_back()) && edge(line[at + phrase.len()..].chars().next())
    })
}

fn quote(line: &str) -> String {
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= 160 {
        return line;
    }
    line.chars().take(159).chain(['…']).collect()
}

fn kind(pages: &[String]) -> (Option<Read>, Option<Read>) {
    // A letterhead can hold the words of a report: Example Endoscopy Center.
    static LETTERHEAD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:center|centre|hospital|associates|laboratories|group|pharmacy|llc|inc|avenue|ave|street|road|suite)\b").unwrap()
    });
    let Some(first) = pages.first() else {
        return (None, None);
    };
    let heading: Vec<&str> = first
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(HEADING_LINES)
        .collect();
    let everything = pages
        .iter()
        .take(5)
        .map(|p| p.to_lowercase())
        .collect::<Vec<_>>()
        .join("\n");
    let mut scores: Vec<(usize, &str, Option<&str>)> = KINDS
        .iter()
        .map(|(code, names, hints)| {
            // A long line is a sentence that mentions a report, not its heading.
            let named = heading.iter().position(|l| {
                let l = l.trim().to_lowercase();
                l.chars().count() <= 70
                    && !LETTERHEAD.is_match(&l)
                    && names.iter().any(|n| has(&l, n))
            });
            let mentions = names.iter().filter(|n| has(&everything, n)).count();
            let hinted = hints.iter().filter(|h| has(&everything, h)).count();
            // The first heading outweighs later ones.
            let score = named.map_or(0, |at| 30 - at) + 2 * mentions.min(2) + 2 * hinted;
            (score, *code, named.map(|at| heading[at]))
        })
        .collect();
    scores.sort_by_key(|s| std::cmp::Reverse(s.0));
    let (best, next) = (&scores[0], &scores[1]);
    if best.0 < 4 || best.0 == next.0 {
        return (None, None);
    }
    let read = |value: &str, line: &str| Read {
        value: value.into(),
        page: Some(1),
        quote: quote(line),
    };
    match best.2 {
        Some(line) => (
            Some(read(best.1, line)),
            Some(read(&title_case(line), line)),
        ),
        None => {
            let hints = KINDS
                .iter()
                .find(|(k, ..)| *k == best.1)
                .map_or(&[][..], |(_, _, h)| h);
            let line = first
                .lines()
                .find(|l| hints.iter().any(|h| has(&l.to_lowercase(), h)));
            (Some(read(best.1, line.unwrap_or_default())), None)
        }
    }
}

/// Headings often come in capitals, which are hard to scan in a list.
fn title_case(line: &str) -> String {
    let line = quote(line);
    let line = line.trim_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '#' | '*' | '-'));
    if line.chars().any(char::is_lowercase) {
        return line.into();
    }
    // Short words such as MRI or CT are names, not shouting.
    let words = line.split(' ').enumerate().map(|(i, w)| {
        if ["MRI", "CT", "DXA", "PET", "ECG", "EKG", "CBC", "TSH", "PCP"].contains(&w) {
            return w.to_string();
        }
        let low = w.to_lowercase();
        let mut letters = low.chars();
        match letters.next() {
            Some(c) if i == 0 => c.to_uppercase().chain(letters).collect(),
            _ => low,
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

struct FoundDate {
    date: Date,
    page: u32,
    line: String,
    rank: u8,
}

const MONTHS: &str = "jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|june?|july?|aug(?:ust)?|sept?(?:ember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?";

/// Every date in a line, with the text that leads up to it.
fn dates_in(line: &str) -> Vec<(&str, Date)> {
    static SHAPES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(
            r"(?ix)\b(?:
              (?P<y1>(?:19|20)\d\d)[-/.](?P<m1>\d\d?)[-/.](?P<d1>\d\d?)
            | (?P<m2>\d\d?)[-/](?P<d2>\d\d?)[-/](?P<y2>(?:19|20)?\d\d)
            | (?P<d3>\d\d?)(?:st|nd|rd|th)?[\ -](?P<m3>{MONTHS})\.?,?[\ -](?P<y3>(?:19|20)\d\d)
            | (?P<m4>{MONTHS})\.?\ (?P<d4>\d\d?)(?:st|nd|rd|th)?,?\ (?P<y4>(?:19|20)\d\d)
            )(?:\b|T)"
        ))
        .unwrap()
    });
    let month = |s: &str| -> Option<u8> {
        s.parse().ok().or_else(|| {
            let three = s.get(..3)?.to_lowercase();
            let names = [
                "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
            ];
            names.iter().position(|n| *n == three).map(|i| i as u8 + 1)
        })
    };
    SHAPES
        .captures_iter(line)
        .filter_map(|c| {
            let (y, m, d) = (1..=4).find_map(|i| {
                let part = |p: &str| c.name(&format!("{p}{i}")).map(|m| m.as_str());
                Some((part("y")?, part("m")?, part("d")?))
            })?;
            let mut year: i32 = y.parse().ok()?;
            if y.len() == 2 {
                year += if year > 50 { 1900 } else { 2000 };
            }
            let month = Month::try_from(month(m)?).ok()?;
            let date = Date::from_calendar_date(year, month, d.parse().ok()?).ok()?;
            Some((c.get(0)?.range(), date))
        })
        .scan(0, |last, (at, date)| {
            let before = &line[*last..at.start];
            *last = at.end;
            Some((before, date))
        })
        .collect()
}

/// `2026-11-19`, whichever common way it was written.
pub fn iso(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        date.month() as u8,
        date.day()
    )
}

fn date(pages: &[String], file: &str, today: Date) -> Option<Read> {
    static OURS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)date of (?:visit|service|procedure|exam|study|encounter|discharge)|(?:visit|service|exam|study|encounter|collection|procedure|discharge|admission) date|collected|performed|date collected|visit:|^\s*date\b").unwrap()
    });
    // Printed, reported and similar dates say when a paper was made.
    static LATER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)print|report|generated|received|signed|sent|request|updated|page \d")
            .unwrap()
    });
    static NEVER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)birth|\bdob\b|\bborn\b|\bnext\b|follow.?up|return|expir|\bdue\b|since|started|previous|comparison|schedul|effective|appointment").unwrap()
    });
    let mut found = Vec::new();
    for (number, page) in pages.iter().enumerate().take(5) {
        let mut before = "";
        for line in page.lines().filter(|l| !l.trim().is_empty()) {
            for (lead, date) in dates_in(line) {
                if date > today || date.year() < 1920 {
                    continue;
                }
                let near = lead.rsplit(['.', ';', '|']).next().unwrap_or_default();
                // Forms often put the label on the line above.
                let label = if near.trim().is_empty() { before } else { near };
                let rank = match label {
                    l if NEVER.is_match(l) => continue,
                    l if OURS.is_match(l) => 0,
                    l if LATER.is_match(l) => 2,
                    _ => 1,
                };
                found.push(FoundDate {
                    date,
                    page: number as u32 + 1,
                    line: quote(line),
                    rank,
                });
            }
            before = line;
        }
    }
    let best = found.iter().map(|f| f.rank).min();
    let chosen: Vec<&FoundDate> = found.iter().filter(|f| Some(f.rank) == best).collect();
    let distinct: BTreeSet<Date> = chosen.iter().map(|f| f.date).collect();
    if let (1, Some(f)) = (distinct.len(), chosen.first()) {
        return Some(Read {
            value: iso(f.date),
            page: Some(f.page),
            quote: f.line.clone(),
        });
    }
    let spaced = file.replace('_', " ");
    let named = dates_in(&spaced);
    match named.as_slice() {
        [(_, d)] if *d <= today => Some(Read {
            value: iso(*d),
            page: None,
            quote: quote(file),
        }),
        // A labelled date counts even when a second one follows, because
        // summaries repeat earlier visits further down.
        _ if best == Some(0) => chosen.first().map(|f| Read {
            value: iso(f.date),
            page: Some(f.page),
            quote: f.line.clone(),
        }),
        _ => None,
    }
}

/// First and last name in lower case, without titles and degrees.
pub fn name_parts(name: &str) -> Option<(String, String)> {
    static EXTRAS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b(?i:dr|prof|doctor|professor|mr|mrs|ms)\b\.?|,?\s*\b(?:M\.?D|D\.?O|P[hH]\.?D|N\.?P|P\.?A(?:-C)?|R\.?N|DDS|DMD|DPT|OD|FACC|FACP|FAAD|FNP(?:-C|-BC)?|MSN|MPH|MBBS|APRN|LCSW|RD)\b\.?").unwrap()
    });
    let name = EXTRAS.replace_all(name, " ").to_lowercase();
    let turned = match name.split_once(',') {
        Some((last, first)) if !first.trim().is_empty() => format!("{first} {last}"),
        _ => name.replace(',', " "),
    };
    let words: Vec<&str> = turned
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphabetic))
        .collect();
    match words.as_slice() {
        [first, .., last] => Some((first.to_string(), last.to_string())),
        _ => None,
    }
}

pub struct Known {
    pub id: i64,
    pub name: String,
    pub is_pcp: bool,
}

fn person(pages: &[String], people: &[Known]) -> Option<Read> {
    // Many documents name the primary care doctor, or who got a copy.
    static ASIDE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\bpcp\b|primary care|\bcc\b|copy to|copies to|referring|referred by|dear dr",
        )
        .unwrap()
    });
    let mut full: Vec<(i64, bool, Read)> = Vec::new();
    for known in people {
        let Some((first, last)) = name_parts(&known.name) else {
            continue;
        };
        let (f, l) = (regex::escape(&first), regex::escape(&last));
        let pattern = format!(r"(?i)\b{f}\s+(?:[\w.]+\s+)?{l}\b|\b{l},\s*{f}\b|\bdr\.?\s+{l}\b");
        let Ok(pattern) = Regex::new(&pattern) else {
            continue;
        };
        let lines = pages
            .iter()
            .enumerate()
            .flat_map(|(n, p)| p.lines().map(move |l| (n as u32 + 1, l)));
        let hits: Vec<(u32, &str)> = lines.filter(|(_, l)| pattern.is_match(l)).collect();
        let main = hits.iter().find(|(_, l)| !ASIDE.is_match(l));
        if let Some((page, line)) = main.or(hits.first()) {
            let read = Read {
                value: known.id.to_string(),
                page: Some(*page),
                quote: quote(line),
            };
            full.push((known.id, main.is_some(), read));
        }
    }
    let main: Vec<_> = full.iter().filter(|f| f.1).collect();
    match (main.as_slice(), full.as_slice()) {
        ([one], _) => Some(one.2.clone()),
        ([], [one]) => Some(one.2.clone()),
        // With two, the one who is not the primary care doctor saw the patient.
        ([a, b], _) => {
            let pcp = |id: i64| people.iter().any(|p| p.id == id && p.is_pcp);
            match (pcp(a.0), pcp(b.0)) {
                (true, false) => Some(b.2.clone()),
                (false, true) => Some(a.2.clone()),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The person that a short text is about.
pub fn who(text: &str, people: &[Known]) -> Option<i64> {
    person(&[text.into()], people)?.value.parse().ok()
}

pub fn propose(pages: &[String], file: &str, people: &[Known], today: Date) -> Proposal {
    let (kind, title) = kind(pages);
    Proposal {
        kind,
        title,
        date: date(pages, file, today),
        person: person(pages, people),
    }
}

/// `AVS_2026-11-19 (1).pdf` becomes `AVS 2026-11-19`.
pub fn title_from_file(name: &str) -> String {
    static COPY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\(\d+\)$").unwrap());
    let stem = name
        .rsplit_once('.')
        .map_or(name, |(s, _)| s)
        .replace('_', " ");
    let stem = COPY.replace(stem.trim(), "");
    if stem.is_empty() {
        name.into()
    } else {
        quote(&stem)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date as day;

    const TODAY: Date = day!(2026 - 12 - 20);

    fn people() -> Vec<Known> {
        [
            (1, "Dr. Helen Abara", true),
            (2, "Daniel Osei, MD", false),
            (3, "Raman, Priya", false),
        ]
        .map(|(id, name, is_pcp)| Known {
            id,
            name: name.into(),
            is_pcp,
        })
        .into()
    }

    fn read(text: &str, file: &str) -> Proposal {
        propose(&[text.into()], file, &people(), TODAY)
    }

    fn value(read: &Option<Read>) -> &str {
        read.as_ref().map_or("", |r| &r.value)
    }

    #[test]
    fn reads_a_visit_summary() {
        let p = read(
            "Northgate Heart Institute\nAFTER-VISIT SUMMARY\nRobin Vale   Date of birth: 04/02/1971\n\
             Date of visit: 11/19/2026\nSeen by: Daniel Osei, MD\nPCP: Helen Abara, MD\n\
             Laboratory: lipid panel ordered\nNext appointment: 05/20/2027",
            "download.pdf",
        );
        assert_eq!(value(&p.kind), "visit_summary");
        assert_eq!(value(&p.title), "After-visit summary");
        assert_eq!(value(&p.date), "2026-11-19");
        assert_eq!(p.date.unwrap().quote, "Date of visit: 11/19/2026");
        assert_eq!(value(&p.person), "2");
    }

    #[test]
    fn understands_common_ways_to_write_a_date() {
        for text in [
            "2026-11-19",
            "11/19/2026",
            "11/19/26",
            "19 November 2026",
            "Nov. 19, 2026",
            "November 19th, 2026",
            "19-Nov-2026",
            "2026-11-19T08:30",
        ] {
            assert_eq!(
                value(&read(&format!("Collected: {text}"), "").date),
                "2026-11-19",
                "{text}"
            );
        }
        assert_eq!(value(&read("Collected: 13/45/2026", "").date), "");
    }

    #[test]
    fn never_takes_a_birth_date_or_a_future_date() {
        assert_eq!(value(&read("Date of birth\n04/02/1971", "").date), "");
        assert_eq!(value(&read("DOB: 04/02/1971  MRN 55", "").date), "");
        assert_eq!(value(&read("Return on 05/20/2027", "").date), "");
        assert_eq!(
            value(&read("Printed 12/01/2026\nDate of service 03/04/2025", "").date),
            "2025-03-04"
        );
    }

    #[test]
    fn proposes_nothing_when_readings_compete() {
        assert_eq!(value(&read("Seen 03/04/2025 and 05/06/2025", "").date), "");
        assert_eq!(
            value(&read("Seen 03/04/2025 and 05/06/2025", "scan_2025-05-06.pdf").date),
            "2025-05-06"
        );
        let p = read("Discussed with Dr. Osei and Dr. Raman", "");
        assert_eq!(p.person, None);
        assert_eq!(read("Nothing to see", "").kind, None);
    }

    #[test]
    fn finds_people_however_they_are_written() {
        for text in ["Daniel K. Osei", "OSEI, DANIEL", "Dr Osei", "dr. osei"] {
            assert_eq!(value(&read(text, "").person), "2", "{text}");
        }
        assert_eq!(
            value(&read("Priya Raman\nPrimary care: Helen Abara", "").person),
            "3"
        );
        assert_eq!(value(&read("Primary care: Helen Abara", "").person), "1");
        assert_eq!(value(&read("Oseid", "").person), "");
        assert_eq!(
            name_parts("Prof. Ana María López-Ruiz, MD, PhD"),
            Some(("ana".into(), "lópez-ruiz".into()))
        );
        assert_eq!(name_parts("Cardiology"), None);
    }

    #[test]
    fn makes_titles_from_file_names() {
        assert_eq!(title_from_file("AVS_2026-11-19 (1).pdf"), "AVS 2026-11-19");
        assert_eq!(title_from_file(".pdf"), ".pdf");
    }
}
