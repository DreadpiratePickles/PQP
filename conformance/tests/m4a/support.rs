//! Shared fixtures of the M4a units (plan 2026-11-21, 4.3, the pure ratchet
//! machine). Every expected value is computed here from primitives and from
//! the specification text (§9.1 lines 701 to 727, read through
//! `cairn_conformance::spec` and the frozen file), never read back from the
//! code under test. Inputs (secrets, fingerprints, keys) are arbitrary test
//! values, not vectors.
#![allow(dead_code)]

use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

use cairn_conformance::spec;
use cairn_core::ratchet::{
    on_event, OwnSecret, RatchetCold, RatchetCtx, RatchetEffect, RatchetEvent, RatchetOutcome,
    RatchetState, RefuseReason,
};
use cairn_core::{combine, AbsorbQueue, Component, CoreError, HaltCause, Role, ShowError};
use cairn_primitives::{
    hkdf_expand_sha256, x25519, CheckedEntropy, Entropy, PrimError, SecretBytes,
};

const SPEC: &str = include_str!("../../../docs/spec/cairn-wire-v0.3.md");

pub const TH: [u8; 32] = [0x11; 32];

pub fn fp(n: u8) -> [u8; 32] {
    let mut out = [0x44; 32];
    out[0] = n;
    out
}

pub fn marker32(name: &str) -> [u8; 32] {
    cairn_primitives::hash::sha256(&[b"m4a ", name.as_bytes()])
}

// ---------------------------------------------------------------------------
// Entropy sources (not vectors: any bytes do).
// ---------------------------------------------------------------------------

/// A deterministic source that counts its draws.
pub struct Counted {
    pub next: u128,
    pub draws: Rc<Cell<u32>>,
}

impl Entropy for Counted {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.draws.set(self.draws.get() + 1);
        self.next += 1;
        let mut state = self.next;
        for chunk in out.chunks_mut(16) {
            chunk.copy_from_slice(&state.to_le_bytes()[..chunk.len()]);
            state = state.wrapping_mul(0x9E37).wrapping_add(1);
        }
        Ok(())
    }
}

/// A stuck source: every byte equal, which `CheckedEntropy` refuses for any
/// draw of 16 bytes or more (the RNG test of §4 fails).
pub struct Stuck;

impl Entropy for Stuck {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        out.fill(0x42);
        Ok(())
    }
}

pub type Rng = CheckedEntropy<Counted>;

/// A checked source and the counter of its draws.
pub fn counted(seed: u128) -> (Rng, Rc<Cell<u32>>) {
    let draws = Rc::new(Cell::new(0));
    (
        CheckedEntropy::new(Counted {
            next: seed,
            draws: draws.clone(),
        }),
        draws,
    )
}

/// An X25519 key pair drawn from a seeded source (the test's own keys).
pub fn keypair(seed: u128) -> (SecretBytes<32>, [u8; 32]) {
    let (mut r, _) = counted(seed.wrapping_mul(7919).wrapping_add(13));
    x25519::keygen(&mut r).unwrap()
}

pub fn copy_secret(s: &SecretBytes<32>) -> SecretBytes<32> {
    SecretBytes::new(*s.expose())
}

// ---------------------------------------------------------------------------
// Values read from the frozen text.
// ---------------------------------------------------------------------------

/// The §9.1 block from `S_(c+1)  = Combine(` to the end of the code block.
fn section_9_1() -> &'static str {
    let start = SPEC.find("S_(c+1)  = Combine(").expect("§9.1 Combine");
    let end = start + SPEC[start..].find("```").expect("end of the §9.1 block");
    &SPEC[start..end]
}

/// The `Expand(S_c, "label", 32)` lines of §9.1 (lines 714 to 718), in order.
pub fn expand_lines() -> Vec<(String, String)> {
    let out: Vec<(String, String)> = section_9_1()
        .lines()
        .filter(|l| l.contains("= Expand(S_c, \""))
        .map(|l| {
            let name = l.split('=').next().unwrap().trim().to_string();
            let label = l.split('"').nth(1).unwrap().to_string();
            (name, label)
        })
        .collect();
    assert_eq!(
        out.len(),
        5,
        "five Expand lines (lines 714 to 718): {out:?}"
    );
    let names: Vec<&str> = out.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        ["RK_c", "CK_i2r,c", "CK_r2i,c", "RSK_i2r,c", "RSK_r2i,c"],
        "the order of lines 714 to 718 is the field order of EpochKeys"
    );
    for (_, label) in &out {
        assert!(spec::labels().contains(label), "{label} is in the registry");
    }
    out
}

