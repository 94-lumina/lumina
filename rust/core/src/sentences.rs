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

/// A sentence is not cut off within a line if it, or what would be left of the line as a
/// sentence of its own, has fewer words: the voice would only stumble over such scraps.
const SHORTEST: usize = 3;

/// Words whose full stop ends no sentence; initials and "e.g." are known by their shape.
const TITLES: [&str; 11] = [
    "Mr", "Mrs", "Ms", "Dr", "Prof", "St", "Jr", "TP", "TS", "GS", "PGS",
];

/// The sentences of `lines`, which are in the order they start. Captions of sounds are left out.
///
/// A sentence that ends within a line is cut there. When the next one starts is then told by
/// its place in the line, over the time until the next line starts.
pub fn sentences(lines: &[Timed]) -> Vec<Timed> {
    let spoken: Vec<Timed> = lines
        .iter()
        .map(|line| Timed {
            text: said(&line.text),
            ..*line
        })
        .filter(|line| !line.text.is_empty())
        .collect();
    let mut all: Vec<Timed> = Vec::new();
    for (at, line) in spoken.iter().enumerate() {
        // Subtitles made by the computer stay on after the next has started.
        let span = spoken.get(at + 1).map_or(line.length, |next| {
            (next.start - line.start).min(line.length)
        });
        let letters = line.text.chars().count() as f64;
        let (mut from, mut start) = (0, line.start);
        for (end, rest) in marks(&line.text) {
            let (head, tail) = (&line.text[from..end], &line.text[rest..]);
            let before = all.last().filter(|last| takes(last, start));
            let so_far = before.map_or(0, |last| words(&last.text)) + words(head);
            if so_far < SHORTEST || (words(tail) < SHORTEST && closed(tail)) {
                continue;
            }
            let next = line.start + span * line.text[..rest].chars().count() as f64 / letters;
            join(&mut all, head, start, next);
            (from, start) = (rest, next);
        }
        join(
            &mut all,
            &line.text[from..],
            start,
            line.start + line.length,
        );
    }
    all
}

/// Adds words shown from `start` to `end` to the last sentence, or as a new one.
fn join(all: &mut Vec<Timed>, text: &str, start: f64, end: f64) {
    match all.last_mut().filter(|last| takes(last, start)) {
        Some(last) => {
            last.text.push(' ');
            last.text.push_str(text);
            last.length = last.length.max(end - last.start);
        }
        None => all.push(Timed {
            start,
            length: end - start,
            text: text.into(),
        }),
    }
}

/// Whether words starting at `start` go on with this sentence.
fn takes(sentence: &Timed, start: f64) -> bool {
    !closed(&sentence.text)
        && sentence.text.chars().count() < LONGEST
        && start - (sentence.start + sentence.length) < PAUSE
}

fn closed(text: &str) -> bool {
    let bare = text.trim_end_matches(['"', '\'', '\u{201d}', ')']);
    bare.ends_with(['.', '?', '!', '\u{2026}'])
}

fn words(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Where a sentence ends within a line of single spaces: (its end, the start of the next).
fn marks(line: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    line.match_indices(' ').filter_map(|(end, _)| {
        let (head, rest) = (&line[..end], &line[end + 1..]);
        let opened = rest.trim_start_matches(['"', '\'', '\u{201c}', '(', '-']);
        if !closed(head) || !opened.starts_with(char::is_uppercase) {
            return None;
        }
        let word = head.rsplit(' ').next().unwrap_or(head);
        if let Some(word) = word.strip_suffix('.') {
            let word = word.trim_end_matches('.');
            if word.contains('.') || word.chars().count() == 1 || TITLES.contains(&word) {
                return None;
            }
        }
        Some((end, end + 1))
    })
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

    /// (start, end, text) of each sentence, the seconds to a tenth.
    fn timed(lines: &[Timed]) -> Vec<(f64, f64, String)> {
        let tenth = |second: f64| (second * 10.0).round() / 10.0;
        sentences(lines)
            .into_iter()
            .map(|it| (tenth(it.start), tenth(it.start + it.length), it.text))
            .collect()
    }

    #[test]
    fn a_sentence_ending_within_a_line_is_cut_there_and_timed_by_its_place() {
        let lines = [
            line(0.0, 3.0, "Xong ph\u{1ea7}n m\u{1ed9}t. B\u{e2}y gi\u{1edd}"),
            line(3.0, 3.0, "ta sang ph\u{1ea7}n hai. N\u{f3}"),
            line(6.0, 3.0, "kh\u{f3} h\u{1a1}n m\u{1ed9}t ch\u{fa}t."),
        ];
        assert_eq!(
            timed(&lines),
            [
                (0.0, 2.0, "Xong ph\u{1ea7}n m\u{1ed9}t.".into()),
                (
                    2.0,
                    5.7,
                    "B\u{e2}y gi\u{1edd} ta sang ph\u{1ea7}n hai.".into()
                ),
                (
                    5.7,
                    9.0,
                    "N\u{f3} kh\u{f3} h\u{1a1}n m\u{1ed9}t ch\u{fa}t.".into()
                ),
            ]
        );
    }

    #[test]
    fn a_place_within_a_line_is_timed_up_to_where_the_next_line_starts() {
        // They overlap: this one is spoken in its first 2 seconds, and shown for 6.
        let lines = [
            line(0.0, 6.0, "Here is one! And"),
            line(2.0, 6.0, "the other."),
        ];
        assert_eq!(
            timed(&lines),
            [
                (0.0, 1.6, "Here is one!".into()),
                (1.6, 8.0, "And the other.".into()),
            ]
        );
    }

    #[test]
    fn marks_that_end_no_sentence_and_scraps_of_one_are_not_cut_at() {
        for text in [
            "We met Mr. Smith in the U.S. Army, e.g. Monday",
            "We met J. Doe near TP. Vinh",
            "It weighs about 3.5 kilos. or so",
            // Too little before the mark, or after it, to be read on its own.
            "V\u{e2}ng. Ch\u{fa}ng ta b\u{1eaf}t \u{111}\u{1ea7}u nh\u{e9}.",
            "Ta \u{111}i th\u{f4}i n\u{e0}o. \u{110}\u{1b0}\u{1ee3}c r\u{1ed3}i.",
        ] {
            assert_eq!(texts(&[line(0.0, 3.0, text)]), [text]);
        }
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
