//! The subtitles so far, newest first. Kept here and not in a window, which may be closed.

use std::collections::HashSet;

use crate::entry::Entry;

/// Older rows are dropped, so that a long evening does not fill the memory.
pub const LIMIT: usize = 500;

#[derive(Default)]
pub struct History {
    entries: Vec<Entry>,
    /// Cleared away: the report that ends such a subtitle does not bring it back.
    cleared: HashSet<String>,
}

impl History {
    /// Adds a subtitle or updates its row; false if it was cleared away.
    pub fn report(&mut self, entry: &Entry) -> bool {
        if self.cleared.contains(&entry.key) {
            return false;
        }
        match self.entries.iter_mut().find(|old| old.key == entry.key) {
            Some(row) => *row = entry.clone(),
            None => {
                self.entries.insert(0, entry.clone());
                self.entries.truncate(LIMIT);
            }
        }
        true
    }

    pub fn clear(&mut self) {
        self.cleared
            .extend(self.entries.drain(..).map(|entry| entry.key));
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
}

#[cfg(test)]
mod tests {
    use lumina_core::reading::tracker::{Decided, Record};

    use super::*;
    use crate::entry::entry;

    fn subtitle(area: usize, text: &str) -> Entry {
        let record = Record {
            readings: Vec::new(),
            timings: Vec::new(),
            shown_text: text.into(),
            shown_ready: 0.0,
            decided: Decided::Agreed,
            final_text: None,
            at_show: 0,
            duration: None,
        };
        entry(area, 0.0, &record)
    }

    fn texts(history: &History) -> Vec<&str> {
        history.entries().iter().map(|e| e.text.as_str()).collect()
    }

    #[test]
    fn a_second_report_updates_the_row_and_the_newest_is_first() {
        let mut history = History::default();
        assert!(history.report(&subtitle(0, "One.")));
        assert!(history.report(&subtitle(1, "Two.")));
        assert!(history.report(&subtitle(0, "Fixed.")));
        assert_eq!(texts(&history), ["Two.", "Fixed."]);
    }

    #[test]
    fn a_cleared_subtitle_does_not_come_back() {
        let mut history = History::default();
        history.report(&subtitle(0, "One."));
        history.clear();
        assert!(!history.report(&subtitle(0, "One, ended.")));
        assert!(history.entries().is_empty());
        assert!(history.report(&subtitle(1, "Two.")));
    }

    #[test]
    fn only_so_many_are_kept() {
        let mut history = History::default();
        for area in 0..=LIMIT {
            history.report(&subtitle(area, &area.to_string()));
        }
        assert_eq!(history.entries().len(), LIMIT);
        assert_eq!(texts(&history)[0], LIMIT.to_string());
    }
}
