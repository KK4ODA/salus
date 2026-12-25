//! Fixed rules that find the parts of a visit summary or a report that a
//! primary care physician would want to know. They copy words and never write
//! any: what comes out stands in the document.

use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq)]
pub struct Passage {
    /// 'reason', 'findings', 'changes', 'tests' or 'plan'
    pub part: &'static str,
    pub text: String,
    /// Counted from 1.
    pub page: i64,
}

/// Headings, and the part that follows them. An empty part only ends the one
/// before it.
const HEADINGS: &[(&str, &[&str])] = &[
    (
        "reason",
        &[
            "chief complaint",
            "reason for visit",
            "reason for your visit",
            "reason for referral",
            "reason for consultation",
        ],
    ),
    (
        "findings",
        &[
            "what we discussed",
            "findings",
            "key findings",
            "impression",
            "assessment",
            "assessment and plan",
            "assessment & plan",
            "assessment/plan",
            "diagnosis",
            "diagnoses",
            "final diagnosis",
            "conclusion",
        ],
    ),
    (
        "changes",
        &[
            "medication changes",
            "changes to your medications",
            "changes to medications",
            "changes in treatment",
            "start taking",
            "stop taking",
            "change how you take",
        ],
    ),
    (
        "tests",
        &[
            "tests ordered",
            "labs ordered",
            "orders",
            "orders placed",
            "orders placed today",
            "laboratory orders",
        ],
    ),
    (
        "plan",
        &[
            "your next steps",
            "next steps",
            "follow-up",
            "follow up",
            "follow-up plan",
            "plan",
            "recommendations",
            "instructions",
            "patient instructions",
        ],
    ),
    (
        "",
        &[
            "allergies",
            "medications",
            "current medications",
            "medication list",
            "your medications",
            "vitals",
            "vital signs",
            "history",
            "history of present illness",
            "past medical history",
            "family history",
            "social history",
            "review of systems",
            "physical exam",
            "physical examination",
            "technique",
            "comparison",
            "clinical history",
            "indication",
            "procedure",
            "specimen",
            "gross description",
            "microscopic description",
            "immunizations",
            "problem list",
            "results",
            "about this visit",
            "contact",
            "contact us",
            "questions",
            "disclaimer",
        ],
    ),
];

/// A longer section most likely ran on past its end.
const LONGEST: usize = 1500;

fn heading(line: &str) -> Option<(&'static str, &str)> {
    let line = line.trim().trim_start_matches(['#', '*', ' ']);
    let (name, rest) = line.split_once(':').unwrap_or((line, ""));
    let name = name.trim_matches(['*', ' ']).to_lowercase();
    if let Some((part, _)) = HEADINGS.iter().find(|(_, n)| n.contains(&name.as_str())) {
        return Some((part, rest.trim_matches(['*', ' '])));
    }
    // A heading that is not known still ends the part before it.
    let shouted = line.chars().filter(|c| c.is_alphabetic()).count() > 5
        && !line.chars().any(char::is_lowercase)
        && !line.chars().any(|c| c.is_ascii_digit());
    let label = line.ends_with(':') && line.chars().count() < 50;
    (shouted || label).then_some(("", ""))
}

/// Puts wrapped lines together, and keeps the items of a list apart.
fn join(lines: &[&str]) -> String {
    let mut out = String::new();
    let mut before = "";
    for line in lines {
        let line = line.trim().trim_start_matches(['•', '·', '▪', '●']);
        let line = line.strip_prefix("- ").unwrap_or(line).trim();
        if line.is_empty() {
            continue;
        }
        if !out.is_empty() {
            let item = before.chars().count() < 70
                && !before.ends_with(['.', ',', ';', ':', '!', '?', '-'])
                && line.starts_with(|c: char| c.is_uppercase());
            out += if item { "; " } else { " " };
        }
        out += &line.split_whitespace().collect::<Vec<_>>().join(" ");
        before = line;
    }
    out
}

/// Splits where a sentence ends and another begins.
pub fn sentences(text: &str) -> Vec<String> {
    let mut all = Vec::new();
    let mut start = 0;
    let letters: Vec<(usize, char)> = text.char_indices().collect();
    for (i, (at, c)) in letters.iter().enumerate() {
        let next = letters.get(i + 1).map(|n| n.1);
        let after = letters.get(i + 2).map(|n| n.1);
        if !matches!(c, '.' | ';' | '!' | '?')
            || next != Some(' ')
            || !after.is_some_and(|a| a.is_uppercase() || a.is_ascii_digit())
        {
            continue;
        }
        let word = text[start..*at].rsplit([' ', '(']).next().unwrap_or("");
        let short = ["dr", "mr", "mrs", "ms", "st", "no", "vs", "approx"];
        if *c == '.' && (word.chars().count() < 2 || short.contains(&&*word.to_lowercase())) {
            // A lone figure ends a sentence. A lone letter is an initial.
            if !word.starts_with(|w: char| w.is_ascii_digit()) {
                continue;
            }
        }
        all.push(text[start..at + 1].trim().to_string());
        start = at + 1;
    }
    let rest = text[start..].trim();
    if !rest.is_empty() {
        all.push(rest.into());
    }
    all
}

