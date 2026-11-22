//! In-memory flash: erase sectors of key slots and two record slots per id.
//!
//! `fail_at` makes one mutation, and every later one, return [`MediumError::PowerLoss`].
//! With `torn` set, that mutation programs the first half of the bytes and then
//! loses power. [`MemMedium::reboot`] clears the fault and keeps the bytes.
//!
//! Destroying a key slot programs it to zero (§8 "Destroying a key slot",
//! case a). A zero slot is not an erased location, so a ring that has run out
//! of erased locations reclaims a sector, as flash does:
//!
//! - a sector whose slots are all destroyed or erased is erased;
//! - otherwise, for a sector that still holds live slots, each live slot is
//!   first programmed into an erased location of another sector and only then
//!   is the sector erased (§8 case b). A live key is never erased while its
//!   only copy is in that sector.
//!
//! Every program and every sector erase of a reclaim is one counted mutation
//! and one [`MemOp`] in the log, so `fail_at` can land on each of them. A
//! reclaim changes the address of the slots it moves. It runs inside
//! `write_key_slot`, and starts while one sector's worth of erased locations
//! is still left: a ring that waits until it is full can end with a live slot
//! in every sector and nowhere to copy one to.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use zeroize::Zeroize;

use crate::keyring::KEY_SLOT_LEN;
use crate::medium::{Medium, MediumError, RecordSlot, SlotAddr};

/// A read the in-memory medium fails with [`MediumError::Io`], armed with
/// [`MemMedium::fail_reads`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadFault {
    /// Both slots of this record id cannot be read. Because the listing reads
    /// every record slot, [`Medium::record_ids`] fails as well.
    Record(u16),
    /// The key location at this address cannot be read. [`Medium::key_slots`]
    /// returns the whole ring, so the call fails.
    KeySlot(SlotAddr),
    /// The listing of record ids cannot be completed. Slot reads still work.
    RecordIds,
}

/// The armed read faults. Behind a `Box` in [`MemMedium`], which tests move by
/// value and return inside errors, so that the medium stays small.
struct ReadFaults(Vec<ReadFault>);

/// One change the medium made, in order. `complete` is false when power failed
/// halfway through the program. The log is a test instrument: it keeps the
/// bytes that were programmed, including wrapping keys, so a test can see that
/// a generation was sealed only once. A device medium must not keep such a log.
///
/// Not `Clone` and not `Copy`: an entry is a copy of a key, wiped when the
/// medium is dropped. `Debug` prints which step it was and never the bytes.
pub enum MemOp {
    WriteKeySlot {
        addr: SlotAddr,
        bytes: [u8; KEY_SLOT_LEN],
        complete: bool,
    },
    DestroyKeySlot {
        addr: SlotAddr,
        complete: bool,
    },
    WriteRecord {
        record_id: u16,
        slot: RecordSlot,
        bytes: Vec<u8>,
        complete: bool,
    },
    DestroyRecord {
        record_id: u16,
        slot: RecordSlot,
        complete: bool,
    },
    /// One erase of a whole sector of the key ring. When `complete` is false
    /// power failed during the erase: the first half of the sector's slots are
    /// erased and the rest are left partly erased, which is neither their old
    /// content nor an erased location.
    EraseSector {
        sector: u16,
        complete: bool,
    },
}

impl core::fmt::Debug for MemOp {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            MemOp::WriteKeySlot { addr, complete, .. } => f
                .debug_struct("WriteKeySlot")
                .field("addr", addr)
                .field("bytes", &"redacted")
                .field("complete", complete)
                .finish(),
            MemOp::DestroyKeySlot { addr, complete } => f
                .debug_struct("DestroyKeySlot")
                .field("addr", addr)
                .field("complete", complete)
                .finish(),
            MemOp::WriteRecord {
                record_id,
                slot,
                bytes,
                complete,
            } => f
                .debug_struct("WriteRecord")
                .field("record_id", record_id)
                .field("slot", slot)
                .field("bytes", &"redacted")
                .field("len", &bytes.len())
                .field("complete", complete)
                .finish(),
            MemOp::DestroyRecord {
                record_id,
                slot,
                complete,
            } => f
                .debug_struct("DestroyRecord")
                .field("record_id", record_id)
                .field("slot", slot)
                .field("complete", complete)
                .finish(),
            MemOp::EraseSector { sector, complete } => f
                .debug_struct("EraseSector")
                .field("sector", sector)
                .field("complete", complete)
                .finish(),
        }
    }
}

