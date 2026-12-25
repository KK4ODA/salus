//! The commands of the window. Each one is a name with JSON values, so that the
//! real window and the tests use exactly the same door.

use crate::{
    backup::{self, Incoming, Scratch},
    calendar, disclaimer, documents,
    fault::{Fault, Result},
    garmin::{self, export, sync},
    keys::{Key, Keyring, With},
    people, search,
    store::{self, note_event, now, set, setting, unset},
    trends, updates, vault,
};
use rusqlite::{params, Connection};
use salus_link::{Answer, Ask, Found, Host, Media, Part, Place, Task, Trouble};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};
use zeroize::Zeroize;

const DATABASE: &str = "archive.db";
const KEYS: &str = "keys.json";
const IDLE_MINUTES: u64 = 10;
/// Long enough to sign in to a portal.
const CLIPBOARD_SECONDS: i64 = 300;

/// What the program around this crate knows about itself.
#[derive(Clone, Debug, Default, Serialize)]
pub struct About {
    /// Whether Windows confirmed that this program runs in its container.
    pub contained: bool,
    /// A test build that must never hold real records.
    pub synthetic: bool,
}

struct Session {
    db: Connection,
    key: Key,
    keys: Keyring,
    touched: Instant,
}

pub struct Salus {
    folder: PathBuf,
    host: Arc<dyn Host>,
    about: About,
    session: Mutex<Option<Session>>,
    picked_backup: Mutex<Option<u64>>,
    /// One long job at a time: a backup, filling the vault, or an export.
    job: Mutex<()>,
    /// One visit to Garmin at a time.
    visit: Mutex<()>,
}

#[derive(Deserialize)]
struct Id {
    id: i64,
}

fn from<T: DeserializeOwned>(args: Value) -> Result<T> {
    Ok(serde_json::from_value(args)?)
}

fn to(value: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(value)?)
}

fn older_than(at: Option<&str>, days: i64) -> bool {
    let at = at.and_then(|a| OffsetDateTime::parse(a, &Rfc3339).ok());
    at.is_none_or(|a| {
        OffsetDateTime::now_utc() - a > time::Duration::days(days) - time::Duration::hours(1)
    })
}

fn files(answer: Answer) -> Result<Vec<Found>> {
    match answer {
        Answer::Files { files } => Ok(files),
        _ => Err(Fault::Outside(Trouble::Failed)),
    }
}

impl Salus {
    /// The folder belongs to Salus alone and holds only encrypted records.
    pub fn new(folder: PathBuf, host: Arc<dyn Host>, about: About) -> Result<Self> {
        fs::create_dir_all(folder.join("work"))?;
        for entry in fs::read_dir(folder.join("work"))? {
            // A crash can leave an encrypted working copy.
            fs::remove_file(entry?.path())?;
        }
        Ok(Salus {
            folder,
            host,
            about,
            session: Mutex::new(None),
            picked_backup: Mutex::new(None),
            job: Mutex::new(()),
            visit: Mutex::new(()),
        })
    }

    fn work(&self) -> PathBuf {
        self.folder.join("work")
    }

    fn slot(&self) -> MutexGuard<'_, Option<Session>> {
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs with the open archive. A lock in the meantime ends the job at its
    /// next step.
    fn with<T>(&self, job: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
        job(self.slot().as_mut().ok_or(Fault::Locked)?)
    }

    pub fn is_open(&self) -> bool {
        self.slot().is_some()
    }

    pub fn lock(&self, why: &'static str) {
        if let Some(session) = self.slot().take() {
            let _ = note_event(&session.db, why);
        }
    }

    /// Locks after the chosen time without use. Call it every few seconds.
    pub fn lock_if_idle(&self) -> bool {
        let idle = {
            let slot = self.slot();
            let Some(session) = slot.as_ref() else {
                return false;
            };
            let minutes = setting(&session.db, "idle_minutes")
                .ok()
                .flatten()
                .and_then(|m| m.parse().ok());
            session.touched.elapsed() >= Duration::from_secs(60 * minutes.unwrap_or(IDLE_MINUTES))
        };
        if idle {
            self.lock("locked_idle");
        }
        idle
    }

    pub fn call(&self, name: &str, args: Value) -> Result<Value> {
        if let Some(session) = self.slot().as_mut() {
            // What the window does by itself is not use.
            if !matches!(name, "state" | "due" | "scan_import_folder" | "garmin_sync") {
                session.touched = Instant::now();
            }
        }
        if !matches!(name, "state" | "accept_disclaimer")
            && disclaimer::accepted(&self.folder).is_none()
        {
            return Err(Fault::DisclaimerFirst);
        }
        match name {
            "state" => self.state(),
            "accept_disclaimer" => Ok(json!(disclaimer::accept(&self.folder)?)),
            "touch" => Ok(Value::Null),
            "lock" => {
                self.lock("locked");
                Ok(Value::Null)
            }
            "create" => self.create(args),
            "unlock" => self.unlock(args),
            "recover" => self.recover(args),
            "change_password" => self.change_password(args),
            "new_recovery_key" => self.new_recovery_key(args),
            "check_recovery_key" => self.check_recovery_key(args),
            "pick_backup" => self.pick_backup(),
            "restore" => self.restore(args),

            "dashboard" => self.dashboard(),
            "due" => self.due(),

            "pick_documents" => to(files(self.host.ask(Ask::PickDocuments, &[])?.0)?),
            "scan_import_folder" => self.scan(),
            "import" => self.import(args),
            "documents" => self.with(|s| to(documents::all(&s.db)?)),
            "document" => {
                let Id { id } = from(args)?;
                self.with(|s| to(documents::one(&s.db, id)?))
            }
            "page" => self.page(args),
            "change_document" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                    field: documents::Field,
                    value: String,
                }
                let a: A = from(args)?;
                self.with(|s| {
                    documents::change(&mut s.db, a.id, a.field, &a.value)?;
                    to(documents::one(&s.db, a.id)?)
                })
            }
            "file_documents" => {
                #[derive(Deserialize)]
                struct A {
                    ids: Vec<i64>,
                }
                let A { ids } = from(args)?;
                self.with(|s| to(documents::file(&mut s.db, &ids)?))
            }
            "unfile_document" => {
                let Id { id } = from(args)?;
                self.with(|s| to(documents::unfile(&s.db, id)?))
            }
            "remove_document" => {
                let Id { id } = from(args)?;
                self.with(|s| to(documents::remove(&mut s.db, id)?))
            }
            "save_original" => {
                let Id { id } = from(args)?;
                let original = self.with(|s| documents::original(&s.db, id))?;
                backup::send(
                    &*self.host,
                    Ask::SaveAs {
                        name: original.name,
                    },
                    &mut original.content.as_slice(),
                )?;
                self.with(|s| to(note_event(&s.db, "original_saved")?))
            }

