//! What is shown, and what each thing the user does changes. No window and no widget here.

pub mod format;

use lumina_core::language::Language;
use lumina_core::names::Names;
use lumina_core::{
    profiles::{Areas, Overlay, Speech, DEFAULT_NAME},
    regions::Region,
};

use crate::{
    entry::Entry,
    model::{Listed, Picture, Snapshot},
};

/// The area of the default profile, and the one the second area starts as.
const DEFAULT_AREA: Region = [0.10, 0.855, 0.80, 0.075];
const SECOND_AREA: Region = [0.0, 0.0, 1.0, 0.2];

/// What the interface asks of the app.
pub trait Backend {
    fn state(&self) -> Snapshot;
    /// The subtitles so far, newest first.
    fn history(&self) -> Vec<Entry>;
    fn clear_history(&mut self);
    fn windows(&self) -> Result<Vec<Listed>, String>;
    fn watch(&mut self, id: isize) -> Result<(), String>;
    fn set_paused(&mut self, paused: bool);
    fn set_areas(&mut self, areas: Areas) -> Result<(), String>;
    fn set_threads(&mut self, threads: usize) -> Result<(), String>;
    fn set_language(&mut self, language: Language) -> Result<(), String>;
    fn set_translate(&mut self, translate: bool) -> Result<(), String>;
    fn set_overlay(&mut self, overlay: Overlay) -> Result<(), String>;
    fn set_speech(&mut self, speech: Speech) -> Result<(), String>;
    /// How the translation speaks, kept with the profile.
    fn set_style(&mut self, style: &str) -> Result<(), String>;
    /// The names kept untranslated, with the profile.
    fn set_names(&mut self, names: Names) -> Result<(), String>;
    fn choose_profile(&mut self, name: &str) -> Result<(), String>;
    fn create_profile(&mut self, name: &str) -> Result<(), String>;
    fn delete_profile(&mut self) -> Result<(), String>;
    fn picture(&self) -> Result<Picture, String>;
    /// Looks for a newer version, because the user asked.
    fn check_updates(&mut self);
    fn set_check_on_start(&mut self, check: bool) -> Result<(), String>;
    fn set_beta_updates(&mut self, beta: bool) -> Result<(), String>;
    fn install_update(&mut self);
}

/// What is left to whoever owns the windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    EnterGame,
    /// Open the app again with administrator rights.
    Reopen,
    /// Close the popup and give the game the focus back.
    Dismiss,
    /// Move the popup with the pointer, as a title bar would.
    Drag,
    OpenMain,
    Quit,
    Copy(String),
}

#[derive(Clone, Debug)]
pub enum Message {
    /// The app's state changed.
    Changed,
    /// A subtitle was shown or ended.
    Subtitle,
    /// The list of windows is opened or closed.
    PickWindow(bool),
    Watch(isize),
    Pause(bool),
    Threads(usize),
    Language(Language),
    Translate(bool),
    Overlay(Overlay),
    /// Of the settings.
    Tab(Tab),
    Speech(Speech),
    Style(String),
    Names(Names),
    ShowNames,
    ShowFillers,
    /// What is typed to be added to the list on screen.
    Typed(String),
    AddTyped,
    /// The blocked names are unfolded or folded away.
    ShowBlocked,
    /// A slider about reading aloud is being moved.
    SlidingSpeech(Speech),
    /// It was let go, or left.
    SlidSpeech,
    EnterGame,
    Reopen,
    ShowAreas,
    ShowSettings,
    Back,
    Retake,
    /// The area a drag draws.
    Choose(usize),
    Switch(usize, bool),
    Drawn(Region),
    DefaultAreas,
    ChooseProfile(String),
    NewProfile,
    Name(String),
    SaveName,
    CancelName,
    AskDelete,
    KeepProfile,
    Delete,
    OpenRow(String),
    Copy(String),
    ClearHistory,
    Escape,
    /// The popup was taken hold of by its header.
    Drag,
    OpenMain,
    Quit,
    CheckUpdates,
    CheckOnStart(bool),
    BetaUpdates(bool),
    /// Fetch the newer version and take it.
    Update,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Reader,
    Areas,
    Settings,
    Names,
    Fillers,
}

/// The parts of the settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// Reading subtitles off a window of the screen.
    #[default]
    Screen,
    /// The voice, which reads videos too.
    Voice,
    App,
}

