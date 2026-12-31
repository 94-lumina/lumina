//! One window through Windows Graphics Capture.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    time::{Duration, Instant},
};

use lumina_core::{image::Bgr, reading::runner::FrameSource, regions::Region};
use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{IsIconic, IsWindow},
};
use windows_capture::{
    capture::{CaptureControl, Context, GraphicsCaptureApiHandler},
    frame::Frame as Arrived,
    graphics_capture_api::InternalCaptureControl,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
    window::Window,
};

use crate::{
    kept::Kept,
    picture::{needed, picture, Frame},
    Error, Result,
};

/// A game sends frames at its own rate; more than this many are never looked at.
const INTERVAL: Duration = Duration::from_millis(100);

type Fault = Box<dyn std::error::Error + Send + Sync>;

/// Sessions begun, each of which Windows may mark with its yellow border.
#[cfg(test)]
static SESSIONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[derive(Default)]
struct Shared {
    kept: Kept,
    closed: AtomicBool,
    wanted: Mutex<Option<Vec<Option<Region>>>>,
}

/// A thread that died holding a lock left nothing half done that matters: the next frame
/// replaces it.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Handler {
    shared: Arc<Shared>,
    /// Frames closer together than this are dropped, where Windows cannot be told to
    /// send fewer.
    gap: Option<Duration>,
    taken: Option<Instant>,
}

impl GraphicsCaptureApiHandler for Handler {
    type Flags = (Arc<Shared>, Option<Duration>);
    type Error = Fault;

