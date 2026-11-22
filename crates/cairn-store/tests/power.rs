//! Power loss at every medium mutation, and retirement of wrapping keys (§8, R10).
#![forbid(unsafe_code)]

mod common;

use std::collections::BTreeMap;

use cairn_store::keyring::decode_slot;
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{Medium, MediumError, SessionStatus, Store, StoreError, RECORD_HEADER_LEN};

use common::{entropy, fp};

#[derive(Clone, PartialEq, Eq)]
struct Snap {
    rows: [Option<([u8; 32], SessionStatus)>; 2],
    body: [Option<(Vec<u8>, Vec<u8>)>; 2],
}

struct Failure {
    error: StoreError,
    medium: MemMedium,
    snaps: Vec<Snap>,
    /// State the operation was writing. Boot may land here if the record was programmed.
    intended: Snap,
}

impl std::fmt::Debug for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Failure")
            .field("error", &self.error)
            .field("snaps", &self.snaps.len())
            .finish_non_exhaustive()
    }
}

fn capture(store: &Store<MemMedium>) -> Snap {
    let mut snap = Snap {
        rows: [None, None],
        body: [None, None],
    };
    for index in 0..2 {
        snap.rows[index] = store.table().entries[index];
        snap.body[index] = store.load_session(index as u8).ok();
    }
    snap
}

fn matches(store: &Store<MemMedium>, snap: &Snap) -> bool {
    (0..2).all(|index| {
        store.table().entries[index] == snap.rows[index]
            && store.load_session(index as u8).ok() == snap.body[index]
    })
}

fn note(store: &Store<MemMedium>, snaps: &mut Vec<Snap>) {
    let snap = capture(store);
    assert!(
        retired_keys_absent(store.medium()),
        "a retired wrapping key is still in the dump"
    );
    snaps.push(snap);
}

/// Run format, two creates, 40 commits, a delete and a boot.
/// `fault` fails that mutation index (0-based) and every later one.
fn run(fault: Option<(u64, bool)>) -> Result<Store<MemMedium>, Box<Failure>> {
    let mut medium = MemMedium::new(8, 16);
    if let Some((index, torn)) = fault {
        medium.fail_at(index, torn);
    }
    let mut rng = entropy(1);
    let mut snaps = Vec::new();
    let mut store = match Store::format_keeping(medium, &mut rng) {
        Ok(store) => store,
        Err(kept) => {
            return Err(Box::new(Failure {
                error: kept.error,
                medium: kept.medium,
                snaps,
                intended: Snap {
                    rows: [None, None],
                    body: [None, None],
                },
            }));
        }
    };
    note(&store, &mut snaps);

    let mut intended = snaps[0].clone();
    intended.rows[0] = Some((fp(1), SessionStatus::Paired));
    intended.body[0] = Some((b"h0".to_vec(), b"c0".to_vec()));
    if let Err(error) =
        store.create_session(0, fp(1), SessionStatus::Paired, b"h0", b"c0", &mut rng)
    {
        return Err(Box::new(Failure {
            error,
            medium: store.into_medium(),
            snaps,
            intended,
        }));
    }
    note(&store, &mut snaps);

    let mut intended = snaps[1].clone();
    intended.rows[1] = Some((fp(2), SessionStatus::Pending));
    intended.body[1] = Some((b"h1".to_vec(), b"c1".to_vec()));
    if let Err(error) =
        store.create_session(1, fp(2), SessionStatus::Pending, b"h1", b"c1", &mut rng)
    {
        return Err(Box::new(Failure {
            error,
            medium: store.into_medium(),
            snaps,
            intended,
        }));
    }
    note(&store, &mut snaps);

    for step in 0..40u8 {
        let index = usize::from(step % 2);
        let hot = vec![0xA0, step];
        let change_cold = step % 4 < 2;
        let mut intended = snaps.last().expect("create pushed a snap").clone();
        let cold = if change_cold {
            vec![0xB0, step]
        } else {
            intended.body[index]
                .as_ref()
                .expect("session exists")
                .1
                .clone()
        };
        intended.body[index] = Some((hot.clone(), cold.clone()));
        let reseed = step % 2 == 0;
        let result = if change_cold && reseed {
            store.commit_session(index as u8, &hot, Some(&cold), Some(&mut rng))
        } else if change_cold {
            store.commit_session::<common::SeqEntropy>(index as u8, &hot, Some(&cold), None)
        } else if reseed {
            store.commit_session(index as u8, &hot, None, Some(&mut rng))
        } else {
            store.commit_session::<common::SeqEntropy>(index as u8, &hot, None, None)
        };
        if let Err(error) = result {
            return Err(Box::new(Failure {
                error,
                medium: store.into_medium(),
                snaps,
                intended,
            }));
        }
        note(&store, &mut snaps);
    }

    let mut intended = snaps.last().expect("commits pushed a snap").clone();
    intended.rows[1] = None;
    intended.body[1] = None;
    if let Err(error) = store.delete_session(1, &mut rng) {
        return Err(Box::new(Failure {
            error,
            medium: store.into_medium(),
            snaps,
            intended,
        }));
    }
    note(&store, &mut snaps);

    let intended = snaps.last().expect("delete pushed a snap").clone();
    match Store::boot_keeping(store.into_medium(), &mut rng) {
        Ok((store, report)) => {
            assert!(report.lost_sessions.is_empty(), "{report:?}");
            note(&store, &mut snaps);
            Ok(store)
        }
        Err(kept) => Err(Box::new(Failure {
            error: kept.error,
            medium: kept.medium,
            snaps,
            intended,
        })),
    }
}

