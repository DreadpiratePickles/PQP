//! Classical ratchet of specification §9.
//!
//! This file holds the kept M2 derivations (`epoch_keys`, `step`, unchanged)
//! and the type definitions of the rebuild (plan 2026-11-21, 1.6.2). It is
//! protected from the F0 Stage C commit on. Behaviour is in `ratchet/machine.rs`;
//! M2's `Ratchet` and its event and effect types are in `ratchet/legacy.rs`,
//! a `pub(crate)` module declared from the mutable `session.rs` (so that this
//! file needs no change when M4 deletes it).
//!
//! The absorb queue holds at most two keys. A third key is refused (R-05).

use alloc::vec::Vec;

use cairn_primitives::{CheckedEntropy, Entropy, SecretBytes};
use zeroize::Zeroize;

use crate::combine::{combine, Component};
use crate::error::{CoreError, HaltCause};
use crate::labels::{
    LABEL_CHAIN_I2R, LABEL_CHAIN_R2I, LABEL_RATCHET_ROOT, LABEL_RATCHET_STEP, LABEL_RESYNC_I2R,
    LABEL_RESYNC_R2I,
};
use crate::session::ShowError;
use crate::{Fingerprint, Role};

mod machine;

/// `Halted` is reported, never stored in [`RatchetCold`] (R7-26: hot).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RatchetState {
    Wait,
    Turn,
    Proposing,
    Halted,
}

pub struct EpochKeys {
    pub rk: SecretBytes<32>,
    pub ck_i2r: SecretBytes<32>,
    pub ck_r2i: SecretBytes<32>,
    pub rsk_i2r: SecretBytes<32>,
    pub rsk_r2i: SecretBytes<32>,
}

fn expand_label(secret: &SecretBytes<32>, label: &str) -> Result<SecretBytes<32>, CoreError> {
    let mut out = [0u8; 32];
    cairn_primitives::hkdf_expand_sha256(secret, label.as_bytes(), &mut out)
        .map_err(CoreError::Prim)?;
    let key = SecretBytes::new(out);
    out.zeroize();
    Ok(key)
}

/// Derives the five epoch values and consumes `s_c`.
pub fn epoch_keys(s_c: SecretBytes<32>) -> Result<EpochKeys, CoreError> {
    let keys = EpochKeys {
        rk: expand_label(&s_c, LABEL_RATCHET_ROOT)?,
        ck_i2r: expand_label(&s_c, LABEL_CHAIN_I2R)?,
        ck_r2i: expand_label(&s_c, LABEL_CHAIN_R2I)?,
        rsk_i2r: expand_label(&s_c, LABEL_RESYNC_I2R)?,
        rsk_r2i: expand_label(&s_c, LABEL_RESYNC_R2I)?,
    };
    drop(s_c);
    Ok(keys)
}

/// `S_(c+1)` from §9.1. Consumes `rk_c`. `absorbed` is the popped Braid key and its epoch.
#[allow(clippy::too_many_arguments)]
pub fn step(
    rk_c: SecretBytes<32>,
    dh: &SecretBytes<32>,
    x_next: &[u8; 32],
    x_c: &[u8; 32],
    absorbed: Option<(&SecretBytes<32>, u64)>,
    fp_i: &Fingerprint,
    fp_r: &Fingerprint,
    th: &[u8; 32],
    next_epoch: u32,
) -> Result<SecretBytes<32>, CoreError> {
    let e_abs = absorbed.map(|(_, epoch)| epoch).unwrap_or(0);
    let mut ctx = [0u8; 12];
    ctx[..4].copy_from_slice(&next_epoch.to_be_bytes());
    ctx[4..].copy_from_slice(&e_abs.to_be_bytes());
    let root = Component {
        name: "root",
        ss: rk_c.expose(),
        ct: b"",
        pk: b"",
    };
    let classical = Component {
        name: "x25519",
        ss: dh.expose(),
        ct: x_next,
        pk: x_c,
    };
    let braid_key;
    let mut parts = Vec::with_capacity(3);
    parts.push(root);
    parts.push(classical);
    if let Some((key, _)) = absorbed {
        braid_key = Component {
            name: "braid",
            ss: key.expose(),
            ct: b"",
            pk: b"",
        };
        parts.push(braid_key);
    }
    let secret = combine(LABEL_RATCHET_STEP, 0x01, fp_i, fp_r, th, &ctx, &parts)?;
    drop(rk_c);
    Ok(secret)
}

