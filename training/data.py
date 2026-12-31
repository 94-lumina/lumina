"""Line images with their text, rendered by the generator and prepared as at run time.

Usage: python -m training.data folder first_seed clips [--processes 12] [--wide fonts_folder]
       [--language en|vi] [--signs] [--unseen]

--wide adds the fonts of that folder and the training-only backgrounds. --language vi writes
Vietnamese, only with fonts that have every letter. --signs adds ( ) $ & and the like.
--unseen draws only with fonts kept out of training, for a validation set.
"""
import argparse
import math
import random
from multiprocessing import Pool
from pathlib import Path

import cv2
import numpy as np

from bench import rust_core, synth
from languages import LANGUAGES
from training import scenery, signs

# Pictures per subtitle: single frames and averages, as the live reader takes both.
VIEWS = 3
# Windows fonts that no training line may use, to measure how reading carries over.
UNSEEN_FONTS = (
    "bahnschrift.ttf", "candara.ttf", "corbel.ttf", "consola.ttf", "framd.ttf", "lucon.ttf",
    "BOOKOS.TTF", "CENTURY.TTF", "ANTQUA.TTF", "GOTHIC.TTF", "PERTILI.TTF", "comic.ttf",
    "ebrima.ttf", "Candarab.ttf", "ROCK.TTF",
)


def widened(fonts):
    """(upright, bold, italic) fonts: the generator's own and those of a folder."""
    # Absolute: the generator reads a relative name as one of the Windows fonts.
    files = sorted(path for path in Path(fonts).resolve().iterdir() if path.suffix.lower() == ".ttf")
    italic = tuple(str(path) for path in files if "Italic" in path.name)
    bold = tuple(str(path) for path in files if "-Bold" in path.name and str(path) not in italic)
    upright = tuple(str(path) for path in files if str(path) not in italic + bold)
    return tuple(
        known + tuple(path for path in added if path not in known)
        for known, added in (
            (synth.FONT_FILES, upright), (synth.BOLD_FILES, bold), (synth.ITALIC_FILES, italic)
        )
    )


def with_signs(rng, text, common):
    """Put signs into most sentences."""
    return signs.add_signs(rng, text, common) if rng.random() < signs.SHARE else text


def recipe(fonts=None, language="en", signs_wanted=False, unseen=False):
    """The generator's recipe for one kind of training lines."""
    chosen = LANGUAGES[language]
    files = (synth.FONT_FILES, synth.BOLD_FILES, synth.ITALIC_FILES)
    shares = dict(synth.TRAIT_SHARES)
    if fonts:
        files = widened(fonts)
        # Many more than the benchmark has: the mark between them is easy to misread.
        shares["two sentences"] = 0.6
    # An absolute font path stands for itself when joined.
    files = [tuple(file for file in kind if chosen.writes(synth.FONT_DIR / file)) for kind in files]
    if unseen:
        files = [synth.installed(*UNSEEN_FONTS)] * 3
    return synth.Recipe(
        *chosen.words(), *files, trait_shares=shares,
        decorate=with_signs if signs_wanted else None, varied=bool(fonts),
    )


def prepare(*settings):
    """Each worker process calls this: the recipe of all the clips it will render."""
    global RECIPE
    RECIPE = recipe(*settings)


# Set by prepare() in the processes that render.
RECIPE = synth.ENGLISH


def to_height(line):
    """The resize the recognizer applies: 48 px high, width in proportion."""
    exact = 48 * line.shape[1] / line.shape[0]
    # As the recognizer does: rounded up, but never past the width of its input tensor.
    width = min(math.ceil(exact), int(max(exact, 320)))
    return cv2.resize(line, (width, 48))


def line_boxes(glyphs, lines):
    """(top, bottom, left, right) of each text line in an RGBA glyph layer."""
    solid = np.asarray(glyphs)[:, :, 3] > 100
    rows = np.flatnonzero(solid.any(axis=1))
    bands = [(rows[0], rows[-1] + 1)]
    if lines == 2:
        middle = (rows[0] + rows[-1]) // 2
        bands = [(rows[0], middle), (middle, rows[-1] + 1)]
    boxes = []
    for top, bottom in bands:
        inside = np.flatnonzero(solid[top:bottom].any(axis=1))
        columns = np.flatnonzero(solid[top:bottom].any(axis=0))
        boxes.append((top + inside[0], top + inside[-1] + 1, columns[0], columns[-1] + 1))
    return boxes


