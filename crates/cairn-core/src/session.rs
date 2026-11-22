//! Epoch-0 session: send and receive DATA over a [`cairn_store::Store`].
//!
//! A frame or a body is returned only after the commit that records it. The
//! chains themselves do not touch the store.
//!
//! F0 skeleton (plan 2026-11-21, 1.6.4): the new public API (`establish_full`,
//! `load`, `send_message`, `on_frame`, `on_slot`, `poll`, `request_healing`,
//! `view`, `tags`, `encode_state`) is declared below with `NotImplemented`
//! bodies or documented placeholders; F0 Stage D rewrites this file over
//! `SessionState` and `commit_and_release`. The M2 code here reaches the moved
//! resync and ratchet types through `resync::legacy` and `ratchet::legacy`.

use alloc::vec::Vec;
use cairn_primitives::hash::sha256;
use cairn_primitives::{hkdf_expand_sha256, CheckedEntropy, Entropy, SecretBytes};
use cairn_store::{Medium, SessionStatus, Store};
use zeroize::{Zeroize, Zeroizing};

use crate::audit::{Audit, AuditEvent};
use crate::braid::BraidState;
use crate::chain::{counter_at, RecvChain, SendChain, MAX_BLOCK};
use crate::codec::{self, decode_hot};
use crate::error::{CoreError, FailureId};
use crate::frame::{
    open_counted, seal_frame, seal_with, source_fits, Entry, FrameType, Plain, FRAME_OVERHEAD,
    MAX_CANDIDATES,
};
use crate::labels::{
    LABEL_CHAIN_I2R, LABEL_CHAIN_R2I, LABEL_RATCHET_ROOT, LABEL_RESYNC_I2R, LABEL_RESYNC_R2I,
};
use crate::profile::Profile;
use crate::ratchet::legacy::{Ratchet, RatchetEffect, RatchetEvent};
use crate::ratchet::{AbsorbQueue, RatchetState};
use crate::resync::legacy::{ResyncSend, ResyncWindow};
use crate::resync::{self, ReplyLimiter, ResyncRule};
use crate::skipped::Skipped;
use crate::{Dir, Fingerprint, Role};

mod commit;
mod compose;
mod notice;
mod receive;
mod send;
mod state;

pub use notice::{Body, Notice, Released, ShowError};
pub use state::{
    ChainRole, ColdState, HotState, OtherRecvChain, ProposedChain, SessionCounters, SessionState,
};

pub struct SessionSeed {
    pub role: Role,
    pub s0: SecretBytes<32>,
    pub th: [u8; 32],
    pub fp_i: Fingerprint,
    pub fp_r: Fingerprint,
}

/// The per-contact counters §13 calls "count": shown in diagnostics, kept in
/// RAM only, and never part of a decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Diagnostics {
    /// M-04: frames whose tag matched a held entry and which no candidate opened.
    pub aead_failures: u32,
    /// M-06: authentic frames whose plaintext was invalid for their type.
    pub invalid_plaintexts: u32,
}

pub struct Session {
    diagnostics: Diagnostics,
    role: Role,
    profile: Profile,
    index: u8,
    status: SessionStatus,
    send: SendChain,
    recv: RecvChain,
    skipped: Skipped,
    /// Peer fingerprint, used as the audit session id.
    peer: Fingerprint,
    /// Resync key for frames this party sends.
    send_rsk: SecretBytes<32>,
    control: ResyncSend,
    window: ResyncWindow,
    limiter: ReplyLimiter,
    heard_this_block: bool,
    now_ms: u64,
    ratchet: Option<Ratchet>,
    absorb: AbsorbQueue,
    next_recv: Option<RecvChain>,
    next_send: Option<SecretBytes<32>>,
}

