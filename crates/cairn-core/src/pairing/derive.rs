//! Pairing randomness (spec §6.5) and the transcript, root, confirmation and SAS
//! derivations (spec §6.3, lines 309 to 345).
//!
//! `RK0` and `K_conf` never leave this module: [`derive`] computes both confirmation
//! codes, `S_0` and `B_init` from them and wipes them before returning.

use alloc::vec::Vec;
use cairn_primitives::hash::sha256;
use cairn_primitives::{
    frodo1344, hkdf_expand_sha256, hkdf_extract_sha256, hmac_sha256, mlkem1024, xwing, PrimError,
    SecretBytes,
};
use zeroize::Zeroize;

use crate::combine::{combine, Component};
use crate::controller::Mode;
use crate::error::CoreError;
use crate::labels::{
    LABEL_PAIR_CONFIRM_I, LABEL_PAIR_CONFIRM_R, LABEL_PAIR_RNG, LABEL_PAIR_ROOT, LABEL_PAIR_SAS,
    LABEL_PAIR_SAS_COMMIT, LABEL_PAIR_TH12, LABEL_PAIR_TRANSCRIPT, LABEL_SESSION_BRAID_INIT,
    LABEL_SESSION_CLASSICAL_ROOT, LABEL_SESSION_CONFIRM_KEY,
};
use crate::{Fingerprint, Role};

/// Suite 1 (spec §2).
const SUITE: u8 = 0x01;
/// The SAS modulus: six decimal digits (spec line 344, "mod 1000000").
pub const SAS_MODULUS: u64 = 1_000_000;

/// One row of the §6.5 draw table (spec lines 443 to 455).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Draw {
    pub device: Role,
    pub index: u32,
    pub len: usize,
    pub value: &'static str,
}

/// I's draws. Draw 4 is skipped in optical mode and its index is not reused.
pub const I_DRAW_XWING_KEYGEN: Draw = Draw {
    device: Role::I,
    index: 1,
    len: xwing::KEYGEN_SEED_LEN,
    value: "X-Wing ephemeral key-generation seed (epk_xw_I)",
};
pub const I_DRAW_MLKEM1024_KEYGEN: Draw = Draw {
    device: Role::I,
    index: 2,
    len: mlkem1024::KEYGEN_SEED_LEN,
    value: "ML-KEM-1024 key-generation randomness d || z (epk_1024_I)",
};
pub const I_DRAW_FRODO_KEYGEN: Draw = Draw {
    device: Role::I,
    index: 3,
    len: frodo1344::KEYGEN_SEED_LEN,
    value: "FrodoKEM-1344 key-generation randomness (epk_frodo_I)",
};
pub const I_DRAW_N_I: Draw = Draw {
    device: Role::I,
    index: 4,
    len: 32,
    value: "n_I (sas mode only)",
};
pub const I_DRAW_XWING_ENCAPS_S_R: Draw = Draw {
    device: Role::I,
    index: 5,
    len: xwing::ENCAPS_SEED_LEN,
    value: "X-Wing encapsulation randomness for ct_s_R",
};
/// R's draws. Draw 6 is skipped in optical mode.
pub const R_DRAW_XWING_ENCAPS_S_I: Draw = Draw {
    device: Role::R,
    index: 1,
    len: xwing::ENCAPS_SEED_LEN,
    value: "X-Wing encapsulation randomness for ct_s_I",
};
pub const R_DRAW_XWING_ENCAPS_EE: Draw = Draw {
    device: Role::R,
    index: 2,
    len: xwing::ENCAPS_SEED_LEN,
    value: "X-Wing encapsulation randomness for ct_ee",
};
pub const R_DRAW_MLKEM1024_ENCAPS: Draw = Draw {
    device: Role::R,
    index: 3,
    len: mlkem1024::ENCAPS_SEED_LEN,
    value: "ML-KEM-1024 encapsulation randomness m for ct_1024",
};
pub const R_DRAW_FRODO_ENCAPS: Draw = Draw {
    device: Role::R,
    index: 4,
    len: frodo1344::ENCAPS_SEED_LEN,
    value: "FrodoKEM-1344 encapsulation randomness (message then salt) for ct_frodo",
};
pub const R_DRAW_X0: Draw = Draw {
    device: Role::R,
    index: 5,
    len: 32,
    value: "x_0, the X25519 secret of rk0_R",
};
pub const R_DRAW_N_R: Draw = Draw {
    device: Role::R,
    index: 6,
    len: 32,
    value: "n_R (sas mode only)",
};

