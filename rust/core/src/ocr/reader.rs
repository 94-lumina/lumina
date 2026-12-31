//! The lines of a picture, with their confidence.

use super::Language;
use super::{
    boxes,
    engine::{Models, OpenVino},
    recognize, text, Quad,
};
use crate::{
    image::{warp_crop, Bgr},
    Result,
};

/// Ways a line is widened before reading; the second only if the first is unsure.
pub const STRETCHES: [f64; 2] = [1.75, 1.25];
const CONFIDENT: f32 = 0.99;
/// Readings the recognizer itself is this unsure of count as nothing.
const HEARD: f32 = 0.5;
const MIN_SCORE: f32 = 0.80;
const MIN_ALNUM_CHARS: usize = 2;
/// Box heights added on each side to read the punctuation at its ends.
const END_MARGIN: f32 = 0.25;
/// How far in brightness (of 255) a pixel beyond a line's end is from the middle one there
/// to count as part of a mark, and the share of such pixels, one in this many, that makes one.
const MARK_LEVEL: i32 = 35;
const MARK_SHARE: usize = 200;

/// The two models, as the reader uses them.
pub trait Engines {
    /// The detector's boxes on a picture.
    fn find(&mut self, image: &Bgr) -> Result<Vec<Quad>>;
    /// (text, confidence) of one line prepared and stretched.
    fn recognize(&mut self, line: &Bgr) -> Result<(String, f32)>;
    fn language(&self) -> Language {
        Language::English
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub text: String,
    pub score: f32,
    /// (left, top, right, bottom) in the picture.
    pub bounds: [usize; 4],
}

pub struct Reader<E> {
    engines: E,
    /// The last picture searched and its boxes.
    searched: Option<(Bgr, Vec<Quad>)>,
}

impl<E: Engines> Reader<E> {
    pub fn new(engines: E) -> Self {
        Self {
            engines,
            searched: None,
        }
    }

    /// Runs both models once on blank pictures, so that the first subtitle is not slower.
    pub fn warm_up(&mut self) -> Result<()> {
        self.read(&Bgr::filled(256, 64, 0), None)?;
        self.read_line(&Bgr::filled(256, 48, 0), &STRETCHES)?;
        Ok(())
    }

    /// The lines, top to bottom; with `keep`, only those whose box it accepts.
    pub fn read(&mut self, image: &Bgr, keep: Option<&dyn Fn(&Quad) -> bool>) -> Result<Vec<Line>> {
        let mut found = self.find_boxes(image)?;
        if let Some(keep) = keep {
            found.retain(|quad| keep(quad));
        }
        let english = self.engines.language() == Language::English;
        let mut lines = Vec::new();
        for quad in boxes::reading_order(boxes::join_words(found)) {
            let (heard, score) = self.read_box(image, &quad)?;
            let letters = heard.chars().filter(|c| c.is_alphanumeric()).count();
            if score >= MIN_SCORE && letters >= MIN_ALNUM_CHARS {
                let [left, top, right, bottom] = boxes::extent(&quad);
                lines.push(Line {
                    text: if english {
                        text::fix_lone_i(&text::fix_text(&heard))
                    } else {
                        text::fix_text(&heard)
                    },
                    score,
                    bounds: [
                        left.max(0.0) as usize,
                        top.max(0.0) as usize,
                        right.ceil() as usize,
                        bottom.ceil() as usize,
                    ],
                });
            }
        }
        Ok(lines)
    }

    /// What the recognizer makes of a line that is already prepared, weak answers included.
    pub fn recognize(&mut self, line: &Bgr) -> Result<(String, f32)> {
        self.engines.recognize(line)
    }

    /// The detector's boxes; reading one picture again does not search it again.
    pub fn find_boxes(&mut self, image: &Bgr) -> Result<Vec<Quad>> {
        if let Some((searched, found)) = &self.searched {
            if searched == image {
                return Ok(found.clone());
            }
        }
        let found = self.engines.find(image)?;
        self.searched = Some((image.clone(), found.clone()));
        Ok(found)
    }

    /// The text of a box, its end punctuation taken from a wider box when something lies
    /// beyond its ends and the words agree.
    pub fn read_box(&mut self, image: &Bgr, quad: &Quad) -> Result<(String, f32)> {
        let (tight, score, stretch) = self.read_line(&warp_crop(image, *quad), &STRETCHES)?;
        if text::bare_words(&tight).is_empty() {
            return Ok((tight, score));
        }
        let wider = boxes::widen(quad, END_MARGIN, image.width);
        let cut = warp_crop(image, wider);
        let beyond = |a: usize, b: usize| {
            (quad[a][0] - wider[b][0])
                .hypot(quad[a][1] - wider[b][1])
                .round() as usize
        };
        let (left, right) = (beyond(0, 0), beyond(1, 1));
        // With nothing there, the wider box would only be read for the same answer.
        if !marked(&cut, 0, left) && !marked(&cut, cut.width.saturating_sub(right), right) {
            return Ok((tight, score));
        }
        let (wide, wide_score, _) = self.read_line(&cut, &[stretch])?;
        Ok(if text::agrees(&wide, &tight) {
            (wide, wide_score)
        } else {
            (tight, score)
        })
    }

