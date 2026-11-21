# Fallible medium reads: proposed API for R7-21 and R7-22 (ii)

Status: **proposal from the oracle author**. Nothing here is implemented. The
store's `Medium` trait (`crates/cairn-store/src/medium.rs`) has three reads
that cannot fail. R7-22 (ii) rules on "a medium read error" and R7-21 on
"every read succeeded", so a test can only produce the case once a read can
return an error. The four units that need it are in the second conformance
target `conformance/tests/m1_rulings_reads.rs`. That target is compiled out
by one line and listed as `blocked` in `stages/02_build/loop/m1_rulings_reads/checklist.json`.

Line numbers below are for the store at baseline
`c060294090ed7c4683ef9ac20c850b48db66a8fc`. The store sources are unchanged
on this branch.

## 1. Trait signatures

In `pub trait Medium` (`crates/cairn-store/src/medium.rs`), replace the three
reads. The other methods do not change.

```rust
/// Every programmed key location, valid or not. Erased locations are omitted.
/// `Err` when any location of the ring could not be read: the caller then
/// knows nothing about the ring (no partial list).
/// (The wiping and single-allocation rules of the current doc comment stay.)
fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError>;

/// Record ids that still have a programmed record slot.
/// `Err` when the listing could not be completed, which includes the case
/// where any record slot could not be read.
fn record_ids(&self) -> Result<Vec<u16>, MediumError>;

/// Bytes last programmed into that record slot: `Ok(Some(bytes))`;
/// `Ok(None)` only when the slot reads as erased or destroyed;
/// `Err` when the slot could not be read.
fn read_record(&self, record_id: u16, slot: RecordSlot)
    -> Result<Option<Vec<u8>>, MediumError>;
```

A failed read returns `MediumError::Io`. `PowerLoss` and `NoErasedLocation`
remain write-side errors. No new error variant is needed.

## 2. Semantics (what `Err` means)

- **`Err` means "unknown", never "erased".** A read that could not be finished
  returns `Err(MediumError::Io)`. It never returns `Ok(None)`, never omits the
  slot from `key_slots()` and never omits the id from `record_ids()`. `Ok(None)`
  and an omitted slot or id are evidence that the location is erased or
  destroyed. R7-21's automated wipe depends on that evidence, so an error must
  never be reported as erased.
- **`Err` on a read does not change the medium.** No mutation is counted and
  nothing is written.
- **What the store does with a read error** (R7-21, R7-22 ii). A read error is
  not a lost record (S-01) and not an invalid slot. Nothing is destroyed.
  - **While loading one session's hot or cold record at boot:** that session is
    unavailable for this boot. Other sessions load. Boot step 3 destroys
    nothing in that boot.
  - **While scanning the key ring or loading the global record at boot:** the
    whole node is unavailable for this boot. `Store::boot` returns
    `Err(StoreError::Medium(MediumError::Io))` with the medium kept. Nothing is
    destroyed and nothing is written.
  - **When the global record does not load:** the R7-21 check that allows the
    wipe needs every read to succeed. Any read error, including `record_ids()`
    and `key_slots()`, blocks the wipe and the format. The node is then
    unavailable for this boot, as in R7-21's "every other case".
  - **After boot**, a read inside `load`, `commit` or `delete` returns the error
    to the caller. The post-failure rules of R7-23 (b) apply as for any other
    medium error. `session_is_listed` (P-15 cleanup) counts a session as still
    listed when it cannot read the ring or the global record. It then keeps
    the material, because a read error never destroys.

## 3. MemMedium fault injection

These go in `crates/cairn-store/src/mem.rs`, behind the existing `test-util`
feature like the rest of `MemMedium`:

```rust
/// A read the in-memory medium fails with `MediumError::Io`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadFault {
    /// Both slots of this record id cannot be read. Because the listing
    /// reads every record slot, `record_ids()` fails as well.
    Record(u16),
    /// The key location at this address cannot be read. `key_slots()`
    /// returns the whole ring, so the call fails.
    KeySlot(SlotAddr),
    /// The listing of record ids cannot be completed. Slot reads still work.
    RecordIds,
}

impl MemMedium {
    /// Arm a read fault. It lasts until `reboot`, which clears every armed
    /// read fault (a reboot models a fresh power-up of the part).
    pub fn fail_reads(&mut self, fault: ReadFault);
}
```

