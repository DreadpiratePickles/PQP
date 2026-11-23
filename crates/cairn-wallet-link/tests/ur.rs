//! QR/UR adapter tests: every vector of BCR-2020-005, BCR-2020-012,
//! BCR-2024-001 and the URKit tests (all read from `tests/vectors/ur_bcr.txt`,
//! extracted mechanically from the sources it names), round trips under loss,
//! reordering and duplication, malformed input, and fuzzing: no panic, memory
//! within [`MAX_DECODER_BYTES`].

mod support;

use cairn_wallet_link::adapters::ur::bytewords::{self, crc32, Style};
use cairn_wallet_link::adapters::ur::fountain::{
    find_nominal_fragment_len, partition_message, shuffled, DegreeChooser, FountainDecoder,
    FountainEncoder, FragmentChooser, Part, Sampler, Xoshiro256,
};
use cairn_wallet_link::adapters::ur::{
    Progress, UrDecoder, UrEncoder, UrError, MAX_DECODER_BYTES, MAX_MESSAGE, MAX_PART_CHARS,
    MAX_PAYLOAD, TYPE_FRAME, TYPE_PIECE,
};
use proptest::prelude::*;
use sha2::{Digest, Sha256};
use support::{hex, XorShift};

const VECTORS: &str = include_str!("vectors/ur_bcr.txt");

fn all(key: &str) -> Vec<&'static str> {
    VECTORS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t'))
        .filter(|(k, _)| *k == key)
        .map(|(_, v)| v)
        .collect()
}

fn one(key: &str) -> &'static str {
    let v = all(key);
    assert_eq!(v.len(), 1, "vector {key}");
    v[0]
}

fn nums(key: &str) -> Vec<u64> {
    one(key).split(',').map(|x| x.parse().unwrap()).collect()
}

fn sets(key: &str) -> Vec<Vec<usize>> {
    one(key)
        .split(';')
        .map(|s| s.split(',').map(|x| x.parse().unwrap()).collect())
        .collect()
}

fn wolf() -> Xoshiro256 {
    Xoshiro256::from_seed(b"Wolf")
}

fn make_message(len: usize) -> Vec<u8> {
    wolf().next_data(len)
}

fn tohex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

// ---- BCR-2024-001: the consensus stack -------------------------------------

#[test]
fn crc32_vectors() {
    assert_eq!(tohex(&crc32(b"Wolf").to_be_bytes()), one("crc32_wolf"));
    assert_eq!(
        tohex(&crc32(&hex(one("crc32_2_input"))).to_be_bytes()),
        one("crc32_2")
    );
}

#[test]
fn sha256_vector() {
    let d = Sha256::digest(one("sha256_in").as_bytes());
    assert_eq!(tohex(&d), one("sha256_out"));
}

#[test]
fn xoshiro_vectors() {
    let mut r = wolf();
    let got: Vec<u64> = (0..100).map(|_| r.next_u64() % 100).collect();
    assert_eq!(got, nums("rng1"));

    let mut r = Xoshiro256::from_seed(&crc32(b"Wolf").to_be_bytes());
    let got: Vec<u64> = (0..100).map(|_| r.next_u64() % 100).collect();
    assert_eq!(got, nums("rng2"));

    let mut r = wolf();
    let got: Vec<u64> = (0..100).map(|_| r.next_int(1, 11) as u64).collect();
    assert_eq!(got, nums("rng3"));
}

#[test]
fn sampler_vector() {
    let sampler = Sampler::new(&[1.0, 2.0, 4.0, 8.0]).unwrap();
    let mut r = wolf();
    let got: Vec<u64> = (0..500)
        .map(|_| sampler.next(|| r.next_double()) as u64)
        .collect();
    assert_eq!(got, nums("sampler_samples"));
    let mut totals = [0u64; 4];
    for g in got {
        totals[g as usize] += 1;
    }
    assert_eq!(totals.to_vec(), nums("sampler_totals"));
}