fn recover(failure: Box<Failure>) {
    assert_eq!(
        failure.error,
        StoreError::Medium(MediumError::PowerLoss),
        "{failure:?}"
    );
    let Failure {
        medium,
        snaps,
        intended,
        ..
    } = *failure;
    let medium = medium.reboot();
    let mut rng = entropy(500);
    match Store::boot_keeping(medium, &mut rng) {
        Err(kept) => {
            assert!(
                snaps.is_empty(),
                "boot failed after a durable format: {:?}",
                kept.error
            );
            assert_eq!(kept.error, StoreError::Lost);
            assert!(!complete_global_record(kept.medium.op_log()));
        }
        Ok((store, report)) => {
            assert!(report.lost_sessions.is_empty(), "{report:?}");
            let recognised =
                snaps.iter().any(|snap| matches(&store, snap)) || matches(&store, &intended);
            assert!(
                recognised,
                "recovered state is neither the last commit nor the one in progress"
            );
            unique_seals(store.medium().op_log());
            assert!(retired_keys_absent(store.medium()));
        }
    }
}

fn complete_global_record(log: &[MemOp]) -> bool {
    log.iter().any(|op| match op {
        MemOp::WriteRecord {
            record_id: 0,
            bytes,
            complete: true,
            ..
        } => bytes.len() >= RECORD_HEADER_LEN + 16 && bytes[0] == 0x01,
        _ => false,
    })
}

fn unique_seals(log: &[MemOp]) {
    let mut records: BTreeMap<(u16, u64), Vec<u8>> = BTreeMap::new();
    let mut keys: BTreeMap<(u16, u64), [u8; 32]> = BTreeMap::new();
    for op in log {
        match op {
            MemOp::WriteRecord {
                record_id,
                bytes,
                complete: true,
                ..
            } if bytes.len() >= RECORD_HEADER_LEN + 16 && bytes[0] == 0x01 => {
                let generation = u64::from_be_bytes(bytes[3..11].try_into().expect("8 bytes"));
                let ciphertext = bytes[RECORD_HEADER_LEN..].to_vec();
                if let Some(previous) = records.insert((*record_id, generation), ciphertext.clone())
                {
                    assert_eq!(
                        previous, ciphertext,
                        "record {record_id} generation {generation} sealed twice"
                    );
                }
            }
            MemOp::WriteKeySlot {
                bytes,
                complete: true,
                ..
            } => {
                if let Some(slot) = decode_slot(bytes) {
                    let key = *slot.key.expose();
                    if let Some(previous) = keys.insert((slot.record_id, slot.generation), key) {
                        assert_eq!(previous, key, "wrap key reused a generation");
                    }
                }
            }
            _ => {}
        }
    }
}

fn retired_keys_absent(medium: &MemMedium) -> bool {
    let mut current: BTreeMap<u16, u64> = BTreeMap::new();
    for (_, bytes) in medium.key_slots().expect("ring") {
        if let Some(slot) = decode_slot(&bytes) {
            current
                .entry(slot.record_id)
                .and_modify(|generation| *generation = (*generation).max(slot.generation))
                .or_insert(slot.generation);
        }
    }
    let dump = medium.dump();
    for op in medium.op_log() {
        let MemOp::WriteKeySlot {
            bytes,
            complete: true,
            ..
        } = op
        else {
            continue;
        };
        let Some(slot) = decode_slot(bytes) else {
            continue;
        };
        if current.get(&slot.record_id) == Some(&slot.generation) {
            continue;
        }
        let key = slot.key.expose();
        if dump.windows(key.len()).any(|window| window == key) {
            return false;
        }
    }
    true
}

#[test]
fn power_loss_at_every_mutation() {
    let clean = run(None).expect("script without a fault");
    let total = clean.medium().mutations();
    assert!(total > 40, "the script did not commit");
    unique_seals(clean.medium().op_log());
    for torn in [false, true] {
        for index in 0..total {
            let failure = run(Some((index, torn))).err().unwrap_or_else(|| {
                panic!("mutation {index} torn={torn} did not lose power");
            });
            recover(failure);
        }
    }
}

#[test]
fn destroyed_keys_are_not_in_the_dump() {
    let store = run(None).expect("script without a fault");
    assert!(retired_keys_absent(store.medium()));
    // No superseded record opens under a key that is still present.
    let slots: Vec<_> = store
        .medium()
        .key_slots()
        .expect("ring")
        .into_iter()
        .filter_map(|(_, bytes)| decode_slot(&bytes))
        .collect();
    for record_id in store.medium().record_ids().expect("record ids") {
        for which in [cairn_store::RecordSlot::A, cairn_store::RecordSlot::B] {
            let Some(bytes) = store
                .medium()
                .read_record(record_id, which)
                .expect("record")
            else {
                continue;
            };
            for slot in &slots {
                if let Some(opened) = cairn_store::record::open_record(&bytes, &slot.key) {
                    assert_eq!(opened.generation, slot.generation);
                    assert_eq!(
                        slots
                            .iter()
                            .filter(|other| other.record_id == slot.record_id)
                            .map(|other| other.generation)
                            .max(),
                        Some(slot.generation)
                    );
                }
            }
        }
    }
}
