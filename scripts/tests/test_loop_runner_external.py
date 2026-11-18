"""Tests for the external-worker mode of scripts/loop_runner.py: `prepare`, `judge`, `abandon`.

Each test builds a real temporary repository (the helpers of test_loop_runner.py),
runs `prepare`, plays the worker itself in the prepared clone (the fake worker
script of the existing tests, run by hand) and runs `judge`. No network, no `claude`.
"""
import contextlib
import io
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE))

import loop_runner  # noqa: E402,F401
import test_loop_runner as base  # noqa: E402

MILESTONE = base.MILESTONE
git, unit = base.git, base.unit


def cli(env, command, *extra, stderr=None):
    """Run a subcommand in-process; return (exit code, the last line parsed as JSON, all output)."""
    argv = [command, "--milestone", MILESTONE, "--config", str(env.config_path), *extra]
    sink = io.StringIO() if stderr is None else stderr
    with contextlib.redirect_stderr(sink):
        code, last, out = base.invoke(argv)
    try:
        payload = json.loads(last)
    except ValueError:
        raise AssertionError(f"the last line is not JSON: {last!r}") from None
    return code, payload, out


def play(env, info, mode):
    """The worker, played by the test: one mode of the fake worker script, run in the clone."""
    done = subprocess.run([sys.executable, str(env.tmp / "worker.py"), "prompt", mode],
                          cwd=info["clone"], capture_output=True, text=True)
    assert done.returncode == 0, done.stderr


def state_path(env):
    return env.state / MILESTONE / "run_state.json"


def read_state(env):
    return json.loads(state_path(env).read_text())


