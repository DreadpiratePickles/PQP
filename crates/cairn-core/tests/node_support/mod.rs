//! Shared fixtures for the `Node` tests (plan Task 15, rebuild plan Q-1, Q-3,
//! Q-5, Q-10). Seeds are fixed test bytes, not values from the specification.
#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use cairn_core::node::{InstallStatus, Node, NodeConfig, Output, SessionRow, Status};
use cairn_core::{Audit, AuditEvent, Fingerprint, FullSeed, Role, SessionView, MESHTASTIC};
use cairn_primitives::{x25519, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_store::SessionStatus;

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

pub type N = Node<MemMedium, SeqEntropy>;

/// Gap between two paced boot RESYNCs in these tests.
pub const GAP_MS: u64 = 1_000;

pub fn config() -> NodeConfig {
    let mut config = NodeConfig::new(MESHTASTIC);
    config.boot_resync_gap_ms = GAP_MS;
    config
}

pub fn fp(n: u8) -> Fingerprint {
    let mut out = [0x44; 32];
    out[0] = n;
    out
}

/// The seed both sides of one pairing derive, here from fixed bytes:
/// I is `fp(i)`, R is `fp(r)`.
pub fn seed(role: Role, i: u8, r: u8) -> FullSeed {
    let mut s0 = [0x5a; 32];
    s0[0] = i;
    s0[1] = r;
    let mut x0 = [0x6b; 32];
    x0[1] = i;
    x0[2] = r;
    let x0 = SecretBytes::new(x0);
    FullSeed {
        role,
        s0: SecretBytes::new(s0),
        th: [0x11; 32],
        fp_i: fp(i),
        fp_r: fp(r),
        x0_public: x25519::public_key(&x0),
        x0_secret: (role == Role::R).then_some(x0),
        b_init: SecretBytes::new([0x7c; 32]),
    }
}

/// Peer and status of every row, as `Node::sessions` lists them.
pub fn rows(node: &N) -> Vec<(Fingerprint, SessionStatus)> {
    let rows = node.sessions().into_iter();
    rows.map(|row| (row.peer, row.status)).collect()
}

/// The row of `peer`.
pub fn row(node: &N, peer: Fingerprint) -> SessionRow {
    let row = node.sessions().into_iter().find(|row| row.peer == peer);
    row.expect("the node lists the peer")
}

/// The view of the session with `peer`.
pub fn view(node: &N, peer: Fingerprint) -> SessionView {
    row(node, peer).view.expect("the session is served")
}

pub fn medium() -> MemMedium {
    MemMedium::new(4, 16)
}

pub fn boot(medium: MemMedium, start: u128) -> (N, Vec<Output>) {
    N::boot(medium, SeqEntropy { next: start }, config()).unwrap()
}

/// Power loss: RAM is gone, the medium is powered again and booted.
pub fn reboot(node: N, start: u128) -> (N, Vec<Output>) {
    boot(node.into_medium().reboot(), start)
}

pub fn carriers(outputs: &[Output]) -> Vec<(Fingerprint, Vec<u8>)> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Carrier { peer, frame } => Some((*peer, frame.clone())),
            _ => None,
        })
        .collect()
}

pub fn frames(outputs: &[Output]) -> Vec<Vec<u8>> {
    carriers(outputs)
        .into_iter()
        .map(|(_, frame)| frame)
        .collect()
}

pub fn delivered(outputs: &[Output]) -> Vec<(Fingerprint, Vec<u8>)> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Deliver { peer, body } => Some((*peer, body.clone())),
            _ => None,
        })
        .collect()
}

pub fn statuses(outputs: &[Output]) -> Vec<(Option<Fingerprint>, Status)> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Status { peer, status } => Some((*peer, *status)),
            _ => None,
        })
        .collect()
}

/// Feed every frame to `node` and collect what it outputs.
pub fn feed(node: &mut N, frames: &[Vec<u8>]) -> Vec<Output> {
    let mut out = Vec::new();
    for frame in frames {
        out.extend(node.on_carrier(frame));
    }
    out
}

/// Node I (`fp(1)`) holds a Paired session with R (`fp(2)`), node R a Pending
/// one with I. Returns I's hello, not yet delivered.
pub fn pair_pending() -> (N, N, Vec<Vec<u8>>) {
    let (mut i, _) = boot(medium(), 1);
    let (mut r, _) = boot(medium(), 1_000);
    let hello = i
        .install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    let pending = r
        .install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
        .unwrap();
    assert!(
        frames(&pending).is_empty(),
        "a Pending session sends nothing"
    );
    (i, r, frames(&hello))
}

/// [`pair_pending`] with the hello delivered: both sides Paired.
pub fn pair() -> (N, N) {
    let (i, mut r, hello) = pair_pending();
    let out = feed(&mut r, &hello);
    assert!(statuses(&out).contains(&(Some(fp(1)), Status::Paired)));
    (i, r)
}

/// Counts of the audit events the tests look at, shared with the node.
#[derive(Default)]
pub struct Counts {
    pub lookups: u64,
    pub trials: u64,
}

pub struct Counter(pub Rc<RefCell<Counts>>);

impl Audit for Counter {
    fn event(&mut self, event: AuditEvent) {
        let mut counts = self.0.borrow_mut();
        match event {
            AuditEvent::TagLookup => counts.lookups += 1,
            AuditEvent::AeadTrial => counts.trials += 1,
            _ => {}
        }
    }

    fn wants_digests(&self) -> bool {
        false
    }
}

pub fn counting(node: &mut N) -> Rc<RefCell<Counts>> {
    let counts = Rc::new(RefCell::new(Counts::default()));
    node.set_audit(Box::new(Counter(counts.clone())));
    counts
}

/// A small deterministic generator for the fuzz loops.
pub struct XorShift(pub u64);

impl XorShift {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}
