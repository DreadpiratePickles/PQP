"""Print the unit checklist of one build milestone as JSON.

Usage: python3.11 scripts/gen_checklist.py <milestone> [--spec PATH] [--baseline COMMIT] [--rules FILE]

Milestones are m1 to m7. Units come from the specification's state-table rows
and §13 failure rows (see MILESTONES), read with check_spec's own table
parser, plus optional rule units from --rules (one per line:
`id<TAB>spec reference<TAB>dep,dep`, third field optional).

Exit 0 on success, 1 if a table needed is not found or an ID is duplicated,
2 on usage errors.
"""
from __future__ import annotations

import json
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import check_spec  # noqa: E402

DEFAULT_SPEC = "docs/spec/cairn-wire-v0.3.md"
HEADING_RE = re.compile(r"^(#{2,3})\s*§(\d+(?:\.\d+)?)\b")

STATE_HEADER = ["State", "Event", "Guard", "Action", "Next state"]
# milestone -> [(section, [(table name, prefix of the line that introduces it or None)])].
# A None prefix means: the section's single table with the state header.
STATE_TABLES: dict[str, list[tuple[str, list[tuple[str, str | None]]]]] = {
    "m4": [("9.2", [("ratchet", None)])],
    "m5": [("10.3", [("sender", "Ek-sending role"), ("receiver", "Ek-receiving role")])],
    "m6": [("6.4", [("initiator", "Initiator I:"), ("responder", "Responder R:")])],
}
FAILURE_SELECT: dict[str, list[str]] = {
    "f0": [],
    "m1": ["S-"],
    "m2": ["M-01", "M-02", "M-03", "M-04", "M-05", "M-06", "M-08", "M-09", "M-10"],
    "m3": ["M-07"],
    "m4": ["R-"],
    "m5": ["B-", "C-"],
    "m6": ["P-"],
    "m7": [],
}


class GenError(Exception):
    pass


Table = tuple[str, list[tuple[int, list[str]]]]  # (nearest non-blank line above, rows)


def _section_tables(lines: list[str], section: str) -> list[Table]:
    """Tables (header first, separator dropped) inside section `section`, each with
    the nearest non-blank line above it."""
    start = level = None
    for i, line in enumerate(lines):
        match = HEADING_RE.match(line)
        if match and match.group(2) == section:
            start, level = i, len(match.group(1))
            break
    if start is None or level is None:
        raise GenError(f"section §{section} not found")
    tables: list[Table] = []
    i = start + 1
    while i < len(lines):
        heading = re.match(r"^(#+)\s", lines[i])
        if heading and len(heading.group(1)) <= level:
            break
        if check_spec._is_table_line(lines[i]):
            above = next((lines[j].strip() for j in range(i - 1, start, -1) if lines[j].strip()), "")
            rows, i = check_spec._table_at(lines, i)
            tables.append((above, rows))
            continue
        i += 1
    return tables


def _state_tables(lines: list[str], section: str, wanted: list[tuple[str, str | None]]) -> dict[str, list[tuple[int, list[str]]]]:
    """Find each wanted state table by what the specification says about it."""
    tables = _section_tables(lines, section)
    found: dict[str, list[tuple[int, list[str]]]] = {}
    used: set[int] = set()
    for name, prefix in wanted:
        if prefix is None:
            hits = [k for k, (_, rows) in enumerate(tables) if rows and rows[0][1] == STATE_HEADER]
        else:
            hits = [k for k, (above, _) in enumerate(tables) if above.startswith(prefix)]
        if len(hits) != 1:
            what = "the table with the state header" if prefix is None else f"exactly one table after the line starting {prefix!r}"
            raise GenError(f"§{section}: expected {what} for {name}, found {len(hits)}")
        rows = tables[hits[0]][1]
        if not rows or rows[0][1] != STATE_HEADER:
            raise GenError(f"§{section} {name} table: header is not {' | '.join(STATE_HEADER)}")
        if len(rows) < 2:
            raise GenError(f"§{section} {name} table has no data rows")
        used.add(hits[0])
        found[name] = rows
    for k, (_, rows) in enumerate(tables):
        if k not in used and rows and rows[0][1] == STATE_HEADER:
            raise GenError(f"§{section}: unexpected extra state table at line {rows[0][0] + 1}")
    return found


