# cairn-accept

Host-only (std) harness: a seeded two-device conversation driver, an invariant checker, the `demo` binary and the `accept` binary. It is excluded from the bare-metal build.

What it runs: two `Node`s, each provisioned by a test phone (`cairn-sim`, KEY_REPORT then CERT_INSTALL) and paired over a lossless in-memory pairing link (half the conversations in optical mode, half in sas mode, chosen by seed; the hello promotes R; any pairing failure is a violation), then one lossy `cairn-sim` channel per direction, messages both ways, seeded power loss on either node (some torn), reboot from the kept medium, then a lossless drain and one probe message each way. The nodes run the classical ratchet (section 9). Not built: no post-quantum rekey or Braid (section 10), no radio, and a test phone instead of a real phone app. AI-reviewed only, no human cryptographer; the independent review of the ratcheting node (M7 slice) is open. No security claim is made.

Dependencies (one line each):

- `cairn-core` (feature `pairing`): the `Node` under test, with provisioning and pairing.
- `cairn-store` (feature `test-util`): the in-memory medium with power-loss injection.
- `cairn-sim`: the seeded lossy channel and the test phone.
- `cairn-primitives`: the `Entropy` trait the node boots with.
- `cairn-airtime`: LoRa parameters, so the channel enforces the 255-byte PHY limit (`send_checked`).
- `rand_chacha` (already in the tree through `cairn-sim`): the scenario's own seeded random stream and the node's test entropy.

Drain (the controller's ruling, 2026-11-22): spec 7.6 recovers a dead direction only through traffic (rule (b), then rule (g), about two blocks of frames per side). So after the lossy part, with loss off, both sides alternate messages until each side has delivered a message the peer sent after the drain began, or until 128 messages per side. Then one probe each way; a probe not delivered is a violation.

Closed finding: seeds 5048, 5000 and 5201 once failed under this drain because rule (b) never fired (`heard_this_block` was not cleared at block entry). With ruling G1 (branch `s1/rule-b`) and the lease fix of ruling G3 (branch `s1/final`) all three are clean and run un-ignored in `tests/smoke.rs`; `make accept-smoke` on 2026-11-22 reported 0 conversations with violations in each of its four cells.

Open finding M7-F1 (2026-11-25): `make accept-smoke` exits non-zero. Seed 4008 of the 40% bursty cell ends with `ProbeNotDelivered`; the other 799 conversations are clean. When the radio swaps every RESYNC with the message released after it, the message moves the window first and the RESYNC is dropped, so rule (g) never acts. The commit before this change fails at the same seed, and over 1,000 other conversations of that cell it has 8 such violations, this code 3. The checker, the drain and the window are unchanged; a ruling is needed (`stages/02_build/loop/m7/progress.md`). The seed is pinned by an ignored test in `tests/smoke.rs`.

Invariants checked (`checker.rs`): no message entry (direction, counter) sealed twice across reboots; no resync entry (direction, epoch, block) sealing two different frames across reboots, where every fresh RESYNC seal is an audit event with the frame's digest, boot RESYNCs included (the driver boots with the audit hook in place), and a byte-identical retransmission counts as one frame; no body delivered twice; every delivered body was sent by the peer; every Deliver a node call outputs is matched by an `Opened` event of that same call, which the core emits only after the receive commit, so a body output by a call whose commit failed or never ran is reported (the order inside one call is not observable: a call's outputs are released when it returns); provisioning and pairing end with both sessions Paired; after the drain both probes are delivered and no session is halted; no oversize frame and every send used `send_checked`; a node's sending epoch never goes back.

Ratchet steps. The driver reads each session's sending epoch (`Node::sessions`) after every call and records each change; `Stats::steps` is the lower of the two final epochs, the steps both sides completed. `NeverStepped`: the node that holds the turn of epoch e sealed more than 32 message frames under it (the cadence of section 9.1), its final probe, so a proposal, was delivered, and the peer is still in epoch e. `accept` prints the steps and the throughput of a cell and also fails it when at least one conversation was long enough that it must step (I sealed more than 32 message frames under epoch 0) and none stepped. `demo` fails below two steps, one proposed by each side. The steps are those of the classical ratchet only; nothing here tests recovery from a captured device.
