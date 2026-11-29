//! Hand-built `SessionState` values for the codec units (plan 2026-11-21,
//! 1.1, 1.2, 1.3, 1.6.4). Every secret is a distinct marker (a SHA-256 of a
//! name), so a test can find a field in an encoded record by searching for
//! its marker and then reach its neighbours through the field order of 1.1.
//!
//! Oracle assumption (recorded in progress.md): `codec::encode_state` is
//! total over the types, i.e. it encodes whatever the types hold; strictness
//! is the decoder's (1.3). Units that need an impossible state build it with
//! the types and encode it; units that need an impossible byte patch it.
#![allow(dead_code)]

use cairn_conformance::spec;
use cairn_core::braid::{
    Authenticator, BraidCold, BraidHot, BraidSlots, BraidState, HdrSlot, CT1_OBJECT_LEN,
    CT2_OBJECT_LEN, EK_VECTOR_LEN, HDR_OBJECT_LEN,
};
use cairn_core::chain::{RecvChain, SendChain};
use cairn_core::ratchet::{AbsorbQueue, OwnSecret, RatchetCold, RatchetState};
use cairn_core::resync::{LastResync, RecvResync, SendResync, RESYNC_FRAME_LEN};
use cairn_core::session::{
    ChainRole, ColdState, HotState, OtherRecvChain, ProposedChain, SessionCounters, SessionState,
};
use cairn_core::{Entry, Role, Skipped};
use cairn_primitives::hash::sha256;
use cairn_primitives::mlkem768_inc::{
    keygen_derand, EncapsState, ENCAPS_STATE_LEN, HEADER_LEN, KEYGEN_SEED_LEN,
};
use cairn_primitives::SecretBytes;

/// A 32-byte marker that occurs nowhere else.
pub fn marker(name: &str) -> [u8; 32] {
    sha256(&[b"f0 marker ", name.as_bytes()])
}

/// `len` marker bytes (a chain of markers).
pub fn marker_bytes(name: &str, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len + 32);
    let mut n = 0u32;
    while out.len() < len {
        out.extend_from_slice(&marker(&format!("{name}/{n}")));
        n += 1;
    }
    out.truncate(len);
    out
}

pub fn entry(name: &str) -> Entry {
    let bytes: [u8; 48] = marker_bytes(name, 48).try_into().unwrap();
    Entry::from_bytes(&bytes, false)
}

pub fn secret(name: &str) -> SecretBytes<32> {
    SecretBytes::new(marker(name))
}

/// The shape of a hand-built state.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub role: Role,
    pub ratchet: RatchetState,
    pub braid: BraidState,
    /// Two ahead chains (the fullest hot case of 1.2) instead of retained + ahead.
    pub two_ahead: bool,
}

impl Shape {
    pub fn fullest() -> Self {
        Shape {
            role: Role::I,
            ratchet: RatchetState::Proposing,
            braid: BraidState::Ct1Received,
            two_ahead: false,
        }
    }

    /// `cs` consistent with the turn rule of line 701 (I holds the turn when c is even).
    pub fn cs(&self) -> u32 {
        let even_for_turn = matches!(self.ratchet, RatchetState::Turn | RatchetState::Proposing);
        match (self.role, even_for_turn) {
            (Role::I, true) | (Role::R, false) => 2,
            _ => 3,
        }
    }

    /// The Braid epoch: the ek sender is I in odd epochs (§10.3).
    pub fn braid_epoch(&self) -> u64 {
        let odd = is_sender_state(self.braid) == (self.role == Role::I);
        if odd {
            1
        } else {
            2
        }
    }
}

pub const ALL_BRAID: [BraidState; 11] = [
    BraidState::KeysUnsampled,
    BraidState::KeysSampled,
    BraidState::HeaderSent,
    BraidState::Ct1Received,
    BraidState::EkSentCt1Received,
    BraidState::NoHeaderReceived,
    BraidState::HeaderReceived,
    BraidState::Ct1Sampled,
    BraidState::Ct1Acknowledged,
    BraidState::EkReceivedCt1Sampled,
    BraidState::Ct2Sampled,
];

pub fn is_sender_state(state: BraidState) -> bool {
    matches!(
        state,
        BraidState::KeysUnsampled
            | BraidState::KeysSampled
            | BraidState::HeaderSent
            | BraidState::Ct1Received
            | BraidState::EkSentCt1Received
    )
}

