//! Phonemes to the token ids of the model.

use regex::Regex;

use super::Frontend;
use super::phonemes::PUNCT;

const FOREIGN_MAP: [(&str, &str); 21] = [
    ("tʃ", "ʧ"),
    ("dʒ", "ʤ"),
    ("eɪ", "A"),
    ("aɪ", "I"),
    ("oʊ", "O"),
    ("aʊ", "W"),
    ("ɔɪ", "Y"),
    ("əɪ", "A"),
    ("oːɹ", "ɔɹ"),
    ("ɜːɹ", "ɜɹ"),
    ("ɜː", "ɜɹ"),
    ("ɚ", "əɹ"),
    ("ɾ", "T"),
    ("əl", "ᵊl"),
    ("t̪", "t"),
    ("e-", "ɛ"),
    ("ʔ", "t"),
    ("ʐ", "ʒ"),
    ("ː", ""),
    ("r", "ɹ"),
    ("g", "ɡ"),
];

fn tone_of_mark(mark: &str) -> Option<&'static str> {
    Some(match mark {
        "" | "1" => "<ngang>",
        "2" => "<huyen>",
        "ɜ" => "<sac>",
        "4" => "<hoi>",
        "5" => "<nga>",
        "6" => "<nang>",
        _ => return None,
    })
}

pub struct TokenPatterns {
    glide: Regex,
    qui: Regex,
    uo: Regex,
    syllables: Regex,
}

impl TokenPatterns {
    pub fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            glide: Regex::new("[ˈˌ]o(aː|ɛ)")?,
            qui: Regex::new("^kwj")?,
            uo: Regex::new("uo([ɜ2456]?[ck])$")?,
            syllables: Regex::new("[^ˈˌ]*[ˈˌ][^ˈˌ]*")?,
        })
    }
}

impl Frontend {
    fn syllable_tokens(&self, body: &str) -> Option<Vec<String>> {
        let m = self.patterns.syllable.captures(body)?;
        let group = |name| m.name(name).map(|g| g.as_str());
        let mut nucleus = group("nucleus").unwrap_or_default();
        let mut coda = group("coda");
        if nucleus == "əɪ" {
            nucleus = "ə";
            coda = coda.or(Some("j"));
        }
        let mut tone = tone_of_mark(group("tone").unwrap_or(""))?;
        if coda.is_some_and(|c| ["p", "t̪", "c", "k"].contains(&c)) {
            tone = match tone {
                "<sac>" => "<sac_nhap>",
                "<nang>" => "<nang_nhap>",
                other => other,
            };
        }
        let mut out = Vec::new();
        if let Some(onset) = group("onset") {
            out.push(if onset == "tʃ" { "ʧ" } else { onset }.to_string());
        }
        if group("glide").is_some() {
            out.push("w".to_string());
        }
        out.push(tone.to_string());
        out.push(if nucleus == "e-" { "ĕ" } else { nucleus }.to_string());
        if let Some(coda) = coda {
            out.push(if coda == "t̪" {
                "-t".to_string()
            } else {
                format!("-{coda}")
            });
        }
        Some(out)
    }

    fn foreign_tokens(word: &str) -> Vec<String> {
        let mut word = word.to_string();
        for (from, to) in FOREIGN_MAP {
            word = word.replace(from, to);
        }
        word.chars()
            .filter(|&c| c != '-')
            .map(|c| match c {
                '1' | '2' | '4' | '5' | '6' => tone_of_mark(c.encode_utf8(&mut [0; 4]))
                    .unwrap_or_default()
                    .to_string(),
                other => other.to_string(),
            })
            .collect()
    }

    fn word_tokens(&self, body: &str) -> Vec<String> {
        // sea-g2p quirks: "hoạ" -> hˈoaː6, "qui" -> kwj, "giuộc" -> zˈuo6k
        let p = &self.token_patterns;
        let body = p.glide.replace_all(body, "w$1");
        let body = p.qui.replace(&body, "kwˈi");
        let body = p.uo.replace(&body, "uə$1");
        if let Some(tokens) = self.syllable_tokens(&body) {
            return tokens;
        }
        // Several glued syllables, at least one of them Vietnamese.
        if body.chars().any(|c| "2456".contains(c)) {
            let parts: Vec<&str> = p.syllables.find_iter(&body).map(|m| m.as_str()).collect();
            if parts.len() > 1 && parts.concat() == body {
                let syllables: Option<Vec<_>> = parts
                    .iter()
                    .map(|part| self.syllable_tokens(part))
                    .collect();
                if let Some(syllables) = syllables {
                    return syllables.concat();
                }
            }
        }
        Self::foreign_tokens(&body)
    }

    /// Ids of a normalized sentence, with BOS and EOS. Unknown tokens are skipped.
    pub(super) fn ids(&self, sentence: &str) -> Vec<i64> {
        let is_punct = |t: &str| !t.is_empty() && PUNCT.contains(t);
        let mut tokens: Vec<String> = Vec::new();
        for word in self.phonemize(sentence).split_whitespace() {
            let after_lead = word.trim_start_matches(|c| PUNCT.contains(c));
            let body = after_lead.trim_end_matches(|c| PUNCT.contains(c));
            let lead = &word[..word.len() - after_lead.len()];
            let tail = &after_lead[body.len()..];
            if !body.is_empty() && tokens.last().is_some_and(|last| !is_punct(last)) {
                tokens.push(" ".to_string());
            }
            tokens.extend(lead.chars().map(String::from));
            tokens.extend(self.word_tokens(body));
            tokens.extend(tail.chars().map(String::from));
        }
        let mut ids = vec![0];
        ids.extend(tokens.iter().filter_map(|t| self.vocab.get(t)));
        ids.push(0);
        ids
    }
}
