"""English: its words, its measured sentences and the trouble only it has."""
import re
from functools import lru_cache

from wordfreq import top_n_list


@lru_cache(maxsize=None)
def words():
    """General vocabulary from a public frequency list: nothing is taken from samples."""
    vocabulary = tuple(
        word for word in top_n_list("en", 30000) if re.fullmatch(r"[a-z]+('[a-z]+)?", word)
    )
    return vocabulary, vocabulary[:1500]


def writes(font):
    """Every font of the generator has the English letters."""
    return True


BRACKETS = ("(Coughs)", "(Laughs.)", "(Sighs) I know.", "Wait (quietly) here.", "(Door opens)",
            "We go now (maybe).")
SIGNS = ("Yes/no, pick one.", "Rock & roll forever.", "It costs $50 today.",
         "Gain +15 health now.", "Press * to go on.", "Room #7 is open.", "You did *what*?",
         "Only 5% are left.", "Well\u2014I never knew.", "Well-I never knew.",
         "Wait, I didn't mean\u2014", "Wait, I didn't mean-", "I thought \u2014 no, never mind.",
         "I thought - no, never mind.")

# Made-up lines with a capital I that stands alone or starts a word.
CAPITAL_I = (
    "I know.", "(Sighs) I know.", "Wait, I didn't mean-", "Well, I never knew.",
    "I think I can.", "- I will go.", "I'm here now.", "What can I do?",
    "It is late.", "If you say so.", "In the morning.", "Is that all?",
    "I... don't know.", "I-I can't.", "Well, I... no.", "It's Ian.",
)
# The fonts in which a capital I looks like a small L.
CAPITAL_I_FONTS = ("arial", "arialbd", "segoeui", "seguisb", "calibri", "trebuc")


def confused(want, got):
    """(stand-alone marks read as a small L, stand-alone marks lost) of one line."""
    wanted, read = (re.findall(r"(?<!\w)([Il|1])(?!\w)", text) for text in (want, got))
    return max(0, read.count("l") - wanted.count("l")), max(0, len(wanted) - len(read))


def capital_i_summary(pairs):
    as_l, lost = map(sum, zip(*(confused(want, got) for want, got in pairs)))
    return f"lone I read as l {as_l}, lost {lost}"
