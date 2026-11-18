"""Check ProVerif's results for the Cairn symbolic model against model/expected.json.

Usage:
  python3.11 scripts/check_model.py run [--proverif PATH] [--log PATH] [--timeout-s N]
                                        [--results PATH] <expected.json> <model.pv>...
  python3.11 scripts/check_model.py check <expected.json> <run.log>

`run` runs ProVerif on each model file in turn and writes a run log; with
`--results PATH` it writes the results table beside the log (results.txt) and
copies it to PATH only when every query matches; `check`
re-checks a run log written earlier. The run log has one section per model:

  == MODEL <path>
  == QUERY <ID>        one line per query, in source order
  <ProVerif's output for that file>
  == ERROR <path>: <reason>   if the file could not be read or run to the end

In the model source, every query (a `query` declaration, or one part of a
declaration whose parts are separated by `;`) is preceded by a comment
`(* QUERY <ID> *)` on a line of its own, and yields exactly one result. An
ID may label several queries (sub-queries); the ID matches only if every
sub-query has the expected result (mixed results never match).
Results are paired with IDs in order. "cannot be proved" is never a match.
A model may name one ProVerif library, on a line `(* LIB <file.pvl> *)` with
the path relative to the model's directory; it is passed as `-lib`. IDs are
read from the model file only, so queries belong in the model, not the library.

expected.json maps each ID to {"expect": true|false, "count": {"<file>.pv": n}}:
the expected result and, per model file (by file name), how many sub-queries
carry that ID. A missing file, a different count, an ERROR line or a file
not listed for an ID that it carries is a finding.

Prints one line per finding and exits 1 if there is any, 0 if every query in
expected.json was reported with the expected result. Exit 2 is a usage error.
Never raises on malformed ProVerif output or a malformed expected file.
"""
from __future__ import annotations

import json
import pathlib
import re
import shutil
import subprocess
import sys
import time

MODEL_PREFIX = "== MODEL "
QUERY_PREFIX = "== QUERY "
ERROR_PREFIX = "== ERROR "
TIME_PREFIX = "== SECONDS "
QUERY_COMMENT_RE = re.compile(r"^\s*\(\*\s*QUERY\s+([A-Za-z0-9_]+)\s*\*\)\s*$")
LIB_COMMENT_RE = re.compile(r"^\s*\(\*\s*LIB\s+(\S+\.pvl)\s*\*\)\s*$")
ID_RE = re.compile(r"^[A-Za-z0-9_]+$")
SUMMARY_MARK = "Verification summary:"
RULE_RE = re.compile(r"^-{10,}\s*$")

TRUE, FALSE, UNPROVED, UNKNOWN = "true", "false", "cannot be proved", "unrecognised"
DEFAULT_TIMEOUT_S = 1800


def query_ids(source: str) -> list[str]:
    """IDs of the queries in a model source, in source order.

    Every query (a `query` declaration, or one part of a declaration whose
    parts are separated by `;`) is preceded by its own `(* QUERY <ID> *)`
    comment on a line of its own. A query without one shows up later as more
    ProVerif results than IDs, which `compare` reports.
    """
    return [m.group(1) for m in map(QUERY_COMMENT_RE.match, source.splitlines()) if m]


def proverif_command(proverif: str, model: pathlib.Path, source: str) -> list[str]:
    """Argument list that runs ProVerif on a model, with its library if it names one."""
    libraries = [m.group(1) for m in map(LIB_COMMENT_RE.match, source.splitlines()) if m]
    if len(libraries) > 1:
        raise ValueError(f"{model}: names {len(libraries)} libraries; at most one is allowed")
    if libraries:
        return [proverif, "-lib", str(model.parent / libraries[0]), str(model)]
    return [proverif, str(model)]


def _classify(entry: str) -> str:
    text = entry.strip()
    if re.search(r"\bcannot be proved\.?$", text):
        return UNPROVED
    if re.search(r"\bis true\.?$", text):
        return TRUE
    if re.search(r"\bis false\.?$", text):
        return FALSE
    return UNKNOWN


