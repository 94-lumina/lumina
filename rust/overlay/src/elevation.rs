//! Windows hides the keys pressed in a program that runs as administrator from one that does
//! not, so F8 is dead over such a game. The app can be opened again with the same rights.

use std::{env, ffi::c_void, mem::size_of, os::windows::ffi::OsStrExt};

use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND},
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        System::Threading::{
            GetCurrentProcess, OpenProcess, OpenProcessToken, WaitForSingleObject,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
        },
        UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{GetWindowThreadProcessId, SW_SHOWNORMAL},
        },
    },
};

/// How long a program that is closing is given.
const CLOSING_MS: u32 = 10_000;

/// True if `window` belongs to a program with administrator rights that ours lacks.
pub fn out_of_reach(window: isize) -> bool {
    let mut id = 0;
    // SAFETY: any window value is accepted; `id` outlives the call.
    unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut id)) };
    // SAFETY: no pointers; the handle is closed below.
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }) else {
        return false;
    };
    let theirs = elevated(process);
    // SAFETY: opened above, closed once.
    let _ = unsafe { CloseHandle(process) };
    // SAFETY: the handle of this process needs no closing.
    hidden(theirs, elevated(unsafe { GetCurrentProcess() }))
}

/// Whether the process has administrator rights; None if Windows does not say.
fn elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    // SAFETY: `token` outlives the call and is closed below.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    let mut found = TOKEN_ELEVATION::default();
    let mut used = 0;
    let size = size_of::<TOKEN_ELEVATION>() as u32;
    // SAFETY: `found` is `size` bytes long, and both outlive the call.
    let asked = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut found).cast::<c_void>()),
            size,
            &mut used,
        )
    };
    // SAFETY: opened above, closed once.
    let _ = unsafe { CloseHandle(token) };
    asked.ok()?;
    Some(found.TokenIsElevated != 0)
}

fn hidden(theirs: Option<bool>, ours: Option<bool>) -> bool {
    theirs == Some(true) && ours == Some(false)
}

/// Starts this program once more, asking the user to allow it administrator rights.
/// False if it was not started, as when the user says no.
pub fn reopen_as_administrator(arguments: &str) -> bool {
    let Ok(program) = env::current_exe() else {
        return false;
    };
    let program: Vec<u16> = program.as_os_str().encode_wide().chain([0]).collect();
    let arguments: Vec<u16> = arguments.encode_utf16().chain([0]).collect();
    // SAFETY: the texts end in a zero and outlive the call.
    let started = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(program.as_ptr()),
            PCWSTR(arguments.as_ptr()),
            None,
            SW_SHOWNORMAL,
        )
    };
    // Documented: more than 32 means it was started.
    started.0 as usize > 32
}

/// Returns once the process has ended, or after ten seconds.
pub fn wait_for_end(process: u32) {
    // SAFETY: no pointers; the handle is closed below.
    let Ok(process) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, process) }) else {
        // It has ended already.
        return;
    };
    // SAFETY: `process` is open until closed here.
    unsafe {
        WaitForSingleObject(process, CLOSING_MS);
        let _ = CloseHandle(process);
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn keys_are_hidden_only_from_the_one_with_fewer_rights() {
        assert!(hidden(Some(true), Some(false)));
        assert!(!hidden(Some(true), Some(true)));
        assert!(!hidden(Some(false), Some(false)));
        // What cannot be told raises no alarm.
        assert!(!hidden(None, Some(false)));
    }

    #[test]
    fn a_process_is_waited_for_until_it_has_ended() {
        let mut child = Command::new("cmd")
            .args(["/c", "ping -n 2 127.0.0.1 >nul"])
            .spawn()
            .unwrap();
        wait_for_end(child.id());
        assert!(child.try_wait().unwrap().is_some());
    }
}
