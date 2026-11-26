# cairn-store

The state store of specification §8. Session state is stored only as ciphertext
under wrapping keys that move forward on every commit. The previous wrapping key
is destroyed after the new record is written. The aim is that a power loss at
any step leaves one loadable generation and no earlier key. Hot and cold
plaintexts are opaque bytes: this crate does not interpret chains, ratchets or
Braid state.

**State on 2026-11-26.** A first review by a separate AI session failed the
store (`stages/03_verify/output/m1_store_review.md`: one critical finding, a
deleted session's wrapping key could survive later boots after power losses,
and six important ones). The fixes for findings M1-F1 to M1-F14 and the
rulings of part 1 of `stages/00_design/output/revision7_rulings.md` (R7-19 to
R7-23, with the defaults of R7-20 and R7-21 that are built until the owner
decides, and the controller's rulings R7-38 to R7-40) are on `main`. A fresh
review by another AI session, of that code on 2026-11-25, found every first
finding closed except M1-F15 (closed only by documentation) and gave PASS WITH
FIXES: 0 critical, 2 important, 7 minor
(`stages/03_verify/output/u7_store_review.md`). The fixes for its findings
U7-S1 and U7-S3 to U7-S9 and for M1-F15 follow the rulings of 2026-11-26 in
`stages/00_design/output/decisions.md`; they are on a branch and have not been
reviewed. U7-S2 and U7-S6 are documented limits, not fixed. No human has
reviewed the store. The status table in the repository
[README](../../README.md#status) is the current statement.

Everything here is tested on an in-memory medium only. Whether erased flash
really gives up no old key is a hardware property that this crate cannot show.

`no_std` with `alloc`, no `unsafe`. It builds for `riscv32imac-unknown-none-elf`.
Randomness enters only through the `CheckedEntropy` the caller passes. Nothing
here touches a radio.

The on-air formats do not depend on this layout (§8). Section 8 is provisional:
the record frame, commit order, boot rule and erasure rules are what Phase 1
implements; the cost of rewriting a hot record on every frame is a Phase 3
measurement.

Where a review finding or a ruling changed a documented choice, it is named.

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
value makes a cold change a refusal (`Parse`) that writes nothing. When boot
finds the counter with no next value (2^64 - 1: a damaged or written header,
never a counter that really ran out), the session is unavailable and reported
in `BootReport::unavailable_sessions` at every boot, instead of refusing its
cold changes, and with them every Braid epoch, unreported (ruling U7-S4 of
2026-11-26). Nothing of it is written or destroyed; a delete removes it.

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
nothing, because a retry would seal the same generation again (R7-23 b). Every
failed create that has made a call on the medium poisons the store, whatever
step failed and whether or not its cleanup succeeded (R7-40); the cleanup of
R7-39 still runs first. Only a create refused from its arguments, the in-RAM
table or the entropy source, before any call on the medium, leaves the store
usable. `Store::poisoned()` tells the two cases apart (M1-F13):

- `None` after a failed call: the call was refused and nothing of it remains.
- `Some(error)`: the outcome of the failed call is not known from its error.
  The caller reboots, calls `boot`, and takes `table()` and `load_session()` of
  the new store as the truth. A create can fail on the last step of its global
  commit after the record that lists the session is already durable: the
  session then exists after the reboot. For P-15 the caller deletes a session
  it finds there and did not confirm.

At boot, a failed boot commit of one session stops only that session for this
boot (S-04, R7-38); see Boot.

## Sessions

A session is created only at an index the loaded global record does not list.
Creating it first destroys every key slot and record slot left under its two
record ids (R7-19 i, M1-F3: `wk_0` is fresh, and a slot left by an earlier
session at that index must not become this session's key). If any of those
destroys fails, the create fails before anything of the new session is written.
It then programs generation 0 of the hot key, the cold record and the hot
record, and commits the global record that lists it. If a step fails and no
loadable global record lists the session, the new key and all its record slots
are destroyed at once (P-15); this cleanup is destroys only, so it may follow a
failed write (R7-39). The store is then poisoned until reboot, even when the
cleanup succeeded (R7-40). Boot step 3 is the backstop when power fails during
the cleanup.

Deleting a session commits the global record without it, then destroys every
key slot that claims the session's hot id. The record bytes, which no key opens
any more, are removed on the next boot. A session that is lost or unavailable
at this boot is deleted the same way; a delete is the only call that destroys
a lost session's material (R7-20). A replacing pairing removes the old session
through it.

**A replacing pairing (§6.4 "Re-keying in person", R7-34 default).** The
new session takes a free index; the old one stays until the new one is Done
(I) or promoted (R). Two calls serve it, and `create_session` still refuses a
listed fingerprint:

- `create_pending_beside` (R) creates a Pending session beside the one row
  that already lists the peer. The global record may then list one
  fingerprint twice, and only while one of the two rows is Pending; any other
  repeat does not encode (`SessionExists`, nothing written) and does not
  decode (`Parse`, S-02). `supersede(keep, drop, status)` promotes: one global
  commit sets `keep` to `status` and removes `drop`, then destroys `drop`'s
  hot key slots as a delete does.
- `create_replacing(s, old, ..)` (I) creates the new session at `s` and
  removes the row `old` in the same global commit, then destroys `old`'s hot
  key slots. A power loss leaves the old row or the new one, never both and
  never neither.

`commit_table` changes the settings and the status of existing rows. It refuses
(`Parse`, nothing written) a table that adds or removes a row, changes a row's
fingerprint, or moves a row into or out of `Lost` compared with `table()`
(M1-F10). Rows are added only by `create_session` and removed only by
`delete_session`.

**Lost is shown, never stored (R7-20).** `table()` shows `Lost` for each row
whose records did not load at this boot. The store keeps the stored table
apart from that view: every global commit (boot, `commit_table`, create,
delete) writes each row's own status, so `Lost` is never written to the global
record. The next boot determines lost again from what loads.

## Plaintext encodings

§8 fixes the record frame and not the bytes inside it. These encodings are this
crate's, big-endian, and can be replaced without changing the frame.

Global record, version `0x01`:

```text
version u8
for each of the 64 sessions: status u8, fingerprint 32
settings length u16, settings bytes
secret settings length u16, secret settings bytes
```

The secret settings field was added on 2026-11-22 (controller's ruling: the
device identity of §5 lives in the global record's node-wide settings). A
record that ends right after the settings bytes holds none; the store always
writes the field. The layout changed under the same version byte `0x01`, and
the build before it reads every record written since as S-02. No build was
released or deployed before the change, so no compatibility with earlier
builds is owed (ruling U7-S1 b of 2026-11-26). A version policy and a
migration procedure are items of specification v0.4 (U7-S1 c). Secret settings longer than 65535 bytes are rejected. With 64
rows, no plain settings and the node's identity (1 + 32 + 1 + 6655 bytes) the
plaintext is 1 + 64 x 33 + 2 + 2 + 6689 = 8806 bytes, above the "about 2.2 KB"
estimate of §8 and below the hot-record bound of about 12 KB.

Status 0 is an empty row and its fingerprint must be 32 zero bytes. 1 pending,
2 paired, 3 halted, 4 lost. This store never puts 4 into a row. A row that
already holds it (written by an earlier build) keeps it in later global
commits, is shown as `Lost`, and is loaded at boot like any other row. The row
index is the session index. The hot record id is `2s+1` and
the cold id is `2s+2`; they are not stored again. Settings longer than 65535
bytes are rejected.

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

1. Two valid slots of one generation with the same key are one slot (R7-19 ii).
   Two valid slots of one generation with different keys, at any generation,
   make the record lost (R7-19 iii, S-01), whichever of them opens a record.
   The valid generations are then tried from the highest down, and the first
   one under whose key a record slot opens decides (ruling U7-S1 of
   2026-11-26). If a record slot opens under that key with a `version` byte
   other than `0x01`, the record is unavailable (R7-20): loading a lower
   generation, or committing over it, would destroy another build's record.
   Otherwise that generation is loaded. A record of another version under a
   lower key than the one that opens is superseded and does not stop the
   record from loading; an interrupted migration leaves one. Bytes that do not
   open are not a record of another version. A record that opens as `0x01`
   but whose plaintext starts with a version byte this build does not know
   (the table's or the hot envelope's, below) is unavailable too, not S-02. A
   record is lost when both of its record slots open to different plaintexts
   under one key, when nothing opens, when its contents do not parse (S-02),
   and when its highest valid generation is `u64::MAX` (R7-22 iii).
2. The loaded state is committed as one past the highest valid key, so a
   generation is never sealed twice. The new slot is outside the sector of the
   highest key, and, when the ring has a third sector, also outside the sector
   of the generation that loaded (M1-F14, R7-23 c). Only after that commit are
   the lower slots of the record and its invalid slots destroyed. When the
   ring has no room for the new slot (`NoErasedLocation`, which writes
   nothing), the key slots that boot step 3 would destroy are destroyed first
   and the commit is tried once more (ruling U7-S5 of 2026-11-26): a ring
   filled by slots that only step 3 removes would otherwise fail every boot,
   because step 3 runs after the boot commits. Their record slots are left
   for step 3, the ids are reported in `BootReport::destroyed_unlisted`, and
   nothing is destroyed this way in a boot that has seen a read error before
   that boot commit (R7-22 ii). A read error later in the same boot does not
   undo a destroy made earlier: only key slots of records unlisted by a table
   read without error go this way. If there is still no room, the commit
   fails as before (S-04).

Then, for the whole medium:

3. Every key slot whose record id is neither the global record nor the hot
   record of a listed session is destroyed, valid or not, whether or not a
   record slot of that record still exists; then the record slots of unlisted
   records (M1-F1: before, an unlisted key whose record slots were already gone
   was never visited). Keys go before record slots, so a power loss inside this
   step leaves at most ciphertext without a key. Invalid slots that claim the
   hot id of a listed session that did not load are that session's material
   and stay (R7-20).

**A slot that fails its check is read again (decision of 2026-11-26, "Ruling
3 of the store review replaced").** A slot's record id is not authenticated: a
read that returns wrong bytes in it makes a valid slot fail its check and
claim another record, the global record or another listed session included.
Whenever a read of the key ring finds a slot that fails its check, the store
reads the ring once more and takes that slot's bytes from the second read,
before it acts on any of them. This holds for every read of the ring, at boot
and at run time: the destroys of a create at a freed index (R7-19 i), of a
delete and of the P-15 cleanup read twice too (review finding U7F-6), as they
all destroy slots by the record id they claim. A slot that a transient misread altered
is then the valid key it is, and nothing of it is destroyed. A slot that fails
its check again is treated as failing and destroyed as boot steps 2 and 3
destroy any invalid slot: erasure wins over availability, because a slot that
fails only its check may still hold all 32 bytes of a deleted session's key
(R10). A listed session whose only key slot fails twice has no valid key and
is lost (S-01): it is reported in `BootReport::lost_sessions`, so the user is
asked to re-pair. A slot that fails twice and still claims that session's own
hot id is the lost session's material and stays until a delete (R7-20). The
cost: a slot that reads wrong twice in a row loses its session. This replaces
the keep rule of ruling U7-S3, which kept every failing slot while a listed
session had no valid key and so also kept a deleted session's damaged slot
(review U7F-2).

**A lost session (M1-F4, R7-20 default).** A lost session is reported in
`BootReport::lost_sessions` and shown as `Lost` by `table()`; `load_session`
and `commit_session` return `Lost` and write nothing. Its row stays, and
nothing of it is written or destroyed: not its row, not its keys, not its
records. The next boot determines it again, so a session lost because of a bad
read or a software fault loads again once that is gone. Boot loads only the
highest generation that opens; when that generation's cold record or contents
fail, the session is lost and does not come back at an older generation. The material goes only with
`delete_session`. Whether the node should instead destroy it on its own waits
for the owner (R7-20).

**An unavailable session (M1-F11, S-04, R7-20, R7-38).** A medium error other
than a power loss during one session's boot commit, a record of another
`version` (in the frame or inside it), or a cold counter with no next value
(U7-S4), takes that session out of service for this boot and leaves the
others in it. `BootReport::unavailable_sessions` lists it, `load_session` and
`commit_session` return `BootCommit` (S-04) or `Unavailable` (the other
cases) for it, nothing of it is destroyed, and the next boot tries again. A power loss
ends the boot. A failure of the global record's own boot commit fails the boot
(`BootCommit`, or `Medium(Io)` when it wrote nothing because the ring could
not be read or no longer holds the loaded key) and nothing after it runs
(R7-22 i). A ring read error is never one session's: see Read errors.

The global record failing to load is `StoreError::Lost` (S-01, R7-19 iii,
R7-22 iii), `Parse` (S-02), `Unavailable` (another version) or `Medium(Io)`
(a read error, R7-22 ii), and boot writes nothing.

## Format

`format` writes generation 0 of an empty global record. It refuses (`Parse`,
nothing written) a medium whose global record loads. It formats only a medium
that holds no session (R7-21): the global record does not load, no record slot
of the global record opens as another `version`, and every record slot of every
hot and cold record id reads as erased or destroyed. Every read of that check
must succeed: the ring, the listing of record ids, and both slots of the global
record and of every hot and cold record id. A failed read refuses with
`Medium(Io)` and destroys nothing. That is a blank medium or a first format
that a power loss interrupted. `format` then destroys every key
slot and then every record slot, and writes the new global record; afterwards
exactly one key slot is on the medium. An erased medium costs no extra
mutation. A power loss inside the wipe is finished by calling `format` again.

On any other medium `format` refuses with `Unavailable` and changes nothing:
an unloadable global record does not show that the sessions are gone, and
rebuilding the table from the records could bring back a deleted session
(R7-21). Such a node stays unusable and tries again at the next boot. Whether
it should instead erase everything waits for the owner (R7-21).

`format` does not read through the boot's watched medium, and before U7F-6 it
read the key ring once (U7 fix re-review, U7F-7). Since U7F-6 its ring reads
pass through the same read-twice rule as every other, but a single read would
be acceptable here as well. `format` is reached only after boot has reported
the global record lost on two reads, and it wipes only a medium that holds no
session record (R7-21). Its wipe destroys every key slot whatever its check
says, so a misread can change nothing it destroys. The most a misread could
cost is the global record and the settings of a node that has no sessions.

The one-loadable-generation rule holds once `format` has returned. A power loss
while the first global record is not yet durable is S-01: there was never a
generation to load.

`format` and `boot` drop the medium on error, matching the plan's signature.
`format_keeping` and `boot_keeping` return it. Real flash outlives the call;
the in-memory medium is the flash, so power-loss tests need the medium back.

## Read errors (R7-22 ii)

`Medium::key_slots`, `Medium::record_ids` and `Medium::read_record` return
`Result`; a failed read is `Err(MediumError::Io)`
(`stages/02_build/loop/m1_rulings/API.md`). A failed read is never reported as
erased: it is never `Ok(None)`, and no slot or id is left out of a list
because a read failed. A read error is not a lost record (S-01) and not an
invalid slot, and nothing is destroyed because of it.

- In one session's hot or cold record slots at boot: that session is out of service
  for this boot (`BootReport::unavailable_sessions`; `load_session` and
  `commit_session` return `Medium(Io)`), and the other sessions load. The
  session's records are read before its boot commit, so nothing of it is
  written. Boot step 3 destroys nothing in a boot that saw a read error.
- In the key ring or the global record at boot: `boot` returns `Medium(Io)`
  for the whole node. This holds wherever in the boot the ring is read: the
  scans, the boot commits (`locate`, the destroy of the superseded slot) and
  the clean-up of older slots, the global record's or any session's. Boot
  stops at the failed read, so nothing is written or destroyed after it, the
  other sessions are not touched and boot step 3 does not run. Boot watches
  every read of the medium (`Watched` in `boot.rs`), so a ring read error is
  known as such even where a commit step reports it only as `Io`.
- In boot step 3: the ring and the record ids are read before anything is
  destroyed. A failed listing of record ids makes the step destroy nothing; a
  failed read of the ring fails the boot with `Medium(Io)`.
- In `format`: R7-21 needs every read to succeed (see Format).
- After boot, a read error in `load_session`, `commit_session`, `create_session`
  or `delete_session` is returned to the caller; R7-23 (b) applies as for any
  other medium error. The P-15 cleanup counts a session as still listed when
  it cannot read the ring or the global record, so it keeps the material.

## Secrets in RAM (M1-F7)

**Secret settings.** `Store::secret_settings` lends the secret part of the
node-wide settings as `SecretSettings`, which zeroizes on drop and is neither
`Clone`, `Copy` nor `Debug`; `Store::commit_secret_settings` takes a new value
by move and commits it in one global commit. The plain `SessionTable::settings`
stays a `Vec<u8>`: the existing tests, which are protected, assign it a
`Vec<u8>` and clone the table, so the ruling's "the settings field becomes a
secret type" is met by this second field and not by changing the type of the
first (parked for the owner; see the session log of 2026-11-22).

Every copy of a wrapping key, a cold key or a record plaintext that the store
makes lives in a type that zeroizes on drop, from the moment it exists:
`SecretBytes` (keys), `KeySlots` (the key ring as `Medium::key_slots` returned
it), `SecretBuf` (plaintexts being sealed or opened) and `OpenedRecord`. None
of them is `Clone`, `Copy` or `Debug`. The boot scan reserves its key list
once and orders it through an index, so no key is copied by a reallocation or
a sort. A plaintext is wiped before the medium is touched. The plaintext of a
record opened only to see that it is of another version is wiped at once.

Two limits. `load_session` returns the hot and cold plaintexts to the caller,
who then owns the duty to wipe them. Under `forbid(unsafe_code)` no test can
read freed memory, so this is shown by unit tests of the containers
(`src/wipe.rs`), by compile-time checks that the public secret-carrying types
are not `Clone` or `Debug` (`tests/secret_hygiene.rs`), and by reading.

A missing wipe on drop is not observable from safe Rust (U7 review, mutant E8;
ruling 6 of 2026-11-26). The unit tests call `wipe()` directly; a `Drop` that
no longer calls it leaves every test passing, because after the drop no safe
code can reach the bytes. That each of these types keeps a `Drop` that wipes
is a review check, not a test result.

## The medium

`Medium` is the whole device: key slots in erase sectors, two record slots per
record id. Its documentation states what the store relies on: no call is
atomic; a live key slot is never erased while it is the only copy; addresses
are not stable across a call that writes or destroys a key slot; a refusal
changes no live data.

`mem::MemMedium` is the in-memory medium for tests. `fail_at` loses power at a
chosen mutation, plain or torn; `fail_reads` makes chosen reads fail with `Io`
(`ReadFault::Record`, `KeySlot` or `RecordIds`; a `Record` fault also fails the
listing of record ids); `reboot` clears both kinds of fault and keeps the
bytes. A failed read counts no mutation and logs nothing; `dump` reads
everything.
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
feature `test-util`, which is off by default, so a default build, firmware
included, does not contain it. `cairn-core` and the conformance package name
the feature on a dev-dependency, because only their tests use the in-memory
medium; the fuzz package does not use it. This crate's own tests need it:
`cargo test -p cairn-store --features test-util --locked`. Each test target
that uses it names it in `required-features`, so a plain
`cargo test -p cairn-store --locked` compiles and skips them. Under
`cargo test --workspace` the feature is turned on through `cairn-core`'s
dev-dependency, and they run.

## Errors

`StoreError` carries no key and no plaintext. `Medium(PowerLoss)` is returned
as itself so a test can reboot. Any other failure of the global record's boot
commit is `BootCommit` (S-04) and the bytes already programmed are left for the
next boot; from `load_session` and `commit_session`, `BootCommit` means that
session's boot commit failed. `Lost` is S-01, two keys for one generation
(R7-19 iii) or an exhausted generation (R7-22 iii). `Unavailable` is a record
of another `version`, in the frame or inside it (R7-20, U7-S1), or `format`
on a medium that holds sessions or a global record of another version
(R7-21); nothing was destroyed in either case. `Medium(Io)` is also a
failed read (R7-22 ii), after which nothing was destroyed. `Parse` is S-02, or an argument
that cannot be stored (a lost status on create, settings that do not fit, a
table that changes the set of rows, an exhausted counter). `SessionExists` is a
taken index or a fingerprint already in the table. `NoSuchSession` is an empty
or out-of-range index.

## Tests

Run alone with `cargo test -p cairn-store --features test-util --locked`.

| File | What it holds |
|---|---|
| `tests/store.rs`, `tests/power.rs`, `tests/decode_fuzz.rs` | The first tests of the milestone. Protected: no assertion is changed; their reads take `.expect(..)` for the fallible-read API, by the controller's authorisation. Under R7-40 `store.rs` `create_cleans_up_when_the_global_commit_cannot_allocate` passes unchanged, and `fix_m1_b.rs` `f13_a_refused_create_leaves_nothing_and_does_not_poison` became `f13_a_refused_create_leaves_nothing_and_poisons` (U7 review, U7-S9). Changed by the U7 rulings of 2026-11-26, fixtures only: `store.rs` `global_record_that_opens_but_does_not_parse_is_s02` and `hot_record_that_opens_but_does_not_parse_marks_the_session_lost` (the plaintext starts with the version byte, U7-S1), and `boot_commit_without_an_erased_slot_is_s04_and_leaves_bytes_unchanged` (the ring is blocked by a slot boot may not remove, U7-S5). |
| `tests/create_poisons.rs` | R7-40: one create failed at every position in turn (an `Io` error on each medium call, a `NoErasedLocation` refusal on each key write, a clean or torn power loss on each mutation, a ring with no room) poisons the store, every later write or create returns that error and writes nothing, and after a reboot the earlier sessions load and the new one is absent; an argument or entropy refusal poisons nothing. |
| `tests/power_strong.rs` | The two property tests as plan Task 9 states them: expected values from the script, recovery to the last or the intended state only, a second power loss at every mutation of the recovery boot, the script continued after recovery, the R10 audit against the table after every operation, torn writes in the seal audit. |
| `tests/units_strong.rs` | Stronger versions of the unit tests the review found vacuous. |
| `tests/fix_m1.rs`, `tests/fix_m1_b.rs`, `tests/ring.rs`, `tests/secret_hygiene.rs` | One or more tests per review finding. The M1-F2, M1-F4, M1-F5 (wipe) and M1-F11 (exhausted generation) tests and one `units_strong.rs` test were rewritten to the rulings R7-19 iii, R7-20, R7-21 and R7-22 iii; each says what it replaces. |
| `tests/rulings.rs` | Behaviour of the part 1 rulings that the conformance units do not reach. |
| `tests/identity_and_replace.rs` | Secret settings (not `Clone` or `Debug`, kept by every global commit, a power loss at every mutation of their commit, the size with 64 rows) and the replacing-pairing calls with a power loss at every mutation. Written on 2026-11-22 after the code, in the same change. |
| `tests/reads.rs` | Read errors in the cases the conformance units do not isolate: a failed listing in boot step 3, and read errors after boot. |
| `tests/ring_read_boot.rs` | One failed read at every position of a two-session boot: a ring read error, wherever it falls, fails the node with `Medium(Io)` and nothing changes on the medium after it; a record-slot read error takes only that session out of service. The global record's boot commit reports `Medium(Io)`, not `BootCommit`, when it wrote nothing. |
| `tests/u7_review_probes.rs` | The fresh review's probes that still pin today's behaviour (p3 to p5); each removed probe names the `u7_fixes.rs` test that replaces it. |
| `tests/u7_fixes.rs` | Tests of the fresh review's findings that changed the code (U7-S1, U7-S3 under the decision that replaced ruling 3, U7-S4, U7-S5) and of the fix review's U7F-3. The fix tests failed on the code before their fix; three tests are controls that passed before as well and pin behaviour kept (`u7_s1_another_version_at_the_highest_generation_is_unavailable_and_kept`, `u7_s3_a_session_whose_key_is_gone_and_no_slot_is_invalid_is_lost`, and U7-S7's `u7_s7_two_openings_under_one_key_lose_the_session_and_destroy_nothing`, which kills mutant F4); the three `u7f3_*` tests pass on the fixed code and kill the mutants S1h and S5b and cover probe D. |
| `tests/u7_power.rs` | U7-S8: a power loss at every mutation of the P-15 cleanup; a second power loss in the recovery boot of each replacing call and of the secret-settings commit; a record larger than its slot poisons the store and the reboot loads the last generation. The long script's second-fault run on geometries (8, 16) and (3, 4) is in `power_strong.rs` (`u7_long_script_double_fault_*`). |
| `tests/mutated_media.rs` | No panic from boot or format on randomly mutated media (the review's experiment `e7`, carried over). |

The review's experiments assert that each defect is present, so they fail once
it is fixed; they are kept as records in `stages/03_verify/output/experiments/`
and are not built here. The conformance units of the rulings are
`conformance/tests/m1_rulings.rs` and, for read errors,
`conformance/tests/m1_rulings_reads.rs`.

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
