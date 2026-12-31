Status: living log, newest last.

# Decisions

- 2026-12-25: train the English recognizer further on rendered subtitles, on CPU. Reason:
  texts that stayed wrong were never read right by any shipped model, so voting could not
  help. Decided by the assistant, as the owner asked for proposals to be carried out.
- 2026-12-25: video and live reading use only the trained recognizer; the second one (PP-OCRv6
  small) is removed. Reason: alone it scored as well or better. `ocr.py` keeps the shipped
  model, which is better on whole screens. Decided by the assistant.
- 2026-12-25: training may use the GPU; reading stays CPU only. Reason: the GPU
  only produces the same ONNX model, faster. Decided by the owner.
- 2026-12-25: Vietnamese is not started until the owner says so. Decided by the owner.
- 2026-12-25: order of work: choose preprocessing values on generated subtitles, cut CPU use,
  meet the delay steps, train more. Proposed by the assistant, agreed by the owner.
- 2026-12-25: preprocessing values stay (stretch, box ratio, line height, padding, detector
  size, score limits), first picked on sample screenshots. Reason: on generated frames only,
  no other value did better beyond noise (1,284 texts: 1,131-1,144). Decided by the assistant.
- 2026-12-25: keep rendering training lines on the CPU. Reason: 45% of its time is one blur
  that can be made cheap; a GPU renderer would be a second generator to keep equal. Decided
  by the assistant, agreed by the owner.
- 2026-12-25: show a subtitle once two readings are identical and 0.7 s have passed, not
  after a fixed 1.1 s. Reason: on recorded readings of 510 clips it was both faster and more
  often right. Decided by the assistant.
- 2026-12-25: train with about 40 open font families (Google Fonts, kept in `train_env/fonts`,
  not in the repo) and with backgrounds the benchmark does not draw. Fonts that show only
  capitals and the nine evaluation fonts are left out. Decided by the assistant.
- 2026-12-26: history and per-subtitle measurements are shown beside it. Asked for by the owner;
  design by the assistant.
- 2026-12-26: scan areas are kept in named profiles outside the program folder; the default
  one is fixed, named ones save by themselves. Asked for by the owner; design by the assistant.
- 2026-12-26: package with PyInstaller as one folder, not one file, so that it starts
  without unpacking. Decided by the assistant.
- 2026-12-26: plain `pytest` runs only the quick tests; window tests are invisible and asked
  for by name. Reason: the owner found the windows and the waiting tiresome.
- 2026-12-26: the video window moved from Tk and ffpyplayer to Qt (PySide6). Reason: the
  packaged app lagged and stopped painting when maximised. Measured Qt's raster, OpenGL and
  widget output; kept a graphics view with an OpenGL viewport, which allows drawing the
  areas on the video. Reported by the owner; decided by the assistant.
- 2026-12-26: where scan areas overlap, lines are detected on both together and each line is
  given to one area (see the player doc in git at `6c7ec5b`). Blanking the other area out would
  cut long lines; removing duplicates after reading cannot tell how far a cut line went.
  Reported by the owner; decided by the assistant.
- 2026-12-26: every line is also read in a widened box, taken only when its letters agree
  (see [system](architecture/system.md)). Widening every box spoiled letters. Accuracy was
  preferred to the extra delay, as the owner's principles rank it first and most texts stay
  well within 2 s. Decided by the assistant.
- 2026-12-26: run the models on OpenVINO with 1 thread, telemetry off. Reason: same ONNX
  files and same text, about half the CPU per call. Staying on Python: the time is spent in
  native code. Owner asked for less CPU; decided by the assistant.
  Its cache is limited to 16 input sizes; RAM is still about 300 MB above ONNX Runtime, which
  is accepted for half the CPU.
- 2026-12-26: read a settled subtitle only when its strokes change, and every 2 s; show after
  0.3 s instead of 0.7 s when every reading so far is the same. Owner asked for less CPU and
  earlier text; decided by the assistant.
- 2026-12-27: the app opens empty; a video or another program's window is chosen in it.
  Reading a game's window is the app's final purpose. Asked for by the owner; design by the
  assistant: Qt window capture, which needs no new package and sees covered windows.
- 2026-12-27: no rewrite in Rust for now; keep reading and UI apart so that another UI can
  be put on it. Reason: Python itself is about 13 MB and the time is spent in native code;
  Qt, the models and the engine would stay. A rewrite would redo the reading rules and their
  tests. Look again if the UI outgrows Qt Widgets. Proposed by the assistant.
- 2026-12-28: the build leaves out Tcl/Tk and the unused parts of Qt (1,255 files to 192,
  423 to 390 MB); still one folder. Reason: the owner found the build had too many files.
  Proposed by the assistant, agreed by the owner.
- 2026-12-28: rewrite the app in Rust with a Tauri interface; replaces "no rewrite in Rust
  for now" of 2026-12-27. Reason: fewer files, easier interface changes, performance (the
  assistant expects little CPU gain). Decided by the owner.
- 2026-12-28: no video player; the app only reads a game window. Decided by the owner.
- 2026-12-28: Rust reader first, interface after; accepted when not worse than Python on
  the benchmark, not identical line by line. Decided by the owner.
- 2026-12-28: later, a bubble in the game opens the app as a popup. Asked for by the owner.
- 2026-12-28: own image operations in Rust, no OpenCV bindings. Reason: on 2,000 lines they
  read as well as OpenCV's. Decided by the assistant, within the owner's "not worse".