impl Session {
    pub fn establish<M: Medium, E: Entropy>(
        store: &mut Store<M>,
        index: u8,
        peer: Fingerprint,
        seed: SessionSeed,
        profile: Profile,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<Self, CoreError> {
        let keys = epoch_keys(seed.s0)?;
        let (send_key, recv_key, send_rsk, recv_rsk) = match seed.role {
            Role::I => (
                keys.ck_i2r,
                keys.ck_r2i,
                copy_secret(&keys.rsk_i2r),
                copy_secret(&keys.rsk_r2i),
            ),
            Role::R => (
                keys.ck_r2i,
                keys.ck_i2r,
                copy_secret(&keys.rsk_r2i),
                copy_secret(&keys.rsk_i2r),
            ),
        };
        let session = Self {
            diagnostics: Diagnostics::default(),
            role: seed.role,
            profile,
            index,
            status: SessionStatus::Paired,
            send: SendChain::new(0, send_key),
            recv: RecvChain::new(0, recv_key)?,
            skipped: Skipped::new(),
            peer,
            send_rsk,
            control: ResyncSend::new(),
            window: ResyncWindow::new(0, recv_rsk),
            limiter: ReplyLimiter::new(),
            heard_this_block: false,
            now_ms: 0,
            ratchet: None,
            absorb: AbsorbQueue::new(),
            next_recv: None,
            next_send: None,
        };
        let hot = codec::encode_hot(&session.send, &session.recv, &session.skipped, None)?;
        let cold = codec::encode_cold(
            seed.role,
            &seed.th,
            &seed.fp_i,
            &seed.fp_r,
            &keys.rk,
            &keys.rsk_i2r,
            &keys.rsk_r2i,
        )?;
        store
            .create_session(index, peer, SessionStatus::Paired, &hot, &cold, rng)
            .map_err(CoreError::Store)?;
        Ok(session)
    }

    pub fn reload<M: Medium>(
        store: &Store<M>,
        index: u8,
        profile: Profile,
    ) -> Result<Self, CoreError> {
        // Both plaintexts hold keys: they are wiped when this function returns.
        let (hot, cold) = store.load_session(index).map_err(CoreError::Store)?;
        let (hot, cold) = (Zeroizing::new(hot), Zeroizing::new(cold));
        let cold = codec::decode_cold(&cold)?;
        let mut parts = decode_hot(&hot)?;
        while parts.send.position().1 < parts.send.send_lease() {
            parts.send.skip_to_next_block()?;
        }
        let peer = match cold.role {
            Role::I => cold.fp_r,
            Role::R => cold.fp_i,
        };
        let (send_rsk, recv_rsk) = match cold.role {
            Role::I => (cold.rsk_i2r, cold.rsk_r2i),
            Role::R => (cold.rsk_r2i, cold.rsk_i2r),
        };
        let mut control = ResyncSend::new();
        control.mark_boot();
        let receive_block = parts.recv.current_block();
        Ok(Self {
            diagnostics: Diagnostics::default(),
            role: cold.role,
            profile,
            index,
            status: store.table().entries[usize::from(index)]
                .map(|(_, status)| status)
                .unwrap_or(SessionStatus::Paired),
            send: parts.send,
            recv: parts.recv,
            skipped: parts.skipped,
            peer,
            send_rsk,
            window: ResyncWindow::new(receive_block, recv_rsk),
            control,
            limiter: ReplyLimiter::new(),
            heard_this_block: false,
            now_ms: 0,
            ratchet: None,
            absorb: AbsorbQueue::new(),
            next_recv: None,
            next_send: None,
        })
    }

    /// Epoch 0 with the classical ratchet. `x0_secret` is set only for R.
    #[allow(clippy::too_many_arguments)]
    pub fn establish_ratcheted<M: Medium, E: Entropy>(
        store: &mut Store<M>,
        index: u8,
        peer: Fingerprint,
        seed: SessionSeed,
        profile: Profile,
        rng: &mut CheckedEntropy<E>,
        x0_public: [u8; 32],
        x0_secret: Option<SecretBytes<32>>,
    ) -> Result<Self, CoreError> {
        let s0 = copy_secret(&seed.s0);
        let role = seed.role;
        let fp_i = seed.fp_i;
        let fp_r = seed.fp_r;
        let th = seed.th;
        let mut session = Self::establish(store, index, peer, seed, profile, rng)?;
        session.ratchet = Some(Ratchet::start(
            role, s0, x0_secret, x0_public, fp_i, fp_r, th,
        )?);
        Ok(session)
    }

    /// Monotonic time for the reply limiter only. A repeated, earlier or wrapped value grants no extra reply.
    pub fn tick(&mut self, monotonic_ms: u64) {
        self.now_ms = monotonic_ms;
    }

    /// The M-04 and M-06 counts of this contact since the session was loaded.
    pub fn diagnostics(&self) -> Diagnostics {
        self.diagnostics
    }

    pub fn set_status(&mut self, status: SessionStatus) {
        self.status = status;
    }

    pub fn expands(&self) -> u64 {
        self.send.expands() + self.recv.expands()
    }

    /// A RESYNC the rules require, committed before it is returned.
    /// `Session::send` is unchanged so an epoch-0 DATA send stays a DATA frame.
    /// The node calls this first.
    pub fn take_resync<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        _audit: &mut dyn Audit,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        match self.status {
            SessionStatus::Halted | SessionStatus::Lost => return Err(CoreError::Halted),
            SessionStatus::Pending => return Err(CoreError::Pending),
            SessionStatus::Paired => {}
        }
        let at_start = !self.send.entered();
        let rule = self
            .control
            .due(at_start, self.heard_this_block, self.recv.current_block());
        let Some(rule) = rule else {
            if self.control.is_capped() {
                return Ok(self.control.retransmit().map(|frame| frame.to_vec()));
            }
            return Ok(None);
        };
        let announce = resync::block_to_announce(self.send.position().1, at_start);
        while self.send.position().1 < announce {
            self.send.skip_to_next_block()?;
            self.heard_this_block = false;
        }
        let fresh_headroom = self.control.is_capped()
            && matches!(
                rule,
                ResyncRule::Capped | ResyncRule::Reply | ResyncRule::ReportStale
            );
        if !self.control.may_enter(announce, fresh_headroom) {
            return Err(CoreError::Reject(FailureId::M10));
        }
        if !self.send.entered() {
            let lease = announce.saturating_add(1);
            self.commit::<M, E>(store, Some(lease), FailureId::M08)?;
        }
        let epoch = self.send.position().0;
        let plain = Plain::Resync(crate::frame::ResyncFields {
            epoch,
            block: announce,
            ack_epoch: self.recv.epoch(),
            ack_block: self.recv.current_block(),
            capped: self.control.flag_byte() == 1,
        });
        let entry = resync::resync_entry(&self.send_rsk, announce);
        let frame = seal_frame(entry, &plain)?;
        self.control
            .note_sent(rule, self.recv.current_block(), frame.clone());
        self.commit::<M, E>(store, None, FailureId::M08)?;
        Ok(Some(frame))
    }

