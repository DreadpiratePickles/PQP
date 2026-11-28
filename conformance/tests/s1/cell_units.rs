//! Units of the cell envelope (draft section 3, ruling R7-C10). Known answers
//! come from `cairn-mailbox/tests/vectors/cell_vectors.txt`; the other units
//! compare the crate with an independent construction (`support::Indep`) and
//! attack each E-row at its boundary.
#![allow(clippy::too_many_lines)]

use cairn_mailbox::{
    cell_digest, open_cell, recv_verifier, seal_cell, send_verifier, CellKeys, OpenError,
    QueueShape, SealError,
};
use cairn_primitives::SecretBytes;

use crate::support::*;

fn secret(bytes: &[u8]) -> SecretBytes<32> {
    SecretBytes::new(arr(bytes))
}

fn keys(ikm: &[u8]) -> CellKeys {
    CellKeys::derive(&secret(ikm)).expect("CellKeys::derive")
}

fn shape(send_id: &[u8], cell_len: usize) -> QueueShape {
    QueueShape {
        send_id: arr(send_id),
        cell_len: cell_len as u16,
    }
}

/// A standard queue for the attack units: (keys, independent values, shape).
fn queue(n: u8, cell_len: usize) -> (CellKeys, Indep, QueueShape) {
    let ikm = pattern(n, 32);
    (
        keys(&ikm),
        Indep::new(arr(&ikm)),
        shape(&pattern(n.wrapping_add(0x20), 16), cell_len),
    )
}

fn flip(cell: &[u8], at: usize, mask: u8) -> Vec<u8> {
    let mut out = cell.to_vec();
    out[at] ^= mask;
    out
}

pub fn s1_cell_derivations_known_answers() {
    check_vectors_header();
    let v = Vectors::read();
    let sections = v.of("derive");
    assert!(sections.len() >= 2, "two derivation vectors");
    for s in sections {
        let k = keys(&s.bytes("ikm"));
        assert_eq!(
            k.send_cap().expose().to_vec(),
            s.bytes("send_cap"),
            "{}",
            s.name
        );
        assert_eq!(k.k_env().expose().to_vec(), s.bytes("k_env"), "{}", s.name);
        assert_eq!(
            k.k_nonce().expose().to_vec(),
            s.bytes("k_nonce"),
            "{}",
            s.name
        );
        assert_eq!(
            send_verifier(k.send_cap()).to_vec(),
            s.bytes("send_verifier"),
            "{}",
            s.name
        );
        assert_eq!(
            recv_verifier(&secret(&s.bytes("recv_cap"))).to_vec(),
            s.bytes("recv_verifier"),
            "{}",
            s.name
        );
    }
}

pub fn s1_cell_derivations_use_the_ruling_labels() {
    // The six labels of R7-C10 item 1: distinct, and none a prefix of another
    // (item 2; v0.3 line 69's rule).
    let l = labels();
    let all = [
        &l.send_cap,
        &l.envelope,
        &l.cell_nonce,
        &l.send_verifier,
        &l.recv_verifier,
        &l.cell_aad,
    ];
    for (i, a) in all.iter().enumerate() {
        for (j, b) in all.iter().enumerate() {
            if i != j {
                assert!(!b.starts_with(a.as_str()), "{a} is a prefix of {b}");
            }
        }
    }
    // The crate derives with exactly those labels: an independent Expand and
    // SHA-256 give what `CellKeys` gives, for several inputs.
    for n in [0u8, 1, 0x33, 0x99, 0xFE] {
        let ikm = pattern(n, 32);
        let ind = Indep::new(arr(&ikm));
        let k = keys(&ikm);
        assert_eq!(k.send_cap().expose(), &ind.send_cap);
        assert_eq!(k.k_env().expose(), &ind.k_env);
        assert_eq!(k.k_nonce().expose(), &ind.k_nonce);
        assert_eq!(send_verifier(k.send_cap()), ind.send_verifier());
        let recv_cap: [u8; 32] = arr(&pattern(n ^ 0x5A, 32));
        assert_eq!(
            recv_verifier(&SecretBytes::new(recv_cap)),
            ind.recv_verifier_of(&recv_cap)
        );
    }
}

