//! The export of a whole account, a ZIP file that Garmin sends on request. Garmin
//! does not describe its content, so Salus goes by the names of the files and
//! says how many it did not read. The ZIP file itself stays where it is.

use super::{bad_file, keep, read, Kept, Record};
use crate::{
    backup::Incoming,
    fault::Result,
    store::{fingerprint, now, set},
};
use rusqlite::{params, Connection};
use salus_link::{Found, Host, Kind};
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use zip::ZipArchive;

/// The most that one file inside may unpack to.
const LARGEST: u64 = 128 << 20;

type Zip<'a> = ZipArchive<Outside<'a>>;

/// A picked file that can be read from any place in it.
pub struct Outside<'a> {
    incoming: Incoming<'a>,
    size: u64,
}

impl Read for Outside<'_> {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        self.incoming.read(to)
    }
}

impl Seek for Outside<'_> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::End(n) => self.size.checked_add_signed(n),
            SeekFrom::Current(n) => self.incoming.at().checked_add_signed(n),
        };
        let at = at.ok_or(std::io::ErrorKind::InvalidInput)?;
        self.incoming.go(at);
        Ok(at)
    }
}

fn kind_of(name: &str) -> Option<Kind> {
    let name = name.rsplit('/').next().unwrap_or_default().to_lowercase();
    if !name.ends_with(".json") {
        return None;
    }
    // The start of the name can be an address or a number of the account.
    [
        ("udsfile", Kind::Daily),
        ("sleepdata", Kind::Sleep),
        ("healthstatusdata", Kind::Hrv),
        ("userbiometrics", Kind::Weight),
        ("metricsmaxmetdata", Kind::Vo2max),
        ("summarizedactivities", Kind::Exercise),
    ]
    .iter()
    .find(|(part, _)| name.contains(part))
    .map(|(_, kind)| *kind)
}

#[derive(Serialize)]
pub struct Inside {
    /// Files that Salus reads.
    pub files: usize,
    /// All others, such as recordings of single sessions, badges and settings.
    pub others: usize,
}

pub fn open<'a>(host: &'a dyn Host, file: &Found) -> Result<Zip<'a>> {
    let outside = Outside {
        incoming: Incoming::picked(host, file.token),
        size: file.size,
    };
    ZipArchive::new(outside).map_err(|_| bad_file())
}

fn wanted(zip: &Zip) -> Vec<(usize, Kind)> {
    zip.file_names()
        .enumerate()
        .filter_map(|(at, name)| Some((at, kind_of(&name.ok()?)?)))
        .collect()
}

pub fn look(zip: &Zip) -> Result<Inside> {
    let files = wanted(zip).len();
    if files == 0 {
        return Err(bad_file());
    }
    let is_file = |name: &str| !name.ends_with('/');
    let all = zip
        .file_names()
        .filter(|n| n.as_ref().map_or(true, |n| is_file(n)))
        .count();
    Ok(Inside {
        files,
        others: all - files,
    })
}

#[derive(Debug, PartialEq, Serialize)]
pub enum Step {
    Read(Kept),
    /// This file was read before.
    Known,
    /// Damaged, or not what its name says.
    Unreadable,
}

/// Reads one file of the export. `None` after the last one.
pub fn read_one<T>(
    zip: &mut Zip,
    number: usize,
    changed: i64,
    with: impl FnOnce(&dyn Fn(&mut Connection) -> Result<Step>) -> Result<T>,
) -> Result<Option<T>> {
    let Some((index, kind)) = wanted(zip).into_iter().nth(number) else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    let at = match zip.by_index(index) {
        Ok(file) => {
            let at = file.last_modified().and_then(|t| {
                let date = time::Date::from_calendar_date(
                    t.year().into(),
                    t.month().try_into().ok()?,
                    t.day(),
                );
                // Garmin writes no time zone. A few hours do not matter here.
                Some(
                    date.ok()?
                        .with_hms(t.hour(), t.minute(), 0)
                        .ok()?
                        .assume_utc(),
                )
            });
            if file.take(LARGEST + 1).read_to_end(&mut bytes).is_err() {
                bytes.clear();
            }
            at
        }
        Err(_) => None,
    };
    let at = at
        .filter(|t| t.year() > 2000)
        .or(OffsetDateTime::from_unix_timestamp(changed).ok())
        .and_then(|t| t.format(&Rfc3339).ok())
        .map(|t| t.min(now()))
        .unwrap_or_else(now);
    let content = (bytes.len() as u64 <= LARGEST)
        .then(|| serde_json::from_slice(&bytes).ok())
        .flatten();
    let sha = fingerprint(&bytes);
    drop(bytes);
    let read = content.map(|mut content| {
        read::without_places(&mut content);
        (read::read(kind, &content), content)
    });
    with(&|db| {
        let known = "SELECT 1 FROM record WHERE source = 'export' AND kind = ?1 AND name = ?2 AND rules = ?3";
        if db
            .prepare(known)?
            .exists(params![kind.name(), sha, read::RULES])?
        {
            return Ok(Step::Known);
        }
        let Some((found, content)) = &read else {
            return Ok(Step::Unreadable);
        };
        let change = db.transaction()?;
        let record = Record {
            source: "export",
            kind,
            name: &sha,
            known_at: &at,
            content,
        };
        let kept = keep(&change, &record, found)?;
        set(&change, "garmin_imported_at", now())?;
        change.commit()?;
        Ok(Step::Read(kept))
    })
    .map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_files_by_their_names() {
        for (name, kind) in [
            (
                "DI_CONNECT/DI-Connect-Aggregator/UDSFile_2026-01-01_2026-04-11.json",
                Some(Kind::Daily),
            ),
            (
                "DI_CONNECT/DI-Connect-Wellness/2026-01-01_2026-04-11_123_sleepData.json",
                Some(Kind::Sleep),
            ),
            (
                "DI_CONNECT/DI-Connect-Wellness/2026-01-01_123_healthStatusData.json",
                Some(Kind::Hrv),
            ),
            ("x/123_userBioMetrics.json", Some(Kind::Weight)),
            ("x/123_userBioMetricProfileData.json", None),
            (
                "x/MetricsMaxMetData_20260101_20260411_123.json",
                Some(Kind::Vo2max),
            ),
            (
                "a@example.org_0_summarizedActivities.json",
                Some(Kind::Exercise),
            ),
            (
                "DI_CONNECT/DI-Connect-Uploaded-Files/UploadedFiles_0-_Part1.zip",
                None,
            ),
            ("sleepData/readme.txt", None),
        ] {
            assert_eq!(kind_of(name), kind, "{name}");
        }
    }
}
