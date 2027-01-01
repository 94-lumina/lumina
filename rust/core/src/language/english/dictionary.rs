//! An English word list, to choose between readings of one line that differ in a word.
//!
//! The list is ENABLE (public domain), inflected forms included. It only picks among what was
//! read: names and terms of a game are not in it, so it never changes a word on its own.

use std::{collections::HashSet, sync::LazyLock};

static WORDS: LazyLock<HashSet<&'static str>> =
    LazyLock::new(|| include_str!("../../../data/words.txt").lines().collect());

/// True if `other` is `shown` with nothing changed but words that only `other` spells right.
pub fn spells_better(shown: &str, other: &str) -> bool {
    let [shown, other] = [shown, other].map(|text| text.split_whitespace().collect::<Vec<_>>());
    let changed: Vec<_> = shown.iter().zip(&other).filter(|(a, b)| a != b).collect();
    shown.len() == other.len() && !changed.is_empty() && changed.iter().all(|(a, b)| mends(a, b))
}

fn mends(shown: &str, other: &str) -> bool {
    let (before, word, after) = parts(shown);
    let (other_before, other_word, other_after) = parts(other);
    let letters = |word: &str| word.bytes().all(|byte| byte.is_ascii_alphabetic());
    let known = |word: &str| WORDS.contains(word.to_ascii_lowercase().as_str());
    // A capital may be a name, and a word without a vowel is an abbreviation.
    let ordinary = !word.starts_with(char::is_uppercase) && word.contains(|c| "aeiouy".contains(c));
    (before, after) == (other_before, other_after)
        && letters(word)
        && letters(other_word)
        && ordinary
        && !known(word)
        && known(other_word)
}

/// The marks before a word, the word itself, and the marks after it.
fn parts(token: &str) -> (&str, &str, &str) {
    let start = token.find(char::is_alphanumeric).unwrap_or(token.len());
    let (before, rest) = token.split_at(start);
    let end = rest
        .char_indices()
        .rfind(|(_, c)| c.is_alphanumeric())
        .map_or(0, |(index, c)| index + c.len_utf8());
    let (word, after) = rest.split_at(end);
    (before, word, after)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_of_the_list_is_better_than_one_it_does_not_have() {
        assert!(spells_better("wrists govermental.", "wrists governmental."));
        assert!(spells_better("Stray climbe? Ye go", "Stray climbs? Ye go"));
        assert!(!spells_better(
            "wrists governmental.",
            "wrists govermental."
        ));
        assert!(!spells_better("the same line", "the same line"));
    }

    #[test]
    fn nothing_but_such_words_may_differ() {
        // A second difference that the list cannot judge.
        assert!(!spells_better("a climbe, then", "a climbs. then"));
        assert!(!spells_better("a climbe of hils", "a climbs of"));
        // One word mended, another spoilt.
        assert!(!spells_better("climbe the hill", "climbs the hilk"));
        assert!(spells_better("climbe the hils", "climbs the hill"));
    }

    #[test]
    fn abbreviations_names_and_marked_words_are_left_alone() {
        // No vowel: an abbreviation.
        assert!(!spells_better("members rcmp", "members romp"));
        // A capital: a name.
        assert!(!spells_better("ask Tobbin now", "ask Tobin now"));
        // Digits and marks inside a word.
        assert!(!spells_better("room b4t", "room bat"));
        assert!(!spells_better("go o'er", "go over"));
        assert!(!spells_better("a sel-made man", "a self-made man"));
        // Marks around a word are no part of it.
        assert!(spells_better("\"govermental,\"", "\"governmental,\""));
    }
}
