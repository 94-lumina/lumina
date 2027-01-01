//! The part of SentencePiece that `spm.model` needs: a unigram model with byte fallback and no
//! normalization of its own. The file is a protobuf message, `ModelProto`.

use std::collections::HashMap;

use crate::Result;

/// The marker a space is written as in a piece.
const SPACE: char = '\u{2581}';
/// What stands for a character no piece could name.
const UNKNOWN_TEXT: &str = " \u{2047} ";
/// How much less likely an unknown character is than the least likely piece.
const UNKNOWN_PENALTY: f32 = 10.0;

/// The kinds of piece the format numbers.
const NORMAL: u64 = 1;
const UNKNOWN: u64 = 2;
const CONTROL: u64 = 3;
const BYTE: u64 = 6;

struct Piece {
    text: String,
    score: f32,
    kind: u64,
}

pub struct Tokenizer {
    pieces: Vec<Piece>,
    ids: HashMap<String, u32>,
    /// The longest piece text can be cut into, in bytes.
    longest: usize,
    unknown_score: f32,
    bytes: [Option<u32>; 256],
}

impl Tokenizer {
    pub fn parse(file: &[u8]) -> Result<Self> {
        let mut pieces = Vec::new();
        let mut fields = Fields(file);
        while let Some((number, value)) = fields.next()? {
            if let (1, Value::Bytes(entry)) = (number, value) {
                pieces.push(piece(entry)?);
            }
        }
        let mut ids = HashMap::new();
        let mut bytes = [None; 256];
        let mut longest = 0;
        let mut least = 0.0f32;
        for (id, piece) in pieces.iter().enumerate() {
            let id = u32::try_from(id)?;
            ids.insert(piece.text.clone(), id);
            match piece.kind {
                NORMAL => {
                    longest = longest.max(piece.text.len());
                    least = least.min(piece.score);
                }
                BYTE => {
                    let written = piece.text.strip_prefix("<0x");
                    let written = written.and_then(|rest| rest.strip_suffix('>'));
                    let byte = u8::from_str_radix(written.unwrap_or_default(), 16)?;
                    bytes[usize::from(byte)] = Some(id);
                }
                _ => {}
            }
        }
        if pieces.is_empty() || bytes.iter().any(Option::is_none) {
            return Err("spm.model: not the expected kind of model".into());
        }
        Ok(Self {
            pieces,
            ids,
            longest,
            unknown_score: least - UNKNOWN_PENALTY,
            bytes,
        })
    }

    pub fn id(&self, piece: &str) -> Option<u32> {
        self.ids.get(piece).copied()
    }

    /// The likeliest cut of the text into pieces (Viterbi).
    pub fn encode(&self, text: &str) -> Vec<u32> {
        let words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let marked: String = words
            .iter()
            .flat_map(|word| [&SPACE.to_string(), *word].map(str::to_string))
            .collect();
        // For each end reached: the best score to it, where the last piece starts, and which
        // it is (None for an unknown character).
        let mut best: Vec<Option<(f32, usize, Option<u32>)>> = vec![None; marked.len() + 1];
        best[0] = Some((0.0, 0, None));
        for (start, first) in marked.char_indices() {
            let Some((so_far, ..)) = best[start] else {
                continue;
            };
            let mut offer = |end: usize, score: f32, id: Option<u32>| {
                if best[end].is_none_or(|(held, ..)| so_far + score > held) {
                    best[end] = Some((so_far + score, start, id));
                }
            };
            let mut named = false;
            for (offset, last) in marked[start..].char_indices() {
                let end = start + offset + last.len_utf8();
                if end - start > self.longest {
                    break;
                }
                let found = self.id(&marked[start..end]);
                if let Some(id) = found.filter(|&id| self.pieces[id as usize].kind == NORMAL) {
                    offer(end, self.pieces[id as usize].score, Some(id));
                    named |= offset == 0;
                }
            }
            if !named {
                offer(start + first.len_utf8(), self.unknown_score, None);
            }
        }
        let mut found = Vec::new();
        let mut end = marked.len();
        while let Some((_, start, id)) = best[end].filter(|_| end > 0) {
            match id {
                Some(id) => found.push(id),
                None => found.extend(
                    marked[start..end]
                        .bytes()
                        .rev()
                        .filter_map(|byte| self.bytes[usize::from(byte)]),
                ),
            }
            end = start;
        }
        found.reverse();
        found
    }

    pub fn decode(&self, ids: &[u32]) -> String {
        let mut text = String::new();
        // Bytes of one character come as several pieces.
        let mut bytes = Vec::new();
        for &id in ids {
            let Some(piece) = self.pieces.get(id as usize) else {
                continue;
            };
            if piece.kind == BYTE {
                let byte = self.bytes.iter().position(|&known| known == Some(id));
                bytes.extend(byte.map(|byte| byte as u8));
                continue;
            }
            text.push_str(&String::from_utf8_lossy(&bytes));
            bytes.clear();
            match piece.kind {
                CONTROL => {}
                UNKNOWN => text.push_str(UNKNOWN_TEXT),
                _ => text.extend(piece.text.chars().map(|c| if c == SPACE { ' ' } else { c })),
            }
        }
        text.push_str(&String::from_utf8_lossy(&bytes));
        // The marker before the first word.
        match text.strip_prefix(' ') {
            Some(rest) => rest.to_string(),
            None => text,
        }
    }
}

