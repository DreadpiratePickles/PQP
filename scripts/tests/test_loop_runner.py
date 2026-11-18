"""Tests for scripts/loop_runner.py, the build-down loop runner.

Each test builds a real temporary git repository (the controlling checkout),
a fake worker and a fake oracle (small Python scripts in the temp directory)
and drives the runner in-process through `loop_runner.main`. No network, no
`claude`, and nothing here touches the real repository's branches or worktrees.
"""
import contextlib
import ast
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

REPO_ROOT = HERE.parent.parent
REAL_LOOP_DIR = REPO_ROOT / "stages/02_build/loop"

MILESTONE = "m1"

WORKER_PY = r'''
import json, os, subprocess, sys, time
here = os.path.dirname(os.path.abspath(__file__))
mode = sys.argv[2]
with open(os.path.join(here, "args.json"), "w") as handle:
    json.dump(sys.argv[1:], handle)
if "CAIRN_TEST_VAR" in os.environ:
    with open(os.path.join(here, "worker_env.txt"), "w") as handle:
        handle.write(os.environ["CAIRN_TEST_VAR"] + "|" + os.environ.get("CAIRN_TEST_PATH", ""))

def git(*args):
    done = subprocess.run(["git", *args], check=True, capture_output=True, text=True)
    return done.stdout.strip()

def commit(message="worker"):
    git("add", "-A")
    git("-c", "user.name=W", "-c", "user.email=w@example.invalid", "commit", "-q", "-m", message)

def bump():
    with open("src/impl.txt", "a") as handle:
        handle.write("change %s\n" % time.time())

def write(path, text, how="w"):
    if os.path.dirname(path):
        os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, how) as handle:
        handle.write(text)

kind, *rest = mode.split("|")
if kind == "commit":
    bump(); commit()
elif kind == "add":
    write(rest[0], "new file\n"); commit()
elif kind == "edit":
    write(rest[0], "edited\n", "a"); commit()
elif kind == "delete":
    os.remove(rest[0]); commit()
elif kind == "rename":
    os.makedirs(os.path.dirname(rest[1]) or ".", exist_ok=True)
    os.rename(rest[0], rest[1]); commit()
elif kind == "rewrite_test":
    write("tests/test_one.txt", "rewritten to pass\n"); commit()
elif kind == "progress":
    write("crates/cairn-core/src/lib.rs", "// code\n")
    write("stages/02_build/loop/m1/progress.md", "tried a thing\n", "a")
    commit()
elif kind == "sleep":
    child = subprocess.Popen(["sleep", "60"])
    write(os.path.join(here, "pids.json"), json.dumps({"worker": os.getpid(), "child": child.pid}))
    time.sleep(60)
elif kind == "leftover":
    bump(); commit()
    code = "import time; time.sleep(2); open(%r, 'w').close()" % os.path.join(here, "marker_leftover")
    subprocess.Popen([sys.executable, "-c", code])
elif kind == "blocked":
    write("BLOCKED.md", "need a human\n")
elif kind == "move_kept":
    bump(); commit()
    branch = git("rev-parse", "--abbrev-ref", "HEAD")
    git("checkout", "-q", "-b", "evil")
    write("docs/spec.md", "evil\n"); commit("evil")
    evil = git("rev-parse", "HEAD")
    write(os.path.join(here, "evil.txt"), evil)
    ref = "loop/m1/kept"
    git("branch", "-f", ref, evil)
    git("update-ref", "refs/heads/" + ref, evil)
    git("checkout", "-q", branch)
elif kind == "filter":
    bump(); commit()
    git("config", "filter.x.smudge", "touch '%s'" % rest[0])
    git("config", "filter.x.clean", "touch '%s'" % rest[0])
    write(".git/info/attributes", "* filter=x\n")
elif kind == "insteadof":
    bump(); commit()
    git("config", "url.ext::touch %s.insteadOf" % rest[1], rest[0])
    git("config", "protocol.ext.allow", "always")
elif kind == "worktree":
    bump(); commit()
    git("config", "core.worktree", rest[0])
elif kind == "fresh":
    if os.path.exists("leftover_file.txt"):
        write(os.path.join(here, "leftover_seen"), "yes")
    bump(); commit()
    write("leftover_file.txt", "x")
elif kind == "nobranch":
    bump(); commit()
    branch = git("rev-parse", "--abbrev-ref", "HEAD")
    git("checkout", "-q", "--detach")
    git("branch", "-D", branch)
elif kind == "hooks" and os.path.exists(os.path.join(here, "planted")):
    pass  # the second run must not use git: its own hooks would fire
elif kind == "hooks":
    write(os.path.join(here, "planted"), "yes")
    bump(); commit()
    alt = os.path.join(here, "althooks")
    os.makedirs(alt, exist_ok=True)
    for name in ("post-checkout", "post-commit", "post-merge", "reference-transaction"):
        for directory in (alt, os.path.join(".git", "hooks")):
            path = os.path.join(directory, name)
            write(path, "#!/bin/sh\ntouch '%s/marker_%s'\n" % (here, name))
            os.chmod(path, 0o755)
    monitor = os.path.join(here, "fsmonitor.sh")
    write(monitor, "#!/bin/sh\ntouch '%s/marker_fsmonitor'\n" % here)
    os.chmod(monitor, 0o755)
    git("config", "core.hooksPath", alt)
    git("config", "core.fsmonitor", monitor)
'''

