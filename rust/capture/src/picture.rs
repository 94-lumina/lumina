//! What the reader is given of a frame: only the areas, at 1080 lines at most.

use lumina_core::{
    image::{resize_area, Bgr},
    regions::{view, Region},
};

/// Pictures higher than this are shrunk to it.
const READ_HEIGHT: usize = 1080;

/// A frame as Windows gives it: four bytes per pixel (blue, green, red, alpha), no padding.
pub struct Frame<'a> {
    pub width: usize,
    pub height: usize,
    /// [left, top, width, height] of what `bgra` holds of it.
    pub part: [usize; 4],
    pub bgra: &'a [u8],
}

/// How a frame is read: the size of the picture, the box of it that is filled, and the box of
/// the frame's own pixels that this comes from (both left, top, right, bottom).
struct Plan {
    shrunk: (usize, usize),
    filled: Option<([usize; 4], [usize; 4])>,
}

/// None for a frame without pixels.
fn plan(size: (usize, usize), wanted: Option<&[Option<Region>]>) -> Option<Plan> {
    if size.0 == 0 || size.1 == 0 {
        return None;
    }
    let height = size.1.min(READ_HEIGHT);
    let width = ((size.0 * height) as f64 / size.1 as f64).round_ties_even() as usize;
    let shrunk = (width.max(1), height);
    let filled = around(wanted, shrunk).map(|out| {
        // The same box in the frame's own pixels.
        let across = size.0 as f64 / shrunk.0 as f64;
        let down = size.1 as f64 / shrunk.1 as f64;
        let from = |value: usize, factor: f64, limit: usize| {
            ((value as f64 * factor).round_ties_even() as usize).min(limit)
        };
        let [left, top, right, bottom] = out;
        let (x, y) = (from(left, across, size.0 - 1), from(top, down, size.1 - 1));
        let taken = [
            x,
            y,
            from(right, across, size.0).max(x + 1),
            from(bottom, down, size.1).max(y + 1),
        ];
        (out, taken)
    });
    Some(Plan { shrunk, filled })
}

/// (left, top, right, bottom) of the frame that `picture` reads for `wanted`; None if nothing.
pub fn needed(size: (usize, usize), wanted: Option<&[Option<Region>]>) -> Option<[usize; 4]> {
    Some(plan(size, wanted)?.filled?.1)
}

/// The picture to read. With `wanted`, only the box around those areas is filled and the
/// rest is black, so that no more of the frame is converted than is looked at. None for a
/// frame without pixels, or whose part does not hold what is wanted.
pub fn picture(frame: &Frame<'_>, wanted: Option<&[Option<Region>]>) -> Option<Bgr> {
    let [part_left, part_top, part_width, part_height] = frame.part;
    if frame.bgra.len() < part_width * part_height * 4 {
        return None;
    }
    let plan = plan((frame.width, frame.height), wanted)?;
    let mut out = Bgr::filled(plan.shrunk.0, plan.shrunk.1, 0);
    let Some(([left, top, right, bottom], [x, y, far, low])) = plan.filled else {
        return Some(out);
    };
    if x < part_left || y < part_top || far > part_left + part_width || low > part_top + part_height
    {
        return None;
    }
    let part = converted(frame, [x - part_left, y - part_top, far - x, low - y]);
    let (width, height) = (right - left, bottom - top);
    let part = if (part.width, part.height) == (width, height) {
        part
    } else {
        resize_area(&part, width, height)
    };
    for (row, pixels) in part.data.chunks_exact(width * 3).enumerate() {
        let start = ((top + row) * out.width + left) * 3;
        out.data[start..start + width * 3].copy_from_slice(pixels);
    }
    Some(out)
}

/// (left, top, right, bottom) around what the areas look at; None if that is nothing.
fn around(wanted: Option<&[Option<Region>]>, size: (usize, usize)) -> Option<[usize; 4]> {
    let Some(areas) = wanted else {
        return Some([0, 0, size.0, size.1]);
    };
    (0..areas.len())
        .filter_map(|index| view(index, areas, size))
        .map(|view| {
            let [x, y, width, height] = view.rect;
            [x, y, x + width, y + height]
        })
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
}

