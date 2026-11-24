//! M5a units: the 25 rows of the §10.3 ek-receiving table (lines 866 to 892
//! of `docs/spec/cairn-wire-v0.3.md`), each as a pure transition of
//! `cairn_core::braid::on_event` (plan 2026-11-21, 4.4). Rulings and
//! conventions: `stages/02_build/loop/m5a/progress.md` and `m5a/support.rs`.
//!
//! A hash-passing EK object is the real vector of the fixture pair (the
//! pair's premise asserts hek = SHA3-256 of vector then seed); a
//! hash-failing one flips one byte, and the test asserts its premise (the
//! hash really differs) before use. The CT2 object the machine must build at
//! transitions 11 and 12 is `ct2` then `MacCt` under the updated
//! authenticator, which the fixture computes with its own encapsulation.

use cairn_core::braid::{BraidState, ObjectKind, SlotName};
use cairn_core::{FailureId, ShowError};
use cairn_primitives::mlkem768_inc::{encaps1_derand, CT1_LEN, ENCAPS_SEED_LEN, HEADER_LEN};
use cairn_primitives::SecretBytes;

use crate::support::*;

const EPOCHS: [u64; 2] = [3, 4];

/// The receiver's expected encapsulation for `name` (the transition-7 row
/// draws ENCAPS_SEED_LEN bytes; the test scripts them and recomputes).
fn scripted_encaps(name: &str, header: &[u8; HEADER_LEN]) -> ([u8; CT1_LEN], [u8; 32]) {
    let mut m = [0u8; ENCAPS_SEED_LEN];
    m.copy_from_slice(&marker32(name));
    let (ct1, _state, ss) = encaps1_derand(header, &SecretBytes::new(m)).expect("encaps1");
    (ct1, *ss.expose())
}

