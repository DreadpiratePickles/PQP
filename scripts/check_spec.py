"""Deterministic lint for the Cairn wire specification.

Usage: python3.11 scripts/check_spec.py <directory>

Checks every *.md file in the directory. Prints one line per finding as
`file:line code message` and exits 1 if there is any finding, or if the
directory holds no specification file. Never raises on malformed input.
"""
from __future__ import annotations

import pathlib
import re
import sys
from dataclasses import dataclass

LABEL_PREFIX = "cairn/v1/"
# A label is read to its full extent: everything after the prefix up to
# whitespace, a quote, a bracket or another delimiter. Trailing sentence
# punctuation is not part of it. The extent is then checked against the label
# alphabet, so `cairn/v1/msgV` is malformed rather than read as `cairn/v1/msg`.
LABEL_TOKEN_RE = re.compile(r"cairn/v1/[^\s`\"'()\[\]{}<>,;|*\\]*", re.IGNORECASE)
LABEL_TRAILING = ".:!?"
LABEL_OK_RE = re.compile(r"cairn/v1/[a-z0-9/_-]+")
MESSAGE_FRAME_RE = re.compile(r"^#{1,6}\s+Frame: message\s*$")
MESSAGE_FRAME_TOTAL = 21
PLACEHOLDER_CELL_RE = re.compile(r"^(?:[-\u2013\u2014]+|n/a|none|tbd|todo|\?)?$", re.IGNORECASE)
SECTION_RE = re.compile(r"^##\s*§([0-9]{1,9})\b")
# A level-1 or level-2 heading ends the current section (an H1 after section 15
# must not inherit its exemptions).
H2_RE = re.compile(r"^#{1,2}(?!#)")
HEADING_RE = re.compile(r"^#{1,6}\s")
FRAME_RE = re.compile(r"^#{1,6}\s+Frame:")
TOTAL_RE = re.compile(r"^Total:\s*([0-9]{1,9})\s*$")
PLACEHOLDER_RE = re.compile(r"\b(?:TBD|TODO)\b")
SEPARATOR_CELL_RE = re.compile(r"^:?-+:?$")
REQUIREMENTS = [f"R{n}" for n in range(1, 13)]


@dataclass(frozen=True)
class Finding:
    line: int  # 1-based
    code: str
    message: str


def _is_table_line(line: str) -> bool:
    return line.lstrip().startswith("|")


def _cells(line: str) -> list[str]:
    body = line.strip()
    if body.startswith("|"):
        body = body[1:]
    if body.endswith("|"):
        body = body[:-1]
    return [cell.strip() for cell in body.split("|")]


def _is_separator(cells: list[str]) -> bool:
    return bool(cells) and all(SEPARATOR_CELL_RE.match(c) for c in cells)


def _table_at(lines: list[str], start: int) -> tuple[list[tuple[int, list[str]]], int]:
    """Parse the table block beginning at `start`; return (rows, index after block).

    Rows are (line index, cells), the separator row is dropped, the header is first.
    Only the row directly under the header can be the separator; a dash-only row
    anywhere else is a data row, so it is checked rather than silently dropped.
    """
    rows: list[tuple[int, list[str]]] = []
    i = start
    while i < len(lines) and _is_table_line(lines[i]):
        cells = _cells(lines[i])
        if not (len(rows) == 1 and i == start + 1 and _is_separator(cells)):
            rows.append((i, cells))
        i += 1
    return rows, i


def _sections(lines: list[str]) -> dict[int, tuple[int, int]]:
    """Map section number to (heading index, end index exclusive)."""
    found: dict[int, tuple[int, int]] = {}
    current: int | None = None
    start = 0
    for i, line in enumerate(lines):
        if H2_RE.match(line):
            if current is not None and current not in found:
                found[current] = (start, i)
            match = SECTION_RE.match(line)
            current = int(match.group(1)) if match else None
            start = i
    if current is not None and current not in found:
        found[current] = (start, len(lines))
    return found


def _check_frames(lines: list[str]) -> list[Finding]:
    findings: list[Finding] = []
    for i, line in enumerate(lines):
        if not FRAME_RE.match(line):
            continue
        j = i + 1
        while j < len(lines) and not _is_table_line(lines[j]) and not HEADING_RE.match(lines[j]):
            j += 1
        if j >= len(lines) or not _is_table_line(lines[j]):
            findings.append(Finding(i + 1, "frame_sum", "frame heading has no table"))
            continue
        rows, after = _table_at(lines, j)
        header = rows[0][1] if rows else []
        if "Bytes" not in header:
            findings.append(Finding(i + 1, "frame_sum", "frame table has no Bytes column"))
            continue
        column = header.index("Bytes")
        total = 0
        for index, cells in rows[1:]:
            cell = cells[column] if column < len(cells) else ""
            if re.fullmatch(r"[0-9]{1,9}", cell):
                total += int(cell)
            else:
                findings.append(Finding(index + 1, "frame_sum", f"Bytes cell is not an integer: {cell!r}"))
        k = after
        while k < len(lines) and not lines[k].strip():
            k += 1
        match = TOTAL_RE.match(lines[k]) if k < len(lines) else None
        if match is None:
            findings.append(Finding(i + 1, "frame_sum", "no 'Total: N' line after the frame table"))
        elif int(match.group(1)) != total:
            findings.append(
                Finding(k + 1, "frame_sum", f"Bytes sum to {total} but Total says {match.group(1)}")
            )
    return findings


