# 2026-11-26: plan unit U4, the capped-sender driver

Branch `pqp/u4-capped-driver` from `origin/P=QP` at `3c00981`. Plan: `docs/superpowers/plans/2026-11-25-p-eq-qp.md`, U4, answering assessment finding F2.

## What was found

F2 was written against `main`, where `Node::send` returned at `send_check` before `take_resync` and `Node::tick` did not poll sessions. On `P=QP` the M7 slice (commit `9e9947f` and its fixes) already replaced that: `Node::tick` calls `poll_row` for every row, which calls `Session::poll` for a Paired session, and a capped one only when `capped_resync_gap_ms` has passed since its last frame (`node/carrier.rs`). So no code change was needed.

## What was done

- `crates/cairn-core/tests/u4_capped_driver.rs`, 11 tests. The cap is reached by real traffic: I sends until `Capped` (7,648 bodies) while every frame of R is lost, and R misses I's last frames. Recovery runs on `tick` and `on_carrier` only. Covered: recovery and once-only delivery after it; a lost announcement; lost retransmissions; 0 to 4 lost replies against the limiter schedule of line 606 (0, 60, 180, 420, 900 s) plus the capped gap; 1 and 20 reboots while capped, with and without the timer restarting; a peer reboot; a timer that went back; two capped parties; no data frame while capped; one frame per gap with no writes for the copies, and nothing from idle sessions; the announcement carried by a receipt.
- All 11 passed on the code as found: they are controls against a regression to F2.
- Hand mutation on a scratch copy (12 mutants of the driver: `node/carrier.rs`, `session/compose.rs`, `session/sync.rs`, `resync/sender.rs`): every one killed. The F2 reconstruction (tick polls no session) fails 10 of the 11 tests; the receipt test passes there, as it should.
- `docs/status.md` row for U4; one clause in `crates/cairn-core/README.md`.

## Open, for the controller

- The rule (e) announcement waits for the capped pace from the session's last frame (up to 60 s after the last send), unless a receipt carries it first. A proposed ruling is in the report.
- `cairn-accept`'s drain reboots both nodes every third probe round when a probe send is refused. With the tick driver that crutch should not be needed, and it can hide a stall. No acceptance cell reaches the cap (conversations are 20 to 120 messages), so it does not fire today. Not changed here.
