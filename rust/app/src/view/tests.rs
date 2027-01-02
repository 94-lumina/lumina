use crate::source::Source;
use lumina_core::language::Language;

use super::{format::tests::sample, *};

/// Stands for the app, and notes what it was asked to change.
struct Fake {
    state: Snapshot,
    entries: Vec<Entry>,
    calls: Vec<String>,
    no_picture: bool,
}

impl Fake {
    fn new() -> Self {
        Self {
            state: Snapshot {
                ready: true,
                profile: "Mặc định".into(),
                profiles: vec!["Mặc định".into()],
                areas: vec![Some(DEFAULT_AREA), None],
                ..Snapshot::default()
            },
            entries: Vec::new(),
            calls: Vec::new(),
            no_picture: false,
        }
    }

    fn game() -> Listed {
        Listed {
            id: 1,
            title: "IRON CROWN".into(),
            program: "ironcrown.exe".into(),
        }
    }
}

impl Backend for Fake {
    fn check_updates(&mut self) {
        self.calls.push("check".into());
        self.state.update = crate::model::Update::Checking;
    }

    fn set_beta_updates(&mut self, beta: bool) -> Result<(), String> {
        self.calls.push(format!("beta {beta}"));
        self.state.beta_updates = beta;
        Ok(())
    }

    fn set_check_on_start(&mut self, check: bool) -> Result<(), String> {
        self.calls.push(format!("check on start {check}"));
        self.state.check_on_start = check;
        Ok(())
    }

    fn install_update(&mut self) {
        self.calls.push("install".into());
    }

    fn set_names(&mut self, names: Names) -> Result<(), String> {
        self.state.names = names;
        Ok(())
    }
    fn set_style(&mut self, style: &str) -> Result<(), String> {
        self.state.style = style.into();
        Ok(())
    }
    fn state(&self) -> Snapshot {
        self.state.clone()
    }
    fn history(&self) -> Vec<Entry> {
        self.entries.clone()
    }
    fn clear_history(&mut self) {
        self.calls.push("clear".into());
        self.entries.clear();
    }
    fn windows(&self) -> Result<Vec<Listed>, String> {
        Ok(vec![Self::game()])
    }
    fn watch(&mut self, id: isize) -> Result<(), String> {
        self.calls.push(format!("watch {id}"));
        self.state.source = Some(Source::screen(Self::game()));
        Ok(())
    }
    fn set_paused(&mut self, paused: bool) {
        self.calls.push(format!("pause {paused}"));
        self.state.paused = paused;
    }
    fn set_translate(&mut self, translate: bool) -> Result<(), String> {
        self.calls.push(format!("translate {translate}"));
        self.state.translate = translate;
        Ok(())
    }
    fn set_overlay(&mut self, overlay: Overlay) -> Result<(), String> {
        self.calls.push(format!("overlay text {}", overlay.text));
        self.state.overlay = overlay;
        Ok(())
    }
    fn set_speech(&mut self, speech: Speech) -> Result<(), String> {
        self.calls
            .push(format!("speech {} {}", speech.on, speech.voice));
        self.state.speech = speech;
        Ok(())
    }
    fn set_threads(&mut self, threads: usize) -> Result<(), String> {
        self.calls.push(format!("threads {threads}"));
        self.state.threads = threads;
        Ok(())
    }
    fn set_language(&mut self, language: Language) -> Result<(), String> {
        self.calls.push(format!("language {language:?}"));
        self.state.language = language;
        Ok(())
    }
    fn set_areas(&mut self, areas: Areas) -> Result<(), String> {
        self.calls.push(format!("areas {areas:?}"));
        self.state.areas = areas;
        Ok(())
    }
    fn choose_profile(&mut self, name: &str) -> Result<(), String> {
        self.calls.push(format!("choose {name}"));
        self.state.profile = name.into();
        Ok(())
    }
    fn create_profile(&mut self, name: &str) -> Result<(), String> {
        self.calls.push(format!("create {name}"));
        self.state.profiles.push(name.into());
        self.state.profile = name.into();
        Ok(())
    }
    fn delete_profile(&mut self) -> Result<(), String> {
        self.calls.push("delete".into());
        let name = self.state.profile.clone();
        self.state.profiles.retain(|known| *known != name);
        self.state.profile = "Mặc định".into();
        Ok(())
    }
    fn picture(&self) -> Result<Picture, String> {
        if self.no_picture {
            return Err("Chưa lấy được ảnh".into());
        }
        Ok(Picture::sized(4, 2))
    }
}

fn run(
    view: &mut View,
    fake: &mut Fake,
    messages: impl IntoIterator<Item = Message>,
) -> Vec<Effect> {
    messages
        .into_iter()
        .filter_map(|message| view.update(message, fake))
        .collect()
}

