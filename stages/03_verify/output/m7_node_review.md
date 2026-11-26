# M7 slice (the node on ratcheting sessions): independent review

**Verdict: FAIL.** One important defect (M7R-4, measured): after a pairing, exact copies of `S_0`, `B_init` and, on R, `x_0` stay in the node's live heap for as long as the session is loaded. Line 612 says the full state "never contains" them. The fix is small. No other important implementation defect was found; the one other important item is a gate gap (M7R-5: 84 of 255 tests run in no gate). Three minor defects (M7R-1 to M7R-3) have reproductions. M7-F1 is a limit of the frozen specification, not a defect of this slice or of M3.

The source review is by reading; findings M7R-1 to M7R-4, the mutations, M7-F1 and R10 were run. Reviewed: `git diff 2d44889..98f6c34` (58 files) at `98f6c34`, branch `review/m7`.

Who: one AI session (Claude Opus 5.5) that wrote none of the code or tests. **No human cryptographer has seen this.**

## Source review

Read in full: `node.rs`, `node/{carrier,rows,wiring}.rs`, `session.rs`, `session/{create,load,hooks,legacy,receive,send,commit,compose}.rs`, the pairing changes.

1. **Commit before release.** Every path holds: a frame's body and reply only after its receipt commit; a promotion's reply only after the table commit (C04, C10, C22); boot RESYNCs after their commit at load; the hello after its own; flight 4 after the Pending save (P-15).
2. **Nothing twice, no reuse.** Replacement and deletion clear the row and its held RESYNC. One hole in the tests, not the code: nothing held that I's replaced session leaves RAM (R12 survived every suite). `a_replaced_session_accepts_nothing` now does.
3. **R9.** No panic, index or unchecked arithmetic in the diff. A refused or poisoned store releases nothing.
4. **Halts** are stored, mirrored into the table (Q-10), shown, and final after a reboot. Exception M7R-2. A halt found by `send` or `poll` in RAM is mirrored but not shown as a status (note).
5. **Notices.** `Capped`, `CapReleased`, LIMIT, `EpochLimit` and R-04 reach the application. No queue holds a body (R7-37). Exception M7R-3.
6. **V-08.** One lookup over the union, four trials shared in table order. No existing test held the sharing (C02): `the_four_trials_are_shared_between_sessions` now does, with colliding tags planted in stored records.
7. **Promotion and replacement (R7-34).** Refused at 64 rows; at most one older row per peer; a Pending row never supersedes a Pending row. Exception M7R-1.
8. **CHUNK and ACK**: one lookup, dropped, nothing changed. **A record without a ratchet or Braid, or of another peer, is refused** (R01 to R03). No existing test held the peer check; `a_record_that_names_another_peer_is_not_served` now does.
9. **Legacy code.** `session/legacy.rs`, `session/hooks.rs`, the `deferred` field and `Receipt::legacy` are all `cfg(feature = "test-hooks")`. Only `conformance/Cargo.toml` enables it. `nm` of the release `accept` binary (461 core symbols) and of both riscv32 libraries (3,439 and 4,150) shows no legacy, `take_resync`, `establish_ratcheted`, `reload` or test hook; the one name, `Receipt::is_legacy`, is the normal build's constant `false`. Node calls none of it.
10. **Tests outside every gate.** `make verify` and CI never enable `test-hooks` for `cairn-core`: 84 of 255 tests run only by hand. Add both lines the author proposes: `cargo test` and `cargo clippy --all-targets -- -D warnings` of `cairn-core` with `--features pairing,test-hooks`. Until then their assertions are unguarded.

Notes, not defects: the 60 s pacing of a capped session also delays its first rule (e) RESYNC; while a replacement's table commit is refused, `send` may pick the old Paired row (RAM only, retried); `Session::set_status` is public in a normal build (older than this slice).

## Findings

| ID | Severity | Where | What | Reproduction | Fix direction |
|---|---|---|---|---|---|
| **M7R-4** | **Important** (line 612 M1 erasures; R3) | `session/create.rs`, `session.rs::from_state`, `node/wiring.rs` `Saved`/`FullSeed` moved by value | `S_0`, `B_init` and spent `x_0` stay in the live `Box<SessionState>` (see R10 below) | Probe below; needs an `unsafe` allocator, so it cannot be a `cairn-core` test | Carry the three secrets boxed from `NewSession` to their use, and wipe the stack once (safe code, below) before the state is built; then keep the probe as a live-heap unit in `conformance/tests/m2_heap_scan.rs` |
| M7R-1 | Minor (§6.4 "R's node then sends RESULT paired") | `node/carrier.rs` `send` | A promotion whose table commit was refused is retried by `send`. If that send then fails for its own reason, RESULT paired and the status are dropped and never sent again | `a_promotion_committed_by_a_refused_send_is_still_shown` (ignored) | Check the send before the promotion, or keep the outputs for the next call |
| M7R-2 | Minor (line 894, §9.2 "no frame is sent") | `node/carrier.rs` `release_next_held` | A boot RESYNC held for pacing (Q-3) is sent after its session halted. Sealed and committed before; no reuse | `a_held_boot_resync_of_a_halted_session_is_not_sent` (ignored) | Drop the row's held frames in `report_halt` |
| M7R-3 | Minor (M-08 "show error") | `node/carrier.rs` `poll_row` | A RESYNC commit refused with nothing written is not shown by `tick` | `a_resync_commit_refused_in_tick_is_shown` (ignored) | Show `StoreError` for `CoreError::Store` too, once |
| M7R-5 | Important, gate | `Makefile` | 84 tests run in no gate (item 10) | none | Two additive lines |
| M7R-6 | Ruling question | `revision7_rulings.md` I2, spec claim (1) | See M7-F1 | none | Owner |

## Tests added

`crates/cairn-core/tests/m7_review.rs` (15 tests and the three ignored reproductions) and `m7_review_wiring.rs` (5, feature `pairing`). Each names the mutation, text or finding it holds. No existing test was edited.

## Verdicts on every changed existing test

None weakens a safety assertion (no reuse, nothing delivered twice, commit before release, R9). "Gate only" = the one change is `cfg(feature = "test-hooks")`; the assertions are byte-identical, but until M7R-5 is fixed no gate runs them.

