//! What happens to a cropped line before the recognizer, and to its answer.

use super::Language;
use crate::image::{replicate_border, resize, Bgr, Filter};

const LINE_HEIGHT: usize = 96;
/// Rows and columns of repeated edge around a line.
const LINE_PADDING: (usize, usize) = (8, 24);
/// The model reads lines 48 pixels high, in widths that are multiples of 320.
const MODEL_HEIGHT: usize = 48;
const WIDTH_STEP: usize = 320;

/// Low lines enlarged to 96 rows, then a border.
pub fn prepare_line(line: &Bgr) -> Bgr {
    let (rows, columns) = LINE_PADDING;
    if line.height >= LINE_HEIGHT {
        return replicate_border(line, rows, columns);
    }
    let factor = LINE_HEIGHT as f64 / line.height as f64;
    let width = (line.width as f64 * factor).round_ties_even() as usize;
    let height = (line.height as f64 * factor).round_ties_even() as usize;
    let large = resize(
        line,
        width,
        height,
        (1.0 / factor, 1.0 / factor),
        Filter::Lanczos4,
    );
    replicate_border(&large, rows, columns)
}

/// As cv2.resize(fx=stretch, fy=1), cubic.
pub fn stretch_line(line: &Bgr, stretch: f64) -> Bgr {
    let width = (line.width as f64 * stretch).round_ties_even() as usize;
    resize(
        line,
        width,
        line.height,
        (1.0 / stretch, 1.0),
        Filter::Cubic,
    )
}

/// The model input `[1, 3, 48, width]` of a line, padded with zeros on the right.
pub fn model_input(line: &Bgr) -> ([usize; 4], Vec<f32>) {
    let ratio = line.width as f64 / line.height as f64;
    let max_ratio = ratio.max(WIDTH_STEP as f64 / MODEL_HEIGHT as f64);
    let width = ((MODEL_HEIGHT as f64 * max_ratio) as usize).div_ceil(WIDTH_STEP) * WIDTH_STEP;
    let filled = ((MODEL_HEIGHT as f64 * ratio).ceil() as usize).min(width);
    let scale = (
        line.width as f64 / filled as f64,
        line.height as f64 / MODEL_HEIGHT as f64,
    );
    let small = resize(line, filled, MODEL_HEIGHT, scale, Filter::Linear);
    let mut data = vec![0.0; 3 * MODEL_HEIGHT * width];
    for (index, pixel) in small.data.as_chunks::<3>().0.iter().enumerate() {
        let (x, y) = (index % filled, index / filled);
        for (channel, &value) in pixel.iter().enumerate() {
            data[(channel * MODEL_HEIGHT + y) * width + x] = (value as f32 / 255.0 - 0.5) / 0.5;
        }
    }
    ([1, 3, MODEL_HEIGHT, width], data)
}

/// Characters of the model: "blank", those listed in the ONNX metadata, then a space.
/// None if the model carries no such list.
pub fn characters(onnx: &[u8]) -> Option<Vec<String>> {
    for (field, entry) in fields(onnx)? {
        // ModelProto.metadata_props: StringStringEntryProto (key 1, value 2).
        if field != 14 {
            continue;
        }
        let entry = fields(entry)?;
        let part = |number| {
            entry
                .iter()
                .find(|(field, _)| *field == number)
                .map(|(_, b)| *b)
        };
        if part(1) == Some(&b"character"[..]) {
            let mut all = vec!["blank".to_string()];
            all.extend(
                std::str::from_utf8(part(2)?)
                    .ok()?
                    .lines()
                    .map(str::to_string),
            );
            all.push(" ".to_string());
            return Some(all);
        }
    }
    None
}

/// What a model with these characters reads.
pub fn language(characters: &[String]) -> Language {
    // No model made for English has the letter.
    if characters.iter().any(|c| c == "\u{1ec7}") {
        Language::Vietnamese
    } else {
        Language::English
    }
}

