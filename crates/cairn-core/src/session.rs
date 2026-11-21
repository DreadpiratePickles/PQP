//! Epoch-0 session: send and receive DATA over a [`cairn_store::Store`].
//!
//! A frame or a body is returned only after the commit that records it. The
//! chains themselves do not touch the store.

use alloc::vec::Vec;
use cairn_primitives::{hkdf_expand_sha256, CheckedEntropy, Entropy, SecretBytes};
use cairn_store::{Medium, SessionStatus, Store};
use zeroize::Zeroize;

use crate::audit::{Audit, AuditEvent};
use crate::chain::{RecvChain, SendChain, MAX_BLOCK};
use crate::codec::{self, decode_hot};
use crate::error::{CoreError, FailureId};
use crate::frame::{open_frame, seal_frame, source_fits, Entry, Plain, FRAME_OVERHEAD};
use crate::labels::{
    LABEL_CHAIN_I2R, LABEL_CHAIN_R2I, LABEL_RATCHET_ROOT, LABEL_RESYNC_I2R, LABEL_RESYNC_R2I,
};
use crate::profile::Profile;
use crate::ratchet::{AbsorbQueue, Ratchet, RatchetEffect, RatchetEvent, RatchetState};
use crate::resync::{self, ReplyLimiter, ResyncRule, ResyncSend, ResyncWindow};
use crate::skipped::Skipped;
use crate::{Dir, Fingerprint, Role};

pub struct SessionSeed {
    pub role: Role,
    pub s0: SecretBytes<32>,
    pub th: [u8; 32],
    pub fp_i: Fingerprint,
    pub fp_r: Fingerprint,
}