| Test file | Change | Verdict |
|---|---|---|
| `epoch0`, `kept_derivations`, `m2_receive`, `m2_send_and_state`, `review_m2`, `review_m2_fix` | Gate only | Accept with M7R-5. They pin the legacy path that the conformance package still drives |
| `m2_support`, `hot_bytes` | Helpers moved, text unchanged | Accept |
| `rule_b` | Five session-level tests gated; a ratchet twin, two swap/heal tests and the ignored M7-F1 test added | Accept: each gated assertion has an ungated twin in `rule_b` or `node_ratchet`. The ignored M7-F1 test states the liveness that fails, correctly |
| `boot_lease_power` | `Peer::Reboots` keeps every check; `Sends34` drops R's second boot RESYNC only | Accept: G8 allows R's second boot to seal nothing while the first is unheard. I's side and the no-reuse book are unchanged (S15 and S24 die here) |
| `m4b_session` | Power-loss test gated, `load_` twin added | Accept: the twin asserts the same through `Session::load` |
| `m4b_review` | Three tests gated; helper returns `Released`; the conversation books released frames | Accept, stronger (released frames booked). Cost: the M4bR-4 property `a_refused_acceptance_keeps_the_boot_resync_owed` is held by no default test (S44 and S45 die only there, plus my `a_refused_hello_is_sealed_anew_and_opens`) |
| `node` `a_capped_send...` | The node no longer holds the refused body; one copy of the RESYNC at pacing allowed | Accept: exactly one, byte-identical to the announced one, with no store write; the body refusal and empty hold are asserted harder than before (C16 dies here) |
| `node` (others), `node_support` | `FullSeed`, `SessionRow`, `rows()`; ratcheting peers | Accept: types only |
| `node_power` 6 to 4 | Count of power-cut points for one receive | Accept: one commit is key slot, cold, hot, destroy = 4; the six were two commits (receipt, then reply). The loop's per-k assertions are unchanged, and 4 is asserted, not a bound |
| `wiring_support`, `wiring_pair`, `wiring_replace` | Seeds carry `x_0`; new replacement tests | Accept, stronger. The 64-sessions seed now has the `x_0` R needs |
| `pairing_e2e` | Seed compared with both machines; taken once | Accept, stronger (P01, P03, P04 die here) |
| `cairn-wallet-link` `b1_node_link`, `node_repair`, `support` | `SessionRow`, `FullSeed` | Accept: types only; no payment assertion touched |
| `cairn-accept` `checker_sensitivity`, `smoke` | Two checks added (NeverStepped, EpochWentBack), a longer run, seed 4008 ignored | Accept, stronger. Drain, window and check limits unchanged. Ignoring seed 4008 in the test while `make accept-smoke` still fails on it is honest |

## The author's nine rulings

1 accept. 2 accept. 3 accept, with the note that a capped session's first rule (e) RESYNC may wait up to 60 s. 4 accept, but see M7R-1. 5 accept. 6 accept. 7 accept **only with** the two Makefile lines (M7R-5). 8 accept for freed blocks; "no heap copy is left" is **false** for the live heap (M7R-4). 9 accept.

## Mutations

114 of the node slice, one at a time, in scratch copies; killed means a named test failed. **114 run: 75 killed by the author's `cairn-core` tests (`pairing,test-hooks`), 4 more by the conformance suites, 23 only by the new review tests, 12 argued equivalent, 0 open.** The 23 are the gap in the author's tests; the most important are R12 and R21 (a replaced session keeps accepting), R01 (a record of another peer), C02 and S25 (V-08 shared trials), R05 and R18 (halts in the table), C08 and S48 (held and deferred boot RESYNC), S01 (R without `x_0`).

Some first failures are a test's own `unwrap`, so these were rerun with `--no-fail-fast`: S26, S32, P02, P05 and R12 also fail by assertion. S44 fails inside the `assert_eq!` that reads the first polled frame, because none was polled. S03 fails 75 tests; the twelve recorded failures are the `unwrap` of a refused receive, not assertions, so S03 is a kill by panic of the test.

The table's "new:" names the review test.

