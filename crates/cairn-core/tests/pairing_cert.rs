//! Identity, radio card and device certificate (spec §5): fingerprints, the §5 checks in
//! their order (P-01 to P-04) and CERT_INSTALL (P-13).

mod pairing_support;

use cairn_core::cert::{
    self, device_fingerprint, identity_fingerprint, parse_and_verify_certificate, CARD_LEN,
    CERT_LEN, IDENTITY_PK_LEN,
};
use cairn_core::labels::{LABEL_CERT, LABEL_FP_CARD, LABEL_FP_IDENTITY, LABEL_REVOKE};
use cairn_core::FailureId;
use cairn_primitives::hash::sha256;
use cairn_sim::phone::{self as sim_phone, Phone};
use pairing_support::{device, off, resigned, ISSUED_AT, NOT_AFTER};

#[test]
fn sizes_are_the_spec_totals() {
    // Spec lines 142, 157 and 172.
    assert_eq!(IDENTITY_PK_LEN, 1986);
    assert_eq!(CARD_LEN, 1290);
    assert_eq!(CERT_LEN, 6655);
    assert_eq!(sim_phone::CARD_LEN, CARD_LEN);
    assert_eq!(sim_phone::CERT_LEN, CERT_LEN);
    assert_eq!(sim_phone::CERT_BODY_LEN, off::BODY_END);
}

#[test]
fn phone_labels_are_the_registry_labels() {
    assert_eq!(sim_phone::LABEL_FP_IDENTITY, LABEL_FP_IDENTITY);
    assert_eq!(sim_phone::LABEL_CERT, LABEL_CERT);
    assert_eq!(sim_phone::LABEL_REVOKE, LABEL_REVOKE);
}

#[test]
fn identity_and_device_fingerprints() {
    let d = device(1);
    let ipk = d.phone.identity_public_key();
    assert_eq!(ipk.len(), IDENTITY_PK_LEN);
    let expected = sha256(&[b"cairn/v1/fp/identity", &ipk]);
    assert_eq!(identity_fingerprint(&ipk), expected);
    assert_eq!(identity_fingerprint(&ipk), d.phone.identity_fp());
    let card = &d.cert[..CARD_LEN];
    assert_eq!(
        device_fingerprint(card),
        sha256(&[b"cairn/v1/fp/card", card])
    );
    assert_eq!(LABEL_FP_CARD, "cairn/v1/fp/card");
    // A fingerprint is a function of the card only: another card, another fingerprint.
    let other = device(2);
    assert_ne!(
        device_fingerprint(&other.cert[..CARD_LEN]),
        device_fingerprint(card)
    );
}

#[test]
fn valid_certificate_parses_with_its_fields() {
    let d = device(3);
    let c = parse_and_verify_certificate(&d.cert).expect("valid");
    assert_eq!(c.card.version, 0x01);
    assert_eq!(c.card.suite, 0x01);
    assert_eq!(c.card.xwing_ek, &d.ek);
    assert_eq!(c.card.identity_fp, &d.phone.identity_fp());
    assert_eq!(c.card.not_after, NOT_AFTER);
    assert_eq!(c.issued_at, ISSUED_AT);
    assert_eq!(c.card.bytes, &d.cert[..CARD_LEN]);
    assert_eq!(c.fingerprint(), device_fingerprint(&d.cert[..CARD_LEN]));
}

fn check(cert: &[u8]) -> Result<(), FailureId> {
    parse_and_verify_certificate(cert).map(|_| ())
}

#[test]
fn p01_version_or_suite_not_one() {
    let d = device(4);
    for (at, value) in [
        (off::VERSION, 0x00),
        (off::VERSION, 0x02),
        (off::SUITE, 0x00),
        (off::SUITE, 0xFF),
    ] {
        let bad = resigned(&d.phone, &d.cert, |b| b[at] = value);
        assert_eq!(
            check(&bad),
            Err(FailureId::P01),
            "offset {at} value {value}"
        );
    }
}

