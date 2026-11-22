//! A key-ring read error anywhere in boot stops the whole node (R7-22 ii,
//! `stages/02_build/loop/m1_rulings/API.md` §2): it cannot be attributed to one
//! record, so boot returns `Medium(Io)`, keeps the medium, and nothing is
//! written or destroyed from the failed read on, boot step 3 included. A
//! record-slot read error takes only that session out of service.
//!
//! The medium below fails exactly one read, chosen by its position among all
//! reads of the boot (ring, record-id listing and record slots), and remembers
//! what the medium held at that moment. Every position of a two-session boot
//! is tried.
#![forbid(unsafe_code)]

mod common;

use std::cell::{Cell, RefCell};

use cairn_store::keyring::decode_slot;
use cairn_store::mem::MemMedium;
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, Store, StoreError, KEY_SLOT_LEN,
};

use common::{entropy, fp};

const IO: StoreError = StoreError::Medium(MediumError::Io);
const GLOBAL_ID: u16 = 0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Read {
    Ring,
    RecordIds,
    Record(u16),
}

/// What the medium looked like when the faulted read was made.
struct Fault {
    read: Read,
    dump: Vec<u8>,
}

struct OneBadRead {
    inner: MemMedium,
    reads: Cell<u32>,
    ring_reads: Cell<u32>,
    /// Position (among all reads) of the read that fails with `Io`.
    fail_at: Option<u32>,
    /// Position (among ring reads) of a ring read that succeeds but omits the
    /// global record's valid key slots.
    hide_global_at: Option<u32>,
    fault: RefCell<Option<Fault>>,
    /// Every read made, in order.
    log: RefCell<Vec<Read>>,
}

impl OneBadRead {
    fn new(inner: MemMedium) -> Self {
        Self {
            inner,
            reads: Cell::new(0),
            ring_reads: Cell::new(0),
            fail_at: None,
            hide_global_at: None,
            fault: RefCell::new(None),
            log: RefCell::new(Vec::new()),
        }
    }

    fn failing_at(inner: MemMedium, at: u32) -> Self {
        let mut medium = Self::new(inner);
        medium.fail_at = Some(at);
        medium
    }

    fn read(&self, read: Read) -> Result<(), MediumError> {
        let n = self.reads.get();
        self.reads.set(n + 1);
        self.log.borrow_mut().push(read);
        if self.fail_at == Some(n) {
            *self.fault.borrow_mut() = Some(Fault {
                read,
                dump: self.inner.dump(),
            });
            return Err(MediumError::Io);
        }
        Ok(())
    }
}

impl Medium for OneBadRead {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.read(Read::Ring)?;
        let n = self.ring_reads.get();
        self.ring_reads.set(n + 1);
        let slots = self.inner.key_slots()?;
        if self.hide_global_at == Some(n) {
            return Ok(slots
                .into_iter()
                .filter(|(_, bytes)| decode_slot(bytes).is_none_or(|s| s.record_id != GLOBAL_ID))
                .collect());
        }
        Ok(slots)
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.inner.write_key_slot(bytes, not_in_sector_of)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        self.inner
            .write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.inner.destroy_key_slot(at)
    }
    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.read(Read::RecordIds)?;
        self.inner.record_ids()
    }
    fn read_record(&self, id: u16, slot: RecordSlot) -> Result<Option<Vec<u8>>, MediumError> {
        self.read(Read::Record(id))?;
        self.inner.read_record(id, slot)
    }
    fn write_record(&mut self, id: u16, slot: RecordSlot, bytes: &[u8]) -> Result<(), MediumError> {
        self.inner.write_record(id, slot, bytes)
    }
    fn destroy_record(&mut self, id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(id, slot)
    }
}

const HOT: [&[u8]; 2] = [b"hot zero", b"hot one"];
const COLD: [&[u8]; 2] = [b"cold zero", b"cold one"];

fn two_sessions() -> MemMedium {
    let mut rng = entropy(1);
    let mut store = Store::format_keeping(MemMedium::new(8, 32), &mut rng).expect("format");
    for s in 0..2u8 {
        store
            .create_session(
                s,
                fp(s + 1),
                SessionStatus::Paired,
                HOT[usize::from(s)],
                COLD[usize::from(s)],
                &mut rng,
            )
            .expect("create");
    }
    store.into_medium().reboot()
}

/// Session owning a hot (odd) or cold (even, non-zero) record id.
fn session_of(id: u16) -> u8 {
    u8::try_from((id - 1) / 2).expect("session index")
}

