//! ONNX Runtime allows one environment per process: here it is, for every model run in it.

use std::sync::OnceLock;

pub use ort;
use ort::environment::Environment;

pub fn environment() -> Result<&'static Environment, String> {
    static ENVIRONMENT: OnceLock<Result<Environment, String>> = OnceLock::new();
    let built = ENVIRONMENT.get_or_init(|| {
        // The prebuilt library reports to Microsoft unless told not to.
        ort::init()
            .with_telemetry(false)
            .build()
            .map_err(|error| format!("no ONNX Runtime environment ({error})"))
    });
    built.as_ref().map_err(Clone::clone)
}
