//! Version-2 hot record (plan 2026-11-21, 1.1, 1.3).
//!
//! Byte order is the order of the 1.1 hot table: version; current sending
//! chain (the M2 version-1 layout); its resync part; the proposed sending
//! chain; current receive chain (M2 layout); its resync part; the other
//! receive chains; the session counters; the skipped rows (M2 layout, last).

use alloc::vec::Vec;
use cairn_primitives::SecretBytes;
use zeroize::Zeroizing;

use super::{In, Out, ENTRY_WIRE, HOT_VERSION, SKIPPED_WIRE};
use crate::braid::BraidHot;
use crate::caps::{CapsState, CAPS_WIRE};
use crate::chain::{RecvChain, SendChain, ENTRIES_PER_BLOCK, MAX_BLOCK};
use crate::error::{CoreError, FailureId};
use crate::resync::{LastResync, RecvResync, SendResync, RESYNC_FRAME_LEN};
use crate::session::{ChainRole, HotState, OtherRecvChain, ProposedChain, SessionCounters};
use crate::skipped::{Skipped, SKIPPED_CAP};

const S02: CoreError = CoreError::Reject(FailureId::S02);

/// §10.5 line 908: "rateless up to index 254; after index 254 emission
/// restarts at index 0". The conformance reader `spec::braid_last_index`
/// pins this value against the frozen text.
pub(crate) const BRAID_LAST_INDEX: u8 = 254;

/// At most two other receive chains, at most one of them retained (R7-07).
const MAX_OTHERS: usize = 2;
/// One stored receive row: index in the block, then the entry.
const ROW_WIRE: usize = 1 + ENTRY_WIRE;
/// Sending chain without entries: epoch, block, index, entered, lease, BK, count.
const SEND_FIXED: usize = 4 + 4 + 1 + 1 + 4 + 32 + 1;
/// F as stored: the frame, ack_epoch, ack_block, flags.
const LAST_WIRE: usize = RESYNC_FRAME_LEN + 4 + 4 + 1;
/// Sending resync part without F: RSK, a, F present flag, m, A.
const SEND_RESYNC_FIXED: usize = 32 + 4 + 1 + 1 + 4;
/// Proposed chain: present flag, then epoch, chain key, RSK.
const PROPOSED_BODY: usize = 4 + 32 + 32;
/// Receive chain without rows: epoch, b, BK_(b+1), count.
const RECV_FIXED: usize = 4 + 4 + 32 + 1;
/// Receive resync part: RSK, r, k.
const RECV_RESYNC: usize = 32 + 4 + 4;
/// Counters: halted, cadence (a), retention, user frames, allowance used,
/// refill user frames, emission index.
const COUNTERS: usize = 1 + 2 + 2 + 2 + 2 + 2 + 1;

/// The fullest version-2 hot record (plan 1.2): 32 unused sending entries
/// with F present, a proposed chain, a full current receive chain, two full
/// ahead chains and 64 skipped rows.
pub(crate) const fn bound() -> usize {
    BOUND
}

/// The figure of [`bound`], computed once at compile time (an overflow
/// would fail the build).
const BOUND: usize = {
    let per_block = ENTRIES_PER_BLOCK as usize;
    let send = SEND_FIXED + per_block * ENTRY_WIRE + SEND_RESYNC_FIXED + LAST_WIRE;
    let recv = RECV_FIXED + per_block * ROW_WIRE + RECV_RESYNC;
    let other = 1 + RECV_FIXED + per_block * ROW_WIRE + RECV_RESYNC;
    1 + send
        + 1
        + PROPOSED_BODY
        + recv
        + 1
        + MAX_OTHERS * other
        + COUNTERS
        + CAPS_WIRE
        + 1
        + SKIPPED_CAP * SKIPPED_WIRE
};

/// A record length summed without overflow: a sum that saturates gives a
/// buffer the encoder cannot fill exactly, which `Out::finish` refuses.
#[derive(Clone, Copy)]
pub(super) struct Len(pub(super) usize);

