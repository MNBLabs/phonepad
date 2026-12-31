//! Starting with Windows, and starting only once.
//!
//! The per-user Run key: no administrator prompt, nothing installed, and the
//! same switch Task Manager shows. The registry is the setting; there is no
//! second copy of it in the config to disagree with.

use std::os::windows::ffi::OsStrExt;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
    RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

/// Started by Windows rather than by a person, so stay out of the way.
pub const MINIMISED: &str = "--minimised";

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where Task Manager records what the user switched off there.
const APPROVED: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: PCWSTR = w!("PhonePad Companion");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Startup {
    Off,
    On,
    /// Set here, but switched off in Task Manager or Settings.
    Blocked,
}

fn command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\" {MINIMISED}", exe.display()))
}

fn read_text(key: PCWSTR) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            NAME,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    r.is_ok().then(|| {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..n])
    })
}

pub fn state() -> Startup {
    if read_text(RUN).is_none() {
        return Startup::Off;
    }
    let mut flags = [0u8; 12];
    let mut size = flags.len() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            NAME,
            RRF_RT_REG_BINARY,
            None,
            Some(flags.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    // An odd first byte is "disabled". Absent means nobody touched it.
    if r.is_ok() && flags[0] & 1 == 1 {
        Startup::Blocked
    } else {
        Startup::On
    }
}

pub fn set(on: bool) -> Result<(), String> {
    // Cleared both ways: turning it on here is a newer decision than turning
    // it off in Task Manager, and turning it off should leave nothing behind.
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME);
    }
    if !on {
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) };
        return if read_text(RUN).is_none() {
            Ok(())
        } else {
            Err(format!("Windows would not change it: {:?}", r))
        };
    }
    let command = command().ok_or("cannot tell where PhonePad is")?;
    let text: Vec<u16> = std::ffi::OsStr::new(&command)
        .encode_wide()
        .chain(Some(0))
        .collect();
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            REG_SZ.0,
            Some(text.as_ptr().cast()),
            (text.len() * 2) as u32,
        )
    }
    .ok()
    .map_err(|e| format!("Windows would not change it: {e}"))
}

/// The companion is one file people move and replace. If it is set to start
/// with Windows from somewhere it no longer is, point it here.
pub fn follow_the_file() {
    if let (Some(set_to), Some(now)) = (read_text(RUN), command()) {
        let old = set_to.trim_start_matches('"').split('"').next();
        let gone = old.is_some_and(|p| !std::path::Path::new(p).exists());
        if set_to != now && gone {
            let text = HSTRING::from(now);
            unsafe {
                let _ = RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    RUN,
                    NAME,
                    REG_SZ.0,
                    Some(text.as_ptr().cast()),
                    ((text.len() + 1) * 2) as u32,
                );
            }
        }
    }
}

/// Keeps other copies away for as long as it is held.
pub struct OnlyOne(#[allow(dead_code)] HANDLE);

/// `None` when a companion is already running, after bringing its window
/// forward. Once PhonePad starts with Windows, opening it by hand would
/// otherwise get a second window that cannot have the network ports and says
/// so in a place nobody looks.
///
/// If the running copy has no window with this title (another version), carry
/// on: two windows are better than a program that does nothing when opened.
pub fn only_one(title: &str) -> Option<OnlyOne> {
    unsafe {
        let handle = CreateMutexW(None, false, w!(r"Local\PhonePadCompanion")).ok();
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(window) = FindWindowW(None, &HSTRING::from(title)) {
                let _ = ShowWindow(window, SW_RESTORE);
                let _ = SetForegroundWindow(window);
                return None;
            }
        }
        Some(OnlyOne(handle.unwrap_or_default()))
    }
}
