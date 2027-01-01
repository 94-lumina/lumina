//! Commas where the voice would breathe, a port of `add_pauses` in `phrasing.py`.

use unicode_normalization::UnicodeNormalization;

use super::Frontend;

const BEFORE: usize = 3; // syllables that the network sees before the place
const AFTER: usize = 4; // and after it
const START: usize = 0;
const END: usize = 1;
const OTHER: usize = 2;
const FAR: usize = 20; // a pause further back than this counts as this far
const SHORTEST: usize = 3; // syllables of a phrase that begins or ends with an added pause
const HASHES: u64 = 7; // bits per pair in the filter of the pairs that belong together
const SURELY_NOT: f32 = 2.0;
const MARKS: &str = ",.;:!?…—";
const TONES: [char; 5] = ['\u{0300}', '\u{0301}', '\u{0303}', '\u{0309}', '\u{0323}'];

/// One spelling for "hóa" and "hoá": the tone mark goes to the end of the word.
fn spelling(word: &str) -> String {
    let letters: Vec<char> = word.to_lowercase().nfd().collect();
    let tone: String = letters.iter().filter(|c| TONES.contains(c)).collect();
    let bare: String = letters
        .iter()
        .filter(|c| !TONES.contains(c))
        .copied()
        .nfc()
        .collect();
    bare + &tone
}

fn crc32(data: &[u8], initial: u32) -> u64 {
    let mut hasher = crc32fast::Hasher::new_with_initial(initial);
    hasher.update(data);
    u64::from(hasher.finalize())
}

/// `x` times the rows `first..` of `matrix`.
fn times(x: &[f32], matrix: &[Vec<f32>], first: usize) -> Vec<f32> {
    let mut out = vec![0.0; matrix[first].len()];
    for (&value, row) in x.iter().zip(&matrix[first..]) {
        out.iter_mut().zip(row).for_each(|(o, &w)| *o += value * w);
    }
    out
}

fn add(left: &mut [f32], right: &[f32]) {
    left.iter_mut().zip(right).for_each(|(l, r)| *l += r);
}

impl Frontend {
    fn belong_together(&self, first: &str, second: &str) -> bool {
        let digits = &self.tables.digits;
        if digits.contains(&first.to_lowercase()) && digits.contains(&second.to_lowercase()) {
            return true;
        }
        let pair = format!("{} {}", spelling(first), spelling(second));
        let size = 8 * self.tables.pairs.len() as u64;
        let (start, step) = (crc32(pair.as_bytes(), 0), crc32(pair.as_bytes(), 1) | 1);
        (0..HASHES).all(|k| {
            let bit = (start + k * step) % size;
            self.tables.pairs[(bit >> 3) as usize] >> (bit & 7) & 1 == 1
        })
    }

    /// The words after which to add a pause.
    fn find_pauses(&self, words: &[&str], column: usize, limit: f32) -> Vec<usize> {
        let m = &self.tables;
        let n = words.len();
        let bare: Vec<String> = words
            .iter()
            .map(|w| {
                w.replace("<en>", "")
                    .replace("</en>", "")
                    .trim_matches(|c| MARKS.contains(c))
                    .to_string()
            })
            .collect();
        let mut open = 0i32;
        let english: Vec<bool> = words
            .iter()
            .map(|w| {
                open += w.matches("<en>").count() as i32 - w.matches("</en>").count() as i32;
                open != 0
            })
            .collect();
        let mut marked: Vec<bool> = words
            .iter()
            .map(|w| w.chars().last().is_some_and(|c| MARKS.contains(c)))
            .collect();
        let mut ends: Vec<bool> = words.iter().map(|w| w.ends_with(['.', '!', '?'])).collect();
        marked[n - 1] = true;
        ends[n - 1] = true;

        let mut rows = vec![START; BEFORE - 1];
        rows.extend(
            bare.iter()
                .map(|w| m.words.get(&spelling(w)).copied().unwrap_or(OTHER)),
        );
        rows.extend([END; AFTER]);
        let size = m.vectors[0].len();
        let split = (BEFORE + 1) * size;
        let unknown_words: Vec<f32> = m.vectors[OTHER].repeat(AFTER - 1);
        let unknown = times(&unknown_words, &m.mix, split);

        let score = |h: &[f32]| {
            h.iter()
                .zip(&m.out)
                .map(|(&v, row)| v.max(0.0) * row[column])
                .sum::<f32>()
                + m.out_bias[column]
        };

        let mut pauses = Vec::new();
        let (mut since, mut first) = (0usize, FAR);
        for i in 0..n - 1 {
            since += 1;
            if !marked[i] {
                if since < SHORTEST || english[i] || self.belong_together(&bare[i], &bare[i + 1]) {
                    continue;
                }
                let x: Vec<f32> = rows[i..i + BEFORE + AFTER]
                    .iter()
                    .flat_map(|&r| m.vectors[r].iter().copied())
                    .collect();
                let mut h = times(&x[..split], &m.mix, 0);
                add(&mut h, &m.bias);
                add(&mut h, &m.last[since.min(FAR) - 1 + first]);
                let mut early = h.clone();
                add(&mut early, &unknown);
                add(&mut early, &m.next[0]);
                if score(&early) < limit - SURELY_NOT {
                    continue;
                }
                let mark = (1..AFTER)
                    .find(|&k| marked[(i + k).min(n - 1)])
                    .unwrap_or(0);
                if mark > 0 && mark < SHORTEST {
                    continue;
                }
                add(&mut h, &times(&x[split..], &m.mix, split));
                let ending = mark > 0 && ends[(i + mark).min(n - 1)];
                add(&mut h, &m.next[mark + if ending { AFTER - 1 } else { 0 }]);
                if score(&h) < limit {
                    continue;
                }
                pauses.push(i);
            }
            since = 0;
            first = 0;
        }
        pauses
    }

    /// The normalized sentence with a comma wherever the voice would probably pause.
    pub(super) fn add_pauses(&self, sentence: &str, voice: &str) -> String {
        let words: Vec<&str> = sentence.split_whitespace().collect();
        let pause = self
            .tables
            .voices
            .get(voice)
            .and_then(|v| Some((v.column, v.limit?)));
        let Some((column, limit)) = pause else {
            return sentence.to_string();
        };
        if words.is_empty() {
            return sentence.to_string();
        }
        let pauses = self.find_pauses(&words, column, limit);
        words
            .iter()
            .enumerate()
            .map(|(i, w)| {
                if pauses.contains(&i) {
                    format!("{w},")
                } else {
                    w.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}
