//! The receiving chain of specification §7.5: block `b` stored, block `b+1`
//! and `BK_(b+2)` in RAM, and the move of unused entries to the skipped window.

use alloc::vec::Vec;
use cairn_primitives::SecretBytes;

use super::{
    counter_at, derive_entries, expand32, EntryRef, BLOCK_EXPANDS, ENTRIES_PER_BLOCK, MAX_BLOCK,
    MAX_JUMP,
};
use crate::error::{CoreError, FailureId};
use crate::frame::{remove_wiped, Entry};
use crate::labels::LABEL_CHAIN_NEXT;
use crate::skipped::Skipped;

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

    /// A chain without entries whose keys are zero: what is left in a slot a
    /// chain was moved out of.
    pub(crate) fn blank() -> Self {
        Self {
            epoch: 0,
            b: 0,
            stored: Vec::new(),
            stored_index: Vec::new(),
            bk_b1: SecretBytes::new([0u8; 32]),
            ram: Vec::new(),
            ram_index: Vec::new(),
            bk_b2: SecretBytes::new([0u8; 32]),
            expands: 0,
        }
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
        let ordered = stored_index.is_sorted_by(|low, high| low < high);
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
        self.expands = self.expands.saturating_add(BLOCK_EXPANDS);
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
        self.expands = self.expands.saturating_add(BLOCK_EXPANDS);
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

    /// Take the entry `reference` names out of the chain: it has opened a
    /// frame. Its slot is wiped; the returned copy is wiped when dropped. An
    /// entry of block `b+1` also sets `b := b+1`, and the unused entries of the
    /// old block become skipped keys (§7.5). An entry that is not held is M-03
    /// and changes nothing.
    pub fn take(&mut self, reference: EntryRef, skipped: &mut Skipped) -> Result<Entry, CoreError> {
        match reference.ahead {
            0 => erase_slot(&mut self.stored, &mut self.stored_index, reference.index),
            1 => {
                let entry = erase_slot(&mut self.ram, &mut self.ram_index, reference.index)?;
                self.advance_block(skipped)?;
                Ok(entry)
            }
            _ => Err(CoreError::Reject(FailureId::M03)),
        }
    }

    /// Move every stored entry of `block` to the skipped window, wiping each
    /// slot it leaves, lowest index first: the record lists skipped rows in
    /// counter order (unit `f0-hot-prefix-is-m2-layout`). Eviction takes the
    /// lowest counter of the oldest epoch by search (§7.5), so the order of
    /// insertion does not change which keys are kept.
    fn park_block(
        epoch: u32,
        block: u32,
        entries: &mut Vec<Entry>,
        indexes: &mut Vec<u8>,
        skipped: &mut Skipped,
    ) {
        for (index, entry) in indexes.iter().zip(entries.iter_mut()) {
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
        let distance = block.saturating_sub(self.b);
        if distance > MAX_JUMP {
            return Err(CoreError::Reject(FailureId::M07));
        }
        // Everything that can fail is derived before anything is changed.
        let steps = distance.saturating_sub(2);
        let mut walked: Option<SecretBytes<32>> = None;
        for _ in 0..steps {
            let from = walked.as_ref().unwrap_or(&self.bk_b2);
            walked = Some(expand32(from, LABEL_CHAIN_NEXT.as_bytes())?);
        }
        let (entries, next) = derive_entries(walked.as_ref().unwrap_or(&self.bk_b2))?;
        self.expands = self
            .expands
            .saturating_add(u64::from(steps))
            .saturating_add(BLOCK_EXPANDS);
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

    /// How many unused entries of block `b` are stored (line 590: a retained
    /// chain's count toward the skipped-key cap).
    pub(crate) fn stored_count(&self) -> usize {
        self.stored.len()
    }

    /// The counter of the lowest unused entry of block `b`.
    pub(crate) fn lowest_stored(&self) -> Option<u32> {
        let index = self.stored_index.first()?;
        Some(counter_at(self.b, *index))
    }

    /// Erase the entry `lowest_stored` names, where it lies (line 586).
    pub(crate) fn erase_lowest_stored(&mut self) {
        if let Some(entry) = self.stored.first_mut() {
            entry.wipe();
            remove_wiped(&mut self.stored, 0);
            remove_wiped(&mut self.stored_index, 0);
        }
    }

    /// The stored half, for the hot record: entries of block `b` with their
    /// indexes, and `BK_(b+1)`.
    pub(crate) fn stored_parts(&self) -> (&[Entry], &[u8], &SecretBytes<32>) {
        (&self.stored, &self.stored_index, &self.bk_b1)
    }
}

/// Copy out, wipe and remove the entry with index `index`. Not held: M-03, nothing changed.
fn erase_slot(
    entries: &mut Vec<Entry>,
    indexes: &mut Vec<u8>,
    index: u8,
) -> Result<Entry, CoreError> {
    let at = indexes
        .iter()
        .position(|slot| *slot == index)
        .ok_or(CoreError::Reject(FailureId::M03))?;
    let Some(entry) = entries.get_mut(at) else {
        return Err(CoreError::Reject(FailureId::M03));
    };
    let taken = entry.move_out();
    remove_wiped(entries, at);
    indexes.remove(at);
    Ok(taken)
}