| ID | File | Mutation | Result | Killed by, or why equivalent |
|---|---|---|---|---|
| C01 | node/carrier.rs | CHUNK/ACK not dropped | killed | `chunk_and_ack_frames_are_dropped` |
| C02 | node/carrier.rs | four trials per session, not shared (V-08) | killed | new: `the_four_trials_are_shared_between_sessions` |
| C03 | node/carrier.rs | other sessions tried after one accepted | killed | new: `a_frame_one_session_opened_is_not_tried_in_another` |
| C04 | node/carrier.rs | reply released before the table commit | killed | `the_reply_to_a_promoting_frame_waits_for_the_table_commit` |
| C05 | node/carrier.rs | promotion shown without the table commit | killed | `two_boots_without_a_message_never_reuse_an_entry` |
| C06 | node/carrier.rs | held boot RESYNC not released first | killed | `a_held_boot_resync_precedes_the_first_message` |
| C07 | node/carrier.rs | capped pacing clock never set by a frame | killed | `a_capped_send_is_refused_and_the_node_holds_nothing` |
| C08 | node/carrier.rs | poll before the held boot RESYNC | killed | new: `a_held_session_is_not_polled` |
| C09 | node/carrier.rs | capped pacing removed | killed | `a_capped_send_is_refused_and_the_node_holds_nothing` |
| C10 | node/carrier.rs | send before the table says Paired | killed | `a_send_after_a_refused_promotion_commits_the_table_first` |
| C11 | node/carrier.rs | a send that sealed nothing is Ok | killed | new: `a_send_at_turn_limit_with_a_failed_rng_is_r04` |
| C12 | node/carrier.rs | send notices (R-04) lost | killed | `a_failed_rng_at_a_proposal_is_shown_and_the_message_goes_as_data` |
| C13 | node/carrier.rs | halt not mirrored into the table | killed | `a_halt_cut_by_power_loss_halts_on_the_second_copy` |
| C14 | node/carrier.rs | halt not shown | killed | `a_halt_is_stored_reported_and_silent_after_a_reboot` |
| C15 | node/carrier.rs | M-09 not shown | killed | `on_carrier_delivers_only_after_commit` |
| C16 | node/carrier.rs | tick does not move the clock | killed | `a_capped_send_is_refused_and_the_node_holds_nothing` |
| C17 | node/carrier.rs | boot RESYNC pacing removed (Q-3) | killed | `reboot_resumes_every_session_and_paces_one_boot_resync_each` |
| C18 | node/carrier.rs | a timer that went back blocks | killed | new: `a_timer_that_went_back_does_not_block_a_held_boot_resync` |
| C19 | node/carrier.rs | zero budget not a stop | equivalent | the session runs no trial at budget 0 |
| C20 | node/carrier.rs | receive notices (CapReleased) lost | killed | `a_capped_send_is_refused_and_its_release_is_reported` |
| C21 | node/carrier.rs | finish_promotion of a session still Pending | killed | `pending_sends_nothing_is_promoted_by_the_hello_and_stays_paired` |
| C22 | node/carrier.rs | tick sends before the table commit | killed | `a_refused_promotion_commit_keeps_the_session_silent_until_it_is_retried` |
| C23 | node/carrier.rs | poll without the time | equivalent | `poll` sets the same time itself |
| C24 | node/carrier.rs | on_carrier without the time (rule (f) limiter) | equivalent | a stale time exists only while a boot RESYNC is held, which the first reply releases |
| R01 | session/load.rs | record of another peer served | killed | new: `a_record_that_names_another_peer_is_not_served` |
| R02 | session/load.rs | record without ratchet served | killed | `a_record_without_a_ratchet_is_not_served_and_not_deleted` |
| R03 | session/load.rs | record without Braid served | killed | `a_record_without_a_ratchet_is_not_served_and_not_deleted` |
| R04 | node/rows.rs | listed Lost row loaded | equivalent | with S05 also applied it still survives: the store refuses a session it lists Lost (`commit.rs:754`), and never stores that status |
| R05 | node/rows.rs | halt at load not mirrored | killed | new: `a_halt_found_at_boot_is_mirrored_into_the_table` |
| R06 | node/rows.rs | halt at load not shown | killed | `a_halt_is_stored_reported_and_silent_after_a_reboot` |
| R07 | node/rows.rs | refused row not listed Lost | killed | `a_record_without_a_ratchet_is_not_served_and_not_deleted` |
| R08 | node/rows.rs | install after a failed RNG | killed | `rng_startup_failure_blocks_key_generation_and_messaging_continues` |
| R09 | node/rows.rs | refused creation draw does not block | killed | `a_failed_install_leaves_no_session_and_no_secret` |
| R10 | node/rows.rs | second session with one peer | killed | `install_commits_before_returning_and_refuses_a_duplicate_peer` |
| R11 | node/rows.rs | third row of a peer | equivalent | the store refuses a third row of a peer (`commit.rs:572`) |
| R12 | node/rows.rs | replaced rows stay in RAM | killed | new: `a_replaced_session_accepts_nothing` |
| R13 | node/rows.rs | no hello at install | killed | `a_capped_send_is_refused_and_the_node_holds_nothing` |
| R14 | node/rows.rs | deleted session stays in RAM | killed | `a_held_boot_resync_goes_with_its_deleted_session` |
| R15 | node/rows.rs | held RESYNC of a cleared row kept | killed | `a_held_boot_resync_goes_with_its_deleted_session` |
| R16 | node/rows.rs | delete takes the first row, not the Pending one | killed | `delete_session_with_two_rows_deletes_the_pending_row_first` |
| R17 | node/rows.rs | send may take the Pending row | killed | new: `r_sends_under_the_old_session_whatever_the_row_order` |
| R18 | node/rows.rs | halt not listed from RAM | killed | new: `a_halt_that_could_not_be_stored_is_listed` |
| R19 | node/rows.rs | a Pending row supersedes another Pending row | equivalent | the node never creates a second Pending row of a peer |
| R20 | node/rows.rs | promotion leaves the old row | killed | `rekeying_with_replace_swaps_only_at_done_and_at_promotion` |
| R21 | node/rows.rs | superseded row stays in RAM | killed | new: `a_replaced_session_accepts_nothing` |
| R22 | node/rows.rs | a Lost row changed | equivalent | a Lost row is never loaded |
| R23 | node/rows.rs | R-04 does not block later draws | killed | `a_failed_rng_at_a_proposal_is_shown_and_the_message_goes_as_data` |
| R24 | node/rows.rs | CapReleased not shown | killed | `a_capped_send_is_refused_and_its_release_is_reported` |
| R25 | node/rows.rs | CappedAtLoad not shown | killed | `a_capped_send_is_refused_and_its_release_is_reported` |
| R26 | node/rows.rs | R saved Paired | killed | `a_capped_send_is_refused_and_the_node_holds_nothing` |
| R27 | node/rows.rs | proposal draws after a failed RNG | killed | `a_failed_rng_at_a_proposal_is_shown_and_the_message_goes_as_data` |
| R28 | node/rows.rs | hello does not start the pacing clock | equivalent | any later frame sets the clock before a cap can be reached |
| R29 | node/rows.rs | Pending at boot not shown | killed | `pending_sends_nothing_is_promoted_by_the_hello_and_stays_paired` |
| R30 | node/rows.rs | boot RESYNC commit failure is treated as lost | killed | new: `a_failed_boot_resync_commit_is_not_a_lost_session` |
| S01 | session/create.rs | R without x_0 accepted | killed | new: `a_seed_of_r_without_its_ratchet_secret_is_refused` |
| S02 | session/create.rs | I does not hold the first turn | killed | `two_boots_without_a_message_never_reuse_an_entry` |
| S03 | session/create.rs | R's resync keys swapped | killed | `a_capped_send_is_refused_and_its_release_is_reported` |
| S04 | session/create.rs | session created at any status | equivalent | `pub(crate)`; both callers pass Pending or Paired |
| S05 | session/load.rs | Lost session loaded | equivalent | same as R04 |
| S06 | session/load.rs | a halted session goes on at load | killed | `a_halt_in_the_look_ahead_block_of_an_ahead_chain_is_durable` |
| S07 | session/load.rs | a Pending session seals a boot RESYNC | killed | `the_reply_to_a_promoting_frame_waits_for_the_table_commit` |
| S08 | session/load.rs | capped at load not noticed | killed | `a_capped_send_is_refused_and_its_release_is_reported` |
| S09 | session/load.rs | chain does not resume at its lease | killed | `f4_the_lease_of_a_later_block_is_stored_before_the_block_is_entered` |
| S10 | session/load.rs | no boot RESYNC | killed | `two_boots_without_a_message_never_reuse_an_entry` |
| S11 | session/load.rs | stored halt not read for the status | killed | new: `a_session_shows_its_halt_and_does_not_poll_while_pending` |
| S12 | session/load.rs | table status not read | killed | `a_halted_session_sends_and_accepts_nothing` |
| S13 | session/receive.rs | halted session answers tags | killed | `a_halted_session_sends_and_accepts_nothing` |
| S14 | session/receive.rs | resync window outside the node's union | killed | `a_capped_send_is_refused_and_the_node_holds_nothing` |
| S15 | session/receive.rs | message tags outside the union | killed | `two_boots_without_a_message_never_reuse_an_entry` |
| S16 | session/receive.rs | skipped cap not enforced before the commit | killed | `seeded_conversations_keep_every_session_rule` |
| S17 | session/receive.rs | refused receipt not undone | killed | `a_refused_acceptance_keeps_the_boot_resync_owed` |
| S18 | session/receive.rs | undo kept after the receipt commit | killed | `a_resync_dropped_under_an_ahead_chain_raises_r_of_that_chain_only` |
| S19 | session/receive.rs | halt not stored | killed | `a_halt_in_the_look_ahead_block_of_an_ahead_chain_is_durable` |
| S20 | session/receive.rs | halt status not set in RAM | killed | new: `a_session_shows_its_halt_and_does_not_poll_while_pending` |
| S21 | session/receive.rs | promotion does not change the status | killed | `two_boots_without_a_message_never_reuse_an_entry` |
| S22 | session/receive.rs | skipped erase result ignored | equivalent | the held entry is always present |
| S23 | session/receive.rs | halting frame's entry kept | killed | `a_halt_under_an_ahead_chain_consumes_the_entry_and_nothing_else` |
| S24 | session/receive.rs | accepted entry not erased (delivered twice) | killed | `two_boots_without_a_message_never_reuse_an_entry` |
| S25 | session/receive.rs | session ignores the shared budget | killed | new: `the_four_trials_are_shared_between_sessions` |
| S26 | session/receive.rs | CapReleased without a cap before | killed | `two_nodes_step_three_times_each_way_under_loss_duplication_and_reordering` |
| S27 | session/receive.rs | no undo point | killed | `a_refused_acceptance_keeps_the_boot_resync_owed` |
| S28 | session.rs | promotion not reported to the node | killed | `a_capped_send_is_refused_and_the_node_holds_nothing` |
| S29 | session.rs | CapReleased though capped again by the emission | killed | conformance: `m3:m3_release_is_reported_to_caller` |
| S30 | session.rs | nothing owed is emitted | killed | `seeded_conversations_keep_every_session_rule` |
| S31 | session.rs | sent entry not erased | killed | `two_boots_without_a_message_never_reuse_an_entry` |
| S32 | session.rs | cold record never written | killed | `a_chain_further_ahead_survives_an_epoch_advance` |
| S33 | session.rs | RAM halt ignored | killed | `a_halt_in_the_look_ahead_block_of_an_ahead_chain_is_durable` |
| S34 | session/send.rs | Pending session sends | killed | `pending_session_refuses_to_send` |
| S35 | session/send.rs | cap not refused | killed | `f3_the_cap_is_block_240_and_a_refusal_changes_nothing` |
| S36 | session/send.rs | refused send not undone | killed | `a_refused_step_commit_is_undone_and_can_be_retried` |
| S37 | session/send.rs | lease not raised at block entry | equivalent | `chain.rs:221` raises the lease too |
| S38 | session/send.rs | body limit without DATA_RK | killed | conformance: `f0:f0_epoch0_send_body_limit` |
| S39 | session/send.rs | cadence (a) not counted | killed | `two_boots_without_a_message_never_reuse_an_entry` |
| S40 | session/send.rs | no refusal before a change | killed | `a_halt_in_the_look_ahead_block_of_an_ahead_chain_is_durable` |
| S41 | session/commit.rs | failed halting commit does not halt in RAM | killed | `a_halt_in_the_look_ahead_block_of_an_ahead_chain_is_durable` |
| S42 | session/commit.rs | stopped store tried again | killed | new: `a_stopped_store_is_refused_and_shown_once` |
| S43 | session/commit.rs | cold written with every later commit | killed | `ten_steps_write_the_cold_record_thirty_times_and_erase_what_they_replace` |
| S44 | session/commit.rs | rollback leaves the resync RAM | killed | `a_refused_acceptance_keeps_the_boot_resync_owed` |
| S45 | session/compose.rs | refused RESYNC not undone | killed | conformance: `m3:m3_failed_legacy_capped_resync_is_never_retransmitted` |
| S46 | session/compose.rs | refused emission not shown | killed | new: `a_held_session_is_not_polled` |
| S47 | session/compose.rs | capped boot releases F | killed | conformance: `m3:m3_capped_load_leaves_retransmission_to_poll` |
| S48 | session/compose.rs | deferred boot RESYNC never owed | killed | new: `a_boot_resync_deferred_by_the_cap_is_sealed_at_the_release` |
| S49 | session/compose.rs | Pending session polls | killed | new: `a_session_shows_its_halt_and_does_not_poll_while_pending` |
| W01 | node/wiring.rs | replacing: old Pending kept beside, old Paired replaced | killed | `a_replacement_that_loses_flight_4_keeps_the_old_session_working` |
| W02 | node/wiring.rs | I reports Paired after a failed save | killed | new: `a_session_that_appeared_during_a_pairing_is_not_replaced` |
| W03 | node/wiring.rs | flight 4 after a failed save (P-15) | killed | `a_failed_pending_commit_sends_no_flight_4_and_leaves_nothing` |
| W04 | node/wiring.rs | refused draw at the save shown as a store error | killed | new: `a_refused_draw_at_the_save_is_an_rng_error` |
| W05 | node/wiring.rs | I does not replace | killed | `rekeying_with_replace_swaps_only_at_done_and_at_promotion` |
| W06 | node/wiring.rs | replaces without accept-and-replace | killed | new: `a_session_that_appeared_during_a_pairing_is_not_replaced` |
| P01 | pairing/mod.rs | X_0 wrong in the seed | killed | `new_session_maps_to_a_full_seed` |
| P02 | pairing/mod.rs | R's x_0 dropped | killed | `a_delayed_frame_of_an_older_pending_session_does_not_win_on_r` |
| P03 | pairing/mod.rs | take leaves a copy | killed | `new_session_maps_to_a_full_seed` |
| P04 | pairing/mod.rs | wrong secret as s_0 | killed | `new_session_maps_to_a_full_seed` |
| P05 | pairing/responder.rs | no flight 4 after the commit | killed | `a_delayed_frame_of_an_older_pending_session_does_not_win_on_r` |

