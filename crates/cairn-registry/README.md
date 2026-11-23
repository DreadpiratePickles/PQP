# cairn-registry

Sans-I/O checkpoint-gossip client for the Cairn key registry contract
(`registry/` at the repository root). **Unaudited. The contract is never deployed;
local anvil only. No security claim.** `no_std` with `alloc`, no `unsafe`, builds for
`riscv32imac-unknown-none-elf`. It verifies; it never signs.

Design and rulings: decision of 2026-11-23 in `stages/00_design/output/decisions.md`
and `registry/README.md`.

## Interface

| Item | What it does |
|---|---|
| `IdentityKey::parse` | Parses the spec §5 identity public key frame (version 0x01, suite 0x01, Ed25519 key, ML-DSA-65 key; 1,986 bytes) and computes `identity_fp = SHA-256("cairn/v1/fp/identity" \|\| frame)`. The registry identity is that fingerprint. |
| `entry_message` | The signed message: `"cairn/registry/v1/entry" \|\| chain_id(32) \|\| address(20) \|\| identity(32) \|\| version(u64 BE) \|\| bundle_hash(32)`. Binding chain id and address stops an entry being replayed into another deployment. |
| `verify_entry` | True only if the entry names the key's identity, the signature field is exactly `sig_ed25519 \|\| sig_mldsa65`, and both verify (cairn-primitives `ed25519_verify` strict, `mldsa65_verify` empty context). |
| `resolve` | The latest valid entry of an identity, in log order: invalid entries ignored; version `last + 1` accepted; a replay of an accepted (version, hash) ignored; any other valid entry (second entry for a version, a gap, version 0) is `IdentityConflict`; a tombstone (hash 0) is terminal (`Revoked`). No valid entry is `NotRegistered`. |
| `next_head`, `Checkpoint` | `head' = SHA-256("cairn/registry/v1/head" \|\| head \|\| identity \|\| version \|\| bundle_hash \|\| signature)`, the contract's rule; the genesis head is 32 zero bytes. |
| `bundle_hash` | `SHA3-256("cairn/registry/v1/bundle" \|\| bundle)`. |
| `Client` | `ingest` the log in order (keeps heads for all entries, bodies of watched identities only); `observe(source, checkpoint)` from any number of sources; `confirmed` and `lookup` answer only when no conflict was ever seen, no source is ahead of the local log (`Stale`), and at least `min_sources` (at least 2) distinct sources report exactly the local checkpoint (`NotConfirmed` otherwise). One count with two heads, from any pair of the local log and observations, is `Conflict`: sticky, every later call refuses, and `conflict()` returns the evidence. |

Every error is a refusal with no partial result (R9). Bounds: `max_entries`,
`max_observations`, and the contract's 4,096-byte signature bound; entries the
contract would refuse are `MalformedEntry` (the source serving them lies).

## Labels

`cairn/registry/v1/entry`, `cairn/registry/v1/head` and `cairn/registry/v1/bundle`
are registry-local. They are not in the v0.3 label registry (spec §3, frozen), which
covers the wire protocol; they start `cairn/registry/`, so none is a prefix of a v0.3
label or the reverse. Registering them is a finding for spec v0.4.
`cairn/v1/fp/identity` is the v0.3 label, used for its v0.3 purpose.

## Sources of constants

Spec `docs/spec/cairn-wire-v0.3.md`, SHA-256
`24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`: label line 73,
frame lines 137 to 142, `identity_fp` line 144, Ed25519 sizes line 46, ML-DSA-65
sizes line 47. Key and signature lengths in code come from the libraries' types
(cairn-primitives); `tests/resolve.rs` `sizes_match_spec` asserts them against the
spec lines.

## What the tests show

- `tests/split_view.rs`: the plan's C2 end state. A malicious operator shows Bob a
  view in which the victim's key rotation is replaced by junk (same count). Without
  gossip Bob's own resolution would return the stale key; with gossip, Alice and Bob
  (and Bob through an independent relay) both detect one count with two heads and
  refuse. A withheld suffix makes Bob `Stale`; filling it with junk later is a
  conflict; the operator alone never confirms.
- `tests/resolve.rs`: forged entries in every form (junk, another key, truncated,
  overlong, other deployment, tampered field, only one of the two signatures valid)
  never block or replace the holder; equivocation, gaps and version 0 fail closed;
  replays are ignored; revocation is terminal and works after key theft.
- `tests/client.rs`: ordering, bounds, confirmation rules, sticky conflict.
- `tests/props.rs`: random junk interleaved with the holder's entries never changes
  the result and never panics the client; random checkpoints never confirm a head
  other than the real one.
- `tests/fixture.rs`: `registry/test/fixtures/entries.json` is what this crate
  generates; the Foundry test appends it and gets the same heads.

## What this does not claim

Not audited; not a security claim. The independence of sources is the caller's
duty (the client counts distinct `SourceId`s). A log spammed past `max_entries`
makes clients refuse (availability, at the spammer's gas cost). A client that only
ever hears one source never confirms. The identity public key reaches the client
off chain (plan C3); the registry does not distribute it.

## Dependencies

- `cairn-primitives` (workspace): SHA-256, SHA3-256, Ed25519 and ML-DSA-65
  verification.
- Dev only, all already in the lock file at these versions: `ed25519-dalek` =3.0.0
  (BSD-3-Clause) and `ml-dsa` =0.1.2 (Apache-2.0 OR MIT), test signers with
  deterministic keys, as in cairn-sim; `proptest` =1.12.0 (MIT OR Apache-2.0),
  property tests.
