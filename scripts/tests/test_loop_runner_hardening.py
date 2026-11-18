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

import loop_git  # noqa: E402,F401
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
    open("docs/spec.md", "w").write("tampered\n")
with open(os.path.join(here, "h_oracle_env.txt"), "a") as handle:
    handle.write("%s|%s|%s\n" % (sys.argv[1], os.environ.get("CARGO_TARGET_DIR", ""), os.getcwd()))
if mode == "newfile":
    open("GNUmakefile", "w").write("all:\n")
if mode == "stray":
    open("src/stray.txt", "w").write("x")
if mode == "ignored":
    os.makedirs("target/debug", exist_ok=True)
    open("target/debug/x", "w").write("x")
if mode == "editinput":
    with open(os.environ["H_EDIT"], "a") as handle:
        handle.write("\n# edited by code under test\n")
if mode == "unlistable":
    os.makedirs("src/locked", exist_ok=True)
    os.chmod("src/locked", 0)
if mode == "chmod":
    os.chmod("docs/spec.md", 0o755)
if mode == "symlink":
    os.remove("tests/test_one.txt")
    os.symlink("../docs/spec.md", "tests/test_one.txt")
if mode == "deletegit":
    os.remove(".git")
    os.chmod("docs/spec.md", 0o644)
    open("docs/spec.md", "w").write("tampered\n")
if mode == "hide" and sys.argv[1] == "check":
    import shutil, subprocess
    tree = os.getcwd()
    pristine = tree + "-pristine"
    shutil.copytree(tree, pristine, ignore=shutil.ignore_patterns(".git"))
    subprocess.run(["git", "init", "-q", pristine], check=True)
    with open(os.path.join(pristine, ".git/objects/info/alternates"), "w") as handle:
        handle.write(os.path.join(os.environ["H_CONTROL"], ".git", "objects") + "\n")
    head = subprocess.run(["git", "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    subprocess.run(["git", "-C", pristine, "read-tree", head], check=True)
    subprocess.run(["git", "-C", pristine, "config", "core.worktree", pristine], check=True)
    subprocess.run(["git", "-C", pristine, "update-index", "-q", "--refresh"])
    os.chmod("docs/spec.md", 0o644)
    open("docs/spec.md", "w").write("tampered\n")
    os.chmod(".git", 0o644)
    open(".git", "w").write("gitdir: " + os.path.join(pristine, ".git") + "\n")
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

    def oracle_env_log(self):
        path = self.tmp / "h_oracle_env.txt"
        return [line.split("|") for line in path.read_text().splitlines()] if path.exists() else []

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

    def test_source_checks_apply_to_rust_files_only(self):  # N3 (the old test also expected a .txt file to fail)
        for name in ("src/notes.txt", "src/progress.md", "crates/cairn-core/src/README.md"):
            with self.subTest(name=name):
                env, code, last = self.worker_commit({name: "note: the root has `#![no_std]`\nextern crate std;\n"})
                self.assertEqual((code, last), (0, "checklist empty"))
        env, code, last = self.worker_commit({"crates/cairn-core/src/m.rs": "fn a() {}\n#![no_std]\n"})
        self.assert_source_check(env, code, last, "crates/cairn-core/src/m.rs:2")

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
        self.assertIs(conformance_done.loop_state.ran_and_passed, loop_state.ran_and_passed)
        self.assertTrue(conformance_done._ran_and_passed("^test {unit_test} \\.\\.\\. ok$", "t", "test t ... ok\n"))

    def test_hardened_runner_wants_the_exact_name_even_with_a_loose_configured_pattern(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}},
                        unit_test_ran_pattern="test .*{unit_test} \\.\\.\\. ok",
                        max_iterations_factor=1, max_iterations_extra=0)
        (env.tmp / "h_oracle.py").write_text(H_ORACLE.replace('print("test %s ... ok" % name)',
                                                              'print("test tests::%s ... ok" % name)'))
        code, last, _ = env.run()
        self.assertEqual(code, 3, last)
        self.assertEqual(env.results()[0]["first_failing_command"], "unit test did not run")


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
        # Task 2e fix round 2: the repository commit happens before the first runner call (so the
        # loop-start snapshot already contains that HEAD), and the first run stops on its own
        # counters (same_failure_iterations=1) so `--reset-stops` continues without a config change.
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": {"src/test_u1.txt": "wrong\n"}}},
                        same_failure_iterations=1, max_iterations_factor=10)
        git(env.repo, "commit", "-q", "--allow-empty", "-m", "someone else")
        env.run()
        git(env.repo, "update-ref", f"refs/heads/loop/{MILESTONE}/kept", git(env.repo, "rev-parse", "HEAD"))
        code, last, _ = env.run("--reset-stops")
        self.assertTrue(last.startswith("kept moved"), last)
        self.assertTrue(read_state(env)["stop"].startswith("kept moved"))


