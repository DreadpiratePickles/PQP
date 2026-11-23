# cairn-wallet-link

> **Unreviewed. Unaudited. Regtest and test keys only. Not for real funds.**
> No human cryptographer has reviewed this crate or the Cairn specification
> under it (gate G3), and nothing here has been audited. The owner's decision
> of 2026-11-23 allows the code to be written before G3; any real-funds use,
> any release and any safety claim still wait for G3 and G5.

The core of the wallet link (slice S7a of
`docs/superpowers/plans/2026-11-23-wallet-link-and-registry.md`, Phase B): a
wallet sends a PSBT to an air-gapped signer over a Cairn session, the signer
shows the transaction on its own screen, and signs only after the user
confirms there. `no_std` with `alloc`, `forbid(unsafe_code)`, builds for
`riscv32imac-unknown-none-elf`. No wire-format change to Cairn: this is an
application layer over `Node::send` and `Output::Deliver`.

## Modules

- `protocol`: SpendRequest, SpendResponse (Approve with the signed PSBT, or
  Reject with a reason), Ping/Pong, IdentityChallenge/IdentityResponse. A
  hand-rolled codec, `version | type | fields`, big-endian, strict: unknown
  version or type, bad lengths, trailing bytes are errors, never panics.
- `ferry`: pieces a message into bodies that fit one `Node::send`, reassembles,
  removes the duplicates its own retransmissions make, acks (bitmap and Done)
  and retransmits. Holds its own outgoing queue (the node has none, R7-37) and
  takes back bodies the node refused with `Capped`. Memory is bounded (8
  queued messages, 2 in reassembly, 32 KiB and 256 pieces per message). One
  message in flight at a time, 64-bit message ids. No replay nonce: replay
  protection is the Cairn session's. Over a node the ferry is built with
  `adapters::node::ferry_for`, which binds it to the peer and to the
  session instance (its pairing transcript hash, `Node::session_th`) and
  takes its first id from the session's send position
  (`Node::send_position`), so ids never repeat within a session, across
  restarts included; `send_due` refuses an unbound ferry. A ferry whose
  session was replaced (a re-pair starts the ids again at the bottom) sends,
  acks and is fed nothing; the adapter replaces it and reports its queued
  messages Failed. Delivered ids live in RAM: after a reboot the message in
  flight can be delivered once more, so the signer shows it again and signs
  only on a fresh Confirm of that display (ruling 15). An ack bitmap is the
  receiver's current state, so pieces a rebooted receiver lost are sent
  again.
- `psbt`: BIP-174 version 0 parser and validator (magic, the three map kinds,
  every key type BIP-174 defines with its key and value format, duplicate
  keys, the unsigned transaction's empty scriptSigs and legacy serialization,
  map counts, trailing bytes) and the BIP-143 digest for P2WPKH with
  SIGHASH_ALL. Unknown key types are refused (BIP-174 would pass them
  through; v1 fails closed). PSBT version 2 is refused.
