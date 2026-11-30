# U11: how long the capability gate takes to open over a lossy carrier, and what it costs (C8B-1)

Card U11-C8B1-MEASURE, 2026-11-29, coder-pqp (Claude). Worktree `wt-c8b1`, branch `pqp/u11-c8b1` at `37461a7`. A measurement, not a ruling: the lead rules the schedule. AI work, no human review, no security claim. The tree is clean (`git diff -- crates/` is empty); every change below was temporary and is saved as a patch outside the repository.

## 1. The schedules, against the code as it is

The resend schedule lives in three places. Only the first is in this card's files:
- `caps.rs:47-49`: `RESEND_GAP_MS` (60 s) and `RESEND_CEILING_MS` (1 h).
- `session/statement.rs`: applies them. `statement_due` (line 281) uses the current interval. `statement_sent` (line 357) doubles it after a timer resend, up to `RESEND_CEILING_MS.max(base)`. `note_gated_send` (line 140) makes the statement due at once on a K-09-refused send, at most once per base interval.
- `NodeConfig::caps_resend_gap_ms` (`node.rs:146`, 60 s): sets the base for every session a `Node` loads or installs (`node/rows.rs:101`, `:261`). It replaces `RESEND_GAP_MS`, which is then reached only by sessions built outside a `Node`.

So S1 and S2 cannot be written exactly in `caps.rs`. What was measured:
- **S0**: the committed code.
- **S1, measured as "the interval never doubles"**: `RESEND_CEILING_MS = RESEND_GAP_MS` in `caps.rs`, so the ceiling is max(60 s, base) = 60 s. The card's S1 doubles again after the exchange. But a statement is owed only while `acked < own_generation` (`caps.rs:317`), and in these runs the own generation never rises after the first acknowledgement: no profile change at load, no K-06 in an honest run. So doubling can act only while the gate is shut, and the two forms give the same runs. The difference would show only for a restatement (a profile change, K-06).
- **S2, measured as "base gap 30 s"**: the driver sets `NodeConfig::caps_resend_gap_ms = 30_000` (environment variable `CAIRN_CAPS_GAP_MS`, temporary). The interval then starts at 30 s and doubles as today, and a K-09 send makes the statement due at most once per 30 s. For the reason above, "while the gate is shut" changes nothing in these runs. The same value in `caps.rs` (`RESEND_GAP_MS = 30_000`) does not reach a `Node` session; with it, no test fails (section 5).
- **S3: none.** The case that dominates the tail is a lost boot RESYNC (§7.6 rule (a)), as in the drain trace. That is the resync machine's business (rules (a), (b), (g)), not the statement schedule, and it is outside this card's files. A schedule changes only how soon a sender reaches a block start, which S1 and S2 already vary.

## 2. Method

**Measuring mode** (temporary, `driver.rs`, environment variable `CAIRN_C8B1`). The scripted lossy part runs as in `make accept-smoke`. Then, instead of the lossless drain, both nodes tick every 1 s of node time over the same lossy channels, with no user sends, until both gates are open or 4 hours of node time have passed. A side still shut at the bound is censored, and it is counted, not dropped. A power loss the script armed but that had not struck stays armed and may strike in this extension. The "Ext. reboots" column counts those.

**Counters** (temporary `Stats` fields, per side):
- t0: node time of the side's first `tick` with a loaded session.
- open: the first node time, checked after every node call, at which `Node::max_user_body(peer)` is `Some`, so a user send would no longer be refused K-09.
- T_open = open - t0.
- Statement frames: the carrier frames a `tick` released before the side's gate opened whose SHA-256 equals a `Sealed { resync: false }` audit event of that tick. Before the gate opens, statements are the only non-RESYNC frames a tick seals. Each one's count and bytes are recorded.
- Airtime, for frames sent while the pairing link was closed. Frames on the pairing link are counted as frames but cost no LoRa airtime.

