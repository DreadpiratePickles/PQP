"""Recompute the R7 chunk-budget table (specification section 10.5) from its formula.

Usage: python3.11 scripts/r7_budget.py <specification.md>

Reads the object sizes from the section 10.2 frame totals ("Frame: Braid HDR /
EK / CT1 / CT2 object"), the chunk payload P of each carrier from the section 12
table, and the loss rates from the section 10.5 table headers. For every row of
the section 10.5 table it recomputes, with exact rational arithmetic and
math.comb: the chunk counts k, K_A, K_B, K; the smallest total n with
P(n, K, q) >= 0.95 and P(n) and P(n-1); and the per-party allowance pair with
the smallest sum whose product of probabilities is at least 0.95 (ties go to
the more balanced pair, then to the larger product). It compares every cell
with the text in the file.

Prints one line per profile (`OK` or `DIFF` with each differing cell) and exits
0 if every cell matches, 1 on any difference or if the file cannot be read or
parsed, 2 on a usage error. Never raises on malformed input.
"""
from __future__ import annotations

import math
import pathlib
import re
import sys
from fractions import Fraction

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

from check_spec import TOTAL_RE, _cells, _is_table_line, _sections, _table_at  # noqa: E402

THRESHOLD = Fraction(95, 100)  # 0.95, as the section 10.5 rule states
OBJECT_FRAMES = {"HDR": "Frame: Braid HDR object", "EK": "Frame: Braid EK object",
                 "CT1": "Frame: Braid CT1 object", "CT2": "Frame: Braid CT2 object"}
# Which section 12 carrier rows give P for a section 10.5 profile. A profile with
# no section 12 row (the PKC overhead variant) keeps the P its own row states.
CARRIER_ROWS = {"Meshtastic": ["Meshtastic"], "MeshCore": ["MeshCore"],
                "Reticulum, fast link, QR or text": ["Reticulum", "Fast link", "QR or text"]}
MIN_CHUNK_PAYLOAD = 32  # the max(32, object_len) term of the section 10.5 formula


class SpecError(Exception):
    """The specification text does not have the shape this script reads."""


def success_probability(n: int, k: int, q: Fraction) -> Fraction:
    """P(n, K, q) = sum over i from K to n of C(n, i) q^i (1 - q)^(n - i)."""
    return sum((math.comb(n, i) * q**i * (1 - q) ** (n - i) for i in range(k, n + 1)), Fraction(0))


