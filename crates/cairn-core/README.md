# cairn-core

The protocol core: frames, message chains, resync, the classical ratchet and the
ML-KEM Braid, for specification §3, §4.2, §7, §9, §10 and §12.

**State on 2026-11-21: not merged to `main`, and every part failed review.** Four
reviews by separate AI sessions cover this crate: the message chain (no critical
finding, 7 important), resync (6 critical), the classical ratchet (3 critical)
and the Braid (5 critical). The verdicts are
`stages/03_verify/output/m2_message_chain_review.md` to `m5_braid_review.md`.
Resync, the ratchet and the Braid are being rebuilt test-first. Pairing is not
in this crate. The status table in the repository [README](../../README.md#status)
is the current statement.

What the reviews found to hold: the §7.2 and §9.1 derivations and the Braid
authenticator arithmetic match the specification, and on the DATA send and
receive paths the commit came before the frame or the body was released at
every injected power-loss point.

The paragraphs below describe what the code is meant to do. Where a review found
otherwise, the paragraph says so.

## Message chain (`chain.rs`, `frame.rs`, `codec.rs`, `skipped.rs`, `session.rs`)

Chains and frames do no input or output. An epoch-0 [`Session`] derives the five
keys of §9.1 from `S_0`, erases `S_0`, and sends or receives DATA through
`cairn-store`. A frame or a body is returned only after the commit that records
it. Entering a block commits `send_lease = j + 1` before the block's entries
are derived. The receive chain stores unused entries of block `b` and
`BK_(b+1)`; entries of `b+1` and `BK_(b+2)` are derived into RAM on load.

Known defects (M2 verdict): skipped keys are stored and never looked up; a frame
with an unknown tag changes session state; the lease is written before block 0
only; message keys are left in freed heap memory; a halted session still
delivers.

## Resync, §7.6 (`resync.rs`)

A RESYNC never announces block 0. The send cap is `A + 239` for user traffic
and `A + 255` for a fresh RESYNC while capped. `Session::take_resync` returns a
RESYNC frame; `Session::send` returns DATA and does not insert a RESYNC.

Known defects (M3 verdict): `Session::send` never applies the send cap; the
receiver window does not follow the receive position or the epoch; no resync
state is stored, so all of it is lost at a reboot; three paths use one resync
entry for two different plaintexts.

## Classical ratchet, §9 (`ratchet.rs`)

A session built with `Session::establish_ratcheted` proposes a ratchet step on a
cadence. `Session::establish` without an X25519 seed sends DATA only. The absorb
queue type holds at most two keys and refuses a third.

Known defects (M4 verdict): a repeated proposal halts the receiver for good; no
ratchet state is stored, so a reboot after a step kills a direction; a stale
next-epoch key can replace a later sending chain; the absorb queue is not
connected to the session.

## ML-KEM Braid, §10 (`braid.rs`, `braid_machine.rs`)

The authenticator, and a machine that completes one epoch when no chunk is lost
and chunks arrive in order.

Known defects (M5 verdict): the machine is not the §10.3 machine. It sends no
parity chunks, accepts chunks and ACKs of any epoch in any state, stores
nothing, and is not connected to the session. The reviewer estimated that about
a third of the task is built.

## Other modules

`combine.rs` is the generic combiner of §4.2. `labels.rs` is the §3 label
registry. `profile.rs` holds the §12 carrier profiles. `node.rs` is, so far,
only the one place a checked entropy source is constructed; the node itself is
not started.

## Dependencies

| Dependency | Why |
|---|---|
| `cairn-chunk` =0.0.0 | Erasure-coded chunks for the Braid objects in §10.2 and §11. |
| `cairn-primitives` =0.0.0 | HKDF-SHA-256, AES-256-GCM-SIV, and incremental ML-KEM-768, which §4.2, §7.1 and §10 name. |
| `cairn-store` =0.0.0 | The session commits hot and cold records through it. |
| `zeroize` =1.9.2 | Wipes entry nonces, derived keys and plaintext copies. Same crate the primitives use. |
