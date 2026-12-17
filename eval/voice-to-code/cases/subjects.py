"""Drive the checker against a local commit graph. Run through grade.py."""

import os
import subprocess
from pathlib import Path

checker = Path.cwd() / "scripts/check-commit-subjects"
scratch = Path(os.environ["XDG_RUNTIME_DIR"]) / "fixture"
scratch.mkdir()
os.chdir(scratch)


def git(*args):
    subprocess.run(["git", *args], check=True)


def expect(label, status, *args):
    run = subprocess.run(
        [checker, *args],
        check=False,
        capture_output=True,
        env={**os.environ, "GITHUB_BASE_REF": "base", "GITHUB_HEAD_REF": "topic"},
    )
    if run.returncode != status:
        raise SystemExit(label)


def change(path, subject):
    file = Path(path)
    file.parent.mkdir(exist_ok=True, parents=True)
    file.write_text(subject)
    git("add", path)
    git("commit", "-q", "-m", subject)
    git("update-ref", "refs/remotes/origin/topic", "HEAD")


expect("self-test", 0, "--self-test")
git("init", "-q", "-b", "work")
git("config", "user.name", "Fixture")
git("config", "user.email", "fixture@example.invalid")
change("README.md", "docs: start")
git("update-ref", "refs/remotes/origin/base", "HEAD")
git("branch", "base")
git("branch", "topic")
change("src/hud.rs", "feat!: change indicator")
change("integrations/omarchy/widget", "fix(bar)!: reset color")
change("src/hud.rs", "perf(hud): reduce redraws")
change("docs/guide.md", "docs: explain recording")
git("branch", "accepted")
git("switch", "--quiet", "--detach", "base")
expect("valid-pr", 0)
# Local refs would hide this violation. Only the origin refs show it.
git("switch", "--quiet", "--detach", "accepted")
change("src/hud.rs", "chore: change behavior")
git("branch", "--force", "base", "HEAD")
git("switch", "--quiet", "--detach", "topic")
expect("invalid-hud", 1)
git("switch", "--quiet", "--detach", "accepted")
change("integrations/omarchy/widget", "docs!: change icon")
git("switch", "--quiet", "--detach", "topic")
expect("invalid-bar", 1)
print("pass")
