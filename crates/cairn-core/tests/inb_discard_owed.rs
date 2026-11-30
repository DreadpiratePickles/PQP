//! R7-C11 O-6, review round 2 (ruling of 2026-11-29,
//! `stages/00_design/output/decisions.md`; findings O6-R2-1 and O6-R2-2 in
//! `stages/03_verify/output/inb_o6_review_r2.md`).
//!
//! - O6-R2-1: a `send` whose promotion commit supersedes the peer's other
//!   row (with an unmarked body) and then fails for a reason of its own still
//!   owes the `InboxDiscarded`; the next call that outputs shows it once.
//! - O6-R2-2: a replacing install whose commit landed and whose destruction
//!   of the old row's keys then poisons the store leaves no removed row in
//!   RAM, so a boot RESYNC held for it is never sent.
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use std::cell::Cell;
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;

use cairn_core::cert::{device_fingerprint, CARD_LEN};
use cairn_core::controller::{ControllerMsg, Mode};
use cairn_core::node::{
    InboxConfig, InboxId, InstallStatus, KeptReport, Node, NodeConfig, Output, Status,
};
use cairn_core::{CoreError, Fingerprint, FullSeed, Role};
use cairn_primitives::SecretBytes;
use cairn_sim::phone::Phone;
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, KEY_SLOT_LEN};
use wiring_support::*;

// ---------------------------------------------------------------------------
// Shared helpers (copied from inb_discard_replacing.rs).

fn inbox_on() -> NodeConfig {
    let mut config = config();
    config.inbox = Some(InboxConfig::default());
    config
}

fn discarded_peers(outputs: &[Output]) -> Vec<Option<Fingerprint>> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Status {
                peer,
                status: Status::InboxDiscarded,
            } => Some(*peer),
            _ => None,
        })
        .collect()
}

fn releases_for(outputs: &[Output], peer: Fingerprint) -> usize {
    outputs
        .iter()
        .filter(|output| {
            matches!(
                output,
                Output::Received { peer: p, .. } | Output::Deliver { peer: p, .. } if *p == peer
            )
        })
        .count()
}

fn status_pairs(outputs: &[Output]) -> Vec<(Option<Fingerprint>, Status)> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Status { peer, status } => Some((*peer, *status)),
            _ => None,
        })
        .collect()
}

/// A pairing-link chunk for R that is neither flight 1 nor flight 3: I's
/// hello, a §12 fast link record (as `wiring_replace.rs`).
fn is_hello_to_r(to: Who, bytes: &[u8]) -> bool {
    to == Who::R && !is_flight(bytes, 30993, 0x11) && !is_flight3(bytes)
}

/// A seed for a session with a made-up peer, installed only to occupy row 0
/// (as `wiring_replace.rs`).
fn filler_seed(me: Fingerprint) -> FullSeed {
    FullSeed {
        role: Role::I,
        s0: SecretBytes::new([0x31; 32]),
        th: [0x11; 32],
        fp_i: me,
        fp_r: [0x77; 32],
        x0_public: [0x09; 32],
        x0_secret: None,
        b_init: SecretBytes::new([0x32; 32]),
    }
}

// ---------------------------------------------------------------------------
// O6-R2-1 fixture: the `Once` medium of m7_slice_review.rs, and the wiring of
// wiring_support/mod.rs copied over a node generic in its medium.

/// `MemMedium` that refuses one key-slot program: the one after `skip` more
/// have succeeded. A commit then fails with nothing written and the store
/// goes on (1.4a); later programs succeed (as `m7_slice_review.rs`).
struct Once {
    inner: MemMedium,
    skip: Rc<Cell<Option<u32>>>,
}

impl Once {
    fn refused(&self) -> bool {
        match self.skip.get() {
            None => false,
            Some(0) => {
                self.skip.set(None);
                true
            }
            Some(n) => {
                self.skip.set(Some(n - 1));
                false
            }
        }
    }
}

impl Medium for Once {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refused() {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner.write_key_slot(bytes, not_in)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in: Option<SlotAddr>,
        prefer_not: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refused() {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner
            .write_key_slot_avoiding(bytes, not_in, prefer_not)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.inner.destroy_key_slot(at)
    }
    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.inner.record_ids()
    }
    fn read_record(&self, id: u16, slot: RecordSlot) -> Result<Option<Vec<u8>>, MediumError> {
        self.inner.read_record(id, slot)
    }
    fn write_record(&mut self, id: u16, slot: RecordSlot, b: &[u8]) -> Result<(), MediumError> {
        self.inner.write_record(id, slot, b)
    }
    fn destroy_record(&mut self, id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(id, slot)
    }
}

