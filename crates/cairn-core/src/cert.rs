//! Identity public key, radio card and device certificate (specification §5).
//!
//! Parsing borrows from the input and copies nothing. [`parse_and_verify_certificate`]
//! makes the §5 checks in §5's order and reports the first that fails (P-01 to P-04).
//! A node only verifies: no signing key or signing code exists in this crate.

use alloc::boxed::Box;
use alloc::vec::Vec;
use cairn_primitives::hash::sha256;
use cairn_primitives::sig::{
    ed25519_verify, mldsa65_verify, ED25519_PK_LEN, ED25519_SIG_LEN, MLDSA65_PK_LEN,
    MLDSA65_SIG_LEN,
};
use cairn_primitives::xwing;

use crate::error::FailureId;
use crate::labels::{LABEL_CERT, LABEL_FP_CARD, LABEL_FP_IDENTITY};
use crate::Fingerprint;

/// Version byte of the identity public key and of the radio card (spec lines 137, 150).
pub const VERSION: u8 = 0x01;
/// Suite 1 (spec §2 line 26; lines 138, 151).
pub const SUITE: u8 = 0x01;
/// Length of `xwing_ek` in the radio card, from the X-Wing wrapper (spec §2: 1216).
pub const XWING_EK_LEN: usize = xwing::PK_LEN;
/// Identity public key frame, total (spec line 142).
pub const IDENTITY_PK_LEN: usize = 1986;
/// Radio card frame, total (spec line 157).
pub const CARD_LEN: usize = 1290;
/// Device certificate frame, total (spec line 172).
pub const CERT_LEN: usize = 6655;

const FP_LEN: usize = 32;
const U64_LEN: usize = 8;

// The totals above are the specification's; the field sizes come from the pinned
// libraries. They must agree.
const _: () = assert!(IDENTITY_PK_LEN == 1 + 1 + ED25519_PK_LEN + MLDSA65_PK_LEN);
const _: () = assert!(CARD_LEN == 1 + 1 + XWING_EK_LEN + FP_LEN + FP_LEN + U64_LEN);
const _: () = assert!(
    CERT_LEN
        == CARD_LEN + ED25519_PK_LEN + MLDSA65_PK_LEN + U64_LEN + ED25519_SIG_LEN + MLDSA65_SIG_LEN
);

/// Length of the signed part of a certificate: `card || ed25519_pk || mldsa65_pk ||
/// issued_at` (spec line 174, without the label).
pub const CERT_SIGNED_LEN: usize = CARD_LEN + ED25519_PK_LEN + MLDSA65_PK_LEN + U64_LEN;

/// The fields of a radio card (spec §5 "Frame: radio card"), borrowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RadioCard<'a> {
    /// The whole card, the input of the device fingerprint.
    pub bytes: &'a [u8],
    pub version: u8,
    pub suite: u8,
    pub xwing_ek: &'a [u8; XWING_EK_LEN],
    pub identity_fp: &'a [u8; FP_LEN],
    pub revocation_hash: &'a [u8; FP_LEN],
    pub not_after: u64,
}

impl RadioCard<'_> {
    /// The device fingerprint of this card.
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        device_fingerprint(self.bytes)
    }
}

/// The fields of a device certificate (spec §5 "Frame: device certificate"), borrowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Certificate<'a> {
    /// The whole certificate.
    pub bytes: &'a [u8],
    pub card: RadioCard<'a>,
    pub ed25519_pk: &'a [u8; ED25519_PK_LEN],
    pub mldsa65_pk: &'a [u8; MLDSA65_PK_LEN],
    pub issued_at: u64,
    pub sig_ed25519: &'a [u8; ED25519_SIG_LEN],
    pub sig_mldsa65: &'a [u8; MLDSA65_SIG_LEN],
}

impl Certificate<'_> {
    /// The device fingerprint, the hash of the card.
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        self.card.fingerprint()
    }
}

/// A cursor over fixed-size fields. Every read is bounds-checked; none panics.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take<const N: usize>(&mut self) -> Option<&'a [u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(head)
    }
    fn byte(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }
    fn u64(&mut self) -> Option<u64> {
        self.take::<U64_LEN>().map(|b| u64::from_be_bytes(*b))
    }
}

/// Splits a radio card into its fields. Checks the length only.
///
/// # Errors
/// `P01` when `bytes` is not [`CARD_LEN`] long (§13 has no row for a malformed card; it
/// is reported as the first certificate check).
pub fn parse_radio_card(bytes: &[u8]) -> Result<RadioCard<'_>, FailureId> {
    if bytes.len() != CARD_LEN {
        return Err(FailureId::P01);
    }
    let mut f = Fields(bytes);
    let card = (|| {
        Some(RadioCard {
            bytes,
            version: f.byte()?,
            suite: f.byte()?,
            xwing_ek: f.take()?,
            identity_fp: f.take()?,
            revocation_hash: f.take()?,
            not_after: f.u64()?,
        })
    })();
    card.ok_or(FailureId::P01)
}

