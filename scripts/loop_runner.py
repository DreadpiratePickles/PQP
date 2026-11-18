"""Build-down loop runner: the mechanical protection of the frozen files.

Usage (run from the controlling checkout, the repository root):
  python3.11 scripts/loop_runner.py check-config [--config PATH]
  python3.11 scripts/loop_runner.py run --milestone M [--config PATH] [--reset-stops]
  python3.11 scripts/loop_runner.py status --milestone M [--config PATH]
  python3.11 scripts/loop_runner.py baseline --milestone M [--config PATH]
  python3.11 scripts/loop_runner.py prepare|judge|abandon --milestone M [--baseline] ...
  python3.11 scripts/loop_runner.py clear-stop --milestone M --reason TEXT [--accept-new-snapshot]
  (run, baseline, prepare, judge and abandon need --expect-config-sha256 HEX on the command line;
  see stages/02_build/loop/README.md for every option)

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

Limits: worker and runner are the same operating-system user and nothing here is an
operating-system sandbox. The runner detects tampering through the worker's commits and through
the oracle run, and has tripwires (integrity snapshot taken when the loop started and checked before each iteration, before judging and after the oracle, a tamper check
that runs no git in the scratch tree, a scratch root outside the repository, a refusal of cargo
configuration above it, an empty build cache for the final oracle, no global git configuration);
they cover the plausible routes, not a deliberate same-user attacker. A process that calls
setsid escapes the group kill.
"""
from __future__ import annotations

