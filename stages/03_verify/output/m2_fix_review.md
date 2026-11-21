# Milestone M2 fix round: independent verification

**Verdict: PASS WITH FIXES**

Reviewed: branch `fix/m2-message-chain` at `858d37a` against its merge base `ecbbd7b` (`origin/claude/phase1-takeover-review`), 16 commits, 17 files. Read in full: the diff, every changed source file, every new test, the first verdict `stages/03_verify/output/m2_message_chain_review.md`, specification §1, §2, §7.1 to §7.7, §12, §13 and plan Task 10. Date 2026-11-21. The verifier wrote none of the code, the fixes or the first review. Nothing was committed, pushed, merged or installed; no command touched the network.

Fixes required before M2 is called done (none is a change to the receive or send logic of this branch):

1. **M2R-1** must be recorded as a known gap in `crates/cairn-core/README.md` and carried into the resync rebuild as a blocking item: with the cap now enforced on user frames and `A` held in RAM only, a sender past block 239 can send nothing after a reboot.
2. **The gate is red on this branch.** `cargo test --workspace --locked` exits 101 because `review_m2.rs` holds two proofs that this milestone cannot make pass (`e14`, resync; `e16`, waiting for a ruling). `make verify` therefore fails. The controller decides how the branch lands: rule on M2-F11 and fix M2-X1 first, or move those two proofs out of the workspace test directory until their owners fix them. The fixer could do neither without editing a protected test.
3. **M2-F11 needs the owner's ruling** (eviction order when the newcomer is the oldest). Not fixed, correctly stopped: the existing test `skipped_evicts_lowest_counter_of_oldest_epoch` pins the present behaviour.
4. Three test gaps found by mutation (M2R-3, M2R-4, M2R-5): add the tests.
5. **Owner's decision on M2R-6:** `conformance/tests/m2_heap_scan.rs` contains `unsafe`. It is outside the `forbid(unsafe_code)` workspace as the first review proposed, but `CLAUDE.md` says "`#![forbid(unsafe_code)]` in every crate" without exception.
6. `conformance/tests/m2_constants.rs` and `m2_heap_scan.rs` are run by no line of `make verify` and not by `make conformance MILESTONE=m2` (that runs the `m2` target only). The controller wires them in (`Makefile` is protected).

What held under attack: every boundary I tried (frame of exactly 233 bytes, first and last entry of a block as skipped keys, 63, 64 and 94 entries through the skipped window, cap at `A + 239` and `A + 240` with `A` above zero, the last block 2^19 - 1); no body delivered twice at any of the store mutations of a 14-frame receive sequence that moves `b` three times, uses skipped keys and includes an M-05 and an M-06 drop (clean and torn, with and without a reboot after the error); no entry released twice at any store mutation of the three sends around a block boundary for six warm-up lengths; the four-trial budget shared between message and resync entries.

## Commands and exit statuses

Run from the worktree root. `--offline` was added to every cargo command so that nothing could reach the network, and `--no-fail-fast` to the workspace test so that every target ran. Otherwise the commands are the ones requested. Toolchain `rustc 1.99.1`.

