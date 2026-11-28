# C8 build review: the U5 slice (R7-C8), merged ahead of its review

Verdict: PASS WITH FIXES

The build follows ruling R7-C8 and draft §7.8 wherever this review looked. No defect was found in `crates/*/src`. The fixes are to the tests and to the record. Fourteen of the 79 hand mutants survive and are not equivalent; five of them are now killed by probes committed with this review. One cost of the ruling is larger than the record says: a conversation that parts early at 40% loss often has not completed the exchange by the end of its lossy part (C8B-1).

This is an AI review, not a human cryptographer's. It makes no security claim. The reviewer wrote none of the reviewed work.

## What was read and what was run

Slice: `git diff ef0b6db..origin/P=QP` (pull requests 56 and 58 into `P=QP`, tip `dc36298`). Review branch `pqp/review-u5-slice`, cut from `origin/P=QP`, in the existing warm worktree (no new worktree or target directory).

Read: ruling R7-C8 (items 1 to 11, the C9 adjustment), draft `docs/spec-drafts/v0.4/capabilities.md`, design note section 13, `build_adjustments.md`, findings C8O-17 to C8O-25. Code: `caps.rs`, `session/statement.rs`, the R7-C8 parts of `session.rs`, `session/{send,receive,compose,create,load,state}.rs`, `codec.rs`, `codec/hot.rs`, `node.rs`, `node/{carrier,rows,wiring}.rs`, `cairn-delivery/src/{lib,outbox}.rs`, `cairn-wallet-link/src/adapters/node.rs`, the `cairn-accept` driver and checker. Tests: `conformance/tests/c8.rs`, `c8/session.rs`, the round-3 parts of `c8/units.rs`, `c8_api.rs`, the C9 diff, the F0 diff, and the full diff of every file in `build_adjustments.md`.

Commands and exit statuses (all run in the worktree):

| Command | Exit | Result |
|---|---|---|
| `cargo test --manifest-path conformance/Cargo.toml --test c8` | 0 | 25 passed (baseline) |
| `cargo test --manifest-path conformance/Cargo.toml --test c9 --test c8_api` | 0 | 23 + 5 passed (baseline) |
| `cargo test -p cairn-core --features pairing,test-hooks` | 0 | 311 passed (baseline) |
| `cargo test -p cairn-delivery` | 0 | 22 passed (baseline) |
| Mutant runner (scratchpad script, one mutant at a time, see the table) | 0 | 79 mutants: 61 killed, 18 survived (4 equivalent) |
| `cargo test -p cairn-core --features pairing,test-hooks --test caps_u5_review_probes --test wiring_u5_review_probes` | 0 | 5 passed; each kills its target mutant (M25, M27, M39, M57, M58) |
| `cargo test --release -p cairn-accept --test u5_review_probes -- --nocapture` | 0 | 1 passed; numbers in C8B-1 |
| `make accept-smoke` | 0 | 0 conversations with violations in each of the four cells |
| `cargo test -p cairn-accept --test checker_sensitivity --test link_exchange` | 0 | 15 + 9 passed: the planted faults are still caught |
| `make push-check` (before each push) | 0 | no leaks found |
| `make verify` (once, at the end, in the background, with the probe files in the tree) | 0 | Passed. Its last lines print two notices from the protected-file check (`protected.sha256:1 required_missing ... threat_model.md must be listed in the manifest`, `the manifest lists no files`) and the check still exits 0; not caused by this review, not investigated. |

## 1. Round 3 of the C8 oracle (delta review)

