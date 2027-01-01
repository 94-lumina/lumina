Status: app and tools restructured 2027-01-01; both languages in use, gaps under Open.

# Languages

English and Vietnamese subtitles are read; English ones can be [translated](translation.md).
Languages are equals (principle 10 of [overview](../overview.md)): what they share is written
once, what is one language's own is in its module. No shared code asks which language it has.

## Choosing the language

The main window offers each language, English at first, kept in `profiles.json` (`language`).
The reader loads its models anew at the next read after a change. The core is not told the
choice: the recognizer's characters tell the language (`Language::of_characters`).

## App (`rust/core/src/language`)

`Language` lists them (`ALL`); `mod.rs` states what a language may do its own way, and each
module says only where it differs.

| Asked of a language | Default | English | Vietnamese |
|---|---|---|---|
| `code`, and from it the recognizer's file | required | `en` | `vi` |
| `marker`, a character only its recognizer has | none | none: the default language | `ệ` |
| `repair`, after the repairs all get | nothing | lone `l` to `I` | nothing |
| `settle`, the text to show after the vote | the winner | word list, stray accents | the winner |

Vietnamese keeps marks that only some readings have, as they are part of the word, and asks
no word list. The result file's word list splits on letters of any alphabet. The interface's
button names are in `rust/app`; a new language does not compile without one.

## Tools (`languages/`)

`LANGUAGES` lists them: the words sentences are made of, which fonts can write them, the
measured sentences and measurements of its own (`OwnSet`: English's capital `I`). The
benchmark plays its clips in any of them (`--language`). The generator takes a `synth.Recipe`; no tool overwrites its globals. A test checks that the app
and the tools name the same languages.

## The recognizers

Both are PaddleOCR PP-OCRv5 mobile recognizers trained further ([training](training.md));
their licences and changes are in `NOTICE.md`.

- **English:** `en_PP-OCRv5_rec_mobile`, the ONNX file distributed by RapidOCR.
- **Vietnamese:**
  [dekthedev/PP-OCRv5-mobile-rec-vi-synth-RK3588](https://huggingface.co/dekthedev/PP-OCRv5-mobile-rec-vi-synth-RK3588),
  PaddleOCR's `latin_PP-OCRv5_mobile_rec` widened to every Vietnamese letter. Its
  `vi_dict.txt` was written into the ONNX metadata (`character`), where the reader looks.
  PaddleOCR's own models (PP-OCRv5 `latin`, PP-OCRv6) lack most letters with tone marks.

No lines of a real game are counted for either language.

## Benchmark (2027-01-01)

200 generated clips each, on 2 cores; the two languages' clips share their looks, not their
words.

| Exact | English | Vietnamese |
|---|---|---|
| on screen | 198 | 184 |
| in the record | 199 | 187 |

Most Vietnamese failures are a tone mark or a vowel mark read wrong.

## Repairs both get (`ocr::text::fix_text`)

On the Vietnamese measurements it only completed two dots to an ellipsis, 34 times: in 30
the drawn text had three; in 4 it had one, so the line was wrong before the repair too. The
other two repairs (`I` inside a word to `l`, underscore to space) did not fire. It stays
shared.

## To add a language

A module in each of the two places, its entry in each list, its button name, its recognizer
in `models/` with its checksum in `fetch_models.py` and its line in `NOTICE.md`.

## Open

- Vietnamese is well behind English on the benchmark: tone and vowel marks. One more training
  epoch (2027-01-01) read more training and validation lines exactly, but no more benchmark
  clips.
