//! What of a subtitle is read aloud. What is shown and recorded does not change.

/// The line without captions in brackets and without the dash of a new speaker; empty when
/// nothing is left to say.
pub fn spoken(line: &str) -> String {
    let words = without_brackets(line)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let words = words
        .strip_prefix(['-', '\u{2013}', '\u{2014}'])
        .unwrap_or(&words)
        .trim_start();
    if words.chars().any(char::is_alphanumeric) {
        words.to_string()
    } else {
        String::new()
    }
}

fn without_brackets(line: &str) -> String {
    let mut kept = String::new();
    // What closes each bracket now open, and where in `line` the outermost was opened.
    let mut open = Vec::new();
    let mut opened_at = 0;
    for (at, c) in line.char_indices() {
        match c {
            '(' | '[' => {
                if open.is_empty() {
                    opened_at = at;
                }
                open.push(if c == '(' { ')' } else { ']' });
            }
            _ if open.last() == Some(&c) => {
                open.pop();
            }
            _ if open.is_empty() => kept.push(c),
            _ => {}
        }
    }
    if !open.is_empty() {
        // Misread, most likely: its words are worth hearing.
        kept.push_str(&line[opened_at..]);
    }
    kept
}

/// The line without the sounds of hesitation in `fillers`, each with the punctuation on it. A
/// word is one of them however long its letters are drawn out, but not when shorter. One of
/// several words goes only as a whole.
pub fn without_fillers(line: &str, fillers: &[String]) -> String {
    let bare = |word: &str| runs(word.trim_matches(|c: char| !c.is_alphanumeric()));
    let mut fillers: Vec<Vec<Vec<(char, usize)>>> = fillers
        .iter()
        .map(|filler| filler.split_whitespace().map(bare).collect())
        .collect();
    fillers.retain(|filler| !filler.is_empty());
    // The longest first: "uh huh" before "uh".
    fillers.sort_by_key(|filler| std::cmp::Reverse(filler.len()));
    let same = |wanted: &[(char, usize)], found: &[(char, usize)]| {
        wanted.len() == found.len()
            && wanted
                .iter()
                .zip(found)
                .all(|(wanted, found)| wanted.0 == found.0 && wanted.1 <= found.1)
    };
    let words: Vec<&str> = line.split_whitespace().collect();
    let bared: Vec<Vec<(char, usize)>> = words.iter().map(|word| bare(word)).collect();
    let mut kept = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let filler = fillers.iter().find(|filler| {
            filler.len() <= words.len() - at
                && filler
                    .iter()
                    .zip(&bared[at..])
                    .all(|(wanted, found)| same(wanted, found))
        });
        match filler {
            Some(filler) => at += filler.len(),
            None => {
                kept.push(words[at]);
                at += 1;
            }
        }
    }
    kept.join(" ")
}

/// (letter, how often in a row), in lower case.
fn runs(word: &str) -> Vec<(char, usize)> {
    let mut runs: Vec<(char, usize)> = Vec::new();
    for letter in word.chars().flat_map(char::to_lowercase) {
        match runs.last_mut() {
            Some(run) if run.0 == letter => run.1 += 1,
            _ => runs.push((letter, 1)),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_words_is_read_as_it_is() {
        let line = "Đi thôi - kẻo muộn, được chứ?";
        assert_eq!(spoken(line), line);
    }

    #[test]
    fn what_is_in_brackets_is_left_out() {
        assert_eq!(spoken("(Thở dài) Tôi biết."), "Tôi biết.");
        assert_eq!(spoken("Đợi [một (chút)] nhé."), "Đợi nhé.");
    }

    #[test]
    fn the_dash_before_a_line_is_not_read() {
        assert_eq!(spoken("- Đi đâu?"), "Đi đâu?");
        assert_eq!(spoken("(Cười) — Chào."), "Chào.");
    }

    #[test]
    fn a_caption_alone_is_silent() {
        for line in ["(Cười lớn.)", "[Tiếng nhạc]", "- (Ho) ...", ""] {
            assert_eq!(spoken(line), "", "{line:?}");
        }
    }

    #[test]
    fn a_bracket_that_is_never_closed_loses_no_words() {
        assert_eq!(spoken("Chờ (đã."), "Chờ (đã.");
    }

    fn without(line: &str) -> String {
        let fillers = ["hm", "mm", "um", "\u{1eeb}m", "\u{1edd}"].map(String::from);
        without_fillers(line, &fillers)
    }

    #[test]
    fn a_filler_goes_with_its_punctuation() {
        assert_eq!(
            without("H\u{1eeb}m, em th\u{1ea5}y r\u{1ed3}i."),
            "H\u{1eeb}m, em th\u{1ea5}y r\u{1ed3}i."
        );
        assert_eq!(
            without("\u{1eea}m, t\u{1ed1}t qu\u{e1}."),
            "t\u{1ed1}t qu\u{e1}."
        );
        assert_eq!(
            without("Ch\u{1edd} \u{111}\u{e3}... \u{1edd}..."),
            "Ch\u{1edd} \u{111}\u{e3}..."
        );
    }

    #[test]
    fn a_filler_of_two_words_goes_only_as_a_whole() {
        let fillers = ["uh huh", "uh"].map(String::from);
        let without = |line| without_fillers(line, &fillers);
        assert_eq!(without("Uhhh huhh... fine."), "fine.");
        assert_eq!(without("Uh, huh?"), "");
        assert_eq!(without("Huh, uh, no."), "Huh, no.");
    }

    #[test]
    fn a_drawn_out_filler_is_the_same_and_a_shorter_one_is_not() {
        assert_eq!(without("Hmmmm. MMM! Ummm?"), "");
        assert_eq!(without("\u{1eeb}mmm \u{1edd}\u{1edd}\u{1edd}"), "");
        assert_eq!(without("5 m, hm-hm, hum"), "5 m, hm-hm, hum");
    }
}