#[test]
fn fragment_length_vectors() {
    let v = all("find_fragment_len");
    assert_eq!(v.len(), 2);
    for line in v {
        let n: Vec<usize> = line.split(',').map(|x| x.parse().unwrap()).collect();
        assert_eq!(find_nominal_fragment_len(n[0], n[1], n[2]).unwrap(), n[3]);
    }
}

#[test]
fn partition_vector() {
    let message = make_message(1024);
    let len = find_nominal_fragment_len(1024, 10, 100).unwrap();
    let frags = partition_message(&message, len);
    let expected: Vec<&str> = one("fragments_1024").split(',').collect();
    let got: Vec<String> = frags.iter().map(|f| tohex(f)).collect();
    assert_eq!(got, expected);
    let joined: Vec<u8> = frags.concat();
    assert_eq!(&joined[..1024], &message[..]);
}

#[test]
fn degree_chooser_vector() {
    let chooser = DegreeChooser::new(11).unwrap();
    let mut r = wolf();
    let got: Vec<u64> = (0..1000).map(|_| chooser.choose(&mut r) as u64).collect();
    assert_eq!(got, nums("degrees"));
    let mut totals = [0u64; 11];
    for g in got {
        totals[g as usize - 1] += 1;
    }
    assert_eq!(totals.to_vec(), nums("degree_totals"));
}

#[test]
fn shuffle_vector() {
    let values: Vec<usize> = (1..=10).collect();
    let got: Vec<Vec<usize>> = (1..=10)
        .map(|count| shuffled(&values, &mut wolf(), count))
        .collect();
    assert_eq!(got, sets("shuffle"));
}

#[test]
fn fragment_chooser_vector() {
    let message = make_message(1024);
    let chooser = FragmentChooser::new(11, crc32(&message)).unwrap();
    let got: Vec<Vec<usize>> = (1..=50).map(|n| chooser.choose(n)).collect();
    assert_eq!(got, sets("fragment_chooser"));
}

#[test]
fn part_cbor_vector() {
    let part = Part {
        seq_num: 12,
        seq_len: 8,
        message_len: 100,
        checksum: 0x1234_5678,
        data: vec![1, 5, 3, 3, 5],
    };
    assert_eq!(tohex(&part.to_cbor()), one("part_cbor"));
    assert_eq!(Part::from_cbor(&part.to_cbor()).unwrap(), part);
}

#[test]
fn xor_vector() {
    let want: Vec<&str> = one("xor").split(',').collect();
    let mut r = wolf();
    let d1 = r.next_data(10);
    let d2 = r.next_data(10);
    assert_eq!(tohex(&d1), want[0]);
    assert_eq!(tohex(&d2), want[1]);
    let d3: Vec<u8> = d1.iter().zip(&d2).map(|(a, b)| a ^ b).collect();
    assert_eq!(tohex(&d3), want[2]);
}

#[test]
fn encoder_vectors() {
    let message = make_message(256);
    let mut enc = FountainEncoder::new(&message, 30, 0, 10, MAX_MESSAGE).unwrap();
    let want: Vec<&str> = one("encoder_cbor_256_30").split(',').collect();
    assert_eq!(want.len(), 20);
    for w in want {
        assert_eq!(tohex(&enc.next_part().unwrap().to_cbor()), w);
    }
    let mut enc = FountainEncoder::new(&message, 30, 0, 10, MAX_MESSAGE).unwrap();
    let mut n = 0;
    while !enc.is_complete() {
        enc.next_part().unwrap();
        n += 1;
    }
    assert_eq!(n, enc.seq_len());
}

#[test]
fn decoder_vector_32767() {
    let message = make_message(32767);
    let mut enc = FountainEncoder::new(&message, 1000, 100, 10, 40_000).unwrap();
    let mut dec = FountainDecoder::new(40_000);
    loop {
        if let Some(m) = dec.receive(&enc.next_part().unwrap()).unwrap() {
            assert_eq!(m, message);
            break;
        }
    }
}

// ---- BCR-2020-012: bytewords ------------------------------------------------

