//! ML-KEM Braid authenticator and one lossless epoch (specification §10).
//!
//! M2's `braid.rs`, moved here by `git mv` in F0 Stage A (plan 2026-11-21,
//! 1.6.3); the arithmetic is unchanged. Added by the F0 oracle author:
//! `Authenticator::updated` (a clone followed by the kept `update`, so that
//! `f0-pin-authenticator` passes at Stage B) and the two `pub(crate)` key
//! accessors the version-2 cold codec needs. `lossless_epoch` stays because
//! `tests/braid.rs` on `main` still calls it (its retirement in task C0 is
//! parked for the owner).
//!
//! `KDF_AUTH`, `KDF_OK`, `MacHdr` and `MacCt` are the functions in Signal's
//! ML-KEM Braid specification, section 2.4, fetched 2026-11-20 from
//! <https://signal.org/docs/specifications/mlkembraid/>. The info strings are
//! copied from that text. Epochs are 8-byte big endian, as §2 recommends and
//! as Cairn §10.1 requires. Signal's source code is not used.

use alloc::vec::Vec;
use cairn_primitives::mlkem768_inc::{
    self, DecapsKey, CT1_LEN, CT2_LEN, ENCAPS_SEED_LEN, KEYGEN_SEED_LEN,
};
use cairn_primitives::{
    hkdf_expand_sha256, hkdf_extract_sha256, hmac_sha256, hmac_sha256_verify, Entropy, SecretBytes,
};
use zeroize::Zeroize;

use crate::error::{CoreError, FailureId};
use crate::labels::LABEL_BRAID_INFO;

const INFO_UPDATE: &[u8] = b":Authenticator Update";
const INFO_SCKA: &[u8] = b":SCKA Key";
const INFO_HDR: &[u8] = b":ekheader";
const INFO_CT: &[u8] = b":ciphertext";

pub struct Authenticator {
    root: SecretBytes<32>,
    mac: SecretBytes<32>,
}

impl Authenticator {
    /// `Init` then `Update` with `B_init` at `epoch` (Cairn starts at 1).
    pub fn init(epoch: u64, b_init: &SecretBytes<32>) -> Result<Self, CoreError> {
        let mut auth = Self {
            root: SecretBytes::new([0u8; 32]),
            mac: SecretBytes::new([0u8; 32]),
        };
        auth.update(epoch, b_init)?;
        Ok(auth)
    }

    pub fn update(&mut self, epoch: u64, key: &SecretBytes<32>) -> Result<(), CoreError> {
        let (root, mac) = kdf_auth(&self.root, key, epoch)?;
        self.root = root;
        self.mac = mac;
        Ok(())
    }

    /// `update` into a temporary: `self` is unchanged (deviation 5 of §10).
    pub fn updated(&self, epoch: u64, key: &SecretBytes<32>) -> Result<Authenticator, CoreError> {
        let mut next = self.clone_keys()?;
        next.update(epoch, key)?;
        Ok(next)
    }

    /// The root key and the MAC key, for the cold record (F0 codec).
    #[allow(dead_code)] // skeleton: the F0 Stage D codec is the caller
    pub(crate) fn keys(&self) -> (&SecretBytes<32>, &SecretBytes<32>) {
        (&self.root, &self.mac)
    }

    /// An authenticator rebuilt from the cold record (F0 codec).
    #[allow(dead_code)] // skeleton: the F0 Stage D codec is the caller
    pub(crate) fn from_keys(root: SecretBytes<32>, mac: SecretBytes<32>) -> Self {
        Self { root, mac }
    }

    pub fn mac_hdr(&self, epoch: u64, header: &[u8]) -> Result<[u8; 32], CoreError> {
        mac_msg(&self.mac, INFO_HDR, epoch, header)
    }

    pub fn mac_ct(&self, epoch: u64, ct: &[u8]) -> Result<[u8; 32], CoreError> {
        mac_msg(&self.mac, INFO_CT, epoch, ct)
    }

    pub fn verify_hdr(&self, epoch: u64, header: &[u8], tag: &[u8]) -> Result<(), CoreError> {
        verify_msg(&self.mac, INFO_HDR, epoch, header, tag, FailureId::B02)
    }

    pub fn verify_ct(&self, epoch: u64, ct: &[u8], tag: &[u8]) -> Result<(), CoreError> {
        verify_msg(&self.mac, INFO_CT, epoch, ct, tag, FailureId::B04)
    }
}

pub fn kdf_ok(shared: &SecretBytes<32>, epoch: u64) -> Result<SecretBytes<32>, CoreError> {
    let salt = [0u8; 32];
    let prk = hkdf_extract_sha256(&salt, shared.expose());
    let mut info = Vec::from(LABEL_BRAID_INFO.as_bytes());
    info.extend_from_slice(INFO_SCKA);
    info.extend_from_slice(&epoch.to_be_bytes());
    let mut out = [0u8; 32];
    hkdf_expand_sha256(&prk, &info, &mut out).map_err(CoreError::Prim)?;
    let key = SecretBytes::new(out);
    out.zeroize();
    Ok(key)
}

