//! The subtitle over the game: where it lies and what it looks like. No window here.

use std::{env, path::PathBuf};

use cosmic_text::{
    fontdb, Align as TextAlign, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping,
    SwashCache,
};

use crate::geometry::Rect;

/// At 100% scaling, in pixels.
const GAP: i32 = 8;
const NARROWEST: i32 = 360;
/// A frame dropped this near where it lies by itself has not been moved.
const SNAP: i32 = 12;
const PADDING: f32 = 12.0;
const BETWEEN: f32 = 8.0;
const ROUNDING: f64 = 8.0;
/// (size of the letters, height of a line)
const TEXT: (f32, f32) = (22.0, 30.0);
const NOTE: (f32, f32) = (14.0, 20.0);

/// Red, green, blue.
const FILL: [u8; 3] = [20, 22, 28];
/// Round the empty frame, so that it can be seen and taken hold of.
const BORDER: [u8; 3] = [172, 178, 190];
const OPACITY: f64 = 0.72;
const TEXT_COLOUR: Color = Color::rgb(240, 240, 245);
const NOTE_COLOUR: Color = Color::rgb(172, 178, 190);

/// Every Windows has it, and it has the letters of Vietnamese.
const FONT: (&str, &str) = ("Segoe UI", "segoeui.ttf");
const ICONS: (&str, &str) = ("Segoe MDL2 Assets", "segmdl2.ttf");
/// The icon of putting back: an arrow going round.
const RESET: &str = "\u{E72C}";

fn scaled(length: i32, dpi: u32) -> i32 {
    length * dpi.max(96) as i32 / 96
}

/// Which side of the box stays where it is, whatever the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    Left,
    #[default]
    Centre,
    Right,
}

/// One area's part: its subtitle and the small line under it; either may be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub text: String,
    pub note: String,
}

/// Where the user left it, as shares of the game's window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub left: f64,
    pub right: f64,
    /// The edge that stays: the top if it grows downward, else the bottom.
    pub edge: f64,
    pub downward: bool,
}

/// What to show over the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Subtitle {
    /// The user wants it at all; else not even its frame shows.
    pub on: bool,
    pub blocks: Vec<Block>,
    pub align: Align,
    /// Left, top, width and height of the area read, as shares of the window.
    pub area: [f64; 4],
    pub dragged: Option<Anchor>,
}

/// The strip of the window the box lies in, in screen pixels: its two sides and the edge it
/// grows from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub left: i32,
    pub right: i32,
    pub edge: i32,
    pub downward: bool,
}

/// The height kept for the box when choosing its side of the area, and the least height of
/// its frame: three lines and the small one. It does not change with the text.
fn reserved(dpi: u32) -> i32 {
    let scale = dpi.max(96) as f32 / 96.0;
    ((2.0 * PADDING + 3.0 * TEXT.1 + NOTE.1) * scale).round() as i32
}

fn across(frame: Rect) -> f64 {
    f64::from((frame.right - frame.left).max(1))
}

fn down(frame: Rect) -> f64 {
    f64::from((frame.bottom - frame.top).max(1))
}

/// As wide as the area: above it, or below where there is no room above, or else over it from
/// the top of the window.
pub fn usual(frame: Rect, area: [f64; 4], dpi: u32) -> Slot {
    let [x, y, w, h] = area;
    let width = ((w * across(frame)).round() as i32)
        .max(scaled(NARROWEST, dpi))
        .min(frame.right - frame.left);
    let middle = frame.left + ((x + w / 2.0) * across(frame)).round() as i32;
    let left = inside(middle - width / 2, width, frame.left, frame.right);
    let top = frame.top + (y * down(frame)).round() as i32;
    let bottom = frame.top + ((y + h) * down(frame)).round() as i32;
    let (gap, room) = (scaled(GAP, dpi), reserved(dpi));
    let (edge, downward) = if top - gap - room >= frame.top {
        (top - gap, false)
    } else if bottom + gap + room <= frame.bottom {
        (bottom + gap, true)
    } else {
        (frame.top + gap, true)
    };
    Slot {
        left,
        right: left + width,
        edge,
        downward,
    }
}