impl Len {
    pub(super) fn add(self, n: usize) -> Self {
        Self(self.0.saturating_add(n))
    }

    pub(super) fn rows(self, count: usize, row: usize) -> Self {
        self.add(count.saturating_mul(row))
    }
}

fn recv_len(chain: &RecvChain) -> Len {
    Len(RECV_FIXED).rows(chain.stored_parts().0.len(), ROW_WIRE)
}

fn size(st: &HotState) -> usize {
    let mut size = Len(1 + SEND_FIXED)
        .rows(st.send.unused().len(), ENTRY_WIRE)
        .add(SEND_RESYNC_FIXED);
    if st.send_resync.last.is_some() {
        size = size.add(LAST_WIRE);
    }
    size = size.add(1);
    if st.proposed.is_some() {
        size = size.add(PROPOSED_BODY);
    }
    size = size.add(recv_len(&st.recv).0).add(RECV_RESYNC + 1);
    for other in &st.others {
        size = size.add(1).add(recv_len(&other.chain).0);
        if other.resync.is_some() {
            size = size.add(RECV_RESYNC);
        }
    }
    size.add(COUNTERS + CAPS_WIRE + 1)
        .rows(st.skipped.len(), SKIPPED_WIRE)
        .0
}

fn put_recv(out: &mut Out, chain: &RecvChain) -> Result<(), CoreError> {
    let (stored, indexes, bk) = chain.stored_parts();
    if stored.len() != indexes.len() {
        return Err(S02);
    }
    out.u32(chain.epoch())?;
    out.u32(chain.current_block())?;
    out.put(bk.expose())?;
    out.count(stored.len())?;
    for (index, entry) in indexes.iter().zip(stored.iter()) {
        out.u8(*index)?;
        out.entry(entry)?;
    }
    Ok(())
}

fn put_recv_resync(
    out: &mut Out,
    part: &RecvResync,
    rsk: &SecretBytes<32>,
) -> Result<(), CoreError> {
    out.put(rsk.expose())?;
    out.u32(part.opened)?;
    out.u32(part.kept)
}

fn role_code(role: ChainRole) -> u8 {
    match role {
        ChainRole::Retained => 0,
        ChainRole::Ahead => 1,
    }
}

/// The hot record of `st`. Total over the types (the strictness is the
/// decoder's), except that an ahead chain without its resync part, or a
/// retained chain with one, has no encoding. Wiped when dropped.
pub(crate) fn encode(st: &HotState) -> Result<Zeroizing<Vec<u8>>, CoreError> {
    let mut out = Out::new(size(st));
    out.u8(HOT_VERSION)?;
    // Current sending chain (M2 layout).
    let unused = st.send.unused();
    let (epoch, block, index) = st.send.position();
    out.u32(epoch)?;
    out.u32(block)?;
    out.u8(index)?;
    out.u8(u8::from(st.send.entered()))?;
    out.u32(st.send.send_lease())?;
    out.put(st.send.pending_key().expose())?;
    out.count(unused.len())?;
    for entry in unused {
        out.entry(entry)?;
    }
    // Its resync part (G1).
    let sr = &st.send_resync;
    out.put(st.send_rsk.expose())?;
    out.u32(sr.announced)?;
    match &sr.last {
        Some(last) => {
            out.u8(1)?;
            out.put(&last.frame)?;
            out.u32(last.ack_epoch)?;
            out.u32(last.ack_block)?;
            out.u8(u8::from(last.capped))?;
        }
        None => out.u8(0)?,
    }
    out.u8(u8::from(sr.sealed_since))?;
    out.u32(sr.acked)?;
    // Proposed sending chain.
    match &st.proposed {
        Some(p) => {
            out.u8(1)?;
            out.u32(p.epoch)?;
            out.put(p.chain_key.expose())?;
            out.put(p.rsk.expose())?;
        }
        None => out.u8(0)?,
    }
    // Current receive chain (M2 layout) and its resync part.
    put_recv(&mut out, &st.recv)?;
    put_recv_resync(&mut out, &st.recv_resync, &st.recv_rsk)?;
    // Other receive chains.
    out.count(st.others.len())?;
    for other in &st.others {
        out.u8(role_code(other.role))?;
        put_recv(&mut out, &other.chain)?;
        match (other.role, &other.resync) {
            (ChainRole::Ahead, Some((part, rsk))) => put_recv_resync(&mut out, part, rsk)?,
            (ChainRole::Retained, None) => {}
            _ => return Err(S02),
        }
    }
    // Session counters.
    let c = &st.counters;
    out.u8(u8::from(c.halted))?;
    for value in [
        c.cadence_a,
        c.retention,
        c.braid.user_frames,
        c.braid.allowance_used,
        c.braid.refill_user_frames,
    ] {
        out.put(&value.to_be_bytes())?;
    }
    out.u8(c.braid.emit_index)?;
    // R7-C8: the capability state after the counters row (draft §7.8.7).
    out.put(&c.caps.to_bytes())?;
    // Skipped rows (M2 layout).
    out.count(st.skipped.len())?;
    for (epoch, counter, entry) in st.skipped.held() {
        out.u32(epoch)?;
        out.u32(counter)?;
        out.entry(entry)?;
    }
    out.finish()
}