    pub fn send<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        body: &[u8],
        audit: &mut dyn Audit,
        _reseed: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Vec<u8>, CoreError> {
        match self.status {
            SessionStatus::Halted | SessionStatus::Lost => return Err(CoreError::Halted),
            SessionStatus::Pending => return Err(CoreError::Pending),
            SessionStatus::Paired => {}
        }
        if body.is_empty() {
            return Err(CoreError::BodyEmpty);
        }
        if body.len() + FRAME_OVERHEAD > self.profile.max_frame {
            return Err(CoreError::BodyTooLong);
        }
        let proposal = self.proposal_due();
        if proposal && body.len() + FRAME_OVERHEAD + 33 > self.profile.max_frame {
            return Err(CoreError::BodyTooLong);
        }
        // §7.3 step 1, M-10: the counter limit and the send cap of §7.6 are
        // checked before anything changes, in RAM or in the store.
        let (block, _, enters) = self.send.next_position()?;
        if enters && !self.control.may_enter(block, false) {
            return Err(CoreError::Capped);
        }
        let mut plain_rk: Option<([u8; 32], bool)> = None;
        if self.ratchet.is_some() {
            let mut ratchet = self.ratchet.take().unwrap();
            let effects = ratchet.on_event(RatchetEvent::Send, &mut self.absorb, _reseed)?;
            self.ratchet = Some(ratchet);
            self.apply_ratchet(effects, &mut plain_rk)?;
        }
        // §7.3 step 2: the lease of the block about to be entered is in the
        // store before the block is derived, for every block and not only the first.
        let dir = self.dir();
        let epoch = self.send.position().0;
        let (block, index, enters) = self.send.next_position()?;
        if enters {
            self.commit::<M, E>(store, Some(block.saturating_add(1)), FailureId::M08)?;
        }
        // §7.3 steps 3 and 4: the entry seals the frame where it lies, is
        // erased there, and the commit comes before the frame is handed back.
        let (frame, entry_digest) = {
            let (entry, entered) = self.send.front()?;
            if entered {
                audit.event(AuditEvent::BlockEntered {
                    session: self.peer,
                    dir,
                    epoch,
                    block,
                });
            }
            let frame = match plain_rk {
                Some((ratchet_pk, absorb)) => {
                    // DATA_RK plaintext: ratchet_pk, absorb, body (§7.1).
                    let mut plaintext = Zeroizing::new(Vec::with_capacity(33 + body.len()));
                    plaintext.extend_from_slice(&ratchet_pk);
                    plaintext.push(u8::from(absorb));
                    plaintext.extend_from_slice(body);
                    seal_with(entry, FrameType::DataRk, &plaintext)?
                }
                None => seal_with(entry, FrameType::Data, body)?,
            };
            (frame, audit.wants_digests().then(|| entry.digest()))
        };
        self.send.erase_front();
        if let Some(entry_digest) = entry_digest {
            audit.event(AuditEvent::Sealed {
                session: self.peer,
                dir,
                epoch,
                counter: counter_at(block, index),
                resync: false,
                entry_digest,
                frame_digest: sha256(&[&frame]),
            });
        }
        self.commit::<M, E>(store, None, FailureId::M08)?;
        Ok(frame)
    }

