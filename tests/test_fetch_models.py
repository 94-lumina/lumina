"""Getting the models, which are not in the repository."""
import hashlib
import re
import sys
import zipfile
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import fetch_models  # noqa: E402


@pytest.fixture
def release(tmp_path):
    """A made-up release of two files: (its address, the expected checksums)."""
    folder = tmp_path / "release"
    folder.mkdir()
    contents = {"a.onnx": b"first model", "b.onnx": b"second model"}
    for name, content in contents.items():
        (folder / name).write_bytes(content)
    sums = {name: hashlib.sha256(content).hexdigest() for name, content in contents.items()}
    return folder.as_uri(), sums


def test_missing_models_are_downloaded(release, tmp_path):
    address, sums = release
    fetch_models.fetch(tmp_path / "models", address, sums)
    assert (tmp_path / "models" / "a.onnx").read_bytes() == b"first model"
    assert (tmp_path / "models" / "b.onnx").read_bytes() == b"second model"


def test_a_model_of_ones_own_is_kept_unless_asked(release, tmp_path):
    address, sums = release
    models = tmp_path / "models"
    models.mkdir()
    (models / "a.onnx").write_bytes(b"trained at home")
    fetch_models.fetch(models, address, sums)
    assert (models / "a.onnx").read_bytes() == b"trained at home"
    fetch_models.fetch(models, address, sums, replace=True)
    assert (models / "a.onnx").read_bytes() == b"first model"


def test_a_download_that_is_not_the_expected_file_is_not_kept(release, tmp_path):
    address, sums = release
    sums["a.onnx"] = "0" * 64
    with pytest.raises(ValueError, match="a.onnx"):
        fetch_models.fetch(tmp_path / "models", address, sums)
    assert list((tmp_path / "models").iterdir()) == []


def sha(content):
    return hashlib.sha256(content).hexdigest()


@pytest.fixture
def published(tmp_path):
    """A made-up package with two files to take, one of them to be changed on the way."""
    path = tmp_path / "voice-1.0-py3-none-any.whl"
    with zipfile.ZipFile(path, "w") as package:
        package.writestr("voice/a.bin", b"voice")
        package.writestr("voice/words.bin", b"all words")
        package.writestr("voice/extra.py", b"not wanted")
    files = {
        "voice/a.bin": ("a.bin", sha(b"voice"), None),
        "voice/words.bin": ("words.bin", sha(b"ALL WORDS"), lambda content: content.upper()),
    }
    return {path.as_uri(): (sha(path.read_bytes()), files)}


def test_files_are_taken_out_of_a_published_package(published, tmp_path):
    folder = tmp_path / "speech"
    fetch_models.fetch_packages(folder, published)
    assert sorted(path.name for path in folder.iterdir()) == ["a.bin", "words.bin"]
    assert (folder / "words.bin").read_bytes() == b"ALL WORDS"


def test_a_package_is_not_downloaded_again_and_ones_own_file_is_kept(published, tmp_path):
    folder = tmp_path / "speech"
    fetch_models.fetch_packages(folder, published)
    (folder / "a.bin").write_bytes(b"my own")
    next(tmp_path.glob("*.whl")).unlink()
    fetch_models.fetch_packages(folder, published)
    assert (folder / "a.bin").read_bytes() == b"my own"


def test_a_package_that_is_not_the_expected_one_is_not_opened(published, tmp_path):
    address, (_, files) = next(iter(published.items()))
    with pytest.raises(ValueError, match="voice-1.0"):
        fetch_models.fetch_packages(tmp_path / "speech", {address: ("0" * 64, files)})
    assert list((tmp_path / "speech").iterdir()) == []


def test_the_voice_has_every_file_the_app_loads():
    source = Path(__file__).resolve().parent.parent / "rust" / "speech" / "src" / "lib.rs"
    voices = re.findall(r'"(v[mf]_\w+)"', source.read_text(encoding="utf-8").split("pub const VOICES")[1].split("];")[0])
    wanted = {"model.onnx", "vocab.json", "sea_g2p.bin"} | {f"{voice}.bin" for voice in voices}
    assert len(voices) == 4 and set(fetch_models.voice_files()) == wanted


def test_every_model_the_package_takes_is_listed():
    import build_package

    taken = {Path(source).name for source, _ in build_package.package_files()
             if str(source).endswith(".onnx")}
    translation = {name for _, files in fetch_models.TRANSLATION.values() for name, _, _ in files.values()}
    ours = {name for name in translation if name.endswith(".onnx")}
    assert taken and taken == set(fetch_models.SHA256) | {"model.onnx"} | ours


def test_the_translation_has_every_file_the_app_loads():
    source = Path(__file__).resolve().parent.parent / "rust" / "translate" / "src" / "lib.rs"
    loaded = set(re.findall(r'join\("([\w.]+)"\)', source.read_text(encoding="utf-8")))
    names = {name for _, files in fetch_models.TRANSLATION.values() for name, _, _ in files.values()}
    assert loaded and loaded <= names and {"LICENSE", "NOTICE", "cases.json"} <= names
