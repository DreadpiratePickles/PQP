//! A session over a [`cairn_store::Store`] (plan 2026-11-21, 1.1, 1.5, 1.6.4).
//!
//! Every session holds one persisted [`SessionState`], encoded by the
//! version-2 codec into the hot and the cold record, and RAM rebuilt at load.
//! A frame or a body is returned only after the commit that records it. The
//! chains themselves do not touch the store; `session/commit.rs` is the only
//! file of this module that calls it (D-1).
//!
//! Two families of entry points share the state:
//!
//! - the new API of 1.6.4 (`establish_full`, `load`, `send_message`,
//!   `on_frame`, `view`, `tags`, `encode_state`): one commit per call through
//!   `commit_and_release`; on any failure `encode_state()` is what it was
//!   before the call (1.5). F0 changes the state in place after taking a
//!   zeroizing copy of the encoded hot record and decodes that copy back on
//!   failure (decision of 2026-11-23 in `stages/00_design/output/decisions.md`);
//! - the legacy adapters of 1.9 (`establish`, `establish_ratcheted`, `reload`,
//!   `send`, `recv`, `take_resync`), which keep M2's commits and RAM (the
//!   resync and ratchet types moved to `resync_legacy` and `ratchet_legacy`)
//!   until M3 and M4 replace them. A legacy session's version-2 resync fields
//!   keep their initial values; its resync state stays in RAM, as in M2.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use cairn_primitives::hash::sha256;
use cairn_primitives::{hkdf_expand_sha256, CheckedEntropy, Entropy, SecretBytes};
use cairn_store::{Medium, SessionStatus, Store, StoreError};
use zeroize::{Zeroize, Zeroizing};

use crate::audit::{Audit, AuditEvent};
use crate::braid::{self, BraidCold, BraidHot};
use crate::chain::{counter_at, RecvChain, SendChain, MAX_BLOCK};
use crate::codec;
use crate::error::{CoreError, FailureId, HaltCause};
use crate::frame::{seal_frame, seal_with, FrameType, Plain, FRAME_OVERHEAD};
use crate::labels::{
    LABEL_CHAIN_I2R, LABEL_CHAIN_R2I, LABEL_RATCHET_ROOT, LABEL_RESYNC_I2R, LABEL_RESYNC_R2I,
};
use crate::profile::Profile;
use crate::ratchet::{AbsorbQueue, OwnSecret, RatchetCold, RatchetState};
use crate::resync::{self, RecvResync, ReplyLimiter, ResyncRule, SendResync};
use crate::skipped::Skipped;
use crate::{Dir, Fingerprint, Role};
use commit::{CreateHow, Staged, StateDelta};
use ram::RamDelta;
use ratchet_legacy::{Ratchet, RatchetEffect, RatchetEvent};
use resync_legacy::{ResyncSend, ResyncWindow, USER_AHEAD};

/// M2's ratchet types (B4), declared here so that M4 deletes them without
/// touching the protected `ratchet.rs`.
#[path = "ratchet/legacy.rs"]
#[allow(dead_code)] // moved verbatim (B4): items retired tests used, until M4
pub(crate) mod ratchet_legacy;
/// M2's resync types (plan 2026-11-21, 1.6 "The legacy move", B4), declared
/// here so that M3 deletes them without touching the protected `resync.rs`.
#[path = "resync/legacy.rs"]
#[allow(dead_code)] // moved verbatim (B4): items retired tests used, until M3
pub(crate) mod resync_legacy;

mod commit;
mod compose;
mod notice;
mod ram;
mod receive;
mod send;
mod state;

pub use notice::{Body, Notice, Released, ShowError};
pub use state::{
    ChainRole, ColdState, FullSeed, HotState, OtherRecvChain, ProposedChain, SessionCounters,
    SessionState, SessionView,
};

/// §7.1 "DATA_RK plaintext": `ratchet_pk` (32) and `absorb` (1) before the
/// body. R7-11 (D-16): every body is limited as if it were sent in DATA_RK.
const DATA_RK_FIXED: usize = 32 + 1;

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
    profile: Profile,
    index: u8,
    status: SessionStatus,
    /// Peer fingerprint, used as the audit session id.
    peer: Fingerprint,
    /// What the store holds after the last successful commit (1.1). Boxed:
    /// the cold Braid slots make it several kilobytes.
    state: Box<SessionState>,
    /// R7-26 (iii): a halting commit failed; the session is halted in RAM.
    ram_halt: bool,
    // Legacy RAM (M2), until M3 and M4.
    control: ResyncSend,
    window: ResyncWindow,
    limiter: ReplyLimiter,
    heard_this_block: bool,
    now_ms: u64,
    ratchet: Option<Ratchet>,
    absorb: AbsorbQueue,
    next_recv: Option<RecvChain>,
    next_send: Option<SecretBytes<32>>,
    /// `(epoch, block)` of the last RESYNC sealed, RAM only. A block whose
    /// resync entry was used is not a block start for a second RESYNC (§7.6:
    /// "Each resync entry is therefore used for at most one plaintext").
    resync_sent: Option<(u32, u32)>,
}

