# cairn-accept

Host-only (std) harness: a seeded two-device conversation driver, an invariant checker, the `demo` binary and the `accept` binary. It is excluded from the bare-metal build.

What it runs: two `Node`s started from one shared test seed (no pairing wiring yet), one lossy `cairn-sim` channel per direction, messages both ways, seeded power loss on either node (some torn), reboot from the kept medium, then a lossless drain and one probe message each way. Epoch 0 only: no ratchet healing, no Braid, no radio.

Dependencies (one line each):

- `cairn-core`: the `Node` under test.
- `cairn-store` (feature `test-util`): the in-memory medium with power-loss injection.
- `cairn-sim`: the seeded lossy channel.
- `cairn-primitives`: the `Entropy` trait the node boots with, and `SecretBytes` for the shared seed.
- `cairn-airtime`: LoRa parameters, so the channel enforces the 255-byte PHY limit (`send_checked`).
- `rand_chacha` (already in the tree through `cairn-sim`): the scenario's own seeded random stream and the node's test entropy.

Invariants checked (`checker.rs`): no (direction, counter) sealed twice across reboots; no body delivered twice; every delivered body was sent by the peer; no Deliver precedes its commit; after the drain both probes are delivered and no session is halted; no oversize frame and every send used `send_checked`.
