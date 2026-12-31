//! Finding and reading lines of text.

pub mod boxes;
pub mod detect;
pub mod engine;
mod geometry;
pub mod reader;
pub mod recognize;
pub mod renewing;
pub mod text;

/// The corners of a box, clockwise from the top left.
pub type Quad = [[f32; 2]; 4];