/// Label, suite byte and component names of the §9.1 `Combine` (lines 706 to 711).
fn step_combine() -> (String, u8, Vec<String>) {
    let block = section_9_1();
    let first = block.lines().next().unwrap();
    let label = first.split('"').nth(1).unwrap().to_string();
    assert!(
        spec::labels().contains(&label),
        "{label} is in the registry"
    );
    let suite_text = first.split(", ").nth(1).unwrap();
    let suite = u8::from_str_radix(suite_text.trim_start_matches("0x"), 16).unwrap();
    let names: Vec<String> = block
        .lines()
        .filter_map(|l| l.split("(\"").nth(1))
        .filter_map(|rest| rest.split('"').next())
        .filter(|n| !n.starts_with("cairn/"))
        .map(str::to_string)
        .collect();
    assert_eq!(names.len(), 3, "three components: {names:?}");
    (label, suite, names)
}

/// Cadence (a): the number of frames of line 725, "(a) it has sent 32 frames
/// in its current sending epoch", read from the text.
pub fn cadence_frames() -> u16 {
    let anchor = "(a) it has sent ";
    assert_eq!(
        SPEC.matches(anchor).count(),
        1,
        "one cadence (a) sentence (line 725)"
    );
    let at = SPEC.find(anchor).unwrap() + anchor.len();
    let rest = &SPEC[at..];
    assert!(
        rest.contains(" frames in its current sending epoch"),
        "line 725 wording"
    );
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let n: u16 = digits.parse().expect("cadence (a) number");
    assert!(
        rest[digits.len()..].starts_with(" frames in its current sending epoch"),
        "line 725 wording"
    );
    n
}

/// Line 701: the turn to propose epoch c+1 belongs to I when c is even and
/// to R when c is odd. Computed here, never through `turn_holder`.
pub fn holder(c: u32) -> Role {
    let line = SPEC
        .lines()
        .find(|l| l.contains("The **turn** to propose epoch c+1"))
        .expect("line 701");
    assert!(
        line.contains("belongs to I when c is even and to R when c is odd"),
        "line 701 wording"
    );
    if c.is_multiple_of(2) {
        Role::I
    } else {
        Role::R
    }
}

pub fn other(role: Role) -> Role {
    match role {
        Role::I => Role::R,
        Role::R => Role::I,
    }
}

pub fn expand32(key: &[u8; 32], label: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    hkdf_expand_sha256(&SecretBytes::new(*key), label.as_bytes(), &mut out).unwrap();
    out
}

/// The five values of lines 714 to 718 from an epoch secret, in field order
/// of `EpochKeys` (rk, ck_i2r, ck_r2i, rsk_i2r, rsk_r2i).
pub fn five(s: &[u8; 32]) -> [[u8; 32]; 5] {
    let lines = expand_lines();
    let mut out = [[0u8; 32]; 5];
    for (k, (_, label)) in lines.iter().enumerate() {
        out[k] = expand32(s, label);
    }
    out
}

/// `RK_c` of an epoch secret (line 714).
pub fn rk_of(s: &[u8; 32]) -> [u8; 32] {
    five(s)[0]
}

/// `S_(c+1)` as the test computes it (lines 706 to 711): ctx is
/// `u32(c+1) || u64(e_abs)`; components root, x25519 and, for absorb 1, braid.
pub fn own_step(
    rk: &[u8; 32],
    dh: &[u8; 32],
    x_next: &[u8; 32],
    x_c: &[u8; 32],
    absorbed: Option<(&[u8; 32], u64)>,
    next_epoch: u32,
) -> [u8; 32] {
    let (label, suite, names) = step_combine();
    let e_abs = absorbed.map(|(_, e)| e).unwrap_or(0);
    let mut ctx = next_epoch.to_be_bytes().to_vec();
    ctx.extend_from_slice(&e_abs.to_be_bytes());
    let mut parts = vec![
        Component {
            name: &names[0],
            ss: rk,
            ct: b"",
            pk: b"",
        },
        Component {
            name: &names[1],
            ss: dh,
            ct: x_next,
            pk: x_c,
        },
    ];
    if let Some((key, _)) = absorbed {
        parts.push(Component {
            name: &names[2],
            ss: key,
            ct: b"",
            pk: b"",
        });
    }
    *combine(&label, suite, &fp(1), &fp(2), &TH, &ctx, &parts)
        .unwrap()
        .expose()
}

