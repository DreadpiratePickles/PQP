# cairn-delivery

> **Unreviewed. Unaudited.** No human cryptographer has reviewed this crate
> or the Cairn specification under it (gate G3). The C9 oracle was written and
> reviewed by AI sessions; no human has checked it either. The re-freeze of the
> oracle for ruling R7-C8 and the crate changes it needed were covered by the U5 slice
> review of 2026-11-28 (`stages/03_verify/output/c8_build_review.md`, PASS WITH FIXES).

The persistent outbox of plan unit U6 (ruling R7-C9 in
`stages/00_design/output/revision7_rulings.md`; design
`stages/00_design/output/u6_outbox_design.md`). `no_std` with `alloc`,
`forbid(unsafe_code)`, builds for `riscv32imac-unknown-none-elf` (R11).

`Outbox` is the holder of ruling R7-37 for every message the application
gives it. It keeps each message as one entry on a flash region of its own,
through an unchanged `cairn_store::Store`, so a message survives a power
loss. It commits an entry before it asks the core for a frame (O1), commits
the frames the core released before it hands them to the platform (O2), and
after a power loss re-releases those frames byte-identically instead of
asking the core again. The receiver's core accepts at most one copy of a
message frame (specification line 581, M2 line 613), so no body is delivered
twice and no entry is used twice by a power loss. No identifier goes on air.

## After ruling R7-C8 (capability statements)

A full session sends no user message until the capability statements are
exchanged (K-09). For the outbox that is a wait: a body accepted before the
exchange stays queued, is shown waiting once, counts no attempt, and goes out
at the first pump after the exchange. `OutboxConfig::new` sets `max_body` to
`max_frame - 21 - 33 - 1` (the 1 is the application type byte; 178 on
Meshtastic). `accept` refuses `BodyTooLong`, writing nothing, when a body is
above that or above the peer's exchanged limit (`Node::max_user_body`). A body
queued before the exchange that is then above the peer's limit is committed
not sent (`TooLong`), shown once, and blocks nothing behind it.

## What it does not give

- **Delivery.** There is no end-to-end receipt. LoRa loses frames; a
  re-released frame can also come too late for the receiver's window. That is
  a lost message, never a duplicate.
