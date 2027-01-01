//! Repairs and comparisons of read text.

use unicode_normalization::{char::canonical_combining_class, UnicodeNormalization};

/// Repair confusions that subtitle writing in the Latin script settles without guessing, in
/// every language. A language's own repairs are in `language`.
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

/// The text without accents, tone marks and vowel marks.
pub fn unmarked(text: &str) -> String {
    text.nfd()
        .filter(|&c| canonical_combining_class(c) == 0)
        .collect()
}

/// True if the wide reading differs from the tight one in punctuation only, or adds spaces.
pub fn agrees(wide: &str, tight: &str) -> bool {
    let (first, second) = (bare_words(wide), bare_words(tight));
    first.concat() == second.concat() && first.len() >= second.len()
}

/// Subtitles never use two dots; the model often drops one of three.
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
