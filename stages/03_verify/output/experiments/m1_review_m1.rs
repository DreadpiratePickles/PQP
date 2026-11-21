//! Reviewer experiments for M1 (worktree only, not part of the tree under review).
//! Each test PASSES when the suspected defect is PRESENT, and prints evidence.
#![forbid(unsafe_code)]

mod common;

use cairn_primitives::{hkdf_expand_sha256, SecretBytes};
use cairn_store::keyring::{decode_slot, encode_slot, DecodedSlot};
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::record::{open_record, seal_record};
use cairn_store::{
    Medium, MediumError, RecordSlot, SessionStatus, SessionTable, Store, StoreError,
};

use common::{entropy, fp, SeqEntropy};

fn fresh() -> Store<MemMedium> {
    let mut rng = entropy(1);
    Store::format_keeping(MemMedium::new(8, 32), &mut rng).expect("format")
}

fn valid_slots(medium: &MemMedium, record_id: u16) -> Vec<DecodedSlot> {
    medium
        .key_slots()
        .iter()
        .filter_map(|(_, bytes)| decode_slot(bytes))
        .filter(|slot| slot.record_id == record_id)
        .collect()
}

fn in_dump(medium: &MemMedium, key: &[u8; 32]) -> bool {
    medium.dump().windows(32).any(|window| window == key)
}

/// E1: power loss right after create_session programmed the new hot key slot.
/// The unlisted, valid key slot survives every later boot (S-03, boot step 3),
/// and a second create at the same index followed by a reboot loses the session.
#[test]
fn e1_orphan_key_slot_of_interrupted_create_survives_boot_and_loses_next_session() {
    let mut rng = entropy(2);
    let mut store = fresh();
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 1, false); // key slot lands, cold record does not
    assert_eq!(
        store.create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng),
        Err(StoreError::Medium(MediumError::PowerLoss))
    );
    let mut brng = entropy(100);
    let (store, report) = Store::boot_keeping(store.into_medium().reboot(), &mut brng).unwrap();
    println!("E1 boot1 report: {report:?}");
    assert!(store.table().entries[0].is_none());
    let orphans = valid_slots(store.medium(), 1);
    println!("E1 valid key slots for unlisted record 1 after boot: {}", orphans.len());
    assert_eq!(orphans.len(), 1, "orphan key slot was destroyed (defect absent)");

    // It survives a second clean boot as well.
    let (mut store, _) = Store::boot_keeping(store.into_medium().reboot(), &mut brng).unwrap();
    assert_eq!(valid_slots(store.medium(), 1).len(), 1);

    // Re-create the session at that index, then reboot before any commit.
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    assert_eq!(store.load_session(0).unwrap().0, b"h");
    let (store, report) = Store::boot_keeping(store.into_medium().reboot(), &mut brng).unwrap();
    println!("E1 boot after re-create: {report:?}");
    assert_eq!(report.lost_sessions, vec![0], "session survived (defect absent)");
    assert_eq!(store.load_session(0), Err(StoreError::Lost));
}

/// E2: delete_session interrupted before the key destroy, then the boot that
/// finishes it interrupted after the record slots are destroyed and before
/// the key slot is. Later boots never destroy the deleted session's wrapping key.
#[test]
fn e2_deleted_session_key_survives_double_power_loss() {
    let mut found = Vec::new();
    for k in 0..12u64 {
        let mut rng = entropy(3);
        let mut store = fresh();
        store
            .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
            .unwrap();
        for i in 0..5u8 {
            store
                .commit_session::<SeqEntropy>(0, &[i], Some(&[i]), None)
                .unwrap();
        }
        let live = valid_slots(store.medium(), 1);
        assert_eq!(live.len(), 1);
        let key = *live[0].key.expose();
        let generation = live[0].generation;
        let n = store.medium().mutations();
        // global key, global record, destroy old global key, then the hot key destroy.
        store.medium_mut().fail_at(n + 3, false);
        assert_eq!(
            store.delete_session(0, &mut rng),
            Err(StoreError::Medium(MediumError::PowerLoss))
        );
        let mut medium = store.into_medium().reboot();
        let start = medium.mutations();
        medium.fail_at(start + k, false);
        let mut brng = entropy(200);
        let medium = match Store::boot_keeping(medium, &mut brng) {
            Ok((store, _)) => store.into_medium(),
            Err(kept) => {
                assert_eq!(kept.error, StoreError::Medium(MediumError::PowerLoss));
                kept.medium
            }
        };
        // Two further clean boots.
        let (store, _) = Store::boot_keeping(medium.reboot(), &mut brng).unwrap();
        let (store, report) = Store::boot_keeping(store.into_medium().reboot(), &mut brng).unwrap();
        assert!(store.table().entries[0].is_none());
        if in_dump(store.medium(), &key) {
            println!(
                "E2 second power loss at boot mutation +{k}: deleted session's key (gen {generation}) still in dump after two clean boots; report {report:?}; record ids {:?}",
                store.medium().record_ids()
            );
            found.push(k);
        }
    }
    println!("E2 boot-mutation offsets that leave the deleted key: {found:?}");
    assert!(!found.is_empty(), "no offset leaves the key (defect absent)");
}

