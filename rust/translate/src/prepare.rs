//! A port of the text handling of lumina-en2vi's `standalone.py`.

use std::sync::LazyLock;

use fancy_regex::{Captures, Regex};
use unicode_normalization::UnicodeNormalization;

use crate::{names::occurrences, tokenizer::Tokenizer, Result, STYLES};

const MAX_TOKENS: usize = 256;
const CONTEXT_LINES: usize = 2;

/// `{0}`, `{name}`, `%s`, `%1$s`, `<i>`, `</color>`, `[E]`, and a literal backslash-n.
const TOKEN_PATTERN: &str = r"\{[^{}]*\}|%(?:\d+\$)?[sd]|</?[a-zA-Z][^<>]*>|\[[A-Z0-9]+\]|\\n";

#[allow(clippy::expect_used)] // The patterns are fixed, and every test compiles them.
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a fixed pattern")
}

static TOKEN: LazyLock<Regex> = LazyLock::new(|| pattern(TOKEN_PATTERN));
static DASH: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\s*(?:[\x{2013}\x{2014}]+|(?<=\S)-{2,}|-{2,}(?!\S))\s*"));
static MASKED: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[(\d+)\]"));
static WRAPPED: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)^(<(\w+)[^<>]*>)(.*)(</\2>)$"));
static WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"[\p{L}\p{Nl}\p{No}]+"));
static LONE_I: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bi\b"));
/// A bracketed description, which is not a placeholder such as `[E]`.
static SOUND: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"\([^()]*\)|(?!\[[A-Z0-9]+\])\[[^\[\]]*\]"));

/// A line as the model is to be given it, and what is put back around its answer.
pub struct Line {
    pub ids: Vec<u32>,
    /// The markup taken out, in the order it was numbered.
    tokens: Vec<String>,
    /// Tags around the whole line.
    prefix: String,
    suffix: String,
}

impl Line {
    /// The translation with the markup and the names in place, or None when the model lost
    /// or repeated one of them.
    pub fn finish(&self, output: &str) -> Option<String> {
        let output = if self.tokens.is_empty() {
            output.to_string()
        } else {
            unmask(output, &self.tokens)?
        };
        Some(format!("{}{output}{}", self.prefix, self.suffix))
    }
}

/// `names` are left as they are. None: the line has nothing to translate.
pub fn prepare(
    tokenizer: &Tokenizer,
    text: &str,
    style: &str,
    previous: &[String],
    names: &[String],
) -> Result<Option<Line>> {
    let tag = format!("<{style}>");
    let (true, Some(tag)) = (STYLES.contains(&style), tokenizer.id(&tag)) else {
        return Err(format!("unknown style: {style}").into());
    };
    if !without_tokens(&without(text, names))
        .chars()
        .any(char::is_alphabetic)
    {
        return Ok(None);
    }
    let (mut text, mut prefix, mut suffix) = (text.to_string(), String::new(), String::new());
    while let Some((open, inner, close)) = wrapped(&text)? {
        prefix.push_str(&open);
        suffix.insert_str(0, &close);
        text = inner;
    }

    let (masked, tokens) = mask(&text, names);

    let sep = tokenizer.id("<sep>").ok_or("spm.model has no <sep>")?;
    let eos = tokenizer.id("</s>").ok_or("spm.model has no </s>")?;
    let current = tokenizer.encode(&normalize(&soften_capitals(&masked)));
    let mut earlier: Vec<Vec<u32>> = previous[previous.len().saturating_sub(CONTEXT_LINES)..]
        .iter()
        .map(|line| tokenizer.encode(&normalize(&without_tokens(line))))
        .collect();
    let room = MAX_TOKENS - 2;
    let length = |earlier: &[Vec<u32>]| earlier.iter().map(|line| line.len() + 1).sum::<usize>();
    while !earlier.is_empty() && length(&earlier) + current.len() > room {
        earlier.remove(0);
    }
    let mut ids = vec![tag];
    for line in earlier {
        ids.extend(line);
        ids.push(sep);
    }
    ids.extend(&current[..current.len().min(room)]);
    ids.push(eos);
    Ok(Some(Line {
        ids,
        tokens,
        prefix,
        suffix,
    }))
}