- Several faults may be armed at once.
- A faulted read counts no mutation and adds nothing to `op_log`.
- `dump()` is not affected: it is the attacker's view of the chip and reads
  everything.
- `MemMedium::reboot` adds `self.read_faults.clear()`, and `MemMedium::new`
  initialises the list empty.

## 4. Mechanical edits for each implementer and caller

"Expect" below means appending `.expect("<what the test reads>")` to the call.
For a test this is a mechanical edit: tests run on an unfaulted `MemMedium`, so
the reads never fail there.

### 4.1 Store (`crates/cairn-store/src`)

| File | Line | Item | Edit |
|---|---|---|---|
| `medium.rs` | 161, 194, 197 | trait | the three signatures of section 1 |
| `mem.rs` | 159 ff., 175, 234 | `MemMedium`, `new`, `reboot` | add `read_faults: Vec<ReadFault>` plus `ReadFault` and `fail_reads` (section 3) |
| `mem.rs` | 527, 601, 605 | `impl Medium` | the three bodies return `Ok(..)`, or `Err(Io)` for an armed fault |
| `wipe.rs` | 51–52 | `KeySlots::read` | `-> Result<Self, MediumError>`: `medium.key_slots().map(Self)` |
| `wipe.rs` | 89, 117, 120 | `#[cfg(test)] impl Medium for OneSlot` | new signatures; bodies wrapped in `Ok(..)` |
| `wipe.rs` | 142 | test `key_ring_copy_is_all_zero_after_wipe` | expect on `KeySlots::read(&OneSlot)` |
| `boot.rs` | 83 | `Store::boot` | `global_loads` returns `Result<bool, StoreError>`. On `Err`, return `KeptMedium { error, medium }` |
| `boot.rs` | 285 | `global_loads` | `Result<bool, StoreError>`. `Scan::Unreadable` gives `Err(Medium(Io))` |
| `boot.rs` | 297–301 | `wipe` | `record_ids()?` and `read_record(..)?` (an error stops the wipe) |
| `boot.rs` | 339 ff. | `load_session_record` | `Scan::Unreadable` gives `Loaded::Unavailable`; a `cold_opens` or `unnamed_cold_generation` error gives `Loaded::Unavailable` |
| `boot.rs` | 417–418 | `unnamed_cold_generation` | `-> Result<Option<u64>, MediumError>` |
| `boot.rs` | 424–431 | `cold_opens` | `-> Result<bool, MediumError>` |
| `boot.rs` | 440–447 | `scan` | new `Scan::Unreadable`, returned when `KeySlots::read` fails |
| `boot.rs` | 533–558 | `open_both`, `open_slot` | `open_slot -> Result<Option<SecretBuf>, MediumError>`; new `OpenBoth::Unreadable`, which `scan` maps to `Scan::Unreadable` |
| `boot.rs` | 596–616 | `destroy_unlisted` | `KeySlots::read(..)?`. A failed `record_ids()` destroys nothing (R7-22 ii: "boot step 3 included") |
| `boot.rs` | the R7-21 check | (new, R7-21) | before wiping, read `record_ids()`, `key_slots()` and both slots of every id 1..=128. Any `Err` stops the boot with `Medium(Io)` |
| `commit.rs` | 528, 543 | `load_session` | `.map_err(StoreError::Medium)?` before `.ok_or(StoreError::Lost)?` |
| `commit.rs` | 664 | `locate` | `KeySlots::read(..)` error becomes `StepError { error: Medium(e), wrote: false }` |
| `commit.rs` | 777 | `destroy_slots` | `KeySlots::read(..).map_err(StoreError::Medium)?` |
| `commit.rs` | 808 | `erase_session_material` | `read_record(..).map_err(StoreError::Medium)?` |
| `commit.rs` | 827, 836 | `session_is_listed` | a read error returns `true` (keep the material) |

### 4.2 Store tests (`crates/cairn-store/tests`)

These are the fixer's tests.

- **Implementers.** Use the new signatures. The delegating bodies
  (`self.inner.key_slots()` and the others) stay as they are.
  - `fix_m1_b.rs` `impl Medium for Flaky`: lines 177, 196, 199.
  - `review/m1_review_m1_io.rs` `impl Medium for IoMedium`: lines 23, 43, 46.
