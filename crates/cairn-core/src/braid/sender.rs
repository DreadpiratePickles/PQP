//! Behaviour of the Braid machine: dispatch, the ek-sender rows of §10.3, the
//! §10.5 cadence, and `init` (plan 2026-11-21, 1.6.3). `init` is F0's; the rest
//! is M5's. Functions that cannot return `Result` return the placeholder their
//! doc comment names; no caller relies on it before M5.

use cairn_primitives::{CheckedEntropy, Entropy, SecretBytes};

use super::{
    Authenticator, BraidCold, BraidEvent, BraidHot, BraidOutcome, BraidParams, BraidRam,
    BraidSlots, BraidState,
};
use crate::error::CoreError;
use crate::profile::Profile;
use crate::Role;

impl BraidState {
    /// Placeholder until M5: the empty string.
    pub fn name(self) -> &'static str {
        ""
    }

    /// Placeholder until M5: `false`.
    pub fn is_ek_sender(self) -> bool {
        false
    }
}

impl BraidParams {
    /// §10.5 table via `Profile`, §12. Placeholder until M5: every field 0.
    pub fn for_profile(_profile: &Profile, _busy_mesh: bool) -> Self {
        Self {
            allowance_sender: 0,
            allowance_receiver: 0,
            cadence: 0,
            payload: 0,
        }
    }
}

/// Placeholder until M5: `Role::I`.
pub(super) fn ek_sender_of(_epoch: u64) -> Role {
    Role::I
}

/// M5 fills it (rows in this file and `braid/receiver.rs`).
pub(super) fn on_event<E: Entropy>(
    _st: &BraidCold,
    _hot: BraidHot,
    _ram: &BraidRam,
    _p: &BraidParams,
    _queue_len: usize,
    _ev: BraidEvent<'_>,
    _rng: Option<&mut CheckedEntropy<E>>,
) -> Result<BraidOutcome, CoreError> {
    Err(CoreError::NotImplemented)
}

/// Placeholder until M5: `hot` unchanged.
pub(super) fn note_user_frame_sent(hot: BraidHot, _carries_user_body: bool) -> BraidHot {
    hot
}

/// Placeholder until M5: `false`.
pub(super) fn due(_hot: &BraidHot, _ram: &BraidRam, _p: &BraidParams, _st: &BraidCold) -> bool {
    false
}

/// Epoch 1, I's state KeysUnsampled and R's NoHeaderReceived, with the
/// authenticator of `Authenticator::init(1, B_init)`; `B_init` is erased.
pub(super) fn init(role: Role, b_init: SecretBytes<32>) -> Result<BraidCold, CoreError> {
    let auth = Authenticator::init(1, &b_init)?;
    drop(b_init);
    let state = match role {
        Role::I => BraidState::KeysUnsampled,
        Role::R => BraidState::NoHeaderReceived,
    };
    Ok(BraidCold {
        state,
        epoch: 1,
        auth,
        slots: BraidSlots {
            dk: None,
            hdr: None,
            ek: None,
            ct1: None,
            ct2: None,
            encaps: None,
        },
    })
}