- **Secrecy of a waiting body against whoever holds the device** (P10 in
  `docs/pq-claims.md`). The region's wrapping keys live on the same flash.
  The body of a queued entry is readable from a flash dump while it waits
  (no time bound: while its session is capped or unavailable), and a
  not-sent body until it expires (72 hours of the node's clock by default)
  or is cancelled, and for one boot after a power loss inside an erase. A
  sent body is unrecoverable from the region once its entry is sealed.
- **Order to one peer across a row that did not read** (C9B-3). A new
  entry's `seq` is one more than the largest `seq` of the rows that read at
  that time. While a row of the region does not read (T10, shown
  `NotSent(Unreadable)`), its `seq` is not counted, so an entry accepted
  then can take the same `seq` and, in a lower row, be offered before it
  once that row reads again: one peer then gets a later message first.
  Nothing is lost or delivered twice by it: each entry is still offered at
  most once to the core and its frames re-released only byte-identically,
  and the receiver accepts at most one copy of each frame. Order is kept
  whenever every row reads.
- **Rollback detection** (P7). A writer of the region can roll an entry back
  to queued; the outbox then offers it again and the receiver delivers it a
  second time under a new counter. No counter or key is reused.
- **A checked region size unless the platform declares it.** With
  `OutboxConfig::region = Some(geometry)`, `open` refuses `Config` unless
  the ring has at least `capacity + 5` erase sectors (C9B-1; the earlier
  rule of C9O-11 counted slots, and a region exactly at it could be wedged
  for good by one torn power loss). The reason is in the doc of
  `RegionGeometry::holds`: a sector with nothing live must exist whenever
  the ring reclaims, and spare slots cannot guarantee it. What the rule
  gives, on the store's in-memory medium only: after any one power loss,
  plain or torn, at any write, the region opens again and every `cancel`,
  `carried`, seal, not-sent commit and T13 erase still succeeds
  (`tests/sizing_power.rs`, and the build review's random sweep recorded in
  `stages/02_build/loop/c9/progress.md`). It does not cover a second power
  loss inside the recovery boot, or a real flash medium whose reclaim
  differs (Phase 3). With `None` (the default, kept because the frozen C9
  oracle opens regions without declaring them; C9B-2), nothing is checked:
  an undersized region can poison the outbox on `accept` (`Unknown`, then
  `Poisoned`), refuse `cancel` and the T13 erase, and after a power loss
  refuse every later `open` (`Store(BootCommit)`). Its bodies then stay on
  flash with no bound. Every one of these is a returned error; nothing is
  lost silently or sent twice.

## Layout

- `src/lib.rs`: the public types (`MessageId`, `Carriers`, `OutboxConfig`,
  `RegionGeometry`, `EntryView`, `Event`, `Pumped`, `DeliveryError`,
  `Body`, `Refused`).
- `src/outbox.rs`: `Outbox` and the state machine T1 to T13.
- `src/record.rs`: version `0x01` of the outbox format inside the store's
  records (the 84-byte entry record, the frame list, the region marker
  `cairn-outbox`). Strict: anything else makes a row unreadable, which is
  kept and never offered (T10, R7-20).

T6p (a sealed entry whose session becomes available after `open`) is kept
as a defensive branch: with today's `Node` a session is served only from
`Node::boot`, so it does not run (C9O-10).

## Tests

- The C9 oracle: `conformance/tests/c9.rs` and `conformance/tests/c9/units.rs`,
  23 units (21 before the R7-C8 re-freeze), run by `make conformance-done` (`stages/02_build/loop/c9/`).
- The heap scans in `conformance/tests/m2_heap_scan.rs` (the five `outbox_`
  tests, in `make verify`): no body marker, no wrapping key an entry's hot
  record had, no encoded frame list, and no frame of a carried, cancelled or
  expired entry in a heap block the outbox frees, at any step; plus a
  positive control. Their
  region is a log-free `Medium` in the test file, because `MemMedium`'s
  growing operation log frees old blocks holding the keys it logged.
- `tests/sizing.rs` (C9O-11, C9B-1): a declared region below the sizing
  rule is refused with the medium untouched; a region exactly at the rule
  cycles a full outbox through accept, seal, carried, cancel and expiry,
  across reboots, with no refusal (no power loss).
- `tests/sizing_power.rs` (C9B-1): one power loss, plain or torn, at every
  mutation of the region in scripts that keep the outbox full, on regions
  exactly at the rule; after it every operation must still succeed. A
  control shows the same sweep wedges a region at the earlier rule.
- `tests/review_probes.rs`: the build review's send-once probes (P1 to P6),
  P3 and P3b at the rule of C9B-1.
- `tests/order_and_refusals.rs` (C9B-4): a refused erase keeps its entry
  listed; `seq` order across freed rows.
- `tests/expiry.rs`: an entry made not sent by a pump is shown `NotSent`
  by it and expires only at a later pump, even at retention 0.
- Unit tests of the encodings and the config in `src/`.
- The six holder methods' gates: `crates/cairn-core/tests/holder_rng.rs`
  (C9O-12).

## Dependencies

- `cairn-core` (workspace): the `Node` the outbox drives (`send`,
  `sessions`, `session_th`, `rng_ok` and the six holder methods of ruling
  R7-C9 item 8), `Output`, `CoreError`, `Profile`, `FrameType` and
  `FRAME_OVERHEAD`.
- `cairn-store` (workspace): the unchanged `Store` and `Medium` the region
  runs on; `test-util` only as a dev-dependency (M1-F12).
- `cairn-primitives` (workspace): the `Entropy` trait, for the `E: Entropy`
  bound of `Node<M, E>` only; the crate draws nothing itself.
- `zeroize` =1.9.2, `alloc` (MIT OR Apache-2.0, already in the tree, the
  version the store uses): wipes every copy of a body the outbox makes.
