//! M5a units: the machine rules of plan 2026-11-21, 4.4 (§10.1 to §10.5 and
//! the rulings), each at the machine level through `braid::on_event`,
//! `braid::init`, `due` and `note_user_frame_sent`. Expected values are the
//! test's own: the §10.2 object tables through `spec::frame_total`, the
//! object identifier formula and the ek-sender parity parsed from the frozen
//! text, the authenticator chain computed with test-held ML-KEM secrets, and
//! the four info strings built from §10.1 and the §3 registry. Rulings:
//! `stages/02_build/loop/m5a/progress.md`.

use cairn_conformance::record_bounds::braid_info_suffixes;
use cairn_conformance::spec;
use cairn_core::braid::{self, BraidState, ObjectKind, SlotName};
use cairn_core::{Authenticator, FailureId, Role, RuledFailure, ShowError};
use cairn_primitives::mlkem768_inc::{keygen_derand, HEADER_LEN};
use cairn_primitives::{hkdf_expand_sha256, hkdf_extract_sha256, hmac_sha256, SecretBytes};

use crate::support::*;

const SPEC: &str = include_str!("../../../docs/spec/cairn-wire-v0.3.md");

/// Unit `m5-object-id` (line 829): `object_id(e, kind)` is
/// `(epoch mod 2^14) * 4 + kind` for e in {1, 2, 2^14 - 1, 2^14, 2^64 - 1} and
/// all four kinds, and `object_kind_of` inverts it.
pub fn m5_object_id() {
    ten_three_tables(); // premise: the state tables are where the rows say
    for e in [1u64, 2, (1 << 14) - 1, 1 << 14, u64::MAX] {
        for kind in [
            ObjectKind::Hdr,
            ObjectKind::Ek,
            ObjectKind::Ct1,
            ObjectKind::Ct2,
        ] {
            let want = own_object_id(e, kind);
            assert_eq!(
                braid::object_id(e, kind),
                want,
                "object_id({e}, {kind:?}) (line 829)"
            );
            let f = object_id_formula();
            assert_eq!(
                braid::object_kind_of(want),
                (u16::try_from(e % f.modulus).expect("14 bits"), kind),
                "object_kind_of({want}) (line 829)"
            );
        }
    }
}

/// Unit `m5-object-sizes-equal-frames` (§10.2): the HDR, EK, CT1 and CT2
/// objects the machine builds have exactly the lengths `spec::frame_total`
/// gives the four §10.2 tables. Driven through one full epoch so every
/// object is the machine's own.
pub fn m5_object_sizes_equal_frames() {
    for kind in [
        ObjectKind::Hdr,
        ObjectKind::Ek,
        ObjectKind::Ct1,
        ObjectKind::Ct2,
    ] {
        let len = object_len(kind);
        assert_eq!(
            len,
            match kind {
                ObjectKind::Hdr => braid::HDR_OBJECT_LEN,
                ObjectKind::Ek => braid::EK_VECTOR_LEN,
                ObjectKind::Ct1 => braid::CT1_OBJECT_LEN,
                ObjectKind::Ct2 => braid::CT2_OBJECT_LEN,
            },
            "the frozen types already hold the §10.2 lengths: {kind:?}"
        );
    }
    let p = default_params();
    let pair = pair("object sizes");
    let chain = AuthChain::new();
    let mut tx = Peer {
        b: fresh(Role::I),
        queue: Vec::new(),
    };
    let mut rx = Peer {
        b: fresh(Role::R),
        queue: Vec::new(),
    };
    let (kg, _dk, _h, _v) = scripted_pair("object sizes");
    let (mut tx_rng, _) = scripted(kg);
    let m = marker32("object sizes encaps");
    let (mut rx_rng, _) = scripted(m.to_vec());
    let after = chain.updated_for(1, &pair.encap.ss);
    let mut epoch = Epoch {
        e: 1,
        tx: &mut tx,
        rx: &mut rx,
        p: &p,
        pair: &pair.encap,
        before: chain.before(),
        after: &after,
        tx_rng: &mut tx_rng,
        rx_rng: &mut rx_rng,
    };
    let hdr = epoch.transition_1();
    assert_eq!(
        hdr.len(),
        object_len(ObjectKind::Hdr),
        "the built HDR object"
    );
    epoch.deliver_hdr(&hdr);
    let ct1 = epoch.transition_7();
    assert_eq!(
        ct1.len(),
        object_len(ObjectKind::Ct1),
        "the built CT1 object"
    );
    epoch.deliver_ct1(&ct1);
    let vector = ek_object_of(&epoch.tx.b, "the sender's ek vector");
    assert_eq!(vector.len(), object_len(ObjectKind::Ek), "the ek vector");
    let ct2 = epoch.deliver_ek_and_ack_ct1(&vector);
    assert_eq!(
        ct2.len(),
        object_len(ObjectKind::Ct2),
        "the built CT2 object"
    );
}

/// The keygen seed and keys the scripted transition 1 must produce.
fn scripted_pair(
    name: &str,
) -> (
    Vec<u8>,
    cairn_primitives::mlkem768_inc::DecapsKey,
    [u8; 64],
    [u8; 1152],
) {
    let mut seed = [0u8; 64];
    seed[..32].copy_from_slice(&marker32(&format!("{name} rng a")));
    seed[32..].copy_from_slice(&marker32(&format!("{name} rng b")));
    let (dk, header, vector) = keygen_derand(&SecretBytes::new(seed)).expect("scripted keygen");
    (seed.to_vec(), dk, header, vector)
}

/// Unit `m5-header-is-library-pk1` (revision 6, line 797): the HDR object the
/// machine builds at transition 1 is the library's `pk1` — ek_seed (32
/// bytes) then hek, where hek is SHA3-256 of ek_vector followed by ek_seed.
pub fn m5_header_is_library_pk1() {
    for e in [1u64, 2] {
        let (seed, _dk, header, vector) = scripted_pair(&format!("header pk1 {e}"));
        let (mut rng, _) = scripted(seed);
        let mut b = party_in(BraidState::KeysUnsampled, e, &pair("header pk1"));
        let what = format!("KeysUnsampled e={e} DUE (header is pk1)");
        let o = ok(
            call(&b, &default_params(), 0, ev_due(), Some(&mut rng)),
            &what,
        );
        apply(o, &mut b);
        let obj = hdr_object_of(&b, &what);
        assert_eq!(
            &obj[..HEADER_LEN],
            &header,
            "{what}: the header is the library pk1"
        );
        let hek = cairn_primitives::hash::sha3_256(&[&vector, &header[..32]]);
        assert_eq!(
            &obj[HEADER_LEN..],
            &hek[..],
            "{what}: hek is SHA3-256 of ek_vector then ek_seed (revision 6)"
        );
    }
}

