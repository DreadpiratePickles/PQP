# 2026-11-26: U5 design and oracle (authenticated per-session capabilities)

Session: design and oracle writer for plan unit U5 (finding F3), branch `pqp/u5-design` from `origin/P=QP` at `3c00981`. Does not implement.

- Read: the plan's U5 and F3, the assessment's F3 row, the decision "Owner instruction, branch P=QP" (ruling 4), the R7-C7 precedent and its loop files, frozen spec §2, §7.1 to §7.6, §8, §9, §11, §12, §13; `session/send.rs`, `session.rs` `on_frame`, `node/carrier.rs`, `codec/hot.rs`.
- Findings: the sender checks only its own profile; the receiver and the node return silently on a frame above their own profile (§13 has no row; the code reuses M-01). v0.3 lets a type byte sit first in a DATA body, inside the ciphertext, but not let the core withhold it from the user (§7.4 step 7), and §2 says nothing is negotiated on air.
- Wrote: `stages/00_design/output/u5_capabilities_design.md` (design, open points O1 to O15, proposed ruling R7-C8), `docs/spec-drafts/v0.4/capabilities.md` (draft §7.8), the oracle `conformance/tests/c8.rs` and `c8/units.rs`, loop files `stages/02_build/loop/c8/`.
- Store: the capability state is inside the hot record's ciphertext; the frozen record version 0x01 does not change; the code's inner hot codec goes from 2 to 3 without migration (U7-S1). Nothing needs the owner.
- Verification: `cargo test --manifest-path conformance/Cargo.toml --test c8 --no-run` compiles with no warning; all 10 units fail at their first R7-C8 assertion; `conformance_done.py --list c8`: fail 10, missing 0; `cargo fmt --check` on the conformance package passes; a temporary harness probe passed and was removed. `make verify` not run (no code changed).
- Commits: design `88e9cf6` (checklist baseline), oracle `5dc6687` (`ORACLE_c8`), record (this file and `progress.md`).
- Not done: the oracle review, the build, the controller's recording of R7-C8. No tool was installed.