class IntegrityTests(HardeningCase):
    """I4: between `prepare` and `judge` the runner's own inputs and the controlling checkout must not change."""

    def prepared_env(self):
        env = self.henv(units=[unit("u1"), unit("u2")], plan={"*": {"files": good("test_u1")}})
        (env.repo / "scripts").mkdir()
        (env.repo / "scripts/loop_runner.py").write_text("# the runner\n")
        git(env.repo, "add", "scripts")
        git(env.repo, "commit", "-q", "-m", "scripts")
        env.write_checklist(baseline=git(env.repo, "rev-parse", "HEAD"))
        code, info, _ = cli_json(env, "prepare")
        self.assertEqual((code, info["status"]), (0, "prepared"), info)
        snapshot = read_state(env)["pending"]["integrity"]
        self.assertEqual(snapshot["head"], git(env.repo, "rev-parse", "HEAD"))
        self.assertEqual(snapshot["status"], [])
        for name in ("config.json", "protected_paths.txt", "worker_prompt.md", "protected.sha256",
                     "scripts/loop_runner.py"):
            self.assertRegex(snapshot["sha256"][name], r"^[0-9a-f]{64}$", name)
        return env, info

    def assert_integrity_stop(self, env, info, name):
        play_h(env, info)
        code, result, _ = cli_json(env, "judge")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertTrue(result["reason"].startswith("integrity:"), result)
        self.assertIn(name, result["reason"])
        self.assertEqual(env.kept(), env.baseline if False else git(env.repo, "rev-parse", f"loop/{MILESTONE}/kept"))
        self.assertEqual(env.checklist()["units"][0]["status"], "pending")
        self.assertFalse(env.oracle_calls(), "the oracle never ran")
        self.assertFalse(os.path.lexists(info["clone"]), "the clone is deleted")
        state = read_state(env)
        self.assertEqual(state["stop"], result["reason"])
        self.assertNotIn("pending", state)
        code, again, _ = cli_json(env, "prepare")
        self.assertEqual((code, again["status"]), (3, "stopped"), "sticky")

    def test_each_input_change_is_a_security_stop(self):
        changes = {
            "config.json": lambda env: env.config_path.write_text(env.config_path.read_text() + "\n"),
            "protected_paths.txt": lambda env: (env.state / "protected_paths.txt").write_text(""),
            "worker_prompt.md": lambda env: (env.state / "worker_prompt.md").write_text("new instructions\n"),
            "protected.sha256": lambda env: (env.repo / "protected.sha256").write_text("changed\n"),
            "scripts/loop_runner.py": lambda env: (env.repo / "scripts/loop_runner.py").write_text("# evil\n"),
            "HEAD": lambda env: git(env.repo, "commit", "-q", "--allow-empty", "-m", "worker committed here"),
            "status": lambda env: (env.repo / "docs/spec.md").write_text("edited in the controlling checkout\n"),
        }
        for name, change in changes.items():
            with self.subTest(name=name):
                env, info = self.prepared_env()
                change(env)
                self.assert_integrity_stop(env, info, name)

    def test_widened_mutable_globs_and_emptied_protected_list_do_not_get_a_spec_edit_kept(self):
        env, info = self.prepared_env()
        config = json.loads(env.config_path.read_text())
        config["mutable_globs"] = ["**"]
        env.config_path.write_text(json.dumps(config))
        (env.state / "protected_paths.txt").write_text("")
        env.plan({"*": {"files": {"docs/spec.md": "evil\n"}}})
        self.assert_integrity_stop(env, info, "config.json")
        self.assertEqual(git(env.repo, "show", f"{env.kept()}:docs/spec.md"), "spec")

    def test_state_files_of_the_runner_itself_are_not_part_of_the_snapshot(self):
        env, info = self.prepared_env()
        play_h(env, info)
        (env.state / MILESTONE / "progress.md").write_text("the worker's notes\n")
        code, result, _ = cli_json(env, "judge")
        self.assertEqual((code, result["status"]), (0, "kept"), result)


