//! INB-EDGE-2: a superseding promotion the store refuses without being poisoned.
//!
//! The `Once` medium and the pairing ceremony over it are copied from
//! `inb_discard_owed.rs` (that file is not edited). `Once` answers one key-slot
//! program with `NoErasedLocation` before the write. That does not poison
//! `supersede`, whose first medium call is that program.
//!
//! A replacing install is not covered here. Its `create` has already called
//! `erase_session_material` before the first key program, and `fail_create`
//! poisons every error from there. Refusing that program (measured: the new
//! row's hot key, record id `2*1+1`) leaves one listed row with no RAM
//! session, `kept` answers `NotHeld`, and a later install returns
//! `Store(Medium(NoErasedLocation))`. The reboot still releases the body
//! once. No seam is added to reach the non-poison shape.
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;

use cairn_core::cert::{device_fingerprint, CARD_LEN};
use cairn_core::controller::{ControllerMsg, Mode};
use cairn_core::node::{
    InboxConfig, InboxId, InstallStatus, KeptReport, Node, NodeConfig, Output, Status,
};
use cairn_core::{Fingerprint, FullSeed, Role};
use cairn_primitives::SecretBytes;
use cairn_sim::phone::Phone;
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, KEY_SLOT_LEN};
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

fn received_bodies(outputs: &[Output], peer: Fingerprint) -> Vec<Vec<u8>> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Received { peer: p, body, .. } if *p == peer => Some(body.clone()),
            _ => None,
        })
        .collect()
}

fn is_hello_to_r(to: Who, bytes: &[u8]) -> bool {
    to == Who::R && !is_flight(bytes, 30993, 0x11) && !is_flight3(bytes)
}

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
/// have succeeded. Copied from `inb_discard_owed.rs`.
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

    fn op_log(&self) -> &[MemOp] {
        self.inner.op_log()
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

fn ocomplete_exchange(a: &mut OSide, b: &mut OSide) {
    let (seen_a, seen_b) = complete_exchange_nodes(&mut a.node, &mut b.node);
    a.log.extend(seen_a);
    b.log.extend(seen_b);
}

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

fn peer_rows(node: &ON, peer: Fingerprint) -> Vec<cairn_core::node::SessionRow> {
    node.sessions()
        .into_iter()
        .filter(|row| row.peer == peer)
        .collect()
}

/// The refusal shows no discard and no release. `peer` still has
/// `rows_expected` rows and each is still served in RAM. `id` is still held.
/// A later install of an unrelated session returns, so the store was not
/// poisoned. The reboot releases `body` once.
fn assert_refusal_keeps_body(
    outputs: &[Output],
    mut side: OSide,
    peer: Fingerprint,
    held: (InboxId, &[u8]),
    rows_expected: usize,
    reboot_at: u128,
    what: &str,
) {
    let (id, body) = held;
    assert!(
        discarded_peers(outputs).is_empty(),
        "{what}: the refusal shows no InboxDiscarded, got {outputs:?}"
    );
    assert!(
        delivered(outputs).is_empty(),
        "{what}: the refusal shows no Deliver, got {outputs:?}"
    );
    assert!(
        received_bodies(outputs, peer).is_empty(),
        "{what}: the refusal does not release the body, got {outputs:?}"
    );
    let rows = peer_rows(&side.node, peer);
    assert_eq!(
        rows.len(),
        rows_expected,
        "{what}: the peer's rows remain, got {:?}",
        side.node.sessions()
    );
    assert!(
        rows.iter().all(|row| row.view.is_some()),
        "{what}: each of those sessions is still served in RAM, got {rows:?}"
    );
    assert_eq!(
        side.node.kept(id),
        KeptReport::Marked,
        "{what}: the unmarked body is still held"
    );
    let before = side.node.medium().op_log().len();
    side.node
        .install_session(filler_seed(side.fp()), InstallStatus::Paired)
        .unwrap_or_else(|error| {
            panic!("{what}: premise: the store is not poisoned; a later install returns, got {error:?}")
        });
    assert!(
        side.node.medium().op_log().len() > before,
        "{what}: premise: that install wrote"
    );
    let Once { inner, .. } = side.node.into_medium();
    let medium = Once {
        inner: inner.reboot(),
        skip: Rc::new(Cell::new(None)),
    };
    let (_node, boot) = ON::boot(medium, SeqEntropy { next: reboot_at }, inbox_on())
        .expect("reboot with the inbox on");
    assert_eq!(
        received_bodies(&boot, peer),
        vec![body.to_vec()],
        "{what}: the reboot releases the body once, got {boot:?}"
    );
    assert!(
        delivered(&boot).iter().all(|shown| shown != body),
        "{what}: the reboot does not also Deliver it, got {boot:?}"
    );
    assert!(
        discarded_peers(&boot).is_empty(),
        "{what}: the reboot does not discard it, got {boot:?}"
    );
}

/// D (inbox on) is R. A filler holds row 0, so the working row for P is row 1
/// and holds `body` unmarked. A replacing pairing with the new hello withheld
/// leaves Pending beside that row. Copied from `o6r2_1_state` up to the hello.
fn two_rows_holding(
    seeds: (u64, u64),
    start: u128,
    body: &[u8],
) -> (OSide, Vec<u8>, InboxId, Fingerprint) {
    let mut d = provisioned_once(seeds.0, start, inbox_on());
    let mut p = provisioned_once(seeds.1, start + 10_000, config());
    let (d_fp, p_fp) = (d.fp(), p.fp());
    let filler = filler_seed(d_fp).fp_r;
    d.node
        .install_session(filler_seed(d_fp), InstallStatus::Paired)
        .expect("filler at row 0");
    opair(&mut p, &mut d, &mut |_, _| true);
    d.node.delete_session(&filler).expect("delete the filler");
    ocomplete_exchange(&mut p, &mut d);
    let id = ohold_unmarked(&mut d, &mut p, body);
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
    assert_eq!(
        peer_rows(&d.node, p_fp)
            .iter()
            .map(|row| row.status)
            .collect::<Vec<_>>(),
        vec![SessionStatus::Pending, SessionStatus::Paired],
        "Pending beside the row that holds the body"
    );
    (d, hello.pop().expect("hello"), id, p_fp)
}

/// The hello's receipt commit is let through. The promotion's table commit
/// (`Store::supersede`) is the next key program and is refused with nothing
/// written.
#[test]
fn edge_refused_supersede_keeps_body() {
    let body = b"edge refused supersede";
    let (mut d, hello, id, p_fp) = two_rows_holding((221, 222), 3_100_000, body);
    d.skip.set(Some(1));
    let promoted = d.node.on_carrier(&hello[2..]);
    d.skip.set(None);
    assert!(
        statuses(&promoted).contains(&Status::StoreError),
        "premise: the promotion's table commit was refused, got {promoted:?}"
    );
    assert_refusal_keeps_body(
        &promoted,
        d,
        p_fp,
        (id, body),
        2,
        3_200_000,
        "a refused superseding promotion",
    );
}
