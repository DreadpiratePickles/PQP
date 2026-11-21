# Milestone M2 review: core foundations and the message chain

**Verdict: FAIL**

Reviewed: `crates/cairn-core/src/{labels,error,profile,combine,frame,chain,skipped,codec}.rs` and the epoch-0 parts of `session.rs` (establish, reload, send, recv of DATA) at commit `257d329` (branch `claude/phase1-takeover-review`), against `docs/spec/cairn-wire-v0.3.md` §3, §4.2, §7.1 to §7.5, §12, §13 (M rows) and plan Task 10. Date 2026-11-21. The reviewer wrote none of the code. Nothing in the real tree was changed; all experiments ran in an isolated worktree checked out at `257d329`.

Why FAIL: six findings of severity "important" inside the unit (a specified mechanism that does not work, a reject that changes state, a missing cap, a missing normative step, key material left in freed memory, a halted session that still delivers) and a test suite that lets 11 of 22 security-relevant mutations through. One further finding outside the unit (a resync entry sealing two different plaintexts, R5) is recorded for the resync reviewer.

What held: the §7.2 derivation, entry layout and frame format match an independent derivation for 70 consecutive frames; commit-before-release held at every injected power-loss point on the DATA send and receive paths; no entry was reused after any reboot; the over-long frame check precedes lookup; a corrupted copy keeps the entry and costs no hashing.

## Commands and exit statuses

Run from the worktree root. `--offline` was added to every cargo command so that nothing could touch the network; otherwise the commands are the ones requested.

