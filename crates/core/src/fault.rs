use salus_link::Trouble;
use serde::{Serialize, Serializer};

/// Why a command failed. A code only: the window has the sentence for it, and no
/// medical text, name or path can travel inside an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Outside(Trouble),
    DisclaimerFirst,
    Locked,
    WrongPassword,
    WrongRecoveryKey,
    MistypedRecoveryKey,
    ShortPassword,
    AlreadySetUp,
    NotSetUp,
    NotFound,
    Invalid,
    /// Written by a later version of Salus.
    Newer,
    Zipped,
    Empty,
    Database,
    DatabaseDamaged,
    BackupDamaged,
}

pub type Result<T, E = Fault> = std::result::Result<T, E>;

impl Serialize for Fault {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let code = match self {
            Fault::Outside(t) => return t.serialize(to),
            Fault::DisclaimerFirst => "disclaimer_first",
            Fault::Locked => "locked",
            Fault::WrongPassword => "wrong_password",
            Fault::WrongRecoveryKey => "wrong_recovery_key",
            Fault::MistypedRecoveryKey => "mistyped_recovery_key",
            Fault::ShortPassword => "short_password",
            Fault::AlreadySetUp => "already_set_up",
            Fault::NotSetUp => "not_set_up",
            Fault::NotFound => "not_found",
            Fault::Invalid => "invalid",
            Fault::Newer => "newer",
            Fault::Zipped => "zipped",
            Fault::Empty => "empty",
            Fault::Database => "database",
            Fault::DatabaseDamaged => "database_damaged",
            Fault::BackupDamaged => "backup_damaged",
        };
        to.serialize_str(code)
    }
}

impl From<Trouble> for Fault {
    fn from(t: Trouble) -> Self {
        Fault::Outside(t)
    }
}

impl From<std::io::Error> for Fault {
    fn from(e: std::io::Error) -> Self {
        Fault::Outside(e.into())
    }
}

impl From<serde_json::Error> for Fault {
    fn from(_: serde_json::Error) -> Self {
        Fault::Invalid
    }
}

impl From<rusqlite::Error> for Fault {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::*;
        match e {
            rusqlite::Error::QueryReturnedNoRows => Fault::NotFound,
            rusqlite::Error::SqliteFailure(e, _) => match e.code {
                DiskFull => Fault::Outside(Trouble::DiskFull),
                NotADatabase | DatabaseCorrupt => Fault::DatabaseDamaged,
                ConstraintViolation => Fault::Invalid,
                _ => Fault::Database,
            },
            _ => Fault::Database,
        }
    }
}
