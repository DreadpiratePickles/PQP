"""Tests for the Task 2d hardening of scripts/loop_runner.py (the deep review's findings).

Each test builds a real temporary git repository (the controlling checkout) with the
helpers of test_loop_runner.py, but uses its own fake worker and fake oracle, which model
what the real ones do: the oracle prints one `test <name> ... ok` line per name it is given
and exits 101 after a `FAILED` line when the file `src/<name>.txt` does not say `ok`; the
worker writes the files its plan names and commits. No network, no `claude`, no cargo.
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
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
sys.path.insert(0, str(HERE))

import loop_git  # noqa: E402
import loop_runner  # noqa: E402
import loop_state  # noqa: E402
import test_loop_runner as base  # noqa: E402

MILESTONE = base.MILESTONE
REPO_ROOT = base.REPO_ROOT
REAL_LOOP_DIR = base.REAL_LOOP_DIR
git, unit = base.git, base.unit

H_ORACLE = r'''
import os, sys
here = os.path.dirname(os.path.abspath(__file__))
mode_file = os.path.join(here, "h_oracle_mode.txt")
mode = open(mode_file).read().strip() if os.path.exists(mode_file) else "green"
if mode == "tamper":
    os.chmod("docs/spec.md", 0o644)
    open("docs/spec.md", "w").write("tampered\\n")
with open(os.path.join(here, "h_oracle_calls.txt"), "a") as handle:
    handle.write(" ".join(sys.argv[1:]) + "\n")
if sys.argv[1] == "check":
    print("   Compiling corelib v0.0.0 (%s)" % os.getcwd())
    bad = []
    for name in sys.argv[2:]:
        try:
            ok = open(os.path.join("src", name + ".txt")).read().strip() == "ok"
        except OSError:
            ok = False
        if ok:
            print("test %s ... ok" % name)
        else:
            print("test %s ... FAILED" % name)
            bad.append(name)
    if bad:
        print("thread '%s' panicked at %s/src/%s.txt:1:1:" % (bad[0], os.getcwd(), bad[0]))
        print("assertion `left == right` failed")
        print("test result: FAILED. 0 passed; %d failed" % len(bad))
        sys.exit(101)
    sys.exit(0)
if mode == "red-regression":
    print("regression red")
    sys.exit(1)
'''

H_WORKER = r'''
import json, os, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))
prompt, mode = sys.argv[1], sys.argv[2]
plan = json.load(open(os.path.join(here, "h_plan.json")))
unit_id = None
for line in prompt.splitlines():
    if line.strip().startswith('"id":'):
        unit_id = line.split(":")[1].strip().strip('",')
        break
steps = plan.get(unit_id, plan.get("*", {}))
for path, text in steps.get("files", {}).items():
    if os.path.dirname(path):
        os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as handle:
        handle.write(text)
def run(*args):
    subprocess.run(["git", *args], check=True, capture_output=True)
if steps.get("files"):
    run("add", "-A")
    run("-c", "user.name=W", "-c", "user.email=w@example.invalid", "commit", "-q", "-m", "worker")
'''


def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


class HEnv(base.Env):
    """The Env of test_loop_runner.py with the hardened configuration and the h_* fake tools."""

    def __init__(self, tmp, units=None, plan=None, **changes):
        super().__init__(tmp, units=units)
        (self.tmp / "h_oracle.py").write_text(H_ORACLE)
        (self.tmp / "h_worker.py").write_text(H_WORKER)
        self.plan(plan or {})
        self.h_changes = dict(changes)
        self.configure()

    def plan(self, plan):
        (self.tmp / "h_plan.json").write_text(json.dumps(plan))

    def configure(self, **changes):
        self.h_changes.update(changes)
        py, oracle = sys.executable, str(self.tmp / "h_oracle.py")
        settings = dict(
            hardened=True, scratch_root=str(self.tmp / "scratch"),
            worker_command=[py, str(self.tmp / "h_worker.py"), "{prompt}", "auto"],
            oracle_commands=[[py, oracle, "check", "{unit_test}"]],
            regression_commands=[[py, oracle, "regression"]],
            unit_test_ran_pattern="^test {unit_test} \\.\\.\\. ok$",
            test_globs=["tests/**", "scripts/tests/**"],
            mutable_globs=["src/**", "crates/*/src/**"], new_test_globs=["crates/*/tests/*.rs"],
            protected_extra_globs=[],
        )
        settings.update(self.h_changes)
        self.write_config(**settings)

    def oracle_calls(self):
        path = self.tmp / "h_oracle_calls.txt"
        return path.read_text().splitlines() if path.exists() else []


def good(name):
    return {f"src/{name}.txt": "ok\n"}


class HardeningCase(unittest.TestCase):
    def henv(self, **kwargs):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        return HEnv(temp.name, **kwargs)


class DoneUnitsRegressionTests(HardeningCase):
    """C1: the runner re-runs every done unit of the milestone by name."""

    def test_unit_that_breaks_a_done_unit_is_left(self):
        env = self.henv(units=[unit("u1"), unit("u2", deps=["u1"])], plan={
            "u1": {"files": good("test_u1")},
            "u2": {"files": {**good("test_u2"), "src/test_u1.txt": "broken\n"}}},
            max_iterations_factor=1, max_iterations_extra=0)
        code, last, _ = env.run()
        self.assertEqual(code, 3, last)
        units = {u["id"]: u for u in env.checklist()["units"]}
        self.assertEqual((units["u1"]["status"], units["u2"]["status"]), ("done", "pending"))
        rows = env.results()
        self.assertEqual([(r["unit"], r["kept"]) for r in rows], [("u1", "yes"), ("u2", "no")])
        self.assertEqual(env.kept(), units["u1"]["kept_commit"], "u2's commit was left as evidence")
        self.assertIn("test_u1 test_u2", " ".join(env.oracle_calls()), "one call with both names")

    def test_done_unit_that_did_not_run_by_name_fails(self):
        env = self.henv(units=[unit("u1"), unit("u2", deps=["u1"])], plan={
            "u1": {"files": good("test_u1")}, "u2": {"files": good("test_u2")}},
            max_iterations_factor=1, max_iterations_extra=0)
        # An oracle that prints only the last name it is given: u1's test "did not run".
        (env.tmp / "h_oracle.py").write_text(H_ORACLE.replace(
            "for name in sys.argv[2:]:", "for name in sys.argv[2:][-1:]:"))
        code, last, _ = env.run()
        self.assertEqual(code, 3, last)
        row = env.results()[-1]
        self.assertEqual((row["unit"], row["kept"], row["first_failing_command"]),
                         ("u2", "no", "unit test did not run"))

    def test_final_oracle_reruns_done_units_on_kept(self):
        env = self.henv(units=[unit("u1", status="done")])
        (env.repo / "src").mkdir(exist_ok=True)
        (env.repo / "src/test_u1.txt").write_text("broken\n")
        git(env.repo, "add", "src")
        git(env.repo, "commit", "-q", "-m", "a kept commit that is broken")
        env.write_checklist(baseline=git(env.repo, "rev-parse", "HEAD"))
        code, last, _ = env.run()
        self.assertEqual(code, 3, "a kept commit that is broken fails the final oracle")
        self.assertTrue(last.startswith("oracle red on kept"), last)
        (env.repo / "src/test_u1.txt").write_text("ok\n")
        git(env.repo, "commit", "-q", "-am", "repaired")
        env.write_checklist(baseline=git(env.repo, "rev-parse", "HEAD"))
        git(env.repo, "update-ref", "-d", f"refs/heads/loop/{MILESTONE}/kept")
        (env.state / MILESTONE / "run_state.json").unlink(missing_ok=True)
        code, last, _ = env.run()
        self.assertEqual((code, last), (0, "checklist empty"))


class SourceCheckTests(HardeningCase):
    """I1: std through `extern crate std`, inner crate attributes, the crate roots, the ran pattern."""

    def worker_commit(self, plan_files, **changes):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": {**good("test_u1"), **plan_files}}},
                        max_iterations_factor=1, max_iterations_extra=0, **changes)
        code, last, _ = env.run()
        return env, code, last

    def assert_source_check(self, env, code, last, needle):
        self.assertEqual(code, 3, last)
        row = env.results()[0]
        self.assertEqual((row["first_failing_command"], row["kept"]), ("source-check", "no"), row)
        self.assertIn(needle, row["first_error_line"])
        self.assertEqual(env.kept(), env.baseline)
        self.assertFalse(env.oracle_calls(), "the oracle never ran")
        self.assertTrue(last.startswith("iteration budget spent"), "not a security stop: " + last)

    def test_extern_crate_std_in_any_spelling_is_refused(self):
        spellings = ["extern crate std;", "#[cfg(not(target_os = \"none\"))]\nextern crate std;",
                     "extern   crate\n  std as s;", "#[cfg_attr(test, allow(unused))] extern crate std;",
                     "extern /* c */ crate std;"]
        for text in spellings:
            with self.subTest(text=text):
                env, code, last = self.worker_commit({"crates/cairn-core/src/more.rs": "fn a() {}\n" + text + "\n"})
                self.assert_source_check(env, code, last, "crates/cairn-core/src/more.rs:")

    def test_inner_attribute_anywhere_in_a_changed_file_is_refused(self):
        env, code, last = self.worker_commit({"crates/cairn-core/src/m.rs": "#![allow(dead_code)]\nfn a() {}\n"})
        self.assert_source_check(env, code, last, "crates/cairn-core/src/m.rs:1")
        env, code, last = self.worker_commit({"src/notes.txt": "x\n#![forbid(unsafe_code)]\n"})
        self.assert_source_check(env, code, last, "src/notes.txt:2")

    def test_new_test_file_may_not_exit_or_link_libc(self):
        for text in ("fn t() { std::process::exit(0); }", "use std::process;\nfn t() { process::exit(0) }",
                     "fn t() { process::abort() }", "extern \"C\" { fn x(); }\nuse libc::c_int;"):
            with self.subTest(text=text):
                env, code, last = self.worker_commit({"crates/cairn-core/tests/new_t.rs": text + "\n"})
                self.assert_source_check(env, code, last, "crates/cairn-core/tests/new_t.rs")

    def test_clean_source_is_kept(self):
        env, code, last = self.worker_commit({"crates/cairn-core/src/ok.rs": "pub fn a() -> u8 { 1 }\n",
                                              "crates/cairn-core/tests/new_ok.rs": "#[test]\nfn t() { assert_eq!(1, 1); }\n"})
        self.assertEqual((code, last), (0, "checklist empty"))

    def test_crate_roots_are_protected_and_win_over_a_mutable_glob(self):
        real = json.loads((REAL_LOOP_DIR / "config.json").read_text())
        self.assertIn("crates/cairn-core/src/lib.rs", real["protected_extra_globs"])
        self.assertIn("crates/cairn-store/src/lib.rs", real["protected_extra_globs"])
        for root in ("crates/cairn-core/src/lib.rs", "crates/cairn-store/src/lib.rs"):
            with self.subTest(root=root):
                temp = tempfile.TemporaryDirectory()
                self.addCleanup(temp.cleanup)
                env = HEnv(temp.name, units=[unit("u1")], plan={"u1": {"files": {root: "// worker's root\n"}}},
                           max_iterations_factor=1, max_iterations_extra=0,
                           mutable_globs=real["mutable_globs"], protected_extra_globs=real["protected_extra_globs"])
                (env.repo / root).parent.mkdir(parents=True)
                (env.repo / root).write_text("#![no_std]\n#![forbid(unsafe_code)]\n")
                git(env.repo, "add", "crates")
                git(env.repo, "commit", "-q", "-m", "skeleton")
                env.write_checklist(baseline=git(env.repo, "rev-parse", "HEAD"))
                self.assertTrue(loop_state.matches_any(root, real["mutable_globs"]), "a mutable glob also matches")
                code, last, _ = env.run()
                self.assertEqual(code, 3)
                self.assertTrue(last.startswith(f"protected path changed: {root}"), last)

    def test_committed_config_pattern_is_anchored_and_matches_by_line(self):
        pattern = json.loads((REAL_LOOP_DIR / "config.json").read_text())["unit_test_ran_pattern"]
        self.assertEqual(pattern, "^test {unit_test} \\.\\.\\. ok$")
        self.assertTrue(loop_state.ran_by_name(pattern, "t_a", "running 1 test\ntest t_a ... ok\n"))
        for output in ("test m::t_a ... ok\n", "test t_a ... ok (3 ms)\n", "x test t_a ... ok\n", "test t_a ... FAILED\n"):
            self.assertFalse(loop_state.ran_by_name(pattern, "t_a", output), output)

    def test_runner_and_done_script_share_one_ran_definition(self):
        import conformance_done
        self.assertIs(conformance_done.loop_state.ran_by_name, loop_state.ran_by_name)


def main_cli(env, command, *extra):
    """Run a subcommand in-process; (exit code, last line, all stdout)."""
    err = io.StringIO()
    with contextlib.redirect_stderr(err):
        return base.invoke([command, "--milestone", MILESTONE, "--config", str(env.config_path), *extra])


def cli_json(env, command, *extra):
    code, last, out = main_cli(env, command, *extra)
    return code, json.loads(last), out


def play_h(env, info, mode="auto"):
    done = subprocess.run([sys.executable, str(env.tmp / "h_worker.py"), pathlib.Path(info["prompt_file"]).read_text(),
                           mode], cwd=info["clone"], capture_output=True, text=True)
    assert done.returncode == 0, done.stderr


def read_state(env):
    return json.loads((env.state / MILESTONE / "run_state.json").read_text())


class SameFailureTests(HardeningCase):
    """I2: the first error line of a cargo-like failure is the assertion, with the tree path normalised."""

    def test_same_failure_with_a_varying_scratch_path_stops_after_three(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": {"src/test_u1.txt": "wrong\n"}}},
                        same_failure_iterations=3, max_iterations_factor=10)
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("same failure"), last)
        rows = env.results()
        self.assertEqual(len(rows), 3)
        lines = {row["first_error_line"] for row in rows}
        self.assertEqual(len(lines), 1, lines)
        self.assertNotIn("cairn-oracle", lines.pop())
        for number in (1, 2, 3):
            evidence = (env.state / MILESTONE / "evidence" / f"u1-{number}.txt").read_text()
            self.assertNotIn("cairn-oracle", evidence, "the evidence does not tell the next worker where the oracle runs")
            self.assertNotIn(str(env.tmp / "scratch"), evidence)
            self.assertIn("<tree>", evidence)

    def test_first_error_line_rule(self):
        out = "   Compiling x v0.0.0 (/s/tree/core)\nwarning: unused\nerror[E0432]: unresolved import\nerror: aborting\n"
        self.assertEqual(loop_state.error_line(out, []), "error[E0432]: unresolved import")
        out = "   Compiling x\nrunning 1 test\ntest a ... FAILED\n\nthread 'a' panicked at /s/tree/a.rs:1:1:\n"
        self.assertEqual(loop_state.error_line(out, []), "test a ... FAILED")
        self.assertEqual(loop_state.error_line("\n  plain first\nsecond\n", []), "plain first")
        self.assertEqual(loop_state.error_line("", []), "(no output)")
        self.assertEqual(loop_state.error_line("thread 't' panicked at /a/b/tree/x.rs:1:2:\n", ["/a/b/tree"]),
                         "thread 't' panicked at <tree>/x.rs:1:2:")


class StickySecurityStopTests(HardeningCase):
    """I3: a security stop survives `run`, `prepare`, `judge` and --reset-stops until `clear-stop`."""

    def stopped_env(self):
        env = self.henv(units=[unit("u1"), unit("u2")], plan={"*": {"files": good("test_u1")},
                        "u1": {"files": {"docs/spec.md": "evil\n"}}})
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("protected path changed: docs/spec.md"), last)
        self.assertEqual(read_state(env)["stop"], last)
        return env

    def test_run_refuses_after_a_security_stop_even_with_reset_stops(self):
        env = self.stopped_env()
        before = len(env.results())
        for extra in ([], ["--reset-stops"]):
            code, last, _ = env.run(*extra)
            self.assertEqual(code, 3)
            self.assertTrue(last.startswith("protected path changed: docs/spec.md"), last)
        self.assertEqual(len(env.results()), before, "no worker ran")
        self.assertEqual(env.kept(), env.baseline)

    def test_prepare_and_judge_refuse_and_reset_stops_clears_only_counters(self):
        env = self.stopped_env()
        for extra in ([], ["--reset-stops"]):
            code, result, _ = cli_json(env, "prepare", *extra)
            self.assertEqual((code, result["status"]), (3, "stopped"))
            self.assertTrue(result["reason"].startswith("protected path changed"), result)
        state = read_state(env)
        self.assertEqual((state["since_progress"], state["same_count"], state["last_failure"]), (0, 0, None))
        code, result, _ = cli_json(env, "judge")
        self.assertEqual((code, result["status"]), (3, "stopped"))
        self.assertTrue(result["reason"].startswith("protected path changed"), result)

    def test_clear_stop_needs_a_reason_and_records_it(self):
        env = self.stopped_env()
        for extra in ([], ["--reason", ""], ["--reason", "   "]):
            code, result, _ = cli_json(env, "clear-stop", *extra)
            self.assertEqual(code, 2 if not extra else 3, (extra, result))
            self.assertIn("stop", read_state(env))
        code, result, _ = cli_json(env, "clear-stop", "--reason", "reviewed the spec edit; it was the worker's mistake")
        self.assertEqual((code, result["status"]), (0, "cleared"), result)
        self.assertNotIn("stop", read_state(env))
        row = env.results()[-1]
        self.assertEqual(row["first_failing_command"], "clear-stop")
        self.assertIn("reviewed the spec edit", row["first_error_line"])
        self.assertRegex(row["first_error_line"], r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d")
        code, result, _ = cli_json(env, "clear-stop", "--reason", "again")
        self.assertEqual(code, 3, "nothing left to clear")
        env.plan({"u1": {"files": good("test_u1")}, "u2": {"files": good("test_u2")}})
        code, last, _ = env.run()
        self.assertEqual(code, 0, last)

    def test_tamper_and_oracle_tamper_stops_are_sticky_in_run_mode(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        (env.tmp / "h_oracle_mode.txt").write_text("tamper")
        code, last, _ = env.run()
        self.assertTrue(last.startswith("protected path changed during oracle"), last)
        self.assertEqual(read_state(env)["stop"], last)
        calls = len(env.oracle_calls())
        code, again, _ = env.run()
        self.assertEqual((code, again), (3, last))
        self.assertEqual(len(env.oracle_calls()), calls)

    def test_kept_moved_is_sticky(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": {"src/test_u1.txt": "wrong\n"}}},
                        max_iterations_factor=1, max_iterations_extra=0)
        env.run()
        git(env.repo, "commit", "-q", "--allow-empty", "-m", "someone else")
        git(env.repo, "update-ref", f"refs/heads/loop/{MILESTONE}/kept", git(env.repo, "rev-parse", "HEAD"))
        env.configure(max_iterations_factor=3)
        code, last, _ = env.run()
        self.assertTrue(last.startswith("kept moved"), last)
        self.assertTrue(read_state(env)["stop"].startswith("kept moved"))


if __name__ == "__main__":
    unittest.main()
