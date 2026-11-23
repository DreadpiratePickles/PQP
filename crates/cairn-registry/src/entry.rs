//! Entries, the rolling log head, entry signatures and the per-identity resolution rule.

use crate::RegistryError;
use alloc::vec::Vec;
use cairn_primitives::hash::{sha256, sha3_256};
use cairn_primitives::sig::{
    ed25519_verify, mldsa65_verify, ED25519_PK_LEN, ED25519_SIG_LEN, MLDSA65_PK_LEN,
    MLDSA65_SIG_LEN,
};

/// SHA-256 domain of the identity fingerprint, copied from the frozen specification
/// `docs/spec/cairn-wire-v0.3.md` line 73 (§3) and used as line 144 (§5) defines it.
/// File SHA-256 `24c5da1cfc63bf0143a427385de54cbe8d01ad7e75f95f7a19009cc9de11a894`.
pub const LABEL_FP_IDENTITY: &[u8] = b"cairn/v1/fp/identity";
/// Identity public key frame `version` byte, spec line 137.
pub const IDENTITY_VERSION: u8 = 0x01;
/// Identity public key frame `suite` byte, spec line 138.
pub const IDENTITY_SUITE: u8 = 0x01;
/// Length of the identity public key frame: version, suite, Ed25519 key, ML-DSA-65 key
/// (spec lines 137 to 140). The key lengths come from the libraries' types; the test
/// `sizes_match_spec` asserts the total against spec line 142.
pub const IDENTITY_PK_LEN: usize = 2 + ED25519_PK_LEN + MLDSA65_PK_LEN;
/// Length of an entry signature: `sig_ed25519 || sig_mldsa65`, both over the same
/// message. Lengths from the libraries' types; asserted against spec lines 46 and 47.
pub const SIGNATURE_LEN: usize = ED25519_SIG_LEN + MLDSA65_SIG_LEN;

/// Signature domain of a registry entry. Registry-local, not a v0.3 §3 label (see the
/// crate README): it starts `cairn/registry/`, so no v0.3 label is a prefix of it or
/// the reverse.
pub const LABEL_ENTRY: &[u8] = b"cairn/registry/v1/entry";
/// SHA-256 domain of the rolling log head (the contract uses the same bytes).
pub const LABEL_HEAD: &[u8] = b"cairn/registry/v1/head";
/// SHA3-256 domain of a key bundle hash.
pub const LABEL_BUNDLE: &[u8] = b"cairn/registry/v1/bundle";

/// The head of the empty log (the contract's initial storage value).
pub const GENESIS_HEAD: [u8; 32] = [0u8; 32];
/// The bundle hash of a tombstone (revocation). A tombstone is terminal.
pub const TOMBSTONE: [u8; 32] = [0u8; 32];
/// Largest signature field the contract accepts. A policy bound against oversized
/// junk, not a cryptographic size; it is above [`SIGNATURE_LEN`] (test
/// `max_signature_bound_holds_a_real_signature`). Must equal the contract's
/// `MAX_SIGNATURE_BYTES`.
pub const MAX_SIGNATURE_BYTES: usize = 4096;

/// Which deployment an entry is signed for: the EVM chain id (32 bytes, big-endian)
/// and the contract address. Binding both stops an entry being replayed into another
/// deployment, where omitting a later entry would roll an identity back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegistryId {
    /// EIP-155 chain id as a 32-byte big-endian integer.
    pub chain_id: [u8; 32],
    /// Contract address.
    pub address: [u8; 20],
}

/// One `EntryAppended` event as a source served it. Untrusted until verified.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogEntry {
    /// Position in the log, from 0.
    pub index: u64,
    /// Claimed identity (`identity_fp`).
    pub identity: [u8; 32],
    /// Claimed version, from 1.
    pub version: u64,
    /// Key bundle hash, or [`TOMBSTONE`].
    pub bundle_hash: [u8; 32],
    /// Claimed `sig_ed25519 || sig_mldsa65`; the contract does not check it.
    pub signature: Vec<u8>,
}

