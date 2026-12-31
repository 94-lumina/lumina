//! cv2.resize for 8-bit pictures, with OpenCV's fixed-point arithmetic.

use super::Bgr;

#[derive(Clone, Copy, Debug)]
pub enum Filter {
    Linear,
    Cubic,
    Lanczos4,
}

/// cv2.resize to a size.
pub fn resize_to(src: &Bgr, width: usize, height: usize, filter: Filter) -> Bgr {
    let scale = (
        src.width as f64 / width as f64,
        src.height as f64 / height as f64,
    );
    resize(src, width, height, scale, filter)
}

/// cv2.resize; `scale` is source pixels per result pixel (x, y), which differs from the
/// ratio of the sizes when cv2 is given factors instead of a size.
pub fn resize(src: &Bgr, width: usize, height: usize, scale: (f64, f64), filter: Filter) -> Bgr {
    // OpenCV averages the four pixels instead when linear would halve exactly.
    if matches!(filter, Filter::Linear) && scale == (2.0, 2.0) {
        return halve(src, width, height);
    }
    let columns = taps(width, src.width, scale.0, filter);
    let rows = taps(height, src.height, scale.1, filter);
    blend(src, &columns, &rows, matches!(filter, Filter::Linear))
}

/// Applies the source positions and weights (scaled by 2048) of each column and row.
pub(super) fn blend(
    src: &Bgr,
    columns: &[Vec<(usize, i32)>],
    rows: &[Vec<(usize, i32)>],
    linear: bool,
) -> Bgr {
    let (width, height) = (columns.len(), rows.len());
    // Horizontal pass into integers scaled by 2048, then the vertical one.
    let stride = width * 3;
    let mut across = vec![0i32; stride * src.height];
    let taken = columns.first().map_or(0, Vec::len);
    let flat: Vec<(usize, i32)> = columns.iter().flatten().copied().collect();
    for (out, line) in across
        .chunks_exact_mut(stride)
        .zip(src.data.chunks_exact(src.width * 3))
    {
        match taken {
            2 => across_row::<2>(out, line, &flat),
            4 => across_row::<4>(out, line, &flat),
            _ => across_row::<8>(out, line, &flat),
        }
    }
    let row = |at: usize| &across[at * stride..(at + 1) * stride];
    let mut data = vec![0u8; stride * height];
    let mut sums = vec![0i64; stride];
    for (out, tap) in data.chunks_exact_mut(stride).zip(rows) {
        if let (true, &[(a, wa), (b, wb)]) = (linear, tap.as_slice()) {
            // OpenCV's two-row kernel drops bits on the way.
            for ((value, &first), &second) in out.iter_mut().zip(row(a)).zip(row(b)) {
                let sum = ((wa * (first >> 4)) >> 16) + ((wb * (second >> 4)) >> 16);
                *value = ((sum + 2) >> 2).clamp(0, 255) as u8;
            }
        } else if let Some(at) = only_row(tap) {
            // A row resized to its own height: the same result, in 32 bits.
            for (value, &sum) in out.iter_mut().zip(row(at)) {
                *value = ((sum + (1 << 10)) >> 11).clamp(0, 255) as u8;
            }
        } else {
            sums.fill(0);
            for &(at, weight) in tap {
                for (sum, &value) in sums.iter_mut().zip(row(at)) {
                    *sum += i64::from(value) * i64::from(weight);
                }
            }
            for (value, &sum) in out.iter_mut().zip(&sums) {
                *value = ((sum + (1 << 21)) >> 22).clamp(0, 255) as u8;
            }
        }
    }
    Bgr {
        width,
        height,
        data,
    }
}

/// The source row, if it is the only one with any weight.
fn only_row(tap: &[(usize, i32)]) -> Option<usize> {
    let mut weighted = tap.iter().filter(|(_, weight)| *weight != 0);
    match (weighted.next(), weighted.next()) {
        (Some(&(at, 2048)), None) => Some(at),
        _ => None,
    }
}

/// One row of the horizontal pass, `N` source pixels for each result pixel.
fn across_row<const N: usize>(out: &mut [i32], line: &[u8], taps: &[(usize, i32)]) {
    let line = line.as_chunks::<3>().0;
    for (sums, tap) in out
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(taps.as_chunks::<N>().0)
    {
        let mut total = [0i32; 3];
        for &(at, weight) in tap {
            for (sum, &value) in total.iter_mut().zip(&line[at]) {
                *sum += i32::from(value) * weight;
            }
        }
        *sums = total;
    }
}