**Airtime model.** `cairn_airtime::time_on_air_us`, the Semtech SX126x time-on-air formula (`crates/cairn-airtime/src/lib.rs`, from `sx126x_get_lora_time_on_air_numerator` in `Lora-net/sx126x_driver`), with the harness's one radio (`driver.rs`, `fn radio`): SF9, 125 kHz, CR 4/5, 8-symbol preamble, CRC on, explicit header, plus a 16-byte Meshtastic header per frame. It covers the Meshtastic profile only, because the harness runs every node on `MESHTASTIC`. MeshCore frames are not modelled, so for MeshCore only frames and bytes carry over. A 40-byte statement frame costs 0.349 s on this radio. For scale, specification v0.3 line 1016 states 360 s of airtime per hour for Meshtastic EU_868 (`docs/spec/cairn-wire-v0.3.md`, SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`).

**Runs.** The throwaway program `scratchpad/c8b1/m.rs` calls `cairn_accept::run(&generate(seed, Cell { loss_pct, bursty }), false)` for the four lossy cells of `make accept-smoke`: seeds 1000 to 1199 (20%, independent), 2000 to 2199 (20%, bursty), 3000 to 3199 (40%, independent) and 4000 to 4199 (40%, bursty). It splits them with `cairn_accept::stays_connected`, as `tests/u5_review_probes.rs` does, and writes one CSV line per side. It is built against the release library (`cargo build --release -p cairn-accept --lib --locked`, then `rustc --edition 2021 -C opt-level=3 m.rs --extern cairn_accept=target/release/deps/libcairn_accept-<hash>.rlib -L dependency=target/release/deps`). Runs: `CAIRN_C8B1=1 ./m S0`, `CAIRN_C8B1=1 CAIRN_CAPS_GAP_MS=30000 ./m S2`, and `CAIRN_C8B1=1 ./m1 S1` (the binary built with the S1 `caps.rs`). Each run took about 21 s, without the lock. Percentiles are nearest-rank over the sides (two per conversation). A censored side counts as infinite, so a percentile that falls on one reads "cens.".

## 3. Results

Conversations that stay connected exchange over the pairing link at time 0 under every schedule. In all four cells and all three schedules: 150 conversations, every side open before the carrier is used, T_open 0, one statement frame per side, 0 airtime. The table shows the conversations that part early (50 per cell, 100 sides).

| Cell | Sched. | Sides open at end of script | Both open | T_open median | p90 | p99 | max | Stmt frames mean / max | Airtime mean / max | Censored sides | Ext. reboots |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1000, 20%, ind. | S0 | 96% | 47/50 | 0.4 s | 2.4 s | 422.6 s | 430.8 s | 2.2 / 9 | 0.78 / 3.14 s | 0 | 2 |
| | S1 | 96% | 47/50 | 0.4 s | 2.4 s | 182.6 s | 190.8 s | 2.2 / 9 | 0.78 / 3.14 s | 0 | 2 |
| | S2 | 96% | 47/50 | 0.4 s | 2.4 s | 212.6 s | 220.8 s | 2.2 / 9 | 0.78 / 3.14 s | 0 | 2 |
| 2000, 20%, bursty | S0 | 98% | 49/50 | 0.4 s | 1.2 s | 121.8 s | 122.8 s | 2.1 / 5 | 0.75 / 1.75 s | 0 | 0 |
| | S1 | 98% | 49/50 | 0.4 s | 1.2 s | 121.8 s | 182.8 s | 2.2 / 6 | 0.75 / 2.10 s | 0 | 1 |
| | S2 | 100% | 50/50 | 0.4 s | 1.2 s | 31.6 s | 32.0 s | 2.2 / 7 | 0.76 / 2.44 s | 0 | 0 |
| 3000, 40%, ind. | S0 | 72% | 32/50 | 1.2 s | 187.2 s | cens. | cens. | 3.4 / 17 | 1.19 / 5.94 s | 2 | 18 |
| | S1 | 72% | 32/50 | 1.2 s | 127.2 s | cens. | cens. | 8.0 / 245 | 3.10 / 116.09 s | 2 | 18 |
| | S2 | 84% | 37/50 | 1.2 s | 33.4 s | 15.8 min | 63.5 min | 3.3 / 12 | 1.15 / 4.19 s | 0 | 8 |
| 4000, 40%, bursty | S0 | 78% | 38/50 | 0.4 s | 242.8 s | cens. | cens. | 3.2 / 20 | 1.11 / 6.98 s | 4 | 16 |
| | S1 | 78% | 38/50 | 0.4 s | 182.2 s | 67.1 min | 67.1 min | 4.3 / 71 | 1.56 / 30.38 s | 0 | 16 |
| | S2 | 83% | 40/50 | 0.4 s | 63.8 s | cens. | cens. | 3.2 / 22 | 1.12 / 7.68 s | 4 | 9 |

