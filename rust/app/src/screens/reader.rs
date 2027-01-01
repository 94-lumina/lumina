//! The window to read, the subtitle on screen and the history.

use iced::{
    widget::{
        button, checkbox, column, container, mouse_area, pick_list, row, scrollable, slider, space,
        text,
    },
    Element, Fill,
};
use lumina_core::language::Language;
use lumina_core::profiles::{Align, Overlay, Speech};

use super::{control, icon, PAUSE, PLAY};
use crate::{
    entry::Entry,
    model::Listed,
    style,
    view::{
        format::{clock_time, hint, measurements, on_screen, summary},
        Message, View,
    },
};

pub(super) const HOTKEY: &str = "Trong game, bấm F8 để mở hoặc đóng popup.";
pub(super) const OUT_OF_REACH: &str = "Game đang chạy bằng quyền quản trị nên F8 không hoạt động. Mở lại Lumina bằng quyền đó để dùng F8 (lịch sử đang hiện sẽ mất).";
pub(super) const REOPEN: &str = "Mở lại bằng quyền quản trị";
const THREADS_NOTE: &str = "2 luồng đọc nhanh hơn; 1 luồng dùng CPU thấp hơn lúc đọc.";
pub(super) const FULL_SCREEN: &str = "Game đang ở fullscreen nên bong bóng bị khoá. Chuyển game sang borderless hoặc windowed rồi vào lại game một lần.";

/// The choice of which subtitles are read; the one in use stands out.
fn languages<'a>(chosen: Language) -> Element<'a, Message> {
    let choice = |language: Language| {
        let label = match language {
            Language::English => "Tiếng Anh",
            Language::Vietnamese => "Tiếng Việt",
        };
        button(text(label))
            .on_press(Message::Language(language))
            .padding(style::CONTROL)
            .style(if language == chosen {
                style::primary
            } else {
                style::plain
            })
            .into()
    };
    let label = text("Phụ đề trong game").width(Fill);
    iced::widget::Row::with_children(std::iter::once(label.into()).chain(Language::ALL.map(choice)))
        .spacing(8)
        .align_y(iced::Center)
        .into()
}

/// The choice of how many threads read; the one in use stands out.
fn threads<'a>(chosen: usize) -> Element<'a, Message> {
    let choice = |count: usize, label| {
        button(text(label))
            .on_press(Message::Threads(count))
            .padding(style::CONTROL)
            .style(if count == chosen {
                style::primary
            } else {
                style::plain
            })
    };
    row![
        text("CPU khi đọc").width(Fill),
        choice(1, "1 luồng"),
        choice(2, "2 luồng"),
    ]
    .spacing(8)
    .align_y(iced::Center)
    .into()
}

pub fn view(view: &View) -> Element<'_, Message> {
    let mut all = column![header(view)].spacing(10).padding(10);
    if !view.popup {
        let enter = button(text("Hiện popup trong game").width(Fill).center())
            .width(Fill)
            .on_press_maybe(view.can_enter().then_some(Message::EnterGame))
            .padding(style::CONTROL)
            .style(style::primary);
        // No bubble and no key over a full screen game, whoever runs it.
        let (note, reopen) = if view.state.full_screen {
            (FULL_SCREEN, false)
        } else if view.state.out_of_reach {
            (OUT_OF_REACH, true)
        } else {
            (HOTKEY, false)
        };
        all = all
            .push(enter)
            .push(text(note).size(style::SMALL).color(style::MUTED));
        if reopen {
            all = all.push(control(REOPEN, Some(Message::Reopen)));
        }
        all = all
            .push(languages(view.state.language))
            .push(threads(view.state.threads))
            .push(text(THREADS_NOTE).size(style::SMALL).color(style::MUTED));
    }
    all = all.push(over_game(view.state.overlay));
    if view.state.language == Language::Vietnamese {
        let shown = view.sliding.as_ref().unwrap_or(&view.state.speech);
        all = all.push(reading_aloud(shown));
    }
    all.push(subtitle(view)).push(history(view)).into()
}

