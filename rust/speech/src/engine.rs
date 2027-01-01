//! The ViVut acoustic model in ONNX Runtime.

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use ort::environment::Environment;
use ort::session::{Session, builder::GraphOptimizationLevel};
use ort::value::{DynValue, Tensor, TensorElementType, ValueType};

use crate::{Part, Result};

pub const SAMPLE_RATE: u32 = 24_000;

const VOICE_SIZE: usize = 224;
/// Tokens committed per step when the whole text is wanted at once.
const CHUNK: usize = 96;
/// Tokens of context behind the committed ones, `LOOKAHEAD_TOKENS` in ViVut.
const LOOKAHEAD: usize = 25;
/// States that carry the waveform over from one part of a sentence to the next.
const VOCODER_STATES: [&str; 5] = [
    "stem_buf",
    "conv_buf",
    "phase_state",
    "ola_tail",
    "noise_pos",
];
const FIXED_INPUTS: [&str; 3] = ["phoneme_chunk", "voice_vec", "commit_len"];

type States = HashMap<String, DynValue>;

struct StateShape {
    name: String,
    shape: Vec<usize>,
    is_int: bool,
}

pub struct Engine {
    session: Session,
    state_shapes: Vec<StateShape>,
    voice: Vec<f32>,
    voice_name: String,
}

impl Engine {
    pub fn new(
        environment: &Environment,
        model: &Path,
        voice: &Path,
        voice_name: &str,
        threads: usize,
    ) -> Result<Self> {
        let bytes = std::fs::read(model)?;
        let packed = bytes.windows(12).any(|window| window == b"vivut.packed");
        let mut builder = Session::builder(environment)?
            .with_intra_threads(threads)?
            .with_inter_threads(1)?;
        if packed {
            builder = builder.with_optimization_level(GraphOptimizationLevel::Disable)?;
        }
        let session = builder.commit_from_memory(&bytes)?;

        let mut state_shapes = Vec::new();
        for input in session.inputs() {
            if FIXED_INPUTS.contains(&input.name()) {
                continue;
            }
            let ValueType::Tensor { ty, shape, .. } = input.dtype() else {
                return Err(format!("input {} is not a tensor", input.name()).into());
            };
            state_shapes.push(StateShape {
                name: input.name().to_string(),
                // Dynamic dimensions are reported as -1 and start with a length of one.
                shape: shape
                    .iter()
                    .map(|&d| if d < 0 { 1 } else { d as usize })
                    .collect(),
                is_int: *ty == TensorElementType::Int64,
            });
        }

        let voice = read_voice(voice)?;
        Ok(Self {
            session,
            state_shapes,
            voice,
            voice_name: voice_name.to_string(),
        })
    }

    pub fn voice_name(&self) -> &str {
        &self.voice_name
    }

    pub fn set_voice(&mut self, voice: &Path, voice_name: &str) -> Result<()> {
        self.voice = read_voice(voice)?;
        self.voice_name = voice_name.to_string();
        Ok(())
    }

    fn zero_states(&self) -> Result<States> {
        let mut states = States::new();
        for state in &self.state_shapes {
            let length: usize = state.shape.iter().product();
            let value = if state.is_int {
                Tensor::from_array((state.shape.clone(), vec![0i64; length]))?.into_dyn()
            } else {
                Tensor::from_array((state.shape.clone(), vec![0f32; length]))?.into_dyn()
            };
            states.insert(state.name.clone(), value);
        }
        Ok(states)
    }

    /// Audio of the first `commit` tokens of `window`; `states` is moved forward.
    fn step(
        &mut self,
        window: &[i64],
        commit: usize,
        speed: f32,
        states: &mut States,
    ) -> Result<Vec<f32>> {
        let mut inputs: Vec<(String, DynValue)> = vec![
            (
                "phoneme_chunk".into(),
                Tensor::from_array(([1, window.len()], window.to_vec()))?.into_dyn(),
            ),
            (
                "commit_len".into(),
                Tensor::from_array(([1], vec![commit as i64]))?.into_dyn(),
            ),
            (
                "voice_vec".into(),
                Tensor::from_array(([1, VOICE_SIZE], self.voice.clone()))?.into_dyn(),
            ),
        ];
        if speed != 1.0 {
            inputs.push((
                "speed".into(),
                Tensor::from_array(([1], vec![speed]))?.into_dyn(),
            ));
        }
        inputs.extend(states.drain());

        let mut outputs = self.session.run(inputs)?;
        for state in &self.state_shapes {
            let name = format!("new_{}", state.name);
            let value = outputs
                .remove(&name)
                .ok_or_else(|| format!("missing output {name}"))?;
            states.insert(state.name.clone(), value);
        }
        let (_, audio) = outputs[0].try_extract_tensor::<f32>()?;
        Ok(audio.to_vec())
    }

    pub fn synthesize(&mut self, parts: &[Part], speed: f32) -> Result<Vec<f32>> {
        let mut audio = Vec::new();
        let mut sound = States::new();
        for part in parts {
            let pause = (part.pause / f64::from(speed) * f64::from(SAMPLE_RATE)).round() as usize;
            audio.resize(audio.len() + pause, 0.0);

            let mut states = self.zero_states()?;
            let mut position = 0;
            while position < part.stop {
                let saying = position >= part.start;
                let commit = if saying {
                    CHUNK.min(part.stop - position)
                } else {
                    part.start
                };
                let end = part.ids.len().min(position + commit + LOOKAHEAD);
                let chunk = self.step(&part.ids[position..end], commit, speed, &mut states)?;
                if saying {
                    audio.extend(chunk);
                } else {
                    states.extend(sound.drain());
                }
                position += commit;
            }
            sound = states
                .into_iter()
                .filter(|(name, _)| VOCODER_STATES.contains(&name.as_str()))
                .collect();
        }
        Ok(audio)
    }
}

fn read_voice(path: &Path) -> Result<Vec<f32>> {
    let bytes = std::fs::read(path).map_err(|error| missing_voice(path, error))?;
    let voice: Vec<f32> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&b| f32::from_le_bytes(b))
        .collect();
    if voice.len() != VOICE_SIZE {
        return Err(format!(
            "voice file has {} values, expected {VOICE_SIZE}",
            voice.len()
        )
        .into());
    }
    Ok(voice)
}

/// ONNX Runtime allows one environment per process, shared by all engines.
pub(crate) fn environment() -> Result<&'static Environment> {
    static ENVIRONMENT: OnceLock<std::result::Result<Environment, String>> = OnceLock::new();
    let built = ENVIRONMENT.get_or_init(|| {
        // The prebuilt library reports to Microsoft unless told not to.
        ort::init().with_telemetry(false).build().map_err(|error| {
            format!("no ONNX Runtime environment ({error}); if the application has one, use Tts::load_in")
        })
    });
    built.as_ref().map_err(|error| error.clone().into())
}

fn missing_voice(path: &Path, error: std::io::Error) -> String {
    let mut voices: Vec<String> = path
        .parent()
        .and_then(|folder| std::fs::read_dir(folder).ok())
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| Some(name.strip_suffix(".bin")?.to_string()))
        .filter(|name| name.starts_with("vf_") || name.starts_with("vm_"))
        .collect();
    voices.sort();
    format!(
        "cannot read voice {}: {error}. Voices: {}",
        path.display(),
        voices.join(", ")
    )
}
