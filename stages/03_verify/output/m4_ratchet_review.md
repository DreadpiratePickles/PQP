# M4 classical ratchet: independent review

**Verdict: FAIL**

Reviewed: branch `claude/phase1-takeover-review` at commit `257d329`, files `crates/cairn-core/src/ratchet.rs`, and the ratchet parts of `session.rs` and `codec.rs`. Specification: `docs/spec/cairn-wire-v0.3.md` revision 6, §9, §7.5, §4.2, §3, §13 rows R-01 to R-04. Reviewer wrote none of the code. Date: 2026-11-21.

The pure derivations (§9.1 step, five per-epoch keys, combiner inputs) match the specification text and both sides agree over three steps with an absorption. The state machine and its wiring into the session do not: a repeated proposal, which §9.1 requires the proposer to send, halts the session for good; no ratchet state is persisted, so one reboot after a step kills a direction and silently un-halts a halted session; a dropped run of frames leaves a stale chain key that silently kills a direction; §7.5 retention is not implemented. The existing tests miss 13 of 18 security-relevant mutations.

Return to stage 02 (build). Nothing here is a finding against the frozen specification.

## Commands and exit statuses

All run from the review worktree (detached at `257d329`; the worktree was created at `61aace5` and I moved it with `git checkout --detach 257d329`). No network, no installs, no commits.

| Command | Exit | Result |
|---|---|---|
| `cargo test -p cairn-core --locked` | 0 | 29 tests pass (braid 2, decode_fuzz 1, epoch0 12, ratchet 7, resync 7) |
| `cargo clippy -p cairn-core --all-targets --locked -- -D warnings` | 0 | clean |
| `cargo build -p cairn-core --target riscv32imac-unknown-none-elf --locked` | 0 | builds |
| `cargo test -p cairn-core --locked --test m4_review -- --nocapture --test-threads=1` (reviewer experiments, worktree only) | 101 | 15 experiments: 4 pass, 11 fail; each failure is a finding below |
| `python3.11 <scratchpad>/mutate.py "$PWD"` (18 one-line mutations, each run against `--test ratchet --test epoch0 --test resync --test braid --test decode_fuzz`, source restored after each) | 0 | 5 caught, 13 missed; table below |
| `git status --short` after the mutation run | 0 | only `?? crates/cairn-core/tests/m4_review.rs` (untracked reviewer file) |

`cargo-deny` and ProVerif are not installed; not run. `make verify` was not run (it needs both).

The experiment file is `crates/cairn-core/tests/m4_review.rs` in the review worktree `.claude/worktrees/agent-a4c3831f24df42551`. Each test asserts what the specification requires, so a failing test is the reproduction. It is not committed.

## Findings

### M4-F1 (critical): a repeated proposal halts the receiver permanently

- Where: `crates/cairn-core/src/ratchet.rs:507-511` (`echo_matches` compares with `self.sent`), `:396` (`sent` is set only by the proposer in `propose`), `:513-555` (`accept_proposal` stores neither the accepted `X_(c+1)` as the comparison value nor its `absorb`), used at `:472` and `:498-503`.
- Clause: §9.2 rows "Turn | RX_P(c-1, X, a) | X equals the stored X_c and a equals its absorb | Deliver body; no ratchet change" and the matching Proposing row; §9.1 Repetition ("The proposer repeats the same proposal ... in every DATA frame, as DATA_RK, until it receives a frame under epoch c+1").
- What happens: the accepting party never records the proposal it accepted. `self.sent` is `None` for it (or holds its own later proposal), so every repeat of the peer's proposal fails the echo check and returns `Halt(R01)`. The proposer must repeat, so the second DATA_RK that reaches the peer halts the session. Recovery is re-pairing in person.
- Reproduction: `e1_repeated_proposal_is_delivered_not_halted` (I sends 32 DATA, then two DATA_RK; R receives both): `E1 second DATA_RK at the receiver: Err(..)`, and R's next `send` fails. `e2_ratchet_turn_row_echo_of_stored_x_c` (ratchet only): `E2 state after the repeat: Halted`.
- The existing session test passes only because R answers after the first DATA_RK.
- Fix direction: on accept, store `(X_(c+1), absorb)` as "the stored X_c and its absorb" and compare repeats against that in Turn and Proposing; keep the proposer's own pending proposal separate. Add the Turn and Proposing echo rows, with a non-matching repeat, as tests.

