//! The per-identity rule: forged entries are ignored, the key holder's sequence wins,
//! anything contradictory from the holder fails closed.

mod common;

use cairn_registry::{
    resolve, verify_entry, IdentityKey, KeyStatus, RegistryError, RegistryId, IDENTITY_PK_LEN,
    MAX_SIGNATURE_BYTES, SIGNATURE_LEN, TOMBSTONE,
};
use common::{bundle, junk, Chain, Holder, REGISTRY};

fn status(chain: &Chain, h: &Holder) -> Result<KeyStatus, RegistryError> {
    let key = IdentityKey::parse(h.frame()).unwrap();
    resolve(&REGISTRY, &key, &chain.entries)
}

/// Spec `docs/spec/cairn-wire-v0.3.md` (SHA-256
/// 24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894): line 142
/// "Total: 1986" for the identity public key frame; line 46 "Ed25519 public key,
/// signature | 32, 64 bytes"; line 47 "ML-DSA-65 public key, signature | 1952, 3309".
#[test]
fn sizes_match_spec() {
    assert_eq!(IDENTITY_PK_LEN, 1986);
    assert_eq!(SIGNATURE_LEN, 64 + 3309);
}

#[test]
fn max_signature_bound_holds_a_real_signature() {
    const { assert!(SIGNATURE_LEN <= MAX_SIGNATURE_BYTES) };
}

#[test]
fn identity_is_spec_identity_fp() {
    let h = Holder::new(1);
    let fp = cairn_primitives::hash::sha256(&[b"cairn/v1/fp/identity", h.frame()]);
    assert_eq!(h.identity(), fp);
}

#[test]
fn malformed_identity_frames_are_refused() {
    let h = Holder::new(1);
    let f = h.frame().to_vec();
    assert_eq!(
        IdentityKey::parse(&f[1..]).err(),
        Some(RegistryError::InvalidIdentityKey)
    );
    let mut long = f.clone();
    long.push(0);
    assert_eq!(
        IdentityKey::parse(&long).err(),
        Some(RegistryError::InvalidIdentityKey)
    );
    let mut v = f.clone();
    v[0] = 0x02;
    assert_eq!(
        IdentityKey::parse(&v).err(),
        Some(RegistryError::InvalidIdentityKey)
    );
    let mut s = f.clone();
    s[1] = 0x02;
    assert_eq!(
        IdentityKey::parse(&s).err(),
        Some(RegistryError::InvalidIdentityKey)
    );
    assert_eq!(
        IdentityKey::parse(&[]).err(),
        Some(RegistryError::InvalidIdentityKey)
    );
}

#[test]
fn holder_sequence_resolves_to_latest() {
    let h = Holder::new(1);
    let mut c = Chain::default();
    assert_eq!(status(&c, &h), Err(RegistryError::NotRegistered));
    c.append(h.publish(1, bundle(1)));
    assert_eq!(
        status(&c, &h),
        Ok(KeyStatus::Current {
            version: 1,
            bundle_hash: bundle(1)
        })
    );
    c.append(h.publish(2, bundle(2)));
    assert_eq!(
        status(&c, &h),
        Ok(KeyStatus::Current {
            version: 2,
            bundle_hash: bundle(2)
        })
    );
    c.append(h.revoke(3));
    assert_eq!(status(&c, &h), Ok(KeyStatus::Revoked { version: 3 }));
}

#[test]
fn forged_entries_never_block_or_replace_the_holder() {
    let h = Holder::new(1);
    let attacker = Holder::new(2);
    let id = h.identity();
    let mut c = Chain::default();
    // Squat versions 1 and 2 before the holder publishes, in every forged form.
    c.append(junk(id, 1, bundle(9), 0xAA));
    c.append(junk(id, 2, bundle(9), 0x00));
    // The attacker's own valid signature, claimed for the victim's identity.
    let mut wrong_key = attacker.publish(1, bundle(9));
    wrong_key.identity = id;
    wrong_key.signature = attacker.sign_for(&REGISTRY, &id, 1, &bundle(9));
    c.append(wrong_key);
    // Truncated, overlong and empty-ish signatures.
    let mut short = h.publish(1, bundle(1));
    short.signature.pop();
    c.append(short);
    let mut long = h.publish(1, bundle(1));
    long.signature.push(0);
    c.append(long);
    let mut one = h.publish(1, bundle(1));
    one.signature.truncate(1);
    c.append(one);
    // A valid holder signature for another deployment.
    let other = RegistryId {
        chain_id: [0u8; 32],
        address: [0x22; 20],
    };
    let mut replayed = h.publish(1, bundle(8));
    replayed.signature = h.sign_for(&other, &id, 1, &bundle(8));
    c.append(replayed);
    // A holder signature with a tampered field.
    let mut tampered = h.publish(1, bundle(1));
    tampered.bundle_hash = bundle(7);
    c.append(tampered);
    // Only the ML-DSA part valid, Ed25519 part zeroed (and the reverse).
    let mut half = h.publish(1, bundle(6));
    half.signature[..64].fill(0);
    c.append(half);
    let mut half2 = h.publish(1, bundle(6));
    half2.signature[64..].fill(0);
    c.append(half2);
    assert_eq!(status(&c, &h), Err(RegistryError::NotRegistered));
    // The holder still publishes version 1, then 2, after all of it.
    c.append(h.publish(1, bundle(1)));
    c.append(junk(id, 2, TOMBSTONE, 0x01));
    c.append(h.publish(2, bundle(2)));
    assert_eq!(
        status(&c, &h),
        Ok(KeyStatus::Current {
            version: 2,
            bundle_hash: bundle(2)
        })
    );
}

