# Status

Updated 2026-11-20. This file says where the work stands, so a fresh clone or a new session can continue without the chat history.

## Phase 0 (branch `phase0-foundations`, merged to `main` on 2026-11-18 as commit `57d1bd5`, pull request 1)

Plan: `docs/superpowers/plans/2026-11-17-cairn-phase0-foundations.md`. Roadmap: `docs/roadmap.md`.

| Task | State |
|---|---|
| 1 Repository, workspace, gate command | Complete and reviewed |
| 2a Specification lint (`scripts/check_spec.py`) | Complete and reviewed |
| 2b Threat model and wire specification v0.3 | Complete. Frozen at revision 5, SHA-256 `7dabdba89f5b9027a43c025f38df182abec2756a2fbcef8e68c3397ef007a5d9` (`stages/00_design/output/decisions.md`). Section 8 (state store) is provisional. The freeze was taken under the owner's pre-approval and awaits his explicit ratification before any merge to `main`. |
| 3 Symbolic model (ProVerif 2.05) | Complete and reviewed. Last clean `make model` run on `71f9e33`, MATCH, H2 and H2b false (`model/results.txt`). What the results do and do not show is bounded in `model/README.md` (for example one session in `healing.pv`, role-mixed pairing runs are one-off). |
| 4 `cairn-airtime` | Complete and reviewed |
| 5 `cairn-sim` | Complete and reviewed |
| 6 `cairn-chunk` | Complete and reviewed |
| 7 `cairn-primitives` | Complete and reviewed |
| Final whole-branch review | Done: `stages/03_verify/output/phase0_final_review.md`. Verdict: ready to merge with fixes; no critical issue, eight important ones. The fix wave addressed the gate, the hash choice in the primitives (SHA-256, as the specification uses), the frozen-file manifest and the written record. |
| Phase 0 exit verification | PASS on 2026-11-17, on a fresh clone at commit 60b6f60: `make verify` exit 0, `make model` exit 0 with both controls false, three deliberate breakages each caught. Verdict and its recorded deviations: `stages/03_verify/output/phase0_verdict.md`. The owner approved pull request 1 and it was merged on 2026-11-18; the controlling session records that merge as his approval of specification revision 5. |

## What has not run

Nothing has been on a radio. Nothing has been audited. The model's results are bounded as `model/README.md` says. The state store (§8) and the epoch-0 message chain are implemented and not yet reviewed. Nothing has been measured on a device or proven beyond the model's stated bounds.

## Phase 1: plan Tasks 1 to 8 are on `main`; Task 9 (the state store) is implemented on this branch

Plan: `docs/superpowers/plans/2026-11-18-cairn-phase1-protocol-core.md` (20 tasks). Tasks 1 to 8 are the `phase1-core` history merged to `main` as pull request 4 (`61aace5`). No pairing, message, ratchet or Braid code exists yet. The state store of §8 does: `crates/cairn-store`. It was written in one session, with the conformance tests in `conformance/tests/m1.rs` beside it. The build-down loop has still never run (the headless worker cannot authenticate; `stages/02_build/output/loop_setup.md`). A later session can still put Task 9 through the loop; the tests are the oracle.

