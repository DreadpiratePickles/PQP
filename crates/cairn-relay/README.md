# cairn-relay

> **Experimental. Not built yet. No security claim.** This crate is a compile
> skeleton written by the oracle session of plan unit S1-U1
> (`docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`): every
> function that needs behaviour returns a "not implemented" error. Nothing in
> it has been reviewed, by a human cryptographer or by anyone else.

**Host only (`std`).** Excluded from the bare-metal build, like `cairn-sim` and
`cairn-accept`. Nothing here is deployed and nothing here listens on a socket.

What it will be: the self-hosted mailbox service of the experimental internet
slice. In S1-U1 an in-memory relay with CREATE, PUT (deduplication by cell
digest, quota refusal, nothing evicted), FETCH and DELETE, each with the
ordered checks of draft `docs/spec-drafts/v0.4/internet-slice.md` section 4.3,
commit before acknowledge on its store, and a crash-injection hook on the
in-memory store; plus an in-process transport (`InProcessLink`, a pair of byte
queues in one process).

**The in-process transport is not a network transport.** It exists for tests
and the host harness, it is never built into a node image (this crate is host
only), and it does not carry the link of draft section 5.

The API target, the units and the vectors are in
`stages/02_build/loop/s1/progress.md` and `conformance/tests/s1.rs`.

Dependencies (one line each):

- `cairn-mailbox`: the `Transport` trait the in-process link implements, and the cell digest.
- `cairn-primitives`: SHA-256 for the cell digest the relay deduplicates by.
