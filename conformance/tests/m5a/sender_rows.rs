//! M5a units: the 20 rows of the §10.3 ek-sending table (lines 841 to 862 of
//! `docs/spec/cairn-wire-v0.3.md`), each as a pure transition of
//! `cairn_core::braid::on_event` (plan 2026-11-21, 4.4: row units call
//! `braid::on_event` directly). Rulings and conventions:
//! `stages/02_build/loop/m5a/progress.md` and `m5a/support.rs`.
//!
//! A VfyCt-passing CT2 object is built under `auth_after`, the authenticator
//! the sender computes at transition 5 as `updated(e, KDF_OK(ss, e))`; a
//! failing one under a different authenticator.

use cairn_core::braid::{BraidState, ObjectKind, SlotName};
use cairn_core::{FailureId, RuledFailure, ShowError};
use cairn_primitives::mlkem768_inc::keygen_derand;
use cairn_primitives::SecretBytes;

use crate::support::*;

const EPOCHS: [u64; 2] = [1, 3];

fn scripted_keys(
    name: &str,
) -> (
    SecretBytes<64>,
    cairn_primitives::mlkem768_inc::DecapsKey,
    [u8; 64],
    [u8; 1152],
) {
    let mut seed = [0u8; 64];
    seed[..32].copy_from_slice(&marker32(&format!("{name} rng a")));
    seed[32..].copy_from_slice(&marker32(&format!("{name} rng b")));
    let (dk, header, vector) = keygen_derand(&SecretBytes::new(seed)).expect("scripted keygen");
    (SecretBytes::new(seed), dk, header, vector)
}

/// Unit `m5-s10.3-sender-01` (line 843): KeysUnsampled/DUE with fewer than
/// two queued keys and the RNG passing: transition 1 (KeyGen), the HDR object
/// is the header and `MacHdr`, HDR emission starts (the next SLOT emits it at
/// index 0), state KeysSampled with slots dk, hdr and ek (R7-16 guard).
pub fn m5_s10_3_sender_01() {
    for e in EPOCHS {
        for queue_len in [0usize, 1] {
            let what = format!("KeysUnsampled e={e} DUE queue={queue_len} rng ok");
            let mut b = party_in(BraidState::KeysUnsampled, e, &pair("sender 01"));
            let (seed, _dk, header, vector) = scripted_keys(&format!("sender 01 {e}"));
            let (mut rng, draws) = scripted(seed.expose().to_vec());
            let in_hot = b.hot;
            let o = ok(
                call(&b, &default_params(), queue_len, ev_due(), Some(&mut rng)),
                &what,
            );
            assert_eq!(draws.get(), 1, "{what}: one KeyGen draw");
            assert_kinds_set(&o, &[], &what);
            assert_eq!(o.state, Some(BraidState::KeysSampled), "{what}: next state");
            assert!(
                o.epoch.is_none() && o.auth.is_none(),
                "{what}: only the slots change"
            );
            assert_set(&o, &[SlotName::Dk, SlotName::Hdr, SlotName::Ek], &what);
            assert_clear(&o, &[], &what);
            assert_eq!(o.hot.emit_index, 0, "{what}: a new object arms at index 0");
            assert_eq!(
                o.hot.allowance_used, in_hot.allowance_used,
                "{what}: DUE seals nothing"
            );
            apply(o, &mut b);
            // The HDR object the machine built equals the test's own.
            let want = hdr_object(&auth_before(e), e, &header);
            assert_eq!(hdr_object_of(&b, &what), want, "{what}: header then MacHdr");
            assert_eq!(ek_object_of(&b, &what), vector, "{what}: the ek vector");
            // Emission of HDR(e) has started: the next SLOT emits it at index 0.
            let what = format!("{what}: the next SLOT emits HDR(e)");
            let o = ok(call0(&b, &default_params(), queue_len, ev_slot()), &what);
            let (id, index) = send_chunk(&o, &what);
            assert_eq!(
                id,
                own_object_id(e, ObjectKind::Hdr),
                "{what}: the HDR object id"
            );
            assert_eq!(index, 0, "{what}: the first chunk");
            assert_eq!(o.hot.allowance_used, 1, "{what}: the chunk counts");
        }
    }
}

