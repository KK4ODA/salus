//! One program with two lives. Started by the person, it is the helper: it
//! starts itself once more inside a container and does what the window may not.
//! Inside the container it is the window.

#![windows_subsystem = "windows"]

mod window;

use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
        System::Threading::CreateMutexW,
        UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR},
    },
};

fn main() {
    if salus_sandbox::contained() {
        return window::run();
    }
    // Held until this program ends.
    let _one = unsafe { CreateMutexW(None, false, w!("Local\\Salus.Helper")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return salus_helper::windows::show_running();
    }
    let started = std::env::current_exe()
        .map_err(|e| e.to_string())
        .and_then(|program| salus_helper::windows::run(&program));
    if let Err(why) = started {
        let text = HSTRING::from(format!(
            "Windows could not start Salus in its container, so Salus did not start at all.\n\n{why}"
        ));
        unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), w!("Salus"), MB_ICONERROR) };
    }
}
