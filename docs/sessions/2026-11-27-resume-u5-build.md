# Session 2026-11-27: resume on P=QP, U5 round 3 and build

Owner instruction (chat, 2026-11-27): see where the last merge left `P=QP`, say how the work stands, keep going with the work that makes the product function, harden after the core works, finish testing right after; check the GitHub repository; do good work, since the maintainer keeps this repository for the long run and it must work well over the internet and mesh. Quoted in `stages/00_design/output/decisions.md` ("2026-11-27: Owner instruction").

## Where it was left

- The local clone on this machine was at the history from before the rewrite of 2026-11-21 (branch `phase1-core`, last commit 2026-11-18). `git fetch` showed `origin/P=QP` at `ef0b6db` (pull request 55, merged 2026-11-27 02:14 UTC), 134 commits ahead of `origin/main` (`8662305`). GitHub agrees: pull requests 43 to 55 merged into `P=QP`, the `verify` workflow green on `ef0b6db`, one open pull request (34, the parked wallet adapters), six open issues.
- Stage 0 of the P=QP plan: U1, U2, U3, U4, U6, U7, U8, U9 and U10 are merged. Left: U5 (authenticated capabilities) and U11 (the exit gate).
- U5 stood at oracle round 2, frozen at `fca4fd9` on `pqp/u5-design`, with the delta review (ACCEPT WITH CHANGES, C8O-17 to C8O-25) on `pqp/review-c8-oracle`. The round 3 named in the log of 2026-11-26 was never pushed.

## Checked on this machine at `ef0b6db`

- `make demo`: exit 0 (41 s).
- `make accept-smoke`: exit 0, no violation in any of the four cells (39 s).
- `make conformance-done`: exit 0 (c7 12, c9 21, f0 47, m1 23, m3 76, m4a 37, m4b 54 done units pass).
- `make verify`: exit 0.
- These two took about 22 minutes each, because two other sessions were compiling at the same time. The build output of this run was removed afterwards with `cargo clean`: the disk had 2.0 GB free while the builder was compiling.

## Log

- Set the repository-local git identity to the owner's GitHub identity; saved the eight pre-rewrite local branches to a bundle outside the repository and deleted them from the clone, after which `make push-check` exits 0 (ruling 4 of today's decision entry).
- `pqp/u5-base` = `pqp/u5-design` + `pqp/review-c8-oracle` + `P=QP`, no conflict, pushed.
- Two sessions started, each deep tier, each in its own worktree: the oracle writer for round 3 on `pqp/u5-round3` (tests and design text only), and the builder on `pqp/c8-build` (code, and the existing tests design section 13 lists). The builder does not edit oracle files; the controller checks the oracle hashes at acceptance.
- Loop check for the U5 build: an executable oracle exists (the c8, f0 and m4b units), the units are checkable and a bad round is a branch. It runs as one builder session against the hash-protected oracle and not under `stages/02_build/loop/`'s runner, because the build must change paths the runner protects (design section 13). Held-out check: the round-3 units, which the builder first sees after its round-2 units pass, and the slice review.

## Round 3 of the C8 oracle (pushed, not reviewed)

- Branch `pqp/u5-round3` at `4ed52c7`. `ORACLE_c8` = `ORACLE_f0` = `336f4c4`, superseding `fca4fd9`; `ORACLE_m4b` unchanged. 25 c8 units (20 before): three changed for C8O-18, five new (C8O-19, C8O-20, C8O-23 and the two C8O-25 units through `Session::poll`). F0: the strictness case of C8O-17 restored; the fixture's capability bytes come from a fresh session.
- Checked by the controller: the four commits carry the owner's GitHub identity; the diff touches only `conformance/tests/{c8,f0}`, the draft, the design note and the loop records; nothing under `crates/`, `docs/spec/` or any `tests/vectors/`.
- Reported by the oracle session, not re-run by the controller: c8 compiles with no warning against today's code and fails 25 of 25 there; the three `oracle.sha256` files check clean. No prototype exists, so no round-3 unit has run against an implementation.
- Rule added to the draft (§7.8.5, "Over the open pairing link"): while the pairing link is open with §12 framing, every frame a tick releases for that session also goes on the link. No flight, derivation, size or frozen line changes. It has no oracle unit, because the conformance package does not build `pairing`; the builder writes its wiring test first, as the node's wiring work has been done before.
- The f0 hash of `conformance/Cargo.toml` had been stale since the U6 build (`56e5b1c`) changed that file; round 3 re-hashed it. Reason: R7-C9.
- Passed to the builder, which merges round 3 once its round-2 units pass.

## U5 build: 25 of 25, then blocked on the C9 oracle

- `pqp/c8-build` at `393d90a` (pushed): round 3 merged; reported by the builder: c8 25 of 25, `c8_api` 5 of 5, f0 47, m4b 54 with 1 ignored; existing tests adjusted and listed in `stages/02_build/loop/c8/build_adjustments.md`.
- The builder stopped on the outbox: 20 of 21 C9 units and 8 `cairn-delivery` tests fail against R7-C8, so `make verify` and `make conformance-done` are red on that branch. Ruling recorded in `decisions.md` ("R7-C8 against the outbox"): R7-C8 stands, the C9 oracle is adjusted by a third session on `pqp/c9-refreeze`, and the builder then changes `cairn-delivery`. Meanwhile the builder does the pairing-link wiring.
- Lesson: the U5 design measured its blast radius on 2026-11-26 before the outbox merged the same day. A blast-radius count is taken again on the merged base before a build starts.

## Parked for the owner

- Reminder (once per session): the review packet for the human cryptographer (gate G3) has not been sent; it has a long lead time and gates the post-quantum re-key (M5).
- The account's weekly usage stood at 89% at the start of this session.
- The wiki handoff on this machine was last generated on 2026-11-08 and says a weekly review is due.

## State

In progress. Nothing merged by this session yet.
