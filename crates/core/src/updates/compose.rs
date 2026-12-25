//! Fills a text with what there is to tell. Lines about nothing are left out.

use super::{Line, Recipient};
use crate::{fault::Result, people::Visit, store::setting};
use regex::Regex;
use rusqlite::Connection;
use std::{collections::HashMap, sync::LazyLock};

const BLOCK: &str = "{each visit}";
const END: &str = "{end}";
/// Names for one visit, then names for the whole message.
const OF_VISIT: [&str; 11] = [
    "specialist",
    "specialty",
    "date",
    "reason",
    "findings",
    "changes",
    "tests",
    "results",
    "plan",
    "for_pcp",
    "missing",
];
const OF_ALL: [&str; 6] = ["doctor", "copied", "earlier", "pending", "files", "name"];

pub const STANDARD: &str = "Hello {doctor},

As requested, I want to keep you informed about my recent specialist visit.
{copied}
{earlier}

{each visit}
Specialist: {specialist}
Date of visit: {date}
Reason for visit: {reason}
Findings and assessment: {findings}
Changes in treatment: {changes}
Tests ordered: {tests}
Results: {results}
Follow-up plan: {plan}
For your attention: {for_pcp}
{missing}
{end}

{pending}
{files}

{name}";

const BRIEF: &str = "Hello {doctor},

{earlier}
{copied}

{each visit}
A short update after my visit with {specialist} on {date}.
Changes in treatment: {changes}
Results: {results}
Tests ordered: {tests}
Follow-up plan: {plan}
For your attention: {for_pcp}
{missing}
{end}

{files}

{name}";

const RESULTS: &str = "Hello {doctor},

{earlier}
{copied}

{each visit}
New information after my visit with {specialist} on {date}.
Results: {results}
Changes in treatment: {changes}
For your attention: {for_pcp}
{end}

{pending}
{files}

{name}";

static NAMES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{([a-z_ ]+)\}").unwrap());

pub fn template(db: &Connection, style: &str) -> Result<String> {
    Ok(match style {
        "brief" => BRIEF.into(),
        "results" => RESULTS.into(),
        "own" => setting(db, "update_template")?.unwrap_or(STANDARD.into()),
        // The detailed one names the source of each statement.
        _ => STANDARD.into(),
    })
}

/// Whether a text of the person's own can be filled for any number of visits.
pub fn is_template(text: &str) -> bool {
    let Some((before, block, after)) = parts(text) else {
        return false;
    };
    let only = |text: &str, names: &[&[&str]]| {
        NAMES
            .captures_iter(text)
            .all(|c| names.iter().any(|n| n.contains(&&c[1])))
    };
    text.len() < 10_000
        && only(before, &[&OF_ALL])
        && only(after, &[&OF_ALL])
        && only(block, &[&OF_VISIT, &OF_ALL])
}

fn parts(text: &str) -> Option<(&str, &str, &str)> {
    let (before, rest) = text.split_once(BLOCK)?;
    let (block, after) = rest.split_once(END)?;
    Some((before, block, after))
}

type Values = HashMap<&'static str, String>;

fn fill(text: &str, values: &[&Values]) -> String {
    let value = |name: &str| {
        values
            .iter()
            .find_map(|v| v.get(name))
            .map_or("", String::as_str)
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let names: Vec<_> = NAMES.captures_iter(line).collect();
        if !names.is_empty() && names.iter().all(|c| value(&c[1]).is_empty()) {
            continue;
        }
        // In one pass, so that braces inside a record stay what they are.
        out.push(
            NAMES
                .replace_all(line, |c: &regex::Captures| value(&c[1]).to_string())
                .into_owned(),
        );
    }
    out.join("\n")
}

fn tidy(text: &str) -> String {
    static GAPS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]*\n(?:[ \t]*\n)+").unwrap());
    GAPS.replace_all(text.trim(), "\n\n").into_owned()
}

