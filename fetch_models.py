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
RELEASE = "https://github.com/94-lumina/lumina/releases/download/models-v2"
SHA256 = {
    "ch_PP-OCRv5_det_mobile.onnx": "4d97c44a20d30a81aad087d6a396b08f786c4635742afc391f6621f5c6ae78ae",
    "subtitle_rec_en.onnx": "440f9dd85d8a4b76148259a47e7736017fb8b030957f1dbb2e242757cf7a9e3a",
    "subtitle_rec_vi.onnx": "b672a03352ec1335d04210b5ca7b9171857fc5d98affe30eed2b39d6a4dbf007",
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
