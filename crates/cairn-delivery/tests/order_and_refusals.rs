//! Findings C9B-4 (b) and (c) of the build review
//! (`stages/03_verify/output/c9_build_review.md`): a refused erase keeps the
//! entry listed while it is on flash, and `seq` order holds across rows that
//! were freed and taken again. (C9B-4 (a), the statuses of a failed seal, is
//! a unit test in `src/outbox.rs`.)
#![forbid(unsafe_code)]

mod support;

use cairn_core::MESHTASTIC;
use cairn_delivery::{Carriers, DeliveryError, EntryState, MessageId, Outbox, OutboxConfig};
use cairn_store::mem::MemMedium;
use cairn_store::{Medium, MediumError, RecordSlot, SlotAddr, StoreError, KEY_SLOT_LEN};
use support::{node, FP_R, N, O};

fn reopen(ob: O, i: &mut N, config: OutboxConfig) -> O {
    match O::open(ob.into_medium().reboot(), i, config) {
        Ok((ob, _)) => ob,
        Err(refused) => panic!("reopen: {:?}", refused.error),
    }
}

fn ids(ob: &O) -> Vec<MessageId> {
    ob.entries().iter().map(|e| e.id).collect()
}

/// A region that refuses every key write with `NoErasedLocation` while
/// `full` is set: the medium contract's refusal, which writes nothing
/// (`crates/cairn-store/src/medium.rs`), as a ring with no erased location
/// gives it.
struct Full {
    inner: MemMedium,
    full: bool,
}

impl Medium for Full {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.full {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner.write_key_slot(bytes, not_in_sector_of)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.full {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner
            .write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.inner.destroy_key_slot(at)
    }
    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.inner.record_ids()
    }
    fn read_record(
        &self,
        record_id: u16,
        slot: RecordSlot,
    ) -> Result<Option<Vec<u8>>, MediumError> {
        self.inner.read_record(record_id, slot)
    }
    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        self.inner.write_record(record_id, slot, bytes)
    }
    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(record_id, slot)
    }
}

/// C9B-4 (b). A `cancel`, a `carried` and a T13 erase that the region
/// refuses with no erased key location (the global commit's first step,
/// nothing written, the store not poisoned) keep the entry listed: it is
/// still on flash, with its body or frames, and the next open lists it too.
#[test]
fn a_refused_erase_keeps_the_entry_listed() {
    let mut config = OutboxConfig::new(MESHTASTIC);
    config.not_sent_retention_ms = 10_000;
    let mut i = node();
    let region = Full {
        inner: MemMedium::new(8, 16),
        full: false,
    };
    let (mut ob, _) = Outbox::open(region, &mut i, config).unwrap();
    let sealed = ob.accept(&mut i, &FP_R, b"sealed", Carriers::MESH).unwrap();
    assert_eq!(ob.pump(&mut i, 1_000).error, None);
    let queued = ob.accept(&mut i, &FP_R, b"queued", Carriers::MESH).unwrap();
    let before = ob.entries();
    assert_eq!(
        before.iter().map(|e| e.state).collect::<Vec<_>>(),
        vec![EntryState::Sealed, EntryState::Queued]
    );
    ob.medium_mut().full = true;
    let mutations = ob.medium().inner.mutations();
    let full = Err(DeliveryError::Store(StoreError::Medium(
        MediumError::NoErasedLocation,
    )));
    assert_eq!(ob.cancel(&mut i, &queued), full, "cancel");
    assert_eq!(ob.carried(&mut i, &sealed), full, "carried");
    assert_eq!(ob.poisoned(), None, "premise: refusals, not a power loss");
    assert_eq!(
        ob.entries(),
        before,
        "a refused erase keeps the entry listed"
    );
    assert_eq!(ob.body(&queued).unwrap().expose(), b"queued".as_slice());
    assert_eq!(ob.medium().inner.mutations(), mutations, "a refusal wrote");
    // T13: both made not sent (room again), then the erase at the bound is
    // refused.
    ob.medium_mut().full = false;
    i.delete_session(&FP_R).unwrap();
    assert_eq!(ob.pump(&mut i, 2_000).events.len(), 2);
    ob.medium_mut().full = true;
    let mutations = ob.medium().inner.mutations();
    let expired = ob.pump(&mut i, 20_000);
    assert_eq!(expired.error, full.err(), "T13");
    assert!(expired.events.is_empty(), "{:?}", expired.events);
    assert_eq!(ids_of(&ob.entries()), ids_of(&before));
    assert_eq!(ob.medium().inner.mutations(), mutations, "a refusal wrote");
    ob.medium_mut().full = false;
    let mut region = ob.into_medium();
    region.inner = region.inner.reboot();
    let (ob, _) = Outbox::open(region, &mut i, config).unwrap();
    assert_eq!(
        ids_of(&ob.entries()),
        ids_of(&before),
        "the next open lists them"
    );
}

fn ids_of(entries: &[cairn_delivery::EntryView]) -> Vec<MessageId> {
    entries.iter().map(|e| e.id).collect()
}

/// C9B-4 (c). Rows freed by `cancel` and taken again by later entries do not
/// move those entries ahead of older ones: `entries()` and the order of
/// offers follow `seq`, before and after a reboot.
#[test]
fn seq_order_holds_across_freed_rows() {
    let config = OutboxConfig::new(MESHTASTIC);
    let mut i = node();
    let (mut ob, _) = O::open(MemMedium::new(8, 16), &mut i, config).unwrap();
    let accept =
        |ob: &mut O, i: &mut N, body: &[u8]| ob.accept(i, &FP_R, body, Carriers::MESH).unwrap();
    let a = accept(&mut ob, &mut i, b"a");
    let b = accept(&mut ob, &mut i, b"b");
    let c = accept(&mut ob, &mut i, b"c");
    ob.cancel(&mut i, &a).unwrap();
    // `d` takes the row `a` freed (the lowest free one).
    let d = accept(&mut ob, &mut i, b"d");
    ob.cancel(&mut i, &b).unwrap();
    let e = accept(&mut ob, &mut i, b"e");
    assert_eq!(ids(&ob), vec![c, d, e]);
    let mut ob = reopen(ob, &mut i, config);
    assert_eq!(ids(&ob), vec![c, d, e], "after a reboot");
    // The peer's head is offered first: the oldest entry is sealed first.
    let pumped = ob.pump(&mut i, 1_000);
    assert_eq!(pumped.error, None, "{pumped:?}");
    let states: Vec<(MessageId, EntryState)> =
        ob.entries().iter().map(|v| (v.id, v.state)).collect();
    assert_eq!(
        states,
        vec![
            (c, EntryState::Sealed),
            (d, EntryState::Queued),
            (e, EntryState::Queued)
        ]
    );
}