- **Callers.** Expect on each call (the lines that name a read):

  | File | Lines |
  |---|---|
  | `fix_m1.rs` | 34, 45, 131–134, 169, 255, 378, 476, 492, 548, 549 |
  | `fix_m1_b.rs` | 32, 84, 357, 424, 451, 481 |
  | `power.rs` | 275, 330, 334, 336 |
  | `power_strong.rs` | 320, 371, 375, 378, 418, 437, 441 |
  | `review/m1_review_m1.rs` | 24, 117, 233, 264, 333, 362, 397 |
  | `review/m1_review_m1_c.rs` | 28, 68, 75 |
  | `review/m1_review_m1_io.rs` | 153 |
  | `ring.rs` | 113, 254, 311 |
  | `store.rs` | 50, 242, 253, 269, 270, 301, 302, 371, 387, 550, 581, 661 |
  | `units_strong.rs` | 50, 77, 137, 154, 167, 170, 191, 196, 208, 304, 318, 357, 367, 623, 624 |

- `stages/03_verify/output/experiments/*.rs` are copies that are not compiled.
  They need no edit.

### 4.3 Protected conformance file `conformance/tests/m1/suite.rs`

It calls the reads but does not implement `Medium`. **The controller makes or
authorises this edit. The oracle author does not.**

- Expect on `key_slots()` at lines 197, 201, 212, 225, 249, 254, 271, 318,
  327, 413, 493, 506, 548, 605. At 413 the call is a line `.key_slots()` in a
  chain.
- Expect on `read_record(..)` at lines 274 (a line `.read_record(2, RecordSlot::A)`
  in a chain), 340, 341, 345, 346.

No other conformance file (`m2.rs`, the vectors and so on) names these methods.

### 4.4 This oracle's own files (the edits come with the switch)

- `conformance/tests/m1_rulings/support.rs`: the edits are confined to this
  file.
  - The three adapters `ring`, `read_slot` and `record_list` gain
    `.expect(..)`.
  - `Probe`'s `impl Medium` takes the new signatures.
  - In `Probe::read_record`, `let mut bytes = self.inner.read_record(..)?;`
    becomes `let Some(mut bytes) = self.inner.read_record(..)? else { return Ok(None) };`,
    and its final `Some(bytes)` becomes `Ok(Some(bytes))`.
- `conformance/tests/m1_rulings_reads.rs`: delete the line `#![cfg(any())]`
  under the comment "FALLIBLE-READS SWITCH".
- `stages/02_build/loop/m1_rulings_reads/checklist.json`: set the four units
  from `blocked` to `pending` and drop `blocked_reason`.

The `m1_rulings_reads` target needs no `[[test]]` entry and no new
dependency, because cargo discovers `tests/*.rs`. It uses `cairn_store::mem::{MemMedium, ReadFault}`.

## 5. Evidence

A scratch patch applied sections 1 to 4.4 to the store and to every file listed
above. It was kept uncommitted and reverted. Results:

- Everything compiled with no warnings: the store, every store test target,
  `conformance --tests` including `m1/suite.rs`, and both oracle targets. The
  edit counts matched the lists above exactly: 19 in `m1/suite.rs` and 71 in
  the store tests.
- **With the trait change only** (sections 1, 3 and 4, with `?` on each read):
  - **`cargo test -p cairn-store`:** the same failures as the unmodified store,
    namely the 12 `review_m1` and `review_m1_c` experiments, which also fail at
    the baseline. Nothing new failed.
  - **`--test m1`:** 23 passed.
  - **`--test m1_rulings`:** the same 20 passed and 10 failed as the unmodified
    store.
  - **`--test m1_rulings_reads`:** 2 passed and 2 failed.
    - `m1_read_error_is_not_s01` failed: a session's read error stopped the
      whole boot through boot step 3.
    - `m1_read_error_blocks_format_recovery` failed: a read error destroyed
      material and formatted the medium.

  So the adoption is mechanical, and the signature change alone does not
  satisfy the units.
- **With the read-error behaviour of section 2 as well:** `m1_rulings_reads`
  gave 4 passed.
  - `fix_m1.rs` `f5_format_wipes_a_medium_whose_global_record_cannot_be_loaded`
    then fails, as it must. It pins the pre-R7-21 behaviour of wiping whenever
    the global record does not load.