/// Splits a certificate into its fields. Checks the length only; use
/// [`parse_and_verify_certificate`] to validate it.
///
/// # Errors
/// `P01` when `bytes` is not [`CERT_LEN`] long.
pub fn parse_certificate(bytes: &[u8]) -> Result<Certificate<'_>, FailureId> {
    if bytes.len() != CERT_LEN {
        return Err(FailureId::P01);
    }
    let card_bytes = bytes.get(..CARD_LEN).ok_or(FailureId::P01)?;
    let card = parse_radio_card(card_bytes)?;
    let mut f = Fields(bytes.get(CARD_LEN..).ok_or(FailureId::P01)?);
    let cert = (|| {
        Some(Certificate {
            bytes,
            card,
            ed25519_pk: f.take()?,
            mldsa65_pk: f.take()?,
            issued_at: f.u64()?,
            sig_ed25519: f.take()?,
            sig_mldsa65: f.take()?,
        })
    })();
    cert.ok_or(FailureId::P01)
}

/// Parses a certificate and makes the checks of §5 (line 174) in this order, returning
/// the first that fails:
///
/// 1. version and suite are 0x01 (P-01);
/// 2. `identity_fp` equals the fingerprint of the identity public key rebuilt from
///    version 0x01, suite 0x01 and the two keys (P-02);
/// 3. the Ed25519 signature verifies (P-03);
/// 4. the ML-DSA-65 signature verifies, empty context (P-03);
/// 5. `issued_at < not_after` (P-04).
///
/// A node never compares `not_after` with a clock (§5, "Expiry and clocks").
///
/// # Errors
/// The §13 row of the first failing check; `P01` for a wrong length.
pub fn parse_and_verify_certificate(bytes: &[u8]) -> Result<Certificate<'_>, FailureId> {
    let cert = parse_certificate(bytes)?;
    if cert.card.version != VERSION || cert.card.suite != SUITE {
        return Err(FailureId::P01);
    }
    let ipk = identity_public_key(cert.ed25519_pk, cert.mldsa65_pk);
    if identity_fingerprint(&ipk) != *cert.card.identity_fp {
        return Err(FailureId::P02);
    }
    let signed = bytes.get(..CERT_SIGNED_LEN).ok_or(FailureId::P01)?;
    let mut m = Vec::with_capacity(LABEL_CERT.len() + signed.len());
    m.extend_from_slice(LABEL_CERT.as_bytes());
    m.extend_from_slice(signed);
    ed25519_verify(cert.ed25519_pk, &m, cert.sig_ed25519).map_err(|_| FailureId::P03)?;
    mldsa65_verify(cert.mldsa65_pk, &m, cert.sig_mldsa65).map_err(|_| FailureId::P03)?;
    if cert.issued_at >= cert.card.not_after {
        return Err(FailureId::P04);
    }
    Ok(cert)
}

/// The identity public key frame of §5: `0x01 || 0x01 || ed25519_pk || mldsa65_pk`.
#[must_use]
pub fn identity_public_key(
    ed25519_pk: &[u8; ED25519_PK_LEN],
    mldsa65_pk: &[u8; MLDSA65_PK_LEN],
) -> Vec<u8> {
    let mut out = Vec::with_capacity(IDENTITY_PK_LEN);
    out.push(VERSION);
    out.push(SUITE);
    out.extend_from_slice(ed25519_pk);
    out.extend_from_slice(mldsa65_pk);
    out
}

/// `identity_fp = SHA-256("cairn/v1/fp/identity" || identity public key)` (spec line 144).
#[must_use]
pub fn identity_fingerprint(identity_pk: &[u8]) -> Fingerprint {
    sha256(&[LABEL_FP_IDENTITY.as_bytes(), identity_pk])
}

/// `fp = SHA-256("cairn/v1/fp/card" || radio card)` (spec line 159).
#[must_use]
pub fn device_fingerprint(card: &[u8]) -> Fingerprint {
    sha256(&[LABEL_FP_CARD.as_bytes(), card])
}

/// The CERT_INSTALL check of §5 "Provisioning" and §13 P-13: the certificate must be
/// valid and its `xwing_ek` must equal the node's own.
///
/// # Errors
/// `P13` if either fails.
pub fn check_cert_install<'a>(
    bytes: &'a [u8],
    own_xwing_ek: &[u8; XWING_EK_LEN],
) -> Result<Certificate<'a>, FailureId> {
    let cert = parse_and_verify_certificate(bytes).map_err(|_| FailureId::P13)?;
    if cert.card.xwing_ek != own_xwing_ek {
        return Err(FailureId::P13);
    }
    Ok(cert)
}

/// Installs a CERT_INSTALL certificate into `slot` if [`check_cert_install`] passes;
/// otherwise leaves `slot` unchanged ("keep the previous one", P-13).
///
/// # Errors
/// `P13`, with `slot` untouched.
pub fn install_certificate(
    slot: &mut Option<Vec<u8>>,
    bytes: &[u8],
    own_xwing_ek: &[u8; XWING_EK_LEN],
) -> Result<(), FailureId> {
    check_cert_install(bytes, own_xwing_ek)?;
    *slot = Some(bytes.to_vec());
    Ok(())
}

/// Copies a slice of exactly `N` bytes into a boxed array without placing it on the
/// stack. `None` for any other length.
pub(crate) fn boxed<const N: usize>(bytes: &[u8]) -> Option<Box<[u8; N]>> {
    let b: Box<[u8]> = bytes.into();
    b.try_into().ok()
}
