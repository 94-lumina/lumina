use std::{cell::Cell, rc::Rc};

use super::*;
use crate::{
    image::Bgr,
    language::Language,
    ocr::{reader::Line, Quad},
    Error,
};

type Now = Rc<Cell<f64>>;

struct Fake(Now);

impl Clock for Fake {
    fn now(&mut self) -> f64 {
        self.0.get()
    }

    fn sleep(&mut self, seconds: f64) {
        self.0.set(self.0.get() + seconds);
    }
}

struct Source<F>(F);

impl<F: FnMut() -> Option<Bgr>> FrameSource for Source<F> {
    fn frame(&mut self) -> Option<Bgr> {
        (self.0)()
    }
}

/// A reader made of a function from the picture to its lines.
struct Reads<F>(F);

impl<F: FnMut(&Bgr) -> Result<Vec<Line>>> TextReader for Reads<F> {
    fn read(&mut self, image: &Bgr, _: Option<&dyn Fn(&Quad) -> bool>) -> Result<Vec<Line>> {
        (self.0)(image)
    }
}

/// A reader of Vietnamese that loses the marks in every other reading.
struct Vietnamese(usize);

impl TextReader for Vietnamese {
    fn read(&mut self, _: &Bgr, _: Option<&dyn Fn(&Quad) -> bool>) -> Result<Vec<Line>> {
        self.0 += 1;
        let text = if self.0.is_multiple_of(2) {
            "Anh noi cho em nghe chuyen do"
        } else {
            "Anh n\u{f3}i cho em nghe chuyen do"
        };
        Ok(line(text, [0, 0, 10, 10]))
    }

    fn language(&self) -> Language {
        Language::Vietnamese
    }
}

fn line(text: impl Into<String>, bounds: [usize; 4]) -> Vec<Line> {
    vec![Line {
        text: text.into(),
        score: 0.99,
        bounds,
    }]
}

/// Reads the grey level at the top left as the text.
fn naming(image: &Bgr) -> Result<Vec<Line>> {
    Ok(line(
        format!("Subtitle of area {}.", image.data[0]),
        [0, 0, 10, 10],
    ))
}

/// (area, kind, text) of every report.
type Reports = Vec<(usize, Kind, String)>;

/// Runs for `seconds` at 8 pictures a second.
fn watch(
    now: &Now,
    source: &mut dyn FrameSource,
    reader: &mut dyn TextReader,
    areas: impl Fn(f64) -> Vec<Option<Region>>,
    seconds: f64,
) -> (Result<()>, Reports) {
    let mut reports = Vec::new();
    let mut control = |moment: f64| Control {
        running: moment < seconds,
        areas: areas(moment),
        once: None,
    };
    let mut report = |event: Event| {
        if let Event::Subtitle { kind, area, record } = event {
            let text = record.final_text.unwrap_or(record.shown_text);
            reports.push((area, kind, text));
        }
    };
    let outcome = run(
        source,
        reader,
        &mut Fake(now.clone()),
        8.0,
        &mut control,
        &mut report,
    );
    (outcome, reports)
}

/// Grey 1 on the left half, grey 2 on the right.
fn halves() -> Bgr {
    let mut picture = Bgr::filled(400, 60, 1);
    for row in picture.data.as_chunks_mut::<{ 400 * 3 }>().0 {
        row[200 * 3..].fill(2);
    }
    picture
}

const LEFT: Region = [0.0, 0.0, 0.5, 1.0];
const RIGHT: Region = [0.5, 0.0, 0.5, 1.0];

#[test]
fn two_areas_are_read_and_reported_apart_from_one_picture() {
    let now = Now::default();
    let mut taken = 0;
    let mut source = Source(|| {
        taken += 1;
        Some(halves())
    });
    let areas = |_| vec![Some(LEFT), Some(RIGHT)];
    let (outcome, reports) = watch(&now, &mut source, &mut Reads(naming), areas, 2.0);
    outcome.unwrap();
    assert_eq!(taken, 16, "one picture for both areas");
    assert_eq!(reports.len(), 4, "shown and recorded once for each area");
    assert!(reports.contains(&(0, Kind::Done, "Subtitle of area 1.".into())));
    assert!(reports.contains(&(1, Kind::Done, "Subtitle of area 2.".into())));
}

#[test]
fn an_area_that_is_switched_off_is_not_read() {
    let count = |areas: Vec<Option<Region>>| {
        let mut reads = 0;
        let mut reader = Reads(|image: &Bgr| {
            reads += 1;
            naming(image)
        });
        let mut source = Source(|| Some(halves()));
        let (_, reports) = watch(
            &Now::default(),
            &mut source,
            &mut reader,
            |_| areas.clone(),
            2.0,
        );
        assert!(reports.iter().all(|report| report.0 == 0));
        reads
    };
    assert!(count(vec![Some(LEFT), None]) > 0);
    assert_eq!(count(vec![None, None]), 0);
}

