Status: done 2026-12-31 (way B), tried by the owner in games.

# The interface in iced

The interface moved from Tauri and React to [iced](https://iced.rs), inside our own process.
Behaviour stays what [rust-app](rust-app.md) and [bubble](bubble.md) describe.

## Why

An overlay program that hooks into every process can crash the process of the web view,
which leaves the window or popup black (about 1 start in 20 where it was tried). The web
view's exe is not ours, so it cannot opt out, and turning its graphics card use off did not
help. A trial interface in iced did not fail in 200 starts.

## Goals, non-goals, anti-goals

- **Goals:** no web view; everything the app does today; looks close to today's; drawn on
  the processor; no credit to show (MIT).
- **Non-goals:** new features, a new layout, changes to reading, capture or the bubble.
- **Anti-goals:** reading logic in view code; a second version of the app's logic.

## Approaches

| Approach | Trade-off |
|---|---|
| **iced (chosen by the owner)** | MIT, draws on the processor; young, one drawing fault already found |
| Slint | best for editing the look; free only with credit shown |
| GPUI | likely the best looking; needs the graphics card |
| egui | least code; hard to make look good |
| Keep React, have the overlay program skip the web view | little work; depends on each user's settings |

Way of moving (**B, chosen by the owner**):

| Way | Trade-off |
|---|---|
| A. New interface beside the old one, then remove the old | the app works all the way and both can be compared; a split comes first |
| **B. Replace in place** | less work; no usable build until it is all done |

## Parts

    rust/app/src        what knows no framework: session, history, entry, result_file, log,
                        stats, paths, mode
      source/           where subtitles come from: the screen (reading, display; see sources.md)
      pipeline.rs       what happens to a line, whatever its source
      model.rs          the state the interface is told
      backend.rs        the app behind the interface; signals from the other threads
      view/             what is shown (no window): state and update, texts, drag geometry
      screens/ style.rs iced widgets
      ui.rs tray.rs     windows and bubble as `mode` says; the tray
      main.rs           start, one instance, the reader's thread
    rust/vendor         iced_graphics and iced_tiny_skia with our fixes

`view` asks the app through a trait (`Backend`); its tests give it a fake. What concerns
windows (into the game, close the popup, quit) it returns as an effect for `ui` to carry out.

**Lost with the web view:** text cannot be selected with the mouse. An opened history row
has a button that copies its text.

## Decisions of the design

- **`iced::daemon`:** runs with no window, as bubble mode needs; main window and popup are
  opened and closed by `mode`'s actions. The popup is topmost, not in the taskbar.
- **Processor drawing only** (`tiny-skia`): no `wgpu`.
- **Drawing fault:** centred or right aligned text left parts of the old text on screen.
  `iced_graphics` is kept in `rust/vendor` with the fix until iced has it; its licence goes
  into `NOTICE.txt`.
- **Slow drag over a picture:** `iced_tiny_skia` shaded a whole picture for every repainted
  rectangle, even a bar 2 pixels thick, and a drag repaints several at each movement; over a
  maximized window that was about 0.1 s a frame. The copy in `rust/vendor` paints only the part
  within the rectangle. It also fills shapes with sharp edges, which the one-piece sides need.
- **Tray and one instance:** the `tray-icon` crate, and a named event of `lumina-overlay` that
  a second start sets.
- **The overlay opt-out** (an exported symbol, `app/build.rs`); it costs nothing, though the
  trial did not fail without it either.
- **Controls are of one height** (the owner): one padding and text size in `style.rs`.
- **Icons** are from the icon font of Windows, not emoji.
- **The app's icon** is drawn in `rust/app/icons/icon.svg`. From it are made `icon.ico` (the
  exe), `icon-32.rgba` (window and tray) and the extension's `icons/` and button; a change to
  the drawing is made to all of them.
- **Area borders are filled bars,** not stroked paths: the renderer repaints what changed by a
  path's bounds without its stroke width, which left ghosts of old borders.
  Each side is one piece, dashes and all: every changed piece is repainted on its own, and
  hundreds of dashes crossing another border made a drag crawl.
- **History draws every row.** Laying out and drawing the full history of 500 takes some tens
  of milliseconds at most, so drawing only the rows in view was dropped until scrolling proves
  rough in use.
- **The look is checked by pictures:** the screens render without a window (`iced_test`):
  `LUMINA_SHOTS=<folder> cargo test -p lumina-app -- --ignored`.

## Screens (the owner, 2027-01-01)

- **Reader:** the window to read, going into the game, the switch for reading aloud, the
  subtitle on screen and the history. Only what is used while playing.
- **Settings** (the gear, in both windows), in three tabs, by what they act on (2027-01-02):
  - **Màn hình**, reading a window of the screen: the profile, the language of its subtitles,
    for English the switch for translating with the speaking style and the words not
    translated, reading aloud with its volume, and the subtitle over the window.
  - **Giọng đọc**, for the window and videos alike, so shown whatever else is set: the voice,
    its speed, the fillers and the lowering of the other sound.
  - **Ứng dụng**: reading threads, the version and updates.
- **Words not translated** and **fillers:** a list each, opened from the settings; back leads there.
- **The main window opens where and as large as it was left** (`window` in `profiles.json`),
  in the middle of the screen the first time. Noted when it closes, not while it is moved, and
  given to Windows as a window placement, which brings back one whose monitor is gone.
- **Areas:** in the main window the picture takes the room left, in its own shape, and
  nothing scrolls. In the popup they are drawn on the game (below).
- **The window to read:** the field is one line, cut with "…" to the measured width
  (`screens/fit.rs`). Its list is our own, under the field and as wide as the app window, and
  names each window whole over as many lines as it takes: iced's list is only as wide as its
  field and gives each one line.

## The popup has no title bar (the owner, 2027-01-01)

None of the three window buttons: Esc, F8, the bubble or a click on the game close it. It is
dragged by the "Lumina" at its top and cannot be resized by hand.

## Drawing the areas on the game (the owner, 2027-01-01)

On the running game, not on a picture of it: a line may go before it is boxed.

- The popup becomes small, at the top middle of the game, with only the profiles, the two
  areas, "Mặc định" and "Xong". "Xong" or Esc leaves; Esc again closes the popup.
- The clear window dims the game and takes the drag; a click or right click there no longer
  closes the popup. The pointer is a cross.
- Each side of a border is a thin window of its own (`overlay/src/drawing.rs`), so a drag
  repaints nothing. One see-through picture as large as the game was the other way. The
  border being dragged is dashed, as on the picture.
- The subtitle and its button are hidden meanwhile. A drag becomes an area by the same rule
  as on the picture.

## Not known yet

- Whether the popup takes the focus when opened by F8 (the key is only read). If not:
  register the key too, or bring the popup up through the bubble's thread.

## Tests

- `view`: the cases of the old interface's tests, against a fake; `screens`: clicks and
  drags on the rendered widgets; `backend`: what the reader finds is kept, written and told.
- A second start ends at once (tried on the built app).

## Accepted when

The owner does with the new app everything done today, in the main window and in the popup
over a game, finds its look no worse, and it has not once come up black. Memory and CPU are
measured against today's.
