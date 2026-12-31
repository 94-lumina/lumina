"""Languages are equals: each brings its own words, fonts and sentences to the shared tools."""
import random
import unicodedata

import languages
from bench import synth
from training import data, signs


def test_every_language_brings_what_the_tools_ask_for():
    assert list(languages.LANGUAGES) == ["en", "vi"]
    for code, language in languages.LANGUAGES.items():
        vocabulary, common = language.words()
        assert language.code == code
        assert language.recognizer == f"subtitle_rec_{code}.onnx"
        assert vocabulary and common and language.brackets and language.signs


def test_a_recipe_for_one_language_leaves_the_others_as_they_were():
    before = synth.make_clip(11).text
    vietnamese = data.recipe(language="vi")
    assert synth.make_clip(11, vietnamese).text != before
    assert synth.make_clip(11).text == before


def test_the_signs_are_put_between_words_of_the_language_that_is_written():
    rng = random.Random(1)
    texts = [signs.add_signs(rng, "We go now.", common=("zzz",)) for _ in range(200)]
    assert any("zzz" in text.lower() for text in texts)


def test_each_language_measures_the_signs_in_sentences_of_its_own():
    english, vietnamese = (languages.LANGUAGES[code] for code in ("en", "vi"))
    assert set(vietnamese.signs).isdisjoint(english.signs)

    def marks(sentences):
        return {c for c in "".join(sentences) if not c.isalnum() and not unicodedata.combining(c)}

    apostrophe = {"'"}  # English spelling, not a sign of the subtitle
    assert marks(vietnamese.signs) == marks(english.signs) - apostrophe
    assert all(unicodedata.is_normalized("NFC", line) for line in vietnamese.signs)


def test_the_benchmark_writes_clips_in_any_language():
    recipe = synth.recipe_for(languages.LANGUAGES["vi"])
    texts = [clip.text for clip in (synth.make_clip(seed, recipe) for seed in range(8)) if clip.text]
    assert any(not text.isascii() for text in texts)
    assert all(languages.LANGUAGES["vi"].writes(synth.FONT_DIR / name) for name in recipe.fonts)
