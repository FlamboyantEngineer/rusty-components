#!/usr/bin/env python3
"""Cuts the math letters' font, crates/theme/fonts/RustyMath-Regular.otf, out of STIX Two Math.

    pip install fonttools==4.69.1
    python3 tools/cut-math-font.py

The source is fetched at a fixed commit and checked against its digest, so the same fonttools
writes the same bytes. The cut is a generated file: change the letters here and run this again.
"""
import hashlib
import io
from pathlib import Path
import sys
import urllib.request

from fontTools import subset
from fontTools.ttLib import TTFont

# Version 2.13 b170 (tag v2.13), the last tag that holds the built fonts.
COMMIT = "37308d44583ef882dc8b544aaa2e80ac8c406ebf"
SOURCE = f"https://raw.githubusercontent.com/stipub/stixfonts/{COMMIT}/"
FONT = "fonts/static_otf/STIXTwoMath-Regular.otf"
FONT_SHA256 = "f2076b9f1676438439dd41e23676f5ab99056e83d6b8f8c27841591ef2ccfa72"
FONTS = Path(__file__).resolve().parents[1] / "crates/theme/fonts"

# The cut has a name of its own: "STIX Two" is a trademark of the originals.
FAMILY = "Rusty Math"
FACE = "RustyMath-Regular"

LETTERS = [
    # Variants of Greek letters, and the digammas.
    0x3D1, 0x3D5, 0x3D6, 0x3DC, 0x3DD, 0x3F0, 0x3F1, 0x3F4, 0x3F5,
    # Letterlike: double-struck, script and Fraktur letters, and the Hebrew ones.
    0x2102, 0x210A, 0x210B, 0x210C, 0x210D, 0x2110, 0x2111, 0x2112, 0x2115, 0x2118, 0x2119,
    0x211A, 0x211B, 0x211C, 0x211D, 0x2124, 0x2128, 0x212C, 0x212D, 0x212F, 0x2130, 0x2131,
    0x2133, 0x2134, 0x2135, 0x2136, 0x2137, 0x2138, *range(0x2145, 0x214A),
    # Script, bold script, Fraktur, double-struck and bold Fraktur alphabets.
    *range(0x1D49C, 0x1D5A0),
    # Bold and bold italic Greek, and the bold digammas.
    *range(0x1D6A8, 0x1D6E2), *range(0x1D71C, 0x1D756), 0x1D7CA, 0x1D7CB,
    # Double-struck digits.
    *range(0x1D7D8, 0x1D7E2),
]


def cut(source):
    """The bytes of the cut, and how many letters it has."""
    font = TTFont(io.BytesIO(source), recalcTimestamp=False)
    letters = [letter for letter in LETTERS if letter in font.getBestCmap()]
    options = subset.Options()
    options.hinting = False
    options.layout_features = []
    options.drop_tables += ["MATH", "DSIG", "GSUB", "GPOS", "GDEF"]
    # Copyright, names, version, trademark, license and its address.
    options.name_IDs = [0, 1, 2, 3, 4, 5, 6, 7, 13, 14]
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=letters)
    subsetter.subset(font)
    version = font["name"].getDebugName(5)
    names = {
        1: FAMILY,
        3: f"{version};{FACE}",
        4: FAMILY,
        5: f"{version}, cut from STIX Two Math",
        6: FACE,
    }
    for record in font["name"].names:
        if record.nameID in names:
            record.string = names[record.nameID]
    cff = font["CFF "].cff
    cff.fontNames[0] = FACE
    cff.topDictIndex[0].FullName = FAMILY
    cff.topDictIndex[0].FamilyName = FAMILY
    out = io.BytesIO()
    font.save(out)
    return out.getvalue(), len(letters)


def fetch(path):
    with urllib.request.urlopen(SOURCE + path) as answer:
        return answer.read()


def main():
    source = fetch(FONT)
    if hashlib.sha256(source).hexdigest() != FONT_SHA256:
        sys.exit(f"{FONT} is not the file this cut is made from")
    font, letters = cut(source)
    (FONTS / f"{FACE}.otf").write_bytes(font)
    (FONTS / "RustyMath-OFL.txt").write_bytes(fetch("OFL.txt"))
    print(f"{FACE}.otf: {letters} letters, {len(font):,} bytes")


if __name__ == "__main__":
    main()
