"""Grading of one benchmark clip."""
import subprocess
import sys
import time
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from bench import score  # noqa: E402
from bench.synth import Caption  # noqa: E402

CAPTIONS = (Caption("First line.", None, 0.5, 3.0), Caption("Second line.", None, 3.0, 6.0))


def test_grade_is_right_only_when_each_text_is_output_once_and_in_order():
    events = [("new", "First line.", 1.5), ("done", "First line.", 3.4),
              ("new", "Second line.", 4.5), ("done", "Second line.", 6.5)]
    result = score.grade(CAPTIONS, events, [0.5, 3.0])
    assert result.shown_ok and result.final_ok
    assert result.latencies == [1.0, 1.5]
    assert result.missing == 0


def test_grade_counts_a_missing_subtitle_and_a_wrong_extra_one():
    events = [("new", "First line.", 1.5), ("done", "First line.", 3.4),
              ("new", "Sec0nd", 4.5), ("done", "Sec0nd", 6.5)]
    result = score.grade(CAPTIONS, events, [0.5, 3.0])
    assert not result.shown_ok and not result.final_ok
    assert result.missing == 1


def test_grade_expects_silence_without_text():
    assert score.grade((), [], []).final_ok
    assert not score.grade((), [("new", "xx", 1.0), ("done", "xx", 2.0)], []).final_ok


@pytest.mark.skipif(sys.platform != "win32", reason="pins with the Windows API")
def test_the_benchmark_really_runs_on_the_cores_it_claims():
    # A child process, so that the pytest process itself is not pinned.
    code = (
        "import ctypes; from ctypes import wintypes; from bench import score;"
        "score.pin_to_cores(5); k = ctypes.WinDLL('kernel32');"
        "k.GetCurrentProcess.restype = wintypes.HANDLE;"
        "k.GetProcessAffinityMask.argtypes = [wintypes.HANDLE] + [ctypes.c_void_p] * 2;"
        "a, b = ctypes.c_size_t(), ctypes.c_size_t();"
        "k.GetProcessAffinityMask(k.GetCurrentProcess(), ctypes.byref(a), ctypes.byref(b));"
        "print(a.value)"
    )
    done = subprocess.run(
        [sys.executable, "-c", code], cwd=Path(__file__).resolve().parent.parent, capture_output=True, text=True, check=True
    )
    assert done.stdout.split()[-1] == "5"


def test_processor_time_of_rendering_is_not_the_readers():
    def busy():
        until = time.process_time() + 0.3
        while time.process_time() < until:
            pass

    clock = score.VirtualClock()
    clock.free(busy)
    assert clock.cpu() < 0.1
    busy()
    assert clock.cpu() > 0.2


@pytest.mark.skipif(sys.platform != "win32", reason="asks the Windows API")
def test_peak_memory_is_that_of_this_process():
    assert 10 < score.peak_ram_mb() < 100_000
