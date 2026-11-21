# Oracle review: M1 rulings units (R7-19 to R7-23)

Reviewer: independent oracle reviewer (wrote neither the tests nor the store).
Reviewed at `origin/oracle/m1-rulings-2`, commit `e649889`.
Files under review: `conformance/tests/m1_rulings.rs`, `conformance/tests/m1_rulings/{support,r7_19,r7_20,r7_21,r7_22,r7_23,needs_api}.rs`, `stages/02_build/loop/m1_rulings/checklist.json`.
Authority read in full first: `docs/spec/cairn-wire-v0.3.md` §8 (lines 615 to 692) and the S rows of §13; `stages/00_design/output/revision7_rulings.md` Part 1, its unit list, "Owner decisions pending" and "Interaction notes"; `stages/03_verify/output/revision7_rulings_rereview.md` §2 to §4.

## Verdict: PASS WITH FIXES

The oracle is careful. Expected values are computed independently of the store: slot images, check values, record frames and the key ratchet are all rebuilt in `support.rs` from the specification reader. Power-loss loops are bounded by a clean run's mutation count and assert that the fault was hit. No test asks the store what it did and then compares the store with itself. Of 19 mutations I wrote, 13 were caught. One more was correctly not caught (M10a, which R7-23 (a) allows). Five were missed, and two further probes showed defects that the oracle passes.

I found no wrong test, and none that forces behaviour the rulings forbid. Ten units under-constrain. One over-constrains a little. The three compiled-out units cannot be switched on the way their file says. The checklist marks them `pending`, so the loop could pick them up and never finish them. The largest gap is R7-20's "nothing is written to the session's row because of it". A store that keeps "lost" in its RAM table and writes it at the next global commit passes `m1_lost_is_determined_again_at_every_boot`. I demonstrated this with a working store variant.

## Run

`cargo test --manifest-path conformance/Cargo.toml --locked --test m1_rulings --no-fail-fast`: **14 passed, 7 failed, 3 ignored**, as the author reports. The 7 that fail on the present store:

- `m1_conflicting_keys_same_generation_is_s01`
- `m1_lost_is_determined_again_at_every_boot`
- `m1_lost_material_destroyed_only_by_delete_or_replace`
- `m1_unknown_record_version_is_unavailable`
- `m1_global_s01_with_session_keys_destroys_nothing`
- `m1_unreadable_noise_does_not_wipe`
- `m1_generation_limit_is_s01`

Each fails for a reason that the ruling names. The store writes `Lost` into the table, destroys a lost session's material at boot, wipes the medium through `format` when the global record does not load, and loads past a second key at H.

`python3.11 scripts/conformance_done.py --list m1_rulings` prints `pass 14, not-implemented 0, fail 7, missing 3` and exits 1. The three `missing` units are the `#[ignore]`d ones (see C1).

To mutate the units that fail today, I built a scratch baseline "B" of the present store with four one-line changes:

- boot no longer skips a row already marked lost;
- boot sets `changed` to false, so it no longer commits "lost";
- boot does not erase a lost session's material;
- `format` refuses when any record slot other than the global record's is programmed.

On B, 18 units pass and 2 fail (`conflicting_keys`, `unknown_record_version`). B was used only as a base for mutations and was reverted.

## Unit table

