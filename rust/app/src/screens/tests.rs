use crate::source::Source;
use std::path::PathBuf;

use iced::{mouse, Event, Point, Size};
use iced_test::Simulator;
use lumina_core::profiles::{Align, Overlay, Speech};

use lumina_core::language::Language;

use super::{view, Id, DELETE, GEAR, HANDLE, NEW, PAUSE, PICTURE, PLAY};
use crate::{
    entry::Entry,
    model::{Listed, Picture, Snapshot, Update},
    style,
    view::{format::tests::sample, Message, Screen, Tab, View},
};

fn game() -> Listed {
    Listed {
        id: 1,
        title: "IRON CROWN".into(),
        program: "ironcrown.exe".into(),
    }
}

fn reader() -> View {
    View {
        state: Snapshot {
            ready: true,
            source: Some(Source::screen(game())),
            profile: "Mặc định".into(),
            profiles: vec!["Mặc định".into()],
            areas: vec![Some([0.10, 0.855, 0.80, 0.075]), None],
            threads: 2,
            ..Snapshot::default()
        },
        windows: vec![game()],
        ..View::default()
    }
}

fn settings() -> View {
    View {
        screen: Screen::Settings,
        ..reader()
    }
}

fn voice_tab() -> View {
    View {
        tab: Tab::Voice,
        ..settings()
    }
}

fn app_tab() -> View {
    View {
        tab: Tab::App,
        ..settings()
    }
}

fn areas() -> View {
    View {
        screen: Screen::Areas,
        picture: Some(Picture::sized(1280, 720)),
        ..reader()
    }
}

/// The interface as it lies in a window of the popup's size.
fn shown(view_of: &View) -> Simulator<'_, Message> {
    Simulator::with_size(style::settings(), Size::new(440.0, 620.0), view(view_of))
}

/// What clicking the text says.
fn clicked(view_of: &View, label: &str) -> Vec<Message> {
    let mut screen = shown(view_of);
    screen
        .click(label)
        .unwrap_or_else(|error| panic!("{label}: {error}"));
    screen.into_messages().collect()
}

fn has(view_of: &View, label: &str) -> bool {
    shown(view_of).find(label).is_ok()
}

fn says(messages: &[Message], wanted: &Message) -> bool {
    messages
        .iter()
        .any(|message| format!("{message:?}") == format!("{wanted:?}"))
}

#[test]
fn the_reader_offers_the_areas_pausing_and_going_into_the_game() {
    let view = reader();
    assert!(says(&clicked(&view, "Vùng"), &Message::ShowAreas));
    assert!(says(&clicked(&view, PAUSE), &Message::Pause(true)));
    assert!(says(
        &clicked(&view, "Hiện popup trong game"),
        &Message::EnterGame
    ));
    assert!(has(&view, "Đang chờ phụ đề…"));
    let mut paused = reader();
    paused.state.paused = true;
    assert!(says(&clicked(&paused, PLAY), &Message::Pause(false)));
}

#[test]
fn nothing_can_be_entered_or_paused_without_a_window() {
    let mut view = reader();
    view.state.source = None;
    assert!(clicked(&view, "Hiện popup trong game").is_empty());
    assert!(clicked(&view, PAUSE).is_empty());
    assert!(has(&view, "Chọn cửa sổ game để bắt đầu"));
}

#[test]
fn a_full_screen_game_locks_the_bubble_and_says_why() {
    let mut view = reader();
    view.state.full_screen = true;
    assert!(clicked(&view, "Hiện popup trong game").is_empty());
    assert!(has(&view, super::FULL_SCREEN));
    assert!(!has(&view, super::HOTKEY));
    assert!(has(&reader(), super::HOTKEY));
}

#[test]
fn a_game_run_as_administrator_offers_to_reopen_instead_of_naming_the_key() {
    let mut view = reader();
    view.state.source = Some(Source::Screen {
        window: game(),
        out_of_reach: true,
    });
    assert!(has(&view, super::OUT_OF_REACH));
    assert!(!has(&view, super::HOTKEY));
    assert!(says(&clicked(&view, super::REOPEN), &Message::Reopen));
    assert!(!has(&reader(), super::REOPEN));
}

#[test]
fn both_windows_lead_to_the_settings_which_hold_what_is_seldom_changed() {
    for popup in [false, true] {
        let mut view = reader();
        view.popup = popup;
        assert!(says(&clicked(&view, GEAR), &Message::ShowSettings));
        for seldom in ["Tiếng Việt", "1 luồng", "Sub gốc", "Canh giữa"] {
            assert!(!has(&view, seldom), "{seldom}");
        }
    }
}

