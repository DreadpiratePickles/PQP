# Internet carrier for Cairn: research note for a v0.4 draft

> **Correction, 2026-11-25 (P=QP).** Three points of this note are changed. The note below is left as written.
>
> (a) The claim in section 1 that "the Cairn core does not change" is withdrawn. The internet carrier needs core changes: the RESYNC window ruling R7-C7 (a RESYNC overtaken by its own block); a node driver for the retransmission of a capped sender (plan U4); and authenticated per-session capabilities, so the sender obeys the peer's frame and body limits (plan U5).
>
> (b) The mailbox descriptor is no longer proposed as a new frame type. It travels as an encrypted application control message inside DATA (ruling 4 of 2026-11-25). Still to specify: a monotonic generation, transactional persistence, rollback handling and crash ordering.
>
> (c) A persistent outbox (plan U6) is required before any internet transport.
>
> Sources: `docs/superpowers/plans/2026-11-25-p-eq-qp.md` and `stages/00_design/output/decisions.md`.

Written 2026-11-21. Research only. Nothing here changes the frozen v0.3 specification, the threat model or any code. Every web fact was retrieved on 2026-11-21; the source key `[Sn]` points to the list at the end.

**How to read the evidence.** Web pages were read through a fetch tool that summarises the page; long pages were read only in part (noted in the source list). Treat a quoted figure as "what the page said on 2026-11-21 as extracted", and re-read the primary page before any figure enters specification text. "Not verified" means I could not confirm it from a primary source in this session. "My analysis" marks reasoning that is mine and has no external source.

---

## 1. The answer in brief

The smallest sound design is a **purpose-built, content-blind mailbox**: a small server that holds opaque, fixed-size blobs in per-contact, one-direction queues, and deletes them when the recipient acknowledges. The Cairn core does not change its frame format, key schedule or state machines. [see correction of 2026-11-25] A queue address is handed to the peer **inside the already-authenticated session** (one new frame type carrying a "mailbox descriptor") [see correction of 2026-11-25], so no global directory and no identity key ever reaches the server. This matches the delegated default already in `decisions.md` ("the fast link and a Cairn mailbox are the internet carriers").

It is sound because Cairn already assumes the carrier is the attacker (§12, threat model row "Carrier mesh"). A mailbox that stores, delays, reorders, duplicates, drops and replays frames does nothing the ProVerif attacker cannot already do. What the mailbox adds is not a confidentiality risk. It adds **metadata exposure to an operator**, **a public service that can be abused**, and **several liveness rules that were tuned for LoRa and must be restated** (§3 below).

The fallback is **Nostr relays used as dumb transport** behind the same queue abstraction: asynchronous, no server for the project to run, and its failure modes are availability and metadata only. It costs a secp256k1 signature dependency and depends on relay policies the project does not control.

Remote pairing is a separate, larger risk than the carrier. Remote SAS over a call is the right first tier (already the delegated default), but it changes what "authentic channel" means in the model and needs its own trust label, a retry limit and probably a longer SAS.

---

## 2. What the repository already fixes

These are constraints the design must respect. All from the repository as read on 2026-11-21.

| Fact | Where | Consequence for an internet carrier |
|---|---|---|
| A frame carries no address, counter, epoch or session id; the receiver finds the contact by a 4-byte tag lookup | spec §7.1, §7.4 | A server cannot route by anything in the frame. An address must exist outside the frame. |
| The carrier is trusted for nothing | spec §12, threat model | A hostile mailbox is already inside the adversary model for content. |
| Replayed frames find no tag; commit before deliver | spec §7.4 step 7 | At-least-once delivery with duplicates is safe. The mailbox needs no exactly-once logic. |
| Receiver recognises message frames only in blocks b and b+1 (33 to 64 positions) until a RESYNC lands; 64 skipped keys per contact | spec §7.5 | A mailbox that silently drops a run longer than the look-ahead stalls delivery until a RESYNC survives. |
| Send cap: a sender stops at block A + 240 (7,680 frames in an epoch) without an acknowledgement; a capped sender retransmits its last RESYNC "at the carrier's pacing" | spec §7.6 | With the recipient offline, the cap is the hard limit on a one-way burst. The fast link profile has pacing "None", so the capped retransmission rule is undefined for a mailbox. |
| Reply limiter uses a RAM-only monotonic timer, 60 s doubling to one hour, reset on boot | spec §7.6 rule (f) | A phone process that is killed often resets the limiter each launch. |
| Fast link profile: frame up to 65,535 bytes, 2-byte length record, chunk payload 249, no pacing | spec §12, `crates/cairn-core/src/profile.rs` | The framing for an internet link already exists. Chunk payload stays 249 because the chunk header caps it. |
| The receiver fixes an object's chunk payload length from the first chunk; a different length is rejected (C-05) | spec §11 | One Braid object cannot be split across carriers with different chunk payloads. |
| After pairing reaches Done, the pairing link carries ordinary §7 frames in fast link records | spec §6.2 (revision 6) | An authenticated channel exists the moment pairing ends. It can carry the mailbox descriptor with no change to the pairing flights. |
| Healing needs two-way traffic; a one-way conversation does not heal | threat model, residual risk 3 | Asynchronous use makes one-way bursts more common. This limit becomes more visible, not new. |
| "Frame length is visible; padding is not specified in v0.3" | spec §15.3 | Padding is an open item that the internet carrier must close. |
| Dependencies: MIT, Apache-2.0, BSD-3-Clause only, crates.io only | `deny.toml` | A TLS stack, an async runtime or a Nostr library each need a dependency gate. |
| Order: finish Phase 1 core, simulate one session over two carriers, draft v0.4 with model queries, then write a carrier | `docs/status.md`, `decisions.md` 2026-11-20 | No shippable internet code before the v0.4 section and its queries exist. A spike under `spikes/` is the allowed form of an early demonstration. |
| The generic combiner binds every ciphertext, every public key, both fingerprints and the transcript hash | spec §4.2 | The KEM re-encapsulation and key-binding findings against PQXDH (§7 below) do not transfer directly. |

---

## 3. Transport options

### 3.1 Purpose-built store-and-forward designs (how others do it)