def crop(picture, box, rng):
    """Cut a line with a margin that varies the way detector boxes do."""
    top, bottom, left, right = box
    height = bottom - top
    above, below = (round(height * rng.uniform(0.05, 0.4)) for _ in range(2))
    before, after = (round(height * rng.uniform(0.05, 0.7)) for _ in range(2))
    return picture[max(top - above, 0) : bottom + below, max(left - before, 0) : right + after]


def scenery_crop(clip, rng):
    """A piece of the scan area without text, shaped like a line the detector might box."""
    moment = rng.uniform(0.0, 1.0)
    frame = np.clip(clip.scenery_at(moment), 0, 255).astype(np.uint8)
    height = rng.randint(clip.height // 5, clip.height // 2)
    width = min(clip.width, height * rng.randint(2, 20))
    left, top = rng.randint(0, clip.width - width), rng.randint(0, clip.height - height)
    return frame[top : top + height, left : left + width]


def line_samples(seed, recipe):
    """(prepared line, text) pairs of one generated clip."""
    clip = synth.make_clip(seed, recipe)
    if recipe.varied:
        clip = scenery.vary(clip, random.Random(seed + 2))
    rng = random.Random(seed + 1)
    empty = rust_core.prepare_line(scenery_crop(clip, rng))
    samples = []
    for caption in clip.captions:
        start = clip.complete if caption.text == clip.text else caption.appear
        parts = synth.wrap(caption.text, clip.lines if len(caption.text.split()) > 1 else 1)
        boxes = line_boxes(caption.glyphs, len(parts))
        for _ in range(VIEWS):
            moment = rng.uniform(start + min(0.3, (caption.vanish - start) / 3), caption.vanish - 0.3)
            count = rng.choice((1, 1, 3, 5, 7))
            frames = [clip.frame_at(max(moment - index / 8, start)) for index in range(count)]
            picture = frames[0] if count == 1 else np.mean(frames, axis=0).astype(np.uint8)
            for part, box in zip(parts, boxes):
                line = rust_core.prepare_line(crop(picture, box, rng))
                stretched = rust_core.stretch_line(line, rng.choice(rust_core.stretches()))
                samples.append((stretched, signs.label(part)))
    samples.append((rust_core.stretch_line(empty, rng.choice(rust_core.stretches())), ""))
    return samples


def write_clip(job):
    folder, seed = job
    cv2.setNumThreads(1)
    rows = []
    for number, (line, text) in enumerate(line_samples(seed, RECIPE)):
        name = f"{seed}_{number}.jpg"
        cv2.imwrite(str(folder / name), to_height(line), [cv2.IMWRITE_JPEG_QUALITY, 97])
        rows.append(f"{name}\t{text}")
    return rows


def main(argv=None):
    parser = argparse.ArgumentParser(description="Render training lines.")
    parser.add_argument("folder", type=Path)
    parser.add_argument("first_seed", type=int)
    parser.add_argument("clips", type=int)
    parser.add_argument("--processes", type=int, default=12)
    parser.add_argument("--wide", type=Path, help="folder of extra fonts")
    parser.add_argument("--language", default="en", choices=tuple(LANGUAGES))
    parser.add_argument("--signs", action="store_true", help="put signs into the sentences")
    parser.add_argument("--unseen", action="store_true", help="only fonts kept out of training")
    args = parser.parse_args(argv)
    args.folder.mkdir(parents=True, exist_ok=True)
    rust_core.build()  # once, before the workers load it
    jobs = [(args.folder, seed) for seed in range(args.first_seed, args.first_seed + args.clips)]
    with Pool(args.processes, prepare, (args.wide, args.language, args.signs, args.unseen)) as pool, open(args.folder / "labels.tsv", "w", encoding="utf-8") as labels:
        for done, rows in enumerate(pool.imap_unordered(write_clip, jobs, chunksize=4), 1):
            labels.writelines(row + "\n" for row in rows)
            if done % 500 == 0:
                print(f"{done}/{args.clips} clips", flush=True)


if __name__ == "__main__":
    main()