fn kdf_auth(
    root: &SecretBytes<32>,
    update: &SecretBytes<32>,
    epoch: u64,
) -> Result<(SecretBytes<32>, SecretBytes<32>), CoreError> {
    let prk = hkdf_extract_sha256(root.expose(), update.expose());
    let mut info = Vec::from(LABEL_BRAID_INFO.as_bytes());
    info.extend_from_slice(INFO_UPDATE);
    info.extend_from_slice(&epoch.to_be_bytes());
    let mut out = [0u8; 64];
    hkdf_expand_sha256(&prk, &info, &mut out).map_err(CoreError::Prim)?;
    let mut root_bytes = [0u8; 32];
    let mut mac_bytes = [0u8; 32];
    root_bytes.copy_from_slice(&out[..32]);
    mac_bytes.copy_from_slice(&out[32..]);
    out.zeroize();
    let root_key = SecretBytes::new(root_bytes);
    let mac_key = SecretBytes::new(mac_bytes);
    root_bytes.zeroize();
    mac_bytes.zeroize();
    Ok((root_key, mac_key))
}

fn mac_msg(
    mac_key: &SecretBytes<32>,
    label: &[u8],
    epoch: u64,
    body: &[u8],
) -> Result<[u8; 32], CoreError> {
    let mut msg = Vec::from(LABEL_BRAID_INFO.as_bytes());
    msg.extend_from_slice(label);
    msg.extend_from_slice(&epoch.to_be_bytes());
    msg.extend_from_slice(body);
    hmac_sha256(mac_key.expose(), &msg).map_err(CoreError::Prim)
}

fn verify_msg(
    mac_key: &SecretBytes<32>,
    label: &[u8],
    epoch: u64,
    body: &[u8],
    tag: &[u8],
    fail: FailureId,
) -> Result<(), CoreError> {
    let mut msg = Vec::from(LABEL_BRAID_INFO.as_bytes());
    msg.extend_from_slice(label);
    msg.extend_from_slice(&epoch.to_be_bytes());
    msg.extend_from_slice(body);
    hmac_sha256_verify(mac_key.expose(), &msg, tag).map_err(|_| CoreError::Reject(fail))
}

fn draw<E: Entropy, const N: usize>(rng: &mut E) -> Result<SecretBytes<N>, CoreError> {
    let mut raw = [0u8; N];
    rng.fill(&mut raw).map_err(CoreError::Prim)?;
    let secret = SecretBytes::new(raw);
    raw.zeroize();
    Ok(secret)
}

/// One lossless epoch at `epoch`, both parties starting from `b_init`.
/// Returns the output key each side derived. A bad header MAC is `B02`.
pub fn lossless_epoch<E: Entropy>(
    b_init: &SecretBytes<32>,
    epoch: u64,
    alice_rng: &mut E,
    bob_rng: &mut E,
) -> Result<(SecretBytes<32>, SecretBytes<32>), CoreError> {
    let mut alice = Authenticator::init(epoch, b_init)?;
    let mut bob = Authenticator::init(epoch, b_init)?;
    let seed: SecretBytes<KEYGEN_SEED_LEN> = draw(alice_rng)?;
    let (dk, header, vector) = mlkem768_inc::keygen_derand(&seed).map_err(CoreError::Prim)?;
    let mac = alice.mac_hdr(epoch, &header)?;
    bob.verify_hdr(epoch, &header, &mac)
        .map_err(|_| CoreError::Reject(FailureId::B02))?;
    let m: SecretBytes<ENCAPS_SEED_LEN> = draw(bob_rng)?;
    let (ct1, state, ss_bob) =
        mlkem768_inc::encaps1_derand(&header, &m).map_err(CoreError::Prim)?;
    let key_bob = kdf_ok(&ss_bob, epoch)?;
    bob.update(epoch, &key_bob)?;
    if mlkem768_inc::validate_ek(&header, &vector).is_err() {
        return Err(CoreError::Reject(FailureId::B03));
    }
    let ct2 = mlkem768_inc::encaps2(&state, &header, &vector)
        .map_err(|_| CoreError::Reject(FailureId::B03))?;
    let mut ct = Vec::with_capacity(CT1_LEN + CT2_LEN);
    ct.extend_from_slice(&ct1);
    ct.extend_from_slice(&ct2);
    let mac_ct = bob.mac_ct(epoch, &ct)?;
    let ss_alice = decaps(&dk, &ct1, &ct2);
    let key_alice = kdf_ok(&ss_alice, epoch)?;
    let mut updated = alice.clone_keys()?;
    updated.update(epoch, &key_alice)?;
    updated
        .verify_ct(epoch, &ct, &mac_ct)
        .map_err(|_| CoreError::Reject(FailureId::B04))?;
    alice = updated;
    let _ = alice;
    let _ = (state, header, vector);
    Ok((key_alice, key_bob))
}

impl Authenticator {
    pub(crate) fn clone_keys(&self) -> Result<Self, CoreError> {
        Ok(Self {
            root: SecretBytes::new(*self.root.expose()),
            mac: SecretBytes::new(*self.mac.expose()),
        })
    }
}

fn decaps(dk: &DecapsKey, ct1: &[u8; CT1_LEN], ct2: &[u8; CT2_LEN]) -> SecretBytes<32> {
    mlkem768_inc::decaps(dk, ct1, ct2)
}