    fn new(context: Context<Self::Flags>) -> std::result::Result<Self, Fault> {
        let (shared, gap) = context.flags;
        Ok(Self {
            shared,
            gap,
            taken: None,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Arrived,
        _: InternalCaptureControl,
    ) -> std::result::Result<(), Fault> {
        if let (Some(gap), Some(taken)) = (self.gap, self.taken) {
            if taken.elapsed() < gap {
                return Ok(());
            }
        }
        self.taken = Some(Instant::now());
        let (device, context) = (frame.device(), frame.device_context());
        self.shared
            .kept
            .take(device, context, frame.as_raw_texture())?;
        Ok(())
    }

    fn on_closed(&mut self) -> std::result::Result<(), Fault> {
        self.shared.closed.store(true, Ordering::Release);
        Ok(())
    }
}

/// What others may ask of a capture while the reader has it.
#[derive(Clone)]
pub struct Viewer {
    window: isize,
    shared: Arc<Shared>,
}

impl Viewer {
    /// Which areas are looked at, so that no more of a frame is converted; None for the
    /// whole picture.
    pub fn set_wanted(&self, areas: Option<Vec<Option<Region>>>) {
        *lock(&self.shared.wanted) = areas;
    }

    /// True once the window is gone for good.
    pub fn lost(&self) -> bool {
        self.shared.closed.load(Ordering::Acquire) || !alive(self.window)
    }

    /// The whole newest picture; None while the window is gone, minimised or has sent
    /// nothing yet.
    pub fn snapshot(&self) -> Option<Bgr> {
        self.newest(None)
    }

    /// The window is there and not minimised: a minimised one sends no frames, and the last
    /// one would be read for ever.
    fn seen(&self) -> bool {
        // SAFETY: as IsWindow, IsIconic accepts any value.
        !self.lost() && !unsafe { IsIconic(handle(self.window)) }.as_bool()
    }

    fn newest(&self, wanted: Option<&[Option<Region>]>) -> Option<Bgr> {
        if !self.seen() {
            return None;
        }
        let read = self.shared.kept.read(|size| needed(size, wanted))?;
        let frame = Frame {
            width: read.size.0,
            height: read.size.1,
            part: read.part,
            bgra: &read.bgra,
        };
        picture(&frame, wanted)
    }
}

/// The pictures of one window, until it is dropped.
pub struct Capture {
    viewer: Viewer,
    control: Option<CaptureControl<Handler, Fault>>,
}

impl Capture {
    /// `window` is an id from `list`.
    pub fn start(window: isize) -> Result<Self> {
        if !alive(window) {
            return Err(Error::NoWindow);
        }
        let shared = Arc::new(Shared::default());
        let control = session(window, &shared)?;
        Ok(Self {
            viewer: Viewer { window, shared },
            control: Some(control),
        })
    }

    pub fn viewer(&self) -> Viewer {
        self.viewer.clone()
    }
}

fn handle(window: isize) -> HWND {
    HWND(window as *mut std::ffi::c_void)
}

fn alive(window: isize) -> bool {
    // SAFETY: IsWindow accepts any value and only says whether it names a window.
    unsafe { IsWindow(Some(handle(window))) }.as_bool()
}

/// Older Windows cannot hide the border or limit the frames; then both are left.
fn session(window: isize, shared: &Arc<Shared>) -> Result<CaptureControl<Handler, Fault>> {
    #[cfg(test)]
    SESSIONS.fetch_add(1, Ordering::Relaxed);
    begin(
        window,
        (shared.clone(), None),
        DrawBorderSettings::WithoutBorder,
        MinimumUpdateIntervalSettings::Custom(INTERVAL),
    )
    .or_else(|_| {
        begin(
            window,
            (shared.clone(), Some(INTERVAL)),
            DrawBorderSettings::Default,
            MinimumUpdateIntervalSettings::Default,
        )
    })
}

fn begin(
    window: isize,
    flags: (Arc<Shared>, Option<Duration>),
    border: DrawBorderSettings,
    interval: MinimumUpdateIntervalSettings,
) -> Result<CaptureControl<Handler, Fault>> {
    let settings = Settings::new(
        Window::from_raw_hwnd(window as *mut std::ffi::c_void),
        CursorCaptureSettings::WithoutCursor,
        border,
        SecondaryWindowSettings::Default,
        interval,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        flags,
    );
    Handler::start_free_threaded(settings).map_err(|error| Error::Capture(error.to_string()))
}

impl FrameSource for Capture {
    /// The newest picture, only the wanted areas of it filled.
    fn frame(&mut self) -> Option<Bgr> {
        let wanted = lock(&self.viewer.shared.wanted).clone();
        // With every area off there is nothing to look at, and `needed` says so.
        self.viewer.newest(wanted.as_deref())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(control) = self.control.take() {
            // The capture thread is ending either way.
            let _ = control.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::{
        core::w,
        Win32::{
            Foundation::{COLORREF, RECT},
            Graphics::Gdi::{CreateSolidBrush, DeleteObject, FillRect, GetDC, ReleaseDC},
            UI::WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, SetWindowPos, HWND_BOTTOM, SWP_NOACTIVATE,
                SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
                WS_POPUP,
            },
        },
    };

    use std::thread;

    use super::*;

    /// Behind every other window and never active. It has to be on the screen: Windows
    /// gives no steady picture of one outside it.
    fn hidden_window() -> HWND {
        // SAFETY: a window of this test's own, destroyed by the test.
        unsafe {
            let window = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("lumina capture test"),
                WS_POPUP,
                0,
                0,
                400,
                200,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
            SetWindowPos(window, Some(HWND_BOTTOM), 0, 0, 0, 0, flags).unwrap();
            window
        }
    }

    /// Red above, green below, once: no further frame comes of it.
    fn paint(window: HWND) {
        // SAFETY: a window of this test's own; what is made here is freed here.
        unsafe {
            let dc = GetDC(Some(window));
            for (top, colour) in [(0, 0x0000ff), (100, 0x00ff00)] {
                let brush = CreateSolidBrush(COLORREF(colour));
                let half = RECT {
                    left: 0,
                    top,
                    right: 400,
                    bottom: top + 100,
                };
                FillRect(dc, &half, brush);
                let _ = DeleteObject(brush.into());
            }
            ReleaseDC(Some(window), dc);
        }
    }

    /// The colour in the middle of the picture at `down` of its height.
    fn colour(picture: Option<Bgr>, down: f64) -> Option<Vec<u8>> {
        let picture = picture?;
        let row = (picture.height as f64 * down) as usize;
        Some(picture.pixel(picture.width / 2, row).to_vec())
    }

    #[test]
    fn a_still_window_is_read_anywhere_by_one_session() {
        const RED: [u8; 3] = [0, 0, 255];
        const GREEN: [u8; 3] = [0, 255, 0];
        let top = Some([0.0, 0.1, 1.0, 0.2]);
        let bottom = Some([0.0, 0.7, 1.0, 0.2]);
        let window = hidden_window();
        paint(window);
        // For Windows to have taken in what was painted.
        thread::sleep(Duration::from_millis(300));
        let mut capture = Capture::start(window.0 as isize).unwrap();
        let viewer = capture.viewer();
        let mut look = |areas: Vec<Option<Region>>, down: f64| {
            viewer.set_wanted(Some(areas));
            colour(capture.frame(), down)
        };
        let started = Instant::now();
        while look(vec![bottom], 0.8).is_none() {
            assert!(started.elapsed() < Duration::from_secs(5), "no frame came");
            thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(look(vec![bottom], 0.8), Some(GREEN.to_vec()));
        assert_eq!(look(vec![top], 0.2), Some(RED.to_vec()));
        assert_eq!(look(vec![None], 0.2), None);
        assert_eq!(look(vec![top, bottom], 0.8), Some(GREEN.to_vec()));
        assert_eq!(colour(viewer.snapshot(), 0.2), Some(RED.to_vec()));
        assert_eq!(colour(viewer.snapshot(), 0.8), Some(GREEN.to_vec()));
        assert_eq!(SESSIONS.load(Ordering::Relaxed), 1);
        drop(capture);
        // SAFETY: made above.
        unsafe { DestroyWindow(window) }.unwrap();
    }
}