/// How a new session's records enter the store.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(not(feature = "pairing"), allow(dead_code))]
pub(crate) enum CreateAs {
    /// No row lists the peer (`Store::create_session`).
    Fresh,
    /// R, replacing: a Pending row beside the old one, which stays until
    /// promotion (`Store::create_pending_beside`).
    Beside,
    /// I, replacing at Done: the old row at this index goes in the same
    /// global commit (`Store::create_replacing`).
    Replacing(u8),
}

/// The counters of a new session (N13: only constructors and the decoder
/// write `halted: false`).
fn establish_counters() -> SessionCounters {
    SessionCounters {
        halted: false,
        cadence_a: 0,
        retention: 0,
        braid: BraidHot::default(),
    }
}

/// The resync part of a new sending chain (G1: a, F, m = 0, A = 0).
fn fresh_send_resync() -> SendResync {
    SendResync {
        announced: 0,
        last: None,
        sealed_since: false,
        acked: 0,
    }
}

/// What a constructor knows of the new session besides its keys.
struct Origin {
    role: Role,
    th: [u8; 32],
    fp_i: Fingerprint,
    fp_r: Fingerprint,
}

/// The epoch-0 state of a new session: both chains at (0, 0), both resync
/// parts empty, nothing else held (§9.1, 1.1).
fn establish_state(
    origin: &Origin,
    keys: EpochKeys,
    ratchet: Option<RatchetCold>,
    braid: Option<BraidCold>,
) -> Result<SessionState, CoreError> {
    let EpochKeys {
        rk,
        ck_i2r,
        ck_r2i,
        rsk_i2r,
        rsk_r2i,
    } = keys;
    drop(rk);
    let (send_key, recv_key, send_rsk, recv_rsk) = match origin.role {
        Role::I => (ck_i2r, ck_r2i, rsk_i2r, rsk_r2i),
        Role::R => (ck_r2i, ck_i2r, rsk_r2i, rsk_i2r),
    };
    Ok(SessionState {
        hot: HotState {
            send: SendChain::new(0, send_key),
            send_resync: fresh_send_resync(),
            send_rsk,
            proposed: None,
            recv: RecvChain::new(0, recv_key)?,
            recv_resync: RecvResync::default(),
            recv_rsk,
            others: Vec::new(),
            counters: establish_counters(),
            skipped: Skipped::new(),
        },
        cold: ColdState {
            role: origin.role,
            th: origin.th,
            fp_i: origin.fp_i,
            fp_r: origin.fp_r,
            ratchet,
            queue: AbsorbQueue::new(),
            braid,
        },
    })
}

/// The epoch-0 ratchet of §9.1: I holds the turn at c = 0 with the peer's
/// `X_0`; R waits holding its own `x_0`.
fn establish_ratchet(
    role: Role,
    rk: SecretBytes<32>,
    x0_public: [u8; 32],
    x0_secret: Option<SecretBytes<32>>,
) -> RatchetCold {
    match role {
        Role::I => RatchetCold {
            state: RatchetState::Turn,
            cs: 0,
            rk,
            peer_x: Some(x0_public),
            peer_absorb: false,
            own: None,
        },
        Role::R => RatchetCold {
            state: RatchetState::Wait,
            cs: 0,
            rk,
            peer_x: None,
            peer_absorb: false,
            own: x0_secret.map(|x| OwnSecret {
                x,
                public: x0_public,
                absorb: false,
            }),
        },
    }
}

/// M2's RAM ratchet for a session made by `establish_ratcheted` (no Braid),
/// rebuilt from its cold record. A session made by `establish_full` has none:
/// its ratchet is M4's.
fn legacy_ratchet(cold: &ColdState) -> Option<Ratchet> {
    if cold.braid.is_some() {
        return None;
    }
    let r = cold.ratchet.as_ref()?;
    let (peer_public, own) = match (&r.own, r.peer_x) {
        (Some(own), _) => (own.public, Some(copy_secret(&own.x))),
        (None, Some(x)) => (x, None),
        (None, None) => ([0u8; 32], None),
    };
    Some(Ratchet::from_cold(
        cold.role,
        r.state,
        r.cs,
        copy_secret(&r.rk),
        peer_public,
        own,
        cold.fp_i,
        cold.fp_r,
        cold.th,
    ))
}

impl Session {
    /// The session around `state`, with fresh RAM.
    fn from_state(
        state: SessionState,
        profile: Profile,
        index: u8,
        status: SessionStatus,
        peer: Fingerprint,
    ) -> Self {
        let window = ResyncWindow::new(
            state.hot.recv.current_block(),
            copy_secret(&state.hot.recv_rsk),
        );
        Self {
            diagnostics: Diagnostics::default(),
            profile,
            index,
            status,
            peer,
            state: Box::new(state),
            ram_halt: false,
            control: ResyncSend::new(),
            window,
            limiter: ReplyLimiter::new(),
            heard_this_block: false,
            now_ms: 0,
            ratchet: None,
            absorb: AbsorbQueue::new(),
            next_recv: None,
            next_send: None,
            resync_sent: None,
        }
    }

