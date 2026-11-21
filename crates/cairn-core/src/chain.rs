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
use crate::skipped::Skipped;

/// Entries derived from one block key (§2 "Message keys per block").
pub const ENTRIES_PER_BLOCK: u8 = 32;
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
    let mut info = Vec::with_capacity(LABEL_MSG.len() + 1);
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
        self.expands += u64::from(ENTRIES_PER_BLOCK) + 1;
        // Both assignments drop the old value in place, which wipes it there.
        self.pending_bk = next;
        self.entries = entries;
        self.block = block;
        self.entered = true;
        self.index = 0;
        self.send_lease = block.saturating_add(1);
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
            self.expands += 1;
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

pub struct RecvChain {
    epoch: u32,
    b: u32,
    stored: Vec<Entry>,
    stored_index: Vec<u8>,
    bk_b1: SecretBytes<32>,
    ram: Vec<Entry>,
    ram_index: Vec<u8>,
    bk_b2: SecretBytes<32>,
    expands: u64,
}

impl RecvChain {
    pub fn new(epoch: u32, chain_key: SecretBytes<32>) -> Result<Self, CoreError> {
        let mut chain = Self {
            epoch,
            b: 0,
            stored: Vec::new(),
            stored_index: Vec::new(),
            bk_b1: chain_key,
            ram: Vec::new(),
            ram_index: Vec::new(),
            bk_b2: SecretBytes::new([0u8; 32]),
            expands: 0,
        };
        chain.derive_initial()?;
        Ok(chain)
    }

    /// Restore the stored half. RAM for `b+1` is derived again (§7.5).
    ///
    /// Refused as a record that does not parse (S-02): a block at or beyond
    /// 2^19, an entry without its index, or indexes that are not below 32 and
    /// strictly increasing.
    pub fn restored(
        epoch: u32,
        b: u32,
        stored: Vec<Entry>,
        stored_index: Vec<u8>,
        bk_b1: SecretBytes<32>,
    ) -> Result<Self, CoreError> {
        let ordered = stored_index.windows(2).all(|pair| pair[0] < pair[1]);
        let in_block = stored_index
            .last()
            .is_none_or(|last| *last < ENTRIES_PER_BLOCK);
        if b >= MAX_BLOCK || stored.len() != stored_index.len() || !ordered || !in_block {
            return Err(CoreError::Reject(FailureId::S02));
        }
        let mut chain = Self {
            epoch,
            b,
            stored,
            stored_index,
            bk_b1,
            ram: Vec::new(),
            ram_index: Vec::new(),
            bk_b2: SecretBytes::new([0u8; 32]),
            expands: 0,
        };
        chain.fill_ram()?;
        Ok(chain)
    }

    fn derive_initial(&mut self) -> Result<(), CoreError> {
        self.expands += u64::from(ENTRIES_PER_BLOCK) + 1;
        let (entries, bk1) = derive_entries(&self.bk_b1)?;
        self.stored = entries;
        self.stored_index = (0..ENTRIES_PER_BLOCK).collect();
        self.bk_b1 = bk1;
        self.fill_ram()
    }

    fn fill_ram(&mut self) -> Result<(), CoreError> {
        if self.b.saturating_add(1) >= MAX_BLOCK {
            // No block lies beyond the last one (§7.2: `j < 2^19`), so there is
            // no look-ahead to hold and `b` can never pass it.
            self.ram = Vec::new();
            self.ram_index = Vec::new();
            return Ok(());
        }
        self.expands += u64::from(ENTRIES_PER_BLOCK) + 1;
        let (entries, bk2) = derive_entries(&self.bk_b1)?;
        self.ram = entries;
        self.ram_index = (0..ENTRIES_PER_BLOCK).collect();
        self.bk_b2 = bk2;
        Ok(())
    }