#[test]
fn the_settings_are_in_three_tabs() {
    let view = settings();
    for (label, tab) in [
        ("Màn hình", Tab::Screen),
        ("Giọng đọc", Tab::Voice),
        ("Ứng dụng", Tab::App),
    ] {
        assert!(says(&clicked(&view, label), &Message::Tab(tab)), "{label}");
    }
    assert!(says(&clicked(&view, "Quay lại"), &Message::Back));
    let english = Message::Language(Language::English);
    let vietnamese = Message::Language(Language::Vietnamese);
    assert!(says(&clicked(&view, "Tiếng Anh"), &english));
    assert!(says(&clicked(&view, "Tiếng Việt"), &vietnamese));
    assert!(!has(&view, "1 luồng") && !has(&view, "Tốc độ"));
    let view = app_tab();
    assert!(says(&clicked(&view, "1 luồng"), &Message::Threads(1)));
    assert!(says(&clicked(&view, "2 luồng"), &Message::Threads(2)));
    assert!(!has(&view, "Tiếng Việt"));
}

#[test]
fn each_box_of_the_overlay_says_its_change_in_both_windows() {
    let usual = Overlay::default();
    for popup in [false, true] {
        let mut view = settings();
        view.popup = popup;
        for (label, wanted) in [
            (
                "Sub gốc",
                Overlay {
                    text: false,
                    ..usual
                },
            ),
            (
                "Lần đọc đầu",
                Overlay {
                    first_read: true,
                    ..usual
                },
            ),
            (
                "Lúc chốt",
                Overlay {
                    settle: true,
                    ..usual
                },
            ),
            (
                "Số lần khớp",
                Overlay {
                    matching: true,
                    ..usual
                },
            ),
            (
                "Canh trái",
                Overlay {
                    align: Align::Left,
                    ..usual
                },
            ),
            (
                "Canh phải",
                Overlay {
                    align: Align::Right,
                    ..usual
                },
            ),
            ("Canh giữa", usual),
        ] {
            let said = clicked(&view, label);
            assert!(says(&said, &Message::Overlay(wanted)), "{label}: {said:?}");
        }
        // Nothing to show until translating is asked for.
        assert!(clicked(&view, "Bản dịch").is_empty());
        view.state.translate = true;
        let shown = Message::Overlay(Overlay {
            translated: true,
            ..usual
        });
        assert!(says(&clicked(&view, "Bản dịch"), &shown));
        // Vietnamese subtitles are not translated.
        view.state.language = Language::Vietnamese;
        assert!(clicked(&view, "Bản dịch").is_empty());
    }
}

#[test]
fn translating_has_its_own_switch_for_english_and_brings_its_choices() {
    const SWITCH: &str = "Dịch sang tiếng Việt";
    let mut view = settings();
    assert!(says(&clicked(&view, SWITCH), &Message::Translate(true)));
    assert!(!has(&view, "Xưng hô") && !has(&view, "Từ không dịch"));
    view.state.translate = true;
    assert!(says(&clicked(&view, SWITCH), &Message::Translate(false)));
    assert!(has(&view, "Xưng hô"));
    view.state.names.add("Mirel");
    assert!(says(&clicked(&view, "Danh sách (1)"), &Message::ShowNames));
    let mut off = view.state.names.clone();
    off.keep = false;
    let said = clicked(&view, "Từ không dịch");
    assert!(says(&said, &Message::Names(off)));
    view.state.language = Language::Vietnamese;
    for gone in [SWITCH, "Xưng hô", "Từ không dịch"] {
        assert!(!has(&view, gone), "{gone}");
    }
}

#[test]
fn the_profile_is_chosen_in_the_screens_tab() {
    let mut view = settings();
    assert!(says(&clicked(&view, NEW), &Message::NewProfile));
    view.state.profile = "Crown".into();
    view.asking = true;
    assert!(has(&view, "Vùng, xưng hô và từ không dịch của nó sẽ mất."));
}

#[test]
fn reading_the_screen_is_offered_while_translating_with_its_volume() {
    let mut view = settings();
    assert!(!has(&view, "Đọc phụ đề thành tiếng"));
    view.state.translate = true;
    assert!(has(&view, "Đọc phụ đề thành tiếng"));
    assert!(!has(&view, "Âm lượng"), "nothing is read");
    view.state.speech.on = true;
    assert!(has(&view, "Âm lượng"));
}