    fn role(&self) -> Role {
        self.state.cold.role
    }

    /// Halted in the store, in RAM after a failed halting commit, or by M2's
    /// ratchet (R7-26, §10.3).
    pub(crate) fn halted(&self) -> bool {
        self.ram_halt || self.state.hot.counters.halted || self.status == SessionStatus::Halted
    }

    /// Halted or lost: no frame is sent or accepted (§10.3).
    fn refuses_all(&self) -> bool {
        self.halted() || self.status == SessionStatus::Lost
    }

    /// Made by `establish_full`: its ratchet and Braid are M4's and M5's.
    fn is_full(&self) -> bool {
        self.state.cold.braid.is_some()
    }

    pub fn establish<M: Medium, E: Entropy>(
        store: &mut Store<M>,
        index: u8,
        peer: Fingerprint,
        seed: SessionSeed,
        profile: Profile,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<Self, CoreError> {
        Self::establish_with_status(
            store,
            index,
            peer,
            seed,
            profile,
            rng,
            SessionStatus::Paired,
        )
    }

    /// [`Session::establish`] saving the session as `status` (§6.4: R saves
    /// Pending, I saves Paired). Committed (§8 Session creation) before it
    /// returns.
    pub(crate) fn establish_with_status<M: Medium, E: Entropy>(
        store: &mut Store<M>,
        index: u8,
        peer: Fingerprint,
        seed: SessionSeed,
        profile: Profile,
        rng: &mut CheckedEntropy<E>,
        status: SessionStatus,
    ) -> Result<Self, CoreError> {
        let how = CreateAs::Fresh;
        Self::establish_as(store, index, peer, seed, profile, rng, status, how)
    }

    /// [`Session::establish_with_status`], with the store call a replacing
    /// pairing needs (§6.4 "Re-keying in person").
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn establish_as<M: Medium, E: Entropy>(
        store: &mut Store<M>,
        index: u8,
        peer: Fingerprint,
        seed: SessionSeed,
        profile: Profile,
        rng: &mut CheckedEntropy<E>,
        status: SessionStatus,
        how: CreateAs,
    ) -> Result<Self, CoreError> {
        let origin = Origin {
            role: seed.role,
            th: seed.th,
            fp_i: seed.fp_i,
            fp_r: seed.fp_r,
        };
        let state = establish_state(&origin, epoch_keys(seed.s0)?, None, None)?;
        let create = CreateHow {
            index,
            peer,
            status,
            how,
        };
        Self::establish_records(store, create, state, profile, rng)
    }

    /// Commit the creation of `state` (§8 Session creation) and return the
    /// session around it.
    fn establish_records<M: Medium, E: Entropy>(
        store: &mut Store<M>,
        create: CreateHow,
        state: SessionState,
        profile: Profile,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<Self, CoreError> {
        if !matches!(
            create.status,
            SessionStatus::Pending | SessionStatus::Paired
        ) {
            return Err(CoreError::Store(StoreError::Parse));
        }
        let (hot, cold) = codec::encode_state(&state)?;
        commit::create_records(store, &create, &hot, &cold, rng)?;
        Ok(Self::from_state(
            state,
            profile,
            create.index,
            create.status,
            create.peer,
        ))
    }

    /// Epoch 0 with M2's classical ratchet. `x0_secret` is set only for R.
    /// The cold record holds the epoch-0 ratchet (1.9), and no Braid.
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
        let origin = Origin {
            role: seed.role,
            th: seed.th,
            fp_i: seed.fp_i,
            fp_r: seed.fp_r,
        };
        let keys = epoch_keys(seed.s0)?;
        let ratchet = establish_ratchet(origin.role, copy_secret(&keys.rk), x0_public, x0_secret);
        let state = establish_state(&origin, keys, Some(ratchet), None)?;
        let create = CreateHow {
            index,
            peer,
            status: SessionStatus::Paired,
            how: CreateAs::Fresh,
        };
        let mut session = Self::establish_records(store, create, state, profile, rng)?;
        session.ratchet = legacy_ratchet(&session.state.cold);
        Ok(session)
    }

    /// M2's reload (legacy, used by `Node`): the records through the
    /// version-2 decoder, then the sending chain moved to its lease as M2 did.
    pub fn reload<M: Medium>(
        store: &Store<M>,
        index: u8,
        profile: Profile,
    ) -> Result<Self, CoreError> {
        let (hot, cold) = commit::read_records(store, index)?;
        let mut state = codec::decode_state(&hot, &cold)?;
        drop((hot, cold));
        while state.hot.send.position().1 < state.hot.send.send_lease() {
            state.hot.send.skip_to_next_block()?;
        }
        let status = stored_status(store, index, &state);
        let peer = peer_of(&state.cold);
        let mut session = Self::from_state(state, profile, index, status, peer);
        session.control.mark_boot();
        Ok(session)
    }

    /// Monotonic time for the reply limiter only. A repeated, earlier or wrapped value grants no extra reply.
    pub fn tick(&mut self, monotonic_ms: u64) {
        self.now_ms = monotonic_ms;
    }

    /// The epoch, block and index of the entry the next send would use, or
    /// `None` at the counter limit. Read only: a position, never a key.
    pub fn next_send_position(&self) -> Option<(u32, u32, u8)> {
        let (epoch, _, _) = self.state.hot.send.position();
        let (block, index, _) = self.state.hot.send.next_position().ok()?;
        Some((epoch, block, index))
    }

    /// The M-04 and M-06 counts of this contact since the session was loaded.
    pub fn diagnostics(&self) -> Diagnostics {
        self.diagnostics
    }

    pub fn set_status(&mut self, status: SessionStatus) {
        self.status = status;
    }

    /// The status this session runs under (RAM; §6.4, §10.3).
    pub fn status(&self) -> SessionStatus {
        self.status
    }

    /// The peer's fingerprint.
    pub fn peer(&self) -> Fingerprint {
        self.peer
    }

    /// The pairing transcript hash `th` (§6) of this session: a public value
    /// (§9), fixed for the session's life and new at every pairing. Read
    /// only; no key is derived from what this returns. F0 holds it in the
    /// cold record (`state.cold.th`, 1.1).
    pub fn transcript_hash(&self) -> [u8; 32] {
        self.state.cold.th
    }

    /// §7.6 rule (d): I's first frame under a new session is a RESYNC.
    pub(crate) fn mark_hello(&mut self) {
        self.control.mark_hello();
    }

    pub fn expands(&self) -> u64 {
        self.state.hot.send.expands() + self.state.hot.recv.expands()
    }

    /// A RESYNC the rules require, committed before it is returned (legacy).
    /// `Session::send` is unchanged so an epoch-0 DATA send stays a DATA frame.
    /// The node calls this first.
    pub fn take_resync<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        audit: &mut dyn Audit,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        if self.status == SessionStatus::Pending {
            return Err(CoreError::Pending);
        }
        let (epoch, block, _) = self.state.hot.send.position();
        // §7.6 "At the start of a block (i = 0)": the next entry is entry 0 of
        // a block, either one not entered yet or the one after a block whose
        // 32 entries are all used. A block a RESYNC has announced is not a
        // start for a second one. At the counter limit it is not a start.
        let (next_block, at_start) = match self.state.hot.send.next_position() {
            Ok((next, _, enters)) => (next, enters && self.resync_sent != Some((epoch, next))),
            Err(_) => (block, false),
        };
        let rule = self.control.due(
            at_start,
            self.heard_this_block,
            self.state.hot.recv.current_block(),
        );
        let Some(rule) = rule else {
            if self.control.is_capped() {
                return Ok(self.control.retransmit().map(|frame| frame.to_vec()));
            }
            return Ok(None);
        };
        let current = if at_start { next_block } else { block };
        // A block this boot has not entered may be one an earlier boot
        // entered and announced: blocks below the stored lease may hold a
        // RESYNC sealed under their deterministic entry, and a second one
        // with other fields would reuse that entry's nonce (ruling 6 as
        // amended, unit `f0-resync-entry-never-seals-two-plaintexts`). So the
        // announced block is at least the lease, as M2's reload skipped to it.
        let mut announce = resync::block_to_announce(current, at_start);
        if !self.state.hot.send.entered() {
            announce = announce.max(self.state.hot.send.send_lease());
        }
        while self.state.hot.send.position().1 < announce {
            self.state.hot.send.skip_to_next_block()?;
        }
        let fresh_headroom = self.control.is_capped()
            && matches!(
                rule,
                ResyncRule::Capped | ResyncRule::Reply | ResyncRule::ReportStale
            );
        if !self.control.may_enter(announce, fresh_headroom) {
            return Err(CoreError::Reject(FailureId::M10));
        }
        if !self.state.hot.send.entered() {
            let lease = announce.saturating_add(1);
            self.legacy_commit::<M, E>(store, Some(lease), FailureId::M08)?;
        }
        // Ruling G1: "heard" is false at each block entry; sealing this
        // RESYNC enters block `announce`.
        self.heard_this_block = false;
        let epoch = self.state.hot.send.position().0;
        let plain = Plain::Resync(crate::frame::ResyncFields {
            epoch,
            block: announce,
            ack_epoch: self.state.hot.recv.epoch(),
            ack_block: self.state.hot.recv.current_block(),
            capped: self.control.flag_byte() == 1,
        });
        let entry = resync::resync_entry(&self.state.hot.send_rsk, announce);
        let entry_digest = audit.wants_digests().then(|| entry.digest());
        let frame = seal_frame(entry, &plain)?;
        // A fresh seal only: a retransmission above returns the kept frame
        // and emits nothing (S1 review N1). Emitted whether or not the commit
        // below succeeds, as for message frames.
        if let Some(entry_digest) = entry_digest {
            audit.event(AuditEvent::Sealed {
                session: self.peer,
                dir: self.dir(),
                epoch,
                counter: announce,
                resync: true,
                entry_digest,
                frame_digest: sha256(&[&frame]),
            });
        }
        self.resync_sent = Some((epoch, announce));
        self.legacy_commit::<M, E>(store, None, FailureId::M08)?;
        // Kept for retransmission only once committed: a frame whose commit
        // failed is never sent again (finding 6).
        self.control
            .note_sent(rule, self.state.hot.recv.current_block(), frame.clone());
        Ok(Some(frame))
    }

