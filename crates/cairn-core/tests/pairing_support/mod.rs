//! Shared helpers for the pairing tests: a device is a test phone (identity), a static
//! X-Wing key and the certificate the phone issued for it.
#![allow(dead_code)]

#[cfg(feature = "pairing")]
pub mod run;

use cairn_primitives::hash::sha256;
use cairn_primitives::{xwing, SecretBytes};
use cairn_sim::phone::Phone;

pub const ISSUED_AT: u64 = 1_000;
pub const NOT_AFTER: u64 = 4_000_000_000;

pub struct Device {
    pub phone: Phone,
    pub dk: xwing::DecapsKey,
    pub ek: [u8; xwing::PK_LEN],
    pub cert: Vec<u8>,
}

/// A device whose identity and static key are fixed by `seed`.
pub fn device(seed: u64) -> Device {
    let mut phone = Phone::from_seed(seed);
    let static_seed = sha256(&[b"test static seed", &seed.to_be_bytes()]);
    let (dk, ek) = xwing::keygen_derand(&SecretBytes::new(static_seed)).expect("keygen");
    let cert = phone.issue_certificate(&ek, ISSUED_AT, NOT_AFTER);
    Device {
        phone,
        dk,
        ek,
        cert,
    }
}

/// Offsets inside a certificate (spec §5, lines 146 to 172).
pub mod off {
    pub const VERSION: usize = 0;
    pub const SUITE: usize = 1;
    pub const XWING_EK: usize = 2;
    pub const IDENTITY_FP: usize = 2 + 1216;
    pub const REVOCATION: usize = IDENTITY_FP + 32;
    pub const NOT_AFTER: usize = REVOCATION + 32;
    pub const CARD_END: usize = NOT_AFTER + 8;
    pub const ED_PK: usize = CARD_END;
    pub const MLDSA_PK: usize = ED_PK + 32;
    pub const ISSUED_AT: usize = MLDSA_PK + 1952;
    pub const BODY_END: usize = ISSUED_AT + 8;
    pub const SIG_ED: usize = BODY_END;
    pub const SIG_MLDSA: usize = SIG_ED + 64;
}

/// Re-signs `cert` after `edit` changed its body, so that only the edited check fails.
pub fn resigned(phone: &Phone, cert: &[u8], edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut body = cert[..off::BODY_END].to_vec();
    edit(&mut body);
    phone.sign_body(&body)
}