impl MemOp {
    fn wipe(&mut self) {
        match self {
            MemOp::WriteKeySlot { bytes, .. } => bytes.zeroize(),
            MemOp::WriteRecord { bytes, .. } => bytes.zeroize(),
            MemOp::DestroyKeySlot { .. }
            | MemOp::DestroyRecord { .. }
            | MemOp::EraseSector { .. } => {}
        }
    }
}

struct Cell {
    bytes: [u8; KEY_SLOT_LEN],
}

impl Cell {
    fn erased() -> Self {
        Self {
            bytes: [0xff; KEY_SLOT_LEN],
        }
    }

    fn is_erased(&self) -> bool {
        self.bytes.iter().all(|byte| *byte == 0xff)
    }

    /// Destroyed: programmed to zero.
    fn is_blank(&self) -> bool {
        self.bytes.iter().all(|byte| *byte == 0)
    }

    /// Programmed and not destroyed. The medium does not check a slot, so a
    /// torn slot counts: it is the store's to destroy.
    fn is_live(&self) -> bool {
        !self.is_erased() && !self.is_blank()
    }
}

struct Sector {
    slots: Vec<Cell>,
}

/// Host double of the key ring and the record slots.
pub struct MemMedium {
    sectors: Vec<Sector>,
    records: BTreeMap<u16, [Option<Vec<u8>>; 2]>,
    log: Vec<MemOp>,
    /// Mutations that have been accepted, including a torn one.
    mutations: u64,
    fail_at: Option<u64>,
    torn: bool,
    dead: bool,
    /// Armed read faults, cleared by `reboot`.
    read_faults: Box<ReadFaults>,
}

impl MemMedium {
    /// `sectors` erase sectors of `slots_per_sector` key slots each, all erased.
    /// Zero sizes are accepted and then every key write fails with
    /// [`MediumError::NoErasedLocation`].
    #[must_use]
    pub fn new(sectors: u16, slots_per_sector: u16) -> Self {
        let slots_per_sector = usize::from(slots_per_sector);
        let sectors = (0..sectors)
            .map(|_| Sector {
                slots: (0..slots_per_sector).map(|_| Cell::erased()).collect(),
            })
            .collect();
        Self {
            sectors,
            records: BTreeMap::new(),
            log: Vec::new(),
            mutations: 0,
            fail_at: None,
            torn: false,
            dead: false,
            read_faults: Box::new(ReadFaults(Vec::new())),
        }
    }

    /// Arm a read fault. The reads it names return [`MediumError::Io`], count
    /// no mutation and log nothing, until [`MemMedium::reboot`] clears every
    /// armed fault (a reboot models a fresh power-up of the part). Several
    /// may be armed at once. [`MemMedium::dump`] is not affected: it is the
    /// attacker's view of the chip and reads everything.
    pub fn fail_reads(&mut self, fault: ReadFault) {
        self.read_faults.0.push(fault);
    }

    fn ring_unreadable(&self) -> bool {
        self.read_faults.0.iter().any(|fault| match fault {
            ReadFault::KeySlot(at) => self
                .sectors
                .get(usize::from(at.sector))
                .is_some_and(|sector| usize::from(at.index) < sector.slots.len()),
            _ => false,
        })
    }

    /// The mutation whose index is `nth_mutation` (the first mutation is 0),
    /// and every later one, returns [`MediumError::PowerLoss`]. When `torn` is
    /// set, that one mutation programs half of its bytes first.
    pub fn fail_at(&mut self, nth_mutation: u64, torn: bool) {
        self.fail_at = Some(nth_mutation);
        self.torn = torn;
        self.dead = false;
    }

    /// Mutations accepted so far, including a torn mutation.
    #[must_use]
    pub fn mutations(&self) -> u64 {
        self.mutations
    }

    /// Program order since this medium was created. [`Self::reboot`] keeps it.
    #[must_use]
    pub fn op_log(&self) -> &[MemOp] {
        &self.log
    }

    /// Every byte still on the medium: key slots in sector order (erased slots
    /// are `0xff`, destroyed slots are `0x00`), then each programmed record.
    #[must_use]
    pub fn dump(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for sector in &self.sectors {
            for slot in &sector.slots {
                out.extend_from_slice(&slot.bytes);
            }
        }
        for slots in self.records.values() {
            for bytes in slots.iter().flatten() {
                out.extend_from_slice(bytes);
            }
        }
        out
    }

    /// Power returns. Bytes and the operation log stay; the fault is cleared.
    #[must_use]
    pub fn reboot(mut self) -> Self {
        self.dead = false;
        self.fail_at = None;
        self.torn = false;
        self.read_faults.0.clear();
        self
    }

