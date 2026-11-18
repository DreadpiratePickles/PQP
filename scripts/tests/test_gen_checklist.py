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
        ids = self.failure_ids(lines)
        got = []
        for m in MILESTONES:
            got += [u["id"] for u in units_of(m) if "-s13-" in u["id"]]
        self.assertEqual(sorted(got), sorted(f"{m}-s13-{i.lower()}" for m, i in
                                             [(self._milestone_of(i), i) for i in ids]))
        self.assertEqual(len(got), len(ids))
        self.assertEqual(len(set(got)), len(got))

    @staticmethod
    def failure_ids(lines):
        start = next(i for i, l in enumerate(lines) if l.startswith("## §13"))
        rows = []
        for l in lines[start:]:
            if l.startswith("| ") and l.split("|")[1].strip()[:2] in ("S-", "M-", "R-", "B-", "C-", "P-"):
                rows.append(l.split("|")[1].strip())
        return rows

    @staticmethod
    def _milestone_of(fid):
        for m, sel in gen_checklist.FAILURE_SELECT.items():
            if any(fid == s or (s.endswith("-") and fid.startswith(s)) for s in sel):
                return m
        raise AssertionError(fid)

    def test_failure_rows_go_to_the_stated_milestones(self):
        ids = self.failure_ids(SPEC.read_text(encoding="utf-8").splitlines())
        by_prefix = lambda p: sorted(i for i in ids if i.startswith(p))
        expected = {
            "m1": by_prefix("S-"),
            "m2": sorted(f"M-{n:02d}" for n in [1, 2, 3, 4, 5, 6, 8, 9, 10]),
            "m3": ["M-07"],
            "m4": by_prefix("R-"),
            "m5": sorted(by_prefix("B-") + by_prefix("C-")),
            "m6": by_prefix("P-"),
            "m7": [],
        }
        self.assertEqual(sorted(sum(expected.values(), [])), sorted(ids))
        for m, want in expected.items():
            got = sorted(u["id"].split("-s13-")[1].upper() for u in units_of(m) if "-s13-" in u["id"])
            self.assertEqual(got, want, m)

    def test_row_counts_of_every_state_table_match_the_spec(self):
        lines = SPEC.read_text(encoding="utf-8").splitlines()

        def data_rows_after(marker_index):
            i = marker_index + 1
            while not lines[i].startswith("|"):
                i += 1
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                rows.append(i)
                i += 1
            return rows[2:]  # drop header and separator

        sec = lambda h: next(i for i, l in enumerate(lines) if l.startswith(h))
        cases = {
            ("m6", "initiator"): data_rows_after(next(i for i, l in enumerate(lines) if l == "Initiator I:")),
            ("m6", "responder"): data_rows_after(next(i for i, l in enumerate(lines) if l == "Responder R:")),
            ("m5", "sender"): data_rows_after(next(i for i, l in enumerate(lines) if l.startswith("Ek-sending role"))),
            ("m5", "receiver"): data_rows_after(next(i for i, l in enumerate(lines) if l.startswith("Ek-receiving role"))),
            ("m4", "ratchet"): data_rows_after(sec("### §9.2")),
        }
        for (milestone, name), rows in cases.items():
            with self.subTest(name=name):
                units = [u for u in units_of(milestone) if f"-{name}-" in u["id"]]
                self.assertGreater(len(rows), 5)
                self.assertEqual(len(units), len(rows))
                for unit, row in ((units[0], rows[0]), (units[-1], rows[-1])):
                    self.assertEqual(unit["spec_line"], row + 1)
                state = lines[rows[0]].split("|")[1].strip()
                self.assertEqual(lines[units[0]["spec_line"] - 1].split("|")[1].strip(), state)
                self.assertEqual(lines[units[-1]["spec_line"] - 1].split("|")[1].strip(),
                                 lines[rows[-1]].split("|")[1].strip())

    def _run_on_text(self, milestone, text):
        with tempfile.TemporaryDirectory() as tmp:
            spec = pathlib.Path(tmp) / "spec.md"
            spec.write_text(text, encoding="utf-8")
            return run(milestone, "--spec", spec)

    def test_inserted_table_is_an_error(self):
        text = SPEC.read_text(encoding="utf-8")
        extra = "Extra:\n\n| State | Event | Guard | Action | Next state |\n|---|---|---|---|---|\n| X | Y | none | Z | X |\n\n"
        code, out = self._run_on_text("m6", text.replace("Initiator I:\n", extra + "Initiator I:\n", 1))
        self.assertEqual(code, 1)
        self.assertEqual(len(out.strip().splitlines()), 1)
        self.assertEqual(self._run_on_text("m6", text)[0], 0)

    def test_swapped_role_lines_swap_the_names(self):
        text = SPEC.read_text(encoding="utf-8")
        lines = text.splitlines()
        a = lines.index("Initiator I:")
        b = lines.index("Responder R:")
        end = next(i for i in range(b + 2, len(lines)) if not lines[i].startswith("|"))
        swapped = lines[:a] + lines[b:end] + [""] + lines[a:b] + lines[end:]
        code, out = self._run_on_text("m6", "\n".join(swapped) + "\n")
        self.assertEqual(code, 0, out)
        state = lambda u: u["spec"].split(": ", 1)[1].split(" / ")[0]
        units = json.loads(out)["units"]
        initiator = {state(u) for u in units if "-initiator-" in u["id"]}
        responder = {state(u) for u in units if "-responder-" in u["id"]}
        self.assertIn("WaitF2", initiator)
        self.assertNotIn("WaitF1", initiator)
        self.assertIn("WaitF1", responder)
        self.assertNotIn("WaitF2", responder)
        # the table now sits after the responder's, so its lines moved
        original = [u for u in units_of("m6") if "-initiator-" in u["id"]]
        moved = [u for u in units if "-initiator-" in u["id"]]
        self.assertEqual([u["spec"] for u in moved], [u["spec"] for u in original])
        self.assertNotEqual(moved[0]["spec_line"], original[0]["spec_line"])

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
