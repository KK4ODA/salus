//! The disclaimer, and the record that someone accepted it.
//!
//! The version is a fingerprint of the text, so any change to DISCLAIMER.md
//! asks again.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io, path::Path};

const SOURCE: &str = include_str!("../../../../DISCLAIMER.md");
const FILE: &str = "disclaimer-accepted.json";

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Acceptance {
    pub version: String,
    pub accepted_at: String,
}

/// Git may change line endings on Windows. That must not look like a new text.
pub fn text() -> String {
    SOURCE.replace('\r', "")
}

pub fn version() -> String {
    Sha256::digest(text())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The acceptance of the current text. Anything unreadable counts as none.
pub fn accepted(folder: &Path) -> Option<Acceptance> {
    let saved: Acceptance = serde_json::from_slice(&fs::read(folder.join(FILE)).ok()?).ok()?;
    (saved.version == version()).then_some(saved)
}

pub fn accept(folder: &Path, now: String) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let record = Acceptance {
        version: version(),
        accepted_at: now,
    };
    fs::write(folder.join(FILE), serde_json::to_vec_pretty(&record)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_until_accepted_and_again_when_the_text_changes() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(accepted(dir.path()), None);
        accept(dir.path(), "2026-01-01T00:00:00Z".into()).unwrap();
        assert_eq!(
            accepted(dir.path()).unwrap().accepted_at,
            "2026-01-01T00:00:00Z"
        );
        let file = dir.path().join(FILE);
        let older = fs::read_to_string(&file)
            .unwrap()
            .replace(&version(), "older");
        fs::write(&file, older).unwrap();
        assert_eq!(accepted(dir.path()), None);
        fs::write(&file, "damaged").unwrap();
        assert_eq!(accepted(dir.path()), None);
    }

    #[test]
    fn has_the_whole_text() {
        assert!(text().starts_with("# Medical and Software Disclaimer"));
        assert!(text().contains("## User Responsibility"));
    }
}
