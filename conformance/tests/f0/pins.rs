//! F0 units: pins of kept code (plan 2026-11-21, 1.9 kept list, 4.1
//! "Pins"). Each output is recomputed in the test from primitives and from
//! the specification text, never from the code under test. These pass from
//! Stage B on.

use cairn_conformance::record_bounds::braid_info_suffixes;
use cairn_conformance::spec;
use cairn_core::{
    combine, epoch_keys, kdf_ok, resync_entry, step, Authenticator, Component, Entry, Plain,
};
use cairn_primitives::{hkdf_expand_sha256, hkdf_extract_sha256, hmac_sha256, x25519, SecretBytes};

use crate::support::*;

const SPEC: &str = include_str!("../../../docs/spec/cairn-wire-v0.3.md");

/// The §9.1 block from `S_(c+1)  = Combine(` to the last `RSK_r2i,c` line.
fn section_9_1() -> &'static str {
    let start = SPEC.find("S_(c+1)  = Combine(").expect("§9.1 Combine");
    let end = start + SPEC[start..].find("```").expect("end of the §9.1 block");
    &SPEC[start..end]
}

/// The `Expand(S_c, "label", 32)` lines of §9.1, in order: name, label.
fn expand_lines() -> Vec<(String, String)> {
    let out: Vec<(String, String)> = section_9_1()
        .lines()
        .filter(|l| l.contains("= Expand(S_c, \""))
        .map(|l| {
            let name = l.split('=').next().unwrap().trim().to_string();
            let label = l.split('"').nth(1).unwrap().to_string();
            (name, label)
        })
        .collect();
    assert_eq!(
        out.len(),
        5,
        "five Expand lines (lines 714 to 718): {out:?}"
    );
    for (_, label) in &out {
        assert!(spec::labels().contains(label), "{label} is in the registry");
    }
    out
}

/// Label, suite byte and component names of the §9.1 `Combine`.
fn step_combine() -> (String, u8, Vec<String>) {
    let block = section_9_1();
    let first = block.lines().next().unwrap();
    let label = first.split('"').nth(1).unwrap().to_string();
    assert!(
        spec::labels().contains(&label),
        "{label} is in the registry"
    );
    let suite_text = first.split(", ").nth(1).unwrap();
    let suite = u8::from_str_radix(suite_text.trim_start_matches("0x"), 16).unwrap();
    let names: Vec<String> = block
        .lines()
        .filter_map(|l| l.split("(\"").nth(1))
        .filter_map(|rest| rest.split('"').next())
        .filter(|n| !n.starts_with("cairn/"))
        .map(str::to_string)
        .collect();
    assert_eq!(names.len(), 3, "three components: {names:?}");
    (label, suite, names)
}

fn expand32(key: &[u8; 32], label: &str) -> [u8; 32] {
    expand(key, label.as_bytes())
}

/// Unit `f0-pin-epoch-keys`.
pub fn f0_pin_epoch_keys() {
    let s = marker32("epoch secret");
    let keys = epoch_keys(SecretBytes::new(s)).unwrap();
    let got = [
        ("RK_c", keys.rk.expose()),
        ("CK_i2r,c", keys.ck_i2r.expose()),
        ("CK_r2i,c", keys.ck_r2i.expose()),
        ("RSK_i2r,c", keys.rsk_i2r.expose()),
        ("RSK_r2i,c", keys.rsk_r2i.expose()),
    ];
    let lines = expand_lines();
    for ((name, out), (spec_name, label)) in got.iter().zip(&lines) {
        assert_eq!(*name, spec_name, "the order of lines 714 to 718");
        assert_eq!(*out, &expand32(&s, label), "{name}");
    }
}

fn marker32(name: &str) -> [u8; 32] {
    cairn_primitives::hash::sha256(&[b"f0 pin ", name.as_bytes()])
}

