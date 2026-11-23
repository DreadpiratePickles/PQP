# 2026-11-23: F0 oracle correction by a non-implementer

Branch `f0/oracle-fix`, cut from `origin/f0/build` at `e37889b`. Carries out the controller's four rulings on `BLOCKED.md` items 1 to 3.

- `b75cb7c`: `scripts/check_entropy_sites.py` follows an in-crate `#[path]` target and refuses any other; tests added.
- `e58c717`: oracle re-frozen (`ORACLE_f0`). Read fault moved to the hot record's current key slot; later-version case resealed at the next frame version; `test_halt_now` takes the entropy source.
- Record, changed tests and reasons: `stages/02_build/loop/f0/progress.md`, last section.
- The three corrected units pass against the unchanged store. `make verify` is expected red only on `NoReseed`, which the implementer removes.

## Second pass: Stage E review of PR #28 (branch `f0/oracle-fix-2`)

- Cut from `origin/f0/build` at `edc4d7d`; `origin/main` merged (`ddc72b7`).
- `0eab29f`: controller ruling 8 (CHUNK and ACK at an `establish_full` session) in `decisions.md`.
- `7bd81dc`: oracle re-frozen with six new units and one extended; 45 of 47 pass, red: `f0-resync-entry-never-seals-two-plaintexts`, `f0-full-session-chunk-ack-not-implemented`. Details in `stages/02_build/loop/f0/progress.md`.
