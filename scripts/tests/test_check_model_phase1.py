"""Phase 1 additions to the model checker tests (T3 of the Phase 0 review)."""
import contextlib
import io
import json
import os
import pathlib
import stat
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import check_model  # noqa: E402

FAKE_PROVERIF = """#!{python}
import sys
print("Verification summary:")
print()
print("Query not attacker(k[]) is {verdict}.")
print()
print("-" * 40)
"""


def run_main(argv):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = check_model.main(argv)
    return code, out.getvalue()


def setup(tmp: pathlib.Path, verdict: str) -> list[str]:
    fake = tmp / "fake_proverif"
    fake.write_text(FAKE_PROVERIF.format(python=sys.executable, verdict=verdict), encoding="utf-8")
    fake.chmod(fake.stat().st_mode | stat.S_IXUSR)
    model = tmp / "m.pv"
    model.write_text("(* QUERY P1 *)\nquery not attacker(k).\n", encoding="utf-8")
    expected = tmp / "expected.json"
    expected.write_text(json.dumps({"P1": {"expect": True, "count": {"m.pv": 1}}}), encoding="utf-8")
    return ["run", "--proverif", str(fake), "--log", str(tmp / "scratch" / "run.log"),
            "--results", str(tmp / "committed" / "results.txt"), str(expected), str(model)]


class ModelResultsTests(unittest.TestCase):
    def test_results_written_only_on_match(self):
        with tempfile.TemporaryDirectory() as raw:
            tmp = pathlib.Path(raw)
            committed = tmp / "committed" / "results.txt"
            committed.parent.mkdir()
            committed.write_text("previous committed results\n", encoding="utf-8")
            code, _ = run_main(setup(tmp, "false"))
            self.assertEqual(code, 1)
            self.assertEqual(committed.read_text(encoding="utf-8"), "previous committed results\n")
            scratch = tmp / "scratch" / "results.txt"
            self.assertTrue(scratch.is_file())
            self.assertIn("MISMATCH", scratch.read_text(encoding="utf-8"))
            code, _ = run_main(setup(tmp, "true"))
            self.assertEqual(code, 0)
            text = committed.read_text(encoding="utf-8")
            self.assertIn("checker verdict: MATCH", text)
            self.assertEqual(text, scratch.read_text(encoding="utf-8"))

    def test_unwritable_results_fails_the_run(self):
        with tempfile.TemporaryDirectory() as raw:
            tmp = pathlib.Path(raw)
            argv = setup(tmp, "true")
            # A regular file where the committed results' directory must be makes the copy fail.
            (tmp / "committed").write_text("not a directory", encoding="utf-8")
            code, out = run_main(argv)
            self.assertEqual(code, 1, out)
            self.assertIn("cannot write results", out)

    def test_plain_boolean_expected_is_rejected(self):
        findings = check_model.compare("== MODEL m.pv\n== QUERY P1\n", {"P1": True}, strict=True)
        self.assertTrue(any("P1" in f and "plain boolean" in f for f in findings), findings)
        with tempfile.TemporaryDirectory() as raw:
            expected = pathlib.Path(raw) / "expected.json"
            expected.write_text('{"P1": true}', encoding="utf-8")
            code, out = run_main(["check", str(expected), str(HERE / "fixtures" / "proverif_all_true.txt")])
            self.assertEqual(code, 1)
            self.assertIn("P1", out)


if __name__ == "__main__":
    unittest.main()
