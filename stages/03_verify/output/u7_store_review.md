PASS WITH FIXES: 0 critical, 2 important, 7 minor.

# U7 state store (`crates/cairn-store`, specification §8): fresh review of the final code

Reviewer: an AI session (Claude), which wrote none of the store and is not the session that wrote the first review. This is a review by an AI session, not an audit. Date: 2026-11-25.

Reviewed: branch `P=QP` at `2424082`; `crates/cairn-store/src/` last changed in `64647a2` (2026-11-22). The first verdict (`m1_store_review.md`, FAIL, 1 critical) was on `257d329`. Nothing in `crates/cairn-store/src/` was changed. Mutations were applied to a copy of the crate in a scratch directory, never to the worktree. The only files this review adds are this verdict and `crates/cairn-store/tests/u7_review_probes.rs` (seven probes; each passes on the code as reviewed and pins today's behaviour).

In short: every finding of the first review is closed in the code, except M1-F15, which is closed only by documentation. No critical defect was found: no path found reuses a key or a generation, delivers from an uncommitted state, or panics. 18 of 20 hand mutants are killed (the first review: 7 of 25 survived both suites). The two important findings are about what the store does not have yet, and both were asked for before internet users accumulate state (assessment F8, F9). There is no migration procedure, and the version rule would stall an interrupted migration (U7-S1). And rollback is broader than `pq-claims.md` P7 says: a 50-byte key slot and one record frame saved earlier roll a session back unnoticed (U7-S2).

## Commands run and exit statuses

All from the worktree root with `CARGO_NET_OFFLINE=true`.

| Command | Exit | Result |
|---|---|---|
| `cargo test -p cairn-store --features test-util --locked --release` | 0 | 115 passed in 16 targets (17.8 s wall) |
| `cargo test --manifest-path conformance/Cargo.toml --locked --test m1 --test m1_rulings --test m1_rulings_reads` | 0 | 23 + 30 + 4 passed |
| `cargo test -p cairn-store --features test-util --locked --test u7_review_probes` | 0 | 7 passed |
| `cargo clippy -p cairn-store --all-targets --features test-util --locked -- -D warnings` | 0 | no warnings |
| `rustfmt --edition 2021 --check crates/cairn-store/tests/u7_review_probes.rs` | 0 | formatted |
| `python3.11 -I <scratch>/mut/run.py <scratch>/mut/ws` (20 mutants, `cargo test -p cairn-store --features test-util --no-fail-fast` each, file restored after each; `diff -r` of `src/` against the worktree afterwards shows no difference) | 0 | table in question 7 |
| `make verify` | see the end of this file | run once, at the end |

## 1. Findings of the first verdict, closed or not

| Finding | State | Evidence |
|---|---|---|
| M1-F1 (critical) unlisted key without record survives | Closed | `boot.rs:862-908` walks the key ring, not `record_ids`, and destroys keys before record slots; `fix_m1.rs` `f1_*` (4 tests); the double-fault run `power_strong.rs:817`; mutant E2 killed |
| M1-F2 re-created session lost | Closed (R7-19 i, iii) | `commit.rs:603-611` clears the record ids before generation 0; `boot.rs:712-723` conflict rule; `f2_*`; mutants G2, E12 killed |
| M1-F3 ratchet re-rooted on a deleted key | Closed | same code; `f3_create_clears_stale_keys_and_records_of_its_record_ids`; E12 killed |
| M1-F4 lost session keeps material | Closed as the R7-20 default (keep until delete) | `boot.rs:397-402`; `f4_*` (3 tests); see U7-S3 for one gap in that default |
| M1-F5 interrupted format unrecoverable | Closed (R7-21) | `boot.rs:453-514`; `f5_*`; `rulings.rs:346`; conformance `m1_interrupted_format_recovers` with a second fault at every mutation of the recovery |
| M1-F6 weak property tests | Closed | `power_strong.rs` (expected values from the script, last-or-intended state, second fault in the recovery boot, R10 audit after every step, torn writes); mutants C5, G4, E4 are killed by it |
| M1-F7 secrets in RAM not wiped | Closed by reading; not testable (see question 6, mutant E8) | `wipe.rs`; every `key_slots()` call goes through `KeySlots` (`wipe.rs:54`, `boot.rs:266` only) |
| M1-F8 reclaim erased a live key in place | Closed on the in-memory medium | `mem.rs` reclaim per case (b), each copy and erase counted; `ring.rs` `f8_power_loss_at_every_step_of_a_ring_that_reclaims_live_sectors` |
| M1-F9 cold counter written twice | Closed | `boot.rs:646-657`, `:625`; `f9_*`; G4 killed; see U7-S4 |
| M1-F10 `commit_table` changes rows | Closed | `commit.rs:215`, `:817-830`; `f10_*` |
| M1-F11 one bad session fails the node | Closed (R7-22) | `boot.rs:382-404`; `f11_*`; G1 killed |
| M1-F12 test instrument in firmware | Closed | `lib.rs:537` `cfg(feature = "test-util")`; feature only on dev-dependencies and the host-only `cairn-accept`; `MemOp` `Debug` redacted (`secret_hygiene.rs`) |
| M1-F13 create reports failure for a durable session | Closed (R7-40) | `commit.rs:687-705`; `create_poisons.rs` |
| M1-F14 boot slot shares the loaded slot's sector | Closed (R7-23 c) | `medium.rs:254`, `commit.rs:955-982`; `f14_*` |
| M1-F15 M1 conformance not in the gate | Closed only by documentation | `README.md:157` says conformance stays out of `make verify` on purpose. The 57 store conformance tests run in no automatic gate and not in CI (`.github/workflows/verify.yml` runs `make verify`); I ran them by hand: pass |

## 2. Power loss at every write boundary

`MemMedium` models a power loss before a mutation (`fail_at(n, false)`) and a torn one (`fail_at(n, true)`: half of the bytes programmed). "After" is the state the call intended.

| Write path | Before | During (torn) | After | Tests |
|---|---|---|---|---|
| `commit_session` step 1 (new key slot) | old generation loads | slot fails its check; old generation loads; invalid slot destroyed after the boot commit | H = g+1 with no record; G = g loads; boot commits g+2 from `wk_(g+1)` | `power_strong.rs:770`, `:788`, `:817`; `store.rs` `torn_key_is_invalid_and_boot_keeps_the_previous_plaintext` |
| step 2 (cold record) | as above | the unnamed cold slot holds a torn frame; its header raises the cold counter only if 11 bytes survived | the cold record is named by no hot record; counter continues above it (M1-F9) | `power_strong.rs`; `f9_cold_generation_is_never_written_twice_across_power_losses` |
| step 3 (hot record) | as above | AEAD rejects; g loads | g+1 loads | `power_strong.rs`; `units_strong.rs` |
| step 4 (destroy old key) | g+1 loads; key g still valid, destroyed at boot | half-zeroed slot is invalid, destroyed at boot | done | `store.rs` `torn_destroy_does_not_leave_the_old_key`; R10 audit in `power_strong.rs` |
| global commits (`commit_table`, create, delete, boot) | same four steps on record 0 | same | same | `power_strong.rs` scripts include each |
| `commit_secret_settings` | old value | old value | new value | `identity_and_replace.rs` `a_power_loss_in_a_secret_commit_leaves_the_old_or_the_new_value` |
| `create_session` (clear stale material, key, cold, hot, global) | nothing of the new session | unlisted material; boot step 3 removes it | listed | `power_strong.rs` (create at a freed index clears the deleted session's record slots); `create_poisons.rs` `a_power_loss_anywhere_in_a_create_poisons_the_store` |
| P-15 cleanup after a non-power failure | material of the failed create | **no test** | unlisted material gone | `create_poisons.rs` fails one call per run; a power loss inside the cleanup that follows an `Io` failure is never injected (U7-S8) |
| `delete_session` (global commit, key destroy) | listed | key left; boot step 3 destroys it | deleted, record slots until next boot | `power_strong.rs`; `fix_m1.rs` `f1_deleted_session_key_is_gone_after_any_two_power_losses` |
| `create_pending_beside`, `supersede`, `create_replacing` | old rows | old rows or new, never both, never neither | new | `identity_and_replace.rs` (power loss at every mutation); **no second fault in the recovery boot** (U7-S8) |
| boot (global boot commit, `destroy_below`, session boot commits, step 3) | previous state | as for a commit | committed at H+1 | second fault at every mutation of the recovery boot, plain and torn, for the short script on a ring of 4 sectors of 8 slots only (`power_strong.rs:817`); the long script and the replacing calls get one fault (U7-S8); `fix_m1.rs` `f4_power_loss_in_a_boot_that_finds_a_session_lost_changes_nothing_of_it` |
| `format` (wipe, then generation 0) | blank or interrupted format | S-01, `format` again | one key slot | `fix_m1.rs:504`; `rulings.rs:346`; conformance `m1_interrupted_format_recovers` (second fault at every mutation of the recovery) |
| sector reclaim inside `write_key_slot` | live slot in old sector | partly erased sector, copy elsewhere | moved | `ring.rs:449` |

Only one torn pattern is modelled: the first half programmed. The slot check and the AEAD tag reject any other pattern by design, and `mutated_media.rs` (random content) found no panic. None of this says what flash does (Phase 3).

## 3. Full storage and corruption (R9)

| Case | What happens | Fail-closed? | Evidence |
|---|---|---|---|
| Key ring full at runtime | `NoErasedLocation`, nothing written, store not poisoned, last state loads | yes | `ring.rs:391-412` |
| Ring full at boot | S-04: session out of service, or the whole node when it is the global record | yes, but can be permanent | `store.rs` `boot_commit_without_an_erased_slot_is_s04_and_leaves_bytes_unchanged`; probe `u7_p7` (U7-S5) |
| Record too large for a device slot | the trait has no "too large" refusal; a device medium would return `Io` after erasing the slot that does not hold the loaded generation; the store is poisoned; reboot loads the loaded generation | yes, by reading only | no test (tests to add) |
| Corrupted record (current generation) | does not open; a lower generation loads only if its key is still valid; otherwise lost (S-01), material kept (R7-20); `load_session` returns `Lost`, nothing delivered | yes | `store.rs` `record_uses_zero_nonce_and_rejects_a_bit_flip`; probe `u7_p3` |
| Corrupted generation field in a record header | in the AAD, so it does not open: as above | yes | `units_strong.rs`, `store.rs` |
| Corrupted key slot (any byte) | check fails, invalid, ignored, destroyed after the boot commit of the record it claims | yes; but see U7-S3 when the claimed record id itself is wrong | `units_strong.rs` `a_torn_key_slot_is_not_a_key`; probe `u7_p2` |
| Two keys for one generation | record lost (R7-19 iii), nothing destroyed | yes | `f2_*`, `rulings.rs` `a_key_conflict_below_the_highest_generation_is_lost` |
| Generation `u64::MAX` | lost (R7-22 iii) | yes | `f11_an_exhausted_generation_loses_that_session_not_the_node`; G1 killed |
| Corrupted cold counter (unauthenticated header of the unnamed cold slot) | a value of `u64::MAX` refuses every later cold change, at every boot, and is reported nowhere | yes, as a silent stall | `f9_an_exhausted_cold_counter_is_a_refusal_not_a_poisoned_store`; probe `u7_p6` (U7-S4) |
| Both record slots open to different plaintexts under one key | lost (`boot.rs:793`) | yes by reading; **untested** | mutant F4 survived (U7-S7) |

No key reuse was found on any of these paths: every boot commit goes to H+1 above the highest valid key, whatever loaded (`boot.rs:351`, `:606`).

## 4. Format versioning and migration

- **Version fields.** The record frame has `version` 0x01 (`record.rs:25`), bound into the AAD. Inside the ciphertext, the global plaintext and the hot envelope each carry a version byte of 0x01 (`record.rs:29`, `:32`). The key slot has no version field (§8 frame).
- **Unknown frame version.** A frame that opens under one of the record's keys, with its own header as AAD and another `version` byte, makes the record unavailable. Nothing is destroyed, at every boot (`record.rs:103-120`, `boot.rs:732-744`, `rulings.rs:103`, `rulings.rs:580`). An **older** byte is treated exactly like a later one (probe `u7_p1` uses 0x00).
- **Unknown inner version.** That is `Parse` (S-02). A session is then lost (material kept). A global record stops the node (`node.rs:186-200` does not format on `Parse`). It is not "unavailable", although R7-20's reason (a newer build's record) applies equally.
- **Layout changed without a version change.** The secret-settings field was added on 2026-11-22 by length-sniffing (`record.rs:222-231`), with the table version still 0x01. The decoder of the build before it (`git show 8b5bbbf:crates/cairn-store/src/record.rs`, lines 198-201) requires the record to end after the settings. A downgrade to that build therefore reads every current global record as S-02, and the node stops.
- **Migration.** No migration code, procedure or test exists. A migration would be an ordinary commit of a new-version record. Interrupted before step 4, it leaves a valid lower key whose record has the other version. Under the present scan rule, that session is unavailable at every boot although its highest generation opens (probe `u7_p1`, shown with the versions mirrored). There is no interrupted-migration path at all. See U7-S1.

## 5. Rollback

What the code does today:

- **An older frame alone, same slot** (probe `u7_p3`). It opens under no key, because its key was destroyed. In the slot that does not hold the loaded generation it is ignored. Written over the loaded generation, the session is lost: nothing is delivered and nothing is reused.
- **An older key slot plus its frame, written back** (probe `u7_p4`). Boot loads generation 1 under the restored key and reports nothing. It commits as generation 4, so no generation is sealed twice by the store, but the caller resumes from old hot state. The core would then reuse message entries that were already sent (the harm P7 names), and the store cannot see it. Only 50 + 1 record bytes from an earlier dump are needed, not a whole image.
- **A whole image written back.** Boot is a function of the medium bytes and the RNG alone (`boot.rs:331`). Nothing outside the medium is consulted, so a restored image is indistinguishable from the original. This was not exercised by a probe; it holds by construction.
- **A written valid slot** (probe `u7_p5`). The slot check is an unkeyed hash, so anyone who can program the ring writes valid slots. A slot of a higher generation chooses `wk_(H+1)` for a hot record's boot commit. A slot conflicting with the global record's current generation makes the global record lost; with sessions present the node then stays down (`node.rs:192-196`, R7-21 default). On raw flash a writer is also a reader, so this gives no key a reader lacks. It does mean slot validity is no evidence of who wrote a slot.

What it cannot detect (P7, stated plainly): any restore of a record's key slot and frame, singly or as a whole image. The node then reuses keys and entries on send and accepts old frames on receive.

What monotonic generations would close without external trust:
- **A whole-image restore: nothing.** Every counter on the same flash is restored with it.
- **A partial restore of one session, a little.** A per-session generation floor written into the global record at each global commit would reveal a session restored below that floor, but only while the global record itself is not restored, and the global record needs the same 50 + record bytes. The floor also lags: the global boot commit runs before the sessions' boot commits (`boot.rs:351` before `:374`), so it only reaches back to the previous boot.
- **The hole that stays.** Generation gaps cannot tell rollback from power loss: a double power loss legitimately leaves the loaded generation two or more below the highest valid key (§8 boot step 1, `store.rs` `double_power_loss_still_loads_the_older_generation`), which is exactly what probe `u7_p4` produces.

Real detection needs a counter outside the flash (§8 N21: eFuse or a secure element, unsourced) or the peer. See U7-S2.

## 6. Erasure (R10)

What the code does to deleted key material **on the medium**:
- A superseded wrapping key is destroyed at step 4, every copy of it. The ring is read again after each destroy, and a slot still present after as many destroys as the ring has slots is `Io` (`commit.rs:1035-1057`).
- A deleted session's hot keys are destroyed straight after the global commit (`commit.rs:727-735`). Its record slots, ciphertext under destroyed keys, stay until boot step 3 or a create at that index.
- Superseded record frames stay in their slot until the generation after next overwrites it. Erasure of record contents is by key destruction only.
- `MemMedium` destroys by programming zero (case a). It keeps every programmed byte in its operation log, which exists only under `test-util`.
- A lost session's keys and records are kept on purpose until delete (R7-20).

What it does **in RAM**: every key, ring copy and opened plaintext the store makes lives in `SecretBytes`, `KeySlots`, `SecretBuf`, `OpenedRecord`, `HotParts` or `SecretSettings`, which zeroize on drop. The boot scan reserves its key list once and sorts through an index (`boot.rs:704`, `:745`).

What is only best effort:
- **Flash.** Whether a destroy really destroys on ESP32-S3 flash with flash encryption is unverified (§8, §15, Phase 3).
- **Stack temporaries.** `copy_key` passes `*key.expose()` by value (`keyring.rs:98`), `encode_slot` returns its 50-byte image by value, `decode_slot` moves the key array into `SecretBytes::new`. Copies may remain on the stack.
- **Library buffers.** What `aes-gcm-siv` and `hkdf` leave in their own buffers was not checked.
- **Caller's copies.** `load_session` hands its plaintexts to the caller; `cairn-core` wraps them in `Zeroizing` (`session/commit.rs:327`).
- **No test can see a missing wipe.** Mutant E8 (`KeySlots` drop does nothing) survives every test. The unit test in `wipe.rs` calls `wipe()` directly, never `drop`.

## 7. Test strength: hand mutation pass

Each mutant is one text replacement in a scratch copy of the crate, tested by `cargo test -p cairn-store --features test-util --no-fail-fast`. The conformance suites were not run against the mutants.

| Id | File | Mutant | Result | Killed by (count, first) |
|---|---|---|---|---|
| C1 | commit.rs | `commit_session` destroys the old key before writing the hot record | killed | 12, `commit_order_keeps_the_loaded_slot_and_changes_sector` |
| C2 | commit.rs | cold record written into the slot the loaded hot record names | killed | 10, `a_cold_change_never_writes_the_cold_slot_the_loaded_hot_record_names` |
| C4 | commit.rs | `poison_from` never poisons | killed | 3, `every_failed_call_of_a_create_poisons_the_store` |
| C5 | commit.rs | RAM cold counter not advanced after a cold write | killed | 5, `f9_cold_generation_is_never_written_twice_across_power_losses` |
| F3 | keyring.rs | slot check not verified | killed | 24 |
| F4 | boot.rs | two record slots opening to different plaintexts under one key not a conflict | **survived** | none |
| G1 | boot.rs | session at generation `u64::MAX` not lost | killed | 1, `f11_an_exhausted_generation_loses_that_session_not_the_node` |
| G2 | boot.rs | two keys for one generation not a conflict | killed | 3, `f2_a_foreign_key_of_the_same_generation_loses_the_session_and_destroys_nothing` |
| G4 | boot.rs | unnamed cold header ignored (M1-F9 back) | killed | 5, `f9_*`, `power_strong` |
| G6 | boot.rs | boot loads the lowest generation that opens | killed | 5, `boot_loads_the_higher_of_two_generations_that_both_open` |
| E2 | boot.rs | boot step 3 keeps unlisted record slots (first review's M23) | killed | 6, `f1_boot_step_3_covers_keys_without_records_and_records_without_keys` |
| E3 | commit.rs | clearing a session's material keeps its record slots (first review's M06) | killed | 3, `f3_create_clears_stale_keys_and_records_of_its_record_ids` |
| E4 | boot.rs | boot step 2 keeps invalid slots | killed | 5, `a_torn_key_slot_is_not_a_key` |
| E5 | commit.rs | delete never destroys the keys | killed | 10, `delete_destroys_the_session_key_after_the_global_commit` |
| E7 | commit.rs | P-15 cleanup skipped | killed | 3, `f13_a_create_that_fails_before_it_is_listed_destroys_its_parts` |
| E8 | wipe.rs | `KeySlots` drop does not wipe | **survived** | none (untestable under `forbid(unsafe_code)`) |
| E10 | boot.rs | global boot commit not reseeded (first review's M12) | killed | 1, `the_global_commits_of_boot_create_and_delete_reseed` |
| E11 | boot.rs | boot does not require the named cold record to open (first review's M17) | killed | 4, `f4_a_lost_session_keeps_its_material_until_it_is_deleted` |
| M24 | commit.rs | `load_session` does not check the cold record's id and generation (first review's M24) | killed | 1, `load_refuses_a_cold_record_with_another_id_or_generation` |
| E12 | commit.rs | create does not clear stale material first (R7-19 i) | killed | 2, `create_fails_when_any_stale_slot_cannot_be_destroyed` |

18 of 20 killed. Every mutant that survived both suites in the first review and was repeated here (M06, M12, M17, M23, M24) is now killed by the crate's own tests. G1, E10 and M24 are each killed by one test only.

## Findings

### U7-S1 (important). No migration path, and the version rule would stall one

- **Evidence.** Question 4: `boot.rs:732-744` treats any other frame version under any valid key of the record, lower generations included, as unavailable; probe `u7_p1_a_lower_generation_of_another_version_blocks_a_loadable_session`. Inner versions are `Parse`, not unavailable (`record.rs:193`, `:312`). The 2026-11-22 layout change kept version 0x01 and is rejected by the previous build (`8b5bbbf` `record.rs:198-201`). No migration code or test exists.
- **Why it matters.** Assessment F8 asks for versioned formats and recovery and migration procedures before users accumulate state. Today a first migration would, if interrupted before its step 4, take the session out of service at every boot. An inner layout change shows the session as lost to an older build, and a lost session invites the user to delete it.
- **Test that would show it fixed.** `u7-migration-interrupted-at-every-mutation` (tests to add).

### U7-S2 (important). Rollback reaches further than P7 states, and nothing on the flash can close it

- **Evidence.** Question 5. Probe `u7_p4_an_old_key_slot_and_record_written_back_roll_the_session_back`: one saved key slot and one saved frame roll a session back with no report. `docs/pq-claims.md` row P7 ("An old flash image written back is detected: Not provided") and §8 N21 speak of the entire flash. Probe `u7_p5` shows slot validity is not authentic.
- **Why it matters.** Assessment F9 asks to state clearly what remains impossible without external trust. On-flash monotonic generations close none of a whole-image rollback and only a lagging part of a partial one.
- **Test.** `u7-restored-key-slot-and-frame-is-refused` (tests to add) can only pass once a counter outside the flash, or the peer, is part of the design. Until then the claim text, not the code, is what needs changing.

### U7-S3 (minor). One silent misread can destroy a listed session's only key

- **Evidence.** Probe `u7_p2_one_misread_boot_destroys_a_listed_sessions_only_key`. A boot whose ring reads return two wrong bytes in session 0's slot finds the session lost, then boot step 3 destroys the slot because its claimed record id names an unlisted record (`boot.rs:872`, `:888`). The next clean boot cannot load the session.
- **Why it matters.** R7-20's default keeps a lost session's material so that the next start-up can still open the conversation after one bad read. The R7-21 re-review treats reads that return wrong bytes without an error as real. It is fail-closed (nothing reused, nothing delivered) and costs one re-pairing. A misread that also hits the global slot stops the boot before step 3, so a whole-ring misread destroys nothing.
- **Test.** `u7-misread-slot-of-lost-session-survives-boot-step-3`.

### U7-S4 (minor). A forged or corrupted cold header disables cold writes for good, unreported

- **Evidence.** Probe `u7_p6_a_forged_cold_header_refuses_cold_changes_at_every_boot`. The unauthenticated header read by `boot.rs:646-657` at `u64::MAX` refuses every later cold change at every boot. The session is reported neither lost nor unavailable. Only a cold write could overwrite the slot.
- **Test.** `u7-exhausted-cold-counter-is-reported`.

### U7-S5 (minor). A ring filled by slots that only boot step 3 removes fails every boot

- **Evidence.** Probe `u7_p7_a_ring_full_of_unlisted_slots_fails_every_boot`. Boot step 3 runs after the boot commits (`boot.rs:351`, `:411`), so the global boot commit fails for want of room (S-04 for the node) at every boot, and the medium never changes. Fail-closed. Ring size is a Phase 3 decision, but the order makes the refusal permanent where one step-3 pass would end it.
- **Test.** `u7-unlisted-slots-do-not-block-the-boot-commit`.

### U7-S6 (minor). The slot check authenticates nothing

- **Evidence.** Probe `u7_p5_a_written_slot_of_a_higher_generation_chooses_the_next_hot_key`. A written slot of a higher generation sets `wk_(H+1)` for a hot record's boot commit; a conflicting global slot keeps the node down (question 5). This is §8 as specified, and on raw flash a writer is also a reader.
- **Why it matters.** Any future rollback or tamper check (F9's "authenticated rejection of old state") cannot rest on slot validity. Protection against a writer rests entirely on the medium (flash encryption, unverified).
- **Test.** None to write against the store as specified; a recorded statement in `pq-claims.md` is the remedy.

### U7-S7 (minor). Two store rules have no killing test

- **Evidence.** Mutant F4 survived: the rule "both record slots open to different plaintexts under one key: lost" (`boot.rs:793-795`, crate README boot step 1) is tested nowhere. Mutant E8 survived: wipe-on-drop is unobservable from safe tests. G1, E10 and M24 are each caught by a single test.
- **Test.** `u7-two-openings-under-one-key-is-lost`; for E8, a type-level or review check, not a runtime test.

### U7-S8 (minor). Power-loss boundaries without a test

- **Evidence.** Question 2. No power loss is injected inside the P-15 cleanup after a non-power failure (`commit.rs:699-702`). There is no second fault in the recovery boot for `create_pending_beside`, `supersede`, `create_replacing`, `commit_secret_settings` or the long script; the double-fault run covers the short script on one ring only. A record larger than a device slot is not modelled.
- **Test.** See tests to add.

### U7-S9 (minor). The crate README misstates the state

- **Evidence.** `crates/cairn-store/README.md:10-23` says the fixes are "not yet reviewed again" (true until this file). Line 402 says two tests "fail under" R7-40: `store.rs` `create_cleans_up_when_the_global_commit_cannot_allocate` passes, and `fix_m1_b.rs` `f13_a_refused_create_leaves_nothing_and_does_not_poison` no longer exists (it is `f13_a_refused_create_leaves_nothing_and_poisons`, which passes). The repository README status row (line 29) also needs this verdict.
- **Test.** None; a documentation edit.

## Tests to add

Each line is a specification for another session to write.

1. `u7-migration-interrupted-at-every-mutation`: with a build that reads versions 1 and 2 and writes 2, migrate a session (and the global record) from a version-1 store, losing power plain and torn at every mutation of the migrating commit and of the recovery boot. Every recovery loads either the version-1 or the version-2 state, never "unavailable", and no generation is sealed twice.
2. `u7-inner-version-unknown-is-unavailable`: a global or hot record that opens but whose inner version byte is unknown makes that record unavailable (`Unavailable`, nothing destroyed, the same at the next boot), not `Parse` or lost.
3. `u7-downgrade-reads-current-global-record`: a global record written by the current build is decoded by the decoder of the previous layout version without `Parse`, or the layout change carries a new version byte that the older build reports as unavailable.
4. `u7-restored-key-slot-and-frame-is-refused`: after three commits, writing back the generation-1 key slot and frame (probe `u7_p4`) makes boot report the session as rolled back and load nothing. Needs an external counter or peer evidence by design; write it when one exists.
5. `u7-misread-slot-of-lost-session-survives-boot-step-3`: a boot through a medium whose ring reads alter the record-id bytes of session 0's only slot leaves that slot on the medium, and the next clean boot loads session 0 (probe `u7_p2` inverted).
6. `u7-exhausted-cold-counter-is-reported`: a cold counter with no next value puts the session in `BootReport::unavailable_sessions` (or another reported state) at boot, instead of a silent refusal at the first cold change.
7. `u7-unlisted-slots-do-not-block-the-boot-commit`: on a 2 x 1 ring holding the global key and one unlisted valid slot, the first boot succeeds and leaves only the global record's key (probe `u7_p7` inverted).
8. `u7-two-openings-under-one-key-is-lost`: both record slots of a session hold frames of the same generation that open under its one valid key to different plaintexts; boot reports the session lost, `load_session` returns `Lost`, and nothing of it is destroyed (kills mutant F4).
9. `u7-p15-cleanup-power-loss-at-every-mutation`: fail the create's global commit with `Io`, then lose power (plain and torn) at every mutation of the cleanup; after reboot and boot the new session's key and record slots are absent and the earlier sessions load.
10. `u7-replacing-calls-double-fault`: for `create_pending_beside`, `supersede`, `create_replacing` and `commit_secret_settings`, a second power loss at every mutation of the recovery boot leaves the old rows or the new one, and the R10 audit of `power_strong.rs` holds.
11. `u7-long-script-double-fault`: `power_strong.rs`'s second-fault run applied to `long_script` on the rings of geometry (8, 16) and (3, 4) (sectors, slots per sector).
12. `u7-oversized-record-poisons-and-reboot-loads-last`: a medium whose record slots refuse more than N bytes with `Io` after erasing the target slot; a commit of N + 1 bytes poisons the store, and after reboot the previous generation loads and no key is left behind.
13. `u7-key-slots-drop-wipes`: a compile-time or review check, not a runtime test, that `KeySlots` keeps a `Drop` that calls `wipe` (mutant E8).

## What this review did not cover

- `make conformance` as a whole, `cargo deny`, Miri, and the `fuzz/` targets. `make verify` ran once, at the end (below).
- Any device medium: whether a destroy destroys on ESP32-S3 flash, wear, timing, real torn-write patterns (§15, Phase 3).
- Freed memory, stack copies and the internals of `cairn-primitives`, `aes-gcm-siv` and `hkdf`: read, not measured.
- `cairn-core`'s use of the store beyond `node.rs:186-260` and `session/commit.rs:140-215`, `:320-330`: persist-before-release (M-08, M-09) was not re-checked here.
- The conformance suites against the mutants (each mutant was tested by the crate's own tests only).
- Whole-image rollback, shown by argument only (no probe copies a whole image).
- Side channels.
- The owner decisions R7-20, R7-21 and R7-34, which are still open. Their defaults were checked as built, not judged.

## make verify

Run once at the end, with the probe file in the tree: exit 0. 132 test binaries reported `ok`, `u7_review_probes` among them. `cargo deny`: advisories, bans, licences and sources ok. The `required_missing` lines in the log come from the fixtures of the Python script tests, which passed (328 tests); they are not the real manifest check, which followed and passed.
