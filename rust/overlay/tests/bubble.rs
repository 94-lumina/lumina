//! The bubble over a window made for the test. Messages are posted to it, so neither the
//! mouse nor the focus of whoever runs this is touched.

// Helpers outside the test functions may unwrap as well.
#![allow(clippy::unwrap_used, clippy::undocumented_unsafe_blocks)]

use std::{sync::mpsc, time::Duration};

use lumina_overlay::{geometry::Place, Event, OverGame};
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, LPARAM, RECT, WPARAM},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetWindowRect, IsWindow, PostMessageW, ShowWindow,
            SW_HIDE, SW_SHOWNA, WINDOW_EX_STYLE, WM_LBUTTONDOWN, WM_LBUTTONUP, WS_POPUP,
            WS_VISIBLE,
        },
    },
};

/// A window far off the screen, where nobody sees it.
fn target() -> HWND {
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("lumina overlay test"),
            WS_POPUP | WS_VISIBLE,
            -30000,
            -30000,
            300,
            200,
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
    let bubble = OverGame::start(target.0 as isize, Place::default(), move |event| {
        let _ = send.send(event);
    })
    .unwrap();
    bubble.set_bubble(true);
    (bubble, receive)
}

/// The next event that is not about the focus, which belongs to whoever runs the test.
fn next(events: &mpsc::Receiver<Event>) -> Event {
    loop {
        let event = events.recv_timeout(Duration::from_secs(5)).unwrap();
        if !matches!(event, Event::Focus(_)) {
            return event;
        }
    }
}

fn exists(window: isize) -> bool {
    unsafe { IsWindow(Some(HWND(window as *mut _))) }.as_bool()
}

#[test]
fn there_is_no_bubble_without_a_window() {
    assert!(OverGame::start(0, Place::default(), |_| {}).is_err());
}

#[test]
fn a_click_is_told_and_dropping_it_closes_its_window() {
    let over = target();
    let (bubble, events) = start(over);
    let window = bubble.window();
    assert!(exists(window));
    for message in [WM_LBUTTONDOWN, WM_LBUTTONUP] {
        unsafe { PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(0), LPARAM(0)) }
            .unwrap();
    }
    assert_eq!(next(&events), Event::Clicked);
    drop(bubble);
    assert!(!exists(window));
    unsafe { DestroyWindow(over) }.unwrap();
}

#[test]
fn a_popup_is_put_beside_the_bubble() {
    let over = target();
    let popup = target();
    let (bubble, _events) = start(over);
    bubble.place_beside(popup.0 as isize);
    let mut rect = RECT::default();
    unsafe { GetWindowRect(popup, &mut rect) }.unwrap();
    let size = (rect.right - rect.left, rect.bottom - rect.top);
    assert_eq!(Some((rect.left, rect.top)), bubble.popup_corner(size));
    drop(bubble);
    for window in [popup, over] {
        unsafe { DestroyWindow(window) }.unwrap();
    }
}

#[test]
fn a_window_that_is_gone_is_told_once() {
    let over = target();
    let (bubble, events) = start(over);
    unsafe { DestroyWindow(over) }.unwrap();
    assert_eq!(next(&events), Event::Gone);
    assert!(events.recv_timeout(Duration::from_millis(600)).is_err());
    drop(bubble);
}

/// A game hides its window some time before it ends.
#[test]
fn a_window_that_is_hidden_for_a_moment_is_gone_but_a_blink_is_not() {
    let over = target();
    let (bubble, events) = start(over);
    let show = |command| unsafe {
        let _ = ShowWindow(over, command);
    };
    show(SW_HIDE);
    std::thread::sleep(Duration::from_millis(150));
    show(SW_SHOWNA);
    assert!(events_but_focus(&events, Duration::from_millis(900)).is_empty());
    show(SW_HIDE);
    assert_eq!(
        events_but_focus(&events, Duration::from_millis(1500)),
        [Event::Gone]
    );
    drop(bubble);
    unsafe { DestroyWindow(over) }.unwrap();
}

fn events_but_focus(events: &mpsc::Receiver<Event>, during: Duration) -> Vec<Event> {
    let end = std::time::Instant::now() + during;
    let mut seen = Vec::new();
    while let Ok(event) =
        events.recv_timeout(end.saturating_duration_since(std::time::Instant::now()))
    {
        if !matches!(event, Event::Focus(_)) {
            seen.push(event);
        }
    }
    seen
}
