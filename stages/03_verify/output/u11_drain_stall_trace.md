# U11: why the probe send stays refused when the drain's reboot is removed

Card U11-DRAIN-TRACE, 2026-11-29, coder-pqp (Claude). Worktree `wt-u11`, branch `pqp/u11-drain` at `5868a6f`. A trace, not a fix. AI work, no human review, no security claim.

**Finding being traced (U11-DRAIN).** Without the drain's every-third-round reboot (`crates/cairn-accept/src/driver.rs:919-922`), seeds 3110 (loss 40, independent), 4199 (loss 40, bursty) and 1007 (loss 40, bursty, `link_exchange`) end with `ProbeUnsent`.

**Verdict: (a), harness timing.** No frame the specification requires goes unsent. Nothing outside the drain is needed: each conversation heals by §7.6 rules (b) and (g), about 28 to 30 minutes of node time into the probe phase. The drain gives about 3 minutes. The K-09 gate (R7-C8 item 2) is the cause of the slowness: it leaves statement frames as the only traffic, about one per 60 s per side, and rules (b) and (g) act only at a block start (32 entries). On 3110 and 4199 the harness also causes the dead direction: the drain's own first reboot sends its boot RESYNC on the lossy channel.

## Method

Temporary instrumentation in `driver.rs` only; all of it is removed (`git diff -- crates/` is empty):
- one `eprintln!` per node call, for the seed in `CAIRN_TRACE_SEED`. It shows the operation, the result or error, the carrier disposition, the `Sealed`/`Opened` audit events with epoch, counter and resync flag, `Node::capabilities` (own generation, `acked`, peer generation), `Node::sessions` (status, capped) and `Node::send_position` (epoch, block, index);
- one line per boot, with the RESYNCs the boot sealed;
- channel `sent()` and harness `arrived` around the drain's first reboot and pump;
- the reboot of lines 919-922, gated on `CAIRN_KEEP_REBOOT` (off: removed, on: as committed);
- the probe phase's round count and per-round time step, from `CAIRN_PROBE_ROUNDS` and `CAIRN_PROBE_STEP_MS` (default: 60 rounds and `GAP_MS` = 1 s, as committed).

No change in `cairn-core`. The runner is a throwaway program kept outside the repository (`scratchpad/u11-probe/trace.rs`). It calls `cairn_accept::run(&generate(seed, Cell { loss_pct: 40, bursty }), true)` and prints the violations and stats. It is built against the instrumented library after `cargo build -p cairn-accept --locked --lib`, with `rustc --edition 2021 -C opt-level=2 trace.rs --extern cairn_accept=target/debug/deps/libcairn_accept-<hash>.rlib -L dependency=target/debug/deps`. A run looks like `CAIRN_TRACE_SEED=3110 ./trace 3110 indep`. In a resync audit event, the counter is the block.

## 1. The refusal

Every refused probe send returns `CoreError::Capability(CapsFailure::K09)`, the exchange gate. It never changes, and no other refusal occurs: no `Capped`, no `Halted`, no `Limit`, no store error.

| Seed | I (side 0) | R (side 1) |
|---|---|---|
| 3110 | K-09 on all 188 drain sends (128 drain rounds + 60 probe rounds) | K-09 on all 188 |
| 4199 | K-09 on all 188 | K-09 on all 188 |
| 1007 | K-09 on all 188 | gate open: 129 sends accepted, its probe sent in probe round 0 |

## 2. State at the start of the drain

Positions are the next entry as (epoch, block, index). b is the receiver's current block for the peer's chain (§7.5).

| Seed | I: own gen, acked, peer gen, next entry | R: own gen, acked, peer gen, next entry | Neither side capped; both Paired |
|---|---|---|---|
| 3110 | 1, 0, 1, (0, 2, 1) | 1, 0, none, (0, 0, 2) | R has never opened a frame from I: b = 0 |
| 4199 | 1, 0, 1, (0, 2, 1) | 1, 0, none, (0, 1, 1) | as 3110 |
| 1007 | 1, 0, 1, (0, 3, 2) | 1, 1, 1, (0, 2, 6) | R's b for I = 1 |