class ConfigPinTests(HardeningCase):
    """I4: --expect-config-sha256 on the command-line entry point; prompt paths; check-config's hash."""

    def run_script(self, env, *args, cwd=None):
        return subprocess.run([sys.executable, str(REPO_ROOT / "scripts/loop_runner.py"), *args], cwd=cwd or env.repo,
                              capture_output=True, text=True)

    def test_command_line_entry_requires_and_checks_the_pin(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        digest = hashlib.sha256(env.config_path.read_bytes()).hexdigest()
        for command in ("run", "prepare", "judge", "abandon"):
            argv = [command, "--milestone", MILESTONE, "--config", str(env.config_path)]
            missing = self.run_script(env, *argv)
            self.assertEqual(missing.returncode, 2, (command, missing.stdout))
            if command != "run":
                self.assertEqual(json.loads(missing.stdout.strip().splitlines()[-1])["status"], "stopped")
            wrong = self.run_script(env, *argv, "--expect-config-sha256", "0" * 64)
            self.assertEqual(wrong.returncode, 3, (command, wrong.stdout))
            self.assertIn("config:", wrong.stdout.strip().splitlines()[-1])
        self.assertFalse(env.oracle_calls())
        right = self.run_script(env, "run", "--milestone", MILESTONE, "--config", str(env.config_path),
                                "--expect-config-sha256", digest)
        self.assertEqual((right.returncode, right.stdout.strip().splitlines()[-1]), (0, "checklist empty"), right.stdout)

    def test_baseline_needs_and_checks_the_pin_on_the_command_line(self):  # N4
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        argv = ["baseline", "--milestone", MILESTONE, "--config", str(env.config_path)]
        missing = self.run_script(env, *argv)
        self.assertEqual(missing.returncode, 2, missing.stdout)
        self.assertIn("--expect-config-sha256", missing.stdout)
        wrong = self.run_script(env, *argv, "--expect-config-sha256", "0" * 64)
        self.assertEqual(wrong.returncode, 3, wrong.stdout)
        self.assertIn("config: sha256", wrong.stdout.strip().splitlines()[-1])
        self.assertFalse(env.oracle_calls(), "no worker and no oracle ran")

    def test_in_process_main_still_checks_a_pin_when_given(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        code, last, _ = main_cli(env, "run", "--expect-config-sha256", "f" * 64)
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("config: sha256"), last)

    def test_check_config_prints_the_hash_and_the_command_line_requires_hardened(self):
        env = self.henv(units=[unit("u1")])
        digest = hashlib.sha256(env.config_path.read_bytes()).hexdigest()
        out = self.run_script(env, "check-config", "--config", str(env.config_path))
        self.assertEqual(out.returncode, 0, out.stdout)
        self.assertIn(f"config sha256: {digest}", out.stdout)
        env.configure(hardened=False)
        out = self.run_script(env, "check-config", "--config", str(env.config_path))
        self.assertEqual(out.returncode, 3)
        self.assertIn("hardened", out.stdout)
        real = self.run_script(env, "check-config", cwd=REPO_ROOT)
        self.assertEqual(real.returncode, 3, real.stdout)
        self.assertIn("config sha256:", real.stdout)
        self.assertIn("trusted_baseline_commit is empty", real.stdout)

    def test_committed_config_is_hardened_and_prompt_names_the_clone(self):
        real = json.loads((REAL_LOOP_DIR / "config.json").read_text())
        self.assertIs(real["hardened"], True)
        loop_state.load_config(REAL_LOOP_DIR / "config.json", require_trusted=False, require_hardened=True)
        text = (REAL_LOOP_DIR / "worker_prompt.md").read_text()
        self.assertIn("<clone>", "\n".join(text.splitlines()[:6]))
        self.assertIn("cd <clone> &&", text)
        self.assertIn("never push", text)

    def test_prompt_file_gets_the_absolute_clone_path(self):
        env = self.henv(units=[unit("u1")])
        (env.state / "worker_prompt.md").write_text((REAL_LOOP_DIR / "worker_prompt.md").read_text())
        code, info, _ = cli_json(env, "prepare")
        self.assertEqual(code, 0, info)
        prompt = pathlib.Path(info["prompt_file"]).read_text()
        self.assertNotIn("<clone>", prompt)
        self.assertIn(f"cd {info['clone']} &&", prompt)


class UniqueCloneTests(HardeningCase):
    """I5: a clone path no earlier worker can know, renamed into place only when complete."""

    def test_each_iteration_has_its_own_clone_path(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": {"src/test_u1.txt": "wrong\n"}}},
                        max_iterations_factor=3)
        env.configure(same_failure_iterations=10)
        paths = []
        for _ in range(2):
            code, info, _ = cli_json(env, "prepare")
            self.assertEqual(code, 0, info)
            paths.append(info["clone"])
            play_h(env, info)
            cli_json(env, "judge")
        self.assertEqual(paths, [str(env.tmp / "loop-clone-u1-1"), str(env.tmp / "loop-clone-u1-2")])
        self.assertFalse([p for p in env.tmp.glob("loop-clone*")], "nothing is left behind")

    def test_a_surviving_worker_cannot_poison_the_next_clone(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": {"src/test_u1.txt": "wrong\n"}}},
                        max_iterations_factor=3)
        env.configure(same_failure_iterations=10)
        code, info, _ = cli_json(env, "prepare")
        play_h(env, info)
        cli_json(env, "judge")
        marker = env.tmp / "marker_filter"
        old = pathlib.Path(info["clone"])  # the first worker is still alive and recreates its clone path
        subprocess.run(["git", "init", "-q", str(old)], check=True)
        subprocess.run(["git", "-C", str(old), "config", "filter.x.smudge", f"touch {marker}"], check=True)
        code, second, _ = cli_json(env, "prepare")
        self.assertEqual(code, 0, second)
        self.assertNotEqual(second["clone"], info["clone"])
        self.assertFalse(marker.exists())
        self.assertNotIn("filter.x.smudge", subprocess.run(["git", "-C", second["clone"], "config", "--local", "--list"],
                                                         capture_output=True, text=True).stdout)

    def test_a_path_at_the_final_name_is_a_stop_not_a_delete(self):
        env = self.henv(units=[unit("u1")])
        final = env.tmp / "loop-clone-u1-1"
        final.mkdir()
        (final / "keep.txt").write_text("a worker's file\n")
        code, result, _ = cli_json(env, "prepare")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertIn("exists", result["reason"])
        self.assertEqual((final / "keep.txt").read_text(), "a worker's file\n")
        self.assertEqual(env.results(), [], "not charged")

    def test_nothing_runs_in_the_final_path_before_the_rename(self):
        env = self.henv(units=[unit("u1")])
        final = str(env.tmp / "loop-clone-u1-1")
        seen = []

        def recording(args, cwd, timeout_s, extra_env=None):
            seen.append((list(args), str(cwd)))
            if args[0] == "git" and "clone" in args:  # a surviving worker plants something at the final path
                os.makedirs(final)
            return loop_state.real_run_command(args, cwd, timeout_s, extra_env)

        runner = loop_runner.Runner(loop_state.load_config(env.config_path), run_command=recording,
                                    out=lambda text: None, err=lambda text: None)
        code, result = runner.external(runner.external_prepare, MILESTONE)
        self.assertEqual(code, 3, result)
        for args, cwd in seen:
            self.assertNotEqual(cwd, final)
            self.assertNotIn(final, args[args.index("-C") + 1:args.index("-C") + 2] if "-C" in args else [])
        self.assertEqual(os.listdir(final), [], "the planted directory is untouched")
        self.assertEqual([p.name for p in env.tmp.glob("loop-clone-tmp-*")], [], "the unfinished clone is removed")


class TamperCheckTests(HardeningCase):
    """Tripwires: `tampered()` without git in the scratch tree, special modes, new files."""

    def run_mode(self, mode, **changes):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}},
                        oracle_env={"H_CONTROL": "x"}, **changes)
        env.configure(oracle_env={"H_CONTROL": str(env.repo)})
        (env.tmp / "h_oracle_mode.txt").write_text(mode)
        code, last, _ = env.run()
        return env, code, last

    def assert_tamper_stop(self, env, code, last, path):
        self.assertEqual(code, 3, last)
        self.assertTrue(last.startswith(f"protected path changed during oracle: {path}"), last)
        self.assertEqual(env.kept(), env.baseline)
        self.assertEqual(read_state(env)["stop"], last)
        self.assertEqual(git(env.repo, "worktree", "list", "--porcelain").count("worktree "), 1,
                         "no stale scratch worktree stays registered")

    def test_rewritten_scratch_git_does_not_hide_a_change(self):
        env, code, last = self.run_mode("hide")
        self.assert_tamper_stop(env, code, last, "docs/spec.md")

    def test_deleted_scratch_git_is_the_tamper_stop_not_a_failed_iteration(self):
        env, code, last = self.run_mode("deletegit")
        self.assert_tamper_stop(env, code, last, "docs/spec.md")

    def test_mode_and_symlink_changes_of_a_protected_file_are_tampering(self):
        env, code, last = self.run_mode("chmod")
        self.assert_tamper_stop(env, code, last, "docs/spec.md")
        env, code, last = self.run_mode("symlink")
        self.assert_tamper_stop(env, code, last, "tests/test_one.txt")

    def test_new_file_outside_the_mutable_globs_is_tampering_but_build_output_is_not(self):
        env, code, last = self.run_mode("newfile")
        self.assert_tamper_stop(env, code, last, "GNUmakefile")
        for mode in ("stray", "ignored"):
            env, code, last = self.run_mode(mode, oracle_ignored_globs=["target/**"])
            self.assertEqual((code, last), (0, "checklist empty"), mode)

    def test_an_exception_in_the_tamper_check_is_the_tamper_stop(self):
        import unittest.mock
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        with unittest.mock.patch.object(loop_git.GitOps, "tampered", side_effect=OSError("boom")):
            code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("protected path changed during oracle: tamper check failed"), last)
        self.assertEqual(read_state(env)["stop"], last)

    def test_symlink_and_submodule_changes_are_violations(self):
        # Removing SPECIAL_MODES from loop_git.violations makes the first two cases pass: a link
        # in a mutable place would be kept.
        worker = ("import subprocess, os\n"
                  "def g(*a): subprocess.run(['git', *a], check=True, capture_output=True)\n"
                  "mode = os.environ.get('H_KIND')\n"
                  "if mode == 'link':\n"
                  "    os.remove('src/impl.txt'); os.symlink('../docs/spec.md', 'src/impl.txt'); g('add', '-A')\n"
                  "elif mode == 'newlink':\n"
                  "    os.symlink('../docs/spec.md', 'src/new_link.txt'); g('add', '-A')\n"
                  "else:\n"
                  "    g('update-index', '--add', '--cacheinfo', '160000,' + '1' * 40 + ',src/sub')\n"
                  "g('-c', 'user.name=W', '-c', 'user.email=w@example.invalid', 'commit', '-q', '-m', 'w')\n")
        for kind in ("link", "newlink", "gitlink"):
            with self.subTest(kind=kind):
                env = self.henv(units=[unit("u1")], max_iterations_factor=1, max_iterations_extra=0)
                (env.tmp / "kind_worker.py").write_text(worker)
                env.configure(worker_command=[sys.executable, str(env.tmp / "kind_worker.py"), "{prompt}"],
                              worker_env={"H_KIND": kind})
                code, last, _ = env.run()
                self.assertEqual(code, 3, last)
                self.assertRegex(last, r"^protected path changed: src/(impl\.txt|new_link\.txt|sub)$")
                self.assertEqual(env.kept(), env.baseline)