fn read_send_chain(input: &mut In<'_>) -> Result<SendChain, CoreError> {
    let per_block = usize::from(ENTRIES_PER_BLOCK);
    let epoch = input.u32()?;
    let block = input.u32()?;
    let index = input.u8()?;
    let entered = input.flag()?;
    let lease = input.u32()?;
    let pending = input.secret()?;
    let n = input.count(per_block)?;
    // As M2: a block that is not entered holds no entry and has used none; an
    // entered block holds exactly the entries it has not used; `block ==
    // MAX_BLOCK` is a spent chain (§7.2).
    let consistent = if entered {
        block < MAX_BLOCK && usize::from(index).checked_add(n) == Some(per_block)
    } else {
        block <= MAX_BLOCK && index == 0 && n == 0
    };
    if !consistent || lease > MAX_BLOCK {
        return Err(S02);
    }
    let mut entries = Vec::with_capacity(n);
    for _ in 0..n {
        entries.push(input.entry()?);
    }
    Ok(SendChain::restored(
        epoch, block, index, entries, pending, entered, lease,
    ))
}

fn read_send_resync(
    input: &mut In<'_>,
    lease: u32,
) -> Result<(SecretBytes<32>, SendResync), CoreError> {
    let rsk = input.secret()?;
    let announced = input.u32()?;
    let last = if input.flag()? {
        let frame = input.arr::<RESYNC_FRAME_LEN>()?;
        let ack_epoch = input.u32()?;
        let ack_block = input.u32()?;
        let capped = input.flag()?;
        Some(LastResync {
            frame,
            ack_epoch,
            ack_block,
            capped,
        })
    } else {
        None
    };
    let sealed_since = input.flag()?;
    let acked = input.u32()?;
    // 1.3: a != 0 iff F present, and then send_lease >= a + 1 (G3, I3); A <= MAX_BLOCK.
    let lease_covers = announced == 0 || u64::from(lease) > u64::from(announced);
    if (announced != 0) != last.is_some() || !lease_covers || acked > MAX_BLOCK {
        return Err(S02);
    }
    Ok((
        rsk,
        SendResync {
            announced,
            last,
            sealed_since,
            acked,
        },
    ))
}

fn read_recv_chain(input: &mut In<'_>) -> Result<RecvChain, CoreError> {
    let per_block = usize::from(ENTRIES_PER_BLOCK);
    let epoch = input.u32()?;
    let b = input.u32()?;
    let bk = input.secret()?;
    let n = input.count(per_block)?;
    let mut stored = Vec::with_capacity(n);
    let mut index = Vec::with_capacity(n);
    for _ in 0..n {
        index.push(input.u8()?);
        stored.push(input.entry()?);
    }
    RecvChain::restored(epoch, b, stored, index, bk)
}

