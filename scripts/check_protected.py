"""Check the hash manifest of frozen files.

Usage: python3.11 scripts/check_protected.py <manifest>

The manifest is in `shasum -a 256` format (`<hash>  <path>`), paths relative to
the manifest's directory. Prints one line per finding as `manifest:line code
message` and exits 1 if there is any finding. Codes:

  changed          a listed file's SHA-256 differs from the manifest
  missing          a listed file does not exist or cannot be read as a file
  unlisted         a vector data file (*.json under VECTOR_DIR) is not in the manifest
  malformed_line   a manifest line is not `<64 hex digits>  <path>`
  bad_path         a manifest path is absolute or leaves the manifest's directory
  duplicate        a path is listed twice
  manifest_missing the manifest itself cannot be read

Never raises on malformed input. Changing a listed file means changing the
manifest in the same commit; that is what a reviewer looks for.
"""
from __future__ import annotations

import hashlib
import pathlib
import re
import sys
from dataclasses import dataclass

VECTOR_DIR = "crates/cairn-primitives/tests/vectors"
LINE_RE = re.compile(r"^([0-9a-fA-F]{64}) [ *](.+)$")


@dataclass(frozen=True)
class Finding:
    line: int  # 1-based line in the manifest
    code: str
    message: str


def _sha256_of(path: pathlib.Path) -> str | None:
    try:
        return hashlib.sha256(path.read_bytes()).hexdigest()
    except OSError:
        return None


def _inside(root: pathlib.Path, rel: str) -> pathlib.Path | None:
    """Resolve `rel` under `root`, or None if it is absolute or escapes `root`."""
    if rel.startswith("/") or rel.startswith("\\") or re.match(r"^[A-Za-z]:", rel):
        return None
    target = (root / rel).resolve()
    try:
        target.relative_to(root.resolve())
    except ValueError:
        return None
    return target


def check(manifest: pathlib.Path) -> list[Finding]:
    try:
        text = manifest.read_bytes().decode("utf-8")
    except (OSError, UnicodeDecodeError) as error:
        reason = getattr(error, "strerror", None) or getattr(error, "reason", None) or str(error)
        return [Finding(1, "manifest_missing", f"cannot read manifest: {reason}")]
    root = manifest.parent
    findings: list[Finding] = []
    listed: set[pathlib.Path] = set()
    seen: dict[str, int] = {}
    for number, raw in enumerate(text.splitlines(), start=1):
        if not raw.strip():
            continue
        match = LINE_RE.match(raw)
        if match is None:
            findings.append(Finding(number, "malformed_line", "expected '<sha256>  <path>'"))
            continue
        digest, rel = match.group(1).lower(), match.group(2)
        target = _inside(root, rel)
        if target is None:
            findings.append(Finding(number, "bad_path", f"{rel} is not a path inside the repository"))
            continue
        if rel in seen:
            findings.append(Finding(number, "duplicate", f"{rel} already listed on line {seen[rel]}"))
            continue
        seen[rel] = number
        listed.add(target)
        actual = _sha256_of(target)
        if actual is None:
            findings.append(Finding(number, "missing", f"{rel} is missing or unreadable"))
        elif actual != digest:
            findings.append(Finding(number, "changed", f"{rel} has SHA-256 {actual}, manifest says {digest}"))
    vector_dir = root / VECTOR_DIR
    try:
        present = sorted(p for p in vector_dir.rglob("*.json") if p.is_file())
    except OSError:
        present = []
    for path in present:
        if path.resolve() not in listed:
            findings.append(
                Finding(1, "unlisted", f"{path.relative_to(root).as_posix()} is a vector data file not in the manifest")
            )
    return sorted(findings, key=lambda f: (f.line, f.code, f.message))


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print("usage: check_protected.py <manifest>")
        return 2
    manifest = pathlib.Path(argv[0])
    findings = check(manifest)
    for finding in findings:
        print(f"{manifest.name}:{finding.line} {finding.code} {finding.message}")
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