- 2026-12-28: the in-game bubble supports borderless games only, as fullscreen hides it.
  Proposed by the assistant after the owner's test.
- 2026-12-28: OpenCV's `minAreaRect` is ported into Rust, rounding noise included. Reason:
  exact arithmetic put 23 boxes of 2,000 off by 2 to 3 px. Decided by the assistant.
- 2026-12-29: the Rust core is accepted on the benchmark, although its maximum delay was
  slightly higher. Reason: accuracy and median delay are not worse, and the
  maximum is one clip that neither reader reads right. Decided by the owner.
- 2026-12-29: the Tauri app is a small window with the subtitle as the main thing; scan areas
  are drawn on a separate screen. Decided by the owner.
- 2026-12-29: later, up to five scan areas, and a hotkey that reads a temporary area while
  playing and translates it at once; the Rust code only makes room now. Asked by the owner.
- 2026-12-29: the interface is React and TypeScript, not Svelte, with reusable parts as
  components of their own. Asked by the owner.
- 2026-12-29: the Tauri app is accepted without a CPU comparison with the Python app on the
  same scene (its use on a game was low). Decided by the owner.
- 2026-12-29: the Rust app is packaged as a folder to unzip, not an installer; the Python app
  is removed only after the owner has used the package. Proposed by the assistant, chosen by
  the owner.
- 2026-12-29: the removal of the Python app is accepted with the benchmark below the written
  mark (573-576 on screen against 579-581). Reason: with computing time as zero both cores
  give the same output on 600 clips, and read speed is the same. Decided by the owner.
- 2026-12-29: the repository holds no information about the computers used, no exact figures
  of one machine and no personal information but commit authors (see
  [overview](overview.md)). Decided by the owner.
- 2026-12-29: the bubble is a small rounded square; what lies over a program lies over the
  game only; simple or always-shown parts do not use WebView2; clicking the bubble is for
  working with the app. Decided by the owner.
- 2026-12-29: a button "Hiện trong game", also in the tray, leads to the bubble; minimising the
  app is an ordinary minimise again. Reason: the owner found it hard to discover. Asked for by
  the owner; the wording by the assistant.
- 2026-12-29: the bubble is for borderless and windowed games; in exclusive full screen it is
  locked. Reason: opening the popup minimises the game, which then comes back unreliably.
  Decided by the owner.
- 2026-12-29: the interface moves from Tauri and React to iced. Reason: the web view's process
  can be crashed by overlay programs, which we cannot prevent from our side; iced needs no
  credit shown. Decided by the owner.
- 2026-12-30: the subtitle over the game is an own layered Win32 window drawn with cosmic-text;
  it lies above the scan area (draggable while the popup is open) or, by choice, at the left of
  the game window. Decided by the owner.
- 2026-12-30: the button is named "Hiện popup trong game": it is about the bubble and popup only.
  No sample text over the game. Decided by the owner.
- 2026-12-30: the subtitle over the game is one box by the scan area, aligned left, centre or
  right; the place at the left of the window is dropped. It is dragged only while the popup is
  open, an icon beside it puts it back, and it shows without bubble mode. Decided by the owner.
- 2026-12-30: that icon shows only while the popup is open (clicks pass through the box in
  play); the box's side of the area goes by a fixed height, not by the text. Assistant's call.
- 2026-12-30: the reset button is round, with a reload icon, inside the frame's top right
  corner. Decided by the owner. It moves to the top left while the popup covers the right one.
  Assistant's call.
- 2026-12-30: while the popup is open a clear window covers the game, so that the pointer
  shows; a click on it only closes the popup. Chosen by the owner over moving the pointer.
- 2026-12-30: what lies over the game fades in and out (100 to 150 ms), text replacing text
  at once. Durations proposed by the assistant, accepted by the owner.
- 2026-12-30: an English word list chooses between readings that differ in a word, never
  writing a word of its own. ENABLE was taken because it is public domain and asks for no
  credit. Decided by the owner; the guards for names and abbreviations are the assistant's.
- 2026-12-31: try Vietnamese with a community model (Apache-2.0) before training one.
  Proposed by the assistant, asked for by the owner.
- 2026-12-31: the training fonts are listed with checksums, not committed: they can be
  downloaded, and shipping them means shipping their licences. Proposed by the assistant.
- 2026-12-31: train every sign subtitles may have, for both languages, rather than patch
  weights; both dashes are drawn and always written as the short one. Decided by the owner.
- 2026-12-31: publish the repository under the MIT licence with a new history; the old one
  stays private. Models stay in the repository, not in releases: they are small and a clone
  must run. Licence and history decided by the owner; keeping the models is the assistant's.
- 2026-12-31: the model tests read four drawn bands (`tests/bands/`) in place of game
  screenshots, which are not in the repository, and the comparison on screenshots is
  removed. They check that reading works, not accuracy. Asked for by the owner.
- 2026-12-31: the models are attached to a release, not kept in the repository, and no text
  of a real game is kept in it. Decided by the owner.

- 2027-01-01: in English a lone small L is read as a capital I where only an I makes sense;
  many fonts draw the two alike. A lone L that was meant can be changed. Decided by the owner.
- 2027-01-01: no measurement on real game pictures; the full measurement is not run in
  parallel or cached, so that its figures stay true. Decided by the owner.