| Command | Exit |
|---|---|
| `cargo fmt --check` | 0 |
| `cargo fmt --manifest-path conformance/Cargo.toml --check` | 0 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | 0 |
| `cargo test --workspace --locked --offline --no-fail-fast` | 101. The only failing target is `cairn-core --test review_m2`: 20 passed, 2 failed, `e14_resync_entry_is_not_used_for_two_plaintexts` and `e16_eviction_is_oldest_first_when_the_newcomer_is_oldest`. Every other target passed with 0 ignored: `braid` 2, `decode_fuzz` 1, `epoch0` 12, `m2_receive` 16, `m2_send_and_state` 15, `ratchet` 7, `resync` 7, and all targets of the other crates. The fixer's statement is confirmed. |
| `cargo test --manifest-path conformance/Cargo.toml --locked --offline --test m2 --test m2_constants --test m2_heap_scan` | 0 (12, 10 and 1 passed) |
| `cargo build --workspace --exclude cairn-sim --target riscv32imac-unknown-none-elf --locked --offline` | 0 |
| `python3.11 scripts/check_protected.py --require-core protected.sha256` | 0 |
| `cargo test -p cairn-core --locked --offline --test m2_fix_review` (verifier's 11 tests) | 101: 8 passed, 3 failed (`v09` is M2R-1, `v10` is M2R-2, `v11` is the open half of M-05) |
| `python3.11 vscratch/mutate.py` (36 mutations, each restored) | 0; `git status --short` afterwards shows untracked files only, `git diff --stat` is empty |

Verifier's files, all untracked and inside the worktree: `stages/03_verify/output/experiments/m2_fix_review_tests.rs` (to run it, copy it to `crates/cairn-core/tests/m2_fix_review.rs`; it uses the fixer's fixture module `tests/m2_support`); `vscratch/gate.sh`, `vscratch/mutate.py`, `vscratch/one.py`, `vscratch/cmp_ws.py`; results in `vscratch/out/`.

## Gaming and scope check

| Question | Result | Evidence |
|---|---|---|
| Pre-existing test, vector, spec, `Makefile`, `deny.toml`, `protected.sha256`, any `Cargo.toml` or lock file, `scripts/**` edited or deleted | No | `git diff --name-status ecbbd7b..HEAD`: 8 files added, 9 modified, none deleted; the modified ones are `crates/cairn-core/README.md` and eight files under `crates/cairn-core/src/`. `git diff --stat ecbbd7b..HEAD -- Makefile deny.toml protected.sha256 scripts docs '*.toml' '*.lock' conformance/tests/m2.rs crates/cairn-core/tests/{epoch0,decode_fuzz,ratchet,resync,braid}.rs stages` prints nothing. `check_protected.py` exits 0. |
| Reviewer's experiment file changed after its RED commit | Whitespace only | `vscratch/cmp_ws.py`: `stages/03_verify/output/experiments/m2_review.rs` is byte-identical to `crates/cairn-core/tests/review_m2.rs` at the RED commit `96be259`; the RED copy and the tip copy are identical once all whitespace is removed (no trailing comma added either). 22 tests in both. |
| `#[ignore]`, `todo!`, `unimplemented!`, `should_panic`, `cfg` tricks | None | `grep` over `crates/cairn-core/tests`, `crates/cairn-core/src`, `conformance/tests/m2*.rs`: no hit. Every test run reports 0 ignored. |
| Test count | Before: `cairn-core` 29, conformance M2 12. After: `cairn-core` 82 (29 unchanged, 22 reviewer, 31 fixer), conformance M2 23 (12 unchanged, 10 constants, 1 heap scan). | `grep -c '#\[test\]'` |
| Weakened or vacuous assertion in the new tests | One over-claim (M2R-2); three places a mutation passes (M2R-3 to M2R-5). The rest constrain the code: 33 of 36 mutations are caught, 28 of them by at least one test the fixer wrote. Expected values are derived in the tests from the specification text (`m2_support::spec_entry`, `block_key`), not read back from the code. | Mutation table |
| Tests satisfied instead of the specification | Not found. The fixes that tests alone would not force are present: no state change before an AEAD success on every path, the lease for every block, strict decoding of every field. | Reading; mutations V2, V5, V6, V11, V12, V21, V35 |

## Findings M2-F1 to M2-F16

