"""PyTorch with graphics card support, kept apart from the CPU build, for training only.

Installed with: pip install --target train_env/gpu_torch torch (from a CUDA wheel index),
together with the nvidia packages it loads its libraries from.
"""
import os
import sys
from pathlib import Path

FOLDER = Path(__file__).resolve().parent.parent / "train_env" / "gpu_torch"


def activate():
    """Make the next `import torch` load the GPU build, if it is installed."""
    if "torch" in sys.modules or not FOLDER.is_dir():
        return
    libraries = sorted({str(path.parent) for path in (FOLDER / "nvidia").rglob("*.dll")})
    for library in libraries:
        os.add_dll_directory(library)
    os.environ["PATH"] = os.pathsep.join([*libraries, os.environ["PATH"]])
    sys.path.insert(0, str(FOLDER))
