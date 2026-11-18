"""Build-down loop runner: the mechanical protection of the frozen files.

Usage (run from the controlling checkout, the repository root):
  python3.11 scripts/loop_runner.py check-config [--config PATH]
  python3.11 scripts/loop_runner.py run --milestone M [--config PATH] [--reset-stops]
  python3.11 scripts/loop_runner.py status --milestone M [--config PATH]
  python3.11 scripts/loop_runner.py baseline --milestone M [--config PATH]

The runner, not a model, picks each unit of the milestone's checklist and
starts one worker per iteration. Each iteration: delete the clone directory
(`loop_clone`), clone the controlling repository into it, check out a new
branch `loop/<M>/<unit>-<n>` at the kept SHA, and start the worker there (all
before the worker runs, so the clone is still the runner's own). Afterwards the
runner reads `BLOCKED.md` with plain file I/O, fetches the iteration branch BY
PATH from the controlling repository (it never runs git inside a clone the
worker has touched: the clone's config and attributes are the worker's), and
deletes the clone. Only the committed head is taken; uncommitted files never
reach the oracle. `refs/heads/loop/<M>/<unit>-<n>` is then kept in the
controlling repository as evidence, a stale one being replaced. The runner
decides from the controlling repository's objects whether a protected path
changed, runs the oracle in a scratch worktree whose protected paths are
checked out again from the kept SHA and made read-only, verifies afterwards
that they are unchanged and that no new file appeared under a protected glob,
and keeps the commit (`git update-ref`, only from the pinned SHA, only
forward) or leaves it as evidence. `loop/<M>/kept` lives only in the
controlling repository; its SHA is pinned in `run_state.json` and checked
before every iteration (`kept moved`). A missing worker branch or a failed
fetch of it is a failed iteration (`fetch worker branch`), charged to the
budget; a failure of the runner's own bookkeeping in the controlling
repository (update-ref of kept, the scratch tree) stops the loop (`git: ...`).
All git work is in scripts/loop_git.py (one hardened helper).
Config default: stages/02_build/loop/config.json. Optional config keys:
`control_root` (the controlling checkout; default: the current directory),
`state_dir` (where checklist, results and state live; default: the config's
directory), `worker_env` and `oracle_env` (objects of strings added to the
environment of the worker and of every oracle/regression command; a value
starting with ./ or ../ is resolved against the control root, for example a
separate CARGO_TARGET_DIR for each). State is written with write-then-rename:
`<M>/checklist.json`, `results.tsv`, `evidence/<unit>-<n>.txt`, `run_state.json`.
Write order at a keep: first `kept` is moved, then the checklist and
`run_state.json` are saved; a crash in between shows up as `kept moved` and
needs a human.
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
sandbox a worker that writes into the controlling checkout by absolute path, nor
one that poisons a build cache (`CARGO_TARGET_DIR`) the oracle reuses; keep the
worker's and the oracle's caches apart. A process that calls setsid escapes the
group kill.
"""
from __future__ import annotations

import argparse
import contextlib
import hashlib
import json
import pathlib
import re
import sys
import time
from typing import Any, Callable

import loop_state as ls
from loop_git import GIT_ENV, GIT_FLAGS, GitOps  # noqa: F401 (re-exported for tests)
from loop_state import CmdResult, Failure, GitFailure, RunCommand, Stop
from loop_state import first_line as _first_line, real_run_command, subst as _subst

DEFAULT_CONFIG = "stages/02_build/loop/config.json"
DEFAULT_PROMPT = ("Implement exactly the one unit below (or every unit listed) in this clone. "
                  "Change only the mutable files, never a test that exists or a protected file, "
                  "commit explicit files only. If you cannot proceed, write the reason "
                  "to BLOCKED.md and stop.")