            "people" => self.with(|s| to(people::all(&s.db)?)),
            "save_person" => {
                #[derive(Deserialize)]
                struct A {
                    id: Option<i64>,
                    #[serde(flatten)]
                    details: people::Details,
                }
                let a: A = from(args)?;
                self.with(|s| {
                    let change = s.db.transaction()?;
                    let id = people::save(&change, a.id, &a.details, "you")?;
                    change.commit()?;
                    to(id)
                })
            }
            "remove_person" => {
                let Id { id } = from(args)?;
                self.with(|s| to(people::remove(&s.db, id)?))
            }
            "pick_note" => self.pick_note(),
            "import_people" => self.import_people(args),

            "visits" => self.with(|s| to(people::visits(&s.db)?)),
            "save_visit" => {
                #[derive(Deserialize)]
                struct A {
                    id: Option<i64>,
                    #[serde(flatten)]
                    details: people::VisitDetails,
                }
                let a: A = from(args)?;
                self.with(|s| to(people::save_visit(&s.db, a.id, &a.details)?))
            }
            "after_visit" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                    #[serde(flatten)]
                    after: people::After,
                    /// Tests that the person adds, one on each line.
                    #[serde(default)]
                    tests: String,
                }
                let a: A = from(args)?;
                self.with(|s| {
                    let change = s.db.transaction()?;
                    if a.after.state == "cancelled" {
                        updates::is_free(&change, a.id)?;
                    }
                    people::after_visit(&change, a.id, &a.after)?;
                    updates::add_expected(&change, a.id, &a.tests)?;
                    to(change.commit()?)
                })
            }
            "visit_of_document" => {
                let Id { id } = from(args)?;
                self.with(|s| to(updates::visit_of(&mut s.db, id)?))
            }
            "change_expected" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                    result: Option<i64>,
                    #[serde(default)]
                    dropped: bool,
                }
                let a: A = from(args)?;
                self.with(|s| to(updates::change_expected(&s.db, a.id, a.result, a.dropped)?))
            }
            "pick_calendar" => self.pick_calendar(args),
            "import_visits" => self.import_visits(args),
            "remove_visit" => {
                let Id { id } = from(args)?;
                self.with(|s| {
                    updates::is_free(&s.db, id)?;
                    to(people::remove_visit(&s.db, id)?)
                })
            }

            _ if name.starts_with("update") => self.update(name, args),
            "open_portal" => {
                let Id { id } = from(args)?;
                let portal: String = self.with(|s| {
                    Ok(s.db
                        .query_row("SELECT portal FROM person WHERE id = ?1", [id], |r| {
                            r.get(0)
                        })?)
                })?;
                let address = updates::portal_address(&portal)?;
                self.host.ask(Ask::OpenSite { address }, &[])?;
                self.with(|s| to(note_event(&s.db, "portal_opened")?))
            }

            "search" => {
                #[derive(Deserialize)]
                struct A {
                    text: String,
                    limit: usize,
                }
                let a: A = from(args)?;
                self.with(|s| to(search::search(&s.db, &a.text, a.limit.min(200))?))
            }

            "archive" => self.archive(),
            "pick_place" => {
                let place = self.place(args)?;
                self.with(|_| Ok(()))?;
                self.host.ask(Ask::PickPlace { place }, &[])?;
                if place == Place::Import {
                    // A new folder starts afresh, whatever an earlier one held.
                    self.with(|s| Ok(s.db.execute("DELETE FROM seen", [])?))?;
                }
                self.archive()
            }
            "forget_place" => {
                let place = self.place(args)?;
                self.with(|_| Ok(()))?;
                self.host.ask(Ask::ForgetPlace { place }, &[])?;
                self.archive()
            }
            "backup" => self.backup(args),
            "set_vault_password" => {
                #[derive(Deserialize)]
                struct A {
                    password: String,
                }
                let mut a: A = from(args)?;
                let result = self.with(|s| match a.password.as_str() {
                    "" => unset(&s.db, "vault_password"),
                    p => set(&s.db, "vault_password", p),
                });
                a.password.zeroize();
                to(result?)
            }
            "fill_vault" => self.fill_vault(),
            "export" => self.export(),

            _ if name.starts_with("garmin") => self.garmin(name, args),
            "trends" => {
                #[derive(Deserialize)]
                struct A {
                    from: String,
                    to: String,
                }
                let a: A = from(args)?;
                self.with(|s| trends::trends(&s.db, &a.from, &a.to))
            }
            "compare" => {
                #[derive(Deserialize)]
                struct A {
                    day: String,
                    span: i64,
                    today: String,
                }
                let a: A = from(args)?;
                self.with(|s| trends::compare(&s.db, &a.day, a.span, &a.today))
            }
            "events" => {
                #[derive(Deserialize)]
                struct A {
                    from: String,
                    to: String,
                }
                let a: A = from(args)?;
                let (from, until) = (updates::day(&a.from)?, updates::day(&a.to)?);
                self.with(|s| to(trends::events(&s.db, from, until)?))
            }
            "save_mark" => {
                #[derive(Deserialize)]
                struct A {
                    day: String,
                    text: String,
                }
                let a: A = from(args)?;
                self.with(|s| to(trends::save_mark(&s.db, &a.day, &a.text)?))
            }
            "remove_mark" => {
                let Id { id } = from(args)?;
                self.with(|s| to(trends::remove_mark(&s.db, id)?))
            }

            "privacy" => self.privacy(),
            "settings" => self.with(|s| settings(&s.db)),
            "change_setting" => self.change_setting(args),
            "report" => self.with(|s| Ok(json!(report(&s.db, &self.about)?))),
            "save_report" => {
                let text = self.with(|s| report(&s.db, &self.about))?;
                let name = "salus-report.txt".into();
                to(backup::send(
                    &*self.host,
                    Ask::SaveAs { name },
                    &mut text.as_bytes(),
                )?)
            }
            _ => Err(Fault::Invalid),
        }
    }

    // ---------- opening ----------

    fn state(&self) -> Result<Value> {
        let accepted = disclaimer::accepted(&self.folder);
        let stage = match () {
            _ if accepted.is_none() => "disclaimer",
            _ if self.is_open() => "open",
            _ if self.folder.join(KEYS).exists() => "locked",
            _ => "setup",
        };
        Ok(json!({
            "stage": stage,
            "disclaimer": disclaimer::text(),
            "accepted_at": accepted.map(|a| a.accepted_at),
            "version": env!("CARGO_PKG_VERSION"),
            "contained": self.about.contained,
            "synthetic": self.about.synthetic,
        }))
    }

    fn keys(&self) -> Result<Keyring> {
        let bytes = match fs::read(self.folder.join(KEYS)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(Fault::NotSetUp),
            other => other?,
        };
        serde_json::from_slice(&bytes).map_err(|_| Fault::DatabaseDamaged)
    }

    fn write_keys(&self, folder: &Path, keys: &Keyring) -> Result<()> {
        let part = folder.join("keys.part");
        let mut file = fs::File::create(&part)?;
        std::io::Write::write_all(&mut file, &serde_json::to_vec_pretty(keys)?)?;
        file.sync_all()?;
        drop(file);
        Ok(fs::rename(part, folder.join(KEYS))?)
    }

    fn create(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            password: String,
        }
        let mut a: A = from(args)?;
        if self.folder.join(KEYS).exists() {
            return Err(Fault::AlreadySetUp);
        }
        let made = Keyring::new(&a.password);
        a.password.zeroize();
        let (keys, key, recovery) = made?;
        // Without a key file, a database here is from a setup that was cut short.
        let _ = fs::remove_file(self.folder.join(DATABASE));
        let db = store::create(&self.folder.join(DATABASE), &key)?;
        note_event(&db, "created")?;
        self.write_keys(&self.folder, &keys)?;
        *self.slot() = Some(Session {
            db,
            key,
            keys,
            touched: Instant::now(),
        });
        Ok(json!({ "recovery_key": recovery }))
    }

    fn enter(&self, keys: Keyring, key: Key, code: &'static str) -> Result<()> {
        let db = store::open(&self.folder.join(DATABASE), &key)?;
        note_event(&db, code)?;
        *self.slot() = Some(Session {
            db,
            key,
            keys,
            touched: Instant::now(),
        });
        Ok(())
    }

    fn unlock(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            password: String,
        }
        let mut a: A = from(args)?;
        let keys = self.keys()?;
        let key = keys.open(With::Password(&a.password));
        a.password.zeroize();
        self.enter(keys, key?, "unlocked")?;
        Ok(Value::Null)
    }

    fn recover(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            recovery_key: String,
            password: String,
        }
        let mut a: A = from(args)?;
        let mut keys = self.keys()?;
        let key = keys.open(With::Recovery(&a.recovery_key))?;
        keys.set_password(&key, &a.password)?;
        a.password.zeroize();
        a.recovery_key.zeroize();
        self.write_keys(&self.folder, &keys)?;
        self.enter(keys, key, "recovered")?;
        Ok(Value::Null)
    }

    fn change_password(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            current: String,
            password: String,
        }
        let mut a: A = from(args)?;
        self.with(|s| {
            s.keys.open(With::Password(&a.current))?;
            let mut keys = s.keys.clone();
            keys.set_password(&s.key, &a.password)?;
            self.write_keys(&self.folder, &keys)?;
            s.keys = keys;
            note_event(&s.db, "password_changed")
        })?;
        a.current.zeroize();
        a.password.zeroize();
        Ok(Value::Null)
    }

    fn new_recovery_key(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            password: String,
        }
        let mut a: A = from(args)?;
        let recovery = self.with(|s| {
            s.keys.open(With::Password(&a.password))?;
            let mut keys = s.keys.clone();
            let recovery = keys.replace_recovery_key(&s.key)?;
            self.write_keys(&self.folder, &keys)?;
            s.keys = keys;
            unset(&s.db, "recovery_checked_at")?;
            note_event(&s.db, "recovery_key_replaced")?;
            Ok(recovery)
        })?;
        a.password.zeroize();
        Ok(json!({ "recovery_key": recovery }))
    }

    /// The person types the key from their paper copy.
    fn check_recovery_key(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            recovery_key: String,
        }
        let mut a: A = from(args)?;
        self.with(|s| {
            s.keys.open(With::Recovery(&a.recovery_key))?;
            set(&s.db, "recovery_checked_at", now())?;
            note_event(&s.db, "recovery_key_checked")
        })?;
        a.recovery_key.zeroize();
        Ok(Value::Null)
    }

    fn pick_backup(&self) -> Result<Value> {
        let picked = files(self.host.ask(Ask::PickBackup, &[])?.0)?;
        let file = picked.first().ok_or(Fault::Outside(Trouble::Cancelled))?;
        let head = backup::read_head(&mut Incoming::picked(&*self.host, file.token))?;
        *self.picked_backup.lock().unwrap_or_else(|e| e.into_inner()) = Some(file.token);
        Ok(json!({
            "name": file.name, "size": file.size, "created_at": head.created_at, "salus": head.salus,
            "replaces": self.folder.join(KEYS).exists(),
        }))
    }

    /// Unpacks and checks the backup beside the present archive, then switches.
    /// The present archive is set aside and never deleted.
    fn restore(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            password: Option<String>,
            recovery_key: Option<String>,
            new_password: Option<String>,
        }
        let mut a: A = from(args)?;
        // The file stays chosen, so that a mistyped password can be tried again.
        let picked = *self.picked_backup.lock().unwrap_or_else(|e| e.into_inner());
        let mut file = Incoming::picked(&*self.host, picked.ok_or(Fault::NotFound)?);
        let head = backup::read_head(&mut file)?;
        let mut keys = head.keys.clone();
        let key = match (&a.password, &a.recovery_key) {
            (Some(p), _) => keys.open(With::Password(p))?,
            (None, Some(r)) => {
                let key = keys.open(With::Recovery(r))?;
                keys.set_password(&key, a.new_password.as_deref().unwrap_or_default())?;
                key
            }
            _ => return Err(Fault::Invalid),
        };
        a.password.zeroize();
        a.recovery_key.zeroize();
        a.new_password.zeroize();
        let fresh = Scratch::new(&self.work(), "restore.db")?;
        backup::unpack(&mut file, &head, &fresh.0)?;
        let documents = store::check(&store::open(&fresh.0, &key)?)?;

        self.lock("replaced");
        if self.folder.join(KEYS).exists() {
            let aside = self
                .folder
                .join(format!("replaced-{}", now().replace(':', "")));
            fs::create_dir_all(&aside)?;
            fs::rename(self.folder.join(DATABASE), aside.join(DATABASE))?;
            fs::rename(self.folder.join(KEYS), aside.join(KEYS))?;
        }
        fs::rename(&fresh.0, self.folder.join(DATABASE))?;
        self.write_keys(&self.folder, &keys)?;
        self.enter(keys, key, "restored")?;
        Ok(json!({ "documents": documents }))
    }

    // ---------- documents ----------

    fn scan(&self) -> Result<Value> {
        self.with(|_| Ok(()))?;
        let found = match self.host.ask(
            Ask::List {
                place: Place::Import,
            },
            &[],
        ) {
            Err(Trouble::NotChosen | Trouble::Missing) => vec![],
            other => files(other?.0)?,
        };
        self.with(|s| {
            let mut query =
                s.db.prepare("SELECT 1 FROM seen WHERE name = ?1 AND size = ?2 AND changed = ?3")?;
            let mut new = Vec::new();
            for f in found {
                // Unfinished downloads and Windows' own files are left alone.
                let low = f.name.to_lowercase();
                let skip = low.starts_with(['.', '~'])
                    || ["desktop.ini", "thumbs.db"].contains(&low.as_str())
                    || [".part", ".tmp", ".crdownload"]
                        .iter()
                        .any(|e| low.ends_with(e));
                if !skip && !query.exists(params![f.name, f.size as i64, f.changed])? {
                    new.push(f);
                }
            }
            to(new)
        })
    }

    fn import(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            file: Found,
            #[serde(default)]
            from_folder: bool,
        }
        let A { file, from_folder } = from(args)?;
        self.with(|_| Ok(()))?;
        let result = self.import_one(&file, from_folder);
        if from_folder && !matches!(result, Err(Fault::Locked | Fault::Outside(_))) {
            // Also when it cannot be imported, so that it is not offered forever.
            self.with(|s| {
                Ok(s.db.execute(
                    "INSERT OR IGNORE INTO seen (name, size, changed) VALUES (?1, ?2, ?3)",
                    params![file.name, file.size as i64, file.changed],
                )?)
            })?;
        }
        to(result?)
    }

    fn import_one(&self, file: &Found, from_folder: bool) -> Result<documents::Imported> {
        if file.size > documents::LARGEST {
            return Err(Fault::Outside(Trouble::TooLarge));
        }
        let mut bytes = Vec::new();
        if from_folder {
            let mut incoming = Incoming::open(&*self.host, Place::Import, &file.name)?;
            (&mut incoming)
                .take(documents::LARGEST + 1)
                .read_to_end(&mut bytes)?;
        } else {
            let mut incoming = Incoming::picked(&*self.host, file.token);
            (&mut incoming)
                .take(documents::LARGEST + 1)
                .read_to_end(&mut bytes)?;
        }
        if bytes.is_empty() {
            return Err(Fault::Empty);
        }
        if bytes.len() as u64 > documents::LARGEST {
            return Err(Fault::Outside(Trouble::TooLarge));
        }
        if let Some(document) =
            self.with(|s| documents::find(&s.db, &store::fingerprint(&bytes)))?
        {
            return Ok(documents::Imported::Same { document });
        }
        let seen = documents::look(&*self.host, &file.name, &bytes)?;
        let source = if from_folder { "folder" } else { "picked" };
        self.with(|s| documents::add(&mut s.db, &file.name, &bytes, seen, source))
    }

    /// A picture of one page, drawn by the restricted reader.
    fn page(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            id: i64,
            /// Counted from 1, as everywhere but in the reader.
            number: u32,
            width: u32,
        }
        let a: A = from(args)?;
        let number = a.number.checked_sub(1).ok_or(Fault::Invalid)?;
        let original = self.with(|s| documents::original(&s.db, a.id))?;
        let media = match original.media.as_str() {
            "application/pdf" => Media::Pdf,
            m if m.starts_with("image/") => Media::Image,
            _ => return Err(Fault::Invalid),
        };
        let task = Task::Page {
            number,
            width: a.width.clamp(200, 3000),
        };
        match self
            .host
            .ask(Ask::Look { media, task }, &original.content)?
        {
            (Answer::Picture { pages }, picture) => Ok(
                json!({ "pages": pages, "picture": format!("data:image/png;base64,{}", base64(&picture)) }),
            ),
            _ => Err(Fault::Outside(Trouble::Failed)),
        }
    }

    // ---------- people ----------

    fn pick_note(&self) -> Result<Value> {
        self.with(|_| Ok(()))?;
        let picked = files(self.host.ask(Ask::PickNote, &[])?.0)?;
        let file = picked.first().ok_or(Fault::Outside(Trouble::Cancelled))?;
        let mut text = String::new();
        let mut incoming = Incoming::picked(&*self.host, file.token);
        (&mut incoming)
            .take(5 << 20)
            .read_to_string(&mut text)
            .map_err(|_| Fault::Invalid)?;
        self.with(|s| to(people::candidates(&s.db, &text)?))
    }

    fn pick_calendar(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            from: String,
        }
        let a: A = from(args)?;
        updates::day(&a.from)?;
        self.with(|_| Ok(()))?;
        let picked = files(self.host.ask(Ask::PickCalendar, &[])?.0)?;
        let file = picked.first().ok_or(Fault::Outside(Trouble::Cancelled))?;
        let mut text = Vec::new();
        let mut incoming = Incoming::picked(&*self.host, file.token);
        (&mut incoming).take(50 << 20).read_to_end(&mut text)?;
        let text = String::from_utf8(text).map_err(|_| Fault::Invalid)?;
        if !text.contains("BEGIN:VCALENDAR") {
            return Err(Fault::Invalid);
        }
        self.with(|s| to(calendar::read(&s.db, &text, &a.from)?))
    }

    fn import_visits(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct One {
            visit_id: Option<i64>,
            calendar_id: String,
            date: String,
            time: String,
            person_id: Option<i64>,
            title: String,
            cancelled: bool,
        }
        #[derive(Deserialize)]
        struct A {
            visits: Vec<One>,
        }
        let a: A = from(args)?;
        self.with(|s| {
            let change = s.db.transaction()?;
            for one in &a.visits {
                let calendar = Some(one.calendar_id.clone()).filter(|c| !c.is_empty());
                let id = match one.visit_id {
                    Some(id) => {
                        // Only what the calendar knows better.
                        let done = change.execute(
                            "UPDATE visit SET date = ?2, time = ?3, calendar_id = ?4 WHERE id = ?1",
                            params![id, one.date, one.time, calendar],
                        )?;
                        if done == 0 || !people::valid_date(&one.date) {
                            return Err(Fault::Invalid);
                        }
                        id
                    }
                    None => people::save_visit(
                        &change,
                        None,
                        &people::VisitDetails {
                            date: one.date.clone(),
                            time: one.time.clone(),
                            person_id: one.person_id,
                            reason: String::new(),
                            // Not the reason, which a message would repeat.
                            note: format!("From your calendar: {}", one.title),
                            calendar_id: calendar,
                        },
                    )?,
                };
                if one.cancelled {
                    updates::is_free(&change, id)?;
                    change.execute("UPDATE visit SET state = 'cancelled' WHERE id = ?1", [id])?;
                }
            }
            change.commit()?;
            to(a.visits.len())
        })
    }

    // ---------- updates for the primary care physician ----------

    fn update(&self, name: &str, args: Value) -> Result<Value> {
        /// Every answer is the whole update, so that the window never guesses.
        fn shown(s: &Session, id: i64) -> Result<Value> {
            to(updates::show(&s.db, id)?)
        }
        match name {
            "updates" => {
                #[derive(Deserialize)]
                struct A {
                    today: String,
                }
                let a: A = from(args)?;
                self.with(|s| {
                    let change = s.db.transaction()?;
                    let all = json!({
                        "visits": updates::overview(&change, &a.today)?,
                        "loose": updates::loose(&change)?,
                        "history": updates::history(&change)?,
                        "recipient": updates::recipient(&change).ok(),
                    });
                    change.commit()?;
                    Ok(all)
                })
            }
            "update" => {
                let Id { id } = from(args)?;
                self.with(|s| shown(s, id))
            }
            "update_start" => {
                #[derive(Deserialize)]
                struct A {
                    visit: i64,
                }
                let A { visit } = from(args)?;
                self.with(|s| to(updates::start(&mut s.db, visit)?))
            }
            "update_change" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                    #[serde(flatten)]
                    change: updates::Change,
                }
                let a: A = from(args)?;
                self.with(|s| {
                    updates::change(&mut s.db, a.id, &a.change)?;
                    shown(s, a.id)
                })
            }
            "update_text" | "update_approve" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                    subject: String,
                    body: String,
                }
                let a: A = from(args)?;
                self.with(|s| {
                    if name == "update_text" {
                        updates::save_text(&s.db, a.id, &a.subject, &a.body)?;
                    } else {
                        updates::approve(&mut s.db, a.id, &a.subject, &a.body)?;
                    }
                    shown(s, a.id)
                })
            }
            "update_recipient" => {
                #[derive(Deserialize)]
                struct A {
                    print: String,
                }
                let A { print } = from(args)?;
                self.with(|s| to(updates::confirm_recipient(&s.db, &print)?))
            }
            "update_copy" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                    #[serde(default)]
                    subject: bool,
                }
                let a: A = from(args)?;
                let (text, seconds) = self.with(|s| {
                    let text = updates::hand_over(&mut s.db, a.id, a.subject)?;
                    Ok((
                        text,
                        updates::number(&s.db, "clipboard_seconds", CLIPBOARD_SECONDS)?,
                    ))
                })?;
                let seconds = seconds as u32;
                if let Err(t) = self.host.ask(Ask::Copy { seconds }, text.as_bytes()) {
                    if !a.subject {
                        self.with(|s| updates::not_handed(&s.db, a.id))?;
                    }
                    return Err(t.into());
                }
                self.with(|s| shown(s, a.id))
            }
            "update_files" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                    /// JPG and PNG pictures of each page, for a portal that takes nothing else.
                    pictures: bool,
                }
                let a: A = from(args)?;
                self.make_copies(a.id, a.pictures)
            }
            "update_show_files" => {
                let Id { id } = from(args)?;
                let copies = self.with(|s| updates::copies(&s.db, id))?;
                let folder = copies.first().and_then(|c| c.split('/').next());
                let name = folder.ok_or(Fault::NotFound)?.to_string();
                let place = Place::Attach;
                to(self
                    .host
                    .ask(Ask::ShowFolder { place, name }, &[])
                    .map(|_| ())?)
            }
            "update_remove_files" => {
                let Id { id } = from(args)?;
                self.remove_copies(id)?;
                self.with(|s| shown(s, id))
            }
            "update_sent" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                    on: String,
                    today: String,
                    reply_wanted: bool,
                }
                let a: A = from(args)?;
                self.with(|s| {
                    updates::sent(&mut s.db, a.id, &a.on, &a.today, a.reply_wanted)?;
                    shown(s, a.id)
                })
            }
            "update_reply" => {
                #[derive(Deserialize)]
                struct A {
                    id: i64,
                    on: String,
                    document: Option<i64>,
                    note: String,
                }
                let a: A = from(args)?;
                self.with(|s| {
                    updates::reply(&mut s.db, a.id, &a.on, a.document, &a.note)?;
                    shown(s, a.id)
                })
            }
            "update_not_sent" | "update_edit" => {
                let Id { id } = from(args)?;
                self.with(|s| {
                    if name == "update_edit" {
                        updates::edit_again(&mut s.db, id)?;
                    } else {
                        updates::not_sent(&mut s.db, id)?;
                    }
                    shown(s, id)
                })
            }
            "update_discard" => {
                let Id { id } = from(args)?;
                self.with(|s| to(updates::discard(&s.db, id)?))
            }
            _ => Err(Fault::Invalid),
        }
    }

    /// Puts readable copies of the approved attachments into the chosen folder.
    fn make_copies(&self, id: i64, pictures: bool) -> Result<Value> {
        let _job = self.one_job()?;
        let wanted = self.with(|s| updates::attachments(&s.db, id))?;
        if wanted.is_empty() {
            return Err(Fault::Empty);
        }
        // An earlier set could otherwise be attached by mistake.
        self.remove_copies(id)?;
        let folder = format!("Salus attachments {}", now().replace(':', ""));
        let save = |name: String, content: &[u8]| -> Result<()> {
            let name = format!("{folder}/{name}");
            // Noted first, so that no copy is left behind unnoticed.
            self.with(|s| updates::add_copy(&s.db, id, &name))?;
            self.copy_out(Place::Attach, &name, content)
        };
        let mut left = Vec::new();
        for (i, document) in wanted.into_iter().enumerate() {
            let (original, title) = self.with(|s| {
                let title: String = s.db.query_row(
                    "SELECT title FROM document WHERE id = ?1",
                    [document],
                    |r| r.get(0),
                )?;
                Ok((documents::original(&s.db, document)?, title))
            })?;
            let name = format!("{} {}", i + 1, vault::clean(&title, 80));
            let media = match original.media.as_str() {
                "application/pdf" => Some(Media::Pdf),
                "image/jpeg" | "image/png" => None,
                m if m.starts_with("image/") => Some(Media::Image),
                _ if pictures => {
                    left.push(title);
                    continue;
                }
                _ => None,
            };
            let Some(media) = media.filter(|_| pictures) else {
                let ending = match original.name.rsplit_once('.') {
                    Some((_, e)) => format!(".{}", vault::clean(e, 8).to_lowercase()),
                    None => String::new(),
                };
                save(format!("{name}{ending}"), &original.content)?;
                continue;
            };
            let mut number = 0;
            loop {
                let task = Task::Page {
                    number,
                    width: 1700,
                };
                let (answer, picture) = self
                    .host
                    .ask(Ask::Look { media, task }, &original.content)?;
                let Answer::Picture { pages } = answer else {
                    return Err(Fault::Outside(Trouble::Failed));
                };
                let page = if pages > 1 {
                    format!(", page {}", number + 1)
                } else {
                    String::new()
                };
                save(format!("{name}{page}.png"), &picture)?;
                number += 1;
                if number >= pages {
                    break;
                }
            }
        }
        self.with(|s| note_event(&s.db, "attachments_saved"))?;
        Ok(json!({ "left": left }))
    }

    fn remove_copies(&self, id: i64) -> Result<()> {
        let place = Place::Attach;
        for name in self.with(|s| updates::copies(&s.db, id))? {
            let ask = Ask::Remove {
                place,
                name: name.clone(),
            };
            match self.host.ask(ask, &[]) {
                Ok(_) | Err(Trouble::Missing) => {}
                Err(t) => return Err(t.into()),
            }
            self.with(|s| updates::forget_copy(&s.db, id, &name))?;
        }
        Ok(())
    }

    fn import_people(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct One {
            existing: Option<i64>,
            #[serde(flatten)]
            details: people::Details,
        }
        #[derive(Deserialize)]
        struct A {
            people: Vec<One>,
        }
        let a: A = from(args)?;
        self.with(|s| {
            let change = s.db.transaction()?;
            for one in &a.people {
                match one.existing {
                    Some(id) => people::merge(&change, id, &one.details)?,
                    None => people::save(&change, None, &one.details, "obsidian")?,
                };
            }
            change.commit()?;
            to(a.people.len())
        })
    }

    // ---------- Garmin ----------

    fn garmin(&self, name: &str, args: Value) -> Result<Value> {
        match name {
            "garmin" => {}
            "garmin_pick_export" => {
                self.with(|_| Ok(()))?;
                let picked = files(self.host.ask(Ask::PickGarminExport, &[])?.0)?;
                let file = picked.first().ok_or(Fault::Outside(Trouble::Cancelled))?;
                let inside = export::look(&export::open(&*self.host, file)?)?;
                return Ok(json!({ "file": file, "inside": inside }));
            }
            "garmin_import" => return self.garmin_import(args),
            "garmin_connect" => {
                #[derive(Deserialize)]
                struct A {
                    key: String,
                    /// The day on which the key ends, when the person knows it.
                    ends: String,
                    today: String,
                }
                let mut a: A = from(args)?;
                let today = updates::day(&a.today)?;
                if !a.ends.is_empty() {
                    updates::day(&a.ends)?;
                }
                self.with(|_| Ok(()))?;
                let kept = self.host.ask(Ask::KeepGarminKey, a.key.trim().as_bytes());
                a.key.zeroize();
                kept?;
                self.with(|s| {
                    sync::connected(&s.db, &a.ends, today)?;
                    note_event(&s.db, "garmin_connected")
                })?;
            }
            "garmin_disconnect" => {
                self.with(|_| Ok(()))?;
                self.host.ask(Ask::ForgetGarminKey, &[])?;
                self.with(|s| {
                    sync::disconnected(&s.db)?;
                    note_event(&s.db, "garmin_disconnected")
                })?;
            }
            "garmin_sync" => return self.garmin_sync(args),
            "garmin_again" => self.with(|s| sync::again(&s.db))?,
            "garmin_remove" => self.with(|s| {
                garmin::remove(&mut s.db)?;
                note_event(&s.db, "garmin_removed")
            })?,
            _ => return Err(Fault::Invalid),
        }
        self.with(|s| garmin::status(&s.db))
    }

    /// Reads one file of the export, so that the window can show how far it is and
    /// a break in between costs nothing.
    fn garmin_import(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            file: Found,
            number: usize,
        }
        let a: A = from(args)?;
        self.with(|_| Ok(()))?;
        let mut zip = export::open(&*self.host, &a.file)?;
        let step = export::read_one(&mut zip, a.number, a.file.changed, |job| {
            self.with(|s| job(&mut s.db))
        })?;
        if step.is_none() {
            self.with(|s| note_event(&s.db, "garmin_imported"))?;
        }
        to(step)
    }

    /// One order for the connector. The window repeats it until nothing is left.
    fn garmin_sync(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            today: String,
            /// Empty in the first step, then what that step answered.
            began: Option<String>,
        }
        let a: A = from(args)?;
        let today = updates::day(&a.today)?;
        let _visit = self
            .visit
            .try_lock()
            .map_err(|_| Fault::Outside(Trouble::GarminBusy))?;
        let plan = self.with(|s| sync::plan(&s.db, a.began, today))?;
        let answer = if plan.wants.is_empty() {
            Ok((vec![], None))
        } else {
            // The archive stays free while Garmin answers.
            let wants = plan.wants.clone();
            match self.host.ask(Ask::Garmin { wants }, &[]) {
                Ok((Answer::Garmin { stopped }, parts)) => {
                    Ok((serde_json::from_slice::<Vec<Part>>(&parts)?, stopped))
                }
                Ok(_) => Err(Trouble::Failed),
                Err(trouble) => Err(trouble),
            }
        };
        let (parts, stopped) = answer.unwrap_or_else(|t| (vec![], Some(t)));
        self.with(|s| {
            let (kept, stopped) = sync::take(&mut s.db, &plan, &parts, stopped, today)?;
            // Without an answer there would be no end.
            let stopped = stopped
                .or((parts.is_empty() && !plan.wants.is_empty()).then_some(Trouble::OddAnswer));
            let left = sync::plan(&s.db, Some(plan.began.clone()), today)?.left;
            sync::finish(&s.db, left, stopped)?;
            Ok(json!({ "began": plan.began, "left": left, "kept": kept, "stopped": stopped }))
        })
    }

    // ---------- copies ----------

    fn place(&self, args: Value) -> Result<Place> {
        #[derive(Deserialize)]
        struct A {
            place: Place,
        }
        Ok(from::<A>(args)?.place)
    }

    fn places(&self) -> Result<Vec<salus_link::PlaceInfo>> {
        match self.host.ask(Ask::Places, &[])?.0 {
            Answer::Places { places } => Ok(places),
            _ => Err(Fault::Outside(Trouble::Failed)),
        }
    }

    fn archive(&self) -> Result<Value> {
        let places = self.places()?;
        self.with(|s| {
            let last = |place: &str| last_backup(&s.db, place);
            let count = |sql: &str| -> Result<i64> { Ok(s.db.query_row(sql, [], |r| r.get(0))?) };
            Ok(json!({
                "places": places,
                "backup": last("backup")?,
                "drive": last("drive")?,
                "vault": {
                    "password_set": setting(&s.db, "vault_password")?.is_some(),
                    "filled_at": setting(&s.db, "vault_filled_at")?,
                    "copied": count("SELECT count(*) FROM document WHERE vault_name IS NOT NULL")?,
                    "waiting": count("SELECT count(*) FROM document WHERE vault_name IS NULL AND filed_at IS NOT NULL")?,
                },
                "recovery_checked_at": setting(&s.db, "recovery_checked_at")?,
                "documents": count("SELECT count(*) FROM document")?,
                "size": count("SELECT page_count * page_size FROM pragma_page_count(), pragma_page_size()")?,
            }))
        })
    }

    fn one_job(&self) -> Result<MutexGuard<'_, ()>> {
        self.job
            .try_lock()
            .map_err(|_| Fault::Outside(Trouble::VaultBusy))
    }

    fn backup(&self, args: Value) -> Result<Value> {
        let place = self.place(args)?;
        let name = match place {
            Place::Backup => "backup",
            Place::Drive => "drive",
            _ => return Err(Fault::Invalid),
        };
        let _job = self.one_job()?;
        let copy = Scratch::new(&self.work(), "backup.db")?;
        let (keys, key) = self.with(|s| {
            backup::snapshot(&s.db, &copy.0)?;
            Ok((s.keys.clone(), s.key.clone()))
        })?;
        let made = backup::store_checked(&*self.host, place, &keys, &key, &copy.0, &self.work());
        self.with(|s| match &made {
            Ok(m) => {
                s.db.execute(
                    "INSERT INTO backup (at, place, name, size, documents) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![m.at, name, m.name, m.size as i64, m.documents],
                )?;
                note_event(&s.db, "backup_checked")
            }
            Err(_) => note_event(&s.db, "backup_failed"),
        })?;
        let made = made?;
        backup::tidy(&*self.host, place, &keys.archive)?;
        to(made)
    }

    fn fill_vault(&self) -> Result<Value> {
        let _job = self.one_job()?;
        let password = self
            .with(|s| setting(&s.db, "vault_password"))?
            .ok_or(Fault::Outside(Trouble::VaultPassword))?;
        self.host.ask(Ask::OpenVault { password }, &[])?;
        let copied = self.fill_open_vault();
        // The vault must not stay open, whatever happened inside.
        let locked = self.host.ask(Ask::LockVault, &[]);
        self.with(|s| match copied {
            Ok(_) => {
                set(&s.db, "vault_filled_at", now())?;
                note_event(&s.db, "vault_filled")
            }
            Err(_) => note_event(&s.db, "vault_failed"),
        })?;
        locked?;
        Ok(json!({ "copied": copied? }))
    }

    fn fill_open_vault(&self) -> Result<usize> {
        let place = Place::Vault;
        let full = |name: &str| format!("Salus/{name}");
        let left: Vec<String> = self.with(|s| {
            let mut query = s.db.prepare("SELECT name FROM vault_leftover")?;
            let rows = query.query_map([], |r| r.get(0))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })?;
        for name in left {
            match self.host.ask(
                Ask::Remove {
                    place,
                    name: full(&name),
                },
                &[],
            ) {
                Ok(_) | Err(Trouble::Missing) => {}
                Err(t) => return Err(t.into()),
            }
            self.with(|s| {
                Ok(s.db.execute("DELETE FROM vault_leftover WHERE name = ?1", [name])?)
            })?;
        }
        let mut copied = 0;
        for copy in self.with(|s| vault::names(&s.db, false))? {
            let moved = match &copy.current {
                Some(current) if *current == copy.name => continue,
                Some(current) => {
                    match self.host.ask(
                        Ask::Rename {
                            place,
                            from: full(current),
                            to: full(&copy.name),
                        },
                        &[],
                    ) {
                        Ok(_) => true,
                        Err(Trouble::Missing) => false,
                        Err(t) => return Err(t.into()),
                    }
                }
                None => false,
            };
            if !moved {
                let original = self.with(|s| documents::original(&s.db, copy.id))?;
                self.copy_out(place, &full(&copy.name), &original.content)?;
                copied += 1;
            }
            self.with(|s| {
                Ok(s.db.execute(
                    "UPDATE document SET vault_name = ?1 WHERE id = ?2",
                    params![copy.name, copy.id],
                )?)
            })?;
        }
        let lists = self.with(|s| {
            let names = vault::names(&s.db, false)?;
            let copies: Vec<_> = names
                .into_iter()
                .filter_map(|n| Some((n.id, n.current?)))
                .collect();
            vault::lists(&s.db, &copies)
        })?;
        for (name, content) in lists {
            self.copy_out(place, &full(name), &content)?;
        }
        Ok(copied)
    }

    /// Writes a file, reads it back and compares.
    fn copy_out(&self, place: Place, name: &str, mut content: &[u8]) -> Result<()> {
        let wanted = store::fingerprint(content);
        backup::send(
            &*self.host,
            Ask::Create {
                place,
                name: name.into(),
            },
            &mut content,
        )?;
        let mut back = Vec::new();
        Incoming::open(&*self.host, place, name)?.read_to_end(&mut back)?;
        if store::fingerprint(&back) != wanted {
            return Err(Fault::Outside(Trouble::Failed));
        }
        Ok(())
    }

    /// A readable copy of everything, in a folder that the person picks now.
    fn export(&self) -> Result<Value> {
        let _job = self.one_job()?;
        let names = self.with(|s| vault::names(&s.db, true))?;
        self.host.ask(
            Ask::PickPlace {
                place: Place::Export,
            },
            &[],
        )?;
        let folder = format!("Salus export {}", now().replace(':', ""));
        for copy in &names {
            let original = self.with(|s| documents::original(&s.db, copy.id))?;
            self.copy_out(
                Place::Export,
                &format!("{folder}/{}", copy.name),
                &original.content,
            )?;
        }
        let copies: Vec<_> = names.into_iter().map(|n| (n.id, n.name)).collect();
        for (name, content) in self.with(|s| vault::lists(&s.db, &copies))? {
            self.copy_out(Place::Export, &format!("{folder}/{name}"), &content)?;
        }
        self.with(|s| note_event(&s.db, "exported"))?;
        Ok(json!({ "documents": copies.len(), "folder": folder }))
    }

    /// Work that the window should start by itself.
    fn due(&self) -> Result<Value> {
        let places = self.places()?;
        let ready = |p: Place| places.iter().any(|i| i.place == p && i.present);
        self.with(|s| {
            let backup = ready(Place::Backup)
                && older_than(
                    last_backup(&s.db, "backup")?
                        .as_ref()
                        .and_then(|b| b["at"].as_str()),
                    1,
                );
            let vault = ready(Place::Vault)
                && ready(Place::VaultProgram)
                && setting(&s.db, "vault_password")?.is_some()
                && older_than(setting(&s.db, "vault_filled_at")?.as_deref(), 1)
                && vault::names(&s.db, false)?
                    .iter()
                    .any(|n| n.current.as_ref() != Some(&n.name));
            Ok(json!({
                "backup": backup, "vault": vault, "import": ready(Place::Import), "garmin": sync::is_due(&s.db)?,
            }))
        })
    }

    // ---------- overview ----------

    fn dashboard(&self) -> Result<Value> {
        let places = self.places()?;
        self.with(|s| {
            let count = |sql: &str| -> Result<i64> { Ok(s.db.query_row(sql, [], |r| r.get(0))?) };
            let chosen = |p: Place| places.iter().any(|i| i.place == p);
            let backup = last_backup(&s.db, "backup")?;
            let drive = last_backup(&s.db, "drive")?;
            let at = |b: &Option<Value>| b.as_ref().and_then(|b| b["at"].as_str().map(String::from));
            let mut recent = documents::all(&s.db)?;
            let mut years = std::collections::BTreeMap::<String, i64>::new();
            for d in &recent {
                *years.entry(d.date.get(..4).unwrap_or_default().into()).or_default() += 1;
            }
            recent.sort_by_key(|d| std::cmp::Reverse(d.id));
            recent.truncate(6);
            Ok(json!({
                "documents": count("SELECT count(*) FROM document")?,
                "inbox": count("SELECT count(*) FROM document WHERE filed_at IS NULL")?,
                "unreadable": count("SELECT count(*) FROM document WHERE reading <> 'read'")?,
                "people": count("SELECT count(*) FROM person")?,
                "has_pcp": count("SELECT count(*) FROM person WHERE is_pcp = 1")? > 0,
                "recovery_checked": setting(&s.db, "recovery_checked_at")?.is_some(),
                "backup": {
                    "chosen": chosen(Place::Backup), "last": backup, "late": older_than(at(&backup).as_deref(), 3),
                },
                "drive": {
                    "chosen": chosen(Place::Drive), "last": drive, "late": older_than(at(&drive).as_deref(), 8),
                },
                "vault": {
                    "chosen": chosen(Place::Vault),
                    "filled_at": setting(&s.db, "vault_filled_at")?,
                    "waiting": count("SELECT count(*) FROM document WHERE vault_name IS NULL AND filed_at IS NOT NULL")?,
                },
                "garmin": sync::state(&s.db)?,
                "recent": recent,
                "years": years.into_iter().map(|(year, count)| json!({ "year": year, "count": count })).collect::<Vec<_>>(),
                "visits": people::visits(&s.db)?.into_iter().take(5).collect::<Vec<_>>(),
            }))
        })
    }

    fn privacy(&self) -> Result<Value> {
        // Read from the disk, not assumed.
        let mut start = [0; 16];
        fs::File::open(self.folder.join(DATABASE))?.read_exact(&mut start)?;
        self.with(|s| {
            let mut query =
                s.db.prepare("SELECT at, code FROM event ORDER BY id DESC LIMIT 30")?;
            let rows = query.query_map([], |r| {
                Ok(json!({ "at": r.get::<_, String>(0)?, "code": r.get::<_, String>(1)? }))
            })?;
            Ok(json!({
                "encrypted": &start != b"SQLite format 3\0",
                "contained": self.about.contained,
                "synthetic": self.about.synthetic,
                "accepted_at": disclaimer::accepted(&self.folder).map(|a| a.accepted_at),
                "settings": settings(&s.db)?,
                "events": rows.collect::<Result<Vec<_>, _>>()?,
            }))
        })
    }

    fn change_setting(&self, args: Value) -> Result<Value> {
        #[derive(Deserialize)]
        struct A {
            name: String,
            value: String,
        }
        let a: A = from(args)?;
        let fine = match a.name.as_str() {
            "idle_minutes" => a.value.parse::<u64>().is_ok_and(|m| (1..=120).contains(&m)),
            "hide_window" => ["yes", "no"].contains(&a.value.as_str()),
            "theme" => ["system", "light", "dark"].contains(&a.value.as_str()),
            "update_style" => updates::STYLES.contains(&a.value.as_str()) && a.value != "results",
            "update_wait_days" => a.value.parse::<u64>().is_ok_and(|d| d <= 60),
            "update_from" => people::valid_date(&a.value),
            // 0 when the portal's limit is not known.
            "update_limit" => a.value.parse::<u64>().is_ok_and(|n| n <= 100_000),
            "clipboard_seconds" => a
                .value
                .parse::<u64>()
                .is_ok_and(|n| (30..=1800).contains(&n)),
            "garmin_hours" => a.value.parse().is_ok_and(|h| sync::HOURS.contains(&h)),
            "garmin_recheck_days" => a.value.parse().is_ok_and(|d| sync::RECHECK.contains(&d)),
            "garmin_from" => a.value.as_str() >= "2000-01-01" && updates::day(&a.value).is_ok(),
            "your_name" => a.value.chars().count() <= 100 && !a.value.contains('\n'),
            "update_template" if a.value.trim().is_empty() => {
                return self.with(|s| {
                    unset(&s.db, "update_template")?;
                    settings(&s.db)
                });
            }
            "update_template" if !updates::is_template(&a.value) => return Err(Fault::Template),
            "update_template" => true,
            _ => false,
        };
        if !fine {
            return Err(Fault::Invalid);
        }
        self.with(|s| {
            set(&s.db, &a.name, &a.value)?;
            settings(&s.db)
        })
    }
}

