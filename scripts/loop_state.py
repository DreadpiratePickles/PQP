"""Configuration, checklist and run-state files for scripts/loop_runner.py.

Everything here is deterministic file handling. Every file is written with
write-to-temp-then-`os.replace`. Every failure on malformed input raises
`StateError` (never a bare KeyError or TypeError), whose message is the
one-line reason the runner prints.
"""
from __future__ import annotations

import fcntl
import hashlib
import json
import os
import pathlib
import re
import signal
import subprocess
import tempfile
import contextlib
from dataclasses import dataclass, field
from typing import Any, Callable, Iterator

ID_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]*$")
TEST_NAME_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*$")
STATUSES = ("pending", "done", "blocked")
RESULT_COLUMNS = ("iteration", "unit", "kept", "first_failing_command",
                  "first_error_line", "seconds", "commit")


class StateError(Exception):
    """A configuration, checklist or state file is unusable."""


def atomic_write(path: pathlib.Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temp_name = tempfile.mkstemp(dir=str(path.parent), prefix=".tmp-", suffix=path.suffix)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as handle:
            handle.write(text)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temp_name, path)
    except BaseException:
        try:
            os.unlink(temp_name)
        except OSError:
            pass
        raise


def glob_to_regex(glob: str) -> re.Pattern[str]:
    """`**` matches across `/`; `*` and `?` stay inside one path component."""
    out: list[str] = []
    i = 0
    while i < len(glob):
        char = glob[i]
        if glob.startswith("**", i):
            i += 2
            if glob.startswith("/", i):
                out.append("(?:.*/)?")
                i += 1
            else:
                out.append(".*")
            continue
        if char == "*":
            out.append("[^/]*")
        elif char == "?":
            out.append("[^/]")
        else:
            out.append(re.escape(char))
        i += 1
    return re.compile("^" + "".join(out) + "$")


def matches_any(path: str, globs: list[str]) -> bool:
    return any(glob_to_regex(glob).match(path) for glob in globs)


@dataclass
class Config:
    path: pathlib.Path
    state_dir: pathlib.Path
    control_root: pathlib.Path
    worker_model: str
    worker_command: list[str]
    permission_mode: str
    max_iterations_factor: int
    max_iterations_extra: int
    milestone_wall_s: float
    iteration_timeout_s: float
    iteration_usd: float
    no_progress_iterations: int
    same_failure_iterations: int
    trusted_baseline_commit: str
    trusted_manifest_sha256: str
    loop_clone: pathlib.Path
    oracle_commands: list[list[str]]
    regression_commands: list[list[str]]
    test_globs: list[str]
    mutable_globs: list[str]
    new_test_globs: list[str]
    unit_test_ran_pattern: str
    worker_env: dict[str, str] = field(default_factory=dict)
    oracle_env: dict[str, str] = field(default_factory=dict)
    hardened: bool = False  # unique clone per iteration, done-unit re-run, runner-owned scratch root
    scratch_root: pathlib.Path | None = None
    protected_extra_globs: list[str] = field(default_factory=list)  # protected like protected_paths.txt
    oracle_ignored_globs: list[str] = field(default_factory=list)  # build output the oracle may leave
    config_sha256: str = ""


