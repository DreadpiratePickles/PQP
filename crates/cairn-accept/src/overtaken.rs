//! The class `OvertakenResync`: a named limit of the frozen specification
//! under reordering (finding M7-F1), told apart from a violation after a
//! conversation has failed. Nothing here changes what the checker detects.
//!
//! A conversation is in the class only if all three hold:
//!
//! (a) every violation of it is `ProbeNotDelivered`;
//! (b) for every lost probe, [`overtaken`] finds at least one RESYNC in the
//!     trace of the drain;
//! (c) the same conversation, run again with only the drain delivered in
//!     order, is the same up to the start of the drain (equal digests of
//!     everything before it) and has no violation.
//!
//! Which RESYNC (b) means. Let S be the sender of the lost probe and D its
//! receiver, which hears nothing of S. A RESYNC of S cannot be the one that
//! was overtaken: to overtake it, a message of S would have to be accepted by
//! D, and then D hears S. What brings S's direction back is D's RESYNC, rule
//! (b) of line 602: its acknowledgement tells S that D is behind, and rule (g)
//! makes S answer. So only RESYNCs of D, which S must open, are counted.

use std::collections::{HashMap, HashSet};

use crate::checker::Violation;
use crate::driver::Outcome;

/// One sealed frame, as the audit hook named it: a message frame of `block`,
/// or the RESYNC that announces `block`, of the sending chain of `epoch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seal {
    pub node: u8,
    pub epoch: u32,
    pub block: u32,
    pub resync: bool,
}

/// What the harness saw, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trace {
    /// A frame sealed by a call or a boot that succeeded.
    Sealed { seal: Seal, digest: [u8; 32] },
    /// A frame the channel delivered to `to`, and whether that call opened
    /// and committed a frame.
    Arrived {
        to: u8,
        digest: [u8; 32],
        opened: bool,
    },
    /// The drain's channels are in place: nothing of the lossy part is left.
    DrainStart,
}

/// The class of one finished conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Class {
    Clean,
    /// The RESYNCs of (b), for each lost probe in turn.
    OvertakenResync(Vec<Seal>),
    Violation(NotOvertaken),
}

/// Why a failed conversation is not `OvertakenResync`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotOvertaken {
    /// (a) does not hold.
    OtherViolation,
    /// (b) does not hold for the probe of this sender.
    NoOvertakenResync { probe_from: u8 },
    /// (c): the rerun was not the same run up to the start of the drain.
    PrefixDiffers,
    /// (c): the rerun, delivered in order, fails too.
    InOrderFails(Vec<Violation>),
}

/// Condition (b) for the lost probe of `probe_from` (S; D is the other side):
/// the RESYNCs of D that were overtaken in the drain, in order of arrival.
/// Empty unless S's direction is unheard in the drain: at least one message
/// frame S sealed in it arrived at D, and D opened none of them.
///
/// A RESYNC of D announcing block j of D's chain of epoch c counts if
///
/// - D sealed it in the drain (a boot or an earlier part is no reordering of
///   the drain);
/// - when it arrived at S, S had already accepted, in the drain, a message
///   frame of the same chain, of block j or later, that D sealed after it;
/// - S opened no copy of it, then or at any other time.
#[must_use]
pub fn overtaken(trace: &[Trace], probe_from: u8) -> Vec<Seal> {
    let s = probe_from & 1;
    let Some(start) = trace.iter().position(|item| *item == Trace::DrainStart) else {
        return Vec::new();
    };
    // Every frame sealed in the drain, with its place in the trace.
    let mut seals: HashMap<[u8; 32], (usize, Seal)> = HashMap::new();
    // D's message frames S accepted: the place of the seal, and the seal.
    let mut accepted: Vec<(usize, Seal)> = Vec::new();
    let mut late: Vec<([u8; 32], Seal)> = Vec::new();
    let mut opened_resyncs: HashSet<[u8; 32]> = HashSet::new();
    let (mut reached, mut heard) = (false, false);
    for (at, item) in trace.iter().enumerate() {
        let (to, digest, opened) = match *item {
            Trace::DrainStart => continue,
            Trace::Sealed { seal, digest } => {
                if at > start {
                    seals.entry(digest).or_insert((at, seal));
                }
                continue;
            }
            Trace::Arrived { to, digest, opened } => (to & 1, digest, opened),
        };
        if to == s && opened {
            opened_resyncs.insert(digest);
        }
        let Some(&(sealed_at, seal)) = seals.get(&digest) else {
            continue;
        };
        if seal.node & 1 == to {
            continue;
        }
        if to != s {
            if !seal.resync {
                reached = true;
                heard |= opened;
            }
        } else if !seal.resync {
            if opened {
                accepted.push((sealed_at, seal));
            }
        } else if !opened
            && accepted.iter().any(|(message_at, message)| {
                message.epoch == seal.epoch
                    && message.block >= seal.block
                    && *message_at > sealed_at
            })
            && late.iter().all(|(earlier, _)| *earlier != digest)
        {
            late.push((digest, seal));
        }
    }
    if !reached || heard {
        return Vec::new();
    }
    late.into_iter()
        .filter(|(digest, _)| !opened_resyncs.contains(digest))
        .map(|(_, seal)| seal)
        .collect()
}

/// The class of a finished conversation. `rerun_in_order` runs the same
/// conversation with only its drain delivered in order; it is called only when
/// (a) and (b) hold.
#[must_use]
pub fn classify(outcome: &Outcome, rerun_in_order: impl FnOnce() -> Outcome) -> Class {
    if outcome.violations.is_empty() {
        return Class::Clean;
    }
    let mut found = Vec::new();
    for violation in &outcome.violations {
        // (a)
        let Violation::ProbeNotDelivered { from } = *violation else {
            return Class::Violation(NotOvertaken::OtherViolation);
        };
        // (b)
        let resyncs = overtaken(&outcome.trace, from);
        if resyncs.is_empty() {
            return Class::Violation(NotOvertaken::NoOvertakenResync { probe_from: from });
        }
        found.extend(resyncs);
    }
    // (c)
    let rerun = rerun_in_order();
    if outcome.before_drain.is_none() || outcome.before_drain != rerun.before_drain {
        return Class::Violation(NotOvertaken::PrefixDiffers);
    }
    if !rerun.violations.is_empty() {
        return Class::Violation(NotOvertaken::InOrderFails(rerun.violations));
    }
    Class::OvertakenResync(found)
}
