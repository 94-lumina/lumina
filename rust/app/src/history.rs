//! The subtitles so far, newest first. Kept here and not in a window, which may be closed.

use std::collections::HashSet;

use crate::entry::Entry;

/// Older rows are dropped, so that a long evening does not fill the memory.
pub const LIMIT: usize = 500;

/// What became of a translation that arrived.
#[derive(Debug, PartialEq, Eq)]
pub enum Arrived {
    /// The first of its subtitle.
    First,
    /// A subtitle translated before, after its text was put right.
    Again,
    /// Of a text the subtitle no longer has.
    Stale,
}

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
            Some(row) => {
                let translation = row.translation.take();
                *row = entry.clone();
                row.translation = translation;
            }
            None => {
                self.entries.insert(0, entry.clone());
                self.entries.truncate(LIMIT);
            }
        }
        true
    }

    /// Keeps the translation of `source` with the row of that key.
    pub fn translated(&mut self, key: &str, source: &str, translation: &str) -> Arrived {
        let Some(row) = self.entries.iter_mut().find(|row| row.key == key) else {
            return Arrived::First;
        };
        if row.text != source {
            return Arrived::Stale;
        }
        match row.translation.replace(translation.to_string()) {
            None => Arrived::First,
            Some(_) => Arrived::Again,
        }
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
    fn a_translation_stays_with_its_row_while_the_text_is_the_same() {
        let mut history = History::default();
        let shown = subtitle(0, "One.");
        history.report(&shown);
        let key = shown.key.as_str();
        assert_eq!(history.translated(key, "One.", "Một."), Arrived::First);
        // The report that ends it does not take the translation away.
        history.report(&shown);
        assert_eq!(history.entries()[0].translation.as_deref(), Some("Một."));
        assert_eq!(history.translated(key, "One.", "Một!"), Arrived::Again);
        // The translation of what was read before the text was put right is too late.
        assert_eq!(history.translated(key, "0ne.", "?"), Arrived::Stale);
        assert_eq!(history.entries()[0].translation.as_deref(), Some("Một!"));
        history.clear();
        assert_eq!(history.translated(key, "One.", "Một."), Arrived::First);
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
