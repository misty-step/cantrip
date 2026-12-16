"""Exercise real turn-taking with generated PCM and stubbed I/O via grade.py."""

import array
import json
import math
import os
import sys
import time
from pathlib import Path
from unittest.mock import Mock

sys.path.insert(0, str(Path.cwd() / "integrations/t3"))
import cantrip_t3_converse as voice

voice.t3.stop_speaking = Mock()
voice.t3.notify = Mock()
status = voice.t3.runtime_dir() / "session-hands-free.json"
quiet = bytes(voice.FRAME_BYTES)
speech = [
    array.array(
        "h", (int(level * math.sin(i / 3)) for i in range(len(quiet) // 2))
    ).tobytes()
    for level in (6000, 3200, 4500, 1800)
] * 8


def scenario(*, headphones=False):
    sent = []
    clock = 0.0
    conv = voice.Conversation(
        {**voice.t3.DEFAULTS, "converse": {"headphones": headphones}},
        "",
        transcribe=lambda *_: "synthetic",
        send=lambda *args: sent.append(args),
        now=lambda: clock,
    )

    def feed(frames, *, playing=False, recording=False):
        nonlocal clock
        conv.speaking = lambda: playing
        conv.recording = lambda: recording
        for frame in frames:
            clock += voice.FRAME_MS / 1000
            conv.feed(frame)

    feed([quiet] * 20)
    return feed, sent


feed, sent = scenario()
feed(speech[:1])
assert voice.t3.user_speaking()
marker = voice.t3.runtime_dir() / "user-speaking"
for age, expected in [(29, True), (31, False), (0, True)]:
    timestamp = time.time() - age
    os.utime(marker, (timestamp, timestamp))
    assert voice.t3.user_speaking() == expected
feed([quiet], playing=True)
if voice.t3.user_speaking():
    raise SystemExit("playback-stalled")
feed(speech + [quiet] * 40, playing=True)
assert not sent

feed, sent = scenario()
feed(speech)
assert voice.t3.user_speaking() and json.loads(status.read_text())["phase"] == "hearing"
feed([quiet], recording=True)
assert (
    not voice.t3.user_speaking()
    and json.loads(status.read_text())["phase"] == "listening"
)
assert not sent

feed, sent = scenario()
feed(speech)
feed(speech + [quiet] * 40, playing=True)
assert len(sent) == 1
voice.t3.stop_speaking.assert_not_called()

feed, sent = scenario(headphones=True)
feed(speech + [quiet] * 40, playing=True)
voice.t3.stop_speaking.assert_called_once()
assert len(sent) == 1
print("pass")
