//! Round 3 units of proposed ruling R7-C8 at the session level (draft
//! `docs/spec-drafts/v0.4/capabilities.md` §7.8; oracle review findings
//! C8O-19, C8O-20 and C8O-25 in `stages/03_verify/output/c8_oracle_review.md`).
//!
//! These units drive two `Session`s from `establish_full` (the F0 pairing,
//! `f0/support.rs`) through the public API that exists today: `poll`,
//! `send_message`, `on_frame`, `load`, the codec and the store. Draft §7.8.5
//! says statements are released only by the node's periodic poll, which is
//! `Node::tick` calling `Session::poll` (design note section 10), so here the
//! test calls `Session::poll` where a node would tick. That reaches what the
//! node-level units cannot: a statement in a DATA_RK beside a ratchet
//! proposal, a capped session holding its statement, a halting DATA_RK that
//! carries a statement, and the stored capability state of a fresh session.
//! The M3, M4a and M4b fixtures are reused read-only (`m3s`, `m4as`,
//! `limit`). Sizes and codes come from the frozen text and the draft through
//! the parent module's readers (`K`), never from the code under test.

use cairn_conformance::spec;
use cairn_core::codec::decode_state;
use cairn_core::{
    CoreError, FailureId, FrameType, HaltCause, Notice, RatchetState, Released, Role, MESHCORE,
    MESHTASTIC,
};
use cairn_primitives::x25519;
use cairn_store::SessionStatus;

use super::{statements, try_seen, Book, Caps, Seen, Stmt, K};
use crate::f0s;
use crate::limit;
use crate::m3s::{self, must, Events, Side};
use crate::m4as;

// ------------------------------------------------------------ helpers

fn poll(x: &mut Side) -> Released {
    let mut audit = x.audit.clone();
    let what = format!("{:?}'s poll", x.role);
    must(
        x.s.poll(&mut x.store, 0, &mut audit, Some(&mut x.rng)),
        &what,
    )
}

/// Every frame of `frames` received by `x` in order, each accepted; the
/// bodies delivered.
fn forward(x: &mut Side, frames: &[Vec<u8>], what: &str) -> Vec<Vec<u8>> {
    let mut got = Vec::new();
    for (n, frame) in frames.iter().enumerate() {
        let rel = must(limit::recv(x, frame), &format!("{what}: frame {n}"));
        got.extend(f0s::delivered(&rel));
    }
    got
}

/// The epoch-0 chain key of `dir` of the F0 pairing (§9.1 `CK_d,0`).
fn ck0(dir: &str) -> [u8; 32] {
    super::expand(&f0s::S0, &super::label(&format!("chain/{dir}")))
}

/// The statements in `frames`, each read under the first of `books` it opens under.
fn statements_in(k: &K, books: &[&Book], frames: &[Vec<u8>], what: &str) -> Vec<Stmt> {
    let mut out = Vec::new();
    for frame in frames {
        let seen = books
            .iter()
            .find_map(|book| try_seen(k, book, frame))
            .unwrap_or_else(|| {
                panic!("{what}: a released frame opens under no chain the test derives")
            });
        if let Seen::Statement(s) = seen {
            out.push(s);
        }
    }
    out
}

/// The plaintext of a message frame of `book`'s chain, with its type.
fn open_plain(book: &Book, frame: &[u8]) -> Option<(FrameType, Vec<u8>)> {
    let tag: [u8; 4] = frame.get(1..5)?.try_into().ok()?;
    book.rows
        .iter()
        .filter(|row| book.tag(row) == tag)
        .find_map(|row| {
            cairn_core::open_frame(&[&cairn_core::Entry::from_bytes(row, false)], frame)
                .ok()
                .map(|(_, ty, plain)| (ty, plain))
        })
}

/// A DATA_RK the test seals under `entry` with the raw `body` (no type byte
/// added), plaintext in the §7.1 field order.
fn data_rk_raw(entry: &[u8; 48], x: [u8; 32], absorb: u8, body: &[u8]) -> Vec<u8> {
    let mut plain = Vec::new();
    for (name, len) in spec::frame_fields("DATA_RK plaintext") {
        match name.as_str() {
            "ratchet_pk" => {
                assert_eq!(len, 32);
                plain.extend_from_slice(&x);
            }
            "absorb" => {
                assert_eq!(len, 1);
                plain.push(absorb);
            }
            "body" => plain.extend_from_slice(body),
            other => panic!("DATA_RK plaintext field {other}"),
        }
    }
    m3s::raw_frame(entry, limit::code("DATA_RK"), &plain)
}

