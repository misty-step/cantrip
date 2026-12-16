"""One ephemeral Codex turn per candidate, using the local app-server protocol."""

import asyncio
import json
import math
import os
import secrets
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import wave
from pathlib import Path

DISABLED = (
    "apps",
    "plugins",
    "multi_agent",
    "memories",
    "shell_snapshot",
    "hooks",
    "computer_use",
    "browser_use",
    "browser_use_external",
)
PROFILE = "voice_eval"


def broker(directory, work, *, authenticate=True):
    """Isolate agent subprocesses from the broker, sibling trials and operator."""
    directory = Path(directory)
    # Only the broker authenticates. No token contents in this process or the repo.
    if authenticate:
        auth = Path(os.environ.get("CODEX_HOME", Path.home() / ".codex")) / "auth.json"
        if not auth.is_file():
            raise RuntimeError("Log in with Codex before running live trials.")
        (directory / "auth.json").symlink_to(auth)
    git = subprocess.check_output(["xcrun", "-f", "git"], text=True).strip()
    programs = [
        Path(git),
        *(Path(shutil.which(s)).resolve() for s in ("node", "rg", "bash")),
    ]
    py = Path(sys.base_prefix).resolve()
    reads = {*programs, work.parent / "snapshot.git", py}
    bins = [py / "bin", *(p.parent for p in programs)]
    if mktemp := shutil.which("gmktemp"):
        gnu = Path(mktemp).resolve().parents[1] / "libexec/gnubin"
        reads.update([gnu, Path(mktemp).resolve().parent])
        bins.insert(0, gnu)
    paths = ":".join([*map(str, bins), "/usr/bin", "/bin"])
    # Homebrew dylibs resolve via opt symlinks at runtime.
    for program in programs[1:]:
        for line in subprocess.check_output(
            ["otool", "-L", program], text=True
        ).splitlines()[1:]:
            lib = Path(line.split(" (")[0].strip())
            if str(lib).startswith("/opt/homebrew/opt/"):
                reads.update([lib.parents[2], lib.resolve().parent])
    extra = "".join(f'{json.dumps(str(p))} = "read"\n' for p in sorted(reads))
    config = f'''
default_permissions = "{PROFILE}"
approval_policy = "never"
web_search = "disabled"
allow_login_shell = false
[permissions.{PROFILE}.filesystem]
":minimal" = "read"
":project_roots" = "write"
{extra}
[permissions.{PROFILE}.network]
enabled = false
[shell_environment_policy]
inherit = "none"
[shell_environment_policy.set]
PATH = {json.dumps(paths)}
HOME = {json.dumps(str(work))}
TMPDIR = {json.dumps(str(work))}
PYTHONDONTWRITEBYTECODE = "1"
GIT_ALLOW_PROTOCOL = ""
OPENSSL_CONF = "/dev/null"
GIT_OPTIONAL_LOCKS = "0"
GIT_CONFIG_NOSYSTEM = "1"
GIT_CONFIG_GLOBAL = "/dev/null"
GIT_ATTR_NOSYSTEM = "1"
[features]
''' + "".join(f"{s} = false\n" for s in DISABLED)
    (directory / "config.toml").write_text(config)
    return {
        "HOME": str(directory),
        "CODEX_HOME": str(directory),
        "PATH": os.environ["PATH"],
    }


def isolated(command, work, timeout):
    """Grade a reviewed candidate in a fresh credential-free command sandbox."""
    with tempfile.TemporaryDirectory() as tmp:
        work = work.resolve()
        env = broker(tmp, work, authenticate=False)
        return subprocess.run(
            [
                "codex",
                "sandbox",
                "-P",
                PROFILE,
                "-C",
                str(work),
                "--",
                "/usr/bin/env",
                f"XDG_RUNTIME_DIR={work}",
                f"XDG_STATE_HOME={work}",
                *command,
            ],
            cwd=work,
            env=env,
            timeout=timeout,
            check=False,
            capture_output=True,
        )