    /// The refusals of a send that come before any change (§7.3 step 1,
    /// M-10, R7-37 item 1), without changing anything: halted or lost, then
    /// Pending, then the body (R7-11: the DATA_RK limit for every body), then
    /// the counter limit and the send cap.
    pub(crate) fn send_check(&self, body: &[u8]) -> Result<(), CoreError> {
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        if self.status == SessionStatus::Pending {
            return Err(CoreError::Pending);
        }
        if body.is_empty() {
            return Err(CoreError::BodyEmpty);
        }
        let framed = body.len().saturating_add(FRAME_OVERHEAD + DATA_RK_FIXED);
        if framed > self.profile.max_frame {
            return Err(CoreError::BodyTooLong);
        }
        // §7.3 step 1, M-10: the counter limit and the send cap of §7.6 are
        // checked before anything changes, in RAM or in the store.
        let (block, _, enters) = self.state.hot.send.next_position()?;
        if enters && !self.control.may_enter(block, false) {
            return Err(CoreError::Capped);
        }
        Ok(())
    }

    /// Legacy send (M2): a block entry commits the lease first, then the
    /// message commit (two commits at a block entry, M2 tests e2 and f4).
    pub fn send<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        body: &[u8],
        audit: &mut dyn Audit,
        reseed: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Vec<u8>, CoreError> {
        self.send_check(body)?;
        let mut events = Vec::new();
        let frame = self.seal_message(
            body,
            reseed,
            audit.wants_digests(),
            &mut events,
            |session, block| {
                // §7.3 step 2: the lease of the block about to be entered is
                // in the store before the block is derived.
                session.legacy_commit::<M, E>(store, Some(block.saturating_add(1)), FailureId::M08)
            },
        )?;
        // M2 emitted these before the message commit.
        for event in events {
            audit.event(event);
        }
        self.legacy_commit::<M, E>(store, None, FailureId::M08)?;
        Ok(frame)
    }