/// E2b: with that stale key present, a new session at the same index gets its
/// wrapping-key ratchet re-rooted on the deleted session's key at the next boot.
#[test]
fn e2b_new_session_ratchet_is_rooted_on_the_deleted_sessions_key() {
    let mut rng = entropy(3);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    for i in 0..5u8 {
        store
            .commit_session::<SeqEntropy>(0, &[i], Some(&[i]), None)
            .unwrap();
    }
    let live = valid_slots(store.medium(), 1);
    let stale_key = SecretBytes::new(*live[0].key.expose());
    let stale_gen = live[0].generation;
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 3, false);
    assert!(store.delete_session(0, &mut rng).is_err());
    let mut medium = store.into_medium().reboot();
    let start = medium.mutations();
    medium.fail_at(start + 5, false);
    let mut brng = entropy(200);
    let kept = Store::boot_keeping(medium, &mut brng).unwrap_err();
    let (mut store, _) = Store::boot_keeping(kept.medium.reboot(), &mut brng).unwrap();
    assert!(in_dump(store.medium(), stale_key.expose()));

    // A different peer is paired into the freed index and exchanges two frames.
    store
        .create_session(0, fp(9), SessionStatus::Paired, b"new-h", b"new-c", &mut rng)
        .unwrap();
    store
        .commit_session(0, b"new-1", None, Some(&mut rng))
        .unwrap();
    store
        .commit_session(0, b"new-2", None, Some(&mut rng))
        .unwrap();
    let (store, report) = Store::boot_keeping(store.into_medium().reboot(), &mut brng).unwrap();
    println!("E2b report {report:?}");
    assert_eq!(store.load_session(0).unwrap().0, b"new-2");
    let now = valid_slots(store.medium(), 1);
    assert_eq!(now.len(), 1);
    let mut expect = [0u8; 32];
    hkdf_expand_sha256(&stale_key, b"cairn/v1/store/next", &mut expect).unwrap();
    println!(
        "E2b new session's wrapping key generation after boot: {} (stale generation was {stale_gen}); equals Expand(stale key): {}",
        now[0].generation,
        now[0].key.expose() == &expect
    );
    assert_eq!(now[0].generation, stale_gen + 1);
    assert_eq!(now[0].key.expose(), &expect, "not derived from stale key (defect absent)");
}

/// E3: power loss during format leaves a medium that neither boots nor formats.
#[test]
fn e3_interrupted_format_cannot_be_recovered_through_the_api() {
    for (index, torn) in [(0u64, true), (1, false), (1, true)] {
        let mut medium = MemMedium::new(8, 32);
        medium.fail_at(index, torn);
        let mut rng = entropy(4);
        let kept = Store::format_keeping(medium, &mut rng).unwrap_err();
        assert_eq!(kept.error, StoreError::Medium(MediumError::PowerLoss));
        let kept = Store::boot_keeping(kept.medium.reboot(), &mut rng).unwrap_err();
        let boot_error = kept.error;
        let kept = Store::format_keeping(kept.medium.reboot(), &mut rng).unwrap_err();
        println!(
            "E3 format fault at {index} torn={torn}: boot -> {boot_error:?}, format again -> {:?}",
            kept.error
        );
        assert_eq!(boot_error, StoreError::Lost);
        assert_eq!(kept.error, StoreError::Parse);
    }
}

