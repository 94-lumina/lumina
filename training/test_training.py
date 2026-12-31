"""Tests of the training tools. They need the training environment (PyTorch)."""
import random
import re
import shutil
import subprocess
import sys
from pathlib import Path

import numpy as np
import pytest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

pytest.importorskip("torch")
pytest.importorskip("onnx2torch")
import onnx  # noqa: E402
import torch  # noqa: E402
from onnx import numpy_helper  # noqa: E402

from bench import rust_core, synth  # noqa: E402
from training import combine, data, evaluate, finetune, gpu, model, scenery, signs, vietnamese  # noqa: E402

VIETNAMESE_BASE = ROOT / "models" / "subtitle_rec_vi.onnx"


@pytest.fixture(scope="module", autouse=True)
def built_core():
    rust_core.build()


def first_clip(predicate, start=100):
    return next(clip for clip in map(synth.make_clip, range(start, start + 400)) if predicate(clip))


def test_the_trainable_model_reads_exactly_what_the_shipped_one_reads():
    reader = rust_core.reader(4, model.SHIPPED)
    recognizer = model.load()
    recognizer.eval()
    checked = 0
    for seed in range(20):
        for line, _ in [s for s in data.line_samples(seed) if s[1]][:1]:
            shipped, _ = rust_core.recognize(reader, data.to_height(line))
            ours = model.read(recognizer, data.to_height(line))
            assert " ".join(ours.split()) == " ".join(shipped.split())
            checked += 1
    assert checked >= 10


def test_each_line_of_a_two_line_subtitle_gets_its_own_label():
    clip = first_clip(lambda c: c.lines == 2 and not c.typing_speed and not c.follow)
    labels = [label for _, label in data.line_samples(clip.seed)]
    assert labels[:2] == synth.wrap(clip.text, 2)


def test_a_clip_without_text_gives_only_empty_labels():
    clip = first_clip(lambda c: not c.text)
    assert [label for _, label in data.line_samples(clip.seed)] == [""]


def test_an_exported_model_loads_in_the_reader_and_reads_the_same(tmp_path):
    recognizer = model.load()
    recognizer.eval()
    path = tmp_path / "exported.onnx"
    model.export(recognizer, path)
    reader = rust_core.reader(4, path)
    line, _ = data.line_samples(1)[0]
    found, score = rust_core.recognize(reader, data.to_height(line))
    assert " ".join(found.split()) == " ".join(model.read(recognizer, data.to_height(line)).split())
    assert 0.0 <= score <= 1.0


def test_every_weight_can_be_trained_and_survives_export(tmp_path):
    recognizer = model.load()
    trainable = sum(p.numel() for p in recognizer.parameters())
    assert trainable > 1_900_000
    with torch.no_grad():
        for name in recognizer.onnx_names:
            recognizer.get_parameter(name).mul_(1.5)
    path = tmp_path / "changed.onnx"
    model.export(recognizer, path)
    written = {i.name: numpy_helper.to_array(i) for i in onnx.load(path).graph.initializer}
    for name, onnx_name in recognizer.onnx_names.items():
        assert np.array_equal(written[onnx_name], recognizer.get_parameter(name).detach().numpy())


def test_clips_also_give_scenery_without_text_to_learn_from():
    samples = [sample for seed in range(20) for sample in data.line_samples(seed)]
    empty = [line for line, label in samples if not label]
    assert 0.05 * len(samples) < len(empty) < 0.25 * len(samples)
    assert all(line.shape[1] > line.shape[0] for line in empty)


@pytest.mark.skipif(not gpu.FOLDER.is_dir(), reason="no PyTorch with GPU support installed")
def test_training_runs_on_the_graphics_card_and_exports_a_readable_model(tmp_path):
    folder = tmp_path / "lines"
    data.main([str(folder), "100", "4", "--processes", "1"])
    out = tmp_path / "out"
    # A process of its own: this one already holds the CPU build of PyTorch.
    run = subprocess.run(
        [sys.executable, "-m", "training.finetune", str(folder), str(folder), str(out),
         "--device", "cuda", "--batch", "4"],
        cwd=ROOT, capture_output=True, text=True,
    )
    assert run.returncode == 0, run.stderr
    assert "on cuda" in run.stdout
    assert "finished" in run.stdout
    reader = rust_core.reader(4, out / "recognizer.onnx")
    line, _ = data.line_samples(1)[0]
    assert rust_core.recognize(reader, line)[0].strip()


