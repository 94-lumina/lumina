//! Names in English subtitles, which are not to be translated.
//!
//! A name is known by its capital letter inside a sentence. The first word of a sentence has
//! one anyway, so it counts only once the same name is already known.

/// Lower case words that may stand inside a name, as in "Aldren the Bold".
const JOINING: [&str; 6] = ["of", "the", "de", "von", "van", "du"];

/// Written with a capital without being names, or titles that are to be translated.
const COMMON: &[&str] = &[
    "He",
    "She",
    "We",
    "They",
    "It",
    "You",
    "Me",
    "My",
    "Him",
    "Her",
    "His",
    "Us",
    "Our",
    "Them",
    "Their",
    "This",
    "That",
    "What",
    "Who",
    "Why",
    "How",
    "Where",
    "When",
    "Not",
    "So",
    "Thank",
    "Thanks",
    "Please",
    "Hello",
    "I",
    "I'm",
    "I'll",
    "I've",
    "I'd",
    "A",
    "An",
    "And",
    "But",
    "The",
    "Oh",
    "Yes",
    "No",
    "OK",
    "Okay",
    "Mr",
    "Mrs",
    "Ms",
    "Dr",
    "Sir",
    "Lord",
    "Lady",
    "King",
    "Queen",
    "Prince",
    "Princess",
    "Master",
    "Captain",
    "God",
    "Father",
    "Mother",
    "Brother",
    "Sister",
    "Your",
    "Majesty",
    "Highness",
    "Grace",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
    "English",
    "Vietnamese",
];

struct Word {
    start: usize,
    end: usize,
    /// The first of its sentence.
    first: bool,
    /// Only a space lies between it and the word before.
    follows: bool,
}

fn words(line: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut start = None;
    let end_of_line = std::iter::once((line.len(), ' '));
    for (at, c) in line.char_indices().chain(end_of_line) {
        let inside = matches!(c, '\'' | '\u{2019}' | '-') && start.is_some();
        if c.is_alphanumeric() || inside {
            start.get_or_insert(at);
        } else if let Some(start) = start.take() {
            let before = words.last().map(|word| &line[word.end..start]);
            words.push(Word {
                start,
                end: at,
                first: before.is_none_or(|gap| {
                    gap.contains(['.', '!', '?', '\u{2026}', ':', '"', '\u{201c}', '\n'])
                }),
                follows: before == Some(" "),
            });
        }
    }
    words
}

/// The word without a possessive ending.
fn bare(word: &str) -> &str {
    let word = word.trim_end_matches(['\'', '\u{2019}', '-']);
    word.strip_suffix("'s")
        .or_else(|| word.strip_suffix("\u{2019}s"))
        .unwrap_or(word)
}

fn capital(word: &str) -> bool {
    let mut letters = word.chars();
    let first = letters.next().is_some_and(char::is_uppercase);
    // "NPC" and "HP" are not names; a single letter is looked at by the list of common words.
    first && (word.chars().count() == 1 || word.chars().any(char::is_lowercase))
}

fn common(word: &str) -> bool {
    let word = bare(word).replace('\u{2019}', "'");
    COMMON.contains(&word.as_str())
}

/// The names the line shows to be names, in the order they stand.
pub fn names_in(line: &str) -> Vec<String> {
    // Shouted lines have capitals everywhere.
    if !line.chars().any(char::is_lowercase) {
        return Vec::new();
    }
    let words = words(line);
    let text = |word: &Word| &line[word.start..word.end];
    let joining = |word: &Word| JOINING.contains(&text(word));
    // So have labels: "Start New Game".
    let sentence = line.contains(['.', ',', '!', '?', '\u{2026}']);
    let label = words.len() > 1
        && words
            .iter()
            .all(|word| joining(word) || capital(text(word)));
    if label && !sentence {
        return Vec::new();
    }
    let mut names = Vec::new();
    let mut at = 0;
    while at < words.len() {
        if !capital(text(&words[at])) {
            at += 1;
            continue;
        }
        // The run of capital words, with the joining words between them.
        let mut last = at;
        for (next, word) in words.iter().enumerate().skip(at + 1) {
            if !word.follows || word.first {
                break;
            }
            if capital(text(word)) {
                last = next;
            } else if !joining(word) {
                break;
            }
        }
        let mut run = &words[at..=last];
        at = last + 1;
        // The first word of a sentence has its capital anyway.
        if run[0].first {
            run = &run[1..];
            // "Aldren the Bold awaits": what follows "the" may be only part of a name.
            if run.first().is_some_and(joining) {
                continue;
            }
        }
        let plain = |word: &Word| joining(word) || common(text(word));
        while let Some((_, rest)) = run.split_first().filter(|(word, _)| plain(word)) {
            run = rest;
        }
        while let Some((_, rest)) = run.split_last().filter(|(word, _)| plain(word)) {
            run = rest;
        }
        if let (Some(from), Some(to)) = (run.first(), run.last()) {
            names.push(line[from.start..to.start + bare(text(to)).len()].to_string());
        }
    }
    names
}

