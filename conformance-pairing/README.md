# cairn-conformance-pairing

Host-only heap scan of the pairing machines (ruling of 2026-11-26, item 2, in
`stages/00_design/output/decisions.md`). Like `conformance/`, this package is
outside the repository's cargo workspace and has its own `Cargo.lock`. It
exists because the conformance package's manifest is frozen and cannot enable
cairn-core's `pairing` feature, and a scan inside cairn-core would need
`unsafe` there.

`tests/pairing_heap_scan.rs` holds a global allocator copied verbatim from
`conformance/tests/m2_heap_scan.rs` (the file names the source lines). It
reads a block just before the block is freed, never after. That file is the
one `unsafe` exception `CLAUDE.md` names for this package. `src/lib.rs` is
empty and forbids `unsafe`.

Its tests pair two nodes in optical and in sas mode, and in sas mode also with
the digits rejected. For each side they assert that no block freed during the
pairing, the hello, and the node's drop holds `PRK_rng`, an ephemeral secret,
a KEM shared secret (sent or received), `ss_frodo`, `S_0` or `B_init`, and on
R also `x_0`. The secrets are computed from the bytes that crossed the wires
and checked against the flights, so a wrong value fails the test.

`tests/c8_pairing_link.rs` (C8 oracle, round 3, proposed ruling R7-C8; no
`unsafe`) pairs two nodes the same way and checks that the capability exchange
completes over the open pairing link. It is `#[ignore]` until the C8 build
lands; the slice review runs it with `-- --ignored`.

`make verify` runs its formatting check, clippy, tests and `cargo deny`.

## Dependencies

Every dependency is a crate of this repository, with no feature beyond the
ones named here.

- `cairn-core` (feature `pairing`): the node and the pairing machines under test.
- `cairn-primitives`: the KEMs and HKDF used to recompute the pairing secrets from the flights.
- `cairn-sim`: the test phone that provisions each node and answers its controller messages.
- `cairn-store` (feature `test-util`): the in-memory medium the nodes boot on.
