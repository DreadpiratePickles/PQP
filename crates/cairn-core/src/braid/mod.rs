//! ML-KEM Braid of specification §10 and its §11 binding: type definitions
//! of the rebuild (plan 2026-11-21, 1.6.3).
//!
//! This file is protected from the F0 Stage C commit on. The kept M2
//! arithmetic is in `braid/auth.rs` (moved from `braid.rs` by `git mv`).
//! Behaviour is in `braid/sender.rs`, `braid/receiver.rs` and
//! `braid/transport.rs` (delegation rule of 1.6); M5 fills it.

use alloc::boxed::Box;
use alloc::vec::Vec;
use cairn_primitives::mlkem768_inc::{DecapsKey, EncapsState, CT1_LEN, CT2_LEN, HEADER_LEN};
use cairn_primitives::{CheckedEntropy, Entropy, SecretBytes};

use crate::error::{CoreError, HaltCause};
use crate::session::ShowError;
use crate::Role;

pub mod auth;
mod receiver;
mod sender;
pub mod transport;

pub use auth::{kdf_ok, lossless_epoch, Authenticator};
pub use cairn_primitives::mlkem768_inc::EK_VECTOR_LEN;

/// Bytes of a MAC in the HDR and CT2 objects (§10.2: `mac`, 32).
pub const OBJECT_MAC_LEN: usize = 32;
/// §10.2 "Frame: Braid HDR object": header then mac.
pub const HDR_OBJECT_LEN: usize = HEADER_LEN + OBJECT_MAC_LEN;
/// §10.2 "Frame: Braid CT1 object": ct1.
pub const CT1_OBJECT_LEN: usize = CT1_LEN;
/// §10.2 "Frame: Braid CT2 object": ct2 then mac.
pub const CT2_OBJECT_LEN: usize = CT2_LEN + OBJECT_MAC_LEN;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ObjectKind {
    Hdr,
    Ek,
    Ct1,
    Ct2,
}

/// §10.2 object identifier.
pub fn object_id(epoch: u64, kind: ObjectKind) -> u16 {
    transport::object_id(epoch, kind)
}

/// `(epoch mod 2^14, kind)` of an object identifier.
pub fn object_kind_of(object_id: u16) -> (u16, ObjectKind) {
    transport::object_kind_of(object_id)
}

/// The eleven states of §10.3. Methods `name` and `is_ek_sender` are in
/// `braid/sender.rs`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BraidState {
    KeysUnsampled,
    KeysSampled,
    HeaderSent,
    Ct1Received,
    EkSentCt1Received,
    NoHeaderReceived,
    HeaderReceived,
    Ct1Sampled,
    Ct1Acknowledged,
    EkReceivedCt1Sampled,
    Ct2Sampled,
}

/// I in odd epochs (§10.3).
pub fn ek_sender_of(epoch: u64) -> Role {
    sender::ek_sender_of(epoch)
}

/// Cold Braid state (1.1). Not Clone.
pub struct BraidCold {
    pub state: BraidState,
    pub epoch: u64,
    pub auth: Authenticator,
    pub slots: BraidSlots,
}

/// The HDR slot: the sender's own HDR object, or the receiver's header.
pub enum HdrSlot {
    Object(Box<[u8; HDR_OBJECT_LEN]>),
    Header([u8; HEADER_LEN]),
}

/// Braid object slots (1.1), each present or absent; the set present per
/// state is the table of 1.6.4, checked by the decoder.
pub struct BraidSlots {
    pub dk: Option<DecapsKey>,
    pub hdr: Option<HdrSlot>,
    pub ek: Option<Box<[u8; EK_VECTOR_LEN]>>,
    pub ct1: Option<Box<[u8; CT1_OBJECT_LEN]>>,
    pub ct2: Option<[u8; CT2_OBJECT_LEN]>,
    pub encaps: Option<EncapsState>,
}

/// Hot Braid counters (1.1, session counters).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BraidHot {
    pub user_frames: u16,
    pub allowance_used: u16,
    pub refill_user_frames: u16,
    pub emit_index: u8,
}

