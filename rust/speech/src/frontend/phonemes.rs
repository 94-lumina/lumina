//! Normalized text and its phonemes, a port of `textnorm_vi.py` around sea-g2p.

use fancy_regex::Regex as Lookaround;
use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::Frontend;
use super::tables::Tables;
use crate::Result;

pub const PUNCT: &str = ";:,.!?—…";
/// huyền, sắc, ngã, hỏi, nặng
const TONE_MARKS: [char; 5] = ['\u{0300}', '\u{0301}', '\u{0303}', '\u{0309}', '\u{0323}'];
const VOWELS: &str = "aàáảãạăằắẳẵặâầấẩẫậeèéẻẽẹêềếểễệiìíỉĩịoòóỏõọôồốổỗộơờớởỡợuùúủũụưừứửữựyỳýỷỹỵ";
/// Vietnamese words that join two foreign names.
const LINKS: [&str; 2] = ["do", "sang"];
/// The neighbours of the English "do".
const ENGLISH_DO: [&str; 18] = [
    "just", "not", "please", "should", "would", "could", "must", "you", "we", "they", "it", "this",
    "that", "what", "when", "where", "how", "why",
];

pub struct Patterns {
    pub syllable: Regex,
    final_mark: Regex,
    vietnamese: Regex,
    marked_word: Regex,
    plain: Lookaround,
    two_capitals: Regex,
    bare_vowel: Lookaround,
    bare_syllable: Regex,
    english_candidate: Regex,
    letters: Regex,
    qu_gi: Regex,
    closed: Regex,
    en_tag: Regex,
}

impl Patterns {
    pub fn new(tables: &Tables) -> Result<Self> {
        let plain_word = format!(
            "(?![a-z](?![a-zà-ỹđ]))(?:ngh?|gh|gi|nh|kh|ph|th|tr|ch|qu|[bcdđghklmnprstvx])?[{VOWELS}]{{1,3}}(?:ng|nh|ch|[cmnpt])?"
        );
        Ok(Self {
            syllable: Regex::new(concat!(
                "^(?:(?P<onset>tʃ|t̪|[bɗzɣxhklmnŋɲpfɹstv])?(?P<glide>w)?[ˈˌ]?",
                "(?P<nucleus>iə|iɛ|uə|yə|aː|əː|əɪ|e-|[aəɛeioɔuy])",
                "(?P<tone>[ɜ12456])?",
                "(?P<coda>t̪|[pckmnŋɲwj])?)$"
            ))?,
            final_mark: Regex::new(r#"([.!?…]+)[\s"'”’»)\]]*$"#)?,
            vietnamese: Regex::new("[À-ỹ]")?,
            marked_word: Regex::new(r"[^\W\d_]*[^\x00-\x7f\W\d_][^\W\d_]*")?,
            plain: Lookaround::new(&format!("^(?:{plain_word}(?:[,:;]? {plain_word})*[.!?]?)$"))?,
            two_capitals: Regex::new(r"[^\W\d_a-zà-ỹđ]{2}")?,
            bare_vowel: Lookaround::new("(?<!q)uơ(?=[cimnptu])|ưo")?,
            bare_syllable: Regex::new(&format!("^(?:{})$", tables.bare_syllable))?,
            english_candidate: Regex::new("[A-Za-z][a-z'’]+")?,
            letters: Regex::new(r"[^\W\d_]+")?,
            qu_gi: Regex::new("^(?:qu|gi)[aăâeêoôơuưy]")?,
            closed: Regex::new("(?:ch|[cpt])$")?,
            en_tag: Regex::new("</?en>")?,
        })
    }
}

fn bare(word: &str) -> &str {
    word.trim_matches(|c| PUNCT.contains(c))
}

impl Frontend {
    /// Spell out numbers, dates, units and abbreviations.
    pub(super) fn normalize(&self, text: &str) -> String {
        let p = &self.patterns;
        let mark = p
            .final_mark
            .captures(text)
            .map(|m| ['?', '!'].into_iter().find(|&c| m[1].contains(c)));
        let mark = mark.flatten();
        let text = self.rules.expand(&text.nfc().collect::<String>());
        if text.is_empty() {
            return String::new();
        }
        let vietnamese = p.vietnamese.is_match(&text);
        let lead = if vietnamese {
            ""
        } else if self.is_english_text(&text) {
            "this is the house, "
        } else {
            "đấy "
        };
        let plain = if vietnamese { self.plain(&text) } else { None };
        let mut norm =
            plain.unwrap_or_else(|| self.normalizer.normalize(&format!("{lead}{text}"), true));
        if !lead.is_empty() {
            let prefix = lead.trim_end_matches([' ', ',']);
            let rest = norm.strip_prefix(prefix).unwrap_or(&norm);
            norm = rest
                .trim_start_matches([' ', '.', ',', '!', '?'])
                .to_string();
        }
        let norm = self.rules.repair(&text, norm);
        let mut norm = p
            .marked_word
            .replace_all(&norm, |m: &regex::Captures| self.repair_tone_mark(&m[0]))
            .into_owned();
        // sea-g2p ends short texts with a full stop, but a question keeps its mark.
        if let Some(mark) = mark.filter(|_| norm.ends_with('.')) {
            norm.pop();
            norm.push(mark);
        }
        norm
    }