#[test]
fn the_voice_is_chosen_whether_or_not_the_screen_is_read() {
    // Videos are read by it too.
    let mut view = voice_tab();
    assert!(!view.state.speech.on);
    for shown in ["Giọng", "Tốc độ", "Bỏ từ đệm"] {
        assert!(has(&view, shown), "{shown}");
    }
    let mut kept = view.state.speech.clone();
    kept.skip_fillers = false;
    assert!(says(&clicked(&view, "Bỏ từ đệm"), &Message::Speech(kept)));
    assert!(says(
        &clicked(&view, "Sửa danh sách"),
        &Message::ShowFillers
    ));
    assert!(!has(&view, "Âm nền còn"), "not asked for");
    let mut lowered = view.state.speech.clone();
    lowered.duck = true;
    let said = clicked(&view, "Giảm âm game, video khi đọc");
    assert!(says(&said, &Message::Speech(lowered.clone())));
    view.state.speech = lowered;
    assert!(has(&view, "Âm nền còn") && has(&view, "30%"));
}

fn listed(screen: Screen) -> View {
    View { screen, ..reader() }
}

#[test]
fn the_names_are_removed_added_and_taken_back() {
    let mut view = listed(Screen::Names);
    assert!(has(&view, "Chưa có từ nào. Tên riêng được học khi dịch."));
    view.state.names.add("Mirel");
    let mut removed = view.state.names.clone();
    removed.block("Mirel");
    assert!(says(
        &clicked(&view, DELETE),
        &Message::Names(removed.clone())
    ));
    // The default profile serves every game without one of its own.
    assert!(has(&view, "Dùng chung cho các game chưa có profile riêng."));
    view.typed = "Aldren".into();
    assert!(says(&clicked(&view, "Thêm"), &Message::AddTyped));
    view.state.names = removed.clone();
    assert!(!has(&view, "Khôi phục"), "folded away at first");
    assert!(says(&clicked(&view, "Đã chặn (1)"), &Message::ShowBlocked));
    view.blocked_open = true;
    let mut restored = removed;
    restored.add("Mirel");
    assert!(says(
        &clicked(&view, "Khôi phục"),
        &Message::Names(restored)
    ));
    assert!(says(&clicked(&view, "Quay lại"), &Message::Back));
}

#[test]
fn the_fillers_are_removed_added_and_reset() {
    let mut view = listed(Screen::Fillers);
    view.state.speech.fillers = vec!["uh".into()];
    let mut none = view.state.speech.clone();
    none.fillers.clear();
    assert!(says(&clicked(&view, DELETE), &Message::Speech(none)));
    let mut usual = view.state.speech.clone();
    usual.fillers = Speech::default().fillers;
    assert!(says(
        &clicked(&view, "Khôi phục mặc định"),
        &Message::Speech(usual)
    ));
    view.typed = "mm".into();
    assert!(says(&clicked(&view, "Thêm"), &Message::AddTyped));
}

#[test]
fn the_reader_shows_the_translation_under_the_line_while_translating() {
    let mut view = reader();
    view.state.translate = true;
    view.entries = vec![sample(|e| {
        e.done = false;
        e.translation = Some("Cây cầu cũ".into());
    })];
    assert!(has(&view, "Cây cầu cũ"));
}

#[test]
fn reading_aloud_is_switched_on_both_screens_and_only_for_vietnamese() {
    const SWITCH: &str = "Đọc phụ đề thành tiếng";
    for mut view in [reader(), settings()] {
        assert!(!has(&view, SWITCH), "English is not read");
        view.state.language = Language::Vietnamese;
        let on = Speech {
            on: true,
            ..Speech::default()
        };
        assert!(says(&clicked(&view, SWITCH), &Message::Speech(on.clone())));
        view.state.speech = on;
        assert!(says(
            &clicked(&view, SWITCH),
            &Message::Speech(Speech::default())
        ));
        // Its volume is beside it in the settings, the rest in the voice's tab.
        let chosen_there = view.screen == Screen::Settings;
        view.state.speech.on = true;
        assert_eq!(has(&view, "Âm lượng"), chosen_there);
        assert!(!has(&view, "Tốc độ"));
    }
}

#[test]
fn a_voice_shows_its_speed_and_goes_back_to_its_usual_one() {
    let mut view = voice_tab();
    view.state.speech.voice = "vm_duc_tri".into();
    assert!(has(&view, "1.3x"));
    // Nothing to go back to.
    assert!(clicked(&view, "Mặc định 1.3x").is_empty());
    let usual = view.state.speech.clone();
    view.state.speech.speeds.insert("vm_duc_tri".into(), 1.6);
    assert!(has(&view, "1.6x"));
    assert!(says(
        &clicked(&view, "Mặc định 1.3x"),
        &Message::Speech(usual)
    ));
}

