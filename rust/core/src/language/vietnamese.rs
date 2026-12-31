//! What Vietnamese does its own way. It has no repairs and no word list of its own, and
//! its marks are part of its words, so none is dropped.

use super::Rules;

pub(super) struct Vietnamese;

impl Rules for Vietnamese {
    fn code(&self) -> &'static str {
        "vi"
    }

    /// No model made for English has this letter.
    fn marker(&self) -> Option<&'static str> {
        Some("\u{1ec7}")
    }
}
