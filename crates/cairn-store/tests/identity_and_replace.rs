//! The secret part of the node-wide settings (controller's ruling of
//! 2026-11-22, `stages/00_design/output/decisions.md`: the device identity
//! lives in the global record's settings) and the two store calls a replacing
//! pairing needs (§6.4 "Re-keying in person"; R7-34: the replacement takes a
//! free index): a Pending row beside the old one on R, and a create that
//! removes the old row in its own global commit on I.
#![forbid(unsafe_code)]

mod common;

use cairn_store::mem::MemMedium;
use cairn_store::{SecretSettings, SessionStatus, Store, StoreError, MAX_SESSIONS};

use common::{entropy, fp};

/// Fails to compile when `$type` implements `$bound` (as in `secret_hygiene.rs`).
macro_rules! assert_not_impl {
    ($name:ident, $type:ty, $bound:path) => {
        #[allow(dead_code)]
        fn $name() {
            trait Probe<Marker> {
                fn probe() {}
            }
            struct Implements;
            impl<T: ?Sized> Probe<()> for T {}
            impl<T: ?Sized + $bound> Probe<Implements> for T {}
            let _ = <$type as Probe<_>>::probe;
        }
    };
}

assert_not_impl!(secret_settings_is_not_clone, SecretSettings, Clone);
assert_not_impl!(
    secret_settings_is_not_debug,
    SecretSettings,
    core::fmt::Debug
);

/// The size the ruling stores: a 32-byte X-Wing seed and a 6655-byte
/// certificate (§5), with a version byte and a flag.
const IDENTITY_LEN: usize = 1 + 32 + 1 + 6655;

fn fresh() -> Store<MemMedium> {
    Store::format_keeping(MemMedium::new(8, 32), &mut entropy(1)).expect("format")
}

fn boot(medium: MemMedium, seed: u128) -> Store<MemMedium> {
    match Store::boot_keeping(medium.reboot(), &mut entropy(seed)) {
        Ok((store, _)) => store,
        Err(kept) => panic!("boot failed: {:?}", kept.error),
    }
}

fn identity(byte: u8) -> SecretSettings {
    SecretSettings::new(vec![byte; IDENTITY_LEN])
}

fn rows(store: &Store<MemMedium>) -> Vec<(usize, [u8; 32], SessionStatus)> {
    store
        .table()
        .entries
        .iter()
        .enumerate()
        .filter_map(|(index, row)| row.map(|(fp, status)| (index, fp, status)))
        .collect()
}

#[test]
fn a_new_store_holds_no_secret_settings() {
    assert!(fresh().secret_settings().is_empty());
}

#[test]
fn secret_settings_survive_reboot_and_every_other_global_commit() {
    let mut store = fresh();
    let mut rng = entropy(2);
    store
        .commit_secret_settings(identity(7), &mut rng)
        .expect("commit");
    store
        .create_session(0, fp(1), SessionStatus::Pending, b"h", b"c", &mut rng)
        .expect("create");
    let mut table = store.table().clone();
    table.entries[0] = Some((fp(1), SessionStatus::Paired));
    table.settings = b"plain".to_vec();
    store.commit_table(&table, &mut rng).expect("table");
    store
        .create_session(1, fp(2), SessionStatus::Paired, b"h", b"c", &mut rng)
        .expect("create");
    store.delete_session(1, &mut rng).expect("delete");
    assert_eq!(store.secret_settings().expose(), &[7u8; IDENTITY_LEN][..]);
    let store = boot(store.into_medium(), 3);
    assert_eq!(store.secret_settings().expose(), &[7u8; IDENTITY_LEN][..]);
    assert_eq!(store.table().settings, b"plain");
    assert_eq!(rows(&store), vec![(0, fp(1), SessionStatus::Paired)]);
}

/// The size the ruling asks about: 64 sessions listed and the identity.
#[test]
fn the_global_record_holds_64_sessions_and_the_identity() {
    let mut store = fresh();
    let mut rng = entropy(4);
    for s in 0..MAX_SESSIONS {
        let n = u8::try_from(s).unwrap();
        store
            .create_session(n, fp(n), SessionStatus::Paired, b"h", b"c", &mut rng)
            .expect("create");
    }
    store
        .commit_secret_settings(identity(9), &mut rng)
        .expect("commit with 64 rows");
    let store = boot(store.into_medium(), 5);
    assert_eq!(rows(&store).len(), MAX_SESSIONS);
    assert_eq!(store.secret_settings().len(), IDENTITY_LEN);
}

