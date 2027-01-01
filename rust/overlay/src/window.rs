//! The layered windows, the bubble, the subtitle, its button and the clear window under them,
//! on a thread of their own, following the window they lie over. While the areas are drawn the
//! clear window takes the drag and thin windows show the borders. They are never owned by the
//! other program: nothing of it is touched.

use std::{
    cell::RefCell,
    mem::size_of,
    ptr::null_mut,
    rc::Rc,
    sync::{mpsc, Arc, Mutex, PoisonError},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
            Gdi::{
                CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC,
                GetMonitorInfoW, GetStockObject, MonitorFromWindow, ReleaseDC, SelectObject,
                AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLACK_BRUSH,
                BLENDFUNCTION, DIB_RGB_COLORS, HBRUSH, MONITORINFO, MONITOR_DEFAULTTONEAREST,
            },
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE,
                TRACKMOUSEEVENT, VIRTUAL_KEY, VK_F8,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
                GetForegroundWindow, GetMessagePos, GetMessageW, GetWindowLongPtrW, GetWindowRect,
                GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, KillTimer,
                LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetCursor,
                SetForegroundWindow, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW,
                SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow,
                EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
                EVENT_SYSTEM_MINIMIZESTART, GWL_EXSTYLE, HWND_TOPMOST, IDC_ARROW, IDC_CROSS,
                IDC_HAND, IDC_SIZEALL, LWA_ALPHA, MA_NOACTIVATE, MSG, OBJID_WINDOW, SWP_NOACTIVATE,
                SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE, ULW_ALPHA,
                WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT, WM_APP, WM_CLOSE, WM_DESTROY,
                WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_RBUTTONUP,
                WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
                WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
            },
        },
    },
};

use crate::{
    drawing::{self, Drawing, LINES},
    fade::{Layer, Shot, Times},
    geometry::{self, Owner, Place, Rect},
    picture::{pixels, Status},
    screen,
    subtitle::{self, Anchor, Block, Look, Painter, Picture, Subtitle},
    Error,
};

/// Looks for what the events miss, this often (milliseconds).
const LOOK_EVERY: u32 = 200;
/// A window hidden this long is gone: a game hides its window some time before it ends.
const HIDDEN_FOR: Duration = Duration::from_millis(500);
/// Opens and closes the popup, for a game that has taken the pointer.
const KEY: VIRTUAL_KEY = VK_F8;
/// The key is looked at this often (milliseconds): shorter than a tap of it.
const KEY_EVERY: u32 = 30;
const KEY_TIMER: usize = 2;
/// Posted to the bubble with the status to show.
const SHOW_STATUS: u32 = WM_APP;
/// Posted to the bubble when there is another subtitle to show.
const SHOW_SUBTITLE: u32 = WM_APP + 1;
/// Posted to the bubble with the popup's window, or 0 while it is closed.
const SET_POPUP: u32 = WM_APP + 2;
/// Posted to the bubble: whether it is to be seen (1) or not (0).
const SET_BUBBLE: u32 = WM_APP + 3;
/// The pointer left a window that asked to be told. Named here: the crate keeps it among
/// the common controls.
const WM_MOUSELEAVE: u32 = 0x02A3;
/// Posted to the bubble when the areas start or stop being drawn, or change.
const SHOW_DRAWING: u32 = WM_APP + 4;
/// How solid the clear window is while the areas are drawn: the game dims behind the borders.
const DIMMED: u8 = 80;
const FADE_TIMER: usize = 3;
/// What fades is redrawn this often (milliseconds).
const FADE_EVERY: u32 = 15;
const QUICK: Duration = Duration::from_millis(100);
const SLOW: Duration = Duration::from_millis(150);
/// A subtitle coming and going; its frame, also when a box turns into one; the button, whose
/// rim is mixed in.
const TEXT_TIMES: Times = Times {
    appear: QUICK,
    vanish: SLOW,
    turn: SLOW,
};
const FRAME_TIMES: Times = Times {
    appear: SLOW,
    vanish: SLOW,
    turn: SLOW,
};
const BUTTON_TIMES: Times = Times {
    appear: SLOW,
    vanish: SLOW,
    turn: QUICK,
};
const STATUSES: [Status; 3] = [Status::Reading, Status::Paused, Status::Error];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Clicked,
    Moved(Place),
    /// Whose window has the focus, told when that changes.
    Focus(Owner),
    /// The window it lay over no longer exists, or stays hidden.
    Gone,
    /// The key that does what a click does was pressed.
    KeyPressed,
    /// A click on the game while the popup is open: it goes to the clear window.
    ClickedOutside,
    /// The subtitle was dragged here, or put back.
    SubtitleMoved(Option<Anchor>),
    /// A drag on the game while the areas are drawn: two points of the window of `size`.
    AreaDragged {
        from: (i32, i32),
        to: (i32, i32),
        size: (i32, i32),
    },
}

/// A held button: the window it went down on, where, and that window's corner then.
#[derive(Clone, Copy)]
struct Press {
    window: HWND,
    from: (i32, i32),
    corner: (i32, i32),
    dragging: bool,
}

/// The size, colour and dashes of the strip a line's window holds.
type Strip = ((i32, i32), [u8; 3], Option<(i32, i32)>);

