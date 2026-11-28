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
- `tests/node_ids.rs`: an unbound ferry is refused; a sender that reboots and
  builds a new ferry never reuses an id the receiver already delivered.
- `tests/node_repair.rs`: after an in-person re-pair a stale ferry never acks
  a request that did not arrive, a message reaches the application once, a
  stale wallet ferry is replaced with its queue reported Failed, and a stale
  display signs nothing.
- `tests/node_reboot.rs`: a signer that reboots before its Done reaches the
  wallet shows the retransmitted request again and signs only on a fresh
  Confirm of that display; the wallet gets one response.

## Not done (S7b and later)

QR/UR, USB and BLE adapters, the desktop demo apps, multi-carrier simulation.
Inputs other than P2WPKH, other sighash types, Taproot and Bech32m outputs,
P2PKH and P2SH outputs, PSBT version 2, BIP-32 derivation (the signer holds
one key), and a regtest address prefix ("bcrt" is not in a BIP; v1 shows "tb").

**Limitation (R7-C8).** The node adapter sizes ferry pieces with
`max_body(profile)`, the core's largest user body for a peer that states the
same profile (`limits(own, Some(own))`). It does not read the limit of the
peer's accepted statement (`Node::max_user_body`). With a peer on a smaller
profile, a piece above that peer's limit is refused by the core
(`BodyTooLong`). Accepted by the controller while the wallet link is parked.

## Dependencies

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
