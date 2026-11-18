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


COUNTED = {"P1": {"expect": True, "count": {"example_a.pv": 1}},
           "P3": {"expect": True, "count": {"example_a.pv": 2}},
           "M1": {"expect": True, "count": {"example_b.pv": 1}}}


class CountAndFileTests(unittest.TestCase):
    def test_counts_match(self):
        self.assertEqual(check_model.compare(fixture("proverif_all_true.txt"), COUNTED), [])

    def test_one_sub_query_fewer_than_recorded(self):
        # One P3 sub-query dropped with its marker and its result: still all "true".
        text = fixture("proverif_all_true.txt").replace("== QUERY P3\n== QUERY P3\n", "== QUERY P3\n")
        text = text.replace("Query event(RPromoted(x_1)) ==> event(IDone(x_1)) is true.\n", "")
        text = text.replace("RESULT event(RPromoted(x_1)) ==> event(IDone(x_1)) is true.\n", "")
        findings = check_model.compare(text, COUNTED)
        self.assertEqual(len(findings), 1, findings)
        self.assertIn("P3", findings[0])
        self.assertIn("example_a.pv", findings[0])

    def test_missing_file(self):
        # example_b.pv absent from the output; M1 has no other file.
        text = fixture("proverif_all_true.txt")
        text = text[: text.index("== MODEL model/example_b.pv")]
        findings = check_model.compare(text, COUNTED)
        self.assertTrue(any("example_b.pv" in f for f in findings), findings)

    def test_missing_file_when_id_is_in_another_file(self):
        # P3 also recorded in example_c.pv, which is absent: P3 must not pass on example_a.pv alone.
        expected = dict(COUNTED, P3={"expect": True, "count": {"example_a.pv": 2, "example_c.pv": 2}})
        findings = check_model.compare(fixture("proverif_all_true.txt"), expected)
        self.assertEqual(len(findings), 1, findings)
        self.assertIn("example_c.pv", findings[0])

    def test_id_absent_from_every_file(self):
        expected = dict(COUNTED, H1a={"expect": True, "count": {"example_d.pv": 2}})
        findings = check_model.compare(fixture("proverif_all_true.txt"), expected)
        self.assertTrue(any("H1a" in f for f in findings), findings)

    def test_error_marker_is_finding(self):
        text = fixture("proverif_all_true.txt") + "== ERROR model/example_c.pv: cannot read model\n"
        findings = check_model.compare(text, COUNTED)
        self.assertEqual(len(findings), 1, findings)
        self.assertIn("example_c.pv", findings[0])

    def test_run_models_missing_file_is_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            log, _ = check_model.run_models("/nonexistent/proverif", [pathlib.Path(tmp) / "gone.pv"], 5)
            findings = check_model.compare(log, {"P1": {"expect": True, "count": {"gone.pv": 1}}})
            self.assertTrue(any("gone.pv" in f and "cannot read" in f for f in findings), findings)

    def test_run_models_tool_failure_is_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            model = pathlib.Path(tmp) / "m.pv"
            model.write_text("(* QUERY P1 *)\nquery attacker(k).\n", encoding="utf-8")
            log, _ = check_model.run_models("/nonexistent/proverif", [model], 5)
            self.assertIn("== ERROR", log)

    def test_load_expected_shape(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = pathlib.Path(tmp) / "expected.json"
            for content in ['{"P1": true}', '{"P1": {"expect": true}}', '{"P1": {"expect": true, "count": {}}}',
                            '{"P1": {"expect": "true", "count": {"a.pv": 1}}}',
                            '{"P1": {"expect": true, "count": {"a.pv": 0}}}']:
                path.write_text(content, encoding="utf-8")
                data, error = check_model.load_expected(path)
                self.assertIsNone(data, content)
                self.assertTrue(error)
            path.write_text(json.dumps(COUNTED), encoding="utf-8")
            data, error = check_model.load_expected(path)
            self.assertEqual(data, COUNTED)


class ResultsTableTests(unittest.TestCase):
    def test_one_line_per_file_and_id(self):
        text = fixture("proverif_all_true.txt") + "== SECONDS model/example_b.pv 0.2\n"
        self.assertEqual(check_model.results_table(text).splitlines(), [
            "example_a.pv P1 true - s",
            "example_a.pv P3 true,true - s",
            "example_b.pv M1 true 0.2 s"])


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
            expected.write_text(json.dumps(COUNTED), encoding="utf-8")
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
            expected.write_text('{"P1": {"expect": true, "count": {"m.pv": 1}}}', encoding="utf-8")
            code, out = self.run_main(["run", "--proverif", "/nonexistent/proverif", "--log",
                                       str(pathlib.Path(tmp) / "run.log"), str(expected), str(model)])
            self.assertEqual(code, 1)
            self.assertIn("not found", out)


if __name__ == "__main__":
    unittest.main()