#[derive(Clone)]
struct State {
    /// The bubble's own window.
    window: HWND,
    target: HWND,
    report: Rc<dyn Fn(Event)>,
    place: Place,
    status: Status,
    /// The side last drawn; 0 before the first drawing.
    side: i32,
    press: Option<Press>,
    focus: Option<Owner>,
    /// `Gone` was told of the window as it is now.
    gone: bool,
    bubble_on: bool,
    hidden_since: Option<Instant>,
    /// The key as last looked at.
    key: Option<bool>,
    subtitle_window: HWND,
    subtitle: Subtitle,
    /// The subtitle asked for last, left here by whoever asked.
    asked: Arc<Mutex<Subtitle>>,
    drawn: Option<Drawn>,
    /// The popup's window while it is open, else null. The subtitle may then be dragged.
    popup: HWND,
    backdrop: HWND,
    /// The areas are being drawn.
    drawing: Option<Drawing>,
    asked_drawing: Arc<Mutex<Option<Drawing>>>,
    /// The ends of the drag under way, as points of the window.
    drag: Option<((i32, i32), (i32, i32))>,
    /// A window for each side of a border, and what each holds.
    lines: [HWND; LINES],
    lines_drawn: [Option<Strip>; LINES],
    subtitle_layer: Layer,
    reset_layer: Layer,
    /// The subtitle was last shown as a frame.
    framed_before: bool,
    /// The timer of fading runs.
    fading: bool,
    reset_window: HWND,
    /// The button last drawn: its side and whether with its rim, and the picture.
    reset_drawn: Option<((i32, bool), Rc<Picture>)>,
    /// The pointer is on the button.
    reset_hovered: bool,
}

/// What the subtitle's window holds.
#[derive(Clone)]
struct Drawn {
    blocks: Vec<Block>,
    look: Look,
    dpi: u32,
    picture: Rc<Picture>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    /// Made at the first subtitle.
    static PAINTER: RefCell<Option<Painter>> = const { RefCell::new(None) };
}

/// A copy: no borrow is held while Windows or the listener is called, as either may come
/// back into this thread.
fn state() -> Option<State> {
    STATE.with_borrow(Clone::clone)
}

fn change(set: impl FnOnce(&mut State)) {
    STATE.with_borrow_mut(|state| {
        if let Some(state) = state {
            set(state);
        }
    });
}

fn handle(window: isize) -> HWND {
    HWND(window as *mut _)
}

fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    // SAFETY: any value is accepted; `process` outlives the call.
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

fn alive(window: HWND) -> bool {
    // SAFETY: IsWindow accepts any value.
    unsafe { IsWindow(Some(window)) }.as_bool()
}

fn rect_of(window: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    // SAFETY: `rect` outlives the call.
    unsafe { GetWindowRect(window, &mut rect) }.ok()?;
    Some(to_rect(rect))
}

/// The window as it is seen, without the invisible border.
fn frame_of(window: HWND) -> Option<Rect> {
    let mut rect = RECT::default();
    // SAFETY: the attribute is a RECT, whose size is given.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut rect as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    Some(to_rect(rect))
}