pub fn s1_cell_known_answers_at_212_and_a_larger_length() {
    check_vectors_header();
    let w = Wire::read();
    let v = Vectors::read();
    let nonce_len: usize = v.header["size nonce_len"].parse().unwrap();
    let tag_len: usize = v.header["size tag_len"].parse().unwrap();
    let mut lens = std::collections::BTreeMap::<usize, Vec<usize>>::new();
    for s in v.of("cell") {
        let cell_len = s.num("cell_len");
        let (frame, cell) = (s.bytes("frame"), s.bytes("cell"));
        assert_eq!(cell.len(), cell_len, "{}", s.name);
        let k = keys(&s.bytes("ikm"));
        let sh = shape(&s.bytes("send_id"), cell_len);
        assert_eq!(
            seal_cell(&k, &sh, &frame).expect("seal"),
            cell,
            "{}: whole cell",
            s.name
        );
        assert_eq!(
            open_cell(&k, &sh, &cell).expect("open"),
            frame,
            "{}: opens to the frame",
            s.name
        );
        assert_eq!(
            cell[..nonce_len].to_vec(),
            s.bytes("nonce"),
            "{}: nonce",
            s.name
        );
        assert_eq!(
            cell[nonce_len..cell_len - tag_len].to_vec(),
            s.bytes("ciphertext"),
            "{}",
            s.name
        );
        assert_eq!(
            cell[cell_len - tag_len..].to_vec(),
            s.bytes("tag"),
            "{}",
            s.name
        );
        assert_eq!(
            cell_digest(&cell).to_vec(),
            s.bytes("digest"),
            "{}: digest",
            s.name
        );
        lens.entry(cell_len).or_default().push(frame.len());
    }
    assert!(
        lens.contains_key(&w.min_cell_len),
        "vectors at the smallest cell_len"
    );
    assert!(
        lens.keys().any(|l| *l > w.min_cell_len),
        "vectors at a larger cell_len"
    );
    for (cell_len, frames) in lens {
        assert!(
            frames.contains(&w.min_frame),
            "{cell_len}: a minimum-length frame"
        );
        assert!(
            frames.contains(&(cell_len - w.cell_overhead)),
            "{cell_len}: a maximum-length frame"
        );
        assert!(frames.len() >= 3, "{cell_len}: a middle frame too");
    }
}

/// The crate's cell equals the independently forged one for every frame length.
pub fn s1_cell_matches_the_independent_construction() {
    let w = Wire::read();
    for cell_len in [w.min_cell_len, w.min_cell_len + 1, 300, 512] {
        let (k, ind, sh) = queue(7, cell_len);
        for len in w.min_frame..=cell_len - w.cell_overhead {
            let f = frame(len as u16, len);
            let got = seal_cell(&k, &sh, &f)
                .unwrap_or_else(|e| panic!("seal {len} at {cell_len}: {e:?}"));
            assert_eq!(
                got,
                ind.cell(&sh.send_id, cell_len, &f),
                "frame {len} at cell_len {cell_len}"
            );
        }
    }
}

pub fn s1_cell_round_trip_at_every_frame_length() {
    let w = Wire::read();
    for cell_len in [w.min_cell_len, 512] {
        let (k, _, sh) = queue(9, cell_len);
        for len in w.min_frame..=cell_len - w.cell_overhead {
            let f = frame(1000 + len as u16, len);
            let cell = seal_cell(&k, &sh, &f).expect("seal");
            assert_eq!(cell.len(), cell_len);
            assert_eq!(
                open_cell(&k, &sh, &cell).expect("open"),
                f,
                "frame {len} at {cell_len}"
            );
        }
    }
}

