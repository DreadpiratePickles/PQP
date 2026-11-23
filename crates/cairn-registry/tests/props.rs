//! Property tests: arbitrary junk never panics the client, never changes what the key
//! holder's entries resolve to, and arbitrary checkpoints never confirm a forged view.

mod common;

use cairn_registry::{
    resolve, Checkpoint, Client, Config, IdentityKey, KeyStatus, LogEntry, RegistryError, SourceId,
};
use common::{bundle, Chain, Holder, REGISTRY};
use proptest::prelude::*;
use std::sync::OnceLock;

fn holder() -> &'static Holder {
    static H: OnceLock<Holder> = OnceLock::new();
    H.get_or_init(|| Holder::new(3))
}

fn junk_entry() -> impl Strategy<Value = (bool, u64, [u8; 32], Vec<u8>)> {
    (
        any::<bool>(),
        prop_oneof![Just(0u64), 1u64..5, Just(u64::MAX)],
        any::<[u8; 32]>(),
        prop::collection::vec(any::<u8>(), 0..5000),
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, .. ProptestConfig::default() })]

    #[test]
    fn junk_never_changes_the_holders_result(
        junk in prop::collection::vec(junk_entry(), 0..12),
        split in 0usize..12,
    ) {
        let h = holder();
        let id = h.identity();
        let key = IdentityKey::parse(h.frame()).unwrap();
        let genuine = [h.publish(1, bundle(1)), h.publish(2, bundle(2))];
        let mut chain = Chain::default();
        for (i, (own, version, hash, sig)) in junk.iter().enumerate() {
            if i == split { chain.append(genuine[0].clone()); }
            chain.append(common::Draft {
                identity: if *own { id } else { *hash },
                version: *version,
                bundle_hash: *hash,
                signature: sig.clone(),
            });
        }
        if split >= junk.len() { chain.append(genuine[0].clone()); }
        chain.append(genuine[1].clone());
        prop_assert_eq!(
            resolve(&REGISTRY, &key, &chain.entries),
            Ok(KeyStatus::Current { version: 2, bundle_hash: bundle(2) })
        );
        // The client never panics on the same log; malformed entries are refused.
        let cfg = Config { min_sources: 2, max_entries: 64, max_sources: 8, max_watched: 1, max_kept: 64 };
        let mut c = Client::new(REGISTRY, cfg, &[h.key()]).unwrap();
        let mut index = 0u64;
        for e in &chain.entries {
            match c.ingest(LogEntry { index, ..e.clone() }) {
                Ok(()) => index += 1,
                Err(err) => prop_assert_eq!(err, RegistryError::MalformedEntry),
            }
        }
    }

    #[test]
    fn arbitrary_checkpoints_never_confirm_a_different_head(
        count in 0u64..4,
        head in any::<[u8; 32]>(),
        source in any::<u32>(),
    ) {
        let h = holder();
        let mut chain = Chain::default();
        chain.append(h.publish(1, bundle(1)));
        chain.append(h.publish(2, bundle(2)));
        let cfg = Config { min_sources: 2, max_entries: 64, max_sources: 8, max_watched: 1, max_kept: 64 };
        let mut c = Client::new(REGISTRY, cfg, &[h.key()]).unwrap();
        for e in &chain.entries { c.ingest(e.clone()).unwrap(); }
        let real = chain.checkpoint();
        c.observe(SourceId(source), real).unwrap();
        let cp = Checkpoint { count, head };
        let r = c.observe(SourceId(source.wrapping_add(1)), cp);
        match c.lookup(h.frame()) {
            Ok(_) => prop_assert_eq!(cp, real),
            Err(_) => prop_assert!(cp != real || r.is_err()),
        }
    }
}
