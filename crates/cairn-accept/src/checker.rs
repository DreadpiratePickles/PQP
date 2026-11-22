//! The invariant checker: a pure function from an event stream to violations.

use std::collections::{HashMap, HashSet};

use cairn_core::Dir;

/// What the driver observed, in order. `node` is 0 (I) or 1 (R).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A message frame sealed by a call that succeeded (the audit hook).
    Sealed {
        node: u8,
        session: [u8; 32],
        dir: Dir,
        epoch: u32,
        counter: u32,
    },
    /// A frame opened and committed (the audit hook, emitted after the commit).
    Opened {
        node: u8,
        resync: bool,
        reopen_of_kept: bool,
    },
    /// The application's `send` returned Ok for this body.
    Sent { from: u8, body: Vec<u8> },
    /// `Output::Deliver` reached the application of node `to`.
    Delivered { to: u8, body: Vec<u8> },
    /// A frame was handed to a channel, by `send_checked` or not.
    Frame { checked: bool },
    /// A session was reported halted or lost.
    Halted { node: u8 },
    /// Frames the channels refused as oversize (zero is required).
    Oversize(u64),
    /// The probe message `from` sent after the drain.
    ProbeSent { from: u8, body: Vec<u8> },
    /// The probe `from` could not send even after the drain.
    ProbeUnsent { from: u8 },
    /// The drain is over; probe delivery is judged here.
    DrainEnd,
    /// The delivery loop did not settle.
    Livelock,
    /// A node failed to boot from its kept medium.
    BootFailed { node: u8 },
    /// Provisioning or pairing did not end with both sessions Paired.
    PairingFailed { reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Violation {
    SealedTwice {
        node: u8,
        dir: Dir,
        epoch: u32,
        counter: u32,
    },
    DeliveredTwice {
        to: u8,
        body: Vec<u8>,
    },
    DeliveredUnsent {
        to: u8,
        body: Vec<u8>,
    },
    DeliverBeforeCommit {
        to: u8,
    },
    ProbeNotDelivered {
        from: u8,
    },
    ProbeUnsent {
        from: u8,
    },
    SessionHalted {
        node: u8,
    },
    Oversize(u64),
    UncheckedSend,
    Livelock,
    BootFailed {
        node: u8,
    },
    PairingFailed {
        reason: String,
    },
}

fn dir_code(dir: Dir) -> u8 {
    match dir {
        Dir::I2R => 0,
        Dir::R2I => 1,
    }
}

/// Every violation in the stream, in order of discovery. A clean stream
/// returns an empty list.
#[must_use]
pub fn check(events: &[Event]) -> Vec<Violation> {
    let mut out = Vec::new();
    let mut sealed: HashSet<(u8, [u8; 32], u8, u32, u32)> = HashSet::new();
    let mut sent: [HashSet<Vec<u8>>; 2] = [HashSet::new(), HashSet::new()];
    let mut delivered: HashSet<(u8, Vec<u8>)> = HashSet::new();
    let mut probes: HashMap<u8, Vec<u8>> = HashMap::new();
    let mut opened = [0u64; 2];
    let mut deliveries = [0u64; 2];
    for event in events {
        match event {
            Event::Sealed {
                node,
                session,
                dir,
                epoch,
                counter,
            } => {
                if !sealed.insert((*node, *session, dir_code(*dir), *epoch, *counter)) {
                    out.push(Violation::SealedTwice {
                        node: *node,
                        dir: *dir,
                        epoch: *epoch,
                        counter: *counter,
                    });
                }
            }
            Event::Opened {
                node,
                resync,
                reopen_of_kept,
            } => {
                if !*resync && !*reopen_of_kept {
                    opened[usize::from(*node & 1)] += 1;
                }
            }
            Event::Sent { from, body } => {
                sent[usize::from(*from & 1)].insert(body.clone());
            }
            Event::Delivered { to, body } => {
                let side = usize::from(*to & 1);
                deliveries[side] += 1;
                if deliveries[side] > opened[side] {
                    out.push(Violation::DeliverBeforeCommit { to: *to });
                }
                if !delivered.insert((*to, body.clone())) {
                    out.push(Violation::DeliveredTwice {
                        to: *to,
                        body: body.clone(),
                    });
                }
                if !sent[1 - side].contains(body) {
                    out.push(Violation::DeliveredUnsent {
                        to: *to,
                        body: body.clone(),
                    });
                }
            }
            Event::Frame { checked } => {
                if !checked {
                    out.push(Violation::UncheckedSend);
                }
            }
            Event::Halted { node } => out.push(Violation::SessionHalted { node: *node }),
            Event::Oversize(n) => {
                if *n != 0 {
                    out.push(Violation::Oversize(*n));
                }
            }
            Event::ProbeSent { from, body } => {
                sent[usize::from(*from & 1)].insert(body.clone());
                probes.insert(*from, body.clone());
            }
            Event::ProbeUnsent { from } => out.push(Violation::ProbeUnsent { from: *from }),
            Event::DrainEnd => {
                let mut froms: Vec<_> = probes.keys().copied().collect();
                froms.sort_unstable();
                for from in froms {
                    let body = &probes[&from];
                    if !delivered.contains(&(1 - (from & 1), body.clone())) {
                        out.push(Violation::ProbeNotDelivered { from });
                    }
                }
            }
            Event::Livelock => out.push(Violation::Livelock),
            Event::BootFailed { node } => out.push(Violation::BootFailed { node: *node }),
            Event::PairingFailed { reason } => out.push(Violation::PairingFailed {
                reason: reason.clone(),
            }),
        }
    }
    out
}