fn settings(db: &Connection) -> Result<Value> {
    let or = |name: &str, usual: &str| -> Result<String> {
        Ok(setting(db, name)?.unwrap_or(usual.into()))
    };
    Ok(json!({
        "idle_minutes": or("idle_minutes", &IDLE_MINUTES.to_string())?.parse::<u64>().unwrap_or(IDLE_MINUTES),
        // Keeps Salus out of screenshots, screen sharing and Windows Recall.
        "hide_window": or("hide_window", "yes")? == "yes",
        "theme": or("theme", "system")?,
        "update_style": or("update_style", "standard")?,
        "update_wait_days": updates::number(db, "update_wait_days", 7)?,
        "update_from": or("update_from", "")?,
        "update_limit": updates::number(db, "update_limit", 0)?,
        "clipboard_seconds": updates::number(db, "clipboard_seconds", CLIPBOARD_SECONDS)?,
        "your_name": or("your_name", "")?,
        "update_template": or("update_template", updates::STANDARD)?,
    }))
}

fn last_backup(db: &Connection, place: &str) -> Result<Option<Value>> {
    use rusqlite::OptionalExtension;
    let row = db.query_row(
        "SELECT at, size, documents FROM backup WHERE place = ?1 ORDER BY id DESC LIMIT 1",
        [place],
        |r| {
            Ok(json!({ "at": r.get::<_, String>(0)?, "size": r.get::<_, i64>(1)?, "documents": r.get::<_, i64>(2)? }))
        },
    );
    Ok(row.optional()?)
}

