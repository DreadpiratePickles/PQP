# M3 (resync, §7.6, rulings Part 3): oracle progress

Plan: `docs/superpowers/plans/2026-11-21-cairn-phase1-rebuild.md` (1.5, 1.6.1, 1.6.4, 1.7, 1.9, Section 2 A and B, 4.2, Q-17, Q-18).
Branch `oracle/m3-m4a`, cut from `origin/f0/build` at `edc4d7d22b36ce319799c3dd980e7945d4ad2e93` (F0 Stage D on `ORACLE_f0` = `e58c717`); that commit is the checklist baseline.
Specification read: `docs/spec/cairn-wire-v0.3.md`, SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894` (§7.5, §7.6: lines 560, 567, 589, 595 to 606, 679). Rulings: `stages/00_design/output/revision7_rulings.md`, SHA-256 `a4b765d9a6d1ea9d2c344a19e83487076411b9a7b25b4303ccda1c5257740759` (Part 3, G1 to G14, R7-01 to R7-08, R7-24, R7-29 to R7-31, R7-36, R7-37).
Started from the unverified draft `origin/wip/m3-oracle-draft` (`a0b047a`), reviewed unit by unit against the rulings and the F0 API, then completed and checked here. No `tests/vectors/` file, frozen spec, `conformance/src/` or `crates/*/src` file is edited. Outside the M3 paths, this oracle changes two files: it appends one test to `conformance/tests/m2_heap_scan.rs` (Q-18) and adjusts two M2 tests to ruling G6.1 under the owner's grant of 2026-11-22: `v08` in `crates/cairn-core/tests/review_m2_fix.rs` and `a_reopened_kept_resync_is_not_heard` in `crates/cairn-core/tests/rule_b.rs`. All three are listed below.

## Stage A: what was written

- 71 units: the 69 of 4.2, `m3-rule-b-at-every-block-start` (below) and `m3-extreme-values-never-panic` (Stage C fix 1). `conformance/tests/m3.rs` holds one-line wrappers; the bodies are in `conformance/tests/m3/{sender,receiver,limiter,session,boot,cap,liveness,property}.rs`, the reference model in `m3/model.rs` and the fixtures in `m3/support.rs`.
- Pure-machine units (`sender.rs`, `receiver.rs`, the limiter units of `limiter.rs`, the harness of `liveness.rs`) call `cairn_core::resync::{gate, is_capped, fresh_block, decide, sealed, message_sealed, on_peer_ack, chain_replaced, on_resync, on_resync_entry_dropped, on_message_frame}`, `WindowTags` and `ReplyLimiter` directly, with `ResyncParams::spec()` (or `ResyncParams::scaled` in the liveness search). Every machine unit first checks `ResyncParams::spec()` against the specification through `support::p()`.
- Session-level units use two `Session`s from the legacy `establish` (epoch 0, no ratchet; F0 open point 8 keeps `send_message` on `establish_full` sessions `NotImplemented` until M4), through the new API (`send_message`, `on_frame`, `poll`, `load`, `encode_state`, `view`, `tags`) and `codec::{decode_state, encode_state}`. Far positions (capped senders, a receiver at b = 239) are reached by editing the state through the codec (`Side::edit_stored`: `decode_state`, edit, `encode_state`, `Store::commit_session`), then a power loss, `Store::boot` and `Session::load`. They are never reached by thousands of sends.
- Constants are never typed in. Every number is read from the frozen text in `m3/support.rs`, by unique anchors: "each block key gives 32", "A + 240", "A + 255", "b + 256", "advanced 64", "j >= A + 2", "j < 2^19", "at most one reply per 60 seconds", and the grant list "at 0, 60, 180, 420, 900 and 1,860 seconds". Others come through `cairn_conformance::spec` (`frame_total`, `frame_fields`, `labels`, `failure_ids`, the "Frame types" table). One hour is 3,600 s by definition. The scaled constants of R7-02 in `liveness.rs` carry a comment naming the ruling.
- Keys and entries are derived by the test from §7.2, line 595 and §9.1 with the §3 labels; `resync_entry` itself is not used to build expected values.
- `rules.tsv` has the 70 rule units; the table unit `m3-s13-m-07` comes from the generator. `checklist.json` has 71 units and was generated with `python3.11 scripts/gen_checklist.py m3 --baseline edc4d7d22b36ce319799c3dd980e7945d4ad2e93 --rules stages/02_build/loop/m3/rules.tsv`. M3 is in the generator's `FAILURE_SELECT`, so no script change was needed.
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

1. The unit count is 71, not 69: `m3-rule-b-at-every-block-start` is added (above), and so is `m3-extreme-values-never-panic` (Stage C fix 1).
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
10. **Liveness bound (R7-02 "Bound"): a deviation from R7-02's literal bound, by the controller's ruling of 2026-11-23** (decisions.md, Stage C entry, item 2). The ruling allows a split into an exhaustive search to block 2 x cap and seeded random walks to 5 x cap. `m3-cap-liveness-exhaustive-small` searches the following at both headroom tops (cap + 2 and cap + 3), with a 3,000,000-state budget that fails loudly:
    - Exhaustive part: every move sequence of at most 8 moves, with no sending block above 2 x cap, from each of 11 start states (`prefixes`). These are the fresh pair; states on the way to and inside a capped period; states just after a release (the capped party's RESYNC and the peer's reply delivered); and states inside a second capped period. Each is reached by legal moves, with every message frame lost except the last two of each party.
    - Random part: 600 seeded walks of up to 400 moves to 5 x cap, with partition and boot phases.
    - Coverage floors, at about half of what the reference model reaches. Exhaustive part: at least 490,000 distinct states (979,963 measured at both tops). Walks: at least 23,000 distinct states (47,926 and 47,237), and at least 300 walks each that cap a party, release it, enter a second capped period, reboot it while capped, and pass block 2 x cap (measured 592 to 600 of 600).
    - The run prints every figure. The test runs at `opt-level = 2` (`conformance/Cargo.toml`, N25). On this machine the reference model takes about 21 s per headroom top, and the reference model and the three controls together about 72 s; with the implementation part, the whole unit is expected to take about 2 minutes.

    A full fixpoint search to 2 x cap needs a bounded-network abstraction. That is an owner question (Parked).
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

- **`SessionView::capped` doc. Done** by the controller's ruling of 2026-11-23 (Stage C entry, item 4): the doc in `session/state.rs` now states G2, with the at-load form. It is covered by the F0 re-hash.
- **No public read of the G1 RAM fields.** A `Session` exposes neither the G1 RAM fields (boot due, heard, the rule (g) block and owed counts, the owed reply, the limiter's reference reading) nor `WindowTags::expands`. This limits three units:
  - `m3-capped-send-refused-without-state-change` checks these fields only through behaviour.
  - `m3-resync-state-stored-and-restored` cannot observe that "heard" and the rule (g) block restart at boot.
  - `m3-junk-resync-frame-derives-nothing` reads the window cost only at machine level.

  A conformance hook behind `test-hooks` (for example `Session::test_resync_ram()`) would close all three.
- **`RuleSet` bit order.** A one-line doc on `RuleSet` in `resync.rs` would make decisions.md item 3 explicit.

## Parked for the owner

- **A bounded-network abstraction for the liveness search** (Stage C fix 5). R7-02's literal bound, every move sequence to block 2 x cap, is out of reach for the explicit-state search, because the network of frames in flight is unbounded. A full fixpoint search would need an abstraction that bounds the frames kept in flight (for example, only the latest RESYNC of each party and the last two message frames, with a proof that older frames cannot change acceptance). Until the owner rules on it, the controller's deviation (Deviations, item 10) stands.

- `m3-release-is-reported-to-caller` case (vii), "a frame that halts: no `CapReleased`". No frame halts an `establish` session in M3, which has no ratchet and no Braid, and `test_halt_now` is not a frame. Proposed home: an M4b unit (a frame that halts through R-0x) or an M5 unit (B-0x), with the same assertion.

## Existing tests that M3 behaviour retires or adjusts

The owner's standing grant of 2026-11-22 applies. No change weakens a safety assertion: no counter, entry or key reuse; nothing delivered twice; commit before release; R9 deliver-nothing. The rulings cited are the 2026-11-23 M3 items in `decisions.md`.

**A. Adjusted on this branch.** Both pass on the baseline and must pass after M3.

| Test | Replacement unit | Reason |
|---|---|---|
| `crates/cairn-core/tests/review_m2_fix.rs::v08_message_and_resync_candidates_share_four_trials` | `m3-rule-b-not-at-block-zero`, `m3-never-announces-block-zero` (the rule); the test itself is kept | The original took RESYNC(1) from a fresh I's `take_resync` as rule (b) at block 0, which G6.1 forbids. I now fills block 0 first, so rule (b) owes RESYNC(1) at block 1. The assertions are unchanged (item 8). |
| `crates/cairn-core/tests/rule_b.rs::a_reopened_kept_resync_is_not_heard` | as above | The same G6.1 conflict for a fresh R, which has no hello. R now fills block 0 first. The assertions are unchanged (item 8). |

**B. F0 conformance units that M3 behaviour breaks. Adjusted on this branch** (Stage C, controller's ruling of 2026-11-23, item 5), with `ORACLE_f0` re-hashed. The reason for each unit, and what was changed, are in `stages/02_build/loop/f0/progress.md` ("Second oracle correction and re-freeze"). Each adjusted unit passes on the baseline and is written to hold under M3.

These are F0 oracle files, hashed under `ORACLE_f0` (`stages/02_build/loop/f0/oracle_files.txt`). Two M3 behaviours cause every break:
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

## Stage C fixes (review of `d505c6b`: FREEZE AFTER FIXES, 2026-11-23)

The review confirmed four rulings: Q-17 (item 10), the hello at `poll` (item 5), `load` at `send_lease` (item 1) and M4a item 11. The controller's rulings are in `decisions.md`, in the entry "Stage C review of the M3 and M4a oracles (controller, owner-delegated, reversible)".

Blocking fixes:
1. **New unit `m3-extreme-values-never-panic`** (`session.rs`; dependency `m3-s13-m-07`).
   - It calls every `resync::*` function with extreme inputs: `ack_block` = u32::MAX, A near u32::MAX, b = 2^19, block and lease at and past the limit, and epoch u32::MAX. Each call must return without a panic.
   - `fresh_block` and `decide` never give a block of 0 or of 2^19 or more.
   - `is_capped` must equal `n >= A + cap` computed in u64. A wrapping `n >= A.wrapping_add(cap)` fails, at A = u32::MAX - 100 and n = 200.
   - `on_peer_ack` never raises A from a report at or past 2^19.
   - `on_resync` returns M-07 for any `ack_block` of 2^19 or more, and accepts 2^19 - 1.
   - At session level, an authenticated RESYNC with `ack_block` u32::MAX or 2^19 (flagged and not) is `Reject(M07)`. The entry is consumed (r = its block) and nothing else changes; A stays 0; a second copy is M-03 with no trial; the session still sends.
   - Ruling: decisions.md Stage C entry, item 1.
2. **The RAM clause of `m3-capped-send-refused-without-state-change`** (`cap.rs`, run 3). The run boots a capped session that already has a capped announcement, so the boot RESYNC stays due in RAM (G8). It refuses three sends, each with everything observable unchanged. Then Y opens F and replies, and X is released. RESYNC(`send_lease`) must go out before X's first message, and that message must be entry (`send_lease`, 0). A refused send that cleared "boot RESYNC due" fails here.
3. **`every_mutation` covers the `poll` paths** (`m3-resync-released-only-after-commit`), with `fail_at` on every mutation and the property "commit fails, nothing released; after a reboot the store holds one of the two states". There are three new cases:
   - Rule (e) at `poll`, after block A + cap - 1 is filled.
   - The hello at `poll` on a fresh I.
   - The deferred boot RESYNC. The release call itself (X opens Y's reply) is run under `fail_at`. If that call does not seal the boot RESYNC, the next `poll`, which must seal it, is run under `fail_at` too.
4. **An uncapped `poll` with nothing owed seals nothing.**
   - Machine: `decide(Poll, NONE)` is `Nothing` for 14 states that are not capped, in `m3-capped-fresh-only-c-e-f-with-news`. They cover no announcement, F current with m = 0, m = 1, and A + cap - 1.
   - Session: in `m3-rule-d-hello`, 100 polls after the hello release nothing and write nothing (`encode_state`, records and mutation count unchanged), and a fresh R's `poll` writes nothing.
5. **Liveness** (Deviations, item 10). The changes:
   - Depth 8.
   - Four new start states: two just after a release, and two inside a second capped period.
   - 600 walks, with coverage floors.
   - `opt-level = 2` in `conformance/Cargo.toml`.
   - The bounded-network abstraction is parked for the owner.

Non-blocking fixes:
- `m3-junk-resync-frame-derives-nothing` asserts `w.len() == window` (256 tags at b = r = 0, no kept entry).
- The `SessionView::capped` doc (Needs an F0 change).
- The ten F0 adjustments (Existing tests, B), with `ORACLE_f0` re-hashed.
- The M4b tracking list, in `stages/02_build/loop/m4a/progress.md`.

## Stage B results (2026-11-23, rerun after the Stage C fixes)

`cargo test --manifest-path conformance/Cargo.toml --locked --test m3` on the baseline plus this oracle, at `opt-level = 2`: 1 passed, 70 failed, 0 ignored. Wall time 74.0 s (217.6 s before, in the debug profile at depth 7). The slowest unit is `m3-cap-liveness-exhaustive-small`: its reference-model and control part takes about 72 s, and it then stops at `ResyncParams::scaled` (N25 budget: 20 minutes). `-- --list` prints 71 tests, equal to the checklist. The build has no warnings, and `cargo fmt --check` is clean.

Totals: pass 1, not-implemented 5, fail 65, missing 0. (`not-implemented` means the output names `NotImplemented`, as `make conformance-list` counts it.)
- The one `pass` is `m3-limiter-schedule`, which F0 legitimately satisfies (see "Changes from the draft").
- Every `fail` fails for the right reason: the skeleton's behaviour is missing, not the test. Most of the machine units stop at `support::p()` (the placeholder `ResyncParams::spec()` is all zeros). The session units stop at the first frame M3 must release: the boot RESYNC at `load` (G8), the hello (rule (d)), rule (b) at a block start, or a reply (rule (f)). Others stop where F0's legacy window or limiter differs from the M3 ruling: R7-24, R7-29, G12, and M-05 under a resync entry.
- The first failure line of each unit is below. A message ending in `...` is cut.

| Unit | Stage B | First failure (file:line, message) |
|---|---|---|
| `m3-s13-m-07` | fail | `session.rs:226:9` assertion `left == right` failed: epoch not live: consumed and nothing else |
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
| `m3-on-receipt-raises-a-only-for-current-epoch` | fail | `sender.rs:712:9` assertion `left == right` failed: Report { ack_epoch: 0, ack_block: 9 } at sending epoch 0 |
| `m3-rule-b-at-every-block-start` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-entry-derivation` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-window-bounds` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-window-stops-at-last-block` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-receiver-after-two-resyncs` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-resync-plaintext-must-match-entry` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-jump-walk-bound` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-late-frame-does-not-drop-kept-entry` | fail | `receiver.rs:295:5` assertion `left == right` failed: the rule (f) reply |
| `m3-kept-entry-dropped-by-frame-at-or-after-its-block` | fail | `receiver.rs:316:9` assertion `left == right` failed: frame from block 240 >= k |
| `m3-limiter-schedule` | pass |  |
| `m3-timer-anomalies` | fail | `limiter.rs:134:5` at most one current interval after it |
| `m3-timer-two-backward-steps` | fail | `limiter.rs:178:5` measured from the reference set by the first step |
| `m3-limiter-resets-on-other-frame` | fail | `limiter.rs:215:5` assertion `left == right` failed: a fresh flagged RESYNC is answered at once |
| `m3-limiter-ram-only` | fail | `limiter.rs:284:5` assertion `left == right` failed: granted at 10 s and 70 s |
| `m3-rule-a-boot` | fail | `session.rs:92:5` assertion `left == right` failed: load: one frame: Released { frames: [], deliver: None, notices: [] } |
| `m3-rule-b-quiet-block` | fail | `session.rs:264:9` assertion `left == right` failed: block 1: RESYNC then message |
| `m3-rule-c-report-stale` | fail | `session.rs:92:5` assertion `left == right` failed: R's boot RESYNC: one frame: Released { frames: [], deliver: None, notices: [ ... |
| `m3-rule-d-hello` | fail | `session.rs:332:5` assertion `left == right` failed: RESYNC then message |
| `m3-rule-e-capped` | fail | `session.rs:92:5` assertion `left == right` failed: boot RESYNC(239): one frame: Released { frames: [], deliver: None, notices: ... |
| `m3-rule-f-reply` | fail | `session.rs:92:5` assertion `left == right` failed: reply to the first: one frame: Released { frames: [], deliver: None, notices ... |
| `m3-rule-g-peer-behind` | fail | `session.rs:444:9` assertion `left == right` failed: block 1: rule (b) |
| `m3-rule-g-at-announced-block-retransmits` | fail | `session.rs:92:5` assertion `left == right` failed: boot RESYNC(5): one frame: Released { frames: [], deliver: None, notices: [] ... |
| `m3-rule-g-retransmits-once-per-peer-resync` | fail | `session.rs:92:5` assertion `left == right` failed: boot RESYNC(5): one frame: Released { frames: [], deliver: None, notices: [] ... |
| `m3-send-cap` | fail | `cap.rs:125:5` assertion `left == right` failed: G8: the boot RESYNC at load: Released { frames: [], deliver: None, notices: ... |
| `m3-capped-flag-on-every-resync-while-capped` | fail | `cap.rs:125:5` assertion `left == right` failed: G8: the boot RESYNC at load: Released { frames: [], deliver: None, notices: ... |
| `m3-capped-retransmits-latest-byte-identical` | fail | `cap.rs:125:5` assertion `left == right` failed: G8: the boot RESYNC at load: Released { frames: [], deliver: None, notices: ... |
| `m3-kept-entry-reopens-and-changes-nothing` | fail | `session.rs:92:5` assertion `left == right` failed: reply: one frame: Released { frames: [], deliver: None, notices: [] } |
| `m3-on-receipt-jump-and-skipped` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-older-resync-finds-no-tag` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-reply-fresh-or-retransmit` | fail | `session.rs:92:5` assertion `left == right` failed: first reply: one frame: Released { frames: [], deliver: None, notices: [] } |
| `m3-reply-after-message-frame-is-fresh` | fail | `session.rs:92:5` assertion `left == right` failed: capped R's load: one frame: Released { frames: [], deliver: None, notices: [ ... |
| `m3-reply-fresh-when-flag-state-changed` | fail | `session.rs:92:5` assertion `left == right` failed: unflagged F: one frame: Released { frames: [], deliver: None, notices: [] } |
| `m3-resync-seal-commits-lease-announced-and-frame` | fail | `session.rs:92:5` assertion `left == right` failed: boot RESYNC: one frame: Released { frames: [], deliver: None, notices: [] } |
| `m3-identical-retransmission-is-same-bytes` | fail | `session.rs:92:5` assertion `left == right` failed: capped R's load: one frame: Released { frames: [], deliver: None, notices: [ ... |
| `m3-boot-resync-sealed-at-load` | fail | `boot.rs:53:5` assertion `left == right` failed: load releases the boot RESYNC alone: Released { frames: [], deliver: None, n ... |
| `m3-boot-resync-only-for-a-chain-sealed-in-before-boot` | fail | `boot.rs:111:5` assertion `left == right` failed: I: the hello: [Message { ty: Data, j: 0, i: 0 }] |
| `m3-capped-boot-seals-nothing` | fail | `boot.rs:145:9` assertion `left == right` failed: boot 0: one RESYNC |
| `m3-deferred-boot-resync-sealed-on-release` | not-implemented | `support.rs:598:23` rule (e): NotImplemented |
| `m3-resync-state-stored-and-restored` | fail | `cap.rs:102:5` assertion `left == right` failed: G7 item 1, G8: one fresh RESYNC at the capped boot: Released { frames: [], d ... |
| `m3-kept-block-stored-as-number` | fail | `session.rs:1250:5` assertion `left == right` failed: k = 77 |
| `m3-dropped-resync-consumes-its-entry` | fail | `session.rs:60:19` assertion `left == right` failed: M-05: DATA under a resync entry |
| `m3-capped-send-refused-without-state-change` | fail | `cap.rs:102:5` assertion `left == right` failed: G7 item 1, G8: one fresh RESYNC at the capped boot: Released { frames: [], d ... |
| `m3-core-holds-no-message-queue` | fail | `cap.rs:102:5` assertion `left == right` failed: G7 item 1, G8: one fresh RESYNC at the capped boot: Released { frames: [], d ... |
| `m3-release-is-reported-to-caller` | fail | `cap.rs:102:5` assertion `left == right` failed: G7 item 1, G8: one fresh RESYNC at the capped boot: Released { frames: [], d ... |
| `m3-capped-state-reported-at-boot` | fail | `boot.rs:470:5` assertion `left == right` failed |
| `m3-resync-released-only-after-commit` | fail | `session.rs:890:5` boot RESYNC: the seal commits |
| `m3-failed-emission-commit-still-delivers-body` | fail | `session.rs:92:5` assertion `left == right` failed: rule (c): one frame: Released { frames: [], deliver: Some(Body(4 bytes)), no ... |
| `m3-resync-seal-and-open-audited` | fail | `session.rs:1147:5` assertion `left == right` failed: Opened, resync, not kept |
| `m3-rule-c-survives-reboot` | fail | `boot.rs:397:9` assertion `left == right` failed: rule (c) RESYNC in the reference run: Released { frames: [], deliver: None, ... |
| `m3-junk-resync-frame-derives-nothing` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |
| `m3-cap-liveness-exhaustive-small` | not-implemented | `support.rs:598:23` ResyncParams::scaled: NotImplemented |
| `m3-cap-liveness-trace-replay` | fail | `liveness.rs:668:13` assertion `left == right` failed: control trace 0 (near cap false), move 0 Send(0): party 0's frames against t ... |
| `m3-both-capped-many-boots-then-contact-recovers` | fail | `property.rs:105:9` assertion `left == right` failed: party 0: one RESYNC at the capped boot |
| `m3-one-way-link-spends-at-most-rule-c-and-f` | fail | `property.rs:201:5` assertion `left == right` failed: X's rule (e) RESYNC at load |
| `m3-resync-entry-single-use` | not-implemented | `property.rs:36:43` review sequence: NotImplemented |
| `m3-claim-1-assertion` | not-implemented | `property.rs:36:43` loss model 0, seed 0: NotImplemented |
| `m3-power-loss-at-every-mutation` | not-implemented | `property.rs:802:47` power loss None: poll NotImplemented |
| `m3-extreme-values-never-panic` | fail | `support.rs:110:5` assertion `left == right` failed: ResyncParams::spec() equals lines 53, 560, 602 to 604 |

The heap-scan target: `cargo test --manifest-path conformance/Cargo.toml --test m2_heap_scan` gives 3 passed (`m2_no_message_key_in_a_freed_heap_block`, `f0_staged_path_leaves_no_secret`, `m3_refused_body_leaves_no_marker`). The two adjusted M2 tests (`v08_message_and_resync_candidates_share_four_trials`, and `rule_b.rs` with all six tests) pass on the baseline. They must still pass after M3 (Stage D check 9, N21).

## Freeze

**`ORACLE_m3` = `730e306`** (`730e3062d148718c396363d2c428289d324ca8a8`, "oracle(f0, m3, m4a): frozen after review", 2026-11-23, on `oracle/m3-m4a`), after the Stage C review (FREEZE AFTER FIXES) and its fixes in `4d69432`. `oracle.sha256` holds the 12 paths of `oracle_files.txt`. `shasum -a 256 -c stages/02_build/loop/m3/oracle.sha256` must pass at every later tip. The same commit re-froze F0 (`ORACLE_f0` = `730e306`, `stages/02_build/loop/f0/progress.md`); M3 Stage D starts from it.

**Re-freeze after merging `main`** (PR #28, `72d08c2`, which carries F0's `ORACLE_f0` = `7bd81dc`). **`ORACLE_m3` = `9f05b87`** ("oracle(f0, m3, m4a): re-frozen after merging main"), superseding `730e306`. `conformance/tests/m3/property.rs` changed: `m3-resync-entry-single-use` now also checks every committed `Sealed` event (entry digest to frame digest) of both parties, including `load`'s. It first runs the reboot sequence of F0's new `f0-resync-entry-never-seals-two-plaintexts` through M3's API, so that unit's no-reuse property carries into M3 over M3's resync paths (the RESYNC at `poll`, at `load`, at block starts, at receipts, and capped). `oracle.sha256` holds the 12 paths of `oracle_files.txt` and checks clean. `ORACLE_f0` moves to the same commit; the reconciliation is in `stages/02_build/loop/f0/progress.md`.

## M3 erratum (2026-11-23, found by the Stage C review of `oracle/m4b`)

**Defect.** `exhaustive` in `conformance/tests/m3/liveness.rs` shared one seen-set across all start states and inserted a state reached at the depth limit without expanding it. A later start that reached such a state in fewer moves skipped it, and so everything below it. So the documented bound, "every sequence of at most 8 moves from each start", did not hold. The unit's safety and liveness checks themselves were not wrong. The search covered less than it claimed.

**Fix** (controller's ruling, owner-delegated, reversible). `seen` now maps each state to the fewest moves from a start at which it was expanded. A state reached again in fewer moves, from a later start, is expanded again. The checks at a state still run once, the first time it is seen. No assertion changed.

**Effect, measured on the baseline:**
- The reference model now reaches 1,225,684 distinct states at both headrooms, up from 979,963. That rise is the coverage the old search was missing.
- The floor rises to 612,000, about half, by the same rule as before.
- The reference model still passes, and all three controls still fail: BootInHeadroom with a reply storm in 22 and 24 moves, FrozenReply in 8, KeptDroppedByAnyFrame in 7.
- The unit's reference-model and control part takes about 28 s per headroom; the unit ran in 89 s and peaked at 2.5 GB resident.
- It is still red at `ResyncParams::scaled`, the right reason, and the other 70 M3 units are unaffected.

**Freeze.** `oracle.sha256` is re-hashed: only `liveness.rs` changed. `ORACLE_m3` moves to the erratum commit on `oracle/m3-erratum`, recorded below. The M3 implementer on `m3/build` merges it.

**Erratum re-freeze: `ORACLE_m3` = `0ed9ef9`** (`0ed9ef979ef6502b14430487dffba09956b0c4f9`, "oracle(m3): erratum, liveness search covers depth 8 from every start", on `oracle/m3-erratum`). It supersedes `9f05b87`. `shasum -a 256 -c stages/02_build/loop/m3/oracle.sha256` passes. `ORACLE_f0` and `ORACLE_m4a` are unchanged at `9f05b87`.

## M3 erratum, part 2: five adjudicated corrections (2026-11-23)

The Stage C reviewer of `oracle/m4b` ruled on these against the frozen specification (`24c5da1c…`); controller's rulings, owner-delegated and reversible. Four units were wrong, and the reference model was wrong in one place. No safety assertion is weakened: each change makes an expectation match the specification.

1. **`m3-rule-f-reply`** (`session.rs`).
   - **Why:** line 605 moves b only if j' > b + 1, "otherwise change no position". Rulings Part 3, line 377, says "a test must not assert b = 241 for both orders". After RESYNC(240), the unit's flagged RESYNC(241) left the report at 240, so the reply was not fresh.
   - **Fix:** the second flagged RESYNC is now `fields(c + 2, 0, true)`, expecting `(c + 2, false)`. The unflagged one is now `fields(c + 3, …)`.
2. **`m3-one-way-link-spends-at-most-rule-c-and-f`** (`property.rs`).
   - **Why:** the same reason. Y's RESYNC(240) is j' = b + 1 at X, where b = 239, so X's report stays 239.
   - **Fix:** the expected rule (f) RESYNC is `(cap + 2, cap - 1, true)`. The headroom, `A + 255` and `delivered == sent` checks are untouched.
3. **`m3-window-bounds`, session part** (`receiver.rs`).
   - **Why:** G1 makes L = 0 when no F is stored, so under G10 rule (c) fires at b = 256.
   - **Fix:** `res.frames.is_empty()` is replaced by `res.deliver.is_none()` and one RESYNC of R. That RESYNC must be at block 1, report (0, 256) and be unflagged. It is checked inline with `as_resync`, because `session.rs`'s `only_resync` is private to that module.
4. **`m3-power-loss-at-every-mutation`, the unfaulted setup only** (`property.rs`).
   - **Why:** the same G1/G10 reason. Delivering Y's reply to X's boot frames moved X's position before the script began.
   - **Fix:** each of X's boot frames is now delivered to Y (party 0), Y's released frames go to `c.note(0, …)`, and none is delivered to X. The property's assertions are unchanged. In step 3, Y's rule (f) reply now reports 239.
5. **`m3-rule-g-peer-behind`: the unit is right, the reference model was wrong** (`model.rs`).
   - **Why:** line 602 rule (g) says send at the next block start, at most once per block. G6 item 1 leaves (g) out of what a seal satisfies, and G1's RAM field is "the block for which rule (g) has already acted". `World::seal` set `g_block = Some(block)` on every seal.
   - **Fix:** that assignment is dropped. `emit` sets `g_block = Some(q.p)` whenever rule (g) is owed, whether served or not. M4b's `liveness.rs` copied the same line and gets the same fix on `oracle/m4b`.

**Re-run on the baseline:** `--test m3 --no-fail-fast` took 107 s. Status is unchanged: 1 passed (`m3-limiter-schedule`) and 70 failed, each for the right reason. Of the touched units:
- `m3-rule-f-reply`, `m3-one-way-link…` and `m3-window-bounds` stop at the first M3 behaviour (no reply, no rule (e) at `load`, `ResyncParams::spec()`).
- `m3-power-loss…` stops at `poll` with `NotImplemented`.
- `m3-rule-g-peer-behind` stops at rule (b).
- `m3-cap-liveness-trace-replay` stops at control trace 0, move 0.

**The liveness search, with both fixes:**
- The reference model reaches 1,593,477 distinct states at both headrooms, in 34 s each, and passes. The floor is raised to 796,000, about half.
- The three controls still fail, with the same shortest traces: BootInHeadroom in 22 and 24 moves, FrozenReply in 8, KeptDroppedByAnyFrame in 7. The trace replay therefore replays the same control traces.
- The walk floors hold.

**Erratum part 2 re-freeze: `ORACLE_m3` = `104681b`** (`104681b1a2fd206ee1620dbdad4289297aeff6ba`, "oracle(m3): erratum part 2, five adjudicated corrections", on `oracle/m3-erratum`). It supersedes `0ed9ef9`. `oracle.sha256` covers the same 12 paths and checks clean. `ORACLE_f0` and `ORACLE_m4a` are unchanged at `9f05b87`.

## M3 erratum, part 3: `m3-power-loss-at-every-mutation` under a reboot of Y (2026-11-23)

Raised by the M3 implementer (`BLOCKED.md` on `m3/build` at `b3aea0a`). The coordinator asked for the option that keeps every safety assertion and makes the liveness premise hold under any reboot of Y. This is the oracle author's fix, owner-delegated and reversible. Only the script's network and holder change. No assertion and no fault point is removed.

**Defect 1, the premise.** The script assumes that X hears nothing from Y before step 3, so X reaches its cap at A + 240. A power loss of Y breaks that:
- Y's next boot owes rule (a) (line 602, G8), released at `load` or on Y's next call.
- That RESYNC reports Y's b (237 or more) to X.
- X raises A (line 605), which moves its cap 240 blocks on, so the 200 offers of step 2 never reach it.
- The specification and the reference model (`World::reboot`) agree on this behaviour.

**Fix 1.** Until step 3 the link from Y to X is down (`Conv::y_to_x`). Every frame Y releases is still noted when released, so its entries count for the no-reuse check, and is then lost, as Y's reply in the setup already is. The run without a power loss is unchanged, because Y releases nothing before step 3 in it. A lossy link is a legal network, and every assertion still holds:
- no entry or resync entry seals two plaintexts;
- no body is delivered twice;
- at most the bodies in flight at the power loss are lost;
- commit before release (B6, R9).

**Defect 2, found once fix 1 was in.** At Y's fault points 201 to 203, the power loss hits the emission commit of Y's rule (f) reply. The receipt commit has already landed. The plan's 1.5 path table (B1; R7-23 (b); Q-16) gives `Ok(Released { deliver, frames: [], notices: [ShowError(CommitFailed)] })` with the store stopped. The script rebooted a party only on `Err`, so Y stayed stopped and X was never released.

**Fix 2.** `pump` also reboots the receiver when its armed fault fired inside a call that returned `Ok`. The frame is not offered again, since its receipt is committed. The frames `load` releases are noted and queued.

**Evidence.**
- On the baseline the unit is still red for the right reason: `poll` returns `NotImplemented` in step 3.
- Against the implementation at `origin/m3/build` (`b3aea0a`), with only this file replaced and in a detached checkout that was not committed: all 417 fault points pass (207 of Y and 210 of X; before the fix, 295 failed).
- `--test m3` passes 71 of 71.

**Erratum part 3 re-freeze: `ORACLE_m3` = `873bc15`** (`873bc158c6812c524c57618f7484c4c0c62a4d91`, "oracle(m3): erratum part 3, power-loss script under a reboot of Y", on `oracle/m3-erratum`). It supersedes `104681b`. `oracle.sha256` covers 12 paths and checks clean. `ORACLE_f0` and `ORACLE_m4a` are unchanged at `9f05b87`.

## M3 erratum, part 4: units for what the Stage E mutation runs did not kill (2026-11-24)

Written by the Stage E reviewer of PR #32 (not the implementer, not the author of the code). Each unit is derived from the specification and the recorded rulings, passes on the Stage D code at `3898b06` unchanged, and fails under the mutation named. No existing unit, assertion or file outside the list is changed. 76 units (71 before).

| Unit | Mutation it fails under | Basis |
|---|---|---|
| `m3-rule-f-reply-stale-report-is-fresh` (`sender.rs`; drafted by the earlier reviewer session, doc corrected here) | P03: G9's report comparison is `ack_block` only and `>=` | line 606, G9 |
| `m3-rule-g-acts-once-in-its-block` (`session.rs`) | P14: the per-block guard of rule (g) removed | line 602 (g), G1, decisions.md M3 Stage D item 2 |
| `m3-capped-load-leaves-retransmission-to-poll` (`boot.rs`) | P02: `load` releases F on a `Retransmit` decision | line 603, G7 item 3, plan 4.2 Interfaces, decisions.md M3 Stage D item 7. It is stricter than oracle point 6 ("at most F"), and follows the later item 7 |
| `m3-unknown-frame-does-not-rebuild-the-window` (`session.rs`) | P09: the window tags rebuilt on every frame | §7.5 "no hashing", G1, G12, plan 1.1. By time, because no public count exists; margin measured on a loaded machine: about 6 times a build under the mutation, below a quarter of one without it |
| `m3-failed-legacy-capped-resync-is-never-retransmitted` (`session.rs`) | X20: `take_resync` keeps its RAM state after a failed commit | §7.3 step 4, G3, decisions.md M3 Stage D item 6 |

Two states the reference model (`model.rs`) and the implementation treat differently, found by reading, are left as they are and recorded in `stages/03_verify/output/rebuild_m3_review.md` (M3R-6). `m3-rule-g-acts-once-in-its-block` uses a state on which both agree.

**Erratum part 4 re-freeze: `ORACLE_m3` = `289c53b`** (`289c53bb9b900e92613ef70ffbbe85b4a6bb176e`, "oracle(m3): erratum part 4, five units for Stage E mutation survivors", on `m3/build`). It supersedes `873bc15`. `oracle.sha256` covers the same 12 paths and checks clean. Unit count 76. `ORACLE_f0` and `ORACLE_m4a` are unchanged at `9f05b87`.

## M3 erratum, part 5: `aead::seal` is gone (2026-11-24)

`main` deleted `cairn_primitives::aead::seal` (pull request 37), which returned an empty vector on failure. `raw_frame` in `support.rs` was its one user in this oracle and now calls `aead::try_seal(..).unwrap()`, the same bytes on success. No assertion changes. `oracle.sha256` is re-hashed; only `support.rs` changed.

**Erratum part 5 re-freeze: `ORACLE_m3` = `2d5651e`** (`2d5651e32c0e6bf5fe81a43b3ac14c3a71697f10`, on `m3/build`, after the merge of `main`). It supersedes `289c53b`. `oracle.sha256` covers the same 12 paths. Unit count 76.

## M3 erratum, part 6: the window of ruling R7-C7 (2026-11-26)

Ruling R7-C7 (`stages/00_design/output/revision7_rulings.md`, paragraph "Oracle review (2026-11-26) and how it is applied") reads line 604 with w = max(b, r + 1). The frozen units below encoded w = max(b, r) + 1; they are adjusted, not retired, under the owner's grant of 2026-11-22, with R7-C7 as the recorded reason. Written by the C7 oracle writer (`stages/02_build/loop/c7/progress.md` lists each change). No other assertion changes; the top at 2^19 - 1, the b + 256 jump, M-03 at b + 257 and rule (c) at 256 are kept.

| File | Unit | Change |
|---|---|---|
| `model.rs` | `m3-cap-liveness-exhaustive-small`, `m3-cap-liveness-trace-replay` (the reference model) | `World::deliver` and `World::alive`: a RESYNC is fresh from w = max(b, r + 1) |
| `receiver.rs` | `m3-window-bounds` | w = max(b, r + 1); block b is no longer in the "no tag" list |
| `receiver.rs` | `m3-window-stops-at-last-block` | at b = 2^19 - 3, r = 0: three tags (b held), top still 2^19 - 1 |
| `receiver.rs` | `m3-jump-walk-bound` | the build bound is window + 2 (257 fresh tags and k), and exactly that at b 5, r 0, k 3 |
| `session.rs` | `m3-reply-after-message-frame-is-fresh` | the line asserting M-03 for the overtaken first reply is removed; the G9 fresh second reply and the release are kept |

On the code at `9a05615` (old window): 71 pass, 5 fail (`m3-cap-liveness-exhaustive-small`, `m3-cap-liveness-trace-replay`, `m3-jump-walk-bound`, `m3-window-bounds`, `m3-window-stops-at-last-block`). With the C7 prototype (receiver window and the rule (g) gate, not committed): 76 of 76 pass. `m3-reply-after-message-frame-is-fresh` passes on both: only a window-dependent line was removed.

**Erratum part 6 re-freeze: `ORACLE_m3` = `31d0197`** (`31d0197bc2a26e313604dad0dda7541874fb47ef`, "oracle(c7): oracle review applied (C7O-1 to C7O-7, C7O-9); M3 units adjusted for R7-C7", on `pqp/oracle-c7-r2`). Reason: R7-C7. It supersedes `2d5651e`. `oracle.sha256` covers the same 12 paths and checks clean. Unit count 76.

## Stage D (2026-11-23): done, 71 of 71

Branch `m3/build`, cut from `origin/oracle/m3-m4a` at `3ce8599`, with M4a's `6572b84` fast-forwarded in. It has `oracle/m3-erratum` merged, parts 1 to 3 (`ORACLE_m3` = `873bc15`). Changed paths (plan 5.2):
- `resync/sender.rs` and `resync/receiver.rs`: the pure machine, checked against the reference model function by function, with exact `u64` arithmetic;
- `session.rs`;
- `session/{receive,send,compose}.rs`, and the new `session/sync.rs` (machine glue and the G3 seal) and `session/window.rs` (frames under a resync entry);
- `resync/legacy.rs` is deleted.

No oracle, vector or spec file is edited. One M2 test is adjusted (below). Rulings are in `decisions.md` ("M3 Stage D open points", items 1 to 8). Item 2 was reversed on the coordinator's adjudication: the rule (g) marker is set only when rule (g) acts.

Results on the erratum oracle:
- `make conformance MILESTONE=m3`: 71 of 71. `m3-cap-liveness-exhaustive-small` (with the corrected seen-set) and `m3-cap-liveness-trace-replay` (with the corrected model) both pass.
- `make conformance MILESTONE=f0`: 47 of 47. `make conformance MILESTONE=m4a`: 37 of 37.
- `cargo test -p cairn-core`: green.
- The five ignored tests M3 was to turn green (`e14`, `v09`, `v10`, `v11`, `an_unauthenticated_resync_type_frame_costs_no_hashing`) pass with `--ignored --exact`. Their `#[ignore]` lines are left for Stage F.
- Heap scan: 3 of 3.
- Clippy with the Stage D lint set reports nothing in `resync/` or `session/`.

**First round of blocked cases, resolved.** Five frozen units were raised in `BLOCKED.md`, and the coordinator adjudicated them against the frozen spec:
- the oracle was wrong on four: `m3-rule-f-reply`, `m3-one-way-link-spends-at-most-rule-c-and-f`, `m3-window-bounds` and `m3-power-loss-at-every-mutation`;
- the reference model was wrong on `m3-rule-g-peer-behind`.

Erratum part 2 corrects them.

**Second round, resolved.** `m3-power-loss-at-every-mutation` then failed at its first fault: a reboot of Y sealed Y's rule (a) RESYNC reporting 237, which raised X's A. Erratum part 3 takes Y's link to X down until step 3 (Y's frames are counted for the reuse check, then lost), and a failed emission commit reboots Y. Nothing is blocked. `BLOCKED.md` is removed.

**Existing test adjusted** (owner's grant of 2026-11-22; decisions.md, M3 Stage D item 8): `crates/cairn-core/tests/node.rs::a_capped_send_is_refused_and_the_node_holds_nothing`. The reason is G7 item 1: the capped boot now seals and releases the flagged RESYNC(240), so the M-10-driven `WaitingForPeer` at boot is gone. Replacement units: `m3-capped-boot-seals-nothing`, `m3-send-cap`, `m3-capped-send-refused-without-state-change`. The assertions on the refused message are unchanged.
