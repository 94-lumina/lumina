//! cv2.resize with INTER_AREA: an average over the area each result pixel covers; enlarging,
//! a variant of bilinear.

use super::{resize::blend, Bgr};

/// cv2.resize(src, (width, height), interpolation=cv2.INTER_AREA). No side may be empty.
pub fn resize_area(src: &Bgr, width: usize, height: usize) -> Bgr {
    // OpenCV derives the scale from its inverse; the last bit matters.
    let inverse = (
        width as f64 / src.width as f64,
        height as f64 / src.height as f64,
    );
    let scale = (1.0 / inverse.0, 1.0 / inverse.1);
    if scale.0 < 1.0 || scale.1 < 1.0 {
        let columns = enlarging_taps(width, src.width, scale.0, inverse.0, true);
        let rows = enlarging_taps(height, src.height, scale.1, inverse.1, false);
        return blend(src, &columns, &rows, true);
    }
    let whole = |value: f64| (value - value.round()).abs() < f64::EPSILON;
    if whole(scale.0) && whole(scale.1) {
        let block = (scale.0.round() as usize, scale.1.round() as usize);
        return block_average(src, width, height, block);
    }
    weighted_average(src, width, height, scale)
}

/// The two source positions of each result position, weights scaled by 2048.
fn enlarging_taps(
    count: usize,
    size: usize,
    scale: f64,
    inverse: f64,
    stop_at_edge: bool,
) -> Vec<Vec<(usize, i32)>> {
    (0..count)
        .map(|position| {
            let mut base = (position as f64 * scale).floor() as usize;
            let past = ((position + 1) as f64 - (base + 1) as f64 * inverse) as f32;
            let mut x = if past <= 0.0 {
                0.0
            } else {
                past - past.floor()
            };
            // OpenCV does this across only; down, the clamped rows give the same pixel.
            if stop_at_edge && base >= size - 1 {
                (base, x) = (size - 1, 0.0);
            }
            [(base, 1.0 - x), (base + 1, x)]
                .map(|(at, weight)| (at.min(size - 1), (weight * 2048.0).round_ties_even() as i32))
                .to_vec()
        })
        .collect()
}

fn block_average(src: &Bgr, width: usize, height: usize, block: (usize, usize)) -> Bgr {
    let area = block.0 * block.1;
    let share = 1.0 / area as f32;
    let mut data = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            let mut sums = [0u32; 3];
            for row in y * block.1..(y + 1) * block.1 {
                let from = (row * src.width + x * block.0) * 3;
                for pixel in src.data[from..from + block.0 * 3].as_chunks::<3>().0 {
                    for (sum, &value) in sums.iter_mut().zip(pixel) {
                        *sum += u32::from(value);
                    }
                }
            }
            data.extend(sums.map(|sum| {
                if block == (2, 2) {
                    ((sum + 2) >> 2) as u8
                } else {
                    (sum as f32 * share).round_ties_even() as u8
                }
            }));
        }
    }
    Bgr {
        width,
        height,
        data,
    }
}

/// One source position's share in one result position.
struct Share {
    from: usize,
    to: usize,
    weight: f32,
}

fn shares(size: usize, count: usize, scale: f64) -> Vec<Share> {
    let mut found = Vec::new();
    for to in 0..count {
        let start = to as f64 * scale;
        let end = start + scale;
        let cell = scale.min(size as f64 - start);
        let last = (end.floor() as usize).min(size - 1);
        let first = (start.ceil() as usize).min(last);
        let mut add = |from: usize, weight: f64| {
            found.push(Share {
                from,
                to,
                weight: weight as f32,
            });
        };
        if first as f64 - start > 1e-3 {
            add(first - 1, (first as f64 - start) / cell);
        }
        for from in first..last {
            add(from, 1.0 / cell);
        }
        if end - last as f64 > 1e-3 {
            add(last, (end - last as f64).min(1.0).min(cell) / cell);
        }
    }
    found
}

fn weighted_average(src: &Bgr, width: usize, height: usize, scale: (f64, f64)) -> Bgr {
    let across = shares(src.width, width, scale.0);
    let stride = width * 3;
    let mut sums = vec![0.0f32; stride * height];
    let mut row = vec![0.0f32; stride];
    let mut filled = usize::MAX;
    for down in shares(src.height, height, scale.1) {
        row.fill(0.0);
        let line = &src.data[down.from * src.width * 3..(down.from + 1) * src.width * 3];
        let (line, out) = (line.as_chunks::<3>().0, row.as_chunks_mut::<3>().0);
        for share in &across {
            for (sum, &value) in out[share.to].iter_mut().zip(&line[share.from]) {
                *sum += f32::from(value) * share.weight;
            }
        }
        // OpenCV sets a result row from its first source row and adds the others.
        let first = filled != down.to;
        filled = down.to;
        for (sum, &value) in sums[down.to * stride..(down.to + 1) * stride]
            .iter_mut()
            .zip(&row)
        {
            *sum = if first {
                down.weight * value
            } else {
                *sum + down.weight * value
            };
        }
    }
    let data = sums
        .iter()
        .map(|&sum| sum.round_ties_even().clamp(0.0, 255.0) as u8)
        .collect();
    Bgr {
        width,
        height,
        data,
    }
}