/// The slot set of 1.6.4, as `[dk, hdr, ek, ct1, ct2, encaps]`.
pub fn slot_set(state: BraidState) -> [bool; 6] {
    match state {
        BraidState::KeysUnsampled | BraidState::NoHeaderReceived => [false; 6],
        BraidState::KeysSampled => [true, true, true, false, false, false],
        BraidState::HeaderSent => [true, false, true, false, false, false],
        BraidState::Ct1Received => [true, false, true, true, false, false],
        BraidState::EkSentCt1Received => [true, false, false, true, false, false],
        BraidState::HeaderReceived => [false, true, false, false, false, false],
        BraidState::Ct1Sampled => [false, true, false, true, false, true],
        BraidState::Ct1Acknowledged => [false, true, false, false, false, true],
        BraidState::EkReceivedCt1Sampled => [false, true, true, true, false, true],
        BraidState::Ct2Sampled => [false, false, false, false, true, false],
    }
}

pub fn slots_of(slots: &BraidSlots) -> [bool; 6] {
    [
        slots.dk.is_some(),
        slots.hdr.is_some(),
        slots.ek.is_some(),
        slots.ct1.is_some(),
        slots.ct2.is_some(),
        slots.encaps.is_some(),
    ]
}

fn boxed<const N: usize>(name: &str) -> Box<[u8; N]> {
    Box::new(marker_bytes(name, N).try_into().unwrap())
}

pub fn braid_slots(state: BraidState) -> BraidSlots {
    let [dk, hdr, ek, ct1, ct2, encaps] = slot_set(state);
    let seed: [u8; KEYGEN_SEED_LEN] = marker_bytes("dk seed", KEYGEN_SEED_LEN).try_into().unwrap();
    BraidSlots {
        dk: dk.then(|| keygen_derand(&SecretBytes::new(seed)).unwrap().0),
        hdr: hdr.then(|| {
            if is_sender_state(state) {
                HdrSlot::Object(boxed::<HDR_OBJECT_LEN>("hdr object"))
            } else {
                HdrSlot::Header(marker_bytes("header", HEADER_LEN).try_into().unwrap())
            }
        }),
        ek: ek.then(|| boxed::<EK_VECTOR_LEN>("ek")),
        ct1: ct1.then(|| boxed::<CT1_OBJECT_LEN>("ct1")),
        ct2: ct2.then(|| *boxed::<CT2_OBJECT_LEN>("ct2")),
        encaps: encaps.then(|| {
            let raw: [u8; ENCAPS_STATE_LEN] =
                marker_bytes("encaps", ENCAPS_STATE_LEN).try_into().unwrap();
            EncapsState::from_bytes(&SecretBytes::new(raw))
        }),
    }
}

/// Block, entries and positions of the hand-built chains (arbitrary values
/// inside the 1.3 rules: a ≠ 0 with F present and send_lease >= a + 1, k <= r).
pub const SEND_BLOCK: u32 = 5;
pub const ANNOUNCED: u32 = 5;
pub const LEASE: u32 = 6;
pub const ACKED: u32 = 4;
pub const RECV_B: u32 = 7;
pub const OPENED: u32 = 9;
pub const KEPT: u32 = 8;
pub const CADENCE_A: u16 = 17;
pub const RETENTION: u16 = 13;
pub const BRAID_HOT: BraidHot = BraidHot {
    user_frames: 150,
    allowance_used: 5,
    refill_user_frames: 3,
    emit_index: 7,
};

pub fn entries(name: &str, n: usize) -> Vec<Entry> {
    (0..n).map(|i| entry(&format!("{name}/{i}"))).collect()
}

pub fn recv_chain(name: &str, epoch: u32, rows: usize) -> RecvChain {
    let index: Vec<u8> = (0..u8::try_from(rows).unwrap()).collect();
    RecvChain::restored(
        epoch,
        RECV_B,
        entries(name, rows),
        index,
        secret(&format!("{name} bk")),
    )
    .unwrap()
}

pub fn last_resync(cs: u32) -> LastResync {
    LastResync {
        frame: marker_bytes("F", RESYNC_FRAME_LEN).try_into().unwrap(),
        ack_epoch: cs,
        ack_block: 3,
        capped: true,
    }
}

/// Every hot field present and non-zero (unit f0-hot-v2-round-trip).
/// R7-C8 (proposed ruling, `stages/00_design/output/u5_capabilities_design.md`
/// section 9; draft `docs/spec-drafts/v0.4/capabilities.md` §7.8.7; round 3,
/// C8O-20): the counters of a fresh full session as `establish_full` stores
/// them, read back from its record. The fixture takes its capability state
/// from here, so it holds only a state a run reaches (own generation 1,
/// nothing from the peer) and the build may decode the 28 bytes strictly
/// (§7.8.7 "Strict decoding"). The oracle pins no member of that state.
pub fn fresh_counters() -> SessionCounters {
    static FRESH: std::sync::OnceLock<SessionCounters> = std::sync::OnceLock::new();
    *FRESH.get_or_init(|| {
        let p = crate::support::full_pair();
        let (hot, cold) = p.si.load_session(0).expect("I's fresh records");
        let st = cairn_core::codec::decode_state(&hot, &cold).expect("a fresh session decodes");
        st.hot.counters
    })
}

