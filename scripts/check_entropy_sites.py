"""Fail unless randomness enters the node at exactly one place (threat T7).

Usage: python3.11 scripts/check_entropy_sites.py [repository_root]

Scans `crates/*/src/**/*.rs` (comments, string literals and `#[cfg(test)]` items are
ignored) and checks:

  1. exactly one non-test `impl ... Entropy for <type>`, and that type is `CheckedEntropy`
     (so every draw passes the stuck-source check);
  2. `CheckedEntropy::new(` is called nowhere while `crates/cairn-core` does not exist, and
     exactly once, in `crates/cairn-core/src/node.rs`, once it does.

Fails closed: a missing `crates` directory, no source files, an unreadable or non-UTF-8
file, an unbalanced `#[cfg(test)]` block or an unsupported `cfg(... test ...)` form is a
finding, not a pass. Prints one line per finding and exits 1 on any finding, 0 when clean,
2 on a usage error. Never raises on malformed input; no subprocess is started.
"""
from __future__ import annotations

import pathlib
import re
import sys

IMPL_RE = re.compile(r"\bimpl\b[^{};]*?(?<!\w)Entropy\s+for\s+([A-Za-z_][A-Za-z0-9_]*)")
CALL_RE = re.compile(r"\bCheckedEntropy\s*(?:::\s*<[^>]*>\s*)?::\s*new\s*\(")
CFG_TEST_RE = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
CFG_ALL_TEST_RE = re.compile(r"#\s*\[\s*cfg\s*\(\s*all\s*\(\s*test\b")
CFG_ANY_TEST_WORD_RE = re.compile(r"#\s*\[\s*cfg(?:_attr)?\s*\([^\]]*\btest\b")
CORE_NODE = "crates/cairn-core/src/node.rs"
REQUIRED_TYPE = "CheckedEntropy"


class ScanError(Exception):
    """The source cannot be analysed reliably."""


def blank_noise(src: str) -> str:
    """Replace comments and string and char literals by spaces, keeping newlines and braces' positions."""
    out: list[str] = []
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        two = src[i:i + 2]
        if two == "//":
            j = src.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif two == "/*":
            depth, j = 1, i + 2
            while j < n and depth:
                if src.startswith("/*", j):
                    depth += 1
                    j += 2
                elif src.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            if depth:
                raise ScanError("unterminated block comment")
            out.append("".join(ch if ch == "\n" else " " for ch in src[i:j]))
            i = j
        elif c == "r" and re.match(r"r#*\"", src[i:i + 40]) and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            hashes = len(re.match(r"r(#*)\"", src[i:]).group(1))
            end = src.find('"' + "#" * hashes, i)
            if end < 0:
                raise ScanError("unterminated raw string")
            j = end + 1 + hashes
            out.append("".join(ch if ch == "\n" else " " for ch in src[i:j]))
            i = j
        elif c == '"':
            j = i + 1
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            if j >= n:
                raise ScanError("unterminated string literal")
            out.append("".join(ch if ch == "\n" else " " for ch in src[i:j + 1]))
            i = j + 1
        elif c == "'":
            m = re.match(r"'(?:\\.[^']*|[^\\'])'", src[i:i + 12])
            if m:
                out.append(" " * len(m.group(0)))
                i += len(m.group(0))
            else:  # a lifetime
                out.append(c)
                i += 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


def remove_test_items(clean: str) -> str:
    """Remove every item that follows `#[cfg(test)]` (comments and strings already blanked)."""
    if CFG_ANY_TEST_WORD_RE.search(CFG_TEST_RE.sub("", CFG_ALL_TEST_RE.sub("", clean))):
        raise ScanError("unsupported cfg form that mentions `test`")
    while True:
        m = CFG_TEST_RE.search(clean) or CFG_ALL_TEST_RE.search(clean)
        if not m:
            return clean
        end = clean.find("]", m.start())
        if end < 0:
            raise ScanError("unterminated cfg attribute")
        i = end + 1
        while True:  # skip further attributes on the same item
            m2 = re.compile(r"\s*#\s*\[").match(clean, i)
            if not m2:
                break
            depth, j = 0, m2.end() - 1
            while j < len(clean):
                depth += clean[j] == "["
                depth -= clean[j] == "]"
                j += 1
                if depth == 0:
                    break
            if depth:
                raise ScanError("unterminated attribute")
            i = j
        j = i
        while j < len(clean) and clean[j] not in "{;":
            j += 1
        if j >= len(clean):
            raise ScanError("a #[cfg(test)] attribute with no item after it")
        if clean[j] == ";":
            stop = j + 1
        else:
            depth = 0
            stop = j
            while stop < len(clean):
                depth += clean[stop] == "{"
                depth -= clean[stop] == "}"
                stop += 1
                if depth == 0:
                    break
            if depth:
                raise ScanError("unbalanced braces after #[cfg(test)]")
        clean = clean[:m.start()] + " " * (stop - m.start()) + clean[stop:]


def non_test_code(src: str) -> str:
    return remove_test_items(blank_noise(src))


def source_files(root: pathlib.Path) -> list[pathlib.Path]:
    crates = root / "crates"
    if not crates.is_dir():
        raise ScanError(f"no crates directory under {root}")
    files = sorted(
        p for p in crates.glob("*/src/**/*.rs")
        if p.is_file() and p.name != "tests.rs" and "tests" not in p.relative_to(crates).parts[2:-1]
    )
    if not files:
        raise ScanError("no source files found under crates/*/src")
    return files


def check(root: pathlib.Path) -> list[str]:
    findings: list[str] = []
    impls: list[tuple[str, str]] = []
    calls: list[str] = []
    for path in source_files(root):
        rel = path.relative_to(root).as_posix()
        try:
            code = non_test_code(path.read_text(encoding="utf-8"))
        except (OSError, UnicodeDecodeError, ScanError) as error:
            findings.append(f"{rel}: cannot analyse: {error}")
            continue
        impls += [(rel, m.group(1)) for m in IMPL_RE.finditer(code)]
        calls += [rel for _ in CALL_RE.finditer(code)]
    if len(impls) != 1:
        findings.append(f"expected exactly one non-test `impl ... Entropy for`, found {len(impls)}: "
                        + ", ".join(f"{f} ({t})" for f, t in impls))
    elif impls[0][1] != REQUIRED_TYPE:
        findings.append(f"the one Entropy implementation is for {impls[0][1]}, not {REQUIRED_TYPE} ({impls[0][0]})")
    if (root / "crates" / "cairn-core").is_dir():
        if calls != [CORE_NODE]:
            findings.append(f"expected exactly one non-test CheckedEntropy::new call, in {CORE_NODE}; found {len(calls)}: "
                            + ", ".join(calls))
    elif calls:
        findings.append("CheckedEntropy::new is called before cairn-core exists: " + ", ".join(calls))
    return findings


def main(argv: list[str]) -> int:
    if len(argv) > 1 or (argv and argv[0] in ("-h", "--help")):
        print(__doc__)
        return 2
    root = pathlib.Path(argv[0]) if argv else pathlib.Path(__file__).resolve().parent.parent
    try:
        findings = check(root)
    except (ScanError, OSError, ValueError) as error:
        print(f"entropy sites: {error}")
        return 1
    except Exception as error:  # noqa: BLE001 - fail closed, never a traceback
        print(f"entropy sites: unexpected {type(error).__name__}: {error}")
        return 1
    for line in findings:
        print(f"entropy sites: {line}")
    if findings:
        return 1
    print("entropy sites: one Entropy implementation (CheckedEntropy); entropy construction site as required")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
