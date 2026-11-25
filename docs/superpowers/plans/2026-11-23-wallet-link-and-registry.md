Here's the implementation plan, mapped to the repo's actual state. It's honest about what gates you, the owner, have to hold open, and what work can run in parallel.

---

# Implementation Plan: PQ Air-Gapped Wallet Link + On-Chain Key Registry

**Last updated:** 2026-11-23  
**Repo state:** Phase 0 complete, Phase 1 Tasks 1–8 merged, Tasks 9–13 failed review and rebuilding, Tasks 14–20 not started. No human cryptographer review. No audit.

---

## 0. The dependency graph (what must finish first)

```
┌──────────────────────────────────────────────────────────────┐
│  PHASE 1 CORE (must be PASS before anything below ships)     │
│  ├─ Store fixes       [branch fix/m1-store, not verified]   │
│  ├─ Message chain     [PASS with fixes, on main]             │
│  ├─ Resync            [rebuilding test-first]                │
│  ├─ Classical ratchet [rebuilding test-first]                │
│  ├─ ML-KEM Braid      [rebuilding test-first]                │
│  ├─ Pairing (§5/§6)   [NOT STARTED — Task 14]               │
│  └─ Node layer        [NOT STARTED — Task 15]               │
└──────────────────┬───────────────────────────────────────────┘
                   │ (gate: whole-branch review PASS)
                   ▼
┌──────────────────────────────────────────────────────────────┐
│  WALLET LINK (Idea 3) — new crates, no wire changes          │
│  ├─ cairn-wallet-link (ferry: PSBT/UR ↔ Cairn frames)       │
│  ├─ Signer state machine (accept, display, sign, return)     │
│  └─ Reference apps (QR demo, then LoRa)                      │
└──────────────────┬───────────────────────────────────────────┘
                   │ (gate: human cryptographer design review)
                   ▼
┌──────────────────────────────────────────────────────────────┐
│  KEY REGISTRY (Idea 6) — contract + off-chain client         │
│  ├─ Registry contract (L2, append-only, PQ-signed)            │
│  ├─ Checkpoint gossip client                                 │
│  └─ Wallet-link integration (registry lookup before session) │
└──────────────────┬───────────────────────────────────────────┘
                   │ (gate: contract audit + integration tests)
                   ▼
┌──────────────────────────────────────────────────────────────┐
│  FLAGSHIP DEMO (Moonshot A hybrid)                           │
│  ├─ Satellite downlink integration (commodity)               │
│  ├─ Mesh gateway node                                        │
│  └─ End-to-end field demo                                    │
└──────────────────────────────────────────────────────────────┘
```

**The rule:** nothing in the Wallet Link or Registry crates calls into Cairn core APIs that are still marked FAIL. Pairing is the hard gate — it's not started, and the wallet link *is* pairing.

---

## Phase A: Unblock the foundation ( Weeks 1–6, repo's own critical path)

This is Cairn's Phase 1 rebuild. It is not optional, and it is not parallelizable with wallet work.

### A1. Finish the rebuilds (Tasks 9–13 continuations)

| Unit | State | Next step | Owner gate |
|------|-------|-----------|------------|
| Store (`cairn-store`) | Fixes on `fix/m1-store`, not verified | Merge fixes, run verifier with mutation tests, merge to `main` | You ratify or reverse R7-38/R7-39 |
| Message chain (`cairn-core`) | PASS with fixes, on `main` | Hold — no further action | — |
| Resync | Rebuilding test-first per `revision7_rulings.md` | Implement under new conformance units `m3-*`, fresh review | You ratify the rulings |
| Classical ratchet | Rebuilding test-first | Implement under `m4-*`, fresh review | You ratify the rulings |
| ML-KEM Braid | Rebuilding test-first | Implement under `m5-*`, fresh review | You ratify the rulings |

**Verifiable end state:** `make verify` green, `make conformance-done` green, `make model-phase1` green, and a separate AI session returns PASS on each rebuilt unit with mutation tests.

### A2. Pairing handshake (Task 14) — THE WALLET LINK GATE