#[test]
fn a_new_window_has_the_state_the_history_and_the_window_list() {
    let mut fake = Fake::new();
    fake.entries.push(sample(|_| {}));
    let view = View::new(false, &fake);
    assert!(view.state.ready);
    assert_eq!(view.entries.len(), 1);
    assert_eq!(view.windows, [Fake::game()]);
}

#[test]
fn a_change_of_the_app_is_shown() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    fake.state.error = Some("model file is missing".into());
    fake.entries.push(sample(|_| {}));
    run(&mut view, &mut fake, [Message::Changed]);
    assert_eq!(view.problem(), Some("model file is missing"));
    assert!(view.entries.is_empty(), "history follows its own news");
    run(&mut view, &mut fake, [Message::Subtitle]);
    assert_eq!(view.entries.len(), 1);
}

#[test]
fn a_window_is_picked_and_paused() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    assert!(!view.can_enter());
    run(
        &mut view,
        &mut fake,
        [Message::Watch(1), Message::Pause(true)],
    );
    assert_eq!(fake.calls, ["watch 1", "pause true"]);
    assert!(view.state.paused && view.can_enter());
}

#[test]
fn a_full_screen_game_cannot_be_gone_into() {
    let mut fake = Fake::new();
    fake.state.source = Some(Source::screen(Fake::game()));
    fake.state.full_screen = true;
    let view = View::new(false, &fake);
    assert!(!view.can_enter());
}

#[test]
fn what_concerns_windows_is_left_to_their_owner() {
    let mut fake = Fake::new();
    let mut view = View::new(true, &fake);
    let asked = [
        Message::Escape,
        Message::OpenMain,
        Message::Quit,
        Message::EnterGame,
        Message::Copy("text".into()),
    ];
    assert_eq!(
        run(&mut view, &mut fake, asked),
        [
            Effect::Dismiss,
            Effect::OpenMain,
            Effect::Quit,
            Effect::EnterGame,
            Effect::Copy("text".into())
        ]
    );
    let mut main = View::new(false, &fake);
    assert_eq!(run(&mut main, &mut fake, [Message::Escape]), []);
}

#[test]
fn clearing_the_history_clears_it_in_the_app() {
    let mut fake = Fake::new();
    fake.entries.push(sample(|_| {}));
    let mut view = View::new(false, &fake);
    run(&mut view, &mut fake, [Message::ClearHistory]);
    assert_eq!(fake.calls, ["clear"]);
    assert!(view.entries.is_empty());
}

#[test]
fn a_row_opens_and_closes() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    let open = || Message::OpenRow("a".into());
    run(&mut view, &mut fake, [open()]);
    assert_eq!(view.open.as_deref(), Some("a"));
    run(&mut view, &mut fake, [open()]);
    assert_eq!(view.open, None);
}

#[test]
fn the_areas_screen_takes_a_picture_and_draws_the_chosen_area() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    run(&mut view, &mut fake, [Message::ShowAreas]);
    assert_eq!(view.screen, Screen::Areas);
    assert!(view.picture.is_some());
    run(
        &mut view,
        &mut fake,
        [Message::Drawn([0.1, 0.5, 0.5, 0.25])],
    );
    assert_eq!(fake.calls, ["areas [Some([0.1, 0.5, 0.5, 0.25]), None]"]);
    run(&mut view, &mut fake, [Message::Back]);
    assert_eq!(view.screen, Screen::Reader);
}

#[test]
fn the_second_area_is_switched_on_chosen_and_drawn_and_default_brings_one_back() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    run(&mut view, &mut fake, [Message::Switch(1, true)]);
    assert_eq!(view.chosen, 1);
    assert_eq!(view.state.areas, [Some(DEFAULT_AREA), Some(SECOND_AREA)]);
    run(&mut view, &mut fake, [Message::Drawn([0.0, 0.0, 0.5, 0.5])]);
    assert_eq!(view.state.areas[1], Some([0.0, 0.0, 0.5, 0.5]));
    run(&mut view, &mut fake, [Message::DefaultAreas]);
    assert_eq!(view.state.areas, [Some(DEFAULT_AREA), None]);
    run(&mut view, &mut fake, [Message::Choose(0)]);
    assert_eq!(view.chosen, 0);
}