    fn proposal_due(&self) -> bool {
        let Some(ratchet) = &self.ratchet else {
            return false;
        };
        ratchet.state() == RatchetState::Proposing
            || (ratchet.state() == RatchetState::Turn && ratchet.proposal_due(&self.absorb))
    }

    fn apply_ratchet(
        &mut self,
        effects: Vec<RatchetEffect>,
        plain_rk: &mut Option<([u8; 32], bool)>,
    ) -> Result<(), CoreError> {
        for effect in effects {
            match effect {
                RatchetEffect::SendData { .. } => {}
                RatchetEffect::SendProposal { x, absorb, .. } => *plain_rk = Some((x, absorb)),
                RatchetEffect::NewEpoch(keys, epoch) => self.install_epoch(keys, epoch)?,
                RatchetEffect::Deliver => {}
                RatchetEffect::Halt(id) => {
                    self.status = SessionStatus::Halted;
                    return Err(CoreError::Reject(id));
                }
                RatchetEffect::Refuse => {}
            }
        }
        Ok(())
    }

    fn install_epoch(
        &mut self,
        keys: crate::ratchet::EpochKeys,
        epoch: u32,
    ) -> Result<(), CoreError> {
        let (send_key, recv_key, send_rsk) = match self.role {
            Role::I => (keys.ck_i2r, keys.ck_r2i, keys.rsk_i2r),
            Role::R => (keys.ck_r2i, keys.ck_i2r, keys.rsk_r2i),
        };
        self.send_rsk = send_rsk;
        if self
            .ratchet
            .as_ref()
            .is_some_and(|ratchet| ratchet.sending_epoch() == epoch)
        {
            self.send = SendChain::new(epoch, send_key);
            self.next_recv = Some(RecvChain::new(epoch, recv_key)?);
        } else {
            self.next_send = Some(send_key);
            self.next_recv = Some(RecvChain::new(epoch, recv_key)?);
        }
        Ok(())
    }

