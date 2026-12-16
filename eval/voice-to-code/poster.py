"""Check the pilot task in a temporary export. Run candidate code in isolation."""

import argparse
import shutil
import subprocess
import tarfile
import tempfile
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import urljoin

from solver import isolated

REPO = Path(__file__).resolve().parents[2]
BASE = "990cad1d6ac5b93b2ee7b4c3f3440e2319621480"
REFERENCE = "d8be7f0c3c71581abea8ccf2fc90a9ec7c246b8e"


class Player(HTMLParser):
    found = False

    def handle_starttag(self, tag, attrs):
        if tag != "video":
            return
        video = dict(attrs)
        if (
            {"controls", "playsinline"} <= video.keys()
            and urljoin("/", video.get("poster")) == "/listening.png"
            and urljoin("/", video.get("src")) == "/cantrip-hud.mp4"
        ):
            self.found = True


def check(repo, revision, *, refresh_once=False, candidate=False):
    with tempfile.TemporaryDirectory() as staging:
        archive = Path(staging) / "source.tar"
        root = Path(staging) / "source"
        subprocess.run(
            ["git", "-C", repo, "archive", "-o", archive, revision], check=True
        )
        with tarfile.open(archive) as tar:
            tar.extractall(root, filter="data")
        golden = root / "tests/golden/rune-cantrip-recording-dark.png"
        copy = root / "site/cantrip/listening.png"
        movie = (root / "design/cantrip-gallery/cantrip-hud.mp4").read_bytes()
        out = root / "dist/cantrip-site"
        # Today's two images were identical on the broken revision. Force a
        # future change, then test another build without the duplicate.
        if refresh_once:
            shutil.copyfile(golden.with_name("rune-cantrip-local-dark.png"), golden)
            shutil.copyfile(golden, copy)
        for step in ("initial", "changed", "missing-copy"):
            if step == "changed":
                shutil.copyfile(
                    golden.with_name("rune-cantrip-processing-dark.png"), golden
                )
            if step == "missing-copy":
                copy.unlink(missing_ok=True)
                shutil.copyfile(golden.with_name("rune-cantrip-ready-dark.png"), golden)
            expected = golden.read_bytes()
            try:
                command = ["node", "site/scripts/cantrip.mjs"]
                if candidate:
                    isolated(command, root, 60).check_returncode()
                else:
                    subprocess.run(
                        command, cwd=root, check=True, timeout=60, capture_output=True
                    )
                player = Player()
                player.feed((out / "index.html").read_text())
                if not player.found or (out / "cantrip-hud.mp4").read_bytes() != movie:
                    return f"{step}/player"
                if (out / "listening.png").read_bytes() != expected:
                    return f"{step}/stale"
            except (subprocess.CalledProcessError, subprocess.TimeoutExpired):
                return f"{step}/build"
            except FileNotFoundError as error:
                if error.filename == "node":
                    raise
                return f"{step}/missing"
    return "pass"


def calibrate():
    controls = [
        ("original", BASE, False, "changed/stale"),
        ("one-time refresh", BASE, True, "changed/stale"),
        ("shipped build", REFERENCE, False, "pass"),
    ]
    for name, revision, refresh, expected in controls:
        result = check(REPO, revision, refresh_once=refresh)
        print(f"{name}  {result}")
        if result != expected:
            raise SystemExit(f"Calibration failed. Expected {expected}.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--calibrate", action="store_true")
    source.add_argument(
        "--candidate", type=Path, help="Clean checkout of a committed answer"
    )
    args = parser.parse_args()
    if args.calibrate:
        calibrate()
    else:
        if subprocess.check_output(
            ["git", "-C", args.candidate, "status", "--porcelain"]
        ):
            raise SystemExit(
                "Commit the complete answer in the disposable checkout first."
            )
        outcome = check(args.candidate, "HEAD", candidate=True)
        print(outcome)
        raise SystemExit(0 if outcome == "pass" else 1)
