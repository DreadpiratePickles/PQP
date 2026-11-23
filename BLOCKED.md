# Blocked: needs a human (M3 Stage D, branch `m3/build`)

Five frozen M3 units (`ORACLE_m3 = 9f05b87`) expect behaviour that contradicts other frozen M3 units, the frozen reference model (`conformance/tests/m3/model.rs`, which `m3-cap-liveness-trace-replay` compares the sessions against frame by frame), and the rulings. No implementation can pass both sides. None of these units was edited, and nothing works around them. The implementation follows line 605, G1, G10 and the reference model. With it, 66 of 71 M3 units pass, `m3-cap-liveness-trace-replay` among them.

Command, for every case: `make conformance MILESTONE=m3` (the `--test m3` target of `conformance/Cargo.toml`).

## 1. `m3-rule-f-reply`: RESYNC(b + 1) is expected to move b

First error line: `tests/m3/session.rs:420:5: assertion left == right failed: fresh: the report changed  left: (240, false) right: (241, false)`

Sequence:
1. Fresh pair. I accepts R's flagged RESYNC(240). Its b moves from 0 to 240 (line 605: 240 > b + 1). I replies with a fresh RESYNC(1) reporting 240.
2. I accepts R's flagged RESYNC(241). Here 241 = b + 1, so line 605 says "Otherwise change no position": b stays 240.
3. The unit expects a fresh reply reporting 241.

Why this is wrong: the report is b, which is still 240. F is current, F.ack equals the report and F's flag equals the present state, so G9 makes the reply F, byte-identical. The reference model agrees (`World::deliver` jumps only when `j > b + 1`). Two frozen units also pin the opposite of what this unit expects: `m3-deferred-boot-resync-sealed-on-release` (`boot.rs:206`, "line 605: j' = b + 1 changes no position", and Y then reports b = cap - 1) and the machine unit `m3-on-receipt-jump-and-skipped` (`jump_to: None` at b + 1).

## 2. `m3-one-way-link-spends-at-most-rule-c-and-f`: the same expectation

First error line: `tests/m3/property.rs:285:5: X's fresh RESYNCs: rule (e), rule (c), rule (f) with news  left: [(240, 0, true), (241, 236, true), (242, 239, true)] right: [(240, 0, true), (241, 236, true), (242, 240, true)]`

Sequence:
1. Y boots at 236 and sends until it is capped. X accepts every frame, so X's b is 239.
2. Y's rule (e) RESYNC(240) is b + 1 at X. No position change, so X's rule (f) reply reports 239.
3. The unit expects 240.

The cause and the conflicting units are those of case 1.

## 3. `m3-window-bounds` (session part): rule (c) is expected not to fire without an F

First error line: `tests/m3/receiver.rs:123:5: assertion failed: res.frames.is_empty() && res.deliver.is_none()`

Sequence:
1. Fresh pair. R (b = 0, no RESYNC ever sent) accepts I's RESYNC(256), so b becomes 256.
2. The unit expects R to release nothing.

Why this is wrong: G1 defines L as "F.ack_block if F is stored and F.ack_epoch = E, otherwise 0". With L = 0, b = 256 >= L + 64, so G10 rule (c) is due and R seals RESYNC(1) reporting 256. The reference model does the same (`l = f_ack.unwrap_or(0)`). So does `m3-rule-c-report-stale`, where a fresh I at L = 0 accepts RESYNC(64) and must reply, and `m3-cap-liveness-trace-replay`, whose near-cap traces deliver the boot RESYNC(239) to a party with no F and compare the rule (c) reply frame by frame.

## 4. `m3-power-loss-at-every-mutation`: the same expectation, in the setup

First error line: `tests/m3/property.rs:784:9: power loss None: X never reaches its cap`

Sequence:
1. In the fault-free run, X (R) boots at 237 and its boot RESYNC(237) is delivered to Y (a fresh I).
2. Y's b becomes 237 >= 0 + 64, so G10 rule (c) is due. Y seals RESYNC(1) reporting 237.
3. X accepts it, and line 605 raises A to 237. X's cap is now block 477.
4. The script's 200 sends never reach it. The script's comment says "X hears nothing", which assumes Y does not reply.

The cause and the conflicting units are those of case 3.

## 5. `m3-rule-g-peer-behind`: rule (g) after a RESYNC sealed earlier in the same block

First error line: `tests/m3/session.rs:459:5: assertion left == right failed: one RESYNC then the message  left: 1 right: 2`

Sequence:
1. R fills block 0. Rule (b) then seals RESYNC(1) and RESYNC(2) at the block starts of 1 and 2.
2. R stands at (2, 1). It accepts two of I's RESYNCs, each reporting ack_block 0.
3. The unit expects rule (g) to seal RESYNC(3) at the start of block 3.

Why this conflicts: the reference model sets "the block for which rule (g) has already acted" (`g_block`) on every seal (`World::seal`). After RESYNC(2), a peer report that arrives during block 2 owes nothing (`g_block == Some(p)`). I also implemented the unit's reading, which sets the block only when rule (g) was among the rules served. `m3-cap-liveness-trace-replay` then failed: `random trace 30, move 43 Send(1): party 1's frames against the model  left: [Resync { from: 1, j: 3, ack: 2, flag: false }, Msg { from: 1, j: 3, i: 0 }] right: [Msg { from: 1, j: 3, i: 0 }]`. The implementation now follows the model.

## What a human needs to decide

- Cases 1 and 2: keep line 605 as written, and correct the two units to expect F (case 1) and a report of 239 (case 2). Or rule that RESYNC(b + 1) moves b, and then also correct `m3-deferred-boot-resync-sealed-on-release`, the machine units and the reference model.
- Cases 3 and 4: keep G1's L = 0, and correct `m3-window-bounds` (R replies under rule (c)) and the power-loss script (for example Y booted at b >= 237 first, or Y's replies withheld). Or rule that rule (c) needs a stored F, and then also correct `m3-rule-c-report-stale`, the reference model and the trace replay.
- Case 5: decide whether a RESYNC sealed for another rule in block j counts as rule (g) having acted for j. The reference model and the unit then need to agree.
