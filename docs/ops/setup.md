Status: live document; last updated 2026-12-29.

# Run, test, build

Needs Rust (MSVC) and Python 3.12 in `.venv` with `requirements.txt`. The app itself
uses no Python: `.venv` gives the OpenVINO libraries, and runs `bench/`, the tests and the
package build. The models are not in the repository: `python fetch_models.py` downloads them
into `models/` from the release, and leaves alone any trained here. Training has its own environment, see
[training](../architecture/training.md).

## Run the app

    cd rust
    cargo run --release -p lumina-app

The app writes `result.txt` (overwritten at each start), `app.log` and `profiles.json` in
`%USERPROFILE%\SubtitleReader\`.

## Test

| Command | Where | What |
|---|---|---|
| `cargo test --workspace` | `rust/` | logic of core, capture and app |
| `cargo test --release -p lumina-core -- --ignored` | `rust/` | real models on the drawn bands of `tests/bands/` |
| `cargo test -p lumina-app -- --ignored` | `rust/` | pictures of the screens, into `LUMINA_SHOTS` |
| `pytest` | root | quick Python tests |
| `pytest -m ""` | root | also the binding, the reader and the generator; a few minutes |
| `pytest training -m ""` | root, in `train_env/venv` | training tools; a few minutes |

The model tests need `.venv\Lib\site-packages\openvino\libs` on `PATH` when run by cargo.
`cargo fmt` and `cargo clippy --workspace --all-targets -- -D warnings` before a commit.

Accuracy: `.venv\Scripts\python.exe -m bench.score --count 600 --seed N` (see
[rust-acceptance](../architecture/rust-acceptance.md)).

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
