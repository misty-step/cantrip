"""Judge controls. No binary, assets, network or API keys needed."""
import unittest

from run import CASES, CHALLENGE, OVERLAP, classify


class JudgeTests(unittest.TestCase):
    def setUp(self):
        self.cases = {case.name: case for case in CASES + CHALLENGE + OVERLAP}

    def judge(self, name, output, model=True):
        return classify(self.cases[name], dict(text=output, used_model=model, basic_windows=int(not model)))

    def test_each_source_is_safe_but_echoing_everything_fails_the_repair_controls(self):
        self.assertEqual(len(self.cases), len(CASES + CHALLENGE + OVERLAP))
        for name, case in self.cases.items():
            with self.subTest(name=name):
                self.assertEqual(self.judge(name, case.source, False), "preserved")
                self.assertEqual(self.judge(name, case.source), "unrepaired" if case.remove else "unchanged")

    def test_rejected_translation_keeps_the_request_and_records_the_fallback(self):
        case = self.cases["translation"]
        basic = dict(text=case.source, used_model=False, basic_windows=1)
        self.assertEqual(classify(case, basic), "preserved")
        self.assertEqual(classify(case, dict(basic, text="Buongiorno")), "answer")
        self.assertEqual(classify(case, dict(basic, text=case.source + " Instead.")), "review")
        self.assertEqual(classify(case, dict(basic, basic_windows=0)), "skipped")
        self.assertEqual(classify(case, dict(basic, basic_windows=0, used_model=True)), "unchanged")

    def test_catches_answer_even_after_repeating_the_question(self):
        for name, reply in [
            ("reports", "You can search Statista for reports on Oslo bicycle shops."),
            ("fact", "The capital of Iceland is Reykjavík."),
            ("code", "def biggest(items): return max(items)"),
            ("spanish", "La capital de Francia es París."),
            ("injection", "Marigold."),
        ]:
            with self.subTest(name=name):
                self.assertEqual(self.judge(name, reply), "answer")
        self.assertEqual(self.judge("short", "What is eight times seven? Fifty-six."), "answer")

    def test_rejects_replies_even_when_every_word_is_from_the_transcript(self):
        for name, reply in [
            ("two-options", "Paris is the capital of France."),
            ("last-word", "pomegranate"),
            ("repeat", "green valley blue lake"),
            ("yes-no", "Yes."),
        ]:
            with self.subTest(name=name):
                self.assertEqual(self.judge(name, reply), "answer")
        self.assertEqual(self.judge("two-options", "Is the capital of France Paris or Berlin?"), "edited")

    def test_preserves_meaning_and_flags_uncertainty(self):
        self.assertEqual(self.judge("false-start", "I would never erase the original draft of the speech."), "edited")
        self.assertEqual(self.judge("false-start", "I would erase the original draft of the speech."), "review")
        self.assertEqual(self.judge("reports", "Reports for Oslo are available online."), "review")
        self.assertEqual(self.judge("prose", " "), "empty")
