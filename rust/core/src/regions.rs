//! Scan areas of one picture, also when they overlap.
//!
//! Areas that overlap would each read pieces of the other one's lines. So each of them
//! looks for lines on both together, where no line is cut, and keeps only its own: a line
//! belongs to the area holding most of it, the smaller area if several hold as much.

use crate::ocr::{boxes::extent, Quad};

/// (x, y, width, height) of an area, in pixels or, if none is above 1, in 0..1 fractions.
pub type Region = [f64; 4];

/// Areas that can be read at once; each adds about as much reading work as the first.
pub const MAX_AREAS: usize = 5;
/// A line with less than this share inside an area is not that area's.
const MIN_SHARE: f32 = 0.5;
/// Shares this close count as equal.
const SHARE_TOLERANCE: f32 = 0.05;

/// (left, top, right, bottom)
type Bounds = [f32; 4];

/// What one area looks at.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// (left, top, width, height) of the pixels to look for lines in.
    pub rect: [usize; 4],
    /// (left, top, width, height) of the area itself within those pixels.
    pub own: [usize; 4],
    /// The overlapping areas in picture pixels, this one among them, when there are several.
    shared: Vec<(usize, Bounds)>,
    index: usize,
}

impl View {
    pub fn shares(&self) -> bool {
        self.shared.len() > 1
    }

    /// Whether a line found at `quad`, within `rect`, is this area's.
    pub fn keeps(&self, quad: &Quad) -> bool {
        if !self.shares() {
            return true;
        }
        let [left, top, right, bottom] = extent(quad);
        let (x, y) = (self.rect[0] as f32, self.rect[1] as f32);
        owner([left + x, top + y, right + x, bottom + y], &self.shared) == Some(self.index)
    }
}

fn size([left, top, right, bottom]: Bounds) -> f32 {
    (right - left).max(0.0) * (bottom - top).max(0.0)
}

