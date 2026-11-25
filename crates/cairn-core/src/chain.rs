//! Sending and receiving hash chains of specification §7.2 and §7.5.
//!
//! Entering block `j` derives its 32 entries and `BK_(j+1)`, then erases `BK_j`.
//! A receive chain stores the unused entries of block `b` and `BK_(b+1)`. The
//! entries of `b+1` and `BK_(b+2)` exist only in RAM.
//!
//! Entries are wiped where they lie. A used entry is overwritten in its slot
//! before the slot is given up, and an entry that moves to the skipped window
//! is copied out and then overwritten, so no vector here ever frees or keeps a
//! second copy of a key.

use alloc::vec::Vec;
use cairn_primitives::{hkdf_expand_sha256, SecretBytes};
use zeroize::Zeroize;

use crate::error::{CoreError, FailureId};
use crate::frame::{remove_wiped, Entry};
use crate::labels::{LABEL_CHAIN_NEXT, LABEL_MSG};

mod recv;

pub use recv::RecvChain;

/// Entries derived from one block key (§2 "Message keys per block").
pub const ENTRIES_PER_BLOCK: u8 = 32;
/// The `Expand` calls that derive one block: its entries and the next key.
const BLOCK_EXPANDS: u64 = ENTRIES_PER_BLOCK as u64 + 1;
/// Block index must stay below this (§7.2: `j < 2^19`).
pub const MAX_BLOCK: u32 = 1 << 19;
/// A RESYNC may move `b` this many blocks: the receiver window holds resync
/// tags "for j from w to b + 256" (§7.6 Receiver window). The walk from the
/// held `BK_(b+2)` is then at most 254 `Expand` calls, inside the "at most
/// 255" of §7.6 On receipt.
pub const MAX_JUMP: u32 = 256;

/// Which held entry a tag named.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EntryRef {
    /// 0 is block `b`, 1 is block `b+1`.
    pub ahead: u8,
    pub index: u8,
}

/// The message counter `n = 32 j + i` of §7.2. It cannot overflow for a
/// block below 2^19; the arithmetic saturates all the same.
pub(crate) fn counter_at(block: u32, index: u8) -> u32 {
    block
        .saturating_mul(u32::from(ENTRIES_PER_BLOCK))
        .saturating_add(u32::from(index))
}

fn expand32(key: &SecretBytes<32>, info: &[u8]) -> Result<SecretBytes<32>, CoreError> {
    let mut out = [0u8; 32];
    hkdf_expand_sha256(key, info, &mut out).map_err(CoreError::Prim)?;
    let secret = SecretBytes::new(out);
    out.zeroize();
    Ok(secret)
}

/// `entry(j, i) = Expand(BK_j, "cairn/v1/msg" || u8(i), 48)` for `i = 0..31`,
/// and `BK_(j+1) = Expand(BK_j, "cairn/v1/chain/next", 32)` (§7.2).
fn derive_entries(bk: &SecretBytes<32>) -> Result<(Vec<Entry>, SecretBytes<32>), CoreError> {
    let mut info = Vec::with_capacity(LABEL_MSG.len().saturating_add(1));
    info.extend_from_slice(LABEL_MSG.as_bytes());
    // The capacity is exact, so filling the vector never moves it.
    let mut entries = Vec::with_capacity(usize::from(ENTRIES_PER_BLOCK));
    for index in 0..ENTRIES_PER_BLOCK {
        info.truncate(LABEL_MSG.len());
        info.push(index);
        let mut out = [0u8; 48];
        if let Err(error) = hkdf_expand_sha256(bk, &info, &mut out) {
            out.zeroize();
            return Err(CoreError::Prim(error));
        }
        entries.push(Entry::from_bytes(&out, false));
        out.zeroize();
    }
    let next = expand32(bk, LABEL_CHAIN_NEXT.as_bytes())?;
    Ok((entries, next))
}

/// True when `a` and `b` are equal, in time that does not depend on where they differ.
fn secret_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    core::hint::black_box(diff) == 0
}

pub struct SendChain {
    epoch: u32,
    block: u32,
    index: u8,
    /// The unused entries of the entered block, next one first.
    entries: Vec<Entry>,
    /// `BK` of the block that has not been entered yet. After entry it is `BK_(j+1)`.
    pending_bk: SecretBytes<32>,
    entered: bool,
    send_lease: u32,
    expands: u64,
}

impl SendChain {
    pub fn new(epoch: u32, chain_key: SecretBytes<32>) -> Self {
        Self {
            epoch,
            block: 0,
            index: 0,
            entries: Vec::new(),
            pending_bk: chain_key,
            entered: false,
            send_lease: 0,
            expands: 0,
        }
    }

    /// A chain restored from the store, already at `block` with `pending_bk` the
    /// key of the block that has not been entered. `index` entries of an entered
    /// block are passed in `entries` (the unused tail).
    pub fn restored(
        epoch: u32,
        block: u32,
        index: u8,
        entries: Vec<Entry>,
        pending_bk: SecretBytes<32>,
        entered: bool,
        send_lease: u32,
    ) -> Self {
        Self {
            epoch,
            block,
            index,
            entries,
            pending_bk,
            entered,
            send_lease,
            expands: 0,
        }
    }

