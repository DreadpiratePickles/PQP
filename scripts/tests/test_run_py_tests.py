"""Tests for scripts/run_py_tests.py, the zero-tests guard."""
import contextlib
import io
import pathlib
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import run_py_tests  # noqa: E402


def run_quietly(directory):
    out = io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
        status = run_py_tests.run(pathlib.Path(directory))
    return status, out.getvalue()


class RunPyTestsTests(unittest.TestCase):
    def test_empty_directory_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            status, out = run_quietly(tmp)
        self.assertEqual(status, 1)
        self.assertIn("zero tests", out)

    def test_missing_directory_fails(self):
        status, out = run_quietly(HERE / "no_such_dir")
        self.assertEqual(status, 1)
        self.assertIn("no test directory", out)

    def test_directory_with_a_passing_test_passes(self):
        with tempfile.TemporaryDirectory() as tmp:
            (pathlib.Path(tmp) / "test_ok.py").write_text(
                "import unittest\nclass T(unittest.TestCase):\n    def test_ok(self):\n        pass\n"
            )
            status, _ = run_quietly(tmp)
        self.assertEqual(status, 0)

    def test_directory_with_a_failing_test_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            (pathlib.Path(tmp) / "test_bad.py").write_text(
                "import unittest\nclass T(unittest.TestCase):\n    def test_bad(self):\n        self.fail('x')\n"
            )
            status, _ = run_quietly(tmp)
        self.assertEqual(status, 1)

    def test_renamed_test_file_is_not_discovered_and_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            (pathlib.Path(tmp) / "check_ok.py").write_text(
                "import unittest\nclass T(unittest.TestCase):\n    def test_ok(self):\n        pass\n"
            )
            status, _ = run_quietly(tmp)
        self.assertEqual(status, 1)


if __name__ == "__main__":
    unittest.main()
