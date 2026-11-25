"""Run the conformance oracle: the reader's tests plus every unit marked done.

Usage:
  python3.11 scripts/conformance_done.py
  python3.11 scripts/conformance_done.py --list <milestone>
  python3.11 scripts/conformance_done.py --all [--milestone <milestone>]
  options: --root DIR (repository root), --cargo EXE (default: cargo)

Default mode runs the specification reader's own tests, then, for every
stages/02_build/loop/*/checklist.json, the test of every unit whose status is
`done`, by exact name, one cargo run per milestone. A named test that did not
run and pass by name (the config's `unit_test_ran_pattern`, the pattern the
loop runner uses) is a failure, and so is a run that executed zero tests.

--all runs the whole conformance package, or one milestone's test target, and
exits with cargo's status; the milestone id is validated before anything runs.

A unit's test counts as run only on a line `test <name> ... ok` with exactly
that name (libtest prints a test's full path, so a test inside a module, or one
whose name merely ends with the unit's, does not count) and the config's pattern.

--list prints one line per unit of one milestone (`pass`, `not-implemented`,
`fail` or `missing`) and the four counts; it exits 0 only if no unit is missing.

Every command is an argument array, never a shell. Every failure is a message
and a non-zero exit; nothing here raises to the caller.
"""
from __future__ import annotations

import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import loop_state  # noqa: E402

CARGO = "cargo"
MANIFEST = "conformance/Cargo.toml"
READER_TARGET = "spec_reader"
LOOP_DIR = "stages/02_build/loop"
# A guard against a hang, not the time budget: N25's budget is in CPU time (decision
# of 2026-11-25), so a loaded machine does not turn a passing target into a failure.
TIMEOUT_S = 14400.0
TAIL_LINES = 40
NOT_IMPLEMENTED = "NotImplemented"


class Fail(Exception):
    pass


def _cargo_test(cargo: str, root: pathlib.Path, target: str, extra: list[str]) -> loop_state.CmdResult:
    args = [cargo, "test", "--manifest-path", MANIFEST, "--locked", "--test", target, *extra]
    return loop_state.real_run_command(args, str(root), TIMEOUT_S)


def _tail(text: str) -> str:
    return "\n".join(text.splitlines()[-TAIL_LINES:])


def _checklists(root: pathlib.Path) -> list[pathlib.Path]:
    return sorted((root / LOOP_DIR).glob("*/checklist.json"))


def _load_checklist(path: pathlib.Path) -> dict:
    try:
        data = loop_state.load_checklist(path)
    except loop_state.StateError as error:
        raise Fail(f"{path}: {error}") from None
    if data["milestone"] != path.parent.name:
        raise Fail(f"{path}: milestone {data['milestone']!r} differs from its folder {path.parent.name!r}")
    return data


def _ran_pattern(root: pathlib.Path) -> str:
    try:
        return loop_state.load_config(root / LOOP_DIR / "config.json", require_trusted=False).unit_test_ran_pattern
    except loop_state.StateError as error:
        raise Fail(str(error)) from None


def _ran_and_passed(pattern: str, test: str, output: str) -> bool:
    return loop_state.ran_and_passed(pattern, test, output)


def run_done(root: pathlib.Path, cargo: str) -> int:
    result = _cargo_test(cargo, root, READER_TARGET, [])
    if result.returncode != 0 or result.timed_out:
        print(f"conformance-done: the specification reader's tests failed (exit {result.returncode})")
        print(_tail(result.output))
        return 1
    print("conformance-done: specification reader tests pass")
    by_milestone: dict[str, list[dict]] = {}
    for path in _checklists(root):
        data = _load_checklist(path)
        if data["milestone"] in by_milestone:
            raise Fail(f"{path}: milestone {data['milestone']} appears in more than one checklist")
        by_milestone[data["milestone"]] = [u for u in data["units"] if u["status"] == "done"]
    failed = False
    pattern = _ran_pattern(root) if any(by_milestone.values()) else ""
    for milestone, units in by_milestone.items():
        if not units:
            continue
        tests = list(dict.fromkeys(u["test"] for u in units))
        result = _cargo_test(cargo, root, milestone, ["--", "--exact", *tests])
        missing = [t for t in tests if not _ran_and_passed(pattern, t, result.output)]
        if result.returncode != 0 or result.timed_out or missing:
            failed = True
            print(f"conformance-done: {milestone}: FAILED (exit {result.returncode}"
                  + (", timed out" if result.timed_out else "") + ")")
            for test in missing:
                print(f"conformance-done: {milestone}: test {test} did not run and pass by name")
            print(_tail(result.output))
        else:
            print(f"conformance-done: {milestone}: {len(tests)} done test(s) pass")
    return 1 if failed else 0


