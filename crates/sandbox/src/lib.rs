//! Starts programs in a Windows AppContainer: no files of the user, no network
//! unless the program is a connector, nothing but a pipe in and a pipe out.
#![cfg(windows)]

use std::{
    ffi::{c_void, OsStr},
    fs::File,
    io::{Read, Write},
    mem::size_of,
    os::windows::{ffi::OsStrExt, io::FromRawHandle},
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::{
    core::{Error, Result, HRESULT, PCWSTR, PWSTR},
    Win32::{
        Foundation::{
            CloseHandle, SetHandleInformation, ERROR_ALREADY_EXISTS, E_UNEXPECTED, HANDLE,
            HANDLE_FLAGS, HANDLE_FLAG_INHERIT, WAIT_TIMEOUT,
        },
        Security::{
            FreeSid,
            Isolation::{
                CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
                GetAppContainerFolderPath,
            },
            PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES,
        },
        System::{Com::CoTaskMemFree, JobObjects::*, Pipes::CreatePipe, Threading::*},
    },
};

pub struct Spec<'a> {
    pub exe: &'a Path,
    pub args: Vec<String>,
    /// AppContainer name. `None` runs without isolation, for comparison.
    pub container: Option<&'a str>,
    /// Bytes one process may use.
    pub memory: Option<usize>,
    /// Whether the program may start others. A web view needs this.
    pub children: bool,
    /// Whether the program sees the user's environment variables.
    pub environment: bool,
    /// Whether the container may open connections to the internet. Never for a
    /// program that holds records.
    pub network: bool,
    pub time: Duration,
    pub max_output: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum End {
    Exited(u32),
    TimedOut,
    TooMuchOutput,
}

#[derive(Debug)]
pub struct Outcome {
    pub end: End,
    pub output: Vec<u8>,
    pub peak_memory: usize,
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct Sid(PSID);

impl Drop for Sid {
    fn drop(&mut self) {
        unsafe {
            FreeSid(self.0);
        }
    }
}

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn container_sid(name: &str) -> Result<Sid> {
    let name = wide(name);
    let name = PCWSTR(name.as_ptr());
    unsafe {
        match CreateAppContainerProfile(name, name, name, None) {
            Ok(sid) => Ok(Sid(sid)),
            Err(e) if e.code() == HRESULT::from_win32(ERROR_ALREADY_EXISTS.0) => {
                DeriveAppContainerSidFromAppContainerName(name).map(Sid)
            }
            Err(e) => Err(e),
        }
    }
}

/// The only folder a program in this container may write to.
pub fn container_folder(name: &str) -> Result<PathBuf> {
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    let sid = container_sid(name)?;
    unsafe {
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(sid.0, &mut text)?;
        let folder = GetAppContainerFolderPath(PCWSTR(text.0))?;
        let path = folder.to_string().map(PathBuf::from);
        CoTaskMemFree(Some(folder.0 as *const c_void));
        windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(
            text.0 as *mut c_void,
        )));
        path.map_err(|_| Error::from_hresult(E_UNEXPECTED))
    }
}

/// What Windows calls `internetClient`: outgoing connections to the internet, but
/// none to this PC or the local network, and none coming in.
fn internet() -> Result<LocalSid> {
    use windows::Win32::Security::Authorization::ConvertStringSidToSidW;
    let mut sid = PSID::default();
    unsafe { ConvertStringSidToSidW(windows::core::w!("S-1-15-3-1"), &mut sid)? };
    Ok(LocalSid(sid))
}

struct LocalSid(PSID);

impl Drop for LocalSid {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{LocalFree, HLOCAL};
        unsafe {
            LocalFree(Some(HLOCAL(self.0 .0)));
        }
    }
}

/// Quotes one argument the way Windows programs read it back.
fn quote(arg: &str) -> String {
    let mut out = String::from('"');
    let mut slashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.push_str(&"\\".repeat(slashes));
    out.push('"');
    out
}

/// Returns our end and the end the program inherits.
fn pipe(program_reads: bool) -> Result<(File, Handle)> {
    let inherit = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        bInheritHandle: true.into(),
        ..Default::default()
    };
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    unsafe {
        CreatePipe(&mut read, &mut write, Some(&inherit), 0)?;
        let (ours, theirs) = if program_reads {
            (write, read)
        } else {
            (read, write)
        };
        SetHandleInformation(ours, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0))?;
        Ok((File::from_raw_handle(ours.0), Handle(theirs)))
    }
}

