//! The whole loop with the real models, on subtitle bands that follow each other. Needs the
//! OpenVINO libraries on PATH: `cargo test --release --test live -- --ignored`.

// Helpers outside the test functions may unwrap as well.
#![allow(clippy::unwrap_used)]

mod common;

use std::{cell::Cell, rc::Rc};

use lumina_core::{
    image::Bgr,
    ocr::{engine::Models, reader::Reader},
    reading::{
        mask::{same_mask, text_mask},
        runner::{run, Clock, Control, Event, FrameSource},
        tracker::Kind,
    },
};

use common::{picture, root};

struct Fake(Rc<Cell<f64>>);

impl Clock for Fake {
    fn now(&mut self) -> f64 {
        self.0.get()
    }

    fn sleep(&mut self, seconds: f64) {
        self.0.set(self.0.get() + seconds);
    }
}

/// (from second, picture)
struct Script(Vec<(f64, Bgr)>, Rc<Cell<f64>>);

impl FrameSource for Script {
    fn frame(&mut self) -> Option<Bgr> {
        let now = self.1.get();
        self.0
            .iter()
            .rev()
            .find(|(from, _)| *from <= now)
            .map(|(_, frame)| frame.clone())
    }
}

/// A drawn subtitle band of `tests/bands/`.
fn band(name: &str) -> Bgr {
    picture(root().join(format!("tests/bands/{name}.png")))
}

#[test]
#[ignore = "needs the models"]
fn each_subtitle_is_reported_as_it_appears() {
    let models = Models {
        detector: root().join("models/ch_PP-OCRv5_det_mobile.onnx"),
        recognizer: root().join("models/subtitle_rec_en.onnx"),
    };
    let mut reader = Reader::load(&models, 4).unwrap();
    let first = band("plain");
    let blank = Bgr::filled(first.width, first.height, 0);
    // The pair shares the background but not the text.
    let script = vec![
        (0.0, blank.clone()),
        (1.0, first),
        (3.0, band("pair_second")),
        (5.0, band("pair_first")),
        (7.0, blank),
    ];
    let now = Rc::new(Cell::new(0.0));
    let mut events = Vec::new();
    let at = now.clone();
    run(
        &mut Script(script, now.clone()),
        &mut reader,
        &mut Fake(now.clone()),
        10.0,
        &mut |moment| Control {
            running: moment < 8.0,
            areas: vec![Some([0.0, 0.0, 1.0, 1.0])],
            once: None,
        },
        &mut |event: Event| {
            if let Event::Subtitle { kind, record, .. } = event {
                let text = record.final_text.unwrap_or(record.shown_text);
                events.push((at.get(), kind, text));
            }
        },
    )
    .unwrap();

    let found: Vec<(Kind, &str)> = events
        .iter()
        .map(|(_, kind, text)| (*kind, text.as_str()))
        .collect();
    let texts = [
        "At our camp, beyond the marsh, the Quiet Vale.",
        "Oh, well... Wanderer, is it?",
        "Come to the Ashen Coast for the Iron Crown, hmm?",
    ];
    let expected: Vec<(Kind, &str)> = texts
        .iter()
        .flat_map(|&text| [(Kind::New, text), (Kind::Done, text)])
        .collect();
    assert_eq!(found, expected);
    // Shown within a few pictures of appearing.
    let shown = events.iter().filter(|event| event.1 == Kind::New);
    for (event, appeared) in shown.zip([1.0, 3.0, 5.0]) {
        assert!(
            event.0 >= appeared + 0.3 && event.0 <= appeared + 2.0,
            "{event:?}"
        );
    }
}

#[test]
#[ignore = "needs the bands drawn"]
fn the_text_mask_tells_subtitles_apart_on_the_same_background() {
    let (first, second) = (
        text_mask(&band("pair_second")),
        text_mask(&band("pair_first")),
    );
    assert!(same_mask(&first, &first));
    assert!(!same_mask(&first, &second));
}