/// `S_(c+1)` as the test computes it from `combine` (§9.1).
#[allow(clippy::too_many_arguments)]
fn own_step(
    rk: &[u8; 32],
    dh: &[u8; 32],
    x_next: &[u8; 32],
    x_c: &[u8; 32],
    absorbed: Option<(&[u8; 32], u64)>,
    next_epoch: u32,
) -> [u8; 32] {
    let (label, suite, names) = step_combine();
    let e_abs = absorbed.map(|(_, e)| e).unwrap_or(0);
    let mut ctx = next_epoch.to_be_bytes().to_vec();
    ctx.extend_from_slice(&e_abs.to_be_bytes());
    let mut parts = vec![
        Component {
            name: &names[0],
            ss: rk,
            ct: b"",
            pk: b"",
        },
        Component {
            name: &names[1],
            ss: dh,
            ct: x_next,
            pk: x_c,
        },
    ];
    if let Some((key, _)) = absorbed {
        parts.push(Component {
            name: &names[2],
            ss: key,
            ct: b"",
            pk: b"",
        });
    }
    *combine(&label, suite, &fp(1), &fp(2), &TH, &ctx, &parts)
        .unwrap()
        .expose()
}

/// Unit `f0-pin-step`.
pub fn f0_pin_step() {
    let rk = marker32("rk");
    let dh = marker32("dh");
    let (x_next, x_c) = (marker32("x next"), marker32("x c"));
    let key = marker32("braid key");
    for (c, absorbed) in [(0u32, None), (6, Some((&key, 5u64)))] {
        let got = step(
            SecretBytes::new(rk),
            &SecretBytes::new(dh),
            &x_next,
            &x_c,
            absorbed
                .map(|(k, e)| (SecretBytes::new(*k), e))
                .as_ref()
                .map(|(k, e)| (k, *e)),
            &fp(1),
            &fp(2),
            &TH,
            c + 1,
        )
        .unwrap();
        let want = own_step(&rk, &dh, &x_next, &x_c, absorbed, c + 1);
        assert_eq!(
            got.expose(),
            &want,
            "c = {c}, absorb = {}",
            absorbed.is_some()
        );
    }
}

/// Unit `f0-pin-three-steps`: the M4 reviewer's `e12` chain (three steps,
/// absorption at step 2) through `step` and `epoch_keys` on both sides.
pub fn f0_pin_three_steps() {
    let mut r = rng(3);
    let s0 = [9u8; 32];
    let (x0, x0_pub) = x25519::keygen(&mut r).unwrap();
    let rk0 = expand32(&s0, &expand_lines()[0].1);
    let (mut rk_p, mut rk_q) = (rk0, rk0);
    // The proposer of step n is I for odd n (line 701, c = n - 1 even).
    let mut secrets = vec![x0];
    let mut publics = vec![x0_pub];
    let mut seen: Vec<[u8; 32]> = Vec::new();
    for n in 1..=3u32 {
        let (x_next, x_next_pub) = x25519::keygen(&mut r).unwrap();
        let x_c_pub = publics[(n - 1) as usize];
        let dh_proposer = x25519::dh(&x_next, &x_c_pub).unwrap();
        let dh_receiver = x25519::dh(&secrets[(n - 1) as usize], &x_next_pub).unwrap();
        assert_eq!(
            dh_proposer.expose(),
            dh_receiver.expose(),
            "step {n}: X25519 agrees"
        );
        let key = SecretBytes::new([0x77; 32]);
        let absorbed = (n == 2).then_some((&key, 1u64));
        let s_p = step(
            SecretBytes::new(rk_p),
            &dh_proposer,
            &x_next_pub,
            &x_c_pub,
            absorbed,
            &fp(1),
            &fp(2),
            &TH,
            n,
        )
        .unwrap();
        let s_q = step(
            SecretBytes::new(rk_q),
            &dh_receiver,
            &x_next_pub,
            &x_c_pub,
            absorbed,
            &fp(1),
            &fp(2),
            &TH,
            n,
        )
        .unwrap();
        assert_eq!(
            s_p.expose(),
            s_q.expose(),
            "step {n}: equal S_{n} on both sides"
        );
        let own = own_step(
            &rk_p,
            dh_proposer.expose(),
            &x_next_pub,
            &x_c_pub,
            absorbed.map(|(k, e)| (k.expose(), e)),
            n,
        );
        assert_eq!(s_p.expose(), &own, "step {n}: the test's own computation");
        let kp = epoch_keys(SecretBytes::new(*s_p.expose())).unwrap();
        let kq = epoch_keys(SecretBytes::new(*s_q.expose())).unwrap();
        for (a, b) in [
            (&kp.rk, &kq.rk),
            (&kp.ck_i2r, &kq.ck_i2r),
            (&kp.ck_r2i, &kq.ck_r2i),
            (&kp.rsk_i2r, &kq.rsk_i2r),
            (&kp.rsk_r2i, &kq.rsk_r2i),
        ] {
            assert_eq!(a.expose(), b.expose(), "step {n}: epoch keys agree");
        }
        assert!(!seen.contains(kp.rk.expose()), "step {n}: root key repeats");
        seen.push(*kp.rk.expose());
        rk_p = *kp.rk.expose();
        rk_q = *kq.rk.expose();
        secrets.push(x_next);
        publics.push(x_next_pub);
    }
}

