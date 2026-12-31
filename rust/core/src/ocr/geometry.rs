//! The pieces of OpenCV and pyclipper the detector needs, on convex shapes only.

pub type Point = (f64, f64);

/// Convex hull (monotone chain), without collinear points.
pub fn convex_hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let mut hull: Vec<Point> = Vec::with_capacity(points.len() + 1);
    for upper in [false, true] {
        let start = hull.len();
        for index in 0..points.len() {
            let point = points[if upper {
                points.len() - 1 - index
            } else {
                index
            }];
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], point) <= 0.0
            {
                hull.pop();
            }
            hull.push(point);
        }
        hull.pop();
    }
    hull
}

fn cross(origin: Point, a: Point, b: Point) -> f64 {
    (a.0 - origin.0) * (b.1 - origin.1) - (a.1 - origin.1) * (b.0 - origin.0)
}

/// cv2.boxPoints of cv2.minAreaRect, and the sides of that rectangle.
pub struct Rect {
    pub corners: [Point; 4],
    pub width: f64,
    pub height: f64,
}

/// OpenCV's rotating calipers in its own single precision. Its rounding noise is kept:
/// rapidocr cuts the corners to whole numbers, where 23.999996 and 24 differ.
/// Ported from OpenCV 5.1.0 (Apache-2.0), modules/geometry/src/rotcalipers.cpp.
pub fn min_area_rect(points: Vec<Point>) -> Rect {
    let mut hull = convex_hull(points);
    if hull.len() < 3 {
        let first = hull.first().copied().unwrap_or((0.0, 0.0));
        return Rect {
            corners: [first; 4],
            width: 0.0,
            height: 0.0,
        };
    }
    // OpenCV's hull of a traced outline starts after its topmost, then leftmost, point.
    let count = hull.len();
    let top = (0..count)
        .min_by(|&a, &b| {
            hull[a]
                .1
                .total_cmp(&hull[b].1)
                .then(hull[a].0.total_cmp(&hull[b].0))
        })
        .unwrap_or(0);
    hull.rotate_left((top + 1) % count);
    let hull: Vec<[f32; 2]> = hull.iter().map(|&(x, y)| [x as f32, y as f32]).collect();
    let [corner, along, across] = calipers(&hull);

    let center = [
        corner[0] + (along[0] + across[0]) * 0.5,
        corner[1] + (along[1] + across[1]) * 0.5,
    ];
    let length = |v: [f32; 2]| {
        (f64::from(v[0]) * f64::from(v[0]) + f64::from(v[1]) * f64::from(v[1])).sqrt() as f32
    };
    let (mut width, mut height) = (length(across), length(along));
    let mut angle = -std::f64::consts::FRAC_PI_2;
    if along[0] == 0.0 && along[1] > 0.0 {
        std::mem::swap(&mut width, &mut height);
    } else {
        angle = -f64::from(along[0]).atan2(f64::from(along[1]));
    }
    let degrees = (angle * 180.0 / std::f64::consts::PI) as f32;

    // RotatedRect::points
    let radians = f64::from(degrees) * std::f64::consts::PI / 180.0;
    let b = radians.cos() as f32 * 0.5;
    let a = radians.sin() as f32 * 0.5;
    let (ah, aw, bh, bw) = (a * height, a * width, b * height, b * width);
    let [x, y] = center;
    let corners = [
        [x - ah - bw, y + bh - aw],
        [x + ah - bw, y - bh - aw],
        [x + ah + bw, y - bh + aw],
        [x - ah + bw, y + bh + aw],
    ]
    .map(|[x, y]| (f64::from(x), f64::from(y)));
    Rect {
        corners,
        width: f64::from(width),
        height: f64::from(height),
    }
}