/// Unit `m5-s10.3-sender-02` (line 844): KeysUnsampled/DUE with the RNG test
/// failed: `ShowError(BraidDueRngFailed)`, DUE stays pending (nothing drawn,
/// nothing changes), KeysUnsampled.
pub fn m5_s10_3_sender_02() {
    for e in EPOCHS {
        let what = format!("KeysUnsampled e={e} DUE rng failed (no source)");
        let b = party_in(BraidState::KeysUnsampled, e, &pair("sender 02"));
        let o = ok(call0(&b, &default_params(), 0, ev_due()), &what);
        assert_eq!(
            kinds(&o),
            vec![Kind::ShowError(ShowError::BraidDueRngFailed)],
            "{what}"
        );
        assert_no_change(&o, &what);
        let what = format!("KeysUnsampled e={e} DUE rng failed (checked source refuses)");
        let b = party_in(BraidState::KeysUnsampled, e, &pair("sender 02"));
        let (mut rng, draws) = scripted(vec![0x42u8; 64]);
        let o = ok(
            call(&b, &default_params(), 0, ev_due(), Some(&mut rng)),
            &what,
        );
        assert_eq!(
            kinds(&o),
            vec![Kind::ShowError(ShowError::BraidDueRngFailed)],
            "{what}"
        );
        assert_no_change(&o, &what);
        assert_eq!(draws.get(), 1, "{what}: the refused draw is still one draw");
    }
}

