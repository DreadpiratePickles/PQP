//! R7-C11 O-6, the bound on the node's owed-discard list (review findings
//! O6L-3 and O6L-4, `stages/03_verify/output/o6l_review.md`).
//!
//! The list holds at most `MAX_SESSIONS` entries. No public call can fill it,
//! so tests 1 to 3 use `Node::hook_fill_owed_discards` (feature `test-hooks`),
//! which the unit adds: it records owed entries for one peer through the same
//! function the node uses, until the list has no room, and returns how many
//! the list then holds. Helpers are copied from `inb_discard_owed_list.rs`.
//! That file is not edited.
#![cfg(all(feature = "pairing", feature = "test-hooks"))]
#![forbid(unsafe_code)]

mod wiring_support;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use cairn_core::cert::{device_fingerprint, CARD_LEN};
use cairn_core::controller::{ControllerMsg, Mode};
use cairn_core::node::{
    InboxConfig, InboxId, InstallStatus, KeptReport, Node, NodeConfig, Output, Status,
};
use cairn_core::{CoreError, FailureId, Fingerprint, FullSeed, Role};
use cairn_primitives::SecretBytes;
use cairn_sim::phone::Phone;
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, KEY_SLOT_LEN, MAX_SESSIONS,
};
use wiring_support::*;

