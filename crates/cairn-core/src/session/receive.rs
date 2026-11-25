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

use super::ratchet::RxOutcome;
use super::Session;
use crate::audit::{Audit, AuditEvent};
use crate::chain::{EntryRef, ENTRIES_PER_BLOCK};
use crate::error::{CoreError, FailureId, HaltCause};
use crate::frame::{open_counted, Entry, FrameType, Plain, FRAME_OVERHEAD, MAX_CANDIDATES};
use crate::resync;
use crate::{Dir, Role};

/// The `FailureId` a legacy (`recv`) halt reports: the M2 result of a halting
/// row (D-14 is the new API's `HaltedBy`). Ruled halts (R-06) have no M2 row;
/// the legacy ratcheted path cannot reach them (c = 2^32 - 1 needs the new
/// API's LIMIT setup), so the mapping names R-01 only as a fail-closed default.
fn halt_failure(cause: HaltCause) -> FailureId {
    match cause {
        HaltCause::Table(id) => id,
        HaltCause::Ruled(_) => FailureId::R01,
    }
}

/// A held message entry, named without borrowing it.
#[derive(Clone, Copy)]
enum Held {
    /// In the current receive chain.
    Live(EntryRef),
    /// In another receive chain (the retained chain or an ahead chain), by
    /// its index in `hot.others` (§9.1; R7-07).
    Other(usize, EntryRef),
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
    /// The §7.6 rules the receipt left owed (`RuleSet` bits): emitted by
    /// `on_frame`, kept for `take_resync` by the legacy path.
    pub(super) owed: u8,
    /// The receipt commit ended a capped period (1.5 item 2, `CapReleased`).
    pub(super) cap_released: bool,
}