pub fn hot(shape: &Shape) -> HotState {
    let cs = shape.cs();
    let mut skipped = Skipped::new();
    for n in 0..64u32 {
        let epoch = if n % 2 == 0 { cs } else { cs - 1 };
        skipped.push(epoch, n, entry(&format!("skipped/{n}")));
    }
    let others = if shape.two_ahead {
        vec![
            OtherRecvChain {
                role: ChainRole::Ahead,
                chain: recv_chain("ahead a", cs + 1, 32),
                resync: Some((RecvResync { opened: 3, kept: 2 }, secret("ahead a rsk"))),
            },
            OtherRecvChain {
                role: ChainRole::Ahead,
                chain: recv_chain("ahead b", cs + 1, 32),
                resync: Some((RecvResync { opened: 3, kept: 2 }, secret("ahead b rsk"))),
            },
        ]
    } else {
        vec![
            OtherRecvChain {
                role: ChainRole::Retained,
                chain: recv_chain("retained", cs - 1, 32),
                resync: None,
            },
            OtherRecvChain {
                role: ChainRole::Ahead,
                chain: recv_chain("ahead", cs + 1, 32),
                resync: Some((RecvResync { opened: 3, kept: 2 }, secret("ahead rsk"))),
            },
        ]
    };
    HotState {
        send: SendChain::restored(
            cs,
            SEND_BLOCK,
            0,
            entries("send", 32),
            secret("send bk"),
            true,
            LEASE,
        ),
        send_resync: SendResync {
            announced: ANNOUNCED,
            last: Some(last_resync(cs)),
            sealed_since: true,
            acked: ACKED,
        },
        send_rsk: secret("send rsk"),
        proposed: (shape.ratchet == RatchetState::Proposing).then(|| ProposedChain {
            epoch: cs + 1,
            chain_key: secret("proposed ck"),
            rsk: secret("proposed rsk"),
        }),
        recv: recv_chain("recv", cs, 32),
        recv_resync: RecvResync {
            opened: OPENED,
            kept: KEPT,
        },
        recv_rsk: secret("recv rsk"),
        others,
        counters: SessionCounters {
            halted: true,
            cadence_a: CADENCE_A,
            retention: RETENTION,
            braid: BRAID_HOT,
            // R7-C8: the capability state (28 hot bytes), as a real fresh
            // full session stores it (round 3, C8O-20; `fresh_counters`).
            caps: fresh_counters().caps,
        },
        skipped,
    }
}

pub fn ratchet(shape: &Shape) -> RatchetCold {
    let own = |name: &str| OwnSecret {
        x: secret(name),
        public: marker(&format!("{name} public")),
        absorb: true,
    };
    RatchetCold {
        state: shape.ratchet,
        cs: shape.cs(),
        rk: secret("rk"),
        peer_x: Some(marker("peer x")),
        peer_absorb: true,
        own: (shape.ratchet != RatchetState::Turn).then(|| own("own x")),
    }
}

pub fn queue_of_two() -> AbsorbQueue {
    let mut queue = AbsorbQueue::new();
    queue.push(3, secret("queued 1"), true).unwrap();
    queue.push(4, secret("queued 2"), false).unwrap();
    queue
}

pub fn cold(shape: &Shape) -> ColdState {
    let epoch = shape.braid_epoch();
    ColdState {
        role: shape.role,
        th: marker("th"),
        fp_i: marker("fp i"),
        fp_r: marker("fp r"),
        ratchet: Some(ratchet(shape)),
        queue: queue_of_two(),
        braid: Some(BraidCold {
            state: shape.braid,
            epoch,
            auth: Authenticator::init(epoch, &secret("auth")).unwrap(),
            slots: braid_slots(shape.braid),
        }),
    }
}

pub fn state(shape: &Shape) -> SessionState {
    SessionState {
        hot: hot(shape),
        cold: cold(shape),
    }
}

/// Bytes of the §7.1 RESYNC frame as the tables give it.
pub fn resync_frame_len() -> usize {
    spec::frame_total("message") + spec::frame_total("RESYNC plaintext")
}