#[test]
fn secret_settings_longer_than_a_u16_are_refused_and_nothing_is_written() {
    let mut store = fresh();
    let before = store.medium().mutations();
    let huge = SecretSettings::new(vec![1; usize::from(u16::MAX) + 1]);
    assert_eq!(
        store.commit_secret_settings(huge, &mut entropy(6)),
        Err(StoreError::Parse)
    );
    assert_eq!(store.medium().mutations(), before);
    assert!(store.secret_settings().is_empty());
}

/// A power loss at every mutation of the commit: after the reboot the secret
/// settings are the old value or the new one.
#[test]
fn a_power_loss_in_a_secret_commit_leaves_the_old_or_the_new_value() {
    let probe = {
        let mut store = fresh();
        store
            .commit_secret_settings(identity(1), &mut entropy(7))
            .unwrap();
        let before = store.medium().mutations();
        store
            .commit_secret_settings(identity(2), &mut entropy(8))
            .unwrap();
        store.medium().mutations() - before
    };
    assert!(probe >= 3);
    for k in 0..probe {
        for torn in [false, true] {
            let mut store = fresh();
            store
                .commit_secret_settings(identity(1), &mut entropy(7))
                .unwrap();
            let at = store.medium().mutations() + k;
            store.medium_mut().fail_at(at, torn);
            assert!(store
                .commit_secret_settings(identity(2), &mut entropy(8))
                .is_err());
            assert_eq!(store.secret_settings().expose()[0], 1, "RAM keeps the old");
            let store = boot(store.into_medium(), 9);
            let first = store.secret_settings().expose()[0];
            assert!(first == 1 || first == 2, "k {k} torn {torn}: {first}");
            assert_eq!(store.secret_settings().len(), IDENTITY_LEN);
        }
    }
}

#[test]
fn create_session_still_refuses_a_listed_fingerprint() {
    let mut store = fresh();
    let mut rng = entropy(10);
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    assert_eq!(
        store.create_session(1, fp(1), SessionStatus::Pending, b"h", b"c", &mut rng),
        Err(StoreError::SessionExists)
    );
}

#[test]
fn a_pending_row_beside_the_old_one_loads_after_reboot() {
    let mut store = fresh();
    let mut rng = entropy(11);
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"old", b"c", &mut rng)
        .unwrap();
    store
        .create_pending_beside(1, fp(1), b"new", b"c", &mut rng)
        .expect("beside");
    // A third row for the same peer is refused, and so is a new peer.
    assert_eq!(
        store.create_pending_beside(2, fp(1), b"h", b"c", &mut rng),
        Err(StoreError::SessionExists)
    );
    assert_eq!(
        store.create_pending_beside(2, fp(5), b"h", b"c", &mut rng),
        Err(StoreError::NoSuchSession)
    );
    let store = boot(store.into_medium(), 12);
    assert_eq!(
        rows(&store),
        vec![
            (0, fp(1), SessionStatus::Paired),
            (1, fp(1), SessionStatus::Pending)
        ]
    );
    assert_eq!(store.load_session(0).unwrap().0, b"old");
    assert_eq!(store.load_session(1).unwrap().0, b"new");
}

/// Two rows of one fingerprint where neither is Pending do not encode, so
/// the Pending replacement cannot be promoted by a plain table commit.
#[test]
fn a_table_commit_cannot_promote_a_replacement_beside_its_old_row() {
    let mut store = fresh();
    let mut rng = entropy(13);
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    store
        .create_pending_beside(1, fp(1), b"h", b"c", &mut rng)
        .unwrap();
    let before = store.medium().mutations();
    let mut table = store.table().clone();
    table.entries[1] = Some((fp(1), SessionStatus::Paired));
    assert_eq!(
        store.commit_table(&table, &mut rng),
        Err(StoreError::SessionExists)
    );
    assert_eq!(store.medium().mutations(), before);
}

fn replacement_on_r() -> Store<MemMedium> {
    let mut store = fresh();
    let mut rng = entropy(14);
    store
        .create_session(0, fp(1), SessionStatus::Paired, b"old", b"c", &mut rng)
        .unwrap();
    store
        .create_pending_beside(1, fp(1), b"new", b"c", &mut rng)
        .unwrap();
    store
}

