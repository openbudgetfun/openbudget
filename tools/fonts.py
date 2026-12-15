"""Keeps the app's typefaces small: compact TrueType files for the native
hosts and WOFF2 slices for the web.

Native hosts read the TrueType files in `assets/fonts/` that `leptoskit.toml`
declares. Skribble's releases store each glyph in TrueType's loose encoding
and keep a name for every glyph, so this rewrites every glyph in the compact
encoding (outlines, instructions and metrics stay exactly the same, and the
headers are kept as they are) and drops the glyph names, which no renderer
reads.

Browsers get WOFF2 slices instead, written to `public/fonts/`, which only web
builds copy. Each face is cut by script (Latin with the currency signs,
extended Latin, Greek, Cyrillic, Devanagari and the rest), and the
`@font-face` rules between the markers in `assets/app.css` give every slice
the exact characters it holds as its `unicode-range`, so a page downloads only
the slices its text uses. Every rule falls back to the TrueType file, which a
build without `public/` still serves.

Run it from the repository root after replacing a face, with fonttools and
brotli installed (`pip install fonttools brotli`):

    python3 tools/fonts.py          # rewrite
    python3 tools/fonts.py --check  # verify, changing nothing
"""

import io
import os
import re
import sys

from fontTools import subset
from fontTools.ttLib import TTFont

ASSETS = "assets/fonts"
SLICES_DIR = "public/fonts"
STYLESHEET = "assets/app.css"
BEGIN = "/* Web faces: written by tools/fonts.py. */"
END = "/* End of web faces. */"

# (family, weight, TrueType file). Keep in step with `[theme.fonts]` in
# leptoskit.toml: Noto reads, and Linear Playful Bold is the text family's
# bold, because Noto ships one weight.
FACES = [
    ("OpenBudget Text", 400, "SkribbleNoto-Regular.ttf"),
    ("OpenBudget Text", 700, "SkribbleLinearPlayful-Bold.ttf"),
    ("Skribble Linear Playful", 400, "SkribbleLinearPlayful-Regular.ttf"),
    ("Skribble Linear Playful", 700, "SkribbleLinearPlayful-Bold.ttf"),
]

# Slices in the order a codepoint is claimed; `rest` takes what none claims.
# `latin` holds what English text and amounts need, the same characters as
# Google Fonts' latin slice: Basic Latin and Latin-1, a few marks, general
# punctuation and every currency sign, plus the symbol blocks the app's own
# strings use (arrows, maths, keyboard keys and shapes). Extended Latin takes
# the other spacing and combining marks, which would double the first slice.
SLICES = [
    ("latin", [(0x0000, 0x00FF), (0x0131, 0x0131), (0x0152, 0x0153), (0x02BB, 0x02BC),
               (0x02C6, 0x02C6), (0x02DA, 0x02DA), (0x02DC, 0x02DC), (0x0304, 0x0304),
               (0x0308, 0x0308), (0x0329, 0x0329), (0x2000, 0x206F), (0x20A0, 0x20CF),
               (0x2122, 0x2122), (0x2190, 0x23FF), (0x25A0, 0x25FF), (0xFEFF, 0xFEFF),
               (0xFFFD, 0xFFFD)]),
    ("latin-ext", [(0x0100, 0x036F), (0x1D00, 0x1DBF), (0x1E00, 0x1EFF), (0x2C60, 0x2C7F),
                   (0xA720, 0xA7FF), (0xAB30, 0xAB6F), (0x1DF00, 0x1DFFF)]),
    ("greek", [(0x0370, 0x03FF), (0x1F00, 0x1FFF)]),
    ("cyrillic", [(0x0400, 0x052F), (0x1C80, 0x1C8F), (0x2DE0, 0x2DFF), (0xA640, 0xA69F)]),
    ("devanagari", [(0x0900, 0x097F), (0x1CD0, 0x1CFF), (0xA8E0, 0xA8FF)]),
    ("rest", None),
]


def compact(path):
    """The face re-encoded, as bytes."""
    font = TTFont(path, lazy=False, recalcBBoxes=False, recalcTimestamp=False)
    glyf = font["glyf"]
    for name in font.getGlyphOrder():
        # Decoding a glyph drops the bytes it was read from, so saving encodes it again.
        glyf[name].expand(glyf)
    font["post"].formatType = 3.0
    out = io.BytesIO()
    font.save(out)
    return out.getvalue()


