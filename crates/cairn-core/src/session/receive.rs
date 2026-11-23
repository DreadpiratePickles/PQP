//! Receiving a frame: specification §7.4 steps 1 to 7 for one session.
//!
//! Nothing is changed before a candidate entry has opened the frame. A frame
//! that is too long, too short, of an unknown type, or whose tag matches no
//! held entry leaves the session exactly as it was (§13 M-01 to M-04).
//!
//! One path serves the legacy `recv`/`receive` (M2's commit, M2's results)
//! and `on_frame` (staged: the receipt commit through `commit_and_release`,
//! and on any failure before it succeeded the hot state put back as it was).

use alloc::vec::Vec;
use cairn_primitives::Entropy;
use cairn_store::{Medium, SessionStatus, Store};
use zeroize::Zeroizing;

use super::Session;
use crate::audit::{Audit, AuditEvent};
use crate::chain::{EntryRef, MAX_BLOCK};
use crate::error::{CoreError, FailureId, HaltCause};
use crate::frame::{
    open_counted, source_fits, Entry, FrameType, Plain, FRAME_OVERHEAD, MAX_CANDIDATES,
};
use crate::{Dir, Role};

use super::resync_legacy::ResyncAccept;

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

/// How one receipt commits: M2's commit, or the staged commit of 1.5. A
/// staged receipt holds the hot record as it was before the frame until its
/// commit succeeded; `None` after that, so a later error (M-05 after the
/// consuming commit, a stored halt) puts nothing back.
struct Receipt {
    staged: bool,
    before: Option<Zeroizing<Vec<u8>>>,
}

