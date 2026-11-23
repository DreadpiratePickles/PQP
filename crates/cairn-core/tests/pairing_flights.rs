//! Flight codecs and the pairing-link record (spec §6.2): exact sizes, classification,
//! the length checked before any flight byte is buffered, and any split of a stream.
#![cfg(feature = "pairing")]

use cairn_core::pairing::flights::{
    classify, link_record, parse_flight1, parse_flight2, parse_flight3, parse_flight4, FlightKind,
    FlightReader, ReadOutcome, FLIGHT1_LEN, FLIGHT2_LEN, FLIGHT3_LEN, FLIGHT4_LEN,
};

#[test]
fn flight_totals_are_the_spec_sizes() {
    // Spec lines 247, 272, 287, 298 and 307.
    assert_eq!(FLIGHT1_LEN, 30993);
    assert_eq!(FLIGHT2_LEN, 32224);
    assert_eq!(FLIGHT3_LEN, 1185);
    assert_eq!(FLIGHT4_LEN, 33);
}

fn blank(kind: u8, len: usize) -> Vec<u8> {
    let mut v = vec![0u8; len];
    v[0] = kind;
    v
}

#[test]
fn classification_needs_type_and_exact_length() {
    let cases = [
        (0x11u8, FLIGHT1_LEN, FlightKind::F1),
        (0x12, FLIGHT2_LEN, FlightKind::F2),
        (0x13, FLIGHT3_LEN, FlightKind::F3),
        (0x14, FLIGHT4_LEN, FlightKind::F4),
    ];
    for (kind, len, expect) in cases {
        assert_eq!(classify(&blank(kind, len)), Some(expect));
        assert_eq!(classify(&blank(kind, len - 1)), None);
        assert_eq!(classify(&blank(kind, len + 1)), None);
        for (other, _, _) in cases {
            if other != kind {
                assert_eq!(classify(&blank(other, len)), None);
            }
        }
    }
    assert_eq!(classify(&[]), None);
    assert_eq!(classify(&[0x11]), None);
}

#[test]
fn parsers_split_the_fields() {
    let mut f1 = blank(0x11, FLIGHT1_LEN);
    f1[1] = 0x02;
    f1[FLIGHT1_LEN - 1] = 0xEE;
    let p = parse_flight1(&f1).unwrap();
    assert_eq!(p.mode, 0x02);
    assert_eq!(p.cert.len(), 6655);
    assert_eq!(p.epk_xw.len(), 1216);
    assert_eq!(p.epk_1024.len(), 1568);
    assert_eq!(p.epk_frodo.len(), 21520);
    assert_eq!(p.sas_commit[31], 0xEE);
    let mut f2 = blank(0x12, FLIGHT2_LEN);
    f2[FLIGHT2_LEN - 33] = 0xAA;
    f2[FLIGHT2_LEN - 1] = 0xBB;
    let p = parse_flight2(&f2).unwrap();
    assert_eq!(p.cert.len(), 6655);
    assert_eq!(p.ct_s_i.len(), 1120);
    assert_eq!(p.ct_ee.len(), 1120);
    assert_eq!(p.ct_1024.len(), 1568);
    assert_eq!(p.ct_frodo.len(), 21696);
    assert_eq!(p.rk0_r[31], 0xAA);
    assert_eq!(p.n_r[31], 0xBB);
    let mut f3 = blank(0x13, FLIGHT3_LEN);
    f3[FLIGHT3_LEN - 33] = 0x77;
    let p = parse_flight3(&f3).unwrap();
    assert_eq!(p.head.len(), FLIGHT3_LEN - 32);
    assert_eq!(p.ct_s_r.len(), 1120);
    assert_eq!(p.n_i[31], 0x77);
    let mut f4 = blank(0x14, FLIGHT4_LEN);
    f4[1] = 0x55;
    assert_eq!(parse_flight4(&f4).unwrap().conf_r[0], 0x55);
    assert!(parse_flight1(&f2).is_none());
    assert!(parse_flight4(&f3).is_none());
}

#[test]
fn link_record_is_u32_length_then_flight() {
    let f = blank(0x14, FLIGHT4_LEN);
    let r = link_record(&f);
    assert_eq!(&r[..4], &33u32.to_be_bytes());
    assert_eq!(&r[4..], &f[..]);
}

