Status: principles agreed with the owner on 2026-12-24; the app is built and right in the games
the owner tried, not yet on every generated clip.

# Overview

Live reader for English and Vietnamese subtitles: watches user-chosen areas of a game's window and shows
each subtitle once, with exactly the right text. It is to read subtitles from other sources too,
such as YouTube in a browser (see [sources](architecture/sources.md)).

## Principles (set by the owner)

1. **Target is 100% correct text.** A wrong character, space or punctuation mark is a bug.
   Every bug gets a countermeasure before, during or after OCR; none is filed as an
   accepted limitation.
2. **Show fast, in steps:** within 2 seconds of the subtitle appearing, then 1.5, then 1.
3. **Show only the final, best result**, once per subtitle. No provisional or flickering text.
4. **`result.txt` holds the correct text**, one line per subtitle.
5. **No dependency on any particular video.** No rule, threshold or region may be derived
   from, or tuned to, a specific clip. Text from sample images or videos never goes into
   training data.
6. **The user chooses the scan area.**
7. **CPU only**, usable on a weak machine.
8. **Analyse and agree on the approach before writing code.**
9. **CPU and RAM use are optimisation criteria**, measured and reported with accuracy and
   delay.
10. **From one to many means generalising.** When something that had one case gets a second,
    restructure it into a shared part and one part per case; do not keep the first as the
    default and bolt the others on. **Languages are equals.**

## What the repository may hold (set by the owner)

- **Nothing about a computer used to develop or test:** hardware, system version, screen,
  installed programs, folder paths. Paths that every Windows has, and made-up ones in tests,
  are fine.
- **No figures of one machine.** Where CPU, RAM, time or speed must be kept, write them
  roughly ("about 0.3 cores", "about 1 s") and do not say what they were measured on.
- **No personal information.** The name and email of a commit's author are the exception.
- **Nothing of a real game:** no text and no screenshots, in files, tests or measurements.

## Where it stands

In games the owner tried, every subtitle was right (owner's report, 2026-12-31). On generated
clips about 1 subtitle in 100 is not exact on screen in English and 1 in 12 in Vietnamese (200
clips each, see [languages](architecture/languages.md)); the median delay is about 1 s, the
maximum about 3 s; reading takes about a third of a processor core and about 0.7 GB of RAM
(see [rust-acceptance](architecture/rust-acceptance.md)).

## Reporting rule

"100%" is claimed only for a test set on which it was measured; the report names the set.
