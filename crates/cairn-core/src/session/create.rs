//! Creating a session (§8 Session creation, §9.1 epoch 0, §10.1; plan
//! 2026-11-21, 1.6.4): the epoch-0 state of `establish_full` and its one
//! creation commit. The commit itself is in `session/commit.rs` (D-1).

use alloc::vec::Vec;
use cairn_primitives::{hkdf_expand_sha256, CheckedEntropy, Entropy, SecretBytes};
use cairn_store::{Medium, SessionStatus, Store, StoreError};
use zeroize::Zeroize;

use super::commit::{self, CreateHow};
use super::state::{ColdState, FullSeed, HotState, SessionState};
use super::{establish_counters, Session};
use crate::braid::{self, BraidCold};
use crate::chain::{RecvChain, SendChain};
use crate::codec;
use crate::error::CoreError;
use crate::labels::{
    LABEL_CHAIN_I2R, LABEL_CHAIN_R2I, LABEL_RATCHET_ROOT, LABEL_RESYNC_I2R, LABEL_RESYNC_R2I,
};
use crate::profile::Profile;
use crate::ratchet::{AbsorbQueue, OwnSecret, RatchetCold, RatchetState};
use crate::resync::{RecvResync, SendResync};
use crate::skipped::Skipped;
use crate::{Fingerprint, Role};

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
pub(super) struct Origin {
    pub(super) role: Role,
    pub(super) th: [u8; 32],
    pub(super) fp_i: Fingerprint,
    pub(super) fp_r: Fingerprint,
}

/// The epoch-0 state of a new session: both chains at (0, 0), both resync
/// parts empty, nothing else held (§9.1, 1.1).
pub(super) fn establish_state(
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
pub(super) fn establish_ratchet(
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

impl Session {
    /// A session with the epoch-0 ratchet and the Braid at epoch 1 (§9.1,
    /// §10.1), Paired, committed before it returns. `B_init` is consumed by the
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
        let create = CreateHow {
            index,
            peer,
            status: SessionStatus::Paired,
            how: CreateAs::Fresh,
        };
        Self::establish_full_as(store, create, seed, profile, rng)
    }

    /// [`Session::establish_full`] saving the session as `create` says (§6.4:
    /// R saves Pending, I saves Paired; "Re-keying in person"). On any error
    /// no session is returned, the secrets of `seed` are wiped where they were
    /// dropped, and the store keeps what its creation rule leaves (§8, P-15).
    ///
    /// # Errors
    /// `Store(Parse)` for a seed of R without `x_0` and for a status that is
    /// not Pending or Paired, with nothing written; the store's error
    /// otherwise.
    pub(crate) fn establish_full_as<M: Medium, E: Entropy>(
        store: &mut Store<M>,
        create: CreateHow,
        seed: FullSeed,
        profile: Profile,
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
        Self::establish_records(store, create, state, profile, rng)
    }

    /// Commit the creation of `state` (§8 Session creation) and return the
    /// session around it.
    pub(super) fn establish_records<M: Medium, E: Entropy>(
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
}

pub(super) struct EpochKeys {
    pub(super) rk: SecretBytes<32>,
    ck_i2r: SecretBytes<32>,
    ck_r2i: SecretBytes<32>,
    rsk_i2r: SecretBytes<32>,
    rsk_r2i: SecretBytes<32>,
}

/// A second copy of a secret, made without leaving the bytes in a temporary.
pub(super) fn copy_secret(secret: &SecretBytes<32>) -> SecretBytes<32> {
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

pub(super) fn epoch_keys(s0: SecretBytes<32>) -> Result<EpochKeys, CoreError> {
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