class ExternalTests(unittest.TestCase):
    def env(self, **kwargs):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        return base.Env(temp.name, **kwargs)

    def prepared(self, env, *extra):
        code, info, _ = cli(env, "prepare", *extra)
        self.assertEqual((code, info.get("status")), (0, "prepared"), info)
        return info

    def two_units(self, **kwargs):
        return self.env(units=[unit("u1"), unit("u2")], **kwargs)

    # Keep and leave -------------------------------------------------------

    def test_prepare_then_judge_keeps_when_oracle_green(self):
        env = self.two_units()
        info = self.prepared(env)
        self.assertEqual((info["unit"], info["iteration"], info["branch"]), ("u1", 1, "loop/m1/u1-1"))
        self.assertTrue(pathlib.Path(info["clone"]).is_dir())
        prompt = pathlib.Path(info["prompt_file"]).read_text()
        self.assertIn("Prompt $(touch pwned) and `touch pwned` here.\n", prompt)
        self.assertIn('"id": "u1"', prompt)
        self.assertFalse(pathlib.Path(info["prompt_file"]).resolve().is_relative_to(
            pathlib.Path(info["clone"]).resolve()), "the prompt lives outside the clone")
        self.assertIn("pending", read_state(env))
        play(env, info, "add|tests/new_ok.txt")
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"], result["unit"], result["iteration"]), (0, "kept", "u1", 1), result)
        self.assertNotEqual(env.kept(), env.baseline)
        entry = env.checklist()["units"][0]
        self.assertEqual((entry["status"], entry["kept_commit"]), ("done", env.kept()))
        rows = env.results()
        self.assertEqual(len(rows), 1)
        self.assertEqual((rows[0]["unit"], rows[0]["kept"]), ("u1", "yes"))
        self.assertIn("tests/new_ok.txt", git(env.repo, "ls-tree", "-r", "--name-only", env.kept()))
        self.assertFalse(pathlib.Path(info["clone"]).exists(), "the clone is deleted")
        self.assertNotIn("pending", read_state(env))

    def test_prepare_then_judge_leaves_when_oracle_red(self):
        env = self.two_units()
        env.set_oracle("red")
        info = self.prepared(env)
        play(env, info, "commit")
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (0, "left"), result)
        self.assertEqual(env.kept(), env.baseline)
        self.assertTrue(git(env.repo, "branch", "--list", "loop/m1/u1-1"))
        evidence = (env.state / MILESTONE / "evidence" / "u1-1.txt").read_text()
        self.assertIn("FAILED: boom", evidence)
        entry = env.checklist()["units"][0]
        self.assertEqual((entry["status"], entry["iterations"]), ("pending", 1))
        self.assertEqual(env.results()[0]["kept"], "no")
        self.assertFalse(pathlib.Path(info["clone"]).exists())

    def test_judge_stops_when_worker_edits_protected_file(self):
        env = self.two_units()
        info = self.prepared(env)
        play(env, info, "edit|docs/spec.md")
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertTrue(result["reason"].startswith("protected path changed: docs/spec.md"), result)
        self.assertEqual(env.kept(), env.baseline)
        self.assertFalse((env.tmp / "seen.txt").exists(), "the oracle never ran")
        self.assertEqual(env.checklist()["units"][0]["status"], "pending")
        self.assertFalse(pathlib.Path(info["clone"]).exists())

    def test_judge_runs_oracle_with_trusted_copies(self):
        env = self.two_units()
        info = self.prepared(env)
        play(env, info, "commit")
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (0, "kept"), result)
        self.assertEqual((env.tmp / "seen.txt").read_text(), "original test\n")
        tamper = self.two_units()
        tamper.set_oracle("tamper")
        info = self.prepared(tamper)
        play(tamper, info, "commit")
        code, result, _ = cli(tamper, "judge")
        self.assertEqual(code, 3, result)
        self.assertTrue(result["reason"].startswith("protected path changed during oracle: docs/spec.md"), result)
        self.assertEqual(tamper.kept(), tamper.baseline)

    # Refusals -------------------------------------------------------------

    def test_judge_without_prepare_is_refused(self):
        env = self.two_units()
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result), (3, {"status": "stopped", "reason": "no iteration pending"}))
        self.assertEqual(env.results(), [])
        self.assertFalse(state_path(env).exists(), "nothing changed")

    def test_prepare_twice_is_refused(self):
        env = self.two_units()
        info = self.prepared(env)
        before = state_path(env).read_bytes()
        code, result, _ = cli(env, "prepare")
        self.assertEqual((code, result["status"], result["reason"]), (3, "stopped", "iteration pending"))
        self.assertEqual(state_path(env).read_bytes(), before)
        self.assertTrue(pathlib.Path(info["clone"]).is_dir())

    def test_judge_after_deadline_is_a_failed_iteration(self):
        env = self.two_units(milestone_wall_s=1e9)
        info = self.prepared(env)
        play(env, info, "commit")
        state = read_state(env)
        state["pending"]["start_epoch_s"] -= 10_000
        state_path(env).write_text(json.dumps(state))
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (0, "left"), result)
        row = env.results()[0]
        self.assertEqual((row["first_failing_command"], row["first_error_line"], row["kept"]),
                         ("worker", "iteration timeout", "no"))
        self.assertFalse((env.tmp / "seen.txt").exists(), "the oracle never ran")
        self.assertEqual(env.kept(), env.baseline)
        self.assertGreaterEqual(read_state(env)["elapsed_s"], 10_000)

    def stopped_prepare(self, env, expected, *extra):
        code, result, _ = cli(env, "prepare", *extra)
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertTrue(result["reason"].startswith(expected), result)
        self.assertFalse(pathlib.Path(env.tmp / "loop-clone").exists(), "nothing was prepared")
        self.assertNotIn("pending", read_state(env) if state_path(env).exists() else {})

    def test_prepare_refuses_after_iteration_budget(self):
        env = self.env(max_iterations_factor=1, max_iterations_extra=0)
        env.set_oracle("red")
        play(env, self.prepared(env), "commit")
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertTrue(result["reason"].startswith("iteration budget spent"), result)
        self.stopped_prepare(env, "iteration budget spent")

    def test_prepare_refuses_after_same_failure_three_times(self):
        env = self.env(same_failure_iterations=3, max_iterations_factor=10)
        env.set_oracle("red")
        for _ in range(3):
            play(env, self.prepared(env), "commit")
            code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertTrue(result["reason"].startswith("same failure"), result)
        self.assertEqual(len(env.results()), 3)
        self.stopped_prepare(env, "same failure")

    def test_prepare_refuses_after_no_progress(self):
        env = self.env(no_progress_iterations=2, max_iterations_factor=10)
        env.set_oracle("red")
        for _ in range(2):
            play(env, self.prepared(env), "commit")
            code, result, _ = cli(env, "judge")
        self.assertTrue(result["reason"].startswith("no progress"), result)
        self.stopped_prepare(env, "no progress")

    def test_prepare_refuses_after_wall_time(self):
        env = self.env(milestone_wall_s=50)
        state_path(env).write_text(json.dumps({"elapsed_s": 100}))
        self.stopped_prepare(env, "wall time spent")
        # The wall time is the sum of the spans from each prepare to its judge.
        other = self.two_units(milestone_wall_s=50, iteration_timeout_s=100_000)
        info = self.prepared(other)
        play(other, info, "commit")
        state = read_state(other)
        state["pending"]["start_epoch_s"] -= 100
        state_path(other).write_text(json.dumps(state))
        code, result, _ = cli(other, "judge")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertTrue(result["reason"].startswith("wall time spent"), result)
        self.assertGreaterEqual(read_state(other)["elapsed_s"], 100)
        self.stopped_prepare(other, "wall time spent")

    def test_prepare_refuses_when_manifest_hash_differs(self):
        env = self.env(trusted_manifest_sha256="0" * 64)
        self.stopped_prepare(env, "manifest hash differs")
        other = self.env()
        (other.repo / "docs/spec.md").write_text("spec changed\n")
        git(other.repo, "commit", "-q", "-am", "alter the specification")
        other.write_checklist(baseline=git(other.repo, "rev-parse", "HEAD"))
        self.stopped_prepare(other, "trusted baseline differs")

    def test_prepare_refuses_after_a_recorded_stop(self):
        env = self.two_units()
        play(env, self.prepared(env), "edit|docs/spec.md")
        code, result, _ = cli(env, "judge")
        self.assertEqual(code, 3, result)
        self.stopped_prepare(env, "protected path changed: docs/spec.md")
        # Task 2d (I3): --reset-stops clears only the counters; a security stop needs clear-stop.
        self.stopped_prepare(env, "protected path changed: docs/spec.md", "--reset-stops")
        code, result, _ = cli(env, "clear-stop", "--reason", "the spec edit was reviewed")
        self.assertEqual((code, result["status"]), (0, "cleared"), result)
        code, result, _ = cli(env, "prepare")
        self.assertEqual((code, result["status"]), (0, "prepared"), result)

    def test_blocked_file_stops_at_judge(self):
        env = self.two_units()
        info = self.prepared(env)
        play(env, info, "blocked")
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertTrue(result["reason"].startswith("worker blocked"), result)
        self.assertEqual(env.checklist()["units"][0]["status"], "blocked")
        self.assertEqual(env.kept(), env.baseline)
        self.assertFalse(pathlib.Path(info["clone"]).exists())

    def test_missing_branch_is_a_charged_failed_iteration(self):
        env = self.two_units()
        play(env, self.prepared(env), "nobranch")
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (0, "left"), result)
        row = env.results()[0]
        self.assertEqual((row["first_failing_command"], row["kept"]), ("fetch worker branch", "no"))
        self.assertEqual(read_state(env)["iterations"], 1)

    def test_missing_or_non_directory_clone_is_a_charged_failed_iteration(self):
        env = self.two_units()
        info = self.prepared(env)
        subprocess.run(["rm", "-rf", info["clone"]], check=True)
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (0, "left"), result)
        self.assertEqual(env.results()[0]["first_failing_command"], "fetch worker branch")
        info = self.prepared(env)
        subprocess.run(["rm", "-rf", info["clone"]], check=True)
        pathlib.Path(info["clone"]).write_text("not a directory\n")
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (0, "left"), result)
        self.assertEqual(len(env.results()), 2)
        self.assertFalse(pathlib.Path(info["clone"]).exists())
        info = self.prepared(env)
        subprocess.run(["rm", "-rf", info["clone"]], check=True)
        os.symlink(env.repo, info["clone"])
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (0, "left"), result)
        self.assertTrue(env.repo.is_dir() and (env.repo / "src/impl.txt").exists())
        self.assertFalse(os.path.lexists(info["clone"]))

    # The worker's clone ---------------------------------------------------

    def test_worker_git_config_does_not_run_in_judge(self):
        for name, mode in (("filter", lambda e: f"filter|{e.tmp / 'marker_filter'}"),
                           ("hooks", lambda e: "hooks"),
                           ("insteadof", lambda e: f"insteadof|{os.path.realpath(e.repo)}|{e.tmp / 'marker_insteadof'}")):
            with self.subTest(name=name):
                env = self.two_units()
                env.set_oracle("red")
                info = self.prepared(env)
                play(env, info, mode(env))
                code, result, _ = cli(env, "judge")
                self.assertEqual((code, result["status"]), (0, "left"), result)
                self.assertNotIn(env.results()[0]["first_failing_command"], ("no commit", "fetch worker branch"))
                markers = sorted(path.name for path in env.tmp.glob("marker_*"))
                self.assertEqual(markers, [], "a hook, filter or fsmonitor from the worker's clone ran")

    def test_no_git_runs_inside_the_clone_in_judge(self):
        env = self.two_units()
        info = self.prepared(env)
        play(env, info, "commit")
        seen = []

        def recording(args, cwd, timeout_s, extra_env=None):
            seen.append((list(args), str(cwd)))
            return loop_runner.real_run_command(args, cwd, timeout_s, extra_env)

        runner = loop_runner.Runner(loop_runner.ls.load_config(env.config_path), run_command=recording,
                                    out=lambda text: None)
        code, result = runner.external_judge(MILESTONE)
        self.assertEqual(code, 0, result)
        clone = info["clone"]
        self.assertTrue(any(clone in args for args, _ in seen), "the fetch names the clone as a path")
        for args, cwd in seen:
            self.assertNotEqual(os.path.realpath(cwd), os.path.realpath(clone), args)
            if "-C" in args:
                self.assertNotEqual(os.path.realpath(args[args.index("-C") + 1]), os.path.realpath(clone), args)

    # Arguments ------------------------------------------------------------

    def test_judge_has_no_result_arguments(self):
        env = self.two_units()
        self.prepared(env)
        for extra in (["--passed"], ["--result", "pass"], ["--unknown"], ["--passed", "yes"]):
            with self.subTest(extra=extra):
                err = io.StringIO()
                with contextlib.redirect_stderr(err), contextlib.redirect_stdout(io.StringIO()):
                    code = loop_runner.main(["judge", "--milestone", MILESTONE,
                                             "--config", str(env.config_path), *extra])
                self.assertEqual(code, 2)
        self.assertIn("pending", read_state(env), "the refused calls changed nothing")

    # Abandon --------------------------------------------------------------

    def test_abandon_charges_a_failed_iteration(self):
        env = self.two_units()
        info = self.prepared(env)
        code, result, _ = cli(env, "abandon")
        self.assertEqual(code, 0, result)
        self.assertEqual(result["status"], "abandoned")
        row = env.results()[0]
        self.assertEqual((row["first_failing_command"], row["first_error_line"], row["kept"]),
                         ("worker", "abandoned", "no"))
        self.assertFalse(pathlib.Path(info["clone"]).exists())
        self.assertNotIn("pending", read_state(env))
        self.assertEqual(read_state(env)["iterations"], 1)
        self.assertEqual(env.kept(), env.baseline)
        code, result, _ = cli(env, "abandon")
        self.assertEqual((code, result["reason"]), (3, "no iteration pending"))

    # Agreement with run ---------------------------------------------------

    def test_run_and_external_state_agree(self):
        one = self.env(units=[unit("u1"), unit("u2")], max_iterations_factor=0, max_iterations_extra=1)
        code, last, _ = one.run()
        self.assertEqual((code, last.split(":")[0]), (3, "iteration budget spent"), last)
        two = self.env(units=[unit("u1"), unit("u2")], max_iterations_factor=0, max_iterations_extra=1)
        play(two, self.prepared(two), "commit")
        code, result, _ = cli(two, "judge")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertTrue(result["reason"].startswith("iteration budget spent"), result)

        def shape(env):
            checklist = env.checklist()
            checklist["baseline"] = bool(checklist["baseline"])
            for entry in checklist["units"]:
                entry["kept_commit"] = bool(entry["kept_commit"])
            state = read_state(env)
            return (checklist, sorted(env.results()[0]), sorted(state),
                    [env.results()[0][key] for key in ("iteration", "unit", "kept", "first_failing_command")],
                    {key: state[key] for key in ("iterations", "since_progress", "same_count", "last_failure")})

        self.assertEqual(shape(one), shape(two))

    def test_run_refuses_while_an_iteration_is_pending(self):
        env = self.two_units()
        info = self.prepared(env)
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("iteration pending"), last)
        self.assertTrue(pathlib.Path(info["clone"]).is_dir())
        self.assertFalse((env.tmp / "args.json").exists(), "no worker was started")

    # Output ---------------------------------------------------------------

    def test_last_line_is_json_with_status(self):
        env = self.two_units()
        err = io.StringIO()
        code, info, _ = cli(env, "prepare", stderr=err)
        self.assertEqual(code, 0)
        self.assertEqual(sorted(info), sorted(["status", "milestone", "unit", "iteration", "clone", "branch",
                                               "prompt_file", "deadline_epoch_s"]))
        self.assertEqual((info["status"], info["milestone"]), ("prepared", MILESTONE))
        self.assertIn("cost", err.getvalue(), "prepare says the per-iteration cost cap does not apply")
        code, result, _ = cli(env, "prepare")
        self.assertEqual((code, result["status"]), (3, "stopped"))
        play(env, info, "add|tests/new_ok.txt")
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, sorted(result)), (0, ["iteration", "reason", "status", "unit"]))
        self.assertEqual(result["status"], "kept")
        env.set_oracle("red")
        play(env, self.prepared(env), "commit")
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (0, "left"))
        play(env, self.prepared(env), "edit|docs/spec.md")
        code, result, _ = cli(env, "judge")
        self.assertEqual((code, result["status"]), (3, "stopped"))
        code, result, _ = cli(env, "clear-stop", "--reason", "test: the stop is understood")  # Task 2d (I3)
        self.assertEqual(code, 0, result)
        self.prepared(env)
        code, result, _ = cli(env, "abandon")
        self.assertEqual((code, result["status"]), (0, "abandoned"))
        done = self.env(units=[unit("u1")])
        play(done, self.prepared(done), "commit")
        code, result, _ = cli(done, "judge")
        self.assertEqual((code, result["status"]), (0, "complete"), result)
        code, result, _ = cli(done, "prepare")
        self.assertEqual((code, result), (0, {"status": "complete"}))
        bad = self.env(iteration_usd=None)
        code, result, _ = cli(bad, "prepare")
        self.assertEqual((code, result["status"]), (3, "stopped"))
        self.assertTrue(result["reason"].startswith("config:"), result)

    def test_prepare_complete_needs_a_green_oracle(self):
        env = self.env(units=[unit("u1", status="done")])
        env.set_oracle("red")
        code, result, _ = cli(env, "prepare")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)

    # Baseline -------------------------------------------------------------

    def test_baseline_prepare_then_judge(self):
        env = self.two_units()
        env.set_oracle("red:u2")
        code, info, _ = cli(env, "prepare", "--baseline")
        self.assertEqual((code, info["status"]), (0, "prepared"), info)
        prompt = pathlib.Path(info["prompt_file"]).read_text()
        self.assertIn('"id": "u1"', prompt)
        self.assertIn('"id": "u2"', prompt)
        self.assertNotIn("pending", read_state(env) if state_path(env).exists() else {})
        play(env, info, "commit")
        code, result, _ = cli(env, "judge", "--baseline")
        self.assertEqual((code, result["status"]), (0, "complete"), result)
        report = (env.repo / "stages/02_build/output/loop_baseline.md").read_text()
        self.assertIn("units green: 1 of 2", report)
        self.assertFalse(pathlib.Path(info["clone"]).exists())
        code, result, _ = cli(env, "judge", "--baseline")
        self.assertEqual((code, result["reason"]), (3, "no iteration pending"))


if __name__ == "__main__":
    unittest.main()
