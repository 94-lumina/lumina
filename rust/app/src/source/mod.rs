//! Where the subtitles come from. One source is read at a time.
//!
//! Today that is a game's window, read by OCR (`screen`); a feed of lines with their times is to
//! stand beside it (docs/architecture/sources.md).

pub mod display;
pub mod feed;
pub mod screen;

use crate::model::Listed;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Screen {
        window: Listed,
        /// The game has rights we lack, so its keys are hidden from us.
        out_of_reach: bool,
    },
}

impl Source {
    /// A window on the screen that hides nothing from us.
    #[cfg(test)]
    pub fn screen(window: Listed) -> Self {
        Self::Screen {
            window,
            out_of_reach: false,
        }
    }

    /// The window read, if the source is on the screen.
    pub fn window(&self) -> Option<&Listed> {
        match self {
            Self::Screen { window, .. } => Some(window),
        }
    }

    pub fn out_of_reach(&self) -> bool {
        match self {
            Self::Screen { out_of_reach, .. } => *out_of_reach,
        }
    }
}
