//! The protocol codec: strict round trips, and no panic on any input.

use cairn_wallet_link::protocol::{CodecError, Decision, Message, RejectReason, MAX_PSBT, VERSION};
use proptest::prelude::*;

fn reason() -> impl Strategy<Value = RejectReason> {
    prop_oneof![
        Just(RejectReason::User),
        Just(RejectReason::Unsupported),
        Just(RejectReason::Busy),
        Just(RejectReason::Internal),
    ]
}

fn message() -> impl Strategy<Value = Message> {
    let psbt = proptest::collection::vec(any::<u8>(), 1..600);
    prop_oneof![
        (any::<u32>(), psbt.clone())
            .prop_map(|(request_id, psbt)| Message::SpendRequest { request_id, psbt }),
        (any::<u32>(), psbt).prop_map(|(request_id, p)| Message::SpendResponse {
            request_id,
            decision: Decision::Approve(p),
        }),
        (any::<u32>(), reason()).prop_map(|(request_id, r)| Message::SpendResponse {
            request_id,
            decision: Decision::Reject(r),
        }),
        any::<u32>().prop_map(|token| Message::Ping { token }),
        any::<u32>().prop_map(|token| Message::Pong { token }),
        any::<[u8; 32]>().prop_map(|challenge| Message::IdentityChallenge { challenge }),
        (any::<[u8; 32]>(), any::<[u8; 32]>(), any::<u8>()).prop_map(|(challenge, a, b)| {
            let mut pubkey = [0u8; 33];
            pubkey[..32].copy_from_slice(&a);
            pubkey[32] = b;
            Message::IdentityResponse { challenge, pubkey }
        }),
    ]
}

proptest! {
    #[test]
    fn round_trip(m in message()) {
        let bytes = m.encode().unwrap();
        prop_assert_eq!(Message::decode(&bytes), Ok(m));
    }

    /// Any bytes: no panic, and whatever decodes re-encodes to the same bytes
    /// (the codec is canonical: one message, one encoding).
    #[test]
    fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..300)) {
        if let Ok(m) = Message::decode(&bytes) {
            prop_assert_eq!(m.encode().unwrap(), bytes);
        }
    }

    /// Every strict prefix and every one-byte extension of a valid message is
    /// refused.
    #[test]
    fn truncation_and_trailing_refused(m in message(), extra in any::<u8>()) {
        let bytes = m.encode().unwrap();
        for len in 0..bytes.len() {
            prop_assert!(Message::decode(&bytes[..len]).is_err());
        }
        let mut longer = bytes.clone();
        longer.push(extra);
        prop_assert!(Message::decode(&longer).is_err());
    }

    /// A flipped bit is refused or yields another message, never a panic.
    #[test]
    fn bit_flips_never_panic(m in message(), at in any::<usize>(), bit in 0u8..8) {
        let mut bytes = m.encode().unwrap();
        let i = at % bytes.len();
        bytes[i] ^= 1 << bit;
        let _ = Message::decode(&bytes);
    }
}

#[test]
fn fixed_refusals() {
    assert_eq!(Message::decode(&[]), Err(CodecError::Empty));
    assert_eq!(
        Message::decode(&[0x02, 0x03, 0, 0, 0, 0]),
        Err(CodecError::BadVersion)
    );
    assert_eq!(
        Message::decode(&[VERSION, 0x7f]),
        Err(CodecError::UnknownType)
    );
    // SpendRequest with psbt_len 0.
    assert_eq!(
        Message::decode(&[VERSION, 0x01, 0, 0, 0, 1, 0, 0, 0, 0]),
        Err(CodecError::BadLength)
    );
    // SpendRequest whose length says 2 but carries 1 byte.
    assert_eq!(
        Message::decode(&[VERSION, 0x01, 0, 0, 0, 1, 0, 0, 0, 2, 0xaa]),
        Err(CodecError::BadLength)
    );
    // SpendResponse with an unknown decision and an unknown reason.
    assert_eq!(
        Message::decode(&[VERSION, 0x02, 0, 0, 0, 1, 0x09]),
        Err(CodecError::UnknownDecision)
    );
    assert_eq!(
        Message::decode(&[VERSION, 0x02, 0, 0, 0, 1, 0x02, 0x09]),
        Err(CodecError::UnknownReason)
    );
    // Too large to encode.
    let big = Message::SpendRequest {
        request_id: 1,
        psbt: vec![0; MAX_PSBT + 1],
    };
    assert_eq!(big.encode(), Err(CodecError::TooLarge));
    let empty = Message::SpendRequest {
        request_id: 1,
        psbt: Vec::new(),
    };
    assert_eq!(empty.encode(), Err(CodecError::TooLarge));
}