fn common(a: Bounds, b: Bounds) -> Bounds {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

/// Which of the areas the line belongs to.
fn owner(line: Bounds, areas: &[(usize, Bounds)]) -> Option<usize> {
    let share = |area: Bounds| size(common(line, area)) / size(line).max(1.0);
    let best = areas
        .iter()
        .map(|&(_, area)| share(area))
        .fold(0.0, f32::max);
    if best < MIN_SHARE {
        return None;
    }
    areas
        .iter()
        .filter(|&&(_, area)| share(area) >= best - SHARE_TOLERANCE)
        .min_by(|a, b| size(a.1).total_cmp(&size(b.1)))
        .map(|&(index, _)| index)
}

/// (left, top, right, bottom) of a region on a picture of `picture` (width, height), cut to it.
fn pixels(region: Region, picture: (usize, usize)) -> [usize; 4] {
    let [mut x, mut y, mut w, mut h] = region;
    let (width, height) = (picture.0 as f64, picture.1 as f64);
    if region.iter().all(|&value| value <= 1.0) {
        (x, y, w, h) = (x * width, y * height, w * width, h * height);
    }
    let inside = |value: f64, limit: f64| value.round_ties_even().clamp(0.0, limit) as usize;
    [
        inside(x, width),
        inside(y, height),
        inside(x + w, width),
        inside(y + h, height),
    ]
}

/// The view of `regions[index]` on a picture; None if that area is off or holds no pixel.
pub fn view(index: usize, regions: &[Option<Region>], picture: (usize, usize)) -> Option<View> {
    let boxes: Vec<(usize, [usize; 4])> = regions
        .iter()
        .enumerate()
        .filter_map(|(number, region)| region.map(|region| (number, pixels(region, picture))))
        .filter(|(_, [left, top, right, bottom])| right > left && bottom > top)
        .collect();
    let mine = boxes.iter().find(|(number, _)| *number == index)?.1;
    let shared: Vec<_> = boxes
        .into_iter()
        .filter(|(_, b)| {
            mine[0].max(b[0]) < mine[2].min(b[2]) && mine[1].max(b[1]) < mine[3].min(b[3])
        })
        .collect();
    let [left, top, right, bottom] = shared.iter().fold(mine, |all, (_, b)| {
        [
            all[0].min(b[0]),
            all[1].min(b[1]),
            all[2].max(b[2]),
            all[3].max(b[3]),
        ]
    });
    Some(View {
        rect: [left, top, right - left, bottom - top],
        own: [
            mine[0] - left,
            mine[1] - top,
            mine[2] - mine[0],
            mine[3] - mine[1],
        ],
        shared: shared
            .into_iter()
            .map(|(n, b)| (n, b.map(|v| v as f32)))
            .collect(),
        index,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (usize, usize) = (1000, 500);
    /// x 50..750, y 150..450
    const WIDE: Region = [0.05, 0.3, 0.7, 0.6];
    /// x 650..980, y 150..300
    const SIDE: Region = [0.65, 0.3, 0.33, 0.3];

    /// The areas that keep a line lying at these picture coordinates.
    fn owners(regions: &[Option<Region>], line: [usize; 4]) -> Vec<usize> {
        (0..regions.len())
            .filter(|&index| {
                let Some(view) = view(index, regions, SIZE) else {
                    return false;
                };
                let [x, y, width, height] = view.rect;
                let (left, top) = (line[0].max(x), line[1].max(y));
                let (right, bottom) = (line[2].min(x + width), line[3].min(y + height));
                if left >= right || top >= bottom {
                    return false; // the area never sees it
                }
                let [left, right] = [left, right].map(|value| (value - x) as f32);
                let [top, bottom] = [top, bottom].map(|value| (value - y) as f32);
                view.keeps(&[[left, top], [right, top], [right, bottom], [left, bottom]])
            })
            .collect()
    }

    #[test]
    fn areas_apart_are_read_as_they_are() {
        let regions = [Some([0.1, 0.7, 0.8, 0.2]), Some([0.0, 0.0, 1.0, 0.2])];
        let view = view(0, &regions, SIZE).unwrap();
        assert_eq!(view.rect, [100, 350, 800, 100]);
        assert!(!view.shares());
        assert_eq!(view.own, [0, 0, 800, 100]);
    }

    #[test]
    fn an_area_alone_is_read_as_it_is() {
        let view = view(0, &[Some(WIDE), None], SIZE).unwrap();
        assert_eq!((view.rect, view.shares()), ([50, 150, 700, 300], false));
    }

    #[test]
    fn overlapping_areas_look_at_both_together_and_watch_their_own_part() {
        let regions = [Some(WIDE), Some(SIDE)];
        let wide = view(0, &regions, SIZE).unwrap();
        let side = view(1, &regions, SIZE).unwrap();
        assert_eq!(
            (wide.rect, side.rect),
            ([50, 150, 930, 300], [50, 150, 930, 300])
        );
        assert_eq!(wide.own, [0, 0, 700, 300]);
        assert_eq!(side.own, [600, 0, 330, 150]);
    }

    #[test]
    fn a_line_belongs_to_the_area_holding_most_of_it_the_smaller_on_a_tie() {
        let both = [Some(WIDE), Some(SIDE)];
        assert_eq!(owners(&both, [640, 170, 970, 200]), [1]);
        assert_eq!(owners(&both, [900, 260, 970, 290]), [1]);
        assert_eq!(owners(&both, [200, 250, 700, 280]), [0]);
        assert_eq!(owners(&both, [660, 200, 740, 230]), [1]);
        assert_eq!(
            owners(
                &[Some([0.0, 0.0, 1.0, 1.0]), Some(SIDE)],
                [700, 200, 900, 230]
            ),
            [1]
        );
        assert!(owners(&both, [760, 400, 960, 440]).is_empty());
    }

    #[test]
    fn pixels_and_fractions_round_halves_to_even() {
        let view = view(0, &[Some([2.5, 3.5, 10.0, 10.0])], SIZE).unwrap();
        assert_eq!(view.rect, [2, 4, 10, 10]);
    }

    #[test]
    fn an_area_off_the_picture_or_without_size_is_not_looked_at() {
        for region in [
            [1.2, 0.1, 0.3, 0.3],
            [0.5, 0.5, 0.0001, 0.2],
            [0.5, 0.5, 0.2, 0.0],
        ] {
            assert!(view(0, &[Some(region)], SIZE).is_none(), "{region:?}");
        }
        assert!(view(0, &[None], SIZE).is_none());
        let cut = view(0, &[Some([0.9, 0.9, 0.5, 0.5])], SIZE).unwrap();
        assert_eq!(cut.rect, [900, 450, 100, 50]);
    }

    #[test]
    fn of_three_areas_overlapping_in_a_chain_each_line_has_one_owner() {
        // x 0..400, 300..700, 600..1000; the first and the last do not touch.
        let regions = [
            Some([0.0, 0.0, 0.4, 0.4]),
            Some([0.3, 0.0, 0.4, 0.4]),
            Some([0.6, 0.0, 0.4, 0.4]),
        ];
        assert_eq!(owners(&regions, [20, 40, 280, 80]), [0]);
        assert_eq!(owners(&regions, [420, 40, 580, 80]), [1]);
        assert_eq!(owners(&regions, [720, 40, 980, 80]), [2]);
        // Half in the first overlap, more of it in the middle area.
        assert_eq!(owners(&regions, [350, 40, 500, 80]), [1]);
    }
}