def test_training_scenery_adds_kinds_of_background_the_benchmark_does_not_have():
    seeds = range(100, 160)
    plain = [synth.make_clip(seed) for seed in seeds]
    varied = [scenery.vary(synth.make_clip(seed), random.Random(seed)) for seed in seeds]
    changed = 0
    for before, after in zip(plain, varied):
        assert after.background.shape == before.background.shape
        assert after.background.dtype == np.uint8
        assert np.array_equal(np.asarray(after.glyphs), np.asarray(before.glyphs))
        changed += not np.array_equal(after.background, before.background)
    assert 0.4 * len(plain) < changed < 0.8 * len(plain)
    again = scenery.vary(synth.make_clip(100), random.Random(100))
    assert np.array_equal(again.background, varied[0].background)


def test_wide_rendering_draws_with_the_extra_fonts_in_every_worker(tmp_path, monkeypatch):
    for name in ("FONT_FILES", "BOLD_FILES", "ITALIC_FILES"):
        monkeypatch.setattr(synth, name, getattr(synth, name))
    monkeypatch.setattr(data, "VARIED", False)
    monkeypatch.setattr(synth, "TRAIT_SHARES", dict(synth.TRAIT_SHARES))
    fonts = tmp_path / "fonts"
    fonts.mkdir()
    for name in ("comic.ttf", "comicbd.ttf", "comici.ttf"):
        shutil.copy(synth.FONT_DIR / name, fonts / name.replace("bd.", "-Bold.").replace("i.ttf", "-Italic.ttf"))
    data.main([str(tmp_path / "plain"), "100", "3", "--processes", "1"])
    monkeypatch.chdir(tmp_path)  # a relative folder must work, as typed on a command line
    data.main([str(tmp_path / "wide"), "100", "3", "--processes", "1", "--wide", "fonts"])
    plain = sorted((tmp_path / "plain").glob("*.jpg"))
    wide = sorted((tmp_path / "wide").glob("*.jpg"))
    assert [p.name for p in plain] == [p.name for p in wide]
    assert [p.read_bytes() for p in plain] != [p.read_bytes() for p in wide]
    data.widen(Path("fonts"))  # relative: every font must still be found
    assert synth.TRAIT_SHARES["two sentences"] >= 0.5  # training sees far more of them
    assert str(fonts / "comic.ttf") in synth.FONT_FILES
    assert str(fonts / "comic-Bold.ttf") in synth.BOLD_FILES
    assert str(fonts / "comic-Italic.ttf") in synth.ITALIC_FILES
    assert str(fonts / "comic-Italic.ttf") not in synth.FONT_FILES


def test_an_interrupted_save_leaves_the_last_checkpoint_readable(tmp_path, monkeypatch):
    # A power cut during a long training must cost the last steps, not all of them.
    path = tmp_path / "state.pt"
    finetune.save_checkpoint({"done": 100}, path)

    def cut_off(_state, target):
        if hasattr(target, "write"):
            target.write(b"half")
        else:
            Path(target).write_bytes(b"half")
        raise OSError("power cut")

    monkeypatch.setattr(finetune.torch, "save", cut_off)
    with pytest.raises(OSError):
        finetune.save_checkpoint({"done": 200}, path)
    assert torch.load(path, weights_only=True) == {"done": 100}


