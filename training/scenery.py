"""Kinds of background for training only, beyond what the benchmark generator draws.

The benchmark stays as it is, so that models trained with and without these are compared
on the same clips.
"""
import cv2
import numpy as np

# Share of clips whose background is replaced.
SHARE = 0.6


def colour_near(rng, text_colour):
    """A BGR colour: any, a bright one, or one close to the text."""
    mood = rng.random()
    if mood < 0.25:
        return tuple(int(value * rng.uniform(0.85, 1.0)) for value in text_colour[::-1])
    if mood < 0.45:
        return tuple(rng.randint(200, 255) for _ in range(3))
    return tuple(rng.randint(0, 255) for _ in range(3))


def gradient(rng, width, height, colour):
    """Smooth blend between the colours of four corners, as skies and fogs are."""
    corners = np.array([[colour_near(rng, colour) for _ in range(2)] for _ in range(2)], np.uint8)
    return cv2.resize(corners, (width, height), interpolation=cv2.INTER_LINEAR)


def shapes(rng, width, height, colour):
    """Hard edged blocks, discs and beams: walls, windows, furniture, weapons."""
    picture = gradient(rng, width, height, colour)
    for _ in range(rng.randint(20, 120)):
        x, y = rng.randrange(width), rng.randrange(height)
        size = rng.randint(8, max(9, height // 3))
        fill = colour_near(rng, colour)
        kind = rng.choice(("block", "disc", "triangle", "beam"))
        if kind == "block":
            cv2.rectangle(picture, (x, y), (x + size * rng.randint(1, 4), y + size), fill, -1)
        elif kind == "disc":
            cv2.circle(picture, (x, y), size // 2, fill, -1, cv2.LINE_AA)
        elif kind == "triangle":
            points = np.array([[x + rng.randint(-size, size), y + rng.randint(-size, size)] for _ in range(3)])
            cv2.fillPoly(picture, [points], fill, cv2.LINE_AA)
        else:
            end = (x + rng.randint(-200, 200), y + rng.randint(-200, 200))
            cv2.line(picture, (x, y), end, fill, rng.randint(2, 14), cv2.LINE_AA)
    return picture


def stripes(rng, width, height, colour):
    """Fences, blinds and grids, whose strokes look like parts of letters."""
    picture = gradient(rng, width, height, colour)
    for _ in range(rng.randint(1, 2)):
        step, thickness = rng.randint(8, 60), rng.randint(1, 6)
        fill = colour_near(rng, colour)
        slant = rng.choice((0, 0, rng.randint(-height, height)))
        if rng.random() < 0.6:
            for x in range(-height, width + height, step):
                cv2.line(picture, (x, 0), (x + slant, height), fill, thickness, cv2.LINE_AA)
        else:
            for y in range(0, height, step):
                cv2.line(picture, (0, y), (width, y + slant // 8), fill, thickness, cv2.LINE_AA)
    return picture


def panel(rng, width, height, colour):
    """A dialogue box: a see-through slab with a border over an ordinary scene."""
    picture = shapes(rng, width, height, colour)
    slab = picture.copy()
    level = rng.choice((10, 30, 60, 200, 235))
    cv2.rectangle(slab, (0, 0), (width, height), (level, level, level), -1)
    strength = rng.uniform(0.35, 0.85)
    picture = cv2.addWeighted(slab, strength, picture, 1 - strength, 0)
    for _ in range(rng.randint(2, 6)):
        y = rng.randrange(height)
        cv2.line(picture, (0, y), (width, y), colour_near(rng, colour), rng.randint(1, 3))
    return picture


KINDS = (gradient, shapes, stripes, panel)


def vary(clip, rng):
    """Give the clip one of the new backgrounds, with the chance SHARE; returns the clip."""
    if rng.random() >= SHARE:
        return clip
    height, width = clip.background.shape[:2]
    kind = rng.choice(KINDS)
    clip.background = kind(rng, width, height, clip.colour)
    if clip.background2 is not None:
        clip.background2 = rng.choice(KINDS)(rng, width, height, clip.colour)
    return clip
