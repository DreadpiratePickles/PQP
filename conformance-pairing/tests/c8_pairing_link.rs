#![forbid(unsafe_code)]
//! C8 oracle, round 3: the pairing-link rule of proposed ruling R7-C8
//! (`stages/00_design/output/u5_capabilities_design.md`, section 6 item 2;
//! draft `docs/spec-drafts/v0.4/capabilities.md`, §7.8.5 "Over the pairing
//! link"). It lives here because the `conformance/` manifest is frozen and
//! cannot enable cairn-core's `pairing` feature (README).
//!
//! While §12 framing is in force on the pairing link (v0.3 §6.2 revision 6,
//! line 258: from this device's Done until its next START), every frame the
//! node's tick releases for the peer of that pairing run also goes over the
//! link as a §12 record of the same bytes, as the hello does (§6.4). So an
//! in-person pairing whose link stays open (v0.3 line 428) completes the
//! capability exchange before the users part, with no carrier at all.
//!
//! `#[ignore]`: `make verify` runs this package's tests, and the unit fails
//! until the C8 build. It compiles today. The slice review runs it with
//! `cargo test --manifest-path conformance-pairing/Cargo.toml --test
//! c8_pairing_link -- --ignored`, a merge condition of the build (design
//! section 13). Not a checklist unit: the loop's checklist runs only
//! `conformance/tests/c8.rs`.
//!
//! The pairing driver (`party`, `route`, `pair`) follows
//! `tests/pairing_heap_scan.rs` (`party`, `route` and `run`), without its
//! allocator and its secret recording.

use std::collections::VecDeque;

use cairn_core::controller::{ControllerMsg, Mode};
use cairn_core::node::{Node, NodeConfig, Output};
use cairn_core::{Fingerprint, Role, MESHTASTIC};
use cairn_primitives::{Entropy, PrimError};
use cairn_sim::phone::Phone;
use cairn_store::mem::MemMedium;
use cairn_store::SessionStatus;

const ISSUED_AT: u64 = 1_000;
const NOT_AFTER: u64 = 4_000_000_000;
/// The phones' clock, before `NOT_AFTER`.
const NOW: u64 = 2_000_000;
/// The optical secret both phones hold (a test value).
const OS: [u8; 32] = [0x5C; 32];

/// Deterministic node entropy (an arbitrary test sequence, not a vector).
struct Seq {
    next: u128,
}

impl Entropy for Seq {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let mut state = self.next;
        for chunk in out.chunks_mut(16) {
            chunk.copy_from_slice(&state.to_le_bytes()[..chunk.len()]);
            state = state.wrapping_mul(0x9E37).wrapping_add(1);
        }
        Ok(())
    }
}

type N = Node<MemMedium, Seq>;

struct Party {
    node: N,
    phone: Phone,
}

fn controller_msgs(outputs: &[Output]) -> Vec<Vec<u8>> {
    let msgs = outputs.iter().filter_map(|output| match output {
        Output::Controller(m) => Some(m.clone()),
        _ => None,
    });
    msgs.collect()
}

/// Boot on a blank medium and provision from a phone seeded `phone_seed`.
fn party(phone_seed: u64, start: u128) -> Party {
    let config = NodeConfig::new(MESHTASTIC);
    let mut node = N::boot(MemMedium::new(8, 32), Seq { next: start }, config)
        .unwrap()
        .0;
    let mut phone = Phone::from_seed(phone_seed);
    let report = controller_msgs(&node.key_report().unwrap());
    let install = phone
        .on_key_report(&report[0], ISSUED_AT, NOT_AFTER)
        .unwrap();
    node.on_controller(&install);
    assert!(node.certificate().is_some(), "provisioned");
    Party { node, phone }
}

type Queue = VecDeque<(Role, bool, Vec<u8>)>;

/// Route one node call's outputs: pairing-link bytes to the other node,
/// controller messages to the sender's phone, which may answer. Carrier
/// frames are dropped: this unit has no carrier.
fn route(from: Role, outputs: &[Output], me: &mut Party, queue: &mut Queue) {
    let other = match from {
        Role::I => Role::R,
        Role::R => Role::I,
    };
    for output in outputs {
        match output {
            Output::PairingLink(bytes) => queue.push_back((other, true, bytes.clone())),
            Output::Controller(m) => {
                if let Ok(ControllerMsg::PeerCert(cert)) = ControllerMsg::parse_from_node(m) {
                    let verdict = me.phone.peer_verdict(&cert[..], NOW, false);
                    queue.push_back((from, false, verdict));
                }
            }
            _ => {}
        }
    }
}