// ---------------------------------------------------------------------------
// Shared helpers, copied from inb_discard_owed_list.rs. That file is not edited.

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

    fn mutations(&self) -> u64 {
        self.inner.mutations()
    }

    fn op_log(&self) -> &[MemOp] {
        self.inner.op_log()
    }

    /// The same instrument `inb_discard_owed.rs` uses on a replacing install.
    fn fail_at(&mut self, nth: u64, torn: bool) {
        self.inner.fail_at(nth, torn);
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
fn oroute(
    from: Who,
    outputs: Vec<Output>,
    me: &mut OSide,
    queue: &mut std::collections::VecDeque<Ev>,
) {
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
    let mut queue = std::collections::VecDeque::new();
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

/// The O6-R2-1 state, and P's side, so a later pairing can run. Holder D
/// (inbox on) is R. A filler holds row 0, so D's working row A for P takes
/// row 1; P sends a body A holds (marked with `kept` when `mark`). The filler
/// is deleted, and a replacing pairing with D as R and I's hello lost leaves
/// B Pending at row 0 beside A Paired at row 1. The lost hello then reaches D
/// by carrier while the table commit of B's promotion is refused with nothing
/// written: B is Paired in RAM, Pending in the table, and A is untouched.
fn o6l_state(
    mark: bool,
    seeds: (u64, u64),
    start: u128,
) -> (Vec<Output>, OSide, OSide, Fingerprint) {
    let mut d = provisioned_once(seeds.0, start, inbox_on());
    let mut p = provisioned_once(seeds.1, start + 10_000, config());
    let (d_fp, p_fp) = (d.fp(), p.fp());
    let filler = filler_seed(d_fp).fp_r;
    d.node
        .install_session(filler_seed(d_fp), InstallStatus::Paired)
        .expect("filler at row 0");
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
    (promoted, d, p, p_fp)
}

/// Hot record id of session 0 (`record::hot_id`: `2s+1`). The owing row B
/// sits at row 0 in `o6l_state`.
fn owing_hot_record() -> [u8; 2] {
    1u16.to_be_bytes()
}

/// Slots whose latest write before `base_ops` is a key of `record`, as
/// `inb_discard_owed.rs` collects row 1's hot key before a poisoned replace.
fn slots_holding(log: &[MemOp], base_ops: usize, record: [u8; 2]) -> Vec<SlotAddr> {
    let mut held: Vec<SlotAddr> = Vec::new();
    for op in &log[..base_ops] {
        match op {
            MemOp::WriteKeySlot { addr, bytes, .. } => {
                held.retain(|a| a != addr);
                if bytes[0..2] == record {
                    held.push(*addr);
                }
            }
            MemOp::DestroyKeySlot { addr, .. } => held.retain(|a| a != addr),
            MemOp::EraseSector { sector, .. } => held.retain(|a| a.sector != *sector),
            _ => {}
        }
    }
    held
}

/// The mutation index of the first destruction of a key slot of `record`
/// after `base_ops` (as `old_hot_key_destroy` in `inb_discard_owed.rs`).
fn record_key_destroy(
    medium: &Once,
    base: u64,
    base_ops: usize,
    held: &[SlotAddr],
    record: [u8; 2],
) -> u64 {
    let mut addrs: BTreeSet<(u16, u16)> = held.iter().map(|a| (a.sector, a.index)).collect();
    for (offset, op) in medium.op_log()[base_ops..].iter().enumerate() {
        match op {
            MemOp::WriteKeySlot { addr, bytes, .. } if bytes[0..2] == record => {
                addrs.insert((addr.sector, addr.index));
            }
            MemOp::DestroyKeySlot { addr, .. } if addrs.contains(&(addr.sector, addr.index)) => {
                return base + u64::try_from(offset).expect("offset");
            }
            _ => {}
        }
    }
    panic!("premise: the call destroyed no key slot of the owing row's hot record");
}

/// `o6l_state`, then the empty send that promotes: B alone owes A's discard.
/// P's side is kept so a later pairing can name the owing node as initiator.
fn owing_pair(seeds: (u64, u64), start: u128) -> (OSide, OSide, Fingerprint) {
    let (_promoted, mut d, p, p_fp) = o6l_state(false, seeds, start);
    let sent = d.node.send(&p_fp, b"");
    assert_eq!(
        sent,
        Err(CoreError::BodyEmpty),
        "premise: the send fails with BodyEmpty"
    );
    assert_eq!(
        orows(&d.node),
        vec![(p_fp, SessionStatus::Paired)],
        "premise: B alone owes the discard and holds no unmarked body"
    );
    (d, p, p_fp)
}

/// O6L-3. A filled owed list holds exactly `MAX_SESSIONS` entries. A second
/// fill returns the same number, the next `tick` shows that many
/// `Status::InboxDiscarded` for the peer, and the `tick` after shows none.
#[test]
fn o6l3_full_list_holds_exactly_the_bound() {
    let mut d = provisioned_once(201, 2_000_000, inbox_on());
    let peer = [0xA1; 32];
    let filled = d.node.hook_fill_owed_discards(peer);
    assert_eq!(
        filled, MAX_SESSIONS,
        "the hook fills the list to the bound and returns how many it holds"
    );
    let again = d.node.hook_fill_owed_discards(peer);
    assert_eq!(again, filled, "a full list stays at the bound");
    let shown = d.node.tick(1_000);
    assert_eq!(
        discarded_peers(&shown),
        vec![Some(peer); MAX_SESSIONS],
        "one tick shows each filled entry once: {shown:?}"
    );
    let later = d.node.tick(2_000);
    assert!(
        discarded_peers(&later).is_empty(),
        "a second tick shows none of them: {later:?}"
    );
}

/// O6L-3. With the owed list full, the promotion that would remove the row
/// holding an unmarked body returns `Reject(P12)` before the store call.
/// The mutation count is unchanged, both rows stay listed, and that call
/// has no `InboxDiscarded` and no release.
#[test]
fn o6l3_promotion_refused_at_a_full_list_changes_nothing() {
    let (_promoted, mut d, _p, p_fp) = o6l_state(false, (211, 212), 2_100_000);
    let other = [0xA2; 32];
    let filled = d.node.hook_fill_owed_discards(other);
    assert_eq!(filled, MAX_SESSIONS, "premise: the list is full");
    let before = d.node.medium().mutations();
    let rows_before = orows(&d.node);
    assert_eq!(
        rows_before,
        vec![(p_fp, SessionStatus::Paired), (p_fp, SessionStatus::Paired),],
        "premise: both rows of the peer are listed"
    );
    let sent = d.node.send(&p_fp, b"");
    match sent {
        Err(CoreError::Reject(FailureId::P12)) => {}
        Ok(outputs) => panic!(
            "the promotion must be refused with Reject(P12) and show nothing, got discards {:?} releases {}",
            discarded_peers(&outputs),
            releases_for(&outputs, p_fp)
        ),
        Err(other) => panic!("expected Reject(P12) before the store call, got {other:?}"),
    }
    assert_eq!(
        d.node.medium().mutations(),
        before,
        "the refused promotion writes nothing"
    );
    assert_eq!(
        orows(&d.node),
        rows_before,
        "both rows of the peer are still listed"
    );
}

/// O6L-3. After one `tick` shows the filled list, the same promotion is not
/// wedged: the superseded row is gone, and the next `tick` shows exactly one
/// `InboxDiscarded` for the owing peer, once.
#[test]
fn o6l3_no_wedge_after_the_list_is_shown() {
    let (_promoted, mut d, _p, p_fp) = o6l_state(false, (221, 222), 2_200_000);
    let other = [0xA3; 32];
    assert_eq!(
        d.node.hook_fill_owed_discards(other),
        MAX_SESSIONS,
        "premise: the list is full"
    );
    let shown = d.node.tick(1_000);
    assert_eq!(
        discarded_peers(&shown),
        vec![Some(other); MAX_SESSIONS],
        "the tick shows the filled entries and makes room: {shown:?}"
    );
    let sent = d.node.send(&p_fp, b"");
    assert_eq!(
        sent,
        Err(CoreError::BodyEmpty),
        "the promotion committed; the empty body is this send's own error, got {sent:?}"
    );
    assert_eq!(
        orows(&d.node),
        vec![(p_fp, SessionStatus::Paired)],
        "the superseded row is gone"
    );
    let next = d.node.tick(2_000);
    assert_eq!(
        discarded_peers(&next),
        vec![Some(p_fp); 1],
        "the owed discard of the superseded row shows once: {next:?}"
    );
    let later = d.node.tick(3_000);
    assert!(
        discarded_peers(&later).is_empty(),
        "a further tick shows it again: {later:?}"
    );
}

/// O6L-4. Twin of `o6l_owing_row_removed_on_poisoned_store_still_shows`, with
/// a poisoned Replacing install of the owing peer and the owing node as the
/// initiator. The install's outputs hold no `InboxDiscarded`. The next `tick`
/// still shows the discard the earlier promotion owed, exactly once.
#[test]
fn o6l4_poisoned_replacing_install_still_shows() {
    let seeds = (241, 242);
    let start = 2_400_000;
    let record = owing_hot_record();
    let (mut probe_d, mut probe_p, p_fp, base, base_ops) = {
        let (d, p, p_fp) = owing_pair(seeds, start);
        let base = d.node.medium().mutations();
        let base_ops = d.node.medium().op_log().len();
        (d, p, p_fp, base, base_ops)
    };
    assert_eq!(
        u64::try_from(base_ops).expect("ops"),
        base,
        "premise: one op per mutation on this medium"
    );
    let held = slots_holding(probe_d.node.medium().op_log(), base_ops, record);
    assert!(
        !held.is_empty(),
        "premise: the owing row's hot key is on the ring"
    );
    probe_d.replace = true;
    probe_p.replace = true;
    let before = probe_d.log.len();
    opair(&mut probe_d, &mut probe_p, &mut |_, _| true);
    assert!(
        status_pairs(&probe_d.log[before..])
            .iter()
            .any(|(_, status)| *status == Status::Paired),
        "premise: the owing node, as initiator, saved a Paired replacing install, got {:?}",
        &probe_d.log[before..]
    );
    let at = record_key_destroy(probe_d.node.medium(), base, base_ops, &held, record);
    drop(probe_d);
    drop(probe_p);

    let (mut d, mut p, p_fp2) = owing_pair(seeds, start);
    assert_eq!(
        (p_fp2, d.node.medium().mutations()),
        (p_fp, base),
        "premise: the runs replay"
    );
    d.node.medium_mut().fail_at(at, false);
    d.replace = true;
    p.replace = true;
    let before = d.log.len();
    opair(&mut d, &mut p, &mut |_, _| true);
    let installed = &d.log[before..];
    assert!(
        status_pairs(installed)
            .iter()
            .any(|(_, status)| *status == Status::StoreError),
        "premise: the replacing install poisoned the store, got {installed:?}"
    );
    assert!(
        discarded_peers(installed).is_empty(),
        "a poisoned replacing install shows no InboxDiscarded, got {installed:?}"
    );
    let ticked = d.node.tick(1_000);
    assert_eq!(
        discarded_peers(&ticked),
        vec![Some(p_fp); 1],
        "the owed discard shows once on the tick after the poisoned replacing install: {ticked:?}"
    );
    let later = d.node.tick(2_000);
    assert!(
        discarded_peers(&later).is_empty(),
        "a further tick shows it again: {later:?}"
    );
}
