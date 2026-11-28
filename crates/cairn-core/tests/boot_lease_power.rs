//! Two consecutive boots with no message between them, and power lost at
//! every mutation across both (ruling G3, revision7_rulings.md; invariant I3:
//! "no `resync_entry` seals two plaintexts, across power loss too").
//!
//! A boot seals a RESYNC for block `send_lease` and must leave the stored
//! lease past that block. Between the two boots the node accepts the peer's
//! frames, so the acknowledgement fields of its next RESYNC differ: a boot
//! that resealed the same resync entry would encrypt two plaintexts under one
//! key and nonce. The test watches both kinds of entry, on both sides:
//!
//! - every frame released, by tag: one tag, one frame (a byte-identical
//!   retransmission is the same frame). This covers the resync entries, which
//!   emit no audit event;
//! - message entries through the audit's `Sealed` events, emitted for every
//!   message frame sealed whether or not its commit then succeeds: one entry
//!   digest, one frame digest.
#![forbid(unsafe_code)]

mod node_support;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use cairn_core::node::{InstallStatus, Node, Output, Status};
use cairn_core::{Audit, AuditEvent, CoreError, Fingerprint, Role};
use cairn_store::mem::MemMedium;
use cairn_store::{Medium, MediumError, RecordSlot, SlotAddr, KEY_SLOT_LEN};
use node_support::{config, delivered, fp, frames, seed, statuses, SeqEntropy};

/// Frame type of a RESYNC (§7.1).
const RESYNC: u8 = 0x05;

fn tag(frame: &[u8]) -> [u8; 4] {
    frame[1..5].try_into().unwrap()
}

/// Message entries sealed by one side, across all its boots.
#[derive(Default)]
struct Seals(HashMap<[u8; 32], [u8; 32]>);

struct SealAudit(Rc<RefCell<Seals>>, String);

impl Audit for SealAudit {
    fn event(&mut self, event: AuditEvent) {
        if let AuditEvent::Sealed {
            entry_digest,
            frame_digest,
            ..
        } = event
        {
            let mut seals = self.0.borrow_mut();
            if let Some(old) = seals.0.insert(entry_digest, frame_digest) {
                assert_eq!(
                    old, frame_digest,
                    "{}: one message entry sealed two plaintexts",
                    self.1
                );
            }
        }
    }

    fn wants_digests(&self) -> bool {
        true
    }
}

/// The medium of one side, kept outside the node so that a power loss
/// inside `Node::boot` (which then returns the error and drops its handle)
/// leaves the bytes to boot from again.
#[derive(Clone)]
struct Shared(Rc<RefCell<Option<MemMedium>>>);

impl Shared {
    fn new(medium: MemMedium) -> Self {
        Self(Rc::new(RefCell::new(Some(medium))))
    }

    fn with<T>(&self, f: impl FnOnce(&mut MemMedium) -> T) -> T {
        f(self.0.borrow_mut().as_mut().unwrap())
    }

    fn mutations(&self) -> u64 {
        self.with(|medium| medium.mutations())
    }

    /// Power is restored: the fault is cleared and the bytes are kept.
    fn reboot(&self) {
        let medium = self.0.borrow_mut().take().unwrap();
        *self.0.borrow_mut() = Some(medium.reboot());
    }
}

impl Medium for Shared {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.with(|medium| medium.key_slots())
    }

    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.with(|medium| medium.write_key_slot(bytes, not_in_sector_of))
    }

    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.with(|medium| {
            medium.write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
        })
    }

    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.with(|medium| medium.destroy_key_slot(at))
    }

    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.with(|medium| medium.record_ids())
    }

    fn read_record(
        &self,
        record_id: u16,
        slot: RecordSlot,
    ) -> Result<Option<Vec<u8>>, MediumError> {
        self.with(|medium| medium.read_record(record_id, slot))
    }

    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        self.with(|medium| medium.write_record(record_id, slot, bytes))
    }

    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.with(|medium| medium.destroy_record(record_id, slot))
    }
}

type SN = Node<Shared, SeqEntropy>;

fn boot_on(medium: &Shared, start: u128) -> Result<(SN, Vec<Output>), CoreError> {
    SN::boot(medium.clone(), SeqEntropy { next: start }, config())
}

/// One side: its node, its medium, every frame it released by tag, its
/// message seals.
struct Side {
    node: Option<SN>,
    medium: Shared,
    released: HashMap<[u8; 4], Vec<u8>>,
    seals: Rc<RefCell<Seals>>,
    name: &'static str,
}

impl Side {
    fn new(start: u128, name: &'static str, context: &str) -> Self {
        let medium = Shared::new(node_support::medium());
        let (node, _) = boot_on(&medium, start).unwrap();
        let mut side = Self {
            node: Some(node),
            medium,
            released: HashMap::new(),
            seals: Rc::new(RefCell::new(Seals::default())),
            name,
        };
        side.watch(context);
        side
    }

