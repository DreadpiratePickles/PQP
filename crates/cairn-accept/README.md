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

Drain (the controller's ruling, 2026-11-22): spec 7.6 recovers a dead direction only through traffic (rule (b), then rule (g), about two blocks of frames per side). So after the lossy part, with loss off, both sides alternate messages until each side has delivered a message the peer sent after the drain began, or until 128 messages per side. Then one probe each way; a probe not delivered is a violation.

Open finding: the three `#[ignore]`d tests in `tests/smoke.rs` still fail under this drain (128 messages per side, no heal). Neither side sends a RESYNC during the drain, so rule (b) never fires. `Session::heard_this_block` (`cairn-core/src/session.rs`) is cleared only inside `take_resync`'s block-skip loop, never when `send` enters a new block, so after any message has once been heard it stays true and the quiet-block test never passes.

Invariants checked (`checker.rs`): no (direction, counter) sealed twice across reboots; no body delivered twice; every delivered body was sent by the peer; no Deliver precedes its commit; after the drain both probes are delivered and no session is halted; no oversize frame and every send used `send_checked`.
