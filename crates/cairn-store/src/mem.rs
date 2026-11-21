//! In-memory flash: erase sectors of key slots and two record slots per id.
//!
//! `fail_at` makes one mutation, and every later one, return [`MediumError::PowerLoss`].
//! With `torn` set, that mutation programs the first half of the bytes and then
//! loses power. [`MemMedium::reboot`] clears the fault and keeps the bytes.
//! Destroyed key slots are programmed to zero, which is not an erased location.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use zeroize::Zeroize;

use crate::keyring::KEY_SLOT_LEN;
use crate::medium::{Medium, MediumError, RecordSlot, SlotAddr};

/// One change the medium made, in order. `complete` is false when power failed
/// halfway through the program. The log is a test instrument: it keeps the
/// bytes that were programmed, including wrapping keys, so a test can see that
/// a generation was sealed only once. A device medium must not keep such a log.
#[derive(Clone, PartialEq, Eq, Debug)]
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
}

impl MemOp {
    fn wipe(&mut self) {
        match self {
            MemOp::WriteKeySlot { bytes, .. } => bytes.zeroize(),
            MemOp::WriteRecord { bytes, .. } => bytes.zeroize(),
            MemOp::DestroyKeySlot { .. } | MemOp::DestroyRecord { .. } => {}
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
        }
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

    /// Erase an allowed sector that holds no live key, and return one of its slots.
    fn reclaim(&mut self, forbidden: Option<u16>, avoid: Option<u16>) -> Option<SlotAddr> {
        let candidate = self
            .sectors
            .iter()
            .enumerate()
            .find_map(|(sector_index, sector)| {
                let sector_u16 = u16::try_from(sector_index).ok()?;
                if forbidden == Some(sector_u16)
                    || avoid == Some(sector_u16)
                    || sector.slots.is_empty()
                {
                    return None;
                }
                let live = sector
                    .slots
                    .iter()
                    .any(|slot| !slot.is_erased() && slot.bytes != [0u8; KEY_SLOT_LEN]);
                if live {
                    None
                } else {
                    Some(sector_u16)
                }
            })?;
        let sector = self.sectors.get_mut(usize::from(candidate))?;
        for slot in &mut sector.slots {
            *slot = Cell::erased();
        }
        Some(SlotAddr {
            sector: candidate,
            index: 0,
        })
    }

    /// Erase an allowed sector that still holds a live key, then program that
    /// key back into the same slot. Destroyed slots in the sector become erased.
    fn revive_dead_slots(&mut self, forbidden: Option<u16>) -> Option<SlotAddr> {
        let sector_index = self
            .sectors
            .iter()
            .enumerate()
            .find_map(|(index, sector)| {
                let id = u16::try_from(index).ok()?;
                if forbidden == Some(id) {
                    return None;
                }
                let dead = sector
                    .slots
                    .iter()
                    .any(|slot| slot.bytes == [0u8; KEY_SLOT_LEN]);
                let live = sector
                    .slots
                    .iter()
                    .any(|slot| !slot.is_erased() && slot.bytes != [0u8; KEY_SLOT_LEN]);
                (dead && live).then_some(id)
            })?;
        let sector = self.sectors.get_mut(usize::from(sector_index))?;
        let mut saved: Vec<(usize, [u8; KEY_SLOT_LEN])> = sector
            .slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| !slot.is_erased() && slot.bytes != [0u8; KEY_SLOT_LEN])
            .map(|(index, slot)| (index, slot.bytes))
            .collect();
        for slot in &mut sector.slots {
            *slot = Cell::erased();
        }
        for (index, bytes) in &saved {
            if let Some(slot) = sector.slots.get_mut(*index) {
                slot.bytes = *bytes;
            }
        }
        for (_, bytes) in &mut saved {
            bytes.zeroize();
        }
        self.find_erased(forbidden, None)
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
    fn key_slots(&self) -> Vec<(SlotAddr, [u8; KEY_SLOT_LEN])> {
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
        out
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
        let torn = self.gate()?;
        let forbidden = not_in_sector_of.map(|addr| addr.sector);
        let avoid = prefer_not_in_sector_of.map(|addr| addr.sector);
        // The wish is granted when an erased location, or a sector with no
        // live key to erase, satisfies it. Otherwise only the rule holds.
        let granted = if avoid.is_some() {
            match self.find_erased(forbidden, avoid) {
                Some(addr) => Some(addr),
                None => self.reclaim(forbidden, avoid),
            }
        } else {
            None
        };
        let addr = if let Some(addr) = granted {
            addr
        } else if let Some(addr) = self.find_erased(forbidden, None) {
            addr
        } else if let Some(addr) = self.reclaim(forbidden, None) {
            addr
        } else {
            // A sector may hold a live key beside destroyed slots. Erase it and
            // program the live keys back at the same addresses, which turns the
            // destroyed slots into erased ones without moving a key the store
            // still names.
            self.revive_dead_slots(forbidden)
                .ok_or(MediumError::NoErasedLocation)?
        };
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

    fn record_ids(&self) -> Vec<u16> {
        self.records.keys().copied().collect()
    }

    fn read_record(&self, record_id: u16, slot: RecordSlot) -> Option<Vec<u8>> {
        self.records.get(&record_id)?.get(slot.index())?.clone()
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
