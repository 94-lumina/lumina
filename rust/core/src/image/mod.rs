//! Pictures and the OpenCV operations the reader relies on, giving the same pixels.

mod area;
mod gray;
mod morph;
mod resize;
mod warp;

pub use area::resize_area;
pub use gray::gray;
pub use morph::{dilate_2x2, dilate_5x5, erode_5x5};
pub use resize::{resize, resize_to, Filter};
pub use warp::warp_crop;

/// An 8-bit picture with three channels in the order blue, green, red.
#[derive(Clone, Debug, PartialEq)]
pub struct Bgr {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Bgr {
    pub fn filled(width: usize, height: usize, value: u8) -> Self {
        Self {
            width,
            height,
            data: vec![value; width * height * 3],
        }
    }

    /// The part of `width` x `height` at (left, top), which must lie inside.
    pub fn crop(&self, left: usize, top: usize, width: usize, height: usize) -> Bgr {
        let mut data = Vec::with_capacity(width * height * 3);
        for row in top..top + height {
            let from = (row * self.width + left) * 3;
            data.extend_from_slice(&self.data[from..from + width * 3]);
        }
        Bgr {
            width,
            height,
            data,
        }
    }

    pub fn pixel(&self, x: usize, y: usize) -> &[u8] {
        let at = (y * self.width + x) * 3;
        &self.data[at..at + 3]
    }
}

/// cv2.copyMakeBorder with BORDER_REPLICATE.
pub fn replicate_border(src: &Bgr, vertical: usize, horizontal: usize) -> Bgr {
    let (width, height) = (src.width + 2 * horizontal, src.height + 2 * vertical);
    let mut data = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        let from_y = y.saturating_sub(vertical).min(src.height - 1);
        for x in 0..width {
            let from_x = x.saturating_sub(horizontal).min(src.width - 1);
            data.extend_from_slice(src.pixel(from_x, from_y));
        }
    }
    Bgr {
        width,
        height,
        data,
    }
}

/// Black rows above and below.
pub fn pad_vertical(src: &Bgr, rows: usize) -> Bgr {
    let mut data = vec![0; rows * src.width * 3];
    data.extend_from_slice(&src.data);
    data.resize(data.len() + rows * src.width * 3, 0);
    Bgr {
        width: src.width,
        height: src.height + 2 * rows,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_border_repeats_the_edge_pixels() {
        let mut image = Bgr::filled(2, 1, 10);
        image.data[3..].fill(20);
        let out = replicate_border(&image, 1, 2);
        assert_eq!((out.width, out.height), (6, 3));
        let row: Vec<u8> = out.data[..18].iter().step_by(3).copied().collect();
        assert_eq!(row, [10, 10, 10, 20, 20, 20]);
    }

    #[test]
    fn vertical_padding_is_black() {
        let out = pad_vertical(&Bgr::filled(2, 1, 9), 2);
        assert_eq!((out.width, out.height), (2, 5));
        assert_eq!(out.pixel(0, 1), [0, 0, 0]);
        assert_eq!(out.pixel(1, 2), [9, 9, 9]);
        assert_eq!(out.pixel(1, 4), [0, 0, 0]);
    }
}
