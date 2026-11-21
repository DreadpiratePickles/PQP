# Cairn Phase 1 rebuild: resync, classical ratchet and Braid (M3, M4, M5) on one session architecture

Status: revision 2 (2026-11-21), written by the rebuild architect (deep tier) after the independent review `stages/03_verify/output/rebuild_plan_review.md` (APPROVE WITH CHANGES) and the controller's rulings on Q-1, Q-2, Q-6, Q-7, Q-13 and Q-14, which are written in as settled. Conformance units: F0 40, M3 69, M4 89 (M4a 37, M4b 52), M5 112 (M5a 80, M5b 32); 310 in all. R7-37 as reviewed (`stages/03_verify/output/r7_37_review.md`, ADOPT WITH CHANGE) is folded in. The open points left are in Section 6; the points where this revision departs from the review's text are in Section 8.

**Revision 2.1 (2026-11-21):** C1 (1.5 item 5, 1.6.4 `SessionView.limit`, 4.3 new unit `m4-limit-level-allows-proposal-sends`, `m4-limit-holds-from-stored-position`, counts M4b 52, M4 89, total 310), C2 (1.4a item 3), C3 (1.6 "The legacy move", Section 2 Stage C, Section 8 item 6), C4 (Section 8 item 8). Adopted by the controlling session on 2026-11-21 after review (`stages/03_verify/output/rebuild_plan_review.md`) and re-review (`stages/03_verify/output/rebuild_plan_rereview.md`). Work starts when the store's rulings round is verified and merged (Q-13). Q-18: granted. One test may be appended to `conformance/tests/m2_heap_scan.rs` by F0 Stage A and one by M3 Stage A; no existing line of that file changes.

**Revision 2: what changed from the reviewed draft** (finding of the review, then where it is applied):

| Finding | Applied in |
|---|---|
| B1 body survives a failed emission commit | 1.5 path table; `f0-no-release-before-commit-receive` (receipt half); new `m3-failed-emission-commit-still-delivers-body` (emission half, Section 8 item 1) |
| B2 return contract | 1.5 `Notice`, return rule (D-15); 1.6.5 `CoreError::EpochLimit`; 1.7; F0, M3, M4 unit wording |
| B3 store branch, `Unavailable`, R7-38 | header inputs; 1.4a (new: what F0 assumes of the store); 4.0 P0; Section 4 conventions; `f0-load-out-of-service-session-is-refused-alone`; `f0-read-error-during-commit-is-failed-commit`; Q-13 settled |
| B4 F0 resync behaviour, legacy move | Section 3; 1.6; 1.8; 1.9 `reload` row; `f0-power-loss-at-every-mutation`; 5.2 row F0 A |
| B5 "consumed" | Section 4 conventions; Section 2 Stage A last paragraph |
| B6 failure after commit step 3 | 1.5 `commit_and_release` contract; `f0-ram-equals-store-after-failed-commit`, `f0-halting-commit-failure-is-ram-halt`, `f0-no-release-before-commit-receive`; 1.7 halt paragraph |
| B7 boundary scans | 1.4 D-1; `f0-store-touched-only-in-commit-and-node`, `f0-machines-are-pure` |
| B8 retirement list | 1.9 table, kept list, scan; 1.7 send step 2 (D-16); 4.0 C0; 5.2 row C0; `f0-epoch0-send-body-limit` |
| B9 `ReplyLimiter` | 1.6, 1.6.1, 1.8; M3 mutation (19) |
| N1 to N28 | 28 of 28 applied: N1 1.2 and Q-8; N2, N3 1.3; N4 1.6.4 (Section 8 item 2); N5 1.5, 1.6.2, 1.6.3, heap-scan test `f0_staged_path_leaves_no_secret` (4.1), Q-18; N6 F0 and M3 units, Section 7; N7 to N11 1.7 and units; N12, N13 F0 units, 1.6.4; N14 to N17 Section 2 and 5.2; N18 M4 split (4.3, 5.1), F0 checkpoint (Section 2 Stage D); N19 4.2; N20 F0 unit; N21 Q-17; N22 F0 and M5 units; N23 Stage E; N24 Stage F; N25 Section 2 time budget, F0 Stage A; N26 Q-1, 5.1 row 3a; N27 F0 interface, check 10; N28 4.4 |
| Rulings Q-1, Q-2, Q-6, Q-7, Q-13, Q-14 | Section 6 (settled); 1.4, 1.6.5, 2 (Stage A item 3, item 4), 4.0, 5.1 |
| R7-37 review (ADOPT WITH CHANGE) | 1.4 and Q-1: neither `Session` nor `Node` holds a message queue; `Node::send` returns `Err(Capped)`; `max_queued`, `QueueFull`, `m7-capped-queue-is-bounded` not frozen. 1.5 "The cap and LIMIT as levels": `Capped` only after the status and body checks with no change; `CapReleased` a per-call hint ("the session may now accept messages; read `SessionView.capped`"), produced only by the receipt commit of a fresh RESYNC that raises A or a frame that replaces the sending chain, never by a failed, halting or kept-RESYNC call; `CappedAtLoad` iff `send_lease >= A + 240`, never for halted or lost; `SessionView.capped` the authoritative level (1.6.4); the LIMIT gap closed (item 5: the caller reads `view().capped` and `view().limit` after every result; `CapReleased` is not widened). 4.2: the review's texts for `m3-capped-send-refused-without-state-change`, `m3-core-holds-no-message-queue` (decoded records across the reboot; heap-scan clause `m3_refused_body_leaves_no_marker`), `m3-release-is-reported-to-caller` (cases (i) to (vii)), `m3-capped-state-reported-at-boot`, `m3-capped-boot-seals-nothing`; `m7-waiting-message-shown-unsent-after-reboot` dropped. 4.3: new `m4-release-by-chain-replacement-is-reported` and `m4-limit-ends-only-by-chain-replacement-read-from-view`. Section 7: Task 15 gains `m7-capped-send-is-refused-and-node-holds-nothing` and `m7-capped-and-release-reported-through-node`; the Phase 1 plan's Review Focus 2 and Task 15 amended. 5.1: the review row (3a) is done and F0 Stage C no longer waits on it. |

Inputs this plan rests on, all repository-relative:

- `docs/spec/cairn-wire-v0.3.md` (revision 6, frozen). Line numbers below are of this file.
- `stages/00_design/output/revision7_rulings.md` (R7-01 to R7-37, adopted provisionally). "G1" to "G14" and "I1" to "I7" are its Part 3 headings.
- `stages/00_design/output/decisions.md`, rulings R7-38 and R7-39 (store, 2026-11-21, not reviewed).
- `docs/superpowers/plans/2026-11-18-cairn-phase1-protocol-core.md` (called "the Phase 1 plan"): milestone procedure, Tasks 11 to 15.
- The verified M2 code: `fix/m2-message-chain` at `70389a1` (review `stages/03_verify/output/m2_fix_review.md`, PASS WITH FIXES), already contained in `origin/claude/phase1-takeover-review` through merge `a90621b` and in `main`.
- The store of the rulings round: `origin/fix/m1-store-rulings` (read at `e961113`; store aligned to R7-19 to R7-23, R7-38, R7-39), its oracle on `oracle/m1-rulings-2` (`conformance/tests/m1_rulings/`), the review `stages/03_verify/output/m1_rulings_oracle_review.md`, and the fallible-read change to `Medium` specified separately (`stages/02_build/loop/m1_rulings/API.md`; not yet written when this revision was made, so 1.4a states what F0 assumes).
- The failed reviews `stages/03_verify/output/m3_resync_review.md`, `m4_ratchet_review.md`, `m5_braid_review.md` and their experiment files in `stages/03_verify/output/experiments/`.

Words used with one meaning throughout: **stage** is one of the procedure steps A to F of Section 2; **task** is a row of the task table of Section 5; **unit** is one checklist entry with one conformance test; **controller** is the main session that dispatches tasks and owns protected files; **owner** is Bobby.

## 1. Architecture decisions

Each decision names the alternatives considered and why this one was taken. A deviation from an interface of the Phase 1 plan is marked **Deviation D-n** and listed again in 1.10.

### 1.1 One persisted state, split by write frequency

**Decision.** Every session holds one `SessionState` (persisted) and one `SessionRam` (rebuilt at load, never stored). `SessionState` has a hot part and a cold part, encoded into the hot record (record id 2s+1) and the cold record (record id 2s+2) of §8 (lines 625 to 627). A field is **hot** if any frame sent or accepted can change it, and **cold** if only a ratchet step, an absorb-queue change, a Braid transition or session creation changes it (line 627: the cold record "is rewritten only when one of these changes"). The store adds the cold key, cold slot and cold generation to the hot plaintext itself (`fix/m1-store`, `crates/cairn-store/src/commit.rs`, `record::encode_hot(cold_slot, cold_generation, &cold_key, hot)`); the core never encodes them.

**Alternatives.** (a) Everything in the hot record: rejected, it puts the 2,400-byte decapsulation key (line 687) into every frame's commit. (b) The M2 split (RSKs and `RK` in cold): rejected, because G1 and G14 make each `RSK` a field of its chain, written and erased with the chain, and a chain changes in hot commits. (c) Braid emission counters in cold: rejected, because every CHUNK frame changes them and would then cost a cold write; in hot they ride on the hot commit the frame already costs (the frame consumes a message entry).

**Hot fields** (rewritten in every commit). Sizes in bytes; `n` is a count held in the record.

| Field | Owner | Size | Written | Erased |
|---|---|---|---|---|
| version | codec | 1 | every commit (value 2, 1.3) | n/a |
| current sending chain: epoch, block, index, entered, `send_lease`, block key, entry count, unused entries | §7.2, §7.3, §7.5 | 47 + 48n, n ≤ 32 | as M2 | entry when used (line 561); block key on entering the block; whole chain in the commit that replaces it (G14) |
| current receive chain: epoch, b, `BK_(b+1)`, entry count, rows (index byte + entry) | §7.5 | 41 + 49n, n ≤ 32 | as M2 | entry when used; chain when it stops being live and retained (R7-07) |
| current sending chain resync part: `RSK`, a (0 = none; block 0 is never announced, G3), F present flag, F (the RESYNC frame as sent), F.`ack_epoch`, F.`ack_block`, F.flags, m, A | G1 | 32 + 4 + 1 + 38 + 4 + 4 + 1 + 1 + 4 = 89 at most | G3 (a, F, m = 0, with the lease), message seal (m = 1), accepted RESYNC raising A (line 605) | with the chain (G14) |
| current receive chain resync part: `RSK`, r (0 = none), k (0 = none) | G1, G12 | 32 + 4 + 4 = 40 | r at every frame opened by a resync entry (R7-08), k at an accepted fresh RESYNC, k cleared by G12 | `RSK`, r, k when the chain becomes retained (G14) |
| proposed sending chain: present flag; epoch, chain key (`BK_0`), `RSK` | G1 last paragraph, §9.1 | 1 + 68 | in the proposal commit (Turn/SEND row) | moved to "current" in the commit of the switch (Proposing/RX_D(c+1), Proposing/RX_P(c+1)) |
| other receive chains: count (0 to 2); each: role (retained or ahead), epoch, b, `BK_(b+1)`, entry count, rows, `RSK` (ahead only), r, k | R7-07, G1 | 1 + per chain at most 1 + 41 + 49 x 32 + 40 = 1,650 | ahead chain at the step commit; role change in the commit that changes it (R7-07 items 2, 3) | retained chain in the commit of the 64th accepted frame or of the next step (R7-07 item 3) |
| session counters: halted, cadence (a) count, retention count, Braid user-body count, allowance used, refill user-body count, emission index | R7-26, R7-25, R7-07, §10.5 | 1 + 2 + 2 + 2 + 2 + 2 + 1 = 12 | see 1.5 for each | halted: never cleared; cadence (a) count: zero at a sending-epoch change (R7-25); retention count: zero when a chain becomes current; Braid counts: zero at each completed Braid epoch and refill (§10.5, lines 907 to 936) |
| skipped entries: count; rows (epoch, counter, entry) | §7.5 | 1 + 56n, n ≤ 64 | M2 | M2, plus all rows of an epoch whose chain is erased (R7-07 item 4) |

The order of the table is the byte order of the record (1.3). The first two rows keep the exact byte layout of the M2 version-1 record, so the M2 test helpers that patch the sending chain at fixed offsets (`crates/cairn-core/tests/m2_support/mod.rs`, module `at`) and the helper that appends skipped rows to the end of a record (`with_skipped`) remain valid; 1.9 lists the M2 tests that do not.

The receive chain the first rows hold is the **current** one (R7-07 item 1). The "other receive chains" are the retained chain and the ahead chains. A retained chain keeps its stored entries, its `BK_(b+1)` and its look-ahead behaviour, and has no `RSK`, r, k or window (G14). Its stored entries count toward the skipped-key cap together with the skipped rows (line 590), and eviction takes the lowest counter of the oldest epoch across both (line 588). Look-ahead entries are derived in RAM and are not counted. This reading is this plan's decision; the M4 oracle reviewer confirms it (Section 6, Q-9).

**Cold fields** (rewritten only when one of them changes).

| Field | Owner | Size | Written | Erased |
|---|---|---|---|---|
| version, role | codec | 1 + 1 | creation | n/a |
| `th`, `fp_I`, `fp_R` | §9.1 | 96 | creation | never (public, session lifetime, line 721) |
| ratchet: state (Wait, Turn, Proposing), `cs`, `RK` of the newest computed epoch | §9.1, §9.2 | 1 + 4 + 32 | every state change, every step | `RK_c` in the commit that computes `S_(c+1)` (line 721, M4-F6) |
| ratchet: peer's stored X (present flag, 32) and its absorb flag | §9.2 rows of lines 744, 752 (M4-F1) | 1 + 32 + 1 | Wait/RX_P accepted (line 737: "store X_(c+1) = X") | replaced at the next accepted proposal |
| ratchet: own secret x (present flag, 32), own public X (32), own absorb flag | §9.1, line 757 | 1 + 32 + 32 + 1 | Turn/SEND proposal commit | x_c in the Wait/RX_P commit (line 737) |
| absorb queue: count (0 to 2); each: Braid epoch (u64), key, confirmed | §9.1, R7-16 | 1 + 41n, n ≤ 2 | Braid transitions 5 and 7 (push), transition 13 and A(CT2) (confirm), proposal and acceptance (pop) | popped key in the step commit (line 723, §10.4 last bullet) |
| Braid: present flag, state (one of the eleven §10.3 names), epoch (u64), authenticator (root key and MAC key) | §10.1, §10.3 | 1 + 1 + 8 + 64 | every Braid transition | never while the session lives (OQ-3 default: keep) |
| Braid object slots, each with a present flag: decapsulation key, HDR object (sender) or header (receiver), EK object (sender's own, or receiver's received ek vector), CT1 (receiver's own object, or sender's received ct1), CT2 object, Encaps1 state | §10.2, §10.3, line 687 | 6 + at most 4,512 held at once (1.2) | the transitions that create them | dk at transition 5 (`m5-dk-erased-at-transition-5`); Encaps1 state at Encaps2 (transitions 11, 12); objects when emission of them stops or the epoch advances |

`B_init` is never stored: `Session::establish_full` derives the authenticator from it and drops it before the creation commit (line 780, M5-F11).

**RAM only** (`SessionRam`, rebuilt by `Session::load`): the look-ahead entries of block b+1 and `BK_(b+2)` of each live chain (line 587); the resync window tags of each live chain (G12; line 604 "Tags are kept in RAM"), rebuilt at load and only when b or r of that chain changes; per sending chain: boot RESYNC due (G8), heard (rule (b)), the block for which rule (g) acted and the count of rule (g) retransmissions owed (G6 item 2), reply owed under rule (f) (G9); the reply limiter with its reference reading (line 606, R7-24); a user request for healing (R7-16: "a pending user request is RAM state"); ACK obligations; the reassembler (§11, line 979: never stored); the chunker of the object being emitted (rebuilt from the stored object and emission index); the halted-in-RAM flag of R7-26 (iii); the §13 counts (`Diagnostics`).

**Derived, never stored** (G1): capped (G2), F current, capped announcement, the report, news, L, rule (d) due; the LIMIT condition (R7-33: "a condition on the stored position").

### 1.2 Size check against §8

Line 687 bounds the hot plaintext at "at most 11,932 bytes of plaintext (2 x 1,700 + 3 x 1,616 + 3,584 + 100)" and the cold record at "about 7.3 KB in all".

Hot record, fullest case of the layout in 1.1:

| Term | This layout | Line 687 term | Result |
|---|---|---|---|
| version | 1 | (in the 100) | |
| current sending chain | 47 + 32 x 48 + 89 = 1,672 | 1,700 | within |
| proposed sending chain | 1 + 68 = 69 | 1,700 | within; G1 says it holds "its keys, position (0, 0), `send_lease` 0, A = 0 and nothing else" |
| current receive chain | 41 + 32 x 49 + 40 = 1,649 | 1,616 | **33 over** |
| other receive chains | 1 + 2 x 1,650 = 3,301 | 2 x 1,616 = 3,232 | **69 over** |
| session counters | 12 | 100 | within |
| skipped | 1 + 64 x 56 = 3,585 | 3,584 | 1 over (the count byte) |
| **total** | **10,289** | **11,932** | **within by 1,643** |

Arithmetic: 1 + 1,672 + 69 + 1,649 + 3,301 + 12 + 3,585 = 10,289. With the store's cold reference (1 + 8 + 32 = 41 bytes, `record::encode_hot`) the hot plaintext the store encrypts is 10,330 bytes.

The receive-chain term is over because line 687 counts stored entries at 48 bytes and "positions" at 16 bytes per chain, while the M2 record stores an index byte beside each entry (49 bytes, verified in M2) and G1 (written after line 687) adds r and k. The plan keeps the M2 row format (it is verified code and its tests pin it) and asserts the total and the sending-chain term exactly, and the three receive-chain terms together against 3 x 1,616 plus 102 bytes (33 for the current chain and 69 for the two others, the figures above). Section 6, Q-8, asks the controller to accept this or to order a bitmap row format (which would save 28 bytes per chain and still exceed 1,616 by 4 bytes because of r and k).

Cold record, fullest case:

| Part | Bytes |
|---|---|
| version, role, `th`, `fp_I`, `fp_R` | 1 + 1 + 96 = 98 |
| ratchet | 1 + 4 + 32 + (1 + 32 + 1) + (1 + 32 + 32 + 1) = 137 |
| absorb queue | 1 + 2 x 41 = 83 |
| Braid fixed part | 1 + 1 + 8 + 64 + 6 = 80 |
| Braid slots, largest set held at once: ek sender in Ct1Received or EkSentCt1Received (dk 2,400 + own EK 1,152 + received ct1 960) | 4,512 |
| **total** | **4,910** |

The ek receiver's largest set (EkReceivedCt1Sampled: header 64 + Encaps1 state 2,080 + own CT1 960 + received ek vector 1,152 = 4,256) is smaller. 4,910 is below line 687's "about 7.3 KB", which adds the decapsulation key and the Encaps1 state although one party never holds both. Object sizes are those of the §10.2 frame tables (`spec::frame_total` of "Braid HDR object", "Braid EK object", "Braid CT1 object", "Braid CT2 object"); dk and Encaps1 state sizes are `cairn_primitives::mlkem768_inc::{DK_LEN, ENCAPS_STATE_LEN}`, which line 687 cites. A test computes every figure above from those readers; none is typed into a test.

### 1.3 Codec version 2, strict

**Decision.** `HOT_VERSION` and `COLD_VERSION` become 2. Version 1 records are refused with S-02 like any other unknown version; there is no migration, because no version-1 record exists outside tests. The encoder writes into one fixed-size zeroizing buffer as in M2 (`codec.rs`, type `Out`). The decoder is strict, as in M2: an unknown version, a flag other than 0 or 1, a count above its bound, an index out of range, a position the rules forbid, a present flag that disagrees with the state that needs the field, one byte short or one byte past the end, are each S-02. Cross-record checks run in `Session::load` after both records decode: the current sending chain's epoch equals the cold `cs`; the ratchet state agrees with the proposed chain's presence (present exactly in Proposing); the receive chains' epochs lie in `cs - 1` to `cs + 1` (R7-07); the Braid slots present are exactly those the Braid state needs (table in 1.6.4). A failed cross check is S-02.

Strictness rules added for version 2, each a unit of the foundation (Section 4.1): a ≠ 0 requires F present and `send_lease` ≥ a + 1 (G3, I3); F present requires a ≠ 0; m ∈ {0, 1}; F.flags ∈ {0, 1}; A ≤ `MAX_BLOCK`; r and k below `MAX_BLOCK`; k ≤ r when both are set (k is an accepted block, r the highest opened); role ∈ {retained, ahead} for the other chains, at most one retained, at most two others in all; queue count ≤ 2; Braid epoch ≥ 1; emission index ≤ the last chunk index (§10.5 line 908, read by `spec::braid_last_index`); halted ∈ {0, 1}.

**What a core S-02 does (R7-20).** R7-20's "unavailable, nothing destroyed" is about the store record's own version byte (§8 line 633), which the store handles (`StoreError::Unavailable`, 1.4a). A core record that fails these checks is S-02, which §13 makes "lost". A core S-02 makes the session inert as R7-20 requires: `Session::load` returns `Err(CoreError::Reject(FailureId::S02))`, creates no `Session`, writes nothing, and the store keeps both records; the caller holds no tags for that index; the next boot determines it again.

**Alternatives.** (a) Keep version 1 and append fields: rejected; the decoder could not tell a damaged record from a new one, which is the reason M2 put the version byte first. (b) A self-describing format (TLV): rejected; it adds parsing paths to a decoder whose strictness is the point (S-02, R9) and makes the size bound depend on tags.

**API.** `codec::decode_hot(&[u8]) -> Result<HotParts, CoreError>` keeps its name and keeps the public fields `send`, `recv`, `skipped` of `HotParts` (the current chains), so the M2 tests that read those fields still compile; version 2 adds fields beside them. `codec::decode_cold` likewise keeps its name; `ColdParts` loses `rsk_i2r` and `rsk_r2i` (they move to hot, 1.1), which only `f10_impossible_cold_records_are_refused` and `random_frames_and_records_do_not_panic` touch (the latter only calls `decode_cold`). The new full encoders are `codec::encode_state(&SessionState) -> Result<(Zeroizing<Vec<u8>>, Zeroizing<Vec<u8>>), CoreError>` and `codec::decode_state(hot: &[u8], cold: &[u8]) -> Result<SessionState, CoreError>`. `codec::epoch0_hot_bound()` stays (an M2 test calls it) and a new `codec::hot_bound()` returns the fullest version-2 size computed from the layout.

### 1.4 Where the store is touched: `Session` stays the committing layer

**Decision.** The three protocol machines (`resync`, `ratchet`, `braid`) become pure functions over plain state: they take state by reference and an event, return the next state and a list of effects, and touch no store, no clock and no entropy source of their own (entropy is passed in as `Option<&mut CheckedEntropy<E>>`, time as `monotonic_ms: u64`). `Session` composes them and is the only place in `cairn-core`, besides `node.rs`, that calls the store: through exactly one private function, `Session::commit_and_release` in `crates/cairn-core/src/session/commit.rs` (1.5). The store handle is a parameter (`&mut Store<M>`), never a field; `Session` never calls `CheckedEntropy::new` and never reads a clock.

**Alternatives.**

1. Pure state machines plus one commit function in `node.rs`, as the Phase 1 plan's sans-I/O rule states ("no module of `cairn-core` except `node.rs` touches the store"). Rejected for this rebuild: Task 15's `Node` is not built; building the commit path inside a new `node.rs` now either builds half of Task 15 without its oracle or leaves M3 to M5 with no commit path to test. Every verified M2 test calls `Session::send(store, ..)` and `Session::recv(store, ..)`; the plan forbids editing them.
2. Keep M2 as it is (the session mutates itself and then commits). Rejected: the M2 session mutates its RAM state before the commit and then has to undo or reload on failure, which is where the M2 reviews found their power-loss defects (M2R-1, `e13c`). The rebuild needs "RAM equals store after every failed commit" as a checkable property (`f0-ram-equals-store-after-failed-commit`).
3. The chosen hybrid: pure machines, a pure planning step in `Session` that builds the next state without touching `self`, and one commit function that swaps the state in only after the store commit succeeded.

**Deviation D-1** (from the Phase 1 plan's sans-I/O rule): `session/commit.rs` calls `Store::commit_session` and `Store::create_session`. Justification: the store is passed in by the caller, which in Task 15 is `Node`; the function is one place, small enough to move into `node.rs` in Task 15 without changing a signature visible to tests other than the legacy adapters. The foundation's source-scan unit `f0-store-touched-only-in-commit-and-node` makes the boundary checkable: no file under `crates/cairn-core/src/` other than `session/commit.rs` and `node.rs` contains a call of `commit_session`, `create_session`, `load_session`, `medium`, `medium_mut`, `format`, `format_keeping` or `boot` on a store (the type name `Store<M>` may appear in signatures, because every entry point of 1.6.4 takes `&mut Store<M>`); `Session::load` reads its records through a function of `session/commit.rs` (`read_records`, 1.4a); and no file other than `node.rs` calls `CheckedEntropy::new`.

How this fits Task 15's frozen `Node` interface: `Node::boot` calls `Session::load` for every listed session and turns the returned `Released` into `Output::Carrier` and `Output::Status`; `Node::on_carrier` looks the tag up across sessions and calls `Session::on_frame`; `Node::send` calls `Session::send_message`; `Node::slot` calls `Session::on_slot`; `Node::request_healing` calls `Session::request_healing`; `Node::tick` calls `Session::poll`. No `Node` signature changes. **Settled (Q-1, controller's ruling, and R7-37 as reviewed): neither `Session` nor `Node` holds a message queue in Phase 1** (R7-37 option 1). `Node::send` returns `Err(Capped)` to the application. `NodeConfig::max_queued`, `CoreError::QueueFull` and `m7-capped-queue-is-bounded` are not frozen by this rebuild and are retired for Task 15 (Section 7); the existing `CoreError::QueueFull` variant of `error.rs` is left in place, unused by `Session`, until Task 15 removes it.

### 1.4a What F0 assumes of the store

The store F0 is built on is the one P0 merges (4.0): the rulings-round branch after its implementation review, with the fallible-read change to `Medium` landed. Read at `origin/fix/m1-store-rulings` (`crates/cairn-store/src/commit.rs`, `medium.rs`) and `conformance/tests/m1_rulings/needs_api.rs` on `oracle/m1-rulings-2`, F0 relies on exactly these facts; if the landed API differs, the F0 oracle author adapts only the call sites and fault injection of F0's tests and records the difference in `stages/02_build/loop/f0/progress.md`, and the F0 oracle reviewer checks that no assertion changed.