#[test]
fn switching_an_area_off_or_losing_the_picture_closes_the_subtitle() {
    let away = |moment: f64| (1.0..1.5).contains(&moment);
    for lost in [true, false] {
        let now = Now::default();
        let clock = now.clone();
        let mut source = Source(move || (!lost || !away(clock.get())).then(halves));
        let areas = |moment| vec![(lost || !away(moment)).then_some(LEFT), None];
        let (_, reports) = watch(&now, &mut source, &mut Reads(naming), areas, 2.5);
        let kinds: Vec<Kind> = reports.iter().map(|report| report.1).collect();
        assert_eq!(
            kinds,
            [Kind::New, Kind::Done].repeat(2),
            "lost picture: {lost}"
        );
    }
}

#[test]
fn a_picture_that_changes_size_is_read_on() {
    let now = Now::default();
    let clock = now.clone();
    let mut source = Source(move || {
        let width = if clock.get() < 1.0 { 400 } else { 640 };
        Some(Bgr::filled(width, width / 8, 7))
    });
    let areas = |_| vec![Some([0.0, 0.0, 1.0, 1.0]), None];
    let (outcome, reports) = watch(&now, &mut source, &mut Reads(naming), areas, 3.0);
    outcome.unwrap();
    assert_eq!(reports.len(), 2);
}

#[test]
fn a_reader_error_closes_the_subtitle_and_is_returned() {
    let now = Now::default();
    let clock = now.clone();
    let mut reader = Reads(move |image: &Bgr| {
        if clock.get() < 0.6 {
            naming(image)
        } else {
            Err(Error::Engine("gone".into()))
        }
    });
    // A picture that keeps changing, so that it is read again.
    let mut level = 0;
    let mut source = Source(move || {
        level ^= 1;
        let mut picture = Bgr::filled(960, 100, 0);
        for row in picture
            .data
            .as_chunks_mut::<{ 960 * 3 }>()
            .0
            .iter_mut()
            .skip(20)
            .take(40)
        {
            for stroke in row.as_chunks_mut::<{ 30 * 3 }>().0 {
                stroke[level * 15 * 3..(level * 15 + 5) * 3].fill(255);
            }
        }
        Some(picture)
    });
    let areas = |_| vec![Some([0.0, 0.0, 1.0, 1.0]), None];
    let (outcome, reports) = watch(&now, &mut source, &mut reader, areas, 4.0);
    assert!(matches!(outcome, Err(Error::Engine(_))));
    assert_eq!(
        reports.iter().map(|report| report.1).collect::<Vec<_>>(),
        [Kind::New, Kind::Done]
    );
}

#[test]
fn an_average_of_the_frames_of_one_subtitle_is_read_as_well() {
    let now = Now::default();
    let (clock, mut ticks) = (now.clone(), 0u8);
    let mut source = Source(move || {
        ticks += 1;
        let base = if clock.get() < 1.0 { 10 } else { 200 };
        Some(Bgr::filled(960, 100, base + 10 * (ticks % 2)))
    });
    let mut read = Vec::new();
    let at = now.clone();
    let mut reader = Reads(|image: &Bgr| {
        let level = image.data[0];
        read.push((at.get(), level));
        let text = if level < 100 {
            "First sentence on screen."
        } else {
            "Another line entirely now."
        };
        Ok(line(text, [0, 0, 0, 0]))
    });
    let areas = |_| vec![Some([0.0, 0.0, 1.0, 1.0]), None];
    watch(&now, &mut source, &mut reader, areas, 4.0).0.unwrap();
    let averaged: Vec<_> = read
        .iter()
        .filter(|(_, level)| ![10, 20, 200, 210].contains(level))
        .collect();
    assert!(averaged
        .iter()
        .any(|&&(at, level)| at < 1.0 && level > 10 && level < 20));
    assert!(averaged
        .iter()
        .any(|&&(at, level)| at > 1.2 && level > 200 && level < 210));
    // Frames of the first subtitle never end up in an average of the second.
    assert!(averaged
        .iter()
        .all(|&&(at, level)| at <= 1.2 || level >= 200));
}

/// A number that looks random but is the same every run.
fn noise(seed: u64) -> impl Iterator<Item = u8> {
    (0..).scan(
        seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1,
        |state, _: u32| {
            *state ^= *state << 13;
            *state ^= *state >> 7;
            *state ^= *state << 17;
            Some((*state >> 24) as u8)
        },
    )
}

/// Vertical strokes on a dark patch, starting at column `block`.
fn draw_block(picture: &mut Bgr, block: usize) {
    for y in 10..50 {
        picture.data[(y * 400 + 10) * 3..(y * 400 + 210) * 3].fill(40);
    }
    for x in (block..block + 120).step_by(10) {
        for y in 20..40 {
            picture.data[(y * 400 + x) * 3..(y * 400 + x + 4) * 3].fill(255);
        }
    }
}