#[test]
fn bytewords_bcr_vector() {
    let body = hex(one("bw_body"));
    assert_eq!(tohex(&crc32(&body).to_be_bytes()), one("bw_crc"));
    assert_eq!(
        bytewords::encode(&body, Style::Standard),
        one("bw_standard")
    );
    assert_eq!(bytewords::encode(&body, Style::Uri), one("bw_uri"));
    let min = bytewords::encode(&body, Style::Minimal);
    assert_eq!(min, one("bw_minimal"));
    assert_eq!(bytewords::decode_minimal(&min, 100).unwrap(), body);
}

#[test]
fn bytewords_urkit_vectors() {
    let input = hex(one("urkit_bw1_input"));
    assert_eq!(
        bytewords::encode(&input, Style::Standard),
        one("urkit_bw1_standard")
    );
    assert_eq!(bytewords::encode(&input, Style::Uri), one("urkit_bw1_uri"));
    assert_eq!(
        bytewords::encode(&input, Style::Minimal),
        one("urkit_bw1_minimal")
    );
    assert_eq!(
        bytewords::decode_minimal(one("urkit_bw1_minimal"), 100).unwrap(),
        input
    );
    // Bad checksum, too short, empty.
    assert!(bytewords::decode_minimal("aeadaolazojendeowf", 100).is_err());
    assert!(bytewords::decode_minimal("wolf", 100).is_err());
    assert!(bytewords::decode_minimal("", 100).is_err());

    let input = hex(one("urkit_bw2_input"));
    assert_eq!(
        bytewords::encode(&input, Style::Standard),
        one("urkit_bw2_standard")
    );
    assert_eq!(
        bytewords::encode(&input, Style::Minimal),
        one("urkit_bw2_minimal")
    );
}

// ---- BCR-2020-005 / URKit: UR strings -----------------------------------------

#[test]
fn ur_bcr005_seed_example() {
    // A single-part UR is `ur:<type>/<minimal bytewords of the CBOR>`.
    let cbor = hex(one("ur5_seed_cbor"));
    let s = format!("ur:seed/{}", bytewords::encode(&cbor, Style::Minimal));
    assert_eq!(s, one("ur5_seed_ur"));
}

#[test]
fn ur_urkit_single_part() {
    let mut enc = UrEncoder::new("bytes", &make_message(50), 1000).unwrap();
    assert!(enc.is_single_part());
    let s = enc.next_part().unwrap();
    assert_eq!(s, one("urkit_single_50"));
    // A single-part encoder never advances.
    assert_eq!(enc.next_part().unwrap(), s);
    let mut dec = UrDecoder::new("bytes").unwrap();
    assert_eq!(dec.receive(&s).unwrap(), Progress::Done(make_message(50)));
}

#[test]
fn ur_urkit_multipart_parts() {
    let payload = make_message(256);
    let mut enc = UrEncoder::new("bytes", &payload, 30).unwrap();
    assert_eq!(enc.seq_len(), 9);
    let want: Vec<&str> = one("urkit_parts_256_30").split(',').collect();
    assert_eq!(want.len(), 20);
    for w in &want {
        assert_eq!(&enc.next_part().unwrap(), w);
    }
    // Decode the nine fixed-rate parts, in a different order, uppercase.
    let mut dec = UrDecoder::new("bytes").unwrap();
    let mut order: Vec<usize> = (0..9).collect();
    order.reverse();
    let mut done = None;
    for i in order {
        if let Progress::Done(p) = dec.receive(&want[i].to_uppercase()).unwrap() {
            done = Some(p);
        }
    }
    assert_eq!(done.unwrap(), payload);
}

#[test]
fn ur_bcr005_multipart_example_is_syntactically_a_part() {
    // BCR-2020-005's `ur:seed/1-3/...` example: it must parse as part 1 of 3
    // (the BCR gives no message to complete it).
    let mut dec = UrDecoder::new("seed").unwrap();
    match dec.receive(one("ur5_multipart_example")) {
        Ok(Progress::Pending {
            received: 1,
            expected: 3,
        }) => {}
        other => panic!("{other:?}"),
    }
}