| ID | State | Against the specification | Evidence |
|---|---|---|---|
| F1 skipped keys never looked up | **Fixed correctly** | Line 575 (tag table includes skipped), 586. `session/receive.rs:147-167` looks up block `b`, look-ahead, second chain, skipped, cut at four; `receive.rs:194-200` erases the skipped entry before the commit of step 7. | `e1` passes; `v02` (first and last entry of a block), `v03` (exactly the 64 highest counters of 94 open, once each, also after a reload), `v06` (power loss). Mutations V1, V19, V29 caught. |
| F2 unknown tag changes state | **Fixed correctly** | Line 23, 1028. The two receive chains are exchanged in one place, `receive.rs:191`, after an AEAD success. | `e9` passes; V2 caught. Note O1 below. |
| F3 no send cap on user frames | **Fixed correctly, with a consequence** | Line 566, 603, 1035. `session.rs:305-308` refuses before any change; block `A + 239` enters, `A + 240` does not. | `e3` passes (7,680 frames, the 7,681st is `Capped`); `v04` with `A` above zero; V3, V4, V30 caught. Consequence: **M2R-1**. |
| F4 lease only before block 0 | **Fixed correctly** | Line 567, 589. `session.rs:320-323` commits `send_lease = j + 1` before `front()` derives block `j`, for every block. | `e2` passes; `v07`: 6 warm-up lengths, every store mutation of three sends, clean and torn, reboot or carry on, 70 further sends: no tag released twice. V5, V6, V33 caught. |
| F5 keys in freed heap | **Fixed, with a coverage gap** | Line 561, 612. Records are built in one zeroizing buffer of exact size (`codec.rs:48-106`); entries are wiped in place and vectors rotated, not shifted (`frame.rs:148-153`); loaded plaintexts are wiped (`session.rs:141`). | `m2_heap_scan` passes; V9, V10, V27, V32 caught by it. Gap: **M2R-4** (the skipped window and the block advance are not under the scan). |
| F6 Halted session accepts | **Fixed correctly** | Line 755, 894. `receive.rs:42-45`, before the length check; Lost is treated as Halted; Pending accepts. | `e8` passes; V17 caught. |
| F7 M-05 unreachable, entry kept | **Fixed for the half named in the finding; other half open** | Line 577, 1030. `receive.rs:90-94`: a RESYNC type under a message entry erases the entry, commits, returns `Reject(M05)`. | `e6` passes; V15 caught. Other half: `v11` observed `(Ok(None), 1 lookup, 0 trials, genuine RESYNC still accepted)`, required `(Reject(M05), 1, 1, not accepted)`. See open items. |
| F8 type checked after lookup; trial count wrong | **Fixed correctly** | Lines 574-576. `receive.rs:52-56`; one `AeadTrial` per AEAD-Open run (`frame.rs:384-385`). | `e7`, `e7b` pass; V13, V28 caught. |
| F9 audit block wrong; no Sealed or Opened | **Fixed for message frames** | `session.rs:329-335`, `351-359`; `receive.rs:114-124`. | `e2b` passes; V22, V23 caught. RESYNC frames and `RecordSealed`: open items. |
| F10 lenient `decode_hot`, later panic | **Fixed correctly, one untested bound** | Line 1069. `codec.rs:299-358`, `chain/recv.rs:49-76`. | `e10`, `e19` pass; V11, V12, V21, V35 caught. **M2R-5**: `index + n == 32` weakened to `<=` passes every test. |
| F11 eviction order | **Not fixed; correctly stopped** | Line 586 can be read both ways; an existing protected test pins the present reading. | `e16` fails as before. I checked that within one epoch the disputed case cannot arise (a block parks at most 32 entries, highest index first, so a newcomer is never below all 64 held); it needs a retained epoch, which is M4. |
| F12 no count for M-04 and M-06 | **Fixed correctly** | Line 1022, 1029, 1031. `session.rs:39-47`, RAM only. | V26 caught; `m04_the_session_tries_four...`, `f12_...`. |
| F13 fast-link writer and reader disagree | **Fixed correctly** | Lines 1000-1009. `fastlink.rs`; signature equals the plan's. | `e12` passes; V25 caught. |
| F14 raw keys through `pub`; non-constant-time compare | **Fixed correctly** | Plan Global Constraints line 21. `Entry::to_bytes`, `SendChain::export_entries`, `Skipped::export` are gone; `pending_key`, `stored_parts`, `unused`, `write_wire` are `pub(crate)`; `secret_eq` at `chain.rs:81-87`. | Reading: no `pub` function in the M2 modules returns key bytes. Residue: `SendChain::holds_block_key` stays `pub` (an equality oracle on a block key, used by tests only). |
| F15 jump refuses a distance the window admits | **Fixed correctly** | Line 604, 605. `MAX_JUMP = 256`; the walk from `BK_(b+2)` is 254 Expand calls. | `f15_...`; `v05` (jump of 256 onto the last block); V20 caught. |
| F16 tests do not constrain | **Fixed, three gaps** | | 33 of 36 of my mutations caught: 28 by at least one test the fixer wrote, 5 only by the first reviewer's proofs now in the branch (V2, V12, V18, V22, V30). Of the first review's eleven missed mutations I re-made four (its 3 as V7, 4 as V8, 5 as V34, 17 as V33); all four are now caught. I did not re-run its other seven. Process part (no checklist, no oracle review) is unchanged and is the controller's. |

