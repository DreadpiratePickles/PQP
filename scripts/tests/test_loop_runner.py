"""Tests for scripts/loop_runner.py, the build-down loop runner.

Each test builds a real temporary git repository (the controlling checkout),
a fake worker and a fake oracle (small Python scripts in the temp directory)
and drives the runner in-process through `loop_runner.main`. No network, no
`claude`, and nothing here touches the real repository's branches or worktrees.
"""
import contextlib
import hashlib
import io
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import time
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import loop_runner  # noqa: E402
import loop_state  # noqa: E402

MILESTONE = "m1"

WORKER_PY = r'''
import json, os, subprocess, sys, time
here = os.path.dirname(os.path.abspath(__file__))
mode = sys.argv[2]
with open(os.path.join(here, "args.json"), "w") as handle:
    json.dump(sys.argv[1:], handle)

def git(*args):
    subprocess.run(["git", *args], check=True, capture_output=True)

def commit():
    git("add", "-A")
    git("commit", "-q", "-m", "worker " + mode)

def bump():
    with open("src/impl.txt", "a") as handle:
        handle.write("change %s\n" % time.time())

if mode == "commit":
    bump(); commit()
elif mode == "commit_newtest":
    bump()
    with open("tests/new_test.txt", "w") as handle:
        handle.write("a new test\n")
    commit()
elif mode == "protected":
    bump()
    with open("docs/spec.md", "a") as handle:
        handle.write("edited\n")
    commit()
elif mode == "rewrite_test":
    with open("tests/test_one.txt", "w") as handle:
        handle.write("rewritten to pass\n")
    commit()
elif mode == "sleep":
    child = subprocess.Popen(["sleep", "60"])
    with open(os.path.join(here, "pids.json"), "w") as handle:
        json.dump({"worker": os.getpid(), "child": child.pid}, handle)
    time.sleep(60)
elif mode == "blocked":
    with open("BLOCKED.md", "w") as handle:
        handle.write("need a human\n")
'''

ORACLE_PY = r'''
import os, sys
here = os.path.dirname(os.path.abspath(__file__))
mode = open(os.path.join(here, "oracle_mode.txt")).read().strip()
with open(os.path.join(here, "seen.txt"), "w") as handle:
    handle.write(open("tests/test_one.txt").read())
unit = sys.argv[1]
if mode == "red" or mode == "red:" + unit:
    print("FAILED: boom")
    print("detail line")
    sys.exit(1)
'''


def git(repo, *args):
    done = subprocess.run(["git", "-C", str(repo), *args], capture_output=True, text=True, check=True)
    return done.stdout.strip()


def unit(unit_id, deps=(), status="pending"):
    return {"id": unit_id, "spec": "spec row", "spec_line": 1, "test": "test_" + unit_id,
            "deps": list(deps), "status": status, "iterations": 0, "kept_commit": None}


