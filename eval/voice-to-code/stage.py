"""Prepare four independent worktrees. Takes and agents stay outside this tool."""

import argparse
import csv
import json
import os
import re
import secrets
import subprocess
from pathlib import Path


def git(folder, *args):
    return subprocess.check_output(
        ["git", "-c", "core.hooksPath=/dev/null", "-C", folder, *args], text=True
    ).strip()


def stage(repo, revision, name):
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,48}", name):
        raise SystemExit(
            "Use a new short lowercase run ID with letters, digits and hyphens."
        )
    root = Path(git(repo, "rev-parse", "--show-toplevel"))
    commit = git(
        root, "rev-parse", "--verify", "--end-of-options", revision + "^{commit}"
    )
    private = Path.home() / ".local/share/cantrip-evals" / name
    slots = {
        label: Path.home() / ".codex/worktrees" / f"{name}-{label}" / root.name
        for label in "abcd"
    }
    if private.exists() or any(p.parent.exists() for p in slots.values()):
        raise SystemExit(
            "Run already exists. Pick a fresh ID. No worktrees were changed."
        )

    private.mkdir(parents=True, mode=0o700)
    for path in slots.values():
        path.parent.mkdir(parents=True, mode=0o700)
        # A linked checkout of the live project could read later fixes, other
        # candidates' commits, refs and reflogs. Each slot gets its own store.
        store = path.parent / "snapshot.git"
        git(path.parent, "init", "--bare", "--quiet", store)
        git(
            store,
            "fetch",
            "--quiet",
            "--no-tags",
            "--depth=1",
            "--no-write-fetch-head",
            root.as_uri(),
            commit,
        )
        git(store, "worktree", "add", "--quiet", "--detach", path, commit)
        if (
            git(path, "rev-parse", "HEAD") != commit
            or git(path, "rev-list", "--count", "HEAD") != "1"
            or git(path, "remote")
            or git(path, "status", "--porcelain")
        ):
            raise SystemExit(f"Snapshot check failed for {path}")

    rng = secrets.SystemRandom()
    modes = ["audio", "raw", "clean", "elevate"]
    rng.shuffle(modes)
    jobs = [{"slot": s, "mode": m} for s, m in zip(slots, modes)]
    rng.shuffle(jobs)
    plan = {"revision": commit, "launch_order": jobs}
    (private / "dispatch.json").write_text(json.dumps(plan, indent=2) + "\n")
    order = list(slots)
    rng.shuffle(order)
    with (private / "review.csv").open("x", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(
            ["slot", "behavior_ok", "scope_ok", "accept_as_is", "reason_code"]
        )
        writer.writerows([s, "", "", "", ""] for s in order)
    print(f"Snapshot {commit}")
    for label, path in slots.items():
        print(f"{label}  {path}")
    print(f"Private dispatch key and blank review sheet in {private}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", type=Path)
    parser.add_argument("revision")
    parser.add_argument("run_id")
    os.umask(0o077)
    args = parser.parse_args()
    stage(args.repo, args.revision, args.run_id)
