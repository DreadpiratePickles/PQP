# Session 2026-11-27: resume on P=QP, U5 round 3 and build

Owner instruction (chat, 2026-11-27): see where the last merge left `P=QP`, say how the work stands, keep going with the work that makes the product function, harden after the core works, finish testing right after; check the GitHub repository; do good work, since the maintainer keeps this repository for the long run and it must work well over the internet and mesh. Quoted in `stages/00_design/output/decisions.md` ("2026-11-27: Owner instruction").

## Where it was left

- The local clone on this machine was at the history from before the rewrite of 2026-11-21 (branch `phase1-core`, last commit 2026-11-18). `git fetch` showed `origin/P=QP` at `ef0b6db` (pull request 55, merged 2026-11-27 02:14 UTC), 134 commits ahead of `origin/main` (`8662305`). GitHub agrees: pull requests 43 to 55 merged into `P=QP`, the `verify` workflow green on `ef0b6db`, one open pull request (34, the parked wallet adapters), six open issues.
- Stage 0 of the P=QP plan: U1, U2, U3, U4, U6, U7, U8, U9 and U10 are merged. Left: U5 (authenticated capabilities) and U11 (the exit gate).
- U5 stood at oracle round 2, frozen at `fca4fd9` on `pqp/u5-design`, with the delta review (ACCEPT WITH CHANGES, C8O-17 to C8O-25) on `pqp/review-c8-oracle`. The round 3 named in the log of 2026-11-26 was never pushed.

## Checked on this machine at `ef0b6db`

- `make demo`: exit 0 (41 s).
- `make accept-smoke`: exit 0, no violation in any of the four cells (39 s).
- `make conformance-done` and `make verify`: results below when the run ends.

## Log

- Set the repository-local git identity to the owner's GitHub identity; saved the eight pre-rewrite local branches to a bundle outside the repository and deleted them from the clone, after which `make push-check` exits 0 (ruling 4 of today's decision entry).
- `pqp/u5-base` = `pqp/u5-design` + `pqp/review-c8-oracle` + `P=QP`, no conflict, pushed.
- Two sessions started, each deep tier, each in its own worktree: the oracle writer for round 3 on `pqp/u5-round3` (tests and design text only), and the builder on `pqp/c8-build` (code, and the existing tests design section 13 lists). The builder does not edit oracle files; the controller checks the oracle hashes at acceptance.
- Loop check for the U5 build: an executable oracle exists (the c8, f0 and m4b units), the units are checkable and a bad round is a branch. It runs as one builder session against the hash-protected oracle and not under `stages/02_build/loop/`'s runner, because the build must change paths the runner protects (design section 13). Held-out check: the round-3 units, which the builder first sees after its round-2 units pass, and the slice review.

## Parked for the owner

- Reminder (once per session): the review packet for the human cryptographer (gate G3) has not been sent; it has a long lead time and gates the post-quantum re-key (M5).
- The account's weekly usage stood at 89% at the start of this session.
- The wiki handoff on this machine was last generated on 2026-11-08 and says a weekly review is due.

## State

In progress. Nothing merged by this session yet.