fn to_rect(rect: RECT) -> Rect {
    Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

/// How an attempt to bring a window to the front went.
#[derive(Debug)]
pub struct Raised {
    pub was_minimised: bool,
    /// Windows gave it the focus.
    pub focused: bool,
}

/// Brings a window to the front, restoring it if it is minimised.
pub fn focus(window: isize) -> Raised {
    let window = handle(window);
    // SAFETY: each of these accepts any value.
    unsafe {
        let was_minimised = IsIconic(window).as_bool();
        if was_minimised {
            let _ = ShowWindow(window, SW_RESTORE);
        }
        Raised {
            was_minimised,
            focused: SetForegroundWindow(window).as_bool(),
        }
    }
}

/// What lies over one window, until it is dropped: the bubble, unseen until asked for, and
/// the subtitle. Do not drop it from its own listener.
pub struct OverGame {
    window: isize,
    subtitle: isize,
    reset: isize,
    backdrop: isize,
    asked: Arc<Mutex<Subtitle>>,
    asked_drawing: Arc<Mutex<Option<Drawing>>>,
    target: isize,
    thread: Option<JoinHandle<()>>,
}

impl OverGame {
    /// `report` is called on the bubble's thread and should only pass the event on.
    pub fn start(
        target: isize,
        place: Place,
        report: impl Fn(Event) + Send + 'static,
    ) -> Result<Self, Error> {
        if !alive(handle(target)) {
            return Err(Error::NoWindow);
        }
        let (made, window) = mpsc::channel();
        let asked = Arc::new(Mutex::new(Subtitle::default()));
        let orders = asked.clone();
        let asked_drawing = Arc::new(Mutex::new(None));
        let drawings = asked_drawing.clone();
        let thread =
            thread::spawn(move || run(target, place, Rc::new(report), (orders, drawings), &made));
        let [window, subtitle, reset, backdrop] = window
            .recv()
            .map_err(|_| Error::Window("its thread ended".into()))??;
        Ok(Self {
            window,
            subtitle,
            reset,
            backdrop,
            asked,
            asked_drawing,
            target,
            thread: Some(thread),
        })
    }

    /// The bubble's own window.
    pub fn window(&self) -> isize {
        self.window
    }

    /// The window of the subtitle, which lies over the same program.
    pub fn subtitle_window(&self) -> isize {
        self.subtitle
    }

    /// The window of the button that puts the subtitle back.
    pub fn reset_window(&self) -> isize {
        self.reset
    }

    /// The clear window that lies over the game while the popup is open.
    pub fn backdrop_window(&self) -> isize {
        self.backdrop
    }

    pub fn set_bubble(&self, shown: bool) {
        self.post(SET_BUBBLE, usize::from(shown));
    }

    pub fn set_subtitle(&self, subtitle: Subtitle) {
        *self.asked.lock().unwrap_or_else(PoisonError::into_inner) = subtitle;
        self.post(SHOW_SUBTITLE, 0);
    }

    /// The popup's window while it is open: the subtitle is then dragged, and a click on the
    /// game is told instead of reaching it.
    pub fn set_popup(&self, popup: Option<isize>) {
        self.post(SET_POPUP, popup.unwrap_or(0) as usize);
    }

    /// The areas to draw on the game, or `None` when done. Only while the popup is open: the
    /// drag is then told, a click no longer closes it and the subtitle is put away.
    pub fn set_drawing(&self, drawing: Option<Drawing>) {
        *self
            .asked_drawing
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = drawing;
        self.post(SHOW_DRAWING, 0);
    }

    fn post(&self, message: u32, number: usize) {
        // SAFETY: the message carries a number only. A bubble already closed is left.
        let _ = unsafe {
            PostMessageW(
                Some(handle(self.window)),
                message,
                WPARAM(number),
                LPARAM(0),
            )
        };
    }

    pub fn set_status(&self, status: Status) {
        if let Some(index) = STATUSES.iter().position(|&s| s == status) {
            self.post(SHOW_STATUS, index);
        }
    }

    /// Puts `popup`, a window of this program, beside the bubble.
    pub fn place_beside(&self, popup: isize) {
        let popup = handle(popup);
        let Some(rect) = rect_of(popup) else {
            return;
        };
        let size = (rect.right - rect.left, rect.bottom - rect.top);
        if let Some(corner) = self.popup_corner(size) {
            move_to(popup, corner);
        }
    }

    /// Puts `popup`, a window of this program, at the top middle of the game.
    pub fn place_above(&self, popup: isize) {
        let popup = handle(popup);
        let target = handle(self.target);
        let (Some(rect), Some(frame), Some(screen)) =
            (rect_of(popup), frame_of(target), screen_of(target))
        else {
            return;
        };
        let size = (rect.right - rect.left, rect.bottom - rect.top);
        move_to(popup, geometry::top_corner(screen, frame, size));
    }

    /// The corner of a popup of `size` pixels beside the bubble, on its screen.
    pub fn popup_corner(&self, size: (i32, i32)) -> Option<(i32, i32)> {
        let bubble = rect_of(handle(self.window))?;
        let screen = screen_of(handle(self.target))?;
        Some(geometry::popup_corner(screen, bubble, size))
    }
}

/// The part of the screen free of the taskbar on the monitor of `window`.
fn screen_of(window: HWND) -> Option<Rect> {
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `monitor` says its size and outlives the call.
    let found = unsafe {
        let screen = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(screen, &mut monitor)
    };
    found.as_bool().then(|| to_rect(monitor.rcWork))
}

/// Moves a window of this program over the others, as it is otherwise.
fn move_to(window: HWND, (left, top): (i32, i32)) {
    // SAFETY: any value is accepted. A window that cannot be moved stays put.
    let _ = unsafe {
        SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            left,
            top,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
}

impl Drop for OverGame {
    fn drop(&mut self) {
        // SAFETY: WM_CLOSE carries nothing.
        let closing =
            unsafe { PostMessageW(Some(handle(self.window)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        // A thread that was not told to end is left to end with the program.
        if let (Ok(()), Some(thread)) = (closing, self.thread.take()) {
            let _ = thread.join();
        }
    }
}

const CLASS: PCWSTR = w!("LuminaBubble");
const SUBTITLE_CLASS: PCWSTR = w!("LuminaSubtitle");
const RESET_CLASS: PCWSTR = w!("LuminaReset");
const BACKDROP_CLASS: PCWSTR = w!("LuminaBackdrop");
const LINE_CLASS: PCWSTR = w!("LuminaLine");

fn create(class: PCWSTR, cursor: PCWSTR, more: WINDOW_EX_STYLE, side: i32) -> Result<HWND, Error> {
    let failed = |error: windows::core::Error| Error::Window(error.to_string());
    // SAFETY: the class name is static and `procedure` has the signature asked for.
    unsafe {
        let instance = GetModuleHandleW(None).map_err(failed)?;
        // Fails when an earlier bubble registered it, which is as good.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, cursor).map_err(failed)?,
            // Seen only by the clear window: the others are drawn whole.
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            ..Default::default()
        });
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | more,
            class,
            w!("Lumina"),
            WS_POPUP,
            0,
            0,
            side,
            side,
            None,
            None,
            Some(instance.into()),
            None,
        )
        .map_err(failed)
    }
}

/// The bubble's thread.
fn run(
    target: isize,
    place: Place,
    report: Rc<dyn Fn(Event)>,
    (asked, asked_drawing): (Arc<Mutex<Subtitle>>, Arc<Mutex<Option<Drawing>>>),
    made: &mpsc::Sender<Result<[isize; 4], Error>>,
) {
    let windows =
        create(CLASS, IDC_HAND, WINDOW_EX_STYLE::default(), geometry::SIDE).and_then(|bubble| {
            // Clicks go through it until it is to be dragged.
            let subtitle = create(SUBTITLE_CLASS, IDC_SIZEALL, WS_EX_TRANSPARENT, 1)?;
            let reset = create(RESET_CLASS, IDC_HAND, WINDOW_EX_STYLE::default(), 1)?;
            let backdrop = create(BACKDROP_CLASS, IDC_ARROW, WINDOW_EX_STYLE::default(), 1)?;
            // All but invisible: a wholly clear window would let the pointer through.
            // SAFETY: our own layered window.
            unsafe { SetLayeredWindowAttributes(backdrop, COLORREF(0), 1, LWA_ALPHA) }
                .map_err(|error| Error::Window(error.to_string()))?;
            let mut lines = [HWND::default(); LINES];
            for line in &mut lines {
                *line = create(LINE_CLASS, IDC_ARROW, WS_EX_TRANSPARENT, 1)?;
            }
            Ok(([bubble, subtitle, reset, backdrop], lines))
        });
    let ([window, subtitle_window, reset_window, backdrop], lines) = match windows {
        Ok(windows) => windows,
        Err(error) => {
            let _ = made.send(Err(error));
            return;
        }
    };
    STATE.set(Some(State {
        window,
        target: handle(target),
        report,
        place,
        status: Status::default(),
        side: 0,
        press: None,
        focus: None,
        gone: false,
        hidden_since: None,
        key: None,
        subtitle_window,
        subtitle: Subtitle::default(),
        asked,
        drawn: None,
        bubble_on: false,
        popup: HWND::default(),
        backdrop,
        drawing: None,
        asked_drawing,
        drag: None,
        lines,
        lines_drawn: [None; LINES],
        subtitle_layer: Layer::default(),
        reset_layer: Layer::default(),
        framed_before: false,
        fading: false,
        reset_window,
        reset_drawn: None,
        reset_hovered: false,
    }));
    let _ = made.send(Ok(
        [window, subtitle_window, reset_window, backdrop].map(|window| window.0 as isize)
    ));
    // SAFETY: the hooks call `happened` on this thread, from its message loop, and are
    // removed before it ends. Out of context: nothing is loaded into the other program.
    unsafe {
        let hooks = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
        ]
        .map(|(first, last)| {
            SetWinEventHook(
                first,
                last,
                None,
                Some(happened),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        });
        SetTimer(Some(window), 1, LOOK_EVERY, None);
        SetTimer(Some(window), KEY_TIMER, KEY_EVERY, None);
        follow(window);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        for hook in hooks {
            let _ = UnhookWinEvent(hook);
        }
        let _ = DestroyWindow(subtitle_window);
        let _ = DestroyWindow(reset_window);
        let _ = DestroyWindow(backdrop);
        for line in lines {
            let _ = DestroyWindow(line);
        }
    }
    STATE.set(None);
}

/// Draws the bubble `side` pixels wide into its window.
fn paint(window: HWND, side: i32, status: Status) {
    show(window, (side, side), &pixels(side, status), 255);
}

/// How a layered window is laid over the screen, `alpha` of it as a whole.
fn blended(alpha: u8) -> BLENDFUNCTION {
    BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
    }
}

/// Changes only how solid what a layered window holds is.
fn fade_to(window: HWND, alpha: u8) -> bool {
    // SAFETY: our own window; nothing but the blending is given.
    let changed = unsafe {
        UpdateLayeredWindow(
            window,
            None,
            None,
            None,
            None,
            None,
            COLORREF(0),
            Some(&blended(alpha)),
            ULW_ALPHA,
        )
    };
    changed.is_ok()
}

/// Puts `drawn`, `width` x `height` premultiplied BGRA, into a layered window.
fn show(window: HWND, (width, height): (i32, i32), drawn: &[u8], alpha: u8) {
    if drawn.len() != (width * height * 4).max(0) as usize {
        return;
    }
    // SAFETY: the bitmap is `width` x `height` of 4 bytes, as many as `drawn` holds;
    // everything made here is freed here.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        if let Ok(bitmap) =
            CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        {
            std::ptr::copy_nonoverlapping(drawn.as_ptr(), bits.cast::<u8>(), drawn.len());
            let before = SelectObject(memory, bitmap.into());
            let blend = blended(alpha);
            // A failure leaves the old drawing, which the next one replaces.
            let _ = UpdateLayeredWindow(
                window,
                Some(screen),
                None,
                Some(&SIZE {
                    cx: width,
                    cy: height,
                }),
                Some(memory),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            SelectObject(memory, before);
            let _ = DeleteObject(bitmap.into());
        }
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
    }
}

fn owner(window: HWND, target: HWND) -> Owner {
    let process = process_of(window);
    if process == std::process::id() {
        Owner::App
    } else if process == process_of(target) {
        Owner::Game
    } else {
        Owner::Other
    }
}

/// Takes a look at the key, `None` while it is not watched, and reports a press.
fn key_seen(down: Option<bool>) {
    let Some(now) = state() else {
        return;
    };
    change(|state| state.key = down);
    // Only a change from up to down, so one held does not repeat.
    if now.key == Some(false) && down == Some(true) {
        (now.report)(Event::KeyPressed);
    }
}

/// The key is read, not registered with Windows: a game in front may switch registered keys
/// off. It is watched while the bubble shows.
fn look_at_key(window: HWND) {
    // SAFETY: any value is accepted; the key state needs no window.
    let down = unsafe {
        IsWindowVisible(window)
            .as_bool()
            .then(|| GetAsyncKeyState(i32::from(KEY.0)) < 0)
    };
    key_seen(down);
}

/// Shows, hides and places the windows as the game and the focus are now.
fn follow(window: HWND) {
    let Some(now) = state() else {
        return;
    };
    let hide = || {
        [window, now.subtitle_window, now.reset_window, now.backdrop]
            .into_iter()
            .chain(now.lines)
            .for_each(hide_window);
        change(|state| {
            state.subtitle_layer.put_away();
            state.reset_layer.put_away();
        });
        keep_time(false);
    };
    // SAFETY: any value is accepted. A minimised window still counts as visible.
    let hidden = !unsafe { IsWindowVisible(now.target) }.as_bool();
    let since = hidden.then(|| now.hidden_since.unwrap_or_else(Instant::now));
    change(|state| state.hidden_since = since);
    if !alive(now.target) || since.is_some_and(|since| since.elapsed() >= HIDDEN_FOR) {
        change(|state| state.gone = true);
        hide();
        if !now.gone {
            (now.report)(Event::Gone);
        }
        return;
    }
    if hidden {
        return hide();
    }
    // Back: it may be told of again.
    change(|state| state.gone = false);
    // SAFETY: no arguments.
    let focused = unsafe { GetForegroundWindow() };
    // No window has the focus for a moment while it changes hands.
    let focus = if focused.is_invalid() {
        now.focus
    } else {
        Some(owner(focused, now.target))
    };
    if focus != now.focus {
        change(|state| state.focus = focus);
        if let Some(focus) = focus {
            (now.report)(Event::Focus(focus));
        }
    }
    // SAFETY: any value is accepted.
    let side = geometry::side(unsafe { GetDpiForWindow(now.target) });
    if side != now.side {
        paint(window, side, now.status);
        change(|state| state.side = side);
    }
    // SAFETY: as above.
    let minimised = unsafe { IsIconic(now.target) }.as_bool();
    let exclusive = screen::full_screen(now.target.0 as isize) == Some(true);
    follow_subtitle(minimised, exclusive);
    let shown = geometry::shown(focus.unwrap_or(Owner::Other), minimised, exclusive);
    if !(now.bubble_on && shown) {
        // SAFETY: our own window.
        let _ = unsafe { ShowWindow(window, SW_HIDE) };
        return;
    }
    let Some(frame) = frame_of(now.target) else {
        return;
    };
    // While dragged it is where the pointer puts it.
    if dragged(&now, window) {
        return;
    }
    let (left, top) = geometry::corner(frame, side, now.place);
    // SAFETY: our own window.
    let _ = unsafe {
        SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            left,
            top,
            side,
            side,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    };
}

fn dragged(now: &State, window: HWND) -> bool {
    now.press
        .is_some_and(|press| press.dragging && press.window == window)
}

/// The window ours go right under: the popup, which they must not cover, or else the top.
fn under(popup: HWND) -> HWND {
    if popup.0.is_null() {
        HWND_TOPMOST
    } else {
        popup
    }
}

/// Puts `window` right under `after` with its corner `at`; hidden unless `seen`.
fn put(window: HWND, after: HWND, at: (i32, i32), size: (i32, i32), seen: bool) {
    let flags = if seen {
        SWP_NOACTIVATE | SWP_SHOWWINDOW
    } else {
        SWP_NOACTIVATE
    };
    // SAFETY: our own window.
    let _ = unsafe { SetWindowPos(window, Some(after), at.0, at.1, size.0, size.1, flags) };
    if !seen {
        hide_window(window);
    }
}

fn hide_window(window: HWND) {
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(window, SW_HIDE) };
}

