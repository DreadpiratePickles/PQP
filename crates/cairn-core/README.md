# cairn-core

Epoch-0 message chains and frames for specification §3, §4.2, §7.1 to §7.5 and §12.

Chains and frames do no input or output. An epoch-0 [`Session`] derives the five
keys of §9.1 from `S_0`, erases `S_0`, and sends or receives DATA through
`cairn-store`. A frame or a body is returned only after the commit that records
it. Entering a block commits `send_lease = j + 1` before the block's entries
are derived. The receive chain stores unused entries of block `b` and
`BK_(b+1)`; entries of `b+1` and `BK_(b+2)` are derived into RAM on load.

Resync behaviour (§7.6), the classical ratchet state machine (§9) and the Braid
(§10) are not in this crate yet. `jump_to` walks a receive chain for an
authenticated RESYNC and hashes nothing when the block is already inside the
two-block look-ahead.

## Dependencies

| Dependency | Why |
|---|---|
| `cairn-primitives` =0.0.0 | HKDF-SHA-256 and AES-256-GCM-SIV, which §4.2 and §7.1 name. |
| `cairn-store` =0.0.0 | The epoch-0 session commits hot and cold records through it. |
| `zeroize` =1.9.2 | Wipes entry nonces, derived keys and plaintext copies. Same crate the primitives use. |