#[test]
fn a_wrong_length_is_rejected_before_any_flight_byte_is_buffered() {
    for wrong in [0u32, 32, 34, 1185, 30993, u32::MAX] {
        let mut reader = FlightReader::new();
        let mut stream = wrong.to_be_bytes().to_vec();
        stream.extend_from_slice(&[0x14; 100]);
        let mut input: &[u8] = &stream;
        assert_eq!(reader.feed(&mut input, Some(FLIGHT4_LEN)), ReadOutcome::Bad);
        assert_eq!(reader.buffered(), 0, "length {wrong}");
        assert!(input.is_empty(), "the rest of the stream is discarded");
        // Poisoned: nothing more is read or buffered.
        let mut more: &[u8] = &link_record(&blank(0x14, FLIGHT4_LEN));
        assert_eq!(
            reader.feed(&mut more, Some(FLIGHT4_LEN)),
            ReadOutcome::NeedMore
        );
        assert_eq!(reader.buffered(), 0);
    }
    // When no flight is expected, the first byte is already BAD.
    let mut reader = FlightReader::new();
    let mut input: &[u8] = &[0, 0];
    assert_eq!(reader.feed(&mut input, None), ReadOutcome::Bad);
    assert_eq!(reader.buffered(), 0);
    // Reset clears the poison.
    reader.reset();
    let rec = link_record(&blank(0x14, FLIGHT4_LEN));
    let mut input: &[u8] = &rec;
    assert!(matches!(
        reader.feed(&mut input, Some(FLIGHT4_LEN)),
        ReadOutcome::Flight(_)
    ));
}

#[test]
fn a_header_split_across_calls_is_still_checked_first() {
    let mut reader = FlightReader::new();
    let rec = link_record(&blank(0x13, FLIGHT3_LEN));
    for b in &rec[..3] {
        let mut one: &[u8] = std::slice::from_ref(b);
        assert_eq!(
            reader.feed(&mut one, Some(FLIGHT3_LEN)),
            ReadOutcome::NeedMore
        );
        assert_eq!(reader.buffered(), 0);
    }
    let mut rest: &[u8] = &rec[3..];
    assert_eq!(
        reader.feed(&mut rest, Some(FLIGHT3_LEN)),
        ReadOutcome::Flight(rec[4..].to_vec())
    );
}

/// xorshift64, so the splits are reproducible.
struct Split(u64);
impl Split {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// Cuts `len` bytes into pieces; small pieces are likely, so headers get split.
    fn cuts(&mut self, len: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut at = 0;
        while at < len {
            let step = match self.next() % 4 {
                0 => 1 + (self.next() % 5) as usize,
                1 => 1 + (self.next() % 64) as usize,
                2 => 1 + (self.next() % 4096) as usize,
                _ => 1 + (self.next() % 40000) as usize,
            };
            at = (at + step).min(len);
            out.push(at);
        }
        out
    }
}

#[test]
fn any_split_of_the_four_flights_reads_back_and_never_overbuffers() {
    let flights: Vec<Vec<u8>> = [
        (0x11u8, FLIGHT1_LEN),
        (0x12, FLIGHT2_LEN),
        (0x13, FLIGHT3_LEN),
        (0x14, FLIGHT4_LEN),
    ]
    .iter()
    .map(|&(k, l)| {
        let mut v = blank(k, l);
        for (i, b) in v.iter_mut().enumerate().skip(1) {
            *b = (i * 31 + l) as u8;
        }
        v
    })
    .collect();
    let mut stream = Vec::new();
    for f in &flights {
        stream.extend(link_record(f));
    }
    for seed in 1..=500u64 {
        let mut split = Split(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut reader = FlightReader::new();
        let mut got = Vec::new();
        let mut prev = 0;
        for cut in split.cuts(stream.len()) {
            let mut input: &[u8] = &stream[prev..cut];
            prev = cut;
            while !input.is_empty() {
                let expected = flights.get(got.len()).map(Vec::len);
                match reader.feed(&mut input, expected) {
                    ReadOutcome::Flight(f) => got.push(f),
                    ReadOutcome::NeedMore => {}
                    ReadOutcome::Bad => panic!("seed {seed}: bad"),
                }
                let limit = expected.unwrap_or(0);
                assert!(reader.buffered() <= limit, "seed {seed}");
            }
        }
        assert_eq!(got, flights, "seed {seed}");
        assert_eq!(reader.buffered(), 0);
    }
}

#[test]
fn malformed_flights_never_panic() {
    let mut x = 0x0123_4567_89AB_CDEFu64;
    for _ in 0..300 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let len = (x % 40000) as usize;
        let mut v = vec![(x >> 8) as u8; len];
        if let Some(b) = v.first_mut() {
            *b = 0x11 + (x % 4) as u8;
        }
        let _ = classify(&v);
        let _ = parse_flight1(&v);
        let _ = parse_flight2(&v);
        let _ = parse_flight3(&v);
        let _ = parse_flight4(&v);
        let mut reader = FlightReader::new();
        let mut input: &[u8] = &v;
        let _ = reader.feed(&mut input, Some(FLIGHT2_LEN));
    }
}