    /// What sea-g2p's normalizer makes of plain words; `None` if it may have more to do.
    fn plain(&self, text: &str) -> Option<String> {
        let low = text.to_lowercase();
        if !self.patterns.plain.is_match(&low).unwrap_or(false)
            || self.patterns.two_capitals.is_match(text)
        {
            return None;
        }
        let mut low = low.replace([':', ';'], ",");
        let last = low.chars().last()?;
        if "!?".contains(last) && low.matches(' ').count() < 4 {
            low.pop();
            low.push('.');
        } else if !".!?".contains(last) {
            low.push('.');
        }
        Some(low)
    }

    /// No Vietnamese letter, an English function word, and enough words that are no syllable.
    fn is_english_text(&self, text: &str) -> bool {
        let words: Vec<String> = self
            .patterns
            .english_candidate
            .find_iter(text)
            .map(|m| m.as_str().to_lowercase().replace('’', "'"))
            .collect();
        let foreign = words
            .iter()
            .filter(|w| !self.patterns.bare_syllable.is_match(w))
            .count();
        words.iter().any(|w| self.tables.english_words.contains(w)) && 4 * foreign >= words.len()
            || words.iter().any(|w| self.tables.english_maybe.contains(w))
                && 2 * foreign >= words.len()
    }

    /// sea-g2p's phonemes with `prefer_vi`: a lone word that both languages have is Vietnamese.
    fn convert(&self, text: &str) -> String {
        let phones = self.g2p.phonemize(text);
        let words: Vec<&str> = text
            .split_whitespace()
            .map(bare)
            .filter(|w| !w.is_empty())
            .collect();
        let [word] = words[..] else { return phones };
        let lower = word.to_lowercase();
        if self.g2p.dict.lookup_merged(&lower).is_some() {
            return phones;
        }
        match self.g2p.dict.lookup_common(&lower) {
            Some((vi, _)) if !vi.is_empty() => {
                let vi = vi.replace("<en>", "");
                phones.replacen(bare(&phones), vi.trim(), 1)
            }
            _ => phones,
        }
    }

    /// Correct a tone mark that is typed on the wrong vowel or forgotten.
    fn repair_tone_mark(&self, word: &str) -> String {
        let p = &self.patterns;
        let readable = |w: &str| p.syllable.is_match(&self.convert(w));

        let letters: Vec<char> = word.nfd().collect();
        let mut marks: String = letters.iter().filter(|c| TONE_MARKS.contains(c)).collect();
        let typed: String = letters
            .iter()
            .filter(|c| !TONE_MARKS.contains(c))
            .copied()
            .nfc()
            .collect();
        let bare = p.bare_vowel.replace_all(&typed, "ươ").into_owned();
        // In "qu" and "gi" before a vowel, the second letter is not a vowel itself.
        let first = if p.qu_gi.is_match(&bare) { 2 } else { 0 };
        if marks.is_empty() && p.closed.is_match(&bare) {
            marks.push(if self.tables.dotted.contains(&bare) {
                '\u{0323}'
            } else {
                '\u{0301}'
            });
        } else {
            let misplaced = || {
                first > 0
                    && word
                        .chars()
                        .nth(1)
                        .is_some_and(|c| "íìỉĩịúùủũụ".contains(c))
            };
            if marks.chars().count() > 1
                || bare == typed && (marks.is_empty() || readable(word) && !misplaced())
            {
                return word.to_string();
            }
        }
        let chars: Vec<char> = bare.chars().collect();
        for (i, &letter) in chars.iter().enumerate() {
            if i < first || !"aăâeêioôơuưy".contains(letter) {
                continue;
            }
            let head: String = chars[..=i].iter().collect();
            let tail: String = chars[i + 1..].iter().collect();
            let moved: String = format!("{head}{marks}{tail}").nfc().collect();
            if readable(&moved) {
                return moved;
            }
        }
        word.to_string()
    }

