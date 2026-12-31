Status: done 2026-12-29, accepted by the owner.

# The bubble and its popup

While a game is read, a small square button lies over the game. Clicking it opens the app's
interface to work with: history, areas, profiles, pause.

## The owner's requirements

- A small square with rounded corners, not necessarily a round bubble.
- What lies over another program lies over **that game only**: not over other programs
  when the game is minimised or not in focus. Hiding it then is fine.
- Parts that are simple or always shown do not use WebView2, to save resources.
- Clicking it is for working with the app; the game may lose focus meanwhile.
- **Borderless and windowed games only** (decided after the trial): in exclusive full screen
  the button is locked. A popup that minimises the game gives nothing over leaving the game.

- A key opens the popup too (added later): in many scenes the game takes the pointer away.

**Not now:** the translated subtitle overlay.

## Approaches

Staying over the game only:

| Way | Trade-off |
|---|---|
| Owned by the game's window | Windows orders and hides it, but the two programs' input queues are tied and a hung app can hang the game. Rejected |
| Placed just above the game, not topmost | stays while the game is unfocused but seen; must be placed again at every activation, flickers |
| **Topmost, hidden unless the game is in focus (chosen)** | simple and steady; hidden while the user works on a second screen |

Drawing without WebView2: **an own layered Win32 window (chosen)** against egui or Slint,
which are heavier and awkward to make see-through without taking focus.

## What the user sees

    main window ── button "Hiện popup trong game" (or in the tray) ──> bubble mode, game in focus
    bubble mode ── click the bubble, or F8 ──> popup beside it
    popup ── Esc, click elsewhere, the bubble again, or F8 ──> bubble mode, game in focus
    bubble mode ── tray icon, "open window" in the popup, or game gone ──> main window

- The button is off until a window is watched. Minimising is an ordinary minimise (the owner
  found minimising a hidden way into the game). Closing the main window quits.
- The game is gone when its window is destroyed or stays hidden for half a second.
- **Bubble mode has no WebView2 process.** The reader goes on reading.
- **Exclusive full screen** (see below): the button and the tray entry are off, with a line
  saying why, and a bubble already there hides while the game is so.
- **Tray icon**, always: it opens the main window and quits. Without it a hidden bubble
  would leave no way to the app.
- Starting the app again shows the running one instead of a second copy, which would
  overwrite its files.
- The popup is the same interface as the main window, plus "open window" and "quit". It is
  topmost, not in the taskbar, and stays on the game's screen.

## The bubble

- About 40 px at 100% scaling, scaled with the screen; a dot tells reading, paused or
  error. No text.
- Dragged anywhere within the game's window; a short movement is a click. It never takes
  focus.
- Its place is kept per program as a share of the free space in the window, so a changed
  size keeps it inside. New key `bubbles` in `profiles.json`. First place: right edge, a
  quarter down.
- Shown when the window in focus belongs to the game or to this app, and the game is not
  minimised or in exclusive full screen. It follows the game when that moves.

**F8** does what a click does. While the bubble shows, its thread reads the key's state
every 30 ms (`GetAsyncKeyState`); `app.log` gets "mode: F8". The game gets the key too.

**A game run as administrator** hides its keys from a program without those rights, so F8 is
dead over it (confirmed by the owner). The main window then says so and offers to reopen the app
as administrator: the new one is told which process to see ended (`--after`) and which window
to go on reading (`--watch`). The history on screen and `result.txt` start anew. The single
instance event is open to the user's desktop, so that a plain second start still reaches an
app that runs as administrator.
Registering it (`RegisterHotKey`) was tried first: the owner could close the popup with it but
not open it from the game. Fixed for now.

## Telling full screen

`SHQueryUserNotificationState` answers "a full screen Direct3D program is running" for
exclusive full screen and not for borderless or windowed (seen on one game, with the bubble
over it too). The window's size does not tell them apart. It speaks of whatever is in front,
so the app looks every half second and remembers per watched window:
`overlay::full_screen` trusts "yes" from the game in front, "no" only if it is not minimised.
A game not yet seen in front counts as not full screen; if it turns out so within 5 s of going
into it, the main window comes back.

