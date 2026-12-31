//! What English does its own way.

mod dictionary;

use unicode_normalization::{char::canonical_combining_class, UnicodeNormalization};

use super::Rules;
use dictionary::spells_better;

pub(super) struct English;

impl Rules for English {
    fn code(&self) -> &'static str {
        "en"
    }

    fn repair(&self, text: String) -> String {
        fix_lone_i(&text)
    }

    fn settle(&self, winner: &str, counts: &[(&str, usize)]) -> String {
        // A misread word loses to a spelled one, even a rarer one, if that was seen twice.
        let winner = counts
            .iter()
            .filter(|&&(text, count)| count >= 2 && spells_better(winner, text))
            .reduce(|best, next| if next.1 > best.1 { next } else { best })
            .map_or(winner, |&(text, _)| text);
        // An accent that only some readings have is noise; a real one is in all of them.
        let plain: String = winner
            .nfd()
            .filter(|&c| canonical_combining_class(c) == 0)
            .collect();
        if counts.iter().any(|&(text, _)| text == plain) {
            plain
        } else {
            winner.to_string()
        }
    }
}

/// A lone "l" is a misread "I" where only "I" makes sense. English only.
fn fix_lone_i(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    (0..chars.len())
        .map(|i| if misread_i(&chars, i) { 'I' } else { chars[i] })
        .collect()
}

/// Words that "I" often ends a clause after: "you and I", "should I".
const BEFORE_I: [&str; 19] = [
    "and", "or", "but", "than", "can", "could", "will", "would", "should", "may", "might", "must",
    "shall", "am", "was", "do", "did", "have", "had",
];

fn misread_i(chars: &[char], i: usize) -> bool {
    let at = |index: usize| chars.get(index).copied();
    let before = |steps: usize| i.checked_sub(steps).and_then(at);
    let joins = |c: char| c.is_alphanumeric() || c == '_';
    // Alone: not part of a word, a number, "km/l", "y'l" or a list in brackets.
    if at(i) != Some('l')
        || before(1).is_some_and(|c| joins(c) || matches!(c, '(' | '[' | '/'))
        || (matches!(before(1), Some('\'' | '\u{2019}')) && before(2).is_some_and(joins))
        || at(i + 1).is_some_and(|c| joins(c) || matches!(c, ')' | ']'))
    {
        return false;
    }
    // A stutter: "I-l", "l-l". Any other word after the dash starts with a real "l".
    let lone_i_or_l =
        |index: usize| matches!(at(index), Some('I' | 'l')) && !at(index + 1).is_some_and(joins);
    if at(i + 1) == Some('-') && at(i + 2).is_some_and(joins) {
        return lone_i_or_l(i + 2);
    }
    if before(1) == Some('-')
        && matches!(before(2), Some('I' | 'l'))
        && !before(3).is_some_and(joins)
    {
        return true;
    }
    let earlier: String = chars[..i].iter().collect();
    let previous = earlier.split_whitespace().next_back().unwrap_or("");
    // "5 l" is litres.
    if previous.ends_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    match at(i + 1) {
        // l'm, l'll, l've, l'd
        Some('\'' | '\u{2019}') => {
            let ending: String = chars[i + 2..].iter().take_while(|c| joins(**c)).collect();
            matches!(ending.as_str(), "m" | "ll" | "ve" | "d")
        }
        Some(',' | '?' | '!' | '\u{2026}') => true,
        Some('.') if at(i + 2) == Some('.') => true,
        Some(' ') if at(i + 2).is_some_and(char::is_alphabetic) => true,
        _ => {
            let previous = previous.to_lowercase();
            BEFORE_I.contains(&previous.as_str())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lone_l_is_an_i_where_only_an_i_makes_sense() {
        for (read, meant) in [
            // Short forms.
            ("l'm here.", "I'm here."),
            ("l'll go, l've seen, l'd say", "I'll go, I've seen, I'd say"),
            // A word follows.
            ("(Sighs) l know.", "(Sighs) I know."),
            ("- l THINK so", "- I THINK so"),
            ("Well-l never knew.", "Well-I never knew."),
            // After a word that goes with "I", at the end of its clause.
            ("you and l.", "you and I."),
            ("What should l", "What should I"),
            ("Neither do l-", "Neither do I-"),
            // Hesitation, question, exclamation.
            ("Well, l... no.", "Well, I... no."),
            ("Me? l?", "Me? I?"),
            ("l, the king!", "I, the king!"),
            // A stutter.
            ("I-l can't.", "I-I can't."),
            ("l-l can't.", "I-I can't."),
        ] {
            assert_eq!(fix_lone_i(read), meant, "{read}");
        }
    }

    #[test]
    fn an_l_that_may_be_meant_is_left_alone() {
        for kept in [
            "all hello I'll",
            "Take 5 l of water.",
            "5l",
            "Press (l) now.",
            "l) Start",
            "[l, m]",
            "l-look at that.",
            "Bramble, l.",
            "l",
            "The letter l.",
            "20 km/l, please.",
            "y'l know",
        ] {
            assert_eq!(fix_lone_i(kept), kept);
        }
    }
}