/// `S_1` of the F0 pairing after I's proposal `x1` (lines 706 to 711, as
/// `m4b/epochs.rs::to_proposal` computes it), and its five keys.
fn epoch1(x1: &[u8; 32]) -> [[u8; 32]; 5] {
    let (x0, x0_public) = f0s::x0();
    let dh = x25519::dh(&x0, x1).expect("a non-zero dh");
    let rk0 = m4as::rk_of(&f0s::S0);
    m4as::five(&m4as::own_step(&rk0, dh.expose(), x1, &x0_public, None, 1))
}

fn side(role: Role, store: m3s::St, s: cairn_core::Session, seed: u128) -> Side {
    Side {
        role,
        store,
        s,
        audit: Events::default(),
        rng: m3s::rng(seed),
    }
}

/// A fresh F0 pair (no exchange yet) as two `m3s::Side`s.
fn fresh_pair() -> (Side, Side) {
    let f0s::Pair { si, i, sr, r, .. } = f0s::full_pair();
    (side(Role::I, si, i, 2), side(Role::R, sr, r, 3))
}

/// Power loss of `x` and `load` with `profile`; returns what `load` released.
fn reload(x: &mut Side, profile: cairn_core::Profile) -> Released {
    let placeholder = m3s::new_store(&mut m3s::rng(0xdead));
    let store = std::mem::replace(&mut x.store, placeholder);
    let medium = store.into_medium().reboot();
    x.store = cairn_store::Store::boot(medium, &mut x.rng).unwrap().0;
    let mut audit = x.audit.clone();
    let (s, released) = must(
        cairn_core::Session::load::<_, m3s::Seq>(&mut x.store, 0, profile, false, &mut audit, None),
        "load with the new profile",
    );
    x.s = s;
    released
}

fn is_capability(result: &Result<Released, CoreError>, id: &str) -> bool {
    matches!(result, Err(e) if format!("{e:?}") == format!("Capability({id})"))
}

// ------------------------------------------------------------ units

/// Unit `c8-impossible-capability-state-does-not-decode` (draft §7.8.7;
/// C8O-20 as ruled, fail closed). A fresh full session stores own generation
/// 1, its own statement's fields, peer generation 0 and `acked` 0, in the 28
/// bytes after the counters row (the last bytes before the skipped section,
/// whose count is 0 here). A stored state with own generation 0, or with
/// `acked` above the own generation, is `Reject(S02)` at the codec and at
/// `Session::load`, as an unparseable hot record (`f0-lost-session-
/// contributes-no-tags`); `acked` equal to the own generation decodes.
pub fn c8_impossible_capability_state_does_not_decode() {
    let k = K::read();
    let pair = f0s::full_pair();
    let (hot, cold) = f0s::records(&pair.si, 0);
    assert_eq!(hot[0], limit::CAPS_CODEC_VERSION, "core codec version 3");
    assert_eq!(hot.last(), Some(&0), "a fresh session: no skipped key");
    let caps_len = 4 + 8 + 4 + 8 + 4;
    let at = hot.len() - 1 - caps_len;
    let be32 = |b: &[u8], at: usize| u32::from_be_bytes(b[at..at + 4].try_into().unwrap());
    // The own capability fields as a statement carries them: the statement's
    // bytes after version, flags, generation and ack_generation.
    let stmt_head: usize = k.fields.iter().take(4).map(|(_, n)| n).sum();
    let own = k.encode(&k.stmt(1, k.caps_of(&MESHTASTIC)))[stmt_head..].to_vec();
    assert_eq!(own.len(), 8, "five capability fields, 8 bytes");
    assert_eq!(be32(&hot, at), 1, "own generation 1");
    assert_eq!(hot[at + 4..at + 12], own[..], "the own statement's fields");
    assert_eq!(be32(&hot, at + 12), 0, "peer generation 0");
    assert_eq!(be32(&hot, at + 24), 0, "acked 0");
    must(decode_state(&hot, &cold), "the fresh record decodes");

    let patched = |own_gen: u32, acked: u32| {
        let mut h = hot.clone();
        h[at..at + 4].copy_from_slice(&own_gen.to_be_bytes());
        h[at + 24..at + 28].copy_from_slice(&acked.to_be_bytes());
        h
    };
    for (own_gen, acked) in [(1, 1), (2, 2), (2, 1)] {
        must(
            decode_state(&patched(own_gen, acked), &cold),
            &format!("own generation {own_gen}, acked {acked} decodes"),
        );
    }
    for (what, own_gen, acked) in [
        ("own generation 0", 0, 0),
        ("acked above the own generation", 1, 2),
        ("acked above the own generation, both large", 7, u32::MAX),
    ] {
        let h = patched(own_gen, acked);
        match decode_state(&h, &cold) {
            Err(e) => assert_eq!(e, CoreError::Reject(FailureId::S02), "{what}"),
            Ok(_) => panic!("{what}: decoded, expected Reject(S02)"),
        }
        let mut r = f0s::rng(9);
        let mut store = f0s::new_store(&mut r);
        store
            .create_session(0, f0s::fp(2), SessionStatus::Paired, &h, &cold, &mut r)
            .unwrap();
        match f0s::load(&mut store, 0, MESHTASTIC) {
            Err(e) => assert_eq!(e, CoreError::Reject(FailureId::S02), "{what}: load"),
            Ok(_) => panic!("{what}: the session was loaded"),
        }
    }
}

