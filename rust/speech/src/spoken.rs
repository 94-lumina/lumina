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
}
