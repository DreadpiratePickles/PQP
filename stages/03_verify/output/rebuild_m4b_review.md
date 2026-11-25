# Milestone M4b (the ratchet wired to the session): Stage E independent review

**Verdict: PASS WITH FIXES.** No defect was found in the implementation. The fixes are tests: eleven mutations that no test stage I ran had held are now held by `crates/cairn-core/tests/m4b_review.rs`, and two more (O64, O65) are held only by a heap scan this reviewer may not write (M4bR-1, open, owner or oracle author).

Reviewed: branch `m4b/build-kimi` at `fbc9db8`, diff `db3b708..fbc9db8`, against `ORACLE_m4b` = `eea9a14` (10 frozen paths), on `ORACLE_m3` = `2d5651e`, `ORACLE_m4a` = `9f05b87`, `ORACLE_f0` = `8617111`. Date 2026-11-25. No line of `crates/*/src`, of a frozen oracle file, of a vector or of an existing test was changed by this review. Added: `crates/cairn-core/tests/m4b_review.rs` (20 tests, all pass at `fbc9db8`) and this page.

Who: one AI session (Claude Opus 5.5) that wrote none of the M4b code or oracle. **No human cryptographer has seen this.** M3 and M4a were reviewed elsewhere and are not redone.

## Source review

Read in full: `session.rs`, `session/*`, `chain/recv.rs`, `skipped.rs`, `codec.rs`, `codec/hot.rs`, `ratchet/machine.rs`, and the `chain.rs` diff. No defect found.

1. Commit before release on the staged path, every receipt and every step: table row, erase the entry, advance, apply, G12, count, one commit, release. A halting receipt erases the entry and stores Halted only.
2. The undo holds the hot snapshot, the cold copy, the RAM sync state and `cold_dirty`. Each is restored by a rollback. Cold, RAM sync and `cold_dirty` are each load-bearing (O20, O22, O21). The hot restore was not mutated on its own; the refused-commit tests and the conversations compare it after every refused call.
3. The legacy adapters stay ahead of a failed store by their ruling; the store is stopped on a medium error.
4. R9: the added code has no panic, unwrap, indexing or unchecked arithmetic (grep of the diff, clippy below). No `==` on `expose()` output added.
5. Notes, none a defect: the codec does not cross-check the skipped rows' epochs, `proposed.epoch == cs + 1`, or an ahead chain at cs+1 in Turn. The session's own checks (O35, O36) are the last line of defence for such a record, and two new tests hold them. `commit_and_release` on an already stopped store returns `Store(e)` without `ram_halt` for a halting receipt; safe, because the store refuses everything until a boot. Key copies on the stack are not wiped (class of M2-F5 rest; existed before M4b). Legacy sends in a session with no ratchet send DATA at LIMIT (no ratchet to refuse it).

## Findings

