# M1 state store (`crates/cairn-store`, specification §8): independent adversarial review

**Verdict: FAIL**

One critical finding (M1-F1): boot step 3 does not destroy the key slots of a record the global record does not list unless a record slot of that record is still present. A deleted session's wrapping key then survives every later boot (R10, §8 boot step 3, §8 Session deletion, S-03). It was reproduced with power losses only, no tampering. The same defect loses a later session (M1-F2) and roots a new session's key ratchet on the deleted session's key (M1-F3). The two property tests that are the milestone's reason to exist do not detect it, and 7 of 25 security-relevant mutations pass both test suites (14 of 25 pass the conformance suite).

The fixes look small and local to `boot.rs` and the tests. No panic was found on any medium content tried. The key ratchet, the record and slot framing, the commit order and the "which copy wins" rule match §8 as far as the experiments below reach.

Reviewed: branch `claude/phase1-takeover-review` at commit `257d329`, in an isolated worktree. `crates/cairn-store/src/` at `257d329` is byte-identical to commit `dac1e32` (`git diff --stat dac1e32 257d329 -- crates/cairn-store conformance/tests/m1.rs conformance/tests/m1` shows only `tests/decode_fuzz.rs` added). The reviewer wrote none of the code. Nothing in the real tree was changed, committed or pushed. Date: 2026-11-21.

## Commands run and exit statuses

All from the worktree root, on the unmodified tree, with `CARGO_NET_OFFLINE=true` (no network).

| Command | Exit | Result |
|---|---|---|
| `cargo test -p cairn-store --locked` | 0 | `decode_fuzz` 1 passed; `power` 2 passed (26.5 s); `store` 23 passed |
| `cargo test --manifest-path conformance/Cargo.toml --locked --test m1` | 0 | 23 passed |
| `cargo clippy -p cairn-store --all-targets --locked -- -D warnings` | 0 | no warnings |
| `cargo build -p cairn-store --target riscv32imac-unknown-none-elf --locked` | 0 | built |
| `cargo test -p cairn-store --locked --test review_m1 --test review_m1_io --test review_m1_c -- --nocapture --test-threads=1` (reviewer experiments, worktree only) | 0 | 15 passed. Each experiment passes when the suspected defect is present. |
| `python3.11 <scratchpad>/mut/run.py` (25 mutations and one probe; each applied to one source file, both test commands run with `--no-fail-fast`, file restored) | 0 | table below |

`cargo-deny` is not installed and was not run. `make verify` as a whole was not run.

Experiment sources are untracked files in the reviewer's worktree: `crates/cairn-store/tests/review_m1.rs`, `review_m1_io.rs`, `review_m1_c.rs`. The essential reproduction for each finding is restated below so the finding does not depend on those files surviving.

## Findings

### M1-F1 (critical). An unlisted record's key slot is destroyed at boot only if one of its record slots still exists

- **Where:** `crates/cairn-store/src/boot.rs:458-493` (`destroy_unlisted`). Line 467 takes the ids to clean from `medium.record_ids()` only. The loop at 481-489 that walks the key ring destroys only slots whose check does not match. A valid key slot whose `record_id` is not listed and has no record slot is never visited.
- **Violates:** §8 boot step 3 ("Destroy the key slots and record slots of any record_id that the global record does not list"), spec line 680; §8 Session deletion ("destroys every key slot of the session's hot record ... A power loss in between is finished by boot step 3"), line 688; §13 S-03, line 1070; R10.
- **Reproduction (E2, power loss only).** Format, create session 0, five commits. Arm `fail_at(n + 3, false)` and call `delete_session(0)`: the global commit lands (three mutations), the hot key destroy does not. Reboot. Arm `fail_at(start + 5, false)` and boot: the global boot commit is three mutations, `destroy_record(1, A)` and `destroy_record(1, B)` are the fourth and fifth, and power fails on the key destroy. Reboot and boot cleanly twice. Observed:
  `E2 second power loss at boot mutation +5: deleted session's key (gen 5) still in dump after two clean boots; report BootReport { lost_sessions: [], destroyed_unlisted: [] }; record ids [0]`.
  The loop tried boot offsets 0 to 11; offset 5 is the one that leaves the key. The order inside `destroy_unlisted` (records first, lines 472-477, keys after, line 478) creates the window.