### M4-F2 (critical): no ratchet state is persisted; a reboot after a step kills the session

- Where: `crates/cairn-core/src/session.rs:116-166` (`reload` sets `ratchet: None`, `absorb: AbsorbQueue::new()`, `next_recv: None`, `next_send: None` and takes both RSKs from the epoch-0 cold record); `:583-596` (`commit` always passes `None, None` for the cold record); `crates/cairn-core/src/codec.rs:67-88` (cold record holds only role, `th`, fingerprints, one `rk`, two RSKs) and `:124-169` (hot record holds one send chain and one receive chain).
- Clause: §8 Records (the cold record holds "the classical ratchet state (§9), the Braid state (§10), the absorb queue"; the hot record holds two sending chains and three receive chains); §7.3 step 4 and §7.4 step 7 (commit before release); R5 ("including across power loss"); roadmap Phase 1 gate "no dead session".
- What happens: `cs`, the state, `RK`, `x_(c+1)`, the stored `X_c`, the pending proposal, the cadence counter, the absorb queue, the newly computed receive chain and the proposer's next sending chain exist only in RAM. After any reboot the session has no ratchet: it never proposes again, it ignores a peer's proposal while delivering its body, and a chain computed for the next epoch is gone.
- Reproduction:
  - `e3_reboot_after_accepting_a_proposal_keeps_the_session_alive`: R accepts the proposal, reboots, replies under epoch 1 (I reads it and moves to epoch 1). `E3 R reads I's epoch-1 frame after R's reboot: Ok(None)`. The I to R direction is dead; nothing reports it.
  - `e3b_reboot_of_the_proposer_keeps_the_session_alive`: I proposes and reboots. `E3b rebooted proposer reads the peer's epoch-1 frame: Ok(None)`. The R to I direction is dead.
- Consequence for R4: with the ratchet gone, no later step and no absorption happens, so healing silently stops.
- Fix direction: put the whole ratchet (state, `cs`, `RK`, own X25519 secret, stored `X_c` and absorb, pending proposal, frames-sent counter), the absorb queue and every held chain into the records §8 names, and write the cold record in the same commit as the step. Add power-loss tests at each point: after the proposer's commit, after the receiver's commit, between commit and release.

### M4-F3 (critical): a stale next-epoch sending key replaces a later sending chain; one direction dies silently

