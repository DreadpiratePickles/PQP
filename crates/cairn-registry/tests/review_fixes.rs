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

// Adjusted in review round 2: a source's lower report no longer clears its Stale
// (high-water mark), so recovery from a huge claimed count is through forget_source.
#[test]
fn a_source_claiming_a_huge_count_is_recovered_by_forgetting_it() {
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
    // A lower report from the same source does not lower its high-water mark.
    c.observe(SourceId(1), chain.checkpoint()).unwrap();
    assert_eq!(c.lookup(h.frame()), Err(RegistryError::Stale));
    // Forgetting the source and hearing it again from scratch recovers.
    c.forget_source(SourceId(1));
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

// Adjusted in review round 2: max_kept is per identity; overflow refuses that identity
// alone and the log keeps advancing (the bound on memory is unchanged).
#[test]
fn kept_entries_are_bounded() {
    let h = Holder::new(1);
    let mut chain = Chain::default();
    for v in 1..=5 {
        chain.append(h.publish(v, bundle(v as u8)));
    }
    let mut c = Client::new(REGISTRY, Config { max_kept: 2, ..CFG }, &[h.key()]).unwrap();
    c.ingest(chain.entries[0].clone()).unwrap();
    c.ingest(chain.entries[1].clone()).unwrap();
    assert_eq!(c.kept_len(), 2);
    c.ingest(chain.entries[2].clone()).unwrap();
    assert_eq!(c.checkpoint().count, 3, "the log advances");
    assert_eq!(
        c.kept_len(),
        0,
        "the overflowed identity's entries are dropped"
    );
    // Valid entries after the overflow are not kept again: the refusal is for good.
    c.ingest(chain.entries[3].clone()).unwrap();
    c.ingest(chain.entries[4].clone()).unwrap();
    assert_eq!(
        c.kept_len(),
        0,
        "nothing is kept for an overflowed identity"
    );
    c.observe(SourceId(0), chain.checkpoint()).unwrap();
    c.observe(SourceId(1), chain.checkpoint()).unwrap();
    assert_eq!(c.lookup(h.frame()), Err(RegistryError::CapacityExceeded));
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

// ---- Round 2, finding 1: a source cannot clear its own Stale by reporting lower ----

#[test]
fn a_lower_report_never_clears_a_sources_stale() {
    // The operator shows Bob count 1, hiding a rotation; the relay reports count 2; a
    // lagging backend of the same relay then reports count 1.
    let victim = Holder::new(1);
    let mut honest = Chain::default();
    honest.append(victim.publish(1, bundle(1)));
    let shown = honest.clone();
    honest.append(victim.publish(2, bundle(2)));
    let mut bob = Client::new(REGISTRY, CFG, &[victim.key()]).unwrap();
    bob.ingest(shown.entries[0].clone()).unwrap();
    bob.observe(SourceId(0), shown.checkpoint()).unwrap();
    bob.observe(SourceId(1), honest.checkpoint()).unwrap();
    assert_eq!(bob.lookup(victim.frame()), Err(RegistryError::Stale));
    bob.observe(SourceId(1), shown.checkpoint()).unwrap();
    assert_eq!(
        bob.lookup(victim.frame()),
        Err(RegistryError::Stale),
        "the pre-rotation key must not be served"
    );
    // Syncing the hidden entry clears it.
    bob.ingest(honest.entries[1].clone()).unwrap();
    bob.observe(SourceId(0), honest.checkpoint()).unwrap();
    bob.observe(SourceId(1), honest.checkpoint()).unwrap();
    assert_eq!(
        bob.lookup(victim.frame()),
        Ok(KeyStatus::Current {
            version: 2,
            bundle_hash: bundle(2)
        })
    );
}

// ---- Round 2, finding 2: one watched identity cannot halt the log ----

#[test]
fn one_identity_overflowing_kept_entries_halts_nothing_else() {
    let mallory = Holder::new(5);
    let alice = Holder::new(6);
    let mut chain = Chain::default();
    for v in 1..=5 {
        chain.append(mallory.publish(v, bundle(v as u8)));
    }
    chain.append(alice.publish(1, bundle(40)));
    let cfg = Config { max_kept: 4, ..CFG };
    let mut c = Client::new(REGISTRY, cfg, &[mallory.key(), alice.key()]).unwrap();
    for e in &chain.entries {
        c.ingest(e.clone()).unwrap();
    }
    assert_eq!(
        c.checkpoint(),
        chain.checkpoint(),
        "the heads keep advancing"
    );
    c.observe(SourceId(0), chain.checkpoint()).unwrap();
    c.observe(SourceId(1), chain.checkpoint()).unwrap();
    assert_eq!(
        c.lookup(alice.frame()),
        Ok(KeyStatus::Current {
            version: 1,
            bundle_hash: bundle(40)
        })
    );
    assert_eq!(
        c.lookup(mallory.frame()),
        Err(RegistryError::CapacityExceeded)
    );
    assert!(
        c.kept_len() <= 2 * 4,
        "memory bounded by max_watched x max_kept"
    );
}
