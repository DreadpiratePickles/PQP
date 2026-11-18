"""Tests for scripts/conformance_done.py, the conformance oracle driver.

Each test builds a temporary repository root (a config copied from the real one,
checklist files written by the test) and a fake cargo: a small Python script that
prints canned test output and records its arguments. No real cargo, no network.
"""
import contextlib
import io
import json
import os
import pathlib
import shutil
import stat
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import conformance_done  # noqa: E402

REPO_ROOT = HERE.parent.parent
REAL_CONFIG = REPO_ROOT / "stages/02_build/loop/config.json"

FAKE_CARGO = r'''#!{python}
import json, os, sys
here = os.path.dirname(os.path.abspath(__file__))
args = sys.argv[1:]
with open(os.path.join(here, "calls.jsonl"), "a") as handle:
    handle.write(json.dumps(args) + "\n")
with open(os.path.join(here, "behavior.json")) as handle:
    behavior = json.load(handle)
target = args[args.index("--test") + 1] if "--test" in args else ""
entry = behavior.get(target, {{"exit": 101, "output": "error: no test target named `%s`\n" % target}})
sys.stdout.write(entry["output"])
sys.exit(entry["exit"])
'''


def passing(*names: str) -> str:
    return "running %d tests\n" % len(names) + "".join("test %s ... ok\n" % n for n in names) \
        + "\ntest result: ok.\n"


def unit(unit_id: str, test: str, status: str) -> dict:
    return {"id": unit_id, "spec": "§x", "spec_line": 1, "test": test, "deps": [],
            "status": status, "iterations": 0, "kept_commit": None}


class ConformanceDoneTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = pathlib.Path(self._tmp.name) / "repo"
        self.loop = self.root / "stages/02_build/loop"
        self.loop.mkdir(parents=True)
        shutil.copy(REAL_CONFIG, self.loop / "config.json")
        self.bin = pathlib.Path(self._tmp.name) / "bin"
        self.bin.mkdir()
        self.cargo = self.bin / "fake_cargo.py"
        self.cargo.write_text(FAKE_CARGO.format(python=sys.executable))
        self.cargo.chmod(self.cargo.stat().st_mode | stat.S_IXUSR)
        self.set_behavior({"spec_reader": {"exit": 0, "output": passing("a_reader_test")}})

    def set_behavior(self, behavior: dict) -> None:
        (self.bin / "behavior.json").write_text(json.dumps(behavior))

    def write_checklist(self, milestone: str, units: list) -> None:
        folder = self.loop / milestone
        folder.mkdir(exist_ok=True)
        data = {"milestone": milestone, "baseline": "abc", "units": units}
        (folder / "checklist.json").write_text(json.dumps(data))

    def calls(self) -> list:
        path = self.bin / "calls.jsonl"
        if not path.exists():
            return []
        return [json.loads(line) for line in path.read_text().splitlines()]

    def run_main(self, *args: str) -> tuple:
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            status = conformance_done.main(["--root", str(self.root), "--cargo", str(self.cargo), *args])
        return status, out.getvalue()

    # --- done mode ---

    def test_no_checklists_runs_only_the_reader_tests(self) -> None:
        status, _ = self.run_main()
        self.assertEqual(status, 0)
        calls = self.calls()
        self.assertEqual(len(calls), 1)
        self.assertEqual(calls[0], ["test", "--manifest-path", "conformance/Cargo.toml", "--locked",
                                    "--test", "spec_reader"])

    def test_reader_failure_fails_and_skips_milestones(self) -> None:
        self.write_checklist("m1", [unit("m1-a", "m1_a", "done")])
        self.set_behavior({"spec_reader": {"exit": 101, "output": "test x ... FAILED\n"}})
        status, _ = self.run_main()
        self.assertEqual(status, 1)
        self.assertEqual(len(self.calls()), 1)

    def test_done_units_run_by_exact_name_and_pending_ones_do_not(self) -> None:
        self.write_checklist("m1", [unit("m1-a", "m1_a", "done"), unit("m1-b", "m1_b", "pending"),
                                    unit("m1-c", "m1_c", "done")])
        self.set_behavior({"spec_reader": {"exit": 0, "output": passing("r")},
                           "m1": {"exit": 0, "output": passing("m1_a", "m1_c")}})
        status, _ = self.run_main()
        self.assertEqual(status, 0)
        call = self.calls()[1]
        self.assertEqual(call[:6], ["test", "--manifest-path", "conformance/Cargo.toml", "--locked", "--test", "m1"])
        self.assertEqual(call[6:], ["--", "--exact", "m1_a", "m1_c"])

    def test_a_named_test_that_did_not_run_is_a_failure(self) -> None:
        self.write_checklist("m1", [unit("m1-a", "m1_a", "done"), unit("m1-c", "m1_c", "done")])
        self.set_behavior({"spec_reader": {"exit": 0, "output": passing("r")},
                           "m1": {"exit": 0, "output": passing("m1_a")}})
        status, out = self.run_main()
        self.assertEqual(status, 1)
        self.assertIn("m1_c", out)
        self.assertNotIn("Traceback", out)

    def test_zero_tests_run_is_a_failure(self) -> None:
        self.write_checklist("m1", [unit("m1-a", "m1_a", "done")])
        self.set_behavior({"spec_reader": {"exit": 0, "output": passing("r")},
                           "m1": {"exit": 0, "output": "running 0 tests\n\ntest result: ok. 0 passed\n"}})
        status, _ = self.run_main()
        self.assertEqual(status, 1)

    def test_a_failing_milestone_run_is_a_failure(self) -> None:
        self.write_checklist("m1", [unit("m1-a", "m1_a", "done")])
        self.set_behavior({"spec_reader": {"exit": 0, "output": passing("r")},
                           "m1": {"exit": 101, "output": "test m1_a ... FAILED\n"}})
        status, _ = self.run_main()
        self.assertEqual(status, 1)

    def test_each_milestone_gets_its_own_run(self) -> None:
        self.write_checklist("m1", [unit("m1-a", "m1_a", "done")])
        self.write_checklist("m2", [unit("m2-a", "m2_a", "done")])
        self.set_behavior({"spec_reader": {"exit": 0, "output": passing("r")},
                           "m1": {"exit": 0, "output": passing("m1_a")},
                           "m2": {"exit": 0, "output": passing("m2_a")}})
        status, _ = self.run_main()
        self.assertEqual(status, 0)
        targets = [c[c.index("--test") + 1] for c in self.calls()]
        self.assertEqual(targets, ["spec_reader", "m1", "m2"])

    def test_milestone_without_done_units_is_not_run(self) -> None:
        self.write_checklist("m1", [unit("m1-a", "m1_a", "pending")])
        status, _ = self.run_main()
        self.assertEqual(status, 0)
        self.assertEqual(len(self.calls()), 1)

    def test_malformed_checklist_is_an_error_not_a_skip(self) -> None:
        folder = self.loop / "m1"
        folder.mkdir()
        (folder / "checklist.json").write_text("{not json")
        status, out = self.run_main()
        self.assertEqual(status, 1)
        self.assertIn("checklist", out)
        self.assertNotIn("Traceback", out)

    def test_checklist_failing_validation_is_an_error(self) -> None:
        folder = self.loop / "m1"
        folder.mkdir()
        (folder / "checklist.json").write_text(json.dumps({"milestone": "m1", "baseline": "a", "units": [{"id": "x"}]}))
        status, _ = self.run_main()
        self.assertEqual(status, 1)

    def test_missing_cargo_is_an_error_not_a_traceback(self) -> None:
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
            status = conformance_done.main(["--root", str(self.root), "--cargo", str(self.bin / "nope")])
        self.assertEqual(status, 1)
        self.assertNotIn("Traceback", out.getvalue())

    def test_missing_config_with_a_checklist_is_an_error(self) -> None:
        self.write_checklist("m1", [unit("m1-a", "m1_a", "done")])
        (self.loop / "config.json").unlink()
        status, out = self.run_main()
        self.assertEqual(status, 1)
        self.assertNotIn("Traceback", out)

    def test_bad_usage_is_an_error(self) -> None:
        status, _ = self.run_main("--no-such-option")
        self.assertNotEqual(status, 0)

    # --- list mode ---

    LIST_OUTPUT = (
        "running 3 tests\n"
        "test m1_pass ... ok\n"
        "test m1_todo ... FAILED\n"
        "test m1_bad ... FAILED\n"
        "\nfailures:\n\n"
        "---- m1_todo stdout ----\nthread 'm1_todo' panicked at x.rs:1:1:\nNotImplemented(\"m1-todo\")\n\n"
        "---- m1_bad stdout ----\nthread 'm1_bad' panicked at x.rs:2:1:\nassertion failed\n\n"
        "failures:\n    m1_todo\n    m1_bad\n\ntest result: FAILED. 1 passed; 2 failed\n"
    )

    def list_checklist(self) -> None:
        self.write_checklist("m1", [unit("m1-pass", "m1_pass", "pending"), unit("m1-todo", "m1_todo", "pending"),
                                    unit("m1-bad", "m1_bad", "pending"), unit("m1-gone", "m1_gone", "pending")])

    def test_list_classifies_every_unit_and_counts(self) -> None:
        self.list_checklist()
        self.set_behavior({"m1": {"exit": 101, "output": self.LIST_OUTPUT}})
        status, out = self.run_main("--list", "m1")
        lines = out.splitlines()
        self.assertIn("pass m1-pass", lines)
        self.assertIn("not-implemented m1-todo", lines)
        self.assertIn("fail m1-bad", lines)
        self.assertIn("missing m1-gone", lines)
        self.assertIn("pass 1, not-implemented 1, fail 1, missing 1", out)
        self.assertEqual(status, 1)  # one unit is missing
        call = self.calls()[0]
        self.assertIn("--no-fail-fast", call)
        self.assertEqual(call[call.index("--test") + 1], "m1")

    def test_list_exits_zero_when_nothing_is_missing(self) -> None:
        self.write_checklist("m1", [unit("m1-pass", "m1_pass", "pending"), unit("m1-todo", "m1_todo", "pending")])
        self.set_behavior({"m1": {"exit": 101, "output": self.LIST_OUTPUT}})
        status, out = self.run_main("--list", "m1")
        self.assertEqual(status, 0)
        self.assertIn("missing 0", out)

    def test_list_when_the_test_binary_does_not_build_marks_everything_missing(self) -> None:
        self.list_checklist()
        self.set_behavior({"m1": {"exit": 101, "output": "error[E0432]: unresolved import\n"}})
        status, out = self.run_main("--list", "m1")
        self.assertEqual(status, 1)
        self.assertIn("missing 4", out)
        self.assertIn("E0432", out)

    def test_list_without_a_milestone_is_an_error(self) -> None:
        status, out = self.run_main("--list", "")
        self.assertEqual(status, 1)
        self.assertIn("MILESTONE", out)
        self.assertEqual(self.calls(), [])

    def test_list_without_a_checklist_is_an_error(self) -> None:
        status, out = self.run_main("--list", "m1")
        self.assertEqual(status, 1)
        self.assertIn("checklist", out)
        self.assertEqual(self.calls(), [])

    def test_list_with_a_malformed_checklist_is_an_error(self) -> None:
        folder = self.loop / "m1"
        folder.mkdir()
        (folder / "checklist.json").write_text("[]")
        status, out = self.run_main("--list", "m1")
        self.assertEqual(status, 1)
        self.assertNotIn("Traceback", out)

    def test_list_rejects_a_path_like_milestone(self) -> None:
        status, _ = self.run_main("--list", "../x")
        self.assertEqual(status, 1)
        self.assertEqual(self.calls(), [])

    # --- exact names, folder check, --all ---

    def test_a_done_test_that_vanished_cannot_pass_on_a_name_that_ends_with_it(self) -> None:
        self.write_checklist("m1", [unit("m1-b", "b", "done"), unit("m1-ab", "a_b", "done")])
        self.set_behavior({"spec_reader": {"exit": 0, "output": passing("r")},
                           "m1": {"exit": 0, "output": passing("a_b")}})
        status, out = self.run_main()
        self.assertEqual(status, 1)
        self.assertIn("test b did not run", out)
        self.assertNotIn("test a_b did not run", out)

    def test_list_does_not_count_a_test_inside_a_module(self) -> None:
        self.write_checklist("m1", [unit("m1-x", "m1_x", "pending")])
        self.set_behavior({"m1": {"exit": 0, "output": passing("some_mod::m1_x")}})
        status, out = self.run_main("--list", "m1")
        self.assertEqual(status, 1)
        self.assertIn("missing m1-x", out.splitlines())
        self.assertNotIn("pass m1-x", out.splitlines())

    def test_list_does_not_count_a_failure_inside_a_module_either(self) -> None:
        self.write_checklist("m1", [unit("m1-x", "m1_x", "pending")])
        self.set_behavior({"m1": {"exit": 101, "output": "test some_mod::m1_x ... FAILED\n"}})
        status, out = self.run_main("--list", "m1")
        self.assertEqual(status, 1)
        self.assertIn("missing m1-x", out.splitlines())

    def test_checklist_milestone_must_match_its_folder_in_both_modes(self) -> None:
        folder = self.loop / "m4"
        folder.mkdir()
        data = {"milestone": "m1", "baseline": "abc", "units": [unit("m1-a", "m1_a", "done")]}
        (folder / "checklist.json").write_text(json.dumps(data))
        status, out = self.run_main()
        self.assertEqual(status, 1)
        self.assertIn("differs from its folder", out)
        self.assertEqual(len(self.calls()), 1)  # only the reader's tests ran
        status, out = self.run_main("--list", "m4")
        self.assertEqual(status, 1)
        self.assertIn("differs from its folder", out)

    def test_all_runs_the_whole_package_or_one_milestone(self) -> None:
        self.set_behavior({"": {"exit": 0, "output": "ok\n"}, "m1": {"exit": 0, "output": "ok m1\n"}})
        status, _ = self.run_main("--all")
        self.assertEqual(status, 0)
        status, _ = self.run_main("--all", "--milestone", "")
        self.assertEqual(status, 0)
        status, out = self.run_main("--all", "--milestone", "m1")
        self.assertEqual(status, 0)
        self.assertIn("ok m1", out)
        calls = self.calls()
        self.assertEqual(calls[0], ["test", "--manifest-path", "conformance/Cargo.toml", "--locked"])
        self.assertEqual(calls[1], calls[0])
        self.assertEqual(calls[2], [*calls[0], "--test", "m1"])

    def test_all_returns_cargos_failure(self) -> None:
        self.set_behavior({"m1": {"exit": 101, "output": "boom\n"}})
        status, _ = self.run_main("--all", "--milestone", "m1")
        self.assertEqual(status, 1)

    def test_all_rejects_an_unsafe_milestone_before_running_anything(self) -> None:
        for bad in ("m1; echo pwned", "../x", "m1 --nocapture", "$(id)"):
            status, out = self.run_main("--all", "--milestone", bad)
            self.assertEqual(status, 1, bad)
            self.assertIn("MILESTONE", out)
        self.assertEqual(self.calls(), [])

    def test_milestone_without_all_is_an_error(self) -> None:
        status, _ = self.run_main("--milestone", "m1")
        self.assertEqual(status, 1)
        self.assertEqual(self.calls(), [])


if __name__ == "__main__":
    unittest.main()
