# Artifact integrity

Hashes are SHA-256, computed on 2026-11-26 over the tree at
`origin/P=QP` commit `daa0fea09a5f1a364e95b861c91c84eb957c01f5`. If a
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
| `stages/00_design/output/threat_model.md` | `9465e5fed55f21de00dbb995e0d8871a41a9b3875df6b400484c099075ddfeef` |
| `stages/00_design/output/revision7_rulings.md` | `3f3aff5932abf5d4d899cc2a756f717bfb4fe7134009eb4b597f969d44e05a32` |
| `stages/00_design/output/decisions.md` | `de1b64c0fd5828090d6675547fb0bec726d65155e51363eca5b1d869bdec99f2` |
| `model/expected.json` (pairing + messages + healing) | `4db8f49e90818794690c9f25dbcd9ce88d269a3774411e5de7f44a708491a630` |
| `model/expected_phase1.json` (absorb queue, two epochs) | `f3e5ef63dfef7ff3b3f9a52d65ef7a63d8338018cb325c75c6425ed3c05178da` |
| `model/expected_roles.json` (role-mixed runs) | `6f18ae51b27c9cfdec86fae93ea8b68d31978f2bd0f5893415e402dbc92ece65` |
| `model/results.txt` (last full match 2026-11-20) | `aa1a2e87771e1c540ff895b8146fd5407374076b42660f75534cf45ae14d1bca` |
| `model/results_phase1.txt` (matched 2026-11-21) | `f2dbf483ae91e5a25a62d3b4f961996895bb860d9490fef4f4eab20ab3ba1063` |
| `model/results_roles.txt` (role-mixed, matched per status page) | `5127cdae50af970a11263bb44fff9342a7bd344aa31cbc9362a158ebe6f575e3` |
| `README.md` (carries the eight open questions) | `c17e157d748548131b90cd47cb860e6a55fe9833e6cb6fa1e2bcbc34cc684ba4` |
| `docs/status.md` (live status page) | `8f481963edbdcef12e3dfefdb991c9d53e5ca8d0873f874320cc42f7adb7f78a` |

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
