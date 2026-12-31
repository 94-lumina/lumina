import sys
from pathlib import Path

import pytest
import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFont

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from bench import synth  # noqa: E402


pytestmark = pytest.mark.slow


def test_clip_is_reproducible_from_its_seed():
    first, second = synth.make_clip(7), synth.make_clip(7)
    assert first.text == second.text
    assert np.array_equal(first.frame_at(1.5), second.frame_at(1.5))
    assert synth.make_clip(8).text != first.text


def test_text_is_only_on_screen_between_appear_and_vanish():
    clip = synth.make_clip(3)
    shown = clip.opacity((clip.appear + clip.vanish) / 2)
    assert shown == 1.0
    assert clip.opacity(clip.appear - 0.01) == 0.0
    assert clip.opacity(clip.vanish + 0.01) == 0.0


def test_text_fits_inside_the_scan_area():
    for seed in range(30):
        clip = synth.make_clip(seed)
        for caption in clip.captions:
            columns = np.flatnonzero(np.asarray(caption.glyphs)[:, :, 3].max(axis=0) > 100)
            assert columns[0] > 0 and columns[-1] < clip.width - 1


@pytest.mark.parametrize("height, centre, radius", [(100, (300, 80), 34), (275, (3000, 500), 275)])
def test_glow_is_a_soft_disc_however_it_is_computed(height, centre, radius):
    size = (3072, height * 2)
    exact = np.zeros((size[1], size[0]), np.float32)
    cv2.circle(exact, centre, radius, 1.0, -1)
    exact = cv2.GaussianBlur(exact, (0, 0), height / 4)
    glow = synth.make_glow(size, centre, radius, height / 4)
    assert glow.shape == exact.shape
    assert np.abs(glow - exact).max() < 0.03


THIN_BY_DEFAULT = Path(__file__).resolve().parent.parent / "train_env" / "fonts" / "Raleway[wght].ttf"


@pytest.mark.skipif(not THIN_BY_DEFAULT.is_file(), reason="training fonts not downloaded")
def test_a_variable_font_is_drawn_at_regular_weight_not_at_its_thin_default():
    look = synth.Look(str(THIN_BY_DEFAULT), 40, synth.WHITE, "faint shadow", 1, 255, 0)
    drawn = np.asarray(synth.make_glyphs(look, "Regular weight", 600, 80))[:, :, 3].sum()
    thin = Image.new("L", (600, 80))
    ImageDraw.Draw(thin).text(
        (300, 40), "Regular weight", font=ImageFont.truetype(str(THIN_BY_DEFAULT), 40), anchor="mm", fill=255
    )
    assert drawn > 1.5 * np.asarray(thin).sum()