| Plan task | State on 2026-11-18 |
|---|---|
| 3 Scripts and gate fixes | Complete: lint fixes (an H1 now ends a section; a dash-only table row is kept), model results copied only on MATCH, `scripts/r7_budget.py` recomputing the section 10.5 table, a bare-metal dependency check, clippy over the FrodoKEM feature. Reviewed at the standard tier, one fix round. |
| 4 `cairn-airtime` and `cairn-sim` fixes | Complete: duty cycle above 1,000,000 ppm rejected, an airtime sweep, `Channel::try_new` and `send_checked`, burst models at 20% and 40% loss. Reviewed at the standard tier. |
| 5 `cairn-chunk` fixes | Complete: `Chunker::chunk_at`, `ChunkError::Internal`, exact version pins. The reassembler deliberately keeps no decoder between rebuilds (memory bound). Reviewed at the standard tier, two fix rounds. |
| 2 Mechanical protection, loop runner, push gate | Built and reviewed. The runner has two ways to get a worker: `run` (a headless command, which cannot authenticate on the build machine today) and `prepare`/`judge`/`abandon` (the controlling session starts a standard-tier subagent in the clone the runner prepared; the runner alone decides keep or leave). A deep-tier adversarial review (twelve experiments) returned PASS WITH FIXES: one critical finding and five important ones, each reproduced. All were fixed (plan Tasks 2d and 2e) and the same reviewer re-ran its experiments against the fixed code: every bypass blocked, verdict READY for a first loop run under five rules for the controlling session (`stages/02_build/output/loop_setup.md`). The last five small findings were fixed and re-checked at the standard tier. **No loop has run and no real worker has been driven.** Limit that remains: worker and runner are the same operating-system user; the runner detects tampering through tripwires, it does not sandbox. Review: `stages/03_verify/output/runner_deep_review.md`. |
| 8 Conformance package and the specification table reader | Complete: `conformance/` (outside the workspace) with a reader that takes frame sizes, labels, failure IDs and state-table rows from the frozen specification and panics on anything unexpected; `make conformance`, `conformance-done`, `conformance-list`. Deep-tier review, one fix round (the reviewer split the failure table in a scratch copy and the first reader returned 27 of 46 rows with its test green). |
| 1 Specification revision 6 | Complete: the Braid header hash is the pinned library's `SHA3-256(ek_vector || ek_seed)`; the library gate is closed with the spike's facts; the pairing link's framing is defined at every moment. No frame total, label, failure row or state-table row changed. Deep-tier review by a separate session, FAIL then PASS after one fix round (`stages/03_verify/output/spec_r6_review.md`). **Adopted under a provisional ruling; the owner has not read or approved it and may reverse it** (`decisions.md`). |
| 6 Primitives | Complete: SHA-256 and SHA3-256, Ed25519 (strict) and ML-DSA-65 verification, incremental ML-KEM-768 over `libcrux-ml-kem` =0.0.11, derandomised key generation and encapsulation, `try_seal`, FrodoKEM-1344 through a vendored patched copy of `frodo-kem-rs` 0.9.2 building without the standard library, one-entropy-site check. Deep-tier review, two fix rounds (the first wrapper did not refuse a key vector that does not match its header). Compile-only for the bare-metal target: nothing ran on a RISC-V core. Two gate exceptions were added by ruling: a licence exception for `libloading` (ISC) and an ignore of advisory `RUSTSEC-2026-0173` (an unmaintained build-time helper). On 2026-11-20 the owner delegated the `unsafe` question: the configuration Cairn builds no longer contains `unsafe` (`decisions.md`). |
| 7 Model follow-up (absorb queue, two Braid epochs) | Complete: `model/healing_queue.pv`, `make model-phase1` (MATCH; 354 s on the controlling session's run). Deep-tier review PASS WITH FIXES (wording only), reproduced every verdict and added four mutations. The two findings were decided on 2026-11-20, delegated by the owner (`decisions.md`): the threat model now says a forged absorb flag is not detected, and the queue holds at most two keys, with a halt on a third. The model reduction was not changed and was not re-run. |
| 0 | Decisions D3 to D6 stand as provisional rulings (`decisions.md`); the owner may reverse each. |
| 9 `cairn-store` (§8) | Implemented 2026-11-20 on pull request 5, not run through the loop. A fresh-eyes pass wiped key copies made while reclaiming a sector and on drop of the in-memory medium, and draws the next wrapping key only after the generation is known to fit. A torn destroy of a superseded key leaves none of that key in the dump after boot. Conformance tests are `conformance/tests/m1.rs`. The 40-commit power-loss test is `crates/cairn-store/tests/power.rs`. Open choices are listed below. The repository has no GitHub Actions workflow, so pull request 5 has no CI checks to fail or pass. |
| 10 message chain (§3, §4.2, §7.1 to §7.5, §12) | Implemented on the branch stacked on pull request 5. Labels, failure ids, profiles, the generic combiner, frame codecs, send and receive chains, skipped keys, and an epoch-0 session that sends and receives DATA through the store. Commit happens before the frame or the body is returned. Resync rules (§7.6) and the ratchet machine (§9) are not started. |
| 11 resync (§7.6) | Implemented on the branch stacked on the rulings pull request. Send rules (a) to (g), the cap, the receiver window, the reply limiter and M-07. `Session::take_resync` commits before returning a frame. `Session::send` still returns DATA only, so the epoch-0 tests stay valid; the node is what calls `take_resync` first. |
| 12 classical ratchet (§9) | Wired into `Session::establish_ratcheted`, `send`, and `recv`. The 33rd frame is a DATA_RK proposal; the peer delivers it and the reply opens under the new epoch. The absorb queue still holds at most two keys. `Session::establish` without an X25519 seed is unchanged. Not reviewed. |
| 13 ML-KEM Braid (§10) | Authenticator, one lossless epoch, and a chunked exchange are implemented. Both queues end with the same confirmed output key. A bad header MAC is B-02 and a bad ciphertext MAC is B-04. Carrier allowances and the session hook are not wired yet. Not reviewed. |
| 14 | Not started. The `unsafe` ruling is in (`decisions.md`, 2026-11-20): the `frodo1344shake` build forbids `unsafe`. No `CLAUDE.md` exception. Pairing may use that configuration. |
| 15 to 19 | Not started. |

`make verify`, `make conformance-done` and `make model-phase1` exit 0 at the branch head (run by the controlling session on 2026-11-18 after merging the runner fixes and Task 7). The deep-tier review of Tasks 3 to 5 is part of the Phase 1 whole-branch review (plan Task 19). The execution ledger is `.superpowers/sdd/2026-11-18-cairn-phase1-protocol-core/progress.md` (git-ignored, in the working copy).

| Gate from Phase 0 | State on 2026-11-18 |
|---|---|
| Specification revision 5 ratified | Closed by the merge of pull request 1 |
| Incremental ML-KEM library spike (specification section 10.1) | Done. `libcrux-ml-kem` 0.0.11 builds without the standard library for the bare-metal target and passes NIST ACVP vectors and a cross-check against RustCrypto `ml-kem` (`spikes/incremental-mlkem/RESULT.md`). Finding: the header hash the library carries is `SHA3-256(ek_vector || ek_seed)`, not the order the specification and the Braid text state; a revision 6 must correct it before any Braid code (plan Task 1). One licence decision is open (`libloading`, ISC, on a build path that is never built for the target). |
| FrodoKEM-1344 without the standard library | Spike done (`spikes/frodo-nostd/RESULT.md`): a five-file patch of the pinned crate builds for the bare-metal target and passes the known-answer record; about 130 KB of heap per operation on the host. The owner chose option 1 on 2026-11-18: FrodoKEM stays on the node through the patched copy (`decisions.md`). |
| Role-mixed pairing models, longer budget | Re-run with a three-hour budget per file: P2a, P2b and P3 in both modes hold with each device in both roles, checker verdict MATCH, 23 minutes in all. Results in `model/results_roles.txt` and `model/README.md` ("Role-mixed runs"). Attempts against attacker devices remain single-orientation. |
| Mechanical protection stronger than the hash manifest | Built as plan Task 2 (see the table above); open until its deep-tier review. |
| Reticulum profile cannot be simulated | Planned as Task 4: profiles without a LoRa PHY are simulated without the 255-byte limit and without airtime. |

Found while planning, not in the Phase 0 list: pairing needs Ed25519 and ML-DSA-65 signature verification on the node (specification sections 5 and 6.4) and SHA3-256 (section 10.3); no library for them is chosen yet (plan Task 6, dependency gate). The specification does not say how a frame is delimited on the pairing link after pairing completes (plan Task 1).

## Waiting for the owner

Rulings taken on his behalf that he may reverse (`decisions.md`): specification revision 6; the licence exception and the advisory ignore in `deny.toml`; the signature and SHA-3 libraries; strict Ed25519 verification; the loop's external-worker mode and budget numbers. Decided on 2026-11-20 under his delegation, and reversible the same way: the absorb queue holds at most two keys and a third key halts the session; a forged absorb flag is not claimed to be detected; the vendored FrodoKEM configuration Cairn builds has no `unsafe`. Still his: asking the upstream crate to take the patch; a static FrodoKEM key per device; signing the `claude` command line in again if the loop should use headless workers. The hardening plan is `docs/security-hardening.md`. Continuous integration is `.github/workflows/verify.yml` (pull request 9 against `main`, and the same file on the stacked branches): `make verify` and `make push-check` on every pull request and on `main`. The first run did not start: GitHub reported that recent account payments have failed or the spending limit needs to be raised. The workflow file itself was accepted. Miri is pinned to nightly-2026-11-18 (Rust 1.102.0-nightly, 59cbdee2e). Under that toolchain the store's `decode_fuzz` test and all 23 tests in `crates/cairn-store/tests/store.rs` passed. ProVerif 2.05 was re-run on 2026-11-20: `make model` MATCH and `make model-phase1` MATCH (430.9 s). The true and false values did not change, so the expected files were not edited. `model/results.txt` and `model/results_phase1.txt` record the new timings.

### Choices made while implementing the store (Task 9)

§8 fixes the record frame, the slot frame, the ratchet and the commit and boot order. It does not fix the bytes inside a record. The following are reversible; the wire format does not depend on them. They are specified in `crates/cairn-store/README.md`.

1. Global-record plaintext: version byte, then 64 rows of status and fingerprint, then a `u16` length and the settings. Empty rows are status 0 and 32 zero fingerprint bytes. Status codes are 1 pending, 2 paired, 3 halted, 4 lost. The row index is the session index, so the record id is not stored again.
2. Hot-record plaintext: a 46-byte envelope (version, cold slot, cold generation, cold key, hot length) then the caller's hot bytes. The cold record's plaintext is the caller's bytes. The first cold generation is 0.
3. Settings longer than 65535 bytes are `Parse`. Creating a session with status lost, or with a fingerprint already in the table, is refused (`Parse`, `SessionExists`).
4. Two different valid keys for one generation, or two slots of one generation that open to different plaintexts, are not loadable. For the global record that is `Lost`. A session whose cold record does not open is marked lost; the other sessions continue.
5. A global record that opens but does not parse is `Parse` and is not committed (S-02). The same failure of a hot record marks that session lost and boot continues.
6. Power loss is always `Medium(PowerLoss)`, including during boot, so the in-memory medium can be rebooted. Any other failure of the boot commit is `BootCommit` (S-04). `format` and `boot` drop the medium on error; `format_keeping` and `boot_keeping` return it, because the in-memory medium is the flash rather than a handle to it.
7. The "boot succeeds, no session lost" property holds after `format` has returned. A power loss while the first global record is not yet durable is S-01: nothing was stored. That is the only power-loss point at which boot returns `Lost`.
8. `commit.rs`, `boot.rs` and `mem.rs` are over the plan's 400-line aim. The reason is in the crate README: each is one procedure, and splitting it would hide the order.

## How to check

`make verify` runs formatting, lints, tests, the bare-metal build, the licence, advisory, ban and source check, the Python tests, the specification lint and the frozen-file hash check. `make model` runs ProVerif (about 17 minutes); on the build machine ProVerif is installed through opam, see `model/README.md`. `make model-roles` runs the four role-mixed pairing files (not part of `make model`). The spike crates have their own commands in their `RESULT.md` files.

## Long plan from 2026-11-20

The owner adopted the strategy report's order: finish and harden the Phase 1 core, then simulate one session over two carriers, then draft specification v0.4 for the internet, and only then write an internet carrier. v0.3 stays frozen. No internet code exists. Delegated defaults, all reversible, are in `decisions.md` ("Internet plan, delegated defaults"): Reticulum stays optional and later, suite 2 with HQC is not started, remote pairing will be a v0.4 draft with remote SAS first, and the Phase 3 mesh is still not chosen.

## Decisions waiting for the owner

See `docs/roadmap.md` ("Decisions for Bobby") and `stages/00_design/output/decisions.md`. The four choices in the strategy report's "Decisions for Bobby" now have delegated defaults, recorded in that log. He can reverse each one.