    fn gate(&mut self) -> Result<bool, MediumError> {
        if self.dead {
            return Err(MediumError::PowerLoss);
        }
        if self.fail_at == Some(self.mutations) {
            self.mutations += 1;
            self.dead = true;
            if self.torn {
                return Ok(true);
            }
            return Err(MediumError::PowerLoss);
        }
        Ok(false)
    }

    fn count(&mut self) {
        self.mutations += 1;
    }

    fn cell_mut(&mut self, addr: SlotAddr) -> Result<&mut Cell, MediumError> {
        self.sectors
            .get_mut(usize::from(addr.sector))
            .and_then(|sector| sector.slots.get_mut(usize::from(addr.index)))
            .ok_or(MediumError::Io)
    }

    fn find_erased(&self, forbidden: Option<u16>, avoid: Option<u16>) -> Option<SlotAddr> {
        for (sector_index, sector) in self.sectors.iter().enumerate() {
            let id = Some(u16::try_from(sector_index).unwrap_or(u16::MAX));
            if forbidden == id || avoid == id {
                continue;
            }
            for (index, slot) in sector.slots.iter().enumerate() {
                if slot.is_erased() {
                    return Some(SlotAddr {
                        sector: u16::try_from(sector_index).unwrap_or(u16::MAX),
                        index: u16::try_from(index).unwrap_or(u16::MAX),
                    });
                }
            }
        }
        None
    }

    /// A sector outside `forbidden` and `avoid` with nothing live in it and
    /// at least one destroyed slot: erasing it loses nothing.
    fn spent_sector(&self, forbidden: Option<u16>, avoid: Option<u16>) -> Option<u16> {
        self.sectors.iter().enumerate().find_map(|(index, sector)| {
            let id = u16::try_from(index).ok()?;
            if forbidden == Some(id) || avoid == Some(id) {
                return None;
            }
            let spent =
                sector.slots.iter().any(Cell::is_blank) && !sector.slots.iter().any(Cell::is_live);
            spent.then_some(id)
        })
    }

    /// True when a sector other than `sector` holds the same bytes: an earlier
    /// reclaim of `sector` copied this slot out and lost power before its erase.
    fn has_copy_elsewhere(&self, sector: u16, bytes: &[u8; KEY_SLOT_LEN]) -> bool {
        self.sectors.iter().enumerate().any(|(index, other)| {
            u16::try_from(index).ok() != Some(sector)
                && other.slots.iter().any(|slot| slot.bytes == *bytes)
        })
    }