fn without(text: &str, names: &[String]) -> String {
    let mut rest = text.to_string();
    for (start, end) in occurrences(text, names).into_iter().rev() {
        rest.replace_range(start..end, "");
    }
    rest
}

/// The markup and the names replaced by [1], [2], ... in the order they stand.
fn mask(text: &str, names: &[String]) -> (String, Vec<String>) {
    let mut spans: Vec<(usize, usize)> = TOKEN
        .find_iter(text)
        .filter_map(|found| found.ok().map(|found| (found.start(), found.end())))
        .collect();
    for (start, end) in occurrences(text, names) {
        if spans.iter().all(|&(a, b)| end <= a || start >= b) {
            spans.push((start, end));
        }
    }
    spans.sort_unstable();
    let mut masked = String::new();
    let mut tokens = Vec::new();
    let mut after = 0;
    for (start, end) in spans {
        tokens.push(text[start..end].to_string());
        masked.push_str(&text[after..start]);
        masked.push_str(&format!("[{}]", tokens.len()));
        after = end;
    }
    masked.push_str(&text[after..]);
    (masked, tokens)
}

fn without_tokens(text: &str) -> String {
    TOKEN.replace_all(text, "").into_owned()
}

/// (the opening tag, what is inside, the closing tag) when one pair holds the whole line.
fn wrapped(text: &str) -> Result<Option<(String, String, String)>> {
    let Some(found) = WRAPPED.captures(text)? else {
        return Ok(None);
    };
    let group = |index| found.get(index).map_or("", |part| part.as_str());
    let (open, name, inner, close) = (group(1), group(2), group(3), group(4));
    // `<b>one</b> and <b>two</b>` is not one pair around the line.
    let again = Regex::new(&format!(r"</?{}\b", fancy_regex::escape(name)))?;
    if again.is_match(inner)? {
        return Ok(None);
    }
    Ok(Some((open.into(), inner.into(), close.into())))
}

/// The tokens back in place, or None when the model lost or repeated one.
fn unmask(output: &str, tokens: &[String]) -> Option<String> {
    let mut parts = Vec::new();
    let mut numbers = Vec::new();
    let mut after = 0;
    for found in MASKED.captures_iter(output) {
        let found = found.ok()?;
        let whole = found.get(0)?;
        parts.push(output[after..whole.start()].to_string());
        numbers.push(found[1].parse::<usize>().ok()?);
        after = whole.end();
    }
    parts.push(output[after..].to_string());
    let mut sorted = numbers.clone();
    sorted.sort_unstable();
    if !sorted.into_iter().eq(1..=tokens.len()) {
        return None;
    }
    let mut text = String::new();
    for (index, number) in numbers.iter().enumerate() {
        let token = &tokens[number - 1];
        text.push_str(&parts[index]);
        if token.starts_with("</") {
            text.truncate(text.trim_end().len());
        } else if token.starts_with('<') {
            parts[index + 1] = parts[index + 1].trim_start().to_string();
        }
        text.push_str(token);
    }
    text.push_str(parts.last()?);
    Some(text)
}