| # | Unit | Verdict | One-line reason |
|---|---|---|---|
| 1 | `m1_create_only_at_unlisted_index` | correct | Covers every listed status (Pending, Paired, Halted, lost) with a fresh and with the row's own fingerprint, and checks that nothing reaches the medium; M7 caught |
| 2 | `m1_create_destroys_stale_slots_first` | under-constrains | Only the first destroy of the clearing is failed, so a create that ignores a failed record-slot destroy passes (M1 missed); cold slot B is never planted |
| 3 | `m1_new_session_ratchet_rooted_on_fresh_key` | over-constrains (minor) | Correct property, M19 caught; but it requires wk_0 and each reseed IKM to arrive in exactly one 32-byte `fill` call |
| 4 | `m1_identical_duplicate_slot_is_one` | correct | Planted and reclaim-made duplicates of H, the fixture is guaranteed (`duplicates_seen > 0`), and the dump has no copy of the superseded key; M4 caught |
| 5 | `m1_conflicting_keys_same_generation_is_s01` | under-constrains | Conflicts only at the highest generation H; R7-19 (iii) applies to any generation, and a conflict below H is never planted |
| 6 | `m1_lost_session_is_inert` | correct | S-01 and S-02 sessions refuse load and every commit shape without writing; "no tags" is cairn-core's (R7-26) and is stated as such; M20 caught |
| 7 | `m1_lost_row_stays_listed` | correct | Row, fingerprint and refusal at its index hold across two boots; M7 caught |
| 8 | `m1_lost_is_determined_again_at_every_boot` | under-constrains | No global commit happens while the session is lost, so a store that writes "lost" at the next global commit passes (baseline B passes; my probe fails it) |
| 9 | `m1_lost_material_destroyed_only_by_delete_or_replace` | under-constrains | Delete is pinned well, including a power loss at every mutation (M3 caught); "only" is not tested against other operations, and the "replace" half is absent |
| 10 | `m1_unknown_record_version_is_unavailable` | under-constrains (minor) | Hot and global records only; a cold record of an unknown version is not covered |
| 11 | `m1_interrupted_format_recovers` | under-constrains | After recovery it checks valid slots and complete-write keys only; a torn or invalid key slot left by the wipe passes (M2 missed) |
| 12 | `m1_global_s01_with_session_keys_destroys_nothing` | correct | Four routes to no loadable global record, two start-ups each, byte-exact and mutation-count-exact snapshots, then honest reads load everything |
| 13 | `m1_unreadable_noise_does_not_wipe` | correct | Noise in every key and record slot, then one noise slot in the first and last session's hot and cold ids, slots A and B; M16 caught |
| 14 | `m1_s04_is_per_session` | correct | Refusal of session 1's boot-commit key write: that session only, nothing written, the others commit, pairing works, the retry loads; M8 caught |
| 15 | `m1_global_boot_commit_failure_stops_node` | under-constrains (and minor over) | Boot step 2's destroy of lower and invalid global slots has nothing to do in the fixture (M9 missed); nothing is checked after the failing call (M9b missed); the leading-prefix count assumes the global commit comes first |
| 16 | `m1_read_error_is_not_s01` (ignored) | under-constrains | Every fixture has session records, so treating a global read error as "erased" is never seen; `record_ids` is not made fallible |
| 17 | `m1_key_ring_read_error_stops_node_destroys_nothing` (ignored) | under-constrains | Calls `boot_keeping`, not `start_up`, so the format path under a ring read error is not exercised; its "lower slot" target does not exist in the fixture |
| 18 | `m1_unreadable_slot_is_not_invalid` (ignored) | correct | Under the proposed whole-ring `Result` it is close to unit 17 but still catches a medium that omits the unreadable slot |
| 19 | `m1_generation_limit_is_s01` | correct | Session and global record at the last generation; lost, nothing destroyed, two boots; M15 caught |
| 20 | `m1_cold_counter_unique_per_cold_key` | correct | Asserts "larger than the named cold record", not "+1" (M10a correctly passes, M10b caught); per-key distinctness is by plaintext, see note |
| 21 | `m1_failed_commit_stops_store_until_boot` | under-constrains (minor) | Every later operation is refused and the post-boot state is exact; but mutating calls made by the failing operation itself after its failure are not checked, and the reappearing session's status is not checked to be Pending |
| 22 | `m1_no_second_write_under_one_generation_key` | correct | Io at every call with the caller's retry, a power loss at every mutation, then a second loss at every boot mutation; M11 caught |
| 23 | `m1_boot_slot_prefers_third_sector` | correct | 3- and 4-sector rings, hot and global, fixture asserted non-empty; M12 and M13 caught |
| 24 | `m1_boot_commit_succeeds_on_two_sector_ring_after_interrupted_commit` | correct | Boot succeeds and line 669 holds after every fault point and after a second loss inside the boot; M13 caught; the global case does not check settings (note) |