def _classify(pattern: str, test: str, output: str) -> str:
    if _ran_and_passed(pattern, test, output):
        return "pass"
    name = re.escape(test)
    if not re.search(rf"^test {name} \.\.\. FAILED$", output, re.MULTILINE):
        return "missing"
    block = re.search(rf"^---- {name} stdout ----$(.*?)(?=^---- |^failures:$|\Z)", output,
                      re.MULTILINE | re.DOTALL)
    return "not-implemented" if block and NOT_IMPLEMENTED in block.group(1) else "fail"


def _check_milestone(milestone: str) -> None:
    try:
        loop_state.check_id(milestone, "milestone")
    except loop_state.StateError as error:
        raise Fail(f"MILESTONE: {error}") from None


def run_all(root: pathlib.Path, cargo: str, milestone: str) -> int:
    if milestone:
        _check_milestone(milestone)
    args = [cargo, "test", "--manifest-path", MANIFEST, "--locked"]
    if milestone:
        args += ["--test", milestone]
    result = loop_state.real_run_command(args, str(root), TIMEOUT_S)
    print(result.output, end="")
    return 0 if result.returncode == 0 and not result.timed_out else 1


def run_list(root: pathlib.Path, cargo: str, milestone: str) -> int:
    if not milestone:
        raise Fail("MILESTONE is not set; use: make conformance-list MILESTONE=<m>")
    _check_milestone(milestone)
    path = root / LOOP_DIR / milestone / "checklist.json"
    if not path.is_file():
        raise Fail(f"no checklist for milestone {milestone}: {path} does not exist")
    data = _load_checklist(path)
    pattern = _ran_pattern(root)
    result = _cargo_test(cargo, root, milestone, ["--no-fail-fast"])
    counts = {"pass": 0, "not-implemented": 0, "fail": 0, "missing": 0}
    for unit in data["units"]:
        status = _classify(pattern, unit["test"], result.output)
        counts[status] += 1
        print(f"{status} {unit['id']}")
    print(", ".join(f"{name} {count}" for name, count in counts.items()))
    if counts["missing"]:
        print(f"conformance-list: {counts['missing']} unit(s) have no test of that name; "
              f"cargo exit {result.returncode}, last output:")
        print(_tail(result.output))
    return 1 if counts["missing"] else 0


def main(argv: list[str]) -> int:
    root = pathlib.Path(__file__).resolve().parent.parent
    cargo = CARGO
    listing: str | None = None
    run_everything = False
    milestone = ""
    args = list(argv)
    try:
        while args:
            arg = args.pop(0)
            if arg == "--all":
                run_everything = True
            elif arg in ("--root", "--cargo", "--list", "--milestone"):
                if not args:
                    raise Fail(f"usage: {arg} needs a value")
                value = args.pop(0)
                if arg == "--root":
                    root = pathlib.Path(value)
                elif arg == "--cargo":
                    cargo = value
                elif arg == "--milestone":
                    milestone = value
                else:
                    listing = value
            else:
                raise Fail(f"usage: conformance_done.py [--all [--milestone M]] [--list <milestone>] [--root DIR] [--cargo EXE]; unknown argument {arg!r}")
        if milestone and not run_everything:
            raise Fail("--milestone is only valid with --all")
        if run_everything:
            if listing is not None:
                raise Fail("--all and --list cannot be combined")
            return run_all(root, cargo, milestone)
        return run_list(root, cargo, listing) if listing is not None else run_done(root, cargo)
    except Fail as error:
        print(f"conformance_done: {error}")
        return 1
    except Exception as error:  # noqa: BLE001 - the gate must fail closed with a message, never a traceback
        print(f"conformance_done: unexpected {type(error).__name__}: {error}")
        return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