/// RAM.
pub struct BraidRam {
    pub healing_requested: bool,
    pub acks_owed: Vec<u16>,
    pub transport: transport::Transport,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BraidParams {
    pub allowance_sender: u16,
    pub allowance_receiver: u16,
    pub cadence: u16,
    pub payload: usize,
}

pub enum BraidEvent<'a> {
    Slot,
    /// Evaluated, not pulsed: `Session` passes it while the condition holds (R7-16).
    Due,
    /// C, C*, Late after transport (R7-18).
    Chunk {
        epoch: u64,
        kind: ObjectKind,
        outcome: transport::Pushed<'a>,
    },
    /// A.
    Ack {
        epoch: u64,
        kind: ObjectKind,
    },
    /// ABS.
    Absorbed {
        epoch: u64,
    },
}

pub enum BraidEffect {
    /// The chunk to seal now (at most one per Slot).
    SendChunk {
        object_id: u16,
        index: u8,
    },
    /// Sealed in the emission commit.
    OweAck(u16),
    OutputKey {
        epoch: u64,
        key: SecretBytes<32>,
        confirmed: bool,
    },
    Confirm {
        epoch: u64,
    },
    /// Transitions 5 and 13; discard the reassembler (§11).
    EpochAdvanced {
        reseed: bool,
    },
    StopEmitting,
    /// R7-14.
    ShowError(ShowError),
    /// B-02 to B-05, R-05.
    Halt(HaltCause),
    /// "Other" (line 837).
    DropB01,
}

/// The change, not a copy (N5): `state`/`epoch`/`auth` are `None` when
/// unchanged; `set` lists the slots set (with their new secret contents,
/// owned) and `clear` the slots cleared; `hot` is the new counter value.
pub struct BraidOutcome {
    pub state: Option<BraidState>,
    pub epoch: Option<u64>,
    pub auth: Option<Authenticator>,
    pub set: Vec<SlotValue>,
    pub clear: Vec<SlotName>,
    pub hot: BraidHot,
    pub effects: Vec<BraidEffect>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SlotName {
    Dk,
    Hdr,
    Ek,
    Ct1,
    Ct2,
    Encaps,
}

#[allow(clippy::large_enum_variant)] // the plan's layout (1.6.3): `Dk` by value
pub enum SlotValue {
    Dk(DecapsKey),
    Hdr(HdrSlot),
    Ek(Box<[u8; EK_VECTOR_LEN]>),
    Ct1(Box<[u8; CT1_OBJECT_LEN]>),
    Ct2([u8; CT2_OBJECT_LEN]),
    Encaps(EncapsState),
}

/// Pure. `queue_len` is the absorb queue's length for the R7-16 guards; the
/// queue itself is changed by `Session` from `OutputKey` and `Confirm`. Check
/// order at a transition that appends or increments: B-05, R-05, then the row
/// guard (R7-16, R7-35).
pub fn on_event<E: Entropy>(
    st: &BraidCold,
    hot: BraidHot,
    ram: &BraidRam,
    p: &BraidParams,
    queue_len: usize,
    ev: BraidEvent<'_>,
    rng: Option<&mut CheckedEntropy<E>>,
) -> Result<BraidOutcome, CoreError> {
    sender::on_event(st, hot, ram, p, queue_len, ev, rng)
}

/// §10.5 counts.
pub fn note_user_frame_sent(hot: BraidHot, carries_user_body: bool) -> BraidHot {
    sender::note_user_frame_sent(hot, carries_user_body)
}

/// §10.5, R7-16.
pub fn due(hot: &BraidHot, ram: &BraidRam, p: &BraidParams, st: &BraidCold) -> bool {
    sender::due(hot, ram, p, st)
}

/// Epoch 1; consumes and erases `B_init`.
pub fn init(role: Role, b_init: SecretBytes<32>) -> Result<BraidCold, CoreError> {
    sender::init(role, b_init)
}
