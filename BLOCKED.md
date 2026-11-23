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

## 3. `make verify`: `scripts/check_entropy_sites.py` (threat T7) fails

Command: `make verify` (every step before this one passed: fmt, clippy, workspace and feature tests, the three
riscv32 builds, cargo deny, the bare-metal graph). Run alone, the later steps pass except `scripts/run_py_tests.py`,
whose one failure is `test_the_real_repository_passes`, the same check run on this tree.

First error lines:
```
entropy sites: crates/cairn-core/src/session.rs: cannot analyse: a #[path] attribute is not supported
entropy sites: expected exactly one non-test `impl ... Entropy for`, found 2: crates/cairn-core/src/session/commit.rs (NoReseed), crates/cairn-primitives/src/entropy.rs (CheckedEntropy<E>)
```

a. `#[path]`: the two `#[path = "ratchet/legacy.rs"]` and `#[path = "resync/legacy.rs"]` declarations in
`session.rs` are F0 A's layout (plan 1.6 "The legacy move"); the frozen `ratchet.rs` and `resync.rs` may not declare
them. The check fails on the `ORACLE_f0` tree too (run on `1baf722`). Removing the attribute needs one of: moving
the two files under `session/` (changes plan 5.2's paths and the delete targets of M3 D and M4b D, and leaves the
frozen `ratchet.rs`/`resync.rs` doc comments pointing at the old paths), declaring them from the frozen files, or
the script accepting a `#[path]` whose target it scans (it already scans every file under `crates/*/src`).

b. `NoReseed`: `Session::test_halt_now(store, cause)` (called by the frozen `conformance/tests/f0/halt.rs:138`
with no entropy argument) must commit through `Store::commit_session<E: Entropy>(.., reseed: None)`, which needs a
concrete `E`. The only `Entropy` type in the node's crates is `CheckedEntropy<E>`, itself generic, so F0 added an
uninhabited `enum NoReseed {}` (no value exists, so no draw can ever happen). The script counts it as a second
entropy site. A feature gate does not help: the script ignores `cfg(feature)`. Options: (i) the script accepts an
uninhabited type; (ii) the store gets a commit without a reseed argument; (iii) the oracle gives `test_halt_now`
an `Option<&mut CheckedEntropy<E>>` argument, so the hook can pass `None` for a concrete `E` the test supplies.
Option (iii) or (ii) keeps the T7 tripwire unchanged. The halt path of `send_message` already has an `E`.

Because the gate is red, the pull request "F0: foundation (oracle frozen, implementation)" was not opened.
