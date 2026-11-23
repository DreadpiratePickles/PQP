//! Split-view simulation (plan Phase C2 end state): a malicious registry operator (an
//! RPC provider or sequencer) shows two clients two different logs. Honest clients
//! gossip checkpoints, detect the conflict and refuse to answer.
//!
//! The scenario: Victim published bundle 1, then rotated to bundle 2 after a compromise.
//! The operator wants Bob to keep using bundle 1, so it serves Bob a view in which the
//! rotation is replaced by a junk entry (same count) or is missing (shorter log).

mod common;

use cairn_registry::{Checkpoint, Client, Config, IdentityKey, KeyStatus, RegistryError, SourceId};
use common::{bundle, junk, Chain, Holder, REGISTRY};

const CFG: Config = Config {
    min_sources: 2,
    max_entries: 64,
    max_sources: 16,
    max_watched: 4,
    max_kept: 64,
};
const OPERATOR: SourceId = SourceId(0);
const PEER: SourceId = SourceId(1);
const RELAY: SourceId = SourceId(2);

fn client_on(view: &Chain, watched: IdentityKey) -> Client {
    let mut c = Client::new(REGISTRY, CFG, &[watched]).unwrap();
    for e in &view.entries {
        c.ingest(e.clone()).unwrap();
    }
    c
}

struct World {
    victim: Holder,
    honest: Chain,
    forked: Chain,
    prefix: Chain,
}

fn world() -> World {
    let victim = Holder::new(42);
    let other = Holder::new(7);
    let mut honest = Chain::default();
    honest.append(victim.publish(1, bundle(1)));
    honest.append(other.publish(1, bundle(50)));
    let prefix = honest.clone();
    let mut forked = honest.clone();
    honest.append(victim.publish(2, bundle(2)));
    // Same count, different content: the rotation swapped for an entry that does not
    // verify, so Bob's own resolution would say "version 1, bundle 1".
    forked.append(junk(victim.identity(), 2, bundle(99), 0x5c));
    World {
        victim,
        honest,
        forked,
        prefix,
    }
}

#[test]
fn without_gossip_the_forked_view_would_mislead() {
    // Shows what the gossip is for: resolution alone on Bob's view gives the stale key.
    let w = world();
    let key = cairn_registry::IdentityKey::parse(w.victim.frame()).unwrap();
    assert_eq!(
        cairn_registry::resolve(&REGISTRY, &key, &w.forked.entries),
        Ok(KeyStatus::Current {
            version: 1,
            bundle_hash: bundle(1)
        })
    );
    assert_eq!(w.honest.checkpoint().count, w.forked.checkpoint().count);
    assert_ne!(w.honest.checkpoint().head, w.forked.checkpoint().head);
}

#[test]
fn honest_views_confirm_and_answer() {
    let w = world();
    let id = w.victim.key();
    let mut alice = client_on(&w.honest, id.clone());
    let mut bob = client_on(&w.honest, id.clone());
    alice.observe(OPERATOR, w.honest.checkpoint()).unwrap();
    bob.observe(OPERATOR, w.honest.checkpoint()).unwrap();
    alice.observe(PEER, bob.checkpoint()).unwrap();
    bob.observe(PEER, alice.checkpoint()).unwrap();
    let want = Ok(KeyStatus::Current {
        version: 2,
        bundle_hash: bundle(2),
    });
    assert_eq!(alice.lookup(w.victim.frame()), want);
    assert_eq!(bob.lookup(w.victim.frame()), want);
}

