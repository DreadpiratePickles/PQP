//! The `m1_rulings` target's support: `common.rs`, the three read adapters
//! for the present `Medium` trait, and the `Probe` fault wrapper.
//!
//! When the store adopts the fallible reads of
//! `stages/02_build/loop/m1_rulings/API.md`, the edits to this target are
//! confined to this file: the three adapters and `Probe`'s `impl Medium`.
#![allow(dead_code)]

use cairn_store::mem::MemMedium;
use cairn_store::{Medium, MediumError, RecordSlot, SlotAddr, KEY_SLOT_LEN};

pub use crate::common::*;

// ---------------------------------------------------------------- read adapters

/// Every programmed key location (`Medium::key_slots`).
pub fn ring<M: Medium>(medium: &M) -> Vec<(SlotAddr, [u8; KEY_SLOT_LEN])> {
    medium.key_slots().expect("the test reads the ring")
}

/// One record slot (`Medium::read_record`).
pub fn read_slot<M: Medium>(medium: &M, record_id: u16, slot: RecordSlot) -> Option<Vec<u8>> {
    medium
        .read_record(record_id, slot)
        .expect("the test reads a record slot")
}

/// Record ids with a programmed record slot (`Medium::record_ids`).
pub fn record_list<M: Medium>(medium: &M) -> Vec<u16> {
    medium.record_ids().expect("the test lists record ids")
}

// ---------------------------------------------------------------- a medium with faults

/// The in-memory medium behind a wrapper that injects faults the `Medium`
/// trait can already express: an `Io` failure of chosen mutating calls (before
/// or after the inner medium performed it), a refused key write for one record
/// id (`NoErasedLocation`), and reads of chosen record ids that return wrong
/// bytes without reporting an error (the case R7-20 and R7-21 name).
/// Everything else is the in-memory medium itself.
pub struct Probe {
    pub inner: MemMedium,
    calls: u64,
    io_at: Vec<(u64, bool)>,
    refuse_key_for: Option<u16>,
    corrupt_reads: Vec<u16>,
    log: Vec<Call>,
    /// The first call an injected `Io` failed.
    pub failed: Option<Call>,
    /// Indices of every call an injected `Io` failed, in order.
    pub failed_at: Vec<u64>,
    /// How many mutating calls had reached the gate when the first refused
    /// key write was asked for.
    pub refused_at: Option<usize>,
    /// The same for the last refused key write (a boot that makes room and
    /// tries again, ruling U7-S5 of 2026-11-26, is refused more than once).
    pub last_refused_at: Option<usize>,
}

impl Probe {
    pub fn new(inner: MemMedium) -> Self {
        Self {
            inner,
            calls: 0,
            io_at: Vec::new(),
            refuse_key_for: None,
            corrupt_reads: Vec::new(),
            log: Vec::new(),
            failed: None,
            failed_at: Vec::new(),
            refused_at: None,
            last_refused_at: None,
        }
    }

    /// Every mutating call that reached the gate, in order.
    pub fn log(&self) -> &[Call] {
        &self.log
    }

    /// Mutating calls seen so far (each reaches the inner medium at most once).
    pub fn calls(&self) -> u64 {
        self.calls
    }

    /// The mutating call with index `nth` (counted by this wrapper from 0)
    /// returns `Io`. With `after_write` the inner medium performs it first.
    /// One shot per index; several indices may be armed.
    pub fn io_at(&mut self, nth: u64, after_write: bool) {
        self.io_at.push((nth, after_write));
    }

    pub fn refuse_key_writes_for(&mut self, record_id: Option<u16>) {
        self.refuse_key_for = record_id;
    }

    pub fn corrupt_reads_of(&mut self, ids: &[u16]) {
        self.corrupt_reads = ids.to_vec();
    }

    /// Power returns; every fault is cleared and the call count restarts.
    pub fn reboot(self) -> Self {
        Self::new(self.inner.reboot())
    }

    /// `Some(after_write)` when this call is one to fail.
    fn gate(&mut self, call: Call) -> Option<bool> {
        let index = self.calls;
        self.calls += 1;
        self.log.push(call);
        let at = self.io_at.iter().position(|(nth, _)| *nth == index)?;
        let (_, after) = self.io_at.remove(at);
        self.failed.get_or_insert(call);
        self.failed_at.push(index);
        Some(after)
    }

    fn id_at(&self, at: SlotAddr) -> u16 {
        ring(&self.inner)
            .iter()
            .find(|(addr, _)| *addr == at)
            .map_or(u16::MAX, |(_, bytes)| claimed_id(bytes))
    }
}

impl Medium for Probe {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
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
        if self.refuse_key_for == Some(claimed_id(bytes)) {
            self.refused_at.get_or_insert(self.log.len());
            self.last_refused_at = Some(self.log.len());
            return Err(MediumError::NoErasedLocation);
        }
        match self.gate(Call::WriteKey(claimed_id(bytes))) {
            Some(false) => Err(MediumError::Io),
            Some(true) => {
                self.inner.write_key_slot_avoiding(
                    bytes,
                    not_in_sector_of,
                    prefer_not_in_sector_of,
                )?;
                Err(MediumError::Io)
            }
            None => {
                self.inner
                    .write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
            }
        }
    }

    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        let id = self.id_at(at);
        match self.gate(Call::DestroyKey(id)) {
            Some(false) => Err(MediumError::Io),
            Some(true) => {
                self.inner.destroy_key_slot(at)?;
                Err(MediumError::Io)
            }
            None => self.inner.destroy_key_slot(at),
        }
    }

    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.inner.record_ids()
    }

    fn read_record(
        &self,
        record_id: u16,
        slot: RecordSlot,
    ) -> Result<Option<Vec<u8>>, MediumError> {
        let Some(mut bytes) = self.inner.read_record(record_id, slot)? else {
            return Ok(None);
        };
        if self.corrupt_reads.contains(&record_id) {
            if let Some(byte) = bytes.last_mut() {
                *byte ^= 0x10;
            }
            if bytes.len() > header_len() {
                let middle = header_len() + (bytes.len() - header_len()) / 2;
                bytes[middle] ^= 0x01;
            }
        }
        Ok(Some(bytes))
    }

    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        match self.gate(Call::WriteRecord(record_id)) {
            Some(false) => Err(MediumError::Io),
            Some(true) => {
                self.inner.write_record(record_id, slot, bytes)?;
                Err(MediumError::Io)
            }
            None => self.inner.write_record(record_id, slot, bytes),
        }
    }

    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        match self.gate(Call::DestroyRecord(record_id)) {
            Some(false) => Err(MediumError::Io),
            Some(true) => {
                self.inner.destroy_record(record_id, slot)?;
                Err(MediumError::Io)
            }
            None => self.inner.destroy_record(record_id, slot),
        }
    }
}
