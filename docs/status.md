# Status

Updated 2026-11-26.

The statement of where the work stands is the status table in the [README](../README.md#status). This page holds the detail behind it: which plan task produced what, what was checked and by whom, and what is waiting for the owner. It does not restate the table.

Every "checked" below means checked by an AI model session separate from the session that wrote the work. No human cryptographer has reviewed anything here. Nothing has been audited. Nothing has run on a radio.

Commit ids are those of the public history. Dated records quote the ids from before the rewrite of 2026-11-21; the map is in [history-rewrite-2026-11-21.md](history-rewrite-2026-11-21.md).

## Phase 0: on `main`

Merged on 2026-11-18 (merge commit `258c39a`). Plan: `docs/superpowers/plans/2026-11-17-cairn-phase0-foundations.md`.

| Task | State |
|---|---|
| 1 Repository, workspace, gate command | Complete. Checked by a separate AI session. |
| 2a Specification lint (`scripts/check_spec.py`) | Complete. Checked by a separate AI session. |
| 2b Threat model and wire specification v0.3 | Complete. Revision 5 was frozen during Phase 0 and the merge of Phase 0 is recorded as the owner's ratification of it. The text in the tree is now revision 6 (see Phase 1, Task 1). Section 8 (state store) is provisional. |
| 3 Symbolic model (ProVerif 2.05) | Complete. Checked by a separate AI session. `make model` last matched its expected file on 2026-11-20, with the controls H2 and H2b false. What the results do and do not show is in `model/README.md`. |
| 4 `cairn-airtime`, 5 `cairn-sim`, 6 `cairn-chunk`, 7 `cairn-primitives` | Complete. Each checked by a separate AI session. |
| Whole-branch check | `stages/03_verify/output/phase0_final_review.md`: ready to merge with fixes, no critical issue, eight important ones. A fix round followed. |
| Exit check | `stages/03_verify/output/phase0_verdict.md`: PASS on 2026-11-17 on a fresh clone at commit `ab7abc8`. `make verify` exit 0, `make model` exit 0, three deliberate breakages each caught. |

## Phase 1: Tasks 1 to 8 done, Tasks 9 to 13 failed review (store and message-chain fixes and the F0 foundation on `main`; resync and the classical ratchet rebuilt, the node on the ratchet with its review open, the Braid still to be rebuilt), pairing and the node built, the rest not started

Plan: `docs/superpowers/plans/2026-11-18-cairn-phase1-protocol-core.md` (20 tasks). Tasks 1 to 8 were merged to `main` on 2026-11-18 (merge commit `8b1b7b0`).

### Tasks 1 to 8 (on `main`)

| Plan task | State |
|---|---|
| 1 Specification revision 6 | Complete. The Braid header hash is the pinned library's `SHA3-256(ek_vector || ek_seed)`; the library gate is closed with the spike's facts; the pairing link's framing is defined. No frame total, label, failure row or state-table row changed. A separate AI session returned FAIL, then PASS after one fix round (`stages/03_verify/output/spec_r6_review.md`). **Adopted under a provisional ruling. The owner has not read or approved revision 6 and may reverse it** (`decisions.md`). |
| 2 Protected files, loop runner, push gate | Built. A separate AI session ran twelve bypass experiments, found one critical and five important problems, and re-ran its experiments after the fixes (`stages/03_verify/output/runner_deep_review.md`). The runner has not been used: no loop has run on real work. The runner detects tampering through tripwires; it does not sandbox the worker. |
| 3 Scripts and gate fixes | Complete: lint fixes, model results copied only on a match, `scripts/r7_budget.py` recomputing the §10.5 table, a bare-metal dependency check, clippy over the FrodoKEM feature. |
| 4 `cairn-airtime` and `cairn-sim` fixes | Complete: duty cycle above 1,000,000 ppm rejected, an airtime sweep, `Channel::try_new` and `send_checked`, burst models at 20% and 40% loss. |
| 5 `cairn-chunk` fixes | Complete: `Chunker::chunk_at`, `ChunkError::Internal`, exact version pins. |
| 6 Primitives | Complete: SHA-256 and SHA3-256, Ed25519 (strict) and ML-DSA-65 verification, incremental ML-KEM-768 over `libcrux-ml-kem` 0.0.11, derandomised key generation and encapsulation, `try_seal`, FrodoKEM-1344 through a vendored patched copy of `frodo-kem-rs` 0.9.2 that builds without the standard library. Compile-only for the bare-metal target: nothing ran on a RISC-V core. Two gate exceptions were added by an AI session's ruling on the owner's behalf: a licence exception for `libloading` (ISC) and an ignore of advisory `RUSTSEC-2026-0173`. The configuration Cairn builds contains no `unsafe` (`decisions.md`, 2026-11-20). |
| 7 Model follow-up (absorb queue, two Braid epochs) | Complete: `model/healing_queue.pv`, `make model-phase1`. It matched its expected file on 2026-11-21. Two findings from its check were decided on 2026-11-20 under the owner's delegation: the threat model says a forged absorb flag is not detected, and the queue holds at most two keys, with a halt on a third. |
| 8 Conformance package | Complete: `conformance/` with a reader that takes frame sizes, labels, failure IDs and state-table rows from the specification file. |

### Tasks 9 to 13 (all failed review on 2026-11-21)

These five units were written by a Cursor agent in single sessions, without the plan's milestone procedure: no tests written first by someone else, and no review at the time. On 2026-11-21 each was reviewed by a separate AI session with mutation testing. Every verdict is FAIL. Earlier versions of this page described these units as implemented, and one verdict found a line here unsupported by the code.

| Plan task | Verdict | What held | What did not |
|---|---|---|---|
| 9 State store, §8 (`crates/cairn-store`) | FAIL: 1 critical, 6 important, 8 minor. [m1_store_review.md](../stages/03_verify/output/m1_store_review.md) | Record and slot framing, associated data, the key ratchet, commit order and the boot rule match §8. No wrapping key or generation was sealed twice in any run. No panic across 3,000 boots of a hostile medium. | A deleted session's wrapping key can survive later boots after power losses. 7 of 25 mutations pass both test suites. |
| 10 Message chain, §3, §4.2, §7.1 to §7.5, §12 (`crates/cairn-core`) | FAIL: no critical finding inside the unit, 7 important, 9 minor. [m2_message_chain_review.md](../stages/03_verify/output/m2_message_chain_review.md) | The §7.2 derivation matches an independent derivation for 70 frames. The commit came before release at every injected power-loss point on DATA send and receive. No entry was reused after a reboot. | Skipped keys are stored and never looked up. An unknown-tag frame changes state. No send cap on user frames. A halted session still delivers. 11 of 22 mutations pass. |
| 11 Resync, §7.6 | FAIL: 6 critical, 9 important, 6 minor. [m3_resync_review.md](../stages/03_verify/output/m3_resync_review.md) | The pure helpers (entry derivation, cap arithmetic, the limiter's schedule under a well-behaved clock) match §7.6. | The session does not apply the send cap. The receiver window does not follow the chain or the epoch. No resync state is stored. Three paths reuse a resync entry. 10 of 18 mutations pass. No conformance tests. |
| 12 Classical ratchet, §9 | FAIL: 3 critical, 5 important, 6 minor. [m4_ratchet_review.md](../stages/03_verify/output/m4_ratchet_review.md) | The §9.1 derivations match the text and both sides agree over three steps with an absorption. The absorb queue holds two keys and refuses a third. | A repeated proposal halts the receiver for good. No ratchet state is stored. A stale key can replace a later sending chain. The absorb queue is not connected to the session. 13 of 18 mutations pass. No conformance tests. |
| 13 ML-KEM Braid, §10 | FAIL: 5 critical, 11 important, 6 minor. [m5_braid_review.md](../stages/03_verify/output/m5_braid_review.md) | The authenticator arithmetic matches the Braid text. B-02, B-03 and B-04 halt. | The state machine is not the §10.3 machine: one epoch only, no parity chunks, chunks and ACKs of any epoch accepted in any state, nothing stored, no connection to the session. 14 of 17 mutations pass. No conformance tests. |

One finding is against the specification text and not only the code: one of the resync entry-reuse paths is permitted by the literal wording of §7.6 and needs a ruling.

What happened since, and what happens next (the paragraph that follows is the 2026-11-21 text, kept for the record; the section "Since 2026-11-21" below is current): the store and message-chain findings are being fixed, with the reviewers' experiments as the failing tests. Resync, the ratchet and the Braid are being rebuilt test-first under the plan's procedure. Each fix gets a fresh review that re-runs the mutations. Tasks 9 to 13 are on `main` as work in progress since the first checkpoint merge (pull request 10); that is for safekeeping and visibility and is not a statement that they work. The message-chain fixes were verified as pass with fixes (`stages/03_verify/output/m2_fix_review.md`). The store fixes are on `fix/m1-store`, not yet verified. The rulings the fixes and rebuilds follow are `stages/00_design/output/revision7_rulings.md`.

### Since 2026-11-21: merged to `main`

Every item below was checked by a separate AI session, never by a human cryptographer, and none has been audited or run on a radio.

| Pull request | What is on `main` | What it does not do |
|---|---|---|
| 17 (S0) and 22 | The store fixes and R7-40 (a failed create poisons the store). | No fresh review verdict on the store fixes is recorded. |
| 23 (S1) | Pairing (certificates and handshake), the node, provisioning, the simulated two-device demo and `make accept` ([cairn-accept](../crates/cairn-accept/README.md)). Its review's blocking finding is fixed. | As merged: epoch 0 only, no ratchet healing (the M7 slice below changed that). No Braid, a test phone, no radio. The 10,000-per-cell acceptance run is not done; `make accept` is 2,000 conversations per cell. Since R7-C8 (2026-11-28 run of `make accept-smoke`): 600 of 800 conversations stay connected after pairing and finish the capability exchange over the open pairing link with no K-09 refusal; 200 of 800 part early and exchange by carrier. Before, all 800 exchanged over the lossy channel and 20,795 sends were refused (now 3,485). The link is lossless and held open for three ticks only; no security claim. |
| 25 (S6) | The key registry: an EVM-generic contract in [registry/](../registry/README.md) (Foundry, local anvil only) and the `no_std` checkpoint-gossip client [cairn-registry](../crates/cairn-registry/README.md) with split-view detection. The contract checks no signature and accepts entries from anyone; clients verify both signatures off chain and ignore forged entries, so the contract does not enforce that only the key holder publishes. Execution gas is 85,164 for a first publish and 36,864 for later ones; a whole transaction is about 158k because of the EIP-7623 calldata floor. | **Unaudited (gate G5) and never deployed**, testnet included. No chain chosen. Its labels are not in spec v0.3. No security claim. |
| 26 and 27 (S7a) | The core of the wallet link, [cairn-wallet-link](../crates/cairn-wallet-link/README.md): protocol, a ferry with ack and retransmit bound to the session, minimal BIP-174 validation, and a signer state machine (P2WPKH, SIGHASH_ALL, BIP-143). | **Unreviewed by a human cryptographer (gate G3), unaudited, test keys and regtest only, not for real funds.** The QR/UR and USB/BLE adapters and the desktop demo are not built (S7b, in progress). |
| 28 (F0) | The foundation of the Phase 1 rebuild: one persisted state, a single commit then release, strict codec v2. It followed a re-frozen oracle and a separate AI review round whose findings were fixed. | It is the base for the rebuilds, not the rebuilds. |
| 30 | Faster CI (an optimised test profile with safety checks kept on). | |
| 32 (M3 and M4a) | The resync rebuild (§7.6), tested by 76 conformance units, and the classical ratchet's pure state machine (§9.2), 37 units. The Stage E review ([rebuild_m3_review.md](../stages/03_verify/output/rebuild_m3_review.md)) is PASS WITH FIXES (2026-11-25): 63 mutations, 60 killed, 3 shown equivalent; they found five places where the tests did not constrain the code, and a unit was added for each. | The ratchet is not connected to the session (M4b): a session made by `establish_full` still refuses to send a message. Resync has been run in classical epoch 0 only. The exhaustive liveness search is bounded (8 moves from 11 start states, scaled constants). No ProVerif model covers §7.6. **`make accept-smoke` fails since this pull request** (2026-11-25): 1 of 800 conversations, 40% bursty loss, seed 4008, `ProbeNotDelivered`; 0 of 800 at `51fc138`, before it. The run was not among the gates of the merge. Finding M7-F1, fixed by ruling R7-C7 (branch `pqp/c7-build`, below). |
| 40 (M4b) | The classical ratchet connected to the session (§9): epochs, retention, LIMIT, halts, power loss at every storage write; 54 conformance units. Stage E review ([rebuild_m4b_review.md](../stages/03_verify/output/rebuild_m4b_review.md)): PASS WITH FIXES, tests only; 95 mutations, 93 killed by the review and two more by the heap tests added after it; a depth-8 liveness search of 7,598,312 states agreed with the reference model. | As merged, the node did not use it (the M7 slice does). No Braid key is ever absorbed (M5). A power loss at the key destruction of a receipt's commit can lose that one body, as §7.4 allows. The searches are bounded, with scaled constants. |
| M7 slice, branch `m7/node-ratchet` | `Node` makes, loads and runs the sessions of `establish_full`: the classical ratchet steps in the demo and in `make accept`, whose checker counts steps and fails a conversation long enough to step that never does. A stored session without a ratchet is refused at boot and kept. The legacy epoch-0 session calls are compiled only for tests (`test-hooks`). | **AI-reviewed only, no human cryptographer; no Braid; no radio.** The slice review ([m7_slice_review.md](../stages/03_verify/output/m7_slice_review.md)) is PASS WITH FIXES: two gate gaps and four low findings, whose fixes are on branch `pqp/m7s-fixes`. No Braid key is ever absorbed (M5). CHUNK and ACK frames are dropped. Before R7-C7, `make accept-smoke` failed 1 of 800 conversations (40% bursty loss, seed 4008): the delivery probe after the drain, because the radio swapped each RESYNC with the message after it (finding M7-F1; the same seed failed at `2d44889`, before the slice). Fixed by ruling R7-C7 (next row): the slice review measured 0 of 800 at `f81bd91`. `make verify` runs the cairn-core tests and clippy with `pairing,test-hooks` as well (M7R-5), so the tests of the legacy calls are gated. |
| C7 build, branch `pqp/c7-build` | Ruling R7-C7, adopted before the cryptographer's answer: line 604 read with w = max(b, r + 1), so a RESYNC overtaken by data of its own block is accepted and moves no position, and rule (g) does not act on a report older than the one already acted on. Fixes finding M7-F1. The `overtaken` classification of `cairn-accept` is removed: every conversation either delivers or is a violation. Built against the frozen C7 oracle (12 units), which a separate AI session reviewed. | **Built and reviewed by AI sessions only, no human cryptographer.** The question stays in the review packet for the cryptographer; v0.3 is not edited. The C7 search covers epoch 0 and the pure functions only. Not merged. |
| U4, branch `pqp/u4-capped-driver` | Tests only, for assessment finding F2 (a capped sender had no node driver). F2 was found on `main`; on `P=QP` the M7 slice had already made `Node::tick` poll every Paired session and ask a capped one for its byte-identical RESYNC once per `capped_resync_gap_ms`. `crates/cairn-core/tests/u4_capped_driver.rs` (11 tests) reaches the cap by real traffic (I sends until `Capped` while every frame of R is lost) and checks that `tick` and the carrier alone release it: after a lost announcement, lost retransmissions, lost replies (within the reply limiter's schedule of line 606), reboots while capped (fresh-RESYNC headroom spent, timer restarted), a peer reboot, a timer that went back, and two capped parties; no data frame while capped, one frame per gap and no writes for the copies, nothing from idle sessions. No code changed. | **AI-written and AI-checked only; no human cryptographer.** All 11 passed before any change, so they are controls against a regression to F2, not a demonstration of a fix. Bodies refused at the cap are still lost (no outbox: U6). `cairn-accept` conversations (20 to 120 messages) never reach the cap (7,648 frames here), and its drain still reboots both nodes when a probe is refused; no acceptance cell reaches the cap. |
| C9 build (U6), branch `pqp/c9-build` | Ruling R7-C9: the persistent outbox, crate [cairn-delivery](../crates/cairn-delivery/README.md), and six narrow holder methods on `Node` that draw from its checked entropy source and refuse while the RNG test has failed. Built against the frozen C9 oracle (`ORACLE_c9` = `de0e8cd`, 21 units, reviewed by a separate AI session with a delta round); all 21 pass. Extra tests: the outbox heap scans in `conformance/tests/m2_heap_scan.rs`, the sizing rule (`crates/cairn-delivery/tests/sizing.rs`), the holder gates (`crates/cairn-core/tests/holder_rng.rs`). P10 added to `docs/pq-claims.md` and the threat model's residual risk 11. | **AI-written and AI-checked only; no human cryptographer; the build has no independent review yet.** Not merged. Bodies of queued and not-sent messages are readable from a seized device (P10), and a rolled-back entry is delivered twice (P7). The build review (`stages/03_verify/output/c9_build_review.md`, PASS WITH FIXES) is addressed on the same branch: the sizing rule is now `sectors >= capacity + 5` (C9B-1), shown on the in-memory medium only. The region's size is checked only when the platform declares its geometry; making the declaration mandatory (C9B-2) would break the frozen C9 oracle and waits for the controller. The boot order of item 9 departs from line 602 (a) and is an owner item. No radio; `cairn-accept` does not use the outbox. |

### Tasks 14 to 20: what is not built

- The independent review of the node on ratcheting sessions (M7 slice), and the M5 ML-KEM Braid.
- The internet carrier (S5) and specification v0.4.
- The wallet link's QR/UR and USB/BLE adapters and the desktop demo (S7b, in progress).
- The 10,000-per-cell acceptance run, the section 16 protocol test vectors and the held-out suite.
- The Phase 1 whole-branch review. No human cryptographer review (G3), no audit (G5), nothing run on a radio.

## Continuous integration

`.github/workflows/verify.yml` runs `make verify` and `make push-check` on every pull request and on pushes to `main`. On 2026-11-21, after the repository became public, it ran on the nine open pull requests and every run ended in failure. The cause: `make verify` passed, and `make push-check` then failed because the checkout was shallow, so the four recorded false positives appeared under a commit id that `.gitleaksignore` cannot list. The working branch (pull request 10) checks out the full history.

The workflow is now on `main` and runs on pull requests and pushes to `main`. Pull request 30 sped it up with an optimised test profile (opt-level 2, safety checks kept on); earlier runs of the S1 pairing tests had taken about 35 minutes (the supervisor's note in `docs/sessions/2026-11-22-speedrun.md`).

Run locally on 2026-11-21 on the working branch: every line of `make verify` exit 0 (run one at a time, `cargo deny` in offline mode), `make conformance-done` exit 0, `make push-check` exit 0, `make model-phase1` exit 0 with every query matching its expected value.

## Other checks that have run

- Miri, on the pinned nightly `nightly-2026-11-18` (the 1.99.1 channel does not ship Miri): the store's `decode_fuzz` test and the 23 tests in `crates/cairn-store/tests/store.rs` passed.
- Role-mixed pairing models (`make model-roles`): P2a, P2b and P3 in both modes hold with each device in both roles (`model/results_roles.txt`). Attempts against attacker devices remain single-orientation.
- Spikes: `spikes/incremental-mlkem/RESULT.md` and `spikes/frodo-nostd/RESULT.md`.

## Waiting for the owner

Rulings an AI session took on his behalf, each of which he may reverse (`stages/00_design/output/decisions.md`): specification revision 6; the licence exception and the advisory ignore in `deny.toml`; the signature and SHA-3 libraries; strict Ed25519 verification; the loop's worker mode and budget numbers. Decided on 2026-11-20 under his delegation, and reversible the same way: the absorb queue holds at most two keys and a third key halts the session; a forged absorb flag is not claimed to be detected; the vendored FrodoKEM configuration Cairn builds has no `unsafe`.

Still his alone: reading and ratifying revision 6; asking the upstream `frodo-kem-rs` author to look at the patch; a static FrodoKEM key per device; the first mesh for Phase 3; the project's name.

## Choices made while implementing the store (Task 9)

§8 fixes the record frame, the slot frame, the ratchet and the commit and boot order. It does not fix the bytes inside a record. The following are reversible; the wire format does not depend on them. They are specified in `crates/cairn-store/README.md`, and the store review comments on each.

1. Global-record plaintext: version byte, then 64 rows of status and fingerprint, then a `u16` length and the settings. Empty rows are status 0 and 32 zero fingerprint bytes. Status codes are 1 pending, 2 paired, 3 halted, 4 lost. The row index is the session index, so the record id is not stored again.
2. Hot-record plaintext: a 46-byte envelope (version, cold slot, cold generation, cold key, hot length) then the caller's hot bytes. The cold record's plaintext is the caller's bytes. The first cold generation is 0.
3. Settings longer than 65535 bytes are `Parse`. Creating a session with status lost, or with a fingerprint already in the table, is refused (`Parse`, `SessionExists`).
4. Two different valid keys for one generation, or two slots of one generation that open to different plaintexts, are not loadable. For the global record that is `Lost`. A session whose cold record does not open is marked lost; the other sessions continue.
5. A global record that opens but does not parse is `Parse` and is not committed (S-02). The same failure of a hot record marks that session lost and boot continues.
6. Power loss is always `Medium(PowerLoss)`, including during boot, so the in-memory medium can be rebooted. Any other failure of the boot commit is `BootCommit` (S-04). `format` and `boot` drop the medium on error; `format_keeping` and `boot_keeping` return it, because the in-memory medium is the flash rather than a handle to it.
7. The "boot succeeds, no session lost" property is intended to hold after `format` has returned. A power loss while the first global record is not yet durable is S-01: nothing was stored. The store review found that a power loss during `format` can leave a medium that can neither boot nor be formatted (its finding M1-F5).
8. `commit.rs`, `boot.rs` and `mem.rs` are over the plan's 400-line aim. The reason is in the crate README.

## Internet carrier

Not built, and not in specification v0.3. The order adopted on 2026-11-20: finish and harden the Phase 1 core, simulate one session over two carriers, draft a specification v0.4 with model queries, and only then write an internet carrier. The delegated defaults are in `decisions.md` ("Internet plan, delegated defaults"). Research: `research_notes/Adoption and internet reach/internet_carrier.md`.

## How to check

See "Try it" in the [README](../README.md#try-it).
