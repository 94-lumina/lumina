//! Colours, sizes and widget looks of the interface.

use iced::{
    theme::Palette,
    widget::{button, container, pick_list, text_input},
    Border, Color, Font, Settings, Theme,
};

pub const FONT: Font = Font::with_name("Segoe UI");
/// Comes with Windows: plain icons in the colour of the text, where ⏸ would be an emoji.
pub const ICONS: Font = Font::with_name("Segoe MDL2 Assets");

/// Inside every button, field and list: with one text size, one height for all.
pub const CONTROL: [u16; 2] = [6, 10];
pub const TEXT: f32 = 14.0;
pub const SMALL: f32 = 12.0;

const BACKGROUND: Color = Color::from_rgb8(0x14, 0x18, 0x1f);
const FOREGROUND: Color = Color::from_rgb8(0xe8, 0xea, 0xf0);
const PANEL: Color = Color::from_rgb8(0x1c, 0x22, 0x2c);
const LINE: Color = Color::from_rgb8(0x2c, 0x34, 0x42);
pub const MUTED: Color = Color::from_rgb8(0x8b, 0x94, 0xa7);
const ACCENT: Color = Color::from_rgb8(0xff, 0xd6, 0x5c);
const ERROR: Color = Color::from_rgb8(0x4a, 0x1f, 0x28);
const AREAS: [Color; 5] = [
    ACCENT,
    Color::from_rgb8(0x4f, 0xd1, 0xff),
    Color::from_rgb8(0x7e, 0xe7, 0x87),
    Color::from_rgb8(0xff, 0x8f, 0xab),
    Color::from_rgb8(0xc6, 0xa0, 0xff),
];

/// Of the whole interface, in the app and in the tests of its screens.
pub fn settings() -> Settings {
    Settings {
        default_font: FONT,
        default_text_size: TEXT.into(),
        antialiasing: true,
        ..Settings::default()
    }
}

pub fn area(index: usize) -> Color {
    AREAS[index % AREAS.len()]
}

pub fn theme() -> Theme {
    Theme::custom(
        "Lumina",
        Palette {
            background: BACKGROUND,
            text: FOREGROUND,
            primary: ACCENT,
            success: AREAS[2],
            warning: ACCENT,
            danger: AREAS[3],
        },
    )
}

fn border(color: Color, radius: f32) -> Border {
    Border {
        color,
        width: 1.0,
        radius: radius.into(),
    }
}

fn faded(color: Color) -> Color {
    Color { a: 0.4, ..color }
}

pub fn plain(_: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Hovered | button::Status::Pressed => (LINE, FOREGROUND),
        button::Status::Disabled => (PANEL, faded(FOREGROUND)),
        button::Status::Active => (PANEL, FOREGROUND),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: border(LINE, 6.0),
        ..button::Style::default()
    }
}

pub fn primary(_: &Theme, status: button::Status) -> button::Style {
    let color = match status {
        button::Status::Disabled => faded(ACCENT),
        button::Status::Hovered => Color::from_rgb8(0xff, 0xe0, 0x85),
        _ => ACCENT,
    };
    button::Style {
        background: Some(color.into()),
        text_color: BACKGROUND,
        border: border(color, 6.0),
        ..button::Style::default()
    }
}

/// A history row: a button that looks like text.
pub fn flat(_: &Theme, status: button::Status) -> button::Style {
    let hovered = status == button::Status::Hovered;
    button::Style {
        background: hovered.then(|| PANEL.into()),
        text_color: FOREGROUND,
        ..button::Style::default()
    }
}

/// A name in an open list; the chosen one is marked.
pub fn choice(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (background, text_color) = match (chosen, hovered) {
            (true, _) => (Some(ACCENT), BACKGROUND),
            (false, true) => (Some(LINE), FOREGROUND),
            (false, false) => (None, FOREGROUND),
        };
        button::Style {
            background: background.map(Into::into),
            text_color,
            border: Border {
                radius: 6.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// An open list, over the screen.
pub fn menu(_: &Theme) -> container::Style {
    container::Style {
        background: Some(PANEL.into()),
        border: border(LINE, 6.0),
        ..container::Style::default()
    }
}

pub fn picker(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    pick_list::Style {
        background: PANEL.into(),
        border: border(LINE, 6.0),
        ..pick_list::default(theme, status)
    }
}

pub fn field(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let line = match status {
        text_input::Status::Focused { .. } => ACCENT,
        _ => LINE,
    };
    text_input::Style {
        background: PANEL.into(),
        border: border(line, 6.0),
        ..text_input::default(theme, status)
    }
}

fn filled(color: Color, radius: f32) -> container::Style {
    container::Style {
        background: Some(color.into()),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

pub fn panel(_: &Theme) -> container::Style {
    filled(PANEL, 10.0)
}

pub fn divider(_: &Theme) -> container::Style {
    filled(LINE, 0.0)
}

pub fn error_bar(_: &Theme) -> container::Style {
    filled(ERROR, 0.0)
}

pub fn frame(_: &Theme) -> container::Style {
    container::Style {
        border: border(LINE, 6.0),
        ..container::Style::default()
    }
}

/// Behind a question, so that the screen under it looks out of reach.
pub fn dimmed(_: &Theme) -> container::Style {
    filled(
        Color {
            a: 0.65,
            ..Color::BLACK
        },
        0.0,
    )
}

pub fn badge(index: usize) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(BACKGROUND),
        ..filled(area(index), 4.0)
    }
}
