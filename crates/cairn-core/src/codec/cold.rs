//! Version-2 cold record (plan 2026-11-21, 1.1, 1.3).
//!
//! Byte order: version, role, `th`, `fp_I`, `fp_R`; the ratchet (state, `cs`,
//! `RK`, peer's X with its absorb flag, own secret); the absorb queue; the
//! Braid (present flag, state, epoch, authenticator, six object slots, each
//! with a present flag).
//!
//! A session made by the legacy constructors has no ratchet (1.9): its state
//! byte is `RATCHET_NONE` and nothing of the ratchet follows (plan decision,
//! recorded in decisions.md). `RatchetState::Halted` has no code: the halt is
//! the hot flag (R7-26), so the encoder refuses it.

use alloc::boxed::Box;
use alloc::vec::Vec;
use cairn_primitives::mlkem768_inc::{
    DecapsKey, EncapsState, DK_LEN, ENCAPS_STATE_LEN, HEADER_LEN,
};
use cairn_primitives::SecretBytes;
use zeroize::{Zeroize, Zeroizing};

use super::hot::Len;
use super::{In, Out, COLD_VERSION};
use crate::braid::{
    Authenticator, BraidCold, BraidSlots, BraidState, HdrSlot, CT1_OBJECT_LEN, CT2_OBJECT_LEN,
    EK_VECTOR_LEN, HDR_OBJECT_LEN,
};
use crate::error::{CoreError, FailureId};
use crate::ratchet::{AbsorbQueue, OwnSecret, RatchetCold, RatchetState};
use crate::session::ColdState;
use crate::Role;

const S02: CoreError = CoreError::Reject(FailureId::S02);

/// The ratchet state byte of a legacy session without a ratchet.
const RATCHET_NONE: u8 = 0;
/// Queue entry: Braid epoch (u64), key, confirmed.
const QUEUED_WIRE: usize = 8 + 32 + 1;

fn ratchet_code(state: RatchetState) -> Result<u8, CoreError> {
    match state {
        RatchetState::Wait => Ok(1),
        RatchetState::Turn => Ok(2),
        RatchetState::Proposing => Ok(3),
        RatchetState::Halted => Err(S02),
    }
}

const BRAID_STATES: [BraidState; 11] = [
    BraidState::KeysUnsampled,
    BraidState::KeysSampled,
    BraidState::HeaderSent,
    BraidState::Ct1Received,
    BraidState::EkSentCt1Received,
    BraidState::NoHeaderReceived,
    BraidState::HeaderReceived,
    BraidState::Ct1Sampled,
    BraidState::Ct1Acknowledged,
    BraidState::EkReceivedCt1Sampled,
    BraidState::Ct2Sampled,
];

fn braid_code(state: BraidState) -> u8 {
    let mut code = 0u8;
    for (at, known) in BRAID_STATES.iter().enumerate() {
        if *known == state {
            code = at as u8;
        }
    }
    code
}

/// The ek sender's states (§10.3); the others are the ek receiver's.
pub(crate) fn is_sender_state(state: BraidState) -> bool {
    matches!(
        state,
        BraidState::KeysUnsampled
            | BraidState::KeysSampled
            | BraidState::HeaderSent
            | BraidState::Ct1Received
            | BraidState::EkSentCt1Received
    )
}

/// The slots each Braid state needs (plan 1.6.4 table), as
/// `[dk, hdr, ek, ct1, ct2, encaps]`.
pub(crate) fn slot_set(state: BraidState) -> [bool; 6] {
    match state {
        BraidState::KeysUnsampled | BraidState::NoHeaderReceived => [false; 6],
        BraidState::KeysSampled => [true, true, true, false, false, false],
        BraidState::HeaderSent => [true, false, true, false, false, false],
        BraidState::Ct1Received => [true, false, true, true, false, false],
        BraidState::EkSentCt1Received => [true, false, false, true, false, false],
        BraidState::HeaderReceived => [false, true, false, false, false, false],
        BraidState::Ct1Sampled => [false, true, false, true, false, true],
        BraidState::Ct1Acknowledged => [false, true, false, false, false, true],
        BraidState::EkReceivedCt1Sampled => [false, true, true, true, false, true],
        BraidState::Ct2Sampled => [false, false, false, false, true, false],
    }
}

fn hdr_len(slot: &HdrSlot) -> usize {
    match slot {
        HdrSlot::Object(_) => HDR_OBJECT_LEN,
        HdrSlot::Header(_) => HEADER_LEN,
    }
}

