//! cv2.cvtColor to grey.

use super::Bgr;

/// One byte per pixel, with OpenCV's 15-bit weights of blue, green and red.
pub fn gray(src: &Bgr) -> Vec<u8> {
    src.data
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[b, g, r]| {
            let sum = u32::from(b) * 3735 + u32::from(g) * 19235 + u32::from(r) * 9798;
            ((sum + (1 << 14)) >> 15) as u8
        })
        .collect()
}
