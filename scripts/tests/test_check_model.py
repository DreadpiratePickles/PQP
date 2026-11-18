"""Tests for scripts/check_model.py, the ProVerif result checker.

None of these tests needs ProVerif: they run on the fixture logs, which have
the format `check_model.py` writes (one `== MODEL` section per model file, its
`== QUERY` lines taken from the source in order, then ProVerif's output).
"""
import contextlib
import io
import json
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import check_model  # noqa: E402

FIXTURES = HERE / "fixtures"
EXPECTED_ALL_TRUE = {"P1": True, "P3": True, "M1": True}


def fixture(name):
    return (FIXTURES / name).read_text(encoding="utf-8")


class CompareTests(unittest.TestCase):
    def test_all_match(self):
        self.assertEqual(check_model.compare(fixture("proverif_all_true.txt"), EXPECTED_ALL_TRUE), [])

    def test_one_false(self):
        findings = check_model.compare(fixture("proverif_one_false.txt"), EXPECTED_ALL_TRUE)
        self.assertEqual(len(findings), 1)
        self.assertIn("M1", findings[0])
        self.assertIn("false", findings[0])

    def test_control_expected_false_matches(self):
        expected = dict(EXPECTED_ALL_TRUE, M1=False)
        self.assertEqual(check_model.compare(fixture("proverif_one_false.txt"), expected), [])

    def test_control_expected_false_but_true_is_finding(self):
        expected = dict(EXPECTED_ALL_TRUE, M1=False)
        findings = check_model.compare(fixture("proverif_all_true.txt"), expected)
        self.assertEqual(len(findings), 1)
        self.assertIn("M1", findings[0])

    def test_cannot_prove(self):
        findings = check_model.compare(fixture("proverif_cannot_prove.txt"), EXPECTED_ALL_TRUE)
        self.assertEqual(len(findings), 1)
        self.assertIn("P3", findings[0])
        self.assertIn("cannot be proved", findings[0])

    def test_cannot_prove_is_mismatch_even_when_false_expected(self):
        expected = dict(EXPECTED_ALL_TRUE, P3=False)
        findings = check_model.compare(fixture("proverif_cannot_prove.txt"), expected)
        self.assertEqual(len(findings), 1)
        self.assertIn("P3", findings[0])

    def test_mixed_sub_results_never_match(self):
        # P3 has two sub-queries; one true and one false matches neither true nor false.
        text = fixture("proverif_all_true.txt").replace(
            "Query event(RPromoted(x_1)) ==> event(IDone(x_1)) is true.",
            "Query event(RPromoted(x_1)) ==> event(IDone(x_1)) is false.")
        for want in (True, False):
            findings = check_model.compare(text, dict(EXPECTED_ALL_TRUE, P3=want))
            self.assertEqual(len(findings), 1, want)
            self.assertIn("P3", findings[0])
            self.assertIn("mixed", findings[0])

    def test_missing_query(self):
        expected = dict(EXPECTED_ALL_TRUE, H1a=True)
        findings = check_model.compare(fixture("proverif_all_true.txt"), expected)
        self.assertEqual(len(findings), 1)
        self.assertIn("H1a", findings[0])

    def test_unexpected_query_id(self):
        expected = {"P1": True, "P3": True}
        findings = check_model.compare(fixture("proverif_all_true.txt"), expected)
        self.assertEqual(len(findings), 1)
        self.assertIn("M1", findings[0])

    def test_fewer_results_than_queries(self):
        text = fixture("proverif_all_true.txt").replace("== QUERY M1\n", "== QUERY M1\n== QUERY M2\n")
        findings = check_model.compare(text, dict(EXPECTED_ALL_TRUE, M2=True))
        self.assertTrue(any("M2" in f for f in findings))

    def test_run_cut_short_without_summary_uses_result_lines(self):
        text = fixture("proverif_all_true.txt")
        cut = text[: text.index("Verification summary:")]
        findings = check_model.compare(cut, EXPECTED_ALL_TRUE)
        self.assertEqual(len(findings), 1)
        self.assertIn("M1", findings[0])

    def test_malformed_output_never_raises(self):
        for text in ["", "\x00\xff garbage", "== MODEL\n== QUERY\nQuery is\n", "Verification summary:\n" * 3,
                     "== QUERY P1\nRESULT", "== MODEL a.pv\n== QUERY P1\nQuery x is maybe.\n\n"]:
            findings = check_model.compare(text, EXPECTED_ALL_TRUE)
            self.assertTrue(findings, text)