/// Unit `m5-update-into-temporary-commits-only-on-pass` (deviation 5 of §10,
/// line 896): after a failing `VfyCt` the outcome's authenticator equals the
/// one before (it carries `None`: unchanged); after a passing one it equals
/// `updated(e, K)`.
pub fn m5_update_into_temporary_commits_only_on_pass() {
    let e = 3u64;
    let f = pair("update temporary");
    let before = auth_before(e);
    let after = auth_after(&before, e, &f.encap.ss);
    let good = ct2_object(&after, e, &f.encap.ct1, &f.encap.ct2);
    let bad = ct2_object(&auth_before(e + 9), e, &f.encap.ct1, &f.encap.ct2);

    // Passing: the committed authenticator is updated(e, K).
    let b = party_in(BraidState::EkSentCt1Received, e, &f);
    let what = "transition 5 passing: updated(e, K) is committed";
    let o = ok(
        call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Ct2, &good)),
        what,
    );
    let committed = o
        .auth
        .as_ref()
        .unwrap_or_else(|| panic!("{what}: the outcome carries the new authenticator"));
    assert!(
        same_auth(committed, &after, e, &f.encap.header),
        "{what}: the committed value is updated(e, K)"
    );
    assert!(
        !same_auth(committed, &before, e, &f.encap.header),
        "{what}: the committed value is not the old one"
    );

    // Failing: the outcome carries no authenticator (unchanged means None),
    // the halt is B-04, and the stored authenticator is the before value.
    let b = party_in(BraidState::EkSentCt1Received, e, &f);
    let what = "transition 5 failing: the temporary is discarded";
    let o = ok(
        call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Ct2, &bad)),
        what,
    );
    assert_halt(&o, table(FailureId::B04), what);
    assert!(
        o.auth.is_none(),
        "{what}: the outcome does not commit the discarded temporary"
    );
    assert!(
        same_auth(&b.cold.auth, &before, e, &f.encap.header),
        "{what}: the stored authenticator still verifies as before"
    );
}

/// Unit `m5-output-key-kdf` (§10.4): both parties' `OutputKey` for epoch e
/// equal `KDF_OK(ss, e)` computed by the test from the decapsulated secret.
pub fn m5_output_key_kdf() {
    let p = default_params();
    let pair = pair("output key kdf");
    let chain = AuthChain::new();
    let mut tx = Peer {
        b: fresh(Role::I),
        queue: Vec::new(),
    };
    let mut rx = Peer {
        b: fresh(Role::R),
        queue: Vec::new(),
    };
    let (kg, _, _, _) = scripted_pair("output key kdf");
    let (mut tx_rng, _) = scripted(kg);
    let m = marker32("output key kdf encaps");
    let (mut rx_rng, _) = scripted(m.to_vec());
    let (sender_key, receiver_key) = run_epoch(
        1,
        &mut tx,
        &mut rx,
        &p,
        &pair.encap,
        &chain,
        &mut tx_rng,
        &mut rx_rng,
    );
    let want = *own_k(&pair.encap.ss, 1).expose();
    assert_eq!(sender_key, want, "the sender's OutputKey is KDF_OK(ss, e)");
    assert_eq!(
        receiver_key, want,
        "the receiver's OutputKey is KDF_OK(ss, e)"
    );
    assert_eq!(sender_key, receiver_key, "both parties output the same key");
}

/// Unit `m5-confirmed-rules` (§10.4): the ek sender's key is confirmed at
/// transition 5; the ek receiver's is unconfirmed at transition 7 and
/// confirmed only by A(CT2, e) or ABS(e).
pub fn m5_confirmed_rules() {
    let e = 1u64;
    let p = default_params();
    let pair = pair("confirmed rules");
    let chain = AuthChain::new();
    let after = chain.updated_for(e, &pair.encap.ss);
    let mut tx = Peer {
        b: fresh(Role::I),
        queue: Vec::new(),
    };
    let mut rx = Peer {
        b: fresh(Role::R),
        queue: Vec::new(),
    };
    let (kg, _, _, _) = scripted_pair("confirmed rules");
    let (mut tx_rng, _) = scripted(kg);
    let m = marker32("confirmed rules encaps");
    let (mut rx_rng, _) = scripted(m.to_vec());
    let mut epoch = Epoch {
        e,
        tx: &mut tx,
        rx: &mut rx,
        p: &p,
        pair: &pair.encap,
        before: chain.before(),
        after: &after,
        tx_rng: &mut tx_rng,
        rx_rng: &mut rx_rng,
    };
    let hdr = epoch.transition_1();
    epoch.deliver_hdr(&hdr);
    let ct1 = epoch.transition_7();
    // The receiver's key is unconfirmed: the model queue says so.
    let rx_keys = epoch.rx.keys();
    assert_eq!(
        rx_keys,
        vec![(e, rx_keys[0].1, false)],
        "after transition 7 the receiver holds one unconfirmed key"
    );
    // The sender has no key yet.
    assert!(
        epoch.tx.keys().is_empty(),
        "the sender appends nothing before transition 5"
    );
    epoch.deliver_ct1(&ct1);
    let vector = ek_object_of(&epoch.tx.b, "the sender's ek vector");
    let ct2 = epoch.deliver_ek_and_ack_ct1(&vector);
    let sender_key = epoch.deliver_ct2(&ct2);
    assert_eq!(
        epoch.tx.keys(),
        vec![(e, sender_key, true)],
        "the sender's appended key is confirmed at transition 5"
    );
    // Still unconfirmed at the receiver before the ACK.
    assert_eq!(
        epoch.rx.keys(),
        vec![(e, rx_keys[0].1, false)],
        "the receiver's key stays unconfirmed until A(CT2, e) or ABS(e)"
    );
    epoch.ack_ct2();
    assert_eq!(
        epoch.rx.keys(),
        vec![(e, rx_keys[0].1, true)],
        "A(CT2, e) confirms the receiver's key (§10.4)"
    );
}

