"""The host-only crates the entropy-site check skips (decision of 2026-11-22).

`scripts/check_entropy_sites.py` skips the crates named in `HOST_ONLY_CRATES`. That list
must be exactly the crates the Makefile's bare-metal `cargo build --workspace` line passes
to `--exclude`, so a crate is skipped only while it never builds for the node. A second
`impl Entropy` in any other crate still fails.
"""
import pathlib
import re
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE.parent))

import check_entropy_sites as ces  # noqa: E402

IMPL = "impl<E: Entropy> Entropy for CheckedEntropy<E> {\n    fn fill(&mut self) {}\n}\n"
SECOND = "pub struct Seeded;\nimpl Entropy for Seeded {\n    fn fill(&mut self) {}\n}\n"
BARE_METAL = "riscv32imac-unknown-none-elf"


def bare_metal_excludes(makefile: str) -> list[str]:
    """The `--exclude` crates of the one bare-metal `cargo build --workspace` line."""
    lines = [
        line for line in makefile.splitlines()
        if re.search(r"\bcargo build\b", line) and "--workspace" in line and BARE_METAL in line
    ]
    if len(lines) != 1:
        raise AssertionError(f"expected one bare-metal `cargo build --workspace` line, found {len(lines)}")
    return re.findall(r"--exclude[ =](\S+)", lines[0])


def check(files):
    with tempfile.TemporaryDirectory() as tmp:
        root = pathlib.Path(tmp)
        for rel, text in files.items():
            path = root / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        return ces.check(root)


class HostOnlyListTests(unittest.TestCase):
    def test_list_equals_the_makefile_bare_metal_excludes(self):
        makefile = (ROOT / "Makefile").read_text(encoding="utf-8")
        excludes = bare_metal_excludes(makefile)
        self.assertTrue(excludes, "the bare-metal line excludes no crate")
        self.assertEqual(sorted(ces.HOST_ONLY_CRATES), sorted(excludes))
        self.assertEqual(len(set(ces.HOST_ONLY_CRATES)), len(ces.HOST_ONLY_CRATES))

    def test_the_parser_reads_the_excludes(self):
        text = "x:\n\tcargo build --workspace --exclude a --exclude b --target " + BARE_METAL + " --locked\n"
        self.assertEqual(bare_metal_excludes(text), ["a", "b"])
        with self.assertRaises(AssertionError):
            bare_metal_excludes("x:\n\tcargo build -p a --target " + BARE_METAL + "\n")

    def test_an_impl_in_a_host_only_crate_is_skipped(self):
        for crate in ces.HOST_ONLY_CRATES:
            files = {"crates/prim/src/entropy.rs": IMPL, f"crates/{crate}/src/driver.rs": SECOND}
            self.assertEqual(check(files), [], crate)

    def test_a_second_impl_in_any_other_crate_still_fails(self):
        others = ["prim", "cairn-core", "cairn-store", "cairn-primitives", "cairn-simulator",
                  "cairn-accept-x", "sim", "accept"]
        for crate in others:
            files = {"crates/prim/src/entropy.rs": IMPL, f"crates/{crate}/src/other.rs": SECOND}
            findings = check(files)
            self.assertTrue(
                any("expected exactly one non-test `impl ... Entropy for`, found 2" in f for f in findings),
                (crate, findings),
            )

    def test_the_real_tree_has_exactly_one_site(self):
        self.assertEqual(ces.check(ROOT), [])


if __name__ == "__main__":
    unittest.main()
