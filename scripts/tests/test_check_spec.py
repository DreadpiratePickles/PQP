"""Tests for scripts/check_spec.py, the deterministic specification lint."""
import contextlib
import io
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import check_spec  # noqa: E402

FIXTURES = HERE / "fixtures"


def codes(text):
    return [f.code for f in check_spec.check(text)]


def fixture(name):
    return (FIXTURES / name).read_text(encoding="utf-8")


class CheckSpecTests(unittest.TestCase):
    def test_good_spec_passes(self):
        self.assertEqual(check_spec.check(fixture("spec_good.md")), [])

    def test_frame_table_sum_mismatch(self):
        self.assertIn("frame_sum", codes(fixture("spec_bad_sum.md")))

    def test_duplicate_label(self):
        self.assertIn("label_duplicate", codes(fixture("spec_duplicate_label.md")))

    def test_unregistered_label(self):
        self.assertEqual(codes(fixture("spec_unregistered_label.md")), ["label_unregistered"])

    def test_missing_requirement(self):
        self.assertIn("requirement_unverified", codes(fixture("spec_missing_requirement.md")))

    def test_stray_tbd(self):
        self.assertIn("placeholder", codes(fixture("spec_stray_tbd.md")))

    def test_tbd_allowed_in_section_15(self):
        self.assertNotIn("placeholder", codes(fixture("spec_good.md")))

    def test_missing_total_line(self):
        text = fixture("spec_good.md").replace("Total: 21\n", "")
        self.assertIn("frame_sum", codes(text))

    def test_non_integer_bytes_cell(self):
        text = fixture("spec_good.md").replace("| counter | 4 |", "| counter | four |")
        self.assertIn("frame_sum", codes(text))

    def test_missing_requirement_row(self):
        text = fixture("spec_good.md").replace("| R12 | test_r12 |\n", "")
        self.assertIn("requirement_unverified", codes(text))

    def test_empty_file_does_not_crash(self):
        found = codes("")
        self.assertEqual(found, ["requirement_unverified"] * 12)

    def test_ragged_table_rows_do_not_crash(self):
        text = fixture("spec_good.md").replace("| counter | 4 |", "| counter |").replace(
            "| R3 | test_r3 |", "| R3 | a | b | c |"
        )
        found = codes(text)
        self.assertIn("frame_sum", found)
        self.assertNotIn("requirement_unverified", found)

    def test_whole_word_placeholder_only(self):
        text = fixture("spec_good.md").replace("Plain text.", "TBDX and xTODO are fine; TODO is not.")
        self.assertEqual(codes(text).count("placeholder"), 1)

    def test_overlong_total_is_a_finding_not_a_crash(self):
        text = fixture("spec_good.md").replace("Total: 21", "Total: " + "9" * 5000)
        self.assertIn("frame_sum", codes(text))

    def test_overlong_bytes_cell_is_a_finding_not_a_crash(self):
        text = fixture("spec_good.md").replace("| counter | 4 |", "| counter | " + "9" * 5000 + " |")
        self.assertIn("frame_sum", codes(text))

    def test_overlong_section_number_is_not_a_section(self):
        text = fixture("spec_good.md").replace("## §15 Deferred", "## §" + "9" * 5000 + " Deferred")
        found = codes(text)  # §15 no longer exists, so its TBD is now a stray placeholder
        self.assertIn("placeholder", found)

    def test_non_ascii_digits_are_not_integers(self):
        text = fixture("spec_good.md").replace("| counter | 4 |", "| counter | \u0664 |")
        self.assertIn("frame_sum", codes(text))

    def test_message_frame_total_must_be_21(self):
        found = check_spec.check(fixture("spec_r1_wrong_total.md"))
        self.assertEqual([f.code for f in found], ["frame_r1"])  # the sum is consistent, the value is wrong

    def test_message_frame_table_must_exist(self):
        found = codes(fixture("spec_r1_no_message_table.md"))
        self.assertEqual(found, ["frame_r1"])

    def test_message_frame_with_no_total_line_is_r1_too(self):
        text = fixture("spec_good.md").replace("Total: 21\n", "")
        self.assertIn("frame_r1", codes(text))

    def test_message_entry_frame_is_not_the_message_frame(self):
        text = fixture("spec_good.md").replace(
            "Total: 21\n", "Total: 21\n\n#### Frame: message entry\n\n| Field | Bytes |\n|---|---|\n| key | 32 |\n\nTotal: 32\n"
        )
        self.assertEqual(codes(text), [])

    def test_uppercase_suffix_is_a_malformed_label_not_the_registered_one(self):
        self.assertEqual(codes(fixture("spec_label_malformed_case.md")), ["label_malformed"])

    def test_uppercase_label_is_malformed(self):
        self.assertEqual(codes(fixture("spec_label_malformed_upper.md")), ["label_malformed"])

    def test_label_followed_by_ordinary_punctuation_is_fine(self):
        self.assertEqual(codes(fixture("spec_label_punctuation.md")), [])

    def test_malformed_label_in_registry_is_flagged(self):
        text = fixture("spec_good.md").replace("| cairn/v1/tag | tag key |", "| cairn/v1/tagX | tag key |")
        self.assertIn("label_malformed", codes(text))

    def test_bare_prefix_is_not_a_label(self):
        text = fixture("spec_good.md").replace("Plain text.", "Pattern `^cairn/v1/[a-z0-9/_-]+$` and cairn/v1/ alone.")
        self.assertEqual(codes(text), [])

    def test_verified_by_placeholder_is_unverified(self):
        self.assertEqual(codes(fixture("spec_verified_placeholder.md")), ["requirement_unverified"])

    def test_every_listed_placeholder_is_unverified(self):
        for cell in ["", "-", "--", "---", "n/a", "N/A", "none", "None", "TBD", "TODO", "?", "`n/a`", "**none**"]:
            text = fixture("spec_good.md").replace("| R7 | test_r7 |", f"| R7 | {cell} |")
            # TBD and TODO also trip the separate placeholder rule outside section 15.
            self.assertIn("requirement_unverified", codes(text), repr(cell))
            self.assertEqual(set(codes(text)) - {"placeholder"}, {"requirement_unverified"}, repr(cell))

    def test_real_verified_by_text_is_not_a_placeholder(self):
        for cell in ["test_r7", "Phase 1 test, n/a before that", "none of the above is a test"]:
            text = fixture("spec_good.md").replace("| R7 | test_r7 |", f"| R7 | {cell} |")
            self.assertEqual(codes(text), [], repr(cell))


