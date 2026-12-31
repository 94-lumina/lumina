//! What differs between the languages that can be read. They are equals: what they share
//! lives in `ocr` and `reading`, what is one language's own in its module here.

mod english;
mod vietnamese;

use crate::ocr::text::fix_text;

/// A language that can be read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    English,
    Vietnamese,
}

/// What one language does its own way; by default, nothing.
trait Rules {
    /// The language's two-letter code, in the profiles file and in model names.
    fn code(&self) -> &'static str;

    /// A character that only a recognizer of this language has.
    fn marker(&self) -> Option<&'static str> {
        None
    }

    /// Repairs of a line, after those every language gets.
    fn repair(&self, text: String) -> String {
        text
    }

    /// The text to show, given the winner of the vote and how often each reading came.
    fn settle(&self, winner: &str, _counts: &[(&str, usize)]) -> String {
        winner.to_string()
    }
}

impl Language {
    pub const ALL: [Language; 2] = [Language::English, Language::Vietnamese];

    fn rules(self) -> &'static dyn Rules {
        match self {
            Language::English => &english::English,
            Language::Vietnamese => &vietnamese::Vietnamese,
        }
    }

    pub fn code(self) -> &'static str {
        self.rules().code()
    }

    pub fn from_code(code: &str) -> Option<Language> {
        Self::ALL
            .into_iter()
            .find(|language| language.code() == code)
    }

    /// The file name of the language's recognizer.
    pub fn recognizer_file(self) -> String {
        format!("subtitle_rec_{}.onnx", self.code())
    }

    /// What a model with these characters reads; English if no language claims them.
    pub fn of_characters(characters: &[String]) -> Language {
        Self::ALL
            .into_iter()
            .find(|language| {
                let marker = language.rules().marker();
                marker.is_some_and(|marker| characters.iter().any(|c| c == marker))
            })
            .unwrap_or_default()
    }

    /// A line of the recognizer, repaired.
    pub fn repair(self, heard: &str) -> String {
        self.rules().repair(fix_text(heard))
    }

    /// The text to show, given the winner of the vote and how often each reading came.
    pub fn settle(self, winner: &str, counts: &[(&str, usize)]) -> String {
        self.rules().settle(winner, counts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_a_code_and_a_recognizer_of_its_own() {
        let codes: Vec<_> = Language::ALL.map(Language::code).to_vec();
        assert_eq!(codes, ["en", "vi"]);
        for language in Language::ALL {
            assert_eq!(Language::from_code(language.code()), Some(language));
            assert_eq!(
                language.recognizer_file(),
                format!("subtitle_rec_{}.onnx", language.code())
            );
        }
        assert_eq!(Language::from_code("xx"), None);
    }

    #[test]
    fn only_a_vietnamese_model_has_a_letter_with_a_circumflex_and_a_dot() {
        let chars = |list: &[&str]| list.iter().map(|c| c.to_string()).collect::<Vec<_>>();
        let of = |list: &[&str]| Language::of_characters(&chars(list));
        assert_eq!(of(&["a", "\u{ea}", "\u{1ec7}"]), Language::Vietnamese);
        assert_eq!(of(&["a", "\u{ea}", "\u{e9}"]), Language::English);
    }

    #[test]
    fn a_lone_l_is_repaired_by_english_alone() {
        assert_eq!(
            Language::English.repair("l know.. McIntyre"),
            "I know... McIntyre"
        );
        assert_eq!(Language::Vietnamese.repair("l know.."), "l know...");
    }

    #[test]
    fn each_language_chooses_among_its_readings_by_its_own_rules() {
        let counts = [("a climbe", 3), ("a climbs", 2)];
        assert_eq!(Language::English.settle("a climbe", &counts), "a climbs");
        assert_eq!(Language::Vietnamese.settle("a climbe", &counts), "a climbe");
        let accented = [("caf\u{e9} now", 2), ("cafe now", 1)];
        assert_eq!(
            Language::English.settle("caf\u{e9} now", &accented),
            "cafe now"
        );
        assert_eq!(
            Language::Vietnamese.settle("caf\u{e9} now", &accented),
            "caf\u{e9} now"
        );
    }
}
