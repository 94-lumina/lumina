//! Vietnamese text to speech: ViVut in Rust, brought over from the owner's spike.
//!
//! The text frontend and the streaming loop are ported from ViVut 1.0 (Apache 2.0), see NOTICE.

mod engine;
mod frontend;
pub mod queue;
pub mod spoken;
pub mod stretch;

pub use engine::{Engine, SAMPLE_RATE};
pub use frontend::{Frontend, Part};
pub use lumina_onnx::ort;
pub use spoken::{spoken, without_fillers};

use std::error::Error;
use std::path::{Path, PathBuf};

use ort::environment::Environment;

/// The voices in the assets: men and women of the South and the North.
pub const VOICES: [&str; 4] = ["vm_adam", "vf_mai_anh", "vm_duc_tri", "vf_kim_thanh"];

/// The speed each voice is made at unless another is chosen: they do not talk equally fast.
pub fn usual_speed(voice: &str) -> f32 {
    match voice {
        "vf_kim_thanh" => 1.4,
        "vm_duc_tri" => 1.3,
        _ => 1.2,
    }
}

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Text in, audio out. Loading takes a while, so load it once and keep it.
pub struct Tts {
    assets: PathBuf,
    frontend: Frontend,
    engine: Engine,
}

impl Tts {
    pub fn load(assets: &Path, voice: &str) -> Result<Self> {
        Self::load_in(engine::environment()?, assets, voice)
    }

    /// For an application that uses `ort` itself: a process has only one environment, so hand it over.
    pub fn load_in(environment: &Environment, assets: &Path, voice: &str) -> Result<Self> {
        let model = assets.join("model.onnx");
        Ok(Self {
            assets: assets.to_path_buf(),
            frontend: Frontend::load(assets)?,
            engine: Engine::new(environment, &model, &voice_file(assets, voice), voice, 1)?,
        })
    }

    pub fn set_voice(&mut self, voice: &str) -> Result<()> {
        self.engine
            .set_voice(&voice_file(&self.assets, voice), voice)
    }

    /// Mono audio at `SAMPLE_RATE`; empty when there is nothing to read. `speed` is 0.5 to 2.0.
    pub fn synthesize(&mut self, text: &str, speed: f32) -> Result<Vec<f32>> {
        if !(0.5..=2.0).contains(&speed) {
            return Err(format!("speed must be between 0.5 and 2.0, not {speed}").into());
        }
        let parts = self.frontend.parts(text, self.engine.voice_name());
        self.engine.synthesize(&parts, speed)
    }
}

fn voice_file(assets: &Path, voice: &str) -> PathBuf {
    assets.join(format!("{voice}.bin"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_voice_has_the_speed_the_owner_chose_for_it() {
        let speeds = VOICES.map(|voice| (voice, usual_speed(voice)));
        assert_eq!(
            speeds,
            [
                ("vm_adam", 1.2),
                ("vf_mai_anh", 1.2),
                ("vm_duc_tri", 1.3),
                ("vf_kim_thanh", 1.4)
            ]
        );
    }
}