/// Steps the window's picture towards `target` and shows that; true while it is still moving.
/// What is not to be seen is hidden at once, and only put where it belongs.
fn present(
    window: HWND,
    after: HWND,
    layer: &mut Layer,
    target: Option<Shot>,
    seen: bool,
    turn: bool,
    times: Times,
) -> bool {
    if !seen {
        layer.put_away();
        match target {
            Some(shot) => {
                let size = (shot.picture.width, shot.picture.height);
                put(window, after, shot.at, size, false);
            }
            None => hide_window(window),
        }
        return false;
    }
    let Some(frame) = layer.step(target, turn, times, Instant::now()) else {
        hide_window(window);
        return false;
    };
    let size = (frame.shot.picture.width, frame.shot.picture.height);
    if frame.redraw {
        show(window, size, &frame.shot.picture.pixels, frame.alpha);
    } else {
        fade_to(window, frame.alpha);
    }
    put(window, after, frame.shot.at, size, true);
    frame.moving
}

/// The box or frame wanted now, drawn anew only if it changed.
fn subtitle_shot(now: &State, frame: Rect, dpi: u32) -> Option<Shot> {
    let subtitle = &now.subtitle;
    let framed = !now.popup.0.is_null();
    if !(subtitle.on && (framed || !subtitle.blocks.is_empty())) {
        return None;
    }
    let slot = subtitle::slot(frame, subtitle, dpi);
    let look = Look {
        width: slot.right - slot.left,
        align: subtitle.align,
        framed,
        downward: slot.downward,
    };
    let kept = now
        .drawn
        .as_ref()
        .filter(|drawn| drawn.blocks == subtitle.blocks && drawn.look == look && drawn.dpi == dpi);
    let picture = match kept {
        Some(drawn) => drawn.picture.clone(),
        None => {
            let painted = with_painter(|painter| painter.paint(&subtitle.blocks, &look, dpi));
            let picture = Rc::new(painted?);
            let drawn = Drawn {
                blocks: subtitle.blocks.clone(),
                look,
                dpi,
                picture: picture.clone(),
            };
            change(|state| state.drawn = Some(drawn));
            picture
        }
    };
    let size = (picture.width, picture.height);
    let at = subtitle::corner(frame, slot, subtitle.align, size);
    Some(Shot { picture, at })
}