    fn note_message<E: Entropy>(&mut self, epoch: u32, plain: &Plain) -> Result<(), CoreError> {
        let Some(mut ratchet) = self.ratchet.take() else {
            return Ok(());
        };
        let effects = match plain {
            Plain::DataRk {
                ratchet_pk, absorb, ..
            } => ratchet.on_event::<E>(
                RatchetEvent::RxProposal {
                    epoch,
                    x: ratchet_pk,
                    absorb: *absorb,
                },
                &mut self.absorb,
                None,
            )?,
            _ => ratchet.on_event::<E>(RatchetEvent::RxData { epoch }, &mut self.absorb, None)?,
        };
        self.ratchet = Some(ratchet);
        self.apply_ratchet(effects, &mut None)?;
        if self
            .ratchet
            .as_ref()
            .is_some_and(|ratchet| ratchet.sending_epoch() == epoch)
        {
            if let Some(key) = self.next_send.take() {
                self.send = SendChain::new(epoch, key);
            }
            if self
                .next_recv
                .as_ref()
                .is_some_and(|chain| chain.epoch() == epoch)
            {
                if let Some(chain) = self.next_recv.take() {
                    self.recv = chain;
                }
            } else if self.recv.epoch() == epoch {
                self.next_recv = None;
            }
        }
        if self
            .ratchet
            .as_ref()
            .is_some_and(|ratchet| ratchet.state() == RatchetState::Halted)
        {
            self.status = SessionStatus::Halted;
        }
        Ok(())
    }

    /// `budget` is how many of the four AEAD trials of §7.4 step 4 are left
    /// after the message entries that matched the tag.
    fn recv_resync<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
        budget: usize,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        let mut tag = [0u8; 4];
        tag.copy_from_slice(&frame[1..5]);
        let mut blocks = Vec::new();
        for (held, block) in self.window.tags() {
            if held == tag && blocks.len() < budget {
                blocks.push(block);
            }
        }
        if blocks.is_empty() {
            if budget < MAX_CANDIDATES {
                // Message entries were tried and none opened: M-04.
                self.count_aead_failure();
            }
            return Ok(None);
        }
        let entries: Vec<Entry> = blocks
            .iter()
            .map(|block| self.window.entry(*block))
            .collect();
        let borrowed: Vec<&Entry> = entries.iter().collect();
        let opened = open_counted(&borrowed, frame, &mut || {
            audit.event(AuditEvent::AeadTrial);
        });
        let (index, ty, bytes) = match opened {
            Ok(opened) => opened,
            Err(FailureId::M04) => {
                self.count_aead_failure();
                return Ok(None);
            }
            Err(FailureId::M01 | FailureId::M02 | FailureId::M03) => return Ok(None),
            Err(other) => return Err(CoreError::Reject(other)),
        };
        if let Err(id) = source_fits(entries[index].is_resync(), ty) {
            return Err(CoreError::Reject(id));
        }
        let plain = match Plain::parse(ty, &bytes) {
            Ok(plain) => plain,
            Err(FailureId::M06) => {
                self.count_invalid_plaintext();
                return Ok(None);
            }
            Err(other) => return Err(CoreError::Reject(other)),
        };
        let crate::frame::Plain::Resync(fields) = plain else {
            return Ok(None);
        };
        if fields.epoch != self.recv.epoch() || fields.block >= MAX_BLOCK {
            return Err(CoreError::Reject(FailureId::M07));
        }
        if fields.block > self.recv.current_block().saturating_add(1) {
            self.recv.jump_to(fields.block, &mut self.skipped)?;
        }
        let kind = self.window.accept(fields.block);
        self.window.set_receive_block(self.recv.current_block());
        let sending_epoch = self.send.position().0;
        self.control
            .on_peer_ack(fields.ack_epoch, fields.ack_block, sending_epoch);
        self.control.note_peer_behind(
            self.send.position().1,
            fields.ack_block,
            fields.ack_epoch == sending_epoch,
        );
        self.heard_this_block = true;
        if fields.capped {
            let reply = kind != crate::resync::ResyncAccept::RetransmissionOfKept
                || self.limiter.allow(self.now_ms);
            if reply {
                self.control.mark_reply();
            }
        }
        if kind != crate::resync::ResyncAccept::RetransmissionOfKept {
            self.commit::<M, E>(store, None, FailureId::M09)?;
        }
        Ok(None)
    }

    fn dir(&self) -> Dir {
        match self.role {
            Role::I => Dir::I2R,
            Role::R => Dir::R2I,
        }
    }

    fn commit<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        lease: Option<u32>,
        on_medium: FailureId,
    ) -> Result<(), CoreError> {
        let hot = codec::encode_hot(&self.send, &self.recv, &self.skipped, lease)?;
        store
            .commit_session::<E>(self.index, &hot, None, None)
            .map_err(|error| match error {
                cairn_store::StoreError::Medium(_) => CoreError::Reject(on_medium),
                other => CoreError::Store(other),
            })
    }
}