/// Unit `m5-s10.3-sender-03` (line 845): KeysUnsampled/Other (a repeated
/// ACK(CT2, e-1) included): `DropB01`, the state unchanged. SLOT and DUE have
/// no row here: they do nothing (line 837).
pub fn m5_s10_3_sender_03() {
    for e in EPOCHS {
        let f = pair("sender 03");
        let b = party_in(BraidState::KeysUnsampled, e, &f);
        for (what, ev) in [
            ("C(HDR, e)", ev_inc(e, ObjectKind::Hdr)),
            ("C(CT2, e)", ev_inc(e, ObjectKind::Ct2)),
            ("C(CT1, e-1)", ev_inc(e - 1, ObjectKind::Ct1)),
            ("A(CT1, e)", ev_ack(e, ObjectKind::Ct1)),
            (
                "A(CT2, e-1) again (line 845)",
                ev_ack(e - 1, ObjectKind::Ct2),
            ),
            ("A(CT2, e)", ev_ack(e, ObjectKind::Ct2)),
        ] {
            let what = format!("KeysUnsampled e={e} {what}");
            let o = ok(call0(&b, &default_params(), 0, ev), &what);
            assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
            assert_no_change(&o, &what);
        }
        let what = format!("KeysUnsampled e={e} SLOT (no row: nothing)");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        assert_kinds_set(&o, &[], &what);
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-s10.3-sender-04` (line 846): KeysSampled/SLOT: the next HDR(e)
/// chunk, `allowance_used` incremented by one, nothing else.
pub fn m5_s10_3_sender_04() {
    for e in EPOCHS {
        let f = pair("sender 04");
        let mut b = party_in(BraidState::KeysSampled, e, &f);
        for i in 0..3u8 {
            let what = format!("KeysSampled e={e} SLOT {}", i + 1);
            let in_hot = b.hot;
            let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
            let (id, index) = send_chunk(&o, &what);
            assert_eq!(
                id,
                own_object_id(e, ObjectKind::Hdr),
                "{what}: the HDR object id"
            );
            assert_eq!(index, in_hot.emit_index, "{what}: the armed index");
            assert_eq!(
                o.hot.emit_index,
                index.wrapping_add(1),
                "{what}: the index advances"
            );
            assert_eq!(
                o.hot.allowance_used,
                in_hot.allowance_used + 1,
                "{what}: allowance_used + 1"
            );
            assert_eq!(
                kinds(&o),
                vec![Kind::SendChunk(id, index)],
                "{what}: exactly the chunk"
            );
            apply(o, &mut b);
        }
    }
}

/// Unit `m5-s10.3-sender-05` (line 847): KeysSampled/C(CT1, e) for a chunk of
/// any index: transition 2, buffer only, HDR emission stops (the hdr slot is
/// cleared), EK emission starts (the next SLOT emits the EK id at index 0),
/// HeaderSent. No ACK is owed for a C chunk.
pub fn m5_s10_3_sender_05() {
    for e in EPOCHS {
        let f = pair("sender 05");
        let mut b = party_in(BraidState::KeysSampled, e, &f);
        b.hot.emit_index = 9; // any index: a C chunk of CT1 is "buffer only"
        let what = format!("KeysSampled e={e} C(CT1, e) index 9");
        let o = ok(
            call0(&b, &default_params(), 0, ev_inc(e, ObjectKind::Ct1)),
            &what,
        );
        assert_kinds_set(&o, &[Kind::StopEmitting], &what);
        assert_eq!(o.state, Some(BraidState::HeaderSent), "{what}: next state");
        assert_set(&o, &[], &what);
        assert_clear(&o, &[SlotName::Hdr], &what);
        assert!(owed(&o).is_empty(), "{what}: no ACK for a C chunk");
        apply(o, &mut b);
        let what = format!("{what}: EK emission has started");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        let (id, index) = send_chunk(&o, &what);
        assert_eq!(
            id,
            own_object_id(e, ObjectKind::Ek),
            "{what}: the EK object id"
        );
        assert_eq!(index, 0, "{what}: the new object starts at index 0");
    }
}

/// Unit `m5-s10.3-sender-06` (line 848): KeysSampled/C*(CT1, e): transitions 2
/// then 3: ct1 stored, `OweAck` for CT1(e), EK emission starts, Ct1Received.
pub fn m5_s10_3_sender_06() {
    for e in EPOCHS {
        let f = pair("sender 06");
        let mut b = party_in(BraidState::KeysSampled, e, &f);
        let what = format!("KeysSampled e={e} C*(CT1, e)");
        let o = ok(
            call0(
                &b,
                &default_params(),
                0,
                ev_done(e, ObjectKind::Ct1, &f.encap.ct1),
            ),
            &what,
        );
        assert_kinds_set(
            &o,
            &[
                Kind::OweAck(own_object_id(e, ObjectKind::Ct1)),
                Kind::StopEmitting,
            ],
            &what,
        );
        assert_eq!(o.state, Some(BraidState::Ct1Received), "{what}: next state");
        assert_set(&o, &[SlotName::Ct1], &what);
        assert_clear(&o, &[SlotName::Hdr], &what);
        apply(o, &mut b);
        assert_eq!(ct1_object_of(&b, &what), f.encap.ct1, "{what}: ct1 stored");
        let what = format!("{what}: the next SLOT emits EK(e)");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        let (id, _) = send_chunk(&o, &what);
        assert_eq!(
            id,
            own_object_id(e, ObjectKind::Ek),
            "{what}: the EK object id"
        );
    }
}

/// Unit `m5-s10.3-sender-07` (line 849): KeysSampled/Other: `DropB01`. SLOT
/// has a row here and still emits.
pub fn m5_s10_3_sender_07() {
    for e in EPOCHS {
        let f = pair("sender 07");
        let b = party_in(BraidState::KeysSampled, e, &f);
        for (what, ev) in [
            ("C(HDR, e)", ev_inc(e, ObjectKind::Hdr)),
            (
                "C*(HDR, e)",
                ev_done(
                    e,
                    ObjectKind::Hdr,
                    &hdr_object(&auth_before(e), e, &f.encap.header),
                ),
            ),
            ("C(EK, e)", ev_inc(e, ObjectKind::Ek)),
            ("C(CT1, e-1)", ev_inc(e - 1, ObjectKind::Ct1)),
            ("A(CT1, e)", ev_ack(e, ObjectKind::Ct1)),
            ("A(CT2, e)", ev_ack(e, ObjectKind::Ct2)),
        ] {
            let what = format!("KeysSampled e={e} {what}");
            let o = ok(call0(&b, &default_params(), 0, ev), &what);
            assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
            assert_no_change(&o, &what);
        }
    }
}

/// Unit `m5-s10.3-sender-08` (line 850): HeaderSent/SLOT: the next EK(e)
/// chunk of the armed index, `allowance_used` incremented by one.
pub fn m5_s10_3_sender_08() {
    for e in EPOCHS {
        let f = pair("sender 08");
        let mut b = party_in(BraidState::HeaderSent, e, &f);
        b.hot.emit_index = 7;
        let what = format!("HeaderSent e={e} SLOT");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        let (id, index) = send_chunk(&o, &what);
        assert_eq!(
            id,
            own_object_id(e, ObjectKind::Ek),
            "{what}: the EK object id"
        );
        assert_eq!(index, 7, "{what}: the armed index");
        assert_eq!(o.hot.allowance_used, 1, "{what}: the chunk counts");
        assert_eq!(
            kinds(&o),
            vec![Kind::SendChunk(id, index)],
            "{what}: exactly the chunk"
        );
        apply(o, &mut b);
    }
}

/// Unit `m5-s10.3-sender-09` (line 851): HeaderSent/C(CT1, e): buffer only,
/// HeaderSent, nothing changes and nothing is owed.
pub fn m5_s10_3_sender_09() {
    for e in EPOCHS {
        let f = pair("sender 09");
        let b = party_in(BraidState::HeaderSent, e, &f);
        let what = format!("HeaderSent e={e} C(CT1, e)");
        let o = ok(
            call0(&b, &default_params(), 0, ev_inc(e, ObjectKind::Ct1)),
            &what,
        );
        assert_kinds_set(&o, &[], &what);
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-s10.3-sender-10` (line 852): HeaderSent/C*(CT1, e): transition 3,
/// ct1 stored, `OweAck` for CT1(e), Ct1Received (EK emission continues: no
/// slot is cleared, no StopEmitting).
pub fn m5_s10_3_sender_10() {
    for e in EPOCHS {
        let f = pair("sender 10");
        let mut b = party_in(BraidState::HeaderSent, e, &f);
        let what = format!("HeaderSent e={e} C*(CT1, e)");
        let o = ok(
            call0(
                &b,
                &default_params(),
                0,
                ev_done(e, ObjectKind::Ct1, &f.encap.ct1),
            ),
            &what,
        );
        assert_kinds_set(
            &o,
            &[Kind::OweAck(own_object_id(e, ObjectKind::Ct1))],
            &what,
        );
        assert_eq!(o.state, Some(BraidState::Ct1Received), "{what}: next state");
        assert_set(&o, &[SlotName::Ct1], &what);
        assert_clear(&o, &[], &what);
        apply(o, &mut b);
        assert_eq!(ct1_object_of(&b, &what), f.encap.ct1, "{what}: ct1 stored");
    }
}

/// Unit `m5-s10.3-sender-11` (line 853): HeaderSent/Other: `DropB01`.
pub fn m5_s10_3_sender_11() {
    for e in EPOCHS {
        let f = pair("sender 11");
        let b = party_in(BraidState::HeaderSent, e, &f);
        for (what, ev) in [
            ("C(HDR, e)", ev_inc(e, ObjectKind::Hdr)),
            ("C(EK, e)", ev_inc(e, ObjectKind::Ek)),
            ("C(CT2, e)", ev_inc(e, ObjectKind::Ct2)),
            ("A(CT1, e-1)", ev_ack(e - 1, ObjectKind::Ct1)),
            ("A(CT2, e)", ev_ack(e, ObjectKind::Ct2)),
        ] {
            let what = format!("HeaderSent e={e} {what}");
            let o = ok(call0(&b, &default_params(), 0, ev), &what);
            assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
            assert_no_change(&o, &what);
        }
    }
}

/// Unit `m5-s10.3-sender-12` (line 854): Ct1Received/SLOT: the next EK(e)
/// chunk, `allowance_used` incremented by one.
pub fn m5_s10_3_sender_12() {
    for e in EPOCHS {
        let f = pair("sender 12");
        let mut b = party_in(BraidState::Ct1Received, e, &f);
        let what = format!("Ct1Received e={e} SLOT");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        let (id, index) = send_chunk(&o, &what);
        assert_eq!(
            id,
            own_object_id(e, ObjectKind::Ek),
            "{what}: the EK object id"
        );
        assert_eq!(index, 0, "{what}: the armed index");
        assert_eq!(o.hot.allowance_used, 1, "{what}: the chunk counts");
        apply(o, &mut b);
    }
}

/// Unit `m5-s10.3-sender-13` (line 855): Ct1Received/Late(CT1, e): `OweAck`
/// for CT1(e) again, the state unchanged (the Late chunk is never pushed, §11
/// item 2; the machine sees it as the `Late` verdict only).
pub fn m5_s10_3_sender_13() {
    for e in EPOCHS {
        let f = pair("sender 13");
        let b = party_in(BraidState::Ct1Received, e, &f);
        let what = format!("Ct1Received e={e} Late(CT1, e)");
        let o = ok(
            call0(&b, &default_params(), 0, ev_late(e, ObjectKind::Ct1)),
            &what,
        );
        assert_eq!(
            kinds(&o),
            vec![Kind::OweAck(own_object_id(e, ObjectKind::Ct1))],
            "{what}"
        );
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-s10.3-sender-14` (line 856): Ct1Received/C(CT2, e): transition 4,
/// buffer only, EK emission stops (the ek slot is cleared), state
/// EkSentCt1Received. A further SLOT sends nothing (that state has no SLOT
/// row, line 862).
pub fn m5_s10_3_sender_14() {
    for e in EPOCHS {
        let f = pair("sender 14");
        let mut b = party_in(BraidState::Ct1Received, e, &f);
        let what = format!("Ct1Received e={e} C(CT2, e)");
        let o = ok(
            call0(&b, &default_params(), 0, ev_inc(e, ObjectKind::Ct2)),
            &what,
        );
        assert_kinds_set(&o, &[Kind::StopEmitting], &what);
        assert_eq!(
            o.state,
            Some(BraidState::EkSentCt1Received),
            "{what}: next state"
        );
        assert_set(&o, &[], &what);
        assert_clear(&o, &[SlotName::Ek], &what);
        apply(o, &mut b);
        let what = format!("{what}: SLOT at EkSentCt1Received sends nothing");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        assert_kinds_set(&o, &[], &what);
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-s10.3-sender-15` (line 857): Ct1Received/C*(CT2, e): transitions 4
/// then the C*(CT2, e) row of EkSentCt1Received: `NoHeaderReceived` on a
/// passing `VfyCt`, `Halted` otherwise.
pub fn m5_s10_3_sender_15() {
    for e in EPOCHS {
        let f = pair("sender 15");
        // VfyCt passing: the CT2 object under the updated authenticator.
        let good = ct2_object(
            &auth_after(&auth_before(e), e, &f.encap.ss),
            e,
            &f.encap.ct1,
            &f.encap.ct2,
        );
        let mut b = party_in(BraidState::Ct1Received, e, &f);
        let what = format!("Ct1Received e={e} C*(CT2, e) VfyCt passing");
        let o = ok(
            call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Ct2, &good)),
            &what,
        );
        let (_, _, confirmed) = output_key(&o, &what);
        assert!(
            confirmed,
            "{what}: the key is confirmed at transition 5 (§10.4)"
        );
        assert_kinds_set(
            &o,
            &[
                Kind::OutputKey(e, true),
                Kind::OweAck(own_object_id(e, ObjectKind::Ct2)),
                Kind::EpochAdvanced(true),
            ],
            &what,
        );
        assert_eq!(
            o.state,
            Some(BraidState::NoHeaderReceived),
            "{what}: next state"
        );
        assert_eq!(o.epoch, Some(e + 1), "{what}: e := e + 1");
        assert_clear(&o, &[SlotName::Ek, SlotName::Dk], &what);
        apply(o, &mut b);

        // VfyCt failing: the updated authenticator is discarded and it halts.
        let bad = ct2_object(&auth_before(e + 9), e, &f.encap.ct1, &f.encap.ct2);
        let b = party_in(BraidState::Ct1Received, e, &pair("sender 15 bad"));
        let what = format!("Ct1Received e={e} C*(CT2, e) VfyCt failing");
        let o = ok(
            call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Ct2, &bad)),
            &what,
        );
        assert_halt(&o, table(FailureId::B04), &what);
    }
}

