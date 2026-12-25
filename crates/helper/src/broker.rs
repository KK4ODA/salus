use crate::{
    names::{inside, may_read, may_write, plain_address},
    Desk, Pick,
};
use salus_link::{
    Answer, Ask, Found, Host, Order, Place, PlaceInfo, Reply, Report, Token, Trouble, Want,
    MOST_WANTS, PIECE,
};
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::UNIX_EPOCH,
};
use zeroize::Zeroizing;

struct Writing {
    file: File,
    part: PathBuf,
    to: PathBuf,
}

#[derive(Default)]
struct State {
    places: BTreeMap<Place, PathBuf>,
    export: Option<PathBuf>,
    /// Where the open vault appears.
    vault: Option<PathBuf>,
    picked: HashMap<u64, PathBuf>,
    reading: HashMap<u64, File>,
    writing: HashMap<u64, Writing>,
    last: u64,
    /// Garmin's access for one day. Never written down, never told to the window.
    token: Option<Token>,
}

impl State {
    fn token(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    fn folder(&self, place: Place) -> Result<&Path, Trouble> {
        let folder = match place {
            Place::Export => self.export.as_ref(),
            Place::Vault => self.vault.as_ref(),
            Place::VaultProgram => None,
            _ => self.places.get(&place),
        };
        folder.map(PathBuf::as_path).ok_or(Trouble::NotChosen)
    }
}

pub struct Broker<D> {
    desk: D,
    /// Remembers the chosen places. The window's container cannot write here.
    file: PathBuf,
    /// Remembers the addresses that the person allowed.
    sites: PathBuf,
    state: Mutex<State>,
}

fn found(token: u64, path: &Path) -> Result<Found, Trouble> {
    // A link could lead anywhere, so only real files count.
    let data = fs::symlink_metadata(path)?;
    if !data.is_file() {
        return Err(Trouble::Missing);
    }
    let changed = data
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    Ok(Found {
        token,
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        size: data.len(),
        changed: changed.map_or(0, |t| t.as_secs() as i64),
    })
}

/// Folders that nothing is left in, up to the one that Salus made.
fn sweep(path: &Path, root: &Path) {
    let mut folder = path.parent();
    while let Some(f) = folder.filter(|f| *f != root && fs::remove_dir(f).is_ok()) {
        folder = f.parent();
    }
}

/// Backups that a crash or a pulled cable cut short. A young one may still be in
/// the making on another PC that shares the folder.
fn clear_unfinished(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let age = entry.metadata().and_then(|d| d.modified());
        let old = age.is_ok_and(|t| t.elapsed().is_ok_and(|a| a.as_secs() > 86_400));
        if name.ends_with(".salusbackup.part") && old {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn write_whole(file: &Path, value: &impl serde::Serialize) -> Result<(), Trouble> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let part = file.with_extension("part");
    fs::write(
        &part,
        serde_json::to_vec_pretty(value).map_err(|_| Trouble::Failed)?,
    )?;
    Ok(fs::rename(part, file)?)
}

impl<D: Desk> Broker<D> {
    pub fn new(desk: D, file: PathBuf) -> Self {
        let places = fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Broker {
            desk,
            sites: file.with_file_name("sites.json"),
            file,
            state: Mutex::new(State {
                places,
                ..State::default()
            }),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn remember(&self, places: &BTreeMap<Place, PathBuf>) -> Result<(), Trouble> {
        write_whole(&self.file, places)
    }

    fn pick(&self, what: Pick) -> Reply {
        let paths = self.desk.pick(what);
        if paths.is_empty() {
            return Err(Trouble::Cancelled);
        }
        let mut state = self.state();
        state.picked.clear();
        let mut files = Vec::new();
        for path in paths {
            let token = state.token();
            if let Ok(file) = found(token, &path) {
                files.push(file);
                state.picked.insert(token, path);
            }
        }
        if files.is_empty() {
            return Err(Trouble::Missing);
        }
        Ok((Answer::Files { files }, vec![]))
    }

    fn pick_place(&self, place: Place) -> Result<(), Trouble> {
        let path = self
            .desk
            .pick(Pick::Place(place))
            .into_iter()
            .next()
            .ok_or(Trouble::Cancelled)?;
        match place {
            Place::Vault if !path.join("vault.cryptomator").is_file() => {
                return Err(Trouble::NotAVault)
            }
            Place::VaultProgram => {
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase();
                if !name.starts_with("cryptomator-cli") {
                    return Err(Trouble::NotTheProgram);
                }
            }
            _ => {}
        }
        let mut state = self.state();
        if place == Place::Export {
            state.export = Some(path);
            return Ok(());
        }
        let mut places = state.places.clone();
        places.insert(place, path);
        self.remember(&places)?;
        state.places = places;
        Ok(())
    }

    fn list(&self, place: Place) -> Reply {
        let folder = self.state().folder(place)?.to_path_buf();
        let mut files = Vec::new();
        for entry in fs::read_dir(folder)? {
            // Tokens are for picked files only. These are opened by name.
            if let Ok(file) = found(0, &entry?.path()) {
                if may_read(place, &file.name) {
                    files.push(file);
                }
            }
        }
        files.sort_by(|a, b| a.name.cmp(&b.name));
        Ok((Answer::Files { files }, vec![]))
    }

    fn start(&self, to: PathBuf) -> Reply {
        if let Some(folder) = to.parent() {
            fs::create_dir_all(folder)?;
        }
        // Under this name first, so that a crash cannot leave half a file under
        // the real one.
        let mut part = to.clone().into_os_string();
        part.push(".part");
        let part = PathBuf::from(part);
        let file = File::create(&part)?;
        let mut state = self.state();
        let token = state.token();
        state.writing.insert(token, Writing { file, part, to });
        Ok((Answer::Token { token }, vec![]))
    }

    fn read(&self, token: u64, offset: u64) -> Reply {
        let mut state = self.state();
        if let Some(path) = state.picked.get(&token).cloned() {
            if let std::collections::hash_map::Entry::Vacant(slot) = state.reading.entry(token) {
                slot.insert(File::open(path)?);
            }
        }
        let file = state.reading.get_mut(&token).ok_or(Trouble::Denied)?;
        file.seek(SeekFrom::Start(offset))?;
        let mut piece = Vec::new();
        file.take(PIECE as u64).read_to_end(&mut piece)?;
        if piece.is_empty() {
            // Read to the end. A picked file opens again if it is asked for.
            state.reading.remove(&token);
        }
        Ok((Answer::Piece, piece))
    }

    fn target(&self, place: Place, name: &str) -> Result<PathBuf, Trouble> {
        if !may_write(place, name) {
            return Err(Trouble::Denied);
        }
        let state = self.state();
        let folder = state.folder(place)?;
        // Making the folder of an unplugged drive would fill the wrong disk.
        if !folder.is_dir() {
            return Err(Trouble::Missing);
        }
        inside(folder, name)
    }

    fn done(result: Result<(), Trouble>) -> Reply {
        result.map(|()| (Answer::Done, vec![]))
    }

    fn open_site(&self, address: &str) -> Result<(), Trouble> {
        if !plain_address(address) {
            return Err(Trouble::Denied);
        }
        let mut sites: Vec<String> = fs::read(&self.sites)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !sites.iter().any(|s| s == address) {
            if !self.desk.may_open(address) {
                return Err(Trouble::Cancelled);
            }
            sites.push(address.into());
            write_whole(&self.sites, &sites)?;
        }
        self.desk.open_site(address)
    }

    /// The window learns what Garmin answered, and never the key or the token.
    fn garmin(&self, wants: Vec<Want>) -> Reply {
        if wants.len() > MOST_WANTS || !wants.iter().all(Want::is_plain) {
            return Err(Trouble::Denied);
        }
        let order = Order {
            key: self.desk.key()?.to_string(),
            token: self.state().token.clone(),
            wants,
        };
        let order = Zeroizing::new(serde_json::to_vec(&order).map_err(|_| Trouble::Failed)?);
        let report = Zeroizing::new(self.desk.connect(&order)?);
        let report: Report = serde_json::from_slice(&report).map_err(|_| Trouble::OddAnswer)?;
        self.state().token = report.token;
        let parts = serde_json::to_vec(&report.parts).map_err(|_| Trouble::Failed)?;
        let stopped = report.stopped;
        Ok((Answer::Garmin { stopped }, parts))
    }

    fn close_vault(&self) -> Result<(), Trouble> {
        let mut state = self.state();
        let Some(root) = state.vault.take() else {
            return Ok(());
        };
        // An open file would keep the vault from closing.
        state.writing.retain(|_, w| !w.to.starts_with(&root));
        state.reading.clear();
        drop(state);
        self.desk.lock_vault()
    }
}

impl<D: Desk> Host for Broker<D> {
    fn ask(&self, ask: Ask, attachment: &[u8]) -> Reply {
        match ask {
            Ask::PickDocuments => self.pick(Pick::Documents),
            Ask::PickNote => self.pick(Pick::Note),
            Ask::PickBackup => self.pick(Pick::Backup),
            Ask::PickCalendar => self.pick(Pick::Calendar),
            Ask::PickGarminExport => self.pick(Pick::GarminExport),
            Ask::PickPlace { place } => Self::done(self.pick_place(place)),
            Ask::ForgetPlace { place } => {
                let mut state = self.state();
                let mut places = state.places.clone();
                places.remove(&place);
                self.remember(&places)?;
                state.places = places;
                Self::done(Ok(()))
            }
            Ask::Places => {
                let places = self.state().places.clone();
                let places = places.into_iter().map(|(place, path)| PlaceInfo {
                    place,
                    shown: path.to_string_lossy().into_owned(),
                    present: path.exists(),
                });
                Ok((
                    Answer::Places {
                        places: places.collect(),
                    },
                    vec![],
                ))
            }
            Ask::List { place } => self.list(place),
            Ask::Open { place, name } => {
                if !may_read(place, &name) {
                    return Err(Trouble::Denied);
                }
                let path = inside(self.state().folder(place)?, &name)?;
                found(0, &path)?;
                let file = File::open(path)?;
                let mut state = self.state();
                let token = state.token();
                state.reading.insert(token, file);
                Ok((Answer::Token { token }, vec![]))
            }
            Ask::ReadPiece { token, offset } => self.read(token, offset),
            Ask::Create { place, name } => {
                let to = self.target(place, &name)?;
                if matches!(place, Place::Backup | Place::Drive) {
                    clear_unfinished(self.state().folder(place)?);
                }
                self.start(to)
            }
            Ask::SaveAs { name } => {
                let to = self
                    .desk
                    .pick(Pick::Save(&name))
                    .into_iter()
                    .next()
                    .ok_or(Trouble::Cancelled)?;
                self.start(to)
            }
            Ask::WritePiece { token } => {
                let mut state = self.state();
                let writing = state.writing.get_mut(&token).ok_or(Trouble::Denied)?;
                writing.file.write_all(attachment)?;
                Self::done(Ok(()))
            }
            Ask::Finish { token } => {
                let Writing { file, part, to } =
                    self.state().writing.remove(&token).ok_or(Trouble::Denied)?;
                let result = file.sync_all();
                drop(file);
                if let Err(e) = result.and_then(|()| fs::rename(&part, to)) {
                    let _ = fs::remove_file(part);
                    return Err(e.into());
                }
                Self::done(Ok(()))
            }
            Ask::Abandon { token } => {
                let mut state = self.state();
                state.reading.remove(&token);
                if let Some(Writing { file, part, .. }) = state.writing.remove(&token) {
                    drop(file);
                    let _ = fs::remove_file(part);
                }
                Self::done(Ok(()))
            }
            Ask::Rename { place, from, to } => {
                if place != Place::Vault {
                    return Err(Trouble::Denied);
                }
                let (from, to) = (self.target(place, &from)?, self.target(place, &to)?);
                found(0, &from)?;
                if let Some(folder) = to.parent() {
                    fs::create_dir_all(folder)?;
                }
                fs::rename(&from, to)?;
                sweep(&from, self.state().folder(place)?);
                Self::done(Ok(()))
            }
            Ask::Remove { place, name } => {
                if place == Place::Export {
                    return Err(Trouble::Denied);
                }
                let path = self.target(place, &name)?;
                fs::remove_file(&path)?;
                sweep(&path, self.state().folder(place)?);
                Self::done(Ok(()))
            }
            Ask::OpenVault { password } => {
                let (program, vault) = {
                    let state = self.state();
                    if state.vault.is_some() {
                        return Err(Trouble::VaultBusy);
                    }
                    let chosen = |p| state.places.get(&p).cloned().ok_or(Trouble::NotChosen);
                    (chosen(Place::VaultProgram)?, chosen(Place::Vault)?)
                };
                let root = self.desk.open_vault(&program, &vault, &password)?;
                self.state().vault = Some(root);
                Self::done(Ok(()))
            }
            Ask::LockVault => Self::done(self.close_vault()),
            Ask::Copy { seconds } => {
                let text = std::str::from_utf8(attachment).map_err(|_| Trouble::Failed)?;
                if text.len() > 200_000 {
                    return Err(Trouble::TooLarge);
                }
                Self::done(self.desk.copy(text, seconds.clamp(5, 3600)))
            }
            Ask::ShowFolder { place, name } => {
                if place != Place::Attach {
                    return Err(Trouble::Denied);
                }
                let folder = self.target(place, &name)?;
                // Only a folder. Opening a file would start a program.
                if !fs::symlink_metadata(&folder)?.is_dir() {
                    return Err(Trouble::Denied);
                }
                Self::done(self.desk.show_folder(&folder))
            }
            Ask::OpenSite { address } => Self::done(self.open_site(&address)),
            Ask::Look { media, task } => self.desk.look(media, task, attachment),
            Ask::KeepGarminKey => {
                let key = std::str::from_utf8(attachment).map_err(|_| Trouble::KeyRejected)?;
                if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
                    return Err(Trouble::KeyRejected);
                }
                self.state().token = None;
                Self::done(self.desk.keep_key(key))
            }
            Ask::ForgetGarminKey => {
                self.state().token = None;
                Self::done(self.desk.forget_key())
            }
            Ask::Garmin { wants } => self.garmin(wants),
        }
    }
}

impl<D> Drop for Broker<D> {
    fn drop(&mut self) {
        // Files that were never finished.
        let state = self.state.get_mut().unwrap_or_else(|e| e.into_inner());
        for (_, Writing { file, part, .. }) in state.writing.drain() {
            drop(file);
            let _ = fs::remove_file(part);
        }
    }
}