    fn watch(&mut self, context: &str) {
        let audit = SealAudit(self.seals.clone(), format!("{context} {}", self.name));
        self.node().set_audit(Box::new(audit));
    }

    fn node(&mut self) -> &mut SN {
        self.node.as_mut().unwrap()
    }

    fn release(&mut self, outputs: &[Output], context: &str) -> Vec<Vec<u8>> {
        let out = frames(outputs);
        for frame in &out {
            if let Some(old) = self.released.insert(tag(frame), frame.clone()) {
                assert_eq!(
                    &old, frame,
                    "{context} {}: one entry, two frames (type {:#04x})",
                    self.name, frame[0]
                );
            }
        }
        out
    }

    /// Power loss: RAM is gone, the medium is powered again (fault cleared)
    /// and booted. `arm` is a fault counted from the first mutation of this
    /// boot. A boot the fault stops is a power loss too: power returns and
    /// the node boots again.
    fn boot(&mut self, start: u128, arm: Option<(u64, bool)>, context: &str) -> Vec<Vec<u8>> {
        drop(self.node.take());
        self.medium.reboot();
        if let Some((k, torn)) = arm {
            let at = self.medium.mutations() + k;
            self.medium.with(|medium| medium.fail_at(at, torn));
        }
        let (node, out) = match boot_on(&self.medium, start) {
            Ok(booted) => booted,
            Err(_) => {
                self.medium.reboot();
                boot_on(&self.medium, start + 1).expect("boot after the power loss")
            }
        };
        self.node = Some(node);
        self.watch(context);
        self.release(&out, context)
    }
}

/// I (`fp(1)`) and R (`fp(2)`) paired, I's hello delivered.
fn pair_sides(context: &str) -> [Side; 2] {
    let mut i = Side::new(1, "I", context);
    let mut r = Side::new(1_000, "R", context);
    let hello = i
        .node()
        .install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    let hello = i.release(&hello, context);
    r.node()
        .install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
        .unwrap();
    let (_, failed) = deliver(&mut r, &hello);
    assert!(!failed, "{context}: hello");
    // R7-C8: the capability exchange before the first user message (I's
    // statement, R's answer, I's answer), each frame watched like any other.
    let mut sides = [i, r];
    for from in [0, 1, 0] {
        let out = sides[from].node().tick(0);
        let out = sides[from].release(&out, context);
        assert_eq!(out.len(), 1, "{context}: one statement");
        let (_, failed) = deliver(&mut sides[1 - from], &out);
        assert!(!failed, "{context}: statement");
    }
    sides
}

/// Frames to `to`: the bodies it delivered, and whether its store failed.
fn deliver(to: &mut Side, frames: &[Vec<u8>]) -> (Vec<(Fingerprint, Vec<u8>)>, bool) {
    let mut got = Vec::new();
    for frame in frames {
        got.extend(to.node().on_carrier(frame));
    }
    let failed = statuses(&got)
        .iter()
        .any(|(_, status)| *status == Status::StoreError);
    (delivered(&got), failed)
}

/// What one run observed.
struct Run {
    /// The subject's mutations from the first mutation of boot 1 to the end
    /// of boot 2.
    span: u64,
    /// The RESYNCs the subject released at boot 1 and at boot 2.
    boot_resyncs: [Vec<Vec<u8>>; 2],
}

/// How the peer's frames reach the next block of the peer's chain between the
/// two boots, so that the subject's acknowledgement fields change.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Peer {
    /// The peer power-cycles (its chain resumes at the next block) and sends
    /// 20 frames: no classical step, the subject's sending chain stays.
    Reboots,
    /// The peer sends 34 frames. Peer I then proposes epoch 1 (cadence (a),
    /// §9.1), and R's sending chain is replaced by one that sealed nothing.
    Sends34,
}