| System | Who runs it | Recipient offline | Address the server sees | What the operator learns | Abuse control | Licence of reference code | Maturity |
|---|---|---|---|---|---|---|---|
| **SimpleX SMP queues** | Anyone; preset servers by the vendor; self-hosting documented | Yes. Undelivered messages kept 21 days by default (`expire_messages_days: 21`) [S3] | Per-queue random recipient id and a different sender id, 16 to 24 bytes each, generated by the server; queues are one-direction and per contact [S1] | Queue ids and keys, message timestamps; all queues used on one transport connection can be linked; it can drop messages. It cannot read content. Fixed 16,384-byte transport blocks hide length [S1][S2] | Optional password on queue creation; queue quota with `ERR QUOTA`; sender key secures a queue after first use [S1][S3] | AGPL-3.0 (simplexmq) [S3][S29]. **Do not copy code.** | Protocol at version 23 [S1]. Trail of Bits reviews 2022 (implementation, 4 findings) and 2024 (protocol design) [S30] |
| **Signal sealed sender** | Signal only | Yes | The recipient account. Sender hidden inside an encrypted envelope | Recipient always; sender not in the message; IP addresses were listed as future work in 2018 [S4]. A 2021 paper showed the service could link sealed-sender pairs in as few as 5 messages by timing of replies and delivery receipts [S5] | 96-bit delivery token derived from the recipient's profile key; short-lived sender certificate [S4] | Server and client AGPL-3.0 (repository README). **Not read, not copied.** | Deployed at scale since 2018 |
| **Session swarms** | Staked service-node operators | Yes. A TTL on each message; two weeks is the figure in Session's own posts, current default not verified [S6] | Account id mapped to a swarm | Swarm nodes store ciphertext; onion requests over three nodes hide the client IP from the storing node [S6] | Staking by operators; historical proof of work (not verified) | Not verified this session | Deployed. Swarm size 5 to 7 per Session's blog; sources disagree [S6] |
| **Briar Mailbox** | The user, on a spare Android phone or a server (JAR, Docker) | Yes, for that user's own contacts | Reached over Tor; owner links it by QR code [S7] | Not verified from a primary source (the repository returned HTTP 403) | Access tokens per contact (API docs, via search) [S7] | Not verified (expected AGPL-3.0). **Treat as do-not-copy.** | Released 2023-06-15 [S7] |
| **Nostr relays, NIP-17 and NIP-59** | Anyone; many public relays | Usually, but retention is each relay's policy. NIP-11 has no retention field on the page read [S8] | Recipient public key in a `p` tag; the wrap is signed by a one-time random key; timestamps randomised up to two days back [S8] | Recipient key, arrival time, size, client IP. The recipient's relay list (kind 10050) is public [S8] | Relay may demand NIP-42 authentication, proof of work or payment; random signing keys defeat per-key anti-spam, which the NIP says openly [S8] | strfry GPL-3.0 [S9]; other relays vary (nostr-rs-relay MIT, not verified) | Widely deployed. NIP-17 has no forward secrecy by its own text [S8] |
| **Matrix** | Homeserver operators, federated | Yes | Account and room on a homeserver | Senders, rooms, timestamps, membership, IP addresses (secondary source only) [S11] | Server moderation, registration policy | Synapse moved to AGPL-3.0 in late 2023 [S11] | Mature. Too heavy and too identity-centred for Cairn |
| **MLS delivery service** (RFC 9750, April 2025) | The application provider | Yes. The DS also stores KeyPackages so a group can add an offline member | Group id, epoch and message type are visible in headers | Public group state if handshake messages are unencrypted; it can reorder, partition or refuse service, mostly undetected [S10] | "Not the protocol's responsibility"; tickets or cookies suggested [S10] | Architecture document, not code | Standard. Group-oriented; Cairn is pairwise |
| **Meshtastic MQTT bridging** | Meshtastic's public broker, or your own | **No store-and-forward for offline nodes is documented** [S12] | MQTT topic per region and channel | With the encryption option off, everything in clear; map reports always in clear. With a channel key, ciphertext only [S12] | On 2024-08-21 the public broker stopped all-topic subscriptions and began filtering precise positions; a zero-hop policy keeps broker traffic from spreading through the local mesh [S12] | Firmware GPL-3.0 (not verified this session) | Deployed. It is a live bridge, not a mailbox |

Lessons that transfer (ideas, not code): pairwise one-direction queues with different send and receive identifiers (SMP); the server identity pinned in the address instead of trusting the web PKI (SMP); fixed-size blocks; a queue quota and a short retention time; an operator information block for a public server (SMP `[INFORMATION]`); and the warning from the sealed-sender paper that **automatic replies make timing correlation easy**. Cairn's RESYNC reply rule (f) and Braid ACK frames are automatic replies.

### 3.2 Riding an existing network

| Option | Who runs it | Recipient offline | NAT traversal | Operator metadata | Abuse and spam | Licence | `no_std` or embedded | Maturity |
|---|---|---|---|---|---|---|---|---|
| **Nostr relays as dumb transport** | Third parties | Usually; no guarantee | Outbound WebSocket only | Recipient tag, time, size, IP | Each relay's rules; opaque blobs may be refused | Protocol is public; choose an MIT client library (not verified which) | Needs JSON, WebSocket, TLS and secp256k1 Schnorr. Possible on a phone or gateway, heavy on a microcontroller (my analysis) | High for the network, unknown for this use |
| **MQTT brokers** | Third parties or self | Only with persistent sessions and QoS 1 or more; public brokers promise nothing | Outbound TCP | Topic, client id, time, size, IP; subscribers of a wildcard topic see everything | Broker ACLs | rumqttd Apache-2.0 [S17]; Mosquitto EPL/EDL (not verified) | Small clients exist (not verified) | High. No privacy model at all |
| **Reticulum over TCP or I2P, LXMF propagation nodes** | Volunteers; self | Yes with LXMF propagation nodes [S13] | TCP client, or I2P for nodes without a public address [S13] | Destination hashes; I2P hides IP | LXMF stamps (not verified) | **Reticulum's licence forbids use in systems that can purposefully do harm and any use toward AI or machine-learning training** [S13]. It is not MIT, Apache-2.0 or BSD-3-Clause, so it fails `deny.toml`. LXMF licence not verified | Python reference; not embedded | Mature in its community |
| **Tor onion services** | Tor relays; the user hosts the service | Only while the service host is online; a hosted mailbox behind an onion address solves that | Yes, no public address needed | Hides both IPs from the mailbox and the mailbox location from observers | Onion proof-of-work exists in C Tor (not verified this session) | Arti is MIT or Apache-2.0 (not verified this session; repository returned 403). Client-side onion support works; service side exists with gaps (no key migration from C Tor, no Onionbalance) [S16] | No | C Tor mature; Arti onion services still moving |
| **iroh (QUIC, relays, hole punching)** | Self; n0 runs public relays "for development and testing, not production", rate-limited [S14] | **No.** Relays are stateless and store no application data [S14] | Yes: direct QUIC by hole punching, relay fallback [S14] | Relay sees endpoint ids and traffic volume, not content | Relay rate limits | MIT or Apache-2.0; 1.0 released, 1.0.3 on docs.rs [S14] | No (needs an async runtime and an operating system) | Stable at 1.0 |
| **libp2p (circuit relay v2)** | Self or volunteers | **No.** A relay bridges live connections only; `NO_RESERVATION` if the target is absent [S15] | Relay plus hole punching | Relay learns both peer ids | Reservation and data limits [S15] | rust-libp2p MIT (not verified) | No | Mature, large |
| **Plain WebSocket or TCP to your own server** | Self | Only if the server queues | Outbound only | Whatever the server logs | Yours to build | Yours | TCP plus TLS is the lightest of all options | Trivial |