async def turn(work, model, effort, content, *, probe=False):
    with tempfile.TemporaryDirectory() as tmp:
        env = broker(tmp, work)
        process = await asyncio.create_subprocess_exec(
            "codex",
            "app-server",
            "--stdio",
            env=env,
            start_new_session=True,
            cwd=tmp,
            limit=64 * 1024 * 1024,
            stdin=asyncio.subprocess.PIPE,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.DEVNULL,
        )

        def send(**fields):
            process.stdin.write(json.dumps(fields).encode() + b"\n")

        async def receive():
            line = await process.stdout.readline()
            if not line:
                raise RuntimeError("app-server disconnected")
            obj = json.loads(line)
            if "id" in obj and "method" in obj:
                raise RuntimeError("unexpected request from app-server")
            return obj

        async def call(key, method, **params):
            send(id=key, method=method, params=params)
            while True:
                reply = await receive()
                if reply.get("id") == key:
                    if "error" in reply:
                        raise RuntimeError(
                            f"{method} failed ({reply['error']['code']})"
                        )
                    return reply["result"]

        try:
            await call(
                1,
                "initialize",
                clientInfo={"name": "cantrip_eval", "version": "1"},
                capabilities={"experimentalApi": True},
            )
            send(method="initialized")
            if (await call(2, "mcpServerStatus/list"))["data"]:
                raise RuntimeError("Unexpected MCP server")
            cursor = None
            while True:
                page = await call(3, "model/list", includeHidden=True, cursor=cursor)
                if any(
                    m["model"] == model and "audio" in m["inputModalities"]
                    for m in page["data"]
                ):
                    break
                cursor = page.get("nextCursor")
                if not cursor:
                    raise RuntimeError("Selected model/client does not advertise audio")
            opts = {"environments": []} if probe else {}
            info = await call(
                4,
                "thread/start",
                model=model,
                allowProviderModelFallback=False,
                cwd=str(work),
                runtimeWorkspaceRoots=[str(work)],
                approvalPolicy="never",
                permissions=PROFILE,
                ephemeral=True,
                developerInstructions="Use no tools. Answer only with a digit."
                if probe
                else "Implement the user's request in this checkout. Work offline. Do not publish, commit, launch a GUI, or use outside files. Leave the changes in the working tree for review.",
                **opts,
            )
            if (
                info["model"] != model
                or (info.get("activePermissionProfile") or {}).get("id") != PROFILE
                or info["sandbox"].get("networkAccess", True)
                or info["runtimeWorkspaceRoots"] != ([] if probe else [str(work)])
                or info["approvalPolicy"] != "never"
                or any(
                    not Path(p).resolve().is_relative_to(work)
                    for p in info["instructionSources"]
                )
            ):
                raise RuntimeError(
                    "Unexpected model, permissions or instruction source"
                )
            await call(
                5,
                "turn/start",
                threadId=info["thread"]["id"],
                input=content,
                effort=effort,
            )
            answer = ""
            tokens = None
            while True:
                obj = await receive()
                p = obj.get("params", {})
                match obj.get("method"):
                    case "item/completed":
                        item = p["item"]
                        if item["type"] == "agentMessage":
                            answer = item["text"]
                    case "thread/tokenUsage/updated":
                        tokens = p["tokenUsage"]["total"]
                    case "turn/completed":
                        if p["turn"]["status"] != "completed":
                            raise RuntimeError("incomplete turn")
                        return answer, tokens
        finally:
            # Reap descendants too. A timed-out worker must not keep editing.
            try:
                os.killpg(process.pid, signal.SIGTERM)
                await asyncio.wait_for(process.wait(), 5)
            except (ProcessLookupError, TimeoutError):
                pass
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            await asyncio.wait_for(process.wait(), 5)


def text_input(text):
    return {"type": "text", "text": text, "text_elements": []}


def audio_input(path):
    return {"type": "localAudio", "path": str(path.resolve())}


async def preflight(model, effort):
    # Use identical instructions and filenames. No text or file path reveals the count.
    for count in secrets.SystemRandom().sample([1, 3], 2):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp).resolve() / "empty"
            work.mkdir()
            wav = work.parent / "probe.wav"
            tone = b"".join(
                struct.pack("<h", int(9000 * math.sin(2 * math.pi * 660 * i / 16000)))
                for i in range(4800)
            )
            with wave.open(str(wav), "wb") as w:
                w.setparams((1, 2, 16000, 0, "NONE", ""))
                active = secrets.SystemRandom().sample(range(3), count)
                frames = [
                    (tone if i in active else bytes(len(tone))) + bytes(14000)
                    for i in range(3)
                ]
                w.writeframes(bytes(16000) + b"".join(frames))
            inputs = [
                audio_input(wav),
                text_input("How many distinct beeps? Reply with a digit only."),
            ]
            got, _ = await asyncio.wait_for(
                turn(work, model, effort, inputs, probe=True), 90
            )
            if got.strip() != str(count):
                raise RuntimeError("Native audio probe failed. No trial started.")
