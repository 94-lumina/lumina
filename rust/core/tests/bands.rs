//! The drawn subtitle bands of `tests/bands/`, read with the real models. Needs the OpenVINO
//! libraries on PATH: `cargo test --release --test bands -- --ignored`.

// Helpers outside the test functions may unwrap as well.
#![allow(clippy::unwrap_used)]

mod common;

use lumina_core::ocr::{engine::Models, reader::Reader};

use common::{picture, root};

const THREADS: usize = 4;

#[test]
#[ignore = "needs the models"]
fn reads_every_drawn_band_exactly() {
    let models = Models {
        detector: root().join("models/ch_PP-OCRv5_det_mobile.onnx"),
        recognizer: root().join("models/subtitle_rec_en.onnx"),
    };
    let mut reader = Reader::load(&models, THREADS).unwrap();
    let expected = [
        ("plain", "At our camp, beyond the marsh, the Quiet Vale."),
        (
            "pair_first",
            "Come to the Ashen Coast for the Iron Crown, hmm?",
        ),
        ("pair_second", "Oh, well... Wanderer, is it?"),
        (
            "long",
            "Without a map, without the warmth of fire, and without a word to the Old Keep...",
        ),
    ];
    let mut wrong = Vec::new();
    for (name, text) in expected {
        let image = picture(root().join(format!("tests/bands/{name}.png")));
        let read = reader.read(&image, None).unwrap();
        let read = read
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if read != text {
            wrong.push(format!("{name}: {read:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