/// Unit `m5-dk-erased-at-transition-5` (§10.3 transition 5, "erase dk"; the
/// §8 cold-table erasure point is Stage E): the transition-5 outcome carries
/// no `Dk` slot value, clears `Dk`, and the applied state holds no dk.
pub fn m5_dk_erased_at_transition_5() {
    let e = 3u64;
    let f = pair("dk erased");
    let after = auth_after(&auth_before(e), e, &f.encap.ss);
    let good = ct2_object(&after, e, &f.encap.ct1, &f.encap.ct2);
    let mut b = party_in(BraidState::EkSentCt1Received, e, &f);
    let what = "transition 5: dk is erased";
    let o = ok(
        call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Ct2, &good)),
        what,
    );
    assert!(
        o.set.iter().all(|v| !matches!(v, braid::SlotValue::Dk(_))),
        "{what}: no dk in the set slots"
    );
    assert_clear(&o, &[SlotName::Dk], what);
    apply(o, &mut b);
    assert!(
        b.cold.slots.dk.is_none(),
        "{what}: the applied state holds no dk"
    );
}

/// Unit `m5-encaps-secret-erased-at-encaps2` (§10.3 transitions 11 and 12,
/// "erase encaps secret"): both outcomes carry no `Encaps` slot value, clear
/// `Encaps`, and the applied states hold no Encaps1 state.
pub fn m5_encaps_secret_erased_at_encaps2() {
    let e = 3u64;
    for state in [
        BraidState::Ct1Acknowledged,
        BraidState::EkReceivedCt1Sampled,
    ] {
        let f = pair("encaps erased");
        let mut b = party_in(state, e, &f);
        let what = format!("{state:?} e={e}: Encaps2 erases the Encaps1 state");
        let o = ok(
            call0(
                &b,
                &default_params(),
                0,
                match state {
                    BraidState::Ct1Acknowledged => ev_done(e, ObjectKind::Ek, &f.encap.vector),
                    _ => ev_ack(e, ObjectKind::Ct1),
                },
            ),
            &what,
        );
        assert!(
            o.set
                .iter()
                .all(|v| !matches!(v, braid::SlotValue::Encaps(_))),
            "{what}: no Encaps1 state in the set slots"
        );
        assert_clear(&o, &[SlotName::Encaps], &what);
        apply(o, &mut b);
        assert!(
            b.cold.slots.encaps.is_none(),
            "{what}: the applied state holds no Encaps1 state"
        );
        assert_eq!(b.cold.state, BraidState::Ct2Sampled, "{what}: next state");
    }
}

/// Unit `m5-b-init-erased-at-init` (§10.1, review2 N6): `braid::init` takes
/// `B_init` by value and the returned `BraidCold` holds none of it: every
/// slot is absent and the authenticator is exactly `Authenticator::init(1,
/// B_init)`, whose keys are KDF outputs, not `B_init` itself. (Erasure of the
/// moved value itself is by construction; the §8 cold-table `contains` check
/// of the wipe is Stage E's.)
pub fn m5_b_init_erased_at_init() {
    let b_init = marker32("b init erased");
    for (role, state) in [
        (Role::I, BraidState::KeysUnsampled),
        (Role::R, BraidState::NoHeaderReceived),
    ] {
        let cold = braid::init(role, SecretBytes::new(b_init)).expect("init");
        assert_eq!(cold.state, state, "{role:?} starts in {state:?} (§10.1)");
        assert_eq!(cold.epoch, 1, "epoch 1 (§10.1)");
        let slots = &cold.slots;
        assert!(
            slots.dk.is_none()
                && slots.hdr.is_none()
                && slots.ek.is_none()
                && slots.ct1.is_none()
                && slots.ct2.is_none()
                && slots.encaps.is_none(),
            "no slot of the returned cold holds anything"
        );
        // The authenticator is the kept derivation, not a copy of B_init:
        // its MACs equal those of a fresh Authenticator::init(1, B_init) and
        // it verifies no frame under the raw B_init as its MAC key (the
        // KDF output differs from B_init with overwhelming probability; the
        // equality probe above is the positive check).
        let again = Authenticator::init(1, &SecretBytes::new(b_init)).expect("init");
        let probe = marker32("b init probe");
        assert!(
            same_auth(&cold.auth, &again, 1, &probe),
            "{role:?}: the authenticator is Authenticator::init(1, B_init)"
        );
    }
}

/// Unit `m5-due-after-cadence-of-user-frames` (line 907): `due` becomes true
/// at the cadence of `spec::suite_constant("Healing cadence")` frames
/// carrying a user body, not one frame earlier; frames that carry no user
/// body do not count.
pub fn m5_due_after_cadence_of_user_frames() {
    let cadence = healing_cadence();
    let p = default_params();
    let f = pair("due cadence");
    let b = party_in(BraidState::KeysUnsampled, 1, &f);
    let mut hot = b.hot;
    for i in 1..=cadence {
        let before = hot;
        hot = braid::note_user_frame_sent(hot, true);
        assert_eq!(
            hot.user_frames,
            before.user_frames + 1,
            "user frame {i} increments the count"
        );
        let due = braid::due(&hot, &b.ram, &p, &b.cold);
        assert_eq!(
            due,
            i >= cadence,
            "due after {i} user frames (cadence {cadence})"
        );
    }
    // Non-user frames change nothing.
    let mut hot = b.hot;
    for _ in 0..=cadence {
        hot = braid::note_user_frame_sent(hot, false);
    }
    assert_eq!(
        hot.user_frames, 0,
        "CHUNK, ACK, RESYNC and empty DATA_RK do not count (line 907)"
    );
    assert!(
        !braid::due(&hot, &b.ram, &p, &b.cold),
        "not due without user frames"
    );
    // A user request for healing makes it due at once (line 907).
    let ram_healing = {
        let mut r = ram();
        r.healing_requested = true;
        r
    };
    assert!(
        braid::due(&b.hot, &ram_healing, &p, &b.cold),
        "due on the user's healing request"
    );
}

