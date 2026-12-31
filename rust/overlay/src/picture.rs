//! The bubble's pixels: a dark rounded square with a thin edge and a dot for the status.

/// What the dot says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Reading,
    Paused,
    Error,
}

/// `side` x `side` premultiplied BGRA, top row first.
pub fn pixels(side: i32, status: Status) -> Vec<u8> {
    // Red, green, blue.
    const FILL: [f64; 3] = [32.0, 34.0, 40.0];
    const RIM: [f64; 3] = [120.0, 120.0, 128.0];
    const OPACITY: f64 = 0.9;
    let dot = match status {
        Status::Reading => [70.0, 200.0, 110.0],
        Status::Paused => [160.0, 160.0, 165.0],
        Status::Error => [230.0, 80.0, 70.0],
    };
    let mix = |base: f64, top: f64, share: f64| base + (top - base) * share;
    let whole = f64::from(side);
    let half = whole / 2.0;
    let radius = whole * 0.28;
    let mut out = Vec::with_capacity((side * side * 4).max(0) as usize);
    for y in 0..side {
        for x in 0..side {
            let (dx, dy) = (f64::from(x) + 0.5 - half, f64::from(y) + 0.5 - half);
            // Signed distance to the rounded square's edge, negative inside.
            let (qx, qy) = (dx.abs() - (half - radius), dy.abs() - (half - radius));
            let distance = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
            let cover = (0.5 - distance).clamp(0.0, 1.0);
            let rim = (distance + 2.0).clamp(0.0, 1.0);
            let inside_dot = (whole * 0.16 - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
            let alpha = cover * OPACITY;
            for channel in [2, 1, 0] {
                let colour = mix(
                    mix(FILL[channel], RIM[channel], rim),
                    dot[channel],
                    inside_dot,
                );
                out.push((colour * alpha).round() as u8);
            }
            out.push((255.0 * alpha).round() as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(picture: &[u8], side: i32, x: i32, y: i32) -> [u8; 4] {
        let from = ((y * side + x) * 4) as usize;
        [
            picture[from],
            picture[from + 1],
            picture[from + 2],
            picture[from + 3],
        ]
    }

    #[test]
    fn corners_are_see_through_and_colours_premultiplied() {
        for side in [40, 60] {
            let picture = pixels(side, Status::Reading);
            assert_eq!(picture.len(), (side * side * 4) as usize);
            for (x, y) in [(0, 0), (side - 1, 0), (0, side - 1), (side - 1, side - 1)] {
                assert_eq!(at(&picture, side, x, y), [0; 4]);
            }
            assert!(picture.chunks(4).all(|p| p[..3].iter().all(|&c| c <= p[3])));
            // Solid in the middle of an edge.
            assert!(at(&picture, side, side / 2, 4)[3] > 200);
        }
    }

    #[test]
    fn the_dot_has_a_colour_for_each_status() {
        let dot = |status| at(&pixels(40, status), 40, 20, 20);
        let [blue, green, red, _] = dot(Status::Reading);
        assert!(green > red && green > blue);
        let [blue, green, red, _] = dot(Status::Paused);
        assert!(red.abs_diff(green) < 20 && green.abs_diff(blue) < 20);
        let [blue, green, red, _] = dot(Status::Error);
        assert!(red > green && red > blue);
    }
}
