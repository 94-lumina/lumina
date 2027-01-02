//! The app behind the interface: the session, the reader's news and what was read.

use std::{
    path::PathBuf,
    sync::{mpsc::Sender, Arc, Mutex, MutexGuard, PoisonError},
    thread::JoinHandle,
};

use iced::futures::channel::mpsc::UnboundedSender;
use lumina_capture::WindowInfo;
use lumina_core::language::Language;
use lumina_core::names::Names;
use lumina_core::profiles::{Align, Areas, Overlay, Speech, SubtitlePlace};
use lumina_duck::{Game, Notes, Value};
use lumina_feed::Event as Fed;
use lumina_overlay::{
    geometry::Place,
    subtitle::{self, Anchor, Block, Subtitle},
    Event,
};

use crate::updates::Updates;
use crate::{
    entry::Entry,
    history::History,
    log,
    mode::Input,
    model::{Listed, Picture, Snapshot},
    result_file::ResultFile,
    session::{Result, Session},
    source::{
        display::Display,
        feed::Feeds,
        screen::{News, Shared, DIED},
        Source,
    },
    speech::{Order, Reading},
    translator::Request,
    view::{format, Backend},
};

impl From<Event> for Signal {
    fn from(event: Event) -> Self {
        match event {
            Event::Clicked => Self::Input(Input::Clicked),
            Event::Focus(owner) => Self::Input(Input::Focus(owner)),
            Event::Gone => Self::Input(Input::Gone),
            Event::KeyPressed => Self::KeyPressed,
            Event::Moved(place) => Self::Moved(place),
            Event::SubtitleMoved(place) => Self::SubtitleMoved(place),
            Event::AreaDragged { from, to, size } => Self::AreaDragged { from, to, size },
            // As Esc does: the popup goes and the game has the focus.
            Event::ClickedOutside => Self::Input(Input::Dismiss),
        }
    }
}

/// What other threads have to tell the interface's thread.
#[derive(Clone, Debug, PartialEq)]
pub enum Signal {
    /// A drag on the game while the areas are drawn: two points of the window of `size`.
    AreaDragged {
        from: (i32, i32),
        to: (i32, i32),
        size: (i32, i32),
    },
    Input(Input),
    /// The bubble was dragged here.
    Moved(Place),
    /// The subtitle was dragged here, or put back.
    SubtitleMoved(Option<Anchor>),
    /// The app's state, or what the bubble's dot and the tray show, changed.
    Changed,
    Subtitle,
    /// F8, which does what a click on the bubble does.
    KeyPressed,
    /// The watched window was seen to take or leave the whole screen.
    FullScreen(bool),
    /// The tray's way out.
    Quit,
    /// A newer version is in place: end and start again.
    Restart,
}

pub struct Inner {
    pub session: Session,
    pub source: Option<Source>,
    /// The videos read beside the window.
    pub feeds: Feeds,
    pub ready: bool,
    pub error: Option<String>,
    pub results: Option<ResultFile>,
    pub history: History,
    pub display: Display,
}

pub struct App {
    inner: Mutex<Inner>,
    pub shared: Arc<Shared>,
    pub reader: Mutex<Option<JoinHandle<()>>>,
    signals: UnboundedSender<Signal>,
    /// Orders to the voice's thread.
    voice: Sender<Order>,
    /// Lines for the translation's thread.
    pub(crate) translator: Sender<Request>,
    pub(crate) log: PathBuf,
    pub(crate) updates: Mutex<Updates>,
}

fn listed(window: WindowInfo) -> Listed {
    Listed {
        id: window.id,
        title: window.title,
        program: window.program,
    }
}

