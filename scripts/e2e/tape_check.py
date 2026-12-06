#!/usr/bin/env python3
"""Real-binary check of the write-ahead tape and fail-loud guards on an X11
session (intent/write-ahead-audio-tape.md, intent/fail-loud-guards.md).

argv: BINARY OUTDIR. Needs DISPLAY, a session D-Bus with a Secret Service,
PipeWire (pipewire-pulse) and AT-SPI (tier-1 insertion into the receiver).
Creates a virtual "Cantrip Test Mic" (pw-loopback fed through a sink), a
loopback OpenRouter stub, a GTK receiver, and a dummy key in the Secret
Service's session collection (removed at the end). Cantrip runs with an
isolated XDG_DATA_HOME / XDG_CONFIG_HOME. The real shortcut is pressed with
XTEST (xdotool); popover controls are clicked with the pointer at their laid
out positions (288 px popover, top-right). HUD state is read from the pill's
pixels (crimson = alarm) and from the take sidecars on disk.

Steps: healthy take inserted and kept on the tape; Dead-Mic Alarm on a silent
input, cleared by speech, then Escape keeps the tape; transcription HTTP 500
gives the persistent crimson Loud-Error banner; the recovery row opens the take
list (banner acknowledged), Re-Transcribe copies, Delete… confirms and
removes; SIGKILL mid-take leaves an Interrupted take that `cantrip takes
retranscribe` recovers from the original WAV. Prints a JSON report.
"""
import json, os, signal, subprocess, sys, time
import faulthandler
faulthandler.register(signal.SIGUSR1)

import gi

gi.require_version("Secret", "1")
from gi.repository import Secret  # noqa: E402

binary, outdir = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
os.makedirs(outdir, exist_ok=True)
E2E = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(E2E))
SPEECH = os.path.join(ROOT, "samples", "jfk.wav")
work = f"/tmp/cantrip-tape-check-{os.getpid()}"
os.makedirs(work)
PORT = "18081"
env = dict(
    os.environ,
    XDG_DATA_HOME=f"{work}/data",
    XDG_CONFIG_HOME=f"{work}/config",
    CANTRIP_OPENROUTER_BASE=f"http://127.0.0.1:{PORT}/api/v1",
    PULSE_SERVER=f"unix:{os.environ['XDG_RUNTIME_DIR']}/pulse/native",
)
TAKES = f"{work}/data/cantrip/takes"
caption_dir = f"{work}/counter"
os.makedirs(caption_dir)
stub_log = f"{outdir}/tape-stub.jsonl"
open(stub_log, "w").close()
recv_log = f"{outdir}/tape-receiver.log"
open(recv_log, "w").close()
procs = []
res = {"steps": {}}
t_start = time.monotonic()


def sh(*a, timeout=20):
    return subprocess.run(a, capture_output=True, text=True, env=env, timeout=timeout).stdout


def caption(text):
    with open(f"{caption_dir}/caption", "w") as f:
        f.write(text)
    print(f"[{time.monotonic() - t_start:6.1f}s] {text}", flush=True)


def shot(name):
    subprocess.run(["import", "-display", env["DISPLAY"], "-window", "root", f"{outdir}/{name}.png"], env=env)


def takes():
    out = []
    if os.path.isdir(TAKES):
        for n in sorted(os.listdir(TAKES)):
            if n.endswith(".json"):
                with open(f"{TAKES}/{n}") as f:
                    t = json.load(f)
                wav = f"{TAKES}/{t['id']}.wav"
                t["wav_bytes"] = os.path.getsize(wav) if os.path.exists(wav) else None
                t["wav_mode"] = oct(os.stat(wav).st_mode & 0o777) if os.path.exists(wav) else None
                t["chunks"] = len(t.get("chunks", []))
                out.append(t)
    return out


def take_summary():
    return [{k: t[k] for k in ("id", "state", "duration_ms", "incident", "delivered", "wav_bytes", "wav_mode", "chunks", "microphone")} for t in takes()]


def stub(scenario):
    for p in [p for p in procs if getattr(p, "is_stub", False)]:
        p.terminate()
        p.wait(5)
        procs.remove(p)
    p = subprocess.Popen(["python3", "-I", f"{E2E}/openrouter_stub.py", PORT, scenario, stub_log], env=env)
    p.is_stub = True
    procs.append(p)
    time.sleep(0.6)