/// Unit `m5-emission-restarts-after-last-index` (line 908): after the chunk
/// with index `spec::braid_last_index()` the next SLOT emits index 0.
pub fn m5_emission_restarts_after_last_index() {
    let last = last_index();
    let f = pair("emission restart");
    for (state, kind) in [
        (BraidState::KeysSampled, ObjectKind::Hdr),
        (BraidState::Ct1Sampled, ObjectKind::Ct1),
    ] {
        let e = 3u64;
        let mut b = party_in(state, e, &f);
        b.hot.emit_index = last;
        let what = format!("{state:?} e={e}: SLOT emits the last index");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        let (id, index) = send_chunk(&o, &what);
        assert_eq!(id, own_object_id(e, kind), "{what}: the {kind:?} object id");
        assert_eq!(index, last, "{what}: the last index");
        assert_eq!(
            o.hot.emit_index, 0,
            "{what}: emission restarts at 0 (line 908)"
        );
        apply(o, &mut b);
        let what = format!("{state:?} e={e}: the next SLOT emits index 0");
        let o = ok(call0(&b, &default_params(), 0, ev_slot()), &what);
        let (_, index) = send_chunk(&o, &what);
        assert_eq!(index, 0, "{what}");
    }
}

/// Unit `m5-epoch-wrap-halts` (Braid spec §3.8, line 787; R7-13; e10): at
/// e = 2^64 - 1, transitions 5 and 13 return `Halt(Table(B05))`.
pub fn m5_epoch_wrap_halts() {
    let e = u64::MAX;
    // Transition 5: the sender at EkSentCt1Received with a passing CT2.
    let f = pair("epoch wrap 5");
    let after = auth_after(&auth_before(e), e, &f.encap.ss);
    let good = ct2_object(&after, e, &f.encap.ct1, &f.encap.ct2);
    let b = party_in(BraidState::EkSentCt1Received, e, &f);
    let what = "e = 2^64 - 1: transition 5 halts with B-05";
    let o = ok(
        call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Ct2, &good)),
        what,
    );
    assert_halt(&o, table(FailureId::B05), what);
    // Transition 13: the receiver at Ct2Sampled with A(CT2, e) and with ABS(e).
    let f = pair("epoch wrap 13");
    for (label, ev) in [
        ("A(CT2, e)", ev_ack(e, ObjectKind::Ct2)),
        ("ABS(e)", ev_abs(e)),
    ] {
        let b = party_in(BraidState::Ct2Sampled, e, &f);
        let what = format!("e = 2^64 - 1: transition 13 on {label} halts with B-05");
        let o = ok(call0(&b, &default_params(), 0, ev), &what);
        assert_halt(&o, table(FailureId::B05), &what);
    }
}

/// Unit `m5-epoch-wrap-changes-nothing-else` (R7-13): the B-05 outcome
/// carries no `OutputKey`, no `OweAck`, no `SendChunk` and no state change —
/// exactly the halt, as `assert_halt` spells out.
pub fn m5_epoch_wrap_changes_nothing_else() {
    let e = u64::MAX;
    let f = pair("epoch wrap nothing else");
    let after = auth_after(&auth_before(e), e, &f.encap.ss);
    let good = ct2_object(&after, e, &f.encap.ct1, &f.encap.ct2);
    let b = party_in(BraidState::EkSentCt1Received, e, &f);
    let what = "transition 5 at the wrap: the halt changes nothing else";
    let o = ok(
        call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Ct2, &good)),
        what,
    );
    assert_halt(&o, table(FailureId::B05), what);
    assert!(
        o.effects
            .iter()
            .all(|e| matches!(e, braid::BraidEffect::Halt(_))),
        "{what}: no OutputKey, no OweAck, no SendChunk"
    );
}

/// Unit `m5-transition-7-only-at-slot` (R7-15): completing the header runs no
/// Encaps1 — no key, no Encaps1 state, no chunk — and the next SLOT runs
/// transition 7.
pub fn m5_transition_7_only_at_slot() {
    let e = 3u64;
    let f = pair("transition 7 at slot");
    let good = hdr_object(&auth_before(e), e, &f.encap.header);
    let mut b = party_in(BraidState::NoHeaderReceived, e, &f);
    let what = "C*(HDR, e) at NoHeaderReceived: no Encaps1 (R7-15)";
    let o = ok(
        call0(&b, &default_params(), 0, ev_done(e, ObjectKind::Hdr, &good)),
        what,
    );
    assert_kinds_set(&o, &[], what);
    assert!(
        o.effects
            .iter()
            .all(|e| !matches!(e, braid::BraidEffect::OutputKey { .. })),
        "{what}: no key output"
    );
    assert_set(&o, &[SlotName::Hdr], what);
    apply(o, &mut b);
    assert!(
        b.cold.slots.encaps.is_none(),
        "{what}: no Encaps1 state stored at header completion"
    );
    let m = marker32("transition 7 at slot encaps");
    let (mut rng, _) = scripted(m.to_vec());
    let what = "the next SLOT runs transition 7";
    let o = ok(
        call(&b, &default_params(), 0, ev_slot(), Some(&mut rng)),
        what,
    );
    let (_, _, confirmed) = output_key(&o, what);
    assert!(!confirmed, "{what}: transition 7's key is unconfirmed");
    send_chunk(&o, what);
}

/// Unit `m5-header-received-retries-after-rng-failure` (e11): a SLOT with the
/// RNG failed then a SLOT with the RNG passing takes transition 7.
pub fn m5_header_received_retries_after_rng_failure() {
    let e = 3u64;
    let f = pair("rng retry");
    let mut b = party_in(BraidState::HeaderReceived, e, &f);
    let what = "HeaderReceived/SLOT with the RNG failed: show the error, stay";
    let o = ok(call0(&b, &default_params(), 0, ev_slot()), what);
    assert_eq!(
        kinds(&o),
        vec![Kind::ShowError(ShowError::BraidSlotRngFailed)],
        "{what}"
    );
    assert_no_change(&o, what);
    assert_eq!(o.hot.allowance_used, 0, "{what}: no allowance used");
    let m = marker32("rng retry encaps");
    let (mut rng, _) = scripted(m.to_vec());
    let what = "HeaderReceived/SLOT with the RNG passing: transition 7";
    let o = ok(
        call(&b, &default_params(), 0, ev_slot(), Some(&mut rng)),
        what,
    );
    let (_, _, confirmed) = output_key(&o, what);
    assert!(!confirmed, "{what}");
    assert_eq!(o.state, Some(BraidState::Ct1Sampled), "{what}: next state");
    apply(o, &mut b);
}

