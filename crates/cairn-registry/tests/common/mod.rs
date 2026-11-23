//! Test-only key holder and an in-memory model of the contract's log.
#![allow(dead_code)]

use cairn_registry::{
    entry_message, next_head, Checkpoint, IdentityKey, LogEntry, RegistryId, GENESIS_HEAD,
    IDENTITY_SUITE, IDENTITY_VERSION, TOMBSTONE,
};
use ed25519_dalek::{Signer as _, SigningKey};
use ml_dsa::{ExpandedSigningKey, MlDsa65};

pub const REGISTRY: RegistryId = RegistryId {
    chain_id: {
        let mut c = [0u8; 32];
        c[31] = 7;
        c
    },
    address: [0x11; 20],
};

/// A key holder with deterministic keys (Ed25519 secret `[seed; 32]`, ML-DSA-65
/// key-generation seed `[seed ^ 0x5a; 32]`). Signing keys exist only in tests.
pub struct Holder {
    ed: SigningKey,
    mldsa: ExpandedSigningKey<MlDsa65>,
    frame: Vec<u8>,
}

impl Holder {
    pub fn new(seed: u8) -> Holder {
        let ed = SigningKey::from_bytes(&[seed; 32]);
        let xi = [seed ^ 0x5a; 32];
        let mldsa = ExpandedSigningKey::<MlDsa65>::from_seed(&xi.into());
        let mut frame = vec![IDENTITY_VERSION, IDENTITY_SUITE];
        frame.extend_from_slice(&ed.verifying_key().to_bytes());
        frame.extend_from_slice(mldsa.verifying_key().encode().as_slice());
        Holder { ed, mldsa, frame }
    }

    pub fn frame(&self) -> &[u8] {
        &self.frame
    }

    pub fn key(&self) -> IdentityKey {
        IdentityKey::parse(&self.frame).expect("frame")
    }

    pub fn identity(&self) -> [u8; 32] {
        IdentityKey::parse(&self.frame).expect("frame").identity()
    }

    /// `sig_ed25519 || sig_mldsa65` over the entry message for `registry`.
    pub fn sign_for(
        &self,
        registry: &RegistryId,
        identity: &[u8; 32],
        version: u64,
        bundle_hash: &[u8; 32],
    ) -> Vec<u8> {
        let m = entry_message(registry, identity, version, bundle_hash);
        let mut sig = self.ed.sign(&m).to_bytes().to_vec();
        let ml = self
            .mldsa
            .sign_deterministic(&m, &[])
            .expect("ML-DSA-65 deterministic signing")
            .encode();
        sig.extend_from_slice(ml.as_slice());
        sig
    }

    pub fn sign(&self, version: u64, bundle_hash: &[u8; 32]) -> Vec<u8> {
        self.sign_for(&REGISTRY, &self.identity(), version, bundle_hash)
    }

    pub fn publish(&self, version: u64, bundle_hash: [u8; 32]) -> Draft {
        Draft {
            identity: self.identity(),
            version,
            bundle_hash,
            signature: self.sign(version, &bundle_hash),
        }
    }

    pub fn revoke(&self, version: u64) -> Draft {
        self.publish(version, TOMBSTONE)
    }
}

/// An entry before it has a log position.
#[derive(Clone, Debug)]
pub struct Draft {
    pub identity: [u8; 32],
    pub version: u64,
    pub bundle_hash: [u8; 32],
    pub signature: Vec<u8>,
}

/// The contract's state transition, as a list: append-only, no signature check.
#[derive(Clone, Default)]
pub struct Chain {
    pub entries: Vec<LogEntry>,
}

impl Chain {
    pub fn append(&mut self, d: Draft) {
        let index = self.entries.len() as u64;
        self.entries.push(LogEntry {
            index,
            identity: d.identity,
            version: d.version,
            bundle_hash: d.bundle_hash,
            signature: d.signature,
        });
    }

    pub fn checkpoint(&self) -> Checkpoint {
        let mut head = GENESIS_HEAD;
        for e in &self.entries {
            head = next_head(&head, e);
        }
        Checkpoint {
            count: self.entries.len() as u64,
            head,
        }
    }
}

/// A junk entry for `identity`: right length, wrong bytes.
pub fn junk(identity: [u8; 32], version: u64, bundle_hash: [u8; 32], fill: u8) -> Draft {
    Draft {
        identity,
        version,
        bundle_hash,
        signature: vec![fill; cairn_registry::SIGNATURE_LEN],
    }
}

pub fn bundle(tag: u8) -> [u8; 32] {
    cairn_registry::bundle_hash(&[tag; 100])
}