fn size(st: &ColdState) -> usize {
    let mut size = Len(1 + 1 + 32 * 3 + 1);
    if let Some(r) = &st.ratchet {
        size = size.add(4 + 32 + 1 + 1 + 1);
        if r.peer_x.is_some() {
            size = size.add(32);
        }
        if r.own.is_some() {
            size = size.add(32 + 32 + 1);
        }
    }
    size = size.add(1).rows(st.queue.len(), QUEUED_WIRE).add(1);
    if let Some(b) = &st.braid {
        let s = &b.slots;
        size = size
            .add(1 + 8 + 64 + 6)
            .add(s.dk.as_ref().map_or(0, |_| DK_LEN))
            .add(s.hdr.as_ref().map_or(0, hdr_len))
            .add(s.ek.as_ref().map_or(0, |_| EK_VECTOR_LEN))
            .add(s.ct1.as_ref().map_or(0, |_| CT1_OBJECT_LEN))
            .add(s.ct2.as_ref().map_or(0, |_| CT2_OBJECT_LEN))
            .add(s.encaps.as_ref().map_or(0, |_| ENCAPS_STATE_LEN));
    }
    size.0
}

/// The cold record of `st`. Wiped when dropped.
pub(crate) fn encode(st: &ColdState) -> Result<Zeroizing<Vec<u8>>, CoreError> {
    let mut out = Out::new(size(st));
    out.u8(COLD_VERSION)?;
    out.u8(match st.role {
        Role::I => 0,
        Role::R => 1,
    })?;
    out.put(&st.th)?;
    out.put(&st.fp_i)?;
    out.put(&st.fp_r)?;
    match &st.ratchet {
        None => out.u8(RATCHET_NONE)?,
        Some(r) => {
            out.u8(ratchet_code(r.state)?)?;
            out.u32(r.cs)?;
            out.put(r.rk.expose())?;
            match &r.peer_x {
                Some(x) => {
                    out.u8(1)?;
                    out.put(x)?;
                }
                None => out.u8(0)?,
            }
            out.u8(u8::from(r.peer_absorb))?;
            match &r.own {
                Some(own) => {
                    out.u8(1)?;
                    out.put(own.x.expose())?;
                    out.put(&own.public)?;
                    out.u8(u8::from(own.absorb))?;
                }
                None => out.u8(0)?,
            }
        }
    }
    out.count(st.queue.len())?;
    for queued in st.queue.slots.iter().flatten() {
        out.put(&queued.epoch.to_be_bytes())?;
        out.put(queued.key.expose())?;
        out.u8(u8::from(queued.confirmed))?;
    }
    match &st.braid {
        None => out.u8(0)?,
        Some(b) => {
            out.u8(1)?;
            out.u8(braid_code(b.state))?;
            out.put(&b.epoch.to_be_bytes())?;
            let (root, mac) = b.auth.keys();
            out.put(root.expose())?;
            out.put(mac.expose())?;
            let s = &b.slots;
            out.u8(u8::from(s.dk.is_some()))?;
            if let Some(dk) = &s.dk {
                out.put(dk.to_bytes().expose())?;
            }
            out.u8(u8::from(s.hdr.is_some()))?;
            match &s.hdr {
                Some(HdrSlot::Object(object)) => out.put(&object[..])?,
                Some(HdrSlot::Header(header)) => out.put(header)?,
                None => {}
            }
            out.u8(u8::from(s.ek.is_some()))?;
            if let Some(ek) = &s.ek {
                out.put(&ek[..])?;
            }
            out.u8(u8::from(s.ct1.is_some()))?;
            if let Some(ct1) = &s.ct1 {
                out.put(&ct1[..])?;
            }
            out.u8(u8::from(s.ct2.is_some()))?;
            if let Some(ct2) = &s.ct2 {
                out.put(ct2)?;
            }
            out.u8(u8::from(s.encaps.is_some()))?;
            if let Some(encaps) = &s.encaps {
                out.put(encaps.to_bytes().expose())?;
            }
        }
    }
    out.finish()
}

fn boxed<const N: usize>(input: &mut In<'_>) -> Result<Box<[u8; N]>, CoreError> {
    let bytes = input.take(N)?;
    let mut boxed = Box::new([0u8; N]);
    boxed.copy_from_slice(bytes);
    Ok(boxed)
}

/// `N` secret bytes, copied into a `SecretBytes` without a second copy left behind.
fn secret_n<const N: usize>(input: &mut In<'_>) -> Result<SecretBytes<N>, CoreError> {
    let bytes = input.take(N)?;
    let mut raw = [0u8; N];
    raw.copy_from_slice(bytes);
    let secret = SecretBytes::new(raw);
    raw.zeroize();
    Ok(secret)
}

