//! Pairing derivations (spec §6.3, §6.5): the draw table, transcript hash, Combine
//! component order, confirmation codes, th12, the SAS and its commitment.
#![cfg(feature = "pairing")]

use cairn_core::combine::{combine, Component};
use cairn_core::controller::Mode;
use cairn_core::labels::{
    LABEL_PAIR_CONFIRM_I, LABEL_PAIR_CONFIRM_R, LABEL_PAIR_RNG, LABEL_PAIR_ROOT, LABEL_PAIR_SAS,
    LABEL_PAIR_SAS_COMMIT, LABEL_PAIR_TH12, LABEL_PAIR_TRANSCRIPT, LABEL_SESSION_BRAID_INIT,
    LABEL_SESSION_CLASSICAL_ROOT, LABEL_SESSION_CONFIRM_KEY,
};
use cairn_core::pairing::derive::{
    self, sas, sas_commitment, th12, transcript_hash, PairingDraws, RootInputs, I_DRAWS, R_DRAWS,
};
use cairn_core::CoreError;
use cairn_primitives::hash::sha256;
use cairn_primitives::{
    frodo1344, hkdf_expand_sha256, hkdf_extract_sha256, hmac_sha256, mlkem1024, xwing, SecretBytes,
};

fn lp(x: &[u8]) -> Vec<u8> {
    let mut v = (x.len() as u32).to_be_bytes().to_vec();
    v.extend_from_slice(x);
    v
}

fn expand<const L: usize>(prk: &SecretBytes<32>, info: &[u8]) -> [u8; L] {
    let mut out = [0u8; L];
    hkdf_expand_sha256(prk, info, &mut out).unwrap();
    out
}

#[test]
fn draw_table_indices_and_lengths() {
    // §6.5 table, spec lines 449 to 459. The UNSOURCED lengths are the pinned wrappers'.
    let i: Vec<(u32, usize)> = I_DRAWS.iter().map(|d| (d.index, d.len)).collect();
    assert_eq!(
        i,
        [
            (1, 32),
            (2, mlkem1024::KEYGEN_SEED_LEN),
            (3, frodo1344::KEYGEN_SEED_LEN),
            (4, 32),
            (5, xwing::ENCAPS_SEED_LEN),
        ]
    );
    assert_eq!(xwing::KEYGEN_SEED_LEN, 32);
    let r: Vec<(u32, usize)> = R_DRAWS.iter().map(|d| (d.index, d.len)).collect();
    assert_eq!(
        r,
        [
            (1, xwing::ENCAPS_SEED_LEN),
            (2, xwing::ENCAPS_SEED_LEN),
            (3, mlkem1024::ENCAPS_SEED_LEN),
            (4, frodo1344::ENCAPS_SEED_LEN),
            (5, 32),
            (6, 32),
        ]
    );
    // Record the pinned values (printed with --nocapture).
    for d in I_DRAWS.iter().chain(R_DRAWS.iter()) {
        println!(
            "{:?} draw {} = {} bytes: {}",
            d.device, d.index, d.len, d.value
        );
    }
}

#[test]
fn draws_follow_the_formula() {
    let phone = SecretBytes::new([0x0A; 32]);
    let node = [0xB0; 32];
    let mut draws = PairingDraws::new(&phone, SecretBytes::new(node));
    let prk = hkdf_extract_sha256(&[0x0A; 32], &node);
    let info = |i: u32| {
        let mut v = LABEL_PAIR_RNG.as_bytes().to_vec();
        v.extend_from_slice(&i.to_be_bytes());
        v
    };
    let d1: SecretBytes<32> = draws.draw(1).unwrap();
    assert_eq!(d1.expose(), &expand::<32>(&prk, &info(1)));
    let d2: SecretBytes<64> = draws.draw(2).unwrap();
    assert_eq!(d2.expose(), &expand::<64>(&prk, &info(2)));
    draws.skip(4).unwrap();
    let d5: SecretBytes<64> = draws.draw(5).unwrap();
    assert_eq!(d5.expose(), &expand::<64>(&prk, &info(5)));
}

