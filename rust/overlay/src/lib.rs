//! What lies over another program: the bubble and the subtitle.

mod drawing;
mod elevation;
mod fade;
pub mod geometry;
mod instance;
pub mod picture;
mod placement;
mod screen;
pub mod subtitle;
mod window;

pub use drawing::Drawing;
pub use elevation::{out_of_reach, reopen_as_administrator, wait_for_end};
pub use instance::claim;
pub use placement::{placement, put};
pub use screen::full_screen;
pub use window::{focus, Event, OverGame, Raised};

/// Asks overlay programs that hook into every process to leave this one alone: they look
/// for this symbol among the exports of the exe (rust/app/build.rs).
#[no_mangle]
#[allow(non_upper_case_globals)]
pub static RTSSHooksCompatibility: u32 = 0;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the window is gone")]
    NoWindow,
    #[error("making a window over the game: {0}")]
    Window(String),
}
