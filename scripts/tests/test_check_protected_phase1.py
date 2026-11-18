"""Phase 1 hardening tests for scripts/check_protected.py (N-1, N-3)."""
import contextlib
import hashlib
import io
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE.parent))

import check_protected  # noqa: E402

REQUIRED = list(check_protected.CORE_REQUIRED)


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class Phase1Tests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = pathlib.Path(tmp.name)
        for rel in REQUIRED:
            path = self.root / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(rel.encode())

    def manifest(self, rels, extra=""):
        text = "".join(f"{sha(r.encode())}  {r}\n" for r in rels) + extra
        path = self.root / "protected.sha256"
        path.write_text(text, encoding="utf-8")
        return path

    def codes(self, path, require_core=True):
        return sorted(f.code for f in check_protected.check(path, require_core=require_core))

    def test_nul_in_manifest_path_is_bad_path(self):
        path = self.manifest(REQUIRED, extra=f"{'0' * 64}  docs/a\x00b.md\n")
        self.assertEqual(self.codes(path), ["bad_path"])
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = check_protected.main(["--require-core", str(path)])
        self.assertEqual(code, 1)
        self.assertIn("bad_path", out.getvalue())

    def test_required_entries_cannot_be_removed(self):
        for gone in REQUIRED:
            with self.subTest(gone=gone):
                path = self.manifest([r for r in REQUIRED if r != gone])
                found = check_protected.check(path, require_core=True)
                self.assertEqual([f.code for f in found], ["required_missing"])
                self.assertIn(gone, found[0].message)
        self.assertEqual(self.codes(self.manifest(REQUIRED)), [])

    def test_empty_manifest_fails(self):
        path = self.manifest([])
        self.assertIn("required_missing", self.codes(path))
        self.assertEqual(check_protected.main(["--require-core", str(path)]), 1)

    def test_real_manifest_passes(self):
        self.assertEqual(self.codes(ROOT / "protected.sha256"), [])
        self.assertEqual(check_protected.main(["--require-core", str(ROOT / "protected.sha256")]), 0)


if __name__ == "__main__":
    unittest.main()