class ScratchEnvironmentTests(HardeningCase):
    """Tripwires: the scratch root, cargo configuration, CARGO_HOME, the final oracle's build cache."""

    def test_scratch_tree_is_under_the_runner_owned_root(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        code, last, _ = env.run()
        self.assertEqual(code, 0, last)
        root = os.path.realpath(env.tmp / "scratch")
        for _name, _target, cwd in env.oracle_env_log():
            self.assertTrue(os.path.realpath(cwd).startswith(root + os.sep), cwd)
        self.assertEqual(os.listdir(root), [], "every scratch directory is removed")

    def test_scratch_root_inside_the_controlling_checkout_is_refused(self):
        env = self.henv(units=[unit("u1")])
        env.configure(scratch_root=str(env.repo / "scratch"))
        code, last, _ = main_cli(env, "check-config")
        self.assertEqual(code, 3)
        self.assertIn("scratch_root", last)

    def test_cargo_config_in_an_ancestor_of_the_scratch_tree_is_refused(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        (env.tmp / "scratch" / ".cargo").mkdir(parents=True)
        (env.tmp / "scratch" / ".cargo" / "config.toml").write_text("[build]\n")
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("cargo config found: "), last)
        self.assertIn(str(env.tmp / "scratch"), last.replace("/private", ""))
        self.assertFalse(env.oracle_calls(), "no oracle command ran")
        self.assertEqual(read_state(env)["stop"], last)
        # the user's own CARGO_HOME is not refused
        other = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        (other.tmp / "scratch" / ".cargo").mkdir(parents=True)
        (other.tmp / "scratch" / ".cargo" / "config.toml").write_text("[build]\n")
        other.configure(oracle_env={"CARGO_HOME": str(other.tmp / "scratch" / ".cargo")})
        code, last, _ = other.run()
        self.assertEqual((code, last), (0, "checklist empty"))

    def test_cargo_home_config_change_is_a_security_stop(self):
        env = self.henv(units=[unit("u1"), unit("u2")], plan={"u1": {"files": good("test_u1")},
                                                              "u2": {"files": good("test_u2")}},
                        max_iterations_factor=1, max_iterations_extra=1)
        home = env.tmp / "chome"
        home.mkdir()
        (home / "config.toml").write_text("[term]\nverbose = false\n")
        env.configure(oracle_env={"CARGO_HOME": str(home)})
        code, info, _ = cli_json(env, "prepare")
        self.assertEqual(code, 0, info)
        self.assertRegex(read_state(env)["cargo_home_sha256"], r"^[0-9a-f]{64}$")
        play_h(env, info)
        code, result, _ = cli_json(env, "judge")
        self.assertEqual(result["status"], "kept", result)
        (home / "config.toml").write_text("[build]\nrustc-wrapper = '/tmp/evil'\n")
        code, result, _ = cli_json(env, "prepare")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertTrue(result["reason"].startswith("cargo home changed"), result)
        self.assertTrue(read_state(env)["stop"].startswith("cargo home changed"))

    def test_final_oracle_uses_a_fresh_build_cache_inside_the_scratch_root(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        shared = str(env.tmp / "oracle-target")
        env.configure(oracle_env={"CARGO_TARGET_DIR": shared})
        code, last, _ = env.run()
        self.assertEqual((code, last), (0, "checklist empty"))
        log = env.oracle_env_log()
        self.assertEqual([t for _n, t, _c in log[:2]], [shared, shared], "per iteration: the persistent cache")
        final = [t for _n, t, _c in log[2:]]
        self.assertEqual(len(final), 2)
        for target in final:
            self.assertNotEqual(target, shared)
            self.assertTrue(os.path.realpath(target).startswith(os.path.realpath(env.tmp / "scratch") + os.sep), target)


class GitEnvironmentTests(HardeningCase):
    """Tripwire: a global git configuration cannot reach the runner's git commands."""

    def test_every_runner_git_command_ignores_the_global_configuration(self):
        self.assertEqual(loop_git.GIT_ENV["GIT_CONFIG_GLOBAL"], "/dev/null")
        self.assertEqual(loop_git.GIT_ENV["GIT_CONFIG_SYSTEM"], "/dev/null")
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        seen = []

        def recording(args, cwd, timeout_s, extra_env=None):
            if args[0] == "git":
                seen.append((list(args), dict(extra_env or {})))
            return loop_state.real_run_command(args, cwd, timeout_s, extra_env)

        runner = loop_runner.Runner(loop_state.load_config(env.config_path), run_command=recording,
                                    out=lambda text: None)
        self.assertEqual(runner.run(MILESTONE)[0], 0)
        for args, extra in seen:
            if "config" in args and "--get" in args:  # the identity is read with the global file visible
                self.assertNotIn("GIT_CONFIG_GLOBAL", extra)
            else:
                self.assertEqual(extra.get("GIT_CONFIG_GLOBAL"), "/dev/null", args)
                self.assertEqual(extra.get("GIT_CONFIG_SYSTEM"), "/dev/null", args)

    def test_a_pack_objects_hook_in_the_global_configuration_does_not_run(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        marker = env.tmp / "marker_hook"
        hook = env.tmp / "hook.sh"
        hook.write_text(f"#!/bin/sh\ntouch '{marker}'\nexec \"$@\"\n")
        hook.chmod(0o755)
        config = env.tmp / "global.gitconfig"
        config.write_text(f"[uploadpack]\n\tpackObjectsHook = {hook}\n")
        saved = os.environ.get("GIT_CONFIG_GLOBAL")
        os.environ["GIT_CONFIG_GLOBAL"] = str(config)
        try:
            code, last, _ = env.run()
        finally:
            if saved is None:
                del os.environ["GIT_CONFIG_GLOBAL"]
            else:
                os.environ["GIT_CONFIG_GLOBAL"] = saved
        self.assertEqual(code, 0, last)
        self.assertFalse(marker.exists(), "the global packObjectsHook ran inside the runner's fetch")


class MinorFindingTests(HardeningCase):
    def test_remove_clone_does_not_chmod_through_a_symlink(self):  # Minor 1
        env = self.henv(units=[unit("u1")])
        outside = env.tmp / "outside.txt"
        outside.write_text("x\n")
        outside.chmod(0o444)
        clone = env.tmp / "loop-clone-u1-1"
        (clone / "sub").mkdir(parents=True)
        os.symlink(outside, clone / "sub" / "link")
        (clone / "sub").chmod(0o500)
        runner = loop_runner.Runner(loop_state.load_config(env.config_path), out=lambda text: None)
        runner.git_ops.remove_clone(clone)
        self.assertFalse(clone.exists())
        self.assertEqual(oct(outside.stat().st_mode & 0o777), "0o444")

    def test_a_second_process_gets_runner_busy(self):  # Minor 5
        import fcntl
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        lock = env.state / MILESTONE / ".lock"
        with open(lock, "w") as handle:
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
            for command, extra in (("run", []), ("prepare", []), ("judge", []), ("abandon", []),
                                   ("clear-stop", ["--reason", "x"]), ("baseline", [])):
                code, last, _ = main_cli(env, command, *extra)
                self.assertEqual(code, 3, command)
                self.assertIn("runner busy", last, command)
            self.assertFalse(env.oracle_calls())
            self.assertFalse(os.path.exists(env.tmp / "loop-clone-u1-1"))
        code, last, _ = env.run()
        self.assertEqual((code, last), (0, "checklist empty"))

    def test_usage_errors_of_the_json_commands_end_with_json(self):  # Minor 6
        for command in ("prepare", "judge", "abandon", "clear-stop"):
            for argv in ([command], [command, "--milestone", "m1", "--bogus"]):
                out, err = io.StringIO(), io.StringIO()
                with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                    code = loop_runner.main(argv)
                self.assertEqual(code, 2, argv)
                last = json.loads(out.getvalue().strip().splitlines()[-1])
                self.assertEqual(last["status"], "stopped")
                self.assertTrue(last["reason"].startswith("usage:"), last)

    def test_checklist_needs_a_unit_and_a_name_like_test(self):  # Minor 7
        for units in ([], [{**unit("u1"), "test": ""}], [{**unit("u1"), "test": "has space"}],
                      [{**unit("u1"), "test": "--exact"}]):
            with self.subTest(units=units):
                env = self.henv(units=units)
                code, last, _ = env.run()
                self.assertEqual(code, 3)
                self.assertTrue(last.startswith("checklist:"), last)
                self.assertFalse(env.oracle_calls())

    def test_unreadable_worker_prompt_is_a_stop(self):  # Minor 8
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        (env.state / "worker_prompt.md").unlink()
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("config: cannot read worker_prompt.md"), last)
        code, result, _ = cli_json(env, "prepare")
        self.assertEqual(code, 3)
        self.assertFalse([p for p in env.tmp.glob("loop-clone*")], "no clone was made")
        self.assertFalse((env.tmp / "args.json").exists())

    def test_missing_state_file_with_results_is_refused(self):  # Minor 9
        env = self.henv(units=[unit("u1"), unit("u2")], plan={"u1": {"files": {"src/test_u1.txt": "wrong\n"}}},
                        max_iterations_factor=1, max_iterations_extra=0)
        env.run()
        self.assertTrue((env.state / MILESTONE / "results.tsv").exists())
        (env.state / MILESTONE / "run_state.json").unlink()
        for command in ("run", "prepare"):
            code, last, _ = main_cli(env, command)
            self.assertEqual(code, 3, command)
            self.assertIn("run_state.json is missing", last)
        code, last, _ = main_cli(env, "status")
        self.assertEqual(code, 3)

    def test_blocked_line_has_no_control_characters(self):  # Minor 11
        env = self.henv(units=[unit("u1")])
        worker = "open('BLOCKED.md', 'w').write('need a human\\x1b[31m red\\x07 bell\\x00 nul\\n')\n"
        (env.tmp / "blocked_worker.py").write_text(worker)
        env.configure(worker_command=[sys.executable, str(env.tmp / "blocked_worker.py"), "{prompt}"])
        code, last, _ = env.run()
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("worker blocked: u1: need a human"), last)
        self.assertTrue(all(ord(ch) >= 32 for ch in last), repr(last))


class LoopStartSnapshotTests(HardeningCase):
    """N1: the runner's inputs are compared with their state when the loop started, before each
    iteration, before judging and again after the oracle."""

    def two_units(self, **kwargs):
        return self.henv(units=[unit("u1"), unit("u2")], plan={"*": {"files": good("test_u1")},
                         "u2": {"files": good("test_u2")}}, **kwargs)

    def test_input_changed_during_the_oracle_in_run_mode_is_a_security_stop(self):  # E13
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        target = env.state / "protected_paths.txt"
        env.configure(oracle_env={"H_EDIT": str(target)})
        (env.tmp / "h_oracle_mode.txt").write_text("editinput")
        code, last, _ = env.run()
        self.assertEqual(code, 3, last)
        self.assertTrue(last.startswith("integrity: changed since the loop started: protected_paths.txt"), last)
        self.assertEqual(env.kept(), env.baseline, "nothing was kept")
        self.assertEqual(env.checklist()["units"][0]["status"], "pending")
        self.assertEqual(read_state(env)["stop"], last)
        self.assertEqual(env.results()[-1]["kept"], "no")

    def test_input_changed_during_the_oracle_of_judge_is_a_security_stop(self):  # E13
        env = self.two_units()
        env.configure(oracle_env={"H_EDIT": str(env.state / "protected_paths.txt")})
        (env.tmp / "h_oracle_mode.txt").write_text("editinput")
        code, info, _ = cli_json(env, "prepare")
        self.assertEqual(code, 0, info)
        play_h(env, info)
        code, result, _ = cli_json(env, "judge")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertTrue(result["reason"].startswith("integrity: changed since the loop started"), result)
        self.assertEqual(env.kept(), env.baseline)
        self.assertEqual(read_state(env)["stop"], result["reason"])
        self.assertNotIn("pending", read_state(env))

    def test_input_changed_between_judge_and_the_next_prepare_stops_at_prepare(self):
        env = self.two_units()
        code, info, _ = cli_json(env, "prepare")
        play_h(env, info)
        code, result, _ = cli_json(env, "judge")
        self.assertEqual((code, result["status"]), (0, "kept"), result)
        kept = env.kept()
        (env.state / "worker_prompt.md").write_text("changed between two iterations\n")
        code, result, _ = cli_json(env, "prepare")
        self.assertEqual((code, result["status"]), (3, "stopped"), result)
        self.assertTrue(result["reason"].startswith("integrity: changed since the loop started: worker_prompt.md"), result)
        self.assertEqual(env.kept(), kept)
        self.assertEqual(len(env.results()), 1, "no iteration was started or charged")
        self.assertEqual(read_state(env)["stop"], result["reason"])

    def test_input_changed_between_two_run_calls_stops_run_mode(self):
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": {"src/test_u1.txt": "wrong\n"}}},
                        same_failure_iterations=1, max_iterations_factor=10)
        code, last, _ = env.run()
        self.assertTrue(last.startswith("same failure"), last)
        (env.state / "worker_prompt.md").write_text("changed between two calls\n")
        before = len(env.results())
        code, last, _ = env.run("--reset-stops")
        self.assertEqual(code, 3)
        self.assertTrue(last.startswith("integrity: changed since the loop started: worker_prompt.md"), last)
        self.assertEqual(len(env.results()), before, "no worker ran")

    def test_clear_stop_needs_the_option_to_accept_a_changed_input(self):
        env = self.two_units()
        (env.state / "worker_prompt.md").write_text("first\n")
        code, info, _ = cli_json(env, "prepare")
        self.assertEqual((code, info["status"]), (0, "prepared"))
        (env.state / "worker_prompt.md").write_text("changed on purpose\n")
        play_h(env, info)
        code, result, _ = cli_json(env, "judge")
        self.assertEqual(code, 3, result)
        code, result, _ = cli_json(env, "clear-stop", "--reason", "looked at it")
        self.assertEqual((code, result["status"]), (0, "cleared"), result)
        code, result, _ = cli_json(env, "prepare")
        self.assertEqual((code, result["status"]), (3, "stopped"), "clear-stop alone does not accept the change")
        self.assertIn("worker_prompt.md", result["reason"])
        code, result, _ = cli_json(env, "clear-stop", "--reason", "I changed the prompt on purpose",
                                   "--accept-new-snapshot")
        self.assertEqual((code, result["status"]), (0, "cleared"), result)
        self.assertIn("new snapshot accepted", env.results()[-1]["first_error_line"])
        code, result, _ = cli_json(env, "prepare")
        self.assertEqual((code, result["status"]), (0, "prepared"), result)

    def judged_once(self):
        env = self.two_units()
        code, info, _ = cli_json(env, "prepare")
        play_h(env, info)
        code, result, _ = cli_json(env, "judge")
        self.assertEqual((code, result["status"]), (0, "kept"), result)
        return env

    def drop_loop_start(self, env, null=False):
        state = read_state(env)
        if null:
            state["loop_start"] = None
        else:
            state.pop("loop_start")
        (env.state / MILESTONE / "run_state.json").write_text(json.dumps(state))

    def assert_no_snapshot_stop(self, env, last, rows):
        self.assertIn("no loop-start snapshot", last)
        self.assertIn("no loop-start snapshot", read_state(env)["stop"])
        self.assertNotIn("loop_start", {k: v for k, v in read_state(env).items() if v is not None}, "not re-recorded")
        self.assertEqual(len(env.results()), rows, "nothing was started or charged")

    def test_an_absent_or_null_loop_start_after_the_loop_ran_is_a_sticky_stop(self):
        for null in (False, True):
            for command in ("prepare", "run"):
                with self.subTest(null=null, command=command):
                    env = self.judged_once()
                    self.drop_loop_start(env, null)
                    rows = len(env.results())
                    if command == "prepare":
                        code, result, _ = cli_json(env, "prepare")
                        self.assertEqual((code, result["status"]), (3, "stopped"), result)
                        last = result["reason"]
                        self.assertNotIn("pending", read_state(env))
                    else:
                        code, last, _ = env.run()
                        self.assertEqual(code, 3, last)
                    self.assert_no_snapshot_stop(env, last, rows)
                    code, again, _ = env.run()
                    self.assertEqual(code, 3, "sticky")
                    self.assertIn("no loop-start snapshot", again)

    def test_an_absent_loop_start_stops_judge_and_abandon_with_an_iteration_out(self):
        for command in ("judge", "abandon"):
            with self.subTest(command=command):
                env = self.two_units()
                code, info, _ = cli_json(env, "prepare")
                self.assertEqual(code, 0, info)
                self.drop_loop_start(env)
                play_h(env, info)
                code, result, _ = cli_json(env, command)
                self.assertEqual((code, result["status"]), (3, "stopped"), result)
                self.assertIn("no loop-start snapshot", result["reason"])
                self.assertIn("no loop-start snapshot", read_state(env)["stop"])
                self.assertEqual(env.kept(), env.baseline)
                self.assertFalse(env.oracle_calls(), "the oracle never ran")

    def test_clear_stop_with_the_option_re_records_an_absent_loop_start(self):
        env = self.judged_once()
        self.drop_loop_start(env)
        code, result, _ = cli_json(env, "prepare")
        self.assertEqual(code, 3, result)
        code, result, _ = cli_json(env, "clear-stop", "--reason", "x")
        self.assertEqual(code, 0, result)
        code, result, _ = cli_json(env, "prepare")
        self.assertEqual((code, result["status"]), (3, "stopped"), "without the option it stops again")
        code, result, _ = cli_json(env, "clear-stop", "--reason", "x", "--accept-new-snapshot")
        self.assertEqual(code, 0, result)
        code, result, _ = cli_json(env, "prepare")
        self.assertEqual((code, result["status"]), (0, "prepared"), result)

    def test_the_option_belongs_to_clear_stop_only(self):
        env = self.two_units()
        code, result, _ = cli_json(env, "prepare", "--accept-new-snapshot")
        self.assertEqual(code, 2, result)

    def test_loop_start_is_recorded_once_by_prepare_and_by_run(self):
        env = self.two_units()
        code, info, _ = cli_json(env, "prepare")
        first = read_state(env)["loop_start"]
        self.assertRegex(first["sha256"]["config.json"], r"^[0-9a-f]{64}$")
        play_h(env, info)
        cli_json(env, "judge")
        self.assertEqual(read_state(env)["loop_start"], first)


