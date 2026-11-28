# cairn-mailbox

> **Experimental. Not built yet. No security claim.** This crate is a compile
> skeleton written by the oracle session of plan unit S1-U1
> (`docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`): every
> function that needs behaviour returns a "not implemented" error. Nothing in
> it has been reviewed, by a human cryptographer or by anyone else.

What it will be: the client side of the experimental internet slice. `no_std`
with `alloc`, `forbid(unsafe_code)`, builds for `riscv32imac-unknown-none-elf`.
In S1-U1: the cell envelope (draft `docs/spec-drafts/v0.4/internet-slice.md`
section 3, ruling R7-C10) and a minimal queue client (PUT, FETCH with
`after_seq`, DELETE; the fetch cycle and delete rule of section 4.6). It owns
no socket: it takes a `Transport` and a `CoreSink`.

The API target, the units and the vectors are in
`stages/02_build/loop/s1/progress.md`, `conformance/tests/s1.rs` and
`tests/vectors/` (protected; `tests/vectors/SOURCE.md`).

Dependencies (one line each):

- `cairn-core`: the `Disposition` the node returns for each frame (plan unit S1-U1a).
- `cairn-primitives`: HKDF, HMAC, SHA-256 and AES-256-GCM-SIV.
