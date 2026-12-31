//! The subtitle's windows over a window made for the test, far off the screen. In a process of
//! its own, which says how it counts pixels as the app does.

// Helpers outside the test functions may unwrap as well.
#![allow(clippy::unwrap_used, clippy::undocumented_unsafe_blocks)]

use std::{sync::mpsc, time::Duration};

use lumina_overlay::{
    geometry::{Place, Rect},
    subtitle::{self, Align, Anchor, Block, Subtitle},
    Event, OverGame,
};
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        UI::{
            HiDpi::{
                GetDpiForWindow, SetProcessDpiAwarenessContext,
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GetWindow, GetWindowLongPtrW, GetWindowRect,
                IsWindow, PostMessageW, GWL_EXSTYLE, GW_HWNDNEXT, WINDOW_EX_STYLE, WM_LBUTTONUP,
                WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_VISIBLE,
            },
        },
    },
};

/// A window far off the screen, where nobody sees it.
fn target() -> HWND {
    // Without it Windows gives this process other coordinates than those of a window's frame.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("lumina subtitle test"),
            WS_POPUP | WS_VISIBLE,
            -20000,
            -20000,
            1000,
            600,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap()
}

/// Stands for the popup, which is topmost.
fn popup() -> HWND {
    unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST,
            w!("STATIC"),
            w!("lumina popup test"),
            WS_POPUP | WS_VISIBLE,
            -20000,
            -20000,
            100,
            100,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap()
}

fn start(target: HWND) -> (OverGame, mpsc::Receiver<Event>) {
    let (send, receive) = mpsc::channel();
    let over = OverGame::start(target.0 as isize, Place::default(), move |event| {
        let _ = send.send(event);
    })
    .unwrap();
    (over, receive)
}

fn exists(window: isize) -> bool {
    unsafe { IsWindow(Some(HWND(window as *mut _))) }.as_bool()
}

/// Waits for the thread of the windows to have done what it was posted.
fn soon(done: impl Fn() -> bool) -> bool {
    (0..200).any(|_| {
        std::thread::sleep(Duration::from_millis(10));
        done()
    })
}

fn style(window: isize) -> u32 {
    unsafe { GetWindowLongPtrW(HWND(window as *mut _), GWL_EXSTYLE) as u32 }
}

fn rect(window: isize) -> Rect {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(HWND(window as *mut _), &mut rect) }.unwrap();
    Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn sized(window: isize) -> (i32, i32) {
    let at = rect(window);
    (at.right - at.left, at.bottom - at.top)
}

fn wanted(text: &str) -> Subtitle {
    let blocks = (!text.is_empty()).then(|| Block {
        text: text.into(),
        note: String::new(),
    });
    Subtitle {
        on: true,
        blocks: blocks.into_iter().collect(),
        align: Align::Centre,
        area: [0.1, 0.8, 0.8, 0.1],
        dragged: None,
    }
}

/// `window` is somewhere under `other`.
fn is_below(window: isize, other: isize) -> bool {
    let mut next = HWND(other as *mut _);
    while let Ok(under) = unsafe { GetWindow(next, GW_HWNDNEXT) } {
        if under.0 as isize == window {
            return true;
        }
        next = under;
    }
    false
}

#[test]
fn the_subtitle_lets_clicks_through_until_it_is_to_be_dragged() {
    let game = target();
    let (over, _events) = start(game);
    let window = over.subtitle_window();
    assert!(exists(window) && window != over.window());
    let through = || style(window) & WS_EX_TRANSPARENT.0 != 0;
    assert!(through());
    let open = popup();
    over.set_popup(Some(open.0 as isize));
    assert!(soon(|| !through()));
    // It never takes the focus, dragged or not.
    assert!(style(window) & WS_EX_NOACTIVATE.0 != 0);
    over.set_popup(None);
    assert!(soon(through));
    unsafe { DestroyWindow(open) }.unwrap();
    let windows = [window, over.reset_window(), over.backdrop_window()];
    drop(over);
    assert!(!windows.into_iter().any(exists));
    unsafe { DestroyWindow(game) }.unwrap();
}

