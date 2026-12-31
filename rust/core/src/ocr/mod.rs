//! Finding and reading lines of text.

pub mod boxes;
pub mod detect;
pub mod engine;
mod geometry;
pub mod reader;
pub mod recognize;
pub mod renewing;
pub mod text;

/// The language of the text, which the recognizer's characters tell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Vietnamese,
}

/// The corners of a box, clockwise from the top left.
pub type Quad = [[f32; 2]; 4];