/// How one receipt commits: M2's commit, or the staged commit of 1.5. A
/// staged receipt holds the hot and the cold record as they were before the
/// frame until its commit succeeded; `None` after that, so a later error
/// (M-05 after the consuming commit, a stored halt) puts nothing back.
pub(super) struct Receipt {
    pub(super) staged: bool,
    pub(super) before: Option<Zeroizing<Vec<u8>>>,
    pub(super) before_cold: Option<Zeroizing<Vec<u8>>>,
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
        if frame
            .first()
            .copied()
            .and_then(FrameType::from_code)
            .is_none()
        {
            return Ok(None);
        }
        // Step 3: every held message entry, in table order, at most four.
        audit.event(AuditEvent::TagLookup);
        self.receive::<M, E>(store, frame, audit, MAX_CANDIDATES)
            .map(|received| received.body)
    }

    /// The window's held tags (§7.4 step 3: every frame type looks them up,
    /// after the message entries), at most `limit`.
    fn window_count(&self, tag: [u8; 4], limit: usize) -> usize {
        self.window_hits(tag).len().min(limit)
    }

    /// How many held entries of this session carry `tag`: message entries,
    /// then the resync window (§7.4 step 3), at most four. Changes nothing
    /// and runs no AEAD. A halted or lost session holds none.
    pub(crate) fn candidate_count(&self, tag: [u8; 4], _ty: FrameType) -> usize {
        if self.refuses_all() {
            return 0;
        }
        let count = self.message_candidates(tag, MAX_CANDIDATES).len();
        count.saturating_add(self.window_count(tag, MAX_CANDIDATES.saturating_sub(count)))
    }

    /// Every tag of a held message entry and of the resync window, in table
    /// order (§7.4 step 3).
    pub(super) fn held_tags(&self) -> Vec<[u8; 4]> {
        let hot = &self.state.hot;
        let mut tags: Vec<[u8; 4]> = hot.recv.held().map(|(_, entry)| entry.tag()).collect();
        for other in &hot.others {
            tags.extend(other.chain.held().map(|(_, entry)| entry.tag()));
        }
        tags.extend(hot.skipped.held().map(|(_, _, entry)| entry.tag()));
        for window in &self.windows {
            tags.extend(window.tags.all().map(|(tag, _)| tag));
        }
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
        let received = self.receive_mode::<M, E>(store, frame, audit, budget, false)?;
        self.defer(received.owed);
        Ok(received)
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
            before_cold: None,
        };
        self.ensure_window();
        let result = self.receive_inner::<M, E>(store, frame, audit, budget, &mut receipt);
        if result.is_err() {
            if let Some(before) = receipt.before.take() {
                self.restore(&before);
            }
            if let Some(before_cold) = receipt.before_cold.take() {
                match crate::codec::decode_cold(&before_cold) {
                    Ok(cold) => self.state.cold = cold,
                    Err(_) => self.ram_halt = true,
                }
            }
            self.pending_cold = None;
        }
        self.ensure_window();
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
        self.pending_cold = None;
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        if frame.len() > self.profile.max_frame || frame.len() < FRAME_OVERHEAD {
            return Ok(Received::default());
        }
        let Some(ty) = frame.first().copied().and_then(FrameType::from_code) else {
            return Ok(Received::default());
        };
        let budget = budget.min(MAX_CANDIDATES);
        let Some(Ok(tag)) = frame.get(1..5).map(<[u8; 4]>::try_from) else {
            return Ok(Received::default());
        };
        let mut trials = 0usize;
        let (opened, tried) = {
            let candidates = self.message_candidates(tag, budget);
            let entries: Vec<&Entry> = candidates.iter().map(|candidate| candidate.1).collect();
            // Step 4: one AeadTrial event per AEAD-Open that is run.
            let result = open_counted(&entries, frame, &mut || {
                trials = trials.saturating_add(1);
                audit.event(AuditEvent::AeadTrial);
            });
            match result {
                Ok((index, _, bytes)) => match candidates.get(index) {
                    Some(&(held, entry)) => {
                        let digest = audit.wants_digests().then(|| entry.digest());
                        (Some((held, digest, bytes)), candidates.len())
                    }
                    None => (None, candidates.len()),
                },
                Err(_) => (None, candidates.len()),
            }
        };
        let Some((held, entry_digest, bytes)) = opened else {
            if tried < budget {
                // Resync entries come after message entries in table order and
                // share the four trials (§7.4 step 3, every frame type).
                return self.recv_window::<M, E>(
                    store,
                    frame,
                    audit,
                    budget.saturating_sub(tried),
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
            receipt.before_cold = Some(crate::codec::encode_cold(&self.state.cold)?);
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
        // Step 7: erase, the ratchet's row (1.7 step 5), the resync-receiver
        // update, commit, and only then deliver.
        let (epoch, counter) = self.position_of(held);
        // R7-07 item 2: a first frame taken under a chain of an epoch above the
        // current makes that chain current (the old one becomes retained) and
        // restarts the retention count.
        let held = match held {
            Held::Other(index, reference)
                if self
                    .state
                    .hot
                    .others
                    .get(index)
                    .is_some_and(|other| other.chain.epoch() > self.state.hot.recv.epoch()) =>
            {
                self.advance_recv_epoch(index);
                Held::Live(reference)
            }
            _ => held,
        };
        self.erase(held)?;
        if epoch == self.state.hot.recv.epoch() {
            // G12 (R7-29): k is cleared by a frame of block k or later.
            let block = counter
                .checked_div(u32::from(ENTRIES_PER_BLOCK))
                .unwrap_or(0);
            let hot = &mut self.state.hot;
            hot.recv_resync = resync::on_message_frame(&hot.recv_resync, block);
        }
        // 1.7 step 5: the ratchet row. A halt consumes the entry and stores
        // Halted; nothing else of the frame is applied (R7-26 (i)).
        let capped_before = self.capped_now();
        match self.ratchet_receive::<E>(epoch, &plain)? {
            RxOutcome::Accepted { replaced_send } => {
                // 1.5 item 2: a frame whose §9.2 effect replaces the sending
                // chain (G14, A := 0) releases the cap; the final check that
                // the call's last commit is not capped is the caller's.
                outcome.cap_released = replaced_send && capped_before;
            }
            RxOutcome::Plain => {}
            RxOutcome::Halt(cause) => {
                self.pending_cold = None;
                self.state.hot.counters.halted = true;
                self.commit_receipt::<M, E>(store, receipt, true, audit)?;
                return Err(if receipt.staged {
                    CoreError::HaltedBy(cause)
                } else {
                    CoreError::Reject(halt_failure(cause))
                });
            }
        }
        // R7-07 item 3: this accepted frame counts toward the 64 that end
        // retention (the frame that made the epoch current included).
        self.count_retained_frame();
        self.commit_receipt::<M, E>(store, receipt, false, audit)?;
        // After the receipt commit: "heard" (G1), the limiter reset by any
        // other authenticated frame (line 606), then what the frame owes.
        self.sync.heard = true;
        self.limiter.reset();
        outcome.owed = self.receipt_rules(0);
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
    pub(super) fn commit_receipt<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        receipt: &mut Receipt,
        halts: bool,
        audit: &mut dyn Audit,
    ) -> Result<(), CoreError> {
        if !receipt.staged {
            return self.legacy_commit::<M, E>(store, None, FailureId::M09);
        }
        let mut staged = self.stage_hot(Vec::new(), Vec::new(), halts)?;
        // M4b: a ratchet acceptance changed the cold record; it rides the
        // receipt commit (G13: the receipt's changes are made in one commit).
        if let Some(cold) = self.pending_cold.take() {
            staged.cold = Some(cold);
        }
        self.commit_and_release::<M, E>(store, staged, None, FailureId::M09, audit)?;
        receipt.before = None;
        receipt.before_cold = None;
        if halts {
            self.status = SessionStatus::Halted;
        }
        Ok(())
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
    pub(super) fn receive_dir(&self) -> Dir {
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
    /// block b, look-ahead; the other receive chains; skipped keys), cut at
    /// `limit`, at most the four candidates of §7.4 step 4.
    fn message_candidates(&self, tag: [u8; 4], limit: usize) -> Vec<(Held, &Entry)> {
        let hot = &self.state.hot;
        let live = hot
            .recv
            .held()
            .map(|(reference, entry)| (Held::Live(reference), entry));
        let others = hot
            .others
            .iter()
            .enumerate()
            .flat_map(|(index, other)| other.chain.held().map(move |(reference, entry)| (Held::Other(index, reference), entry)));
        let skipped = hot
            .skipped
            .held()
            .map(|(epoch, counter, entry)| (Held::Skipped { epoch, counter }, entry));
        // Tags travel in clear (§7.1); comparing them is not a secret comparison.
        live.chain(others)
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
            Held::Other(index, reference) => match self.state.hot.others.get(index) {
                Some(other) => (other.chain.epoch(), other.chain.counter_of(reference)),
                None => (recv.epoch(), 0),
            },
            Held::Skipped { epoch, counter } => (epoch, counter),
        }
    }

    /// Erase the entry that opened a frame. An entry of another receive chain
    /// is erased there; whether that chain becomes the current one is the
    /// ratchet's step 5/6 decision (1.7), applied after this. Runs after an
    /// AEAD success, before the ratchet.
    fn erase(&mut self, held: Held) -> Result<(), CoreError> {
        let hot = &mut self.state.hot;
        match held {
            Held::Live(reference) => hot.recv.take(reference, &mut hot.skipped).map(drop),
            Held::Other(index, reference) => match hot.others.get_mut(index) {
                Some(other) => other.chain.take(reference, &mut hot.skipped).map(drop),
                None => Err(CoreError::Reject(FailureId::M03)),
            },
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