fn halve(src: &Bgr, width: usize, height: usize) -> Bgr {
    let mut data = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            let (left, top) = ((2 * x).min(src.width - 1), (2 * y).min(src.height - 1));
            let (right, bottom) = ((left + 1).min(src.width - 1), (top + 1).min(src.height - 1));
            for channel in 0..3 {
                let sum: u16 = [(left, top), (right, top), (left, bottom), (right, bottom)]
                    .iter()
                    .map(|&(x, y)| u16::from(src.pixel(x, y)[channel]))
                    .sum();
                data.push(((sum + 2) >> 2) as u8);
            }
        }
    }
    Bgr {
        width,
        height,
        data,
    }
}

/// For each result position, the source positions and their weights scaled by 2048.
fn taps(count: usize, size: usize, scale: f64, filter: Filter) -> Vec<Vec<(usize, i32)>> {
    (0..count)
        .map(|position| {
            let centre = ((position as f64 + 0.5) * scale - 0.5) as f32;
            let mut base = centre.floor() as i64;
            let mut x = centre - base as f32;
            if matches!(filter, Filter::Linear) {
                if base < 0 {
                    (base, x) = (0, 0.0);
                }
                if base >= size as i64 - 1 {
                    (base, x) = (size as i64 - 1, 0.0);
                }
            }
            let weights = match filter {
                Filter::Linear => vec![1.0 - x, x],
                Filter::Cubic => cubic(x).to_vec(),
                Filter::Lanczos4 => lanczos4(x).to_vec(),
            };
            let first = base - (weights.len() as i64 / 2 - 1);
            weights
                .iter()
                .enumerate()
                .map(|(i, &weight)| {
                    let at = (first + i as i64).clamp(0, size as i64 - 1) as usize;
                    (at, (weight * 2048.0).round_ties_even() as i32)
                })
                .collect()
        })
        .collect()
}

/// The weights of the four pixels around a position `x` past the second one (a = -0.75).
pub(super) fn cubic(x: f32) -> [f32; 4] {
    const A: f32 = -0.75;
    let first = ((A * (x + 1.0) - 5.0 * A) * (x + 1.0) + 8.0 * A) * (x + 1.0) - 4.0 * A;
    let second = ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
    let third = ((A + 2.0) * (1.0 - x) - (A + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
    [first, second, third, 1.0 - first - second - third]
}

fn lanczos4(x: f32) -> [f32; 8] {
    const S45: f64 = std::f64::consts::FRAC_1_SQRT_2;
    const CS: [[f64; 2]; 8] = [
        [1.0, 0.0],
        [-S45, -S45],
        [0.0, 1.0],
        [S45, -S45],
        [-1.0, 0.0],
        [S45, S45],
        [0.0, -1.0],
        [-S45, S45],
    ];
    let mut weights = [0.0f32; 8];
    if x < f32::EPSILON {
        weights[3] = 1.0;
        return weights;
    }
    let x = f64::from(x);
    let quarter = std::f64::consts::FRAC_PI_4;
    let (sine, cosine) = (-(x + 3.0) * quarter).sin_cos();
    for (i, weight) in weights.iter_mut().enumerate() {
        let y = -(x + 3.0 - i as f64) * quarter;
        *weight = ((CS[i][0] * sine + CS[i][1] * cosine) / (y * y)) as f32;
    }
    let sum: f32 = weights.iter().sum();
    weights.map(|w| w / sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_picture_stays_flat_under_every_filter() {
        for filter in [Filter::Linear, Filter::Cubic, Filter::Lanczos4] {
            let out = resize_to(&Bgr::filled(7, 5, 200), 19, 11, filter);
            assert!(out.data.iter().all(|&v| v == 200), "{filter:?}");
        }
    }

    #[test]
    fn halving_with_linear_averages_the_four_pixels() {
        let mut image = Bgr::filled(2, 2, 0);
        image
            .data
            .copy_from_slice(&[10, 0, 0, 20, 0, 0, 30, 0, 0, 43, 0, 0]);
        let out = resize_to(&image, 1, 1, Filter::Linear);
        assert_eq!(out.data, [26, 0, 0]);
    }
}