/// What the subtitle over the game shows, and how it is aligned.
fn over_game<'a>(chosen: Overlay) -> Element<'a, Message> {
    let tick = |ticked: bool, label: &'a str, change: fn(Overlay, bool) -> Overlay| {
        checkbox(ticked)
            .label(label)
            .on_toggle(move |on| Message::Overlay(change(chosen, on)))
    };
    let boxes = row![
        tick(chosen.text, "Sub gốc", |was, text| Overlay {
            text,
            ..was
        }),
        // Translating is not built yet.
        checkbox(false).label("Sub dịch"),
        tick(chosen.first_read, "Đọc đầu", |was, first_read| {
            Overlay { first_read, ..was }
        }),
        tick(chosen.settle, "Chốt", |was, settle| Overlay {
            settle,
            ..was
        }),
        tick(chosen.matching, "Khớp", |was, matching| Overlay {
            matching,
            ..was
        }),
    ]
    .spacing(12)
    .wrap();
    let align = |align: Align, label| {
        button(text(label).width(Fill).center())
            .on_press(Message::Overlay(Overlay { align, ..chosen }))
            .width(Fill)
            .padding(style::CONTROL)
            .style(if align == chosen.align {
                style::primary
            } else {
                style::plain
            })
    };
    let aligns = row![
        align(Align::Left, "Canh trái"),
        align(Align::Centre, "Canh giữa"),
        align(Align::Right, "Canh phải"),
    ]
    .spacing(8);
    column![text("Phụ đề trong game"), aligns, boxes]
        .spacing(8)
        .into()
}

/// A voice as the list names it.
#[derive(Clone, Copy, PartialEq)]
struct Voice {
    name: &'static str,
    label: &'static str,
}

impl std::fmt::Display for Voice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(self.label)
    }
}

const VOICES: [Voice; 4] = [
    Voice {
        name: "vm_adam",
        label: "Nam miền Nam",
    },
    Voice {
        name: "vf_kim_thanh",
        label: "Nữ miền Nam",
    },
    Voice {
        name: "vm_duc_tri",
        label: "Nam miền Bắc",
    },
    Voice {
        name: "vf_mai_anh",
        label: "Nữ miền Bắc",
    },
];

/// Whether subtitles are read aloud, and while they are, how.
fn reading_aloud(chosen: &Speech) -> Element<'_, Message> {
    let change = |change: fn(&mut Speech, f32)| {
        move |value| {
            let mut speech = chosen.clone();
            change(&mut speech, value);
            Message::SlidingSpeech(speech)
        }
    };
    let switch = checkbox(chosen.on)
        .label("Đọc phụ đề thành tiếng")
        .on_toggle(move |on| {
            Message::Speech(Speech {
                on,
                ..chosen.clone()
            })
        });
    if !chosen.on {
        return switch.into();
    }
    let named = VOICES.into_iter().find(|voice| voice.name == chosen.voice);
    let voice = pick_list(VOICES, named, move |voice: Voice| {
        Message::Speech(Speech {
            voice: voice.name.into(),
            ..chosen.clone()
        })
    })
    .width(Fill)
    .padding(style::CONTROL)
    .style(style::picker);
    let speed = slider(
        0.8..=1.6,
        chosen.speed,
        change(|speech, speed| speech.speed = speed),
    )
    .step(0.1_f32)
    .on_release(Message::SlidSpeech);
    let volume = slider(
        0.0..=1.0,
        chosen.volume,
        change(|speech, volume| speech.volume = volume),
    )
    .step(0.1_f32)
    .on_release(Message::SlidSpeech);
    // Kept when let go. The arrow keys and the wheel change a slider without that, so also when
    // the pointer leaves it, which they need it over.
    let speed = mouse_area(speed).on_exit(Message::SlidSpeech);
    let volume = mouse_area(volume).on_exit(Message::SlidSpeech);
    // Two rows only: the history below needs the room.
    column![
        row![switch, voice].spacing(12).align_y(iced::Center),
        row![text("Tốc độ"), speed, text("Âm lượng"), volume]
            .spacing(8)
            .align_y(iced::Center),
    ]
    .spacing(8)
    .into()
}

