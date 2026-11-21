//! The `m1_rulings_reads` target's support: `common.rs` and the three read
//! adapters, written for the fallible `Medium` reads of
//! `stages/02_build/loop/m1_rulings/API.md`.
//!
//! The adapters are the test's own reads of the medium. They run only while
//! no read fault is armed (before `MemMedium::fail_reads`, or after
//! `MemMedium::reboot`, which clears every fault), so an error there is a
//! defect of the medium and panics.
#![allow(dead_code)]

use cairn_store::{Medium, RecordSlot, SlotAddr, KEY_SLOT_LEN};

pub use crate::common::*;

/// Every programmed key location (`Medium::key_slots`).
pub fn ring<M: Medium>(medium: &M) -> Vec<(SlotAddr, [u8; KEY_SLOT_LEN])> {
    medium
        .key_slots()
        .expect("the test reads the ring with no read fault armed")
}

/// One record slot (`Medium::read_record`).
pub fn read_slot<M: Medium>(medium: &M, record_id: u16, slot: RecordSlot) -> Option<Vec<u8>> {
    medium
        .read_record(record_id, slot)
        .expect("the test reads a record slot with no read fault armed")
}

/// Record ids with a programmed record slot (`Medium::record_ids`).
pub fn record_list<M: Medium>(medium: &M) -> Vec<u16> {
    medium
        .record_ids()
        .expect("the test lists record ids with no read fault armed")
}