/// The button, wanted while a dragged box can be dragged.
fn reset_shot(now: &State, frame: Rect, boxed: &Shot, dpi: u32) -> Option<Shot> {
    if now.popup.0.is_null() || now.subtitle.dragged.is_none() {
        return None;
    }
    let side = geometry::reset_side(dpi);
    let wanted = (side, now.reset_hovered);
    let picture = match &now.reset_drawn {
        Some((drawn, picture)) if *drawn == wanted => picture.clone(),
        _ => {
            let painted = with_painter(|painter| painter.reset_icon(side, wanted.1));
            let picture = Rc::new(painted?);
            let drawn = (wanted, picture.clone());
            change(|state| state.reset_drawn = Some(drawn));
            picture
        }
    };
    let (left, top) = boxed.at;
    let boxed = Rect {
        left,
        top,
        right: left + boxed.picture.width,
        bottom: top + boxed.picture.height,
    };
    let covered = rect_of(now.popup);
    let at = subtitle::reset_corner(boxed, side, covered, dpi);
    let at = (
        at.0,
        at.1.clamp(frame.top, (frame.bottom - side).max(frame.top)),
    );
    Some(Shot { picture, at })
}

/// The subtitle, its button and the clear window under them, as they are wanted now.
fn follow_subtitle(minimised: bool, exclusive: bool) {
    let Some(now) = state() else {
        return;
    };
    let window = now.subtitle_window;
    let draggable = !now.popup.0.is_null();
    let focus = now.focus.unwrap_or(Owner::Other);
    let seen = geometry::subtitle_shown(focus, minimised, exclusive, draggable);
    let frame = frame_of(now.target);
    // SAFETY: any value is accepted.
    let dpi = unsafe { GetDpiForWindow(now.target) };
    let drawing = now.drawing.as_ref().filter(|_| draggable);
    if let (Some(drawing), Some(frame)) = (drawing, frame) {
        return follow_drawing(&now, drawing, frame, dpi, seen);
    }
    now.lines.into_iter().for_each(hide_window);
    let shot = frame.and_then(|frame| subtitle_shot(&now, frame, dpi));
    let wanted = shot.is_some();
    let top = under(now.popup);
    let mut layers = (now.subtitle_layer.clone(), now.reset_layer.clone());
    let mut moving = false;
    if dragged(&now, window) {
        // It is where the pointer puts it: only a new picture is put in it.
        if let Some(shot) = &shot {
            let size = (shot.picture.width, shot.picture.height);
            show(window, size, &shot.picture.pixels, 255);
        }
        layers.1.put_away();
        hide_window(now.reset_window);
    } else {
        let button = frame
            .zip(shot.as_ref())
            .and_then(|(frame, shot)| reset_shot(&now, frame, shot, dpi));
        let placed = button.is_some();
        // The button first and the frame right under it, so that the frame never covers it.
        moving |= present(
            now.reset_window,
            top,
            &mut layers.1,
            button,
            seen,
            true,
            BUTTON_TIMES,
        );
        // Hidden ones are ordered too, so that they are right when they show.
        // SAFETY: our own window.
        let fading = unsafe { IsWindowVisible(now.reset_window) }.as_bool();
        let after = if placed || fading {
            now.reset_window
        } else {
            top
        };
        let times = if draggable { FRAME_TIMES } else { TEXT_TIMES };
        // A box turns into a frame and back; one text takes another's place at once.
        let turn = draggable != now.framed_before;
        moving |= present(window, after, &mut layers.0, shot, seen, turn, times);
        change(|state| state.framed_before = draggable);
    }
    change(|state| (state.subtitle_layer, state.reset_layer) = layers);
    // The clear window, under everything of ours that was placed: hidden ones too, so that
    // they are already over it when they show.
    match frame.filter(|_| draggable) {
        Some(frame) => {
            // SAFETY: our own windows.
            let shows = |ours: HWND| unsafe { IsWindowVisible(ours) }.as_bool();
            let lowest = if wanted || shows(window) {
                window
            } else if shows(now.reset_window) {
                now.reset_window
            } else {
                top
            };
            let size = (frame.right - frame.left, frame.bottom - frame.top);
            let at = (frame.left, frame.top);
            put(now.backdrop, lowest, at, size, seen);
        }
        None => hide_window(now.backdrop),
    }
    keep_time(moving);
}

