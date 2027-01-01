//! The app behind the interface: the session, the reader's news and what was read.

use std::{
    path::PathBuf,
    sync::{mpsc::Sender, Arc, Mutex, MutexGuard, PoisonError},
    thread::JoinHandle,
};

use iced::futures::channel::mpsc::UnboundedSender;
use lumina_capture::WindowInfo;
use lumina_core::language::Language;
use lumina_core::profiles::{Align, Areas, Overlay, Speech, SubtitlePlace};
use lumina_overlay::{
    geometry::Place,
    subtitle::{self, Anchor, Block, Subtitle},
    Event,
};

use crate::{
    display::Display,
    entry::Entry,
    history::History,
    log,
    mode::Input,
    model::{Listed, Picture, Snapshot},
    reading::{News, Shared, DIED},
    result_file::ResultFile,
    session::{Result, Session},
    speech::Order,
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
}

pub struct Inner {
    pub session: Session,
    pub window: Option<Listed>,
    /// The watched window's keys are hidden from us.
    pub out_of_reach: bool,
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
    log: PathBuf,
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
            log,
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
        let window = inner.window.as_ref();
        window.is_some_and(|window| !inner.display.full_screen(window.id))
    }

    /// The watched window, and where the bubble was left over its program.
    pub fn watched(&self) -> Option<(isize, Option<[f64; 2]>)> {
        let inner = self.lock();
        let window = inner.window.as_ref()?;
        Some((window.id, inner.session.bubble_place()))
    }

    pub fn bubble_moved(&self, place: Place) {
        let mut inner = self.lock();
        if let Err(error) = inner.session.set_bubble_place([place.across, place.down]) {
            log::write(&self.log, &error);
            inner.error = Some(error);
        }
    }

    /// What to show over the game now.
    pub fn subtitle(&self) -> Subtitle {
        let inner = self.lock();
        let overlay = inner.session.overlay();
        let state = Snapshot {
            paused: self.shared.paused(),
            overlay,
            ..Snapshot::default()
        };
        let blocks = format::over_game(&state, inner.history.entries())
            .into_iter()
            .map(|(text, note)| Block { text, note })
            .collect();
        let area = inner.session.areas().iter().flatten().next().copied();
        Subtitle {
            on: format::ticked(&overlay),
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

    /// The reader's news: kept, written down and told on to the interface.
    pub fn heard(&self, news: News) {
        let gone = matches!(news, News::Lost);
        match news {
            News::Ready => self.lock().ready = true,
            News::Lost => self.lock().window = None,
            News::Error(error) => {
                log::write(&self.log, &error);
                self.lock().error = Some(error);
            }
            News::Subtitle { entry, done } => {
                if done {
                    let mut inner = self.lock();
                    let written = inner
                        .results
                        .as_mut()
                        .map(|results| results.line(entry.position, entry.area, &entry.text));
                    if let Some(Err(error)) = written {
                        let failed = format!("Không ghi được result.txt: {error}");
                        log::write(&self.log, &failed);
                        inner.error = Some(failed);
                        inner.results = None;
                    }
                }
                if self.lock().history.report(&entry) {
                    self.tell(Signal::Subtitle);
                }
                if !done {
                    if self.shared.language() == Language::Vietnamese
                        && self.lock().session.speech().on
                    {
                        self.order(Order::Say(entry.text));
                    }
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
    fn order(&self, order: Order) {
        // It ends only with the program.
        let _ = self.voice.send(order);
    }

    /// Stops the reader and closes result.txt; for the end of the program.
    pub fn finish(&self) {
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

impl Backend for Arc<App> {
    fn state(&self) -> Snapshot {
        let inner = self.lock();
        Snapshot {
            ready: inner.ready,
            window: inner.window.clone(),
            full_screen: inner
                .window
                .as_ref()
                .is_some_and(|window| inner.display.full_screen(window.id)),
            out_of_reach: inner.window.is_some() && inner.out_of_reach,
            paused: self.shared.paused(),
            overlay: inner.session.overlay(),
            speech: inner.session.speech(),
            language: inner.session.language(),
            threads: inner.session.threads(),
            profile: inner.session.profile().to_string(),
            profiles: inner.session.names(),
            areas: inner.session.areas().clone(),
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
        {
            let mut inner = self.lock();
            inner.window = Some(window);
            inner.out_of_reach = lumina_overlay::out_of_reach(id);
            inner.error = None;
        }
        self.shared.watch(id);
        self.order(Order::Silence);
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
        if self.lock().window.is_none() {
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
        let (signals, told) = unbounded();
        let (voice, lines) = channel();
        let inner = Inner {
            session: Session::open(&folder.join("profiles.json")).unwrap(),
            window: None,
            out_of_reach: false,
            ready: false,
            error: None,
            results: Some(ResultFile::create(&folder.join("result.txt")).unwrap()),
            history: Default::default(),
            display: Default::default(),
        };
        let app = App::new(inner, signals, voice, folder.join("app.log"));
        (Arc::new(app), told, lines)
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
}