/// One corner of the smallest rectangle and its two sides from there.
fn calipers(points: &[[f32; 2]]) -> [[f32; 2]; 3] {
    let count = points.len();
    let mut edges = Vec::with_capacity(count);
    let mut inverse_lengths = Vec::with_capacity(count);
    let (mut left, mut bottom, mut right, mut top) = (0, 0, 0, 0);
    for (index, &from) in points.iter().enumerate() {
        if from[0] < points[left][0] {
            left = index;
        }
        if from[0] > points[right][0] {
            right = index;
        }
        if from[1] > points[top][1] {
            top = index;
        }
        if from[1] < points[bottom][1] {
            bottom = index;
        }
        let to = points[(index + 1) % count];
        let edge = [to[0] - from[0], to[1] - from[1]];
        let (x, y) = (f64::from(edge[0]), f64::from(edge[1]));
        inverse_lengths.push((1.0 / (x * x + y * y).sqrt()) as f32);
        edges.push(edge);
    }

    let mut sides = [bottom, right, top, left];
    let mut smallest = f32::MAX;
    // (point on the left side, on the bottom side, base vector, width, height)
    let mut best = (0, 0, [1.0f32, 0.0], 0.0f32, 0.0f32);
    for _ in 0..count {
        // The side of the calipers with the smallest angle to its edge turns next.
        let turned = [
            edges[sides[0]],
            [edges[sides[1]][1], -edges[sides[1]][0]],
            [-edges[sides[2]][0], -edges[sides[2]][1]],
            [-edges[sides[3]][1], edges[sides[3]][0]],
        ];
        let mut main = 0;
        for index in 1..4 {
            if turned[index][1] * turned[main][0] - turned[index][0] * turned[main][1] < 0.0 {
                main = index;
            }
        }
        let at = sides[main];
        let lead = [
            edges[at][0] * inverse_lengths[at],
            edges[at][1] * inverse_lengths[at],
        ];
        let [a, b] = match main {
            0 => lead,
            1 => [lead[1], -lead[0]],
            2 => [-lead[0], -lead[1]],
            _ => [-lead[1], lead[0]],
        };
        sides[main] = (at + 1) % count;

        let span = |from: usize, to: usize| {
            [
                points[to][0] - points[from][0],
                points[to][1] - points[from][1],
            ]
        };
        let [dx, dy] = span(sides[3], sides[1]);
        let width = dx * a + dy * b;
        let [dx, dy] = span(sides[0], sides[2]);
        let height = -dx * b + dy * a;
        if width * height <= smallest {
            smallest = width * height;
            best = (sides[3], sides[0], [a, b], width, height);
        }
    }

    let (left, bottom, [a, b], width, height) = best;
    let (second_a, second_b) = (-b, a);
    let first_c = a * points[left][0] + points[left][1] * b;
    let second_c = second_a * points[bottom][0] + points[bottom][1] * second_b;
    let inverse = 1.0 / (a * second_b - second_a * b);
    let corner = [
        (first_c * second_b - second_c * b) * inverse,
        (a * second_c - second_a * first_c) * inverse,
    ];
    [
        corner,
        [a * width, b * width],
        [second_a * height, second_b * height],
    ]
}

pub fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Area of a polygon (shoelace), positive when its points turn the way `convex_hull` gives them.
fn signed_area(points: &[Point]) -> f64 {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum::<f64>()
        / 2.0
}

pub fn area(points: &[Point]) -> f64 {
    signed_area(points).abs()
}

pub fn perimeter(points: &[Point]) -> f64 {
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).map(|(&a, &b)| distance(a, b)).sum()
}