fn about_copies(sentence: &str) -> bool {
    static COPY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\s*cc\s*:|\bcop(?:y|ies)\b.*\b(?:sent|to|provided)\b|\b(?:forwarded|faxed|sent)\b.*\b(?:pcp|primary care|other offices|referring)\b").unwrap()
    });
    COPY.is_match(sentence)
}

/// What the document says about who got a copy. Shown as it stands, because it
/// may as well say that nobody did.
pub fn copies(pages: &[String]) -> Vec<(i64, String)> {
    let mut found = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        for line in page.lines() {
            for sentence in sentences(line) {
                if about_copies(&sentence) {
                    found.push((i as i64 + 1, sentence));
                }
            }
        }
    }
    found.truncate(3);
    found
}

pub fn passages(pages: &[String]) -> Vec<Passage> {
    let mut found: Vec<Passage> = Vec::new();
    for (i, page) in pages.iter().enumerate() {
        let mut part = "";
        let mut lines: Vec<&str> = Vec::new();
        let mut keep = |part: &'static str, lines: &mut Vec<&str>| {
            let text = join(&std::mem::take(lines));
            if part.is_empty() || text.is_empty() {
                return;
            }
            let mut kept = String::new();
            for sentence in sentences(&text).iter().filter(|s| !about_copies(s)) {
                if kept.len() + sentence.len() > LONGEST {
                    kept += " […]";
                    break;
                }
                if !kept.is_empty() {
                    kept.push(' ');
                }
                kept += sentence;
            }
            let passage = Passage {
                part,
                text: kept,
                page: i as i64 + 1,
            };
            let known = found
                .iter()
                .any(|f| f.part == part && f.text == passage.text);
            if !passage.text.is_empty() && !known {
                found.push(passage);
            }
        };
        for line in page.lines() {
            match heading(line) {
                Some((next, rest)) => {
                    keep(part, &mut lines);
                    part = next;
                    lines.extend((!rest.is_empty()).then_some(rest));
                }
                None => lines.push(line),
            }
        }
        // A part never runs over to the next page, which starts with a letterhead.
        keep(part, &mut lines);
    }
    found
}

/// Tests that a visit's document says are ordered or not back yet.
pub fn ordered(pages: &[String]) -> Vec<(i64, String)> {
    static WAITING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:pending|expected|ordered|awaiting|not back yet)\b").unwrap()
    });
    static TEST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(?:reports?|results?|biops(?:y|ies)|panels?|labs?|blood|cultures?|patholog(?:y|ies)|mri|ct|x-rays?|ultrasounds?|echocardiograms?|scans?|tests?|monitors?|ecg|ekg)\b").unwrap()
    });
    static NONE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)^(?:no|none|n/a|not)\b").unwrap());
    let mut found: Vec<(i64, String)> = Vec::new();
    for p in passages(pages) {
        for sentence in sentences(&p.text) {
            let item = sentence.trim_end_matches(['.', ';', ' ']).to_string();
            let is = p.part == "tests" || (WAITING.is_match(&item) && TEST.is_match(&item));
            if is && !NONE.is_match(&item) && !found.iter().any(|f| f.1 == item) {
                found.push((p.page, item));
            }
        }
    }
    found.truncate(20);
    found
}

#[derive(Debug, Default, PartialEq)]
pub struct Values {
    /// Page and words, such as `LDL 88 mg/dL (reference below 100)`.
    pub rows: Vec<(i64, String)>,
    /// Further lines with figures that the rules did not understand.
    pub more: bool,
}