/// Unit `m5-s10.3-sender-16` (line 858): Ct1Received/Other: `DropB01` (a
/// repeated ACK(CT1, e) among the events: transitions 2 and 3 answered it).
pub fn m5_s10_3_sender_16() {
    for e in EPOCHS {
        let f = pair("sender 16");
        let b = party_in(BraidState::Ct1Received, e, &f);
        for (what, ev) in [
            ("C(HDR, e)", ev_inc(e, ObjectKind::Hdr)),
            ("C(EK, e)", ev_inc(e, ObjectKind::Ek)),
            ("C(CT2, e-1)", ev_inc(e - 1, ObjectKind::Ct2)),
            ("A(CT1, e) again", ev_ack(e, ObjectKind::Ct1)),
            ("A(CT2, e-1)", ev_ack(e - 1, ObjectKind::Ct2)),
        ] {
            let what = format!("Ct1Received e={e} {what}");
            let o = ok(call0(&b, &default_params(), 0, ev), &what);
            assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
            assert_no_change(&o, &what);
        }
    }
}

/// Unit `m5-s10.3-sender-17` (line 859): EkSentCt1Received/C(CT2, e): buffer
/// only, EkSentCt1Received.
pub fn m5_s10_3_sender_17() {
    for e in EPOCHS {
        let f = pair("sender 17");
        let b = party_in(BraidState::EkSentCt1Received, e, &f);
        let what = format!("EkSentCt1Received e={e} C(CT2, e)");
        let o = ok(
            call0(&b, &default_params(), 0, ev_inc(e, ObjectKind::Ct2)),
            &what,
        );
        assert_kinds_set(&o, &[], &what);
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-s10.3-sender-18` (line 860): EkSentCt1Received/C*(CT2, e) with
/// `VfyCt` passing on the updated authenticator: transition 5 in full:
/// `Decaps`, K = `KDF_OK(ss, e)`, the updated authenticator kept,
/// `OutputKey { confirmed: true }`, dk cleared, `OweAck` for CT2(e),
/// e := e + 1, NoHeaderReceived, `EpochAdvanced { reseed: true }`. Guard
/// order at this transition (B-05, R-05, B-04) is `m5-halt-order-at-
/// transition-5`.
pub fn m5_s10_3_sender_18() {
    for e in EPOCHS {
        let f = pair("sender 18");
        let good = ct2_object(
            &auth_after(&auth_before(e), e, &f.encap.ss),
            e,
            &f.encap.ct1,
            &f.encap.ct2,
        );
        let mut b = party_in(BraidState::EkSentCt1Received, e, &f);
        let what = format!("EkSentCt1Received e={e} C*(CT2, e) VfyCt passing");
        let o = ok(
            call0(&b, &default_params(), 1, ev_done(e, ObjectKind::Ct2, &good)),
            &what,
        );
        let (ke, k, confirmed) = output_key(&o, &what);
        assert_eq!(ke, e, "{what}: the key is named by its epoch");
        assert!(confirmed, "{what}: confirmed at transition 5 (§10.4)");
        assert_eq!(
            k,
            *own_k(&f.encap.ss, e).expose(),
            "{what}: K = KDF_OK(ss, e)"
        );
        assert_kinds_set(
            &o,
            &[
                Kind::OutputKey(e, true),
                Kind::OweAck(own_object_id(e, ObjectKind::Ct2)),
                Kind::EpochAdvanced(true),
            ],
            &what,
        );
        assert_eq!(
            o.state,
            Some(BraidState::NoHeaderReceived),
            "{what}: next state"
        );
        assert_eq!(o.epoch, Some(e + 1), "{what}: e := e + 1");
        assert_set(&o, &[], &what);
        assert_clear(&o, &[SlotName::Dk], &what);
        let committed = o
            .auth
            .as_ref()
            .unwrap_or_else(|| panic!("{what}: the updated authenticator is kept"));
        assert!(
            same_auth(
                committed,
                &auth_after(&auth_before(e), e, &f.encap.ss),
                e,
                &f.encap.header
            ),
            "{what}: the kept authenticator is updated(e, K)"
        );
        apply(o, &mut b);
        assert!(
            b.cold.slots.dk.is_none(),
            "{what}: dk erased at transition 5"
        );
        assert_eq!(b.cold.epoch, e + 1, "{what}: the epoch moved");
    }
}

/// Unit `m5-s10.3-sender-19` (line 861): EkSentCt1Received/C*(CT2, e) with
/// `VfyCt` failing: the updated authenticator is discarded, `Halt(Table(B04))`,
/// no key output.
pub fn m5_s10_3_sender_19() {
    for e in EPOCHS {
        let f = pair("sender 19");
        let bad = ct2_object(&auth_before(e + 9), e, &f.encap.ct1, &f.encap.ct2);
        let b = party_in(BraidState::EkSentCt1Received, e, &f);
        let what = format!("EkSentCt1Received e={e} C*(CT2, e) VfyCt failing");
        let o = ok(
            call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Ct2, &bad)),
            &what,
        );
        assert_halt(&o, table(FailureId::B04), &what);
        assert!(
            o.effects
                .iter()
                .all(|e| !matches!(e, cairn_core::braid::BraidEffect::OutputKey { .. })),
            "{what}: no key output"
        );
        let _ = RuledFailure::R05; // named by m5-halt-order-at-transition-5
    }
}