/// Unit `f0-pin-resync-entry` (line 595). `Entry` does not expose its bytes;
/// the comparison seals one plaintext under each entry.
pub fn f0_pin_resync_entry() {
    let line = SPEC
        .lines()
        .find(|l| l.starts_with("resync_entry(j) = Expand(RSK_d,c, \""))
        .expect("line 595");
    let label = line.split('"').nth(1).unwrap();
    assert!(
        spec::labels().iter().any(|l| l == label),
        "{label} in the registry"
    );
    let rsk = marker32("rsk");
    let plain = Plain::Resync(cairn_core::ResyncFields {
        epoch: 1,
        block: 2,
        ack_epoch: 3,
        ack_block: 4,
        capped: false,
    });
    for j in [1u32, 2, 255, (1 << 19) - 1] {
        let mut info = label.as_bytes().to_vec();
        info.extend_from_slice(&j.to_be_bytes());
        let want: [u8; 48] = expand(&rsk, &info);
        let got = cairn_core::seal_frame(resync_entry(&SecretBytes::new(rsk), j), &plain).unwrap();
        let own = cairn_core::seal_frame(Entry::from_bytes(&want, true), &plain).unwrap();
        assert_eq!(got, own, "j = {j}");
    }
}

/// `PROTOCOL_INFO` (line 97) and the Braid suffixes, in the registry's order.
fn braid_info() -> (Vec<u8>, [Vec<u8>; 4]) {
    let label: Vec<String> = spec::labels()
        .into_iter()
        .filter(|l| l.starts_with("cairn/v1/braid_"))
        .collect();
    assert_eq!(label.len(), 1);
    let s = braid_info_suffixes();
    let names = [
        ":Authenticator Update",
        ":SCKA Key",
        ":ekheader",
        ":ciphertext",
    ];
    // The registry row names the four; the review (m5_braid_review.md line 27)
    // gives their roles in this order.
    assert_eq!(s, names, "the registry's suffixes");
    (
        label[0].clone().into_bytes(),
        s.into_iter()
            .map(String::into_bytes)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap(),
    )
}

/// KDF_AUTH (Braid text §2.2, as `m5_braid_review.md` line 27 states it):
/// HKDF with salt = root key, input = update key, info = PROTOCOL_INFO ||
/// ":Authenticator Update" || u64(epoch); 64 bytes, root key then MAC key.
fn own_kdf_auth(root: &[u8; 32], key: &[u8; 32], epoch: u64) -> ([u8; 32], [u8; 32]) {
    let (info, s) = braid_info();
    let prk = hkdf_extract_sha256(root, key);
    let mut full = info;
    full.extend_from_slice(&s[0]);
    full.extend_from_slice(&epoch.to_be_bytes());
    let mut out = [0u8; 64];
    hkdf_expand_sha256(&prk, &full, &mut out).unwrap();
    (out[..32].try_into().unwrap(), out[32..].try_into().unwrap())
}