    /// Indices of the live slots of `sector` whose only copy is in it.
    fn slots_to_move(&self, sector: u16) -> Vec<usize> {
        let Some(found) = self.sectors.get(usize::from(sector)) else {
            return Vec::new();
        };
        found
            .slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.is_live() && !self.has_copy_elsewhere(sector, &slot.bytes))
            .map(|(index, _)| index)
            .collect()
    }

    fn erased_outside(&self, sector: u16) -> usize {
        self.sectors
            .iter()
            .enumerate()
            .filter(|(index, _)| u16::try_from(*index).ok() != Some(sector))
            .map(|(_, other)| other.slots.iter().filter(|slot| slot.is_erased()).count())
            .sum()
    }

    /// A sector outside `excluded` that still holds live slots, whose erase
    /// would free a location, and whose live slots all fit into erased
    /// locations of other sectors (§8 case b).
    fn crowded_sector(&self, excluded: [Option<u16>; 2]) -> Option<u16> {
        self.sectors.iter().enumerate().find_map(|(index, sector)| {
            let id = u16::try_from(index).ok()?;
            if excluded.contains(&Some(id)) {
                return None;
            }
            let to_move = self.slots_to_move(id).len();
            let live = sector.slots.iter().filter(|slot| slot.is_live()).count();
            let frees = sector.slots.iter().any(Cell::is_blank) || to_move < live;
            (frees && to_move <= self.erased_outside(id)).then_some(id)
        })
    }

    /// Program one key slot. One counted mutation, one log entry.
    fn program_slot(
        &mut self,
        addr: SlotAddr,
        bytes: &[u8; KEY_SLOT_LEN],
    ) -> Result<SlotAddr, MediumError> {
        let torn = self.gate()?;
        if !torn {
            self.count();
        }
        let stored = if torn {
            let mut partial = [0xff; KEY_SLOT_LEN];
            let half = KEY_SLOT_LEN / 2;
            partial[..half].copy_from_slice(&bytes[..half]);
            partial
        } else {
            *bytes
        };
        self.cell_mut(addr)?.bytes = stored;
        self.log.push(MemOp::WriteKeySlot {
            addr,
            bytes: stored,
            complete: !torn,
        });
        if torn {
            Err(MediumError::PowerLoss)
        } else {
            Ok(addr)
        }
    }

    /// Erase one sector. One counted mutation, one log entry. A torn erase
    /// erases the first half of the slots and leaves the others partly erased.
    fn erase_sector(&mut self, sector: u16) -> Result<(), MediumError> {
        let torn = self.gate()?;
        if !torn {
            self.count();
        }
        let found = self
            .sectors
            .get_mut(usize::from(sector))
            .ok_or(MediumError::Io)?;
        let whole = if torn {
            found.slots.len() / 2
        } else {
            found.slots.len()
        };
        for (index, slot) in found.slots.iter_mut().enumerate() {
            if index < whole {
                slot.bytes.zeroize();
                *slot = Cell::erased();
            } else {
                // An erase moves bits towards one; half done, some have moved.
                for byte in &mut slot.bytes {
                    *byte |= 0xf0;
                }
            }
        }
        self.log.push(MemOp::EraseSector {
            sector,
            complete: !torn,
        });
        if torn {
            Err(MediumError::PowerLoss)
        } else {
            Ok(())
        }
    }

    /// §8 case b: copy every live slot of `sector` that has no copy elsewhere
    /// into an erased location of another sector. The sector is erased by the
    /// caller afterwards, never before.
    fn move_live_slots_out(&mut self, sector: u16) -> Result<(), MediumError> {
        for index in self.slots_to_move(sector) {
            let mut bytes = self
                .sectors
                .get(usize::from(sector))
                .and_then(|found| found.slots.get(index))
                .map(|slot| slot.bytes)
                .ok_or(MediumError::Io)?;
            let target = self.find_erased(Some(sector), None);
            let moved = match target {
                Some(addr) => self.program_slot(addr, &bytes).map(|_| ()),
                None => Err(MediumError::NoErasedLocation),
            };
            bytes.zeroize();
            moved?;
        }
        Ok(())
    }

    /// An erased location for a new slot, reclaiming a sector when the ring
    /// has none. `Ok(None)` when there is no room: nothing was changed.
    fn make_room(
        &mut self,
        forbidden: Option<u16>,
        avoid: Option<u16>,
    ) -> Result<Option<SlotAddr>, MediumError> {
        // The wish is granted when an erased location, or a sector with no
        // live slot to erase, satisfies it. Otherwise only the rule holds.
        if avoid.is_some() {
            if let Some(addr) = self.find_erased(forbidden, avoid) {
                return Ok(Some(addr));
            }
            if let Some(sector) = self.spent_sector(forbidden, avoid) {
                self.erase_sector(sector)?;
                return Ok(self.find_erased(forbidden, avoid));
            }
        }
        if let Some(addr) = self.find_erased(forbidden, None) {
            return Ok(Some(addr));
        }
        if let Some(sector) = self.spent_sector(forbidden, None) {
            self.erase_sector(sector)?;
            return Ok(self.find_erased(forbidden, None));
        }
        if let Some(sector) = self.crowded_sector([forbidden, None]) {
            self.move_live_slots_out(sector)?;
            self.erase_sector(sector)?;
            return Ok(self.find_erased(forbidden, None));
        }
        Ok(None)
    }

    fn erased_total(&self) -> usize {
        self.sectors
            .iter()
            .map(|sector| sector.slots.iter().filter(|slot| slot.is_erased()).count())
            .sum()
    }

    /// Reclaim before the ring runs dry. A ring that waits until it has no
    /// erased location can end with a live slot in every sector and nowhere to
    /// copy one to, which no later step can undo. So while one sector's worth
    /// of erased locations or fewer is left, sectors that can be reclaimed
    /// are: first those with nothing live, then those whose live slots fit
    /// elsewhere (§8 case b). The sectors in `pinned` hold the slots the
    /// caller named and are not emptied, so those slots stay where the caller
    /// saw them. Each pass erases a sector that had a destroyed or duplicated
    /// slot, so the loop ends.
    fn keep_reserve(&mut self, pinned: [Option<u16>; 2]) -> Result<(), MediumError> {
        let reserve = self
            .sectors
            .iter()
            .map(|sector| sector.slots.len())
            .max()
            .unwrap_or(0);
        while self.erased_total() <= reserve {
            if let Some(sector) = self.spent_sector(None, None) {
                self.erase_sector(sector)?;
            } else if let Some(sector) = self.crowded_sector(pinned) {
                self.move_live_slots_out(sector)?;
                self.erase_sector(sector)?;
            } else {
                break;
            }
        }
        Ok(())
    }
}