/// Unit `m5-s10.3-sender-20` (line 862): EkSentCt1Received/Other: `DropB01`
/// for a frame; a SLOT sends nothing (no SLOT row; line 862 "(SLOT here sends
/// nothing)").
pub fn m5_s10_3_sender_20() {
    for e in EPOCHS {
        let f = pair("sender 20");
        let b = party_in(BraidState::EkSentCt1Received, e, &f);
        for (what, ev) in [
            ("C(HDR, e)", ev_inc(e, ObjectKind::Hdr)),
            ("C(EK, e)", ev_inc(e, ObjectKind::Ek)),
            ("C(CT1, e)", ev_inc(e, ObjectKind::Ct1)),
            ("Late(CT2, e)", ev_late(e, ObjectKind::Ct2)),
            ("A(CT1, e)", ev_ack(e, ObjectKind::Ct1)),
            ("A(CT2, e-1)", ev_ack(e - 1, ObjectKind::Ct2)),
        ] {
            let what = format!("EkSentCt1Received e={e} {what}");
            let o = ok(call0(&b, &default_params(), 0, ev), &what);
            assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
            assert_no_change(&o, &what);
        }
        let what = format!("EkSentCt1Received e={e} SLOT sends nothing");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        assert_kinds_set(&o, &[], &what);
        assert_no_change(&o, &what);
    }
}