/// Where the box lies now: where it was dragged, or by the area.
pub fn slot(frame: Rect, subtitle: &Subtitle, dpi: u32) -> Slot {
    let Some(kept) = subtitle.dragged else {
        return usual(frame, subtitle.area, dpi);
    };
    let x = |share: f64| frame.left + (share * across(frame)).round() as i32;
    Slot {
        left: x(kept.left),
        right: x(kept.right),
        edge: frame.top + (kept.edge * down(frame)).round() as i32,
        downward: kept.downward,
    }
}

/// `at` moved so that `size` of it lies between `from` and `to`; too large, from `from`.
fn inside(at: i32, size: i32, from: i32, to: i32) -> i32 {
    // `max` last.
    at.min(to - size).max(from)
}

/// The top left corner of a box of `size` in `slot` of the window `frame`.
pub fn corner(frame: Rect, slot: Slot, align: Align, size: (i32, i32)) -> (i32, i32) {
    let (width, height) = size;
    let left = match align {
        Align::Left => slot.left,
        Align::Centre => (slot.left + slot.right - width) / 2,
        Align::Right => slot.right - width,
    };
    let top = if slot.downward {
        slot.edge
    } else {
        slot.edge - height
    };
    (
        inside(left, width, frame.left, frame.right),
        inside(top, height, frame.top, frame.bottom),
    )
}

/// What to keep of a frame dropped at `dropped`. None: it is about where it lies by itself.
pub fn anchor(frame: Rect, dropped: Rect, subtitle: &Subtitle, dpi: u32) -> Option<Anchor> {
    let (width, height) = (dropped.right - dropped.left, dropped.bottom - dropped.top);
    let left = inside(dropped.left, width, frame.left, frame.right);
    let top = inside(dropped.top, height, frame.top, frame.bottom);
    let usual = usual(frame, subtitle.area, dpi);
    let rest = corner(frame, usual, subtitle.align, (width, height));
    let snap = scaled(SNAP, dpi);
    if (left - rest.0).abs() <= snap && (top - rest.1).abs() <= snap {
        return None;
    }
    // In the upper half it has the more room below it.
    let downward = 2 * top + height < frame.top + frame.bottom;
    let edge = if downward { top } else { top + height };
    let share = |at: i32, from: i32, whole: f64| (f64::from(at - from) / whole).clamp(0.0, 1.0);
    Some(Anchor {
        left: share(left, frame.left, across(frame)),
        right: share(left + width, frame.left, across(frame)),
        edge: share(edge, frame.top, down(frame)),
        downward,
    })
}

/// The corner of the button of `side` that puts `boxed` back: in its top right corner, or
/// in the top left one while `covered`, the popup, lies over the right one.
pub fn reset_corner(boxed: Rect, side: i32, covered: Option<Rect>, dpi: u32) -> (i32, i32) {
    let gap = scaled(GAP, dpi) / 2;
    let top = boxed.top + gap;
    let (right, left) = (boxed.right - side - gap, boxed.left + gap);
    let seen = |at: i32| {
        covered.is_none_or(|over| {
            at + side <= over.left
                || at >= over.right
                || top + side <= over.top
                || top >= over.bottom
        })
    };
    let at = [right, left].into_iter().find(|&at| seen(at));
    (at.unwrap_or(right), top)
}

/// How the box is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// The widest it may be: the width of its slot.
    pub width: i32,
    pub align: Align,
    /// The whole slot with a border, shown even when empty, to be dragged.
    pub framed: bool,
    /// The side it grows to: a short text in a frame sits against the other.
    pub downward: bool,
}

/// `width` x `height` premultiplied BGRA, top row first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

/// Draws the boxes.
pub struct Painter {
    fonts: FontSystem,
    glyphs: SwashCache,
}

/// Text laid out and waiting for its place in the box.
struct Part {
    buffer: Buffer,
    colour: Color,
    width: f32,
    height: f32,
    /// Space above it.
    before: f32,
}

impl Painter {
    /// None if the font cannot be read.
    pub fn new() -> Option<Self> {
        let windows = env::var_os("WINDIR")?;
        let mut fonts = fontdb::Database::new();
        let folder = PathBuf::from(windows).join("Fonts");
        fonts.load_font_file(folder.join(FONT.1)).ok()?;
        // Without it only the button's icon is missing.
        let _ = fonts.load_font_file(folder.join(ICONS.1));
        Some(Self {
            fonts: FontSystem::new_with_locale_and_db("en-US".into(), fonts),
            glyphs: SwashCache::new(),
        })
    }

