# cairn-store

The state store of specification §8. Session state is stored only as ciphertext
under wrapping keys that move forward on every commit. The previous wrapping key
is destroyed after the new record is written. The aim is that a power loss at
any step leaves one loadable generation and no earlier key. Hot and cold
plaintexts are opaque bytes: this crate does not interpret chains, ratchets or
Braid state.

**State on 2026-11-21: failed review; the fixes are on the branch `fix/m1-store` and are not in this copy.** A separate AI
session reviewed this crate with mutation testing
(`stages/03_verify/output/m1_store_review.md`). One finding is critical: boot
destroys the key slots of a record the global record does not list only if one
of that record's slots still exists, so a deleted session's wrapping key
survived later boots after power losses. There are six important findings,
including that the two power-loss property tests assert less than the plan
specifies. What held: record and slot framing, associated data, the key ratchet,
the commit order and the boot rule match §8, and no wrapping key or generation
was sealed twice in any run. A fix is in progress. The status table in the
repository [README](../../README.md#status) is the current statement.

Everything here is tested on an in-memory medium only. Whether erased flash
really gives up no old key is a hardware property that this crate cannot show.

`no_std` with `alloc`, no `unsafe`. It builds for `riscv32imac-unknown-none-elf`.
Randomness enters only through the `CheckedEntropy` the caller passes. Nothing
here touches a radio.

The on-air formats do not depend on this layout (§8). Section 8 is provisional:
the record frame, commit order, boot rule and erasure rules are what Phase 1
implements; the cost of rewriting a hot record on every frame is a Phase 3
measurement.

The behaviour below includes the fixes for the M1 review
(`stages/03_verify/output/m1_store_review.md`, findings M1-F1 to M1-F14). Where
a finding changed a documented choice, the finding is named.

## What a commit does

For a global or hot record at generation `g`, with `H` the highest valid key
when that is newer than `g` (boot):

1. Derive `wk_(H+1)` and program its slot in a different erase sector from the slot of `wk_H`.
2. If the session's cold record changes, program it under `Expand(wk_(H+1), "cairn/v1/store/cold", 32)` into the cold slot the current hot record does not name.
3. Program the record of generation `H+1` into the record slot that does not hold the loaded generation.
4. Destroy the key slot of `wk_H`.

RAM is updated only after step 4 returns.

An ordinary step is `Expand(wk, "cairn/v1/store/next", 32)`. A reseeding step
mixes 32 fresh bytes with `HKDF-Extract` first. If that draw fails, the step
falls back to the ordinary one. Every global commit reseeds, including the ones
made by boot, create and delete. A hot commit reseeds only when the caller
passes entropy (a completed Braid epoch, later). Boot uses the ordinary step
for a hot record.

**The cold counter (M1-F9).** A cold record's generation starts at 0 and
increases on every cold write. A commit that wrote a cold record and lost power
before its hot record leaves a cold generation no hot record names. Boot reads
the header of the cold slot the loaded hot record does not name, and the next
cold write takes the generation above the highest of the two. The header is not
authenticated; a wrong value can only raise the counter. A counter with no next
value makes a cold change a refusal (`Parse`) that writes nothing.

**Slots are found by content (M1-F8).** The store keeps no slot address between
calls. Before step 1 it reads the ring to find the slot it supersedes; step 4
destroys every slot of that record and generation and reads the ring again
after each destroy. A medium that reclaims a sector moves the live slots in it,
so a remembered address could name another key. The read after the last
destroy also checks that the medium destroyed what it reported. The cost is
three ring reads per commit, each wiped after use; Phase 3 measures it.

## Failures while running

A power loss, an `Io` error, or any error after the first program of a commit
poisons the store: every later mutating call returns that error and writes
nothing, because a retry would seal the same generation again.
`Store::poisoned()` tells the two cases apart (M1-F13):

- `None` after a failed call: the call was refused and nothing of it remains.
- `Some(error)`: the outcome of the failed call is not known from its error.
  The caller reboots, calls `boot`, and takes `table()` and `load_session()` of
  the new store as the truth. A create can fail on the last step of its global
  commit after the record that lists the session is already durable: the
  session then exists after the reboot. For P-15 the caller deletes a session
  it finds there and did not confirm.

## Sessions

Creating a session first destroys any key slot and record slot left under its
two record ids (M1-F3: `wk_0` is fresh, and a slot left by an earlier session
at that index must not become this session's key). It then programs generation
0 of the hot key, the cold record and the hot record, and commits the global
record that lists it. If that global commit fails and no loadable global record
lists the session, the new key and all its record slots are destroyed at once
(P-15). Boot step 3 is the backstop when power fails during the cleanup.

Deleting a session commits the global record without it, then destroys the
session's wrapping keys. The record bytes, which no key opens any more, are
removed on the next boot.

`commit_table` changes the settings and the status of existing rows. It refuses
(`Parse`, nothing written) a table that adds or removes a row, changes a row's
fingerprint, or moves a row into or out of `Lost` (M1-F10). Rows are added only
by `create_session` and removed only by `delete_session`; `Lost` is set only by
boot. A lost row is cleared by deleting it.

## Plaintext encodings

§8 fixes the record frame and not the bytes inside it. These encodings are this
crate's, big-endian, and can be replaced without changing the frame.

Global record, version `0x01`:

```text
version u8
for each of the 64 sessions: status u8, fingerprint 32
settings length u16, settings bytes
```

Status 0 is an empty row and its fingerprint must be 32 zero bytes. 1 pending,
2 paired, 3 halted, 4 lost. The row index is the session index. The hot record
id is `2s+1` and the cold id is `2s+2`; they are not stored again. Settings
longer than 65535 bytes are rejected.

Hot record, version `0x01`, 46 bytes then the caller's hot bytes:

```text
version u8 | cold slot u8 (0 = A, 1 = B) | cold generation u64
| cold key 32 | hot length u32 | hot bytes
```

The cold key lives only inside this encrypted record. The cold record's
plaintext is the caller's bytes unchanged.

A record frame's associated data is the label `cairn/v1/store/record` followed
by the version, record id and generation. The nonce is 12 zero bytes. A slot's
check is the first 8 bytes of SHA-256 over `cairn/v1/store/slot`, the record id,
the generation and the key.

## Boot

Valid key slots are those whose check matches. For the global record and then
each listed session:

1. The highest generation whose record opens under its own valid slot is
   loaded, searching every valid slot. Two valid slots of one generation with
   different keys are two candidates, and the one that opens the record is the
   key (M1-F2; before, any such pair made the record unloadable). A record is
   unloadable when both of its record slots open to different plaintexts under
   one key, when two keys of one generation each open a record, or when the
   highest generation has several keys and the record that opens is older.
2. The loaded state is committed as one past the highest valid key, so a
   generation is never sealed twice. The new slot is outside the sector of the
   highest key, and, when the ring has a third sector, also outside the sector
   of the generation that loaded (M1-F14). Only after that commit are the lower
   slots of the record and its invalid slots destroyed.

Then, for the whole medium:

3. Every key slot whose record id is neither the global record nor the hot
   record of a listed session is destroyed, valid or not, whether or not a
   record slot of that record still exists; then the record slots of unlisted
   records; then every remaining invalid slot (M1-F1: before, an unlisted key
   whose record slots were already gone was never visited). Keys go before
   record slots, so a power loss inside this step leaves at most ciphertext
   without a key.

**A lost session (M1-F4).** A session whose hot record does not open, whose hot
plaintext is not the envelope above, whose cold record does not open, or whose
ratchet has no next generation (a slot at generation `u64::MAX`), is marked
`Lost` in the global record. After that commit every key slot and record slot
of the session is destroyed. A row already `Lost` is never loaded again,
whatever its slots hold, so a power loss during the purge cannot bring back an
older generation. The other sessions continue. §13 S-01 and S-02 say "mark
lost" and do not say what happens to the key material; destroying it is the
conservative reading and needs the owner's ruling.

**A session whose boot commit fails (M1-F11, S-04).** A medium error other than
a power loss during one session's boot commit takes that session out of
service and leaves the others in it. `BootReport::unavailable_sessions` lists
it, `load_session` and `commit_session` return `BootCommit` for it, its row is
not marked lost, and the next boot commits it. A power loss ends the boot. A
failure of the global record's own boot commit fails the boot (`BootCommit`).

The global record failing to load is `StoreError::Lost` (S-01) or `Parse`
(S-02) and nothing is returned.

## Format

`format` writes generation 0 of an empty global record. It refuses (`Parse`,
nothing written) a medium whose global record loads. Any other medium holds
nothing a boot could load: a first boot, a format that lost power, or S-01 or
S-02 of the global record. `format` wipes it first, every key slot and then
every record slot (M1-F5; before, such a medium could neither boot nor be
formatted). An erased medium costs no extra mutation. A power loss inside the
wipe is finished by calling `format` again.

The one-loadable-generation rule holds once `format` has returned. A power loss
while the first global record is not yet durable is S-01: there was never a
generation to load.

`format` and `boot` drop the medium on error, matching the plan's signature.
`format_keeping` and `boot_keeping` return it. Real flash outlives the call;
the in-memory medium is the flash, so power-loss tests need the medium back.

## Secrets in RAM (M1-F7)

Every copy of a wrapping key, a cold key or a record plaintext that the store
makes lives in a type that zeroizes on drop, from the moment it exists:
`SecretBytes` (keys), `KeySlots` (the key ring as `Medium::key_slots` returned
it), `SecretBuf` (plaintexts being sealed or opened) and `OpenedRecord`. None
of them is `Clone`, `Copy` or `Debug`. The boot scan reserves its key list
once and orders it through an index, so no key is copied by a reallocation or
a sort. A plaintext is wiped before the medium is touched.

Two limits. `load_session` returns the hot and cold plaintexts to the caller,
who then owns the duty to wipe them. Under `forbid(unsafe_code)` no test can
read freed memory, so this is shown by unit tests of the containers
(`src/wipe.rs`), by compile-time checks that the public secret-carrying types
are not `Clone` or `Debug` (`tests/secret_hygiene.rs`), and by reading.

## The medium

`Medium` is the whole device: key slots in erase sectors, two record slots per
record id. Its documentation states what the store relies on: no call is
atomic; a live key slot is never erased while it is the only copy; addresses
are not stable across a call that writes or destroys a key slot; a refusal
changes no live data.

`mem::MemMedium` is the in-memory medium for tests. `fail_at` loses power at a
chosen mutation, plain or torn; `reboot` clears the fault and keeps the bytes.
Destroying a key slot programs it to zero. When the ring runs short of erased
locations it reclaims a sector the way §8 case (b) says: each live slot is
copied into an erased location of another sector, and only then is the sector
erased (M1-F8; before, the sector was erased and its live key programmed back
in place, in one step that was not counted). Every copy and every erase is a
counted mutation and a `MemOp`, so a test can lose power on each. Reclaim
starts while one sector's worth of erased locations is left, because a ring
that waits until it is full can end with a live slot in every sector and
nowhere to copy one to. A ring of two sectors of two slots, holding two
records, has no such reserve: after a power loss it can refuse every key write
(`NoErasedLocation`; S-04 at boot). Nothing is lost when it does. Ring size is
a Phase 3 decision.

Its operation log keeps every programmed byte, wrapping keys included, until
the medium is dropped; drop wipes slots, records and the log. `MemOp` is not
`Clone` and its `Debug` prints no programmed byte. `dump` is the flash image
and must not contain a retired wrapping key. A device medium must not keep a
log.

**Feature `test-util` (M1-F12).** `cairn_store::mem` is compiled only with the
feature `test-util`. The feature is on by default, because `cairn-core`'s
tests, the conformance package and the fuzz package use the module and depend
on this crate without naming a feature. A firmware build must depend on this
crate with `default-features = false`. Naming the feature in those three
manifests and turning the default off is an open follow-up.

## Errors

`StoreError` carries no key and no plaintext. `Medium(PowerLoss)` is returned
as itself so a test can reboot. Any other failure of the global record's boot
commit is `BootCommit` (S-04) and the bytes already programmed are left for the
next boot; from `load_session` and `commit_session`, `BootCommit` means that
session's boot commit failed. `Lost` is S-01. `Parse` is S-02, or an argument
that cannot be stored (a lost status on create, settings that do not fit, a
table that changes the set of rows, an exhausted counter). `SessionExists` is a
taken index or a fingerprint already in the table. `NoSuchSession` is an empty
or out-of-range index.

## Tests

| File | What it holds |
|---|---|
| `tests/store.rs`, `tests/power.rs`, `tests/decode_fuzz.rs` | The first tests of the milestone. Protected. |
| `tests/power_strong.rs` | The two property tests as plan Task 9 states them: expected values from the script, recovery to the last or the intended state only, a second power loss at every mutation of the recovery boot, the script continued after recovery, the R10 audit against the table after every operation, torn writes in the seal audit. |
| `tests/units_strong.rs` | Stronger versions of the unit tests the review found vacuous. |
| `tests/fix_m1.rs`, `tests/fix_m1_b.rs`, `tests/ring.rs`, `tests/secret_hygiene.rs` | One or more tests per review finding. |
| `tests/review_m1*.rs`, `tests/review/` | The reviewer's experiments, byte-identical. Each asserts that a defect is present, so an experiment fails once its finding is fixed. |

## Files over 400 lines

`commit.rs`, `boot.rs` and `mem.rs` are longer than the plan's 400-line aim.
The commit, create and delete paths share the RAM bookkeeping, and the boot
scan is one procedure; splitting them would hide the order a reviewer has to
check. The in-memory medium's fault injection and sector reclaim are one
allocator.

## Dependencies

| Dependency | Why |
|---|---|
| `cairn-primitives` =0.0.0 | AES-256-GCM-SIV, HKDF-SHA-256, SHA-256, `SecretBytes` and `CheckedEntropy`, which §8 names and this crate does not reimplement. |
| `zeroize` =1.9.2 | Wipes wrapping keys, cold keys and plaintext copies on drop. The same crate `cairn-primitives` already uses; no other version is in the lock file. |
