"""Exercise a packaged Cantrip CLI against an independent, offline v1 archive."""
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import wave


def pcm(stream, frames):
    with wave.open(stream, "wb") as wav:
        wav.setparams((1, 2, 16_000, frames, "NONE", "uncompressed"))
        while frames:
            count = min(16_000 * 30, frames)
            wav.writeframesraw(b"\x00\x00" * count)
            frames -= count


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode(value):
    return json.dumps(value, separators=(",", ":")).encode()


def check(binary, root):
    take = root / "archive" / "fixture"
    take.mkdir(parents=True)
    config = root / "config.toml"
    env = dict(os.environ, CANTRIP_OFFLINE="1", CANTRIP_CONFIG=str(config), CANTRIP_APPLICATION_SUPPORT_DIR=str(root))
    # A cache miss must fail locally, even if the machine has usable keys.
    speech = dict(provider="local", model="offline", openrouter_model="offline",
                  language="en-US", timeout_ms=12000, fallback_openrouter=False,
                  fallback_local=False)
    fields = "".join(f"{key} = {json.dumps(value)}\n" for key, value in speech.items())
    config.write_text("[transcription]\n" + fields + """
[vocabulary]
terms = []
replacements = []
[post_processing]
enabled = false
mode = "raw"
""")
    audio = take / "audio.wav"
    remaining = 45 * 60 * 16_000 + 7
    pcm(str(audio), remaining)
    original = digest(audio.read_bytes())
    (take / "captured").touch()
    sections = []
    while remaining:
        # Constant energy ties choose the last 100 ms span, centered 50 ms
        # from the end of the four-minute window. Keep a 30s minimum tail.
        maximum = 240 * 16_000
        size = remaining if remaining <= maximum else min(maximum, remaining - 480_000) - 800
        part = io.BytesIO()
        pcm(part, size)
        index = len(sections)
        key = digest(encode([1, "speech", index, ["local", ["en-US"], speech, []],
                             digest(part.getvalue())]))
        text = f"Section {index + 1}." + (" Last word." if remaining == size else "")
        value = dict(fallback_reason=None, model="offline", provider="local", text=text)
        checkpoint = take / f"speech-{index + 1:05}-{key}.json"
        checkpoint.write_bytes(encode([key, digest(encode(value)), value]))
        sections.append(text)
        remaining -= size

    command = [binary, "cloud", "transcribe", str(audio), "--resume", "--postproc"]
    expected = " ".join(sections)
    for _ in range(2):
        result = subprocess.run(command, env=env, capture_output=True, text=True, timeout=60)
        assert result.returncode == 0, result.stderr
        assert result.stdout.strip() == expected, result.stdout
    for filename in ["raw.txt", "final.txt"]:
        copies = list(take.glob("resume-*/" + filename))
        assert len(copies) == 2 and all(p.read_text() == expected for p in copies)
        if os.name == "posix":
            assert all(p.stat().st_mode & 0o077 == 0 for p in copies)
    # A broken middle checkpoint cannot produce a truncated success.
    next(take.glob("speech-00005-*.json")).write_text("[")
    result = subprocess.run(command, env=env, capture_output=True, text=True, timeout=60)
    assert result.returncode != 0 and not result.stdout.strip()
    assert len(list(take.glob("resume-*/final.txt"))) == 2
    assert digest(audio.read_bytes()) == original
    print(f"45 minutes + 7 frames, {len(sections)} ordered sections, two intact copies, "
          "corrupt checkpoint rejected, original unchanged")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="cantrip-replay-") as directory:
        check(str(Path(sys.argv[1]).resolve(strict=True)), Path(directory))