| Command | Exit |
|---|---|
| `cargo test -p cairn-core --locked --offline` (before any experiment file existed) | 0 (braid 2, decode_fuzz 1, epoch0 12, ratchet 7, resync 7 passed) |
| `cargo test --manifest-path conformance/Cargo.toml --locked --offline --test m2` | 0 (12 passed) |
| `cargo clippy -p cairn-core --all-targets --locked --offline -- -D warnings` | 0 |
| `cargo build -p cairn-core --target riscv32imac-unknown-none-elf --locked --offline` | 0 |
| `cargo test -p cairn-core --locked --offline --test review_m2` (reviewer's experiments, 22 tests) | 101 (9 passed, 13 failed; each failure is a finding below) |
| `cargo test -p cairn-core --locked --offline --release --test review_m2 e19` | 0 (the debug-build panic of F10 does not occur in release) |
| `cargo test --offline --manifest-path <scratchpad>/heapscan/Cargo.toml --test scan -- --nocapture` | 101 (F5) |
| `python3.11 <scratchpad>/mutate.py` (22 mutations, each restored) | 0; `git status --short` afterwards shows only the untracked `crates/cairn-core/tests/review_m2.rs` |

Not run: `make verify`, `cargo-deny` (not installed), the model, any other milestone's conformance target.

Experiment files (not committed, not in the real tree):
- `crates/cairn-core/tests/review_m2.rs` (copy: `<scratch>/m2review/review_m2.rs`)
- `<scratch>/heapscan/tests/scan.rs`
- Mutation output: `<scratch>/m2review/mutation_results.txt`. The runner script itself was overwritten by another reviewer's script of the same name in the shared scratchpad after my run had started; the table below states each mutation exactly.

Test helpers used in the reproductions: `pair()` builds an initiator and a responder from `S_0 = [0x5a; 32]`, each on its own `Store<MemMedium>`; `send`/`recv` call `Session::send`/`Session::recv` with `NoAudit`; `spec_entry(j, i)` derives `entry(j, i)` of the i2r chain from the spec text only (`Expand(S_0, "cairn/v1/chain/i2r")`, `"cairn/v1/chain/next"` j times, `"cairn/v1/msg" || u8(i)`, 48 bytes).

## Findings

### M2-F1 (important): skipped keys are stored but never looked up; a late frame from an earlier block is lost

- Where: `crates/cairn-core/src/session.rs:339-357` (the lookup uses `self.recv.tags()` only); `skipped.rs:36` `tags()` and `skipped.rs:62` `take()` have no caller in `src/`.
- Violates: §7.4 step 3 (spec line 575: the tag table is "every held entry (live chains, look-ahead and skipped)"); §7.5 "Skipped keys" (line 586). A side effect against R3: up to 64 unused keys per contact are kept in RAM and written to the hot record on every commit with no path that can ever use or erase them except eviction.
- Reproduction (`e1_late_frame_opens_with_a_skipped_key`): send 33 frames; deliver frame 5, frame 0, then frame 32 (entry (1,0), which moves b to 1), then frame 1.
  ```rust
  assert_eq!(recv(&mut r, &mut sr, &frames[32]).unwrap(), Some(vec![33]));
  assert_eq!(recv(&mut r, &mut sr, &frames[1]).unwrap(), Some(vec![2]));
  ```
  Observed: `left: None, right: Some([2])`.
- Fix direction: include skipped tags in the candidate set (bounded to 4 in total, in a fixed table order), take the entry out of `Skipped` on use, and commit before delivery as for a chain entry. Add a test that a used skipped entry cannot open a second frame.

### M2-F2 (important): a frame with an unknown tag changes session state (M-03 must change nothing)

- Where: `session.rs:360-365`. On `M03` with `next_recv` present, `self.recv` and `self.next_recv` are swapped and the lookup is retried; when the retry also fails, the function returns `Ok(None)` at `session.rs:366-368` and leaves the two chains swapped.
- Violates: §1 "Reject" (line 23: change no state); §13 M-03 "State change: None" (line 1028); R9. The trigger needs no key: any frame from a stranger while this party holds a second receive chain (a proposer, §9.1).
- Reproduction (`e9_unknown_tag_frame_changes_no_state`): an initiator that has sent its proposal (33 frames) receives the peer's genuine epoch-0 RESYNC for block 1. Control run: `Ok(None)` (accepted). Second run, identical except that one 30-byte frame `[0x01; 30]` is received first (it returns `Ok(None)`): the same genuine RESYNC now returns `Err(Reject(M07))`.
  Observed: `left: Err(Reject(M07)), right: Ok(None)`.
  The same swap also flips `self.recv.epoch()`, which `take_resync` reports as `ack_epoch` (`session.rs:249`), and decides which chain `encode_hot` writes at the next commit.
- Fix direction: look up in both chains without moving them; mutate only after an AEAD success. The swap lines were added by the ratchet branch, so the ratchet reviewer should see this too.

### M2-F3 (important): the send cap is not applied to user frames

- Where: `session.rs:261-320` (`Session::send` never calls `control.may_enter`; the only caller is `take_resync`, `session.rs:238`). `CoreError::Capped` (`error.rs:178`) is never returned anywhere in `src/`.
- Violates: §7.3 step 1 (line 566); §7.6 "Send cap" (line 603: "MUST NOT enter a block j >= A + 240 for a user frame"); §13 M-10 (line 1035). Consequence stated by the spec itself (line 607, claims 1 and 2): past the cap a sender leaves the receiver's resync window.
- Reproduction (`e3_send_cap_stops_user_frames_at_block_240`): a sender that never hears from its peer calls `send` 7,681 times.
  Observed: all 7,681 succeed (`left: 7681, right: 7680`); frame 7,681 is entry (240, 0).
- Fix direction: check the cap before the lease commit in `send`, return `Capped` (or `Reject(M10)`) with no state change. This overlaps the resync milestone; the M-10 row is a Task 10 unit.

### M2-F4 (important): `send_lease` is written before entering block 0 only, not before later blocks

- Where: `session.rs:290-293` writes the lease only when `!self.send.entered()`. After the 32nd entry of a block `entered` is still true, so the next `send` skips that write and `SendChain::next_entry` (`chain.rs:161-166`) enters the new block in RAM. `crates/cairn-core/README.md` states the opposite ("Entering a block commits `send_lease = j + 1` before the block's entries are derived").
- Violates: §7.3 step 2 (line 567: "first write `send_lease = j + 1` to the store"); Task 10 unit `m2-lease-written-before-block`.
- Reproduction (`e2_lease_is_written_before_every_block_not_only_the_first`): count hot-record writes per send. First frame of block 0: 2. First frame of block 1 (33rd send): observed 1, required 2.
- Impact, as measured: none on R5 in these experiments. Because the whole hot record is committed before the frame is returned, the power-loss sweep `e13_send_power_loss_never_reuses_an_entry` (5 warm-up lengths x 12 failure points x torn/clean) found no reused entry. What is missing is the spec's "second barrier".
- Fix direction: decide block entry before deriving (when the current block has no entries left), commit the lease, then derive. The existing test `first_send_of_a_block_commits_the_lease_first` checks block 0 only.

### M2-F5 (important): message keys are left in freed heap memory on every commit

- Where: `session.rs:583-596` (`commit` drops the `hot` buffer unwiped); `codec.rs:126-168` (`encode_hot` grows a plain `Vec<u8>`, so each reallocation frees a partial copy; `send.export_entries()` at `codec.rs:145`, `entry.to_bytes()` at `codec.rs:157` and `skipped.export()` at `codec.rs:160` return plain copies that are never wiped); `session.rs:100-112` (`establish` drops `hot` and `cold`, the latter holding `RK_0` and both RSKs); `chain.rs:138-140`, `skipped.rs:55-60`.
- Violates: plan Global Constraints ("Secrets are held in `SecretBytes` or a type that zeroizes on drop"); §7.2 "Each entry is erased when used" (line 561, R3); §7.7 "M1 erasures" (line 612: full state, which includes RAM, never contains a used entry).
- Reproduction (`heapscan/tests/scan.rs`): a global allocator that, at each `dealloc`, searches the block being freed for the first 16 bytes of the key of entry (0,1). One `Session::send` of frame 0:
  ```
  send 0 (key not yet used):   7 blocks, sizes [188, 376, 752, 1504, 3008, 1488, 6016]
  ```
  Five are the doubling steps of the `encode_hot` buffer, 1488 is `export_entries` (31 x 48), 6016 is the final buffer. They are freed, not wiped, before entry (0,1) is used by the next send. Whether the allocator later overwrites them was not measured.
- Also by reading, not measured: `Vec::remove(0)` in `chain.rs:167` shifts entries down and leaves a bitwise copy of the last entry in the vector's spare capacity; `SecretBytes::new(*x.expose())` (`chain.rs:356`, `chain.rs:375`, `session.rs:70-77`, `session.rs:133-138`, `session.rs:180`) is a hand-made clone through an unwiped stack temporary.
- Fix direction: build records in a zeroize-on-drop buffer with the final capacity reserved up front (`epoch0_hot_bound()` exists for this), write entries straight from the `Entry` into it, wipe before free. Keep the allocator test as a regression test outside the `forbid(unsafe_code)` workspace.

### M2-F6 (important): a Halted session still accepts frames and delivers bodies

- Where: `session.rs:322-331`. `recv` has no status check; `send` and `take_resync` have one.
- Violates: §10.3 (line 894: "no frame is sent or accepted"); §9.2 row "Halted | any | Reject" (line 755).
- Reproduction (`e8_halted_session_accepts_nothing`): `r.set_status(SessionStatus::Halted)`, then `recv` of a genuine frame returns `Ok(Some(body))`.
- Note: the plan places `m7-halted-session-sends-and-accepts-nothing` in Task 15 (the node), and `node.rs` is an 11-line stub. The session already owns the status and enforces it on send, so receive is inconsistent now; a Lost session behaves the same way.

### M2-F7 (minor): M-05 cannot occur through the session, and the entry is kept

- Where: `session.rs:333-335` routes type 0x05 to the resync window only, and other types to message entries only; `session.rs:373-377` is dead for every input.
- Violates: §7.4 step 5 (line 577) and M-05 "Drop, entry erased" (line 1030).
- Reproduction (`e6_...`): a type-0x05 frame sealed under message entry (0,0) returns `Ok(None)`, and the later genuine DATA frame under the same entry is delivered. Observed `(Ok(None), Some([120]))`, required `(Err(Reject(M05)), None)`.
- Impact: only a holder of the entry can make such a frame, so this is a divergence from the table, not an attack. The existing test `source_mismatch_is_m05_and_bad_plaintext_is_m06` checks the helper `source_fits` only.

### M2-F8 (minor): unknown type is checked after the lookup; the trial count is not the number of AEAD operations

- Where: `session.rs:332` emits `TagLookup` and `session.rs:341-355` builds candidates and emits `AeadTrial` before `open_frame` checks the type (`frame.rs:264`). `session.rs:353-355` emits one `AeadTrial` per candidate up to 4, whether or not a trial happens.
- Violates: §7.4 step order 2 then 3 (lines 574-575).
- Reproduction (`e7_...`): a 21-byte frame of type 0x09 with a held tag gives `(lookups, trials) = (1, 1)`; required `(0, 0)`. No AEAD is actually run (`open_frame` returns M-02 first), so the cost is one 64-entry scan and a wrong count.

### M2-F9 (minor): the audit hook reports the wrong block and never reports a seal or an open

- Where: `session.rs:294-303` reads `position()` before `next_entry()` moves to the new block; `Sealed`, `Opened` and `RecordSealed` (`audit.rs:9-34`) are never emitted in `src/`; `session.rs:304` and `session.rs:318` compute and discard the counter.
- Reproduction (`e2b_...`): 65 sends report `BlockEntered` blocks `[0, 0, 1]`; required `[0, 1, 2]`.
- Impact: Task 17's invariant checker (no key, tag or counter reuse) is meant to read these events and would see nothing.

### M2-F10 (minor): `decode_hot` accepts malformed records; one such record panics later in debug builds

- Where: `codec.rs:176-222`. Trailing bytes are ignored; `entered` is `== 1` (`codec.rs:184`), so 2 to 255 mean false; entry counts up to 255 are accepted where 32 is the maximum; `stored_index` values, `index`, `b` and `lease` are unchecked. `RecvChain::restored` (`chain.rs:224`) is public and accepts `stored` and `stored_index` of different lengths, which `peek` (`chain.rs:310`) would index out of bounds.
- Violates: §13 S-02 (line 1069); R9 for the panic.
- Reproduction (`e10_...`): a valid record with one byte appended, and one with the flag set to 2, both decode: observed `(true, true)`. (`e19_...`): a record whose receive block is `0xFFFFFFFF` decodes, and the next `take` of a look-ahead entry panics at `chain.rs:349:31`, "attempt to add with overflow", in a debug build; the release build wraps silently.
- Reach: only a record that opened under its wrapping key, so this needs a store bug or a holder of the key.

### M2-F11 (minor): eviction is not oldest-first when the new entry is the oldest

- Where: `skipped.rs:44-53` evicts among the 64 held entries, then inserts the new one.
- Violates: §7.5 (line 586: "when a 65th would be kept, the entry with the lowest counter in the oldest epoch is erased ... oldest-first eviction"). The text can be read either way; the stated reason supports the reading used here.
- Reproduction (`e16_...`): 64 entries of epoch 1, then one of epoch 0: the epoch-0 entry is kept and (1, 0) is erased. Observed `(1, false)`, expected `(0, true)`. The existing test `skipped_evicts_lowest_counter_of_oldest_epoch` pins the observed behaviour, so it needs a ruling before any change.

### M2-F12 (minor): the "count" of M-04 and M-06 does not exist

- Where: `session.rs:366-368`, `session.rs:380-384`. No per-contact counter is kept.
- Violates: §13 M-04 "Reject, silent, count" and M-06 "Drop, count" (lines 1029, 1031; "Count" defined at line 1022). By reading; `grep -n count crates/cairn-core/src/session.rs` shows only the discarded send counter.

### M2-F13 (minor): fast-link writer and reader disagree; reader allocates per frame

- Where: `frame.rs:289-295` writes a zero-length record; `frame.rs:304-306` rejects one. `frame.rs:300-311` grows a `Vec` by one slot per record in the input (one per 3 input bytes at worst).
- Reproduction (`e12_...`): `fast_link_record(b"")` is `Ok`, `split_fast_link(&[0, 0])` is `Err`. A record shorter than 21 bytes passes the splitter and is rejected later as M-01, which is acceptable.

### M2-F14 (minor): raw keys are reachable through the public API, and one comparison of a secret is not constant-time

- Where: `Entry::to_bytes` (`frame.rs:88`), `SendChain::export_entries` and `pending_key` (`chain.rs:138`, `chain.rs:142`), `RecvChain::stored_parts` (`chain.rs:413`), `Skipped::export` (`skipped.rs:55`) are `pub`; `SendChain::holds_block_key` (`chain.rs:130-132`) compares a block key with `==` on arrays. `Plain` (`frame.rs:120`) derives `Clone` and `Debug` over the user's message body.
- Violates: plan Global Constraints (secrets never `Clone`, compared in constant time). By reading. Narrow these to `pub(crate)`; tag comparisons (`frame.rs:270`, `session.rs:342`) are on public values and are fine.

### M2-F15 (minor): `jump_to` refuses a distance the window admits

- Where: `chain.rs:370-373` rejects `block - b > 255`; §7.6 holds resync tags up to `b + 256` (line 604). An honest sender stays at or below `A + 255` (line 603), so this is unreachable between correct parties. By reading; for the resync reviewer.

### M2-F16 (important): the tests do not constrain the implementation

- Mutation result: 11 of 22 mutations pass every existing test (table below), among them "frame released although the commit failed", "body delivered although the commit failed", "five AEAD candidates", swapped chain labels and "lease resume removed".
- Vacuous or wrong tests:
  - `epoch0.rs` `four_failed_candidates_keep_their_tags`: asserts `entries[0].tag() == refs[0].tag()` where `refs[0]` is `&entries[0]`; has exactly four candidates, so it cannot see a fifth trial.
  - `epoch0.rs` `lookahead_holds_two_blocks_and_unauthenticated_does_not_hash`: processes no frame; it checks that calling `tags()` does not hash.
  - `epoch0.rs` `commit_failure_does_not_return_the_frame`: fails only the first store mutation (the lease commit).
  - `epoch0.rs` `first_send_of_a_block_commits_the_lease_first`: block 0 only (F4).
  - `conformance/tests/m2.rs` `m2_block_derivation_and_erasure`: derives nothing independently; it checks that the held key differs from `BK_0` and that `send_lease() == 1`.
  - `m2_counter_maximum_and_skipped_cap`: compares `MAX_BLOCK` with the literal `1 << 19`, not with the spec; never reaches the limit.
  - `m2_profiles_equal_tables`: allowances are compared with literals typed in the test; only Meshtastic's are looked for in the spec text.
  - `m2_combine_rejects`: two of the three §4.2 reject cases.
- Constants with no test that parses the spec: frame type codes 0x01 to 0x05; entry layout 32/12/4; 32 entries per block; 2^19; the 4-candidate limit; M-06 lengths 33, 38, 17 and 2 as enforced by `Plain::parse`; Reticulum's largest frame 465 and chunk payload 249; MeshCore, Reticulum and fast-link allowances; pacing 900 ms and burst 4; the 255-block jump. I read each against the spec (lines 52-55, 494-498, 547, 554-556, 560, 576, 992-995, 1031) and found the code values correct.
- Process: there is no `stages/02_build/loop/m2/` checklist and no `m2_oracle_review.md`; `conformance/tests/m2.rs` arrived in the same change as the implementation (`git diff --stat origin/cursor/phase1-store-a4a5..origin/cursor/phase1-message-chain-a4a5`), so plan Steps A to C (oracle written and reviewed by someone other than the implementer) did not happen for this milestone.

### M2-X1 (critical, outside this unit, for the resync reviewer): one resync entry seals two different plaintexts

- Where: `session.rs:208-259`. `take_resync` at a block start announces the current block again on every call until a message frame enters it, each time under `resync_entry(announce)`.
- Violates: R5; §7.6 (line 600: "Each resync entry is therefore used for at most one plaintext").
- Reproduction (`e14_resync_entry_is_not_used_for_two_plaintexts`): `take_resync` (frame A, block 1); receive a genuine flagged RESYNC from the peer announcing block 5 (moves b, sets the reply rule); `take_resync` again (frame B). A and B carry the same tag and differ in ciphertext: the same key and nonce over two plaintexts. AES-GCM-SIV limits what that leaks; the requirement is still broken.

## Mutation table

Each mutation was applied alone, the existing tests were run (`cargo test -p cairn-core --locked --offline --test epoch0 --test decode_fuzz --test ratchet --test resync --test braid` and the conformance `m2` target), and the file was restored. "Caught" names the failing existing test.

| # | Mutation | Existing tests |
|---|---|---|
| 1 | `chain.rs` `take_stored` returns a copy and keeps the entry (used receive entry not erased) | caught: `data_roundtrip_and_replay_finds_no_tag` |
| 2 | `chain.rs` `next_entry` returns a copy of `entries[0]` (sender reuses an entry) | caught only by the M4 test `session_proposes_on_the_33rd_frame_and_the_peer_reads_it`; no M2 test |
| 3 | `session.rs:317` result of the post-seal commit ignored (release before commit) | **missed** |
| 4 | `session.rs:393` result of the pre-delivery commit ignored (deliver before commit) | **missed** |
| 5 | `frame.rs:273` `tried == 4` to `tried == 5` | **missed** |
| 6 | `skipped.rs:45` `>=` to `>` (65 kept) | caught: `skipped_evicts_...`, `m2_counter_maximum_and_skipped_cap` |
| 7 | `chain.rs` entries derived with `cairn/v1/chain/next`, next block key with `cairn/v1/msg` | **missed** |
| 8 | `session.rs:329` over-long check removed | caught: `overlong_frame_is_rejected_before_lookup` |
| 9 | `frame.rs:202` CHUNK minimum 38 to 1 | **missed** |
| 10 | `chain.rs:149` `>= MAX_BLOCK` to `> MAX_BLOCK` | **missed** |
| 11 | `session.rs:292` lease pre-commit removed | caught: `first_send_of_a_block_commits_the_lease_first` |
| 12 | `session.rs:381` M-06 drop no longer erases the entry | **missed** |
| 13 | `skipped.rs:77` evict highest counter | caught: `skipped_evicts_...` |
| 14 | `frame.rs` codes of DATA and DATA_RK swapped | caught only by the M4 test; no M2 test |
| 15 | `chain.rs:17` 32 to 31 entries per block | caught: `lookahead_holds_two_blocks_...` (literal 64) |
| 16 | `frame.rs:261` minimum length 21 to 5 | caught: `m2_s13_m_01` |
| 17 | `session.rs:124-126` lease resume on reload removed | **missed** |
| 18 | `frame.rs:218` RESYNC flags check removed | **missed** |
| 19 | `combine.rs:41` suite byte left out of IKM | caught: `m2_combine_layout` |
| 20 | `combine.rs:35` empty secret accepted | caught: `m2_combine_rejects` |
| 21 | `profile.rs` MeshCore 40% allowance (22, 22) to (21, 22) | **missed** |
| 22 | `profile.rs` Reticulum largest frame 465 to 500 | **missed** |

11 missed, 11 caught (2 of those only by a later milestone's test). The reviewer's own experiments catch 2, 3, 4, 7, 14 and 15 as well (`e0`, `e13`, `e13b`, `e13c`); 5, 9, 10, 12, 17, 18, 21 and 22 remain uncaught by anything that existed during the mutation run (`e17` and `e18` were written afterwards and were not re-run against 10 and 17).

## Coverage against Task 10's units

| Unit | Existing test | State |
|---|---|---|
| M-01 | `m2_s13_m_01` (helper), session path by `e4` | covered |
| M-02 | `m2_s13_m_02` (helper) | covered at the helper; order wrong in the session (F8) |
| M-03 | none; replay case in `data_roundtrip_and_replay_finds_no_tag` | "no state change" untested and false (F2) |
| M-04 | `four_failed_candidates_keep_their_tags` | vacuous; limit untested; no count (F12, F16) |
| M-05 | helper only | unreachable in the session (F7) |
| M-06 | two `Plain::parse` cases | CHUNK, DATA_RK, RESYNC cases and "entry erased" untested (mutations 9, 12, 18) |
| M-08 | `commit_failure_does_not_return_the_frame` | first failure point only (mutation 3); holds at every point in `e13c` |
| M-09 | none | none (mutation 4); holds in `e13b` |
| M-10 | `pending_session_refuses_to_send` | Pending only; Halted, counter limit and send cap untested; cap missing (F3) |
| `m2-labels-equal-registry` | yes | covered, parses the spec |
| `m2-failure-ids-equal-table` | yes | covered, parses the spec |
| `m2-profiles-equal-tables` | partial | only five values are read from the spec: largest frame of Meshtastic, MeshCore and fast link, chunk payload of Meshtastic and MeshCore (mutations 21, 22) |
| `m2-frame-overhead` | yes | covered |
| `m2-combine-layout` | yes | covered |
| `m2-combine-rejects` | partial | 2 of 3 cases |
| codec unit per plaintext frame | `m2_plaintext_codecs` | DATA and DATA_RK round trip only; CHUNK, ACK, RESYNC not exercised |
| `m2-fast-link-record` | yes | covered; F13 |
| `m2-block-derivation` | name only | no derivation checked (mutation 7); correct by `e0` |
| `m2-block-key-erased-on-entry` | yes | weak (key replaced, not shown wiped) |
| `m2-entry-erased-when-used` | none for send; replay test for receive | F5 |
| `m2-counter-maximum` | literal compare | limit never reached (mutation 10); correct by `e18` |
| `m2-lease-written-before-block` | block 0 only | F4 |
| `m2-commit-before-transmit` | first failure point | mutation 3 |
| `m2-four-candidates-then-reject-keeps-entries` | vacuous | mutation 5 |
| `m2-commit-before-deliver` | none | mutation 4 |
| `m2-lookahead-two-blocks` | count of 64 tags | no frame from block b+1 accepted in any M2 test |
| `m2-jump-cap-no-hashing-on-unauthenticated` | vacuous | holds by `e4` |
| `m2-skipped-cap-and-eviction-order` | yes | covered; order disputed (F11) |
| `m2-stored-versus-derived` | none | none |
| `m2-lease-resume-skips-rest-of-block` | none | none (mutation 17); correct by `e17` |
| `m2-replayed-frame-finds-no-tag` | yes | covered for one frame |
| `m2-overlong-frame-rejected-before-lookup` | yes | covered; the "no allocation proportional to input" half is true by reading (`session.rs:329` returns before any allocation) |
| codec size test for the §8 bound | none | `epoch0_hot_bound()` (`codec.rs:24`) has no caller |

## What I did not check

- `make verify`, licences (`cargo-deny` not installed), the symbolic model, and every other milestone's tests.
- Resync (§7.6), the ratchet (§9) and the Braid (§10) beyond the three places where they cross the DATA path (F2, F15, X1). In particular the session persists no resync or ratchet state in the hot record; I did not assess that.
- `cairn-store` and `cairn-primitives` internals (the AEAD, HKDF and the store's own buffer hygiene were taken as given).
- Timing side channels by measurement; constant-time claims are by reading only.
- Stack residue and whether freed heap blocks are later overwritten (F5 shows blocks freed with the key present, nothing more).
- The node level of §7.4 (tag table as a union over all contacts) and Pending-to-Paired promotion: `node.rs` is a stub.
- Power-loss injection on `take_resync` and on any path with a ratchet; the sweeps cover epoch-0 DATA send and receive only.
- The fuzz targets named in `tests/decode_fuzz.rs` (`fuzz/fuzz_targets/frame_decode.rs`) were not run; the host test feeds inputs of 0 to 47 bytes only.
- A re-run of mutations 10 and 17 against the experiments written after the mutation run.
