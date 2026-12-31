"""Training-only sentences with the signs subtitles use.

The benchmark's generator writes none of `( ) $ & + / *` and the rest, so a recognizer
trained on its lines alone unlearns them. The benchmark itself is left as it is.

Both dashes are drawn, and the label always has the short one (see `label`).
"""
from languages import en

LONG_DASH = "\u2014"
# Share of sentences that get a sign; the others stay as the generator wrote them.
SHARE = 0.7
BRACKETS = (("(", ")"), ("(", ")"), ("(", ")"), ("[", "]"), ("*", "*"), ("<", ">"), ("{", "}"))


def _sound(rng, common):
    """A sound or stage direction, as subtitles write them: (Coughs), [door creaks]."""
    words = " ".join(rng.choice(common) for _ in range(rng.choice((1, 1, 1, 2, 3))))
    opening, closing = rng.choice(BRACKETS)
    stop = "." if rng.random() < 0.25 else ""
    return f"{opening}{words[0].upper()}{words[1:]}{stop}{closing}"


def label(text):
    """What the recognizer is to write for drawn text: the short dash for either dash."""
    return text.replace(LONG_DASH, "-")


def _amount(rng):
    number = rng.choice((str(rng.randint(2, 99)), str(rng.randint(100, 9999)),
                         f"{rng.randint(1, 99)}.{rng.randint(0, 99):02}"))
    return rng.choice((
        f"${number}", f"+{number}", f"{number}%", f"#{rng.randint(1, 99)}",
        f"{rng.randint(1, 30)}/{rng.randint(2, 60)}", f"{number} + {rng.randint(2, 99)}",
        f"£{number}", f"€{number}", f"~{number}", f"{number} = {rng.randint(2, 99)}",
        f"x{rng.randint(2, 9)} @ {number}",
    ))


def _cut(rng, words, index):
    """A sentence broken off or turned aside, marked with a dash of either length."""
    dash = rng.choice((LONG_DASH, "-"))
    before = words[: index - 1] + [words[index - 1].rstrip(",.?!")]
    after = words[index:]
    form = rng.choice(("end", "stuck", "spaced", "end", "stuck", "spaced", "double"))
    if form == "double":  # two short ones, as typed for a long one
        return before[:-1] + [before[-1] + rng.choice(("--", " --"))]
    if form == "end" or not after:
        return before[:-1] + [before[-1] + dash]
    if form == "stuck":
        return before[:-1] + [before[-1] + dash + after[0]] + after[1:]
    return before + [dash] + after


def add_signs(rng, text, common=None):
    """The sentence with one sign put in, or a sound on its own line."""
    common = common or en.words()[1]
    words = text.split()
    index = rng.randrange(1, len(words)) if len(words) > 1 else len(words)
    kind = rng.choices(
        ("sound alone", "sound", "aside", "amount", "between", "dash", "rare"),
        (18, 17, 12, 20, 13, 16, 4),
    )[0]
    if kind == "sound alone":
        return _sound(rng, common)
    if kind == "sound":
        words.insert(rng.choice((0, 0, len(words))), _sound(rng, common))
    elif kind == "aside":
        end = min(len(words), index + rng.randint(1, 3))
        words[index:end] = [f"({' '.join(words[index:end]).rstrip(',.?!')})"]
    elif kind == "amount":
        words.insert(index, _amount(rng))
    elif kind == "between":
        first, second = rng.choice(common), rng.choice(common)
        words.insert(index, rng.choice((
            f"{first} & {second}", f"{first}/{second}", f"{first[0].upper()}&{second[0].upper()}",
            f"*{first}*", f"{first} + {second}", f"@{first}",
        )))
    elif kind == "rare":
        word = words[index - 1].rstrip(",.?!")
        words[index - 1] = rng.choice((
            f"{{{word}}}", f"{word}_{rng.choice(common)}", f"^{word}", f"| {word}", f"\\{word}",
        ))
    else:
        words = _cut(rng, words, index)
    return " ".join(words)