/// Unit `m5-no-new-epoch-at-queue-length-two` (R7-16, e12): KeysUnsampled/DUE
/// with two queued keys does nothing — no draw, no error, no change.
pub fn m5_no_new_epoch_at_queue_length_two() {
    let e = 1u64;
    let f = pair("queue two due");
    let b = party_in(BraidState::KeysUnsampled, e, &f);
    let (seed, _, _, _) = scripted_pair("queue two due");
    let (mut rng, draws) = scripted(seed);
    let what = "KeysUnsampled/DUE with two queued keys: nothing";
    let o = ok(
        call(&b, &default_params(), 2, ev_due(), Some(&mut rng)),
        what,
    );
    assert_kinds_set(&o, &[], what);
    assert_no_change(&o, what);
    assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
}

/// Unit `m5-due-stays-pending-at-queue-length-two` (R7-16: DUE is a
/// condition, not a pulse): once the queue holds one key, the next evaluation
/// takes transition 1 without a new user request; at two keys it waits; at
/// one again it takes transition 1.
pub fn m5_due_stays_pending_at_queue_length_two() {
    let e = 1u64;
    let p = default_params();
    let f = pair("due pending");
    let (seed, _, _, _) = scripted_pair("due pending");
    // One key queued (epoch 0's, absorbed earlier): DUE takes transition 1.
    let mut b = party_in(BraidState::KeysUnsampled, e, &f);
    let mut queue: Vec<(u64, [u8; 32], bool)> = vec![(0, marker32("absorbed key"), true)];
    let (mut rng, _) = scripted(seed.clone());
    let what = "queue at one: DUE takes transition 1";
    let o = ok(call(&b, &p, queue.len(), ev_due(), Some(&mut rng)), what);
    assert_eq!(o.state, Some(BraidState::KeysSampled), "{what}");
    apply(o, &mut b);
    // The model pushes the epoch key: the queue is full; DUE waits.
    queue.push((e, marker32("the new key"), false));
    let (mut rng, draws) = scripted(seed);
    let what = "queue at two: DUE waits (does nothing)";
    let o = ok(call(&b, &p, queue.len(), ev_due(), Some(&mut rng)), what);
    assert_kinds_set(&o, &[], what);
    assert_no_change(&o, what);
    assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
    // The oldest key is absorbed (popped by the session in reality): DUE,
    // still holding (the condition was never pulsed), takes transition 1.
    queue.remove(0);
    let (seed2, _, _, _) = scripted_pair("due pending again");
    let (mut rng, _) = scripted(seed2);
    let what = "queue back at one: the same DUE takes transition 1";
    let o = ok(call(&b, &p, queue.len(), ev_due(), Some(&mut rng)), what);
    assert_eq!(o.state, Some(BraidState::KeysSampled), "{what}");
}

/// Unit `m5-transition-7-waits-at-queue-length-two` (R7-16): HeaderReceived/
/// SLOT with two queued keys sends nothing, uses no allowance, draws nothing
/// and shows no error.
pub fn m5_transition_7_waits_at_queue_length_two() {
    let e = 3u64;
    let f = pair("queue two slot");
    let b = party_in(BraidState::HeaderReceived, e, &f);
    let m = marker32("queue two slot encaps");
    let (mut rng, draws) = scripted(m.to_vec());
    let what = "HeaderReceived/SLOT with two queued keys: nothing";
    let o = ok(
        call(&b, &default_params(), 2, ev_slot(), Some(&mut rng)),
        what,
    );
    assert_kinds_set(&o, &[], what);
    assert_no_change(&o, what);
    assert_eq!(o.hot.allowance_used, 0, "{what}: no allowance used");
    assert_eq!(draws.get(), 0, "{what}: no entropy drawn");
}

/// Unit `m5-queue-two-and-rng-failed-shows-no-error` (R7-16 partitions the
/// rows: the queue guard is checked before the RNG test): with two keys and
/// the RNG failed, DUE and HeaderReceived/SLOT show no error.
pub fn m5_queue_two_and_rng_failed_shows_no_error() {
    let f = pair("queue two rng failed");
    let b = party_in(BraidState::KeysUnsampled, 1, &f);
    let what = "KeysUnsampled/DUE, two keys, RNG failed: no error (and no ShowError)";
    let o = ok(call0(&b, &default_params(), 2, ev_due()), what);
    assert_kinds_set(&o, &[], what);
    assert_no_change(&o, what);
    let b = party_in(BraidState::HeaderReceived, 3, &f);
    let what = "HeaderReceived/SLOT, two keys, RNG failed: no error (and no ShowError)";
    let o = ok(call0(&b, &default_params(), 2, ev_slot()), what);
    assert_kinds_set(&o, &[], what);
    assert_no_change(&o, what);
    // And the RNG-failed cases with fewer than two keys do show the error
    // (R7-14; the full partition).
    let b = party_in(BraidState::KeysUnsampled, 1, &f);
    let what = "KeysUnsampled/DUE, one key, RNG failed: ShowError(BraidDueRngFailed)";
    let o = ok(call0(&b, &default_params(), 1, ev_due()), what);
    assert_eq!(
        kinds(&o),
        vec![Kind::ShowError(ShowError::BraidDueRngFailed)],
        "{what}"
    );
    let b = party_in(BraidState::HeaderReceived, 3, &f);
    let what = "HeaderReceived/SLOT, one key, RNG failed: ShowError(BraidSlotRngFailed)";
    let o = ok(call0(&b, &default_params(), 1, ev_slot()), what);
    assert_eq!(
        kinds(&o),
        vec![Kind::ShowError(ShowError::BraidSlotRngFailed)],
        "{what}"
    );
}

