//! Telling readings of one subtitle apart from another's, and choosing its text.

use std::collections::HashSet;

use unicode_normalization::{char::canonical_combining_class, UnicodeNormalization};

use super::{dictionary::spells_better, similarity};
use crate::ocr::Language;

/// Readings of one text are at least this alike.
const SAME_TEXT_RATIO: f64 = 0.85;
/// A half faded-in reading has at least this many characters, this share of which are
/// found in the full line in blocks of at least this size.
const MIN_PART_CHARS: usize = 8;
const PART_SHARE: f64 = 0.85;
const MIN_BLOCK_CHARS: usize = 3;
/// Readings shorter than this share of the longest repeated one have no vote.
const FULL_SHARE: f64 = 0.85;

/// The text without spaces, in lower case.
pub fn squash(text: &str) -> String {
    text.split_whitespace().collect::<String>().to_lowercase()
}

pub fn same_text(first: &str, second: &str) -> bool {
    let [first, second] = [first, second].map(|text| squash(text).chars().collect::<Vec<_>>());
    similarity::ratio(&first, &second, true) >= SAME_TEXT_RATIO
}

/// True if both readings belong to one subtitle, including a half faded-in one.
pub fn continues(previous: &str, text: &str) -> bool {
    if same_text(previous, text) {
        return true;
    }
    let [mut short, mut long] =
        [previous, text].map(|text| squash(text).chars().collect::<Vec<_>>());
    if short.len() > long.len() {
        std::mem::swap(&mut short, &mut long);
    }
    if short.len() < MIN_PART_CHARS {
        return false;
    }
    let shared: usize = similarity::matching_blocks(&short, &long, false)
        .iter()
        .filter(|block| block.size >= MIN_BLOCK_CHARS)
        .map(|block| block.size)
        .sum();
    shared as f64 >= PART_SHARE * short.len() as f64
}

/// One text from the (text, score) readings of a subtitle.
pub fn vote_text(readings: &[(String, f32)], language: Language) -> String {
    let seen = tally(readings.iter());
    let repeated = seen.iter().any(|tally| tally.count >= 2);
    let length = |text: &str| squash(text).chars().count();
    let full_length = seen
        .iter()
        .filter(|tally| !repeated || tally.count >= 2)
        .map(|tally| length(tally.text))
        .max()
        .unwrap_or(0);
    // Readings much shorter than the full line were taken while it was fading in.
    let counts = tally(
        readings
            .iter()
            .filter(|(text, _)| length(text) as f64 >= FULL_SHARE * full_length as f64),
    );
    // Ties go to the text seen first, hence only a strictly better one replaces the winner.
    let Some(mut winner) = counts.iter().reduce(|best, next| {
        if (next.count, next.score) > (best.count, best.score) {
            next
        } else {
            best
        }
    }) else {
        return String::new();
    };
    let spaces = |text: &str| text.matches(' ').count();
    // The model drops spaces more often than it invents them.
    let mut spaced: Option<&Tally> = None;
    for candidate in &counts {
        if candidate.count >= 2
            && squash(candidate.text) == squash(winner.text)
            && spaces(candidate.text) > spaces(spaced.unwrap_or(winner).text)
        {
            spaced = Some(candidate);
        }
    }
    winner = spaced.unwrap_or(winner);
    // Likewise dots are lost, not added: "answer..." seen twice beats "answer.".
    let mut dotted: Option<&Tally> = None;
    for candidate in &counts {
        let only_dots = candidate
            .text
            .strip_prefix(winner.text)
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c == '.'));
        // More than an ellipsis is a speck read as one more dot.
        let ellipsis = !candidate.text.ends_with("....");
        if candidate.count >= 2
            && ellipsis
            && only_dots
            && dotted.is_none_or(|longest| candidate.text.len() > longest.text.len())
        {
            dotted = Some(candidate);
        }
    }
    winner = dotted.unwrap_or(winner);
    // And so is the dash that opens a line of dialogue.
    let dashed = counts.iter().find(|candidate| {
        candidate.count >= 2 && candidate.text.strip_prefix("- ") == Some(winner.text)
    });
    winner = dashed.unwrap_or(winner);
    // Vietnamese words are not in the English list, and their marks are part of them.
    if language == Language::Vietnamese {
        return winner.text.to_string();
    }
    // A misread word loses to a spelled one, even a rarer one, if that was seen twice.
    let spelled = counts
        .iter()
        .filter(|candidate| candidate.count >= 2 && spells_better(winner.text, candidate.text))
        .reduce(|best, next| if next.count > best.count { next } else { best });
    winner = spelled.unwrap_or(winner);
    // An accent that only some readings have is noise; a real one is in all of them.
    let plain: String = winner
        .text
        .nfd()
        .filter(|&c| canonical_combining_class(c) == 0)
        .collect();
    if counts.iter().any(|tally| tally.text == plain) {
        plain
    } else {
        winner.text.to_string()
    }
}

/// One text, how often it was read and how sure the best of those readings was.
struct Tally<'a> {
    text: &'a str,
    count: usize,
    score: f32,
}

/// The different texts, in the order they were first read.
fn tally<'a>(readings: impl Iterator<Item = &'a (String, f32)>) -> Vec<Tally<'a>> {
    let mut found: Vec<Tally<'a>> = Vec::new();
    for (text, score) in readings {
        match found.iter_mut().find(|tally| tally.text == text) {
            Some(tally) => {
                tally.count += 1;
                tally.score = tally.score.max(*score);
            }
            None => found.push(Tally {
                text,
                count: 1,
                score: score.max(0.0),
            }),
        }
    }
    found
}

