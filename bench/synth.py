"""Render subtitle clips with known text, to measure accuracy without any real video."""
import random
from dataclasses import dataclass
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

from languages import en

FONT_DIR = Path("C:/Windows/Fonts")


def installed(*names):
    return tuple(name for name in names if (FONT_DIR / name).is_file())


FONT_FILES = installed(
    "georgia.ttf", "times.ttf", "GARA.TTF", "pala.ttf", "cambria.ttc", "constan.ttf",
    "arial.ttf", "calibri.ttf", "segoeui.ttf", "verdana.ttf", "trebuc.ttf", "tahoma.ttf",
)
ITALIC_FILES = installed(
    "georgiai.ttf", "timesi.ttf", "palai.ttf", "cambriai.ttf", "ariali.ttf", "calibrii.ttf",
    "segoeuii.ttf", "verdanai.ttf",
)
BOLD_FILES = installed(
    "georgiab.ttf", "timesbd.ttf", "palab.ttf", "arialbd.ttf", "calibrib.ttf", "segoeuib.ttf",
    "verdanab.ttf", "trebucbd.ttf",
)
# White is what games use most (RGB values).
WHITE = (255, 255, 255)
OTHER_COLOURS = (
    (235, 232, 225), (245, 240, 200), (255, 228, 120), (255, 200, 60), (170, 215, 255),
    (185, 240, 180), (255, 180, 200), (255, 120, 100), (190, 190, 190), (140, 230, 235),
)
STYLES = ("shadow", "faint shadow", "outline", "faint outline")
# How dark the faint edges are; lower than this the text is not readable on white.
EDGE_ALPHA = {"faint shadow": (160, 190), "faint outline": (115, 150)}
# Hard cases on top of colour, edge and scenery, each with the share of clips that get it.
TRAIT_SHARES = {
    "small": 0.15,
    "italic": 0.12,
    "bold": 0.12,
    "all caps": 0.10,
    "symbols": 0.20,
    "translucent": 0.12,
    "soft video": 0.20,
    "particles": 0.20,
    "flicker": 0.12,
    "cut": 0.10,
    "typing": 0.15,
    "followed": 0.15,
    "no text": 0.08,
    "two sentences": 0.25,
}
TRAITS = tuple(TRAIT_SHARES)


@dataclass(frozen=True)
class Recipe:
    """What the clips are made of. Tools that want other clips pass another recipe."""

    vocabulary: tuple
    common: tuple
    fonts: tuple = FONT_FILES
    bold: tuple = BOLD_FILES
    italic: tuple = ITALIC_FILES
    trait_shares: dict = None  # None: TRAIT_SHARES
    decorate: object = None  # (rng, sentence, common words) to a sentence with more in it
    varied: bool = False  # whether a tool may vary the background afterwards


ENGLISH = Recipe(*en.words())


def recipe_for(language):
    """The benchmark's clips in one of `languages.LANGUAGES`, in the fonts that can write it."""
    fonts = (
        tuple(file for file in files if language.writes(FONT_DIR / file))
        for files in (FONT_FILES, BOLD_FILES, ITALIC_FILES)
    )
    return Recipe(*language.words(), *fonts)


@dataclass
class Caption:
    text: str
    glyphs: Image.Image
    appear: float
    vanish: float


