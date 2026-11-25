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
