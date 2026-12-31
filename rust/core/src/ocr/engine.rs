//! The two models on OpenVINO.

use crate::language::Language;
use std::path::{Path, PathBuf};

use openvino::{
    CompiledModel, Core, DeviceType, ElementType, InferRequest, RwPropertyKey, Shape, Tensor,
};

use super::{detect, reader::Engines, recognize, Quad};
use crate::{image::Bgr, Error, Result};

/// Where the two ONNX models are.
pub struct Models {
    pub detector: PathBuf,
    pub recognizer: PathBuf,
}

pub struct OpenVino {
    detector: Session,
    recognizer: Session,
    characters: Vec<String>,
}

impl OpenVino {
    /// Needs the OpenVINO libraries on the library search path.
    pub fn load(models: &Models, threads: usize) -> Result<Self> {
        let bytes = std::fs::read(&models.recognizer)
            .map_err(|error| model_error(&models.recognizer, error))?;
        let characters = recognize::characters(&bytes)
            .ok_or_else(|| model_error(&models.recognizer, "it has no character list"))?;
        Ok(Self {
            detector: Session::load(&models.detector, threads)?,
            recognizer: Session::load(&models.recognizer, threads)?,
            characters,
        })
    }
}

impl Engines for OpenVino {
    fn language(&self) -> Language {
        Language::of_characters(&self.characters)
    }

    fn find(&mut self, image: &Bgr) -> Result<Vec<Quad>> {
        let Some(input) = detect::prepare(image) else {
            return Ok(Vec::new());
        };
        let map = self.detector.infer(input.shape, &input.data)?;
        Ok(detect::find(&map, &input))
    }

    fn recognize(&mut self, line: &Bgr) -> Result<(String, f32)> {
        let (shape, data) = recognize::model_input(line);
        let probabilities = self.recognizer.infer(shape, &data)?;
        Ok(recognize::decode(&probabilities, &self.characters))
    }
}

fn engine_error(error: impl std::fmt::Display) -> Error {
    Error::Engine(error.to_string())
}

fn model_error(path: &Path, reason: impl std::fmt::Display) -> Error {
    Error::Model(path.display().to_string(), reason.to_string())
}

/// A compiled model with one inference request.
struct Session {
    request: InferRequest,
    _model: CompiledModel,
}

impl Session {
    fn load(model: &Path, threads: usize) -> Result<Self> {
        let mut core = Core::new().map_err(engine_error)?;
        let threads = threads.to_string();
        for (key, value) in [
            (RwPropertyKey::InferenceNumThreads, threads.as_str()),
            (RwPropertyKey::HintEnableCpuPinning, "NO"),
            (RwPropertyKey::HintInferencePrecision, "f32"),
            (
                RwPropertyKey::Other("CPU_RUNTIME_CACHE_CAPACITY".into()),
                "16",
            ),
        ] {
            core.set_property(&DeviceType::CPU, &key, value)
                .map_err(engine_error)?;
        }
        let path = model
            .to_str()
            .ok_or_else(|| model_error(model, "its path is not UTF-8"))?;
        let read = core
            .read_model_from_file(path, "")
            .map_err(|error| model_error(model, error))?;
        let compiled = core
            .compile_model(&read, DeviceType::CPU)
            .map_err(engine_error)?;
        let request = compiled.create_infer_request().map_err(engine_error)?;
        Ok(Self {
            request,
            _model: compiled,
        })
    }

    /// The values of the first output.
    fn infer(&mut self, shape: [usize; 4], data: &[f32]) -> Result<Vec<f32>> {
        let dimensions: Vec<i64> = shape.iter().map(|&d| d as i64).collect();
        let shape = Shape::new(&dimensions).map_err(engine_error)?;
        let mut input = Tensor::new(ElementType::F32, &shape).map_err(engine_error)?;
        input
            .get_data_mut::<f32>()
            .map_err(engine_error)?
            .copy_from_slice(data);
        self.request
            .set_input_tensor(&input)
            .map_err(engine_error)?;
        self.request.infer().map_err(engine_error)?;
        let output = self.request.get_output_tensor().map_err(engine_error)?;
        Ok(output.get_data::<f32>().map_err(engine_error)?.to_vec())
    }
}
