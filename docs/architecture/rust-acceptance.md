Status: accepted 2026-12-29; Python app removed and accepted by the owner 2026-12-29.

# `rust/py`, the benchmark and the Python tools

One reader, `rust/core`, is used by the app and, through a binding, by `bench/` and
`training/`, which stay Python. Not taken: keeping the Python reader for them (a second
reader that drifts, and training on other pixels than the app's).

## Binding

`rust/py` (crate `lumina-py`, PyO3), the module `lumina_py`:

    Reader(detector_path, recognizer_path, threads)
    Reader.run(frame, clock, sleep, fps, duration, report)
        frame()  -> (bytes of BGR rows, width, height) or None
        clock()  -> seconds
        sleep(seconds)
        report(kind, text)                 # "new": the text shown; "done": the recorded one
    Reader.read(bgr, width, height, areas=None, index=0) -> [(text, score)]
    Reader.read_line(...) / Reader.recognize(...)           # a cropped / a prepared line
    prepare_line(bgr, width, height) -> (bgr, width, height)
    stretch_line(bgr, width, height, stretch) -> (bgr, width, height)
    STRETCHES

- `run` reads one area, the whole picture. An exception in a callback stops the run and
  reaches the caller.
- Built with `cargo build --release`; the DLL is copied to a `.pyd`. No other build tool.
- PyO3 generates `unsafe`, so this crate alone does not inherit `unsafe_code = "forbid"`.
- `Reader::load` reads a blank picture and line once, so the first subtitle is not slower.

## Benchmark

    .venv\Scripts\python.exe -m bench.score --count 600 --seed N

It builds the binding, renders clips with known text and plays them to the reader on 2
pinned cores, and prints what is exact on screen and in the record, the delays, the cores
busy outside rendering and the peak RAM of the process. Compare two versions one right
after the other, with nothing else running.

## Accepting the Rust core (2026-12-29)

600 clips, seed 557343755, against the Python reader of that day.

| Measure | Python, two runs | Rust, first | Rust, after speedup |
|---|---|---|---|
| Clips exact on screen | 581, 580 | 577 | 581 |
| Clips exact in record | 583, 584 | 578 | 585 |
| Delay median | about 0.9 s | about 0.9 s | about 0.9 s |

- **First run failed:** cropping and resizing lines took 3 times as long as with OpenCV, so
  some subtitles were read too late. After the speedup (same output pixels) a whole read
  takes as long as Python's.
- **Maximum delay was not met:** about 3 s, slightly above Python's. It is one clip (seed
  557343808) that every run reads wrong, and alone it takes about as long with either.
  **The owner accepted it.**
- Two clips were wrong only with Rust (557343925, 557344023) and four only with Python.
- CPU about 0.3 cores and RAM about 0.7 GB (benchmark included), no higher than Python.

## Removing the Python app (2026-12-29)

Removed: the Python app and CLI with their tests and build script, and the scripts and Rust
tests that compared with records of them. With them went reading screenshots and video
files, and screen regions from the command line. `6c7ec5b` is the last commit that has all
of it. The detector moved into `models/` and git, so running and packaging no longer need
`rapidocr`; the shipped recognizer was not retrained.

Benchmark afterwards, same 600 clips; "then" is `c7f73d4`, the core that was accepted.

| Run | Exact on screen | In record |
|---|---|---|
| Then, at acceptance | 581 | 585 |
| Now, first | 576 | 578 |
| Then, rebuilt, same day as now | 579 | 580 |
| Now, right after | 573 | 581 |

- With computing time counted as zero, both cores give the same texts at the same times on
  all 600 clips (580 on screen, 582 in record).
- Read speed, the same work five times each in turns, was the same.
- So the gap on screen is not explained by the code; it is larger than the difference seen
  between two runs, so the mark set for the removal is not met. The owner accepted it.