impl Drop for MemMedium {
    fn drop(&mut self) {
        for sector in &mut self.sectors {
            for slot in &mut sector.slots {
                slot.bytes.zeroize();
            }
        }
        for slots in self.records.values_mut() {
            for slot in slots.iter_mut().flatten() {
                slot.zeroize();
            }
        }
        for op in &mut self.log {
            op.wipe();
        }
    }
}

impl Medium for MemMedium {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        if self.ring_unreadable() {
            return Err(MediumError::Io);
        }
        // One allocation of the final size: a growing `Vec` would leave
        // unwiped copies of the ring behind at every reallocation.
        let total = self.sectors.iter().map(|sector| sector.slots.len()).sum();
        let mut out = Vec::with_capacity(total);
        for (sector_index, sector) in self.sectors.iter().enumerate() {
            for (index, slot) in sector.slots.iter().enumerate() {
                if slot.is_erased() {
                    continue;
                }
                let Ok(sector) = u16::try_from(sector_index) else {
                    continue;
                };
                let Ok(index) = u16::try_from(index) else {
                    continue;
                };
                out.push((SlotAddr { sector, index }, slot.bytes));
            }
        }
        Ok(out)
    }

    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.write_key_slot_avoiding(bytes, not_in_sector_of, None)
    }

    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.dead {
            return Err(MediumError::PowerLoss);
        }
        let forbidden = not_in_sector_of.map(|addr| addr.sector);
        let avoid = prefer_not_in_sector_of.map(|addr| addr.sector);
        self.keep_reserve([forbidden, avoid])?;
        let addr = self
            .make_room(forbidden, avoid)?
            .ok_or(MediumError::NoErasedLocation)?;
        self.program_slot(addr, bytes)
    }

    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        if self.cell_mut(at).is_err() {
            return Err(MediumError::Io);
        }
        let torn = self.gate()?;
        if !torn {
            self.count();
        }
        let cell = self.cell_mut(at)?;
        if torn {
            let half = KEY_SLOT_LEN / 2;
            cell.bytes[..half].fill(0);
        } else {
            cell.bytes = [0u8; KEY_SLOT_LEN];
        }
        self.log.push(MemOp::DestroyKeySlot {
            addr: at,
            complete: !torn,
        });
        if torn {
            Err(MediumError::PowerLoss)
        } else {
            Ok(())
        }
    }

    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        if self
            .read_faults
            .0
            .iter()
            .any(|fault| matches!(fault, ReadFault::RecordIds | ReadFault::Record(_)))
        {
            return Err(MediumError::Io);
        }
        Ok(self.records.keys().copied().collect())
    }

    fn read_record(
        &self,
        record_id: u16,
        slot: RecordSlot,
    ) -> Result<Option<Vec<u8>>, MediumError> {
        if self.read_faults.0.contains(&ReadFault::Record(record_id)) {
            return Err(MediumError::Io);
        }
        Ok(self
            .records
            .get(&record_id)
            .and_then(|slots| slots.get(slot.index()))
            .and_then(Clone::clone))
    }

    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        let torn = self.gate()?;
        if !torn {
            self.count();
        }
        // The slot is erased before it is programmed (§8). A torn program
        // therefore leaves the first half of the new bytes and nothing of the
        // previous ones. The loaded generation lives in the other slot.
        let stored = if torn {
            bytes[..bytes.len() / 2].to_vec()
        } else {
            bytes.to_vec()
        };
        let slots = self.records.entry(record_id).or_insert([None, None]);
        slots[slot.index()] = Some(stored.clone());
        self.log.push(MemOp::WriteRecord {
            record_id,
            slot,
            bytes: stored,
            complete: !torn,
        });
        if torn {
            Err(MediumError::PowerLoss)
        } else {
            Ok(())
        }
    }

    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        let torn = self.gate()?;
        if !torn {
            self.count();
        }
        if let Some(slots) = self.records.get_mut(&record_id) {
            if torn {
                if let Some(bytes) = slots[slot.index()].as_mut() {
                    let half = bytes.len() / 2;
                    bytes.truncate(half);
                }
            } else {
                slots[slot.index()] = None;
            }
            if slots.iter().all(Option::is_none) && !torn {
                self.records.remove(&record_id);
            }
        }
        self.log.push(MemOp::DestroyRecord {
            record_id,
            slot,
            complete: !torn,
        });
        if torn {
            Err(MediumError::PowerLoss)
        } else {
            Ok(())
        }
    }
}