def _results(lines: list[str]) -> list[str]:
    """Results of one ProVerif run, from its summary, else from RESULT lines."""
    if SUMMARY_MARK in (line.strip() for line in lines):
        start = [line.strip() for line in lines].index(SUMMARY_MARK) + 1
        entries: list[str] = []
        current: str | None = None
        for line in lines[start:]:
            stripped = line.strip()
            if stripped.startswith("Query "):
                if current is not None:
                    entries.append(current)
                current = stripped
            elif not stripped or RULE_RE.match(stripped):
                if current is not None:
                    entries.append(current)
                current = None
                if RULE_RE.match(stripped) and entries:
                    break
            elif current is not None:
                current += " " + stripped
        if current is not None:
            entries.append(current)
        return [_classify(e) for e in entries]
    return [_classify(line) for line in lines if line.startswith("RESULT ")]


def _sections(output_text: str) -> list[tuple[str, list[str], list[str]]]:
    """Split a run log into (model name, query IDs, ProVerif output lines)."""
    sections: list[tuple[str, list[str], list[str]]] = []
    name, ids, body = "(no model header)", [], []
    started = False
    for line in output_text.splitlines():
        if line.startswith(MODEL_PREFIX) or line.strip() == MODEL_PREFIX.strip():
            if started or ids or body:
                sections.append((name, ids, body))
            name, ids, body = line[len(MODEL_PREFIX):].strip() or "(unnamed model)", [], []
            started = True
        elif line.startswith(QUERY_PREFIX) or line.strip() == QUERY_PREFIX.strip():
            ids.append(line[len(QUERY_PREFIX):].strip())
        elif line.startswith(ERROR_PREFIX) or line.startswith(TIME_PREFIX):
            continue
        else:
            body.append(line)
    if started or ids or body:
        sections.append((name, ids, body))
    return sections


def _file_name(name: str) -> str:
    return name.replace("\\", "/").rsplit("/", 1)[-1]


def _expectation(value: object) -> tuple[bool, dict[str, int] | None]:
    """(expected result, per-file sub-query counts or None) from one expected entry."""
    if isinstance(value, dict):
        return bool(value.get("expect")), value.get("count")
    return bool(value), None


def compare(output_text: str, expected: dict[str, object], strict: bool = False) -> list[str]:
    """Findings, one string each, comparing a run log with the expected table.

    An expected value is {"expect": bool, "count": {file: n}}. With `strict`
    (which `run` and `check` always use) a plain boolean is a finding; the
    lenient form remains only so the Phase 0 tests of this function still pass.
    """
    findings: list[str] = []
    reported: dict[str, list[tuple[str, str]]] = {}
    counts: dict[str, dict[str, int]] = {}
    for line in output_text.splitlines():
        if line.startswith(ERROR_PREFIX):
            findings.append(f"model error: {line[len(ERROR_PREFIX):].strip()}")
    for name, ids, body in _sections(output_text):
        results = _results(body)
        for index, query_id in enumerate(ids):
            if not ID_RE.match(query_id):
                findings.append(f"{name}: query {index + 1} has no valid QUERY ID ({query_id!r})")
                continue
            result = results[index] if index < len(results) else None
            if result is None:
                findings.append(f"{query_id}: no ProVerif result for query {index + 1} of {name}")
            reported.setdefault(query_id, []).append((name, result or UNKNOWN))
            per_file = counts.setdefault(query_id, {})
            per_file[_file_name(name)] = per_file.get(_file_name(name), 0) + 1
        if len(results) > len(ids):
            findings.append(f"{name}: {len(results)} ProVerif results but {len(ids)} QUERY IDs; "
                            "pairing by order is unsafe")
    for query_id, value in expected.items():
        if strict and not isinstance(value, dict):
            findings.append(f"{query_id}: expected.json holds a plain boolean; it must be "
                            "{\"expect\": ..., \"count\": ...}")
            continue
        want, want_counts = _expectation(value)
        got = reported.get(query_id)
        want_text = TRUE if want else FALSE
        if want_counts is not None:
            have = counts.get(query_id, {})
            for file_name in sorted(set(want_counts) | set(have)):
                if want_counts.get(file_name, 0) != have.get(file_name, 0):
                    findings.append(f"{query_id}: {have.get(file_name, 0)} sub-queries in {file_name}, "
                                    f"expected.json records {want_counts.get(file_name, 0)}")
        if not got:
            findings.append(f"{query_id}: missing from the ProVerif output (expected {want_text})")
            continue
        states = [state for _, state in got]
        where = ", ".join(sorted({name for name, _ in got}))
        if UNPROVED in states or UNKNOWN in states:
            bad = UNPROVED if UNPROVED in states else UNKNOWN
            findings.append(f"{query_id}: ProVerif result {bad} in {where} (expected {want_text}); "
                            "not proved is not true")
            continue
        if len(set(states)) > 1:
            findings.append(f"{query_id}: sub-queries in {where} are mixed ({', '.join(states)}); "
                            f"expected all {want_text}")
            continue
        actual = states[0]
        if actual != want_text:
            findings.append(f"{query_id}: ProVerif reported {actual} in {where}, expected {want_text}")
    for query_id in reported:
        if ID_RE.match(query_id) and query_id not in expected:
            findings.append(f"{query_id}: in the model but not in expected.json")
    return findings