/// MacHdr / MacCt: HMAC(mac key, PROTOCOL_INFO || suffix || u64(epoch) || body).
fn own_mac(mac: &[u8; 32], which: usize, epoch: u64, body: &[u8]) -> [u8; 32] {
    let (info, s) = braid_info();
    let mut msg = info;
    msg.extend_from_slice(&s[which]);
    msg.extend_from_slice(&epoch.to_be_bytes());
    msg.extend_from_slice(body);
    hmac_sha256(mac, &msg).unwrap()
}

/// KDF_OK: HKDF with a 32-byte zero salt, input ss, info PROTOCOL_INFO ||
/// ":SCKA Key" || u64(epoch), 32 bytes.
fn own_kdf_ok(ss: &[u8; 32], epoch: u64) -> [u8; 32] {
    let (mut info, s) = braid_info();
    info.extend_from_slice(&s[1]);
    info.extend_from_slice(&epoch.to_be_bytes());
    let prk = hkdf_extract_sha256(&[0u8; 32], ss);
    let mut out = [0u8; 32];
    hkdf_expand_sha256(&prk, &info, &mut out).unwrap();
    out
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Unit `f0-pin-authenticator`.
pub fn f0_pin_authenticator() {
    let b_init = marker32("b init");
    let header = [0xaa; 64];
    let ct = [0xbb; 1088];
    for epoch in [1u64, 2] {
        let auth = Authenticator::init(epoch, &SecretBytes::new(b_init)).unwrap();
        let (root, mac) = own_kdf_auth(&[0u8; 32], &b_init, epoch);
        assert_eq!(
            auth.mac_hdr(epoch, &header).unwrap(),
            own_mac(&mac, 2, epoch, &header),
            "init, MacHdr, e = {epoch}"
        );
        assert_eq!(
            auth.mac_ct(epoch, &ct).unwrap(),
            own_mac(&mac, 3, epoch, &ct),
            "init, MacCt, e = {epoch}"
        );
        let key = marker32("update key");
        let next = auth.updated(epoch, &SecretBytes::new(key)).unwrap();
        let (_, mac2) = own_kdf_auth(&root, &key, epoch);
        assert_eq!(
            next.mac_hdr(epoch, &header).unwrap(),
            own_mac(&mac2, 2, epoch, &header),
            "updated, e = {epoch}"
        );
        assert_eq!(
            auth.mac_hdr(epoch, &header).unwrap(),
            own_mac(&mac, 2, epoch, &header),
            "updated leaves self unchanged"
        );
        let mut moved = Authenticator::init(epoch, &SecretBytes::new(b_init)).unwrap();
        moved.update(epoch, &SecretBytes::new(key)).unwrap();
        assert_eq!(
            moved.mac_ct(epoch, &ct).unwrap(),
            own_mac(&mac2, 3, epoch, &ct),
            "update, e = {epoch}"
        );
    }
    // The M5 reviewer's e19 inputs, and the prefixes of its independent
    // Python values (stages/03_verify/output/m5_braid_review.md line 27,
    // SHA-256 2a4082231ec2aac6d102ef11538ea26132c8b9b7e8faca4952ff1fb1d2b92a19).
    let mut auth = Authenticator::init(1, &SecretBytes::new([0x11; 32])).unwrap();
    assert!(
        hex(&auth.mac_hdr(1, &header).unwrap()).starts_with("513a57d6"),
        "HDR1"
    );
    assert!(
        hex(&auth.mac_ct(1, &ct).unwrap()).starts_with("3d7d5b2c"),
        "CT1"
    );
    let k = kdf_ok(&SecretBytes::new([9; 32]), 0x0102_0304_0506_0708).unwrap();
    assert!(hex(k.expose()).starts_with("5d8084ec"), "OK");
    auth.update(0x0102_0304_0506_0708, &k).unwrap();
    assert!(
        hex(&auth.mac_hdr(2, &header).unwrap()).starts_with("5768fd87"),
        "HDR2"
    );
}

/// Unit `f0-pin-kdf-ok`.
pub fn f0_pin_kdf_ok() {
    let ss = marker32("shared secret");
    for epoch in [1u64, 2, u64::MAX] {
        let got = kdf_ok(&SecretBytes::new(ss), epoch).unwrap();
        assert_eq!(got.expose(), &own_kdf_ok(&ss, epoch), "e = {epoch}");
    }
}
