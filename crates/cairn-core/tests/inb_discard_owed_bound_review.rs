//! R7-C11 O-6, the bound on the node's owed-discard list: edge cases and
//! invariants added by the review of unit O6L-3.
//!
//! Helpers are copied from `inb_discard_owed_bound.rs`. That file is not
//! edited.
#![cfg(all(feature = "pairing", feature = "test-hooks"))]
#![forbid(unsafe_code)]

mod wiring_support;

use std::cell::Cell;
use std::rc::Rc;

use cairn_core::cert::{device_fingerprint, CARD_LEN};
use cairn_core::controller::{ControllerMsg, Mode};
use cairn_core::node::{
    InboxConfig, InboxId, InstallStatus, KeptReport, Node, NodeConfig, Output, Status,
};
use cairn_core::{CoreError, FailureId, Fingerprint, FullSeed, Role};
use cairn_primitives::SecretBytes;
use cairn_sim::phone::Phone;
use cairn_store::mem::MemMedium;
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, KEY_SLOT_LEN, MAX_SESSIONS,
};
use wiring_support::*;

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
fn withheld_hello(
    mark: bool,
    seeds: (u64, u64),
    start: u128,
) -> (OSide, OSide, Fingerprint, Vec<u8>) {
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
    (d, p, p_fp, hello.remove(0))
}