/// Unit `m5-halt-order-at-transition-5` (R7-35): B-05, R-05 and a failing
/// `VfyCt` together give B-05; R-05 and a failing `VfyCt` give R-05; a
/// failing `VfyCt` alone gives B-04. Also: R-05 and a passing `VfyCt` give
/// R-05 (the queue guard precedes the row guard).
pub fn m5_halt_order_at_transition_5() {
    let e = 3u64;
    let f = pair("halt order");
    let after = auth_after(&auth_before(e), e, &f.encap.ss);
    let good = ct2_object(&after, e, &f.encap.ct1, &f.encap.ct2);
    let bad = ct2_object(&auth_before(e + 9), e, &f.encap.ct1, &f.encap.ct2);

    let what = "e = 2^64 - 1, queue at two, VfyCt failing: B-05 wins";
    let wrap = party_in(
        BraidState::EkSentCt1Received,
        u64::MAX,
        &pair("halt order wrap"),
    );
    let o = ok(
        call0(
            &wrap,
            &default_params(),
            2,
            ev_done(u64::MAX, ObjectKind::Ct2, &bad),
        ),
        what,
    );
    assert_halt(&o, table(FailureId::B05), what);

    let what = "queue at two, VfyCt failing: R-05 wins";
    let b = party_in(BraidState::EkSentCt1Received, e, &f);
    let o = ok(
        call0(&b, &default_params(), 2, ev_done(e, ObjectKind::Ct2, &bad)),
        what,
    );
    assert_halt(&o, ruled(RuledFailure::R05), what);

    let what = "queue at two, VfyCt passing: R-05 still wins (before the row)";
    let b = party_in(
        BraidState::EkSentCt1Received,
        e,
        &pair("halt order full good"),
    );
    let o = ok(
        call0(&b, &default_params(), 2, ev_done(e, ObjectKind::Ct2, &good)),
        what,
    );
    assert_halt(&o, ruled(RuledFailure::R05), what);

    let what = "queue at one, VfyCt failing: B-04";
    let b = party_in(BraidState::EkSentCt1Received, e, &f);
    let o = ok(
        call0(&b, &default_params(), 1, ev_done(e, ObjectKind::Ct2, &bad)),
        what,
    );
    assert_halt(&o, table(FailureId::B04), what);
}

/// Unit `m5-transition-7-with-full-queue-is-none-not-halt` (R7-35: the order
/// cannot be reached there — B-05 does not apply to transition 7 and a full
/// queue gives "None"): transition 7 with two keys yields no effect, never
/// R-05.
pub fn m5_transition_7_with_full_queue_is_none_not_halt() {
    let e = 3u64;
    let f = pair("transition 7 full");
    let b = party_in(BraidState::HeaderReceived, e, &f);
    let m = marker32("transition 7 full encaps");
    let (mut rng, _) = scripted(m.to_vec());
    let what = "HeaderReceived/SLOT with two keys: None, never R-05";
    let o = ok(
        call(&b, &default_params(), 2, ev_slot(), Some(&mut rng)),
        what,
    );
    assert_kinds_set(&o, &[], what);
    assert_no_change(&o, what);
    assert!(
        o.effects
            .iter()
            .all(|e| !matches!(e, braid::BraidEffect::Halt(_))),
        "{what}: no halt of any cause"
    );
}

/// Unit `m5-late-without-row-is-b01` (R7-18): a Late chunk in a state that
/// has no Late row is `DropB01` (and is never pushed, §11 item 2).
pub fn m5_late_without_row_is_b01() {
    let e = 3u64;
    let f = pair("late without row");
    for (state, kind) in [
        (BraidState::KeysSampled, ObjectKind::Ct1),
        (BraidState::HeaderSent, ObjectKind::Ct1),
        (BraidState::Ct1Sampled, ObjectKind::Ct2),
        (BraidState::NoHeaderReceived, ObjectKind::Hdr),
        (BraidState::Ct2Sampled, ObjectKind::Ct2),
    ] {
        let b = party_in(state, e, &f);
        let what = format!("{state:?} e={e} Late({kind:?}, e): no Late row: DropB01");
        let o = ok(call0(&b, &default_params(), 0, ev_late(e, kind)), &what);
        assert_eq!(kinds(&o), vec![Kind::DropB01], "{what}");
        assert_no_change(&o, &what);
    }
}

/// `PROTOCOL_INFO` of §10.1 (line 778), parsed from the frozen text.
fn protocol_info() -> Vec<u8> {
    let line = SPEC
        .lines()
        .find(|l| l.contains("`PROTOCOL_INFO = \""))
        .expect("line 778");
    assert!(
        line.contains("joined by `_`"),
        "specification: line 778 (PROTOCOL_INFO) changed: {line}"
    );
    let quoted = line.split('"').nth(1).expect("the quoted PROTOCOL_INFO");
    let label: Vec<String> = spec::labels()
        .into_iter()
        .filter(|l| l.starts_with("cairn/v1/braid_"))
        .collect();
    assert_eq!(label.len(), 1, "the §3 registry holds one Braid label");
    assert_eq!(
        quoted, label[0],
        "PROTOCOL_INFO (§10.1) is the §3 registry's Braid label"
    );
    quoted.as_bytes().to_vec()
}