fn piece(entry: &[u8]) -> Result<Piece> {
    let mut piece = Piece {
        text: String::new(),
        score: 0.0,
        kind: NORMAL,
    };
    let mut fields = Fields(entry);
    while let Some((number, value)) = fields.next()? {
        match (number, value) {
            (1, Value::Bytes(text)) => piece.text = String::from_utf8(text.to_vec())?,
            (2, Value::Fixed(score)) => piece.score = f32::from_le_bytes(score),
            (3, Value::Number(kind)) => piece.kind = kind,
            _ => {}
        }
    }
    Ok(piece)
}

enum Value<'a> {
    Number(u64),
    Fixed([u8; 4]),
    Bytes(&'a [u8]),
    Other,
}

/// The fields of one protobuf message, as (number, value).
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let (taken, rest) = self
            .0
            .split_at_checked(count)
            .ok_or("spm.model is cut off")?;
        self.0 = rest;
        Ok(taken)
    }

    fn number(&mut self) -> Result<u64> {
        let mut number = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.take(1)?[0];
            number |= u64::from(byte & 127) << shift;
            if byte < 128 {
                return Ok(number);
            }
        }
        Err("spm.model: a number that does not end".into())
    }

    fn next(&mut self) -> Result<Option<(u64, Value<'a>)>> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let key = self.number()?;
        let value = match key & 7 {
            0 => Value::Number(self.number()?),
            1 => {
                self.take(8)?;
                Value::Other
            }
            2 => {
                let length = usize::try_from(self.number()?)?;
                Value::Bytes(self.take(length)?)
            }
            5 => {
                let mut four = [0; 4];
                four.copy_from_slice(self.take(4)?);
                Value::Fixed(four)
            }
            wire => return Err(format!("spm.model: wire type {wire}").into()),
        };
        Ok(Some((key >> 3, value)))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const NORMAL: u64 = 1;
    const UNKNOWN: u64 = 2;
    const CONTROL: u64 = 3;
    const USER: u64 = 4;
    const BYTE: u64 = 6;

    fn varint(mut value: u64, into: &mut Vec<u8>) {
        while value >= 128 {
            into.push(value as u8 | 128);
            value >>= 7;
        }
        into.push(value as u8);
    }

    /// A model file of these pieces, after `</s>` and `<unk>`, followed by the 256 bytes.
    pub fn file(pieces: &[(&str, f32, u64)]) -> Vec<u8> {
        let bytes: Vec<String> = (0..256).map(|byte| format!("<0x{byte:02X}>")).collect();
        let all = [("</s>", 0.0, CONTROL), ("<unk>", 0.0, UNKNOWN)]
            .into_iter()
            .chain(pieces.iter().copied())
            .chain(bytes.iter().map(|piece| (piece.as_str(), 0.0, BYTE)));
        let mut file = Vec::new();
        for (piece, score, kind) in all {
            let mut entry = vec![0x0A];
            varint(piece.len() as u64, &mut entry);
            entry.extend(piece.bytes());
            entry.push(0x15);
            entry.extend(score.to_le_bytes());
            entry.push(0x18);
            varint(kind, &mut entry);
            file.push(0x0A);
            varint(entry.len() as u64, &mut file);
            file.extend(entry);
        }
        // Another field of the message, which is passed over.
        file.extend([0x12, 0x02, 0x08, 0x01]);
        file
    }

    fn tokenizer() -> Tokenizer {
        Tokenizer::parse(&file(&[
            ("<sep>", 0.0, USER),
            ("▁", -3.0, NORMAL),
            ("a", -4.0, NORMAL),
            ("b", -4.0, NORMAL),
            ("▁ab", -2.0, NORMAL),
            ("▁a", -2.5, NORMAL),
            ("ba", -2.5, NORMAL),
        ]))
        .unwrap()
    }

    fn encoded(text: &str) -> Vec<u32> {
        tokenizer().encode(text)
    }

    fn of(pieces: &[&str]) -> Vec<u32> {
        let tokenizer = tokenizer();
        pieces.iter().map(|p| tokenizer.id(p).unwrap()).collect()
    }

    #[test]
    fn the_likeliest_pieces_are_taken_and_not_the_longest_first() {
        assert_eq!(encoded("ab"), of(&["▁ab"]));
        // "▁a" and "ba" are likelier together than "▁ab" and "a".
        assert_eq!(encoded("aba"), of(&["▁a", "ba"]));
    }

    #[test]
    fn spaces_are_marked_once_and_not_at_the_ends() {
        assert_eq!(encoded("  ab   b "), of(&["▁ab", "▁", "b"]));
        assert_eq!(encoded(""), Vec::<u32>::new());
    }

    #[test]
    fn a_character_without_a_piece_is_given_as_its_bytes() {
        assert_eq!(encoded("aé"), of(&["▁a", "<0xC3>", "<0xA9>"]));
    }

    #[test]
    fn pieces_are_put_together_into_text_again() {
        let tokenizer = tokenizer();
        let ids = of(&["▁ab", "▁a", "<0xC3>", "<0xA9>", "</s>"]);
        assert_eq!(tokenizer.decode(&ids), "ab aé");
        assert_eq!(tokenizer.decode(&of(&["▁a", "<unk>"])), "a \u{2047} ");
    }

    #[test]
    fn a_file_that_is_cut_off_is_refused() {
        let mut bytes = file(&[("a", -1.0, NORMAL)]);
        bytes.truncate(bytes.len() - 1);
        assert!(Tokenizer::parse(&bytes).is_err());
    }
}
