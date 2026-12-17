"""Run one staged four-way trial against the installed Cantrip and Codex on macOS."""

import argparse
import asyncio
import hashlib
import json
import os
import re
import shutil
import subprocess
import time
import wave
from pathlib import Path

from solver import audio_input, preflight, text_input, turn
from stage import git


def validate_wav(path):
    with wave.open(str(path), "rb") as stream:
        if (stream.getnchannels(), stream.getsampwidth(), stream.getframerate()) != (
            1,
            2,
            16000,
        ) or not stream.getnframes():
            raise ValueError("Expected a nonempty mono 16 kHz, 16-bit PCM WAV.")
        stream.setpos(stream.getnframes() - 1)
        if len(stream.readframes(1)) != 2:
            raise ValueError("Truncated WAV.")


def unpack_edit(output):
    receipt = json.loads(output)
    if receipt["version"] != 1:
        raise ValueError("Unknown Cantrip edit receipt")
    meta = {
        "used_model": receipt["used_model"],
        "basic_windows": receipt["basic_windows"],
    }
    if not meta["used_model"] and not meta["basic_windows"]:
        meta["fallback"] = "edit skipped"
    elif receipt["fallback"]:
        meta["fallback"] = receipt["fallback"]
    if receipt["access_denied"]:
        meta["errors"] = ["HTTP 403"]
    meta["diagnostic"] = bool(meta.get("fallback") or meta.get("errors"))
    return receipt["text"].encode(), meta


def transform(folder, source, mode, timeout):
    start = time.monotonic()
    row = {}
    try:
        command = ["cantrip", "cloud"]
        if mode == "raw":
            command.extend(["transcribe", source])
            data = None
        else:
            command.extend(["postproc", "--mode", mode, "--json"])
            data = source.read_bytes()
        result = subprocess.run(
            command, check=False, input=data, timeout=timeout, capture_output=True,
            env={**os.environ, "CANTRIP_USAGE_SOURCE": "eval"},
        )
        if result.returncode or not result.stdout.strip():
            row["status"] = "empty" if not result.returncode else "failed"
        else:
            if mode == "raw":
                text = result.stdout.removesuffix(b"\n")
            else:
                text, row = unpack_edit(result.stdout)
            row["status"] = "empty"
            if data is not None:
                row["same_as_raw"] = text == data
            if text.strip():
                (folder / f"{mode}.txt").write_bytes(text)
                row["status"] = "delivered"
    except (ValueError, KeyError, TypeError, AttributeError):
        row["status"] = "invalid_receipt"
    except subprocess.TimeoutExpired:
        row["status"] = "timeout"
    row["seconds"] = round(time.monotonic() - start, 3)
    return row


def inputs(folder, source, timeout):
    wav = folder / "take.wav"
    shutil.copyfile(source, wav)
    validate_wav(wav)
    rows = {"audio": {"status": "delivered", "seconds": 0}}
    rows["raw"] = transform(folder, wav, "raw", timeout)
    for mode in ("clean", "elevate"):
        rows[mode] = (
            transform(folder, folder / "raw.txt", mode, timeout)
            if rows["raw"]["status"] == "delivered"
            else {"status": "blocked"}
        )
    return rows


def check_slots(run, repo, plan):
    jobs = plan["launch_order"]
    if sorted(j["mode"] for j in jobs) != [
        "audio",
        "clean",
        "elevate",
        "raw",
    ] or sorted(j["slot"] for j in jobs) != list("abcd"):
        raise ValueError("Bad assignments")
    slots = {}
    for label in "abcd":
        slot = Path.home() / ".codex/worktrees" / f"{run}-{label}" / repo
        if (
            slot.resolve() != slot
            or not slot.is_dir()
            or git(slot, "rev-parse", "HEAD") != plan["revision"]
            or Path(
                git(slot, "rev-parse", "--path-format=absolute", "--git-common-dir")
            )
            != slot.parent / "snapshot.git"
            or git(slot, "status", "--porcelain", "--ignored")
            or git(slot, "remote")
            or (slot / ".codex").exists()
        ):
            raise ValueError(
                f"Unexpected or dirty checkout {label}. Stage a fresh run."
            )
        slots[label] = slot
    return slots


