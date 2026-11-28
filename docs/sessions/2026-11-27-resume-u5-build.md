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

## U5 merged into `P=QP` (pull request 56, 2026-11-28)

- The C9 oracle was re-frozen for R7-C8 on `pqp/c9-refreeze` (`ORACLE_c9` = `ebcbf8f`, 23 units, was 21; not reviewed): the world completes the exchange; the body limit is R7-C8's; two new units pin that a body queued before the exchange is held and sent once, and that a body above the peer's limit is refused and blocks nothing. The builder then changed `cairn-delivery` (three changes) and its tests; `sizing_power.rs` gained a premise that its sweep really seals and delivers.
- Build tip `4ee481b`. Reported by the build session: `make verify` 0, `make conformance-done` 0 (c7 12, c8 25, c9 23, f0 47, m1 23, m3 76, m4a 37, m4b 54), `make accept-smoke` 0.
- Acceptance by the controller, on the tip:
  - the c8, c9, f0 and m4b oracle files are byte-identical to `pqp/u5-round3` and `pqp/c9-refreeze`; the other suites' oracle files equal `P=QP`'s; `shasum -a 256 -c` is clean for c7, c8, c9, f0, m3, m4a, m4b; no file under `docs/spec/`, `model/`, any `tests/vectors/`, `protected.sha256`, any `Cargo.toml`, lock file, `deny.toml` or `.gitleaksignore` differs from `P=QP`;
  - second run of `make conformance-done` (exit 0), `make demo` (exit 0), `make accept-smoke` (exit 0, no violation);
  - held-out check, seeds the build session never used, 600 conversations per cell: 20% independent (base seed 510000), 20% bursty (520000), 40% independent (530000), 40% bursty (540000); 0 conversations with violations in each. Sends refused per cell: 7,529, 9,824, 27,586 and 22,119;
  - CI on pull request 56: three checks passed.
- This is a re-run of gates and a scope check, not a code review. The U5 slice review (round 3 of the oracle, the C9 re-freeze, the build, each adjusted test against `build_adjustments.md`) is owed.
- Status pages and the record of ruling R7-C8 in `revision7_rulings.md` were written by a standard-tier documentation session on `pqp/u5-status` and read by the controller.

## Follow-ups found

1. `cairn-accept` drops the pairing-link outputs after pairing, so the exchange always runs over the lossy channel in the acceptance cells and most early sends are refused with K-09 (the refused-send counts above). The harness should run three ticks over the open link in setup (I, R, I). Until then the acceptance run does not exercise the pairing-link rule, and it understates how soon a fresh pair can talk.
2. `docs/review-packet.md` section 7.1 and question 7 still describe "smallest profile until a statement arrives"; R7-C8 sends no user message before the exchange. The packet text and the hashes in `docs/g3/ARTIFACTS.md` are refreshed together before the owner sends it.
3. `docs/status.md`'s C9 row still carries the sentence "the build has no independent review yet" beside the later build review; a dated sentence, left as written.

## 2026-11-28: harness fix merged; Stage 1 design, its review and round 2

- **Pull request 58 merged** (`pqp/accept-link-exchange`): three of four acceptance conversations finish the capability exchange over the open pairing link; one in four part early. Controller's re-run on the merged branch: `cargo test -p cairn-accept` 39 passed, `make accept-smoke` exit 0 with no violation; sends refused across the four smoke cells 3,485 (2,440 of them K-09), against 20,795 before, a count that offered each refused send twice. Conversations that part early at 40% loss still see many early refusals (1,195 and 885 K-09 in 50 conversations each): how fast the exchange completes by carrier alone goes to U11.
- **Stage 1 design** on `pqp/s1-design` (deep tier, documents only): the draft `docs/spec-drafts/v0.4/internet-slice.md`, the design note and the build plan `docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`.
- **Draft review (S1-U0)** by a separate deep-tier session: PASS WITH FIXES, 3 high (each a way to lose messages with no sign), 17 medium, 17 low; six findings block the first unit. Its reading checks: the receive disposition cannot be derived from `Node::on_carrier`'s outputs; the outbox cannot hand back a sealed entry's frames without a fresh `open`; no C8 unit conflicts with type 0x02 while the feature bit is off; the system OpenSSL reproduced 26 of 26 RFC 8452 AES-256-GCM-SIV cases through `ctypes`, and no second X-Wing is available.
- **Round 2** by the author: all 37 findings applied or answered, four by a different fix than suggested; new unit S1-U1a (the receive disposition, alone); S1-U1's delete rule written out; the cell AAD binds the queue, not the announcing generation. Round 2 adds rows and commit points the review did not see (FETCH `after_seq`, M8 to M10, D-10, Q-09 to Q-11) and is **not re-reviewed**; every Total should be re-derived by the next reviewer.
- **Rulings** in `decisions.md` ("2026-11-28: Stage 1"), and R7-C10 recorded in `revision7_rulings.md`.
- **Running:** the owed slice review of U5 (deep tier, mutations) on `pqp/review-u5-slice`. Interim notes from it: several low-rated test gaps (a second peer over one pairing link, a pairing run that saves and then fails, a failed statement commit after committed RESYNCs, the K-04 check at the session API). No verdict yet.
- **Next:** the S1-U1a oracle (deep tier, a session that does not implement), then its build, then S1-U1. Only one build tree fits on this machine's disk at a time, so these wait for the U5 review to release it.

## Parked for the owner

- Reminder (once per session): the review packet for the human cryptographer (gate G3) has not been sent; it has a long lead time and gates the post-quantum re-key (M5).
- The account's weekly usage stood at 89% at the start of this session.
- The wiki handoff on this machine was last generated on 2026-11-08 and says a weekly review is due.
- Stage 1 questions for the owner, from the design note (O1 to O13): first, whether tests and a local two-process demo may use loopback sockets (127.0.0.1); then any relay deployment and its defaults, the relay's licence, what the relay may learn in the alpha, LoRa-sized bodies over the internet, a phone without a radio as a node, the claims wording. Eight questions (C1 to C8) are for the human cryptographer and join the review packet.
- `docs/review-packet.md` question 7 and `docs/g3/ARTIFACTS.md` need a refresh before the packet is sent: the capabilities default changed with R7-C8, and the tree has moved.

## State

U5 is merged into `P=QP` (pull request 56), built with its review owed. `main` is unchanged. Next: the acceptance harness change, the U5 slice review, U11, and the v0.4 specification work of Stage 1.
