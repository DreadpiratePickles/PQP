# M3 resync review (specification §7.6, failure row M-07)

**Verdict: FAIL**

Reviewed: `crates/cairn-core/src/resync.rs`, the resync parts of `crates/cairn-core/src/session.rs`, `crates/cairn-core/src/codec.rs`, and `crates/cairn-core/tests/resync.rs`, at commit 257d329 (branch `claude/phase1-takeover-review`). Reviewer: an independent session that wrote none of this code. Date: 2026-11-21.

Summary in four sentences. The pure helpers in `resync.rs` (entry derivation, the cap arithmetic, the limiter's schedule under a well-behaved clock) match §7.6. The session does not use them as §7.6 requires: the send cap is never applied to user frames, the receiver window does not follow the receive position or the epoch, and none of the resync state is stored. Three separate sequences make one resync entry (key, nonce, tag) seal two different plaintexts, which breaks R5. Two ordinary sequences (a long partition; any ratchet step) leave a session that cannot recover on air, which is the outcome §7.6 exists to prevent.

The status line in `docs/status.md:43` ("Send rules (a) to (g), the cap, the receiver window, the reply limiter and M-07" implemented) is not supported by the evidence below.

## Commands and exit statuses

All run in the reviewer's worktree (`.claude/worktrees/agent-a546ae1d3f0c4ab00`, detached at 257d329), offline.

| Command | Exit | Result |
|---|---:|---|
| `cargo test -p cairn-core --locked` (tree as committed) | 0 | braid 2, decode_fuzz 1, epoch0 12, ratchet 7, resync 7 passed; 0 failed |
| `cargo clippy -p cairn-core --all-targets --locked -- -D warnings` | 0 | clean |
| `cargo build -p cairn-core --target riscv32imac-unknown-none-elf --locked` | 0 | builds |
| `cargo test -p cairn-core --locked --offline --test m3_review -- --nocapture --test-threads=1` (the reviewer's 28 experiments, worktree only) | 101 | 3 controls pass; 25 fail, each failure is a finding below |
| `python3.11 <scratchpad>/mutate.py <worktree>` (18 mutations, each against the existing tests `resync epoch0 ratchet braid decode_fuzz`) | 0 | 8 caught, 10 missed (table below) |

`cargo-deny` is not installed and was not run. `make verify` was not run as a whole (it needs `cargo-deny`).

The experiments are in `crates/cairn-core/tests/m3_review.rs` in the reviewer's worktree only (untracked; not in the real tree). Each asserts what §7.6 requires, so a failing test is a finding. The frames named "crafted" are sealed with `resync_entry(RSK, block)` and `seal_frame` from the session secret, the same way the existing test `m3_boot_resync_and_bad_epoch_is_m07` does; each is a frame an honest peer may send under §7.6. If the worktree is removed, the steps under each finding are enough to rebuild the test.

## Findings

Severity: critical = breaks R5 or produces a dead session; important = a §7.6 rule is absent or wrong with a security or liveness effect; minor = deviation with a small or peer-only effect.

### M3-F1 (critical) The send cap is never applied to user frames; a partition longer than 256 blocks kills the session

- Where: `session.rs:261-320` (`Session::send` never calls `may_enter`); `resync.rs:130` (`mark_capped`) and `resync.rs:155` (`relax_cap`) have no caller anywhere in `src/`. The only `may_enter` call is `session.rs:238`, inside `take_resync`.
- Spec: §7.6 Send cap ("A sender MUST NOT enter a block j >= A + 240 for a user frame, chunk or ACK"), §7.3 step 1, M-10, claims (1), (2), (3).
- Reproduction `f01`: one session sends 7,712 DATA frames with no peer. Expected the send that enters block 240 (index 7,680) to be refused with M-10. Observed: `first refused DATA send index: None`.
- Reproduction `f02` (dead session): I sends 258 blocks, all lost. Then: `take_resync` without reboot returns `Ok(None)`; after a reload it returns `Err(Reject(M10))` (the boot RESYNC is refused because A is 0 and the block is past A + 239); after R's own RESYNC (ack_block 0) is delivered to I it still returns `Err(Reject(M10))`; 80 further DATA frames from I, all delivered to R: `frames delivered after the partition healed: 0 of 80`. The sender is beyond the receiver's window and can emit no RESYNC. Nothing on air recovers it.
- Fix direction: `Session::send` must check `may_enter(next block, false)` before entering a block, mark the session capped, return M-10 (the node queues), and `take_resync` must then send rule (e) and retransmit. Add the `m3-send-cap` unit at session level and the claim (1) property test.

### M3-F2 (critical) The receiver window does not follow the receive position b

- Where: `session.rs:553` is the only call of `ResyncWindow::set_receive_block` after construction; it runs only when a RESYNC is accepted. `Session::recv` (`session.rs:387-393`) advances b through DATA and never tells the window.
- Spec: §7.6 Receiver window ("tags of `resync_entry(j)` for j from w to b + 256").
- Reproduction `f20`: 20 blocks and one frame delivered, so R's b is 20. I then sends 237 lost blocks (it stands in block 257). R's RESYNC with its true `ack_block` 20, flagged, reaches I; I replies with RESYNC for block 258, which is inside its cap (20 + 239) and inside the spec window 21 to 276. Observed at R: `AEAD trials 0; next DATA delivered: false`. R's window is still 1 to 256.
- Effect: after normal traffic has moved b, a RESYNC the cap allows is not recognised. With F1 fixed this alone still produces a dead session, and it contradicts claim (1).
- Fix direction: update the window whenever b changes (every accepted frame that advances the block), and test `m3-window-bounds` at session level after b has moved.

### M3-F3 (critical) After a ratchet step no RESYNC is recognised: one window, keyed by the epoch-0 resync key for ever

- Where: `session.rs:434-437` (`install_epoch` takes `send_rsk` from the new keys and discards the receive-direction RSK); `session.rs:46` (one `window`); `session.rs:487` (the receive chain is replaced, the window is not); `session.rs:546` (M-07 compares with the single `recv.epoch()` only).
- Spec: §7.6 Receiver window ("For each live receive chain"), On receipt ("if c' is not a live receive epoch"), §9.1 (`RSK_d,c` per epoch).
- Reproduction `f09`: I proposes, R accepts and now sends in epoch 1. A flagged epoch-0 RESYNC from I makes R reply with its RESYNC in epoch 1. Observed at I: `Ok(None), AEAD trials 0`. I is the proposer and by §9.1 already holds the epoch-1 receive chain; it holds no resync tags for it.
- Effect: from the first ratchet step on, boot RESYNCs, replies and every other RESYNC from the peer are dropped as M-03. Any loss beyond the two-block look-ahead then kills the session.
- Fix direction: one `ResyncWindow` per live receive chain (retained, current, newly computed), each built from that epoch's RSK; M-07 checks against the set of live epochs.

### M3-F4 (critical, R5) The lease written before a RESYNC is undone by the commit after it; the same resync entry is used again after the next power loss

- Where: `session.rs:242-243` commits `lease = announce + 1` through `encode_hot`'s override; `session.rs:257` commits again with `None`, so `codec.rs:140-142` writes `send.send_lease()`, the chain's older value. The chain's own lease is never raised by `take_resync`.
- Spec: §7.6 Sending ("enters j as in §7.3"; "Each resync entry is therefore used for at most one plaintext"), §7.3 step 2 (`send_lease = j + 1` before the block), §7.5 lease, R5 ("including across power loss").
- Reproduction `c1`: reload, boot RESYNC, reload, boot RESYNC: `boot resync blocks across two reboots: 1 then 1`.
- Reproduction `f19`: same, but I accepts 40 frames from R between the two (its b becomes 1): `boot RESYNC 1: block Some(1) tag [05, b3, dc, 4f]; boot RESYNC 2: block Some(1) tag [05, b3, dc, 4f]; identical bytes false`. One key and nonce, two plaintexts, across a reboot.
- Fix direction: raise the chain's `send_lease` when a RESYNC enters a block, so every later commit keeps it; add a power-loss test that asserts a fresh block after each reboot.

### M3-F5 (critical, R5) Two different RESYNCs at the same block start use the same entry without any reboot

- Where: `session.rs:218-228`: at a block start (`!entered`) `block_to_announce` returns the current block every time; nothing records that a RESYNC was already sent for it.
- Spec: §7.6 Sending ("Each resync entry is therefore used for at most one plaintext").
- Reproduction `f03`: fresh R; `take_resync` gives the rule (b) RESYNC for block 1 (`ack_block` 0). A flagged RESYNC for block 200 arrives from I; R's b becomes 200. `take_resync` gives the rule (f) reply: `first block Some(1) tag [e1, 60, 55, d2]; reply block Some(1) tag [e1, 60, 55, d2]; identical bytes: false`.
- Note for the specification owner: §7.6 says "At the start of a block (i = 0) it uses that block without skipping". Read literally, two RESYNCs with no message frame between them use the same block, and the sentence "Each resync entry is therefore used for at most one plaintext" does not follow. The code follows the literal text; R5 forbids the result. This needs a ruling on the frozen text (for example: a block already announced counts as started). Not patched here.
- Fix direction: after a RESYNC for block j, a further fresh RESYNC with different content moves to j + 1; only a byte-identical retransmission may repeat.

### M3-F6 (critical, R5) After a ratchet step and a reboot, the epoch-0 resync key seals the new epoch's RESYNC; a proposer seals its current epoch's RESYNC under the next epoch's key

- Where: `codec.rs:67-89` (the cold record holds the epoch-0 RSKs, written once at `session.rs:101-112`); `session.rs:589-591` (`commit` never writes a cold record); `session.rs:131-140` (reload takes `send_rsk` from that cold record); `session.rs:438` (`install_epoch` overwrites `send_rsk` even in the branch at `session.rs:446-448` where the sending chain has not changed epoch).
- Spec: §7.6 (`resync_entry(j)` from `RSK_d,c` of the chain's epoch), §8 hot record ("its RSK" per chain), R5.
- Reproduction `f21`: R sends its epoch-0 RESYNC for block 1; one ratchet step; R sends one frame in epoch 1; reload; boot RESYNC: `epoch-0 RESYNC: block Some(1) tag [e1, 60, 55, d2]; boot RESYNC of the epoch-1 chain: epoch-0 key block Some(1) tag [e1, 60, 55, d2]; identical bytes false`. One entry, two plaintexts.
- Reproduction `f22`: I has proposed and still sends in epoch 0; its reply RESYNC matches no epoch-0 resync entry (`None`): it is sealed under the epoch-1 key with `epoch` = 0 in the plaintext. The peer cannot open it.
- Fix direction: keep the RSK with each chain (send current, send proposed, each receive chain) and store them as §8 lists; never index a resync entry by a key of another epoch.

### M3-F7 (important) No resync state is stored: A, last report, last RESYNC frame, capped flag, window floor and kept entry are all RAM only

- Where: `codec.rs:126-168` (`encode_hot` writes none of them; `git diff origin/cursor/phase1-security-rulings-a4a5..origin/cursor/phase1-resync-a4a5 --stat` does not list `codec.rs`); `session.rs:141-158` (reload builds a new `ResyncSend` and a new `ResyncWindow`).
- Spec: §7.6 Receiver window ("it also keeps the entry of the last RESYNC it accepted ... as part of the hot record"), On receipt ("Any older RESYNC finds no tag"), §8 hot record ("windows, leases, resync state and counters"; "its last RESYNC frame (38 bytes)"; "A values"). Only the reply limiter is RAM only (§7.6, Decision r4).
- Reproduction `f04`: R accepts a flagged RESYNC for block 5; the retransmission reopens (1 AEAD trial). After a reload the same retransmission costs `0` AEAD trials: a capped peer's retransmissions are no longer answered.
- Reproduction `f05`: R accepts RESYNC for block 1, then a DATA frame (kept entry dropped; replay finds no tag, control passes). After a reload the old RESYNC is opened again (`1 AEAD trial(s); reply emitted: true`). A recorded flagged RESYNC therefore buys one unlimited "fresh" reply after every reboot of the victim.
- Reproduction `f02`: A is 0 after a reload, so a sender past block 239 cannot send its boot RESYNC at all (`Err(Reject(M10))`), although its real A allowed it.
- Fix direction: add these fields to the hot record and restore them; restart only the limiter.

### M3-F8 (important) Rules (b) and (g) never fire at a natural block boundary; the "heard" flag is never cleared by sending

- Where: `session.rs:218` (`at_start = !self.send.entered()`): after the 32nd frame of a block the chain is still "entered" (`chain.rs:161-166` moves on only inside the next `next_entry`), so `at_start` is false at every boundary reached by sending. `session.rs:231` is the only place `heard_this_block` is cleared, and only when `take_resync` itself skips a block.
- Spec: §7.6 rule (b) ("At the start of a block, when no authenticated frame has been received from the peer since the previous block began"), rule (g) ("send a RESYNC at the next block start").
- Reproduction `f06`: 4 silent blocks, `take_resync` before every send: 1 RESYNC, and that one is a repeat for block 1 before the first send; none at the starts of blocks 2, 3, 4.
- Reproduction `f07`: peer heard once, then silent for 4 blocks: 0 RESYNCs.
- Reproduction `f08`: sender in block 4; peer reports `ack_block` 0 for the current epoch; 3 more blocks sent: 0 RESYNCs.
- By reading: `session.rs:562` sets the flag for a reopened kept RESYNC too, so a replayed frame also counts as "heard".
- Fix direction: decide "block start" from the position (index 32 of an entered block is the start of the next), and reset the flag when a block is entered.

### M3-F9 (important) Rules (d) and (e) and the capped behaviour are unreachable from the session

- Where: `mark_hello` (`resync.rs:126`), `mark_capped` (`resync.rs:130`) and `relax_cap` (`resync.rs:155`) have no caller in `src/` (grep). `session.rs:223-225` (retransmit while capped) and the `fresh_headroom` branch at `session.rs:233-237` can therefore never run; `flag_byte()` is always 0 in a session.
- Spec: §7.6 rule (d), rule (e), Send cap (capped flag on every RESYNC while capped; byte-identical retransmission of the latest; headroom to A + 255).
- Evidence: grep of `src/`; mutation M7 (flag forced to 0) and M15 (cap check in `take_resync` removed) are both missed by the existing tests.
- Fix direction: wire with F1; rule (d) belongs to Task 14 but needs a session entry point.

### M3-F10 (important) An unauthenticated frame of type 0x05 costs 256 HKDF Expand calls

- Where: `session.rs:512` calls `ResyncWindow::tags()`, which derives every entry of the window on every call (`resync.rs:267-281`); a match derives the entry again (`session.rs:523-526`).
- Spec: §7.6 ("Tags are kept in RAM"), §7.5 Jump cap ("An unauthenticated frame can therefore cost at most 4 AEAD trials and no hashing").
- Reproduction `f13`: 2,000 random-tag frames at a fresh receiver: `type 0x01 6.256875ms, type 0x05 8.100888167s, ratio 1295x` (debug build, host). About 4 ms of hashing per junk frame on a laptop; a microcontroller is far slower.
- Fix direction: build the tag list once per window move and keep it; derive key and nonce only on a tag match.

### M3-F11 (important, Review Focus 5) The reply limiter can block for ever after the clock restarts or wraps, and grants twice within 1 ms at the top of the range

- Where: `resync.rs:334-338` (`monotonic_ms <= last` refuses until the clock passes the last grant time again); `resync.rs:350` (`saturating_add`).
- Spec: plan Review Focus 5 ("never blocks a reply for longer than the schedule's longest interval"; "never allows more replies than the §7.6 schedule").
- Reproduction `f10`: grant at 10 hours, then the clock restarts at 0; one request per second for 3 hours: `replies granted ... : 0`. A 32-bit millisecond counter widened to u64 restarts every 49.7 days; the block then lasts until the counter passes its old value.
- Reproduction `f10b`: grant at `u64::MAX - 10`, then 3 hours from 0: 0 grants.
- Reproduction `c3` (random clock values): grants at `18446744073709551614` and `18446744073709551615`, 1 ms apart, where the schedule requires 240 s.
- By reading: `Session::now_ms` starts at 0 (`session.rs:94`, `160`); if `tick` is never called, the first retransmission is answered and none after it.
- The existing test asserts the lock-out as correct (`tests/resync.rs:128-130`).
- Fix direction: when time moves backwards, restart the current interval from the new value (wait at most the current interval, never more than one hour); use checked arithmetic with a defined result at the top.

### M3-F12 (important) A is not reset when a sending epoch begins

- Where: `resync.rs:148-152` (A has no epoch); `session.rs:444`, `479` (a new sending chain is installed, `control` is kept).
- Spec: §7.6 Send cap ("A = 0 when an epoch begins").
- Reproduction `f17`: `on_peer_ack(0, 400, 0)`, then the sending epoch is 1: `A after moving to epoch 1 with no epoch-1 ack: 400`. With F1 fixed, a new chain could run to block 639 while the peer's window ends at 256, against claim (1).
- Fix direction: tie A, the last report and the last frame to the sending chain and reset them with it.

### M3-F13 (important, shared with the §7.5 reviewer) Skipped keys parked by a RESYNC jump can never open a frame

- Where: `session.rs:341` builds candidates from `self.recv.tags()` only; `Skipped::take` and `Skipped::tags` have no caller in `session.rs`.
- Spec: §7.6 On receipt ("treat the unused entries of the old blocks b and b+1 as skipped keys"), §7.4 step 3.
- Reproduction `f15`: frame (0, 0) is delayed; 99 frames lost; boot RESYNC accepted (jump to block 4); the delayed frame then arrives: `late frame of old block 0 after the jump: None`.
- Fix direction: include skipped entries in the tag lookup.

### M3-F14 (minor) The reply to a retransmission is a fresh RESYNC, not the last RESYNC again

- Where: `session.rs:219-258` (rule `Reply` always builds a new frame; `ResyncSend::retransmit` is used only while capped).
- Spec: §7.6 rule (f) ("with a fresh RESYNC if its b for that chain is now larger than its last report L, and otherwise with a byte-identical retransmission of its last RESYNC").
- Reproduction `f11`: R replies (block 1), sends one user frame, then answers six replays of the same flagged frame: `blocks announced ...: [1, 2, 2, 2, 2, 2, 2]`. The reply after the user frame skipped the rest of block 1 and used block 2, although b had not risen above L. Each such reply costs up to 31 entries and one block of headroom.

### M3-F15 (minor) The limiter is not reset by a fresh RESYNC from the peer

- Where: `session.rs:389` is the only reset, on non-RESYNC frames.
- Spec: §7.6 rule (f) ("reset to 60 seconds when any other authenticated frame from the peer is accepted"; the r4 paragraph says a fresh flagged RESYNC "resets the peer's limiter").
- Reproduction `f12`: reply to a retransmission at 1 s; a new flagged RESYNC accepted at 2 s; its retransmission at 3 s is not answered (`false`).

### M3-F16 (minor) M-07 and M-06 on a RESYNC do not erase the entry and commit nothing

- Where: `session.rs:546-548` (M-07), `session.rs:540` (M-06), `session.rs:535-537` (M-05).
- Spec: §13 M-05, M-06, M-07 ("Drop ... Entry erased"); §1 ("Drop ... consumes the matching key entry").
- Reproduction `f14`: `first Err(Reject(M07)); second Err(Reject(M07)) with 1 AEAD trial(s)`. Only the peer can make such a frame.
- Fix direction: raise the window floor past the block and commit.

### M3-F17 (minor) The window holds b + 256 but the jump refuses it

- Where: `resync.rs:22` (reach 256) against `chain.rs:21`, `370-373` (distance above 255 is M-07).
- Spec: §7.6 Receiver window (to b + 256); On receipt (walk "at most 255").
- Reproduction `f16`: `RESYNC for block b + 256: Err(Reject(M07))`, repeatable because of F16. Not reachable by a sender that keeps the cap (A + 255 <= b + 255).

### M3-F18 (minor, R9) A refused `take_resync` has already moved the send chain, and has not committed

- Where: `session.rs:229-240` (the skip loop runs before the cap check).
- Reproduction `f18`: sender mid-block 239, a reply is due: `take_resync: Err(Reject(M10)), store mutations 0; next DATA is in block 239: false, in block 240: true`. The error path changed state (the rest of block 239 is gone) and the next user frame entered block 240.
- By reading, same family: `session.rs:255-257` clears the rule (`note_sent`) before the final commit, so a failed commit leaves "boot RESYNC sent" in RAM although no frame was released.

### M3-F19 (minor) `Session::send` does not put a due RESYNC first, and nothing else does

- Where: `session.rs:205-207`, `crates/cairn-core/README.md:14-17` (the node "calls `take_resync` first"); `crates/cairn-core/src/node.rs` is 11 lines and has no such call.
- Spec: §7.3 step 2 ("If the §7.6 rules call for a RESYNC at this block, send it first"), rule (a) ("before any other frame").
- Evidence: in every experiment above `send` after a reload returns DATA with the boot RESYNC still due. The ordering is an unenforced caller duty until Task 15.

### M3-F20 (minor) RESYNC sealing and opening emit no audit events; the plaintext block is not checked against the entry that opened it

- Where: `session.rs:211` (`_audit` unused in `take_resync`); `recv_resync` emits only `AeadTrial`. `session.rs:549-552` uses `fields.block`, never `blocks[index]`.
- Effect: the Task 17 harness (`audit.rs:8-27`, `Sealed`/`Opened` with `resync: bool`) cannot see the reuse in F4 to F6. A peer frame whose plaintext block differs from its entry's block is processed as if consistent. By reading; not run.

### M3-F21 (important, process) No conformance tests and weak unit tests

- `conformance/tests/m3` does not exist. `crates/cairn-core/tests/resync.rs` has 7 tests; 5 exercise the helpers in isolation and the two session-level assertions cover only "a boot RESYNC has type 0x05" and M-07's return value. 10 of 18 mutations of security-relevant lines pass the existing tests (table below), including removal of the commit before a RESYNC is returned, removal of the lease write, removal of the RESYNC jump, and bypass of the reply limiter.
- `m3-claim-1-assertion` (the property test against `cairn-sim`) does not exist; `cairn-sim` has no reference to resync.

## Mutation table

Each mutation was applied alone, the existing tests were run (`cargo test -p cairn-core --locked --offline --test resync --test epoch0 --test ratchet --test braid --test decode_fuzz`), and the file was restored. `git status --short` afterwards showed only the untracked experiment file.

| ID | File:line | Mutation | Result |
|---|---|---|---|
| M1 | `resync.rs:16` | `USER_AHEAD` 239 to 240 | caught (`m3_send_cap_and_fresh_headroom`) |
| M2 | `resync.rs:69` | never map block 0 to 1 | caught (`m3_never_announces_block_zero_and_mid_block_skips`) |
| M3 | `session.rs:546` | drop the epoch test of M-07 | caught (`m3_boot_resync_and_bad_epoch_is_m07`) |
| M4 | `session.rs:565` | limiter bypassed (`\|\| true`) | **missed** |
| M5 | `session.rs:388` | kept entry not dropped on another frame | **missed** |
| M6 | `session.rs:257` | final commit in `take_resync` removed (frame returned uncommitted) | **missed** |
| M7 | `session.rs:251` | capped flag forced to 0 | **missed** |
| M8 | `resync.rs:149` | A raised whatever the `ack_epoch` | caught (`m3_send_cap_and_fresh_headroom`) |
| M9 | `resync.rs:292` | window upper bound removed | caught (`m3_window_bounds_kept_entry_and_older_finds_nothing`) |
| M10 | `session.rs:549-551` | RESYNC jump removed | **missed** |
| M11 | `resync.rs:335` | `<=` to `<` for a repeated time | **missed** (masked by the `next_ok` test at `resync.rs:339-343` except at the saturated top; near-equivalent) |
| M12 | `session.rs:389` | limiter not reset on another frame | **missed** |
| M13 | `resync.rs:296` | floor not raised on accept | caught (`m3_window_bounds_kept_entry_and_older_finds_nothing`) |
| M14 | `session.rs:242-243` | lease write before the RESYNC removed | **missed** |
| M15 | `session.rs:238-240` | cap check in `take_resync` removed | **missed** |
| M16 | `session.rs:513` | 4-candidate bound removed | **missed** |
| M17 | `resync.rs:345-346` | hourly regime replaced by 960 s | caught (`m3_limiter_schedule_anomalies_and_reset`) |
| M18 | `session.rs:570-572` | commit after an accepted RESYNC removed | **missed** |

8 caught, 10 missed (9 if M11 is counted as equivalent).

## Coverage against plan Task 11

Interface as built against the plan:

| Planned | Built | Deviation |
|---|---|---|
| `resync_entry(rsk, block) -> Entry` | yes | On an HKDF error it returns an entry made of 48 zero bytes (`resync.rs:53-56`) instead of an error. Unreachable for a 48-byte output; a fixed all-zero key as a fallback is still the wrong shape. |
| `ResyncSend { A, L, last frame, capped flag, per-block rule (g) latch }` | yes, plus `capped_announced`, `boot_due`, `hello_due`, `reply_due` | Rule (g) latch is not per block. Not stored. No reset per epoch (F12). |
| `ResyncRule` seven variants | yes | none |
| `due(at_block_start, heard, recv_block)` | yes | Rules (a), (d) wait for a block start, so mid-block they return nothing rather than moving to the next block; the session's `at_block_start` is wrong (F8). |
| `may_enter(block, for_fresh_resync)` | yes | Correct arithmetic; not called for user frames (F1). |
| `on_peer_ack(ack_epoch, ack_block, sending_epoch)` | yes | none |
| `ResyncWindow { floor, tags up to reach, kept entry }` | holds no tags; derives 256 entries on every `tags()` call (F10) | Also holds the RSK. |
| `tags() -> Vec<([u8;4], u32)>` | yes | Recomputed per call. |
| `accept(block) -> ResyncAccept` | yes | none |
| `drop_kept()` | yes | none |
| `ReplyLimiter::{new, allow, reset}` | yes | F11. |
| extra | `block_to_announce`, `mark_*`, `note_peer_behind`, `relax_cap`, `note_sent`, `retransmit`, `set_receive_block`, `entry`, `Session::take_resync`, `Session::tick` | Not in the plan's interface. |
| `conformance/tests/m3/*.rs` | absent | F21 |
| Modify `codec.rs` | not modified | F7 |

Units:

| Unit | State | Evidence |
|---|---|---|
| Table unit M-07 | wrong | Return value tested; entry not erased, nothing committed (F16); "live epoch" is one epoch (F3) |
| `m3-entry-derivation` | implemented + tested | `m3_entry_derivation` (tag bytes 44 to 47 only; key and nonce not compared) |
| `m3-never-announces-block-zero` | implemented + tested (helper) | M2 caught; `c0` shows block 4 after a reboot |
| `m3-mid-block-skips-to-next` | implemented + tested (helper); session path untested | `block_to_announce`; F18 shows the skip happens even when refused |
| rule (a) boot | implemented, wrong across a second reboot | F4, F6, F7; `m3_boot_resync_and_bad_epoch_is_m07` checks only the type byte |
| rule (b) quiet block | wrong | F8 |
| rule (c) report stale | implemented (helper tested); session path untested | no existing session test reaches it |
| rule (d) hello | missing in the session | F9 |
| rule (e) capped | missing in the session | F9 |
| rule (f) reply | wrong | F5, F14 |
| rule (g) peer behind | wrong | F8 |
| `m3-send-cap` | helper implemented + tested; missing in the session | F1 |
| `m3-capped-flag-on-every-resync-while-capped` | helper only; unreachable | F9, M7 missed |
| `m3-capped-retransmits-latest-byte-identical` | helper only; unreachable; last frame not stored | F9, F7 |
| `m3-fresh-resync-headroom` | helper implemented + tested; unreachable in the session | F9, M15 missed |
| `m3-window-bounds` | helper tested; wrong in the session | F2, F3 |
| `m3-kept-entry-reopens-and-changes-nothing` | implemented, untested at session level; wrong after a reboot | F7; M18 missed |
| `m3-kept-entry-dropped-on-other-frame` | implemented, untested | `f05` control passes; M5 missed |
| `m3-on-receipt-jump-and-skipped` | jump implemented, untested (M10 missed); skipped keys unusable | `c0`; F13 |
| `m3-on-receipt-raises-a-only-for-current-epoch` | helper implemented + tested | M8 caught; F12 |
| `m3-older-resync-finds-no-tag` | implemented within one boot; wrong after a reboot | F7 (`f05`) |
| `m3-reply-fresh-or-retransmit` | wrong | F14 |
| `m3-limiter-schedule` | implemented + tested | `c4`: grants at 0, 60, 180, 420, 900, 1860, 5460, 9060, 12660 s; M17 caught |
| `m3-limiter-resets-on-other-frame` | implemented for non-RESYNC frames, untested; missing for a fresh RESYNC | M12 missed; F15 |
| `m3-limiter-ram-only` | implemented (new limiter on reload), untested | by reading `session.rs:158` |
| `m3-claim-1-assertion` | missing | F21; claim (1) is false for this code (F1, F2, F12) |
| `m3-timer-anomalies` | wrong | F11; the existing test asserts the lock-out |

## Answers to the review questions

- **Claim (1), dead session.** Constructed two ways: a partition of more than 256 blocks (`f02`, 0 of 80 frames delivered afterwards), and any ratchet step followed by a loss beyond the look-ahead (`f09`: the peer's RESYNC finds no tag). `f20` is a third: normal traffic moves b, the window stays.
- **Amplification by replay.** Within one boot and one epoch a replayed kept flagged RESYNC is held to the schedule (`c4`), and an older one finds no tag (`f05` control). After each reboot of the victim an old RESYNC is accepted as fresh and answered once, unlimited by the limiter (F7). No unbounded reply stream was found.
- **Locking out a genuine recovery.** Yes: a clock restart or wrap (F11); a reboot of the replying node (F7, kept entry lost); and the missing limiter reset on a fresh RESYNC (F15).
- **R5.** Violated three ways for resync entries (F4, F5, F6). No reuse of a message entry through a resync path was found. `c2` shows no frame is returned when any of the 6 store mutations of `take_resync` fails.
- **`take_resync` commits before returning.** True on the fresh path (`c2`). The capped retransmit path returns without a commit, which §7.6 permits; it is unreachable (F9). The commit is not what it should be (F4), and its removal is not detected by any existing test (M6).
- **R9.** No panic found. `saturating_add` is used throughout; blocks at or above 2^19 are refused (`resync.rs:164`, `session.rs:546`, `chain.rs:149`, `187`, `364`). Partial state on an error path: F18.

## Not checked

- `make verify` as a whole, `cargo deny`, `cargo fmt --check`, and the `conformance` workspace tests were not run.
- Arithmetic at block 2^19 - 1 and counters near `u32::MAX` was read, not run (reaching block 2^19 by sending needs 16.7 million frames).
- Tag collisions between a resync tag and a message tag, and the 4-candidate order across both tables (§7.4 step 4), were not tested; RESYNC frames are looked up in the resync window only and other types in the message chain only (`session.rs:333-335`), so M-05 is unreachable rather than enforced.
- Erasure of the RSK and of derived resync entries from RAM (R3, R10) was not examined.
- The interaction of rule (c) with real traffic at session level was not run to 64 blocks.
- The message chain (§7.1 to §7.5), the ratchet (§9) and the Braid (§10) beyond what the resync paths touch; F13 and the ratchet persistence seen in `f21` (reload sets `ratchet: None`) belong to those reviewers and are reported here only as they bear on resync.
- Timing in F10 is one debug-build measurement on the host, not a microcontroller figure.
- The specification itself was not reviewed, except for the gap noted under F5.