/// Unit `m5-braid-info-strings-match-pinned-text` (R7-28): the info strings
/// of `KDF_AUTH`, `KDF_OK`, `MacHdr` and `MacCt` — PROTOCOL_INFO (§10.1,
/// line 778) with the suffixes the §3 registry quotes, as Signal's ML-KEM
/// Braid text defines them: KDF_AUTH and KDF_OK (Braid text §2.2) and the
/// two MAC messages (Braid text §2.4), all with the epoch as u64 big-endian
/// (§10.1). The pinned text is the page recorded in
/// `stages/03_verify/output/m5_braid_review.md` (SHA-256
/// 3e3b449b1a7c463663ccaaa70cde62db5423b19a8adc6506f0441b9137235938 as
/// fetched 2026-11-21; `make braid-pin` checks the pin, M5-PIN). Every value
/// is recomputed here from primitives and the text; nothing is read from the
/// code under test beyond the kept functions' outputs.
pub fn m5_braid_info_strings_match_pinned_text() {
    let info = protocol_info();
    let suffixes = braid_info_suffixes();
    let names = [
        ":Authenticator Update",
        ":SCKA Key",
        ":ekheader",
        ":ciphertext",
    ];
    assert_eq!(
        suffixes, names,
        "the §3 registry quotes the four strings, in the review's order"
    );
    let with_suffix = |which: usize| -> Vec<u8> {
        let mut v = info.clone();
        v.extend_from_slice(suffixes[which].as_bytes());
        v
    };

    // KDF_AUTH (Braid text §2.2): HKDF-Extract(salt = root, ikm = update),
    // Expand(info = PROTOCOL_INFO || ":Authenticator Update" || e, 64),
    // split root key then MAC key.
    let b_init = marker32("info b init");
    for e in [1u64, 2] {
        let mut full = with_suffix(0);
        full.extend_from_slice(&e.to_be_bytes());
        let prk = hkdf_extract_sha256(&[0u8; 32], &b_init);
        let mut out = [0u8; 64];
        hkdf_expand_sha256(&prk, &full, &mut out).expect("expand");
        let auth = Authenticator::init(e, &SecretBytes::new(b_init)).expect("init");
        let probe = marker32("info probe");
        let mac = &out[32..];
        assert_eq!(
            auth.mac_hdr(e, &probe).expect("mac_hdr"),
            hmac_sha256(mac, &mac_msg(&info, &suffixes[2], e, &probe)).expect("hmac"),
            "MacHdr (Braid text §2.4), e = {e}"
        );
        let ct_probe = [0x5cu8; 1088];
        assert_eq!(
            auth.mac_ct(e, &ct_probe).expect("mac_ct"),
            hmac_sha256(mac, &mac_msg(&info, &suffixes[3], e, &ct_probe)).expect("hmac"),
            "MacCt (Braid text §2.4), e = {e}"
        );
        // KDF_OK (Braid text §2.2): HKDF-Extract(salt = 0^32, ikm = ss),
        // Expand(info = PROTOCOL_INFO || ":SCKA Key" || e, 32).
        let ss = marker32("info ss");
        let mut ok_info = with_suffix(1);
        ok_info.extend_from_slice(&e.to_be_bytes());
        let prk = hkdf_extract_sha256(&[0u8; 32], &ss);
        let mut want = [0u8; 32];
        hkdf_expand_sha256(&prk, &ok_info, &mut want).expect("expand");
        assert_eq!(
            cairn_core::kdf_ok(&SecretBytes::new(ss), e)
                .expect("kdf_ok")
                .expose(),
            &want,
            "KDF_OK (Braid text §2.2), e = {e}"
        );
        // An update into a temporary (deviation 5) uses the same KDF_AUTH
        // string at the same epoch.
        let key = marker32("info update key");
        let updated = auth.updated(e, &SecretBytes::new(key)).expect("updated");
        let mut up_info = with_suffix(0);
        up_info.extend_from_slice(&e.to_be_bytes());
        let prk = hkdf_extract_sha256(&out[..32], &key);
        let mut up = [0u8; 64];
        hkdf_expand_sha256(&prk, &up_info, &mut up).expect("expand");
        let mac2 = &up[32..];
        assert_eq!(
            updated.mac_hdr(e, &probe).expect("mac_hdr"),
            hmac_sha256(mac2, &mac_msg(&info, &suffixes[2], e, &probe)).expect("hmac"),
            "the authenticator update (KDF_AUTH, Braid text §2.2), e = {e}"
        );
    }
}

/// HMAC(message) with the Braid MAC message shape: PROTOCOL_INFO || suffix ||
/// u64(epoch) || body (Braid text §2.4).
fn mac_msg(info: &[u8], suffix: &str, e: u64, body: &[u8]) -> Vec<u8> {
    let mut msg = info.to_vec();
    msg.extend_from_slice(suffix.as_bytes());
    msg.extend_from_slice(&e.to_be_bytes());
    msg.extend_from_slice(body);
    msg
}

/// Unit `m5-due-rng-failed-shows-error` (R7-14): DUE with fewer than two
/// queued keys and the RNG test failed returns `ShowError(BraidDueRngFailed)`
/// and DUE stays pending (no change, nothing drawn).
pub fn m5_due_rng_failed_shows_error() {
    let f = pair("due rng failed");
    for queue_len in [0usize, 1] {
        let b = party_in(BraidState::KeysUnsampled, 1, &f);
        let what = format!("KeysUnsampled/DUE queue={queue_len} rng failed (no source)");
        let o = ok(call0(&b, &default_params(), queue_len, ev_due()), &what);
        assert_eq!(
            kinds(&o),
            vec![Kind::ShowError(ShowError::BraidDueRngFailed)],
            "{what}"
        );
        assert_no_change(&o, &what);
        let b = party_in(BraidState::KeysUnsampled, 1, &f);
        let what = format!("KeysUnsampled/DUE queue={queue_len} rng failed (source refuses)");
        let (mut rng, _) = scripted(vec![0x42u8; 64]);
        let o = ok(
            call(&b, &default_params(), queue_len, ev_due(), Some(&mut rng)),
            &what,
        );
        assert_eq!(
            kinds(&o),
            vec![Kind::ShowError(ShowError::BraidDueRngFailed)],
            "{what}"
        );
        assert_no_change(&o, &what);
    }
}