impl Session {
    /// Accept one carrier frame (legacy). `Ok(Some(body))` is a delivered user
    /// message, returned only after the commit that records it (§7.4 step 7).
    /// `Ok(None)` is a silent reject or an accepted frame that carries no body.
    pub fn recv<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
        _reseed: Option<&mut cairn_primitives::CheckedEntropy<E>>,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        // §10.3 Halted: "no frame is sent or accepted"; §9.2 row "Halted | any | Reject".
        // A Pending session does accept: step 7 promotes it.
        if self.refuses_all() {
            return Err(CoreError::Halted);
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
        if self.refuses_all() {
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

    /// Every tag of a held message entry and of the resync window, in table
    /// order (§7.4 step 3).
    pub(super) fn held_tags(&self) -> Vec<[u8; 4]> {
        let hot = &self.state.hot;
        let mut tags: Vec<[u8; 4]> = hot.recv.held().map(|(_, entry)| entry.tag()).collect();
        for chain in self.next_recv.iter() {
            tags.extend(chain.held().map(|(_, entry)| entry.tag()));
        }
        for other in &hot.others {
            tags.extend(other.chain.held().map(|(_, entry)| entry.tag()));
        }
        tags.extend(hot.skipped.held().map(|(_, _, entry)| entry.tag()));
        tags.extend(self.window.tags().iter().map(|(tag, _)| *tag));
        tags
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
        self.receive_mode::<M, E>(store, frame, audit, budget, false)
    }

    /// [`Session::receive`], staged (1.5) when `staged`: on any error before
    /// the receipt commit succeeded, the hot state is what it was.
    pub(super) fn receive_mode<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
        budget: usize,
        staged: bool,
    ) -> Result<Received, CoreError> {
        let mut receipt = Receipt {
            staged,
            before: None,
        };
        let result = self.receive_inner::<M, E>(store, frame, audit, budget, &mut receipt);
        if result.is_err() {
            if let Some(before) = receipt.before.take() {
                self.restore(&before);
            }
        }
        result
    }

    fn receive_inner<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
        budget: usize,
        receipt: &mut Receipt,
    ) -> Result<Received, CoreError> {
        if self.refuses_all() {
            return Err(CoreError::Halted);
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
                return self.recv_resync::<M, E>(
                    store,
                    frame,
                    audit,
                    budget - tried,
                    tried,
                    receipt,
                );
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
        // The frame is authentic: from here on the entry is consumed.
        if receipt.staged {
            receipt.before = Some(self.snapshot()?);
        }
        let mut outcome = Received {
            opened: true,
            trials,
            ..Received::default()
        };
        // Step 5 (M-05): a RESYNC type under a message entry. The frame was
        // authentic, so the entry is consumed.
        if ty == FrameType::Resync {
            self.erase(held)?;
            self.commit_receipt::<M, E>(store, receipt, false, audit)?;
            return Err(CoreError::Reject(FailureId::M05));
        }
        // Step 6 (M-06).
        let mut plain = match Plain::parse(ty, &bytes) {
            Ok(plain) => plain,
            Err(FailureId::M06) => {
                self.count_invalid_plaintext();
                self.erase(held)?;
                self.commit_receipt::<M, E>(store, receipt, false, audit)?;
                if receipt.staged {
                    return Err(CoreError::Reject(FailureId::M06));
                }
                return Ok(outcome);
            }
            Err(other) => return Err(CoreError::Reject(other)),
        };
        // Step 7: erase, update, commit, and only then deliver.
        let (epoch, counter) = self.position_of(held);
        self.erase(held)?;
        if let Err(error) = self.note_message::<E>(epoch, &plain) {
            let Some(id) = self.legacy_halt(&error) else {
                return Err(error);
            };
            // R7-26 (i): the receipt commit consumes the entry and stores
            // Halted; nothing else of the frame is applied.
            self.state.hot.counters.halted = true;
            self.commit_receipt::<M, E>(store, receipt, true, audit)?;
            return Err(if receipt.staged {
                CoreError::HaltedBy(HaltCause::Table(id))
            } else {
                CoreError::Reject(id)
            });
        }
        self.window.drop_kept();
        self.limiter.reset();
        self.heard_this_block = true;
        self.commit_receipt::<M, E>(store, receipt, false, audit)?;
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

    /// The receipt commit: M2's for the legacy path, `commit_and_release`
    /// for a staged one (whose snapshot is dropped once it succeeded).
    fn commit_receipt<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        receipt: &mut Receipt,
        halts: bool,
        audit: &mut dyn Audit,
    ) -> Result<(), CoreError> {
        if !receipt.staged {
            return self.legacy_commit::<M, E>(store, None, FailureId::M09);
        }
        let staged = self.stage_hot(Vec::new(), Vec::new(), halts)?;
        self.commit_and_release::<M, E>(store, staged, None, FailureId::M09, audit)?;
        receipt.before = None;
        if halts {
            self.status = SessionStatus::Halted;
        }
        Ok(())
    }

    /// `budget` is how many of the four AEAD trials of §7.4 step 4 are left
    /// after the message entries that matched the tag; `message_tried` is how
    /// many message entries of this session were tried before (M-04 count).
    fn recv_resync<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
        budget: usize,
        message_tried: usize,
        receipt: &mut Receipt,
    ) -> Result<Received, CoreError> {
        let mut tag = [0u8; 4];
        tag.copy_from_slice(&frame[1..5]);
        let mut blocks = Vec::new();
        for (held, block) in self.window.tags() {
            if held == tag && blocks.len() < budget {
                blocks.push(block);
            }
        }
        let mut outcome = Received {
            trials: message_tried,
            ..Received::default()
        };
        if blocks.is_empty() {
            if message_tried > 0 {
                // Message entries were tried and none opened: M-04.
                self.count_aead_failure();
            }
            return Ok(outcome);
        }
        let entries: Vec<Entry> = blocks
            .iter()
            .map(|block| self.window.entry(*block))
            .collect();
        let borrowed: Vec<&Entry> = entries.iter().collect();
        let trials = &mut outcome.trials;
        let opened = open_counted(&borrowed, frame, &mut || {
            *trials += 1;
            audit.event(AuditEvent::AeadTrial);
        });
        let (index, ty, bytes) = match opened {
            Ok(opened) => opened,
            Err(FailureId::M04) => {
                self.count_aead_failure();
                return Ok(outcome);
            }
            Err(FailureId::M01 | FailureId::M02 | FailureId::M03) => return Ok(outcome),
            Err(other) => return Err(CoreError::Reject(other)),
        };
        outcome.opened = true;
        if let Err(id) = source_fits(entries[index].is_resync(), ty) {
            return Err(CoreError::Reject(id));
        }
        let plain = match Plain::parse(ty, &bytes) {
            Ok(plain) => plain,
            Err(FailureId::M06) => {
                self.count_invalid_plaintext();
                return Ok(outcome);
            }
            Err(other) => return Err(CoreError::Reject(other)),
        };
        let crate::frame::Plain::Resync(fields) = plain else {
            return Ok(outcome);
        };
        let hot = &self.state.hot;
        if fields.epoch != hot.recv.epoch() || fields.block >= MAX_BLOCK {
            return Err(CoreError::Reject(FailureId::M07));
        }
        if receipt.staged {
            receipt.before = Some(self.snapshot()?);
        }
        if fields.block > self.state.hot.recv.current_block().saturating_add(1) {
            let hot = &mut self.state.hot;
            hot.recv.jump_to(fields.block, &mut hot.skipped)?;
        }
        let kind = self.window.accept(fields.block);
        self.window
            .set_receive_block(self.state.hot.recv.current_block());
        let (sending_epoch, sending_block, _) = self.state.hot.send.position();
        self.control
            .on_peer_ack(fields.ack_epoch, fields.ack_block, sending_epoch);
        self.control.note_peer_behind(
            sending_block,
            fields.ack_block,
            fields.ack_epoch == sending_epoch,
        );
        // Ruling G1: a reopened kept RESYNC is not "heard" for rule (b).
        if kind == ResyncAccept::Fresh {
            self.heard_this_block = true;
        }
        if fields.capped {
            let reply =
                kind != ResyncAccept::RetransmissionOfKept || self.limiter.allow(self.now_ms);
            if reply {
                self.control.mark_reply();
            }
        }
        if kind != ResyncAccept::RetransmissionOfKept {
            self.commit_receipt::<M, E>(store, receipt, false, audit)?;
        }
        if kind != ResyncAccept::Unknown {
            outcome.accepted = true;
            outcome.promoted = self.promote();
        }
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
        match self.role() {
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
        let hot = &self.state.hot;
        let live = hot
            .recv
            .held()
            .map(|(reference, entry)| (Held::Live(reference), entry));
        let next = self
            .next_recv
            .iter()
            .flat_map(|chain| chain.held())
            .map(|(reference, entry)| (Held::Next(reference), entry));
        let skipped = hot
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
        let recv = &self.state.hot.recv;
        match held {
            Held::Live(reference) => (recv.epoch(), recv.counter_of(reference)),
            Held::Next(reference) => match &self.next_recv {
                Some(chain) => (chain.epoch(), chain.counter_of(reference)),
                None => (recv.epoch(), 0),
            },
            Held::Skipped { epoch, counter } => (epoch, counter),
        }
    }

    /// Erase the entry that opened a frame. An entry of the other receive
    /// chain makes that chain the current one, as the ratchet expects; this is
    /// the only place the two are exchanged, and it runs after an AEAD success.
    fn erase(&mut self, held: Held) -> Result<(), CoreError> {
        let hot = &mut self.state.hot;
        match held {
            Held::Live(reference) => hot.recv.take(reference, &mut hot.skipped).map(drop),
            Held::Next(reference) => {
                let Some(next) = self.next_recv.as_mut() else {
                    return Err(CoreError::Reject(FailureId::M03));
                };
                core::mem::swap(&mut hot.recv, next);
                hot.recv.take(reference, &mut hot.skipped).map(drop)
            }
            Held::Skipped { epoch, counter } => {
                if hot.skipped.take(epoch, counter) {
                    Ok(())
                } else {
                    Err(CoreError::Reject(FailureId::M03))
                }
            }
        }
    }
}