## Units not marked correct

### 2. `m1_create_destroys_stale_slots_first` (under-constrains)

Ruling R7-19 (i): "creation destroys every key slot, valid or not, whose `record_id` is that session's hot id, and every record slot of its hot and cold ids. If a destroy fails, creation fails (P-15 during pairing) and nothing of the new session is written."

What the test asserts: `a_failed_destroy_fails_the_create` (`r7_19.rs` 315 to 360) injects `Io` only at the first mutating call of the create (`io_at(calls, after_write)`). With keys cleared before records, that call is always a key-slot destroy. M1 (`.map_err(StoreError::Medium)?` turned into `.ok()` on the record-slot destroys of `erase_session_material`) ignores a failed record-slot destroy, writes generation 0 over stale records, and passes. Also, `plant` fills hot A, hot B and cold A but not cold B. A clearing that skips cold B would pass.

Recommended change:

- In `a_failed_destroy_fails_the_create`, compute the clearing calls from a clean run on the planted fixture: every `Call::DestroyKey(_)` or `Call::DestroyRecord(_)` before the first `Call::WriteKey(hot(0))`, `Call::WriteRecord(hot(0))` or `Call::WriteRecord(cold(0))`.
- Loop `nth` over each of them for `after_write` in `[false, true]`, keeping the same assertions.
- Assert in the loop that the fixture has at least one `DestroyRecord`, so the loop cannot be vacuous for records.
- In `plant`, add `(cold(0), RecordSlot::B, noise(5, 90))`.

### 3. `m1_new_session_ratchet_rooted_on_fresh_key` (over-constrains, minor)

Specification line 659: "wk_0 = 32 bytes from the node RNG, drawn when the record is created". Line 661: reseeding takes "32 fresh RNG bytes".

The test asserts `create_log.borrow().iter().any(|draw| draw[..] == wk0[..])` (`r7_19.rs` 412 to 415) and `only_32_byte_draw` (`draws.len() == 1` among draws of key width). Both hold only if each 32-byte value is drawn in exactly one `fill` call. An implementation that draws 2 x 16 bytes, or that draws other key-width values during the same commit, fails while doing what the specification says.

Recommended change: compare against the draws made during that call joined together. For wk_0, require that wk0 appears as a 32-byte window of the concatenation of `create_log` entries. For a reseed, require that exactly one key-width window of the concatenated draws of that commit gives `next_reseeded(&expected, window)` equal to the slot's key. The property, that wk_0 comes from the RNG at creation and the ratchet follows it, stays pinned.

### 5. `m1_conflicting_keys_same_generation_is_s01` (under-constrains)

Ruling R7-19 (iii): "Two valid slots of one record and generation with different `wrap_key` values are a corrupted key ring: the record is lost (S-01)". No generation is singled out.

The test plants the second key only at `top.generation` (`r7_19.rs` 627 to 630 and 668 to 670). The present `scan` stops at the highest generation that opens. Read alone, it would ignore a conflict at a lower generation and load H. A store fixed only for the H case would pass.