#[test]
fn a_draw_index_is_never_reused() {
    let phone = SecretBytes::new([1; 32]);
    let mut draws = PairingDraws::new(&phone, SecretBytes::new([2; 32]));
    let _: SecretBytes<32> = draws.draw(1).unwrap();
    assert!(draws.draw::<32>(1).is_err(), "same index again");
    assert!(draws.draw::<32>(0).is_err(), "index 0 is not in the table");
    draws.skip(3).unwrap();
    assert!(draws.draw::<32>(3).is_err(), "a skipped index");
    assert!(draws.draw::<32>(2).is_err(), "an index below the last");
    assert!(draws.skip(3).is_err());
    let _: SecretBytes<32> = draws.draw(4).unwrap();
    assert_eq!(
        draws.draw::<32>(4).err(),
        Some(CoreError::Prim(cairn_primitives::PrimError::Entropy))
    );
}

#[test]
fn transcript_hash_formula() {
    let (f1, f2, h3) = (vec![1u8; 30993], vec![2u8; 32224], vec![3u8; 1153]);
    let mut m = LABEL_PAIR_TRANSCRIPT.as_bytes().to_vec();
    m.extend(lp(&f1));
    m.extend(lp(&f2));
    m.extend(lp(&h3));
    assert_eq!(transcript_hash(&f1, &f2, &h3), sha256(&[&m]));
    // Each flight matters, and the length prefixes keep boundaries apart.
    let mut f2b = f2.clone();
    f2b[100] ^= 1;
    assert_ne!(
        transcript_hash(&f1, &f2b, &h3),
        transcript_hash(&f1, &f2, &h3)
    );
    assert_ne!(
        transcript_hash(b"ab", b"c", b""),
        transcript_hash(b"a", b"bc", b"")
    );
}

#[test]
fn th12_and_sas_formulas() {
    let (f1, f2) = (vec![7u8; 30993], vec![8u8; 32224]);
    let mut m = LABEL_PAIR_TH12.as_bytes().to_vec();
    m.extend(lp(&f1));
    m.extend(lp(&f2));
    let t = sha256(&[&m]);
    assert_eq!(th12(&f1, &f2), t);
    let (n_i, n_r) = ([0x21u8; 32], [0x43u8; 32]);
    let mut ikm = n_i.to_vec();
    ikm.extend_from_slice(&n_r);
    let prk = hkdf_extract_sha256(&t, &ikm);
    let out = expand::<8>(&prk, LABEL_PAIR_SAS.as_bytes());
    let expected = (u64::from_be_bytes(out) % 1_000_000) as u32;
    assert_eq!(sas(&f1, &f2, &n_i, &n_r).unwrap(), expected);
    assert!(expected < 1_000_000);
    // Swapping n_I and n_R changes the value (IKM order is n_I then n_R).
    assert_ne!(sas(&f1, &f2, &n_r, &n_i).unwrap(), expected);
}

#[test]
fn sas_depends_on_flights_1_and_2_only() {
    let (f1, f2) = (vec![7u8; 30993], vec![8u8; 32224]);
    let (n_i, n_r) = ([1u8; 32], [2u8; 32]);
    let (h3a, h3b) = (vec![0x13u8; 1153], vec![0x31u8; 1153]);
    assert_ne!(
        transcript_hash(&f1, &f2, &h3a),
        transcript_hash(&f1, &f2, &h3b)
    );
    // `sas` takes no flight 3 at all; a change to flight 1 or 2 changes it.
    let s = sas(&f1, &f2, &n_i, &n_r).unwrap();
    let mut f1b = f1.clone();
    f1b[5] ^= 1;
    let mut f2b = f2.clone();
    f2b[5] ^= 1;
    assert_ne!(th12(&f1b, &f2), th12(&f1, &f2));
    assert_ne!(th12(&f1, &f2b), th12(&f1, &f2));
    let _ = s;
}