fn header(view: &View) -> Element<'_, Message> {
    let mut windows = view.windows.clone();
    let chosen = view.state.window.clone();
    // The watched window stays named even when it is not listed, as when minimized.
    if let Some(chosen) = &chosen {
        if !windows.iter().any(|window| window.id == chosen.id) {
            windows.insert(0, chosen.clone());
        }
    }
    let picker = pick_list(windows, chosen, |window: Listed| Message::Watch(window.id))
        .placeholder("Chọn cửa sổ game…")
        .on_open(Message::ListWindows)
        .width(Fill)
        .padding(style::CONTROL)
        .style(style::picker);
    let paused = view.state.paused;
    let pause = view
        .state
        .window
        .is_some()
        .then_some(Message::Pause(!paused));
    row![
        picker,
        control("Vùng", Some(Message::ShowAreas)),
        control(icon(if paused { PLAY } else { PAUSE }), pause),
    ]
    .spacing(8)
    .into()
}

/// What is on screen now, or what is waited for.
fn subtitle(view: &View) -> Element<'_, Message> {
    let lines = on_screen(&view.entries);
    let line = |content| text(content).size(22).width(Fill).center();
    let shown = if lines.is_empty() {
        column![line(hint(&view.state)).color(style::MUTED)]
    } else {
        column(lines.into_iter().map(|content| line(content).into())).spacing(8)
    };
    // As high as 110 at least, and higher for more lines.
    container(
        row![space().height(94), container(shown).center_y(iced::Shrink)].align_y(iced::Center),
    )
    .padding([8, 16])
    .width(Fill)
    .style(style::panel)
    .into()
}

fn history(view: &View) -> Element<'_, Message> {
    let clear = (!view.entries.is_empty()).then_some(Message::ClearHistory);
    let rows = column(view.entries.iter().map(|entry| {
        let open = view.open.as_deref() == Some(entry.key.as_str());
        history_row(entry, open)
    }));
    column![
        row![space().width(Fill), control("Xóa lịch sử", clear)],
        scrollable(rows).height(Fill).spacing(4),
    ]
    .spacing(6)
    .height(Fill)
    .into()
}

fn history_row(entry: &Entry, open: bool) -> Element<'_, Message> {
    let mut line = row![text(clock_time(entry.position))
        .color(style::MUTED)
        .width(54)]
    .spacing(10);
    if entry.area > 0 {
        line = line.push(
            container(text((entry.area + 1).to_string()))
                .padding([0, 6])
                .style(style::badge(entry.area)),
        );
    }
    let body = column![
        text(&entry.text),
        text(summary(entry)).size(style::SMALL).color(style::MUTED),
    ]
    .spacing(2)
    .width(Fill);
    let line = button(line.push(body))
        .width(Fill)
        .padding([7, 6])
        .on_press(Message::OpenRow(entry.key.clone()))
        .style(style::flat);
    let mut all = column![line];
    if open {
        all = all.push(details(entry));
    }
    all.push(
        container(space())
            .width(Fill)
            .height(1)
            .style(style::divider),
    )
    .into()
}

fn details(entry: &Entry) -> Element<'_, Message> {
    let named = measurements(entry)
        .into_iter()
        .map(|(name, value)| column![text(name).color(style::MUTED), text(value)].into());
    // Text on screen cannot be selected, so it is offered to be copied.
    let copy = control("Chép", Some(Message::Copy(entry.text.clone())));
    container(column![column(named).spacing(5), copy].spacing(8))
        .padding([8, 12])
        .width(Fill)
        .style(style::panel)
        .into()
}