#[test]
fn supersede_promotes_the_replacement_and_removes_the_old_row() {
    let mut store = replacement_on_r();
    store
        .supersede(1, 0, SessionStatus::Paired, &mut entropy(15))
        .expect("supersede");
    assert_eq!(rows(&store), vec![(1, fp(1), SessionStatus::Paired)]);
    assert_eq!(store.load_session(0), Err(StoreError::NoSuchSession));
    let store = boot(store.into_medium(), 16);
    assert_eq!(rows(&store), vec![(1, fp(1), SessionStatus::Paired)]);
    assert_eq!(store.load_session(1).unwrap().0, b"new");
}

#[test]
fn supersede_refuses_rows_of_different_peers_and_writes_nothing() {
    let mut store = replacement_on_r();
    let mut rng = entropy(17);
    store
        .create_session(2, fp(2), SessionStatus::Paired, b"h", b"c", &mut rng)
        .unwrap();
    let before = store.medium().mutations();
    for (keep, drop) in [(1, 2), (1, 1), (1, 3)] {
        assert_eq!(
            store.supersede(keep, drop, SessionStatus::Paired, &mut rng),
            Err(StoreError::NoSuchSession)
        );
    }
    assert_eq!(store.medium().mutations(), before);
}

/// Power loss at every mutation of R's promotion: after the reboot the two
/// rows are as before, or only the promoted one is left.
#[test]
fn a_power_loss_in_supersede_leaves_both_rows_or_the_promoted_one() {
    let probe = {
        let mut store = replacement_on_r();
        let before = store.medium().mutations();
        store
            .supersede(1, 0, SessionStatus::Paired, &mut entropy(18))
            .unwrap();
        store.medium().mutations() - before
    };
    for k in 0..probe {
        for torn in [false, true] {
            let mut store = replacement_on_r();
            let at = store.medium().mutations() + k;
            store.medium_mut().fail_at(at, torn);
            assert!(store
                .supersede(1, 0, SessionStatus::Paired, &mut entropy(18))
                .is_err());
            let store = boot(store.into_medium(), 19);
            let rows = rows(&store);
            let before = vec![
                (0, fp(1), SessionStatus::Paired),
                (1, fp(1), SessionStatus::Pending),
            ];
            let after = vec![(1, fp(1), SessionStatus::Paired)];
            assert!(
                rows == before || rows == after,
                "k {k} torn {torn}: {rows:?}"
            );
            for (index, _, _) in rows {
                assert!(store.load_session(u8::try_from(index).unwrap()).is_ok());
            }
        }
    }
}

fn old_on_i() -> Store<MemMedium> {
    let mut store = fresh();
    store
        .create_session(
            3,
            fp(2),
            SessionStatus::Paired,
            b"old",
            b"c",
            &mut entropy(20),
        )
        .unwrap();
    store
}

#[test]
fn create_replacing_swaps_the_rows_in_one_commit() {
    let mut store = old_on_i();
    store
        .create_replacing(
            0,
            3,
            fp(2),
            SessionStatus::Paired,
            b"new",
            b"c",
            &mut entropy(21),
        )
        .expect("replace");
    assert_eq!(rows(&store), vec![(0, fp(2), SessionStatus::Paired)]);
    let store = boot(store.into_medium(), 22);
    assert_eq!(rows(&store), vec![(0, fp(2), SessionStatus::Paired)]);
    assert_eq!(store.load_session(0).unwrap().0, b"new");
}

#[test]
fn create_replacing_refuses_an_old_row_of_another_peer() {
    let mut store = old_on_i();
    let before = store.medium().mutations();
    assert_eq!(
        store.create_replacing(
            0,
            3,
            fp(9),
            SessionStatus::Paired,
            b"h",
            b"c",
            &mut entropy(23)
        ),
        Err(StoreError::NoSuchSession)
    );
    assert_eq!(
        store.create_replacing(
            0,
            4,
            fp(2),
            SessionStatus::Paired,
            b"h",
            b"c",
            &mut entropy(23)
        ),
        Err(StoreError::NoSuchSession)
    );
    assert_eq!(store.medium().mutations(), before);
}