// ---- Round trips ----------------------------------------------------------------

fn roundtrip_lossy(ty: &str, payload: &[u8], frag: usize, rng: &mut XorShift) {
    let mut enc = UrEncoder::new(ty, payload, frag).unwrap();
    let mut dec = UrDecoder::new(ty).unwrap();
    let mut got = None;
    // Lose half the parts, duplicate and reorder some, then keep going with
    // rateless parts until done.
    let mut sent = 0u32;
    let mut window: Vec<String> = Vec::new();
    while got.is_none() {
        sent += 1;
        assert!(
            sent < 20_000,
            "no convergence ({} bytes, frag {frag})",
            payload.len()
        );
        let p = enc.next_part().unwrap();
        if rng.below(2) == 0 {
            continue; // lost
        }
        window.push(p.clone());
        if rng.below(4) == 0 {
            window.push(p); // duplicated
        }
        if window.len() > 3 {
            let i = rng.below(window.len() as u64) as usize;
            let s = window.swap_remove(i); // reordered
            if let Progress::Done(m) = dec.receive(&s).unwrap() {
                got = Some(m);
            }
            assert!(dec.memory_used() <= MAX_DECODER_BYTES);
        }
    }
    assert_eq!(got.unwrap(), payload);
    assert_eq!(dec.memory_used(), 0, "decoder is empty after Done");
}

#[test]
fn roundtrip_many_sizes_under_loss() {
    let mut rng = XorShift(0x5eed_u64);
    for (ty, len, frag) in [
        (TYPE_FRAME, 1, 30),
        (TYPE_FRAME, 9, 10),
        (TYPE_FRAME, 233, 60),
        (TYPE_FRAME, 465, 100),
        (TYPE_PIECE, 182, 40),
        (TYPE_PIECE, 1500, 120),
        (TYPE_FRAME, 4000, 200),
        (TYPE_FRAME, MAX_PAYLOAD, 900),
        (TYPE_FRAME, MAX_PAYLOAD, 12),
    ] {
        let payload = rng.bytes(len);
        roundtrip_lossy(ty, &payload, frag, &mut rng);
    }
}

#[test]
fn roundtrip_random_sizes() {
    let mut rng = XorShift(99);
    for _ in 0..60 {
        let len = 1 + rng.below(3000) as usize;
        let frag = 10 + rng.below(300) as usize;
        let payload = rng.bytes(len);
        roundtrip_lossy(TYPE_FRAME, &payload, frag, &mut rng);
    }
}

#[test]
fn qr_text_is_uppercase_and_decodes() {
    let payload = vec![0xAB; 100];
    let mut enc = UrEncoder::new(TYPE_FRAME, &payload, 40).unwrap();
    let mut dec = UrDecoder::new(TYPE_FRAME).unwrap();
    let mut done = None;
    for p in enc.fixed_parts().unwrap() {
        let q = cairn_wallet_link::adapters::ur::to_qr_text(&p);
        assert!(
            q.bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b" :/-".contains(&b)),
            "{q}"
        );
        if let Progress::Done(m) = dec.receive(&q).unwrap() {
            done = Some(m);
        }
    }
    assert_eq!(done.unwrap(), payload);
}

#[test]
fn encoder_limits() {
    assert_eq!(
        UrEncoder::new(TYPE_FRAME, &[], 30).err(),
        Some(UrError::Empty)
    );
    assert_eq!(
        UrEncoder::new(TYPE_FRAME, &vec![0; MAX_PAYLOAD + 1], 500).err(),
        Some(UrError::TooLong)
    );
    assert_eq!(
        UrEncoder::new("bad type", &[1], 30).err(),
        Some(UrError::Type)
    );
    assert_eq!(UrEncoder::new("", &[1], 30).err(), Some(UrError::Type));
    // A fragment length that would need more than MAX_SEQ_LEN parts.
    assert!(UrEncoder::new(TYPE_FRAME, &vec![1; MAX_PAYLOAD], 7).is_err());
}

