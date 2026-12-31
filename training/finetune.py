"""Train the shipped recognizer further on rendered lines, on the CPU or a graphics card.

Usage: python -m training.finetune train_folder val_folder out_folder [--epochs 1] [--minutes 100] [--device cuda]
       [--base model.onnx] [--start earlier_out/state.pt]

Progress is saved in out_folder; running the same command again continues from there.
"""
import argparse
import math
import os
import random
import time
from pathlib import Path

import cv2
import numpy as np

from training import gpu

gpu.activate()  # before torch is imported
import torch  # noqa: E402

from training import model  # noqa: E402


def read_labels(folder, table):
    """(path, text, width) of every sample whose characters the model can output."""
    known = set(table)
    samples = []
    for row in (folder / "labels.tsv").read_text(encoding="utf-8").splitlines():
        name, text = row.split("\t", 1)
        if set(text) <= known:
            image = cv2.imread(str(folder / name))
            samples.append((folder / name, text, image.shape[1]))
    return samples


def batches_by_width(samples, size, seed):
    """Lines of similar width together, so that little time goes into padding."""
    ordered = sorted(samples, key=lambda sample: sample[2])
    batches = [ordered[start : start + size] for start in range(0, len(ordered), size)]
    random.Random(seed).shuffle(batches)
    return batches


def ctc_loss(probabilities, batch, index_of):
    steps = probabilities.shape[1]
    lengths = torch.tensor([min(steps, math.ceil(width / 8)) for _, _, width in batch])
    targets = torch.tensor(
        [index_of[character] for _, text, _ in batch for character in text], dtype=torch.long
    )
    target_lengths = torch.tensor([len(text) for _, text, _ in batch])
    # On the CPU: the loss is small work, and its result does not vary between runs there.
    logs = torch.log(probabilities.cpu() + 1e-7).transpose(0, 1)
    return torch.nn.functional.ctc_loss(logs, targets, lengths, target_lengths, zero_infinity=True)


def accuracy(recognizer, samples, table, device):
    """Share of lines read exactly."""
    recognizer.eval()
    exact = 0
    with torch.no_grad():
        for batch in batches_by_width(samples, 16, 0):
            images = model.to_batch([cv2.imread(str(path)) for path, _, _ in batch]).to(device)
            for output, (_, text, width) in zip(recognizer(images).cpu(), batch):
                read = model.decode(output[: math.ceil(max(width, model.MIN_WIDTH) / 8)], table)
                exact += " ".join(read.split()) == text
    return exact / len(samples)


def save_checkpoint(state, path):
    """Replace the checkpoint only once the new one is on the disk, in case power is cut."""
    partial = path.with_name(path.name + ".partial")
    with open(partial, "wb") as file:
        torch.save(state, file)
        file.flush()
        os.fsync(file.fileno())
    os.replace(partial, path)


def main(argv=None):
    parser = argparse.ArgumentParser(description="Fine-tune the recognizer.")
    parser.add_argument("train", type=Path)
    parser.add_argument("val", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--epochs", type=int, default=1)
    parser.add_argument("--batch", type=int, default=16)
    parser.add_argument("--rate", type=float, default=1e-4)
    parser.add_argument("--minutes", type=float, default=100, help="stop and save after this long")
    parser.add_argument("--device", default="cpu", choices=("cpu", "cuda"))
    parser.add_argument("--base", type=Path, default=model.SHIPPED, help="ONNX model to train further")
    parser.add_argument("--start", type=Path, help="state.pt of an earlier training, for its weights only")
    args = parser.parse_args(argv)
    args.out.mkdir(parents=True, exist_ok=True)
    began = time.monotonic()
    torch.manual_seed(0)

    table = model.characters(args.base)
    index_of = {character: index for index, character in enumerate(table) if index}
    training, validation = read_labels(args.train, table), read_labels(args.val, table)
    recognizer = model.load(base=args.base).to(args.device)
    if args.start:  # the weights only: this training counts and optimizes from the beginning
        earlier = torch.load(args.start, map_location=args.device, weights_only=True)
        recognizer.load_state_dict(earlier["model"])
    optimizer = torch.optim.Adam(recognizer.parameters(), lr=args.rate)
    total = args.epochs * math.ceil(len(training) / args.batch)
    state_path = args.out / "state.pt"
    done = 0
    if state_path.is_file():
        state = torch.load(state_path, map_location=args.device, weights_only=True)
        recognizer.load_state_dict(state["model"])
        optimizer.load_state_dict(state["optimizer"])
        done = state["done"]
    print(f"{len(training)} training lines, {len(validation)} validation lines, step {done}/{total}, on {args.device}", flush=True)
    if not done:
        print(f"before training: {accuracy(recognizer, validation, table, args.device):.4f} exact", flush=True)

    def save():
        save_checkpoint(
            {"model": recognizer.state_dict(), "optimizer": optimizer.state_dict(), "done": done}, state_path
        )
        model.export(recognizer, args.out / "recognizer.onnx", args.base)

    losses = []
    for epoch in range(done // math.ceil(len(training) / args.batch), args.epochs):
        batches = batches_by_width(training, args.batch, epoch)
        for batch in batches[done - epoch * len(batches) :]:
            recognizer.train()
            for module in recognizer.modules():
                if isinstance(module, torch.nn.modules.batchnorm._BatchNorm):
                    module.eval()  # keep the statistics learned on far more data
            # Cosine decay after a short warm-up, so the learned weights are not thrown off.
            share = min(1.0, (done + 1) / 100) * 0.5 * (1 + math.cos(math.pi * done / total))
            for group in optimizer.param_groups:
                group["lr"] = args.rate * max(share, 0.02)
            images = model.to_batch([cv2.imread(str(path)) for path, _, _ in batch]).to(args.device)
            loss = ctc_loss(recognizer(images), batch, index_of)
            optimizer.zero_grad()
            loss.backward()
            torch.nn.utils.clip_grad_norm_(recognizer.parameters(), 5.0)
            optimizer.step()
            done += 1
            losses.append(float(loss))
            if done % 100 == 0:
                print(
                    f"step {done}/{total} loss {np.mean(losses[-100:]):.3f} "
                    f"{(time.monotonic() - began) / 60:.0f} min",
                    flush=True,
                )
                save()
            if time.monotonic() - began > args.minutes * 60:
                save()
                print(f"stopped at step {done}/{total} to continue later", flush=True)
                return
        print(f"after epoch {epoch + 1}: {accuracy(recognizer, validation, table, args.device):.4f} exact", flush=True)
        save()
    print("finished", flush=True)


if __name__ == "__main__":
    main()
