//! Hot and cold bytes for the epoch-0 session. Version byte first, no serde.
//!
//! The hot record stores the sending chain, the stored half of the receive
//! chain, and skipped entries. Look-ahead entries are derived again on load.
//!
//! Encoding writes into one buffer whose exact size is reserved first and
//! which is wiped when dropped: the buffer never grows, so no partial copy of
//! a key is freed along the way. Decoding is strict: an unknown version, a
//! flag that is not 0 or 1, an impossible count or position, or one byte past
//! the end is a record that does not parse (§13 S-02). A later milestone that
//! adds fields raises the version byte; this decoder then refuses the record
//! instead of misreading it.

use alloc::vec::Vec;
use cairn_primitives::SecretBytes;
use zeroize::{Zeroize, Zeroizing};

use crate::chain::{RecvChain, SendChain, ENTRIES_PER_BLOCK, MAX_BLOCK};
use crate::error::{CoreError, FailureId};
use crate::frame::{Entry, ENTRY_LEN};
use crate::skipped::{Skipped, SKIPPED_CAP};
use crate::{Fingerprint, Role};

mod cold;
mod hot;

/// The hot and the cold plaintext of one session, each wiped on drop.
pub type Records = (Zeroizing<Vec<u8>>, Zeroizing<Vec<u8>>);

/// The full version-2 encoder (plan 2026-11-21, 1.3): the hot and the cold
/// record of `state`. F0 Stage D fills it (`codec/hot.rs`, `codec/cold.rs`).
pub fn encode_state(_state: &crate::session::SessionState) -> Result<Records, CoreError> {
    Err(CoreError::NotImplemented)
}

/// The full version-2 decoder with the cross-record checks of 1.3. F0 Stage D fills it.
pub fn decode_state(_hot: &[u8], _cold: &[u8]) -> Result<crate::session::SessionState, CoreError> {
    Err(CoreError::NotImplemented)
}

/// The fullest version-2 hot record's length, computed from the layout of 1.1.
/// Placeholder until F0 Stage D: 0.
pub fn hot_bound() -> usize {
    0
}

pub const HOT_VERSION: u8 = 1;
pub const COLD_VERSION: u8 = 1;
pub const ENTRY_WIRE: usize = ENTRY_LEN;
/// epoch u32, counter u32, entry. The §8 "56-byte" skipped term.
pub const SKIPPED_WIRE: usize = 8 + ENTRY_WIRE;
/// One stored receive entry: its index in the block, then the entry.
const STORED_WIRE: usize = 1 + ENTRY_WIRE;
/// Sending chain without its entries: epoch, block, index, entered, lease,
/// block key, entry count.
const SEND_FIXED: usize = 4 + 4 + 1 + 1 + 4 + 32 + 1;
/// Receive chain without its entries: epoch, block, block key, entry count.
const RECV_FIXED: usize = 4 + 4 + 32 + 1;
/// Version byte, the two chain headers and the skipped count.
const HOT_FIXED: usize = 1 + SEND_FIXED + RECV_FIXED + 1;
/// Version, role, `th`, two fingerprints, `RK`, two resync keys.
const COLD_LEN: usize = 1 + 1 + 32 * 6;

/// Upper bound of the hot plaintext this milestone writes: two blocks of
/// entries, the skipped window, and the fixed headers.
pub fn epoch0_hot_bound() -> usize {
    80 + usize::from(ENTRIES_PER_BLOCK) * ENTRY_WIRE * 2 + SKIPPED_CAP * SKIPPED_WIRE
}

/// A buffer of a fixed size that is wiped when dropped and never reallocates.
struct Out {
    bytes: Zeroizing<Vec<u8>>,
    size: usize,
}

impl Out {
    fn new(size: usize) -> Self {
        Self {
            bytes: Zeroizing::new(Vec::with_capacity(size)),
            size,
        }
    }

