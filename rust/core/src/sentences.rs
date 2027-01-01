//! Lines of a video's subtitles joined into the sentences a voice says.
//!
//! Automatic subtitles cut a sentence where the screen is full, not where it ends.

/// A pause between two lines this long ends a sentence.
const PAUSE: f64 = 1.5;

/// A sentence is closed once it is this long, ended or not: a track may have no punctuation.
const LONGEST: usize = 150;

#[derive(Clone, Debug, PartialEq)]
pub struct Timed {
    /// Seconds into the video.
    pub start: f64,
    pub length: f64,
    pub text: String,
}

/// The sentences of `lines`, which are in the order they start. Captions of sounds are left out.
pub fn sentences(lines: &[Timed]) -> Vec<Timed> {
    let mut all: Vec<Timed> = Vec::new();
    // Whether the last sentence takes more.
    let mut open = false;
    for line in lines {
        let text = said(&line.text);
        if text.is_empty() {
            continue;
        }
        let end = line.start + line.length;
        match all
            .last_mut()
            .filter(|last| open && line.start - (last.start + last.length) < PAUSE)
        {
            Some(last) => {
                last.text.push(' ');
                last.text.push_str(&text);
                last.length = last.length.max(end - last.start);
            }
            None => all.push(Timed {
                start: line.start,
                length: line.length,
                text,
            }),
        }
        open = all.last().is_some_and(|last| {
            let closed = last.text.trim_end_matches(['"', '\'', '\u{201d}', ')']);
            !closed.ends_with(['.', '?', '!', '\u{2026}']) && last.text.chars().count() < LONGEST
        });
    }
    all
}

/// How much faster speech of `spoken` seconds is to be played to end within `time` seconds:
/// from 1, never slower, to `most`.
pub fn fit(spoken: f64, time: f64, most: f64) -> f64 {
    let most = most.max(1.0);
    if time <= 0.0 {
        return most;
    }
    (spoken / time).clamp(1.0, most)
}

/// What of a line is speech: not what is in square brackets, notes of music or marks of who
/// speaks. Parentheses are left out only when they hold the whole line: within speech they are
/// speech.
fn said(text: &str) -> String {
    let mut depth = 0usize;
    let kept: String = text
        .chars()
        .filter(|&letter| match letter {
            '[' => {
                depth += 1;
                false
            }
            ']' => {
                depth = depth.saturating_sub(1);
                false
            }
            '\u{266a}' | '\u{266b}' | '>' => false,
            _ => depth == 0,
        })
        .collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    let line = words.join(" ");
    let caption = line.starts_with('(') && line.ends_with(')');
    if caption {
        String::new()
    } else {
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: f64, length: f64, text: &str) -> Timed {
        Timed {
            start,
            length,
            text: text.into(),
        }
    }

    fn texts(lines: &[Timed]) -> Vec<String> {
        sentences(lines).into_iter().map(|line| line.text).collect()
    }

    #[test]
    fn lines_are_joined_until_the_sentence_ends() {
        // They overlap, as automatic subtitles do.
        let lines = [
            line(0.0, 4.0, "we look at"),
            line(2.0, 4.0, "the first part."),
            line(4.0, 4.0, "Then the next"),
        ];
        let joined = sentences(&lines);
        assert_eq!(joined[0], line(0.0, 6.0, "we look at the first part."));
        assert_eq!(joined[1], line(4.0, 4.0, "Then the next"));
    }

    #[test]
    fn a_sentence_is_made_only_as_fast_as_its_time_asks() {
        assert_eq!(fit(2.0, 3.0, 1.8), 1.0, "there is time to spare");
        assert_eq!(fit(3.0, 2.0, 1.8), 1.5);
        assert_eq!(fit(9.0, 2.0, 1.8), 1.8, "no faster than can be followed");
        assert_eq!(fit(2.0, -1.0, 1.5), 1.5, "already late");
        assert_eq!(fit(9.0, 2.0, 0.9), 1.0, "never slowed");
    }

    #[test]
    fn a_pause_and_a_great_length_end_a_sentence_too() {
        let lines = [line(0.0, 1.0, "one"), line(2.6, 1.0, "two")];
        assert_eq!(texts(&lines), ["one", "two"]);
        let long = "word ".repeat(20);
        let lines = [
            line(0.0, 1.0, &long),
            line(1.0, 1.0, &long),
            line(2.0, 1.0, "after"),
        ];
        assert_eq!(texts(&lines).len(), 2);
    }

    #[test]
    fn words_in_parentheses_within_speech_are_said() {
        let lines = [line(0.0, 1.0, "the card (the fast one) is here.")];
        assert_eq!(texts(&lines), ["the card (the fast one) is here."]);
    }

    #[test]
    fn captions_of_sounds_and_marks_are_not_said() {
        let lines = [
            line(0.0, 1.0, "[Nh\u{1ea1}c]"),
            line(1.0, 1.0, "\u{266a} \u{266a}"),
            line(2.0, 1.0, "(c\u{1b0}\u{1edd}i)"),
            line(3.0, 1.0, ">> Xin ch\u{e0}o b\u{1ea1}n."),
        ];
        assert_eq!(texts(&lines), ["Xin ch\u{e0}o b\u{1ea1}n."]);
    }
}
