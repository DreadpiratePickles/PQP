//! M1-F8: reclaiming a sector of the key ring (§8 "Destroying a key slot").
//!
//! The in-memory medium used to erase a sector that held a live key and
//! program the key back in place, as one step that was neither counted nor
//! logged, so no power-loss test could land inside it. These tests hold the
//! medium to §8 case (b) and run a power loss at every step of a small ring.
#![forbid(unsafe_code)]

mod common;

use std::collections::BTreeMap;

use cairn_store::keyring::decode_slot;
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{Medium, MediumError, SessionStatus, Store, StoreError, KEY_SLOT_LEN};

use common::{entropy, fp, SeqEntropy};

const ERASED: [u8; KEY_SLOT_LEN] = [0xff; KEY_SLOT_LEN];
const BLANK: [u8; KEY_SLOT_LEN] = [0u8; KEY_SLOT_LEN];

/// The key ring as the operation log says it must be. Panics when the log
/// shows a step §8 forbids.
struct Model {
    slots: BTreeMap<SlotAddr2, [u8; KEY_SLOT_LEN]>,
    per_sector: u16,
    erases: usize,
    moved: usize,
}

/// `SlotAddr` is not `Ord`; this is its (sector, index) pair.
type SlotAddr2 = (u16, u16);

impl Model {
    fn new(sectors: u16, per_sector: u16) -> Self {
        let mut slots = BTreeMap::new();
        for sector in 0..sectors {
            for index in 0..per_sector {
                slots.insert((sector, index), ERASED);
            }
        }
        Self {
            slots,
            per_sector,
            erases: 0,
            moved: 0,
        }
    }

    fn apply(&mut self, op: &MemOp) {
        match op {
            MemOp::WriteKeySlot {
                addr,
                bytes,
                complete,
            } => {
                assert!(*complete, "the clean run tore a write");
                let cell = self
                    .slots
                    .get_mut(&(addr.sector, addr.index))
                    .expect("address on the ring");
                // §8: "New slots are written only into erased locations".
                assert_eq!(*cell, ERASED, "{addr:?} was programmed while not erased");
                *cell = *bytes;
            }
            MemOp::DestroyKeySlot { addr, complete } => {
                assert!(*complete);
                *self
                    .slots
                    .get_mut(&(addr.sector, addr.index))
                    .expect("address on the ring") = BLANK;
            }
            MemOp::EraseSector { sector, complete } => {
                assert!(*complete);
                self.erases += 1;
                // §8 case (b): every live slot of the sector is in an erased
                // location of another sector before the sector is erased.
                for index in 0..self.per_sector {
                    let bytes = self.slots[&(*sector, index)];
                    if bytes == ERASED || bytes == BLANK {
                        continue;
                    }
                    let copies = self
                        .slots
                        .iter()
                        .filter(|((other, _), stored)| other != sector && **stored == bytes)
                        .count();
                    assert!(
                        copies >= 1,
                        "sector {sector} was erased while it held the only copy of a live slot"
                    );
                    self.moved += 1;
                }
                for index in 0..self.per_sector {
                    self.slots.insert((*sector, index), ERASED);
                }
            }
            MemOp::WriteRecord { .. } | MemOp::DestroyRecord { .. } => {}
        }
    }

    fn programmed(&self) -> Vec<(SlotAddr2, [u8; KEY_SLOT_LEN])> {
        self.slots
            .iter()
            .filter(|(_, bytes)| **bytes != ERASED)
            .map(|(addr, bytes)| (*addr, *bytes))
            .collect()
    }
}

fn ring_of(medium: &MemMedium) -> Vec<(SlotAddr2, [u8; KEY_SLOT_LEN])> {
    let mut ring: Vec<_> = medium
        .key_slots()
        .expect("ring")
        .into_iter()
        .map(|(addr, bytes)| ((addr.sector, addr.index), bytes))
        .collect();
    ring.sort_unstable();
    ring
}