pub struct Session {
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
                SecretBytes::new(*keys.rsk_i2r.expose()),
                SecretBytes::new(*keys.rsk_r2i.expose()),
            ),
            Role::R => (
                keys.ck_r2i,
                keys.ck_i2r,
                SecretBytes::new(*keys.rsk_r2i.expose()),
                SecretBytes::new(*keys.rsk_i2r.expose()),
            ),
        };
        let session = Self {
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
        );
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
        let (hot, cold) = store.load_session(index).map_err(CoreError::Store)?;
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
            Role::I => (
                SecretBytes::new(*cold.rsk_i2r.expose()),
                SecretBytes::new(*cold.rsk_r2i.expose()),
            ),
            Role::R => (
                SecretBytes::new(*cold.rsk_r2i.expose()),
                SecretBytes::new(*cold.rsk_i2r.expose()),
            ),
        };
        let mut control = ResyncSend::new();
        control.mark_boot();
        let receive_block = parts.recv.current_block();
        Ok(Self {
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
        let s0 = SecretBytes::new(*seed.s0.expose());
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
        let epoch = self.send.position().0;
        let (block, index, enters) = self.send.next_position()?;
        if enters {
            self.commit::<M, E>(store, Some(block.saturating_add(1)), FailureId::M08)?;
        }
        let (entry, entered) = self.send.next_entry()?;
        if entered {
            audit.event(AuditEvent::BlockEntered {
                session: self.peer,
                dir: self.dir(),
                epoch,
                block,
            });
        }
        let counter = block.saturating_mul(32) + u32::from(index);
        let plain = if let Some((pk, absorb)) = plain_rk {
            Plain::DataRk {
                ratchet_pk: pk,
                absorb,
                body: body.to_vec(),
            }
        } else {
            Plain::Data {
                body: body.to_vec(),
            }
        };
        let frame = seal_frame(entry, &plain)?;
        self.commit::<M, E>(store, None, FailureId::M08)?;
        let _ = counter;
        Ok(frame)
    }

    pub fn recv<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
        _reseed: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        if frame.len() > self.profile.max_frame || frame.len() < FRAME_OVERHEAD {
            return Ok(None);
        }
        audit.event(AuditEvent::TagLookup);
        if frame[0] == 0x05 {
            return self.recv_resync::<M, E>(store, frame, audit);
        }
        let mut tag = [0u8; 4];
        tag.copy_from_slice(&frame[1..5]);
        let mut tried_next = false;
        let (index, ty, bytes, refs) = loop {
            let mut refs = Vec::new();
            for (held, reference) in self.recv.tags() {
                if held == tag {
                    refs.push(reference);
                }
            }
            let opened = {
                let mut borrowed = Vec::new();
                for reference in &refs {
                    if let Some(entry) = self.recv.peek(*reference) {
                        borrowed.push(entry);
                    }
                }
                for _ in borrowed.iter().take(4) {
                    audit.event(AuditEvent::AeadTrial);
                }
                open_frame(&borrowed, frame)
            };
            match opened {
                Ok(opened) => break (opened.0, opened.1, opened.2, refs),
                Err(FailureId::M03) if !tried_next && self.next_recv.is_some() => {
                    let mut next = self.next_recv.take().unwrap();
                    core::mem::swap(&mut self.recv, &mut next);
                    self.next_recv = Some(next);
                    tried_next = true;
                }
                Err(FailureId::M01 | FailureId::M02 | FailureId::M03 | FailureId::M04) => {
                    return Ok(None)
                }
                Err(other) => return Err(CoreError::Reject(other)),
            }
        };
        let reference = refs[index];
        if let Err(id) = source_fits(false, ty) {
            let _ = self.recv.take(reference, &mut self.skipped);
            self.commit::<M, E>(store, None, FailureId::M09)?;
            return Err(CoreError::Reject(id));
        }
        let plain = match Plain::parse(ty, &bytes) {
            Ok(plain) => plain,
            Err(FailureId::M06) => {
                let _ = self.recv.take(reference, &mut self.skipped);
                self.commit::<M, E>(store, None, FailureId::M09)?;
                return Ok(None);
            }
            Err(other) => return Err(CoreError::Reject(other)),
        };
        let _ = self.recv.take(reference, &mut self.skipped)?;
        self.window.drop_kept();
        self.limiter.reset();
        self.heard_this_block = true;
        let opened_epoch = self.recv.epoch();
        self.note_message::<E>(opened_epoch, &plain)?;
        self.commit::<M, E>(store, None, FailureId::M09)?;
        match plain {
            Plain::Data { body } | Plain::DataRk { body, .. } => Ok(Some(body)),
            _ => Ok(None),
        }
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

    fn recv_resync<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        audit: &mut dyn Audit,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        let mut tag = [0u8; 4];
        tag.copy_from_slice(&frame[1..5]);
        let mut blocks = Vec::new();
        for (held, block) in self.window.tags() {
            if held == tag && blocks.len() < 4 {
                blocks.push(block);
            }
        }
        if blocks.is_empty() {
            return Ok(None);
        }
        for _ in &blocks {
            audit.event(AuditEvent::AeadTrial);
        }
        let entries: Vec<Entry> = blocks
            .iter()
            .map(|block| self.window.entry(*block))
            .collect();
        let borrowed: Vec<&Entry> = entries.iter().collect();
        let (index, ty, bytes) = match open_frame(&borrowed, frame) {
            Ok(opened) => opened,
            Err(FailureId::M01 | FailureId::M02 | FailureId::M03 | FailureId::M04) => {
                return Ok(None)
            }
            Err(other) => return Err(CoreError::Reject(other)),
        };
        if let Err(id) = source_fits(entries[index].is_resync(), ty) {
            return Err(CoreError::Reject(id));
        }
        let plain = match Plain::parse(ty, &bytes) {
            Ok(plain) => plain,
            Err(FailureId::M06) => return Ok(None),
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

struct EpochKeys {
    rk: SecretBytes<32>,
    ck_i2r: SecretBytes<32>,
    ck_r2i: SecretBytes<32>,
    rsk_i2r: SecretBytes<32>,
    rsk_r2i: SecretBytes<32>,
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