| Finding | Closed? | Evidence |
|---|---|---|
| C8O-17 | Yes | `f0/codec.rs` tests versions `[0, 1, 2, 4, 0xFF]` and asserts each differs from 3. |
| C8O-18 | Yes | K-09 is a case of `c8-k-rows-counted` and `c8-k-rows-erase-the-entry`; the older K-06 statement is in `c8-acknowledged-rollback-moves-own-generation`. Both survivors of round 2 are now killed: `heal_takes_older_fields` (M24) and `k09_uncounted` (M73). |
| C8O-19 | Yes | Draft §7.8.1 says K-06 and K-08 statements reach the §9 rows; `c8-halting-data-rk-statement-still-halts` checks it. |
| C8O-20 | Yes, with a gap | Codec and unit refuse own generation 0 with own fields set, and `acked` above own. The all-zero state of a full session is refused only by `codec::cross_check`, and no unit reaches that (C8B-6). |
| C8O-21 | Spot-checked: yes | Design note §3a (old wallet-link node) and §13 category 1 (three ticks). Not every sub-item was re-read. |
| C8O-22 | Yes | Draft K5 names the wallet-link ferry piece and what it can do. |
| C8O-23 | Yes, with a weak unit | Draft §7.8.5 and `note_gated_send`. The last step of `c8-gated-send-makes-statement-due` is met by the timer alone (C8B-3). |
| C8O-24 | Yes | Draft K1. |
| C8O-25 | Yes | Design note §13 correction; the session-level units exist. |

**The three merge-condition units.**

- `c8-halting-data-rk-statement-still-halts` asserts what its name says, including the K-03 contrast. It does not check that the halted frame leaves the capability state unchanged; the code leaves it unchanged (the ratchet row runs first), so this is a gap, not a defect.
- `c8-statement-in-data-rk-through-the-exchange` is strong: the real exchange through `Session::poll`, a restatement in a DATA_RK that repeats the proposal, R steps on it and obeys the new limits.
- `c8-capped-session-holds-its-statement` asserts the hold over three polls and the release after the cap. Mutant M43 (send while capped) is killed by it.

The five new units are not vacuous: between them they kill M04, M17, M18, M21, M23, M43, M53 and M68.

## 2. The C9 re-freeze

The diff removes only an import, a doc comment, the boot of `R` (now with a profile) and the old `max_body` premise, which is restated with the type byte and checked against both the draft's reader and `max_frame - 21 - 33 - 1`. No send-once, commit-before-release, power-loss, sizing, RNG-gate or heap-scan assertion is weakened. The two new units pin the two rules:

- queued before the exchange: `Waiting` once over four pumps, no attempt, no write on either medium, kept across a power loss, one message frame at the first pump after the exchange, delivered once. Mutants M62 (K-09 as a retryable refusal) and M64 (`Waiting` at every pump) are killed by it.
- over the peer's limit: refused at `accept` with nothing written, at the limit taken, the earlier body `NotSent(TooLong)` once and kept, the two entries behind it delivered once each in order. Mutants M63 and M76 are killed by it.

## 3. Adjusted tests

Every removed line of every file in `build_adjustments.md` was read. No halt, heap-scan, planted-fault, power-loss or commit-before-release assertion was removed. The two wiring tests on the must-not-weaken list are unchanged. Per-file verdicts are at the end. One power-loss test lost the force of a check (C8B-2). `sizing_power.rs` now has a premise that the run seals and delivers, which closes the vacuous sweep the build itself found. No other adjusted test was found to pass without sealing, sending or delivering: every shared exchange helper either asserts both gates open or is followed by a send that panics on K-09.

## 4. The code against the ruling

