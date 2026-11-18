"""Tests for scripts/r7_budget.py, which recomputes the section 10.5 table."""
import contextlib
import io
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import r7_budget  # noqa: E402

SPEC = HERE.parents[1] / "docs" / "spec" / "cairn-wire-v0.3.md"


def run_main(path):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = r7_budget.main([str(path)])
    return code, out.getvalue()


class R7BudgetTests(unittest.TestCase):
    def test_table_matches_formula_for_every_profile(self):
        text = SPEC.read_text(encoding="utf-8")
        report, ok = r7_budget.check(text)
        self.assertEqual(len(report), 4, report)
        self.assertTrue(ok, report)
        code, out = run_main(SPEC)
        self.assertEqual(code, 0, out)
        self.assertEqual(sum(1 for line in out.splitlines() if ": OK" in line), 4, out)

    def test_changed_cell_is_reported(self):
        text = SPEC.read_text(encoding="utf-8")
        cell = "| 20, 0.9679, 0.9324 |"
        self.assertIn(cell, text)
        changed = text.replace(cell, "| 21, 0.9679, 0.9324 |", 1)
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "spec.md"
            path.write_text(changed, encoding="utf-8")
            code, out = run_main(path)
        self.assertEqual(code, 1, out)
        meshtastic = [line for line in out.splitlines() if line.startswith("Meshtastic:")]
        self.assertTrue(meshtastic and "DIFF" in meshtastic[0] and "'21, 0.9679, 0.9324'" in meshtastic[0], out)
        self.assertIn("MeshCore: OK", out)

    def test_formula_helpers(self):
        from fractions import Fraction
        self.assertEqual(r7_budget.chunk_count(1152, 206), 6)
        self.assertEqual(r7_budget.chunk_count(96, 206), 1)
        self.assertEqual(r7_budget.budget(13, Fraction(8, 10)), 20)

    def test_zero_payload_is_reported_not_raised(self):
        text = SPEC.read_text(encoding="utf-8")
        self.assertIn("| 155 = 182 - 21 - 6 |", text)
        changed = text.replace("| 155 = 182 - 21 - 6 |", "| 0 |", 1)
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "spec.md"
            path.write_text(changed, encoding="utf-8")
            code, out = run_main(path)
        self.assertEqual(code, 1, out)
        self.assertIn("payload", out)

    def test_malformed_input_is_a_failure_not_a_crash(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "spec.md"
            for content in ["", "# nothing here\n"]:
                path.write_text(content, encoding="utf-8")
                code, _ = run_main(path)
                self.assertEqual(code, 1)
        code, _ = run_main(pathlib.Path("/nonexistent/spec.md"))
        self.assertEqual(code, 1)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(r7_budget.main([]), 2)


if __name__ == "__main__":
    unittest.main()