class MainTests(unittest.TestCase):
    def run_main(self, directory):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            status = check_spec.main([str(directory)])
        return status, out.getvalue()

    def test_missing_directory_fails(self):
        status, out = self.run_main(HERE / "no_such_dir")
        self.assertEqual(status, 1)
        self.assertIn("no specification files found in", out)

    def test_directory_without_markdown_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            status, out = self.run_main(tmp)
        self.assertEqual(status, 1)
        self.assertIn("no specification files found in", out)

    def test_good_directory_passes(self):
        with tempfile.TemporaryDirectory() as tmp:
            (pathlib.Path(tmp) / "spec.md").write_text(fixture("spec_good.md"), encoding="utf-8")
            status, out = self.run_main(tmp)
        self.assertEqual((status, out), (0, ""))

    def test_findings_are_printed_and_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            (pathlib.Path(tmp) / "spec.md").write_text(fixture("spec_bad_sum.md"), encoding="utf-8")
            status, out = self.run_main(tmp)
        self.assertEqual(status, 1)
        self.assertRegex(out, r"spec\.md:\d+ frame_sum ")

    def test_undecodable_file_reports_not_crashes(self):
        with tempfile.TemporaryDirectory() as tmp:
            (pathlib.Path(tmp) / "spec.md").write_bytes(b"\xff\xfe\x00bad")
            status, out = self.run_main(tmp)
        self.assertEqual(status, 1)
        self.assertIn("not_utf8", out)


if __name__ == "__main__":
    unittest.main()
