# cairn-accept

Host-only (std) harness: a seeded two-device conversation driver, an invariant checker, the `demo` binary and the `accept` binary. It is excluded from the bare-metal build.

What it runs: two `Node`s, each provisioned by a test phone (`cairn-sim`, KEY_REPORT then CERT_INSTALL) and paired over a lossless in-memory pairing link (half the conversations in optical mode, half in sas mode, chosen by seed; the hello promotes R; any pairing failure is a violation), then one lossy `cairn-sim` channel per direction, messages both ways, seeded power loss on either node (some torn), reboot from the kept medium, then a lossless drain and one probe message each way. Epoch 0 only. Not built: no ratchet healing (spec section 9), no post-quantum rekey or Braid (section 10), no radio, and a test phone instead of a real phone app. No security claim is made.

Dependencies (one line each):

- `cairn-core` (feature `pairing`): the `Node` under test, with provisioning and pairing.
- `cairn-store` (feature `test-util`): the in-memory medium with power-loss injection.
- `cairn-sim`: the seeded lossy channel and the test phone.
- `cairn-primitives`: the `Entropy` trait the node boots with.
- `cairn-airtime`: LoRa parameters, so the channel enforces the 255-byte PHY limit (`send_checked`).
- `rand_chacha` (already in the tree through `cairn-sim`): the scenario's own seeded random stream and the node's test entropy.

Drain (the controller's ruling, 2026-11-22): spec 7.6 recovers a dead direction only through traffic (rule (b), then rule (g), about two blocks of frames per side). So after the lossy part, with loss off, both sides alternate messages until each side has delivered a message the peer sent after the drain began, or until 128 messages per side. Then one probe each way; a probe not delivered is a violation.

Open finding: the three `#[ignore]`d tests in `tests/smoke.rs` still fail under this drain (128 messages per side, no heal). Neither side sends a RESYNC during the drain, so rule (b) never fires. `Session::heard_this_block` (`cairn-core/src/session.rs`) is cleared only inside `take_resync`'s block-skip loop, never when `send` enters a new block, so after any message has once been heard it stays true and the quiet-block test never passes. The fix is pending on branch `s1/rule-b`; until it is merged, `make accept-smoke` and `make accept` still report these liveness violations (`ProbeNotDelivered`), and the three ignored seeds stay ignored.

Invariants checked (`checker.rs`): no (direction, counter) sealed twice across reboots; no body delivered twice; every delivered body was sent by the peer; no Deliver precedes its commit; provisioning and pairing end with both sessions Paired; after the drain both probes are delivered and no session is halted; no oversize frame and every send used `send_checked`.
