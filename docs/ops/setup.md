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
`data\` beside the exe (for `cargo run`, in
`rust/target/`).

Shortcuts in `scripts\`, to double-click or run from anywhere:

| Script | Does |
|---|---|
| `run-dev.bat` | builds and runs the app from the sources; R rebuilds and restarts it, Q quits |
| `build-dist.bat` | builds `dist\Lumina` and `dist\Lumina.zip` (see Package) |
| `clean-target.bat` | `cargo clean`, keeping the development run's `data\` |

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
| `cargo test -p lumina-fetch -- --ignored` | `rust/` | all of `models.json` from its release (about 200 MB) |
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
The app fetches every file of its models from it ([downloads](../architecture/downloads.md)).

1. Put the models in `models/`, then update the sums in `fetch_models.py`, `models.json`
   (release, sizes, sums), `NOTICE.md` and the figures in
   [training](../architecture/training.md).
2. Run the tests above and `bench.full` for each new recognizer; commit.
3. `python fetch_models.py --stage dist/models-v<n>`. Attach everything in that folder, with
   `LICENSE-Apache-2.0.txt` and `NOTICE.md`, and the licence and notice files of the voice
   and the translation model. Title: `Models v<n>`. Do not mark it as the latest release.
4. Start a clean package and let it fetch them.

Every description has this shape; only the "Changes" sentence differs:

    The models Lumina and `fetch_models.py` use: PP-OCRv5 text detector, English and Vietnamese
    subtitle recognizers, the ViVut voice and the lumina-en2vi translation model.

    Changes: <what differs from the release before>.

    Each is under its own licence; see the attached licences and NOTICE.md.

## Release the app

Only when the owner asks. `.github/workflows/release.yml` builds the release on GitHub, from
the tagged commit: it checks the tag against the versions, runs the quick tests and lints,
builds the package and makes a **pre-release** with `Lumina.zip`. The app passes a
pre-release over, so nobody is offered it yet.

1. Raise the version in `rust/Cargo.toml` and `browser-extension/manifest.json`
   (`rust/Cargo.lock` follows at the next build); commit and push.
2. Push the tag `vX.Y.Z`. Watch the run under the repository's Actions.
3. Try it. A new installation: unpack the pre-release's zip. The update to it: in an app
   already installed, turn on "Nhận cả bản thử nghiệm" in the settings; it is then offered the
   pre-release, as is everyone else who has it on.
4. If it is good, edit the release: untick pre-release and mark it as the latest. That is the
   file that was tried; nothing is built again. GitHub records the asset's SHA-256 itself.

A faulty pre-release is not rebuilt under its number: fix it and release the next one, or
those who tried it are never offered the repaired app.

The workflow can also be run by hand from the Actions page: it builds and keeps the zip with
the run, and releases nothing. Its actions are pinned by commit, and only the job that makes
the release, which runs none of the built code, may write to the repository.

## Publish the extension

Only when the owner asks. `build_package.py` also writes `dist\lumina-extension-store.zip`, the
extension without the manifest's `key`: upload that one in Partner Center (Edge Add-ons) and in
the Chrome Web Store's developer dashboard. A store takes an update only under a higher
version. The app lets each store's ID in
(`rust/feed`), so a release of the app that does must be out before the extension is.

## Try the capture on a window

From `rust/`:

    cargo run --release -p lumina-capture --example try_window            (lists windows)
    cargo run --release -p lumina-capture --example try_window -- "<window title>" 60

It reads the bottom of the window, prints each subtitle, saves `try_window.png` and prints
the processor time used.

## Package

    .venv\Scripts\python.exe build_package.py

Builds the exe and gathers `dist\Lumina\` and `dist\Lumina.zip` (see
[packaging](../architecture/packaging.md)). A build leaves `data\` there alone
and keeps it out of the zip. `build_package.py dist\next` builds elsewhere,
for when the app is running from `dist`.
