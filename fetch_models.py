"""Download the models into models/; they are attached to a release, not kept in the repository.

Usage: python fetch_models.py [--replace]

A file that is already there is left alone, so that a model trained here is not lost;
--replace downloads the released one over it.
"""
import argparse
import hashlib
import urllib.request
from pathlib import Path

MODELS = Path(__file__).resolve().parent / "models"
RELEASE = "https://github.com/94-lumina/lumina/releases/download/models-v1"
SHA256 = {
    "ch_PP-OCRv5_det_mobile.onnx": "4d97c44a20d30a81aad087d6a396b08f786c4635742afc391f6621f5c6ae78ae",
    "subtitle_rec_en.onnx": "252a12d6f6f967c44cedf7093e84ce3843325d7e48abe9b819e63c2f7e90a3f9",
    "subtitle_rec_vi.onnx": "84b0b9b6659d4004eae3683415aab185194d68c374de9944fd41934ca2ed4c9e",
}


def checksum(content):
    return hashlib.sha256(content).hexdigest()


def fetch(folder, release=RELEASE, sums=SHA256, replace=False):
    """Make sure every model is in the folder; a download is kept only if it is the expected one."""
    folder.mkdir(parents=True, exist_ok=True)
    for name, expected in sums.items():
        path = folder / name
        if path.is_file():
            if checksum(path.read_bytes()) == expected:
                continue
            if not replace:
                print(f"{name}: differs from the released one, kept (--replace to overwrite)")
                continue
        print(f"{name}: downloading", flush=True)
        with urllib.request.urlopen(f"{release}/{name}", timeout=60) as response:
            content = response.read()
        if checksum(content) != expected:
            raise ValueError(f"{name}: the downloaded file is not the expected one")
        path.write_bytes(content)


def main(argv=None):
    parser = argparse.ArgumentParser(description="Download the models.")
    parser.add_argument("--replace", action="store_true", help="overwrite models that differ")
    fetch(MODELS, replace=parser.parse_args(argv).replace)


if __name__ == "__main__":
    main()