/// The borders of the areas right under the popup and the dimming clear window under them; the
/// subtitle and its button are put away, as they would cover what is being drawn.
fn follow_drawing(now: &State, drawing: &Drawing, frame: Rect, dpi: u32, seen: bool) {
    [now.subtitle_window, now.reset_window]
        .into_iter()
        .for_each(hide_window);
    change(|state| {
        state.subtitle_layer.put_away();
        state.reset_layer.put_away();
        state.framed_before = false;
    });
    keep_time(false);
    let mut after = under(now.popup);
    let mut drawn = now.lines_drawn;
    let lines = drawing::lines(frame, drawing, now.drag, dpi);
    for ((window, line), drawn) in now.lines.into_iter().zip(lines).zip(&mut drawn) {
        let Some(line) = line else {
            hide_window(window);
            continue;
        };
        let rect = line.rect;
        let size = (rect.right - rect.left, rect.bottom - rect.top);
        // A strip only moved keeps its picture.
        let strip = (size, line.colour, line.dashes);
        if *drawn != Some(strip) {
            show(window, size, &line.pixels(), 255);
            *drawn = Some(strip);
        }
        put(window, after, (rect.left, rect.top), size, seen);
        after = window;
    }
    change(|state| state.lines_drawn = drawn);
    let size = (frame.right - frame.left, frame.bottom - frame.top);
    put(now.backdrop, after, (frame.left, frame.top), size, seen);
}

/// Starts, changes or ends the drawing of areas.
fn set_drawing() {
    let Some(now) = state() else {
        return;
    };
    let asked = now
        .asked_drawing
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    let alpha = if asked.is_some() { DIMMED } else { 1 };
    // SAFETY: our own layered window.
    let _ = unsafe { SetLayeredWindowAttributes(now.backdrop, COLORREF(0), alpha, LWA_ALPHA) };
    if asked.is_none() && now.drag.is_some() {
        change(|state| state.drag = None);
        // SAFETY: releasing a capture not held does nothing.
        let _ = unsafe { ReleaseCapture() };
    }
    change(|state| state.drawing = asked);
    follow(now.window);
}

/// A mouse message of the clear window while the areas are drawn: `point` is of the window
/// it covers.
fn draw_with(message: u32, point: (i32, i32)) {
    let Some(now) = state() else {
        return;
    };
    match message {
        WM_LBUTTONDOWN => {
            change(|state| state.drag = Some((point, point)));
            // SAFETY: our own window.
            unsafe { SetCapture(now.backdrop) };
        }
        WM_MOUSEMOVE => {
            let Some((from, _)) = now.drag else {
                return;
            };
            change(|state| state.drag = Some((from, point)));
            follow(now.window);
        }
        WM_LBUTTONUP => {
            let Some((from, _)) = now.drag else {
                return;
            };
            change(|state| state.drag = None);
            // SAFETY: releasing a capture not held does nothing.
            let _ = unsafe { ReleaseCapture() };
            let mut client = RECT::default();
            // SAFETY: `client` outlives the call.
            if unsafe { GetClientRect(now.backdrop, &mut client) }.is_ok() {
                (now.report)(Event::AreaDragged {
                    from,
                    to: point,
                    size: (client.right, client.bottom),
                });
            }
            follow(now.window);
        }
        _ => {}
    }
}

/// The two signed halves of a mouse message's place.
fn point_of(packed: u32) -> (i32, i32) {
    (
        i32::from((packed & 0xFFFF) as u16 as i16),
        i32::from((packed >> 16) as u16 as i16),
    )
}

/// Runs the timer of fading only while something fades.
fn keep_time(moving: bool) {
    let Some(now) = state() else {
        return;
    };
    if moving == now.fading {
        return;
    }
    change(|state| state.fading = moving);
    // SAFETY: our own window.
    unsafe {
        if moving {
            SetTimer(Some(now.window), FADE_TIMER, FADE_EVERY, None);
        } else {
            let _ = KillTimer(Some(now.window), FADE_TIMER);
        }
    }
}

/// The painter of this thread, made at the first drawing. None if it cannot be made.
fn with_painter<T>(draw: impl FnOnce(&mut Painter) -> Option<T>) -> Option<T> {
    PAINTER.with_borrow_mut(|painter| {
        if painter.is_none() {
            *painter = Painter::new();
        }
        draw(painter.as_mut()?)
    })
}

