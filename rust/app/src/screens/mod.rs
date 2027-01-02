//! The widgets of each screen, made from a `View`.

mod areas;
mod canvas;
mod fit;
mod lists;
mod reader;
mod settings;

#[cfg(test)]
mod tests;

use iced::{
    mouse,
    widget::{button, checkbox, column, container, mouse_area, row, text},
    Center, Element, Fill,
};
use lumina_core::profiles::Speech;

use crate::{
    model::Update,
    style,
    view::{Message, Screen, View},
};

/// The field a new profile is named in, to give it the typing.
pub const NAME_FIELD: &str = "profile-name";
const PLAY: &str = "\u{E768}";
const PAUSE: &str = "\u{E769}";
const NEW: &str = "\u{E710}";
const DELETE: &str = "\u{E74D}";
const BACK: &str = "\u{E72B}";
const GEAR: &str = "\u{E713}";
const DOWN: &str = "\u{E70D}";
/// What the popup is taken hold of by, in place of a title bar.
const TITLE: &str = "Lumina";
#[cfg(test)]
const HANDLE: &str = TITLE;
#[cfg(test)]
const PICTURE: &str = canvas::PICTURE;
#[cfg(test)]
const HOTKEY: &str = reader::HOTKEY;
#[cfg(test)]
const FULL_SCREEN: &str = reader::FULL_SCREEN;
#[cfg(test)]
const OUT_OF_REACH: &str = reader::OUT_OF_REACH;
#[cfg(test)]
const REOPEN: &str = reader::REOPEN;
#[cfg(test)]
pub use iced::widget::Id;

/// A line of the main window with a button, if it has one.
fn notice<'a>(said: String, action: Option<&'a str>) -> Element<'a, Message> {
    let mut bar = row![container(text(said)).width(Fill)]
        .spacing(8)
        .align_y(Center);
    if let Some(action) = action {
        bar = bar.push(control(action, Some(Message::Update)));
    }
    let panel = container(bar)
        .padding([8, 10])
        .width(Fill)
        .style(style::panel);
    // In line with the screen below, and apart from one another.
    container(panel)
        .padding(iced::Padding::ZERO.top(10).horizontal(10))
        .into()
}

/// What the main window says about its versions, if anything.
fn update_bars(view: &View) -> Vec<Element<'_, Message>> {
    let mut bars = Vec::new();
    if !view.state.can_update {
        return bars;
    }
    if view.state.updated {
        let reminder = "Đã cập nhật. Hãy bấm Reload ở tiện ích trong trình duyệt.";
        bars.push(notice(reminder.into(), None));
    }
    bars.extend(match &view.state.update {
        Update::Available(version) => Some(notice(format!("Có bản {version}"), Some("Cập nhật"))),
        Update::Installing(percent) => Some(notice(format!("Đang tải bản mới: {percent}%"), None)),
        Update::Failed(error) => Some(notice(
            format!("Không cập nhật được. {error}"),
            Some("Thử lại"),
        )),
        // A look that failed is told in the settings, where it was asked for.
        Update::Idle | Update::Checking | Update::Latest | Update::CheckFailed(_) => None,
    });
    bars
}

pub fn view(view: &View) -> Element<'_, Message> {
    let mut all = column![];
    if let Some(problem) = view.problem() {
        all = all.push(
            container(text(problem))
                .padding(style::CONTROL)
                .width(Fill)
                .style(style::error_bar),
        );
    }
    if view.popup {
        let title = text(TITLE).color(style::MUTED);
        let handle = mouse_area(container(title).width(Fill))
            .on_press(Message::Drag)
            .interaction(mouse::Interaction::Grab);
        let mut bar = row![handle].spacing(8).align_y(Center);
        // Drawing on the game the popup is small, and "Xong" is its way out.
        if !view.on_game() {
            bar = bar
                .push(control("Mở cửa sổ", Some(Message::OpenMain)))
                .push(control("Thoát", Some(Message::Quit)));
        }
        all = all.push(container(bar).padding([8, 10]));
    }
    if !view.popup && view.screen == Screen::Reader {
        for bar in update_bars(view) {
            all = all.push(bar);
        }
    }
    all.push(match view.screen {
        Screen::Reader => reader::view(view),
        Screen::Areas => areas::view(view),
        Screen::Settings => settings::view(view),
        Screen::Names => lists::names(view),
        Screen::Fillers => lists::fillers(view),
    })
    .into()
}

/// The way back to the reader's screen.
fn back<'a>() -> Element<'a, Message> {
    let label = row![text(BACK).font(style::ICONS).size(12), "Quay lại"]
        .spacing(6)
        .align_y(Center);
    control(label, Some(Message::Back))
}

/// The switch for reading subtitles aloud, on both screens that have it.
fn read_aloud(chosen: &Speech) -> Element<'_, Message> {
    checkbox(chosen.on)
        .label("Đọc phụ đề thành tiếng")
        .on_toggle(move |on| {
            Message::Speech(Speech {
                on,
                ..chosen.clone()
            })
        })
        .into()
}

/// A plain button; disabled without a message.
fn control<'a>(
    content: impl Into<Element<'a, Message>>,
    message: Option<Message>,
) -> Element<'a, Message> {
    button(content)
        .on_press_maybe(message)
        .padding(style::CONTROL)
        .style(style::plain)
        .into()
}

/// An icon of one width, so that buttons beside each other match.
fn icon<'a>(glyph: &'a str) -> Element<'a, Message> {
    text(glyph).font(style::ICONS).width(16).center().into()
}