/// A convex polygon grown by `delta` with round corners, on whole pixels, as Clipper does it
/// (same arc steps, same rounding). The points given are cut to whole numbers first.
pub fn offset(polygon: &[Point], delta: f64) -> Vec<Point> {
    const ARC_TOLERANCE: f64 = 0.25;
    let mut points: Vec<Point> = polygon
        .iter()
        .map(|&(x, y)| (x.trunc(), y.trunc()))
        .collect();
    points.dedup();
    if points.len() < 3 || delta <= ARC_TOLERANCE {
        return points;
    }
    if signed_area(&points) < 0.0 {
        points.reverse();
    }
    let steps = (std::f64::consts::PI / (1.0 - ARC_TOLERANCE / delta).acos())
        .min(delta * std::f64::consts::PI);
    let (sin, cos) = (std::f64::consts::TAU / steps).sin_cos();
    let count = points.len();
    // Outward unit normal of the edge starting at each point.
    let normals: Vec<Point> = (0..count)
        .map(|index| {
            let (from, to) = (points[index], points[(index + 1) % count]);
            let length = distance(from, to);
            ((to.1 - from.1) / length, (from.0 - to.0) / length)
        })
        .collect();
    let mut grown = Vec::new();
    for (index, &(x, y)) in points.iter().enumerate() {
        let (before, after) = (normals[(index + count - 1) % count], normals[index]);
        let turn = (before.0 * after.1 - after.0 * before.1)
            .atan2(before.0 * after.0 + before.1 * after.1);
        let arc = ((steps / std::f64::consts::TAU * turn.abs()).round() as usize).max(1);
        let mut normal = before;
        for _ in 0..arc {
            grown.push((
                (x + normal.0 * delta).round(),
                (y + normal.1 * delta).round(),
            ));
            normal = (
                normal.0 * cos - sin * normal.1,
                normal.0 * sin + normal.1 * cos,
            );
        }
        grown.push(((x + after.0 * delta).round(), (y + after.1 * delta).round()));
    }
    grown
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values of cv2.boxPoints(cv2.minAreaRect(c)) on regions of real frames, noise included:
    /// pyclipper cuts 23.999996 to 23, so the noise moves boxes.
    #[test]
    fn corners_are_those_of_opencv_to_the_last_bit() {
        type Case = (&'static [(i32, i32)], [[f32; 2]; 4]);
        let cases: [Case; 3] = [
            (
                &[
                    (781, 24),
                    (782, 25),
                    (782, 32),
                    (781, 33),
                    (779, 34),
                    (748, 35),
                    (529, 35),
                    (505, 34),
                    (502, 33),
                    (501, 32),
                    (501, 28),
                    (502, 25),
                    (503, 24),
                ],
                [
                    [782.0, 34.999996],
                    [501.00003, 34.999996],
                    [501.00003, 23.999996],
                    [782.0, 23.999996],
                ],
            ),
            (
                &[
                    (559, 27),
                    (918, 28),
                    (921, 29),
                    (922, 31),
                    (922, 32),
                    (920, 34),
                    (916, 35),
                    (684, 36),
                    (391, 36),
                    (370, 35),
                    (368, 34),
                    (367, 33),
                    (366, 31),
                    (366, 30),
                    (367, 28),
                    (368, 27),
                ],
                [
                    [921.9998, 36.0],
                    [365.99994, 36.0],
                    [365.99994, 27.0],
                    [921.9998, 27.0],
                ],
            ),
            (
                &[
                    (548, 27),
                    (831, 28),
                    (861, 29),
                    (866, 30),
                    (868, 31),
                    (869, 33),
                    (869, 37),
                    (860, 37),
                    (416, 36),
                    (413, 33),
                    (413, 30),
                    (415, 28),
                    (418, 27),
                ],
                [
                    [868.99994, 37.020267],
                    [412.98654, 35.993217],
                    [413.00747, 26.695969],
                    [869.02094, 27.723019],
                ],
            ),
        ];
        for (points, expected) in cases {
            let points = points
                .iter()
                .map(|&(x, y)| (f64::from(x), f64::from(y)))
                .collect();
            let corners = min_area_rect(points)
                .corners
                .map(|(x, y)| [x as f32, y as f32]);
            assert_eq!(corners, expected);
        }
    }

    #[test]
    fn a_tilted_square_is_its_own_smallest_rectangle() {
        let diamond = convex_hull(vec![
            (5.0, 0.0),
            (10.0, 5.0),
            (5.0, 10.0),
            (0.0, 5.0),
            (5.0, 5.0),
        ]);
        assert_eq!(diamond.len(), 4);
        let rect = min_area_rect(diamond);
        assert!((rect.width * rect.height - 50.0).abs() < 1e-3);
    }

    #[test]
    fn growing_a_square_rounds_its_corners() {
        let grown = offset(
            &[(10.0, 10.0), (20.0, 10.0), (20.0, 20.0), (10.0, 20.0)],
            4.0,
        );
        let xs = grown.iter().map(|p| p.0);
        assert_eq!(xs.clone().fold(f64::INFINITY, f64::min), 6.0);
        assert_eq!(xs.fold(f64::NEG_INFINITY, f64::max), 24.0);
        assert!(grown.len() > 8 && !grown.contains(&(6.0, 6.0)));
    }
}