/// The words of the texts, each in the form it was first seen.
pub fn unique_words<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut words = Vec::new();
    for text in texts {
        let mut word = String::new();
        let mut characters = text.chars().peekable();
        while let Some(character) = characters.next() {
            // An apostrophe or hyphen joins letters; anywhere else it ends a word.
            let joins = matches!(character, '\'' | '-')
                && word.ends_with(char::is_alphabetic)
                && characters.peek().is_some_and(|c| c.is_alphabetic());
            if character.is_alphabetic() || joins {
                word.push(character);
                if characters.peek().is_some() {
                    continue;
                }
            }
            if !word.is_empty() && seen.insert(word.to_lowercase()) {
                words.push(word.clone());
            }
            word.clear();
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vote(readings: &[(&str, f32, usize)]) -> String {
        let readings: Vec<(String, f32)> = readings
            .iter()
            .flat_map(|&(text, score, times)| vec![(text.to_string(), score); times])
            .collect();
        vote_text(&readings, Language::English)
    }

    #[test]
    fn the_majority_wins_and_a_repeated_reading_with_the_space() {
        assert_eq!(
            vote(&[("a cat", 0.9, 1), ("a cot", 0.99, 1), ("a cat", 0.9, 1)]),
            "a cat"
        );
        assert_eq!(
            vote(&[("isnowhere", 0.99, 3), ("is nowhere", 0.97, 2)]),
            "is nowhere"
        );
        assert_eq!(
            vote(&[("isnowhere", 0.99, 3), ("is nowhere", 0.97, 1)]),
            "isnowhere"
        );
    }

    #[test]
    fn dots_seen_twice_win_over_the_shorter_ending() {
        let found = vote(&[("Stay answer.", 0.99, 3), ("Stay answer...", 0.98, 2)]);
        assert_eq!(found, "Stay answer...");
    }

    #[test]
    fn a_leading_dash_seen_twice_wins_over_the_line_without_it() {
        let found = vote(&[("SINCE FIFE.", 0.99, 4), ("- SINCE FIFE.", 0.97, 2)]);
        assert_eq!(found, "- SINCE FIFE.");
        let once = vote(&[("SINCE FIFE.", 0.99, 4), ("- SINCE FIFE.", 0.97, 1)]);
        assert_eq!(once, "SINCE FIFE.");
        // Both a dash and dots lost by the most readings.
        let both = vote(&[("Go.", 0.99, 4), ("Go...", 0.98, 2), ("- Go...", 0.97, 2)]);
        assert_eq!(both, "- Go...");
    }

    #[test]
    fn a_spelled_word_seen_twice_wins_over_a_commoner_misreading() {
        let found = vote(&[("so govermental", 0.99, 5), ("so governmental", 0.97, 2)]);
        assert_eq!(found, "so governmental");
        let once = vote(&[("so govermental", 0.99, 5), ("so governmental", 0.97, 1)]);
        assert_eq!(once, "so govermental");
    }

    #[test]
    fn vietnamese_keeps_its_marks_and_is_not_judged_by_the_english_list() {
        let vote = |readings: &[(&str, usize)]| {
            let readings: Vec<(String, f32)> = readings
                .iter()
                .flat_map(|&(text, times)| vec![(text.to_string(), 0.99); times])
                .collect();
            vote_text(&readings, Language::Vietnamese)
        };
        let marked = "Anh n\u{f3}i";
        assert_eq!(vote(&[(marked, 3), ("Anh noi", 1)]), marked);
        // "thanh" is not in the English list, "than" is.
        assert_eq!(vote(&[("thanh ra", 3), ("than ra", 2)]), "thanh ra");
    }

    #[test]
    fn a_word_with_marks_is_one_word() {
        let words = unique_words(["Ch\u{1edd} \u{111}\u{e3}!"]);
        assert_eq!(words, ["Ch\u{1edd}", "\u{111}\u{e3}"]);
    }

    #[test]
    fn more_than_three_dots_do_not_win() {
        let found = vote(&[("Becca...", 0.99, 9), ("Becca....", 0.95, 3)]);
        assert_eq!(found, "Becca...");
    }

    #[test]
    fn an_accent_seen_in_only_some_readings_is_noise() {
        let found = vote(&[
            ("We GENERALIZÉD it.", 0.99, 3),
            ("We GENERALIZED it.", 0.98, 1),
        ]);
        assert_eq!(found, "We GENERALIZED it.");
        assert_eq!(
            vote(&[("Meet me at the café.", 0.99, 3)]),
            "Meet me at the café."
        );
    }

    #[test]
    fn a_reading_much_shorter_than_the_line_has_no_vote() {
        let full = "At our camp, beyond the marsh, the Quiet Vale.";
        assert_eq!(
            vote(&[("At our camp, beyond", 0.99, 3), (full, 0.99, 2)]),
            full
        );
    }

    #[test]
    fn a_half_faded_reading_continues_the_full_line() {
        assert!(continues(
            "At our camp, beyond",
            "At our camp, beyond the marsh."
        ));
        assert!(continues("The great gate.", "The grear gate."));
        assert!(!continues("The great ring.", "Another line here"));
        assert!(!continues("Go", "Go on then, Wanderer."));
        assert!(!same_text("abc", "xyz"));
        assert_eq!(squash(" Is  Now Here "), "isnowhere");
    }

    #[test]
    fn words_keep_their_first_form_and_order() {
        let words = unique_words(["Don't worry, the Iron-Lord.", "THE iron worry 42 -x- o'"]);
        assert_eq!(
            words,
            ["Don't", "worry", "the", "Iron-Lord", "iron", "x", "o"]
        );
    }
}
