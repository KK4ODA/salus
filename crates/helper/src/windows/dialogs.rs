use super::{title, wide};
use crate::Pick;
use salus_link::Place;
use std::path::PathBuf;
use windows::{
    core::{Interface, Result, BOOL, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM},
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        UI::{
            Shell::{
                Common::COMDLG_FILTERSPEC, FileOpenDialog, FileSaveDialog, IFileDialog,
                IFileOpenDialog, IShellItem, FOS_ALLOWMULTISELECT, FOS_DONTADDTORECENT,
                FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible},
        },
    },
};

const DOCUMENTS: &str =
    "*.pdf;*.jpg;*.jpeg;*.png;*.tif;*.tiff;*.txt;*.md;*.html;*.htm;*.xml;*.rtf;*.docx;*.doc";

pub fn pick(what: Pick, window: Option<u32>) -> Vec<PathBuf> {
    unsafe {
        // Every question has its own thread, so this one is new to COM.
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return vec![];
        }
        // Cancelling is an error to Windows, and means nothing was picked.
        let picked = ask(what, window.and_then(window_of)).unwrap_or_default();
        CoUninitialize();
        picked
    }
}

/// The visible window of a process.
pub fn window_of(process: u32) -> Option<HWND> {
    unsafe extern "system" fn look(window: HWND, search: LPARAM) -> BOOL {
        let search = &mut *(search.0 as *mut (u32, Option<HWND>));
        let mut owner = 0;
        GetWindowThreadProcessId(window, Some(&mut owner));
        if owner == search.0 && IsWindowVisible(window).as_bool() {
            search.1 = Some(window);
            return false.into();
        }
        true.into()
    }
    let mut search = (process, None);
    unsafe {
        // Stopping early counts as an error.
        let _ = EnumWindows(Some(look), LPARAM(&raw mut search as isize));
    }
    search.1
}

unsafe fn ask(what: Pick, owner: Option<HWND>) -> Result<Vec<PathBuf>> {
    let saving = matches!(what, Pick::Save(_));
    let dialog: IFileDialog = if saving {
        CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?
    } else {
        CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?
    };
    // The names of records do not belong in Windows' list of recent files.
    let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_DONTADDTORECENT;
    let (heading, kinds): (&str, &[(&str, &str)]) = match what {
        Pick::Documents => {
            options |= FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST;
            let all = &[("Documents and photos", DOCUMENTS), ("All files", "*.*")];
            ("Import files into Salus", all)
        }
        Pick::Note => (
            "Choose your note about physicians",
            &[("Obsidian notes", "*.md;*.txt")],
        ),
        Pick::Backup => (
            "Choose a Salus backup",
            &[("Salus backups", "*.salusbackup")],
        ),
        Pick::Calendar => (
            "Choose a calendar file",
            &[("Calendar files", "*.ics;*.ical")],
        ),
        Pick::GarminExport => {
            options |= FOS_FILEMUSTEXIST;
            ("Choose the Garmin export", &[("ZIP files", "*.zip")])
        }
        Pick::Place(Place::VaultProgram) => {
            options |= FOS_FILEMUSTEXIST;
            (title(Place::VaultProgram), &[("Programs", "*.exe")])
        }
        Pick::Place(place) => {
            options |= FOS_PICKFOLDERS;
            (title(place), &[])
        }
        Pick::Save(name) => {
            let name = wide(name);
            dialog.SetFileName(PCWSTR(name.as_ptr()))?;
            ("Save a copy that is not encrypted", &[])
        }
    };
    dialog.SetOptions(options)?;
    dialog.SetTitle(PCWSTR(wide(heading).as_ptr()))?;
    let texts: Vec<_> = kinds.iter().map(|(n, k)| (wide(n), wide(k))).collect();
    let specs: Vec<_> = texts
        .iter()
        .map(|(name, kinds)| COMDLG_FILTERSPEC {
            pszName: PCWSTR(name.as_ptr()),
            pszSpec: PCWSTR(kinds.as_ptr()),
        })
        .collect();
    if !specs.is_empty() {
        dialog.SetFileTypes(&specs)?;
    }
    dialog.Show(owner)?;
    let path = |item: IShellItem| -> Result<PathBuf> {
        let text = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = PathBuf::from(String::from_utf16_lossy(text.as_wide()));
        CoTaskMemFree(Some(text.0.cast()));
        Ok(path)
    };
    if saving {
        return Ok(vec![path(dialog.GetResult()?)?]);
    }
    let items = dialog.cast::<IFileOpenDialog>()?.GetResults()?;
    (0..items.GetCount()?)
        .map(|i| path(items.GetItemAt(i)?))
        .collect()
}