/// How many bytes of `text` the entry takes, if it begins with it. An entry in small letters is
/// matched however it is written; one with a capital as it stands, or all in capitals.
fn begins(text: &str, entry: &str) -> Option<usize> {
    if entry.chars().any(char::is_uppercase) {
        let shouted = entry.to_uppercase();
        return [entry, shouted.as_str()]
            .into_iter()
            .find(|written| text.starts_with(written))
            .map(str::len);
    }
    let mut letters = text.chars();
    let mut length = 0;
    for wanted in entry.chars() {
        let letter = letters.next()?;
        if !letter.to_lowercase().eq(wanted.to_lowercase()) {
            return None;
        }
        length += letter.len_utf8();
    }
    Some(length)
}

/// Where these entries stand in the line as whole words, as byte ranges in order. Of entries that
/// overlap, the longer one is taken.
pub fn occurrences(line: &str, names: &[String]) -> Vec<(usize, usize)> {
    let mut longest_first: Vec<&String> = names.iter().filter(|name| !name.is_empty()).collect();
    longest_first.sort_by_key(|name| std::cmp::Reverse(name.len()));
    let mut found: Vec<(usize, usize)> = Vec::new();
    for name in longest_first {
        for (start, _) in line.char_indices() {
            let Some(length) = begins(&line[start..], name) else {
                continue;
            };
            let end = start + length;
            let whole = !line[..start].ends_with(char::is_alphanumeric)
                && !line[end..].starts_with(char::is_alphanumeric);
            if whole && found.iter().all(|&(a, b)| end <= a || start >= b) {
                found.push((start, end));
            }
        }
    }
    found.sort_unstable();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(line: &str) -> Vec<String> {
        names_in(line)
    }

    #[test]
    fn a_capital_inside_a_sentence_is_a_name() {
        assert_eq!(found("I saw Aldren at the gate."), ["Aldren"]);
        assert_eq!(found("Take Mirel to Varnholt, now."), ["Mirel", "Varnholt"]);
        assert_eq!(found("Yes, Mirel."), ["Mirel"]);
    }

    #[test]
    fn words_joined_by_of_or_the_are_one_name() {
        assert_eq!(found("Kneel before Aldren the Bold!"), ["Aldren the Bold"]);
        assert_eq!(
            found("He rules the Isles of the North."),
            ["Isles of the North"]
        );
        assert_eq!(found("Where is Aldren, the traitor?"), ["Aldren"]);
        assert_eq!(found("We met Tobren of late."), ["Tobren"]);
    }

    #[test]
    fn the_first_word_of_a_sentence_tells_nothing() {
        assert!(found("Aldren is here.").is_empty());
        assert_eq!(found("Ask Aldren."), ["Aldren"]);
        assert!(found("He left. Nobody saw. \"Run!\" - Wait.").is_empty());
        assert!(found("Wait... What is it?").is_empty());
    }

    #[test]
    fn a_name_cut_by_the_start_of_its_sentence_is_not_learned_in_part() {
        assert!(found("Aldren the Bold awaits.").is_empty());
        assert_eq!(found("Meet Aldren the Bold."), ["Aldren the Bold"]);
    }

    #[test]
    fn words_written_with_a_capital_anyway_are_not_names() {
        assert!(found("Yes, I think I'm ready, Father.").is_empty());
        assert!(found("See you on Monday, my Lord.").is_empty());
        assert!(found("Thank you, Your Majesty.").is_empty());
        assert_eq!(found("Greet Lord Aldren."), ["Aldren"]);
        assert_eq!(found("He is the Lord of Brackwater."), ["Brackwater"]);
        assert_eq!(found("That is Aldren's blade."), ["Aldren"]);
        assert!(found("The NPC has low HP.").is_empty());
    }

    #[test]
    fn a_pronoun_or_greeting_written_with_a_capital_is_not_a_name() {
        assert!(found("Thank You. I beg You, hear Me.").is_empty());
        assert!(found("He said, What now? And then, Please.").is_empty());
    }

    #[test]
    fn shouted_lines_and_labels_are_passed_over() {
        assert!(found("THE GATE OF BRACKWATER IS SEALED.").is_empty());
        assert!(found("Start New Game").is_empty());
        assert!(found("Map of Varnholt").is_empty());
    }

    fn kept<'a>(line: &'a str, names: &[&str]) -> Vec<&'a str> {
        let names: Vec<String> = names.iter().map(ToString::to_string).collect();
        occurrences(line, &names)
            .into_iter()
            .map(|(start, end)| &line[start..end])
            .collect()
    }

    #[test]
    fn a_small_letter_entry_matches_any_case_and_a_capital_one_no_small_letters() {
        let line = "Mana, more mana! MANA.";
        assert_eq!(kept(line, &["mana"]), ["Mana", "mana", "MANA"]);
        assert_eq!(kept(line, &["Mana"]), ["Mana", "MANA"]);
        assert!(kept("I hope so.", &["Hope"]).is_empty());
        assert!(kept("Manas.", &["mana"]).is_empty());
    }

    #[test]
    fn a_known_name_is_found_anywhere_as_a_whole_word() {
        assert_eq!(kept("Aldren's men.", &["Aldren"]), ["Aldren"]);
        assert_eq!(kept("Anna and Ann.", &["Ann"]), ["Ann"]);
        assert_eq!(
            kept(
                "Aldren the Bold, or just Aldren.",
                &["Aldren", "Aldren the Bold"]
            ),
            ["Aldren the Bold", "Aldren"]
        );
        assert!(kept("aldren", &["Aldren"]).is_empty());
    }
}