Recommended change: add a third sub-case. Make session 0 stop after step 1 of a commit (so G and H = G + 1 are both valid and G's record opens), then plant `slot_image(hot(0), G, &other)`. Assert:

- `lost_sessions` contains 0;
- `load_session(0) == Err(StoreError::Lost)`;
- the material is unchanged;
- after the planted slot is destroyed and the medium rebooted, session 0 loads its last completed state.

Add the same for `GLOBAL`, through `start_up`: it must return `Failed` with the snapshot unchanged.

### 8. `m1_lost_is_determined_again_at_every_boot` (under-constrains)

R7-20 default: "Lost is determined again at every boot from what loads; nothing is written to the session's row or records because of it". The re-review adds that writing it "decides the owner's first question".

What the test asserts (`r7_20.rs` 145 to 182): two corrupted boots, then a clean boot that loads the session. No global commit happens while the session is lost.

Evidence: baseline B keeps `Lost` in the RAM table and writes it at the next global commit, and it passes this unit. My scratch probe repeats the unit with one `create_session(2, ...)` during the corrupted boot. It fails on B at the final load with `Err(Lost)`.

Recommended change, inside each corrupted round:

- after `assert_eq!(store.load_session(0), Err(StoreError::Lost))`, make one global commit through each path: `create_session` at a free index in round 0, and `commit_table` with changed settings in round 1;
- at the final clean boot, also assert `store.table().entries[0] == Some((fp(0), SessionStatus::Paired))`, the status stored before the damage.

### 9. `m1_lost_material_destroyed_only_by_delete_or_replace` (under-constrains)

R7-20 default: "nothing of it is destroyed until DELETE_SESSION (line 688) or a replacing pairing, which destroy everything".

What is pinned well: material is kept across two boots, delete destroys the keys at once and the records by boot step 3, and a power loss is injected at every mutation of the delete, both torn and whole (M3 caught).

Two gaps:

- **"Only" is checked against boots alone.** A store that cleans a lost session's material during `create_session` at another index, `commit_table`, or a commit of another session passes. Add to the "kept" phase: `commit_session` for session 1, `commit_table` with changed settings, and `create_session(2, ...)`. Call `assert_kept` after each and after a further boot.
- **The "replace" half is not written.** At store level a replacing pairing creates the new session at a free index with the same peer fingerprint (line 436 keeps the old one), then deletes the old one. `create_session` refuses a fingerprint already in the table (`StoreError::SessionExists`, `crates/cairn-store/src/commit.rs` 369 to 377), so the present API cannot express a replacement. `m1_lost_row_stays_listed` notes this. Record it as a missing unit, `m1-lost-material-destroyed-by-replace`, blocked on that API question, and do not leave the unit name claiming it.

### 10. `m1_unknown_record_version_is_unavailable` (under-constrains, minor)

R7-20 default: "a record whose `version` byte is not one this build knows is 'unavailable, nothing destroyed', not S-02". This covers any record.

The test replaces the hot record and the global record only. Add `cold_record_of_a_later_version`: in `two_sessions`, replace the cold record that the hot record names with `frame_seal(later, cold(0), named_generation, &cold_key, ...)`, then apply the same assertions as the hot case. Also assert `report.unavailable_sessions.contains(&0)` in the hot and cold cases if the owner wants it shown. That field's doc says S-04 only today, so leave it optional.

### 11. `m1_interrupted_format_recovers` (under-constrains)

R7-21 (ruled now): "every key slot and record slot is destroyed and a new global record is created as at first boot."

`assert_fresh` (`r7_21.rs` 40 to 67) checks:

- `valid_slots(...).len() == 1`;
- `record_ids() == [GLOBAL]`;
- no key from a *complete* key-slot write (`keys_in_log` filters `complete: true` and `parse_slot`) is in the dump.

A torn key slot, the "fault at 0, torn" case, is invalid and its partial key is never checked. M2 (the format wipe destroys only slots with a valid check) leaves the torn global slot on the medium after recovery and passes.

Recommended change: in `assert_fresh`, add

```rust
let present: Vec<_> = store.medium().key_slots().into_iter().filter(|(_, b)| is_present(b)).collect();
assert_eq!(present.len(), 1, "{what}: a key slot other than the new global one survived");
```

Also check every incomplete `WriteKeySlot` in the log: its key bytes (the programmed part, sliced by `slot_fields()` widths) must not be found in the dump.

### 15. `m1_global_boot_commit_failure_stops_node` (under-constrains, minor over-constraint)

Rulings: R7-22 (i), "If the boot commit of the global record fails, the node sends and accepts nothing for any session, pairs and deletes nothing, shows the error and retries at the next boot". R7-23 (b), "once any write of a commit has begun, a failure of that commit means the store performs no further operation until the next boot". Boot step 2 (line 679) is the commit plus "only after that commit completes destroy every key slot of r with a generation below H+1, and every invalid slot".

Gaps:

- **Boot step 2's destroy has nothing to do.** The fixture (`three_sessions`) has exactly one valid global slot, so the step 2 destroy of lower and invalid global slots performs no call. M9 (that destroy's failure ignored) passes.
- **Nothing is checked after the failing call.** In the `Err` branch nothing is checked at all. In the `Ok` branch the snapshot is taken after boot returns. M9b (boot step 3 runs after the global commit failed) passes. The fixture has no unlisted material to show it, and session boot commits after the failure would be equally invisible.
- **Minor over-constraint.** `global_calls` is the *leading* run of global calls in a clean boot's log, and `assert!(global_calls >= 3)` fails a boot that commits the sessions before the global record. Line 679 does not fix that order.