- **Reproduction (E1, one power loss).** Format. Arm `fail_at(n + 1, false)` and call `create_session(0, ...)`: the new hot key slot (record 1, generation 0) lands, the cold record does not. Reboot, boot. Observed: `E1 boot1 report: BootReport { lost_sessions: [], destroyed_unlisted: [] }` and `E1 valid key slots for unlisted record 1 after boot: 1`. A second clean boot leaves it too. That key encrypted nothing, so E1 alone leaks nothing; it shows the defect needs only one power loss to leave a permanent unlisted valid slot.
- **Why the shipped tests miss it.** `retired_keys_absent` (`tests/power.rs:273-305`) treats the highest valid slot of each `record_id` found on the medium as "current" and skips it, so a surviving key of a deleted or never-listed session is by construction not checked. The power-loss tests inject one fault per run, never a second one during the recovery boot. Mutation M16 (delete never destroys the session's keys) passes both `power.rs` tests and the whole conformance suite.
- **Probability.** The E2 window is one mutation wide in each of two consecutive power losses. It is deterministic when hit, and a person who can cut power can aim for it.
- **Fix direction.** In boot step 3, walk the key ring and destroy every slot (valid or not) whose `record_id` is not the global id and not the hot id of a listed session, independent of `record_ids()`. Destroy the keys of an unlisted record before its record slots. Add a test for each of E1 and E2, and make the R10 audit treat a key as live only if its record is listed in the loaded table.

### M1-F2 (important). After M1-F1's leftover, a new session at the same index is marked lost on the next boot

- **Where:** `boot.rs:331-339` (`scan` returns `Conflict` for two different valid keys of one generation) with `boot.rs:263-266` (`Conflict` marks the session lost); `commit.rs:334-339` (`create_session` programs generation 0 without clearing stale slots of that record id). Status choice 4 in `docs/status.md`.
- **Violates:** §8 boot step 1 (load the highest generation that opens under its own valid slot), line 678; plan Task 9 property "no session is Lost"; S-03.
- **Reproduction (E1, continued).** After the interrupted create and a clean boot, call `create_session(0, ...)` again (succeeds, `load_session(0)` returns the hot bytes), then reboot before any `commit_session`. Observed: `E1 boot after re-create: BootReport { lost_sessions: [0], destroyed_unlisted: [] }` and `load_session(0) == Err(Lost)`. The new session's record opens under its own valid key; the stale generation-0 key from the earlier attempt makes the scan refuse it.
- **Fix direction.** Fixing M1-F1 removes the stale slot. Independently, `create_session` should refuse or clear any existing key slot of that record id before programming generation 0, and the conflict rule should be reconsidered: §8 asks only that the record open under its own valid slot.

### M1-F3 (important). A new session's wrapping-key ratchet is re-rooted on a deleted session's key

- **Where:** `boot.rs:345-348` (the highest valid slot of the record id is taken as `wk_H` whatever wrote it) and `boot.rs:295` (the boot commit derives `wk_(H+1)` from it by the ordinary step).
- **Violates:** §8 key ratchet (`wk_0` is 32 fresh RNG bytes when the record is created; reseeding bounds what one state copy yields), lines 659-665; R10 in spirit, since a copy of the deleted session's state now derives the new session's wrapping keys.
- **Reproduction (E2b).** Reach the E2 state (deleted session's key of generation 5 still valid in the ring). Create a new session at index 0 with another fingerprint and make two reseeding commits (generations 0 to 2). Reboot. Observed: `E2b new session's wrapping key generation after boot: 6 (stale generation was 5); equals Expand(stale key): true`, and `load_session(0)` returns the new session's state. The new session's two reseeds are discarded: its key after boot is `Expand(wk_5 of the deleted session, "cairn/v1/store/next", 32)`.
- **No key or generation was sealed twice in this run**; the defect is loss of key separation, not AEAD reuse.
- **Fix direction.** As M1-F1. In addition, after choosing G, a slot of a higher generation that does not belong to the same ratchet cannot be told apart, so the only sound defence is that no foreign slot is ever left: clear the record id's slots at create.

### M1-F4 (important). A session marked lost keeps all its key slots, including a lower generation, and its hot record still opens

- **Where:** `boot.rs:263-285` returns `Ok(None)` before the boot commit and before `destroy_below`; `destroy_unlisted` skips it because the row is still listed (status Lost).
- **Violates:** §8 boot step 2 ("destroy every key slot of r with a generation below H+1") and the r2 decision "no older key survives a boot", lines 679 and 682; R10. §13 S-01 and S-02 say "mark lost" and do not say whether to destroy, so the wanted behaviour needs a ruling.
- **Reproduction (E4).** Create a session, commit once, let the next commit lose power on its record write (slots of generations 1 and 2 both valid), then overwrite the cold record slot with garbage (medium corruption, not a power-loss outcome) and boot. Observed: `E4 valid hot key generations before boot [2, 1], after boot [2, 1]` and `E4 hot record gen 1 of the LOST session still opens: "secret-hot-1"`. A second boot leaves both keys again.
- **Fix direction.** Decide and write down what "lost" does to key material. The conservative choice is to destroy every key slot and record slot of a session at the moment it is marked lost; the user is told to re-pair anyway.

### M1-F5 (important). A power loss during `format` leaves a medium that can neither boot nor be formatted

- **Where:** `boot.rs:76-81` (`format_keeping` returns `Parse` if any key slot or record exists); `boot.rs:131-139`.
- **Violates:** nothing in §8 directly (the spec says first boot creates the global record). It makes status choice 7 ("a power loss while the first global record is not yet durable is S-01") unrecoverable through the store's API, and the same holds for any S-01 of the global record: nothing wipes the medium.
- **Reproduction (E3).** `fail_at(0, true)`, `fail_at(1, false)` and `fail_at(1, true)` during `format_keeping`; then reboot, `boot_keeping`, `format_keeping`. Observed for all three: `boot -> Lost, format again -> Parse`.
- **Fix direction.** Give the store a wipe path (destroy every key slot, then every record slot) used by `format` when no global record is loadable, or let `format` accept a medium whose global record has never been durable. On S-01 of the global record, the sessions' keys are also still in the ring; the wipe covers that.

### M1-F6 (important). The two property tests assert much less than plan Task 9 specifies

- **Where and evidence:**
  1. `tests/power.rs:211-212`: the recovered state may match **any** earlier snapshot, not "the state of its last completed commit or the one being committed". Mutation M14 (boot loads the lowest generation that opens) passes `power_loss_at_every_mutation`; it is caught only by two delete tests, by accident of the global record.
  2. `tests/power.rs:56-63`: snapshots are what `load_session` returns, not what the script wrote. Mutation M22 (`commit_session` writes nothing and returns `Ok` for the script's odd steps) passes both suites.
  3. One fault per run; the recovery boot is never interrupted and nothing is committed after it. M1-F1, M1-F2, M1-F3 and M1-F9 all need a second fault or a commit after recovery.
  4. `unique_seals` (`power.rs:235-271`) ignores torn record writes (`complete: true` only), which are still a use of that key and generation.
  5. `retired_keys_absent` cannot see a deleted session's key (see M1-F1). The second half of the R10 test (no superseded record opens under a present key) runs once, on the final state, not after every commit as the plan says.
  6. Conformance `power_loss_at_every_mutation` (`conformance/tests/m1/suite.rs:582-599`) asserts only that boot returns `Ok` with no lost session **or** `Err(Lost)`, at any fault index. It checks no state, no seal uniqueness and no retired key. Mutations M03 (boot commits as G+1 from the loaded key) and M04 pass it.
  7. `refusals_write_nothing` (`tests/store.rs:398-435`) takes `before`, performs a successful create in the middle, and asserts `mutations() > before`. It does not show that any refusal wrote nothing.
- **Violates:** plan Task 9 Step A; CLAUDE.md "no done without executable evidence" for R5 and R10.
- **Fix direction.** Compare against the script's own expected values; accept only the last completed state or the intended one; inject a second fault at every mutation of the recovery boot; continue the script after recovery (commit, create at a freed index, delete, boot); audit torn writes; run both R10 halves after every operation against the loaded table.

### M1-F7 (important, by reading; not measured). Key material and plaintext copies in RAM that are never wiped

No experiment: `forbid(unsafe_code)` prevents reading freed memory from a test. Each item is a plain `Vec` or array that holds a secret and is dropped without `zeroize`.

- `Medium::key_slots()` returns `Vec<(SlotAddr, [u8; 50])>` holding every key in the ring. The store drops it unwiped in `boot.rs:324` (`scan`), `boot.rs:442` (`destroy_below`: this copy contains the superseded keys being destroyed in that same call), `boot.rs:481`, `commit.rs:648-652`, `commit.rs:661`, and `boot.rs:76`.
- `boot.rs:316` (`cold_opens`) decrypts the whole cold record (Braid decapsulation key and ratchet state, §8 line 687) at every boot and drops the plaintext unwiped.
- `boot.rs:267` with `record.rs:247`: `HotParts.hot`, a second copy of the hot plaintext, is dropped unwiped at the end of `load_session_record` for every session at every boot.
- `commit.rs:461-463`: on an id or generation mismatch the opened hot plaintext (which contains the cold key) is dropped before it reaches `SecretBuf`. `commit.rs:467-480`: `parts.hot` is dropped unwiped on each later error path.
- `boot.rs:323,340,345`: `SecretBytes` values pushed into a growing `Vec` and then sorted; reallocation and moves leave unwiped copies.
- **Violates:** R10 as scoped by this review's brief (RAM copies not zeroized); the crate README's claim that `zeroize` "wipes wrapping keys, cold keys and plaintext copies on drop".
- **Not found:** no secret type in the store is `Clone`, `Copy` or prints its bytes in `Debug`, except the test instrument in M1-F12. `SecretBytes` equality is constant-time (`cairn-primitives/src/secret.rs:38-42`); the slot check and plaintext comparisons are constant-time (`keyring.rs:86-95`, `boot.rs:425-434`).
- **Fix direction.** Have `key_slots` return a wiping container or iterate with a callback; wrap every opened plaintext in the existing `SecretBuf` at the point it is produced; give `HotParts` a wiping `Drop`; reserve capacity before pushing keys.

### M1-F8 (minor now, important for Phase 3). The in-memory medium erases a sector that holds a live key and programs the key back, as one uncounted step

- **Where:** `mem.rs:231-273` (`revive_dead_slots`), called from `write_key_slot` at `mem.rs:321-332`.
- **Violates:** §8 "Destroying a key slot" case (b): live slots are copied "into erased locations of another sector and then" the sector is erased, line 684. Erase then reprogram in place loses the live key if power fails between the two. The medium does it without counting a mutation and without a log entry, so `fail_at` can never land inside it and the power-loss tests cannot see the hazard.
- **Reproduction.** E13 on the 2 x 2 ring: `commits (of 12) whose key write reused a destroyed slot in a sector holding a live key: 5`, with every commit still reporting exactly 3 mutations and 3 log entries (E8). Probe P01 (a panic placed in `revive_dead_slots`) fails `reclaim_lets_a_two_sector_ring_keep_committing`, `create_cleans_up_when_the_global_commit_cannot_allocate`, `boot_commit_without_an_erased_slot_is_s04_and_leaves_bytes_unchanged`, `m1_create_order_and_cleanup` and `m1_s13_s_04`, so the path is reached; neither power-loss test fails under the probe, so their media (8 x 16 and 4 x 8) never reach it.
- **Fix direction.** Model reclaim as the spec's case (b), as counted and loggable steps, and include a small ring in the power-loss test. State in the `Medium` trait what atomicity a device medium must provide.

### M1-F9 (minor). A cold record's generation counter is written twice with different contents across a power loss

- **Where:** `commit.rs:231` (`cold_generation + 1` from the RAM value) with the boot path, which does not move the cold counter past a cold record that was written and never named.
- **Violates:** the letter of §8 "a counter that increases by 1 on every write" (line 635) and of the plan's "no (record_id, generation) was ever sealed with two different plaintexts". The two writes use different cold keys (`Expand` of different wrapping keys), so no key is used twice and R5 holds at the AEAD level.
- **Reproduction (E11).** Commit with a cold change, power fails on the hot record write; boot; commit with another cold change. Observed: `(record_id, generation) pairs with more than one distinct complete ciphertext: [((2, 1), 2)]`. The shipped `unique_seals` would flag this, but the power test stops at the recovery boot.
- **Fix direction.** Either state in the README that the cold counter is unique only per cold key, or have boot read the unnamed cold slot's header and continue above it.

### M1-F10 (minor). `commit_table` lets the caller unlist or list a session with no key handling

- **Where:** `commit.rs:147-167`.
- **Violates:** §8 Session deletion (keys destroyed when the session leaves the table) until the next boot; R10 in that interval.
- **Reproduction (E5, E5b).** `commit_table(&SessionTable::empty())` on a store with one session: the session's valid key slot and an opening hot record remain (`valid key slots for the unlisted session after commit_table: 1`). `commit_table` with a row at index 7 and no records succeeds; the next boot reports `lost_sessions: [7]`.
- **Fix direction.** Reject a table whose set of occupied rows differs from the current one (rows change only through create and delete), or perform the key destroy inside `commit_table`.

### M1-F11 (minor). One bad key slot or one failed session commit fails the whole boot

- **Where:** `boot.rs:196` (any session's boot-commit error returns from boot); `commit.rs:504-507` (generation overflow is `Parse`).
- **Violates:** S-04 "Send and accept nothing for **that session**", line 1071. Stricter than the spec, never looser, so it is safe but an availability cost.
- **Reproduction (E6).** Plant one slot with a valid check for record 1 at generation `u64::MAX`: three consecutive boots return `Parse` for the whole node, although session 1 is intact. No panic.
- **Fix direction.** Mark that session lost or unavailable and continue; report it in `BootReport`.

### M1-F12 (minor). Test instrument that carries keys is compiled into the production crate

- **Where:** `lib.rs:20` (`pub mod mem` unconditional); `mem.rs:19-41` (`MemOp` derives `Clone` and `Debug` and holds programmed key slot bytes).
- **Violates:** R10 hygiene (a `Clone`/`Debug` type holding wrapping keys). The plan asks for `pub mod mem`, so this needs the plan owner's view.
- **Fix direction.** Put `mem` behind a `test-util` feature that firmware never enables; drop `Debug` or redact the bytes.

### M1-F13 (minor). `create_session` can report failure for a session that exists after reboot

- **Where:** `commit.rs:392-410` (`fail_create` keeps the material when a loadable global record already lists the session).
- **Relates to:** P-15 ("destroy any part of the new session already written; Fail"), spec line 1067. The choice is defensible (the row is durable), but the caller is told the create failed.
- **Reproduction (E9).** A medium that returns `Io` once on the global commit's key destroy: `create_session -> Err(Medium(Io))`, RAM table row `None`, store poisoned; after reboot `row 0 = Some(Pending)` and `load_session(0)` succeeds.
- **Fix direction.** Document that after any poisoning error the caller must reboot and reconcile against the table, or return a distinct error for "durable but not confirmed".

### M1-F14 (minor). At a boot that loads G below H, the new slot may share the erase sector of slot G

- **Where:** `boot.rs:148-154`, `boot.rs:286-295`: `not_in_sector_of` is the address of slot H only.
- **Relates to:** §8 commit step 1 and "never into the sector that holds the slot they supersede", lines 669 and 684. By the letter the new slot supersedes H, so this is not a violation; slot G is the only loadable generation at that moment.
- **Reproduction (E12).** `hot slots before boot: [(sector 0, index 1) generation 0, (sector 1, index 1) generation 1]; boot wrote the new hot slot at sector 0, index 3`.
- **Fix direction.** With more than two sectors, also avoid the loaded slot's sector.

### M1-F15 (minor). `make verify` does not run the M1 conformance tests

- **Where:** `Makefile:12-28` runs `--test spec_reader` only for the conformance package. `conformance/tests/m1.rs` runs through `make conformance-done`.
- **Fix direction.** Add the M1 tests to the gate, or say in `docs/status.md` which command is the M1 gate.

## The eight implementation choices in `docs/status.md`

| # | Choice | Assessment |
|---|---|---|
| 1 | Global plaintext layout | No conflict with §8. Decoder rejects short input, bad status, non-zero empty rows, length mismatch and duplicate fingerprints (`record.rs:125-164`). |
| 2 | Hot envelope, first cold generation 0 | No conflict. See M1-F9 for the cold counter across power loss. |
| 3 | Refusals (`Parse`, `SessionExists`) | Safe. `Parse` is overloaded for S-02 and for bad arguments. |
| 4 | Two different valid keys for one generation are not loadable | Stricter than §8 boot step 1, and it turns M1-F1's leftover into a lost session (M1-F2). Unsafe in combination. |
| 5 | Global record that opens but does not parse is `Parse`, not committed | Consistent with S-02. Nothing is wiped; see M1-F5. |
| 6 | Power loss is `Medium(PowerLoss)`; `boot` and `format` drop the medium | Safe. |
| 7 | "No session lost" holds only after `format` returned | True as stated, but the medium is then unusable through the API (M1-F5). |
| 8 | Three files over 400 lines | Not a security matter. |

## Mutation table

Each mutation is one edit to `crates/cairn-store/src/`, reverted after the two test commands. "caught" means the command exited 101 with at least one failing test; "missed" means exit 0.

| ID | Mutation | `cargo test -p cairn-store` | conformance `--test m1` |
|---|---|---|---|
| M01 | `commit_session` skips step 4 (old key never destroyed) | caught (5 tests) | caught (`m1_commit_order`) |
| M02 | `advance`: destroy old key before writing the record | caught (4) | caught (4) |
| M02b | `commit_session`: destroy old key before the hot record write | caught (3) | caught (2) |
| M03 | Boot commits as G+1 from the loaded key instead of H+1 from the highest | caught (`power_loss_at_every_mutation`) | **missed** |
| M04 | Boot does not destroy valid lower-generation slots | caught (`power_loss_at_every_mutation`) | **missed** |
| M05 | Boot never destroys invalid slots | caught (1) | caught (2) |
| M06 | P-15 cleanup destroys keys but leaves the four record slots | **missed** | **missed** |
| M06b | P-15 cleanup skipped entirely | caught (1) | **missed** |
| M07 | Hot record written into the slot holding the loaded generation | caught (`power_loss_at_every_mutation` only) | caught (`power_loss_at_every_mutation` only) |
| M08 | Cold record written into the cold slot the loaded hot record names | caught (3) | caught (1) |
| M09 | New key slot may share the superseded slot's sector | caught (1) | caught (1) |
| M10 | Delete destroys the session keys before the global commit | caught (3) | caught (3) |
| M11 | Boot step 3 destroys unlisted record slots but not their key slots | caught (1) | **missed** |
| M12 | Boot commit of the global record is not reseeded | **missed** | **missed** |
| M13 | Cold generation counter not incremented | caught (`power_loss_at_every_mutation`) | **missed** |
| M14 | Boot loads the lowest generation that opens | caught only by `boot_destroys_records_a_failed_delete_left_behind`; `power_loss_at_every_mutation` passes | caught only by `m1_boot_destroys_unlisted_records`; `m1_boot_loads_highest_loadable` passes |
| M15 | Slot check value not verified | caught (4) | caught (3); `m1_torn_slot_is_invalid` passes |
| M16 | `delete_session` never destroys the session's key slots | caught (1: `create_and_delete_follow_the_specified_order`); both `power.rs` tests pass | **missed** |
| M17 | Boot does not check that the cold record opens | **missed** | **missed** |
| M18 | Record AAD omits the generation | caught (1) | caught (1) |
| M19 | Poison never blocks a later commit | **missed** | **missed** |
| M20 | `advance` reuses generation g (no +1) | caught (3) | caught (2) |
| M22 | `commit_session` writes nothing and returns `Ok` for the power script's odd steps | **missed** | **missed** |
| M23 | Boot step 3 destroys unlisted key slots but leaves the record slots | **missed** | **missed** |
| M24 | `load_session` does not check the cold record's id and generation | **missed** | **missed** |
| M25 | Boot never marks the table row Lost | caught (1) | **missed** |
| P01 | Probe: panic in `MemMedium::revive_dead_slots` | reached by 3 tests | reached by 2 tests |

Missed by both suites: M06, M12, M17, M19, M22, M23, M24 (7 of 25). Missed by the conformance suite: those and M03, M04, M06b, M11, M13, M16, M25 (14 of 25). M21 was not used as an identifier. M22 is keyed on the test script's own data, so it shows a weakness of the oracle and is not a realistic bug.

## Coverage against plan Task 9's units

| Unit | State |
|---|---|
| `m1-record-codec` | Covered (M18 caught). |
| `m1-slot-codec-and-check` | Covered. |
| `m1-torn-slot-is-invalid` | The test passes with the check disabled (M15); it shows only that the old state loads. |
| `m1-ratchet-ordinary`, `m1-ratchet-reseed`, `m1-reseed-falls-back-when-entropy-fails` | Covered for `commit_session`. |
| `m1-cold-key` | Conformance checks the key at creation only; the crate test also checks a commit. |
| `m1-commit-order` | Covered (M01, M02b caught). |
| `m1-new-slot-in-other-sector` | Covered for a commit (M09). Boot with G below H: M1-F14. |
| `m1-loaded-record-never-overwritten` | **Vacuous.** With M07 the test passes: slot B is absent before and after, so `same_a ^ same_b` holds when the loaded slot A is overwritten. Only the power-loss test catches M07. |
| `m1-boot-loads-highest-loadable` | Tests only "the higher slot has no record". With two generations that both open, loading the lower one passes this test (M14). |
| `m1-boot-commits-before-anything-else` | Covered for the global record's order. |
| `m1-boot-destroys-lower-and-invalid-slots` | Invalid part covered. The lower-slot part is not exercised by this test (M04 passes conformance). |
| `m1-boot-destroys-unlisted-records` | Asserts `destroyed_unlisted` contains 1 or 2. Key slots unchecked in conformance (M11), record slots unchecked anywhere (M23). Unlisted key slot without a record: M1-F1, no test. |
| `m1-create-order-and-cleanup` (P-15) | Order covered. Cleanup tested for one cause (`NoErasedLocation` on the global key write); record cleanup untested (M06); conformance does not test cleanup (M06b). |
| `m1-delete-order` | Conformance passes when the key destroy is removed (M16): the last operation of the global commit is also a key destroy. |
| `m1-global-commit-always-reseeds` | `commit_table` only. Boot, create and delete global commits unchecked (M12). |
| S-01 | Covered for an empty medium and for a missing hot record. |
| S-02 | Global record in both suites; hot record in the crate tests only. |
| S-03 | Invalid slot with record id 0 only. Unlisted valid key slot: none (M1-F1). |
| S-04 | One cause (`NoErasedLocation`). No `Io` case; "for that session" not tested (M1-F11). |
| `power_loss_at_every_mutation` | Exists; weaknesses in M1-F6. |
| `destroyed_keys_are_not_in_the_dump` | Exists; weaknesses in M1-F1 and M1-F6. |
| Not in the unit list and untested | Poisoning after a non-power error (M19); the cold check at boot (M17); `load_session`'s cold checks (M24); generation overflow; session index 63 and 64 sessions; a full key ring with many sessions. |

## What §8 behaviour was checked and held

- Record frame, AAD, zero nonce, slot frame and check: `record.rs:53-96`, `keyring.rs:39-84`, against spec lines 631-652; M18 and M15 are caught.
- Ratchet: ordinary, reseed and fallback as spec lines 659-662 (`keyring.rs:126-160`). The labels in the source equal the registry entries at spec §3 (`cairn/v1/store/record`, `/next`, `/slot`, `/cold`); the conformance tests read them from the spec.
- Commit order key, cold, record, destroy (`commit.rs:212-283`, `496-533`); cold record into the slot the loaded hot record does not name; record into the slot not holding the loaded generation; RAM updated after step 4.
- Boot: highest valid slot H, highest opening G, commit as H+1 from `wk_H`, lower and invalid slots destroyed after the commit (`boot.rs:322-365`, `436-456`), for listed sessions that load.
- R5 at the AEAD level: in the shipped power-loss run, in E10 (Io on the hot record write, then boot) and in E2b, no wrapping key and no (hot or global record, generation) was sealed twice. The only repeat found is the cold counter of M1-F9, under different keys.
- R9: 3,000 structured mutations of a live medium (random and truncated records, records that open under a real key with arbitrary plaintext of boundary lengths, random and valid planted slots including generation `u64::MAX` and ids up to 65535, destroyed slots and records), each followed by boot and `load_session` for all 256 index values: no panic. Outcomes: `{"err Lost": 515, "err Parse": 245, "ok lost=0": 1007, "ok lost=1": 1053, "ok lost=2": 180}` (E7). No `unwrap`, `expect`, unchecked arithmetic or unguarded index on medium-controlled data was found by reading; `load_session` returns nothing on error.

## What was not checked

- `cargo deny` (not installed) and the full `make verify`.
- Anything on a device: flash behaviour, whether zero-programming destroys a key, wear, timing. §8 is provisional until Phase 3.
- Freed-memory contents: M1-F7 is from reading the code, not from a measurement.
- Side channels and the internals of `cairn-primitives` and its AES-256-GCM-SIV and HKDF dependencies.
- How `cairn-core` uses the store (persist before transmit and before deliver, M-08, M-09), and the `fuzz/` directory.
- The other files in the diff outside the store: `.github/workflows/verify.yml`, `README.md`, `stages/02_build/loop/m1/checklist.json` (read only to compare its unit list with the plan; every unit is marked done with `iterations: 0`).
- Miri, and whether the frozen specification's hash matches `protected.sha256`.
- Whole-image rollback: a stated residual risk (threat model item 7), not re-examined.
- Power loss at every mutation of the recovery boot, exhaustively. Only the specific double faults of E2 (offsets 0 to 11 of one boot) and the shipped R7 case were run.