// ---- Malformed input ----------------------------------------------------------------

fn good_parts() -> (Vec<u8>, Vec<String>) {
    let payload: Vec<u8> = (0..200u8).collect();
    let mut enc = UrEncoder::new(TYPE_FRAME, &payload, 50).unwrap();
    (payload, enc.fixed_parts().unwrap())
}

#[test]
fn malformed_strings_are_errors() {
    let (_, parts) = good_parts();
    let p0 = &parts[0];
    let bad = [
        String::new(),
        "ur:".into(),
        "ur:cairn-frame".into(),
        "ur:cairn-frame/".into(),
        "ur:cairn-frame//".into(),
        "u:cairn-frame/1-5/aaaa".into(),
        "ur:cairn-piece/1-5/aeaeaeaeae".into(), // wrong type
        "ur:cairn frame/1-5/aeaeaeaeae".into(),
        "ur:cairn-frame/1-5/2-3/aeaeaeaeae".into(),
        "ur:cairn-frame/x-5/aeaeaeaeae".into(),
        "ur:cairn-frame/1-/aeaeaeaeae".into(),
        "ur:cairn-frame/-5/aeaeaeaeae".into(),
        "ur:cairn-frame/+1-5/aeaeaeaeae".into(),
        "ur:cairn-frame/99999999999-5/aeaeaeaeae".into(),
        "ur:cairn-frame/1-5/aeaeaeaea".into(),    // odd length
        "ur:cairn-frame/1-5/1234567890".into(),   // not letters
        "ur:cairn-frame/1-5/zzzzzzzzzz".into(),   // no such words
        "ur:cairn-frame/1-5/aeaeaeaeaeae".into(), // bad CRC
        format!("{p0}a"),
        format!("{p0}/"),
        p0.replacen("1-", "2-", 1), // seq disagrees with the part
        p0.replacen("-5/", "-6/", 1),
        "é".repeat(MAX_PART_CHARS), // oversize, non-ASCII
        "a".repeat(MAX_PART_CHARS + 1),
    ];
    for s in &bad {
        let mut dec = UrDecoder::new(TYPE_FRAME).unwrap();
        assert!(dec.receive(s).is_err(), "accepted {s:?}");
        assert_eq!(dec.memory_used(), 0);
    }
}

#[test]
fn a_refused_part_changes_nothing() {
    let (payload, parts) = good_parts();
    let (_, other) = {
        let mut enc = UrEncoder::new(TYPE_FRAME, &[7; 150], 50).unwrap();
        ((), enc.fixed_parts().unwrap())
    };
    let mut dec = UrDecoder::new(TYPE_FRAME).unwrap();
    assert!(matches!(
        dec.receive(&parts[0]),
        Ok(Progress::Pending { .. })
    ));
    let before = dec.memory_used();
    // Same seqLen? 200 bytes + 3 header over 50 = 5 parts; 150 bytes + 3 = 4
    // parts, so the sequence differs and is refused.
    assert_eq!(dec.receive(&other[1]), Err(UrError::Mismatch));
    assert_eq!(dec.memory_used(), before);
    let mut done = None;
    for p in &parts[1..] {
        if let Progress::Done(m) = dec.receive(p).unwrap() {
            done = Some(m);
        }
    }
    assert_eq!(done.unwrap(), payload);
}

#[test]
fn bad_checksum_resets_and_delivers_nothing() {
    // Parts of a message whose header checksum is wrong.
    let message = vec![9u8; 100];
    let mut enc = FountainEncoder::new(&message, 30, 0, 10, MAX_MESSAGE).unwrap();
    let mut dec = FountainDecoder::new(MAX_MESSAGE);
    let mut last = Ok(None);
    for _ in 0..enc.seq_len() {
        let mut p = enc.next_part().unwrap();
        p.checksum ^= 1;
        last = dec.receive(&p);
    }
    assert_eq!(last, Err(UrError::Checksum));
    assert_eq!(dec.memory_used(), 0);
    assert_eq!(dec.progress(), None);
}