/// The contract's `checkpoint()`: number of entries and the rolling head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    /// Number of entries in the log.
    pub count: u64,
    /// Head after `count` entries.
    pub head: [u8; 32],
}

/// `head' = SHA-256(LABEL_HEAD || head || identity || version_be64 || bundle_hash ||
/// signature)`. The signature is the only variable-length field and comes last, so the
/// encoding is unambiguous. Equal to the contract's `abi.encodePacked` input.
#[must_use]
pub fn next_head(head: &[u8; 32], entry: &LogEntry) -> [u8; 32] {
    sha256(&[
        LABEL_HEAD,
        head,
        &entry.identity,
        &entry.version.to_be_bytes(),
        &entry.bundle_hash,
        &entry.signature,
    ])
}

/// The message both identity keys sign: `LABEL_ENTRY || chain_id || address ||
/// identity || version_be64 || bundle_hash`. Fixed length.
#[must_use]
pub fn entry_message(
    registry: &RegistryId,
    identity: &[u8; 32],
    version: u64,
    bundle_hash: &[u8; 32],
) -> Vec<u8> {
    let mut m = Vec::with_capacity(LABEL_ENTRY.len() + 32 + 20 + 32 + 8 + 32);
    m.extend_from_slice(LABEL_ENTRY);
    m.extend_from_slice(&registry.chain_id);
    m.extend_from_slice(&registry.address);
    m.extend_from_slice(identity);
    m.extend_from_slice(&version.to_be_bytes());
    m.extend_from_slice(bundle_hash);
    m
}

/// `SHA3-256(LABEL_BUNDLE || bundle)`: the hash a key bundle is published under.
#[must_use]
pub fn bundle_hash(bundle: &[u8]) -> [u8; 32] {
    sha3_256(&[LABEL_BUNDLE, bundle])
}

/// A parsed identity public key (spec §5 frame) and its fingerprint.
#[derive(Clone)]
pub struct IdentityKey {
    ed25519: [u8; ED25519_PK_LEN],
    mldsa65: [u8; MLDSA65_PK_LEN],
    identity: [u8; 32],
}

impl IdentityKey {
    /// Parses the identity public key frame and computes `identity_fp =
    /// SHA-256("cairn/v1/fp/identity" || frame)` (spec line 144).
    ///
    /// # Errors
    /// [`RegistryError::InvalidIdentityKey`] for a wrong length, version or suite.
    pub fn parse(frame: &[u8]) -> Result<IdentityKey, RegistryError> {
        if frame.len() != IDENTITY_PK_LEN {
            return Err(RegistryError::InvalidIdentityKey);
        }
        let (head, rest) = frame.split_at(2);
        if head != [IDENTITY_VERSION, IDENTITY_SUITE] {
            return Err(RegistryError::InvalidIdentityKey);
        }
        let (ed, ml) = rest.split_at(ED25519_PK_LEN);
        let ed25519 =
            <[u8; ED25519_PK_LEN]>::try_from(ed).map_err(|_| RegistryError::InvalidIdentityKey)?;
        let mldsa65 =
            <[u8; MLDSA65_PK_LEN]>::try_from(ml).map_err(|_| RegistryError::InvalidIdentityKey)?;
        Ok(IdentityKey {
            ed25519,
            mldsa65,
            identity: sha256(&[LABEL_FP_IDENTITY, frame]),
        })
    }

    /// The identity (`identity_fp`) this key defines.
    #[must_use]
    pub fn identity(&self) -> [u8; 32] {
        self.identity
    }
}

