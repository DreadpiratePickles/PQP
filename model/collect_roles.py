"""Combine the per-file role-mixed run logs, check them, and write the committed results and summary."""
import hashlib, pathlib, sys
sys.path.insert(0, "scripts")
import check_model as cm

roles = pathlib.Path("target/model/roles")
names = ["p2a", "p2b", "p3_optical", "p3_sas"]
present = [n for n in names if (roles / f"{n}.log").is_file()]
combined = "".join((roles / f"{n}.log").read_text(encoding="utf-8", errors="replace") for n in present)
(roles / "run.log").write_text(combined, encoding="utf-8")
expected, err = cm.load_expected(pathlib.Path("model/expected_roles.json"))
assert expected is not None, err
findings = cm.compare(combined, expected)
verdict = "MATCH" if not findings else f"MISMATCH ({len(findings)} findings)"
header = ("# Role-mixed pairing runs; written from the logs of scripts/check_model.py run (one invocation per file,\n"
          "# run in parallel); one line per model file and query ID: file, ID, ProVerif results in order, seconds.\n"
          f"# checker verdict against model/expected_roles.json: {verdict}\n")
missing = [n for n in names if n not in present]
note = "".join(f"# pairing_{n}_roles.pv: no result yet (still running when this file was written)\n" for n in missing)
pathlib.Path("model/results_roles.txt").write_text(header + note + cm.results_table(combined), encoding="utf-8")
# Summary: section markers, verification summaries, timing, and each raw log's SHA-256.
out = []
for n in present:
    text = (roles / f"{n}.log").read_text(encoding="utf-8", errors="replace")
    out.append(f"#### {n}.log sha256 {hashlib.sha256(text.encode()).hexdigest()} bytes {len(text.encode())}")
    keep = False
    for line in text.splitlines():
        if line.startswith("== "):
            out.append(line); keep = False
        elif line.startswith("Verification summary:"):
            out.append(line); keep = True
        elif keep and line.strip() and not set(line.strip()) <= {"-"}:
            out.append(line)
        elif keep and set(line.strip()) <= {"-"} and line.strip():
            keep = False
pathlib.Path("model/roles_run_summary.log").write_text("\n".join(out) + "\n", encoding="utf-8")
for f in findings: print(f)
print(verdict, "present:", present)
