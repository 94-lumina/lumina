//! The few other calls to Windows the app needs.

use std::time::Duration;

use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::FILETIME,
        System::{
            SystemInformation::GetLocalTime,
            Threading::{GetCurrentProcess, GetProcessTimes},
        },
        UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK},
    },
};

/// A message box that waits for the user, for when there is no window to say it in.
pub fn alert(title: &str, text: &str) {
    let wide = |value: &str| -> Vec<u16> { value.encode_utf16().chain([0]).collect() };
    let (title, text) = (wide(title), wide(text));
    // SAFETY: both strings end with a zero and outlive the call.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// Processor time this process has used, on all its threads.
pub fn processor_time() -> Duration {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: the pseudo handle of this process is always valid and the four places live
    // through the call.
    let asked = unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) };
    if asked.is_err() {
        return Duration::ZERO;
    }
    // In units of 100 ns.
    let of = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Duration::from_nanos((of(times[2]) + of(times[3])) * 100)
}

/// The time on the user's clock, as "2026-12-29 14:05:09".
pub fn local_time() -> String {
    // SAFETY: GetLocalTime only returns the time.
    let now = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
    )
}