/// Unit `m5-slot-rng-failed-shows-error` (R7-14): HeaderReceived/SLOT with
/// fewer than two queued keys and the RNG test failed returns
/// `ShowError(BraidSlotRngFailed)`; nothing is sent and no allowance is used.
pub fn m5_slot_rng_failed_shows_error() {
    let f = pair("slot rng failed");
    for queue_len in [0usize, 1] {
        let b = party_in(BraidState::HeaderReceived, 3, &f);
        let what = format!("HeaderReceived/SLOT queue={queue_len} rng failed (no source)");
        let o = ok(call0(&b, &default_params(), queue_len, ev_slot()), &what);
        assert_eq!(
            kinds(&o),
            vec![Kind::ShowError(ShowError::BraidSlotRngFailed)],
            "{what}"
        );
        assert_no_change(&o, &what);
        assert_eq!(o.hot.allowance_used, 0, "{what}: no allowance used");
        let b = party_in(BraidState::HeaderReceived, 3, &f);
        let what = format!("HeaderReceived/SLOT queue={queue_len} rng failed (source refuses)");
        let (mut rng, _) = scripted(vec![0x42u8; 32]);
        let o = ok(
            call(&b, &default_params(), queue_len, ev_slot(), Some(&mut rng)),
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

/// Unit `m5-one-epoch-lossless`: one lossless epoch gives equal keys, both
/// confirmed at the end.
pub fn m5_one_epoch_lossless() {
    let p = default_params();
    let pair = pair("one epoch lossless");
    let chain = AuthChain::new();
    let mut tx = Peer {
        b: fresh(Role::I),
        queue: Vec::new(),
    };
    let mut rx = Peer {
        b: fresh(Role::R),
        queue: Vec::new(),
    };
    let (kg, _, _, _) = scripted_pair("one epoch lossless");
    let (mut tx_rng, _) = scripted(kg);
    let m = marker32("one epoch lossless encaps");
    let (mut rx_rng, _) = scripted(m.to_vec());
    let (sender_key, receiver_key) = run_epoch(
        1,
        &mut tx,
        &mut rx,
        &p,
        &pair.encap,
        &chain,
        &mut tx_rng,
        &mut rx_rng,
    );
    assert_eq!(sender_key, receiver_key, "one lossless epoch: equal keys");
    assert_eq!(
        tx.keys(),
        vec![(1, sender_key, true)],
        "the sender's queue: one confirmed key"
    );
    assert_eq!(
        rx.keys(),
        vec![(1, receiver_key, true)],
        "the receiver's queue: one confirmed key after A(CT2, e)"
    );
    assert_eq!(
        tx.b.cold.state,
        BraidState::NoHeaderReceived,
        "the sender becomes the ek receiver"
    );
    assert_eq!(
        rx.b.cold.state,
        BraidState::KeysUnsampled,
        "the receiver becomes the ek sender"
    );
    assert_eq!(tx.b.cold.epoch, 2, "both at epoch 2");
    assert_eq!(rx.b.cold.epoch, 2, "both at epoch 2");
}

/// Unit `m5-two-epochs-alternate-roles` (the review's e01): two machines
/// wired back to back complete epoch 1 with I as ek sender and epoch 2 with
/// R, and both test-held queues hold the same two keys. The Braid never
/// holds the queue (1.7): the test models each party's queue, passes its
/// length at every call, and asserts the R7-16 invariant before each call
/// (a key pushed at each key output, none popped in this test, at most two).
pub fn m5_two_epochs_alternate_roles() {
    assert_eq!(own_ek_sender(1), Role::I, "line 839: I in odd epochs");
    assert_eq!(own_ek_sender(2), Role::R, "line 839: R in even epochs");
    let p = default_params();
    let mut chain = AuthChain::new();

    // Epoch 1: the test's own keys for I (the sender), scripted into KeyGen;
    // the test plays R's encapsulation with its own randomness.
    let pair1 = pair("two epochs 1");
    let (kg1, _, _, _) = scripted_pair("two epochs 1");
    let (mut i_tx_rng, _) = scripted(kg1);
    let m1 = marker32("two epochs 1 encaps");
    let (mut r_rx_rng, _) = scripted(m1.to_vec());
    let mut i = Peer {
        b: fresh(Role::I),
        queue: Vec::new(),
    };
    let mut r = Peer {
        b: fresh(Role::R),
        queue: Vec::new(),
    };
    let (k1_send, k1_recv) = run_epoch(
        1,
        &mut i,
        &mut r,
        &p,
        &pair1.encap,
        &chain,
        &mut i_tx_rng,
        &mut r_rx_rng,
    );
    assert_eq!(k1_send, k1_recv, "epoch 1: equal keys both sides");
    let after1 = chain.updated_for(1, &pair1.encap.ss);
    assert!(
        same_auth(&i.b.cold.auth, &after1, 1, &pair1.encap.header),
        "epoch 1: I committed Update(1, K1)"
    );
    assert!(
        same_auth(&r.b.cold.auth, &after1, 1, &pair1.encap.header),
        "epoch 1: R committed Update(1, K1)"
    );
    chain.advance(after1);

    // The roles alternate by state: I completed epoch 1 as the ek sender
    // (NoHeaderReceived: the ek receiver of epoch 2), R completed it as the
    // ek receiver (KeysUnsampled: the ek sender of epoch 2).
    assert_eq!(i.b.cold.state, BraidState::NoHeaderReceived);
    assert_eq!(r.b.cold.state, BraidState::KeysUnsampled);
    assert_eq!(i.b.cold.epoch, 2);
    assert_eq!(r.b.cold.epoch, 2);

    // Epoch 2 with R as the ek sender: R's KeyGen is scripted with the
    // test's own keys; the test plays I's encapsulation.
    let pair2 = pair("two epochs 2");
    let (kg2, _, _, _) = scripted_pair("two epochs 2");
    let (mut r_tx_rng, _) = scripted(kg2);
    let m2 = marker32("two epochs 2 encaps");
    let (mut i_rx_rng, _) = scripted(m2.to_vec());
    let (k2_send, k2_recv) = run_epoch(
        2,
        &mut r,
        &mut i,
        &p,
        &pair2.encap,
        &chain,
        &mut r_tx_rng,
        &mut i_rx_rng,
    );
    assert_eq!(k2_send, k2_recv, "epoch 2: equal keys both sides");
    let after2 = chain.updated_for(2, &pair2.encap.ss);
    assert!(
        same_auth(&r.b.cold.auth, &after2, 2, &pair2.encap.header),
        "epoch 2: R committed Update(2, K2)"
    );
    assert!(
        same_auth(&i.b.cold.auth, &after2, 2, &pair2.encap.header),
        "epoch 2: I committed Update(2, K2)"
    );

    // Both test-held queues hold the same two keys, both confirmed.
    let want = vec![(1, k1_send, true), (2, k2_send, true)];
    assert_eq!(i.keys(), want, "I's queue after two epochs");
    assert_eq!(r.keys(), want, "R's queue after two epochs");
    assert_ne!(k1_send, k2_send, "the two epochs' keys differ");
    assert_eq!(
        i.b.cold.state,
        BraidState::KeysUnsampled,
        "I is the ek sender of epoch 3"
    );
    assert_eq!(
        r.b.cold.state,
        BraidState::NoHeaderReceived,
        "R is the ek receiver of epoch 3"
    );
    assert_eq!(i.b.cold.epoch, 3);
    assert_eq!(r.b.cold.epoch, 3);
}