def play(seconds=None):
    """Speak into the virtual mic (the JFK sample, optionally cut short)."""
    cmd = ["pw-play", "--target", "cantrip_test_mic_in", SPEECH]
    p = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if seconds:
        time.sleep(seconds)
        p.terminate()
        p.wait(5)
    return p


# ── HUD pixels and popover clicks ──
def hud_geometry():
    w = sh("xdotool", "search", "--name", "^Cantrip HUD$").split()
    if not w:
        return None
    g = sh("xdotool", "getwindowgeometry", w[0])
    x, y = (int(v) for v in g.split("Position: ")[1].split(" ")[0].split(","))
    width, height = (int(v) for v in g.split("Geometry: ")[1].split()[0].split("x"))
    return x, y, width, height


def hud_state():
    """'hidden', 'alarm' (crimson pill) or 'shown'."""
    g = hud_geometry()
    if not g or g[0] < -1000:
        return "hidden"
    x, y, w, h = g
    px = sh("import", "-window", "root", "-crop", f"1x1+{x + w // 2}+{y + h // 2 - 7}", "txt:-")
    try:
        rgb = px.split("srgb(")[1].split(")")[0].split(",")[:3]
        r, gg, b = (int(float(v.strip().rstrip("%"))) for v in rgb)
    except (IndexError, ValueError):
        return "shown"
    return "alarm" if r > 150 and gg < 90 and b < 90 else "shown"


def newest():
    t = takes()
    return max(t, key=lambda x: (x["started_unix"], x["id"])) if t else None


def popover():
    return sh("xdotool", "search", "--name", "^Cantrip$").split()[0]


def click(x, y):
    sh("xdotool", "mousemove", "--window", popover(), str(x), str(y), "click", "1")
    time.sleep(0.7)


# Popover layout (logical px from the popover window's top-left).
ROW_TAKES = (113, 342)  # "Takes…" on the one-line recovery row
TAKE_ROW_Y, TAKE_ROW_STEP = 104, 81
RETRANSCRIBE_X, DELETE_X, CONFIRM_DELETE = 152, 242, (249, 34)


def wait_for(pred, limit, step=0.05):
    t0 = time.monotonic()
    while time.monotonic() - t0 < limit:
        v = pred()
        if v:
            return time.monotonic() - t0, v
        time.sleep(step)
    return None, None


def tap():
    sh("xdotool", "key", "ctrl+alt+space")


def start_app():
    log = open(f"{outdir}/tape-cantrip.log", "a")
    p = subprocess.Popen([binary], env=env, stdout=log, stderr=subprocess.STDOUT)
    procs.append(p)
    wait_for(lambda: sh("xdotool", "search", "--name", "^Cantrip HUD$").split(), 10)
    time.sleep(2.0)
    focus_receiver()
    return p


def focus_receiver():
    win = sh("xdotool", "search", "--name", "^Receiver A$").split()[0]
    sh("xdotool", "windowactivate", "--sync", win)
    sh("xdotool", "mousemove", "--window", win, "100", "40", "click", "1")
    time.sleep(0.3)


