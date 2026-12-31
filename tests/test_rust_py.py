"""The Python binding of the Rust core (rust/py)."""
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from bench import rust_core, score, synth  # noqa: E402

pytestmark = [
    pytest.mark.slow,
    pytest.mark.skipif(sys.platform != "win32", reason="builds a Windows module"),
]


@pytest.fixture(scope="module")
def reader():
    rust_core.build()
    return rust_core.reader(threads=1)


def plain_clip():
    """The first clip with one line of ordinary text and nothing hard about it."""
    clips = (synth.make_clip(seed) for seed in range(200))
    return next(clip for clip in clips if clip.text and not clip.traits and clip.lines == 1)


def run(reader, frame, duration=1.0, sleep=None, report=lambda kind, text: None):
    now = [0.0]

    def advance(seconds):
        now[0] += seconds

    reader.run(frame, lambda: now[0], sleep or advance, 8.0, duration, report)


def test_it_reads_a_clip_and_reports_its_text(reader):
    clip = plain_clip()
    result = score.run_clip(clip, reader)
    assert result.shown_ok and result.final_ok, (result.shown, result.final, clip.texts)
    assert result.seconds > clip.end and result.cpu > 0


def test_an_exception_in_a_callback_reaches_python(reader):
    def broken():
        raise KeyError("no picture")

    with pytest.raises(KeyError, match="no picture"):
        run(reader, broken, duration=1000.0)


def test_an_exception_while_sleeping_stops_the_run(reader):
    def broken(seconds):
        raise KeyError("no sleep")

    with pytest.raises(KeyError, match="no sleep"):
        run(reader, lambda: None, sleep=broken)


def test_a_picture_of_the_wrong_size_is_refused(reader):
    with pytest.raises(ValueError, match="bytes"):
        run(reader, lambda: (bytes(10), 4, 4))


def test_no_picture_and_no_time_read_nothing(reader):
    events = []
    run(reader, lambda: None, report=lambda *event: events.append(event))
    run(reader, lambda: None, duration=0.0, report=lambda *event: events.append(event))
    assert events == []


def test_a_missing_model_is_named(reader):
    lumina_py = rust_core.module()
    with pytest.raises(RuntimeError, match="nowhere.onnx"):
        lumina_py.Reader("nowhere.onnx", "nowhere.onnx", 1)