#[test]
fn p02_identity_fp_does_not_match_the_keys() {
    let d = device(5);
    let bad = resigned(&d.phone, &d.cert, |b| b[off::IDENTITY_FP] ^= 1);
    assert_eq!(check(&bad), Err(FailureId::P02));
    // Another identity's fingerprint, correctly signed by this one: still P-02.
    let other = Phone::from_seed(99);
    let bad = resigned(&d.phone, &d.cert, |b| {
        b[off::IDENTITY_FP..off::REVOCATION].copy_from_slice(&other.identity_fp())
    });
    assert_eq!(check(&bad), Err(FailureId::P02));
}

#[test]
fn p03_either_signature_fails() {
    let d = device(6);
    let mut bad = d.cert.clone();
    bad[off::SIG_ED] ^= 1;
    assert_eq!(check(&bad), Err(FailureId::P03), "Ed25519");
    let mut bad = d.cert.clone();
    bad[off::SIG_MLDSA + 100] ^= 1;
    assert_eq!(check(&bad), Err(FailureId::P03), "ML-DSA-65");
    let mut bad = d.cert.clone();
    bad[off::SIG_ED..].fill(0);
    assert_eq!(check(&bad), Err(FailureId::P03), "zero signatures");
    // A body change without re-signing breaks both signatures.
    let mut bad = d.cert.clone();
    bad[off::REVOCATION] ^= 1;
    assert_eq!(check(&bad), Err(FailureId::P03), "unsigned body change");
    // Signed by another identity whose keys and fingerprint are substituted: the
    // fingerprint check passes, and the signatures are that identity's, so this one is
    // valid. Mixing: Ed25519 from one, ML-DSA-65 from another, fails.
    let mut other = Phone::from_seed(77);
    let theirs = other.issue_certificate(&d.ek, ISSUED_AT, NOT_AFTER);
    assert_eq!(check(&theirs), Ok(()));
    let mut mixed = theirs.clone();
    mixed[off::SIG_MLDSA..].copy_from_slice(&d.cert[off::SIG_MLDSA..]);
    assert_eq!(check(&mixed), Err(FailureId::P03));
}

#[test]
fn p04_issued_at_not_before_not_after() {
    let d = device(7);
    for (issued, not_after) in [(10u64, 10u64), (11, 10), (u64::MAX, 0)] {
        let bad = resigned(&d.phone, &d.cert, |b| {
            b[off::NOT_AFTER..off::CARD_END].copy_from_slice(&not_after.to_be_bytes());
            b[off::ISSUED_AT..off::BODY_END].copy_from_slice(&issued.to_be_bytes());
        });
        // The identity fingerprint is in the card and unchanged; signatures are fresh.
        assert_eq!(check(&bad), Err(FailureId::P04), "{issued} {not_after}");
    }
    let ok = resigned(&d.phone, &d.cert, |b| {
        b[off::NOT_AFTER..off::CARD_END].copy_from_slice(&11u64.to_be_bytes());
        b[off::ISSUED_AT..off::BODY_END].copy_from_slice(&10u64.to_be_bytes());
    });
    assert_eq!(check(&ok), Ok(()));
}