## M7-F1: cause, history, cost

**Cause.** The channel delivers a block's first message (j, 0) before the RESYNC that announces j. At the receiver b is then j. Line 604 holds resync tags from w = one more than the larger of b and the last accepted RESYNC, so `resync_entry(j)` is not held, and the RESYNC finds no tag (M-03). Rule (g) fires only on accepting a RESYNC, so a direction that is already deaf (its boot RESYNCs were lost and the peer is beyond its look-ahead) stays deaf while each rule (b) RESYNC of the deaf side is overtaken. Seed 4008: I at block 3 and 4, R at b = 1; R's RESYNCs 3, 4, 5, 6 all arrive after (j, 0), `trials = 0`.

**Seeds 50055, 50243, 50726.** Same cause. 50243: 3 to 6 all overtaken. 50055 and 50726: 3, 4, 5 overtaken, 6 opened (rounds 96 and later). In 50726 I's answer was also opened by R; the 128-round drain ended first. With `max_reorder` set to 0 in a scratch copy, all four pass and 0 of 1,200 conversations fail.

**What 51fc138 did differently.** Tested, not inferred:

| Build (scratch copies; driver, checker and drain unchanged) | seeds 4000-4199 | seeds 50000-50999 |
|---|---|---|
| 51fc138 | 0 | 0 |
| 51fc138 with the window following b on message frames (line 604), nothing else changed | 1 (4008) | 9 (the eight of 02a6dd2, and 50596) |
| 02a6dd2 | 1 (4008) | 8 (50055, 50162, 50243, 50724, 50726, 50736, 50868, 50924) |
| 02a6dd2 with only block b added to the window | 0 | 0 |
| 98f6c34 | 1 (4008) | 3 (50055, 50243, 50726) |
| 98f6c34 with only block b added to the window | 0 | 0 |
| 51fc138, 02a6dd2, 98f6c34 with `max_reorder` 0 | 0 | 0 |

