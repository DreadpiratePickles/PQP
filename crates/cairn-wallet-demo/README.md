# cairn-wallet-demo

> **Unreviewed. Unaudited. Regtest-style test data and test keys only. Not for real funds.**
> No human cryptographer has reviewed this code or the Cairn specification (gate G3).
> Every key is a labelled test key: the signer's key is the public BIP-143 example key.

Host-only desktop demo (slice S7b) of the wallet link over animated QR. `std`
is allowed here, like `cairn-sim` and `cairn-accept`; the crate is excluded
from the bare-metal build (ruling in `stages/00_design/output/decisions.md`).

- `wallet-demo` builds a P2WPKH PSBT from the fixed test key and a made-up
  UTXO, sends it as a spend request over a simulated Cairn session, prints the
  request as terminal QR codes and writes it as UR strings to a file, then
  reads the signer's response and checks each signature against the BIP-143
  digest.
- `signer-demo` reads the UR parts from a file or stdin, shows the signer's
  own summary (outputs, amounts, fee), asks y/n and writes the response as UR
  strings.
- The session comes from `cairn-sim`'s test phones and a pairing run in each
  process from fixed seeds, so the two processes share one session without a
  real ceremony. This is simulation, not pairing.

`make wallet-demo` runs both non-interactively (`--auto-confirm`) and exits 0;
`make verify` runs it. By hand:

```
cargo run -p cairn-wallet-demo --bin wallet-demo -- --wait-secs 300 &
cargo run -p cairn-wallet-demo --bin signer-demo -- --request wallet-request.ur
```

## Dependencies

- `cairn-core` (feature `pairing`), `cairn-primitives`, `cairn-store`
  (`test-util`), `cairn-sim`, `cairn-wallet-link` (workspace): the node, the
  simulated pairing and the wallet link under demonstration.
- `rand_chacha` =0.10.0 (MIT OR Apache-2.0, already in the workspace): seeded
  test entropy for the simulated nodes.
- `k256` =0.14.0 and `ecdsa` =0.17.0 (Apache-2.0 OR MIT, already in the
  workspace): the wallet verifies the signer's ECDSA signatures.
- `qrcode` =0.15.0 (MIT OR Apache-2.0), no default features: draws a UR part
  as a terminal QR code. New in the tree, no dependencies of its own.
