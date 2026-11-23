//! Tests for the S6 slice review (PASS WITH FIXES), one block per finding. Each failed
//! before its fix.

mod common;

use cairn_registry::{
    resolve, Checkpoint, Client, Config, KeyStatus, RegistryError, SourceId, GENESIS_HEAD,
    SIGNATURE_LEN,
};
use common::{bundle, junk, Chain, Holder, REGISTRY};

const CFG: Config = Config {
    min_sources: 2,
    max_entries: 1024,
    max_sources: 4,
    max_watched: 4,
    max_kept: 64,
};

fn status(chain: &Chain, h: &Holder) -> Result<KeyStatus, RegistryError> {
    resolve(&REGISTRY, &h.key(), &chain.entries)
}

// ---- Finding 1: a third party cannot brick an identity by reordering ----

#[test]
fn copied_later_version_landing_first_does_not_brick() {
    // The holder broadcasts v2 and v3; someone copies v3 and lands it first.
    let h = Holder::new(1);
    let mut c = Chain::default();
    c.append(h.publish(1, bundle(1)));
    let v2 = h.publish(2, bundle(2));
    let v3 = h.publish(3, bundle(3));
    c.append(v3.clone());
    assert_eq!(
        status(&c, &h),
        Ok(KeyStatus::Current {
            version: 1,
            bundle_hash: bundle(1)
        }),
        "v3 is pending until v2 lands"
    );
    c.append(v2);
    assert_eq!(
        status(&c, &h),
        Ok(KeyStatus::Current {
            version: 3,
            bundle_hash: bundle(3)
        })
    );
    c.append(v3);
    c.append(h.revoke(4));
    assert_eq!(status(&c, &h), Ok(KeyStatus::Revoked { version: 4 }));
}

#[test]
fn any_log_order_gives_the_same_result() {
    let h = Holder::new(1);
    let drafts = [
        h.publish(1, bundle(1)),
        h.publish(2, bundle(2)),
        h.publish(3, bundle(3)),
    ];
    for order in [
        [0, 1, 2],
        [2, 1, 0],
        [1, 2, 0],
        [2, 0, 1],
        [0, 2, 1],
        [1, 0, 2],
    ] {
        let mut c = Chain::default();
        for i in order {
            c.append(drafts[i].clone());
        }
        assert_eq!(
            status(&c, &h),
            Ok(KeyStatus::Current {
                version: 3,
                bundle_hash: bundle(3)
            }),
            "order {order:?}"
        );
    }
}

#[test]
fn equivocation_in_any_position_is_refused() {
    let h = Holder::new(1);
    let mut c = Chain::default();
    c.append(h.publish(2, bundle(2)));
    c.append(h.publish(1, bundle(1)));
    c.append(h.publish(2, bundle(7)));
    assert_eq!(status(&c, &h), Err(RegistryError::IdentityConflict));
    // Also above the contiguous prefix (both pending).
    let mut c = Chain::default();
    c.append(h.publish(1, bundle(1)));
    c.append(h.publish(5, bundle(5)));
    c.append(h.publish(5, bundle(6)));
    assert_eq!(status(&c, &h), Err(RegistryError::IdentityConflict));
}

#[test]
fn a_signed_tombstone_revokes_even_while_pending() {
    // v2 never landed (dropped or withheld); the holder's revocation at v3 still revokes.
    let h = Holder::new(1);
    let mut c = Chain::default();
    c.append(h.publish(1, bundle(1)));
    c.append(h.revoke(3));
    assert_eq!(status(&c, &h), Ok(KeyStatus::Revoked { version: 3 }));
    c.append(h.publish(2, bundle(2)));
    c.append(h.publish(4, bundle(4)));
    assert_eq!(status(&c, &h), Ok(KeyStatus::Revoked { version: 3 }));
}

#[test]
fn only_pending_versions_is_not_registered() {
    let h = Holder::new(1);
    let mut c = Chain::default();
    c.append(h.publish(2, bundle(2)));
    c.append(h.publish(u64::MAX, bundle(3)));
    c.append(h.publish(0, bundle(4)));
    assert_eq!(status(&c, &h), Err(RegistryError::NotRegistered));
}