#[test]
fn a_profile_is_created_and_deleted_only_after_asking() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    run(&mut view, &mut fake, [Message::AskDelete]);
    assert!(!view.asking, "the default profile stays");
    run(
        &mut view,
        &mut fake,
        [
            Message::NewProfile,
            Message::Name("  ".into()),
            Message::SaveName,
        ],
    );
    assert!(fake.calls.is_empty() && view.naming.is_some());
    run(
        &mut view,
        &mut fake,
        [
            Message::Name("Mặc định thứ hai".into()),
            Message::SaveName,
            Message::AskDelete,
            Message::KeepProfile,
        ],
    );
    assert_eq!(view.naming, None);
    assert!(!view.asking);
    run(&mut view, &mut fake, [Message::AskDelete, Message::Delete]);
    assert_eq!(fake.calls, ["create Mặc định thứ hai", "delete"]);
    assert_eq!(view.state.profiles, ["Mặc định"]);
    run(
        &mut view,
        &mut fake,
        [Message::ChooseProfile("Mặc định".into())],
    );
    assert_eq!(
        fake.calls.last().map(String::as_str),
        Some("choose Mặc định")
    );
}

#[test]
fn a_picture_that_cannot_be_had_is_told() {
    let mut fake = Fake::new();
    fake.no_picture = true;
    let mut view = View::new(false, &fake);
    run(&mut view, &mut fake, [Message::ShowAreas]);
    assert_eq!(view.problem(), Some("Chưa lấy được ảnh"));
    assert!(view.picture.is_none());
    run(&mut view, &mut fake, [Message::Back]);
    assert_eq!(view.problem(), None, "the next action forgets it");
}

#[test]
fn reopening_is_left_to_whoever_owns_the_windows() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    assert_eq!(
        run(&mut view, &mut fake, [Message::Reopen]),
        [Effect::Reopen]
    );
}

#[test]
fn a_choice_of_language_goes_to_the_app() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    run(
        &mut view,
        &mut fake,
        [Message::Language(Language::Vietnamese)],
    );
    assert_eq!(fake.calls, ["language Vietnamese"]);
    assert_eq!(view.state.language, Language::Vietnamese);
}

#[test]
fn a_choice_of_threads_goes_to_the_app() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    run(&mut view, &mut fake, [Message::Threads(1)]);
    assert_eq!(fake.calls, ["threads 1"]);
    assert_eq!(view.state.threads, 1);
}

#[test]
fn a_tick_of_the_overlay_goes_to_the_app() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    let off = Overlay {
        text: false,
        ..Overlay::default()
    };
    run(&mut view, &mut fake, [Message::Overlay(off)]);
    assert_eq!(fake.calls, ["overlay text false"]);
    assert_eq!(view.state.overlay, off);
}

#[test]
fn a_choice_about_reading_aloud_is_asked_for_and_shown() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    let on = Speech {
        on: true,
        ..Speech::default()
    };
    run(&mut view, &mut fake, [Message::Speech(on.clone())]);
    assert_eq!(fake.calls, ["speech true vm_adam"]);
    assert_eq!(view.state.speech, on);
}

#[test]
fn a_slider_is_kept_once_it_is_let_go() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    let at = |speed| Speech {
        on: true,
        speeds: [("vm_adam".to_string(), speed)].into(),
        ..Speech::default()
    };
    let moved = [
        Message::SlidingSpeech(at(1.1)),
        Message::SlidingSpeech(at(1.2)),
    ];
    run(&mut view, &mut fake, moved);
    assert!(fake.calls.is_empty());
    assert_eq!(view.sliding, Some(at(1.2)));
    // Let go, then the pointer leaves.
    run(
        &mut view,
        &mut fake,
        [Message::SlidSpeech, Message::SlidSpeech],
    );
    assert_eq!(fake.calls, ["speech true vm_adam"]);
    assert_eq!(view.state.speech, at(1.2));
    assert_eq!(view.sliding, None);
}

#[test]
fn the_settings_open_and_are_left() {
    let mut fake = Fake::new();
    let mut view = View::new(true, &fake);
    run(&mut view, &mut fake, [Message::ShowSettings]);
    assert_eq!(view.screen, Screen::Settings);
    run(&mut view, &mut fake, [Message::Back]);
    assert_eq!(view.screen, Screen::Reader);
}

#[test]
fn the_popup_draws_the_areas_on_the_game_and_takes_no_picture() {
    let mut fake = Fake::new();
    let mut popup = View::new(true, &fake);
    assert!(!popup.on_game());
    popup.update(Message::ShowAreas, &mut fake);
    assert!(popup.on_game() && popup.picture.is_none());
    // Esc ends the drawing; only after that does it close the popup.
    assert_eq!(popup.update(Message::Escape, &mut fake), None);
    assert_eq!(popup.screen, Screen::Reader);
    assert_eq!(
        popup.update(Message::Escape, &mut fake),
        Some(Effect::Dismiss)
    );
    // The main window has no game behind it: it draws on a picture as before.
    let mut main = View::new(false, &fake);
    main.update(Message::ShowAreas, &mut fake);
    assert!(!main.on_game() && main.picture.is_some());
}

