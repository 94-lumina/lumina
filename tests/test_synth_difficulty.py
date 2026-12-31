"""The generator must produce the hard cases games have, not only easy ones.

It must stay fair too: a person has to be able to read every text it asks the reader for.
"""
import sys
from collections import Counter
from pathlib import Path

import cv2
import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from bench import synth  # noqa: E402

COUNT = 400


pytestmark = pytest.mark.slow


@pytest.fixture(scope="module")
def clips():
    return [synth.make_clip(seed) for seed in range(COUNT)]


def with_text(clips):
    return [clip for clip in clips if clip.text]


def having(clips, trait):
    found = [clip for clip in clips if trait in clip.traits]
    assert found, trait
    return found


def luminance_behind_text(clip):
    alpha = np.asarray(clip.glyphs)[:, :, 3]
    rows, columns = np.nonzero(alpha > 100)
    view = clip.background[: clip.height, : clip.width]
    return view[rows.min() : rows.max() + 1, columns.min() : columns.max() + 1].mean()


def test_white_text_is_common_among_many_colours(clips):
    colours = Counter(clip.colour for clip in clips)
    assert colours[(255, 255, 255)] >= 0.35 * len(clips)
    assert len(colours) >= 8


def test_many_backgrounds_are_glaring(clips):
    texts = with_text(clips)
    assert sum(luminance_behind_text(clip) > 200 for clip in texts) >= 0.25 * len(texts)


def test_many_backgrounds_are_close_to_the_text_colour(clips):
    close = 0
    for clip in clips:
        view = clip.background[: clip.height, : clip.width].reshape(-1, 3).mean(axis=0)
        close += np.abs(view[::-1] - np.array(clip.colour)).max() < 45
    assert close >= 0.2 * len(clips)


def test_outlines_vary_and_some_are_faint(clips):
    assert {clip.style for clip in clips} == {"shadow", "faint shadow", "outline", "faint outline"}


def test_some_subtitles_take_two_lines(clips):
    two = [clip for clip in clips if clip.lines == 2]
    assert 0.1 * len(clips) <= len(two) <= 0.4 * len(clips)


@pytest.mark.parametrize("trait", synth.TRAITS)
def test_every_hard_case_shows_up_often_enough(clips, trait):
    assert len(having(clips, trait)) >= 0.04 * len(clips)


def test_text_can_always_be_told_apart_from_its_surroundings(clips):
    for clip in with_text(clips):
        layer = np.asarray(clip.glyphs, np.float32)
        alpha = layer[:, :, 3]
        filled = np.abs(layer[:, :, :3] - clip.colour).max(axis=2) < 8
        core = (filled & (alpha > 140)).astype(np.uint8)
        ring = (cv2.dilate(core, np.ones((5, 5), np.uint8)) > 0) & (core == 0)
        weight = alpha[:, :, None] / 255
        for scenery in (clip.background, clip.background2):
            if scenery is None:
                continue
            view = scenery[: clip.height, : clip.width].astype(np.float32)
            picture = view * (1 - weight) + layer[:, :, 2::-1] * weight
            # A drop shadow marks one side only: a quarter of the surroundings is enough.
            difference = np.abs(picture[ring] - np.median(picture[core > 0], axis=0)).max(axis=1)
            assert np.percentile(difference, 75) >= 30, (clip.seed, clip.style, clip.traits)


def test_a_clip_without_text_expects_nothing(clips):
    for clip in having(clips, "no text"):
        assert clip.texts == []
        assert np.asarray(clip.glyphs)[:, :, 3].max() == 0


def test_typed_subtitle_appears_letter_by_letter(clips):
    clip = having(clips, "typing")[0]
    early = clip.glyphs_at(clip.appear + 0.1)[:, :, 3]
    late = clip.glyphs_at(clip.complete)[:, :, 3]
    assert (early > 100).sum() < 0.5 * (late > 100).sum()
    assert clip.complete > clip.appear


def test_a_following_subtitle_replaces_the_first_at_once(clips):
    for clip in having(clips, "followed"):
        first, second = clip.captions
        assert clip.texts == [first.text, second.text]
        assert first.text != second.text
        assert 0 <= second.appear - first.vanish <= 0.1
        assert clip.end == second.vanish


def test_particles_move_across_the_picture(clips):
    clip = having(clips, "particles")[0]
    first, second = clip.particles_at(1.0), clip.particles_at(1.3)
    assert len(first) >= 10
    assert first != second


def test_scenery_changes_during_a_cut(clips):
    clip = having(clips, "cut")[0]
    assert clip.background2 is not None
    assert clip.appear < clip.cut_at < clip.end


def test_every_frame_has_the_size_of_the_scan_area(clips):
    for clip in clips[:60]:
        for moment in (0.0, clip.appear + 0.2, (clip.appear + clip.end) / 2):
            assert clip.frame_at(moment).shape == (clip.height, clip.width, 3)


def test_many_subtitles_hold_two_sentences(clips):
    # A period between sentences looks almost like a comma; both must be learned and measured.
    texts = [clip.text for clip in with_text(clips)]
    for mark in (".", "?", "!"):
        assert any(mark + " " in text for text in texts), mark
    two = sum(any(mark + " " in text for mark in ".?!") for text in texts)
    assert two >= 0.15 * len(texts)