/// Everything pairing hands to `Session::establish_full` (1.6.4).
pub struct FullSeed {
    pub role: Role,
    pub s0: SecretBytes<32>,
    pub th: [u8; 32],
    pub fp_i: Fingerprint,
    pub fp_r: Fingerprint,
    pub x0_public: [u8; 32],
    /// R only.
    pub x0_secret: Option<SecretBytes<32>>,
    pub b_init: SecretBytes<32>,
}

/// How a conformance test or the node reads a session's state (1.6.4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SessionView {
    pub halted: bool,
    /// Authoritative cap level (R7-37): `send_lease >= A + 240`, from stored state.
    pub capped: bool,
    /// Authoritative LIMIT refusal level (R7-33), from stored state: true iff a
    /// SEND now would be refused for LIMIT, that is, the next message entry is
    /// at or past block 2^19 - 1 and either the ratchet is Wait, or no entry of
    /// block 2^19 - 1 remains; false in Turn and in Proposing while entries of
    /// that block remain, where a SEND is the proposal or repeats it.
    pub limit: bool,
    pub ratchet: Option<RatchetState>,
    pub cs: u32,
    pub braid: Option<(BraidState, u64)>,
    /// The absorb queue, not messages.
    pub queue_len: u8,
}

/// The new public API of 1.6.4. Skeleton: F0 Stage D fills `establish_full`,
/// `load`, `send_message`, `on_frame` (epoch-0 traffic), `encode_state`,
/// `view` and `tags`; M3 to M5 fill `on_slot`, `poll` and `request_healing`.
impl Session {
    #[allow(clippy::too_many_arguments)]
    pub fn establish_full<M: Medium, E: Entropy>(
        _store: &mut Store<M>,
        _index: u8,
        _peer: Fingerprint,
        _seed: FullSeed,
        _profile: Profile,
        _busy_mesh: bool,
        _rng: &mut CheckedEntropy<E>,
    ) -> Result<Session, CoreError> {
        Err(CoreError::NotImplemented)
    }

