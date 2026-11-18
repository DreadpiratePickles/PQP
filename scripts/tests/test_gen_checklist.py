"""Tests for scripts/gen_checklist.py and the worker settings file."""
import contextlib
import io
import json
import pathlib
import re
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
sys.path.insert(0, str(HERE.parent))

import check_spec  # noqa: E402
import gen_checklist  # noqa: E402

SPEC = ROOT / "docs/spec/cairn-wire-v0.3.md"
MILESTONES = [f"m{i}" for i in range(1, 8)]


def run(*args):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = gen_checklist.main([str(a) for a in args])
    return code, out.getvalue()


def units_of(milestone, *extra):
    code, out = run(milestone, "--spec", SPEC, *extra)
    assert code == 0, out
    return json.loads(out)["units"]


class GenChecklistTests(unittest.TestCase):
    def test_rows_of_6_4_initiator_match_spec_table(self):
        lines = SPEC.read_text(encoding="utf-8").splitlines()
        start = next(i for i, l in enumerate(lines) if l.startswith("Initiator I:")) + 2
        rows, _ = check_spec._table_at(lines, start)
        data = rows[1:]
        units = [u for u in units_of("m6") if "-initiator-" in u["id"]]
        self.assertEqual(len(units), len(data))
        self.assertIn(data[0][1][0], lines[units[0]["spec_line"] - 1])
        self.assertIn(data[-1][1][0], lines[units[-1]["spec_line"] - 1])
        self.assertEqual(units[2]["id"], "m6-s6.4-initiator-03")
        self.assertEqual(units[2]["test"], "m6_s6_4_initiator_03")

    def test_every_failure_row_of_13_has_a_unit(self):
        lines = SPEC.read_text(encoding="utf-8").splitlines()
        tables = gen_checklist._section_tables(lines, "13")
        ids = [cells[0] for _, cells in tables[0][1:]]
        got = []
        for m in MILESTONES:
            got += [u["id"] for u in units_of(m) if "-s13-" in u["id"]]
        self.assertEqual(sorted(got), sorted(f"{m}-s13-{i.lower()}" for m, i in
                                             [(self._milestone_of(i), i) for i in ids]))
        self.assertEqual(len(got), len(ids))
        self.assertEqual(len(set(got)), len(got))

    @staticmethod
    def _milestone_of(fid):
        for m, sel in gen_checklist.FAILURE_SELECT.items():
            if any(fid == s or (s.endswith("-") and fid.startswith(s)) for s in sel):
                return m
        raise AssertionError(fid)

    def test_unit_ids_are_unique_and_stable(self):
        self.assertEqual(run("m6", "--spec", SPEC), run("m6", "--spec", SPEC))
        ids = [u["id"] for m in MILESTONES for u in units_of(m)]
        self.assertEqual(len(ids), len(set(ids)))
        self.assertEqual(units_of("m7"), [])
        unit = units_of("m2")[0]
        self.assertEqual((unit["status"], unit["iterations"], unit["kept_commit"], unit["deps"]),
                         ("pending", 0, None, []))

    def test_rules_file_appends_units_and_rejects_duplicates(self):
        with tempfile.TemporaryDirectory() as tmp:
            rules = pathlib.Path(tmp) / "rules.tsv"
            rules.write_text("m7-rule-a\tspec A\nm7-rule-b\tspec B\tm7-rule-a\n")
            units = units_of("m7", "--rules", rules)
            self.assertEqual([u["id"] for u in units], ["m7-rule-a", "m7-rule-b"])
            self.assertEqual(units[1]["deps"], ["m7-rule-a"])
            self.assertEqual(units[0]["spec_line"], 0)
            rules.write_text("m7-rule-a\tspec A\nm7-rule-a\tspec again\n")
            code, _ = run("m7", "--spec", SPEC, "--rules", rules)
            self.assertEqual(code, 1)
            rules.write_text("m1-s13-s-01\tclash\n")
            code, _ = run("m1", "--spec", SPEC, "--rules", rules)
            self.assertEqual(code, 1)

    def test_missing_table_is_an_error(self):
        text = SPEC.read_text(encoding="utf-8")
        start = text.index("### §9.2 State machine")
        end = text.index("### ", start + 5)
        with tempfile.TemporaryDirectory() as tmp:
            spec = pathlib.Path(tmp) / "spec.md"
            spec.write_text(text[:start] + text[end:])
            code, out = run("m4", "--spec", spec)
        self.assertEqual(code, 1)
        self.assertIn("§9.2", out)

    def test_usage_errors_exit_2(self):
        self.assertEqual(run("m9")[0], 2)
        self.assertEqual(run()[0], 2)
        self.assertEqual(run("m1", "--bogus")[0], 2)

    def test_worker_settings_is_valid_json_with_deny_rules(self):
        path = ROOT / "stages/02_build/loop/worker_settings.json"
        data = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(list(data), ["permissions"])
        deny = data["permissions"]["deny"]
        for rule in ("Edit(docs/**)", "Write(scripts/**)", "Edit(Makefile)", "Bash(git push:*)", "WebFetch", "WebSearch"):
            self.assertIn(rule, deny)
        for rule in deny:
            self.assertRegex(rule, r"^(Edit\(.+\)|Write\(.+\)|Bash\(.+:\*\)|WebFetch|WebSearch)$")


if __name__ == "__main__":
    unittest.main()
