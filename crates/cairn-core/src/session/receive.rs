//! Receiving a frame: specification §7.4 steps 1 to 7 for one session.
//!
//! Nothing is changed before a candidate entry has opened the frame. A frame
//! that is too long, too short, of an unknown type, or whose tag matches no
//! held entry leaves the session exactly as it was (§13 M-01 to M-04).

use alloc::vec::Vec;
use cairn_primitives::Entropy;
use cairn_store::{Medium, SessionStatus, Store};

use super::Session;
use crate::audit::{Audit, AuditEvent};
use crate::chain::EntryRef;
use crate::error::{CoreError, FailureId};
use crate::frame::{open_counted, Entry, FrameType, Plain, FRAME_OVERHEAD, MAX_CANDIDATES};
use crate::{Dir, Role};

/// A held message entry, named without borrowing it.
#[derive(Clone, Copy)]
enum Held {
    /// In the current receive chain.
    Live(EntryRef),
    /// In the other receive chain a ratchet step computed (§9.1).
    Next(EntryRef),
    /// A skipped key (§7.5).
    Skipped { epoch: u32, counter: u32 },
}

/// What one session did with one frame (`Session::receive`).
#[derive(Default)]
pub(crate) struct Received {
    /// The delivered body, returned only after the commit that records it.
    pub(crate) body: Option<Vec<u8>>,
    /// A held entry of this session opened the frame: it is this session's,
    /// whatever happened next, so no other session is tried.
    pub(crate) opened: bool,
    /// The frame was accepted (§7.4 step 7, or an accepted RESYNC).
    pub(crate) accepted: bool,
    /// The session was Pending and is now Paired in RAM (§7.4 step 7). The
    /// global table is the node's to commit (rebuild plan Q-5).
    pub(crate) promoted: bool,
    /// AEAD-Open calls run for this frame.
    pub(crate) trials: usize,
}

