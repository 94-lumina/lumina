"""Vietnamese: its words, the fonts that can write them and its measured sentences."""
import unicodedata
from functools import lru_cache

from PIL import ImageFont
from wordfreq import top_n_list

from languages import en

TONES = ("", "\u0300", "\u0309", "\u0303", "\u0301", "\u0323")
BASES = ("a", "ă", "â", "e", "ê", "i", "o", "ô", "ơ", "u", "ư", "y")
# Every letter Vietnamese adds tones or marks to, small ones first, then capitals.
LETTERS = [unicodedata.normalize("NFC", base + tone) for base in BASES for tone in TONES] + ["đ"]
LETTERS += [letter.upper() for letter in LETTERS]
# Share of words drawn for a letter picked evenly, so that rare letters are learned too.
BALANCED_SHARE = 0.15
# Share of English words: dialogue keeps names and terms in English.
ENGLISH_SHARE = 0.05

BRACKETS = ("(Ho)", "(Cười lớn.)", "(Thở dài) Tôi biết.", "Đợi (một chút) nhé.", "(Cửa mở)",
            "Đi thôi (có lẽ).")
# The counterparts of the English ones, sign for sign.
SIGNS = ("Có/không, chọn một.", "Ăn & ngủ suốt ngày.", "Hôm nay tốn $50 rồi.",
         "Nhận +15 máu ngay.", "Nhấn * để tiếp tục.", "Phòng #7 đã mở.", "Bạn đã làm *gì*?",
         "Chỉ còn 5% thôi.", "Thế đấy\u2014tôi đâu biết.", "Thế đấy-tôi đâu biết.",
         "Khoan, tôi không định\u2014", "Khoan, tôi không định-",
         "Tôi tưởng \u2014 thôi, bỏ đi.", "Tôi tưởng - thôi, bỏ đi.")


@lru_cache(maxsize=None)
def writes(font):
    """Whether a font has its own shape for every Vietnamese letter."""
    face = ImageFont.truetype(str(font), 40)
    nothing = bytes(face.getmask("\uffff"))
    return all(bytes(face.getmask(letter)) != nothing for letter in LETTERS)


def weighted(words_of_it, english):
    """A list to pick from evenly: the words, more of those with rare letters, some English.

    The generator only ever picks at random from its word list, so repeating entries is
    enough to set how often each kind comes.
    """
    by_letter = {}
    for word in words_of_it:
        for letter in sorted(set(word) & set(LETTERS)):
            by_letter.setdefault(letter, []).append(word)
    total = len(words_of_it) / (1 - BALANCED_SHARE - ENGLISH_SHARE)
    each = round(total * BALANCED_SHARE / len(by_letter))
    balanced = [group[i % len(group)] for group in by_letter.values() for i in range(each)]
    foreign = [english[i % len(english)] for i in range(round(total * ENGLISH_SHARE))]
    return (*words_of_it, *balanced, *foreign)


@lru_cache(maxsize=None)
def words():
    """(vocabulary, common words) from a public frequency list, some English among them."""
    plain = set("abcdefghijklmnopqrstuvwxyz") | set(LETTERS)
    own = [unicodedata.normalize("NFC", word) for word in top_n_list("vi", 30000)]
    own = [word for word in own if set(word) <= plain]
    vocabulary, common = en.words()
    return weighted(own, vocabulary), weighted(own[:1500], common)
