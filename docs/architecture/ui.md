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

    rust/app/src        what knows no framework: session, reading, history, entry,
                        result_file, log, stats, paths, mode, display
      model.rs          the state the interface is told
      backend.rs        the app behind the interface; signals from the other threads
      view/             what is shown (no window): state and update, texts, drag geometry
      screens/ style.rs iced widgets
      ui.rs tray.rs     windows and bubble as `mode` says; the tray
      main.rs           start, one instance, the reader's thread
    rust/vendor         iced_graphics with our fix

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
- **Tray and one instance:** the `tray-icon` crate, and a named event of `lumina-overlay` that
  a second start sets.
- **The overlay opt-out** (an exported symbol, `app/build.rs`); it costs nothing, though the
  trial did not fail without it either.
- **Controls are of one height** (the owner): one padding and text size in `style.rs`.
- **Icons** are from the icon font of Windows, not emoji.
- **Area borders are filled bars,** not stroked paths: the renderer repaints what changed by a
  path's bounds without its stroke width, which left ghosts of old borders.
- **History draws every row.** Laying out and drawing the full history of 500 takes some tens
  of milliseconds at most, so drawing only the rows in view was dropped until scrolling proves
  rough in use.
- **The look is checked by pictures:** the screens render without a window (`iced_test`):
  `LUMINA_SHOTS=<folder> cargo test -p lumina-app -- --ignored`.

## Not known yet

- Whether the popup takes the focus when opened by F8 (the key is only read). If not:
  register the key too, or bring the popup up through the bubble's thread.
- Not tried with a game, and not by clicks on the built app: the popup beside the bubble,
  the tray, choosing a window from the list.

## Tests

- `view`: the cases of the old interface's tests, against a fake; `screens`: clicks and
  drags on the rendered widgets; `backend`: what the reader finds is kept, written and told.
- A second start ends at once (tried on the built app).

## Accepted when

The owner does with the new app everything done today, in the main window and in the popup
over a game, finds its look no worse, and it has not once come up black. Memory and CPU are
measured against today's.