#[test]
fn the_speed_slider_says_it_moves_and_then_that_it_is_let_go() {
    let view_of = voice_tab();
    let mut screen = shown(&view_of);
    let label = screen.find("Tốc độ").unwrap().bounds();
    // The slider lies to the right of its name.
    screen.point_at(Point::new(label.x + label.width + 100.0, label.center_y()));
    screen.simulate([
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
    let said: Vec<Message> = screen.into_messages().collect();
    assert!(
        matches!(said[..], [Message::SlidingSpeech(_), Message::SlidSpeech]),
        "{said:?}"
    );
}

#[test]
fn a_window_with_a_long_title_is_named_whole_in_the_open_list() {
    let mut view = reader();
    let long = "A game with a very long title that has to be cut to one line of the field";
    view.windows.push(Listed {
        id: 7,
        title: long.into(),
        program: "other.exe".into(),
    });
    // The field names the watched one and opens the list.
    assert!(says(
        &clicked(&view, "IRON CROWN"),
        &Message::PickWindow(true)
    ));
    assert!(!has(&view, long));
    view.picking = true;
    let mut screen = shown(&view);
    let name = screen.find(long).unwrap().bounds();
    // Over more than one line, within the window.
    assert!(
        name.height > 30.0 && name.x + name.width <= 440.0,
        "{name:?}"
    );
    assert!(says(&clicked(&view, long), &Message::Watch(7)));
    // A click beside the list closes it, and reaches nothing under it.
    let mut screen = shown(&view);
    screen.point_at(Point::new(220.0, 600.0));
    screen.simulate([
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
    let said: Vec<Message> = screen.into_messages().collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(says(&said, &Message::PickWindow(false)), "{said:?}");
}

#[test]
fn a_long_title_of_the_watched_window_is_cut_in_the_field() {
    let mut view = reader();
    let long = "A game with a very long title that has to be cut to one line of the field";
    let watched = Listed {
        title: long.into(),
        ..game()
    };
    view.windows = vec![watched.clone()];
    view.state.source = Some(Source::screen(watched));
    assert!(!has(&view, long));
}

#[test]
fn the_popup_leads_to_the_main_window_and_out() {
    let mut view = reader();
    view.popup = true;
    assert!(says(&clicked(&view, "Mở cửa sổ"), &Message::OpenMain));
    assert!(says(&clicked(&view, "Thoát"), &Message::Quit));
    assert!(!has(&view, "Hiện popup trong game"));
    assert!(!has(&reader(), "Thoát"));
}

#[test]
fn what_went_wrong_is_shown() {
    let mut view = reader();
    view.failure = Some("Cửa sổ đó không còn nữa.".into());
    assert!(has(&view, "Cửa sổ đó không còn nữa."));
}

fn line(change: impl FnOnce(&mut Entry)) -> View {
    View {
        entries: vec![sample(change)],
        ..reader()
    }
}

#[test]
fn a_history_row_opens_and_its_text_can_be_copied() {
    let view = line(|e| e.done = true);
    let text = "The old bridge will not hold us both.";
    assert!(says(
        &clicked(&view, "1:05.2"),
        &Message::OpenRow("0:1.000000".into())
    ));
    assert!(has(&view, "đọc đầu 120 ms · chốt 0.31 s · khớp 2/3"));
    assert!(!has(&view, "Chốt vì"));
    let mut open = line(|e| e.done = true);
    open.open = Some("0:1.000000".into());
    assert!(has(&open, "Chốt vì"));
    // The button is below all the measurements.
    let mut tall = Simulator::with_size(
        style::settings(),
        Size::new(440.0, 2000.0),
        super::view(&open),
    );
    tall.click("Chép").unwrap();
    let copied: Vec<Message> = tall.into_messages().collect();
    assert!(says(&copied, &Message::Copy(text.into())));
    assert!(says(&clicked(&view, "Xóa lịch sử"), &Message::ClearHistory));
    assert!(clicked(&reader(), "Xóa lịch sử").is_empty());
}

#[test]
fn a_row_of_the_second_area_is_numbered() {
    let view = line(|e| e.area = 1);
    assert!(has(&view, "2"));
}

#[test]
fn the_areas_screen_goes_back_retakes_and_restores() {
    let view = areas();
    assert!(says(&clicked(&view, "Quay lại"), &Message::Back));
    assert!(says(&clicked(&view, "Chụp lại"), &Message::Retake));
    assert!(says(&clicked(&view, "Mặc định"), &Message::DefaultAreas));
    assert!(says(&clicked(&view, NEW), &Message::NewProfile));
}

#[test]
fn only_a_named_profile_can_be_deleted_and_that_is_asked_first() {
    assert!(clicked(&areas(), DELETE).is_empty());
    let mut named = areas();
    named.state.profile = "Crown".into();
    named.state.profiles.push("Crown".into());
    assert!(says(&clicked(&named, DELETE), &Message::AskDelete));
    named.asking = true;
    assert!(has(&named, "Xóa profile \"Crown\"?"));
    assert!(says(&clicked(&named, "Đồng ý"), &Message::Delete));
    assert!(says(&clicked(&named, "Không"), &Message::KeepProfile));
    // The question lies over the screen.
    assert!(clicked(&named, "Chụp lại").is_empty());
}

#[test]
fn a_new_profile_is_named_saved_or_given_up() {
    let mut view = areas();
    view.naming = Some("Crown".into());
    assert!(says(&clicked(&view, "Lưu"), &Message::SaveName));
    assert!(says(&clicked(&view, "Hủy"), &Message::CancelName));
    view.naming = Some("  ".into());
    assert!(clicked(&view, "Lưu").is_empty());
}

fn pointer(screen: &mut Simulator<'_, Message>, event: mouse::Event, at: Point) {
    screen.point_at(at);
    screen.simulate([Event::Mouse(event)]);
}

#[test]
fn dragging_over_the_picture_draws_an_area() {
    let view = areas();
    let mut screen = shown(&view);
    let bounds = screen.find(Id::new(PICTURE)).unwrap().bounds();
    let ratio = bounds.width / bounds.height;
    assert!((ratio - 16.0 / 9.0).abs() < 0.02, "{bounds:?}");
    let at = |x: f32, y: f32| Point::new(bounds.x + bounds.width * x, bounds.y + bounds.height * y);
    let left = mouse::Button::Left;
    pointer(
        &mut screen,
        mouse::Event::ButtonPressed(left),
        at(0.25, 0.5),
    );
    let to = at(0.75, 0.75);
    pointer(&mut screen, mouse::Event::CursorMoved { position: to }, to);
    pointer(&mut screen, mouse::Event::ButtonReleased(left), to);
    let drawn: Vec<Message> = screen.into_messages().collect();
    let [Message::Drawn(region)] = drawn.as_slice() else {
        panic!("{drawn:?}");
    };
    for (got, wanted) in region.iter().zip([0.25, 0.5, 0.5, 0.25]) {
        assert!((got - wanted).abs() < 0.01, "{region:?}");
    }
}

#[test]
fn the_second_area_is_switched_on_by_its_box() {
    assert!(says(&clicked(&areas(), "bật"), &Message::Switch(1, true)));
}

#[test]
fn without_a_picture_the_screen_says_so() {
    let mut view = areas();
    view.picture = None;
    assert!(has(&view, "Chưa có ảnh chụp cửa sổ."));
}

/// Pictures of the screens, to look at: `LUMINA_SHOTS=<folder> cargo test -- --ignored`.
#[test]
#[ignore = "writes pictures for a person to look at"]
fn pictures_of_the_screens() {
    let folder = PathBuf::from(std::env::var_os("LUMINA_SHOTS").expect("LUMINA_SHOTS"));
    let mut opened = line(|e| e.done = true);
    opened.entries.push(sample(|e| {
        e.key = "1:2".into();
        e.area = 1;
        e.text = "A much longer line of a subtitle that has to wrap in the narrow window.".into();
    }));
    opened.open = Some("0:1.000000".into());
    let mut rows = line(|e| e.done = false);
    rows.entries = (0..40)
        .map(|i| {
            sample(|e| {
                e.key = i.to_string();
                e.area = i % 3;
                e.done = i != 0;
            })
        })
        .collect();
    let mut aloud = line(|_| {});
    aloud.state.language = Language::Vietnamese;
    aloud.state.speech.on = true;
    let mut popup = line(|_| {});
    popup.popup = true;
    popup.failure = Some("Chưa lấy được ảnh: cửa sổ đang thu nhỏ.".into());
    let mut named = areas();
    named.state.profile = "Crown".into();
    named.state.profiles.push("Crown".into());
    named.state.areas = vec![Some([0.10, 0.855, 0.80, 0.075]), Some([0.0, 0.0, 1.0, 0.2])];
    let mut naming = areas();
    naming.naming = Some("Tiếng Việt có dấu".into());
    let mut asking = areas();
    asking.state.profile = "Crown".into();
    asking.asking = true;
    let mut chosen = settings();
    chosen.state.language = Language::Vietnamese;
    chosen.state.speech.on = true;
    chosen.state.speech.duck = true;
    chosen.state.speech.voice = "vf_kim_thanh".into();
    let voiced = View {
        tab: Tab::Voice,
        state: chosen.state.clone(),
        ..settings()
    };
    let translate = |view: &mut View| {
        view.state.translate = true;
        view.state.overlay.translated = true;
        view.state.style = "epic".into();
        for entry in &mut view.entries {
            entry.translation = Some("Cây cầu cũ sẽ không đỡ nổi cả hai chúng ta.".into());
        }
    };
    let mut translated = line(|e| e.done = false);
    translate(&mut translated);
    let mut styled = settings();
    translate(&mut styled);
    let mut long = line(|_| {});
    let title = "IRON CROWN — Chapter Three: The Old Bridge at Night (Direct3D 12, 64-bit)";
    long.state.source = Some(Source::screen(Listed {
        title: title.into(),
        ..game()
    }));
    let other = Listed { id: 2, ..game() };
    long.windows = vec![long.state.window().unwrap().clone(), other];
    // The list opened over the screen.
    let opened = View {
        picking: true,
        windows: long.windows.clone(),
        state: long.state.clone(),
        ..reader()
    };
    let mut opened_list = shown(&opened);
    let _ = std::fs::remove_file(folder.join("list-open-tiny-skia.png"));
    let taken = opened_list.snapshot(&style::theme()).unwrap();
    assert!(taken.matches_image(folder.join("list-open")).unwrap());
    let mut names = listed(Screen::Names);
    names.state.profile = "Crown".into();
    names.state.names.add("Aldren the Bold");
    names.state.names.add("Mirel");
    names.state.names.block("Aldrcn");
    names.blocked_open = true;
    let fillers = listed(Screen::Fillers);
    for (name, view_of) in [
        ("reader-open", &opened),
        ("names", &names),
        ("fillers", &fillers),
        ("reader-rows", &rows),
        ("popup", &popup),
        ("reader-aloud", &aloud),
        ("settings", &chosen),
        ("reader-translated", &translated),
        ("settings-translating", &styled),
        ("settings-voice", &voiced),
        ("settings-app", &app_tab()),
        ("areas", &named),
        ("areas-naming", &naming),
        ("areas-asking", &asking),
    ] {
        let path = folder.join(name);
        // The renderer's name is added to the file's.
        let _ = std::fs::remove_file(folder.join(format!("{name}-tiny-skia.png")));
        let taken = shown(view_of).snapshot(&style::theme()).unwrap();
        assert!(taken.matches_image(path).unwrap());
    }
    let offered = with_update(reader(), Update::Available("0.2.0".into()));
    let failed = with_update(
        reader(),
        Update::Failed("Không kết nối được, hãy kiểm tra mạng.".into()),
    );
    let mut done = with_update(reader(), Update::Installing(40));
    done.state.updated = true;
    // The version is at the foot of the settings: a window tall enough to show it.
    let versions = with_update(app_tab(), Update::Available("0.2.0".into()));
    for (name, view_of, height) in [
        ("update-offered", &offered, 620.0),
        ("update-failed", &failed, 620.0),
        ("update-reminder-and-progress", &done, 620.0),
        ("update-settings", &versions, 620.0),
    ] {
        let _ = std::fs::remove_file(folder.join(format!("{name}-tiny-skia.png")));
        let size = Size::new(440.0, height);
        let mut screen = Simulator::with_size(style::settings(), size, view(view_of));
        let taken = screen.snapshot(&style::theme()).unwrap();
        assert!(taken.matches_image(folder.join(name)).unwrap());
    }
}

#[test]
fn a_picture_of_any_shape_leaves_the_whole_screen_in_sight() {
    // A narrow window with a tall picture, and a maximized one with a wide picture.
    for (window, picture) in [
        (Size::new(360.0, 420.0), Picture::sized(800, 600)),
        (Size::new(1900.0, 1000.0), Picture::sized(2560, 1440)),
    ] {
        let mut view_of = areas();
        view_of.picture = Some(picture);
        let mut screen = Simulator::with_size(style::settings(), window, view(&view_of));
        let shown = screen.find(Id::new(PICTURE)).unwrap().bounds();
        let button = screen.find("Chụp lại").unwrap().bounds();
        assert!(shown.y + shown.height <= button.y, "{window:?}: {shown:?}");
        assert!(
            button.y + button.height <= window.height,
            "{window:?}: {button:?}"
        );
    }
}

/// The patch of `rust/vendor`: without it, old text stays on screen around new text.
#[test]
fn centred_text_is_known_to_reach_left_of_and_above_its_anchor() {
    use iced::{alignment::Vertical, widget::text::Alignment, Color, Rectangle};
    let drawn = iced_graphics::Text::Cached {
        content: "changes".into(),
        bounds: Rectangle::new(Point::new(200.0, 100.0), Size::new(100.0, 20.0)),
        color: Color::WHITE,
        size: 14.0.into(),
        line_height: 20.0.into(),
        font: style::FONT,
        align_x: Alignment::Center,
        align_y: Vertical::Center,
        shaping: iced::widget::text::Shaping::Advanced,
        clip_bounds: Rectangle::with_size(Size::new(400.0, 200.0)),
    };
    assert_eq!(
        drawn.visible_bounds(),
        Some(Rectangle::new(
            Point::new(150.0, 90.0),
            Size::new(100.0, 20.0)
        ))
    );
}

/// The patch of `rust/vendor`: a movement of a drag repaints thin bars, and without it each of
/// them costs a drawing of the whole picture.
#[test]
fn repainting_a_bar_of_a_picture_costs_little_and_draws_the_same() {
    use iced::advanced::{image::Renderer as _, renderer::Renderer as _};
    use iced::{Color, Font, Pixels, Rectangle, Size};
    use iced_graphics::Viewport;

    const WIDE: u32 = 1600;
    const HIGH: u32 = 900;
    let rgba: Vec<u8> = (0..WIDE * HIGH)
        .flat_map(|i| [(i % 251) as u8, (i / 997 % 241) as u8, 90, 255])
        .collect();
    let handle = iced::widget::image::Handle::from_rgba(WIDE, HIGH, rgba);
    let whole = Rectangle::with_size(Size::new(1500.0, 844.0));
    let mut renderer = iced_tiny_skia::Renderer::new(Font::DEFAULT, Pixels(14.0));
    renderer.reset(whole);
    renderer.draw_image((&handle).into(), whole, whole);
    let viewport = Viewport::with_physical_size(Size::new(1500, 844), 1.0);
    let mut mask = tiny_skia::Mask::new(1500, 844).unwrap();
    let mut draw = |pixels: &mut tiny_skia::Pixmap, part: Rectangle| {
        let started = std::time::Instant::now();
        for _ in 0..5 {
            renderer.draw(
                &mut pixels.as_mut(),
                &mut mask,
                &viewport,
                &[part],
                Color::BLACK,
            );
        }
        started.elapsed()
    };
    let mut full = tiny_skia::Pixmap::new(1500, 844).unwrap();
    let all = draw(&mut full, whole);
    let mut partly = tiny_skia::Pixmap::new(1500, 844).unwrap();
    let bar = Rectangle::new(Point::new(100.5, 300.5), Size::new(900.0, 2.0));
    let little = draw(&mut partly, bar);
    // A bar is a five hundredth of the picture; the clearing of the mask is what is left.
    assert!(little * 4 < all, "{little:?} for a bar, {all:?} for all");
    let mut painted = 0;
    for (i, (part, full)) in partly.pixels().iter().zip(full.pixels()).enumerate() {
        if part.alpha() > 0 {
            assert_eq!(part, full, "pixel {i}");
            painted += 1;
        }
    }
    assert!((1700..=2800).contains(&painted), "{painted}");
}

/// The patched drawing of a picture gives what tiny-skia's own `draw_pixmap` gives, also where
/// the picture begins and ends within a pixel.
#[test]
fn a_patched_picture_is_painted_on_the_same_pixels_as_before() {
    use iced::advanced::{image::Renderer as _, renderer::Renderer as _};
    use iced::{Color, Font, Pixels, Rectangle, Size};
    use iced_graphics::Viewport;

    const WIDE: u32 = 128;
    const HIGH: u32 = 72;
    let rgba: Vec<u8> = (0..WIDE * HIGH)
        .flat_map(|i| [(i % 251) as u8, (i % 13 * 19) as u8, 90, 255])
        .collect();
    let handle = iced::widget::image::Handle::from_rgba(WIDE, HIGH, rgba.clone());
    // The renderer keeps its pictures as blue, green, red.
    let kept: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, a]| [b, g, r, a])
        .collect();
    let source = tiny_skia::PixmapRef::from_bytes(&kept, WIDE, HIGH).unwrap();
    let screen = Rectangle::with_size(Size::new(300.0, 200.0));
    for bounds in [
        Rectangle::new(Point::new(20.0, 30.0), Size::new(256.0, 144.0)),
        Rectangle::new(Point::new(19.6, 30.4), Size::new(250.7, 141.0)),
        Rectangle::new(Point::new(10.3, 5.7), Size::new(96.4, 54.2)),
    ] {
        let mut renderer = iced_tiny_skia::Renderer::new(Font::DEFAULT, Pixels(14.0));
        renderer.reset(screen);
        renderer.draw_image((&handle).into(), bounds, screen);
        let mut ours = tiny_skia::Pixmap::new(300, 200).unwrap();
        let mut mask = tiny_skia::Mask::new(300, 200).unwrap();
        let viewport = Viewport::with_physical_size(Size::new(300, 200), 1.0);
        renderer.draw(
            &mut ours.as_mut(),
            &mut mask,
            &viewport,
            &[screen],
            Color::BLACK,
        );

        let mut theirs = tiny_skia::Pixmap::new(300, 200).unwrap();
        theirs.fill(tiny_skia::Color::BLACK);
        let (across, down) = (bounds.width / WIDE as f32, bounds.height / HIGH as f32);
        theirs.draw_pixmap(
            (bounds.x / across) as i32,
            (bounds.y / down) as i32,
            source,
            &tiny_skia::PixmapPaint {
                quality: tiny_skia::FilterQuality::Bilinear,
                ..Default::default()
            },
            tiny_skia::Transform::from_scale(across, down),
            None,
        );
        let different: Vec<usize> = ours
            .pixels()
            .iter()
            .zip(theirs.pixels())
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| i)
            .collect();
        let at = different.first().map(|i| (i % 300, i / 300));
        assert!(
            different.is_empty(),
            "{bounds:?}: {} differ, first {at:?}",
            different.len()
        );
    }
}

#[test]
fn the_popup_has_no_picture_to_draw_on_only_the_choices_and_the_way_back() {
    let view = View {
        popup: true,
        picture: None,
        ..areas()
    };
    assert!(has(&view, "Kéo trên màn hình game để vẽ vùng đang chọn."));
    assert!(!has(&view, "Chưa có ảnh chụp cửa sổ."));
    assert!(!has(&view, "Chụp lại"));
    // Small: "Xong" is the one way back, and the popup's own bar is left out.
    for left_out in ["Quay lại", "Mở cửa sổ", "Thoát"] {
        assert!(!has(&view, left_out), "{left_out}");
    }
    assert!(says(&clicked(&view, "Xong"), &Message::Back));
    assert!(says(&clicked(&view, "Mặc định"), &Message::DefaultAreas));
    assert!(says(&clicked(&view, "bật"), &Message::Switch(1, true)));
}

#[test]
fn the_popup_has_a_place_to_drag_it_by_also_while_drawing() {
    let on_reader = View {
        popup: true,
        ..reader()
    };
    let drawing = View {
        popup: true,
        ..areas()
    };
    for popup in [on_reader, drawing] {
        assert!(says(&clicked(&popup, HANDLE), &Message::Drag));
    }
    assert!(!has(&reader(), HANDLE));
}

fn with_update(mut view: View, update: Update) -> View {
    view.state.can_update = true;
    view.state.update = update;
    view
}

#[test]
fn a_newer_version_is_offered_on_the_main_window_only() {
    let offered = with_update(reader(), Update::Available("0.2.0".into()));
    assert!(has(&offered, "Có bản 0.2.0"));
    assert!(says(&clicked(&offered, "Cập nhật"), &Message::Update));
    let mut popup = with_update(reader(), Update::Available("0.2.0".into()));
    popup.popup = true;
    assert!(!has(&popup, "Có bản 0.2.0"));
    assert!(!has(&reader(), "Cập nhật"));
}

#[test]
fn the_main_window_tells_how_an_update_goes() {
    let installing = with_update(reader(), Update::Installing(40));
    assert!(has(&installing, "Đang tải bản mới: 40%"));
    assert!(!has(&installing, "Thử lại"));
    let failed = with_update(reader(), Update::Failed("no network".into()));
    assert!(has(&failed, "Không cập nhật được. no network"));
    assert!(says(&clicked(&failed, "Thử lại"), &Message::Update));
    // A look that failed is told where it was asked for.
    let unasked = with_update(reader(), Update::CheckFailed("no network".into()));
    assert!(!has(&unasked, "Không kiểm tra được. no network"));
    let asked = with_update(app_tab(), Update::CheckFailed("no network".into()));
    assert!(has(&asked, "Không kiểm tra được. no network"));
}

#[test]
fn the_reminder_after_an_update_stays_beside_an_offer() {
    let mut view = with_update(reader(), Update::Available("0.3.0".into()));
    view.state.updated = true;
    assert!(has(&view, "Đã cập nhật."));
    assert!(has(&view, "Có bản 0.3.0"));
}

#[test]
fn the_settings_tell_the_version_and_ask_for_a_newer_one() {
    let shown = with_update(app_tab(), Update::Latest);
    let version = format!("Lumina {}", env!("CARGO_PKG_VERSION"));
    assert!(has(&shown, &version));
    assert!(has(&shown, "Đang dùng bản mới nhất."));
    // At the foot of a long screen: found, which a click out of sight is not.
    assert!(has(&shown, "Kiểm tra cập nhật"));
    assert!(has(&shown, "Tự kiểm tra khi mở"));
    assert!(!has(&app_tab(), "Kiểm tra cập nhật"), "not a package can");
}
