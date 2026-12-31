//! Repairs and comparisons of read text.

/// Repair confusions that English spelling rules settle without guessing.
pub fn fix_text(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    // A capital I inside a lowercase word is an l ("McIntyre"-style names excepted).
    let repaired: String = chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let inside = c == 'I' && i > 0 && chars[i - 1].is_ascii_lowercase();
            let name = i >= 2
                && chars[i - 2] == 'M'
                && chars[i - 1] == 'c'
                && (i == 2 || !word(chars[i - 3]));
            let before_capital = chars.get(i + 1).is_some_and(char::is_ascii_uppercase);
            match c {
                _ if inside && !name && !before_capital => 'l',
                // Subtitles have no underscores: it is a space read with a mark under it.
                '_' => ' ',
                _ => c,
            }
        })
        .collect();
    complete_ellipses(&repaired.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// A lone "l" is a misread "I" where only "I" makes sense. English only.
pub fn fix_lone_i(text: &str) -> String {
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

/// The words without their punctuation, to compare two readings of one line.
pub fn bare_words(text: &str) -> Vec<String> {
    fix_text(text)
        .split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect()
        })
        .filter(|word: &String| !word.is_empty())
        .collect()
}

/// True if the wide reading differs from the tight one in punctuation only, or adds spaces.
pub fn agrees(wide: &str, tight: &str) -> bool {
    let (first, second) = (bare_words(wide), bare_words(tight));
    first.concat() == second.concat() && first.len() >= second.len()
}

/// English subtitles never use two dots; the model often drops one of three.
fn complete_ellipses(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    let mut dots = 0;
    for c in text.chars().map(Some).chain([None]) {
        if c == Some('.') {
            dots += 1;
            continue;
        }
        let written = if dots == 2 { 3 } else { dots };
        out.extend(std::iter::repeat_n('.', written));
        dots = 0;
        out.extend(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_dots_are_restored_to_an_ellipsis() {
        assert_eq!(fix_text("Oh, yes.. Hold.."), "Oh, yes... Hold...");
        assert_eq!(fix_text("Yes... No. v1.2"), "Yes... No. v1.2");
        assert_eq!(fix_text("Wait.... .."), "Wait.... ...");
    }

    #[test]
    fn capital_i_inside_a_lowercase_word_is_an_l() {
        assert_eq!(fix_text("KantyIkir wiIl go.."), "Kantylkir will go...");
        assert_eq!(fix_text("I'm in Iowa, McIntyre."), "I'm in Iowa, McIntyre.");
        // "Mc" only protects the I at the start of a word, and a capital after it too.
        assert_eq!(fix_text("aMcIa xI\u{42}"), "aMcla xIB");
    }

    #[test]
    fn underscore_is_a_misread_space_and_spaces_are_single() {
        assert_eq!(fix_text("  decision_wrench  now "), "decision wrench now");
    }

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

    #[test]
    fn bare_words_drop_punctuation_and_case() {
        assert_eq!(bare_words("Oh, NO.. - it's"), ["oh", "no", "its"]);
    }

    #[test]
    fn a_wide_reading_may_change_punctuation_and_add_spaces_only() {
        assert!(agrees("Go now...", "Go now."));
        assert!(agrees("- Go now", "Gonow"));
        assert!(!agrees("Gonow", "Go now"));
        assert!(!agrees("Go how.", "Go now."));
    }
}