#[test]
fn every_single_character_mutation_is_caught() {
    // A one-character change either fails or cannot change the payload: the
    // CRC-32 of the bytewords body rejects it.
    let (payload, parts) = good_parts();
    let s = &parts[2];
    let start = s.rfind('/').unwrap() + 1;
    for i in start..s.len() {
        for c in b'a'..=b'z' {
            if s.as_bytes()[i] == c {
                continue;
            }
            let mut m = s.clone().into_bytes();
            m[i] = c;
            let m = String::from_utf8(m).unwrap();
            let mut dec = UrDecoder::new(TYPE_FRAME).unwrap();
            match dec.receive(&m) {
                Err(_) => {}
                Ok(Progress::Pending { .. }) => panic!("accepted a mutated part: {m}"),
                Ok(Progress::Done(p)) => assert_eq!(p, payload),
            }
        }
    }
}

#[test]
fn non_canonical_cbor_is_refused() {
    // A part whose integers use a longer form than needed: refused.
    let part = Part {
        seq_num: 1,
        seq_len: 2,
        message_len: 20,
        checksum: 5,
        data: vec![0; 10],
    };
    let canonical = part.to_cbor();
    assert!(Part::from_cbor(&canonical).is_ok());
    let mut long = canonical.clone();
    long.splice(1..2, [0x18, 0x01]); // seqNum 1 as a one-byte argument
    assert!(Part::from_cbor(&long).is_err());
    let mut trailing = canonical.clone();
    trailing.push(0);
    assert!(Part::from_cbor(&trailing).is_err());
    let mut four = canonical.clone();
    four[0] = 0x84;
    assert!(Part::from_cbor(&four).is_err());
    assert!(Part::from_cbor(&canonical[..canonical.len() - 1]).is_err());
    let mut indefinite = canonical;
    indefinite[0] = 0x9F;
    assert!(Part::from_cbor(&indefinite).is_err());
}

#[test]
fn decoder_refuses_impossible_parts() {
    let mut dec = FountainDecoder::new(MAX_MESSAGE);
    let ok = Part {
        seq_num: 1,
        seq_len: 3,
        message_len: 25,
        checksum: 0,
        data: vec![0; 10],
    };
    for bad in [
        Part {
            seq_num: 0,
            ..ok.clone()
        },
        Part {
            seq_len: 0,
            ..ok.clone()
        },
        Part {
            seq_len: 2000,
            ..ok.clone()
        },
        Part {
            message_len: 0,
            ..ok.clone()
        },
        Part {
            message_len: MAX_MESSAGE as u32 + 1,
            ..ok.clone()
        },
        Part {
            message_len: 31,
            ..ok.clone()
        }, // 3 * 10 < 31
        Part {
            message_len: 20,
            ..ok.clone()
        }, // 2 * 10 >= 20: not a partition
        Part {
            data: vec![],
            ..ok.clone()
        },
    ] {
        assert_eq!(dec.receive(&bad), Err(UrError::BadPart), "{bad:?}");
        assert_eq!(dec.progress(), None);
    }
    assert_eq!(dec.receive(&ok), Ok(None));
}

// ---- Fuzzing: no panic, bounded memory -----------------------------------------------

