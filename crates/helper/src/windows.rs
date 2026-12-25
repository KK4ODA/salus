//! Runs the window in its container and gives it the Windows parts of a desk.

mod clipboard;
mod credential;
mod dialogs;
mod session;
mod vault;

use crate::{reader_answer, reader_arguments, Broker, Desk, Pick};
use salus_link::{Media, Place, Reply, Task, Trouble};
use salus_sandbox::{End, Spec};
use std::{
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex, OnceLock},
    time::Duration,
};
use vault::OpenVault;
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{
                MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO,
                SW_SHOWNORMAL,
            },
        },
    },
};
use zeroize::Zeroizing;

/// The archive lies in the folder that Windows makes for this name, so it must
/// never change.
pub const WINDOW: &str = "Salus.Archive";
const READER: &str = "Salus.Reader";
const GARMIN: &str = "Salus.Garmin";

pub struct WindowsDesk {
    reader: PathBuf,
    /// The process that owns the window, which dialogs belong in front of.
    window: OnceLock<u32>,
    vault: Mutex<Option<OpenVault>>,
}

impl WindowsDesk {
    pub fn new(reader: PathBuf) -> Self {
        WindowsDesk {
            reader,
            window: OnceLock::new(),
            vault: Mutex::new(None),
        }
    }
}

impl Desk for Arc<WindowsDesk> {
    fn pick(&self, what: Pick) -> Vec<PathBuf> {
        dialogs::pick(what, self.window.get().copied())
    }

    fn look(&self, media: Media, task: Task, document: &[u8]) -> Reply {
        let spec = Spec {
            exe: &self.reader,
            args: reader_arguments(media, task),
            container: Some(READER),
            memory: Some(1 << 30),
            children: false,
            environment: false,
            network: false,
            time: Duration::from_secs(60),
            max_output: 100 << 20,
        };
        let outcome = salus_sandbox::run(spec, document.to_vec()).map_err(|_| Trouble::Failed)?;
        match outcome.end {
            End::Exited(code) => reader_answer(task, code, outcome.output),
            End::TimedOut | End::TooMuchOutput => Err(Trouble::GaveUp),
        }
    }

    fn open_vault(&self, program: &Path, vault: &Path, password: &str) -> Result<PathBuf, Trouble> {
        let open = OpenVault::open(program, vault, password)?;
        let drive = open.drive().to_path_buf();
        *self.vault.lock().unwrap_or_else(|e| e.into_inner()) = Some(open);
        Ok(drive)
    }

    fn lock_vault(&self) -> Result<(), Trouble> {
        let open = self.vault.lock().unwrap_or_else(|e| e.into_inner()).take();
        open.map_or(Ok(()), OpenVault::lock)
    }

    fn copy(&self, text: &str, seconds: u32) -> Result<(), Trouble> {
        clipboard::copy(text, seconds)
    }

    fn show_folder(&self, folder: &Path) -> Result<(), Trouble> {
        open(folder.as_os_str())
    }

    fn may_open(&self, address: &str) -> bool {
        let text = format!(
            "Salus asks Windows to open this page in your browser:\n\n{address}\n\n\
             Is this the right address? Salus remembers a Yes. It sends nothing along."
        );
        let owner = self.window.get().and_then(|w| dialogs::window_of(*w));
        let answer = unsafe {
            MessageBoxW(
                owner,
                PCWSTR(wide(&text).as_ptr()),
                w!("Open the patient portal"),
                MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND,
            )
        };
        answer == IDYES
    }

    fn open_site(&self, address: &str) -> Result<(), Trouble> {
        open(address.as_ref())
    }

    fn keep_key(&self, key: &str) -> Result<(), Trouble> {
        credential::keep(key)
    }

    fn key(&self) -> Result<Zeroizing<String>, Trouble> {
        credential::read()
    }

    fn forget_key(&self) -> Result<(), Trouble> {
        credential::forget()
    }

    fn connect(&self, order: &[u8]) -> Result<Vec<u8>, Trouble> {
        let spec = Spec {
            exe: &self.reader.with_file_name("salus-garmin.exe"),
            args: vec![],
            container: Some(GARMIN),
            memory: Some(512 << 20),
            children: false,
            environment: false,
            network: true,
            // The connector stops earlier by itself.
            time: Duration::from_secs(400),
            max_output: 200 << 20,
        };
        let outcome = salus_sandbox::run(spec, order.to_vec()).map_err(|_| Trouble::Failed)?;
        match outcome.end {
            End::Exited(0) => Ok(outcome.output),
            End::Exited(_) => Err(Trouble::Failed),
            End::TimedOut => Err(Trouble::Offline),
            End::TooMuchOutput => Err(Trouble::OddAnswer),
        }
    }
}

/// Opens a folder or an https address, both checked by the broker, the way a
/// double click would.
fn open(what: &std::ffi::OsStr) -> Result<(), Trouble> {
    let result = unsafe {
        // The shell needs this on a thread of its own.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(HSTRING::from(what).as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
        CoUninitialize();
        result
    };
    if result.0 as usize > 32 {
        Ok(())
    } else {
        Err(Trouble::Failed)
    }
}

/// Starts `program` as the window and answers it until it ends.
pub fn run(program: &Path) -> Result<(), String> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("no folder for this user")?;
    let reader = program.with_file_name("salus-reader.exe");
    let desk = Arc::new(WindowsDesk::new(reader));
    let spec = Spec {
        exe: program,
        args: vec![],
        container: Some(WINDOW),
        memory: None,
        // The web view is made of several programs.
        children: true,
        environment: true,
        network: false,
        time: Duration::MAX,
        max_output: 0,
    };
    let (window, to, from) = salus_sandbox::start(&spec).map_err(|e| e.message())?;
    let _ = desk.window.set(window.id);
    let places = Path::new(&local).join("Salus").join("places.json");
    let host = Arc::new(Broker::new(desk.clone(), places));
    let (tell, events) = mpsc::channel();
    session::watch(tell);
    salus_link::serve(from, to, host, events);
    // Whatever happened to the window, the vault does not stay open.
    let _ = desk.lock_vault();
    clipboard::clear();
    Ok(())
}

/// Shows the window of the Salus that already runs.
pub fn show_running() {
    use windows::{
        core::w,
        Win32::UI::WindowsAndMessaging::{
            FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
        },
    };
    unsafe {
        if let Ok(window) = FindWindowW(None, w!("Salus")) {
            let _ = ShowWindow(window, SW_RESTORE);
            let _ = SetForegroundWindow(window);
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// What a place is for, as the title of its dialog.
fn title(place: Place) -> &'static str {
    match place {
        Place::Import => "Choose the import folder",
        Place::Backup => "Choose the folder for daily backups",
        Place::Drive => "Choose a folder on the external drive",
        Place::Vault => "Choose the Cryptomator vault's folder",
        Place::VaultProgram => "Choose cryptomator-cli.exe",
        Place::Export => "Choose where to export everything",
        Place::Attach => "Choose a folder for files to attach",
    }
}