/// Unit `c8-halting-data-rk-statement-still-halts` (draft §7.8.1 last
/// paragraph, §7.4 step 6; C8O-19 as ruled, fail closed). R in Wait at c = 0
/// with an empty queue; the test plays I and seals a DATA_RK with absorb 1
/// (R-02, line 737). Its body is a capability statement: valid, K-06 (an
/// acknowledgement above R's own generation) or K-08 (an acknowledgement of
/// 2^32 - 1). Each reaches the §9 rows like any valid statement, so the frame
/// halts R (`HaltedBy(R02)`), the halt is stored and nothing is delivered.
/// Contrast: a statement refused by a K-row (K-03) never reaches a §9 row.
pub fn c8_halting_data_rk_statement_still_halts() {
    let k = K::read();
    let mesh = k.caps_of(&MESHTASTIC);
    let x = m4as::keypair(0x02).1;
    let entry = m3s::msg_entry("i2r", 0, 0);
    let halts = [
        ("a valid statement", 2, 1),
        ("a K-06 statement", 2, 5),
        ("a K-08 statement", 2, u64::from(u32::MAX)),
    ];
    for (what, generation, ack) in halts {
        let (_i, mut r) = limit::pair();
        let stmt = Stmt {
            ack_generation: ack,
            ..k.stmt(generation, mesh)
        };
        let frame = data_rk_raw(&entry, x, 1, &k.statement_body(&stmt));
        let got = limit::recv(&mut r, &frame);
        assert_eq!(
            got.as_ref().map(drop).map_err(|e| e.clone()),
            Err(CoreError::HaltedBy(HaltCause::Table(FailureId::R02))),
            "{what} in a halting DATA_RK still halts: {got:?}"
        );
        assert!(r.stored().hot.counters.halted, "{what}: the halt is stored");
        assert!(r.s.view().halted, "{what}: view().halted");
        let after = limit::data("i2r", 0, 1, b"after the halt");
        assert_eq!(
            limit::recv(&mut r, &after).map(drop),
            Err(CoreError::Halted),
            "{what}: the halted session accepts nothing"
        );
    }

    let (_i, mut r) = limit::pair();
    let conflicting = k.stmt(
        1,
        Caps {
            max_body: mesh.max_body - 1,
            ..mesh
        },
    );
    let frame = data_rk_raw(&entry, x, 1, &k.statement_body(&conflicting));
    let got = limit::recv(&mut r, &frame);
    assert!(
        is_capability(&got, "K03"),
        "a refused statement in a halting DATA_RK is its K-row: {got:?}"
    );
    assert!(
        !r.s.view().halted && !r.stored().hot.counters.halted,
        "a body refused by a K-row never reaches a §9 row"
    );
}

