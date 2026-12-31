"""The Rust reader with its real models, on pictures, through lumina_py."""
import ctypes
import sys
import time
from ctypes import wintypes
from pathlib import Path

import numpy as np
import pytest
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

from bench import rust_core, synth  # noqa: E402

pytestmark = [
    pytest.mark.slow,
    pytest.mark.skipif(sys.platform != "win32", reason="builds a Windows module"),
]


@pytest.fixture(scope="module")
def reader():
    rust_core.build()
    return rust_core.reader(threads=1)


def texts(found):
    return [text for text, _ in found]


def test_a_drawn_subtitle_band_is_read_exactly(reader):
    picture = np.array(Image.open(ROOT / "tests/bands/plain.png").convert("RGB"))[:, :, ::-1]
    found = rust_core.read(reader, picture)
    assert texts(found) == ["At our camp, beyond the marsh, the Quiet Vale."]
    assert 0.8 <= found[0][1] <= 1.0


def test_a_blank_picture_has_no_lines(reader):
    assert rust_core.read(reader, np.zeros((300, 1200, 3), np.uint8)) == []


def test_each_of_two_overlapping_areas_reads_exactly_its_own_lines(reader):
    picture = Image.fromarray(np.full((600, 2560, 3), 90, np.uint8))
    draw = ImageDraw.Draw(picture)
    font = ImageFont.truetype("georgia.ttf", 36)
    side_lines = ["The harbour was quiet that evening. Nobody came.",
                  "We have packed every box since the early spring. Come", "along."]
    for number, line in enumerate(side_lines):
        draw.text((2520, 188 + number * 60), line, font=font, fill=(245, 245, 245), anchor="ra")
    draw.text((900, 470), "Meet me at the old mill.", font=font, fill=(245, 245, 245), anchor="ma")
    image = np.array(picture)[:, :, ::-1]
    # The wide area covers the start of the side lines; the side area is drawn a bit tight.
    areas = [(0.047, 0.32, 0.715, 0.62), (0.655, 0.305, 0.337, 0.29)]
    read = [texts(rust_core.read(reader, image, areas=areas, index=index)) for index in range(2)]
    assert read == [["Meet me at the old mill."], side_lines]


def test_an_area_that_is_off_has_no_lines(reader):
    image = np.zeros((300, 1200, 3), np.uint8)
    assert rust_core.read(reader, image, areas=[None, (0.0, 0.0, 1.0, 1.0)], index=0) == []


# Generated clips whose line the detector boxes so tightly that a mark at its end is cut off.
@pytest.mark.parametrize("seed", [111000010, 111000056, 111000062])
def test_marks_at_the_ends_of_a_line_are_not_cut_off(reader, seed):
    clip = synth.make_clip(seed)
    frame = clip.frame_at(min(clip.complete + 1.0, clip.vanish - 0.3))
    assert " ".join(texts(rust_core.read(reader, frame))) == clip.text


def test_model_threads_sleep_between_reads(reader):
    # Spinning while waiting kept 1.5 extra cores busy between subtitle reads.
    image = np.zeros((160, 960, 3), np.uint8)
    spent = 0.0
    for shade in range(5):
        rust_core.read(reader, image + shade)
        began = time.process_time()
        time.sleep(0.2)
        spent += time.process_time() - began
    assert spent < 0.1


def private_bytes():
    class Counters(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
            (name, ctypes.c_size_t) for name in (
                "peak_working", "working", "peak_paged", "paged", "peak_nonpaged", "nonpaged",
                "pagefile", "peak_pagefile", "private")]

    kernel = ctypes.WinDLL("kernel32")
    kernel.GetCurrentProcess.restype = wintypes.HANDLE
    kernel.K32GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD]
    counters = Counters(cb=ctypes.sizeof(Counters))
    kernel.K32GetProcessMemoryInfo(kernel.GetCurrentProcess(), ctypes.byref(counters), counters.cb)
    return counters.private


def test_lines_of_ever_new_widths_do_not_pile_up_memory(reader):
    """A game has lines of every length; what the engine keeps for each must stay bounded."""
    before = private_bytes()
    for width in range(100, 1700, 20):
        rust_core.read_line(reader, np.zeros((48, width, 3), np.uint8))
    assert private_bytes() - before < 250e6


def test_a_line_is_prepared_and_stretched_as_the_reader_does_it():
    rust_core.build()
    low = np.full((30, 200, 3), 7, np.uint8)
    prepared = rust_core.prepare_line(low)
    # 96 rows high and a border of 8 rows and 24 columns.
    assert prepared.shape == (112, 688, 3) and (prepared == 7).all()
    assert rust_core.prepare_line(np.zeros((150, 900, 3), np.uint8)).shape == (166, 948, 3)
    assert rust_core.stretch_line(prepared, 1.25).shape == (112, 860, 3)
    assert rust_core.stretches() == (1.75, 1.25)
