"""Builds and loads the Rust core's Python module (rust/py) with the shipped models.

The functions here take and give pictures as BGR NumPy arrays.
"""
import importlib.util
import os
import shutil
import subprocess
import sys
from pathlib import Path

import numpy as np

from languages import LANGUAGES

ROOT = Path(__file__).resolve().parents[1]
BUILT = ROOT / "rust" / "target" / "release" / "lumina_py.dll"
MODULE = BUILT.parent / "python" / "lumina_py.pyd"
PACKAGES = ROOT / ".venv" / "Lib" / "site-packages"
DETECTOR = ROOT / "models" / "ch_PP-OCRv5_det_mobile.onnx"
RECOGNIZER = ROOT / "models" / LANGUAGES["en"].recognizer


def build():
    if "lumina_py" in sys.modules:  # Windows cannot replace a loaded module
        return
    subprocess.run(["cargo", "build", "--release", "-p", "lumina-py"], cwd=ROOT / "rust", check=True)
    MODULE.parent.mkdir(exist_ok=True)
    shutil.copy2(BUILT, MODULE)


def module():
    """The lumina_py module built last."""
    if "lumina_py" in sys.modules:
        return sys.modules["lumina_py"]
    # The core loads OpenVINO's libraries when the first model is loaded.
    os.environ["PATH"] = f"{PACKAGES / 'openvino' / 'libs'}{os.pathsep}{os.environ['PATH']}"
    os.environ["OPENVINO_TELEMETRY_OPTOUT"] = "1"
    spec = importlib.util.spec_from_file_location("lumina_py", MODULE)
    loaded = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(loaded)
    sys.modules["lumina_py"] = loaded
    return loaded


def reader(threads, recognizer=RECOGNIZER):
    return module().Reader(str(DETECTOR), str(recognizer), threads)


def _bytes(picture):
    return picture.tobytes(), picture.shape[1], picture.shape[0]


def _array(data, width, height):
    return np.frombuffer(data, np.uint8).reshape(height, width, 3)


def read(reader, picture, areas=None, index=0):
    """[(text, score)] of a picture's lines; with `areas`, of area `index`."""
    return reader.read(*_bytes(picture), areas, index)


def recognize(reader, line):
    """(text, score) of a line that is already prepared."""
    return reader.recognize(*_bytes(line))


def read_line(reader, line):
    return reader.read_line(*_bytes(line))


def prepare_line(line):
    """The line as every recognizer gets it, before it is stretched."""
    return _array(*module().prepare_line(*_bytes(line)))


def stretch_line(line, stretch):
    return _array(*module().stretch_line(*_bytes(line), stretch))


def stretches():
    return module().STRETCHES
