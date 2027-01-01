//! Drawing the areas on the game itself: where the lines of each border lie. Screen pixels.
//! A side is a window of its own, so that a drag moves thin strips and repaints nothing else.

use crate::geometry::Rect;

/// Most areas shown at once.
pub const AREAS: usize = 2;
/// The sides of every area and of the one being dragged.
pub const LINES: usize = (AREAS + 1) * 4;
/// A border's thickness at 100% scaling.
const THICK: i32 = 2;
/// A dash and the gap after it at 100% scaling, as on the picture in the window.
const DASHES: (i32, i32) = (6, 4);

/// What is shown while the areas are drawn on the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    /// Left, top, width and height of each area, as shares of the window; `None` if off.
    pub areas: [Option<[f64; 4]>; AREAS],
    /// Which area a drag draws.
    pub chosen: usize,
    /// Red, green and blue of each area's border.
    pub colours: [[u8; 3]; AREAS],
}

/// One side of a border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub rect: Rect,
    pub colour: [u8; 3],
    /// The length of a dash and of a gap; `None` for a full line.
    pub dashes: Option<(i32, i32)>,
}

impl Line {
    /// The strip as premultiplied BGRA, its dashes running along its longer side.
    pub fn pixels(&self) -> Vec<u8> {
        let width = (self.rect.right - self.rect.left).max(0);
        let height = (self.rect.bottom - self.rect.top).max(0);
        let [red, green, blue] = self.colour;
        let shown = |x: i32, y: i32| {
            let along = if width >= height { x } else { y };
            self.dashes
                .is_none_or(|(dash, gap)| along % (dash + gap) < dash)
        };
        (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                if shown(x, y) {
                    [blue, green, red, 255]
                } else {
                    [0; 4]
                }
            })
            .collect()
    }
}

