//! Cheap looks at a band: where its text strokes are, and whether they changed.

use crate::image::{erode_5x5, gray, resize_area, Bgr};

/// Masks are made at this width, whatever the picture's.
pub const MASK_WIDTH: usize = 960;
/// Two masks showing this much of the same are the same.
const SAME_MASK_OVERLAP: f64 = 0.6;
/// A stroke pixel is this bright and this much brighter than its darkest neighbour.
const BRIGHT: u8 = 150;
const CONTRAST: u8 = 60;

/// Stroke pixels of a picture, `MASK_WIDTH` per row.
#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub bits: Vec<bool>,
}

/// Bright pixels next to a dark one: white glyphs with their drop shadow. The band may not
/// be empty.
pub fn text_mask(band: &Bgr) -> Mask {
    let rows = (band.height as f64 * MASK_WIDTH as f64 / band.width as f64).round_ties_even();
    let grey = gray(&resize_area(band, MASK_WIDTH, (rows as usize).max(1)));
    let darkest = erode_5x5(&grey, MASK_WIDTH);
    let bits = grey
        .iter()
        .zip(&darkest)
        .map(|(&value, &dark)| value > BRIGHT && value - dark > CONTRAST)
        .collect();
    Mask { bits }
}

pub fn same_mask(first: &Mask, second: &Mask) -> bool {
    // The scan region was changed.
    if first.bits.len() != second.bits.len() {
        return false;
    }
    let pairs = first.bits.iter().zip(&second.bits);
    let union = pairs.clone().filter(|(&a, &b)| a || b).count();
    let both = pairs.filter(|(&a, &b)| a && b).count();
    union == 0 || both as f64 / union as f64 >= SAME_MASK_OVERLAP
}

/// The masks inside the boxes (left, top, right, bottom) of the band, one after another.
pub fn strokes(band: &Bgr, boxes: &[[usize; 4]]) -> Vec<bool> {
    boxes
        .iter()
        .filter_map(|&[left, top, right, bottom]| {
            let (right, bottom) = (right.min(band.width), bottom.min(band.height));
            (right > left && bottom > top)
                .then(|| text_mask(&band.crop(left, top, right - left, bottom - top)).bits)
        })
        .flatten()
        .collect()
}

/// The mean of frames of one size, rounded down.
pub fn average(frames: &[&Bgr]) -> Bgr {
    let (width, height) = frames.first().map_or((0, 0), |f| (f.width, f.height));
    let mut total = vec![0u32; width * height * 3];
    for frame in frames {
        for (sum, &value) in total.iter_mut().zip(&frame.data) {
            *sum += u32::from(value);
        }
    }
    let count = frames.len().max(1) as u32;
    let data = total.iter().map(|&sum| (sum / count) as u8).collect();
    Bgr {
        width,
        height,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A white bar on black, `left` pixels from the left edge.
    fn band(left: usize) -> Bgr {
        let mut image = Bgr::filled(960, 40, 0);
        for y in 10..30 {
            image.data[(y * 960 + left) * 3..(y * 960 + left + 20) * 3].fill(255);
        }
        image
    }

    #[test]
    fn strokes_are_the_bright_pixels_near_dark_ones() {
        let mask = text_mask(&band(100));
        assert_eq!(mask.bits.len(), 960 * 40);
        assert_eq!(
            mask.bits.iter().filter(|&&bit| bit).count(),
            20 * 20 - 16 * 16
        );
        assert!(text_mask(&Bgr::filled(960, 40, 255))
            .bits
            .iter()
            .all(|&bit| !bit));
    }

    #[test]
    fn masks_of_other_text_or_another_size_differ() {
        let mask = text_mask(&band(100));
        assert!(same_mask(&mask, &mask));
        assert!(!same_mask(&mask, &text_mask(&band(400))));
        assert!(!same_mask(&mask, &text_mask(&Bgr::filled(960, 80, 0))));
        let empty = text_mask(&Bgr::filled(960, 40, 0));
        assert!(same_mask(&empty, &empty));
    }

    #[test]
    fn strokes_of_boxes_outside_the_band_are_nothing() {
        let image = band(100);
        assert!(strokes(&image, &[[2000, 0, 2100, 40], [50, 30, 40, 35]]).is_empty());
        assert_eq!(
            strokes(&image, &[[0, 0, 2000, 100]]),
            text_mask(&image).bits
        );
    }

    #[test]
    fn frames_are_averaged_rounding_down() {
        let (a, b) = (Bgr::filled(2, 1, 10), Bgr::filled(2, 1, 13));
        assert_eq!(average(&[&a, &b]), Bgr::filled(2, 1, 11));
    }
}