/// E4: a session marked lost keeps its valid wrapping keys (including a
/// superseded lower generation) and its hot record still opens from the dump.
#[test]
fn e4_lost_session_keeps_live_and_superseded_keys() {
    let mut rng = entropy(5);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"secret-hot", b"c", &mut rng)
        .unwrap();
    store
        .commit_session::<SeqEntropy>(0, b"secret-hot-1", None, None)
        .unwrap();
    // Next commit loses power on its record write: slots g and g+1 are both valid.
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 1, false);
    assert!(store
        .commit_session::<SeqEntropy>(0, b"secret-hot-2", None, None)
        .is_err());
    let mut medium = store.into_medium().reboot();
    // The cold record is damaged (not a power-loss outcome: medium corruption).
    medium.write_record(2, RecordSlot::A, b"garbage").unwrap();
    let before: Vec<u64> = valid_slots(&medium, 1).iter().map(|s| s.generation).collect();
    let mut brng = entropy(300);
    let (store, report) = Store::boot_keeping(medium, &mut brng).unwrap();
    assert_eq!(report.lost_sessions, vec![0]);
    let after = valid_slots(store.medium(), 1);
    let gens: Vec<u64> = after.iter().map(|s| s.generation).collect();
    println!("E4 valid hot key generations before boot {before:?}, after boot {gens:?}");
    assert_eq!(gens.len(), 2, "keys of the lost session were destroyed (defect absent)");
    let mut opened = 0;
    for slot in &after {
        for which in [RecordSlot::A, RecordSlot::B] {
            if let Some(bytes) = store.medium().read_record(1, which) {
                if let Some(record) = open_record(&bytes, &slot.key) {
                    opened += 1;
                    println!(
                        "E4 hot record gen {} of the LOST session still opens: {:?}",
                        record.generation,
                        String::from_utf8_lossy(&record.plaintext[46..])
                    );
                }
            }
        }
    }
    assert!(opened >= 1);
    // And a second boot does not clean it either.
    let (store, _) = Store::boot_keeping(store.into_medium().reboot(), &mut brng).unwrap();
    assert_eq!(valid_slots(store.medium(), 1).len(), 2);
}

/// E5: commit_table can drop a row; the session's key and records stay readable until a reboot.
#[test]
fn e5_commit_table_can_unlist_a_session_without_destroying_its_key() {
    let mut rng = entropy(6);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"hot", b"c", &mut rng)
        .unwrap();
    store.commit_table(&SessionTable::empty(), &mut rng).unwrap();
    assert_eq!(store.load_session(0), Err(StoreError::NoSuchSession));
    let slots = valid_slots(store.medium(), 1);
    println!("E5 valid key slots for the unlisted session after commit_table: {}", slots.len());
    assert_eq!(slots.len(), 1);
    let bytes = store.medium().read_record(1, RecordSlot::A).unwrap();
    assert!(open_record(&bytes, &slots[0].key).is_some());
}

/// E5b: commit_table can also list a row that has no records; and change a fingerprint.
#[test]
fn e5b_commit_table_accepts_rows_with_no_session_material() {
    let mut rng = entropy(6);
    let mut store = fresh();
    let mut table = SessionTable::empty();
    table.entries[7] = Some((fp(7), SessionStatus::Paired));
    assert_eq!(store.commit_table(&table, &mut rng), Ok(()));
    println!("E5b load of a listed row with no records: {:?}", store.load_session(7));
    let mut brng = entropy(301);
    let (_, report) = Store::boot_keeping(store.into_medium().reboot(), &mut brng).unwrap();
    println!("E5b boot report: {report:?}");
    assert_eq!(report.lost_sessions, vec![7]);
}

