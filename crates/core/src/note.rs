//! Reads a Markdown note about doctors into entries for the care team. Notes
//! follow no fixed form, so every entry is shown for review before it is saved.

use crate::classify::name_parts;
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Entry {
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
    /// Counted from 1.
    pub line: usize,
    /// The rules are not sure that this is a person or a practice.
    pub unsure: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Name,
    Specialty,
    Organization,
    Address,
    Phone,
    Fax,
    Email,
    Website,
    Portal,
    Note,
    Role,
}

fn field(label: &str) -> Option<Field> {
    let label = label
        .trim()
        .trim_matches(['*', '_', ':', '`'])
        .trim()
        .to_lowercase();
    let is = |words: &[&str]| words.iter().any(|w| label == *w);
    Some(match () {
        _ if is(&["name", "doctor", "physician", "provider", "clinician", "dr"]) => Field::Name,
        _ if is(&["specialty", "speciality", "field", "department", "type"]) => Field::Specialty,
        _ if is(&[
            "practice",
            "clinic",
            "organization",
            "organisation",
            "hospital",
            "health system",
            "healthcare system",
            "system",
            "group",
            "office",
            "facility",
            "affiliation",
            "location",
        ]) =>
        {
            Field::Organization
        }
        _ if is(&["address", "street", "where"]) => Field::Address,
        _ if is(&[
            "phone",
            "telephone",
            "tel",
            "phone number",
            "office phone",
            "mobile",
            "cell",
            "call",
        ]) =>
        {
            Field::Phone
        }
        _ if is(&["fax", "fax number"]) => Field::Fax,
        _ if is(&["email", "e-mail", "mail"]) => Field::Email,
        _ if is(&["website", "web", "site", "url", "link"]) => Field::Website,
        _ if is(&["portal", "patient portal"]) => Field::Portal,
        _ if is(&["note", "notes", "comment", "comments", "remarks"]) => Field::Note,
        _ if is(&["role"]) => Field::Role,
        _ => return None,
    })
}

const SPECIALTIES: &[&str] = &[
    "allergy",
    "anesthesiology",
    "audiology",
    "cardiology",
    "chiropractic",
    "dentist",
    "dentistry",
    "dermatology",
    "endocrinology",
    "ent",
    "family medicine",
    "gastroenterology",
    "general practice",
    "geriatrics",
    "gynecology",
    "hematology",
    "immunology",
    "infectious disease",
    "internal medicine",
    "nephrology",
    "neurology",
    "neurosurgery",
    "nutrition",
    "obstetrics",
    "oncology",
    "ophthalmology",
    "optometry",
    "orthopedics",
    "orthopaedics",
    "otolaryngology",
    "pain medicine",
    "pathology",
    "pediatrics",
    "physical therapy",
    "podiatry",
    "primary care",
    "psychiatry",
    "psychology",
    "pulmonology",
    "radiology",
    "rheumatology",
    "sleep medicine",
    "sports medicine",
    "surgery",
    "urology",
];

fn is_specialty(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    SPECIALTIES
        .iter()
        .any(|s| text == *s || text.ends_with(&format!(" {s}")))
}

/// A title or a degree marks a person. Two plain words could be anything.
fn has_title(text: &str) -> bool {
    static TITLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?i:dr|prof|doctor|professor)\b\.?\s+\p{L}|\p{L},?\s+(?:M\.?D|D\.?O|Ph\.?D|N\.?P|P\.?A(?:-C)?|R\.?N|DDS|DMD|DPT|OD|FNP|APRN|LCSW)\b").unwrap()
    });
    TITLE.is_match(text)
}

/// Links and emphasis become plain text. Returns web addresses separately.
fn plain(text: &str) -> (String, Vec<String>) {
    static WIKI: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"!?\[\[(?:[^\]|]*\|)?([^\]]*)\]\]").unwrap());
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"!?\[([^\]]*)\]\(<?([^)>\s]*)>?[^)]*\)").unwrap());
    let mut links = Vec::new();
    let text = WIKI.replace_all(text, "$1");
    let text = LINK.replace_all(&text, |c: &regex::Captures| {
        let to = c[2].to_string();
        if let Some(mail) = to.strip_prefix("mailto:").or(to.strip_prefix("tel:")) {
            return if c[1].trim().is_empty() {
                mail.into()
            } else {
                c[1].to_string()
            };
        }
        let same = c[1].contains(
            to.trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_end_matches('/'),
        );
        links.push(to);
        if same {
            String::new()
        } else {
            c[1].to_string()
        }
    });
    let text = text
        .replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .replace("==", "");
    let text = text.trim().trim_matches(['*', '_']).trim().to_string();
    (text, links)
}

