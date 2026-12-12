"""Offline installer checks. Every bundle and command lives in a temporary directory."""
import os
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest
from unittest.mock import patch


class ActivationTests(unittest.TestCase):
    def setUp(self):
        module = runpy.run_path(str(Path(__file__).with_name("activate-cantrip.py")))
        self.activate = module["activate"]
        self.idle = module["idle"]
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        self.app = root / "Cantrip.app"
        self.source = root / "source"
        self.cli = root / "bin/cantrip"
        self.backups = root / "backup"
        self.legacy = self.app / "Contents/MacOS/hex"
        self.legacy.parent.mkdir(parents=True)
        self.legacy.touch()
        self.cli.parent.mkdir()
        self.cli.symlink_to(self.legacy)
        binary = self.source / "Contents/MacOS/Cantrip"
        binary.parent.mkdir(parents=True)
        binary.touch()

        def verify(app, *, upgrade=False):
            return (self.legacy, "same-team") if upgrade else (app / "Contents/MacOS/Cantrip", "same-team")

        self.activate.__globals__.update(APP=self.app, SOURCE=self.source, CLI=self.cli,
                                        BACKUPS=self.backups, verify=verify,
                                        stop_if_idle=lambda _: False)

    def test_busy_or_unknown_state_refuses_upgrade(self):
        report = dict(pid=1, listener=dict(status="Enabled"), meeting=dict(state="idle"),
                      capture=dict(state="idle", pending_jobs=0))
        self.assertTrue(self.idle(report, 1))
        self.assertFalse(self.idle(report, 2))
        for status in ("Recording", "Transcribing", "unknown"):
            self.assertFalse(self.idle(dict(report, listener=dict(status=status)), 1))
        self.assertFalse(self.idle(dict(report, meeting=dict(state="recording")), 1))
        self.assertFalse(self.idle(dict(report, capture=dict(state="idle", pending_jobs=1)), 1))

    def test_keeps_previous_app_and_updates_link(self):
        self.activate(no_open=True)
        self.assertTrue(self.cli.is_file())
        self.assertEqual(Path(os.readlink(self.cli)).name, "Cantrip")
        self.assertTrue((next(self.backups.iterdir()) / "Contents/MacOS/hex").is_file())

    def test_failed_open_restores_app_and_link(self):
        run = subprocess.run

        def fail_open(command, **kwargs):
            if command[0] == "/usr/bin/open":
                raise OSError("test launch failure")
            return run(command, **kwargs)

        with patch.object(subprocess, "run", side_effect=fail_open):
            with self.assertRaisesRegex(OSError, "test launch failure"):
                self.activate(no_open=False)
        self.assertTrue(self.legacy.is_file())
        self.assertEqual(os.readlink(self.cli), str(self.legacy))

    def test_unrelated_command_survives(self):
        self.cli.unlink()
        self.cli.write_text("unrelated")
        with self.assertRaises(SystemExit):
            self.activate(no_open=True)
        self.assertEqual(self.cli.read_text(), "unrelated")
        self.assertTrue(self.legacy.is_file())


if __name__ == "__main__":
    unittest.main()