/// E6: one hostile or corrupted valid-looking slot at generation u64::MAX for a
/// session's hot record fails the whole boot (every session), forever.
#[test]
fn e6_max_generation_slot_fails_every_boot() {
    let mut rng = entropy(7);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"a", b"c", &mut rng)
        .unwrap();
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"b", b"c", &mut rng)
        .unwrap();
    let planted = encode_slot(1, u64::MAX, &SecretBytes::new([0x77; 32]));
    store.medium_mut().write_key_slot(&planted, None).unwrap();
    let mut medium = store.into_medium();
    for round in 0..3 {
        let mut brng = entropy(400 + round);
        let kept = Store::boot_keeping(medium.reboot(), &mut brng).unwrap_err();
        println!("E6 boot {round}: {:?}", kept.error);
        assert_eq!(kept.error, StoreError::Parse);
        medium = kept.medium;
    }
}

/// E7: no panic from hostile medium contents (R9). Structured fuzz of a booted store.
#[test]
fn e7_boot_does_not_panic_on_mutated_media() {
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
            self.0 >> 24
        }
    }
    let mut g = Lcg(0xC0FFEE);
    let mut outcomes = std::collections::BTreeMap::<String, u32>::new();
    for round in 0..3000u32 {
        let mut rng = entropy(u128::from(round) + 10);
        let mut store = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
        store
            .create_session(0, fp(1), SessionStatus::Paired, b"hot0", b"cold0", &mut rng)
            .unwrap();
        store
            .create_session(63, fp(2), SessionStatus::Pending, b"hot63", b"cold63", &mut rng)
            .unwrap();
        store
            .commit_session::<SeqEntropy>(0, b"x", Some(b"y"), None)
            .unwrap();
        let slots: Vec<DecodedSlot> = store
            .medium()
            .key_slots()
            .iter()
            .filter_map(|(_, b)| decode_slot(b))
            .collect();
        let m = store.medium_mut();
        for _ in 0..(1 + g.next() % 4) {
            let id = [0u16, 1, 2, 127, 128, 129, 200, 65535][(g.next() % 8) as usize];
            let which = if g.next() % 2 == 0 { RecordSlot::A } else { RecordSlot::B };
            match g.next() % 7 {
                0 => {
                    let len = (g.next() % 80) as usize;
                    let bytes: Vec<u8> = (0..len).map(|_| g.next() as u8).collect();
                    let _ = m.write_record(id, which, &bytes);
                }
                1 => {
                    // A record that opens under a real key but holds arbitrary plaintext.
                    let slot = &slots[(g.next() as usize) % slots.len()];
                    let len = [0usize, 1, 45, 46, 47, 2114, 2115, 2116, 2200][(g.next() % 9) as usize];
                    let mut plain: Vec<u8> = (0..len).map(|_| g.next() as u8).collect();
                    if !plain.is_empty() && g.next() % 2 == 0 {
                        plain[0] = 1;
                    }
                    if plain.len() > 1 && g.next() % 2 == 0 {
                        plain[1] = (g.next() % 3) as u8;
                    }
                    let frame = seal_record(slot.record_id, slot.generation, &slot.key, &plain).unwrap();
                    let _ = m.write_record(slot.record_id, which, &frame);
                }
                2 => {
                    if let Some(mut bytes) = m.read_record(id, which) {
                        if !bytes.is_empty() {
                            let at = (g.next() as usize) % bytes.len();
                            bytes[at] ^= 1 << (g.next() % 8);
                            let cut = (g.next() as usize) % (bytes.len() + 1);
                            if g.next() % 3 == 0 {
                                bytes.truncate(cut);
                            }
                            let _ = m.write_record(id, which, &bytes);
                        }
                    }
                }
                3 => {
                    let mut raw = [0u8; 50];
                    for b in &mut raw {
                        *b = g.next() as u8;
                    }
                    raw[0] = 0;
                    raw[1] = (g.next() % 4) as u8;
                    let _ = m.write_key_slot(&raw, None);
                }
                4 => {
                    let generation = [0u64, 1, 2, u64::MAX - 1, u64::MAX][(g.next() % 5) as usize];
                    let id = [0u16, 1, 2, 127, 128, 129, 65535][(g.next() % 7) as usize];
                    let key = SecretBytes::new([g.next() as u8; 32]);
                    let _ = m.write_key_slot(&encode_slot(id, generation, &key), None);
                    if g.next() % 2 == 0 {
                        let frame = seal_record(id, generation, &key, &[1u8; 50]).unwrap();
                        let _ = m.write_record(id, which, &frame);
                    }
                }
                5 => {
                    let _ = m.destroy_record(id, which);
                }
                _ => {
                    let all = m.key_slots();
                    if !all.is_empty() {
                        let addr = all[(g.next() as usize) % all.len()].0;
                        let _ = m.destroy_key_slot(addr);
                    }
                }
            }
        }
        let mut brng = entropy(u128::from(round) + 5000);
        let label = match Store::boot_keeping(store.into_medium().reboot(), &mut brng) {
            Ok((store, report)) => {
                for s in 0..=255u8 {
                    let _ = store.load_session(s);
                }
                format!("ok lost={}", report.lost_sessions.len())
            }
            Err(kept) => format!("err {:?}", kept.error),
        };
        *outcomes.entry(label).or_default() += 1;
    }
    println!("E7 outcomes over 3000 mutated media (no panic): {outcomes:?}");
}