fn add(to: &mut String, text: &str) {
    let text = text.trim();
    if text.is_empty() || to.contains(text) {
        return;
    }
    if !to.is_empty() {
        to.push('\n');
    }
    to.push_str(text);
}

fn set(entry: &mut Entry, field: Field, value: &str) {
    let (text, links) = plain(value);
    let link = links.first().cloned();
    let slot = match field {
        Field::Name => &mut entry.name,
        Field::Specialty => &mut entry.specialty,
        Field::Organization => &mut entry.organization,
        Field::Address => &mut entry.address,
        Field::Phone => &mut entry.phone,
        Field::Fax => &mut entry.fax,
        Field::Email => &mut entry.email,
        Field::Website => &mut entry.website,
        Field::Portal => &mut entry.portal,
        Field::Note => return add(&mut entry.note, &text),
        Field::Role => {
            let low = text.to_lowercase();
            if low.contains("pcp") || low.contains("primary care") {
                entry.is_pcp = true;
            } else {
                add(&mut entry.note, &text);
            }
            return;
        }
    };
    let value = match (field, link) {
        (Field::Website, Some(link)) => link,
        (Field::Portal, Some(link)) if text.is_empty() => link,
        (Field::Portal, Some(link)) => format!("{text}, {link}"),
        _ => text,
    };
    // A second value, such as another office's number, is kept in the note.
    if slot.is_empty() {
        *slot = value;
    } else if *slot != value {
        add(&mut entry.note, &value);
    }
}

/// Finds numbers and addresses in text that has no labels.
fn sort_loose(entry: &mut Entry, text: &str) {
    static PHONE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(?:(fax|f)|(tel|telephone|phone|ph|p|t|office|cell|mobile))?[.:]?\s*(\+?1?[ .-]?\(?\d{3}\)?[ .-]?\d{3}[ .-]\d{4}(?:\s*(?:x|ext\.?)\s*\d+)?|\b\d{3}-\d{4}\b)").unwrap()
    });
    static EMAIL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[\w.+-]+@[\w-]+\.[\w.-]*\w").unwrap());
    static URL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\b(?:https?://|www\.)[^\s,;)]+").unwrap());
    static STREET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^\d+\w?\s+.*\b(?:st|street|ave|avenue|rd|road|blvd|boulevard|dr|drive|way|lane|ln|pkwy|parkway|hwy|court|ct|circle|plaza|suite|ste)\b").unwrap()
    });
    let (mut text, links) = plain(text);
    for link in links {
        let to = if link.to_lowercase().contains("chart") || text.to_lowercase().contains("portal")
        {
            Field::Portal
        } else {
            Field::Website
        };
        set(entry, to, &link);
    }
    let mut take = |pattern: &Regex, entry: &mut Entry| {
        while let Some(c) = pattern.captures(&text.clone()) {
            let whole = c.get(0).expect("the whole match").range();
            let value = if pattern.captures_len() > 3 {
                c[3].trim().to_string()
            } else {
                c[0].to_string()
            };
            let to = match () {
                _ if value.contains('@') => Field::Email,
                _ if c.len() <= 3 => Field::Website,
                _ if c.get(1).is_some() => Field::Fax,
                _ => Field::Phone,
            };
            set(entry, to, &value);
            text.replace_range(whole, "|");
        }
    };
    take(&EMAIL, entry);
    take(&URL, entry);
    take(&PHONE, entry);
    if STREET.is_match(text.trim()) {
        let address = text.replace('|', " ");
        return set(
            entry,
            Field::Address,
            address.trim().trim_end_matches([',', ';']),
        );
    }
    for part in text
        .split(['|', ';', '–', '—', '•'])
        .flat_map(|p| p.split(" - "))
        .flat_map(|p| p.split(", "))
    {
        let part = part
            .trim()
            .trim_matches([',', ':', '-', '(', ')', '.'])
            .trim();
        let low = part.to_lowercase();
        if part.is_empty() {
            continue;
        } else if low == "pcp" || low == "primary care physician" || low == "my pcp" {
            entry.is_pcp = true;
        } else if is_specialty(part) && entry.specialty.is_empty() {
            entry.specialty = part.into();
        } else if STREET.is_match(part) {
            set(entry, Field::Address, part);
        } else {
            add(&mut entry.note, part);
        }
    }
}

