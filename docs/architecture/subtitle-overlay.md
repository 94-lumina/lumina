Status: done 2026-12-31, tried by the owner in games.

# The subtitle over the game

The subtitle, and how it was read, shown over the game so that the popup need not be opened.

## What the owner asked

- Checkboxes, one each: original text, translated text ([translation](translation.md)), first read,
  settle time, matching readings. Only the original text is ticked at first. Ticks are kept.
  Whether English is translated is a switch of its own ([translation](translation.md)).
- One place for the box, by the scan area, with three alignments: left, **centre** (the
  default), right.
- It is dragged only while the popup is open, when its frame always shows, empty if need be.
- Once dragged, an icon button in the frame puts it back; no button otherwise.
- It is not part of bubble mode: "Hiện popup trong game" is about the bubble and popup only.
- No made-up text stands in when there is no subtitle.

## Technology

| Way | Trade-off |
|---|---|
| A see-through iced window | its processor drawing presents with `BitBlt`, which keeps no per-pixel alpha; it would need the graphics card |
| Drawing inside the game (a hook) | works in exclusive full screen too; anti-cheat may ban the player. Rejected |
| **Own layered Win32 window (chosen)** | what the bubble uses; light, takes no focus, lets clicks through; not shown in exclusive full screen |

Text is drawn with **`cosmic-text`**, already in the app, and the box by our own code: safe,
testable pixel by pixel. The fonts are ones every Windows has.

## When it shows

| | box |
|---|---|
| nothing ticked, no game window, game minimised or hidden, exclusive full screen | none |
| the game has the focus | when there is a subtitle; clicks pass through |
| the popup is open (game or popup has the focus) | always: a frame with a border, draggable |
| anything else has the focus, the main window too | none: it lies above all windows |

Paused: no subtitle, so only the empty frame while the popup is open.

## The pointer while the popup is open

A game hides the pointer over its own window, even without the focus. So while the popup is
open a clear window (opacity 1 of 255, or clicks would fall through) lies over the game, under
the popup, frame, button and bubble: the arrow shows everywhere. A click on it closes the
popup and gives the game the focus; it does not reach the game.

## Fading

| What | In | Out |
|---|---|---|
| subtitle coming or going | 100 ms | 150 ms |
| frame and reset button | 150 ms | 150 ms |
| the button's rim under the pointer | 100 ms | 100 ms |

One subtitle replaces another at once, so that reading is not held up. A box turning into a
frame, or back, is mixed from one picture to the other. Alt-tab, minimising and the game's end
hide at once. A timer runs only while something is fading.

## Where it lies

- The **slot** is a strip as wide as the first area in use (at least 360 px at 100% scaling,
  never wider than the window) with one fixed edge; the text is aligned left, centre or right
  in it, so the box hugs the text but keeps that side.
- Above the area, growing upward. With no room there (the area is at the top), below it,
  growing downward. An area too tall for both: at the top of the window, over the area.
  "Room" means a fixed height (three lines and the small line), so the box never changes
  sides as the subtitle changes.
- **Frame** (popup open): the slot wide and that height, more for a longer subtitle.
- **Dragged**: the slot's left, right and fixed edge are kept per program as shares of the
  window; dropped in the upper half it grows downward. Text size and alignment do not move
  it, nor does drawing the area anew. Dropped about where it lies by itself, it counts as not
  dragged.
- **Reset button**: its own small window, round, with a reload icon from a font, inside the
  frame's top right corner; in the top left one while the popup covers the right. Shown with
  the frame once dragged, never while playing: the pointer goes through the box there.
  Its round rim shows only under the pointer.
- While the popup is in front, box and button go right under it.
- Behind the text a dark ground, a little see-through; corners rounded.

## Parts

    rust/core    profiles.rs: "overlay" (ticks, alignment) and "overlays" (dragged slots)
    rust/overlay subtitle.rs: layout and pixels, fade.rs: what is seen at a moment,
                 both pure; window.rs: `OverGame`, the bubble,
                 subtitle, reset and clear windows on one thread, following the game
    rust/app     which lines to show, from the history; the block of choices. `OverGame`
                 lives while a game window is chosen; bubble mode only shows its bubble

`overlay` is told ready-made blocks of (text, small line) and knows nothing of reading.
Capture takes the game's window only, so the overlay is never read back.

    OverGame::set_bubble(shown)
    OverGame::set_subtitle(Subtitle { on, blocks, align, area, dragged })
    OverGame::set_popup(Option<window>)       // the frame is dragged while there is one
    report(SubtitleMoved(Option<Anchor>))     // None: back to where it lies by itself
    report(ClickedOutside)                    // on the clear window

## Required tests

- Ticks, alignment and place: defaults, kept across a restart, nonsense falls back.
- Blocks: one per area with a subtitle on screen; only the ticked parts; paused, none.
- Layout: above; below at the top; over a tall area; the side does not depend on the text;
  alignment keeps its edge; a dragged slot wins; always inside the window; a drop near the
  usual place counts as not dragged; the button in the frame, out from under the popup.
- Pixels: see-through corners, premultiplied alpha, wrapping, Vietnamese letters, a border
  on the empty frame, the icon.
- Windows: click-through until draggable; frame without a subtitle only while draggable; a
  press of the button reports the reset.
- Fading: a share of the time gives a share of the opacity; turning back midway starts where
  it was; one picture mixes into another over the area of both; text replaces text at once.
- Clear window: as large as the game's, under frame and popup; a click on it is reported.
- Interface: each box and alignment says its change; the translated one only for English.

## Accepted when

The owner plays with it: readable over the game, follows it, never takes focus or a click,
and no frame rate loss is noticed.