#[test]
fn every_forged_form_fails_verification() {
    let h = Holder::new(1);
    let key = IdentityKey::parse(h.frame()).unwrap();
    let mut c = Chain::default();
    c.append(h.publish(1, bundle(1)));
    let good = c.entries[0].clone();
    assert!(verify_entry(&REGISTRY, &key, &good));
    for i in [0usize, 63, 64, 100, SIGNATURE_LEN - 1] {
        let mut e = good.clone();
        e.signature[i] ^= 1;
        assert!(!verify_entry(&REGISTRY, &key, &e), "flip at {i}");
    }
    let mut e = good.clone();
    e.version = 2;
    assert!(!verify_entry(&REGISTRY, &key, &e));
    let mut e = good.clone();
    e.identity[0] ^= 1;
    assert!(!verify_entry(&REGISTRY, &key, &e));
    let other = RegistryId {
        address: [0x12; 20],
        ..REGISTRY
    };
    assert!(!verify_entry(&other, &key, &good));
    let other = RegistryId {
        chain_id: [1u8; 32],
        ..REGISTRY
    };
    assert!(!verify_entry(&other, &key, &good));
}

#[test]
fn replayed_holder_entries_are_ignored() {
    let h = Holder::new(1);
    let mut c = Chain::default();
    let v1 = h.publish(1, bundle(1));
    c.append(v1.clone());
    c.append(h.publish(2, bundle(2)));
    c.append(v1.clone());
    c.append(v1);
    assert_eq!(
        status(&c, &h),
        Ok(KeyStatus::Current {
            version: 2,
            bundle_hash: bundle(2)
        })
    );
}

#[test]
fn equivocation_fails_closed() {
    let h = Holder::new(1);
    let mut c = Chain::default();
    c.append(h.publish(1, bundle(1)));
    c.append(h.publish(1, bundle(2)));
    assert_eq!(status(&c, &h), Err(RegistryError::IdentityConflict));
}

// Adjusted after the S6 review (amended ruling 3): a gap is pending, not a conflict,
// so a third party landing a later version first cannot brick the identity.
#[test]
fn gap_is_pending() {
    let h = Holder::new(1);
    let mut c = Chain::default();
    c.append(h.publish(1, bundle(1)));
    c.append(h.publish(3, bundle(3)));
    assert_eq!(
        status(&c, &h),
        Ok(KeyStatus::Current {
            version: 1,
            bundle_hash: bundle(1)
        })
    );
    let mut c = Chain::default();
    c.append(h.publish(2, bundle(2)));
    assert_eq!(status(&c, &h), Err(RegistryError::NotRegistered));
}

// Adjusted after the S6 review: version 0 is ignored (the contract refuses it and the
// client refuses it at ingest), not a conflict.
#[test]
fn version_zero_from_holder_is_ignored() {
    let h = Holder::new(1);
    let mut c = Chain::default();
    c.append(h.publish(0, bundle(1)));
    assert_eq!(status(&c, &h), Err(RegistryError::NotRegistered));
    c.append(h.publish(1, bundle(2)));
    assert_eq!(
        status(&c, &h),
        Ok(KeyStatus::Current {
            version: 1,
            bundle_hash: bundle(2)
        })
    );
}

// Adjusted after the S6 review: u64::MAX is a pending version, and nothing overflows.
#[test]
fn version_max_is_pending_not_an_overflow() {
    let h = Holder::new(1);
    let mut c = Chain::default();
    c.append(h.publish(1, bundle(1)));
    c.append(h.publish(u64::MAX, bundle(2)));
    assert_eq!(
        status(&c, &h),
        Ok(KeyStatus::Current {
            version: 1,
            bundle_hash: bundle(1)
        })
    );
}

#[test]
fn tombstone_is_terminal() {
    let h = Holder::new(1);
    let mut c = Chain::default();
    c.append(h.publish(1, bundle(1)));
    c.append(h.revoke(2));
    c.append(h.publish(3, bundle(3)));
    assert_eq!(status(&c, &h), Ok(KeyStatus::Revoked { version: 2 }));
}

#[test]
fn revocation_after_key_theft_still_revokes() {
    // A thief with the identity keys publishes version 2; the holder then revokes at 3.
    let h = Holder::new(1);
    let mut c = Chain::default();
    c.append(h.publish(1, bundle(1)));
    c.append(h.publish(2, bundle(66)));
    c.append(h.revoke(3));
    assert_eq!(status(&c, &h), Ok(KeyStatus::Revoked { version: 3 }));
}

#[test]
fn other_identities_do_not_interfere() {
    let a = Holder::new(1);
    let b = Holder::new(2);
    let mut c = Chain::default();
    c.append(a.publish(1, bundle(1)));
    c.append(b.publish(1, bundle(2)));
    c.append(b.publish(1, bundle(3)));
    c.append(a.publish(2, bundle(4)));
    assert_eq!(
        status(&c, &a),
        Ok(KeyStatus::Current {
            version: 2,
            bundle_hash: bundle(4)
        })
    );
    assert_eq!(status(&c, &b), Err(RegistryError::IdentityConflict));
}
