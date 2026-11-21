# M5 review: ML-KEM Braid over the chunker (specification §10, §11; failure rows B-01 to B-05, C-01 to C-08)

**Verdict: FAIL**

The authenticator arithmetic is right and the three halting checks (B-02, B-03, B-04) work in the machine. The state machine is not the §10.3 machine: it completes exactly one epoch, only when no chunk is lost and chunks arrive in order, and it accepts chunks and ACKs of any epoch in any state. Five findings are critical, eleven important, six minor. Roughly a third of Task 13 is built; the gap list at the end is ordered for the next implementer.

- Reviewed: commit `257d329` (`claude/phase1-takeover-review`), change `git diff origin/cursor/phase1-ratchet-a4a5..origin/cursor/phase1-braid-a4a5` (9 files, 681 insertions). Files: `crates/cairn-core/src/braid.rs`, `crates/cairn-core/src/braid_machine.rs`, `crates/cairn-core/tests/braid.rs`; `session.rs` and `codec.rs` contain no Braid code.
- Reviewer: a separate session from the builder, in an isolated worktree checked out at `257d329`. Nothing in the real tree was changed. Date 2026-11-21.
- Upstream text: Signal's ML-KEM Braid specification page, fetched 2026-11-21 14:50 UTC from <https://signal.org/docs/specifications/mlkembraid/> ("Revision 1, 2025-02-21, Last Updated: 2025-09-26"). SHA-256 of the page bytes as fetched: `3e3b449b1a7c463663ccaaa70cde62db5423b19a8adc6506f0441b9137235938` (76,498 bytes; the frozen specification already notes that the bytes vary between fetches). SHA-256 of the text after the steps the frozen specification gives (line 7): `5b269c0508ba60edfe078c8749b916abbab4b2f9dcd0618da2af9343012c60de`. This does **not** equal the value recorded there (`a6830a9c…e5b1`); I did not find out why (same revision line; my tag-stripping expression may differ from the one used then, or the page text changed). No Signal source code was read.

## Commands and exit statuses

All run in the reviewer's worktree at `257d329`, before any experiment file was added.

