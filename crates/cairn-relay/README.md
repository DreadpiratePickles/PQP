# cairn-relay

> **Experimental: do not rely on this for safety.** AI-built and AI-checked
> only; no human cryptographer has reviewed it. Nothing is deployed.

Status (2026-11-28): merged into `P=QP` by pull request 64 (plan unit S1-U1);
not on `main`. Reviewed once by a separate AI session
(`stages/03_verify/output/s1_build_review.md`): PASS WITH FIXES, no critical or
high finding open. Fixes for its findings S1B-5 to S1B-13 are on branch
`pqp/s1-u1-fixes` (pull request 67), open and not itself reviewed. The path
exists only in one process over an in-process transport: there is no network
code and nothing is deployed.

**Host only (`std`).** Excluded from the bare-metal build, like `cairn-sim` and
`cairn-accept`. Nothing here listens on a socket.

The self-hosted mailbox service of the experimental internet slice, plan unit
S1-U1. An in-memory relay with CREATE, PUT (deduplication by cell digest, quota
refusal, nothing evicted), FETCH (`after_seq`, lowest first, never deletes) and
DELETE (erases a cell only if its sequence number and digest both match), each
checking in the order of draft
`docs/spec-drafts/v0.4/internet-slice.md` section 4.3 and answering SIZE, NOQUEUE,
CONFLICT, REFUSED, QUOTA or BUSY with nothing changed. A request that changes
state commits once, and the answer is sent only after the commit. The store
(`Store`, `MemStore`) can be told to fail the next commit (the relay then
answers BUSY) or to crash before or after it (the relay answers nothing until
`restart`). Capabilities are compared in constant time. `InProcessLink` is the
in-process transport: one request, one response, with one-shot loss of either,
for tests and the host harness.

**The in-process transport is not a network transport.** It is never built into
a node image (this crate is host only) and it does not carry the link of draft
section 5.

## What it does not give

- **A message can be lost at a power cut during its receipt.** With today's
  core, if the power is cut in the last step of the commit of a received frame,
  the new state is saved but the body was never released, and the relay's copy
  can no longer be opened. The specification allows this (v0.3 §7.4). A
  persistent inbox is being designed to close it; it is not built.
- No link handshake and no authentication of requests on the wire.
- CLOSE and DESTROY (operations 0x05 and 0x06) are not built: they are answered
  SIZE, like any unknown operation. No retention, lifetime, `expired_total` or
  rate policy (`remaining_s` is the whole lifetime, `expired_total` is 0).
- The store is memory: nothing survives the process.
- The relay sees which queue each request names, when, and that a put repeats an
  earlier one. A relay is not trusted with message content (cells are sealed),
  but it can withhold, reorder or erase.
- Queue identifiers come from an injected `IdSource`; the production source
  (an operating-system entropy source) is not part of this unit.

## Dependencies (one line each)

- `cairn-mailbox`: the wire codes and sizes, the `Transport` trait the in-process link implements, the cell digest and the verifier functions.
- `cairn-primitives`: `SecretBytes`, for the constant-time comparison of capabilities.

The API target, the units and the vectors are in
`stages/02_build/loop/s1/progress.md` and `conformance/tests/s1.rs`.