def results_table(output_text: str) -> str:
    """One line per model file and query ID: file, ID, results in order, seconds."""
    seconds: dict[str, str] = {}
    for line in output_text.splitlines():
        if line.startswith(TIME_PREFIX):
            parts = line[len(TIME_PREFIX):].split()
            if len(parts) == 2:
                seconds[_file_name(parts[0])] = parts[1]
    lines: list[str] = []
    for name, ids, body in _sections(output_text):
        results = _results(body)
        file_name = _file_name(name)
        by_id: dict[str, list[str]] = {}
        for index, query_id in enumerate(ids):
            by_id.setdefault(query_id, []).append(results[index] if index < len(results) else "missing")
        for query_id, states in by_id.items():
            joined = ",".join(state.replace(" ", "_") for state in states)
            lines.append(f"{file_name} {query_id} {joined} {seconds.get(file_name, '-')} s")
    return "\n".join(lines) + ("\n" if lines else "")


def load_expected(path: pathlib.Path) -> tuple[dict[str, dict] | None, str]:
    """Read expected.json: {ID: {"expect": bool, "count": {"<file>.pv": n >= 1}}}."""
    try:
        data = json.loads(path.read_bytes().decode("utf-8"))
    except (OSError, UnicodeDecodeError, ValueError) as error:
        return None, f"{path}: cannot read expected results: {error}"
    if not isinstance(data, dict) or not data:
        return None, f"{path}: expected results must be a non-empty JSON object"
    for key, value in data.items():
        shape = (f"{path}: entry {key!r} must be {{\"expect\": true|false, "
                 "\"count\": {\"<file>.pv\": n}} with n >= 1")
        if not ID_RE.match(key) or not isinstance(value, dict) or set(value) != {"expect", "count"}:
            return None, shape
        count = value["count"]
        if not isinstance(value["expect"], bool) or not isinstance(count, dict) or not count:
            return None, shape
        for file_name, n in count.items():
            if not isinstance(file_name, str) or not file_name.endswith(".pv") \
                    or type(n) is not int or n < 1:
                return None, shape
    return data, ""


def _find_tool(proverif: str) -> str | None:
    found = shutil.which(proverif)
    if found:
        return found
    candidate = pathlib.Path(proverif)
    return str(candidate) if candidate.is_file() else None


