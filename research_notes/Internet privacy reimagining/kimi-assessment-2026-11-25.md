<!-- Outside AI assessment (Kimi), pasted by the owner in chat on 2026-11-25. Kept verbatim as the source of docs/superpowers/plans/2026-11-25-p-eq-qp.md. It is data, not a specification. Its author states it did not run the test suite. -->

# Cairn/PQP deep-dive: internet-first assessment

Bobby, the blunt verdict: **Cairn has the foundations of a serious project, but the audited `main` is not yet safe for real-world protection or a public security launch.** The strongest opportunity is not “LoRa messaging with more cryptography.” It is:

> **A single, authenticated, hybrid-post-quantum session that works asynchronously over the internet and can continue over LoRa without re-pairing—combined with blind mailboxes, explicit privacy modes, and independently verifiable security evidence.**

That is a defensible product direction. “The most secure messenger,” “quantum-proof,” or “metadata-private against a global observer” would not currently be defensible.

I audited public `DreadpiratePickles/PQP` at `main` commit `866230529f496a55e63cb8cb866a8c11758123ff`, including the unmerged `m7/node-ratchet` work, your proposal, and the uploaded discussion. **I did not independently execute the test suite**: the Rust toolchain installation did not complete. Test results below are repository-recorded evidence or static findings, not reproduced results. No repository state was changed.

## 1. What you already have that is genuinely valuable

Cairn is not starting from zero. Several choices are better than those in many early privacy projects:

- **A candid claims ledger.** `docs/pq-claims.md` distinguishes proven, modelled, absent, and residual properties. Keep this—it can become a competitive asset.
- **A small, portable protocol boundary.** The `no_std`, sans-I/O design is appropriate for both embedded carriers and internet clients.
- **Memory-safety discipline.** Workspace-wide `unsafe_code = "forbid"` is valuable, although it does not establish cryptographic correctness or side-channel resistance.
- **Hostile-carrier testing.** Independent/bursty loss, duplication, reordering, reboot, and torn-write simulation is exactly the right philosophy.
- **Oracle- and test-first reconstruction.** Conformance tests, mutation testing, protected-file hashes, and heap scans show good engineering instincts.
- **Supply-chain controls.** Exact dependency pins, restricted registries, licence checks, advisory review, and wildcard-version denial are strong foundations.
- **Hybrid authentication.** Ed25519 plus ML-DSA device certificates potentially give Cairn a stronger active-quantum authentication story than products that protect only message confidentiality.

The README is also unusually honest: it says the project is unaudited, AI-written, has not run on a radio, and has incomplete ratchet/PQ integration. Do not remove that candour as the product grows; turn it into a public evidence system.

## 2. Release blockers found in the repository

These should precede internet feature expansion.

