//! The windows and the bubble: carries out what `mode` decides and what the user does in a
//! window. All of it on the interface's thread, fed by `Signal`s from the others.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use iced::{
    keyboard::{self, key::Named},
    widget::{operation, space},
    window::{self, settings::platform::CornerPreference, Level, Mode as Shown},
    Element, Event, Size, Subscription, Task, Theme,
};
use lumina_overlay::{
    geometry::{Owner, Place},
    picture::Status,
    subtitle::Subtitle,
    Drawing, OverGame,
};

use crate::{
    backend::{App, Signal},
    log,
    mode::{Action, Input, Mode},
    paths, restart, screens, style,
    tray::Tray,
    view::{self, format::dragged, Effect, View},
};

const MAIN_TITLE: &str = "Lumina - Đọc phụ đề";
const MAIN_SIZE: Size = Size::new(440.0, 680.0);
const MAIN_SMALLEST: Size = Size::new(360.0, 420.0);
const POPUP_SIZE: Size = Size::new(440.0, 620.0);
/// The popup while the areas are drawn on the game: only the choices, out of the way.
const DRAWING_SIZE: Size = Size::new(440.0, 260.0);
/// A game found to be in full screen this soon after going into it was so all along.
const ENTERING: Duration = Duration::from_secs(5);
/// The picture of the icon, 32 pixels wide and high.
pub const ICON: &[u8] = include_bytes!("../icons/icon-32.rgba");

#[derive(Debug)]
pub enum Message {
    Signal(Signal),
    View(window::Id, view::Message),
    MainOpened(window::Id),
    /// The main window as Windows knows it.
    MainHandle(window::Id, u64),
    PopupOpened(window::Id),
    /// The popup's window as Windows knows it.
    PopupHandle(window::Id, u64),
    /// The popup has its new size.
    PopupSized(window::Id),
    Focused(window::Id),
    CloseRequested(window::Id),
    Escape(window::Id),
}

pub struct Ui {
    app: Arc<App>,
    mode: Mode,
    /// The watched window and what lies over it; None if that could not be made.
    over: Option<(isize, Option<OverGame>)>,
    main: Option<(window::Id, View)>,
    popup: Option<(window::Id, View)>,
    /// The main window as Windows knows it, once it has been told.
    main_handle: Option<isize>,
    /// The popup's window as Windows knows it, once it has been told.
    popup_handle: Option<isize>,
    /// The popup was made small, for drawing on the game.
    small: bool,
    entered: Option<Instant>,
    tray: Option<Tray>,
    /// What was last told of the subtitle, of the popup, whether the bubble shows and what
    /// is being drawn.
    told: Option<(Subtitle, Option<isize>, bool, Option<Drawing>)>,
}

pub fn settings(size: Size) -> window::Settings {
    window::Settings {
        size,
        // Closing is decided here, not by the window.
        exit_on_close_request: false,
        icon: window::icon::from_rgba(ICON.to_vec(), 32, 32).ok(),
        ..window::Settings::default()
    }
}

fn main_settings() -> window::Settings {
    window::Settings {
        min_size: Some(MAIN_SMALLEST),
        // Where it is the first time. Shown once it has been put where it was left.
        position: window::Position::Centered,
        visible: false,
        ..settings(MAIN_SIZE)
    }
}

fn popup_settings() -> window::Settings {
    let mut popup = settings(POPUP_SIZE);
    // Shown once it has been put beside the bubble.
    popup.visible = false;
    popup.level = Level::AlwaysOnTop;
    // No title bar and so none of its buttons: it is closed by Esc, F8, the bubble or a click
    // on the game, and dragged by its header.
    popup.decorations = false;
    popup.resizable = false;
    popup.minimizable = false;
    popup.platform_specific.skip_taskbar = true;
    popup.platform_specific.corner_preference = CornerPreference::Round;
    popup
}

impl Ui {
    /// Opens the main window.
    pub fn new(app: Arc<App>, tray: Option<Tray>) -> (Self, Task<Message>) {
        let mut ui = Self {
            app,
            mode: Mode::default(),
            over: None,
            main: None,
            popup: None,
            main_handle: None,
            popup_handle: None,
            small: false,
            entered: None,
            tray,
            told: None,
        };
        let task = ui.open_main();
        ui.follow_game();
        (ui, task)
    }

    fn window(&self, id: window::Id) -> Option<&View> {
        [&self.main, &self.popup]
            .into_iter()
            .flatten()
            .find(|(known, _)| *known == id)
            .map(|(_, view)| view)
    }

    fn is_popup(&self, id: window::Id) -> bool {
        self.popup.as_ref().is_some_and(|(known, _)| *known == id)
    }

