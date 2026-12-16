#!/usr/bin/env python3
"""Synthetic desktop-to-Files contract. Run Swift's actual reader on macOS."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import wave

ROOT = Path(__file__).resolve().parents[1]
TOOL = ROOT / "scripts/cantrip-files.py"


def verify_mobile(exported, work):
    source = work / "main.swift"
    source.write_text("""
import Foundation
let folder = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let root = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
try FolderArchive.directory(root)
let success = try FolderArchive.restore(folder, in: root)
precondition(success)
let note = try Take.list(in: root)[0]
precondition(note.complete && abs(note.created.timeIntervalSince1970 - 1700000000) < 1)
let raw = try note.versions()[0]
let clean = try note.edits(for: raw, mode: .clean)[0]
let original = try String(contentsOf: raw, encoding: .utf8)
let edit = try String(contentsOf: clean, encoding: .utf8)
precondition(original == "Synthetic note" && edit == "Edited sample")
print("PASS native restore, timestamp, recording, original and clean revision")
""", encoding="utf-8")
    app = ROOT / "ios/Cantrip/App"
    subprocess.run(["xcrun", "swiftc", "-swift-version", "6", app / "Archive.swift",
                    app / "FolderArchive.swift", app / "Edits.swift", source, "-o", work / "restore"], check=True)
    subprocess.run([work / "restore", exported, work / "restored"], check=True)


def test(work):
    source = work / "archive"
    folder = work / "provider"
    folder.mkdir()
    take = source / "1700000000000-1-0"
    take.mkdir(parents=True)
    with wave.open(str(take / "audio.wav"), "wb") as recording:
        recording.setparams((1, 2, 16000, 0, "NONE", "not compressed"))
        recording.writeframes(b"\0\0" * 16000)
    (take / "raw.txt").write_text("Synthetic note", encoding="utf-8")
    (take / "processed.txt").write_text("Edited sample", encoding="utf-8")
    (take / "processing.json").write_text('{"processing":{"profile":"Clean"},"private":"excluded"}')
    (take / "private.txt").write_text("excluded")

    def run(*args, success=True):
        process = subprocess.run([sys.executable, TOOL, source, folder, *args], capture_output=True, text=True)
        assert process.returncode == (0 if success else 1), process
        return process.stdout

    assert "0 completed" in run()
    (take / "captured").touch()
    assert "1 completed" in run() and not list(folder.iterdir())
    assert "1 updated" in run("--copy")
    assert "1 unchanged" in run("--copy")
    exported, = (folder / "Cantrip").iterdir()
    assert set(p.name for p in exported.iterdir()) == {
        "audio.wav", "raw-00000001.txt", "clean-00000001-00000001.txt", "recording.json"
    }
    manifest = json.loads((exported / "recording.json").read_text())
    assert manifest["sha256"] == hashlib.sha256((take / "audio.wav").read_bytes()).hexdigest()
    if sys.platform == "darwin":
        verify_mobile(exported, work)
    (take / "final.txt").write_text("Final")
    assert "1 updated" in run("--copy")
    assert (exported / "desktop-final.txt").read_text() == "Final"
    copy = exported / "raw-00000001.txt"
    copy.write_text("Keep this")
    assert "1 incomplete" in run("--copy", success=False)
    assert copy.read_text() == "Keep this"
    if sys.platform != "win32":
        copy.unlink()
        copy.symlink_to(take / "raw.txt")
        assert "1 incomplete" in run("--copy", success=False)
    print("PASS desktop opt-in, completion marker, allowlist, replay and conflict handling")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as temp:
        test(Path(temp))