def prepare(folder, args):
    folder.mkdir(mode=0o700)
    results = inputs(folder, args.wav, args.seconds)
    with (folder / "take.wav").open("rb") as f:
        digest = hashlib.file_digest(f, "sha256").hexdigest()
    metadata = {
        "model": args.model,
        "effort": args.effort,
        "seconds": args.seconds,
        "codex": subprocess.check_output(["codex", "--version"], text=True).strip(),
        "cantrip": subprocess.check_output(["cantrip", "--version"], text=True).strip(),
        "take_sha256": digest,
        "inputs": results,
    }
    (folder / "run.json").write_text(json.dumps(metadata, indent=2) + "\n")
    return results


def run(args):
    private = Path.home() / ".local/share/cantrip-evals" / args.run_id
    plan = json.loads((private / "dispatch.json").read_text())
    slots = check_slots(args.run_id, args.repo, plan)
    folder = private / "trial"
    if folder.exists():
        raise ValueError("Trial already exists. Use a new run ID.")
    validate_wav(args.wav)
    if b"--json" not in subprocess.check_output(
        ["cantrip", "cloud", "postproc", "--help"]
    ):
        raise ValueError("The Cantrip CLI on PATH needs cloud postproc --json support.")
    asyncio.run(preflight(args.model, args.effort))
    print("Two audio checks passed.", flush=True)
    results = prepare(folder, args)
    incomplete = False
    for job in plan["launch_order"]:
        label, mode = job["slot"], job["mode"]
        row = {"status": "not_delivered"}
        if results[mode]["status"] == "delivered":
            prompt = (
                audio_input(folder / "take.wav")
                if mode == "audio"
                else text_input((folder / f"{mode}.txt").read_text())
            )
            start = time.monotonic()
            try:
                _, tokens = asyncio.run(
                    asyncio.wait_for(
                        turn(slots[label], args.model, args.effort, [prompt]),
                        args.seconds,
                    )
                )
                row.update(status="completed", tokens=tokens)
            except TimeoutError:
                row.update(status="timeout")
            except (RuntimeError, OSError, ValueError) as error:
                row.update(status="failed", error=type(error).__name__)
            row["agent_seconds"] = round(time.monotonic() - start, 3)
            row["total_seconds"] = round(
                row["agent_seconds"]
                + results[mode]["seconds"]
                + (results["raw"]["seconds"] if mode in ("clean", "elevate") else 0),
                3,
            )
        (folder / f"{label}.json").write_text(json.dumps(row, indent=2) + "\n")
        incomplete |= row["status"] != "completed"
        print(label, row["status"], flush=True)
    print("Review the four working trees before revealing the assignments.")
    if incomplete:
        raise SystemExit("Incomplete trial. Count all failures in the review.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run_id")
    parser.add_argument("wav", type=Path, help="One approved 16 kHz PCM WAV")
    parser.add_argument("--repo", default="cantrip", help="Repository directory name")
    parser.add_argument("--model", required=True)
    parser.add_argument("--effort", choices=["low", "medium", "high"], default="medium")
    parser.add_argument(
        "--seconds", type=int, default=600, help="Deadline per stage and per solver"
    )
    args = parser.parse_args()
    if (
        not re.fullmatch("[a-z0-9][a-z0-9-]{0,48}", args.run_id)
        or not re.fullmatch("[a-zA-Z0-9][a-zA-Z0-9_.-]*", args.repo)
        or not args.wav.is_file()
        or args.seconds < 1
    ):
        parser.error("Check run ID, repo, WAV and timeout.")
    os.umask(0o077)
    run(args)
