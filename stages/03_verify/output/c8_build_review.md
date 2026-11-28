# C8 build review: the U5 slice (R7-C8), merged ahead of its review

Verdict: INTERIM (tasks 1 to 3 written; the code review, the mutant pass, the probes and the acceptance run follow in the final version of this file).

This is an AI review, not a human cryptographer's. It makes no security claim. The reviewer wrote none of the reviewed work.

## Scope

The slice is `git diff ef0b6db..origin/P=QP` (pull requests 56 and 58 into `P=QP`, tip `dc36298`). Review branch `pqp/review-u5-slice`, cut from `origin/P=QP`.

## 1. Round 3 of the C8 oracle (delta review)

| Finding | Closed? | Evidence |
|---|---|---|
| C8O-17 | Yes | `conformance/tests/f0/codec.rs` now tests versions `[0, 1, 2, 4, 0xFF]` and asserts each differs from 3. |
| C8O-18 | Yes, in the units | K-09 is now a case of `c8-k-rows-counted` and `c8-k-rows-erase-the-entry`; `c8-acknowledged-rollback-moves-own-generation` has the older K-06 statement after generation 2 and checks that the limit does not move. The mutant pass (final version) re-runs both survivors of round 2. |
| C8O-19 | Yes | Draft §7.8.1 last paragraph now says a K-06 or K-08 statement reaches the §9 rows. Unit `c8-halting-data-rk-statement-still-halts` checks valid, K-06 and K-08 statements in a halting DATA_RK, and the K-03 contrast. |
| C8O-20 | Yes | The F0 fixture now takes the caps state from a fresh full session (`f0/state.rs::fresh_counters`); `CapsState::from_bytes` and `codec::cross_check` refuse own generation 0 and `acked` above own (S-02); unit `c8-impossible-capability-state-does-not-decode` checks the codec and `Session::load`. |
| C8O-21 | Spot-checked: yes | Design note §3a now says what an old wallet-link node does with a statement; §13 category 1 names the three ticks. Not every sub-item was re-read. |
| C8O-22 | Yes | Draft K5 names the wallet-link ferry piece and what such a body can do. |
| C8O-23 | Yes, with a weak last step | Draft §7.8.5 gate paragraph and `statement.rs::note_gated_send`. Unit `c8-gated-send-makes-statement-due` is weak in its last step (see C8B-3 in the final version). |
| C8O-24 | Yes | Draft K1 states the rollback case beside the sender-silent window. |
| C8O-25 | Yes | Design note §13 states that the round-2 prototype was the designer's adaptation; the two session-level units exist in `c8/session.rs` and are named merge conditions. |

### The three merge-condition units

- `c8-halting-data-rk-statement-still-halts`: asserts what its name says. A build that refused K-06 or K-08 before the §9 rows fails it, and so does one that let a K-03 body reach them. It does not check that the halted frame left the capability state unchanged; the code does not change it (the ratchet row runs first), so this is a gap in the unit, not a defect.
- `c8-statement-in-data-rk-through-the-exchange`: strong. It drives the real exchange through `Session::poll` with no stored state written, then a restatement in a DATA_RK that repeats the proposal, and checks that R steps on it, answers under epoch 1, and obeys the new limits.
- `c8-capped-session-holds-its-statement`: asserts the hold over three polls and the release after the cap is released. A build that sends while capped fails either the assertion or the `must` (the send row refuses).

## 2. The C9 re-freeze

`git diff ef0b6db..origin/P=QP -- conformance/tests/c9.rs conformance/tests/c9/units.rs` removes only an import, a doc comment, the one-line `R` boot (now `boot_cfg` with a profile) and the `max_body` premise, which is restated with the type byte taken off and checked twice (against the draft's reader and against `max_frame - 21 - 33 - 1`). Every send-once, commit-before-release, power-loss, sizing, RNG-gate and heap-scan assertion is unchanged. The exchange is added in `World::build` and after the two re-pairings, with premises that both gates are open.

The two new units pin what the ruling says:

- `c9-a-body-queued-before-the-exchange-waits-and-is-sent-once`: shown `Waiting` once over four pumps, no attempt, no write on either of I's media, the body kept across a power loss, sent as one message frame at the first pump after the exchange, delivered once, never offered again.
- `c9-a-body-over-the-peer-limit-is-refused-and-blocks-nothing`: I on Meshtastic, R on MeshCore. Over the peer's limit is `BodyTooLong` with nothing written; at the limit is taken; the body queued before the exchange becomes `NotSent(TooLong)` once, keeps its body, and the two entries behind it are delivered once each in order.

## 3. Adjusted tests (`stages/02_build/loop/c8/build_adjustments.md`)

Every removed line in every listed file was read (`git diff ef0b6db..origin/P=QP -- <file> | grep '^-'`). Per-file verdicts are in the table at the end of the final version. In short: no halt, heap-scan, power-loss or commit-before-release assertion was removed; the two wiring tests named as unchanged are unchanged; the planted faults are re-planted on other seeds with the same expected violations, and the lost-RESYNC fault is now planted on two seeds where it was one. One adjusted power-loss test lost the force of its "delivered twice" check (C8B-2 in the final version).