/// Unit `c8-statement-in-data-rk-through-the-exchange` (draft §7.8.5
/// "Sending", §5 of the design note; C8O-25, a merge condition of the slice
/// review). Two fresh F0 sessions on Meshtastic exchange statements through
/// `poll` (I's, R's answer, I's answer), with no state written by the test.
/// I then sends until it proposes epoch 1 (cadence (a)), and boots on
/// MeshCore: its restatement, generation 2, leaves at its next poll as a
/// DATA_RK that repeats the proposal (§9.1 line 727). Delivered to R before
/// the proposal itself, it is accepted, delivers nothing, and its ratchet
/// part reaches the §9 rows: R accepts the proposal (Turn at cs = 1). R
/// answers at its next poll under epoch 1; I takes the answer and steps. R
/// then obeys I's MeshCore limits, and both sides deliver each body once.
pub fn c8_statement_in_data_rk_through_the_exchange() {
    let k = K::read();
    let mesh = k.caps_of(&MESHTASTIC);
    let core = k.caps_of(&MESHCORE);
    let wants = u64::from(k.wants_ack);
    let i0 = Book::of_chain(&k, "i2r", ck0("i2r"));
    let r0 = Book::of_chain(&k, "r2i", ck0("r2i"));
    let (mut i, mut r) = fresh_pair();

    // The exchange, at the session level.
    let rel = poll(&mut i);
    assert_eq!(
        statements(&k, &i0, &rel.frames),
        vec![Stmt {
            flags: wants,
            ..k.stmt(1, mesh)
        }],
        "I's first poll releases its statement"
    );
    assert!(forward(&mut r, &rel.frames, "R takes I's statement").is_empty());
    let rel = poll(&mut r);
    assert_eq!(
        statements(&k, &r0, &rel.frames),
        vec![Stmt {
            flags: wants,
            ack_generation: 1,
            ..k.stmt(1, mesh)
        }],
        "R's poll answers, asking for an acknowledgement"
    );
    assert!(forward(&mut i, &rel.frames, "I takes R's answer").is_empty());
    let rel = poll(&mut i);
    assert_eq!(
        statements(&k, &i0, &rel.frames),
        vec![Stmt {
            ack_generation: 1,
            ..k.stmt(1, mesh)
        }],
        "I answers, wants_ack clear"
    );
    assert!(forward(&mut r, &rel.frames, "R takes I's answer").is_empty());
    let rel = poll(&mut r);
    assert!(
        statements(&k, &r0, &rel.frames).is_empty(),
        "R: nothing owed after the exchange"
    );
    forward(&mut i, &rel.frames, "R's poll");
    let rel = poll(&mut i);
    assert!(
        statements(&k, &i0, &rel.frames).is_empty(),
        "I: nothing owed after the exchange"
    );
    forward(&mut r, &rel.frames, "I's poll");

    // I sends until its message frame is a DATA_RK (cadence (a), line 725;
    // a statement counts as a frame there, design note section 5).
    let most = u32::from(m4as::cadence_frames()) + 1;
    let mut proposal = None;
    for n in 0..most {
        let body = format!("i{n}").into_bytes();
        let rel = must(limit::send(&mut i, &body), "I's send before its proposal");
        let last = limit::message_of(&rel, "I's send").to_vec();
        if f0s::frame_type(&last) == limit::code("DATA_RK") {
            let (_, plain) = open_plain(&i0, &last).expect("I's proposal opens under epoch 0");
            let (x1, absorb) = limit::proposal_of(&plain);
            assert_eq!(absorb, 0, "premise: absorb 0 (empty queues)");
            proposal = Some((rel.frames.clone(), body, x1));
            break;
        }
        let got = forward(&mut r, &rel.frames, "R takes I's epoch-0 DATA");
        assert_eq!(got, vec![body], "R delivers I's DATA once");
    }
    let (held, body, x1) = proposal.expect("I proposes within cadence (a)");
    assert_eq!(
        i.s.view().ratchet,
        Some(RatchetState::Proposing),
        "premise: I is Proposing"
    );

    // I boots on MeshCore: generation 2 is owed and leaves at the next poll.
    let booted = reload(&mut i, MESHCORE);
    assert!(
        statements(&k, &i0, &booted.frames).is_empty(),
        "a load releases no statement"
    );
    assert_eq!(i.s.view().ratchet, Some(RatchetState::Proposing));
    let rel = poll(&mut i);
    let messages: Vec<&Vec<u8>> = rel
        .frames
        .iter()
        .filter(|f| f[0] != k.resync_code)
        .collect();
    assert_eq!(messages.len(), 1, "one message frame: the statement");
    let (ty, plain) = open_plain(&i0, messages[0]).expect("under I's epoch-0 chain");
    assert_eq!(
        ty,
        FrameType::DataRk,
        "Proposing: the statement goes as DATA_RK"
    );
    let (x, absorb) = limit::proposal_of(&plain);
    assert_eq!((x, absorb), (x1, 0), "it repeats the proposal (line 727)");
    assert_eq!(
        plain[k.rk_fixed..],
        k.statement_body(&Stmt {
            flags: wants,
            ack_generation: 1,
            ..k.stmt(2, core)
        })[..],
        "its body is I's restatement, generation 2 for MeshCore"
    );

    // R takes the boot frames and the statement before the proposal.
    let mut first = booted.frames.clone();
    first.extend(rel.frames.iter().cloned());
    assert!(
        forward(&mut r, &first, "R takes I's DATA_RK statement").is_empty(),
        "a statement is never delivered"
    );
    let v = r.s.view();
    assert_eq!(
        (v.ratchet, v.cs),
        (Some(RatchetState::Turn), 1),
        "the statement's DATA_RK reached the §9 rows: R accepted the proposal"
    );
    assert_eq!(
        forward(&mut r, &held, "R takes the proposal's own frames"),
        vec![body],
        "the user DATA_RK is delivered once"
    );

    // R answers under epoch 1; I takes it and steps.
    let e1 = epoch1(&x1);
    let r1 = Book::of_chain(&k, "r2i", e1[2]);
    let i1 = Book::of_chain(&k, "i2r", e1[1]);
    let rel = poll(&mut r);
    assert_eq!(
        statements_in(&k, &[&r1, &r0], &rel.frames, "R's answer"),
        vec![Stmt {
            ack_generation: 2,
            ..k.stmt(1, mesh)
        }],
        "R answers I's generation 2"
    );
    assert!(forward(&mut i, &rel.frames, "I takes R's answer").is_empty());
    let v = i.s.view();
    assert_eq!(
        (v.ratchet, v.cs),
        (Some(RatchetState::Wait), 1),
        "I took R's epoch-1 frame: Wait at cs = 1"
    );
    let rel = poll(&mut i);
    assert!(
        statements_in(&k, &[&i1, &i0], &rel.frames, "I's poll").is_empty(),
        "I's generation 2 is acknowledged"
    );

    // R obeys I's MeshCore statement; both deliver once.
    let r_most = k.limit(&mesh, &core);
    let before = r.mutations();
    assert_eq!(
        limit::send(&mut r, &vec![0x52; r_most + 1]).map(drop),
        Err(CoreError::BodyTooLong),
        "R's body above I's MeshCore limit"
    );
    assert_eq!(r.mutations(), before, "a refused send writes nothing");
    let message = vec![0x61; r_most];
    let rel = must(limit::send(&mut r, &message), "R's largest body");
    assert_eq!(
        forward(&mut i, &rel.frames, "R's largest body"),
        vec![message],
        "delivered once"
    );
    let message = vec![0x62];
    let rel = must(limit::send(&mut i, &message), "I's send after the step");
    assert_eq!(
        forward(&mut r, &rel.frames, "I's send after the step"),
        vec![message],
        "delivered once"
    );
}