- `address`: BIP-173 Bech32 for segwit version 0 outputs, testnet prefix only.
- `signer`: Idle, Receiving, Displaying, AwaitingConfirm, Signing, Sending,
  with Reject from Displaying and AwaitingConfirm. Signs only on a Confirm
  that names the request id and the digest of the PSBT on screen. The summary
  (each output's address and amount, change marked, the fee) is computed by
  the signer from the PSBT alone. v1 signs only P2WPKH inputs to its own key
  with SIGHASH_ALL, and requires both UTXO fields per input, consistent with
  each other (the BIP-174 defence against the BIP-143 fee attack), no two
  inputs spending one outpoint, and every amount and the input sum within
  MAX_MONEY. Pong, IdentityResponse and Busy never take the last outgoing
  slot; a Confirm with no free slot signs nothing and reports `LinkBusy`,
  and a signature is counted only once its response is queued. The key has
  no accessor and is zeroized on drop.
- `adapters::ur` (S7b): a frame or ferry body as UR parts for animated QR
  codes, and back. Bytewords (BCR-2020-012), the multipart fountain code
  (BCR-2024-001) and UR strings (BCR-2020-005), written here, `no_std`. UR
  types `cairn-frame` and `cairn-piece` (this crate's own, unregistered; the
  `bytes` type is for UR tests only). Payload at most 8192 bytes, a part
  string at most `MAX_PART_CHARS`, decoder memory at most 256 KiB, every
  malformed part an error. The fountain decoder refuses parts that cannot be
  one partition of a message, keeps at most `seq_len + 16` mixed parts and
  resets on a bad checksum. A scanner fed a bad first part calls `reset`.
- `adapters::envelope` (S7b): USB-serial and BLE-GATT byte-pipe framing,
  `length u16 BE | payload`, 1 to 8192 bytes, no checksum (the Cairn frame
  inside is authenticated). Oversize, zero, truncated and trailing bytes are
  errors; the stream decoder closes on a bad length until `reset`. Framing
  only, no device I/O.
- `adapters::node`: `send_due` drives a ferry (or a signer) over a
  `cairn-core` node; `receive` hands one carrier frame to the node and the
  peer's bodies to the ferry, only when the ferry belongs to the session
  that accepted it. `Ferry::on_body` and `Signer::on_body` take the session
  the body came under (`Node::session_th` after `on_carrier`, `None` off a
  node) and refuse a body from another session than the ferry's. QR/UR, USB and BLE adapters (slice S7b) drive the same
  carrier-agnostic ferry through the `FerryHost` trait.

## Sources

Every Bitcoin constant, key type, digest step and test vector is copied from
the primary source, fetched on 2026-11-23 at bitcoin/bips commit
`fdcd8024595bc1e97db73883e716dbb91627c371`:

| Source | SHA-256 of the file |
|---|---|
| BIP-174 (`bip-0174.mediawiki`) | `1c73b0d4afe3bf1805656968010261964a3657bf116aa371201dec6d0999047f` |
| BIP-143 (`bip-0143.mediawiki`) | `62bc71351563e68baeb12643c68355d217953ae9eb6a6e68b2b0323275b6beec` |
| BIP-173 (`bip-0173.mediawiki`) | `b19eab06b264bbd15ad7f7d640fa34de8f4a8809fba8a6ecc3e165545b27a543` |
| Bitcoin wiki "Protocol documentation" (compact size, `tx` layout; the page BIP-174 links) | `8116cc8b93245e97b4908e46bd4ae6c8172ca1f62ffe7a5f51e749190d1119c4` |
| Bitcoin Core `src/consensus/amount.h` at bitcoin/bitcoin `19128e8b77553e4362fcbf3cb8f3f7dc5a2e4253` (`COIN`, `MAX_MONEY`) | `fbaf7f3186b066f911e74720117299e9b88132cf612a1b27dfe34ab55752a393` |

The URLs are in the module headers of `src/psbt.rs` and `src/address.rs` and
in each file under `tests/vectors/`. The vector files were extracted
mechanically from the BIP texts (each hex string is the text's own).

### S7b sources (UR, bytewords, fountain code)

Fetched 2026-11-23; word list, CRC-32 table and every vector in
`tests/vectors/ur_bcr.txt` and `src/adapters/ur/tables.rs` are extracted by
`scripts/extract_ur_vectors.py`, not typed. BCR files from
`raw.githubusercontent.com/BlockchainCommons/Research/master/papers/`
(commit `6657889891d1c3395c19eae61e3e5c0336b91ac6` for bcr-2020-005), test files from
`raw.githubusercontent.com/BlockchainCommons/URKit/master/Tests/URKitTests/`
(commit `ebba59b2e1538cb368d98147dd58c452e6d1dc47`, BSD-2-Clause Plus Patent,
used as data), the CRC page from `learn.microsoft.com` ([MS-ABS] 5.1, the page
BCR-2020-012 cites):

| Source | SHA-256 |
|---|---|
| bcr-2020-005-ur.md | `2087e74f503690cd9c25826dbc24deb2932932d8cbbe6038266e8e86856bd40d` |
| bcr-2020-012-bytewords.md | `4c5dcb4c0d1a2201819867fb50274e53eb10a4e354b94cb245b4eeb825929f68` |
| bcr-2024-001-multipart-ur.md | `6a5364bf7b0e12041f7c86a12392070c1f2cf6fabe55b4ed02c90c22c13e509c` |
| URTests.swift | `c4407d5e84a96946c428b9edc32e9b848e8c1daa3402c6ce045ec8257fe001dd` |
| BytewordsTests.swift | `248f9c99545206cff1a44a7aa82c40d402974187833e7dfcdb5ef5de8b9cda96` |
| TestUtils.swift | `42e7ac5c6b87317258cb1607abc2bad20c8d93183a064e4927be79fed8aa813e` |
| ms-abs-crc32.html | `f6aa2031a98b892629be02a96cbc2c124d86cb358ed767a242ccb49a50630a25` |

## Tests

- `tests/b1_node_link.rs`: the plan's B1 end state. Wallet node and signer
  node exchange 100 SpendRequest/SpendResponse pairs over the in-process node
  channel (`cairn-sim`) with 20% independent loss each way; every pair is
  answered exactly once, 90 approved (each signature verified against the
  BIP-143 digest) and 10 rejected by the user; both sessions end Paired; every
  sealed message key is distinct across both nodes. Four seeds.
- `tests/vectors.rs`: all 34 BIP-174 parser vectors (20 invalid refused, each
  for its reason; 10 valid parsed and re-serialized byte for byte, except
  "unknown types", refused on purpose; 4 signer-check cases parsed), both
  BIP-143 P2WPKH digests with every intermediate hash, the BIP's signatures
  verified, and the BIP-173 version 0 addresses.
- `tests/codec.rs`, `tests/ferry.rs`, `tests/signer.rs`: property and fuzz
  tests. Random bytes, truncations, bit flips; payloads under 25 to 30% loss
  with duplicates and reordering arrive once, in order; random frame
  sequences, random and mutated PSBTs and random user events never panic,
  never produce a signature without the matching Confirm in AwaitingConfirm,
  and never put the key's bytes in any body.
- `tests/node_capped.rs`: at the send cap the refused body stays with the
  ferry and the message does not fail.
- `tests/ur.rs`: all BCR-2024-001 vectors (CRC-32, Xoshiro256**, sampler,
  degree and fragment choosers, shuffle, partition, part CBOR, encoder,
  decoder), BCR-2020-012 and URKit bytewords vectors, URKit's UR strings
  (single part and 20 multipart parts), round trips under loss, duplication
  and reordering, malformed strings, every one-letter mutation of a part, and
  fuzzing (proptest) for no panic and decoder memory under 256 KiB.
- `tests/envelope.rs`: layout, strict refusals, reassembly under any chunking,
  fuzzing.
- `tests/e2e_carriers.rs`: wallet, UR parts or envelopes, signer, response,
  wallet verifies each signature (approve and user reject).
- `tests/node_ids.rs`: an unbound ferry is refused; a sender that reboots and
  builds a new ferry never reuses an id the receiver already delivered.
- `tests/node_repair.rs`: after an in-person re-pair a stale ferry never acks
  a request that did not arrive, a message reaches the application once, a
  stale wallet ferry is replaced with its queue reported Failed, and a stale
  display signs nothing.
- `tests/node_reboot.rs`: a signer that reboots before its Done reaches the
  wallet shows the retransmitted request again and signs only on a fresh
  Confirm of that display; the wallet gets one response.

## Not done (later)

Camera capture, real USB and BLE I/O, the multi-carrier power-loss
simulation, mainnet or testnet use. Inputs other than P2WPKH, other sighash
types, Taproot and Bech32m outputs, P2PKH and P2SH outputs, PSBT version 2,
BIP-32 derivation (the signer holds one key), and a regtest address prefix
("bcrt" is not in a BIP; v1 shows "tb"). The desktop demo is the crate
`cairn-wallet-demo` (host only).

## Dependencies

S7b added none to this crate: UR is written here because the `ur` crate needs
`bitcoin_hashes` (CC0-1.0), which the licence gate refuses; `sha2` (already
here) seeds the fountain code's PRNG.

- `cairn-core`, `cairn-primitives`, `cairn-store` (workspace): the node the
  adapter drives, and the `Entropy` and `Medium` traits its type names.
  S7a added two read-only accessors to `cairn-core`: `Node::send_position`
  (and `Session::next_send_position`) for the ferry's first id, and
  `Node::session_th` (and `Session::transcript_hash`), the public pairing
  transcript hash the ferry is bound to. Neither returns key material.
- `k256` =0.14.0 (Apache-2.0 OR MIT), `default-features = false`, `ecdsa`:
  pure-Rust `no_std` secp256k1 ECDSA with RFC 6979 nonces. Chosen because the
  `secp256k1` and `bitcoin` crates are CC0, which the licence gate does not
  allow.
- `ecdsa` =0.17.0 (Apache-2.0 OR MIT), feature `der` only: the DER encoding of
  signatures that PSBT_IN_PARTIAL_SIG carries (already in `k256`'s tree).
- `ripemd` =0.2.0 (MIT OR Apache-2.0): RIPEMD-160 for HASH160 (P2WPKH key
  hashes, PSBT preimage checks).
- `sha2` =0.11.1 (MIT OR Apache-2.0, already in the workspace): SHA-256 and
  double SHA-256.
- New in the tree through `k256` and `ecdsa`, all RustCrypto, Apache-2.0 OR
  MIT: `crypto-bigint` 0.7.11, `elliptic-curve` 0.14.3, `ff` 0.14.0, `group`
  0.14.0, `primefield` 0.14.0, `primeorder` 0.14.0, `rfc6979` 0.6.0, `sec1`
  0.8.1, `wnaf` 0.14.1: field and group arithmetic, deterministic nonces and
  SEC1 point encoding that secp256k1 ECDSA needs.
- Dev only: `cairn-sim` (the seeded lossy channel), `cairn-store` with
  `test-util` (in-memory medium), `proptest` =1.12.0 (property tests).
