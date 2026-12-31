"""Score the Rust reader on generated clips, on 2 CPU cores, with realistic timing.

Every run draws new sentences, so code cannot be fitted to particular texts. The seed is
printed only to reproduce a failure.

Also reported: processor time outside picture rendering per second of clip (cores busy) and
the peak memory of the process, the harness included.

Usage: python -m bench.score [--language en|vi] [--count 60] [--seed N] [--sheet wrong.png]
"""
import argparse
import ctypes
import secrets
import sys
import time
from collections import Counter
from ctypes import wintypes
from dataclasses import dataclass

import cv2
import numpy as np

from bench import rust_core, synth
from languages import LANGUAGES

LATENCY_LIMIT = 2.0
# Looks per second, as the app's.
FPS = 8.0
# Logical processors 0 and 2: two physical cores on a machine with hyper-threading.
TWO_CORES = 0b101


def pin_to_cores(mask):
    """Keep this process on the logical processors in `mask`, as a weak machine would."""
    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    # Without the types the handle is cut to 32 bits and Windows silently pins nothing.
    kernel32.GetCurrentProcess.restype = wintypes.HANDLE
    kernel32.SetProcessAffinityMask.argtypes = [wintypes.HANDLE, ctypes.c_size_t]
    if not kernel32.SetProcessAffinityMask(kernel32.GetCurrentProcess(), mask):
        raise ctypes.WinError(ctypes.get_last_error())


class VirtualClock:
    """Real computing time counts; sleeping is skipped so the benchmark runs fast."""

    def __init__(self):
        self.started, self.skipped = time.perf_counter(), 0.0
        self.cpu_started, self.cpu_skipped = time.process_time(), 0.0

    def now(self):
        return time.perf_counter() - self.started + self.skipped

    def free(self, work):
        """Run work whose time must not count (rendering the test frame)."""
        begin, cpu_begin = time.perf_counter(), time.process_time()
        result = work()
        self.skipped -= time.perf_counter() - begin
        self.cpu_skipped += time.process_time() - cpu_begin
        return result

    def cpu(self):
        """Processor seconds of all threads since the start, rendering left out."""
        return time.process_time() - self.cpu_started - self.cpu_skipped

    def sleep(self, seconds):
        self.skipped += seconds


@dataclass
class Grade:
    shown_ok: bool  # what appeared on screen is exactly the expected texts, in order
    final_ok: bool  # the same for the recorded lines
    latencies: list  # seconds from a text being complete to it being shown
    missing: int  # expected texts never shown correctly
    shown: list
    final: list
    cpu: float = 0.0  # processor seconds spent reading
    seconds: float = 0.0  # length of the run by the clip's clock


def grade(captions, events, completed):
    """Compare (kind, text, time) events with the captions, complete at `completed` seconds."""
    expected = [caption.text for caption in captions]
    shown = [(text, at) for kind, text, at in events if kind == "new"]
    final = [text for kind, text, _ in events if kind == "done"]
    latencies, missing, unused = [], 0, list(shown)
    for text, complete in zip(expected, completed):
        match = next((item for item in unused if item[0] == text), None)
        if match is None:
            missing += 1
        else:
            unused.remove(match)
            latencies.append(match[1] - complete)
    shown_texts = [text for text, _ in shown]
    return Grade(shown_texts == expected, final == expected, latencies, missing, shown_texts, final)


def run_clip(clip, reader):
    """Watch a clip with a reader of rust_core."""
    clock = VirtualClock()
    events = []

    def picture():
        image = clock.free(lambda: clip.frame_at(clock.now()))
        return image.tobytes(), image.shape[1], image.shape[0]

    def report(kind, text):
        events.append((kind, text, clock.now()))

    reader.run(picture, clock.now, clock.sleep, FPS, clip.end + 1.0, report)
    completed = [clip.complete] + ([clip.follow.appear] if clip.follow else [])
    result = grade(clip.captions, events, completed)
    result.cpu, result.seconds = clock.cpu(), clock.now()
    return result


def peak_ram_mb():
    """Peak working set of this process."""

    class Counters(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
            (name, ctypes.c_size_t)
            for name in ("peak", "current", "a", "b", "c", "d", "pagefile", "peak_pagefile")
        ]

    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel32.GetCurrentProcess.restype = wintypes.HANDLE
    kernel32.K32GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD]
    counters = Counters(cb=ctypes.sizeof(Counters))
    if not kernel32.K32GetProcessMemoryInfo(
        kernel32.GetCurrentProcess(), ctypes.byref(counters), counters.cb
    ):
        raise ctypes.WinError(ctypes.get_last_error())
    return counters.peak / 2**20


def labels(clip):
    return (f"edge: {clip.style}", f"lines: {clip.lines}", *sorted(clip.traits))


def main(argv=None):
    parser = argparse.ArgumentParser(description="Accuracy benchmark.")
    parser.add_argument("--language", default="en", choices=tuple(LANGUAGES))
    parser.add_argument("--seed", type=int, help="repeat an earlier run")
    parser.add_argument("--count", type=int, default=60)
    parser.add_argument("--sheet", help="save a picture of the clips that failed")
    args = parser.parse_args(argv)
    sys.stdout.reconfigure(encoding="utf-8")
    if sys.platform == "win32":
        pin_to_cores(TWO_CORES)

    rust_core.build()
    language = LANGUAGES[args.language]
    recipe = synth.recipe_for(language)
    model = rust_core.ROOT / "models" / language.recognizer
    reader = rust_core.reader(2, model)  # two threads, as the app's
    shown_ok = final_ok = expected = missing = 0
    latencies, failures = [], []
    cpu = seconds = 0.0
    seen, wrong = Counter(), Counter()
    start = secrets.randbelow(10**9) if args.seed is None else args.seed
    print(f"run seed {start}")
    for seed in range(start, start + args.count):
        clip = synth.make_clip(seed, recipe)
        result = run_clip(clip, reader)
        cpu, seconds = cpu + result.cpu, seconds + result.seconds
        shown_ok += result.shown_ok
        final_ok += result.final_ok
        expected += len(clip.texts)
        missing += result.missing
        latencies += result.latencies
        if any(value > LATENCY_LIMIT for value in result.latencies):
            values = ", ".join(f"{value:.2f}s" for value in result.latencies)
            print(f"late: seed {seed} {labels(clip)} {values}")
        seen.update(labels(clip))
        if not (result.shown_ok and result.final_ok):
            failures.append(clip)
            wrong.update(labels(clip))
            print(f"seed {seed} {labels(clip)}\n  want  {clip.texts}\n  shown {result.shown}\n  final {result.final}")
    late = sum(value > LATENCY_LIMIT for value in latencies) + missing
    print(f"clips exact on screen {shown_ok}/{args.count}, clips exact in record {final_ok}/{args.count}")
    print(
        f"texts {expected}, never shown correctly {missing}, late or missing {late}, "
        f"latency median {np.median(latencies):.2f}s max {max(latencies):.2f}s"
    )
    print(f"cpu {cpu / seconds:.2f} cores busy, peak RAM {peak_ram_mb():.0f} MB")
    print("failed clips by case:")
    for label, count in sorted(seen.items(), key=lambda item: -wrong[item[0]] / item[1]):
        print(f"  {label:22} {wrong[label]:3} of {count}")
    if args.sheet and failures:
        rows = [
            cv2.resize(clip.frame_at((clip.complete + clip.vanish) / 2), (1536, 120)) for clip in failures[:12]
        ]
        cv2.imwrite(args.sheet, np.vstack(rows))


if __name__ == "__main__":
    main()
