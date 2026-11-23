# 2026-11-23: F0 oracle correction by a non-implementer

Branch `f0/oracle-fix`, cut from `origin/f0/build` at `e37889b`. Carries out the controller's four rulings on `BLOCKED.md` items 1 to 3.

- `b75cb7c`: `scripts/check_entropy_sites.py` follows an in-crate `#[path]` target and refuses any other; tests added.
- `e58c717`: oracle re-frozen (`ORACLE_f0`). Read fault moved to the hot record's current key slot; later-version case resealed at the next frame version; `test_halt_now` takes the entropy source.
- Record, changed tests and reasons: `stages/02_build/loop/f0/progress.md`, last section.
- The three corrected units pass against the unchanged store. `make verify` is expected red only on `NoReseed`, which the implementer removes.