/// Whether this program itself runs in a container that has no capability, and
/// so no way to the network.
pub fn contained() -> bool {
    use windows::Win32::Security::{
        GetTokenInformation, TokenCapabilities, TokenIsAppContainer, TOKEN_QUERY,
    };
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let token = Handle(token);
        let mut size = 0;
        let mut inside = 0u32;
        let asked = GetTokenInformation(
            token.0,
            TokenIsAppContainer,
            Some((&raw mut inside).cast()),
            4,
            &mut size,
        );
        // The list starts with its length.
        let mut capabilities = [0u32; 1024];
        let listed = GetTokenInformation(
            token.0,
            TokenCapabilities,
            Some(capabilities.as_mut_ptr().cast()),
            size_of_val(&capabilities) as u32,
            &mut size,
        );
        asked.is_ok() && inside != 0 && listed.is_ok() && capabilities[0] == 0
    }
}

struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> Result<Self> {
        let mut size = 0;
        unsafe {
            // The first call only reports the size and always returns an error.
            let _ = InitializeProcThreadAttributeList(None, count, None, &mut size);
            let mut list = Attributes(vec![0; size.div_ceil(size_of::<usize>())]);
            InitializeProcThreadAttributeList(Some(list.get()), count, None, &mut size)?;
            Ok(list)
        }
    }
    fn get(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.0.as_mut_ptr().cast())
    }
    /// `value` must stay in place until the process has started.
    unsafe fn set<T>(&mut self, attribute: u32, value: &[T]) -> Result<()> {
        UpdateProcThreadAttribute(
            self.get(),
            0,
            attribute as usize,
            Some(value.as_ptr().cast()),
            std::mem::size_of_val(value),
            None,
            None,
        )
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.get()) }
    }
}

fn job(spec: &Spec) -> Result<Handle> {
    unsafe {
        let job = Handle(CreateJobObjectW(None, None)?);
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        let basic = &mut limits.BasicLimitInformation;
        basic.LimitFlags =
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        if !spec.children {
            basic.LimitFlags |= JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            basic.ActiveProcessLimit = 1;
        }
        if let Some(bytes) = spec.memory {
            basic.LimitFlags |= JOB_OBJECT_LIMIT_PROCESS_MEMORY;
            limits.ProcessMemoryLimit = bytes;
        }
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )?;
        if spec.container.is_some() && !spec.children {
            let ui = JOBOBJECT_BASIC_UI_RESTRICTIONS {
                UIRestrictionsClass: JOB_OBJECT_UILIMIT_READCLIPBOARD
                    | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
                    | JOB_OBJECT_UILIMIT_HANDLES
                    | JOB_OBJECT_UILIMIT_GLOBALATOMS
                    | JOB_OBJECT_UILIMIT_DESKTOP
                    | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
                    | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
                    | JOB_OBJECT_UILIMIT_EXITWINDOWS,
            };
            SetInformationJobObject(
                job.0,
                JobObjectBasicUIRestrictions,
                (&raw const ui).cast(),
                size_of_val(&ui) as u32,
            )?;
        }
        Ok(job)
    }
}

/// A program in its container. Windows ends it when this is dropped, even when
/// that happens because Salus itself crashed.
pub struct Running {
    process: Handle,
    job: Handle,
    pub id: u32,
}

impl Running {
    pub fn wait(&self) {
        unsafe { WaitForSingleObject(self.process.0, INFINITE) };
    }
}