/// The popup is open (`popup` is its window) or closed (null).
fn set_popup(popup: HWND) {
    let Some(now) = state() else {
        return;
    };
    let window = now.subtitle_window;
    let through = WS_EX_TRANSPARENT.0 as isize;
    let draggable = !popup.0.is_null();
    // SAFETY: our own window; only whether clicks pass through changes.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        let style = if draggable {
            style & !through
        } else {
            style | through
        };
        SetWindowLongPtrW(window, GWL_EXSTYLE, style);
    }
    change(|state| state.popup = popup);
    // One being dragged as it stops being draggable is let go where it was.
    if !draggable && now.press.is_some_and(|press| press.window == window) {
        change(|state| state.press = None);
        // SAFETY: releasing a capture not held does nothing.
        let _ = unsafe { ReleaseCapture() };
    }
    follow(now.window);
}

/// The button was pressed: the box goes back to where it lies by itself.
fn put_back() {
    let Some(now) = state() else {
        return;
    };
    // The button goes: the pointer is no longer on it.
    change(|state| {
        state.subtitle.dragged = None;
        state.reset_hovered = false;
    });
    (now.report)(Event::SubtitleMoved(None));
    follow(now.window);
}

/// Draws the button with or without its rim, and asks to be told when the pointer leaves.
fn hover(hovered: bool) {
    let Some(now) = state() else {
        return;
    };
    if now.reset_hovered == hovered {
        return;
    }
    change(|state| state.reset_hovered = hovered);
    if hovered {
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: now.reset_window,
            dwHoverTime: 0,
        };
        // SAFETY: `track` says its size and outlives the call. Unwatched, the rim stays
        // until the button is next hidden.
        let _ = unsafe { TrackMouseEvent(&mut track) };
    }
    follow(now.window);
}

/// Where the pointer was when the message being handled was made.
fn message_point() -> (i32, i32) {
    // SAFETY: no arguments.
    point_of(unsafe { GetMessagePos() })
}

fn button_down(window: HWND) {
    // The button and the clear window are pressed, never dragged.
    if state().is_some_and(|now| now.reset_window == window || now.backdrop == window) {
        return;
    }
    let Some(rect) = rect_of(window) else {
        return;
    };
    let press = Press {
        window,
        from: message_point(),
        corner: (rect.left, rect.top),
        dragging: false,
    };
    change(|state| state.press = Some(press));
    // SAFETY: our own window.
    unsafe { SetCapture(window) };
}

