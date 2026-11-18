"""Build-down loop runner: the mechanical protection of the frozen files.

Usage (run from the controlling checkout, the repository root):
  python3.11 scripts/loop_runner.py check-config [--config PATH]
  python3.11 scripts/loop_runner.py run --milestone M [--config PATH] [--reset-stops]
  python3.11 scripts/loop_runner.py status --milestone M [--config PATH]
  python3.11 scripts/loop_runner.py baseline --milestone M [--config PATH]

The runner, not a model, picks each unit of the milestone's checklist, starts
one worker per iteration in a dedicated git worktree, decides whether the
worker touched a protected path, runs the oracle on a scratch worktree whose
protected paths are checked out again from the kept commit, and keeps the
worker's commit (fast-forwards `loop/<M>/kept`) or leaves it as evidence.
Config path default: stages/02_build/loop/config.json. State, all written with
write-then-rename, lives under the config's state_dir: `<M>/checklist.json`,
`<M>/results.tsv`, `<M>/evidence/<unit>-<n>.txt`, `<M>/run_state.json`.

Exit 0 only for "checklist empty" with the oracle green. Exit 3 for every
other stop; the reason is the LAST line of standard output and starts with one
of: `iteration budget spent`, `wall time spent`, `no progress`,
`same failure`, `protected path changed: <path>`, `worker blocked`,
`no runnable unit`, `config: ...`, `checklist: ...`, `state: ...`,
`manifest hash differs`, `trusted baseline differs`, `git ...`.
Exit 2 is a usage error. The runner never pushes and never touches `main`.
`--reset-stops` zeroes the no-progress and same-failure counters after a human
has dealt with such a stop; it does not reset iterations or wall time.
`stop_on_protected_change: false` in the config is test-only.
"""
from __future__ import annotations

import argparse
import contextlib
import hashlib
import json
import pathlib
import shutil
import sys
import tempfile
import time
from typing import Any, Callable, Iterator

import loop_state as ls
from loop_state import CmdResult, Failure, RunCommand, Stop, first_line as _first_line, real_run_command, subst as _subst

DEFAULT_CONFIG = "stages/02_build/loop/config.json"
DEFAULT_PROMPT = ("Implement exactly the one unit below (or every unit listed) in this worktree. "
                  "Change only the mutable files, never a test that exists or a protected file, "
                  "commit explicit files only, never push. If you cannot proceed, write the reason "
                  "to BLOCKED.md and stop.")
EVIDENCE_LINES = 60
CHUNK = 200