- Where: `crates/cairn-core/src/session.rs:473-480` (`next_send.take()` installs `SendChain::new(epoch, key)` whenever the opened epoch equals the sending epoch), with `:446-448` (the proposer parks `CK_(c+1)` in `next_send`) and `ratchet.rs:488-493` (Proposing, RX_P(c+1): `cs` goes to c+2 without the session ever taking `next_send`).
- Clause: §9.2 row "Proposing | RX_P(c+1, X, a) | cs := c+1; then apply the Wait row"; §7.3 step 2 (send under the current sending chain); R3 (a superseded chain key must not stay held).
- What happens: if the first frame the proposer receives under c+1 is the peer's own proposal for c+2, the proposer moves to c+2 and `next_send` still holds `CK_(c+1)`. The next frame it receives under c+2 triggers `next_send.take()`, which replaces its correct epoch c+2 sending chain with a chain keyed by `CK_(c+1)` and labelled c+2. The peer cannot read anything it sends afterwards. No error, no halt.
- Reproduction: `e6_first_frame_under_next_epoch_is_a_proposal` (a relay drops R's 32 DATA frames of epoch 1, so R's 33rd frame, a DATA_RK, is I's first frame under epoch 1): the proposal is accepted, I's first epoch-2 frame is read, R's epoch-2 frame is read, then `E6 R reads I's next epoch-2 frame: Ok(None)`.
- Reach: a dropping relay (in the threat model) or 32 lost frames today. Once Braid keys reach the session queue, cadence rule (b) makes the peer's first frame under c+1 a proposal in the ordinary case, with no loss needed.
- Not key reuse: the `CK_(c+1)` chain was never used before. It is a silent, lasting divergence.
- Fix direction: tie each parked chain to its epoch and erase it when `cs` passes that epoch; install a sending chain only for the epoch it was derived for. Test the Proposing RX_P(c+1) row end to end with traffic in both directions after it.

### M4-F4 (important): a halt is not durable, and the halting frame is delivered after a reboot

- Where: `crates/cairn-core/src/session.rs:419-422` and `:493-499` (status set in RAM only; `apply_ratchet` returns before any commit; `Store` status is never written), `:387-393` (the entry is taken in RAM and the error return skips the commit).
- Clause: §13 R-01 to R-03 state change "Session Halted"; §9.2 row "Halted | any | Reject; show 're-pair in person'"; §1 "Drop is a reject that also consumes the matching key entry"; §7.4 step 7 and M2 (a frame is acceptable at most once).
- Reproduction: `e5_halt_survives_a_reboot`: R halts, `send` fails; after `Session::reload`, `E5 send after halt and reboot is_ok: true` and `E5 the halting frame replayed after reboot: Ok(Some([112, 50]))`. The frame that halted the session is accepted and its body delivered after the reboot, because its entry was never erased in the store and the reloaded session has no ratchet to check the proposal.
- Fix direction: on a halt, commit the erased entry and the Halted status (store table) before returning; `reload` must restore Halted and refuse.

### M4-F5 (important): §7.5 retention across epochs is not implemented

- Where: `crates/cairn-core/src/session.rs:481-491` (the previous receive chain is dropped the moment a frame of the new epoch is accepted); the session holds at most two receive chains (`recv`, `next_recv`), where §8 sizes three.
- Clause: §7.5 "Retention across epochs (review G3)": the previous epoch's receive chain is retained until 64 frames have been accepted in the new epoch or a further epoch begins, and its unused entries count toward the 64 skipped-key cap. §9.2: "Receive chains ... are held for every epoch from the retained one to the newest computed."
- Reproduction: `e7_previous_epoch_receive_chain_is_retained`: `E7 late epoch-0 frame after the first epoch-1 frame: Ok(None)`. `e7b_proposer_frames_under_c_after_the_switch`: `E7b late epoch-0 DATA_RK after R accepted an epoch-1 frame: Ok(None)`. Both late frames are authentic and lost.
- The two Task 12 units `m4-retention-across-epochs` and `m4-retained-entries-count-toward-skipped-cap` are missing.
- Fix direction: keep the previous chain as a retained chain with a 64-accept counter; erase it at 64 or at the next epoch; count its unused entries in `Skipped`'s cap.

### M4-F6 (important): `RK_0` and the epoch-0 resync keys stay in the store for the session's life

- Where: `crates/cairn-core/src/session.rs:101-109` (cold record written once at `establish` with `keys.rk` and both RSKs), `:583-596` (never rewritten).
- Clause: §9.1 "`RK_c` is erased in the same commit that computes `S_(c+1)`"; §7.7 "M1 erasures the model must include": full state never contains "`RK_c` after `S_(c+1)` is computed"; §7.7 M1 limits RESYNC exposure to epochs whose `RSK` is still held.
- Reproduction: `e4_rk0_is_not_in_the_store_after_the_step`: `E4 I's cold record still holds RK_0 after epoch 1: true` (the test stops at I; R's cold record is written by the same code and is never rewritten either).
- Why it matters: `healing.pv` and `healing_queue.pv` assume this erasure (model/README.md and §7.7). Code that keeps `RK_0` is outside what H1a and H1b were shown for.
- Fix direction: rewrite the cold record in the step's commit with `RK_(c+1)` and the live epochs' RSKs only.

