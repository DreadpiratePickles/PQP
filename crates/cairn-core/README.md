# cairn-core

Message chains, frames and an epoch-0 session for specification §3, §4.2, §7.1 to §7.5 and §12 (milestone M2). The crate also holds first versions of resync (§7.6, `resync.rs`), the classical ratchet (§9, `ratchet.rs`) and the Braid (§10, `braid.rs`, `braid_machine.rs`). Those three failed review (`stages/03_verify/output/m3_resync_review.md`, `m4_ratchet_review.md`, `m5_braid_review.md`) and are to be rebuilt; nothing below is a statement about them.

**State on 2026-11-21.** Four reviews by separate AI sessions cover this crate. The message chain failed its first review (no critical finding, 7 important); its fixes were verified by another separate AI session as PASS WITH FIXES (`stages/03_verify/output/m2_fix_review.md`) and the gaps that remain are listed below. Resync (6 critical findings), the classical ratchet (3) and the Braid (5) failed and are being rebuilt test-first. No human cryptographer has reviewed any of it. The status table in the repository [README](../../README.md#status) is the current statement.

## What the M2 part does

Chains and frames do no input or output. `Session::establish` derives the five keys of §9.1 from `S_0`, erases `S_0`, and writes the first hot and cold record through `cairn-store`.

**Sending (§7.3), `Session::send`.** A Halted or Lost session returns `Halted` and a Pending one `Pending`. A chain past block 2^19 - 1 returns `Reject(M10)`. A send that would enter a block `j >= A + 240` returns `Capped`. All of these are decided before anything changes in RAM or in the store. Before any block is entered, `send_lease = j + 1` is committed; then the block's 32 entries and the next block key are derived and the block's own key is erased. The entry seals the frame where it lies and is wiped there. The frame is returned only after the commit that records the erasure; a failed commit returns `Reject(M08)` and no frame.

**Receiving (§7.4), `Session::recv` in `session/receive.rs`.** In this order: a Halted or Lost session returns `Halted`; a frame longer than the profile's largest frame or shorter than 21 bytes, or of a type outside 0x01 to 0x05, is dropped with no tag lookup; the tag is looked up among the held message entries in table order (current receive chain: block `b` then the look-ahead block; the second receive chain if a ratchet step made one; skipped keys), and for a RESYNC type then among the resync window; at most four candidates are tried. Nothing is changed before a candidate has opened the frame. A RESYNC type that opens under a message entry is `Reject(M05)` and the entry is erased. An invalid plaintext (M-06) erases the entry and delivers nothing. Otherwise the entry is erased, the state is committed, and only then is the body returned; a failed commit returns `Reject(M09)` and no body.

**Windows (§7.5), `chain/recv.rs` and `skipped.rs`.** The receive chain stores the unused entries of block `b` and `BK_(b+1)`; entries of `b+1` and `BK_(b+2)` are derived into RAM on load. Accepting a frame of block `b+1` sets `b := b+1` and moves the unused entries of the old block into the skipped window, which holds 64 entries and evicts the lowest counter of the oldest epoch among the entries it already holds. A skipped entry that opens a frame is erased before the commit. At block 2^19 - 1 there is no look-ahead. On load, a sender skips to block `send_lease`.

**Stored state, `codec.rs`.** The hot record (version byte 1) holds the sending chain, the stored half of the receive chain and the skipped window; the cold record (version byte 1) holds the role, `th`, both fingerprints, `RK_0` and both epoch-0 resync keys. Decoding refuses, as S-02: any other version, trailing bytes, a flag that is not 0 or 1, more than 32 entries in a block or 64 skipped entries, a sending position whose index and entry count disagree, a block or lease beyond 2^19, a receive block at or beyond 2^19, stored indexes that are not below 32 and increasing, and a skipped position that is beyond 2^24 - 1 or held twice. No resync or ratchet state is stored.

**Key hygiene.** In the M2 modules (`chain.rs`, `chain/recv.rs`, `skipped.rs`, `frame.rs`, `codec.rs`, `combine.rs`, `session.rs`, `session/receive.rs`) no `pub` function returns key bytes; a key is reachable only as `SecretBytes` or inside an `Entry`, and `SendChain::holds_block_key` compares in constant time. A record is encoded into one buffer of its exact size that is wiped on drop, and the plaintexts loaded from the store are wiped after decoding. An entry is wiped where it lies when it is used, evicted or replaced, and vectors of entries are never shifted or reallocated with keys in them. The test `conformance/tests/m2_heap_scan.rs` checks this by searching every heap block, as it is given back, for a key during establish, send, receive, a block advance into the skipped window, use of a skipped key, reload and drop. It does not check the stack, and it does not check `cairn-store` or `cairn-primitives` beyond the blocks they free during those calls.

**Diagnostics and audit.** `Session::diagnostics` returns the M-04 and M-06 counts of §13. They live in RAM and restart at zero on load. The `Audit` hook receives `TagLookup` once per frame that reaches the tag lookup, `AeadTrial` once per AEAD-Open that runs, `BlockEntered` with the block entered, `Sealed` for each message frame sealed and `Opened` for each message frame accepted. `NoAudit` receives neither `Sealed` nor `Opened`.

**Fast link (§12), `fastlink.rs`.** `fast_link_record` writes `length u16 || frame` and refuses an empty frame. `next_fast_link` reads one record without allocating; `split_fast_link` returns at most 16 frames per call and the offset to continue from.

## Known gaps

Each is open on this branch. The ids are those of `stages/03_verify/output/m2_message_chain_review.md` (M2-), `m2_fix_review.md` (M2R-) and `m3_resync_review.md` (M3-).

- **M2R-1 (blocks the resync rebuild).** The send cap needs `A`, the largest block the peer has acknowledged, and `A` is held in RAM only. After a reboot `A` is 0 again, so a sender that was past block 239 gets `Capped` from `Session::send` and `Reject(M10)` from `Session::take_resync`, and can send nothing until the peer sends a RESYNC of its own. The fix is to store the resync state in the hot record (§8). Test: `review_m2_fix.rs` `v09`, ignored.
- **M2-F7, other half of M-05.** A frame of a type other than RESYNC is not looked up among the resync entries, so one that would open under a resync entry is dropped as M-03 and the resync entry is kept. Test: `review_m2_fix.rs` `v11`, ignored.
- **M2R-2 / M3-F10.** A RESYNC-type frame with an unknown tag makes the resync window derive its whole tag list (up to 256 `Expand` calls), although §7.5 allows an unauthenticated frame no hashing. `Session::expands` does not count those derivations. Tests: `review_m2_fix.rs` `v10` and `m2_receive.rs` `an_unauthenticated_resync_type_frame_costs_no_hashing`, both ignored.
- **M2-X1 / M3-F5.** `Session::take_resync` can seal two different plaintexts under one resync entry. Test: `review_m2.rs` `e14`, ignored.
- **M2-F11.** Whether a 65th skipped entry that is itself the oldest should be the one evicted is waiting for the owner's ruling (R7-09). Today the window evicts among the 64 it holds. Test: `review_m2.rs` `e16`, ignored.
- **M2-F3, rest.** A capped send returns `Capped` and does nothing else: it queues nothing and does not start the capped RESYNC of §7.6 rule (e). Nothing calls `ResyncSend::mark_capped`.
- **M2-F9, rest.** `Sealed` and `Opened` are not emitted for RESYNC frames, and `RecordSealed` is never emitted: `cairn-store` has no audit hook.
- **§7.4 step 7.** `Session::recv` does not promote a Pending session to Paired. A Pending session delivers bodies and refuses to send.
- **M-08, M-09.** A commit that fails leaves the session's RAM state ahead of the store ("reload from store on next boot"); the session does not reload itself.
- **M2-F5, rest.** Keys that move pass through the stack, and the stack is not wiped or checked.

## Tests outside `make verify`

`conformance/tests/m2_constants.rs` and `conformance/tests/m2_heap_scan.rs` are test files of the conformance package. They run with `cargo test --manifest-path conformance/Cargo.toml --locked` and are not run by `make verify`. `m2_heap_scan.rs` holds an `unsafe` global allocator; the conformance package is not a member of the `forbid(unsafe_code)` workspace.

## Dependencies

| Dependency | Why |
|---|---|
| `cairn-chunk` =0.0.0 | Erasure-coded chunks for the Braid objects in §10.2 and §11. |
| `cairn-primitives` =0.0.0 | HKDF-SHA-256, AES-256-GCM-SIV, SHA-256, X25519 and incremental ML-KEM-768, which §4.2, §7.1, §9 and §10 name. |
| `cairn-store` =0.0.0 | The session commits hot and cold records through it. |
| `zeroize` =1.9.2 | Wipes entry nonces and tags, derived keys, record buffers and plaintext copies. Same crate the primitives use. |