- **K-rows in the draft's order.** `decode_statement` checks version first (K-02 at any length), then length, flags, generation 0 and ranges (K-01), then fragmentation (K-02). The ranges match §7.8.2 check 6, including `min(249, max_frame - 27)`. `app_check` gives K-05, then empty user (M-06), K-09, statement rows, K-07. Counting matches the table: K-01, K-05, K-07 and K-09 are counted; K-02, K-03 and K-06 are not.
- **The gate, on send and on receive.** `caps_send_check` refuses before any change (K-09 before `BodyTooLong`); `app_check` refuses a user message from a peer never accepted (K-09), erasing and committing the entry. `send_open` is `acked > 0`, `receive_open` is `peer_generation > 0`, both from stored state.
- **Limits.** `limits()` is §7.8.4 exactly. The outbox uses `max_frame - 55` and the peer's limit; the wallet-link adapter uses the same-profile limit.
- **Generation order and rollback.** `judge` follows steps 2 to 4. At the 2^32 - 1 edge: an acknowledgement of 2^32 - 1 is K-08 and changes neither the own generation nor `acked` (now pinned by a probe, C8B-4). K-06 with `a = 2^32 - 2` gives own 2^32 - 1, `acked = a`, and a later acknowledgement of 2^32 - 1 is then step 4, not K-08. `restate_at_load` refuses to move past 2^32 - 1 (K-08, shown once per boot).
- **Commit before release.** A statement leaves only through `send_staged`, whose one commit writes the hot record (with the capability state) before release. An accepted statement's state is set before the receipt commit (M52, which moves it after, is killed). The restatement at load lives in RAM until the next commit, which is no later than the commit that seals it.
- **Refusals change no state.** K-row refusals erase the entry and commit with the capability state untouched (`judged.next` is the input when refused). K-04 changes nothing stored.
- **Resend pacing and C8O-23.** 60 s doubling to 1 h, served marks, and the K-09 rule at most once per base interval. All pacing mutants except M27 are killed; M27 is now killed by a probe.
- **R9.** No index can panic on input: every slice uses `get` or `try_from`, and the arithmetic saturates. A refused statement delivers nothing; a refused user body delivers nothing.
- **Freed heap.** A refused or delivered user body is zeroed (`Plain`'s `Drop`, and the explicit `zeroize` in the `App::User` arm). The user message is built in a `Zeroizing` buffer. The statement body in `poll_statement` is a plain `Vec` and is freed without zeroing; it holds capability state only (C8B-12).
- **The pairing-link mirror.** `link_peer` is the peer of the last successful save on this link, cleared at PAIR_START. Only `tick` outputs are mirrored, and only while the §12 framing is in force. The hello stays alone in the install outputs (`poll_resync` there; M61 killed). After PAIR_START frames go by carrier only. The filter to the link's peer had no test (C8B-7, now a probe).

## Findings

**C8B-1 (Medium). A conversation that parts early at 40% loss often has not completed the exchange by the end of the lossy part.** Where: ruling R7-C8 item 6 and item 10 ("If the users part early, the exchange continues by carrier"); `crates/cairn-accept/README.md` does not give this number. Evidence (`crates/cairn-accept/tests/u5_review_probes.rs`, seeds of `make accept-smoke`):

| Cell | Part-early conversations | With a K-09 refusal | Refused sends (mean / max per conversation) | Still refused when the drain began |
|---|---|---|---|---|
| 40% independent (3000..3200) | 50 | 49 | 1,195 (23.9 / 109) | 12 |
| 40% bursty (4000..4200) | 50 | 48 | 885 (17.7 / 99) | 9 |

So about one part-early conversation in five at 40% loss never opens the gate during its lossy part. No conversation fails: the lossless drain completes every exchange and every probe is delivered. Every K-09 is loud, and an outbox would hold the body (C9 adjustment), but an application calling `Node::send` directly loses every refused message to the user's retry. What to do: record these numbers beside the ruling's cost line and in the harness README. The owner can decide whether to make the resend interval shorter while the gate is shut; that is the controller's ruling, not a fix here.

**C8B-2 (Low). One adjusted power-loss test no longer checks what it was written for.** Where: `crates/cairn-core/tests/node.rs`, `promotion_is_idempotent_when_the_table_commit_is_lost` (lines about 255 to 270). Before, a power loss at each write of the promoting receipt was followed by re-feeding the frame and checking "delivered twice" (count at most 1). The frame is now a statement, so the check `delivered(...).is_empty()` holds whatever happens: a build that accepted the re-fed frame a second time would pass. The test still checks that the table commit was lost in some run and that a later user message is delivered once. What to do: when the statement was taken, assert that the re-fed copy finds no tag (no medium write, no output). The change is acknowledged in `build_adjustments.md` ("Semantic change to note"), so this is a gap, not a hidden weakening.

**C8B-3 (Low). The last step of `c8-gated-send-makes-statement-due` is met by the timer alone.** Where: `conformance/tests/c8/units.rs`, the last assertion of that unit. The interval has not doubled at that point, so the base and current intervals are equal. Mutant M27 (rate-limit by the current, doubled interval) survives the oracle. What to do: at the next oracle round, add the case after the resends have doubled. Probe `a_gated_send_uses_the_base_interval_after_the_resends_doubled` (`crates/cairn-core/tests/caps_u5_review_probes.rs`) passes and kills M27.

**C8B-4 (Low). No unit checks the state after a K-08 acknowledgement.** Where: `crates/cairn-core/src/caps.rs` line 455 (step 4's `s.ack_generation <= next.own_generation`). Mutant M25 drops that bound: a K-08 acknowledgement of 2^32 - 1 then raises `acked` above the own generation, and the next load refuses the session as S-02, so the session is lost. Every oracle unit passes. The code is correct. Probe `a_k08_acknowledgement_leaves_acked_alone_and_the_session_loads` kills M25. What to do: add the state check and a reboot to the K-08 case of `c8-acknowledged-rollback-moves-own-generation`.

**C8B-5 (Low). No unit loads a changed profile at generation 2^32 - 1.** Where: `crates/cairn-core/src/session/statement.rs` lines 271 to 274. Mutant M39 restates generation 2^32 - 1 with the new fields, which breaks "never reused with other fields", and survives. Probe `a_profile_change_at_the_last_generation_is_k08_and_keeps_the_fields` kills it.

**C8B-6 (Low). The all-zero capability state of a full session is refused only by an untested check.** Where: `crates/cairn-core/src/codec.rs`, the R7-C8 block of `cross_check`. Mutant M57 removes it and survives, because the oracle patches only the own generation (own fields left set), which `CapsState::from_bytes` already refuses. Probe `a_full_session_with_the_all_zero_capability_state_does_not_decode` kills it.

**C8B-7 (Low). The mirror's peer filter had no test.** Where: `crates/cairn-core/src/node/wiring.rs`, `mirror_on_link`. Mutant M58 mirrors every peer's frames on the link and survives. Probe `the_link_carries_only_the_frames_of_the_peer_paired_over_it` (`crates/cairn-core/tests/wiring_u5_review_probes.rs`) pairs I with two peers over one link and kills it. Two related points, both Low: the filter is by peer, not by session, so a second session of the same peer (R's "Beside" row during a re-pairing) is mirrored too; and mutant M59 (mirror while §6.2 framing is in force) differs only after a run that saved and then failed, which no test reaches.

**C8B-8 (Low). The path where a poll's statement commit fails after its RESYNCs were committed is untested.** Where: `crates/cairn-core/src/session/compose.rs`, `poll`, the `Err(_) => Ok(released)` arm. Mutant M67 drops the committed RESYNCs and survives. What to do: a planted-fault test that fails the poll's second commit.

**C8B-9 (Low). The session-level K-04 and K-06 paths are untested or lossy.** Where: `crates/cairn-core/src/session.rs`, `on_frame`. Mutant M69 (no K-04 at `Session::on_frame`) survives; the node has its own K-04 path, which is tested. Also, `on_frame` returns `Err(Capability(K06))` when a K-06 statement released no frames, which drops that receipt's notices (`PromoteToPaired`, `CapReleased`) at the session API. The node uses `on_frame_shared` and is not affected.

**C8B-10 (Low). The peer's `chunk_payload` is not pinned.** Where: `caps.rs` `limits`. Mutant M12 ignores it and survives: `c8_api_capabilities_floor_and_limits` uses only profile statements, where `max_frame - 27` gives the same number. Nothing sends §11 chunks yet.

**C8B-11 (Low). A statement that is both K-08 and older, with `wants_ack` set, is not tested.** Mutants M26 and M37 answer it (one extra statement frame) and survive. For K-06 they are equivalent, because the restatement is due at the same poll.

**C8B-12 (Low, informational).** Mutants M19 and M70 (stored peer fields without a generation, or out of range) survive; that strictness goes beyond ruling item 11 and is untested. Mutant M79 (an empty user message not counted as M-06 in the new arm) survives. The statement body is freed without zeroing (capability state only, not a secret). The acceptance harness drops the carrier copies while the link is open, so it never exercises the second copy finding no tag. The wallet-link ferry sizes bodies for a peer of the same profile, so to a MeshCore peer its 178-byte pieces are refused `BodyTooLong` (loudly).

## Mutant table

Each mutant was applied alone, the listed suites were run in order until one failed, and the file was restored with `git checkout -- <file>`. "conf" is `cargo test --manifest-path conformance/Cargo.toml --test c8 --test c8_api --test c9`; "core" is `cargo test -p cairn-core --features pairing,test-hooks`; "delivery" is `cargo test -p cairn-delivery`; "wallet" is `cargo test -p cairn-wallet-link`; "probes" are the two new core probe files.

| Id | File | Change | Tests run | Result |
|---|---|---|---|---|
| M01 | caps.rs | version refused as K-01 | conf | killed |
| M02 | caps.rs | flag bits 1 to 6 not checked | conf | killed |
| M03 | caps.rs | generation 0 accepted | conf | killed |
| M04 | caps.rs | floor `max_frame` off by one | conf | killed |
| M05 | caps.rs | `max_body` top off by one | conf | killed |
| M06 | caps.rs | chunk top 249 not applied | conf | killed |
| M07 | caps.rs | fragmentation clear is K-01 | conf | killed |
| M08 | caps.rs | fragmentation not checked | conf | killed |
| M09 | caps.rs | peer `max_body` ignored in the limit | conf | killed |
| M10 | caps.rs | type byte not taken off the user limit | conf | killed |
| M11 | caps.rs | peer `max_frame` ignored | conf | killed |
| M12 | caps.rs | peer `chunk_payload` ignored | conf, core | survived (C8B-10) |
| M13 | caps.rs | `owed` off by one | conf | killed |
| M14 | caps.rs | send gate always open | conf | killed |
| M15 | caps.rs | receive gate always open | conf | killed |
| M16 | caps.rs | `wants_ack` always set | conf | killed |
| M17 | caps.rs | acknowledges `acked` instead of the peer generation | conf | killed |
| M18 | caps.rs | stored `acked` above own accepted | conf | killed |
| M19 | caps.rs | stored peer fields without a peer generation accepted | conf, core | survived (C8B-12) |
| M20 | caps.rs | K-06 does not set `acked` in step 2 | conf, core | equivalent (step 4 sets it) |
| M21 | caps.rs | K-06 reuses the acknowledged generation | conf | killed |
| M22 | caps.rs | K-08 handled as K-06 | conf | killed |
| M23 | caps.rs | equal generation with other fields accepted | conf | killed |
| M24 | caps.rs | older K-06 statement's fields taken | conf | killed |
| M25 | caps.rs | step 4 lets `acked` pass the own generation | conf, core; probes | survived the oracle; killed by probe (C8B-4) |
| M26 | caps.rs | older K-06/K-08 statement counted as accepted | conf, core | survived (C8B-11) |
| M27 | statement.rs | C8O-23 rate by the doubled interval | conf, core; probes | survived the oracle; killed by probe (C8B-3) |
| M28 | statement.rs | C8O-23 rule not rate limited | conf | killed |
| M29 | send.rs | K-09 send makes nothing due | conf | killed |
| M30 | statement.rs | K-05 off by one | conf | killed |
| M31 | statement.rs | K-05 removed | conf | killed |
| M32 | statement.rs | receive gate removed | conf | killed |
| M33 | statement.rs | K-02 counted | conf | killed |
| M34 | statement.rs | K-03 counted | conf | killed |
| M35 | statement.rs | unknown type shown as K-01 | conf | killed |
| M36 | statement.rs | K-05 makes nothing due | conf | killed |
| M37 | statement.rs | answer given without acceptance | conf, core | survived (C8B-11) |
| M38 | statement.rs | K-08 shown every time | conf | killed |
| M39 | statement.rs | profile change at 2^32 - 1 restates the same generation | conf, core; probes | survived the oracle; killed by probe (C8B-5) |
| M40 | load.rs | no restatement at load | conf | killed |
| M41 | statement.rs | `due_now` ignored | conf | killed |
| M42 | statement.rs | resend never backs off | conf | killed |
| M43 | statement.rs | capped session sends its statement | conf | killed |
| M44 | statement.rs | Pending check removed in `poll_statement` | conf, core | equivalent (the node polls Paired sessions only) |
| M45 | statement.rs | no doubling | conf | killed |
| M46 | statement.rs | no ceiling | conf | killed |
| M47 | statement.rs | K-04 makes nothing due | conf | killed |
| M48 | statement.rs | K-04 shown every time | conf | killed |
| M49 | session.rs | K-04 shown mark never cleared | conf | killed |
| M50 | receive.rs | K-row refusal keeps the entry | conf | killed |
| M51 | receive.rs | K-row refusal not committed | conf | killed |
| M52 | receive.rs | statement state set after the receipt commit | conf, core | killed (core only) |
| M53 | receive.rs | type byte delivered with the content | conf | killed |
| M54 | carrier.rs | K-04 for a tag no session holds | conf, core | killed (core) |
| M55 | carrier.rs | oversize frame silent | conf | killed |
| M56 | send.rs | send gate and limit removed | conf | killed |
| M57 | codec.rs | caps cross-check removed | conf, core; probes | survived the oracle; killed by probe (C8B-6) |
| M58 | wiring.rs | mirror every peer's frames | core, conf; probes | survived the suites; killed by probe (C8B-7) |
| M59 | wiring.rs | mirror while §6.2 framing is in force | core, conf | survived (C8B-7, edge only) |
| M60 | wiring.rs | PAIR_START keeps the link peer | core, conf | equivalent (framing is reset with it) |
| M61 | rows.rs | statement in the install outputs | core | killed |
| M62 | outbox.rs | K-09 as a retryable refusal | conf | killed |
| M63 | outbox.rs | `accept` ignores the peer limit | conf | killed |
| M64 | outbox.rs | `Waiting` at every pump | conf | killed |
| M65 | delivery lib.rs | outbox `max_body` ignores the type byte | conf | killed |
| M66 | wallet adapter | ferry body one over the limit | wallet | killed |
| M67 | compose.rs | committed RESYNCs dropped when the statement fails | conf, core | survived (C8B-8) |
| M68 | receive.rs | K-06 not reported by `Session::on_frame` | conf | killed |
| M69 | session.rs | session-level K-04 removed | conf, core | survived (C8B-9) |
| M70 | caps.rs | stored peer fields not range-checked | conf, core | survived (C8B-12) |
| M71 | carrier.rs | node K-04 off by one | conf | killed |
| M72 | statement.rs | restatement at every load | conf | killed |
| M73 | statement.rs | K-09 not counted | conf | killed |
| M74 | caps.rs | K-06 restatement waits for the timer | conf | killed |
| M75 | caps.rs | `wants_ack` never set | conf | killed |
| M76 | outbox.rs | `accept` peer limit off by one | conf | killed |
| M77 | statement.rs | send limit off by one | conf | killed |
| M78 | statement.rs | C8O-23 rule without the owed check | conf, core | equivalent (K-09 implies `acked` 0) |
| M79 | receive.rs | empty user message not counted | conf, core | survived (C8B-12) |

Totals: 79 mutants; 61 killed by the existing suites; 4 equivalent; 14 survivors, of which 5 are killed by this review's probes and 9 remain (C8B-7 to C8B-12).

## Per-file verdict on `build_adjustments.md`

| File | Verdict |
|---|---|
| `node_support/mod.rs`, `wiring_support/mod.rs`, `caps_support/mod.rs`, wallet-link `support/mod.rs` | Sound. The exchange helpers use real ticks; callers assert the gates or send right after. `forged_statement` uses the code's own encoder, acceptable outside the oracle. |
| `m4b_review.rs`, `m4b_session.rs` | Sound: the type byte and the exchanged start only. |
| `c7_followups.rs`, `m7_fix_review.rs`, `node_fuzz.rs`, `boot_lease_power.rs` | Sound: the exchange added, assertions unchanged. |
| `m7_review.rs` | Sound. Counts moved by one statement entry (`the_four_trials_are_shared_between_sessions`: 32 sends, message 31), the hello still checked first, the body limit restated with the type byte and checked against `max_user_body`. |
| `m7_slice_review.rs` | Sound: promotion by a forged statement; the refusal checks are kept. |
| `node.rs` | Sound except `promotion_is_idempotent_when_the_table_commit_is_lost` (C8B-2). The boot-RESYNC pacing now counts RESYNCs and asserts that the other frames are statements; the capped-send chain is rewritten through the codec with the same position and lease. |
| `node_promotion.rs` | Sound: "before its commit" is read from the statement R holds, and a user message is delivered after the exchange. |
| `node_refusals.rs` | Sound. |
| `node_power.rs`, `node_ratchet.rs`, `node_rng.rs` | Sound: 30 user sends where 32 were, so the probe is still the 33rd frame of the epoch, the proposal. |
| `rule_b.rs` | Sound: one round fewer and one message fewer, because R's statement took entry 0. |
| `wiring_replace.rs` | Sound. The delayed and promoting first frames are statements; the "at most once" check is now "never" for a statement, and a user message is delivered once after the exchange. The hello test on the must-not-weaken list is unchanged. |
| `wallet-link/node_repair.rs` | Sound. |
| `conformance/tests/m2_heap_scan.rs` | Sound: the exchange added before the scans; the scanned steps and needles are unchanged. |
| `cairn-accept/checker_sensitivity.rs` | Sound: both faults re-planted with the same expected violations, the lost-RESYNC fault on two seeds where it was one. Both still fail on the planted fault (run above). |
| `cairn-delivery/support/mod.rs`, `review_probes.rs` | Sound: the exchange with gate premises; every violation and "each once" check unchanged. |
| `cairn-delivery/sizing_power.rs` | Sound, and strengthened: the run without a power loss must seal and deliver, or the sweep fails. |
| `cairn-delivery/src/lib.rs` unit test | Sound: `233 - 21 - 33 - 1`. |

## What this review did not cover

- Every sub-item of C8O-21 in the design note; only (e) and (f) were re-read.
- The F0 and M4b oracle adjustments beyond the F0 codec and state diff.
- §11 chunk objects as application messages: no code sends them.
- A link that drops or closes mid-exchange (the harness link is lossless).
- Multiple sessions per peer (R's "Beside" row) under the mirror, beyond reading.
- Timing side channels, and anything about the pairing or the derivations (unchanged by the slice).
- Any claim of security or of conformance to a frozen specification: the v0.4 text is a draft.

## Probe files added by this review

- `crates/cairn-core/tests/caps_u5_review_probes.rs`: four passing regression tests (C8B-3 to C8B-6).
- `crates/cairn-core/tests/wiring_u5_review_probes.rs`: one passing regression test (C8B-7).
- `crates/cairn-accept/tests/u5_review_probes.rs`: the measurement of C8B-1; it asserts no violation.

No file under `crates/*/src`, no oracle file, no existing test, nothing in `docs/spec/` and no `tests/vectors/` file was changed.