/// E-01 (draft 3.3, 8.2): length first, before any AEAD work.
pub fn s1_cell_e01_wrong_length() {
    let w = Wire::read();
    let cell_len = w.min_cell_len;
    let (k, _, sh) = queue(3, cell_len);
    let good = seal_cell(&k, &sh, &frame(1, 40)).expect("seal");
    let mut cases: Vec<Vec<u8>> = vec![
        Vec::new(),
        vec![0],
        pattern(5, w.cell_overhead - 1),
        pattern(5, cell_len - 1),
        pattern(5, cell_len + 1),
        pattern(5, 2 * cell_len),
        good[..cell_len - 1].to_vec(),
    ];
    let mut longer = good.clone();
    longer.push(0);
    cases.push(longer);
    let mut doubled = good.clone();
    doubled.extend_from_slice(&good);
    cases.push(doubled);
    for cell in cases {
        assert_eq!(
            open_cell(&k, &sh, &cell),
            Err(OpenError::E01),
            "length {}",
            cell.len()
        );
    }
    // A cell of another queue's longer cell_len is E-01 under this queue's shape.
    let (k2, _, sh2) = queue(3, 512);
    let other = seal_cell(&k2, &sh2, &frame(2, 40)).expect("seal");
    assert_eq!(open_cell(&k, &sh, &other), Err(OpenError::E01));
}

/// E-02: every byte position, two different flips, at two cell lengths.
pub fn s1_cell_e02_every_byte_position_flipped() {
    let w = Wire::read();
    for cell_len in [w.min_cell_len, 512] {
        let (k, _, sh) = queue(4, cell_len);
        let f = frame(77, (w.min_frame + cell_len - w.cell_overhead) / 2);
        let cell = seal_cell(&k, &sh, &f).expect("seal");
        assert_eq!(open_cell(&k, &sh, &cell).expect("opens untouched"), f);
        for at in 0..cell_len {
            for mask in [0x01, 0x80] {
                assert_eq!(
                    open_cell(&k, &sh, &flip(&cell, at, mask)),
                    Err(OpenError::E02),
                    "byte {at} xor {mask:#04x} at cell_len {cell_len}"
                );
            }
        }
    }
}

pub fn s1_cell_e02_other_send_id_cell_len_or_secret() {
    let w = Wire::read();
    let cell_len = w.min_cell_len;
    let (k, ind, sh) = queue(5, cell_len);
    let f = frame(5, 60);
    // Sealed under another send_id: the AAD differs.
    for at in 0..sh.send_id.len() {
        let mut other = sh;
        other.send_id[at] ^= 0x01;
        let cell = seal_cell(&k, &other, &f).expect("seal");
        assert_eq!(
            open_cell(&k, &sh, &cell),
            Err(OpenError::E02),
            "send_id byte {at}"
        );
    }
    // Sealed under another cell_len in the AAD, same total length (forged).
    for wrong in [cell_len as u16 + 1, cell_len as u16 - 1, 0, u16::MAX] {
        let cell = ind.forge(
            cell_len,
            wrong,
            &sh.send_id,
            ind.nonce_for(&f),
            &plain(f.len() as u16, &f, cell_len - 28),
        );
        assert_eq!(
            open_cell(&k, &sh, &cell),
            Err(OpenError::E02),
            "AAD cell_len {wrong}"
        );
    }
    // The honest forge opens: the forging helper itself is right.
    let honest = ind.cell(&sh.send_id, cell_len, &f);
    assert_eq!(open_cell(&k, &sh, &honest), Ok(f.clone()));
    // Another queue_secret.
    let (k2, _, _) = queue(6, cell_len);
    assert_eq!(open_cell(&k2, &sh, &honest), Err(OpenError::E02));
}

/// E-03, frame_len below the minimum, under a valid AEAD.
pub fn s1_cell_e03_frame_len_below_the_minimum() {
    let w = Wire::read();
    for cell_len in [w.min_cell_len, 512] {
        let (k, ind, sh) = queue(8, cell_len);
        let body = cell_len - 28;
        for field in [0u16, 1, 2, (w.min_frame - 1) as u16] {
            // The real frame is `field` bytes long, so the cell is otherwise well formed.
            let f = frame(3, field.max(2) as usize);
            let f = &f[..field as usize];
            let cell = ind.forge(
                cell_len,
                cell_len as u16,
                &sh.send_id,
                ind.nonce_for(f),
                &plain(field, f, body),
            );
            assert_eq!(
                open_cell(&k, &sh, &cell),
                Err(OpenError::E03),
                "frame_len {field} at {cell_len}"
            );
        }
    }
}