/// Grain that changes every frame, under the block.
fn scenery(number: u64, block: Option<usize>) -> Bgr {
    let data = noise(number).take(400 * 60 * 3).collect();
    let mut picture = Bgr {
        width: 400,
        height: 60,
        data,
    };
    for y in 10..50 {
        picture.data[(y * 400 + 10) * 3..(y * 400 + 210) * 3].fill(40);
    }
    if let Some(block) = block {
        draw_block(&mut picture, block);
    }
    picture
}

/// Bright specks sliding sideways, under the block.
fn moving_dots(number: u64, block: Option<usize>) -> Bgr {
    let specks: Vec<u8> = noise(0)
        .take(400 * 60)
        .map(|value| if value < 10 { 255 } else { 0 })
        .collect();
    let shift = number as usize * 7;
    let data = (0..400 * 60)
        .flat_map(|at| [specks[at - at % 400 + (at % 400 + 400 - shift % 400) % 400]; 3])
        .collect();
    let mut picture = Bgr {
        width: 400,
        height: 60,
        data,
    };
    if let Some(block) = block {
        draw_block(&mut picture, block);
    }
    picture
}

/// When the reader, which sees a line where the strokes are, was called.
fn read_times(
    frame: fn(u64, Option<usize>) -> Bgr,
    block_at: fn(f64) -> Option<usize>,
    seconds: f64,
) -> Vec<f64> {
    let now = Now::default();
    let (clock, mut number) = (now.clone(), 0);
    let mut source = Source(move || {
        number += 1;
        Some(frame(number, block_at(clock.get())))
    });
    let mut times = Vec::new();
    let at = now.clone();
    let mut reader = Reads(|image: &Bgr| {
        times.push(at.get());
        let bright = (20..40)
            .flat_map(|y| (20..200).map(move |x| (y * 400 + x) * 3))
            .filter(|&pixel| image.data[pixel] == 255)
            .count();
        Ok(if bright > 500 {
            line("Still the same line.", [10, 10, 210, 50])
        } else {
            Vec::new()
        })
    });
    let areas = |_| vec![Some([0.0, 0.0, 1.0, 1.0]), None];
    watch(&now, &mut source, &mut reader, areas, seconds)
        .0
        .unwrap();
    times
}

#[test]
fn a_settled_subtitle_is_seldom_read_again_while_scenery_moves() {
    let times = read_times(scenery, |_| Some(30), 6.0);
    assert!(
        times.iter().filter(|&&at| at > 1.0).count() <= 4,
        "{times:?}"
    );
}

#[test]
fn text_that_changes_in_place_is_read_at_once() {
    let times = read_times(scenery, |now| Some(if now < 3.0 { 30 } else { 75 }), 4.0);
    assert!(
        times.iter().any(|&at| (3.0..=3.2).contains(&at)),
        "{times:?}"
    );
}

#[test]
fn without_text_moving_scenery_is_read_a_few_times_a_second() {
    let times = read_times(scenery, |_| None, 5.0);
    assert!((8..=21).contains(&times.len()), "{times:?}");
}

#[test]
fn scenery_sliding_past_is_not_taken_for_new_text() {
    let times = read_times(moving_dots, |_| None, 5.0);
    assert!(times.len() <= 12, "{times:?}");
}

#[test]
fn text_appearing_over_moving_scenery_is_read_at_once() {
    let times = read_times(moving_dots, |now| (now >= 3.1).then_some(30), 4.0);
    assert!(
        times.iter().any(|&at| (3.1..=3.4).contains(&at)),
        "{times:?}"
    );
}

#[test]
fn an_overlapping_area_watches_its_own_part_and_keeps_its_own_lines() {
    let regions = [
        Some([0.0, 0.0, 200.0, 60.0]),
        Some([150.0, 2.0, 250.0, 58.0]),
    ];
    let view = view(0, &regions, (400, 60)).unwrap();
    assert_eq!(view.rect, [0, 0, 400, 60]);
    let mut reads = Vec::new();
    let mut reader = Keeping(&mut reads);
    let mut area = Area::default();
    for number in 0..24 {
        let mut picture = Bgr::filled(400, 60, 0);
        // Strokes keep changing outside the area itself, which must not make it read.
        let left = 220 + number as usize * 37 % 150;
        for y in 20..40 {
            picture.data[(y * 400 + left) * 3..(y * 400 + left + 10) * 3].fill(255);
        }
        let moment = f64::from(number) / 8.0;
        area.look(&picture, &view, moment, &mut reader, &mut || moment)
            .unwrap();
    }
    assert!(!reads.is_empty() && reads.len() <= 8, "{}", reads.len());
    assert!(!reads.is_empty() && reads.len() < 8, "{}", reads.len());
    assert!(
        reads.iter().all(|&kept| kept),
        "lines are filtered by the area's own rule"
    );
}

