//! Reviewer experiments, part 3.
#![forbid(unsafe_code)]

mod common;

use cairn_store::keyring::decode_slot;
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::{Medium, SessionStatus, SlotAddr, Store};

use common::{entropy, fp, SeqEntropy};

/// E12: at a boot that loads G < H, the new slot H+1 may be programmed into the
/// erase sector that holds slot G, the only loadable generation at that moment.
#[test]
fn e12_boot_slot_may_share_the_sector_of_the_loaded_generation() {
    let mut rng = entropy(10);
    let mut store = Store::format_keeping(MemMedium::new(8, 32), &mut rng).unwrap();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let n = store.medium().mutations();
    store.medium_mut().fail_at(n + 1, false); // slot g+1 lands, record does not
    assert!(store
        .commit_session::<SeqEntropy>(0, b"h1", None, None)
        .is_err());
    let medium = store.into_medium().reboot();
    let before: Vec<(SlotAddr, u64)> = medium
        .key_slots()
        .iter()
        .filter_map(|(addr, bytes)| {
            decode_slot(bytes)
                .filter(|s| s.record_id == 1)
                .map(|s| (*addr, s.generation))
        })
        .collect();
    let mark = medium.op_log().len();
    let mut brng = entropy(600);
    let (store, _) = Store::boot_keeping(medium, &mut brng).unwrap();
    let new_addr = store.medium().op_log()[mark..]
        .iter()
        .find_map(|op| match op {
            MemOp::WriteKeySlot { addr, bytes, .. } => decode_slot(bytes)
                .filter(|s| s.record_id == 1)
                .map(|_| *addr),
            _ => None,
        })
        .unwrap();
    println!("E12 hot slots before boot (addr, generation): {before:?}; boot wrote the new hot slot at {new_addr:?}");
    let loaded = before.iter().find(|(_, g)| *g == 0).unwrap().0;
    assert_eq!(loaded.sector, new_addr.sector);
}

/// E13: the sector rebuild that erases a sector holding a live key: how often
/// it runs on the 2x2 ring used by `reclaim_lets_a_two_sector_ring_keep_committing`.
/// Observed from outside: a live key's slot bytes are unchanged, while destroyed
/// (all-zero) slots in its sector turn back into erased ones with no logged operation.
#[test]
fn e13_live_key_sector_is_erased_without_a_logged_operation() {
    let mut rng = entropy(20);
    let mut store = Store::format_keeping(MemMedium::new(2, 2), &mut rng).unwrap();
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let mut rebuilds = 0;
    for i in 0..12u8 {
        let zero_before: Vec<SlotAddr> = store
            .medium()
            .key_slots()
            .iter()
            .filter(|(_, b)| b.iter().all(|x| *x == 0))
            .map(|(a, _)| *a)
            .collect();
        let live_sectors: Vec<u16> = store
            .medium()
            .key_slots()
            .iter()
            .filter(|(_, b)| decode_slot(b).is_some())
            .map(|(a, _)| a.sector)
            .collect();
        let log_before = store.medium().op_log().len();
        store
            .commit_session::<SeqEntropy>(0, &[i], None, None)
            .unwrap();
        let ops = &store.medium().op_log()[log_before..];
        // The first op is the new key slot. If it landed on an address that was a
        // destroyed (zero) slot in a sector that also held a live key, a rebuild ran.
        if let MemOp::WriteKeySlot { addr, .. } = &ops[0] {
            if zero_before.contains(addr) && live_sectors.contains(&addr.sector) {
                rebuilds += 1;
            }
        }
    }
    println!("E13 commits (of 12) whose key write reused a destroyed slot in a sector holding a live key: {rebuilds}");
    assert!(rebuilds > 0);
}
