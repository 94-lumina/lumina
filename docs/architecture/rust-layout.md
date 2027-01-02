Status: all parts are written (2026-12-29); packaging in [packaging](packaging.md).

# Rust code organisation

For the app described in [desktop](desktop.md).

    rust/
      Cargo.toml            workspace; shared versions and lints
      core/                 lumina-core: reads pictures into subtitles
        src/lib.rs          public types only
        src/image/          mod.rs (Bgr), resize.rs, area.rs, gray.rs, morph.rs, warp.rs
        src/ocr/            engine.rs, detect.rs, geometry.rs, boxes.rs, recognize.rs,
                          text.rs, reader.rs, renewing.rs
        src/reading/        similarity.rs, vote.rs, mask.rs, area.rs, tracker/, runner/
        src/language/       mod.rs, one module per language (see languages.md)
        src/regions.rs      overlapping areas
        src/profiles.rs
      capture/              lumina-capture: Windows Graphics Capture, window list (without hidden ones)
      overlay/              lumina-overlay: the bubble over a game (see bubble.md)
      speech/               lumina-speech: Vietnamese text to speech (see speech.md)
      translate/            lumina-translate: English into Vietnamese (see translation.md)
      onnx/                 lumina-onnx: ONNX Runtime for the two above
      duck/                 lumina-duck: lowering the game's sound while a line is read
      feed/                 lumina-feed: the local server feeds of subtitles connect to
      fetch/                lumina-fetch: fetching the models a list names, checked by their sums
      py/                   lumina-py: binding for bench/ and training/
      app/                  the program: interface in iced (see ui.md); no reading logic
      vendor/               a crate of others with a fix of ours

## Dependencies go one way

          app -> capture -> core
                 app -> core
                 app -> overlay
                 app -> speech -> onnx
                 app -> translate -> onnx
                 app -> duck
                 app -> feed
                 app -> fetch
          py ----------> core

- `core` uses no Windows API, no interface library and no screen: it takes pictures through a
  `FrameSource` trait and reads them through a `TextReader` trait, so the reading rules are
  tested with fakes.
- `capture` is separate so that `core` builds and tests without Windows.
- `app` turns what the user does into calls and what is read into what is shown.

## Rules

- One responsibility per file; a file past about 400 lines is split.
- A threshold is a named constant in the module that uses it, with the reason as a comment.
- `core` returns errors (`thiserror`); no `unwrap` or `expect` outside tests.
- `unsafe` only in `capture` and `overlay`, each block with the reason it is sound.
- `cargo fmt` and `cargo clippy --all-targets -- -D warnings` are clean before a commit.
- Unit tests sit in their module; tests that need the models are in `core/tests/` and
  marked `#[ignore]`.
