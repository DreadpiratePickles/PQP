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
        })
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
        if !self.send.entered() {
            let lease = self.send.position().1.saturating_add(1);
            self.commit::<M, E>(store, Some(lease), FailureId::M08)?;
        }
        let (epoch, block, index) = self.send.position();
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
        let frame = seal_frame(
            entry,
            &Plain::Data {
                body: body.to_vec(),
            },
        )?;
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
        let (index, ty, bytes) = match opened {
            Ok(opened) => opened,
            Err(FailureId::M01 | FailureId::M02 | FailureId::M03 | FailureId::M04) => {
                return Ok(None)
            }
            Err(other) => return Err(CoreError::Reject(other)),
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
        self.commit::<M, E>(store, None, FailureId::M09)?;
        match plain {
            Plain::Data { body } => Ok(Some(body)),
            _ => Ok(None),
        }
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
