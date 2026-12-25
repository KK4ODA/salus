//! Encrypted snapshots. A snapshot is one file: a short readable start with the
//! wrapped keys, then the encrypted database as it was.

use crate::{
    fault::{Fault, Result},
    keys::{hex, Key, Keyring},
    store::{self, now},
};
use rusqlite::Connection;
use salus_link::{Answer, Ask, Found, Host, Place, Trouble, PIECE};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

const MARK: &[u8; 8] = b"SALUSBK1";
pub const ENDING: &str = "salusbackup";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Head {
    pub created_at: String,
    /// The version of Salus that wrote it.
    pub salus: String,
    pub schema: i64,
    pub keys: Keyring,
    size: u64,
    sha256: String,
}

/// A file that is gone when this is dropped, also after an error.
pub struct Scratch(pub std::path::PathBuf);

impl Scratch {
    pub fn new(folder: &Path, name: &str) -> Result<Self> {
        let path = folder.join(name);
        match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(Scratch(path)),
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Writes a consistent copy of the open database under the same key.
pub fn snapshot(db: &Connection, to: &Path) -> Result<()> {
    let to = to.to_str().ok_or(Fault::Invalid)?;
    db.execute("VACUUM INTO ?1", [to])?;
    Ok(())
}

fn token(answer: Answer) -> Result<u64> {
    match answer {
        Answer::Token { token } => Ok(token),
        _ => Err(Fault::Outside(Trouble::Failed)),
    }
}

/// Sends a file out piece by piece. It gets its real name only when complete.
pub fn send(host: &dyn Host, start: Ask, from: &mut dyn Read) -> Result<()> {
    let token = token(host.ask(start, &[])?.0)?;
    let mut all = || -> Result<()> {
        loop {
            let mut piece = Vec::new();
            (&mut *from).take(PIECE as u64).read_to_end(&mut piece)?;
            if piece.is_empty() {
                host.ask(Ask::Finish { token }, &[])?;
                return Ok(());
            }
            host.ask(Ask::WritePiece { token }, &piece)?;
        }
    };
    let result = all();
    if result.is_err() {
        let _ = host.ask(Ask::Abandon { token }, &[]);
    }
    result
}

/// Reads a file from outside, piece by piece.
pub struct Incoming<'a> {
    host: &'a dyn Host,
    token: u64,
    offset: u64,
    piece: Vec<u8>,
    used: usize,
    /// A picked file stays available, one opened by name is closed again.
    opened: bool,
}

impl<'a> Incoming<'a> {
    pub fn picked(host: &'a dyn Host, token: u64) -> Self {
        Incoming {
            host,
            token,
            offset: 0,
            piece: vec![],
            used: 0,
            opened: false,
        }
    }

    pub fn open(host: &'a dyn Host, place: Place, name: &str) -> Result<Self> {
        let answer = host
            .ask(
                Ask::Open {
                    place,
                    name: name.into(),
                },
                &[],
            )?
            .0;
        let mut incoming = Self::picked(host, token(answer)?);
        incoming.opened = true;
        Ok(incoming)
    }

    /// The place of the next byte.
    pub fn at(&self) -> u64 {
        self.offset - (self.piece.len() - self.used) as u64
    }

    pub fn go(&mut self, to: u64) {
        let start = self.offset - self.piece.len() as u64;
        if (start..=self.offset).contains(&to) {
            self.used = (to - start) as usize;
        } else {
            (self.offset, self.used) = (to, 0);
            self.piece.clear();
        }
    }
}

impl Read for Incoming<'_> {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        if self.used == self.piece.len() {
            let ask = Ask::ReadPiece {
                token: self.token,
                offset: self.offset,
            };
            self.piece = self
                .host
                .ask(ask, &[])
                .map_err(|_| std::io::ErrorKind::BrokenPipe)?
                .1;
            self.offset += self.piece.len() as u64;
            self.used = 0;
        }
        let n = to.len().min(self.piece.len() - self.used);
        to[..n].copy_from_slice(&self.piece[self.used..self.used + n]);
        self.used += n;
        Ok(n)
    }
}

impl Drop for Incoming<'_> {
    fn drop(&mut self) {
        if self.opened {
            let _ = self.host.ask(Ask::Abandon { token: self.token }, &[]);
        }
    }
}

fn digest(path: &Path) -> Result<(u64, String)> {
    let mut hash = Sha256::new();
    let size = std::io::copy(&mut File::open(path)?, &mut hash)?;
    Ok((size, hex(&hash.finalize())))
}

pub fn read_head(from: &mut dyn Read) -> Result<Head> {
    let mut start = [0; 12];
    from.read_exact(&mut start)
        .map_err(|_| Fault::BackupDamaged)?;
    let (mark, size) = start.split_at(8);
    let size = u32::from_le_bytes(size.try_into().expect("four bytes"));
    if mark != MARK || size > 1 << 20 {
        return Err(Fault::BackupDamaged);
    }
    let mut head = vec![0; size as usize];
    from.read_exact(&mut head)
        .map_err(|_| Fault::BackupDamaged)?;
    let head: Head = serde_json::from_slice(&head).map_err(|_| Fault::BackupDamaged)?;
    if head.schema > store::SCHEMA {
        return Err(Fault::Newer);
    }
    Ok(head)
}

