"""Tests for scripts/check_baremetal_graph.py."""
import contextlib
import io
import pathlib
import sys
import unittest
from unittest import mock

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import check_baremetal_graph  # noqa: E402

CLEAN = """cairn-chunk v0.0.0 (/work/crates/cairn-chunk)
└── reed-solomon-erasure v6.0.0
    └── spin v0.9.9

cairn-primitives v0.0.0 (/work/crates/cairn-primitives)
├── aes v0.9.4
└── sha3 v0.11.0
"""
WITH_FRODO = CLEAN + """
cairn-pairing v0.0.0 (/work/crates/cairn-pairing)
└── frodo-kem-rs v0.1.0
"""


class ParseTests(unittest.TestCase):
    def test_clean_graph_has_no_frodo_crate(self):
        self.assertEqual(check_baremetal_graph.frodo_crates(CLEAN), [])

    def test_frodo_crate_is_found(self):
        self.assertEqual(check_baremetal_graph.frodo_crates(WITH_FRODO), ["frodo-kem-rs"])

    def test_name_match_is_on_crate_names_only(self):
        # A path that merely contains the word is not a crate name.
        text = "cairn-chunk v0.0.0 (/work/frodo_notes/crates/cairn-chunk)\n"
        self.assertEqual(check_baremetal_graph.frodo_crates(text), [])


class MainTests(unittest.TestCase):
    def run_main(self, returncode, stdout):
        done = mock.Mock(returncode=returncode, stdout=stdout, stderr="")
        out = io.StringIO()
        with mock.patch.object(check_baremetal_graph.subprocess, "run", return_value=done) as run, \
                contextlib.redirect_stdout(out):
            code = check_baremetal_graph.main([])
        return code, out.getvalue(), run

    def test_clean_graph_passes(self):
        code, _, run = self.run_main(0, CLEAN)
        self.assertEqual(code, 0)
        command = run.call_args.args[0]
        self.assertIsInstance(command, list)
        self.assertIn("--locked", command)
        self.assertIn("riscv32imac-unknown-none-elf", command)
        self.assertFalse(run.call_args.kwargs.get("shell", False))

    def test_frodo_in_graph_fails(self):
        code, out, _ = self.run_main(0, WITH_FRODO)
        self.assertEqual(code, 1)
        self.assertIn("frodo-kem-rs", out)

    def test_cargo_failure_fails(self):
        code, out, _ = self.run_main(101, "")
        self.assertEqual(code, 1)
        self.assertIn("cargo", out)

    def test_empty_output_fails(self):
        code, _, _ = self.run_main(0, "")
        self.assertEqual(code, 1)

    def test_missing_cargo_fails(self):
        out = io.StringIO()
        with mock.patch.object(check_baremetal_graph.subprocess, "run", side_effect=FileNotFoundError("cargo")), \
                contextlib.redirect_stdout(out):
            self.assertEqual(check_baremetal_graph.main([]), 1)


if __name__ == "__main__":
    unittest.main()