    /// Phonemes of a word without diacritics if it can be a Vietnamese syllable, else empty.
    fn vietnamese_reading(&self, word: &str) -> String {
        let phones = self.convert(word);
        let ascii_word = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphabetic());
        if ascii_word && self.patterns.syllable.is_match(&phones) {
            phones
        } else {
            String::new()
        }
    }

    /// No diacritics, and most words cannot be Vietnamese.
    fn is_english(&self, text: &str) -> bool {
        let lower = text.to_lowercase();
        let words: Vec<&str> = self
            .patterns
            .letters
            .find_iter(&lower)
            .map(|m| m.as_str())
            .filter(|w| w.chars().any(|c| "aeiouy".contains(c) || !c.is_ascii()))
            .collect();
        let vietnamese = words
            .iter()
            .filter(|w| !self.vietnamese_reading(w).is_empty())
            .count();
        words.concat().is_ascii() && 2 * vietnamese < words.len()
    }

    /// The phonemes of every word; sea-g2p splits a name that it does not know.
    fn by_word(&self, words: &[&str], phones: &[String]) -> Option<Vec<String>> {
        if words.len() == phones.len() {
            return Some(phones.to_vec());
        }
        let counts: Vec<usize> = words
            .iter()
            .map(|w| {
                self.convert(&self.patterns.en_tag.replace_all(w, ""))
                    .split_whitespace()
                    .count()
            })
            .collect();
        if counts.iter().sum::<usize>() != phones.len() {
            return None;
        }
        let mut start = 0;
        Some(
            counts
                .iter()
                .map(|&n| {
                    start += n;
                    phones[start - n..start].join(" ")
                })
                .collect(),
        )
    }

    /// Undo English readings of Vietnamese words ("do", "bay") next to a foreign word.
    fn prefer_vietnamese(&self, norm: &str, ipa: String) -> String {
        let words: Vec<&str> = norm.split_whitespace().collect();
        let split: Vec<String> = ipa.split_whitespace().map(str::to_string).collect();
        let Some(mut phones) = self.by_word(&words, &split) else {
            return ipa;
        };
        let bare_words: Vec<&str> = words.iter().map(|w| bare(w)).collect();
        let replace_bare = |phone: &str, reading: &str| {
            let old = bare(phone);
            if old.is_empty() {
                phone.to_string()
            } else {
                phone.replace(old, reading)
            }
        };
        for (i, word) in bare_words.iter().enumerate() {
            if let Some(reading) = self.tables.readings.get(*word) {
                phones[i] = replace_bare(&phones[i], reading);
            }
        }
        let joined = phones.join(" ");
        let mut foreign = Vec::new();
        let mut inside = false;
        for (word, phone) in words.iter().zip(&phones) {
            inside = inside || word.contains("<en>");
            foreign.push(inside || !self.patterns.syllable.is_match(bare(phone)));
            inside = inside && !word.contains("</en>");
        }
        if foreign.iter().all(|&f| f)
            && (!LINKS.iter().any(|link| bare_words.contains(link)) || self.is_english(norm))
        {
            return joined;
        }
        let mut readings: Vec<String> = words
            .iter()
            .zip(&bare_words)
            .zip(&foreign)
            .map(|((w, b), &f)| {
                if f && !w.contains("en>") {
                    self.vietnamese_reading(b)
                } else {
                    String::new()
                }
            })
            .collect();
        for (i, &word) in bare_words.iter().enumerate() {
            let around = i.saturating_sub(1)..(i + 2).min(bare_words.len());
            let you_tube =
                bare_words.get(i + 1) == Some(&"you") && bare_words.get(i + 2) == Some(&"tube");
            if word == "do"
                && !you_tube
                && bare_words[around.clone()]
                    .iter()
                    .any(|w| ENGLISH_DO.contains(w))
            {
                readings[around].iter_mut().for_each(String::clear);
            }
        }
        let mut english = vec![false];
        english.extend(
            foreign
                .iter()
                .zip(&readings)
                .map(|(&f, r)| f && r.is_empty()),
        );
        english.push(false);
        for (i, reading) in readings.iter().enumerate() {
            let between_english = english[i] && english[i + 2] && !LINKS.contains(&bare_words[i]);
            let i_phone = bare_words[i] == "i" && english[i + 2];
            if !reading.is_empty() && !between_english && !i_phone {
                phones[i] = replace_bare(&phones[i], reading);
            }
        }
        phones.join(" ")
    }

    /// Phonemes of an already normalized sentence.
    pub(super) fn phonemize(&self, norm: &str) -> String {
        if norm.is_empty() {
            return String::new();
        }
        let ipa = self.prefer_vietnamese(norm, self.convert(norm));
        if norm.contains("sa pa") {
            ipa.replace("sˈaː pˈaː2", "sˈaː pˈaː")
        } else {
            ipa
        }
    }
}