@pytest.fixture
def restored_generator(monkeypatch):
    """Undo whatever a test does to the generator."""
    for name in ("FONT_FILES", "BOLD_FILES", "ITALIC_FILES", "VOCABULARY", "COMMON",
                 "invent_name", "make_text"):
        monkeypatch.setattr(synth, name, getattr(synth, name))
    monkeypatch.setattr(synth, "TRAIT_SHARES", dict(synth.TRAIT_SHARES))
    monkeypatch.setattr(data, "VARIED", False)


def test_training_sentences_use_the_signs_the_shipped_training_lacked():
    rng = random.Random(0)
    texts = [signs.add_signs(rng, "We should leave before the guards come back.") for _ in range(3000)]
    used = set("".join(texts))
    assert set("()[]{}<>%+/&$#*=@~^_|\\£€—-") <= used
    assert used <= set(model.characters()) and used <= set(model.characters(VIETNAMESE_BASE))
    # A sound on its own line, as subtitles write it, with and without a full stop inside.
    assert sum(text[0] == "(" and text.endswith(")") for text in texts) > 100
    assert sum(text.endswith(".)") for text in texts) > 50
    assert all(text == text.strip() and "  " not in text for text in texts)
    for dash in ("—", "-"):  # cut off at the end, stuck between words, and spaced
        assert sum(text.endswith(dash) for text in texts) > 20, dash
        assert sum(bool(re.search(rf"\w{dash}\w", text)) for text in texts) > 20, dash
        assert sum(f" {dash} " in text for text in texts) > 20, dash
    assert sum(text.endswith("--") for text in texts) > 5


def test_both_dashes_are_drawn_but_labelled_as_the_short_one(restored_generator):
    synth.make_text = lambda rng, traits: "Wait—I mean—no."
    clip = first_clip(lambda c: c.text)
    assert "—" in clip.text  # drawn with the long one
    labels = " ".join(label for _, label in data.line_samples(clip.seed))
    assert "-" in labels and "—" not in labels


def test_a_long_dash_is_expected_back_as_the_short_one():
    reader = rust_core.reader(4, ROOT / "models" / "subtitle_rec_en.onnx")
    right, wrong = evaluate.repeated(reader, ["I thought — no, never mind."], tries=10)
    assert right > 0, wrong  # the current model reads it as a short dash at times


def test_signs_are_added_to_most_generated_sentences_and_respect_capitals(restored_generator):
    plain = [synth.make_text(random.Random(seed), frozenset()) for seed in range(300)]
    data.prepare(signs_wanted=True)
    changed = [synth.make_text(random.Random(seed), frozenset()) for seed in range(300)]
    share = sum(before != after for before, after in zip(plain, changed)) / len(plain)
    assert 0.5 < share < 0.9
    shouted = [synth.make_text(random.Random(seed), frozenset({"all caps"})) for seed in range(100)]
    assert all(text == text.upper() for text in shouted)


