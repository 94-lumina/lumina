Status: index.

# Architecture

- [desktop.md](desktop.md): why and how the app became Rust and Tauri; the spike.
- [rust-layout.md](rust-layout.md): crates, files and code rules of the Rust app.
- [rust-ocr.md](rust-ocr.md): finding and reading lines in `rust/core`.
- [rust-reading.md](rust-reading.md): the reading rules in `rust/core`.
- [rust-acceptance.md](rust-acceptance.md): Python binding of `core` and its benchmark check.
- [rust-app.md](rust-app.md): capture and the app.
- [bubble.md](bubble.md): the bubble over the game and its popup.
- [subtitle-overlay.md](subtitle-overlay.md): the subtitle shown over the game.
- [ui.md](ui.md): the interface in iced, and why it left the web view.
- [languages.md](languages.md): what the languages share and what is each one's own.
- [speech.md](speech.md): reading Vietnamese subtitles aloud.
- [translation.md](translation.md): English subtitles translated into Vietnamese.
- [sources.md](sources.md): where subtitles come from: a game's screen, YouTube and later feeds.
- [video-subtitles.md](video-subtitles.md): the Vietnamese drawn over a video's picture.
- [packaging.md](packaging.md): the Rust app as a folder that runs elsewhere.
- [downloads.md](downloads.md): the models the app fetches, and the app updating itself.
- [training.md](training.md): the trained recognizer, how to reproduce it and its limits.
- [system.md](system.md): accuracy pipeline, measured results, open items and verification.

The `.py` files that some of these name were the Python app, removed 2026-12-29; git has
them up to `6c7ec5b`.
