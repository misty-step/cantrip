"""Activate the verified local macOS build and keep the previous app for rollback."""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import plistlib
import signal
import subprocess
import tempfile
import time


APP = Path("/Applications/Cantrip.app")
SOURCE = Path(__file__).resolve().parents[1] / "target/app/Cantrip.app"
CLI = Path.home() / ".local/bin/cantrip"
BACKUPS = Path.home() / "Library/Application Support/Cantrip Backups"


def verify(bundle, *, upgrade=False):
    with (bundle / "Contents/Info.plist").open("rb") as stream:
        info = plistlib.load(stream)
    name = info["CFBundleExecutable"]
    if info["CFBundleIdentifier"] != "io.mistystep.cantrip" or name not in (
        ("Cantrip", "hex") if upgrade else ("Cantrip",)
    ):
        raise SystemExit(f"Unexpected app identity at {bundle}")
    subprocess.run(["/usr/bin/codesign", "--verify", "--deep", "--strict", bundle], check=True)
    detail = subprocess.run(["/usr/bin/codesign", "-dv", bundle], check=True,
                            capture_output=True, text=True).stderr
    team = next(line for line in detail.splitlines() if line.startswith("TeamIdentifier="))
    return bundle / "Contents/MacOS" / name, team


def running(executable):
    rows = subprocess.check_output(["/bin/ps", "-axo", "pid=,comm="], text=True)
    return [int(pid) for pid, name in (row.split(maxsplit=1) for row in rows.splitlines())
            if name == str(executable)]


def idle(report, pid):
    return (report["pid"] == pid
            and report["listener"]["status"] in {"Enabled", "Sleeping", "Disabled",
                                                "Stopped", "Model required", "Waiting for setup"}
            and report["meeting"]["state"] == "idle"
            and report["capture"]["state"] == "idle"
            and report["capture"]["pending_jobs"] == 0)


def stop_if_idle(executable):
    pids = running(executable)
    if not pids:
        return False
    if len(pids) != 1:
        raise SystemExit("Multiple Cantrip processes are active. Finish any work and quit Cantrip.")
    pid = pids[0]
    for pause in (0, 0.5):
        time.sleep(pause)
        report = json.loads(subprocess.check_output([executable, "status", "--json"], timeout=8))
        if not idle(report, pid) or running(executable) != pids:
            raise SystemExit("Cantrip is busy. Finish the current work before upgrading.")
    os.kill(pid, signal.SIGTERM)
    for _ in range(100):
        if not running(executable):
            return True
        time.sleep(0.1)
    raise SystemExit("Cantrip did not quit. The existing app is still installed.")


def activate(no_open):
    if APP.is_symlink() or SOURCE.is_symlink():
        raise SystemExit("Refusing to replace or stage a symlinked application.")
    old, team = verify(APP, upgrade=True) if APP.exists() else (None, None)
    CLI.parent.mkdir(parents=True, exist_ok=True)
    if (CLI.exists() or CLI.is_symlink()) and (
        not CLI.is_symlink() or os.readlink(CLI) not in {
            str(APP / "Contents/MacOS/hex"), str(APP / "Contents/MacOS/Cantrip")}
    ):
        raise SystemExit(f"Refusing to overwrite an unrelated command at {CLI}")
    previous_link = os.readlink(CLI) if CLI.is_symlink() else None
    with tempfile.TemporaryDirectory(prefix=".cantrip-", dir=APP.parent) as stage:
        staged = Path(stage) / APP.name
        subprocess.run(["/usr/bin/ditto", SOURCE, staged], check=True)
        _, new_team = verify(staged)
        if team and team != "TeamIdentifier=not set" and team != new_team:
            raise SystemExit("The new signing team differs from the installed Cantrip.")
        backup = None
        if old:
            BACKUPS.mkdir(mode=0o700, parents=True, exist_ok=True)
            backup = BACKUPS / datetime.now().strftime("Cantrip-%Y%m%d-%H%M%S.app.previous")
            if backup.exists() or backup.is_symlink() or BACKUPS.stat().st_dev != APP.stat().st_dev:
                raise SystemExit("A safe rollback path is unavailable.")
        stopped = old and stop_if_idle(old)
        moved = installed = False
        try:
            if backup:
                APP.rename(backup)
                moved = True
            staged.rename(APP)
            installed = True
            if CLI.is_symlink():
                CLI.unlink()
            CLI.symlink_to(APP / "Contents/MacOS/Cantrip")
            if not no_open:
                subprocess.run(["/usr/bin/open", APP], check=True)
        except BaseException:
            if installed:
                APP.rename(staged)
            if moved:
                backup.rename(APP)
            if CLI.is_symlink():
                CLI.unlink()
            if previous_link:
                CLI.symlink_to(previous_link)
            if stopped:
                subprocess.run(["/usr/bin/open", APP], check=True)
            raise
        if backup:
            print(f"Previous app saved at {backup}")
        print(APP)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--no-open", action="store_true")
    activate(parser.parse_args().no_open)
