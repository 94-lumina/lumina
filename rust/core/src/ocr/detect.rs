//! What rapidocr does around the detector model: the picture it is given, and the boxes made
//! of the score map it returns. Holes in a region are ignored.

use super::{
    geometry::{self, Point},
    Quad,
};
use crate::image::{dilate_2x2, pad_vertical, resize_to, Bgr, Filter};

const MIN_SIDE: usize = 30;
const MIN_HEIGHT: usize = 30;
const MAX_SIDE: usize = 1280;
const THRESHOLD: f32 = 0.3;
const MIN_SCORE: f64 = 0.5;
const MAX_REGIONS: usize = 1000;
const MIN_REGION_SIDE: f64 = 3.0;
const UNCLIP_RATIO: f64 = 1.6;
/// Boxes whose tops are closer than this (pixels) are on one line.
const SAME_LINE: f32 = 10.0;

/// The model's input and how to get from its boxes back to the picture.
pub struct Input {
    pub shape: [usize; 4],
    pub data: Vec<f32>,
    /// Size of the picture the boxes are first made in (after enlarging and padding).
    size: (usize, usize),
    pad_top: usize,
    /// Original pixels per pixel of that picture, before padding (x, y).
    ratio: (f32, f32),
    original: (usize, usize),
}

/// The nearest multiple of 32, halves to the even one.
fn multiple_of_32(value: usize) -> usize {
    (value as f64 / 32.0).round_ties_even() as usize * 32
}

/// None for a picture too thin to be searched.
pub fn prepare(image: &Bgr) -> Option<Input> {
    let original = (image.width, image.height);
    let shortest = image.width.min(image.height);
    if shortest == 0 {
        return None;
    }
    let mut picture = None;
    let mut ratio = (1.0, 1.0);
    if shortest < MIN_SIDE {
        let scale = MIN_SIDE as f64 / shortest as f64;
        let width = multiple_of_32((image.width as f64 * scale) as usize);
        let height = multiple_of_32((image.height as f64 * scale) as usize);
        if width == 0 || height == 0 {
            return None;
        }
        ratio = (
            image.width as f32 / width as f32,
            image.height as f32 / height as f32,
        );
        picture = Some(resize_to(image, width, height, Filter::Linear));
    }
    let mut pad_top = 0;
    let current = picture.as_ref().unwrap_or(image);
    if current.height <= MIN_HEIGHT {
        pad_top = (MIN_HEIGHT * 2).abs_diff(current.height) / 2;
        picture = Some(pad_vertical(current, pad_top));
    }
    let current = picture.as_ref().unwrap_or(image);

    let longest = current.width.max(current.height);
    let shrink = if longest > MAX_SIDE {
        MAX_SIDE as f64 / longest as f64
    } else {
        1.0
    };
    let width = multiple_of_32((current.width as f64 * shrink) as usize);
    let height = multiple_of_32((current.height as f64 * shrink) as usize);
    if width == 0 || height == 0 {
        return None;
    }
    let resized = resize_to(current, width, height, Filter::Linear);
    let mut data = vec![0.0; 3 * width * height];
    for (index, pixel) in resized.data.as_chunks::<3>().0.iter().enumerate() {
        for (channel, &value) in pixel.iter().enumerate() {
            data[channel * width * height + index] = (value as f32 / 255.0 - 0.5) / 0.5;
        }
    }
    Some(Input {
        shape: [1, 3, height, width],
        data,
        size: (current.width, current.height),
        pad_top,
        ratio,
        original,
    })
}

/// The boxes, in the picture's pixels, of a score map as large as the model input.
pub fn find(map: &[f32], input: &Input) -> Vec<Quad> {
    let [_, _, height, width] = input.shape;
    if map.len() != width * height {
        return Vec::new();
    }
    let mask: Vec<bool> = map.iter().map(|&value| value > THRESHOLD).collect();
    let mask = dilate_2x2(&mask, width);
    let boxes = regions(&mask, width)
        .into_iter()
        .take(MAX_REGIONS)
        .filter_map(|outline| box_of(outline, map, (width, height), input))
        .collect();
    let mut boxes = sorted(boxes);
    for point in boxes.iter_mut().flatten() {
        point[1] -= input.pad_top as f32;
        point[0] = (point[0] * input.ratio.0).clamp(0.0, input.original.0 as f32);
        point[1] = (point[1] * input.ratio.1).clamp(0.0, input.original.1 as f32);
    }
    boxes
}

