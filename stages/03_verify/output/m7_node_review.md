# M7 slice (the node on ratcheting sessions): independent review

**DRAFT, mutations and gates pending. Verdict so far: FAIL.** One important defect (M7R-4, measured): after a pairing, exact copies of `S_0`, `B_init` and, on R, `x_0` stay in the node's live heap for as long as the session is loaded. Line 612 says the full state "never contains" them. The fix is small; nothing else important was found. Three minor defects (M7R-1 to M7R-3) have reproductions. M7-F1 is a limit of the frozen specification, not a defect of this slice or of M3.

Reviewed: `git diff 2d44889..98f6c34` (58 files) at `98f6c34`, branch `review/m7`.

Who: one AI session (Claude Opus 5.5) that wrote none of the code or tests. **No human cryptographer has seen this.**

## Source review

Read in full: `node.rs`, `node/{carrier,rows,wiring}.rs`, `session.rs`, `session/{create,load,hooks,legacy,receive,send,commit,compose}.rs`, the pairing changes.

1. **Commit before release.** Every path holds: a frame's body and reply only after its receipt commit; a promotion's reply only after the table commit (C04, C10, C22); boot RESYNCs after their commit at load; the hello after its own; flight 4 after the Pending save (P-15).
2. **Nothing twice, no reuse.** Replacement and deletion clear the row and its held RESYNC. One hole in the tests, not the code: nothing held that I's replaced session leaves RAM (R12 survived every suite). `a_replaced_session_of_the_initiator_accepts_nothing` now does.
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