fn labelled(text: &str) -> Option<(Field, &str)> {
    let (label, value) = text.split_once(':')?;
    Some((
        field(label)?,
        value.trim_start_matches(['*', '_', ':']).trim(),
    ))
}

/// Splits `Dr. X, MD (Cardiology), 555-0101` into the name and the rest.
fn name_first(text: &str) -> (String, String) {
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^((?i:dr|prof|doctor|professor)\.?\s+)?[\p{Lu}][\p{L}'’.-]*(?:\s+[\p{Lu}][\p{L}'’.-]*){0,3}(?:,?\s+(?:M\.?D|D\.?O|Ph\.?D|N\.?P|P\.?A(?:-C)?|R\.?N|DDS|DMD|DPT|OD|FNP|APRN|LCSW|FACC|FACP|FAAD|MPH)\b\.?)*").unwrap()
    });
    match NAME.find(text) {
        Some(m) => (
            m.as_str().trim_end_matches([',', ' ']).into(),
            text[m.end()..]
                .trim_start_matches([',', ':', ' ', '-', '–', '—'])
                .into(),
        ),
        None => (text.into(), String::new()),
    }
}

fn cells(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    if !line.starts_with('|') || line.len() < 2 {
        return None;
    }
    // Links inside tables write their bar as \|.
    let inner = line
        .trim_start_matches('|')
        .trim_end_matches('|')
        .replace("\\|", "\u{1}");
    Some(
        inner
            .split('|')
            .map(|c| c.trim().replace('\u{1}', "|"))
            .collect(),
    )
}

/// What a heading above the current line said.
#[derive(Default, Clone)]
struct Above {
    level: usize,
    specialty: String,
    organization: String,
    is_pcp: bool,
}