## Parts

    rust/overlay  lumina-overlay: the layered window, its drawing, following the game
    rust/app      bubble mode, the popup window, tray icon, one instance, history
    rust/ui       history comes from the app; two buttons in the popup

`overlay` knows nothing of reading and, with `capture`, may use `unsafe`. It runs its own
thread and message loop; it learns of focus and movement from `SetWinEventHook` outside the
game's process (nothing is injected).

    OverGame::start(target_window, place, report) -> OverGame  // closed when dropped
    OverGame::set_bubble(shown)                 // the rest: see subtitle-overlay.md
    OverGame::set_status(Reading | Paused | Error)
    report(Clicked | Moved(Place) | Focus(Owner) | Gone | KeyPressed)

**History moves into `rust/app`** (now in the interface, so closing the window would lose
it): same limit of 500, a report of a known subtitle updates its row, a cleared one does
not come back. A new window asks for it, then listens.

## Spike results (2026-12-29)

A throwaway program, tried on made-up windows and by the owner on a game.

| Question | Result |
|---|---|
| A native non-activating window over the game | clicked and dragged; keyboard and controller still reach the game. In full screen a click minimises it |
| Hiding and following | right on alt-tab, minimise and move. Over a game run as administrator the bubble works; F8 needs the same rights |
| Closing the webview | its processes end, about 0.2 GB is given back; reopening takes under 1 s, so no hidden popup is kept |
| Cost to the game | no frame rate loss noticed; the borderless game tried did not pause or mute while the popup had focus |

In full screen the game was brought back once by Esc, later mostly not, by the app, the
throwaway or by hand; a popup set to never take the focus still minimised it. Hence the rule
above.

Learned:

- Close on lost focus only after the popup has had it once, else it closes while opening.
- Drag from the message's cursor position, not the current one.
- Destroying a webview window takes a moment: keep an own open flag.

## Built (2026-12-29)

`rust/overlay` is the bubble, `rust/app/src/mode.rs` decides which of the main window, bubble
and popup are up (tested alone), `ui.rs` carries that out. The paragraphs below were seen
with the earlier interface in a web view ([ui](ui.md)).

Seen on the packaged app: going into bubble mode closes every webview process
(about 0.2 GB less); a second start brings up the first and keeps its files; the main window
comes back when the game closes; closing it ends the program. With real clicks and drags: the
bubble shows with its dot (grey while paused), is dragged and stays there; the popup opens
beside it with the history, closes by Esc (game back in focus) or a click on the game, and its
"open window" and "quit" work. Not tried: the tray icon, a real game.

Pressing a popup button through UI Automation, unlike a click, closed the popup once; the
cause is not known.

A popup was once all black until closed and opened again (the owner; cause not known).
`app.log` now gets "popup drawn" once its page is painted, and any error of the interface.

## Required tests

- Shown or hidden for each case: game, this app, another program in focus; game minimised.
- A place becomes pixels inside the window at every size, and back; click against drag.
- The drawn square: corners see-through, colours premultiplied, one dot colour per status.
- History in `app`: update, clear, limit.
- The popup's place stays on the screen.
- A press of the key is told once, and only while watched.

## Accepted when

The owner plays with it: the bubble shows over the game only, a click opens the popup and
closing it returns to the game, and in bubble mode the app takes clearly less memory than
with the main window (about 0.2 GB less expected).

## Limits

- Exclusive full screen has no bubble. Telling it rests on what Windows reports; other games
  may differ.
- In a game that hides or locks the cursor the bubble can be clicked only when the cursor
  shows (menus); F8 works then too. A controller has no way to open the popup.
- Reopening as administrator is not tried yet, nor a second start while the app runs so.
- Anti-cheat: nothing touches the game's process, but no game is guaranteed.
- A game may mute or pause while the popup has focus.
