//! Windows that can be read, and the pictures of one of them.

mod capture;
mod kept;
pub mod picture;
mod system;
mod windows_list;

pub use capture::{Capture, Viewer};
pub use system::{alert, local_time, processor_time};
pub use windows_list::{list, WindowInfo};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the window is gone")]
    NoWindow,
    #[error("listing windows: {0}")]
    List(String),
    #[error("capturing the window: {0}")]
    Capture(String),
}

pub type Result<T> = std::result::Result<T, Error>;
