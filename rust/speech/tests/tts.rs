//! The public API, run against the real model.

use std::path::Path;

use lumina_speech::{SAMPLE_RATE, Tts};

fn assets() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/speech")
}

#[test]
#[ignore = "needs the voice in models/speech"]
fn a_second_instance_can_be_loaded() {
    let _first = Tts::load(&assets(), "vm_adam").unwrap();
    let mut second = Tts::load(&assets(), "vf_mai_anh").unwrap();
    assert!(!second.synthesize("Xin chào.", 1.0).unwrap().is_empty());
}

#[test]
#[ignore = "needs the voice in models/speech"]
fn can_be_moved_to_another_thread() {
    fn assert_send<T: Send>() {}
    assert_send::<Tts>();
}

#[test]
#[ignore = "needs the voice in models/speech"]
fn unreadable_text_gives_no_audio() {
    let mut tts = Tts::load(&assets(), "vm_adam").unwrap();
    for text in ["", "   ", "...", "♪ ♪"] {
        assert!(tts.synthesize(text, 1.0).unwrap().is_empty(), "{text:?}");
    }
}

#[test]
#[ignore = "needs the voice in models/speech"]
fn faster_speech_is_shorter() {
    let mut tts = Tts::load(&assets(), "vm_adam").unwrap();
    let text = "Anh đi đâu đấy? Đợi em với!";
    let normal = tts.synthesize(text, 1.0).unwrap().len();
    let fast = tts.synthesize(text, 1.5).unwrap().len();
    assert!(normal > SAMPLE_RATE as usize);
    assert!(fast < normal * 8 / 10, "{fast} vs {normal}");
    assert!(tts.synthesize(text, 3.0).is_err());
}

#[test]
#[ignore = "needs the voice in models/speech"]
fn an_unknown_voice_names_the_ones_that_exist() {
    let error = Tts::load(&assets(), "nobody").err().unwrap().to_string();
    assert!(error.contains("vm_adam"), "{error}");
    let mut tts = Tts::load(&assets(), "vm_adam").unwrap();
    assert!(tts.set_voice("nobody").is_err());
}

#[test]
#[ignore = "needs the voice in models/speech"]
fn reading_rules_work_on_other_threads() {
    let mut tts = Tts::load(&assets(), "vm_adam").unwrap();
    // A score, a price and an address are only read right when the rules run.
    let text = "Tỷ số là 2-1, giá 1,5tr/tháng, hẹn 7h30 T2 tại Q.1. ".repeat(40);
    let here = tts.synthesize(&text, 1.0).unwrap().len();
    // Threads spawned by the standard library have a smaller stack than the main thread.
    let there = std::thread::spawn(move || tts.synthesize(&text, 1.0).unwrap().len())
        .join()
        .unwrap();
    assert_eq!(here, there);
}

#[test]
#[ignore = "needs the voice in models/speech"]
fn dictionary_holds_only_vietnamese_and_english() {
    use sea_g2p_rs::core::dict::{PhonemeDict, SECTION_ID, SECTION_TH, SECTION_TH_FREQ};

    let dictionary = PhonemeDict::new(assets().join("sea_g2p.bin").to_str().unwrap()).unwrap();
    for section in [SECTION_TH, SECTION_TH_FREQ, SECTION_ID] {
        assert!(
            dictionary.section_keys(section).is_empty(),
            "section {section} is still there"
        );
    }
    assert!(dictionary.lookup_merged("xin").is_some());
    assert!(dictionary.lookup_common("do").is_some());
}