/// The spelling and punctuation the model was trained on.
pub fn normalize(text: &str) -> String {
    let mut straight = String::new();
    for character in text.nfc() {
        match character {
            '\u{201c}' | '\u{201d}' => straight.push('"'),
            '\u{2018}' | '\u{2019}' => straight.push('\''),
            '\u{2026}' => straight.push_str("..."),
            '\u{200b}' | '\u{feff}' => {}
            other => straight.push(other),
        }
    }
    let spaced = single_spaces(&straight);
    let dashed = DASH.replace_all(&spaced, |found: &Captures<'_, str>| {
        let (start, end) = found
            .get(0)
            .map_or((0, 0), |dash| (dash.start(), dash.end()));
        let before = spaced[..start].chars().next_back();
        let after = spaced[end..].chars().next();
        let dash = match (before, after) {
            (None, None) => "",
            (None, Some(_)) => "- ",
            (Some(_), None) => "-",
            (Some(a), Some(b)) if a.is_numeric() && b.is_numeric() => "-",
            _ => " - ",
        };
        dash.to_string()
    });
    single_spaces(&dashed)
}

fn single_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A line all in capitals reads as noise to the model: put it in sentence case.
pub fn soften_capitals(text: &str) -> String {
    let bare = TOKEN.replace_all(text, " ");
    let words: Vec<&str> = WORD
        .find_iter(&*bare)
        .filter_map(|found| Some(found.ok()?.as_str()))
        .collect();
    let shouted =
        |word: &&str| word.chars().any(char::is_uppercase) && !word.chars().any(char::is_lowercase);
    let all = !words.is_empty() && words.iter().all(shouted);
    if !(all && (words.len() > 1 || words[0].chars().count() > 3)) {
        return text.to_string();
    }
    let lowered = text.to_lowercase();
    let lowered = LONE_I.replace_all(&lowered, "I");
    let mut capital_made = false;
    lowered
        .chars()
        .map(|letter| {
            if !capital_made && letter.is_alphabetic() {
                capital_made = true;
                letter.to_uppercase().collect::<String>()
            } else {
                letter.to_string()
            }
        })
        .collect()
}

