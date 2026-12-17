"""Make a self-contained gallery. No remote fonts, scripts or player."""
import base64
import re
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
site = here.parents[1] / "site/cantrip"
kit = site / "manaburn"


def data(path, mime):
    return "data:" + mime + ";base64," + base64.b64encode(path.read_bytes()).decode()


def inline_font(match):
    return "url('" + data(kit / match.group(1), "font/woff2") + "')"


if __name__ == "__main__":
    movie, output = map(Path, sys.argv[1:])
    html = (here / "study.template.html").read_text()
    theme = re.sub(r"url\('\./(fonts/[^']+)'\)", inline_font, (kit / "manaburn.css").read_text())
    licenses = "\n".join(path.read_text() for path in sorted((kit / "fonts").glob("OFL-*.txt")))
    html = html.replace('<link rel="stylesheet" href="../../site/cantrip/manaburn/manaburn.css">',
                        "<style>/*\n" + licenses + "\n*/\n" + theme + "</style>")
    html = html.replace('<link rel="stylesheet" href="study.css">',
                        "<style>" + (here / "study.css").read_text() + "</style>")
    html = html.replace('<script src="study.js"></script>',
                        "<script>" + (here / "study.js").read_text() + "</script>")
    html = html.replace("../../site/cantrip/mark.svg", data(site / "mark.svg", "image/svg+xml"))
    html = html.replace('src="streams.mp4"', 'src="' + data(movie, "video/mp4") + '"')
    assert not re.search(r' (?:src|href)="(?!data:)', html)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(html)
    print(output)