#[test]
fn a_certificate_failing_two_checks_reports_the_first() {
    let d = device(8);
    // P-01 and P-02.
    let bad = resigned(&d.phone, &d.cert, |b| {
        b[off::VERSION] = 2;
        b[off::IDENTITY_FP] ^= 1;
    });
    assert_eq!(check(&bad), Err(FailureId::P01));
    // P-01 and P-03.
    let mut bad = resigned(&d.phone, &d.cert, |b| b[off::SUITE] = 3);
    bad[off::SIG_ED] ^= 1;
    assert_eq!(check(&bad), Err(FailureId::P01));
    // P-02 and P-03.
    let mut bad = d.cert.clone();
    bad[off::IDENTITY_FP] ^= 1;
    assert_eq!(check(&bad), Err(FailureId::P02));
    // P-03 (Ed25519) and P-04.
    let mut bad = resigned(&d.phone, &d.cert, |b| {
        b[off::ISSUED_AT..off::BODY_END].copy_from_slice(&u64::MAX.to_be_bytes())
    });
    bad[off::SIG_ED] ^= 1;
    assert_eq!(check(&bad), Err(FailureId::P03));
    // P-03 (ML-DSA-65 only) and P-04.
    let mut bad = resigned(&d.phone, &d.cert, |b| {
        b[off::ISSUED_AT..off::BODY_END].copy_from_slice(&u64::MAX.to_be_bytes())
    });
    bad[off::SIG_MLDSA] ^= 1;
    assert_eq!(check(&bad), Err(FailureId::P03));
    // All four.
    let mut bad = resigned(&d.phone, &d.cert, |b| {
        b[off::VERSION] = 0;
        b[off::IDENTITY_FP] ^= 1;
        b[off::ISSUED_AT..off::BODY_END].copy_from_slice(&u64::MAX.to_be_bytes());
    });
    bad[off::SIG_ED] ^= 1;
    assert_eq!(check(&bad), Err(FailureId::P01));
}

#[test]
fn malformed_lengths_are_rejected_without_panic() {
    let d = device(9);
    for len in [0usize, 1, CARD_LEN, CERT_LEN - 1, CERT_LEN + 1] {
        let mut bytes = d.cert.clone();
        bytes.resize(len, 0);
        assert_eq!(check(&bytes), Err(FailureId::P01), "length {len}");
    }
    for fill in [0x00u8, 0x01, 0xFF] {
        let bytes = vec![fill; CERT_LEN];
        assert!(check(&bytes).is_err());
    }
}

#[test]
fn p13_cert_install_checks_validity_and_own_key() {
    let d = device(10);
    let mut slot: Option<Vec<u8>> = None;
    assert_eq!(cert::install_certificate(&mut slot, &d.cert, &d.ek), Ok(()));
    assert_eq!(slot.as_deref(), Some(d.cert.as_slice()));

    // A valid certificate for someone else's key: rejected, the previous one kept.
    let other = device(11);
    assert_eq!(
        cert::install_certificate(&mut slot, &other.cert, &d.ek),
        Err(FailureId::P13)
    );
    assert_eq!(slot.as_deref(), Some(d.cert.as_slice()));

    // An invalid certificate for the right key: rejected, the previous one kept.
    let mut bad = d.cert.clone();
    bad[off::SIG_MLDSA] ^= 1;
    assert_eq!(
        cert::install_certificate(&mut slot, &bad, &d.ek),
        Err(FailureId::P13)
    );
    assert_eq!(slot.as_deref(), Some(d.cert.as_slice()));
    assert_eq!(
        cert::install_certificate(&mut slot, &[0u8; 3], &d.ek),
        Err(FailureId::P13)
    );

    // A fresh valid certificate for the own key replaces it.
    let mut phone = Phone::from_seed(10);
    let renewed = phone.issue_certificate(&d.ek, ISSUED_AT + 1, NOT_AFTER);
    assert_eq!(
        cert::install_certificate(&mut slot, &renewed, &d.ek),
        Ok(())
    );
    assert_eq!(slot.as_deref(), Some(renewed.as_slice()));
}

#[test]
fn provisioning_through_the_phone() {
    use cairn_core::controller::{ControllerMsg, Direction};
    let d = device(12);
    let report = ControllerMsg::key_report(&d.ek).encode();
    let mut phone = Phone::from_seed(12);
    let install = phone
        .on_key_report(&report, ISSUED_AT, NOT_AFTER)
        .expect("phone answers");
    let msg = ControllerMsg::parse(&install, Direction::PhoneToNode).expect("parses");
    let ControllerMsg::CertInstall(c) = msg else {
        panic!("not CERT_INSTALL")
    };
    let mut slot = None;
    assert_eq!(cert::install_certificate(&mut slot, &c[..], &d.ek), Ok(()));
}