#[test]
fn the_popup_has_no_title_bar_and_is_dragged_by_its_header() {
    let mut fake = Fake::new();
    let mut popup = View::new(true, &fake);
    assert_eq!(popup.update(Message::Drag, &mut fake), Some(Effect::Drag));
    let mut main = View::new(false, &fake);
    assert_eq!(main.update(Message::Drag, &mut fake), None);
}

#[test]
fn the_list_of_windows_opens_and_closes() {
    let mut fake = Fake::new();
    let mut view = View::new(true, &fake);
    view.windows.clear();
    view.update(Message::PickWindow(true), &mut fake);
    // Listed anew as it opens.
    assert!(view.picking && !view.windows.is_empty());
    view.update(Message::PickWindow(false), &mut fake);
    assert!(!view.picking);
    for closes in [
        Message::Watch(1),
        Message::ShowAreas,
        Message::ShowSettings,
        Message::Back,
    ] {
        view.update(Message::PickWindow(true), &mut fake);
        view.update(closes.clone(), &mut fake);
        assert!(!view.picking, "{closes:?}");
        view.update(Message::Back, &mut fake);
    }
    // Esc closes the list first, and the popup only after that.
    view.update(Message::PickWindow(true), &mut fake);
    assert_eq!(view.update(Message::Escape, &mut fake), None);
    assert!(!view.picking);
    assert_eq!(
        view.update(Message::Escape, &mut fake),
        Some(Effect::Dismiss)
    );
}

#[test]
fn what_is_typed_goes_to_the_list_on_screen_and_back_leads_to_the_settings() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    run(
        &mut view,
        &mut fake,
        [
            Message::ShowSettings,
            Message::ShowNames,
            Message::Typed(" Mirel ".into()),
            Message::AddTyped,
        ],
    );
    assert_eq!(view.state.names.known, ["Mirel"]);
    assert_eq!(view.typed, "");
    run(&mut view, &mut fake, [Message::Back]);
    assert_eq!(view.screen, Screen::Settings);
    run(
        &mut view,
        &mut fake,
        [
            Message::ShowFillers,
            Message::Typed("Aha".into()),
            Message::AddTyped,
            Message::Typed("aha...".into()),
            Message::AddTyped,
        ],
    );
    let added = view.state.speech.fillers.iter().filter(|f| *f == "aha");
    assert_eq!(added.count(), 1);
    let fillers = &view.state.speech.fillers;
    assert!(!fillers.iter().any(|filler| filler.ends_with('.')));
    run(&mut view, &mut fake, [Message::Back, Message::Back]);
    assert_eq!(view.screen, Screen::Reader);
    run(
        &mut view,
        &mut fake,
        [
            Message::ShowSettings,
            Message::NewProfile,
            Message::ShowNames,
        ],
    );
    assert_eq!(view.naming, None, "a name half typed is dropped");
}

#[test]
fn what_is_asked_about_updates_reaches_the_app() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    run(
        &mut view,
        &mut fake,
        [
            Message::CheckUpdates,
            Message::CheckOnStart(false),
            Message::Update,
        ],
    );
    assert_eq!(fake.calls, ["check", "check on start false", "install"]);
    assert_eq!(view.state.update, crate::model::Update::Checking);
    assert!(!view.state.check_on_start);
}

#[test]
fn turning_the_trial_releases_on_or_off_looks_again_at_once() {
    let mut fake = Fake::new();
    let mut view = View::new(false, &fake);
    run(
        &mut view,
        &mut fake,
        [Message::BetaUpdates(true), Message::BetaUpdates(false)],
    );
    // What was offered before the change may no longer be what is on offer.
    assert_eq!(fake.calls, ["beta true", "check", "beta false", "check"]);
    assert!(!view.state.beta_updates);
}

#[test]
fn translating_is_switched_and_the_tab_is_kept_over_a_list() {
    let mut app = Fake::new();
    let mut view = View::new(false, &app);
    view.update(Message::ShowSettings, &mut app);
    assert_eq!(view.tab, Tab::Screen);
    view.update(Message::Translate(true), &mut app);
    assert!(view.state.translate);
    assert_eq!(app.calls, ["translate true"]);
    view.update(Message::Tab(Tab::Voice), &mut app);
    view.update(Message::ShowFillers, &mut app);
    view.update(Message::Back, &mut app);
    assert_eq!((view.screen, view.tab), (Screen::Settings, Tab::Voice));
}