    fn lay_out(&mut self, text: &str, font: &str, size: (f32, f32), room: f32) -> Part {
        let metrics = Metrics::new(size.0, size.1);
        let attributes = Attrs::new().family(Family::Name(font));
        let mut buffer = Buffer::new(&mut self.fonts, metrics);
        buffer.set_size(&mut self.fonts, Some(room), None);
        buffer.set_text(&mut self.fonts, text, &attributes, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);
        let width = buffer
            .layout_runs()
            .fold(0.0_f32, |most, run| most.max(run.line_w))
            .ceil();
        let height = buffer.layout_runs().map(|run| run.line_height).sum();
        Part {
            buffer,
            colour: TEXT_COLOUR,
            width,
            height,
            before: 0.0,
        }
    }

    /// None if there is nothing to write and it is not framed.
    pub fn paint(&mut self, blocks: &[Block], look: &Look, dpi: u32) -> Option<Picture> {
        let scale = dpi.max(96) as f32 / 96.0;
        let padding = (PADDING * scale).round();
        let room = (look.width as f32 - 2.0 * padding).max(1.0);
        let mut parts: Vec<Part> = Vec::new();
        for block in blocks {
            let mut before = if parts.is_empty() {
                0.0
            } else {
                BETWEEN * scale
            };
            for (text, size, colour) in [
                (&block.text, TEXT, TEXT_COLOUR),
                (&block.note, NOTE, NOTE_COLOUR),
            ] {
                if text.is_empty() {
                    continue;
                }
                let size = (size.0 * scale, size.1 * scale);
                let mut part = self.lay_out(text, FONT.0, size, room);
                (part.colour, part.before) = (colour, before);
                parts.push(part);
                before = 0.0;
            }
        }
        if parts.is_empty() && !look.framed {
            return None;
        }
        let tall: f32 = parts.iter().map(|part| part.before + part.height).sum();
        let mut height = (tall + 2.0 * padding).ceil() as i32;
        let (width, border) = if look.framed {
            height = height.max(reserved(dpi));
            (look.width.max(1), 1.5 * f64::from(scale))
        } else {
            let inner = parts
                .iter()
                .fold(0.0_f32, |most, part| most.max(part.width));
            let hugging = (inner + 2.0 * padding).min(look.width as f32).ceil();
            (hugging as i32, 0.0)
        };
        let mut pixels = ground(width, height, ROUNDING * f64::from(scale), border);
        let mut top = if look.framed && !look.downward {
            height as f32 - padding - tall
        } else {
            padding
        };
        let align = match look.align {
            Align::Left => TextAlign::Left,
            Align::Centre => TextAlign::Center,
            Align::Right => TextAlign::Right,
        };
        let room = width as f32 - 2.0 * padding;
        for part in &mut parts {
            top += part.before;
            let at = (padding as i32, top as i32);
            self.draw(part, align, room, at, (&mut pixels, width, height));
            top += part.height;
        }
        Some(Picture {
            width,
            height,
            pixels,
        })
    }

    /// The button that puts a dragged box back, `side` pixels wide and high, with a rim
    /// while the pointer is on it.
    pub fn reset_icon(&mut self, side: i32, hovered: bool) -> Option<Picture> {
        if side <= 0 {
            return None;
        }
        let size = (side as f32 * 0.55, side as f32);
        let mut icon = self.lay_out(RESET, ICONS.0, size, side as f32);
        let rim = if hovered {
            (f64::from(side) / 20.0).max(1.0)
        } else {
            0.0
        };
        let mut pixels = ground(side, side, f64::from(side) / 2.0, rim);
        let picture = (&mut pixels[..], side, side);
        self.draw(&mut icon, TextAlign::Center, side as f32, (0, 0), picture);
        Some(Picture {
            width: side,
            height: side,
            pixels,
        })
    }

    /// Writes `part` into the picture from `at`, its lines aligned within `room`.
    fn draw(
        &mut self,
        part: &mut Part,
        align: TextAlign,
        room: f32,
        at: (i32, i32),
        (pixels, width, height): (&mut [u8], i32, i32),
    ) {
        // Laid out again at the width it has in the picture.
        part.buffer.set_size(&mut self.fonts, Some(room), None);
        for line in &mut part.buffer.lines {
            line.set_align(Some(align));
        }
        part.buffer.shape_until_scroll(&mut self.fonts, false);
        part.buffer.draw(
            &mut self.fonts,
            &mut self.glyphs,
            part.colour,
            |x, y, w, h, colour| {
                for row in 0..h as i32 {
                    for column in 0..w as i32 {
                        let at = (at.0 + x + column, at.1 + y + row);
                        blend(pixels, (width, height), at, colour);
                    }
                }
            },
        );
    }
}

