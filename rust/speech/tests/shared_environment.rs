//! An application that uses `ort` itself owns the only environment of the process.
//! This is its own test binary because of that.

use std::path::Path;

use lumina_speech::{Tts, ort};

#[test]
#[ignore = "needs the voice in models/speech"]
fn loads_into_the_environment_of_the_application() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/speech");
    let environment = ort::init().build().unwrap();

    let error = Tts::load(&assets, "vm_adam").err().unwrap().to_string();
    assert!(error.contains("load_in"), "{error}");

    let mut tts = Tts::load_in(&environment, &assets, "vm_adam").unwrap();
    assert!(!tts.synthesize("Xin chào.", 1.0).unwrap().is_empty());
}