def run_models(proverif: str, models: list[pathlib.Path], timeout_s: int) -> tuple[str, list[str]]:
    """Run ProVerif on each model; return (run log, notes on timing and failures)."""
    log: list[str] = []
    notes: list[str] = []
    for model in models:
        log.append(f"{MODEL_PREFIX}{model}")
        try:
            source = model.read_bytes().decode("utf-8")
        except (OSError, UnicodeDecodeError) as error:
            log.append(f"{ERROR_PREFIX}{model}: cannot read model: {error}")
            continue
        log.extend(f"{QUERY_PREFIX}{query_id}" for query_id in query_ids(source))
        try:
            command = proverif_command(proverif, model, source)
        except ValueError as error:
            log.append(f"{ERROR_PREFIX}{error}")
            continue
        started = time.monotonic()
        try:
            done = subprocess.run(command, capture_output=True, text=True,
                                  errors="replace", timeout=timeout_s, check=False)
            output = done.stdout + done.stderr
            if done.returncode != 0:
                error_line = f"{model}: ProVerif exited with status {done.returncode}"
            elif SUMMARY_MARK not in output:
                error_line = f"{model}: ProVerif output has no verification summary"
            else:
                error_line = ""
        except subprocess.TimeoutExpired:
            output = ""
            error_line = f"{model}: ProVerif exceeded {timeout_s} s and was stopped"
        except OSError as error:
            output = ""
            error_line = f"{model}: cannot run ProVerif: {error}"
        seconds = time.monotonic() - started
        notes.append(f"{model}: {seconds:.1f} s")
        log.append(output)
        if error_line:
            log.append(f"{ERROR_PREFIX}{error_line}")
        log.append(f"{TIME_PREFIX}{model} {seconds:.1f}")
    return "\n".join(log) + "\n", notes


def _report(findings: list[str]) -> int:
    for finding in findings:
        print(finding)
    if findings:
        return 1
    print("model: every query matches model/expected.json")
    return 0


def main(argv: list[str]) -> int:
    if len(argv) == 3 and argv[0] == "check":
        expected, error = load_expected(pathlib.Path(argv[1]))
        if expected is None:
            print(error)
            return 1
        try:
            text = pathlib.Path(argv[2]).read_bytes().decode("utf-8", errors="replace")
        except OSError as error:
            print(f"{argv[2]}: cannot read run log: {error.strerror}")
            return 1
        return _report(compare(text, expected, strict=True))
    if argv and argv[0] == "run":
        options = {"--proverif": "proverif", "--log": "target/model/run.log",
                   "--timeout-s": str(DEFAULT_TIMEOUT_S), "--results": ""}
        rest = argv[1:]
        while len(rest) >= 2 and rest[0] in options:
            options[rest[0]] = rest[1]
            rest = rest[2:]
        if len(rest) < 2 or not options["--timeout-s"].isdigit():
            print(__doc__)
            return 2
        expected, error = load_expected(pathlib.Path(rest[0]))
        if expected is None:
            print(error)
            return 1
        tool = _find_tool(options["--proverif"])
        if tool is None:
            print(f"model: ProVerif not found ({options['--proverif']}); see model/README.md to install it")
            return 1
        text, notes = run_models(tool, [pathlib.Path(p) for p in rest[1:]], int(options["--timeout-s"]))
        log_path = pathlib.Path(options["--log"])
        try:
            log_path.parent.mkdir(parents=True, exist_ok=True)
            log_path.write_text(text, encoding="utf-8")
            notes.append(f"run log: {log_path}")
        except OSError as error:
            notes.append(f"{log_path}: cannot write run log: {error.strerror}")
        findings = compare(text, expected, strict=True)
        if options["--results"]:
            results_path = pathlib.Path(options["--results"])
            scratch_path = log_path.parent / "results.txt"
            header = ("# Written by scripts/check_model.py run; one line per model file and query ID:\n"
                      "# file, ID, ProVerif results in order, seconds for the file.\n"
                      f"# checker verdict: {'MATCH' if not findings else 'MISMATCH (' + str(len(findings)) + ' findings)'}\n")
            # The table is always written beside the run log; the committed file
            # is replaced only when every query matched.
            try:
                scratch_path.parent.mkdir(parents=True, exist_ok=True)
                scratch_path.write_text(header + results_table(text), encoding="utf-8")
                notes.append(f"results: {scratch_path}")
                if findings:
                    notes.append(f"{results_path} left unchanged: the run has findings")
                else:
                    results_path.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(scratch_path, results_path)
                    notes.append(f"results copied to {results_path}")
            except OSError as error:
                notes.append(f"cannot write results: {error.strerror}")
                findings.append(f"cannot write results: {error.strerror}")
        for note in notes:
            print(note)
        return _report(findings)
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