/// Power loss at every mutation of I's replacing create: after the reboot
/// exactly one session with the peer is listed, the old one or the new one,
/// and it loads.
#[test]
fn a_power_loss_in_create_replacing_leaves_the_old_or_the_new_session() {
    let probe = {
        let mut store = old_on_i();
        let before = store.medium().mutations();
        store
            .create_replacing(
                0,
                3,
                fp(2),
                SessionStatus::Paired,
                b"new",
                b"c",
                &mut entropy(24),
            )
            .unwrap();
        store.medium().mutations() - before
    };
    for k in 0..probe {
        for torn in [false, true] {
            let mut store = old_on_i();
            let at = store.medium().mutations() + k;
            store.medium_mut().fail_at(at, torn);
            assert!(store
                .create_replacing(
                    0,
                    3,
                    fp(2),
                    SessionStatus::Paired,
                    b"new",
                    b"c",
                    &mut entropy(24)
                )
                .is_err());
            let store = boot(store.into_medium(), 25);
            let rows = rows(&store);
            assert_eq!(rows.len(), 1, "k {k} torn {torn}: {rows:?}");
            let (index, peer, status) = rows[0];
            assert_eq!((peer, status), (fp(2), SessionStatus::Paired));
            let hot = store.load_session(u8::try_from(index).unwrap()).unwrap().0;
            match index {
                3 => assert_eq!(hot, b"old"),
                0 => assert_eq!(hot, b"new"),
                other => panic!("row {other}"),
            }
        }
    }
}

/// A device that was R in a replacing pairing holds a Paired row and a
/// Pending row for one peer, at the given indices. S1 review B1: I's
/// replacement must leave no older row beside the new one, so that a delayed
/// frame of the older Pending session cannot promote it over the new one.
fn paired_then_pending_at(paired: u8, pending: u8) -> Store<MemMedium> {
    let mut store = fresh();
    let mut rng = entropy(26);
    store
        .create_session(
            paired,
            fp(2),
            SessionStatus::Paired,
            b"paired",
            b"c",
            &mut rng,
        )
        .unwrap();
    store
        .create_pending_beside(pending, fp(2), b"pending", b"c", &mut rng)
        .unwrap();
    store
}

#[test]
fn create_replacing_removes_every_row_of_the_peer() {
    // Paired at 0 and Pending at 1, then Paired at 1 and Pending at 0; `old`
    // names either row.
    for (paired, pending) in [(0u8, 1u8), (1, 0)] {
        for old in [paired, pending] {
            let mut store = paired_then_pending_at(paired, pending);
            store
                .create_replacing(
                    2,
                    old,
                    fp(2),
                    SessionStatus::Paired,
                    b"new",
                    b"c",
                    &mut entropy(27),
                )
                .expect("replace");
            let want = vec![(2, fp(2), SessionStatus::Paired)];
            assert_eq!(
                rows(&store),
                want,
                "paired {paired} pending {pending} old {old}"
            );
            assert_eq!(store.load_session(paired), Err(StoreError::NoSuchSession));
            assert_eq!(store.load_session(pending), Err(StoreError::NoSuchSession));
            let store = boot(store.into_medium(), 28);
            assert_eq!(rows(&store), want);
            assert_eq!(store.load_session(2).unwrap().0, b"new");
        }
    }
}

/// Power loss at every mutation of a replacement that removes two rows: after
/// the reboot both old rows are listed, or only the new one.
#[test]
fn a_power_loss_in_a_two_row_replacement_leaves_the_old_rows_or_the_new_one() {
    let run = |store: &mut Store<MemMedium>| {
        store.create_replacing(
            2,
            0,
            fp(2),
            SessionStatus::Paired,
            b"new",
            b"c",
            &mut entropy(29),
        )
    };
    let probe = {
        let mut store = paired_then_pending_at(0, 1);
        let before = store.medium().mutations();
        run(&mut store).unwrap();
        store.medium().mutations() - before
    };
    let before = vec![
        (0, fp(2), SessionStatus::Paired),
        (1, fp(2), SessionStatus::Pending),
    ];
    let after = vec![(2, fp(2), SessionStatus::Paired)];
    for k in 0..probe {
        for torn in [false, true] {
            let mut store = paired_then_pending_at(0, 1);
            let at = store.medium().mutations() + k;
            store.medium_mut().fail_at(at, torn);
            assert!(run(&mut store).is_err());
            let store = boot(store.into_medium(), 30);
            let rows = rows(&store);
            assert!(
                rows == before || rows == after,
                "k {k} torn {torn}: {rows:?}"
            );
            for (index, _, _) in rows {
                assert!(store.load_session(u8::try_from(index).unwrap()).is_ok());
            }
        }
    }
}
