"""Phase 1 additions to the specification lint tests (T2a of the Phase 0 review)."""
import pathlib
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import check_spec  # noqa: E402

FIXTURES = HERE / "fixtures"


def codes(text):
    return [f.code for f in check_spec.check(text)]


def good():
    return (FIXTURES / "spec_good.md").read_text(encoding="utf-8")


class SpecLintPhase1Tests(unittest.TestCase):
    def test_backticked_label_is_found(self):
        unregistered = good().replace("Plain text.", "Use `cairn/v1/zzz` here.")
        self.assertEqual(codes(unregistered), ["label_unregistered"])
        registered = good().replace("Plain text.", "Use `cairn/v1/msg` here.")
        self.assertEqual(codes(registered), [])
        duplicate = good().replace("| cairn/v1/tag | tag key |", "| `cairn/v1/msg` | again |")
        self.assertIn("label_duplicate", codes(duplicate))

    def test_r01_is_not_r1(self):
        text = good().replace("| R1 | test_r1 |", "| R01 | test_r1 |")
        found = check_spec.check(text)
        self.assertTrue(any(f.code == "requirement_unverified" and "R1 " in f.message for f in found))

    def test_heading_without_space_before_section_sign(self):
        text = good().replace("## §3 Label registry", "##§3 Label registry")
        self.assertEqual(codes(text), [])
        text = good().replace("## §15 Deferred", "##§15 Deferred")
        self.assertEqual(codes(text), [])

    def test_h1_after_section_15_ends_section_15(self):
        # Section 15 exempts TBD; an H1 after it starts a new part, so the
        # placeholder there is reported.
        text = good() + "\n# Appendix\n\nTBD: more text.\n"
        self.assertIn("placeholder", codes(text))
        # A TBD still inside section 15 (before the H1) stays exempt.
        self.assertNotIn("placeholder", codes(good() + "\nTBD: more.\n"))
        # and a placeholder before section 15 is still caught
        early = good().replace("Plain text.", "TBD: early.")
        self.assertIn("placeholder", codes(early))

    def test_dash_only_data_row_is_kept(self):
        # The separator row directly under the header is dropped, so the good
        # fixture passes. A dash-only row anywhere else is a data row, not a
        # separator, so it is reported instead of being silently dropped.
        self.assertEqual(codes(good()), [])
        text = good().replace("| tag | 16 |", "| tag | 16 |\n| - | - |")
        self.assertIn("frame_sum", codes(text))


if __name__ == "__main__":
    unittest.main()