### M4-F7 (important): resync keys are not switched with the epoch

- Where: `crates/cairn-core/src/session.rs:438` (`send_rsk` is overwritten with `RSK_(c+1)` as soon as the proposer computes the step, while it keeps sending under c until answered); `:434-437` (the receive-direction RSK of the new epoch is dropped); `:91`, `:156` (`window` is built only at establish and reload and never re-keyed); `:131-140` (after a reboot both RSKs are epoch 0's whatever the chain epochs are).
- Clause: §7.2 ("Each classical epoch c gives each direction d a chain key `CK_d,c` and a resync key `RSK_d,c`"); §7.6 `resync_entry(j) = Expand(RSK_d,c, ...)`; §9.1 Repetition (proposer keeps sending under c); R5.
- Evidence:
  - By reading: after any step, a RESYNC sent without a reboot is sealed under the new epoch's RSK while the peer's window still holds epoch-0 tags, so it cannot be recognised. I could not make the session emit a non-boot RESYNC in a short test, so this half has no experiment.
  - `e8_boot_resync_after_a_ratchet_step`: after a reboot in epoch 1, R's boot RESYNC is opened by I (`Ok(None) with 1 AEAD trials`): it announces epoch 1 and is sealed with `resync_entry(RSK_r2i,0, 1)`, the wrong epoch's key.
  - `e8b_resync_entry_not_reused_across_epochs_after_reboot`: a boot RESYNC in epoch 0 and a boot RESYNC in epoch 1 (same keys, same block 1) carry the same tag `[e1, 60, 55, d2]` and differ in content: the same resync entry (key, nonce, tag) sealing two plaintexts. This was shown with two runs from identical keys. In one device history it needs an epoch-0 RESYNC at the same block by a non-boot rule (a reboot in epoch 0 removes the ratchet, finding F2); I did not demonstrate that single history.
- Fix direction: carry send and receive RSK per chain, switch each with its chain, re-key the window when the receive chain changes, and persist them per epoch.

### M4-F8 (important): the LIMIT event and the absorb queue are not wired into the session

- Where: `crates/cairn-core/src/session.rs` has no `RatchetEvent::Limit` and no way to push to or confirm `self.absorb` (grep for `Limit` and `absorb.` in `session.rs`: no hits besides the field and the `on_event` arguments). `ratchet.rs:310-315`: Turn + LIMIT returns `Refuse` as well as setting the flag.
- Clause: §9.2 rows "Turn | LIMIT | Treat cadence as met at the next SEND", "Wait | LIMIT" and "Proposing | LIMIT"; §9.1 Absorption and cadence rule (b); §7.2 (counter maximum handled in §9).
- Evidence: `e11_limit_forces_the_proposal` passes at the ratchet level (`Turn+LIMIT effect is Refuse: true`, then the next SEND proposes), so the flag works; nothing calls it. In a session the absorb flag is always 0, so no post-quantum key can ever be absorbed (R2 and R4 for the ratchet are unreachable until Task 13's hook exists; `docs/status.md` row 13 says the hook is not wired).
- Also unbound: `AbsorbQueue::push` returns `CoreError::Halted` on a third key (matches the 2026-11-20 ruling), but no caller exists in the session to turn that into a halt.
- Fix direction: raise `Limit` from the send path at the counter limit; add the session entry points for Braid output keys and confirmation, halting on a refused push.

### M4-F9 (minor): arithmetic overflow panic in the public machine

- Where: `crates/cairn-core/src/ratchet.rs:498` and `:501` (`epoch + 1`); the guard at `:435` covers only `cs == 0`.
- Clause: R9, CLAUDE.md "no panic on any input".
- Reproduction: `e9_no_overflow_on_epoch_u32_max`: Proposing with `cs = 1`, `RxProposal { epoch: u32::MAX }` panics at `ratchet.rs:498:27` (debug build; a release build wraps). The epoch comes from the session's own chains, not from the air, so a radio frame cannot reach it today.
- Fix direction: compare with `self.cs.checked_sub(1) == Some(epoch)`.

### M4-F10 (minor): the epoch counter saturates instead of stopping

- Where: `crates/cairn-core/src/ratchet.rs:376`, `:412`, `:487`, `:531` (`saturating_add(1)`).
- Clause: §9 "classical epoch c (u32)"; R5. The specification has no row for classical epoch wrap (B-05 covers only the Braid epoch).
- By reading only: at `cs = u32::MAX` a step derives a new secret for the same epoch number, so two different chains carry one epoch label. Needs 2^32 steps; not reachable in practice. No experiment.
- Fix direction: halt before the step; propose a specification row at the next revision.

### M4-F11 (minor): `rng: None` gives no error signal, and the R-04 test does not test R-04

- Where: `crates/cairn-core/src/ratchet.rs:347-350`; `crates/cairn-core/tests/ratchet.rs:85-101`.
- Clause: §13 R-04 "Do not propose; send DATA instead; show error".
- Evidence: the behaviour is right (`e10_r04_with_cadence_met` passes: cadence met, `rng: None`, one `SendData`, state Turn). No effect or error tells the caller to show the error. The existing test sends its `None` at frame 32, when cadence is not yet met, so it never reaches the branch: mutation MU6 (halt on `None`) is missed.
- Fix direction: add a `ShowError`-style effect; fix the test to use the 33rd frame.

### M4-F12 (minor): transient copies of secrets, and a duplicate key schedule

- Where: `crates/cairn-core/src/ratchet.rs:238`, `:379`, `:390`, `:394`, `:534`, `:545` and `session.rs:70-77`, `:133-138`, `:180` (`SecretBytes::new(*x.expose())` copies the bytes through an unwiped temporary); `session.rs:599-625` repeats `ratchet.rs:134-154` (`EpochKeys`, `expand_label`, `epoch_keys`).
- Clause: R3 / R10 intent; `SecretBytes` doc ("a copy of a secret is a second thing to wipe").
- Evidence: reading only. Types are sound: `SecretBytes` has no `Clone`, a redacting `Debug` and zeroizes on drop; `Queued`, `EpochKeys`, `Ratchet`, `RatchetEffect`, `RatchetEvent` derive nothing; no error variant carries key bytes. The pending proposal keeps a second copy of `x_(c+1)` (`ratchet.rs:392-395`) that is never read.
- Fix direction: move instead of copy where possible; drop the unused second copy; one `epoch_keys`.

### M4-F13 (minor): receive-chain swap is left in place after a miss

- Where: `crates/cairn-core/src/session.rs:360-368`.
- What happens: a frame whose tag matches neither chain (the common case, §7.4 step 3) leaves `recv` and `next_recv` swapped. Lookup still works because the next frame swaps again, but `commit` (`:589`) then stores whichever chain is in `recv`, `take_resync` reports that chain's epoch and block as the acknowledgement (`:249-250`), and `recv_resync` checks the RESYNC epoch against it (`:546`). So which unauthenticated frame arrived last decides which chain is persisted and acknowledged.
- Clause: §1 "Reject ... change no state"; §13 M-03 "State change: None".
- Evidence: reading only; no experiment.
- Fix direction: look up across all held chains without moving them.

### M4-F14 (minor): a body between `max_frame - 54` and `max_frame - 21` bytes cannot be sent while a proposal is pending

- Where: `crates/cairn-core/src/session.rs:279-282`.
- Clause: §7.1 DATA body "at most the carrier's frame limit minus 21"; §9.1 Repetition. The specification does not say what a proposer does with a body that fits DATA but not DATA_RK.
- Evidence: reading only. With a silent peer the refusal lasts as long as the proposal is unanswered.
- Fix direction: needs a ruling (note for the specification owner), not a code guess.

## §9.2 table against the code

| Row | Code | Result |
|---|---|---|
| Wait, SEND | `ratchet.rs:327-330` | correct |
| Wait, RX_D(c) or RX_D(c-1) | `:419-423` | correct at the machine; the c-1 chain is not retained by the session (F5) |
| Wait, RX_P(c) guards pass | `:446-460`, `:513-555` | derivation and next state correct; `x_c` dropped, queue popped; the accepted X and absorb are not stored (F1); nothing persisted (F2) |
| Wait, RX_P(c) guard fails | `:519-530` | R-02 and R-03 halt; halt not durable (F4) |
| Wait, RX_P(c-1) | `:453-455` | halts R-01; c = 0 guarded by `self.cs > 0` |
| Wait, LIMIT | `:316` | Refuse at the machine; never raised (F8) |
| Turn, SEND, cadence not met or RNG failed | `:343-350` | correct; no error signal (F11) |
| Turn, SEND, cadence met | `:357-408` | derivation correct; "commit" is the session's hot commit only, which stores no ratchet state (F2) |
| Turn, RX_D(c) or RX_D(c-1) | `:419-423` | correct at the machine; F5 |
| Turn, RX_P(c-1) matching | `:471-474` | **wrong**: always halts (F1) |
| Turn, RX_P(c-1) otherwise | `:475` | halts |
| Turn, RX_P(c) | `:468-470` | halts |
| Turn, LIMIT | `:312-315` | flag set, but also returns Refuse; never raised (F8) |
| Proposing, SEND | `:331-338` | correct |
| Proposing, RX_D(c+1) | `:412-418` | correct at the machine |
| Proposing, RX_P(c+1) | `:488-494` | machine correct; session installs a stale chain later (F3) |
| Proposing, RX_D(c) or RX_D(c-1) | `:419-423` | correct at the machine; F5 |
| Proposing, RX_P(c-1) matching | `:498-503` | **wrong**: compares with the party's own pending proposal, so the peer's repeat halts (F1). Lines 498 and 501 are the same test twice; the second lacks the `cs > 0` guard and can overflow (F9) |
| Proposing, RX_P(c) or non-matching | `:495-497`, `:504` | halts |
| Proposing, LIMIT | `:316` | Refuse; never raised (F8) |
| Halted, any | `:297-299` | returns `Halt(M10)`; lost on reboot (F4) |
| Extra behaviour | `:424` | RX_D under any other epoch halts with R-01. The specification says such frames have no tags; not reachable through the session as far as I traced |

## §9.1 derivations against the specification text

Checked against spec lines 704-721 and §4.2 lines 113-120, by reading and by `e12_three_steps_agree_with_absorption` (both sides derive equal `RK`, `CK` and `RSK` for both directions over three steps, absorb = 1 at step 2 only, both queues pop at the same step, the root key never repeats).

- Combiner label `cairn/v1/ratchet/step` (spec line 88, `labels.rs`), suite `0x01`, `fp_I`, `fp_R`, `th` in that order: matches (`ratchet.rs:198`, `combine.rs`).
- `ctx = u32(c+1) || u64(e_abs)`, big-endian: matches (`ratchet.rs:169-172`).
- Components in order `root` (RK_c, "", ""), `x25519` (dh, ct = X_(c+1), pk = X_c), `braid` only when absorbing: matches (`ratchet.rs:173-197`).
- Five Expand labels (spec lines 714-718): match (`ratchet.rs:144-151`).
- Turn by parity (line 701): `ratchet.rs:275-280`, matches.
- Cadence (a) 32 frames, proposal on the 33rd; (b) oldest key confirmed (line 725): match at the machine; (b) unreachable in a session (F8). The counter counts only `SEND` events, not RESYNC, CHUNK or ACK frames; the specification says "frames".
- Zero DH: `cairn_primitives::x25519::dh` rejects an all-zero output in constant time; both the proposer and the receiver halt R-03.
- None of this is pinned by an existing test: mutations MU2, MU7, MU8, MU10, MU11, MU13 and MU14 all pass the existing suite.

## Mutation table

Each mutation was applied alone, the existing tests run (`--test ratchet --test epoch0 --test resync --test braid --test decode_fuzz`), and the source restored.

| ID | Mutation | Exit | Result |
|---|---|---|---|
| MU1 | Receiver does not replace `RK_c` at accept (old root kept) | 0 | **missed** |
| MU2 | Component order: x25519 before root | 0 | **missed** |
| MU3 | Receiver accepts an all-zero DH | 101 | caught (`m4_proposal_round_trip_and_zero_dh_halts`) |
| MU4 | Proposer absorbs an unconfirmed oldest key | 0 | **missed** |
| MU5 | Queue bound 3 | 101 | caught (`m4_queue_holds_two_and_refuses_a_third`) |
| MU6 | RNG failure with cadence met halts instead of sending DATA | 0 | **missed** |
| MU7 | `ct` and `pk` of the x25519 component swapped | 0 | **missed** |
| MU8 | `ctx` uses u32(c) instead of u32(c+1) | 0 | **missed** |
| MU9 | R-02 guard removed | 101 | caught |
| MU10 | i2r and r2i chain labels swapped | 0 | **missed** |
| MU11 | `e_abs` left out of `ctx` | 0 | **missed** |
| MU12 | Cadence 31 frames | 101 | caught (session test) |
| MU13 | `fp_I` and `fp_R` swapped in the step | 0 | **missed** |
| MU14 | Braid key not mixed into the step | 0 | **missed** |
| MU15 | Wait accepts a proposal under any epoch | 0 | **missed** |
| MU16 | Turn accepts a peer proposal on its own turn | 101 | caught |
| MU17 | No commit before a DATA_RK frame is returned | 0 | **missed** |
| MU18 | Proposer drops its own X25519 secret right after proposing | 0 | **missed** |

5 caught, 13 missed. The derivations have no known-answer vector and no two-party agreement test; `m4_step_matches_combine_and_five_derivations` checks only that the output is 32 bytes and that two chain keys differ.

## Coverage against plan Task 12

"Tested" means by the existing suite, not by my experiments.

| Unit | Status |
|---|---|
| Interface (`EpochKeys`, `epoch_keys`, `step`, `AbsorbQueue`, `RatchetState`, `RatchetEvent`, `RatchetEffect`, `Ratchet::on_event`, `state`) | implemented; `epoch_keys` returns `Result` and `push` returns `Result` (the latter per the 2026-11-20 ruling) |
| `conformance/tests/m4/*.rs` | missing |
| Row Wait/SEND | implemented, untested |
| Row Wait/RX_D | implemented, untested |
| Row Wait/RX_P accept | implemented + tested (state and effects only, not key values) |
| Row Wait/RX_P guard fails (R-02, R-03) | implemented + tested |
| Row Wait/RX_P(c-1) (R-01) | implemented, untested |
| Row Wait/LIMIT | implemented in the machine, untested, not wired |
| Row Turn/SEND no proposal | implemented + tested (cadence-not-met half only) |
| Row Turn/SEND proposal | implemented + tested |
| Row Turn/RX_D | implemented, untested |
| Row Turn/RX_P(c-1) matching | **wrong** (F1) |
| Row Turn/RX_P(c-1) otherwise | implemented, untested |
| Row Turn/RX_P(c) | implemented + tested (at c = 0) |
| Row Turn/LIMIT | implemented with an extra Refuse, untested, not wired |
| Row Proposing/SEND | implemented, untested |
| Row Proposing/RX_D(c+1) | implemented + tested (session test) |
| Row Proposing/RX_P(c+1) | implemented in the machine, untested; **wrong** in the session (F3) |
| Row Proposing/RX_D(c), RX_D(c-1) | implemented, untested |
| Row Proposing/RX_P matching | **wrong** (F1) |
| Row Proposing/RX_P otherwise | implemented, untested |
| Row Proposing/LIMIT | implemented in the machine, untested, not wired |
| Row Halted/any | implemented, untested; not durable (F4) |
| c = 0 variants of the c-1 rows | implemented (guards `self.cs > 0`); one tested (Turn at c = 0) |
| R-01 | implemented, partly tested |
| R-02 | implemented + tested |
| R-03 | implemented + tested (receiver side only) |
| R-04 | implemented, untested (the test misses the branch, F11) |
| `m4-five-derivations` | implemented, untested (MU10 missed) |
| `m4-step-context-and-components` | implemented, untested (MU2, MU7, MU8, MU11, MU13, MU14 missed) |
| `m4-turn-by-parity` | implemented, untested beyond epoch 0 |
| `m4-zero-dh-rejects` | implemented + tested |
| `m4-absorb-oldest-only-when-confirmed` | implemented, untested (MU4 missed) |
| `m4-pops-at-same-step-both-sides` | implemented, untested |
| `m4-cadence-a` | implemented + tested |
| `m4-cadence-b` | implemented + tested at the machine; unreachable in a session (F8) |
| `m4-proposal-repeats-until-answered` | proposer side implemented, untested; receiver side **wrong** (F1) |
| `m4-proposer-reads-next-epoch-early` | implemented + tested (session test) |
| `m4-own-secret-kept-until-next-proposal` | implemented in RAM, untested (MU18 missed); not persisted (F2) |
| `m4-rk-erased-in-step-commit` | **wrong**: replaced in RAM, kept in the store (F6); untested (MU1 missed) |
| `m4-retention-across-epochs` | **missing** (F5) |
| `m4-retained-entries-count-toward-skipped-cap` | **missing** (F5) |
| `m4-limit-forces-proposal` | implemented in the machine, untested, not wired (F8) |

## Absorb queue and the model

- Oldest-only, confirmed-only on the proposer, held-or-halt on the receiver, pop on both sides in the same step, bound two, third push refused with the queue unchanged: all as §9.1 and the 2026-11-20 ruling say, at the machine level (`ratchet.rs:92-126`, `:363-371`, `:519-530`; `e12`).
- Order against `healing.pv` / `healing_queue.pv`: in RAM the proposer pops and computes the step when it proposes, and the receiver when it accepts, as modelled. The stored state departs from the model's erasure assumptions (F6) and the popped state is not stored at all (F2), so the models' results do not cover a device that has rebooted or whose flash is read.
- Forged or replayed absorb flag: a replayed DATA_RK finds no tag at the machine level; after a reboot the un-erased entry of a halting frame is accepted again (F4). With a forged flag from a state-copy holder the two queues can name different oldest keys and the sides derive different keys with no halt; that is the stated, unclaimed gap of the ruling and I found nothing beyond it. No panic and no key reuse found on this path. I did not test it through a session, because a session cannot be given queue entries (F8).

## What I did not check

- `make verify`, `cargo-deny` and the ProVerif models: tools not installed; not run.
- The message chain, resync rules and Braid themselves (other reviewers), except where the ratchet wiring touches them (F3, F5, F7, F13).
- Power loss inside a store commit (the `cairn-store` fault points): F2 makes every ratchet path fail a plain reload first, so finer injection would not add information until state is persisted.
- The 10,000-conversation simulation and any held-out suite: not run; none exists for M4.
- RAM erasure itself (that a dropped value is wiped): taken from `SecretBytes::drop`; not observed. Stack temporaries (F12) by reading only.
- Constant-time behaviour of the echo comparison and of the queue.
- The non-boot half of F7, and F10, F13 and F14: by reading only, no experiment.
- A single-history reproduction of the resync entry reuse in F7.
- Release-profile behaviour of F9 (expected to wrap, not run).
- The diff `origin/cursor/phase1-delegated-defaults-a4a5..origin/cursor/phase1-ratchet-a4a5` for scope and weakened tests: I reviewed the code at HEAD only.
