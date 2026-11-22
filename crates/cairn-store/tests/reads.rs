//! Medium read errors (R7-22 ii, R7-21 "every read succeeded") in the cases
//! the conformance units (`conformance/tests/m1_rulings_reads/`) do not
//! isolate: a failed listing of record ids in boot step 3, and read errors
//! after boot.
#![forbid(unsafe_code)]

mod common;

use cairn_primitives::SecretBytes;
use cairn_store::keyring::{decode_slot, encode_slot};
use cairn_store::mem::{MemMedium, ReadFault};
use cairn_store::{Medium, MediumError, RecordSlot, SessionStatus, Store, StoreError};

use common::{entropy, fp, SeqEntropy};

const IO: StoreError = StoreError::Medium(MediumError::Io);

fn one_session() -> MemMedium {
    let mut store = Store::format_keeping(MemMedium::new(8, 32), &mut entropy(1)).expect("format");
    store
        .create_session(
            0,
            fp(1),
            SessionStatus::Paired,
            b"hot",
            b"cold",
            &mut entropy(2),
        )
        .expect("create");
    store.into_medium().reboot()
}

fn boot(medium: MemMedium, seed: u128) -> (Store<MemMedium>, cairn_store::BootReport) {
    match Store::boot_keeping(medium, &mut entropy(seed)) {
        Ok(pair) => pair,
        Err(kept) => panic!("boot failed: {:?}", kept.error),
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// Boot step 3 reads the record ids before it destroys anything. When that
/// listing fails, the step destroys nothing, not even an unlisted key slot
/// (R7-22 ii, "boot step 3 included"); the next boot does it.
#[test]
fn a_failed_listing_of_record_ids_makes_boot_step_3_destroy_nothing() {
    let mut medium = one_session();
    let unlisted = encode_slot(9, 3, &SecretBytes::new([0x91; 32]));
    medium
        .write_key_slot(&unlisted, None)
        .expect("unlisted key");
    medium
        .write_record(9, RecordSlot::A, b"unlisted record")
        .expect("unlisted record");
    medium.fail_reads(ReadFault::RecordIds);
    let (store, report) = boot(medium, 3);
    assert!(report.destroyed_unlisted.is_empty(), "{report:?}");
    assert!(contains(&store.medium().dump(), &unlisted));
    assert_eq!(
        store.medium().read_record(9, RecordSlot::A),
        Ok(Some(b"unlisted record".to_vec()))
    );
    assert_eq!(
        store.load_session(0),
        Ok((b"hot".to_vec(), b"cold".to_vec()))
    );
    let (store, report) = boot(store.into_medium().reboot(), 4);
    assert_eq!(report.destroyed_unlisted, vec![9]);
    assert!(!contains(&store.medium().dump(), &unlisted));
}

/// After boot, a failed read in `load_session` is returned as `Medium(Io)`:
/// not `Lost`, no plaintext, nothing written. Once the read works again, the
/// session loads.
#[test]
fn a_read_error_in_load_session_is_io_not_lost() {
    for (record_id, what) in [(1u16, "hot"), (2, "cold")] {
        let (mut store, _) = boot(one_session(), 5);
        let mutations = store.medium().mutations();
        store.medium_mut().fail_reads(ReadFault::Record(record_id));
        assert_eq!(store.load_session(0), Err(IO), "{what}");
        assert_eq!(store.medium().mutations(), mutations, "{what}");
        let (store, report) = boot(store.into_medium().reboot(), 6);
        assert!(report.lost_sessions.is_empty(), "{what}");
        assert_eq!(
            store.load_session(0),
            Ok((b"hot".to_vec(), b"cold".to_vec())),
            "{what}"
        );
    }
}

/// After boot, a commit whose key ring cannot be read is refused before it
/// writes anything, and the session is intact at the next boot.
#[test]
fn a_ring_read_error_after_boot_writes_and_destroys_nothing() {
    let (mut store, _) = boot(one_session(), 7);
    let at = store
        .medium()
        .key_slots()
        .expect("ring")
        .iter()
        .find(|(_, bytes)| decode_slot(bytes).is_some_and(|slot| slot.record_id == 1))
        .map(|(addr, _)| *addr)
        .expect("the session's key");
    let before = store.medium().dump();
    let mutations = store.medium().mutations();
    store.medium_mut().fail_reads(ReadFault::KeySlot(at));
    assert_eq!(
        store.commit_session::<SeqEntropy>(0, b"new", None, None),
        Err(IO)
    );
    assert_eq!(store.medium().mutations(), mutations);
    assert_eq!(store.medium().dump(), before);
    // An `Io` error stops the store until the next boot, as any other medium
    // `Io` error does (R7-23 b).
    assert_eq!(store.poisoned(), Some(IO));
    let (store, report) = boot(store.into_medium().reboot(), 8);
    assert!(report.lost_sessions.is_empty());
    assert_eq!(
        store.load_session(0),
        Ok((b"hot".to_vec(), b"cold".to_vec()))
    );
}

/// R7-21: `format` reads every location of its check, so a failed read of a
/// record slot is never taken for an erased one, even when it is the only
/// slot that is programmed.
#[test]
fn format_never_takes_a_failed_read_for_an_erased_slot() {
    let mut medium = MemMedium::new(4, 8);
    medium
        .write_record(127, RecordSlot::B, b"a session record")
        .expect("record");
    let before = medium.dump();
    medium.fail_reads(ReadFault::Record(127));
    let kept = match Store::format_keeping(medium, &mut entropy(9)) {
        Ok(_) => panic!("format under a read error"),
        Err(kept) => kept,
    };
    assert_eq!(kept.error, IO);
    assert_eq!(kept.medium.dump(), before);
    let kept = match Store::format_keeping(kept.medium.reboot(), &mut entropy(10)) {
        Ok(_) => panic!("format over a session record"),
        Err(kept) => kept,
    };
    assert_eq!(kept.error, StoreError::Unavailable);
}
