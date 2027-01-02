Status: done 2027-01-02; tried and accepted by the owner.

# Translating English subtitles into Vietnamese

The model is [lumina-en2vi](https://github.com/94-lumina/lumina-en2vi), the team's own. **The
quality of the translation is that project's matter:** wrong translations are reported there;
nothing here measures or repairs them. Here the model only has to be given what it expects.

## What the user gets

- "Dịch sang tiếng Việt" (settings, "Màn hình") translates. It is there while the subtitle
  language is English, and is off at first. Switching it on ticks "Bản dịch"; that tick only
  says whether the translation goes over the game, so it can be unticked to hear it alone.
  "Sub gốc" and "Bản dịch" choose what goes there.
- The main window, the popup and the history show the translation under the line.
- With "Đọc phụ đề thành tiếng" on, the translation is read ([speech](speech.md)).
- Names and the user's own words are kept as they are (below).
- The speaking style (seven, which word the speakers use for each other) is kept **per
  profile**, as each game has its own tone; `profiles.json`, `styles`.
- `result.txt` has the English with the translation under each line. A line is held back while
  its translation is on the way, so that the order stays; the words at its end are English.

## Words not translated

Names, and words the user adds, are left as they are ("Từ không dịch", on at first; per
profile). An entry in small letters matches however the word is written; one with a capital
matches as it stands or all in capitals, never in small letters (a character "Hope" leaves
"I hope so" alone). The model takes what is kept for a name: kept verbs or adjectives may give
a poor sentence.

- Seen as a name: capital words inside a sentence, with "of", "the", "de", "von", "van", "du"
  between them ("Aldren the Bold" is one name). A short list of words written with a capital
  anyway (titles, days, months...) is not; `names.rs`.
- The first word of a sentence tells nothing, and a name it may have cut in two is not taken.
  A name already known is kept wherever it stands.
- Shouted lines and labels ("Start New Game") teach nothing.
- A line keeps the names it shows itself; they are **learned** only from the recorded text, so
  that a misreading put right is not kept.
- If the model loses a name's placeholder, the line is translated again without names.
- The user can add words and remove them; a removed one is blocked, never learned again, and
  can be taken back. `profiles.json`, `names`; a new profile has none, and deleting one takes
  them with it. "Mặc định" shares its list between all games without a profile of their own.

## When

- A line is asked for when it is first shown; the original does not wait for it. It is asked
  again only if its recorded text differs from the shown one, and that is not read a second
  time. Ticking the box translates what is on screen at once.
- The model is given the two lines before, **of the same area**; a gap of more than 10 s
  between two lines ends the scene. Choosing a window or another language forgets the scene.
- Sounds in brackets, `(Coughs)` or `[Door slams]`, are taken out before translating;
  placeholders such as `[E]` stay. A line with nothing else has no translation.
- A line that cannot be translated is shown as it was read and is not read aloud. A model that
  does not load is reported once, and tried again after unticking or choosing a window.

## Parts

    rust/translate  lumina-translate: the tokenizer, the text handling, the model
    rust/onnx       lumina-onnx: the one ONNX Runtime environment, shared with the voice
    rust/app        translator.rs: the translation's thread and the scene; history keeps the
                    translation of each subtitle

- `prepare.rs` is a port of the release's `standalone.py` (punctuation, capitals, markup
  numbered and put back). It changes only when that file does.
- `tokenizer.rs` reads `spm.model` itself (unigram, byte fallback, no normalization). The
  SentencePiece library would need a C++ build for this much. It was compared with that
  library on 20,000 made-up strings; they differ only where the text holds `▁` itself.
- `model.rs`: greedy decoding with a cache. The ids it uses are those of the release's
  `config.json`, and are written into the code.
- One thread; a line takes a few tens of milliseconds, the model about 0.15 GB of RAM (rough).

## Files

`fetch_models.py` downloads `model.onnx.zip` of lumina-en2vi's release, pinned by checksum,
into `models/translation/`; the package carries the encoder, the decoder and `spm.model`, and
the model's notice and licence in `NOTICE.txt`.

**A newer model:** change the address and checksums in `fetch_models.py` and the version in
`build_package.py` and `NOTICE.md`, compare `standalone.py` of the release with `prepare.rs`,
then run the release's cases (below).

## Required tests

- `cargo test --release -p lumina-translate -- --ignored`: over the release's `cases.json`, the
  ids the model is given and the output both match exactly.
- Tokenizer and text handling on made-up pieces and lines.
- The thread: scene per area, pause, a line read again, sounds, failures.
- The app: asked once, asked again only for a corrected text, read once; each choice of what
  goes over the game.
