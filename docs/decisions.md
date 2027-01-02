Status: living log, newest last.

# Decisions

Why something is as it is, where the code and the other docs do not say. An entry needs all
three: there was a real alternative, the reason cannot be seen elsewhere, and a later change
would likely undo it without knowing. A replaced decision is edited or deleted (git keeps the
history). Nothing here binds the owner: a new request overrides it.

- 2026-12-25: one recognizer reads, not two that vote; the second (PP-OCRv6 small) was
  removed, as the first alone scored as well or better. Decided by the assistant.
- 2026-12-25: the preprocessing values (stretch, box ratio, line height, padding, detector
  size, score limits) stay: on generated frames no other value did better beyond noise.
  Decided by the assistant.
- 2026-12-25: training lines are rendered on the CPU: a GPU renderer would be a second
  generator to keep equal, and the slow part is one blur that can be made cheap. Proposed by
  the assistant, agreed by the owner.
- 2026-12-26: where scan areas overlap, lines are found on both together and each is given to
  one area. Blanking the other area cuts long lines; removing duplicates after reading cannot
  tell how far a cut line went. Decided by the assistant.
- 2026-12-26: every line is also read in a widened box, taken only when its letters agree:
  widening every box spoiled letters. The extra delay is accepted for the accuracy. Decided by
  the assistant.
- 2026-12-28: `minAreaRect` is OpenCV's ported with its rounding: exact arithmetic put some
  boxes 2 to 3 px off. Do not "fix" the rounding. Decided by the assistant.
- 2026-12-30: the word list is ENABLE because it is public domain and asks for no credit; the
  owner wants no attribution duty from it. Decided by the owner.
- 2026-12-31: signs a recognizer lacks are taught by training, not by patching its weights.
  Decided by the owner.
- 2027-01-01: the full measurement caches no pictures: drawing is a small share of the time,
  and stored video frames would fix the moments the app looks at, which changes what is
  measured. Proposed by the assistant, agreed by the owner.
- 2027-01-01: the voice runs on ONNX Runtime beside OpenVINO: its model does not load on
  OpenVINO as it is. Proposed by the assistant, agreed by the owner.
- 2027-01-01: the voice's dictionary ships with its English entries, which are espeak-ng's
  output; to be replaced before the app is ever sold ([speech](architecture/speech.md)).
  Decided by the owner.
- 2027-01-01: the translation runs on ONNX Runtime, not CTranslate2, which its model is also
  released for: no third engine in the package. Chosen by the owner.
- 2027-01-02: a video is read beside the game, switched on on its own page, not chosen in the
  app in the game's place; when both have a line the game's goes next, the video neither paused
  nor talked over. Decided by the owner ([sources](architecture/sources.md)).
- 2027-01-02: the package carries no models: the app fetches them, pinned by its own version,
  so that an update is small. A full offline zip is not made for now. Agreed by the owner
  ([downloads](architecture/downloads.md)).
- 2027-01-02: the user's files and the models lie beside the exe, not in the user's profile:
  the app is one folder to carry or delete. Decided by the owner.
- 2027-01-02: the app and the extension are not asked to be of one version; the app names what
  it can do. A store updates the extension in its own time. Agreed by the owner
  ([sources](architecture/sources.md)).
- 2027-01-02: releases are built by GitHub from the tag, not on a developer's computer, and
  start as pre-releases: the owner tries the zip before the app offers it. Proposed by the
  assistant, agreed by the owner ([setup](ops/setup.md)).
- 2027-01-02: a release is tried through a switch in the settings that takes pre-releases,
  under a plain `X.Y.Z`: a suffix like `-rc1` would mean building again for the real release,
  and the extension's manifest takes none. A number whose pre-release was faulty is skipped.
  The switch is shown, not hidden in the file, so that others can help to try.
  Proposed by the assistant, agreed by the owner ([downloads](architecture/downloads.md)).