/// Everything on the medium that belongs to session `s`: both slots of its hot
/// and cold records, and its key slots as a sorted multiset (a sector erase may
/// move a slot to another address without changing it).
fn material(medium: &MemMedium, s: u8) -> (Vec<Option<Vec<u8>>>, Vec<[u8; KEY_SLOT_LEN]>) {
    let hot = u16::from(s) * 2 + 1;
    let cold = hot + 1;
    let mut records = Vec::new();
    for id in [hot, cold] {
        for slot in [RecordSlot::A, RecordSlot::B] {
            records.push(medium.read_record(id, slot).expect("record"));
        }
    }
    let mut keys: Vec<[u8; KEY_SLOT_LEN]> = medium
        .key_slots()
        .expect("ring")
        .into_iter()
        .map(|(_, bytes)| bytes)
        .filter(|bytes| u16::from_be_bytes([bytes[0], bytes[1]]) == hot)
        .collect();
    keys.sort_unstable();
    (records, keys)
}

/// After a failed or partial boot the next clean boot loads both sessions with
/// their contents: nothing was lost.
fn both_load_after_reboot(medium: MemMedium, what: &str) {
    let (store, report) = match Store::boot_keeping(medium.reboot(), &mut entropy(6)) {
        Ok(pair) => pair,
        Err(kept) => panic!("{what}: clean reboot failed: {:?}", kept.error),
    };
    assert!(report.lost_sessions.is_empty(), "{what}: {report:?}");
    assert!(report.unavailable_sessions.is_empty(), "{what}: {report:?}");
    for s in 0..2u8 {
        assert_eq!(
            store.load_session(s),
            Ok((HOT[usize::from(s)].to_vec(), COLD[usize::from(s)].to_vec())),
            "{what}: session {s}"
        );
    }
}

/// The reads of a boot that fails none, in order.
fn clean_boot_log() -> Vec<Read> {
    let (store, _) = Store::boot_keeping(OneBadRead::new(two_sessions()), &mut entropy(5))
        .map_err(|kept| kept.error)
        .expect("clean boot");
    let log = store.medium().log.borrow().clone();
    log
}

fn clean_boot_reads() -> u32 {
    u32::try_from(clean_boot_log().len()).expect("read count")
}

/// Positions (among all reads of a clean boot) of the ring reads.
fn ring_read_positions() -> Vec<u32> {
    clean_boot_log()
        .iter()
        .enumerate()
        .filter(|(_, read)| **read == Read::Ring)
        .map(|(at, _)| u32::try_from(at).expect("position"))
        .collect()
}

/// Boot with read `at` failing; the boot must fail. Returns the error, the
/// medium afterwards and the medium when the read failed.
fn failed_boot(at: u32) -> (StoreError, MemMedium, Fault) {
    match Store::boot_keeping(OneBadRead::failing_at(two_sessions(), at), &mut entropy(5)) {
        Ok((store, report)) => {
            let read = store.medium().fault.borrow().as_ref().map(|f| f.read);
            panic!("read {at} ({read:?}) failed and boot succeeded: {report:?}")
        }
        Err(kept) => {
            let fault = kept.medium.fault.borrow_mut().take().expect("fault");
            (kept.error, kept.medium.inner, fault)
        }
    }
}

/// GitHub #12: a key-ring read error at boot is a medium error, not `Lost`,
/// and no session material is destroyed. Every ring read of a two-session boot
/// is failed in turn: the global record's scan, its boot commit, each
/// session's scan, boot commit and clean-up, and boot step 3. Boot returns
/// `Medium(Io)` for the whole node; the medium is what it was when the read
/// failed (byte-identical to the medium before boot when nothing had been
/// written yet), and the next boot loads both sessions.
#[test]
fn a_key_ring_read_error_at_boot_is_a_medium_error_not_lost() {
    let before = two_sessions().dump();
    let positions = ring_read_positions();
    assert!(positions.len() >= 8, "ring reads: {positions:?}");
    let mut untouched = 0;
    for at in positions {
        let (error, medium, fault) = failed_boot(at);
        assert_eq!(fault.read, Read::Ring, "read {at}");
        assert_ne!(error, StoreError::Lost, "read {at}");
        assert_eq!(error, IO, "read {at}");
        assert_eq!(
            medium.dump(),
            fault.dump,
            "read {at}: written after the error"
        );
        if fault.dump == before {
            untouched += 1;
            assert_eq!(medium.dump(), before, "read {at}");
        }
        both_load_after_reboot(medium, &format!("ring read {at}"));
    }
    assert!(
        untouched >= 2,
        "ring reads before the first write: {untouched}"
    );
}

