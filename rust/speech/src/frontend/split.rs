//! Lines and sentences of a text, cut to what the model can speak, a port of `split.py`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use serde::Deserialize;

use super::Frontend;

const MAX_TOKENS: usize = 150;
const CONTEXT_TOKENS: usize = 48;
const LOOKAHEAD_TOKENS: usize = 25;
const MAX_CHARS: usize = 500;
const SENTENCE_PAUSE: f64 = 0.35;
const PARAGRAPH_PAUSE: f64 = 0.55;

/// A piece of text for one run of the model: the audio of `ids[start..stop]` is used.
#[derive(Debug, PartialEq, Deserialize)]
pub struct Part {
    pub ids: Vec<i64>,
    pub start: usize,
    pub stop: usize,
    /// Silence before it, in seconds.
    pub pause: f64,
}

pub struct SplitPatterns {
    sentence_end: fancy_regex::Regex,
    /// 60 letters or 160 other signs without a space, which sea-g2p cannot take.
    endless: fancy_regex::Regex,
}

impl SplitPatterns {
    pub fn new() -> Result<Self, fancy_regex::Error> {
        Ok(Self {
            sentence_end: fancy_regex::Regex::new(r"(?<=[a-zà-ỹđ]{2})[.!?…]+\s+")?,
            endless: fancy_regex::Regex::new(
                r"[^\W\d_]{60}(?=[^\W\d_])|\S{159}[^\w\s](?=\S)|\S{160}(?=\S)",
            )?,
        })
    }
}

/// Join lines that are broken inside a sentence, as in text copied from a PDF.
fn join_broken_lines(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut since_break = 0;
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        if c != '\n' {
            since_break += 1;
            out.push(c);
            continue;
        }
        let next = chars.get(i + 1);
        let joins = since_break >= 40 && next.is_some_and(|n| n.is_lowercase());
        out.push(if joins { ' ' } else { '\n' });
        since_break = 0;
    }
    out
}

/// After ".", "!" or "?" followed by white space.
fn sentences_of(text: &str) -> Vec<&str> {
    let mut sentences = Vec::new();
    let (mut begin, mut previous) = (0, ' ');
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c.is_whitespace() && ".!?".contains(previous) {
            sentences.push(&text[begin..i]);
            while chars.peek().is_some_and(|(_, c)| c.is_whitespace()) {
                chars.next();
            }
            begin = chars.peek().map_or(text.len(), |&(j, _)| j);
        }
        previous = c;
    }
    sentences.push(&text[begin..]);
    sentences
}

impl Frontend {
    /// A line in pieces of at most `MAX_CHARS`, cut between sentences or else between words.
    fn pieces<'a>(&self, mut line: &'a str) -> Vec<&'a str> {
        let mut pieces = Vec::new();
        while let Some((limit, _)) = line.char_indices().nth(MAX_CHARS) {
            let piece = &line[..limit];
            let end = self
                .split_patterns
                .sentence_end
                .find_iter(piece)
                .filter_map(|m| m.ok())
                .last();
            let cut = end
                .map(|m| m.end())
                .or_else(|| piece.rfind(' ').map(|i| i + 1))
                .unwrap_or(limit);
            pieces.push(&line[..cut]);
            line = &line[cut..];
        }
        pieces.push(line);
        pieces
    }

    /// `normalize` for any input: endless words are cut, and a panic in sea-g2p halves the text.
    fn normalize_any(&self, text: &str) -> String {
        if self.split_patterns.endless.is_match(text).unwrap_or(false) {
            let cut = self.split_patterns.endless.replace_all(text, "$0\n");
            let parts: Vec<String> = cut
                .split('\n')
                .map(|p| self.normalize_any(p))
                .filter(|p| !p.is_empty())
                .collect();
            return parts.join(" ");
        }
        match catch_unwind(AssertUnwindSafe(|| self.normalize(text))) {
            Ok(normalized) => normalized,
            Err(_) => match text.char_indices().nth(text.chars().count() / 2) {
                Some((middle, _)) if middle > 0 => {
                    format!(
                        "{} {}",
                        self.normalize_any(&text[..middle]),
                        self.normalize_any(&text[middle..])
                    )
                }
                _ => String::new(),
            },
        }
    }

    /// Every normalized sentence that can be read, with the pause before it.
    fn sentences(&self, text: &str) -> Vec<(String, f64)> {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let text = text.strip_suffix('\n').unwrap_or(&text);
        let text = join_broken_lines(text);
        let mut result = Vec::new();
        let mut pause = 0.0;
        for line in text.split('\n') {
            for (i, piece) in self.pieces(line).into_iter().enumerate() {
                let normalized = self.normalize_any(piece);
                if pause > 0.0 && i == 0 {
                    pause = PARAGRAPH_PAUSE;
                }
                for sentence in sentences_of(&normalized) {
                    if sentence.chars().any(char::is_alphanumeric) {
                        result.push((sentence.to_string(), pause));
                        pause = SENTENCE_PAUSE;
                    }
                }
            }
        }
        result
    }

    /// Cut a sentence that is too long for the model after a comma, or else after a word.
    fn cut_long(&self, ids: &[i64], mut pause: f64, parts: &mut Vec<Part>) {
        let id_of = |token: &str| self.vocab.get(token).copied();
        let commas: Vec<i64> = [",", ";", ":", "—", "…"]
            .iter()
            .filter_map(|t| id_of(t))
            .collect();
        let mut words = commas.clone();
        words.extend(id_of(" "));
        let last_after = |tokens: &[i64], low: usize, high: usize| {
            (low + 1..=high)
                .rev()
                .find(|&i| tokens.contains(&ids[i - 1]))
        };

        let (mut begin, mut done) = (1usize, 0usize);
        while done < ids.len() {
            if done > 0 {
                // Step back for context, to the start of a word.
                begin = done.saturating_sub(CONTEXT_TOKENS);
                begin = last_after(&words, begin.saturating_sub(CONTEXT_TOKENS), begin)
                    .unwrap_or(begin);
            }
            let mut cut = ids.len();
            if cut - begin > MAX_TOKENS {
                let (low, high) = ((begin + MAX_TOKENS / 2).max(done), begin + MAX_TOKENS);
                cut = last_after(&commas, low, high)
                    .or_else(|| last_after(&words, low, high))
                    .unwrap_or(high);
            }
            let shift = begin - 1;
            let mut window = vec![ids[0]];
            window.extend(&ids[begin..ids.len().min(cut + LOOKAHEAD_TOKENS)]);
            parts.push(Part {
                ids: window,
                start: done.saturating_sub(shift),
                stop: cut - shift,
                pause,
            });
            pause = 0.0;
            done = cut;
        }
    }

    /// The parts of a text for one voice; none if there is nothing to read.
    pub fn parts(&self, text: &str, voice: &str) -> Vec<Part> {
        let mut parts = Vec::new();
        for (sentence, pause) in self.sentences(text) {
            let ids = self.ids(&self.add_pauses(&sentence, voice));
            self.cut_long(&ids, pause, &mut parts);
        }
        parts
    }
}
