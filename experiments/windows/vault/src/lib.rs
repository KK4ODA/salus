//! Holds a Cryptomator vault open for as long as Salus is adding files.
#![cfg(windows)]

use std::{
    fs::{self, File},
    io::{self, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use windows::Win32::System::{
    Console::{
        AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, SetConsoleCtrlHandler, CTRL_C_EVENT,
    },
    Threading::CREATE_NO_WINDOW,
};

const MOUNTER: &str = "org.cryptomator.frontend.fuse.mount.WinFspMountProvider";

pub struct OpenVault {
    program: Child,
    drive: PathBuf,
}

impl OpenVault {
    pub fn open(cli: &Path, vault: &Path, password: &str, drive: &str) -> io::Result<Self> {
        let mut program = Command::new(cli)
            .args(["unlock", "--password:stdin"])
            .arg(format!("--mounter={MOUNTER}"))
            .arg(format!("--mountPoint={drive}"))
            .arg(vault)
            .stdin(Stdio::piped())
            // Its own hidden console, so that a later Ctrl+C reaches nothing else.
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()?;
        writeln!(program.stdin.take().expect("piped"), "{password}")?;
        let mut open = OpenVault {
            program,
            drive: drive.into(),
        };
        let began = Instant::now();
        while fs::read_dir(&open.drive).is_err() {
            if let Some(status) = open.program.try_wait()? {
                return Err(io::Error::other(format!("Cryptomator ended: {status}")));
            }
            if began.elapsed() > Duration::from_secs(60) {
                open.kill()?;
                return Err(io::ErrorKind::TimedOut.into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(open)
    }

    pub fn drive(&self) -> &Path {
        &self.drive
    }

    /// Asks Cryptomator to lock. Returns whether the drive is gone.
    pub fn lock(&mut self, wait: Duration) -> io::Result<bool> {
        unsafe {
            let _ = FreeConsole();
            AttachConsole(self.program.id())?;
            // Salus must not stop itself with the same signal.
            SetConsoleCtrlHandler(None, true)?;
            let sent = GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0);
            let _ = FreeConsole();
            sent?;
        }
        let began = Instant::now();
        while began.elapsed() < wait {
            if self.program.try_wait()?.is_some() && !self.drive.exists() {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(false)
    }

    pub fn kill(&mut self) -> io::Result<()> {
        self.program.kill()?;
        self.program.wait().map(drop)
    }
}

/// Writes under a temporary name first, so a crash cannot leave half a file
/// under the real one.
pub fn add(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let part = folder.join(format!("{name}.part"));
    let mut file = File::create(&part)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(part, folder.join(name))
}
