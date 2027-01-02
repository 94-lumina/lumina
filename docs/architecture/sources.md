Status: approved 2027-01-02, reworked the same day (a video is read beside the game); all four
stages built.

# Sources of subtitles

The app is to read more than a game's screen: YouTube in the browser first, and later others
of the same kind (find the subtitles, say them in Vietnamese).

**A video is read beside the game, not instead of it** (the owner): play, hear the game's lines,
and hear an open YouTube tab at the same time. It is switched on **on the page**, not in the
app; the app only has to be running.

## Two kinds of source

| | Screen | Feed |
|---|---|---|
| What arrives | one subtitle as it appears, read by OCR | all lines with their times, ahead |
| Clock | now | the player's: position, playing, rate |
| Chosen | in the app, one window | on the page, by its own switch |
| History and `result.txt` | yes | no: the video has its subtitles |

**The app knows feeds, not YouTube.** A feed connects, names itself, sends a track, reports its
clock and says whether it wants to be read. A later source speaks the same messages.

Shared by both: translation (only when the lines are not Vietnamese), fillers, the voice and
its speed, as set for all in the app.

## On the page

A button with the app's icon, beside the captions button, opens a small panel: a switch to
**read aloud**, the **voice's volume**, and a **line of status** (app not open, no subtitles,
reading). Nothing else.

- [Subtitles on the picture](video-subtitles.md) are chosen in the same panel, and are apart from
  reading: either, both or neither.
- The icon is grey while neither is wanted.
- The panel is see-through and dark in either of YouTube's themes, as the player's own menu is.
- A press anywhere else closes it; one on the picture does not also pause the video.

- Off in a new tab; left on, it stays on for the next video of that tab.
- With several tabs on, the one that started playing last is read.
- The volume is kept by the app, in `profiles.json`, apart from the game voice's.

## One voice, the game first (the owner)

When both have a line, the video's sentence being said is finished, then the game's line is said
at once. The video waits and catches up by speaking faster. **No line is dropped**, and the
video is never paused or its speed changed.

## Timed reading

- Lines are joined into sentences: until `.?!…`, a pause of about 1.5 s, or a length limit.
  Captions in brackets and `♪` are not said.
- A sentence that ends within a line is cut there, and the next one's start is estimated from
  its place in the line. Not after a title, an initial or "e.g.", and not where either side would
  be fewer than 3 words.
- A sentence is to end before the next one starts. As it is started, the time left for that is
  worked out from the video's position and rate, and its sound is played as much faster as it
  takes, up to 1.8 times on the app's speed scale. Being a little late is allowed.
- While another sentence waits, it is hurried at least 1.4 times, as the game's lines are.
- Pause and seek follow the player: a paused video holds its sentence midway, a seek drops it.
- A seek into a sentence reads it from its start, with the time of the whole of it rather than
  what is left; with less than a third left, it is passed over.
- Sentences are made when their turn comes, not ahead: the time it takes to make one is not
  allowed for.

## English lines

When there is no Vietnamese, the app translates the English with the game's translation model
([translation](translation.md)), whether or not the screen's subtitles are translated.

- A few sentences ahead of the video, not the whole track: the game's lines share the thread.
- Neutral speaking style and no words kept untranslated: the profile's are the game's.
- Said in the video's order, each when it has come and is there. One that cannot be translated
  is passed over, and the page says so. It is asked again after
  a move in the video. A model that did not load is tried again with each new video or such a move.
- Nothing of it goes into the history or `result.txt`.
- Subtitles in any other language are not read.

## The video's sound

Lowered while a line of it is heard, when the app is set to lower sound, and to the level set
there for the game. The page changes the video element's own volume: the player's control stays
where it is and YouTube saves nothing. A volume the viewer sets meanwhile is the one lowered and
put back. It is raised again 0.6 s after the last line, so that it does not go up and down
between two, and at once when the tab is switched off. The game's sound is lowered for the
game's lines only.

## Messages

JSON over a WebSocket on this computer, port 47813. The app accepts only the extension's
origins, so that a web page cannot speak through it: loaded from a folder, its ID is fixed by
the public key in its manifest; installed from the Edge Add-ons store or the Chrome Web
Store, it has that store's ID, as the stores take no key. A tab switched off sends nothing, so the app has no switch of its own to keep. A
plain HTTP request is answered 204: the extension asks so before connecting, as a refused
WebSocket would be listed among its errors.

| From the feed | From the app |
|---|---|
| `hello`: name | `app`: what the app can do, first |
| `volume`: set on the page | `volume`: the one kept |
| `track`: title, language, lines (start, length, text) | `lower`: the share of its sound the video keeps, or null |
| `clock`: position, playing, rate, read, show | `voice`: false while the voice does not load |
| `gone`: the video was left, or the tab switched off | `translation`: false when a line could not be translated |
| | `lines`: sentences to be shown on the video |

**Versions need not match**: the browser updates the extension in its own time. The app names
what it can do (`read-switch`, `lines`); the extension locks what is not named and asks to
update Lumina. What a message lacks takes its usual value. A released message keeps its meaning:
a new meaning gets a new name.

## YouTube

The extension asks the player for its tracks and has the player load one. In order of
preference: Vietnamese by a person, automatic Vietnamese, YouTube's translation into
Vietnamese, English for the app to translate. Automatic lines overlap and most do not end a
sentence, hence the joining. A video without any subtitles cannot be read.

- Only a tab that is switched on has the player's captions touched; what the viewer had is put
  back.
- An advertisement's clock is not sent: its time is not the video's.
- The player asks for nothing before it has started, so the track comes once the video plays.
- A browser driven by a test program gets empty subtitles from YouTube. The connection is
  tried there with made-up ones; the real ones only in the owner's own browser.

## Parts

    browser-extension    the extension for Edge and Chrome: one script per website in sites/,
                         and the connection they share
    rust/feed            lumina-feed: the local server and the messages
    rust/core            joining lines and fitting speeds; tested with made-up lines
    rust/app/source      screen.rs, and feed.rs: what the voice is told as a video goes
    rust/app/speech.rs   one voice for both, the game first

## Stages

1. Make today's screen reading one source among possible ones. **Done.**
2. The extension with its button, and the video read in step beside the game, the game first.
   **Done.**
3. Fitting the speed, lowering the video's sound. **Done.**
4. English lines translated by the app when YouTube gives no Vietnamese. **Done.**

## Required tests

- Messages: a wrong origin is refused; broken messages do not stop the app.
- The messages of every released extension are still understood.
- Joining and speeds on made-up lines with times: overlaps, pauses, no punctuation.
- Timed reading against a fake voice and clock: order, none dropped, pause, seek, rate.
- One voice: a game line waits only for the sentence being said; video lines follow it.
- A switched-on feed changes nothing of the window that is read, and the reverse.
