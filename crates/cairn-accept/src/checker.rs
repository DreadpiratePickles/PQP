//! The invariant checker: a pure function from an event stream to violations.

use std::collections::{HashMap, HashSet};

use cairn_core::ratchet::turn_holder;
use cairn_core::{Dir, Role};

/// §9.1 cadence (a): the turn holder proposes once it has sealed 32 frames
/// under its sending epoch (`cairn-core`, `ratchet/machine.rs`,
/// `CADENCE_FRAMES`). Message seals only: the 33rd is the proposal.
pub const CADENCE_FRAMES: u64 = 32;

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
    /// A fresh RESYNC seal (the audit hook), by a call or a boot that
    /// succeeded: the resync entry of `block` and the digest of the frame.
    ResyncSealed {
        node: u8,
        session: [u8; 32],
        dir: Dir,
        epoch: u32,
        block: u32,
        frame_digest: [u8; 32],
    },
    /// The start of one call into node `node` (or of its boot): the
    /// `Opened` and `Delivered` events up to the next one are that call's.
    Call { node: u8 },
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
    /// The sending epoch of node `node`'s session, when it changed and once at
    /// the end of the conversation.
    Epoch { node: u8, cs: u32 },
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
    /// The users kept the devices connected after pairing (ruling R7-C8,
    /// rule 10): the link ticks were run before the lossy carrier started.
    StayedConnected,
    /// After the link ticks of a stay-connected conversation: whether each
    /// node's send gate was open (`max_user_body(peer)` is `Some`).
    LinkGates { open: [bool; 2] },
    /// The application's `send` was refused by the exchange gate (K-09).
    SendRefusedK09 { from: u8 },
    /// Mailbox carrier, end audit: a cell the relay still holds in `queue`
    /// (queue `d` is written by side `d`); `accepted` says whether the cell
    /// opens and its frame was one the core accepted.
    MailboxHeld { queue: u8, accepted: bool },
    /// Mailbox carrier, end audit: a cell held in `queue` whose frame was
    /// accepted and never deleted although the client had every chance.
    MailboxNeverDeleted { queue: u8 },
    /// Mailbox carrier, end audit: a cell held in `queue` whose frame was
    /// never accepted, yet the core accepted it when offered at the end.
    MailboxNotReoffered { queue: u8 },
    /// Mailbox carrier, end audit: a message lost for good because power was
    /// cut in the last step of its receipt's commit (spec v0.3 7.4); allowed,
    /// counted by the caller, never a violation.
    MailboxLostAtCommit { queue: u8 },
    /// Mailbox carrier, end audit: a cell the relay stored in `queue` is gone
    /// although its frame was never accepted by the core (the delete rule of
    /// draft 4.6 forbids it).
    MailboxGoneUnaccepted { queue: u8 },
    /// Mailbox carrier: the harness's own relay or client failed where an
    /// in-process link cannot fail.
    MailboxFailed { reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Violation {
    SealedTwice {
        node: u8,
        dir: Dir,
        epoch: u32,
        counter: u32,
    },
    /// One resync entry sealed two different frames (a byte-identical
    /// retransmission is one frame).
    ResyncEntryReused {
        node: u8,
        dir: Dir,
        epoch: u32,
        block: u32,
    },
    DeliveredTwice {
        to: u8,
        body: Vec<u8>,
    },
    DeliveredUnsent {
        to: u8,
        body: Vec<u8>,
    },
    /// A Deliver output by a call in which no frame was opened and
    /// committed for it: every `Opened` is emitted after the receive commit,
    /// so a body released without its commit has none in its call.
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
    /// The turn holder of `epoch` sealed more frames under it than the cadence
    /// allows before a proposal, its probe (the last of them) reached the
    /// peer, and the peer is still not past `epoch`.
    NeverStepped {
        epoch: u32,
    },
    /// A node's sending epoch went back.
    EpochWentBack {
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
    /// A conversation that stayed connected had this node's send gate shut
    /// after the link ticks (the exchange did not finish over the link).
    LinkGateShut {
        node: u8,
    },
    /// A conversation that stayed connected had its first lossy send refused
    /// with K-09.
    LinkFirstSendRefused {
        from: u8,
    },
    /// Mailbox carrier: a cell held at the end of the conversation whose frame
    /// the core never accepted (draft 4.6: only accepted frames' cells may
    /// be gone, and only they may stay as residue).
    CellNeverAccepted {
        queue: u8,
    },
    /// Mailbox carrier: a cell the relay stored is gone and its frame was never
    /// accepted: a deletion the delete rule forbids.
    CellDeletedUnaccepted {
        queue: u8,
    },
    /// Mailbox carrier: a cell held at the end whose frame was accepted and
    /// whose DELETE the client had every chance to send.
    CellNeverDeleted {
        queue: u8,
    },
    /// Mailbox carrier: a cell held at the end whose frame was never offered
    /// again after it could have been accepted: the core takes it at the end
    /// audit.
    CellNotReoffered {
        queue: u8,
    },
    MailboxFailed {
        reason: String,
    },
    /// U11: `count` user messages `from` sent (send returned Ok) had their
    /// frame handed to the peer node while it served the session, and the
    /// peer never delivered them (`Stats::arrived_unread`, by sender). Only
    /// [`crate::run_strict`] reports it; [`check`] never does, so `run`,
    /// `run_with` and `run_faulted` never report this class.
    ArrivedUnread {
        from: u8,
        count: usize,
    },
}

/// One entry of one session of one node: (node, session, direction, epoch,
/// counter or block).
type EntryKey = (u8, [u8; 32], u8, u32, u32);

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
    let mut sealed: HashSet<EntryKey> = HashSet::new();
    let mut sent: [HashSet<Vec<u8>>; 2] = [HashSet::new(), HashSet::new()];
    let mut delivered: HashSet<(u8, Vec<u8>)> = HashSet::new();
    let mut probes: HashMap<u8, Vec<u8>> = HashMap::new();
    let mut resyncs: HashMap<EntryKey, [u8; 32]> = HashMap::new();
    // `Opened` events of the current call of each node not yet matched by a
    // Deliver of that call.
    let mut opened = [0u64; 2];
    let mut epochs = [0u32; 2];
    let mut per_epoch: HashMap<(u8, u32), u64> = HashMap::new();
    // A conversation that stayed connected: its first send is still to come.
    let mut first_send_pending = false;
    for event in events {
        match event {
            Event::ResyncSealed {
                node,
                session,
                dir,
                epoch,
                block,
                frame_digest,
            } => {
                let key = (*node, *session, dir_code(*dir), *epoch, *block);
                if let Some(earlier) = resyncs.insert(key, *frame_digest) {
                    if earlier != *frame_digest {
                        out.push(Violation::ResyncEntryReused {
                            node: *node,
                            dir: *dir,
                            epoch: *epoch,
                            block: *block,
                        });
                    }
                }
            }
            Event::Call { node } => opened[usize::from(*node & 1)] = 0,
            Event::Sealed {
                node,
                session,
                dir,
                epoch,
                counter,
            } => {
                *per_epoch.entry((*node & 1, *epoch)).or_default() += 1;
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
                first_send_pending = false;
                sent[usize::from(*from & 1)].insert(body.clone());
            }
            Event::Delivered { to, body } => {
                let side = usize::from(*to & 1);
                match opened[side].checked_sub(1) {
                    Some(left) => opened[side] = left,
                    None => out.push(Violation::DeliverBeforeCommit { to: *to }),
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
            Event::Epoch { node, cs } => {
                let at = &mut epochs[usize::from(*node & 1)];
                if *cs < *at {
                    out.push(Violation::EpochWentBack { node: *node });
                }
                *at = *cs;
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
                        continue;
                    }
                    let epoch = epochs[usize::from(from & 1)];
                    let holder = match turn_holder(epoch) {
                        Role::I => 0,
                        Role::R => 1,
                    };
                    let frames = per_epoch.get(&(from & 1, epoch)).copied();
                    if from & 1 == holder
                        && frames.is_some_and(|n| n > CADENCE_FRAMES)
                        && epochs[usize::from(1 - (from & 1))] <= epoch
                    {
                        out.push(Violation::NeverStepped { epoch });
                    }
                }
            }
            Event::Livelock => out.push(Violation::Livelock),
            Event::BootFailed { node } => out.push(Violation::BootFailed { node: *node }),
            Event::PairingFailed { reason } => out.push(Violation::PairingFailed {
                reason: reason.clone(),
            }),
            Event::StayedConnected => first_send_pending = true,
            Event::LinkGates { open } => {
                for (node, is_open) in open.iter().enumerate() {
                    if !is_open {
                        out.push(Violation::LinkGateShut { node: node as u8 });
                    }
                }
            }
            Event::SendRefusedK09 { from } => {
                if std::mem::take(&mut first_send_pending) {
                    out.push(Violation::LinkFirstSendRefused { from: *from });
                }
            }
            Event::MailboxHeld { queue, accepted } => {
                if !accepted {
                    out.push(Violation::CellNeverAccepted { queue: *queue });
                }
            }
            Event::MailboxNeverDeleted { queue } => {
                out.push(Violation::CellNeverDeleted { queue: *queue });
            }
            Event::MailboxNotReoffered { queue } => {
                out.push(Violation::CellNotReoffered { queue: *queue });
            }
            Event::MailboxLostAtCommit { .. } => {}
            Event::MailboxGoneUnaccepted { queue } => {
                out.push(Violation::CellDeletedUnaccepted { queue: *queue });
            }
            Event::MailboxFailed { reason } => out.push(Violation::MailboxFailed {
                reason: reason.clone(),
            }),
        }
    }
    out
}
