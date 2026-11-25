# Artifact integrity

Hashes are SHA-256, computed on 2026-11-24 over the tree at
`origin/main` commit `a165e1f6a5fadb8237975737b9f1bbbc1f12406b`. If a
file's hash differs from the table, it is not the text this package
describes.

The repository's own manifest, `protected.sha256` (19 entries: the
specification, the threat model, the model expected-results files and
the known-answer vector data), is enforced on every push by
`python3.11 scripts/check_protected.py --require-core protected.sha256`
inside `make verify`. Changing a listed file requires changing the
manifest in the same commit, which is what a reviewer looks for.

| File | SHA-256 |
|---|---|
| `docs/spec/cairn-wire-v0.3.md` (frozen, revision 6) | `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894` |
| `stages/00_design/output/threat_model.md` | `9b45e441df29d011a2e40b899be52f758ea07320a598b09462c11d5396fc76c7` |
| `stages/00_design/output/revision7_rulings.md` | `a4b765d9a6d1ea9d2c344a19e83487076411b9a7b25b4303ccda1c5257740759` |
| `stages/00_design/output/decisions.md` | `aa081cd4862c0607e4d04f93755cb7ea7dc8dba7f05e2a47ceb8205a971c4d5f` |
| `model/expected.json` (pairing + messages + healing) | `4db8f49e90818794690c9f25dbcd9ce88d269a3774411e5de7f44a708491a630` |
| `model/expected_phase1.json` (absorb queue, two epochs) | `f3e5ef63dfef7ff3b3f9a52d65ef7a63d8338018cb325c75c6425ed3c05178da` |
| `model/expected_roles.json` (role-mixed runs) | `6f18ae51b27c9cfdec86fae93ea8b68d31978f2bd0f5893415e402dbc92ece65` |
| `model/results.txt` (last full match 2026-11-20) | `aa1a2e87771e1c540ff895b8146fd5407374076b42660f75534cf45ae14d1bca` |
| `model/results_phase1.txt` (matched 2026-11-21) | `f2dbf483ae91e5a25a62d3b4f961996895bb860d9490fef4f4eab20ab3ba1063` |
| `model/results_roles.txt` (role-mixed, matched per status page) | `5127cdae50af970a11263bb44fff9342a7bd344aa31cbc9362a158ebe6f575e3` |
| `README.md` (carries the four open questions) | `2c3adb81b58e942f2bd2ef00766cf174645ead530795ced869de276b23a3abed` |
| `docs/status.md` (live status page) | `ec2b7225cbaf24ab8ef5151f4e381ff15c99bdbb395b21d951a98a9ebe5362c3` |

To verify on a checkout of the repository:

```sh
shasum -a 256 docs/spec/cairn-wire-v0.3.md stages/00_design/output/threat_model.md \
  model/expected.json model/results.txt
python3.11 scripts/check_protected.py --require-core protected.sha256
```

The ProVerif sources themselves (`model/*.pv`, `model/pairing_lib.pvl`)
are inputs to `make model`, whose expected-result files above are
hash-protected; a results file is copied into the tree only on a full
match against its expected file (`scripts/check_model.py`).