/// An optical pairing of two fresh nodes, run until nothing moves, with the
/// link kept open: every pairing-link byte is delivered, so I's hello
/// promotes R over the link.
fn pair() -> (Party, Party) {
    let mut i = party(11, 10_000);
    let mut r = party(22, 20_000);
    i.node.set_pairing_role(Role::I);
    r.node.set_pairing_role(Role::R);
    let mut queue = Queue::new();
    let (start_r, _) = r.phone.pair_start(Mode::Optical.byte(), &OS);
    let (start_i, _) = i.phone.pair_start(Mode::Optical.byte(), &OS);
    let out = r.node.on_controller(&start_r);
    route(Role::R, &out, &mut r, &mut queue);
    let out = i.node.on_controller(&start_i);
    route(Role::I, &out, &mut i, &mut queue);
    while let Some((to, link, bytes)) = queue.pop_front() {
        let me = match to {
            Role::I => &mut i,
            Role::R => &mut r,
        };
        let out = if link {
            me.node.on_pairing_link(&bytes)
        } else {
            me.node.on_controller(&bytes)
        };
        route(to, &out, me, &mut queue);
    }
    (i, r)
}

fn statuses(party: &Party) -> Vec<SessionStatus> {
    let rows = party.node.sessions().into_iter();
    rows.map(|row| row.status).collect()
}

/// A tick of `who`: its link records and carrier frames. Every link record
/// is a §12 record (u16 big-endian length, then the frame) of a carrier
/// frame of the same tick, byte for byte (one ciphertext).
fn tick(who: &mut Party, t: u64, what: &str) -> Vec<Vec<u8>> {
    let out = who.node.tick(t);
    let mut link = Vec::new();
    let mut carrier = Vec::new();
    for o in &out {
        match o {
            Output::PairingLink(bytes) => link.push(bytes.clone()),
            Output::Carrier { frame, .. } => carrier.push(frame.clone()),
            _ => {}
        }
    }
    for record in &link {
        assert!(record.len() > 2, "{what}: a link record holds a frame");
        let len = usize::from(u16::from_be_bytes([record[0], record[1]]));
        assert_eq!(len, record.len() - 2, "{what}: §12 record length");
        assert!(
            carrier.iter().any(|f| f[..] == record[2..]),
            "{what}: the link copy is a frame the tick also released by carrier"
        );
    }
    assert_eq!(
        link.len(),
        carrier.len(),
        "{what}: every frame the tick released for the link's peer also goes over the link"
    );
    link
}

fn gated(who: &mut Party, peer: &Fingerprint, what: &str) {
    let got = who.node.send(peer, b"too early");
    assert_eq!(
        got.as_ref().err().map(|e| format!("{e:?}")),
        Some("Capability(K09)".to_string()),
        "{what}: the exchange gate refuses the send: {got:?}"
    );
}

/// Unit `c8_pairing_link_completes_the_exchange`: after an optical pairing
/// whose link stays open, with no carrier frame ever delivered, I's first
/// tick sends its statement over the link, R's next tick its answer, and
/// I's next tick its own answer; both users may then send.
#[test]
#[ignore = "C8 oracle (proposed ruling R7-C8, round 3): fails until the C8 build; the slice review runs it with --ignored"]
fn c8_pairing_link_completes_the_exchange() {
    let (mut i, mut r) = pair();
    assert_eq!(statuses(&i), vec![SessionStatus::Paired], "I is Paired");
    assert_eq!(
        statuses(&r),
        vec![SessionStatus::Paired],
        "the hello promoted R over the link"
    );
    let fp_i = i.node.fingerprint().expect("I's fingerprint");
    let fp_r = r.node.fingerprint().expect("R's fingerprint");
    gated(&mut i, &fp_r, "I before any statement");
    gated(&mut r, &fp_i, "R before any statement");

    let mine = tick(&mut i, 1, "I's first tick");
    assert_eq!(mine.len(), 1, "I's statement goes over the link");
    for record in &mine {
        r.node.on_pairing_link(record);
    }
    let answer = tick(&mut r, 1, "R's next tick");
    assert_eq!(answer.len(), 1, "R's answer goes over the link");
    for record in &answer {
        i.node.on_pairing_link(record);
    }
    assert!(
        i.node.send(&fp_r, b"hello").is_ok(),
        "I may send once R's answer acknowledged I's statement"
    );
    let last = tick(&mut i, 2, "I's next tick");
    assert_eq!(last.len(), 1, "I's answer goes over the link");
    for record in &last {
        r.node.on_pairing_link(record);
    }
    assert!(
        r.node.send(&fp_i, b"hello").is_ok(),
        "R may send once I's answer acknowledged R's statement"
    );
}
