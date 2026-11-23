"""Fail if the bare-metal dependency graph contains a frodo crate.

Usage: python3.11 scripts/check_baremetal_graph.py

Runs `cargo tree --target riscv32imac-unknown-none-elf -e normal,build
--workspace --exclude cairn-sim --locked` (an argument list, no shell) and
checks the crate names in its output. It asserts that the default feature set
keeps FrodoKEM out of the bare-metal graph (the `pairing-frodo` feature is off by
default). It does not guard R11 for the feature itself: the bare-metal build with
`--features pairing-frodo` (the vendored crate is `no_std` plus `alloc`) is a separate
line of `make verify`. Prints the offending crate names and exits 1 if any crate name contains
`frodo`, if cargo cannot be run, exits non-zero or prints no crates. Exits 0
otherwise. Never raises on malformed output.
"""
from __future__ import annotations

import re
import subprocess
import sys

COMMAND = ["cargo", "tree", "--target", "riscv32imac-unknown-none-elf", "-e", "normal,build",
           "--workspace", "--exclude", "cairn-sim", "--exclude", "cairn-accept",
           "--exclude", "cairn-wallet-demo", "--locked"]
TIMEOUT_S = 300
# A cargo tree line: tree drawing characters, then `name vVERSION ...`.
CRATE_LINE_RE = re.compile(r"^[\s│├└─|`+\\-]*([A-Za-z0-9_][A-Za-z0-9_-]*) v[0-9]")


def crate_names(tree_text: str) -> list[str]:
    return [m.group(1) for m in map(CRATE_LINE_RE.match, tree_text.splitlines()) if m]


def frodo_crates(tree_text: str) -> list[str]:
    """Distinct crate names in `cargo tree` output that contain `frodo`, in order."""
    found: list[str] = []
    for name in crate_names(tree_text):
        if "frodo" in name.lower() and name not in found:
            found.append(name)
    return found


def main(argv: list[str]) -> int:
    if argv:
        print(__doc__)
        return 2
    try:
        done = subprocess.run(COMMAND, capture_output=True, text=True, errors="replace",
                              timeout=TIMEOUT_S, check=False)
    except (OSError, subprocess.TimeoutExpired) as error:
        print(f"bare-metal graph: cannot run cargo tree: {error}")
        return 1
    if done.returncode != 0:
        print(f"bare-metal graph: cargo tree exited with status {done.returncode}")
        print(done.stderr.strip())
        return 1
    if not crate_names(done.stdout):
        print("bare-metal graph: cargo tree printed no crates")
        return 1
    bad = frodo_crates(done.stdout)
    if bad:
        print("bare-metal graph: frodo crate in the graph: " + ", ".join(bad))
        return 1
    print(f"bare-metal graph: {len(crate_names(done.stdout))} crates, none named frodo")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