fn read_recv_resync(input: &mut In<'_>) -> Result<(RecvResync, SecretBytes<32>), CoreError> {
    let rsk = input.secret()?;
    let opened = input.u32()?;
    let kept = input.u32()?;
    // 1.3: r and k below MAX_BLOCK; k (an accepted block) never above r (the
    // highest opened). Fail closed: a set k with an unset r is refused too.
    if opened >= MAX_BLOCK || kept >= MAX_BLOCK || kept > opened {
        return Err(S02);
    }
    Ok((RecvResync { opened, kept }, rsk))
}

fn u16_of(input: &mut In<'_>) -> Result<u16, CoreError> {
    let bytes = input.arr::<2>()?;
    Ok(u16::from_be_bytes(bytes))
}

/// The strict version-2 decoder of the hot record (1.3). Every failure is S-02.
pub(crate) fn decode(bytes: &[u8]) -> Result<HotState, CoreError> {
    let mut input = In::new(bytes);
    if input.u8()? != HOT_VERSION {
        return Err(S02);
    }
    let send = read_send_chain(&mut input)?;
    let (send_rsk, send_resync) = read_send_resync(&mut input, send.send_lease())?;
    let proposed = if input.flag()? {
        let epoch = input.u32()?;
        let chain_key = input.secret()?;
        let rsk = input.secret()?;
        Some(ProposedChain {
            epoch,
            chain_key,
            rsk,
        })
    } else {
        None
    };
    let recv = read_recv_chain(&mut input)?;
    let (recv_resync, recv_rsk) = read_recv_resync(&mut input)?;
    let n = input.count(MAX_OTHERS)?;
    let mut others = Vec::with_capacity(n);
    for _ in 0..n {
        let role = match input.u8()? {
            0 => ChainRole::Retained,
            1 => ChainRole::Ahead,
            _ => return Err(S02),
        };
        let chain = read_recv_chain(&mut input)?;
        let resync = match role {
            ChainRole::Ahead => Some(read_recv_resync(&mut input)?),
            ChainRole::Retained => None,
        };
        others.push(OtherRecvChain {
            role,
            chain,
            resync,
        });
    }
    let retained = others
        .iter()
        .filter(|other| other.role == ChainRole::Retained)
        .count();
    if retained > 1 {
        return Err(S02);
    }
    let halted = input.flag()?;
    let cadence_a = u16_of(&mut input)?;
    let retention = u16_of(&mut input)?;
    let user_frames = u16_of(&mut input)?;
    let allowance_used = u16_of(&mut input)?;
    let refill_user_frames = u16_of(&mut input)?;
    let emit_index = input.u8()?;
    if emit_index > BRAID_LAST_INDEX {
        return Err(S02);
    }
    let caps = CapsState::from_bytes(&input.arr::<CAPS_WIRE>()?).ok_or(S02)?;
    let counters = SessionCounters {
        halted,
        cadence_a,
        retention,
        braid: BraidHot {
            user_frames,
            allowance_used,
            refill_user_frames,
            emit_index,
        },
        caps,
    };
    let skip_n = input.count(SKIPPED_CAP)?;
    let mut skipped = Skipped::new();
    for _ in 0..skip_n {
        let epoch = input.u32()?;
        let counter = input.u32()?;
        // As M2: the counter maximum is 2^24 - 1 (§7.2); a position is held once.
        if counter >= MAX_BLOCK * u32::from(ENTRIES_PER_BLOCK) || skipped.contains(epoch, counter) {
            return Err(S02);
        }
        skipped.push(epoch, counter, input.entry()?);
    }
    input.end()?;
    Ok(HotState {
        send,
        send_resync,
        send_rsk,
        proposed,
        recv,
        recv_resync,
        recv_rsk,
        others,
        counters,
        skipped,
    })
}
