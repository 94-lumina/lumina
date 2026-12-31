//! rapidocr's get_rotate_crop_image: a box warped upright, as cv2.warpPerspective does it.

use super::{resize::cubic, Bgr};

/// The quad (clockwise from the top left) warped upright: cubic, replicated border. A result
/// much higher than wide is turned a quarter counter-clockwise.
pub fn warp_crop(src: &Bgr, quad: [[f32; 2]; 4]) -> Bgr {
    let length = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let width = length(quad[0], quad[1]).max(length(quad[2], quad[3])) as usize;
    let height = length(quad[0], quad[3]).max(length(quad[1], quad[2])) as usize;
    let (w, h) = (width as f64, height as f64);
    let upright = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
    let map = homography(upright, quad.map(|p| [f64::from(p[0]), f64::from(p[1])]));
    // Source positions are taken to 1/32 of a pixel, weights scaled by 32768, as OpenCV does.
    let table: Vec<[i32; 16]> = (0..32 * 32)
        .map(|i| cubic_weights(i % 32, i / 32))
        .collect();
    let mut data = vec![0u8; width * height * 3];
    for (index, out) in data.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let (fx, fy) = ((index % width) as f64, (index / width) as f64);
        let depth = map[6] * fx + map[7] * fy + 1.0;
        let depth = if depth != 0.0 { 32.0 / depth } else { 0.0 };
        let sx = round((map[0] * fx + map[1] * fy + map[2]) * depth);
        let sy = round((map[3] * fx + map[4] * fy + map[5]) * depth);
        let weights = &table[((sy & 31) * 32 + (sx & 31)) as usize];
        *out = sample(src, (sx >> 5) - 1, (sy >> 5) - 1, weights);
    }
    let crop = Bgr {
        width,
        height,
        data,
    };
    if h / w >= 1.5 {
        rotate_left(&crop)
    } else {
        crop
    }
}

/// round_ties_even, without the library call it costs on the baseline processor.
fn round(value: f64) -> i64 {
    // Adding 1.5 * 2^52 leaves no fraction bits, so the addition itself rounds.
    const SHIFT: f64 = 6_755_399_441_055_744.0;
    ((value + SHIFT) - SHIFT) as i64
}

/// The weighted 4x4 pixels from (left, top); those outside repeat the edge.
fn sample(src: &Bgr, left: i64, top: i64, weights: &[i32; 16]) -> [u8; 3] {
    let inside =
        left >= 0 && top >= 0 && left + 4 <= src.width as i64 && top + 4 <= src.height as i64;
    let mut sums = [0i32; 3];
    for (row, weights) in weights.as_chunks::<4>().0.iter().enumerate() {
        let y = (top + row as i64).clamp(0, src.height as i64 - 1) as usize;
        let mut edge = [0u8; 12];
        let pixels: &[u8] = if inside {
            &src.data[(y * src.width + left as usize) * 3..][..12]
        } else {
            for (column, pixel) in edge.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let x = (left + column as i64).clamp(0, src.width as i64 - 1) as usize;
                pixel.copy_from_slice(src.pixel(x, y));
            }
            &edge
        };
        for (pixel, &weight) in pixels.as_chunks::<3>().0.iter().zip(weights) {
            for (sum, &value) in sums.iter_mut().zip(pixel) {
                *sum += i32::from(value) * weight;
            }
        }
    }
    sums.map(|sum| ((sum + (1 << 14)) >> 15).clamp(0, 255) as u8)
}

/// The 4x4 weights for a position fx/32, fy/32 past a pixel; they add up to 32768.
fn cubic_weights(fx: usize, fy: usize) -> [i32; 16] {
    let (across, down) = (cubic(fx as f32 / 32.0), cubic(fy as f32 / 32.0));
    let mut weights = [0i32; 16];
    for row in 0..4 {
        for column in 0..4 {
            weights[row * 4 + column] =
                (down[row] * across[column] * 32768.0).round_ties_even() as i32;
        }
    }
    // OpenCV puts the rounding difference on one of the four middle weights.
    let difference = weights.iter().sum::<i32>() - 32768;
    if difference != 0 {
        let middle = [5, 6, 9, 10];
        let chosen = if difference < 0 {
            middle.into_iter().max_by_key(|&i| weights[i])
        } else {
            middle.into_iter().min_by_key(|&i| weights[i])
        };
        weights[chosen.unwrap_or(5)] -= difference;
    }
    weights
}

/// The 8 coefficients (the 9th is 1) of the transform taking `from` to `to`.
fn homography(from: [[f64; 2]; 4], to: [[f64; 2]; 4]) -> [f64; 8] {
    let mut rows = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let ([x, y], [u, v]) = (from[i], to[i]);
        rows[i] = [x, y, 1.0, 0.0, 0.0, 0.0, -x * u, -y * u, u];
        rows[i + 4] = [0.0, 0.0, 0.0, x, y, 1.0, -x * v, -y * v, v];
    }
    for column in 0..8 {
        let pivot = (column..8)
            .max_by(|&a, &b| rows[a][column].abs().total_cmp(&rows[b][column].abs()))
            .unwrap_or(column);
        rows.swap(column, pivot);
        let pivot_row = rows[column];
        for (index, row) in rows.iter_mut().enumerate() {
            if index != column && pivot_row[column] != 0.0 {
                let factor = row[column] / pivot_row[column];
                for k in column..9 {
                    row[k] -= factor * pivot_row[k];
                }
            }
        }
    }
    std::array::from_fn(|i| rows[i][8] / rows[i][i])
}

/// np.rot90.
fn rotate_left(src: &Bgr) -> Bgr {
    let mut data = Vec::with_capacity(src.data.len());
    for x in (0..src.width).rev() {
        for y in 0..src.height {
            data.extend_from_slice(src.pixel(x, y));
        }
    }
    Bgr {
        width: src.height,
        height: src.width,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(width: usize, height: usize) -> Bgr {
        let data = (0..width * height * 3).map(|i| i as u8).collect();
        Bgr {
            width,
            height,
            data,
        }
    }

    #[test]
    fn positions_are_rounded_with_halves_to_even() {
        for value in [0.0, 2.5, 3.5, -2.5, -3.5, 1e9 + 0.5, 7.4999, -7.5001] {
            assert_eq!(round(value), value.round_ties_even() as i64, "{value}");
        }
    }

    #[test]
    fn an_upright_box_is_cut_out_as_it_is() {
        let image = numbered(6, 4);
        let out = warp_crop(&image, [[1.0, 1.0], [4.0, 1.0], [4.0, 3.0], [1.0, 3.0]]);
        assert_eq!((out.width, out.height), (3, 2));
        assert_eq!(out.pixel(0, 0), image.pixel(1, 1));
        assert_eq!(out.pixel(2, 1), image.pixel(3, 2));
    }

    #[test]
    fn a_box_reaching_the_picture_edge_stays_inside_it() {
        let out = warp_crop(
            &numbered(6, 4),
            [[0.0, 0.0], [6.0, 0.0], [6.0, 4.0], [0.0, 4.0]],
        );
        assert_eq!((out.width, out.height), (6, 4));
    }

    #[test]
    fn a_tall_box_is_turned_to_lie_down() {
        let out = warp_crop(
            &numbered(6, 8),
            [[0.0, 0.0], [2.0, 0.0], [2.0, 8.0], [0.0, 8.0]],
        );
        assert_eq!((out.width, out.height), (8, 2));
    }
}
