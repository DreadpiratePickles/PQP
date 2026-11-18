"""Task 2d, Minor 10: an unreadable vector directory is an error, not "no vector files"."""
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import check_protected  # noqa: E402

VECTORS = "crates/cairn-primitives/tests/vectors"


class UnreadableVectorDirectoryTests(unittest.TestCase):
    def tree(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = pathlib.Path(temp.name)
        (root / VECTORS / "nested").mkdir(parents=True)
        (root / "protected.sha256").write_text("")
        return root

    def test_unreadable_vector_directory_is_a_finding(self):
        root = self.tree()
        (root / VECTORS / "nested" / "hidden.json").write_text("{}")
        (root / VECTORS / "nested").chmod(0o000)
        self.addCleanup((root / VECTORS / "nested").chmod, 0o755)
        findings = check_protected.check(root / "protected.sha256")
        self.assertIn("unreadable", {f.code for f in findings}, findings)
        self.assertNotEqual(check_protected.main([str(root / "protected.sha256")]), 0)

    def test_readable_directory_with_an_unlisted_vector_is_still_unlisted(self):
        root = self.tree()
        (root / VECTORS / "nested" / "v.json").write_text("{}")
        codes = {f.code for f in check_protected.check(root / "protected.sha256")}
        self.assertEqual(codes, {"unlisted"})

    def test_missing_vector_directory_is_not_an_error(self):
        root = self.tree()
        (root / VECTORS / "nested").rmdir()
        (root / VECTORS).rmdir()
        self.assertEqual(check_protected.check(root / "protected.sha256"), [])


if __name__ == "__main__":
    unittest.main()