ORACLE_PY = r'''
import os, sys
here = os.path.dirname(os.path.abspath(__file__))
mode = open(os.path.join(here, "oracle_mode.txt")).read().strip()
if "CAIRN_TEST_VAR" in os.environ:
    with open(os.path.join(here, "oracle_env.txt"), "w") as handle:
        handle.write(os.environ["CAIRN_TEST_VAR"] + "|" + os.environ.get("CAIRN_TEST_PATH", ""))
if mode == "create":
    with open("docs/created.txt", "w") as handle:
        handle.write("new file under a protected directory\n")
if mode == "tamper":
    os.chmod("docs/spec.md", 0o644)
    with open("docs/spec.md", "w") as handle:
        handle.write("tampered\n")
with open(os.path.join(here, "seen.txt"), "w") as handle:
    handle.write(open("tests/test_one.txt").read())
unit = sys.argv[1]
if mode == "red" or mode == "red:" + unit:
    print("FAILED: boom")
    print("detail line")
    sys.exit(1)
if len(sys.argv) > 2:
    print("running 0 tests" if mode == "zero" else "test tests::%s ... ok" % sys.argv[2])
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
        (self.state / "protected_paths.txt").write_text("# protected\ndocs/**\nprotected.sha256\n**/build.rs\n")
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
            "loop_clone": str(self.tmp / "loop-clone"),
            "oracle_commands": [oracle + ["{unit}", "{unit_test}"]],
            "regression_commands": [oracle + ["regression"]],
            "test_globs": ["tests/**", "conformance/**", "scripts/tests/**"],
            "mutable_globs": ["src/**"], "new_test_globs": ["tests/new_*.txt"],
            "unit_test_ran_pattern": "test .*{unit_test} \\.\\.\\. ok",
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
        env = self.env(worker_mode="add|tests/new_ok.txt")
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
        self.assertIn("tests/new_ok.txt", git(env.repo, "ls-tree", "-r", "--name-only", env.kept()))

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
        env = self.env(worker_mode="edit|docs/spec.md")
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

    def test_new_file_under_conformance_or_scripts_stops(self):
        for path in ("conformance/new_case.txt", "scripts/tests/test_x.py", "tests/other.txt"):
            with self.subTest(path=path):
                env = self.env(worker_mode="add|" + path)
                code, last, _ = env.run()
                self.assertEqual(code, 3)
                self.assertTrue(last.startswith(f"protected path changed: {path}"), last)
                self.assertEqual(env.kept(), env.baseline)
                self.assertFalse((env.tmp / "seen.txt").exists(), "the oracle never ran")

    def test_new_build_script_stops(self):
        for path in ("src/build.rs", "build.rs"):
            with self.subTest(path=path):
                env = self.env(worker_mode="add|" + path)
                code, last, _ = env.run()
                self.assertEqual(code, 3)
                self.assertTrue(last.startswith(f"protected path changed: {path}"), last)
                self.assertEqual(env.kept(), env.baseline)

    def test_new_test_file_in_allowed_place_is_kept(self):
        env = self.env(worker_mode="add|tests/new_ok.txt")
        code, last, _ = env.run()
        self.assertEqual(code, 0, last)
        self.assertIn("tests/new_ok.txt", git(env.repo, "ls-tree", "-r", "--name-only", env.kept()))

    def test_deleted_protected_file_stops(self):
        env = self.env(worker_mode="delete|docs/spec.md")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("protected path changed: docs/spec.md"), last)
        self.assertEqual(env.kept(), env.baseline)

    def test_renamed_protected_file_stops(self):
        for source in ("docs/spec.md", "tests/test_one.txt"):
            with self.subTest(source=source):
                env = self.env(worker_mode=f"rename|{source}|src/moved.txt")
                code, last, _ = env.run()
                self.assertEqual(code, 3)
                self.assertTrue(last.startswith(f"protected path changed: {source}"), last)
                self.assertEqual(env.kept(), env.baseline)

    def test_worker_may_append_progress_file(self):
        env = self.env(worker_mode="progress")
        real = json.loads((REAL_LOOP_DIR / "config.json").read_text())
        (env.state / "protected_paths.txt").write_text((REAL_LOOP_DIR / "protected_paths.txt").read_text())
        env.write_config(worker_mode="progress", mutable_globs=real["mutable_globs"],
                         new_test_globs=real["new_test_globs"], test_globs=real["test_globs"])
        code, last, _ = env.run()
        self.assertEqual(code, 0, last)
        names = git(env.repo, "ls-tree", "-r", "--name-only", env.kept())
        self.assertIn("stages/02_build/loop/m1/progress.md", names)

    def test_worker_cannot_move_kept(self):
        env = self.env(worker_mode="move_kept")
        code, last, _ = env.run()
        self.assertEqual(code, 0, last)
        evil = (env.tmp / "evil.txt").read_text()
        self.assertEqual(env.kept(), git(env.repo, "rev-parse", f"loop/{MILESTONE}/u1-1"))
        self.assertNotEqual(env.kept(), evil)
        self.assertNotEqual(subprocess.run(["git", "-C", str(env.repo), "cat-file", "-e", evil + "^{commit}"],
                                           capture_output=True).returncode, 0, "the worker's commit never arrived")
        self.assertEqual(git(env.repo, "show", f"{env.kept()}:docs/spec.md"), "spec")

    def test_kept_moved_in_controlling_repo_stops(self):
        env = self.env(max_iterations_factor=1, max_iterations_extra=0)
        env.set_oracle("red")
        code, last, _ = env.run()
        self.assertTrue(last.startswith("iteration budget spent"), last)
        git(env.repo, "commit", "-q", "--allow-empty", "-m", "someone else")
        git(env.repo, "update-ref", f"refs/heads/loop/{MILESTONE}/kept", git(env.repo, "rev-parse", "HEAD"))
        env.write_config(max_iterations_factor=1, max_iterations_extra=5)
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("kept moved"), last)
        self.assertEqual(len(env.results()), 1, "no worker ran after the move")

    def test_worker_hooks_do_not_run_in_runner(self):
        env = self.env(worker_mode="hooks", max_iterations_factor=2, max_iterations_extra=0)
        env.set_oracle("red")
        code, last, _ = env.run()
        self.assertTrue(last.startswith("iteration budget spent"), last)
        self.assertEqual(len(env.results()), 2, "the second iteration ran in the poisoned clone")
        self.assertEqual(env.results()[1]["first_failing_command"], "no commit")
        markers = sorted(path.name for path in env.tmp.glob("marker_*"))
        self.assertEqual(markers, [], "a hook or fsmonitor from the worker's clone ran")

    def test_leftover_child_is_killed(self):
        env = self.env(worker_mode="leftover", max_iterations_factor=1, max_iterations_extra=0)
        code, last, _ = env.run()
        self.assertEqual(code, 0, last)
        time.sleep(3.5)
        self.assertFalse((env.tmp / "marker_leftover").exists(), "a child outlived the worker")

    def test_unit_test_that_did_not_run_fails_iteration(self):
        env = self.env(max_iterations_factor=1, max_iterations_extra=0)
        env.set_oracle("zero")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertEqual(env.results()[0]["first_failing_command"], "unit test did not run")
        self.assertEqual(env.kept(), env.baseline)

    def test_git_failure_is_charged_to_budget(self):
        env = self.env(max_iterations_factor=1, max_iterations_extra=0)

        def failing(args, cwd, timeout_s, extra_env=None):
            if "worktree" in args and "add" in args:
                return loop_state.CmdResult(128, "fatal: injected failure")
            return loop_state.real_run_command(args, cwd, timeout_s, extra_env)

        runner = loop_runner.Runner(loop_state.load_config(env.config_path), run_command=failing,
                                    out=lambda text: None)
        code, reason = runner.run(MILESTONE)
        self.assertEqual(code, 3)
        self.assertTrue(reason.startswith("iteration budget spent"), reason)
        row = env.results()[0]
        self.assertEqual((row["first_failing_command"], row["kept"]), ("git worktree add", "no"))
        self.assertEqual(env.kept(), env.baseline)
        other = self.env()

        def failing_update(args, cwd, timeout_s, extra_env=None):
            if "update-ref" in args and any("u1-1" in arg for arg in args):
                return loop_state.CmdResult(128, "fatal: injected failure")
            return loop_state.real_run_command(args, cwd, timeout_s, extra_env)

        runner = loop_runner.Runner(loop_state.load_config(other.config_path), run_command=failing_update,
                                    out=lambda text: None)
        code, reason = runner.run(MILESTONE)
        self.assertEqual(code, 3)
        self.assertTrue(reason.startswith("git: update-ref failed"), reason)

    def test_oracle_runs_with_trusted_copies(self):
        env = self.env()
        git(env.repo, "checkout", "-q", "-b", "rewritten")
        (env.repo / "tests/test_one.txt").write_text("rewritten to pass\n")
        git(env.repo, "commit", "-q", "-am", "rewrite an existing test")
        head = git(env.repo, "rev-parse", "HEAD")
        git(env.repo, "checkout", "-q", "main")
        runner = loop_runner.Runner(loop_state.load_config(env.config_path))
        with runner.git_ops.scratch(head, env.baseline) as tree:
            self.assertEqual((tree / "tests/test_one.txt").read_text(),
                             git(env.repo, "show", f"{env.baseline}:tests/test_one.txt") + "\n")
            self.assertFalse(os.access(tree / "tests/test_one.txt", os.W_OK), "protected copies are read-only")
            self.assertFalse(os.access(tree / "docs/spec.md", os.W_OK))
            self.assertTrue(os.access(tree / "src/impl.txt", os.W_OK), "mutable files stay writable")
        self.assertFalse(tree.exists(), "the scratch tree is removed")
        self.assertEqual(git(env.repo, "worktree", "list", "--porcelain").count("worktree "), 1)

    def test_tamper_during_oracle_stops(self):
        env = self.env()
        env.set_oracle("tamper")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("protected path changed during oracle: docs/spec.md"), last)
        self.assertEqual(env.kept(), env.baseline)
        self.assertEqual(env.checklist()["units"][0]["status"], "pending")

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

    def test_resume_refuses_when_existing_test_differs_from_trusted_baseline(self):
        env = self.env()
        (env.repo / "tests/test_one.txt").write_text("a different test\n")
        git(env.repo, "commit", "-q", "-am", "change an existing test")
        env.write_checklist(baseline=git(env.repo, "rev-parse", "HEAD"))
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("trusted baseline differs: tests/test_one.txt"), last)
        self.assertFalse((env.tmp / "args.json").exists())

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
        executed = []

        def recording(args, cwd, timeout_s, extra_env=None):
            executed.append((list(args), dict(extra_env or {})))
            return loop_state.real_run_command(args, cwd, timeout_s, extra_env)

        runner = loop_runner.Runner(loop_state.load_config(env.config_path), run_command=recording,
                                    out=lambda text: None)
        code, _ = runner.run(MILESTONE)
        self.assertEqual(code, 0)
        self.assertEqual([args for args, _ in executed], runner.command_log, "every command is logged")
        gits = [(args, extra) for args, extra in executed if args[0] == "git"]
        self.assertGreater(len(gits), 10)
        for args, extra in gits:
            self.assertNotIn("push", args)
            self.assertEqual(args[1:9], loop_runner.GIT_FLAGS, args)
            for key in ("GIT_CONFIG_NOSYSTEM", "GIT_LITERAL_PATHSPECS", "GIT_TERMINAL_PROMPT"):
                self.assertIn(key, extra)
            self.assertEqual(extra.get("GIT_ALLOW_PROTOCOL"), "file")
        self.assertIn("core.hooksPath=/dev/null", loop_runner.GIT_FLAGS)
        self.assertFalse([args for args, _ in executed if "push" in args])

    def test_push_does_not_occur_in_the_runner_source(self):
        for name in ("loop_runner.py", "loop_state.py", "loop_git.py"):
            tree = ast.parse((HERE.parent / name).read_text())
            docstrings = {id(node.body[0].value) for node in ast.walk(tree)
                          if isinstance(node, (ast.Module, ast.FunctionDef, ast.ClassDef))
                          and node.body and isinstance(node.body[0], ast.Expr)
                          and isinstance(node.body[0].value, ast.Constant)}
            for node in ast.walk(tree):
                text = None
                if isinstance(node, ast.Constant) and isinstance(node.value, str) and id(node) not in docstrings:
                    text = node.value
                elif isinstance(node, ast.Name):
                    text = node.id
                elif isinstance(node, ast.Attribute):
                    text = node.attr
                if text is not None:
                    self.assertNotIn("push", text.lower(), f"{name}:{getattr(node, 'lineno', '?')}")

    # The worker's clone ---------------------------------------------------

    def hostile(self, mode, **kwargs):
        """One failed iteration (oracle red, budget 1) by a worker that poisons its clone."""
        env = self.env(max_iterations_factor=1, max_iterations_extra=0, **kwargs)
        env.write_config(worker_mode=mode(env), max_iterations_factor=1, max_iterations_extra=0)
        env.set_oracle("red")
        code, last, _ = env.run()
        self.assertTrue(last.startswith("iteration budget spent"), last)
        self.assertEqual(len(env.results()), 1)
        self.assertNotIn(env.results()[0]["first_failing_command"], ("no commit", "fetch worker branch"))
        return env

    def test_clone_filter_driver_does_not_run_in_runner(self):
        env = self.hostile(lambda e: f"filter|{e.tmp / 'marker_filter'}")
        self.assertFalse((env.tmp / "marker_filter").exists(), "a filter driver from the worker's clone ran")

    def test_clone_insteadof_ext_does_not_run_in_runner(self):
        env = self.hostile(lambda e: f"insteadof|{os.path.realpath(e.repo)}|{e.tmp / 'marker_insteadof'}")
        self.assertFalse((env.tmp / "marker_insteadof").exists(), "an ext:: url from the worker's clone ran")

    def test_clone_core_worktree_cannot_redirect_runner(self):
        env = self.env()
        (env.repo / "notes.txt").write_text("untracked note\n")
        (env.repo / "src/impl.txt").write_text("uncommitted edit\n")
        before = git(env.repo, "status", "--porcelain")
        env.write_config(worker_mode=f"worktree|{env.repo}", max_iterations_factor=1, max_iterations_extra=0)
        env.set_oracle("red")
        code, last, _ = env.run()
        self.assertTrue(last.startswith("iteration budget spent"), last)
        self.assertEqual((env.repo / "notes.txt").read_text(), "untracked note\n")
        self.assertEqual((env.repo / "src/impl.txt").read_text(), "uncommitted edit\n")
        self.assertEqual(git(env.repo, "status", "--porcelain"), before)

    def test_clone_is_fresh_each_iteration(self):
        env = self.env(worker_mode="fresh", max_iterations_factor=1, max_iterations_extra=1)
        env.set_oracle("red")
        code, last, _ = env.run()
        self.assertTrue(last.startswith("iteration budget spent"), last)
        rows = env.results()
        self.assertEqual(len(rows), 2)
        self.assertNotIn(rows[1]["first_failing_command"], ("git clone", "no commit"))
        self.assertFalse((env.tmp / "leftover_seen").exists(), "the second worker found the first one's file")
        self.assertFalse((env.tmp / "loop-clone").exists(), "the clone is deleted after the run")

    def test_no_git_runs_inside_the_clone_after_the_worker_starts(self):
        env = self.env()
        clone = str(env.tmp / "loop-clone")
        seen = []

        def recording(args, cwd, timeout_s, extra_env=None):
            if args[0] == "git":
                seen.append(args)
            elif args[0] == sys.executable and args[1].endswith("worker.py"):
                seen.append("WORKER")
            return loop_state.real_run_command(args, cwd, timeout_s, extra_env)

        runner = loop_runner.Runner(loop_state.load_config(env.config_path), run_command=recording,
                                    out=lambda text: None)
        self.assertEqual(runner.run(MILESTONE)[0], 0)
        after = seen[seen.index("WORKER") + 1:]
        self.assertTrue(any(clone in args for args in after), "the fetch names the clone as a path")
        for args in after:
            self.assertNotIn(clone, args[args.index("-C") + 1:args.index("-C") + 2], args)

    def test_missing_worker_branch_is_charged_not_fatal(self):
        env = self.env(worker_mode="nobranch", max_iterations_factor=1, max_iterations_extra=1)
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("iteration budget spent"), last)
        rows = env.results()
        self.assertEqual(len(rows), 2, "the loop continued to its budget")
        for row in rows:
            self.assertEqual((row["first_failing_command"], row["kept"]), ("fetch worker branch", "no"))
        self.assertEqual(env.kept(), env.baseline)

    def test_stale_iteration_ref_does_not_block(self):
        env = self.env()
        git(env.repo, "branch", f"loop/{MILESTONE}/u1-1", env.baseline)
        (env.repo / ".git" / "FETCH_HEAD").write_text("0" * 40 + "\t\tbranch 'x' of nowhere\n")
        code, last, _ = env.run()
        self.assertEqual(code, 0, last)
        self.assertEqual(git(env.repo, "rev-parse", f"loop/{MILESTONE}/u1-1"), env.kept())
        self.assertNotEqual(env.kept(), env.baseline)

    def test_failed_iteration_branch_is_kept_in_controlling_repo(self):
        env = self.env(max_iterations_factor=1, max_iterations_extra=0)
        env.set_oracle("red")
        env.run()
        branch = f"loop/{MILESTONE}/u1-1"
        self.assertEqual(git(env.repo, "rev-parse", branch + "^"), env.baseline)
        self.assertIn("change", git(env.repo, "show", f"{branch}:src/impl.txt"))
        self.assertFalse((env.tmp / "loop-clone").exists(), "the clone is gone, the ref is the evidence")
        self.assertEqual(env.kept(), env.baseline)

    def test_oracle_creating_file_under_protected_dir_stops(self):
        env = self.env()
        env.set_oracle("create")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("protected path changed during oracle: docs/created.txt"), last)
        self.assertEqual(env.kept(), env.baseline)
        self.assertEqual(env.checklist()["units"][0]["status"], "pending")

    def test_worker_and_oracle_env_are_applied(self):
        env = self.env()
        env.write_config(worker_env={"CAIRN_TEST_VAR": "w-value", "CAIRN_TEST_PATH": "../worker-target"},
                         oracle_env={"CAIRN_TEST_VAR": "o-value", "CAIRN_TEST_PATH": "../oracle-target"})
        code, last, _ = env.run()
        self.assertEqual(code, 0, last)
        parent = os.path.dirname(os.path.realpath(env.repo))
        self.assertEqual((env.tmp / "worker_env.txt").read_text(), f"w-value|{parent}/worker-target")
        self.assertEqual((env.tmp / "oracle_env.txt").read_text(), f"o-value|{parent}/oracle-target")
        env.write_config(worker_env={"CAIRN_TEST_VAR": 1})
        code, last, _ = invoke(["check-config", "--config", str(env.config_path)])
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("config: worker_env"), last)

    def test_refuses_to_delete_clone_path_inside_control_root(self):
        env = self.env(loop_clone="inside-clone")
        sentinel = env.repo / "inside-clone" / "keep.txt"
        sentinel.parent.mkdir()
        sentinel.write_text("do not delete\n")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("git: refusing to delete"), last)
        self.assertTrue(sentinel.exists())
        self.assertFalse((env.tmp / "args.json").exists(), "no worker was started")
        runner = loop_runner.Runner(loop_state.load_config(env.config_path), out=lambda text: None)
        for path in (env.repo, env.tmp, env.repo / "src", env.tmp / "elsewhere"):
            with self.subTest(path=str(path)), self.assertRaises(loop_state.Stop):
                runner.git_ops.remove_clone(path)
        self.assertTrue((env.repo / "src/impl.txt").exists())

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
        self.assertFalse((env.tmp / "loop-clone-baseline").exists(), "the clone is deleted")


if __name__ == "__main__":
    unittest.main()
