//! The window's container has a clipboard too, but text from there would enter
//! Windows' clipboard history and could reach the person's other devices.

use super::wide;
use salus_link::Trouble;
use std::{
    sync::atomic::{AtomicU32, Ordering},
    thread::sleep,
    time::Duration,
};
use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Foundation::{GlobalFree, HANDLE},
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard,
                RegisterClipboardFormatW, SetClipboardData,
            },
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
        },
    },
};

const CF_UNICODETEXT: u32 = 13;

/// The state of the clipboard after Salus wrote to it. 0 when it holds nothing
/// of Salus.
static OURS: AtomicU32 = AtomicU32::new(0);

/// Runs with the clipboard open. Another program may hold it for a moment.
fn with_clipboard(job: impl FnOnce() -> Result<()>) -> Result<()> {
    unsafe {
        // Writing needs a window as the owner. This one is never shown.
        let owner = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            None,
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )?;
        let mut open = OpenClipboard(Some(owner));
        for _ in 0..20 {
            if open.is_ok() {
                break;
            }
            sleep(Duration::from_millis(50));
            open = OpenClipboard(Some(owner));
        }
        let result = open.and_then(|()| {
            let result = EmptyClipboard().and_then(|()| job());
            let _ = CloseClipboard();
            result
        });
        let _ = DestroyWindow(owner);
        result
    }
}

fn put(format: u32, bytes: &[u8]) -> Result<()> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let to = GlobalLock(memory).cast::<u8>();
        if to.is_null() {
            let _ = GlobalFree(Some(memory));
            return Err(windows::core::Error::from_thread());
        }
        to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        // Says that the lock count is now zero, as an error.
        let _ = GlobalUnlock(memory);
        // From here on the memory belongs to Windows, unless this fails.
        if let Err(e) = SetClipboardData(format, Some(HANDLE(memory.0))) {
            let _ = GlobalFree(Some(memory));
            return Err(e);
        }
        Ok(())
    }
}

pub fn copy(text: &str, seconds: u32) -> std::result::Result<(), Trouble> {
    // Windows' own programs expect both characters at the end of a line.
    let text = wide(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
    let bytes: Vec<u8> = text.iter().flat_map(|u| u.to_le_bytes()).collect();
    with_clipboard(|| {
        // The marks go first, so that no text is ever there without them.
        for name in [
            "ExcludeClipboardContentFromMonitorProcessing",
            "CanIncludeInClipboardHistory",
            "CanUploadToCloudClipboard",
        ] {
            let format = unsafe { RegisterClipboardFormatW(PCWSTR(wide(name).as_ptr())) };
            put(format, &0u32.to_le_bytes())?;
        }
        put(CF_UNICODETEXT, &bytes)
    })
    .map_err(|_| Trouble::Failed)?;
    let ours = unsafe { GetClipboardSequenceNumber() };
    OURS.store(ours, Ordering::SeqCst);
    std::thread::spawn(move || {
        sleep(Duration::from_secs(seconds.into()));
        if OURS.load(Ordering::SeqCst) == ours {
            clear();
        }
    });
    Ok(())
}

/// Empties the clipboard if it still holds what Salus put there.
pub fn clear() {
    let ours = OURS.swap(0, Ordering::SeqCst);
    if ours != 0 && unsafe { GetClipboardSequenceNumber() } == ours {
        let _ = with_clipboard(|| Ok(()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::DataExchange::IsClipboardFormatAvailable;

    fn holds(format: u32) -> bool {
        unsafe { IsClipboardFormatAvailable(format) }.is_ok()
    }

    // One test, because there is one clipboard.
    #[test]
    fn copies_with_the_marks_and_clears_only_its_own() {
        copy("Invented text\nof two lines", 1).unwrap();
        let mark = unsafe { RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")) };
        assert!(holds(CF_UNICODETEXT) && holds(mark));
        sleep(Duration::from_secs(3));
        assert!(!holds(CF_UNICODETEXT));

        copy("Invented text", 1).unwrap();
        with_clipboard(|| put(CF_UNICODETEXT, &[b'x', 0, 0, 0])).unwrap();
        sleep(Duration::from_secs(3));
        clear();
        assert!(holds(CF_UNICODETEXT));
    }
}