pub fn read(note: &str) -> Vec<Entry> {
    static HEADING: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(#{1,6})\s+(.*?)\s*#*$").unwrap());
    static BULLET: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(\s*)(?:[-*+]|\d+[.)])\s+(?:\[[ xX]\]\s+)?(.*)$").unwrap());
    let mut entries: Vec<Entry> = Vec::new();
    let mut open: Option<Entry> = None;
    // How far the entry's own bullet was indented, when it began with one.
    let mut indent: Option<usize> = None;
    let mut above: Vec<Above> = vec![Above::default()];
    let mut columns: Option<Vec<Option<Field>>> = None;
    let lines: Vec<&str> = note.lines().collect();
    let mut start = 0;

    if lines.first().is_some_and(|l| l.trim() == "---") {
        if let Some(end) = lines.iter().skip(1).position(|l| l.trim() == "---") {
            let mut whole = Entry {
                line: 1,
                ..Entry::default()
            };
            for line in &lines[1..=end] {
                if let Some((f, value)) = labelled(line) {
                    set(&mut whole, f, value.trim_matches(['"', '\'']));
                }
            }
            // A note about one person. Anything below adds to it.
            if name_parts(&whole.name).is_some() {
                open = Some(whole);
            }
            start = end + 2;
        }
    }

    let begin = |text: &str, line: usize, above: &Above, unsure: bool| {
        let (name, rest) = name_first(&plain(text).0);
        let mut e = Entry {
            name,
            specialty: above.specialty.clone(),
            organization: above.organization.clone(),
            is_pcp: above.is_pcp,
            line,
            unsure,
            ..Entry::default()
        };
        sort_loose(&mut e, &rest);
        // A practice named after the person reads better in its own place.
        if e.organization.is_empty() && !e.note.is_empty() && !e.note.contains('\n') && !unsure {
            e.organization = std::mem::take(&mut e.note);
        }
        e
    };
    let useful = |e: &Entry| {
        !e.name.is_empty()
            && (!e.unsure
                || [
                    &e.phone, &e.fax, &e.email, &e.address, &e.website, &e.portal,
                ]
                .iter()
                .any(|f| !f.is_empty()))
    };

    for (number, line) in lines.iter().enumerate().skip(start) {
        let at = number + 1;
        if let Some(row) = cells(line) {
            if row
                .iter()
                .all(|c| !c.is_empty() && c.chars().all(|c| matches!(c, '-' | ':' | ' ')))
            {
                continue;
            }
            match &columns {
                None => {
                    let mut heads: Vec<Option<Field>> =
                        row.iter().map(|c| field(&plain(c).0)).collect();
                    if heads.iter().flatten().count() == 0 {
                        // A two-column table about the entry above: label, value.
                        columns = Some(Vec::new());
                    } else {
                        if !heads.contains(&Some(Field::Name)) && heads[0].is_none() {
                            heads[0] = Some(Field::Name);
                        }
                        let two = heads.len() == 2
                            && heads.contains(&Some(Field::Name))
                            && open.is_some();
                        columns = Some(if two { Vec::new() } else { heads });
                    }
                }
                Some(heads) if !heads.is_empty() => {
                    let near = above.last().expect("never empty");
                    let mut e = Entry {
                        specialty: near.specialty.clone(),
                        organization: near.organization.clone(),
                        is_pcp: near.is_pcp,
                        line: at,
                        ..Entry::default()
                    };
                    for (head, cell) in heads.iter().zip(&row) {
                        let inherited = match head {
                            Some(Field::Specialty) => &mut e.specialty,
                            Some(Field::Organization) => &mut e.organization,
                            _ => &mut String::new(),
                        };
                        if !cell.is_empty() {
                            inherited.clear();
                        }
                        match head {
                            _ if cell.is_empty() => {}
                            Some(f) => set(&mut e, *f, cell),
                            None => sort_loose(&mut e, cell),
                        }
                    }
                    if e.specialty.to_lowercase().contains("pcp")
                        || e.specialty.to_lowercase().contains("primary care")
                    {
                        e.is_pcp = true;
                    }
                    e.unsure = !has_title(&e.name) && name_parts(&e.name).is_none();
                    if !e.name.is_empty() {
                        entries.push(e);
                    }
                }
                Some(_) => {}
            }
            if let (Some(heads), Some(e), [label, value]) = (&columns, &mut open, row.as_slice()) {
                if heads.is_empty() {
                    if let Some(f) = field(&plain(label).0) {
                        set(e, f, value);
                    }
                }
            }
            continue;
        }
        columns = None;
        if line.trim().is_empty() || line.trim() == "---" || line.trim_start().starts_with("%%") {
            continue;
        }

        if let Some(c) = HEADING.captures(line) {
            entries.extend(open.take().filter(&useful));
            indent = None;
            let (level, text) = (c[1].len(), plain(&c[2]).0);
            while above.len() > 1 && above.last().is_some_and(|a| a.level >= level) {
                above.pop();
            }
            let mut near = above.last().cloned().unwrap_or_default();
            near.level = level;
            let low = text.to_lowercase();
            if has_title(&text) {
                open = Some(begin(&text, at, &near, false));
            } else if is_specialty(&text) || low == "pcp" || low == "primary care physician" {
                if low == "pcp" || low.starts_with("primary care") {
                    near.is_pcp = true;
                } else {
                    near.specialty = text;
                }
            } else {
                // A practice, a person without a title, or just a section. The
                // lines below decide whether it becomes an entry.
                let mut e = begin(&text, at, &near, true);
                e.name = text.clone();
                e.note.clear();
                open = Some(e);
                if level > 1 {
                    near.organization = text;
                }
            }
            above.push(near);
            continue;
        }

        let bullet = BULLET.captures(line);
        let deep = bullet.as_ref().map(|c| c[1].replace('\t', "    ").len());
        let text = bullet
            .as_ref()
            .map_or(line.trim(), |c| c.get(2).map_or("", |m| m.as_str()));
        let clean = plain(text).0;
        let own = matches!(labelled(text), Some((Field::Name, _)));
        if has_title(&clean) && labelled(text).is_none_or(|_| own) || own {
            entries.extend(open.take().filter(&useful));
            let name = labelled(text).map_or(clean.as_str(), |(_, v)| v);
            open = Some(begin(name, at, above.last().expect("never empty"), false));
            indent = deep;
            continue;
        }
        // A bullet at the same depth as the entry's own no longer belongs to it.
        if let (Some(own), Some(deep)) = (indent, deep) {
            if deep <= own && labelled(text).is_none() {
                entries.extend(open.take().filter(&useful));
                indent = None;
            }
        }
        if let Some(e) = &mut open {
            match labelled(text) {
                Some((f, value)) => {
                    if f == Field::Specialty {
                        e.specialty.clear();
                    }
                    if f == Field::Organization && !e.unsure {
                        e.organization.clear();
                    }
                    set(e, f, value);
                }
                None => sort_loose(e, text),
            }
        }
    }
    entries.extend(open.filter(&useful));
    for e in &mut entries {
        if e.specialty.to_lowercase() == "primary care" {
            e.is_pcp = true;
        }
        if e.organization == e.name {
            e.organization.clear();
        }
    }
    // Only one person can be it. The rest are left for the person to decide.
    if entries.iter().filter(|e| e.is_pcp).count() > 1 {
        entries.iter_mut().for_each(|e| e.is_pcp = false);
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_headings_with_labelled_lines() {
        let all = read(
            "# My doctors\n\n## Primary care\n### Dr. Helen Abara\n- **Practice:** Lakeside Family Medicine\n- Phone: 555-0110\n- Fax: 555-0111\n- Portal: [FollowMyHealth](https://portal.lakeside.example)\n- Always asks for the medication list\n\n## Cardiology\n### Daniel Osei, MD\n200 Example Way, Suite 4\nPh. (555) 555-0142, fax 555-555-0143\n[Website](https://northgate.example)\n",
        );
        assert_eq!(all.len(), 2, "{all:#?}");
        let (a, o) = (&all[0], &all[1]);
        assert_eq!(
            (a.name.as_str(), a.is_pcp, a.line),
            ("Dr. Helen Abara", true, 4)
        );
        assert_eq!(a.organization, "Lakeside Family Medicine");
        assert_eq!((a.phone.as_str(), a.fax.as_str()), ("555-0110", "555-0111"));
        assert_eq!(a.portal, "FollowMyHealth, https://portal.lakeside.example");
        assert_eq!(a.note, "Always asks for the medication list");
        assert_eq!(
            (o.name.as_str(), o.specialty.as_str()),
            ("Daniel Osei, MD", "Cardiology")
        );
        assert_eq!(o.address, "200 Example Way, Suite 4");
        assert_eq!(
            (o.phone.as_str(), o.fax.as_str()),
            ("(555) 555-0142", "555-555-0143")
        );
        assert_eq!(o.website, "https://northgate.example");
        assert!(!o.is_pcp);
    }

    #[test]
    fn reads_a_table() {
        let all = read(
            "| Doctor | Specialty | Clinic | Phone |\n|---|:--|---|---|\n| [[People/Priya Raman\\|Dr. Priya Raman]] | Endocrinology | Northgate | 555-0150 |\n| Dr. Helen Abara | PCP | Lakeside | |\n",
        );
        assert_eq!(all.len(), 2, "{all:#?}");
        assert_eq!(all[0].name, "Dr. Priya Raman");
        assert_eq!(all[0].organization, "Northgate");
        assert!(all[1].is_pcp && !all[0].is_pcp);
        assert_eq!(all[1].line, 4);
    }

    #[test]
    fn reads_one_person_per_bullet() {
        let all = read(
            "- Dr. Tomas Lindqvist, Dermatology, 555-0160, office@skin.example\n- **Dr. Priya Raman** – Endocrinology\n    - 555-0150\n    - Northgate\n- Buy new folder\n",
        );
        assert_eq!(all.len(), 2, "{all:#?}");
        assert_eq!(all[0].specialty, "Dermatology");
        assert_eq!(
            (all[0].phone.as_str(), all[0].email.as_str()),
            ("555-0160", "office@skin.example")
        );
        assert_eq!(
            (all[1].name.as_str(), all[1].phone.as_str()),
            ("Dr. Priya Raman", "555-0150")
        );
        assert!(!all[1].note.contains("folder"));
    }

    #[test]
    fn reads_the_properties_of_a_note_about_one_person() {
        let all = read("---\ntags: [doctor]\nname: Daniel Osei\nspecialty: Cardiology\nphone: \"555-0142\"\n---\nFax: 555-0143\n");
        assert_eq!(all.len(), 1, "{all:#?}");
        assert_eq!(
            (
                all[0].name.as_str(),
                all[0].phone.as_str(),
                all[0].fax.as_str()
            ),
            ("Daniel Osei", "555-0142", "555-0143")
        );
    }

    #[test]
    fn marks_practices_as_unsure_and_skips_plain_sections() {
        let all = read("# Health\n## Eye clinic\nPhone: 555-0170\n## Ideas\nWalk more\n");
        assert_eq!(all.len(), 1, "{all:#?}");
        assert_eq!((all[0].name.as_str(), all[0].unsure), ("Eye clinic", true));
        assert_eq!(read(""), []);
        assert_eq!(read("---\n"), []);
    }
}