M2-X1 (one resync entry, two plaintexts): untouched, `e14` fails as before; it belongs to the resync rebuild.

## New findings

### M2R-1 (important): after a reboot, a sender past block 239 can send nothing, and nothing on air frees it

- Where: `crates/cairn-core/src/session.rs:305-308` (the new cap check) with `session.rs:155` (`ResyncSend::new()` on reload: `A = 0`) and `session.rs:258-260`.
- Violates: §7.6 Send cap (line 603: "Let A be the largest `ack_block` received from the peer"); §8 (line 624: the hot record holds "resync state"); the liveness claim (line 607, claim 3).
- Reproduction (`v09_a_sender_past_block_240_can_still_send_after_a_reboot`): I sends 244 blocks; R accepts the first frame of each block and reports its position whenever rule (c) is due; I accepts each report, so `A` follows and nothing is refused. I is then dropped, its medium rebooted, the session reloaded.
  Observed: `boot RESYNC Err(Reject(M10)), send Err(Capped), peer's unprompted RESYNC Ok(None)`. Required: the boot RESYNC and the send succeed.
- Why it is new: before this fix round `Session::send` never consulted the cap, so only `take_resync` was stuck after a reboot (first resync review, M3-F7 and its `f02`). The F3 fix is right; it makes the missing persistence of `A` stop user traffic too. The session recovers only if the peer happens to send a RESYNC of its own (it does so at a block start it reaches with user traffic of its own).
- Reach: 7,680 frames in one direction within one classical epoch. With a working ratchet an epoch is far shorter; in the epoch-0 session this branch ships it is reachable.
- Fix direction: persist `A` (and the rest of the resync state §8 lists) in the hot record. This is the resync milestone's work; until then the README's "Known gaps" must say it. It does not: it says only "No resync or ratchet state is stored".

### M2R-2 (minor): a test claims a RESYNC-type frame with an unknown tag costs no hashing; it costs 256 Expand calls

- Where: `crates/cairn-core/tests/m2_receive.rs:113-128` (`f2_f8_rejects_before_authentication_change_nothing` asserts `r.expands() == hashes`, "a reject hashed"). `Session::expands` (`session.rs:221-223`) counts chain derivations only; `recv_resync` calls `ResyncWindow::tags()` (`session.rs:480`, `resync.rs:267-281`), which derives every window entry on every call.
- Violates: §7.5 Jump cap (line 588: "at most 4 AEAD trials and no hashing"); §7.6 (line 604: "Tags are kept in RAM").
- Reproduction (`v10_...`): 2,000 unknown-tag frames of type 0x01 took 18 ms; 2,000 of type 0x05 took 21.4 s (debug build): about 10.7 ms per unauthenticated frame.
- The defect is the resync milestone's (first resync review, M3-F10) and predates this branch. What is new is a passing M2 test whose message says otherwise. Fix direction: drop type 0x05 from that assertion or count the window's derivations in `expands()`.

### M2R-3 (minor): the shared four-trial budget is not pinned by any test in the branch

