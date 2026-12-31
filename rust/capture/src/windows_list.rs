//! The windows that can be read.

use std::path::Path;

use windows::{
    core::PWSTR,
    Win32::{
        Foundation::{CloseHandle, HWND},
        Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
};
use windows_capture::window::Window;

use crate::{Error, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    /// What `Capture::start` takes; good while the window lives.
    pub id: isize,
    pub title: String,
    /// The file name of its program, empty if Windows does not tell.
    pub program: String,
}

/// Visible windows with a title, those of this process and those Windows keeps hidden left out.
pub fn list() -> Result<Vec<WindowInfo>> {
    let windows = Window::enumerate().map_err(|error| Error::List(error.to_string()))?;
    Ok(windows
        .into_iter()
        .filter_map(|window| {
            if cloaked(window.as_raw_hwnd() as isize) {
                return None;
            }
            let title = window
                .title()
                .ok()
                .filter(|title| !title.trim().is_empty())?;
            let process = window.process_id().ok()?;
            (process != std::process::id()).then(|| WindowInfo {
                id: window.as_raw_hwnd() as isize,
                title,
                program: program(process),
            })
        })
        .collect())
}

/// True for a window Windows keeps out of sight though it counts as visible, such as a
/// suspended store app's.
fn cloaked(window: isize) -> bool {
    let mut reason = 0u32;
    // SAFETY: the attribute is a DWORD, written to `reason`, whose size is given. A window
    // that is gone only makes the call fail.
    let asked = unsafe {
        DwmGetWindowAttribute(
            HWND(window as *mut _),
            DWMWA_CLOAKED,
            (&mut reason as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    asked.is_ok() && reason != 0
}

/// The file name of a process's program. Asks for no right to read the process, which
/// anti-cheat refuses.
fn program(process: u32) -> String {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the handle is closed below; `path` and `length` outlive the call, and
    // `length` says how much of `path` may be written.
    let found = unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else {
            return String::new();
        };
        let found = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        // A handle that cannot be closed leaks; there is nothing to do about it.
        let _ = CloseHandle(handle);
        found
    };
    if found.is_err() {
        return String::new();
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    Path::new(&path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use windows::{
        core::{w, BOOL},
        Win32::{
            Foundation::HWND,
            Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK},
            UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP, WS_VISIBLE,
            },
        },
    };

    use super::*;

    #[test]
    fn a_window_windows_hides_is_cloaked() {
        // SAFETY: a window of this test's own, far off the screen, destroyed below.
        let window: HWND = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("lumina cloak test"),
                WS_POPUP | WS_VISIBLE,
                -30000,
                -30000,
                100,
                100,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let cloak = |on: bool| {
            let value = BOOL::from(on);
            // SAFETY: the attribute is a BOOL, whose size is given.
            unsafe {
                DwmSetWindowAttribute(
                    window,
                    DWMWA_CLOAK,
                    (&value as *const BOOL).cast(),
                    std::mem::size_of::<BOOL>() as u32,
                )
            }
            .unwrap();
        };
        assert!(!cloaked(window.0 as isize));
        cloak(true);
        assert!(cloaked(window.0 as isize));
        cloak(false);
        assert!(!cloaked(window.0 as isize));
        // SAFETY: made above.
        unsafe { DestroyWindow(window) }.unwrap();
    }

    #[test]
    fn a_process_is_named_after_its_program_file() {
        let name = program(std::process::id()).to_lowercase();
        assert!(
            name.starts_with("lumina_capture") && name.ends_with(".exe"),
            "{name}"
        );
        assert_eq!(program(u32::MAX), "");
    }
}