    pub fn current_block(&self) -> u32 {
        self.b
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    pub fn expands(&self) -> u64 {
        self.expands
    }

    /// Every held entry in table order: block `b`, then the look-ahead block.
    pub(crate) fn held(&self) -> impl Iterator<Item = (EntryRef, &Entry)> {
        let stored = self.stored_index.iter().zip(self.stored.iter());
        let ram = self.ram_index.iter().zip(self.ram.iter());
        stored
            .map(|(slot, entry)| (0u8, slot, entry))
            .chain(ram.map(|(slot, entry)| (1u8, slot, entry)))
            .map(|(ahead, slot, entry)| {
                (
                    EntryRef {
                        ahead,
                        index: *slot,
                    },
                    entry,
                )
            })
    }

    /// The message counter `n = 32 j + i` (§7.2) of a held entry.
    pub(crate) fn counter_of(&self, reference: EntryRef) -> u32 {
        counter_at(
            self.b.saturating_add(u32::from(reference.ahead)),
            reference.index,
        )
    }

    pub fn tags(&self) -> Vec<([u8; 4], EntryRef)> {
        self.held()
            .map(|(reference, entry)| (entry.tag(), reference))
            .collect()
    }

    pub fn peek(&self, reference: EntryRef) -> Option<&Entry> {
        let (indexes, entries) = match reference.ahead {
            0 => (&self.stored_index, &self.stored),
            1 => (&self.ram_index, &self.ram),
            _ => return None,
        };
        let at = indexes.iter().position(|index| *index == reference.index)?;
        entries.get(at)
    }

    /// Erase the entry `reference` names: it has opened a frame. An entry of
    /// block `b+1` also sets `b := b+1`, and the unused entries of the old
    /// block become skipped keys (§7.5). An entry that is not held is M-03 and
    /// changes nothing.
    pub fn take(&mut self, reference: EntryRef, skipped: &mut Skipped) -> Result<(), CoreError> {
        match reference.ahead {
            0 => erase_slot(&mut self.stored, &mut self.stored_index, reference.index),
            1 => {
                erase_slot(&mut self.ram, &mut self.ram_index, reference.index)?;
                self.advance_block(skipped)
            }
            _ => Err(CoreError::Reject(FailureId::M03)),
        }
    }

    /// Move every stored entry of `block` to the skipped window, wiping each
    /// slot it leaves. Highest index first, as the window is filled.
    fn park_block(
        epoch: u32,
        block: u32,
        entries: &mut Vec<Entry>,
        indexes: &mut Vec<u8>,
        skipped: &mut Skipped,
    ) {
        for (index, entry) in indexes.iter().zip(entries.iter_mut()).rev() {
            skipped.push(epoch, counter_at(block, *index), entry.move_out());
        }
        entries.clear();
        indexes.clear();
    }

    fn advance_block(&mut self, skipped: &mut Skipped) -> Result<(), CoreError> {
        Self::park_block(
            self.epoch,
            self.b,
            &mut self.stored,
            &mut self.stored_index,
            skipped,
        );
        self.stored = core::mem::take(&mut self.ram);
        self.stored_index = core::mem::take(&mut self.ram_index);
        self.b = self.b.saturating_add(1);
        // `BK_(b+2)` becomes `BK_(b+1)`; the place it leaves is overwritten.
        self.bk_b1 = core::mem::replace(&mut self.bk_b2, SecretBytes::new([0u8; 32]));
        self.fill_ram()
    }

    /// Move to `block` for an authenticated RESYNC. `block <= b + 1` changes
    /// nothing and hashes nothing (§7.6: only `j' > b + 1` walks). The walk is
    /// one `Expand` per block, then the entries of the landing block.
    pub fn jump_to(&mut self, block: u32, skipped: &mut Skipped) -> Result<(), CoreError> {
        if block >= MAX_BLOCK {
            return Err(CoreError::Reject(FailureId::M07));
        }
        if block <= self.b.saturating_add(1) {
            return Ok(());
        }
        let distance = block - self.b;
        if distance > MAX_JUMP {
            return Err(CoreError::Reject(FailureId::M07));
        }
        // Everything that can fail is derived before anything is changed.
        let steps = distance - 2;
        let mut walked: Option<SecretBytes<32>> = None;
        for _ in 0..steps {
            let from = walked.as_ref().unwrap_or(&self.bk_b2);
            walked = Some(expand32(from, LABEL_CHAIN_NEXT.as_bytes())?);
        }
        let (entries, next) = derive_entries(walked.as_ref().unwrap_or(&self.bk_b2))?;
        self.expands += u64::from(steps) + u64::from(ENTRIES_PER_BLOCK) + 1;
        Self::park_block(
            self.epoch,
            self.b,
            &mut self.stored,
            &mut self.stored_index,
            skipped,
        );
        Self::park_block(
            self.epoch,
            self.b.saturating_add(1),
            &mut self.ram,
            &mut self.ram_index,
            skipped,
        );
        self.b = block;
        self.stored = entries;
        self.stored_index = (0..ENTRIES_PER_BLOCK).collect();
        self.bk_b1 = next;
        self.fill_ram()
    }

    /// The stored half, for the hot record: entries of block `b` with their
    /// indexes, and `BK_(b+1)`.
    pub(crate) fn stored_parts(&self) -> (&[Entry], &[u8], &SecretBytes<32>) {
        (&self.stored, &self.stored_index, &self.bk_b1)
    }
}

/// Wipe and remove the entry with index `index`. Not held: M-03, nothing changed.
fn erase_slot(entries: &mut Vec<Entry>, indexes: &mut Vec<u8>, index: u8) -> Result<(), CoreError> {
    let at = indexes
        .iter()
        .position(|slot| *slot == index)
        .ok_or(CoreError::Reject(FailureId::M03))?;
    let Some(entry) = entries.get_mut(at) else {
        return Err(CoreError::Reject(FailureId::M03));
    };
    entry.wipe();
    remove_wiped(entries, at);
    indexes.remove(at);
    Ok(())
}