@dataclass
class Clip:
    seed: int
    text: str
    width: int
    height: int
    appear: float
    vanish: float
    fade_in: float
    fade_out: float
    glyphs: Image.Image
    background: np.ndarray
    drift: tuple
    noise: float
    quality: int
    colour: tuple = WHITE
    style: str = "shadow"
    lines: int = 1
    traits: frozenset = frozenset()
    follow: Caption = None
    typing_speed: float = 0.0  # characters per second, 0 when the text appears at once
    softness: float = 1.0  # the picture is scaled down to this and up again
    background2: np.ndarray = None
    cut_at: float = 0.0
    flicker: float = 0.0
    particle_count: int = 0

    @property
    def captions(self):
        if not self.text:
            return ()
        first = Caption(self.text, self.glyphs, self.appear, self.vanish)
        return (first, self.follow) if self.follow else (first,)

    @property
    def texts(self):
        return [caption.text for caption in self.captions]

    @property
    def end(self):
        return self.follow.vanish if self.follow else self.vanish

    @property
    def complete(self):
        """When the first text is fully there to be read."""
        return self.appear + (len(self.text) / self.typing_speed if self.typing_speed else 0.0)

    def opacity(self, moment, caption=None):
        appear = caption.appear if caption else self.appear
        vanish = caption.vanish if caption else self.vanish
        if moment < appear or moment > vanish:
            return 0.0
        rising = (moment - appear) / self.fade_in if self.fade_in else 1.0
        falling = (vanish - moment) / self.fade_out if self.fade_out else 1.0
        return float(max(0.0, min(1.0, rising, falling)))

    def glyphs_at(self, moment):
        """RGBA pixels of the text on screen at `moment`, typed part only."""
        for caption in self.captions:
            opacity = self.opacity(moment, caption)
            if opacity > 0:
                break
        else:
            return np.zeros((self.height, self.width, 4), np.float32)
        layer = np.array(caption.glyphs, np.float32)
        layer[:, :, 3] *= opacity
        if self.typing_speed and caption.text == self.text and moment < self.complete:
            typed = (moment - self.appear) * self.typing_speed / len(self.text)
            hide_untyped(layer, typed, self.lines)
        return layer

    def particles_at(self, moment):
        """(x, y, radius) of the specks flying in front of the text."""
        rng = random.Random(self.seed * 31 + 1)
        particles = []
        for _ in range(self.particle_count):
            x, y = rng.uniform(0, self.width), rng.uniform(0, self.height)
            speed_x, speed_y = rng.uniform(-90, 90), rng.uniform(20, 160)
            radius = rng.choice((1, 1, 2, 2, 3))
            particles.append((
                int(x + speed_x * moment) % self.width,
                int(y + speed_y * moment) % self.height,
                radius,
            ))
        return particles

    def scenery_at(self, moment):
        picture = self.background
        if self.background2 is not None and moment >= self.cut_at:
            picture = self.background2
        shift_x = int(moment * self.drift[0]) % (picture.shape[1] - self.width)
        shift_y = int(moment * self.drift[1]) % (picture.shape[0] - self.height)
        view = picture[shift_y : shift_y + self.height, shift_x : shift_x + self.width]
        view = view.astype(np.float32)
        if self.flicker:
            view = view * (1 + self.flicker * np.sin(moment * 2 * np.pi * 1.7))
        return np.clip(view, 0, 255)

    def frame_at(self, moment):
        """BGR picture of the scan area at `moment` seconds."""
        frame = self.scenery_at(moment)
        layer = self.glyphs_at(moment)
        weight = layer[:, :, 3:] / 255
        frame = (frame * (1 - weight) + layer[:, :, 2::-1] * weight).astype(np.uint8)
        for x, y, radius in self.particles_at(moment):
            cv2.circle(frame, (x, y), radius, (235, 245, 255), -1, cv2.LINE_AA)
        if self.softness < 1:
            small = cv2.resize(frame, None, fx=self.softness, fy=self.softness, interpolation=cv2.INTER_AREA)
            frame = cv2.resize(small, (self.width, self.height), interpolation=cv2.INTER_LINEAR)
        grain = np.random.default_rng((self.seed, int(moment * 100))).normal(0, self.noise, frame.shape)
        frame = np.clip(frame + grain, 0, 255).astype(np.uint8)
        _, encoded = cv2.imencode(".jpg", frame, [cv2.IMWRITE_JPEG_QUALITY, self.quality])
        return cv2.imdecode(encoded, cv2.IMREAD_COLOR)


def hide_untyped(layer, typed, lines):
    """Clear what has not been typed yet; `typed` is the fraction of the whole text."""
    height = layer.shape[0]
    rows = np.flatnonzero(layer[:, :, 3].max(axis=1) > 0)
    if not len(rows):
        return
    bands = [(0, height)]
    if lines == 2:
        middle = (rows[0] + rows[-1]) // 2
        bands = [(0, middle), (middle, height)]
    for index, (top, bottom) in enumerate(bands):
        columns = np.flatnonzero(layer[top:bottom, :, 3].max(axis=0) > 0)
        if not len(columns):
            continue
        part = min(1.0, max(0.0, typed * len(bands) - index))
        limit = int(columns[0] + part * (columns[-1] + 1 - columns[0]))
        layer[top:bottom, limit:, 3] = 0