impl Session {
    /// Accept one carrier frame. `Ok(Some(body))` is a delivered user message,
    /// returned only after the commit that records it (§7.4 step 7). `Ok(None)`
    /// is a silent reject or an accepted frame that carries no body.
    pub fn recv<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
        _reseed: Option<&mut cairn_primitives::CheckedEntropy<E>>,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        // §10.3 Halted: "no frame is sent or accepted"; §9.2 row "Halted | any | Reject".
        // A Pending session does accept: step 7 promotes it.
        match self.status {
            SessionStatus::Halted | SessionStatus::Lost => return Err(CoreError::Halted),
            SessionStatus::Pending | SessionStatus::Paired => {}
        }
        // Step 1 (M-01), and the plan's Review Focus 4 for a frame longer than
        // the carrier allows: before any lookup, trial or allocation.
        if frame.len() > self.profile.max_frame || frame.len() < FRAME_OVERHEAD {
            return Ok(None);
        }
        // Step 2 (M-02), before the tag table is consulted.
        if FrameType::from_code(frame[0]).is_none() {
            return Ok(None);
        }
        // Step 3: every held message entry, in table order, at most four.
        audit.event(AuditEvent::TagLookup);
        self.receive::<M, E>(store, frame, audit, MAX_CANDIDATES)
            .map(|received| received.body)
    }

    /// How many held entries of this session carry `tag`: message entries,
    /// and for a RESYNC type the resync window (§7.4 step 3). Changes nothing
    /// and runs no AEAD. A halted or lost session holds none.
    pub(crate) fn candidate_count(&self, tag: [u8; 4], ty: FrameType) -> usize {
        if matches!(self.status, SessionStatus::Halted | SessionStatus::Lost) {
            return 0;
        }
        let mut count = self.message_candidates(tag, MAX_CANDIDATES).len();
        if ty == FrameType::Resync && count < MAX_CANDIDATES {
            count += self
                .window
                .tags()
                .iter()
                .filter(|(held, _)| *held == tag)
                .count();
        }
        count
    }

    /// §7.4 steps 1 to 7 for this session with at most `budget` AEAD trials,
    /// the share of the four of step 4 that the sessions before it in the
    /// node's table order left. Emits no `TagLookup`: the caller looked up.
    pub(crate) fn receive<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
        budget: usize,
    ) -> Result<Received, CoreError> {
        match self.status {
            SessionStatus::Halted | SessionStatus::Lost => return Err(CoreError::Halted),
            SessionStatus::Pending | SessionStatus::Paired => {}
        }
        if frame.len() > self.profile.max_frame || frame.len() < FRAME_OVERHEAD {
            return Ok(Received::default());
        }
        let Some(ty) = FrameType::from_code(frame[0]) else {
            return Ok(Received::default());
        };
        let budget = budget.min(MAX_CANDIDATES);
        let mut tag = [0u8; 4];
        tag.copy_from_slice(&frame[1..5]);
        let mut trials = 0usize;
        let (opened, tried) = {
            let candidates = self.message_candidates(tag, budget);
            let entries: Vec<&Entry> = candidates.iter().map(|candidate| candidate.1).collect();
            // Step 4: one AeadTrial event per AEAD-Open that is run.
            let result = open_counted(&entries, frame, &mut || {
                trials += 1;
                audit.event(AuditEvent::AeadTrial);
            });
            match result {
                Ok((index, _, bytes)) => {
                    let (held, entry) = candidates[index];
                    let digest = audit.wants_digests().then(|| entry.digest());
                    (Some((held, digest, bytes)), candidates.len())
                }
                Err(_) => (None, candidates.len()),
            }
        };
        let Some((held, entry_digest, bytes)) = opened else {
            if ty == FrameType::Resync && tried < budget {
                // Resync entries come after message entries in table order and
                // share the four trials.
                return self.recv_resync::<M, E>(store, frame, audit, budget - tried, tried);
            }
            // M-03 (no candidate) or M-04 (none opened): entries kept, nothing
            // stored changes. M-04 is counted for diagnostics (§13 "count").
            if tried > 0 {
                self.count_aead_failure();
            }
            return Ok(Received {
                trials,
                ..Received::default()
            });
        };
        let mut outcome = Received {
            opened: true,
            trials,
            ..Received::default()
        };
        // Step 5 (M-05): a RESYNC type under a message entry. The frame was
        // authentic, so the entry is consumed.
        if ty == FrameType::Resync {
            self.erase(held)?;
            self.commit::<M, E>(store, None, FailureId::M09)?;
            return Err(CoreError::Reject(FailureId::M05));
        }
        // Step 6 (M-06).
        let mut plain = match Plain::parse(ty, &bytes) {
            Ok(plain) => plain,
            Err(FailureId::M06) => {
                self.count_invalid_plaintext();
                self.erase(held)?;
                self.commit::<M, E>(store, None, FailureId::M09)?;
                return Ok(outcome);
            }
            Err(other) => return Err(CoreError::Reject(other)),
        };
        // Step 7: erase, update, commit, and only then deliver.
        let (epoch, counter) = self.position_of(held);
        self.erase(held)?;
        self.window.drop_kept();
        self.limiter.reset();
        self.heard_this_block = true;
        self.note_message::<E>(epoch, &plain)?;
        self.commit::<M, E>(store, None, FailureId::M09)?;
        if let Some(entry_digest) = entry_digest {
            audit.event(AuditEvent::Opened {
                session: self.peer,
                dir: self.receive_dir(),
                epoch,
                counter,
                resync: false,
                reopen_of_kept: false,
                entry_digest,
            });
        }
        outcome.accepted = true;
        outcome.promoted = self.promote();
        outcome.body = plain.take_body();
        Ok(outcome)
    }

    /// §6.4, §7.4 step 7: a Pending session becomes Paired on the first frame
    /// it accepts, after that frame's commit. `true` when this call promoted.
    pub(super) fn promote(&mut self) -> bool {
        if self.status == SessionStatus::Pending {
            self.status = SessionStatus::Paired;
            return true;
        }
        false
    }

    /// The direction of the frames this party receives.
    fn receive_dir(&self) -> Dir {
        match self.role {
            Role::I => Dir::R2I,
            Role::R => Dir::I2R,
        }
    }

    pub(super) fn count_aead_failure(&mut self) {
        self.diagnostics.aead_failures = self.diagnostics.aead_failures.saturating_add(1);
    }

    pub(super) fn count_invalid_plaintext(&mut self) {
        self.diagnostics.invalid_plaintexts = self.diagnostics.invalid_plaintexts.saturating_add(1);
    }

    /// Held message entries whose tag is `tag`, in table order (current chain:
    /// block b, look-ahead; the other receive chain; skipped keys), cut at
    /// `limit`, at most the four candidates of §7.4 step 4.
    fn message_candidates(&self, tag: [u8; 4], limit: usize) -> Vec<(Held, &Entry)> {
        let live = self
            .recv
            .held()
            .map(|(reference, entry)| (Held::Live(reference), entry));
        let next = self
            .next_recv
            .iter()
            .flat_map(|chain| chain.held())
            .map(|(reference, entry)| (Held::Next(reference), entry));
        let skipped = self
            .skipped
            .held()
            .map(|(epoch, counter, entry)| (Held::Skipped { epoch, counter }, entry));
        // Tags travel in clear (§7.1); comparing them is not a secret comparison.
        live.chain(next)
            .chain(skipped)
            .filter(|(_, entry)| entry.tag() == tag)
            .take(limit.min(MAX_CANDIDATES))
            .collect()
    }

    /// Classical epoch and message counter of a held entry.
    fn position_of(&self, held: Held) -> (u32, u32) {
        match held {
            Held::Live(reference) => (self.recv.epoch(), self.recv.counter_of(reference)),
            Held::Next(reference) => match &self.next_recv {
                Some(chain) => (chain.epoch(), chain.counter_of(reference)),
                None => (self.recv.epoch(), 0),
            },
            Held::Skipped { epoch, counter } => (epoch, counter),
        }
    }

    /// Erase the entry that opened a frame. An entry of the other receive
    /// chain makes that chain the current one, as the ratchet expects; this is
    /// the only place the two are exchanged, and it runs after an AEAD success.
    fn erase(&mut self, held: Held) -> Result<(), CoreError> {
        match held {
            Held::Live(reference) => self.recv.take(reference, &mut self.skipped).map(drop),
            Held::Next(reference) => {
                let Some(next) = self.next_recv.as_mut() else {
                    return Err(CoreError::Reject(FailureId::M03));
                };
                core::mem::swap(&mut self.recv, next);
                self.recv.take(reference, &mut self.skipped).map(drop)
            }
            Held::Skipped { epoch, counter } => {
                if self.skipped.take(epoch, counter) {
                    Ok(())
                } else {
                    Err(CoreError::Reject(FailureId::M03))
                }
            }
        }
    }
}
