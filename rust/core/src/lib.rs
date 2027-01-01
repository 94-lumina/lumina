//! Reads subtitles from pictures. No Windows API, no window and no screen in here.

pub mod image;
pub mod language;
pub mod names;
pub mod ocr;
pub mod profiles;
pub mod reading;
pub mod regions;
pub mod sentences;

/// Why reading failed.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("inference engine: {0}")]
    Engine(String),
    #[error("profiles file {0}: {1}")]
    Profiles(String, String),
    #[error("a profile needs a name other than the default one")]
    ProfileName,
    #[error("at most {max} scan areas", max = regions::MAX_AREAS)]
    TooManyAreas,
    #[error("model file {0}: {1}")]
    Model(String, String),
}

pub type Result<T> = std::result::Result<T, Error>;