class Runner:
    def __init__(self, cfg: ls.Config, run_command: RunCommand = real_run_command,
                 clock: Callable[[], float] = time.monotonic,
                 out: Callable[[str], None] = print) -> None:
        self.cfg = cfg
        self._run_command = run_command
        self._clock = clock
        self._out = out
        self.command_log: list[list[str]] = []
        self._repo = cfg.loop_worktree  # worktree used for commit-level git work
        self._elapsed = 0.0

    # Process helpers ------------------------------------------------------

    def _exec(self, args: list[str], cwd: pathlib.Path, timeout_s: float | None = None) -> CmdResult:
        self.command_log.append(list(args))
        return self._run_command(list(args), str(cwd), timeout_s)

    def _git(self, repo: pathlib.Path, *args: str, check: bool = True) -> str:
        result = self._exec(["git", "-C", str(repo), *args], self.cfg.control_root)
        if check and result.returncode != 0:
            raise Stop(f"git {args[0]} failed: {_first_line(result.output)}")
        return result.output.rstrip("\n")

    def _ok(self, repo: pathlib.Path, *args: str) -> bool:
        return self._exec(["git", "-C", str(repo), *args], self.cfg.control_root).returncode == 0

    # Paths ----------------------------------------------------------------

    def _loop_dir(self, milestone: str) -> pathlib.Path:
        return self.cfg.state_dir / milestone

    def _load_checklist(self, milestone: str) -> dict[str, Any]:
        ls.check_id(milestone, "milestone")
        return ls.load_checklist(self._loop_dir(milestone) / "checklist.json")

    def _protected_globs(self) -> list[str]:
        return ls.read_glob_file(self.cfg.state_dir / "protected_paths.txt")

    # Start checks ---------------------------------------------------------

    def _check_manifest(self) -> None:
        try:
            digest = hashlib.sha256((self.cfg.control_root / "protected.sha256").read_bytes()).hexdigest()
        except OSError as error:
            raise Stop(f"manifest hash differs: cannot read protected.sha256: {error}") from None
        if digest != self.cfg.trusted_manifest_sha256:
            raise Stop("manifest hash differs: protected.sha256 does not hash to trusted_manifest_sha256")

    def _prepare(self, milestone: str, checklist: dict[str, Any]) -> str:
        """Create the worktree and the kept branch if needed; return the kept branch name."""
        root, wt = self.cfg.control_root, self.cfg.loop_worktree
        baseline = checklist["baseline"]
        self._git(root, "rev-parse", "--verify", f"{baseline}^{{commit}}")
        kept = f"loop/{milestone}/kept"
        if not wt.exists():
            self._git(root, "worktree", "add", "--detach", str(wt), baseline)
        else:
            self._git(wt, "rev-parse", "--git-dir")
        if not self._ok(root, "rev-parse", "--verify", f"refs/heads/{kept}"):
            self._git(root, "branch", kept, baseline)
        trusted = self.cfg.trusted_baseline_commit
        if not self._ok(root, "rev-parse", "--verify", f"{trusted}^{{commit}}"):
            raise Stop("trusted baseline differs: trusted_baseline_commit is not a commit")
        changed = self._git(root, "diff", "--name-only", "-z", trusted, kept).split("\0")
        protected = self._protected_globs()
        bad = [path for path in changed if path and ls.matches_any(path, protected)]
        if bad:
            raise Stop(f"trusted baseline differs: {bad[0]} changed between the trusted baseline and {kept}")
        return kept

    # Protection -----------------------------------------------------------

    def _protected_set(self, base: str) -> set[str]:
        tree = self._git(self._repo, "ls-tree", "-r", "--name-only", "-z", base).split("\0")
        globs = self._protected_globs() + self.cfg.test_globs
        return {path for path in tree if path and ls.matches_any(path, globs)}

    def _violations(self, base: str, head: str) -> list[str]:
        """Paths the worker changed that it may not change (sorted)."""
        wt, cfg = self._repo, self.cfg
        protected_globs = self._protected_globs()
        protected = self._protected_set(base)
        raw = self._git(wt, "diff", "--name-status", "-z", "--no-renames", base, head).split("\0")
        found: set[str] = set()
        for status, path in zip(raw[0::2], raw[1::2]):
            mutable = ls.matches_any(path, cfg.mutable_globs)
            if status.startswith("A"):
                is_test = ls.matches_any(path, cfg.test_globs)
                if ls.matches_any(path, protected_globs) or not (mutable or is_test):
                    found.add(path)
            elif path in protected or not mutable:
                found.add(path)
        return sorted(found)

    @contextlib.contextmanager
    def _scratch(self, head: str, base: str) -> Iterator[pathlib.Path]:
        """A detached worktree of `head` with every protected path restored from `base`."""
        wt = self._repo
        temp = pathlib.Path(tempfile.mkdtemp(prefix="cairn-oracle-"))
        tree = temp / "tree"
        try:
            self._git(wt, "worktree", "add", "--detach", str(tree), head)
            paths = sorted(self._protected_set(base))
            for start in range(0, len(paths), CHUNK):
                self._git(tree, "checkout", base, "--", *paths[start:start + CHUNK])
            yield tree
        finally:
            self._git(wt, "worktree", "remove", "--force", str(tree), check=False)
            shutil.rmtree(temp, ignore_errors=True)

    def _run_commands(self, commands: list[list[str]], mapping: dict[str, str],
                      cwd: pathlib.Path) -> Failure | None:
        for template in commands:
            args = [_subst(arg, mapping) for arg in template]
            result = self._exec(args, cwd, self.cfg.iteration_timeout_s)
            if result.returncode != 0 or result.timed_out:
                shown = " ".join(args)
                head = f"failing command: {shown}\nexit status: {result.returncode}\n"
                if result.timed_out:
                    return Failure(shown, "timeout", head + "timed out\n")
                lines = result.output.splitlines()[:EVIDENCE_LINES]
                return Failure(shown, _first_line(result.output), head + "\n".join(lines) + "\n")
        return None

    # Worker ---------------------------------------------------------------

    def _worker_args(self, prompt: str) -> list[str]:
        cfg = self.cfg
        mapping = {"model": cfg.worker_model, "permission_mode": cfg.permission_mode,
                   "iteration_usd": str(cfg.iteration_usd)}
        return [prompt if arg == "{prompt}" else _subst(arg, mapping) for arg in cfg.worker_command]

    def _prompt(self, body: str) -> str:
        path = self.cfg.state_dir / "worker_prompt.md"
        try:
            head = path.read_text(encoding="utf-8")
        except OSError:
            head = DEFAULT_PROMPT + "\n"
        return head + "\n" + body

    def _worker_outcome(self, base: str, wt: pathlib.Path, timed_out: bool) -> tuple[str, Failure | None]:
        """Return (head commit, early failure) after a worker ran in `wt`."""
        if timed_out:
            return base, Failure("worker timeout", f"no exit within {self.cfg.iteration_timeout_s}s",
                                 "worker timeout\n")
        head = self._git(wt, "rev-parse", "HEAD")
        if int(self._git(wt, "rev-list", "--count", f"{base}..{head}")) == 0:
            return head, Failure("no commit", "no new commit", "no commit\n")
        if self._git(wt, "status", "--porcelain"):
            return head, Failure("no commit", "working tree not clean", "no commit\nworking tree not clean\n")
        return head, None

    # One iteration --------------------------------------------------------

    def _iterate(self, milestone: str, checklist: dict[str, Any], unit: dict[str, Any],
                 state: dict[str, Any], kept: str) -> None:
        wt, cfg = self.cfg.loop_worktree, self.cfg
        number = unit["iterations"] + 1
        branch = f"loop/{milestone}/{unit['id']}-{number}"
        self._git(wt, "checkout", "-f", "-q", "-b", branch, kept)
        self._git(wt, "clean", "-fdq")
        base = self._git(wt, "rev-parse", kept)
        started = self._clock()
        previous = self._loop_dir(milestone) / "evidence" / f"{unit['id']}-{number - 1}.txt"
        body = json.dumps(unit, indent=2)
        if number > 1 and previous.exists():
            body += "\n\nEvidence of the previous failed iteration:\n" + previous.read_text(encoding="utf-8")
        result = self._exec(self._worker_args(self._prompt(body)), wt, cfg.iteration_timeout_s)
        if (wt / "BLOCKED.md").exists():
            reason = _first_line((wt / "BLOCKED.md").read_text(encoding="utf-8", errors="replace"))
            self._record(milestone, checklist, unit, state, number, started, base,
                         Failure("BLOCKED.md", reason, f"worker blocked\n{reason}\n"), status="blocked")
            raise Stop(f"worker blocked: {unit['id']}: {reason}")
        head, failure = self._worker_outcome(base, wt, result.timed_out)
        violations: list[str] = []
        if failure is None:
            violations = self._violations(base, head)
            if violations and cfg.stop_on_protected_change:
                failure = Failure("protected path changed", violations[0],
                                  "protected path changed\n" + "\n".join(violations) + "\n")
        if failure is None or (violations and not cfg.stop_on_protected_change):
            with self._scratch(head, base) as scratch:
                mapping = {"milestone": milestone, "unit": unit["id"], "unit_test": unit["test"]}
                oracle = self._run_commands(cfg.oracle_commands + cfg.regression_commands, mapping, scratch)
            failure = failure or oracle
            if violations and failure is None:
                failure = Failure("protected path changed", violations[0], "protected path changed\n")
        if failure is None:
            if not self._ok(wt, "merge-base", "--is-ancestor", base, head):
                failure = Failure("fast-forward", "kept is not an ancestor", "not a fast-forward\n")
            else:
                self._git(wt, "branch", "-f", kept, head)
        self._record(milestone, checklist, unit, state, number, started, head, failure)
        if failure is not None and failure.command == "protected path changed":
            raise Stop(f"protected path changed: {failure.line}")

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
            "first_failing_command": failure.command if failure else "", "first_error_line":
            failure.line if failure else "", "seconds": seconds, "commit": commit})
        state["elapsed_s"] = self._elapsed
        ls.save_checklist(loop_dir / "checklist.json", checklist)
        ls.save_run_state(loop_dir / "run_state.json", state)

    # Control flow ---------------------------------------------------------

    def run(self, milestone: str, reset_stops: bool = False) -> tuple[int, str]:
        """Run the loop; return (exit code, reason)."""
        try:
            return self._run(milestone, reset_stops)
        except (Stop, ls.StateError) as error:
            reason = error.reason if isinstance(error, Stop) else str(error)
            return 3, reason
        except Exception as error:  # last resort: a stop, never a traceback
            return 3, f"internal error: {type(error).__name__}: {error}"

    def _run(self, milestone: str, reset_stops: bool) -> tuple[int, str]:
        cfg = self.cfg
        checklist = self._load_checklist(milestone)
        self._check_manifest()
        kept = self._prepare(milestone, checklist)
        state_path = self._loop_dir(milestone) / "run_state.json"
        state = ls.load_run_state(state_path)
        if reset_stops:
            state["since_progress"], state["same_count"], state["last_failure"] = 0, 0, None
        base_elapsed, began = float(state["elapsed_s"]), self._clock()
        budget = cfg.max_iterations_factor * len(checklist["units"]) + cfg.max_iterations_extra
        self._out(f"results: {self._loop_dir(milestone) / 'results.tsv'}")
        while True:
            self._elapsed = base_elapsed + (self._clock() - began)
            unit = ls.next_unit(checklist)
            if all(u["status"] == "done" for u in checklist["units"]):
                failure = self._final_oracle(milestone, kept)
                if failure:
                    return 3, f"oracle red on kept: {failure.command}: {failure.line}"
                return 0, "checklist empty"
            for stopped, reason in (
                    (state["iterations"] >= budget, "iteration budget spent"),
                    (self._elapsed >= cfg.milestone_wall_s, "wall time spent"),
                    (state["since_progress"] >= cfg.no_progress_iterations, "no progress"),
                    (state["same_count"] >= cfg.same_failure_iterations, "same failure")):
                if stopped:
                    state["elapsed_s"] = self._elapsed
                    ls.save_run_state(state_path, state)
                    return 3, reason
            if unit is None:
                return 3, "no runnable unit: pending units wait on dependencies that are not done"
            self._out(f"iteration {state['iterations'] + 1}: unit {unit['id']}")
            self._iterate(milestone, checklist, unit, state, kept)

    def _final_oracle(self, milestone: str, kept: str) -> Failure | None:
        head = self._git(self.cfg.control_root, "rev-parse", kept)
        with self._scratch(head, head) as scratch:
            return self._run_commands(self.cfg.regression_commands, {"milestone": milestone}, scratch)

    # Status and baseline --------------------------------------------------

    def status(self, milestone: str) -> tuple[int, str]:
        checklist = self._load_checklist(milestone)
        state = ls.load_run_state(self._loop_dir(milestone) / "run_state.json")
        counts = {s: sum(u["status"] == s for u in checklist["units"]) for s in ls.STATUSES}
        return 0, (f"milestone {milestone}: pending {counts['pending']}, done {counts['done']}, "
                   f"blocked {counts['blocked']}, iterations used {state['iterations']}, "
                   f"wall seconds used {round(float(state['elapsed_s']))}")

    def baseline(self, milestone: str) -> tuple[int, str]:
        """One worker, the whole milestone, same protection and oracle."""
        cfg, root = self.cfg, self.cfg.control_root
        checklist = self._load_checklist(milestone)
        self._check_manifest()
        wt = pathlib.Path(str(cfg.loop_worktree) + "-baseline")
        base = self._git(root, "rev-parse", f"{checklist['baseline']}^{{commit}}")
        if not wt.exists():
            self._git(root, "worktree", "add", "--detach", str(wt), base)
        self._repo = wt
        self._git(wt, "checkout", "-f", "-q", "-B", f"loop/{milestone}/baseline-single", base)
        self._git(wt, "clean", "-fdq")
        started = self._clock()
        body = "Every unit of the milestone:\n" + json.dumps(checklist["units"], indent=2)
        result = self._exec(self._worker_args(self._prompt(body)), wt, cfg.iteration_timeout_s)
        head, failure = self._worker_outcome(base, wt, result.timed_out)
        green, regression_green = 0, False
        if failure is None:
            violations = self._violations(base, head)
            if violations:
                failure = Failure("protected path changed", violations[0], "")
        if failure is None:
            with self._scratch(head, base) as scratch:
                for unit in checklist["units"]:
                    mapping = {"milestone": milestone, "unit": unit["id"], "unit_test": unit["test"]}
                    green += self._run_commands(cfg.oracle_commands, mapping, scratch) is None
                regression_green = self._run_commands(cfg.regression_commands,
                                                      {"milestone": milestone}, scratch) is None
        seconds = round(self._clock() - started, 1)
        lines = [f"# Loop single-pass baseline: {milestone}", ""]
        if failure:
            lines += [f"stopped: {failure.command}: {failure.line}"]
        lines += [f"units green: {green} of {len(checklist['units'])}",
                  f"regression commands green: {'yes' if regression_green else 'no'}",
                  f"seconds: {seconds}", f"commit: {head}", ""]
        ls.atomic_write(root / "stages" / "02_build" / "output" / "loop_baseline.md", "\n".join(lines))
        if failure and failure.command == "protected path changed":
            return 3, f"protected path changed: {failure.line}"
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
    except Exception as error:  # never a traceback
        code, reason = 3, f"internal error: {type(error).__name__}: {error}"
    print(reason)
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