type ON = Node<Once, SeqEntropy>;

/// A node over a `Once` medium and its phone (as `wiring_support::Side`).
struct OSide {
    node: ON,
    phone: Phone,
    log: Vec<Output>,
    sas: Option<u32>,
    replace: bool,
    skip: Rc<Cell<Option<u32>>>,
}

impl OSide {
    fn fp(&self) -> Fingerprint {
        self.node.fingerprint().expect("provisioned")
    }
}

fn once_medium() -> (Once, Rc<Cell<Option<u32>>>) {
    let skip = Rc::new(Cell::new(None));
    (
        Once {
            inner: medium(),
            skip: skip.clone(),
        },
        skip,
    )
}

/// Boot over a blank `Once` medium and provision from a phone seeded
/// `phone_seed` (as `wiring_support::provisioned`).
fn provisioned_once(phone_seed: u64, start: u128, config: NodeConfig) -> OSide {
    let (medium, skip) = once_medium();
    let mut node = ON::boot(medium, SeqEntropy { next: start }, config)
        .expect("boot")
        .0;
    let mut phone = Phone::from_seed(phone_seed);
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
    OSide {
        node,
        phone,
        log: report,
        sas: None,
        replace: false,
        skip,
    }
}

enum Ev {
    Link(Who, Vec<u8>),
    Ctl(Who, Vec<u8>),
}

fn oside<'a>(who: Who, i: &'a mut OSide, r: &'a mut OSide) -> &'a mut OSide {
    match who {
        Who::I => i,
        Who::R => r,
    }
}

