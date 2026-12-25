//! Holds a Cryptomator vault open for as long as Salus is adding files.

use salus_link::Trouble;
use std::{
    fs,
    io::{self, Read, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    Storage::FileSystem::GetLogicalDrives,
    System::{
        Console::{
            AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, SetConsoleCtrlHandler,
            CTRL_C_EVENT,
        },
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
        Threading::CREATE_NO_WINDOW,
    },
};

const MOUNTER: &str = "org.cryptomator.frontend.fuse.mount.WinFspMountProvider";
const PATIENCE: Duration = Duration::from_secs(20);

pub struct OpenVault {
    /// Windows ends everything in this group when Salus ends, even in a crash,
    /// so the vault cannot stay open without Salus.
    group: Group,
    program: Child,
    drive: PathBuf,
}

struct Group(HANDLE);
// A handle may be used from any thread.
unsafe impl Send for Group {}

impl Group {
    fn around(program: &Child) -> windows::core::Result<Self> {
        unsafe {
            let group = Group(CreateJobObjectW(None, None)?);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                group.0,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )?;
            AssignProcessToJobObject(group.0, HANDLE(program.as_raw_handle()))?;
            Ok(group)
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// The last free drive letter, away from those that Windows hands out.
fn free_drive() -> Option<PathBuf> {
    let used = unsafe { GetLogicalDrives() };
    let free = (3..26u8).rev().find(|n| used & (1 << n) == 0)?;
    Some(format!("{}:\\", (b'A' + free) as char).into())
}

/// Keeps the start of what Cryptomator says, to tell a wrong password from other
/// problems. It is not logged.
fn overhear(mut from: impl Read + Send + 'static, said: Arc<Mutex<String>>) {
    std::thread::spawn(move || {
        let mut piece = [0; 4096];
        while let Ok(n @ 1..) = from.read(&mut piece) {
            let mut said = said.lock().unwrap_or_else(|e| e.into_inner());
            if said.len() < 1 << 20 {
                said.push_str(&String::from_utf8_lossy(&piece[..n]));
            }
        }
    });
}

impl OpenVault {
    pub fn open(cli: &Path, vault: &Path, password: &str) -> Result<Self, Trouble> {
        if !vault.join("vault.cryptomator").is_file() || !cli.is_file() {
            return Err(Trouble::Missing);
        }
        remove_empty(vault)?;
        let drive = free_drive().ok_or(Trouble::VaultProgram)?;
        // An earlier `lock` made this program ignore Ctrl+C. Programs it starts would
        // ignore it as well, and this Cryptomator could then never be locked.
        let _ = unsafe { SetConsoleCtrlHandler(None, false) };
        let mut program = Command::new(cli)
            .args(["unlock", "--password:stdin"])
            .arg(format!("--mounter={MOUNTER}"))
            .arg(format!("--mountPoint={}", drive.display()))
            .arg(vault)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Its own hidden console, so that a later Ctrl+C reaches nothing else.
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .map_err(|_| Trouble::VaultProgram)?;
        let group = Group::around(&program).map_err(|_| Trouble::VaultProgram)?;
        let said = Arc::new(Mutex::new(String::new()));
        overhear(program.stdout.take().ok_or(Trouble::Failed)?, said.clone());
        overhear(program.stderr.take().ok_or(Trouble::Failed)?, said.clone());
        // Ends at once when the program does, which the loop below notices.
        let _ = writeln!(program.stdin.take().ok_or(Trouble::Failed)?, "{password}");
        let mut open = OpenVault {
            group,
            program,
            drive,
        };
        let began = Instant::now();
        while fs::read_dir(&open.drive).is_err() {
            let wrong = said
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains("InvalidPassphrase");
            let ended = open.program.try_wait()?.is_some();
            if wrong || ended || began.elapsed() > 3 * PATIENCE {
                open.kill();
                return Err(if wrong {
                    Trouble::VaultPassword
                } else {
                    Trouble::VaultProgram
                });
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(open)
    }

    pub fn drive(&self) -> &Path {
        &self.drive
    }

    /// Asks Cryptomator to lock, and ends it if it does not.
    pub fn lock(mut self) -> Result<(), Trouble> {
        self.ask_to_lock();
        // The drive goes first, and Cryptomator still writes for a moment after
        // that. Ending it then would leave the last file empty.
        let began = Instant::now();
        while self.program.try_wait()?.is_none() && began.elapsed() < PATIENCE {
            std::thread::sleep(Duration::from_millis(50));
        }
        // It did not answer. The helper flushes each document to the disk before
        // it counts as copied, so this loses none.
        self.kill();
        match self.gone_within(PATIENCE) {
            true => Ok(()),
            false => Err(Trouble::VaultProgram),
        }
    }

    fn ask_to_lock(&self) {
        unsafe {
            let _ = FreeConsole();
            if AttachConsole(self.program.id()).is_ok() {
                // Salus must not stop itself with the same signal.
                if SetConsoleCtrlHandler(None, true).is_ok() {
                    let _ = GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0);
                }
                let _ = FreeConsole();
            }
        }
    }

    fn gone_within(&self, time: Duration) -> bool {
        let began = Instant::now();
        while self.drive.exists() {
            if began.elapsed() > time {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        true
    }

    fn kill(&mut self) {
        let _ = unsafe { TerminateJobObject(self.group.0, 1) };
        let _ = self.program.wait();
    }
}

/// Removes encrypted files that hold nothing at all, while the vault is locked.
///
/// A crash can leave one between making a file and writing to it. Even an empty
/// document has a header, so these hold no data. Cryptomator can neither read,
/// replace nor delete them through its drive.
fn remove_empty(vault: &Path) -> io::Result<()> {
    fn visit(folder: &Path) -> io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            // These three describe folders and links, not documents.
            let special = ["dir.c9r", "dirid.c9r", "symlink.c9r"].contains(&name.as_str());
            if entry.file_type()?.is_dir() {
                visit(&entry.path())?;
            } else if name.ends_with(".c9r") && !special && entry.metadata()?.len() == 0 {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }
    visit(&vault.join("d"))
}
