Status: built 2026-12-29; matched Python on the checks below before Python was removed.

# Reading rules in `rust/core`

Ports `live_ocr.py`, `areas.py`, `profiles.py` and the voting and change detection of
`video_ocr.py`. Rules and thresholds stay those of [system](system.md); nothing is tuned
while porting. Lines come from the reader of [rust-ocr](rust-ocr.md).

## Approaches

| Approach | Trade-off |
|---|---|
| **A. The same loop: it pulls the newest picture, reads, tells the tracker (recommended)** | behaves and times like the Python app, so the two can be compared event by event; the app runs it on its own thread |
| B. Capture pushes pictures into a queue, the rules react to them | suits an event-driven app, but changes which pictures are read and when, which is a change of the reading rules |

## Parts

    reading/similarity.rs  difflib's ratio and matching blocks, autojunk included
    reading/vote.rs        squash, same_text, continues, vote_text, unique_words
    language/english/dictionary.rs  spells_better, over the word list in core/data/words.txt
    reading/tracker/       SubtitleTracker (mod.rs), Record (record.rs)
    reading/mask.rs        text_mask, same_mask, strokes, averaging frames
    reading/area.rs        when a band is read (Area)
    reading/runner/        the loop over the areas
    image/                 adds area-averaging resize, grey, erode, 5x5 dilate
    regions.rs             overlapping areas and which line is whose
    profiles.rs            named sets of areas

## Interface

    trait FrameSource { fn frame(&mut self) -> Option<Bgr>; }     // newest whole picture
    trait Clock       { fn now(&mut self) -> f64; fn sleep(&mut self, seconds: f64); }
    run(source, reader: &mut dyn TextReader, clock, fps, control, report) -> Result<()>
    control(seconds since start) -> Control { running, areas, once }          // per picture
    report(Event::Subtitle { kind: New | Done, area, record } | Event::Once { lines })

- `areas` is a list of at most `MAX_AREAS`; `once` is a region read a single time (see
  [rust-app](rust-app.md)).
- All areas are cut from one picture before any of them is read.
- An area switched off, a missing picture and stopping each close the open subtitle.
- A reader error closes the open subtitles and is returned.
- `Record` has the fields of today's, so history and measurements need nothing more.

## Left out, with the video player (builder's call)

Video position and jump detection (`position`, `epoch`), screen mode, and the command that
lists a whole video's subtitles (`build_segments`). A record's time is when its picture
was taken.

## Profiles (builder's call)

Same file, `%USERPROFILE%\SubtitleReader\profiles.json`. Named profiles are kept; a window's
profile is remembered by program name under a new key, `programs`. The `videos` key is
written back untouched. A damaged file is set aside, not overwritten.

## Required tests

- Ported first: `test_live` (except the two on screen boxes and dragging), `test_areas`,
  `test_profiles`, and from `test_video` the mask, vote and word tests.

## Accepted when

- the ported tests pass;
- `text_mask` gives Python's mask bit for bit on the 2,000 reference frames;
- ratio, matching blocks and `vote_text` answer as Python on 100,000 made-up pairs and sets;
- replaying 100 clips, with the lines Python read given to a stand-in reader and computing
  time counted as zero, Rust reads the same pictures and reports the same events and
  records as Python. Script: `bench/rust_replay.py`.

These check the rules exactly. The benchmark with the real reader is the next milestone.

## Measured (2026-12-29)

- 2,000 reference frames and their halves: 0 of 4,000 masks differ.
- 100,000 pairs and 100,000 vote sets: 0 differ.
- 100 clips: 2,148 reads (831 of overlapping areas) and 216 reports, identical.
- `text_mask` takes 1.5 to 2 times as long as OpenCV's; nearly all of it is the
  area-averaging resize, which OpenCV does with SIMD. CPU of the whole app is judged with
  the benchmark.

## Known limits

- A very thin, tall area makes a huge mask, as in Python: the interface should keep areas
  at least 10 pixels each way.
- `FrameSource` hands over a whole picture; capture must keep that copy cheap on 4K.
- `run` expects `fps` above zero.