#[derive(Default)]
pub struct View {
    /// Shown over the game, opened from the bubble.
    pub popup: bool,
    pub screen: Screen,
    /// Of the settings; kept while another screen is shown.
    pub tab: Tab,
    pub state: Snapshot,
    pub windows: Vec<Listed>,
    /// The list of windows is open.
    pub picking: bool,
    pub entries: Vec<Entry>,
    pub picture: Option<Picture>,
    /// What the last thing the user did failed with.
    pub failure: Option<String>,
    /// Which area a drag draws.
    pub chosen: usize,
    /// The name typed for a new profile, while asked for.
    pub naming: Option<String>,
    /// Asked whether to delete the profile.
    pub asking: bool,
    /// The history row whose measurements are open.
    pub open: Option<String>,
    /// What is typed for the list on screen.
    pub typed: String,
    pub blocked_open: bool,
    /// What the sliders show until it is kept.
    pub sliding: Option<Speech>,
}

impl View {
    /// What a window that opens now shows.
    pub fn new(popup: bool, backend: &impl Backend) -> Self {
        let mut view = Self {
            popup,
            state: backend.state(),
            entries: backend.history(),
            ..Self::default()
        };
        view.list(backend);
        view
    }

    fn list(&mut self, backend: &impl Backend) {
        match backend.windows() {
            Ok(windows) => self.windows = windows,
            Err(error) => self.failure = Some(error),
        }
    }

    fn take_picture(&mut self, backend: &impl Backend) {
        match backend.picture() {
            Ok(picture) => self.picture = Some(picture),
            Err(error) => {
                self.picture = None;
                self.failure = Some(error);
            }
        }
    }

    /// Asks for a change, and shows the state it left.
    fn change<B: Backend>(
        &mut self,
        backend: &mut B,
        ask: impl FnOnce(&mut B) -> Result<(), String>,
    ) {
        if let Err(error) = ask(backend) {
            self.failure = Some(error);
        }
        self.state = backend.state();
    }

    fn set_area(&mut self, backend: &mut impl Backend, index: usize, region: Option<Region>) {
        let mut areas = self.state.areas.clone();
        if let Some(area) = areas.get_mut(index) {
            *area = region;
            self.change(backend, |app| app.set_areas(areas));
        }
    }