- At 51fc138 `ResyncWindow::set_receive_block` ran at load and after an accepted RESYNC, never on a message. The window's floor (and top) stayed at an old b. On seed 4008 the overtaken RESYNC(0, 3) is therefore opened (`trials = 1`), I's rule (g) answers, and the drain passes in 64 rounds.
- **The specification forbids it.** Line 604 fixes w by "b", and line 585 says b changes when a frame of block b + 1 is accepted. Line 604's top, `b + 256`, moves with it. Holding the old floor is not a reading of the text. M3 corrected a deviation that hid the limit. It broke nothing the specification requires: **not a defect of M3, and neither the schedule alone** (the last rows swap the single change in both directions).
- **Why the node slice removes five of the eight.** In all five (50162, 50724, 50736, 50868, 50924) R is the sender that I cannot hear, and I holds the first turn. From this slice on I's next message is a proposal; R opens it, changes to epoch 1, and I holds the epoch-1 chain from block 0, so the dead chain is replaced. Traced: `steps: 1`, drain 1 to 12 rounds, no RESYNC needed. In 4008, 50055, 50243 and 50726 the sender nobody hears is I, Proposing (its own proposal is what cannot be opened): `steps: 0`. So the author's "subset, same cause" is right; what remains is the case where the unheard side holds the turn or is Proposing.

**Oracle and rulings.** G12 and unit `m3-window-bounds` ("exactly ... w = max(b, r) + 1") restate line 604; the text forces them. One reading is not forced: invariant **I2** ("a block of at most A + 255, hence at most the peer's b + 255, inside the window of G12 ... claim (1) of line 607 without exception") proves only the upper edge. The lower edge holds when the RESYNC is sealed, not when it arrives after a message of its block. Claim (1) of line 607 ("every RESYNC frame it emits lies inside the receiver's resync window, whatever is lost in between") is false under reordering for a sender that is not capped, and so is the second half of claim (3) ("when a reply reaches X, A rises") when the replier also sends. No oracle unit delivers a RESYNC after a message of its own block (`m3/model.rs` and `liveness.rs` name no reordering). Line 605 already defines the receipt for j' <= b ("Otherwise change no position"). This is **M7R-6**, an owner question on I2 and line 604/607.

**How long delivery is stopped** (one node pair, the deaf direction, one message each way per step, steps of 60 s unless said; `m7r_f1.rs` scratch test):

| Channel | Healed after | Time |
|---|---|---|
| In order | 60 messages of I | 61 min |
| Each [RESYNC, message] pair swapped with probability 1/2 (200 seeds) | median 92, 90% 156, 99% 285, max 317; 24 of 200 over 128 | 1.5 to 5.3 h |
| Always swapped, R as talkative as I | 1,949 messages of I (R's rule (b) 63 times overtaken, then **I's rule (c)** at b = L + 64) | 32 h at 1/min, 13.5 d at 1/10 min |
| Always swapped, R sends 1 per 4, 8 or 30 of I | 7,549 messages of I: the send cap (line 603), which releases it at once | 5.2 d at 1/min |
| An active relay holds each RESYNC of R until R's next message, R as talkative | 1,949 (rule (c)) | as above |
| The same relay, R sends 1 per 4, 8 or 30 of I | **not in 12,000 rounds**: capped at 7,548, and every capped reply of R is overtaken too | no bound measured |
| I reboots | at once | |
| R reboots | at I's next block start (29 messages) | |

**Is it worse for an active relay?** A relay that drops R's RESYNCs (type 0x05 in clear) already holds I at its cap under line 607 ("dropping relays ... may hold a sender at its cap"). The reordering relay reaches the same end, with R's frames all delivered and none lost, so loss statistics do not show it; it gains no key material, no reuse, no double delivery. Safety is unaffected.

**Inside the specification, a node can** (each with its risk): (1) let the platform put a gap between a RESYNC and the next message; needs a held output, but Q-1 bars the node from holding a body, so only the RESYNC can wait, which delays it further. (2) Seal the rule (b) or (g) RESYNC at `poll` as soon as the chain stands at a block start, instead of with the next message: the two frames are then apart whenever traffic is slower than the poll. Risk: needs a ruling, as G6 places the decision at the block the sender enters; extra RESYNCs after a late arrival; a burst still brings them together. (3) Reboot, or the user's healing request, when nothing is heard: manual. (4) Accept it as latency and have the owner rule the harness: deliver the drain in order, or drain past 64 blocks. No check, drain or window was changed here.