| Finding | Evidence and consequence | Required action |
|---|---|---|
| **F0 — Routine CI does not run the acceptance smoke test** | `.github/workflows/verify.yml:79-86` runs `make verify` and `make push-check`; `accept-smoke` is separate in `Makefile:146`. README records one failure among 800 conversations at 40% bursty loss, seed 4008. | Add `accept-smoke` to routine CI immediately. Keep the full acceptance matrix as a security-release gate. A green normal CI run must never be presented as acceptance. |
| **F1 — RESYNC can be overtaken by its own block** | `crates/cairn-core/src/resync/receiver.rs:24` starts from `wide(b.max(st.opened), 1)`. If block data arrives before its RESYNC, the updated receive position can make that RESYNC unrecognizable. A reordering mailbox or second carrier makes this more important. | Adopt and fully specify C7’s `w = max(b, r + 1)` behaviour. Add explicit RESYNC-after-data, multi-carrier reordering, reboot, and liveness tests—not only a unit test of the arithmetic. |
| **F2 — Capped-sender RESYNC retransmission lacks a node driver** | `Node::send` calls `send_check` at `node.rs:501`, so `Capped` returns before `take_resync`. `Node::tick` at `node.rs:541-558` advances time and held boot RESYNCs but does not call `Session::poll`, even though polling exists at `session/compose.rs:105-131`. | Add a node-level polling/output API and test lost initial RESYNC, lost retransmission, reboot while capped, and eventual recovery. Do not require another application send to make progress. |
| **F3 — Carrier limits are local and unauthenticated** | `session/send.rs:35-37` checks only the sender’s local `profile.max_frame`. `FAST_LINK` at `profile.rs:53-62` permits 65,535-byte frames but retains 249-byte chunks. Mismatched peer profiles can silently discard traffic. | Authenticate per-session capabilities during establishment or an upgrade exchange. Negotiate maximum frame, application body, fragmentation, and carrier features. Fail explicitly on incompatible versions; never silently drop. |
| **F4 — Node sessions on audited `main` do not ratchet or heal** | `Node::install_session` calls `Session::establish_as` at `node.rs:364`; `establish_full` begins separately at `session.rs:586`. The README correctly says node demos use epoch 0 only, without Braid. `slot` and `request_healing` remain incomplete. | Finish `m7/node-ratchet`; do not restart it. Remove or fail closed unsupported CHUNK/ACK paths. Require a fresh review verdict covering stale secrets, heap remnants, acceptance-fault classification, and reboot behaviour. |
| **F5 — “Internet mailbox leaves the core unchanged” is inaccurate as written** | `research_notes/Adoption and internet reach/internet_carrier.md` proposes descriptor signalling, rotation, expiry, and multiple carriers while also relying on unresolved receive and resynchronization changes. | Put mailbox descriptors in encrypted **application DATA control messages**, avoiding an unnecessary new core frame type. Still specify transactional persistence, monotonic versions, rollback handling, and crash ordering. |
| **F6 — There is no persistent application outbox** | `node.rs:12-15` explicitly says capped sends return `CoreError::Capped` and the node retains no body. | Persist a bounded outbox entry before attempting a send. Include stable message ID, session generation, state, attempts, next retry, and carrier eligibility. Acknowledge only after the required persistent commit. Apply backpressure instead of losing bodies. |
| **F7 — C1a is not an implementable cryptographic specification yet** | `v0.4-simplification.md:31-57` leaves exact KDF/labels unfinished, implicit rejection unverified, and old-versus-updated authenticator keying unresolved. It also does not eliminate M5 state-machine root causes. | Do not implement C1a as production cryptography yet. Obtain human design review and complete wire bytes, transcripts, key confirmation, implicit rejection, state transitions, and downgrade rules. |
| **F8 — Store recovery needs fresh closure** | The repository records store fixes without a final fresh verdict and describes format/power-loss recovery concerns. | Re-review the exact final store code; test every write boundary, interrupted migration, full storage, corrupted generation, and rollback. Version formats and provide recovery/migration procedures before internet users accumulate valuable history. |
| **F9 — Whole-image rollback can resurrect credentials and routing state** | `docs/pq-claims.md` already excludes whole-image rollback detection. Internet mailbox generations and capabilities make the consequences worse. | Use monotonic descriptor/session generations, authenticated rejection of old state, platform key-store protection, and explicit recovery flows. State clearly what remains impossible under full-device or disk rollback without external trust. |

**The immediate engineering principle is: finish correctness and persistence before adding privacy machinery.** Otherwise the internet layer will amplify existing stalls, rollback, and delivery ambiguity.

## 3. The internet architecture I recommend

Use one protocol core, but stop asking it to perform application queuing, routing, relay operations, and privacy policy.

```text
Application
  messages · invitations · device management · recovery
                         │
Per-contact delivery coordinator
  persistent outbox · idempotency · retry/backpressure
  fragmentation · carrier selection · mailbox generations
  privacy policy · delivery status
                         │
Cairn session core
  hybrid pairing/authentication · ratchet · PQ re-key
  authenticated frames · persistent cryptographic state
                         │
        ┌────────────────┴─────────────────┐
        │                                  │
Internet adapter                       Mesh adapters
PQ-protected envelopes                 sealed opaque frames
optional entry relay                   LoRa / existing mesh
blind mailbox queues                   internet gateway
```

Suggested repository boundaries:

- `cairn-core`: cryptographic session and frame state only.
- `cairn-delivery`: persistent outbox, deduplication, capabilities, retry, backpressure, and carrier coordination.
- `cairn-mailbox`: descriptor control messages, envelopes, queue client, rotation, quotas, and retention behaviour.
- `cairn-relay`: separately deployable entry/mailbox service with operational metrics and abuse controls.
- Platform adapters and mobile FFI only after these APIs stabilize.

### Internet delivery flow

1. Two users establish a pairwise session through a remote invitation or existing authenticated contact.
2. Each direction receives a **separate, high-entropy, rotating mailbox capability**. There is no global username or searchable account.
3. Mailbox descriptors travel inside authenticated application DATA messages and contain:
   - protocol and descriptor version;
   - monotonic generation;
   - mailbox service and key information;
   - one-direction send/receive capabilities;
   - expiry and not-before time;
   - envelope suite and cell-size policy.
4. Sender commits the message to its outbox before requesting cryptographic output.
5. The internet adapter seals the frame in a fixed-size opaque cell and delivers it directly or through an entry relay.
6. Receiver polls, validates, deduplicates, commits, and only then acknowledges or displays the message.
7. During rotation, old and new descriptors overlap for a bounded grace period. A monotonic generation prevents silent reversion.
8. If the user switches from internet to LoRa, the **same session and outbox continue**; only framing, fragmentation, timing, and carrier policy change.

Do not carry the 249-byte LoRa chunk assumption into the internet product. Internet fragmentation should be selected from measured relay, push, and mobile constraints. The peer’s authenticated limits—not a locally selected profile—must govern sending.

## 4. What split-trust privacy can and cannot claim

A sensible Tier B deployment has independently operated entry and mailbox services:

- The **entry** can learn the sender’s IP address, connection timing, and usually the next relay destination.
- The **mailbox** can learn the queue capability, arrival/retrieval times, cell counts, and entry path.
- Neither should learn message plaintext.
- Under a stated non-collusion assumption, neither alone should possess both sender identity and recipient queue identity.
- Colluding relays, a local targeted observer, or a global observer may still correlate activity.

Two relays are therefore **not a mixnet and not global-observer anonymity**. Fixed-size cells remove length leakage; they do not remove timing, online/offline intersection, targeted confirmation, or small-anonymity-set attacks.

Katzenpost’s own threat model is a useful benchmark: its documented configuration combines PQ Noise links and hybrid PKI signatures with classical X25519 Sphinx, while conceding that a global passive adversary can learn who uses the network and which gateways they use. It also documents intersection and confirmation attacks rather than claiming padding solves them.

Nym’s current migration illustrates the same layering issue: Lewes protects the initial Fast-mode exchange, while mix-node communication and Sphinx packet protection remain separate roadmap phases.

### Ship separate modes with separate claims

| Mode | Intended protection | Claim you must not make |
|---|---|---|
| **Core/direct** | Hybrid-PQ message confidentiality, peer authentication, forward secrecy and healing once implemented | “Hides metadata” |
| **Balanced internet** | Per-contact blind queues, rotating capabilities, fixed-size cells, optional split trust | “Anonymous against a global observer” |
| **High privacy** | Independently operated relays, scheduled polling/sending, batching, delay and decoys; no content push | “Constant traffic guarantees safety” |
| **Mesh** | Session/content protection over an untrusted radio bearer | “Radio location, timing and contact metadata are hidden” |

High-privacy mode needs visible latency, battery, and bandwidth costs. Let users understand the trade-off instead of hiding it behind a vague “maximum security” switch.

Most importantly, **every layer included in a harvest-now-decrypt-later claim must be PQ or symmetrically protected**: message ratchet, client-relay establishment, relay authentication, queue-envelope protection, invitation enrollment, and any sender-certificate analogue. A PQ message inside a classical TLS/Tor/Nym/SimpleX outer layer may retain content secrecy while recorded routing metadata remains retrospectively exposed.

## 5. Internet product requirements that matter as much as cryptography

### Remote onboarding

- Single-use, high-entropy invitation links with expiration and attempt limits.
- No mandatory phone number, global username, or address-book upload.
- Clear trust states: `invited`, `authenticated`, `safety-number verified`, `changed`, and `revoked`.
- Optional short-authentication-string comparison for higher-risk users.
- Explicit warnings when an invite arrives through a channel that may already be compromised.