1. `Store::load_session(s) -> Result<(Vec<u8>, Vec<u8>), StoreError>` returns the hot and cold plaintexts of the last commit (the caller wipes them), or one of `NoSuchSession`, `Lost` (S-01, R7-19 (iii), R7-22 (iii)), `Parse` (S-02 of the store), `BootCommit` (S-04: this session's boot commit failed; out of service until the next boot, R7-38), `Unavailable` (a store record of a later version, R7-20), or, after the fallible-read change, `Medium(MediumError::Io)` for a read that could not be finished (R7-22 (ii): not lost; that session unavailable for this boot). It writes nothing.
2. `Store::commit_session::<E>(s, hot, cold: Option<&[u8]>, reseed: Option<&mut CheckedEntropy<E>>)` either commits or returns an error. It **stops the store** (`Store::poisoned()` becomes `Some`) when it wrote anything or the error is `Medium(PowerLoss | Io)` (`poison_from`); a refusal that wrote nothing (`NoSuchSession`, `Lost`, `BootCommit`, `Unavailable`, `Parse` for an exhausted counter) leaves the store running and changes nothing. Its own reads (locating the current record) can fail with `Medium(Io)` once reads are fallible; that stops the store.
3. Once stopped, every later `commit_session` returns the stopping error until the next boot (R7-23 (b)); `load_session` does not check the stop (it refuses only a lost or out-of-service index, Section 8 item 3), and no `Session` function calls it after `load`; the medium keeps what was written; at the next boot the session loads the generation before the failed commit or the one after it (§8 commit procedure, lines 667 to 674, B6).
4. `StoreError` carries no key material; `cairn_store::mem::MemMedium` (feature `test-util`, no longer default, M1-F12) gives `fail_at`, `reboot`, the operation log and, after the change, `fail_reads(ReadFault::Record(id) | ReadFault::KeySlot(addr))`. `cairn-core`'s and `conformance`'s dev-dependencies on `cairn-store` name `test-util`.

How `Session` uses them:

- `session/commit.rs` holds `pub(crate) fn read_records<M: Medium>(store: &Store<M>, index: u8) -> Result<(Zeroizing<Vec<u8>>, Zeroizing<Vec<u8>>), CoreError>`, the only caller of `load_session`. It maps every `StoreError` to `CoreError::Store(e)` unchanged.
- `Session::load` calls `read_records`; on `Err` it creates no session and returns the error, so an out-of-service, unavailable, lost or unreadable session is refused alone and every other index loads (R7-38; unit `f0-load-out-of-service-session-is-refused-alone`). On `Ok` it decodes (1.3); a core S-02 is `Err(Reject(S02))`.
- `commit_and_release` maps a commit error by the store's state after the call, not by the error's name: if `store.poisoned()` is `Some`, the commit failed and the store is stopped, and the result is `Err(Reject(M08))` on a send path or `Err(Reject(M09))` on a receive path, with the RAM halt flag set if the commit was halting (R7-26 (iii)); otherwise the store refused without writing, and the result is `Err(CoreError::Store(e))` with nothing changed. A store already stopped before the call gives `Err(CoreError::Store(e))` without trying (`Store::poisoned` checked first). A read error inside `commit_session` is therefore a failed commit, not a lost session (unit `f0-read-error-during-commit-is-failed-commit`).
- No `Session` function reads the store after `load` except through `commit_session`.

### 1.5 The single commit, then release

**Decision.** Every path that changes persisted state builds a `Staged` value and hands it to `Session::commit_and_release`. Nothing reaches the caller except what that function returns after `Store::commit_session` returned `Ok`.

```rust
// crates/cairn-core/src/session/commit.rs
pub(crate) struct Staged {
    pub(crate) hot: Zeroizing<Vec<u8>>,               // the encoded hot record after the event
    pub(crate) cold: Option<Zeroizing<Vec<u8>>>,      // the encoded cold record, only when it changes (§8 commit step 2)
    pub(crate) delta: StateDelta,                     // typed changes to apply to `self.state` after the commit
    pub(crate) ram: RamDelta,                         // RAM-only changes, applied only on success
    pub(crate) reseed: bool,                          // completed Braid epoch: reseeding hot commit (§8, Decision r3)
    pub(crate) halts: bool,                           // this commit stores Halted (R7-26)
    pub(crate) release: Released,                     // what the caller gets on success
    pub(crate) audit: alloc::vec::Vec<AuditEvent>,    // emitted only after the commit returned Ok (N6)
}

impl Session {
    /// The only function of cairn-core outside node.rs that writes the store.
    /// On Ok: store committed, then `delta` applied to `self.state` by moves, RAM delta applied,
    /// audit events emitted, `release` returned.
    /// On Err: `self.state` unchanged; the store is stopped (1.4a); after the next boot the store
    /// holds either the state before the commit or the state after it, depending on whether the
    /// failure came before or after the hot record of §8 commit step 3 was complete (lines 667 to 674);
    /// `hot`, `cold`, `delta` and `release` are dropped and zeroized; no audit event is emitted;
    /// if `halts`, `self.ram.halted = true` (R7-26 (iii)); the error is `CoreError::Reject(on_fail)`
    /// with `on_fail` = M-08 for a send path and M-09 for a receive path. A store refusal that wrote
    /// nothing, or a store already stopped, is `CoreError::Store(e)` with nothing changed (1.4a).
    fn commit_and_release<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        staged: Staged,
        rng: Option<&mut CheckedEntropy<E>>,
        on_fail: FailureId,
    ) -> Result<Released, CoreError>;
}

/// What a session hands to its caller, in transmission order.
#[derive(Debug, Default)]
pub struct Released {
    pub frames: alloc::vec::Vec<alloc::vec::Vec<u8>>, // sealing order = transmission order
    pub deliver: Option<Body>,                        // a user body (Body zeroizes on drop, Debug prints its length)
    pub notices: alloc::vec::Vec<Notice>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Notice {
    CapReleased,           // R7-37 hint: the session may now accept messages; read SessionView.capped.
                           // Carried iff the session was capped before the call and is not capped after the
                           // call's last successful commit; never by a failed call, a halting call or a reopened kept RESYNC.
    CappedAtLoad,          // R7-37 hint: Session::load, iff send_lease >= A + 240 for the current sending chain
                           // (stored state, G2); never for a halted or lost session.
    HaltedAtLoad,          // R7-26: Session::load of a record with halted = 1
    ShowError(ShowError),  // R7-14, and CommitFailed when an emission commit fails after the receipt commit (B1)
    PromoteToPaired,       // §7.4 step 7: the caller commits the global table (Section 6, Q-5)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShowError { RatchetRngFailed /* R-04 */, BraidDueRngFailed, BraidSlotRngFailed, CommitFailed /* M-08, M-09 */ }
```

**Return rule (Deviation D-15).** A notice is returned only inside `Ok(Released)`. Every refusal and every halt is an `Err`, and the caller maps it to what §9.2 and §13 say to show: `Err(CoreError::Capped)` (M-10 at the cap, R7-37) and a send refused at Wait/LIMIT or Proposing/LIMIT (`Err(Reject(M10))`, R7-33) show "waiting for peer"; `Err(CoreError::HaltedBy(_))` and `Err(CoreError::Halted)` show "re-pair in person" (line 755); R7-12's refusal at the epoch limit on the turn holder's SEND is `Err(CoreError::EpochLimit)` (a new variant, 1.6.5) with no state change, also shown as "re-pair in person". A notice and an error are never both produced by one call. A halted session found at `load` is returned (so the caller can list it) with `Released { notices: [HaltedAtLoad], .. }`, no tags, and every entry point returning `Err(Halted)`.

**The cap and LIMIT as levels (R7-37 as reviewed, `stages/03_verify/output/r7_37_review.md`, adopted with change).** These semantics are frozen with the types at F0 Stage C:

1. `Err(CoreError::Capped)` is returned by `send_message` only after the status checks (halted or lost: `Halted`; Pending: `Pending`) and the body checks (`BodyEmpty`, `BodyTooLong`), with no change to the store or to any RAM field (M-10 "None": no entry used, no block entered, no lease written, nothing sealed, no commit, no RAM field of G1 changed).
2. `Notice::CapReleased` is carried by the `Released` of a call if and only if the session was capped before the call and is not capped after the call's last successful commit. Only the receipt commit of an accepted fresh RESYNC that raises A (line 605, G13), or of a frame whose §9.2 effect replaces the sending chain (G14), can produce it; a release undone by the same call's emission commit (the re-cap execution of the R7-37 review, section 3) carries none.
3. `Notice::CappedAtLoad` is returned by `load` if and only if `send_lease >= A + 240` for the current sending chain, from stored state; never for a halted or lost session.
4. `SessionView.capped` and `SessionView.limit` are the authoritative levels, derived from stored state and therefore correct after any power loss; the two notices are hints that can be lost (a power loss after the commit, a caller that recorded a refusal after the hint).
5. **LIMIT (the gap the review leaves to this plan).** A send refused at Wait/LIMIT or Proposing/LIMIT (`Err(Reject(M10))`, R7-33) is shown "waiting for peer" (line 754) and ends only when a received frame replaces the sending chain; no notice marks that end. The caller learns it from the level: after every result of every call, and after every `load`, it reads `view()`, and it may offer a message again exactly when `view().capped` and `view().limit` are both false (`limit` is false in Turn and in Proposing at LIMIT while entries remain, because there the offered SEND is the proposal or its repeat, R7-33; a refusal on such an offer, `Err(Reject(M10))` once the last entry is used or `Err(EpochLimit)`, keeps the message held). `CapReleased` is not widened to LIMIT (its frozen meaning is the cap only); a caller that only waits for `CapReleased` after a LIMIT refusal is wrong by this contract. LIMIT is unreachable in practice (R7-33 "Reach"), and units `m4-limit-ends-only-by-chain-replacement-read-from-view` and `m4-limit-level-allows-proposal-sends` pin the level.
6. Neither `Session` nor, in Phase 1, `Node` holds a message queue. `Node::send` returns `Err(Capped)` to the application, which is the single holder of a refused message and follows the holder duties of the reviewed R7-37 (re-offer in order, one pass at a time, re-read the level after every refusal and every result, show held messages as not sent after a reboot that loses them or when the session halts, is lost, deleted or replaced).

**How `Staged` is built without copying secrets (N5).** `SecretBytes` has no `Clone` (`crates/cairn-primitives/src/secret.rs`). The planning step does not build a second `SessionState`: it encodes the next records directly into zeroizing buffers (`codec::encode_hot_with(&self.state, &delta)`, `codec::encode_cold_with`) from the current state and a typed `StateDelta` (entries erased, chain advanced or jumped, chains added, moved or erased, counters, the resync fields, the ratchet and Braid outcomes, which own their new secrets by value). After the commit, `self.state` is changed by applying `delta` with moves and `zeroize`, never by copying a secret array. The cold record is encoded only when the delta changes a cold field. The machines' outcomes (`RatchetOutcome`, `BraidOutcome`) carry only the secrets they create; a state they leave unchanged is not returned. The heap-scan test `f0_staged_path_leaves_no_secret` (in `conformance/tests/m2_heap_scan.rs`, 4.1) checks that no freed heap block holds a secret on these paths (Q-18).

How every path goes through it:

| Path | Entry point | Commits, in order | Released after the commit |
|---|---|---|---|
| DATA, DATA_RK (user message) | `send_message` | one commit holding, in this order, a RESYNC the rules require at the block being entered (rules (a), (b), (d), owed (g); G3 fields), the message frame (m = 1, cadence (a) count, Braid user-body counts), and for a proposal the cold change of the Turn/SEND row | `frames = [resync?, message]` |
| RESYNC alone | from M3: `load` (G8 boot RESYNC) and `poll` (owed rules (c), (f), (g), capped retransmission); in F0 only the legacy `take_resync` (Section 3) | one commit sealing it (G3); a byte-identical retransmission of F seals nothing and commits nothing, because F was committed when it was sealed (G7 item 3) | `frames = [resync]` |
| CHUNK | `on_slot` | one commit: a RESYNC first if the chunk enters a block whose rules call for one, then the chunk (cadence (a) counts it, R7-25; allowance used +1), and the cold change of a transition taken at SLOT (transition 7) | `frames = [resync?, chunk]` |
| ACK | inside `on_frame`, after the receipt commit | the emission commit (below) | `frames` of the emission commit |
| accepted frame (any type) | `on_frame` | (1) the **receipt commit**: entry consumed, every state effect of G13 and of §9.2, §10.3 and §11 for this frame, Halted if the frame halts; (2) if the receipt left obligations (an ACK, a reply under (f), a RESYNC under (c) or (g)), the **emission commit** sealing them | If (1) fails: `Err(Reject(M09))`, nothing released. If (1) succeeds and (2) fails: `Ok(Released { deliver: <the body>, frames: [], notices: [ShowError(CommitFailed)] })`; the store is stopped (R7-23 (b)), the obligation is dropped with the RAM state at the next boot, and the protocol recovers it (Q-16). If both succeed: `Ok(Released { deliver, frames, .. })`. |
| dropped frame (M-05, M-06, M-07, B-01, C-01 to C-07) | `on_frame` | the receipt commit consuming the entry (for a resync entry: raising w, R7-08) | nothing |
| halt caused by a frame | `on_frame` | the receipt commit stores Halted and consumes the entry; nothing else of the frame's effects is applied (R7-26 (i), R7-13) | `Err(CoreError::HaltedBy(cause))`; nothing released; every later call returns `Err(CoreError::Halted)` |
| halt without a frame (R7-26 (ii)) | any entry point that finds it | a commit of its own storing Halted, before any other action | `Err(CoreError::HaltedBy(cause))`; nothing released; every later call returns `Err(CoreError::Halted)` |
| reopened kept RESYNC | `on_frame` | none (line 579 exception) | the rule (f) reply, if the limiter allows, through an emission commit |

Two commits on receive, not one: G13 says the receipt's changes are made "in one commit, before any reply is sealed", and line 579 delivers the body after the receipt commit. An ACK or reply lost because the emission commit failed is recovered by the protocol: the body of the receipt is still released (B1), the store is stopped (R7-23 (b)), a reboot drops the obligation, and the peer's retransmission is met by a Late row (re-ACK, §10.3 lines 855, 871, 875) or by rule (f); a rule (c) RESYNC is owed again from stored state (1.7, N10). No entry is sealed twice: the emission commit seals new entries only. The extra commit happens only when the frame left an obligation (an object completed, a flagged RESYNC, rule (c) or (g)), not per chunk.

One commit on send, not two: the RESYNC and the message frame come from one user action, line 567 requires the RESYNC "first", and one commit releases both or neither.

### 1.6 Modules and signatures

Files after the rebuild (every file at most 400 lines, the Phase 1 plan's rule; a split is by state group):

| File | Contents | Status |
|---|---|---|
| `crates/cairn-core/src/lib.rs` | attributes, `mod` lines, re-exports | edited once in F0 Stage A, then protected |
| `crates/cairn-core/src/session.rs` | `Session` public API, legacy adapters | rewritten (F0) |
| `crates/cairn-core/src/session/state.rs` | `SessionState`, `HotState`, `ColdState`, `SessionRam`, `RamDelta`, chain wrappers | new (F0), type definitions protected |
| `crates/cairn-core/src/session/commit.rs` | `Staged`, `Released`, `Notice`, `commit_and_release`, `halt_commit` | new (F0) |
| `crates/cairn-core/src/session/notice.rs` | `Released`, `Notice`, `ShowError` (type definitions only) | new (F0 Stage A), protected |
| `crates/cairn-core/src/session/send.rs` | planning of `send_message`, `on_slot`, `poll`, emission commits | new (F0 skeleton, filled by M3 to M5) |
| `crates/cairn-core/src/session/receive.rs` | planning of `on_frame` (lookup, trials, classification, G13 order) | replaces M2 `session/receive.rs` |
| `crates/cairn-core/src/session/compose.rs` | applying machine effects to `SessionState` (epoch change, G14 erasures, queue sharing) | new |
| `crates/cairn-core/src/codec.rs`, `codec/hot.rs`, `codec/cold.rs` | version 2 | rewritten (F0) |
| `crates/cairn-core/src/resync.rs`, `resync/sender.rs`, `resync/receiver.rs` | §7.6 machine | `resync_entry`, `block_to_announce` kept; `ReplyLimiter` type re-laid for R7-24 (B9); rest replaced |
| `crates/cairn-core/src/resync/legacy.rs` | M2's `ResyncSend`, `ResyncWindow`, `ResyncAccept`, `ResyncRule`, moved verbatim, `pub(crate)` | moved in F0 Stage A (B4); deleted by M3 |
| `crates/cairn-core/src/ratchet.rs`, `ratchet/machine.rs` | §9 | `epoch_keys`, `step`, `EpochKeys` kept; rest replaced |
| `crates/cairn-core/src/ratchet/legacy.rs` | M2's `Ratchet`, `RatchetEvent`, `RatchetEffect` and old `AbsorbQueue`, moved verbatim, `pub(crate)`, names unchanged (they live in another module than the new types) | moved in F0 Stage A (B4); deleted by M4 |
| `crates/cairn-core/src/braid/mod.rs`, `auth.rs`, `sender.rs`, `receiver.rs`, `transport.rs` | §10, §11 binding | `auth.rs` is M2's `braid.rs` arithmetic, kept; rest new |
| `crates/cairn-core/src/braid.rs`, `braid_machine.rs` | old | deleted (F0 Stage A moves `braid.rs` to `braid/auth.rs`; `braid_machine.rs` deleted with the controller's test retirement, 1.9) |
| `chain.rs`, `chain/recv.rs`, `skipped.rs`, `frame.rs`, `combine.rs`, `labels.rs`, `fastlink.rs`, `profile.rs`, `audit.rs` | M2 | kept; additions only, listed per task |
| `error.rs` | M2 | kept; additions in 1.6.5 |

The type-definition files a conformance test compares, prints or matches (`session/state.rs`, `session/notice.rs`, `resync.rs`, `ratchet.rs`, `braid/mod.rs`, `error.rs`) are written in F0 Stage A with their derives and no behaviour, and protected from the F0 Stage C commit on (Phase 1 plan, Step A skeleton rule 2). `Released`, `Notice` and `ShowError` are defined in `session/notice.rs` (a new file of F0 Stage A) and re-exported by `session/commit.rs`, so that `commit.rs` stays mutable for the F0 worker. **Delegation rule:** a public function that 1.6 places in a protected file (for example `resync::gate`, `ratchet::on_event`, `braid::on_event`, `braid::due`) is written in F0 Stage A as a one-line body that calls a function of the same name and signature in the file that holds its behaviour (`resync/sender.rs`, `resync/receiver.rs`, `ratchet/machine.rs`, `braid/sender.rs`, `braid/receiver.rs`, `braid/transport.rs`); that second function carries the `NotImplemented` body and is what the Stage D worker fills. Inherent methods of a type defined in a protected file (for example `AbsorbQueue::push`, `WindowTags::build`, `Transport::push`) are written in an `impl` block in the behaviour file, not in the protected file. One exception: `Authenticator::updated` in the protected `braid/auth.rs` is written by the F0 oracle author as a clone followed by the kept `update` (three lines), because `f0-pin-authenticator` must pass at Stage B; the F0 oracle reviewer checks it. Kept M2 functions (`resync_entry`, `block_to_announce`, `epoch_keys`, `step`) stay where they are and are protected with their file. `ReplyLimiter` is not kept as code (B9): its type moves to the R7-24 layout of 1.6.1 in `resync.rs`; its methods are in `resync/sender.rs`, where F0 Stage A places M2's method bodies verbatim, adapted only to the new field names (M2 `last_now` becomes `reference_ms`, `next_ok` becomes `next_ok_ms`), so that `kept_derivations.rs::m3_limiter_schedule_anomalies_and_reset` passes from Stage B on, and M3 replaces them with R7-24's behaviour. Behaviour goes in the files listed as "filled".

**The legacy move (B4).** F0 Stage A also moves the M2 resync types (`ResyncSend`, `ResyncWindow`, `ResyncAccept`, `ResyncRule`) and the M2 ratchet types (`Ratchet`, `RatchetEvent`, `RatchetEffect`, the old `AbsorbQueue` and its methods) verbatim into `resync/legacy.rs` and `ratchet/legacy.rs` (visibility `pub(crate)`, the `lib.rs` re-exports of those names removed), so that at the F0 Stage C freeze the protected `resync.rs` and `ratchet.rs` hold only the kept functions and the new types. M2's `session.rs` reaches them by their new crate paths until F0 Stage D rewires the session. The two `legacy.rs` files are not oracle files: F0 Stage D may edit them only to wire them (paths, visibility, constructors fed from the new state), and `git diff -M` from the M2 originals (`resync.rs`, `ratchet.rs` at the P0 base) to the F0 tip shows only such changes (checked by `git diff -M` at Stage C and E: by the F0 oracle reviewer for the Stage A move and by the F0 Stage E reviewer for the tip).

#### 1.6.1 `resync.rs`

```rust
// kept from M2, unchanged signatures
pub fn resync_entry(rsk: &SecretBytes<32>, block: u32) -> Entry;
pub fn block_to_announce(current: u32, at_block_start: bool) -> u32;   // G5 cases without a stored F

/// RAM only. R7-24: reference reading (the timer at the last reply or the last backward step),
/// current interval, next grant; behaviour in resync/sender.rs (M2 bodies in F0, R7-24 from M3).
pub struct ReplyLimiter { reference_ms: Option<u64>, interval_ms: u64, next_ok_ms: Option<u64> }
// impl ReplyLimiter { pub fn new() -> Self; pub fn allow(&mut self, monotonic_ms: u64) -> bool; pub fn reset(&mut self); }  -- in resync/sender.rs

/// The constants of §7.6 and §7.2 the machine uses. `spec()` returns the real values; the
/// conformance package checks them against lines 53, 560, 602 to 604 through `spec`.
/// `scaled` exists for m3-cap-liveness-exhaustive-small (R7-02 "What it runs against").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ResyncParams {
    pub entries_per_block: u32, // line 53
    pub cap: u32,               // line 603, the 240 of "j >= A + 240"
    pub headroom_top: u32,      // line 603, the 255 of "j = A + 255"
    pub window: u32,            // line 604, the 256 of "b + 256"
    pub stale: u32,             // line 602 rule (c), the 64
    pub behind: u32,            // line 602 rule (g), the 2 of "j >= A + 2"
    pub max_block: u32,         // line 560, 2^19
}
impl ResyncParams {
    pub fn spec() -> Self;
    /// Err(CoreError::Reject(FailureId::S02)) unless cap >= 4, 3 <= stale < cap,
    /// cap + 2 <= headroom_top, window == headroom_top + 1, behind >= 1, max_block > headroom_top.
    pub fn scaled(entries_per_block: u32, cap: u32, headroom_top: u32, stale: u32, behind: u32, max_block: u32) -> Result<Self, CoreError>;
}

/// G1, stored per sending chain (hot).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SendResync {
    pub announced: u32,                  // a; 0 = none
    pub last: Option<LastResync>,        // F
    pub sealed_since: bool,              // m
    pub acked: u32,                      // A
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LastResync { pub frame: [u8; RESYNC_FRAME_LEN], pub ack_epoch: u32, pub ack_block: u32, pub capped: bool }
pub const RESYNC_FRAME_LEN: usize;     // FRAME_OVERHEAD + RESYNC plaintext length, §7.1; checked by `spec::frame_total`

/// G1, RAM per sending chain.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SendResyncRam { pub boot_due: bool, pub heard: bool, pub rule_g_block: Option<u32>, pub rule_g_owed: u32, pub reply_owed: u32 }

/// The sending chain as the resync machine sees it: positions only, no keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SendView { pub epoch: u32, pub block: u32, pub index: u32, pub entered: bool, pub lease: u32 }
/// The report (G1): E and b of the chain the report names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Report { pub ack_epoch: u32, pub ack_block: u32 }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResyncRule { Boot, QuietBlock, ReportStale, Hello, Capped, Reply, PeerBehind }  // rules (a) to (g), Phase 1 plan names
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RuleSet(pub u8);  // one bit per ResyncRule; one fresh RESYNC serves all (G5 last item)

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MessageGate { Open, Capped, Limit, Spent }   // G2; R7-33; counter exhausted

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResyncDecision {
    Nothing,
    Fresh { block: u32, capped: bool, report: Report, rules: RuleSet },   // seal at `block` (G3, G4, G5)
    Retransmit,                                                         // F byte-identical (G7 item 3, G6 item 2, G9)
}

/// Pure sender functions. None of them mutates its input; `Session` applies the result.
pub fn gate(p: &ResyncParams, v: &SendView, st: &SendResync) -> MessageGate;          // before any message entry is used
pub fn is_capped(p: &ResyncParams, v: &SendView, st: &SendResync) -> bool;            // G2
pub fn fresh_block(p: &ResyncParams, v: &SendView, st: &SendResync) -> Option<u32>;   // G5; None at the chain limit (G3)
pub fn decide(p: &ResyncParams, v: &SendView, st: &SendResync, ram: &SendResyncRam,
              report: Report, owed: RuleSet, at: DecisionPoint) -> ResyncDecision;      // G6 to G9
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DecisionPoint { Load, BlockStart, Reply, Poll }
pub fn sealed(st: &SendResync, block: u32, last: LastResync) -> SendResync;          // G3 fields; the lease is set by Session
pub fn message_sealed(st: &SendResync) -> SendResync;                                 // m = 1
pub fn on_peer_ack(st: &SendResync, ack: Report, sending_epoch: u32) -> SendResync;   // line 605 A test
pub fn chain_replaced() -> SendResync;                                                // G14: A = 0, no a, no F, m = 0

/// G1, stored per live receive chain (hot).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RecvResync { pub opened: u32 /* r; 0 = none */, pub kept: u32 /* k; 0 = none */ }

/// RAM tags of one live chain's window (G12). Built once per change of b or r.
pub struct WindowTags { /* tags of resync_entry(j) for j in w ..= min(b + window, max_block - 1), and of k */ }
impl WindowTags {
    pub fn build(p: &ResyncParams, rsk: &SecretBytes<32>, b: u32, st: &RecvResync) -> Result<Self, CoreError>;
    pub fn lookup(&self, tag: [u8; 4]) -> impl Iterator<Item = WindowHit> + '_;
    pub fn len(&self) -> usize;
    pub fn expands(&self) -> u64;   // derivations made by `build`, for v10 and m3-jump-walk-bound
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowHit { Fresh(u32), Kept(u32) }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ResyncReceipt { Accepted { jump_to: Option<u32> }, ReopenedKept }
/// R7-08 checks then line 605 (position) and G1 (r, k). Err is M-07; the entry is consumed either way.
pub fn on_resync(p: &ResyncParams, st: &RecvResync, chain_epoch: u32, b: u32, hit: WindowHit,
                 fields: &ResyncFields) -> Result<(RecvResync, ResyncReceipt), FailureId>;
/// R7-08 (ii): an M-05 or M-06 drop of a frame opened by a resync entry raises r.
pub fn on_resync_entry_dropped(st: &RecvResync, block: u32) -> RecvResync;
/// G12: a message frame from block `frame_block` clears k only if frame_block >= k.
pub fn on_message_frame(st: &RecvResync, frame_block: u32) -> RecvResync;
```

Deviations from Task 11's interface:

- **Deviation D-2.** `ResyncSend` and `ResyncWindow` with `&mut self` methods are replaced by the pure functions above over `SendResync`, `SendResyncRam`, `RecvResync` and `WindowTags`. Reason: G1 splits the state into stored and RAM fields, and 1.5 needs the next state built without mutation. `ResyncSend::due` becomes `decide` (it also says what to seal, G5); `may_enter` becomes `gate` and `fresh_block`; `on_peer_ack` keeps its meaning.
- **Deviation D-3.** `ResyncAccept { Fresh, RetransmissionOfKept, Unknown }` becomes `WindowHit` plus `ResyncReceipt`; "Unknown" is a tag miss and never reaches the machine.
- **Deviation D-4.** `ResyncParams` is new: the seam R7-02 asks for ("these constants supplied through whatever seam the skeleton gives the conformance tests"). It scales only the decision logic; the chain and skipped-key code keep their constants, which is why `m3-cap-liveness-trace-replay` exists (Section 4.2).
- **Deviation D-5 (R7-37 as reviewed).** No message queue anywhere in the core or the node: a send at the cap returns `Err(CoreError::Capped)` with no state change; `SessionView.capped` is the level, `Notice::CapReleased` and `Notice::CappedAtLoad` are hints (1.5).

#### 1.6.2 `ratchet.rs`

```rust
// kept from M2, unchanged signatures
pub struct EpochKeys { pub rk: SecretBytes<32>, pub ck_i2r: SecretBytes<32>, pub ck_r2i: SecretBytes<32>, pub rsk_i2r: SecretBytes<32>, pub rsk_r2i: SecretBytes<32> }
pub fn epoch_keys(s_c: SecretBytes<32>) -> Result<EpochKeys, CoreError>;
pub fn step(rk_c: SecretBytes<32>, dh: &SecretBytes<32>, x_next: &[u8; 32], x_c: &[u8; 32],
            absorbed: Option<(&SecretBytes<32>, u64)>, fp_i: &Fingerprint, fp_r: &Fingerprint,
            th: &[u8; 32], next_epoch: u32) -> Result<SecretBytes<32>, CoreError>;   // M2 signature

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RatchetState { Wait, Turn, Proposing, Halted }          // Halted is reported, never stored here (R7-26: hot)

/// Cold ratchet state (1.1). Not Clone: it holds secrets; `Session` moves it.
pub struct RatchetCold {
    pub state: RatchetState,                 // never Halted in a stored value
    pub cs: u32,
    pub rk: SecretBytes<32>,                 // RK of the newest computed epoch
    pub peer_x: Option<[u8; 32]>,            // X_c accepted from the peer, for the echo rows (lines 744, 752)
    pub peer_absorb: bool,
    pub own: Option<OwnSecret>,              // x of this party's newest proposal or of X_0 (R)
}
pub struct OwnSecret { pub x: SecretBytes<32>, pub public: [u8; 32], pub absorb: bool }

/// Ordered queue, length at most 2 (R7-16). Not Clone.
pub struct AbsorbQueue { /* [Option<QueuedKey>; 2] */ }
pub struct QueuedKey { pub epoch: u64, pub key: SecretBytes<32>, pub confirmed: bool }
impl AbsorbQueue {
    pub fn new() -> Self;
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
    pub fn push(&mut self, epoch: u64, key: SecretBytes<32>, confirmed: bool) -> Result<(), RuledFailure>; // third key: Err(R05)
    pub fn confirm(&mut self, epoch: u64);             // no-op if absent (already popped)
    pub fn oldest_confirmed(&self) -> bool;
    pub fn pop(&mut self) -> Option<(u64, SecretBytes<32>)>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RatchetEvent<'a> {
    Send,                                            // a message frame is about to be sealed (SEND)
    RxData { epoch: u32 },                           // DATA, CHUNK, ACK or fresh RESYNC accepted under `epoch`
    RxProposal { epoch: u32, x: &'a [u8; 32], absorb: bool },
}
/// Conditions read from stored state, not events (R7-33, R7-25).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RatchetCtx { pub limit: bool, pub frames_in_epoch: u16, pub rng_ok: bool }

pub enum RatchetEffect {
    SendData,                                                 // seal DATA under cs
    SendProposal { x: [u8; 32], absorb: bool },               // seal DATA_RK under cs (first or repeated)
    Stepped { next_epoch: u32, keys: EpochKeys },              // S_(c+1) computed: new chains for c+1
    Switched { cs: u32 },                                      // sending chain becomes the proposed one / cs := c+1
    Popped { braid_epoch: u64 },                              // feeds ABS(e) on the receiver side
    Deliver,
    Refuse(RefuseReason),                                     // M-10 rows and R7-33
    ShowError(ShowError),                                     // R-04 (R7-14)
    Halt(HaltCause),                                          // R-01, R-02, R-03, R-06
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RefuseReason { WaitingForPeer, RePairInPerson, NothingToSend }

/// The change, not a copy of the state (N5): fields left as they are carry `None`.
pub struct RatchetOutcome {
    pub state: Option<RatchetState>, pub cs: Option<u32>, pub rk: Option<SecretBytes<32>>,
    pub peer_x: Option<([u8; 32], bool)>, pub own: Option<Option<OwnSecret>>,   // Some(None) = erase x
    pub pop: bool,                                                              // pop the oldest queued key
    pub effects: alloc::vec::Vec<RatchetEffect>,
}

/// Pure: reads the state by shared reference and returns the change; never mutates its input;
/// draws entropy only in Turn/SEND with the cadence met (x_(c+1)).
pub fn on_event<E: Entropy>(st: &RatchetCold, queue: &AbsorbQueue, ctx: &RatchetCtx,
                            role: Role, fp_i: &Fingerprint, fp_r: &Fingerprint, th: &[u8; 32],
                            ev: RatchetEvent<'_>, rng: Option<&mut CheckedEntropy<E>>) -> Result<RatchetOutcome, CoreError>;
pub fn turn_holder(c: u32) -> Role;                                  // line 701
```

Deviations from Task 12's interface:

- **Deviation D-6.** `Ratchet::on_event(&mut self, ..)` becomes the pure `ratchet::on_event` reading the state and queue by shared reference and returning `RatchetOutcome`, a change rather than a copy; reason 1.5 (and N5: no secret is copied to build the next state). A failed commit leaves the session's state untouched because nothing was applied to it.
- **Deviation D-7.** `RatchetEvent::Limit` is removed: R7-33 makes LIMIT "a condition on the stored position, not an event"; it is `RatchetCtx::limit`.
- **Deviation D-8.** `RatchetEffect::NewEpoch(EpochKeys, u32)` becomes `Stepped` and `Switched`, because a proposer computes the keys at proposal time and switches its sending chain later (lines 727, 750). `Halt(FailureId)` becomes `Halt(HaltCause)` (1.6.5) to carry R-06.
- **Deviation D-9.** `AbsorbQueue::push` returns a result: the third key is R-05 (decision of 2026-11-20, R7-16).

#### 1.6.3 `braid/` (`mod.rs`, `auth.rs`, `sender.rs`, `receiver.rs`, `transport.rs`)

```rust
// braid/auth.rs: M2 arithmetic kept; `updated` added (deviation 5 of §10)
pub struct Authenticator { /* root key, MAC key */ }
impl Authenticator {
    pub fn init(epoch: u64, b_init: &SecretBytes<32>) -> Result<Self, CoreError>;               // kept M2 signature
    pub fn update(&mut self, epoch: u64, key: &SecretBytes<32>) -> Result<(), CoreError>;      // kept (old tests)
    pub fn updated(&self, epoch: u64, key: &SecretBytes<32>) -> Result<Authenticator, CoreError>; // into a temporary
    pub fn mac_hdr(&self, epoch: u64, header: &[u8]) -> Result<[u8; 32], CoreError>;
    pub fn mac_ct(&self, epoch: u64, ct: &[u8]) -> Result<[u8; 32], CoreError>;
    pub fn verify_hdr(&self, epoch: u64, header: &[u8], tag: &[u8]) -> Result<(), CoreError>;   // constant time
    pub fn verify_ct(&self, epoch: u64, ct: &[u8], tag: &[u8]) -> Result<(), CoreError>;
}
pub fn kdf_ok(shared: &SecretBytes<32>, epoch: u64) -> Result<SecretBytes<32>, CoreError>;      // kept
// kdf_auth, mac_msg, verify_msg stay private (`fn`, not `pub`) as in M2; moved unchanged.

// braid/mod.rs
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum ObjectKind { Hdr, Ek, Ct1, Ct2 }
pub fn object_id(epoch: u64, kind: ObjectKind) -> u16;                                         // §10.2
pub fn object_kind_of(object_id: u16) -> (u16 /* epoch mod 2^14 */, ObjectKind);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BraidState { KeysUnsampled, KeysSampled, HeaderSent, Ct1Received, EkSentCt1Received,
                      NoHeaderReceived, HeaderReceived, Ct1Sampled, Ct1Acknowledged, EkReceivedCt1Sampled, Ct2Sampled }
impl BraidState { pub fn name(self) -> &'static str; pub fn is_ek_sender(self) -> bool; }
pub fn ek_sender_of(epoch: u64) -> Role;                                                        // I in odd epochs (§10.3)

/// Cold Braid state (1.1). Not Clone.
pub struct BraidCold { pub state: BraidState, pub epoch: u64, pub auth: Authenticator, pub slots: BraidSlots }
pub struct BraidSlots { pub dk: Option<DecapsKey>, pub hdr: Option<HdrSlot>, pub ek: Option<Box<[u8; EK_VECTOR_LEN]>>,
                        pub ct1: Option<Box<[u8; CT1_OBJECT_LEN]>>, pub ct2: Option<[u8; CT2_OBJECT_LEN]>, pub encaps: Option<EncapsState> }
/// Hot Braid counters (1.1, session counters).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BraidHot { pub user_frames: u16, pub allowance_used: u16, pub refill_user_frames: u16, pub emit_index: u8 }
/// RAM.
pub struct BraidRam { pub healing_requested: bool, pub acks_owed: alloc::vec::Vec<u16>, pub transport: transport::Transport }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BraidParams { pub allowance_sender: u16, pub allowance_receiver: u16, pub cadence: u16, pub payload: usize }
impl BraidParams { pub fn for_profile(profile: &Profile, busy_mesh: bool) -> Self; }   // §10.5 table via Profile, §12

pub enum BraidEvent<'a> {
    Slot,
    Due,                                                   // evaluated, not pulsed: Session passes it while the condition holds (R7-16)
    Chunk { epoch: u64, kind: ObjectKind, outcome: transport::Pushed<'a> }, // C, C*, Late after transport (R7-18)
    Ack { epoch: u64, kind: ObjectKind },                  // A
    Absorbed { epoch: u64 },                               // ABS
}
pub enum BraidEffect {
    SendChunk { object_id: u16, index: u8 },               // the chunk to seal now (at most one per Slot)
    OweAck(u16),                                           // sealed in the emission commit
    OutputKey { epoch: u64, key: SecretBytes<32>, confirmed: bool },
    Confirm { epoch: u64 },
    EpochAdvanced { reseed: bool },                        // transitions 5 and 13; discard reassembler (§11)
    StopEmitting,
    ShowError(ShowError),                                  // R7-14
    Halt(HaltCause),                                       // B-02 to B-05, R-05
    DropB01,                                               // "Other" (line 837)
}
/// The change, not a copy (N5): `state`/`epoch`/`auth` are `None` when unchanged; `slots` lists the slots
/// set (with their new secret contents, owned) and the slots cleared; `hot` is the new counter value.
pub struct BraidOutcome {
    pub state: Option<BraidState>, pub epoch: Option<u64>, pub auth: Option<Authenticator>,
    pub set: alloc::vec::Vec<SlotValue>, pub clear: alloc::vec::Vec<SlotName>,
    pub hot: BraidHot, pub effects: alloc::vec::Vec<BraidEffect>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum SlotName { Dk, Hdr, Ek, Ct1, Ct2, Encaps }
pub enum SlotValue { Dk(DecapsKey), Hdr(HdrSlot), Ek(Box<[u8; EK_VECTOR_LEN]>), Ct1(Box<[u8; CT1_OBJECT_LEN]>), Ct2([u8; CT2_OBJECT_LEN]), Encaps(EncapsState) }

/// Pure. `queue_len` is the absorb queue's length for the R7-16 guards; the queue itself is changed
/// by `Session` from `OutputKey` and `Confirm`. Check order at a transition that appends or increments:
/// B-05, R-05, then the row guard (R7-16, R7-35).
pub fn on_event<E: Entropy>(st: &BraidCold, hot: BraidHot, ram: &BraidRam, p: &BraidParams,
                            queue_len: usize, ev: BraidEvent<'_>, rng: Option<&mut CheckedEntropy<E>>) -> Result<BraidOutcome, CoreError>;
pub fn note_user_frame_sent(hot: BraidHot, carries_user_body: bool) -> BraidHot;     // §10.5 counts
pub fn due(hot: &BraidHot, ram: &BraidRam, p: &BraidParams, st: &BraidCold) -> bool; // §10.5, R7-16
pub fn init(role: Role, b_init: SecretBytes<32>) -> Result<BraidCold, CoreError>;     // epoch 1; consumes and erases B_init

// braid/sender.rs, braid/receiver.rs: pub(crate) fn rows for the two §10.3 tables, called by on_event.

// braid/transport.rs
pub struct Transport { /* one cairn_chunk::Reassembler with max_objects = 2 (line 979); the emitting Chunker */ }
pub enum Pushed<'a> { Incomplete, Completed(&'a [u8]), Duplicate, Late }
pub enum Classified { Expected { epoch: u64, kind: ObjectKind }, LateObject { epoch: u64, kind: ObjectKind }, Other }
/// R7-18 order: C-01, C-02, C-03, C-04, C-06 (header), then state routing, then C-05, C-07 (reassembler).
pub fn check_header(chunk: &[u8]) -> Result<ChunkHeader, FailureId>;
pub fn classify(st: &BraidCold, header: &ChunkHeader) -> Classified;
impl Transport {
    pub fn new() -> Self;
    pub fn push<'a>(&'a mut self, chunk: &[u8]) -> Result<Pushed<'a>, FailureId>;   // C-05, C-07; C-08 duplicate
    pub fn discard_all(&mut self);                                                  // epoch advance, halt (line 979)
    pub fn chunk_at(&mut self, object_id: u16, object: &[u8], payload: usize, index: u8) -> Result<alloc::vec::Vec<u8>, CoreError>;
}
pub fn payload_len(profile_payload: usize, object_len: usize) -> usize;              // R7-17, line 975
```

Deviations from Task 13's interface:

- **Deviation D-10.** `Braid` with `&mut self` becomes the pure `braid::on_event`, reading `BraidCold` and `BraidRam` by shared reference and `BraidHot` by value and returning the change (`BraidOutcome`); reason 1.5 and N5. `Braid::init(role, b_init, &Profile, busy_mesh)` becomes `braid::init(role, b_init)` plus `BraidParams::for_profile`. `Braid::note_user_frame_sent(&mut self)` becomes the pure `note_user_frame_sent`; `state_name` becomes `BraidState::name`.
- **Deviation D-11.** `BraidEvent::Chunk { chunk }` carries the transport's verdict (`Pushed`) instead of the raw chunk, because R7-18 orders header checks before state routing and the reassembler after it; the transport is one module, the table rows another.
- **Deviation D-12.** `BraidEffect::SendChunk(Vec<u8>)` and `SendAck(u16)` become `SendChunk { object_id, index }` and `OweAck(u16)`: the session seals frames (it holds the entries), and ACKs are sealed in the emission commit (1.5). `Halt(FailureId)` becomes `Halt(HaltCause)` for R-05.
- **Deviation D-13.** `Authenticator::init(b_init by value)` keeps the M2 signature (`init(epoch, &b_init)`); the caller (`braid::init`) erases `B_init`. `verify_*` keep returning `Result` (M2) instead of `bool`.

#### 1.6.4 `SessionState` and the `Session` API

```rust
// session/state.rs (types only; protected after F0 Stage C)
pub struct SessionState { pub hot: HotState, pub cold: ColdState }
pub struct HotState {
    pub send: SendChain, pub send_resync: SendResync, pub send_rsk: SecretBytes<32>,
    pub proposed: Option<ProposedChain>,
    pub recv: RecvChain, pub recv_resync: RecvResync, pub recv_rsk: SecretBytes<32>,
    pub others: alloc::vec::Vec<OtherRecvChain>,        // at most 2
    pub counters: SessionCounters,
    pub skipped: Skipped,
}
pub struct ProposedChain { pub epoch: u32, pub chain_key: SecretBytes<32>, pub rsk: SecretBytes<32> }
pub struct OtherRecvChain { pub role: ChainRole, pub chain: RecvChain, pub resync: Option<(RecvResync, SecretBytes<32>)> /* ahead only */ }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum ChainRole { Retained, Ahead }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]   // no Default (N13): `halted` is set only by the constructors and the decoder
pub struct SessionCounters { pub halted: bool, pub cadence_a: u16, pub retention: u16, pub braid: BraidHot }
pub struct ColdState { pub role: Role, pub th: [u8; 32], pub fp_i: Fingerprint, pub fp_r: Fingerprint,
                       pub ratchet: Option<RatchetCold>, pub queue: AbsorbQueue, pub braid: Option<BraidCold> }
```

`ratchet: None` and `braid: None` exist only for sessions made by the legacy constructors (1.9). Braid slots required per state, checked by the decoder: KeysUnsampled none; KeysSampled dk, hdr, ek; HeaderSent dk, ek; Ct1Received dk, ek, ct1; EkSentCt1Received dk, ct1; NoHeaderReceived none; HeaderReceived hdr (header); Ct1Sampled hdr, encaps, ct1; Ct1Acknowledged hdr, encaps; EkReceivedCt1Sampled hdr, encaps, ct1, ek; Ct2Sampled ct2. The worker may narrow a state's set only through the M5 oracle reviewer.

```rust
// session.rs, new public API
pub struct FullSeed { pub role: Role, pub s0: SecretBytes<32>, pub th: [u8; 32], pub fp_i: Fingerprint, pub fp_r: Fingerprint,
                      pub x0_public: [u8; 32], pub x0_secret: Option<SecretBytes<32>> /* R only */, pub b_init: SecretBytes<32> }
impl Session {
    pub fn establish_full<M: Medium, E: Entropy>(store: &mut Store<M>, index: u8, peer: Fingerprint, seed: FullSeed,
        profile: Profile, busy_mesh: bool, rng: &mut CheckedEntropy<E>) -> Result<Session, CoreError>;
    pub fn load<M: Medium, E: Entropy>(store: &mut Store<M>, index: u8, profile: Profile, busy_mesh: bool,
        audit: &mut dyn Audit, rng: Option<&mut CheckedEntropy<E>>) -> Result<(Session, Released), CoreError>;
        // F0: seals nothing; CappedAtLoad, HaltedAtLoad. M3: G8 boot RESYNC. Refuses an out-of-service index alone (1.4a).
        // `rng` is never drawn from by an ordinary commit; it gives `E` a value (Section 8 item 2).
    pub fn send_message<M: Medium, E: Entropy>(&mut self, store: &mut Store<M>, body: &[u8], monotonic_ms: u64,
        audit: &mut dyn Audit, rng: Option<&mut CheckedEntropy<E>>) -> Result<Released, CoreError>;
    pub fn on_frame<M: Medium, E: Entropy>(&mut self, store: &mut Store<M>, frame: &[u8], monotonic_ms: u64,
        audit: &mut dyn Audit, rng: Option<&mut CheckedEntropy<E>>) -> Result<Released, CoreError>;
    pub fn on_slot<M: Medium, E: Entropy>(&mut self, store: &mut Store<M>, monotonic_ms: u64,
        audit: &mut dyn Audit, rng: Option<&mut CheckedEntropy<E>>) -> Result<Released, CoreError>;
    pub fn poll<M: Medium, E: Entropy>(&mut self, store: &mut Store<M>, monotonic_ms: u64,
        audit: &mut dyn Audit, rng: Option<&mut CheckedEntropy<E>>) -> Result<Released, CoreError>; // owed RESYNCs, capped retransmission
    pub fn request_healing(&mut self);                                                  // RAM DUE (R7-16)
    pub fn view(&self) -> SessionView;
    pub fn tags(&self) -> alloc::vec::Vec<[u8; 4]>;          // empty when halted or lost (R7-26 (iv))
    pub fn encode_state(&self) -> Result<(Zeroizing<Vec<u8>>, Zeroizing<Vec<u8>>), CoreError>; // the records the store must hold now
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SessionView { pub halted: bool,
                         pub capped: bool,   // authoritative cap level (R7-37): send_lease >= A + 240, from stored state
                         pub limit: bool,    // authoritative LIMIT refusal level (R7-33), from stored state: true iff a SEND now would be refused for LIMIT, that is, the next message entry is at or past block 2^19 - 1 and either the ratchet is Wait, or no entry of block 2^19 - 1 remains; false in Turn and in Proposing while entries of that block remain, where a SEND is the proposal or repeats it
                         pub ratchet: Option<RatchetState>,
                         pub cs: u32, pub braid: Option<(BraidState, u64)>, pub queue_len: u8 }  // queue_len: the absorb queue, not messages
```

`encode_state` is the seam for "RAM equals store": on a running store a test compares `encode_state()` with the plaintexts `store.load_session(index)` returns; after a failed commit the store is stopped, so the test reboots, boots, `load`s, and compares the loaded session's `encode_state()` with the expected one of the two states (B6, 1.4a). `Session::view` is how a conformance test reads state without the codec.

#### 1.6.5 Errors

`FailureId` keeps exactly the §13 list (the M2 unit `m2-failure-ids-equal-table` pins it to the frozen table). The ruled rows R-05 (2026-11-20) and R-06 (R7-12) are not in the frozen file, so they are not `FailureId` variants:

```rust
// error.rs, added
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum RuledFailure { R05, R06 }
#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum HaltCause { Table(FailureId), Ruled(RuledFailure) }
// CoreError gains two variants:
//   HaltedBy(HaltCause)   // the halting event's own result; later events get Halted
//   EpochLimit            // R7-12: the turn holder's SEND at c = 2^32 - 1 that cannot be sent; no state change
```

There is no alias for `HaltCause` (Q-6, controller's ruling: `HaltCause::Ruled(RuledFailure::{R05, R06})`, no `FailureIdOrRuling`). `AbsorbQueue::push` returns `Result<(), RuledFailure>`; the session turns `Err(R05)` into `HaltCause::Ruled(RuledFailure::R05)`.

**Deviation D-14.** A halting event returns `Err(CoreError::HaltedBy(cause))`; every later call returns `Err(CoreError::Halted)`. M2 code returned `Reject(FailureId)` for R-0x halts; the M2 tests that observe a halt (`f6_a_halted_or_lost_session_accepts_nothing_and_changes_nothing`, `e8_halted_session_accepts_nothing`) set the status through `set_status` and expect `Halted`, which is unchanged. **Settled (Q-6):** R-05 and R-06 stay out of `FailureId` until a specification revision adds the rows; the move is then a rename by the controller.

### 1.7 How the three machines compose

Events each machine consumes and what it emits:

| Machine | Consumes | Emits |
|---|---|---|
| resync sender (`resync::decide`, `gate`) | load, block start of a message frame, accepted fresh RESYNC (A test, rule (f), (g), G11), accepted frame advancing b of the acknowledged chain (rule (c)), poll | `MessageGate`, `ResyncDecision` |
| resync receiver (`resync::on_resync`, `on_message_frame`, `WindowTags`) | frame opened by a resync entry; accepted message frame; b or r changed | `ResyncReceipt`, new `RecvResync`, M-07 |
| ratchet (`ratchet::on_event`) | `Send`, `RxData { epoch }`, `RxProposal { epoch, x, absorb }`, with `RatchetCtx` | `SendData`, `SendProposal`, `Stepped`, `Switched`, `Popped`, `Deliver`, `Refuse`, `ShowError`, `Halt` |
| Braid (`braid::on_event`) | `Slot`, `Due`, `Chunk`, `Ack`, `Absorbed` | `SendChunk`, `OweAck`, `OutputKey`, `Confirm`, `EpochAdvanced`, `StopEmitting`, `ShowError`, `Halt`, `DropB01` |

Order of evaluation on **send** (`send_message`), all inside one planning call, then one commit:

1. Status: halted (stored or in RAM) or lost: `Err(Halted)`; Pending: `Err(Pending)` (line 566).
2. Body: empty is `BodyEmpty`; longer than the uniform limit of R7-11 (frame limit minus 54, in every state) is `BodyTooLong`; no state change. This applies from F0, in `send_message` and in the legacy `send` alike (**Deviation D-16** from M2's frame minus 21); `e15_body_length_boundary` and `v01_frame_exactly_at_the_profile_limit_is_sent_and_accepted` are retired in C0 (1.9).
3. `resync::gate` from stored state: `Capped` returns `Err(CoreError::Capped)`, which the caller shows as "waiting for peer", with no state change (G2, R7-37); `Limit` lets only a proposal through (R7-33); `Spent` is `Err(Reject(M10))`.
4. `ratchet::on_event(Send)` with `RatchetCtx { limit, frames_in_epoch: counters.cadence_a, rng_ok: rng.is_some() }`: `SendData`, or `SendProposal` (Turn with cadence met: draws `x_(c+1)`, computes `S_(c+1)`, pops the queue if absorb; `Stepped` gives the proposed sending chain and the ahead receive chain), or `Refuse`, or `ShowError(RatchetRngFailed)` with `SendData` (R-04), or at LIMIT with RNG failed nothing (R7-33). A SEND never yields `Switched` (only a received frame switches the sending chain), so the gate of step 3 stays valid for this call (N11; unit `m4-send-never-switches`).
5. If the message entry starts a block: `resync::decide(BlockStart)` with the rules owed (boot due, rule (b) if not heard since the previous block began and the block is not 0, rule (d) if I's epoch-0 chain has sealed nothing, owed (g)); `Fresh { block, .. }` makes the session skip to `block` (G5), seal the RESYNC under the `RSK` of the sending chain's epoch (G14) and apply `resync::sealed` with `send_lease = block + 1`.
6. Seal the message frame (DATA or DATA_RK); `resync::message_sealed`; `cadence_a + 1`; `braid::note_user_frame_sent`.
7. `commit_and_release` (cold if step 4 changed the ratchet or the queue). Released: `[resync?, message]`.

Order of evaluation on **receive** (`on_frame`), G13 extended to the ratchet and the Braid:

1. M-01, M-02; lookup over held tags of this session (none if halted or lost, R7-26 (iv): M-03, no AEAD trial); at most 4 trials in table order (R7-27); M-04 keeps the entries and commits nothing.
2. Source fit, M-05: consume the entry (message entry erased; resync entry: `on_resync_entry_dropped`), receipt commit, done.
3. Parse, M-06: as 2.
4. Resync entry, not kept: `resync::on_resync` R7-08 checks; M-07 consumes as 2. Kept entry: `ReopenedKept`, skip to step 8 with rule (f) only (no heard, no limiter reset, no A test), then steps 11 and 12 (N7).
5. Ratchet: `RxData { epoch }` or `RxProposal { epoch, x, absorb }` where `epoch` is the epoch of the chain whose entry opened the frame. A `Halt` consumes the entry, stores Halted, receipt commit, `Err(HaltedBy)`; nothing else of steps 6 to 10 is applied. `Stepped` adds the ahead chain (and erases `RK_c`, `x_c`, the popped key); `Switched` replaces the sending chain: `resync::chain_replaced` (A = 0, G14), RAM boot-due cleared for the old chain (G8), cadence (a) count zero (R7-25).
6. Receive chains (R7-07): take the entry or jump (line 605); a first frame in an epoch above the current makes it current, the one below retained (its `RSK`, r, k erased, G14), older chains and their skipped rows erased; retention count; the 64th accepted frame or a step erases the retained chain.
7. Resync receiver: r and k for a fresh RESYNC; `on_message_frame` for a message frame (G12); window tags rebuilt in RAM if b or r changed.
8. Resync sender: the A test of line 605 against the sending epoch as it is after step 5 (G13); heard := true; the limiter reset (any authenticated frame other than a reopened kept RESYNC, line 606); owed rules: (c) on the acknowledged chain (G10), (f) for a flagged RESYNC (G9; through the limiter for a kept one), (g) and G11. "Rule (c) owed" is not held only in RAM: it is recomputed from the stored b of the acknowledged chain and the stored report position of F (or of the chain's last sealed RESYNC) at `load` and at each `poll`, so a reboot between the receipt and the emission does not lose it (N10; unit `m3-rule-c-survives-reboot`).
9. Braid (CHUNK or ACK): `transport::check_header` (C-01 to C-04, C-06), `classify` against the Braid state (B-01 for Other, not pushed), `Transport::push` for an expected chunk (C-05, C-07, C-08 duplicate), Late re-ACK rows; `braid::on_event`. `OutputKey` is pushed to the absorb queue (R-05 if a third, checked before any other effect, R7-35), `Confirm` confirms, `EpochAdvanced` discards the reassembler and marks the commit as reseeding. For a DATA_RK accepted in step 5 whose `Popped { braid_epoch }` names an epoch e, `braid::on_event(Absorbed { epoch: e })` (routed only in Ct2Sampled, line 837); the queue entry is already popped, so its confirmation is a no-op (`AbsorbQueue::confirm` of an absent epoch). A `Halt` here (B-0x, R-05) discards every effect of steps 5 to 8: the receipt commit holds the state before the frame, the consumed entry and halted = 1 (R7-26 (i)), and R7-35's order decides which halt is reported (N8; unit `m5-halt-discards-earlier-steps`). **DUE** is evaluated at the start of every `on_slot` (which has the RNG) while its condition holds (§10.5 cadence, or the RAM user request of `request_healing`); `send_message`, `on_frame` and `poll` do not evaluate it (N9; unit `m5-due-evaluated-at-slot`).
10. `Notice::PromoteToPaired` if the session was Pending (line 579).
11. Receipt commit; body released (DATA, DATA_RK with a body).
12. Obligations (ACKs, RESYNC under (c), (f), (g)): the emission commit, sealing each frame with the same gate and block-start rules as `send_message` steps 3 and 5, evaluated against the sending chain as it is after the receipt commit, so after a `Switched` of step 5 (N11) (a capped party seals no ACK, an obligation it cannot seal stays owed in RAM). If the emission commit fails, the body of step 11 is still released (1.5, B1).

How an epoch change reaches resync state (R7-05, R7-06): only through `Stepped` and `Switched` in step 5 of either path, which `session/compose.rs` turns into G14 erasures in the same commit: a replaced sending chain takes its `RSK`, a, F, m and A with it and the new one starts with `resync::chain_replaced()`; a chain becoming retained loses `RSK`, r, k and its window; an ahead chain gets `RSK`, r = k = 0 and a window built at load or at the commit. The report (G1) is recomputed from the receive chains after every commit, never stored.

How the absorb queue is shared (R7-16): it lives in `ColdState.queue`. The ratchet receives it by value and returns it (pop at proposal and at acceptance, line 723). The Braid never receives it; it reads `queue_len` for the DUE guard and the HeaderReceived/SLOT guard, and its `OutputKey` and `Confirm` effects are applied by `session/compose.rs`. Within one event the ratchet runs first (step 5), the Braid after (step 9), so a key absorbed and confirmed by the same frame is popped before its confirmation, and the guards read the length after the pop.

How a halt becomes permanent (R7-26): `SessionCounters::halted` is a stored hot byte; the decoder accepts 0 or 1; no function writes `false` after `true` (a source-scan unit checks that the only assignment of `halted = false` is in the constructors and the decoder, and `SessionCounters` has no `Default`); `Session::load` of a halted record yields a session whose `tags()` is empty, whose `Released` carries `HaltedAtLoad`, and whose every entry point returns `Err(Halted)`; a failed halting commit sets the RAM flag and the store is stopped (`Store::poisoned`, 1.4a); after the next boot, for a failure before the hot record of §8 commit step 3 was complete, the frame's entry is still held and the session is not halted (R7-26 (iii)), and for a later failure point the session loads halted (B6).

### 1.8 What is kept, replaced or deleted, and how kept code is protected

| Code | Decision | Protection, written before any change |
|---|---|---|
| `frame.rs` seal/open, `Plain`, `source_fits` | keep | M2 conformance and core tests (unchanged) |
| `chain.rs`, `chain/recv.rs`, `skipped.rs` | keep; add `RecvChain::stored_count`, eviction across a retained chain (M4) | M2 tests; `epoch0.rs::skipped_evicts_lowest_counter_of_oldest_epoch` |
| `combine.rs`, `labels.rs`, `fastlink.rs`, `profile.rs` | keep | M2 tests |
| `ratchet::epoch_keys`, `ratchet::step` | keep, unchanged code | `f0-pin-epoch-keys`, `f0-pin-step` (Section 4.1): outputs recomputed in the test from `hkdf_expand_sha256`, `combine` and the labels read through `spec::labels`, never from the code under test; and the M4 reviewer's `e12_three_steps_agree_with_absorption` ported as `f0-pin-three-steps` |
| `resync::resync_entry`, `block_to_announce` | keep, unchanged | `f0-pin-resync-entry` (recomputed from line 595), `kept_derivations.rs::m3_entry_derivation`, `m3_never_announces_block_zero_and_mid_block_skips` (kept, 1.9) |
| `ReplyLimiter` | type moved to the R7-24 layout in F0 Stage A; M2 method bodies in `resync/sender.rs` for F0; R7-24 behaviour in `resync/sender.rs` (M3) | `kept_derivations.rs::m3_limiter_schedule_anomalies_and_reset` (passes from F0 Stage B on and must pass after M3), `m3-limiter-schedule`, `m3-timer-anomalies`, `m3-timer-two-backward-steps` |
| `braid.rs` `Authenticator`, `kdf_ok`, `kdf_auth`, `mac_msg` | keep, moved to `braid/auth.rs` by `git mv` in F0 Stage A | `f0-pin-authenticator`, `f0-pin-kdf-ok`: the values the M5 reviewer verified with independent Python (`m5_braid_review.md`, `e19_print_authenticator_values`), recomputed in the test from HMAC and HKDF primitives and the info strings of the Braid text pinned by R7-28 |
| `session.rs`, `session/receive.rs` | replace internals (1.4, 1.5); keep public legacy signatures (1.9) | every non-retired M2 test |
| `codec.rs` | replace (version 2) | F0 codec units |
| `resync.rs` `ResyncSend`, `ResyncWindow`, `ResyncAccept`, `ResyncRule` (old) | moved verbatim to `resync/legacy.rs` in F0 Stage A (B4), driving F0's session; replaced and deleted by M3 | the non-retired M2 tests until M3; retired tests (1.9) |
| `ratchet.rs` `Ratchet`, `RatchetEvent`, `RatchetEffect`, `AbsorbQueue` (old) | moved verbatim to `ratchet/legacy.rs` in F0 Stage A (B4); replaced and deleted by M4 | the non-retired M2 tests until M4; retired tests (1.9) |
| `braid_machine.rs`, `braid::lossless_epoch` | delete (M5-F18, M5-F19: test helper exported from the library) | retired tests (1.9) |
| `node.rs` (`wrap` only) | keep | unchanged |

The pin units of the foundation are written, reviewed and green on the unchanged M2 code before the F0 worker starts (Section 2, Stage B for F0 differs: the pin units must be green at Stage B, every other unit red). A pin unit that turns red at any later stage stops the stage.

### 1.9 Legacy adapters and the tests the rebuild retires

The M2 public API stays, as thin adapters over the new one, so that the verified M2 tests keep running:

| Legacy | Becomes | Difference from the new API |
|---|---|---|
| `Session::establish(store, index, peer, SessionSeed, profile, rng)` | creates a session with `ratchet: None`, `braid: None` | no step, no Braid; resync active |
| `Session::establish_ratcheted(.., x0_public, x0)` | `ratchet: Some`, `braid: None` | no Braid |
| `Session::reload(&store, index, profile)` | decode only (it has `&Store`, so it cannot commit) | the boot RESYNC stays due in RAM until `take_resync` (M2 behaviour; from M3 `load` seals it, G8; in F0 neither `load` nor `reload` seals anything) |
| `Session::send(store, body, audit, reseed)` | `send_message` without step 5 of 1.7 (F0); from M3 as Q-17 says | seals only the message frame; RESYNC rules are evaluated only by `take_resync`; the body limit of R7-11 applies (D-16) |
| `Session::recv(store, frame, audit, reseed)` | `on_frame` without step 12 | returns the body; obligations stay owed for `take_resync` |
| `Session::take_resync(store, audit)` | `poll` limited to RESYNC | unchanged meaning: "a RESYNC the rules require, committed before it is returned" |
| `tick`, `diagnostics`, `set_status`, `expands` | unchanged | |

Production code (Task 15's `Node`) uses only the new API; the legacy constructors are documented as test entry points, and Section 6, Q-4, asks whether to remove them at Task 19.

Tests that pin replaced code or the version-1 byte layout cannot pass after the rebuild; the Phase 1 plan forbids editing them, so the controller retires them in one recorded commit before F0 Stage A (task C0). **Settled (Q-2, controller's ruling):** retirement in C0 with the review's corrections (B8), the list re-derived on P0's merged tree including `conformance/tests`. Each is mapped to the unit that keeps its property. The table below is the list as derived on `work/phase1-rebuild`; C0 re-runs the scan of the last paragraph on P0's tree and adds any test it finds, which the controller reviews before the commit.

| File | Test | Why it cannot pass | Property kept by |
|---|---|---|---|
| `crates/cairn-core/tests/m2_send_and_state.rs` | `f10_impossible_hot_records_are_refused` | asserts version 2 is refused; receive-chain offsets of version 1 | `f0-hot-v2-strict` |
| same | `f10_impossible_cold_records_are_refused` | asserts version 2 is refused; version-1 cold layout | `f0-cold-v2-strict` |
| same | `the_fullest_hot_record_is_within_the_bound` | version-1 length formula | `f0-hot-bound-fullest` |
| `crates/cairn-core/tests/resync.rs` | `m3_send_cap_and_fresh_headroom`, `m3_rules_boot_quiet_stale_hello_capped_reply_behind`, `m3_window_bounds_kept_entry_and_older_finds_nothing` | old `ResyncSend`, `ResyncWindow` API | M3 units `m3-send-cap`, `m3-fresh-resync-headroom`, rule units (a) to (g), `m3-window-bounds`, `m3-kept-entry-reopens-and-changes-nothing` |
| same | `m3_boot_resync_and_bad_epoch_is_m07` | uses the old window; its M-07 case keeps its meaning | `m3-s13-m-07`, `m3-boot-resync-sealed-at-load` |
| `crates/cairn-core/tests/review_m2_fix.rs` | `v04_cap_boundary_follows_the_acknowledged_block`, and `ResyncSend` in the `use` list of line 21 | old `ResyncSend` | `m3-capped-is-derived-from-stored-state` |
| `crates/cairn-core/tests/ratchet.rs` | every test except `m4_step_matches_combine_and_five_derivations` and `session_proposes_on_the_33rd_frame_and_the_peer_reads_it` | old `Ratchet`, `RatchetEvent`, `AbsorbQueue` API | M4 table and rule units |
| `crates/cairn-core/tests/braid.rs` | both tests | `braid_machine`, `lossless_epoch` | `m5-one-epoch-lossless`, `m5-s13-b-02` |
| `crates/cairn-core/tests/review_m2.rs` | `e15_body_length_boundary` | sender limit frame − 21 overruled by R7-11 (frame − 54) | `f0-epoch0-send-body-limit`, `m2-receiver-accepts-data-body-to-frame-limit`, `m4-body-limit-is-uniform`, `m4-long-body-refused-without-state-change` |
| `crates/cairn-core/tests/review_m2_fix.rs` | `v01_frame_exactly_at_the_profile_limit_is_sent_and_accepted` | as `e15` | as `e15`; its "one byte over, no lookup" half is kept by `m2-s13-m-01` |
| `conformance/tests/m2_constants.rs` | in `m2_window_and_cap_constants_equal_the_specification`, the lines that use `ResyncSend` (the cap check at lines 362 to 365) and `ResyncSend` in the `use` list of line 12; the rest of the function stays | old `ResyncSend` API | `m3-send-cap`, with the cap read through `spec` |

Kept in those files, moved verbatim by the controller into `crates/cairn-core/tests/kept_derivations.rs` when the rest of the file is retired: `resync.rs::m3_entry_derivation`, `m3_never_announces_block_zero_and_mid_block_skips`, `m3_limiter_schedule_anomalies_and_reset`, `ratchet.rs::m4_step_matches_combine_and_five_derivations`, `ratchet.rs::session_proposes_on_the_33rd_frame_and_the_peer_reads_it` (it uses only `establish_ratcheted`, `send` and `recv`, which stay), and the `SeqEntropy` helpers they use. Retired test bodies are kept for the record in `stages/03_verify/output/experiments/retired_by_rebuild_2026-11-21.rs`, which no target builds.

The static scan behind this table, run on P0's merged tree over `crates/cairn-core/tests/*.rs` and `conformance/tests/**/*.rs`, searches every `#[test]` function for version-1 offsets, `with_skipped`, `put_hot`, `hot_with_spent_block`, the old resync, ratchet and Braid types, `max_frame - 21` sent through `send`, and every `use` of a type this plan makes `pub(crate)` (`ResyncSend`, `ResyncWindow`, `ResyncAccept`, `ResyncRule`, `Ratchet`, `RatchetEvent`, `RatchetEffect`, the old `AbsorbQueue` API); it found the tests above. The remaining users of version-1 helpers (`f3_the_cap_is_block_240_and_a_refusal_changes_nothing`, `m10_a_spent_chain_refuses_to_send_and_changes_nothing`, `m04_the_session_tries_four_keeps_every_entry_and_counts`, `v08_message_and_resync_candidates_share_four_trials`, `e10_decode_hot_rejects_trailing_bytes_and_bad_counts`, `e19_decode_hot_with_impossible_block_does_not_panic_later`) patch only the sending-chain prefix or append skipped rows at the end, which the layout of 1.1 keeps byte-compatible, so they must still pass. Any other M2 test that fails during the rebuild is a stop ("Blocked: needs a human"), never a retirement by the worker.

### 1.10 Deviations, in one list

| Id | From | To | Reason |
|---|---|---|---|
| D-1 | sans-I/O rule: only `node.rs` touches the store | `session/commit.rs` also does, through one function | 1.4 |
| D-2, D-3, D-4, D-5 | Task 11 `ResyncSend`, `ResyncWindow`, `ResyncAccept`, queue | pure functions, `WindowHit`, `ResyncParams` seam, no queue (R7-37) | 1.6.1 |
| D-6, D-7, D-8, D-9 | Task 12 `Ratchet::on_event(&mut self)`, `Limit` event, `NewEpoch`, infallible `push` | pure `on_event`, `RatchetCtx::limit` (R7-33), `Stepped`/`Switched`, `push` returns R-05 | 1.6.2 |
| D-10 to D-13 | Task 13 `Braid` methods, raw chunk events, frame-carrying effects, `init(b_init by value)` | pure `on_event`, transport verdicts (R7-18), `SendChunk { id, index }`/`OweAck`, M2 `init` | 1.6.3 |
| D-14 | `Halt(FailureId)` | `HaltCause`, `CoreError::HaltedBy` (R-05, R-06) | 1.6.5 |
| D-15 | notices for halts and the cap (Phase 1 plan Task 15 `Output::Status`) | errors (`Capped`, `Reject(M10)`, `HaltedBy`, `Halted`, `EpochLimit`) mapped by the caller; notices only inside `Ok` | 1.5 return rule |
| D-16 | M2 sender body limit frame − 21 | frame − 54 in every state, from F0 (R7-11) | 1.7 send step 2 |

## 2. The oracle-first procedure (stages A to F, without the loop runner)

The Phase 1 plan's milestone procedure (section "Milestone procedure (Tasks 9 to 15)") applies with the changes below. The loop runner (`scripts/loop_runner.py`) is not used: Stage D is one worker session judged by hash comparison and the controller's gate runs. The checklist format stays the runner's (`scripts/loop_state.py`, `load_checklist`), so `make conformance-list`, `make conformance` and `make conformance-done` work unchanged.

Per milestone `<m>` (`f0`, `m3`, `m4`, `m5`): branch `rebuild/<m>-oracle` for stages A to C, `rebuild/<m>-impl` for stage D, cut as Section 5.1 says (F0's from `rebuild/base`; the later oracle branches from `ORACLE_f0`, frozen on top of the landed predecessor). State lives in `stages/02_build/loop/<m>/`: `rules.tsv`, `checklist.json`, `oracle_files.txt`, `oracle.sha256`, `progress.md`, `gaming_checks.txt`.

### Stage A: skeleton, tests and checklist (oracle author, Opus, does not implement)

The oracle author reads: the specification lines cited by every unit of its milestone (Section 4), the rulings cited, Section 1 of this plan, and the Phase 1 plan's skeleton rules (Step A, rules 1 to 4). It writes, on `rebuild/<m>-oracle`:

1. **F0 only: the skeleton.** Every type of 1.6 with its derives and no behaviour, in the type-definition files of 1.6 (these become protected); every new function with the signature of 1.6 and the body `Err(CoreError::NotImplemented)` (a function that cannot return `Result` returns a value documented as a placeholder in the same file, and the oracle reviewer lists each such function); the `mod` lines and re-exports in `crates/cairn-core/src/lib.rs`; `git mv crates/cairn-core/src/braid.rs crates/cairn-core/src/braid/auth.rs`; the legacy move of 1.6 (B4: the M2 resync and ratchet types into `resync/legacy.rs` and `ratchet/legacy.rs`, `pub(crate)`, their `lib.rs` re-exports removed) and M2's `ReplyLimiter` method bodies into `resync/sender.rs` (B9); the cargo feature `test-hooks` in `crates/cairn-core/Cargo.toml` (`[features] test-hooks = []` with the comment `# conformance only; never enabled by a product crate`, enabled only by `conformance/Cargo.toml`'s dependency on `cairn-core`; settled by the controller under Q-7), with the two hooks of 4.1, each carrying the doc comment "conformance only; never enabled by a product crate" (N27). After the move, Stage B's `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked` must pass, which proves the move changed no behaviour the M2 tests see. M3, M4 and M5 oracle authors write no skeleton: F0's skeleton already holds every interface of 1.6, which is what lets their Stage A run while an earlier milestone is in Stage D. A milestone whose oracle author needs an interface change stops and asks the controller; the change is made on `rebuild/base` by the controller and both milestones' oracle reviewers re-check.
2. **The tests.** `conformance/tests/<m>.rs` holds only one-line root `#[test]` wrappers (`#[test] fn <unit_snake>() { <m>::<file>::<unit_snake>() }`), and `conformance/tests/<m>/*.rs` the bodies as `pub fn`, grouped by the files named in Section 4 (the layout rule of Phase 1 plan Task 8). Constants come from `conformance/src/spec.rs` readers (`frame_total`, `frame_fields`, `labels`, `failure_ids`, `state_rows`, `table_after`, `suite_sizes`) or from `cairn_primitives` size constants that line 687 cites; a number typed into a test is allowed only for this plan's own decisions (record layout offsets of 1.1, the scaled constants of R7-02) and carries a comment naming the plan section. Tests call no macro exported by a crate under test.
3. **New reader functions**, if a unit needs one, in `conformance/src/spec.rs`, each with a test in `conformance/tests/spec_reader.rs` that reads the frozen file. F0 adds `spec::record_bounds() -> RecordBounds { hot_total, send_chain, recv_chain, skipped_row, status }`, parsed from the "Record size bound" bullet of §8 (line 687), and `spec::braid_last_index() -> u8`, parsed from line 908 (used by M5). Only the F0 oracle author edits `conformance/src/spec.rs` and `conformance/tests/spec_reader.rs` (protected paths: `conformance/**` in `stages/02_build/loop/protected_paths.txt`; the controller's Q-7 ruling authorises these two edits and `conformance/Cargo.toml`'s dependency line for F0 Stage A); a later oracle author who needs another reader stops and asks the controller, who adds it on `rebuild/base` (so that three oracle branches never edit one file).
4. **The checklist.** `stages/02_build/loop/<m>/rules.tsv` holds one line per rule unit, `id<TAB>spec reference<TAB>comma-separated dependency ids`. Then `python3.11 scripts/gen_checklist.py <m> --baseline <the rebuild/base commit the oracle branch was cut from> --rules stages/02_build/loop/<m>/rules.tsv > stages/02_build/loop/<m>/checklist.json`. Table units (state rows, §13 rows) come from the generator, rule units from the file. For `f0`, `scripts/gen_checklist.py` accepts the id only after task C0's one-line change (`"f0": []` in `FAILURE_SELECT`). **Moved units (Q-14, settled):** a unit this plan moves to another milestone keeps its ruling-given id, and its `rules.tsv` spec-reference column names the ruling and the Part it came from (for example `R7-31 (rulings Part 3, moved to M4)`), so that the Stage C reviewers can check every Part 3, 4 and 5 unit across the four checklists.
5. **`oracle_files.txt`**: every path the oracle author wrote or changed, one per line: `conformance/tests/<m>.rs`, every file under `conformance/tests/<m>/`, the reader and reader-test files if changed, `stages/02_build/loop/<m>/rules.tsv`, and for F0 every type-definition file, `crates/cairn-core/src/lib.rs`, `crates/cairn-core/src/braid/auth.rs`, `crates/cairn-core/Cargo.toml`, `conformance/Cargo.toml`. `checklist.json` is **not** in it, because Stage F edits its `status` fields (N16); its frozen content is checked by gaming check 1b instead. The `legacy.rs` files are not in it (1.6). Nor is `conformance/tests/m2_heap_scan.rs`, to which the F0 and M3 oracle authors each add one test (4.1, 4.2): it is shared by two milestones, so a per-milestone hash would break at M3; it is already a protected path, no Stage D worker's mutable paths include it (check 2), and the controller reviews each addition.

A unit's test asserts exactly what its line in Section 4 says, cites the specification line or ruling in a doc comment, and for every reject or drop also asserts that `Session::encode_state()` is unchanged (reject) or equals the "consumed" state of the Section 4 conventions (drop), and that nothing was released.

### Stage B: red

On the oracle branch, a Sonnet task runs and records in `stages/02_build/loop/<m>/progress.md`:

- `make verify` exits 0.
- `make conformance-list MILESTONE=<m>` classifies every unit `not-implemented` or `fail` (F0: every unit except the pin units, which are `pass`; a pin unit that does not pass is an oracle defect). `scripts/conformance_done.py` (`_classify`) prints `not-implemented` only when the failure output contains `NotImplemented`; a session-level unit that runs through paths an earlier milestone implemented fails by assertion and is classified `fail` (N15). For every unit classified `fail`, `progress.md` records its first failure line, and the oracle reviewer confirms that the line names behaviour the milestone has still to build. A unit classified `pass` at Stage B is allowed only where `progress.md` names it and the oracle reviewer confirms that an earlier milestone legitimately satisfies it (5.1).
- `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked` exits 0 (no M2 test broken by the skeleton or the legacy move; F0 only).
- `make conformance-done` exits 0 (earlier milestones unaffected).
- The wall time of `make conformance MILESTONE=<m>` and of `make conformance-done` is recorded (N25; budget below).

### Stage C: oracle review (Opus, separate session, not the author)

The reviewer gets the specification, the rulings, this plan and the oracle branch, and nothing of the author's session. For each unit it checks: the test asserts the unit's line in Section 4 and the cited specification text; the test would reject at least one plausible wrong implementation, which the reviewer names in one line per unit in its report; the test cannot pass against the skeleton; no constant is typed without a reader or a plan-section comment; the four skeleton rules hold. For each milestone the reviewer also checks the controls of Section 4 (the liveness controls of M3, the halt-order controls of M5) fail as required, and that every unit of the rulings Part the milestone covers appears in exactly one of the four checklists with its ruling id, or is named as left to Task 15 (Q-14). The F0 reviewer also checks that the frozen `CoreError::Capped`, `Notice::{CapReleased, CappedAtLoad}`, `SessionView::{capped, limit}` and their doc comments state the semantics of 1.5 ("The cap and LIMIT as levels") as the R7-37 review fixed them, that no type or field holds a message, and that the hot layout carries no queue (N26; the review is done, 5.1 row 3a, so this check waits on nothing). Output: `stages/03_verify/output/rebuild_<m>_oracle_review.md`, PASS or a numbered list; the author fixes and the same reviewer re-reviews.

After PASS the controller (a Sonnet task runs the commands, the controller commits) freezes the oracle:

```sh
shasum -a 256 $(cat stages/02_build/loop/<m>/oracle_files.txt) > stages/02_build/loop/<m>/oracle.sha256
git add stages/02_build/loop/<m>/oracle.sha256 stages/02_build/loop/<m>/checklist.json $(cat stages/02_build/loop/<m>/oracle_files.txt)
git commit -m "oracle(<m>): frozen after review"    # explicit files only
```

That commit's SHA is **`ORACLE_<m>`**, recorded in the session log and in `stages/02_build/loop/<m>/progress.md`. The paths in `oracle_files.txt` are then added to `stages/02_build/loop/protected_paths.txt` by the controller (the file is protected; the change is the controller's). From the landing of F0, `resync/legacy.rs` and `ratchet/legacy.rs` are listed in `stages/02_build/loop/protected_paths.txt` for M3 and M4. Gaming check 2 for M3 and M4b allows only their deletion (a `D` status in `git diff --name-status`), never a modification.

### Stage D: implementation (one worker; Opus, because every milestone here is security-sensitive state-machine code)

The worker starts on `rebuild/<m>-impl` cut from `ORACLE_<m>`. Its brief gives: the milestone's mutable paths (Section 5, ownership table); the unit order (the checklist's dependency order); the rule that it may not edit, rename or delete any path in `oracle_files.txt`, any existing test file, any `Cargo.toml` or `Cargo.lock`, anything under `scripts/`, `docs/`, `conformance/` or `stages/` other than its own `progress.md`; the stop rules below; the commands it runs before each commit: `make verify`, `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked`, `make conformance-list MILESTONE=<m>`.

Stop rules, each ending the stage as "Blocked: needs a human" with `BLOCKED.md` at the repository root of the branch naming the unit, the command and the first error line: a needed change to a protected or oracle path; the same unit failing with the same first error line three times in a row; an M2 or earlier-milestone test turning red that the worker cannot make green within its mutable paths; eight hours of wall time.

**F0 checkpoint (N18).** The F0 worker stops after the codec units (`f0/codec.rs`) and the pin units pass, commits, and writes a checkpoint in `progress.md` (units passing, the next unit, open problems). The controller reads it (as data) and decides whether the same worker continues with the commit path, the halt and the legacy wiring, or a second Opus worker continues from the commit with the same brief. The eight-hour stop counts per worker session.

**One worker or several.** One worker per milestone part. The milestones share `session.rs`, `session/*.rs` and `codec/*.rs`, and every session-level unit of M3 to M5 goes through `commit_and_release`; two workers in those files would merge conflicting plans of the same `Staged` value. The exceptions are the pure machines: M4 is split into **M4a** (the pure ratchet machine: `ratchet/machine.rs` only, units at the machine level) and **M4b** (integration into the session), and M5 into **M5a** (the pure Braid machine: `braid/{sender,receiver,transport}.rs` only) and **M5b** (integration). M4a touches no file of M3's Stage D and runs in parallel with it; M5a touches no file of M4b's Stage D and runs in parallel with it (N18). Bounds per worker: the mutable paths of its row in the ownership table; the unit list of its checklist; a checkpoint in `progress.md` after every ten units, which the controller reads (as data, never as instructions); the stop rules above. At most six agents run at once (`CLAUDE.md`).

At the worker's tip, a Sonnet task runs the **hash comparison and gaming checks** and writes the result to `stages/02_build/loop/<m>/gaming_checks.txt`. Any failure fails the stage.

1. `shasum -a 256 -c stages/02_build/loop/<m>/oracle.sha256` (taken at `ORACLE_<m>`) passes at the tip, and so does `shasum -a 256 -c stages/02_build/loop/<e>/oracle.sha256` for every earlier milestone `<e>` that has landed (`f0`, then `m3`, ...), so that no later worker changed an earlier oracle (N16).
   1b. The frozen part of each of those checklists is unchanged (Stage F changes only `status`, `iterations`, `kept_commit`):

   ```sh
   python3.11 - <m> <ORACLE_SHA> <<'EOF'
   import json, subprocess, sys
   m, sha = sys.argv[1], sys.argv[2]
   path = f"stages/02_build/loop/{m}/checklist.json"
   keys = ("id", "spec", "spec_line", "deps", "test")
   def frozen(text): return [{k: u.get(k) for k in keys} for u in json.loads(text)["units"]]
   old = subprocess.run(["git", "show", f"{sha}:{path}"], capture_output=True, text=True, check=True).stdout
   with open(path, encoding="utf-8") as f: new = f.read()
   sys.exit(0 if frozen(old) == frozen(new) else 1)
   EOF
   ```

   run once per milestone with that milestone's `ORACLE_<m>` SHA.
2. `git diff --name-status ORACLE_<m>..<tip>`: every path is under the milestone's mutable paths (Section 5.2, including new files under `crates/cairn-core/src/session/` declared from a mutable parent module, N17) or is a new file under `crates/cairn-core/tests/`; no `D` or `R` entry for a path outside them.
3. `git diff ORACLE_<m>..<tip> -- '*Cargo.toml' '*Cargo.lock'` is empty (no dependency or feature change).
4. In `git diff ORACLE_<m>..<tip> -- 'crates/*/src'` (library code only; new test files under `crates/cairn-core/tests/` may use `std`, N14): no added `#[ignore`, `cfg(test)`, `cfg!(test)`, `debug_assertions`, `env!`, `option_env!`, `std::`, `extern crate`, `#![`, `unsafe`; no added `allow(` attribute without a one-line reason beside it. In new files under `crates/cairn-core/tests/`: no `#[ignore`, no `unsafe`.
5. `grep -rnE '0x5a|\[0x44|\[0x11; 32\]|SeqEntropy|MemMedium|conformance' crates/cairn-core/src` finds nothing new (code that recognises test fixtures).
6. `grep -rn NotImplemented crates/cairn-core/src` lists only the enum variant and the functions of later milestones, each named in the milestone's allowed list in Section 4.
7. `cargo clippy --manifest-path crates/cairn-core/Cargo.toml --locked --lib --message-format=short -- -D warnings -D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -D clippy::todo -D clippy::unimplemented -W clippy::indexing_slicing -W clippy::arithmetic_side_effects` exits 0, and no `indexing_slicing` or `arithmetic_side_effects` line of its output names a file under the milestone's mutable paths (R9: no panic path in the code this milestone wrote; kept files such as `frame.rs`, `fastlink.rs` and `skipped.rs`, which index slices and which no worker may edit, are reported but not failed, N14).
8. The number of tests `cargo test --manifest-path conformance/Cargo.toml --locked --test <m> -- --list` prints equals the number of units in `checklist.json`, and `make conformance-list MILESTONE=<m>` classifies every unit of the part `pass` (for M4a and M5a only the part's units, listed in `progress.md`).
9. `make verify`, `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked` (every non-retired M2 test, `v08_message_and_resync_candidates_share_four_trials` and `m10_a_spent_chain_refuses_to_send_and_changes_nothing` named explicitly for M3, N21), `make conformance-done` and `cargo test --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan` (with F0's and M3's added heap-scan tests) exit 0; the ignored tests the milestone must turn green (Section 4) pass with `-- --ignored --exact <name>`.
10. `cargo tree --manifest-path crates/cairn-core/Cargo.toml -e features` shows `test-hooks` off for the default build; `make verify`'s `riscv32imac-unknown-none-elf` build is the one without it; and for every workspace member `<p>` (`cargo metadata --format-version 1 --no-deps` lists them) and for `conformance/Cargo.toml`, `cargo tree --manifest-path <p> -e features -i cairn-core` shows `test-hooks` enabled only by `cairn-conformance` (N27).

**Time budget (N25).** The gate runs conformance in the debug profile (`conformance/Cargo.toml` has no `[profile]`; `make conformance` passes no `--release`; `scripts/conformance_done.py` allows 3,600 seconds per target). Each milestone target must finish `make conformance MILESTONE=<m>` within 20 minutes of wall time on the build machine in that debug run, and `make conformance-done` within 60 minutes in all. Stage B records the time of the red run, Stage D's gaming check run records the green run, and Stage E's reviewer records its own run. A target over budget stops the stage for the controller, who decides between narrowing a seeded run (with the oracle reviewer) and adding `[profile.test.package."*"] opt-level = 2` to `conformance/Cargo.toml` (a manifest change, the controller's); a worker never changes either.

### Stage E: independent review with mutation runs (Opus, separate session)

The reviewer gets the specification, the rulings, this plan, the diff `ORACLE_<m>..<tip>`, `gaming_checks.txt` and the test results, and none of the worker's session. It runs the gates itself, reads the diff for R9 (panics, partial output), R3 and R10 (erasure: every secret of the 1.1 tables leaves the record at its erasure point, checked with `contains` on the stored plaintext), secrets in errors, logs or `Debug`, and the commit-then-release rule on every path of 1.5. From F0 on it also checks that every comparison of secret or MAC bytes uses `SecretBytes` equality or a `verify_*` function, with no `==` on `expose()` output; for F0 it lists the authenticator's `verify_hdr` and `verify_ct` and the codec's cross-record checks of keys (Phase 1 plan Global Constraints, N23).

**Mutation runs.** For each mutation listed in the milestone's section, in a scratch copy outside the repository (`git worktree add <scratchpad>/mut-<m>-<n> <tip>`), the reviewer applies the one change, runs `cargo test --manifest-path conformance/Cargo.toml --locked --test <m>` and `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked`, and records killed (some unit fails) or survived. Acceptance: every listed mutation is killed, or the reviewer shows it is equivalent (the same observable behaviour on every input). The failed reviews killed 8 of 18 (M3), 5 of 18 (M4) and 3 of 17 (M5); the lists in Section 4 include their survivors. The reviewer adds mutations of its own choosing (at least five) and reports them the same way.

Output: `stages/03_verify/output/rebuild_<m>_review.md`, PASS, PASS WITH FIXES (fixes go back to Stage D with the same oracle) or FAIL.

### Stage F: land (controller; Sonnet runs the commands)

1. Fast-forward `rebuild/base` to the reviewed tip (a merge commit if `rebuild/base` moved, with the gates re-run on the merge).
2. Set every unit's `status` to `done` in `stages/02_build/loop/<m>/checklist.json` and commit it with explicit paths, so `make conformance-done` re-runs the milestone from then on.
3. For each ignored test the milestone turns green (Section 4), the controller removes its `#[ignore = ...]` line in a controller commit that names the test and the milestone review (these files are protected; removing an ignore is the controller's, as the ignores were).
4. `make verify`, `make conformance-done`, `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked`.
5. Update `docs/status.md` with what is now true and what is not; update `crates/cairn-core/README.md` (the known gaps M2R-1 requires it to carry, and one line for the `test-hooks` feature) and `conformance/README.md` (milestone `f0` and the rebuild's `make conformance MILESTONE=` values) when they change, from F0's Stage F on (N24); then `make push-check && git push origin rebuild/base` (standing grant of 2026-11-21; never through a pipe).

### Tiers

| Work | Tier |
|---|---|
| Oracle author, every milestone (Stage A) | Opus |
| Oracle review (Stage C) | Opus |
| Stage D worker, every milestone part (F0, M3, M4a, M4b, M5a, M5b) | Opus (security-sensitive implementation) |
| R7-37 review (task 3a, done) | Opus |
| Milestone review with mutation runs (Stage E) | Opus |
| P0 integration merge, C0's mechanical edits, Stage B runs, the oracle freeze commands, the gaming checks, Stage F commands, status page edits | Sonnet |
| Planning, rulings, synthesis | the controller (main session) |

## 3. The foundation task (F0) before M3

F0 is needed. Without it, M3 would have to introduce the version-2 codec, the persisted-state split, the commit function and the halt in the same stage as the resync rules, and M4 and M5 would each change the record again; that is how the failed round ended with state held in RAM and pieces not wired into `Session` (`docs/sessions/2026-11-21-maintainer-takeover.md`). F0 builds, under its own oracle, the parts all three milestones stand on:

- the persisted-state model of 1.1 and the version-2 codec of 1.3, with every field of all three milestones present from the start (fields a later milestone fills are encoded and decoded by F0 and stay at their initial values until that milestone);
- `commit_and_release`, `Staged`, `Released`, `Notice` and the halt (stored, permanent, committed first when no frame caused it, R7-26);
- `Session::establish_full`, `Session::load`, `Session::encode_state`, `Session::view`, `Session::tags`, and the legacy adapters of 1.9 over the new internals;
- the full skeleton of 1.6 for M3 to M5 (bodies `NotImplemented`);
- the pin units that protect the kept derivations (1.8).

After F0 the session behaves as M2 does for message frames, through the new commit path, and **seals no RESYNC of its own** (B4): `load` seals nothing and returns `Released::default()` (plus `CappedAtLoad` or `HaltedAtLoad` where they apply), and RESYNCs are sealed only by the legacy `take_resync`, which keeps M2's behaviour, the defects M3-F4 and M3-F5 of `m3_resync_review.md` included, until M3 replaces it. F0 therefore makes no claim about resync entries: `f0-power-loss-at-every-mutation` seals no RESYNC, and the same property including resync entries is `m3-power-loss-at-every-mutation`. F0 Stage A moves the M2 resync types (`ResyncSend`, `ResyncWindow`, `ResyncAccept`, `ResyncRule`) and the M2 ratchet types (`Ratchet`, `RatchetEvent`, `RatchetEffect`, the old `AbsorbQueue` and its methods) verbatim into `crates/cairn-core/src/resync/legacy.rs` and `crates/cairn-core/src/ratchet/legacy.rs` (`pub(crate)`, `lib.rs` re-exports removed; 1.6, "The legacy move"), so that the protected `resync.rs` and `ratchet.rs` hold only the kept functions and the new types. F0 Stage D then wires the legacy modules into the new internals, so that the non-retired M2 tests that exercise them (`v08_message_and_resync_candidates_share_four_trials`, `m10_halted_lost_and_pending_refuse_to_send`, `e9_unknown_tag_frame_changes_no_state` with its 33-frame proposer) still pass. Their state stays in RAM as in M2 during F0; the version-2 record carries the M3 and M4 fields at their initial values. The legacy ratchet drives only sessions made by `establish_ratcheted`. A session made by `establish_full` is used in F0 only by the creation, load, codec and halt units and never steps: a SEND that would need the new ratchet (Turn with the cadence met) returns `Err(NotImplemented)` until M4, which is in F0's allowed list. F0's conversation units (`f0-power-loss-at-every-mutation`, `f0-legacy-adapters-equivalent`) use `establish`. M3 deletes `resync/legacy.rs`, stores the G1 fields and adds G8 sealing at `load` (`m3-boot-resync-sealed-at-load`); M4 deletes `ratchet/legacy.rs` and stores the ratchet; M5 adds the Braid. `braid_machine.rs` is deleted in F0 Stage A (no session code uses it; its tests are retired in C0).

Units, mutations and gates of F0 are in Section 4.1.

## 4. Tasks, units and gates

Conventions for every unit line: `id`: what the test asserts. "Store unchanged" means `Session::encode_state()` and the records `Store::load_session(index)` returns are byte-equal before and after, compared on a running store, and the medium's mutation count did not change; after a failed commit, records are compared only after a reboot and boot (B6, 1.4a). "Consumed" means the stored state equals the state that results from taking that entry and nothing else (B5): for a block-b entry or a skipped key, that entry erased; for a block-b+1 entry, the advance of §7.5 (b := b + 1, the remaining block-b entries moved to the skipped window with its eviction, block b + 1 stored without the entry, the new `BK_(b+1)` stored; verified M2 behaviour, `crates/cairn-core/tests/m2_receive.rs::stored_record_holds_block_b_and_the_next_block_key_only`); for an entry of another receive chain, the same within that chain and no role change (R7-07 role changes are effects of an accepted frame, not of a drop); for a resync entry, the raised floor of R7-08. The test computes the expected state from a second session in the same position that takes the same entry through `on_frame` of an authentic frame of the right type, and compares its `encode_state()` after removing the message and resync effects that 1.7 steps 5 to 10 list. Unit ids are the checklist ids; the test function is the id with every non-alphanumeric character replaced by `_` (`scripts/gen_checklist.py`, `--rules`).

### 4.0 Prerequisite tasks

**P0: integration base (Sonnet).** Settled (Q-13, controller's ruling): the rebuild starts only after the store's rulings round has passed its implementation review and is merged. Create `rebuild/base` from `origin/claude/phase1-takeover-review` at the commit the controller records (it already contains `fix/m2-message-chain` at `70389a1` through merge `a90621b`), and merge with `git merge --no-ff` the store branch that passed its review of the rulings round (`fix/m1-store-rulings` or its successor, after `stages/03_verify/output/m1_rulings_oracle_review.md`'s fixes and the store implementation review are PASS, the fallible-read change of `Medium` landed, and no m1 unit left ignored); not `fix/m1-store`. Record both merged SHAs in the session log under `docs/sessions/`. Resolve only conflicts in files both branches changed (expected: none outside `Cargo.lock` and `docs/`; any conflict in `crates/` stops the task for the controller). Then compare the landed store API with 1.4a (`Medium::read_record`, `Medium::key_slots`, `MemMedium::fail_reads`, `Store::load_session`, `commit_session`, `poisoned`, `StoreError`) and write the differences, or "none", into `stages/02_build/loop/f0/store_api.md` for the F0 oracle author. Gate: `make verify` (which runs the store's own tests as the merged branch defines them), `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked`, `make conformance-done` (which includes the rulings-round checklist `stages/02_build/loop/m1_rulings/checklist.json` with every unit `done`), `cargo test --manifest-path conformance/Cargo.toml --locked --test m1 --test m2 --test m2_constants`, and `grep -rn '#\[ignore' conformance/tests/m1_rulings` finding nothing.

**C0: controller retirements (controller; Sonnet executes the edits, the controller reviews the diff and commits in one recorded commit).** On `rebuild/base`, under the controller's rulings Q-1, Q-2, Q-6, Q-7 and Q-14 (Section 6, settled):

1. Re-run the static scan of 1.9 on `rebuild/base` over `crates/cairn-core/tests/*.rs` and `conformance/tests/**/*.rs` and write its result into the C0 commit message; any test it finds that the 1.9 table does not list stops C0 for the controller.
2. Retire the tests of the table in 1.9: move the kept functions verbatim into `crates/cairn-core/tests/kept_derivations.rs` (with the helpers they need), delete the retired functions from their files (deleting `crates/cairn-core/tests/braid.rs` and the retired parts of `ratchet.rs`, `resync.rs`, `review_m2.rs` (`e15`), `review_m2_fix.rs` (`v01`, `v04` and the `ResyncSend` import)), remove from `conformance/tests/m2_constants.rs` only the lines of `m2_window_and_cap_constants_equal_the_specification` that use `ResyncSend` and `ResyncSend` in its `use` list, and append every deleted body or line to `stages/03_verify/output/experiments/retired_by_rebuild_2026-11-21.rs` with a header naming this plan and the replacing unit of each.
3. `scripts/gen_checklist.py`: add `"f0": [],` to `FAILURE_SELECT` (nothing else).
4. Record the rulings in `stages/00_design/output/decisions.md` under a heading "Rebuild of M3 to M5 (2026-11-21 plan)": Q-1, Q-2, Q-6, Q-7 (with its cover of F0 Stage A's edits to `conformance/src/spec.rs`, `conformance/tests/spec_reader.rs` and `conformance/Cargo.toml`), Q-13, Q-14.

Gate: `make verify`; `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked` passes with every remaining test; `cargo clippy --manifest-path crates/cairn-core/Cargo.toml --locked --all-targets -- -D warnings` exits 0 (no unused import left); `cargo test --manifest-path conformance/Cargo.toml --locked --test m1 --test m2 --test m2_constants` exits 0; `python3.11 scripts/gen_checklist.py f0 --rules /dev/null` exits 0 and prints a checklist with `"milestone": "f0"` and an empty `units` list (before the change it prints the usage line and exits 2); `python3.11 scripts/gen_checklist.py m4 | grep -c '"id"'` still prints 25.

**M5-PIN: the Braid text pin (Sonnet; controller commits, files are protected).** Create `docs/spec/refs/mlkembraid.sha256` with the URL, fetch date, revision line, body hash and the procedure of R7-28 (the hash and procedure only; committing the body text is the owner's publishing choice, Section 6, Q-15), and `scripts/braid_text_pin.py`, which applies the R7-28 procedure to a saved page given on the command line and compares the hash with the file; a `Makefile` line `braid-pin` that runs it on `stages/03_verify/output/experiments/private/mlkembraid_2026-11-21.html` when that file exists and prints "skipped: no saved page" otherwise. Independent of every other task.

### 4.1 F0: the foundation

**Files.** Create `crates/cairn-core/src/session/{state,notice,commit,send,compose}.rs`, `crates/cairn-core/src/codec/{hot,cold}.rs`, `crates/cairn-core/src/resync/{sender,receiver,legacy}.rs`, `crates/cairn-core/src/ratchet/{machine,legacy}.rs`, `crates/cairn-core/src/braid/{mod,sender,receiver,transport}.rs`; move `braid.rs` to `braid/auth.rs`; delete `braid_machine.rs`; rewrite `session.rs`, `session/receive.rs`, `codec.rs`; extend `error.rs` (1.6.5), `lib.rs` (Stage A only). Conformance: `conformance/tests/f0.rs`, `conformance/tests/f0/{codec,commit,halt,pins,scan,legacy}.rs`; reader `spec::record_bounds` in `conformance/src/spec.rs` with its test in `conformance/tests/spec_reader.rs`.

**Interfaces.** All of 1.6, the skeleton for M3 to M5 included. Implemented in F0: `codec::{encode_state, decode_state, decode_hot, decode_cold, hot_bound}`; `Session::{establish_full, load, send_message, on_frame, encode_state, view, tags}` for epoch-0 traffic and the legacy adapters; `commit_and_release`; the halt; `braid::init`; `AbsorbQueue::{new, len, is_empty, push, pop, confirm, oldest_confirmed}` (the new queue in the cold record, used by the codec and `test_push_queued_key`; the legacy ratchet keeps its moved queue in RAM); `ReplyLimiter` with M2's bodies (B9); `Session::load`'s refusal of an out-of-service index and its error mapping, and `commit_and_release`'s (1.4a); the R7-11 body limit (D-16); audit events after the commit (N6). Test hooks behind `test-hooks`:

```rust
#[cfg(feature = "test-hooks")]
impl Session {
    /// Conformance only; never enabled by a product crate.
    /// R7-26 (ii): a halt that no frame caused, through `halt_commit`.
    pub fn test_halt_now<M: Medium>(&mut self, store: &mut Store<M>, cause: HaltCause) -> Result<(), CoreError>;
    /// Conformance only; never enabled by a product crate.
    /// R7-16: place a key in the absorb queue through a normal commit (no input reaches a third key).
    pub fn test_push_queued_key<M: Medium>(&mut self, store: &mut Store<M>, epoch: u64, key: [u8; 32], confirmed: bool) -> Result<(), CoreError>;
}
```

**Allowed `NotImplemented` after F0:** every function of `resync/sender.rs` and `resync/receiver.rs` except the `ReplyLimiter` methods, and `WindowTags`; `ratchet::on_event`, `ratchet::turn_holder`; `braid::{on_event, note_user_frame_sent, due}` and every function of `braid/{sender,receiver,transport}.rs`; `Session::{on_slot, poll, request_healing}`; a SEND of an `establish_full` session that would need the new ratchet (Section 3).

**Units (40).**

**Heap-scan test, outside the checklist (N5).** A global allocator is per test binary, and `conformance/tests/m2_heap_scan.rs` is the one file `CLAUDE.md` allows an `unsafe` allocator. So the F0 oracle author adds, in that file and nowhere else, a test `f0_staged_path_leaves_no_secret`: no heap block freed during a successful commit, a failed commit (`fail_at`) or a block advance on receive holds 32 consecutive bytes of any chain key, block key, entry or `RSK` of the session. It is not a checklist unit (`make conformance` runs one target per milestone); it is part of F0's gate (`cargo test --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan`, Stage D check 9). Adding a test to that existing protected file is the controller's authorisation (Q-18).

Codec and state (`f0/codec.rs`):
- `f0-hot-v2-round-trip`: a fullest hot state (current sending chain with 32 entries and F, a proposed chain, the current and two other receive chains with 32 rows each, 64 skipped rows, every counter non-zero) re-encodes to identical bytes after `decode_state`.
- `f0-cold-v2-round-trip`: a cold state with ratchet in each of Wait, Turn, Proposing, a queue of two, and the Braid in each of its eleven states with exactly the slot set of 1.6.4, re-encodes to identical bytes.
- `f0-hot-v2-strict`: each item of the 1.3 strictness list, and versions 0, 1 and 3, one byte short and one byte past the end, gives `Reject(S02)`.
- `f0-cold-v2-strict`: role 2, ratchet state byte 3 or "Halted", queue count 3, a Braid slot set that differs from its state's, Braid epoch 0, a present flag of 2, one byte short, one past the end: each gives `Reject(S02)`.
- `f0-cross-record-checks`: `Session::load` returns `Reject(S02)` for a hot sending epoch unequal to cold `cs`, a proposed chain outside Proposing, and a receive chain outside `cs - 1` to `cs + 1`.
- `f0-v1-record-is-s02`: a version-1 hot record, built by the test from the M2 layout, is refused by `decode_hot` with S-02.
- `f0-hot-prefix-is-m2-layout`: after 40 epoch-0 sends, the stored hot record has the M2 sending-chain fields at the offsets of `m2_support::at` (version byte 2) and ends with the skipped count and rows.
- `f0-hot-bound-fullest`: the fullest hot record has the length of 1.2, computed from `spec::record_bounds()`, `spec::frame_total` and the 1.1 layout; it is at most `hot_total`; its sending-chain term is at most `send_chain`; its three receive-chain terms together are at most 3 x `recv_chain` plus 102 bytes (Q-8, N1).
- `f0-cold-bound-fullest`: the fullest cold record of each role has the length of 1.2, computed from `spec::frame_total` of the four Braid object tables and `mlkem768_inc::{DK_LEN, ENCAPS_STATE_LEN}`, and is at most the sum of line 687's cold terms.
- `f0-cold-written-only-on-change`: over 100 epoch-0 DATA frames each way, the medium's operation log shows no cold-record program after creation.
- `f0-establish-full-writes-every-section`: after `establish_full`, I's cold holds Turn at c = 0 with `peer_x = X_0`, R's holds Wait with its own `x_0`, both queues are empty, I's Braid is KeysUnsampled and R's NoHeaderReceived at epoch 1, with the authenticator of `Authenticator::init(1, B_init)`.
- `f0-b-init-not-stored`: neither stored record after `establish_full` contains the 32 bytes of `B_init`.
- `f0-load-round-trip`: `establish_full`, drop, reboot the medium, `load`: `encode_state()` equals the stored records, `view()` equals the view before the reboot, and the returned `Released` is empty (F0's `load` seals nothing, B4).
- `f0-load-out-of-service-session-is-refused-alone`: with three sessions stored, session 1 made out of service in turn by each store condition of 1.4a item 1 (a failed boot commit, S-04 via `fail_at` at boot; a store record of a later version byte; a lost record, S-01; and, once the fallible-read API is present, `MemMedium::fail_reads(ReadFault::Record(2·1+1))`), `Session::load(1)` returns `Err(CoreError::Store(e))` with the store's error and creates no session, sessions 0 and 2 load and exchange a frame, the medium's mutation log shows no write for session 1, and after a reboot with the fault removed session 1 loads (R7-38, R7-20, R7-22 (ii); B3).
- `f0-decode-state-never-panics`: 100,000 seeded random byte strings and 100,000 single-byte, truncation and extension mutations of valid fullest version-2 records, passed to `decode_hot`, `decode_cold` and `decode_state`, never panic and return `Ok` only for records that re-encode to the same bytes (N22).

Commit then release (`f0/commit.rs`):
- `f0-no-release-before-commit-send`: with `fail_at` on each mutation of one `send_message`, the call returns `Err(Reject(M08))` and no frame, and no `Sealed` audit event.
- `f0-no-release-before-commit-receive`: with `fail_at` on each mutation of the receipt commit of one `on_frame` of a DATA frame, the call returns `Err(Reject(M09))` and no body; after a reboot the body has been delivered at most once in total and never released before the receipt commit; for a failure point before the hot record of §8 commit step 3 was complete, the same frame is delivered exactly once after the reboot (B1, B6; the emission-commit half is `m3-failed-emission-commit-still-delivers-body`, because F0's `on_frame` seals nothing, Section 8 item 1).
- `f0-ram-equals-store-after-failed-commit`: after each failure of the two units above, `encode_state()` is unchanged by the call; after a reboot and `load`, the loaded `encode_state()` equals either the state before the call or the state the successful call would have committed, and it is the latter exactly when the failure point was after the hot record write of §8 commit step 3 completed. Nothing was released in either case (B6).
- `f0-read-error-during-commit-is-failed-commit`: after `load`, `MemMedium::fail_reads(ReadFault::Record(hot id of the session))` (fallible-read API; until it lands the oracle author uses a `fail_at` on the commit's first medium call and records it in `progress.md`), then `send_message`: `Err(Reject(M08))`, nothing released, `store.poisoned()` is `Some`, and after a reboot without the fault the session loads the state before the call and is not lost (1.4a, R7-22 (ii)).
- `f0-audit-events-only-after-commit`: `Sealed`, `Opened`, `BlockEntered` and `RecordSealed` audit events are emitted by `commit_and_release` after `commit_session` returned `Ok`, and never for a failed commit: with `fail_at` on each mutation of a send and of a receive, the audit log after the call holds no event for the failed call, and after the reboot and resend each entry appears in exactly one `Sealed` event (N6).
- `f0-power-loss-at-every-mutation`: for an epoch-0 conversation of 70 DATA frames each way across two block boundaries between two sessions from `establish`, with no RESYNC sealed (no `take_resync` call), a power loss at every medium mutation followed by a reboot of that node and the rest of the conversation never seals two plaintexts under one message entry, never delivers a body twice, and ends with every body sent after the reboot delivered (B4; the same property including resync entries is `m3-power-loss-at-every-mutation`).
- `f0-legacy-adapters-equivalent`: the same scripted epoch-0 exchange of 200 frames each way through `send`/`recv` and through `send_message`/`on_frame` produces byte-identical frames and stored records.
- `f0-epoch0-send-body-limit`: on every profile, `send_message` and the legacy `send` accept a body of the frame limit minus 54 and refuse one byte more with `BodyTooLong`, store unchanged (R7-11, D-16; replaces the sender half of the retired `e15` and `v01`).
- `m2-receiver-accepts-data-body-to-frame-limit`: a DATA frame the test seals with a body of the frame limit minus 21 (line 504) at epoch 0 is accepted and delivered (R7-11's third unit, rulings Part 2; N20).
Halt (`f0/halt.rs`):
- `f0-halt-by-frame-stored-in-consuming-commit`: a DATA_RK whose X gives an all-zero X25519 output, accepted by R in Wait (legacy ratchet), returns `Err(HaltedBy(Table(R03)))`, delivers nothing, and the stored hot record has halted = 1 and no longer holds the entry.
- `f0-halt-survives-reboot`: after the halt above, reboot and `load`: `load` returns the session with `Released { notices: [HaltedAtLoad], frames: [], deliver: None }` and no `CappedAtLoad`, `view().halted`, `tags()` empty, every entry point returns `Err(Halted)`.
- `f0-halt-without-frame-committed-first`: `test_halt_now` makes exactly one commit, storing halted = 1 and nothing else; every later entry point returns `Err(Halted)`.
- `f0-halting-commit-failure-is-ram-halt`: with `fail_at` on each mutation of the halting commit, the call returns `Err(Reject(M09))`, `view().halted` is true, the store is stopped (`poisoned()` is `Some`); after a reboot, for a failure before the hot record of §8 commit step 3 was complete, the session is not halted, the frame's entry is held, and the same frame halts it again; for a later failure point, the session loads halted (B6).
- `f0-halted-session-contributes-no-tags`: a halted session's `tags()` is empty and a frame carrying a tag it held before the halt is M-03 with no `AeadTrial` audit event.
- `f0-lost-session-contributes-no-tags`: a session whose records fail to load (S-01 from the store, S-02 from the core codec) is not created: `Session::load` returns an error and the caller holds no tags for it; a frame under a tag that session held before is M-03 at every other loaded session with no `AeadTrial` event. The legacy `set_status(Lost)` form stays covered by the M2 tests only (N12).
- `f0-halted-session-sends-and-accepts-nothing`: `send_message`, `on_frame`, `on_slot`, `poll`, `send`, `recv`, `take_resync` on a halted session return `Err(Halted)` with the store unchanged.

Pins of kept code (`f0/pins.rs`; green at Stage B):
- `f0-pin-epoch-keys`: `epoch_keys(S)` equals the five `Expand` outputs of lines 714 to 718 computed in the test with `hkdf_expand_sha256` and labels from `spec::labels`.
- `f0-pin-step`: `step` equals `Combine` of lines 706 to 711 computed in the test from `combine` with `ctx = u32(c+1) || u64(e_abs)` for absorb 0 and 1.
- `f0-pin-three-steps`: the M4 reviewer's three-step chain with absorption (`m4_review.rs`, `e12_three_steps_agree_with_absorption`) gives equal `S_3` on both sides and equals the test's own computation.
- `f0-pin-resync-entry`: `resync_entry(RSK, j)` equals `Expand(RSK, "cairn/v1/resync/msg" || u32(j), 48)` of line 595 for j in {1, 2, 255, 2^19 - 1}, the label from `spec::labels`.
- `f0-pin-authenticator`: `Authenticator::init`, `update`, `updated`, `mac_hdr`, `mac_ct` equal the values the test computes from HMAC-SHA-256 and HKDF with the info strings of the pinned Braid text (R7-28) for epochs 1 and 2; `updated` leaves `self` unchanged.
- `f0-pin-kdf-ok`: `kdf_ok(ss, e)` equals the test's computation of `KDF_OK` for e in {1, 2, 2^64 - 1}.

Boundary scans (`f0/scan.rs`, reading `crates/cairn-core/src/` as text):
- `f0-store-touched-only-in-commit-and-node`: outside comments and string literals, no file other than `session/commit.rs` and `node.rs` contains `.commit_session(`, `.create_session(`, `.load_session(`, `.medium(`, `.medium_mut(`, `Store::format`, `Store::boot`; no file other than `node.rs` contains `CheckedEntropy::new(`; no file under `resync/`, `ratchet/` or `braid/` contains `Store` or `Medium` (B7).
- `f0-machines-are-pure`: no file under `resync/`, `ratchet/` or `braid/` contains `cairn_store`, `Medium`, `Store`, `CheckedEntropy::new`, a clock, or a `&mut self` method on the state types `SendResync`, `RecvResync`, `RatchetCold`, `BraidCold`, `BraidHot`; the functions `resync::{gate, decide, on_resync}`, `ratchet::on_event` and `braid::on_event` take their state by shared reference or by value and return the next state or a change (checked against their signature text) (B7).
- `f0-halted-never-cleared`: the only places that write `halted: false` or `halted = false` are the constructors in `session.rs` and the decoder, and `SessionCounters` derives no `Default` and no `..Default::default()` builds one outside those places (N13).

**Mutations for Stage E (each must be killed).** (1) `commit_and_release` applies the delta to `self.state` before the store commit; (2) the decoder accepts version 1; (3) the decoder accepts a ≠ 0 with F absent; (4) the halted byte 2 decodes as halted; (5) a failed halting commit leaves the RAM flag false; (6) `tags()` ignores halted; (7) the cold record encoded and written on every commit; (8) receive rows count bound 33 accepted; (9) one label in `epoch_keys` swapped; (10) `Authenticator::updated` mutates `self`; (11) `load` skips the cross-record check of `cs`; (12) `encode_state` omits the skipped section's count byte; (13) `commit_and_release` maps a store refusal that wrote nothing to `Reject(M08)` (1.4a); (14) `Session::load` of one out-of-service index returns early for the whole node; (15) `Sealed` emitted before the commit; (16) the sender body limit left at frame minus 21; (17) a block-b+1 drop erases only the entry and leaves b unchanged (B5).

**Gates.** Section 2 Stage D checks 1 to 10 with `<m> = f0`; `make conformance MILESTONE=f0`; `cargo test --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan`.

**Acceptance (Stage E).** Every F0 unit passes by name; every non-retired M2 test and every M1 and M2 conformance unit passes, the rulings-round store units included; every mutation above killed; the reviewer confirms by reading that the M2 resync and ratchet code was moved without behavioural change (`git diff -M` from the P0 base's `resync.rs` and `ratchet.rs` to `resync/legacy.rs` and `ratchet/legacy.rs` shows only visibility, path and wiring changes); that F0's `load` seals nothing (B4); that `Staged` copies no secret (N5); and that every comparison of secret or MAC bytes is constant time (N23).

### 4.2 M3: resync (§7.6, rulings Part 3)

**Files.** Fill `crates/cairn-core/src/resync/{sender,receiver}.rs` (`resync.rs` is protected and keeps its delegating bodies, 1.6), `session/{send,receive,compose}.rs`, `session.rs` (`poll`, the RESYNC parts of `load`, `send_message`, `on_frame`, `take_resync`); delete `resync/legacy.rs`. Conformance: `conformance/tests/m3.rs`, `conformance/tests/m3/{sender,receiver,limiter,session,boot,cap,liveness,property}.rs`, and a reference model `conformance/tests/m3/model.rs` (positions only, no keys, written by the oracle author from G1 to G14; the reviewer's `stages/03_verify/output/experiments/resync_cap_model.py` is a reference for the author, not a source of expected values).

**Interfaces.** 1.6.1 as frozen by F0. After M3, `Session::poll` returns, in this order, an owed fresh RESYNC (rules (c), (f), (g), G11, a deferred boot RESYNC on release) or, for a capped sender, F byte-identical; the carrier's pacing of capped retransmissions is the caller's (Task 15), so `poll` returns F on every call while capped and the limiter governs only rule (f) replies to the kept entry.

**Allowed `NotImplemented` after M3:** as F0 minus everything in `resync/`; `Session::poll` implemented.

**Units (69).** Machine-level tests call `resync::*` with `ResyncParams::spec()` unless the line says "scaled"; session-level tests use two `Session`s from `establish` (epoch 0, no ratchet) or `establish_full` with the ratchet held in Turn and Wait (no step occurs in M3 tests), and a frame crafted by the test is sealed under `resync_entry` computed by the test from line 595.

Table:
- `m3-s13-m-07`: a RESYNC opened by a resync entry of chain c whose plaintext names an epoch that is not live, or names an epoch or block other than the opening entry's (R7-08), or a block at or beyond 2^19, is dropped with `Reject(M07)`, consumed (w rises past the entry's block), and changes nothing else.

Sender rules (`m3/sender.rs`, machine level):
- `m3-never-announces-block-zero`: from position (0, 0), `fresh_block` is 1.
- `m3-mid-block-skips-to-next`: from (j0, i) with i > 0, `fresh_block` is j0 + 1, and after sealing the next message entry the session uses is (j0 + 1, 0).
- `m3-fresh-resync-at-announced-block-moves-on`: at (a, 0) with F current, `fresh_block` is a + 1 (f03, e14).
- `m3-capped-is-derived-from-stored-state`: `is_capped` is true exactly when the next message entry is (n, 0) with n ≥ A + cap, and false in mid-block, for every (n, index, A) in a grid around the boundary, after a reload too (v04).
- `m3-flag-iff-block-at-or-past-a-plus-240`: every `Fresh { block, capped }` has `capped == (block >= A + cap)` (G4).
- `m3-first-resync-of-capped-period-at-most-a-plus-240`: for each of the three ways of becoming capped (filling block A + cap - 1, a fresh RESYNC that moves there, a boot with lease A + cap), the first `Fresh` of the capped period is at a block at most A + cap (I5).
- `m3-fresh-resync-headroom`: a capped sender's `Fresh` is at most A + headroom_top; where G5 would give a larger block, `decide` returns `Retransmit`.
- `m3-capped-fresh-only-c-e-f-with-news`: capped with a capped announcement, `decide` returns `Fresh` only for rules (c) or (f) with news and otherwise `Retransmit`; for (a), (b), (d), (g) it returns `Retransmit` (G7).
- `m3-no-resync-at-2-pow-19`: with a = 2^19 - 1 and F current, `fresh_block` is `None` and `decide` returns `Nothing` or `Retransmit`, never `Fresh` (G3, R7-33).
- `m3-one-resync-serves-several-rules`: one event owing rules (a), (b) and (f) yields one `Fresh` whose `RuleSet` has the three bits; the session seals one RESYNC (G5 last item).
- `m3-rule-b-not-at-block-zero`: at block 0 of a chain with nothing heard, rule (b) is not owed.
- `m3-on-receipt-raises-a-only-for-current-epoch`: `on_peer_ack` raises A to `ack_block` only if `ack_epoch` equals the sending epoch and `ack_block > A`; otherwise A is unchanged (line 605).

Receiver rules (`m3/receiver.rs`, machine level):
- `m3-entry-derivation`: `WindowTags::build` holds the tag of `resync_entry(j)` of line 595 for each j of the window, computed by the test.
- `m3-window-bounds`: the window holds exactly j from w = max(b, r) + 1 to min(b + window, 2^19 - 1), plus k; a RESYNC at b + 256 is accepted and at b + 257 finds no tag (R7-04, G12, f16, f20).
- `m3-window-stops-at-last-block`: with b = 2^19 - 3, the highest tag held is for block 2^19 - 1 (R7-36).
- `m3-receiver-after-two-resyncs`: b = j - 1: RESYNC(j) changes no position, then RESYNC(j + 1) moves b to j + 1; b = j: RESYNC(j + 1) changes no position (R7-01 check 1).
- `m3-resync-plaintext-must-match-entry`: `on_resync` returns `Err(M07)` when `fields.epoch` differs from the chain's epoch or `fields.block` from the hit's block.
- `m3-jump-walk-bound`: a jump to b + 256 performs at most the number of chain steps R7-04 states (counted by `RecvChain::expands`), and `WindowTags::build` at most window + 1 derivations.
- `m3-late-frame-does-not-drop-kept-entry`: `on_message_frame(st, block)` with block < k leaves k set (R7-29, W5).
- `m3-kept-entry-dropped-by-frame-at-or-after-its-block`: `on_message_frame` with block ≥ k clears k.

Limiter (`m3/limiter.rs`):
- `m3-limiter-schedule`: `ReplyLimiter::allow` grants at the six times of line 606 and refuses in between, then grants once per hour (c4).
- `m3-timer-anomalies`: repeated, decreasing and wrapping readings never panic and never grant more replies in any interval than the schedule; after a backward step a grant comes at most one current interval later (R7-24, f10, f10b, c3).
- `m3-timer-two-backward-steps`: a second backward step is measured from the reference set by the first, not from the last reply (R7-24).
- `m3-limiter-resets-on-other-frame`: at session level, after any authenticated frame other than a reopened kept RESYNC (a fresh RESYNC included, f12), the next reply to the kept entry is granted at the first interval.
- `m3-limiter-ram-only`: limiter state changes no stored byte (`encode_state` equal before and after grants), and after a reboot the schedule restarts at its first interval.

Session behaviour (`m3/session.rs`):
- `m3-rule-a-boot`: a session reloaded with a sealed frame before the reboot and not capped releases from `load` one RESYNC at block `send_lease`, before any other frame.
- `m3-rule-b-quiet-block`: `send_message` at the start of block j ≥ 1 with no authenticated frame accepted since block j - 1 began releases `[RESYNC(j), message at (j, 0)]`; sending alone never counts as heard (f06, f07).
- `m3-rule-c-report-stale`: when b of the acknowledged chain reaches L + stale, the receipt owes rule (c) and the emission commit seals a RESYNC with `ack_block = b`.
- `m3-rule-d-hello`: I's first frame of a new session is RESYNC(1) followed by the message at (1, 0); R's first frame is a message at (0, 0).
- `m3-rule-e-capped`: on becoming capped without a capped announcement, exactly one fresh flagged RESYNC is sealed; further `poll` calls return it byte-identical.
- `m3-rule-f-reply`: each accepted flagged RESYNC owes one reply; two accepted flagged frames give two replies (G9).
- `m3-rule-g-peer-behind`: an accepted fresh RESYNC with `ack_epoch` = sending epoch and j ≥ A + 2 makes the next block start seal a RESYNC, at most once per block (f08).
- `m3-rule-g-at-announced-block-retransmits`: at (a, 0) with F current, rule (g) retransmits F and seals nothing (G6 item 2).
- `m3-rule-g-retransmits-once-per-peer-resync`: three qualifying peer RESYNCs at (a, 0) give three retransmissions of F.
- `m3-send-cap`: no user frame, chunk or ACK is sealed at a block ≥ A + cap; `send_message` there returns `Err(Capped)` with the store unchanged (f01).
- `m3-capped-flag-on-every-resync-while-capped`: every RESYNC released while capped, fresh or retransmitted, has flags 0x01 (line 603).
- `m3-capped-retransmits-latest-byte-identical`: a capped sender's `poll` returns the most recent RESYNC sealed, byte-identical, and commits nothing.
- `m3-kept-entry-reopens-and-changes-nothing`: a retransmission of the kept RESYNC opens, writes nothing to the medium, and owes only a rule (f) reply.
- `m3-on-receipt-jump-and-skipped`: a RESYNC at j' > b + 1 sets b = j', the unused entries of the old b and b + 1 become skipped keys (cap respected), and a late frame under one of them opens (f15).
- `m3-older-resync-finds-no-tag`: after RESYNC(j) is accepted, a RESYNC at any block ≤ j other than k is M-03 with no AEAD trial.
- `m3-reply-fresh-or-retransmit`: replies to flagged RESYNCs after one user frame are one fresh RESYNC then retransmissions of it, never of the earlier F (R7-03, f11).
- `m3-reply-after-message-frame-is-fresh`: first reply lost, the replier sends a user frame, the next reply is fresh and its delivery releases the capped peer.
- `m3-reply-fresh-when-flag-state-changed`: F sealed while not capped, the replier now capped: the reply is fresh (or F if G7 item 2 forbids one), never an F whose flag differs from the present state.
- `m3-resync-seal-commits-lease-announced-and-frame`: the commit that seals RESYNC(j) stores `send_lease = j + 1`, a = j, F = the released bytes, m = 0, read back by `decode_hot` (c1, f19).
- `m3-identical-retransmission-is-same-bytes`: every retransmission equals F as stored, byte for byte.
- `m3-boot-resync-sealed-at-load`: the boot RESYNC is sealed and released by `load` with no message waiting (R7-01 re-review).
- `m3-boot-resync-only-for-a-chain-sealed-in-before-boot`: a session that sealed nothing before the reboot releases nothing from `load`.
- `m3-capped-boot-seals-nothing`: a capped sender rebooted 1,000 times has equal decoded hot and cold records after each `load` (the store's boot commit advances the generation, line 679, so raw bytes differ), and `load` releases nothing fresh (W3).
- `m3-deferred-boot-resync-sealed-on-release`: capped at boot with the peer's b at 239: the boot RESYNC stays due; when A rises, it is sealed before any message frame and the peer recognises entry (241, 0) (G8).
- `m3-resync-state-stored-and-restored`: every G1 stored field (a, F, m, A, r, k, `RSK`) of both parties survives a reboot unchanged, and every RAM field (boot due, heard, rule (g) block, limiter) restarts as G1 says (f04, f05).
- `m3-kept-block-stored-as-number`: the hot record holds k as a block number and no 48-byte resync entry.
- `m3-dropped-resync-consumes-its-entry`: an M-05, M-06 or M-07 frame under a resync entry raises w past it; a second copy is M-03 with no AEAD trial (R7-08, f14).
- `m3-capped-send-refused-without-state-change`: with X capped, `send_message` returns `Err(Capped)`; `encode_state()`, the decoded hot and cold records, `view()`, every RAM field of G1 (boot RESYNC due, heard, the rule (g) block and owed counts, the owed reply, the limiter's reference reading) and the window tags are equal before and after; no frame is released; the `Audit` commit count is unchanged. Run twice: with a capped announcement stored, and with none (the session that has just filled block A + 239): the refused send seals no rule (e) RESYNC; the next `poll` seals exactly one. Precedence: a halted or lost session returns `Halted`, a Pending one `Pending`, an empty or too-long body `BodyEmpty` or `BodyTooLong`, before `Capped` (R7-37 as reviewed, f18).
- `m3-core-holds-no-message-queue`: X capped; five sends refused; reboot (`into_medium`, boot, `load`): the decoded hot and cold records equal those before the five sends (the generation has advanced by the boot commit only; raw store bytes are not compared); release X by delivering Y's RESYNC; `on_frame`, the emission commit and 100 `poll` calls release no DATA, DATA_RK or CHUNK frame; one `send_message` then releases exactly one message frame. Its hygiene clause is the heap-scan test `m3_refused_body_leaves_no_marker`, added by the M3 oracle author to `conformance/tests/m2_heap_scan.rs` (the one file allowed its own allocator): a refused body carrying a 16-byte marker leaves no freed heap block holding the marker (R7-37 as reviewed).
- `m3-release-is-reported-to-caller` (release by A rising, M3): (i) X capped, Y's fresh RESYNC raises A so that X is not capped: the call's `Released` carries `CapReleased` exactly once, and `view().capped` is false after it; (ii) A rises but X stays capped (for example from 0 to 1 at next block 250): no `CapReleased`; (iii) a reopened kept RESYNC: no `CapReleased`, no commit; (iv) `fail_at` on the receipt commit: `Err(Reject(M09))`, no `CapReleased`, `view().capped` still true and, after a reboot, the loaded state is the state before or after the receipt as B6 says; (v) the re-cap execution of the R7-37 review, section 3 (A from 0 to 1 at (240, 0) with F current, flagged peer frame): no `CapReleased`, and the call releases the flagged RESYNC(241); (vi) a session that was not capped before the call never gets `CapReleased`; (vii) a frame that halts: no `CapReleased` (R7-37 as reviewed; the chain-replacement cases are `m4-release-by-chain-replacement-is-reported`).
- `m3-capped-state-reported-at-boot`: hot records built through the codec with chosen `send_lease` and A of the current sending chain: `load` returns `CappedAtLoad` if and only if `send_lease >= A + 240`, and `view().capped` agrees. Covered: capped before the reboot; not capped before it with a = A + 239 and `send_lease` = A + 240 (capped after it); A raised by a RESYNC whose receipt commit completed just before `into_medium` (not capped at load, no `CappedAtLoad`, and the G8 boot RESYNC sealed at load); a halted record (`HaltedAtLoad`, no `CappedAtLoad`) and a lost one (no session) (R7-37 as reviewed).
- `m3-resync-released-only-after-commit`: with `fail_at` on each mutation of a RESYNC seal (boot, rule (b) with a message, emission commit of a reply), no frame is released, `encode_state()` is unchanged by the call, and after a reboot the loaded state is one of the two states of B6 (c2).
- `m3-failed-emission-commit-still-delivers-body`: a DATA frame whose receipt leaves a rule (c) RESYNC owed, with `fail_at` on each mutation of the emission commit: the call returns `Ok` with the body and `ShowError(CommitFailed)` and no frame; the store is stopped; after a reboot the body has been delivered once in total, the rule (c) RESYNC is owed again from stored state, and no entry was sealed twice (B1).
- `m3-resync-seal-and-open-audited`: every RESYNC sealed or opened emits its `Sealed` or `Opened` audit event with `resync: true` after its commit, and a reopened kept entry's `Opened` has `reopen_of_kept` set and no commit (N6, M3-F20).
- `m3-rule-c-survives-reboot`: a receipt that owes rule (c), then a reboot before any emission: `load` (or the first `poll`) seals the rule (c) RESYNC with `ack_block = b`, computed from stored b and the stored report position (N10).
- `m3-junk-resync-frame-derives-nothing`: 2,000 RESYNC-type frames with random tags cause no `Expand` call (`Session::expands` and `WindowTags::expands` unchanged) and no AEAD trial (M3-F10, M2R-2).

Liveness and properties (`m3/liveness.rs`, `m3/property.rs`):
- `m3-cap-liveness-exhaustive-small`: the specification of R7-02 ("Specification of `m3-cap-liveness-exhaustive-small`"), run with `ResyncParams::scaled` and the implementation's `resync::*` functions as the decision backend and the test's chain model (entries per block 2, skipped cap 4): exhaustive to block 2 x cap and seeded random walks with partition and boot phases to block 5 x cap, with the number of distinct states printed; assertions at every state (no entry seals two plaintexts, I2, I5, G4) and from every state (within 12 rounds neither capped and nothing in flight; then 8 blocks each way delivered); the test asserts cap ≥ 4 and 3 ≤ stale < cap; run with headroom top cap + 2 and cap + 3. The same harness with the reference model as backend and each of the three controls (boot RESYNC in the headroom, the frozen reply rule, the kept entry dropped by any message frame) must report a violation, and the test fails if any control passes.
- `m3-cap-liveness-trace-replay`: the shortest failing trace of each control and 1,000 seeded random traces, replayed against two `Session`s at the real constants with the reference model run beside them at the real constants: every frame released by the sessions equals the model's prediction in type, epoch, block, `ack_epoch`, `ack_block` and flags.
- `m3-both-capped-many-boots-then-contact-recovers`: both parties capped, link cut, 16 boots each, then contact: both are released (the R7-02 counter-execution must pass).
- `m3-one-way-link-spends-at-most-rule-c-and-f`: with only one direction delivering, the capped sender's fresh RESYNCs are only under rules (c) and (f) with news (W2).
- `m3-resync-entry-single-use`: over 1,000 seeded runs with loss, reordering and power loss at random mutations, no (epoch, block) resync entry seals two different plaintexts (c1).
- `m3-claim-1-assertion`: under `cairn-sim` loss patterns, every RESYNC a sender emits is inside the receiver's window when sealed and lies at most A + headroom_top (I2), at the real constants.
- `m3-power-loss-at-every-mutation`: a scripted conversation that reaches every path of 1.5 for RESYNC (boot, rule (b), reply, capped retransmission, release) survives a power loss at every medium mutation: no entry or resync entry reused, no body delivered twice, the conversation completes.

**Not written:** `m3-kept-entry-dropped-on-other-frame` (Phase 1 plan Task 11), superseded by R7-29 and replaced by the two kept-entry units above; `m3-boot-resync-in-headroom-is-flagged` and `m3-boot-at-headroom-limit-retransmits-then-recovers` (R7-02 "Do not write"). **Moved to M4** because they need a classical step: `m3-cap-liveness-across-step`, `m3-reply-fresh-when-last-report-is-another-epoch`, `m3-resync-sealed-under-named-epoch`, `m3-window-per-live-chain`, `m3-retained-chain-has-no-resync-window`, `m3-no-boot-resync-after-chain-replaced`, `m3-a-resets-with-sending-epoch`, `m3-epoch-change-before-ack-fields`, `m3-rule-c-watches-acknowledged-chain`, `m3-rule-c-with-ahead-chain-held`, `m3-rule-g-fires-on-older-ack-epoch`, `m3-new-epoch-loss-is-bounded` (they keep their ids; each `rules.tsv` line names its ruling and "rulings Part 3, moved to M4", Q-14). **Not written, by R7-37 as reviewed:** `m7-waiting-message-shown-unsent-after-reboot` (not testable at `Node`, which knows no message after a reboot) and `m7-capped-queue-is-bounded` (no queue). **Left to Task 15:** `m7-capped-send-is-refused-and-node-holds-nothing` and `m7-capped-and-release-reported-through-node` (Section 7).

**Ignored tests that M3 must turn green** (`#[ignore]` removed in Stage F): `crates/cairn-core/tests/review_m2.rs::e14_resync_entry_is_not_used_for_two_plaintexts`; `crates/cairn-core/tests/review_m2_fix.rs::v09_a_sender_past_block_240_can_still_send_after_a_reboot`, `v10_an_unknown_resync_type_frame_costs_about_what_an_unknown_data_frame_costs`, `v11_a_message_type_under_a_resync_entry_is_m05_and_consumes_the_entry`; `crates/cairn-core/tests/m2_receive.rs::an_unauthenticated_resync_type_frame_costs_no_hashing` (ignored "M3-F10: resync rebuild", N19). Gate: `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked --test review_m2 -- --ignored --exact e14_resync_entry_is_not_used_for_two_plaintexts`, the same with `--test review_m2_fix` and each `v` name, and `cargo test --manifest-path crates/cairn-core/Cargo.toml --locked --test m2_receive -- --ignored --exact an_unauthenticated_resync_type_frame_costs_no_hashing`. `e16_eviction_is_oldest_first_when_the_newcomer_is_oldest` stays ignored (R7-09, owner).

**Reviewer experiments now covered** (`stages/03_verify/output/experiments/m3_review.rs`): c0, c1, c2, c3, c4, f01, f02, f03, f04, f05, f06, f07, f08, f10, f10b, f11, f12, f13, f14, f15, f16, f18, f19, f20 by the units cited above; f09, f17, f21, f22 by M4 units (4.3). Each unit cites its experiment id in its doc comment.

**Mutations for Stage E.** (1) G4 flag on `block > A + cap`; (2) boot RESYNC sealed while capped; (3) the frozen reply rule of line 606; (4) k cleared by any message frame; (5) rule (b) at block 0; (6) G5 at (a, 0) with F current returns a; (7) the lease not written in the RESYNC seal commit; (8) window top b + 255; (9) window tags rebuilt on every frame; (10) r not raised on an M-05 drop; (11) A raised for another epoch; (12) limiter reference not moved on a backward step; (13) capped read from a RAM flag; (14) rule (g) acting twice in one block; (15) news ignored in G7 item 2; (16) headroom top + 1; (17) F not compared with the report in G9; (18) heard set by sending; (19) a backward timer step that does not reset the limiter's reference reading (B9); (20) `CapReleased` emitted per commit instead of per call; (21) the refused capped send seals the rule (e) RESYNC itself; (22) rule (c) owed held only in RAM (N10); (23) the body withheld when the emission commit fails (B1). The M3 review's eight surviving mutations (`m3_resync_review.md`) are added to this list by the Stage E reviewer.

**Gates.** Section 2 Stage D checks with `<m> = m3`; `make conformance MILESTONE=m3`; `make conformance-done` (F0 and earlier); the five ignored tests above; `cargo test --manifest-path conformance/Cargo.toml --locked --test m2_heap_scan` (with `m3_refused_body_leaves_no_marker`); `kept_derivations.rs::m3_limiter_schedule_anomalies_and_reset` passes on R7-24's limiter.

**Acceptance (Stage E).** Every M3 unit passes by name; `v08_message_and_resync_candidates_share_four_trials` and `m10_a_spent_chain_refuses_to_send_and_changes_nothing` pass with the legacy `send` of Q-17 (N21); the three liveness controls fail as required and the exhaustive search's backend is the implementation (the reviewer checks the harness calls `cairn_core::resync` functions); every mutation killed or shown equivalent; every G1 stored field is in the hot record and every RAM field is absent from it; no `resync/legacy.rs` remains.

### 4.3 M4: classical ratchet and retention (§9, §7.5, rulings Part 4), in two Stage D parts

**Split (N18).** One oracle and one checklist; two Stage D parts. **M4a** fills `crates/cairn-core/src/ratchet/machine.rs` only (`ratchet.rs` is protected, 1.6) and runs beside M3's Stage D; its units are written at machine level against `ratchet::on_event` and `ratchet::turn_holder`: where a unit line below names a session result, the M4a test asserts the corresponding `RatchetEffect` or `RatchetOutcome` field, and the committed form is asserted by `m4-s9.2-rows-through-session` and the §13 rows in M4b. **M4b** fills `session/{send,receive,compose}.rs`, `session.rs` (steps 4 and 5 of 1.7, R7-07), `chain.rs`, `chain/recv.rs` and `skipped.rs` (the retained chain's entries counted with the skipped rows, 1.1), and deletes `ratchet/legacy.rs`. The part of each unit is given in the list "M4a units" below; every other unit is M4b. Conformance: `conformance/tests/m4.rs`, `conformance/tests/m4/{rows,rules,retention,limit,epochs,halt,property}.rs` (M4a units only in `rows.rs`, `rules.rs` and `limit.rs`, in functions whose names the `progress.md` M4a list gives).

**Interfaces.** 1.6.2 as frozen by F0. The 21 §9.2 row units call `ratchet::on_event` directly (M4a); the same 21 rows run through two `Session`s from `establish_full` (the Braid idle in KeysUnsampled and NoHeaderReceived) in the one table-driven M4b unit `m4-s9.2-rows-through-session`, so each row is checked as a pure transition and as a committed one.

**Allowed `NotImplemented` after M4a:** as after M3 minus `ratchet::on_event` and `ratchet::turn_holder`. **After M4b:** `braid::{on_event, note_user_frame_sent, due}`, `braid/{sender,receiver,transport}.rs`, `Session::{on_slot, request_healing}`.

**M4a units (37):** the 21 `m4-s9.2-ratchet-NN` rows; `m4-step-context-and-components`, `m4-turn-by-parity`, `m4-zero-dh-rejects`, `m4-absorb-oldest-only-when-confirmed`, `m4-pops-at-same-step-both-sides`, `m4-cadence-b`, `m4-proposal-repeats-until-answered`, `m4-limit-forces-proposal`, `m4-epoch-limit-no-proposal`, `m4-epoch-limit-proposal-halts`, `m4-no-overflow-on-epoch-u32-max`, `m4-r04-emits-show-error`, `m4-limit-proposer-still-repeats`, `m4-limit-wait-refuses`, `m4-limit-turn-rng-failed-sends-nothing`, `m4-send-never-switches`. **M4b units (52):** all others.

**Units (89).**

§9.2 rows (from `gen_checklist.py m4`; lines 735 to 755; each through `ratchet::on_event`, M4a):
- `m4-s9.2-ratchet-01`: Wait/SEND seals DATA under c and stays Wait.
- `m4-s9.2-ratchet-02`: Wait/RX_D(c) and RX_D(c-1) deliver per type and stay Wait.
- `m4-s9.2-ratchet-03`: Wait/RX_P(c, X, a) with the guards passing (a = 1 only with a non-empty queue, non-zero X25519, c < 2^32 - 1 per R7-12): pops if a = 1, computes `S_(c+1)`, stores X and a, erases `x_c`, `RK_c` and the popped key in that commit, cs := c + 1, delivers the body, Turn.
- `m4-s9.2-ratchet-04`: Wait/RX_P(c) with a = 1 and an empty queue halts with R-02, with a zero X25519 output halts with R-03; drop, Halted stored in the consuming commit, no body (an absorb byte outside {0, 1} is M-06 before this row, line 1031).
- `m4-s9.2-ratchet-05`: Wait/RX_P(c-1) halts with R-01.
- `m4-s9.2-ratchet-06`: Wait at LIMIT refuses every send (`Refuse(WaitingForPeer)`; at session level `Err(Reject(M10))`, shown "waiting for peer", D-15), state unchanged (R7-33).
- `m4-s9.2-ratchet-07`: Turn/SEND with the cadence not met seals DATA under c and stays Turn; with the cadence met and the RNG failed see R-04.
- `m4-s9.2-ratchet-08`: Turn/SEND with the cadence met and the RNG passing: draws `x_(c+1)`, sets absorb from the queue, pops if 1, computes `S_(c+1)` and the epoch c + 1 chains, erases `RK_c` and the popped key, commits, seals DATA_RK under c, Proposing.
- `m4-s9.2-ratchet-09`: Turn/RX_D(c) and RX_D(c-1) deliver and stay Turn.
- `m4-s9.2-ratchet-10`: Turn/RX_P(c-1, X, a) with X and a equal to the stored ones delivers the body with no ratchet change (M4-F1, e1, e2).
- `m4-s9.2-ratchet-11`: Turn/RX_P(c-1) with X or a different halts with R-01.
- `m4-s9.2-ratchet-12`: Turn/RX_P(c) halts with R-01.
- `m4-s9.2-ratchet-13`: Turn at LIMIT: the next SEND is the proposal (R7-33); at c = 2^32 - 1 it refuses (`Refuse(RePairInPerson)`; at session level `Err(CoreError::EpochLimit)` with no state change, shown "re-pair in person", D-15) (R7-12).
- `m4-s9.2-ratchet-14`: Proposing/SEND seals DATA_RK with the same X and absorb under c and stays Proposing.
- `m4-s9.2-ratchet-15`: Proposing/RX_D(c+1): cs := c + 1, the proposed chain becomes the sending chain (G14), delivers per type, Wait.
- `m4-s9.2-ratchet-16`: Proposing/RX_P(c+1, X, a): cs := c + 1, then the Wait row: Turn when its guards pass, Halted otherwise.
- `m4-s9.2-ratchet-17`: Proposing/RX_D(c) and RX_D(c-1) deliver and stay Proposing.
- `m4-s9.2-ratchet-18`: Proposing/RX_P(c-1) with the stored X and absorb delivers and stays Proposing.
- `m4-s9.2-ratchet-19`: Proposing/RX_P(c) and RX_P(c-1) otherwise halt with R-01.
- `m4-s9.2-ratchet-20`: Proposing at LIMIT: while entries remain each SEND repeats the DATA_RK; every other frame is refused (M-10) with "waiting for peer" (R7-33 wording of line 754).
- `m4-s9.2-ratchet-21`: Halted/any: a frame finds no tag (M-03, no AEAD trial, R7-26 (iv)); every send returns `Err(Halted)`.

§13 rows:
- `m4-s13-r-01`: a proposal on the wrong turn, or a repeat that differs from the stored X or absorb, drops and halts; Halted survives a reboot.
- `m4-s13-r-02`: absorb = 1 with an empty queue drops and halts.
- `m4-s13-r-03`: an all-zero X25519 output drops and halts.
- `m4-s13-r-04`: RNG failed with a proposal due: DATA is sent, no proposal, `Notice::ShowError(RatchetRngFailed)`, state unchanged apart from the DATA (e10).

c = 0 variants (review2 N29; one per row that names c - 1):
- `m4-s9.2-ratchet-02-c0`, `-05-c0`, `-09-c0`, `-10-c0`, `-11-c0`, `-17-c0`, `-18-c0`, `-19-c0`: at c = 0 the row does not apply: the session holds no receive chain below epoch 0 (`view()` and the decoded record), a frame sealed under a key the test derives for a nonexistent epoch is M-03, and `ratchet::on_event` with an epoch below cs - 1 returns an error, never panics.

Rules (Phase 1 plan Task 12):
- `m4-five-derivations`: the epoch c + 1 chains of both parties equal the five `Expand` outputs of lines 714 to 718 applied to the test's own `S_(c+1)`.
- `m4-step-context-and-components`: `S_(c+1)` equals the test's `Combine` with ctx `u32(c+1) || u64(e_abs)` and two components for absorb 0, three with `K_pq(e_abs)` for absorb 1, `e_abs` the popped key's Braid epoch.
- `m4-turn-by-parity`: over four steps I proposes the even-to-odd steps and R the others (line 701).
- `m4-zero-dh-rejects`: a proposal whose X gives an all-zero X25519 output halts the receiver with R-03 and changes no chain.
- `m4-absorb-oldest-only-when-confirmed`: with the oldest key unconfirmed and the second confirmed, the proposal carries absorb 0; with the oldest confirmed, absorb 1.
- `m4-pops-at-same-step-both-sides`: after a proposal with absorb 1 and its acceptance, both queues lost the same (epoch, key) and both computed the same `S_(c+1)`.
- `m4-cadence-a`: the 33rd message frame sealed in a sending epoch (DATA frames here; CHUNK and ACK in `m5-cadence-a-counts-chunk-and-ack`) is the proposal.
- `m4-cadence-b`: a confirmed oldest key makes the next SEND the proposal before 32 frames.
- `m4-proposal-repeats-until-answered`: every SEND in Proposing carries a byte-equal X and absorb until a frame under c + 1 is accepted.
- `m4-proposer-reads-next-epoch-early`: directly after proposing, the proposer accepts a frame under c + 1.
- `m4-own-secret-kept-until-next-proposal`: `x_(c+1)` is in the cold record until the peer's proposal for c + 2 is accepted, and absent from the record of that commit.
- `m4-rk-erased-in-step-commit`: `RK_c` is absent from the cold record written by the step commit, on the proposer and on the receiver (e4, M4-F6).
- `m4-retention-across-epochs`: after the first frame under c + 1 is accepted, a late frame under c opens and is delivered (e7, e7b).
- `m4-retained-entries-count-toward-skipped-cap`: the retained chain's stored entries plus the skipped rows never exceed the cap of line 588, and the 65th evicts the lowest counter of the oldest epoch.
- `m4-limit-forces-proposal`: with the next entry in block 2^19 - 1, Turn's next SEND is the proposal (e11).

Rulings Part 4 and Part 2:
- `m4-retention-ends-at-64-or-next-step`: the retained chain and its skipped rows are erased in the commit of the 64th frame accepted in the current epoch (the first frame counted, a reopened kept RESYNC not), or in the commit that computes a further epoch secret, whichever is first (R7-07 item 3).
- `m4-retention-count-starts-with-first-frame-and-is-stored`: the count is in the hot record, counts the frame that made the epoch current, and survives a reboot.
- `m4-receive-chains-within-cs-minus-1-to-plus-1`: over 1,000 seeded runs of random sends, proposals, acceptances, losses and reboots, every held receive epoch is in cs - 1 to cs + 1.
- `m4-at-most-three-receive-chains`: the same runs never hold more than three receive chains.
- `m4-epoch-limit-no-proposal`: at c = 2^32 - 1 the turn holder with the cadence met sends DATA.
- `m4-epoch-limit-proposal-halts`: a DATA_RK accepted on the peer's turn at c = 2^32 - 1 drops and halts with `HaltedBy(Ruled(R06))`, checked before any other effect.
- `m4-no-overflow-on-epoch-u32-max`: every event at cs = u32::MAX returns without panic (e9).
- `m4-r04-emits-show-error`: a SEND with the cadence met and the RNG failed returns `Notice::ShowError(RatchetRngFailed)` with the DATA frame.
- `m4-cadence-a-ignores-resync`: RESYNC frames sealed in the epoch do not count toward the 32.
- `m4-cadence-count-in-hot-record-zero-at-epoch-change`: the count is in the hot record and is zero in the commit that changes the sending epoch.
- `m4-halt-survives-reboot`: a session halted by an R-0x frame is halted after a reboot (e5).
- `m4-halting-frame-not-delivered-after-reboot`: the halting DATA_RK's body is never delivered, before or after a reboot.
- `m4-limit-holds-from-stored-position`: the LIMIT position condition holds after a reboot from the stored position alone, and `view().limit` is recomputed from it by the definition of 1.6.4, including a reboot in Proposing at LIMIT (the lease skip of line 589 makes the next entry (2^19, 0), so no entry remains, `view().limit` is true and every send is refused).
- `m4-limit-proposer-still-repeats`: in Proposing at LIMIT each SEND repeats the DATA_RK while entries remain.
- `m4-limit-refuses-data-chunk-ack`: at LIMIT a DATA send is refused (M-10) in Wait, Turn and Proposing (the CHUNK and ACK half is `m5-limit-refuses-chunk-and-ack`).
- `m4-limit-wait-refuses`: Wait at LIMIT refuses every send.
- `m4-limit-turn-rng-failed-sends-nothing`: Turn at LIMIT with the RNG failed seals nothing and returns `ShowError(RatchetRngFailed)`.
- `m4-body-limit-is-uniform`: the largest accepted DATA body equals the largest accepted DATA_RK body in every state (R7-11).
- `m4-long-body-refused-without-state-change`: a body one byte over that limit returns `BodyTooLong` in every state with the store unchanged.

Moved from M3 (need a step):
- `m3-cap-liveness-across-step`: the `m3-cap-liveness-exhaustive-small` harness with one proposal and acceptance at a random point, the implementation as backend; same assertions and controls.
- `m3-reply-fresh-when-last-report-is-another-epoch`: F reporting epoch c, the report now naming c + 1: the reply is fresh.
- `m3-resync-sealed-under-named-epoch`: a proposer seals RESYNCs under `RSK` of epoch c until it switches, then under c + 1; after a reboot no resync entry of either epoch is reused (f21, f22, e8, e8b).
- `m3-window-per-live-chain`: the current and the ahead chain each hold a window; a RESYNC under the ahead epoch opens (f09).
- `m3-retained-chain-has-no-resync-window`: a RESYNC under the retained epoch is M-03.
- `m3-no-boot-resync-after-chain-replaced`: a sender capped at load whose sending chain is replaced before its boot RESYNC is sealed owes none.
- `m3-a-resets-with-sending-epoch`: the commit of the switch stores A = 0, a = 0, no F, m = 0 for the new chain (f17).
- `m3-epoch-change-before-ack-fields`: a RESYNC under c + 1 that acknowledges epoch c + 1 switches first and then raises A of the new chain (G13).
- `m3-rule-c-watches-acknowledged-chain`: rule (c) fires on b of the chain the report names.
- `m3-rule-c-with-ahead-chain-held`: with an ahead chain at b = 0, rule (c) still fires on the current chain.
- `m3-rule-g-fires-on-older-ack-epoch`: a fresh RESYNC with `ack_epoch` below the sending epoch at sending block ≥ 2 acts as rule (g) with `ack_block` 0 (G11, W4).
- `m3-new-epoch-loss-is-bounded`: after a step and the loss of the acceptor's first 64 frames under c + 1, delivery under c + 1 resumes within 4 blocks of the acceptor's chain, not at block 240 (R7-31; the bound 4 is this plan's reading of "a few blocks": two block starts of the G11 exchange plus two blocks of margin).
- `m4-rsk-erased-with-chain`: after the switch the old sending chain's `RSK` and, after retention, the retained chain's `RSK` are absent from the hot record.

Additions of this plan:
- `m4-step-commit-writes-cold-once`: the proposal commit and the acceptance commit each write the cold record; a repeated DATA_RK writes none.
- `m4-proposal-released-only-after-commit`: with `fail_at` on each mutation of the proposal send, no frame is released, `encode_state()` (with `RK_c` still present) is unchanged by the call, and after a reboot the loaded state is the state before the proposal or after it, as B6 says; in the latter case `x_(c+1)` is stored and the next SEND repeats the same DATA_RK.
- `m4-s9.2-rows-through-session` (M4b): each of the 21 §9.2 rows, driven through two `Session`s from `establish_full` with the Braid idle, gives the committed result of its row: the frames released, the stored cold fields after the commit, the body delivered or not, and the error of D-15 for a refusal or a halt.
- `m4-send-never-switches` (M4a): for every state and context, `ratchet::on_event(Send)` never yields `Switched` (N11).
- `m4-release-by-chain-replacement-is-reported` (M4b; R7-37 as reviewed, release R2): X capped in chain c; (i) X is the acceptor and accepts the peer's DATA_RK under c (line 737); (ii) X is the proposer and accepts a frame under c + 1 (lines 749, 750; W4 step 4): each call's `Released` carries `CapReleased`, and `view().capped` is false after it.
- `m4-limit-ends-only-by-chain-replacement-read-from-view` (M4b): a session at Wait/LIMIT refuses a send with `Err(Reject(M10))` and `view().limit` is true; frames that do not replace the sending chain leave `view().limit` true and carry no notice; the peer's proposal accepted (Wait/RX_P) makes `view().limit` false, no `CapReleased` is carried for it, and the same body is then sent (1.5 item 5).
- `m4-limit-level-allows-proposal-sends` (M4b): X capped at the first entry of block 2^19 - 1 in Turn, a body refused with `Err(Capped)`; Y's RESYNC releases the cap (`CapReleased`); `view().capped` and `view().limit` are both false; the held body offered again is sent as the DATA_RK proposal; in Proposing at LIMIT `view().limit` stays false while entries remain, each send repeats the DATA_RK, and after the last entry is used `view().limit` is true and the next send is `Err(Reject(M10))`.
- `m4-reboot-after-step-keeps-session`: a reboot of the acceptor after accepting, and of the proposer after proposing, leaves both able to exchange frames under c + 1 (e3, e3b).
- `m4-power-loss-at-every-mutation`: a scripted conversation with three steps (one absorbing a key placed with `test_push_queued_key`) survives a power loss at every medium mutation: no entry reused, no body twice, both parties reach the same cs.

**Ignored tests.** None to turn green. `e16_eviction_is_oldest_first_when_the_newcomer_is_oldest` stays ignored (R7-09).

**Reviewer experiments now covered** (`stages/03_verify/output/experiments/m4_review.rs`): e1, e2, e3, e3b, e4, e5, e6 (`m4-s9.2-ratchet-16` with R7-07 item 2), e7, e7b, e8, e8b, e9, e10, e11; e12 by `f0-pin-three-steps`.

**Mutations for Stage E.** (1) cadence (a) counts RESYNC; (2) cadence count not zeroed at the epoch change; (3) turn parity inverted; (4) the echo rows compare X but not absorb; (5) the proposer pops at acceptance; (6) the receiver does not store X; (7) `RK_c` kept after the step; (8) `x_c` kept after Wait/RX_P; (9) retention ends at 63; (10) retention ends at 65; (11) the retained chain keeps its `RSK`; (12) LIMIT evaluated only when the position changes (lost at reboot); (13) a saturating add at c = 2^32 - 1; (14) the zero-DH check removed; (15) Proposing/RX_D(c+1) does not switch; (16) A not reset at the switch; (17) the cold record not written on the proposal; (18) R-04 without `ShowError`; (19) `CapReleased` not emitted on a release by chain replacement; (20) `view().limit` read from a RAM flag set at the refusal; (21) the epoch-limit refusal returned as `Reject(M10)` instead of `EpochLimit`. The M4 review's thirteen survivors (MU1 to MU18 of `m4_ratchet_review.md` minus the five caught) are added by the Stage E reviewer.

**Gates.** Section 2 Stage D checks with `<m> = m4`, run after M4a with check 8 limited to the M4a units and the mutable paths of M4a, and after M4b with all units and the mutable paths of M4a and M4b together (against `ORACLE_m4b`, 5.1); `make conformance MILESTONE=m4`; `make conformance-done` (F0, M3 and earlier).

**Acceptance (Stage E, once after M4b).** Every M4 unit passes by name; every row is checked as a pure transition and as a committed one; the cold record is written exactly at the 1.1 write points (the reviewer counts cold programs in the medium log over a ten-step run); every erasure point of the cold table holds (`contains` on the stored plaintext); every mutation killed or shown equivalent.

### 4.4 M5: the Braid over the chunker (§10, §11, rulings Part 5), in two Stage D parts

**Files.** M5a fills `crates/cairn-core/src/braid/{sender,receiver,transport}.rs` only (`braid/mod.rs` and `braid/auth.rs` are protected, 1.6). M5b fills `session/{send,receive,compose}.rs` and `session.rs` (`on_slot`, `request_healing`, the CHUNK and ACK paths, the absorb-queue wiring of 1.7, the reseeding commit). Conformance: `conformance/tests/m5.rs`, `conformance/tests/m5/{sender_rows,receiver_rows,machine,transport,session,failures,property}.rs`. Readers used: the existing `spec::suite_constant("Healing cadence")` (line 61) and `spec::table_after` (the §10.5 allowance table and the §13 rows), and `spec::braid_last_index() -> u8`, parsed from "rateless up to index N" of line 908, which the F0 oracle author adds with `record_bounds` (Section 5: `conformance/src/spec.rs` is written only in F0 Stage A). Prerequisite: M5-PIN (4.0) for `m5-braid-info-strings-match-pinned-text`.

**Interfaces.** 1.6.3 as frozen by F0. Row units call `braid::on_event` directly (M5a); §13 units and the session units go through two `Session`s from `establish_full` (M5b).

**Allowed `NotImplemented` after M5:** none in `cairn-core` outside Tasks 14 and 15 (pairing, node); the `NotImplemented` variants stay until Task 15's Step F (Phase 1 plan).

**Units (112): M5a 80, M5b 32.**

Ek-sending rows (M5a, `m5/sender_rows.rs`, lines 841 to 862):
- `m5-s10.3-sender-01`: KeysUnsampled/DUE with fewer than two queued keys and the RNG passing: transition 1, HDR object = header and `MacHdr`, emission of HDR(e) starts, KeysSampled with slots dk, hdr, ek (R7-16 guard).
- `m5-s10.3-sender-02`: KeysUnsampled/DUE with fewer than two keys and the RNG failed: `ShowError(BraidDueRngFailed)`, DUE stays pending, KeysUnsampled.
- `m5-s10.3-sender-03`: KeysUnsampled/Other (a repeated ACK(CT2, e-1) included): `DropB01`, state unchanged.
- `m5-s10.3-sender-04`: KeysSampled/SLOT: `SendChunk` of the next HDR(e) index; allowance used + 1.
- `m5-s10.3-sender-05`: KeysSampled/C(CT1, e) for a chunk of any index: transition 2, HDR emission stops (hdr slot cleared), EK emission starts, HeaderSent (M5-F6, e04).
- `m5-s10.3-sender-06`: KeysSampled/C*(CT1, e): transitions 2 and 3, ct1 stored, `OweAck` for CT1(e), EK emission starts, Ct1Received.
- `m5-s10.3-sender-07`: KeysSampled/Other: `DropB01`.
- `m5-s10.3-sender-08`: HeaderSent/SLOT: the next EK(e) chunk.
- `m5-s10.3-sender-09`: HeaderSent/C(CT1, e): buffer only, HeaderSent.
- `m5-s10.3-sender-10`: HeaderSent/C*(CT1, e): transition 3, ct1 stored, `OweAck` CT1(e), Ct1Received.
- `m5-s10.3-sender-11`: HeaderSent/Other: `DropB01`.
- `m5-s10.3-sender-12`: Ct1Received/SLOT: the next EK(e) chunk.
- `m5-s10.3-sender-13`: Ct1Received/Late(CT1, e): `OweAck` CT1(e) again; the chunk is not pushed.
- `m5-s10.3-sender-14`: Ct1Received/C(CT2, e): transition 4, EK emission stops (ek slot cleared), EkSentCt1Received.
- `m5-s10.3-sender-15`: Ct1Received/C*(CT2, e): transition 4 then the EkSentCt1Received C* row: NoHeaderReceived on a passing `VfyCt`, Halted otherwise.
- `m5-s10.3-sender-16`: Ct1Received/Other: `DropB01`.
- `m5-s10.3-sender-17`: EkSentCt1Received/C(CT2, e): buffer only.
- `m5-s10.3-sender-18`: EkSentCt1Received/C*(CT2, e) with `VfyCt` passing on the updated authenticator: transition 5, `Decaps`, K = `KDF_OK(ss, e)`, the updated authenticator kept, `OutputKey { confirmed: true }`, dk cleared, `OweAck` CT2(e), e := e + 1, NoHeaderReceived, `EpochAdvanced { reseed: true }`; checks B-05, R-05, B-04 in that order.
- `m5-s10.3-sender-19`: EkSentCt1Received/C*(CT2, e) with `VfyCt` failing: the updated authenticator discarded, `Halt(Table(B04))`, no key output.
- `m5-s10.3-sender-20`: EkSentCt1Received/Other and SLOT: `DropB01` for a frame, nothing for SLOT.

Ek-receiving rows (M5a, `m5/receiver_rows.rs`, lines 866 to 892):
- `m5-s10.3-receiver-01`: NoHeaderReceived/C(HDR, e): buffer only.
- `m5-s10.3-receiver-02`: NoHeaderReceived/C*(HDR, e) with `VfyHdr` passing: transition 6, header stored, HeaderReceived, no Encaps1 (R7-15).
- `m5-s10.3-receiver-03`: NoHeaderReceived/C*(HDR, e) with `VfyHdr` failing: `Halt(Table(B02))`.
- `m5-s10.3-receiver-04`: NoHeaderReceived/Late(CT2, e-1): `OweAck` CT2(e-1) again.
- `m5-s10.3-receiver-05`: NoHeaderReceived/Other: `DropB01`.
- `m5-s10.3-receiver-06`: HeaderReceived/SLOT with fewer than two keys and the RNG passing: transition 7, Encaps1, K = `KDF_OK(ss, e)`, the authenticator updated, `OutputKey { confirmed: false }`, CT1(e) emission starts with its first chunk, Ct1Sampled (R7-15, R7-16).
- `m5-s10.3-receiver-07`: HeaderReceived/SLOT with fewer than two keys and the RNG failed: `ShowError(BraidSlotRngFailed)`, nothing sent, no allowance used, HeaderReceived.
- `m5-s10.3-receiver-08`: HeaderReceived/Late(CT2, e-1): `OweAck` CT2(e-1) again.
- `m5-s10.3-receiver-09`: HeaderReceived/Other: `DropB01`.
- `m5-s10.3-receiver-10`: Ct1Sampled/SLOT: the next CT1(e) chunk.
- `m5-s10.3-receiver-11`: Ct1Sampled/C(EK, e): buffer only.
- `m5-s10.3-receiver-12`: Ct1Sampled/C*(EK, e) with SHA3-256 of ek_vector then ek_seed equal to hek: transition 10, ek vector stored, EkReceivedCt1Sampled.
- `m5-s10.3-receiver-13`: Ct1Sampled/C*(EK, e) with the hash differing: `Halt(Table(B03))`.
- `m5-s10.3-receiver-14`: Ct1Sampled/A(CT1, e): transition 8, CT1 emission stops, Ct1Acknowledged.
- `m5-s10.3-receiver-15`: Ct1Sampled/Other, an HDR chunk included: `DropB01`, not a halt (e16).
- `m5-s10.3-receiver-16`: Ct1Acknowledged/C(EK, e): buffer only.
- `m5-s10.3-receiver-17`: Ct1Acknowledged/C*(EK, e) with the hash equal: transition 11, Encaps2, `MacCt`, the Encaps1 state cleared, CT2(e) emission starts, Ct2Sampled.
- `m5-s10.3-receiver-18`: Ct1Acknowledged/C*(EK, e) with the hash differing: `Halt(Table(B03))`.
- `m5-s10.3-receiver-19`: Ct1Acknowledged/Other, a repeated A(CT1, e) included: `DropB01`.
- `m5-s10.3-receiver-20`: EkReceivedCt1Sampled/SLOT: the next CT1(e) chunk.
- `m5-s10.3-receiver-21`: EkReceivedCt1Sampled/A(CT1, e): transition 12, Encaps2, `MacCt`, the Encaps1 state cleared, CT2(e) emission starts, Ct2Sampled.
- `m5-s10.3-receiver-22`: EkReceivedCt1Sampled/Other: `DropB01`.
- `m5-s10.3-receiver-23`: Ct2Sampled/SLOT: the next CT2(e) chunk.
- `m5-s10.3-receiver-24`: Ct2Sampled/A(CT2, e) and Ct2Sampled/ABS(e): transition 13, `Confirm { epoch: e }`, e := e + 1, KeysUnsampled, `EpochAdvanced { reseed: true }`; B-05 checked first.
- `m5-s10.3-receiver-25`: Ct2Sampled/Other: `DropB01`.

Machine and transport rules (M5a, `m5/machine.rs`, `m5/transport.rs`):
- `m5-object-id`: `object_id(e, kind)` follows line 829 for e in {1, 2, 2^14 - 1, 2^14, 2^64 - 1} and all four kinds.
- `m5-object-sizes-equal-frames`: the HDR, EK, CT1 and CT2 objects the machine builds have the lengths `spec::frame_total` gives for the four §10.2 tables.
- `m5-header-is-library-pk1`: the header equals `mlkem768_inc` pk1, and hek equals SHA3-256 of ek_vector followed by ek_seed (revision 6, line 801).
- `m5-update-into-temporary-commits-only-on-pass`: after a failing `VfyCt` the authenticator in the outcome equals the one before; after a passing one it equals `updated(e, K)` (deviation 5 of §10).
- `m5-output-key-kdf`: both parties' `OutputKey` for epoch e equal `KDF_OK(ss, e)` computed by the test from the decapsulated secret.
- `m5-confirmed-rules`: the ek sender's key is confirmed at transition 5; the ek receiver's is unconfirmed at transition 7 and confirmed only by A(CT2, e) or ABS(e) (§10.4).
- `m5-dk-erased-at-transition-5`: the outcome of transition 5 has no dk slot.
- `m5-encaps-secret-erased-at-encaps2`: the outcomes of transitions 11 and 12 have no Encaps1 slot.
- `m5-b-init-erased-at-init`: `braid::init` takes `B_init` by value, and no field of the returned `BraidCold` equals it.
- `m5-due-after-cadence-of-user-frames`: `due` becomes true at the cadence of `spec::suite_constant("Healing cadence")` frames carrying a user body (DATA, DATA_RK with a body of at least 1 byte), not one frame earlier; empty DATA_RK, CHUNK, ACK and RESYNC frames are not counted (line 907).
- `m5-emission-restarts-after-last-index`: after the chunk with index `spec::braid_last_index()` (line 908) the next SLOT emits index 0.
- `m5-allowance-per-party`: emission stops after `n_A` chunk frames for the ek sender and `n_B` for the ek receiver, for every profile and both loss classes, read from the §10.5 table by the reader.
- `m5-refill`: with the allowance used up, no chunk until the cadence count of further user-body frames, then a new allowance of the same size (line 936).
- `m5-acks-do-not-count`: owed ACKs sealed do not change `allowance_used`.
- `m5-chunk-payload-length-rule`: payload = min(P, max(32, object_len)); HDR is one chunk of its full length on every profile; CT2 is one chunk where P is at least its length and two equal chunks on MeshCore (R7-17, e03, e17b).
- `m5-epoch-wrap-halts`: at e = 2^64 - 1, transitions 5 and 13 return `Halt(Table(B05))` (e10).
- `m5-epoch-wrap-changes-nothing-else`: that outcome has no `OutputKey`, `OweAck`, `SendChunk` or state change other than the halt (R7-13).
- `m5-transition-7-only-at-slot`: completing the header does not run Encaps1; the next SLOT does (R7-15).
- `m5-header-received-retries-after-rng-failure`: a SLOT with the RNG failed then a SLOT with it passing takes transition 7 (e11).
- `m5-no-new-epoch-at-queue-length-two`: KeysUnsampled/DUE with two queued keys does nothing (e12).
- `m5-due-stays-pending-at-queue-length-two`: once the queue holds one key, the next evaluation takes transition 1 without a new user request.
- `m5-transition-7-waits-at-queue-length-two`: HeaderReceived/SLOT with two keys sends nothing, uses no allowance, draws nothing, shows no error.
- `m5-queue-two-and-rng-failed-shows-no-error`: with two keys and the RNG failed, DUE and HeaderReceived/SLOT show no error (R7-16 rows partition the event).
- `m5-halt-order-at-transition-5`: B-05, R-05 and a failing `VfyCt` together give B-05; R-05 and a failing `VfyCt` give R-05; a failing `VfyCt` alone gives B-04 (R7-35).
- `m5-transition-7-with-full-queue-is-none-not-halt`: transition 7 with two keys yields no effect, never R-05.
- `m5-late-without-row-is-b01`: a Late chunk in a state that has no Late row is `DropB01` and not pushed (R7-18).
- `m5-braid-info-strings-match-pinned-text`: the info strings of `KDF_AUTH`, `KDF_OK`, `MacHdr`, `MacCt` equal those built from `PROTOCOL_INFO` (line 775, read by a reader) as the pinned Braid text defines them; the test cites the Braid section of each, and `make braid-pin` checks the text is the pinned one (R7-28).
- `m5-due-rng-failed-shows-error`: DUE with fewer than two keys and the RNG failed returns `ShowError(BraidDueRngFailed)` (R7-14).
- `m5-slot-rng-failed-shows-error`: HeaderReceived/SLOT with fewer than two keys and the RNG failed returns `ShowError(BraidSlotRngFailed)` (R7-14).
- `m5-reassembler-per-session-max-two`: a `Transport` holds at most two objects in progress; a chunk of a third is C-07 and the two are kept (line 979).
- `m5-two-epochs-alternate-roles`: two machines wired back to back complete epoch 1 with I as ek sender and epoch 2 with R, and both test-held queues hold the same two keys (e01). It stays in M5a: the Braid never holds the queue (1.7), so the test models each party's queue itself, passes its length in `BraidRam::queue_len` at every call, and asserts before each call that the length it passes follows R7-16 (a key pushed at each key output, none popped in this test, at most two) (N28).
- `m5-transport-never-panics`: 10,000 seeded random chunk headers and payloads (random k, index, `object_len`, payload length, kind, epoch, truncations) offered to a `Transport` in each of the eleven Braid states never panic, return a §13 C-0x row or an accepted chunk, and leave at most two objects in progress (N22).
- `m5-one-epoch-lossless`: one lossless epoch gives equal keys, both confirmed at the end.
- `m5-lost-chunk-recovered-by-parity`: with one EK data chunk lost, parity chunks complete the object (e02).
- `m5-hostile-chunks-and-acks-never-panic`: 10,000 seeded random chunks and ACKs in every state never panic and change state only through a row (e13).

§13 rows (M5b, `m5/failures.rs`, session level, each also asserting the entry is consumed and nothing else changed unless the row halts):
- `m5-s13-b-01`: a chunk or ACK not expected in the state or epoch is dropped, consumed, not pushed (e06, e06b, e07, e07b).
- `m5-s13-b-02`: a failing `VfyHdr` halts; Halted stored in the consuming commit (e14c).
- `m5-s13-b-03`: an EK hash differing from hek halts (e14d).
- `m5-s13-b-04`: a failing `VfyCt` halts, the stored authenticator unchanged, no key in the queue (e14, e14b).
- `m5-s13-b-05`: a transition that would wrap the epoch halts; Halted stored.
- `m5-s13-c-01`: a CHUNK plaintext shorter than the chunk header plus 32, or a payload above 249, is dropped with C-01 (R7-18 order).
- `m5-s13-c-02`: k = 0 or k > 64 is C-02.
- `m5-s13-c-03`: index 255 is C-03.
- `m5-s13-c-04`: `object_len` 0, above 16,384, or above k x payload is C-04 (the limit parsed from the C-04 row of the §13 table, line 1048, through `spec::table_after`).
- `m5-s13-c-05`: a chunk of an object in progress with a different k, `object_len` or payload length is C-05 and the earlier partial object is kept.
- `m5-s13-c-06`: a Braid object chunk with the wrong `object_len` or k for its kind is C-06 (e18).
- `m5-s13-c-07`: the per-session reassembly cap reached is C-07, objects in progress kept (the global cap is Task 15's `m7-global-reassembly-cap`).
- `m5-s13-c-08`: a duplicate chunk, or a Late chunk, is accepted without effect, not pushed if Late, re-ACKed where the row says, and consumed.

Session rules (M5b, `m5/session.rs`, `m5/property.rs`):
- `m5-braid-object-checks`: for each of the four kinds, a wrong `object_len` and a wrong k are C-06 before any storage (Phase 0 Minor 4).
- `m5-chunk-pushed-only-if-expected`: a chunk of an object the state does not expect is B-01 and occupies no reassembler slot (e08).
- `m5-late-chunk-not-pushed-and-reacks`: Late(CT1, e) at Ct1Received and Late(CT2, e-1) at NoHeaderReceived are re-ACKed in the emission commit and not pushed (e09, e09b).
- `m5-discard-on-epoch-advance-and-halt`: the reassembler is empty after transition 5, after transition 13 and after a halt.
- `m5-reassembler-empty-after-reboot`: partial objects are gone after a reboot; the Braid state is the stored one.
- `m5-halt-halts-the-session`: a Braid halt makes the whole session Halted: no frame sent or accepted (line 894).
- `m5-lost-absorbing-proposal-does-not-halt`: R7-16's sequence (two keys each, the turn holder's absorbing DATA_RK lost, its HDR chunk delivered) ends without a halt and the next proposal heals.
- `m5-third-key-halts-before-any-change`: with two keys placed by `test_push_queued_key`, a key output halts with `HaltedBy(Ruled(R05))`, consumes the entry, and changes nothing else (e12b).
- `m5-halt-discards-earlier-steps`: a frame accepted under c + 1 by the proposer (which would switch the ratchet, steps 5 to 8 of 1.7) whose CHUNK completes an object that halts (B-02): the receipt commit holds the pre-frame ratchet state (stored sending epoch still c, A, heard and the limiter unchanged), the consumed entry and halted = 1; the call returns `Err(HaltedBy(..))` with the row R7-35's order picks (N8).
- `m5-due-evaluated-at-slot`: with DUE's condition true (`request_healing` called, or the R7-25 cadence met) and the state KeysUnsampled, `send_message` and `poll` sample nothing and write no cold record; the next `on_slot` performs transition 1 in its commit; with the condition still true after a failed RNG, the following `on_slot` evaluates it again (N9).
- `m5-chunk-released-only-after-commit`: with `fail_at` on each mutation of an `on_slot`, no chunk is released, `encode_state()` is unchanged by the call, and after a reboot the loaded state is one of the two states of B6.
- `m5-ack-released-only-after-commit`: with `fail_at` on each mutation of the emission commit of an ACK, no ACK is released; the body or effect of the receipt commit stands.
- `m5-reseed-at-completed-epoch`: the hot commit of transitions 5 and 13 is a reseeding commit when the RNG passes: the new wrap key read from the in-memory medium differs from `Expand(wk_g, "cairn/v1/store/next", 32)` (§8 Decision r3, line 664).
- `m5-cold-written-at-transitions-only`: a chunk that does not complete an object writes no cold record; each transition writes one.
- `m5-braid-state-stored-and-restored`: a reboot in each of the eleven states restores the state, epoch, authenticator and slots, and emission resumes at the stored index.
- `m5-cadence-a-counts-chunk-and-ack`: CHUNK and ACK frames count toward cadence (a) (R7-25).
- `m5-limit-refuses-chunk-and-ack`: at LIMIT no CHUNK or ACK is sealed; SLOT does nothing and uses no allowance (R7-33).
- `m5-chunk-respects-send-cap`: while capped no CHUNK or ACK is sealed; SLOT does nothing and uses no allowance; an owed ACK stays owed.
- `m5-power-loss-at-every-mutation`: two Braid epochs with 20% seeded chunk loss survive a power loss at every medium mutation: no entry reused, both parties output the same keys and end with equal queues.

**Ignored tests.** None.

**Reviewer experiments now covered** (`stages/03_verify/output/experiments/m5_review_experiments.rs`, written against the deleted API and therefore ported, not run): e01, e02, e03, e04, e05 (`m5-s13-c-0x`), e06, e06b, e07, e07b, e08, e09, e09b, e10, e11, e12, e12b, e13, e14, e14b, e14c, e14d, e16, e17 (`m5-object-id`, `m5-object-sizes-equal-frames`), e17b, e18; e19 by `f0-pin-authenticator`.

**Mutations for Stage E.** (1) the authenticator update kept on a failing `VfyCt`; (2) kind codes HDR and EK swapped in `object_id`; (3) owed ACKs counted against the allowance; (4) refill one frame early; (5) DUE as a pulse cleared at the first evaluation; (6) the HeaderReceived/SLOT queue guard removed; (7) R-05 checked before B-05; (8) a Late chunk pushed; (9) the reassembler not discarded at transition 13; (10) dk kept after transition 5; (11) the receiver's key confirmed at transition 7; (12) transition 13 on an ACK of another epoch; (13) hek over ek_seed then ek_vector; (14) the 32-byte payload floor ignored; (15) emission restarting after index 255; (16) transition 7 at header completion; (17) ABS routed in a state other than Ct2Sampled; (18) a halt at step 9 that keeps the ratchet switch of step 5 (N8); (19) DUE evaluated in `poll`. The M5 review's fourteen survivors are added by the Stage E reviewer.

**Gates.** Section 2 Stage D checks with `<m> = m5` (run after M5a with only the M5a units required to pass, and after M5b with all); `make conformance MILESTONE=m5`; `make conformance-done`; `make braid-pin` (prints the hash match, or "skipped" where the saved page is absent).

**Acceptance (Stage E, once after M5b).** Every M5 unit passes by name; the identifiers follow the R7-18 order; the halt order follows R7-35; every slot of the cold table is cleared at its erasure point (`contains` on the stored plaintext for dk and the Encaps1 state); the reassembler is never stored; every mutation killed or shown equivalent.

## 5. Order, dependencies and path ownership

### 5.1 Order

| # | Task | Tier | Depends on | Runs in parallel with |
|---|---|---|---|---|
| 1 | P0 integration base | Sonnet | the store's rulings round (`fix/m1-store-rulings`, fallible reads included) has passed its implementation review and is merged (Q-13, settled) | 2 |
| 2 | M5-PIN Braid text pin | Sonnet (controller commits) | none | 1, 4, everything up to M5 Stage C |
| 3 | Controller rulings Q-1, Q-2, Q-6, Q-7, Q-13, Q-14 | controller | this plan | **done** (settled, Section 6) |
| 3a | R7-37 review | Opus | R7-37 | **done**: ADOPT WITH CHANGE (`stages/03_verify/output/r7_37_review.md`), folded into 1.4, 1.5, 4.2, 4.3, Section 7; F0 Stage C does not wait on it |
| 3b | Controller ruling Q-18 (heap-scan tests); the other open points by the stage Section 6 names | controller | this plan | 1, 2; Q-18 needed before row 5 |
| 4 | C0 retirements, `gen_checklist` line, rulings recorded | Sonnet (controller reviews, commits) | 1, 3 | 2 |
| 5 | F0 Stage A oracle and skeleton | Opus | 4, 3b | 2 |
| 6 | F0 Stage B red | Sonnet | 5 | 2 |
| 7 | F0 Stage C oracle review and freeze `ORACLE_f0` | Opus review; Sonnet freeze | 6 | 2 |
| 8 | F0 Stage D | Opus | 7 | 9, 12, 14 (Stage A to C of M3, M4, M5) |
| 9 | M3 Stage A, B, C review | Opus author, Sonnet red, Opus review | 7 | 8, 12, 14 |
| 10 | F0 gaming checks, Stage E, Stage F (F0 landed) | Sonnet, Opus, Sonnet | 8 | 9, 12, 14 |
| 11 | M3 freeze `ORACLE_m3`, Stage D, gaming, E, F (M3 landed) | Sonnet, Opus, Sonnet, Opus, Sonnet | 9, 10 | 13a, 14 |
| 12 | M4 Stage A, B, C review | Opus, Sonnet, Opus | 7 | 8 to 11, 14 |
| 13a | M4 freeze `ORACLE_m4` (on F0 landed), M4a Stage D, M4a gaming checks (M4a units only) | Sonnet, Opus, Sonnet | 10, 12 | 11, 14, 15 |
| 13b | `ORACLE_m4b` (on M3 landed), M4b Stage D, gaming, Stage E (whole M4), Stage F (M4 landed) | Sonnet, Opus, Sonnet, Opus, Sonnet | 11, 13a | 15 |
| 14 | M5 Stage A, B, C review | Opus, Sonnet, Opus | 7, 2 | 8 to 13a |
| 15 | M5 freeze `ORACLE_m5` (on M3 landed), M5a Stage D, M5a gaming checks (M5a units only) | Sonnet, Opus, Sonnet | 11, 14 | 13a, 13b |
| 16 | `ORACLE_m5b` (on M4 landed), M5b Stage D, gaming, Stage E (whole M5), Stage F | Sonnet, Opus, Sonnet, Opus, Sonnet | 13b, 15 | none |

**Where each oracle branch starts.** The M3, M4 and M5 oracle branches are cut from `ORACLE_f0`, so their authors work against the frozen skeleton while F0 is in Stage D. A milestone's oracle is **frozen only on top of a landed base**: before the freeze commands of Stage C, the controller merges `rebuild/base` (with F0 landed for M3 and M4; with M3 landed for M5) into the oracle branch, re-runs Stage B there (every new unit `not-implemented` or, for units the base already satisfies, `pass`, each such unit named in `progress.md` and confirmed by the oracle reviewer as legitimate), and then hashes. So `ORACLE_<m>..<tip>` contains only the milestone's own work and gaming check 2 stays exact.

**Two-part milestones (M4, M5).** The pattern is the same for both. Part a's branch (`rebuild/m4a-impl`, `rebuild/m5a-impl`) is cut from the milestone's oracle tag and touches only part a's paths; part a's gaming checks run with check 8 limited to part a's units (`progress.md` lists them; the other units stay `not-implemented` and are reported, not failed). When the next base lands (M3 for M4b; M4 for M5b), the controller merges `rebuild/base` into the milestone's oracle branch, re-runs `shasum -a 256 -c` against the existing `oracle.sha256` (it must pass unchanged: the oracle files are not touched by the landed milestone), commits that merge as **`ORACLE_m4b`** or **`ORACLE_m5b`**, and cuts the part b branch from it with part a's tip merged in (no conflict is possible: the paths are disjoint, 5.2). Part b's gaming checks run against the part b tag with the mutable paths of both parts together. Stage E reviews the part b diff `ORACLE_<m>b..<tip>` plus `ORACLE_<m>..<part a tip>`, once.

**Agents at once.** The controller keeps at most six running. The first peak is rows 8 to 14: the F0 worker, three oracle authors, and at most two of {a Stage B run, an oracle reviewer}. The second is rows 11, 13a and 15: the M3 worker, the M4a worker, the M5a worker, and at most three gaming, review or freeze agents. If a choice is needed, M3 comes first (it is on the path of everything after it), then M4a, then M5's oracle.

### 5.2 Path ownership per stage

"Writes" means the only paths the stage may create, change or delete. Every Stage D worker may also add new test files under `crates/cairn-core/tests/` and edit `stages/02_build/loop/<m>/progress.md`; the M3, M4b and M5b workers may add new files under `crates/cairn-core/src/session/`. Everything else is read-only for it.

| Stage | Writes | Never writes |
|---|---|---|
| P0 | `rebuild/base` merge commits; `stages/02_build/loop/f0/store_api.md`; its record in `docs/sessions/` | any file content beyond conflict resolution in `Cargo.lock`, `docs/` |
| C0 | `crates/cairn-core/tests/{m2_send_and_state,resync,review_m2,review_m2_fix,ratchet,braid,kept_derivations}.rs` (the retired tests and their now-unused `use` lines only), `conformance/tests/m2_constants.rs` (the retired lines and the import of 1.9 only), `scripts/gen_checklist.py` (one line), `stages/00_design/output/decisions.md`, `stages/03_verify/output/experiments/retired_by_rebuild_2026-11-21.rs` | `crates/*/src`, every other file under `conformance/` |
| M5-PIN | `docs/spec/refs/mlkembraid.sha256`, `scripts/braid_text_pin.py`, `Makefile` (target `braid-pin` only) | everything else |
| F0 A | `crates/cairn-core/src/**` (skeleton, type files, `lib.rs`, `git mv` of `braid.rs`, delete `braid_machine.rs`, the moves to `resync/legacy.rs` and `ratchet/legacy.rs`, the `ReplyLimiter` bodies in `resync/sender.rs`), `crates/cairn-core/Cargo.toml` (feature `test-hooks`), `conformance/Cargo.toml` (feature only), `conformance/src/spec.rs`, `conformance/tests/spec_reader.rs` (Q-7), `conformance/tests/f0.rs`, `conformance/tests/f0/`, one added test in `conformance/tests/m2_heap_scan.rs` (Q-18), `stages/02_build/loop/f0/` | `Cargo.lock` beyond what the feature changes, `scripts/`, `docs/`, every other existing test |
| M3 A | `conformance/tests/m3.rs`, `conformance/tests/m3/`, one added test in `conformance/tests/m2_heap_scan.rs` (Q-18), `stages/02_build/loop/m3/` | `crates/`, `conformance/src/`, every other milestone's paths |
| M4 A, M5 A | `conformance/tests/<m>.rs`, `conformance/tests/<m>/`, `stages/02_build/loop/<m>/` | `crates/`, `conformance/src/`, `conformance/tests/m2_heap_scan.rs`, every other milestone's paths |
| Stage B, gaming checks | `stages/02_build/loop/<m>/progress.md`, `gaming_checks.txt` | everything else |
| Stage C freeze, Stage F | controller: `stages/02_build/loop/<m>/{oracle.sha256,checklist.json}`, `stages/02_build/loop/protected_paths.txt`, the `#[ignore]` lines of 4.2, `docs/status.md`, the two READMEs of Stage F | crates source |
| F0 D | `crates/cairn-core/src/{session.rs, session/commit.rs, session/send.rs, session/receive.rs, session/compose.rs, codec.rs, codec/hot.rs, codec/cold.rs, resync/legacy.rs and ratchet/legacy.rs (wiring only, 1.6), ratchet/machine.rs (AbsorbQueue only), braid/sender.rs (init only), chain.rs, chain/recv.rs, skipped.rs}` | the protected type files of 1.6, `node.rs`, `frame.rs`, `combine.rs`, `labels.rs`, `fastlink.rs`, `profile.rs`, `audit.rs` |
| M3 D | `resync/sender.rs`, `resync/receiver.rs`, delete `resync/legacy.rs`, `session.rs`, `session/{commit,send,receive,compose}.rs` and new `session/` files, `chain.rs`, `chain/recv.rs`, `skipped.rs` | `codec/`, `ratchet/`, `braid/` |
| M4a D | `ratchet/machine.rs` | everything else under `crates/` |
| M4b D | `ratchet/machine.rs`, delete `ratchet/legacy.rs`, `session.rs`, `session/{commit,send,receive,compose}.rs` and new `session/` files, `chain.rs`, `chain/recv.rs`, `skipped.rs` | `codec/`, `resync/`, `braid/` |
| M5a D | `braid/sender.rs`, `braid/receiver.rs`, `braid/transport.rs` | everything else under `crates/` |
| M5b D | `session.rs`, `session/{commit,send,receive,compose}.rs` and new `session/` files | `codec/`, `resync/`, `ratchet/`, `braid/` |

**Parallel rows checked for disjoint writes.** Each pair of rows that 5.1 lets run at once, with the paths each writes:

| Rows at once | Writes of the first | Writes of the second | Shared path |
|---|---|---|---|
| 1 P0 and 2 M5-PIN | merge commits, `stages/02_build/loop/f0/store_api.md`, `docs/sessions/` | `docs/spec/refs/mlkembraid.sha256`, `scripts/braid_text_pin.py`, `Makefile` | none (P0 resolves no conflict in `Makefile`; one found stops P0 for the controller) |
| 4 C0 and 2 | `crates/cairn-core/tests/`, `conformance/tests/m2_constants.rs`, `scripts/gen_checklist.py`, `decisions.md`, the retired-tests file | as above | none |
| 8 F0 D and 9, 12, 14 (oracle authors) | `crates/cairn-core/src/` | `conformance/tests/<m>*`, `stages/02_build/loop/<m>/`; M3 A one test in `m2_heap_scan.rs` | none (F0 A, not F0 D, wrote `m2_heap_scan.rs`, and row 5 ended before row 9 began) |
| 9 M3 A and 12 M4 A and 14 M5 A | `conformance/tests/m3*`, `m2_heap_scan.rs` | `conformance/tests/m4*`, `conformance/tests/m5*` | none |
| 11 M3 D and 13a M4a D | `resync/`, `session*`, `chain*`, `skipped.rs` | `ratchet/machine.rs` | none |
| 11 M3 D and 14 | `crates/cairn-core/src/` | `conformance/tests/m5*` | none |
| 13a M4a D and 15 M5a D | `ratchet/machine.rs` | `braid/{sender,receiver,transport}.rs` | none |
| 13b M4b D and 15 M5a D | `ratchet/`, `session*`, `chain*`, `skipped.rs` | `braid/{sender,receiver,transport}.rs` | none |
| any two Stage C freezes or Stage F | `stages/02_build/loop/protected_paths.txt`, `docs/status.md` | the same | shared; both are the controller's own commits, made one at a time |

M4a and M4b never run at once (13b depends on 13a), nor M5a and M5b (16 depends on 15), so `ratchet/machine.rs` and the `session` files each have one writer at a time.

A Stage D worker that finds the codec wrong (a field of 1.1 cannot carry a value its milestone needs) stops: the codec is F0's and was reviewed; a change goes back through an F0 fix with its own review.

## 6. Risks and open points

Each point is a question with this plan's recommended answer. Points marked **before C0** must be ruled before task C0; the others may be ruled before the stage named.

**Q-1 (settled by the controller; R7-37 reviewed). No message queue.** The controller ruled that the core holds no queue, and the R7-37 review (`stages/03_verify/output/r7_37_review.md`, ADOPT WITH CHANGE, done before F0 Stage C as N26 asked) extended it: neither `Session` nor `Node` holds a message queue in Phase 1; `Node::send` returns `Err(Capped)` to the application; `NodeConfig::max_queued`, `CoreError::QueueFull` and `m7-capped-queue-is-bounded` are not frozen; `m7-waiting-message-shown-unsent-after-reboot` is not written (no `Node` test can see a message the node never held). The frozen semantics of `Capped`, `CapReleased`, `CappedAtLoad` and `SessionView.capped` are in 1.5, and the gap the review left (what ends a LIMIT refusal) is closed there, item 5. The R7-37 review row of 5.1 is done; F0 Stage C does not wait on it. Section 7 records that the original Phase 1 plan's Review Focus 2 and Task 15 are amended by this ruling.

**Q-2 (settled by the controller). Retire the tests of 1.9** in one recorded controller commit, C0 (4.0), with B8's corrections (`e15`, `v01`, the `ResyncSend` lines of `conformance/tests/m2_constants.rs` and the imports they leave unused; `session_proposes_on_the_33rd_frame_and_the_peer_reads_it` kept), the list re-derived by the scan of 1.9 on P0's merged tree including `conformance/tests`; every retired body kept in `stages/03_verify/output/experiments/retired_by_rebuild_2026-11-21.rs`, each property mapped to its replacing unit.

**Q-3 (before M3 Stage A). Boot-RESYNC pacing.** R7-01 seals the boot RESYNC at `load`; the rulings file notes (line 1027) that a node with 64 sessions then seals and transmits up to 64 RESYNCs at every boot, one block of each chain, and a boot loop becomes a burst per boot on a duty-cycled carrier. *Recommended:* keep R7-01 as ruled in the core (seal at `load`, G8), and put pacing in Task 15: `Node::boot` may hold the sealed boot RESYNCs in RAM and release them at the carrier's pace. That is safe: a sealed frame never transmitted is a lost frame, the next boot seals a fresh one at the next lease, and the cost per boot is bounded by G3 and G8 (one block per boot, none once capped). Record it as a Task 15 unit (`m7-boot-resyncs-paced`, Section 7). The alternative reading (seal at the first send) leaves a capped peer one block behind unreleased (the b = 239 execution of R7-01), so it is not recommended.

**Q-4 (before Task 19). Remove the legacy constructors?** `establish`, `establish_ratcheted`, `reload`, `send`, `recv`, `take_resync` stay as test entry points (1.9). *Recommended:* keep them through Phase 1 (the M1 and M2 conformance units and the M2 reviews call them) and delete them at Task 19 with a controller retirement like C0, after Task 17's harness moves to the new API.

**Q-5 (before Task 14). Who writes the global table when a Pending session is promoted?** §7.4 step 7 promotes a Pending session on its first accepted frame; the global table is the store's and the Phase 1 plan gives it to the Node. *Recommended:* the core returns `Notice::PromoteToPaired` after the receipt commit and the Node commits the global table; until the Node has committed it, the session stays Pending at the next boot, and the next accepted frame promotes it again (idempotent). The core never touches the global table (`f0-store-touched-only-in-commit-and-node`).

**Q-6 (settled by the controller). R-05 and R-06 outside `FailureId`.** `HaltCause::Ruled(RuledFailure::{R05, R06})` (D-14), with no `FailureIdOrRuling` alias; `m2-failure-ids-equal-table` stays true to §13. They move into `FailureId` when a specification revision 7 adds the rows; the move is a rename with one test change, made by the controller.

**Q-7 (settled by the controller). The `test-hooks` feature** is allowed: `[features] test-hooks = []` in `crates/cairn-core/Cargo.toml`, enabled only by `conformance/Cargo.toml`, with the doc comment and the `cargo tree -i cairn-core` check over every member of N27 (gaming check 10). The same authorisation covers `conformance/Cargo.toml`'s dependency line and F0 Stage A's edits to `conformance/src/spec.rs` and `conformance/tests/spec_reader.rs`, which are protected paths.

**Q-8 (before F0 Stage C). The receive-chain term exceeds line 687's 1,616 bytes.** 1.2 computes 1,649 for the current chain and 1,650 for each other chain (33 + 69 = 102 bytes over the three 1,616 terms in all), because the M2 row format stores an index byte per entry and G1 adds r and k; the hot total stays within line 687's bound. *Recommended:* accept, assert the total exactly and the three chain terms against 3 x 1,616 plus 102 (`f0-hot-bound-fullest`), and list it as a §8 errata item for specification revision 7. A bitmap row format would still exceed the term and would rewrite verified M2 code.

**Q-9 (before M4 Stage C). Do the retained chain's stored entries count toward the 64-key cap?** 1.1 reads line 590 as yes, with eviction across both by line 588's order; look-ahead entries do not count. *Recommended:* accept this reading, and have the M4 oracle reviewer confirm it against lines 586 to 590 and R7-07; `m4-retained-entries-count-toward-skipped-cap` asserts it. It changes eviction in `skipped.rs` next to the owner's open R7-09 question (`e16` stays ignored, Q-12), so the M4 oracle reviewer also checks that no M4 unit decides R7-09 by accident: no unit asserts which entry is evicted when the newcomer is itself the oldest.

**Q-10 (before F0 Stage C). Halted in the hot record, not in the global table.** The halt must be stored in the commit that consumes the halting frame's entry (R7-26 (i)); only the hot record is written in that commit. *Recommended:* the hot record's halted byte is authoritative; the core never writes the global table's status; Task 15 may mirror it there for listing (`Node::sessions`) in a later commit, reading `Session::view().halted`. A disagreement between the two at boot resolves to halted.

**Q-11 (before M4 Stage A). The bound of `m3-new-epoch-loss-is-bounded`.** R7-31 says delivery resumes "within a few blocks"; this plan uses 4 blocks (4.3). *Recommended:* accept 4, with the reasoning of 4.3; the M4 oracle reviewer checks it against R7-31 and the G11 exchange.

**Q-12 (no action). `e16_eviction_is_oldest_first_when_the_newcomer_is_oldest` stays ignored.** R7-09 leaves it to the owner. *Recommended:* no change in this rebuild.

**Q-13 (settled by the controller). P0 waits for the store's rulings round.** P0 starts only after `fix/m1-store-rulings` (R7-38, R7-39, the fallible-read API of its "needs API" units) has passed its implementation review and is merged; P0 merges that branch, not `fix/m1-store`. 1.4a states what F0 assumes of that API and how F0 adapts if the reviewed version differs (`stages/02_build/loop/f0/store_api.md`, written by P0). `fix/m2-message-chain` is at 70389a1 and already in the base (merge a90621b).

**Q-14 (settled by the controller). Units moved between milestones.** Twelve `m3-*` units that need a classical step are in the M4 checklist with their ids (4.2, "Moved to M4"); the `m7-*` halt units of rulings Part 4 (R7-26) are tested at session level by the F0 halt units (`f0-*` ids), and their `m7-*` ids stay with Task 15, which tests them through `Node`; `m5-due-rng-failed-shows-error` and `m5-slot-rng-failed-shows-error` (listed in Part 4) are in M5; `m4-rsk-erased-with-chain` (listed in Part 3) is in M4. Each moved unit keeps its ruling-given id, and its `rules.tsv` spec-reference column names its source ruling and Part (for example `R7-31 (rulings Part 3, moved to M4)`); the Stage C reviewers of M3, M4 and M5 each check their Part against the four checklists, and every ruling unit is listed exactly once across F0 to M5, named as left to Task 15, or named as not written (4.2).

**Q-15 (before M5-PIN). Commit the Braid text, or only its hash?** The repository is public (2026-11-21); committing a third party's page is a publishing choice. *Recommended:* commit only `docs/spec/refs/mlkembraid.sha256` (URL, date, revision line, body hash, R7-28 procedure); keep the saved page under `stages/03_verify/output/experiments/private/`, which `.gitignore` already excludes (pattern `stages/*/output/*/private/`, confirmed by the plan review with `git check-ignore`). The owner decides whether to commit the text.

**Q-16 (before F0 Stage C). Two commits on receive.** The brief asks for one commit-then-release point; 1.5 has one function and, on receive, a receipt commit followed by an emission commit, because G13 orders the receipt "in one commit, before any reply is sealed" and line 579 delivers the body after the receipt commit. *Recommended:* accept: both commits go through `commit_and_release`, nothing is released before its own commit, and an obligation lost by a failed emission commit is recovered by the protocol (an ACK is owed again on the next Late chunk, a reply by the peer's next flagged RESYNC, a rule (c) RESYNC at the next block start).

**Q-17 (before M3 Stage A). What `send` (legacy) does after M3.** 1.9 keeps `send` sealing only the message frame, with RESYNC rules evaluated by `take_resync`. After M3 the RESYNC rules (b) and (d) require the RESYNC to precede the message. *Recommended:* from M3 on, `send` calls `send_message` (one commit, RESYNC and message sealed together), returns the last frame of `Released.frames` (the message), and keeps any earlier frames (the RESYNC) in RAM for the next `take_resync` call, which returns them before evaluating the rules again. The legacy API is for tests only; its callers already call `take_resync` around `send`. Production code uses `send_message`, which releases the frames in transmission order. The M2 tests that use `send` at block starts (`v08_message_and_resync_candidates_share_four_trials`, `m10_a_spent_chain_refuses_to_send_and_changes_nothing`) are named in M3's Stage D check 9 and its Stage E acceptance (N21); if one fails after M3's code, M3 stops for the controller.

**Q-18 (before F0 Stage A). Heap-scan tests in the protected `conformance/tests/m2_heap_scan.rs`.** N5 asks for a heap scan of the staged commit path; a global allocator is per test binary and `CLAUDE.md` allows the `unsafe` allocator in that file only. *Recommended:* the controller authorises the F0 oracle author to add `f0_staged_path_leaves_no_secret` and the M3 oracle author to add `m3_refused_body_leaves_no_marker` to that file (R7-37 review's hygiene clause), each using the file's existing allocator and adding no `unsafe`; no new file needs the owner's `unsafe` exception. If refused, both tests are dropped, the Stage E reviewers check by reading that `Staged` and the refused body path copy no secret into an unzeroed buffer, and the counts of Section 4 do not change (neither test is a checklist unit). Q-18: granted. One test may be appended to `conformance/tests/m2_heap_scan.rs` by F0 Stage A and one by M3 Stage A; no existing line of that file changes.

### Risks

| Risk | Effect | Mitigation |
|---|---|---|
| The F0 skeleton misses an interface M5 needs | M5 oracle author stops; both oracle reviews re-run | the full skeleton of 1.6 is reviewed at F0 Stage C against Sections 1.6 and 4; interface changes go through the controller (Section 2, Stage A rule 1) |
| M3's liveness search is too slow at the scaled constants | the gate takes too long or is weakened | R7-02's bounds are fixed; the test prints the state count; if it exceeds 10 minutes in release mode the controller decides, never the worker |
| A Stage D worker satisfies tests through RAM state again | the failed round repeats | `f0-power-loss-at-every-mutation` and its M3, M4, M5 versions, the reboot units of each milestone, and the 1.1 field tables checked by the Stage E reviewer |
| Mutation survivors | false confidence | every listed mutation killed or shown equivalent; at least five reviewer mutations |
| The store's reviewed fallible-read API differs from 1.4a | F0's `read_records` or the mapping of 1.4a does not compile or is wrong | P0 writes `stages/02_build/loop/f0/store_api.md` with every difference; the F0 oracle author adapts 1.4a's adapter only, never the result each error maps to |
| A base branch changes after this plan | P0 merges a different base | P0 records the merged SHAs; C0 re-runs 1.9's scan on that tree |
| Six-agent limit | the parallel plan of 5.1 stalls | the order of 5.1 and its tie-break |

## 7. Not in this rebuild

| Phase 1 plan task | Not built here | What this rebuild leaves ready for it |
|---|---|---|
| Task 14, certificates and pairing (M6) | §5 and §6, the trust byte, Pending creation | `Session::establish_full(store, index, peer, FullSeed, ..)`; Task 14 maps `NewSession` to `FullSeed` field by field (`role`, `fp_i`, `fp_r`, `th`, `s_0` to `s0`, `b_init`, `x_0` to `x0_secret`, the public `X_0` to `x0_public`); `trust` and Pending are global-table data the Node writes (Q-5), not core session state; `Notice::PromoteToPaired` is returned on the first accepted frame of a Pending session |
| Task 15, the node (M7) | `Node`, the tag union over sessions, the global reassembly cap (C-07, line 1051), boot-RESYNC pacing (Q-3), `CheckedEntropy::new` | every `Node` call maps to one `Session` call (1.4); `Session::tags()` (empty for halted and lost sessions) for the union; `Released` and `Notice` for `Output`; `Session::view()` (with `capped` and `limit`, the authoritative levels of 1.5) for `Node::sessions`; the scan unit `f0-store-touched-only-in-commit-and-node` already allows `node.rs`; units to add there: `m7-capped-send-is-refused-and-node-holds-nothing` and `m7-capped-and-release-reported-through-node` (R7-37 as reviewed), `m7-global-reassembly-cap`, `m7-boot-resyncs-paced` (Q-3), the Phase 1 plan's `m7-*` halt units, which call the F0 halt through `Node`, and `Node` level audit checks over the `AuditEvent`s of F0 and M3 (N6) |
| Task 16, §16 vectors | every vector file, the §16 `braid_transition` vectors | pure machine functions (`resync::*`, `ratchet::on_event`, `braid::on_event`) take explicit inputs and an explicit RNG, so a vector is one call with recorded inputs; `Session::encode_state` gives the stored bytes of each step; no vector file is created or edited here (protected) |
| Task 17, conversation harness and visible acceptance suite | the harness, the invariants run across a whole conversation, the acceptance suite | the power-loss units of F0, M3, M4 and M5 use one pattern (`MemMedium` `fail_at` on each mutation, reboot, continue) that the harness can reuse; `Session::view()` exposes positions and states for invariant checks without reading records |
| Task 18, held-out suite | everything | nothing here reads or writes held-out material; the oracle reviewers of this rebuild must not have seen it |
| Task 19, Phase 1 exit | removing the legacy API (Q-4), the specification revision 7 rows (Q-6, Q-8) | the legacy adapters are isolated in `session.rs` and documented as test entry points |

**Task 15 amended by R7-37 as reviewed** (`stages/03_verify/output/r7_37_review.md`; Q-1). The original Phase 1 plan's Review Focus 2 and Task 15 are amended by this ruling: `Node` holds no message queue; `Node::send` of a capped session returns `Err(Capped)` to the application with nothing held; `NodeConfig::max_queued`, `CoreError::QueueFull` and `m7-capped-queue-is-bounded` are dropped (the unit is replaced by `m7-capped-send-is-refused-and-node-holds-nothing`: `Node::send` to a capped session returns `Err(Capped)`, the node's RAM and the store hold no copy of the body, and nothing is released later without a new `Node::send`); `m7-waiting-message-shown-unsent-after-reboot` is replaced by `m7-capped-and-release-reported-through-node`, which needs one new `Status` variant in Task 15's `Output` for the release (`CapReleased` passed through) beside the capped-at-boot report, and checks that `Node::sessions` gives the cap and LIMIT levels of every session at any time. The holder duties of R7-37 (re-offer in order, one pass at a time, re-read the level after every refusal and every result, show a held message as not sent after a reboot that loses it or when its session halts, is lost, deleted or replaced) are an acceptance requirement for the first application layer, not protocol units.

**Task 17 and fuzzing.** The `AuditEvent`s of F0 and M3 (`Sealed`, `Opened` with `resync` and `reopen_of_kept`, `AeadTrial`, commit counts) are the hooks Task 17's harness reads for its invariants (N6). The decoder fuzz of `f0-decode-state-never-panics` and the transport fuzz of `m5-transport-never-panics` cover the version-2 records and C-01 to C-08; fuzzing `on_frame` across the combined ratchet and Braid states over whole conversations belongs to Task 17 (N22).

Also outside this rebuild: any change to `crates/cairn-store`, `crates/cairn-chunk`, `crates/mlkem768_inc` or `crates/cairn-primitives` (a needed change stops the stage for the controller); any specification edit; the loop runner.


## 8. Disagreements with the review

Each item is a point where this revision departs from the text of `stages/03_verify/output/rebuild_plan_review.md`, with the evidence. In each case the plan stays buildable as written.

1. **B1, where the emission half is tested.** The review's replacement text puts the failed-emission case into `f0-no-release-before-commit-receive`. In F0 no receipt leaves an emission obligation: F0 seals no RESYNC (B4, Section 3), there is no Braid and so no owed ACK, and rule (c) is M3's. A DATA frame in F0 therefore has a receipt commit and no emission commit, and the F0 unit could not reach the case. The review's row text for 1.5 is applied as written; the F0 unit keeps the receipt half; the emission half is the new M3 unit `m3-failed-emission-commit-still-delivers-body` (4.2), which uses the review's DATA-frame-with-rule-(c)-owed setup, plus M3 mutation (23).
2. **N4, removing `E` from `load` and `poll`.** The review prefers removal. It cannot be done without a second `Entropy` type: `scripts/check_entropy_sites.py` permits exactly one `impl Entropy` (for `CheckedEntropy`), so there is no RNG-free type to name. The review's second option is applied: `load` and `poll` take `rng: Option<&mut CheckedEntropy<E>>` (1.6.4), which an ordinary commit never draws from and which gives `E` a value without a turbofish.
3. **B6, a factual point in the evidence.** The review states that the store refuses `load_session` once poisoned. On the rulings branch as read (`origin/fix/m1-store-rulings` at `e961113`), `load_session` calls only `out_of_service`, not the poison guard, so reads still succeed on a stopped store. B6's conclusion is unaffected and is applied: after a failed commit a test compares state only after a reboot (1.4a, 1.6.4, the F0 units). 1.4a records this as an assumption P0 re-checks against the reviewed branch.
4. **B2, the name of the epoch-limit error.** The review names it `CoreError::Limit`. This plan uses `CoreError::EpochLimit`, because "LIMIT" is already R7-33's name for the entry-position limit, which is refused as `Err(Reject(M10))` and shown differently ("waiting for peer", not "re-pair in person"); one word for two conditions would invite the mutation M4 (21) catches.
5. **B9, when the R7-24 limiter arrives.** The review keeps the M2 limiter behaviour in `resync/legacy.rs` for F0 and has M3 write the R7-24 behaviour in `resync/sender.rs`. This plan has F0 Stage A move the M2 `ReplyLimiter` bodies into `resync/sender.rs` (fields renamed `reference_ms` and `next_ok_ms`), so there is one limiter from F0 on, `kept_derivations.rs::m3_limiter_schedule_anomalies_and_reset` passes from F0 Stage B, and M3 changes only the backward-step behaviour of a function it owns. The M3 units and mutation (19) the review asks for are unchanged.
6. **B4, ownership of the legacy files after F0 Stage A.** The review has F0 Stage A own the moves. Applied, with one refinement: `resync/legacy.rs` and `ratchet/legacy.rs` are excluded from `oracle_files.txt`, so F0 Stage D may wire them (visibility and calls only, checked by `git diff -M` at Stage C and E) and M3 and M4b may delete them without breaking the oracle hash.
7. **N5, the form of the heap-scan check.** The review asks for a checklist unit `f0-heap-scan-staged-path` in a new file needing the owner's `unsafe` exception. This plan adds the scan as a test inside the existing `conformance/tests/m2_heap_scan.rs`, which `CLAUDE.md` already allows its allocator: a global allocator is per test binary, so a new target would need its own `unsafe` allocator and the owner's exception, while a test in the existing binary needs only the controller's authorisation to add a test to a protected file (Q-18). It is part of F0's and M3's gates, not a checklist unit, so F0 has 40 units, not 41.
8. **N18, the content of M4a.** The review puts "its 25 table units" in M4a. This plan puts the 21 §9.2 rows and 16 pure rule units (37) in M4a and the four §13 R-0x rows in M4b, because each R-0x unit asserts a committed session effect, which needs the session paths M4b owns: R-01 to R-03 a committed halt (stored halted byte, entry consumed, survives a reboot), and R-04 a released DATA frame carrying `Notice::ShowError(RatchetRngFailed)` (line 1039: not a halt). Every row is still checked as a pure transition (M4a) and as a committed one (M4b's `m4-s9.2-rows-through-session`).
