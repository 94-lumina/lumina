use std::path::PathBuf;

use iced::{mouse, Event, Point, Size};
use iced_test::Simulator;
use lumina_core::profiles::{Align, Overlay, Speech};

use lumina_core::language::Language;

use super::{view, Id, DELETE, NEW, PAUSE, PICTURE, PLAY};
use crate::{
    entry::Entry,
    model::{Listed, Picture, Snapshot},
    style,
    view::{format::tests::sample, Message, Screen, View},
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
            window: Some(game()),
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
    view.state.window = None;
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
    view.state.out_of_reach = true;
    assert!(has(&view, super::OUT_OF_REACH));
    assert!(!has(&view, super::HOTKEY));
    assert!(says(&clicked(&view, super::REOPEN), &Message::Reopen));
    assert!(!has(&reader(), super::REOPEN));
}

#[test]
fn the_main_window_offers_english_or_vietnamese_subtitles() {
    let view = reader();
    let english = Message::Language(Language::English);
    let vietnamese = Message::Language(Language::Vietnamese);
    assert!(says(&clicked(&view, "Tiếng Anh"), &english));
    assert!(says(&clicked(&view, "Tiếng Việt"), &vietnamese));
    let mut popup = reader();
    popup.popup = true;
    assert!(!has(&popup, "Tiếng Việt"));
}

#[test]
fn the_main_window_offers_one_or_two_threads() {
    let view = reader();
    assert!(says(&clicked(&view, "1 luồng"), &Message::Threads(1)));
    assert!(says(&clicked(&view, "2 luồng"), &Message::Threads(2)));
    let mut popup = reader();
    popup.popup = true;
    assert!(!has(&popup, "1 luồng"));
}

#[test]
fn each_box_of_the_overlay_says_its_change_in_both_windows() {
    let usual = Overlay::default();
    for popup in [false, true] {
        let mut view = reader();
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
                "Đọc đầu",
                Overlay {
                    first_read: true,
                    ..usual
                },
            ),
            (
                "Chốt",
                Overlay {
                    settle: true,
                    ..usual
                },
            ),
            (
                "Khớp",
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
        // Translating is not built.
        assert!(clicked(&view, "Sub dịch").is_empty());
    }
}

#[test]
fn reading_aloud_is_offered_for_vietnamese_and_its_choices_while_on() {
    const SWITCH: &str = "Đọc phụ đề thành tiếng";
    for popup in [false, true] {
        let mut view = reader();
        view.popup = popup;
        assert!(!has(&view, SWITCH), "English is not read");
        view.state.language = Language::Vietnamese;
        let on = Speech {
            on: true,
            ..Speech::default()
        };
        assert!(says(&clicked(&view, SWITCH), &Message::Speech(on.clone())));
        assert!(!has(&view, "Tốc độ") && !has(&view, "Âm lượng"));
        view.state.speech = on;
        assert!(has(&view, "Tốc độ") && has(&view, "Âm lượng"));
        assert!(says(
            &clicked(&view, SWITCH),
            &Message::Speech(Speech::default())
        ));
    }
}

#[test]
fn the_speed_slider_says_it_moves_and_then_that_it_is_let_go() {
    let mut view_of = reader();
    view_of.state.language = Language::Vietnamese;
    view_of.state.speech.on = true;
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
    for (name, view_of) in [
        ("reader-open", &opened),
        ("reader-rows", &rows),
        ("popup", &popup),
        ("reader-aloud", &aloud),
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
}

#[test]
fn a_small_window_scrolls_to_the_buttons_below_a_tall_picture() {
    let mut view_of = areas();
    view_of.picture = Some(Picture::sized(800, 600));
    let mut screen =
        Simulator::with_size(style::settings(), Size::new(360.0, 420.0), view(&view_of));
    screen.point_at(Point::new(180.0, 300.0));
    screen.simulate([Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -2000.0 },
    })]);
    screen.click("Chụp lại").unwrap();
    let messages: Vec<Message> = screen.into_messages().collect();
    assert!(says(&messages, &Message::Retake), "{messages:?}");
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