/// Reads the rows of a laboratory report. Only rows with a value, a unit and a
/// reference range count, because others are too easily misread.
pub fn values(pages: &[String]) -> Values {
    static ROW: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^(?P<name>[A-Za-z][A-Za-z0-9 ,.()/%+-]*?)\s+(?P<value>[<>≤≥]?\s?\d[\d.,]*)",
            r"(?:\s+(?P<flag>H|L|HH|LL|High|Low|Abnormal|A))?\s+(?P<unit>%|[A-Za-zµμ1][A-Za-zµμ0-9/^.*%²]*)",
            r"\s+(?P<ref>(?:(?i:below|above|under|over|up to|less than|greater than)|[<>≤≥]=?)\s*\d[\d.,]*|\d[\d.,]*\s*(?:to|-|–)\s*\d[\d.,]*)",
            r"(?:\s+(?P<late>H|L|HH|LL|High|Low|Abnormal|A))?$"
        ))
        .unwrap()
    });
    let mut found = Values::default();
    for (i, page) in pages.iter().enumerate() {
        for line in page.lines() {
            let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
            if let Some(c) = ROW.captures(&line) {
                let mut row = format!(
                    "{}: {} {} (reference {}",
                    &c["name"], &c["value"], &c["unit"], &c["ref"]
                );
                if let Some(flag) = c.name("flag").or(c.name("late")) {
                    row += &format!(", marked {} by the laboratory", flag.as_str());
                }
                found.rows.push((i as i64 + 1, row + ")"));
            } else if !found.rows.is_empty() && line.chars().any(|c| c.is_ascii_digit()) {
                found.more = true;
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Vec<(&'static str, String)> {
        let found = passages(&[text.into()]);
        found.into_iter().map(|p| (p.part, p.text)).collect()
    }

    #[test]
    fn copies_the_parts_of_a_summary() {
        let found = read(
            "Northgate\nWhat we discussed\nBlood pressure was 124/78. You mentioned\nlight-headedness in October.\n\
             Medication changes\nIncrease atorvastatin to 20 mg.\nStop ibuprofen\nStart vitamin D\nALLERGIES\nPenicillin\n\
             Impression: Normal study.\nVitals\nPulse 60",
        );
        let expected = [
            (
                "findings",
                "Blood pressure was 124/78. You mentioned light-headedness in October.",
            ),
            (
                "changes",
                "Increase atorvastatin to 20 mg. Stop ibuprofen; Start vitamin D",
            ),
            ("findings", "Normal study."),
        ];
        assert_eq!(found, expected.map(|(p, t)| (p, t.to_string())));
    }

    #[test]
    fn a_long_part_is_visibly_cut() {
        let found = read(&format!(
            "Findings\n{}",
            "The next sentence is here.\n".repeat(90)
        ));
        assert!(found[0].1.ends_with("here. […]") && found[0].1.len() <= LONGEST + 90);
    }

    #[test]
    fn finds_tests_that_are_not_back() {
        let on = |text: &str| -> Vec<String> {
            ordered(&[text.into()]).into_iter().map(|o| o.1).collect()
        };
        assert_eq!(
            on("Tests ordered\nRepeat lipid panel in 3 weeks. MRI of the left knee."),
            ["Repeat lipid panel in 3 weeks", "MRI of the left knee"]
        );
        assert_eq!(
            on("Assessment and plan\nShave biopsy taken today. The pathology report is expected within 10 days."),
            ["The pathology report is expected within 10 days"]
        );
        assert!(on("Tests ordered\nNone").is_empty());
        assert!(on("Plan\nReturn in 6 months. No tests ordered.").is_empty());
    }

    #[test]
    fn says_what_is_written_about_copies() {
        let said = copies(&["Return soon. A copy of this summary was not sent to other offices.\ncc: Helen Abara, MD".into()]);
        assert_eq!(
            said.iter().map(|s| s.1.as_str()).collect::<Vec<_>>(),
            [
                "A copy of this summary was not sent to other offices.",
                "cc: Helen Abara, MD"
            ]
        );
        assert!(
            read("Next steps\nReturn soon. A copy was sent to your PCP.")[0]
                .1
                .ends_with("soon.")
        );
    }

    #[test]
    fn reads_rows_of_a_laboratory_report() {
        let v = values(&["Collected: 12/09/2026 07:52\nLDL cholesterol, calculated 88 mg/dL below 100\nhs-CRP <0.3 mg/L below 3.0\n\
             Hemoglobin A1c 5.7 H % 4.0 to 5.6\nVitamin D 25-hydroxy 31 ng/mL 30-100\nGlucose 5 of 7 odd".into()]);
        let rows: Vec<&str> = v.rows.iter().map(|r| r.1.as_str()).collect();
        assert_eq!(
            rows,
            [
                "LDL cholesterol, calculated: 88 mg/dL (reference below 100)",
                "hs-CRP: <0.3 mg/L (reference below 3.0)",
                "Hemoglobin A1c: 5.7 % (reference 4.0 to 5.6, marked H by the laboratory)",
                "Vitamin D 25-hydroxy: 31 ng/mL (reference 30-100)",
            ]
        );
        assert!(v.more);
    }

    #[test]
    fn sentences_keep_names_and_numbers_whole() {
        let all = sentences("See Dr. Osei at 9.30 a.m. on Monday. Take 2. Then rest; Walk.");
        assert_eq!(
            all,
            [
                "See Dr. Osei at 9.30 a.m. on Monday.",
                "Take 2.",
                "Then rest;",
                "Walk."
            ]
        );
    }
}
