"""What the Python tools ask of a language. They are equals: the tools are shared, and what is
one language's own lives in its module here. The app's counterpart is `rust/core/src/language`.
"""
from dataclasses import dataclass
from typing import Callable

from languages import en, vi


@dataclass(frozen=True)
class OwnSet:
    """A measurement only one language needs: sentences drawn in the fonts that trouble them."""

    name: str
    texts: tuple
    fonts: tuple
    summary: Callable  # [(wanted, read)] to what to report besides the wrong lines


@dataclass(frozen=True)
class Language:
    code: str
    words: Callable  # () to (vocabulary, common words) that sentences are made of
    writes: Callable  # (font file) to whether it has every letter
    brackets: tuple  # sentences with brackets, measured
    signs: tuple  # sentences with other signs, measured
    own_sets: tuple = ()

    @property
    def recognizer(self):
        return f"subtitle_rec_{self.code}.onnx"


LANGUAGES = {
    "en": Language(
        "en", en.words, en.writes, en.BRACKETS, en.SIGNS,
        own_sets=(OwnSet("capital I", en.CAPITAL_I, en.CAPITAL_I_FONTS, en.capital_i_summary),),
    ),
    "vi": Language("vi", vi.words, vi.writes, vi.BRACKETS, vi.SIGNS),
}