    pub fn position(&self) -> (u32, u32, u8) {
        (self.epoch, self.block, self.index)
    }

    pub fn send_lease(&self) -> u32 {
        self.send_lease
    }

    pub fn entered(&self) -> bool {
        self.entered
    }

    /// Record that `lease` is (about to be) the stored lease. The lease never
    /// decreases, so every later commit of this chain writes at least it
    /// (ruling G3: a commit must not write an older lease back over a newer one).
    pub(crate) fn raise_lease(&mut self, lease: u32) {
        self.send_lease = self.send_lease.max(lease);
    }

    pub fn expands(&self) -> u64 {
        self.expands
    }

    /// True when the held block key is `bytes`. Used to show `BK_j` was erased.
    /// The comparison is constant-time.
    pub fn holds_block_key(&self, bytes: &[u8; 32]) -> bool {
        secret_eq(self.pending_bk.expose(), bytes)
    }

    pub fn remaining_tags(&self) -> Vec<[u8; 4]> {
        self.entries.iter().map(Entry::tag).collect()
    }

    /// The unused entries, next one first, for the hot record.
    pub(crate) fn unused(&self) -> &[Entry] {
        &self.entries
    }

    /// The held block key, for the hot record.
    pub(crate) fn pending_key(&self) -> &SecretBytes<32> {
        &self.pending_bk
    }

    /// Where the next entry lies: `(block, index, enters)`. `enters` is true
    /// when taking it enters `block`, so `send_lease = block + 1` must be stored
    /// first (§7.3 step 2). Changes nothing. At the counter limit of §7.2
    /// (block index `j < 2^19`) it is M-10.
    pub fn next_position(&self) -> Result<(u32, u8, bool), CoreError> {
        let (block, index, enters) = if !self.entered {
            (self.block, 0, true)
        } else if self.entries.is_empty() {
            (self.block.saturating_add(1), 0, true)
        } else {
            (self.block, self.index, false)
        };
        if block >= MAX_BLOCK {
            return Err(CoreError::Reject(FailureId::M10));
        }
        Ok((block, index, enters))
    }

    /// Enter the block the next entry lies in, if it is not entered yet: derive
    /// its 32 entries and the next block key, and erase its own key (§7.2).
    /// `true` when this call entered a block. A failure changes nothing.
    pub(crate) fn enter(&mut self) -> Result<bool, CoreError> {
        let (block, _, enters) = self.next_position()?;
        if !enters {
            return Ok(false);
        }
        // `pending_bk` is the key of `block` in both cases: a block that was
        // never entered, or the one after a block whose entries are all used.
        let (entries, next) = derive_entries(&self.pending_bk)?;
        self.expands = self.expands.saturating_add(BLOCK_EXPANDS);
        // Both assignments drop the old value in place, which wipes it there.
        self.pending_bk = next;
        self.entries = entries;
        self.block = block;
        self.entered = true;
        self.index = 0;
        self.raise_lease(block.saturating_add(1));
        Ok(true)
    }

    /// The next entry, left where it lies, entering its block first if needed.
    /// The flag is true when this call entered a block.
    pub(crate) fn front(&mut self) -> Result<(&Entry, bool), CoreError> {
        let entered_now = self.enter()?;
        match self.entries.first() {
            Some(entry) => Ok((entry, entered_now)),
            None => Err(CoreError::Reject(FailureId::M10)),
        }
    }

    /// Erase the entry `front` returned and advance the position (§7.3 step 4).
    pub(crate) fn erase_front(&mut self) {
        if let Some(entry) = self.entries.first_mut() {
            entry.wipe();
            remove_wiped(&mut self.entries, 0);
            self.index = self.index.saturating_add(1);
        }
    }

    /// Next entry. `true` means this call entered a new block, so the lease
    /// `block + 1` must already be stored (§7.3 step 2).
    pub fn next_entry(&mut self) -> Result<(Entry, bool), CoreError> {
        let (entry, entered_now) = {
            let (front, entered_now) = self.front()?;
            (front.duplicate(), entered_now)
        };
        self.erase_front();
        Ok((entry, entered_now))
    }

    /// Drop the rest of the current block and aim at the next one (§7.5 lease, §7.6).
    /// A chain that has passed its last block (§7.2) is M-10 and stays as it is.
    pub fn skip_to_next_block(&mut self) -> Result<(), CoreError> {
        if self.block >= MAX_BLOCK {
            return Err(CoreError::Reject(FailureId::M10));
        }
        if !self.entered {
            let next = expand32(&self.pending_bk, LABEL_CHAIN_NEXT.as_bytes())?;
            self.expands = self.expands.saturating_add(1);
            self.pending_bk = next;
        }
        // Dropping the entries wipes each one where it lies.
        self.entries.clear();
        self.block = self.block.saturating_add(1);
        self.entered = false;
        self.index = 0;
        Ok(())
    }
}