// ---- Finding 2: observations are bounded per source, so a long-lived client lives ----

#[test]
fn long_lived_client_confirms_round_after_round() {
    let h = Holder::new(1);
    let mut chain = Chain::default();
    let mut c = Client::new(REGISTRY, CFG, &[h.key()]).unwrap();
    for round in 1..=40u64 {
        chain.append(h.publish(round, bundle(round as u8)));
        c.ingest(chain.entries.last().unwrap().clone()).unwrap();
        c.observe(SourceId(0), chain.checkpoint()).unwrap();
        c.observe(SourceId(1), chain.checkpoint()).unwrap();
        assert_eq!(
            c.lookup(h.frame()),
            Ok(KeyStatus::Current {
                version: round,
                bundle_hash: bundle(round as u8)
            }),
            "round {round}"
        );
    }
}

#[test]
fn an_older_ahead_observation_is_still_checked_when_reached() {
    // A source first reports a head ahead of the log, then a lower count. The earlier
    // claim is still checked when the log reaches it.
    let h = Holder::new(1);
    let mut chain = Chain::default();
    chain.append(h.publish(1, bundle(1)));
    chain.append(h.publish(2, bundle(2)));
    let mut c = Client::new(REGISTRY, CFG, &[h.key()]).unwrap();
    c.observe(
        SourceId(0),
        Checkpoint {
            count: 2,
            head: [3; 32],
        },
    )
    .unwrap();
    c.observe(
        SourceId(0),
        Checkpoint {
            count: 0,
            head: GENESIS_HEAD,
        },
    )
    .unwrap();
    c.ingest(chain.entries[0].clone()).unwrap();
    assert_eq!(
        c.ingest(chain.entries[1].clone()),
        Err(RegistryError::Conflict)
    );
}

// ---- Finding 3: one source cannot deny service for ever ----

#[test]
fn a_source_claiming_a_huge_count_is_replaceable() {
    let h = Holder::new(1);
    let mut chain = Chain::default();
    chain.append(h.publish(1, bundle(1)));
    let mut c = Client::new(REGISTRY, CFG, &[h.key()]).unwrap();
    c.ingest(chain.entries[0].clone()).unwrap();
    c.observe(SourceId(0), chain.checkpoint()).unwrap();
    c.observe(
        SourceId(1),
        Checkpoint {
            count: u64::MAX,
            head: [1; 32],
        },
    )
    .unwrap();
    assert_eq!(c.lookup(h.frame()), Err(RegistryError::Stale));
    // The same source's next report replaces its last one.
    c.observe(SourceId(1), chain.checkpoint()).unwrap();
    assert!(c.lookup(h.frame()).is_ok());
}

#[test]
fn forget_source_recovers_from_a_stale_claim() {
    let h = Holder::new(1);
    let mut chain = Chain::default();
    chain.append(h.publish(1, bundle(1)));
    let mut c = Client::new(REGISTRY, CFG, &[h.key()]).unwrap();
    c.ingest(chain.entries[0].clone()).unwrap();
    c.observe(SourceId(0), chain.checkpoint()).unwrap();
    c.observe(SourceId(1), chain.checkpoint()).unwrap();
    c.observe(
        SourceId(9),
        Checkpoint {
            count: u64::MAX,
            head: [1; 32],
        },
    )
    .unwrap();
    assert_eq!(c.lookup(h.frame()), Err(RegistryError::Stale));
    c.forget_source(SourceId(9));
    assert!(c.lookup(h.frame()).is_ok());
}

#[test]
fn forget_source_recovers_from_its_conflict_and_keeps_the_evidence() {
    let h = Holder::new(1);
    let mut chain = Chain::default();
    chain.append(h.publish(1, bundle(1)));
    let mut c = Client::new(REGISTRY, CFG, &[h.key()]).unwrap();
    c.ingest(chain.entries[0].clone()).unwrap();
    let lie = Checkpoint {
        count: 1,
        head: [9; 32],
    };
    assert_eq!(c.observe(SourceId(7), lie), Err(RegistryError::Conflict));
    assert_eq!(c.lookup(h.frame()), Err(RegistryError::Conflict));
    c.forget_source(SourceId(7));
    assert!(
        c.conflict().is_none(),
        "the active conflict involved only that source"
    );
    let history = c.conflict_history();
    assert_eq!(history.len(), 1, "evidence stays auditable");
    assert_eq!(history[0].count, 1);
    assert_eq!(history[0].head_b, [9; 32]);
    assert_eq!(history[0].source_b, Some(SourceId(7)));
    c.observe(SourceId(0), chain.checkpoint()).unwrap();
    c.observe(SourceId(1), chain.checkpoint()).unwrap();
    assert!(c.lookup(h.frame()).is_ok());
}