def _check_message_frame(lines: list[str]) -> list[Finding]:
    """R1: the frame table headed exactly `Frame: message` totals 21 bytes."""
    heads = [i for i, line in enumerate(lines) if MESSAGE_FRAME_RE.match(line)]
    if not heads:
        return [Finding(1, "frame_r1", "no 'Frame: message' table (R1 needs a 21-byte message frame)")]
    findings: list[Finding] = []
    for i in heads:
        j = i + 1
        while j < len(lines) and not _is_table_line(lines[j]) and not HEADING_RE.match(lines[j]):
            j += 1
        total = None
        if j < len(lines) and _is_table_line(lines[j]):
            _, after = _table_at(lines, j)
            k = after
            while k < len(lines) and not lines[k].strip():
                k += 1
            match = TOTAL_RE.match(lines[k]) if k < len(lines) else None
            total = int(match.group(1)) if match else None
        if total != MESSAGE_FRAME_TOTAL:
            said = "no Total" if total is None else f"Total: {total}"
            findings.append(Finding(i + 1, "frame_r1", f"'Frame: message' must have Total: {MESSAGE_FRAME_TOTAL}, found {said}"))
    return findings


def _labels(text: str) -> list[tuple[str, bool]]:
    """Return (token, is_well_formed) for every label-like token in `text`.

    A bare `cairn/v1/` with nothing after it (a pattern or a prefix) is not a label.
    """
    found: list[tuple[str, bool]] = []
    for match in LABEL_TOKEN_RE.finditer(text):
        token = match.group(0).rstrip(LABEL_TRAILING)
        if len(token) <= len(LABEL_PREFIX):
            continue
        found.append((token, LABEL_OK_RE.fullmatch(token) is not None))
    return found


def _check_labels(lines: list[str], sections: dict[int, tuple[int, int]]) -> list[Finding]:
    findings: list[Finding] = []
    registry: set[str] = set()
    registry_lines: set[int] = set()
    seen: dict[str, int] = {}
    if 3 in sections:
        lo, hi = sections[3]
        i = lo
        while i < hi:
            if _is_table_line(lines[i]):
                rows, i = _table_at(lines, i)
                for index, cells in rows[1:]:
                    registry_lines.add(index)
                    for label, well_formed in _labels(cells[0] if cells else ""):
                        if not well_formed:
                            findings.append(Finding(index + 1, "label_malformed", f"{label!r} is not a valid label"))
                            continue
                        if label in seen:
                            findings.append(
                                Finding(index + 1, "label_duplicate",
                                        f"{label} already registered on line {seen[label]}")
                            )
                        else:
                            seen[label] = index + 1
                        registry.add(label)
            else:
                i += 1
        registry_lines.update(range(lo, hi))
    for i, line in enumerate(lines):
        if i in registry_lines:
            continue
        for label, well_formed in _labels(line):
            if not well_formed:
                findings.append(Finding(i + 1, "label_malformed", f"{label!r} is not a valid label"))
            elif label not in registry:
                findings.append(Finding(i + 1, "label_unregistered", f"{label} is not in the §3 registry"))
    return findings


def _check_requirements(lines: list[str], sections: dict[int, tuple[int, int]]) -> list[Finding]:
    verified: dict[str, tuple[int, str]] = {}
    heading_line = 1
    if 14 in sections:
        lo, hi = sections[14]
        heading_line = lo + 1
        i = lo
        while i < hi:
            if not _is_table_line(lines[i]):
                i += 1
                continue
            rows, i = _table_at(lines, i)
            if not rows:
                continue
            header = rows[0][1]
            column = header.index("Verified by") if "Verified by" in header else None
            for index, cells in rows[1:]:
                key = re.sub(r"[`*\s]", "", cells[0]) if cells else ""
                value = ""
                if column is not None and column < len(cells):
                    value = cells[column]
                verified.setdefault(key, (index + 1, value))
    findings: list[Finding] = []
    for req in REQUIREMENTS:
        if req not in verified:
            findings.append(Finding(heading_line, "requirement_unverified", f"{req} has no row in §14"))
        elif PLACEHOLDER_CELL_RE.match(re.sub(r"[`*\s]", "", verified[req][1])):
            findings.append(
                Finding(verified[req][0], "requirement_unverified",
                        f"{req} has an empty or placeholder 'Verified by' cell: {verified[req][1]!r}")
            )
    return findings


def _check_placeholders(lines: list[str], sections: dict[int, tuple[int, int]]) -> list[Finding]:
    allowed = range(*sections[15]) if 15 in sections else range(0)
    return [
        Finding(i + 1, "placeholder", f"{match.group(0)} outside §15")
        for i, line in enumerate(lines)
        if i not in allowed
        for match in PLACEHOLDER_RE.finditer(line)
    ]


def check(spec_text: str) -> list[Finding]:
    lines = spec_text.splitlines()
    sections = _sections(lines)
    # A wholly blank file is already reported by twelve missing requirement rows.
    r1 = _check_message_frame(lines) if spec_text.strip() else []
    findings = (
        r1
        + _check_frames(lines)
        + _check_labels(lines, sections)
        + _check_requirements(lines, sections)
        + _check_placeholders(lines, sections)
    )
    return sorted(findings, key=lambda f: (f.line, f.code))


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print("usage: check_spec.py <directory>")
        return 2
    directory = pathlib.Path(argv[0])
    files = sorted(directory.glob("*.md")) if directory.is_dir() else []
    if not files:
        print(f"no specification files found in {argv[0]}")
        return 1
    failed = False
    for path in files:
        try:
            text = path.read_bytes().decode("utf-8")
        except UnicodeDecodeError as error:
            print(f"{path}:1 not_utf8 file is not valid UTF-8: {error.reason}")
            failed = True
            continue
        except OSError as error:
            print(f"{path}:1 unreadable {error.strerror}")
            failed = True
            continue
        for finding in check(text):
            print(f"{path}:{finding.line} {finding.code} {finding.message}")
            failed = True
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