/// `subject` (0 = I, 1 = R) talks, boots, accepts the peer's frames across a
/// block boundary of the peer's chain, boots again without sending anything,
/// then both talk. With `fail = Some((k, torn))` the subject's
/// medium fails at the k-th mutation counted from the start of boot 1, and
/// the subject is power-cycled once more after the step in which it fired.
fn run(subject: usize, peer_way: Peer, fail: Option<(u64, bool)>) -> Run {
    let context = format!("subject {subject} {peer_way:?} fail {fail:?}");
    let mut sides = pair_sides(&context);
    let ids = [fp(1), fp(2)];
    let mut bodies: Vec<(Fingerprint, Vec<u8>)> = Vec::new();
    let mut boots = 7_000u128;

    // `true` when the sender refused or the receiver's store failed.
    let say = |sides: &mut [Side; 2], from: usize, body: Vec<u8>, bodies: &mut Vec<_>| -> bool {
        let to = 1 - from;
        let Ok(out) = sides[from].node().send(&ids[to], &body) else {
            return true;
        };
        let out = sides[from].release(&out, &context);
        let (got, failed) = deliver(&mut sides[to], &out);
        bodies.extend(got);
        failed
    };

    // Warm-up: both sides in use, no fault yet.
    for n in 0..6u8 {
        let failed = say(&mut sides, usize::from(n % 2), vec![b'w', n], &mut bodies);
        assert!(!failed, "{context}: warm-up");
    }

    let peer = 1 - subject;
    let base = sides[subject].medium.mutations();
    let mut boot_resyncs: [Vec<Vec<u8>>; 2] = [Vec::new(), Vec::new()];
    let fired = Cell::new(false);
    // The fault has fired once the medium has counted past it; the subject
    // is then power-cycled (no fault) and the script goes on.
    let check = |sides: &mut [Side; 2], bodies: &mut Vec<_>, boots: &mut u128| {
        let Some((k, _)) = fail else { return };
        if fired.get() || sides[subject].medium.mutations() <= base + k {
            return;
        }
        fired.set(true);
        *boots += 1;
        let out = sides[subject].boot(*boots, None, &context);
        let (got, failed) = deliver(&mut sides[peer], &out);
        bodies.extend(got);
        assert!(!failed, "{context}: the peer's medium never fails");
    };
    let resyncs = |out: &[Vec<u8>]| -> Vec<Vec<u8>> {
        out.iter().filter(|f| f[0] == RESYNC).cloned().collect()
    };

    // Boot 1. The fault is armed on this boot's medium, at base + k.
    boots += 1;
    let out = sides[subject].boot(boots, fail, &context);
    boot_resyncs[0] = resyncs(&out);
    let (got, _) = deliver(&mut sides[peer], &out);
    bodies.extend(got);
    check(&mut sides, &mut bodies, &mut boots);

    // The subject accepts the peer's frames: its acknowledgement fields
    // change. It sends nothing.
    let count = match peer_way {
        Peer::Sends34 => 34,
        Peer::Reboots => {
            boots += 1;
            let out = sides[peer].boot(boots, None, &context);
            assert_eq!(resyncs(&out).len(), 1, "{context}: the peer's boot RESYNC");
            let (got, _) = deliver(&mut sides[subject], &out);
            bodies.extend(got);
            check(&mut sides, &mut bodies, &mut boots);
            20
        }
    };
    for n in 0..count {
        if say(&mut sides, peer, vec![b'p', n], &mut bodies) {
            check(&mut sides, &mut bodies, &mut boots);
        }
    }
    check(&mut sides, &mut bodies, &mut boots);

    // Boot 2, no message sent since boot 1. The reboot clears an armed
    // fault, so a fault that has not fired is armed again at base + k.
    boots += 1;
    let left = fail.and_then(|(k, torn)| {
        let done = sides[subject].medium.mutations() - base;
        (!fired.get() && k >= done).then(|| (k - done, torn))
    });
    let out = sides[subject].boot(boots, left, &context);
    boot_resyncs[1] = resyncs(&out);
    let (got, _) = deliver(&mut sides[peer], &out);
    bodies.extend(got);
    check(&mut sides, &mut bodies, &mut boots);
    let span = sides[subject].medium.mutations() - base;

    // Both talk again; every frame of both sides is watched.
    for n in 0..20u8 {
        let from = usize::from(n % 2);
        if say(&mut sides, from, vec![b'a', n], &mut bodies) {
            check(&mut sides, &mut bodies, &mut boots);
        }
    }

    let mut seen = HashSet::new();
    for body in &bodies {
        assert!(
            seen.insert(body.clone()),
            "{context}: {body:?} delivered twice"
        );
    }
    Run { span, boot_resyncs }
}

/// Adjusted for M7 (the node runs the ratchet; owner's standing grant of
/// 2026-11-22). 34 frames of I are now 33 and a proposal (cadence (a), §9.1),
/// whose acceptance replaces R's sending chain by one that sealed nothing, so
/// G8 ("a chain that sealed anything") owes R no boot RESYNC there. Every
/// assertion is kept in `Peer::Reboots`; `Peer::Sends34` keeps the no-reuse
/// and delivered-once assertions, and states which boot RESYNC G8 drops.
#[test]
fn two_boots_without_a_message_never_reuse_an_entry() {
    for (subject, way) in [
        (0, Peer::Reboots),
        (1, Peer::Reboots),
        (0, Peer::Sends34),
        (1, Peer::Sends34),
    ] {
        let clean = run(subject, way, None);
        let [first, second] = &clean.boot_resyncs;
        assert_eq!(first.len(), 1, "subject {subject}: boot 1 seals a RESYNC");
        let replaced = subject == 1 && way == Peer::Sends34;
        assert_eq!(
            second.len(),
            usize::from(!replaced),
            "subject {subject} {way:?}: boot 2 seals a RESYNC"
        );
        if let Some(second) = second.first() {
            assert_ne!(
                tag(&first[0]),
                tag(second),
                "subject {subject}: boot 2 resealed boot 1's resync entry"
            );
        }
        assert!(clean.span >= 2, "subject {subject}: span {}", clean.span);
        for k in 0..clean.span {
            for torn in [false, true] {
                run(subject, way, Some((k, torn)));
            }
        }
    }
}