def _unit(unit_id: str, spec: str, spec_line: int) -> dict:
    return {
        "id": unit_id, "spec": spec, "spec_line": spec_line,
        "test": re.sub(r"[^a-z0-9]", "_", unit_id), "deps": [],
        "status": "pending", "iterations": 0, "kept_commit": None,
    }


def build_units(milestone: str, lines: list[str]) -> list[dict]:
    units: list[dict] = []
    for section, wanted in STATE_TABLES.get(milestone, []):
        found = _state_tables(lines, section, wanted)
        for name, _ in wanted:
            for number, (index, cells) in enumerate(found[name][1:], start=1):
                ref = f"§{section} {name} row {number}: " + " / ".join(cells[:2])
                units.append(_unit(f"{milestone}-s{section}-{name}-{number:02d}", ref, index + 1))
    selectors = FAILURE_SELECT.get(milestone, [])
    if selectors:
        tables = _section_tables(lines, "13")
        if len(tables) != 1 or len(tables[0][1]) < 2 or tables[0][1][0][1][0] != "ID":
            raise GenError("§13: expected exactly one failure table whose header starts with ID")
        for index, cells in tables[0][1][1:]:
            fid = cells[0]
            if any(fid == s or (s.endswith("-") and fid.startswith(s)) for s in selectors):
                units.append(_unit(f"{milestone}-s13-{fid.lower()}", f"§13 {fid}", index + 1))
    return units


def read_rules(path: pathlib.Path) -> list[dict]:
    try:
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as error:
        raise GenError(f"cannot read rules file {path}: {error}") from None
    units = []
    for number, raw in enumerate(text.splitlines(), start=1):
        if not raw.strip() or raw.lstrip().startswith("#"):
            continue
        fields = raw.split("\t")
        if len(fields) < 2 or len(fields) > 3 or not fields[0].strip():
            raise GenError(f"rules file line {number}: expected id<TAB>spec[<TAB>deps]")
        unit = _unit(fields[0].strip(), fields[1].strip(), 0)
        if len(fields) == 3:
            unit["deps"] = [d.strip() for d in fields[2].split(",") if d.strip()]
        units.append(unit)
    return units


def main(argv: list[str]) -> int:
    spec, baseline, rules = DEFAULT_SPEC, "", None
    positional: list[str] = []
    args = list(argv)
    while args:
        arg = args.pop(0)
        if arg in ("--spec", "--baseline", "--rules"):
            if not args:
                print(f"usage: {arg} needs a value")
                return 2
            value = args.pop(0)
            if arg == "--spec":
                spec = value
            elif arg == "--baseline":
                baseline = value
            else:
                rules = value
        elif arg.startswith("-"):
            print(f"usage: unknown option {arg}")
            return 2
        else:
            positional.append(arg)
    if len(positional) != 1 or positional[0] not in FAILURE_SELECT:
        print("usage: gen_checklist.py <m1..m7> [--spec PATH] [--baseline COMMIT] [--rules FILE]")
        return 2
    milestone = positional[0]
    try:
        text = pathlib.Path(spec).read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as error:
        print(f"gen_checklist: cannot read {spec}: {error}")
        return 1
    try:
        units = build_units(milestone, text.splitlines())
        if rules is not None:
            units += read_rules(pathlib.Path(rules))
        seen: set[str] = set()
        for unit in units:
            if unit["id"] in seen:
                raise GenError(f"duplicate unit id {unit['id']}")
            seen.add(unit["id"])
    except GenError as error:
        print(f"gen_checklist: {error}")
        return 1
    print(json.dumps({"milestone": milestone, "baseline": baseline, "units": units}, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
