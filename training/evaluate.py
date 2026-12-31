"""Exact lines on drawn subtitles, read as the app reads them: detector, then recognizer.

Usage: python -m training.evaluate model.onnx [...] [--language en|vi] [--val folder]

Counts sentences with brackets, sentences with other signs, and 500 plain sentences; with
--val also the rendered lines of that folder. The same seeds give the same pictures.
"""
import argparse
import random
import sys
import unicodedata
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont
from wordfreq import top_n_list

from bench import rust_core
from training import signs

# Windows fonts that have every Vietnamese letter, for both languages alike.
FONTS = ("arial", "arialbd", "segoeui", "seguisb", "verdana", "tahoma", "times", "calibri")
BRACKETS = {
    "en": ["(Coughs)", "(Laughs.)", "(Sighs) I know.", "Wait (quietly) here.", "(Door opens)",
           "We go now (maybe)."],
    "vi": ["(Ho)", "(Cười lớn.)", "(Thở dài) Tôi biết.", "Đợi (một chút) nhé.", "(Cửa mở)",
           "Đi thôi (có lẽ)."],
}
SIGNS = ["Yes/no, pick one.", "Rock & roll forever.", "It costs $50 today.",
         "Gain +15 health now.", "Press * to go on.", "Room #7 is open.", "You did *what*?",
         "Only 5% are left.", "Well\u2014I never knew.", "Well-I never knew.",
         "Wait, I didn't mean\u2014", "Wait, I didn't mean-", "I thought \u2014 no, never mind.",
         "I thought - no, never mind."]
# A plain sentence has none of these: reading one there is inventing it.
ADDED = "#$&()*+/<=>@~—£€¥"


def sentence(rng, words):
    parts = [rng.choice(words) for _ in range(rng.randint(3, 10))]
    parts[0] = parts[0].capitalize()
    if len(parts) > 4 and rng.random() < 0.3:
        parts[rng.randrange(1, len(parts) - 1)] += ","
    return " ".join(parts) + rng.choice([".", ".", "?", "!", "..."])


def draw(rng, text):
    """White text with a dark edge over busy scenery, as a BGR picture."""
    noise = np.random.default_rng(rng.randrange(1 << 30))
    small = noise.integers(0, 190, (6, 24, 3), dtype=np.uint8)
    scene = Image.fromarray(small).resize((1280, 160), Image.BICUBIC)
    pen = ImageDraw.Draw(scene)
    for _ in range(25):
        x, y, r = rng.randrange(1280), rng.randrange(160), rng.randint(3, 30)
        pen.ellipse((x, y, x + r, y + r), fill=tuple(rng.randrange(200) for _ in range(3)))
    scene = scene.filter(ImageFilter.GaussianBlur(rng.uniform(0.5, 2.5)))
    size = rng.randint(26, 52)
    font = ImageFont.truetype(f"C:/Windows/Fonts/{rng.choice(FONTS)}.ttf", size)
    while font.getlength(text) > 1200:
        size -= 2
        font = font.font_variant(size=size)
    ImageDraw.Draw(scene).text((640, 80), text, font=font, anchor="mm", fill=(245, 245, 245),
                               stroke_width=rng.randint(1, 3), stroke_fill=(10, 10, 10))
    return np.ascontiguousarray(np.array(scene)[:, :, ::-1])


def read_drawn(reader, rng, text):
    lines = rust_core.read(reader, draw(rng, text))
    return unicodedata.normalize("NFC", " ".join(line for line, _ in lines))


def repeated(reader, texts, tries):
    """(pictures read exactly, {text: one misreading}) with each text drawn `tries` times."""
    right, wrong = 0, {}
    for text in texts:
        rng = random.Random(5)
        want = signs.label(text)
        for _ in range(tries):
            got = read_drawn(reader, rng, text)
            right += got == want
            if got != want:
                wrong.setdefault(text, got)
    return right, wrong


def plain(reader, language, count=500, part=0, parts=1):
    """(exact, with a sign that is not there) of sentences of random words.

    Of `parts` processes, number `part` reads every `parts`-th sentence. All are drawn, so
    that each has the same picture however the work is split.
    """
    words = [word for word in top_n_list(language, 6000) if word.isalpha()]
    rng = random.Random(77)
    right = added = 0
    for number in range(count):
        text = sentence(rng, words)
        if number % parts != part:
            draw(rng, text)
            continue
        got = read_drawn(reader, rng, text)
        right += got == text
        added += any(sign in got for sign in ADDED)
    return right, added


def lines(reader, folder):
    """(exact, total) of the rendered lines listed in a folder, read without the detector."""
    rows = (folder / "labels.tsv").read_text(encoding="utf-8").splitlines()
    exact = 0
    for row in rows:
        name, text = row.split("\t", 1)
        # cv2.imread cannot open non-ASCII paths on Windows, so decode from bytes.
        picture = cv2.imdecode(np.fromfile(folder / name, np.uint8), cv2.IMREAD_COLOR)
        found, _ = rust_core.recognize(reader, picture)
        exact += " ".join(found.split()) == text
    return exact, len(rows)


def main(argv=None):
    parser = argparse.ArgumentParser(description="Evaluate recognizers on drawn lines.")
    parser.add_argument("models", nargs="+", type=Path)
    parser.add_argument("--language", default="en", choices=("en", "vi"))
    parser.add_argument("--val", type=Path)
    args = parser.parse_args(argv)
    sys.stdout.reconfigure(encoding="utf-8")
    rust_core.build()
    for path in args.models:
        reader = rust_core.reader(1, path)
        print(path, flush=True)
        for label, texts, tries in (("brackets", BRACKETS[args.language], 20), ("signs", SIGNS, 12)):
            right, wrong = repeated(reader, texts, tries)
            print(f"  {label} {right}/{tries * len(texts)}")
            for want, got in wrong.items():
                print(f"      {want!r} -> {got!r}")
        right, added = plain(reader, args.language)
        print(f"  plain sentences {right}/500, with a sign that is not there {added}", flush=True)
        if args.val:
            right, total = lines(reader, args.val)
            print(f"  rendered lines {right}/{total}", flush=True)


if __name__ == "__main__":
    main()
