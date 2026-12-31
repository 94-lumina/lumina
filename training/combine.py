"""One list of training lines out of several folders, without copying the pictures.

Usage: python -m training.combine out_folder folder [folder ...]
"""
import argparse
import os
from pathlib import Path


def main(argv=None):
    parser = argparse.ArgumentParser(description="Combine lists of training lines.")
    parser.add_argument("out", type=Path)
    parser.add_argument("folders", nargs="+", type=Path)
    args = parser.parse_args(argv)
    args.out.mkdir(parents=True, exist_ok=True)
    with open(args.out / "labels.tsv", "w", encoding="utf-8", newline="\n") as labels:
        for folder in args.folders:
            for row in (folder / "labels.tsv").read_text(encoding="utf-8").splitlines():
                name, text = row.split("\t", 1)
                relative = os.path.relpath(folder / name, args.out)
                labels.write(f"{Path(relative).as_posix()}\t{text}\n")


if __name__ == "__main__":
    main()