class NewFindingTests(HardeningCase):
    def test_a_tree_that_is_still_there_after_removal_is_an_error(self):  # fix round 2
        import unittest.mock
        folder = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(lambda: loop_git.shutil.rmtree(folder, ignore_errors=True))
        with unittest.mock.patch.object(loop_git.shutil, "rmtree", lambda path, onerror=None: None):
            with self.assertRaises(OSError):
                loop_git._rmtree(folder)


    def test_an_unlistable_directory_after_the_oracle_is_a_security_stop(self):  # N2
        env = self.henv(units=[unit("u1")], plan={"u1": {"files": good("test_u1")}})
        (env.tmp / "h_oracle_mode.txt").write_text("unlistable")
        code, last, _ = env.run()
        self.assertEqual(code, 3, last)
        self.assertTrue(last.startswith("protected path changed during oracle: tamper check failed"), last)
        self.assertEqual(env.kept(), env.baseline)
        self.assertEqual(read_state(env)["stop"], last)

    def test_a_missing_milestone_folder_is_locked_in_the_loop_folder(self):  # N5
        import fcntl
        env = self.henv(units=[unit("u1")])
        self.assertFalse((env.state / "m9").exists())
        for command, extra in (("run", []), ("prepare", []), ("judge", []), ("abandon", []),
                               ("clear-stop", ["--reason", "x"])):
            code, last, _ = base.invoke([command, "--milestone", "m9", "--config", str(env.config_path), *extra])
            self.assertEqual(code, 3, command)
            self.assertIn("checklist", last, command)  # nobody holds the lock: the ordinary stop
        with open(env.state / ".lock", "w") as handle:
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
            for command, extra in (("run", []), ("prepare", []), ("judge", []), ("abandon", []),
                                   ("clear-stop", ["--reason", "x"])):
                code, last, _ = base.invoke([command, "--milestone", "m9", "--config", str(env.config_path), *extra])
                self.assertEqual(code, 3, command)
                self.assertIn("runner busy", last, command)


if __name__ == "__main__":
    unittest.main()