Censored sides, each still shut after 4 h of ticks over the lossy channels:
- S0: 3190 (both sides; 17 and 12 frames), 4070 (R; 13), 4135 (I; 11), 4199 (both; 20 and 14).
- S1: 3190 (both sides; 245 and 243 frames, 116 s and 85 s of airtime).
- S2: 4070 (R; 14), 4135 (I; 12), 4199 (both; 22 and 15).

S2 opens more sides by the end of the script (84% and 83% at 40% loss, against 72% and 78%), because its shorter interval also acts inside the scripted part. The extension reboots also differ by schedule: an armed power loss strikes after a number of medium writes, so it depends on the traffic. They confound the tail. A reboot sends a boot RESYNC that can heal a dead direction, or can lose it.

**Seed 3190 under S1, observed but not traced.** Both sides send a statement a minute for 4 h, and neither gate opens. Temporary counters show:
- R to I works: I accepts 154 of R's frames.
- I to R is dead: R gets 146 `NoTag`.
- In the extension R sealed 7 RESYNCs and I only 2.

I hears R, so rule (b) never fires for I. Rule (g) becomes owed again only once I is in a new sending block (`session/window.rs:217`), and then waits for a block start. Why I sealed only 2 RESYNCs in about 7 blocks was not traced. It may be worth a trace like the drain's.