EVIDENCE_LINES = 60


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
        self.git_ops = GitOps(cfg, self._exec)

    # Process helpers ------------------------------------------------------

    def _exec(self, args: list[str], cwd: pathlib.Path, timeout_s: float | None = None,
              extra_env: dict[str, str] | None = None) -> CmdResult:
        self.command_log.append(list(args))
        return self._run_command(list(args), str(cwd), timeout_s, extra_env)

    # Paths and globs ------------------------------------------------------

    def _loop_dir(self, milestone: str) -> pathlib.Path:
        return self.cfg.state_dir / milestone

    def _load_checklist(self, milestone: str) -> dict[str, Any]:
        ls.check_id(milestone, "milestone")
        return ls.load_checklist(self._loop_dir(milestone) / "checklist.json")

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
        baseline = self.git_ops.git(root, "rev-parse", "--verify", f"{checklist['baseline']}^{{commit}}", fatal=True)
        ref = f"refs/heads/loop/{milestone}/kept"
        if self.git_ops.run_git(root, "rev-parse", "--verify", "-q", ref).returncode != 0:
            self.git_ops.git(root, "update-ref", ref, baseline, "", fatal=True)
        kept = self.git_ops.git(root, "rev-parse", ref, fatal=True)
        trusted = self.cfg.trusted_baseline_commit
        if self.git_ops.run_git(root, "rev-parse", "--verify", "-q", f"{trusted}^{{commit}}").returncode != 0:
            raise Stop("trusted baseline differs: trusted_baseline_commit is not a commit")
        globs = self.git_ops.protected_globs() + self.cfg.test_globs
        for status, _mode, path in self.git_ops.changes(trusted, kept):
            if status != "A" and ls.matches_any(path, globs):
                raise Stop(f"trusted baseline differs: {path} changed between the trusted baseline and kept")

    def _check_kept(self, milestone: str, state: dict[str, Any]) -> str:
        ref = f"refs/heads/loop/{milestone}/kept"
        actual = self.git_ops.git(self.cfg.control_root, "rev-parse", ref, fatal=True)
        if state["kept_sha"] is None:
            state["kept_sha"] = actual
        elif state["kept_sha"] != actual:
            raise Stop(f"kept moved: {ref} is {actual[:12]}, the runner recorded {state['kept_sha'][:12]}")
        return actual

    def _run_commands(self, commands: list[list[str]], mapping: dict[str, str], cwd: pathlib.Path,
                      ran_pattern: str | None = None) -> Failure | None:
        for template in commands:
            args = [_subst(arg, mapping) for arg in template]
            result = self._exec(args, cwd, self.cfg.iteration_timeout_s, self.cfg.oracle_env)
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
        with self.git_ops.scratch(head, base) as tree:
            failure = self._run_commands(commands, mapping, tree, ran_pattern)
            tampered = self.git_ops.tampered(tree, base)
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

    def _start(self, clone: pathlib.Path, branch: str, sha: str) -> Failure | None:
        """A fresh clone at `sha` (before the worker starts); a git failure is a failed iteration."""
        try:
            self.git_ops.prepare_clone(clone, branch, sha)
        except GitFailure as error:
            return Failure(error.command, error.line, f"{error.command}\n{error.line}\n")
        return None

    def _collect(self, clone: pathlib.Path, branch: str, base: str,
                 timed_out: bool) -> tuple[str, Failure | None]:
        """Fetch the worker's branch into the controlling repository, delete the clone,
        keep the branch there as evidence; return (head, failure)."""
        ops = self.git_ops
        sha, reason = ops.fetch_branch(clone, branch)
        ops.remove_clone(clone)
        if sha is not None:
            ops.keep_branch(branch, sha)
        if timed_out:
            return base, Failure("worker timeout", f"no exit within {self.cfg.iteration_timeout_s}s",
                                 "worker timeout\n")
        if sha is None:
            return base, Failure("fetch worker branch", reason, f"fetch worker branch\n{reason}\n")
        try:
            if int(ops.git(self.cfg.control_root, "rev-list", "--count", f"{base}..{sha}")) == 0:
                return sha, Failure("no commit", "no new commit", "no commit\n")
            if ops.run_git(self.cfg.control_root, "merge-base", "--is-ancestor", base, sha).returncode != 0:
                return sha, Failure("history rewritten", "kept is not an ancestor of the worker's commit",
                                    "history rewritten\n")
        except GitFailure as error:
            return sha, Failure(error.command, error.line, f"{error.command}\n{error.line}\n")
        return sha, None

    def _iterate(self, milestone: str, checklist: dict[str, Any], unit: dict[str, Any],
                 state: dict[str, Any]) -> None:
        cfg, clone, base = self.cfg, self.cfg.loop_clone, state["kept_sha"]
        number = unit["iterations"] + 1
        branch = f"loop/{milestone}/{unit['id']}-{number}"
        started = self._clock()
        head = base
        try:
            failure = self._start(clone, branch, base)
            if failure is None:
                previous = self._loop_dir(milestone) / "evidence" / f"{unit['id']}-{number - 1}.txt"
                body = json.dumps(unit, indent=2)
                if number > 1 and previous.exists():
                    body += "\n\nEvidence of the previous failed iteration:\n" + previous.read_text(encoding="utf-8")
                result = self._exec(self._worker_args(self._prompt(body)), clone,
                                    cfg.iteration_timeout_s, cfg.worker_env)
                reason = self.git_ops.read_blocked(clone)
                if reason is not None:
                    self.git_ops.remove_clone(clone)
                    self._record(milestone, checklist, unit, state, number, started, base,
                                 Failure("BLOCKED.md", reason, f"worker blocked\n{reason}\n"), status="blocked")
                    raise Stop(f"worker blocked: {unit['id']}: {reason}")
                head, failure = self._collect(clone, branch, base, result.timed_out)
                failure = failure or self._judge(milestone, unit, base, head, state)
        finally:
            with contextlib.suppress(Stop):
                self.git_ops.remove_clone(clone)
        self._record(milestone, checklist, unit, state, number, started, head, failure)
        if failure is not None and failure.stop:
            raise Stop(failure.stop)

    def _judge(self, milestone: str, unit: dict[str, Any], base: str, head: str,
               state: dict[str, Any]) -> Failure | None:
        """Protected-path check, oracle, keep: uses only the controlling repository's objects."""
        cfg, ops = self.cfg, self.git_ops
        try:
            violations = ops.violations(base, head)
            if violations:
                reason = f"protected path changed: {violations[0]}"
                return Failure("protected path changed", violations[0],
                               reason + "\n" + "\n".join(violations) + "\n", stop=reason)
            mapping = {"milestone": milestone, "unit": unit["id"], "unit_test": unit["test"]}
            failure = self._oracle(head, base, cfg.oracle_commands + cfg.regression_commands,
                                   mapping, cfg.unit_test_ran_pattern)
            if failure is not None:
                return failure
            if ops.run_git(cfg.control_root, "merge-base", "--is-ancestor", base, head).returncode != 0:
                return Failure("not a fast-forward", "kept is not an ancestor", "not a fast-forward\n")
            ops.git(cfg.control_root, "update-ref", f"refs/heads/loop/{milestone}/kept", head, base, fatal=True)
            state["kept_sha"] = head
        except GitFailure as error:
            return Failure(error.command, error.line, f"{error.command}\n{error.line}\n")
        return None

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
        cfg, root, ops = self.cfg, self.cfg.control_root, self.git_ops
        checklist = self._load_checklist(milestone)
        self._check_manifest()
        clone = pathlib.Path(str(cfg.loop_clone) + "-baseline")
        base = ops.git(root, "rev-parse", f"{checklist['baseline']}^{{commit}}", fatal=True)
        branch = f"loop/{milestone}/baseline-single"
        started = self._clock()
        head, green, regression_green = base, 0, False
        try:
            failure = self._start(clone, branch, base)
            if failure is None:
                body = "Every unit of the milestone:\n" + json.dumps(checklist["units"], indent=2)
                result = self._exec(self._worker_args(self._prompt(body)), clone,
                                    cfg.iteration_timeout_s, cfg.worker_env)
                head, failure = self._collect(clone, branch, base, result.timed_out)
                violations = ops.violations(base, head) if failure is None else []
                if violations:
                    failure = Failure("protected path changed", violations[0], "")
                if failure is None:
                    with ops.scratch(head, base) as tree:
                        for unit in checklist["units"]:
                            mapping = {"milestone": milestone, "unit": unit["id"], "unit_test": unit["test"]}
                            green += self._run_commands(cfg.oracle_commands, mapping, tree,
                                                        cfg.unit_test_ran_pattern) is None
                        regression_green = self._run_commands(cfg.regression_commands,
                                                              {"milestone": milestone}, tree) is None
                        tampered = ops.tampered(tree, base)
                    if tampered:
                        failure = Failure("protected path changed during oracle", tampered, "")
        except GitFailure as error:
            failure = Failure(error.command, error.line, "")
        finally:
            with contextlib.suppress(Stop):
                ops.remove_clone(clone)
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