/// True only if `entry` names this key's identity and both signatures verify over
/// [`entry_message`] for `registry`. Anything else (junk, a wrong length, a signature
/// for another deployment, identity or version) is false.
#[must_use]
pub fn verify_entry(registry: &RegistryId, key: &IdentityKey, entry: &LogEntry) -> bool {
    if entry.identity != key.identity || entry.signature.len() != SIGNATURE_LEN {
        return false;
    }
    let (ed, ml) = entry.signature.split_at(ED25519_SIG_LEN);
    let (Ok(ed), Ok(ml)) = (
        <&[u8; ED25519_SIG_LEN]>::try_from(ed),
        <&[u8; MLDSA65_SIG_LEN]>::try_from(ml),
    ) else {
        return false;
    };
    let msg = entry_message(registry, &entry.identity, entry.version, &entry.bundle_hash);
    // Both must verify (the hybrid rule of spec §5 for identity signatures).
    ed25519_verify(&key.ed25519, &msg, ed).is_ok() && mldsa65_verify(&key.mldsa65, &msg, ml).is_ok()
}

/// What the registry says about an identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStatus {
    /// The latest valid entry publishes this bundle hash.
    Current {
        /// Version of that entry.
        version: u64,
        /// Its key bundle hash.
        bundle_hash: [u8; 32],
    },
    /// The identity was revoked (a valid tombstone). Terminal.
    Revoked {
        /// Version of the tombstone.
        version: u64,
    },
}

/// Computes the latest valid entry of `key`'s identity from `entries`, by version and
/// independent of log order (a sequencer reorder, or a third party copying a later entry's
/// calldata so that it lands first, changes nothing).
///
/// Rules (decision of 2026-11-23, amended after the S6 review,
/// `stages/00_design/output/decisions.md`):
/// - an entry that does not verify ([`verify_entry`]) is ignored, so forged or junk
///   entries can neither block nor replace the key holder's entries; version 0 is
///   ignored too (the contract refuses it);
/// - two valid entries with one version and different bundle hashes are
///   [`RegistryError::IdentityConflict`] (fail closed; only someone with the identity's
///   signing keys can make them); identical replays are one entry;
/// - otherwise a valid tombstone at any version is [`KeyStatus::Revoked`], terminal,
///   even while lower versions are missing (a signed revocation is never pending);
/// - otherwise the result is the top of the contiguous valid prefix `1..=k`; versions
///   above `k` are pending until the versions below them land.
///
/// # Errors
/// [`RegistryError::IdentityConflict`] as above; [`RegistryError::NotRegistered`] when
/// version 1 has no valid entry.
pub fn resolve<'a, I>(
    registry: &RegistryId,
    key: &IdentityKey,
    entries: I,
) -> Result<KeyStatus, RegistryError>
where
    I: IntoIterator<Item = &'a LogEntry>,
{
    // Distinct valid (version, bundle hash) pairs, kept sorted by version.
    let mut seen: Vec<(u64, [u8; 32])> = Vec::new();
    for entry in entries {
        if entry.version == 0 || !verify_entry(registry, key, entry) {
            continue;
        }
        match seen.binary_search_by_key(&entry.version, |(v, _)| *v) {
            Ok(i) => {
                if seen.get(i).map(|(_, h)| h) != Some(&entry.bundle_hash) {
                    return Err(RegistryError::IdentityConflict);
                }
            }
            Err(i) => seen.insert(i, (entry.version, entry.bundle_hash)),
        }
    }
    if let Some((version, _)) = seen.iter().find(|(_, h)| *h == TOMBSTONE) {
        return Ok(KeyStatus::Revoked { version: *version });
    }
    let mut top: Option<(u64, [u8; 32])> = None;
    for (expected, (version, hash)) in (1u64..).zip(seen.iter()) {
        if *version != expected {
            break;
        }
        top = Some((*version, *hash));
    }
    match top {
        Some((version, bundle_hash)) => Ok(KeyStatus::Current {
            version,
            bundle_hash,
        }),
        None => Err(RegistryError::NotRegistered),
    }
}
