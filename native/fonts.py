# The app's fonts. @fontsource ships them as variable woff2 files split by
# script, which GPUI's text system cannot load, so this pins each weight the app uses to a static
# TTF and merges the script subsets back into one file per weight. Run from the repo root after
# `cd native && pnpm install`, with fontTools and brotli available:
#   python3 native/fonts.py [package ...]
# Writes native/assets/fonts/<Family>-<weight>.ttf and each family's OFL. Commit what it writes.
import pathlib
import shutil
import sys
import tempfile

from fontTools.merge import Merger
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / 'native' / 'assets' / 'fonts'

CYRILLIC = ['latin', 'latin-ext', 'cyrillic', 'cyrillic-ext']
GREEK = [*CYRILLIC, 'greek', 'vietnamese']
UI = [400, 500, 600, 700]

# (package, family name in the TTF, subsets, weights). Onest is the default face, of the interface
# and of headings; the rest are the choices in Settings > Appearance, one per style, each with
# Cyrillic. Google Sans is Material You's. Syne draws the wordmark only and is not offered.
FONTS = [
    ('onest', 'Onest', CYRILLIC, UI),
    ('inter', 'Inter', GREEK, UI),
    ('open-sans', 'Open Sans', GREEK, UI),
    ('montserrat', 'Montserrat', [*CYRILLIC, 'vietnamese'], UI),
    ('nunito', 'Nunito', [*CYRILLIC, 'vietnamese'], UI),
    ('ibm-plex-sans', 'IBM Plex Sans', GREEK, UI),
    ('roboto-condensed', 'Roboto Condensed', GREEK, UI),
    ('exo-2', 'Exo 2', [*CYRILLIC, 'vietnamese'], UI),
    ('jetbrains-mono', 'JetBrains Mono', GREEK, UI),
    ('google-sans', 'Google Sans', CYRILLIC, UI),
    ('syne', 'Syne', ['latin'], [800]),
]

OUT.mkdir(parents=True, exist_ok=True)
for package, family, subsets, weights in FONTS:
    files = ROOT / 'native' / 'node_modules' / '@fontsource-variable' / package / 'files'
    # The OFL travels with the font.
    shutil.copy(files.parent / 'LICENSE', OUT / f'OFL-{family.replace(" ", "")}.txt')
    for weight in weights:
        if sys.argv[1:] and package not in sys.argv[1:]:
            continue
        with tempfile.TemporaryDirectory() as tmp:
            parts = []
            mapped = set()
            for subset in subsets:
                path = files / f'{package}-{subset}-wght-normal.woff2'
                try:
                    static = instantiateVariableFont(
                        TTFont(path), {'wght': weight}, updateFontNames=True
                    )
                except ValueError:
                    # Google Sans's STAT names only some weights; the names are set below anyway.
                    static = instantiateVariableFont(TTFont(path), {'wght': weight})
                static.flavor = None
                # The subsets repeat a few letters (Oxanium's latin-ext has its own A, B and C), and
                # the merger swaps each for the later copy in a `locl` feature every text gets. The
                # copy has no hinting and little kerning, so it drew a pixel off its neighbours at
                # some sizes ("bLACK"). The first subset keeps the letter.
                for table in static['cmap'].tables:
                    table.cmap = {u: g for u, g in table.cmap.items() if u not in mapped}
                mapped |= static.getBestCmap().keys()
                part = pathlib.Path(tmp) / f'{subset}.ttf'
                static.save(part)
                parts.append(str(part))
            merged = Merger().merge(parts) if len(parts) > 1 else TTFont(parts[0])
            # One family with a weight each, so GPUI matches `font_weight` to the right file.
            name = merged['name']
            for rec in list(name.names):
                if rec.nameID in (16, 17, 21, 22, 25):
                    name.removeNames(nameID=rec.nameID)
            name.setName(family, 1, 3, 1, 0x409)
            name.setName('Regular', 2, 3, 1, 0x409)
            name.setName(f'{family} {weight}', 4, 3, 1, 0x409)
            name.setName(f'{family.replace(" ", "")}-{weight}', 6, 3, 1, 0x409)
            merged['OS/2'].usWeightClass = weight
            merged.save(OUT / f'{family.replace(" ", "")}-{weight}.ttf')
            print(f'{family} {weight}: {(OUT / f"{family.replace(" ", "")}-{weight}.ttf").stat().st_size} bytes')
