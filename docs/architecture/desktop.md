Status: built; this is the design of 2026-12-28 and its spike. "Today" and "Python" mean the
app removed on 2026-12-29. The interface moved from Tauri to iced later ([ui](ui.md)).

# Desktop app in Rust and Tauri

## Intent

Replace the Python app by a Rust reader with a Tauri interface that reads **a game window**.
The owner wants a build with few files, an interface that is easy to change, better
performance and, later, a bubble inside the game that opens the app as a popup.

## Goals, non-goals, anti-goals

- **Goals:** read the chosen window's subtitles at least as well as the Python app; up to two
  scan areas, profiles, history with measurements, `result.txt`; window visible before the
  models have loaded.
- **Non-goals:** playing video files, reading the whole screen, Vietnamese subtitles.
- **Not in the first version:** the bubble and popup (see Later).
- **Anti-goals:** a smaller app that reads worse; changing reading rules while porting;
  injecting code into a game.

The principles in [overview](../overview.md) still bind: CPU only, 100% as the target.

## Approaches

| Approach | Trade-off |
|---|---|
| **A. Rust reader first, interface after (picked by the owner)** | no temporary bridge, reading and interface faults stay apart; the new interface comes later |
| B. Tauri interface first, Python reader beside it | interface early; a bridge to write and throw away, a heavier app meanwhile |

## Parts

    rust/core    reader library: no Tauri, no window of its own
    rust/capture Windows Graphics Capture
    rust/py      Python binding of core, for bench/ and training/
    rust/app     Tauri: commands, events, windows
    rust/ui      React and TypeScript; texts stay Vietnamese

| Today | In `rust/core` |
|---|---|
| `ocr.py` and the parts of `rapidocr` it uses | detector input, box finding, line crop, recognizer input, decoding, `fix_text`; models run by OpenVINO (`openvino` crate) |
| OpenCV calls | own image operations; OpenCV bindings only if ours lose accuracy |
| `live_ocr.py` (tracker, areas, loop), text voting in `video_ocr.py` | the same rules, see [system](system.md) |
| `areas.py`, `profiles.py` | the same |
| `capture.py` (Qt) | Windows Graphics Capture (`windows-capture` crate) |
| `player.py`, `history.py` | `rust/ui` |

Files and dependency rules: [rust-layout](rust-layout.md).

## What the core offers

- Windows that can be read: title and program name.
- Start and stop reading a window; set the areas as fractions of its picture.
- One picture of the window on request, to draw areas on. No picture stream while reading.
- Events: loading, ready, `new` and `done` with the whole record of a subtitle (the fields
  of `Record` in `live_ocr.py`), window lost or minimised.

## Rules that must survive the port

- Same thresholds and timings; the reading rules and policy of [system](system.md).
- Python behaviour that Rust does not give by itself:
  - `difflib.SequenceMatcher` ratio and matching blocks, including `autojunk`;
  - `round()` rounds halves to even;
  - equal votes go to the text seen first;
  - `fix_text` uses a look-behind the `regex` crate lacks;
  - `isalnum` and accent removal (NFD) on Unicode text.
- Line widths stay padded to multiples of 320 and the engine cache stays limited to 16
  sizes (memory, see [system](system.md)); 1 inference thread; telemetry off.
- Tests of the Python logic (`test_live`, `test_areas`, `test_profiles`, the rules in
  `test_ocr`) are ported first, then the code.

## Acceptance (owner: "not worse")

Same seeds (600 clips), same machine, 2 pinned cores, Python and Rust run one after the
other: exact on screen and in record not lower, median and maximum delay not higher; CPU and
RAM reported. Lines may differ one by one. A difference no larger than that between two
Python runs counts as equal (builder's call).

## Choices made by the assistant

- `bench/` drives the Rust core through `rust/py`, so both are scored by one program.
- `bench/` and `training/` stay Python. Training prepares lines with the same code as run
  time, so it calls `rust/py` once the Python reader is gone. If accuracy drops because
  pixels differ, the recognizer is retrained.
- A window remembers its profile by program name, as titles change. Named profiles of the
  old `profiles.json` are kept.
- The models ship with the app: `subtitle_rec_en.onnx` and the PP-OCRv5 mobile detector; the
  English recognizer for still images is left out.
- The Python app is removed only after acceptance.

## To prove before building (throwaway spike)

| Question | Passes when |
|---|---|
| 1. OpenVINO from Rust: 1 thread, `f32`, cache of 16, character list from the model | on the same input tensors, every text is that of Python; scores and detector map differ by at most 0.001 |
| 2. Own crop and resize against OpenCV | on 2,000 or more bench lines with known text, Rust reads at most 0.5% fewer of them exactly than Python (builder's call) |
| 3. Capture of the owner's game from Rust | a saved picture shows the game, borderless and fullscreen, also when covered |
| 4. Always-on-top transparent window over the game | it shows, and clicking it leaves the game in front, borderless and fullscreen |

If 1 fails, stop and decide again. If 2 fails, try exact OpenCV arithmetic, then OpenCV
bindings. If 3 fails, look at the capture settings before anything else is built. A failure
of 4 does not stop the port; it limits the later bubble.

### Spike results (2026-12-28)

| Question | Result |
|---|---|
| 1 | passed: 200 lines, same texts, scores and detector maps (difference 0); speed and memory about as Python's |
| 2 | passed: of 2,000 lines Rust reads 1,808 exactly, Python 1,805; 20 texts differ. Model input differs by 0.11 pixel levels on average, 6 at most |
| 3 | passed on a game with anti-cheat, in full screen too |
| 4 | borderless: the bubble shows and counts clicks. A click leaves the game running and taking controller and keyboard. Fullscreen: not shown (tried by the owner) |

Not covered: the detector's input resize and box finding (boxes came from Python); they are
checked with the OCR port.

Learned:
- Anti-cheat refuses the right to read a game's memory, which the capture crate's
  `process_name` asks for. Ask with `PROCESS_QUERY_LIMITED_INFORMATION` only.
- A game sends frames at its own rate; the app must limit the capture's update interval.
- A test window's picture includes its title bar; areas are fractions of that picture.
- OpenVINO's C interface does not give the character list; it is read from the `.onnx`
  metadata.
- The bubble needs `focusable: false` and the popup window style, or Windows keeps it at
  least 129 logical pixels wide.
- After a forced kill, WebView2 child processes can stay and block the next start of the
  same app; the app must end them or use another data folder.
- The engine takes nearly all the time and memory, so the port gains little of either.

## Later: bubble and popup

Designed in [bubble](bubble.md).
