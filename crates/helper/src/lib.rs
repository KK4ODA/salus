//! Runs outside the window's container and answers its questions. The window is
//! not trusted: it can only reach files that the person picked and folders that
//! they chose, and in those folders only what each place is for.

mod broker;
mod names;
#[cfg(windows)]
pub mod windows;

pub use broker::Broker;

use salus_link::{Answer, Media, Place, Reply, Task, Trouble};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

pub enum Pick<'a> {
    Documents,
    Note,
    Backup,
    Calendar,
    GarminExport,
    /// A folder, or the Cryptomator program.
    Place(Place),
    /// Where to save a file with this proposed name.
    Save(&'a str),
}

/// The parts that differ between Windows and the tests.
pub trait Desk: Send + Sync {
    /// Shows a dialog. Empty when the person cancels.
    fn pick(&self, what: Pick) -> Vec<PathBuf>;
    /// Runs the restricted reader.
    fn look(&self, media: Media, task: Task, document: &[u8]) -> Reply;
    /// Returns where the open vault appears.
    fn open_vault(&self, program: &Path, vault: &Path, password: &str) -> Result<PathBuf, Trouble>;
    fn lock_vault(&self) -> Result<(), Trouble>;
    /// Keeps the text out of the clipboard's history, and clears it later.
    fn copy(&self, text: &str, seconds: u32) -> Result<(), Trouble>;
    fn show_folder(&self, folder: &Path) -> Result<(), Trouble>;
    /// Asks outside the window, which could show another address than it sends.
    fn may_open(&self, address: &str) -> bool;
    fn open_site(&self, address: &str) -> Result<(), Trouble>;
    /// Hands the Garmin key to the system's own store for passwords.
    fn keep_key(&self, key: &str) -> Result<(), Trouble>;
    fn key(&self) -> Result<Zeroizing<String>, Trouble>;
    fn forget_key(&self) -> Result<(), Trouble>;
    /// Runs the Garmin connector with an order, and returns its report.
    fn connect(&self, order: &[u8]) -> Result<Vec<u8>, Trouble>;
}

/// The reader's arguments for a task.
pub fn reader_arguments(media: Media, task: Task) -> Vec<String> {
    let media = match media {
        Media::Pdf => "pdf",
        Media::Image => "image",
    };
    match task {
        Task::Text => vec![media.into(), "text".into()],
        Task::Page { number, width } => vec![
            media.into(),
            "page".into(),
            number.to_string(),
            width.to_string(),
        ],
    }
}

/// Turns what the reader wrote into an answer. It may have been taken over, so
/// nothing in it is believed beyond its form.
pub fn reader_answer(task: Task, code: u32, output: Vec<u8>) -> Reply {
    match code {
        0 => {}
        10 => return Err(Trouble::Damaged),
        11 => return Err(Trouble::Protected),
        3 => return Err(Trouble::Failed),
        _ => return Err(Trouble::GaveUp),
    }
    match task {
        Task::Text => {
            let pages = serde_json::from_slice(&output).map_err(|_| Trouble::Damaged)?;
            Ok((Answer::Text { pages }, vec![]))
        }
        Task::Page { .. } => {
            let (count, picture) = output.split_first_chunk::<4>().ok_or(Trouble::Damaged)?;
            if !picture.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err(Trouble::Damaged);
            }
            Ok((
                Answer::Picture {
                    pages: u32::from_le_bytes(*count),
                },
                picture.to_vec(),
            ))
        }
    }
}
