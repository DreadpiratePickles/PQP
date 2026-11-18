"""Tests for scripts/check_protected.py, the frozen-file hash manifest check."""
import contextlib
import hashlib
import io
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import check_protected  # noqa: E402

VECTORS = "crates/cairn-primitives/tests/vectors"


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class Tree:
    """A temporary repository root with a manifest built from its files."""

    def __init__(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self._tmp.name)

    def close(self):
        self._tmp.cleanup()

    def write(self, rel, data: bytes):
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return path

    def manifest(self, rels, text=None):
        lines = [f"{sha((self.root / r).read_bytes())}  {r}" for r in rels]
        (self.root / "protected.sha256").write_text(text if text is not None else "\n".join(lines) + "\n")
        return self.root / "protected.sha256"


def codes(findings):
    return sorted(f.code for f in findings)


class CheckProtectedTests(unittest.TestCase):
    def setUp(self):
        self.tree = Tree()
        self.addCleanup(self.tree.close)
        self.tree.write("docs/spec/spec.md", b"frozen\n")
        self.tree.write(f"{VECTORS}/a.json", b"{}")
        self.rels = ["docs/spec/spec.md", f"{VECTORS}/a.json"]

    def check(self):
        return check_protected.check(self.tree.root / "protected.sha256")

    def test_matching_manifest_passes(self):
        self.tree.manifest(self.rels)
        self.assertEqual(self.check(), [])

    def test_appended_byte_is_changed(self):
        self.tree.manifest(self.rels)
        with open(self.tree.root / f"{VECTORS}/a.json", "ab") as handle:
            handle.write(b"\n")
        found = self.check()
        self.assertEqual(codes(found), ["changed"])
        self.assertIn("a.json", found[0].message)

    def test_deleted_file_is_missing(self):
        self.tree.manifest(self.rels)
        (self.tree.root / "docs/spec/spec.md").unlink()
        self.assertEqual(codes(self.check()), ["missing"])

    def test_vector_file_not_in_manifest_is_unlisted(self):
        self.tree.manifest(self.rels)
        self.tree.write(f"{VECTORS}/new.json", b"[]")
        self.tree.write(f"{VECTORS}/sub/deeper.json", b"[]")
        found = self.check()
        self.assertEqual(codes(found), ["unlisted", "unlisted"])

    def test_non_json_files_in_vector_dir_are_not_data_files(self):
        self.tree.manifest(self.rels)
        self.tree.write(f"{VECTORS}/SOURCE.md", b"notes")
        self.tree.write(f"{VECTORS}/extract/script.py", b"print()")
        self.assertEqual(self.check(), [])

    def test_missing_manifest_is_a_finding(self):
        self.assertEqual(codes(self.check()), ["manifest_missing"])

    def test_malformed_lines_are_findings_not_crashes(self):
        self.tree.manifest(self.rels, text="nonsense\n" + "z" * 64 + "  docs/spec/spec.md\n")
        found = self.check()
        self.assertIn("malformed_line", codes(found))

    def test_path_outside_the_root_is_refused(self):
        self.tree.manifest(self.rels, text=f"{'0' * 64}  ../outside\n{'0' * 64}  /etc/passwd\n")
        self.assertEqual(codes(self.check()).count("bad_path"), 2)

    def test_listing_a_directory_is_missing_not_a_crash(self):
        self.tree.manifest(self.rels, text=f"{'0' * 64}  docs\n")
        self.assertIn("missing", codes(self.check()))

    def test_duplicate_entry_is_a_finding(self):
        self.tree.manifest(self.rels + [self.rels[0]])
        self.assertIn("duplicate", codes(self.check()))

    def test_uppercase_hash_is_accepted(self):
        digest = sha(b"frozen\n").upper()
        self.tree.manifest([], text=f"{digest}  docs/spec/spec.md\n")
        self.assertEqual(codes(self.check()), ["unlisted"])  # only the vector file is unlisted

    def test_binary_marker_form_is_accepted(self):
        digest = sha(b"frozen\n")
        self.tree.manifest([], text=f"{digest} *docs/spec/spec.md\n")
        self.assertEqual(codes(self.check()), ["unlisted"])

    def test_non_utf8_manifest_does_not_crash(self):
        (self.tree.root / "protected.sha256").write_bytes(b"\xff\xfe\x00")
        self.assertNotEqual(self.check(), [])


class MainTests(unittest.TestCase):
    def run_main(self, args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            status = check_protected.main(args)
        return status, out.getvalue()

    def test_pass_and_fail_exit_codes(self):
        tree = Tree()
        self.addCleanup(tree.close)
        tree.write("f.txt", b"x")
        manifest = tree.manifest(["f.txt"])
        self.assertEqual(self.run_main([str(manifest)]), (0, ""))
        tree.write("f.txt", b"y")
        status, out = self.run_main([str(manifest)])
        self.assertEqual(status, 1)
        self.assertRegex(out, r"protected\.sha256:1 changed f\.txt")

    def test_usage(self):
        self.assertEqual(self.run_main([])[0], 2)


if __name__ == "__main__":
    unittest.main()