def invent_name(rng):
    """A made-up proper noun, standing for names no dictionary knows."""
    syllables = [
        rng.choice("bcdfghklmnprstvwz") + rng.choice("aeiouy") + rng.choice(("", "", "n", "r", "l", "th"))
        for _ in range(rng.randint(2, 3))
    ]
    return "".join(syllables).capitalize()


def make_sentence(rng, recipe):
    words = []
    for _ in range(rng.randint(3, 13)):
        chance = rng.random()
        if chance < 0.06:
            words.append(invent_name(rng))
        else:
            words.append(rng.choice(recipe.common if chance < 0.6 else recipe.vocabulary))
    words[0] = words[0][0].upper() + words[0][1:]
    for index in range(1, len(words) - 1):
        if rng.random() < 0.08:
            words[index] += ","
    return " ".join(words) + rng.choice((".", ".", ".", "?", "!", "...", ","))


def add_symbols(rng, sentence, recipe):
    """Numbers, quotes, brackets and speaker names, as dialogue often has."""
    words = sentence.split()
    kind = rng.choice(("number", "quote", "bracket", "speaker", "dash"))
    index = rng.randrange(1, len(words))
    if kind == "number":
        words.insert(index, rng.choice((
            str(rng.randint(2, 99)),
            f"{rng.randint(1, 9)},{rng.randint(0, 999):03}",
            f"{rng.randint(1, 12)}:{rng.randint(0, 59):02}",
            f"{rng.randint(5, 95)}%",
        )))
    elif kind == "quote":
        words[index] = f'"{words[index].rstrip(",.?!")}"'
    elif kind == "bracket":
        words.insert(0, f"[{rng.choice(recipe.common)}]")
    elif kind == "speaker":
        words.insert(0, invent_name(rng) + ":")
    else:
        words.insert(0, "-")
    return " ".join(words)


