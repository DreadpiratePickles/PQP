# S1-U0 review: the internet-slice draft and design note

Verdict: in progress (checks (a) to (d) below are final; the review proper follows in a later commit).

Reviewed: `docs/spec-drafts/v0.4/internet-slice.md` ("the draft") and `stages/00_design/output/s1_internet_slice_design.md` ("the note"), branch `pqp/s1-design` at `705f685`, merged with `P=QP` on branch `pqp/review-s1-draft`. Date 2026-11-28. Reviewer: a deep-tier session that wrote neither document. Code was read, not compiled.

## Checks (a) to (d)

### (a) Is every failed receive commit in `Node::on_carrier` visible to the caller? (draft §1.3)

**Answer: every failed receipt commit is visible, but `Status::StoreError` does not mean "not committed", and "no output" does not mean anything in particular. The disposition cannot be derived from the outputs. It must be a new return value.**

What is visible:

- The receipt commit goes through `commit_receipt` (`crates/cairn-core/src/session/receive.rs` lines 359 to 375), which calls `commit_and_release` with `FailureId::M09` (`session/commit.rs` lines 150 to 196). A commit that stopped the store returns `Reject(M09)`; a refused commit that wrote nothing returns `Store(e)`; a store already stopped returns `Store(stopped)` without trying (line 168).
- `on_carrier` maps all three to `Status::StoreError` (`node/carrier.rs` lines 94 to 96). So a failed receipt commit is never silent.
- A receipt commit that also halts the session (`halt_receipt`, `receive.rs` lines 351 on) goes through the same `commit_receipt`, so the same mapping applies.

What makes `StoreError` ambiguous (all three happen after the receipt commit succeeded, so the frame's entry is already erased on flash):

1. The emission commit of a fresh RESYNC fails: `emit` (`session/compose.rs` lines 33 to 55) adds `Notice::ShowError(CommitFailed)`, which `node/rows.rs` line 407 shows as `Status::StoreError`.
2. The table commit of a promotion fails: `node/carrier.rs` lines 177 to 179 push `Status::StoreError`.
3. The table mirror after a halt fails: `node/carrier.rs` lines 446 to 447.

In these three cases a mailbox client that reads `StoreError` as `NotCommitted` keeps a cell that is in fact finished. That is the safe direction (the next fetch gives M-03 and the cell is deleted then), but it is not what the draft's table says.

What is silent (no output at all, `node/carrier.rs` line 103, `Err(_) => {}`, and `Ok` with nothing released, lines 88 to 90):

- M-03 and M-04 (no entry, or every trial failed): nothing committed.
- M-05, M-06, M-07 and the K-rows that return `Reject` (`receive.rs` lines 226 to 263): the entry was erased and the receipt committed. (K-rows that return `CoreError::Capability` are shown, line 99 to 101.)
- Errors after AEAD-Open and before the receipt commit that are not store errors: `undo_point()?`, `erase(held)?`, `ratchet_frame(..)?`, `advance_recv_epoch(..)?`, `apply_ratchet(..)?`, `stage_hot(..)?` and `Plain::parse` returning a row other than M-06 (`receive.rs` lines 214 to 296). `receive_mode` rolls the state back (lines 140 to 147): nothing was committed and the entry is still held. These are probably unreachable on valid state, but they are not shown.

So, from the outputs alone, a frame with no output may be `NoTag`, `Kept`, `Accepted` (erased by M-05 to M-07) or an uncommitted internal refusal. The draft's §1.3 table and its §4.6 passes ("while the last pass made at least one frame `Accepted`") need the difference between `Accepted` and `NoTag`. The draft's own fallback applies: the disposition is a new return value of `on_carrier` (S1-U2), not a guess. See the findings for what S1-U1 can do in the meantime.

### (b) Can `cairn-delivery` hand back a sealed, not carried entry's frames without a reboot? (draft §7.2)

**Answer: no public call does it. Frames go out once per `Outbox::open`.**

- `Outbox::frames` is private (`crates/cairn-delivery/src/outbox.rs` line 355).
- The public calls are `open`, `accept`, `pump`, `carried`, `cancel`, `entries`, `body`, `poisoned`, `medium`, `medium_mut`, `into_medium` (lines 234 to 923). None returns frames of a `Sealed` entry.
- `body` refuses a `Sealed` entry with `WrongState` (lines 882 to 888).
- The RAM flag `released` is set when frames go out at open (line 314), in the defensive T6p branch of `pump` (lines 546 to 556) and at seal (line 746). Once set, nothing releases them again in the same open.
- `entries()` shows a `Sealed` entry's id and state but not its frames.

One workaround exists without new code: `into_medium` and a fresh `Outbox::open` on the same medium re-release every `Sealed` entry's frames (lines 234 to 240 doc comment: "return the frames of every `Sealed` entry whose session is available"), without rebooting the node. It runs the store's boot commits again, so it is a heavier operation than a read; whether it is acceptable as the coordinator's retry path is a design choice for S1-U6. Otherwise the coordinator must keep the frames in RAM (the draft's first option), or the read-only call of §7.2 is needed. RAM is lost only at a reboot, and a reboot re-releases, so the RAM option has no loss gap; its cost is unbounded RAM for a long outage (see findings).

### (c) Does any C8 unit assert that type 0x02 is K-07 in a way that would conflict with P8 and P9?

**Answer: no conflict, provided feature bit 0 stays clear by default (`NodeConfig::new` does not set it) and `capabilities.md` is not edited (the oracle parses it).**

Units that touch type 0x02 or the `features` field:

| Unit | File, line | What it asserts | Under P8 and P9 |
|---|---|---|---|
| `c8_invalid_statement_is_refused` | `conformance/tests/c8/units.rs` 1629 to 1636 | `app(0x02, ..)` is K-07 | Green: the node under test is built by `config()` (line 423, `NodeConfig::new` plus a boot gap), own bit 0 clear |
| `c8_k_rows_erase_the_entry` | `c8/units.rs` 1814 | `app(0x02, ..)` is K-07 and erases its entry | Green, same reason. The peer's accepted statement (`..own`) has features 0; P8 looks at the own bit only |
| `c8_k_rows_counted` | `c8/units.rs` 1911 | K-07 for 0x02 is counted once | Green, same reason |
| `c8_incompatible_version_is_explicit_error` | `c8/units.rs` 1272 to 1277 | A peer statement with `features: 0xffff` is accepted | Green: P9 changes nothing on receipt of the peer's bits |
| `c8_old_build_peer_is_never_delivered` | `c8/units.rs` 2356 to 2363 | Bodies starting `h`, 0x00, 0x01 | Does not touch 0x02 |
| `K::read`, `floor` | `c8/units.rs` 188 to 224 | Floor caps with `features: 0` | Green |
| `c8_api.rs` `floor`, `stated` | `conformance/tests/c8_api.rs` 55 to 75 | "What a side states" has `features: 0` | Green only for a node without a mailbox layer. A future unit that states bit 0 must not reuse `stated()` |
| `c8_api.rs` encoding test | `c8_api.rs` 168 to 174 | Field order and big-endian `features` | Green |

Three conditions for "unchanged and green":

1. `NodeConfig::new` keeps feature bit 0 clear. Every conformance and core test builds its config with `NodeConfig::new` or `..NodeConfig::new(..)` (`c8/units.rs` 423, `c9/units.rs` 143 to 147 and 341, `crates/cairn-core/tests/holder_rng.rs` 74), so a new field compiles without touching them.
2. `docs/spec-drafts/v0.4/capabilities.md` is not edited. `K::read` parses its frame tables and constants (`c8/units.rs` 188 to 230). P8 and P9 are amendments to that text; they must land in a separate file or a later version, or the oracle must be re-frozen by a human. The draft already says it does not edit the file; the ruling proposals should say where the amended text will live (see findings).
3. No existing unit runs a node with feature bit 0 set, so nothing in C8 tests the new branch; S1-U2's new oracle must.

### (d) Which second implementation of AES-256-GCM-SIV and X-Wing is available without an install?

**AES-256-GCM-SIV: yes, one. X-Wing: none as such; one candidate composition, not verified.**

- `python3.11` (3.11.16): only the standard library (`pip list`: pip, setuptools). `hashlib` (SHA-256, SHA3-256, SHAKE) and `hmac` give HKDF, HMAC and SHA-256 values. No `cryptography`, `Crypto`, `Cryptodome`, `nacl`, `oqs` or any ML-KEM or X-Wing module, with or without `-I`.
- `Cargo.lock` and the local cargo registry: `aes-gcm-siv` 0.12.1 and `x-wing` 0.1.1 are the crates under test, not second implementations. `ml-kem` 0.3.4 and `libcrux-ml-kem` 0.0.11 are two ML-KEM-768 implementations, both already in `cairn-primitives`. `ring` 0.17.14 and `openssl` 0.10.81 sources are in the registry cache but are not in `Cargo.lock`; adding either is a new dependency (owner's approval, licence check).
- Existing vector files (`crates/cairn-primitives/tests/vectors/SOURCE.md`): `aes_256_gcm_siv_rfc8452.json` (26 cases) and `xwing_draft11.json` (3 vectors). They check the primitives, not the draft's new compositions.
- **The system OpenSSL.** The Homebrew `openssl` command reports `OpenSSL 4.1.0 23 Oct 2026` and lists `AES-256-GCM-SIV`, `ML-KEM-768` and `X25519` (`openssl list -cipher-algorithms`, `-kem-algorithms`). The `openssl enc` command refuses AEAD ciphers. Through `ctypes` (standard library) from `python3.11 -I`, `libcrypto.4.dylib` (`/opt/homebrew/opt/openssl@4/lib/`, SHA-256 `1cb6992587bf12e4ff748cf9b3d5d8bec7f68b801dafbb795c9a446eb31fc7b1`) reproduced **26 of 26** RFC 8452 cases of `aes_256_gcm_siv_rfc8452.json` in this review (a 40-line scratch script, not committed). So OpenSSL's AES-256-GCM-SIV is usable as the second implementation for the cell and link-record vectors, with its version and library hash recorded beside them.
- X-Wing: OpenSSL has no X-Wing (its `X25519MLKEM768` is the TLS hybrid group, a different combiner). A composition is possible: OpenSSL's ML-KEM-768 and X25519 plus `hashlib.sha3_256` and `shake_256` for the draft-11 combiner and seed expansion, first checked against `xwing_draft11.json`. Not tried here: it needs OpenSSL's deterministic key generation and encapsulation from given seeds, which this review did not confirm. Until it is shown, the link vectors' X-Wing parts come from the crate under test and the gap is recorded (as the plan's S1-U4 already allows).
- Caveat for both: a Homebrew library is outside the repository and changes with upgrades. The generating script must record the OpenSSL version string and the library's SHA-256, and a machine without it cannot regenerate the vectors. Whether a system library counts as a tool (like `python3.11`) or as a dependency is the owner's call (see findings).