/// E-03, frame_len above `cell_len - 30`, under a valid AEAD.
pub fn s1_cell_e03_frame_len_above_the_maximum() {
    let w = Wire::read();
    for cell_len in [w.min_cell_len, 512] {
        let (k, ind, sh) = queue(10, cell_len);
        let body = cell_len - 28;
        let max = cell_len - w.cell_overhead;
        let f = frame(4, max);
        for field in [
            (max + 1) as u16,
            (body - 1) as u16,
            body as u16,
            (body + 1) as u16,
            u16::MAX,
        ] {
            let cell = ind.forge(
                cell_len,
                cell_len as u16,
                &sh.send_id,
                ind.nonce_for(&f),
                &plain(field, &f, body),
            );
            assert_eq!(
                open_cell(&k, &sh, &cell),
                Err(OpenError::E03),
                "frame_len {field} at {cell_len}"
            );
        }
        // The maximum itself opens.
        let cell = ind.forge(
            cell_len,
            cell_len as u16,
            &sh.send_id,
            ind.nonce_for(&f),
            &plain(max as u16, &f, body),
        );
        assert_eq!(open_cell(&k, &sh, &cell), Ok(f));
    }
}

/// E-03, a padding byte that is not zero: every padding position in turn.
pub fn s1_cell_e03_a_nonzero_padding_byte() {
    let w = Wire::read();
    for (cell_len, frame_len) in [
        (w.min_cell_len, w.min_frame),
        (w.min_cell_len, 100),
        (512, 200),
    ] {
        let (k, ind, sh) = queue(11, cell_len);
        let body = cell_len - 28;
        let f = frame(5, frame_len);
        let honest = plain(frame_len as u16, &f, body);
        for at in 2 + frame_len..body {
            let mut dirty = honest.clone();
            dirty[at] = 1;
            let cell = ind.forge(
                cell_len,
                cell_len as u16,
                &sh.send_id,
                ind.nonce_for(&f),
                &dirty,
            );
            assert_eq!(
                open_cell(&k, &sh, &cell),
                Err(OpenError::E03),
                "padding byte {at} at {cell_len}/{frame_len}"
            );
        }
        // A frame that leaves one padding byte, with that byte dirty.
        let almost = body - 2 - 1;
        let f2 = frame(6, almost);
        let mut dirty = plain(almost as u16, &f2, body);
        *dirty.last_mut().unwrap() = 0xFF;
        let cell = ind.forge(
            cell_len,
            cell_len as u16,
            &sh.send_id,
            ind.nonce_for(&f2),
            &dirty,
        );
        assert_eq!(open_cell(&k, &sh, &cell), Err(OpenError::E03));
    }
}

/// Order of the checks (draft 3.3): length, then AEAD, then the plaintext.
pub fn s1_cell_open_checks_in_order() {
    let w = Wire::read();
    let cell_len = w.min_cell_len;
    let (k, ind, sh) = queue(12, cell_len);
    let body = cell_len - 28;
    let f = frame(8, 50);
    // Wrong length and garbage: E-01.
    assert_eq!(
        open_cell(&k, &sh, &pattern(1, cell_len + 3)),
        Err(OpenError::E01)
    );
    // Right length, AEAD fails (wrong AAD) and the plaintext is also bad: E-02, not E-03.
    let mut dirty = plain(f.len() as u16, &f, body);
    *dirty.last_mut().unwrap() = 1;
    let cell = ind.forge(
        cell_len,
        cell_len as u16 + 1,
        &sh.send_id,
        ind.nonce_for(&f),
        &dirty,
    );
    assert_eq!(open_cell(&k, &sh, &cell), Err(OpenError::E02));
    // Right length, AEAD valid, plaintext bad: E-03.
    let cell = ind.forge(
        cell_len,
        cell_len as u16,
        &sh.send_id,
        ind.nonce_for(&f),
        &dirty,
    );
    assert_eq!(open_cell(&k, &sh, &cell), Err(OpenError::E03));
    // frame_len out of range wins over a dirty pad only as the same row; both are E-03.
    let cell = ind.forge(
        cell_len,
        cell_len as u16,
        &sh.send_id,
        ind.nonce_for(&f),
        &plain(u16::MAX, &f, body),
    );
    assert_eq!(open_cell(&k, &sh, &cell), Err(OpenError::E03));
}