/// Every change to the key ring is a logged, counted step, and the steps obey
/// §8: a slot is programmed only into an erased location, and a sector is
/// erased only when each live slot in it has a copy in another sector.
#[test]
fn f8_the_log_accounts_for_every_change_to_the_key_ring() {
    for (sectors, per_sector) in [(2u16, 2u16), (2, 3), (3, 2), (4, 3)] {
        let mut rng = entropy(20);
        let mut store =
            Store::format_keeping(MemMedium::new(sectors, per_sector), &mut rng).unwrap();
        store
            .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
            .unwrap();
        let mut model = Model::new(sectors, per_sector);
        let mut seen = 0usize;
        for step in 0..40u8 {
            let cold = [step];
            let cold = (step % 3 == 0).then_some(&cold[..]);
            store
                .commit_session::<SeqEntropy>(0, &[step], cold, None)
                .unwrap_or_else(|error| panic!("{sectors}x{per_sector} commit {step}: {error:?}"));
            let log = store.medium().op_log();
            for op in &log[seen..] {
                model.apply(op);
            }
            seen = log.len();
            assert_eq!(
                model.programmed(),
                ring_of(store.medium()),
                "{sectors}x{per_sector} after commit {step}: the ring changed outside the log"
            );
            // Every logged step is one counted mutation: none is hidden from `fail_at`.
            assert_eq!(store.medium().mutations(), seen as u64);
            assert_eq!(store.load_session(0).unwrap().0, vec![step]);
        }
        assert!(
            model.erases > 0,
            "{sectors}x{per_sector}: no sector was reclaimed"
        );
        if (sectors, per_sector) == (2, 2) {
            assert!(model.moved > 0, "2x2: no live slot was moved by a reclaim");
        }
        let (store, report) =
            Store::boot_keeping(store.into_medium(), &mut rng).expect("boot after 40 commits");
        assert!(report.lost_sessions.is_empty());
        assert_eq!(store.load_session(0).unwrap().0, vec![39]);
    }
}

/// What the script has written so far, kept by the test and never read back
/// from the store.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Expected {
    hot: Vec<u8>,
    cold: Vec<u8>,
}

struct Stopped {
    medium: MemMedium,
    /// State of the last operation that returned `Ok`; `None` before the create did.
    done: Option<Expected>,
    /// State the interrupted operation was writing.
    doing: Option<Expected>,
    formatted: bool,
}

const COMMITS: u8 = 14;

fn script(geometry: (u16, u16), fault: Option<(u64, bool)>) -> Result<MemMedium, Box<Stopped>> {
    let mut medium = MemMedium::new(geometry.0, geometry.1);
    if let Some((index, torn)) = fault {
        medium.fail_at(index, torn);
    }
    let mut rng = entropy(30);
    let mut store = match Store::format_keeping(medium, &mut rng) {
        Ok(store) => store,
        Err(kept) => {
            assert_eq!(kept.error, StoreError::Medium(MediumError::PowerLoss));
            return Err(Box::new(Stopped {
                medium: kept.medium,
                done: None,
                doing: None,
                formatted: false,
            }));
        }
    };
    let mut done: Option<Expected> = None;
    let first = Expected {
        hot: b"h".to_vec(),
        cold: b"c".to_vec(),
    };
    if let Err(error) = store.create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
    {
        assert_eq!(error, StoreError::Medium(MediumError::PowerLoss));
        return Err(Box::new(Stopped {
            medium: store.into_medium(),
            done,
            doing: Some(first),
            formatted: true,
        }));
    }
    done = Some(first);
    for step in 0..COMMITS {
        let hot = vec![0xa0, step];
        let change_cold = step % 3 == 0;
        let cold = if change_cold {
            vec![0xb0, step]
        } else {
            done.as_ref().expect("created").cold.clone()
        };
        let doing = Expected {
            hot: hot.clone(),
            cold: cold.clone(),
        };
        let result =
            store.commit_session::<SeqEntropy>(0, &hot, change_cold.then_some(&cold[..]), None);
        if let Err(error) = result {
            assert_eq!(error, StoreError::Medium(MediumError::PowerLoss));
            return Err(Box::new(Stopped {
                medium: store.into_medium(),
                done,
                doing: Some(doing),
                formatted: true,
            }));
        }
        done = Some(doing);
    }
    Ok(store.into_medium())
}