**Airtime per hour while the gate is shut** (one side, with no user sends, from the code's schedule):
- S0: statements at 0, 60, 180, 420, 900 and 1,860 s, so 6 in the first hour (2.1 s of airtime), then at most one an hour (0.35 s).
- S1: 60 an hour (about 21 s an hour, 5.8% of 360 s), for as long as the gate stays shut.
- S2: statements at 0, 30, 90, 210, 450, 930 and 1,890 s, so 7 in the first hour (2.4 s), then at most one an hour.

A K-09-refused user send adds at most one statement per base interval under any schedule (60 s; 30 s under S2).

**Seed 1007 (40%, bursty).**
- Measuring mode (lossy ticks, no user sends): R's gate opens at 0.4 s under every schedule. I's gate: S0 censored (14 frames, 4.9 s of airtime in 4 h); S1 open at 1,936 s, 32.3 min (38 frames, 14.1 s); S2 censored (15 frames, 5.2 s). In this mode R sends nothing once its own statement is acknowledged, so I's dead direction heals only by I's own rule (b) RESYNC at its next block start. Only S1 reaches it within 4 h.
- The trace's setting: the U11 drain with the V2 patch (`scratchpad/u11-v2-with-counters.patch`, applied temporarily). The drain's probe sends are refused K-09 every round, which paces statements at the base interval whatever the doubling. S0 1,760 s (as the trace measured); S1 1,760 s (unchanged); S2 830 s (13.8 min). All three end with 0 violations and 4 reboots, all of them injected power losses.

## 4. The trade, in numbers

At 40% loss, for conversations that part early:
- **S1:** p90 T_open falls from 187 s to 127 s (independent) and from 243 s to 182 s (bursty). In the bursty cell the censored sides go from 4 to 0. Two sides of 3190 stay censored, at up to 245 statement frames (116 s of airtime in 4 h). Mean statement airtime per side rises from 1.19 s to 3.10 s (independent) and from 1.11 s to 1.56 s (bursty). The rise comes from the long tail: a shut side keeps sending 21 s an hour.
- **S2:** p90 falls to 33 s (independent) and 64 s (bursty), and the share open by the end of the script rises to 84% and 83%. In the independent cell the censored sides go from 2 to 0, with a worst case of 63.5 min. In the bursty cell 4 sides stay censored, as under S0. Mean airtime is about the same as S0 (1.15 s and 1.12 s), and the maximum rises from 6.98 s to 7.68 s.
- **The 20% cells:** every schedule has the same median and p90. The tails shorten: p99 falls from 423 s to 183 s under S1 and to 213 s under S2 (independent), and from 122 s to 32 s under S2 (bursty).
- **Seed 1007:** S1 alone heals it in the no-send mode (32 min). S2 alone halves its drain recovery (29 to 14 min).

## 5. Tests that pin the schedule

Run with each candidate in place: `cargo test -p cairn-core --locked --features pairing,test-hooks --no-fail-fast`; `cargo test -p cairn-accept --locked --no-fail-fast`; and, from `conformance/`, `cargo test --locked --test c8 --test c8_api --test c9 --test m4b --test f0 --no-fail-fast` (S2: c8, c8_api and c9 only). Each ran under the machine lock.
- **S1 (`caps.rs` ceiling):** 2 fail. `crates/cairn-core/tests/caps_u5_review_probes.rs`, `a_gated_send_uses_the_base_interval_after_the_resends_doubled` (line 32, premise "doubled"), pins that the interval has doubled to 240 s after two timer resends. `conformance/tests/c8/units.rs:1860`, `c8_resend_interval_doubles_to_ceiling`, pins the doubling up to the 1 h ceiling (the oracle unit of draft §7.8.3). Everything else passes: core 349 passed, accept 75, c8 24 of 25, c8_api 5, c9 23, f0 47, m4b 54.
- **S2 (`caps.rs` `RESEND_GAP_MS = 30_000`):** nothing fails (core 350, accept 75, c8 25, c8_api 5, c9 23), because the node sessions take their base from `NodeConfig`. A real S2 changes `NodeConfig::new` (`node.rs:146`), which is outside this card's files, so the tests that would pin 60 s at node level were not exercised. `caps_u5_review_probes.rs` (`BASE_MS = 60_000`) and the c8 units on the resend interval are the likely ones.

## 6. Patches (outside the repository)

- `scratchpad/c8b1/S1-caps-no-doubling.patch`: `caps.rs`, `RESEND_CEILING_MS = RESEND_GAP_MS`.
- `scratchpad/c8b1/S2-caps-half-base-sessiononly.patch`: `caps.rs`, `RESEND_GAP_MS = 30_000`. As section 1 says, it does not reach `Node` sessions. The S2 that was measured is the `CAIRN_CAPS_GAP_MS` line in the measuring-mode patch.
- `scratchpad/c8b1/measuring-mode-driver.patch`: `driver.rs`, the measuring mode, the counters (including the disposition and RESYNC counters used for 3190) and the S2 configuration hook.

## 7. What this does not show

- A simulated channel (`cairn-sim`: independent or two-state bursty loss at 20% and 40%, bounded reordering), not a radio. There is no collision, duty-cycle enforcement, mesh relaying or real timing.
- The smoke seeds only: 200 conversations per cell, 50 of them part early. Tails at p99 rest on one or two sides, and percentiles of the censored groups are not estimates of a distribution.
- One radio setting and one profile (Meshtastic, SF9/125 kHz/CR 4/5 with a 16-byte header). Airtime is the formula's, for statement frames only. It excludes the block-start RESYNCs that statements need, ACKs, and the peer's frames. No MeshCore airtime.
- The measuring mode sends no user messages after the script. With an application sending, K-09 refusals pace statements at the base interval under every schedule (the drain setting above), so S0's doubling matters less.
- Power losses armed by the script can strike in the extension and change the outcome. They were left in, not disabled, and counted.
- S1 and S2 are the nearest forms in section 1, not the card's exact wording.