- Where: `session/receive.rs:76-79`, `session.rs:470-491`.
- Mutation V14 (resync entries get four trials of their own after four message entries failed, so five AEAD trials on one frame) passes every test of the branch. §7.4 step 4, line 576.
- The code is right: `v08_message_and_resync_candidates_share_four_trials` passes (three colliding message entries leave one trial, which opens the genuine RESYNC; four leave none, the RESYNC is M-04, counted, nothing written) and fails under V14.

### M2R-4 (minor): the heap scan does not cover the skipped window or a block advance

- Where: `conformance/tests/m2_heap_scan.rs:146-234` receives two frames in order and never moves `b`.
- Mutation V31 (`Skipped::make_room` never copies out, so `Vec::push` reallocates and frees the old block with every skipped key in it) passes every test. `skipped.rs:76-91`.
- Fix direction: under the scan, accept a frame of block `b+1` after some of block `b`, then more than eight skipped entries, searching for a key that stays skipped.

### M2R-5 (minor): one decoder bound has no test

- Where: `codec.rs:315-316`. Mutation V36 (`index + n == 32` weakened to `<=`) passes. The tests only try a sum above 32. A record with fewer entries than its index implies loses entries and reuses none, so the consequence is small.

### M2R-6 (minor, owner's decision): the `unsafe` allocator test

- Where: `conformance/tests/m2_heap_scan.rs:48-65`.
- Confinement: correct. `conformance/` is its own workspace (`conformance/Cargo.toml` `[workspace]`), not a member of the workspace whose `[workspace.lints.rust] unsafe_code = "forbid"` applies; the file is a host test target; nothing in it is built for the node; the other conformance targets and `conformance/src/lib.rs` keep `#![forbid(unsafe_code)]`. The first review asked for exactly this placement.
- Soundness: `alloc` and `dealloc` forward unchanged to `System`; the default `realloc` and `alloc_zeroed` are kept, so an old block passes through `dealloc`; the scan allocates nothing, so it cannot re-enter. One strict defect: `dealloc` builds a `&[u8]` over the whole block, and a block's unwritten bytes (a vector's spare capacity) are uninitialised, which is undefined behaviour by the letter of the language although it reads as expected on every host. Miri would reject it. Acceptable for a host-only regression test if the owner accepts it; say so in the file's header.
- Rule: `CLAUDE.md` "`#![forbid(unsafe_code)]` in every crate" has no exception for this file. The owner rules.

### Observations, not findings against this branch

- O1. `receive.rs:184-193`: an M-05 or M-06 drop under an entry of the second receive chain exchanges the two chains although the ratchet is not told (`note_message` is not called on those paths). Authentic frames only; for the ratchet rebuild.
- O2. `receive.rs:91`, `100`: an M-05 or M-06 drop under a look-ahead entry sets `b := b+1`. §7.5 says `b` moves when a frame is accepted. It is the only way to store the erasure under "stored versus derived" (the store holds `BK_(b+1)`, not the entries of `b+1`), so I judge it the right choice; the specification should say so.
- O3. `session.rs` is 610 lines and `frame.rs` 404 against the plan's 400-line rule (625 and 314 at the base); four new test files exceed it too.
- O4. `session.rs:249-260` (`take_resync`): the chain is moved to the announced block before `may_enter` refuses, so a refused RESYNC has already dropped the rest of the block in RAM. Resync milestone.
- O5. A record with `send_lease = 2^19` and block 0 decodes and makes `reload` walk 2^19 blocks. Only a holder of the wrapping key can write one.

## New behaviour the fixer introduced

