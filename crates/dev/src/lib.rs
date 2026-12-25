//! Stands in for the Windows parts of the helper. Dialogs are answered from a
//! list, and the "vault" is a plain folder that appears and disappears.

pub mod garmin;

use salus_core::{About, Salus};
use salus_garmin::Client;
use salus_helper::{reader_answer, reader_arguments, Broker, Desk, Pick};
use salus_link::{Host, Media, Order, Place, Reply, Task, Trouble};
use std::{
    collections::VecDeque,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};
use zeroize::Zeroizing;

pub const VAULT_PASSWORD: &str = "made-up vault password";

#[derive(Default)]
pub struct Answers {
    pub picks: Mutex<VecDeque<Vec<PathBuf>>>,
    /// What the person did not allow, by address.
    pub refused: Mutex<Vec<String>>,
    /// What left the window, such as `copy`, `folder` or `site`, and its text.
    pub given: Mutex<Vec<(&'static str, String)>>,
}

impl Answers {
    /// Answers the next dialog.
    pub fn next(&self, paths: impl IntoIterator<Item = PathBuf>) {
        self.picks
            .lock()
            .unwrap()
            .push_back(paths.into_iter().collect());
    }

    fn give(&self, what: &'static str, text: &str) -> Result<(), Trouble> {
        self.given.lock().unwrap().push((what, text.into()));
        Ok(())
    }

    /// Everything since the last time.
    pub fn given(&self) -> Vec<(&'static str, String)> {
        std::mem::take(&mut self.given.lock().unwrap())
    }
}

pub struct Bench {
    pub answers: Arc<Answers>,
    /// Plays the drive of the open vault.
    pub drive: PathBuf,
    /// Plays the store of Windows for passwords.
    key: Mutex<Option<String>>,
    garmin: Arc<garmin::Server>,
}

/// Built next to this program by `cargo build`.
fn reader() -> PathBuf {
    let mut here = std::env::current_exe().expect("a program has a path");
    while !here.join("salus-reader").is_file() {
        assert!(here.pop(), "build salus-reader first");
    }
    here.join("salus-reader")
}

impl Desk for Bench {
    fn pick(&self, _: Pick) -> Vec<PathBuf> {
        self.answers
            .picks
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_default()
    }

    fn look(&self, media: Media, task: Task, document: &[u8]) -> Reply {
        let mut child = Command::new(reader())
            .args(reader_arguments(media, task))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut to = child.stdin.take().ok_or(Trouble::Failed)?;
        let document = document.to_vec();
        std::thread::spawn(move || to.write_all(&document));
        let mut output = Vec::new();
        child
            .stdout
            .take()
            .ok_or(Trouble::Failed)?
            .read_to_end(&mut output)?;
        reader_answer(task, child.wait()?.code().unwrap_or(1) as u32, output)
    }

    fn open_vault(&self, _: &Path, vault: &Path, password: &str) -> Result<PathBuf, Trouble> {
        if password != VAULT_PASSWORD {
            return Err(Trouble::VaultPassword);
        }
        fs::create_dir_all(vault.join("content"))?;
        std::os::unix::fs::symlink(vault.join("content"), &self.drive)?;
        Ok(self.drive.clone())
    }

    fn lock_vault(&self) -> Result<(), Trouble> {
        Ok(fs::remove_file(&self.drive)?)
    }

    fn copy(&self, text: &str, _: u32) -> Result<(), Trouble> {
        self.answers.give("copy", text)
    }

    fn show_folder(&self, folder: &Path) -> Result<(), Trouble> {
        self.answers.give("folder", &folder.to_string_lossy())
    }

    fn may_open(&self, address: &str) -> bool {
        let _ = self.answers.give("asked", address);
        !self
            .answers
            .refused
            .lock()
            .unwrap()
            .iter()
            .any(|a| a == address)
    }

    fn open_site(&self, address: &str) -> Result<(), Trouble> {
        self.answers.give("site", address)
    }

    fn keep_key(&self, key: &str) -> Result<(), Trouble> {
        *self.key.lock().unwrap() = Some(key.into());
        Ok(())
    }

    fn key(&self) -> Result<Zeroizing<String>, Trouble> {
        let key = self.key.lock().unwrap().clone();
        key.map(Zeroizing::new).ok_or(Trouble::NoKey)
    }

    fn forget_key(&self) -> Result<(), Trouble> {
        *self.key.lock().unwrap() = None;
        Ok(())
    }

    /// The real connector, with a made-up Garmin on this machine.
    fn connect(&self, order: &[u8]) -> Result<Vec<u8>, Trouble> {
        let order: Order = serde_json::from_slice(order).map_err(|_| Trouble::Failed)?;
        let port = self.garmin.port;
        let report = salus_garmin::carry_out(order, |o| {
            Client::for_loopback(port, &o.key, o.token.clone(), garmin::NoWaiting)
        });
        serde_json::to_vec(&report).map_err(|_| Trouble::Failed)
    }
}

/// Marks a folder as made for invented records. Without it, this program does
/// not open a folder that already holds something.
const MARK: &str = "SYNTHETIC RECORDS ONLY";

pub struct Setup {
    pub salus: Arc<Salus>,
    pub answers: Arc<Answers>,
    pub garmin: Arc<garmin::Server>,
}

pub fn set_up(folder: &Path) -> Setup {
    fs::create_dir_all(folder).unwrap();
    let empty = fs::read_dir(folder).unwrap().next().is_none();
    assert!(
        empty || folder.join(MARK).exists(),
        "this folder may hold real records"
    );
    fs::write(folder.join(MARK), "").unwrap();
    let answers = Arc::new(Answers::default());
    let garmin = Arc::new(garmin::Server::start());
    let bench = Bench {
        answers: answers.clone(),
        drive: folder.join("vault-drive"),
        key: Mutex::new(None),
        garmin: garmin.clone(),
    };
    let host: Arc<dyn Host> = Arc::new(Broker::new(bench, folder.join("helper/places.json")));
    let about = About {
        contained: false,
        synthetic: true,
    };
    let salus = Arc::new(Salus::new(folder.join("data"), host, about).unwrap());
    Setup {
        salus,
        answers,
        garmin,
    }
}

/// What a folder needs to pass as a vault, and a stand-in for the program.
pub fn make_vault(folder: &Path) -> (PathBuf, PathBuf) {
    let vault = folder.join("vault");
    fs::create_dir_all(&vault).unwrap();
    fs::write(vault.join("vault.cryptomator"), "").unwrap();
    let program = folder.join("cryptomator-cli.exe");
    fs::write(&program, "").unwrap();
    (vault, program)
}

pub fn place_name(place: Place) -> String {
    serde_json::to_value(place)
        .unwrap()
        .as_str()
        .unwrap()
        .into()
}