/// `19 November 2026`, which reads the same on both sides of the Atlantic.
pub fn long_day(iso: &str) -> String {
    super::day(iso).map_or(String::new(), |d| {
        format!("{} {} {}", d.day(), d.month(), d.year())
    })
}

/// How to address someone: `Dr. Abara` for `Helen Abara, MD`.
pub fn address(name: &str) -> String {
    static DOCTOR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^dr\b\.?|\b(?:M\.?D|D\.?O|DMD|DDS|DPM)\b").unwrap());
    static DEGREES: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(?:dr\b\.?\s*)|,.*$").unwrap());
    let plain = DEGREES.replace_all(name.trim(), "");
    match plain.split_whitespace().next_back() {
        Some(last) if DOCTOR.is_match(name) && last.chars().count() > 1 => format!("Dr. {last}"),
        _ => plain.trim().into(),
    }
}

/// Where a line stands, for the detailed style and for results.
pub type Titles = HashMap<i64, (String, String)>;

fn titled(titles: &Titles, id: Option<i64>) -> Option<String> {
    let (title, date) = titles.get(&id?)?;
    Some(match long_day(date) {
        d if d.is_empty() => title.clone(),
        d => format!("{title}, {d}"),
    })
}

fn listed(items: Vec<String>) -> String {
    match items.as_slice() {
        [] => String::new(),
        [one] if !one.contains('\n') => one.clone(),
        _ => format!(
            "\n{}",
            items
                .iter()
                .map(|i| format!("- {i}"))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    }
}

/// `waiting` holds the tests that have no result yet.
fn values(
    visit: &Visit,
    lines: &[&Line],
    titles: &Titles,
    waiting: &[(i64, String)],
    sources: bool,
) -> Values {
    let of = |part: &str| -> Vec<&&Line> {
        lines
            .iter()
            .filter(|l| l.visit_id == visit.id && l.part == part)
            .collect()
    };
    let say = |part: &str| {
        let items = of(part).into_iter().map(|l| {
            let mut text = l.text.clone();
            if l.origin == "you" && ["findings", "changes", "plan"].contains(&part) {
                text = format!("My own note: {text}");
            }
            if part == "tests" && waiting.contains(&(visit.id, l.text.clone())) {
                text += " (no result yet)";
            }
            match titled(titles, l.document_id).filter(|_| sources) {
                Some(source) => format!("{text} [{source}]"),
                None => text,
            }
        });
        listed(items.collect())
    };
    let mut reports: Vec<(Option<i64>, Vec<&str>)> = Vec::new();
    for l in of("results") {
        match reports.iter_mut().find(|r| r.0 == l.document_id) {
            Some(r) => r.1.push(&l.text),
            None => reports.push((l.document_id, vec![&l.text])),
        }
    }
    let reports = reports.into_iter().map(|(id, all)| {
        let title = titled(titles, id).unwrap_or("Report".into());
        match all.as_slice() {
            [one] => format!("{title}: {one}"),
            _ => format!(
                "{title}:\n{}",
                all.iter()
                    .map(|t| format!("  {t}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        }
    });
    let specialty = visit.specialty.clone().unwrap_or_default();
    // Cardiology becomes cardiology. ENT stays.
    let mut letters = specialty.chars();
    let low = match letters.next() {
        Some(first) if letters.clone().all(|c| !c.is_uppercase()) => {
            first.to_lowercase().chain(letters).collect()
        }
        _ => specialty.clone(),
    };
    let person = visit.person.clone().unwrap_or_default();
    HashMap::from([
        (
            "specialist",
            match (person.is_empty(), low.is_empty()) {
                (false, false) => format!("{person} ({low})"),
                _ => person + &low,
            },
        ),
        ("specialty", specialty),
        ("date", long_day(&visit.date)),
        ("reason", say("reason")),
        ("findings", say("findings")),
        ("changes", say("changes")),
        ("tests", say("tests")),
        ("results", listed(reports.collect())),
        ("plan", say("plan")),
        ("for_pcp", say("for_pcp")),
        ("missing", say("missing")),
    ])
}

pub struct Matter<'a> {
    pub style: &'a str,
    pub template: &'a str,
    pub recipient: &'a Recipient,
    pub visits: &'a [Visit],
    /// Only the lines that the person kept.
    pub lines: &'a [&'a Line],
    pub titles: &'a Titles,
    pub waiting: &'a [(i64, String)],
    pub files: &'a [i64],
    /// When the last message about these visits was sent.
    pub earlier: Option<String>,
    pub name: String,
}

pub fn write(m: &Matter) -> (String, String) {
    let files: Vec<String> = m
        .files
        .iter()
        .filter_map(|id| titled(m.titles, Some(*id)))
        .collect();
    let earlier = m
        .earlier
        .as_deref()
        .map(|d| format!("This follows my message of {}.", long_day(d)));
    // A summary speaks to the patient, and this message to somebody else.
    static YOU: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\byour?\b").unwrap());
    let copied = m.lines.iter().any(|l| {
        l.origin == "document"
            && YOU.is_match(&l.text)
            && m.template.contains(&format!("{{{}}}", l.part))
    });
    let pending = if m.waiting.is_empty() {
        ""
    } else {
        "I will write again when the pending results arrive."
    };
    let all: Values = HashMap::from([
        ("doctor", address(&m.recipient.name)),
        (
            "copied",
            if copied {
                "Parts are copied from the visit documents, where \"you\" means me.".into()
            } else {
                String::new()
            },
        ),
        ("earlier", earlier.unwrap_or_default()),
        ("pending", pending.into()),
        (
            "files",
            if files.is_empty() {
                String::new()
            } else {
                format!("Attached: {}.", files.join("; "))
            },
        ),
        ("name", m.name.clone()),
    ]);
    let (before, block, after) = parts(m.template).unwrap_or(("", m.template, ""));
    let blocks: Vec<String> = m
        .visits
        .iter()
        .map(|v| {
            fill(
                block,
                &[
                    &values(v, m.lines, m.titles, m.waiting, m.style == "detailed"),
                    &all,
                ],
            )
            .trim()
            .into()
        })
        .collect();
    let body = tidy(
        &[
            fill(before, &[&all]),
            blocks.join("\n\n"),
            fill(after, &[&all]),
        ]
        .join("\n"),
    );

    let mut about: Vec<String> = Vec::new();
    for v in m.visits {
        let what = v
            .specialty
            .clone()
            .filter(|s| !s.is_empty())
            .or(v.person.clone())
            .unwrap_or_default();
        about.push(format!("{what}, {}", long_day(&v.date)));
    }
    let start = if m.style == "results" {
        "New results"
    } else {
        "Specialist visit update"
    };
    (format!("{start}: {}", about.join("; ")), body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_people_properly() {
        for (name, wanted) in [
            ("Dr. Helen Abara", "Dr. Abara"),
            ("Helen Abara, MD", "Dr. Abara"),
            ("Dr Helen van Abara, M.D.", "Dr. Abara"),
            ("Jane Roe, NP", "Jane Roe"),
            ("Eye clinic", "Eye clinic"),
        ] {
            assert_eq!(address(name), wanted, "{name}");
        }
    }

    #[test]
    fn leaves_out_lines_about_nothing() {
        let values = HashMap::from([("a", "{b} stays".to_string()), ("b", String::new())]);
        assert_eq!(
            fill("Hello\nA: {a}\nB: {b}\n{a} and {b}", &[&values]),
            "Hello\nA: {b} stays\n{b} stays and "
        );
        assert_eq!(tidy("\na\n\n \n\nb\n"), "a\n\nb");
    }

    #[test]
    fn knows_a_usable_template() {
        for good in [STANDARD, BRIEF, RESULTS, "{each visit}{date}{end}"] {
            assert!(is_template(good), "{good}");
        }
        for bad in [
            "",
            "Hello {doctor}",
            "{end}{each visit}",
            "{date}{each visit}{end}",
            "{each visit}{nonsense}{end}",
        ] {
            assert!(!is_template(bad), "{bad}");
        }
    }
}
