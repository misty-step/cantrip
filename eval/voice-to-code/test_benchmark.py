"""Synthetic, offline tests. Never start an agent or require a credential."""

import asyncio
import contextlib
import io
import json
import subprocess
import tempfile
import unittest
import wave
from pathlib import Path
from unittest.mock import AsyncMock, patch

import run
import score
import solver


class Experiment(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.wav = self.root / "synthetic.wav"
        with wave.open(str(self.wav), "wb") as wav:
            wav.setparams((1, 2, 16000, 0, "NONE", ""))
            wav.writeframes(bytes(64))
        self.plan = {
            "launch_order": [
                {"slot": s, "mode": m} for s, m in zip("abcd", score.MODES)
            ]
        }
        (self.root / "dispatch.json").write_text(json.dumps(self.plan))

    @patch("run.subprocess.run")
    def test_one_transcription_and_two_sibling_edits(self, cli):
        def generate(args, **options):
            output = b"  verbatim! \n"
            if "--mode" in args:
                clean = "clean" in args
                output = json.dumps(
                    {
                        "version": 1,
                        "used_model": True,
                        "basic_windows": 0,
                        "access_denied": clean,
                        "fallback": "Edited on this device" if clean else None,
                        "text": "short" if clean else "expanded",
                    }
                ).encode()
            return subprocess.CompletedProcess(args, 0, output, b"private")

        cli.side_effect = generate
        result = run.inputs(self.root, self.wav, 10)
        self.assertEqual((self.root / "take.wav").read_bytes(), self.wav.read_bytes())
        self.assertEqual(cli.call_count, 3)
        self.assertEqual(
            [c.kwargs["input"] for c in cli.call_args_list],
            [None, b"  verbatim! ", b"  verbatim! "],
        )
        self.assertEqual(result["clean"]["fallback"], "Edited on this device")
        self.assertEqual(result["clean"]["errors"], ["HTTP 403"])
        self.assertNotIn("private", json.dumps(result))
        self.assertEqual((self.root / "elevate.txt").read_bytes(), b"expanded")

    @patch("run.subprocess.run", side_effect=subprocess.TimeoutExpired("test", 1))
    def test_failed_recognition_skips_edits_and_preserves_audio(self, cli):
        result = run.inputs(self.root, self.wav, 1)
        self.assertEqual(cli.call_count, 1)
        self.assertEqual(
            [result[m]["status"] for m in score.MODES],
            ["blocked", "delivered", "timeout", "blocked"],
        )

    @patch("solver.turn", new_callable=AsyncMock)
    def test_audio_check_cannot_pass_by_always_answering_one(self, turn):
        counts = []

        async def respond(_work, _model, _effort, parts, *, probe):
            self.assertTrue(probe)
            self.assertEqual(parts[0]["type"], "localAudio")
            with wave.open(parts[0]["path"], "rb") as w:
                counts.append(w.getnframes())
            return "1", None

        turn.side_effect = respond
        with self.assertRaisesRegex(RuntimeError, "audio probe"):
            asyncio.run(solver.preflight("test", "medium"))
        self.assertGreater(len(counts), 0)

    def test_equal_length_probes_require_distinct_audio(self):
        lengths = []

        async def listen(_work, _model, _effort, parts, *, probe):
            with wave.open(parts[0]["path"], "rb") as w:
                data = w.readframes(w.getnframes())
            lengths.append(len(data))
            return str(
                sum(any(data[i : i + 9600]) for i in range(16000, len(data), 23600))
            ), None

        with patch("solver.turn", listen):
            asyncio.run(solver.preflight("test", "medium"))
        self.assertEqual(lengths[0], lengths[1])

    def test_invalid_wav_and_skipped_model(self):
        self.wav.write_bytes(self.wav.read_bytes()[:-10])
        with self.assertRaises(ValueError):
            run.validate_wav(self.wav)
        _, row = run.unpack_edit(
            json.dumps(
                {
                    "version": 1,
                    "used_model": False,
                    "basic_windows": 0,
                    "access_denied": False,
                    "fallback": None,
                    "text": "take",
                }
            )
        )
        self.assertEqual(row["fallback"], "edit skipped")

    def test_blind_scoring_and_failure_accounting(self):
        review = self.root / "review.csv"
        header = "slot,behavior_ok,scope_ok,accept_as_is,reason_code\n"
        review.write_text(header + "a,1,0,1,scope\nc,1,1,1,\nb,1,1,1,\nd,1,1,1,\n")
        verdicts = score.read_case(self.root)
        self.assertEqual(
            verdicts,
            dict.fromkeys(["audio", "raw", "elevate"], True) | {"clean": False},
        )
        with contextlib.redirect_stdout(io.StringIO()) as out:
            score.report([verdicts] * 6)
        self.assertIn("0.03125", out.getvalue())
        trial = self.root / "trial"
        trial.mkdir()
        for s in "abcd":
            (trial / f"{s}.json").write_text('{"status":"timeout"}')
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            score.read_case(self.root)
        review.write_text(header + "a,1,0,1,scope\n")
        with self.assertRaisesRegex(ValueError, "four"):
            score.read_case(self.root)


if __name__ == "__main__":
    unittest.main()
