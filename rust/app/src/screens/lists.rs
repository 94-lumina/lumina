//! The two lists the user keeps: the names of a game and the sounds that are not read.

use iced::{
    widget::{button, column, container, row, scrollable, text, text_input},
    Center, Element, Fill,
};
use lumina_core::{names::Names, profiles::Speech};

use super::{back, control, icon, DELETE};
use crate::{
    style,
    view::{Message, View},
};

pub fn names(view: &View) -> Element<'_, Message> {
    let kept = &view.state.names;
    let mut all = head(format!("Từ không dịch · {}", view.state.profile));
    if view.on_default() {
        all = all.push(note("Dùng chung cho các game chưa có profile riêng."));
    }
    all = all
        .push(note(
            "Viết thường: khớp mọi kiểu chữ. Có chữ hoa: không khớp chữ thường.",
        ))
        .push(field("Thêm từ…", &view.typed));
    if kept.known.is_empty() {
        all = all.push(note("Chưa có từ nào. Tên riêng được học khi dịch."));
    }
    let mut rows = column(kept.known.iter().map(|name| {
        let mut removed = kept.clone();
        removed.block(name);
        entry(name, control(icon(DELETE), Some(Message::Names(removed))))
    }))
    .spacing(4);
    if !kept.blocked.is_empty() {
        let mark = if view.blocked_open { "▾" } else { "▸" };
        let label = format!("Đã chặn ({})", kept.blocked.len());
        rows = rows.push(
            button(row![text(mark), text(label)].spacing(6))
                .on_press(Message::ShowBlocked)
                .padding(style::CONTROL)
                .style(style::flat),
        );
        if view.blocked_open {
            rows = rows.extend(kept.blocked.iter().map(|name| restored(kept, name)));
        }
    }
    whole(all, rows.into())
}

fn restored<'a>(kept: &Names, name: &'a str) -> Element<'a, Message> {
    let mut restored = kept.clone();
    restored.add(name);
    let action = control("Khôi phục", Some(Message::Names(restored)));
    entry(name, action)
}

pub fn fillers(view: &View) -> Element<'_, Message> {
    let speech = &view.state.speech;
    let all = head("Từ đệm không đọc".to_string())
        .push(note("Chữ kéo dài vẫn khớp: “hm” khớp cả “hmmm”."))
        .push(field("Thêm từ…", &view.typed));
    let rows = column(speech.fillers.iter().enumerate().map(|(index, filler)| {
        let mut without = speech.clone();
        without.fillers.remove(index);
        entry(
            filler,
            control(icon(DELETE), Some(Message::Speech(without))),
        )
    }))
    .spacing(4);
    let usual = Speech {
        fillers: Speech::default().fillers,
        ..speech.clone()
    };
    let reset = control("Khôi phục mặc định", Some(Message::Speech(usual)));
    whole(all.push(reset), rows.into())
}

fn head<'a>(title: String) -> iced::widget::Column<'a, Message> {
    let title = row![back(), text(title).size(16)]
        .spacing(8)
        .align_y(Center);
    column![title].spacing(10).padding(10)
}

fn note(said: &str) -> Element<'_, Message> {
    text(said).size(style::SMALL).color(style::MUTED).into()
}

fn field<'a>(hint: &'a str, typed: &'a str) -> Element<'a, Message> {
    let add = (!typed.trim().is_empty()).then_some(Message::AddTyped);
    row![
        text_input(hint, typed)
            .on_input(Message::Typed)
            .on_submit(Message::AddTyped)
            .padding(style::CONTROL)
            .style(style::field),
        control("Thêm", add),
    ]
    .spacing(8)
    .into()
}

fn entry<'a>(name: &'a str, action: Element<'a, Message>) -> Element<'a, Message> {
    let name = text(name).width(Fill).wrapping(text::Wrapping::WordOrGlyph);
    container(row![name, action].spacing(8).align_y(Center))
        .padding([2, 4])
        .into()
}

/// What stays above, and the list that scrolls under it.
fn whole<'a>(
    above: iced::widget::Column<'a, Message>,
    rows: Element<'a, Message>,
) -> Element<'a, Message> {
    above
        .push(scrollable(rows).width(Fill).height(Fill).spacing(4))
        .height(Fill)
        .into()
}