class Env:
    """A controlling checkout, a state directory and a configuration."""

    def __init__(self, tmp, units=None, **config_changes):
        self.tmp = pathlib.Path(tmp)
        self.repo = self.tmp / "repo"
        self.state = self.tmp / "state"
        self.repo.mkdir()
        self.state.mkdir()
        git(self.repo, "init", "-q", "-b", "main")
        git(self.repo, "config", "user.email", "test@example.invalid")
        git(self.repo, "config", "user.name", "Test")
        for name, text in (("protected.sha256", "manifest\n"), ("docs/spec.md", "spec\n"),
                           ("tests/test_one.txt", "original test\n"), ("src/impl.txt", "v0\n")):
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        git(self.repo, "add", "protected.sha256", "docs", "tests", "src")
        git(self.repo, "commit", "-q", "-m", "baseline")
        self.baseline = git(self.repo, "rev-parse", "HEAD")
        (self.tmp / "worker.py").write_text(WORKER_PY)
        (self.tmp / "oracle.py").write_text(ORACLE_PY)
        self.set_oracle("green")
        (self.state / "protected_paths.txt").write_text("# protected\ndocs/**\nprotected.sha256\n")
        (self.state / "worker_prompt.md").write_text("Prompt $(touch pwned) and `touch pwned` here.\n")
        self.worker_mode = "commit"
        self.units = units if units is not None else [unit("u1")]
        self.config_path = self.state / "config.json"
        self.write_config(**config_changes)
        self.write_checklist()

    def set_oracle(self, mode):
        (self.tmp / "oracle_mode.txt").write_text(mode)

    def write_config(self, **changes):
        manifest = hashlib.sha256((self.repo / "protected.sha256").read_bytes()).hexdigest()
        oracle = [sys.executable, str(self.tmp / "oracle.py")]
        config = {
            "worker_model": "test-model",
            "worker_command": [sys.executable, str(self.tmp / "worker.py"), "{prompt}",
                               changes.pop("worker_mode", self.worker_mode)],
            "permission_mode": "acceptEdits",
            "max_iterations_factor": 2, "max_iterations_extra": 5,
            "milestone_wall_s": 3600, "iteration_timeout_s": 60, "iteration_usd": 4,
            "no_progress_iterations": 10, "same_failure_iterations": 10,
            "trusted_baseline_commit": self.baseline, "trusted_manifest_sha256": manifest,
            "loop_worktree": str(self.tmp / "loop-wt"),
            "oracle_commands": [oracle + ["{unit}"]],
            "regression_commands": [oracle + ["regression"]],
            "test_globs": ["tests/**"], "mutable_globs": ["src/**"],
            "control_root": str(self.repo), "state_dir": str(self.state),
        }
        for key, value in changes.items():
            if value is None:
                config.pop(key, None)
            else:
                config[key] = value
        self.config_path.write_text(json.dumps(config))

    def write_checklist(self, units=None, baseline=None):
        data = {"milestone": MILESTONE, "baseline": baseline or self.baseline,
                "units": units if units is not None else self.units}
        path = self.state / MILESTONE / "checklist.json"
        path.parent.mkdir(exist_ok=True)
        path.write_text(json.dumps(data))

    def checklist(self):
        return json.loads((self.state / MILESTONE / "checklist.json").read_text())

    def results(self):
        path = self.state / MILESTONE / "results.tsv"
        if not path.exists():
            return []
        lines = path.read_text().splitlines()
        header = lines[0].split("\t")
        return [dict(zip(header, line.split("\t"))) for line in lines[1:]]

    def kept(self):
        return git(self.repo, "rev-parse", f"loop/{MILESTONE}/kept")

    def run(self, *extra):
        return invoke(["run", "--milestone", MILESTONE, "--config", str(self.config_path), *extra])


def invoke(argv):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = loop_runner.main(argv)
    lines = out.getvalue().strip().splitlines()
    return code, (lines[-1] if lines else ""), out.getvalue()