fn o6l_state(
    mark: bool,
    seeds: (u64, u64),
    start: u128,
) -> (Vec<Output>, OSide, OSide, Fingerprint) {
    let (mut d, p, p_fp, hello) = withheld_hello(mark, seeds, start);
    d.skip.set(Some(1));
    let promoted = d.node.on_carrier(&hello[2..]);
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

/// A full list refuses only a promotion that would remove an unmarked body.
/// One whose other row holds a marked body goes ahead and owes nothing.
#[test]
fn o6l3_full_list_does_not_refuse_a_promotion_that_discards_nothing() {
    let (_promoted, mut d, _p, p_fp) = o6l_state(true, (251, 252), 2_500_000);
    let other = [0xB1; 32];
    assert_eq!(
        d.node.hook_fill_owed_discards(other),
        MAX_SESSIONS,
        "premise: the list is full"
    );
    let sent = d.node.send(&p_fp, b"");
    assert_eq!(
        sent,
        Err(CoreError::BodyEmpty),
        "nothing would be discarded, so the full list must not refuse"
    );
    assert_eq!(orows(&d.node), vec![(p_fp, SessionStatus::Paired)]);
    let shown = d.node.tick(1_000);
    assert_eq!(
        discarded_peers(&shown),
        vec![Some(other); MAX_SESSIONS],
        "only the filled entries show: {shown:?}"
    );
    let later = d.node.tick(2_000);
    assert!(discarded_peers(&later).is_empty(), "{later:?}");
}

/// The refusal repeats, changes nothing, and loses nothing: the held body is
/// still owed exactly once when the promotion later goes ahead.
#[test]
fn o6l3_refusal_repeats_and_the_body_is_still_owed_once() {
    let (_promoted, mut d, _p, p_fp) = o6l_state(false, (261, 262), 2_600_000);
    let other = [0xB2; 32];
    assert_eq!(d.node.hook_fill_owed_discards(other), MAX_SESSIONS);
    let before = d.node.medium().mutations();
    let rows_before = orows(&d.node);
    for call in 1..=2 {
        let sent = d.node.send(&p_fp, b"payload");
        assert_eq!(sent, Err(CoreError::Reject(FailureId::P12)), "call {call}");
        assert_eq!(d.node.medium().mutations(), before, "call {call} writes");
        assert_eq!(orows(&d.node), rows_before, "call {call} changes rows");
    }
    // The first tick still finds the list full when it reaches the row, then
    // shows the whole list.
    let shown = d.node.tick(1_000);
    assert_eq!(
        discarded_peers(&shown),
        vec![Some(other); MAX_SESSIONS],
        "{shown:?}"
    );
    assert_eq!(orows(&d.node), rows_before, "no promotion at a full list");
    let sent = d.node.send(&p_fp, b"");
    assert_eq!(sent, Err(CoreError::BodyEmpty));
    let next = d.node.tick(2_000);
    assert_eq!(discarded_peers(&next), vec![Some(p_fp)], "{next:?}");
    let later = d.node.tick(3_000);
    assert!(discarded_peers(&later).is_empty(), "{later:?}");
}

/// `tick` alone retries a promotion the full list refused: no wedge without a
/// send, and the discard it then makes shows once.
#[test]
fn o6l3_tick_alone_promotes_after_the_list_is_shown() {
    let (_promoted, mut d, _p, p_fp) = o6l_state(false, (271, 272), 2_700_000);
    let other = [0xB3; 32];
    assert_eq!(d.node.hook_fill_owed_discards(other), MAX_SESSIONS);
    let rows_before = orows(&d.node);
    let first = d.node.tick(1_000);
    assert_eq!(
        discarded_peers(&first),
        vec![Some(other); MAX_SESSIONS],
        "{first:?}"
    );
    assert_eq!(orows(&d.node), rows_before);
    let second = d.node.tick(2_000);
    assert_eq!(orows(&d.node), vec![(p_fp, SessionStatus::Paired)]);
    assert_eq!(discarded_peers(&second), vec![Some(p_fp)], "{second:?}");
    let third = d.node.tick(3_000);
    assert!(discarded_peers(&third).is_empty(), "{third:?}");
}

/// The carrier path at a full list: the lost hello's promotion is refused,
/// shown as a store error, nothing is sent or discarded, and the next two
/// ticks show the list and then promote.
#[test]
fn o6l3_carrier_promotion_refused_at_a_full_list_loses_nothing() {
    let (mut d, _p, p_fp, hello) = withheld_hello(false, (281, 282), 2_800_000);
    let other = [0xB4; 32];
    assert_eq!(d.node.hook_fill_owed_discards(other), MAX_SESSIONS);
    let got = d.node.on_carrier(&hello[2..]);
    assert!(
        status_pairs(&got).contains(&(Some(p_fp), Status::StoreError)),
        "{got:?}"
    );
    assert!(discarded_peers(&got).is_empty(), "{got:?}");
    assert!(carrier_frames(&got).is_empty(), "no reply: {got:?}");
    assert!(results(&got).is_empty(), "no RESULT: {got:?}");
    let two = vec![(p_fp, SessionStatus::Paired), (p_fp, SessionStatus::Paired)];
    assert_eq!(orows(&d.node), two, "both rows stay");
    let first = d.node.tick(1_000);
    assert_eq!(
        discarded_peers(&first),
        vec![Some(other); MAX_SESSIONS],
        "{first:?}"
    );
    let second = d.node.tick(2_000);
    assert_eq!(orows(&d.node), vec![(p_fp, SessionStatus::Paired)]);
    assert_eq!(discarded_peers(&second), vec![Some(p_fp)], "{second:?}");
}

/// A full list of two peers, shown for one of them: only that peer's entries
/// go, the other's stays, the room that opens is exactly the number shown, and
/// the rest keep the order they were owed in.
#[test]
fn o6l3_showing_one_peer_frees_exactly_its_entries() {
    let (mut d, _p, p_fp) = owing_pair((291, 292), 2_900_000);
    let filler = filler_seed(d.fp());
    let x = filler.fp_r;
    assert_ne!(x, p_fp, "premise");
    // One real entry (p) is already owed; the hook adds the rest for x.
    assert_eq!(d.node.hook_fill_owed_discards(x), MAX_SESSIONS);
    let shown = d
        .node
        .install_session(filler, InstallStatus::Paired)
        .expect("install for x");
    assert_eq!(
        discarded_peers(&shown),
        vec![Some(x); MAX_SESSIONS - 1],
        "only x's entries: {shown:?}"
    );
    let y = [0xB5; 32];
    assert_eq!(d.node.hook_fill_owed_discards(y), MAX_SESSIONS);
    let ticked = d.node.tick(1_000);
    let mut want = vec![Some(p_fp)];
    want.extend(vec![Some(y); MAX_SESSIONS - 1]);
    assert_eq!(discarded_peers(&ticked), want, "{ticked:?}");
    let later = d.node.tick(2_000);
    assert!(discarded_peers(&later).is_empty(), "{later:?}");
}