#[test]
fn same_count_split_view_is_detected_by_both_sides() {
    let w = world();
    let id = w.victim.key();
    let mut alice = client_on(&w.honest, id.clone());
    let mut bob = client_on(&w.forked, id.clone());
    // Each sees the operator's view as self-consistent.
    alice.observe(OPERATOR, w.honest.checkpoint()).unwrap();
    bob.observe(OPERATOR, w.forked.checkpoint()).unwrap();
    // Gossip: they exchange checkpoints (by mesh, relay, anything).
    let (a_cp, b_cp) = (alice.checkpoint(), bob.checkpoint());
    assert_eq!(bob.observe(PEER, a_cp), Err(RegistryError::Conflict));
    assert_eq!(alice.observe(PEER, b_cp), Err(RegistryError::Conflict));
    // Both refuse; neither hands out a key, the stale one included.
    assert_eq!(bob.lookup(w.victim.frame()), Err(RegistryError::Conflict));
    assert_eq!(alice.lookup(w.victim.frame()), Err(RegistryError::Conflict));
    let ev = bob.conflict().unwrap();
    assert_eq!(ev.count, 3);
    assert_eq!(ev.head_a, w.forked.checkpoint().head);
    assert_eq!(ev.head_b, w.honest.checkpoint().head);
}

#[test]
fn split_view_is_detected_through_an_independent_relay() {
    let w = world();
    let mut bob = client_on(&w.forked, w.victim.key());
    bob.observe(OPERATOR, w.forked.checkpoint()).unwrap();
    assert_eq!(
        bob.observe(RELAY, w.honest.checkpoint()),
        Err(RegistryError::Conflict)
    );
    assert_eq!(bob.lookup(w.victim.frame()), Err(RegistryError::Conflict));
}

#[test]
fn operator_alone_never_confirms() {
    // Bob hears only the operator. One source never confirms (min_sources is at least
    // 2); that distinct source ids are independent is the caller's duty.
    let w = world();
    let mut bob = client_on(&w.forked, w.victim.key());
    bob.observe(OPERATOR, w.forked.checkpoint()).unwrap();
    assert_eq!(
        bob.lookup(w.victim.frame()),
        Err(RegistryError::NotConfirmed)
    );
}

#[test]
fn withheld_suffix_makes_the_victim_client_stale() {
    // The operator serves Bob a log without the rotation (shorter, consistent prefix).
    let w = world();
    let id = w.victim.key();
    let mut alice = client_on(&w.honest, id.clone());
    let mut bob = client_on(&w.prefix, id.clone());
    bob.observe(OPERATOR, w.prefix.checkpoint()).unwrap();
    alice.observe(OPERATOR, w.honest.checkpoint()).unwrap();
    // Bob learns Alice is ahead: he refuses until he has synced the missing entries.
    bob.observe(PEER, alice.checkpoint()).unwrap();
    assert_eq!(bob.lookup(w.victim.frame()), Err(RegistryError::Stale));
    // Alice sees Bob's prefix as consistent history, not a conflict.
    alice.observe(PEER, bob.checkpoint()).unwrap();
    assert_eq!(
        alice.lookup(w.victim.frame()),
        Err(RegistryError::NotConfirmed)
    );
    alice.observe(RELAY, w.honest.checkpoint()).unwrap();
    assert_eq!(
        alice.lookup(w.victim.frame()),
        Ok(KeyStatus::Current {
            version: 2,
            bundle_hash: bundle(2)
        })
    );
    // If the operator then fills Bob's gap with junk, his log contradicts Alice's.
    let junk_entry = w.forked.entries[2].clone();
    assert_eq!(bob.ingest(junk_entry), Err(RegistryError::Conflict));
    assert_eq!(bob.lookup(w.victim.frame()), Err(RegistryError::Conflict));
}

#[test]
fn a_lying_peer_cannot_be_told_apart_so_the_client_refuses() {
    // Fail closed: a conflict is a refusal even when the local view is the honest one.
    let w = world();
    let mut alice = client_on(&w.honest, w.victim.key());
    alice.observe(OPERATOR, w.honest.checkpoint()).unwrap();
    alice.observe(RELAY, w.honest.checkpoint()).unwrap();
    assert!(alice.lookup(w.victim.frame()).is_ok());
    let lie = Checkpoint {
        count: 3,
        head: [0xEE; 32],
    };
    assert_eq!(alice.observe(PEER, lie), Err(RegistryError::Conflict));
    assert_eq!(alice.lookup(w.victim.frame()), Err(RegistryError::Conflict));
}