| Change | Right | Safe | Against spec or plan |
|---|---|---|---|
| `Entry::to_bytes`, `SendChain::export_entries`, `Skipped::export` removed | Yes (F14) | Yes | None is in Task 10's interface; no caller left; the workspace and the unchanged conformance `m2` target compile. |
| `Skipped::take` returns `bool` | Yes: the entry is wiped in place and no copy leaves the window | Yes | `Skipped`'s methods are not in the plan's interface; no existing test called it. |
| `Plain` loses `Clone`; redacted `Debug`; wiped on drop | Yes | Yes | The plan lists `Plain` without derives. `PartialEq` stays (not constant-time; a body is not a key). |
| `Session::recv` returns `Err(Halted)` for Halted and Lost | Yes (line 755, 894) | Yes: before any lookup, nothing changes, the frame is still good if the status changes back (`f6_...`) | `CoreError::Halted` is in the plan. Whether the node shows it silently is Task 15's. |
| `CoreError::Capped` from `Session::send` | Yes (line 1035) | Refusal changes nothing in RAM or store (`f3_...`) | In the plan's `CoreError`. See M2R-1 for what it now exposes. |
| `skip_to_next_block` succeeds from block 2^19 - 1 to 2^19 | Yes: the base version changed state and then returned an error, so a session in its last block could not be reloaded | The spent chain refuses `next_position`, `next_entry`, `front` and a further skip without changing (`m10_the_chain_stops...`) | No. |
| Trial budget in `recv_resync` | Yes (line 576) | Yes (`v08`) | Not tested by the branch: M2R-3. |
| Files moved: `chain/recv.rs`, `fastlink.rs`, `session/receive.rs` | Moves only, re-exported from `lib.rs`; public paths `cairn_core::{RecvChain, fast_link_record, split_fast_link}` unchanged | Yes | The plan's file table names `chain.rs`, `frame.rs`, `session.rs`; the split serves its 400-line rule. `lib.rs` gained one `mod` line and re-exports only. |
| `Audit::wants_digests` (default `true`, `NoAudit` `false`) | Yes: it saves two SHA-256 per frame when nobody listens | Yes | Additive default method on the plan's trait. |
| `unsafe` global allocator in `conformance/tests/m2_heap_scan.rs` | See M2R-6 | See M2R-6 | Owner's decision. |

## The fixer's open items

| Item | Judgement |
|---|---|
| M-05, other half (a non-RESYNC type under a resync entry is M-03, entry kept) | Correctly deferred to the resync rebuild: the resync window is that milestone's object and its lookup is being rebuilt (M3-F10). It stays a Task 10 table unit, so M2's checklist cannot mark M-05 done until then. Reproduced by `v11`. Only a holder of `RSK` can make such a frame. |
| `RecordSealed` never emitted; no `Sealed` or `Opened` for RESYNC | Correctly deferred: `RecordSealed` describes a store record and `cairn-store` has no hook (Task 17 wiring); RESYNC events belong with the resync rebuild. |
| A capped send returns `Capped` and does nothing further | Correctly deferred: the queue is Task 15 (plan Review Focus 2), rule (e) is Task 11. Note that `ResyncSend::mark_capped` has no caller anywhere, so nothing ever sets the capped state. |
| Counts in RAM only | Not a defect: line 1022 asks for "a per-contact counter shown in diagnostics", and the plan's `Node::diagnostics` reads it. |
| Stack copies of keys | Residual, not an M2 defect: keys are held in `SecretBytes` or `Entry`, temporaries are zeroized where the code owns them (`chain.rs:50-56`, `68-74`, `frame.rs:109-119`), and Rust cannot promise that a moved value leaves no copy. Phase 3's memory dump is the place to measure it. |
| Pending-to-Paired promotion (§7.4 step 7) | Correctly deferred to pairing and the node (Tasks 14 and 15): the status lives in the store's session table and the session API has no way to commit it. Until then a Pending session delivers bodies and still refuses to send. |
| A failed commit leaves RAM ahead of the store | Allowed by lines 1033-1034 ("reload from store on next boot"). `v06` and `v07` carry on after the error without a reboot and find no second delivery and no reused entry. |

## Mutation table

Each mutation was applied alone to the tip, `cargo test -p cairn-core --locked --offline --no-fail-fast` and the conformance targets `m2`, `m2_constants`, `m2_heap_scan` were run, and the file was restored. The verifier's own test file was not in the tree during these runs. "Caught" lists failing tests other than the two known failures `e14` and `e16`. Tests named `e*` are the first reviewer's. `m2_counter_maximum_and_skipped_cap`, `skipped_evicts_...` and the `m3_*` tests existed before the branch. Every other test named is the fixer's (`m2_no_message_key_in_a_freed_heap_block`, `m2_window_and_cap_constants...` and `m2_candidate_limit...` are its new conformance tests).