#[test]
fn a_subtitle_is_drawn_where_it_belongs_over_the_window() {
    let game = target();
    let (over, _events) = start(game);
    let shown = wanted("Go now.");
    over.set_subtitle(shown.clone());
    let window = over.subtitle_window();
    let dpi = unsafe { GetDpiForWindow(game) };
    let frame = rect(game.0 as isize);
    let placed = || {
        let slot = subtitle::slot(frame, &shown, dpi);
        let drawn = rect(window);
        let size = sized(window);
        size.0 > 20 && (drawn.left, drawn.top) == subtitle::corner(frame, slot, shown.align, size)
    };
    assert!(soon(placed), "{:?}", rect(window));
    drop(over);
    unsafe { DestroyWindow(game) }.unwrap();
}

#[test]
fn while_draggable_the_whole_slot_shows_even_without_a_subtitle() {
    let game = target();
    let (over, _events) = start(game);
    let shown = wanted("");
    over.set_subtitle(shown.clone());
    let open = popup();
    over.set_popup(Some(open.0 as isize));
    let window = over.subtitle_window();
    let dpi = unsafe { GetDpiForWindow(game) };
    let slot = subtitle::slot(rect(game.0 as isize), &shown, dpi);
    let framed = || sized(window).0 == slot.right - slot.left && sized(window).1 > 100;
    assert!(soon(framed), "{:?}", rect(window));
    drop(over);
    unsafe { DestroyWindow(open) }.unwrap();
    unsafe { DestroyWindow(game) }.unwrap();
}

#[test]
fn a_press_of_the_button_in_a_dragged_frame_puts_it_back() {
    let game = target();
    let (over, events) = start(game);
    let shown = Subtitle {
        dragged: Some(Anchor {
            left: 0.0,
            right: 0.5,
            edge: 0.1,
            downward: true,
        }),
        ..wanted("Go now.")
    };
    over.set_subtitle(shown);
    let open = popup();
    over.set_popup(Some(open.0 as isize));
    let (window, button) = (over.subtitle_window(), over.reset_window());
    let dpi = unsafe { GetDpiForWindow(game) };
    let inside = || {
        let (side, _) = sized(button);
        let at = rect(button);
        side > 20 && (at.left, at.top) == subtitle::reset_corner(rect(window), side, None, dpi)
    };
    assert!(soon(inside), "{:?} {:?}", rect(window), rect(button));
    // Over the frame, or the pointer would not reach it.
    assert!(soon(|| is_below(window, button)));
    let dragged_to = rect(window);
    unsafe {
        PostMessageW(
            Some(HWND(button as *mut _)),
            WM_LBUTTONUP,
            WPARAM(0),
            LPARAM(0),
        )
    }
    .unwrap();
    let put_back = (0..20)
        .filter_map(|_| events.recv_timeout(Duration::from_millis(250)).ok())
        .find(|event| !matches!(event, Event::Focus(_)));
    assert_eq!(put_back, Some(Event::SubtitleMoved(None)));
    assert!(soon(|| rect(window) != dragged_to));
    drop(over);
    unsafe { DestroyWindow(open) }.unwrap();
    unsafe { DestroyWindow(game) }.unwrap();
}

#[test]
fn while_the_popup_is_open_a_clear_window_covers_the_game_under_ours() {
    let game = target();
    let (over, events) = start(game);
    over.set_subtitle(wanted("Go now."));
    let open = popup();
    over.set_popup(Some(open.0 as isize));
    let (clear, window) = (over.backdrop_window(), over.subtitle_window());
    // As large as the game, under the frame, which is under the popup.
    assert!(
        soon(|| rect(clear) == rect(game.0 as isize)),
        "{:?}",
        rect(clear)
    );
    assert!(soon(|| is_below(window, open.0 as isize)));
    assert!(soon(|| is_below(clear, window)));
    // It is there for the pointer, which it must not let through.
    assert!(style(clear) & WS_EX_TRANSPARENT.0 == 0);
    unsafe {
        PostMessageW(
            Some(HWND(clear as *mut _)),
            WM_LBUTTONUP,
            WPARAM(0),
            LPARAM(0),
        )
    }
    .unwrap();
    let told = (0..20)
        .filter_map(|_| events.recv_timeout(Duration::from_millis(250)).ok())
        .find(|event| !matches!(event, Event::Focus(_)));
    assert_eq!(told, Some(Event::ClickedOutside));
    drop(over);
    for window in [open, game] {
        unsafe { DestroyWindow(window) }.unwrap();
    }
}
