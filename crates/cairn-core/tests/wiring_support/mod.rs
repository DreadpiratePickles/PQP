//! Two nodes wired to two test phones, a pairing link and a carrier, all in
//! memory. The phones answer as a user who accepts the peer and confirms
//! matching digits; hooks let a test drop or inspect pairing-link bytes and
//! arm faults on a node's medium.
#![allow(dead_code)]

use std::collections::VecDeque;

use cairn_core::cert::{device_fingerprint, CARD_LEN};
use cairn_core::controller::{ControllerMsg, Mode, PairResult};
use cairn_core::node::{Node, NodeConfig, Output, Status};
use cairn_core::{Fingerprint, Role, MESHTASTIC};
use cairn_primitives::{Entropy, PrimError};
use cairn_sim::phone::Phone;
use cairn_store::mem::MemMedium;
use cairn_store::Medium;

/// Deterministic node entropy (as `node_support::SeqEntropy`).
pub struct SeqEntropy {
    pub next: u128,
}

impl Entropy for SeqEntropy {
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

/// What a 32-byte draw of [`SeqEntropy`] returns when `next` was `n - 1`.
pub fn seq_draw32(n: u128) -> [u8; 32] {
    let mut e = SeqEntropy { next: n - 1 };
    let mut out = [0u8; 32];
    e.fill(&mut out).unwrap();
    out
}

pub type N = Node<MemMedium, SeqEntropy>;

pub const ISSUED_AT: u64 = 1_000;
pub const NOT_AFTER: u64 = 4_000_000_000;
/// The phones' clock, before `NOT_AFTER`.
pub const NOW: u64 = 2_000_000;
pub const OS: [u8; 32] = [0x5C; 32];

pub fn config() -> NodeConfig {
    NodeConfig::new(MESHTASTIC)
}

pub fn medium() -> MemMedium {
    MemMedium::new(8, 32)
}

pub fn boot(medium: MemMedium, start: u128) -> N {
    N::boot(medium, SeqEntropy { next: start }, config())
        .expect("boot")
        .0
}

/// Power loss and boot again.
pub fn reboot(node: N, start: u128) -> N {
    boot(node.into_medium().reboot(), start)
}

pub fn controller_msgs(outputs: &[Output]) -> Vec<Vec<u8>> {
    outputs
        .iter()
        .filter_map(|o| match o {
            Output::Controller(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

pub fn link_bytes(outputs: &[Output]) -> Vec<Vec<u8>> {
    outputs
        .iter()
        .filter_map(|o| match o {
            Output::PairingLink(b) => Some(b.clone()),
            _ => None,
        })
        .collect()
}

pub fn carrier_frames(outputs: &[Output]) -> Vec<Vec<u8>> {
    outputs
        .iter()
        .filter_map(|o| match o {
            Output::Carrier { frame, .. } => Some(frame.clone()),
            _ => None,
        })
        .collect()
}

pub fn delivered(outputs: &[Output]) -> Vec<Vec<u8>> {
    outputs
        .iter()
        .filter_map(|o| match o {
            Output::Deliver { body, .. } => Some(body.clone()),
            _ => None,
        })
        .collect()
}

pub fn statuses(outputs: &[Output]) -> Vec<Status> {
    outputs
        .iter()
        .filter_map(|o| match o {
            Output::Status { status, .. } => Some(*status),
            _ => None,
        })
        .collect()
}

/// The RESULT values among `outputs`.
pub fn results(outputs: &[Output]) -> Vec<PairResult> {
    controller_msgs(outputs)
        .iter()
        .filter_map(|m| match ControllerMsg::parse_from_node(m) {
            Ok(ControllerMsg::Result(r)) => Some(r),
            _ => None,
        })
        .collect()
}

/// A node and its phone.
pub struct Side {
    pub node: N,
    pub phone: Phone,
    /// Every output of the node, in order.
    pub log: Vec<Output>,
    pub sas: Option<u32>,
    /// PEER_VERDICT this phone sends: replace (0x02) or plain accept (0x01).
    pub replace: bool,
}

impl Side {
    pub fn fp(&self) -> Fingerprint {
        self.node.fingerprint().expect("provisioned")
    }

    pub fn results(&self) -> Vec<PairResult> {
        results(&self.log)
    }

    pub fn statuses(&self) -> Vec<Status> {
        statuses(&self.log)
    }
}

/// Boot a node on a blank medium and provision it from a phone seeded
/// `phone_seed`: KEY_REPORT out, CERT_INSTALL in.
pub fn provisioned(phone_seed: u64, start: u128) -> Side {
    let node = boot(medium(), start);
    provision(node, Phone::from_seed(phone_seed))
}

pub fn provision(mut node: N, mut phone: Phone) -> Side {
    let report = node.key_report().expect("key report");
    let msgs = controller_msgs(&report);
    assert_eq!(msgs.len(), 1, "one KEY_REPORT");
    let install = phone
        .on_key_report(&msgs[0], ISSUED_AT, NOT_AFTER)
        .expect("phone answers KEY_REPORT");
    let out = node.on_controller(&install);
    assert!(
        statuses(&out).is_empty(),
        "CERT_INSTALL accepted: {:?}",
        statuses(&out)
    );
    let cert = node.certificate().expect("installed").to_vec();
    assert_eq!(
        node.fingerprint(),
        Some(device_fingerprint(&cert[..CARD_LEN]))
    );
    Side {
        node,
        phone,
        log: report,
        sas: None,
        replace: false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    I,
    R,
}

enum Ev {
    Link(Who, Vec<u8>),
    Ctl(Who, Vec<u8>),
}

/// A hook on every pairing-link chunk before it reaches `Who`: return false
/// to drop it. The node it is about to reach is passed for arming faults.
pub type LinkHook<'a> = &'a mut dyn FnMut(Who, &[u8], &mut N) -> bool;

fn side<'a>(who: Who, i: &'a mut Side, r: &'a mut Side) -> &'a mut Side {
    match who {
        Who::I => i,
        Who::R => r,
    }
}

/// Route one node call's outputs: pairing-link bytes to the other node,
/// controller messages to this node's phone, which may answer.
fn route(from: Who, outputs: Vec<Output>, me: &mut Side, queue: &mut VecDeque<Ev>) {
    let other = match from {
        Who::I => Who::R,
        Who::R => Who::I,
    };
    for o in &outputs {
        match o {
            Output::PairingLink(b) => queue.push_back(Ev::Link(other, b.clone())),
            Output::Controller(m) => match ControllerMsg::parse_from_node(m) {
                Ok(ControllerMsg::PeerCert(cert)) => {
                    let verdict = me.phone.peer_verdict(&cert[..], NOW, me.replace);
                    queue.push_back(Ev::Ctl(from, verdict));
                }
                Ok(ControllerMsg::SasShow(v)) => me.sas = Some(v),
                Ok(_) => {}
                Err(e) => panic!("node sent a bad controller message: {e:?}"),
            },
            _ => {}
        }
    }
    me.log.extend(outputs);
}

/// Start a pairing in `mode` and run it until nothing moves. R's phone
/// starts first. In sas mode both users confirm once both digits are shown
/// and equal. `hook` sees every pairing-link chunk.
pub fn pair(i: &mut Side, r: &mut Side, mode: Mode, hook: LinkHook<'_>) {
    let os = match mode {
        Mode::Optical => OS,
        Mode::Sas => [0; 32],
    };
    i.node.set_pairing_role(Role::I);
    r.node.set_pairing_role(Role::R);
    i.sas = None;
    r.sas = None;
    let mut queue = VecDeque::new();
    let (start_r, _) = r.phone.pair_start(mode.byte(), &os);
    let (start_i, _) = i.phone.pair_start(mode.byte(), &os);
    queue.push_back(Ev::Ctl(Who::R, start_r));
    queue.push_back(Ev::Ctl(Who::I, start_i));
    let mut confirmed = false;
    loop {
        while let Some(ev) = queue.pop_front() {
            match ev {
                Ev::Link(to, bytes) => {
                    let me = side(to, i, r);
                    if hook(to, &bytes, &mut me.node) {
                        let out = me.node.on_pairing_link(&bytes);
                        route(to, out, me, &mut queue);
                    }
                }
                Ev::Ctl(to, bytes) => {
                    let me = side(to, i, r);
                    let out = me.node.on_controller(&bytes);
                    route(to, out, me, &mut queue);
                }
            }
        }
        if mode == Mode::Sas && !confirmed {
            if let (Some(a), Some(b)) = (i.sas, r.sas) {
                confirmed = true;
                let v = if a == b { 0x01 } else { 0x00 };
                queue.push_back(Ev::Ctl(Who::R, r.phone.user_verdict(v)));
                queue.push_back(Ev::Ctl(Who::I, i.phone.user_verdict(v)));
                continue;
            }
        }
        break;
    }
}

/// A hook that passes everything.
pub fn pass(_: Who, _: &[u8], _: &mut N) -> bool {
    true
}

/// True for a pairing-link chunk that is the §6.2 record of flight `n`.
pub fn is_flight(bytes: &[u8], len: u32, ty: u8) -> bool {
    bytes.len() > 4 && bytes[..4] == len.to_be_bytes() && bytes[4] == ty
}

pub fn is_flight3(bytes: &[u8]) -> bool {
    is_flight(bytes, 1185, 0x13)
}

pub fn is_flight4(bytes: &[u8]) -> bool {
    is_flight(bytes, 33, 0x14)
}

/// Send `count` messages from `a` to `b` over the carrier and check each is
/// delivered once, in order.
pub fn exchange(a: &mut Side, b: &mut Side, count: usize, tag: &str) {
    let to = b.fp();
    if a.node.max_user_body(&to).is_none() {
        complete_exchange(a, b);
    }
    for n in 0..count {
        let body = format!("{tag} {n}").into_bytes();
        let out = a.node.send(&to, &body).expect("send");
        let mut got = Vec::new();
        for frame in carrier_frames(&out) {
            got.extend(delivered(&b.node.on_carrier(&frame)));
        }
        assert_eq!(got, vec![body], "{tag} message {n}");
    }
}

/// The table rows of a node: (peer, status).
pub fn rows(node: &N) -> Vec<(Fingerprint, cairn_store::SessionStatus)> {
    let rows = node.sessions().into_iter();
    rows.map(|row| (row.peer, row.status)).collect()
}

/// R7-C8 (draft §7.8.5 "Exchange gate"): the capability statements of a pair
/// that reached Paired, released by ticks at 0 and carried both ways by
/// carrier until nothing more moves, so that both may send user messages.
/// The outputs go to each side's log.
pub fn complete_exchange(a: &mut Side, b: &mut Side) {
    complete_exchange_at(a, b, 0);
}

/// [`complete_exchange`] with the ticks at `now_ms`, for a test whose
/// statements are owed again only after the resend interval.
pub fn complete_exchange_at(a: &mut Side, b: &mut Side, now_ms: u64) {
    let (seen_a, seen_b) = complete_exchange_nodes_at(&mut a.node, &mut b.node, now_ms);
    a.log.extend(seen_a);
    b.log.extend(seen_b);
}

/// [`complete_exchange`] on two nodes; returns every output of each, in order.
pub fn complete_exchange_nodes<M1: Medium, M2: Medium>(
    a: &mut Node<M1, SeqEntropy>,
    b: &mut Node<M2, SeqEntropy>,
) -> (Vec<Output>, Vec<Output>) {
    complete_exchange_nodes_at(a, b, 0)
}

/// [`complete_exchange_nodes`] with the ticks at `now_ms`.
pub fn complete_exchange_nodes_at<M1: Medium, M2: Medium>(
    a: &mut Node<M1, SeqEntropy>,
    b: &mut Node<M2, SeqEntropy>,
    now_ms: u64,
) -> (Vec<Output>, Vec<Output>) {
    let (mut seen_a, mut seen_b) = (Vec::new(), Vec::new());
    for _ in 0..4 {
        let mut moved = false;
        for a_ticks in [true, false] {
            let out = if a_ticks {
                a.tick(now_ms)
            } else {
                b.tick(now_ms)
            };
            let mut queue: Vec<(bool, Vec<u8>)> = carrier_frames(&out)
                .into_iter()
                .map(|f| (a_ticks, f))
                .collect();
            if a_ticks {
                seen_a.extend(out);
            } else {
                seen_b.extend(out);
            }
            moved |= !queue.is_empty();
            while !queue.is_empty() {
                let (to_b, frame) = queue.remove(0);
                let out = if to_b {
                    b.on_carrier(&frame)
                } else {
                    a.on_carrier(&frame)
                };
                queue.extend(carrier_frames(&out).into_iter().map(|f| (!to_b, f)));
                if to_b {
                    seen_b.extend(out);
                } else {
                    seen_a.extend(out);
                }
            }
        }
        if !moved {
            break;
        }
    }
    (seen_a, seen_b)
}
