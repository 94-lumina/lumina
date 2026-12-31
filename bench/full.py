"""The accuracy measurements of one recognizer.

Usage: python -m bench.full model.onnx [--language en|vi] [--no-bench] [--seed N] [--count 200]

The drawn sentences are not timed and are read by several processes; they are enough to judge a
rule that only repairs text. Then the benchmark clips, unless --no-bench: they are timed, so one
process plays them on two cores with nothing else running. Run all of it for a new model and
before a release. The clips are English, so --language vi measures the drawn sentences only.
"""
import argparse
import os
import random
import re
import secrets
import sys
import time
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

from bench import rust_core, score, synth
from training import evaluate

# Made-up lines with a capital I that stands alone or starts a word.
CAPITAL_I = (
    "I know.", "(Sighs) I know.", "Wait, I didn't mean-", "Well, I never knew.",
    "I think I can.", "- I will go.", "I'm here now.", "What can I do?",
    "It is late.", "If you say so.", "In the morning.", "Is that all?",
    "I... don't know.", "I-I can't.", "Well, I... no.", "It's Ian.",
)
# The fonts in which a capital I looks like a small L.
CAPITAL_I_FONTS = ("arial", "arialbd", "segoeui", "seguisb", "calibri", "trebuc")
TRIES = 5


def confused(want, got):
    """(stand-alone marks read as a small L, stand-alone marks lost) of one line."""
    wanted, read = (re.findall(r"(?<!\w)([Il|1])(?!\w)", text) for text in (want, got))
    return max(0, read.count("l") - wanted.count("l")), max(0, len(wanted) - len(read))


def benchmark(model, start, count):
    """(shown, recorded, failed seeds) of the clips, played one after another on two cores."""
    rust_core.module()  # loaded here, so that run by the parent's build is not replaced
    if sys.platform == "win32":
        score.pin_to_cores(score.TWO_CORES)
    reader = rust_core.reader(2, model)
    shown = recorded = 0
    failed = []
    for number, seed in enumerate(range(start, start + count), 1):
        result = score.run_clip(synth.make_clip(seed), reader)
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
    usual, evaluate.FONTS = evaluate.FONTS, (font,)
    try:
        pairs = []
        for text in texts:
            rng = random.Random(9)
            pairs += [(text, evaluate.read_drawn(reader, rng, text)) for _ in range(TRIES)]
        return pairs
    finally:
        evaluate.FONTS = usual


def repeated(model, texts, tries):
    rust_core.module()
    return evaluate.repeated(rust_core.reader(1, model), texts, tries)


def plain(model, language, part, parts):
    rust_core.module()
    return evaluate.plain(rust_core.reader(1, model), language, part=part, parts=parts)


def run_benchmark(model, start, count):
    began = time.perf_counter()
    # A process of its own, so that the pinning does not reach the sentence readers.
    with ProcessPoolExecutor(1) as pool:
        shown, recorded, failed = pool.submit(benchmark, model, start, count).result()
    print(f"benchmark seed {start}: shown {shown}/{count}, recorded {recorded}/{count}")
    print(f"  failed seeds {failed}")
    print(f"  benchmark {time.perf_counter() - began:.0f} s", flush=True)


def run_sentences(model, language):
    began = time.perf_counter()
    english = language == "en"
    workers = max(1, os.cpu_count() // 2)
    with ProcessPoolExecutor(workers) as pool:
        # The longest job is shared out and started first, so that no process is left alone
        # with it at the end.
        sentences = [pool.submit(plain, model, language, part, workers) for part in range(workers)]
        brackets = pool.submit(repeated, model, evaluate.BRACKETS[language], 20)
        marks = pool.submit(repeated, model, evaluate.SIGNS, 12)
        capital = {
            font: pool.submit(drawn, model, CAPITAL_I, font) for font in CAPITAL_I_FONTS if english
        }
        for label, job, total in (
            ("brackets", brackets, 20 * len(evaluate.BRACKETS[language])),
            ("signs", marks, 12 * len(evaluate.SIGNS)),
        ):
            right, wrong = job.result()
            print(f"{label} {right}/{total}")
            for want, got in wrong.items():
                print(f"    {want!r} -> {got!r}")
        right, added = map(sum, zip(*(job.result() for job in sentences)))
        print(f"plain sentences {right}/500, with a sign that is not there {added}")
        for font, job in capital.items():
            pairs = job.result()
            as_l, lost = map(sum, zip(*(confused(want, got) for want, got in pairs)))
            wrong = Counter((want, got) for want, got in pairs if want != got)
            print(f"capital I, {font:8} wrong {sum(wrong.values())}/{len(pairs)}, "
                  f"lone I read as l {as_l}, lost {lost}")
            for (want, got), many in wrong.most_common():
                print(f"    {want!r} -> {got!r} x{many}")
    print(f"  drawn sentences {time.perf_counter() - began:.0f} s", flush=True)


def main(argv=None):
    parser = argparse.ArgumentParser(description="Every accuracy measurement of one recognizer.")
    parser.add_argument("model", type=Path)
    parser.add_argument("--language", default="en", choices=("en", "vi"))
    parser.add_argument("--no-bench", action="store_true", help="drawn sentences only")
    parser.add_argument("--seed", type=int, help="repeat an earlier benchmark")
    parser.add_argument("--count", type=int, default=200)
    args = parser.parse_args(argv)
    sys.stdout.reconfigure(encoding="utf-8")
    rust_core.build()
    model = args.model.resolve()
    run_sentences(model, args.language)
    if args.language == "en" and not args.no_bench:
        start = secrets.randbelow(10**9) if args.seed is None else args.seed
        run_benchmark(model, start, args.count)


if __name__ == "__main__":
    main()