    /// The `n` bytes after what is written so far, zeroed, to be filled in place.
    fn space(&mut self, n: usize) -> Result<&mut [u8], CoreError> {
        let at = self.bytes.len();
        let end = at
            .checked_add(n)
            .filter(|end| *end <= self.size)
            .ok_or(CoreError::Reject(FailureId::S02))?;
        // Within the reserved capacity, so the buffer does not move.
        self.bytes.resize(end, 0);
        Ok(&mut self.bytes[at..end])
    }

    fn put(&mut self, bytes: &[u8]) -> Result<(), CoreError> {
        self.space(bytes.len())?.copy_from_slice(bytes);
        Ok(())
    }

    fn u8(&mut self, value: u8) -> Result<(), CoreError> {
        self.put(&[value])
    }

    fn u32(&mut self, value: u32) -> Result<(), CoreError> {
        self.put(&value.to_be_bytes())
    }

    fn count(&mut self, n: usize) -> Result<(), CoreError> {
        self.u8(u8::try_from(n).map_err(|_| CoreError::Reject(FailureId::S02))?)
    }

    /// The entry goes from where it lies straight into the buffer.
    fn entry(&mut self, entry: &Entry) -> Result<(), CoreError> {
        if entry.write_wire(self.space(ENTRY_WIRE)?) {
            Ok(())
        } else {
            Err(CoreError::Reject(FailureId::S02))
        }
    }

    fn finish(self) -> Result<Zeroizing<Vec<u8>>, CoreError> {
        if self.bytes.len() == self.size {
            Ok(self.bytes)
        } else {
            Err(CoreError::Reject(FailureId::S02))
        }
    }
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

    /// Every byte must have been read: trailing bytes are a parse failure (S-02).
    fn end(&self) -> Result<(), CoreError> {
        if self.at == self.bytes.len() {
            Ok(())
        } else {
            Err(CoreError::Reject(FailureId::S02))
        }
    }

    /// A boolean is 0 or 1 and nothing else.
    fn flag(&mut self) -> Result<bool, CoreError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(CoreError::Reject(FailureId::S02)),
        }
    }

    /// A count that may not exceed `most`.
    fn count(&mut self, most: usize) -> Result<usize, CoreError> {
        let n = usize::from(self.u8()?);
        if n > most {
            return Err(CoreError::Reject(FailureId::S02));
        }
        Ok(n)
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

    fn secret(&mut self) -> Result<SecretBytes<32>, CoreError> {
        let mut bytes = self.arr::<32>()?;
        let secret = SecretBytes::new(bytes);
        bytes.zeroize();
        Ok(secret)
    }

    fn entry(&mut self) -> Result<Entry, CoreError> {
        let mut wire = self.arr::<ENTRY_WIRE>()?;
        let entry = Entry::from_bytes(&wire, false);
        wire.zeroize();
        Ok(entry)
    }
}

/// The cold record: `RK` and both resync keys. Wiped when dropped.
pub(crate) fn encode_cold(
    role: Role,
    th: &[u8; 32],
    fp_i: &Fingerprint,
    fp_r: &Fingerprint,
    rk: &SecretBytes<32>,
    rsk_i2r: &SecretBytes<32>,
    rsk_r2i: &SecretBytes<32>,
) -> Result<Zeroizing<Vec<u8>>, CoreError> {
    let mut out = Out::new(COLD_LEN);
    out.u8(COLD_VERSION)?;
    out.u8(match role {
        Role::I => 0,
        Role::R => 1,
    })?;
    out.put(th)?;
    out.put(fp_i)?;
    out.put(fp_r)?;
    out.put(rk.expose())?;
    out.put(rsk_i2r.expose())?;
    out.put(rsk_r2i.expose())?;
    out.finish()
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
    let parts = ColdParts {
        role,
        th: input.arr()?,
        fp_i: input.arr()?,
        fp_r: input.arr()?,
        rk: input.secret()?,
        rsk_i2r: input.secret()?,
        rsk_r2i: input.secret()?,
    };
    input.end()?;
    Ok(parts)
}