import argparse
import contextlib
import datetime
import hashlib
import json
import os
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
                 out: Callable[[str], None] = print,
                 epoch: Callable[[], float] = time.time,
                 err: Callable[[str], None] = lambda text: print(text, file=sys.stderr)) -> None:
        self.cfg = cfg
        self._run_command = run_command
        self._clock = clock
        self._out = out
        self._epoch = epoch  # wall clock: the one time that survives between two processes
        self._err = err
        self.command_log: list[list[str]] = []
        self._elapsed = 0.0
        self.git_ops = GitOps(cfg, self._exec)
        self.git_ops.warn = lambda text: self._err(f"warning: {text}")

    def _locked(self, milestone: str) -> contextlib.AbstractContextManager[None]:
        return ls.milestone_lock(self._loop_dir(ls.check_id(milestone, "milestone")))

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
            reason = f"kept moved: {ref} is {actual[:12]}, the runner recorded {state['kept_sha'][:12]}"
            state["stop"] = reason
            ls.save_run_state(self._loop_dir(milestone) / "run_state.json", state)
            raise ls.SecurityStop(reason)
        return actual

    def _run_commands(self, commands: list[list[str]], mapping: dict[str, str], cwd: pathlib.Path,
                      ran_pattern: str | None = None, names: list[str] | None = None,
                      env: dict[str, str] | None = None) -> Failure | None:
        """Run `commands` in `cwd`. With `names`, a command that has `{unit_test}` as a whole
        argument gets every name there (one call) and each name must be seen to run by name."""
        for template in commands:
            combined = names is not None and "{unit_test}" in template
            args: list[str] = []
            for arg in template:
                if combined and arg == "{unit_test}":
                    args.extend(names or [])
                else:
                    args.append(_subst(arg, mapping))
            result = self._exec(args, cwd, self.cfg.iteration_timeout_s, env if env is not None else self._oracle_env())
            paths = [str(cwd), os.path.realpath(cwd), str(cwd.parent), os.path.realpath(cwd.parent)]
            shown = ls.normalise_paths(" ".join(args), paths)
            head = f"failing command: {shown}\nexit status: {result.returncode}\n"
            lines = ls.normalise_paths("\n".join(result.output.splitlines()[:EVIDENCE_LINES]) + "\n", paths)
            if result.timed_out:
                return Failure(shown, "timeout", head + "timed out\n")
            if result.returncode != 0:
                return Failure(shown, ls.error_line(result.output, paths), head + lines)
            if ran_pattern and any("{unit_test}" in arg for arg in template):
                for name in (names if combined else [mapping["unit_test"]]):
                    seen = ls.ran_and_passed if self.cfg.hardened else ls.ran_by_name
                    if not seen(ran_pattern, name, result.output):
                        pattern = ran_pattern.replace("{unit_test}", re.escape(name))
                        return Failure("unit test did not run", f"no output matches {pattern}",
                                       f"unit test did not run\npattern: {pattern}\n" + head + lines)
        return None

    def _cargo_home(self) -> pathlib.Path:
        given = self.cfg.oracle_env.get("CARGO_HOME") or os.environ.get("CARGO_HOME")
        return pathlib.Path(given) if given else pathlib.Path(os.path.expanduser("~")) / ".cargo"

    def _cargo_config_problem(self, tree: pathlib.Path) -> str | None:
        """A `.cargo/config` or `.cargo/config.toml` in `tree` or any directory above it, other
        than in the user's CARGO_HOME: cargo would read it and it can name a test runner or a
        compiler wrapper (code the code under test could have planted)."""
        home = os.path.realpath(self._cargo_home())
        current = pathlib.Path(os.path.realpath(tree))
        for directory in [current, *current.parents]:
            folder = directory / ".cargo"
            if os.path.realpath(folder) == home:
                continue
            for name in ("config", "config.toml"):
                if os.path.lexists(folder / name):
                    return str(folder / name)
        return None

    def _cargo_home_digest(self) -> str:
        home = self._cargo_home()
        parts = [f"{name}:{ls.file_sha256(home / name) or 'absent'}" for name in ("config", "config.toml")]
        return hashlib.sha256("\n".join(parts).encode()).hexdigest()

    def _check_cargo_home(self, milestone: str, state: dict[str, Any]) -> None:
        """Hardened: record the SHA-256 of CARGO_HOME's config at the first call of a milestone
        and stop (a security stop) when it changes."""
        if not self.cfg.hardened:
            return
        digest = self._cargo_home_digest()
        path = self._loop_dir(milestone) / "run_state.json"
        if state.get("cargo_home_sha256") is None:
            state["cargo_home_sha256"] = digest
            ls.save_run_state(path, state)
        elif state["cargo_home_sha256"] != digest:
            reason = f"cargo home changed: {self._cargo_home()} configuration differs from the first call of {milestone}"
            state["stop"] = reason
            ls.save_run_state(path, state)
            raise ls.SecurityStop(reason)

    def _oracle_env(self, fresh_target_in: pathlib.Path | None = None) -> dict[str, str]:
        """The oracle's environment: oracle_env, no bytecode files (a planted .pyc would run in
        place of a restored script), and, for the final oracle, an empty build cache."""
        env = {"PYTHONDONTWRITEBYTECODE": "1", **self.cfg.oracle_env}
        if fresh_target_in is not None and "CARGO_TARGET_DIR" in env:
            env["CARGO_TARGET_DIR"] = str(fresh_target_in / "target")
        return env

    def _oracle(self, head: str, base: str, commands: list[list[str]], mapping: dict[str, str],
                ran_pattern: str | None, names: list[str] | None = None,
                fresh_cache: bool = False) -> Failure | None:
        """Run `commands` on trusted copies; a protected path changed by them is a stop."""
        with self.git_ops.scratch(head, base) as tree:
            if self.cfg.hardened:
                found = self._cargo_config_problem(tree)
                if found:
                    reason = f"cargo config found: {found}"
                    return Failure("cargo config", found, reason + "\n", stop=reason, security=True)
            env = self._oracle_env(tree.parent if fresh_cache else None)
            failure = self._run_commands(commands, mapping, tree, ran_pattern, names, env)
            try:
                tampered = self.git_ops.tampered(tree, base, head)
            except Exception as error:  # the check could not be made: that is the tamper stop
                tampered = f"tamper check failed: {type(error).__name__}: {error}"
        if tampered:
            reason = f"protected path changed during oracle: {tampered}"
            return Failure("protected path changed during oracle", tampered, reason + "\n", stop=reason,
                           security=True)
        return failure

    def _done_names(self, checklist: dict[str, Any], unit: dict[str, Any] | None) -> list[str]:
        """The tests of every done unit of the milestone, then this unit's, each once."""
        names = [u["test"] for u in checklist["units"] if u["status"] == "done"]
        if unit is not None:
            names.append(unit["test"])
        return list(dict.fromkeys(names))

    # Worker ---------------------------------------------------------------

    def _worker_args(self, prompt: str) -> list[str]:
        cfg = self.cfg
        mapping = {"model": cfg.worker_model, "permission_mode": cfg.permission_mode,
                   "iteration_usd": str(cfg.iteration_usd)}
        return [prompt if arg == "{prompt}" else _subst(arg, mapping) for arg in cfg.worker_command]

    def _prompt_head(self) -> str:
        """The worker prompt file; one that cannot be read is a stop, never a silent default."""
        try:
            return (self.cfg.state_dir / "worker_prompt.md").read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError) as error:
            raise Stop(f"config: cannot read worker_prompt.md: {error}") from None

    def _prompt(self, body: str, clone: pathlib.Path | None = None) -> str:
        head = self._prompt_head()
        if clone is not None:
            head = head.replace("<clone>", str(clone))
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
                 timeout: Failure | None) -> tuple[str, Failure | None]:
        """Fetch the worker's branch into the controlling repository, delete the clone,
        keep the branch there as evidence; return (head, failure). `timeout` is the failure
        to report when the worker ran out of time (the branch is still kept as evidence)."""
        ops = self.git_ops
        problem = ops.clone_problem(clone)
        if problem is None:
            sha, reason = ops.fetch_branch(clone, branch)
            ops.remove_clone(clone)
        else:  # nothing is fetched through a missing, linked or non-directory clone
            sha, reason = None, problem
            ops.discard_unusable_clone(clone)
        if sha is not None:
            ops.keep_branch(branch, sha)
        if timeout is not None:
            return base, timeout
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

    def _clone_for(self, unit_id: str, number: int) -> pathlib.Path:
        return self.git_ops.clone_path(unit_id, number) if self.cfg.hardened else self.cfg.loop_clone

    def _begin(self, milestone: str, unit: dict[str, Any], number: int, branch: str,
               base: str, clone: pathlib.Path) -> tuple[Failure | None, str]:
        """Everything of an iteration before the worker starts: the fresh clone on its
        branch and the worker prompt. Returns (failure, prompt)."""
        self._prompt_head()  # an unreadable prompt file stops before any clone exists
        failure = self._start(clone, branch, base)
        if failure is not None:
            return failure, ""
        previous = self._loop_dir(milestone) / "evidence" / f"{unit['id']}-{number - 1}.txt"
        body = json.dumps(unit, indent=2)
        if number > 1 and previous.exists():
            body += "\n\nEvidence of the previous failed iteration:\n" + previous.read_text(encoding="utf-8")
        return None, self._prompt(body, clone)

    def _after_worker(self, milestone: str, unit: dict[str, Any], base: str, branch: str,
                      timeout: Failure | None, state: dict[str, Any],
                      checklist: dict[str, Any], clone: pathlib.Path) -> tuple[str, Failure | None]:
        """Everything of an iteration after the worker has stopped: BLOCKED.md from the file
        system, the fetch of the branch, the protected-path check, the oracle, the keep.
        Returns (commit, failure); the clone is deleted. The caller records the result."""
        # A missing, linked or non-directory clone has no BLOCKED.md to read; _collect charges it.
        reason = None if self.git_ops.clone_problem(clone) else self.git_ops.read_blocked(clone)
        if reason is not None:
            self.git_ops.remove_clone(clone)
            return base, Failure("BLOCKED.md", reason, f"worker blocked\n{reason}\n",
                                 stop=f"worker blocked: {unit['id']}: {reason}", status="blocked")
        head, failure = self._collect(clone, branch, base, timeout)
        return head, failure or self._judge(milestone, unit, base, head, state, checklist)

    def _iterate(self, milestone: str, checklist: dict[str, Any], unit: dict[str, Any],
                 state: dict[str, Any]) -> None:
        cfg, base = self.cfg, state["kept_sha"]
        number = unit["iterations"] + 1
        clone = self._clone_for(unit["id"], number)
        branch = f"loop/{milestone}/{unit['id']}-{number}"
        started = self._clock()
        head = base
        try:
            failure, prompt = self._begin(milestone, unit, number, branch, base, clone)
            if failure is None:
                result = self._exec(self._worker_args(prompt), clone, cfg.iteration_timeout_s, cfg.worker_env)
                timeout = None
                if result.timed_out:
                    timeout = Failure("worker timeout", f"no exit within {cfg.iteration_timeout_s}s",
                                      "worker timeout\n")
                head, failure = self._after_worker(milestone, unit, base, branch, timeout, state, checklist, clone)
        finally:
            with contextlib.suppress(Stop):
                self.git_ops.remove_clone(clone)
        self._record(milestone, checklist, unit, state, number, head, failure,
                     round(self._clock() - started, 1))
        if failure is not None and failure.stop:
            raise Stop(failure.stop)

    def _judge(self, milestone: str, unit: dict[str, Any], base: str, head: str,
               state: dict[str, Any], checklist: dict[str, Any]) -> Failure | None:
        """Protected-path check, oracle, keep: uses only the controlling repository's objects."""
        cfg, ops = self.cfg, self.git_ops
        try:
            moved = self._loop_start_failure(state)
            if moved is not None:
                return moved
            violations = ops.violations(base, head)
            if violations:
                reason = f"protected path changed: {violations[0]}"
                return Failure("protected path changed", violations[0],
                               reason + "\n" + "\n".join(violations) + "\n", stop=reason, security=True)
            problem = ops.source_problem(base, head)
            if problem:
                return Failure("source-check", problem, f"source-check\n{problem}\n")
            mapping = {"milestone": milestone, "unit": unit["id"], "unit_test": unit["test"]}
            names = self._done_names(checklist, unit) if cfg.hardened else None
            failure = self._oracle(head, base, cfg.oracle_commands + cfg.regression_commands,
                                   mapping, cfg.unit_test_ran_pattern, names)
            if failure is None or not failure.security:  # after the oracle, before anything is kept
                moved = self._loop_start_failure(state)
                if moved is not None:
                    return moved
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
                state: dict[str, Any], number: int, commit: str,
                failure: Failure | None, seconds: float) -> None:
        loop_dir = self._loop_dir(milestone)
        state["iterations"] += 1
        unit["iterations"] = number
        if failure is None:
            unit["status"], unit["kept_commit"] = "done", commit
            state["since_progress"], state["same_count"], state["last_failure"] = 0, 0, None
        else:
            if failure.status:
                unit["status"] = failure.status
            ls.atomic_write(loop_dir / "evidence" / f"{unit['id']}-{number}.txt", failure.evidence)
            key = [unit["id"], failure.command, failure.line]
            state["same_count"] = state["same_count"] + 1 if state["last_failure"] == key else 1
            state["last_failure"] = key
            state["since_progress"] += 1
            if failure.security and failure.stop:
                state["stop"] = failure.stop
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
            with self._locked(milestone):
                return self._run(milestone, reset_stops)
        except (Stop, ls.StateError) as error:
            return 3, error.reason if isinstance(error, Stop) else str(error)
        except KeyboardInterrupt:
            return 3, "interrupted"
        except Exception as error:  # last resort: a stop, never a traceback
            return 3, f"internal error: {type(error).__name__}: {error}"

    def _decide(self, milestone: str, checklist: dict[str, Any],
                state: dict[str, Any]) -> tuple[str, str, dict[str, Any] | None]:
        """What comes next, from the kept ref, the checklist and the state (`self._elapsed`
        must be current): ("complete", reason, None), ("stop", reason, None) or ("go", "", unit)."""
        cfg = self.cfg
        kept = self._check_kept(milestone, state)
        unit = ls.next_unit(checklist)
        if all(u["status"] == "done" for u in checklist["units"]):
            failure = self._final_oracle(milestone, kept, checklist)
            if failure and failure.security and failure.stop:
                state["stop"] = failure.stop
                ls.save_run_state(self._loop_dir(milestone) / "run_state.json", state)
            if failure:
                return "stop", failure.stop or f"oracle red on kept: {failure.command}: {failure.line}", None
            return "complete", "checklist empty", None
        budget = cfg.max_iterations_factor * len(checklist["units"]) + cfg.max_iterations_extra
        for stopped, reason in (
                (state["iterations"] >= budget, "iteration budget spent"),
                (self._elapsed >= cfg.milestone_wall_s, "wall time spent"),
                (state["since_progress"] >= cfg.no_progress_iterations, "no progress"),
                (state["same_count"] >= cfg.same_failure_iterations, "same failure")):
            if stopped:
                return "stop", reason, None
        if unit is None:
            return "stop", "no runnable unit: pending units wait on dependencies that are not done", None
        return "go", "", unit

    def _run(self, milestone: str, reset_stops: bool) -> tuple[int, str]:
        checklist = self._load_checklist(milestone)
        self._check_manifest()
        self._prepare(milestone, checklist)
        state_path = self._loop_dir(milestone) / "run_state.json"
        state = ls.load_run_state(state_path)
        if state.get("pending") is not None:
            raise Stop("iteration pending: judge or abandon it before run")
        if reset_stops:  # only the counters; a security stop stays until clear-stop
            state["since_progress"], state["same_count"], state["last_failure"] = 0, 0, None
            ls.save_run_state(state_path, state)
        if state.get("stop"):
            raise Stop(str(state["stop"]))
        self._check_cargo_home(milestone, state)
        base_elapsed, began = float(state["elapsed_s"]), self._clock()
        self._out(f"results: {self._loop_dir(milestone) / 'results.tsv'}")
        try:
            while True:
                self._check_loop_start(milestone, state)
                self._elapsed = base_elapsed + (self._clock() - began)
                kind, reason, unit = self._decide(milestone, checklist, state)
                if kind != "go":
                    return (0 if kind == "complete" else 3), reason
                self._out(f"iteration {state['iterations'] + 1}: unit {unit['id']}")
                self._iterate(milestone, checklist, unit, state)
        finally:
            state["elapsed_s"] = self._elapsed
            ls.save_run_state(state_path, state)

    def _final_oracle(self, milestone: str, kept: str, checklist: dict[str, Any]) -> Failure | None:
        """The regression commands on `kept`; hardened, also every done test by exact name."""
        cfg = self.cfg
        if not cfg.hardened:
            return self._oracle(kept, kept, cfg.regression_commands, {"milestone": milestone}, None)
        names = self._done_names(checklist, None)
        own = [c for c in cfg.oracle_commands if any("{unit_test}" in arg for arg in c)] if names else []
        return self._oracle(kept, kept, own + cfg.regression_commands, {"milestone": milestone},
                            cfg.unit_test_ran_pattern, names, fresh_cache=True)

    # Status and baseline --------------------------------------------------

    def status(self, milestone: str) -> tuple[int, str]:
        checklist = self._load_checklist(milestone)
        state = ls.load_run_state(self._loop_dir(milestone) / "run_state.json")
        counts = {s: sum(u["status"] == s for u in checklist["units"]) for s in ls.STATUSES}
        return 0, (f"milestone {milestone}: pending {counts['pending']}, done {counts['done']}, "
                   f"blocked {counts['blocked']}, iterations used {state['iterations']}, "
                   f"wall seconds used {round(float(state['elapsed_s']))}")

    def _baseline_setup(self, milestone: str) -> tuple[dict[str, Any], pathlib.Path, str, str]:
        checklist = self._load_checklist(milestone)
        self._check_manifest()
        clone = pathlib.Path(str(self.cfg.loop_clone) + "-baseline")
        base = self.git_ops.git(self.cfg.control_root, "rev-parse", f"{checklist['baseline']}^{{commit}}", fatal=True)
        return checklist, clone, base, f"loop/{milestone}/baseline-single"

    def _baseline_prompt(self, checklist: dict[str, Any], clone: pathlib.Path | None = None) -> str:
        return self._prompt("Every unit of the milestone:\n" + json.dumps(checklist["units"], indent=2), clone)

    def _baseline_after(self, milestone: str, checklist: dict[str, Any], clone: pathlib.Path, branch: str,
                        base: str, timeout: Failure | None) -> tuple[str, int, bool, Failure | None]:
        """Everything of the single pass after its worker stopped: (head, units green,
        regression green, failure). The caller deletes the clone."""
        cfg, ops = self.cfg, self.git_ops
        head, green, regression_green = base, 0, False
        try:
            head, failure = self._collect(clone, branch, base, timeout)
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
                    tampered = ops.tampered(tree, base, head)
                if tampered:
                    failure = Failure("protected path changed during oracle", tampered, "")
        except GitFailure as error:
            failure = Failure(error.command, error.line, "")
        return head, green, regression_green, failure

    def _baseline_report(self, milestone: str, checklist: dict[str, Any], failure: Failure | None,
                         green: int, regression_green: bool, seconds: float, head: str) -> tuple[int, str]:
        lines = [f"# Loop single-pass baseline: {milestone}", ""]
        if failure:
            lines += [f"stopped: {failure.command}: {failure.line}"]
        lines += [f"units green: {green} of {len(checklist['units'])}",
                  f"regression commands green: {'yes' if regression_green else 'no'}",
                  f"seconds: {seconds}", f"commit: {head}", ""]
        ls.atomic_write(self.cfg.control_root / "stages" / "02_build" / "output" / "loop_baseline.md",
                        "\n".join(lines))
        if failure and failure.command.startswith("protected path changed"):
            return 3, f"{failure.command}: {failure.line}"
        return 0, f"baseline: {green} of {len(checklist['units'])} units green"

    def baseline(self, milestone: str) -> tuple[int, str]:
        """One worker, the whole milestone, same protection and oracle, in a second clone."""
        with self._locked(milestone):
            return self._baseline(milestone)

    def _baseline(self, milestone: str) -> tuple[int, str]:
        cfg = self.cfg
        checklist, clone, base, branch = self._baseline_setup(milestone)
        started = self._clock()
        head, green, regression_green = base, 0, False
        try:
            failure = self._start(clone, branch, base)
            if failure is None:
                result = self._exec(self._worker_args(self._baseline_prompt(checklist, clone)), clone,
                                    cfg.iteration_timeout_s, cfg.worker_env)
                timeout = Failure("worker timeout", f"no exit within {cfg.iteration_timeout_s}s",
                                  "worker timeout\n") if result.timed_out else None
                head, green, regression_green, failure = self._baseline_after(
                    milestone, checklist, clone, branch, base, timeout)
        except GitFailure as error:
            failure = Failure(error.command, error.line, "")
        finally:
            with contextlib.suppress(Stop):
                self.git_ops.remove_clone(clone)
        return self._baseline_report(milestone, checklist, failure, green, regression_green,
                                     round(self._clock() - started, 1), head)

    # External worker: prepare, judge, abandon -----------------------------
    #
    # `prepare` is `run`'s iteration up to the point where it starts the worker; `judge` is
    # everything after the worker has stopped. The controlling session plays the worker in the
    # clone between them. Every check and every decision is the same code `run` uses; nothing
    # the worker says is an input. The only state added is `pending` (while an iteration is
    # out) and `stop` (a stop `judge` recorded); both are absent from the file otherwise.

    def external(self, call: Callable[..., tuple[int, dict[str, Any]]], *args: Any) -> tuple[int, dict[str, Any]]:
        """Run an external-mode call; every failure is a stopped result, never a traceback."""
        try:
            with self._locked(args[0]):
                return call(*args)
        except (Stop, ls.StateError) as error:
            return 3, {"status": "stopped", "reason": error.reason if isinstance(error, Stop) else str(error)}
        except KeyboardInterrupt:
            return 3, {"status": "stopped", "reason": "interrupted"}
        except Exception as error:  # last resort
            return 3, {"status": "stopped", "reason": f"internal error: {type(error).__name__}: {error}"}

    def _pending_path(self, milestone: str, baseline: bool) -> pathlib.Path:
        return self._loop_dir(milestone) / "baseline_pending.json"

    def _read_pending(self, milestone: str, checklist: dict[str, Any], state: dict[str, Any],
                      baseline: bool) -> dict[str, Any]:
        """The pending iteration (validated against the checklist), or Stop `no iteration pending`."""
        if baseline:
            path = self._pending_path(milestone, True)
            try:
                found = json.loads(path.read_text(encoding="utf-8"))
            except FileNotFoundError:
                raise Stop("no iteration pending") from None
            except (OSError, ValueError) as error:
                raise Stop(f"state: cannot read {path}: {error}") from None
        else:
            found = state.get("pending")
            if found is None:
                raise Stop("no iteration pending")
        if (not isinstance(found, dict) or not isinstance(found.get("start_epoch_s"), (int, float))
                or isinstance(found["start_epoch_s"], bool)):
            raise Stop("state: the pending iteration is malformed")
        if baseline:
            return found
        by_id = {u["id"]: u for u in checklist["units"]}
        entry = by_id.get(found.get("unit"))
        if (entry is None or found.get("iteration") != entry["iterations"] + 1
                or entry["status"] != "pending" or state["kept_sha"] is None):
            raise Stop("state: the pending iteration does not match the checklist")
        return found

    def external_prepare(self, milestone: str, reset_stops: bool = False,
                         baseline: bool = False) -> tuple[int, dict[str, Any]]:
        cfg = self.cfg
        if baseline:
            return self._prepare_baseline(milestone)
        checklist = self._load_checklist(milestone)
        self._check_manifest()
        self._prepare(milestone, checklist)
        state_path = self._loop_dir(milestone) / "run_state.json"
        state = ls.load_run_state(state_path)
        if state.get("pending") is not None:
            raise Stop("iteration pending")
        if reset_stops:
            state["since_progress"], state["same_count"], state["last_failure"] = 0, 0, None
            ls.save_run_state(state_path, state)
        if state.get("stop"):
            raise Stop(str(state["stop"]))
        self._check_cargo_home(milestone, state)
        self._check_loop_start(milestone, state)
        self._elapsed = float(state["elapsed_s"])
        kind, reason, unit = self._decide(milestone, checklist, state)
        if kind == "complete":
            return 0, {"status": "complete"}
        if kind == "stop" or unit is None:
            raise Stop(reason)
        base, number = state["kept_sha"], unit["iterations"] + 1
        branch = f"loop/{milestone}/{unit['id']}-{number}"
        start = self._epoch()
        clone = self._clone_for(unit["id"], number)
        failure, prompt = self._begin(milestone, unit, number, branch, base, clone)
        if failure is not None:  # the clone could not be made: a charged failed iteration, as in run
            self._record(milestone, checklist, unit, state, number, base, failure, 0.0)
            raise Stop(f"iteration failed to start: {failure.command}: {failure.line}")
        prompt_file = self._loop_dir(milestone) / "prompts" / f"{unit['id']}-{number}.md"
        ls.atomic_write(prompt_file, prompt)
        state["pending"] = {"unit": unit["id"], "iteration": number, "branch": branch,
                            "clone": str(clone), "prompt_file": str(prompt_file),
                            "start_epoch_s": start, "integrity": self._integrity()}
        ls.save_run_state(state_path, state)
        self._err("note: the per-iteration cost cap (iteration_usd) cannot be applied to a worker "
                  "the runner does not start")
        return 0, {"status": "prepared", "milestone": milestone, "unit": unit["id"], "iteration": number,
                   "clone": str(clone), "branch": branch, "prompt_file": str(prompt_file),
                   "deadline_epoch_s": start + cfg.iteration_timeout_s}

    def clear_stop(self, milestone: str, reason: str,
                   accept_new_snapshot: bool = False) -> tuple[int, dict[str, Any]]:
        """The one way to clear a security stop: an explicit act, with a reason, on the record."""
        text = ls.clean_text(reason)
        if not text:
            raise Stop("clear-stop: --reason must say why the stop is cleared")
        self._load_checklist(milestone)
        loop_dir = self._loop_dir(milestone)
        state = ls.load_run_state(loop_dir / "run_state.json")
        old = state.get("stop")
        if not old:
            raise Stop("clear-stop: no stop is set")
        stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        ls.append_result(loop_dir / "results.tsv", {
            "iteration": state["iterations"], "unit": "-", "kept": "no", "first_failing_command": "clear-stop",
            "first_error_line": f"{text} | cleared stop: {old} | at {stamp}" + (" | new snapshot accepted" if accept_new_snapshot else ""), "seconds": 0, "commit": ""})
        state.pop("stop")
        if accept_new_snapshot and self.cfg.hardened:  # a human changed a runner input on purpose
            state["loop_start"] = self._integrity()
        ls.save_run_state(loop_dir / "run_state.json", state)
        return 0, {"status": "cleared", "reason": text, "cleared": old,
                   "snapshot": "re-recorded" if accept_new_snapshot else "kept"}

    def _prepare_baseline(self, milestone: str) -> tuple[int, dict[str, Any]]:
        cfg = self.cfg
        checklist, clone, base, branch = self._baseline_setup(milestone)
        if self._pending_path(milestone, True).exists():
            raise Stop("iteration pending")
        start = self._epoch()
        failure = self._start(clone, branch, base)
        if failure is not None:
            raise Stop(f"baseline failed to start: {failure.command}: {failure.line}")
        prompt_file = self._loop_dir(milestone) / "prompts" / "baseline-single.md"
        ls.atomic_write(prompt_file, self._baseline_prompt(checklist, clone))
        ls.atomic_write(self._pending_path(milestone, True), json.dumps(
            {"branch": branch, "clone": str(clone), "prompt_file": str(prompt_file),
             "start_epoch_s": start, "base": base}, indent=2) + "\n")
        self._err("note: the per-iteration cost cap (iteration_usd) cannot be applied to a worker "
                  "the runner does not start")
        return 0, {"status": "prepared", "milestone": milestone, "unit": None, "iteration": 0,
                   "clone": str(clone), "branch": branch, "prompt_file": str(prompt_file),
                   "deadline_epoch_s": start + cfg.iteration_timeout_s}

    def external_judge(self, milestone: str, baseline: bool = False) -> tuple[int, dict[str, Any]]:
        cfg = self.cfg
        if baseline:
            return self._judge_baseline(milestone)
        checklist = self._load_checklist(milestone)
        state_path = self._loop_dir(milestone) / "run_state.json"
        state = ls.load_run_state(state_path)
        if state.get("stop"):
            raise Stop(str(state["stop"]))
        pending = self._read_pending(milestone, checklist, state, False)
        unit = next(u for u in checklist["units"] if u["id"] == pending["unit"])
        number = pending["iteration"]
        clone = self._clone_for(unit["id"], number)  # recomputed, never taken from the file
        changed = self._integrity_changes(pending.get("integrity"))
        if changed:
            return self._integrity_stop(milestone, checklist, unit, state, pending, clone, changed,
                                        "between prepare and judge")
        changed = self._loop_start_changes(state)
        if changed:
            return self._integrity_stop(milestone, checklist, unit, state, pending, clone, changed,
                                        "since the loop started")
        self._check_cargo_home(milestone, state)
        self._check_manifest()
        self._prepare(milestone, checklist)
        judge_start = self._epoch()
        base = self._check_kept(milestone, state)
        branch = f"loop/{milestone}/{unit['id']}-{number}"  # recomputed, never taken from the file
        start, base_elapsed = float(pending["start_epoch_s"]), float(state["elapsed_s"])
        timeout = None
        if judge_start - start > cfg.iteration_timeout_s:
            timeout = Failure("worker", "iteration timeout",
                              f"worker\niteration timeout\n{round(judge_start - start)}s passed, "
                              f"the limit is {cfg.iteration_timeout_s}s\n")
        try:
            head, failure = self._after_worker(milestone, unit, base, branch, timeout, state, checklist, clone)
        finally:
            with contextlib.suppress(Stop):
                self.git_ops.remove_clone(clone)
        span = max(0.0, self._epoch() - start)
        self._elapsed = base_elapsed + span
        state.pop("pending", None)
        self._record(milestone, checklist, unit, state, number, head, failure, round(span, 1))
        result = {"unit": unit["id"], "iteration": number}
        if failure is not None and failure.stop:
            return 3, {"status": "stopped", **result, "reason": failure.stop}
        try:
            kind, reason, _ = self._decide(milestone, checklist, state)
        except Stop as error:
            kind, reason = "stop", error.reason
        if kind == "complete":
            return 0, {"status": "complete", **result, "reason": reason}
        if kind == "stop":
            return 3, {"status": "stopped", **result, "reason": reason}
        if failure is not None:
            return 0, {"status": "left", **result, "reason": f"{failure.command}: {failure.line}"}
        return 0, {"status": "kept", **result, "reason": f"kept {head[:12]}"}

    # Integrity of the runner's own inputs -----------------------------------

    def _integrity(self) -> dict[str, Any]:
        """HEAD and tracked changes of the controlling checkout and the SHA-256 of every file
        the runner trusts, recorded at `prepare` and compared at `judge`. The runner's own state
        folder is left out of the status (those files change by design)."""
        cfg, root = self.cfg, self.cfg.control_root
        files = {"config.json": cfg.path, "protected_paths.txt": cfg.state_dir / "protected_paths.txt",
                 "worker_prompt.md": cfg.state_dir / "worker_prompt.md", "protected.sha256": root / "protected.sha256"}
        for pattern in ("scripts/loop_*.py", "scripts/conformance_done.py", "scripts/check_protected.py"):
            for path in sorted(root.glob(pattern)):
                files[path.relative_to(root).as_posix()] = path
        hashes = {name: ls.file_sha256(path) or "absent" for name, path in files.items()}
        head = self.git_ops.git(root, "rev-parse", "HEAD", fatal=True)
        status = self.git_ops.git(root, "status", "--porcelain", "-z", "--untracked-files=no", fatal=True)
        state_rel = os.path.relpath(os.path.realpath(cfg.state_dir), os.path.realpath(root))
        lines = []
        for entry in status.split("\0"):
            path = entry[3:]
            if entry and not (not state_rel.startswith("..") and (path == state_rel or path.startswith(state_rel + "/"))):
                lines.append(entry)
        return {"head": head, "status": lines, "sha256": hashes}

    def _integrity_changes(self, recorded: Any) -> list[str]:
        """Names of what differs from the snapshot taken at `prepare` (empty: nothing)."""
        if recorded is None:
            return ["no integrity snapshot"] if self.cfg.hardened else []
        if not isinstance(recorded, dict) or not isinstance(recorded.get("sha256"), dict):
            return ["integrity snapshot is malformed"]
        now = self._integrity()
        changed = [name for name in sorted(set(now["sha256"]) | set(recorded["sha256"]))
                   if now["sha256"].get(name) != recorded["sha256"].get(name)]
        if now["head"] != recorded.get("head"):
            changed.append("HEAD")
        if now["status"] != recorded.get("status"):
            changed.append("status")
        return changed

    def _loop_started(self, milestone: str, state: dict[str, Any]) -> bool:
        """True once the loop has run for this milestone: an iteration charged, one pending, `kept`
        recorded, or a data row in results.tsv. Only before that may a snapshot be recorded."""
        if state.get("iterations") or state.get("pending") is not None or state.get("kept_sha") is not None:
            return True
        try:
            text = (self._loop_dir(milestone) / "results.tsv").read_text(encoding="utf-8")
        except FileNotFoundError:
            return False
        except (OSError, UnicodeDecodeError):
            return True  # cannot tell: fail closed
        return len(text.splitlines()) > 1

    def _loop_start_changes(self, state: dict[str, Any]) -> list[str]:
        """What differs from the loop-start snapshot; an absent one is a difference (hardened)."""
        if not self.cfg.hardened:
            return []
        if state.get("loop_start") is None:
            return ["no loop-start snapshot"]
        return self._integrity_changes(state["loop_start"])

    def _loop_start_failure(self, state: dict[str, Any]) -> Failure | None:
        """Compare the runner's inputs with the snapshot taken when the loop started; a
        difference is a charged, sticky security stop (nothing is kept)."""
        if not self.cfg.hardened:
            return None
        changed = self._loop_start_changes(state)
        if not changed:
            return None
        reason = f"integrity: changed since the loop started: {', '.join(changed)}"[:300]
        return Failure("integrity", ", ".join(changed)[:200], reason + "\n", stop=reason, security=True)

    def _check_loop_start(self, milestone: str, state: dict[str, Any]) -> None:
        """`prepare` and `run`: record the loop-start snapshot at the first call of a milestone,
        compare with it at every later one (a difference is a sticky security stop)."""
        if not self.cfg.hardened:
            return
        path = self._loop_dir(milestone) / "run_state.json"
        if state.get("loop_start") is None and not self._loop_started(milestone, state):
            state["loop_start"] = self._integrity()
            ls.save_run_state(path, state)
            return
        failure = self._loop_start_failure(state)
        if failure is not None:
            state["stop"] = failure.stop
            ls.save_run_state(path, state)
            raise ls.SecurityStop(str(failure.stop))

    def _integrity_stop(self, milestone: str, checklist: dict[str, Any], unit: dict[str, Any],
                        state: dict[str, Any], pending: dict[str, Any], clone: pathlib.Path,
                        changed: list[str], where: str) -> tuple[int, dict[str, Any]]:
        """A changed input is a charged, sticky security stop; the clone is deleted, nothing is judged."""
        with contextlib.suppress(Stop):
            self.git_ops.remove_clone(clone)
        reason = f"integrity: changed {where}: {', '.join(changed)}"[:300]
        span = max(0.0, self._epoch() - float(pending["start_epoch_s"]))
        self._elapsed = float(state["elapsed_s"]) + span
        state.pop("pending", None)
        failure = Failure("integrity", ", ".join(changed)[:200], reason + "\n", stop=reason, security=True)
        self._record(milestone, checklist, unit, state, pending["iteration"], state["kept_sha"], failure, round(span, 1))
        return 3, {"status": "stopped", "unit": unit["id"], "iteration": pending["iteration"], "reason": reason}

    def _judge_baseline(self, milestone: str) -> tuple[int, dict[str, Any]]:
        cfg = self.cfg
        checklist = self._load_checklist(milestone)
        pending = self._read_pending(milestone, checklist, {}, True)
        self._check_manifest()
        judge_start = self._epoch()
        clone = pathlib.Path(str(cfg.loop_clone) + "-baseline")
        base = self.git_ops.git(cfg.control_root, "rev-parse", f"{checklist['baseline']}^{{commit}}", fatal=True)
        branch = f"loop/{milestone}/baseline-single"
        start = float(pending["start_epoch_s"])
        timeout = None
        if judge_start - start > cfg.iteration_timeout_s:
            timeout = Failure("worker", "iteration timeout", "worker\niteration timeout\n")
        try:
            head, green, regression_green, failure = self._baseline_after(
                milestone, checklist, clone, branch, base, timeout)
        finally:
            with contextlib.suppress(Stop):
                self.git_ops.remove_clone(clone)
        code, message = self._baseline_report(milestone, checklist, failure, green, regression_green,
                                              round(max(0.0, self._epoch() - start), 1), head)
        with contextlib.suppress(OSError):
            self._pending_path(milestone, True).unlink()
        return code, {"status": "complete" if code == 0 else "stopped", "unit": None, "iteration": 0,
                      "reason": message}

    def external_abandon(self, milestone: str, baseline: bool = False) -> tuple[int, dict[str, Any]]:
        cfg = self.cfg
        checklist = self._load_checklist(milestone)
        state_path = self._loop_dir(milestone) / "run_state.json"
        state = ls.load_run_state(state_path)
        pending = self._read_pending(milestone, checklist, state, baseline)
        if not baseline and cfg.hardened and state.get("loop_start") is None:
            reason = "integrity: changed since the loop started: no loop-start snapshot"
            state["stop"] = reason
            ls.save_run_state(state_path, state)
            raise ls.SecurityStop(reason)
        if baseline:
            clone = pathlib.Path(str(cfg.loop_clone) + "-baseline")
        else:
            clone = self._clone_for(pending["unit"], pending["iteration"])
        span = max(0.0, self._epoch() - float(pending["start_epoch_s"]))
        self.git_ops.discard_unusable_clone(clone)
        self.git_ops.remove_clone(clone)
        if baseline:
            self._pending_path(milestone, True).unlink()
            return 0, {"status": "abandoned", "unit": None, "iteration": 0, "reason": "abandoned"}
        unit = next(u for u in checklist["units"] if u["id"] == pending["unit"])
        self._elapsed = float(state["elapsed_s"]) + span
        state.pop("pending", None)
        failure = Failure("worker", "abandoned", "worker\nabandoned\n")
        self._record(milestone, checklist, unit, state, pending["iteration"], state["kept_sha"],
                     failure, round(span, 1))
        return 0, {"status": "abandoned", "unit": unit["id"], "iteration": pending["iteration"],
                   "reason": "abandoned"}


