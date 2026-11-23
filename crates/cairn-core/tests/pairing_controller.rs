//! The controller link messages of spec §6.1 (lines 219 to 242): body lengths, direction,
//! unknown types and malformed bodies are rejected as P-11.

mod pairing_support;

use cairn_core::controller::{
    body_len, ControllerMsg, Direction, Mode, PairResult, PairStart, UserVerdict, Verdict,
};
use cairn_core::FailureId;
use cairn_primitives::SecretBytes;
use cairn_sim::phone::Phone;
use pairing_support::device;

/// (type, body bytes, direction) copied from the table at spec lines 234 to 242.
const TABLE: [(u8, usize, Direction); 9] = [
    (0x01, 1216, Direction::NodeToPhone),
    (0x02, 6655, Direction::PhoneToNode),
    (0x03, 66, Direction::PhoneToNode),
    (0x04, 6655, Direction::NodeToPhone),
    (0x05, 1, Direction::PhoneToNode),
    (0x06, 4, Direction::NodeToPhone),
    (0x07, 1, Direction::PhoneToNode),
    (0x08, 1, Direction::NodeToPhone),
    (0x09, 32, Direction::PhoneToNode),
];

fn other(d: Direction) -> Direction {
    match d {
        Direction::PhoneToNode => Direction::NodeToPhone,
        Direction::NodeToPhone => Direction::PhoneToNode,
    }
}

/// A well-formed body for each type.
fn valid_body(kind: u8, len: usize) -> Vec<u8> {
    let d = device(40);
    match kind {
        0x01 => d.ek.to_vec(),
        0x02 | 0x04 => d.cert.clone(),
        0x03 => {
            let mut b = vec![0x01, 0x01];
            b.extend_from_slice(&[7u8; 32]);
            b.extend_from_slice(&[9u8; 32]);
            b
        }
        0x06 => 123_456u32.to_be_bytes().to_vec(),
        0x05 | 0x07 | 0x08 => vec![0x01],
        _ => vec![0xAB; len],
    }
}

#[test]
fn every_type_has_the_spec_body_length_and_direction() {
    for (kind, len, dir) in TABLE {
        assert_eq!(body_len(kind), Some((len, dir)), "type {kind:#04x}");
        let mut msg = vec![kind];
        msg.extend_from_slice(&valid_body(kind, len));
        assert_eq!(msg.len(), 1 + len);
        let parsed = ControllerMsg::parse(&msg, dir).unwrap_or_else(|e| panic!("{kind}: {e:?}"));
        assert_eq!(parsed.msg_type(), kind);
        assert_eq!(parsed.direction(), dir);
        assert_eq!(parsed.encode(), msg, "round trip {kind:#04x}");
    }
}

#[test]
fn wrong_length_is_p11() {
    for (kind, len, dir) in TABLE {
        let body = valid_body(kind, len);
        let mut short = vec![kind];
        short.extend_from_slice(&body[..len - 1]);
        assert_eq!(
            ControllerMsg::parse(&short, dir).err(),
            Some(FailureId::P11)
        );
        let mut long = vec![kind];
        long.extend_from_slice(&body);
        long.push(0);
        assert_eq!(ControllerMsg::parse(&long, dir).err(), Some(FailureId::P11));
        assert_eq!(
            ControllerMsg::parse(&[kind], dir).err(),
            Some(FailureId::P11)
        );
    }
}

#[test]
fn wrong_direction_is_p11() {
    for (kind, len, dir) in TABLE {
        let mut msg = vec![kind];
        msg.extend_from_slice(&valid_body(kind, len));
        assert_eq!(
            ControllerMsg::parse(&msg, other(dir)).err(),
            Some(FailureId::P11)
        );
    }
    // The node-side entry point refuses node-to-phone messages.
    let d = device(41);
    let report = ControllerMsg::key_report(&d.ek).encode();
    assert_eq!(
        ControllerMsg::parse_from_phone(&report).err(),
        Some(FailureId::P11)
    );
    assert!(ControllerMsg::parse_from_node(&report).is_ok());
}

#[test]
fn unknown_type_and_empty_are_p11() {
    for kind in [0x00u8, 0x0A, 0x10, 0x11, 0x7F, 0xFF] {
        assert_eq!(body_len(kind), None);
        for dir in [Direction::PhoneToNode, Direction::NodeToPhone] {
            for len in [0usize, 1, 4, 32, 66] {
                let mut msg = vec![kind];
                msg.resize(1 + len, 0);
                assert_eq!(ControllerMsg::parse(&msg, dir).err(), Some(FailureId::P11));
            }
        }
    }
    assert_eq!(
        ControllerMsg::parse(&[], Direction::PhoneToNode).err(),
        Some(FailureId::P11)
    );
}

