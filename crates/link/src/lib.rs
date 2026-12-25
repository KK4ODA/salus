//! The window runs in a container that can open neither files nor connections.
//! Everything it needs from outside is one of the questions in [`Ask`], sent to
//! the helper over a pair of pipes.
//!
//! The window never names a path. It names a [`Place`] that the person chose in
//! a Windows dialog, or a token for a file that they picked. A window that has
//! been taken over therefore cannot ask for a file of its choice.

mod connector;
mod wire;

use serde::{Deserialize, Serialize};

pub use connector::{Kind, Order, Part, Report, Token, Want, MOST_WANTS};
pub use wire::{serve, Event, Pipe};

/// Files travel in pieces of this size.
pub const PIECE: usize = 4 << 20;

/// A folder or program that the person chose. The helper remembers where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// New files here are offered for import.
    Import,
    /// Receives an encrypted snapshot every day.
    Backup,
    /// Receives an encrypted snapshot when the drive is connected.
    Drive,
    /// The encrypted folder of a Cryptomator vault.
    Vault,
    /// Cryptomator's command line program.
    VaultProgram,
    /// Receives a readable copy of everything. Not remembered.
    Export,
    /// Receives readable copies of what the person wants to attach to a message.
    Attach,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub token: u64,
    pub name: String,
    pub size: u64,
    /// Seconds since 1970, or 0 when Windows does not say.
    pub changed: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlaceInfo {
    pub place: Place,
    /// For showing to the person. The helper does not accept it back.
    pub shown: String,
    pub present: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Media {
    Pdf,
    Image,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Task {
    /// The text of every page.
    Text,
    /// A picture of one page, counted from 0.
    Page { number: u32, width: u32 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum Ask {
    PickDocuments,
    PickNote,
    PickBackup,
    PickCalendar,
    /// The ZIP file that Garmin makes of a whole account.
    PickGarminExport,
    PickPlace {
        place: Place,
    },
    ForgetPlace {
        place: Place,
    },
    Places,
    /// What lies in a place, without going into folders.
    List {
        place: Place,
    },
    Open {
        place: Place,
        name: String,
    },
    ReadPiece {
        token: u64,
        offset: u64,
    },
    /// Starts a new file. The name may contain folders, separated by `/`.
    Create {
        place: Place,
        name: String,
    },
    /// Asks the person where to save, then starts the file.
    SaveAs {
        name: String,
    },
    /// The piece itself is the attachment.
    WritePiece {
        token: u64,
    },
    /// Puts the finished file under its real name.
    Finish {
        token: u64,
    },
    Abandon {
        token: u64,
    },
    Rename {
        place: Place,
        from: String,
        to: String,
    },
    Remove {
        place: Place,
        name: String,
    },
    OpenVault {
        password: String,
    },
    LockVault,
    /// Puts the attached text on the clipboard, and takes it off again.
    Copy {
        seconds: u32,
    },
    /// Shows a folder that Salus made in Explorer.
    ShowFolder {
        place: Place,
        name: String,
    },
    /// Opens a page in the person's own browser. The helper asks them first
    /// whenever the address is new.
    OpenSite {
        address: String,
    },
    /// Has the restricted reader look at the attached document.
    Look {
        media: Media,
        task: Task,
    },
    /// Gives the attached Garmin key to Windows to keep. Nothing can ask for it back.
    KeepGarminKey,
    ForgetGarminKey,
    /// Has the connector fetch measurements.
    Garmin {
        wants: Vec<Want>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum Answer {
    Done,
    Files {
        files: Vec<Found>,
    },
    Places {
        places: Vec<PlaceInfo>,
    },
    Token {
        token: u64,
    },
    /// The attachment is the piece that was read. Empty at the end.
    Piece,
    Text {
        pages: Vec<String>,
    },
    /// The attachment is a PNG picture.
    Picture {
        pages: u32,
    },
    /// The attachment is a list of [`Part`]s, in the order of the wants.
    Garmin {
        /// Why the list is shorter than the wants.
        stopped: Option<Trouble>,
    },
}

/// Why something did not work. No free text, so that neither a path nor a
/// system message can reach a log or a report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trouble {
    Cancelled,
    /// The file, folder or drive is not there.
    Missing,
    /// Nobody chose this place yet.
    NotChosen,
    Denied,
    DiskFull,
    TooLarge,
    /// The document cannot be read.
    Damaged,
    /// The document needs a password.
    Protected,
    /// The reader took too long or used too much memory.
    GaveUp,
    /// The chosen folder holds no Cryptomator vault.
    NotAVault,
    /// The chosen file is not Cryptomator's command line program.
    NotTheProgram,
    VaultPassword,
    VaultProgram,
    VaultBusy,
    /// Windows keeps no Garmin key for this person.
    NoKey,
    KeyRejected,
    /// Garmin could not be reached.
    Offline,
    /// Garmin asked for a longer pause.
    Paused,
    /// Garmin answered something that is no answer.
    OddAnswer,
    GarminBusy,
    Lost,
    Failed,
}

impl From<std::io::Error> for Trouble {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind::*;
        match e.kind() {
            NotFound | NotADirectory => Trouble::Missing,
            PermissionDenied | ReadOnlyFilesystem => Trouble::Denied,
            StorageFull | QuotaExceeded => Trouble::DiskFull,
            UnexpectedEof | BrokenPipe => Trouble::Lost,
            _ => Trouble::Failed,
        }
    }
}

pub type Reply = Result<(Answer, Vec<u8>), Trouble>;

/// The outside world, as the window sees it.
pub trait Host: Send + Sync {
    fn ask(&self, ask: Ask, attachment: &[u8]) -> Reply;
}