class QueryIdTests(unittest.TestCase):
    def test_ids_in_source_order(self):
        source = "(* QUERY P1 *)\nquery attacker(k).\n(* a comment *)\n(* QUERY P2a *)\nquery attacker(j).\n"
        self.assertEqual(check_model.query_ids(source), ["P1", "P2a"])

    def test_ids_inside_one_declaration(self):
        source = ("query x: bitstring;\n  (* QUERY P1 *)\n  attacker(k);\n"
                  "  (* QUERY P3 *)\n  event(A(x)) ==> event(B(x)).\n")
        self.assertEqual(check_model.query_ids(source), ["P1", "P3"])

    def test_library_line_adds_lib_argument(self):
        model = pathlib.Path("model/pairing_p1.pv")
        source = "(* LIB pairing_lib.pvl *)\n(* QUERY P1 *)\nquery attacker(k).\n"
        self.assertEqual(check_model.proverif_command("proverif", model, source),
                         ["proverif", "-lib", str(pathlib.Path("model/pairing_lib.pvl")), str(model)])

    def test_no_library_line(self):
        model = pathlib.Path("model/messages.pv")
        self.assertEqual(check_model.proverif_command("proverif", model, "query attacker(k).\n"),
                         ["proverif", str(model)])

    def test_two_library_lines_rejected(self):
        source = "(* LIB a.pvl *)\n(* LIB b.pvl *)\n"
        with self.assertRaises(ValueError):
            check_model.proverif_command("proverif", pathlib.Path("m.pv"), source)

    def test_query_without_id_makes_counts_differ(self):
        # Two results, one ID: pairing by order would be unsafe, so it is a finding.
        text = fixture("proverif_all_true.txt").replace("== QUERY P3\n== QUERY P3\n", "== QUERY P3\n")
        findings = check_model.compare(text, EXPECTED_ALL_TRUE)
        self.assertTrue(any("unsafe" in f for f in findings), findings)


class MainTests(unittest.TestCase):
    def run_main(self, argv):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = check_model.main(argv)
        return code, out.getvalue()

    def test_check_mode_exit_codes(self):
        with tempfile.TemporaryDirectory() as tmp:
            expected = pathlib.Path(tmp) / "expected.json"
            expected.write_text(json.dumps(EXPECTED_ALL_TRUE), encoding="utf-8")
            code, _ = self.run_main(["check", str(expected), str(FIXTURES / "proverif_all_true.txt")])
            self.assertEqual(code, 0)
            code, out = self.run_main(["check", str(expected), str(FIXTURES / "proverif_one_false.txt")])
            self.assertEqual(code, 1)
            self.assertIn("M1", out)

    def test_bad_expected_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            for content in ["{not json", "[1, 2]", '{"P1": "yes"}', ""]:
                expected = pathlib.Path(tmp) / "expected.json"
                expected.write_text(content, encoding="utf-8")
                code, out = self.run_main(["check", str(expected), str(FIXTURES / "proverif_all_true.txt")])
                self.assertEqual(code, 1, content)
                self.assertTrue(out)

    def test_missing_files_and_usage(self):
        code, _ = self.run_main([])
        self.assertEqual(code, 2)
        code, out = self.run_main(["check", "/nonexistent/expected.json", "/nonexistent/log.txt"])
        self.assertEqual(code, 1)
        self.assertTrue(out)

    def test_run_mode_reports_missing_tool(self):
        with tempfile.TemporaryDirectory() as tmp:
            model = pathlib.Path(tmp) / "m.pv"
            model.write_text("(* QUERY P1 *)\nquery attacker(k).\n", encoding="utf-8")
            expected = pathlib.Path(tmp) / "expected.json"
            expected.write_text('{"P1": true}', encoding="utf-8")
            code, out = self.run_main(["run", "--proverif", "/nonexistent/proverif", "--log",
                                       str(pathlib.Path(tmp) / "run.log"), str(expected), str(model)])
            self.assertEqual(code, 1)
            self.assertIn("not found", out)


if __name__ == "__main__":
    unittest.main()
