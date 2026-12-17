"""Reveal reviewed trials together. Supply one private directory per distinct task."""

import argparse
import csv
import json
from math import comb
from pathlib import Path
from statistics import median

MODES = ("clean", "audio", "raw", "elevate")


def read_case(directory):
    with (directory / "review.csv").open(newline="") as f:
        rows = list(csv.DictReader(f))
    jobs = json.loads((directory / "dispatch.json").read_text())["launch_order"]
    if (
        sorted(r["slot"] for r in rows) != list("abcd")
        or sorted(j["slot"] for j in jobs) != list("abcd")
        or sorted(j["mode"] for j in jobs) != sorted(MODES)
    ):
        raise ValueError("Each case needs four unique slots and four unique modes.")
    trial = directory / "trial"
    accepted = {}
    for row in rows:
        votes = [row[k] for k in ("behavior_ok", "scope_ok", "accept_as_is")]
        if not all(v in ("0", "1") for v in votes):
            raise ValueError("Review incomplete. Enter 1 or 0 for every verdict.")
        passed = all(v == "1" for v in votes)
        if trial.exists():
            receipt = json.loads((trial / (row["slot"] + ".json")).read_text())
            if receipt["status"] != "completed" and passed:
                raise ValueError("Incomplete runs count as failures.")
        if not passed and not (row.get("reason_code") or "").strip():
            raise ValueError("Supply a reason code for every failure.")
        accepted[row["slot"]] = passed
    return {j["mode"]: accepted[j["slot"]] for j in jobs}


def timings(directories):
    samples = {m: [] for m in MODES}
    for directory in directories:
        trial = directory / "trial"
        if not trial.exists():
            continue
        inputs = json.loads((trial / "run.json").read_text())["inputs"]
        for job in json.loads((directory / "dispatch.json").read_text())[
            "launch_order"
        ]:
            receipt = json.loads((trial / (job["slot"] + ".json")).read_text())
            mode = job["mode"]
            samples[mode].append((receipt, inputs[mode]))
    for mode, rows in samples.items():
        if rows:
            times = [r["total_seconds"] for r, _ in rows if r["status"] == "completed"]
            elapsed = f"{median(times):.1f}s" if times else "—"
            diagnostics = sum(bool(i.get("diagnostic")) for _, i in rows)
            identical = sum(i.get("same_as_raw", False) for _, i in rows)
            routes = sorted({i["fallback"] for _, i in rows if "fallback" in i})
            errors = sorted({err for _, i in rows for err in i.get("errors", [])})
            if identical:
                routes.append(f"{identical} identical to Raw")
            print(
                f"{mode:8} median {elapsed}   {len(times)}/{len(rows)} completed   {diagnostics} diagnostics",
                ", ".join(routes + errors),
            )


def report(cases):
    print(f"Tasks {len(cases)}. Wins and losses relative to Clean.")
    for mode in MODES:
        wins = sum(c[mode] and not c["clean"] for c in cases)
        losses = sum(c["clean"] and not c[mode] for c in cases)
        success = sum(c[mode] for c in cases)
        print(f"{mode:8} {success}/{len(cases)} accepted", end="")
        if mode != "clean":
            print(
                f"   {wins} wins   {losses} losses   {len(cases) - wins - losses} ties"
                f"   {100 * (wins - losses) / len(cases):+.1f} pp",
                end="",
            )
        print()
        if mode == "audio":
            n = wins + losses
            tail = sum(comb(n, k) for k in range(min(wins, losses) + 1))
            p = min(1, 2 * tail / 2**n)
            print(f"         Audio vs Clean, exact paired two-sided p = {p:.4g}")
    print(f"Every mode failed on {sum(not any(c.values()) for c in cases)} tasks.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", type=Path, nargs="+")
    args = parser.parse_args()
    if len({p.resolve() for p in args.cases}) != len(args.cases):
        parser.error("Use each task once.")
    try:
        report([read_case(d) for d in args.cases])
        timings(args.cases)
    except (KeyError, OSError, ValueError) as error:
        parser.error(str(error))
