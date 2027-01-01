//! English subtitles into Vietnamese, with the model of lumina-en2vi in ONNX Runtime.
//!
//! The text is prepared as that repository's `standalone.py` does it: the model was trained on
//! text prepared so, and reads badly given anything else.

mod model;
mod names;
mod prepare;
mod tokenizer;

use std::error::Error;
use std::path::Path;

pub use names::{names_in, occurrences};
pub use prepare::without_sounds;

/// The speaking styles the model knows, the usual one first.
pub const STYLES: [&str; 7] = [
    "neutral",
    "casual",
    "formal",
    "rough",
    "epic",
    "older_male",
    "younger_to_male",
];

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Loading takes a while, so load it once and keep it.
pub struct Translator {
    tokenizer: tokenizer::Tokenizer,
    model: model::Model,
}

impl Translator {
    pub fn load(folder: &Path, threads: usize) -> Result<Self> {
        let tokenizer = std::fs::read(folder.join("spm.model"))?;
        Ok(Self {
            tokenizer: tokenizer::Tokenizer::parse(&tokenizer)?,
            model: model::Model::load(
                &folder.join("encoder_model.onnx"),
                &folder.join("decoder_model_merged.onnx"),
                threads,
            )?,
        })
    }

    /// One line. `previous` holds the earlier English lines of the same scene, oldest first,
    /// of which the last two are used. `names` are kept as they are written.
    pub fn translate(
        &mut self,
        text: &str,
        style: &str,
        previous: &[String],
        names: &[String],
    ) -> Result<String> {
        let mut names = names;
        loop {
            let prepared = prepare::prepare(&self.tokenizer, text, style, previous, names)?;
            let Some(line) = prepared else {
                return Ok(text.to_string());
            };
            let output = self.model.generate(&line.ids)?;
            match line.finish(&self.tokenizer.decode(&output)) {
                Some(translation) => return Ok(translation),
                // Better a translated name than an untranslated line.
                None if !names.is_empty() => names = &[],
                // Better untranslated than broken markup.
                None => return Ok(text.to_string()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;

    /// The release's own cases: what the model is given must match exactly, and so does what
    /// it answers with the files and the version they name.
    #[test]
    #[ignore = "needs the translation model (fetch_models.py)"]
    fn the_release_cases_come_out_as_they_say() {
        let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../models/translation");
        let written = std::fs::read_to_string(folder.join("cases.json")).unwrap();
        let written: Value = serde_json::from_str(&written).unwrap();
        let mut translator = Translator::load(&folder, 1).unwrap();
        let cases = written["cases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for case in cases {
            let said = case["text"].as_str().unwrap();
            let style = case["style"].as_str().unwrap();
            let previous: Vec<String> = case["previous"]
                .as_array()
                .unwrap()
                .iter()
                .map(|line| line.as_str().unwrap().to_string())
                .collect();
            let prepared =
                prepare::prepare(&translator.tokenizer, said, style, &previous, &[]).unwrap();
            let ids = prepared.map(|line| line.ids);
            let wanted = case["input_ids"]
                .as_array()
                .map(|ids| ids.iter().map(|id| id.as_u64().unwrap() as u32).collect());
            assert_eq!(ids, wanted, "{said}");
            let output = translator.translate(said, style, &previous, &[]).unwrap();
            assert_eq!(output, case["output"].as_str().unwrap(), "{said}");
        }
    }
}
