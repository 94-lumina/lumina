//! The reader's thread: runs the core's loop on the chosen window. No reading rules here.

use std::{
    cell::Cell,
    panic::{self, AssertUnwindSafe},
    rc::Rc,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use lumina_capture::{Capture, Viewer};
use lumina_core::language::Language;
use lumina_core::{
    ocr::{
        engine::{Models, OpenVino},
        reader::Reader,
        renewing::Renewing,
    },
    profiles::Areas,
    reading::{
        runner::{run, Clock, Control, Event},
        tracker::Kind,
    },
};

use crate::{
    entry::{entry, Entry},
    log, paths,
    stats::{Count, Meter, Timed},
};

/// Looks per second.
const FPS: f64 = 8.0;
/// Sizes of area picture the models are kept for: one for each area of a profile.
const SIZES_KEPT: usize = 2;

/// Said when the reader's thread has ended for good.
pub const DIED: &str = "Luồng đọc đã dừng. Xem app.log rồi mở lại app.";

/// Runs the reader's work, so that a panic in it is told and not silent.
pub fn guarded(work: impl FnOnce(), tell: impl Fn(News)) {
    // Nothing of the reader is used again after a panic.
    if panic::catch_unwind(AssertUnwindSafe(work)).is_err() {
        tell(News::Error(DIED.into()));
        tell(News::Lost);
    }
}

/// What the reader tells.
pub enum News {
    /// The models are loaded.
    Ready,
    Subtitle {
        entry: Box<Entry>,
        /// True for the report that ends it.
        done: bool,
    },
    /// The watched window is gone, or cannot be read.
    Lost,
    Error(String),
}

/// What the reader is asked to do.
#[derive(Default)]
struct Orders {
    window: Option<isize>,
    /// Counts the windows chosen, so that choosing one again starts it afresh.
    chosen: u64,
    paused: bool,
    areas: Areas,
    /// Of each model.
    threads: usize,
    language: Language,
    quit: bool,
    viewer: Option<Viewer>,
}

#[derive(Default)]
pub struct Shared {
    orders: Mutex<Orders>,
    changed: Condvar,
}

impl Shared {
    fn orders(&self) -> MutexGuard<'_, Orders> {
        // Every field is set in one step, so a panic elsewhere leaves them whole.
        self.orders.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, set: impl FnOnce(&mut Orders)) {
        set(&mut self.orders());
        self.changed.notify_all();
    }

    pub fn watch(&self, window: isize) {
        self.change(|orders| {
            orders.window = Some(window);
            orders.chosen += 1;
            orders.paused = false;
            orders.viewer = None;
        });
    }

    pub fn pause(&self, paused: bool) {
        self.change(|orders| orders.paused = paused);
    }

    pub fn set_language(&self, language: Language) {
        self.change(|orders| orders.language = language);
    }

    pub fn language(&self) -> Language {
        self.orders().language
    }

    pub fn set_threads(&self, threads: usize) {
        self.change(|orders| orders.threads = threads);
    }

    pub fn threads(&self) -> usize {
        self.orders().threads
    }

    pub fn set_areas(&self, areas: Areas) {
        self.change(|orders| orders.areas = areas);
    }

    pub fn quit(&self) {
        self.change(|orders| orders.quit = true);
    }

    pub fn paused(&self) -> bool {
        self.orders().paused
    }

    /// The watched window's capture, once it has started.
    pub fn viewer(&self) -> Option<Viewer> {
        self.orders().viewer.clone()
    }

    /// Forgets window number `chosen`, which can no longer be read, so that the user may
    /// choose again; false if another has been chosen meanwhile.
    fn give_up(&self, chosen: u64) -> bool {
        let mut orders = self.orders();
        if orders.chosen != chosen {
            return false;
        }
        orders.window = None;
        orders.viewer = None;
        true
    }

    /// Waits for a window chosen after `seen`; None to quit.
    fn next_window(&self, seen: u64) -> Option<(isize, u64)> {
        let mut orders = self.orders();
        loop {
            if orders.quit {
                return None;
            }
            if let Some(window) = orders.window.filter(|_| orders.chosen != seen) {
                return Some((window, orders.chosen));
            }
            orders = self
                .changed
                .wait(orders)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// What the loop is told before a picture of window number `chosen`.
    fn control(&self, chosen: u64) -> Control {
        let orders = self.orders();
        let off = orders.paused;
        Control {
            running: !orders.quit
                && orders.chosen == chosen
                && orders.viewer.as_ref().is_some_and(|viewer| !viewer.lost()),
            // Paused areas are off, which closes their subtitles.
            areas: orders
                .areas
                .iter()
                .map(|area| area.filter(|_| !off))
                .collect(),
            once: None,
        }
    }
}

struct Since(Instant);

impl Clock for Since {
    fn now(&mut self) -> f64 {
        self.0.elapsed().as_secs_f64()
    }

    fn sleep(&mut self, seconds: f64) {
        std::thread::sleep(Duration::from_secs_f64(seconds));
    }
}

/// Loads the models, then reads each chosen window until told to quit.
pub fn read(
    shared: Arc<Shared>,
    models: impl Fn(Language) -> Models + 'static,
    tell: impl Fn(News),
) {
    let count = Count::default();
    // What the models in use were loaded with.
    let loaded_with = Rc::new(Cell::new((0, Language::English)));
    let load = {
        let (count, shared, loaded_with) = (count.clone(), shared.clone(), loaded_with.clone());
        move || {
            let (threads, language) = (shared.threads(), shared.language());
            loaded_with.set((threads, language));
            let engines = OpenVino::load(&models(language), threads)?;
            Ok(Reader::new(Timed::new(engines, count.clone())))
        }
    };
    let loaded = load().and_then(|mut reader| {
        reader.warm_up()?;
        Ok(reader)
    });
    let mut reader = match loaded {
        Ok(reader) => {
            let again = move || {
                log::write(&paths::log(), "models loaded anew");
                load()
            };
            let asked = shared.clone();
            let renewing = Renewing::new(reader, SIZES_KEPT, again)
                .when(move || (asked.threads(), asked.language()) != loaded_with.get());
            Timed::new(renewing, count.clone())
        }
        Err(error) => return tell(News::Error(error.to_string())),
    };
    let mut meter = Meter::new(count);
    tell(News::Ready);
    let started = Instant::now();
    let mut seen = 0;
    while let Some((window, chosen)) = shared.next_window(seen) {
        seen = chosen;
        let mut capture = match Capture::start(window) {
            Ok(capture) => capture,
            Err(error) => {
                tell(News::Error(error.to_string()));
                if shared.give_up(chosen) {
                    tell(News::Lost);
                }
                continue;
            }
        };
        let viewer = capture.viewer();
        shared.change(|orders| orders.viewer = Some(viewer.clone()));
        let base = started.elapsed().as_secs_f64();
        let outcome = run(
            &mut capture,
            &mut reader,
            &mut Since(Instant::now()),
            FPS,
            &mut |_| {
                meter.look();
                let control = shared.control(chosen);
                viewer.set_wanted(Some(control.areas.clone()));
                control
            },
            &mut |event| {
                if let Event::Subtitle { kind, area, record } = event {
                    tell(News::Subtitle {
                        entry: Box::new(entry(area, base, &record)),
                        done: kind == Kind::Done,
                    });
                }
            },
        );
        let failed = outcome.is_err();
        if let Err(error) = outcome {
            tell(News::Error(error.to_string()));
        }
        if (failed || viewer.lost()) && shared.give_up(chosen) {
            tell(News::Lost);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_failed_is_forgotten_unless_another_was_chosen() {
        let shared = Shared::default();
        shared.watch(7);
        let (_, first) = shared.next_window(0).unwrap();
        shared.watch(8);
        assert!(!shared.give_up(first), "the newer choice stays");
        let (window, second) = shared.next_window(first).unwrap();
        assert_eq!(window, 8);
        assert!(shared.give_up(second));
        // Choosing the same window again starts it afresh.
        shared.watch(8);
        assert_eq!(shared.next_window(second).unwrap().0, 8);
    }

    #[test]
    fn paused_areas_are_off_and_quitting_ends_the_wait() {
        let shared = Shared::default();
        shared.set_areas(vec![Some([0.0, 0.0, 1.0, 1.0]), None]);
        shared.watch(7);
        assert_eq!(shared.control(1).areas.iter().flatten().count(), 1);
        shared.pause(true);
        assert_eq!(shared.control(1).areas, [None, None]);
        shared.quit();
        assert!(shared.next_window(0).is_none() && !shared.control(1).running);
    }

    #[test]
    fn a_reader_that_panics_says_so_and_lets_the_window_go() {
        let told = std::cell::RefCell::new(Vec::new());
        guarded(
            || panic!("broken"),
            |news| {
                told.borrow_mut().push(match news {
                    News::Error(error) => error,
                    News::Lost => "lost".into(),
                    _ => "other".into(),
                });
            },
        );
        assert_eq!(*told.borrow(), [DIED, "lost"]);
    }
}