Recommended change:

- Fixture: build `three_sessions`, then stop one `commit_table` after its step 1 (fail at its second mutation), and plant `slot_image(hot(9), 1, &k)` (unlisted) plus one invalid slot claiming `GLOBAL`.
- Take the indices of all calls touching `GLOBAL` in a clean boot of that fixture, wherever they fall, and inject `Io` at each for `after_write` in `[false, true]`.
- After each failure, assert `probe.log().len() as u64 == nth + 1`: no mutating call after the failed one, which also makes "no step 3, no session boot commit" observable. Keep `assert_retry_loads_all`.

### 16. `m1_read_error_is_not_s01` (ignored; under-constrains)

R7-22 (ii): "A medium read error is not a lost record and not an invalid slot. ... In both cases nothing is destroyed". The R7-21 wipe needs "every read succeeded".

Both global-record fixtures have session records. A store that maps a global read error to "erased" therefore sees S-01, enters the R7-21 check, finds session record slots programmed, and destroys nothing: it passes.

Recommended change, two more cases through `start_up`:

1. A formatted medium with no session (record slots blank) and `ReadFault::Record(GLOBAL)`: `Failed`, snapshot unchanged, the next start-up boots the same global record (same settings, the generation one above).
2. An interrupted format (`interrupted_format(1, false)`) with `ReadFault::Record(hot(0))` on erased slots: `Failed`, snapshot unchanged. Here a read error must block the wipe.

The proposed API also needs `Medium::record_ids` to be fallible, or the ruling's check must read each hot and cold slot through `read_record` instead of enumerating `record_ids()`. Otherwise a failed enumeration looks like "every slot blank".

### 17. `m1_key_ring_read_error_stops_node_destroys_nothing` (ignored; under-constrains)