/// The strips of every border in the window `frame`: four for each area that is on, then four
/// for a drag from one point of the window to another. The places stay put, so that a strip
/// is always the same window.
pub fn lines(
    frame: Rect,
    drawing: &Drawing,
    drag: Option<((i32, i32), (i32, i32))>,
    dpi: u32,
) -> [Option<Line>; LINES] {
    let scaled = |length: i32| length * dpi.max(96) as i32 / 96;
    let thick = scaled(THICK);
    let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
    let mut all = [None; LINES];
    let mut outline = |place: usize, area: Rect, colour: [u8; 3], dashes| {
        let (left, top) = (area.left - thick / 2, area.top - thick / 2);
        let (right, bottom) = (area.right - thick / 2, area.bottom - thick / 2);
        let across = |y| Rect {
            left,
            top: y,
            right: right + thick,
            bottom: y + thick,
        };
        let down = |x| Rect {
            left: x,
            top,
            right: x + thick,
            bottom: bottom + thick,
        };
        let sides = [across(top), across(bottom), down(left), down(right)];
        for (side, rect) in sides.into_iter().enumerate() {
            all[place * 4 + side] = Some(Line {
                rect,
                colour,
                dashes,
            });
        }
    };
    for (index, area) in drawing.areas.iter().enumerate() {
        let Some([x, y, w, h]) = *area else {
            continue;
        };
        let at =
            |from: i32, share: f64, whole: i32| from + (share * f64::from(whole)).round() as i32;
        let area = Rect {
            left: at(frame.left, x, width),
            top: at(frame.top, y, height),
            right: at(frame.left, x + w, width),
            bottom: at(frame.top, y + h, height),
        };
        outline(index, area, drawing.colours[index], None);
    }
    if let Some((from, to)) = drag {
        let within = |(x, y): (i32, i32)| (x.clamp(0, width), y.clamp(0, height));
        let (from, to) = (within(from), within(to));
        let area = Rect {
            left: frame.left + from.0.min(to.0),
            top: frame.top + from.1.min(to.1),
            right: frame.left + from.0.max(to.0),
            bottom: frame.top + from.1.max(to.1),
        };
        let dashes = Some((scaled(DASHES.0), scaled(DASHES.1)));
        outline(AREAS, area, drawing.colours[drawing.chosen % AREAS], dashes);
    }
    all
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const FRAME: Rect = Rect {
        left: 100,
        top: 50,
        right: 1100,
        bottom: 550,
    };
    const RED: [u8; 3] = [255, 0, 0];
    const BLUE: [u8; 3] = [0, 0, 255];

    fn drawing(second: Option<[f64; 4]>, chosen: usize) -> Drawing {
        Drawing {
            areas: [Some([0.1, 0.2, 0.5, 0.4]), second],
            chosen,
            colours: [RED, BLUE],
        }
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn an_area_is_four_strips_centred_on_its_edges_in_the_window() {
        let lines = lines(FRAME, &drawing(None, 0), None, 96);
        // Shares of 1000 x 500 from (100, 50): left 200, top 150, right 700, bottom 350.
        let sides: Vec<Rect> = lines.iter().flatten().map(|line| line.rect).collect();
        assert_eq!(
            sides,
            [
                rect(199, 149, 701, 151),
                rect(199, 349, 701, 351),
                rect(199, 149, 201, 351),
                rect(699, 149, 701, 351),
            ]
        );
        assert!(lines.iter().flatten().all(|line| line.colour == RED));
        // An area that is off leaves its places empty, as does no drag.
        assert!(lines[4..].iter().all(Option::is_none));
    }

    #[test]
    fn a_second_area_has_its_own_colour_and_the_dragged_one_that_of_the_chosen() {
        let shown = lines(
            FRAME,
            &drawing(Some([0.0, 0.0, 1.0, 0.1]), 1),
            Some(((900, 400), (300, 120))),
            96,
        );
        assert!(shown[4..8].iter().all(|line| line.unwrap().colour == BLUE));
        // The drag is told within the window, from either corner.
        assert_eq!(shown[8].unwrap().rect, rect(399, 169, 1001, 171));
        assert_eq!(shown[11].unwrap().rect, rect(999, 169, 1001, 451));
        assert!(shown[8..].iter().all(|line| line.unwrap().colour == BLUE));
    }

    #[test]
    fn a_drag_past_the_window_stops_at_its_edge() {
        let shown = lines(FRAME, &drawing(None, 0), Some(((-40, 10), (2000, 900))), 96);
        assert_eq!(shown[8].unwrap().rect, rect(99, 59, 1101, 61));
        assert_eq!(shown[9].unwrap().rect, rect(99, 549, 1101, 551));
    }

    #[test]
    fn lines_grow_with_the_scaling_and_never_vanish() {
        let thick = |dpi| {
            let top = lines(FRAME, &drawing(None, 0), None, dpi)[0].unwrap().rect;
            top.bottom - top.top
        };
        assert_eq!([thick(96), thick(144), thick(192), thick(0)], [2, 3, 4, 2]);
    }

    #[test]
    fn only_the_border_being_dragged_is_dashed_as_on_the_picture() {
        let shown = lines(FRAME, &drawing(None, 0), Some(((100, 100), (125, 103))), 96);
        assert!(shown[..4]
            .iter()
            .flatten()
            .all(|line| line.dashes.is_none()));
        assert!(shown[8..]
            .iter()
            .all(|line| line.unwrap().dashes == Some((6, 4))));
        let scaled = lines(FRAME, &drawing(None, 0), Some(((0, 0), (50, 50))), 192);
        assert_eq!(scaled[8].unwrap().dashes, Some((12, 8)));
    }

    #[test]
    fn a_dashed_strip_is_drawn_along_its_length_and_clear_between_the_dashes() {
        let solid = [0, 0, 255, 255];
        let clear = [0, 0, 0, 0];
        let strip = |right, bottom, dashes| Line {
            rect: rect(0, 0, right, bottom),
            colour: RED,
            dashes,
        };
        let expected: Vec<[u8; 4]> = (0..13)
            .map(|at| if at % 10 < 6 { solid } else { clear })
            .collect();
        // Across: both rows of the strip are alike. Down: both points of a row are.
        let across = strip(13, 2, Some((6, 4))).pixels();
        assert_eq!(across, [expected.concat(), expected.concat()].concat());
        let down = strip(2, 13, Some((6, 4))).pixels();
        let rows: Vec<u8> = expected
            .iter()
            .flat_map(|&pixel| [pixel, pixel].concat())
            .collect();
        assert_eq!(down, rows);
        assert_eq!(strip(3, 2, None).pixels(), [solid; 6].concat());
    }
}
