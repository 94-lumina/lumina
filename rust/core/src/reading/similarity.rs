//! difflib.SequenceMatcher without junk rules, on characters.

use std::collections::HashMap;

/// Length of `b` from which autojunk applies.
const AUTOJUNK_FROM: usize = 200;

/// `size` characters of `a` from `a` equal those of `b` from `b`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub a: usize,
    pub b: usize,
    pub size: usize,
}

/// get_matching_blocks(). With `autojunk`, characters common in a long `b` start no match.
pub fn matching_blocks(a: &[char], b: &[char], autojunk: bool) -> Vec<Block> {
    let mut places: HashMap<char, Vec<usize>> = HashMap::new();
    for (index, &character) in b.iter().enumerate() {
        places.entry(character).or_default().push(index);
    }
    if autojunk && b.len() >= AUTOJUNK_FROM {
        let most = b.len() / 100 + 1;
        places.retain(|_, found| found.len() <= most);
    }
    let mut pending = vec![(0, a.len(), 0, b.len())];
    let mut found = Vec::new();
    while let Some((a_low, a_high, b_low, b_high)) = pending.pop() {
        let block = longest(a, b, &places, (a_low, a_high), (b_low, b_high));
        if block.size == 0 {
            continue;
        }
        if a_low < block.a && b_low < block.b {
            pending.push((a_low, block.a, b_low, block.b));
        }
        let (a_end, b_end) = (block.a + block.size, block.b + block.size);
        if a_end < a_high && b_end < b_high {
            pending.push((a_end, a_high, b_end, b_high));
        }
        found.push(block);
    }
    found.sort_by_key(|block| (block.a, block.b));
    let mut joined: Vec<Block> = Vec::with_capacity(found.len() + 1);
    for block in found {
        match joined.last_mut() {
            Some(last) if last.a + last.size == block.a && last.b + last.size == block.b => {
                last.size += block.size;
            }
            _ => joined.push(block),
        }
    }
    joined.push(Block {
        a: a.len(),
        b: b.len(),
        size: 0,
    });
    joined
}

/// find_longest_match(): the first longest block, then grown over junk characters' places.
fn longest(
    a: &[char],
    b: &[char],
    places: &HashMap<char, Vec<usize>>,
    (a_low, a_high): (usize, usize),
    (b_low, b_high): (usize, usize),
) -> Block {
    let mut best = Block {
        a: a_low,
        b: b_low,
        size: 0,
    };
    // Length of the block ending at each place of b, for the previous character of a.
    let mut lengths: HashMap<usize, usize> = HashMap::new();
    for (i, character) in a.iter().enumerate().take(a_high).skip(a_low) {
        let mut next = HashMap::new();
        for &j in places.get(character).map_or(&[][..], Vec::as_slice) {
            if j < b_low {
                continue;
            }
            if j >= b_high {
                break;
            }
            let size = j
                .checked_sub(1)
                .and_then(|k| lengths.get(&k))
                .map_or(1, |&n| n + 1);
            next.insert(j, size);
            if size > best.size {
                best = Block {
                    a: i + 1 - size,
                    b: j + 1 - size,
                    size,
                };
            }
        }
        lengths = next;
    }
    while best.a > a_low && best.b > b_low && a[best.a - 1] == b[best.b - 1] {
        best = Block {
            a: best.a - 1,
            b: best.b - 1,
            size: best.size + 1,
        };
    }
    while best.a + best.size < a_high
        && best.b + best.size < b_high
        && a[best.a + best.size] == b[best.b + best.size]
    {
        best.size += 1;
    }
    best
}

/// ratio(): twice the characters in common over the characters of both.
pub fn ratio(a: &[char], b: &[char], autojunk: bool) -> f64 {
    let total = a.len() + b.len();
    if total == 0 {
        return 1.0;
    }
    let common: usize = matching_blocks(a, b, autojunk)
        .iter()
        .map(|block| block.size)
        .sum();
    2.0 * common as f64 / total as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(text: &str) -> Vec<char> {
        text.chars().collect()
    }

    fn block(a: usize, b: usize, size: usize) -> Block {
        Block { a, b, size }
    }

    #[test]
    fn blocks_are_those_of_difflib() {
        let found = matching_blocks(&chars("abxcd"), &chars("abcd"), true);
        assert_eq!(found, [block(0, 0, 2), block(3, 2, 2), block(5, 4, 0)]);
        assert_eq!(ratio(&chars("qabxcd"), &chars("abycdf"), true), 2.0 / 3.0);
        assert_eq!(ratio(&[], &[], true), 1.0);
    }

    #[test]
    fn common_characters_of_a_long_text_are_junk_only_with_autojunk() {
        let a = chars(&"the quick brown fox ".repeat(3));
        let b = chars(&format!("{}abcdefghij ", "e".repeat(5)).repeat(20));
        assert_eq!(ratio(&a, &b, true), 0.0);
        assert_eq!(ratio(&a, &b, false), 0.157_894_736_842_105_25);
    }
}