**Reading of the tables.** Only four options deliver to an offline recipient: a purpose-built mailbox, Nostr relays, LXMF propagation nodes and a persistent MQTT broker. LXMF fails the licence gate. Public MQTT gives no privacy and no storage promise. iroh and libp2p are good **live** links (a future fast-link transport with NAT traversal) and do not answer the asynchronous question. Tor is a **metadata layer** to put in front of a mailbox later, not a mailbox.

---

## 4. What changes when the carrier is not 200-byte LoRa

| Topic | On LoRa (v0.3) | On a mailbox | What v0.4 must say |
|---|---|---|---|
| **Frame size** | 182 to 233 bytes | Fast link allows 65,535 | A session that may use both carriers needs one rule for the largest DATA body. My analysis: the sender must know the smallest frame limit among the carriers the peer can receive on, or a body sent over the internet cannot be resent over LoRa. v0.3 has no application-level fragmentation. |
| **Chunking** | Needed: the largest Braid object is 1,152 bytes | Still needed, because the chunk header caps a payload at 249 bytes; an EK object is 5 chunks | Keep chunking unchanged. One chunk payload P per object (C-05), so a multi-carrier session uses the smallest P of its carriers, or pins an object to one carrier. |
| **Loss budgets and allowances** | 20% and 40% loss allowances per profile (§10.5) | Loss is near zero on a reliable queue; parity chunks are waste | Keep the allowance as a cap. Say whether parity is sent at all on a mailbox. |
| **Airtime, pacing, duty cycle** | 900 ms gap, bursts of 4, 10% duty cycle | Not applicable | Replace with the mailbox's rate limit and quota. Define the pacing of a capped sender's RESYNC retransmission; "carrier pacing: None" would let it fill the queue. |
| **Ordering** | Unordered, lossy | First-in first-out per queue; across two carriers, arbitrary interleaving | State that the mailbox SHOULD preserve arrival order and that the core does not rely on it. |
| **Duplication and replay** | Rejected: no tag | Same. An at-least-once mailbox and a frame sent on two carriers are both harmless | Nothing new in the core. The mailbox may redeliver until acknowledged. |
| **Long offline periods** | Sender sends a RESYNC at each block start when it has heard nothing (rule (b)); stops at the cap | A sender can queue at most about 7,680 frames of one epoch, including RESYNC, chunk and ACK frames; then "waiting for peer" | State the limit to users. Check by simulation that a recipient draining thousands of frames in order always advances (each accepted frame moves the window). |
| **Mailbox drops** (quota, expiry) | Not a case | A dropped run longer than the look-ahead hides later frames until a RESYNC arrives | Quota policy must prefer rejecting new writes (SMP's `ERR QUOTA`) over silently deleting old ones, so the sender learns it is blocked. Expiry of the oldest frames is safe only because rule (b) puts a RESYNC in every block. Simulate it. |
| **Reply limiter clock** | Monotonic timer in RAM, used for rate only | A drained backlog may contain many copies of one flagged RESYNC hours old; a phone process restarts often and resets the limiter | The limiter stays a rate limit, never a security decision. Restate its bound for a node that restarts often. On the internet a reply costs no airtime, so the residual is small (my analysis). |
| **Traffic analysis: length** | Frame length and the clear type byte reveal protocol phase (threat model, "Traffic analyst") | The operator and the network see the same, plus IP addresses, unless blobs are padded | Fixed-size blobs. To hide the type byte and length from the operator too, wrap each blob in an outer envelope under a key carried in the mailbox descriptor (§5). Padding cannot go inside a DATA body in v0.3, which has no length field. |
| **Traffic analysis: timing** | Airtime is visible to anyone nearby | The operator sees write and fetch times per queue; automatic replies (RESYNC rule (f), Braid ACKs, ratchet replies) correlate two queues as one conversation, as in the sealed-sender attack [S5] | State it as a non-claim. Optional later: delayed or batched automatic frames; a proxy hop. |
| **Denial of service** | Jamming, flooding | Queue-creation floods, write floods to a leaked send id, storage exhaustion, connection floods, fetch polling | Quotas per queue, a blob size cap, retention time, creation rate limits or an operator password, idle-queue expiry, and rotation of the queue address through the session. |
| **Healing speed** | An epoch costs tens of seconds of airtime and many frames | A Braid epoch completes in a few round trips when both sides are online | Healing is faster on the internet. It still never happens in a one-way conversation. The Double Ratchet specification makes the same point about dropped messages slowing the post-quantum ratchet [S18]. |
| **State store** | Commit per frame on flash (§8, provisional) | A phone or desktop commits to a file or database; draining a backlog means one commit per frame | Out of the wire specification, but the implementation plan must measure it. |

---

## 5. Addressing, rendezvous and remote pairing

### 5.1 Finding each other's mailbox without a directory

Two paired devices already share an authenticated, post-quantum-protected channel. The address travels there. No directory is needed for paired contacts.

**Proposal (my analysis, modelled on SMP's queue shape [S1]).**

1. The **recipient** creates a queue on a mailbox it chose. The server returns a receive identifier (kept by the recipient, with a fetch credential) and a different send identifier.
2. The recipient sends a **mailbox descriptor** to the peer in a new authenticated frame type: descriptor version, a rotation counter, server host and port, a hash of the server's public key, the send identifier, and a 32-byte envelope key. With a 30-byte host name this is about 130 bytes (my arithmetic), which fits one MeshCore frame, so a descriptor can be delivered or rotated over LoRa as well as over the pairing link.
3. Each direction and each contact has its own queue. The two directions may live on different servers. Each side chooses where it receives, as with email.

**Queue identifiers versus identity keys.** The server never sees a fingerprint, a card or a certificate. A queue identifier is random, per contact and per direction, and is not derived from any long-term key. Two contacts of the same person cannot tell that they write to the same person. This is the property SimpleX states as "no re-used identifier or credential between queues" [S2].

**The alternative, one inbox per device.** Cairn's tag lookup could serve a single shared inbox, exactly as it serves a shared radio channel. It is simpler and hides the number of contacts. It loses per-contact revocation, lets contacts compare addresses, and makes one leaked address a denial of service for everything. I recommend per-contact queues and accept that an operator who serves all of one device's queues over one connection can link them (SimpleX states the same limit [S2]).

**Rotation.** A new descriptor with a higher rotation counter replaces the old one. The receiver must never fall back to a lower counter, because skipped keys let an old descriptor frame arrive late. The old queue is read for a grace period, then deleted. Rotation is the remedy for a leaked send identifier and for moving servers.

**Handover at in-person pairing.** Two ways:

- (A) *After pairing, in the session.* Once flight 4 is done the pairing link carries §7 frames (revision 6). Each device sends its descriptor there. No flight changes, the transcript is untouched, and rotation uses the same mechanism later. **Recommended.**
- (B) *Inside the pairing flights or the QR code.* Binds the address into the transcript, but changes frozen flights and gives no rotation.

A node with no internet at pairing time (a radio node in a field) sends no descriptor and adds one later over any carrier.

**Deriving the queue from the pairing root instead** (both sides compute the same identifier with no message) saves one frame but forces both onto a pre-agreed server, adds labels to the frozen key schedule, and gives the sender the recipient's fetch secret. Not recommended.

### 5.2 Remote pairing options and their real attack surface

The v0.3 pairing run itself is large (the FrodoKEM ciphertext alone is 21,696 bytes) and is interactive in four flights. Over the internet the size is no obstacle. The run needs a **rendezvous**: a pair of short-lived queues on a mailbox, named by an invitation the two people exchange by any means.

| Tier | What authenticates the peer | Attack surface | Standardisation and status |
|---|---|---|---|
| **Remote SAS over a call** (delegated default) | The two people read six digits to each other on a voice or video call. v0.3 SAS is commit-then-reveal over flights 1 and 2, so neither side can grind (§6.3) | (1) The call is the authentic channel. Voice or video impersonation defeats it (my analysis; no source consulted on current deepfake capability). (2) Users who confirm without comparing. (3) 20 bits: about one in a million per attempt, and a hostile rendezvous server can force and observe many attempts cheaply, where an in-person attacker cannot. (4) No optical secret, so "one input fewer" (threat model). On the positive side, SAS authentication rests on a hash commitment and a human comparison, not on a signature or Diffie-Hellman, so a later quantum computer does not undo it (my analysis). | ZRTP-style short authentication strings are long established (RFC 6189, not re-read). Nothing new to standardise. |
| **Invitation link carrying a one-time secret, sent over a channel the user already trusts** | Whoever can read and alter that channel at pairing time | The secret plays the optical secret's role. Security equals the confidentiality and integrity of the other messenger **at that moment**. A recording decrypted years later does not help an attacker impersonate, and the root still has the KEM inputs (my analysis from P1 and P2 of §6.6). This is how SimpleX one-time invitations work [S2]. It is what most people will do whether or not it is specified. | Not in the six tiers of `decisions.md`. An owner decision whether to name it. |
| **Classical PAKE (CPace)** | A short password shared beforehand | Needs a confidential channel for the password, where SAS needs only an authentic one. A passive recording broken later reveals the password but the root is still protected by the KEMs; only a quantum attacker active at pairing time wins (my analysis). | `draft-irtf-cfrg-cpace-21`, sent to the RFC Editor, not yet an RFC [S22] |
| **Hybrid post-quantum PAKE** | As above, against a quantum attacker too | New constructions, little review | `draft-vos-cfrg-pqpake-04` (2026-11-17): OQUAKE, CPaceOQUAKE (three messages), augmented variants. Individual draft, not adopted by CFRG, "no formal standing" [S22]. Specification text only, as `decisions.md` already says. |
| **Cold contact with key transparency** | A directory plus a public log and auditors | Needs a global identity directory and a log operator, which is the opposite of this design. Signal's PQXDH text says identity misbinding "can't be reliably prevented" by the handshake alone [S18] | IETF `draft-ietf-keytrans-architecture-11` (2026-11-01), still a draft [S25]. Out of v0.4. |

**What remote SAS needs in the specification (my analysis).** A new mode value, bound into the root through `ctx = u8(mode)` exactly as optical and SAS are today (TM-4), so a remote pairing can never be shown as an in-person one. A retry limit and a visible count of failed attempts per invitation. A decision on SAS length for the remote mode. A rule that the invitation is single-use and expires. A way to raise the trust label later by an in-person check, never silently.

---

## 6. Bridging LoRa and the internet

### 6.1 One node with both carriers

This is the easy case and should be normative in v0.4. The session is one state machine; carriers are pipes.

- **Send policy.** Any frame may go on any carrier the peer can receive on. Sending one frame on both carriers is safe: the second copy finds no tag. It spends airtime, so the default should be internet first and LoRa when the internet is absent. A sender cannot tell which carrier delivered, because v0.3 has no per-message acknowledgement.
- **Reordering.** A LoRa frame can overtake older frames waiting in a mailbox. The two-block look-ahead and 64 skipped keys absorb a bounded amount. Beyond that, rule (b) and rule (g) RESYNCs recover.
- **Sizes.** The session uses the smallest frame limit and the smallest chunk payload of the carriers in use, or pins each Braid object to one carrier (C-05).
- **Padding.** A padded blob does not fit a LoRa frame. Padding and the outer envelope belong to the mailbox adapter and are removed before a frame goes to a radio.

### 6.2 A gateway that forwards opaque frames

A gateway hears frames it cannot attribute: there is no address in a Cairn frame. Three designs, smallest first (my analysis):

1. **Channel mirror.** The gateway uploads every Cairn-port frame it hears to one shared queue per mesh channel; subscribers download everything and filter by tag, which is how a radio already behaves. This is the Meshtastic MQTT model [S12]. It needs no per-user setup and does not scale.
2. **Delegated downlink.** An off-grid user gives a gateway the fetch credential of a dedicated queue. Contacts write to it; the gateway transmits what it fetches. The gateway must enforce airtime and duty-cycle budgets and must refuse blobs larger than the LoRa frame.
3. **Paired gateway.** The user pairs with the gateway and tunnels frames inside that session. Twenty-one more bytes per LoRa frame, and the gateway becomes a contact.

**What a gateway learns** in designs 1 and 2: exactly what the air shows (frame bytes, the clear type byte, lengths, timing, the carrier's source node id), plus the queue identifiers it serves and the link between a mesh node id and a queue. It can drop, delay and replay; replays are rejected. It learns no content and holds no session key.

**Recommendation.** Put design 1 and 2 in v0.4 as informative text with open questions. Implement no gateway until one node with both carriers is tested. A gateway transmits third-party encrypted traffic, which the threat model already restricts to licence-free bands (residual risk 10).

---

## 7. Deployment reality

**What comparable projects ship as their minimum.**

| Project | Minimum a stranger needs | Source |
|---|---|---|
| SimpleX | An app with preset servers. To self-host: an install script (Ubuntu), a prebuilt binary, Docker Compose, or a Linode one-click image; a VPS and a domain | [S3] |
| Nostr | Any client and a list of public relays | [S8] |
| Briar | The Android app; optionally a second app on a spare phone as the mailbox, linked by QR | [S7] |
| Meshtastic | Firmware and a public MQTT broker that the project runs and restricts | [S12] |
| iroh | A library with public relays hard-coded, marked as for development and testing | [S14] |

**A credible minimum for Cairn** (my analysis): (1) a two-terminal demonstration on one computer with a local mailbox, runnable from a clone with one command; (2) a single static `cairn-mailbox` binary and a Docker image; (3) a command-line client; (4) a public test mailbox, clearly labelled as a test with no promises, only after the owner accepts the duties below; (5) a phone app later (roadmap Phase 4). Push notifications (APNs, FCM) decide whether asynchronous messaging feels usable on a phone and add a metadata channel to Apple and Google; they are outside v0.4 and must be named as an open item.

**Cost.** A shared virtual server starts "from EUR 5.49" a month before VAT at one large European host [S27]; the plan's size was not shown on the page. A mailbox moves small blobs and keeps them briefly, so the load is light (my estimate, not measured). A domain and an operator's time are the rest.

**Legal exposure of operating a mailbox (general information, not legal advice; get advice before running a public one).**

- **EU, Digital Services Act.** Recital 14 puts private messaging outside the "online platform" definition. Recitals 28 and 29 say messaging services can benefit from the liability exemptions "to the extent that they qualify" as mere conduit, caching or hosting, judged "solely" on technical function [S26]. A mailbox that stores blobs for days may be judged hosting, not mere conduit; I found no authority on that point (not verified). The articles themselves (4, 6, 8 on no general monitoring, 11 to 15 on contact points, terms and reporting, with exemptions for micro and small enterprises) were not re-read in this session; a law-firm summary confirms the mere conduit and hosting structure [S26].
- **EU, child sexual abuse regulation ("chat control").** Still in trilogue. The Council's position of 2025-11-26 made scanning voluntary; a sixth trilogue was held on 2026-09-29 and a seventh was tentatively set for December 2026 (Council documents via search; not read directly) [S26]. The outcome can change the duties of any messaging operator in the EU.
- **United States.** 18 U.S.C. 2258A requires a provider to report "after obtaining actual knowledge" of apparent child-exploitation material, with fines up to USD 600,000 for a first knowing and willful failure by a provider under 100 million monthly users; subsection (f) says nothing requires a provider to monitor users or "affirmatively search, screen, or scan" [S26]. A content-blind relay rarely gains actual knowledge. Section 230 and export-control notification rules for published cryptography were not checked in this session.
- **United Kingdom.** The Online Safety Act gives Ofcom the power to require accredited detection technology by a section 121 notice, after a skilled person's report and a warning notice [S26]. How the Act's duties fall on a very small one-to-one encrypted service was not found (not verified).
- **Data protection.** Queue identifiers and IP addresses are personal data under the GDPR (my statement, not checked). Log nothing by default, and publish what is kept.

---

## 8. Post-quantum state of the art, 2026-11-21

| Item | State | Bearing on Cairn |
|---|---|---|
| **Signal PQXDH** | Specification revision 3 (2023-05-24, updated 2024-01-23). Authentication is classical only; the text calls post-quantum deniable mutual authentication an open problem [S18]. A formal analysis (USENIX Security 2024, ProVerif and CryptoVerif) found a key-encoding confusion and a KEM re-encapsulation weakness in the first text; the deployed app was not exploitable, and the specification was revised [S19] | Cairn's combiner binds every ciphertext and public key (§4.2), which is the mitigation that analysis asked for. Cairn's in-person pairing does not rest on a classical signature for authentication of the root, which is a real difference; a remote tier must not quietly reintroduce one. |
| **Double Ratchet revision 4** (2025-11-04) | Now contains the Sparse Post-Quantum Ratchet and the Triple Ratchet. The two ratchets run in parallel and each message key is `KDF_HYBRID(ec_mk, pq_mk)`. It warns that dropped messages slow the post-quantum ratchet [S18] | **Cairn composes differently**: it absorbs a confirmed Braid key into the classical ratchet step, and a Braid MAC failure halts the session. Signal's argument that the Triple Ratchet is no weaker than the Double Ratchet even if the post-quantum part fails does not carry over automatically. A 2026 ProVerif analysis of the Double Ratchet is reported to model an insecure SPQR and keep its guarantees (search summary only; paper not read) [S21]. v0.4 should state this difference plainly. |
| **ML-KEM Braid** | Revision 1 (2025-02-21, updated 2025-09-26), public domain. Header is a 32-byte seed plus `SHA3-256(ek_seed \|\| ek_vector)` as the page was summarised; Reed-Solomon over GF(2^16) recommended; a party that never replies means the session never heals; on a MAC failure, do not continue the session [S18] | Confirms Cairn's reading, including the hash-order mismatch that revision 6 corrected against the library. Cairn's "halt on MAC failure" follows the text. No published attack on the Braid or SPQR was found. Formal models exist and are run in the designers' CI by their own account [S21]. |
| **Apple PQ3** | Deployed 2024. Reduction-based analysis by Stebila (ePrint 2024/357, funded by Apple) and a Tamarin analysis by Linker, Sasse and Basin (USENIX Security 2025) both support its claims [S20]. No independent criticism of the analyses was found | Its rekey cadence and per-device KEM key are already in the repository's prior-art note. Nothing new for the carrier. |
| **MLS post-quantum ciphersuites** | `draft-ietf-mls-pq-ciphersuites-08` (2026-11-18) is in IETF Last Call until 2026-12-03, with a telechat on 2026-12-17. It defines hybrid ML-KEM-768 with X25519 or P-256, ML-KEM-1024 with P-384, pure ML-KEM suites, and three suites with ML-DSA signatures [S22] | A sign that hybrid ML-KEM-768 plus X25519 is becoming the common choice. Relevant if Cairn ever does groups; not for v0.4. |
| **X-Wing** | `draft-connolly-cfrg-xwing-kem-11` (2026-09-23), Independent Submission stream, state "Submission Received"; not an RFC and not a CFRG document [S22]. `draft-irtf-cfrg-concrete-hybrid-kems-04` defines MLKEM768-X25519 and states it is identical to X-Wing as of draft 10 [S22]. `draft-irtf-cfrg-hybrid-kems-12` gives the generic frameworks (UG, UK, CG, CK) [S22]. Security proof: ePrint 2024/039 [S23] | Cairn pins draft 11 (§4.1). The construction is stable; the document that finally standardises it may carry the CFRG name. A note in v0.4 is enough. |
| **KEM binding** | "Keeping Up with the KEMs" (ePrint 2023/1933) defines binding notions; a follow-up (ePrint 2024/523) reports that ML-KEM is not MAL-BIND-K-CT or MAL-BIND-K-PK (secondary summary; papers not read) [S23] | Cairn never relies on a bare KEM secret: pairing uses the binding combiner and the Braid has its own MACs. Worth one sentence in the v0.4 security considerations. |
| **HQC** | Selected by NIST in March 2025. I could not confirm that a draft FIPS 207 has been published. NIST's project page says the process "is underway"; an IETF draft of October 2026 still calls FIPS 207 forthcoming [S24] | The delegated default stands: no suite 2 work now. |
| **Rosenpass** | Not re-checked. The repository's prior-art note records Apache-2.0 and MIT, static Classic McEliece, and a ProVerif model; the same note records a BSI statement of September 2026 against Classic McEliece in new developments | No bearing on the mailbox. Its ProVerif layout remains a useful reference. |
| **Post-quantum PAKE** | Individual draft only (§5.2) | Do not implement. |
| **Key transparency** | IETF architecture draft at revision 11, not an RFC [S25] | Out of scope. |
| **Transport security for the mailbox** | Not researched: which Rust TLS stacks offer a hybrid key exchange by default, and their licences | The mailbox's TLS protects only metadata. Content never depends on it. A recorded TLS session broken later reveals queue identifiers and timing, not messages. |

---

## 9. Recommendation

### 9.1 Primary: the Cairn mailbox

A separate program and a separate client adapter, both outside `cairn-core`. The core stays `no_std` and sans-I/O.

- **Server.** One static binary. Stores opaque blobs of fixed sizes in queues. Four operations: create a queue, write to a send identifier, fetch from a receive identifier (long poll or a held connection), acknowledge and delete. Per-queue quota, a retention time, a blob size cap, idle-queue expiry, creation limited by rate or by an operator password. No accounts, no identities, no logs by default. The server's public key hash is part of every address, so a self-hosted server needs no certificate authority.
- **Client adapter.** Pads each frame into a blob, optionally wraps it in an outer envelope under the descriptor's envelope key so the operator sees neither type byte nor length, writes it, and on the other side fetches, unwraps, passes the §7 frame to the core, and acknowledges only after the core's commit.
- **Core change.** One new authenticated frame type carrying the mailbox descriptor and its rotation counter. Nothing else.
- **Why.** It is the smallest thing that meets "recipient offline" and needs no change to cryptography. The server is replaceable, self-hostable and learns no identity. The design reuses ideas that SimpleX has run in public for years [S1][S2] without using its AGPL code. It fits the decision already recorded on 2026-11-20.

### 9.2 Fallback: Nostr relays as dumb transport

The same adapter interface, with a relay in place of the mailbox: the queue identifier becomes a per-contact public key in a `p` tag, the blob becomes event content signed by a one-time key, and the recipient subscribes by tag.

- **Why.** It is the only existing open network that stores for offline recipients, has many independent operators, and has a licence-clean protocol. A stranger can try Cairn with no server from the project.
- **Why only a fallback.** Retention and acceptance are each relay's choice; opaque blobs may be treated as spam; it adds secp256k1 signatures, JSON and WebSocket; the recipient tag is visible to anyone the relay serves unless the relay enforces authentication [S8].
- **Not chosen as fallback.** iroh and libp2p (no offline delivery; good candidates later for a live fast link with NAT traversal), Reticulum and LXMF (licence), public MQTT (no storage promise, no privacy), SMP itself (AGPL reference code, a large protocol, and using another project's public servers for a different application is not something I verified to be permitted).

### 9.3 Sections a credible v0.4 needs, with the questions each must answer

1. **Scope and compatibility.** Is v0.4 a superset of v0.3 on the wire? How does a node learn that its peer accepts the new frame type [see correction of 2026-11-25], given that nothing is negotiated on air: a card field, a new suite identifier, or the arrival of a descriptor itself? What does a v0.3 node do with the new type (today: M-02, silent)?
2. **Carrier model.** What properties may a carrier have (lossy or reliable, ordered or not, storing or live)? Which rules of §7 and §10 depend on which property?
3. **Mailbox profile (§12 addition).** Largest frame, chunk payload, allowances on a reliable carrier, whether parity is sent, and the pacing of a capped sender's RESYNC retransmission.
4. **Mailbox service protocol.** Operations, encodings, errors, server authentication (pinned key or web PKI or both), fetch credential (bearer secret or a signature bound to the connection), delivery order, redelivery until acknowledged, quota behaviour (reject new writes or drop old ones), retention, and what the server MUST NOT store or log.
5. **Mailbox descriptor frame.** Fields and sizes, the frame type code, the rotation counter and the no-rollback rule, the grace period for the old queue, behaviour when the descriptor cannot be parsed, how many mailboxes per contact, and whether it may travel over LoRa.
6. **Blob format, padding and envelope.** Size buckets; the outer envelope's cipher, nonce and key source; what the operator sees with and without it; how padding is removed for a radio hop.
7. **Multi-carrier sessions.** Send policy, duplicate sending, the smallest-limit rule for body size and chunk payload, per-object carrier pinning, and reordering bounds against the look-ahead and the 64 skipped keys.
8. **Offline behaviour and liveness.** The send cap as a user-visible limit, recovery after mailbox drops and expiry, a drained backlog of thousands of frames, the reply limiter on a node that restarts often, and one-way conversations (no ratchet step, no healing).
9. **Remote pairing.** The rendezvous queues and the invitation format; the new mode value and its binding into the root; SAS length; retry limit; expiry; the trust label and how it is raised later; whether an invitation-link tier exists; PAKE and cold contact as non-normative text.
10. **Gateways (informative).** The three designs of §6.2, what a gateway learns, airtime enforcement, and band restrictions.
11. **Metadata and traffic analysis.** A table of who sees what (network observer, mailbox operator, gateway, relay), the automatic-reply timing leak, and what is explicitly not claimed.
12. **Denial of service.** Each abuse path and its bound.
13. **Failure table additions (§13).** New rows for descriptor errors, rotation rollback, envelope failure and oversize blobs.
14. **Properties for the model**, as in §6.6, §7.7 and §10.6 of v0.3.
15. **Test vectors and conformance** for the descriptor frame, the blob format and the service protocol.
16. **Open items and unsourced values**, in the style of §15.

### 9.4 New threat-model entries

| Entry | Content |
|---|---|
| **New adversary: mailbox operator** | Sees per queue: write and fetch times, blob counts and sizes (bucketed), both parties' IP addresses, and which queues share a connection. Can drop, delay, reorder, replay, refuse service and keep copies forever for later quantum decryption. Guaranteed: no content, no key, no identity from Cairn's bytes. Not guaranteed: anything about who talks to whom or when. |
| **New boundary: the mailbox service** | S: a fake server (pinned key). T: altered blobs (AEAD). I: the queue graph and IPs; a recorded TLS session broken later reveals queue identifiers. D: storage and connection floods; a leaked send identifier used to fill a quota. E: parser bugs in a public server. |
| **New boundary: the rendezvous for remote pairing** | A hostile rendezvous sees and controls all four flights and can force unlimited failed attempts. The SAS is the only authentication. |
| **New boundary: the call used to compare a SAS** | Impersonation of a voice or face; users who do not compare. |
| **New boundary: gateway** | Learns what the air shows plus queue-to-node linkage; can waste airtime; can be made to transmit by anyone who can write to its queue. |
| **Changed row: traffic analyst** | Internet timing correlation of automatic replies links the two directions of a conversation at the operator and at a network observer of both ends. |
| **Changed row: captures a device** | A state copy now also yields mailbox descriptors, fetch credentials and envelope keys, so the attacker can read and delete the victim's queued ciphertext until the queues rotate. |
| **New residual risks** | Harvest-now-decrypt-later is easier: a mailbox or a network tap records everything without being near a radio. A one-way asynchronous conversation never heals. Push notifications, if added, tell Apple or Google when a message arrives. An operator of a public mailbox carries legal duties that differ by country. |
| **May not be claimed** | Anonymity, unlinkability against the operator, or "metadata-private". |

### 9.5 ProVerif queries worth adding

The existing models already give the attacker every carrier, so storing, reordering and replaying by a mailbox need no new secrecy query. What is new:

1. **D1, descriptor agreement.** If B adopts descriptor d with counter r for its session with A, then A issued (d, r) in that session.
2. **D2, no rollback.** B never adopts a descriptor with a counter lower than one it has adopted, including when the older frame is accepted late from a skipped key.
3. **D3, descriptor secrecy.** The send identifier and envelope key are secret from an attacker without session state; and a descriptor sent in a classical epoch that absorbed a post-capture Braid key is secret from an attacker holding a pre-capture state copy (the H1a and H1b pattern).
4. **E1, envelope independence.** Revealing the envelope key and every fetch credential leaves M1 and M2 unchanged. A control: with the envelope key revealed, the type byte is known (expected false for type secrecy).
5. **R1, remote mode agreement.** P3 restated for the remote SAS mode, with the call as the authentic channel: both parties agree on the mode value, the transcript and the root.
6. **R2, no label confusion.** No run exists in which one party records an in-person mode and the other a remote mode for the same root.
7. **R3, rendezvous as attacker.** P3 holds when the attacker is the rendezvous and holds every invitation value. If an invitation-link tier is specified: secrecy of the root when the invitation secret leaks after pairing (expected true), and a control where it leaks before (expected false).
8. **X1, cross-carrier duplicate.** A frame delivered on two carriers is accepted once (a restatement of M2 with two channels).

Liveness (send cap through a mailbox, recovery after drops, capped RESYNC pacing) is not for ProVerif. It belongs in `cairn-sim`, as §7.6 already rules for the LoRa case.

### 9.6 Implementation order, in small verifiable steps

Each step ends with an executable check. Steps 1 to 3 change no wire bytes and can be spikes or simulations, which the adopted order allows before the v0.4 draft.

1. **In-process mailbox in `cairn-sim`.** A store-and-forward carrier model: first-in first-out, recipient offline for a set time, optional quota drop and expiry. Tests: 100 frames sent while the peer is offline are each delivered once; a dropped run longer than 64 frames recovers through a RESYNC; a capped sender does not grow the queue without bound once pacing is defined.
2. **Two nodes and a local relay on one computer.** A spike under `spikes/`: a tiny TCP mailbox using the existing fast link record, and two processes holding a test session built with `Session::establish_ratcheted` (pairing is not implemented). One process sends while the other is stopped; the other starts and reads. Check: a scripted run with an exit code, and a restart of the mailbox in the middle.
3. **One session over two simulated carriers** (already in the long plan): simulated LoRa and the mailbox model interleaved. Check: delivery with duplicates on both carriers, a Braid epoch with one chunk payload, reordering inside the look-ahead.
4. **v0.4 draft sections 1 to 8 and 11 to 16, the threat-model changes, and queries D1 to D3, E1, X1.** Review as v0.3 was reviewed. Owner ratifies.
5. **Descriptor frame and rotation in the core**, test first, with conformance rows read from the v0.4 tables.
6. **The real mailbox.** Pinned server key, fetch credentials, quotas, retention, padding, envelope. Fuzz the server's parser. A Docker image. Dependency gate for the TLS stack and any runtime.
7. **v0.4 section 9 and queries R1 to R3, then remote SAS pairing** over rendezvous queues. This waits for pairing itself (Phase 1 Task 14 onward).
8. **Nostr adapter** behind the same interface, if the owner accepts the dependency.
9. **Gateway**, after a decision on which mesh (still open).
10. **Public test mailbox**, only on the owner's explicit yes.

### 9.7 Decisions that belong to the owner

1. **Operate a public test mailbox or not, and when.** It means a named operator, a country, terms, an abuse contact, a cost, and legal duties. Publishing, deploying and spending are his gates.
2. **Open or gated queue creation** on that mailbox (open with rate limits, or an invitation password).
3. **Metadata posture for a first release.** Is "the operator sees IP addresses and the queue graph" acceptable for v0.4, with Tor or a proxy hop later, or is a proxy required before anything public?
4. **May v0.4 add a frame type and a pairing mode value**, and how is v0.4 signalled (card field or new suite identifier)? This is the first wire change since the freeze.
5. **Remote pairing tiers.** Remote SAS only (the default), or also a named invitation-link tier. The SAS length for remote use. The wording of the trust labels.
6. **The fallback.** Accept a Nostr adapter and its secp256k1 dependency, or ship with no fallback.
7. **Licence of the mailbox server.** Apache-2.0 or MIT like the rest, or a copyleft licence for the server as SimpleX and Matrix chose.
8. **Push notifications** on phones, when the app phase arrives.
9. **Whether internet work may start as spikes now**, or waits until the Phase 1 core is reviewed. The adopted order says core first.

---

## 10. What I am unsure of

- Whether a store-and-forward mailbox is "mere conduit" or "hosting" under the Digital Services Act, and how the UK Act treats a tiny one-to-one service. Not found.
- The current state of the EU child sexual abuse regulation; sources conflict on whether the September 2026 trilogue concluded.
- Whether public Nostr relays will accept and keep opaque application blobs at useful volumes. Not tested.
- Licences I did not confirm from a primary page: Briar Mailbox, Session, LXMF, Arti, rust-libp2p, nostr-rs-relay, Mosquitto, Meshtastic firmware, and any Rust TLS stack against `deny.toml`.
- Whether draft FIPS 207 (HQC) has been published.
- Embedded clients (TLS, WebSocket, MQTT on `no_std`): not researched. The claim that a plain TLS client is the lightest option is my judgement.
- The capped-sender and reply-limiter behaviour through a mailbox is reasoned from the specification text, not simulated. Step 1 exists to find out.
- The Braid header hash order quoted in §8 comes from a tool summary of Signal's page; revision 6 of the Cairn specification already rests on a direct test of the library, which is the stronger evidence.
- Several long pages were read only in part (SMP specification first 100,000 characters plus the tail; RFC 9750; the PQ PAKE draft; the DSA recitals only).
- The size of a mailbox descriptor, the retention figures and the cost estimate are my arithmetic or estimates.

---

## 11. Sources (all retrieved 2026-11-21)

Repository: `docs/spec/cairn-wire-v0.3.md` (§4, §6, §7, §10 to §13, §15), `crates/cairn-core/src/profile.rs`, `stages/00_design/output/decisions.md`, `stages/00_design/output/threat_model.md`, `docs/status.md`, `README.md`, `deny.toml`, `model/README.md`, `research_notes/Quantum safe LoRa messaging/protocol_prior_art.md` and `pq_primitives.md`.

- [S1] SimpleX Messaging Protocol, https://github.com/simplex-chat/simplexmq/blob/stable/protocol/simplex-messaging.md (read in part)
- [S2] SimpleX overview, https://github.com/simplex-chat/simplexmq/blob/stable/protocol/overview-tjr.md
- [S3] SimpleX server guide, https://simplex.chat/docs/server.html
- [S4] Signal, "Sealed sender", 2018-10-29, https://signal.org/blog/sealed-sender/
- [S5] Martiny et al., "Improving Signal's Sealed Sender", NDSS 2021, https://ndss-symposium.org/ndss-paper/improving-signals-sealed-sender (via search summary)
- [S6] Session: https://docs.getsession.org/session-network/session-nodes/swarms ; https://github.com/oxen-io/oxen-docs-gitbook/blob/master/products-built-on-oxen/session/message-routing.md ; https://getsession.org/dev-diary-the-rise-and-fall-of-the-zombie-swarm ; https://getsession.org/self-deleting-messages (last three via search summary)
- [S7] Briar Mailbox release note, https://briarproject.org/news/2023-briar-mailbox-released/ (via search summary); repository https://code.briarproject.org/briar/briar-mailbox returned HTTP 403
- [S8] Nostr NIP-59 https://github.com/nostr-protocol/nips/blob/master/59.md ; NIP-17 https://github.com/nostr-protocol/nips/blob/master/17.md ; NIP-11 https://github.com/nostr-protocol/nips/blob/master/11.md
- [S9] strfry, https://github.com/hoytech/strfry
- [S10] RFC 9750, The MLS Architecture, https://www.rfc-editor.org/rfc/rfc9750.html (read in part)
- [S11] Element, "A new home and license (AGPL) for Synapse and friends", https://element.io/blog/element-to-adopt-agplv3/ (via search summary)
- [S12] Meshtastic MQTT module, https://meshtastic.org/docs/configuration/module/mqtt/ ; "Recent public MQTT broker changes", https://meshtastic.org/blog/recent-public-mqtt-broker-changes/ ; https://meshtastic.org/docs/software/integrations/mqtt/ (zero-hop, via search summary)
- [S13] Reticulum licence, https://raw.githubusercontent.com/markqvist/Reticulum/master/LICENSE ; interfaces, https://reticulum.network/manual/interfaces.html ; LXMF, https://github.com/markqvist/LXMF
- [S14] iroh relays, https://docs.iroh.computer/concepts/relays ; iroh 1.0, https://iroh.computer/blog/v1 and https://docs.rs/crate/iroh/latest (via search summary)
- [S15] libp2p circuit relay v2, https://github.com/libp2p/specs/blob/master/relay/circuit-v2.md
- [S16] Tor onion service implementations, https://onionservices.torproject.org/dev/implementations/ ; Arti 2.5.1, https://blog.torproject.org/arti_2_5_1_released/ (via search summary)
- [S17] rumqtt, https://github.com/bytebeamio/rumqtt/blob/main/README.md (via search summary)
- [S18] Signal specifications: ML-KEM Braid, https://signal.org/docs/specifications/mlkembraid/ ; Double Ratchet revision 4, https://signal.org/docs/specifications/doubleratchet/ ; PQXDH revision 3, https://signal.org/docs/specifications/pqxdh/ (specifications only; no source code read)
- [S19] Bhargavan, Jacomme, Kiefer, Schmidt, USENIX Security 2024, https://www.usenix.org/conference/usenixsecurity24/presentation/bhargavan ; https://cryspen.com/post/pqxdh/ (via search summary)
- [S20] Stebila, ePrint 2024/357, https://eprint.iacr.org/2024/357 ; Linker, Sasse, Basin, USENIX Security 2025, https://www.usenix.org/conference/usenixsecurity25/presentation/linker (via search summary)
- [S21] Cryspen, "Helping Secure Signal's Post-Quantum Transition", https://cryspen.com/post/signal-spqr-verification/ ; Double Ratchet ProVerif analysis, https://mrg.cs.ox.ac.uk/publications/automated-formal-analysis-of-signals-double-ratchet-attacks-fixes-and-security-proofs/main.pdf (both via search summary)
- [S22] IETF datatracker: https://datatracker.ietf.org/doc/draft-connolly-cfrg-xwing-kem/ ; https://datatracker.ietf.org/doc/draft-irtf-cfrg-hybrid-kems/ ; https://datatracker.ietf.org/doc/draft-irtf-cfrg-concrete-hybrid-kems/ ; https://datatracker.ietf.org/doc/draft-ietf-mls-pq-ciphersuites/ ; https://datatracker.ietf.org/doc/draft-vos-cfrg-pqpake/ ; https://datatracker.ietf.org/doc/draft-irtf-cfrg-cpace/
- [S23] ePrint 2023/1933, https://eprint.iacr.org/2023/1933 ; ePrint 2024/039, https://eprint.iacr.org/2024/039 ; ePrint 2024/523, https://eprint.iacr.org/2024/523.pdf (via search summary)
- [S24] NIST, HQC selection, https://www.nist.gov/news-events/news/2025/03/nist-selects-hqc-fifth-algorithm-post-quantum-encryption (via search summary); https://csrc.nist.gov/projects/post-quantum-cryptography ; https://www.ietf.org/archive/id/draft-preussmattsson-tls-hqckem-03.html (via search summary)
- [S25] Key Transparency architecture, https://www.ietf.org/archive/id/draft-ietf-keytrans-architecture-11.txt (via search summary)
- [S26] 18 U.S.C. 2258A, https://www.law.cornell.edu/uscode/text/18/2258A ; Regulation (EU) 2022/2065, https://eur-lex.europa.eu/legal-content/EN/TXT/HTML/?uri=CELEX:32022R2065 (recitals only) ; Freshfields on DSA liability, https://www.freshfields.com/en/our-thinking/blogs/technology-quotient/the-digital-services-act-new-liability-rules-102iiyf (via search summary) ; Council documents on the CSA regulation, https://data.consilium.europa.eu/doc/document/ST-10499-2026-INIT/en/pdf and https://eucrim.eu/news/csa-regulation-council-position-reached/ (via search summary) ; Online Safety Act 2023 section 121, https://www.legislation.gov.uk/ukpga/2023/50/section/121 (via search summary)
- [S27] Hetzner Cloud, https://www.hetzner.com/cloud/
- [S28] RFC 9458, Oblivious HTTP, January 2024, https://www.rfc-editor.org/rfc/rfc9458.html (via search summary; named in this note only as a possible proxy hop)
- [S29] simplexmq licence, https://hackage-origin.haskell.org/package/simplexmq (via search summary)
- [S30] Trail of Bits, SimpleX reviews, https://trailofbits.com/library/simplex-chat/ (via search summary)
