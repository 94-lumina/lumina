//! Morphology on binary maps.

/// cv2.dilate with a 2x2 kernel: a pixel is set if it or one up and left of it is set.
pub fn dilate_2x2(mask: &[bool], width: usize) -> Vec<bool> {
    (0..mask.len())
        .map(|i| {
            let (x, y) = (i % width, i / width);
            mask[i]
                || (x > 0 && mask[i - 1])
                || (y > 0 && mask[i - width])
                || (x > 0 && y > 0 && mask[i - width - 1])
        })
        .collect()
}

/// cv2.erode of a grey picture with a 5x5 kernel: the darkest pixel around, inside it.
pub fn erode_5x5(grey: &[u8], width: usize) -> Vec<u8> {
    around_5x5(grey, width, u8::min)
}

/// cv2.dilate of a binary map with a 5x5 kernel.
pub fn dilate_5x5(mask: &[bool], width: usize) -> Vec<bool> {
    around_5x5(mask, width, |a, b| a || b)
}

/// Combines each value with those up to two columns and rows away, along then down.
/// Whole slices are combined at a time so that the compiler can vectorise.
fn around_5x5<T: Copy>(values: &[T], width: usize, pick: impl Fn(T, T) -> T) -> Vec<T> {
    let merge = |out: &mut [T], other: &[T]| {
        for (value, &next) in out.iter_mut().zip(other) {
            *value = pick(*value, next);
        }
    };
    let mut along = values.to_vec();
    for (out, row) in along
        .chunks_exact_mut(width)
        .zip(values.chunks_exact(width))
    {
        for shift in 1..=2.min(width - 1) {
            merge(&mut out[shift..], &row[..width - shift]);
            merge(&mut out[..width - shift], &row[shift..]);
        }
    }
    let mut down = along.clone();
    let height = values.len() / width;
    for (y, out) in down.chunks_exact_mut(width).enumerate() {
        for row in y.saturating_sub(2)..(y + 3).min(height) {
            merge(out, &along[row * width..(row + 1) * width]);
        }
    }
    down
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_pixel_grows_right_and_down() {
        let mut mask = vec![false; 9];
        mask[4] = true;
        let set: Vec<usize> = dilate_2x2(&mask, 3)
            .iter()
            .enumerate()
            .filter(|(_, &v)| v)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(set, [4, 5, 7, 8]);
    }

    #[test]
    fn a_5x5_kernel_reaches_two_pixels_each_way() {
        let mut mask = vec![false; 7 * 7];
        mask[24] = true;
        let grown = dilate_5x5(&mask, 7);
        assert_eq!(grown.iter().filter(|&&bit| bit).count(), 25);
        assert!(grown[8] && grown[40] && !grown[0]);
        let mut grey = vec![200u8; 7 * 7];
        grey[0] = 10;
        let darkest = erode_5x5(&grey, 7);
        assert_eq!([darkest[16], darkest[17], darkest[6]], [10, 200, 200]);
    }
}
