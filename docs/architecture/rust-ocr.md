Status: built and accepted 2026-12-28. The Python it was ported from is removed (git, `6c7ec5b`).

# OCR in `rust/core`

Ports `ocr.py` and the parts of `rapidocr` it uses. Files: [rust-layout](rust-layout.md).
Behaviour followed the Python code; this page lists what had to be matched and checked.

## Interface

    ocr::Reader::load(models: &Models, threads: usize) -> Result<Reader>
    Reader::read(&mut self, image: &Bgr, keep: Option<&dyn Fn(&Quad) -> bool>)
        -> Result<Vec<Line>>
    Line   { text: String, score: f32, bounds: [usize; 4] } // left, top, right, bottom
    Quad   = [[f32; 2]; 4]                                // clockwise from top left
    Models { detector: PathBuf, recognizer: PathBuf }

`Reader` implements the `TextReader` trait that the reading rules use. `keep` and `bounds`
are those of `read_scored`. One picture looked at twice is searched for lines once.

## Finding lines

Settings in use (from `rapidocr`'s `config.yaml` and `ocr.py`):

| Step | Value |
|---|---|
| shortest side under 30 px | enlarged to 30, sides then multiples of 32 |
| picture 30 px or lower | black bands above and below, as `apply_vertical_padding` |
| detector input | longest side at most 1280, both sides rounded to multiples of 32, linear, `(x/255 - 0.5) / 0.5` |
| pixel threshold | 0.3, then dilate 2x2 |
| region score (mean of the map inside its box) | at least 0.5 |
| growth | by area x 1.6 / perimeter on every side |
| dropped | short side under 3 before growth, under 5 after; final sides of 3 px or less; more than 1000 regions |

Own code replaces OpenCV and pyclipper (`ocr/geometry.rs`): convex hull, `minAreaRect` and
`boxPoints` ported in OpenCV's single precision, and Clipper's round offset. The rounding
noise is part of the behaviour: `rapidocr` cuts corners to whole numbers, so 23.999996
becomes 23. Computing exactly moved 23 boxes of 2,000 by 2 to 3 px. Holes are ignored.

## Reading lines

- `join_words`, `reading_order`, `widen`, crop, then stretches 1.75 and 1.25 (the second
  only below 0.99); the wide box is read with the stretch that suited the tight one and
  taken only if `agrees`. Lines below 0.80 or with under 2 letters and digits are dropped;
  `fix_text` on the rest. Readings under 0.5 are empty, as `rapidocr` returns them.
- English only, after `fix_text` (`fix_lone_i`): a lone `l` becomes `I` before `'m 'll 've 'd`,
  before `, ? ! ...`, before a following word, after words such as "and" or "can", and in a
  stutter. It stays after a number and inside brackets or slashes.
- The wide box is read only if a strip it adds holds a mark: pixels over 35 (of 255) from
  the strip's middle brightness, more than one in 200. On a plain background a line with
  nothing cut off is so read once; busy scenery beyond a line still has it read twice.
- Engine settings and the character list: see the spike in [desktop](desktop.md). Line
  widths are padded to multiples of 320.

## Memory

The engine keeps what it allocated for every shape the detector has searched and gives none of
it back, so memory grew each time the areas changed; a smaller shape cache did not help.
Dropping the reader frees all of it. `renewing::Renewing` wraps the reader: one that has been
given more sizes of area picture than a profile has areas is dropped, and only then is the next
loaded, at the first read that needs it. That read is later by the loading, under a second.
While a game window is being resized this can happen at several looks in a row.

## Threads

The owner chooses one or two for each model, in the main window; two is the default. Two read
sooner for about the same processor time in all; one keeps the peak lower. The choice is kept
in `profiles.json` (`"threads"`), for all profiles, and applies at the next read, which loads
the models anew.

## Required tests

- Ported from `tests/test_ocr.py`: ellipsis, capital I, underscore, reading order, words
  joined into one line, widening stays in the picture, wide box read one way only, one
  search for one picture.
- Image operations: the spike's tests (border, flat picture, upright crop, tensor widths).
- Box finding, on made-up score maps: one block; two apart; one below the score; one too
  small; one at the picture's edge (clipped, not out of range).
- With models (`#[ignore]`): the drawn bands of `tests/bands/` are read exactly.

## Accepted when

On the 2,000 reference lines (made by a script since removed; the data is deleted):

- one box per frame as Python, each corner within 2 px on at least 99% of them;
- lines read exactly from Rust's own boxes are at most 0.5% fewer than Python's 1,805.

Both limits are the builder's call, under the owner's "not worse".

## Measured 2026-12-28

| | Rust | Python |
|---|---|---|
| boxes within 2 px of Python's | 2,000 of 2,000 | |
| lines exact from own boxes | 1,808 | 1,805 |
| whole reader exact (same text on 1,982) | 1,856 | 1,853 |

The
tests read the drawn bands of `tests/bands/` (`draw.py` beside them). How to run them is in
[setup](../ops/setup.md). The comparisons with Python cannot be run any more. Speed and
memory of the whole reader are in [rust-acceptance](rust-acceptance.md).

## Not handled

- A detector file giving a map of another size yields no lines instead of an error.
- A recognizer whose classes do not match its character list is not noticed.