/// I's table, in index order.
pub const I_DRAWS: [Draw; 5] = [
    I_DRAW_XWING_KEYGEN,
    I_DRAW_MLKEM1024_KEYGEN,
    I_DRAW_FRODO_KEYGEN,
    I_DRAW_N_I,
    I_DRAW_XWING_ENCAPS_S_R,
];
/// R's table, in index order.
pub const R_DRAWS: [Draw; 6] = [
    R_DRAW_XWING_ENCAPS_S_I,
    R_DRAW_XWING_ENCAPS_EE,
    R_DRAW_MLKEM1024_ENCAPS,
    R_DRAW_FRODO_ENCAPS,
    R_DRAW_X0,
    R_DRAW_N_R,
];

// The fixed lengths of the table (spec lines 445, 448, 454, 455) agree with the wrappers.
const _: () = assert!(xwing::KEYGEN_SEED_LEN == 32);

/// The pairing randomness stream of §6.5 (spec line 441):
/// `PRK_rng = HKDF-Extract(salt = phone_entropy, IKM = 32 node RNG bytes)`, and the i-th
/// value is `Expand(PRK_rng, "cairn/v1/pair/rng" || u32(i), L_i)`.
///
/// Indices must strictly increase: a drawn or skipped index is never used again.
pub struct PairingDraws {
    prk: SecretBytes<32>,
    last: u32,
}

impl core::fmt::Debug for PairingDraws {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("PairingDraws(..)")
    }
}

impl PairingDraws {
    /// Mixes the phone's entropy with 32 node RNG bytes, which are wiped.
    #[must_use]
    pub fn new(phone_entropy: &SecretBytes<32>, node_entropy: SecretBytes<32>) -> Self {
        let prk = hkdf_extract_sha256(phone_entropy.expose(), node_entropy.expose());
        drop(node_entropy);
        PairingDraws { prk, last: 0 }
    }

    fn claim(&mut self, index: u32) -> Result<(), CoreError> {
        if index <= self.last {
            return Err(CoreError::Prim(PrimError::Entropy));
        }
        self.last = index;
        Ok(())
    }

    /// The value at `index`, `L` bytes long.
    ///
    /// # Errors
    /// `Prim(Entropy)` when `index` is not above every index drawn or skipped so far;
    /// `Prim(OutputTooLong)` above 8160 bytes.
    pub fn draw<const L: usize>(&mut self, index: u32) -> Result<SecretBytes<L>, CoreError> {
        self.claim(index)?;
        let mut info = Vec::with_capacity(LABEL_PAIR_RNG.len() + 4);
        info.extend_from_slice(LABEL_PAIR_RNG.as_bytes());
        info.extend_from_slice(&index.to_be_bytes());
        let mut out = [0u8; L];
        if let Err(e) = hkdf_expand_sha256(&self.prk, &info, &mut out) {
            out.zeroize();
            return Err(CoreError::Prim(e));
        }
        let secret = SecretBytes::new(out);
        out.zeroize();
        Ok(secret)
    }

    /// Marks `index` as skipped (a draw that does not apply in this mode).
    ///
    /// # Errors
    /// As [`PairingDraws::draw`].
    pub fn skip(&mut self, index: u32) -> Result<(), CoreError> {
        self.claim(index)
    }
}

