"""Makes the generator write Vietnamese, for training the Vietnamese recognizer."""
import unicodedata
from functools import lru_cache

from PIL import ImageFont
from wordfreq import top_n_list

from bench import synth

TONES = ("", "\u0300", "\u0309", "\u0303", "\u0301", "\u0323")
BASES = ("a", "ă", "â", "e", "ê", "i", "o", "ô", "ơ", "u", "ư", "y")
# Every letter Vietnamese adds tones or marks to, small ones first, then capitals.
LETTERS = [unicodedata.normalize("NFC", base + tone) for base in BASES for tone in TONES] + ["đ"]
LETTERS += [letter.upper() for letter in LETTERS]
# Share of words drawn for a letter picked evenly, so that rare letters are learned too.
BALANCED_SHARE = 0.15
# Share of English words: dialogue keeps names and terms in English.
ENGLISH_SHARE = 0.05


@lru_cache(maxsize=None)
def complete(path):
    """Whether a font has its own shape for every Vietnamese letter."""
    font = ImageFont.truetype(str(path), 40)
    nothing = bytes(font.getmask("\uffff"))
    return all(bytes(font.getmask(letter)) != nothing for letter in LETTERS)


def weighted(words, english):
    """A list to pick from evenly: the words, more of those with rare letters, some English.

    The generator only ever picks at random from its word list, so repeating entries is
    enough to set how often each kind comes.
    """
    by_letter = {}
    for word in words:
        for letter in sorted(set(word) & set(LETTERS)):
            by_letter.setdefault(letter, []).append(word)
    total = len(words) / (1 - BALANCED_SHARE - ENGLISH_SHARE)
    each = round(total * BALANCED_SHARE / len(by_letter))
    balanced = [group[i % len(group)] for group in by_letter.values() for i in range(each)]
    foreign = [english[i % len(english)] for i in range(round(total * ENGLISH_SHARE))]
    return (*words, *balanced, *foreign)


def speak():
    """Change the generator's words and keep only fonts that can write them."""
    plain = set("abcdefghijklmnopqrstuvwxyz") | set(LETTERS)
    words = [unicodedata.normalize("NFC", word) for word in top_n_list("vi", 30000)]
    words = [word for word in words if set(word) <= plain]
    english = synth.VOCABULARY
    synth.VOCABULARY = weighted(words, english)
    synth.COMMON = weighted(words[:1500], english[:1500])
    for name in ("FONT_FILES", "BOLD_FILES", "ITALIC_FILES"):
        files = getattr(synth, name)
        setattr(synth, name, tuple(file for file in files if complete(synth.FONT_DIR / file)))