/// No wrapping key that the log shows was programmed is in the dump, other
/// than the one key each listed record is loaded under now (R10).
fn assert_only_current_keys_remain(store: &Store<MemMedium>, label: &str) {
    let mut current: BTreeMap<u16, (u64, [u8; 32])> = BTreeMap::new();
    for (_, bytes) in store.medium().key_slots().expect("ring") {
        if let Some(slot) = decode_slot(&bytes) {
            let listed =
                slot.record_id == 0 || (slot.record_id == 1 && store.table().entries[0].is_some());
            assert!(
                listed,
                "{label}: a key of unlisted record {}",
                slot.record_id
            );
            let previous = current.insert(slot.record_id, (slot.generation, *slot.key.expose()));
            if let Some((generation, key)) = previous {
                // The same key twice is one key (a slot the medium moved).
                assert_eq!(
                    (generation, key),
                    (slot.generation, *slot.key.expose()),
                    "{label}: two keys for record {}",
                    slot.record_id
                );
            }
        }
    }
    let dump = store.medium().dump();
    for op in store.medium().op_log() {
        let MemOp::WriteKeySlot { bytes, .. } = op else {
            continue;
        };
        let Some(slot) = decode_slot(bytes) else {
            continue;
        };
        let key = *slot.key.expose();
        if current.get(&slot.record_id) == Some(&(slot.generation, key)) {
            continue;
        }
        assert!(
            dump.windows(32).all(|window| window != key),
            "{label}: the key of record {} generation {} is still in the dump",
            slot.record_id,
            slot.generation
        );
    }
}

struct Tally {
    faults: u32,
    /// Faults that landed on a sector erase or on a copy made for one.
    inside_reclaim: u32,
    /// Runs in which, after the recovery, the ring had no room left.
    ring_full: u32,
}

/// True when the interrupted call was reclaiming a sector: the log ends with
/// a torn erase, or with a key slot that is a second copy of a slot already
/// on the ring (the copy made before the erase).
fn stopped_inside_reclaim(medium: &MemMedium) -> bool {
    match medium.op_log().last() {
        Some(MemOp::EraseSector { .. }) => true,
        Some(MemOp::WriteKeySlot { addr, bytes, .. }) => medium
            .key_slots()
            .expect("ring")
            .iter()
            .any(|(other, stored)| other != addr && stored[..25] == bytes[..25]),
        _ => false,
    }
}

