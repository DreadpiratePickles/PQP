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

## What a commit does

For a global or hot record at generation `g`, with `H` the highest valid key
when that is newer than `g` (boot):

1. Derive `wk_(H+1)` and program its slot in a different erase sector from the slot of `wk_H`.
2. If the session's cold record changes, program it under `Expand(wk_(H+1), "cairn/v1/store/cold", 32)` into the cold slot the current hot record does not name. Its generation counter starts at 0 and increases by 1 on every cold write.
3. Program the record of generation `H+1` into the record slot that does not hold the loaded generation.
4. Destroy the key slot of `wk_H`.

RAM is updated only after step 4 returns. A medium error poisons the store: the
caller reboots instead of retrying, which would seal the same generation again.

An ordinary step is `Expand(wk, "cairn/v1/store/next", 32)`. A reseeding step
mixes 32 fresh bytes with `HKDF-Extract` first. If that draw fails, the step
falls back to the ordinary one. Every global commit reseeds. A hot commit
reseeds only when the caller passes entropy (a completed Braid epoch, later).
Boot reseeds the global record and uses the ordinary step for a hot record.

Creating a session programs generation 0 of the hot key, the cold record and the
hot record, then commits the global record that lists it. If that global commit
fails and no loadable global record lists the session, the new key and both
record slots are destroyed (P-15). Boot step 3 is the backstop when power fails
during the cleanup. Deleting a session commits the global record without it,
then destroys the session's wrapping keys. The record bytes are removed on the
next boot.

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

Valid key slots are those whose check matches. The highest generation that
opens is loaded, searching every valid slot, then committed as one past the
highest valid key so a generation is never sealed twice. Only after that commit
are older and invalid slots destroyed. A session whose hot record does not open,
whose hot plaintext is not the envelope above, or whose cold record does not
open, is marked lost and the others continue. Two different keys for one
generation, or two record slots of one generation that open to different
plaintexts, are treated as not loadable. The global record failing that way is
`StoreError::Lost` (S-01) or `Parse` (S-02) and nothing is returned.

`format` and `boot` drop the medium on error, matching the plan's signature.
`format_keeping` and `boot_keeping` return it. Real flash outlives the call;
the in-memory medium is the flash, so power-loss tests need the medium back.
`MemMedium::reboot` clears a fault and keeps the bytes. Its operation log is a
test instrument and retains programmed bytes, including wrapping keys, until
the medium is dropped; drop wipes slots, records and the log. A device medium
must not keep a log. `dump` is the flash image and must not contain a retired
wrapping key. Reclaiming a sector copies its live slots aside and wipes that
copy after they are programmed back at the same addresses.

The one-loadable-generation rule holds once `format` has returned. A power loss
while the first global record is not yet durable is S-01: there was never a
generation to load.

## Errors

`StoreError` carries no key and no plaintext. `Medium(PowerLoss)` is returned
as itself so a test can reboot. Any other failure of the boot commit is
`BootCommit` (S-04) and the bytes already programmed are left for the next boot.
`Lost` is S-01. `Parse` is S-02, or an argument that cannot be stored (a lost
status on create, settings that do not fit). `SessionExists` is a taken index
or a fingerprint already in the table. `NoSuchSession` is an empty or out-of-range
index.

## Files over 400 lines

`commit.rs`, `boot.rs` and `mem.rs` are longer than the plan's 400-line aim.
The commit, create and delete paths share the RAM bookkeeping, and the boot
scan is one procedure; splitting them would hide the order a reviewer has to
check. The in-memory medium's fault injection, sector reclaim and the
erase-and-restore of a sector that still holds a live key are one allocator.

## Dependencies

| Dependency | Why |
|---|---|
| `cairn-primitives` =0.0.0 | AES-256-GCM-SIV, HKDF-SHA-256, SHA-256, `SecretBytes` and `CheckedEntropy`, which §8 names and this crate does not reimplement. |
| `zeroize` =1.9.2 | Wipes wrapping keys, cold keys and plaintext copies on drop. The same crate `cairn-primitives` already uses; no other version is in the lock file. |