/// Decision for the controller: draft 3.3 lists three open failures and the nonce
/// derivation is not among them, so a cell whose nonce is not `HMAC(k_nonce, LP(frame))`
/// still opens when everything listed holds.
pub fn s1_cell_open_does_not_recheck_the_nonce() {
    let w = Wire::read();
    let cell_len = w.min_cell_len;
    let (k, ind, sh) = queue(13, cell_len);
    let f = frame(9, 70);
    let nonce: [u8; 12] = arr(&pattern(0xC3, 12));
    assert_ne!(nonce, ind.nonce_for(&f));
    let cell = ind.forge(
        cell_len,
        cell_len as u16,
        &sh.send_id,
        nonce,
        &plain(f.len() as u16, &f, cell_len - 28),
    );
    assert_eq!(open_cell(&k, &sh, &cell), Ok(f));
}

pub fn s1_cell_is_deterministic() {
    let w = Wire::read();
    let cell_len = w.min_cell_len;
    let (k, _, sh) = queue(14, cell_len);
    let f = frame(10, 90);
    let a = seal_cell(&k, &sh, &f).expect("seal");
    assert_eq!(
        a,
        seal_cell(&k, &sh, &f).expect("seal"),
        "same frame, same queue"
    );
    // Keys derived again from the same secret: the same cell.
    let k2 = keys(&pattern(14, 32));
    assert_eq!(a, seal_cell(&k2, &sh, &f).expect("seal"));
    // A different frame (one bit, at several positions): a different cell and nonce.
    for at in [0, 1, 40, 89] {
        let mut g = f.clone();
        g[at] ^= 1;
        let b = seal_cell(&k, &sh, &g).expect("seal");
        assert_ne!(a, b, "bit at {at}");
        assert_ne!(
            a[..12],
            b[..12],
            "the nonce depends on the frame (bit at {at})"
        );
    }
    // A different frame length with the same prefix: a different cell.
    let longer = [f.clone(), vec![0]].concat();
    assert_ne!(a, seal_cell(&k, &sh, &longer).expect("seal"));
    // A different queue_secret, and a different send_id: a different cell.
    let (k3, _, _) = queue(15, cell_len);
    assert_ne!(a, seal_cell(&k3, &sh, &f).expect("seal"));
    let mut other = sh;
    other.send_id[0] ^= 1;
    assert_ne!(a, seal_cell(&k, &other, &f).expect("seal"));
}

/// R7-C10 item 5 and S1D-1: nothing outside the AAD (`send_id`, `cell_len`) binds a
/// cell. The API takes keys and a shape and nothing else, so a queue announced
/// again at another generation (keys derived anew from the same secret) opens
/// every cell sealed before.
pub fn s1_cell_of_one_queue_opens_whatever_announced_it() {
    let w = Wire::read();
    let cell_len = w.min_cell_len;
    let (k1, ind, sh) = queue(16, cell_len);
    let cells: Vec<(Vec<u8>, Vec<u8>)> = (0..4u16)
        .map(|n| {
            let f = frame(200 + n, 30 + 20 * n as usize);
            (f.clone(), seal_cell(&k1, &sh, &f).expect("seal"))
        })
        .collect();
    for generation in 0..3 {
        let announced_again = keys(&pattern(16, 32));
        let same_shape = shape(&sh.send_id, cell_len);
        for (f, cell) in &cells {
            assert_eq!(
                open_cell(&announced_again, &same_shape, cell).as_ref(),
                Ok(f),
                "announcement {generation}"
            );
        }
    }
    // A cell made by the independent construction (which has no generation input) opens too.
    let f = frame(300, 33);
    assert_eq!(
        open_cell(&k1, &sh, &ind.cell(&sh.send_id, cell_len, &f)),
        Ok(f)
    );
}

