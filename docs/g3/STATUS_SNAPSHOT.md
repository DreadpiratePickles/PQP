# Status snapshot, 2026-11-24

The live page is [docs/status.md](../../docs/status.md); this snapshot is
the picture at G3 packaging time.

## Update, 2026-11-26

On `P=QP` (commit `daa0fea`): M7 merged, with ruling R7-C7 built (a RESYNC overtaken by data of its own block is recognised; question 6 of the packet asks whether that is sound). `make accept-smoke` passes all 800 conversations, seed 4008 included, and runs in CI. Also merged: the store fixes (U7), regression tests for a capped sender (U4), and the persistent outbox `cairn-delivery` (U6, ruling R7-C9). Authenticated capabilities (U5) are in design. Each was reviewed by separate AI sessions only; no human cryptographer has seen any of it. The hashes in [ARTIFACTS.md](ARTIFACTS.md) are over `daa0fea`.

## Update, 2026-11-25

Since this snapshot: M3 and M4a merged (pull request 32) and M4b merged
(pull request 40), each PASS WITH FIXES from a separate AI session. M7,
the node on ratcheting sessions, is in progress on `pqp/u2-m7`; its first
review failed and fixes are under way. `make accept-smoke` fails one of
800 conversations (seed 4008). Ruling R7-C7 (proposal C7) is written on
`pqp/u2-m7`, not merged, not yet in code. The published Braid stays the
reference design and C1a is an experiment (ruling 3 of 2026-11-25). Work
now integrates on the branch `P=QP`. Section 4 of
[the review packet](../review-packet.md) is the current summary; the
lines below are kept as written on 2026-11-24.

## On `main` (each line checked by a separate AI session; none reviewed
by a human cryptographer; nothing audited; nothing run on a radio)

- Phase 0: repository, spec lint, threat model, spec v0.3, ProVerif
  model, and the airtime/sim/chunk/primitives crates.
- Store fixes and R7-40 (PR 17/22); pairing, node, provisioning, the
  simulated demo and `make accept` (PR 23, S1); the key registry
  contract and gossip client, local anvil only (PR 25, S6); the
  wallet-link core — protocol, ferry, minimal BIP-174 validation, signer
  state machine (PR 26/27, S7a); the F0 foundation — one persisted
  state, single commit then release, strict codec v2 (PR 28).
- Wallet-link core and registry are labelled on every page: test keys
  and regtest only, not for real funds; the contract is unaudited (G5).

## In flight

- M3 resync rebuild + M4a pure ratchet (PR 32): Stage E review
  2026-11-24; mutation sweep of 42 edits in progress.
- M4b ratchet wired to the session: Stage D, on the M3/M4a tip with the
  oracle frozen.
- M5a Braid oracle: draft in progress. M5b Braid build: not started.
- S7b wallet adapters (QR/UR, USB/BLE) + desktop demo: PR 34 green,
  queued behind M3/M4a and M4b per the checkpoint order.

## Not built

- Internet carrier (S5) and specification v0.4.
- The 10,000-per-cell acceptance run (current `make accept` is 2,000).
- Section 16 protocol test vectors and the held-out suite.
- The Phase 1 whole-branch review. No human cryptographer review (G3),
  no audit (G5), nothing run on a radio.

## Known spec/code gaps an AI review has already noticed

(Kept honest here so the cryptographer hears them from us first.)

- §7.6's literal text permits a resync entry to be used twice (open
  question 3); the rebuild follows the revision 7 ruling.
- The §6.3 SAS argument is not proven by the model (open question 4).
- The forged-absorb-flag residual risk is stated, not eliminated (open
  question 2).
- Specification revision 6 is provisionally adopted; the owner has not
  ratified it.
- The store fixes merged without a fresh verdict (recorded above).
