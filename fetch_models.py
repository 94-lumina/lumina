"""Download the models into models/; they are not kept in the repository.

The reading models are attached to a release here, the voice is taken from its owners' packages
and the translation model from the release of its own repository.

Usage: python fetch_models.py [--replace]

A file that is already there is left alone, so that a model trained here is not lost;
--replace downloads the released one over it.
"""
import argparse
import hashlib
import io
import json
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MODELS = ROOT / "models"
VOICE = MODELS / "speech"
TRANSLATED = MODELS / "translation"
RELEASE = "https://github.com/94-lumina/lumina/releases/download/models-v2"
SHA256 = {
    "ch_PP-OCRv5_det_mobile.onnx": "4d97c44a20d30a81aad087d6a396b08f786c4635742afc391f6621f5c6ae78ae",
    "subtitle_rec_en.onnx": "440f9dd85d8a4b76148259a47e7736017fb8b030957f1dbb2e242757cf7a9e3a",
    "subtitle_rec_vi.onnx": "b672a03352ec1335d04210b5ca7b9171857fc5d98affe30eed2b39d6a4dbf007",
}


def without_other_languages(content):
    """sea-g2p's dictionary without the tables that ask for credit."""
    sys.path.append(str(ROOT / "rust" / "speech" / "export"))
    from trim_dictionary import trim

    with tempfile.TemporaryDirectory() as folder:
        whole, trimmed = Path(folder) / "whole.bin", Path(folder) / "trimmed.bin"
        whole.write_bytes(content)
        trim(whole, trimmed)
        return trimmed.read_bytes()


# The voice comes from its owners' packages on PyPI, each pinned; only the files named are taken.
PACKAGES = {
    "https://files.pythonhosted.org/packages/e3/14/582777defde7de401d90565e6df224deb4586f52c60c652fe1349650b558/vivut-1.0.1-py3-none-any.whl": (
        "114b6820e33df238d72c001156a776fb2e908aecde16b5607040605e8539d92f",
        {
            "vivut/assets/vivut-1.0.onnx": (
                "model.onnx",
                "69119ce98eae8be47f1c277fe213fd075446a73ae2b130e819cb62026ebdd533",
                None,
            ),
            "vivut/assets/vocab.json": (
                "vocab.json",
                "a041d4cd624bff7a5b3c52ae455338315d5be087fa65c9ab371f5b1be060f46a",
                None,
            ),
            "vivut/assets/voices/vm_adam.bin": (
                "vm_adam.bin",
                "3261f026908f3de2c0a410beda225be814782c8c2b5c4252c4227f3998145d58",
                None,
            ),
            "vivut/assets/voices/vf_mai_anh.bin": (
                "vf_mai_anh.bin",
                "b5290e7e23a2034eae835af5156adc2523e4d69b86ce1417128013716bdf97cb",
                None,
            ),
            "vivut/assets/voices/vm_duc_tri.bin": (
                "vm_duc_tri.bin",
                "002a4a9234ed51b45974249f6734423c7ed36d9982d78cba4c7365e608bf44ba",
                None,
            ),
            "vivut/assets/voices/vf_kim_thanh.bin": (
                "vf_kim_thanh.bin",
                "fa6814d70f24b818c2a7c21413d4f0e5c724fc62a5f5bb4c43afc713a96e1bf7",
                None,
            ),
        },
    ),
    "https://files.pythonhosted.org/packages/59/4c/42f7a66cb419874c4bd0db0585fab3d1300e93cf8d1e44f97354ea82104e/sea_g2p-0.13.1-cp310-abi3-win_amd64.whl": (
        "323edcaf68ab60e15bebddd7b96fa2e36139f1d3c2a230e45f2009e9a0e40fa6",
        {
            "sea_g2p/sea_g2p.bin": (
                "sea_g2p.bin",
                "707c1d8952c41ac6e1d89d2d246a4cf4de8cf7649d74aecb1493c52a5168a498",
                without_other_languages,
            ),
        },
    ),
}
# The translation model is its own project's release.
TRANSLATION = {
    "https://github.com/94-lumina/lumina-en2vi/releases/download/v0.1.2/model.onnx.zip": (
        "0c24a7bad9ce3dca1afe4aeff6ee03dcc5154f45c8bd06b6add3a888b4f2c19f",
        {
            "encoder_model.onnx": (
                "encoder_model.onnx",
                "690d5c48417c328163adad4e98ad363e8d2be33bd2301c50c2c61a11fda5d621",
                None,
            ),
            "decoder_model_merged.onnx": (
                "decoder_model_merged.onnx",
                "adb685de8074d97cc332f93469425b2d8db8ddae2c0053cc2bdd44f1837e05a2",
                None,
            ),
            "spm.model": (
                "spm.model",
                "b77fdb15cd7ab061ab957e3ce41ea2a58b7136efe7c0d65194c5f7464920be2b",
                None,
            ),
            "config.json": (
                "config.json",
                "6cb07c598f29b6e24b8116956fb34fd3dac5b16e44d30e44648ff44e221d0ac9",
                None,
            ),
            "cases.json": (
                "cases.json",
                "2e493f2a1b8b82b01dbdc1bd4e624e8ac01e2dc4b10924a84b40edb85779b16d",
                None,
            ),
            "LICENSE": (
                "LICENSE",
                "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
                None,
            ),
            "NOTICE": (
                "NOTICE",
                "073eefda5cfcefac4c18f51dc1c2fa3b043e1aa1f1369103ba811f91b34df5dc",
                None,
            ),
        },
    ),
}
# ONNX Runtime is built into the program; its terms go into the package.
ONNXRUNTIME = "https://raw.githubusercontent.com/microsoft/onnxruntime/v1.31.0"
ONNXRUNTIME_SHA256 = {
    "LICENSE": "2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c",
    "ThirdPartyNotices.txt": "143764b952fdb1a7c69ce653bfba74a7744d6a8a573bfb73e235fba356c83de3",
}