| ID | Class | What | State |
|---|---|---|---|
| M4bR-1 | Important, test, **open** | O64 (a popped key left in its queue slot) and O65 (`push_other` lets the vector move, leaving an RSK in a freed 224-byte block) survive every suite. **The real code is clean**; the mutants leak, shown by a heap probe in a scratch copy (real code: no hit; O64: hit at 5,680 bytes with two queued keys; O65: hit at 224 bytes). Only a global allocator can see it. The only file allowed one is `conformance/tests/m2_heap_scan.rs` (controller's ruling on M2R-6), an existing protected test this review may not edit. Spec lines 723, 737 and 742 (the popped key is erased) and R10. Test text below | For the oracle author or owner: append the two tests |
| M4bR-2 | Important, test, **fixed** | O78: a halt on the legacy receive path could be kept in RAM only (R7-26 (i)). Legacy path: no Node session has a ratchet today | Test `a_halt_on_the_legacy_receive_path_is_stored` |
| M4bR-3 | Important, test, **fixed** | O35, O36: a switch to an epoch not proposed and a second chain for a held epoch were not held by any stage run | Two `*_is_refused` tests |
| M4bR-4 | Important, test, **fixed** | O22, O21: a rollback that does not restore the RAM resync state (a boot RESYNC lost) or `cold_dirty` (a cold write where plan 1.1 allows none) | `a_refused_acceptance_keeps_the_boot_resync_owed`, `a_refused_step_leaves_no_cold_write_owed` |
| M4bR-5 | Important, test, **fixed** | O53 (a two-epoch advance drops the chain between, R7-07) and O34 (a retained-epoch message clears the current chain's kept RESYNC, G12) | `an_advance_by_two_epochs_retains_the_chain_between`, `a_late_retained_message_keeps_the_kept_resync_of_the_current_chain` |
| M4bR-6 | Minor, test, **fixed** | O26, O27: R7-27's table order of message and resync candidates. R7-27 says any fixed order is safe | Two `*_is_tried_first_*` tests |
| M4bR-7 | Minor, test, **fixed** | O72 (an ahead-block drop parks nothing) and O24 (the legacy proposal writes no cold record) | Two tests |
| M4bR-8 | Note | `stages/02_build/loop/m4b/gaming_checks.txt` says the acceptance-list diff against `8617111` is empty. It is not: `review_m2.rs` lost one `#[ignore]` in `9c094fc` (M3 Stage E). M4b did not do it and it makes the gate stricter | Record |
| M4bR-9 | Note | `make conformance-done` runs 23 M1 tests only on this branch: the M3, M4a and M4b checklists are not flipped. It is no evidence for M4b | Record |

Reachability of M4bR-1: Node's sessions are made by `establish_as` with no ratchet, so neither mutant's code runs for them today. It is reachable for `establish_full` sessions.

## The eight choices under "Choices that need a ruling" (independent view)

1. **Accept.** Line 586 says the contact holds at most 64 across its live and retained chains; enforcing it before each receipt commit (lines 586, 590) does that. One caveat: R7-09 is unruled, so where option 2 applies the set is not exactly the top 64 (one newer entry may be lost). `e16` stays ignored; the owner's decision on R7-09 stays open and does not block this.
2. **Accept.** R7-27 fixes exactly this order (sessions, then message entries by epoch and counter, then resync entries by epoch and block). Now held by tests (O26, O27).
3. **Accept.** R7-33 and R-04: at LIMIT in Turn with the RNG test failed nothing is sealed. The legacy path cannot return the notice, so `Reject(M10)` is the only refusal it can make; R-04 is still shown by the new path. The legacy R-06 halt as `HaltedBy` is R7-12's halt reported correctly. Remove with the legacy path at M6.
4. **Accept as temporary.** RAM ahead of the store only skips entries (lines 569, 589), the store is stopped on medium errors, and O24 is now held by a reload test. Delete with the legacy path at M6.
5. **Accept.** No ratchet means no step and no retained chain (line 590); counting would change M2's stored bytes (R7-07).
6. **Accept.** `Capped` is a send cap that a RESYNC can release; `EpochLimit` is final (R7-12). Plan 1.5 item 1 and 1.7 put the cap check first, and checking it first cannot hide a permanent error: the next send after the release reports it. Spent at c = 2^32 - 1 is `EpochLimit` (O39, O40 held by the oracle).
7. **Accept.** G14 and G1: the replaced chain takes its RAM with it; a report or a pending reply of the old chain must not act on the new one. It means a boot RESYNC owed for the old chain is dropped at a switch; that is right, the chain is gone. Rolled back correctly when the commit fails (new test M4bR-4).
8. **Accept.** The literal command fails in the path dependency `cairn-chunk` (23 errors, not M4b code). With `--no-deps` it exits 0 and no flagged line is in a file M4b wrote. Same as M3's O-C. Better: write the check with `--no-deps` in the plan.

## Legacy code and adapters still reachable from Node

`node.rs` calls: `Session::reload` (238), `take_resync` (274, 390, 502), `send_check` (278, 501), `establish_as` (364), `mark_hello` (389, a no-op), `candidate_count` (426), legacy `receive` (438), legacy `send` (512), `tick` (543). Inside the session those reach `legacy_commit`, `defer`/`deferred`, `legacy_point`, and the `!receipt.staged` branches of `receive.rs`. Not reachable from Node: `establish_ratcheted`, `recv` (the public one; its inner `receive` is), `establish_full`, `load`, `on_frame`, `send_message`, `poll`. So Node still runs no ratchet, and the M4b ratchet code is reached only by tests and by callers of `establish_full`/`load`. No `legacy.rs` file is left; stale comments naming one remain in `ratchet.rs` (6, 152) and `resync.rs` (6, 24), both pinned by F0.

## Mutations

95 edits in disposable copies, each in its own target directory. **Killed 93 (82 by an existing suite, 11 only by the new tests), equivalent 0, open 2 (O64, O65; real, not equivalent).** Killed means a named test failed by assertion or by a test's own panic on a result it did not expect. No kill was a compile error or a panic inside the mutated source. P03 and P06 are caught indirectly (the codec's cross-check refuses the state, and the test rejects that error).

- Plan list: 21 items, 22 edits (P13 is two), all killed. Old M4 survivors: 13 edits (MU1, 2, 4, 6 to 8, 10, 11, 13 to 15, 17, 18), all killed, every one that still maps to code.
- Own: 60 (O01 to O81 with gaps), session wiring, 58 killed.
- "Only by the new tests" means: the narrow stages of that mutation in the frozen suites, and for some the cairn-core run too, did not fail. The whole f0, m3 and m4a targets were not run against O21, O22, O24, O26, O27, O34, O35, O36, O53, O72, O78; O22 and O34 ran all of `m3_`/`m4_` or a large part. I therefore do not claim that the frozen oracle misses each of them, only that nothing I ran before the new test did.
- O64 and O65 ran the heap scan and the whole cairn-core target. They change no output, so the other suites cannot see them; that is an argument, not a run.

| ID | Mutation | Result | Killing test |
|---|---|---|---|
| P01 | cadence (a) counts RESYNC | killed | `m4_cadence_a_ignores_resync` |
| P02 | cadence count not zeroed at the epoch change | killed | `m4_cadence_count_in_hot_record_zero_at_epoch_change` |
| P03 | turn parity inverted | killed | `m4_cadence_a` |
| P04 | echo rows ignore absorb | killed | `m4_s13_r_01` |
| P05 | proposer pops at acceptance | killed | `m4_s9_2_rows_through_session` |
| P06 | receiver does not store X | killed | `m4_s9_2_rows_through_session` |
| P07 | RK_c kept after the step (session) | killed | `m4_rk_erased_in_step_commit` |
| P08 | x_c kept after Wait/RX_P | killed | `m4_own_secret_kept_until_next_proposal` |
| P09 | retention ends at 63 | killed | `m4_retention_count_starts_with_first_frame_and_is_stored` |
| P10 | retention ends at 65 | killed | `m4_retention_count_starts_with_first_frame_and_is_stored` |
| P11 | the retained chain keeps its RSK and window (stays role Ahead) | killed | `m3_retained_chain_has_no_resync_window` |
| P12 | LIMIT from a RAM flag (lost at reboot) | killed | `m4_limit_ends_only_by_chain_replacement_read_from_view` |
| P13a | saturating add at c = 2^32-1 (propose) | killed | `m4_s9_2_rows_through_session` |
| P13b | saturating add at c = 2^32-1 (accept) | killed | `m4_epoch_limit_proposal_halts` |
| P14 | zero-DH check removed (accept) | killed | `m4_s13_r_03` |
| P15 | Proposing/RX_D(c+1) does not switch | killed | `m4_s9_2_rows_through_session` |
| P16 | A not reset at the switch | killed | `m3_a_resets_with_sending_epoch` |
| P17 | cold record not written on the proposal | killed | `m4_reboot_after_step_keeps_session` |
| P18 | R-04 without ShowError | killed | `m4_s13_r_04` |
| P19 | CapReleased not emitted on release by chain replacement | killed | `m4_release_by_chain_replacement_is_reported` |
| P20 | view().limit from a RAM flag set at the refusal | killed | `m4_limit_ends_only_by_chain_replacement_read_from_view` |
| P21 | EpochLimit returned as Reject(M10) | killed | `m4_s9_2_rows_through_session` |
| MU1 | receiver does not replace RK at accept | killed | `m4_rk_erased_in_step_commit` |
| MU2 | component order: x25519 before root | killed | `m4_five_derivations` |
| MU4 | proposer absorbs an unconfirmed oldest key | killed | `m4_absorb_oldest_only_when_confirmed` |
| MU6 | RNG failure with cadence met halts | killed | `m4_s13_r_04` |
| MU7 | ct and pk of the x25519 component swapped | killed | `m4_five_derivations` |
| MU8 | ctx uses c instead of c+1 | killed | `m4_five_derivations` |
| MU10 | i2r and r2i chain labels swapped | killed | `m4_five_derivations` |
| MU11 | e_abs left out of ctx | killed | `m4_absorb_oldest_only_when_confirmed` |
| MU13 | fp_I and fp_R swapped in the step | killed | `m4_five_derivations` |
| MU14 | Braid key not mixed into the step | killed | `m4_absorb_oldest_only_when_confirmed` |
| MU15 | Wait accepts a proposal under c-1 too | killed | `m4_s13_r_01` |
| MU17 | no commit before a message frame is released | killed | `m4_proposal_released_only_after_commit` |
| MU18 | proposer drops its own secret after proposing | killed | `m4_own_secret_kept_until_next_proposal` |
| O01 | a chain further ahead is dropped at an advance | killed | `a_chain_further_ahead_survives_an_epoch_advance` |
| O02 | skipped rows of older epochs kept at an advance | killed | `m4_receive_chains_within_cs_minus_1_to_plus_1` |
| O03 | retention count not reset at an advance | killed | `m4_retention_ends_at_64_or_next_step` |
| O04 | a further step does not end retention | killed | `m4_at_most_three_receive_chains` |
| O05 | the retained chain is erased but not its skipped rows | killed | `m4_retention_ends_at_64_or_next_step` |
| O06 | skipped cap across the retained chain not enforced | killed | `m4_retained_entries_count_toward_skipped_cap` |
| O07 | cap eviction takes the retained entry last | killed | `m4_retained_entries_count_toward_skipped_cap` |
| O08 | a switch keeps the RAM resync state | killed | `m3_no_boot_resync_after_chain_replaced` |
| O09 | the new sending chain keeps the old RSK | killed | `m3_resync_sealed_under_named_epoch` |
| O10 | the new current chain keeps the old receive RSK | killed | `m4_rsk_erased_with_chain` |
| O11 | the new current chain keeps the old r and k | killed | `m3_reply_fresh_when_last_report_is_another_epoch` |
| O13 | a halting frame does not consume its entry | killed | `a_halt_under_an_ahead_chain_consumes_the_entry_and_nothing_else` |
| O14 | the epoch advances before a halt | killed | `a_halt_under_an_ahead_chain_consumes_the_entry_and_nothing_else` |
| O15 | Halted is set in RAM only | killed | `m4_halt_survives_reboot` |
| O17 | an accepted RESYNC does not count toward retention | killed | `m4_retention_count_starts_with_first_frame_and_is_stored` |
| O18 | a reopened kept RESYNC counts toward retention | killed | `m4_retention_ends_at_64_or_next_step` |
| O19 | retained-epoch frames do not count toward retention | killed | `m4_retention_ends_at_64_or_next_step` |
| O20 | rollback does not restore the cold state | killed | `m4_proposal_released_only_after_commit` |
| O21 | rollback does not restore cold_dirty | killed, new test | `a_refused_step_leaves_no_cold_write_owed` |
| O22 | rollback does not restore the RAM resync state | killed, new test | `a_refused_acceptance_keeps_the_boot_resync_owed` |
| O23 | cold_dirty never cleared: the cold record is written on every commit | killed | `m4_step_commit_writes_cold_once` |
| O24 | the legacy commit never writes the cold record | killed, new test | `a_legacy_proposal_is_durable_in_both_records` |
| O25 | parity check accepts a wrong Turn or Proposing | killed | `m4_wrong_turn_parity_record_is_s02` |
| O26 | message candidates not in (epoch, counter) order | killed, new test | `the_lowest_counter_is_tried_first_among_five_message_entries` |
| O27 | window hits not in (epoch, block) order | killed, new test | `the_lowest_block_is_tried_first_among_resync_entries` |
| O28 | retained-chain entries not looked up | killed | `m4_retention_across_epochs` |
| O29 | tags() omits the retained and ahead chains | killed | `m4_proposer_reads_next_epoch_early` |
| O31 | a drop under an ahead chain raises r of the current chain | killed | `a_resync_dropped_under_an_ahead_chain_raises_r_of_that_chain_only` |
| O33 | G13 order: the A test before the switch | killed | `m3_epoch_change_before_ack_fields` |
| O34 | a retained-epoch frame clears k of the current chain | killed, new test | `a_late_retained_message_keeps_the_kept_resync_of_the_current_chain` |
| O35 | switch takes the proposed chain of any epoch | killed, new test | `a_switch_to_an_epoch_that_was_not_proposed_is_refused` |
| O36 | step_chains does not check that the epoch is new | killed, new test | `a_proposal_for_an_epoch_already_held_is_refused` |
| O37 | Proposing at LIMIT refuses | killed | `m4_limit_level_allows_proposal_sends` |
| O39 | a spent chain at the epoch limit is M-10 | killed | `m4_s9_2_rows_through_session` |
| O40 | view().limit true for a spent chain at the epoch limit | killed | `m4_s9_2_rows_through_session` |
| O41 | only the current chain has a window | killed | `m3_window_per_live_chain` |
| O47 | the undo point outlives the receipt commit | killed | `a_resync_dropped_under_an_ahead_chain_raises_r_of_that_chain_only` |
| O50 | eviction takes the highest counter of the newest epoch | killed | `skipped_evicts_lowest_counter_of_oldest_epoch` |
| O51 | an advance also drops the skipped rows of the retained epoch | killed | `m4_retained_entries_count_toward_skipped_cap` |
| O52 | the old current chain is not retained | killed | `m4_retention_across_epochs` |
| O53 | a two-up advance does not retain the chain between | killed, new test | `an_advance_by_two_epochs_retains_the_chain_between` |
| O56 | a RESYNC under c+1 does not switch | killed | `m3_epoch_change_before_ack_fields` |
| O61 | LIMIT off by one (block past the last) | killed | `m4_limit_ends_only_by_chain_replacement_read_from_view` |
| O62 | LIMIT one block early | killed | `m4_limit_holds_from_stored_position` |
| O63 | cap evicts at 64 | killed | `m4_retained_entries_count_toward_skipped_cap` |
| O64 | pop leaves the popped key in its slot (pre-M4b body) | OPEN (heap scan only) |  |
| O65 | push_other lets the vector move | OPEN (heap scan only) |  |
| O66 | proposer drops x_(c+1) when it switches | killed | `m4_own_secret_kept_until_next_proposal` |
| O70 | the accepted absorb flag is not stored | killed | `m4_s9_2_rows_through_session` |
| O71 | CapReleased not emitted when a RESYNC replaces the chain | killed | `m4_limit_level_allows_proposal_sends` |
| O72 | the cap survives in the ahead chain: an ahead block advance parks nothing | killed, new test | `a_drop_in_the_look_ahead_block_of_an_ahead_chain_keeps_the_chain_usable` |
| O73 | an entry opened in another chain is not erased | killed | `m4_retention_across_epochs` |
| O74 | a fresh RESYNC under an ahead chain does not advance the epoch | killed | `m3_window_per_live_chain` |
| O75 | body delivered although the receipt commit failed | killed | `m4_power_loss_at_every_mutation` |
| O76 | the receipt commit of a step writes hot only | killed | `m4_s9_2_rows_through_session` |
| O77 | legacy send does not raise cadence | killed | `session_proposes_on_the_33rd_frame_and_the_peer_reads_it` |
| O78 | legacy halt is not stored | killed, new test | `a_halt_on_the_legacy_receive_path_is_stored` |
| O79 | the ratchet row is evaluated under the current epoch, not the entry epoch | killed | `m4_proposer_reads_next_epoch_early` |
| O80 | erase_lowest_stored removes the entry but not its index | killed | `m4_retained_entries_count_toward_skipped_cap` |
| O81 | jump parks the landing in the wrong block | killed | `conversation_survives_power_loss_at_every_mutation` |

## The two heap tests for `conformance/tests/m2_heap_scan.rs` (M4bR-1)

They were run in a scratch copy with the file's own allocator (`unsafe`, not committed here), on one thread. Real code: both pass. O64 fails `o64_second_key_slot`; O65 fails `o65_pushed_chain`. The earlier one-key form (`o64_popped_key`) does not fail, because the slot's `None` is written over the key.

```rust
use cairn_core::{codec, FullSeed};
use cairn_core::session::ChainRole;
use cairn_primitives::x25519;


fn full(role: Role) -> FullSeed {
    let (x0, x0_public) = x25519::keygen(&mut CheckedEntropy::new(SeqEntropy { next: 50 })).unwrap();
    FullSeed {
        role, s0: SecretBytes::new([0x31; 32]), th: [3; 32], fp_i: [1; 32], fp_r: [2; 32],
        x0_public, x0_secret: (role == Role::R).then_some(x0), b_init: SecretBytes::new([0x32; 32]),
    }
}
const KEY: [u8; 32] = [0x11,0x92,0x73,0xd4,0x35,0xe6,0x57,0xa8,0x19,0xba,0x3b,0xcc,0x5d,0xfe,0x6f,0x80,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16];
type St = Store<MemMedium>;
fn made(role: Role) -> (St, Session, CheckedEntropy<SeqEntropy>) {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: if role == Role::I { 1 << 20 } else { 1 << 24 } });
    let mut st = Store::format_keeping(MemMedium::new(8, 16), &mut rng).unwrap();
    let peer = if role == Role::I { [2; 32] } else { [1; 32] };
    let s = Session::establish_full(&mut st, 0, peer, full(role), MESHTASTIC, false, &mut rng).unwrap();
    (st, s, rng)
}
fn queue(st: &mut St, key: [u8; 32]) {
    let (hot, cold) = { let (h, c) = st.load_session(0).unwrap(); (h.to_vec(), c.to_vec()) };
    let mut state = codec::decode_state(&hot, &cold).unwrap();
    state.cold.queue.push(1, SecretBytes::new(key), true).unwrap();
    let (h, c) = codec::encode_state(&state).unwrap();
    st.commit_session::<SeqEntropy>(0, &h, Some(&c), None).unwrap();
}
fn load(st: St, rng: &mut CheckedEntropy<SeqEntropy>) -> (St, Box<Session>) {
    let mut st = Store::boot(st.into_medium().reboot(), rng).unwrap().0;
    let (s, _) = Session::load(&mut st, 0, MESHTASTIC, false, &mut NoAudit, Some(rng)).unwrap();
    (st, Box::new(s))
}
fn send(st: &mut St, s: &mut Session, rng: &mut CheckedEntropy<SeqEntropy>) -> Vec<Vec<u8>> {
    s.send_message(st, b"m", 0, &mut NoAudit, Some(rng)).unwrap().frames
}
#[test]
fn o64_popped_key() {
    let (mut st, s, mut rng) = made(Role::I);
    queue(&mut st, KEY);
    drop(s);
    let (mut st, mut s) = load(st, &mut rng);
    let needle: [u8; 16] = KEY[..16].try_into().unwrap();
    let (frames, a) = freed_blocks_holding(&needle, || send(&mut st, &mut s, &mut rng));
    assert_eq!(frames.last().unwrap()[0], 2, "a proposal");
    let st2 = {
        let (h, c) = st.load_session(0).unwrap();
        let x = codec::decode_state(&h, &c).unwrap();
        x.cold.queue.len()
    };
    assert_eq!(st2, 0, "popped");
    let (_, b) = freed_blocks_holding(&needle, || drop(s));
    eprintln!("O64 during {a:?} drop {b:?}");
    assert!(a.is_empty() && b.is_empty(), "popped key left: {a:?} {b:?}");
}
#[test]
fn o65_pushed_chain() {
    let (mut si, mut i, mut ri) = made(Role::I);
    let (mut sr, mut r, mut rr) = made(Role::R);
    let mut prop = None;
    for _ in 0..60 {
        let f = send(&mut si, &mut i, &mut ri);
        if f.last().unwrap()[0] == 2 { prop = Some(f); break; }
        for x in &f { let out = r.on_frame(&mut sr, x, 0, &mut NoAudit, Some(&mut rr)).unwrap();
            for y in &out.frames { i.on_frame(&mut si, y, 0, &mut NoAudit, Some(&mut ri)).unwrap(); } }
    }
    for x in &prop.unwrap() { r.on_frame(&mut sr, x, 0, &mut NoAudit, Some(&mut rr)).unwrap(); }
    queue(&mut sr, KEY);
    drop(r);
    let (mut sr, mut r) = load(sr, &mut rr);
    let rsk: [u8; 16] = {
        let (h, c) = sr.load_session(0).unwrap();
        let st = codec::decode_state(&h, &c).unwrap();
        let o: Vec<_> = st.hot.others.iter().filter(|o| o.role == ChainRole::Ahead).collect();
        assert_eq!(o.len(), 1, "one ahead chain");
        o[0].resync.as_ref().unwrap().1.expose()[..16].try_into().unwrap()
    };
    let (frames, a) = freed_blocks_holding(&rsk, || send(&mut sr, &mut r, &mut rr));
    assert_eq!(frames.last().unwrap()[0], 2, "R proposes epoch 2");
    let n = { let (h, c) = sr.load_session(0).unwrap();
        codec::decode_state(&h, &c).unwrap().hot.others.len() };
    eprintln!("O65 others {n} during {a:?}");
    assert_eq!(n, 2, "two chains held");
    assert!(a.is_empty(), "chain RSK left in a freed block: {a:?}");
    let _ = i;
}
const KEY2: [u8; 32] = [0x21,0x82,0x63,0xc4,0x25,0xf6,0x47,0xb8,0x29,0xaa,0x4b,0xdc,0x6d,0xee,0x7f,0x90,9,8,7,6,5,4,3,2,1,0,1,2,3,4,5,6];
/// Two keys queued; the first is popped by a proposal; the session is dropped.
#[test]
fn o64_second_key_slot() {
    let (mut st, s, mut rng) = made(Role::I);
    let (hot, cold) = { let (h, c) = st.load_session(0).unwrap(); (h.to_vec(), c.to_vec()) };
    let mut state = codec::decode_state(&hot, &cold).unwrap();
    state.cold.queue.push(1, SecretBytes::new(KEY), true).unwrap();
    state.cold.queue.push(2, SecretBytes::new(KEY2), true).unwrap();
    let (h, c) = codec::encode_state(&state).unwrap();
    st.commit_session::<SeqEntropy>(0, &h, Some(&c), None).unwrap();
    drop(state); drop(s);
    let (mut st, mut s) = load(st, &mut rng);
    for (name, key) in [("popped", KEY), ("kept", KEY2)] {
        let _ = (name, key);
    }
    let needle2: [u8; 16] = KEY2[..16].try_into().unwrap();
    let (frames, a) = freed_blocks_holding(&needle2, || send(&mut st, &mut s, &mut rng));
    assert_eq!(frames.last().unwrap()[0], 2);
    let (_, b) = freed_blocks_holding(&needle2, || drop(s));
    eprintln!("O64-2 during {a:?} drop {b:?}");
    assert!(a.is_empty() && b.is_empty(), "key left: {a:?} {b:?}");
}
```

## Experiments

Beyond the mutations: refused commits that wrote nothing (proposal, acceptance, switch, halt); a halt and a drop in the look-ahead block of an ahead chain at every power-loss point, plain and torn; source mismatch; ten steps with three absorptions (30 cold programs, only at proposal, acceptance and switch, and superseded secrets absent from both stored plaintexts); 24 seeded conversations of 700 moves (450 steps, 326 injected faults, 487 refused commits, 22 sends without a source, 22,990 bodies) with no reuse, no double delivery, no honest halt, RAM equal to store after every commit, erased secrets staying erased, both directions live when loss ends.

## Gates (at `fbc9db8` plus the new test file; exit status and wall time, not through a pipe)

| Run | Exit | Time | Result |
|---|---|---|---|
| m4b | 0 | 1,722 s | 54 of 54, depth-8 ignored |
| f0 | 0 | 1,066 s | 47 of 47 |
| m3 | 0 | 1,116 s | 76 of 76 |
| m4a | 0 | 24 s | 37 of 37 |
| `--test m2_heap_scan` | 0 | 10 s | 3 of 3 |
| `make conformance-list MILESTONE=m4b` | 0 | 1,218 s | pass 54, fail 0, missing 0 |
| `m3_cap_liveness_across_step_depth8` | 0 | 5,412 s wall, 1,782 s CPU | 7,598,312 states, implementation and reference model identical; 11.5 GB resident |
| cairn-core, whole manifest | 0 | 139 s | 147 passed, 1 ignored (`e16`, R7-09) |
| `make verify` | 0 | 930 s | 966 Rust tests and 328 script tests, none failed |
| `make conformance-done` | 0 | 33 s | M1 only (M4bR-9) |
| oracle.sha256: f0, m3, m4a, m4b | 0 each | | 1b: equal to `8617111`, `2d5651e`, `9f05b87`, `eea9a14` |

Gaming checks: 1, 1b pass; 2 pass (paths are in the M4b mutable set, `f0/commit.rs` and `f0/oracle.sha256` are recorded ruling 17); 3 pass (no manifest or lock change); 4 pass; 5 pass; 6 pass (only M5 functions and the enum variant); 7 literal exit 101, `--no-deps` exit 0; 8 pass; 9 pass (except that `conformance-done` covers M1 only); 10 pass (`test-hooks` only in conformance). Acceptance list: M4bR-8.

Commands: `cargo test --manifest-path conformance/Cargo.toml --locked --test <m>`; `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked --test m4b_review`; `make verify`; `make conformance-list MILESTONE=m4b`. The m4b binary of the depth-8 run was built from `fbc9db8`.

## Limits of this evidence

- One AI reviewer and no human cryptographer. Absence of findings is not proof of absence.
- The machine was at a load average of 100 to 165. `make verify` ran at commit `0c125b7`, which holds the last test file; only this page was written after it.
- The stack is not checked for secrets (M2-F5 rest), only heap and stored plaintext, and the heap only where the two probes looked.
- Random conversations are 24 seeds; the depth-8 search is a model of the resync state, not of the ratchet.
- The survivors O64 and O65 are guarded by nothing in the gate today.

## Added by the maintainer after the review (2026-11-25)

M4bR-1 is closed. `m4b_popped_absorb_key_leaves_no_copy` and `m4b_growing_the_chain_list_leaves_no_rsk` are in `conformance/tests/m2_heap_scan.rs`, written from the test text above. Run in the merged tree and in two disposable copies: 5 of 5 pass on the real code; O64 fails the first only (a 5,680-byte block, at the drop of the session); O65 fails the second only (a 224-byte block). So 95 mutations, 95 killed. The reviewer did not see this run.

M4bR-9 is closed: the F0, M3, M4a and M4b checklists are marked done, and `make conformance-done` runs them. M4bR-8 stays a note; `gaming_checks.txt` is the record of its day.