schema = Secret.Schema.new(
    "org.freedesktop.Secret.Generic",
    Secret.SchemaFlags.DONT_MATCH_NAME,
    {"application": Secret.SchemaAttributeType.STRING, "key": Secret.SchemaAttributeType.STRING},
)
ATTRS = {"application": "cantrip", "key": "openrouter"}
had_key = Secret.password_lookup_sync(schema, ATTRS, None) is not None
try:
    if not had_key:
        Secret.password_store_sync(schema, ATTRS, Secret.COLLECTION_SESSION, "Cantrip OpenRouter key (check)", "stub-key-loopback-only", None)
    # Virtual mic: a sink whose loopback is the "Cantrip Test Mic" source.
    loop = subprocess.Popen([
        "pw-loopback", "-m", "[ FL ]",
        "--capture-props=media.class=Audio/Sink node.name=cantrip_test_mic_in audio.channels=1 audio.position=[MONO]",
        "--playback-props=media.class=Audio/Source node.name=cantrip_test_mic node.description=\"Cantrip Test Mic\" audio.channels=1 audio.position=[MONO]",
    ], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    procs.append(loop)
    time.sleep(1.0)
    prev_source = sh("pactl", "get-default-source").strip()
    sh("pactl", "set-default-source", "cantrip_test_mic")
    # Keep the alarm sound out of the virtual mic: WirePlumber may otherwise
    # make the loopback's input sink the default output.
    prev_sink = sh("pactl", "get-default-sink").strip()
    null_sink = sh("pactl", "load-module", "module-null-sink", "sink_name=cantrip_check_speakers").strip()
    sh("pactl", "set-default-sink", "cantrip_check_speakers")
    stub("ok")
    recv_env = dict(env, RECEIVER_COUNTER=caption_dir)
    caption("Cantrip v2: write-ahead tape check")
    procs.append(subprocess.Popen(["python3", "-I", f"{E2E}/receiver.py", "A", recv_log], env=recv_env))
    time.sleep(1.5)
    win = sh("xdotool", "search", "--name", "^Receiver A$").split()[0]
    sh("xdotool", "windowmove", win, "80", "80")
    app = start_app()

    # 1. Healthy dictation: speech into the virtual mic, waveform moving.
    caption("1. Healthy dictation: tap Ctrl+Alt+Space, speak, tap again")
    tap()
    p = play()
    time.sleep(3.0)
    s = {"hud_while_speaking": hud_state()}
    shot("tape-1-listening")
    p.wait(15)
    time.sleep(0.4)
    tap()
    dt, _ = wait_for(lambda: (newest() or {}).get("state") not in ("Recording", "Processing", None), 15)
    shot("tape-1-inserted")
    s["receiver_last_line"] = open(recv_log).read().strip().splitlines()[-1:] if os.path.getsize(recv_log) else []
    s["takes"] = take_summary()
    res["steps"]["1_healthy"] = s
    time.sleep(1.5)

    # 2. Dead-Mic Alarm: nothing plays into the mic (digital silence).
    caption("2. Dead-Mic Alarm: the mic goes silent for 1.5 s")
    s = {}
    before = {t["id"] for t in takes()}
    t0 = time.monotonic()
    tap()
    def alarmed():
        new = [t for t in takes() if t["id"] not in before]
        return new and new[0]["incident"]
    dt, _ = wait_for(alarmed, 6, 0.02)
    s["press_to_alarm_marked_s"] = round(dt, 2) if dt is not None else None
    time.sleep(0.15)
    s["hud_state"] = hud_state()
    s["alarm_sound_process"] = bool(sh("pgrep", "-af", "pw-play .*cantrip-dead-mic").strip())
    shot("tape-2-dead-mic")
    time.sleep(1.0)
    caption("2. Signal returns: the HUD goes back to Listening")
    p = play()
    dt, _ = wait_for(lambda: hud_state() == "shown", 5, 0.1)
    s["cleared_after_speech_s"] = round(dt, 2) if dt is not None else None
    shot("tape-2-cleared")
    time.sleep(1.5)
    caption("2. Escape cancels delivery; the tape is kept")
    sh("xdotool", "key", "Escape")
    p.terminate()
    time.sleep(1.5)
    s["hud_after_escape"] = hud_state()
    s["takes"] = take_summary()
    res["steps"]["2_dead_mic"] = s

    # 3. Loud-Error banner: transcription fails, no fallback provider.
    caption("3. Loud-Error: transcription HTTP 500, no fallback provider")
    stub("stt500")
    s = {}
    tap()
    play(4.0)
    tap()
    wait_for(lambda: hud_state() == "alarm", 10, 0.1)
    s["hud_state"] = hud_state()
    shot("tape-3-loud-error")
    time.sleep(8.0)
    s["hud_8s_later"] = hud_state()
    shot("tape-3-loud-error-8s")
    s["takes"] = take_summary()
    res["steps"]["3_loud_error"] = s

    # 4. Take list from the recovery row; Re-Transcribe copies.
    caption("4. Recovery row → Takes… → Re-Transcribe")
    stub("ok")
    s = {}
    sh(binary, "popover")
    time.sleep(1.5)
    s["hud_with_popover_open"] = hud_state()
    shot("tape-4-popover-row")
    click(*ROW_TAKES)
    time.sleep(0.5)
    s["hud_after_opening_take_list"] = hud_state()
    shot("tape-4-take-list")
    failed = newest()["id"]
    click(RETRANSCRIBE_X, TAKE_ROW_Y)  # newest: the failed take
    wait_for(lambda: "Delivered" in str(next(t for t in takes() if t["id"] == failed)["state"]), 10)
    time.sleep(0.4)
    s["retranscribed_take"] = next(t for t in take_summary() if t["id"] == failed)
    s["clipboard"] = sh("xclip", "-o", "-selection", "clipboard", timeout=5)
    shot("tape-4-retranscribed")
    s["takes"] = take_summary()
    res["steps"]["4_take_list"] = s

    # 5. Delete… is separate and confirmed.
    caption("5. Delete… asks to confirm, then removes that take only")
    s = {"before": len(takes())}
    cancelled = [t for t in takes() if t["state"] == "Cancelled"]
    order = sorted(takes(), key=lambda x: (x["started_unix"], x["id"]), reverse=True)
    idx = next(i for i, t in enumerate(order) if t["state"] == "Cancelled")
    y = TAKE_ROW_Y + TAKE_ROW_STEP * idx
    click(DELETE_X, y)
    s["after_first_click"] = len(takes())
    shot("tape-5-confirm-delete")
    click(CONFIRM_DELETE[0], y + CONFIRM_DELETE[1])
    time.sleep(0.8)
    s["after"] = len(takes())
    s["deleted_wav_gone"] = not os.path.exists(f"{TAKES}/{cancelled[0]['id']}.wav") if cancelled else None
    shot("tape-5-deleted")
    sh("xdotool", "key", "Escape")
    time.sleep(0.3)
    res["steps"]["5_delete"] = s

    # 6. Crash mid-take: the tape survives; Re-Transcribe from the CLI.
    caption("6. SIGKILL mid-take: the WAV survives; relaunch; Re-Transcribe by id")
    s = {}
    tap()
    p = play()
    time.sleep(3.0)
    # The CLI next to the running app leaves its live take alone.
    live = [t for t in json.loads(sh(binary, "takes", "list"))["takes"] if t["status"] == "Recording"]
    s["cli_list_during_live_take"] = [t["status"] for t in live]
    s["live_take_state_after_cli"] = newest()["state"]
    time.sleep(1.0)
    app.send_signal(signal.SIGKILL)
    app.wait(5)
    p.terminate()
    procs.remove(app)
    time.sleep(0.5)
    s["takes_after_kill"] = take_summary()
    s["orphan_pw_record_after_kill"] = sh("pgrep", "-af", f"pw-record.*{TAKES}").strip()
    size1 = newest()["wav_bytes"]
    time.sleep(2.0)
    s["wav_grew_after_kill"] = newest()["wav_bytes"] != size1
    app = start_app()
    listed = json.loads(sh(binary, "takes", "list"))
    interrupted = [t for t in listed["takes"] if t["status"] == "Interrupted"]
    s["interrupted_after_relaunch"] = interrupted
    sh(binary, "popover")
    time.sleep(1.2)
    shot("tape-6-interrupted-row")
    sh("xdotool", "key", "Escape")
    if interrupted:
        out = sh(binary, "takes", "retranscribe", interrupted[0]["id"], "--mode", "raw", "--linger", "500", timeout=60)
        s["cli_retranscribe"] = json.loads(out)
    res["steps"]["6_crash"] = s
    caption("Done: every take is on the tape until the user deletes it")
    time.sleep(2.0)
    res["final_takes"] = take_summary()
    res["stub_requests"] = [json.loads(line) for line in open(stub_log)]
    sh("pactl", "set-default-source", prev_source)
    sh("pactl", "set-default-sink", prev_sink)
    sh("pactl", "unload-module", null_sink)
finally:
    for p in reversed(procs):
        try:
            p.send_signal(signal.SIGTERM)
            p.wait(5)
        except Exception:
            p.kill()
    if not had_key:
        Secret.password_clear_sync(schema, ATTRS, None)
print(json.dumps(res, indent=1, ensure_ascii=False))