/// Records whether each read came with a rule for which lines to keep.
struct Keeping<'a>(&'a mut Vec<bool>);

impl TextReader for Keeping<'_> {
    fn read(&mut self, _: &Bgr, keep: Option<&dyn Fn(&Quad) -> bool>) -> Result<Vec<Line>> {
        self.0.push(keep.is_some());
        Ok(line("Its own line.", [0, 0, 10, 10]))
    }
}

/// Grey 1 to 5 in five columns.
fn columns() -> Bgr {
    let mut picture = Bgr::filled(500, 60, 1);
    for row in picture.data.as_chunks_mut::<{ 500 * 3 }>().0 {
        for (index, pixel) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            pixel.fill((index / 100 + 1) as u8);
        }
    }
    picture
}

fn column(index: usize) -> Option<Region> {
    Some([index as f64 / 5.0, 0.0, 0.2, 1.0])
}

#[test]
fn five_areas_are_read_and_reported_by_their_own_numbers() {
    let mut source = Source(|| Some(columns()));
    let areas = |_| (0..MAX_AREAS).map(column).collect();
    let (outcome, reports) = watch(&Now::default(), &mut source, &mut Reads(naming), areas, 2.0);
    outcome.unwrap();
    for area in 0..MAX_AREAS {
        let text = format!("Subtitle of area {}.", area + 1);
        assert!(reports.contains(&(area, Kind::Done, text)), "{reports:?}");
    }
}

#[test]
fn a_sixth_area_is_refused() {
    let mut source = Source(|| Some(columns()));
    let areas = |_| vec![column(0); MAX_AREAS + 1];
    let (outcome, reports) = watch(&Now::default(), &mut source, &mut Reads(naming), areas, 2.0);
    assert!(matches!(outcome, Err(Error::TooManyAreas)));
    assert!(reports.is_empty());
}

#[test]
fn an_area_dropped_from_the_list_closes_its_subtitle() {
    let mut source = Source(|| Some(columns()));
    let areas = |moment: f64| {
        let count = if moment < 1.0 { 2 } else { 1 };
        (0..count).map(column).collect()
    };
    let (_, reports) = watch(&Now::default(), &mut source, &mut Reads(naming), areas, 2.0);
    assert!(reports.contains(&(1, Kind::Done, "Subtitle of area 2.".into())));
}

/// The one-off results of a run of two seconds asking once, at one second.
fn ask_once(
    source: &mut dyn FrameSource,
    region: Region,
    reader: &mut dyn TextReader,
) -> (Vec<Vec<Line>>, usize) {
    let (mut answers, mut subtitles, mut asked) = (Vec::new(), 0, false);
    let mut control = |moment: f64| {
        let ask = moment >= 1.0 && !asked;
        asked |= ask;
        Control {
            running: moment < 2.0,
            areas: vec![column(0)],
            once: ask.then_some(region),
        }
    };
    let mut report = |event: Event| match event {
        Event::Once { lines } => answers.push(lines),
        Event::Subtitle { .. } => subtitles += 1,
    };
    let mut clock = Fake(Now::default());
    run(source, reader, &mut clock, 8.0, &mut control, &mut report).unwrap();
    (answers, subtitles)
}

#[test]
fn a_one_off_region_is_read_once_and_leaves_the_areas_alone() {
    let mut source = Source(|| Some(columns()));
    let (answers, subtitles) = ask_once(&mut source, column(3).unwrap(), &mut Reads(naming));
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0][0].text, "Subtitle of area 4.");
    assert_eq!(
        subtitles, 2,
        "the area is shown and recorded once, as without the request"
    );
}

#[test]
fn a_one_off_region_without_pixels_or_picture_answers_nothing() {
    let outside = [2.0, 2.0, 10.0, 10.0];
    let mut source = Source(|| Some(Bgr::filled(1, 1, 1)));
    let (answers, _) = ask_once(&mut source, outside, &mut Reads(naming));
    assert_eq!(answers, [Vec::<Line>::new()]);
    let mut source = Source(|| None);
    let (answers, _) = ask_once(&mut source, column(0).unwrap(), &mut Reads(naming));
    assert_eq!(answers, [Vec::<Line>::new()]);
}

#[test]
fn the_rules_follow_the_language_of_the_reader() {
    let mut source = Source(|| Some(halves()));
    let areas = |_| vec![Some(LEFT), None];
    let (_, reports) = watch(&Now::default(), &mut source, &mut Vietnamese(0), areas, 2.0);
    assert!(reports.contains(&(0, Kind::Done, "Anh n\u{f3}i cho em nghe chuyen do".into())));
}