/// The [left, top, width, height] of the frame's part without its alpha.
fn converted(frame: &Frame<'_>, [left, top, width, height]: [usize; 4]) -> Bgr {
    let mut data = vec![0u8; width * height * 3];
    for (row, out) in data.chunks_exact_mut(width * 3).enumerate() {
        let start = ((top + row) * frame.part[2] + left) * 4;
        let pixels = frame.bgra[start..start + width * 4].as_chunks::<4>().0;
        for (to, from) in out.as_chunks_mut::<3>().0.iter_mut().zip(pixels) {
            to.copy_from_slice(&from[..3]);
        }
    }
    Bgr {
        width,
        height,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Blue counts columns, green rows (both modulo 256).
    fn frame(width: usize, height: usize) -> Vec<u8> {
        let mut bgra = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                bgra.extend([x as u8, y as u8, 7, 255]);
            }
        }
        bgra
    }

    fn of(width: usize, height: usize, wanted: Option<&[Option<Region>]>) -> Option<Bgr> {
        let bgra = frame(width, height);
        picture(
            &Frame {
                width,
                height,
                part: [0, 0, width, height],
                bgra: &bgra,
            },
            wanted,
        )
    }

    /// The bytes of the [left, top, right, bottom] of a frame.
    fn cut(width: usize, height: usize, [left, top, right, bottom]: [usize; 4]) -> Vec<u8> {
        let bgra = frame(width, height);
        (top..bottom)
            .flat_map(|y| bgra[(y * width + left) * 4..(y * width + right) * 4].to_vec())
            .collect()
    }

    /// Only what is read is copied from the screen, and it must read the same.
    #[test]
    fn a_frame_cut_to_what_is_needed_gives_the_same_picture() {
        let wanted = [Some([0.1, 0.855, 0.8, 0.075]), Some([0.2, 0.1, 0.3, 0.2])];
        for (width, height) in [(640, 360), (1920, 1080), (2560, 1440), (3840, 2160)] {
            let [left, top, right, bottom] = needed((width, height), Some(&wanted)).unwrap();
            assert!(right <= width && bottom <= height, "{width}x{height}");
            assert!((right - left) * (bottom - top) < width * height);
            let bgra = cut(width, height, [left, top, right, bottom]);
            let part = Frame {
                width,
                height,
                part: [left, top, right - left, bottom - top],
                bgra: &bgra,
            };
            let out = picture(&part, Some(&wanted)).unwrap();
            let whole = of(width, height, Some(&wanted)).unwrap();
            assert!(out == whole, "{width}x{height}");
        }
    }

    #[test]
    fn everything_is_needed_for_the_whole_picture_and_nothing_for_no_area() {
        assert_eq!(needed((3840, 2160), None), Some([0, 0, 3840, 2160]));
        assert_eq!(needed((3840, 2160), Some(&[None, None])), None);
        assert_eq!(needed((0, 0), None), None);
    }

    /// The areas were changed and the screen has sent nothing since.
    #[test]
    fn a_part_that_does_not_hold_what_is_wanted_makes_no_picture() {
        let bgra = cut(400, 200, [0, 100, 400, 200]);
        let part = Frame {
            width: 400,
            height: 200,
            part: [0, 100, 400, 100],
            bgra: &bgra,
        };
        assert!(picture(&part, Some(&[Some([0.0, 0.6, 1.0, 0.4])])).is_some());
        assert!(picture(&part, Some(&[Some([0.0, 0.0, 1.0, 0.4])])).is_none());
        assert!(picture(&part, None).is_none());
    }

    #[test]
    fn a_frame_of_1080_lines_or_less_is_passed_on_as_it_is() {
        let out = of(300, 100, None).unwrap();
        assert_eq!((out.width, out.height), (300, 100));
        assert_eq!(out.pixel(260, 99), [4, 99, 7]);
    }

    #[test]
    fn a_higher_frame_is_shrunk_to_1080_lines() {
        let out = of(3840, 2160, None).unwrap();
        assert_eq!((out.width, out.height), (1920, 1080));
        // The average of columns 2 and 3, rows 4 and 5, rounded as OpenCV does.
        assert_eq!(out.pixel(1, 2), [3, 5, 7]);
    }

    #[test]
    fn only_the_box_around_the_wanted_areas_is_filled() {
        let wanted = [
            Some([0.0, 0.5, 0.5, 0.25]),
            None,
            Some([0.25, 0.75, 0.5, 0.25]),
        ];
        for height in [200, 2160] {
            let whole = of(400, height, None).unwrap();
            let out = of(400, height, Some(&wanted)).unwrap();
            assert_eq!((out.width, out.height), (whole.width, whole.height));
            let (w, h) = (out.width, out.height);
            for (x, y) in [(0, h / 2), (w * 3 / 4 - 1, h - 1), (w / 3, h * 3 / 4)] {
                assert_eq!(out.pixel(x, y), whole.pixel(x, y), "{height} at {x},{y}");
            }
            for (x, y) in [(0, 0), (w - 1, h - 1), (w / 2, h / 2 - 1)] {
                assert_eq!(out.pixel(x, y), [0, 0, 0], "{height} at {x},{y}");
            }
        }
    }

    #[test]
    fn no_areas_leave_the_picture_black_and_no_pixels_make_none() {
        let out = of(40, 20, Some(&[None])).unwrap();
        assert!(out.data.iter().all(|&value| value == 0));
        assert!(of(0, 20, None).is_none());
        let short = [0u8; 8];
        let torn = Frame {
            width: 4,
            height: 4,
            part: [0, 0, 4, 4],
            bgra: &short,
        };
        assert!(picture(&torn, None).is_none());
    }
}