fn push_lp(out: &mut Vec<u8>, x: &[u8]) {
    // Every input here is a flight or shorter; a length above u32 cannot occur, and is
    // encoded as u32::MAX rather than panicking.
    let len = u32::try_from(x.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(x);
}

/// `th = SHA-256("cairn/v1/pair/transcript" || LP(flight1) || LP(flight2) ||
/// LP(flight3_head))` (spec line 313).
#[must_use]
pub fn transcript_hash(flight1: &[u8], flight2: &[u8], flight3_head: &[u8]) -> [u8; 32] {
    let mut m = Vec::with_capacity(
        LABEL_PAIR_TRANSCRIPT.len() + 12 + flight1.len() + flight2.len() + flight3_head.len(),
    );
    m.extend_from_slice(LABEL_PAIR_TRANSCRIPT.as_bytes());
    push_lp(&mut m, flight1);
    push_lp(&mut m, flight2);
    push_lp(&mut m, flight3_head);
    sha256(&[&m])
}

/// `th12 = SHA-256("cairn/v1/pair/th12" || LP(flight1) || LP(flight2))` (spec line 343).
#[must_use]
pub fn th12(flight1: &[u8], flight2: &[u8]) -> [u8; 32] {
    let mut m = Vec::with_capacity(LABEL_PAIR_TH12.len() + 8 + flight1.len() + flight2.len());
    m.extend_from_slice(LABEL_PAIR_TH12.as_bytes());
    push_lp(&mut m, flight1);
    push_lp(&mut m, flight2);
    sha256(&[&m])
}

/// `SHA-256("cairn/v1/pair/sas-commit" || n_I)` (spec line 270).
#[must_use]
pub fn sas_commitment(n_i: &[u8; 32]) -> [u8; 32] {
    sha256(&[LABEL_PAIR_SAS_COMMIT.as_bytes(), n_i])
}

/// Whether `n_i` opens `commit`, compared in constant time.
#[must_use]
pub fn commitment_opens(commit: &[u8; 32], n_i: &[u8; 32]) -> bool {
    SecretBytes::new(*commit) == SecretBytes::new(sas_commitment(n_i))
}

/// `sas = u64(Expand(HKDF-Extract(salt = th12, IKM = n_I || n_R), "cairn/v1/pair/sas",
/// 8)) mod 1000000` (spec line 344).
///
/// # Errors
/// Only if HKDF refuses the output length (unreachable for 8 bytes).
pub fn sas_from_th12(th12: &[u8; 32], n_i: &[u8; 32], n_r: &[u8; 32]) -> Result<u32, CoreError> {
    let mut ikm = [0u8; 64];
    ikm[..32].copy_from_slice(n_i);
    ikm[32..].copy_from_slice(n_r);
    let prk = hkdf_extract_sha256(th12, &ikm);
    ikm.zeroize();
    let mut out = [0u8; 8];
    hkdf_expand_sha256(&prk, LABEL_PAIR_SAS.as_bytes(), &mut out).map_err(CoreError::Prim)?;
    let value = u64::from_be_bytes(out) % SAS_MODULUS;
    out.zeroize();
    u32::try_from(value).map_err(|_| CoreError::Prim(PrimError::InvalidLength))
}

/// The SAS over flights 1 and 2 and the two nonces. Flight 3 is not an input.
///
/// # Errors
/// As [`sas_from_th12`].
pub fn sas(
    flight1: &[u8],
    flight2: &[u8],
    n_i: &[u8; 32],
    n_r: &[u8; 32],
) -> Result<u32, CoreError> {
    sas_from_th12(&th12(flight1, flight2), n_i, n_r)
}

/// The secrets, ciphertexts and public keys of the §6.3 components.
pub struct RootInputs<'a> {
    /// The optical secret, present in optical mode only.
    pub os: Option<&'a SecretBytes<32>>,
    pub ss_s_r: &'a SecretBytes<32>,
    pub ct_s_r: &'a [u8],
    pub xwing_ek_r: &'a [u8],
    pub ss_s_i: &'a SecretBytes<32>,
    pub ct_s_i: &'a [u8],
    pub xwing_ek_i: &'a [u8],
    pub ss_ee: &'a SecretBytes<32>,
    pub ct_ee: &'a [u8],
    pub epk_xw_i: &'a [u8],
    pub ss_1024: &'a SecretBytes<32>,
    pub ct_1024: &'a [u8],
    pub epk_1024_i: &'a [u8],
    pub ss_frodo: &'a SecretBytes<32>,
    pub ct_frodo: &'a [u8],
    pub epk_frodo_i: &'a [u8],
}

