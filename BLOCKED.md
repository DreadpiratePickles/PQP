# Blocked: needs a human (F0 Stage D, two units)

Stop rule of plan 2026-11-21, Stage D: "a needed change to a protected or oracle path". 39 of the 41 F0 units pass.
The two below cannot pass through any change inside F0 Stage D's mutable paths (`crates/cairn-core/src/...`, plan 5.2).
Each assumes a store behaviour that the landed `cairn-store` does not have. The fix is either the oracle (frozen at
`ORACLE_f0` = `1baf722`) or the store (not an F0 Stage D path). Both are decisions for the controller or the owner.

Command: `cargo test --manifest-path conformance/Cargo.toml --locked --test f0`

## 1. `f0-read-error-during-commit-is-failed-commit`

First error line:
`send with an unreadable hot record: Ok(Released { frames: [...], .. }) from a failed commit` (`conformance/tests/f0/commit.rs:205`).

Cause: the test arms `fail_reads(ReadFault::Record(hot_id(0)))` and expects `Store::commit_session` to fail on a read.
The landed `commit_session` (`crates/cairn-store/src/commit.rs`, `locate`) reads only the key ring. It never reads a
record slot (it keeps the current slot in RAM), so the fault is never hit and the commit succeeds. Plan 1.4a says
"no `Session` function reads the store after `load` except through `commit_session`", so the core cannot cause the
read either. Options: (a) the oracle arms `ReadFault::KeySlot(..)` on the hot record's current key slot, which
`locate` does read; (b) the store reads the current record during a commit.

## 2. `f0-load-out-of-service-session-is-refused-alone`, case `LaterVersion`

First error line:
`assertion left == right failed: later record version (R7-20)  left: Store(Lost)  right: Store(Unavailable)` (`conformance/tests/f0/codec.rs:926`).

Cause: the test increments byte 0 (the record `version`) of both slots of session 1's hot record. The store reports
R7-20 "unavailable" only for a record that opens under its key with its own header as associated data
(`record::opens_as_other_version`). The version byte is part of that header, so an edited byte fails the AEAD and the
store reports the record lost (S-01), correctly. A test needs a record that a later build wrote: one sealed with a
different version byte under the record's key. The other three faults of this unit (`BootCommit`, `Lost`,
`ReadError`) pass. This was checked by running the unit once with the `LaterVersion` case left out locally; the
frozen file was then restored and `shasum -c oracle.sha256` passes.

Neither failure weakens or is weakened by the core: `load` passes every `StoreError` through unchanged
(`session/commit.rs`, `read_records`), and `commit_and_release` maps a commit error by `store.poisoned()` (1.4a).