def checksum(content):
    return hashlib.sha256(content).hexdigest()


def voice_files(packages=PACKAGES):
    """The names of the voice's files."""
    return [name for _, files in packages.values() for name, _, _ in files.values()]


def wanted(path, expected, replace):
    """Whether the file has to be downloaded; one of one's own is kept."""
    if not path.is_file():
        return True
    if checksum(path.read_bytes()) == expected:
        return False
    if not replace:
        print(f"{path.name}: differs from the released one, kept (--replace to overwrite)")
    return replace


def download(address):
    print(f"{address.rsplit('/', 1)[-1]}: downloading", flush=True)
    with urllib.request.urlopen(address, timeout=120) as response:
        return response.read()


def fetch(folder, release=RELEASE, sums=SHA256, replace=False):
    """Make sure every model is in the folder; a download is kept only if it is the expected one."""
    folder.mkdir(parents=True, exist_ok=True)
    for name, expected in sums.items():
        path = folder / name
        if not wanted(path, expected, replace):
            continue
        content = download(f"{release}/{name}")
        if checksum(content) != expected:
            raise ValueError(f"{name}: the downloaded file is not the expected one")
        path.write_bytes(content)


def fetch_packages(folder, packages=PACKAGES, replace=False):
    """The same for files that lie inside a published package."""
    folder.mkdir(parents=True, exist_ok=True)
    for address, (package_sum, files) in packages.items():
        missing = {member: file for member, file in files.items()
                   if wanted(folder / file[0], file[1], replace)}
        if not missing:
            continue
        content = download(address)
        # Before it is opened.
        if checksum(content) != package_sum:
            raise ValueError(f"{address.rsplit('/', 1)[-1]}: the downloaded package is not the expected one")
        with zipfile.ZipFile(io.BytesIO(content)) as package:
            for member, (name, expected, change) in missing.items():
                taken = package.read(member)
                if change:
                    taken = change(taken)
                if checksum(taken) != expected:
                    raise ValueError(f"{name}: the file in the package is not the expected one")
                (folder / name).write_bytes(taken)


def listed():
    """The files the app fetches, as models.json names them."""
    return json.loads((ROOT / "models.json").read_text(encoding="utf-8"))["files"]


def stage(folder, files, models=MODELS):
    """Gather what a release of the models is made of; only the listed files are taken."""
    folder.mkdir(parents=True, exist_ok=True)
    for file in files:
        content = (models / file["path"]).read_bytes()
        if checksum(content) != file["sha256"]:
            raise ValueError(f"{file['path']}: not the file models.json names")
        (folder / file["asset"]).write_bytes(content)


def main(argv=None):
    parser = argparse.ArgumentParser(description="Download the models.")
    parser.add_argument("--replace", action="store_true", help="overwrite models that differ")
    parser.add_argument("--stage", type=Path, metavar="FOLDER",
                        help="only gather the files of a release of the models into FOLDER")
    options = parser.parse_args(argv)
    if options.stage:
        stage(options.stage, listed())
        return
    replace = options.replace
    fetch(MODELS, replace=replace)
    fetch_packages(VOICE, replace=replace)
    fetch_packages(TRANSLATED, TRANSLATION, replace=replace)
    fetch(VOICE / "onnxruntime", ONNXRUNTIME, ONNXRUNTIME_SHA256, replace=replace)


if __name__ == "__main__":
    main()
