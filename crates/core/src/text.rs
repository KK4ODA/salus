//! Tells what a file is from its content, and gets the words out of plain
//! formats. PDFs and pictures go to the restricted reader instead.

use crate::{
    fault::{Fault, Result},
    store::fingerprint,
};
use regex::Regex;
use std::sync::LazyLock;

pub enum Content {
    Pdf,
    Image(&'static str),
    Words(&'static str, String),
    /// Kept, but this version cannot show it.
    Other,
}

/// Goes by the first bytes. The name only decides between formats that look alike.
pub fn recognize(name: &str, bytes: &[u8]) -> Result<Content> {
    let ending = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    // A PDF may start with a few stray bytes.
    if bytes[..bytes.len().min(1024)]
        .windows(5)
        .any(|w| w == b"%PDF-")
    {
        return Ok(Content::Pdf);
    }
    let image = match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'I', b'I', 42, 0, ..] | [b'M', b'M', 0, 42, ..] => Some("image/tiff"),
        _ => None,
    };
    if let Some(kind) = image {
        return Ok(Content::Image(kind));
    }
    if bytes.starts_with(b"PK\x03\x04") {
        // Word and Excel files are ZIP files inside.
        let office = ["docx", "xlsx", "pptx", "odt", "ods", "odp"].contains(&ending.as_str());
        return if office {
            Ok(Content::Other)
        } else {
            Err(Fault::Zipped)
        };
    }
    let Some(text) = decode(bytes) else {
        return Ok(Content::Other);
    };
    let start = text
        .trim_start()
        .get(..200)
        .unwrap_or(text.trim_start())
        .to_ascii_lowercase();
    Ok(
        if start.starts_with("<!doctype html") || start.contains("<html") {
            Content::Words("text/html", without_tags(&text))
        } else if start.starts_with("<?xml") || ending == "xml" {
            Content::Words("application/xml", without_tags(&text))
        } else if ending == "json" {
            Content::Words("application/json", text)
        } else if ending == "csv" {
            Content::Words("text/csv", text)
        } else if start.starts_with("{\\rtf") {
            Content::Other
        } else {
            Content::Words("text/plain", text)
        },
    )
}

/// Text in UTF-8, UTF-16 with a mark, or the older Windows encoding.
fn decode(bytes: &[u8]) -> Option<String> {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.chunks_exact(2).map(|c| unit([c[0], c[1]])).collect();
        String::from_utf16(&units).ok()
    };
    let text = match bytes {
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => std::str::from_utf8(rest).ok().map(Into::into),
        _ => std::str::from_utf8(bytes).ok().map(Into::into),
    };
    let control = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}');
    let text = match text {
        Some(t) => t,
        None if bytes
            .iter()
            .all(|b| *b >= 32 || matches!(b, b'\n' | b'\r' | b'\t')) =>
        {
            bytes.iter().map(|b| *b as char).collect()
        }
        None => return None,
    };
    (!text.contains(control)).then(|| text.replace("\r\n", "\n").replace('\r', "\n"))
}

fn without_tags(markup: &str) -> String {
    static HIDDEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?is)<!--.*?-->|<script\b.*?</script\s*>|<style\b.*?</style\s*>|<head\b.*?</head\s*>",
        )
        .unwrap()
    });
    static BREAK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)<(?:br|/p|/div|/li|/tr|/h[1-6]|/title|/section|/table|/paragraph|/item|/caption)\b[^>]*>").unwrap()
    });
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());
    static NUMBER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"&#(x?)([0-9a-fA-F]{1,6});").unwrap());
    static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t\u{a0}]+").unwrap());
    let text = HIDDEN.replace_all(markup, " ");
    let text = BREAK.replace_all(&text, "\n");
    let text = TAG.replace_all(&text, " ");
    let text = NUMBER.replace_all(&text, |c: &regex::Captures| {
        let base = if &c[1] == "x" { 16 } else { 10 };
        let letter = u32::from_str_radix(&c[2], base)
            .ok()
            .and_then(char::from_u32);
        letter
            .filter(|c| !c.is_control())
            .map(String::from)
            .unwrap_or_default()
    });
    let text = text
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    let text = SPACES.replace_all(&text, " ");
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    lines.join("\n")
}

/// The same words give the same fingerprint, whatever the spacing. Short texts
/// give none, because many files say as little as "Page 1".
pub fn print_of_words(pages: &[String]) -> Option<String> {
    let words: String = pages
        .iter()
        .flat_map(|p| p.chars())
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    (words.chars().count() >= 80).then(|| fingerprint(words.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(name: &str, bytes: &[u8]) -> (String, String) {
        match recognize(name, bytes) {
            Ok(Content::Words(kind, text)) => (kind.into(), text),
            _ => panic!("not read as text"),
        }
    }

    #[test]
    fn goes_by_content_and_not_by_name() {
        assert!(matches!(
            recognize("a.txt", b"%PDF-1.7 ..."),
            Ok(Content::Pdf)
        ));
        assert!(matches!(
            recognize("a.pdf", b"\x89PNG\r\n\x1a\n"),
            Ok(Content::Image("image/png"))
        ));
        assert!(matches!(
            recognize("a.zip", b"PK\x03\x04"),
            Err(Fault::Zipped)
        ));
        assert!(matches!(
            recognize("a.docx", b"PK\x03\x04"),
            Ok(Content::Other)
        ));
        assert!(matches!(
            recognize("a.dcm", &[0, 1, 2, 3]),
            Ok(Content::Other)
        ));
        assert!(matches!(recognize("", b""), Ok(Content::Words(..))));
    }

    #[test]
    fn reads_the_words_of_markup_without_its_code() {
        let (kind, text) = words(
            "x.html",
            b"<!DOCTYPE html><html><head><title>t</title></head><body><script>steal()</script>\
              <p>Potassium&nbsp;4.2 &lt; 5&#46;1</p><p>Dr. Osei &amp; team</p></body></html>",
        );
        assert_eq!(kind, "text/html");
        assert_eq!(text, "Potassium 4.2 < 5.1\nDr. Osei & team");
    }

    #[test]
    fn reads_older_encodings() {
        assert_eq!(words("a.txt", b"Fern\xE1ndez").1, "Fern\u{e1}ndez");
        assert_eq!(words("a.txt", b"\xFF\xFEa\0b\0").1, "ab");
        assert_eq!(words("a.txt", b"one\r\ntwo").1, "one\ntwo");
    }

    #[test]
    fn spacing_does_not_change_the_print() {
        let long = "Lipid panel collected on 9 December. LDL cholesterol 88 mg/dL, HDL cholesterol 52 mg/dL, triglycerides 105.";
        let a = print_of_words(&[long.into()]);
        assert!(a.is_some());
        assert_eq!(a, print_of_words(&[long.replace(' ', "\n"), String::new()]));
        assert_ne!(a, print_of_words(&[long.replace("88", "98")]));
        assert_eq!(print_of_words(&["Page 1".into()]), None);
    }
}
