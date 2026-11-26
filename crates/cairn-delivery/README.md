# cairn-delivery

> **Unreviewed. Unaudited.** No human cryptographer has reviewed this crate
> or the Cairn specification under it (gate G3). The C9 oracle was written and
> reviewed by AI sessions; no human has checked it either.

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
  `OutboxConfig::region = Some(geometry)`, `open` refuses `Config` unless the
  ring holds the sizing rule of design note section 4 (`capacity + 1` live
  key slots, one transient slot, one sector of reclaim reserve, at least
  three sectors). With `None` (the default), the rule is the platform's: an
  undersized region refuses commits with nothing lost, but can then refuse
  `cancel` and the T13 erase too, so a not-sent body can outlive its
  retention; the pump reports that refusal in `Pumped::error` (C9O-11).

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
  21 units, run by `make conformance-done` (`stages/02_build/loop/c9/`).
- The heap scans in `conformance/tests/m2_heap_scan.rs` (the five `outbox_`
  tests, in `make verify`): no body marker, no wrapping key an entry's hot
  record had, no encoded frame list, and no frame of a carried, cancelled or
  expired entry in a heap block the outbox frees, at any step; plus a
  positive control. Their
  region is a log-free `Medium` in the test file, because `MemMedium`'s
  growing operation log frees old blocks holding the keys it logged.
- `tests/sizing.rs` (C9O-11): a declared region below the sizing rule is
  refused with the medium untouched; a region exactly at the rule cycles a
  full outbox through accept, seal, carried, cancel and expiry, across
  reboots, with no refusal.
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