def slices(path):
    """Each slice's name and the codepoints of the face it holds."""
    remaining = set(TTFont(path).getBestCmap())
    result = []
    for name, ranges in SLICES:
        if ranges is None:
            taken = set(remaining)
        else:
            taken = {cp for cp in remaining if any(lo <= cp <= hi for lo, hi in ranges)}
        remaining -= taken
        if taken:
            result.append((name, sorted(taken)))
    return result


def slice_file(ttf, name):
    return f"{os.path.splitext(ttf)[0]}.{name}.woff2"


def cut(path, codepoints):
    """The WOFF2 slice of a face, as bytes."""
    options = subset.Options()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.name_languages = ["*"]
    options.notdef_outline = True
    options.glyph_names = False
    options.flavor = "woff2"
    font = TTFont(path)
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=codepoints)
    subsetter.subset(font)
    out = io.BytesIO()
    font.flavor = "woff2"
    font.save(out)
    return out.getvalue()


def unicode_range(codepoints):
    runs = []
    for cp in codepoints:
        if runs and runs[-1][1] == cp - 1:
            runs[-1][1] = cp
        else:
            runs.append([cp, cp])
    return ", ".join(f"U+{lo:X}" if lo == hi else f"U+{lo:X}-{hi:X}" for lo, hi in runs)


def stylesheet(cuts):
    rules = []
    for family, weight, ttf in FACES:
        for name, codepoints in cuts[ttf]:
            rules.append(
                "@font-face {\n"
                f'\tfont-family: "{family}";\n'
                f'\tsrc: url("../fonts/{slice_file(ttf, name)}") format("woff2"),\n'
                f'\t\turl("fonts/{ttf}") format("truetype");\n'
                f"\tfont-weight: {weight};\n"
                "\tfont-display: swap;\n"
                f"\tunicode-range: {unicode_range(codepoints)};\n"
                "}\n"
            )
    return BEGIN + "\n" + "\n".join(rules) + END


def main(args):
    check = "--check" in args
    problems = []
    cuts = {}
    for ttf in sorted({ttf for _, _, ttf in FACES}):
        path = os.path.join(ASSETS, ttf)
        with open(path, "rb") as file:
            before = file.read()
        after = compact(path)
        if len(after) < len(before):
            problems.append(f"{path} is not compact ({len(before)} -> {len(after)} bytes)")
            if not check:
                with open(path, "wb") as file:
                    file.write(after)
        cuts[ttf] = slices(path)
        for name, codepoints in cuts[ttf]:
            out = os.path.join(SLICES_DIR, slice_file(ttf, name))
            if check:
                if not os.path.exists(out):
                    problems.append(f"{out} is missing")
                elif sorted(TTFont(out).getBestCmap()) != codepoints:
                    problems.append(f"{out} does not hold the characters of its slice")
            else:
                os.makedirs(SLICES_DIR, exist_ok=True)
                with open(out, "wb") as file:
                    file.write(cut(path, codepoints))
                print(f"{out}: {os.path.getsize(out)} bytes")
    wanted = {slice_file(ttf, name) for ttf in cuts for name, _ in cuts[ttf]}
    for stale in sorted(set(os.listdir(SLICES_DIR)) - wanted) if os.path.isdir(SLICES_DIR) else []:
        problems.append(f"{SLICES_DIR}/{stale} belongs to no slice")
        if not check:
            os.remove(os.path.join(SLICES_DIR, stale))

    with open(STYLESHEET, encoding="utf-8") as file:
        css = file.read()
    block = re.compile(re.escape(BEGIN) + ".*?" + re.escape(END), re.S)
    if not block.search(css):
        print(f"{STYLESHEET} has no `{BEGIN}` ... `{END}` block")
        return 1
    rewritten = block.sub(lambda _: stylesheet(cuts), css)
    if rewritten != css:
        problems.append(f"{STYLESHEET} declares other web faces")
        if not check:
            with open(STYLESHEET, "w", encoding="utf-8") as file:
                file.write(rewritten)

    if check and problems:
        print("\n".join(problems) + "\nRun python3 tools/fonts.py from the repository root.")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
