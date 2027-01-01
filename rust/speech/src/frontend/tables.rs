//! Constants and the pause network, exported from ViVut by `export_for_rust.py`.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use crate::Result;

#[derive(Deserialize)]
pub struct VoicePause {
    pub column: usize,
    /// Least score of an added pause; `None` if the voice adds none.
    pub limit: Option<f32>,
}

#[derive(Deserialize)]
pub struct Tables {
    pub bare_syllable: String,
    pub english_words: HashSet<String>,
    pub english_maybe: HashSet<String>,
    pub dotted: HashSet<String>,
    pub readings: HashMap<String, String>,
    pub digits: HashSet<String>,
    pub words: HashMap<String, usize>,
    pub voices: HashMap<String, VoicePause>,
    pub pairs: Vec<u8>,
    pub vectors: Vec<Vec<f32>>,
    pub mix: Vec<Vec<f32>>,
    pub bias: Vec<f32>,
    pub last: Vec<Vec<f32>>,
    pub next: Vec<Vec<f32>>,
    pub out: Vec<Vec<f32>>,
    pub out_bias: Vec<f32>,
}

impl Tables {
    /// Made from ViVut 1.0.1, so they go with the voice of that version.
    pub fn built_in() -> Result<Self> {
        Ok(serde_json::from_str(include_str!(
            "../../data/frontend.json"
        ))?)
    }
}
