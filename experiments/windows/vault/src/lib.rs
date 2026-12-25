//! Holds a Cryptomator vault open for as long as Salus is adding files.
#![cfg(windows)]

use std::{
    fs::{self, File},
    io::{self, Write},
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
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

pub struct OpenVault {
    /// Windows ends everything in this group when Salus ends, even in a crash,
    /// so the vault cannot stay open without Salus.
    group: Group,
    program: Child,
    drive: PathBuf,
}

struct Group(HANDLE);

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

impl OpenVault {
    pub fn open(cli: &Path, vault: &Path, password: &str, drive: &str) -> io::Result<Self> {
        // An earlier `lock` made this program ignore Ctrl+C. Programs it starts would
        // ignore it as well, and this Cryptomator could then never be locked.
        unsafe { SetConsoleCtrlHandler(None, false)? };
        let mut program = Command::new(cli)
            .args(["unlock", "--password:stdin"])
            .arg(format!("--mounter={MOUNTER}"))
            .arg(format!("--mountPoint={drive}"))
            .arg(vault)
            .stdin(Stdio::piped())
            // Its own hidden console, so that a later Ctrl+C reaches nothing else.
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()?;
        let group = Group::around(&program)?;
        writeln!(program.stdin.take().expect("piped"), "{password}")?;
        let mut open = OpenVault {
            group,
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
            if !self.drive.exists() {
                return Ok(true);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(false)
    }

    pub fn ended(&mut self) -> bool {
        matches!(self.program.try_wait(), Ok(Some(_)))
    }

    pub fn kill(&mut self) -> io::Result<()> {
        unsafe { TerminateJobObject(self.group.0, 1)? };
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

/// Removes a file that a crash left unfinished.
///
/// Cryptomator refuses to delete a file whose first bytes never reached the
/// disk. Writing it anew makes it an ordinary empty file, which it does delete.
pub fn remove_unfinished(part: &Path) -> io::Result<()> {
    fs::remove_file(part).or_else(|_| {
        File::create(part)?.sync_all()?;
        fs::remove_file(part)
    })
}