fn pointer_moved(window: HWND) {
    if state().is_some_and(|now| now.reset_window == window) {
        return hover(true);
    }
    let Some(press) = state().and_then(|state| state.press) else {
        return;
    };
    let now = message_point();
    if !press.dragging && !geometry::is_drag(press.from, now) {
        return;
    }
    change(|state| {
        state.press = Some(Press {
            dragging: true,
            ..press
        })
    });
    // SAFETY: our own window.
    let _ = unsafe {
        SetWindowPos(
            window,
            None,
            press.corner.0 + now.0 - press.from.0,
            press.corner.1 + now.1 - press.from.1,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

fn button_up(window: HWND) {
    let Some(now) = state() else {
        return;
    };
    if window == now.reset_window {
        return put_back();
    }
    if window == now.backdrop {
        return (now.report)(Event::ClickedOutside);
    }
    let Some(press) = now.press else {
        return;
    };
    change(|state| state.press = None);
    // SAFETY: releasing a capture not held does nothing.
    let _ = unsafe { ReleaseCapture() };
    let bubble = window == now.window;
    if !press.dragging {
        // A click on the subtitle says nothing.
        if bubble {
            (now.report)(Event::Clicked);
        }
        return;
    }
    if let (Some(frame), Some(rect)) = (frame_of(now.target), rect_of(window)) {
        let corner = (rect.left, rect.top);
        if bubble {
            let place = geometry::place(frame, now.side, corner);
            change(|state| state.place = place);
            (now.report)(Event::Moved(place));
        } else {
            // SAFETY: any value is accepted.
            let dpi = unsafe { GetDpiForWindow(now.target) };
            let kept = subtitle::anchor(frame, rect, &now.subtitle, dpi);
            change(|state| state.subtitle.dragged = kept);
            (now.report)(Event::SubtitleMoved(kept));
        }
    }
    follow(now.window);
}

/// True of the clear window while the areas are drawn on it: only with the popup open.
fn drawn_on(window: HWND) -> bool {
    state().is_some_and(|now| {
        now.backdrop == window && now.drawing.is_some() && !now.popup.0.is_null()
    })
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        // A click must leave the focus where it is.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_RBUTTONUP if drawn_on(window) => {
            draw_with(message, point_of(lparam.0 as u32));
        }
        WM_SETCURSOR if drawn_on(window) => {
            // SAFETY: a cursor of the system, and it is only set.
            unsafe {
                if let Ok(cross) = LoadCursorW(None, IDC_CROSS) {
                    SetCursor(Some(cross));
                }
            }
            return LRESULT(1);
        }
        SHOW_DRAWING => set_drawing(),
        WM_LBUTTONDOWN => button_down(window),
        WM_MOUSEMOVE => pointer_moved(window),
        WM_LBUTTONUP => button_up(window),
        WM_RBUTTONUP if state().is_some_and(|now| now.backdrop == window) => button_up(window),
        // Only the button asks for it.
        WM_MOUSELEAVE => hover(false),
        WM_TIMER if wparam.0 == KEY_TIMER => look_at_key(window),
        WM_TIMER => follow(window),
        SHOW_SUBTITLE => {
            if let Some(now) = state() {
                let asked = now.asked.lock().unwrap_or_else(PoisonError::into_inner);
                let asked = asked.clone();
                change(|state| state.subtitle = asked);
                follow(now.window);
            }
        }
        SET_POPUP => set_popup(handle(wparam.0 as isize)),
        SET_BUBBLE => {
            change(|state| state.bubble_on = wparam.0 == 1);
            if let Some(now) = state() {
                follow(now.window);
            }
        }
        SHOW_STATUS => {
            let changed = STATUSES.get(wparam.0).copied();
            let now = state().filter(|now| changed.is_some_and(|status| status != now.status));
            // Told after every subtitle: drawn only when the dot changes.
            if let (Some(now), Some(status)) = (now, changed) {
                change(|state| state.status = status);
                if now.side > 0 {
                    paint(window, now.side, status);
                }
            }
        }
        // The thread ends with the bubble, not with the others.
        WM_DESTROY if state().is_some_and(|now| now.window == window) => {
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    LRESULT(0)
}

unsafe extern "system" fn happened(
    _: HWINEVENTHOOK,
    event: u32,
    source: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let Some(now) = state() else {
        return;
    };
    // Carets and pointers move all the time: only the window's own moves matter.
    let moved = event == EVENT_OBJECT_LOCATIONCHANGE;
    if moved && (object != OBJID_WINDOW.0 || source != now.target) {
        return;
    }
    follow(now.window);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A failure here would leave whatever fades unseen.
    #[test]
    fn how_solid_a_drawn_window_is_can_be_changed_by_itself() {
        let window = create(RESET_CLASS, IDC_HAND, WINDOW_EX_STYLE::default(), 2).unwrap();
        show(window, (2, 2), &[0; 16], 0);
        assert!(fade_to(window, 128));
        assert!(fade_to(window, 255));
        // SAFETY: made just above, on this thread.
        unsafe { DestroyWindow(window) }.unwrap();
    }

    #[test]
    fn a_press_of_the_key_is_told_once_and_only_while_watched() {
        let told = Rc::new(RefCell::new(Vec::new()));
        let heard = told.clone();
        STATE.set(Some(State {
            window: HWND::default(),
            target: HWND::default(),
            report: Rc::new(move |event| heard.borrow_mut().push(event)),
            place: Place::default(),
            status: Status::default(),
            side: 0,
            press: None,
            focus: None,
            gone: false,
            hidden_since: None,
            key: None,
            subtitle_window: HWND::default(),
            subtitle: Subtitle::default(),
            asked: Arc::default(),
            drawn: None,
            bubble_on: false,
            popup: HWND::default(),
            backdrop: HWND::default(),
            drawing: None,
            asked_drawing: Arc::default(),
            drag: None,
            lines: [HWND::default(); LINES],
            lines_drawn: [None; LINES],
            subtitle_layer: Layer::default(),
            reset_layer: Layer::default(),
            framed_before: false,
            fading: false,
            reset_window: HWND::default(),
            reset_drawn: None,
            reset_hovered: false,
        }));
        let presses_after = |looks: &[Option<bool>]| {
            looks.iter().for_each(|&down| key_seen(down));
            told.borrow().len()
        };
        // Held already when the watching starts: not a press.
        assert_eq!(presses_after(&[Some(true), Some(true)]), 0);
        assert_eq!(presses_after(&[Some(false), Some(true), Some(true)]), 1);
        assert_eq!(presses_after(&[Some(false), Some(true)]), 2);
        // Let go and pressed again while not watched.
        assert_eq!(presses_after(&[Some(false), None, Some(true)]), 2);
        assert!(told.borrow().iter().all(|&e| e == Event::KeyPressed));
        STATE.set(None);
    }

    /// A visible window of our own stands for the game.
    fn target() -> HWND {
        let window = create(RESET_CLASS, IDC_HAND, WINDOW_EX_STYLE::default(), 1).unwrap();
        show(window, (400, 300), &[0; 400 * 300 * 4], 0);
        // SAFETY: made just above, on this thread.
        unsafe {
            SetWindowPos(
                window,
                Some(HWND_TOPMOST),
                100,
                100,
                400,
                300,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )
        }
        .unwrap();
        window
    }

    fn post_mouse(window: isize, message: u32, (x, y): (i32, i32)) {
        let point = LPARAM(((y << 16) | (x & 0xFFFF)) as isize);
        // SAFETY: the message carries numbers only.
        unsafe { PostMessageW(Some(handle(window)), message, WPARAM(0), point) }.unwrap();
    }

    #[test]
    fn a_drag_on_the_game_draws_an_area_while_drawing_and_is_a_click_otherwise() {
        let game = target();
        let (told, heard) = mpsc::channel();
        let over = OverGame::start(game.0 as isize, Place::default(), move |event| {
            let _ = told.send(event);
        })
        .unwrap();
        let next = || loop {
            match heard.recv_timeout(Duration::from_secs(5)).unwrap() {
                Event::Focus(_) => {}
                event => return event,
            }
        };
        let clear = over.backdrop_window();
        over.set_popup(Some(game.0 as isize));
        over.set_drawing(Some(Drawing {
            areas: [Some([0.1, 0.1, 0.5, 0.5]), None],
            chosen: 0,
            colours: [[255, 0, 0], [0, 0, 255]],
        }));
        // Neither button closes the popup while drawing.
        post_mouse(clear, WM_RBUTTONUP, (10, 10));
        post_mouse(clear, WM_LBUTTONDOWN, (40, 30));
        post_mouse(clear, WM_MOUSEMOVE, (200, 150));
        post_mouse(clear, WM_LBUTTONUP, (200, 150));
        let Event::AreaDragged { from, to, size } = next() else {
            panic!("no area was told");
        };
        assert_eq!((from, to), ((40, 30), (200, 150)));
        assert!(size.0 >= 400 && size.1 >= 300, "{size:?}");
        // A popup that has closed draws nothing, also before it is told the drawing is over.
        over.set_popup(None);
        post_mouse(clear, WM_LBUTTONDOWN, (40, 30));
        post_mouse(clear, WM_LBUTTONUP, (40, 30));
        assert_eq!(next(), Event::ClickedOutside);
        over.set_popup(Some(game.0 as isize));
        over.set_drawing(None);
        post_mouse(clear, WM_LBUTTONDOWN, (40, 30));
        post_mouse(clear, WM_LBUTTONUP, (40, 30));
        assert_eq!(next(), Event::ClickedOutside);
        drop(over);
        // SAFETY: made above, on this thread.
        unsafe { DestroyWindow(game) }.unwrap();
    }
}
