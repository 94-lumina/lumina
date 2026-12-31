"""Getting the models, which are not in the repository."""
import hashlib
import sys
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


def test_every_model_the_package_takes_is_listed():
    import build_package

    taken = {Path(source).name for source, _ in build_package.package_files()
             if str(source).endswith(".onnx")}
    assert taken and taken == set(fetch_models.SHA256)