    /// (text, confidence, the stretch that gave them) of a cropped line.
    pub fn read_line(&mut self, line: &Bgr, stretches: &[f64]) -> Result<(String, f32, f64)> {
        let mut best = (String::new(), 0.0, stretches[0]);
        if line.width == 0 || line.height == 0 {
            return Ok(best);
        }
        let line = recognize::prepare_line(line);
        for &stretch in stretches {
            let wide = recognize::stretch_line(&line, stretch);
            let (heard, score) = self.engines.recognize(&wide)?;
            if score >= HEARD && score > best.1 {
                let words: Vec<&str> = heard.split_whitespace().collect();
                best = (words.join(" "), score, stretch);
            }
            if best.1 >= CONFIDENT {
                break;
            }
        }
        Ok(best)
    }
}

/// What the reading rules read pictures through.
pub trait TextReader {
    /// The lines, top to bottom; with `keep`, only those whose box it accepts.
    fn read(&mut self, image: &Bgr, keep: Option<&dyn Fn(&Quad) -> bool>) -> Result<Vec<Line>>;
    fn language(&self) -> Language {
        Language::English
    }
}

impl<E: Engines> TextReader for Reader<E> {
    fn read(&mut self, image: &Bgr, keep: Option<&dyn Fn(&Quad) -> bool>) -> Result<Vec<Line>> {
        Reader::read(self, image, keep)
    }

