Status: built 2027-01-02, to be tried by the owner.

# Subtitles on a video's picture

The viewer can have the Vietnamese drawn over the video, in a look of their own, whether or not
it is read aloud. YouTube's captions stay as the viewer had them.

## In the panel

| Row | Choices (first in a new tab, or the first time) |
|---|---|
| Phụ đề | **Tắt**, Bên dưới, Chạy ngang |
| Cỡ chữ | Nhỏ, **Vừa**, Lớn: a share of the picture's height |
| Nền chữ | Không, **Mờ**, Đậm |
| Màu chữ | **white**, yellow, green, blue |

The look is remembered (the page's `localStorage`); whether there are subtitles is per tab, so
that a new tab does not take the app from the one that is heard.

- **Bên dưới:** one sentence, from its start until the next one starts or its time is over. It
  moves up while the player's controls show.
- **Chạy ngang:** each sentence crosses from right to left once, at one speed (the width in 8 s
  of the video), in the upper two thirds, at a height chosen by chance among the free ones. It
  flies whole (the owner: parts were hard to follow), wrapped in a block at most 44 % of the
  picture wide. Pause and rate follow the video; a move clears the picture. One that arrives
  late flies if it is still being said.
- While Lumina has words to show, YouTube's captions are put out of sight, its setting
  unchanged. With nothing from the app they stay.
- Hidden while an advertisement runs. Not shown in picture-in-picture.

## Where the words come from

The app: it has already joined the lines into sentences, and only it has the translation when
YouTube gives no Vietnamese. The page's `clock` says what it wants (`read`, `show`), and the app
sends `lines` back: the video, and for each sentence start, end and words. A Vietnamese track is
sent whole; a translated one as each sentence comes. English is never shown in its place.

Only the tab the app serves gets new sentences; another keeps those it has.

## Parts

    browser-extension/sites/captions.js    draws them; knows only the player and its clock
    browser-extension/sites/youtube.js     the panel, and what is wanted of the app
    rust/app/source/feed.rs                which sentences the page has been given
