# M3 (resync, §7.6, rulings Part 3): oracle progress

Plan: `docs/superpowers/plans/2026-11-21-cairn-phase1-rebuild.md` (1.5, 1.6.1, 1.6.4, 1.7, 1.9, Section 2 A and B, 4.2, Q-17, Q-18).
Branch `oracle/m3-m4a`, cut from `origin/f0/build` at `edc4d7d22b36ce319799c3dd980e7945d4ad2e93` (F0 Stage D on `ORACLE_f0` = `e58c717`); that commit is the checklist baseline.
Specification read: `docs/spec/cairn-wire-v0.3.md`, SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894` (§7.5, §7.6: lines 560, 567, 589, 595 to 606, 679). Rulings: `stages/00_design/output/revision7_rulings.md`, SHA-256 `a4b765d9a6d1ea9d2c344a19e83487076411b9a7b25b4303ccda1c5257740759` (Part 3, G1 to G14, R7-01 to R7-08, R7-24, R7-29 to R7-31, R7-36, R7-37).
Started from the unverified draft `origin/wip/m3-oracle-draft` (`a0b047a`), reviewed unit by unit against the rulings and the F0 API, then completed and checked here. No `tests/vectors/` file, frozen spec, `conformance/src/` or `crates/*/src` file is edited. Outside the M3 paths, this oracle changes two files: it appends one test to `conformance/tests/m2_heap_scan.rs` (Q-18) and adjusts two M2 tests to ruling G6.1 under the owner's grant of 2026-11-22: `v08` in `crates/cairn-core/tests/review_m2_fix.rs` and `a_reopened_kept_resync_is_not_heard` in `crates/cairn-core/tests/rule_b.rs`. All three are listed below.

## Stage A: what was written

- 70 units: the 69 of 4.2 and `m3-rule-b-at-every-block-start` (below). `conformance/tests/m3.rs` holds one-line wrappers; the bodies are in `conformance/tests/m3/{sender,receiver,limiter,session,boot,cap,liveness,property}.rs`, the reference model in `m3/model.rs` and the fixtures in `m3/support.rs`.
- Pure-machine units (`sender.rs`, `receiver.rs`, the limiter units of `limiter.rs`, the harness of `liveness.rs`) call `cairn_core::resync::{gate, is_capped, fresh_block, decide, sealed, message_sealed, on_peer_ack, chain_replaced, on_resync, on_resync_entry_dropped, on_message_frame}`, `WindowTags` and `ReplyLimiter` directly, with `ResyncParams::spec()` (or `ResyncParams::scaled` in the liveness search). Every machine unit first checks `ResyncParams::spec()` against the specification through `support::p()`.
- Session-level units use two `Session`s from the legacy `establish` (epoch 0, no ratchet; F0 open point 8 keeps `send_message` on `establish_full` sessions `NotImplemented` until M4), through the new API (`send_message`, `on_frame`, `poll`, `load`, `encode_state`, `view`, `tags`) and `codec::{decode_state, encode_state}`. Far positions (capped senders, a receiver at b = 239) are reached by editing the state through the codec (`Side::edit_stored`: `decode_state`, edit, `encode_state`, `Store::commit_session`), then a power loss, `Store::boot` and `Session::load`. They are never reached by thousands of sends.
- Constants are never typed in. Every number is read from the frozen text in `m3/support.rs`, by unique anchors: "each block key gives 32", "A + 240", "A + 255", "b + 256", "advanced 64", "j >= A + 2", "j < 2^19", "at most one reply per 60 seconds", and the grant list "at 0, 60, 180, 420, 900 and 1,860 seconds". Others come through `cairn_conformance::spec` (`frame_total`, `frame_fields`, `labels`, `failure_ids`, the "Frame types" table). One hour is 3,600 s by definition. The scaled constants of R7-02 in `liveness.rs` carry a comment naming the ruling.
- Keys and entries are derived by the test from §7.2, line 595 and §9.1 with the §3 labels; `resync_entry` itself is not used to build expected values.
- `rules.tsv` has the 69 rule units; the table unit `m3-s13-m-07` comes from the generator. `checklist.json` has 70 units and was generated with `python3.11 scripts/gen_checklist.py m3 --baseline edc4d7d22b36ce319799c3dd980e7945d4ad2e93 --rules stages/02_build/loop/m3/rules.tsv`. M3 is in the generator's `FAILURE_SELECT`, so no script change was needed.
- `oracle_files.txt`. As plan Section 2 item 5 says, it leaves out `checklist.json` and `m2_heap_scan.rs`.
- The heap-scan test `m3_refused_body_leaves_no_marker` is appended to `conformance/tests/m2_heap_scan.rs` (Q-18; the hygiene clause of `m3-core-holds-no-message-queue`). It holds the file's `SCAN_LOCK` and changes no existing line. The body is a stack array carrying a 16-byte marker. X (R) is set by the codec at block A + 240 with A = 0, then a power cycle and `load`. Five sends refused with `Err(Capped)`, three `poll` calls and dropping the session must free no heap block that holds the marker. The cap is read from the frozen text ("MUST NOT enter a block j >= A + "), and BK_240 is derived from the §3 labels. It passes on the baseline, because F0 already refuses a capped send and holds no queue. It is a gate test that M3's code must keep green; it is not a checklist unit.

### Changes from the draft (review of `a0b047a`)

- The draft's text named the old base `7afcbf1` and parked C0 and B8; both are resolved on `f0/build`, so that text is rewritten and the checklist regenerated on the new baseline. `DRAFT.md` is removed.
- Four draft units passed on the baseline. `m3-on-receipt-jump-and-skipped`, `m3-older-resync-finds-no-tag` and `m3-junk-resync-frame-derives-nothing` passed only because F0 still drives M2's legacy resync window through the session. Each now opens with its machine-level half, which the skeleton cannot meet:
  - `on_resync` accepts a fresh RESYNC(10) at b = 0 with `jump_to: Some(10)`, and r = k = 10.
  - After RESYNC(10), `WindowTags::build` holds no tag of a block <= 10 except `Kept(10)`.
  - The window at b = 0 costs at most window + 1 derivations and holds none of the 2,000 junk tags.
- `m3-limiter-schedule` still passes. It is legitimately satisfied by an earlier milestone: F0 Stage A moved M2's `ReplyLimiter` bodies into `resync/sender.rs` (plan 1.6 table, `ReplyLimiter` row), and the schedule of line 606 is unchanged by R7-24. The R7-24 anomaly units (`m3-timer-anomalies`, `m3-timer-two-backward-steps`) are red.
- The draft's `HEAP_SCAN_BODY` was never written. The test above is new. It also does not need the merge or `--test-threads=1` that the draft asked for, because F0 added `SCAN_LOCK`.
- `m3-rule-d-hello` gained a second half: a fresh I's `poll` seals the hello RESYNC(1) alone, its first message follows at (1, 0), and a fresh R's `poll` seals nothing. The reference model's `poll` (`model.rs`) owes rule (d) in the same case. Both follow decisions.md item 5 (G1: rule (d) is "due while the chain of epoch 0 on I has sealed nothing"; §6.4 sends the hello at Done). After the change the reference model still passes the search at both headroom tops (291,950 states exhaustive, about 24,000 in the walks, about 58 s each), and every control still fails.
- Every other draft unit was kept after review against G1 to G14, R7-01 to R7-08, R7-24, R7-29 to R7-31, R7-36 and R7-37. The review found the sender, cap, model and receiver units consistent with the rulings.

## The S1 finding

`origin/s1/rule-b` (commit `1bacee9`) found two gaps in rule (b). First, rule (b)'s "start of a block" must include the position after all 32 entries of a block are used. Second, "heard" must be cleared on block entry (ruling G1). No 4.2 unit pinned either, and `m3-rule-b-quiet-block` could be met by a skip. The added unit `m3-rule-b-at-every-block-start` (`sender.rs`) covers both:
- At machine level, `full(j)` (block j entered, all entries used) is a block start of j + 1 for `fresh_block`, `decide` (rule (b)) and `is_capped`.
- At session level:
  - Rule (b) fires at a natural block start after 32 sends.
  - A frame heard in block j - 1 suppresses it at j.
  - A frame heard only in block j - 2 does not, because "heard" is cleared on entering j - 1.
  - A frame heard after the last entry of block j - 1, but before block j is entered, suppresses it at j.

`m3-rule-b-quiet-block` also reaches its block by filling the previous one.

## Deviations from 4.2, and why

1. The unit count is 70, not 69: `m3-rule-b-at-every-block-start` is added (above).
2. `m3-late-frame-does-not-drop-kept-entry` also runs W5's first case at session level: R keeps k = 240, a late DATA from block 1 opens under a skipped key, k stays, and the next retransmission reopens and is answered. So the unit is not met by the skeleton's identity placeholder.
3. `m3-capped-is-derived-from-stored-state`: the "after a reload" half boots sessions at leases A + cap - 2 to A + cap, and checks `view().capped` and `is_capped` on the stored state.
4. `m3-release-is-reported-to-caller` differs in three cases:
   - (ii) uses next block cap + 1 (A from 0 to 1 after a reboot) instead of 250, so no headroom is spent.
   - (iv) runs `fail_at` at every mutation of the receipt commit.
   - (vii), "a frame that halts", is not reachable with `establish` sessions (no ratchet, no Braid) and is not written. It needs M4 or M5 (below).
5. `m3-rule-c-survives-reboot` uses an R that has sealed nothing, so no boot RESYNC hides rule (c). It requires at least one failure point that keeps the receipt and loses the emission.
6. `m3-capped-boot-seals-nothing` also checks W3's lead-in: the boots at cap - 2 and cap - 1 seal unflagged RESYNCs, and the boot at cap seals the flagged one.
7. `m3-send-cap` cannot cover CHUNK or ACK frames, which need the Braid (M5). It covers user frames.
8. `m3-junk-resync-frame-derives-nothing` reads `Session::expands()` at session level, because `WindowTags::expands` is not reachable through the session API. Its machine half reads `WindowTags::expands` directly.
9. Some units check extra cases beyond their lines:
   - M-07 also checks that a second copy is M-03 with no AEAD trial.
   - `m3-rule-f-reply` checks that an unflagged RESYNC gets no reply.
   - `m3-kept-block-stored-as-number` checks that k survives a reboot.
10. **Liveness bound (R7-02 "Bound"), for the Stage C reviewer.** The ruling allows a split into an exhaustive search to block 2 x cap and seeded random walks to 5 x cap. `m3-cap-liveness-exhaustive-small` searches the following, at both headroom tops (cap + 2 and cap + 3), with a 400,000-state budget that fails loudly:
    - Exhaustive part: every move sequence of at most 7 moves, with no sending block above 2 x cap, from each of a set of start states (`prefixes`). These are the fresh pair, and states on the way to and inside a capped period, reached by legal moves with every frame lost.
    - Random part: 300 seeded walks of up to 400 moves to 5 x cap, with partition and boot phases.

    This is narrower than "all sequences to 2 x cap", which the draft measured as out of reach (about 2.4 times more states per move; 257,000 states after 12 moves). The reviewer decides whether it meets R7-02. The run prints the number of distinct states.
11. `m3-cap-liveness-trace-replay` replays the shortest failing trace of each control and 1,000 seeded random traces of 16 moves at the real constants. Half of the random traces start from both parties booted at block 239, so the capped paths are reached without 7,680 sends.

## Oracle assumptions (for the reviewer)

These are recorded as rulings in `stages/00_design/output/decisions.md`, 2026-11-23, "M3 and M4a oracle open points", items 1 to 7.

- `load` resumes a chain that sealed anything before the boot at `(send_lease, 0)` (line 589, G8). This supersedes F0 open point 6 from M3 on. A chain after a boot is at `send_lease`, not entered, with `lease == block`. If the sender is not capped, the boot RESYNC commit writes this. If it is capped, the move is held in RAM until the next commit.
- `view().capped` follows G2: the next message entry is the first entry of a block n >= A + 240. It equals `send_lease >= A + 240` right after a load.
- `RuleSet` bit n is the n-th `ResyncRule` variant in declaration order (`1 << (rule as u8)`).
- `decide` receives each owed rule both as a `RuleSet` bit and in the matching `SendResyncRam` field. It ignores rule (b) at block 0 (G6 item 1).
- A chain right after sealing RESYNC(a) stands at `(a, 0)` with `send_lease = a + 1`. It may be represented either as block a not entered, or as block a entered with no entry used; units that build such a `SendView` require the same answer for both.
- Each rule has one decision point (plan 1.7), except rule (d), which has two:
  - rule (a): `Load`;
  - rules (b), (d) and (g): `BlockStart`;
  - rule (d) also at `Poll`: a fresh I's `poll` seals the hello;
  - rules (c) and (f): `Reply`;
  - rule (e) and the capped retransmission: `Poll`.

  A capped sender with a capped announcement and nothing owed returns `Retransmit` at `Poll`. Rule (e), after block A + 239 is filled, is sealed by the next `poll` or the next emission, not inside the 32nd send.
- A capped boot's `load` releases exactly one fresh frame, the flagged RESYNC at A + cap, which also discharges rule (a) (W3). While the sender is capped with a capped announcement, `load` releases nothing fresh.
- Rejects and drops are `Err(Reject(id))`, M-03 included (as in F0). A resync-entry drop's "consumed" state is the stored record with `recv_resync.opened` raised to the entry's block and nothing else. This relies on `encode_state(decode_state(x)) == x`, F0's round trip.
- The reply limiter is checked call for call against a transcription of R7-24 (`limiter.rs`, `Rule`):
  - A reading below the reference moves the reference and re-measures the current interval from it.
  - Equal readings change nothing.
  - A sum beyond `u64` means "not yet", so there is no grant at `u64::MAX`.
  - The gaps are line 606's list (60, 120, 240, 480, 960 s), then one hour.
  - A fresh flagged RESYNC is answered without the limiter (G9) and resets it.
- The liveness harness's `Impl` calls only `cairn_core::resync` functions with `ResyncParams::scaled`; its chain model is the test's. The reference model `Model` must pass, and each of the three controls (`BootInHeadroom`, `FrozenReply`, `KeptDroppedByAnyFrame`) must fail. A check that passes a control is void.

## Needs an F0 change (not made; for the controller)

- **`SessionView::capped` doc.** The protected doc in `session/state.rs` says "`send_lease >= A + 240`, from stored state". A proposed one-line clarification: "authoritative cap level (R7-37, G2): the next message entry is the first entry of a block n >= A + 240; from stored state; right after `load` this is `send_lease >= A + 240`". The units follow G2 (decisions.md item 2).
- **No public read of the G1 RAM fields.** A `Session` exposes neither the G1 RAM fields (boot due, heard, the rule (g) block and owed counts, the owed reply, the limiter's reference reading) nor `WindowTags::expands`. This limits three units:
  - `m3-capped-send-refused-without-state-change` checks these fields only through behaviour.
  - `m3-resync-state-stored-and-restored` cannot observe that "heard" and the rule (g) block restart at boot.
  - `m3-junk-resync-frame-derives-nothing` reads the window cost only at machine level.

  A conformance hook behind `test-hooks` (for example `Session::test_resync_ram()`) would close all three.
- **`RuleSet` bit order.** A one-line doc on `RuleSet` in `resync.rs` would make decisions.md item 3 explicit.

## Parked for the owner

- `m3-release-is-reported-to-caller` case (vii), "a frame that halts: no `CapReleased`". No frame halts an `establish` session in M3, which has no ratchet and no Braid, and `test_halt_now` is not a frame. Proposed home: an M4b unit (a frame that halts through R-0x) or an M5 unit (B-0x), with the same assertion.

## Existing tests that M3 behaviour retires or adjusts

The owner's standing grant of 2026-11-22 applies. No change weakens a safety assertion: no counter, entry or key reuse; nothing delivered twice; commit before release; R9 deliver-nothing. The rulings cited are the 2026-11-23 M3 items in `decisions.md`.

**A. Adjusted on this branch.** Both pass on the baseline and must pass after M3.

| Test | Replacement unit | Reason |
|---|---|---|
| `crates/cairn-core/tests/review_m2_fix.rs::v08_message_and_resync_candidates_share_four_trials` | `m3-rule-b-not-at-block-zero`, `m3-never-announces-block-zero` (the rule); the test itself is kept | The original took RESYNC(1) from a fresh I's `take_resync` as rule (b) at block 0, which G6.1 forbids. I now fills block 0 first, so rule (b) owes RESYNC(1) at block 1. The assertions are unchanged (item 8). |
| `crates/cairn-core/tests/rule_b.rs::a_reopened_kept_resync_is_not_heard` | as above | The same G6.1 conflict for a fresh R, which has no hello. R now fills block 0 first. The assertions are unchanged (item 8). |

**B. F0 conformance units that M3 behaviour breaks. Not edited here.**

These are F0 oracle files, hashed under `ORACLE_f0` (`stages/02_build/loop/f0/oracle_files.txt`). The controller adjusts them and re-hashes before M3 Stage D, otherwise Stage D stops on them. Two M3 behaviours cause every break:
- **Rule (d):** `send_message` on a fresh I releases `[RESYNC(1), DATA(1, 0)]`. F0's `support::one_frame` requires exactly one frame.
- **G8, item 1:** `Session::load` of a chain that sealed anything commits a boot RESYNC. So `encode_state()` after `load` no longer equals the records from before the reboot.

| Unit (file) | Breaks because | Adjustment | Property also kept by |
|---|---|---|---|
| `f0-no-release-before-commit-send`, `f0-no-release-before-commit-receive` (`commit.rs`, via `warm`) | Rule (d): `warm`'s `one_frame` on I's first send | `warm` delivers every released frame in order and checks that the last one is the message | `m3-rule-d-hello`, `m3-resync-released-only-after-commit` |
| `f0-ram-equals-store-after-failed-commit` (`commit.rs`) | `warm`; G8: `load` after the reboot commits the boot RESYNC | Compare the decoded stored records after `Store::boot` and before `Session::load` | `m3-boot-resync-sealed-at-load`, `m3-resync-released-only-after-commit` |
| `f0-read-error-during-commit-is-failed-commit` (`commit.rs`) | `warm`; the final `load` commits a boot RESYNC | Compare the stored records before the final `load` | as above |
| `f0-audit-events-only-after-commit` (`commit.rs`) | `warm`; the hello and the boot RESYNC add `Sealed { resync: true }` events | Count only `Sealed { resync: false }` for the per-send figures; keep the uniqueness check over every `Sealed` digest, which now also covers resync entries | `m3-resync-seal-and-open-audited` |
| `f0-power-loss-at-every-mutation` (`commit.rs`, `Conversation::exchange`) | Rule (d) and G8: `one_frame`, and "B4: no RESYNC sealed" no longer holds | `exchange` forwards every released frame in order and records each sealed entry, resync entries by their own key | `m3-power-loss-at-every-mutation`, `m3-resync-entry-single-use` |
| `f0-legacy-adapters-equivalent` (`commit.rs`) | Rule (d): pair b's first `send_message` releases two frames, and pair a's legacy `send` releases only the message (item 10) | Pair a calls `take_resync` before each `send` (the node's order) and delivers its frame first; pair b delivers every frame; the frame sequences and the records are compared | `m3-rule-d-hello` |
| `f0-epoch0-send-body-limit` (`commit.rs`) | Rule (d): I's send at the limit releases `[RESYNC(1), DATA]` | Check that the last frame is the message and that any frame before it is a RESYNC (or send from R) | itself |
| `f0-hot-prefix-is-m2-layout` (`codec.rs`) | Rule (d): I's 40 sends start at (1, 0), so the block, index, lease and count asserted shift, and `one_frame` fails | R sends and I receives, every frame delivered (rule (b) adds RESYNC(1) at block 1); the asserted R positions (block 1, index 8, lease 2, count 24) and I's skipped rows (r2i) then hold | `m3-rule-b-at-every-block-start` |
| `f0-cold-written-only-on-change` (`codec.rs`, `support::deliver`) | Rule (d): `deliver`'s `one_frame` on I's first send | `deliver` forwards every frame in order and checks the last delivery | itself |
| `f0-load-out-of-service-session-is-refused-alone` (`codec.rs`) | Rule (d): session 0 on node A is I, and its first `send_message` releases the hello too | Forward every frame to `bs[0]` | itself |

**Checked and not affected:**
- `f0-load-round-trip`: the sessions never sealed, so no boot RESYNC.
- The `halt.rs` units: R only, or halted; G8 seals nothing for either.
- `f0-next-block-drop-is-consumed`, `m2-receiver-accepts-data-body-to-frame-limit`, and the `codec`, `state`, `pins` and `scan` units.
- `f0_staged_path_leaves_no_secret` in `m2_heap_scan.rs`. Its `frames[0]` of I's first send becomes the hello, so R receives RESYNC(1) and DATA from (1, 1). It still passes, it weakens nothing, and Q-18 forbids changing its lines.
- The M2 core tests other than the two in A:
  - The legacy `send` is unchanged (item 10).
  - The node's hello comes from `mark_hello` plus `take_resync` (item 5).
  - The ignored tests that M3 must turn green (`e14`, `v09`, `v10`, `v11`, `an_unauthenticated_resync_type_frame_costs_no_hashing`) read the same way.

**C. If item 10 is reversed (Q-17's recommendation adopted).** A static trace, not run, finds these M2 tests broken. The causes:
- I's hello shifts every direct I send by one block.
- One commit per send drops the separate lease commit.
- A kept RESYNC trails its message.

The tests:
- `m2_send_and_state.rs`: `f4_the_lease_of_a_later_block_is_stored_before_the_block_is_entered`, `f4_a_finished_block_costs_no_counter_at_boot`, `a_sent_entry_and_the_entered_block_key_leave_the_store`, `f10_no_damaged_record_panics_in_the_decoder_or_afterwards`.
- `m2_receive.rs`: `f1_a_used_skipped_entry_opens_no_second_frame`, `f1_skipped_key_receive_survives_power_loss_without_a_second_delivery` (it passes, but no longer tests its property), `f7_m05_erasure_is_committed`, `m06_drop_erases_the_entry_and_counts`, `lookahead_recognises_block_b_plus_1_and_nothing_beyond`, `stored_record_holds_block_b_and_the_next_block_key_only`, `f9_sealed_and_opened_events_name_the_entry_used`.
- `review_m2.rs`: `e0`, `e2`, `e2b`, `e3`, `e6`, `e17`, `e13b`.
- `review_m2_fix.rs`: `v02`, `v03`, `v06`.
- `rule_b.rs`: all six.
- `epoch0.rs`: `first_send_of_a_block_commits_the_lease_first`.
- `node_power.rs`: `send_outputs_only_after_commit`.

Each can be adjusted by re-basing I's positions by one block, or by sending from R. That cost, with the node-ordering defect, is why item 10 keeps plan 1.9's legacy `send`.

**M4a.** None (its progress.md).

## Stage B results (2026-11-23)

`cargo test --manifest-path conformance/Cargo.toml --test m3` on the baseline plus this oracle: 1 passed, 69 failed, 0 ignored. The wall time was 217.6 s (a second run after the rule (d) change; 220.6 s before it), and the slowest unit is `m3-cap-liveness-exhaustive-small` (N25 budget: 20 minutes). `-- --list` prints 70 tests, equal to the checklist. The build has no warnings, and `cargo fmt --check` is clean on the new files.

Totals: pass 1, not-implemented 5, fail 64, missing 0. (`not-implemented` means the output names `NotImplemented`, as `make conformance-list` counts it.)
- The one `pass` is `m3-limiter-schedule`, which F0 legitimately satisfies (see "Changes from the draft").
- Every `fail` fails for the right reason: the skeleton's behaviour is missing, not the test. Most of the machine units stop at `support::p()` (the placeholder `ResyncParams::spec()` is all zeros). The session units stop at the first frame M3 must release: the boot RESYNC at `load` (G8), the hello (rule (d)), rule (b) at a block start, or a reply (rule (f)). Others stop where F0's legacy window or limiter differs from the M3 ruling: R7-24, R7-29, G12, and M-05 under a resync entry.
- The first failure line of each unit is below. A message ending in `...` is cut.

| Unit | Stage B | First failure (file:line, message) |
|---|---|---|
| `m3-s13-m-07` | fail | `session.rs:220:9` assertion `left == right` failed: epoch not live: consumed and nothing else |
| `m3-never-announces-block-zero` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-mid-block-skips-to-next` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-fresh-resync-at-announced-block-moves-on` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-capped-is-derived-from-stored-state` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-flag-iff-block-at-or-past-a-plus-240` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-first-resync-of-capped-period-at-most-a-plus-240` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-fresh-resync-headroom` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-capped-fresh-only-c-e-f-with-news` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-no-resync-at-2-pow-19` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-one-resync-serves-several-rules` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-rule-b-not-at-block-zero` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-on-receipt-raises-a-only-for-current-epoch` | fail | `sender.rs:666:9` assertion `left == right` failed: Report { ack_epoch: 0, ack_block: 9 } at sending epoch 0 |
| `m3-rule-b-at-every-block-start` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-entry-derivation` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-window-bounds` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-window-stops-at-last-block` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-receiver-after-two-resyncs` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-resync-plaintext-must-match-entry` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-jump-walk-bound` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-late-frame-does-not-drop-kept-entry` | fail | `receiver.rs:295:5` assertion `left == right` failed: the rule (f) reply |
| `m3-kept-entry-dropped-by-frame-at-or-after-its-block` | fail | `receiver.rs:316:9` assertion `left == right` failed: frame from block 240 >= k |
| `m3-limiter-schedule` | pass | ``  |
| `m3-timer-anomalies` | fail | `limiter.rs:134:5` at most one current interval after it |
| `m3-timer-two-backward-steps` | fail | `limiter.rs:178:5` measured from the reference set by the first step |
| `m3-limiter-resets-on-other-frame` | fail | `limiter.rs:215:5` assertion `left == right` failed: a fresh flagged RESYNC is answered at once |
| `m3-limiter-ram-only` | fail | `limiter.rs:284:5` assertion `left == right` failed: granted at 10 s and 70 s |
| `m3-rule-a-boot` | fail | `session.rs:86:5` assertion `left == right` failed: load: one frame: Released { frames: [], deliver: None, notices: [] } |
| `m3-rule-b-quiet-block` | fail | `session.rs:258:9` assertion `left == right` failed: block 1: RESYNC then message |
| `m3-rule-c-report-stale` | fail | `session.rs:86:5` assertion `left == right` failed: R's boot RESYNC: one frame: Released { frames: [], deliver: None, notices... |
| `m3-rule-d-hello` | fail | `session.rs:326:5` assertion `left == right` failed: RESYNC then message |
| `m3-rule-e-capped` | fail | `session.rs:86:5` assertion `left == right` failed: boot RESYNC(239): one frame: Released { frames: [], deliver: None, notice... |
| `m3-rule-f-reply` | fail | `session.rs:86:5` assertion `left == right` failed: reply to the first: one frame: Released { frames: [], deliver: None, noti... |
| `m3-rule-g-peer-behind` | fail | `session.rs:428:9` assertion `left == right` failed: block 1: rule (b) |
| `m3-rule-g-at-announced-block-retransmits` | fail | `session.rs:86:5` assertion `left == right` failed: boot RESYNC(5): one frame: Released { frames: [], deliver: None, notices:... |
| `m3-rule-g-retransmits-once-per-peer-resync` | fail | `session.rs:86:5` assertion `left == right` failed: boot RESYNC(5): one frame: Released { frames: [], deliver: None, notices:... |
| `m3-send-cap` | fail | `cap.rs:125:5` assertion `left == right` failed: G8: the boot RESYNC at load: Released { frames: [], deliver: None, notice... |
| `m3-capped-flag-on-every-resync-while-capped` | fail | `cap.rs:125:5` assertion `left == right` failed: G8: the boot RESYNC at load: Released { frames: [], deliver: None, notice... |
| `m3-capped-retransmits-latest-byte-identical` | fail | `cap.rs:125:5` assertion `left == right` failed: G8: the boot RESYNC at load: Released { frames: [], deliver: None, notice... |
| `m3-kept-entry-reopens-and-changes-nothing` | fail | `session.rs:86:5` assertion `left == right` failed: reply: one frame: Released { frames: [], deliver: None, notices: [] } |
| `m3-on-receipt-jump-and-skipped` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-older-resync-finds-no-tag` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-reply-fresh-or-retransmit` | fail | `session.rs:86:5` assertion `left == right` failed: first reply: one frame: Released { frames: [], deliver: None, notices: [] } |
| `m3-reply-after-message-frame-is-fresh` | fail | `session.rs:86:5` assertion `left == right` failed: capped R's load: one frame: Released { frames: [], deliver: None, notices... |
| `m3-reply-fresh-when-flag-state-changed` | fail | `session.rs:86:5` assertion `left == right` failed: unflagged F: one frame: Released { frames: [], deliver: None, notices: [] } |
| `m3-resync-seal-commits-lease-announced-and-frame` | fail | `session.rs:86:5` assertion `left == right` failed: boot RESYNC: one frame: Released { frames: [], deliver: None, notices: [] } |
| `m3-identical-retransmission-is-same-bytes` | fail | `session.rs:86:5` assertion `left == right` failed: capped R's load: one frame: Released { frames: [], deliver: None, notices... |
| `m3-boot-resync-sealed-at-load` | fail | `boot.rs:53:5` assertion `left == right` failed: load releases the boot RESYNC alone: Released { frames: [], deliver: None... |
| `m3-boot-resync-only-for-a-chain-sealed-in-before-boot` | fail | `boot.rs:111:5` assertion `left == right` failed: I: the hello: [Message { ty: Data, j: 0, i: 0 }] |
| `m3-capped-boot-seals-nothing` | fail | `boot.rs:145:9` assertion `left == right` failed: boot 0: one RESYNC |
| `m3-deferred-boot-resync-sealed-on-release` | not-implemented | `support.rs:598:23` rule (e): NotImplemented |
| `m3-resync-state-stored-and-restored` | fail | `cap.rs:102:5` assertion `left == right` failed: G7 item 1, G8: one fresh RESYNC at the capped boot: Released { frames: []... |
| `m3-kept-block-stored-as-number` | fail | `session.rs:1162:5` assertion `left == right` failed: k = 77 |
| `m3-dropped-resync-consumes-its-entry` | fail | `session.rs:54:19` assertion `left == right` failed: M-05: DATA under a resync entry |
| `m3-capped-send-refused-without-state-change` | fail | `cap.rs:102:5` assertion `left == right` failed: G7 item 1, G8: one fresh RESYNC at the capped boot: Released { frames: []... |
| `m3-core-holds-no-message-queue` | fail | `cap.rs:102:5` assertion `left == right` failed: G7 item 1, G8: one fresh RESYNC at the capped boot: Released { frames: []... |
| `m3-release-is-reported-to-caller` | fail | `cap.rs:102:5` assertion `left == right` failed: G7 item 1, G8: one fresh RESYNC at the capped boot: Released { frames: []... |
| `m3-capped-state-reported-at-boot` | fail | `boot.rs:470:5` assertion `left == right` failed |
| `m3-resync-released-only-after-commit` | fail | `session.rs:874:5` boot RESYNC: the seal commits |
| `m3-failed-emission-commit-still-delivers-body` | fail | `session.rs:86:5` assertion `left == right` failed: rule (c): one frame: Released { frames: [], deliver: Some(Body(4 bytes)),... |
| `m3-resync-seal-and-open-audited` | fail | `session.rs:1064:5` assertion `left == right` failed: Opened, resync, not kept |
| `m3-rule-c-survives-reboot` | fail | `boot.rs:397:9` assertion `left == right` failed: rule (c) RESYNC in the reference run: Released { frames: [], deliver: Non... |
| `m3-junk-resync-frame-derives-nothing` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-cap-liveness-exhaustive-small` | not-implemented | `support.rs:598:23` ResyncParams::scaled: NotImplemented |
| `m3-cap-liveness-trace-replay` | fail | `liveness.rs:526:13` assertion `left == right` failed: control trace 0 (near cap false), move 0 Send(0): party 0's frames agains... |
| `m3-both-capped-many-boots-then-contact-recovers` | fail | `property.rs:105:9` assertion `left == right` failed: party 0: one RESYNC at the capped boot |
| `m3-one-way-link-spends-at-most-rule-c-and-f` | fail | `property.rs:201:5` assertion `left == right` failed: X's rule (e) RESYNC at load |
| `m3-resync-entry-single-use` | not-implemented | `property.rs:36:43` run 0: NotImplemented |
| `m3-claim-1-assertion` | not-implemented | `property.rs:36:43` loss model 0, seed 0: NotImplemented |
| `m3-power-loss-at-every-mutation` | not-implemented | `property.rs:680:47` power loss None: poll NotImplemented |

The heap-scan target: `cargo test --manifest-path conformance/Cargo.toml --test m2_heap_scan` gives 3 passed (`m2_no_message_key_in_a_freed_heap_block`, `f0_staged_path_leaves_no_secret`, `m3_refused_body_leaves_no_marker`). The two adjusted M2 tests (`v08_message_and_resync_candidates_share_four_trials`, and `rule_b.rs` with all six tests) pass on the baseline. They must still pass after M3 (Stage D check 9, N21).