/// What leaves the derivation. `RK0` and `K_conf` do not.
#[derive(Debug)]
pub struct Derived {
    pub th: [u8; 32],
    pub conf_i: SecretBytes<32>,
    pub conf_r: SecretBytes<32>,
    pub s_0: SecretBytes<32>,
    pub b_init: SecretBytes<32>,
}

fn expand32(prk: &SecretBytes<32>, label: &str) -> Result<SecretBytes<32>, CoreError> {
    let mut out = [0u8; 32];
    if let Err(e) = hkdf_expand_sha256(prk, label.as_bytes(), &mut out) {
        out.zeroize();
        return Err(CoreError::Prim(e));
    }
    let s = SecretBytes::new(out);
    out.zeroize();
    Ok(s)
}

fn conf(
    k_conf: &SecretBytes<32>,
    label: &str,
    th: &[u8; 32],
) -> Result<SecretBytes<32>, CoreError> {
    let mut m = Vec::with_capacity(label.len() + 32);
    m.extend_from_slice(label.as_bytes());
    m.extend_from_slice(th);
    let mut tag = hmac_sha256(k_conf.expose(), &m).map_err(CoreError::Prim)?;
    let s = SecretBytes::new(tag);
    tag.zeroize();
    Ok(s)
}

/// `RK0 = Combine("cairn/v1/pair/root", 0x01, fp_I, fp_R, th, u8(mode), components)` with
/// the components in the order of spec lines 317 to 323, then `K_conf`, `conf_I`,
/// `conf_R`, `S_0` and `B_init` (lines 327 to 331).
///
/// # Errors
/// `Prim(InvalidLength)` when the optical secret is absent in optical mode or present in
/// sas mode; a combiner or HKDF error otherwise.
pub fn derive(
    mode: Mode,
    fp_i: &Fingerprint,
    fp_r: &Fingerprint,
    th: &[u8; 32],
    x: &RootInputs<'_>,
) -> Result<Derived, CoreError> {
    let mut comps: Vec<Component<'_>> = Vec::with_capacity(6);
    match (mode, x.os) {
        (Mode::Optical, Some(os)) => comps.push(Component {
            name: "os",
            ss: os.expose(),
            ct: b"",
            pk: b"",
        }),
        (Mode::Sas, None) => {}
        _ => return Err(CoreError::Prim(PrimError::InvalidLength)),
    }
    comps.push(Component {
        name: "xwing-s-r",
        ss: x.ss_s_r.expose(),
        ct: x.ct_s_r,
        pk: x.xwing_ek_r,
    });
    comps.push(Component {
        name: "xwing-s-i",
        ss: x.ss_s_i.expose(),
        ct: x.ct_s_i,
        pk: x.xwing_ek_i,
    });
    comps.push(Component {
        name: "xwing-ee",
        ss: x.ss_ee.expose(),
        ct: x.ct_ee,
        pk: x.epk_xw_i,
    });
    comps.push(Component {
        name: "mlkem1024",
        ss: x.ss_1024.expose(),
        ct: x.ct_1024,
        pk: x.epk_1024_i,
    });
    comps.push(Component {
        name: "frodo1344",
        ss: x.ss_frodo.expose(),
        ct: x.ct_frodo,
        pk: x.epk_frodo_i,
    });
    let rk0 = combine(
        LABEL_PAIR_ROOT,
        SUITE,
        fp_i,
        fp_r,
        th,
        &[mode.byte()],
        &comps,
    )?;
    let k_conf = expand32(&rk0, LABEL_SESSION_CONFIRM_KEY)?;
    let s_0 = expand32(&rk0, LABEL_SESSION_CLASSICAL_ROOT)?;
    let b_init = expand32(&rk0, LABEL_SESSION_BRAID_INIT)?;
    drop(rk0);
    let conf_i = conf(&k_conf, LABEL_PAIR_CONFIRM_I, th)?;
    let conf_r = conf(&k_conf, LABEL_PAIR_CONFIRM_R, th)?;
    drop(k_conf);
    Ok(Derived {
        th: *th,
        conf_i,
        conf_r,
        s_0,
        b_init,
    })
}

/// Compares a received confirmation code with the expected one in constant time.
#[must_use]
pub fn conf_matches(expected: &SecretBytes<32>, received: &[u8; 32]) -> bool {
    *expected == SecretBytes::new(*received)
}