**v0.4 proposal.** w = max(b, r + 1), that is, keep `resync_entry(b)` until it is used. Experiment on 98f6c34: 0 violations in 1,200 conversations, always swapped heals in 29 messages, the active relay in 28. Risks: one more tag (4 bytes) per live chain; a RESYNC at j = b is accepted after later messages of its block, so k must be dropped by the frames already accepted from it (line 604), and A (a maximum) and rule (g) act on an older report; the §7.4 tag-count figures of line 581 change; M3's frozen units and vector `m3-window-bounds` must be re-issued by the owner; and a RESYNC delayed past its own block is still lost (32 messages later). It exposes no new secret: `RSK` is held for the epoch anyway (line 611 exception). The alternatives are to repeat a RESYNC's acknowledgement fields in the first message of a block (a wire change), or to send each RESYNC twice (airtime, and a swap still loses both with a small probability).

## R10 measurement

Probe: scratch copy of 98f6c34 (and of the base 2d44889) with the scanning allocator of `m2_heap_scan.rs` extended to several 32-byte needles (stored masked, compared byte by byte so the probe leaves none), a table of live blocks, and a scan of 256 KiB of dead stack after every node call. The secrets are recorded by a first deterministic run on another thread, then the same run is repeated armed. Controls: a planted block and a planted stack frame are both found. Two profiles (`release`, and the `test` profile): host only, aarch64. 22 pairing runs (optical and sas; plain, replacing, flight 4 lost, power cut at four mutations of R's save and of I's save), and six direct `install_session` runs (I, R, no `x_0`, P-12, store cut on each side).

| | base 2d44889 | 98f6c34 |
|---|---|---|
| Copies in a heap block when it is **freed** | 1 to 5 of each of `s_0`, `b_init`, `x_0` (blocks of 232, 712 and 768 bytes: the effects queue and the boxed machines) | **0 of all three, in every run, both profiles** |
| Copies in the **live** heap after a completed pairing | 2 (`s_0`, one per node) | `s_0` 4 to 7, `b_init` 4 to 7, `x_0` 2 to 5 (1 legitimate), all inside the 5,680-byte boxed `SessionState` of each node |
| The same after 600 more messages and 9 steps | 2 | **unchanged**, except that `x_0`'s legitimate copy goes; a stale `x_0` remains (1 to 2) |
| Copies in the dead stack right after a node call | 3 to 8 | 9 to 32 |
| A failed or refused install (P-12, no `x_0`) | | nothing left |

Cause: the seed, its keys and the state are built by value, so copies lie in dead stack frames; the state is then built over that memory and its unwritten bytes (payloads of `None` and unused enum variants, padding) are copied with it into the box. They are never overwritten while the session is loaded. The take-in-place and boxing of decision 8 do what they claim for **freed** blocks, and the claim "no heap copy is left" is false for **live** ones. No copy is stored: the records are encoded field by field, so R10 as written in `docs/roadmap.md` (storage) holds. Line 612 does not: with `S_0` from a captured RAM all epoch-0 keys (`CK`, `RSK`, `RK_0`) follow, and with `x_0` the step to epoch 1.

