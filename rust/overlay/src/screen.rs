//! Whether a game has the screen to itself. A click on anything over it then minimises it,
//! so the app keeps out of its way.

use windows::Win32::{
    Foundation::HWND,
    UI::{
        Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN},
        WindowsAndMessaging::{GetForegroundWindow, IsIconic},
    },
};

/// Looks whether `window` is in exclusive full screen; None if it cannot be told now.
pub fn full_screen(window: isize) -> Option<bool> {
    let window = HWND(window as *mut _);
    // SAFETY: none of these takes a pointer, and any window value is accepted.
    let (front, minimised, state) = unsafe {
        (
            GetForegroundWindow() == window,
            IsIconic(window).as_bool(),
            SHQueryUserNotificationState(),
        )
    };
    seen(
        front,
        minimised,
        state.ok()? == QUNS_RUNNING_D3D_FULL_SCREEN,
    )
}

/// What a look at a window tells: Some(true) for exclusive full screen, None for nothing.
fn seen(in_front: bool, minimised: bool, exclusive: bool) -> Option<bool> {
    if !in_front {
        None
    } else if exclusive {
        Some(true)
    } else {
        (!minimised).then_some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows answers for whatever is in front.
    #[test]
    fn only_a_window_in_front_tells_anything() {
        assert_eq!(seen(false, false, true), None);
        assert_eq!(seen(false, false, false), None);
    }

    #[test]
    fn a_window_in_front_is_full_screen_or_not_as_windows_says() {
        assert_eq!(seen(true, false, true), Some(true));
        assert_eq!(seen(true, false, false), Some(false));
    }

    /// While a full screen game is coming back Windows says either; only "yes" can be trusted.
    #[test]
    fn a_minimised_window_can_only_tell_that_it_is_full_screen() {
        assert_eq!(seen(true, true, true), Some(true));
        assert_eq!(seen(true, true, false), None);
    }
}