#[test]
fn forgetting_an_uninvolved_source_keeps_the_conflict() {
    let h = Holder::new(1);
    let mut chain = Chain::default();
    chain.append(h.publish(1, bundle(1)));
    let mut c = Client::new(REGISTRY, CFG, &[h.key()]).unwrap();
    c.ingest(chain.entries[0].clone()).unwrap();
    c.observe(SourceId(0), chain.checkpoint()).unwrap();
    let lie = Checkpoint {
        count: 1,
        head: [9; 32],
    };
    assert_eq!(c.observe(SourceId(7), lie), Err(RegistryError::Conflict));
    c.forget_source(SourceId(0));
    assert!(c.conflict().is_some());
    assert_eq!(c.lookup(h.frame()), Err(RegistryError::Conflict));
}

// ---- Finding 4: spam cannot fill memory through kept entries ----

#[test]
fn junk_for_a_watched_identity_is_not_kept() {
    let h = Holder::new(1);
    let id = h.identity();
    let mut chain = Chain::default();
    chain.append(junk(id, 1, bundle(9), 0xAA)); // right length, invalid
    let mut wrong = junk(id, 1, bundle(9), 0xBB);
    wrong.signature.truncate(SIGNATURE_LEN - 1);
    chain.append(wrong);
    let mut long = junk(id, 1, bundle(9), 0xCC);
    long.signature.push(0);
    chain.append(long);
    let v1 = h.publish(1, bundle(1));
    chain.append(v1.clone());
    chain.append(v1.clone()); // replay of a kept entry
    chain.append(v1);
    let mut c = Client::new(REGISTRY, CFG, &[h.key()]).unwrap();
    for e in &chain.entries {
        c.ingest(e.clone()).unwrap();
    }
    assert_eq!(
        c.kept_len(),
        1,
        "only the one valid, distinct entry is kept"
    );
}

#[test]
fn kept_entries_are_bounded() {
    let h = Holder::new(1);
    let mut chain = Chain::default();
    for v in 1..=3 {
        chain.append(h.publish(v, bundle(v as u8)));
    }
    let mut c = Client::new(REGISTRY, Config { max_kept: 2, ..CFG }, &[h.key()]).unwrap();
    c.ingest(chain.entries[0].clone()).unwrap();
    c.ingest(chain.entries[1].clone()).unwrap();
    assert_eq!(
        c.ingest(chain.entries[2].clone()),
        Err(RegistryError::CapacityExceeded)
    );
    assert_eq!(c.checkpoint().count, 2, "nothing appended on error");
}

// ---- Finding 5: the watch list is bounded ----

#[test]
fn watched_identities_are_bounded() {
    let keys: Vec<_> = (1..=3).map(|s| Holder::new(s).key()).collect();
    let cfg = Config {
        max_watched: 2,
        ..CFG
    };
    assert_eq!(
        Client::new(REGISTRY, cfg, &keys).err(),
        Some(RegistryError::CapacityExceeded)
    );
    assert!(Client::new(REGISTRY, cfg, &keys[..2]).is_ok());
}

#[test]
fn distinct_sources_are_bounded_but_reports_are_not() {
    let mut c = Client::new(
        REGISTRY,
        Config {
            max_sources: 2,
            ..CFG
        },
        &[],
    )
    .unwrap();
    let cp = c.checkpoint();
    for _ in 0..50 {
        c.observe(SourceId(0), cp).unwrap();
        c.observe(SourceId(1), cp).unwrap();
    }
    assert_eq!(
        c.observe(SourceId(2), cp),
        Err(RegistryError::CapacityExceeded)
    );
    c.forget_source(SourceId(0));
    c.observe(SourceId(2), cp).unwrap();
}
