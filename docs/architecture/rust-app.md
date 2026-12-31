Status: done 2026-12-29; accepted by the owner.

# The app: `rust/capture`, `rust/app`

Reads a game window with the accepted core ([desktop](desktop.md)). The interface's texts are
Vietnamese.

## First version

What the Python app, removed since, did with a window: choose it, up to two areas, profiles, pause, history
with measurements, `result.txt`, the window shown before the models have loaded.

**Later, only room is made now:** up to five areas; a hotkey that reads a temporary area
while playing and translates it at once; the bubble and popup (built later, [bubble](bubble.md)).

## Layout (B, chosen by the owner)

A small window with the subtitle as the main thing, usable beside the game, on a second
screen and later as the bubble's popup.

    ┌──────────────────────────────┐    ┌──────────────────────────────┐
    │ Iron Crown ▾   [Vùng]  [⏸]   │    │ ← Vùng quét    Profile ▾ + 🗑 │
    │                              │    │ ┌──────────────────────────┐ │
    │   Phụ đề hiện tại, chữ to    │    │ │ ảnh chụp cửa sổ,         │ │
    │                              │    │ │ kéo chuột để vẽ vùng     │ │
    │ 12:04  Câu trước đó...       │    │ └──────────────────────────┘ │
    │ 12:01  Câu trước nữa...      │    │ (•) Vùng 1  ( ) Vùng 2  [bật]│
    │ (bấm một câu để xem số đo)   │    │ [Chụp lại]  [Mặc định]       │
    │                     [Xóa]    │    └──────────────────────────────┘
    └──────────────────────────────┘

The picture of the window is taken when the areas screen opens or "Chụp lại" is pressed.

## Room made in `core`

- **Areas are a list**, at most `MAX_AREAS = 5`: the loop, its events and profiles. The
  interface offers two. A profile is saved as at least two entries, as the files always were.
- **One-off read:** `Control` may carry one temporary region. The loop, which owns the
  reader, reads it from the next picture, once, without tracking or averaging, and reports
  `Event::Once { lines }`. Nothing calls it in the first version.
- Not built now: translation (it takes the text outside `core`, engine not chosen), the
  hotkey and the overlay to draw a temporary area.

## `rust/capture`

- Lists windows (title, program name), takes one window with Windows Graphics Capture,
  implements `FrameSource`; a closed or minimised window gives no picture.
- Asks for program names with `PROCESS_QUERY_LIMITED_INFORMATION` only, and limits the
  update interval ([desktop](desktop.md), spike).
- Pictures higher than 1080 lines are shrunk to 1080.
- Copying must cost very little CPU (a few percent of a core at most). If that
  needs only the box around the areas, `FrameSource` is given the areas.

Built 2026-12-29 (`examples/try_window.rs` tries it; see [setup](../ops/setup.md)). The
areas are handed to the capture (`Wanted`), so `FrameSource` is unchanged: only the box
around them is converted, the rest of the picture is black. Read on a test window: both
sentences right, about a quarter of a core with capture.

Later the same day only that box is brought over from the graphics card, and nothing while
every area is off; before, every frame was copied whole. The newest frame stays on the card
(`capture/src/kept.rs`), as a still screen sends no further ones: changing areas, resuming
and the picture to draw on read from it. Beginning a session again instead was tried and
dropped: the reader waited about 0.3 s for it, and each start is a chance for Windows'
capture border to show (not seen by the owner).

Each model then got 2 inference threads instead of 1: the same text and scores on 300
generated pictures, a read done in little more than half the time. The accuracy benchmark
was not run again, and the cost to a game's frame rate is the owner's to judge.

While something is read, `app.log` gets a line a minute: processor cores used, reads and the
time in the detector and the recognizer (`app/src/stats.rs`), to see where to save next.

## `rust/app`

- One reader thread runs `core::reading::runner::run`; the interface changes what `control`
  returns, `report` becomes signals to it. No reading logic here.
- The interface is in iced, its parts in [ui](ui.md). It can list windows, watch one, pause,
  take a picture, set areas, choose, make and delete profiles, and clear the history.
- History and measurements are those of the Python app; `result.txt` is written in `%USERPROFILE%\SubtitleReader\`.

## Order

1. `core`: list of areas, one-off read.
2. `capture`, proved on a game window.
3. `app`.

## Required tests

- Five areas are read and reported by their own numbers; of three overlapping in a chain,
  each line goes to one area; a sixth is refused.
- A profile of five areas is kept; one of up to two is written as today.
- A one-off region is read once and reported, and changes nothing of the other areas.
- Shrinking: a picture of 2160 lines becomes 1080, one of 1080 or less is untouched.
- Interface: its logic against a fake of the app.

## Accepted when

The owner can do with a game window everything the Python app does with one; CPU and RAM
while reading are measured and not above today's.

## Consequences to know

- Each further area adds about as much reading work as the first; five on a weak machine
  will show text later.
- Drawing a temporary area over a game needs the overlay, which shows over borderless
  games only. For fullscreen, the hotkey could only read a region set beforehand.

## Built (2026-12-29)

Run on a test window: chosen from the list, both sentences read and written to
`result.txt` with the words on closing, areas drawn over the snapshot. The interface was
then in Tauri and React; it moved to iced ([ui](ui.md)).

Tried by the owner on a game: reads in borderless and in full screen; areas are created,
deleted and dragged. CPU use stayed in single-digit percent of the machine and RAM about
0.5 GB; not known whether that counted the web view's processes. The Python app's CPU on the
same scene was not measured; the owner accepted the app without it.

Known limits:

- A minimised game sends no pictures, so nothing is read meanwhile; a full screen game is
  minimised by alt-tab.
- A build without the `packaged` feature takes models and OpenVINO from the repository (see
  [packaging](packaging.md)).
- A profile saved in pixels by the Python command line is read, but its boxes are drawn
  off the picture.
- A drag the system cancels stays started until the next release. A profile that cannot be
  saved leaves the reader on the old areas until the next change.
- History is kept in memory only and is empty after a restart.

