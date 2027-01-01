Status: implemented and measured; the 100% / 2 s target is not met yet.

# Accuracy pipeline

The 1.5-2 s budget is several times what one read costs, so the spare time is spent on
collecting more readings before anything is shown.

## Built

1. A band is read only when it may hold something new (see Reading policy below).
2. Subtitles are read by one recognizer per language, trained further on rendered lines
   (`models/subtitle_rec_<code>.onnx`, see [training](training.md)); detection is PP-OCRv5
   mobile. Both run on OpenVINO with 2 threads, or 1 if chosen. The sections below were measured with the Python
   reader, which the Rust one replaced (see [rust-acceptance](rust-acceptance.md)).
3. Every other read at most is of the average of the last frames of the current subtitle
   (3 to 7 frames, only those since the text stopped growing). Text stays, moving scenery
   and grain fade out. Such a reading only adds a vote: it never starts, ends or prolongs
   a subtitle.
4. A line lower than 96 px is enlarged (Lanczos) before recognition: 719 against 698 exact
   single reads of 1000, at no extra time; the whole pipeline stayed within run-to-run noise.
5. Text is shown once: when two readings say exactly the same and 0.7 s have passed (1.5 s
   if they keep differing); after 0.3 s already when every reading so far is the same, and not
   while it is still being typed out. A text that some reading already saw go on further is
   also held, for up to the 1.5 s: it may be a line read cut short.
6. The recorded line is voted over all readings (`vote_text`). Marks that readings lose more
   often than they add are kept when seen twice: a space, a leading "- ", a longer ellipsis
   (never more than three dots). In English a word missing from the word list (`language/english/dictionary.rs`,
   ENABLE, public domain) loses to a reading seen twice that spells it, if nothing else
   differs; capitalised words (names) and words without a vowel (abbreviations) stay.
7. One reading unlike the current subtitle does not end it: a change must be read twice.
8. The same text back within 1.5 s of last being read is the same subtitle (faint text goes
   unread for moments): not shown or recorded again. A much longer text is not a repeat: what
   was closed before it was only a part of the line.
9. Model threads sleep while waiting; a test holds them to under 0.1 s of CPU when idle.

10. A line is read in the detector's box and, when something lies beyond its ends, again in one
    widened by a quarter of the line height there, because tight boxes cut off `...`, commas and
    leading dashes. The
    wide reading is taken only if its letters and digits are the same and no word break is
    lost. It is read once, with the stretch that suited the tight box.
11. An accent that only some readings have is noise and is voted out.

12. Three readings in a row with the same new letters, never seen before in the subtitle,
    after three or more steady ones, are the next subtitle taking over (lines like "... 1."
    then "... 2."). Text that only grew or shrank does not count, nor letters that differ only in their
    marks: single readings get those wrong, and the line would be shown twice.

On the same recorded readings of 400 clips the rule changed nothing; of 60 pairs differing
in one character, none were told apart before and 49 are now (two readings instead of three
split 4 ordinary clips).

## Reading policy (2026-12-26)

Reading is what costs CPU, so a band is read when:

- a shown-or-not decision is waiting for more readings, or text may just have left;
- strokes that held still for three frames appeared where none were read (new text);
  moving scenery does not hold still;
- less than 85% of the strokes of the lines last read are still there (text changed);
- 2 s have passed on a shown subtitle, or the usual refresh time on anything else.

All areas are grabbed before any is read, and one picture is searched for lines only once,
so overlapping areas share the detection.

With two overlapping areas of a playing video, moving from ONNX Runtime to OpenVINO (same
models, same text, about half the time per call) and then adding this policy and 1 thread
about halved the cores busy.

Early show, replayed on the readings of 400 clips (seed 500000000): exact on screen 377
both with and without it, median delay without compute time about 1.1 to 0.7 s. Lowering the
0.7 s for all subtitles instead showed typed-out text half finished (374).

## Memory (2026-12-26)

OpenVINO keeps work buffers for every new input size, and lines come in all lengths, so the
reader grew past 1 GB within a minute. The engine keeps them for 16 sizes only
(`ocr/engine.rs`), at a little more CPU. ONNX Runtime used less than half the memory at
about twice the CPU. Releasing buffers after each call gained little.

On 400 clips the rules of that day were better than those before them: exact on screen 376
to 381, never shown correctly 25 to 22 of 407, median delay about 1.1 to 1 s.

## Window capture and large text (2026-12-27)

Recognizer input widths are padded to multiples of 320 px: even with the limit above the
reader still grew with every new width; padded it stays flat (160 px steps were tried: no
less CPU, fewer exact clips).

The detector boxed large text word by word; each word was read on its own and widening a
word's box took in its neighbour's comma. Boxes on one row closer than a line height are
now joined before reading.

## Ends of lines (2026-12-26)

400 generated clips, same seed, before and after step 10: exact on screen 366 to 380, in
record 377 to 386, texts never shown correctly 36 to 22 of 407. The median delay rose by
about 0.1 s. Tried and dropped: reusing the decision for a line already read (faster, but 4
fewer exact clips of 200 on screen).

## Measured (generated clips, 2026-12-25)

These figures are of the Python reader; the current ones are in
[rust-acceptance](rust-acceptance.md).

Same 150 clips, before and after the trained recognizer:

| | two shipped recognizers | trained recognizer |
|---|---|---|
| clips exact on screen | 125/150 | 140/150 |
| clips exact in record | 135/150 | 143/150 |
| texts never shown correctly | 26/166 | 10/166 |

300 fresh clips (seed 356043183): exact on screen 276, in record 282; texts never shown
correctly 23/322; median delay about 1.5 s. All 21 clips without text stayed silent.

Show rule, same 300 clips pinned to 2 cores, fixed 1.1 s wait against the current rule:
exact on screen 275 to 277, in record 282 to 282, texts never shown correctly 24 to 22 of
322, median delay about 1.4 to 1 s.

Tried and dropped (within run-to-run noise or worse): character-level voting, dictionary
filtering, other shipped recognizers (too slow or weaker), det side above 1280.

Remaining errors and open items are in the [plan](../plan/README.md).

## Guard rails

- Post-processing chooses between readings the recognizers produced. It never invents words.
- A change is kept only for a general reason (a mechanism), then confirmed on a fresh draw.

## How it is verified

Tests of the rules are in `rust/core`. `bench/synth.py` renders sentences drawn at random from a public English frequency list,
plus invented names: varied fonts, colours and edges, glaring or text-coloured scenery,
particles, flicker, scene cuts, typed-out and back-to-back subtitles, soft video, and clips
without text. Run `python -m bench.score --count 150`; the seed it prints repeats the set.

`python -m bench.full <recognizer.onnx>` measures one recognizer (`--language vi` for
Vietnamese):

| What changed | Run | Takes |
|---|---|---|
| a rule that only repairs text | `--no-bench`: drawn sentences only | about 1.5 min |
| the recognizer, or before a release | everything, the 200 clips included | about 12 min |

The clips are timed, so one process plays them with nothing else running; several at once
spoil the figures. Give `--seed` to compare two builds on the same clips. A difference of one
clip in 200 is within what two runs of one build can differ by.
Acceptance: 100% exact within 2 s on 2 CPU cores. Models run on CPU only.