/// Unit `c8-capped-session-holds-its-statement` (draft §7.8.5 "Sending", last
/// sentence; design note section 5; C8O-25, a merge condition of the slice
/// review). R, after the exchange (`limit::pair`), is capped in chain 0
/// (`send_lease` = A + 240, A = 0). The test plays I: its statement,
/// generation 2, acknowledges R's generation 5, so R shows K-06 and owes
/// generation 6, due at once. While capped, R's polls release no message
/// frame. I's DATA_RK replaces R's sending chain and releases the cap; R's
/// next poll releases generation 6, under epoch 1.
pub fn c8_capped_session_holds_its_statement() {
    let k = K::read();
    let mesh = k.caps_of(&MESHTASTIC);
    let wants = u64::from(k.wants_ack);
    let (_i, mut r) = limit::pair();
    limit::boot_sending_at(&mut r, m3s::cap(), 0);
    assert!(r.s.view().capped, "premise: R capped (G2)");

    let stmt = Stmt {
        ack_generation: 5,
        ..k.stmt(2, mesh)
    };
    let frame = f0s::data_under(&m3s::msg_entry("i2r", 0, 0), &k.statement_body(&stmt));
    let got = limit::recv(&mut r, &frame);
    assert!(is_capability(&got, "K06"), "K-06: {got:?}");
    for n in 0..3 {
        let rel = poll(&mut r);
        assert!(
            rel.frames.iter().all(|f| f[0] == k.resync_code),
            "poll {n}: a capped session holds its statement (no message frame)"
        );
    }
    assert!(r.s.view().capped, "still capped");

    let x1 = m4as::keypair(0x0a).1;
    let releasing = limit::data_rk_under(&m3s::msg_entry("i2r", 0, 1), x1, 0, b"releases");
    let got = must(limit::recv(&mut r, &releasing), "I's DATA_RK");
    assert_eq!(f0s::delivered(&got), Some(b"releases".to_vec()));
    assert!(
        got.notices.contains(&Notice::CapReleased) && !r.s.view().capped,
        "the cap is released"
    );
    let e1 = epoch1(&x1);
    let r1 = Book::of_chain(&k, "r2i", e1[2]);
    let r0 = Book::of_chain(&k, "r2i", ck0("r2i"));
    let rel = poll(&mut r);
    assert_eq!(
        statements_in(&k, &[&r1, &r0], &rel.frames, "R's poll"),
        vec![Stmt {
            flags: wants,
            ack_generation: 2,
            ..k.stmt(6, mesh)
        }],
        "after the release R's next poll releases the held statement"
    );
}