/// As `wiring_support::route`.
fn oroute(from: Who, outputs: Vec<Output>, me: &mut OSide, queue: &mut VecDeque<Ev>) {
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

/// As `wiring_support::pair` in optical mode, over `Once` nodes. `hook` sees
/// every pairing-link chunk; return false to drop it.
fn opair(i: &mut OSide, r: &mut OSide, hook: &mut dyn FnMut(Who, &[u8]) -> bool) {
    i.node.set_pairing_role(Role::I);
    r.node.set_pairing_role(Role::R);
    i.sas = None;
    r.sas = None;
    let mut queue = VecDeque::new();
    let (start_r, _) = r.phone.pair_start(Mode::Optical.byte(), &OS);
    let (start_i, _) = i.phone.pair_start(Mode::Optical.byte(), &OS);
    queue.push_back(Ev::Ctl(Who::R, start_r));
    queue.push_back(Ev::Ctl(Who::I, start_i));
    while let Some(ev) = queue.pop_front() {
        match ev {
            Ev::Link(to, bytes) => {
                if hook(to, &bytes) {
                    let me = oside(to, i, r);
                    let out = me.node.on_pairing_link(&bytes);
                    oroute(to, out, me, &mut queue);
                }
            }
            Ev::Ctl(to, bytes) => {
                let me = oside(to, i, r);
                let out = me.node.on_controller(&bytes);
                oroute(to, out, me, &mut queue);
            }
        }
    }
}

fn orows(node: &ON) -> Vec<(Fingerprint, SessionStatus)> {
    node.sessions()
        .into_iter()
        .map(|row| (row.peer, row.status))
        .collect()
}

fn ocomplete_exchange(a: &mut OSide, b: &mut OSide) {
    let (seen_a, seen_b) = complete_exchange_nodes(&mut a.node, &mut b.node);
    a.log.extend(seen_a);
    b.log.extend(seen_b);
}

/// As `inb_discard_replacing.rs` `hold_unmarked`, over `Once` nodes.
fn ohold_unmarked(holder: &mut OSide, sender: &mut OSide, body: &[u8]) -> InboxId {
    let sender_fp = sender.fp();
    let sent = sender
        .node
        .send(&holder.fp(), body)
        .expect("the sender sends one message");
    let frames = carrier_frames(&sent);
    assert_eq!(frames.len(), 1, "one carrier frame");
    let got = holder.node.on_carrier(&frames[0]);
    let held: Vec<(Fingerprint, InboxId, Vec<u8>)> = got
        .iter()
        .filter_map(|output| match output {
            Output::Received {
                peer,
                id,
                body: held,
            } => Some((*peer, *id, held.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        held.len(),
        1,
        "the holder's carrier input yields one Received, got {got:?}"
    );
    assert_eq!(held[0].0, sender_fp, "Received names the sender");
    assert_eq!(held[0].2, body, "Received body is the message");
    assert!(
        delivered(&got).is_empty(),
        "an unmarked body is not Delivered"
    );
    held[0].1
}

fn oassert_reboot_releases_nothing(side: OSide, peer: Fingerprint, start: u128) {
    let Once { inner, skip } = side.node.into_medium();
    let medium = Once {
        inner: inner.reboot(),
        skip,
    };
    let (_node, boot) =
        ON::boot(medium, SeqEntropy { next: start }, inbox_on()).expect("reboot with the inbox on");
    assert_eq!(
        releases_for(&boot, peer),
        0,
        "a reboot releases nothing for the replaced peer, got {boot:?}"
    );
}

/// The O6-R2-1 state, through the public API. Holder D (inbox on) is R. A
/// filler holds row 0, so D's working row A for P takes row 1; P sends a
/// body A holds (marked with `kept` when `mark`). The filler is deleted, and
/// a replacing pairing with D as R and I's hello lost leaves B Pending at
/// row 0 beside A Paired at row 1 (the rows of `o6r1_run`). The lost hello
/// then reaches D by carrier while the table commit of B's promotion is
/// refused with nothing written (the store goes on): B is Paired in RAM,
/// Pending in the table, and A is untouched. Returns that `on_carrier`'s
/// outputs, D and P's fingerprint.
fn o6r2_1_state(mark: bool, seeds: (u64, u64), start: u128) -> (Vec<Output>, OSide, Fingerprint) {
    let mut d = provisioned_once(seeds.0, start, inbox_on());
    let mut p = provisioned_once(seeds.1, start + 10_000, config());
    let (d_fp, p_fp) = (d.fp(), p.fp());
    let filler = filler_seed(d_fp).fp_r;
    d.node
        .install_session(filler_seed(d_fp), InstallStatus::Paired)
        .expect("filler at row 0");
    // P is I, D is R: A takes row 1.
    opair(&mut p, &mut d, &mut |_, _| true);
    d.node.delete_session(&filler).expect("delete the filler");
    assert_eq!(
        orows(&d.node),
        vec![(p_fp, SessionStatus::Paired)],
        "A alone"
    );
    ocomplete_exchange(&mut p, &mut d);
    let id = ohold_unmarked(&mut d, &mut p, b"unmarked body in row A");
    if mark {
        assert_eq!(d.node.kept(id), KeptReport::Marked, "kept marks the body");
    }
    // P is I, D is R, "accept and replace", hello lost: B Pending at row 0
    // beside A at row 1.
    p.replace = true;
    d.replace = true;
    let mut hello = Vec::new();
    opair(&mut p, &mut d, &mut |to, bytes| {
        if is_hello_to_r(to, bytes) {
            hello.push(bytes.to_vec());
            return false;
        }
        true
    });
    assert_eq!(hello.len(), 1, "the new I's hello withheld");
    let two_rows = vec![
        (p_fp, SessionStatus::Pending),
        (p_fp, SessionStatus::Paired),
    ];
    assert_eq!(
        orows(&d.node),
        two_rows,
        "D holds Pending B at row 0 and Paired A at row 1"
    );
    // The receipt commit of the hello succeeds; the table commit of the
    // promotion that follows it is refused with nothing written.
    d.skip.set(Some(1));
    let promoted = d.node.on_carrier(&hello[0][2..]);
    d.skip.set(None);
    assert!(
        status_pairs(&promoted).contains(&(Some(p_fp), Status::StoreError)),
        "premise: the promotion's table commit was refused, got {promoted:?}"
    );
    assert!(
        results(&promoted).is_empty(),
        "premise: no RESULT before the table commit, got {promoted:?}"
    );
    assert_eq!(
        orows(&d.node),
        vec![(p_fp, SessionStatus::Paired), (p_fp, SessionStatus::Paired)],
        "premise: B is Paired in RAM (the table still says Pending) and A is untouched"
    );
    (promoted, d, p_fp)
}

/// After the failing send: the table holds P once (the send's promotion
/// commit superseded A), and over every output since the hello's
/// `on_carrier` up to and including the next `tick`, P's `InboxDiscarded`
/// shows `expected` times.
fn assert_owed_after_failed_send(
    promoted: Vec<Output>,
    mut d: OSide,
    p_fp: Fingerprint,
    sent: Result<Vec<Output>, CoreError>,
    expected: usize,
    reboot_at: u128,
) {
    assert!(
        sent.is_err(),
        "premise: the send fails after its promotion commit, got {sent:?}"
    );
    assert_eq!(
        orows(&d.node),
        vec![(p_fp, SessionStatus::Paired)],
        "premise: the send's promotion commit superseded A"
    );
    let ticked = d.node.tick(1_000);
    let mut since = promoted;
    since.extend(ticked.iter().cloned());
    assert_eq!(
        discarded_peers(&since),
        vec![Some(p_fp); expected],
        "InboxDiscarded for P across the hello, the failed send and the next tick \
         (expected {expected}), got hello+tick outputs {since:?}"
    );
    assert_eq!(
        orows(&d.node),
        vec![(p_fp, SessionStatus::Paired)],
        "the table holds P once"
    );
    oassert_reboot_releases_nothing(d, p_fp, reboot_at);
}

/// O6-R2-1: `send(&P, b"")` promotes B, whose supersede commit removes A
/// and its unmarked body, then fails with `BodyEmpty`. The discard is owed:
/// the next `tick` shows it, exactly once.
#[test]
fn o6r2_1_send_error_keeps_discard_owed() {
    let (promoted, mut d, p_fp) = o6r2_1_state(false, (111, 112), 700_000);
    let sent = d.node.send(&p_fp, b"");
    assert_eq!(
        sent,
        Err(CoreError::BodyEmpty),
        "premise: the send fails with BodyEmpty"
    );
    assert_owed_after_failed_send(promoted, d, p_fp, sent, 1, 740_000);
}

/// O6-R2-1, a second refusal of the send itself: a body longer than the
/// profile carries. The same discard is owed and shown once.
#[test]
fn o6r2_1_refused_long_send_keeps_discard_owed() {
    let (promoted, mut d, p_fp) = o6r2_1_state(false, (113, 114), 760_000);
    let body = vec![0x42u8; 4096];
    let sent = d.node.send(&p_fp, &body);
    assert!(
        matches!(sent, Err(e) if e != CoreError::BodyEmpty),
        "premise: the long send fails on a path other than BodyEmpty, got {sent:?}"
    );
    assert_owed_after_failed_send(promoted, d, p_fp, sent, 1, 800_000);
}

/// O6-R2-1 twin: A's body is marked with `kept`; the same failing send owes
/// nothing and nothing shows. (Passes before the fix; guards against a fix
/// that shows a discard for a marked body.)
#[test]
fn o6r2_1_marked_body_owes_nothing() {
    let (promoted, mut d, p_fp) = o6r2_1_state(true, (115, 116), 820_000);
    let sent = d.node.send(&p_fp, b"");
    assert_eq!(
        sent,
        Err(CoreError::BodyEmpty),
        "premise: the send fails with BodyEmpty"
    );
    assert_owed_after_failed_send(promoted, d, p_fp, sent, 0, 860_000);
}

// ---------------------------------------------------------------------------
// O6-R2-2: a replacing install poisoned after its commit landed.

/// D (I) paired with Q (row 0) and P (row 1), one message sent to each, then
/// a reboot: the boot releases Q's boot RESYNC and holds P's (Q-3). Then a
/// replacing pairing with D as I and P as R. When `fault` is set, D's medium
/// fails from that mutation on. Returns D, P's fingerprint, and D's
/// mutation count and op-log length before the replacing pairing.
fn o6r2_2_run(fault: Option<u64>, start: u128) -> (Side, Fingerprint, u64, usize) {
    let mut d = provisioned(121, start);
    let mut q = provisioned(122, start + 10_000);
    let mut p = provisioned(123, start + 20_000);
    let (q_fp, p_fp) = (q.fp(), p.fp());
    pair(&mut d, &mut q, Mode::Optical, &mut pass);
    pair(&mut d, &mut p, Mode::Optical, &mut pass);
    assert_eq!(
        rows(&d.node),
        vec![(q_fp, SessionStatus::Paired), (p_fp, SessionStatus::Paired)],
        "Q at row 0, P at row 1"
    );
    complete_exchange(&mut d, &mut q);
    complete_exchange(&mut d, &mut p);
    for peer in [&mut q, &mut p] {
        let sent = d.node.send(&peer.fp(), b"before the reboot").expect("send");
        for frame in carrier_frames(&sent) {
            peer.node.on_carrier(&frame);
        }
    }
    let Side { node, phone, .. } = d;
    let (node, boot) = N::boot(
        node.into_medium().reboot(),
        SeqEntropy {
            next: start + 50_000,
        },
        config(),
    )
    .expect("reboot");
    let released: Vec<Fingerprint> = boot
        .iter()
        .filter_map(|output| match output {
            Output::Carrier { peer, .. } => Some(*peer),
            _ => None,
        })
        .collect();
    assert_eq!(
        released,
        vec![q_fp],
        "premise: the boot releases Q's boot RESYNC and holds P's"
    );
    let mut d = Side {
        node,
        phone,
        log: Vec::new(),
        sas: None,
        replace: true,
    };
    p.replace = true;
    let base = d.node.medium().mutations();
    let base_ops = d.node.medium().op_log().len();
    if let Some(at) = fault {
        d.node.medium_mut().fail_at(at, false);
    }
    pair(&mut d, &mut p, Mode::Optical, &mut pass);
    (d, p_fp, base, base_ops)
}

/// The mutation index of the first destruction of a key slot of P's old hot
/// record (row 1, record id 3) after `base_ops`: the store's post-commit
/// `destroy_record_keys` of the replaced row.
fn old_hot_key_destroy(medium: &MemMedium, base: u64, base_ops: usize, held: &[SlotAddr]) -> u64 {
    let mut addrs: BTreeSet<(u16, u16)> = held.iter().map(|a| (a.sector, a.index)).collect();
    for (offset, op) in medium.op_log()[base_ops..].iter().enumerate() {
        match op {
            MemOp::WriteKeySlot { addr, bytes, .. } if bytes[0..2] == 3u16.to_be_bytes() => {
                addrs.insert((addr.sector, addr.index));
            }
            MemOp::DestroyKeySlot { addr, .. } if addrs.contains(&(addr.sector, addr.index)) => {
                return base + u64::try_from(offset).expect("offset");
            }
            _ => {}
        }
    }
    panic!("premise: the replacing pairing destroyed no key slot of the old hot record");
}

/// O6-R2-2: the replacing install's global commit lands, the destruction of
/// the old row's hot key then fails and poisons the store, and `install`
/// returns Err. The removed row must be gone from RAM with its held boot
/// RESYNC: no later `tick` sends a frame for it.
#[test]
fn o6r2_2_poisoned_replacing_clears_removed_rows() {
    let start = 900_000;
    // Probe run, no fault: find the mutation that destroys row 1's hot key.
    let (probe, p_fp, base, base_ops) = o6r2_2_run(None, start);
    assert_eq!(
        u64::try_from(base_ops).expect("ops"),
        base,
        "premise: one op per mutation on this medium"
    );
    // Slots of record 3 live before the pairing are read from the log up to
    // `base_ops`: the last write to each address that is not destroyed since.
    let mut held: Vec<SlotAddr> = Vec::new();
    for op in &probe.node.medium().op_log()[..base_ops] {
        match op {
            MemOp::WriteKeySlot { addr, bytes, .. } => {
                held.retain(|a| a != addr);
                if bytes[0..2] == 3u16.to_be_bytes() {
                    held.push(*addr);
                }
            }
            MemOp::DestroyKeySlot { addr, .. } => held.retain(|a| a != addr),
            MemOp::EraseSector { sector, .. } => held.retain(|a| a.sector != *sector),
            _ => {}
        }
    }
    assert!(!held.is_empty(), "premise: row 1's hot key is on the ring");
    let at = old_hot_key_destroy(probe.node.medium(), base, base_ops, &held);
    drop(probe);
    // The same run, with the medium failing from that destruction on.
    let (mut d, p_fp2, base2, _) = o6r2_2_run(Some(at), start);
    assert_eq!((p_fp2, base2), (p_fp, base), "premise: the runs replay");
    assert!(
        d.statuses().contains(&Status::StoreError),
        "premise: the replacing install returned Err, got {:?}",
        d.log
    );
    assert!(
        discarded_peers(&d.log).is_empty(),
        "a poisoned install shows no InboxDiscarded, got {:?}",
        d.log
    );
    let listed: Vec<_> = d
        .node
        .sessions()
        .into_iter()
        .filter(|row| row.peer == p_fp)
        .collect();
    assert_eq!(listed.len(), 1, "premise: the commit landed, P listed once");
    assert!(
        listed[0].view.is_none(),
        "premise: the listed row of P is the new one, not served after the poison"
    );
    let ticked = d.node.tick(10_000_000);
    let sent_for_p: Vec<&Output> = ticked
        .iter()
        .filter(|output| matches!(output, Output::Carrier { peer, .. } if *peer == p_fp))
        .collect();
    assert!(
        sent_for_p.is_empty(),
        "tick sent a frame for P's removed row after the poisoned replacing install: {sent_for_p:?}"
    );
}