    fn language(&self) -> Language {
        self.engines.language()
    }
}

impl Reader<OpenVino> {
    pub fn load(models: &Models, threads: usize) -> Result<Self> {
        let mut reader = Self::new(OpenVino::load(models, threads)?);
        reader.warm_up()?;
        Ok(reader)
    }
}

/// Whether the columns `from..from + width` hold more than a plain background.
fn marked(image: &Bgr, from: usize, width: usize) -> bool {
    let end = (from + width).min(image.width);
    let mut levels: Vec<i32> = image
        .data
        .chunks_exact(image.width.max(1) * 3)
        .flat_map(|row| row[from.min(end) * 3..end * 3].as_chunks::<3>().0)
        .map(|pixel| pixel.iter().map(|&value| i32::from(value)).sum::<i32>() / 3)
        .collect();
    if levels.is_empty() {
        return false;
    }
    let middle = levels.len() / 2;
    let middle = *levels.select_nth_unstable(middle).1;
    let odd = levels
        .iter()
        .filter(|&&level| (level - middle).abs() > MARK_LEVEL)
        .count();
    odd * MARK_SHARE > levels.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the given boxes, and the given readings in turn (the last one again after).
    struct Fake {
        boxes: Vec<Quad>,
        readings: Vec<(&'static str, f32)>,
        searches: usize,
        widths: Vec<usize>,
    }

    impl Fake {
        fn new(boxes: Vec<Quad>, readings: Vec<(&'static str, f32)>) -> Self {
            Self {
                boxes,
                readings,
                searches: 0,
                widths: Vec::new(),
            }
        }
    }

    impl Engines for Fake {
        fn find(&mut self, _: &Bgr) -> Result<Vec<Quad>> {
            self.searches += 1;
            Ok(self.boxes.clone())
        }

        fn recognize(&mut self, line: &Bgr) -> Result<(String, f32)> {
            let index = self.widths.len().min(self.readings.len() - 1);
            self.widths.push(line.width);
            let (text, score) = self.readings[index];
            Ok((text.to_string(), score))
        }
    }

    fn quad(left: f32, top: f32, right: f32, bottom: f32) -> Quad {
        [[left, top], [right, top], [right, bottom], [left, bottom]]
    }

    /// A dark picture with a 4 by 4 patch of `value` at `x`, `y`.
    fn with_patch(x: usize, y: usize, value: u8) -> Bgr {
        let mut image = Bgr::filled(500, 80, 0);
        for row in y..y + 4 {
            let start = (row * image.width + x) * 3;
            image.data[start..start + 12].fill(value);
        }
        image
    }

    /// Something left of the box at 100..300, as a dash the detector cut off.
    fn marked() -> Bgr {
        with_patch(92, 38, 255)
    }

    /// How often a sure line in that box is read on this picture.
    fn reads_of(image: &Bgr) -> usize {
        let fake = Fake::new(
            vec![quad(100.0, 20.0, 300.0, 60.0)],
            vec![("Go now.", 0.995)],
        );
        let mut reader = Reader::new(fake);
        reader.read(image, None).unwrap();
        reader.engines.widths.len()
    }

    #[test]
    fn a_lone_l_is_repaired_in_english_only() {
        struct Vietnamese(Fake);
        impl Engines for Vietnamese {
            fn find(&mut self, image: &Bgr) -> Result<Vec<Quad>> {
                self.0.find(image)
            }
            fn recognize(&mut self, line: &Bgr) -> Result<(String, f32)> {
                self.0.recognize(line)
            }
            fn language(&self) -> Language {
                Language::Vietnamese
            }
        }
        let fake = || {
            Fake::new(
                vec![quad(100.0, 20.0, 300.0, 60.0)],
                vec![("l know.", 0.995)],
            )
        };
        let image = Bgr::filled(500, 80, 0);
        let english = Reader::new(fake()).read(&image, None).unwrap();
        assert_eq!(english[0].text, "I know.");
        let other = Reader::new(Vietnamese(fake())).read(&image, None).unwrap();
        assert_eq!(other[0].text, "l know.");
    }

    #[test]
    fn a_line_with_nothing_beyond_its_ends_is_read_once() {
        assert_eq!(reads_of(&Bgr::filled(500, 80, 0)), 1);
        // Grain too faint to be writing.
        assert_eq!(reads_of(&with_patch(92, 38, 30)), 1);
    }

    #[test]
    fn a_mark_beyond_either_end_has_the_line_read_wider() {
        assert_eq!(reads_of(&marked()), 2);
        assert_eq!(reads_of(&with_patch(303, 38, 255)), 2);
    }

    #[test]
    fn the_wide_box_is_read_only_the_way_that_read_the_tight_one_best() {
        let fake = Fake::new(
            vec![quad(100.0, 20.0, 300.0, 60.0)],
            vec![("Go now.", 0.9), ("Go now.", 0.95)],
        );
        let mut reader = Reader::new(fake);
        reader.read(&marked(), None).unwrap();
        let widths = &reader.engines.widths;
        // The prepared tight line is 528 wide, the wide one 576; the second stretch scored
        // higher, so the wide line gets that one only.
        assert_eq!(*widths, [924, 660, 720]);
    }

    #[test]
    fn a_confident_line_is_not_stretched_a_second_way() {
        let fake = Fake::new(
            vec![quad(100.0, 20.0, 300.0, 60.0)],
            vec![("Go now.", 0.995)],
        );
        let mut reader = Reader::new(fake);
        reader.read(&marked(), None).unwrap();
        assert_eq!(reader.engines.widths.len(), 2);
    }

    #[test]
    fn a_line_is_repaired_and_reported_with_its_bounds() {
        let fake = Fake::new(
            vec![quad(100.4, 20.6, 300.2, 59.5)],
            vec![("Wait..", 0.995)],
        );
        let lines = Reader::new(fake)
            .read(&Bgr::filled(500, 80, 0), None)
            .unwrap();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Wait...");
        assert_eq!(lines[0].bounds, [100, 20, 301, 60]);
    }

    #[test]
    fn weak_and_tiny_readings_are_left_out() {
        for reading in [("Go now.", 0.79), ("- I", 0.999), ("", 0.0)] {
            let fake = Fake::new(vec![quad(100.0, 20.0, 300.0, 60.0)], vec![reading]);
            let lines = Reader::new(fake)
                .read(&Bgr::filled(500, 80, 0), None)
                .unwrap();
            assert!(lines.is_empty(), "{reading:?}");
        }
    }

    #[test]
    fn a_refused_box_is_not_read() {
        let fake = Fake::new(
            vec![quad(100.0, 20.0, 300.0, 60.0)],
            vec![("Go now.", 0.999)],
        );
        let mut reader = Reader::new(fake);
        let lines = reader
            .read(&Bgr::filled(500, 80, 0), Some(&|_| false))
            .unwrap();
        assert!(lines.is_empty() && reader.engines.widths.is_empty());
    }

    #[test]
    fn one_picture_looked_at_twice_is_searched_for_lines_once() {
        let mut reader = Reader::new(Fake::new(Vec::new(), vec![("", 0.0)]));
        let mut image = Bgr::filled(500, 80, 0);
        reader.read(&image, None).unwrap();
        reader.read(&image.clone(), None).unwrap();
        assert_eq!(reader.engines.searches, 1);
        image.data[0] = 255;
        reader.read(&image, None).unwrap();
        assert_eq!(reader.engines.searches, 2);
    }

    #[test]
    fn warming_up_runs_both_models_once() {
        let mut reader = Reader::new(Fake::new(Vec::new(), vec![("", 0.0)]));
        reader.warm_up().unwrap();
        assert_eq!(reader.engines.searches, 1);
        assert_eq!(reader.engines.widths.len(), STRETCHES.len());
    }
}
