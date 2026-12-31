"""The subtitle bands the model tests read: made-up lines over drawn scenery.

Usage: .venv\\Scripts\\python.exe tests\\bands\\draw.py

They check that reading still works, not how well the model reads games. The size is that
of the subtitle band of a 3840x2160 screen.
"""
import io
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).resolve().parent
WIDTH, HEIGHT, MIDDLE = 3072, 200, 92
# A serif that every Windows has.
FONT = "C:/Windows/Fonts/pala.ttf"
TEXT_SIZE = 60


def cloud(noise, cell_x, cell_y):
    """Smooth random field of the band's size."""
    small = noise.random((HEIGHT // cell_y + 2, WIDTH // cell_x + 2)).astype(np.float32)
    return np.array(Image.fromarray(small).resize((WIDTH, HEIGHT), Image.BICUBIC))


def water(noise):
    picture = np.array((34, 30, 28), np.float32) + cloud(noise, 200, 60)[..., None] * (60, 45, 25)
    streaks = np.clip(cloud(noise, 90, 7) * cloud(noise, 260, 40) * 2.6 - 0.75, 0, 1)
    return picture + streaks[..., None] * (235, 180, 85)


def grass(noise):
    base = cloud(noise, 120, 80)[..., None] * (40, 45, 20) + (26, 30, 16)
    picture = Image.fromarray(np.clip(base, 0, 255).astype(np.uint8))
    pen = ImageDraw.Draw(picture)
    for _ in range(1500):
        x, y = int(noise.integers(WIDTH)), int(noise.integers(60, HEIGHT + 60))
        lean, tall = int(noise.integers(-22, 22)), int(noise.integers(18, 90))
        shade = int(noise.integers(60, 140))
        pen.line((x, y, x + lean, y - tall), fill=(shade, shade + 5, shade // 3),
                 width=int(noise.integers(1, 4)))
    fade = np.linspace(1.0, 0.6, HEIGHT, dtype=np.float32)[:, None, None]
    return np.array(picture.filter(ImageFilter.GaussianBlur(1.6)), np.float32) * fade


def stone(noise):
    grain = cloud(noise, 60, 30) * 0.6 + cloud(noise, 8, 8) * 0.4
    return np.array((45, 42, 38), np.float32) + grain[..., None] * (120, 115, 100)


# name: (scenery, seed, text). The two "pair" bands share their background.
BANDS = {
    "plain": (water, 1, "At our camp, beyond the marsh, the Quiet Vale."),
    "pair_first": (grass, 2, "Come to the Ashen Coast for the Iron Crown, hmm?"),
    "pair_second": (grass, 2, "Oh, well... Wanderer, is it?"),
    "long": (stone, 4,
             "Without a map, without the warmth of fire, and without a word to the Old Keep..."),
}


def band(scenery, seed, text):
    picture = Image.fromarray(np.clip(scenery(np.random.default_rng(seed)), 0, 255).astype(np.uint8))
    font = ImageFont.truetype(FONT, TEXT_SIZE)
    shadow = Image.new("L", picture.size)
    ImageDraw.Draw(shadow).text((WIDTH // 2 + 3, MIDDLE + 3), text, font=font, anchor="mm",
                                fill=215, stroke_width=2, stroke_fill=215)
    picture.paste((0, 0, 0), mask=shadow.filter(ImageFilter.GaussianBlur(2.5)))
    ImageDraw.Draw(picture).text((WIDTH // 2, MIDDLE), text, font=font, anchor="mm",
                                 fill=(232, 229, 220))
    # As footage shows it: scaled down and up again, then compressed.
    soft = picture.resize((WIDTH * 2 // 3, HEIGHT * 2 // 3), Image.BILINEAR)
    packed = io.BytesIO()
    soft.resize((WIDTH, HEIGHT), Image.BICUBIC).save(packed, "JPEG", quality=62)
    return Image.open(packed).convert("RGB")


if __name__ == "__main__":
    for name, parts in BANDS.items():
        band(*parts).save(HERE / f"{name}.png", optimize=True)
        print(name)