    pub fn update(&mut self, message: Message, backend: &mut impl Backend) -> Option<Effect> {
        // What the user does forgets the last failure; news from the app does not.
        if !matches!(message, Message::Changed | Message::Subtitle) {
            self.failure = None;
        }
        match message {
            Message::Changed => self.state = backend.state(),
            Message::Subtitle => self.entries = backend.history(),
            Message::PickWindow(open) => {
                self.picking = open;
                if open {
                    self.list(backend);
                }
            }
            Message::Watch(id) => {
                self.picking = false;
                self.picture = None;
                self.change(backend, |app| app.watch(id));
            }
            Message::Pause(paused) => {
                backend.set_paused(paused);
                self.state = backend.state();
            }
            Message::EnterGame => return Some(Effect::EnterGame),
            Message::Translate(translate) => {
                self.change(backend, |app| app.set_translate(translate));
            }
            Message::Tab(tab) => {
                self.tab = tab;
                self.naming = None;
            }
            Message::Overlay(overlay) => {
                self.change(backend, |app| app.set_overlay(overlay));
            }
            Message::Style(style) => {
                self.change(backend, |app| app.set_style(&style));
            }
            Message::Speech(speech) => {
                self.change(backend, |app| app.set_speech(speech));
            }
            Message::Names(names) => {
                self.change(backend, |app| app.set_names(names));
            }
            Message::ShowNames => self.open_list(Screen::Names),
            Message::ShowFillers => self.open_list(Screen::Fillers),
            Message::Typed(typed) => self.typed = typed,
            Message::AddTyped => self.add_typed(backend),
            Message::ShowBlocked => self.blocked_open = !self.blocked_open,
            Message::SlidingSpeech(speech) => self.sliding = Some(speech),
            Message::SlidSpeech => {
                if let Some(speech) = self.sliding.take() {
                    self.change(backend, |app| app.set_speech(speech));
                }
            }
            Message::Threads(threads) => {
                self.change(backend, |app| app.set_threads(threads));
            }
            Message::Language(language) => {
                self.change(backend, |app| app.set_language(language));
            }
            Message::Reopen => return Some(Effect::Reopen),
            Message::ShowAreas => {
                self.picking = false;
                self.screen = Screen::Areas;
                if !self.on_game() {
                    self.take_picture(backend);
                }
            }
            Message::ShowSettings => {
                self.picking = false;
                self.screen = Screen::Settings;
            }
            Message::Back => self.leave(),
            Message::Retake => self.take_picture(backend),
            Message::Choose(index) => self.chosen = index,
            Message::Switch(index, on) => {
                self.set_area(backend, index, on.then_some(SECOND_AREA));
                if on {
                    self.chosen = index;
                }
            }
            Message::Drawn(region) => self.set_area(backend, self.chosen, Some(region)),
            Message::DefaultAreas => {
                let areas = vec![Some(DEFAULT_AREA), None];
                self.change(backend, |app| app.set_areas(areas));
            }
            Message::ChooseProfile(name) => {
                self.change(backend, |app| app.choose_profile(&name));
            }
            Message::NewProfile => self.naming = Some(String::new()),
            Message::Name(name) => self.naming = self.naming.as_ref().map(|_| name),
            Message::SaveName => {
                if let Some(name) = self.naming.take_if(|name| !name.trim().is_empty()) {
                    self.change(backend, |app| app.create_profile(&name));
                }
            }
            Message::CancelName => self.naming = None,
            // The default profile cannot be deleted.
            Message::AskDelete => self.asking = !self.on_default(),
            Message::KeepProfile => self.asking = false,
            Message::Delete => {
                self.asking = false;
                self.change(backend, Backend::delete_profile);
            }
            Message::OpenRow(key) => {
                self.open = (self.open.as_ref() != Some(&key)).then_some(key);
            }
            Message::Copy(text) => return Some(Effect::Copy(text)),
            Message::ClearHistory => {
                backend.clear_history();
                self.entries = backend.history();
                self.open = None;
            }
            // An open list is closed first, and drawing on the game is left, before the popup.
            Message::Escape if self.picking => self.picking = false,
            Message::Escape if self.on_game() => self.leave(),
            Message::Escape => return self.popup.then_some(Effect::Dismiss),
            Message::Drag => return self.popup.then_some(Effect::Drag),
            Message::OpenMain => return Some(Effect::OpenMain),
            Message::Quit => return Some(Effect::Quit),
            Message::CheckUpdates => {
                backend.check_updates();
                self.state = backend.state();
            }
            Message::BetaUpdates(beta) => {
                self.change(backend, |app| app.set_beta_updates(beta));
                backend.check_updates();
                self.state = backend.state();
            }
            Message::CheckOnStart(check) => {
                self.change(backend, |app| app.set_check_on_start(check));
            }
            Message::Update => {
                backend.install_update();
                self.state = backend.state();
            }
        }
        None
    }

    /// The areas are drawn on the game itself: in the popup, which has the game behind it.
    pub fn on_game(&self) -> bool {
        self.popup && self.screen == Screen::Areas
    }

    fn open_list(&mut self, screen: Screen) {
        self.screen = screen;
        self.naming = None;
        self.typed.clear();
        self.blocked_open = false;
    }

    /// Adds what was typed to the list on screen.
    fn add_typed(&mut self, backend: &mut impl Backend) {
        let typed = std::mem::take(&mut self.typed);
        match self.screen {
            Screen::Names => {
                let mut names = self.state.names.clone();
                names.add(&typed);
                self.change(backend, |app| app.set_names(names));
            }
            Screen::Fillers => {
                let mut speech = self.state.speech.clone();
                // A word is matched without the punctuation on it.
                let filler = typed
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase();
                if !filler.is_empty() && !speech.fillers.contains(&filler) {
                    speech.fillers.push(filler);
                    self.change(backend, |app| app.set_speech(speech));
                }
            }
            Screen::Reader | Screen::Areas | Screen::Settings => {}
        }
    }

    /// Back from a list to the settings, and from any other screen to the reader.
    fn leave(&mut self) {
        let list = matches!(self.screen, Screen::Names | Screen::Fillers);
        self.screen = if list {
            Screen::Settings
        } else {
            Screen::Reader
        };
        self.picking = false;
        self.naming = None;
        self.asking = false;
    }

    pub fn on_default(&self) -> bool {
        self.state.profile == DEFAULT_NAME
    }

    /// What is wrong, to be shown over the screen.
    pub fn problem(&self) -> Option<&str> {
        self.failure.as_deref().or(self.state.error.as_deref())
    }

    pub fn can_enter(&self) -> bool {
        self.state.window().is_some() && !self.state.full_screen
    }
}

#[cfg(test)]
mod tests;