/// Every read position of a two-session boot. A ring read error, or a read of
/// the global record, fails the whole boot with `Medium(Io)`, and the medium is
/// byte-for-byte what it was when the read failed: nothing is written or
/// destroyed after it, boot step 3 included. A read error in one session's
/// record slots takes that session out of service, leaves its material as it
/// was, and boot step 3 destroys nothing.
#[test]
fn every_read_error_position_over_a_two_session_boot() {
    let original = two_sessions();
    let total = clean_boot_reads();
    let (mut ring, mut session) = (0, 0);
    for at in 0..total {
        let what = format!("read {at} of {total}");
        match Store::boot_keeping(OneBadRead::failing_at(two_sessions(), at), &mut entropy(5)) {
            Err(kept) => {
                let fault = kept.medium.fault.borrow_mut().take().expect("fault");
                assert!(
                    matches!(fault.read, Read::Ring | Read::Record(GLOBAL_ID)),
                    "{what}: {:?} failed the node with {:?}",
                    fault.read,
                    kept.error
                );
                ring += usize::from(fault.read == Read::Ring);
                assert_eq!(kept.error, IO, "{what}: {:?}", fault.read);
                assert_eq!(
                    kept.medium.inner.dump(),
                    fault.dump,
                    "{what}: {:?}",
                    fault.read
                );
                both_load_after_reboot(kept.medium.inner, &what);
            }
            Ok((store, report)) => {
                let fault = store.medium().fault.borrow_mut().take().expect("fault");
                assert!(report.lost_sessions.is_empty(), "{what}: {report:?}");
                assert!(report.destroyed_unlisted.is_empty(), "{what}: {report:?}");
                match fault.read {
                    Read::Record(id) => {
                        assert_ne!(id, GLOBAL_ID, "{what}");
                        let down = session_of(id);
                        let up = 1 - down;
                        session += 1;
                        assert_eq!(report.unavailable_sessions, vec![down], "{what}");
                        assert_eq!(store.load_session(down), Err(IO), "{what}");
                        assert_eq!(
                            store.load_session(up),
                            Ok((
                                HOT[usize::from(up)].to_vec(),
                                COLD[usize::from(up)].to_vec()
                            )),
                            "{what}"
                        );
                        assert_eq!(
                            material(&store.medium().inner, down),
                            material(&original, down),
                            "{what}: session {down} changed"
                        );
                    }
                    Read::RecordIds => {
                        assert!(report.unavailable_sessions.is_empty(), "{what}");
                    }
                    Read::Ring => panic!("{what}: a ring read error booted: {report:?}"),
                }
                both_load_after_reboot(store.into_medium().inner, &what);
            }
        }
    }
    assert!(ring >= 4, "ring faults tried: {ring}");
    assert!(session >= 4, "session faults tried: {session}");
}

/// The ring read errors of the review's probe: ring reads after the boot
/// has written (inside a session's scan, `locate` and clean-up once the global
/// record or session 0 is committed). Before the fix these booted with one
/// session unavailable and ran boot step 3.
#[test]
fn a_ring_read_error_after_the_boot_has_written_still_stops_the_node() {
    let before = two_sessions().dump();
    let mut seen = 0;
    for at in ring_read_positions() {
        let (error, medium, fault) = failed_boot(at);
        if fault.dump == before {
            continue;
        }
        seen += 1;
        assert_eq!(error, IO, "read {at}");
        assert_eq!(medium.dump(), fault.dump, "read {at}");
    }
    assert!(seen >= 4, "ring reads after the first write: {seen}");
}

/// Finding 2: the global record's boot commit reads the ring again to find the
/// loaded key (`locate`). A failed read there is `Medium(Io)`, as the doc of
/// `Store::boot` promises, not `BootCommit`, and nothing is written.
#[test]
fn a_ring_read_error_in_the_global_boot_commit_is_medium_io() {
    let before = two_sessions().dump();
    // Ring read 0 is the global record's scan; ring read 1 is its `locate`.
    let at = ring_read_positions()[1];
    let (error, medium, _) = failed_boot(at);
    assert_eq!(error, IO);
    assert_eq!(medium.dump(), before);
    both_load_after_reboot(medium, "global locate");
}

/// Finding 2, the other `wrote: false` `Io` of the global boot commit: the
/// ring reads, but the key the global record was loaded under is no longer in
/// it. Nothing was written, so it is `Medium(Io)`, not `BootCommit`.
#[test]
fn a_missing_global_key_at_the_boot_commit_is_medium_io_and_writes_nothing() {
    let before = two_sessions().dump();
    let mut medium = OneBadRead::new(two_sessions());
    medium.hide_global_at = Some(1);
    let kept = match Store::boot_keeping(medium, &mut entropy(5)) {
        Ok((_, report)) => panic!("booted: {report:?}"),
        Err(kept) => kept,
    };
    assert_eq!(kept.error, IO);
    assert_eq!(kept.medium.inner.dump(), before);
    both_load_after_reboot(kept.medium.inner, "global key hidden");
}