/// Starts the program and returns its two pipes.
pub fn start(spec: &Spec) -> Result<(Running, File, File)> {
    let sid = spec.container.map(container_sid).transpose()?;
    let internet = spec.network.then(internet).transpose()?;
    const SE_GROUP_ENABLED: u32 = 4;
    let mut granted = internet.as_ref().map(|i| SID_AND_ATTRIBUTES {
        Sid: i.0,
        Attributes: SE_GROUP_ENABLED,
    });
    let capabilities = sid.as_ref().map(|s| SECURITY_CAPABILITIES {
        AppContainerSid: s.0,
        CapabilityCount: granted.is_some() as u32,
        Capabilities: granted
            .as_mut()
            .map_or(std::ptr::null_mut(), |g| g as *mut _),
        ..Default::default()
    });
    let (to_program, stdin) = pipe(true)?;
    let (from_program, stdout) = pipe(false)?;
    let inherited = [stdin.0, stdout.0];

    let mut attributes = Attributes::new(2)?;
    unsafe {
        attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &inherited)?;
        if let Some(c) = &capabilities {
            attributes.set(
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
                std::slice::from_ref(c),
            )?;
        }
    }
    let startup = STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
            cb: size_of::<STARTUPINFOEXW>() as u32,
            dwFlags: STARTF_USESTDHANDLES,
            hStdInput: stdin.0,
            hStdOutput: stdout.0,
            ..Default::default()
        },
        lpAttributeList: attributes.get(),
    };

    let mut command = quote(&spec.exe.to_string_lossy());
    for a in &spec.args {
        command.push(' ');
        command.push_str(&quote(a));
    }
    let mut command = wide(command);
    let folder = wide(spec.exe.parent().unwrap_or(Path::new("C:\\")));
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    // Windows refuses to start a container without LOCALAPPDATA, and sets the real
    // value itself. Nothing here names the user.
    let few: Vec<u16> = format!("LOCALAPPDATA=C:\\\0SystemRoot={system}\0\0")
        .encode_utf16()
        .collect();
    let environment = (!spec.environment).then_some(few.as_ptr().cast::<c_void>());

    let job = job(spec)?;
    let mut info = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(
            None,
            Some(PWSTR(command.as_mut_ptr())),
            None,
            None,
            true,
            EXTENDED_STARTUPINFO_PRESENT
                | CREATE_SUSPENDED
                | CREATE_NO_WINDOW
                | CREATE_UNICODE_ENVIRONMENT,
            environment,
            PCWSTR(folder.as_ptr()),
            &startup.StartupInfo,
            &mut info,
        )?;
    }
    let (process, thread) = (Handle(info.hProcess), Handle(info.hThread));
    unsafe {
        // It has run nothing yet, so it cannot act before the limits apply.
        if let Err(e) = AssignProcessToJobObject(job.0, process.0) {
            let _ = TerminateProcess(process.0, 1);
            return Err(e);
        }
        ResumeThread(thread.0);
    }
    let running = Running {
        process,
        job,
        id: info.dwProcessId,
    };
    Ok((running, to_program, from_program))
}

/// Gives the program its input and waits for its whole answer.
pub fn run(spec: Spec, input: Vec<u8>) -> Result<Outcome> {
    let (running, mut to_program, mut from_program) = start(&spec)?;
    let Running { process, job, .. } = running;
    std::thread::spawn(move || {
        // A program that stops reading ends this with an error, which is fine.
        let _ = to_program.write_all(&input);
    });
    let limit = spec.max_output;
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut output = Vec::new();
        let _ = (&mut from_program)
            .take(limit as u64 + 1)
            .read_to_end(&mut output);
        let _ = sender.send(output);
    });

    let deadline = Instant::now() + spec.time;
    let (mut end, mut output) = match receiver.recv_timeout(spec.time) {
        Ok(output) if output.len() > limit => (Some(End::TooMuchOutput), output),
        Ok(output) => (None, output),
        Err(_) => (Some(End::TimedOut), Vec::new()),
    };
    unsafe {
        if end.is_none() {
            let left = deadline
                .saturating_duration_since(Instant::now())
                .as_millis() as u32;
            if WaitForSingleObject(process.0, left) == WAIT_TIMEOUT {
                end = Some(End::TimedOut);
            }
        }
        if end.is_some() {
            TerminateJobObject(job.0, 1)?;
            WaitForSingleObject(process.0, INFINITE);
        }
        if end == Some(End::TimedOut) && output.is_empty() {
            output = receiver
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_default();
        }
        let mut code = 0;
        GetExitCodeProcess(process.0, &mut code)?;
        let mut used = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        QueryInformationJobObject(
            Some(job.0),
            JobObjectExtendedLimitInformation,
            (&raw mut used).cast(),
            size_of_val(&used) as u32,
            None,
        )?;
        output.truncate(limit);
        Ok(Outcome {
            end: end.unwrap_or(End::Exited(code)),
            output,
            peak_memory: used.PeakProcessMemoryUsed,
        })
    }
}