fn ratchet(input: &mut In<'_>) -> Result<Option<RatchetCold>, CoreError> {
    let state = match input.u8()? {
        RATCHET_NONE => return Ok(None),
        1 => RatchetState::Wait,
        2 => RatchetState::Turn,
        3 => RatchetState::Proposing,
        _ => return Err(S02),
    };
    let cs = input.u32()?;
    let rk = input.secret()?;
    let peer_x = if input.flag()? {
        Some(input.arr::<32>()?)
    } else {
        None
    };
    let peer_absorb = input.flag()?;
    let own = if input.flag()? {
        let x = input.secret()?;
        let public = input.arr::<32>()?;
        let absorb = input.flag()?;
        Some(OwnSecret { x, public, absorb })
    } else {
        None
    };
    Ok(Some(RatchetCold {
        state,
        cs,
        rk,
        peer_x,
        peer_absorb,
        own,
    }))
}

fn braid(input: &mut In<'_>, role: Role) -> Result<Option<BraidCold>, CoreError> {
    if !input.flag()? {
        return Ok(None);
    }
    let state = *BRAID_STATES.get(usize::from(input.u8()?)).ok_or(S02)?;
    let epoch = u64::from_be_bytes(input.arr::<8>()?);
    // 1.3: epoch >= 1. §10.3: the ek sender is I in odd epochs, so a sender
    // state belongs to I exactly in odd epochs (fail closed, decisions.md).
    let i_sends = epoch % 2 == 1;
    if epoch == 0 || is_sender_state(state) != (i_sends == (role == Role::I)) {
        return Err(S02);
    }
    let root = input.secret()?;
    let mac = input.secret()?;
    let auth = Authenticator::from_keys(root, mac);
    let want = slot_set(state);
    let mut present = [false; 6];
    let mut slots = BraidSlots {
        dk: None,
        hdr: None,
        ek: None,
        ct1: None,
        ct2: None,
        encaps: None,
    };
    present[0] = input.flag()?;
    if present[0] {
        let bytes = secret_n::<DK_LEN>(input)?;
        slots.dk = Some(DecapsKey::from_bytes(&bytes).map_err(|_| S02)?);
    }
    present[1] = input.flag()?;
    if present[1] {
        slots.hdr = Some(if is_sender_state(state) {
            HdrSlot::Object(boxed::<HDR_OBJECT_LEN>(input)?)
        } else {
            HdrSlot::Header(input.arr::<HEADER_LEN>()?)
        });
    }
    present[2] = input.flag()?;
    if present[2] {
        slots.ek = Some(boxed::<EK_VECTOR_LEN>(input)?);
    }
    present[3] = input.flag()?;
    if present[3] {
        slots.ct1 = Some(boxed::<CT1_OBJECT_LEN>(input)?);
    }
    present[4] = input.flag()?;
    if present[4] {
        slots.ct2 = Some(input.arr::<CT2_OBJECT_LEN>()?);
    }
    present[5] = input.flag()?;
    if present[5] {
        let bytes = secret_n::<ENCAPS_STATE_LEN>(input)?;
        slots.encaps = Some(EncapsState::from_bytes(&bytes));
    }
    // 1.3 cross check: exactly the slots the state needs (1.6.4).
    if present != want {
        return Err(S02);
    }
    Ok(Some(BraidCold {
        state,
        epoch,
        auth,
        slots,
    }))
}

/// The strict version-2 decoder of the cold record (1.3). Every failure is S-02.
pub(crate) fn decode(bytes: &[u8]) -> Result<ColdState, CoreError> {
    let mut input = In::new(bytes);
    if input.u8()? != COLD_VERSION {
        return Err(S02);
    }
    let role = match input.u8()? {
        0 => Role::I,
        1 => Role::R,
        _ => return Err(S02),
    };
    let th = input.arr()?;
    let fp_i = input.arr()?;
    let fp_r = input.arr()?;
    let ratchet = ratchet(&mut input)?;
    let n = input.count(2)?;
    let mut queue = AbsorbQueue::new();
    for _ in 0..n {
        let epoch = u64::from_be_bytes(input.arr::<8>()?);
        let key = input.secret()?;
        let confirmed = input.flag()?;
        queue.push(epoch, key, confirmed).map_err(|_| S02)?;
    }
    let braid = braid(&mut input, role)?;
    input.end()?;
    Ok(ColdState {
        role,
        th,
        fp_i,
        fp_r,
        ratchet,
        queue,
        braid,
    })
}