/// Unpacks the database behind a head that was read already.
pub fn unpack(from: &mut dyn Read, head: &Head, to: &Path) -> Result<()> {
    let mut file = File::create(to)?;
    let mut hash = Sha256::new();
    let mut left = head.size;
    let mut buffer = vec![0; 1 << 20];
    while left > 0 {
        let want = buffer.len().min(left as usize);
        let n = from.read(&mut buffer[..want])?;
        if n == 0 {
            return Err(Fault::BackupDamaged);
        }
        hash.update(&buffer[..n]);
        file.write_all(&buffer[..n])?;
        left -= n as u64;
    }
    file.sync_all()?;
    if hex(&hash.finalize()) != head.sha256 {
        return Err(Fault::BackupDamaged);
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
pub struct Made {
    pub at: String,
    pub name: String,
    pub size: u64,
    pub documents: i64,
}

/// Sends out the snapshot, fetches it back, opens it with the key and reads every
/// original in it. Only then does the backup count.
pub fn store_checked(
    host: &dyn Host,
    place: Place,
    keys: &Keyring,
    key: &Key,
    copy: &Path,
    work: &Path,
) -> Result<Made> {
    let (size, sha256) = digest(copy)?;
    let at = now();
    let head = Head {
        created_at: at.clone(),
        salus: env!("CARGO_PKG_VERSION").into(),
        schema: store::SCHEMA,
        keys: keys.clone(),
        size,
        sha256,
    };
    let head = serde_json::to_vec(&head)?;
    let mut start = MARK.to_vec();
    start.extend((head.len() as u32).to_le_bytes());
    start.extend(&head);
    let name = format!("salus-{}-{}.{ENDING}", keys.archive, at.replace(':', ""));
    let total = start.len() as u64 + size;
    send(
        host,
        Ask::Create {
            place,
            name: name.clone(),
        },
        &mut start.as_slice().chain(File::open(copy)?),
    )?;

    let check = || -> Result<i64> {
        let mut back = Incoming::open(host, place, &name)?;
        let head = read_head(&mut back)?;
        let restored = Scratch::new(work, "check.db")?;
        unpack(&mut back, &head, &restored.0)?;
        store::check(&store::open(&restored.0, key)?)
    };
    match check() {
        Ok(documents) => Ok(Made {
            at,
            name,
            size: total,
            documents,
        }),
        Err(e) => {
            let _ = host.ask(Ask::Remove { place, name }, &[]);
            Err(e)
        }
    }
}

/// This archive's snapshots in a place, newest first.
pub fn list(host: &dyn Host, place: Place, archive: &str) -> Result<Vec<Found>> {
    let Answer::Files { files } = host.ask(Ask::List { place }, &[])?.0 else {
        return Err(Fault::Outside(Trouble::Failed));
    };
    let ours = format!("salus-{archive}-");
    let mut files: Vec<Found> = files
        .into_iter()
        .filter(|f| f.name.starts_with(&ours) && f.name.ends_with(ENDING))
        .collect();
    files.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(files)
}

/// Which snapshots are no longer needed: all but the last 7 days, 8 weeks and 12
/// months that have one. Names are newest first.
fn outdated(names: &[String]) -> Vec<String> {
    let mut kept = [
        (7, BTreeSet::new()),
        (8, BTreeSet::new()),
        (12, BTreeSet::new()),
    ];
    names
        .iter()
        .filter(|name| {
            let time = name.rsplit_once('.').and_then(|(stem, _)| {
                let at = stem.get(stem.len().checked_sub(18)?..)?;
                let at = format!("{}:{}:{}", at.get(..13)?, at.get(13..15)?, at.get(15..)?);
                OffsetDateTime::parse(&at, &Rfc3339).ok()
            });
            // A name in an unknown form is not ours to delete.
            let Some(time) = time else { return false };
            let date = time.date();
            let (week_year, week, _) = date.to_iso_week_date();
            let spans = [
                (date.year(), date.ordinal()),
                (week_year, week as u16),
                (date.year(), date.month() as u16),
            ];
            let mut keep = false;
            for ((most, seen), span) in kept.iter_mut().zip(spans) {
                if seen.len() < *most && seen.insert(span) {
                    keep = true;
                }
            }
            !keep
        })
        .cloned()
        .collect()
}

pub fn tidy(host: &dyn Host, place: Place, archive: &str) -> Result<()> {
    let names: Vec<String> = list(host, place, archive)?
        .into_iter()
        .map(|f| f.name)
        .collect();
    for name in outdated(&names) {
        host.ask(Ask::Remove { place, name }, &[])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::{macros::datetime, Duration};

    #[test]
    fn keeps_days_weeks_and_months() {
        let name = |at: OffsetDateTime| {
            format!(
                "salus-0011223344556677-{}.{ENDING}",
                at.format(&Rfc3339).unwrap().replace(':', "")
            )
        };
        let last = datetime!(2026-12-20 10:15:00 UTC);
        let all: Vec<String> = (0..400).map(|d| name(last - Duration::days(d))).collect();
        let gone = outdated(&all);
        let kept: Vec<&String> = all.iter().filter(|n| !gone.contains(n)).collect();
        assert_eq!(kept[..7], all[..7].iter().collect::<Vec<_>>()[..]);
        assert!((20..=26).contains(&kept.len()), "{}", kept.len());
        let oldest = kept.last().unwrap();
        assert!(oldest.contains("2026-01"), "{oldest}");
        // Tidying again removes nothing more.
        assert!(outdated(&kept.into_iter().cloned().collect::<Vec<_>>()).is_empty());
        assert!(outdated(&["salus-0011223344556677-copy.salusbackup".into()]).is_empty());
        // Two on one day: the later one stays.
        let two = [name(last), name(last - Duration::hours(2))];
        assert_eq!(outdated(&two), [two[1].clone()]);
    }
}