/// The ends of every row run of each 8-connected region: enough for its convex hull.
fn regions(mask: &[bool], width: usize) -> Vec<Vec<Point>> {
    let height = mask.len() / width;
    let mut seen = vec![false; mask.len()];
    let mut found = Vec::new();
    let mut pending = Vec::new();
    for start in 0..mask.len() {
        if !mask[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        pending.push(start);
        let mut outline = Vec::new();
        while let Some(at) = pending.pop() {
            let (x, y) = (at % width, at / width);
            if x == 0 || !mask[at - 1] || x + 1 == width || !mask[at + 1] {
                outline.push((x as f64, y as f64));
            }
            for row in y.saturating_sub(1)..=(y + 1).min(height - 1) {
                for column in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                    let next = row * width + column;
                    if mask[next] && !seen[next] {
                        seen[next] = true;
                        pending.push(next);
                    }
                }
            }
        }
        found.push(outline);
    }
    found
}

/// Corners as cv2's boxPoints ordered by rapidocr: top left, top right, bottom right, bottom left.
fn ordered(mut corners: [Point; 4]) -> [Point; 4] {
    corners.sort_by(|a, b| a.0.total_cmp(&b.0));
    let [a, b, c, d] = corners;
    let (top_left, bottom_left) = if b.1 > a.1 { (a, b) } else { (b, a) };
    let (top_right, bottom_right) = if d.1 > c.1 { (c, d) } else { (d, c) };
    [top_left, top_right, bottom_right, bottom_left]
}

fn box_of(outline: Vec<Point>, map: &[f32], size: (usize, usize), input: &Input) -> Option<Quad> {
    let rect = geometry::min_area_rect(outline);
    if rect.width.min(rect.height) < MIN_REGION_SIDE {
        return None;
    }
    let corners = ordered(rect.corners);
    if score(map, size, &corners) < MIN_SCORE {
        return None;
    }
    let distance = geometry::area(&corners) * UNCLIP_RATIO / geometry::perimeter(&corners);
    let grown = geometry::offset(&corners, distance);
    let rect = geometry::min_area_rect(grown);
    if rect.width.min(rect.height) < MIN_REGION_SIDE + 2.0 {
        return None;
    }
    // numpy does this in single precision.
    let scale = |value: f64, from: usize, to: usize| {
        f64::from((value as f32 / from as f32 * to as f32).round_ties_even()).clamp(0.0, to as f64)
    };
    let scaled = ordered(rect.corners).map(|(x, y)| {
        (
            scale(x, size.0, input.size.0),
            scale(y, size.1, input.size.1),
        )
    });
    clipped(scaled, input.size)
}

/// rapidocr's filter_det_res: corners reordered and kept inside; slivers dropped.
fn clipped(mut corners: [Point; 4], size: (usize, usize)) -> Option<Quad> {
    corners.sort_by(|a, b| a.0.total_cmp(&b.0));
    let [mut a, mut b, mut c, mut d] = corners;
    if b.1 < a.1 {
        std::mem::swap(&mut a, &mut b);
    }
    if d.1 < c.1 {
        std::mem::swap(&mut c, &mut d);
    }
    let quad = [a, c, d, b].map(|(x, y)| {
        (
            x.clamp(0.0, size.0 as f64 - 1.0).trunc(),
            y.clamp(0.0, size.1 as f64 - 1.0).trunc(),
        )
    });
    let wide = geometry::distance(quad[0], quad[1]).trunc() > 3.0;
    let tall = geometry::distance(quad[0], quad[3]).trunc() > 3.0;
    (wide && tall).then(|| quad.map(|(x, y)| [x as f32, y as f32]))
}

/// The mean score inside a box, its outline included.
fn score(map: &[f32], size: (usize, usize), corners: &[Point; 4]) -> f64 {
    let bound = |value: f64, limit: usize| value.clamp(0.0, limit as f64 - 1.0) as usize;
    let xs = corners.map(|c| c.0);
    let ys = corners.map(|c| c.1);
    let left = bound(xs.into_iter().fold(f64::INFINITY, f64::min).floor(), size.0);
    let right = bound(
        xs.into_iter().fold(f64::NEG_INFINITY, f64::max).ceil(),
        size.0,
    );
    let top = bound(ys.into_iter().fold(f64::INFINITY, f64::min).floor(), size.1);
    let bottom = bound(
        ys.into_iter().fold(f64::NEG_INFINITY, f64::max).ceil(),
        size.1,
    );
    // fillPoly gets the corners cut to whole pixels of the cropped map.
    let shifted = |value: f64, by: usize| f64::from((value - by as f64) as f32).trunc();
    let polygon = corners.map(|(x, y)| (shifted(x, left), shifted(y, top)));
    let (mut total, mut count) = (0.0, 0usize);
    for y in top..=bottom {
        for x in left..=right {
            if covers(&polygon, ((x - left) as f64, (y - top) as f64)) {
                total += map[y * size.0 + x] as f64;
                count += 1;
            }
        }
    }
    if count == 0 {
        0.0
    } else {
        total / count as f64
    }
}