#[test]
fn malformed_values_are_p11() {
    let to_node = Direction::PhoneToNode;
    let to_phone = Direction::NodeToPhone;
    for v in [0x03u8, 0x80, 0xFF] {
        assert_eq!(
            ControllerMsg::parse(&[0x05, v], to_node).err(),
            Some(FailureId::P11)
        );
        assert_eq!(
            ControllerMsg::parse(&[0x07, v], to_node).err(),
            Some(FailureId::P11)
        );
        assert_eq!(
            ControllerMsg::parse(&[0x08, v], to_phone).err(),
            Some(FailureId::P11)
        );
    }
    let mut sas = vec![0x06];
    sas.extend_from_slice(&1_000_000u32.to_be_bytes());
    assert_eq!(
        ControllerMsg::parse(&sas, to_phone).err(),
        Some(FailureId::P11)
    );
    let mut sas = vec![0x06];
    sas.extend_from_slice(&999_999u32.to_be_bytes());
    assert_eq!(
        ControllerMsg::parse(&sas, to_phone),
        Ok(ControllerMsg::SasShow(999_999))
    );

    let start = |version: u8, mode: u8, os: [u8; 32]| {
        let mut b = vec![0x03, version, mode];
        b.extend_from_slice(&os);
        b.extend_from_slice(&[5u8; 32]);
        ControllerMsg::parse(&b, to_node).err()
    };
    assert_eq!(
        start(0x00, 0x01, [1; 32]),
        Some(FailureId::P11),
        "version 0"
    );
    assert_eq!(
        start(0x02, 0x01, [1; 32]),
        Some(FailureId::P11),
        "version 2"
    );
    assert_eq!(start(0x01, 0x00, [1; 32]), Some(FailureId::P11), "mode 0");
    assert_eq!(start(0x01, 0x03, [1; 32]), Some(FailureId::P11), "mode 3");
    assert_eq!(
        start(0x01, 0x02, [1; 32]),
        Some(FailureId::P11),
        "sas mode, os not zero"
    );
    assert_eq!(start(0x01, 0x02, [0; 32]), None, "sas mode, os zero");
    assert_eq!(start(0x01, 0x01, [1; 32]), None, "optical");
}

#[test]
fn decoded_values() {
    let to_node = Direction::PhoneToNode;
    let to_phone = Direction::NodeToPhone;
    assert_eq!(
        ControllerMsg::parse(&[0x05, 0x00], to_node),
        Ok(ControllerMsg::PeerVerdict(Verdict::Reject))
    );
    assert_eq!(
        ControllerMsg::parse(&[0x05, 0x01], to_node),
        Ok(ControllerMsg::PeerVerdict(Verdict::Accept))
    );
    assert_eq!(
        ControllerMsg::parse(&[0x05, 0x02], to_node),
        Ok(ControllerMsg::PeerVerdict(Verdict::AcceptReplace))
    );
    assert_eq!(
        ControllerMsg::parse(&[0x07, 0x00], to_node),
        Ok(ControllerMsg::UserVerdict(UserVerdict::SasRejected))
    );
    assert_eq!(
        ControllerMsg::parse(&[0x07, 0x01], to_node),
        Ok(ControllerMsg::UserVerdict(UserVerdict::SasConfirmed))
    );
    assert_eq!(
        ControllerMsg::parse(&[0x07, 0x02], to_node),
        Ok(ControllerMsg::UserVerdict(UserVerdict::Cancel))
    );
    for (b, r) in [
        (0x00, PairResult::Failed),
        (0x01, PairResult::Pending),
        (0x02, PairResult::Paired),
    ] {
        assert_eq!(
            ControllerMsg::parse(&[0x08, b], to_phone),
            Ok(ControllerMsg::Result(r))
        );
    }
    let mut del = vec![0x09];
    del.extend_from_slice(&[0x42; 32]);
    assert_eq!(
        ControllerMsg::parse(&del, to_node),
        Ok(ControllerMsg::DeleteSession([0x42; 32]))
    );
}

#[test]
fn phone_messages_parse() {
    let mut phone = Phone::from_seed(42);
    let (msg, entropy) = phone.pair_start(0x01, &[0x33; 32]);
    let ControllerMsg::PairStart(PairStart {
        mode,
        os,
        phone_entropy,
    }) = ControllerMsg::parse_from_phone(&msg).expect("PAIR_START")
    else {
        panic!("not PAIR_START")
    };
    assert_eq!(mode, Mode::Optical);
    assert_eq!(os, SecretBytes::new([0x33; 32]));
    assert_eq!(phone_entropy, SecretBytes::new(entropy));
    let d = device(43);
    assert_eq!(
        ControllerMsg::parse_from_phone(&phone.peer_verdict(&d.cert, 5, false)),
        Ok(ControllerMsg::PeerVerdict(Verdict::Accept))
    );
    assert_eq!(
        ControllerMsg::parse_from_phone(&phone.peer_verdict(&d.cert, 5, true)),
        Ok(ControllerMsg::PeerVerdict(Verdict::AcceptReplace))
    );
    assert_eq!(
        ControllerMsg::parse_from_phone(&phone.peer_verdict(&d.cert, u64::MAX, false)),
        Ok(ControllerMsg::PeerVerdict(Verdict::Reject))
    );
    assert_eq!(
        ControllerMsg::parse_from_phone(&phone.user_verdict(0x01)),
        Ok(ControllerMsg::UserVerdict(UserVerdict::SasConfirmed))
    );
    assert_eq!(
        ControllerMsg::parse_from_phone(&phone.delete_session(&[7; 32])),
        Ok(ControllerMsg::DeleteSession([7; 32]))
    );
}

#[test]
fn garbage_never_panics() {
    let mut x: u32 = 0x1234_5678;
    for _ in 0..2000 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        let len = (x % 80) as usize;
        let bytes: Vec<u8> = (0..len).map(|i| (x >> (i % 24)) as u8).collect();
        let _ = ControllerMsg::parse(&bytes, Direction::PhoneToNode);
        let _ = ControllerMsg::parse(&bytes, Direction::NodeToPhone);
    }
}