// ---------------------------------------------------------------------------
// One party of the machine-level tests.
// ---------------------------------------------------------------------------

pub struct Party {
    pub role: Role,
    pub cold: RatchetCold,
    pub queue: AbsorbQueue,
}

pub fn own(x: &SecretBytes<32>, public: [u8; 32], absorb: bool) -> OwnSecret {
    OwnSecret {
        x: copy_secret(x),
        public,
        absorb,
    }
}

pub fn party(
    role: Role,
    state: RatchetState,
    cs: u32,
    rk: [u8; 32],
    peer_x: Option<([u8; 32], bool)>,
    own_secret: Option<OwnSecret>,
) -> Party {
    Party {
        role,
        cold: RatchetCold {
            state,
            cs,
            rk: SecretBytes::new(rk),
            peer_x: peer_x.map(|(x, _)| x),
            peer_absorb: peer_x.is_some_and(|(_, a)| a),
            own: own_secret,
        },
        queue: AbsorbQueue::new(),
    }
}

/// Wait at cs = c: the peer holds the turn (line 701), this party holds `x_c`
/// (its own last proposal, or `x_0` for R at c = 0).
pub fn wait_at(c: u32, rk: [u8; 32], x_c: &SecretBytes<32>, x_c_pub: [u8; 32]) -> Party {
    party(
        other(holder(c)),
        RatchetState::Wait,
        c,
        rk,
        None,
        Some(own(x_c, x_c_pub, false)),
    )
}

/// Turn at cs = c: this party holds the turn and the peer's `X_c` with its absorb.
pub fn turn_at(c: u32, rk: [u8; 32], peer_x: [u8; 32], peer_absorb: bool) -> Party {
    party(
        holder(c),
        RatchetState::Turn,
        c,
        rk,
        Some((peer_x, peer_absorb)),
        None,
    )
}

/// Proposing at cs = c: this party proposed c+1 with `x_(c+1)` and holds
/// `RK_(c+1)`, and keeps the peer's `X_c` for the echo row (line 752).
pub fn proposing_at(
    c: u32,
    rk_next: [u8; 32],
    peer_x: ([u8; 32], bool),
    x_next: &SecretBytes<32>,
    x_next_pub: [u8; 32],
    absorb: bool,
) -> Party {
    party(
        holder(c),
        RatchetState::Proposing,
        c,
        rk_next,
        Some(peer_x),
        Some(own(x_next, x_next_pub, absorb)),
    )
}

pub fn ctx(limit: bool, frames_in_epoch: u16, rng_ok: bool) -> RatchetCtx {
    RatchetCtx {
        limit,
        frames_in_epoch,
        rng_ok,
    }
}

pub fn call<E: Entropy>(
    p: &Party,
    cx: &RatchetCtx,
    ev: RatchetEvent<'_>,
    rng: Option<&mut CheckedEntropy<E>>,
) -> Result<RatchetOutcome, CoreError> {
    on_event(&p.cold, &p.queue, cx, p.role, &fp(1), &fp(2), &TH, ev, rng)
}

/// A call with no entropy source.
pub fn call0(
    p: &Party,
    cx: &RatchetCtx,
    ev: RatchetEvent<'_>,
) -> Result<RatchetOutcome, CoreError> {
    call::<Counted>(p, cx, ev, None)
}

/// The same call, any panic reported as a failure naming `what` (R9).
pub fn call_no_panic(
    p: &Party,
    cx: &RatchetCtx,
    ev: RatchetEvent<'_>,
    what: &str,
) -> Result<RatchetOutcome, CoreError> {
    match catch_unwind(AssertUnwindSafe(|| call0(p, cx, ev))) {
        Ok(r) => r,
        Err(_) => panic!("{what}: on_event panicked (R9: no panic on any input)"),
    }
}

/// An `Ok` outcome; the panic message of an `Err` names it (`NotImplemented`
/// at Stage B).
pub fn ok(r: Result<RatchetOutcome, CoreError>, what: &str) -> RatchetOutcome {
    r.expect(what)
}

/// An `Err` that is not `NotImplemented` (a skeleton never satisfies it).
pub fn err(r: Result<RatchetOutcome, CoreError>, what: &str) -> CoreError {
    match r {
        Err(CoreError::NotImplemented) => panic!("{what}: NotImplemented"),
        Err(e) => e,
        Ok(o) => panic!(
            "{what}: expected an error, got Ok with effects {:?}",
            kinds(&o)
        ),
    }
}