### Mobile delivery and notifications

- Data-only push notifications; never message plaintext or contact names in APNs/FCM payloads.
- A push should mean “consider checking for data,” not act as delivery proof.
- Support FCM-free/self-hosted alternatives where practical.
- High-privacy mode must allow scheduled retrieval without third-party push.
- Measure background execution, offline expiry, battery consumption, and notification timing leakage on real Android and iOS devices.

### Multi-device and recovery

Text-only, one device, and no hosted backup is a reasonable **closed-alpha boundary**, not a winning permanent product.

For later releases:

- Pairwise per-device sessions rather than copying one live session everywhere.
- Phishing-resistant in-app device linking, prominent new-device alerts, and rapid global unlink.
- Separate identity/contact/history recovery from live ratchet recovery.
- **Never restore an old live ratchet state from backup.** Re-establish live sessions while optionally restoring encrypted history.
- Encrypted local export first; opt-in E2EE hosted backup later.

### Endpoint safety

For high-risk users, default to:

- no automatic stranger link or media previews;
- no notification message content;
- sandboxed or gated document/media handling;
- linked-device and security-setting change alerts;
- one-tap device/session revocation;
- clear local-database locking and deletion limitations.

PQ encryption does not help against a compromised phone displaying plaintext.

### Relay operations and economics

A public mailbox service needs quotas, retention, anonymous queue creation, rate limiting, anti-spam, denial-of-service controls, abuse response, deletion semantics, logging policy, and cost measurement.

Start with **self-hosting, grants, and optionally paid private relay service**. Do not introduce a token to finance basic messaging infrastructure.

## 6. Cryptographic decisions

### Prefer reviewed Braid over premature C1a deployment

Signal’s SPQR implementation explicitly targets post-quantum forward secrecy and post-compromise security, with ML-KEM Braid as its public ratchet and erasure coding for transport.

For Cairn:

1. Finish M7 and classical integration first.
2. Send the existing cryptographer review packet now.
3. Keep published Braid as the reference design while C1a remains an experiment.
4. Implement C1a only if human review resolves its authenticator, KDF, transcript, implicit-rejection, confirmation, persistence, and state-machine questions.
5. Test role alternation, parity, epoch/kind routing, stale ACKs, reboot, and erasure regardless of which construction wins.

Internet bandwidth reduces the pressure to adopt a simpler but less-reviewed construction merely to save bytes.

### Preserve hybrid PQ authentication

Apple PQ3 provides initial and ongoing hybrid PQ re-keying; at launch its ongoing PQ ratchet occurred approximately every 50 messages and at least weekly. Its documented device and per-message authentication remain ECDSA P-256.

Cairn’s Ed25519 + ML-DSA device authentication can be a meaningful distinction against an **active quantum attacker**. Keep it if that is a product goal. Do not sign every application message with ML-DSA: retain symmetric/deniable message authentication and avoid unnecessary bandwidth and non-deniability.

### Treat X-Wing as a versioned draft construction

The pinned RustCrypto `x-wing = 0.1.1` targets an older draft. Current draft-11, dated September 2026, remains an Internet-Draft and explicitly says X-Wing is not an authenticated KEM.

Therefore:

- name the exact draft/wire version in protocol transcripts and documentation;
- verify current independent vectors and interoperability;
- bind identities, session context, keys, and ciphertext context into the surrounding protocol;
- retain explicit key confirmation;
- never treat `decaps()` returning bytes as proof that the peer possesses the same key.

Your `xwing.rs` implicit-rejection behaviour is not itself a newly discovered vulnerability, but it demonstrates why those surrounding checks matter.

## 7. Competitive position

The market already has strong partial solutions:

- **Signal and Apple** are ahead in deployed PQ session engineering, analysis, product polish, multi-device behaviour, and operational scale.
- **SimpleX** is the closest conceptual internet competitor: no global user identifier, queue-based asynchronous delivery, and X448 + sntrup761 in its direct-message ratchet. Its specification uses 16 KiB padded transport blocks and discusses PQ scaling limits for groups.
- **Reticulum/LXMF** already supports LoRa and TCP/IP among other interfaces, so do not claim that nobody else combines LoRa and internet communication.
- **Meshtastic** has adoption and hardware momentum, but its advisory history includes public-key overwrite and repeated key-pair vulnerabilities. That is an opportunity for Cairn to demonstrate stronger identity binding and assurance—not to imply every current Meshtastic installation remains vulnerable.
- **Nym and Katzenpost** are stronger references for mixnet thinking than a two-relay design, while also showing how difficult full-stack PQ metadata privacy remains.

Your narrow, testable differentiator should be:

> **One continuous, hybrid-PQ authenticated and re-keyed session across internet and LoRa, with rotating per-contact blind mailboxes and independently verifiable delivery/security evidence.**

That is stronger and more credible than “the only cross-carrier encrypted messenger.” Reticulum already spans carriers; the distinction is **one live ratcheted session surviving carrier migration without re-pairing or replacing its cryptographic stack**.

## 8. Execution plan

### Stage 0 — Core release blockers

1. Put `accept-smoke` in routine CI.
2. Fix F1/F2 and prove recovery under lost and reordered RESYNC.
3. Add authenticated capabilities and explicit incompatibility errors.
4. Build the persistent outbox before internet transport.
5. Finish and freshly review M7.
6. Close store, torn-write, migration, and rollback findings.
7. Obtain human cryptographic design review before further PQ re-key implementation.
8. Keep wallet/registry work outside the security-release and audit scope.

**Exit gate:** the complete acceptance matrix passes, including held-out seeds, with no duplicate delivery, key reuse, uncommitted delivery, silent stall, or planted-fault misclassification.

### Stage 1 — Experimental internet vertical slice

- Loopback/self-host mailbox.
- Versioned DATA mailbox descriptors.
- Persistent outbox and idempotent receive path.
- Remote single-use invitations and trust labels.
- Text-only, one device, no cloud backup as explicit alpha limitations.
- Data-only notifications.
- Quotas, retention, expiry, backpressure, and acknowledgement-after-commit.
- Public “experimental; do not rely on this for safety” labelling.

**Exit gate:** offline send/receive, reboot at every commit boundary, duplicated/reordered mailbox delivery, expired descriptors, and rotation all pass without loss, duplication, or rollback.

### Stage 2 — Private internet beta

- Independent entry/mailbox operators.
- Nested PQ envelope protection and authenticated relay configuration.
- Monotonic queue rotation with old/new grace.
- Balanced and high-privacy policies.
- Malicious-entry, malicious-mailbox, collusion, local-observer, and global-observer evaluations.
- Independent design review and implementation audit.
- Relay cost, battery, bandwidth, and latency measurements.

### Stage 3 — Cross-carrier differentiator

Run real radios and demonstrate:

```text
internet → LoRa → internet
```

without re-pairing, session replacement, message loss, duplicate delivery, key reuse, or silent stall under a published loss/reorder/reboot schedule. Publish PQ healing-time bounds per carrier and make clear that healing requires completed bidirectional re-key activity; one-way asynchronous traffic does not magically heal.

### Stage 4 — Market readiness

- Phishing-resistant multi-device.
- Safe recovery and optional E2EE backups.
- Sandboxed media rather than permanently excluding attachments.
- Reproducible builds, signed releases, SBOMs, and a security-disclosure process.
- Product SLOs for invitation success, online latency, offline recovery, relay cost, and cross-carrier continuity.
- No unresolved critical/high audit findings and no unsupported public claims.

## Bottom line

**Do not try to win by listing more primitives than Signal or SimpleX.** Win by combining four things competitors do not currently package together cleanly:

1. PQ confidentiality **and** PQ authentication;
2. honest, layered internet metadata protection;
3. continuous internet↔LoRa session migration;
4. unusually strong public evidence—claims ledgers, hostile-carrier tests, reproducible releases, and independent review.

The next product milestone should not be a public launch or a relay network. It should be **a reviewed core plus one boring, reliable internet conversation that survives offline delivery, reordering, duplication, reboot, and mailbox rotation**. Once that works, Cairn’s cross-carrier vision becomes a genuine differentiator rather than another ambitious cryptography proposal.
