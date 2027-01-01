//! Text cut to the room it has: iced's list to choose from cannot do that itself.

use iced::{
    advanced::text::{self, Paragraph as _},
    alignment, Pixels, Size,
};

use crate::style;

/// How wide `content` is drawn, on one line.
fn width(content: &str) -> f32 {
    <iced::Renderer as text::Renderer>::Paragraph::with_text(text::Text {
        content,
        bounds: Size::INFINITE,
        size: Pixels(style::TEXT),
        line_height: text::LineHeight::default(),
        font: style::FONT,
        align_x: text::Alignment::Default,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::default(),
        wrapping: text::Wrapping::None,
    })
    .min_width()
}

/// `content`, or as much of its start as fits in `width` with "…" after it.
pub fn fit(content: &str, room: f32) -> String {
    if width(content) <= room {
        return content.to_string();
    }
    // Where each start of the title ends; the longest that fits is looked for by halves.
    let ends: Vec<usize> = content.char_indices().map(|(at, _)| at).collect();
    let cut = |chars: usize| {
        let end = ends.get(chars).copied().unwrap_or(content.len());
        format!("{}…", content[..end].trim_end())
    };
    let (mut fits, mut too_long) = (0, ends.len());
    while fits + 1 < too_long {
        let middle = (fits + too_long) / 2;
        if width(&cut(middle)) <= room {
            fits = middle;
        } else {
            too_long = middle;
        }
    }
    cut(fits)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: &str =
        "IRON CROWN — Chapter Three: The Old Bridge (Direct3D 12) · Tiếng Việt có dấu, rất dài";

    #[test]
    fn a_title_with_room_stays_whole() {
        assert_eq!(fit("IRON CROWN", 300.0), "IRON CROWN");
    }

    #[test]
    fn a_long_title_is_cut_to_one_line_of_the_width() {
        for room in [80.0, 200.0, 333.0] {
            let cut = fit(LONG, room);
            let start = cut.strip_suffix('…').unwrap();
            assert!(LONG.starts_with(start), "{cut}");
            assert!(width(&cut) <= room, "{cut}");
            // No more is cut away than has to be.
            let longer: String = LONG.chars().take(start.chars().count() + 2).collect();
            assert!(width(&format!("{longer}…")) > room, "{cut}");
        }
    }

    #[test]
    fn without_any_room_only_the_mark_is_left() {
        assert_eq!(fit(LONG, 0.0), "…");
    }
}
