Status: done 2027-01-01, lowering the game's sound 2027-01-02; tried and accepted by the owner.

# Reading subtitles aloud

Vietnamese text is spoken by a synthetic voice while the owner plays. The speaker takes
Vietnamese text and does not care where it came from: read from the screen, or translated from
English ([translation](translation.md)).

Not here: other languages' voices, mood tags, streaming.

## The engine

ViVut 1.0 in Rust, ported by a spike of the owner's (`VI-speech`) that reads as the Python
package does (same token ids). Its code is copied into `rust/speech`, with its licence and
notice: the repository must build on its own.

| Way | For | Against |
|---|---|---|
| **ONNX Runtime, as the spike (chosen)** | works and is compared with Python | a second engine beside OpenVINO; `ort` is a release candidate |
| The voice model on OpenVINO | one engine, smaller | the model does not load there as it is (tried); it would have to be converted |
| A program of its own | its faults cannot stop the app | two processes to connect and package |

Rough cost, as the spike measured it: tens of milliseconds a line, about 0.1 GB of RAM, about
80 MB more to download. The prebuilt ONNX Runtime asks for a processor with AVX2 (not tried on
one without).

## What is spoken, and when

- A line is spoken when it is **first shown**. The recorded text is better, but exists only
  once the subtitle has left.
- Only while the switch is on (off at first) and there are Vietnamese lines: Vietnamese
  subtitles, or English ones being translated, of which the translation is spoken when it arrives.
- What is spoken is not what is shown: brackets with their contents and a leading `- ` are
  left out. A line with nothing left is silent. Shown and recorded text do not change.
- Sounds of hesitation ("hm", "uh", "ừm"...) are not read ("Bỏ từ đệm", on at first), with the
  punctuation on them; what is shown keeps them. The list is the user's, for all profiles. A
  word matches however long its letters are drawn out, not when shorter. Not in the list at
  first: sounds that answer, ask or feel ("ừ", "huh", "à", "ha").
- A mark read wrong is heard as a wrong tone.

## Queue

Lines are spoken in order. While one waits, the one playing is hurried, from where it is, to
about 1.4 times its speed, **keeping the pitch** (time stretching of the made audio, not the
voice model's `speed`, which cannot change a line already made). **No line is ever dropped** to
catch up (the owner's choice), so in fast dialogue the voice may run behind the screen.

Pausing, changing the subtitle language, choosing a window, switching off and unticking the
translation stop the voice and forget what waits. The voice is loaded for the first line; one that did not load is tried again
after switching off and on.

## Lowering the game's sound

While a line is read, the game can be made quieter ("Giảm âm game, video khi đọc", off at first;
for all profiles), to 30 % of what it was (10 to 80 %), through Windows' volume mixer: nothing is
done to the game itself, and it works on a game that runs as administrator.

- Only the sounds of the watched window's program, on every output. Some programs play from a
  process without a window, so they are matched by the program's file name too.
- Down and up take about 0.2 s; it stays low for 1 s after a line, so that it does not jump
  between lines. Pause, another window or language, and quitting put it back at once.
- A volume the user changes meanwhile is left as they set it.
- **Windows keeps a program's volume,** even after both have closed. So what to put back is
  written to `profiles.json` (`lowered`, sound by sound) first, and put back by the next start, or when the program is there
  again.
- The game's own voices get quieter with everything else: Windows knows one sound per program.
- Not reached: a game playing in exclusive mode (rare).

## Settings

Switch, voice (`vm_adam` at first), speed, volume, the fillers not read and the lowering of the game; kept in `profiles.json` (`speech`), for
all profiles. The switch and the volume are in the settings under "Màn hình", the switch
also on the reader's screen; the rest are under "Giọng đọc", which videos use too.
A video read from the browser has its own switch and volume (`video_volume`), set on the page
([sources](sources.md)); the lowering above is for its sound too, which the page does itself.

Each voice has **its own speed** (the voice model's `speed`), as they do not talk equally fast.
Only a speed that differs from the usual one is kept, and a button goes back to it.

| Voice | Usual speed |
|---|---|
| Adam `vm_adam`, Mai Anh `vf_mai_anh` | 1.2 |
| Đức Trí `vm_duc_tri` | 1.3 |
| Kim Thanh `vf_kim_thanh` | 1.4 |

Hurrying multiplies it (above).

## Parts

    rust/speech  lumina-speech: text in, samples out (the spike), spoken text, queue, stretching
    rust/app     hands each newly shown line to the voice's thread, plays, shows the settings
    rust/core    knows nothing of the voice; it only keeps the settings
    rust/duck    lumina-duck: lowering the game's sound, run on the voice's thread

The speaker runs on its own thread, so reading the screen never waits for it. If the voice
cannot load or fails, it is logged and shown; reading goes on.

Sound is played with `rodio`; the stretching is the project's own (`stretch.rs`), short enough
not to need a crate.

## Files and licences

The voice model, voices and dictionary are not in git and are not released by this repository:
`fetch_models.py` takes them from their owners' packages on PyPI (`vivut` 1.0.1, `sea-g2p`
0.13.1), each pinned by its checksum, and the package carries them. The tables derived from
ViVut (`rust/speech/data/frontend.json`) are in the repository and built into the program;
`rust/speech/export/export_for_rust.py` makes them again, with the expected ids of the tests,
when the version of ViVut changes. The owner chose this over a release of our own.

| What | Terms, listed in `NOTICE.md` and the package |
|---|---|
| ViVut code, model, voices | Apache-2.0 |
| `sea-g2p` library; Vietnamese entries of its dictionary | Apache-2.0 |
| English entries of the dictionary | the output of espeak-ng (GPL-3), see below |
| ONNX Runtime, QuickJS | MIT |

The Thai and Indonesian tables are removed, as they hold data that asks for credit.

**English entries:** the dictionary's author vouches only for the Vietnamese ones. Of 3,000
English words drawn at random, all were spelled in phonemes exactly as espeak-ng (`en-us`) says
them. GNU's FAQ holds that a program's output is in general not under its licence. The owner
ships the file as it is and says where it comes from. Before the app is ever sold, replace
these entries (the CMU dictionary is a candidate).

## In the package

The exe is linked against `DirectML.dll`, as the only prebuilt ONNX Runtime for Windows is.
It is loaded only when called (`/DELAYLOAD`), which on the processor is never, so the package
does not carry it. `msvcp140_1.dll` is carried for ONNX Runtime.

## Required tests

- Token ids equal those of the Python package (brought from the spike).
- Spoken text: brackets, leading dash, a line that is only a caption, Vietnamese letters.
- Queue, against a fake voice and output: order; hurried only while one waits; none is
  dropped; switched off or another language, nothing is spoken.
- Time stretching: shorter by the factor, the pitch unchanged.
- A voice that fails to load is reported and reading goes on.
- Lowering, against a fake mixer: down, held, back; off; released; the user's own change;
  put back after a run that ended or a program that closed while low.

## Accepted when

The owner plays with it: the voice follows the subtitles, hurried lines are still understood,
and the game does not suffer.
