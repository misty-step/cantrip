"""Smoke tests for an isolated Cantrip profile. Never initializes cloud models."""

import json
import os
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory


def check(binary, root):
    config = root / "config.toml"
    env = dict(
        os.environ,
        CANTRIP_CONFIG=str(config),
        CANTRIP_APPLICATION_SUPPORT_DIR=str(root),
        CANTRIP_OFFLINE="0",
    )

    def run(*args, env_override=None, success=True):
        result = subprocess.run(
            [binary, "cloud", *args],
            env=env_override or env,
            check=False,
            capture_output=True,
            timeout=20,
        )
        assert (result.returncode == 0) == success, (args, result.stderr[:500])
        return result.stdout

    def access(*args):
        response = json.loads(run("access", *args, "--json"))
        assert response["version"] == 1
        return response

    assert access()["access"] == "local"
    assert access("text", "--dry-run")["would_change"]
    assert not config.exists()
    assert not json.loads(run("vocabulary", "--json"))["terms"]
    assert access("text")["changed"]
    assert 'mode = "raw"' in config.read_text()
    config.unlink()
    run("config", "--init")
    assert access()["access"] == "local"
    fresh_terms = json.loads(run("vocabulary", "--json"))
    assert fresh_terms["terms"] == [] and fresh_terms["config_replacements"] == 0
    phrase = "You can trip if you play right here."
    assert run("postproc", "--mode", "raw", phrase).decode().strip() == phrase
    receipt = json.loads(run("postproc", "--mode", "raw", "--json", phrase))
    assert receipt["version"] == 1 and receipt["text"] == phrase
    assert not receipt["used_model"] and not receipt["access_denied"]
    assert receipt["fallback"] is None and receipt["basic_windows"] == 0
    config.write_text(
        "cloud_access = 'local'\n[vocabulary]\nterms=['Red Kite']\nreplacements=[{from='sun vale',to='SunVale'}]\n"
    )
    assert (
        run("postproc", "--mode", "raw", "red kite meets sun vale").decode().strip()
        == "Red Kite meets SunVale"
    )
    print("PASS empty new profile, ordinary phrasing and explicit spelling rules")
    config.write_text(
        '# keep\n[recording]\nkeep_audio = false\n[vocabulary]\nterms = ["Cantrip", "cantrip"]\n'
    )
    before = config.read_bytes()
    assert access()["legacy"]
    assert access("audio", "--dry-run")["audio_allowed"]
    assert config.read_bytes() == before
    for choice, audio, text in (
        ("local", False, False),
        ("text", False, True),
        ("audio", True, False),
        ("both", True, True),
    ):
        actual = access(choice)
        assert actual["changed"] and actual["access"] == choice
        assert actual["audio_allowed"] == audio and actual["text_allowed"] == text
        assert config.read_bytes().endswith(before)
        assert not access(choice)["changed"]
        assert access()["access"] == choice
    assert os.name == "nt" or config.stat().st_mode & 0o077 == 0
    forced = json.loads(
        run("access", "--json", env_override=dict(env, CANTRIP_OFFLINE="1"))
    )
    assert (
        forced["access"] == "both"
        and not forced["audio_allowed"]
        and not forced["text_allowed"]
    )
    config.write_text("cloud_access = 'invalid'\n")
    for command, code in (
        ("access", "cloud_access"),
        ("model", "cloud_model"),
        ("vocabulary", "cloud_vocabulary"),
    ):
        args = ("clean",) if command == "model" else ()
        failure = json.loads(run(command, *args, "--json", success=False))
        assert failure["version"] == 1 and failure["error"]["code"] == code
        assert "invalid" not in str(failure) and str(root) not in str(failure)
    run("access", "local", "--json", success=False)
    assert config.read_text() == "cloud_access = 'invalid'\n"
    config.write_bytes(before)
    settings = root / "settings.json"
    settings.write_text(
        '{"vocabulary":["Cantrip", {"term":"BrandNew", "sounds_like":["brand new"]}]}'
    )
    snapshot = settings.read_bytes()
    hints = json.loads(run("vocabulary", "--json"))
    assert hints["terms"] == ["Cantrip", "BrandNew"] and not hints["omitted"]
    assert settings.read_bytes() == snapshot
    config.write_text(
        "[vocabulary]\nterms = " + json.dumps([f"Term{i}" for i in range(1001)])
    )
    hints = json.loads(run("vocabulary", "--json"))
    assert len(hints["terms"]) == 1000 and hints["omitted"] == [
        "Term1000",
        "Cantrip",
        "BrandNew",
    ]
    config.unlink()

    def preference(slot, *args):
        reply = json.loads(run("model", slot, *args, "--json"))
        assert reply["version"] == 1 and reply["slot"] == slot
        assert set(reply) == {
            "id",
            "slot",
            "version",
            "dry_run",
            "changed",
            "would_change",
        }
        return reply

    run("model", "--json", success=False)
    run("model", "clean", "--dry-run", "--json", success=False)
    default = preference("clean")["id"]
    assert preference("gemini-speech", "gemini-test", "--dry-run")["would_change"]
    assert not config.exists()
    assert preference("gemini-speech", "gemini-test")["changed"]
    assert not preference("gemini-speech", "gemini-test")["changed"]
    assert access()["access"] == "local" and 'mode = "raw"' in config.read_text()
    run("model", "clean", "test/editor", success=False)
    config.write_text(
        'cloud_access = "audio"\n[post_processing]\nmode = "clean"\n# keep\n[recording]\nkeep_audio = false\n[vocabulary]\nterms = ["private-fixture"]\n'
    )
    before = config.read_bytes()
    active = preference("clean")
    assert active["id"] == default
    run("model", "elevate", "test/editor", success=False)
    run("model", "clean", "bad id", success=False)
    preview = preference("clean", "gemini:gemini-test", "--dry-run")
    assert preview["dry_run"] and not preview["changed"] and preview["would_change"]
    assert config.read_bytes() == before
    for slot, model in (
        ("clean", "gemini:gemini-test"),
        ("openrouter-speech", "test/audio"),
        ("gemini-speech", "gemini-test"),
    ):
        assert preference(slot, model)["changed"]
        assert preference(slot)["id"] == model
        assert not preference(slot, model)["changed"]
        assert access()["access"] == "audio"
    assert "keep_audio = false" in config.read_text() and "# keep" in config.read_text()
    config.write_text("cloud_access = 'private-fixture'\n")
    run("model", "gemini-speech", "gemini-test", success=False)
    assert config.read_text() == "cloud_access = 'private-fixture'\n"
    for section in ("post_processing", "transcription", "recording", "vocabulary"):
        misplaced = "cloud_access = 'both'\n[" + section + "]\ncloud_access = 'local'\n"
        config.write_text(misplaced)
        run("access", "--json", success=False)
        run("access", "audio", "--json", success=False)
        run("model", "gemini-speech", "gemini-test", success=False)
        assert config.read_text() == misplaced
    config.write_text("""'cloud_access' = 'local' # keep
[post_processing]
prompt_override = '''
cloud_access = "both"
'''
""")
    assert access("audio")["access"] == "audio"
    assert config.read_text().startswith("""'cloud_access' = "audio" # keep""")
    assert 'cloud_access = "both"' in config.read_text()
    print("PASS misplaced permissions refused and quoted permissions preserved")
    print(
        "PASS model inspection, active-style checks, preview, narrow reports, model validation & consent retention"
    )
    print(
        "PASS local defaults, legacy, 4 permissions, dry run, idempotency, file mode, offline precedence, invalid config, merged vocabulary & cap"
    )


if __name__ == "__main__":
    with TemporaryDirectory() as d:
        check(str(Path(sys.argv[1]).resolve()), Path(d))