// ---------------------------------------------------------------------------
// New types of the rebuild (plan 2026-11-21, 1.6.2). Types only; the
// behaviour is in `ratchet/machine.rs` (delegation rule of 1.6).
// ---------------------------------------------------------------------------

/// Cold ratchet state (1.1). Not Clone: it holds secrets; `Session` moves it.
pub struct RatchetCold {
    /// Never `Halted` in a stored value (R7-26: halted is a hot counter).
    pub state: RatchetState,
    pub cs: u32,
    /// `RK` of the newest computed epoch.
    pub rk: SecretBytes<32>,
    /// `X_c` accepted from the peer, for the echo rows (lines 744, 752).
    pub peer_x: Option<[u8; 32]>,
    pub peer_absorb: bool,
    /// `x` of this party's newest proposal, or of `X_0` (R).
    pub own: Option<OwnSecret>,
}

pub struct OwnSecret {
    pub x: SecretBytes<32>,
    pub public: [u8; 32],
    pub absorb: bool,
}

/// Ordered queue of Braid output keys, length at most 2 (R7-16). Not Clone.
/// Methods in `ratchet/machine.rs`.
pub struct AbsorbQueue {
    pub(crate) slots: [Option<QueuedKey>; 2],
}

pub struct QueuedKey {
    pub epoch: u64,
    pub key: SecretBytes<32>,
    pub confirmed: bool,
}

/// What the ratchet machine is told (1.6.2). Named like M2's event; M2's own
/// type, crate-private, is in `ratchet/legacy.rs` until M4 deletes it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RatchetEvent<'a> {
    /// A message frame is about to be sealed (SEND).
    Send,
    /// DATA, CHUNK, ACK or fresh RESYNC accepted under `epoch`.
    RxData { epoch: u32 },
    RxProposal {
        epoch: u32,
        x: &'a [u8; 32],
        absorb: bool,
    },
}

/// Conditions read from stored state, not events (R7-33, R7-25).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RatchetCtx {
    pub limit: bool,
    pub frames_in_epoch: u16,
    pub rng_ok: bool,
}

pub enum RatchetEffect {
    /// Seal DATA under `cs`.
    SendData,
    /// Seal DATA_RK under `cs` (first or repeated).
    SendProposal {
        x: [u8; 32],
        absorb: bool,
    },
    /// `S_(c+1)` computed: new chains for `c+1`.
    Stepped {
        next_epoch: u32,
        keys: EpochKeys,
    },
    /// The sending chain becomes the proposed one / `cs := c+1`.
    Switched {
        cs: u32,
    },
    /// Feeds ABS(e) on the receiver side.
    Popped {
        braid_epoch: u64,
    },
    Deliver,
    /// M-10 rows and R7-33.
    Refuse(RefuseReason),
    /// R-04 (R7-14).
    ShowError(ShowError),
    /// R-01, R-02, R-03, R-06.
    Halt(HaltCause),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RefuseReason {
    WaitingForPeer,
    RePairInPerson,
    NothingToSend,
}

/// The change, not a copy of the state (N5): fields left as they are carry `None`.
pub struct RatchetOutcome {
    pub state: Option<RatchetState>,
    pub cs: Option<u32>,
    pub rk: Option<SecretBytes<32>>,
    pub peer_x: Option<([u8; 32], bool)>,
    /// `Some(None)` erases `x`.
    pub own: Option<Option<OwnSecret>>,
    /// Pop the oldest queued key.
    pub pop: bool,
    pub effects: Vec<RatchetEffect>,
}

/// Pure: reads the state by shared reference and returns the change; never
/// mutates its input; draws entropy only in Turn/SEND with the cadence met.
#[allow(clippy::too_many_arguments)]
pub fn on_event<E: Entropy>(
    st: &RatchetCold,
    queue: &AbsorbQueue,
    ctx: &RatchetCtx,
    role: Role,
    fp_i: &Fingerprint,
    fp_r: &Fingerprint,
    th: &[u8; 32],
    ev: RatchetEvent<'_>,
    rng: Option<&mut CheckedEntropy<E>>,
) -> Result<RatchetOutcome, CoreError> {
    machine::on_event(st, queue, ctx, role, fp_i, fp_r, th, ev, rng)
}

/// The turn holder of epoch `c` (line 701).
pub fn turn_holder(c: u32) -> Role {
    machine::turn_holder(c)
}