def _is_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _is_num(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _str_list(value: Any) -> bool:
    return isinstance(value, list) and all(isinstance(item, str) for item in value)


def _cmd_list(value: Any) -> bool:
    return isinstance(value, list) and all(_str_list(item) and item for item in value)


def _resolve_env_value(value: str, control_root: pathlib.Path) -> str:
    """A value that starts with ./ or ../ is a relative path: resolve it against the control
    root. Any other value (a flag, a number, an absolute path) is used as written."""
    if value.startswith(("./", "../")) or value in (".", ".."):
        return os.path.normpath(control_root / value)
    return value


def file_sha256(path: pathlib.Path) -> str | None:
    try:
        return hashlib.sha256(path.read_bytes()).hexdigest()
    except OSError:
        return None


def load_config(path: pathlib.Path, require_trusted: bool = True, require_hardened: bool = False) -> Config:
    try:
        data = path.read_bytes()
        raw = json.loads(data.decode("utf-8"))
    except (OSError, ValueError) as error:
        raise StateError(f"config: cannot read {path}: {error}") from None
    digest = hashlib.sha256(data).hexdigest()
    if not isinstance(raw, dict):
        raise StateError("config: top level is not an object")

    def need(key: str, check: Any, what: str) -> Any:
        if key not in raw:
            raise StateError(f"config: missing key {key}")
        if not check(raw[key]):
            raise StateError(f"config: {key} must be {what}")
        return raw[key]

    is_str = lambda v: isinstance(v, str) and bool(v)
    nonneg_int = lambda v: _is_int(v) and v >= 0
    pos_int = lambda v: _is_int(v) and v > 0
    pos_num = lambda v: _is_num(v) and v > 0
    values = dict(
        worker_model=need("worker_model", is_str, "a non-empty string"),
        worker_command=need("worker_command", lambda v: _str_list(v) and "{prompt}" in v,
                            "an argument array containing {prompt}"),
        permission_mode=need("permission_mode", is_str, "a non-empty string"),
        max_iterations_factor=need("max_iterations_factor", nonneg_int, "a non-negative integer"),
        max_iterations_extra=need("max_iterations_extra", nonneg_int, "a non-negative integer"),
        milestone_wall_s=need("milestone_wall_s", pos_num, "a positive number"),
        iteration_timeout_s=need("iteration_timeout_s", pos_num, "a positive number"),
        iteration_usd=need("iteration_usd", pos_num, "a positive number"),
        no_progress_iterations=need("no_progress_iterations", pos_int, "a positive integer"),
        same_failure_iterations=need("same_failure_iterations", pos_int, "a positive integer"),
        trusted_baseline_commit=need("trusted_baseline_commit", lambda v: isinstance(v, str), "a string"),
        trusted_manifest_sha256=need("trusted_manifest_sha256", lambda v: isinstance(v, str), "a string"),
        oracle_commands=need("oracle_commands", lambda v: _cmd_list(v) and bool(v),
                             "a non-empty array of argument arrays"),
        regression_commands=need("regression_commands", _cmd_list, "an array of argument arrays"),
        test_globs=need("test_globs", _str_list, "an array of strings"),
        mutable_globs=need("mutable_globs", _str_list, "an array of strings"),
        new_test_globs=need("new_test_globs", _str_list, "an array of strings"),
        unit_test_ran_pattern=need("unit_test_ran_pattern",
                                   lambda v: isinstance(v, str) and "{unit_test}" in v,
                                   "a regular expression containing {unit_test}"),
    )
    loop_clone = need("loop_clone", is_str, "a non-empty string")
    try:
        re.compile(values["unit_test_ran_pattern"].replace("{unit_test}", "x"))
    except re.error as error:
        raise StateError(f"config: unit_test_ran_pattern is not a regular expression: {error}") from None
    if not any("{unit_test}" in arg for command in values["oracle_commands"] for arg in command):
        raise StateError("config: no command in oracle_commands contains {unit_test}")
    if require_trusted:
        for key in ("trusted_baseline_commit", "trusted_manifest_sha256"):
            if not values[key]:
                raise StateError(f"config: {key} is empty; the controller must set it before a run")
    config_dir = path.resolve().parent
    control_root = pathlib.Path(raw.get("control_root") or os.getcwd()).resolve()
    envs = {}
    for key in ("worker_env", "oracle_env"):
        given = raw.get(key, {})
        if not isinstance(given, dict) or not all(isinstance(k, str) and k and isinstance(v, str)
                                                  for k, v in given.items()):
            raise StateError(f"config: {key} must be an object of strings to strings")
        envs[key] = {k: _resolve_env_value(v, control_root) for k, v in given.items()}
    state_dir = pathlib.Path(raw.get("state_dir") or config_dir)
    if not state_dir.is_absolute():
        state_dir = config_dir / state_dir
    clone = pathlib.Path(loop_clone)
    if not clone.is_absolute():
        clone = control_root / clone
    hardened = raw.get("hardened", False)
    if not isinstance(hardened, bool):
        raise StateError("config: hardened must be true or false")
    if require_hardened and not hardened:
        raise StateError("config: hardened must be true for the command-line runner")
    extras: dict[str, Any] = {"hardened": hardened, "config_sha256": digest}
    for key in ("protected_extra_globs", "oracle_ignored_globs"):
        given = raw.get(key, [])
        if not _str_list(given):
            raise StateError(f"config: {key} must be an array of strings")
        extras[key] = given
    if hardened:
        for command in values["oracle_commands"]:
            if any("{unit_test}" in arg and arg != "{unit_test}" for arg in command):
                raise StateError("config: with hardened, {unit_test} must be a whole argument")
        scratch = need("scratch_root", is_str, "a non-empty string")
        scratch_path = pathlib.Path(scratch)
        if not scratch_path.is_absolute():
            scratch_path = control_root / scratch_path
        scratch_path = pathlib.Path(os.path.normpath(scratch_path))
        real_scratch, real_root = os.path.realpath(scratch_path), os.path.realpath(control_root)
        if real_scratch == real_root or real_scratch.startswith(real_root + os.sep) or real_root.startswith(
                real_scratch + os.sep):
            raise StateError("config: scratch_root must be outside the controlling checkout")
        extras["scratch_root"] = scratch_path
    return Config(path=path, state_dir=state_dir, control_root=control_root,
                  loop_clone=pathlib.Path(os.path.normpath(clone)), **values, **envs, **extras)


def read_glob_file(path: pathlib.Path) -> list[str]:
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as error:
        raise StateError(f"config: cannot read {path}: {error}") from None
    lines = [line.strip() for line in text.splitlines()]
    return [line for line in lines if line and not line.startswith("#")]


def check_id(value: Any, what: str) -> str:
    if not isinstance(value, str) or not ID_RE.match(value):
        raise StateError(f"checklist: bad {what} {value!r}")
    return value


def load_checklist(path: pathlib.Path) -> dict[str, Any]:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise StateError(f"checklist: cannot read {path}: {error}") from None
    if not isinstance(data, dict) or not isinstance(data.get("units"), list):
        raise StateError("checklist: expected an object with a units array")
    check_id(data.get("milestone"), "milestone")
    if not isinstance(data.get("baseline"), str) or not data["baseline"]:
        raise StateError("checklist: baseline must be a non-empty string")
    if not data["units"]:
        raise StateError("checklist: it has no unit; an empty list is not a finished milestone")
    seen: set[str] = set()
    for unit in data["units"]:
        if not isinstance(unit, dict):
            raise StateError("checklist: a unit is not an object")
        unit_id = check_id(unit.get("id"), "unit id")
        if unit_id in seen:
            raise StateError(f"checklist: duplicate unit id {unit_id}")
        seen.add(unit_id)
        for key in ("spec", "test"):
            if not isinstance(unit.get(key), str):
                raise StateError(f"checklist: unit {unit_id}: {key} must be a string")
        if not TEST_NAME_RE.match(unit["test"]):
            raise StateError(f"checklist: unit {unit_id}: test {unit['test']!r} is not a test name")
        if not _is_int(unit.get("spec_line")) or not _is_int(unit.get("iterations")) or unit["iterations"] < 0:
            raise StateError(f"checklist: unit {unit_id}: spec_line and iterations must be integers")
        if not _str_list(unit.get("deps")):
            raise StateError(f"checklist: unit {unit_id}: deps must be an array of strings")
        if unit.get("status") not in STATUSES:
            raise StateError(f"checklist: unit {unit_id}: status must be one of {STATUSES}")
        if unit.get("kept_commit") is not None and not isinstance(unit["kept_commit"], str):
            raise StateError(f"checklist: unit {unit_id}: kept_commit must be a string or null")
    for unit in data["units"]:
        for dep in unit["deps"]:
            if dep not in seen:
                raise StateError(f"checklist: unit {unit['id']}: unknown dependency {dep}")
    return data


def save_checklist(path: pathlib.Path, data: dict[str, Any]) -> None:
    atomic_write(path, json.dumps(data, indent=2) + "\n")


def next_unit(data: dict[str, Any]) -> dict[str, Any] | None:
    done = {unit["id"] for unit in data["units"] if unit["status"] == "done"}
    for unit in data["units"]:
        if unit["status"] == "pending" and all(dep in done for dep in unit["deps"]):
            return unit
    return None


def load_run_state(path: pathlib.Path) -> dict[str, Any]:
    state: dict[str, Any] = {"elapsed_s": 0.0, "iterations": 0, "since_progress": 0,
                             "last_failure": None, "same_count": 0, "kept_sha": None}
    if not path.exists():
        if (path.parent / "results.tsv").exists():
            raise StateError(f"state: {path.name} is missing but results.tsv exists; "
                             "deleting it would reset the budgets, a human must restore it")
        return state
    try:
        loaded = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise StateError(f"state: cannot read {path}: {error}") from None
    if not isinstance(loaded, dict):
        raise StateError("state: run_state.json is not an object")
    state.update(loaded)
    if state["kept_sha"] is not None and not isinstance(state["kept_sha"], str):
        raise StateError("state: kept_sha must be a string or null")
    counters = ("iterations", "since_progress", "same_count")
    if not _is_num(state["elapsed_s"]) or not all(_is_int(state[key]) for key in counters):
        raise StateError("state: run_state.json has a field of the wrong type")
    return state


def save_run_state(path: pathlib.Path, state: dict[str, Any]) -> None:
    atomic_write(path, json.dumps(state, indent=2) + "\n")


def _cell(value: object) -> str:
    return str(value).replace("\t", " ").replace("\r", " ").replace("\n", " ")


def append_result(path: pathlib.Path, row: dict[str, object]) -> None:
    try:
        text = path.read_text(encoding="utf-8")
    except FileNotFoundError:
        text = "\t".join(RESULT_COLUMNS) + "\n"
    text += "\t".join(_cell(row[column]) for column in RESULT_COLUMNS) + "\n"
    atomic_write(path, text)


# Process helpers shared by the runner ------------------------------------------

class Stop(Exception):
    """A stop of the loop; `reason` is printed as the last line."""

    def __init__(self, reason: str) -> None:
        super().__init__(reason)
        self.reason = reason


@contextlib.contextmanager
def milestone_lock(directory: pathlib.Path) -> Iterator[None]:
    """One runner process per milestone: a non-blocking flock on `<M>/.lock`, held until exit."""
    if not directory.is_dir():  # no milestone folder: the lock lives in the loop folder
        directory = directory.parent
        directory.mkdir(parents=True, exist_ok=True)
    handle = open(directory / ".lock", "a")
    try:
        try:
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            raise Stop(f"runner busy: another loop_runner process holds {directory / '.lock'}") from None
        yield
    finally:
        handle.close()


class SecurityStop(Stop):
    """A stop that means a protected input was touched; it stays set in the state until `clear-stop`."""


class GitFailure(Stop):
    """A runner git command failed; inside an iteration this is a failed iteration."""

    def __init__(self, reason: str, command: str, line: str) -> None:
        super().__init__(reason)
        self.command, self.line = command, line


@dataclass
class CmdResult:
    returncode: int
    output: str
    timed_out: bool = False


RunCommand = Callable[..., CmdResult]  # (args, cwd, timeout_s, extra_env=None) -> CmdResult
OUTPUT_LIMIT = 2_000_000
DROPPED_ENV = ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_COMMON_DIR")


def real_run_command(args: list[str], cwd: str, timeout_s: float | None,
                     extra_env: dict[str, str] | None = None) -> CmdResult:
    """Run an argument list (never a shell) in its own process group.

    Output goes to a temporary file, not a pipe, so a child left behind cannot
    hold the call open. The whole group is killed when the call ends, however it
    ends (normal exit, timeout, KeyboardInterrupt), so no background child lives on.
    """
    env = {key: value for key, value in os.environ.items() if key not in DROPPED_ENV}
    env.update(extra_env or {})
    with tempfile.TemporaryFile() as sink:
        try:
            proc = subprocess.Popen(args, cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=sink,
                                    stderr=subprocess.STDOUT, start_new_session=True, shell=False)
        except OSError as error:
            return CmdResult(127, f"cannot start {args[0]}: {error}")
        timed_out = False
        try:
            try:
                proc.wait(timeout=timeout_s)
            except subprocess.TimeoutExpired:
                timed_out = True
        finally:
            with contextlib.suppress(ProcessLookupError, PermissionError):
                os.killpg(proc.pid, signal.SIGKILL)  # the group id outlives the reaped leader
            with contextlib.suppress(subprocess.TimeoutExpired):
                proc.wait(timeout=5)
        sink.seek(0)
        output = sink.read(OUTPUT_LIMIT).decode("utf-8", "replace")
    return CmdResult(proc.returncode if proc.returncode is not None else -9, output, timed_out)


@dataclass
class Failure:
    command: str
    line: str
    evidence: str
    stop: str | None = None  # when set, the loop stops with this reason after recording
    status: str | None = None  # when set, the unit's status after recording (`blocked`)
    security: bool = False  # a security stop is written to the state and refuses every later call


def first_line(text: str) -> str:
    for line in text.splitlines():
        if line.strip():
            return line.strip()[:200]
    return "(no output)"


ERROR_LINE_RE = re.compile(r"^error|panicked at|^test .* FAILED$|^test result: FAILED")


def clean_text(text: str) -> str:
    """No control characters (they would forge lines in a log or a terminal); stripped."""
    return "".join(" " if ord(ch) < 32 or ord(ch) == 127 else ch for ch in text).strip()


def error_line(text: str, tree_paths: list[str]) -> str:
    """The first line that looks like an error (cargo `error`, a panic, a FAILED test), else
    the first non-empty line, at most 200 characters, with each of `tree_paths` (longest first)
    replaced by `<tree>`: the scratch path differs every iteration and must not defeat the
    same-failure rule."""
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    chosen = next((line for line in lines if ERROR_LINE_RE.search(line)), lines[0] if lines else "(no output)")
    return normalise_paths(chosen, tree_paths)[:200]


def normalise_paths(text: str, tree_paths: list[str]) -> str:
    for path in sorted({p for p in tree_paths if p}, key=len, reverse=True):
        text = text.replace(path, "<tree>")
    return text


def ran_by_name(pattern: str, test: str, output: str) -> bool:
    """The one definition of "this test ran and passed by name": the configured pattern with
    {unit_test} replaced by the escaped name, matched with MULTILINE so ^ and $ mean lines."""
    return re.search(pattern.replace("{unit_test}", re.escape(test)), output, re.MULTILINE) is not None


def ran_and_passed(pattern: str, test: str, output: str) -> bool:
    """`ran_by_name` and also a line that is exactly `test <name> ... ok` (libtest prints a test's
    full path, so a test in a module, or one whose name merely ends with the unit's, never counts).
    The one definition used by conformance_done.py and by the hardened runner."""
    exact = re.search(rf"^test {re.escape(test)} \.\.\. ok$", output, re.MULTILINE)
    return exact is not None and ran_by_name(pattern, test, output)


def subst(arg: str, mapping: dict[str, str]) -> str:
    for key, value in mapping.items():
        arg = arg.replace("{" + key + "}", value)
    return arg