// ---------------------------------------------------------------------------
// Effects, compared as plain values.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    SendData,
    SendProposal([u8; 32], bool),
    Stepped(u32),
    Switched(u32),
    Popped(u64),
    Deliver,
    Refuse(RefuseReason),
    ShowError(ShowError),
    Halt(HaltCause),
}

pub fn kinds(o: &RatchetOutcome) -> Vec<Kind> {
    o.effects
        .iter()
        .map(|e| match e {
            RatchetEffect::SendData => Kind::SendData,
            RatchetEffect::SendProposal { x, absorb } => Kind::SendProposal(*x, *absorb),
            RatchetEffect::Stepped { next_epoch, .. } => Kind::Stepped(*next_epoch),
            RatchetEffect::Switched { cs } => Kind::Switched(*cs),
            RatchetEffect::Popped { braid_epoch } => Kind::Popped(*braid_epoch),
            RatchetEffect::Deliver => Kind::Deliver,
            RatchetEffect::Refuse(r) => Kind::Refuse(*r),
            RatchetEffect::ShowError(s) => Kind::ShowError(*s),
            RatchetEffect::Halt(h) => Kind::Halt(*h),
        })
        .collect()
}

/// The outcome changes no stored field (the doc of `RatchetOutcome`: fields
/// left as they are carry `None`).
pub fn assert_no_change(o: &RatchetOutcome, what: &str) {
    assert!(o.state.is_none(), "{what}: state changed: {:?}", o.state);
    assert!(o.cs.is_none(), "{what}: cs changed: {:?}", o.cs);
    assert!(o.rk.is_none(), "{what}: RK changed");
    assert!(o.peer_x.is_none(), "{what}: the peer's X changed");
    assert!(o.own.is_none(), "{what}: the own secret changed");
    assert!(!o.pop, "{what}: the queue is popped");
}

/// A drop that halts: exactly one effect, `Halt(cause)`, and no change at all
/// (R7-26 (i): nothing else of the frame's effects is applied; no body).
pub fn assert_halt(o: &RatchetOutcome, cause: HaltCause, what: &str) {
    assert_eq!(kinds(o), vec![Kind::Halt(cause)], "{what}: effects");
    assert_no_change(o, what);
}

/// A delivery with no ratchet change: exactly `[Deliver]`.
pub fn assert_deliver_only(o: &RatchetOutcome, what: &str) {
    assert_eq!(kinds(o), vec![Kind::Deliver], "{what}: effects");
    assert_no_change(o, what);
}

/// The keys of the one `Stepped` effect.
pub fn stepped(o: &RatchetOutcome, what: &str) -> (u32, [[u8; 32]; 5]) {
    let found: Vec<(u32, [[u8; 32]; 5])> = o
        .effects
        .iter()
        .filter_map(|e| match e {
            RatchetEffect::Stepped { next_epoch, keys } => Some((
                *next_epoch,
                [
                    *keys.rk.expose(),
                    *keys.ck_i2r.expose(),
                    *keys.ck_r2i.expose(),
                    *keys.rsk_i2r.expose(),
                    *keys.rsk_r2i.expose(),
                ],
            )),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "{what}: exactly one Stepped effect");
    found[0]
}

/// The outcome carries `S_(c+1) = s_next` (its five values in `Stepped` and
/// its `RK` in `rk`).
pub fn assert_stepped_to(o: &RatchetOutcome, next_epoch: u32, s_next: &[u8; 32], what: &str) {
    let (epoch, keys) = stepped(o, what);
    assert_eq!(epoch, next_epoch, "{what}: Stepped epoch");
    let want = five(s_next);
    let names = ["RK", "CK_i2r", "CK_r2i", "RSK_i2r", "RSK_r2i"];
    for k in 0..5 {
        assert_eq!(
            keys[k], want[k],
            "{what}: {} of epoch {next_epoch}",
            names[k]
        );
    }
    let rk =
        o.rk.as_ref()
            .unwrap_or_else(|| panic!("{what}: RK_c not replaced (line 721)"));
    assert_eq!(rk.expose(), &want[0], "{what}: stored RK is RK_(c+1)");
}

/// The own secret the outcome stores: `Some(Some(_))`.
pub fn new_own<'a>(o: &'a RatchetOutcome, what: &str) -> &'a OwnSecret {
    match &o.own {
        Some(Some(s)) => s,
        Some(None) => panic!("{what}: own secret erased, expected a new one"),
        None => panic!("{what}: own secret unchanged, expected a new one"),
    }
}

