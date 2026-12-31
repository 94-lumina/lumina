Status: built 2026-12-31, accepted by the owner for now.

# Vietnamese subtitles

Reading the Vietnamese subtitles a game has. Translation is a different thing and not built.

## Choosing the language

The main window offers English (the usual) or Vietnamese, kept in `profiles.json`
(`language`). The reader loads its models anew at the next read after a change.

The core is not told the language: a recognizer whose characters include `ệ` reads
Vietnamese (`recognize::language`), and the reader passes that on to the reading rules.

## The model

`models/subtitle_rec_vi.onnx` is
[dekthedev/PP-OCRv5-mobile-rec-vi-synth-RK3588](https://huggingface.co/dekthedev/PP-OCRv5-mobile-rec-vi-synth-RK3588)
(`ppocrv5_vi_rec.onnx`, Apache-2.0): PaddleOCR's `latin_PP-OCRv5_mobile_rec` widened to every
Vietnamese letter and trained on synthetic text. The only change here is that its
`vi_dict.txt` was written into the ONNX metadata (`character`), where the reader looks.

PaddleOCR's own models (PP-OCRv5 `latin`, PP-OCRv6) lack most letters with tone marks.

## Rules that differ

- Marks that only some readings have are kept: they are part of the word, not noise.
- The English word list is not asked.
- The result file's word list splits on letters of any alphabet.

## Measured

500 drawn lines of random words, one reading each, through the Rust core: 443 exact, against
493 of the English model on English lines drawn the same way. 9 of the 57 wrong lines differ
in marks only; most others have a stray sign at an end. Small text was not measured apart,
and no lines of a real game have been counted.

## Next, if the trial is not good enough

Train the model further as the English one was ([training](training.md)): the line generator
has to write Vietnamese, with fonts that have every letter.