#[test]
fn sas_commitment_opens_and_fails() {
    let n_i = [0x99u8; 32];
    let c = sas_commitment(&n_i);
    assert_eq!(c, sha256(&[LABEL_PAIR_SAS_COMMIT.as_bytes(), &n_i]));
    assert!(derive::commitment_opens(&c, &n_i));
    let mut other = n_i;
    other[31] ^= 1;
    assert!(!derive::commitment_opens(&c, &other));
}

struct Fixture {
    os: SecretBytes<32>,
    ss: [SecretBytes<32>; 5],
    ct_s_r: Vec<u8>,
    ek_r: Vec<u8>,
    ct_s_i: Vec<u8>,
    ek_i: Vec<u8>,
    ct_ee: Vec<u8>,
    epk_xw: Vec<u8>,
    ct_1024: Vec<u8>,
    epk_1024: Vec<u8>,
    ct_frodo: Vec<u8>,
    epk_frodo: Vec<u8>,
}

fn fixture() -> Fixture {
    let b = |n: u8, len: usize| vec![n; len];
    Fixture {
        os: SecretBytes::new([0xA0; 32]),
        ss: [
            SecretBytes::new([1; 32]),
            SecretBytes::new([2; 32]),
            SecretBytes::new([3; 32]),
            SecretBytes::new([4; 32]),
            SecretBytes::new([5; 32]),
        ],
        ct_s_r: b(0x11, 1120),
        ek_r: b(0x12, 1216),
        ct_s_i: b(0x21, 1120),
        ek_i: b(0x22, 1216),
        ct_ee: b(0x31, 1120),
        epk_xw: b(0x32, 1216),
        ct_1024: b(0x41, 1568),
        epk_1024: b(0x42, 1568),
        ct_frodo: b(0x51, 21696),
        epk_frodo: b(0x52, 21520),
    }
}

fn inputs(f: &Fixture, optical: bool) -> RootInputs<'_> {
    RootInputs {
        os: optical.then_some(&f.os),
        ss_s_r: &f.ss[0],
        ct_s_r: &f.ct_s_r,
        xwing_ek_r: &f.ek_r,
        ss_s_i: &f.ss[1],
        ct_s_i: &f.ct_s_i,
        xwing_ek_i: &f.ek_i,
        ss_ee: &f.ss[2],
        ct_ee: &f.ct_ee,
        epk_xw_i: &f.epk_xw,
        ss_1024: &f.ss[3],
        ct_1024: &f.ct_1024,
        epk_1024_i: &f.epk_1024,
        ss_frodo: &f.ss[4],
        ct_frodo: &f.ct_frodo,
        epk_frodo_i: &f.epk_frodo,
    }
}

/// RK0 rebuilt from the §6.3 listing (spec lines 317 to 325), in its order.
fn rk0_by_hand(
    f: &Fixture,
    optical: bool,
    fp_i: &[u8; 32],
    fp_r: &[u8; 32],
    th: &[u8; 32],
) -> SecretBytes<32> {
    let mut comps = Vec::new();
    if optical {
        comps.push(Component {
            name: "os",
            ss: f.os.expose(),
            ct: b"",
            pk: b"",
        });
    }
    comps.push(Component {
        name: "xwing-s-r",
        ss: f.ss[0].expose(),
        ct: &f.ct_s_r,
        pk: &f.ek_r,
    });
    comps.push(Component {
        name: "xwing-s-i",
        ss: f.ss[1].expose(),
        ct: &f.ct_s_i,
        pk: &f.ek_i,
    });
    comps.push(Component {
        name: "xwing-ee",
        ss: f.ss[2].expose(),
        ct: &f.ct_ee,
        pk: &f.epk_xw,
    });
    comps.push(Component {
        name: "mlkem1024",
        ss: f.ss[3].expose(),
        ct: &f.ct_1024,
        pk: &f.epk_1024,
    });
    comps.push(Component {
        name: "frodo1344",
        ss: f.ss[4].expose(),
        ct: &f.ct_frodo,
        pk: &f.epk_frodo,
    });
    let mode: u8 = if optical { 0x01 } else { 0x02 };
    combine(LABEL_PAIR_ROOT, 0x01, fp_i, fp_r, th, &[mode], &comps).unwrap()
}

