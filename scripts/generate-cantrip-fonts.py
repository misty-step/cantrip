# /// script
# requires-python = ">=3.11"
# dependencies = ["fonttools==4.69.1", "brotli==1.2.1"]
# ///
"""Run `uv run scripts/generate-cantrip-fonts.py` after refreshing Manaburn.

Rune loads sfnt font data. Expand the same Latin cuts the website serves,
preserving the original timestamps, glyphs, layout tables and license records.
Rune already supplies the full IBM Plex Mono regular and medium faces.
"""

from pathlib import Path

from fontTools.ttLib import TTFont


ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "site/cantrip/manaburn/fonts"
DESTINATION = ROOT / "assets/fonts"

DESTINATION.mkdir(exist_ok=True)
for stem in (
    "ibm-plex-sans-latin-400-normal",
    "ibm-plex-sans-latin-500-normal",
    "ibm-plex-sans-latin-600-normal",
    "instrument-serif-latin-400-normal",
    "instrument-serif-latin-400-italic",
):
    with TTFont(SOURCE / f"{stem}.woff2", recalcTimestamp=False) as font:
        font.flavor = None
        font.save(DESTINATION / f"{stem}.ttf")
