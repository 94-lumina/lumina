//! The Rust frontend must give the same parts as ViVut's Python one (without its own rules).

use std::path::Path;

use lumina_speech::{Frontend, Part};
use serde::Deserialize;

#[derive(Deserialize)]
struct Case {
    text: String,
    voice: String,
    parts: Vec<Part>,
}

#[test]
#[ignore = "needs the voice in models/speech"]
fn matches_python_frontend() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let name = std::env::var("FIXTURES").unwrap_or_else(|_| "golden.json".into());
    let fixtures = std::fs::read_to_string(root.join("tests/fixtures").join(name)).unwrap();
    let cases: Vec<Case> = serde_json::from_str(&fixtures).unwrap();
    let frontend = Frontend::load(&root.join("../../models/speech")).unwrap();

    let mut failures = Vec::new();
    for case in &cases {
        let parts = frontend.parts(&case.text, &case.voice);
        if parts != case.parts {
            failures.push(format!(
                "{} {:?}\n  expected {:?}\n  actual   {:?}",
                case.voice, case.text, case.parts, parts
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        cases.len(),
        failures
            .iter()
            .take(8)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
