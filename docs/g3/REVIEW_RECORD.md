# Review record to date

Every review below was done by an AI model session separate from the
session that wrote the work. That is what "reviewed" has meant in this
repository. No human cryptographer has reviewed anything; there has been
no audit. Dates are 2026.

| Date | Object | Verdict | Record |
|---|---|---|---|
| 11-17 | Phase 0 whole branch (repo, lint, spec rev 5, model, four crates) | Ready to merge with fixes; a fix round followed, then PASS on a fresh clone: `make verify` 0, `make model` 0, three deliberate breakages each caught | `stages/03_verify/output/phase0_final_review.md`, `phase0_verdict.md` |
| 11-17/18 | Specification revision 6 (Braid header hash, library gate, pairing-link framing) | FAIL, then PASS after one fix round; adopted under a provisional ruling the owner may reverse | `stages/03_verify/output/spec_r6_review.md` |
| 11-18 | Loop runner (worker tamper resistance) | One critical and five important problems found in twelve bypass experiments; all fixed and experiments re-run | `stages/03_verify/output/runner_deep_review.md` |
| 11-21 | State store (old M1) | FAIL: 1 critical, 6 important, 8 minor; 7 of 25 mutations passed both suites | `stages/03_verify/output/m1_store_review.md` |
| 11-21 | Message chain (old M2) | FAIL: 7 important, 9 minor; 11 of 22 mutations passed | `stages/03_verify/output/m2_message_chain_review.md` |
| 11-21 | Resync (old M3) | FAIL: 6 critical, 9 important, 6 minor; 10 of 18 mutations passed; no conformance tests | `stages/03_verify/output/m3_resync_review.md` |
| 11-21 | Classical ratchet (old M4) | FAIL: 3 critical, 5 important, 6 minor; 13 of 18 mutations passed | `stages/03_verify/output/m4_ratchet_review.md` |
| 11-21 | ML-KEM Braid (old M5) | FAIL: 5 critical, 11 important, 6 minor; 14 of 17 mutations passed | `stages/03_verify/output/m5_braid_review.md` |
| 11-21/22 | Rebuild plan and Revision 7 rulings | Reviewed and re-reviewed; findings folded into the plan | `stages/03_verify/output/rebuild_plan_review.md`, `rebuild_plan_rereview.md`, `revision7_rulings_review.md`, `revision7_rulings_rereview.md` |
| 11-22/23 | Message-chain fixes (new M2) | PASS WITH FIXES: the reviewers' experiments are the failing tests; fixes verified | `stages/03_verify/output/m2_fix_review.md` |
| 11-23 | Store fixes (new M1) | Merged (PR 17/22); **no fresh review verdict on the fixes is recorded** — an honest gap | status page |
| 11-23 | F0 foundation (PR 28): oracle frozen, then two re-freezes after a non-implementer's Stage E review; six units added, one extended; findings fixed; 47/47 conformance units green | On `main`; record in the re-freeze commit `7bd81dc` and `stages/02_build/loop/f0/progress.md` | same |
| 11-24 | M3 resync + M4a pure ratchet (PR 32) | Stage E review in progress; verdict due 2026-11-24 | this package is updated when it lands |
| — | M4b (ratchet wired to the session), M5a/M5b (Braid oracle + build), S7b (wallet adapters, PR 34 green) | Not yet reviewed | — |

What the mutation numbers mean: "7 of 25 mutations passed" means seven
deliberate source edits of the reviewed code were not caught by any
test — a measure of how little the tests constrained the code. The
rebuild requires each milestone's mutation set to be killed by its
conformance and unit tests, reviewed by a non-implementer, before merge.
