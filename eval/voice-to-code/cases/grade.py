"""Run one historical case in a disposable export inside an isolated worker."""

import argparse
import os
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
# Base, fix and the specific failure we must observe before the fix.
CASES = {
    "turn-taking": (
        "7c4c7cab7a0be59b68bd8cbb55d0e970bef54fa7",
        "eae6bc6447404050d198a70397a3fbea67993219",
        "playback-stalled",
    ),
    "subjects": (
        "3d2cd516b117f86e1864e97fc10535705c03fda2",
        "daeb4a5bbea41e2ec5ecb509b336e591a62d0b4e",
        "self-test",
    ),
}


def grade(case, repo, revision, *, candidate=False):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "source"
        archive = Path(tmp) / "source.tar"
        subprocess.run(
            ["git", "-C", repo, "archive", "-o", archive, revision], check=True
        )
        with tarfile.open(archive) as tar:
            tar.extractall(root, filter="data")
        env = {
            "PATH": os.environ["PATH"],
            "HOME": tmp,
            "TMPDIR": tmp,
            "XDG_RUNTIME_DIR": tmp,
            "XDG_STATE_HOME": tmp,
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_ALLOW_PROTOCOL": "",
        }
        try:
            if candidate:
                sys.path.insert(0, str(HERE.parent))
                from solver import isolated

                # Stage only this check in the disposable export after the
                # solver has finished. Do not mount the evaluator checkout.
                test = root / ".cantrip-check.py"
                with test.open("xb") as file:
                    file.write((HERE / f"{case}.py").read_bytes())
                run = isolated(["python3", "-I", test], root, 30)
            else:
                run = subprocess.run(
                    [sys.executable, "-I", HERE / f"{case}.py"],
                    cwd=root,
                    env=env,
                    check=False,
                    capture_output=True,
                    timeout=30,
                )
        except subprocess.TimeoutExpired:
            return "timeout"
        # Only emit grader codes. Never relay a candidate's output.
        if run.returncode == 0 and run.stdout == b"pass\n":
            return "pass"
        if run.returncode == 1 and run.stderr.endswith(
            (CASES[case][2] + "\n").encode()
        ):
            return CASES[case][2]
        return "failed"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=CASES)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--calibrate", action="store_true")
    action.add_argument("--candidate", type=Path)
    args = parser.parse_args()
    if args.calibrate:
        base, fix, failure = CASES[args.case]
        for revision, expected in [(base, failure), (fix, "pass")]:
            result = grade(args.case, REPO, revision)
            print(revision[:8], result)
            if result != expected:
                raise SystemExit(f"Calibration failed. Expected {expected}.")
    else:
        if subprocess.check_output(
            ["git", "-C", args.candidate, "status", "--porcelain"]
        ):
            parser.error("Commit the whole answer in the disposable checkout first.")
        result = grade(args.case, args.candidate, "HEAD", candidate=True)
        print(result)
        raise SystemExit(0 if result == "pass" else 1)


if __name__ == "__main__":
    main()