/// The line without the sounds it describes; empty when nothing said is left.
pub fn without_sounds(text: &str) -> String {
    let rest = single_spaces(&SOUND.replace_all(text, " "));
    if rest.chars().any(char::is_alphanumeric) {
        rest
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokenizer::tests::file;

    #[test]
    fn punctuation_and_spaces_are_made_as_in_training() {
        assert_eq!(
            normalize("“It’s  over,” he said…"),
            "\"It's over,\" he said..."
        );
        assert_eq!(normalize("\u{feff}Wait—what?"), "Wait - what?");
        assert_eq!(normalize("— Run."), "- Run.");
        assert_eq!(normalize("I was--"), "I was-");
        assert_eq!(normalize("pages 3–5"), "pages 3-5");
        assert_eq!(normalize("--force"), "--force");
        assert_eq!(normalize("a\u{301}"), "\u{e1}");
    }

    #[test]
    fn a_line_all_in_capitals_is_put_in_sentence_case() {
        assert_eq!(
            soften_capitals("THE GATE IS SEALED."),
            "The gate is sealed."
        );
        assert_eq!(soften_capitals("NOW I SEE."), "Now I see.");
        assert_eq!(soften_capitals("HELLO"), "Hello");
        // A short word alone may be a name of a key.
        assert_eq!(soften_capitals("HP"), "HP");
        assert_eq!(soften_capitals("The NPC."), "The NPC.");
        assert_eq!(soften_capitals("PRESS [E] NOW"), "Press [e] now");
    }

    #[test]
    fn sound_descriptions_are_taken_out_and_placeholders_stay() {
        assert_eq!(without_sounds("(Coughs) Who's there?"), "Who's there?");
        assert_eq!(without_sounds("[Door slams]"), "");
        assert_eq!(without_sounds("- (sighs)"), "");
        assert_eq!(without_sounds("Press [E] to open."), "Press [E] to open.");
        assert_eq!(
            without_sounds("{name}, wait [gasps] here."),
            "{name}, wait here."
        );
    }

    /// Every character is a byte piece, so the text the model would see can be read back.
    fn tokenizer() -> Tokenizer {
        let named = [
            "<neutral>",
            "<casual>",
            "<formal>",
            "<rough>",
            "<epic>",
            "<older_male>",
            "<younger_to_male>",
            "<sep>",
        ];
        let mut pieces = named.map(|piece| (piece, 0.0, 4)).to_vec();
        pieces.push(("\u{2581}", -1.0, 1));
        Tokenizer::parse(&file(&pieces)).unwrap()
    }

    fn line(text: &str, previous: &[&str]) -> Option<Line> {
        let previous: Vec<String> = previous.iter().map(ToString::to_string).collect();
        prepare(&tokenizer(), text, "casual", &previous, &[]).unwrap()
    }

    fn keeping(text: &str, names: &[&str]) -> Option<Line> {
        let names: Vec<String> = names.iter().map(ToString::to_string).collect();
        prepare(&tokenizer(), text, "casual", &[], &names).unwrap()
    }

    fn given(text: &str, previous: &[&str]) -> String {
        let ids = line(text, previous).unwrap().ids;
        let tokenizer = tokenizer();
        let tag = tokenizer.id("<casual>").unwrap();
        let sep = tokenizer.id("<sep>").unwrap();
        assert_eq!((ids[0], ids[ids.len() - 1]), (tag, 0));
        ids[1..ids.len() - 1]
            .split(|&id| id == sep)
            .map(|part| tokenizer.decode(part))
            .collect::<Vec<_>>()
            .join("|")
    }

    #[test]
    fn the_two_lines_before_come_first_without_their_markup() {
        // Each part is marked as the start of a word, so a byte fallback shows it as it is.
        assert_eq!(given("c", &[]), "c");
        assert_eq!(given("d", &["a", "<i>b</i>", "c"]), "b|c|d");
    }

    #[test]
    fn a_long_line_gives_up_the_oldest_lines_and_then_its_end() {
        let long = "x".repeat(200);
        let older = "y".repeat(100);
        assert_eq!(given(&long, &["z", &older]), long.clone());
        assert_eq!(line(&"x".repeat(400), &["z"]).unwrap().ids.len(), 256);
    }

    #[test]
    fn markup_is_numbered_for_the_model_and_put_back() {
        assert_eq!(given("Press [E] or %s.", &[]), "Press [1] or [2].");
        let made = line("Press [E] or %s.", &[]).unwrap();
        assert_eq!(
            made.finish("Bấm [1] hoặc [2].").unwrap(),
            "Bấm [E] hoặc %s."
        );
        // One lost or repeated: there is no translation with the markup whole.
        assert_eq!(made.finish("Bấm [1] hoặc [1]."), None);
        let tags = line("Hit <b>him</b> now", &[]).unwrap();
        assert_eq!(
            tags.finish("Đánh [1] hắn [2] ngay").unwrap(),
            "Đánh <b>hắn</b> ngay"
        );
    }

    #[test]
    fn tags_around_the_whole_line_never_reach_the_model() {
        assert_eq!(given("<i><b>Run!</b></i>", &[]), "Run!");
        let made = line("<i><b>Run!</b></i>", &[]).unwrap();
        assert_eq!(made.finish("Chạy!").unwrap(), "<i><b>Chạy!</b></i>");
    }

    #[test]
    fn a_line_without_a_letter_is_not_given_to_the_model() {
        assert!(line("...", &[]).is_none());
        assert!(line("{0} [E] 12", &[]).is_none());
    }

    #[test]
    fn names_are_numbered_as_markup_is_and_put_back() {
        let made = keeping("Take [E] to Aldren the Bold.", &["Aldren the Bold"]).unwrap();
        assert_eq!(
            made.finish("Đưa [1] cho [2].").unwrap(),
            "Đưa [E] cho Aldren the Bold."
        );
        // Names alone leave nothing to translate.
        assert!(keeping("Aldren!", &["Aldren"]).is_none());
    }

    #[test]
    fn a_style_the_model_does_not_know_is_refused() {
        assert!(prepare(&tokenizer(), "Hi.", "poetic", &[], &[]).is_err());
    }
}
