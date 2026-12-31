//! The widgets of each screen, made from a `View`.

mod areas;
mod canvas;
mod reader;

#[cfg(test)]
mod tests;

use iced::{
    widget::{button, column, container, row, space, text},
    Element, Fill,
};

use crate::{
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
        let bar = row![
            space().width(Fill),
            control("Mở cửa sổ", Some(Message::OpenMain)),
            control("Thoát", Some(Message::Quit)),
        ]
        .spacing(8);
        all = all.push(container(bar).padding([8, 10]));
    }
    all.push(match view.screen {
        Screen::Reader => reader::view(view),
        Screen::Areas => areas::view(view),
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