This is where the wallet link begins. Pairing is not just "nice to have" — without it, two devices cannot establish the shared root that every subsequent frame depends on.

**What to build:**

- **Device certificates:** Ed25519 + ML-DSA-65 dual-signed, with the public keys for X-Wing static key, ML-KEM-768 static key, and optionally a static FrodoKEM-1344 key (your open decision from `decisions.md`). Certificate format is specified in §5.
- **Pairing flights 1–4:** the four-flight interactive handshake (§6). Optical secret from QR scan + three KEM exchanges (X-Wing, ML-KEM-1024, FrodoKEM-1344) + SAS comparison. Nothing negotiated on the air.
- **Pairing link framing:** after flight 4, the pairing link carries ordinary §7 frames in fast-link records — this is the path the mailbox descriptor will use later.
- **FrodoKEM no-std gate:** before pairing code is written, resolve the open gate (`decisions.md` I-5): either port `frodo-kem-rs` to `no_std`, move FrodoKEM to the phone side, or define a suite without it. This blocks compilation for bare metal.

**Where the code lives:** new module in `cairn-core` or new crate `cairn-pairing` — up to you, but the spec says pairing is part of the core protocol.

**Verifiable end state:** two test processes complete pairing in both role orientations, `make model` still green (model already covers pairing), and the ProVerif P3 property (agreement on root) holds for the new code paths.

### A3. Node layer (Task 15) — the seam between core and application

The node is the runtime that owns the session, drives the carrier, and exposes an API to applications. The wallet link is an application.

**What to build:**

- `Node` struct: holds a `Store`, one or more `Session`s, a carrier adapter trait.
- `Node::send` / `Node::recv`: the entry points. Returns `Err(Capped)` when the send cap is reached (R7-37 ruling).
- Carrier adapter trait: `fn send(&mut self, frame: &[u8])` and `fn recv(&mut self) -> Option<Vec<u8>>`. Initial implementations: in-process channel (for tests), and the fast-link record (for internet/mailbox later).
- Boot rule: load store, seal boot RESYNC for each session, pace their transmission per carrier profile.

**Verifiable end state:** the 10,000-conversation simulation at 20% and 40% loss runs through the Node API with no dead session and no key reuse.

### A4. Test vectors and conversation suite (Tasks 16–18)

- JSON test vectors for every frame type, every failure row, every derivation.
- A held-out conversation suite: scripted multi-turn exchanges that the implementers never see during development, used by the verifier.
- `make accept` exits 0.

**Verifiable end state:** a fresh clone, `cargo test --workspace --locked`, `make verify`, `make conformance-done`, `make model`, `make accept` — all green.

### A5. Whole-branch review (Task 19)

A separate AI session reviews the entire Phase 1 branch: spec, model, code, tests, vectors. Verdict must be PASS.

**Then: human cryptographer design review.** This is the gate you hold. The README lists four open questions that need human eyes before any wallet ships:
1. Does chunked-Braid transport keep Braid properties?
2. Is the absorb-flag forgery limit stated enough?
3. Does §7.6 permit resync entry reuse? (The rulings may have closed this; the reviewer decides.)
4. Does the SAS pairing argument hold?

**No wallet code is written before this gate opens.** The reason is liability: a wallet that ferries PSBTs through unaudited crypto is a high-value target, and the report's own scoring gives "audit + no sale" its highest marks.

---

## Phase B: The wallet link (Idea 3) ( Weeks 7–14, after Phase A PASS)

This phase builds on top of the verified core. It introduces **no wire-format changes** — it is an application layer over Cairn sessions.

### B1. `cairn-wallet-link` crate — the ferry

**Responsibility:** convert between wallet/signer application data and Cairn frames.

**Modules:**