| Command | Exit | Result |
|---|---|---|
| `cargo test -p cairn-core --locked` | 0 | 29 tests pass (braid 2, decode_fuzz 1, epoch0 12, ratchet 7, resync 7) |
| `cargo test -p cairn-primitives --locked` | 0 | pass |
| `cargo clippy -p cairn-core --all-targets --locked -- -D warnings` | 0 | clean |
| `cargo build -p cairn-core --target riscv32imac-unknown-none-elf --locked` | 0 | builds (compile only) |
| `cargo test -p cairn-core --locked --test m5_review_experiments` (reviewer's experiments, appendix A) | 101 | 7 pass, 19 fail; each failure is the reproduction of a finding below |

`cargo-deny` and ProVerif are not installed and were not run. `make verify` and `make conformance` were not run (there is no `conformance/tests/m5`).

## What holds (checked, with evidence)

- **KDF_AUTH, KDF_OK, MacHdr, MacCt** (`braid.rs:21-24`, `66-128`) match the Braid text §2.2 and §2.4 and Cairn §10.1: info `PROTOCOL_INFO || ":Authenticator Update" || epoch`, salt = root key, input = update key, 64 bytes split root then MAC key; `KDF_OK` with a 32-byte zero salt and `":SCKA Key"`; MAC message `PROTOCOL_INFO || ":ekheader" | ":ciphertext" || epoch || body`; epoch 8 bytes big-endian; `PROTOCOL_INFO` is the §3 label (`labels.rs:30`, spec line 97). Evidence: experiment `e19` prints four values from the Rust code; an independent Python 3.11 recomputation (`hmac`, `hashlib`, written from the fetched text) gives the same four values (`HDR1 513a57d6…`, `CT1 3d7d5b2c…`, `OK 5d8084ec…`, `HDR2 5768fd87…`).
- **Constant-time MAC verification**: `verify_msg` calls `hmac_sha256_verify` (`cairn-primitives/src/kdf.rs:84-96`), which compares with `subtle::ConstantTimeEq`. By reading.
- **Deviation 5 (update into a temporary)**: `braid_machine.rs:271-280` updates a copy and assigns it to `self.auth` only after `verify_ct` passes. By reading; no test can currently tell the difference (mutation M3).
- **B-02, B-03, B-04 in the machine**: a modified header MAC, EK vector, CT2 MAC or ct2 gives `Halt(B-02 / B-03 / B-04)`, pushes no key, and later events return a halt (`e14`, `e14b`, `e14c`, `e14d` pass).
- **Erasure at transition 5 and Encaps2**: `self.dk.take()` (`:268`) and `self.encaps.take()` (`:359`) move the secrets into locals that are wiped on drop (`SecretBytes::drop`). By reading; untested (mutations M6, M13).
- **No `Clone`, `Copy` or `Debug` on a secret type**: `Authenticator` and `Braid` derive nothing; `DecapsKey`, `EncapsState` and `SecretBytes` print no contents. `CoreError` values produced here carry only a failure id.
- **Object ids and object lengths** (§10.2): ids `(epoch mod 2^14) * 4 + kind`; `object_len` 96, 960, 1152, 160; data-chunk counts 1, 5, 6, 1 at P = 206 (`e17` passes).
- **Header is the library's `pk1`** with the revision-6 hash order: `keygen_derand` returns the library's header; `cairn-primitives/tests/phase1_kat.rs:155-157` asserts `hek = SHA3-256(vector || seed)` and not the other order over the ACVP cases; the machine sends that header unchanged (`braid_machine.rs:127-131`).
- **No panic** in 40 rounds of 400 structured-random chunks and ACKs across six machine stages, including epoch `u64::MAX` (`e13` passes). This is a smoke test, not a proof.

## Findings

Reproductions are tests in appendix A, run with `cargo test -p cairn-core --locked --test m5_review_experiments <name>`; each asserts what the specification requires and fails on the code under review. Line numbers are in `crates/cairn-core/src/braid_machine.rs` unless a file is named.

### Critical

**M5-F1. The role never returns to ek sender; the second epoch cannot complete.**
`:207-214`. Transition 13 sets `phase = KeysUnsampled` but leaves `ek_sender = false`. That party then generates keys and sends HDR, but `on_first_chunk` (`:219`) and `on_complete` (`:244`) still treat it as the ek receiver, so the incoming CT1 never starts EK and is never stored. Violates §10.1 ("roles then alternate every epoch"), the ek-sending table of §10.3, R4 (healing stops after epoch 1). Reproduction: `e01_two_epochs_alternate_roles` — after epoch 2 the queues hold (2, 1) keys, not (2, 2); the peer is left with an unconfirmed key that can never be confirmed. Fix direction: derive the role from the state (the ek-sending states are a different set from the ek-receiving states) instead of a separate flag, and add the plan's `m5-two-epochs-alternate-roles` test.

**M5-F2. Only the k data chunks are ever sent; one lost chunk stalls the epoch for good.**
`:149-151` (`if self.sent >= chunker.k() { return Ok(Vec::new()) }`). Violates §10.5 ("data chunks, then parity chunks, continuing until the object is acknowledged … after index 254 emission restarts at index 0"), R6 and R7. The erasure code is unused on the sending side. Reproduction: `e02_one_lost_chunk_is_recovered_by_parity` — with one CT1 chunk dropped the sender offers 5 chunks and stops. Fix direction: emit by `Chunker::chunk_at(index)` with an index that wraps after 254, stopped only by the §10.3 events and the allowance.

**M5-F3. A chunk is pushed to the reassembler and acted on whatever its epoch, kind and the current state.**
`:173-186`, `:256-263`, `:302`, `:314-327`. The epoch in `object_id` is never compared with `self.epoch`; only `object_id % 4` is used. No state guards the completion handlers. Violates §11 binding item 2 ("only if the §10 state expects that object and has not completed it … Any other chunk is dropped (B-01) without being pushed"), every "Other → Drop" row of §10.3, B-01, C-06. Reproductions:
- `e07_ct1_of_wrong_epoch_is_not_accepted`: a 960-byte object under the id of CT1(7) is stored as ct1 of epoch 1 and ACKed (`ack(6)`).
- `e07b_keys_unsampled_drops_everything`: before DUE, a CT1 object is accepted, ACKed, and the state becomes Ct1Received.
- `e16_hdr_object_in_ct1_sampled_is_dropped_not_halted`: an authentic header object arriving in Ct1Sampled is verified under the already-updated authenticator and halts the session with B-02. (After a reboot, when the in-memory completed set is empty, an honest duplicate HDR chunk would do the same.)
- `e18_wrong_object_len_for_kind_is_rejected_before_storage`: a "CT1" chunk declaring `object_len` 400 is stored (`Ok([])`), not rejected as C-06.
- By reading: a CT2 first chunk in HeaderSent stops EK emission (`:225-229`); a completed EK object sets `EkReceivedCt1Sampled` from any state (`:326`); `self.ct1` is never cleared, so a CT2 that completes before CT1 is decapsulated with the previous epoch's ct1 and halts with B-04 instead of being dropped.

Fix direction: before any push, decode `(epoch, kind)`, apply the C-01 to C-06 checks, and route through one match on `(state, kind, epoch == e or e-1)` that yields C / C* / Late / Other exactly as the two tables say.

**M5-F4. An ACK is accepted whatever its epoch; a stale ACK marks a key confirmed and advances the epoch.**
`:198-215`. Only `object_id % 4` is examined. Violates B-01 and §10.4 ("confirmed … when it receives A(CT2,e) or ABS(e)"; "Only a confirmed key may be named by a proposal"). Reproductions: `e06_ack_ct2_of_wrong_epoch_does_not_confirm` (ACK of CT2(999) confirms K_pq(1) and moves to KeysUnsampled); `e06b_ack_ct1_of_wrong_epoch_does_not_stop_ct1` (ACK of CT1(999) stops CT1 emission). Consequence: an authentic ACK of an earlier epoch that the network delivers late makes the ek receiver stop sending CT2 and treat a key as confirmed that the peer does not hold; a later proposal that absorbs it meets an empty queue on the peer, which is R-02 (session halted). Fix direction: require `object_id == object_id(self.epoch, kind)` (and the e-1 cases the tables name); drop everything else.

**M5-F5. Late chunks are never re-acknowledged and ABS(e) does not exist; one lost ACK deadlocks the epoch.**
`:179-185` (a late chunk goes to the reassembler, whose completed set swallows it), no `Absorbed` event anywhere. Violates the rows Ct1Received/Late(CT1,e), NoHeaderReceived/Late(CT2,e-1), HeaderReceived/Late(CT2,e-1), Ct2Sampled/ABS(e), C-08, §11 item 2 ("never pushed"). Reproductions: `e09_late_ct1_chunk_is_reacked` (expected `[6]`, got `[]`), `e09b_late_ct2_chunk_is_reacked` (expected `[7]`, got `[]`). Late detection also rests on the reassembler's 16-entry in-memory set, which §11 item 5 says is not the authority. Fix direction: decide Late from the §10 state (object of e already stored, or CT2 of e-1 in the two receiver states), re-ACK without pushing, and add the `Absorbed { epoch }` event.

### Important

**M5-F6. Transitions 2 and 4 fire only on chunk index 0, and fire before the chunk is validated.**
`:176-178`, `:218-235`. (a) If index 0 of CT1 is lost and the object completes from other chunks, HDR is never stopped and EK never starts: `e04_ct1_without_index_0_still_starts_ek` (CT1 completes and is ACKed from indices 1 to 5, then the ek sender offers 0 chunks). (b) A malformed chunk that the reassembler rejects has already changed the state: `e05_rejected_chunk_changes_no_state` (a 6-byte "CT1 index 0" chunk returns `Reject`, and the sender now emits EK, ids `[5,5,5,5,5,5]`). Violates the KeysSampled C(CT1,e) and Ct1Received C(CT2,e) rows and R9 (a rejected input changes nothing). Fix direction: take transition 2 or 4 on the first *accepted* chunk of the expected object, after validation.

**M5-F7. B-05 is not implemented: the epoch saturates and is reused.**
`:209`, `:286` (`saturating_add(1)`). Violates §10.1 ("halts the session before it would wrap") and B-05. Reproduction: `e10_epoch_wrap_halts` — an epoch at `u64::MAX` completes, then the next DUE emits a HDR again under id 65532 and epoch `u64::MAX`: the authenticator, `KDF_OK` and object ids are reused. Fix direction: `checked_add`; on `None`, Halt(B-05) and no key generation.

**M5-F8. Transition 7 runs when the header completes, not at SLOT; without an RNG the receiver is stuck in HeaderReceived for ever.**
`:312`, `:331-338`. `start_ct1` is called from the chunk handler; with `rng == None` it returns silently and nothing else ever calls it (`slot()` has no RNG parameter). An RNG failure (`draw` error at `:340`) leaves the same dead end. No error is shown in either case; `due` with `rng == None` is also silent (`:123-125`). Violates the HeaderReceived/SLOT rows (both guards) and KeysUnsampled/DUE "RNG test failed → Show error". Reproduction: `e11_header_received_without_rng_can_still_progress`. Fix direction: one `on_event` with `Slot` taking the checked RNG; a `ShowError` effect; HeaderReceived stays retryable.

**M5-F9. The absorb-queue ruling of 2026-11-20 is not implemented.**
`:138` (`let _ = queue;`), `:344-347`, `:280-283`. (a) DUE starts an epoch while two keys are unabsorbed: `e12_no_new_epoch_at_queue_length_two` (`decisions.md:286` and `:298`, "Task 13 must not start a Braid epoch at length two"). (b) A third key returns `Err(CoreError::Halted)` but the Braid is not Halted and keeps working: `e12b_third_key_halts_and_stays_halted` (`slot()` returns `[]`, not a halt). (c) In both places the authenticator is already updated (and at transition 5 the decapsulation key already consumed) before the push fails, so the error leaves a half-applied transition. Fix direction: check the queue length before KeyGen and before Encaps1/Decaps; on a third key set Halted first and change nothing else.

**M5-F10. The chunk payload length rule of §11 is not applied: HDR and CT2 are padded to P.**
`:376-378` passes the raw `payload_len`. Violates §11 ("payload length `min(P, max(32, object_len))` … small objects (HDR at 96 bytes, CT2 at 160) go as a single short chunk"). Reproductions: `e03_hdr_chunk_payload_is_96_bytes` (206, expected 96), `e17b_ct2_chunk_payload_is_160_bytes` (206, expected 160). On Meshtastic that is 110 + 46 extra bytes of airtime per epoch, more with repeats. Fix direction: compute the payload length per object from the profile's P.

**M5-F11. `B_init` is borrowed, not consumed, and nothing erases it.**
`braid.rs:33`, `braid_machine.rs:66-93`. Violates §10.1 ("each erases `B_init` in the same commit", review2 N6) and the plan interface (`init(b_init: SecretBytes<32>)`). The caller keeps a live copy after initialisation; the existing tests do exactly that. No test for `m5-b-init-erased-at-init`. Fix direction: take `B_init` by value.

**M5-F12. Reassembly limits: four objects per session instead of two; junk objects fill the slots; nothing is ever discarded.**
`:97` (`Reassembler::new(4)`); `discard` is never called. Violates §11 item 1 (`max_objects = 2`), item 4 (discard on epoch advance and on halt), C-07. Reproduction: `e08_unexpected_objects_do_not_occupy_reassembly_slots` — four one-chunk partial objects of unexpected epoch and kind are stored, and the expected HDR(1) is then rejected (`BufferFull`, reported as B-01). The global cap of 128 (§11 Caps) does not exist either; it belongs with the node (plan Task 15) but nothing here exposes a count for it.

**M5-F13. Halting is partial and is not a session halt.**
Paths that return `Err(CoreError::Halted)` or `Err(Reject(..))` without setting `Phase::Halted`: `:220`, `:267`, `:268`, `:283`, `:317`, `:347`, `:357-362`. After halting, every event reports `Halt(M-10)` (`:118`, `:144`, `:168`, `:196`), not the original id. The reassembler is not dropped or emptied on halt. `Session` has no Braid: `session.rs:394-397` accepts a CHUNK or ACK frame, erases its entry and ignores it, so no Braid failure can halt a session. Violates §10.3 "Halted (both roles)", B-02 to B-05 "Session Halted", plan unit `m5-halt-halts-the-session`. This is the "session hook not wired" item of `docs/status.md`, plus the internal inconsistencies.

**M5-F14. The Braid state cannot be stored or reloaded.**
`Braid` has no encoding; `codec.rs` is unchanged. §8 (spec lines 625, 687) puts the Braid state, its objects for re-emission, the authenticator keys and the Encaps1 state in the cold record; §11 item 5 relies on the persisted §10 state after a reboot. Nothing here commits before an ACK or a chunk is released, so "commit before transmit" cannot hold for the Braid. Plan units `m5-reassembler-empty-after-reboot` and the store-unchanged half of every reject test cannot be written yet.

**M5-F15. The existing tests would pass with most of the security removed.**
`crates/cairn-core/tests/braid.rs`. Of 17 mutations, 14 are missed (table below), including: no header MAC check in the machine, no ciphertext MAC check, no authenticator update at all, MacCt over ct2 only, one info string for both MACs, swapped HKDF inputs, little-endian epoch, object ids without the epoch, and neither key erased. Specific defects in the tests: `:31-32` `assert_ne!` compares the output key with an unrelated key and cannot fail for any plausible bug; `:33-38` checks B-02 on `Authenticator::verify_hdr` directly, not on the machine or on `lossless_epoch`; `:59` discards the result of `ack`; there is no test of B-03 or B-04 although `docs/status.md` states "a bad ciphertext MAC is B-04"; nothing pins a KDF or MAC value against an independent computation; only the lossless, in-order schedule is exercised (which is why F1, F2, F5 and F6 passed unnoticed).

**M5-F16. No conformance oracle, no cadence, no allowances, no profile.**
No `conformance/tests/m5`, no `stages/02_build/loop/m5/checklist.json`; the milestone procedure (Steps A to C) was skipped, so the implementation was written without the independent tests the plan requires. `DUE` has no 200-user-frame counter and `note_user_frame_sent` does not exist (§10.5); there are no per-party allowances, no refill and no loss class (§10.5 table, §12); `Profile` is not used. `docs/status.md` admits the allowances; the cadence and the missing oracle are not stated there.

### Minor

**M5-F17. `docs/spec/refs/mlkembraid.sha256` does not exist** (`docs/spec/refs/` does not exist). Plan Task 13 "Files" requires it; `braid.rs:4` cites a fetch of 2026-11-20 with no hash, against the CLAUDE.md rule to record URL and SHA-256 beside values copied from a source. The four info strings were checked by this review against the fetched text and are correct.

**M5-F18. Interface and layout differ from the plan.** Flat `braid.rs` and `braid_machine.rs` instead of `braid/{mod,auth,sender,receiver,transport}.rs`; no `ObjectKind`, `BraidEvent`, `on_event`, `state_name`, `OutputKey`, `Confirm`, `EpochAdvanced`, `ShowError`; the machine takes a raw `Entropy` instead of `CheckedEntropy` and writes into `AbsorbQueue` itself; `Authenticator::update` mutates in place where the plan has `updated(&self) -> Authenticator`. `Braid::object_id(epoch, kind: u8)` accepts a kind above 3, which gives the id of another epoch's object (`object_id(1, 4) == object_id(2, 0)`, by arithmetic on `:108-109`).

**M5-F19. `lossless_epoch` is a test helper exported from the production crate** (`braid.rs:140-178`, `lib.rs:29`), with dead statements (`:174-176`). It draws from a raw `Entropy` and duplicates the machine's logic, so it can drift from it.

**M5-F20. Reject ids are not the specification's.** Every reassembler error becomes B-01 (`:182`), where §13 has C-01 to C-05 and C-07; wrong object lengths are B-01 (`:257`, `:316`) or silently ignored (`:264`, `:302`), where §13 has C-06; a chunk shorter than 4 bytes returns `Ok(empty)` (`:170`).

**M5-F21. Public values are kept across epochs and never cleared** (`header`, `vector`, `ct1`), which is what lets a stale ct1 be used (F3). After a halt on a path other than transition 5 the decapsulation key and Encaps1 state stay in the struct until it is dropped.

**M5-F22. Documentation is out of step.** `crates/cairn-core/README.md` still says "The classical ratchet (§9) and the Braid (§10) are not in this crate yet" while adding `cairn-chunk` as a Braid dependency. `docs/status.md` says "Both queues end with the same confirmed output key" without saying that this holds for one epoch only.

## Mutation table

Each mutation was applied to the reviewer's worktree, the existing suite run (`cargo test -p cairn-core --locked --lib --test braid --test epoch0 --test ratchet --test resync --test decode_fuzz`), and the file restored (`git status` clean afterwards). "Reviewer's check" is whether the positive checks `e14*`/`e17` in appendix A fail under the mutation (run for seven of them).

| # | Mutation | Existing tests | Reviewer's check |
|---|---|---|---|
| M1 | Machine: skip VfyHdr (`:306` → `if false`) | exit 0, **missed** | caught (`e14c`) |
| M2 | Machine: skip VfyCt (`:276` → `if false`) | exit 0, **missed** | caught (`e14`, `e14b`) |
| M3 | Commit the updated authenticator before VfyCt (`:271-272`) | exit 0, **missed** | missed (the halt hides it; needs a state-store assertion) |
| M4 | KDF_AUTH: swap salt and input key (`braid.rs:84`) | exit 0, **missed** | not run; `e19` plus the Python values would differ |
| M5 | Epoch little-endian in all four places (`braid.rs`) | exit 0, **missed** | as M4 |
| M6 | dk not taken at transition 5 (`:268` `.as_ref()`) | exit 0, **missed** | not run |
| M7 | `lossless_epoch`: remove the header MAC verification (`braid.rs:151-152`) | exit 0, **missed** | not run |
| M8 | `verify_msg` always succeeds (`braid.rs:127`) | exit 101, caught | not needed |
| M9 | Transition 5 pushes the key unconfirmed (`:282`) | exit 101, caught | not needed |
| M10 | MacCt over ct2 only, both sides (`:274`, `:364`) | exit 0, **missed** | missed |
| M11 | No authenticator Update at transitions 5 and 7 (`:272`, `:344`) | exit 0, **missed** | missed |
| M12 | MacHdr uses the ":ciphertext" string (`braid.rs:23`) | exit 0, **missed** | as M4 |
| M13 | Encaps1 state not taken at Encaps2 (`:359` `.as_ref()`) | exit 0, **missed** | not run |
| M14 | KDF_OK info without the epoch (`braid.rs:71`) | exit 0, **missed** | as M4 |
| M15 | Machine: skip the EK hash check (`:318` → `if false`) | exit 0, **missed** | caught (`e14d`: `encaps2` still refuses, but as an error, not a halt) |
| M16 | ACK(CT2) does not confirm the key (`:208`) | exit 101, caught | not needed |
| M17 | `object_id` ignores the epoch (`:108`) | exit 0, **missed** | caught (`e17`) |

Caught 3 of 17. M10 and M11 are missed even by the reviewer's checks because both sides share the code: only fixed vectors computed outside the crate (plan Task 16, and a known-answer test for the authenticator) can catch them.

## §10.3 tables, row by row

"Lossless test" means the row is passed through by `m5_chunked_epoch_confirms_the_same_key_on_both_queues` with no assertion on the row itself.

Ek-sending role:

| State | Event (guard) | Status |
|---|---|---|
| KeysUnsampled | DUE (RNG passed) | Implemented (`:112-140`); lossless test. No queue-length guard (F9), no cadence (F16) |
| KeysUnsampled | DUE (RNG failed) | Wrong: silent, no error shown (F8) |
| KeysUnsampled | Other | Wrong: a CT1 object is accepted (F3, `e07b`) |
| KeysSampled | SLOT | Partial: the k data chunks once, then nothing (F2) |
| KeysSampled | C(CT1,e) | Wrong: only on index 0, before validation, any epoch (F6, F3) |
| KeysSampled | C*(CT1,e) | Partial: works when index 0 was seen; untested |
| KeysSampled | Other | Wrong: pushed (F3) |
| HeaderSent | SLOT | Partial: data chunks only (F2) |
| HeaderSent | C(CT1,e) | Implemented, no epoch check; lossless test |
| HeaderSent | C*(CT1,e) | Implemented; lossless test |
| HeaderSent | Other | Wrong: a CT2 first chunk stops EK (`:225-229`) |
| Ct1Received | SLOT | Partial: data chunks only |
| Ct1Received | Late(CT1,e) | Missing (F5, `e09`) |
| Ct1Received | C(CT2,e) | Wrong: only on index 0, before validation |
| Ct1Received | C*(CT2,e) | Implemented; lossless test |
| Ct1Received | Other | Wrong: pushed |
| EkSentCt1Received | C(CT2,e) | Implemented; untested (CT2 is one chunk in every test) |
| EkSentCt1Received | C*(CT2,e), VfyCt passes | Implemented (`:264-290`); lossless test. No discard, saturating epoch (F7, F12) |
| EkSentCt1Received | C*(CT2,e), VfyCt fails | Implemented; untested by the existing suite (`e14`, `e14b` pass) |
| EkSentCt1Received | Other | Wrong: pushed |

Ek-receiving role:

| State | Event (guard) | Status |
|---|---|---|
| NoHeaderReceived | C(HDR,e) | Implemented, no epoch check; untested (HDR is one chunk) |
| NoHeaderReceived | C*(HDR,e), VfyHdr passes | Wrong: runs transition 7 at once instead of stopping in HeaderReceived (F8) |
| NoHeaderReceived | C*(HDR,e), VfyHdr fails | Implemented; untested by the existing suite (`e14c` passes) |
| NoHeaderReceived | Late(CT2,e-1) | Missing (F5, `e09b`) |
| NoHeaderReceived | Other | Wrong: pushed |
| HeaderReceived | SLOT (RNG passed) | Wrong: not reachable from HeaderReceived (F8, `e11`) |
| HeaderReceived | SLOT (RNG failed) | Missing |
| HeaderReceived | Late(CT2,e-1) | Missing |
| HeaderReceived | Other | Wrong: pushed |
| Ct1Sampled | SLOT | Partial: data chunks only |
| Ct1Sampled | C(EK,e) | Implemented, no epoch check |
| Ct1Sampled | C*(EK,e), hash equal | Implemented; untested (the lossless test acknowledges CT1 first) |
| Ct1Sampled | C*(EK,e), hash differs | Implemented; untested |
| Ct1Sampled | A(CT1,e) | Implemented, any epoch accepted (F4); lossless test |
| Ct1Sampled | Other | Wrong: a HDR object halts with B-02 (`e16`) |
| Ct1Acknowledged | C(EK,e) | Implemented; lossless test |
| Ct1Acknowledged | C*(EK,e), hash equal | Implemented; lossless test |
| Ct1Acknowledged | C*(EK,e), hash differs | Implemented; untested by the existing suite (`e14d` passes) |
| Ct1Acknowledged | Other | Wrong: pushed |
| EkReceivedCt1Sampled | SLOT | Partial: data chunks only |
| EkReceivedCt1Sampled | A(CT1,e) | Implemented, any epoch accepted; untested |
| EkReceivedCt1Sampled | Other | Wrong: pushed |
| Ct2Sampled | SLOT | Partial: data chunks only |
| Ct2Sampled | A(CT2,e) or ABS(e) | Wrong: any epoch's ACK accepted (F4); the role is not switched (F1); ABS missing (F5) |
| Ct2Sampled | Other | Wrong: pushed |
| Halted | any | Partial (F13) |

Failure rows:

| Row | Status |
|---|---|
| B-01 | Wrong: unexpected chunks and ACKs are accepted (F3, F4); the id is used for reassembler errors instead |
| B-02 | Implemented in the machine; machine path untested by the existing suite; session not halted (F13) |
| B-03 | Implemented; untested by the existing suite; an `encaps2` refusal returns an error without halting (`:360-361`) |
| B-04 | Implemented, temporary discarded; untested by the existing suite |
| B-05 | Missing (F7) |
| C-01 to C-04 | Rejected by `cairn-chunk`'s header check, reported as B-01; a rejected chunk can still change state (F6). C-01's "CHUNK shorter than 38" is checked in `frame.rs:201-203` as M-06 |
| C-05 | `cairn-chunk` rejects and keeps the earlier state; reported as B-01; untested here |
| C-06 | Missing (F3, `e18`) |
| C-07 | Wrong cap (4), no global cap, slots can be filled with unexpected objects (F12) |
| C-08 | Duplicates are ignored by the reassembler; Late chunks are pushed and never re-ACKed (F5) |

## Coverage against plan Task 13

| Unit | Status |
|---|---|
| Table units: the rows of both §10.3 tables | See the tables above: no row has a row test. By my count of the 46 rows listed, 17 are implemented as written (several without the epoch check), 8 partial, 21 wrong or missing |
| B-01 to B-05, C-01 to C-08 | See the table above; no unit test for any |
| `m5-object-id` | Implemented, untested (M17 missed); kind is an unchecked `u8` |
| `m5-object-sizes-equal-frames` | Implemented (sizes come from the library constants); untested; not tied to `spec::frame_total` |
| `m5-header-is-library-pk1` | Implemented; tested at the primitives layer only |
| `m5-update-into-temporary-commits-only-on-pass` | Implemented, untested (M3 missed) |
| `m5-output-key-kdf` | Implemented and correct against an independent computation; untested in the tree (M14 missed) |
| `m5-confirmed-rules` | Partly: confirmed at transition 5 and on ACK(CT2) is tested (M9, M16 caught); wrong for stale ACKs (F4); ABS(e) missing |
| `m5-dk-erased-at-transition-5` | Implemented by drop, untested (M6 missed) |
| `m5-encaps-secret-erased-at-encaps2` | Implemented by drop, untested (M13 missed) |
| `m5-b-init-erased-at-init` | Wrong (F11) |
| `m5-due-after-cadence-of-user-frames` | Missing |
| `m5-emission-restarts-after-last-index` | Missing (F2) |
| `m5-allowance-per-party`, `m5-refill`, `m5-acks-do-not-count` | Missing |
| `m5-chunk-payload-length-rule` | Wrong (F10) |
| `m5-braid-object-checks` (C-06) | Missing (F3) |
| `m5-reassembler-per-session-max-two` | Wrong: 4 (F12) |
| `m5-chunk-pushed-only-if-expected` | Wrong (F3) |
| `m5-late-chunk-not-pushed-and-reacks` | Wrong (F5) |
| `m5-discard-on-epoch-advance-and-halt` | Missing (F12) |
| `m5-reassembler-empty-after-reboot` | Not possible yet: no stored state (F14) |
| `m5-epoch-wrap-halts` | Missing (F7) |
| `m5-halt-halts-the-session` | Missing (F13) |
| `m5-one-epoch-lossless` | Implemented and tested (keys equal and confirmed on both queues) |
| `m5-two-epochs-alternate-roles` | Wrong (F1) |
| Files: `braid/{mod,auth,sender,receiver,transport}.rs` | Different layout (F18) |
| Files: `conformance/tests/m5/*.rs`, checklist | Missing (F16) |
| Files: `docs/spec/refs/mlkembraid.sha256` | Missing (F17) |
| Modify: `session.rs`, `codec.rs` | Not done (F13, F14) |
| Step A also: §16 `braid_transition` vectors with `external_kat` | Missing |

## Gap list, in the order to build

1. Run the milestone procedure the plan requires rather than patching this code in place: Step A (skeleton with the plan's interface, `conformance/tests/m5`, the checklist from `scripts/gen_checklist.py m5`), Step B red, Step C oracle review. Record `docs/spec/refs/mlkembraid.sha256` in Step A. The experiments in appendix A can seed the oracle; they are a reviewer's probes, not a reviewed oracle.
2. Authenticator: keep the arithmetic (verified); change the interface to consume `B_init` and to return an updated copy; add a known-answer test with values computed outside the crate.
3. One event entry point (`on_event`) with a single routing step that classifies every CHUNK and ACK as C, C*, Late, A or Other from `(state, kind, epoch)` after the C-01 to C-06 checks and before any push. Derive the role from the state. This closes F1, F3, F4, F5, F6.
4. Emission: data then parity by index, wrap after 254, stopped only by the table's events; payload length `min(P, max(32, object_len))` from the `Profile` (F2, F10).
5. Transition 7 at SLOT with the checked RNG; `ShowError` for both RNG-failed rows (F8).
6. Re-ACK on Late; `Absorbed { epoch }` from the ratchet for transition 13 (F5).
7. Epoch: `checked_add`, B-05 halt; discard pending objects on advance and on halt; `Reassembler::new(2)`; expose what the node needs for the global cap of 128 (F7, F12).
8. Absorb queue ruling: no DUE at length two; a third key halts before any state changes (F9). Effects (`OutputKey`, `Confirm`) instead of writing into the queue, so the session commits them.
9. Halting: one place sets Halted, keeps the first failure id, wipes dk and the Encaps1 state, and no path returns an error without it (F13).
10. Cadence and allowances: `note_user_frame_sent`, DUE after 200 frames carrying a user body, per-party allowances for both loss classes read through `spec` from the §10.5 table, refill, ACKs not counted (F16).
11. Storage: an encoding of the Braid state for the cold record (§8), in `codec.rs`; commit before any chunk or ACK is released and before a key is offered to the queue (F14).
12. Session hook: route `Plain::Chunk` and `Plain::Ack` from `Session::recv` to the Braid, Braid sends through the frame layer, a Braid halt halts the session, the reassembler lives and dies with the session (F13).
13. Tests the plan lists: two epochs with alternating roles, lossy and reordered schedules, every hostile-chunk case, and §16 `braid_transition` vectors with `external_kat`.
14. Remove `lossless_epoch` from the public API or move it under `#[cfg(test)]`; correct the crate README and `docs/status.md` (F19, F22).

## What I did not check

- Anything against Signal's code (forbidden), or against a second implementation of the Braid; the authenticator was checked only against the specification text by one independent Python computation.
- Why the text hash of today's fetch differs from the one recorded in the frozen specification.
- Timing behaviour beyond reading that the comparison uses `subtle`; no measurement.
- Whether secrets leave copies on the stack: `clone_keys` (`braid.rs:181-186`) and `:282` copy key bytes by value into a new `SecretBytes`; the temporaries are not wiped explicitly. Not demonstrated either way.
- The inside of `libcrux-ml-kem`, and `cairn-primitives`/`cairn-chunk` beyond reading the two wrappers this unit calls (both were reviewed in earlier tasks).
- `make verify`, `make conformance`, `cargo-deny`, ProVerif, Miri, and any run on a RISC-V core (the bare-metal build is compile only).
- The R7 budget numbers and the §10.5 table: nothing in this unit uses them yet.
- The threat model and `model/README.md` were consulted only for the absorb-queue bound (`model/README.md:494`, `:595`); I did not compare the rest of `healing_queue.pv`'s assumptions with the code, because the code has no session hook to compare.
- The interplay with the classical ratchet beyond `AbsorbQueue`'s public methods; the R-02 consequence in F4 is derived from §9.2 and §13 by reading, not run.
- The fuzz experiment is 16,000 inputs per machine pair with a fixed seed; it shows no panic on those inputs and nothing more.

Note on the experiment run: the session's scratch directory is shared with other review sessions. A mutation driver script I had saved there under a generic name (`mutate.py`) was overwritten by another session after my first run completed (my run's output carries my mutation labels, so the results above are mine), and my write may in turn have replaced a file of theirs with the same name, as may a second write to `mutate2.py`. I moved to a private subdirectory afterwards. If another reviewer's `mutate.py` or `mutate2.py` misbehaved on 2026-11-21 around 15:00 UTC, that is the cause.

## Appendix A: the experiments

The file below was added only in the reviewer's worktree as `crates/cairn-core/tests/m5_review_experiments.rs` (not committed). To reproduce, copy it to that path on `257d329` and run `cargo test -p cairn-core --locked --test m5_review_experiments`. Expected on the reviewed code: 7 pass (`e13`, `e14`, `e14b`, `e14c`, `e14d`, `e17`, `e19`), 19 fail.

```rust
//! M5 review experiments (reviewer's worktree only; not part of the tree under review).
//! Each test asserts what specification §10/§11 requires. A failing test is the evidence
//! for the finding named in its comment; a passing test is a positive check.
#![forbid(unsafe_code)]

use cairn_chunk::Chunker;
use cairn_core::braid_machine::{Braid, BraidEffect};
use cairn_core::ratchet::AbsorbQueue;
use cairn_core::{CoreError, FailureId};
use cairn_primitives::{Entropy, PrimError, SecretBytes};

const HDR: u8 = 0;
const EK: u8 = 1;
const CT1: u8 = 2;
const CT2: u8 = 3;
const P: usize = 206;

struct Seq {
    next: u128,
}
impl Entropy for Seq {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let bytes = self.next.to_le_bytes();
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = bytes[i % 16].wrapping_add(i as u8);
        }
        Ok(())
    }
}

fn show(effects: &[BraidEffect]) -> Vec<String> {
    effects
        .iter()
        .map(|e| match e {
            BraidEffect::SendChunk(c) => format!("chunk(id={},idx={},len={})", id_of(c), c[3], c.len()),
            BraidEffect::SendAck { object_id } => format!("ack({object_id})"),
            BraidEffect::Halt(f) => format!("halt({})", f.as_str()),
        })
        .collect()
}

fn id_of(chunk: &[u8]) -> u16 {
    u16::from_be_bytes([chunk[0], chunk[1]])
}

fn drain(b: &mut Braid) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for _ in 0..600 {
        let effects = b.slot().unwrap();
        if effects.is_empty() {
            break;
        }
        for e in effects {
            if let BraidEffect::SendChunk(c) = e {
                out.push(c);
            }
        }
    }
    out
}

fn acks(effects: &[BraidEffect]) -> Vec<u16> {
    effects
        .iter()
        .filter_map(|e| match e {
            BraidEffect::SendAck { object_id } => Some(*object_id),
            _ => None,
        })
        .collect()
}

fn halts(effects: &[BraidEffect]) -> Vec<&'static str> {
    effects
        .iter()
        .filter_map(|e| match e {
            BraidEffect::Halt(f) => Some(f.as_str()),
            _ => None,
        })
        .collect()
}

struct Pair {
    a: Braid,
    b: Braid,
    aq: AbsorbQueue,
    bq: AbsorbQueue,
    ar: Seq,
    br: Seq,
}

fn pair(epoch: u64) -> Pair {
    let b_init = SecretBytes::new([0x33; 32]);
    Pair {
        a: Braid::ek_sender(epoch, &b_init, P).unwrap(),
        b: Braid::ek_receiver(epoch, &b_init, P).unwrap(),
        aq: AbsorbQueue::new(),
        bq: AbsorbQueue::new(),
        ar: Seq { next: 7 },
        br: Seq { next: 700 },
    }
}

/// Deliver every chunk `from` offers to `to`, and every ACK back. Returns all effects `to` produced.
fn pump(
    from: &mut Braid,
    to: &mut Braid,
    fq: &mut AbsorbQueue,
    tq: &mut AbsorbQueue,
    to_rng: &mut Seq,
) -> Vec<String> {
    let mut log = Vec::new();
    for chunk in drain(from) {
        let back = to.chunk(&chunk, tq, Some(to_rng)).unwrap();
        log.extend(show(&back));
        for id in acks(&back) {
            let r = from.ack::<Seq>(id, fq, None).unwrap();
            log.extend(show(&r));
        }
    }
    log
}

fn one_epoch(p: &mut Pair, a_is_sender: bool) -> Vec<String> {
    let mut log = Vec::new();
    if a_is_sender {
        p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
        for _ in 0..4 {
            log.extend(pump(&mut p.a, &mut p.b, &mut p.aq, &mut p.bq, &mut p.br));
            log.extend(pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar));
        }
    } else {
        p.b.due(Some(&mut p.br), &mut p.bq).unwrap();
        for _ in 0..4 {
            log.extend(pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar));
            log.extend(pump(&mut p.a, &mut p.b, &mut p.aq, &mut p.bq, &mut p.br));
        }
    }
    log
}

/// Bring the pair to: Alice KeysSampled (HDR object ready), nothing delivered.
fn hdr_chunks(p: &mut Pair) -> Vec<Vec<u8>> {
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    drain(&mut p.a)
}

// ---------------------------------------------------------------- E1
/// m5-two-epochs-alternate-roles: the second epoch (roles swapped) must complete.
#[test]
fn e01_two_epochs_alternate_roles() {
    let mut p = pair(1);
    let log1 = one_epoch(&mut p, true);
    assert_eq!(p.aq.len(), 1, "epoch 1 alice: {log1:?}");
    assert_eq!(p.bq.len(), 1, "epoch 1 bob");
    let log2 = one_epoch(&mut p, false);
    assert_eq!(
        (p.aq.len(), p.bq.len()),
        (2, 2),
        "epoch 2 did not complete on both sides; effects seen: {log2:?}"
    );
}

// ---------------------------------------------------------------- E2
/// §10.5: an object is emitted as data chunks then parity until acknowledged. One lost
/// CT1 data chunk must not stall the epoch.
#[test]
fn e02_one_lost_chunk_is_recovered_by_parity() {
    let mut p = pair(1);
    for c in hdr_chunks(&mut p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    let mut acked = false;
    let mut offered = 0usize;
    for n in 0..300 {
        let effects = p.b.slot().unwrap();
        if effects.is_empty() {
            break;
        }
        for e in effects {
            if let BraidEffect::SendChunk(c) = e {
                offered += 1;
                if n == 2 {
                    continue; // lost on air
                }
                let back = p.a.chunk(&c, &mut p.aq, Some(&mut p.ar)).unwrap();
                if !acks(&back).is_empty() {
                    acked = true;
                }
            }
        }
        if acked {
            break;
        }
    }
    assert!(acked, "CT1 never completed after one loss; sender offered only {offered} chunks");
}

// ---------------------------------------------------------------- E3
/// §11: payload length = min(P, max(32, object_len)); HDR (96 bytes) goes as one 96-byte chunk.
#[test]
fn e03_hdr_chunk_payload_is_96_bytes() {
    let mut p = pair(1);
    let chunks = hdr_chunks(&mut p);
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].len() - 6, 96, "HDR chunk payload length");
}

// ---------------------------------------------------------------- E4
/// §10.3 KeysSampled C(CT1,e): any accepted CT1 chunk (not only index 0) is transition 2.
/// Index 0 is lost; a compliant peer sends parity index 5 instead (R6: any k chunks).
#[test]
fn e04_ct1_without_index_0_still_starts_ek() {
    let mut p = pair(1);
    for c in hdr_chunks(&mut p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    let ct1 = drain(&mut p.b);
    assert_eq!(ct1.len(), 5);
    let mut object = Vec::new();
    for c in &ct1 {
        object.extend_from_slice(&c[6..]);
    }
    object.truncate(960);
    let mut same = Chunker::new(Braid::object_id(1, CT1), &object, P).unwrap();
    assert_eq!(same.chunk_at(1).unwrap(), ct1[1], "same object, same chunks");
    let mut got_ack = Vec::new();
    for index in 1..=5u8 {
        let c = same.chunk_at(index).unwrap();
        let back = p.a.chunk(&c, &mut p.aq, Some(&mut p.ar)).unwrap();
        got_ack.extend(acks(&back));
    }
    assert_eq!(got_ack, vec![Braid::object_id(1, CT1)], "CT1 complete and acked");
    let ek = drain(&mut p.a);
    assert!(
        !ek.is_empty() && ek.iter().all(|c| id_of(c) == Braid::object_id(1, EK)),
        "after CT1 completed the ek sender must be emitting EK(e); it offers {} chunks",
        ek.len()
    );
}

// ---------------------------------------------------------------- E5
/// R9: a rejected chunk changes no state. A malformed "CT1 index 0" chunk must not move
/// KeysSampled to HeaderSent.
#[test]
fn e05_rejected_chunk_changes_no_state() {
    let mut p = pair(1);
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    // 6-byte header only: id = CT1(1), k=5, index=0, object_len=960, no payload (C-01).
    let id = Braid::object_id(1, CT1).to_be_bytes();
    let bad = [id[0], id[1], 5, 0, 0x03, 0xc0];
    let r = p.a.chunk(&bad, &mut p.aq, Some(&mut p.ar));
    assert!(matches!(r, Err(CoreError::Reject(_))), "malformed chunk is rejected");
    let next = drain(&mut p.a);
    assert!(
        next.iter().all(|c| id_of(c) == Braid::object_id(1, HDR)),
        "after a rejected chunk the ek sender must still be in KeysSampled emitting HDR; it emits ids {:?}",
        next.iter().map(|c| id_of(c)).collect::<Vec<_>>()
    );
}

/// Bring Bob to Ct2Sampled (CT2 object ready, not yet sent). Returns.
fn to_ct2_sampled(p: &mut Pair) {
    for c in hdr_chunks(p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar); // CT1 + ACK
    pump(&mut p.a, &mut p.b, &mut p.aq, &mut p.bq, &mut p.br); // EK
}

// ---------------------------------------------------------------- E6
/// B-01: an ACK of another epoch is not expected and is dropped. It must not confirm K_pq(e).
#[test]
fn e06_ack_ct2_of_wrong_epoch_does_not_confirm() {
    let mut p = pair(1);
    to_ct2_sampled(&mut p);
    assert_eq!(p.bq.len(), 1);
    assert!(!p.bq.oldest_confirmed());
    p.b.ack::<Seq>(Braid::object_id(999, CT2), &mut p.bq, None).unwrap();
    assert!(
        !p.bq.oldest_confirmed(),
        "ACK(CT2, epoch 999) confirmed K_pq(1) and advanced the epoch"
    );
}

/// B-01: ACK(CT1) of another epoch must not stop CT1(e).
#[test]
fn e06b_ack_ct1_of_wrong_epoch_does_not_stop_ct1() {
    let mut p = pair(1);
    for c in hdr_chunks(&mut p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    let first = p.b.slot().unwrap();
    assert_eq!(first.len(), 1);
    p.b.ack::<Seq>(Braid::object_id(999, CT1), &mut p.bq, None).unwrap();
    let rest = drain(&mut p.b);
    assert!(!rest.is_empty(), "CT1 emission stopped on an ACK for epoch 999");
}

// ---------------------------------------------------------------- E7
/// B-01 / §11 item 2: a CT1 object of another epoch is not expected and never becomes ct1.
#[test]
fn e07_ct1_of_wrong_epoch_is_not_accepted() {
    let mut p = pair(1);
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    let fake = [0xabu8; 960];
    let mut ch = Chunker::new(Braid::object_id(7, CT1), &fake, P).unwrap();
    let mut out = Vec::new();
    for _ in 0..ch.k() {
        let c = ch.next_chunk().unwrap();
        if let Ok(eff) = p.a.chunk(&c, &mut p.aq, Some(&mut p.ar)) {
            out.extend(show(&eff));
        }
    }
    assert!(out.is_empty(), "CT1 of epoch 7 was accepted in epoch 1: {out:?}");
}

/// Same, before DUE: KeysUnsampled drops everything.
#[test]
fn e07b_keys_unsampled_drops_everything() {
    let mut p = pair(1);
    let fake = [0xabu8; 960];
    let mut ch = Chunker::new(Braid::object_id(1, CT1), &fake, P).unwrap();
    let mut out = Vec::new();
    for _ in 0..ch.k() {
        let c = ch.next_chunk().unwrap();
        if let Ok(eff) = p.a.chunk(&c, &mut p.aq, Some(&mut p.ar)) {
            out.extend(show(&eff));
        }
    }
    assert!(out.is_empty(), "KeysUnsampled accepted a CT1 object: {out:?}");
}

// ---------------------------------------------------------------- E8
/// §11 item 1 and C-07: max two objects per session; and item 2: unexpected objects are
/// never pushed, so junk objects cannot take the slots the expected HDR needs.
#[test]
fn e08_unexpected_objects_do_not_occupy_reassembly_slots() {
    let mut p = pair(1);
    let hdr = hdr_chunks(&mut p);
    let junk = [0x55u8; 400]; // k = 2 at P = 206: one chunk leaves the object pending
    let mut accepted = 0;
    for epoch in 50..60u64 {
        let mut ch = Chunker::new(Braid::object_id(epoch, EK), &junk, P).unwrap();
        let c = ch.next_chunk().unwrap();
        if p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).is_ok() {
            accepted += 1;
        }
    }
    let r = p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br));
    assert!(
        r.is_ok(),
        "expected HDR(1) rejected after {accepted} junk partial objects were stored"
    );
    assert_eq!(accepted, 0, "junk objects of unexpected kind/epoch were pushed");
}

// ---------------------------------------------------------------- E9
/// §10.3 Ct1Received Late(CT1,e): send ACK(CT1,e) again.
#[test]
fn e09_late_ct1_chunk_is_reacked() {
    let mut p = pair(1);
    for c in hdr_chunks(&mut p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    let ct1 = drain(&mut p.b);
    let mut n_acks = 0;
    for c in &ct1 {
        n_acks += acks(&p.a.chunk(c, &mut p.aq, Some(&mut p.ar)).unwrap()).len();
    }
    assert_eq!(n_acks, 1);
    let late = p.a.chunk(&ct1[0], &mut p.aq, Some(&mut p.ar)).unwrap();
    assert_eq!(acks(&late), vec![Braid::object_id(1, CT1)], "Late(CT1,e) must re-ACK");
}

/// §10.3 NoHeaderReceived Late(CT2,e-1): send ACK(CT2,e-1) again.
#[test]
fn e09b_late_ct2_chunk_is_reacked() {
    let mut p = pair(1);
    to_ct2_sampled(&mut p);
    let ct2 = drain(&mut p.b);
    let mut n = 0;
    for c in &ct2 {
        n += acks(&p.a.chunk(c, &mut p.aq, Some(&mut p.ar)).unwrap()).len();
    }
    assert_eq!(n, 1);
    let late = p.a.chunk(&ct2[0], &mut p.aq, Some(&mut p.ar)).unwrap();
    assert_eq!(acks(&late), vec![Braid::object_id(1, CT2)], "Late(CT2,e-1) must re-ACK");
}

// ---------------------------------------------------------------- E10
/// B-05: the session halts before the Braid epoch would wrap.
#[test]
fn e10_epoch_wrap_halts() {
    let mut p = pair(u64::MAX);
    let log = one_epoch(&mut p, true);
    assert_eq!((p.aq.len(), p.bq.len()), (1, 1), "epoch u64::MAX ran: {log:?}");
    // Bob is now the ek sender of the "next" epoch. It must be halted, not reuse the epoch.
    let due = p.b.due(Some(&mut p.br), &mut p.bq);
    let after = p.b.slot().unwrap();
    let halted = matches!(&due, Ok(e) if !halts(e).is_empty())
        || due.is_err()
        || !halts(&after).is_empty()
        || log.iter().any(|l| l.starts_with("halt"));
    assert!(
        halted,
        "no halt at the wrap; after u64::MAX the machine offers {:?}",
        show(&after)
    );
}

// ---------------------------------------------------------------- E11
/// §10.3 HeaderReceived SLOT: transition 7 happens at SLOT, and a failed RNG test leaves
/// HeaderReceived able to retry at the next SLOT.
#[test]
fn e11_header_received_without_rng_can_still_progress() {
    let mut p = pair(1);
    let hdr = hdr_chunks(&mut p);
    let r = p.b.chunk::<Seq>(&hdr[0], &mut p.bq, None).unwrap();
    assert!(r.is_empty());
    // RNG becomes available. There is no rng parameter on slot(); re-offer the header too.
    let _ = p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br)).unwrap();
    let ct1 = drain(&mut p.b);
    assert!(!ct1.is_empty(), "ek receiver is stuck in HeaderReceived: no CT1 is ever emitted");
}

// ---------------------------------------------------------------- E12
/// decisions.md 2026-11-20: a Braid epoch is not started while two keys are unabsorbed.
#[test]
fn e12_no_new_epoch_at_queue_length_two() {
    let mut p = pair(1);
    p.aq.push(90, SecretBytes::new([1; 32]), true).unwrap();
    p.aq.push(91, SecretBytes::new([2; 32]), true).unwrap();
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    let offered = drain(&mut p.a);
    assert!(offered.is_empty(), "DUE started an epoch with two unabsorbed keys");
}

/// decisions.md 2026-11-20: a third key halts the session (and stays halted).
#[test]
fn e12b_third_key_halts_and_stays_halted() {
    let mut p = pair(1);
    let hdr = hdr_chunks(&mut p);
    p.bq.push(90, SecretBytes::new([1; 32]), true).unwrap();
    p.bq.push(91, SecretBytes::new([2; 32]), true).unwrap();
    let r = p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br));
    let first_is_halt = matches!(&r, Err(CoreError::Halted))
        || matches!(&r, Ok(e) if !halts(e).is_empty());
    assert!(first_is_halt, "third key did not halt");
    let again = p.b.slot().unwrap();
    assert!(
        !halts(&again).is_empty(),
        "after the third-key halt the Braid is not Halted: slot() returned {:?}",
        show(&again)
    );
}

// ---------------------------------------------------------------- E13
/// R9: no panic on any input. Structured-random chunks and ACKs in every reachable state.
#[test]
fn e13_hostile_chunks_and_acks_never_panic() {
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut rnd = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for round in 0..40u64 {
        let mut p = pair(if round % 5 == 0 { u64::MAX } else { 1 + round });
        let stage = round % 8;
        // Advance to a different stage each round.
        if stage >= 1 {
            let hdr = hdr_chunks(&mut p);
            if stage >= 2 {
                for c in hdr {
                    let _ = p.b.chunk(&c, &mut p.bq, Some(&mut p.br));
                }
            }
            if stage >= 3 {
                pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar);
            }
            if stage >= 4 {
                pump(&mut p.a, &mut p.b, &mut p.aq, &mut p.bq, &mut p.br);
            }
            if stage >= 5 {
                pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar);
            }
        }
        for _ in 0..400 {
            let r = rnd();
            let len = match r % 7 {
                0 => (r >> 8) as usize % 8,
                1 => 6 + 32,
                2 => 6 + 96,
                3 => 6 + 206,
                4 => 6 + 249,
                5 => 6 + 250,
                _ => (r >> 8) as usize % 300,
            };
            let mut bytes: Vec<u8> = (0..len).map(|_| rnd() as u8).collect();
            if bytes.len() >= 6 && r % 3 != 0 {
                // plausible header: current-epoch ids, small k, small index, known lengths
                let e = if r % 11 == 0 { rnd() } else { 1 + round };
                let id = Braid::object_id(e, (rnd() % 4) as u8).to_be_bytes();
                bytes[0] = id[0];
                bytes[1] = id[1];
                bytes[2] = (rnd() % 8) as u8;
                bytes[3] = (rnd() % 10) as u8;
                let ol: u16 = [96, 1152, 960, 160, 1, 0, 16384, 65535][(rnd() % 8) as usize];
                bytes[4..6].copy_from_slice(&ol.to_be_bytes());
            }
            let _ = p.a.chunk(&bytes, &mut p.aq, Some(&mut p.ar));
            let _ = p.b.chunk(&bytes, &mut p.bq, Some(&mut p.br));
            let _ = p.a.ack::<Seq>(rnd() as u16, &mut p.aq, None);
            let _ = p.b.ack::<Seq>(rnd() as u16, &mut p.bq, None);
            let _ = p.a.slot();
            let _ = p.b.slot();
            let _ = p.a.due(Some(&mut p.ar), &mut p.aq);
        }
    }
}

// ---------------------------------------------------------------- E14 (positive checks)
/// B-04 in the machine: a CT2 object with a bad MAC halts, pushes no key, and stays halted.
#[test]
fn e14_bad_ct_mac_halts_b04_and_pushes_no_key() {
    let mut p = pair(1);
    to_ct2_sampled(&mut p);
    let mut ct2 = drain(&mut p.b);
    assert_eq!(ct2.len(), 1);
    ct2[0][6 + 128 + 5] ^= 0x01; // inside the 32-byte MAC
    let eff = p.a.chunk(&ct2[0], &mut p.aq, Some(&mut p.ar)).unwrap();
    assert_eq!(halts(&eff), vec!["B-04"]);
    assert_eq!(p.aq.len(), 0, "no key on a failed VfyCt");
    assert!(!halts(&p.a.slot().unwrap()).is_empty(), "stays halted");
}

/// B-04 also when ct2 itself is modified (implicit rejection gives another secret).
#[test]
fn e14b_modified_ct2_halts_b04() {
    let mut p = pair(1);
    to_ct2_sampled(&mut p);
    let mut ct2 = drain(&mut p.b);
    ct2[0][6 + 3] ^= 0x80;
    let eff = p.a.chunk(&ct2[0], &mut p.aq, Some(&mut p.ar)).unwrap();
    assert_eq!(halts(&eff), vec!["B-04"]);
    assert_eq!(p.aq.len(), 0);
}

/// B-02 in the machine.
#[test]
fn e14c_bad_header_mac_halts_b02() {
    let mut p = pair(1);
    let mut hdr = hdr_chunks(&mut p);
    hdr[0][6 + 64 + 1] ^= 0x01;
    let eff = p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br)).unwrap();
    assert_eq!(halts(&eff), vec!["B-02"]);
    assert_eq!(p.bq.len(), 0);
    assert!(!halts(&p.b.slot().unwrap()).is_empty());
}

/// B-03 in the machine: a modified EK vector halts and no CT2 is produced.
#[test]
fn e14d_bad_ek_vector_halts_b03() {
    let mut p = pair(1);
    for c in hdr_chunks(&mut p) {
        p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    pump(&mut p.b, &mut p.a, &mut p.bq, &mut p.aq, &mut p.ar);
    let mut ek = drain(&mut p.a);
    assert!(!ek.is_empty());
    ek[1][6 + 10] ^= 0x01;
    let mut seen = Vec::new();
    for c in &ek {
        match p.b.chunk(c, &mut p.bq, Some(&mut p.br)) {
            Ok(e) => seen.extend(halts(&e)),
            Err(e) => panic!("error instead of halt: {e:?}"),
        }
    }
    assert_eq!(seen, vec!["B-03"]);
    assert!(drain(&mut p.b).is_empty());
}

// ---------------------------------------------------------------- E16
/// §10.3 Ct1Sampled "Other -> Drop": a HDR object in Ct1Sampled is dropped, it is not
/// verified under the already-updated authenticator (which would halt on an honest copy).
#[test]
fn e16_hdr_object_in_ct1_sampled_is_dropped_not_halted() {
    let mut p = pair(1);
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    let hdr = drain(&mut p.a);
    p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br)).unwrap(); // -> Ct1Sampled
    // The same authentic header object re-chunked under the id of HDR(2).
    let object = &hdr[0][6..6 + 96];
    let mut ch = Chunker::new(Braid::object_id(2, HDR), object, P).unwrap();
    let c = ch.next_chunk().unwrap();
    let eff = p.b.chunk(&c, &mut p.bq, Some(&mut p.br)).unwrap();
    assert!(halts(&eff).is_empty(), "HDR object in Ct1Sampled halted the session: {:?}", show(&eff));
}

// ---------------------------------------------------------------- E17
/// §10.2: object sizes on the wire (object_len field) are 96, 1152, 960, 160, and the
/// object ids are (epoch mod 2^14) * 4 + kind.
#[test]
fn e17_object_sizes_and_ids() {
    let mut p = pair(5);
    let hdr = hdr_chunks(&mut p);
    let len = |c: &Vec<u8>| u16::from_be_bytes([c[4], c[5]]);
    assert_eq!((id_of(&hdr[0]), len(&hdr[0])), (5 * 4, 96));
    p.b.chunk(&hdr[0], &mut p.bq, Some(&mut p.br)).unwrap();
    let ct1 = drain(&mut p.b);
    assert_eq!((id_of(&ct1[0]), len(&ct1[0]), ct1.len()), (5 * 4 + 2, 960, 5));
    for c in &ct1 {
        for id in acks(&p.a.chunk(c, &mut p.aq, Some(&mut p.ar)).unwrap()) {
            p.b.ack::<Seq>(id, &mut p.bq, None).unwrap();
        }
    }
    let ek = drain(&mut p.a);
    assert_eq!((id_of(&ek[0]), len(&ek[0]), ek.len()), (5 * 4 + 1, 1152, 6));
    for c in &ek {
        p.b.chunk(c, &mut p.bq, Some(&mut p.br)).unwrap();
    }
    let ct2 = drain(&mut p.b);
    assert_eq!((id_of(&ct2[0]), len(&ct2[0]), ct2.len()), (5 * 4 + 3, 160, 1));
    assert_eq!(Braid::object_id(0x4000 + 3, CT2), 3 * 4 + 3);
    assert_eq!(Braid::object_id(u64::MAX, CT2), u16::MAX);
}

/// §11: CT2 (160 bytes) goes as one 160-byte chunk.
#[test]
fn e17b_ct2_chunk_payload_is_160_bytes() {
    let mut p = pair(1);
    to_ct2_sampled(&mut p);
    let ct2 = drain(&mut p.b);
    assert_eq!(ct2[0].len() - 6, 160);
}

// ---------------------------------------------------------------- E19
/// Prints values for an independent recomputation (python3.11 hmac/hashlib) of KDF_AUTH,
/// MacHdr, MacCt and KDF_OK from the Braid specification text, section 2.2 and 2.4.
#[test]
fn e19_print_authenticator_values() {
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let mut auth = cairn_core::Authenticator::init(1, &SecretBytes::new([0x11; 32])).unwrap();
    println!("HDR1 {}", hex(&auth.mac_hdr(1, &[0xaa; 64]).unwrap()));
    println!("CT1 {}", hex(&auth.mac_ct(1, &[0xbb; 1088]).unwrap()));
    let k = cairn_core::kdf_ok(&SecretBytes::new([9; 32]), 0x0102_0304_0506_0708).unwrap();
    println!("OK {}", hex(k.expose()));
    auth.update(0x0102_0304_0506_0708, &k).unwrap();
    println!("HDR2 {}", hex(&auth.mac_hdr(2, &[0xaa; 64]).unwrap()));
}

// ---------------------------------------------------------------- E18
/// C-06: a Braid object whose object_len is wrong for its kind is rejected before it is
/// stored (here: "CT1(1)" declared as 2 x 206 bytes).
#[test]
fn e18_wrong_object_len_for_kind_is_rejected_before_storage() {
    let mut p = pair(1);
    p.a.due(Some(&mut p.ar), &mut p.aq).unwrap();
    let junk = [0x77u8; 400];
    let mut ch = Chunker::new(Braid::object_id(1, CT1), &junk, P).unwrap();
    let c = ch.next_chunk().unwrap();
    let r = p.a.chunk(&c, &mut p.aq, Some(&mut p.ar));
    assert!(
        matches!(r, Err(CoreError::Reject(FailureId::C06))),
        "CT1 chunk with object_len 400 was not rejected as C-06: {:?}",
        r.map(|e| show(&e))
    );
}
```