fn feed(dec: &mut UrDecoder, s: &str) {
    let _ = dec.receive(s);
    assert!(
        dec.memory_used() <= MAX_DECODER_BYTES,
        "memory {}",
        dec.memory_used()
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn arbitrary_strings_never_panic(s in ".{0,200}") {
        let mut dec = UrDecoder::new(TYPE_FRAME).unwrap();
        feed(&mut dec, &s);
        feed(&mut dec, &format!("ur:cairn-frame/{s}"));
        feed(&mut dec, &format!("ur:cairn-frame/3-7/{s}"));
    }

    #[test]
    fn ur_shaped_strings_never_panic(
        body in "[a-z]{0,300}",
        n in 0u64..50,
        m in 0u64..50,
        upper in any::<bool>(),
    ) {
        let mut dec = UrDecoder::new(TYPE_FRAME).unwrap();
        let s = format!("ur:cairn-frame/{n}-{m}/{body}");
        feed(&mut dec, &if upper { s.to_uppercase() } else { s });
        feed(&mut dec, &format!("ur:cairn-frame/{body}"));
    }

    // Valid bytewords (so the CRC passes) around random bytes: reaches the
    // CBOR and fountain checks.
    #[test]
    fn valid_bytewords_of_random_bytes_never_panic(
        bytes in proptest::collection::vec(any::<u8>(), 0..200),
        n in 0u32..20,
        m in 0u32..20,
    ) {
        let mut dec = UrDecoder::new(TYPE_FRAME).unwrap();
        let body = bytewords::encode(&bytes, Style::Minimal);
        feed(&mut dec, &format!("ur:cairn-frame/{body}"));
        feed(&mut dec, &format!("ur:cairn-frame/{n}-{m}/{body}"));
    }

    // Well-formed CBOR parts with random fields, many into one decoder.
    #[test]
    fn random_parts_never_panic_and_stay_bounded(
        seed in any::<u64>(),
        seq_len in 1u32..1100,
        frag in 1usize..200,
        count in 1usize..120,
        garbage_len in any::<bool>(),
    ) {
        let mut rng = XorShift(seed | 1);
        let message_len = if garbage_len {
            rng.next() as u32
        } else {
            // A consistent partition: (seq_len - 1) * frag < message_len <= seq_len * frag.
            ((seq_len as u64 - 1) * frag as u64 + 1 + rng.below(frag as u64)) as u32
        };
        let checksum = rng.next() as u32;
        let mut dec = UrDecoder::new(TYPE_FRAME).unwrap();
        for _ in 0..count {
            let part = Part {
                seq_num: rng.next() as u32,
                seq_len,
                message_len,
                checksum,
                data: rng.bytes(frag),
            };
            let s = format!(
                "ur:cairn-frame/{}-{}/{}",
                part.seq_num,
                part.seq_len,
                bytewords::encode(&part.to_cbor(), Style::Minimal)
            );
            feed(&mut dec, &s);
        }
    }

    #[test]
    fn fountain_decoder_direct_never_panics(
        seed in any::<u64>(),
        count in 1usize..200,
    ) {
        let mut rng = XorShift(seed | 1);
        let seq_len = 1 + rng.below(40) as u32;
        let frag = 1 + rng.below(30) as usize;
        let message_len = ((seq_len as u64 - 1) * frag as u64 + 1 + rng.below(frag as u64)) as u32;
        let checksum = rng.next() as u32;
        let mut dec = FountainDecoder::new(MAX_MESSAGE);
        for _ in 0..count {
            let part = Part {
                seq_num: 1 + rng.below(3 * u64::from(seq_len)) as u32,
                seq_len,
                message_len,
                checksum,
                data: rng.bytes(frag),
            };
            let _ = dec.receive(&part);
            prop_assert!(dec.memory_used() <= MAX_DECODER_BYTES);
        }
    }
}

#[test]
fn worst_case_memory_is_bounded() {
    // The largest sequence the decoder accepts (912 fragments of 9 bytes
    // for a 8201-byte message), flooded with distinct mixed parts.
    let (seq_len, frag, message_len) = (912u32, 9usize, MAX_MESSAGE as u32);
    assert!((seq_len as usize - 1) * frag < message_len as usize);
    let mut dec = FountainDecoder::new(MAX_MESSAGE);
    let mut rng = XorShift(7);
    let mut peak = 0;
    for n in 0..4_000u32 {
        let part = Part {
            seq_num: seq_len + 1 + n,
            seq_len,
            message_len,
            checksum: 0xC0FF_EE00,
            data: rng.bytes(frag),
        };
        let _ = dec.receive(&part);
        peak = peak.max(dec.memory_used());
    }
    assert!(peak <= MAX_DECODER_BYTES, "peak {peak}");
    eprintln!("peak decoder memory {peak} bytes of {MAX_DECODER_BYTES}");
}