#[test]
fn components_in_the_spec_order_and_keys_from_rk0() {
    let f = fixture();
    let (fp_i, fp_r, th) = ([0xF1u8; 32], [0xF2u8; 32], [0x7Du8; 32]);
    for (optical, mode) in [(true, Mode::Optical), (false, Mode::Sas)] {
        let d = derive::derive(mode, &fp_i, &fp_r, &th, &inputs(&f, optical)).unwrap();
        let rk0 = rk0_by_hand(&f, optical, &fp_i, &fp_r, &th);
        let k_conf = expand::<32>(&rk0, LABEL_SESSION_CONFIRM_KEY.as_bytes());
        let mut mi = LABEL_PAIR_CONFIRM_I.as_bytes().to_vec();
        mi.extend_from_slice(&th);
        let mut mr = LABEL_PAIR_CONFIRM_R.as_bytes().to_vec();
        mr.extend_from_slice(&th);
        assert_eq!(d.conf_i.expose(), &hmac_sha256(&k_conf, &mi).unwrap());
        assert_eq!(d.conf_r.expose(), &hmac_sha256(&k_conf, &mr).unwrap());
        assert_eq!(
            d.s_0.expose(),
            &expand::<32>(&rk0, LABEL_SESSION_CLASSICAL_ROOT.as_bytes())
        );
        assert_eq!(
            d.b_init.expose(),
            &expand::<32>(&rk0, LABEL_SESSION_BRAID_INIT.as_bytes())
        );
        assert_eq!(d.th, th);
    }
}

#[test]
fn swapping_two_components_changes_the_root() {
    let f = fixture();
    let (fp_i, fp_r, th) = ([0xF1u8; 32], [0xF2u8; 32], [0x7Du8; 32]);
    let d = derive::derive(Mode::Sas, &fp_i, &fp_r, &th, &inputs(&f, false)).unwrap();
    // Swap the two static components' secrets: a different S_0.
    let mut swapped = inputs(&f, false);
    swapped.ss_s_r = &f.ss[1];
    swapped.ss_s_i = &f.ss[0];
    let d2 = derive::derive(Mode::Sas, &fp_i, &fp_r, &th, &swapped).unwrap();
    assert_ne!(d.s_0, d2.s_0);
    // Swap the fingerprints: different.
    let d3 = derive::derive(Mode::Sas, &fp_r, &fp_i, &th, &inputs(&f, false)).unwrap();
    assert_ne!(d.s_0, d3.s_0);
    // Mode is bound (ctx): optical with os differs from sas without.
    let d4 = derive::derive(Mode::Optical, &fp_i, &fp_r, &th, &inputs(&f, true)).unwrap();
    assert_ne!(d.s_0, d4.s_0);
}

#[test]
fn mode_and_os_must_agree() {
    let f = fixture();
    let (fp_i, fp_r, th) = ([1u8; 32], [2u8; 32], [3u8; 32]);
    assert!(derive::derive(Mode::Optical, &fp_i, &fp_r, &th, &inputs(&f, false)).is_err());
    assert!(derive::derive(Mode::Sas, &fp_i, &fp_r, &th, &inputs(&f, true)).is_err());
}

#[test]
fn confirmation_labels_differ_by_role() {
    let f = fixture();
    let d = derive::derive(
        Mode::Optical,
        &[1; 32],
        &[2; 32],
        &[3; 32],
        &inputs(&f, true),
    )
    .unwrap();
    assert_ne!(d.conf_i, d.conf_r);
    assert_ne!(LABEL_PAIR_CONFIRM_I, LABEL_PAIR_CONFIRM_R);
    assert!(derive::conf_matches(&d.conf_r, d.conf_r.expose()));
    assert!(
        !derive::conf_matches(&d.conf_r, d.conf_i.expose()),
        "a reflected code fails"
    );
}