def test_vietnamese_rendering_writes_every_letter_with_fonts_that_have_them(restored_generator):
    data.prepare(language="vi")
    rng = random.Random(0)
    used = set("".join(synth.make_text(rng, frozenset()) for _ in range(6000)))
    assert set(vietnamese.LETTERS[: len(vietnamese.LETTERS) // 2]) <= used  # every small letter
    shouted = "".join(synth.make_text(rng, frozenset({"all caps"})) for _ in range(6000))
    assert set(vietnamese.LETTERS) <= used | set(shouted)
    for files in (synth.FONT_FILES, synth.BOLD_FILES, synth.ITALIC_FILES):
        assert files and all(vietnamese.complete(synth.FONT_DIR / name) for name in files)


def test_every_worker_renders_the_language_and_signs_asked_for(tmp_path, restored_generator):
    data.main([str(tmp_path), "100", "12", "--processes", "2", "--language", "vi", "--signs"])
    text = (tmp_path / "labels.tsv").read_text(encoding="utf-8")
    assert set(text) & set(vietnamese.LETTERS) - set("aeiouyAEIOUY")
    assert set(text) & set("()[]$&+/*#")


def test_the_trainable_vietnamese_model_reads_what_its_base_reads(tmp_path, restored_generator):
    data.prepare(language="vi")
    reader = rust_core.reader(4, VIETNAMESE_BASE)
    recognizer = model.load(base=VIETNAMESE_BASE)
    recognizer.eval()
    table = model.characters(VIETNAMESE_BASE)
    assert table != model.characters()
    path = tmp_path / "exported.onnx"
    model.export(recognizer, path, base=VIETNAMESE_BASE)
    exported = rust_core.reader(4, path)
    for seed in range(8):
        for line, _ in [s for s in data.line_samples(seed) if s[1]][:1]:
            expected = " ".join(rust_core.recognize(reader, data.to_height(line))[0].split())
            assert " ".join(model.read(recognizer, data.to_height(line), table).split()) == expected
            assert " ".join(rust_core.recognize(exported, data.to_height(line))[0].split()) == expected


def test_a_new_training_starts_from_earlier_weights_of_a_chosen_base(tmp_path):
    folder = tmp_path / "lines"
    data.main([str(folder), "100", "2", "--processes", "1"])
    earlier = model.load(base=VIETNAMESE_BASE)
    with torch.no_grad():
        for name in earlier.onnx_names:
            earlier.get_parameter(name).mul_(1.01)
    finetune.save_checkpoint({"model": earlier.state_dict(), "optimizer": {}, "done": 999}, tmp_path / "old.pt")
    out = tmp_path / "out"
    finetune.main([str(folder), str(folder), str(out), "--base", str(VIETNAMESE_BASE),
                   "--start", str(tmp_path / "old.pt"), "--rate", "0", "--batch", "4"])
    state = torch.load(out / "state.pt", weights_only=True)
    assert state["done"] < 999  # its own count, not the earlier training's
    for name in earlier.onnx_names:
        assert torch.equal(state["model"][name], earlier.get_parameter(name))
    assert onnx.load(out / "recognizer.onnx").metadata_props == onnx.load(VIETNAMESE_BASE).metadata_props


def test_labels_of_several_folders_are_combined_by_relative_path(tmp_path):
    for name, rows in (("one", "a.jpg\tfirst\n"), ("two", "b.jpg\tsecond\n")):
        (tmp_path / name).mkdir()
        (tmp_path / name / "labels.tsv").write_text(rows, encoding="utf-8")
    combine.main([str(tmp_path / "both"), str(tmp_path / "one"), str(tmp_path / "two")])
    combine.main([str(tmp_path / "deeper" / "all"), str(tmp_path / "both")])  # of a combined one
    rows = (tmp_path / "deeper" / "all" / "labels.tsv").read_text(encoding="utf-8").splitlines()
    assert rows == ["../../one/a.jpg\tfirst", "../../two/b.jpg\tsecond"]


def test_the_unseen_font_set_uses_no_font_that_training_uses(restored_generator):
    trained = set(synth.FONT_FILES + synth.BOLD_FILES + synth.ITALIC_FILES)
    data.prepare(unseen=True)
    for files in (synth.FONT_FILES, synth.BOLD_FILES, synth.ITALIC_FILES):
        assert files and not set(files) & trained


def test_drawn_lines_are_counted_exact_or_shown_as_misread():
    reader = rust_core.reader(4, ROOT / "models" / "subtitle_rec_en.onnx")
    right, wrong = evaluate.repeated(reader, ["We go now."], tries=4)
    assert right >= 3 and len(wrong) <= 1
    right, wrong = evaluate.repeated(reader, ["Ω≈ç√∫"], tries=2)  # no font or model has these
    assert right == 0 and list(wrong) == ["Ω≈ç√∫"]


def test_rendered_lines_are_counted_from_their_list(tmp_path):
    data.main([str(tmp_path), "100", "3", "--processes", "1"])
    reader = rust_core.reader(4, ROOT / "models" / "subtitle_rec_en.onnx")
    right, total = evaluate.lines(reader, tmp_path)
    assert total == len((tmp_path / "labels.tsv").read_text(encoding="utf-8").splitlines())
    assert 0 < right <= total
