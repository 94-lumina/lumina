"""The accuracy measurements of one recognizer.

Usage: python -m bench.full model.onnx [--language en|vi] [--no-bench] [--seed N] [--count 200]

The drawn sentences are not timed and are read by several processes; they are enough to judge a
rule that only repairs text. Then the benchmark clips, unless --no-bench: they are timed, so one
process plays them on two cores with nothing else running. Run all of it for a new model and
before a release.
"""
import argparse
import os
import random
import secrets
import sys
import time
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from bench import rust_core, score, synth
from languages import LANGUAGES
from training import evaluate

TRIES = 5


def benchmark(model, code, start, count):
    """(shown, recorded, failed seeds) of the clips, played one after another on two cores."""
    rust_core.module()  # loaded here, so that run by the parent's build is not replaced
    if sys.platform == "win32":
        score.pin_to_cores(score.TWO_CORES)
    reader = rust_core.reader(2, model)
    recipe = synth.recipe_for(LANGUAGES[code])
    shown = recorded = 0
    failed = []
    for number, seed in enumerate(range(start, start + count), 1):
        result = score.run_clip(synth.make_clip(seed, recipe), reader)
        shown += result.shown_ok
        recorded += result.final_ok
        if not (result.shown_ok and result.final_ok):
            failed.append(seed)
        if number % 50 == 0:
            print(f"  {number}/{count} clips", flush=True)
    return shown, recorded, failed


def drawn(model, texts, font):
    """[(wanted, read)] of each text drawn TRIES times in one font."""
    rust_core.module()
    reader = rust_core.reader(1, model)
    pairs = []
    for text in texts:
        rng = random.Random(9)
        pairs += [(text, evaluate.read_drawn(reader, rng, text, (font,))) for _ in range(TRIES)]
    return pairs


def repeated(model, texts, tries):
    rust_core.module()
    return evaluate.repeated(rust_core.reader(1, model), texts, tries)


def plain(model, language, part, parts):
    rust_core.module()
    return evaluate.plain(rust_core.reader(1, model), language, part=part, parts=parts)


def run_benchmark(model, code, start, count):
    began = time.perf_counter()
    # A process of its own, so that the pinning does not reach the sentence readers.
    with ProcessPoolExecutor(1) as pool:
        shown, recorded, failed = pool.submit(benchmark, model, code, start, count).result()
    print(f"benchmark seed {start}: shown {shown}/{count}, recorded {recorded}/{count}")
    print(f"  failed seeds {failed}")
    print(f"  benchmark {time.perf_counter() - began:.0f} s", flush=True)


def run_sentences(model, code):
    began = time.perf_counter()
    language = LANGUAGES[code]
    workers = max(1, os.cpu_count() // 2)
    with ProcessPoolExecutor(workers) as pool:
        # The longest job is shared out and started first, so that no process is left alone
        # with it at the end.
        sentences = [pool.submit(plain, model, code, part, workers) for part in range(workers)]
        brackets = pool.submit(repeated, model, language.brackets, 20)
        marks = pool.submit(repeated, model, language.signs, 12)
        own = {
            (chosen, font): pool.submit(drawn, model, chosen.texts, font)
            for chosen in language.own_sets
            for font in chosen.fonts
        }
        for label, job, total in (
            ("brackets", brackets, 20 * len(language.brackets)),
            ("signs", marks, 12 * len(language.signs)),
        ):
            right, wrong = job.result()
            print(f"{label} {right}/{total}")
            for want, got in wrong.items():
                print(f"    {want!r} -> {got!r}")
        right, added = map(sum, zip(*(job.result() for job in sentences)))
        print(f"plain sentences {right}/500, with a sign that is not there {added}")
        for (chosen, font), job in own.items():
            pairs = job.result()
            wrong = Counter((want, got) for want, got in pairs if want != got)
            print(f"{chosen.name}, {font:8} wrong {sum(wrong.values())}/{len(pairs)}, "
                  f"{chosen.summary(pairs)}")
            for (want, got), many in wrong.most_common():
                print(f"    {want!r} -> {got!r} x{many}")
    print(f"  drawn sentences {time.perf_counter() - began:.0f} s", flush=True)


def main(argv=None):
    parser = argparse.ArgumentParser(description="Every accuracy measurement of one recognizer.")
    parser.add_argument("model", type=Path)
    parser.add_argument("--language", default="en", choices=tuple(LANGUAGES))
    parser.add_argument("--no-bench", action="store_true", help="drawn sentences only")
    parser.add_argument("--seed", type=int, help="repeat an earlier benchmark")
    parser.add_argument("--count", type=int, default=200)
    args = parser.parse_args(argv)
    sys.stdout.reconfigure(encoding="utf-8")
    rust_core.build()
    model = args.model.resolve()
    run_sentences(model, args.language)
    if not args.no_bench:
        start = secrets.randbelow(10**9) if args.seed is None else args.seed
        run_benchmark(model, args.language, start, args.count)


if __name__ == "__main__":
    main()
