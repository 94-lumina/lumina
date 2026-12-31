import pytest

from bench import full
from training import evaluate


@pytest.fixture
def ran(monkeypatch):
    """The measurements that `full.main` asks for, none of them run."""
    asked = []
    monkeypatch.setattr(full.rust_core, "build", lambda: None)
    monkeypatch.setattr(full, "run_benchmark", lambda *_: asked.append("benchmark"))
    monkeypatch.setattr(full, "run_sentences", lambda *_: asked.append("sentences"))
    return asked


@pytest.mark.parametrize(
    ("options", "expected"),
    [
        ([], ["sentences", "benchmark"]),
        (["--no-bench"], ["sentences"]),
        (["--language", "vi"], ["sentences", "benchmark"]),
    ],
)
def test_the_benchmark_runs_for_every_language_unless_not_wanted(ran, options, expected):
    full.main(["model.onnx", *options])
    assert ran == expected


def test_split_plain_sentences_are_the_same_pictures_as_unsplit(monkeypatch):
    drawn = []

    def record(reader, picture):
        drawn.append(picture.tobytes())
        return []

    monkeypatch.setattr(evaluate.rust_core, "read", record)
    evaluate.plain(None, "en", count=7)
    whole, drawn[:] = list(drawn), []
    for part in range(3):
        evaluate.plain(None, "en", count=7, part=part, parts=3)
    assert len(drawn) == 7
    assert sorted(drawn) == sorted(whole)
