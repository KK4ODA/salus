use salus_link::Event;
use std::{cell::RefCell, sync::mpsc::Sender};
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION},
        },
        UI::WindowsAndMessaging::*,
    },
};

thread_local! {
    static TELL: RefCell<Option<Sender<Event>>> = const { RefCell::new(None) };
}

unsafe extern "system" fn hear(window: HWND, message: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    let lock = match message {
        WM_WTSSESSION_CHANGE => [
            WTS_SESSION_LOCK,
            WTS_CONSOLE_DISCONNECT,
            WTS_REMOTE_DISCONNECT,
        ]
        .contains(&(a.0 as u32)),
        WM_POWERBROADCAST => a.0 as u32 == PBT_APMSUSPEND,
        _ => false,
    };
    if lock {
        TELL.with_borrow(|t| t.as_ref().map(|t| t.send(Event::Lock)));
    }
    DefWindowProcW(window, message, a, b)
}

/// Tells when Windows is locked or goes to sleep.
pub fn watch(tell: Sender<Event>) {
    std::thread::spawn(move || {
        TELL.set(Some(tell));
        // Without this, the time limit still locks Salus.
        let _ = listen();
    });
}

fn listen() -> Result<()> {
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(hear),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: w!("SalusSession"),
            ..Default::default()
        };
        RegisterClassW(&class);
        // Never shown. A window for messages only would not hear about sleep.
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("SalusSession"),
            None,
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(class.hInstance),
            None,
        )?;
        WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION)?;
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
        Ok(())
    }
}