class RunnerTests(unittest.TestCase):
    def env(self, **kwargs):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        return Env(temp.name, **kwargs)

    # Keep and leave -------------------------------------------------------

    def test_keeps_iteration_when_oracle_green(self):
        env = self.env(worker_mode="commit_newtest")
        code, last, _ = env.run()
        self.assertEqual(code, 0, last)
        self.assertTrue(last.startswith("checklist empty"), last)
        self.assertNotEqual(env.kept(), env.baseline)
        entry = env.checklist()["units"][0]
        self.assertEqual(entry["status"], "done")
        self.assertEqual(entry["kept_commit"], env.kept())
        rows = env.results()
        self.assertEqual(len(rows), 1)
        self.assertEqual((rows[0]["unit"], rows[0]["kept"]), ("u1", "yes"))
        self.assertIn("tests/new_test.txt", git(env.repo, "ls-tree", "-r", "--name-only", env.kept()))

    def test_leaves_iteration_when_oracle_red(self):
        env = self.env(max_iterations_factor=1, max_iterations_extra=0)
        env.set_oracle("red")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("iteration budget spent"), last)
        self.assertEqual(env.kept(), env.baseline)
        self.assertTrue(git(env.repo, "branch", "--list", f"loop/{MILESTONE}/u1-1"))
        evidence = (env.state / MILESTONE / "evidence" / "u1-1.txt").read_text()
        self.assertIn("FAILED: boom", evidence)
        self.assertIn("exit status: 1", evidence)
        entry = env.checklist()["units"][0]
        self.assertEqual((entry["status"], entry["iterations"]), ("pending", 1))
        self.assertEqual(env.results()[0]["kept"], "no")

    # Mechanical protection ------------------------------------------------

    def test_stops_when_worker_edits_protected_file(self):
        env = self.env(worker_mode="protected")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("protected path changed: docs/spec.md"), last)
        self.assertEqual(env.kept(), env.baseline)
        self.assertEqual(env.checklist()["units"][0]["status"], "pending")

        # An existing test file is protected because it exists at `kept`, even if unlisted.
        rewrite = self.env(worker_mode="rewrite_test")
        code, last, _ = rewrite.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("protected path changed: tests/test_one.txt"), last)
        self.assertEqual(rewrite.kept(), rewrite.baseline)

    def test_oracle_runs_with_trusted_copies(self):
        env = self.env(worker_mode="rewrite_test", stop_on_protected_change=False,
                       max_iterations_factor=1, max_iterations_extra=0)
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        seen = (env.tmp / "seen.txt").read_text()
        self.assertEqual(seen, git(env.repo, "show", f"{env.baseline}:tests/test_one.txt") + "\n")
        self.assertNotEqual(seen, "rewritten to pass\n")
        self.assertEqual(env.kept(), env.baseline, "a protected change is never kept")
        self.assertEqual(git(env.repo, "worktree", "list", "--porcelain").count("worktree "), 2,
                         "the scratch worktree is removed")

    # Stops ----------------------------------------------------------------

    def test_stops_on_same_failure_three_times(self):
        env = self.env(same_failure_iterations=3, max_iterations_factor=10)
        env.set_oracle("red")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("same failure"), last)
        self.assertEqual(len(env.results()), 3)

    def test_stops_on_no_progress(self):
        env = self.env(no_progress_iterations=2, max_iterations_factor=10)
        env.set_oracle("red")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("no progress"), last)
        self.assertEqual(len(env.results()), 2)
        code, last, _ = env.run("--reset-stops")
        self.assertTrue(last.startswith("no progress"), last)
        self.assertEqual(len(env.results()), 4)

    def test_stops_on_iteration_budget(self):
        env = self.env(max_iterations_factor=1, max_iterations_extra=1)
        env.set_oracle("red")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("iteration budget spent"), last)
        self.assertEqual(len(env.results()), 2)

    def test_stops_on_wall_time(self):
        env = self.env(milestone_wall_s=50)
        (env.state / MILESTONE / "run_state.json").write_text(json.dumps({"elapsed_s": 100}))
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("wall time spent"), last)
        self.assertEqual(env.results(), [])
        self.assertFalse((env.tmp / "args.json").exists(), "no worker was started")

    def test_kills_worker_at_iteration_timeout(self):
        env = self.env(worker_mode="sleep", iteration_timeout_s=1,
                       max_iterations_factor=1, max_iterations_extra=0)
        started = time.monotonic()
        code, last, _ = env.run()
        self.assertLess(time.monotonic() - started, 30)
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("iteration budget spent"), last)
        self.assertEqual(env.results()[0]["first_failing_command"], "worker timeout")
        pids = json.loads((env.tmp / "pids.json").read_text())
        for pid in pids.values():
            for _ in range(40):
                try:
                    os.kill(pid, 0)
                except ProcessLookupError:
                    break
                time.sleep(0.1)
            else:
                self.fail(f"process {pid} survived the timeout")

    def test_blocked_file_stops(self):
        env = self.env(worker_mode="blocked")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("worker blocked"), last)
        self.assertEqual(env.checklist()["units"][0]["status"], "blocked")
        self.assertEqual(env.kept(), env.baseline)

    def test_checklist_empty_exits_zero(self):
        env = self.env(units=[unit("u1", status="done")])
        code, last, _ = env.run()
        self.assertEqual(code, 0, last)
        self.assertTrue(last.startswith("checklist empty"), last)
        self.assertFalse((env.tmp / "args.json").exists())
        env.set_oracle("red")
        code, last, _ = env.run()
        self.assertEqual(code, 3, "an empty checklist is a success only while the oracle is green")
        self.assertFalse(last.startswith("checklist empty"), last)

    def test_no_commit_is_a_failed_iteration(self):
        env = self.env(worker_mode="nothing", max_iterations_factor=1, max_iterations_extra=0)
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertEqual(env.results()[0]["first_failing_command"], "no commit")
        self.assertEqual(env.kept(), env.baseline)

    def test_unit_with_unmet_deps_is_not_picked(self):
        env = self.env(units=[unit("u2", deps=["u1"]), unit("u1")])
        code, last, _ = env.run()
        self.assertEqual(code, 0, last)
        self.assertEqual([row["unit"] for row in env.results()], ["u1", "u2"])
        blocked = self.env(units=[unit("u0", status="blocked"), unit("u1", deps=["u0"])])
        code, last, _ = blocked.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("no runnable unit"), last)
        self.assertFalse((blocked.tmp / "args.json").exists())

    # Start refusals -------------------------------------------------------

    def test_refuses_to_start_without_budget_numbers(self):
        env = self.env(iteration_usd=None)
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("config:"), last)
        self.assertFalse((env.tmp / "args.json").exists())
        code, last, _ = invoke(["check-config", "--config", str(env.config_path)])
        self.assertEqual((code, last.startswith("config:")), (3, True))
        env.write_config()
        code, last, _ = invoke(["check-config", "--config", str(env.config_path)])
        self.assertEqual((code, last), (0, "config ok"))
        env.write_config(trusted_baseline_commit="")
        code, last, _ = invoke(["check-config", "--config", str(env.config_path)])
        self.assertEqual(code, 3)
        self.assertIn("trusted_baseline_commit", last)

    def test_refuses_to_start_when_manifest_hash_differs(self):
        env = self.env(trusted_manifest_sha256="0" * 64)
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("manifest hash differs"), last)
        self.assertFalse((env.tmp / "args.json").exists())
        # The protected files at the checklist baseline must equal the trusted commit's.
        other = self.env()
        (other.repo / "docs/spec.md").write_text("spec changed\n")
        git(other.repo, "commit", "-q", "-am", "alter the specification")
        other.write_checklist(baseline=git(other.repo, "rev-parse", "HEAD"))
        code, last, _ = other.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("trusted baseline differs"), last)

    # Safety ---------------------------------------------------------------

    def test_worker_started_with_argument_array(self):
        env = self.env()
        code, _, _ = env.run()
        self.assertEqual(code, 0)
        received = json.loads((env.tmp / "args.json").read_text())
        self.assertEqual(len(received), 2, "the prompt is exactly one argument")
        self.assertIn("Prompt $(touch pwned) and `touch pwned` here.\n", received[0])
        self.assertIn('"id": "u1"', received[0], "the unit's entry follows the prompt file")
        found = [name for _, _, names in os.walk(env.tmp) for name in names if name == "pwned"]
        self.assertEqual(found, [])

    def test_never_pushes(self):
        env = self.env()
        runner = loop_runner.Runner(loop_state.load_config(env.config_path))
        code, _ = runner.run(MILESTONE)
        self.assertEqual(code, 0)
        self.assertGreater(len(runner.command_log), 5)
        self.assertTrue(all(isinstance(args, list) for args in runner.command_log))
        self.assertFalse([args for args in runner.command_log if "push" in args])
        self.assertTrue([args for args in runner.command_log if args[:2] == ["git", "-C"]])

    # Baseline -------------------------------------------------------------

    def test_baseline_reports_units_green(self):
        env = self.env(units=[unit("u1"), unit("u2")])
        env.set_oracle("red:u2")
        code, last, _ = invoke(["baseline", "--milestone", MILESTONE, "--config", str(env.config_path)])
        self.assertEqual(code, 0, last)
        report = (env.repo / "stages/02_build/output/loop_baseline.md").read_text()
        self.assertIn("units green: 1 of 2", report)
        prompt = json.loads((env.tmp / "args.json").read_text())[0]
        self.assertIn('"id": "u1"', prompt)
        self.assertIn('"id": "u2"', prompt)
        self.assertTrue((env.tmp / "loop-wt-baseline").is_dir())


if __name__ == "__main__":
    unittest.main()