| Module | What it does |
|--------|-------------|
| `ferry` | Takes a byte payload (PSBT, signed PSBT, text message), chunks it into one or more Cairn DATA frames, and reassembles on the other side. Enforces max payload size per carrier profile. |
| `adapters::qr` | QR code encoder/decoder. Splits a Cairn frame into a sequence of UR-compatible QR codes (animated, if the frame exceeds one QR's capacity). Uses `ur` crate or hand-rolled fountain coding. |
| `adapters::usb` | HID/serial byte pipe. Wraps Cairn frames in a simple length-prefixed envelope. |
| `adapters::ble` | Optional. GATT characteristic byte pipe. Same envelope. |
| `adapters::node` | Uses the Node layer directly — for when wallet and signer are processes on the same machine, or LoRa-linked. |
| `psbt` | PSBT parser/validator (minimal: check version, global map, input/output count, sighash types). Not a full Bitcoin validator — that's the signer's job. |
| `protocol` | Application-level message types: `SpendRequest { psbt: Vec<u8> }`, `SpendResponse { signed_psbt: Vec<u8>, decision: Approve | Reject }`, `Ping`, `IdentityChallenge`. Serialized with `minicbor` or hand-rolled to keep `no_std`. |

**Key design decisions:**

- **No message queue in the core** (R7-37 already ruled this). The wallet link holds its own outgoing queue at the application level. If `Node::send` returns `Capped`, the wallet retries later.
- **Signer screen is the trust boundary.** The signer parses the PSBT, displays outputs/amounts/fee on its own screen, and the user confirms *there*. The phone wallet cannot lie about the transaction because the signer verifies independently.
- **Replay protection is free.** It comes from the Cairn session — old frames find no live key. The wallet link does not add its own nonce layer.

**Verifiable end state:** two test processes, one playing wallet and one playing signer, exchange 100 SpendRequest/SpendResponse pairs over an in-process Node channel with 20% injected loss, zero dead sessions, zero key reuse.

### B2. Signer state machine

A minimal `no_std` state machine for the signing device:

```
Idle ──► Receiving ──► Displaying ──► AwaitingConfirm ──► Signing ──► Sending ──► Idle
                              │                              │
                              └────── Reject ────────────────┘
```

- **Receiving:** accumulate Cairn frames until a complete SpendRequest is reassembled.
- **Displaying:** parse PSBT, render human-readable summary (pay-to addresses, amounts, fee rate).
- **AwaitingConfirm:** wait for physical button press (or touchscreen tap).
- **Signing:** sign each input with the appropriate key, build signed PSBT.
- **Sending:** fragment signed PSBT into Cairn frames, hand to Node.

**Security property:** the signer never reveals its private keys, never signs without user confirmation, and never trusts the phone's display.

**Verifiable end state:** fuzz test the state machine with random frame sequences, random PSBTs, and random user inputs; no panic, no unauthorized signature, no key leak.

### B3. Reference applications

**App 1: Desktop QR demo (ship first)**

Two binaries in `cairn-wallet-link/apps/`:

- `wallet-demo`: terminal UI. Build PSBT from a test descriptor, show QR, wait for response.
- `signer-demo`: terminal UI. Scan QR (via camera or file), show PSBT summary, prompt y/n, show response QR.

This is the "90-second demo" that proves the stack works without radio hardware.

**App 2: Phone + LoRa signer (later)**

- Phone app (Flutter or native) uses the QR adapter for pairing, then switches to Node + fast link for daily use.
- Signer is an ESP32-S3 + screen + SX1262. Runs the core `no_std`, the signer state machine, and the LoRa carrier adapter.

This depends on Phase 3 (firmware), which depends on Phase 2 (contacts/groups), which depends on Phase 1 PASS. So this is **Phase 3.5**, not Phase B.

---

## Phase C: The key registry (Idea 6) ( Weeks 10–16, partially parallel with B)

The registry can be designed and contract-audited in parallel with wallet-link coding, because the client side is just a lookup that feeds into pairing.

### C1. Registry contract (L2)

**Chain choice:** an L2 with low fees and native account abstraction — Base, Arbitrum, or Optimism. The contract is tiny; fees are negligible for checkpoint writes.

**Contract spec:**

```solidity
// Pseudocode — actual implementation in Solidity or Rust (Stylus)
contract CairnKeyRegistry {
    struct Entry {
        bytes32 keyBundleHash;   // SHA3-256 of the Cairn key bundle
        uint64 version;          // Monotonic, starts at 1
        bytes pqSignature;       // ML-DSA-65 signature over (identity || hash || version)
        uint256 timestamp;
    }
    
    mapping(bytes32 identity => Entry[]) public history;
    mapping(bytes32 identity => uint64) public latestVersion;
    
    // Only the holder of the PQ identity key can publish
    function publish(
        bytes32 identity,
        bytes32 keyBundleHash,
        bytes calldata pqSignature,
        uint64 version
    ) external;
    
    // Tombstone: hash = 0, version = latest + 1
    function revoke(bytes32 identity, bytes calldata pqSignature) external;
    
    // Checkpoint: Merkle root of all (identity, latestHash) pairs
    function checkpoint() external view returns (bytes32 root, uint256 blockNumber);
}
```

**Key properties:**
- Append-only history. Old entries are never deleted.
- Only hashes on chain. Key bundles live off-chain (IPFS, mailbox, email).
- PQ signatures make the registry itself quantum-safe.
- Version monotonicity prevents rollback attacks.

**Verifiable end state:** contract deployed to testnet, fuzz tests for every access path, gas measurement under 100k gas per publish.

### C2. Off-chain checkpoint gossip client

**Problem:** how does a wallet know the registry hasn't shown different keys to different users (split-view attack)?

**Solution:** clients gossip the latest checkpoint root they know. If two honest clients disagree, it's an alarm.

**Design:**

- `CheckpointGossip` service: lightweight daemon or library function.
- Sources: L2 RPC (direct), Nostr relay (redundant), or mesh broadcast (for offline users).
- Rule: a wallet opens a session only with a key whose hash matches the latest checkpoint for that identity, and the checkpoint is confirmed by at least one independent source.

**Verifiable end state:** simulation of a malicious registry operator trying a split view; honest clients detect the conflict and refuse to proceed.

### C3. Wallet-link integration

When a wallet wants to open a session with a remote contact:

1. Look up `identity` in registry → get `latestVersion` and `keyBundleHash`.
2. Fetch key bundle from off-chain storage (IPFS hash in the registry event, or from the contact directly).
3. Verify `hash(bundle) == keyBundleHash`.
4. Run **remote pairing** (SAS over a call, or invitation link) using the bundle's public keys.
5. Session established. Registry is no longer needed for this contact.

**Registry is used for:**
- Initial discovery ("what keys does this person have right now?")
- Revocation ("has this key been superseded?")
- Audit ("show me the history of this identity's keys")

**Not used for:** routing, messaging, or any real-time function.

---

## Phase D: Integration and demo ( Weeks 15–20, after B and C)

### D1. Multi-carrier session simulation

Before radio hardware, simulate a wallet-signer session that uses **both** QR (for pairing) and in-process fast-link (for daily messaging). This validates the "carrier handoff" design from `internet_carrier.md`.

- Pair over QR (in-person).
- Exchange 50 messages over fast link.
- Inject a "power loss" on the signer side, reboot, resume.
- Verify no key reuse, no session death.

### D2. The flagship demo: satellite down, mesh up

This is the Moonshot A hybrid, now that the wallet link exists.

**Setup:**
- Local `bitcoind` syncing from Blockstream Satellite (commodity hardware, no Cairn code).
- Phone wallet (watch-only) builds PSBT.
- Wallet link sends PSBT to signer over Cairn session (QR for demo, LoRa for real).
- Signer returns signed PSBT.
- Phone hands signed tx to ESP32 node as Cairn frames.
- Node relays over mesh to gateway.
- Gateway broadcasts to mempool.

**What Cairn contributes:** the confidential, replay-proof, PQ-safe channel between wallet and signer, and the opaque relay of the signed transaction over the mesh.

**What is commodity:** the satellite receiver, `bitcoind`, the mesh firmware (Meshtastic/MeshCore), the gateway's internet connection.

### D3. Documentation and audit preparation

- Security whitepaper: the combined system's threat model, including the registry's trust assumptions.
- API documentation for `cairn-wallet-link`.
- Test vectors for the wallet-link protocol messages.
- Audit scope: core crypto (already planned) + wallet-link ferry + registry contract.

---

## The gating checklist (what must be true to proceed)

| Gate | What it means | Who holds it |
|------|-------------|------------|
| **G1: Core rebuild PASS** | Store, resync, ratchet, Braid all pass independent review with mutation tests | You ratify rulings, AI sessions execute |
| **G2: Pairing works** | Two devices complete in-person pairing, model P3 holds | AI sessions build, you review |
| **G3: Human crypto review** | A human cryptographer reviews spec v0.3 (or v0.4) and the four open questions | **You find and pay the reviewer** |
| **G4: Wallet link demo** | Desktop QR demo exchanges PSBTs end-to-end | AI sessions build |
| **G5: Registry contract audit** | Contract audited by a Solidity security firm | **You fund and scope the audit** |
| **G6: Field demo** | Satellite + mesh + wallet link works in a real no-internet environment | You organize the field test |
| **G7: Public release** | Code open, whitepaper published, no security claims beyond what's proven | **Your decision** |

---

## Honest timeline estimate

| Phase | Duration | Calendar (starting now) | Risk |
|-------|----------|------------------------|------|
| A1: Rebuilds | 3–4 weeks | Dec 2026 | Medium — mutation testing is slow |
| A2: Pairing | 2–3 weeks | Jan 2027 | High — FrodoKEM no-std gate |
| A3: Node | 1–2 weeks | Jan 2027 | Low — mostly plumbing |
| A4: Vectors + suite | 2 weeks | Feb 2027 | Low — mechanical |
| A5: Review + human crypto | 2–4 weeks | Feb–Mar 2027 | **High — depends on reviewer availability** |
| B1–B3: Wallet link | 4–6 weeks | Mar–Apr 2027 | Medium — QR adapter complexity |
| C1–C3: Registry | 3–4 weeks (parallel) | Mar–Apr 2027 | Low — contract is small |
| D: Integration + demo | 3–4 weeks | Apr–May 2027 | Medium — hardware logistics |

**Realistic ship date for the wallet link reference implementation:** May 2027, assuming the human cryptographer review happens in February and finds nothing that requires a spec revision.

**What accelerates it:** dropping FrodoKEM from the pairing suite (saves the no-std port), funding the crypto reviewer now so they're booked, and running the registry contract work in parallel starting immediately.

**What kills it:** a spec-breaking finding in the human review, or the resync/ratchet/Braid rebuilds uncovering a design flaw that requires v0.4 before pairing can be specified.

---

## What you should decide this week

1. **FrodoKEM:** Keep it (fund the no-std port or accept it stays phone-side) or drop it from suite 1? This gates pairing.
2. **Human cryptographer:** Who, when, and what's the budget? The four open questions need answers before wallet code is written.
3. **Registry chain:** Which L2? This gates contract development.
4. **Remote pairing:** Ship in-person only for v1, or include remote SAS from day one? Remote SAS is a v0.4 item and pushes the spec revision.

The rest is execution.

---

## Corrections against the repo (2026-11-22, controller)

The owner's text above is kept unchanged. Where it disagrees with the repository or the frozen specification (`docs/spec/cairn-wire-v0.3.md`), this section holds, and code and later plans follow it.

**Phase A states (§0, A1 to A3) are out of date.**
- Store: not "fixes on `fix/m1-store`, not verified". The store aligned to rulings R7-19 to R7-23, R7-38 and R7-39 was reviewed and merged as PR #17 (`5576a3a`). R7-40 (a failed create poisons the store) is PR #22. R7-38 and R7-39 remain controller rulings that the owner may reverse.
- Pairing (Task 14) and the node (Task 15): not "not started". Both are built in speedrun slice S1 (PR #23, branch `s1/fixes`): certificates, controller messages, the four flights, both §6.4 machines in optical and sas mode, provisioning, a sans-I/O `Node`, and a simulated two-device conversation with `make demo` and `make accept-smoke`. One Opus review gave PASS WITH FIXES, and its blocking finding is fixed.
- Resync, ratchet and Braid follow the adopted rebuild plan (`docs/superpowers/plans/2026-11-21-cairn-phase1-rebuild.md`) in its dependency order, F0 then M3, M4 and M5 (`decisions.md`, 2026-11-22). The F0 and M3 oracles are written on branches `oracle/f0` and `oracle/m3` and are not frozen.

**The FrodoKEM gate (A2, "FrodoKEM no-std gate"; "What you should decide", item 1) is closed.** FrodoKEM-1344-SHAKE already builds `no_std` + `alloc` through the vendored crate `vendor/frodo-kem-rs-nostd` (see `vendor/README.md` and `decisions.md`, 2026-11-17 and 2026-11-20). It sits behind the `pairing-frodo` feature of `cairn-primitives` and the `pairing` feature of `cairn-core`. `make verify` builds it for `riscv32imac-unknown-none-elf`, and `scripts/check_baremetal_graph.py` keeps it out of the default graph. Ruling: keep FrodoKEM.

**Pairing as specified differs from A2's description.**
- The device certificate carries one static key, `xwing_ek` (1216 bytes, "Device static X-Wing encapsulation key (ML-KEM-768 then X25519)", spec line 152). It has no separate ML-KEM-768 static key and no static FrodoKEM key. The identity keys are Ed25519 and ML-DSA-65, and both signatures must verify (§5).
- Every pairing KEM other than the device static keys is ephemeral (spec line 309). The root combines, in this order (spec line 317 onward): the optical secret (optical mode only), X-Wing encapsulations to R's and to I's static keys (the mutual authentication), and ephemeral X-Wing, ML-KEM-1024 and FrodoKEM-1344. That is five KEM shared secrets, not three.
- Optical secret and SAS are alternative modes, not combined (§6.1): mode `0x01` optical mixes the QR secret into the root; mode `0x02` sas has no optical secret and authenticates the transcript with a commit-then-reveal six-digit SAS (spec line 191).

**Node API (A3).** The node is sans-I/O. It has no carrier adapter trait: the platform feeds bytes to `on_carrier`, `on_pairing_link` and `on_controller`, and carries the returned `Output::{Carrier, PairingLink, Controller, Deliver, Status}`. `Node::send` returns `Err(Capped)` at the cap, as A3 says (R7-37). There is no `Node::recv`; received bodies arrive as `Output::Deliver`.

**Acceptance (A3, A4).** `make accept` runs 2,000 seeded conversations per cell and `make accept-smoke` runs 200, over four cells (20% and 40% loss, independent and bursty). The 10,000-per-cell run of the Phase 1 plan's Task 17 has not been run. The §16 test vectors (Task 16) and the held-out suite (Task 18) are not built.

**Registry (C1 to C3).** Rulings: the contract is EVM-generic and the chain choice is deferred (no L2 is chosen). It is tested on a local anvil chain only and never deployed, so C1's "deployed to testnet" does not apply. The contract lives outside the Rust workspace. C3 step 4's "remote pairing (SAS over a call, or invitation link)" is not in v1: v1 pairing is in-person only, and remote SAS is deferred to spec v0.4. **Trust model differs from C1 (S6 ruling, 2026-11-23, owner-delegated and reversible).** C1's line "Only the holder of the PQ identity key can publish" is not what is built. Verifying ML-DSA-65 in the EVM costs far more than the 100k gas target, so the contract checks no signature and accepts entries from anyone. Every client verifies both signatures (Ed25519 and ML-DSA-65, over a message bound to chain id, contract address, identity, version and hash) off chain and ignores invalid entries. What holds is that a forged entry is never accepted by a client; what does not hold is that the contract stops anyone writing. Consequences: spam costs the attacker gas and is filtered by clients (only valid entries are kept, bounded per identity); G5's audit scope must state this trust model; and no page may say only the key holder can publish. Owner decision pending on whether to add an on-chain gate (see the session log of 2026-11-23, parked items).

**Order.** The speedrun core (S1 to S4) comes first, then S5 (reach), then Phase C as slice S6 (registry contract and gossip client, local only). Phase B (wallet link) is slice S7 and waits for gate G3, the human crypto review, as the owner's plan says ("No wallet code is written before this gate opens"). New toolchains and crates for S6 pass the licence gate and are recorded as dependency decisions.

**The four open questions (A5)** are the ones in `README.md`, line 81 onward.