/// Whether a pixel is inside a convex polygon or on the line drawn around it.
fn covers(polygon: &[Point; 4], point: Point) -> bool {
    let (mut left_of, mut right_of) = (false, false);
    for index in 0..4 {
        let (from, to) = (polygon[index], polygon[(index + 1) % 4]);
        let edge = (to.0 - from.0, to.1 - from.1);
        let offset = (point.0 - from.0, point.1 - from.1);
        let side = edge.0 * offset.1 - edge.1 * offset.0;
        left_of |= side > 0.0;
        right_of |= side < 0.0;
        let length = edge.0 * edge.0 + edge.1 * edge.1;
        let along = if length > 0.0 {
            ((offset.0 * edge.0 + offset.1 * edge.1) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if geometry::distance(offset, (edge.0 * along, edge.1 * along)) <= 0.5 {
            return true;
        }
    }
    !(left_of && right_of)
}

/// Top to bottom; boxes on one line left to right.
fn sorted(mut boxes: Vec<Quad>) -> Vec<Quad> {
    boxes.sort_by(|a, b| a[0][1].total_cmp(&b[0][1]));
    let mut line = 0;
    let mut previous = None;
    let mut numbered: Vec<(usize, Quad)> = boxes
        .into_iter()
        .map(|quad| {
            if previous.is_some_and(|y| quad[0][1] - y >= SAME_LINE) {
                line += 1;
            }
            previous = Some(quad[0][1]);
            (line, quad)
        })
        .collect();
    numbered.sort_by(|a, b| a.0.cmp(&b.0).then(a.1[0][0].total_cmp(&b.1[0][0])));
    numbered.into_iter().map(|(_, quad)| quad).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 64x32 picture is given to the model as it is.
    fn boxes(blocks: &[(usize, usize, usize, usize, f32)]) -> Vec<Quad> {
        let input = prepare(&Bgr::filled(64, 32, 0)).unwrap();
        assert_eq!(input.shape, [1, 3, 32, 64]);
        let mut map = vec![0.0; 64 * 32];
        for &(left, top, right, bottom, value) in blocks {
            for y in top..=bottom {
                map[y * 64 + left..=y * 64 + right].fill(value);
            }
        }
        find(&map, &input)
    }

    fn quad(left: f32, top: f32, right: f32, bottom: f32) -> Quad {
        [[left, top], [right, top], [right, bottom], [left, bottom]]
    }

    /// Pixels 10..=29 x 10..=15, dilated to 10..=30 x 10..=16, grown by 120 * 1.6 / 52 = 3.7.
    #[test]
    fn a_block_becomes_its_box_grown_on_every_side() {
        assert_eq!(
            boxes(&[(10, 10, 29, 15, 1.0)]),
            [quad(6.0, 6.0, 34.0, 20.0)]
        );
    }

    #[test]
    fn blocks_apart_are_boxes_of_their_own_left_to_right() {
        let found = boxes(&[(40, 10, 55, 15, 1.0), (8, 10, 23, 15, 1.0)]);
        assert_eq!(found.len(), 2);
        assert!(found[0][0][0] < found[1][0][0]);
    }

    #[test]
    fn a_faint_block_is_dropped() {
        assert!(boxes(&[(10, 10, 29, 15, 0.4)]).is_empty());
    }

    #[test]
    fn a_speck_is_dropped() {
        assert!(boxes(&[(10, 10, 11, 11, 1.0)]).is_empty());
    }

    #[test]
    fn a_box_at_the_edge_stays_inside_the_picture() {
        let found = boxes(&[(0, 0, 20, 8, 1.0)]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0][0], [0.0, 0.0]);
    }

    #[test]
    fn a_large_picture_is_shrunk_to_multiples_of_32() {
        let input = prepare(&Bgr::filled(2560, 200, 0)).unwrap();
        // 200 * 0.5 = 100, the nearest multiple of 32 is 96.
        assert_eq!(input.shape, [1, 3, 96, 1280]);
    }

    #[test]
    fn a_picture_lower_than_30_pixels_is_enlarged_first() {
        let input = prepare(&Bgr::filled(100, 20, 0)).unwrap();
        // 20 rows become 30, rounded to 32; 100 columns become 150, rounded to 160.
        assert_eq!(input.shape, [1, 3, 32, 160]);
    }
}