/// Unit `m5-s10.3-receiver-01` (line 868): NoHeaderReceived/C(HDR, e): buffer
/// only, NoHeaderReceived.
pub fn m5_s10_3_receiver_01() {
    for e in EPOCHS {
        let f = pair("receiver 01");
        let b = party_in(BraidState::NoHeaderReceived, e, &f);
        let what = format!("NoHeaderReceived e={e} C(HDR, e)");
        let o = ok(
            call0(&b, &default_params(), 0, ev_inc(e, ObjectKind::Hdr)),
            &what,
        );
        assert_kinds_set(&o, &[], &what);
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-s10.3-receiver-02` (line 869): NoHeaderReceived/C*(HDR, e) with
/// `VfyHdr` passing: transition 6, the header stored, HeaderReceived, no
/// Encaps1 and no key output (R7-15).
pub fn m5_s10_3_receiver_02() {
    for e in EPOCHS {
        let f = pair("receiver 02");
        let good = hdr_object(&auth_before(e), e, &f.encap.header);
        let mut b = party_in(BraidState::NoHeaderReceived, e, &f);
        let what = format!("NoHeaderReceived e={e} C*(HDR, e) VfyHdr passing");
        let o = ok(
            call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Hdr, &good)),
            &what,
        );
        assert_kinds_set(&o, &[], &what);
        assert_eq!(
            o.state,
            Some(BraidState::HeaderReceived),
            "{what}: next state"
        );
        assert_set(&o, &[SlotName::Hdr], &what);
        assert_clear(&o, &[], &what);
        assert!(
            o.effects
                .iter()
                .all(|e| !matches!(e, cairn_core::braid::BraidEffect::OutputKey { .. })),
            "{what}: no key at transition 6"
        );
        apply(o, &mut b);
        assert_eq!(
            header_of(&b, &what),
            f.encap.header,
            "{what}: the header stored"
        );
    }
}

/// Unit `m5-s10.3-receiver-03` (line 870): NoHeaderReceived/C*(HDR, e) with
/// `VfyHdr` failing: `Halt(Table(B02))`, nothing stored.
pub fn m5_s10_3_receiver_03() {
    for e in EPOCHS {
        let f = pair("receiver 03");
        let bad = hdr_object(&auth_before(e + 9), e, &f.encap.header);
        let b = party_in(BraidState::NoHeaderReceived, e, &f);
        let what = format!("NoHeaderReceived e={e} C*(HDR, e) VfyHdr failing");
        let o = ok(
            call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Hdr, &bad)),
            &what,
        );
        assert_halt(&o, table(FailureId::B02), &what);
    }
}

/// Unit `m5-s10.3-receiver-04` (line 871): NoHeaderReceived/Late(CT2, e-1):
/// `OweAck` for CT2(e-1) again, the state unchanged (the Late chunk is never
/// pushed, §11 item 2).
pub fn m5_s10_3_receiver_04() {
    for e in EPOCHS {
        let f = pair("receiver 04");
        let b = party_in(BraidState::NoHeaderReceived, e, &f);
        let what = format!("NoHeaderReceived e={e} Late(CT2, e-1)");
        let o = ok(
            call0(&b, &default_params(), 0, ev_late(e - 1, ObjectKind::Ct2)),
            &what,
        );
        assert_eq!(
            kinds(&o),
            vec![Kind::OweAck(own_object_id(e - 1, ObjectKind::Ct2))],
            "{what}"
        );
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-s10.3-receiver-05` (line 872): NoHeaderReceived/Other: `DropB01`.
pub fn m5_s10_3_receiver_05() {
    for e in EPOCHS {
        let f = pair("receiver 05");
        let b = party_in(BraidState::NoHeaderReceived, e, &f);
        for (what, ev) in [
            ("C(EK, e)", ev_inc(e, ObjectKind::Ek)),
            ("C(CT1, e)", ev_inc(e, ObjectKind::Ct1)),
            ("C(HDR, e-1)", ev_inc(e - 1, ObjectKind::Hdr)),
            ("Late(HDR, e)", ev_late(e, ObjectKind::Hdr)),
            ("A(CT1, e)", ev_ack(e, ObjectKind::Ct1)),
            ("A(CT2, e)", ev_ack(e, ObjectKind::Ct2)),
        ] {
            let what = format!("NoHeaderReceived e={e} {what}");
            let o = ok(call0(&b, &default_params(), 0, ev), &what);
            assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
            assert_no_change(&o, &what);
        }
    }
}

/// Unit `m5-s10.3-receiver-06` (line 873): HeaderReceived/SLOT with fewer
/// than two queued keys and the RNG passing: transition 7 in full: Encaps1,
/// K = `KDF_OK(ss, e)`, the authenticator updated, `OutputKey { confirmed:
/// false }`, CT1(e) emission starts with its first chunk, Ct1Sampled (R7-15,
/// R7-16).
pub fn m5_s10_3_receiver_06() {
    for e in EPOCHS {
        for queue_len in [0usize, 1] {
            let f = pair("receiver 06");
            let (ct1, ss) = scripted_encaps(&format!("receiver 06 {e}"), &f.encap.header);
            let mut m = [0u8; ENCAPS_SEED_LEN];
            m.copy_from_slice(&marker32(&format!("receiver 06 {e}")));
            let (mut rng, draws) = scripted(m.to_vec());
            let mut b = party_in(BraidState::HeaderReceived, e, &f);
            let what = format!("HeaderReceived e={e} SLOT queue={queue_len} rng ok");
            let o = ok(
                call(&b, &default_params(), queue_len, ev_slot(), Some(&mut rng)),
                &what,
            );
            assert_eq!(draws.get(), 1, "{what}: one Encaps1 draw");
            let (ke, k, confirmed) = output_key(&o, &what);
            assert_eq!(ke, e, "{what}: the key is named by its epoch");
            assert!(!confirmed, "{what}: unconfirmed at transition 7 (§10.4)");
            assert_eq!(
                k,
                *own_k(&SecretBytes::new(ss), e).expose(),
                "{what}: K = KDF_OK(ss, e)"
            );
            let (id, index) = send_chunk(&o, &what);
            assert_eq!(
                id,
                own_object_id(e, ObjectKind::Ct1),
                "{what}: CT1 emission"
            );
            assert_eq!(index, 0, "{what}: the first CT1 chunk");
            assert_eq!(
                o.hot.allowance_used, 1,
                "{what}: the first chunk counts (R7-15)"
            );
            assert_kinds_set(
                &o,
                &[Kind::OutputKey(e, false), Kind::SendChunk(id, index)],
                &what,
            );
            assert_eq!(o.state, Some(BraidState::Ct1Sampled), "{what}: next state");
            assert_set(&o, &[SlotName::Encaps, SlotName::Ct1], &what);
            let committed = o
                .auth
                .as_ref()
                .unwrap_or_else(|| panic!("{what}: Update(e, K) is committed"));
            assert!(
                same_auth(
                    committed,
                    &auth_after(&auth_before(e), e, &SecretBytes::new(ss)),
                    e,
                    &f.encap.header
                ),
                "{what}: the committed authenticator is updated(e, K)"
            );
            apply(o, &mut b);
            assert_eq!(
                ct1_object_of(&b, &what),
                ct1,
                "{what}: the CT1 object is Encaps1's ct1"
            );
        }
    }
}

/// Unit `m5-s10.3-receiver-07` (line 874): HeaderReceived/SLOT with the RNG
/// test failed: `ShowError(BraidSlotRngFailed)`, nothing sent, no allowance
/// used, HeaderReceived.
pub fn m5_s10_3_receiver_07() {
    for e in EPOCHS {
        let what = format!("HeaderReceived e={e} SLOT rng failed (no source)");
        let b = party_in(BraidState::HeaderReceived, e, &pair("receiver 07"));
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        assert_eq!(
            kinds(&o),
            vec![Kind::ShowError(ShowError::BraidSlotRngFailed)],
            "{what}"
        );
        assert_no_change(&o, &what);
        assert_eq!(o.hot.allowance_used, 0, "{what}: no allowance used");

        let what = format!("HeaderReceived e={e} SLOT rng failed (checked source refuses)");
        let b = party_in(BraidState::HeaderReceived, e, &pair("receiver 07"));
        let (mut rng, _) = scripted(vec![0x42u8; ENCAPS_SEED_LEN]);
        let o = ok(
            call(&b, &default_params(), 0, ev_slot(), Some(&mut rng)),
            &what,
        );
        assert_eq!(
            kinds(&o),
            vec![Kind::ShowError(ShowError::BraidSlotRngFailed)],
            "{what}"
        );
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-s10.3-receiver-08` (line 875): HeaderReceived/Late(CT2, e-1):
/// `OweAck` for CT2(e-1) again, the state unchanged.
pub fn m5_s10_3_receiver_08() {
    for e in EPOCHS {
        let f = pair("receiver 08");
        let b = party_in(BraidState::HeaderReceived, e, &f);
        let what = format!("HeaderReceived e={e} Late(CT2, e-1)");
        let o = ok(
            call0(&b, &default_params(), 0, ev_late(e - 1, ObjectKind::Ct2)),
            &what,
        );
        assert_eq!(
            kinds(&o),
            vec![Kind::OweAck(own_object_id(e - 1, ObjectKind::Ct2))],
            "{what}"
        );
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-s10.3-receiver-09` (line 876): HeaderReceived/Other: `DropB01`.
pub fn m5_s10_3_receiver_09() {
    for e in EPOCHS {
        let f = pair("receiver 09");
        let b = party_in(BraidState::HeaderReceived, e, &f);
        for (what, ev) in [
            ("C(HDR, e) again", ev_inc(e, ObjectKind::Hdr)),
            ("C(EK, e)", ev_inc(e, ObjectKind::Ek)),
            ("C(CT1, e)", ev_inc(e, ObjectKind::Ct1)),
            ("A(CT1, e)", ev_ack(e, ObjectKind::Ct1)),
            ("A(CT2, e)", ev_ack(e, ObjectKind::Ct2)),
        ] {
            let what = format!("HeaderReceived e={e} {what}");
            let o = ok(call0(&b, &default_params(), 0, ev), &what);
            assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
            assert_no_change(&o, &what);
        }
    }
}

/// Unit `m5-s10.3-receiver-10` (line 877): Ct1Sampled/SLOT: the next CT1(e)
/// chunk, `allowance_used` incremented by one.
pub fn m5_s10_3_receiver_10() {
    for e in EPOCHS {
        let f = pair("receiver 10");
        let mut b = party_in(BraidState::Ct1Sampled, e, &f);
        b.hot.emit_index = 4;
        let what = format!("Ct1Sampled e={e} SLOT");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        let (id, index) = send_chunk(&o, &what);
        assert_eq!(
            id,
            own_object_id(e, ObjectKind::Ct1),
            "{what}: the CT1 object id"
        );
        assert_eq!(index, 4, "{what}: the armed index");
        assert_eq!(o.hot.allowance_used, 1, "{what}: the chunk counts");
        apply(o, &mut b);
    }
}

/// Unit `m5-s10.3-receiver-11` (line 878): Ct1Sampled/C(EK, e): buffer only,
/// Ct1Sampled.
pub fn m5_s10_3_receiver_11() {
    for e in EPOCHS {
        let f = pair("receiver 11");
        let b = party_in(BraidState::Ct1Sampled, e, &f);
        let what = format!("Ct1Sampled e={e} C(EK, e)");
        let o = ok(
            call0(&b, &default_params(), 0, ev_inc(e, ObjectKind::Ek)),
            &what,
        );
        assert_kinds_set(&o, &[], &what);
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-s10.3-receiver-12` (line 879): Ct1Sampled/C*(EK, e) with the hash
/// of ek_vector then ek_seed equal to hek: transition 10, the ek vector
/// stored, EkReceivedCt1Sampled.
pub fn m5_s10_3_receiver_12() {
    for e in EPOCHS {
        let f = pair("receiver 12");
        let mut b = party_in(BraidState::Ct1Sampled, e, &f);
        let what = format!("Ct1Sampled e={e} C*(EK, e) hash equal");
        let o = ok(
            call0(
                &b,
                &default_params(),
                0,
                ev_done(e, ObjectKind::Ek, &f.encap.vector),
            ),
            &what,
        );
        assert_kinds_set(&o, &[], &what);
        assert_eq!(
            o.state,
            Some(BraidState::EkReceivedCt1Sampled),
            "{what}: next state"
        );
        assert_set(&o, &[SlotName::Ek], &what);
        assert_clear(&o, &[], &what);
        apply(o, &mut b);
        assert_eq!(
            ek_object_of(&b, &what),
            f.encap.vector,
            "{what}: the ek vector stored"
        );
    }
}

/// Unit `m5-s10.3-receiver-13` (line 880): Ct1Sampled/C*(EK, e) with the hash
/// differing: `Halt(Table(B03))`, nothing stored (no Encaps1 state is
/// touched: this row precedes Encaps2).
pub fn m5_s10_3_receiver_13() {
    for e in EPOCHS {
        let f = pair("receiver 13");
        let mut bad = f.encap.vector;
        bad[0] ^= 1;
        // Premise: the flipped vector really hashes differently.
        let hek = cairn_primitives::hash::sha3_256(&[&bad, &f.encap.header[..32]]);
        assert_ne!(
            hek,
            f.encap.header[32..],
            "premise: the flipped vector changes the hash"
        );
        let b = party_in(BraidState::Ct1Sampled, e, &f);
        let what = format!("Ct1Sampled e={e} C*(EK, e) hash differing");
        let o = ok(
            call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Ek, &bad)),
            &what,
        );
        assert_halt(&o, table(FailureId::B03), &what);
    }
}

/// Unit `m5-s10.3-receiver-14` (line 881): Ct1Sampled/A(CT1, e): transition 8,
/// CT1 emission stops (`StopEmitting`), Ct1Acknowledged, no slot changes.
pub fn m5_s10_3_receiver_14() {
    for e in EPOCHS {
        let f = pair("receiver 14");
        let mut b = party_in(BraidState::Ct1Sampled, e, &f);
        let what = format!("Ct1Sampled e={e} A(CT1, e)");
        let o = ok(
            call0(&b, &default_params(), 0, ev_ack(e, ObjectKind::Ct1)),
            &what,
        );
        assert_kinds_set(&o, &[Kind::StopEmitting], &what);
        assert_eq!(
            o.state,
            Some(BraidState::Ct1Acknowledged),
            "{what}: next state"
        );
        assert_set(&o, &[], &what);
        assert_clear(&o, &[], &what);
        apply(o, &mut b);
    }
}

/// Unit `m5-s10.3-receiver-15` (line 882): Ct1Sampled/Other, an HDR chunk
/// included: `DropB01`, never a halt (the review's e16: an authentic header
/// object arriving here is dropped, not verified).
pub fn m5_s10_3_receiver_15() {
    for e in EPOCHS {
        let f = pair("receiver 15");
        let hdr_obj = hdr_object(&auth_before(e), e, &f.encap.header);
        let b = party_in(BraidState::Ct1Sampled, e, &f);
        for (what, ev) in [
            ("C(HDR, e)", ev_inc(e, ObjectKind::Hdr)),
            ("C*(HDR, e)", ev_done(e, ObjectKind::Hdr, &hdr_obj)),
            ("C(CT2, e)", ev_inc(e, ObjectKind::Ct2)),
            ("A(CT2, e)", ev_ack(e, ObjectKind::Ct2)),
            ("A(CT1, e-1)", ev_ack(e - 1, ObjectKind::Ct1)),
        ] {
            let what = format!("Ct1Sampled e={e} {what}");
            let o = ok(call0(&b, &default_params(), 0, ev), &what);
            assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
            assert_no_change(&o, &what);
        }
    }
}

/// Unit `m5-s10.3-receiver-16` (line 883): Ct1Acknowledged/C(EK, e): buffer
/// only, Ct1Acknowledged.
pub fn m5_s10_3_receiver_16() {
    for e in EPOCHS {
        let f = pair("receiver 16");
        let b = party_in(BraidState::Ct1Acknowledged, e, &f);
        let what = format!("Ct1Acknowledged e={e} C(EK, e)");
        let o = ok(
            call0(&b, &default_params(), 0, ev_inc(e, ObjectKind::Ek)),
            &what,
        );
        assert_kinds_set(&o, &[], &what);
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-s10.3-receiver-17` (line 884): Ct1Acknowledged/C*(EK, e) with the
/// hash equal: transition 11: Encaps2, `MacCt`, the Encaps1 state cleared,
/// CT2(e) emission starts (the first chunk goes out at the next SLOT),
/// Ct2Sampled.
pub fn m5_s10_3_receiver_17() {
    for e in EPOCHS {
        let f = pair("receiver 17");
        let mut b = party_in(BraidState::Ct1Acknowledged, e, &f);
        let what = format!("Ct1Acknowledged e={e} C*(EK, e) hash equal");
        let o = ok(
            call0(
                &b,
                &default_params(),
                0,
                ev_done(e, ObjectKind::Ek, &f.encap.vector),
            ),
            &what,
        );
        assert_kinds_set(&o, &[], &what);
        assert_eq!(o.state, Some(BraidState::Ct2Sampled), "{what}: next state");
        assert_set(&o, &[SlotName::Ct2], &what);
        assert_clear(&o, &[SlotName::Encaps], &what);
        apply(o, &mut b);
        let want = ct2_object(
            &auth_after(&auth_before(e), e, &f.encap.ss),
            e,
            &f.encap.ct1,
            &f.encap.ct2,
        );
        assert_eq!(
            ct2_object_of(&b, &what),
            want,
            "{what}: ct2 then MacCt under the updated authenticator"
        );
        let what = format!("{what}: the next SLOT emits CT2(e) at index 0");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        let (id, index) = send_chunk(&o, &what);
        assert_eq!(
            id,
            own_object_id(e, ObjectKind::Ct2),
            "{what}: the CT2 object id"
        );
        assert_eq!(index, 0, "{what}: the first chunk of the armed object");
    }
}

/// Unit `m5-s10.3-receiver-18` (line 885): Ct1Acknowledged/C*(EK, e) with the
/// hash differing: `Halt(Table(B03))`, the Encaps1 state kept (a failing row
/// changes nothing).
pub fn m5_s10_3_receiver_18() {
    for e in EPOCHS {
        let f = pair("receiver 18");
        let mut bad = f.encap.vector;
        bad[17] ^= 1;
        let hek = cairn_primitives::hash::sha3_256(&[&bad, &f.encap.header[..32]]);
        assert_ne!(
            hek,
            f.encap.header[32..],
            "premise: the flipped vector changes the hash"
        );
        let b = party_in(BraidState::Ct1Acknowledged, e, &f);
        let what = format!("Ct1Acknowledged e={e} C*(EK, e) hash differing");
        let o = ok(
            call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Ek, &bad)),
            &what,
        );
        assert_halt(&o, table(FailureId::B03), &what);
    }
}

/// Unit `m5-s10.3-receiver-19` (line 886): Ct1Acknowledged/Other, a repeated
/// A(CT1, e) included: `DropB01`.
pub fn m5_s10_3_receiver_19() {
    for e in EPOCHS {
        let f = pair("receiver 19");
        let b = party_in(BraidState::Ct1Acknowledged, e, &f);
        for (what, ev) in [
            ("A(CT1, e) again (line 886)", ev_ack(e, ObjectKind::Ct1)),
            ("C(HDR, e)", ev_inc(e, ObjectKind::Hdr)),
            ("C(CT1, e)", ev_inc(e, ObjectKind::Ct1)),
            ("A(CT2, e)", ev_ack(e, ObjectKind::Ct2)),
        ] {
            let what = format!("Ct1Acknowledged e={e} {what}");
            let o = ok(call0(&b, &default_params(), 0, ev), &what);
            assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
            assert_no_change(&o, &what);
        }
    }
}

/// Unit `m5-s10.3-receiver-20` (line 887): EkReceivedCt1Sampled/SLOT: the
/// next CT1(e) chunk, `allowance_used` incremented by one.
pub fn m5_s10_3_receiver_20() {
    for e in EPOCHS {
        let f = pair("receiver 20");
        let mut b = party_in(BraidState::EkReceivedCt1Sampled, e, &f);
        let what = format!("EkReceivedCt1Sampled e={e} SLOT");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        let (id, index) = send_chunk(&o, &what);
        assert_eq!(
            id,
            own_object_id(e, ObjectKind::Ct1),
            "{what}: the CT1 object id"
        );
        assert_eq!(index, 0, "{what}: the armed index");
        assert_eq!(o.hot.allowance_used, 1, "{what}: the chunk counts");
        apply(o, &mut b);
    }
}

/// Unit `m5-s10.3-receiver-21` (line 888): EkReceivedCt1Sampled/A(CT1, e):
/// transition 12: Encaps2, `MacCt`, the Encaps1 state cleared, CT2(e)
/// emission starts, Ct2Sampled.
pub fn m5_s10_3_receiver_21() {
    for e in EPOCHS {
        let f = pair("receiver 21");
        let mut b = party_in(BraidState::EkReceivedCt1Sampled, e, &f);
        let what = format!("EkReceivedCt1Sampled e={e} A(CT1, e)");
        let o = ok(
            call0(&b, &default_params(), 0, ev_ack(e, ObjectKind::Ct1)),
            &what,
        );
        assert_kinds_set(&o, &[], &what);
        assert_eq!(o.state, Some(BraidState::Ct2Sampled), "{what}: next state");
        assert_set(&o, &[SlotName::Ct2], &what);
        assert_clear(&o, &[SlotName::Encaps], &what);
        apply(o, &mut b);
        let want = ct2_object(
            &auth_after(&auth_before(e), e, &f.encap.ss),
            e,
            &f.encap.ct1,
            &f.encap.ct2,
        );
        assert_eq!(ct2_object_of(&b, &what), want, "{what}: ct2 then MacCt");
    }
}

/// Unit `m5-s10.3-receiver-22` (line 889): EkReceivedCt1Sampled/Other:
/// `DropB01`.
pub fn m5_s10_3_receiver_22() {
    for e in EPOCHS {
        let f = pair("receiver 22");
        let b = party_in(BraidState::EkReceivedCt1Sampled, e, &f);
        for (what, ev) in [
            ("C(HDR, e)", ev_inc(e, ObjectKind::Hdr)),
            ("C(CT2, e)", ev_inc(e, ObjectKind::Ct2)),
            ("A(CT1, e-1)", ev_ack(e - 1, ObjectKind::Ct1)),
            ("A(CT2, e)", ev_ack(e, ObjectKind::Ct2)),
        ] {
            let what = format!("EkReceivedCt1Sampled e={e} {what}");
            let o = ok(call0(&b, &default_params(), 0, ev), &what);
            assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
            assert_no_change(&o, &what);
        }
    }
}

/// Unit `m5-s10.3-receiver-23` (line 890): Ct2Sampled/SLOT: the next CT2(e)
/// chunk, `allowance_used` incremented by one.
pub fn m5_s10_3_receiver_23() {
    for e in EPOCHS {
        let f = pair("receiver 23");
        let mut b = party_in(BraidState::Ct2Sampled, e, &f);
        let what = format!("Ct2Sampled e={e} SLOT");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        let (id, index) = send_chunk(&o, &what);
        assert_eq!(
            id,
            own_object_id(e, ObjectKind::Ct2),
            "{what}: the CT2 object id"
        );
        assert_eq!(index, 0, "{what}: the armed index");
        assert_eq!(o.hot.allowance_used, 1, "{what}: the chunk counts");
        apply(o, &mut b);
    }
}

/// Unit `m5-s10.3-receiver-24` (line 891): Ct2Sampled/A(CT2, e) and
/// Ct2Sampled/ABS(e): transition 13: `Confirm { epoch: e }`, e := e + 1,
/// KeysUnsampled, `EpochAdvanced { reseed: true }`; the CT2 slot cleared.
pub fn m5_s10_3_receiver_24() {
    for e in EPOCHS {
        for (label, ev) in [
            ("A(CT2, e)", ev_ack(e, ObjectKind::Ct2)),
            ("ABS(e)", ev_abs(e)),
        ] {
            let f = pair(&format!("receiver 24 {label}"));
            let mut b = party_in(BraidState::Ct2Sampled, e, &f);
            let what = format!("Ct2Sampled e={e} {label}");
            let o = ok(call0(&b, &default_params(), 1, ev), &what);
            assert_eq!(
                confirm_epoch(&o, &what),
                e,
                "{what}: Confirm {{ epoch: e }}"
            );
            assert_kinds_set(&o, &[Kind::Confirm(e), Kind::EpochAdvanced(true)], &what);
            assert_eq!(
                o.state,
                Some(BraidState::KeysUnsampled),
                "{what}: next state"
            );
            assert_eq!(o.epoch, Some(e + 1), "{what}: e := e + 1");
            assert_clear(&o, &[SlotName::Ct2], &what);
            apply(o, &mut b);
        }
    }
}

/// Unit `m5-s10.3-receiver-25` (line 892): Ct2Sampled/Other: `DropB01`.
pub fn m5_s10_3_receiver_25() {
    for e in EPOCHS {
        let f = pair("receiver 25");
        let b = party_in(BraidState::Ct2Sampled, e, &f);
        for (what, ev) in [
            ("C(HDR, e)", ev_inc(e, ObjectKind::Hdr)),
            ("C(EK, e)", ev_inc(e, ObjectKind::Ek)),
            ("C(CT1, e)", ev_inc(e, ObjectKind::Ct1)),
            ("A(CT1, e)", ev_ack(e, ObjectKind::Ct1)),
            ("A(CT2, e-1)", ev_ack(e - 1, ObjectKind::Ct2)),
            ("ABS(e-1)", ev_abs(e - 1)),
        ] {
            let what = format!("Ct2Sampled e={e} {what}");
            let o = ok(call0(&b, &default_params(), 0, ev), &what);
            assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
            assert_no_change(&o, &what);
        }
    }
}