    /// F0: seals nothing; `CappedAtLoad`, `HaltedAtLoad`. M3: G8 boot RESYNC.
    /// Refuses an out-of-service index alone (1.4a). `rng` is never drawn from
    /// by an ordinary commit; it gives `E` a value (Section 8 item 2).
    pub fn load<M: Medium, E: Entropy>(
        _store: &mut Store<M>,
        _index: u8,
        _profile: Profile,
        _busy_mesh: bool,
        _audit: &mut dyn Audit,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<(Session, Released), CoreError> {
        Err(CoreError::NotImplemented)
    }

    pub fn send_message<M: Medium, E: Entropy>(
        &mut self,
        _store: &mut Store<M>,
        _body: &[u8],
        _monotonic_ms: u64,
        _audit: &mut dyn Audit,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Released, CoreError> {
        Err(CoreError::NotImplemented)
    }

    pub fn on_frame<M: Medium, E: Entropy>(
        &mut self,
        _store: &mut Store<M>,
        _frame: &[u8],
        _monotonic_ms: u64,
        _audit: &mut dyn Audit,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Released, CoreError> {
        Err(CoreError::NotImplemented)
    }

    pub fn on_slot<M: Medium, E: Entropy>(
        &mut self,
        _store: &mut Store<M>,
        _monotonic_ms: u64,
        _audit: &mut dyn Audit,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Released, CoreError> {
        Err(CoreError::NotImplemented)
    }

    /// Owed RESYNCs, capped retransmission.
    pub fn poll<M: Medium, E: Entropy>(
        &mut self,
        _store: &mut Store<M>,
        _monotonic_ms: u64,
        _audit: &mut dyn Audit,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Released, CoreError> {
        Err(CoreError::NotImplemented)
    }

    /// RAM DUE (R7-16). Placeholder until M5: does nothing.
    pub fn request_healing(&mut self) {}

    /// Placeholder until F0 Stage D: every level false, no ratchet, no Braid,
    /// `cs` 0, `queue_len` 0, whatever the session holds.
    pub fn view(&self) -> SessionView {
        SessionView {
            halted: false,
            capped: false,
            limit: false,
            ratchet: None,
            cs: 0,
            braid: None,
            queue_len: 0,
        }
    }

    /// Empty when halted or lost (R7-26 (iv)). Placeholder until F0 Stage D:
    /// always empty.
    pub fn tags(&self) -> Vec<[u8; 4]> {
        Vec::new()
    }

    /// The records the store must hold now.
    pub fn encode_state(&self) -> Result<codec::Records, CoreError> {
        Err(CoreError::NotImplemented)
    }
}

/// Conformance hooks (plan 2026-11-21, 4.1; Q-7). Enabling the feature from
/// `conformance/Cargo.toml` is parked for the owner.
#[cfg(feature = "test-hooks")]
impl Session {
    /// Conformance only; never enabled by a product crate.
    /// R7-26 (ii): a halt that no frame caused, through `halt_commit`.
    pub fn test_halt_now<M: Medium>(
        &mut self,
        _store: &mut Store<M>,
        _cause: crate::error::HaltCause,
    ) -> Result<(), CoreError> {
        Err(CoreError::NotImplemented)
    }

    /// Conformance only; never enabled by a product crate.
    /// R7-16: place a key in the absorb queue through a normal commit (no input reaches a third key).
    pub fn test_push_queued_key<M: Medium>(
        &mut self,
        _store: &mut Store<M>,
        _epoch: u64,
        _key: [u8; 32],
        _confirmed: bool,
    ) -> Result<(), CoreError> {
        Err(CoreError::NotImplemented)
    }
}

struct EpochKeys {
    rk: SecretBytes<32>,
    ck_i2r: SecretBytes<32>,
    ck_r2i: SecretBytes<32>,
    rsk_i2r: SecretBytes<32>,
    rsk_r2i: SecretBytes<32>,
}

/// A second copy of a secret, made without leaving the bytes in a temporary.
fn copy_secret(secret: &SecretBytes<32>) -> SecretBytes<32> {
    let mut bytes = *secret.expose();
    let copy = SecretBytes::new(bytes);
    bytes.zeroize();
    copy
}

fn expand_label(secret: &SecretBytes<32>, label: &str) -> Result<SecretBytes<32>, CoreError> {
    let mut out = [0u8; 32];
    hkdf_expand_sha256(secret, label.as_bytes(), &mut out).map_err(CoreError::Prim)?;
    let key = SecretBytes::new(out);
    out.zeroize();
    Ok(key)
}

fn epoch_keys(s0: SecretBytes<32>) -> Result<EpochKeys, CoreError> {
    let keys = EpochKeys {
        rk: expand_label(&s0, LABEL_RATCHET_ROOT)?,
        ck_i2r: expand_label(&s0, LABEL_CHAIN_I2R)?,
        ck_r2i: expand_label(&s0, LABEL_CHAIN_R2I)?,
        rsk_i2r: expand_label(&s0, LABEL_RESYNC_I2R)?,
        rsk_r2i: expand_label(&s0, LABEL_RESYNC_R2I)?,
    };
    drop(s0);
    Ok(keys)
}
