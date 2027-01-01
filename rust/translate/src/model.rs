//! The encoder and the decoder, decoded greedily.

use std::path::Path;

use lumina_onnx::ort::{
    session::{Session, SessionInputValue},
    value::{DynValue, Tensor},
};

use crate::Result;

/// As `config.json` of the release says. The decoder starts with the id of the padding, which
/// is not in the vocabulary and is never chosen.
const START: u32 = 32_000;
const PADDING: usize = 32_000;
const END: u32 = 0;
const MAX_LENGTH: usize = 256;
const HEADS: usize = 10;
const HEAD_SIZE: usize = 64;

pub struct Model {
    encoder: Session,
    decoder: Session,
    /// The names of the decoder's cache inputs.
    cache: Vec<String>,
}

impl Model {
    pub fn load(encoder: &Path, decoder: &Path, threads: usize) -> Result<Self> {
        let environment = lumina_onnx::environment()?;
        let load = |path: &Path| -> Result<Session> {
            let mut builder = Session::builder(environment)
                .map_err(|error| error.to_string())?
                .with_intra_threads(threads)
                .map_err(|error| error.to_string())?
                .with_inter_threads(1)
                .map_err(|error| error.to_string())?;
            Ok(builder.commit_from_file(path)?)
        };
        let decoder = load(decoder)?;
        let cache = decoder
            .inputs()
            .iter()
            .map(|input| input.name().to_string())
            .filter(|name| name.starts_with("past_key_values."))
            .collect();
        Ok(Self {
            encoder: load(encoder)?,
            decoder,
            cache,
        })
    }

    /// The ids of the translation of these.
    pub fn generate(&mut self, ids: &[u32]) -> Result<Vec<u32>> {
        let length = ids.len();
        let given: Vec<i64> = ids.iter().map(|&id| i64::from(id)).collect();
        let mask = Tensor::from_array(([1, length], vec![1i64; length]))?.into_dyn();
        let input = Tensor::from_array(([1, length], given))?.into_dyn();
        let mut encoded = self.encoder.run(vec![
            ("input_ids", SessionInputValue::from(&input)),
            ("attention_mask", SessionInputValue::from(&mask)),
        ])?;
        let memory = encoded
            .remove("last_hidden_state")
            .ok_or("the encoder has no output")?;
        drop(encoded);

        let mut past: Vec<DynValue> = Vec::with_capacity(self.cache.len());
        for _ in &self.cache {
            let empty: Vec<f32> = Vec::new();
            past.push(Tensor::from_array(([1, HEADS, 0, HEAD_SIZE], empty))?.into_dyn());
        }
        let mut output = Vec::new();
        let mut token = START;
        for step in 0..MAX_LENGTH {
            let last = Tensor::from_array(([1, 1], vec![i64::from(token)]))?.into_dyn();
            // The merged decoder has two branches: without a cache, and with one.
            let cached = Tensor::from_array(([1], vec![step > 0]))?.into_dyn();
            let mut inputs: Vec<(&str, SessionInputValue)> = vec![
                ("use_cache_branch", SessionInputValue::from(&cached)),
                ("input_ids", SessionInputValue::from(&last)),
                ("encoder_attention_mask", SessionInputValue::from(&mask)),
                ("encoder_hidden_states", SessionInputValue::from(&memory)),
            ];
            for (name, value) in self.cache.iter().zip(&past) {
                inputs.push((name, SessionInputValue::from(value)));
            }
            let mut result = self.decoder.run(inputs)?;
            let logits = result.remove("logits").ok_or("the decoder has no logits")?;
            let (_, scores) = logits.try_extract_tensor::<f32>()?;
            let mut best = (f32::NEG_INFINITY, END);
            for (id, &score) in scores.iter().enumerate() {
                if score > best.0 && id != PADDING {
                    best = (score, id as u32);
                }
            }
            token = best.1;
            if token == END {
                break;
            }
            output.push(token);
            for (name, value) in self.cache.iter().zip(&mut past) {
                // What is kept of the encoder's side comes out of the first step only.
                if step > 0 && name.contains(".encoder.") {
                    continue;
                }
                let present = name.replace("past_key_values", "present");
                *value = result
                    .remove(&present)
                    .ok_or_else(|| format!("the decoder has no output {present}"))?;
            }
        }
        Ok(output)
    }
}
