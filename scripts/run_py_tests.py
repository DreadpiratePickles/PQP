"""Run the Python unit tests and fail if none are found.

Usage: python3.11 scripts/run_py_tests.py [directory]

`unittest discover` exits 0 when it finds no tests (for example after the test
files are renamed), which would let the gate pass with nothing checked. This
wrapper counts the discovered tests first and exits 1 when the count is zero.
The default directory is scripts/tests.
"""
from __future__ import annotations

import pathlib
import sys
import unittest

DEFAULT_DIR = pathlib.Path(__file__).resolve().parent / "tests"


def run(directory: pathlib.Path) -> int:
    if not directory.is_dir():
        print(f"no test directory: {directory}")
        return 1
    try:
        suite = unittest.TestLoader().discover(str(directory.resolve()))
    except ImportError as error:
        print(f"test discovery failed: {error}")
        return 1
    count = suite.countTestCases()
    if count == 0:
        print(f"no tests found in {directory}: refusing to pass with zero tests")
        return 1
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    return 0 if result.wasSuccessful() else 1


def main(argv: list[str]) -> int:
    if len(argv) > 1:
        print("usage: run_py_tests.py [directory]")
        return 2
    return run(pathlib.Path(argv[0]) if argv else DEFAULT_DIR)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