It calls `Store::boot_keeping` directly, so when the unreadable slot is the global key, `format` (the node's other entry point, `support::start_up`) is never tried under a ring read error. The fixture comment promises "a lower slot boot step 2 would destroy", but after `populate(.., 1, ..)` there is none.

Recommended change: use `start_up(medium, 423)` and accept `Started::Failed`, or a store that does nothing. Build the fixture with one commit of session 0 stopped after its step 1, so a lower hot slot exists, and include its address in `targets`.

### 21. `m1_failed_commit_stops_store_until_boot` (under-constrains, minor)

R7-23 (b): "the store performs no further operation until the next boot". The test refuses every later public operation and checks the post-boot state exactly. It does not check what the failing operation itself does after its failed call. A commit that destroys its new key slot as cleanup after a failed record write passes in the before-write case.

R7-23 (b) also says "the session reappears as Pending after the boot". The `Create` branch checks `entries[2].is_some()` but not the status.

Recommended change:

- For `Op::Commit`, `Op::Table` and `Op::Delete`, assert `store.medium().log().len() as u64 == start + nth + 1` right after `run` returns.
- For `Op::Create`, allow only `DestroyKey(hot(2))` and `DestroyRecord(hot(2) | cold(2))` after the failed call. Whether P-15's immediate cleanup (line 685) survives R7-23 (b) is for the controller; see "Raised for the controller".
- In the `done` branch of `Op::Create`, assert `store.table().entries[2].map(|(_, st)| st) == Some(SessionStatus::Pending)`.

## Notes on units marked correct

- **20, cold counter.** `check_cold` counts distinct plaintexts per cold key. Line 662 says no key and nonce pair repeats, and the nonce is fixed, so one cold key must encrypt one record. Two writes of the same plaintext under one key at two generations would pass. Count distinct frames per key instead (`BTreeSet<&Vec<u8>>` of `frame`).
- **24, two-sector ring.** For `record_id == GLOBAL`, `assert_state` checks session 0 but not `table().settings`. Add `settings` in `{[], SETTINGS}`.
- **2 (E1) and 9 (delete power loss).** Each loop has two branches chosen by `entries[0].is_some()`. Count both and assert each count is above zero, so a change in mutation order cannot silently send every index down one branch.
- **14, S-04.** Only a refusal (`NoErasedLocation`, no write begun) is injected. That is the only case where R7-22 (A) and R7-23 (b) clearly agree.

## `support.rs` and the `Probe` wrapper

`Probe` is a faithful `Medium`:

- every call is forwarded with its arguments, including `prefer_not_in_sector_of`;
- an injected `Io` either performs the inner call or does not, and is one shot;
- a refusal returns `NoErasedLocation` before the inner medium is touched, which the trait permits ("A refusal changes no live data");
- `corrupt_reads_of` changes only bytes returned from `read_record`, never the medium;
- `reboot` clears every fault.

It neither hides nor invents a store failure. Two tests lean on order rather than on store behaviour:

- `global_calls` in unit 15 assumes the global record is committed first (see 15).
- `a_failed_destroy_fails_the_create` requires the first mutating call of a create to be a destroy. R7-19 (i) does fix that.

Other observations:

- **Constants.** The record and slot field widths, labels, version, `KEY_SLOT_LEN` and the contact limit come from the reader. Two values are typed:
  - the AEAD nonce `[0u8; 12]` (`support.rs` 230 and 260); the §2 row "AES-256-GCM-SIV key, nonce, tag" gives it, so read it with `spec::suite_sizes`;
  - the record-id formulas (`GLOBAL = 0`, `2s+1`, `2s+2`), which are copied from the `record_id` row's text and could be parsed from it.
- **Hygiene.** `Material`, `Slot` and `Snap` derive `Debug` over raw slot images, keys and the whole flash dump. A failing assertion prints wrapping keys, as the `--list` output did. These are deterministic test keys, but the store's own `MemOp` redacts, and the oracle should too: implement `Debug` with lengths and hashes only.

## `needs_api.rs`

- **Is it the smallest API?** For the rulings it targets, nearly. A whole-ring `Result` from `key_slots` is enough because R7-22 (ii) stops the node on any ring read error, and `Result<Option<Vec<u8>>, MediumError>` from `read_record` separates "erased or destroyed" from "unreadable". It is not sufficient for R7-21: `record_ids()` is also a read, and the wipe condition must not be met by a failed enumeration (see 16).
- **Do the bodies assert the ruling?** Yes, with the gaps in 16 and 17. An implementer could still treat a global record read error as "erased" (16), and the R7-21 scan's reads under a fault are not exercised at all.
- **The units cannot be switched on as written.** The file says "delete its stub and the `#[cfg(any())]` line". But changing those two trait signatures stops `support.rs` from compiling (`Probe`'s `impl Medium`, `valid_slots`, `present_images`, `records_of`, `id_at`), and also every direct `key_slots()` and `read_record(` call in `r7_19.rs`, `r7_20.rs`, `r7_21.rs`, `r7_23.rs` and in `conformance/tests/m1/suite.rs`. All 24 units would turn red at once, and `conformance/**` is protected from the worker (`stages/02_build/loop/protected_paths.txt`). The API change is therefore an oracle revision by its author, made in the same change as the store API. Say so in the file instead of the present instruction.

## Checklist

`stages/02_build/loop/m1_rulings/checklist.json`:

- 24 units, ids unique, every `test` equal to a root `#[test]` function in `conformance/tests/m1_rulings.rs`, and each id equal to its test name with `-` for `_`;
- it loads under `loop_state.load_checklist` (the `--list` run reads it without error);
- `baseline` is an ancestor of HEAD.

C1. The three API units are `"status": "pending"` with `"deps": []` but are `#[ignore]`d. The loop's oracle command (`config.json`: `--exact {unit_test}`, no `--include-ignored`) can never see `test <name> ... ok`, so a worker given one of them burns iterations until `same_failure_iterations` or `no_progress_iterations`. `--list` reports them `missing` and exits 1, so `make conformance-list MILESTONE=m1_rulings` fails while they exist. Set their status to `"blocked"`, which is one of `loop_state.STATUSES`, until the API revision lands. The second fix is a `--list` change, `scripts/` being outside this review: classify a line `test <name> ... ignored` as its own status instead of `missing`.

## Mutation table

Each mutation is one line in `crates/cairn-store/src`, run against the named units by `--exact`, then reverted (`git checkout -- crates/cairn-store/src`). "orig" is the reviewed store. "B" is the scratch baseline described under Run.

| ID | Base | Mutation (ruled property broken) | Unit(s) | Result |
|---|---|---|---|---|
| M1 | orig | `erase_session_material`: a failed record-slot destroy is ignored (`.ok()`) | create_destroys_stale_slots_first | **missed** |
| M24 | orig | pre-create clearing destroys only key slots whose check is valid | create_destroys_stale_slots_first | caught |
| M19 | orig | create derives generation 0's cold key from the global key, not wk_0 | new_session_ratchet_rooted_on_fresh_key | caught |
| M7 | orig | create allowed at a listed index whose row is lost | create_only_at_unlisted_index; lost_row_stays_listed | caught; caught |
| M4 | orig | `scan` does not merge identical duplicates | identical_duplicate_slot_is_one | caught |
| M2 | orig | format wipe destroys only valid key slots (torn ones stay) | interrupted_format_recovers | **missed** |
| M16 | B | R7-21 wipe condition looks at hot record ids only | unreadable_noise_does_not_wipe; global_s01_with_session_keys_destroys_nothing | caught; passed (expected, the other unit covers it) |
| M25 | B | R7-21 wipe also requires that no valid session key slot exists (stricter than ruled) | interrupted_format_recovers; unreadable_noise; global_s01 | **missed** by all three (my probe catches it, see missing unit 2) |
| M3 | B | delete destroys the hot keys before the global record drops the row | lost_material_destroyed_only_by_delete_or_replace; failed_commit_stops_store_until_boot | caught; caught |
| M20 | B | S-02 treated as unavailable, not lost | lost_session_is_inert | caught |
| M15 | B | a record at generation 2^64 - 1 treated as unavailable, not lost | generation_limit_is_s01 | caught |
| M8 | orig | a session's boot-commit failure fails the whole boot | s04_is_per_session | caught |
| M9 | orig | failure of boot step 2's destroy of lower global slots is ignored | global_boot_commit_failure_stops_node | **missed** |
| M9b | orig | after the global boot commit fails, boot step 3 still runs | global_boot_commit_failure_stops_node | **missed** (fixture has nothing for it to show) |
| M10a | orig | cold counter continues from the named record only | cold_counter_unique_per_cold_key | passed: correct, R7-23 (a) allows it |
| M10b | orig | next cold generation equal to the named one | cold_counter_unique_per_cold_key | caught |
| M12 | orig | hot boot commit ignores the loaded generation's sector | boot_slot_prefers_third_sector | caught |
| M13 | orig | boot commit avoids G's sector instead of H's | boot_commit_succeeds_on_two_sector_ring...; boot_slot_prefers_third_sector | caught; caught |
| M11 | orig | a failed hot-record write does not stop the store | no_second_write_under_one_generation_key; failed_commit_stops_store_until_boot | caught; caught |
| B | orig | baseline B itself: "lost" held in RAM and written by the next global commit | lost_is_determined_again_at_every_boot | **missed** (my probe catches it, see missing unit 1) |

Destruction-of-key-material units mutated: 2, 3, 4, 9, 11; the destroy-nothing units 12 and 13. Power-loss units mutated: 2 (E1), 4 (reclaim faults), 9 (delete faults), 11 (format and recovery faults), 15, 20, 21, 22, 23 and 24.

## Missing units

1. `m1-lost-not-written-by-later-global-commit` (R7-20 default). While session 0 is lost, make one `create_session` at a free index and one `commit_table`. At the next boot with honest reads, session 0 loads and its row's status is the stored `Paired`. This fails on baseline B. It can be folded into unit 8 instead.
2. `m1-global-s01-blank-session-records-with-key-slots-wipes` (R7-21, ruled now). Use a medium with a valid hot key slot, no record slot at all, and no loadable global record: start-up ends with an empty table and exactly one valid key slot, the global record's. This catches M25.
3. `m1-conflicting-keys-below-highest-generation-is-s01` (R7-19 iii). Plant two different keys at G with H = G + 1 valid: the record is lost and nothing is destroyed. This can be folded into unit 5.
4. `m1-global-boot-step2-destroy-failure-stops-node` (R7-22 i, line 679). Use a fixture with lower and invalid global slots and inject `Io` at each step 2 destroy: the node stops and no mutating call follows. This catches M9, and can be folded into unit 15.
5. `m1-failed-global-boot-commit-runs-nothing-further` (R7-23 b with R7-22 i). Use an unlisted slot and listed sessions and fail the global boot commit at each call: no later call reaches the medium (`probe.log()` ends at the failure). This catches M9b.
6. `m1-cold-record-of-unknown-version-is-unavailable` (R7-20 default), as in 10.
7. `m1-read-error-blocks-format-recovery` (R7-21 "every read succeeded", R7-22 ii; needs the API). Use an interrupted format plus an unreadable session record slot, or a session-less node with an unreadable global record: nothing is destroyed and no new global record is created.
8. `m1-lost-material-destroyed-by-replace` (R7-20 default; blocked on whether `create_session` may accept the fingerprint of a session being replaced, line 436). Create the replacement at a free index, then delete the old one: every key slot and record slot of the old index is gone and the new session loads.
9. A second fault inside the recovery boot for units 2 (E1), 9 (delete) and 23 (third sector). Assert the state the first loop asserts, and for 23 that the new slot still avoids H's sector.

## Raised for the controller (not test defects)

- **R7-22 (A) against R7-23 (b) at boot.** When one session's boot commit fails after its key slot was written, R7-22 says "stops that session only", while R7-23 (b) says the store performs no further operation until the next boot. Unit 14 avoids the question by injecting only a refusal. A ruling is needed before a unit for the mid-write case can be written.
- **P-15 cleanup (line 685) against R7-23 (b).** Destroying a failed creation's material "at once" is a further operation after a failed write. Unit 21 tolerates both readings. Say which applies.

## What I did not check

- `m6-replace-at-contact-limit-fails-p12` and `m6-replacement-uses-a-free-index` (pairing does not exist), and the "no tags" clause of `m1-lost-session-is-inert` (cairn-core, R7-26).
- The three ignored bodies were read, not compiled. They are behind `#[cfg(any())]` and depend on an API that does not exist.
- I did not run `scripts/loop_runner.py`. The C1 consequence is read from `config.json`, `scripts/loop_state.py` and `scripts/conformance_done.py`.
- Unit 22 takes about 170 s in a debug build. Its loops were read, and run twice, under M11 and on the reviewed store, not stepped through.
- `conformance/tests/m1.rs` and the store's own crate tests are outside scope.
- Baseline B is a scratch device for mutation, not a proposed implementation.

Scratch files (`.oracle_scratch/`, `conformance/tests/zz_oracle_scratch.rs`) were deleted and every store mutation was reverted. Nothing was committed or pushed.