    /// §7.3 steps 2 to 4 in place: M2's ratchet SEND, entering the block
    /// (`enter` runs first, with the block number), sealing under the front
    /// entry where it lies and erasing it. `events` gets `BlockEntered` and
    /// `Sealed`, in that order, for the caller to emit.
    fn seal_message<E: Entropy>(
        &mut self,
        body: &[u8],
        reseed: Option<&mut CheckedEntropy<E>>,
        wants_digests: bool,
        events: &mut Vec<AuditEvent>,
        enter: impl FnOnce(&mut Self, u32) -> Result<(), CoreError>,
    ) -> Result<Vec<u8>, CoreError> {
        let mut plain_rk: Option<([u8; 32], bool)> = None;
        if let Some(mut ratchet) = self.ratchet.take() {
            let effects = ratchet.on_event(RatchetEvent::Send, &mut self.absorb, reseed);
            self.ratchet = Some(ratchet);
            self.apply_ratchet(effects?, &mut plain_rk)?;
        }
        let dir = self.dir();
        let epoch = self.state.hot.send.position().0;
        let (block, index, enters) = self.state.hot.send.next_position()?;
        if enters {
            enter(self, block)?;
            // Ruling G1: "heard" (rule (b)) is false at each block entry. A
            // block a RESYNC announced was entered when that RESYNC was sealed.
            if self.resync_sent != Some((epoch, block)) {
                self.heard_this_block = false;
            }
        }
        let (frame, entry_digest) = {
            let (entry, entered) = self.state.hot.send.front()?;
            if entered {
                events.push(AuditEvent::BlockEntered {
                    session: self.peer,
                    dir,
                    epoch,
                    block,
                });
            }
            let frame = match plain_rk {
                Some((ratchet_pk, absorb)) => {
                    // DATA_RK plaintext: ratchet_pk, absorb, body (§7.1).
                    let mut plaintext =
                        Zeroizing::new(Vec::with_capacity(DATA_RK_FIXED + body.len()));
                    plaintext.extend_from_slice(&ratchet_pk);
                    plaintext.push(u8::from(absorb));
                    plaintext.extend_from_slice(body);
                    seal_with(entry, FrameType::DataRk, &plaintext)?
                }
                None => seal_with(entry, FrameType::Data, body)?,
            };
            (frame, wants_digests.then(|| entry.digest()))
        };
        self.state.hot.send.erase_front();
        if let Some(entry_digest) = entry_digest {
            events.push(AuditEvent::Sealed {
                session: self.peer,
                dir,
                epoch,
                counter: counter_at(block, index),
                resync: false,
                entry_digest,
                frame_digest: sha256(&[&frame]),
            });
        }
        Ok(frame)
    }

