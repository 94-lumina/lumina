Status: live document; last updated 2027-01-01.

# Run, test, build

Needs Rust (MSVC) and Python 3.12 in `.venv` with `requirements.txt`. The app itself
uses no Python: `.venv` gives the OpenVINO libraries, and runs `bench/`, the tests and the
package build. The models are not in the repository: `python fetch_models.py` downloads them
into `models/` from the release, the voice into `models/speech/` from PyPI and the translation
model into `models/translation/` from its own release, and leaves alone any trained here. Training has its own environment, see
[training](../architecture/training.md).

## Run the app

    cd rust
    cargo run --release -p lumina-app

The app writes `result.txt` (overwritten at each start), `app.log` and `profiles.json` in
`%USERPROFILE%\SubtitleReader\`.

## The browser extension

In Edge: `edge://extensions`, turn on developer mode, "Load unpacked", choose
`browser-extension` (of the repository, or of the packaged app's folder). After a change to it, press "Reload" there and reload the video's page.
Then switch reading on with Lumina's button on the video. Its tests:
`node --test "browser-extension/tests/*.test.js"`.

## Test

| Command | Where | What |
|---|---|---|
| `cargo test --workspace` | `rust/` | logic of core, capture and app |
| `cargo test --release -p lumina-core -- --ignored` | `rust/` | real models on the drawn bands of `tests/bands/` |
| `cargo test -p lumina-app -- --ignored` | `rust/` | pictures of the screens, into `LUMINA_SHOTS`; plays a spoken line |
| `cargo test --release -p lumina-speech -- --ignored` | `rust/` | the voice, against the files in `models/speech/` |
| `cargo test --release -p lumina-translate -- --ignored` | `rust/` | translation, against its release's cases |
| `pytest` | root | quick Python tests |
| `pytest -m ""` | root | also the binding, the reader and the generator; a few minutes |
| `pytest training -m ""` | root, in `train_env/venv` | training tools; a few minutes |

The model tests need `.venv\Lib\site-packages\openvino\libs` on `PATH` when run by cargo.
`cargo fmt` and `cargo clippy --workspace --all-targets -- -D warnings` before a commit.

## Measure accuracy

Run the smallest measurement that can see the change; do not run a longer one unasked.

| What changed | Command, from the root with `.venv\Scripts\python.exe` | Takes |
|---|---|---|
| a rule that only repairs text | `-m bench.full <recognizer.onnx> --no-bench` | about 1.5 min |
| the recognizer, or before a release | `-m bench.full <recognizer.onnx>` | about 12 min |
| finding or following lines (benchmark only) | `-m bench.score --count 200 --seed N` | about 10 min |

Vietnamese: `bench.full` and `bench.score` take `--language vi`. The long acceptance run of 600 clips is in
[rust-acceptance](../architecture/rust-acceptance.md).

## Release the models

Only when the owner asks. A release is never overwritten; the next one is `models-v<n>`.

1. Put the models in `models/`, then update `RELEASE` and `SHA256` in `fetch_models.py`,
   `NOTICE.md` and the figures in [training](../architecture/training.md).
2. Run the tests above and `bench.full` for each new recognizer; commit and push.
3. Attach the three models, `LICENSE-Apache-2.0.txt` and `NOTICE.md`. Title: `Models v<n>`.
4. Download into an empty folder with `fetch_models.fetch` to check the sums.

Every description has this shape; only the "Changes" sentence differs:

    The models `fetch_models.py` downloads: PP-OCRv5 text detector, English and Vietnamese subtitle recognizers.

    Changes: <what differs from the release before>.

    They are under the Apache License 2.0; see NOTICE.md for their sources and the changes made.

## Try the capture on a window

From `rust/`:

    cargo run --release -p lumina-capture --example try_window            (lists windows)
    cargo run --release -p lumina-capture --example try_window -- "<window title>" 60

It reads the bottom of the window, prints each subtitle, saves `try_window.png` and prints
the processor time used.

## Package

    .venv\Scripts\python.exe build_package.py

Builds the exe and gathers `dist\Lumina\` and `dist\Lumina.zip` (see
[packaging](../architecture/packaging.md)). `build_package.py dist\next` builds elsewhere,
for when the app is running from `dist`.
