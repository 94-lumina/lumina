"""Export the model files, the frontend tables and the expected ids for the Rust port."""

import json
import shutil
from pathlib import Path

import numpy as np
import sea_g2p
import vivut
from vivut.text import phrasing, split, textnorm_vi, textnorm_vi_rules

from corpus import CORPUS
from trim_dictionary import trim

SPIKE = Path(__file__).resolve().parent
ASSETS = SPIKE.parents[2] / "models" / "speech"
FIXTURES = SPIKE.parent / "tests" / "fixtures"
DATA = SPIKE.parent / "data"
PACKAGE = Path(vivut.__file__).parent / "assets"
VOICES = ["vf_mai_anh", "vm_duc_tri", "vf_kim_thanh", "vm_adam"]


def frontend_tables() -> dict:
    """Constants and the pause network, so that nothing has to be typed over by hand."""
    model = phrasing.load_model()
    limits = {}
    for index, name in enumerate(model.voices):
        strength = float(model.default[index])
        limits[name] = {
            "column": index,
            "limit": float(np.interp(strength, phrasing.STRENGTHS, model.limits[index])) if strength > 0 else None,
        }
    return {
        "bare_syllable": textnorm_vi_rules._BARE_SYLLABLE.pattern,
        "english_words": sorted(textnorm_vi_rules._ENGLISH_WORDS),
        "english_maybe": sorted(textnorm_vi_rules._ENGLISH_MAYBE),
        "dotted": sorted(textnorm_vi._DOTTED),
        "readings": textnorm_vi._READINGS,
        "digits": sorted(phrasing._DIGITS),
        "words": {word: row for word, row in model.rows.items()},
        "voices": limits,
        "pairs": model.pairs.tolist(),
        **{name: getattr(model, name).tolist() for name in ["vectors", "mix", "bias", "last", "next", "out", "out_bias"]},
    }


def parts_of(text: str, voice: str) -> list[dict]:
    parts = split.split_vi_text(text, PACKAGE / "vocab.json", voice, None)
    return [
        {"pause": part.pause, "start": part.start, "stop": len(part.ids) if part.stop is None else part.stop,
         "ids": [int(i) for i in part.ids]}
        for part in parts
    ]


def main() -> None:
    ASSETS.mkdir(exist_ok=True)
    FIXTURES.mkdir(parents=True, exist_ok=True)
    shutil.copy(PACKAGE / "vivut-1.0.onnx", ASSETS / "model.onnx")
    shutil.copy(PACKAGE / "vocab.json", ASSETS / "vocab.json")
    trim(Path(sea_g2p.__file__).parent / "sea_g2p.bin", ASSETS / "sea_g2p.bin")
    for voice in VOICES:
        shutil.copy(PACKAGE / "voices" / f"{voice}.bin", ASSETS / f"{voice}.bin")
    (DATA / "frontend.json").write_text(json.dumps(frontend_tables(), ensure_ascii=False), encoding="utf-8")

    cases = [{"text": text, "voice": voice, "parts": parts_of(text, voice)} for voice in VOICES for text in CORPUS]
    (FIXTURES / "golden.json").write_text(json.dumps(cases, ensure_ascii=False), encoding="utf-8")

    print(f"{len(cases)} expected cases")


if __name__ == "__main__":
    main()