pub fn has_switch(o: &RatchetOutcome) -> bool {
    kinds(o).iter().any(|k| matches!(k, Kind::Switched(_)))
}

pub fn has_step(o: &RatchetOutcome) -> bool {
    kinds(o).iter().any(|k| matches!(k, Kind::Stepped(_)))
}

/// Applies an outcome to a party, as the session would after its commit (test
/// code: the oracle's own reading of `RatchetOutcome`'s fields).
pub fn apply(o: RatchetOutcome, p: &mut Party) {
    if let Some(s) = o.state {
        p.cold.state = s;
    }
    if let Some(cs) = o.cs {
        p.cold.cs = cs;
    }
    if let Some(rk) = o.rk {
        p.cold.rk = rk;
    }
    if let Some((x, a)) = o.peer_x {
        p.cold.peer_x = Some(x);
        p.cold.peer_absorb = a;
    }
    if let Some(own) = o.own {
        p.cold.own = own;
    }
    if o.pop {
        assert!(p.queue.pop().is_some(), "apply: pop of an empty queue");
    }
}

/// The oldest queued key of a party, as (key bytes, epoch); built by the test.
pub fn queue_with(keys: &[(u64, [u8; 32], bool)]) -> AbsorbQueue {
    let mut q = AbsorbQueue::new();
    for (e, k, confirmed) in keys {
        q.push(*e, SecretBytes::new(*k), *confirmed).unwrap();
    }
    q
}

/// The effects equal `want` as a multiset (the order of effects is not part
/// of the interface, 1.6.2).
pub fn assert_kinds_set(o: &RatchetOutcome, want: &[Kind], what: &str) {
    let got = kinds(o);
    let mut rest = got.clone();
    for k in want {
        let at = rest
            .iter()
            .position(|g| g == k)
            .unwrap_or_else(|| panic!("{what}: missing effect {k:?}; got {got:?}"));
        rest.remove(at);
    }
    assert!(
        rest.is_empty(),
        "{what}: extra effects {rest:?}; got {got:?}"
    );
}

/// The keys of one epoch step as the test builds them: this party's `x_c`
/// and `X_c`, the peer's next `x_(c+1)` and `X_(c+1)`, and `RK_c`.
pub struct Fix {
    pub c: u32,
    pub rk: [u8; 32],
    pub x_c: SecretBytes<32>,
    pub x_c_pub: [u8; 32],
    pub x_n: SecretBytes<32>,
    pub x_n_pub: [u8; 32],
}

pub fn fix(c: u32) -> Fix {
    let (x_c, x_c_pub) = keypair(u128::from(c) * 10 + 1);
    let (x_n, x_n_pub) = keypair(u128::from(c) * 10 + 2);
    Fix {
        c,
        rk: marker32(&format!("RK_{c}")),
        x_c,
        x_c_pub,
        x_n,
        x_n_pub,
    }
}

/// `S_(c+1)` for a proposal `X_(c+1)` answering `X_c` (both sides agree; the
/// test computes it from the proposer's secret).
pub fn s_next(f: &Fix, absorbed: Option<(&[u8; 32], u64)>) -> [u8; 32] {
    let dh = x25519::dh(&f.x_n, &f.x_c_pub).unwrap();
    own_step(
        &f.rk,
        dh.expose(),
        &f.x_n_pub,
        &f.x_c_pub,
        absorbed,
        f.c.wrapping_add(1),
    )
}

pub fn table(id: cairn_core::FailureId) -> HaltCause {
    HaltCause::Table(id)
}

/// All-zero-output public keys for X25519: the test checks its own premise
/// (that `x25519::dh` of the receiver's secret with them is refused as all
/// zero, `PrimError::InvalidPublicKey`) instead of trusting a list.
pub fn zero_dh_points(x: &SecretBytes<32>) -> Vec<[u8; 32]> {
    let mut one = [0u8; 32];
    one[0] = 1;
    let candidates = [[0u8; 32], one];
    for p in &candidates {
        assert!(
            matches!(x25519::dh(x, p), Err(PrimError::InvalidPublicKey)),
            "premise: {p:?} gives an all-zero X25519 output (line 721, R-03)"
        );
    }
    candidates.to_vec()
}