/// R7-C10 item 1 and 3: two verifier domains, so one value never serves as both.
pub fn s1_cell_verifiers_are_separate_domains() {
    for n in [0u8, 1, 17, 99, 255] {
        let x = secret(&pattern(n, 32));
        let (s, r) = (send_verifier(&x), recv_verifier(&x));
        assert_ne!(s, r, "send and receive verifier of the same value ({n})");
        assert_ne!(
            s,
            sha(&[x.expose()]),
            "the send verifier is domain separated ({n})"
        );
        assert_ne!(
            r,
            sha(&[x.expose()]),
            "the receive verifier is domain separated ({n})"
        );
    }
    let (_, ind, _) = queue(20, 212);
    let cap = ind.send_cap;
    assert_ne!(send_verifier(&secret(&cap)), recv_verifier(&secret(&cap)));
}

pub fn s1_cell_seal_refuses_what_it_must_not_put() {
    let w = Wire::read();
    let cell_len = w.min_cell_len;
    let (k, _, sh) = queue(21, cell_len);
    let max = cell_len - w.cell_overhead;
    // Frame length: too short and too long (draft 3.2, 3.3).
    for len in [0, 1, w.min_frame - 1, max + 1, max + 2, 4 * cell_len] {
        let f = frame(1, len.max(2));
        assert_eq!(
            seal_cell(&k, &sh, &f[..len]),
            Err(SealError::FrameLen),
            "frame of {len} bytes"
        );
    }
    // The boundaries themselves seal.
    for len in [w.min_frame, max] {
        assert!(
            seal_cell(&k, &sh, &frame(1, len)).is_ok(),
            "frame of {len} bytes"
        );
    }
    // cell_len below the smallest (draft 2.4): refused, even for a frame that would fit.
    for bad in [0usize, 1, w.cell_overhead, w.min_cell_len - 1] {
        let sh = shape(&sh.send_id, bad);
        assert_eq!(
            seal_cell(&k, &sh, &frame(1, w.min_frame)),
            Err(SealError::CellLen),
            "cell_len {bad}"
        );
    }
}

pub fn s1_cell_digest_is_sha256_of_the_cell() {
    for len in [0usize, 1, 212, 512] {
        let cell = pattern(len as u8, len);
        assert_eq!(cell_digest(&cell), digest_of(&cell), "length {len}");
    }
}

/// The vector file's header must agree with the ruling and the draft it was made from;
/// a changed label or size makes the known-answer units fail until the vectors are
/// regenerated. Called at the start of both of them.
fn check_vectors_header() {
    let w = Wire::read();
    let v = Vectors::read();
    let l = labels();
    for (short, label) in [
        ("send-cap", &l.send_cap),
        ("envelope", &l.envelope),
        ("cell-nonce", &l.cell_nonce),
        ("send-verifier", &l.send_verifier),
        ("recv-verifier", &l.recv_verifier),
        ("cell-aad", &l.cell_aad),
    ] {
        assert_eq!(&v.header[&format!("label {short}")], label, "label {short}");
    }
    let size = |n: &str| -> usize { v.header[&format!("size {n}")].parse().unwrap() };
    assert_eq!(size("overhead"), w.cell_overhead);
    assert_eq!(size("min_cell_len"), w.min_cell_len);
    assert_eq!(size("min_frame_len"), w.min_frame);
    assert_eq!(size("send_id_len"), w.id_len);
    assert_eq!(size("key_len"), w.cap_len);
    assert_eq!(
        size("nonce_len") + size("tag_len") + size("len_field"),
        w.cell_overhead
    );
    // The generator's own record of what it checked and with what.
    let selfcheck = &v.header["selfcheck"];
    let (a, rest) = selfcheck.split_once(" of ").expect("selfcheck line");
    let b = rest.split(' ').next().unwrap();
    assert_eq!(a, b, "all AES-256-GCM-SIV reference cases reproduced");
    assert!(a.parse::<usize>().unwrap() > 0);
    assert!(
        v.header["openssl_version"].len() > 3,
        "the library's version string is recorded"
    );
    assert_eq!(v.header["libcrypto_sha256"].len(), 64);
    assert_eq!(
        v.of("cell").len(),
        6,
        "three frame lengths at two cell lengths"
    );
}