/// For sharing when something is wrong. Built from counts, versions and fixed
/// codes only, so there is nothing in it to redact.
fn report(db: &Connection, about: &About) -> Result<String> {
    let mut out = format!(
        "Salus report\nSalus {}, database version {}\nRuns in its container: {}\n",
        env!("CARGO_PKG_VERSION"),
        store::SCHEMA,
        if about.contained { "yes" } else { "no" }
    );
    for (label, table) in [
        ("Documents", "document"),
        ("People", "person"),
        ("Visits", "visit"),
        ("Updates", "message"),
        ("Backups", "backup"),
        ("Garmin files", "record"),
        ("Garmin values", "reading"),
        ("Garmin sessions", "session"),
    ] {
        let count: i64 =
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?;
        out += &format!("{label}: {count}\n");
    }
    for (label, column) in [("read as", "media"), ("result", "reading")] {
        let mut query = db.prepare(&format!(
            "SELECT {column}, count(*) FROM document GROUP BY 1 ORDER BY 1"
        ))?;
        let mut rows = query.query([])?;
        while let Some(r) = rows.next()? {
            out += &format!(
                "Documents {label} {}: {}\n",
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?
            );
        }
    }
    let garmin = match setting(db, "garmin_trouble")? {
        _ if setting(db, "garmin_connected_at")?.is_none() => "no".into(),
        // One of the fixed codes.
        Some(trouble) => format!("yes, stopped with {trouble}"),
        None => "yes".to_string(),
    };
    out += &format!("Garmin connected: {garmin}\n");
    out += "Last events (UTC)\n";
    let mut query = db.prepare("SELECT at, code FROM event ORDER BY id DESC LIMIT 50")?;
    let mut rows = query.query([])?;
    while let Some(r) = rows.next()? {
        out += &format!("{} {}\n", r.get::<_, String>(0)?, r.get::<_, String>(1)?);
    }
    Ok(out)
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0, |n, b| n << 8 | *b as u32) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                LETTERS[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn writes_base64() {
        for (plain, coded) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
        ] {
            assert_eq!(super::base64(plain.as_bytes()), coded);
        }
    }
}
