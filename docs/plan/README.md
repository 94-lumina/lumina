Status: live document; last updated 2027-01-02.

# Plan

A roadmap, not a work log: add a row only when the owner asks for one or agrees to one.
Fixes, UI adjustments and follow-ups get no row; how they behave goes to the module doc.

## Milestones

| Milestone | Status |
|---|---|
| Live reading of subtitles from a video or the screen | done 2026-12-25, see [system](../architecture/system.md) |
| Less CPU, show within about 1 s | done 2026-12-25 |
| Recognizer trained on wider data | done 2026-12-26, see [training](../architecture/training.md) |
| Player with seek, two areas, history and measurements | done 2026-12-26, removed with the Python app |
| Area profiles, video switching, packaged app | done 2026-12-26, see [setup](../ops/setup.md) |
| Video window on Qt, smooth when resized | done 2026-12-26, removed with the Python app |
| Fewer punctuation errors (`...`, leading `-`) | done 2026-12-26, see [system](../architecture/system.md) |
| Read another program's window | done 2026-12-27, removed with the Python app |
| Rust app: spike (engine, image operations, capture, overlay) | done 2026-12-28, see [desktop](../architecture/desktop.md) |
| Rust app: OCR in `rust/core` | done 2026-12-28, see [rust-ocr](../architecture/rust-ocr.md) |
| Rust app: reading rules in `rust/core` | done 2026-12-29, see [rust-reading](../architecture/rust-reading.md) |
| Rust app: accepted on the benchmark | done 2026-12-29, see [rust-acceptance](../architecture/rust-acceptance.md) |
| Rust app: Tauri interface | done 2026-12-29, see [rust-app](../architecture/rust-app.md) |
| Rust app: packaging | done 2026-12-29, see [packaging](../architecture/packaging.md) |
| Rust app: Python app removed | done 2026-12-29, see [rust-acceptance](../architecture/rust-acceptance.md) |
| Bubble and popup in the game | done 2026-12-29, see [bubble](../architecture/bubble.md) |
| Interface in iced, without a web view | done 2026-12-31, see [ui](../architecture/ui.md) |
| Subtitle over the game | done 2026-12-31, see [subtitle-overlay](../architecture/subtitle-overlay.md) |
| Vietnamese subtitles | done 2026-12-31, see [languages](../architecture/languages.md) |
| Vietnamese subtitles read aloud | done 2027-01-01, see [speech](../architecture/speech.md) |
| Settings screen, a speed for each voice, the areas screen | done 2027-01-01, see [ui](../architecture/ui.md) |
| English subtitles translated into Vietnamese | done 2027-01-02, see [translation](../architecture/translation.md) |
| Sources of subtitles, YouTube in the browser read aloud | done 2027-01-02, see [sources](../architecture/sources.md) |
| Models fetched by the app, the app updating itself, then release `v0.1.0` | doing: fetching the models (released) and self-update are built; the owner's trial and `v0.1.0` are left ([design](../architecture/downloads.md)) |

## Open items

- **100% is not reached on generated clips:** wrong on screen are about 1 in 100 in English
  and 1 in 12 in Vietnamese, mostly tone and vowel marks.
- **Leading dash:** "- " before a large line can still be cut off (seen with Georgia on a
  plain background). A longer margin before every line spoiled more lines than it saved.
- **Delay:** median about 1 s, but some texts take over 2 s or are missed. The owner's
  steps are 2 s, then 1.5 s, then 1 s: the last is met by the median only.
- The package has not been run on a computer without the development tools.
- **Real games:** the owner tried several and every subtitle was right (2026-12-31). No
  counted set of game lines exists, so generated clips remain the measure.
- Accents that only some readings have are voted out; one read the same every time stays.
- Names and look-alike glyphs (l / I): optional glossary supplied by the user.