impl App {
    pub fn new(
        inner: Inner,
        signals: UnboundedSender<Signal>,
        voice: Sender<Order>,
        translator: Sender<Request>,
        log: PathBuf,
    ) -> Self {
        let shared = Arc::new(Shared::default());
        shared.set_areas(inner.session.areas().clone());
        shared.set_threads(inner.session.threads());
        shared.set_language(inner.session.language());
        // The voice's thread ends only with the program.
        let _ = voice.send(Order::Choose(inner.session.speech()));
        Self {
            inner: Mutex::new(inner),
            shared,
            reader: Mutex::new(None),
            signals,
            voice,
            translator,
            log,
            updates: Mutex::default(),
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Inner> {
        // Every field is set in one step, so a panic elsewhere leaves them whole.
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn tell(&self, signal: Signal) {
        // The program is ending if no one listens.
        let _ = self.signals.unbounded_send(signal);
    }

    /// A window is watched that the bubble can lie over.
    pub fn can_enter(&self) -> bool {
        let inner = self.lock();
        let window = inner.source.as_ref().and_then(Source::window);
        window.is_some_and(|window| !inner.display.full_screen(window.id))
    }

    /// The watched window, and where the bubble was left over its program.
    pub fn watched(&self) -> Option<(isize, Option<[f64; 2]>)> {
        let inner = self.lock();
        let window = inner.source.as_ref().and_then(Source::window)?;
        Some((window.id, inner.session.bubble_place()))
    }

    pub fn bubble_moved(&self, place: Place) {
        let mut inner = self.lock();
        if let Err(error) = inner.session.set_bubble_place([place.across, place.down]) {
            log::write(&self.log, &error);
            inner.error = Some(error);
        }
    }

    pub fn window_place(&self) -> Option<[i32; 4]> {
        self.lock().session.window_place()
    }

    /// Where the main window is left, for the next time it opens.
    pub fn window_left(&self, place: [i32; 4]) {
        let mut inner = self.lock();
        if let Err(error) = inner.session.set_window_place(place) {
            log::write(&self.log, &error);
        }
    }

    /// What to show over the game now.
    pub fn subtitle(&self) -> Subtitle {
        let inner = self.lock();
        let overlay = inner.session.overlay();
        let state = Snapshot {
            paused: self.shared.paused(),
            language: self.shared.language(),
            translate: inner.session.translate(),
            overlay,
            ..Snapshot::default()
        };
        let blocks = format::over_game(&state, inner.history.entries())
            .into_iter()
            .map(|(text, note)| Block { text, note })
            .collect();
        let area = inner.session.areas().iter().flatten().next().copied();
        Subtitle {
            on: format::ticked(&format::shown(&state)),
            blocks,
            align: match overlay.align {
                Align::Left => subtitle::Align::Left,
                Align::Centre => subtitle::Align::Centre,
                Align::Right => subtitle::Align::Right,
            },
            area: area.unwrap_or_default(),
            dragged: inner.session.overlay_place().map(|kept| Anchor {
                left: kept.left,
                right: kept.right,
                edge: kept.edge,
                downward: kept.downward,
            }),
        }
    }

    pub fn subtitle_moved(&self, anchor: Option<Anchor>) {
        let place = anchor.map(|anchor| SubtitlePlace {
            left: anchor.left,
            right: anchor.right,
            edge: anchor.edge,
            downward: anchor.downward,
        });
        let mut inner = self.lock();
        if let Err(error) = inner.session.set_overlay_place(place) {
            log::write(&self.log, &error);
            inner.error = Some(error);
        }
    }

    /// (something went wrong, reading is paused)
    pub fn trouble(&self) -> (bool, bool) {
        (self.lock().error.is_some(), self.shared.paused())
    }

    /// Changes the session and passes its areas to the reader.
    fn change(&self, change: impl FnOnce(&mut Session) -> Result<()>) -> Result<()> {
        let mut inner = self.lock();
        change(&mut inner.session)?;
        self.shared.set_areas(inner.session.areas().clone());
        Ok(())
    }

    /// How the watched window is shown can only be seen while it is in front, so it is
    /// looked at all the time.
    pub fn look_at_screen(&self) {
        let Some((window, _)) = self.watched() else {
            return;
        };
        let seen = lumina_overlay::full_screen(window);
        let full_screen = {
            let mut inner = self.lock();
            if !inner.display.saw(window, seen) {
                return;
            }
            inner.display.full_screen(window)
        };
        self.tell(Signal::Changed);
        self.tell(Signal::FullScreen(full_screen));
    }

    /// What a feed tells. A video is read beside the window, and changes nothing of it.
    pub fn fed(&self, event: Fed) {
        let orders = {
            let mut inner = self.lock();
            if let Fed::Joined { reply, .. } = &event {
                let volume = inner.session.video_volume();
                reply.volume(volume);
                self.order(Order::VideoVolume(volume));
            }
            if let Fed::Volume { value, .. } = &event {
                if let Err(error) = inner.session.set_video_volume(value.clamp(0.0, 1.0)) {
                    log::write(&self.log, &error);
                }
            }
            let orders = inner.feeds.heard(event);
            for request in inner.feeds.wanted() {
                // The translation's thread ends only with the program.
                let _ = self.translator.send(request);
            }
            orders
        };
        for order in orders {
            self.order(order);
        }
    }

    /// What the voice's thread has to say to the videos' pages.
    pub fn reading(&self, report: Reading) {
        self.lock().feeds.reading(report);
    }

    /// The reader's news: kept, written down and told on to the interface.
    pub fn heard(&self, news: News) {
        let gone = matches!(news, News::Lost);
        match news {
            News::Ready => self.lock().ready = true,
            News::Lost => self.lock().source = None,
            News::Error(error) => {
                log::write(&self.log, &error);
                self.lock().error = Some(error);
            }
            News::Subtitle { entry, done } => {
                self.line(&entry, done);
                // Only a line that has left changes what is shown besides the history.
                if !done {
                    return;
                }
            }
        }
        self.tell(if gone {
            Signal::Input(Input::Gone)
        } else {
            Signal::Changed
        });
        // A window that is gone changes what is shown, too.
        if gone {
            self.tell(Signal::Changed);
        }
    }

    /// Tells the voice's thread.
    pub(crate) fn order(&self, order: Order) {
        // It ends only with the program.
        let _ = self.voice.send(order);
    }

    /// Stops the reader and the voice and closes result.txt; for the end of the program.
    pub fn finish(&self) {
        self.order(Order::Quit);
        self.shared.quit();
        let reader = self.reader.lock().ok().and_then(|mut slot| slot.take());
        if let Some(reader) = reader {
            // A reader that panicked has nothing more to write.
            let _ = reader.join();
        }
        if let Some(results) = self.lock().results.as_mut() {
            // The app is closing; there is no one left to tell.
            let _ = results.finish();
        }
    }
}

/// The game's volume to put back, kept with the settings: one file holds all that is kept.
pub struct Noted(pub Arc<App>);

impl Notes for Noted {
    fn read(&self) -> Option<Value> {
        self.0.lock().session.lowered()
    }

    fn write(&mut self, noted: Option<Value>) -> Result<()> {
        self.0.lock().session.set_lowered(noted)
    }
}

impl Backend for Arc<App> {
    fn check_updates(&mut self) {
        self.look_for_update(true);
    }

    fn set_beta_updates(&mut self, beta: bool) -> Result<()> {
        self.lock().session.set_beta_updates(beta)?;
        self.tell(Signal::Changed);
        Ok(())
    }

    fn set_check_on_start(&mut self, check: bool) -> Result<()> {
        self.lock().session.set_check_updates(check)?;
        self.tell(Signal::Changed);
        Ok(())
    }

    fn install_update(&mut self) {
        self.take_update();
    }

    fn state(&self) -> Snapshot {
        let inner = self.lock();
        Snapshot {
            ready: inner.ready,
            source: inner.source.clone(),
            full_screen: inner
                .source
                .as_ref()
                .and_then(Source::window)
                .is_some_and(|window| inner.display.full_screen(window.id)),
            paused: self.shared.paused(),
            translate: inner.session.translate(),
            overlay: inner.session.overlay(),
            speech: inner.session.speech(),
            style: inner.session.style(),
            names: inner.session.names_kept(),
            language: inner.session.language(),
            threads: inner.session.threads(),
            profile: inner.session.profile().to_string(),
            profiles: inner.session.names(),
            areas: inner.session.areas().clone(),
            update: self.update_state(),
            updated: self.was_updated(),
            check_on_start: inner.session.check_updates(),
            beta_updates: inner.session.beta_updates(),
            can_update: cfg!(feature = "packaged"),
            error: inner.error.clone(),
        }
    }

    fn history(&self) -> Vec<Entry> {
        self.lock().history.entries().to_vec()
    }

    fn clear_history(&mut self) {
        self.lock().history.clear();
    }

    fn windows(&self) -> Result<Vec<Listed>> {
        let windows = lumina_capture::list().map_err(|error| error.to_string())?;
        Ok(windows.into_iter().map(listed).collect())
    }

    fn watch(&mut self, id: isize) -> Result<()> {
        let stopped = self
            .reader
            .lock()
            .is_ok_and(|reader| reader.as_ref().is_some_and(JoinHandle::is_finished));
        if stopped {
            return Err(DIED.into());
        }
        let window = self
            .windows()?
            .into_iter()
            .find(|window| window.id == id)
            .ok_or("Cửa sổ đó không còn nữa.")?;
        self.change(|session| {
            session.watch(&window.program);
            Ok(())
        })?;
        self.order(Order::Game(Some(Game {
            window: window.id,
            program: window.program.clone(),
        })));
        {
            let mut inner = self.lock();
            inner.source = Some(Source::Screen {
                window,
                out_of_reach: lumina_overlay::out_of_reach(id),
            });
            inner.error = None;
        }
        self.shared.watch(id);
        self.order(Order::Silence);
        self.forget_scene();
        self.tell(Signal::Input(Input::Watching));
        Ok(())
    }

    fn set_paused(&mut self, paused: bool) {
        self.shared.pause(paused);
        if paused {
            self.order(Order::Silence);
        }
        self.tell(Signal::Changed);
    }

    fn set_speech(&mut self, speech: Speech) -> Result<()> {
        self.lock().session.set_speech(&speech)?;
        self.order(Order::Choose(speech));
        self.tell(Signal::Changed);
        Ok(())
    }

    fn set_overlay(&mut self, overlay: Overlay) -> Result<()> {
        self.lock().session.set_overlay(overlay)?;
        self.tell(Signal::Changed);
        Ok(())
    }

    fn set_translate(&mut self, translate: bool) -> Result<()> {
        let was = self.translating();
        {
            let mut inner = self.lock();
            inner.session.set_translate(translate)?;
            // Asked for, it is shown too; it can be unticked to be heard alone.
            if translate {
                let overlay = inner.session.overlay();
                inner.session.set_overlay(Overlay {
                    translated: true,
                    ..overlay
                })?;
            }
        }
        let is = self.translating();
        if is && !was {
            // What is on screen is translated at once, not only what comes next.
            let (waiting, style) = {
                let inner = self.lock();
                let waiting: Vec<Entry> = format::on_screen(inner.history.entries())
                    .filter(|entry| entry.translation.is_none())
                    .cloned()
                    .collect();
                (waiting, inner.session.style())
            };
            for entry in waiting {
                self.ask(&entry, style.clone());
            }
        } else if was && !is {
            self.order(Order::Silence);
            self.forget_scene();
        }
        self.tell(Signal::Changed);
        Ok(())
    }

    fn set_style(&mut self, style: &str) -> Result<()> {
        self.lock().session.set_style(style)?;
        self.tell(Signal::Changed);
        Ok(())
    }

    fn set_names(&mut self, names: Names) -> Result<()> {
        self.lock().session.set_names_kept(&names)?;
        self.tell(Signal::Changed);
        Ok(())
    }

    fn set_threads(&mut self, threads: usize) -> Result<()> {
        let mut inner = self.lock();
        inner.session.set_threads(threads)?;
        self.shared.set_threads(inner.session.threads());
        drop(inner);
        self.tell(Signal::Changed);
        Ok(())
    }

    fn set_language(&mut self, language: Language) -> Result<()> {
        let mut inner = self.lock();
        let changed = inner.session.language() != language;
        inner.session.set_language(language)?;
        self.shared.set_language(inner.session.language());
        drop(inner);
        if changed {
            self.order(Order::Silence);
            self.forget_scene();
        }
        self.tell(Signal::Changed);
        Ok(())
    }

    fn set_areas(&mut self, areas: Areas) -> Result<()> {
        self.change(|session| session.set_areas(areas))
    }

    fn choose_profile(&mut self, name: &str) -> Result<()> {
        self.change(|session| session.choose(name))
    }

    fn create_profile(&mut self, name: &str) -> Result<()> {
        self.change(|session| session.create(name))
    }

    fn delete_profile(&mut self) -> Result<()> {
        self.change(Session::delete)
    }

    fn picture(&self) -> Result<Picture> {
        if self.lock().source.is_none() {
            return Err("Hãy chọn cửa sổ game trước.".into());
        }
        // Taken on the interface's thread: the last frame is at hand.
        let picture = self
            .shared
            .viewer()
            .and_then(|viewer| viewer.snapshot())
            .ok_or("Chưa lấy được ảnh: cửa sổ đang thu nhỏ hoặc chưa gửi hình.")?;
        Ok(Picture::of(&picture))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::Path,
        sync::mpsc::{channel, Receiver},
    };

    use iced::futures::channel::mpsc::{unbounded, UnboundedReceiver};

    use super::*;
    use crate::view::format::tests::sample;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("lumina-app-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn app(folder: &Path) -> (Arc<App>, UnboundedReceiver<Signal>) {
        let (app, told, _) = app_with_voice(folder);
        (app, told)
    }

    fn app_with_voice(folder: &Path) -> (Arc<App>, UnboundedReceiver<Signal>, Receiver<Order>) {
        let (app, told, lines, _) = app_with_threads(folder);
        (app, told, lines)
    }

    fn app_with_threads(
        folder: &Path,
    ) -> (
        Arc<App>,
        UnboundedReceiver<Signal>,
        Receiver<Order>,
        Receiver<Request>,
    ) {
        let (signals, told) = unbounded();
        let (voice, lines) = channel();
        let (translator, requests) = channel();
        let inner = Inner {
            session: Session::open(&folder.join("profiles.json")).unwrap(),
            source: None,
            feeds: Default::default(),
            ready: false,
            error: None,
            results: Some(ResultFile::create(&folder.join("result.txt")).unwrap()),
            history: Default::default(),
            display: Default::default(),
        };
        let app = App::new(inner, signals, voice, translator, folder.join("app.log"));
        (Arc::new(app), told, lines, requests)
    }

    fn drain(told: &mut UnboundedReceiver<Signal>) -> Vec<Signal> {
        std::iter::from_fn(|| told.try_recv().ok()).collect()
    }

    #[test]
    fn what_the_reader_finds_is_kept_written_and_told() {
        let folder = folder("heard");
        let (app, mut told) = app(&folder);
        app.heard(News::Ready);
        assert!(app.state().ready);
        assert_eq!(drain(&mut told), [Signal::Changed]);
        let said = |done| News::Subtitle {
            entry: Box::new(sample(|e| e.done = done)),
            done,
        };
        app.heard(said(false));
        assert_eq!(drain(&mut told), [Signal::Subtitle]);
        app.heard(said(true));
        assert_eq!(drain(&mut told), [Signal::Subtitle, Signal::Changed]);
        assert_eq!(app.history().len(), 1);
        app.finish();
        let written = fs::read_to_string(folder.join("result.txt")).unwrap();
        assert!(written.contains("The old bridge"), "{written}");
    }

    #[test]
    fn a_newly_shown_vietnamese_line_is_handed_to_the_voice_while_switched_on() {
        let folder = folder("spoken");
        let (mut app, _told, orders) = app_with_voice(&folder);
        let said = |done| News::Subtitle {
            entry: Box::new(sample(|e| e.done = done)),
            done,
        };
        let drain = || orders.try_iter().collect::<Vec<Order>>();
        // The voice is told the choices from the start.
        assert_eq!(drain(), [Order::Choose(Speech::default())]);
        app.set_language(Language::Vietnamese).unwrap();
        app.heard(said(false));
        assert_eq!(drain(), [Order::Silence], "off at first");
        let on = Speech {
            on: true,
            ..Speech::default()
        };
        app.set_speech(on.clone()).unwrap();
        app.heard(said(false));
        app.heard(said(true));
        let line = Order::Say(sample(|_| {}).text);
        assert_eq!(drain(), [Order::Choose(on.clone()), line]);
        assert_eq!(app.state().speech, on);
        app.set_language(Language::Vietnamese).unwrap();
        assert_eq!(drain(), [], "the language in use, chosen again");
        app.set_paused(true);
        assert_eq!(drain(), [Order::Silence]);
        app.set_language(Language::English).unwrap();
        app.heard(said(false));
        assert_eq!(drain(), [Order::Silence], "English is not read");
    }

    #[test]
    fn a_shown_english_line_is_translated_and_the_translation_is_read() {
        let folder = folder("translated");
        let (mut app, mut told, orders, requests) = app_with_threads(&folder);
        let said = |done, text: &str| News::Subtitle {
            entry: Box::new(sample(|e| {
                e.done = done;
                e.text = text.into();
                e.shown_text = "The old bridge".into();
            })),
            done,
        };
        let asked = || {
            requests
                .try_iter()
                .filter_map(|request| match request {
                    Request::Line { text, style, .. } => Some(format!("{style}:{text}")),
                    Request::Forget | Request::Retry => None,
                })
                .collect::<Vec<_>>()
        };
        let read = || {
            orders
                .try_iter()
                .filter_map(|order| match order {
                    Order::Say(line) => Some(line),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        app.heard(said(false, "The old bridge"));
        assert!(asked().is_empty(), "translating is asked for");

        app.set_style("epic").unwrap();
        app.set_translate(true).unwrap();
        // The line on screen is translated at once.
        assert_eq!(asked(), ["epic:The old bridge"]);
        app.set_speech(Speech {
            on: true,
            ..Speech::default()
        })
        .unwrap();
        app.heard(said(false, "The old bridge"));
        assert_eq!(asked(), ["epic:The old bridge"]);
        assert!(read().is_empty(), "English is not read");

        drain(&mut told);
        let key = sample(|_| {}).key;
        app.translated(&key, "The old bridge", Some("Cây cầu cũ".into()));
        assert_eq!(drain(&mut told), [Signal::Subtitle]);
        assert_eq!(read(), ["Cây cầu cũ"]);
        assert_eq!(app.history()[0].translation.as_deref(), Some("Cây cầu cũ"));

        // The same text when it leaves is not asked again; a corrected one is, and is not
        // read a second time.
        app.heard(said(true, "The old bridge"));
        assert!(asked().is_empty());
        app.heard(said(true, "The old bridge."));
        assert_eq!(asked(), ["epic:The old bridge."]);
        app.translated(&key, "The old bridge.", Some("Cây cầu cũ.".into()));
        assert!(read().is_empty());
    }

    #[test]
    fn translating_shows_the_translation_until_unticked_and_goes_on_without() {
        let folder = folder("listened");
        let (mut app, _told, _orders, requests) = app_with_threads(&folder);
        app.set_translate(true).unwrap();
        assert!(app.state().translate && app.state().overlay.translated);
        let mut overlay = app.state().overlay;
        overlay.translated = false;
        app.set_overlay(overlay).unwrap();
        requests.try_iter().count();
        app.heard(News::Subtitle {
            entry: Box::new(sample(|e| e.done = false)),
            done: false,
        });
        assert!(matches!(requests.try_recv(), Ok(Request::Line { .. })));
        app.set_translate(false).unwrap();
        assert!(!app.state().translate);
    }

    #[test]
    fn a_line_that_could_not_be_translated_keeps_its_original_and_is_not_read() {
        let folder = folder("untranslated");
        let (mut app, _told, orders, _requests) = app_with_threads(&folder);
        app.set_translate(true).unwrap();
        app.set_speech(Speech {
            on: true,
            ..Speech::default()
        })
        .unwrap();
        app.heard(News::Subtitle {
            entry: Box::new(sample(|e| e.done = false)),
            done: false,
        });
        let entry = sample(|_| {});
        app.translated(&entry.key, &entry.text, None);
        assert_eq!(app.history()[0].translation.as_ref(), Some(&entry.text));
        assert!(!orders
            .try_iter()
            .any(|order| matches!(order, Order::Say(_))));
    }

    #[test]
    fn the_result_file_has_the_translation_of_each_line() {
        let folder = folder("logged");
        let (mut app, _told, _orders, _requests) = app_with_threads(&folder);
        app.set_translate(true).unwrap();
        let said = |done| News::Subtitle {
            entry: Box::new(sample(|e| e.done = done)),
            done,
        };
        app.heard(said(false));
        app.heard(said(true));
        let entry = sample(|_| {});
        app.translated(&entry.key, &entry.text, Some("Cây cầu cũ".into()));
        app.finish();
        let written = fs::read_to_string(folder.join("result.txt")).unwrap();
        assert!(
            written.contains("both.\n           Cây cầu cũ\n"),
            "{written}"
        );
    }

    #[test]
    fn names_are_kept_at_once_and_learned_from_what_is_recorded() {
        let folder = folder("names");
        let (mut app, mut told, _orders, requests) = app_with_threads(&folder);
        app.set_translate(true).unwrap();
        let said = |done, text: &str| News::Subtitle {
            entry: Box::new(sample(|e| {
                e.done = done;
                e.text = text.into();
                e.shown_text = "I saw Aldrcn.".into();
            })),
            done,
        };
        let kept = || {
            requests
                .try_iter()
                .filter_map(|request| match request {
                    Request::Line { names, .. } => Some(names),
                    Request::Forget | Request::Retry => None,
                })
                .collect::<Vec<_>>()
        };
        app.heard(said(false, "I saw Aldrcn."));
        assert_eq!(kept(), [["Aldrcn"]]);
        assert!(app.state().names.known.is_empty(), "not yet recorded");
        drain(&mut told);
        // Put right when it left: the misreading is not kept.
        app.heard(said(true, "I saw Aldren."));
        assert_eq!(app.state().names.known, ["Aldren"]);
        assert_eq!(kept(), [["Aldren"]]);
        assert!(drain(&mut told).contains(&Signal::Changed));

        let mut names = app.state().names;
        names.block("Aldren");
        app.set_names(names).unwrap();
        app.heard(said(true, "I saw Aldren."));
        assert!(app.state().names.known.is_empty());
        assert_eq!(kept(), [Vec::<String>::new()]);
    }

    #[test]
    fn the_games_volume_to_put_back_is_noted_in_the_one_settings_file() {
        let folder = folder("noted");
        let (app, _told, _orders, _requests) = app_with_threads(&folder);
        let mut noted = Noted(app.clone());
        let kept = lumina_duck::Value::from("as it was");
        noted.write(Some(kept.clone())).unwrap();
        assert_eq!(noted.read(), Some(kept));
        let file = fs::read_to_string(folder.join("profiles.json")).unwrap();
        assert!(file.contains("as it was"), "{file}");
        noted.write(None).unwrap();
        assert_eq!(noted.read(), None);
    }

    #[test]
    fn a_video_is_read_beside_the_window_and_its_volume_is_kept() {
        use lumina_feed::{Line, Reply, Track};

        let folder = folder("fed");
        let (app, _told, orders) = app_with_voice(&folder);
        orders.try_iter().count();
        let (reply, said) = Reply::new();
        app.fed(Fed::Joined {
            name: "YouTube".into(),
            connection: 0,
            reply,
        });
        assert!(said.try_recv().unwrap().contains("volume"));
        app.fed(Fed::Volume {
            name: "YouTube".into(),
            value: 0.5,
        });
        assert_eq!(app.lock().session.video_volume(), 0.5);
        app.fed(Fed::Track {
            name: "YouTube".into(),
            track: Track {
                video: "v".into(),
                title: "A video".into(),
                language: "vi".into(),
                lines: vec![Line {
                    start: 2.0,
                    length: 2.0,
                    text: "Xin chào.".into(),
                }],
            },
        });
        app.fed(Fed::Clock {
            name: "YouTube".into(),
            position: 2.5,
            playing: true,
            rate: 1.0,
            read: true,
            show: false,
        });
        let told: Vec<Order> = orders.try_iter().collect();
        assert!(told.contains(&Order::SayVideo("Xin chào.".into(), 4.0, 2.0)));
        assert!(told.contains(&Order::VideoVolume(0.5)));
        assert!(app.history().is_empty() && app.state().source.is_none());
    }

    #[test]
    fn a_videos_english_is_translated_and_read_and_not_kept() {
        use lumina_feed::{Line, Reply, Track};

        let folder = folder("fed-english");
        let (app, _told, orders, requests) = app_with_threads(&folder);
        app.fed(Fed::Joined {
            name: "YouTube".into(),
            connection: 0,
            reply: Reply::new().0,
        });
        app.fed(Fed::Track {
            name: "YouTube".into(),
            track: Track {
                video: "v".into(),
                title: "A video".into(),
                language: "en".into(),
                lines: vec![Line {
                    start: 2.0,
                    length: 2.0,
                    text: "Hello.".into(),
                }],
            },
        });
        app.fed(Fed::Clock {
            name: "YouTube".into(),
            position: 2.5,
            playing: true,
            rate: 1.0,
            read: true,
            show: false,
        });
        // A new try of the model goes before the video's first line.
        assert_eq!(requests.try_recv(), Ok(Request::Retry));
        let Ok(Request::Line { key, text, .. }) = requests.try_recv() else {
            panic!("nothing to translate");
        };
        orders.try_iter().count();
        app.translated(&key, &text, Some("Xin chào.".into()));
        let told: Vec<Order> = orders.try_iter().collect();
        assert_eq!(told, [Order::SayVideo("Xin chào.".into(), 4.0, 2.0)]);
        assert!(app.history().is_empty());
    }

    #[test]
    fn a_lost_window_and_an_error_are_told() {
        let folder = folder("lost");
        let (app, mut told) = app(&folder);
        app.heard(News::Error("broken".into()));
        assert_eq!(app.state().error.as_deref(), Some("broken"));
        assert_eq!(app.trouble(), (true, false));
        assert!(fs::read_to_string(folder.join("app.log"))
            .unwrap()
            .contains("broken"));
        drain(&mut told);
        app.heard(News::Lost);
        assert_eq!(
            drain(&mut told),
            [Signal::Input(Input::Gone), Signal::Changed]
        );
    }

    #[test]
    fn a_choice_of_language_is_kept_told_and_passed_to_the_reader() {
        let folder = folder("language");
        let (mut app, mut told) = app(&folder);
        assert_eq!(app.shared.language(), Language::English);
        app.set_language(Language::Vietnamese).unwrap();
        assert_eq!(app.state().language, Language::Vietnamese);
        assert_eq!(app.shared.language(), Language::Vietnamese);
        assert_eq!(drain(&mut told), [Signal::Changed]);
    }

    #[test]
    fn a_choice_of_threads_is_kept_told_and_passed_to_the_reader() {
        let folder = folder("threads");
        let (mut app, mut told) = app(&folder);
        assert_eq!((app.state().threads, app.shared.threads()), (2, 2));
        app.set_threads(1).unwrap();
        assert_eq!((app.state().threads, app.shared.threads()), (1, 1));
        assert_eq!(drain(&mut told), [Signal::Changed]);
    }

    #[test]
    fn the_subtitle_over_the_game_follows_the_ticks_the_areas_and_the_drag() {
        let folder = folder("overlay");
        let (mut app, mut told) = app(&folder);
        app.heard(News::Subtitle {
            entry: Box::new(sample(|e| e.done = false)),
            done: false,
        });
        drain(&mut told);
        let shown = app.subtitle();
        assert!(shown.on);
        assert_eq!(shown.blocks.len(), 1);
        assert_eq!(shown.align, subtitle::Align::Centre);
        assert_eq!(shown.area, [0.10, 0.855, 0.80, 0.075]);
        assert_eq!(shown.dragged, None);
        let mut overlay = app.state().overlay;
        overlay.align = Align::Right;
        app.set_overlay(overlay).unwrap();
        assert_eq!(drain(&mut told), [Signal::Changed]);
        let anchor = Anchor {
            left: 0.25,
            right: 0.75,
            edge: 0.5,
            downward: true,
        };
        app.subtitle_moved(Some(anchor));
        let moved = app.subtitle();
        assert_eq!(moved.align, subtitle::Align::Right);
        assert_eq!(moved.dragged, Some(anchor));
        app.subtitle_moved(None);
        assert_eq!(app.subtitle().dragged, None);
        // Nothing ticked: not even the frame is wanted.
        overlay.text = false;
        app.set_overlay(overlay).unwrap();
        let off = app.subtitle();
        assert!(!off.on && off.blocks.is_empty());
    }

    #[test]
    fn pausing_is_told_and_there_is_no_picture_without_a_window() {
        let folder = folder("paused");
        let (mut app, mut told) = app(&folder);
        app.set_paused(true);
        assert!(app.state().paused);
        assert_eq!(drain(&mut told), [Signal::Changed]);
        assert!(app.picture().is_err());
        assert!(!app.can_enter());
    }

    #[test]
    fn what_a_look_for_a_newer_version_found_is_shown() {
        let folder = folder("updates");
        let (mut app, mut told) = app(&folder);
        let release = || lumina_fetch::update::Release {
            version: "9.0.0".into(),
            address: String::new(),
            size: 1,
            sha256: String::new(),
            page: String::new(),
        };
        use crate::model::Update;
        // One that found nothing, unasked, says nothing.
        app.update_checked(Ok(None), false);
        app.update_checked(Err("offline".into()), false);
        assert_eq!(app.state().update, Update::Idle);
        assert_eq!(drain(&mut told), []);
        // Nor does it take away what this start has to say.
        app.updated();
        assert!(app.state().updated);
        drain(&mut told);
        app.update_checked(Ok(Some(release())), false);
        assert_eq!(app.state().update, Update::Available("9.0.0".into()));
        assert!(app.state().updated, "the reminder stays");
        assert_eq!(drain(&mut told), [Signal::Changed]);
        app.update_checked(Ok(None), true);
        assert_eq!(app.state().update, Update::Latest);
        app.update_checked(Err("offline".into()), true);
        assert_eq!(app.state().update, Update::CheckFailed("offline".into()));
        assert!(app.state().check_on_start);
        app.set_check_on_start(false).unwrap();
        assert!(!app.state().check_on_start);
        assert!(!app.state().beta_updates);
        app.set_beta_updates(true).unwrap();
        assert!(app.state().beta_updates);
    }
}