/// Power loss at every mutation of the script on one ring geometry, both
/// plain and torn. After the recovery boot the session holds the last
/// completed state or the one being written, no retired key remains, and the
/// script goes on. A ring with no room left refuses cleanly: nothing is lost,
/// nothing is poisoned, and what was committed still loads.
fn power_loss_everywhere(geometry: (u16, u16)) -> Tally {
    let Ok(clean) = script(geometry, None) else {
        panic!("{geometry:?}: the clean run lost power");
    };
    let total = clean.mutations();
    let mut tally = Tally {
        faults: 0,
        inside_reclaim: 0,
        ring_full: 0,
    };
    for index in 0..total {
        for torn in [false, true] {
            let label = format!("{geometry:?} fault {index} torn {torn}");
            let stopped = script(geometry, Some((index, torn)))
                .err()
                .unwrap_or_else(|| panic!("{label}: no power loss"));
            tally.faults += 1;
            if stopped_inside_reclaim(&stopped.medium) {
                tally.inside_reclaim += 1;
            }
            let mut rng = entropy(31);
            let booted = Store::boot_keeping(stopped.medium.reboot(), &mut rng);
            let (mut store, report) = match booted {
                Ok(pair) => pair,
                Err(kept) if !stopped.formatted => {
                    assert_eq!(kept.error, StoreError::Lost, "{label}");
                    continue;
                }
                Err(kept) => {
                    // S-04: the boot commit found no room. Nothing was lost:
                    // the ring is as the power loss left it, for a later boot.
                    assert_eq!(kept.error, StoreError::BootCommit, "{label}");
                    tally.ring_full += 1;
                    continue;
                }
            };
            assert!(report.lost_sessions.is_empty(), "{label}: {report:?}");
            if !report.unavailable_sessions.is_empty() {
                // S-04 for the session: not lost, out of service until a boot.
                assert_eq!(store.load_session(0), Err(StoreError::BootCommit));
                tally.ring_full += 1;
                continue;
            }
            let loaded = store
                .load_session(0)
                .ok()
                .map(|(hot, cold)| Expected { hot, cold });
            assert!(
                loaded == stopped.done || loaded == stopped.doing,
                "{label}: loaded {loaded:?}, last completed {:?}, in progress {:?}",
                stopped.done,
                stopped.doing
            );
            assert_only_current_keys_remain(&store, &label);

            // The node goes on: create if the create was lost, then commit.
            let mut expected = loaded;
            let mut full = false;
            if expected.is_none() {
                match store.create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng) {
                    Ok(()) => {
                        expected = Some(Expected {
                            hot: b"h".to_vec(),
                            cold: b"c".to_vec(),
                        });
                    }
                    Err(StoreError::Medium(MediumError::NoErasedLocation)) => full = true,
                    Err(error) => panic!("{label}: create {error:?}"),
                }
            }
            for step in 0..5u8 {
                if full {
                    break;
                }
                let next = Expected {
                    hot: vec![0xc0, step],
                    cold: vec![0xd0, step],
                };
                match store.commit_session::<SeqEntropy>(0, &next.hot, Some(&next.cold), None) {
                    Ok(()) => expected = Some(next),
                    Err(StoreError::Medium(MediumError::NoErasedLocation)) => full = true,
                    Err(error) => panic!("{label}: commit {step}: {error:?}"),
                }
            }
            if full {
                tally.ring_full += 1;
                // A refusal for want of room wrote nothing that matters.
                assert_eq!(store.poisoned(), None, "{label}");
            }
            let now = store
                .load_session(0)
                .ok()
                .map(|(hot, cold)| Expected { hot, cold });
            assert_eq!(now, expected, "{label}");
            assert_only_current_keys_remain(&store, &label);
            match Store::boot_keeping(store.into_medium(), &mut rng) {
                Ok((store, report)) => {
                    assert!(report.lost_sessions.is_empty(), "{label}");
                    if report.unavailable_sessions.is_empty() {
                        let now = store
                            .load_session(0)
                            .ok()
                            .map(|(hot, cold)| Expected { hot, cold });
                        assert_eq!(now, expected, "{label}");
                    } else {
                        assert!(full, "{label}: {report:?}");
                    }
                    assert_only_current_keys_remain(&store, &label);
                }
                Err(kept) => {
                    // S-04 with a full ring: the bytes stay for the next boot.
                    assert!(full, "{label}: second boot {:?}", kept.error);
                    assert_eq!(kept.error, StoreError::BootCommit, "{label}");
                }
            }
        }
    }
    tally
}

/// Rings from six slots up: every power-loss point recovers and the
/// script goes on committing, with faults landing inside sector reclaims that
/// move a live key.
#[test]
fn f8_power_loss_at_every_step_of_a_ring_that_reclaims_live_sectors() {
    for geometry in ROOMY {
        let tally = power_loss_everywhere(geometry);
        println!(
            "{geometry:?}: {} faults, {} inside a reclaim, {} ended with a full ring",
            tally.faults, tally.inside_reclaim, tally.ring_full
        );
        assert!(
            tally.inside_reclaim > 0,
            "{geometry:?}: no fault in a reclaim"
        );
        assert_eq!(tally.ring_full, 0, "{geometry:?}");
    }
}

/// A ring of two sectors of two slots holds two records with nothing to
/// spare: an extra slot left by a power loss can leave it with no erased
/// location and no sector that may be erased. That is a refusal
/// (`NoErasedLocation`, S-04 at boot), never a lost session, a lost key or a
/// retired key left behind.
#[test]
fn f8_a_ring_without_reserve_fails_safe() {
    for geometry in TIGHT {
        let tally = power_loss_everywhere(geometry);
        println!(
            "{geometry:?}: {} faults, {} inside a reclaim, {} ended with a full ring",
            tally.faults, tally.inside_reclaim, tally.ring_full
        );
        assert!(
            tally.inside_reclaim > 0,
            "{geometry:?}: no fault in a reclaim"
        );
    }
}

const ROOMY: [(u16, u16); 4] = [(2, 3), (3, 2), (2, 4), (3, 3)];
const TIGHT: [(u16, u16); 1] = [(2, 2)];