In each seed, the direction I to R is dead in the sense of §7.5. I sends in a block at or above R's b + 2, and R recognises message frames only in blocks b and b+1 "until a RESYNC lands" (§7.6 claim (1)). The RESYNC that would have moved R was I's last boot RESYNC (rule (a)), and it was lost:

| Seed | I's last boot | Boot RESYNC sealed | Fate |
|---|---|---|---|
| 3110 | drain start, t = 24.8 s: the first reboot of `drain()` (line 862; I's medium was still armed) | block 2 | sent by the `pump()` at line 866, **before** the drain switches to lossless channels (line 871): 1 frame sent, 0 arrived |
| 4199 | drain start, t = 33.2 s, both sides armed | I block 2, R block 1 | same line order: 2 sent, 1 arrived (R's, which I accepted; I's was lost) |
| 1007 | lossy part, t = 13.6 s (I's second power loss) | block 3 | lost at 40% loss. R accepted I's block-2 boot RESYNC at t = 4.0 s, but 2 is not above b + 1 = 2, so b stayed 1 (§7.6 "On receipt") |

I's statement may carry the ack R needs, but every frame I sends then gets `NoTag` at R (M-03): 8 frames on 3110 and 4 on 1007 over the drain.

## 3. The probe rounds, with the reboot removed

Each round advances node time by `GAP_MS` = 1 s and calls `tick` on both nodes. The 128 drain rounds plus 60 probe rounds cover about 188 s of node time.

| Seed, 60 probe rounds | Ticks of I: frames sealed | Ticks of R: frames sealed | Offers to R | Offers to I |
|---|---|---|---|---|
| 3110 | 2 statements, 58 empty | 1 statement, 59 empty | 2, both NoTag | 1, Accepted |
| 4199 | 2 statements, 58 empty | 1 statement, 59 empty | 2, both NoTag | 1, Accepted |
| 1007 | 1 statement, 59 empty | 0 (R's gate is open; it sent its probe) | 1, NoTag | 1, Accepted |

No RESYNC is sealed in any probe round, and none in the drain rounds of 3110 and 4199. On 1007, R seals four rule (b) RESYNCs in the drain rounds (blocks 3 to 6, at 41.4, 73.4, 105.4 and 137.4 s), and I accepts each one. I's answer to each is the rule (g) RESYNC below, which is owed but not yet due.

The node's pacing against the drain:

| Figure | Value | Effect here |
|---|---|---|
| `caps_resend_gap_ms` | 60 s base, doubling after a timer resend to 1 h | statements leave about once per 60 s |
| K-09 send while owed (`note_gated_send`, `statement.rs:140`) | makes the statement due at once, at most once per base interval (60 s) | the drain's send every round yields one statement per 60 s, no faster |
| `capped_resync_gap_ms` | 60 s | not reached: neither side is capped |
| `boot_resync_gap_ms` (harness sets 1 s) | spacing between boot RESYNCs of different chains | one chain per side; not involved |
| Entries per block | 32 (`chain.rs:25`) | rules (b) and (g) act only at a block start |

Why no rule sends a RESYNC within 188 s:
- (a) is sent once per boot. It was sent, then lost (section 2).
- (b) for I: I is in the middle of a block, and it hears R. (b) for R: R is in the middle of block 0 (3110) or block 1 (4199). With one statement per 60 s, R needs about 27 more frames, about 27 minutes, to reach a block start, and only there does (b) fire (R has heard nothing from I).
- (c), (e), (f): not applicable. No one is capped, and R's b does not advance.
- (g) for I is owed once I accepts a rule (b) RESYNC from R reporting A with j ≥ A + 2. It is owed only at a block start (`block_start_rules`, `session/send.rs:66-86`): the core follows line 602's "send a RESYNC at the next block start". On 1007, (g) is owed from t = 41.4 s, but I is at (0, 3, 2) with 30 entries to go at about one frame per 60 s.

**Long-run check.** I ran the probe phase with no reboot for 600 rounds of 10 s (`CAIRN_PROBE_ROUNDS=600 CAIRN_PROBE_STEP_MS=10000`), about 100 minutes of node time. All three seeds then end with 0 violations, and the gate opens by the rules above:

| Seed | Probe phase starts | First RESYNC | Second RESYNC | First accepted send, I / R |
|---|---|---|---|---|
| 3110 | 152.8 s | R, rule (b), block 1, at 1812.8 s | I, rule (g), block 4, at 1902.8 s | 1912.8 s / 1902.8 s |
| 4199 | 161.2 s | R, rule (b), block 2, at 1851.2 s | I, rule (g), block 4, at 1911.2 s | 1931.2 s / 1921.2 s |
| 1007 | 142.4 s | (R's, already in the drain) | I, rule (g), block 4, at 1832.4 s | 1902.4 s / 152.4 s |

Recovery therefore takes about 28 to 30 minutes of node time from the start of the probe phase.

## 4. With the reboot left in (as committed)

Seed 3110, `CAIRN_KEEP_REBOOT=1`: in probe round 2 (t = 155.8 s) the reboot fires twice, once for each side's refused send. Each node boots twice and seals a rule (a) RESYNC at each boot: I at blocks 3 and 4, R at blocks 1 and 2 (the next entries after the boots are (0, 3, 0) then (0, 4, 0), and (0, 1, 0) then (0, 2, 0)). The RESYNCs are delivered on the now-lossless channel and accepted (`O(e0 c.. r1)`). R's window moves to I's block. At t = 156.8 s, I's next tick statement (entry (0, 4, 0)) is accepted by R. It carries I's ack of R's generation 1, so R's gate opens on that one frame: acked 1, peer gen 1. R's next frame carries R's ack, and at t = 157.8 s I's gate opens: I has acked 1, and its send is accepted. The run ends with 0 violations.

So the frame that opens the gate is the boot RESYNC (rule (a)) of the node whose direction is dead, delivered without loss. That node's next statement then gets through. Without a reboot that RESYNC is not sent, because rule (a) fires only at a boot. The only other path is rule (b) from the peer and then rule (g), both at a block start, about 30 minutes away at the statement pace.

## 5. Verdict and what follows

**(a) Harness timing.** Not (b): every RESYNC rule behaves as line 602 says. (a) was sent and lost; (b) and (g) wait for a block start, as written. Nothing was owed and left unsent, and the K-09 gate refuses as R7-C8 item 2 says. Not (c) either: the state recovers on air without any outside event, after about 30 minutes.

The drain gives about 3 minutes of node time at 1 s per round. To drain without a reboot it would need about 30 minutes or more of node time with ticks (for example 10 s or 60 s steps, about 200 rounds). Separately, on 3110 and 4199 the drain causes the dead direction itself: the first reboot (line 862) and its `pump()` (line 866) come before the switch to lossless channels (line 871). If the lossless channels were installed before that reboot, its boot RESYNC would not be lost. Whether that alone clears both seeds was not tested. 1007 would still need the long wait, because its boot RESYNC was lost in the lossy part.

For the lead:
1. **The real-user cost.** Two devices that part early at heavy loss can lose one boot RESYNC. In R7-C8's terms, they then wait about 30 minutes before any user message moves, on the default pacing of one statement per minute per side. A reboot of the silent side's device clears it at once (rule (a)). This is the C8B-1 cost seen from the other side, and the open R7-C8 question ("whether to change the resend schedule while the gate is shut ... measured against the airtime budget in U11") applies to it.
2. **A reading to rule on.** Rule (g) says "at the next block start". "Sending a RESYNC" lets a sender in the middle of block j0 move to j0 + 1 at once. If (g) were read as "move to the next block now", 1007 would heal at t ≈ 41 s and 3110/4199 at R's first rule (b) RESYNC. Rule (b) itself still waits for R's block start. The core takes the literal reading. This is a specification question, not a code defect.

Not settled by this evidence: whether other 40%-loss seeds stall for a different reason. Only the three seeds above were traced.
