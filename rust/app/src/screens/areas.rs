//! Profiles and the areas of the chosen one: drawn on a picture of the window, or from the
//! popup on the game itself.

use iced::{
    widget::{
        checkbox, column, container, opaque, pick_list, radio, row, stack, text, text_input,
        tooltip,
    },
    Center, Element, Fill,
};

use super::{back, canvas, control, icon, DELETE, NAME_FIELD, NEW};
use crate::{
    style,
    view::{Message, View},
};

pub fn view(view: &View) -> Element<'_, Message> {
    let mut all = column![].spacing(10).padding(10).height(Fill);
    if !view.on_game() {
        let title = row![back(), text("Vùng quét").size(16),];
        all = all.push(title.spacing(8).align_y(Center));
    }
    let kept = if view.on_default() {
        "Vẽ vùng rồi bấm ＋ để lưu"
    } else {
        "Tự lưu khi vẽ vùng"
    };
    all = all.push(profiles(view)).push(note(kept));
    let default = control("Mặc định", Some(Message::DefaultAreas));
    let buttons = if view.on_game() {
        let hint = text("Kéo trên màn hình game để vẽ vùng đang chọn.").size(style::SMALL);
        all = all.push(hint);
        row![default, control("Xong", Some(Message::Back))]
    } else {
        let picture = view.picture.as_ref();
        all = all.push(canvas::view(picture, &view.state.areas, view.chosen));
        row![control("Chụp lại", Some(Message::Retake)), default]
    };
    let all = all.push(list(view)).push(buttons.spacing(8));
    asked(view, all.into())
}

fn note<'a>(said: &'a str) -> Element<'a, Message> {
    text(said).size(style::SMALL).color(style::MUTED).into()
}

/// The screen, with the question about deleting the profile over it while that is asked.
pub(super) fn asked<'a>(view: &'a View, screen: Element<'a, Message>) -> Element<'a, Message> {
    if view.asking {
        stack![screen, opaque(question(view))].into()
    } else {
        screen
    }
}

/// The profile in use, with a new one to be made or this one deleted.
pub(super) fn profiles(view: &View) -> Element<'_, Message> {
    let chosen = view.state.profile.clone();
    let delete = (!view.on_default()).then_some(Message::AskDelete);
    let pick = row![
        pick_list(
            view.state.profiles.as_slice(),
            Some(chosen),
            Message::ChooseProfile
        )
        .width(Fill)
        .padding(style::CONTROL)
        .style(style::picker),
        hinted(control(icon(NEW), Some(Message::NewProfile)), "Tạo profile"),
        hinted(control(icon(DELETE), delete), "Xóa profile"),
    ]
    .spacing(8);
    let mut all = column![pick].spacing(6);
    if let Some(name) = &view.naming {
        let save = (!name.trim().is_empty()).then_some(Message::SaveName);
        all = all.push(
            row![
                text_input("Tên profile", name)
                    .id(NAME_FIELD)
                    .on_input(Message::Name)
                    .on_submit(Message::SaveName)
                    .padding(style::CONTROL)
                    .style(style::field),
                control("Lưu", save),
                control("Hủy", Some(Message::CancelName)),
            ]
            .spacing(8),
        );
    }
    all.into()
}

/// What an icon button does, shown when the pointer rests on it.
fn hinted<'a>(content: Element<'a, Message>, hint: &'a str) -> Element<'a, Message> {
    let note = container(text(hint).size(style::SMALL))
        .padding(6)
        .style(style::panel);
    tooltip(content, note, tooltip::Position::Bottom).into()
}

/// Which area a drag draws, and which of them are on.
fn list(view: &View) -> Element<'_, Message> {
    let rows = view.state.areas.iter().enumerate().map(|(index, region)| {
        let badge = container(text((index + 1).to_string()))
            .padding([0, 6])
            .style(style::badge(index));
        let choose = radio(
            format!("Vùng {}", index + 1),
            index,
            Some(view.chosen),
            Message::Choose,
        );
        let mut line = row![badge, container(choose).width(Fill)]
            .spacing(8)
            .align_y(Center);
        // The first area is always on.
        if index > 0 {
            line = line.push(
                checkbox(region.is_some())
                    .label("bật")
                    .on_toggle(move |on| Message::Switch(index, on)),
            );
        }
        line.into()
    });
    column(rows).spacing(6).into()
}

fn question(view: &View) -> Element<'_, Message> {
    let asked = text(format!("Xóa profile \"{}\"?", view.state.profile));
    let lost = text("Vùng, xưng hô và từ không dịch của nó sẽ mất.").size(style::SMALL);
    let answers = row![
        iced::widget::space().width(Fill),
        control("Không", Some(Message::KeepProfile)),
        control("Đồng ý", Some(Message::Delete)),
    ]
    .spacing(8);
    let dialog = container(column![asked, lost, answers].spacing(12))
        .padding(16)
        .max_width(300)
        .style(style::panel);
    container(dialog).center(Fill).style(style::dimmed).into()
}