def make_glow(size, centre, radius, sigma):
    """A blurred disc in a (width, height) picture, blurred at reduced size to save time."""
    shrink = max(1, int(sigma // 6))
    small = (size[0] // shrink, size[1] // shrink)
    glow = np.zeros((small[1], small[0]), np.float32)
    # Sub-pixel position and radius, so that the small disc lies where the large one would.
    point = tuple(int(round(((value + 0.5) / shrink - 0.5) * 16)) for value in centre)
    small_radius = (radius + 0.5) / shrink - 0.5  # smoothing widens a disc by half a pixel
    cv2.circle(glow, point, int(round(small_radius * 16)), 1.0, -1, cv2.LINE_AA, 4)
    glow = cv2.GaussianBlur(glow, (0, 0), sigma / shrink)
    return cv2.resize(glow, size, interpolation=cv2.INTER_LINEAR)


def make_background(rng, width, height, colour):
    """Textured scenery larger than the view, so that it can move behind the text.

    Besides ordinary scenes there are glaring ones and ones close to the text colour.
    """
    generator = np.random.default_rng(rng.randrange(2**32))
    size = (width * 2, height * 2)
    mood = rng.choices(("any", "glare", "same"), (45, 25, 30))[0]
    if mood == "same":
        base = np.array(colour[::-1], float) * rng.uniform(0.88, 1.0)
        contrast = rng.uniform(0.25, 0.7)
    elif mood == "glare":
        base = np.array([rng.uniform(215, 250) for _ in range(3)])
        contrast = rng.uniform(0.3, 0.8)
    else:
        level = rng.choice((25, 45, 70, 100, 140, 190))
        base = level * np.array([rng.uniform(0.7, 1.15) for _ in range(3)])
        contrast = 1.0
    texture = np.zeros((size[1], size[0]))
    for cell, strength in ((160, 40), (40, 25), (10, 12), (3, 8)):
        coarse = generator.normal(0, 1, (size[1] // cell + 2, size[0] // cell + 2))
        texture += strength * cv2.resize(coarse, size, interpolation=cv2.INTER_CUBIC)
    picture = np.clip(base + texture[:, :, None] * contrast, 0, 255).astype(np.uint8)
    # Bright patches of light.
    for _ in range(rng.choice((0, 0, 3, 8))):
        centre = (rng.randrange(size[0]), rng.randrange(size[1]))
        radius = rng.randint(height // 3, height)
        glow = make_glow(size, centre, radius, height / 4)[:, :, None]
        picture = (picture + (255 - picture) * glow * rng.uniform(0.5, 0.95)).astype(np.uint8)
    # Sharp strokes (grass, sparks, metal) that can pass for parts of letters.
    for _ in range(rng.choice((0, 0, 60, 200, 500))):
        start = (rng.randrange(size[0]), rng.randrange(size[1]))
        end = (start[0] + rng.randint(-60, 60), start[1] + rng.randint(-40, 40))
        stroke = rng.choice((colour[::-1], (60, 180, 220), (20, 30, 40), (230, 240, 245)))
        cv2.line(picture, start, end, stroke, rng.randint(1, 3), cv2.LINE_AA)
    return picture


def wrap(text, lines):
    """Split a sentence into one or two lines of similar length."""
    if lines == 1:
        return [text]
    words = text.split()
    cut = min(
        range(1, len(words)),
        key=lambda i: abs(len(" ".join(words[:i])) - len(" ".join(words[i:]))),
    )
    return [" ".join(words[:cut]), " ".join(words[cut:])]


@dataclass
class Look:
    """How the text of one clip is drawn; a following subtitle looks the same."""

    font_file: str
    size: int
    colour: tuple
    style: str
    lines: int
    alpha: int
    edge_alpha: int


def make_look(rng, height, colour, style, lines, traits, recipe):
    files = recipe.italic if "italic" in traits else recipe.bold if "bold" in traits else recipe.fonts
    scale = rng.uniform(0.17, 0.21) if "small" in traits else rng.uniform(0.22, 0.36)
    return Look(
        font_file=str(FONT_DIR / rng.choice(files)),
        size=int(height / lines * scale),
        colour=colour,
        style=style,
        lines=lines,
        alpha=rng.randint(165, 205) if "translucent" in traits else 255,
        edge_alpha=rng.randint(*EDGE_ALPHA.get(style, (215, 255))),
    )


def load_font(path, size):
    """A variable font is set to regular weight: many are hairline thin by default."""
    font = ImageFont.truetype(path, size)
    try:
        axes = font.get_variation_axes()
    except OSError:  # a static font
        return font
    font.set_variation_by_axes(
        [400 if axis.get("name") == b"Weight" else axis["default"] for axis in axes]
    )
    return font


def make_glyphs(look, text, width, height):
    """RGBA layer with the text and its dark edge, centred and fitted to the area."""
    lines = look.lines if len(text.split()) > 1 else 1
    parts = wrap(text, lines)
    size = look.size
    font = load_font(look.font_file, size)
    while max(font.getlength(part) for part in parts) > width * 0.94:
        size -= 1
        font = load_font(look.font_file, size)
    centres = [(width / 2, height / 2 + (i - (lines - 1) / 2) * size * 1.3) for i in range(lines)]
    offset = max(2, size // 14) if look.style.endswith("shadow") else 0
    stroke = max(1, size // 18) if look.style.endswith("outline") else 1
    if look.style == "faint shadow":
        stroke = 0
    dark = (0, 0, 0, look.edge_alpha)
    edge = Image.new("RGBA", (width, height))
    draw = ImageDraw.Draw(edge)
    for part, (x, y) in zip(parts, centres):
        draw.text(
            (x + offset, y + offset), part, font=font, anchor="mm",
            fill=dark, stroke_width=stroke, stroke_fill=dark,
        )
    edge = edge.filter(ImageFilter.GaussianBlur(max(0.6, offset / 2)))
    fill = Image.new("L", (width, height))
    draw = ImageDraw.Draw(fill)
    for part, position in zip(parts, centres):
        draw.text(position, part, font=font, anchor="mm", fill=255)
    # Blend the fill over the edge; a translucent fill lets the edge and scenery through.
    cover = np.asarray(fill, np.float32)[:, :, None] / 255
    text_alpha = cover * look.alpha / 255
    under_alpha = np.asarray(edge, np.float32)[:, :, 3:] / 255 * (1 - cover)
    alpha = text_alpha + under_alpha
    colour = np.array(look.colour, np.float32) * text_alpha / np.maximum(alpha, 1e-6)
    merged = np.concatenate([colour, alpha * 255], axis=2)
    return Image.fromarray(np.clip(np.round(merged), 0, 255).astype(np.uint8), "RGBA")


def draw_traits(rng, recipe):
    shares = recipe.trait_shares or TRAIT_SHARES
    traits = {name for name, share in shares.items() if rng.random() < share}
    if "no text" in traits:
        traits -= {"small", "italic", "bold", "all caps", "symbols", "translucent", "typing", "followed", "two sentences"}
    if "italic" in traits:
        traits.discard("bold")
    return frozenset(traits)


def join_sentences(rng, recipe):
    """Two short sentences on one subtitle, as quick dialogue has."""
    first = " ".join(make_sentence(rng, recipe).rstrip(",.?!").split()[: rng.randint(2, 6)])
    second = " ".join(make_sentence(rng, recipe).split()[-rng.randint(2, 6) :])
    mark = rng.choice((".", ".", ".", "?", "!", "...", ";"))
    if mark != ";":
        second = second[0].upper() + second[1:]
    return f"{first.rstrip(',.?!')}{mark} {second}"


def make_text(rng, traits, recipe):
    text = join_sentences(rng, recipe) if "two sentences" in traits else make_sentence(rng, recipe)
    if "symbols" in traits:
        text = add_symbols(rng, text, recipe)
    if "all caps" in traits:
        text = text.upper()
    if recipe.decorate:
        text = recipe.decorate(rng, text, recipe.common)
        if "all caps" in traits:
            text = text.upper()
    return text


def make_clip(seed, recipe=ENGLISH):
    rng = random.Random(seed)
    traits = draw_traits(rng, recipe)
    width, height = rng.choice(((1536, 100), (1536, 162), (3072, 162)))
    text = "" if "no text" in traits else make_text(rng, traits, recipe)
    lines = 2 if len(text.split()) >= 6 and rng.random() < 0.3 else 1
    if lines == 2:
        height = int(height * 1.7)
    colour = WHITE if rng.random() < 0.5 else rng.choice(OTHER_COLOURS)
    style = rng.choice(STYLES)
    look = make_look(rng, height, colour, style, lines, traits, recipe)
    glyphs = make_glyphs(look, text, width, height) if text else Image.new("RGBA", (width, height))
    appear = rng.uniform(0.3, 0.8)
    typing_speed = rng.uniform(30, 70) if "typing" in traits else 0.0
    typed_for = len(text) / typing_speed if typing_speed else 0.0
    vanish = appear + typed_for + rng.uniform(2.2, 5.0)
    fade_in = 0.0 if typing_speed else rng.choice((0.0, 0.2, 0.4, 0.8))
    fade_out = rng.choice((0.0, 0.2, 0.5))
    follow = None
    if "followed" in traits:
        # The next subtitle takes over with hardly any pause, as in quick dialogue.
        fade_out, fade_in = 0.0, 0.0
        following = make_text(rng, traits, recipe)
        start = vanish + rng.choice((0.001, 0.04, 0.08))
        follow = Caption(
            following, make_glyphs(look, following, width, height), start, start + rng.uniform(2.2, 4.0)
        )
    background2, cut_at = None, 0.0
    if "cut" in traits:
        background2 = make_background(rng, width, height, colour)
        cut_at = rng.uniform(appear + 0.3, vanish - 0.3)
    return Clip(
        seed=seed,
        text=text,
        width=width,
        height=height,
        appear=appear,
        vanish=vanish,
        fade_in=fade_in,
        fade_out=fade_out,
        glyphs=glyphs,
        background=make_background(rng, width, height, colour),
        drift=(rng.choice((0, 15, 60, 150, 400)), rng.choice((0, 0, 10, 30))),
        noise=rng.choice((0.0, 3.0, 6.0, 10.0)),
        quality=rng.choice((30, 45, 65, 80, 95)),
        colour=colour,
        style=style,
        lines=lines,
        traits=traits,
        follow=follow,
        typing_speed=typing_speed,
        softness=rng.choice((0.5, 0.6, 0.75)) if "soft video" in traits else 1.0,
        background2=background2,
        cut_at=cut_at,
        flicker=rng.uniform(0.1, 0.3) if "flicker" in traits else 0.0,
        particle_count=rng.randint(20, 120) * width // 1536 if "particles" in traits else 0,
    )