/// The half see-through box with rounded corners.
fn ground(width: i32, height: i32, radius: f64, border: f64) -> Vec<u8> {
    let (half_wide, half_high) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
    let radius = radius.min(half_wide).min(half_high);
    let mut pixels = Vec::with_capacity((width * height * 4).max(0) as usize);
    for y in 0..height {
        for x in 0..width {
            let dx = (f64::from(x) + 0.5 - half_wide).abs() - (half_wide - radius);
            let dy = (f64::from(y) + 0.5 - half_high).abs() - (half_high - radius);
            // Signed distance to the rounded edge, negative inside.
            let distance = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
            let (colour, opacity) = if distance > -border {
                (BORDER, 0.9)
            } else {
                (FILL, OPACITY)
            };
            let alpha = (0.5 - distance).clamp(0.0, 1.0) * opacity;
            for channel in [2, 1, 0] {
                pixels.push((f64::from(colour[channel]) * alpha).round() as u8);
            }
            pixels.push((255.0 * alpha).round() as u8);
        }
    }
    pixels
}

/// Puts a pixel of writing over what is there, both premultiplied by their alpha.
fn blend(pixels: &mut [u8], size: (i32, i32), at: (i32, i32), colour: Color) {
    if at.0 < 0 || at.1 < 0 || at.0 >= size.0 || at.1 >= size.1 {
        return;
    }
    let from = ((at.1 * size.0 + at.0) * 4) as usize;
    let alpha = u32::from(colour.a());
    let over = [colour.b(), colour.g(), colour.r(), 255];
    for (under, top) in pixels[from..from + 4].iter_mut().zip(over) {
        let mixed = u32::from(top) * alpha + u32::from(*under) * (255 - alpha);
        *under = ((mixed + 127) / 255) as u8;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const FRAME: Rect = Rect {
        left: 100,
        top: 50,
        right: 1100,
        bottom: 650,
    };
    /// Near the bottom, as subtitles are.
    const LOW: [f64; 4] = [0.1, 0.8, 0.8, 0.1];

    fn lies(left: i32, right: i32, edge: i32, downward: bool) -> Slot {
        Slot {
            left,
            right,
            edge,
            downward,
        }
    }

    #[test]
    fn as_wide_as_the_area_and_growing_up_from_just_above_it() {
        assert_eq!(usual(FRAME, LOW, 96), lies(200, 1000, 522, false));
    }

    #[test]
    fn below_an_area_at_the_top_and_over_an_area_too_tall_for_both() {
        let top = [0.1, 0.0, 0.8, 0.1];
        assert_eq!(usual(FRAME, top, 96), lies(200, 1000, 118, true));
        let tall = [0.1, 0.05, 0.8, 0.9];
        assert_eq!(usual(FRAME, tall, 96), lies(200, 1000, 58, true));
    }

    #[test]
    fn a_narrow_area_still_gets_room_to_read_inside_the_window() {
        let middle = [0.45, 0.8, 0.1, 0.1];
        assert_eq!(usual(FRAME, middle, 96), lies(420, 780, 522, false));
        let edge = [0.9, 0.8, 0.1, 0.1];
        assert_eq!(usual(FRAME, edge, 96), lies(740, 1100, 522, false));
        let small = Rect {
            left: 0,
            top: 0,
            right: 200,
            bottom: 400,
        };
        assert_eq!(usual(small, LOW, 96), lies(0, 200, 312, false));
    }

    #[test]
    fn the_box_keeps_the_side_it_is_aligned_to() {
        let slot = lies(200, 1000, 522, false);
        assert_eq!(corner(FRAME, slot, Align::Left, (300, 60)), (200, 462));
        assert_eq!(corner(FRAME, slot, Align::Centre, (300, 60)), (450, 462));
        assert_eq!(corner(FRAME, slot, Align::Right, (300, 60)), (700, 462));
        let down = lies(200, 1000, 118, true);
        assert_eq!(corner(FRAME, down, Align::Left, (300, 60)), (200, 118));
        // Never outside the window; larger than it, from its top left corner.
        assert_eq!(corner(FRAME, slot, Align::Left, (300, 600)), (200, 50));
        assert_eq!(corner(FRAME, slot, Align::Centre, (1200, 700)), (100, 50));
    }

    fn above(area: [f64; 4]) -> Subtitle {
        Subtitle {
            area,
            ..Subtitle::default()
        }
    }

    #[test]
    fn where_it_was_dragged_wins_and_scales_with_the_window() {
        let dragged = Subtitle {
            dragged: Some(Anchor {
                left: 0.1,
                right: 0.6,
                edge: 0.25,
                downward: true,
            }),
            ..above(LOW)
        };
        assert_eq!(slot(FRAME, &dragged, 96), lies(200, 700, 200, true));
        assert_eq!(slot(FRAME, &above(LOW), 96), usual(FRAME, LOW, 96));
    }

    fn dropped(left: i32, top: i32) -> Rect {
        Rect {
            left,
            top,
            right: left + 800,
            bottom: top + 134,
        }
    }

    fn kept(left: i32, top: i32) -> Option<Anchor> {
        anchor(FRAME, dropped(left, top), &above(LOW), 96)
    }

    #[test]
    fn a_dropped_frame_is_kept_by_its_sides_and_the_edge_it_grows_from() {
        // In the upper half it grows downward.
        let high = Anchor {
            left: 0.0,
            right: 0.8,
            edge: 0.05,
            downward: true,
        };
        assert_eq!(kept(100, 80), Some(high));
        let low = kept(300, 500).unwrap();
        assert!(!low.downward);
        assert_eq!((low.left, low.right), (0.2, 1.0));
        assert!((low.edge - 584.0 / 600.0).abs() < 1e-9, "{}", low.edge);
        // Past the edges it stays inside the window.
        let out = kept(5000, -5000).unwrap();
        assert_eq!((out.left, out.right, out.edge), (0.2, 1.0, 0.0));
    }

    #[test]
    fn a_drop_about_where_it_lies_by_itself_is_not_a_drag() {
        assert_eq!(kept(200, 388), None);
        assert_eq!(kept(212, 376), None);
        assert!(kept(213, 388).is_some());
        assert!(kept(200, 375).is_some());
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    fn button(covered: Option<Rect>) -> (i32, i32) {
        reset_corner(rect(200, 300, 900, 434), 30, covered, 96)
    }

    #[test]
    fn the_button_is_in_the_top_right_corner_of_the_frame() {
        assert_eq!(button(None), (866, 304));
    }

    #[test]
    fn under_the_popup_there_the_button_takes_the_other_top_corner() {
        assert_eq!(button(Some(rect(700, 100, 1100, 600))), (204, 304));
        // Both under it: where it would be without one.
        assert_eq!(button(Some(rect(0, 0, 1200, 700))), (866, 304));
    }

    fn block(text: &str, note: &str) -> Block {
        Block {
            text: text.into(),
            note: note.into(),
        }
    }

    fn hugging(widest: i32) -> Look {
        Look {
            width: widest,
            align: Align::Centre,
            framed: false,
            downward: false,
        }
    }

    fn painted(blocks: &[Block], widest: i32) -> Picture {
        let mut painter = Painter::new().unwrap();
        painter.paint(blocks, &hugging(widest), 96).unwrap()
    }

    /// Pixels lit by writing, which is far lighter than the box.
    fn lit(picture: &Picture) -> usize {
        picture.pixels.chunks(4).filter(|p| p[1] > 120).count()
    }

    /// The middle column and row of the writing, the border left out.
    fn middle_of_writing(picture: &Picture) -> (i32, i32) {
        let (width, height) = (picture.width, picture.height);
        let written: Vec<(i32, i32)> = (3..height - 3)
            .flat_map(|y| (3..width - 3).map(move |x| (x, y)))
            .filter(|&(x, y)| picture.pixels[((y * width + x) * 4 + 1) as usize] > 200)
            .collect();
        let middle =
            |values: Vec<i32>| (values.iter().min().unwrap() + values.iter().max().unwrap()) / 2;
        (
            middle(written.iter().map(|at| at.0).collect()),
            middle(written.iter().map(|at| at.1).collect()),
        )
    }

    #[test]
    fn nothing_to_write_is_no_picture_unless_it_is_framed() {
        let mut painter = Painter::new().unwrap();
        assert_eq!(painter.paint(&[], &hugging(500), 96), None);
        assert_eq!(painter.paint(&[block("", "")], &hugging(500), 96), None);
        let framed = Look {
            framed: true,
            ..hugging(500)
        };
        let empty = painter.paint(&[], &framed, 96).unwrap();
        assert_eq!((empty.width, empty.height), (500, 134));
        // A border tells where it is: brighter at the edge than inside.
        let at = |y: i32| empty.pixels[((y * 500 + 250) * 4 + 1) as usize];
        assert!(at(0) > at(60) + 40, "{} {}", at(0), at(60));
    }

    #[test]
    fn in_a_frame_the_writing_is_where_the_bare_box_would_have_it() {
        let mut painter = Painter::new().unwrap();
        let blocks = [block("Go now.", "")];
        let mut at = |align, downward| {
            let framed = Look {
                width: 500,
                align,
                framed: true,
                downward,
            };
            middle_of_writing(&painter.paint(&blocks, &framed, 96).unwrap())
        };
        let (left, low) = at(Align::Left, false);
        let (middle, high) = at(Align::Centre, true);
        let (right, _) = at(Align::Right, false);
        assert!(left < 80 && (230..270).contains(&middle) && right > 420);
        // Growing upward it sits at the bottom, growing downward at the top.
        assert!(low > 90 && high < 45, "{low} {high}");
    }

    #[test]
    fn a_half_see_through_box_with_writing_and_clear_corners() {
        let picture = painted(&[block("Go now.", "")], 500);
        let Picture {
            width,
            height,
            ref pixels,
        } = picture;
        assert!(width < 500 && height > 20, "{width} x {height}");
        assert_eq!(pixels.len(), (width * height * 4) as usize);
        assert_eq!(pixels[..4], [0; 4]);
        assert!(pixels.chunks(4).all(|p| p[..3].iter().all(|&c| c <= p[3])));
        // The middle of the top edge: the box alone.
        let edge = ((width * 2 + width / 2) * 4 + 3) as usize;
        assert!((150..230).contains(&pixels[edge]), "{}", pixels[edge]);
        assert!(lit(&picture) > 50);
    }

    #[test]
    fn long_text_wraps_within_the_widest_box() {
        let short = painted(&[block("Go.", "")], 300);
        let text = "the old bridge will not hold ".repeat(3);
        let long = painted(&[block(&text, "")], 300);
        assert!(long.width <= 300, "{}", long.width);
        assert!(long.height > short.height * 2 - 20);
    }

    #[test]
    fn the_small_line_and_further_areas_add_to_the_box() {
        let one = painted(&[block("Go now.", "")], 500);
        let noted = painted(&[block("Go now.", "khớp 2/3")], 500);
        let two = painted(&[block("Go now.", ""), block("Stay.", "")], 500);
        assert!(noted.height > one.height && two.height > noted.height);
        let alone = painted(&[block("", "khớp 2/3")], 500);
        assert!(alone.height < one.height && lit(&alone) > 10);
    }

    #[test]
    fn vietnamese_letters_are_drawn_with_their_marks() {
        let plain = painted(&[block("eeee", "")], 500);
        let marked = painted(&[block("ệệệệ", "")], 500);
        assert_ne!(plain.pixels, marked.pixels);
        assert!(lit(&marked) > lit(&plain));
    }

    #[test]
    fn the_button_that_puts_it_back_is_an_icon() {
        let mut painter = Painter::new().unwrap();
        let icon = painter.reset_icon(30, false).unwrap();
        assert_eq!((icon.width, icon.height), (30, 30));
        assert_eq!(icon.pixels[..4], [0; 4]);
        // Round: clear well into the corner, where a rounded square is not.
        assert_eq!(icon.pixels[(3 * 30 + 3) * 4 + 3], 0);
        assert!(lit(&icon) > 20, "{}", lit(&icon));
        let (x, y) = middle_of_writing(&icon);
        assert!((12..18).contains(&x) && (11..19).contains(&y), "{x} {y}");
        // A rim only under the pointer: at the middle of the top edge.
        let hovered = painter.reset_icon(30, true).unwrap();
        let rim = |picture: &Picture| picture.pixels[15 * 4 + 1];
        assert!(
            rim(&hovered) > rim(&icon) + 40,
            "{} {}",
            rim(&hovered),
            rim(&icon)
        );
    }
}
