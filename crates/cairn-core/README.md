# cairn-core

Epoch-0 message chains and frames for specification §3, §4.2, §7.1 to §7.5 and §12.

Chains and frames do no input or output. An epoch-0 [`Session`] derives the five
keys of §9.1 from `S_0`, erases `S_0`, and sends or receives DATA through
`cairn-store`. A frame or a body is returned only after the commit that records
it. Entering a block commits `send_lease = j + 1` before the block's entries
are derived. The receive chain stores unused entries of block `b` and
`BK_(b+1)`; entries of `b+1` and `BK_(b+2)` are derived into RAM on load.

Resync (§7.6) is `resync.rs`. A RESYNC never announces block 0. The send cap
is `A + 239` for user traffic and `A + 255` for a fresh RESYNC while capped.
The reply limiter is RAM only. `Session::take_resync` commits before it
returns a frame. `Session::send` still returns a DATA frame and does not
insert a RESYNC, so the epoch-0 tests keep their meaning; the node calls
`take_resync` first. The classical ratchet (§9) and the Braid (§10) are not
in this crate yet.

## Dependencies

| Dependency | Why |
|---|---|
| `cairn-chunk` =0.0.0 | Erasure-coded chunks for the Braid objects in §10.2 and §11. |
| `cairn-primitives` =0.0.0 | HKDF-SHA-256, AES-256-GCM-SIV, and incremental ML-KEM-768, which §4.2, §7.1 and §10 name. |
| `cairn-store` =0.0.0 | The epoch-0 session commits hot and cold records through it. |
| `zeroize` =1.9.2 | Wipes entry nonces, derived keys and plaintext copies. Same crate the primitives use. |
