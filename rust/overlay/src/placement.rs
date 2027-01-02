//! Where one of the app's own windows lies, to be put there again at the next start.
//! Windows is asked and told, so that a minimised window gives the place it comes back to, and
//! one whose monitor is gone is brought back onto the screen.

use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::{
        GetWindowPlacement, IsWindowVisible, SetWindowPlacement, SW_HIDE, WINDOWPLACEMENT,
    },
};

/// The window's left, top, width and height when neither minimised nor maximised; None if
/// there is no such window.
pub fn placement(window: isize) -> Option<[i32; 4]> {
    let RECT {
        left,
        top,
        right,
        bottom,
    } = asked(window)?.rcNormalPosition;
    Some([left, top, right - left, bottom - top])
}

/// Puts the window there. A hidden one stays hidden.
pub fn put(window: isize, [left, top, width, height]: [i32; 4]) {
    let Some(mut placement) = asked(window) else {
        return;
    };
    placement.rcNormalPosition = RECT {
        left,
        top,
        right: left.saturating_add(width),
        bottom: top.saturating_add(height),
    };
    let handle = HWND(window as *mut _);
    // SAFETY: any window value is accepted.
    if !unsafe { IsWindowVisible(handle) }.as_bool() {
        placement.showCmd = SW_HIDE.0 as u32;
    }
    // Twice: a move to a monitor of another scale resizes the window on the way.
    for _ in 0..2 {
        // SAFETY: the structure is whole and read only during the call.
        let _ = unsafe { SetWindowPlacement(handle, &placement) };
    }
}

fn asked(window: isize) -> Option<WINDOWPLACEMENT> {
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..WINDOWPLACEMENT::default()
    };
    // SAFETY: the structure says its size, and is written only during the call.
    unsafe { GetWindowPlacement(HWND(window as *mut _), &mut placement) }.ok()?;
    Some(placement)
}

#[cfg(test)]
mod tests {
    use windows::{
        core::w,
        Win32::{
            Graphics::Gdi::{MonitorFromRect, MONITOR_DEFAULTTONULL},
            UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
            },
        },
    };

    use super::*;

    /// A window that is never shown.
    struct Hidden(HWND);

    impl Hidden {
        fn new() -> Self {
            // SAFETY: a system class and static strings; no pointers are kept.
            let window = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("STATIC"),
                    w!("Lumina placement test"),
                    WS_OVERLAPPEDWINDOW,
                    0,
                    0,
                    300,
                    300,
                    None,
                    None,
                    None,
                    None,
                )
            };
            Self(window.expect("a window"))
        }

        fn handle(&self) -> isize {
            self.0 .0 as isize
        }
    }

    impl Drop for Hidden {
        fn drop(&mut self) {
            // SAFETY: made by this thread.
            let _ = unsafe { DestroyWindow(self.0) };
        }
    }

    #[test]
    fn a_window_is_put_where_and_as_large_as_it_was_and_stays_hidden() {
        let window = Hidden::new();
        put(window.handle(), [120, 140, 500, 600]);
        assert_eq!(placement(window.handle()), Some([120, 140, 500, 600]));
        // SAFETY: takes no pointer.
        assert!(!unsafe { IsWindowVisible(window.0) }.as_bool());
    }

    #[test]
    fn a_place_no_monitor_shows_any_more_is_brought_back() {
        let window = Hidden::new();
        put(window.handle(), [-30_000, -30_000, 500, 600]);
        let [left, top, width, height] = placement(window.handle()).expect("a place");
        let rect = RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        };
        // SAFETY: the rectangle is read only during the call.
        let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) };
        assert!(!monitor.is_invalid(), "{rect:?}");
    }

    #[test]
    fn a_window_that_is_gone_has_no_place() {
        assert_eq!(placement(0), None);
        put(0, [0, 0, 100, 100]);
    }
}
