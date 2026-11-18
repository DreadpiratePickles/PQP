"""Build-down loop runner: the mechanical protection of the frozen files.

Usage (run from the controlling checkout, the repository root):
  python3.11 scripts/loop_runner.py check-config [--config PATH]
  python3.11 scripts/loop_runner.py run --milestone M [--config PATH] [--reset-stops]
  python3.11 scripts/loop_runner.py status --milestone M [--config PATH]
  python3.11 scripts/loop_runner.py baseline --milestone M [--config PATH]

The runner, not a model, picks each unit of the milestone's checklist and
starts one worker per iteration in a separate clone (`loop_clone`, its own git
directory, so the worker cannot reach the controlling repository's refs, hooks
or configuration through git). `loop/<M>/kept` lives only in the controlling
repository; its SHA is pinned in `run_state.json` and checked before every
iteration (`kept moved`). After the worker exits the runner fetches the
iteration branch by path, decides from the controlling repository's objects
whether a protected path changed, runs the oracle in a scratch worktree whose
protected paths are checked out again from the kept SHA and made read-only,
verifies afterwards that they are unchanged, and keeps the commit
(`git update-ref`, only from the pinned SHA, only forward) or leaves it as
evidence. Every git command goes through one helper that disables hooks,
file-system monitors and external diff tools.
Config default: stages/02_build/loop/config.json. Optional config keys:
`control_root` (the controlling checkout; default: the current directory) and
`state_dir` (where checklist, results and state live; default: the config's
directory). State is written with write-then-rename: `<M>/checklist.json`,
`results.tsv`, `evidence/<unit>-<n>.txt`, `run_state.json`.
`new_test_globs` names the only places a new test file may appear;
`unit_test_ran_pattern` must match the unit's oracle output (zero tests run is
a failure). `run --reset-stops` zeroes the no-progress and same-failure
counters after a human dealt with such a stop (iterations and wall time are
never reset). On "checklist empty" the regression commands run once more on a
scratch tree of the kept SHA, and the exit is 0 only if they pass.

Exit 0 only for "checklist empty" with the oracle green. Exit 3 for every
other stop; the reason is the LAST line of standard output and starts with one
of: `iteration budget spent`, `wall time spent`, `no progress`,
`same failure`, `protected path changed: <path>`,
`protected path changed during oracle: <path>`, `worker blocked`,
`no runnable unit`, `kept moved`, `config: ...`, `checklist: ...`, `state: ...`,
`manifest hash differs`, `trusted baseline differs`, `git: ...`,
`interrupted`. Exit 2 is a usage error.
The runner never moves `main` and has no remote command.

Limits: worker and runner are the same operating-system user, so this detects
tampering through the worker's commits and through the oracle run; it does not
sandbox a worker that writes into the controlling checkout by absolute path
(its clone has no remote, but a worker could add one). A process that calls
setsid escapes the group kill. A crash between moving `kept` and saving
`run_state.json` shows up as `kept moved` and needs a human.
"""
from __future__ import annotations

import argparse
import contextlib
import hashlib
import json
import os
import pathlib
import re
import shutil
import sys
import tempfile
import time
from typing import Any, Callable, Iterator

import loop_state as ls
from loop_state import CmdResult, Failure, GitFailure, RunCommand, Stop
from loop_state import first_line as _first_line, real_run_command, subst as _subst

DEFAULT_CONFIG = "stages/02_build/loop/config.json"
DEFAULT_PROMPT = ("Implement exactly the one unit below (or every unit listed) in this clone. "
                  "Change only the mutable files, never a test that exists or a protected file, "
                  "commit explicit files only. If you cannot proceed, write the reason "
                  "to BLOCKED.md and stop.")
EVIDENCE_LINES = 60
CHUNK = 200
GIT_FLAGS = ["-c", "core.hooksPath=/dev/null", "-c", "core.fsmonitor=false",
             "-c", "diff.external=", "-c", "protocol.file.allow=always"]