Control: mutation P03 (a take that leaves a copy) is seen (see the table). Partial copies: one run (16-byte prefix scan, power cut at I's save) showed 16 bytes of `s_0` in the padding of a freed 256-byte `Vec<Output>`; the 32-byte scan shows no full copy there.

Fix direction, tried in the scratch copy (safe code, two calls): zero 64 KiB of dead stack (`Zeroizing<[u8; 65536]>`, `inline(never)`, `black_box`) at the start of `Node::install` and again in `establish_full_as` between consuming the seed and building the state. Result in both profiles: **0 live copies after pairing in every plain and replacing run** (the one legitimate `x_0` on R goes when it is spent), dead stack 2 to 7. It depends on the compiler and must stay measured: a live-heap unit in the conformance package, since a `cargo test` in `cairn-core` may hold no `unsafe`. Not tried on the target. The cost is 64 KiB of stack at an install; a smaller size and boxed secrets would do on the device.

P03 control (the mutant that leaves a copy in place): freed copies 2 of each in blocks of 928 and 232 bytes, so the freed-block half of the probe sees what decision 8 removed.

## Commands and exit statuses

Tip 98f6c34, `CARGO_TARGET_DIR` under `target/m7-review`, `--locked`, each status read directly, never through a pipe. `make verify` was not run (brief).

| Command | Result |
|---|---|
| `cargo fmt --check`, and with `conformance/Cargo.toml` | 0, 0 |
| `cargo clippy --all-targets -- -D warnings`: workspace; `cairn-core` none, `pairing`, `pairing,test-hooks` | 0, 0, 0, 0 |
| `cargo test -p cairn-core`: none, `pairing`, `pairing,test-hooks` | 0, 0, 0 (83, 171, 255 passed; 1, 1, 2 ignored) |
| The same with the review tests | 0, 0, 0 (98, 191, 275 passed; 4, 4, 5 ignored) |
| The three ignored reproductions, run with `--ignored` | 101 each, by assertion, as the findings say |
| `cargo test -p cairn-wallet-link` | 0 (75, 1 ignored) |
| Bare-metal `riscv32imac-unknown-none-elf`: workspace without the host-only crate, and `cairn-core --features pairing` | 0, 0 |
| Conformance f0, m3, m4a, m4b, heap scan | 0 (47, 76, 37, 54 and 1 ignored, 5) |
| Oracle SHA-256 lists f0, m3, m4a, m4b; `check_protected.py --require-core protected.sha256` | 0 |
| `demo` | 0 (2 ratchet steps, 0 violations) |
| Smoke, seeds 1000, 2000, 3000 | 0 |
| Smoke 4000; `make accept-smoke` | 1; 2 (seed 4008 only, M7-F1) |
| `make push-check` | 0 |

## Limits

- One AI reviewer, one session; **no human cryptographer**. Not a security claim.
- The R10 probe is host only (aarch64, two profiles); nothing was measured on the riscv32 target. It looks for 32 contiguous bytes, so registers, spilled halves and XORed forms are not seen.
- `make verify`, the fuzz targets and the protocol models were not run. The liveness unit of m3 was left out of the mutant runs (time), not of the gate.
- Conformance suites ran against only the 12 session mutants the `cairn-core` tests let through.
- The healing times of M7-F1 come from one scratch harness with one message each way per step.

## Appendix: the R10 probe

Scratch only: it needs an `unsafe` global allocator, so it is not committed as a test. Listing (add a `probe` module to `cairn-core` that records `s_0`, `b_init` and `x_0` masked with 0xA5 into `NEEDLES` while `RECORD` is set, and prints the sizes of `Session`, its state and cold and hot parts):

```rust
//! Reviewer's R10 probe (scratch only).
#![cfg(feature = "pairing")]
mod wiring_support;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};
use cairn_core::controller::Mode;
use cairn_core::node::InstallStatus;
use cairn_core::{FullSeed, Role, Fingerprint};
use cairn_core::probe::{NEEDLES, RECORD};
use cairn_primitives::SecretBytes;
use cairn_store::SessionStatus;
use wiring_support::*;

const NAMES: [&str; 6] = ["I.s0/R.s0", "I.b_init/R.b_init", "I.x0(none)", "R.s0", "R.b_init", "R.x0"];
static ARMED: AtomicBool = AtomicBool::new(false);
static FREED: [AtomicUsize; 6] = [const { AtomicUsize::new(0) }; 6];
static FREED_SIZE: [AtomicUsize; 6] = [const { AtomicUsize::new(0) }; 6];
// live blocks
const SLOTS: usize = 1 << 17;
static PTRS: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
static LENS: [AtomicUsize; SLOTS] = [const { AtomicUsize::new(0) }; SLOTS];
static LOCK: AtomicBool = AtomicBool::new(false);
fn lock() { while LOCK.swap(true, Acquire) { std::hint::spin_loop() } }
fn unlock() { LOCK.store(false, Release) }
fn slot(p: usize) -> usize { (p >> 4).wrapping_mul(0x9E3779B97F4A7C15) >> (64 - 17) }
fn add(p: usize, n: usize) { lock(); let mut s = slot(p); loop { let v = PTRS[s].load(Relaxed); if v == 0 || v == 1 { PTRS[s].store(p, Relaxed); LENS[s].store(n, Relaxed); break; } s = (s + 1) % SLOTS; } unlock(); }
fn del(p: usize) { lock(); let mut s = slot(p); loop { let v = PTRS[s].load(Relaxed); if v == p { PTRS[s].store(1, Relaxed); break; } if v == 0 { break; } s = (s + 1) % SLOTS; } unlock(); }
// Needles are kept XOR 0xA5 and compared one byte at a time, so the probe itself
// never puts a needle on the stack or in a block.
static SET: [AtomicBool; 6] = [const { AtomicBool::new(false) }; 6];
#[inline(never)]
fn at(p: *const u8, k: usize) -> bool {
    for j in 0..32 { let v = unsafe { core::ptr::read_volatile(p.add(j)) } ^ 0xA5; if v != NEEDLES[k][j].load(Relaxed) { return false; } }
    true
}
#[inline(never)]
fn count(p: *const u8, len: usize, k: usize) -> usize { if len < 32 { return 0; } let mut c = 0; for i in 0..=len - 32 { if at(unsafe { p.add(i) }, k) { c += 1; } } c }
static BT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
fn inspect(p: *const u8, len: usize) { if !ARMED.load(Relaxed) { return; } for k in 0..6 { if SET[k].load(Relaxed) { let c = count(p, len, k); if c > 0 { FREED[k].fetch_add(c, Relaxed); FREED_SIZE[k].store(len, Relaxed);
    if std::env::var_os("R10_BT").is_some() { ARMED.store(false, Relaxed); eprintln!("FREED needle {k} size {len}\n{}", std::backtrace::Backtrace::force_capture()); ARMED.store(true, Relaxed); } } } } }
struct Scan;
unsafe impl GlobalAlloc for Scan {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { let p = System.alloc_zeroed(l); if !p.is_null() { add(p as usize, l.size()) } p }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 { self.alloc(l) }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { inspect(p, l.size()); del(p as usize); System.dealloc(p, l) }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let q = self.alloc(Layout::from_size_align_unchecked(n, l.align()));
        if !q.is_null() { core::ptr::copy_nonoverlapping(p, q, l.size().min(n)); self.dealloc(p, l); } q }
}
#[global_allocator]
static G: Scan = Scan;

#[inline(never)]
fn live() -> [usize; 6] {
    let mut out = [0; 6];
    for k in 0..6 { if SET[k].load(Relaxed) { for s in 0..SLOTS { let p = PTRS[s].load(Relaxed); if p > 1 { let c = count(p as *const u8, LENS[s].load(Relaxed), k); if c > 0 && std::env::var_os("R10_LIVE").is_some() { let l = LENS[s].load(Relaxed); let offs: Vec<usize> = (0..=l - 32).filter(|i| at(unsafe { (p as *const u8).add(*i) }, k)).collect(); println!("   live needle {k} in block {p:#x} of {l} at {offs:?}"); } out[k] += c; } } } }
    out
}
/// Copies in the dead stack (256 KiB below this frame).
#[inline(never)]
fn dead_stack() -> [usize; 6] {
    const LEN: usize = 256 * 1024;
    let here = 0u8; let top = (&here as *const u8 as usize) - 1024;
    let mut out = [0; 6];
    for k in 0..6 { if SET[k].load(Relaxed) { out[k] = count((top - LEN) as *const u8, LEN, k); } }
    out
}
static MAXST: [AtomicUsize; 6] = [const { AtomicUsize::new(0) }; 6];
#[inline(never)]
fn wipe_small() { let mut a = [0u8; 300 * 1024]; for b in a.iter_mut() { unsafe { core::ptr::write_volatile(b, 0) } } std::hint::black_box(&a); }
#[inline(never)]
fn wipe_stack() { let mut a = [0u8; 512 * 1024]; for b in a.iter_mut() { unsafe { core::ptr::write_volatile(b, 0) } } std::hint::black_box(&a); }

fn thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T { std::thread::Builder::new().stack_size(32 << 20).spawn(f).unwrap().join().unwrap() }
fn clear() { for k in 0..6 { SET[k].store(false, Relaxed); for b in &NEEDLES[k] { b.store(0, Relaxed); } FREED[k].store(0, Relaxed); FREED_SIZE[k].store(0, Relaxed); } }
fn freed() -> ([usize; 6], [usize; 6]) { (std::array::from_fn(|k| FREED[k].load(Relaxed)), std::array::from_fn(|k| FREED_SIZE[k].load(Relaxed))) }

#[derive(Clone, Copy, PartialEq, Debug)]
enum How { Plain, SasNo, CutR(u64), CutI(u64), Replace, DropF4, BadF4 }

fn scenario(mode: Mode, how: How) -> (Side, Side) {
    let (mut i, mut r) = (provisioned(11, 10_000), provisioned(22, 20_000));
    if how == How::Replace { pair(&mut i, &mut r, mode, &mut pass); i.replace = true; r.replace = true; }
    let mut done = false;
    let mut hook = |to: Who, bytes: &[u8], node: &mut N| {
        if ARMED.load(Relaxed) { let d = dead_stack(); for k in 0..6 { MAXST[k].fetch_max(d[k], Relaxed); } wipe_small(); }
        match how {
            How::CutR(k) if to == Who::R && is_flight3(bytes) && !done => { done = true; let at = node.medium().mutations() + k; node.medium_mut().fail_at(at, false); }
            How::CutI(k) if to == Who::I && is_flight4(bytes) && !done => { done = true; let at = node.medium().mutations() + k; node.medium_mut().fail_at(at, false); }
            How::DropF4 if is_flight4(bytes) => return false,
            _ => {}
        }
        true
    };
    wipe_stack();
    pair(&mut i, &mut r, mode, &mut hook);
    (i, r)
}

fn measure(mode: Mode, how: How) {
    clear();
    RECORD.store(true, SeqCst);
    // Record from a run that reaches both saves with the same draws.
    let rec = if how == How::Replace { How::Replace } else { How::Plain };
    thread(move || { let _s = scenario(mode, rec); });
    RECORD.store(false, SeqCst);
    for k in 0..6 { let any = NEEDLES[k].iter().any(|b| b.load(Relaxed) != 0); SET[k].store(any, Relaxed); }
    if std::env::var_os("R10_CTL").is_some() { control(); }
    let (fr, sz, lv, st, res, rows_n) = thread(move || {
        ARMED.store(true, SeqCst);
        let (i, r) = scenario(mode, how);
        let st = dead_stack();
        let lv = live();
        let mut i = i; let mut r = r;
        if how == How::Plain || how == How::Replace {
            wipe_stack();
            for n in 0..300u32 { let t = format!("m{n}"); exchange(&mut i, &mut r, 1, &t); exchange(&mut r, &mut i, 1, &t); }
            println!("   after 600 messages (cs {:?}): live={:?}", i.node.sessions()[0].view.as_ref().map(|v| v.cs), live());
        }
        let res = (i.results(), r.results());
        let n = (rows(&i.node), rows(&r.node));
        ARMED.store(false, SeqCst);
        let (f, z) = freed();
        (f, z, lv, st, res, n)
    });
    let sts = |v: &Vec<(Fingerprint, SessionStatus)>| v.iter().map(|x| format!("{:?}", x.1)).collect::<Vec<_>>();
    println!("{mode:?} {how:?}: freed={fr:?} sizes={sz:?} live={lv:?} dead_end={st:?} dead_max={:?} results={res:?} rows={:?}/{:?}", std::array::from_fn::<usize, 6, _>(|k| MAXST[k].swap(0, Relaxed)), sts(&rows_n.0), sts(&rows_n.1));
}

fn sec(n: u8) -> SecretBytes<32> { SecretBytes::new(std::array::from_fn(|k| (k as u8).wrapping_mul(37).wrapping_add(n))) }
fn fseed(role: Role, x: bool) -> FullSeed {
    let x0 = sec(0x51);
    let public = cairn_primitives::x25519::public_key(&x0);
    FullSeed { role, s0: sec(0x11), th: [7; 32], fp_i: [1; 32], fp_r: [2; 32], x0_public: public, x0_secret: (role == Role::R && x).then_some(x0), b_init: sec(0x31) }
}
fn direct(name: &'static str, role: Role, x: bool, prep: fn(&mut N)) {
    clear();
    for (k, n) in [(0, 0x11u8), (1, 0x31), (2, 0x51)] { let s = sec(n); for (a, b) in NEEDLES[k].iter().zip(s.expose()) { a.store(*b ^ 0xA5, Relaxed); } SET[k].store(true, Relaxed); }
    thread(move || {
        let mut n = boot(medium(), 5_000);
        prep(&mut n);
        let seed = Box::new(fseed(role, x));
        wipe_stack();
        ARMED.store(true, SeqCst);
        let st = if role == Role::I { InstallStatus::Paired } else { InstallStatus::Pending };
        let out = n.install_session(*seed, st).map(|o| o.len());
        let ds = dead_stack(); let lv = live();
        ARMED.store(false, SeqCst);
        println!("direct {name} {role:?}: {out:?} freed={:?} live={lv:?} dead_stack={ds:?}", freed());
        drop(n);
    });
}

#[test]
fn r10() {
    println!("needles {NAMES:?} sizes Session, State, Cold, Hot {:?}", cairn_core::probe::sizes());
    for mode in [Mode::Optical, Mode::Sas] {
        for how in [How::Plain, How::Replace, How::DropF4, How::CutR(0), How::CutR(1), How::CutR(3), How::CutR(4), How::CutI(0), How::CutI(1), How::CutI(4), How::CutI(5)] { measure(mode, how); }
    }
    let _ = (How::SasNo, How::BadF4);
    fn none(_: &mut N) {}
    fn same(n: &mut N) { n.install_session(FullSeed { role: Role::I, s0: SecretBytes::new([9; 32]), th: [1; 32], fp_i: [1; 32], fp_r: [2; 32], x0_public: [9; 32], x0_secret: None, b_init: SecretBytes::new([8; 32]) }, InstallStatus::Paired).unwrap(); }
    fn cut(n: &mut N) { let at = n.medium().mutations() + 1; n.medium_mut().fail_at(at, false); }
    direct("ok", Role::I, false, none); direct("ok", Role::R, true, none);
    direct("no x0", Role::R, false, none);
    direct("P-12", Role::I, false, same);
    direct("store cut", Role::I, false, cut); direct("store cut", Role::R, true, cut);
}

/// Positive control: a block with the needle, freed; and a frame that leaves it on the stack.
#[inline(never)]
fn plant() { let mut a = [0u8; 16384]; for j in 0..32 { let v = NEEDLES[0][j].load(Relaxed) ^ 0xA5; unsafe { core::ptr::write_volatile(&mut a[j], v) } } std::hint::black_box(&a); }
fn control() { thread(|| { wipe_stack(); ARMED.store(true, SeqCst); let before = FREED[0].load(Relaxed); let mut v = vec![0u8; 64]; for j in 0..32 { v[j] = NEEDLES[0][j].load(Relaxed) ^ 0xA5; } drop(v); plant(); let st = dead_stack(); ARMED.store(false, SeqCst); println!("control: freed +{} dead_stack {:?}", FREED[0].load(Relaxed) - before, st); for k in 0..6 { FREED[k].store(0, Relaxed); FREED_SIZE[k].store(0, Relaxed); } }) }
```
