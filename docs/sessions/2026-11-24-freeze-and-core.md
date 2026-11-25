# Session 2026-11-24: freeze, Kimi takeover, pq-claims, v0.4 proposal

Owner's instructions: see "2026-11-24: Owner instruction" in `stages/00_design/output/decisions.md`.

## Where the last merge stopped

- `main` = `8458056` (pull request 35, the Braid text pin), CI green. Before it, `a165e1f` (33).
- A Kimi session had taken over on 2026-11-23 and stopped at its usage limit on 2026-11-24 at 19:39. Its state: M5a oracle frozen and pushed (`b098a23`, `oracle/m5a-draft`); the Stage E review of pull request 32 (M3 + M4a) nearly complete and uncommitted, with three mutations still running; M4b half-built and uncommitted, with debug prints in the frozen `conformance/tests/m4b/epochs.rs`; `docs/g3` uncommitted.
- Taken over: M4b committed as found without the debug prints (`m4b/build-kimi`, pushed); `docs/g3` committed (`docs/g3-package`, pushed). Two Opus agents finish the Stage E review (fresh reviewer) and M4b.
- Claim in Kimi's log not relied on: pull request 34 "reviewed". It is frozen anyway.

## Done

- `docs/pq-claims.md`, `docs/spec/proposals/v0.4-simplification.md`, `docs/review-packet.md`, `model/proposals/` (three ProVerif files, run and recorded), README "Parked", decisions, RESUME.
- C1 checked rather than assumed: it loses L1, L2, L3; C1a keeps them in the model.
- Independent review of the documents (Opus, read-only): reproduced all 57 model results; 6 wrong, 11 misleading, 3 missing. All applied. The largest: C2 does not close what was claimed and is withdrawn.
- Found while writing pq-claims: no P3 query has X25519 broken, and no classical-only healing query. An agent is writing them (`model/pq-agreement`).

## Status block

See the end of this file; updated at each checkpoint.

The owner later the same evening re-stated the standing maintainer mandate in chat: work to completion, pause only for human-only actions (credentials, billing, destructive or publishing actions, genuine product trade-offs), no unrequested features, keep repository memory.

### Later the same evening

- Merged: pull requests 36 (freeze, claims, v0.4 proposal, packet) and 37 (`aead::seal` removed). CI green on `main` at `24903ee`.
- M4b Stage D blocked on two units of its own oracle. A separate author found both to be oracle defects; erratum on `oracle/m4b-erratum`, `ORACLE_m4b` = `eea9a14`, accepted by the maintainer after reading the diff. It also tightens the power-loss unit: the fault at a commit's first mutation was skipped before. The unit now records a real limit: a power loss at the key destruction of a receipt's commit loses that one body (142 of 904 runs, as §7.4 and M2 allow).
- Post-quantum agreement, stolen-key and classical-healing queries are on `model/pq-agreement` and under independent review; not merged.
- Pull request 32: Stage E still running its gates; not merged.

## Status block (pause 2026-11-25, 00:20 EST): start here

The owner paused the work and asked for a fresh session. No agent is running. Nothing is committed only on this Mac. He has said in chat: no approval needed for everything, the pasted plan is guidance, finish the core, then offline bitcoin exchange with Blockstream technology (see "2026-11-24: Owner instruction" in `decisions.md`).

| Branch | Tip | State |
|---|---|---|
| `main` | see git | Pull requests 35, 36, 37 merged; 38 (model) and the pull request of this log are merged when their CI is green |
| `m3/build` (pull request 32, worktree `agent-a934fc6f6895b6250`) | `e40dab8` | Stage E: 63 mutations, 60 killed, 3 equivalent, 0 survive; expected PASS WITH FIXES (test-only). **Gates not run**; not merged |
| `m4b/build-kimi` (worktree `kimi-m4b-build`) | `ed9a9bb` | Stage D: m4b 53 of 53 at `422b9d5`, liveness depth 7 passed on the binary before the merge. **`make verify` killed partway; other suites not rerun; Stage E not done**; not merged |
| `oracle/m4b-erratum` | `1bde221` | Accepted, `ORACLE_m4b` = `eea9a14`; already merged into `m4b/build-kimi` |
| `model/pq-agreement` (pull request 38) | see git | Independent review applied; its pull request merges on green CI |
| `oracle/m5a-draft` | `b098a23` | Frozen, red by design. Not merged; waits for the C1a question |
| `s7/wallet-adapters` (pull request 34) | `f751619` | Parked |

Next steps, in order:

1. Read `stages/03_verify/output/rebuild_m3_review.md`, "Open at pause 2026-11-25", on `m3/build`. Run the list there (start: `make conformance MILESTONE=m3`, expect 76; then m4a 37, f0 47, heap scan, `conformance-list`, checklists to `done`, `make conformance-done`, `make verify`). Write `stages/02_build/loop/m3/gaming_checks.txt`. Verdict final, then merge pull request 32. Ruling owed: whether to mark the F0 checklist done.
2. On `m4b/build-kimi`: merge `main` (which then holds M3 and M4a, with `ORACLE_m3` re-frozen at `2d5651e`), then "Open at pause 2026-11-25" in `stages/02_build/loop/m4b/progress.md`. Rulings owed are listed there (the `conformance-list` time limit, plan N25, and the choices under "Choices that need a ruling"). Then Stage E for M4b in a separate Opus session (mutations per plan line 1205, acceptance line 1209, depth-8 run), then pull request and merge. `ratchet/legacy.rs` goes with it; the stale comments that name it are in F0-pinned files.
3. M5 waits for the cryptographer's answer to question 5 (C1a) in `docs/review-packet.md`. If the answer is not in hand, the independent work left is the 10,000-per-cell acceptance run, the §16 vectors and the Phase 1 whole-branch review.
4. After the core: the offline bitcoin exchange with Blockstream technology. Research and plan first; test keys and regtest only.

Parked for the owner: send the packet to the cryptographer (Wednesday 2026-11-25); the product target for flash life (five years at 1,000 frames a day is assumed); deletion of old branches and worktrees; whether a Kimi session may be used on this repository again (it stopped on its limit and wrote into the same branches).

Watch: this Mac ran at a load average of 90 to 170 from other work, so gates that take minutes took hours. Run long gates in the background, never poll.

Lessons: the maintainer's own decision on C2 was wrong and an independent review caught it the same evening; the first draft of three pq-claims rows overclaimed and was corrected. Review claim documents as if they were code.
