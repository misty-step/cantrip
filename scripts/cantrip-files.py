#!/usr/bin/env python3
"""Copy selected desktop dictations into a private Cantrip folder in Files."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import tempfile
import uuid
import wave

# Swift JSONEncoder's default Date epoch is 2001-01-01 UTC.
REFERENCE_DATE = 978307200
TAKE = re.compile(r"([0-9]{13})-[0-9]+-[0-9]+")
TEXT_LIMIT = 16 * 1024 * 1024


def regular(path):
    return path.is_file() and not path.is_symlink() and not is_junction(path)


def is_junction(path):
    return bool(getattr(path.lstat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)


def directory(path):
    return path.is_dir() and not path.is_symlink() and not is_junction(path)


def digest(path):
    sha = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(256 * 1024), b""):
            sha.update(block)
    return sha.hexdigest()


def outputs(take):
    """Only named outputs. Use the processing receipt locally to identify the edit."""
    yield "audio.wav", take / "audio.wav"
    raw = take / "raw.txt"
    if regular(raw) and raw.stat().st_size:
        yield "raw-00000001.txt", raw
    mode = None
    receipt = take / "processing.json"
    if regular(receipt) and receipt.stat().st_size <= TEXT_LIMIT:
        payload = json.loads(receipt.read_bytes())
        processing = payload.get("processing") if isinstance(payload, dict) else None
        if isinstance(processing, dict):
            mode = processing.get("profile")
    for name in ["processed", "final"]:
        file = take / (name + ".txt")
        if not regular(file) or not file.stat().st_size:
            continue
        if name == "processed" and mode in ("Clean", "Elevate") and regular(raw) and raw.stat().st_size:
            yield f"{mode.lower()}-00000001-00000001.txt", file
        else:
            # An arbitrary desktop transformation has no equivalent in the iOS picker.
            yield f"desktop-{name}.txt", file


def publish(take, folder):
    match = TAKE.fullmatch(take.name)
    if not match or not directory(take) or not regular(take / "captured"):
        raise ValueError
    audio = take / "audio.wav"
    if not regular(audio):
        raise ValueError
    with wave.open(str(audio), "rb") as reader:
        if (reader.getnchannels(), reader.getsampwidth(), reader.getframerate()) != (1, 2, 16000):
            raise ValueError
        if reader.getnframes() < 1:
            raise ValueError
        reader.setpos(reader.getnframes() - 1)
        if len(reader.readframes(1)) != 2:
            raise ValueError
    sha = digest(audio)
    identifier = uuid.uuid5(uuid.NAMESPACE_URL, f"io.mistystep.cantrip/{take.name}/{sha}")
    target = folder / str(identifier).upper()
    manifest = {"created": int(match[1]) / 1000 - REFERENCE_DATE,
                "bytes": audio.stat().st_size, "sha256": sha}
    target.mkdir(mode=0o700, exist_ok=True)
    if not directory(target):
        raise ValueError
    changed = False
    # Publish recording.json last. Opening with 'xb' never replaces a file on
    # a volume without support for exclusive renames or hard links.
    with tempfile.TemporaryDirectory(dir=folder) as staging:
        marker = Path(staging) / "recording.json"
        marker.write_text(json.dumps(manifest), encoding="utf-8")
        for name, src in [*outputs(take), ("recording.json", marker)]:
            dest = target / name
            if not regular(src):
                raise ValueError
            if name.endswith(".txt"):
                if src.stat().st_size > TEXT_LIMIT:
                    raise ValueError
                src.read_text(encoding="utf-8")
            expected = sha if name == "audio.wav" else digest(src)
            if dest.exists():
                if not regular(dest) or digest(dest) != expected:
                    raise ValueError
                continue
            with src.open("rb") as source, dest.open("xb") as output:
                try:
                    shutil.copyfileobj(source, output)
                    output.flush()
                    os.fsync(output.fileno())
                except OSError:
                    # Keep an interrupted write out of the set of accepted copies.
                    output.close()
                    dest.unlink(missing_ok=True)
                    raise
            if digest(dest) != expected:
                raise ValueError
            changed = True
    return changed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="one desktop take directory or the desktop archive")
    parser.add_argument("folder", type=Path, help="existing private folder selected in iPhone Connections")
    parser.add_argument("--copy", action="store_true", help="write plain WAV and text files, potentially uploaded by your provider")
    args = parser.parse_args()
    os.umask(0o077)
    try:
        source = args.source.resolve(strict=True)
        folder = args.folder.resolve(strict=True)
        if not directory(source) or not directory(folder) or source == folder or source in folder.parents or folder in source.parents:
            parser.error("Select separate existing folders for source and storage.")
        candidates = [source] if TAKE.fullmatch(source.name) else source.iterdir()
        takes = [t for t in candidates if TAKE.fullmatch(t.name) and directory(t)
                 and regular(t / "captured") and regular(t / "audio.wav")]
        if not args.copy:
            print(f"{len(takes)} completed desktop takes. No files copied.")
            print("Use --copy to share recordings and text with the selected folder and its storage provider.")
            return 0
        if not takes:
            parser.error("No completed desktop takes found.")
        destination = folder / "Cantrip"
        destination.mkdir(mode=0o700, exist_ok=True)
        if not directory(destination):
            parser.error("Choose a private storage folder without links.")
    except OSError:
        parser.error("Check the folders and their permissions.")
    changes = errors = 0
    for take in takes:
        try:
            changes += publish(take, destination)
        except (OSError, ValueError, EOFError, wave.Error):
            errors += 1
    print(f"{changes} updated, {len(takes)-changes-errors} unchanged, {errors} incomplete or conflicting.")
    return int(errors > 0)


if __name__ == "__main__":
    raise SystemExit(main())
