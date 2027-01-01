//! The window to read, the subtitle on screen and the history. The list of windows is our
//! own: iced's is only as wide as its field and gives each name one line.

use iced::{
    widget::{
        button, column, container, mouse_area, opaque, responsive, row, scrollable, space, stack,
        text,
    },
    Center, Element, Fill,
};

use super::{control, fit::fit, icon, read_aloud, DOWN, GEAR, PAUSE, PLAY};
use crate::{
    entry::Entry,
    model::Listed,
    style,
    view::{
        format::{clock_time, hint, measurements, on_screen, summary, translation},
        Message, View,
    },
};

pub(super) const HOTKEY: &str = "Trong game, bấm F8 để mở hoặc đóng popup.";
pub(super) const OUT_OF_REACH: &str = "Game đang chạy bằng quyền quản trị nên F8 không hoạt động. Mở lại Lumina bằng quyền đó để dùng F8 (lịch sử đang hiện sẽ mất).";
pub(super) const REOPEN: &str = "Mở lại bằng quyền quản trị";
pub(super) const FULL_SCREEN: &str = "Game đang ở fullscreen nên bong bóng bị khoá. Chuyển game sang borderless hoặc windowed rồi vào lại game một lần.";

pub fn view(view: &View) -> Element<'_, Message> {
    let mut all = column![].spacing(10);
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
    }
    if view.state.reads_aloud() {
        all = all.push(read_aloud(&view.state.speech));
    }
    let body = all.push(subtitle(view)).push(history(view));
    let below: Element<_> = if view.picking {
        stack![body, window_list(view)].into()
    } else {
        body.into()
    };
    column![header(view), below].spacing(10).padding(10).into()
}

/// What the arrow of the field takes, with the gap before it.
const ARROW: f32 = 24.0;

/// The windows to choose from: the watched one stays named even when it is not listed, as
/// when minimized.
fn windows(view: &View) -> Vec<Listed> {
    let mut windows = view.windows.clone();
    if let Some(chosen) = &view.state.window {
        if !windows.iter().any(|window| window.id == chosen.id) {
            windows.insert(0, chosen.clone());
        }
    }
    windows
}

/// Every window, each named whole, over what lies under the field.
fn window_list(view: &View) -> Element<'_, Message> {
    let watched = view.state.window.as_ref().map(|window| window.id);
    let rows = column(windows(view).into_iter().map(|window| {
        let name = text(window.title)
            .width(Fill)
            .wrapping(text::Wrapping::WordOrGlyph);
        button(name)
            .width(Fill)
            .padding(style::CONTROL)
            .on_press(Message::Watch(window.id))
            .style(style::choice(watched == Some(window.id)))
            .into()
    }));
    let list = container(scrollable(rows.spacing(2)).spacing(4))
        .padding(4)
        .width(Fill)
        .style(style::menu);
    // A click beside the list closes it and reaches nothing under it.
    let beside = mouse_area(container(space()).width(Fill).height(Fill))
        .on_press(Message::PickWindow(false));
    stack![opaque(beside), opaque(list)].into()
}

fn header(view: &View) -> Element<'_, Message> {
    let chosen = view.state.window.as_ref();
    // A title is cut to the width there is for it; the open list has it whole.
    let picker = responsive(move |size| {
        let room = size.width - 2.0 * f32::from(style::CONTROL[1]) - ARROW;
        let name = match chosen {
            Some(window) => text(fit(&window.title, room)),
            None => text("Chọn cửa sổ game…").color(style::MUTED),
        };
        let arrow = text(DOWN).font(style::ICONS).size(10);
        let line = row![name.width(Fill).wrapping(text::Wrapping::None), arrow].align_y(Center);
        button(line)
            .width(Fill)
            .padding(style::CONTROL)
            .on_press(Message::PickWindow(!view.picking))
            .style(style::plain)
            .into()
    })
    .width(Fill)
    .height(iced::Shrink);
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
        control(icon(GEAR), Some(Message::ShowSettings)),
    ]
    .spacing(8)
    .into()
}

/// What is on screen now, or what is waited for.
fn subtitle(view: &View) -> Element<'_, Message> {
    let translating = view.state.translating();
    let lines: Vec<&str> = on_screen(&view.entries)
        .flat_map(|entry| {
            let translated = translating.then(|| translation(entry)).flatten();
            [Some(entry.text.as_str()), translated]
        })
        .flatten()
        .collect();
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
    let body = column![text(&entry.text)]
        .push(translation(entry).map(text))
        .push(text(summary(entry)).size(style::SMALL).color(style::MUTED))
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