/// The hot record. `lease_override` is the lease written before a block is
/// entered (§7.3 step 2). Wiped when dropped.
pub(crate) fn encode_hot(
    send: &SendChain,
    recv: &RecvChain,
    skipped: &Skipped,
    lease_override: Option<u32>,
) -> Result<Zeroizing<Vec<u8>>, CoreError> {
    let unused = send.unused();
    let (stored, indexes, bk) = recv.stored_parts();
    if stored.len() != indexes.len() {
        return Err(CoreError::Reject(FailureId::S02));
    }
    let size = HOT_FIXED
        + unused.len() * ENTRY_WIRE
        + stored.len() * STORED_WIRE
        + skipped.len() * SKIPPED_WIRE;
    let mut out = Out::new(size);
    out.u8(HOT_VERSION)?;
    let (epoch, block, index) = send.position();
    out.u32(epoch)?;
    out.u32(block)?;
    out.u8(index)?;
    out.u8(u8::from(send.entered()))?;
    out.u32(lease_override.unwrap_or_else(|| send.send_lease()))?;
    out.put(send.pending_key().expose())?;
    out.count(unused.len())?;
    for entry in unused {
        out.entry(entry)?;
    }
    out.u32(recv.epoch())?;
    out.u32(recv.current_block())?;
    out.put(bk.expose())?;
    out.count(stored.len())?;
    for (index, entry) in indexes.iter().zip(stored.iter()) {
        out.u8(*index)?;
        out.entry(entry)?;
    }
    out.count(skipped.len())?;
    for (epoch, counter, entry) in skipped.held() {
        out.u32(epoch)?;
        out.u32(counter)?;
        out.entry(entry)?;
    }
    out.finish()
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
    let per_block = usize::from(ENTRIES_PER_BLOCK);
    let epoch = input.u32()?;
    let block = input.u32()?;
    let index = input.u8()?;
    let entered = input.flag()?;
    let lease = input.u32()?;
    let pending = input.secret()?;
    let n = input.count(per_block)?;
    // A block that is not entered holds no entry and has used none. An entered
    // block holds exactly the entries it has not used. `block == MAX_BLOCK` is
    // a spent chain (§7.2), which sends nothing more.
    let consistent = if entered {
        block < MAX_BLOCK && usize::from(index) + n == per_block
    } else {
        block <= MAX_BLOCK && index == 0 && n == 0
    };
    if !consistent || lease > MAX_BLOCK {
        return Err(CoreError::Reject(FailureId::S02));
    }
    let mut entries = Vec::with_capacity(n);
    for _ in 0..n {
        entries.push(input.entry()?);
    }
    let send = SendChain::restored(epoch, block, index, entries, pending, entered, lease);
    let recv_epoch = input.u32()?;
    let b = input.u32()?;
    let bk = input.secret()?;
    let stored_n = input.count(per_block)?;
    let mut stored = Vec::with_capacity(stored_n);
    let mut stored_index = Vec::with_capacity(stored_n);
    for _ in 0..stored_n {
        stored_index.push(input.u8()?);
        stored.push(input.entry()?);
    }
    let recv = RecvChain::restored(recv_epoch, b, stored, stored_index, bk)?;
    let skip_n = input.count(SKIPPED_CAP)?;
    let mut skipped = Skipped::new();
    for _ in 0..skip_n {
        let skip_epoch = input.u32()?;
        let counter = input.u32()?;
        // The counter maximum is 2^24 - 1 (§7.2); one position is held once.
        if counter >= MAX_BLOCK * u32::from(ENTRIES_PER_BLOCK)
            || skipped.contains(skip_epoch, counter)
        {
            return Err(CoreError::Reject(FailureId::S02));
        }
        skipped.push(skip_epoch, counter, input.entry()?);
    }
    input.end()?;
    Ok(HotParts {
        send,
        recv,
        skipped,
    })
}