/// Greedy CTC decoding of `[steps, classes]` probabilities, as rapidocr does it.
pub fn decode(probabilities: &[f32], characters: &[String]) -> (String, f32) {
    let round5 = |x: f64| (x * 1e5).round_ties_even() / 1e5;
    let (mut text, mut sum, mut kept, mut previous) = (String::new(), 0.0, 0u32, usize::MAX);
    for step in probabilities.chunks_exact(characters.len()) {
        let mut best = 0;
        for index in 1..step.len() {
            if step[index] > step[best] {
                best = index;
            }
        }
        if best != previous && best != 0 {
            text.push_str(&characters[best]);
            sum += round5(f64::from(step[best]));
            kept += 1;
        }
        previous = best;
    }
    let score = if kept == 0 {
        0.0
    } else {
        round5(sum / f64::from(kept))
    };
    (text, score as f32)
}

/// The length-delimited fields of a protobuf message as (field number, bytes).
fn fields(mut message: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    let mut found = Vec::new();
    while !message.is_empty() {
        let tag = varint(&mut message)?;
        match tag & 7 {
            0 => {
                varint(&mut message)?;
            }
            2 => {
                let length = usize::try_from(varint(&mut message)?).ok()?;
                found.push((tag >> 3, message.get(..length)?));
                message = &message[length..];
            }
            1 => message = message.get(8..)?,
            5 => message = message.get(4..)?,
            _ => return None,
        }
    }
    Some(found)
}

fn varint(message: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = message.split_first()?;
        *message = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_a_vietnamese_model_has_a_letter_with_a_circumflex_and_a_dot() {
        let chars = |list: &[&str]| list.iter().map(|c| c.to_string()).collect::<Vec<_>>();
        assert_eq!(
            super::language(&chars(&["a", "\u{ea}", "\u{1ec7}"])),
            super::Language::Vietnamese
        );
        assert_eq!(
            super::language(&chars(&["a", "\u{ea}", "\u{e9}"])),
            super::Language::English
        );
    }

    use super::*;

    fn one_hot(indices: &[usize], classes: usize, value: f32) -> Vec<f32> {
        let mut out = vec![0.0; indices.len() * classes];
        for (step, &index) in indices.iter().enumerate() {
            out[step * classes + index] = value;
        }
        out
    }

    fn chars(list: &[&str]) -> Vec<String> {
        list.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn tensor_widths_are_multiples_of_320() {
        for (width, expected) in [(64, 320), (734, 640), (1520, 960)] {
            let line = prepare_line(&Bgr::filled(width, 96, 128));
            let (shape, data) = model_input(&line);
            assert_eq!(shape, [1, 3, 48, expected], "line width {width}");
            assert_eq!(data.len(), 3 * 48 * expected);
            assert_eq!(data[expected - 1], 0.0, "padded with zeros");
        }
    }

    #[test]
    fn repeats_are_merged_and_blanks_dropped() {
        let probabilities = one_hot(&[0, 1, 1, 0, 1, 2], 3, 0.9);
        let (text, score) = decode(&probabilities, &chars(&["blank", "a", "b"]));
        assert_eq!(text, "aab");
        assert!((score - 0.9).abs() < 1e-6);
    }

    #[test]
    fn only_blanks_is_no_text_with_no_confidence() {
        let probabilities = one_hot(&[0, 0], 2, 1.0);
        assert_eq!(
            decode(&probabilities, &chars(&["blank", "a"])),
            (String::new(), 0.0)
        );
    }

    #[test]
    fn characters_come_from_the_onnx_metadata() {
        let entry = [&[0x0a, 9][..], b"character", &[0x12, 3], b"x\ny"].concat();
        let model = [&[0x08, 7][..], &[0x72, entry.len() as u8], &entry].concat();
        assert_eq!(characters(&model), Some(chars(&["blank", "x", "y", " "])));
        assert_eq!(characters(&[0x08, 7]), None);
    }

    #[test]
    fn a_very_long_line_reaches_the_model_at_full_size() {
        // 12000 x 112 pixels is 5143 wide at 48 rows; the next multiple of 320 holds it.
        let (shape, _) = model_input(&Bgr::filled(12000, 112, 0));
        assert_eq!(shape, [1, 3, 48, 5440]);
    }
}