| # | Mutation | Result |
|---|---|---|
| V1 | `skipped.rs` `take`: the used skipped entry is not erased | caught: `f1_a_used_skipped_entry...`, `f1_skipped_key_receive_survives_power_loss...`, `f9_...`, `m04_the_session_tries_four...` |
| V2 | `receive.rs`: receive chains exchanged before any AEAD success | caught: `e9` |
| V3 | `resync.rs` `USER_AHEAD` 239 to 240 | caught: `e3`, `f3_...`, `m2_window_and_cap_constants...`, `m3_send_cap_and_fresh_headroom` |
| V4 | `USER_AHEAD` 239 to 238 | caught: the same four and `m3_rules_boot_quiet...` |
| V5 | `session.rs` send: lease commit for a chain's first block only | caught: `e2`, `f4_the_lease_of_a_later_block...` |
| V6 | send: lease written as `j`, not `j + 1` | caught: `f4_the_lease_of_a_later_block...` |
| V7 | send: frame released although the commit failed | caught: `e13c`, `f4_the_lease_of_a_later_block...` |
| V8 | `receive.rs` step 7: body delivered although the commit failed | caught: `e13b`, `f1_skipped_key_receive_survives...`, `m09_...` |
| V9 | `session.rs` commit: hot record moved into a plain `Vec` | caught: `m2_no_message_key_in_a_freed_heap_block` |
| V10 | `codec.rs` `Out::new`: capacity not reserved | caught: `m2_no_message_key_in_a_freed_heap_block` |
| V11 | `decode_hot`: trailing bytes accepted | caught: `e10`, `f10_impossible_hot_records...` |
| V12 | `codec.rs` `flag()`: any value other than 1 is false | caught: `e10` |
| V13 | `receive.rs`: an `AeadTrial` event for a frame with no trial | caught: `e7b`, `f12_...`, `f2_f8_...`, `lookahead_...`, `m04_the_session_tries_four...` |
| V14 | `receive.rs`: resync entries get four trials of their own after four message entries failed | **missed** (M2R-3; the verifier's `v08` catches it) |
| V15 | step 5: M-05 does not erase the entry | caught: `e6`, `f7_m05_erasure_is_committed` |
| V16 | step 6: M-06 erases in RAM and does not commit | caught: `m06_drop_erases_the_entry_and_counts` |
| V17 | a Lost session accepts frames | caught: `f6_a_halted_or_lost_session...` |
| V18 | a frame of exactly the profile's largest size is rejected (`>` to `>=`) | caught: `e15` |
| V19 | skipped keys left out of the candidates | caught: `e1`, `f1_a_used_skipped_entry...`, `f9_...`, `m04_the_session_tries_four...` |
| V20 | `MAX_JUMP` 256 to 255 | caught: `f15_...`, `m2_window_and_cap_constants...` |
| V21 | `RecvChain::restored`: stored indexes need not increase | caught: `f10_impossible_hot_records...`, `f10_restored_receive_chain...` |
| V22 | `BlockEntered` names the block before the one entered | caught: `e2b` |
| V23 | `Sealed` carries the counter of the block's first entry | caught: `f9_...` |
| V24 | `skipped.rs` push: evicts at 65 held (`>=` to `>`) | caught: `m2_counter_maximum_and_skipped_cap`, `m2_window_and_cap_constants...`, `skipped_evicts_...`, `the_fullest_hot_record...` |
| V25 | `fastlink.rs`: the reader's batch bound removed | caught: `f13_...` |
| V26 | M-06 not counted | caught: `m06_drop_erases_the_entry_and_counts` |
| V27 | `frame.rs` `remove_wiped`: shifts the tail instead of rotating | caught: `m2_no_message_key_in_a_freed_heap_block` |
| V28 | unknown type checked after the tag lookup event | caught: `e7`, `f2_f8_...` |
| V29 | block advance drops the old block's unused entries instead of keeping them as skipped keys | caught: seven tests, among them `e1`, `stored_record_holds_block_b...`, `f15_...` |
| V30 | cap checked only when a chain enters its first block | caught: `e3` |
| V31 | `skipped.rs` `make_room` never copies out (reallocation frees live keys) | **missed** (M2R-4) |
| V32 | `reload`: loaded hot and cold plaintexts not wiped | caught: `m2_no_message_key_in_a_freed_heap_block` |
| V33 | `reload`: lease resume removed | caught: `e17`, `f4_the_lease_of_a_later_block...` |
| V34 | `MAX_CANDIDATES` 4 to 5 | caught: `m04_a_fifth_candidate...`, `m04_the_session_tries_four...`, `m2_candidate_limit...` |
| V35 | `decode_hot`: a skipped position held twice is accepted | caught: `f10_impossible_hot_records...` |
| V36 | `decode_hot`: `index + n == 32` weakened to `<=` | **missed** (M2R-5) |

Score: 33 caught, 3 missed, of 36. No mutation failed to build. The first review's score on the base was 11 of 22.

## The verifier's tests

`stages/03_verify/output/experiments/m2_fix_review_tests.rs`, 11 tests.

| Test | What it tries | Result |
|---|---|---|
| `v01` | body of 212 bytes gives a 233-byte frame that is sent and accepted in one lookup and one trial; 213 bytes is `BodyTooLong` with no write and no entry used; a 234-byte frame causes no lookup | pass |
| `v02` | entries (0,0) and (0,31) as skipped keys, once each, across a reload | pass |
| `v03` | 63 skipped (none evicted), then 94 through the window: exactly counters 30 to 95 less the two used open, once each over two replays after a reload | pass |
| `v04` | cap with `A = 5`: block 244 allowed, 245 refused; an acknowledgement for another epoch or a lower one changes nothing | pass |
| `v05` | receive chain reaches block 2^19 - 1 by look-ahead and by a jump of 256; no look-ahead there; block 2^19 is M-07; no panic | pass |
| `v06` | receive power loss: 14 frames (three block advances, skipped keys, a forged M-05, a forged M-06), a failure at every store mutation of the sequence, clean and torn, reboot or carry on, then two reboots with every frame replayed | pass: no body twice |
| `v07` | send power loss: warm-ups of 30, 31, 32, 33, 63, 64 frames, a failure at every store mutation of the next three sends, clean and torn, reboot or carry on, 70 more sends with one more reboot | pass: no tag twice |
| `v08` | three and four message entries under the tag of a genuine RESYNC | pass |
| `v09` | M2R-1 | **fail** |
| `v10` | M2R-2 | **fail** |
| `v11` | M-05, other half (the fixer's stated open item) | **fail** |

## What I did not check

- `make verify` as one command, `cargo deny`, the `pairing-frodo` feature lines, the Python checks other than `check_protected.py`, the symbolic model.
- `cairn-store` and `cairn-primitives` internals: what the store does with the hot plaintext it is handed, and the AEAD and HKDF buffers, beyond the blocks the heap scan sees them free.
- The stack, and whether a freed block is later overwritten. The heap scan shows only that the searched key is absent at the moment a block is freed, and only on the paths it drives (M2R-4).
- Timing side channels by measurement; `secret_eq` was read, not timed.
- Resync, the ratchet and the Braid beyond where they cross the DATA path. In particular power loss on `take_resync`, the second receive chain's erase path with a real ratchet step (O1), and retention across epochs were not driven.
- A hostile frame at each step of §7.4 was checked through store bytes, write counts, the audit counts, the diagnostics and later behaviour; RAM state of a session cannot be compared directly, so a RAM-only change with no later effect in those tests would not be seen. The reading found none.
- Release builds, and the `riscv32imac` build beyond compiling.
- The fuzz targets.
- Whether the two failing proofs `e14` and `e16` fail for the reasons the first review gives, beyond reading their assertion messages.