/// E8: the in-memory medium erases a sector that holds a LIVE key and programs
/// it back, without counting a mutation, so no power-loss index lands inside it.
#[test]
fn e8_sector_rebuild_with_live_key_is_not_a_counted_mutation() {
    let mut rng = entropy(8);
    let mut store = Store::format_keeping(MemMedium::new(2, 2), &mut rng).unwrap();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let mut per_commit = Vec::new();
    for i in 0..12u8 {
        let before = store.medium().mutations();
        let log_before = store.medium().op_log().len();
        store.commit_session::<SeqEntropy>(0, &[i], None, None).unwrap();
        per_commit.push((
            store.medium().mutations() - before,
            store.medium().op_log().len() - log_before,
        ));
    }
    println!("E8 (mutations, log entries) per commit on a 2x2 ring: {per_commit:?}");
    assert!(per_commit.iter().all(|entry| *entry == (3, 3)));
    let erases = store
        .medium()
        .op_log()
        .iter()
        .filter(|op| !matches!(op, MemOp::WriteKeySlot { .. } | MemOp::DestroyKeySlot { .. } | MemOp::WriteRecord { .. } | MemOp::DestroyRecord { .. }))
        .count();
    assert_eq!(erases, 0);
}

/// E11: a cold record's generation counter is sealed twice with different
/// plaintexts across a power loss (different cold keys). The shipped
/// `unique_seals` audit would flag this, but the power test never commits
/// after its recovery boot.
#[test]
fn e11_cold_generation_is_written_twice_after_a_power_loss() {
    let mut rng = entropy(9);
    let mut store = fresh();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c0", &mut rng)
        .unwrap();
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 2, false); // key slot and cold record land; hot record does not
    assert!(store
        .commit_session::<SeqEntropy>(0, b"h1", Some(b"cold-first"), None)
        .is_err());
    let mut brng = entropy(500);
    let (mut store, report) = Store::boot_keeping(store.into_medium().reboot(), &mut brng).unwrap();
    assert!(report.lost_sessions.is_empty());
    assert_eq!(store.load_session(0).unwrap(), (b"h".to_vec(), b"c0".to_vec()));
    store
        .commit_session::<SeqEntropy>(0, b"h2", Some(b"cold-second"), None)
        .unwrap();
    let mut seen = std::collections::BTreeMap::<(u16, u64), Vec<Vec<u8>>>::new();
    for op in store.medium().op_log() {
        if let MemOp::WriteRecord { record_id, bytes, complete: true, .. } = op {
            let generation = u64::from_be_bytes(bytes[3..11].try_into().unwrap());
            let entry = seen.entry((*record_id, generation)).or_default();
            if !entry.contains(bytes) {
                entry.push(bytes.clone());
            }
        }
    }
    let twice: Vec<_> = seen.iter().filter(|(_, v)| v.len() > 1).map(|(k, v)| (*k, v.len())).collect();
    println!("E11 (record_id, generation) pairs with more than one distinct complete ciphertext: {twice:?}");
    assert_eq!(twice, vec![((2, 1), 2)]);
}
