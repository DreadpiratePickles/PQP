//! Hot and cold bytes for the epoch-0 session. Version byte first, no serde.
//!
//! The hot record stores the sending chain, the stored half of the receive
//! chain, and skipped entries. Look-ahead entries are derived again on load.

use alloc::vec::Vec;
use cairn_primitives::SecretBytes;
use zeroize::Zeroize;

use crate::chain::{RecvChain, SendChain, ENTRIES_PER_BLOCK};
use crate::error::{CoreError, FailureId};
use crate::frame::Entry;
use crate::skipped::{Skipped, SKIPPED_CAP};
use crate::{Fingerprint, Role};

pub const HOT_VERSION: u8 = 1;
pub const COLD_VERSION: u8 = 1;
pub const ENTRY_WIRE: usize = 48;
/// epoch u32, counter u32, entry. The §8 "56-byte" skipped term.
pub const SKIPPED_WIRE: usize = 8 + ENTRY_WIRE;

/// Upper bound of the hot plaintext this milestone writes: two blocks of
/// entries, the skipped window, and the fixed headers.
pub fn epoch0_hot_bound() -> usize {
    80 + usize::from(ENTRIES_PER_BLOCK) * ENTRY_WIRE * 2 + SKIPPED_CAP * SKIPPED_WIRE
}

struct In<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> In<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], CoreError> {
        let end = self
            .at
            .checked_add(n)
            .ok_or(CoreError::Reject(FailureId::S02))?;
        let slice = self
            .bytes
            .get(self.at..end)
            .ok_or(CoreError::Reject(FailureId::S02))?;
        self.at = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, CoreError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, CoreError> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn arr<const N: usize>(&mut self) -> Result<[u8; N], CoreError> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }
}

pub fn encode_cold(
    role: Role,
    th: &[u8; 32],
    fp_i: &Fingerprint,
    fp_r: &Fingerprint,
    rk: &SecretBytes<32>,
    rsk_i2r: &SecretBytes<32>,
    rsk_r2i: &SecretBytes<32>,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + 1 + 32 * 6);
    out.push(COLD_VERSION);
    out.push(match role {
        Role::I => 0,
        Role::R => 1,
    });
    out.extend_from_slice(th);
    out.extend_from_slice(fp_i);
    out.extend_from_slice(fp_r);
    out.extend_from_slice(rk.expose());
    out.extend_from_slice(rsk_i2r.expose());
    out.extend_from_slice(rsk_r2i.expose());
    out
}

pub struct ColdParts {
    pub role: Role,
    pub th: [u8; 32],
    pub fp_i: Fingerprint,
    pub fp_r: Fingerprint,
    pub rk: SecretBytes<32>,
    pub rsk_i2r: SecretBytes<32>,
    pub rsk_r2i: SecretBytes<32>,
}

pub fn decode_cold(bytes: &[u8]) -> Result<ColdParts, CoreError> {
    let mut input = In::new(bytes);
    if input.u8()? != COLD_VERSION {
        return Err(CoreError::Reject(FailureId::S02));
    }
    let role = match input.u8()? {
        0 => Role::I,
        1 => Role::R,
        _ => return Err(CoreError::Reject(FailureId::S02)),
    };
    Ok(ColdParts {
        role,
        th: input.arr()?,
        fp_i: input.arr()?,
        fp_r: input.arr()?,
        rk: SecretBytes::new(input.arr()?),
        rsk_i2r: SecretBytes::new(input.arr()?),
        rsk_r2i: SecretBytes::new(input.arr()?),
    })
}

fn push_secret(out: &mut Vec<u8>, bytes: &[u8; 48]) {
    out.extend_from_slice(bytes);
}

pub fn encode_hot(
    send: &SendChain,
    recv: &RecvChain,
    skipped: &Skipped,
    lease_override: Option<u32>,
) -> Result<Vec<u8>, CoreError> {
    let mut out = Vec::new();
    out.push(HOT_VERSION);
    let (epoch, block, index) = send.position();
    out.extend_from_slice(&epoch.to_be_bytes());
    out.extend_from_slice(&block.to_be_bytes());
    out.push(index);
    out.push(u8::from(send.entered()));
    out.extend_from_slice(
        &lease_override
            .unwrap_or_else(|| send.send_lease())
            .to_be_bytes(),
    );
    out.extend_from_slice(send.pending_key());
    let exported = send.export_entries();
    out.push(u8::try_from(exported.len()).map_err(|_| CoreError::Reject(FailureId::S02))?);
    for bytes in &exported {
        push_secret(&mut out, bytes);
    }
    out.extend_from_slice(&recv.epoch().to_be_bytes());
    out.extend_from_slice(&recv.current_block().to_be_bytes());
    let (stored, indexes, bk) = recv.stored_parts();
    out.extend_from_slice(bk);
    out.push(u8::try_from(stored.len()).map_err(|_| CoreError::Reject(FailureId::S02))?);
    for (index, entry) in indexes.iter().zip(stored.iter()) {
        out.push(*index);
        let bytes = entry.to_bytes();
        push_secret(&mut out, &bytes);
    }
    let skipped_rows = skipped.export();
    out.push(u8::try_from(skipped_rows.len()).map_err(|_| CoreError::Reject(FailureId::S02))?);
    for (epoch, counter, bytes) in &skipped_rows {
        out.extend_from_slice(&epoch.to_be_bytes());
        out.extend_from_slice(&counter.to_be_bytes());
        push_secret(&mut out, bytes);
    }
    Ok(out)
}

pub struct HotParts {
    pub send: SendChain,
    pub recv: RecvChain,
    pub skipped: Skipped,
}

pub fn decode_hot(bytes: &[u8]) -> Result<HotParts, CoreError> {
    let mut input = In::new(bytes);
    if input.u8()? != HOT_VERSION {
        return Err(CoreError::Reject(FailureId::S02));
    }
    let epoch = input.u32()?;
    let block = input.u32()?;
    let index = input.u8()?;
    let entered = input.u8()? == 1;
    let lease = input.u32()?;
    let pending = SecretBytes::new(input.arr()?);
    let n = input.u8()?;
    let mut entries = Vec::new();
    for _ in 0..n {
        let mut wire = input.arr::<48>()?;
        entries.push(Entry::from_bytes(&wire, false));
        wire.zeroize();
    }
    let send = SendChain::restored(epoch, block, index, entries, pending, entered, lease);
    let recv_epoch = input.u32()?;
    let b = input.u32()?;
    let bk = SecretBytes::new(input.arr()?);
    let stored_n = input.u8()?;
    let mut stored = Vec::new();
    let mut stored_index = Vec::new();
    for _ in 0..stored_n {
        stored_index.push(input.u8()?);
        let mut wire = input.arr::<48>()?;
        stored.push(Entry::from_bytes(&wire, false));
        wire.zeroize();
    }
    let recv = RecvChain::restored(recv_epoch, b, stored, stored_index, bk)?;
    let skip_n = input.u8()?;
    let mut skipped = Skipped::new();
    for _ in 0..skip_n {
        let skip_epoch = input.u32()?;
        let counter = input.u32()?;
        let mut wire = input.arr::<48>()?;
        skipped.push(skip_epoch, counter, Entry::from_bytes(&wire, false));
        wire.zeroize();
    }
    Ok(HotParts {
        send,
        recv,
        skipped,
    })
}