    /// The halt M2's ratchet reached, if it did (§9.2 rows that halt).
    fn legacy_halt(&self, error: &CoreError) -> Option<FailureId> {
        match error {
            CoreError::Reject(id) if self.status == SessionStatus::Halted => Some(*id),
            _ => None,
        }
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
        let (send_key, recv_key, send_rsk) = match self.role() {
            Role::I => (keys.ck_i2r, keys.ck_r2i, keys.rsk_i2r),
            Role::R => (keys.ck_r2i, keys.ck_i2r, keys.rsk_r2i),
        };
        self.state.hot.send_rsk = send_rsk;
        if self
            .ratchet
            .as_ref()
            .is_some_and(|ratchet| ratchet.sending_epoch() == epoch)
        {
            self.state.hot.send = SendChain::new(epoch, send_key);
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
            ),
            _ => ratchet.on_event::<E>(RatchetEvent::RxData { epoch }, &mut self.absorb, None),
        };
        self.ratchet = Some(ratchet);
        self.apply_ratchet(effects?, &mut None)?;
        if self
            .ratchet
            .as_ref()
            .is_some_and(|ratchet| ratchet.sending_epoch() == epoch)
        {
            if let Some(key) = self.next_send.take() {
                self.state.hot.send = SendChain::new(epoch, key);
            }
            if self
                .next_recv
                .as_ref()
                .is_some_and(|chain| chain.epoch() == epoch)
            {
                if let Some(chain) = self.next_recv.take() {
                    self.state.hot.recv = chain;
                }
            } else if self.state.hot.recv.epoch() == epoch {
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

    fn dir(&self) -> Dir {
        match self.role() {
            Role::I => Dir::I2R,
            Role::R => Dir::R2I,
        }
    }

    /// A zeroizing copy of the hot record of the state now (1.5, F0 staging).
    fn snapshot(&self) -> Result<Zeroizing<Vec<u8>>, CoreError> {
        codec::encode_hot(&self.state.hot)
    }

    /// Put the hot state back as `before` holds it. A copy that does not
    /// decode (never expected: it was encoded from a valid state) halts the
    /// session in RAM rather than leave it changed.
    fn restore(&mut self, before: &[u8]) {
        match codec::decode_hot(before) {
            Ok(hot) => self.state.hot = hot,
            Err(_) => self.ram_halt = true,
        }
    }
}

/// The new public API of 1.6.4. F0 fills `establish_full`, `load`,
/// `send_message`, `on_frame` (epoch-0 traffic), `encode_state`, `view` and
/// `tags`; M3 to M5 fill `on_slot`, `poll` and `request_healing`.
impl Session {
    /// A session with the epoch-0 ratchet and the Braid at epoch 1 (§9.1,
    /// §10.1), committed before it returns. `B_init` is consumed by the
    /// authenticator and never stored (line 780).
    #[allow(clippy::too_many_arguments)]
    pub fn establish_full<M: Medium, E: Entropy>(
        store: &mut Store<M>,
        index: u8,
        peer: Fingerprint,
        seed: FullSeed,
        profile: Profile,
        _busy_mesh: bool,
        rng: &mut CheckedEntropy<E>,
    ) -> Result<Session, CoreError> {
        let FullSeed {
            role,
            s0,
            th,
            fp_i,
            fp_r,
            x0_public,
            x0_secret,
            b_init,
        } = seed;
        // R waits holding x_0 (§9.1); without it the session cannot step.
        if role == Role::R && x0_secret.is_none() {
            return Err(CoreError::Store(StoreError::Parse));
        }
        let braid = braid::init(role, b_init)?;
        let origin = Origin {
            role,
            th,
            fp_i,
            fp_r,
        };
        let keys = epoch_keys(s0)?;
        let ratchet = establish_ratchet(role, copy_secret(&keys.rk), x0_public, x0_secret);
        let state = establish_state(&origin, keys, Some(ratchet), Some(braid))?;
        let create = CreateHow {
            index,
            peer,
            status: SessionStatus::Paired,
            how: CreateAs::Fresh,
        };
        Self::establish_records(store, create, state, profile, rng)
    }

    /// F0: seals nothing; `CappedAtLoad`, `HaltedAtLoad`. M3: G8 boot RESYNC.
    /// Refuses an out-of-service index alone (1.4a). `rng` is never drawn from
    /// by an ordinary commit; it gives `E` a value (Section 8 item 2).
    ///
    /// # Errors
    /// `Store(e)` for a record the store does not hand out (lost, out of
    /// service, unavailable, unreadable); `Reject(S02)` for records that do
    /// not decode or fail the cross-record checks. No session is created and
    /// nothing is written.
    pub fn load<M: Medium, E: Entropy>(
        store: &mut Store<M>,
        index: u8,
        profile: Profile,
        _busy_mesh: bool,
        _audit: &mut dyn Audit,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<(Session, Released), CoreError> {
        let (hot, cold) = commit::read_records(store, index)?;
        let state = codec::decode_state(&hot, &cold)?;
        drop((hot, cold));
        let status = stored_status(store, index, &state);
        if status == SessionStatus::Lost {
            return Err(CoreError::Store(StoreError::Lost));
        }
        let peer = peer_of(&state.cold);
        let mut session = Self::from_state(state, profile, index, status, peer);
        session.control.mark_boot();
        session.ratchet = legacy_ratchet(&session.state.cold);
        let mut released = Released::default();
        if session.halted() {
            released.notices.push(Notice::HaltedAtLoad);
        } else if session.capped_level() {
            released.notices.push(Notice::CappedAtLoad);
        }
        Ok((session, released))
    }

    /// One user message (§7.3), released after the one commit that records
    /// it (1.5). F0 seals no RESYNC (B4).
    ///
    /// # Errors
    /// `Halted`, `Pending`, `BodyEmpty`, `BodyTooLong`, `Capped`, M-10 at the
    /// counter limit, with nothing changed; `Reject(M08)` when the commit
    /// fails (the store is stopped), `Store(e)` when the store refused
    /// without writing; in each case `encode_state()` is unchanged.
    /// `NotImplemented` for a session made by `establish_full`, whose every
    /// SEND is a row of M4's ratchet.
    pub fn send_message<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        body: &[u8],
        monotonic_ms: u64,
        audit: &mut dyn Audit,
        rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Released, CoreError> {
        self.send_check(body)?;
        if self.is_full() {
            return Err(CoreError::NotImplemented);
        }
        self.tick(monotonic_ms);
        let before = self.snapshot()?;
        let mut events = Vec::new();
        let sealed = self.seal_message(
            body,
            rng,
            audit.wants_digests(),
            &mut events,
            |session, block| {
                // §7.3 step 2: the lease is raised before the block is
                // derived and is written by the one commit below (I3).
                session.state.hot.send.raise_lease(block.saturating_add(1));
                Ok(())
            },
        );
        let frame = match sealed {
            Ok(frame) => frame,
            Err(error) => {
                let halt = self.legacy_halt(&error);
                self.restore(&before);
                return match halt {
                    Some(id) => {
                        let cause = HaltCause::Table(id);
                        self.halt_commit::<M, E>(store, cause)?;
                        Err(CoreError::HaltedBy(cause))
                    }
                    None => Err(error),
                };
            }
        };
        let result = self
            .stage_hot(vec![frame], events, false)
            .and_then(|staged| {
                self.commit_and_release::<M, E>(store, staged, None, FailureId::M08, audit)
            });
        if result.is_err() {
            self.restore(&before);
        }
        result
    }

    /// The hot-only commit of the state now, releasing `frames` (1.5).
    fn stage_hot(
        &self,
        frames: Vec<Vec<u8>>,
        audit: Vec<AuditEvent>,
        halts: bool,
    ) -> Result<Staged, CoreError> {
        Ok(Staged {
            hot: codec::encode_hot(&self.state.hot)?,
            cold: None,
            delta: StateDelta {},
            ram: RamDelta::none(),
            reseed: false,
            halts,
            release: Released {
                frames,
                deliver: None,
                notices: Vec::new(),
            },
            audit,
        })
    }

    /// One carrier frame (§7.4), with the receipt commit before anything is
    /// released (1.5).
    ///
    /// # Errors
    /// `Halted` for a halted or lost session, before any lookup; M-01 to M-04
    /// with nothing changed; M-05 and M-06 after the commit that consumed the
    /// entry; `HaltedBy(cause)` after the commit that stored the halt;
    /// `Reject(M09)` when the receipt commit fails (nothing released, the
    /// store is stopped, a failed halting commit halts in RAM).
    pub fn on_frame<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        frame: &[u8],
        monotonic_ms: u64,
        audit: &mut dyn Audit,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Released, CoreError> {
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        self.tick(monotonic_ms);
        // Steps 1 and 2 (M-01, M-02), before the tag table.
        if frame.len() > self.profile.max_frame || frame.len() < FRAME_OVERHEAD {
            return Err(CoreError::Reject(FailureId::M01));
        }
        let Some(ty) = frame.first().copied().and_then(FrameType::from_code) else {
            return Err(CoreError::Reject(FailureId::M02));
        };
        // At a session of `establish_full`, a proposal is M4's ratchet row
        // and CHUNK and ACK are M5's (controller ruling 8 of 2026-11-23):
        // refused before the lookup, so no entry is consumed.
        let later_milestone = matches!(ty, FrameType::DataRk | FrameType::Chunk | FrameType::Ack);
        if later_milestone && self.is_full() {
            return Err(CoreError::NotImplemented);
        }
        audit.event(AuditEvent::TagLookup);
        let received =
            self.receive_mode::<M, E>(store, frame, audit, crate::frame::MAX_CANDIDATES, true)?;
        if !received.opened {
            let id = if received.trials > 0 {
                FailureId::M04
            } else {
                FailureId::M03
            };
            return Err(CoreError::Reject(id));
        }
        let mut released = Released::default();
        if received.promoted {
            released.notices.push(Notice::PromoteToPaired);
        }
        released.deliver = received.body.map(Body::new);
        Ok(released)
    }

    pub fn on_slot<M: Medium, E: Entropy>(
        &mut self,
        _store: &mut Store<M>,
        _monotonic_ms: u64,
        _audit: &mut dyn Audit,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<Released, CoreError> {
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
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
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        Err(CoreError::NotImplemented)
    }

    /// RAM DUE (R7-16). Placeholder until M5: does nothing.
    pub fn request_healing(&mut self) {}

    /// R7-37 item 3: `send_lease >= A + 240` for the current sending chain,
    /// from stored state (G2).
    fn capped_level(&self) -> bool {
        let hot = &self.state.hot;
        // `send_lease >= A + 240` is `send_lease > A + USER_AHEAD` (239).
        u64::from(hot.send.send_lease())
            > u64::from(hot.send_resync.acked).saturating_add(u64::from(USER_AHEAD))
    }

    /// The levels of 1.5 read from the state this session holds.
    pub fn view(&self) -> SessionView {
        let cold = &self.state.cold;
        let ratchet = cold.ratchet.as_ref().map(|r| r.state);
        // R7-33: the next message entry at or past block 2^19 - 1, and either
        // Wait or no entry of that block left (a spent chain has none).
        let limit = match self.state.hot.send.next_position() {
            Err(_) => true,
            Ok((block, _, _)) => {
                block.saturating_add(1) >= MAX_BLOCK && ratchet == Some(RatchetState::Wait)
            }
        };
        SessionView {
            halted: self.halted(),
            capped: self.capped_level(),
            limit,
            ratchet,
            cs: cold.ratchet.as_ref().map_or(0, |r| r.cs),
            braid: cold.braid.as_ref().map(|b| (b.state, b.epoch)),
            queue_len: u8::try_from(cold.queue.len()).unwrap_or(u8::MAX),
        }
    }

    /// Every tag this session holds an entry for (§7.4 step 3). Empty when
    /// halted or lost (R7-26 (iv)).
    pub fn tags(&self) -> Vec<[u8; 4]> {
        if self.refuses_all() {
            return Vec::new();
        }
        self.held_tags()
    }

    /// The records the store must hold now.
    pub fn encode_state(&self) -> Result<codec::Records, CoreError> {
        codec::encode_state(&self.state)
    }
}

/// Conformance hooks (plan 2026-11-21, 4.1; Q-7), enabled for the
/// conformance crate only.
#[cfg(feature = "test-hooks")]
impl Session {
    /// Conformance only; never enabled by a product crate.
    /// R7-26 (ii): a halt that no frame caused, through `halt_commit`.
    /// The last argument is the node's single entropy source, as every other
    /// entry point takes it (threat T7). A halt commit never reseeds, so
    /// nothing is drawn; the argument gives the commit its concrete `E`
    /// (oracle correction of 2026-11-23, `stages/00_design/output/decisions.md`).
    /// The implementer threads it through `halt_commit`.
    pub fn test_halt_now<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        cause: HaltCause,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<(), CoreError> {
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        self.halt_commit::<M, E>(store, cause)
    }

    /// Conformance only; never enabled by a product crate.
    /// R7-16: place a key in the absorb queue through a normal commit (no
    /// input reaches a third key). A third key is R-05: the halt is committed
    /// on its own and `HaltedBy(Ruled(R05))` returned. The last argument is
    /// the node's entropy source, as for `test_halt_now`: it names `E`, and
    /// the commit does not reseed, so nothing is drawn.
    pub fn test_push_queued_key<M: Medium, E: Entropy>(
        &mut self,
        store: &mut Store<M>,
        epoch: u64,
        key: [u8; 32],
        confirmed: bool,
        _rng: Option<&mut CheckedEntropy<E>>,
    ) -> Result<(), CoreError> {
        if self.refuses_all() {
            return Err(CoreError::Halted);
        }
        self.push_queued_key::<M, E>(store, epoch, SecretBytes::new(key), confirmed)
    }
}

/// The status the global table lists for `index`; a stored halt is Halted.
fn stored_status<M: Medium>(store: &Store<M>, index: u8, state: &SessionState) -> SessionStatus {
    if state.hot.counters.halted {
        return SessionStatus::Halted;
    }
    store
        .table()
        .entries
        .get(usize::from(index))
        .copied()
        .flatten()
        .map_or(SessionStatus::Paired, |(_, status)| status)
}

/// The cold record names the peer: the other party's fingerprint.
fn peer_of(cold: &ColdState) -> Fingerprint {
    match cold.role {
        Role::I => cold.fp_r,
        Role::R => cold.fp_i,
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
