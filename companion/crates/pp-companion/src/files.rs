//! Opening and saving `.phonepad` files with Windows' own dialogs.
//!
//! On a thread of its own, because the dialog blocks for as long as somebody
//! browses, and the window behind it should go on showing the controller.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

use pp_core::layout::Layout;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileDialog, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

/// A layout is a few kilobytes. Anything this big is something else.
const MAX_FILE: u64 = 1024 * 1024;

pub enum Outcome {
    Opened(Layout),
    Saved(PathBuf),
    /// Closed without choosing. Not an error, so nothing is said.
    Cancelled,
    Failed(String),
}

pub fn read(path: &std::path::Path) -> Result<Layout, String> {
    let size = std::fs::metadata(path)
        .map_err(|e| format!("Could not open the file: {e}"))?
        .len();
    if size > MAX_FILE {
        return Err("This file is not a PhonePad layout.".into());
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read the file: {e}"))?;
    Layout::from_file(&String::from_utf8_lossy(&bytes))
}

pub fn open() -> Receiver<Outcome> {
    run(|owner| match choose(owner, None)? {
        None => Ok(Outcome::Cancelled),
        Some(path) => read(&path).map(Outcome::Opened),
    })
}

pub fn save(layout: &Layout) -> Receiver<Outcome> {
    let text = layout.to_file();
    let name = file_name(&layout.name);
    run(move |owner| match choose(owner, Some(&name))? {
        None => Ok(Outcome::Cancelled),
        Some(path) => {
            std::fs::write(&path, &text).map_err(|e| format!("Could not save the file: {e}"))?;
            Ok(Outcome::Saved(path))
        }
    })
}

/// A layout's name as a file name Windows will accept.
fn file_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let safe = safe.trim().trim_matches('.').trim();
    if safe.is_empty() {
        "Layout".into()
    } else {
        safe.into()
    }
}

fn run(work: impl FnOnce(HWND) -> Result<Outcome, String> + Send + 'static) -> Receiver<Outcome> {
    let (tx, rx) = mpsc::channel();
    // An HWND is a handle, not a pointer into this process, but it is typed as
    // one and so does not cross threads by itself.
    let owner = unsafe { GetForegroundWindow() }.0 as isize;
    let _ = std::thread::Builder::new()
        .name("pp-files".into())
        .spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let outcome = work(HWND(owner as *mut _)).unwrap_or_else(Outcome::Failed);
            if com.is_ok() {
                unsafe { CoUninitialize() };
            }
            let _ = tx.send(outcome);
        });
    rx
}

/// Show the dialog. With a suggested name it saves; without one it opens.
fn choose(owner: HWND, suggested: Option<&str>) -> Result<Option<PathBuf>, String> {
    let filters = [
        COMDLG_FILTERSPEC {
            pszName: w!("PhonePad layouts"),
            pszSpec: w!("*.phonepad"),
        },
        COMDLG_FILTERSPEC {
            pszName: w!("All files"),
            pszSpec: w!("*.*"),
        },
    ];
    let failed = |e: windows::core::Error| format!("Windows could not show the dialog: {e}");
    unsafe {
        let dialog: IFileDialog = if suggested.is_some() {
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)
        } else {
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
        }
        .map_err(failed)?;
        dialog.SetFileTypes(&filters).map_err(failed)?;
        dialog.SetDefaultExtension(w!("phonepad")).map_err(failed)?;
        let options = dialog.GetOptions().map_err(failed)?;
        dialog
            .SetOptions(options | FOS_FORCEFILESYSTEM)
            .map_err(failed)?;
        if let Some(name) = suggested {
            let name = HSTRING::from(name);
            dialog.SetFileName(PCWSTR(name.as_ptr())).map_err(failed)?;
        }
        // Closing it is reported as an error; it is not one.
        if dialog.Show(Some(owner)).is_err() {
            return Ok(None);
        }
        let item = dialog.GetResult().map_err(failed)?;
        let raw = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(failed)?;
        let path = raw.to_string();
        CoTaskMemFree(Some(raw.0 as *const _));
        path.map(|p| Some(PathBuf::from(p)))
            .map_err(|_| "That file name cannot be used.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_names_become_names_windows_accepts() {
        assert_eq!(file_name("Forza: wheel / feel?"), "Forza- wheel - feel-");
        assert_eq!(file_name("  ..  "), "Layout");
        assert_eq!(file_name("Précision"), "Précision");
    }

    #[test]
    fn reading_refuses_what_is_not_a_layout() {
        let dir = std::env::temp_dir().join(format!("pp-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let big = dir.join("big.phonepad");
        std::fs::write(&big, vec![b' '; MAX_FILE as usize + 1]).unwrap();
        assert!(read(&big).is_err());
        let good = dir.join("good.phonepad");
        std::fs::write(&good, crate::standard_layout().to_file()).unwrap();
        assert_eq!(read(&good).unwrap().name, "Standard");
        assert!(read(&dir.join("absent")).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