    fn is_main(&self, id: window::Id) -> bool {
        self.main.as_ref().is_some_and(|(known, _)| *known == id)
    }

    pub fn title(&self, id: window::Id) -> String {
        if self.is_popup(id) {
            "Lumina".into()
        } else {
            MAIN_TITLE.into()
        }
    }

    pub fn theme(&self, _: window::Id) -> Theme {
        style::theme()
    }

    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        match self.window(id) {
            Some(view) => screens::view(view).map(move |message| Message::View(id, message)),
            None => space().into(),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let keys = iced::event::listen_with(|event, _, id| match event {
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(Named::Escape),
                ..
            }) => Some(Message::Escape(id)),
            Event::Window(window::Event::Focused) => Some(Message::Focused(id)),
            _ => None,
        });
        Subscription::batch([keys, window::close_requests().map(Message::CloseRequested)])
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.handle(message);
        // Anything may have changed what lies over the game.
        self.follow_game();
        Task::batch([task, self.fit_popup()])
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Signal(signal) => self.signal(signal),
            Message::View(id, message) => self.act(id, message),
            Message::Escape(id) => self.act(id, view::Message::Escape),
            Message::MainOpened(id) => {
                window::raw_id::<Message>(id).map(move |handle| Message::MainHandle(id, handle))
            }
            Message::MainHandle(id, handle) => self.show_main(id, handle),
            Message::PopupOpened(id) => {
                window::raw_id::<Message>(id).map(move |handle| Message::PopupHandle(id, handle))
            }
            Message::PopupHandle(id, handle) => self.show_popup(id, handle),
            Message::PopupSized(id) => self.place_popup(id),
            Message::Focused(id) if self.is_popup(id) => self.take(Input::Focus(Owner::App)),
            Message::Focused(_) => Task::none(),
            Message::CloseRequested(id) if self.is_popup(id) => self.take(Input::Dismiss),
            // Closing the main window ends the app, with the bubble and tray.
            Message::CloseRequested(id) if self.is_main(id) => self.end(),
            // Asked again of a popup that is already going.
            Message::CloseRequested(_) => Task::none(),
        }
    }

    fn signal(&mut self, signal: Signal) -> Task<Message> {
        match signal {
            Signal::Input(input) => self.take(input),
            Signal::SubtitleMoved(place) => {
                self.app.subtitle_moved(place);
                Task::none()
            }
            Signal::AreaDragged { from, to, size } => self.area_dragged(from, to, size),
            Signal::Moved(place) => {
                self.app.bubble_moved(place);
                Task::none()
            }
            Signal::Changed => {
                self.tell_views(&view::Message::Changed);
                self.show_status();
                self.offer_game();
                Task::none()
            }
            Signal::Subtitle => {
                self.tell_views(&view::Message::Subtitle);
                Task::none()
            }
            Signal::KeyPressed => {
                // Told apart from a click in the log.
                log::write(&paths::log(), "mode: F8");
                self.take(Input::Clicked)
            }
            Signal::FullScreen(full_screen) => self.full_screen(full_screen),
            Signal::Quit => self.end(),
            Signal::Restart => {
                let watched = self.app.watched().map(|(window, _)| window);
                match restart::start(watched) {
                    Ok(()) => self.end(),
                    // The new version is in place; it is the next start that runs it.
                    Err(error) => {
                        log::write(&paths::log(), &format!("updates: {error}"));
                        Task::none()
                    }
                }
            }
        }
    }

    /// News from the app, for every window that is up.
    fn tell_views(&mut self, message: &view::Message) {
        let mut app = self.app.clone();
        for (_, view) in [&mut self.main, &mut self.popup].into_iter().flatten() {
            // News asks for nothing back.
            let _ = view.update(message.clone(), &mut app);
        }
    }

    /// What the user did in a window.
    fn act(&mut self, id: window::Id, message: view::Message) -> Task<Message> {
        let mut app = self.app.clone();
        let naming = matches!(message, view::Message::NewProfile);
        let Some((_, view)) = [&mut self.main, &mut self.popup]
            .into_iter()
            .flatten()
            .find(|(known, _)| *known == id)
        else {
            return Task::none();
        };
        let effect = view.update(message, &mut app);
        self.show_status();
        self.offer_game();
        match effect {
            Some(Effect::EnterGame) => self.take(Input::Enter {
                watching: self.app.can_enter(),
            }),
            Some(Effect::Reopen) => {
                let watched = self.app.watched().map(|(window, _)| window);
                let told = restart::arguments(std::process::id(), watched);
                // Stays if the user did not allow it.
                if lumina_overlay::reopen_as_administrator(&told) {
                    self.end()
                } else {
                    Task::none()
                }
            }
            Some(Effect::Dismiss) => self.take(Input::Dismiss),
            Some(Effect::Drag) => window::drag(id),
            Some(Effect::OpenMain) => self.take(Input::Open),
            Some(Effect::Quit) => self.end(),
            Some(Effect::Copy(text)) => iced::clipboard::write(text),
            None if naming => operation::focus(screens::NAME_FIELD),
            None => Task::none(),
        }
    }

    fn take(&mut self, input: Input) -> Task<Message> {
        if let Input::Enter { watching: true } = input {
            self.entered = Some(Instant::now());
        }
        let actions = self.mode.step(input);
        // What happens around the bubble is kept, to tell why when it goes wrong.
        if !actions.is_empty() || self.mode.in_game() {
            log::write(&paths::log(), &format!("mode: {input:?} -> {actions:?}"));
        }
        let mut tasks = Vec::new();
        for action in actions {
            match self.carry_out(action) {
                Ok(task) => tasks.push(task),
                Err(error) => {
                    tasks.push(self.failed(action, &error));
                    break;
                }
            }
        }
        self.show_status();
        self.offer_game();
        Task::batch(tasks)
    }

    /// The bubble hides itself over a full screen game. One found out on the way in gets the
    /// main window back, which says why; later, opening it would take the game's focus.
    fn full_screen(&mut self, full_screen: bool) -> Task<Message> {
        log::write(&paths::log(), &format!("mode: full screen {full_screen}"));
        let entering = self.entered.is_some_and(|at| at.elapsed() < ENTERING);
        let task = if full_screen && entering && self.mode.in_game() {
            self.take(Input::Open)
        } else {
            Task::none()
        };
        self.offer_game();
        task
    }

    fn carry_out(&mut self, action: Action) -> Result<Task<Message>, String> {
        Ok(match action {
            // Seen by the mode, in `follow_game`; here only that it can be.
            Action::ShowBubble => {
                self.over_watched()?;
                Task::none()
            }
            Action::DropBubble => Task::none(),
            Action::CloseMain => {
                self.keep_place();
                self.main_handle = None;
                match self.main.take() {
                    Some((id, _)) => window::close(id),
                    None => Task::none(),
                }
            }
            Action::OpenMain => self.open_main(),
            Action::OpenPopup => self.open_popup(),
            Action::ClosePopup => match self.popup.take() {
                Some((id, _)) => window::close(id),
                None => Task::none(),
            },
            Action::FocusGame => {
                if let Some((target, _)) = &self.over {
                    let raised = lumina_overlay::focus(*target);
                    log::write(&paths::log(), &format!("mode: {raised:?}"));
                }
                Task::none()
            }
        })
    }

    fn failed(&mut self, action: Action, error: &str) -> Task<Message> {
        log::write(&paths::log(), &format!("{action:?}: {error}"));
        // Without a bubble the main window must stay.
        if action != Action::ShowBubble {
            return Task::none();
        }
        self.mode.without_bubble();
        self.open_main()
    }

    /// What lies over the watched window, made if it is not there yet.
    fn over_watched(&mut self) -> Result<(), String> {
        let (target, place) = self.app.watched().ok_or("no window is watched")?;
        if matches!(&self.over, Some((known, Some(_))) if *known == target) {
            return Ok(());
        }
        // The old one goes first.
        self.over = None;
        self.told = None;
        let place = place.map_or_else(Place::default, |[across, down]| Place { across, down });
        let app = self.app.clone();
        let made = OverGame::start(target, place, move |event| app.tell(event.into()));
        let (over, result) = match made {
            Ok(over) => (Some(over), Ok(())),
            Err(error) => (None, Err(error.to_string())),
        };
        self.over = Some((target, over));
        self.show_status();
        result
    }

    /// The subtitle lies over the watched window in any mode; the bubble only in the game.
    fn follow_game(&mut self) {
        let Some((target, _)) = self.app.watched() else {
            self.over = None;
            self.told = None;
            return;
        };
        // One that could not be made is not tried again at every message.
        if self.over.as_ref().is_none_or(|(known, _)| *known != target) {
            if let Err(error) = self.over_watched() {
                log::write(&paths::log(), &format!("over the game: {error}"));
            }
        }
        let Some((_, Some(over))) = &self.over else {
            return;
        };
        let popup = self.popup.as_ref().and(self.popup_handle);
        let drawing = self.drawing();
        let told = (self.app.subtitle(), popup, self.mode.in_game(), drawing);
        if self.told.as_ref() != Some(&told) {
            over.set_bubble(told.2);
            over.set_popup(told.1);
            over.set_drawing(told.3.clone());
            over.set_subtitle(told.0.clone());
            self.told = Some(told);
        }
    }

    /// What is drawn on the game: the areas, while the popup is on their screen.
    fn drawing(&self) -> Option<Drawing> {
        let (_, view) = self.popup.as_ref().filter(|(_, view)| view.on_game())?;
        let colour = |index| {
            let [red, green, blue, _] = style::area(index).into_rgba8();
            [red, green, blue]
        };
        Some(Drawing {
            areas: std::array::from_fn(|i| view.state.areas.get(i).copied().flatten()),
            chosen: view.chosen,
            colours: std::array::from_fn(colour),
        })
    }

    /// The area a drag on the game makes goes to the popup, as one on its picture would.
    fn area_dragged(
        &mut self,
        from: (i32, i32),
        to: (i32, i32),
        size: (i32, i32),
    ) -> Task<Message> {
        let Some((id, _)) = self.popup.as_ref().filter(|(_, view)| view.on_game()) else {
            return Task::none();
        };
        let id = *id;
        let point = |(x, y): (i32, i32)| (x as f32, y as f32);
        match dragged(point(from), point(to), point(size)) {
            Some(region) => self.act(id, view::Message::Drawn(region)),
            None => Task::none(),
        }
    }

    /// Small while drawing on the game, and as before after it. It is placed once it has
    /// its size.
    fn fit_popup(&mut self) -> Task<Message> {
        let (Some((id, view)), Some(_)) = (&self.popup, self.popup_handle) else {
            return Task::none();
        };
        let (id, small) = (*id, view.on_game());
        if small == self.small {
            return Task::none();
        }
        self.small = small;
        let size = if small { DRAWING_SIZE } else { POPUP_SIZE };
        window::resize(id, size).chain(Task::done(Message::PopupSized(id)))
    }

    /// Small, at the top of the game; else beside the bubble.
    fn place_popup(&mut self, id: window::Id) -> Task<Message> {
        let handle = self.popup_handle.filter(|_| self.is_popup(id));
        if let (Some(handle), Some((_, Some(over)))) = (handle, &self.over) {
            if self.small {
                over.place_above(handle);
            } else {
                over.place_beside(handle);
            }
        }
        Task::none()
    }

    fn open_main(&mut self) -> Task<Message> {
        if let Some((id, _)) = &self.main {
            let id = *id;
            return window::minimize(id, false)
                .chain(window::set_mode(id, Shown::Windowed))
                .chain(window::gain_focus(id));
        }
        let (id, opened) = window::open(main_settings());
        self.main = Some((id, View::new(false, &self.app)));
        self.main_handle = None;
        opened.map(Message::MainOpened)
    }

    fn show_main(&mut self, id: window::Id, handle: u64) -> Task<Message> {
        // It may have been closed again meanwhile.
        if !self.is_main(id) {
            return Task::none();
        }
        self.main_handle = Some(handle as isize);
        if let Some(place) = self.app.window_place() {
            lumina_overlay::put(handle as isize, place);
        }
        window::set_mode(id, Shown::Windowed).chain(window::gain_focus(id))
    }

    /// Notes where the main window is, if it is up.
    fn keep_place(&self) {
        if let Some(place) = self.main_handle.and_then(lumina_overlay::placement) {
            self.app.window_left(place);
        }
    }

    /// Every way out of the program goes through here.
    fn end(&self) -> Task<Message> {
        self.keep_place();
        iced::exit()
    }

    fn open_popup(&mut self) -> Task<Message> {
        let (id, opened) = window::open(popup_settings());
        self.popup = Some((id, View::new(true, &self.app)));
        self.popup_handle = None;
        self.small = false;
        opened.map(Message::PopupOpened)
    }

    fn show_popup(&mut self, id: window::Id, handle: u64) -> Task<Message> {
        // It may have been closed again meanwhile.
        if !self.is_popup(id) {
            return Task::none();
        }
        self.popup_handle = Some(handle as isize);
        if let Some((_, Some(over))) = &self.over {
            over.place_beside(handle as isize);
        }
        window::set_mode(id, Shown::Windowed).chain(window::gain_focus(id))
    }

    /// The tray offers to go into the game while that can be done.
    fn offer_game(&self) {
        if let Some(tray) = &self.tray {
            tray.offer_game(!self.mode.in_game() && self.app.can_enter());
        }
    }

    fn show_status(&self) {
        if let Some((_, Some(over))) = &self.over {
            over.set_status(match self.app.trouble() {
                (true, _) => Status::Error,
                (false, true) => Status::Paused,
                (false, false) => Status::Reading,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{model::Listed, source::Source};
    use iced::futures::channel::mpsc::unbounded;

    use super::*;
    use crate::{backend::Inner, result_file::ResultFile, session::Session};

    fn ui() -> Ui {
        let folder = std::env::temp_dir().join(format!("lumina-app-{}-ui", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let inner = Inner {
            session: Session::open(&folder.join("profiles.json")).unwrap(),
            source: None,
            feeds: Default::default(),
            ready: false,
            error: None,
            results: ResultFile::create(&folder.join("result.txt")).ok(),
            history: Default::default(),
            display: Default::default(),
        };
        let (signals, _) = unbounded();
        let (voice, _) = std::sync::mpsc::channel();
        let translator = std::sync::mpsc::channel().0;
        let app = Arc::new(App::new(
            inner,
            signals,
            voice,
            translator,
            folder.join("app.log"),
        ));
        Ui::new(app, None).0
    }

    #[test]
    fn what_lies_over_the_game_goes_by_the_watched_window_not_by_the_bubble() {
        let mut ui = ui();
        let _ = ui.update(Message::Signal(Signal::Changed));
        assert!(ui.over.is_none());
        // Not a window, so that none is made: that it was tried for is what matters.
        ui.app.lock().source = Some(Source::screen(Listed {
            id: 1,
            title: "Game".into(),
            program: String::new(),
        }));
        let _ = ui.update(Message::Signal(Signal::Changed));
        assert!(matches!(ui.over, Some((1, None))));
        assert!(!ui.mode.in_game());
        ui.app.lock().source = None;
        let _ = ui.update(Message::Signal(Signal::Changed));
        assert!(ui.over.is_none());
    }

    #[test]
    fn only_closing_the_main_window_ends_the_app() {
        let mut ui = ui();
        let main = ui.main.as_ref().unwrap().0;
        // A second request for a popup that is already gone.
        let gone = window::Id::unique();
        assert_eq!(ui.update(Message::CloseRequested(gone)).units(), 0);
        assert_eq!(ui.update(Message::CloseRequested(main)).units(), 1);
    }

    #[test]
    fn a_drag_on_the_game_draws_the_area_chosen_in_the_popup() {
        let mut ui = ui();
        ui.app.lock().source = Some(Source::screen(Listed {
            id: 1,
            title: "Game".into(),
            program: String::new(),
        }));
        let _ = ui.open_popup();
        let id = ui.popup.as_ref().unwrap().0;
        assert_eq!(ui.drawing(), None);
        let _ = ui.update(Message::View(id, view::Message::ShowAreas));
        let drawing = ui.drawing().expect("the popup is on the areas screen");
        assert!(drawing.areas[0].is_some() && drawing.areas[1].is_none());
        let _ = ui.update(Message::View(id, view::Message::Switch(1, true)));
        let _ = ui.update(Message::Signal(Signal::AreaDragged {
            from: (100, 50),
            to: (300, 250),
            size: (1000, 500),
        }));
        let drawing = ui.drawing().unwrap();
        assert_eq!(drawing.chosen, 1);
        assert_eq!(drawing.areas[1], Some([0.1, 0.1, 0.2, 0.4]));
        // Too small to be meant: the area stays.
        let _ = ui.update(Message::Signal(Signal::AreaDragged {
            from: (100, 50),
            to: (103, 52),
            size: (1000, 500),
        }));
        assert_eq!(ui.drawing().unwrap().areas[1], drawing.areas[1]);
        let _ = ui.update(Message::View(id, view::Message::Back));
        assert_eq!(ui.drawing(), None);
    }

    #[test]
    fn the_popup_is_made_small_while_drawing_and_put_back_after() {
        let mut ui = ui();
        let _ = ui.open_popup();
        let id = ui.popup.as_ref().unwrap().0;
        ui.popup_handle = Some(1);
        assert!(!ui.small);
        let opened = ui.update(Message::View(id, view::Message::ShowAreas));
        assert!(ui.small && opened.units() > 0);
        // Asked once, not at every message.
        let again = ui.update(Message::Signal(Signal::Subtitle));
        assert_eq!(again.units(), 0);
        let back = ui.update(Message::View(id, view::Message::Back));
        assert!(!ui.small && back.units() > 0);
    }

    #[test]
    fn the_popup_has_none_of_the_title_buttons() {
        let popup = popup_settings();
        // No title bar, so no buttons; with no resizing, no way to maximize either.
        assert!(!popup.decorations && !popup.resizable);
        assert!(main_settings().decorations);
    }
}