def chunk_count(object_len: int, payload: int) -> int:
    return -(-object_len // min(payload, max(MIN_CHUNK_PAYLOAD, object_len)))


def budget(k_total: int, q: Fraction) -> int:
    n = k_total
    while success_probability(n, k_total, q) < THRESHOLD:
        n += 1
    return n


def allowances(k_a: int, k_b: int, q: Fraction) -> tuple[int, int]:
    total = k_a + k_b
    while True:
        best: tuple[int, Fraction, int, int] | None = None
        for n_a in range(k_a, total - k_b + 1):
            n_b = total - n_a
            product = success_probability(n_a, k_a, q) * success_probability(n_b, k_b, q)
            if product < THRESHOLD:
                continue
            key = (abs(n_a - n_b), -product)
            if best is None or key < (best[0], -best[1]):
                best = (abs(n_a - n_b), product, n_a, n_b)
        if best is not None:
            return best[2], best[3]
        total += 1


def _four(value: Fraction) -> str:
    return f"{float(value):.4f}"


def _object_sizes(lines: list[str]) -> dict[str, int]:
    sizes: dict[str, int] = {}
    for name, heading in OBJECT_FRAMES.items():
        start = next((i for i, line in enumerate(lines)
                      if re.match(r"^#{1,6}\s+" + re.escape(heading) + r"\s*$", line)), None)
        if start is None:
            raise SpecError(f"no '{heading}' heading (section 10.2)")
        for line in lines[start + 1:]:
            match = TOTAL_RE.match(line)
            if match:
                sizes[name] = int(match.group(1))
                if sizes[name] < 1:
                    raise SpecError(f"'{heading}' has a non-positive total")
                break
            if re.match(r"^#{1,6}\s", line):
                break
        if name not in sizes:
            raise SpecError(f"no 'Total: N' line under '{heading}'")
    return sizes


def _first_int(cell: str) -> int:
    match = re.match(r"\s*([0-9]{1,9})\b", cell)
    if match is None:
        raise SpecError(f"not an integer: {cell!r}")
    return int(match.group(1))


def _carrier_payloads(lines: list[str]) -> dict[str, int]:
    sections = _sections(lines)
    if 12 not in sections:
        raise SpecError("no section 12")
    lo, hi = sections[12]
    i = lo
    while i < hi and not _is_table_line(lines[i]):
        i += 1
    rows, _ = _table_at(lines, i)
    if not rows or "Chunk payload P" not in rows[0][1]:
        raise SpecError("section 12 has no 'Chunk payload P' column")
    column = rows[0][1].index("Chunk payload P")
    return {cells[0]: _first_int(cells[column]) for _, cells in rows[1:] if column < len(cells)}


def _budget_table(lines: list[str]) -> list[list[str]]:
    start = next((i for i, line in enumerate(lines) if re.match(r"^#{1,6}\s*§10\.5\b", line)), None)
    if start is None:
        raise SpecError("no section 10.5 heading")
    i = start + 1
    while i < len(lines) and not (_is_table_line(lines[i]) and "Profile" in lines[i]):
        if re.match(r"^#{1,2}\s", lines[i]):
            raise SpecError("section 10.5 has no profile table")
        i += 1
    rows, _ = _table_at(lines, i)
    if len(rows) < 2:
        raise SpecError("section 10.5 profile table has no rows")
    width = len(rows[0][1])
    if any(len(cells) != width for _, cells in rows):
        raise SpecError("section 10.5 profile table has a ragged row")
    return [cells for _, cells in rows]


def _loss_columns(header: list[str]) -> list[tuple[int, int, int]]:
    """(loss percent, budget column, allowance column) for each loss rate in the header."""
    found = []
    for index, text in enumerate(header):
        match = re.match(r"^(\d{1,2})% loss: R7 budget", text)
        if match:
            percent = int(match.group(1))
            allow = next((j for j, t in enumerate(header) if t.startswith(f"{percent}% loss: allowances")), None)
            if allow is None or not 0 < percent < 100:
                raise SpecError(f"no allowance column for {percent}% loss")
            found.append((percent, index, allow))
    if not found:
        raise SpecError("no '<n>% loss: R7 budget' columns")
    return found


def check(spec_text: str) -> tuple[list[str], bool]:
    """(one report line per profile, whether every cell matched)."""
    lines = spec_text.splitlines()
    sizes = _object_sizes(lines)
    carriers = _carrier_payloads(lines)
    table = _budget_table(lines)
    header = table[0]
    try:
        col_p = header.index("P")
        col_k = next(i for i, t in enumerate(header) if t.startswith("k:"))
        col_big = next(i for i, t in enumerate(header) if t.startswith("K_A"))
    except (ValueError, StopIteration) as error:
        raise SpecError("section 10.5 table lacks the P, k or K_A columns") from error
    losses = _loss_columns(header)
    report: list[str] = []
    all_ok = True
    for cells in table[1:]:
        name = cells[0]
        diffs: list[str] = []
        sources = CARRIER_ROWS.get(name)
        if sources is None:
            payload = _first_int(cells[col_p])
        else:
            values = {next((v for k, v in carriers.items() if k == s or k.startswith(s + " (")), None)
                      for s in sources}
            if None in values or len(values) != 1:
                raise SpecError(f"section 12 payloads for {sources} are missing or differ")
            payload = values.pop()
        if payload < 1:
            raise SpecError(f"{name}: chunk payload P must be at least 1, found {payload}")
        ks = [chunk_count(sizes[o], payload) for o in ("HDR", "EK", "CT1", "CT2")]
        k_a, k_b = ks[0] + ks[1], ks[2] + ks[3]
        expect = {col_p: str(payload), col_k: ", ".join(map(str, ks)), col_big: f"{k_a}, {k_b}, {k_a + k_b}"}
        for percent, col_budget, col_allow in losses:
            q = Fraction(100 - percent, 100)
            n = budget(k_a + k_b, q)
            expect[col_budget] = (f"{n}, {_four(success_probability(n, k_a + k_b, q))}, "
                                  f"{_four(success_probability(n - 1, k_a + k_b, q))}")
            n_a, n_b = allowances(k_a, k_b, q)
            expect[col_allow] = (f"{n_a} + {n_b} = {n_a + n_b}, "
                                 f"{_four(success_probability(n_a, k_a, q) * success_probability(n_b, k_b, q))}")
        for column, want in sorted(expect.items()):
            if cells[column] != want:
                diffs.append(f"[{header[column]}] file says {cells[column]!r}, formula gives {want!r}")
        if diffs:
            all_ok = False
            report.append(f"{name}: DIFF " + "; ".join(diffs))
        else:
            report.append(f"{name}: OK (n = {expect[losses[0][1]].split(',')[0]} at {losses[0][0]}% loss)")
    return report, all_ok


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__)
        return 2
    try:
        text = pathlib.Path(argv[0]).read_bytes().decode("utf-8")
    except (OSError, UnicodeDecodeError) as error:
        print(f"{argv[0]}: cannot read specification: {error}")
        return 1
    try:
        report, ok = check(text)
    except SpecError as error:
        print(f"{argv[0]}: {error}")
        return 1
    for line in report:
        print(line)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