GIT_ENV = {"GIT_CONFIG_NOSYSTEM": "1", "GIT_LITERAL_PATHSPECS": "1", "GIT_TERMINAL_PROMPT": "0"}
SPECIAL_MODES = ("120000", "160000")  # symlink, submodule


class Runner:
    def __init__(self, cfg: ls.Config, run_command: RunCommand = real_run_command,
                 clock: Callable[[], float] = time.monotonic,
                 out: Callable[[str], None] = print) -> None:
        self.cfg = cfg
        self._run_command = run_command
        self._clock = clock
        self._out = out
        self.command_log: list[list[str]] = []
        self._elapsed = 0.0

    # Process helpers ------------------------------------------------------

    def _exec(self, args: list[str], cwd: pathlib.Path, timeout_s: float | None = None,
              extra_env: dict[str, str] | None = None) -> CmdResult:
        self.command_log.append(list(args))
        return self._run_command(list(args), str(cwd), timeout_s, extra_env)

    def _run_git(self, repo: pathlib.Path, *args: str) -> CmdResult:
        """The one place a git command line is built (hardened) and logged."""
        return self._exec(["git", *GIT_FLAGS, "-C", str(repo), *args], self.cfg.control_root,
                          None, GIT_ENV)

    def _git(self, repo: pathlib.Path, *args: str, fatal: bool = False) -> str:
        """Run git; a failure is a GitFailure (a failed iteration) or, with fatal, a Stop."""
        result = self._run_git(repo, *args)
        if result.returncode != 0:
            name = " ".join(args[:2]) if args[0] == "worktree" else args[0]
            line = _first_line(result.output)
            if fatal:
                raise Stop(f"git: {name} failed: {line}")
            raise GitFailure(f"git: {name} failed: {line}", f"git {name}", line)
        return result.output.rstrip("\n")

    # Paths and globs ------------------------------------------------------

    def _loop_dir(self, milestone: str) -> pathlib.Path:
        return self.cfg.state_dir / milestone

    def _load_checklist(self, milestone: str) -> dict[str, Any]:
        ls.check_id(milestone, "milestone")
        return ls.load_checklist(self._loop_dir(milestone) / "checklist.json")

    def _protected_globs(self) -> list[str]:
        return ls.read_glob_file(self.cfg.state_dir / "protected_paths.txt")

    def _tree(self, ref: str) -> list[str]:
        out = self._git(self.cfg.control_root, "ls-tree", "-r", "--name-only", "-z", ref)
        return [path for path in out.split("\0") if path]

    def _protected_set(self, base: str) -> set[str]:
        globs = self._protected_globs() + self.cfg.test_globs
        return {path for path in self._tree(base) if ls.matches_any(path, globs)}

    def _changes(self, base: str, head: str) -> list[tuple[str, str, str]]:
        """(status, new mode, path) for every path that differs; renames are delete plus add."""
        raw = self._git(self.cfg.control_root, "diff", "--raw", "-z", "--no-renames", base, head)
        tokens = raw.split("\0")
        changes = []
        for meta, path in zip(tokens[0::2], tokens[1::2]):
            if meta.startswith(":"):
                fields = meta[1:].split()
                changes.append((fields[4][:1], fields[1], path))
        return changes

    # Start checks ---------------------------------------------------------

    def _check_manifest(self) -> None:
        try:
            digest = hashlib.sha256((self.cfg.control_root / "protected.sha256").read_bytes()).hexdigest()
        except OSError as error:
            raise Stop(f"manifest hash differs: cannot read protected.sha256: {error}") from None
        if digest != self.cfg.trusted_manifest_sha256:
            raise Stop("manifest hash differs: protected.sha256 does not hash to trusted_manifest_sha256")

    def _prepare(self, milestone: str, checklist: dict[str, Any]) -> None:
        """Create `kept` if needed and compare protected paths with the trusted baseline."""
        root = self.cfg.control_root
        baseline = self._git(root, "rev-parse", "--verify", f"{checklist['baseline']}^{{commit}}", fatal=True)
        ref = f"refs/heads/loop/{milestone}/kept"
        if self._run_git(root, "rev-parse", "--verify", "-q", ref).returncode != 0:
            self._git(root, "update-ref", ref, baseline, "", fatal=True)
        kept = self._git(root, "rev-parse", ref, fatal=True)
        trusted = self.cfg.trusted_baseline_commit
        if self._run_git(root, "rev-parse", "--verify", "-q", f"{trusted}^{{commit}}").returncode != 0:
            raise Stop("trusted baseline differs: trusted_baseline_commit is not a commit")
        globs = self._protected_globs() + self.cfg.test_globs
        for status, _mode, path in self._changes(trusted, kept):
            if status != "A" and ls.matches_any(path, globs):
                raise Stop(f"trusted baseline differs: {path} changed between the trusted baseline and kept")

    def _check_kept(self, milestone: str, state: dict[str, Any]) -> str:
        ref = f"refs/heads/loop/{milestone}/kept"
        actual = self._git(self.cfg.control_root, "rev-parse", ref, fatal=True)
        if state["kept_sha"] is None:
            state["kept_sha"] = actual
        elif state["kept_sha"] != actual:
            raise Stop(f"kept moved: {ref} is {actual[:12]}, the runner recorded {state['kept_sha'][:12]}")
        return actual

    # The clone ------------------------------------------------------------

    def _ensure_clone(self, clone: pathlib.Path) -> None:
        root = self.cfg.control_root
        if not clone.exists():
            self._git(root, "clone", "--no-hardlinks", "--no-checkout", str(root), str(clone), fatal=True)
            self._git(clone, "remote", "remove", "origin", fatal=True)
        git_dir = self._git(clone, "rev-parse", "--absolute-git-dir", fatal=True)
        if os.path.realpath(git_dir) != os.path.join(os.path.realpath(clone), ".git"):
            raise Stop(f"git: {clone} is not a standalone clone (its git directory is {git_dir})")

    def _start_branch(self, clone: pathlib.Path, branch: str, sha: str) -> Failure | None:
        """Put the clone's tree at `sha` on a fresh branch; refuse if it is not clean."""
        try:
            self._git(clone, "fetch", "--no-tags", str(self.cfg.control_root), sha)
            self._git(clone, "checkout", "-f", "-q", "-B", branch, sha)
            self._git(clone, "clean", "-fdq")
            dirty = self._git(clone, "status", "--porcelain")
        except GitFailure as error:
            return Failure(error.command, error.line, f"{error.command}\n{error.line}\n")
        if dirty:
            line = _first_line(dirty)
            return Failure("clone tree not clean", line, f"clone tree not clean\n{dirty}\n")
        return None

    def _collect(self, clone: pathlib.Path, branch: str, base: str, timed_out: bool,
                 create_only: bool) -> tuple[str, Failure | None]:
        """Fetch the worker's branch into the controlling repository; return (head, failure)."""
        root = self.cfg.control_root
        if timed_out:
            return base, Failure("worker timeout", f"no exit within {self.cfg.iteration_timeout_s}s",
                                 "worker timeout\n")
        self._git(root, "fetch", "--no-tags", str(clone), f"refs/heads/{branch}", fatal=True)
        head = self._git(root, "rev-parse", "FETCH_HEAD", fatal=True)
        args = ["update-ref", f"refs/heads/{branch}", head] + ([""] if create_only else [])
        self._git(root, *args, fatal=True)
        try:
            if int(self._git(root, "rev-list", "--count", f"{base}..{head}")) == 0:
                return head, Failure("no commit", "no new commit", "no commit\n")
            if self._run_git(root, "merge-base", "--is-ancestor", base, head).returncode != 0:
                return head, Failure("history rewritten", "kept is not an ancestor of the worker's commit",
                                     "history rewritten\n")
            dirty = self._git(clone, "status", "--porcelain")
        except GitFailure as error:
            return head, Failure(error.command, error.line, f"{error.command}\n{error.line}\n")
        if dirty:
            return head, Failure("no commit", "working tree not clean", f"no commit\nworking tree not clean\n{dirty}\n")
        return head, None

    # Protection -----------------------------------------------------------

    def _violations(self, base: str, head: str) -> list[str]:
        """Paths the worker changed that it may not change (sorted)."""
        cfg = self.cfg
        pglobs = self._protected_globs()
        protected = self._protected_set(base)
        found: set[str] = set()
        for status, mode, path in self._changes(base, head):
            mutable = ls.matches_any(path, cfg.mutable_globs)
            if mode in SPECIAL_MODES or ls.matches_any(path, pglobs):
                found.add(path)
            elif status == "A":
                if not (mutable or ls.matches_any(path, cfg.new_test_globs)):
                    found.add(path)
            elif path in protected or not mutable:
                found.add(path)
        return sorted(found)

    @contextlib.contextmanager
    def _scratch(self, head: str, base: str) -> Iterator[pathlib.Path]:
        """A detached worktree of `head` (controlling repository) whose protected paths
        come from `base` and are read-only."""
        root = self.cfg.control_root
        temp = pathlib.Path(tempfile.mkdtemp(prefix="cairn-oracle-"))
        tree = temp / "tree"
        try:
            self._git(root, "worktree", "add", "--detach", str(tree), head)
            paths = sorted(self._protected_set(base))
            for start in range(0, len(paths), CHUNK):
                self._git(tree, "checkout", base, "--", *paths[start:start + CHUNK])
            for path in paths:
                target = tree / path
                if target.is_file() and not target.is_symlink():
                    target.chmod(target.stat().st_mode & ~0o222)
            yield tree
        finally:
            self._run_git(root, "worktree", "remove", "--force", str(tree))
            shutil.rmtree(temp, ignore_errors=True)

    def _tampered(self, tree: pathlib.Path, base: str) -> str | None:
        """First protected path in `tree` that differs from `base` (or is missing)."""
        paths = sorted(self._protected_set(base))
        for start in range(0, len(paths), CHUNK):
            out = self._git(tree, "diff", "--name-only", "-z", base, "--", *paths[start:start + CHUNK])
            for path in out.split("\0"):
                if path:
                    return path
        return None

    def _run_commands(self, commands: list[list[str]], mapping: dict[str, str], cwd: pathlib.Path,
                      ran_pattern: str | None = None) -> Failure | None:
        for template in commands:
            args = [_subst(arg, mapping) for arg in template]
            result = self._exec(args, cwd, self.cfg.iteration_timeout_s)
            shown = " ".join(args)
            head = f"failing command: {shown}\nexit status: {result.returncode}\n"
            lines = "\n".join(result.output.splitlines()[:EVIDENCE_LINES]) + "\n"
            if result.timed_out:
                return Failure(shown, "timeout", head + "timed out\n")
            if result.returncode != 0:
                return Failure(shown, _first_line(result.output), head + lines)
            if ran_pattern and any("{unit_test}" in arg for arg in template):
                pattern = ran_pattern.replace("{unit_test}", re.escape(mapping["unit_test"]))
                if not re.search(pattern, result.output):
                    return Failure("unit test did not run", f"no output matches {pattern}",
                                   f"unit test did not run\npattern: {pattern}\n" + head + lines)
        return None

    def _oracle(self, head: str, base: str, commands: list[list[str]], mapping: dict[str, str],
                ran_pattern: str | None) -> Failure | None:
        """Run `commands` on trusted copies; a protected path changed by them is a stop."""
        with self._scratch(head, base) as tree:
            failure = self._run_commands(commands, mapping, tree, ran_pattern)
            tampered = self._tampered(tree, base)
        if tampered:
            reason = f"protected path changed during oracle: {tampered}"
            return Failure("protected path changed during oracle", tampered, reason + "\n", stop=reason)
        return failure

    # Worker ---------------------------------------------------------------

    def _worker_args(self, prompt: str) -> list[str]:
        cfg = self.cfg
        mapping = {"model": cfg.worker_model, "permission_mode": cfg.permission_mode,
                   "iteration_usd": str(cfg.iteration_usd)}
        return [prompt if arg == "{prompt}" else _subst(arg, mapping) for arg in cfg.worker_command]

    def _prompt(self, body: str) -> str:
        try:
            head = (self.cfg.state_dir / "worker_prompt.md").read_text(encoding="utf-8")
        except OSError:
            head = DEFAULT_PROMPT + "\n"
        return head + "\n" + body

    # One iteration --------------------------------------------------------

    def _iterate(self, milestone: str, checklist: dict[str, Any], unit: dict[str, Any],
                 state: dict[str, Any]) -> None:
        cfg, clone, base = self.cfg, self.cfg.loop_clone, state["kept_sha"]
        number = unit["iterations"] + 1
        branch = f"loop/{milestone}/{unit['id']}-{number}"
        started = self._clock()
        failure = self._start_branch(clone, branch, base)
        head = base
        if failure is None:
            previous = self._loop_dir(milestone) / "evidence" / f"{unit['id']}-{number - 1}.txt"
            body = json.dumps(unit, indent=2)
            if number > 1 and previous.exists():
                body += "\n\nEvidence of the previous failed iteration:\n" + previous.read_text(encoding="utf-8")
            result = self._exec(self._worker_args(self._prompt(body)), clone, cfg.iteration_timeout_s)
            blocked = clone / "BLOCKED.md"
            if blocked.exists():
                reason = _first_line(blocked.read_text(encoding="utf-8", errors="replace"))
                blocked.unlink()
                self._record(milestone, checklist, unit, state, number, started, base,
                             Failure("BLOCKED.md", reason, f"worker blocked\n{reason}\n"), status="blocked")
                raise Stop(f"worker blocked: {unit['id']}: {reason}")
            try:
                head, failure = self._collect(clone, branch, base, result.timed_out, create_only=True)
                if failure is None:
                    violations = self._violations(base, head)
                    if violations:
                        reason = f"protected path changed: {violations[0]}"
                        failure = Failure("protected path changed", violations[0],
                                          reason + "\n" + "\n".join(violations) + "\n", stop=reason)
                if failure is None:
                    mapping = {"milestone": milestone, "unit": unit["id"], "unit_test": unit["test"]}
                    failure = self._oracle(head, base, cfg.oracle_commands + cfg.regression_commands,
                                           mapping, cfg.unit_test_ran_pattern)
                if failure is None:
                    if self._run_git(cfg.control_root, "merge-base", "--is-ancestor", base, head).returncode != 0:
                        failure = Failure("not a fast-forward", "kept is not an ancestor", "not a fast-forward\n")
                    else:
                        self._git(cfg.control_root, "update-ref", f"refs/heads/loop/{milestone}/kept",
                                  head, base, fatal=True)
                        state["kept_sha"] = head
            except GitFailure as error:
                failure = Failure(error.command, error.line, f"{error.command}\n{error.line}\n")
        self._record(milestone, checklist, unit, state, number, started, head, failure)
        if failure is not None and failure.stop:
            raise Stop(failure.stop)

    def _record(self, milestone: str, checklist: dict[str, Any], unit: dict[str, Any],
                state: dict[str, Any], number: int, started: float, commit: str,
                failure: Failure | None, status: str | None = None) -> None:
        loop_dir = self._loop_dir(milestone)
        seconds = round(self._clock() - started, 1)
        state["iterations"] += 1
        unit["iterations"] = number
        if failure is None:
            unit["status"], unit["kept_commit"] = "done", commit
            state["since_progress"], state["same_count"], state["last_failure"] = 0, 0, None
        else:
            if status:
                unit["status"] = status
            ls.atomic_write(loop_dir / "evidence" / f"{unit['id']}-{number}.txt", failure.evidence)
            key = [unit["id"], failure.command, failure.line]
            state["same_count"] = state["same_count"] + 1 if state["last_failure"] == key else 1
            state["last_failure"] = key
            state["since_progress"] += 1
        ls.append_result(loop_dir / "results.tsv", {
            "iteration": state["iterations"], "unit": unit["id"], "kept": "yes" if failure is None else "no",
            "first_failing_command": failure.command if failure else "",
            "first_error_line": failure.line if failure else "", "seconds": seconds, "commit": commit})
        state["elapsed_s"] = self._elapsed
        ls.save_checklist(loop_dir / "checklist.json", checklist)
        ls.save_run_state(loop_dir / "run_state.json", state)

    # Control flow ---------------------------------------------------------

    def run(self, milestone: str, reset_stops: bool = False) -> tuple[int, str]:
        """Run the loop; return (exit code, reason)."""
        try:
            return self._run(milestone, reset_stops)
        except (Stop, ls.StateError) as error:
            return 3, error.reason if isinstance(error, Stop) else str(error)
        except KeyboardInterrupt:
            return 3, "interrupted"
        except Exception as error:  # last resort: a stop, never a traceback
            return 3, f"internal error: {type(error).__name__}: {error}"

    def _run(self, milestone: str, reset_stops: bool) -> tuple[int, str]:
        cfg = self.cfg
        checklist = self._load_checklist(milestone)
        self._check_manifest()
        self._prepare(milestone, checklist)
        self._ensure_clone(cfg.loop_clone)
        state_path = self._loop_dir(milestone) / "run_state.json"
        state = ls.load_run_state(state_path)
        if reset_stops:
            state["since_progress"], state["same_count"], state["last_failure"] = 0, 0, None
        base_elapsed, began = float(state["elapsed_s"]), self._clock()
        budget = cfg.max_iterations_factor * len(checklist["units"]) + cfg.max_iterations_extra
        self._out(f"results: {self._loop_dir(milestone) / 'results.tsv'}")
        try:
            while True:
                self._elapsed = base_elapsed + (self._clock() - began)
                kept = self._check_kept(milestone, state)
                unit = ls.next_unit(checklist)
                if all(u["status"] == "done" for u in checklist["units"]):
                    failure = self._final_oracle(milestone, kept)
                    if failure:
                        return 3, failure.stop or f"oracle red on kept: {failure.command}: {failure.line}"
                    return 0, "checklist empty"
                for stopped, reason in (
                        (state["iterations"] >= budget, "iteration budget spent"),
                        (self._elapsed >= cfg.milestone_wall_s, "wall time spent"),
                        (state["since_progress"] >= cfg.no_progress_iterations, "no progress"),
                        (state["same_count"] >= cfg.same_failure_iterations, "same failure")):
                    if stopped:
                        return 3, reason
                if unit is None:
                    return 3, "no runnable unit: pending units wait on dependencies that are not done"
                self._out(f"iteration {state['iterations'] + 1}: unit {unit['id']}")
                self._iterate(milestone, checklist, unit, state)
        finally:
            state["elapsed_s"] = self._elapsed
            ls.save_run_state(state_path, state)

    def _final_oracle(self, milestone: str, kept: str) -> Failure | None:
        return self._oracle(kept, kept, self.cfg.regression_commands, {"milestone": milestone}, None)

    # Status and baseline --------------------------------------------------

    def status(self, milestone: str) -> tuple[int, str]:
        checklist = self._load_checklist(milestone)
        state = ls.load_run_state(self._loop_dir(milestone) / "run_state.json")
        counts = {s: sum(u["status"] == s for u in checklist["units"]) for s in ls.STATUSES}
        return 0, (f"milestone {milestone}: pending {counts['pending']}, done {counts['done']}, "
                   f"blocked {counts['blocked']}, iterations used {state['iterations']}, "
                   f"wall seconds used {round(float(state['elapsed_s']))}")

    def baseline(self, milestone: str) -> tuple[int, str]:
        """One worker, the whole milestone, same protection and oracle, in a second clone."""
        cfg, root = self.cfg, self.cfg.control_root
        checklist = self._load_checklist(milestone)
        self._check_manifest()
        clone = pathlib.Path(str(cfg.loop_clone) + "-baseline")
        base = self._git(root, "rev-parse", f"{checklist['baseline']}^{{commit}}", fatal=True)
        self._ensure_clone(clone)
        branch = f"loop/{milestone}/baseline-single"
        started = self._clock()
        head, green, regression_green = base, 0, False
        failure = self._start_branch(clone, branch, base)
        if failure is None:
            body = "Every unit of the milestone:\n" + json.dumps(checklist["units"], indent=2)
            result = self._exec(self._worker_args(self._prompt(body)), clone, cfg.iteration_timeout_s)
            try:
                head, failure = self._collect(clone, branch, base, result.timed_out, create_only=False)
                violations = self._violations(base, head) if failure is None else []
                if violations:
                    failure = Failure("protected path changed", violations[0], "")
                if failure is None:
                    with self._scratch(head, base) as tree:
                        for unit in checklist["units"]:
                            mapping = {"milestone": milestone, "unit": unit["id"], "unit_test": unit["test"]}
                            green += self._run_commands(cfg.oracle_commands, mapping, tree,
                                                        cfg.unit_test_ran_pattern) is None
                        regression_green = self._run_commands(cfg.regression_commands,
                                                              {"milestone": milestone}, tree) is None
                        tampered = self._tampered(tree, base)
                    if tampered:
                        failure = Failure("protected path changed during oracle", tampered, "")
            except GitFailure as error:
                failure = Failure(error.command, error.line, "")
        seconds = round(self._clock() - started, 1)
        lines = [f"# Loop single-pass baseline: {milestone}", ""]
        if failure:
            lines += [f"stopped: {failure.command}: {failure.line}"]
        lines += [f"units green: {green} of {len(checklist['units'])}",
                  f"regression commands green: {'yes' if regression_green else 'no'}",
                  f"seconds: {seconds}", f"commit: {head}", ""]
        ls.atomic_write(root / "stages" / "02_build" / "output" / "loop_baseline.md", "\n".join(lines))
        if failure and failure.command.startswith("protected path changed"):
            return 3, f"{failure.command}: {failure.line}"
        return 0, f"baseline: {green} of {len(checklist['units'])} units green"


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(prog="loop_runner.py", add_help=True)
    parser.add_argument("command", choices=["check-config", "run", "status", "baseline"])
    parser.add_argument("--milestone")
    parser.add_argument("--config", default=DEFAULT_CONFIG)
    parser.add_argument("--reset-stops", action="store_true")
    try:
        args = parser.parse_args(argv)
    except SystemExit as error:
        return 0 if error.code in (0, None) else 2
    if args.command != "check-config" and not args.milestone:
        print("usage: --milestone is required")
        return 2
    try:
        cfg = ls.load_config(pathlib.Path(args.config), require_trusted=args.command != "status")
        if args.command == "check-config":
            code, reason = 0, "config ok"
        else:
            runner = Runner(cfg)
            if args.command == "run":
                code, reason = runner.run(args.milestone, args.reset_stops)
            elif args.command == "status":
                code, reason = runner.status(args.milestone)
            else:
                code, reason = runner.baseline(args.milestone)
    except (Stop, ls.StateError) as error:
        code, reason = 3, error.reason if isinstance(error, Stop) else str(error)
    except KeyboardInterrupt:
        code, reason = 3, "interrupted"
    except Exception as error:  # never a traceback
        code, reason = 3, f"internal error: {type(error).__name__}: {error}"
    print(reason)
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