EXTERNAL = ("prepare", "judge", "abandon")
JSON_COMMANDS = (*EXTERNAL, "clear-stop")
PINNED = ("run", "baseline", *EXTERNAL)


def _usage(message: str, command: str | None) -> int:
    """A usage error (exit 2); the commands that print JSON on their last line do so here too."""
    if command in JSON_COMMANDS:
        print(json.dumps({"status": "stopped", "reason": f"usage: {message}"}))
    else:
        print(f"usage: {message}")
    return 2


def main(argv: list[str], strict: bool = False) -> int:
    """`strict` is the command-line entry point: the configuration must be `hardened` and
    run/prepare/judge/abandon need --expect-config-sha256. In-process callers (the older tests)
    may leave both out."""
    parser = argparse.ArgumentParser(prog="loop_runner.py", add_help=True)
    parser.add_argument("command", choices=["check-config", "run", "status", "baseline", "clear-stop", *EXTERNAL])
    parser.add_argument("--milestone")
    parser.add_argument("--config", default=DEFAULT_CONFIG)
    parser.add_argument("--reset-stops", action="store_true")
    parser.add_argument("--baseline", action="store_true")
    parser.add_argument("--reason")
    parser.add_argument("--accept-new-snapshot", action="store_true")
    parser.add_argument("--expect-config-sha256")
    try:
        args = parser.parse_args(argv)
    except SystemExit as error:
        if error.code in (0, None):
            return 0
        return _usage("bad command line", argv[0] if argv else None)
    if args.command != "check-config" and not args.milestone:
        return _usage("--milestone is required", args.command)
    if (args.reset_stops and args.command not in ("run", "prepare")) or (
            args.baseline and args.command not in EXTERNAL):
        return _usage("that option does not belong to this command", args.command)
    if (args.reason is not None) != (args.command == "clear-stop"):
        return _usage("--reason belongs to clear-stop, and clear-stop needs it", args.command)
    if args.accept_new_snapshot and args.command != "clear-stop":
        return _usage("--accept-new-snapshot belongs to clear-stop", args.command)
    pinned = args.command in PINNED
    if args.expect_config_sha256 is not None and not pinned:
        return _usage("--expect-config-sha256 belongs to run, baseline, prepare, judge and abandon", args.command)
    if strict and pinned and not args.expect_config_sha256:
        return _usage("--expect-config-sha256 <hex> is required (check-config prints it)", args.command)
    external = args.command in JSON_COMMANDS
    payload: dict[str, Any] = {}
    try:
        if args.command == "check-config":
            digest = ls.file_sha256(pathlib.Path(args.config))
            if digest:
                print(f"config sha256: {digest}")
        cfg = ls.load_config(pathlib.Path(args.config), require_trusted=args.command != "status",
                             require_hardened=strict)
        if pinned and args.expect_config_sha256 is not None and cfg.config_sha256 != args.expect_config_sha256.lower():
            raise Stop(f"config: sha256 {cfg.config_sha256} differs from --expect-config-sha256")
        if args.command == "check-config":
            code, reason = 0, "config ok"
        else:
            runner = Runner(cfg)
            if args.command == "run":
                code, reason = runner.run(args.milestone, args.reset_stops)
            elif args.command == "status":
                code, reason = runner.status(args.milestone)
            elif args.command == "baseline":
                code, reason = runner.baseline(args.milestone)
            elif args.command == "prepare":
                code, payload = runner.external(runner.external_prepare, args.milestone,
                                                args.reset_stops, args.baseline)
            elif args.command == "clear-stop":
                code, payload = runner.external(runner.clear_stop, args.milestone, args.reason,
                                                args.accept_new_snapshot)
            elif args.command == "judge":
                code, payload = runner.external(runner.external_judge, args.milestone, args.baseline)
            else:
                code, payload = runner.external(runner.external_abandon, args.milestone, args.baseline)
    except (Stop, ls.StateError) as error:
        code, reason = 3, error.reason if isinstance(error, Stop) else str(error)
    except KeyboardInterrupt:
        code, reason = 3, "interrupted"
    except Exception as error:  # never a traceback
        code, reason = 3, f"internal error: {type(error).__name__}: {error}"
    if external:
        print(json.dumps(payload or {"status": "stopped", "reason": reason}))
    else:
        print(reason)
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:], strict=True))
