//! Shared fixtures of the M5a units (plan 2026-11-21, 4.4: the pure Braid
//! machine of §10 with its §11 transport binding, machine level only). Every
//! expected value is computed here from primitives and from the specification
//! text (§2, §10.1 to §10.5, §11, §12, read through `cairn_conformance::spec`,
//! `cairn_conformance::record_bounds` and the frozen file), never read back
//! from the code under test. Inputs (seeds, keys, objects) are arbitrary test
//! values, not vectors; the one premise a fixture relies on (the header hash
//! order of the incremental ML-KEM library, revision 6 of §10.2) is asserted
//! before use, as in M4a's `zero_dh_points`.
//!
//! Conventions (rulings in `stages/02_build/loop/m5a/progress.md`): a halt is
//! an `Ok` outcome whose only effect is `Halt(cause)` and that changes nothing
//! else; fields left unchanged carry `None`; an outcome always carries the
//! full new `hot`; effects are compared as a multiset except where a row
//! allows exactly one; SLOT and DUE in a state with no row for them return an
//! empty outcome (line 837), while a CHUNK or ACK with no row is `DropB01`;
//! only a SLOT seals a chunk, so a transition that arms emission on any other
//! event defers its first chunk to the next SLOT.
#![allow(dead_code)]

use std::cell::Cell;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

use cairn_conformance::record_bounds::braid_last_index;
use cairn_conformance::spec;
use cairn_core::braid::transport::{Pushed, Transport};
use cairn_core::braid::{
    self, BraidCold, BraidEffect, BraidEvent, BraidHot, BraidOutcome, BraidParams, BraidRam,
    BraidSlots, BraidState, HdrSlot, ObjectKind, SlotName, SlotValue, CT1_OBJECT_LEN,
    CT2_OBJECT_LEN, HDR_OBJECT_LEN,
};
use cairn_core::{Authenticator, CoreError, FailureId, HaltCause, Role, RuledFailure, ShowError};
use cairn_primitives::mlkem768_inc::{
    encaps1_derand, encaps2, keygen_derand, DecapsKey, EncapsState, CT1_LEN, CT2_LEN,
    EK_VECTOR_LEN, HEADER_LEN, KEYGEN_SEED_LEN,
};
use cairn_primitives::{hash, CheckedEntropy, Entropy, SecretBytes};

const SPEC: &str = include_str!("../../../docs/spec/cairn-wire-v0.3.md");

pub fn marker32(name: &str) -> [u8; 32] {
    hash::sha256(&[b"m5a ", name.as_bytes()])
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
    fn fill(&mut self, out: &mut [u8]) -> Result<(), cairn_primitives::PrimError> {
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

/// A scripted source: it replays bytes the test chose (KeyGen and Encaps1
/// randomness of the exchange driver), and counts its draws.
pub struct Scripted {
    bytes: Vec<u8>,
    pos: usize,
    pub draws: Rc<Cell<u32>>,
}

impl Scripted {
    pub fn new(bytes: Vec<u8>) -> (Self, Rc<Cell<u32>>) {
        let draws = Rc::new(Cell::new(0));
        (
            Self {
                bytes,
                pos: 0,
                draws: draws.clone(),
            },
            draws,
        )
    }
}

impl Entropy for Scripted {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), cairn_primitives::PrimError> {
        self.draws.set(self.draws.get() + 1);
        let end = self.pos + out.len();
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(cairn_primitives::PrimError::InvalidLength)?;
        out.copy_from_slice(slice);
        self.pos = end;
        Ok(())
    }
}

/// A stuck source: every byte equal, which `CheckedEntropy` refuses for any
/// draw of 16 bytes or more (the RNG test fails).
pub struct Stuck;

impl Entropy for Stuck {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), cairn_primitives::PrimError> {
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

pub fn stuck() -> CheckedEntropy<Stuck> {
    CheckedEntropy::new(Stuck)
}

/// A checked source replaying `bytes` (the exchange driver scripts KeyGen and
/// Encaps1 randomness), and its draw counter.
pub fn scripted(bytes: Vec<u8>) -> (CheckedEntropy<Scripted>, Rc<Cell<u32>>) {
    let (inner, draws) = Scripted::new(bytes);
    (CheckedEntropy::new(inner), draws)
}

// ---------------------------------------------------------------------------
// Values read from the frozen text.
// ---------------------------------------------------------------------------

/// §2 "Healing cadence": the N of "one epoch per N frames carrying a user
/// body" (line 61).
pub fn healing_cadence() -> u16 {
    let cell = spec::suite_constant("Healing cadence");
    let rest = cell
        .strip_prefix("one epoch per ")
        .unwrap_or_else(|| panic!("specification: §2 Healing cadence cell {cell:?} changed"));
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    assert!(
        !digits.is_empty() && rest[digits.len()..].starts_with(" frames carrying a user body"),
        "specification: §2 Healing cadence cell {cell:?} changed"
    );
    digits.parse().expect("digits")
}

/// One row of the §10.5 allowance table (lines 926 to 931).
pub struct AllowanceRow {
    pub profile: String,
    pub payload: usize,
    /// k of HDR, EK, CT1 and CT2, in the table's order.
    pub k: [usize; 4],
    /// (n_A, n_B) at 20% loss.
    pub a20: (u16, u16),
    /// (n_A, n_B) at 40% loss.
    pub a40: (u16, u16),
}

/// The §10.5 allowance table, parsed; every parsed figure is cross-checked
/// against the cells it is built from (the n_A + n_B sum and the k count).
pub fn allowance_rows() -> Vec<AllowanceRow> {
    let header = spec::table_header_after("§10.5");
    assert_eq!(
        header.first().map(String::as_str),
        Some("Profile (§12)"),
        "specification: the §10.5 table starts with {header:?}"
    );
    let rows = spec::table_after("§10.5");
    assert_eq!(
        rows.len(),
        4,
        "specification: the §10.5 table has four profile rows"
    );
    let mut out = Vec::new();
    for row in rows {
        assert_eq!(row.cells.len(), 8, "§10.5 row {}: 8 cells", row.line);
        let ks: Vec<usize> = row.cells[2]
            .split(',')
            .map(|s| {
                s.trim().parse().unwrap_or_else(|_| {
                    panic!("§10.5 line {}: k cell {:?}", row.line, row.cells[2])
                })
            })
            .collect();
        assert_eq!(ks.len(), 4, "§10.5 line {}: k lists four objects", row.line);
        out.push(AllowanceRow {
            profile: row.cells[0].clone(),
            payload: row.cells[1]
                .trim()
                .parse()
                .unwrap_or_else(|_| panic!("§10.5 line {}: P {:?}", row.line, row.cells[1])),
            k: ks.try_into().expect("four"),
            a20: parse_allowance(&row.cells[5], row.line),
            a40: parse_allowance(&row.cells[7], row.line),
        });
    }
    out
}

/// "a + b = s, p" -> (a, b), asserting the printed sum.
fn parse_allowance(cell: &str, line: usize) -> (u16, u16) {
    let (pair, rest) = cell
        .split_once(" = ")
        .unwrap_or_else(|| panic!("§10.5 line {line}: allowance cell {cell:?}"));
    let mut parts = pair.split(" + ");
    let a: u16 = parts
        .next()
        .unwrap_or_else(|| panic!("§10.5 line {line}: allowance cell {cell:?}"))
        .trim()
        .parse()
        .expect("n_A");
    let b: u16 = parts
        .next()
        .unwrap_or_else(|| panic!("§10.5 line {line}: allowance cell {cell:?}"))
        .trim()
        .parse()
        .expect("n_B");
    assert!(parts.next().is_none(), "§10.5 line {line}: {cell:?}");
    let sum: u16 = rest
        .split(',')
        .next()
        .expect("the sum")
        .trim()
        .parse()
        .expect("the sum is a number");
    assert_eq!(a + b, sum, "§10.5 line {line}: {cell:?}");
    (a, b)
}

/// The object identifier formula of line 829, parsed from the text:
/// `(epoch mod 2^14) * 4 + kind`, kind 0 HDR, 1 EK, 2 CT1, 3 CT2.
pub struct ObjectIdFormula {
    pub modulus: u64,
    pub multiplier: u64,
    /// The kind of each code, in code order (0 to 3).
    pub kinds: [ObjectKind; 4],
}

pub fn object_id_formula() -> ObjectIdFormula {
    let line = SPEC.lines().nth(828).expect("line 829");
    assert!(
        line.contains("`object_id = (epoch mod 2^14) * 4 + kind`")
            && line.contains("kind 0 HDR, 1 EK, 2 CT1, 3 CT2"),
        "specification: line 829 (object identifier) changed: {line}"
    );
    let kinds_tail = line.split("with kind ").nth(1).expect("line 829 kinds");
    let kinds_end = kinds_tail.find('.').unwrap_or(kinds_tail.len());
    let mut kinds: [Option<ObjectKind>; 4] = [None; 4];
    for part in kinds_tail[..kinds_end].split(',') {
        let (code, name) = part
            .trim()
            .split_once(' ')
            .unwrap_or_else(|| panic!("line 829 kind part {part:?}"));
        let code: usize = code.parse().expect("kind code");
        let kind = match name.trim() {
            "HDR" => ObjectKind::Hdr,
            "EK" => ObjectKind::Ek,
            "CT1" => ObjectKind::Ct1,
            "CT2" => ObjectKind::Ct2,
            other => panic!("line 829 kind name {other:?}"),
        };
        assert!(code < 4 && kinds[code].is_none(), "line 829: code {code}");
        kinds[code] = Some(kind);
    }
    ObjectIdFormula {
        modulus: 1 << 14,
        multiplier: 4,
        kinds: kinds.map(|k| k.expect("line 829: every code 0 to 3 named")),
    }
}

/// The test's own object identifier, from the parsed formula.
pub fn own_object_id(epoch: u64, kind: ObjectKind) -> u16 {
    let f = object_id_formula();
    let code = f
        .kinds
        .iter()
        .position(|k| *k == kind)
        .expect("a code for the kind");
    u16::try_from(((epoch % f.modulus) * f.multiplier) + code as u64)
        .expect("14 bits plus two fit a u16 (line 829)")
}

/// Line 839: the ek-sending role is "I in odd epochs, R in even epochs".
pub fn own_ek_sender(epoch: u64) -> Role {
    let line = SPEC
        .lines()
        .find(|l| l.contains("Ek-sending role (Alice in the Braid;"))
        .expect("line 839");
    assert!(
        line.contains("I in odd epochs, R in even epochs"),
        "specification: line 839 (ek-sending role) changed: {line}"
    );
    if epoch % 2 == 1 {
        Role::I
    } else {
        Role::R
    }
}

/// The `Total:` of the four §10.2 object tables.
pub fn object_len(kind: ObjectKind) -> usize {
    match kind {
        ObjectKind::Hdr => spec::frame_total("Braid HDR object"),
        ObjectKind::Ek => spec::frame_total("Braid EK object"),
        ObjectKind::Ct1 => spec::frame_total("Braid CT1 object"),
        ObjectKind::Ct2 => spec::frame_total("Braid CT2 object"),
    }
}

/// The last chunk index before emission restarts at 0 (§10.5 line 908).
pub fn last_index() -> u8 {
    braid_last_index()
}

/// The eleven §10.3 state names (test-owned spelling, checked against both
/// tables by `ten_three_tables`).
pub fn name_of(state: BraidState) -> &'static str {
    match state {
        BraidState::KeysUnsampled => "KeysUnsampled",
        BraidState::KeysSampled => "KeysSampled",
        BraidState::HeaderSent => "HeaderSent",
        BraidState::Ct1Received => "Ct1Received",
        BraidState::EkSentCt1Received => "EkSentCt1Received",
        BraidState::NoHeaderReceived => "NoHeaderReceived",
        BraidState::HeaderReceived => "HeaderReceived",
        BraidState::Ct1Sampled => "Ct1Sampled",
        BraidState::Ct1Acknowledged => "Ct1Acknowledged",
        BraidState::EkReceivedCt1Sampled => "EkReceivedCt1Sampled",
        BraidState::Ct2Sampled => "Ct2Sampled",
    }
}

/// The state a §10.3 table cell names (the cell spelling is the enum's).
pub fn state_of_cell(cell: &str) -> BraidState {
    match cell.trim() {
        "KeysUnsampled" => BraidState::KeysUnsampled,
        "KeysSampled" => BraidState::KeysSampled,
        "HeaderSent" => BraidState::HeaderSent,
        "Ct1Received" => BraidState::Ct1Received,
        "EkSentCt1Received" => BraidState::EkSentCt1Received,
        "NoHeaderReceived" => BraidState::NoHeaderReceived,
        "HeaderReceived" => BraidState::HeaderReceived,
        "Ct1Sampled" => BraidState::Ct1Sampled,
        "Ct1Acknowledged" => BraidState::Ct1Acknowledged,
        "EkReceivedCt1Sampled" => BraidState::EkReceivedCt1Sampled,
        "Ct2Sampled" => BraidState::Ct2Sampled,
        other => panic!("specification: §10.3 state cell {other:?} is not a BraidState name"),
    }
}

/// Both §10.3 state tables (sender table 0, receiver table 1), asserting the
/// eleven states are partitioned between them (each state may have several
/// rows, in one table only).
pub fn ten_three_tables() -> (Vec<spec::Row>, Vec<spec::Row>) {
    let sender = spec::state_rows("10.3", 0);
    let receiver = spec::state_rows("10.3", 1);
    let states_of = |rows: &[spec::Row]| -> Vec<BraidState> {
        rows.iter().map(|r| state_of_cell(&r.cells[0])).collect()
    };
    let mut sender_states = states_of(&sender);
    let mut receiver_states = states_of(&receiver);
    sender_states.sort_by_key(|s| *s as u8);
    sender_states.dedup();
    receiver_states.sort_by_key(|s| *s as u8);
    receiver_states.dedup();
    for s in &sender_states {
        assert!(
            !receiver_states.contains(s),
            "specification: §10.3 lists {s:?} in both tables"
        );
    }
    let mut all = sender_states.clone();
    all.extend(receiver_states);
    all.sort_by_key(|s| *s as u8);
    all.dedup();
    assert_eq!(all.len(), 11, "specification: §10.3 holds eleven states");
    (sender, receiver)
}

// ---------------------------------------------------------------------------
// ML-KEM fixtures and the objects of §10.2.
// ---------------------------------------------------------------------------

/// The shared encapsulation view both sides of an exchange need: the peer's
/// header and vector, the test's encapsulation against them, and the shared
/// secret. The premise (line 797/801, revision 6: the header is ek_seed then
/// hek, hek = SHA3-256 of the vector then the seed) is asserted here.
pub struct Encap {
    pub header: [u8; HEADER_LEN],
    pub vector: [u8; EK_VECTOR_LEN],
    pub encaps: EncapsState,
    pub ct1: [u8; CT1_LEN],
    pub ct2: [u8; CT2_LEN],
    pub ss: SecretBytes<32>,
}

/// The test's encapsulation against keys given as header and vector (the
/// exchange driver: for epoch 1 against its own keys, for epoch 2 against
/// the keys it scripted into the peer's KeyGen).
pub fn encap_against(name: &str, header: [u8; HEADER_LEN], vector: [u8; EK_VECTOR_LEN]) -> Encap {
    let m = SecretBytes::new(marker32(&format!("{name} encaps")));
    let (ct1, encaps, ss) = encaps1_derand(&header, &m).expect("encaps1");
    let ct2 = encaps2(&encaps, &header, &vector).expect("encaps2");
    assert_pair(&header, &vector);
    Encap {
        header,
        vector,
        encaps,
        ct1,
        ct2,
        ss,
    }
}

/// A matched ML-KEM pair for the row fixtures: the ek sender's keys plus the
/// encapsulation against them.
pub struct Pair {
    pub dk: DecapsKey,
    pub encap: Encap,
}

/// The test's own key pair plus an encapsulation against it, for `name`.
pub fn pair(name: &str) -> Pair {
    let mut kg = [0u8; KEYGEN_SEED_LEN];
    kg[..32].copy_from_slice(&marker32(&format!("{name} keygen a")));
    kg[32..].copy_from_slice(&marker32(&format!("{name} keygen b")));
    let (dk, header, vector) = keygen_derand(&SecretBytes::new(kg)).expect("keygen");
    Pair {
        dk,
        encap: encap_against(name, header, vector),
    }
}

/// The revision-6 premise, asserted before an encapsulation is used.
fn assert_pair(header: &[u8; HEADER_LEN], vector: &[u8; EK_VECTOR_LEN]) {
    let seed = &header[..32];
    let hek = hash::sha3_256(&[vector, seed]);
    assert_eq!(
        &header[32..],
        &hek[..],
        "premise: hek is SHA3-256 of ek_vector then ek_seed (line 797, revision 6)"
    );
}

/// K_pq(e) as the test computes it (§10.4).
pub fn own_k(ss: &SecretBytes<32>, e: u64) -> SecretBytes<32> {
    cairn_core::kdf_ok(ss, e).expect("kdf_ok")
}

/// The authenticator the row fixtures use "at epoch e before the key output":
/// `Authenticator::init(e, marker)`. Row fixtures need internal consistency
/// only (the objects' MACs are built and checked under the same value); the
/// real chain from B_init is driven by `AuthChain` below.
pub fn auth_before(e: u64) -> Authenticator {
    Authenticator::init(e, &SecretBytes::new(marker32(&format!("fixture auth {e}"))))
        .expect("authenticator init")
}

/// `before.updated(e, K)` with K = KDF_OK(ss, e), the authenticator the
/// updated party commits at transitions 5 and 7 (§10.3, deviation 5).
pub fn auth_after(before: &Authenticator, e: u64, ss: &SecretBytes<32>) -> Authenticator {
    before.updated(e, &own_k(ss, e)).expect("updated")
}

/// A probe that two authenticators are the same value (the type has no
/// equality: two MAC computations are compared, as the F0 pins do).
pub fn same_auth(a: &Authenticator, b: &Authenticator, e: u64, probe: &[u8]) -> bool {
    a.mac_hdr(e, probe).expect("mac_hdr") == b.mac_hdr(e, probe).expect("mac_hdr")
        && a.mac_ct(e, probe).expect("mac_ct") == b.mac_ct(e, probe).expect("mac_ct")
}

/// The HDR object: header then MacHdr(e, header) (§10.2).
pub fn hdr_object(auth: &Authenticator, e: u64, header: &[u8; HEADER_LEN]) -> [u8; HDR_OBJECT_LEN] {
    let mac = auth.mac_hdr(e, header).expect("mac_hdr");
    let mut o = [0u8; HDR_OBJECT_LEN];
    o[..HEADER_LEN].copy_from_slice(header);
    o[HEADER_LEN..].copy_from_slice(&mac);
    o
}

/// The CT2 object: ct2 then MacCt(e, ct1 || ct2) (§10.2).
pub fn ct2_object(
    auth: &Authenticator,
    e: u64,
    ct1: &[u8; CT1_LEN],
    ct2: &[u8; CT2_LEN],
) -> [u8; CT2_OBJECT_LEN] {
    let mut ct = Vec::with_capacity(CT1_LEN + CT2_LEN);
    ct.extend_from_slice(ct1);
    ct.extend_from_slice(ct2);
    let mac = auth.mac_ct(e, &ct).expect("mac_ct");
    let mut o = [0u8; CT2_OBJECT_LEN];
    o[..CT2_LEN].copy_from_slice(ct2);
    o[CT2_LEN..].copy_from_slice(&mac);
    o
}

// ---------------------------------------------------------------------------
// A party under test: the machine state plus hot counters and RAM.
// ---------------------------------------------------------------------------

pub struct B {
    pub cold: BraidCold,
    pub hot: BraidHot,
    pub ram: BraidRam,
}

pub fn empty_slots() -> BraidSlots {
    BraidSlots {
        dk: None,
        hdr: None,
        ek: None,
        ct1: None,
        ct2: None,
        encaps: None,
    }
}

pub fn ram() -> BraidRam {
    BraidRam {
        healing_requested: false,
        acks_owed: Vec::new(),
        transport: Transport::new(),
    }
}

/// A cold state in `state` at `epoch` with exactly the slot set the plan's
/// 1.6.4 table requires, filled from `f`. The authenticator is the fixture's
/// `auth_before(epoch)` everywhere except the receiver states past
/// transition 7, where the real machine has committed `Update(e, K)`.
pub fn cold_in(state: BraidState, epoch: u64, f: &Pair) -> BraidCold {
    let mut slots = empty_slots();
    let mut post_update = false;
    match state {
        BraidState::KeysUnsampled | BraidState::NoHeaderReceived => {}
        BraidState::KeysSampled => {
            slots.dk = Some(f.dk_copy());
            slots.hdr = Some(HdrSlot::Object(Box::new(hdr_object(
                &auth_before(epoch),
                epoch,
                &f.encap.header,
            ))));
            slots.ek = Some(Box::new(f.encap.vector));
        }
        BraidState::HeaderSent => {
            slots.dk = Some(f.dk_copy());
            slots.ek = Some(Box::new(f.encap.vector));
        }
        BraidState::Ct1Received => {
            slots.dk = Some(f.dk_copy());
            slots.ek = Some(Box::new(f.encap.vector));
            slots.ct1 = Some(Box::new(f.encap.ct1));
        }
        BraidState::EkSentCt1Received => {
            slots.dk = Some(f.dk_copy());
            slots.ct1 = Some(Box::new(f.encap.ct1));
        }
        BraidState::HeaderReceived => {
            slots.hdr = Some(HdrSlot::Header(f.encap.header));
        }
        BraidState::Ct1Sampled => {
            post_update = true;
            slots.hdr = Some(HdrSlot::Header(f.encap.header));
            slots.encaps = Some(f.encaps_copy());
            slots.ct1 = Some(Box::new(f.encap.ct1));
        }
        BraidState::Ct1Acknowledged => {
            post_update = true;
            slots.hdr = Some(HdrSlot::Header(f.encap.header));
            slots.encaps = Some(f.encaps_copy());
        }
        BraidState::EkReceivedCt1Sampled => {
            post_update = true;
            slots.hdr = Some(HdrSlot::Header(f.encap.header));
            slots.encaps = Some(f.encaps_copy());
            slots.ct1 = Some(Box::new(f.encap.ct1));
            slots.ek = Some(Box::new(f.encap.vector));
        }
        BraidState::Ct2Sampled => {
            post_update = true;
            let before = auth_before(epoch);
            slots.ct2 = Some(ct2_object(
                &auth_after(&before, epoch, &f.encap.ss),
                epoch,
                &f.encap.ct1,
                &f.encap.ct2,
            ));
        }
    }
    let before = auth_before(epoch);
    BraidCold {
        state,
        epoch,
        auth: if post_update {
            auth_after(&before, epoch, &f.encap.ss)
        } else {
            before
        },
        slots,
    }
}

impl Pair {
    /// A decapsulation-key copy for a slot (the fixture keeps its own).
    fn dk_copy(&self) -> DecapsKey {
        DecapsKey::from_bytes(&self.dk.to_bytes()).expect("decapsulation key copy")
    }
    fn encaps_copy(&self) -> EncapsState {
        EncapsState::from_bytes(&self.encap.encaps.to_bytes())
    }
}

/// A party in `state` at `epoch` with the 1.6.4 slots and zeroed hot counters.
pub fn party_in(state: BraidState, epoch: u64, f: &Pair) -> B {
    B {
        cold: cold_in(state, epoch, f),
        hot: BraidHot::default(),
        ram: ram(),
    }
}

/// `init` at epoch 1 for `role` (the only constructor the machine provides).
pub fn fresh(role: Role) -> B {
    let b_init = SecretBytes::new(marker32("fresh b_init"));
    B {
        cold: braid::init(role, b_init).expect("braid::init"),
        hot: BraidHot::default(),
        ram: ram(),
    }
}

// ---------------------------------------------------------------------------
// Events, calls and outcome assertions.
// ---------------------------------------------------------------------------

pub fn ev_slot() -> BraidEvent<'static> {
    BraidEvent::Slot
}

pub fn ev_due() -> BraidEvent<'static> {
    BraidEvent::Due
}

/// C(K, e): an accepted chunk that does not complete the object.
pub fn ev_inc(epoch: u64, kind: ObjectKind) -> BraidEvent<'static> {
    BraidEvent::Chunk {
        epoch,
        kind,
        outcome: Pushed::Incomplete,
    }
}

/// C*(K, e): an accepted chunk that completes the object.
pub fn ev_done<'a>(epoch: u64, kind: ObjectKind, object: &'a [u8]) -> BraidEvent<'a> {
    BraidEvent::Chunk {
        epoch,
        kind,
        outcome: Pushed::Completed(object),
    }
}

/// Late(K, e): a chunk of an object this party already completed.
pub fn ev_late(epoch: u64, kind: ObjectKind) -> BraidEvent<'static> {
    BraidEvent::Chunk {
        epoch,
        kind,
        outcome: Pushed::Late,
    }
}

/// A duplicate chunk (C-08): accepted without effect.
pub fn ev_dup(epoch: u64, kind: ObjectKind) -> BraidEvent<'static> {
    BraidEvent::Chunk {
        epoch,
        kind,
        outcome: Pushed::Duplicate,
    }
}

pub fn ev_ack(epoch: u64, kind: ObjectKind) -> BraidEvent<'static> {
    BraidEvent::Ack { epoch, kind }
}

pub fn ev_abs(epoch: u64) -> BraidEvent<'static> {
    BraidEvent::Absorbed { epoch }
}

pub fn call<E: Entropy>(
    b: &B,
    p: &BraidParams,
    queue_len: usize,
    ev: BraidEvent<'_>,
    rng: Option<&mut CheckedEntropy<E>>,
) -> Result<BraidOutcome, CoreError> {
    braid::on_event(&b.cold, b.hot, &b.ram, p, queue_len, ev, rng)
}

/// A call with no entropy source (the RNG test has failed).
pub fn call0(
    b: &B,
    p: &BraidParams,
    queue_len: usize,
    ev: BraidEvent<'_>,
) -> Result<BraidOutcome, CoreError> {
    call::<Counted>(b, p, queue_len, ev, None)
}

/// The same call, any panic reported as a failure naming `what` (R9).
pub fn call_no_panic(
    b: &B,
    p: &BraidParams,
    queue_len: usize,
    ev: BraidEvent<'_>,
    what: &str,
) -> Result<BraidOutcome, CoreError> {
    match catch_unwind(AssertUnwindSafe(|| call0(b, p, queue_len, ev))) {
        Ok(r) => r,
        Err(_) => panic!("{what}: on_event panicked (R9: no panic on any input)"),
    }
}

/// An `Ok` outcome; the panic message of an `Err` names it (`NotImplemented`
/// at Stage B).
pub fn ok(r: Result<BraidOutcome, CoreError>, what: &str) -> BraidOutcome {
    r.unwrap_or_else(|e| panic!("{what}: {e:?}"))
}

/// An `Err` that is not `NotImplemented` (a skeleton never satisfies it).
pub fn err(r: Result<BraidOutcome, CoreError>, what: &str) -> CoreError {
    match r {
        Err(CoreError::NotImplemented) => panic!("{what}: NotImplemented"),
        Err(e) => e,
        Ok(o) => panic!(
            "{what}: expected an error, got Ok with effects {:?}",
            kinds(&o)
        ),
    }
}

/// Params with explicit fields; `payload` is the profile chunk payload P.
pub fn params(
    allowance_sender: u16,
    allowance_receiver: u16,
    cadence: u16,
    payload: usize,
) -> BraidParams {
    BraidParams {
        allowance_sender,
        allowance_receiver,
        cadence,
        payload,
    }
}

/// Generous params so the allowance never interferes with a row test.
pub fn default_params() -> BraidParams {
    params(64, 64, healing_cadence(), 206)
}

pub fn table(id: FailureId) -> HaltCause {
    HaltCause::Table(id)
}

pub fn ruled(r: RuledFailure) -> HaltCause {
    HaltCause::Ruled(r)
}

/// Effects compared as plain values.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    SendChunk(u16, u8),
    OweAck(u16),
    OutputKey(u64, bool),
    Confirm(u64),
    EpochAdvanced(bool),
    StopEmitting,
    ShowError(ShowError),
    Halt(HaltCause),
    DropB01,
}

pub fn kinds(o: &BraidOutcome) -> Vec<Kind> {
    o.effects
        .iter()
        .map(|e| match e {
            BraidEffect::SendChunk { object_id, index } => Kind::SendChunk(*object_id, *index),
            BraidEffect::OweAck(id) => Kind::OweAck(*id),
            BraidEffect::OutputKey {
                epoch, confirmed, ..
            } => Kind::OutputKey(*epoch, *confirmed),
            BraidEffect::Confirm { epoch } => Kind::Confirm(*epoch),
            BraidEffect::EpochAdvanced { reseed } => Kind::EpochAdvanced(*reseed),
            BraidEffect::StopEmitting => Kind::StopEmitting,
            BraidEffect::ShowError(s) => Kind::ShowError(*s),
            BraidEffect::Halt(c) => Kind::Halt(*c),
            BraidEffect::DropB01 => Kind::DropB01,
        })
        .collect()
}

/// The effects equal `want` as a multiset (the order of effects is not part
/// of the frozen interface).
pub fn assert_kinds_set(o: &BraidOutcome, want: &[Kind], what: &str) {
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

/// The outcome changes no stored field and no slot (the doc of
/// `BraidOutcome`: fields left as they are carry `None`).
pub fn assert_no_change(o: &BraidOutcome, what: &str) {
    assert!(o.state.is_none(), "{what}: state changed: {:?}", o.state);
    assert!(o.epoch.is_none(), "{what}: epoch changed: {:?}", o.epoch);
    assert!(
        o.auth.is_none(),
        "{what}: the authenticator changed where the row keeps it"
    );
    assert!(o.set.is_empty(), "{what}: slots set: {:?}", set_names(o));
    assert!(
        o.clear.is_empty(),
        "{what}: slots cleared: {:?}",
        clear_names(o)
    );
}

/// A halt row: exactly one effect, `Halt(cause)`, and no change at all
/// (R7-26 (i): nothing else of the frame's effects is applied).
pub fn assert_halt(o: &BraidOutcome, cause: HaltCause, what: &str) {
    assert_eq!(kinds(o), vec![Kind::Halt(cause)], "{what}: effects");
    assert_no_change(o, what);
}

fn slot_name(n: SlotName) -> &'static str {
    match n {
        SlotName::Dk => "dk",
        SlotName::Hdr => "hdr",
        SlotName::Ek => "ek",
        SlotName::Ct1 => "ct1",
        SlotName::Ct2 => "ct2",
        SlotName::Encaps => "encaps",
    }
}

/// The set slots equal `want` as a multiset.
pub fn assert_set(o: &BraidOutcome, want: &[SlotName], what: &str) {
    let got = set_names(o);
    let mut rest = got.clone();
    for n in want {
        let at = rest
            .iter()
            .position(|g| g == n)
            .unwrap_or_else(|| panic!("{what}: slot {} not set", slot_name(*n)));
        rest.remove(at);
    }
    assert!(
        rest.is_empty(),
        "{what}: extra slots set: {:?}",
        rest.iter().map(|n| slot_name(*n)).collect::<Vec<_>>()
    );
}

/// The cleared slots equal `want` as a multiset.
pub fn assert_clear(o: &BraidOutcome, want: &[SlotName], what: &str) {
    let got = clear_names(o);
    let mut rest = got.clone();
    for n in want {
        let at = rest
            .iter()
            .position(|g| g == n)
            .unwrap_or_else(|| panic!("{what}: slot {} not cleared", slot_name(*n)));
        rest.remove(at);
    }
    assert!(
        rest.is_empty(),
        "{what}: extra slots cleared: {:?}",
        rest.iter().map(|n| slot_name(*n)).collect::<Vec<_>>()
    );
}

/// The set slots (sorted by name), for messages.
pub fn set_names(o: &BraidOutcome) -> Vec<SlotName> {
    let mut names: Vec<SlotName> = o
        .set
        .iter()
        .map(|v| match v {
            SlotValue::Dk(_) => SlotName::Dk,
            SlotValue::Hdr(_) => SlotName::Hdr,
            SlotValue::Ek(_) => SlotName::Ek,
            SlotValue::Ct1(_) => SlotName::Ct1,
            SlotValue::Ct2(_) => SlotName::Ct2,
            SlotValue::Encaps(_) => SlotName::Encaps,
        })
        .collect();
    names.sort_by_key(|n| *n as u8);
    names
}

/// The cleared slots (sorted by name).
pub fn clear_names(o: &BraidOutcome) -> Vec<SlotName> {
    let mut names = o.clear.clone();
    names.sort_by_key(|n| *n as u8);
    names
}

/// The one `SendChunk` effect's object id and index.
pub fn send_chunk(o: &BraidOutcome, what: &str) -> (u16, u8) {
    let found: Vec<(u16, u8)> = o
        .effects
        .iter()
        .filter_map(|e| match e {
            BraidEffect::SendChunk { object_id, index } => Some((*object_id, *index)),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "{what}: exactly one SendChunk effect");
    found[0]
}

/// The one `OutputKey` effect's epoch, key and confirmation flag.
pub fn output_key(o: &BraidOutcome, what: &str) -> (u64, [u8; 32], bool) {
    let found: Vec<(u64, [u8; 32], bool)> = o
        .effects
        .iter()
        .filter_map(|e| match e {
            BraidEffect::OutputKey {
                epoch,
                key,
                confirmed,
            } => Some((*epoch, *key.expose(), *confirmed)),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "{what}: exactly one OutputKey effect");
    found[0]
}

/// The `OweAck` ids, in order.
pub fn owed(o: &BraidOutcome) -> Vec<u16> {
    o.effects
        .iter()
        .filter_map(|e| match e {
            BraidEffect::OweAck(id) => Some(*id),
            _ => None,
        })
        .collect()
}

/// The one `Confirm` effect's epoch.
pub fn confirm_epoch(o: &BraidOutcome, what: &str) -> u64 {
    let found: Vec<u64> = o
        .effects
        .iter()
        .filter_map(|e| match e {
            BraidEffect::Confirm { epoch } => Some(*epoch),
            _ => None,
        })
        .collect();
    assert_eq!(found.len(), 1, "{what}: exactly one Confirm effect");
    found[0]
}

/// Applies an outcome to a party, as the session would after its commit (test
/// code: the oracle's own reading of `BraidOutcome`'s fields).
pub fn apply(o: BraidOutcome, b: &mut B) {
    if let Some(s) = o.state {
        b.cold.state = s;
    }
    if let Some(e) = o.epoch {
        b.cold.epoch = e;
    }
    if let Some(a) = o.auth {
        b.cold.auth = a;
    }
    for v in o.set {
        match v {
            SlotValue::Dk(k) => b.cold.slots.dk = Some(k),
            SlotValue::Hdr(h) => b.cold.slots.hdr = Some(h),
            SlotValue::Ek(v) => b.cold.slots.ek = Some(v),
            SlotValue::Ct1(c) => b.cold.slots.ct1 = Some(c),
            SlotValue::Ct2(c) => b.cold.slots.ct2 = Some(c),
            SlotValue::Encaps(s) => b.cold.slots.encaps = Some(s),
        }
    }
    for n in o.clear {
        match n {
            SlotName::Dk => b.cold.slots.dk = None,
            SlotName::Hdr => b.cold.slots.hdr = None,
            SlotName::Ek => b.cold.slots.ek = None,
            SlotName::Ct1 => b.cold.slots.ct1 = None,
            SlotName::Ct2 => b.cold.slots.ct2 = None,
            SlotName::Encaps => b.cold.slots.encaps = None,
        }
    }
    b.hot = o.hot;
}

// ---------------------------------------------------------------------------
// Slot extraction (objects the machine built, for delivery to the peer).
// ---------------------------------------------------------------------------

pub fn hdr_object_of(b: &B, what: &str) -> [u8; HDR_OBJECT_LEN] {
    match b.cold.slots.hdr.as_ref() {
        Some(HdrSlot::Object(o)) => **o,
        _ => panic!("{what}: the HDR object is not held"),
    }
}

pub fn header_of(b: &B, what: &str) -> [u8; HEADER_LEN] {
    match b.cold.slots.hdr.as_ref() {
        Some(HdrSlot::Header(h)) => *h,
        _ => panic!("{what}: the header is not held"),
    }
}

pub fn ek_object_of(b: &B, what: &str) -> [u8; EK_VECTOR_LEN] {
    **b.cold
        .slots
        .ek
        .as_ref()
        .unwrap_or_else(|| panic!("{what}: the ek vector is not held"))
}

pub fn ct1_object_of(b: &B, what: &str) -> [u8; CT1_OBJECT_LEN] {
    **b.cold
        .slots
        .ct1
        .as_ref()
        .unwrap_or_else(|| panic!("{what}: ct1 is not held"))
}

pub fn ct2_object_of(b: &B, what: &str) -> [u8; CT2_OBJECT_LEN] {
    *b.cold
        .slots
        .ct2
        .as_ref()
        .unwrap_or_else(|| panic!("{what}: the CT2 object is not held"))
}

// ---------------------------------------------------------------------------
// The real authenticator chain of an exchange (init at epoch 1, update(e, K)
// after the key output of epoch e), owned across epochs.
// ---------------------------------------------------------------------------

pub struct AuthChain {
    auth: Authenticator,
}

impl AuthChain {
    /// The chain both parties hold after pairing: `Authenticator::init(1,
    /// B_init)` (the doc of `braid::init`).
    pub fn new() -> Self {
        Self {
            auth: Authenticator::init(1, &SecretBytes::new(marker32("exchange b_init")))
                .expect("authenticator init"),
        }
    }

    /// The authenticator both parties hold entering epoch `e`.
    pub fn before(&self) -> &Authenticator {
        &self.auth
    }

    /// The authenticator both parties hold after the key output of epoch `e`
    /// (`before.updated(e, KDF_OK(ss, e))`); borrowed by the epoch driver,
    /// then threaded back with `advance`.
    pub fn updated_for(&self, e: u64, ss: &SecretBytes<32>) -> Authenticator {
        self.auth.updated(e, &own_k(ss, e)).expect("updated")
    }

    /// Thread the committed authenticator back after the epoch completes.
    pub fn advance(&mut self, committed: Authenticator) {
        self.auth = committed;
    }
}

// ---------------------------------------------------------------------------
// A two-machine exchange, the test as the network (N28: the Braid never
// holds the absorb queue; the test models each party's queue and passes its
// length, asserting the R7-16 invariant before every call). Objects move
// whole: the test delivers C and C* events as the §11 reassembler would
// present them; chunk-level transport is the transport units' job.
// ---------------------------------------------------------------------------

/// One party of an exchange: the machine plus the test's model of its absorb
/// queue, as (epoch, key, confirmed).
pub struct Peer {
    pub b: B,
    pub queue: Vec<(u64, [u8; 32], bool)>,
}

impl Peer {
    /// The length the caller passes to `on_event`, after asserting the
    /// R7-16 model invariant (at most two keys, N28).
    pub fn queue_len(&self, what: &str) -> usize {
        assert!(
            self.queue.len() <= 2,
            "{what}: the model queue holds more than two keys (R7-16)"
        );
        self.queue.len()
    }

    pub fn push_key(&mut self, e: u64, k: [u8; 32], confirmed: bool, what: &str) {
        assert!(
            self.queue.len() < 2,
            "{what}: the model pushes a third key (that is R-05, never a row)"
        );
        self.queue.push((e, k, confirmed));
    }

    pub fn confirm(&mut self, e: u64, what: &str) {
        let entry = self
            .queue
            .iter_mut()
            .find(|(qe, _, _)| *qe == e)
            .unwrap_or_else(|| panic!("{what}: the model queue holds no key of epoch {e}"));
        entry.2 = true;
    }

    pub fn keys(&self) -> Vec<(u64, [u8; 32], bool)> {
        self.queue.clone()
    }
}

/// One epoch of a back-to-back exchange between `tx` (the ek sender) and
/// `rx` (the ek receiver). Every step asserts the §10.3 row it drives.
/// `pair` is the test's encapsulation material for this epoch (against its
/// own keys for epoch 1, against the keys it scripted into the peer's KeyGen
/// for epoch 2); `before`/`after` are the authenticator chain values (the
/// driver asserts the machine commits exactly `after`).
pub struct Epoch<'a, E: Entropy> {
    pub e: u64,
    pub tx: &'a mut Peer,
    pub rx: &'a mut Peer,
    pub p: &'a BraidParams,
    pub pair: &'a Encap,
    pub before: &'a Authenticator,
    pub after: &'a Authenticator,
    pub tx_rng: &'a mut CheckedEntropy<E>,
    pub rx_rng: &'a mut CheckedEntropy<E>,
}

impl<'a, E: Entropy> Epoch<'a, E> {
    /// Transition 1 at DUE (R7-16: the queue holds fewer than two keys).
    /// Returns the HDR object the sender built.
    pub fn transition_1(&mut self) -> [u8; HDR_OBJECT_LEN] {
        let what = format!("epoch {}: transition 1 (DUE)", self.e);
        let qlen = self.tx.queue_len(&what);
        assert!(qlen < 2, "{what}: R7-16 premise (queue holds {qlen} keys)");
        let in_hot = self.tx.b.hot;
        let o = ok(
            call(&self.tx.b, self.p, qlen, ev_due(), Some(&mut self.tx_rng)),
            &what,
        );
        assert_kinds_set(&o, &[], &what);
        assert_eq!(o.state, Some(BraidState::KeysSampled), "{what}: next state");
        assert!(o.epoch.is_none(), "{what}: the epoch is unchanged");
        assert!(o.auth.is_none(), "{what}: the authenticator is unchanged");
        assert_set(&o, &[SlotName::Dk, SlotName::Hdr, SlotName::Ek], &what);
        assert_clear(&o, &[], &what);
        assert_eq!(o.hot.emit_index, 0, "{what}: a new object arms at index 0");
        assert_eq!(
            o.hot.allowance_used, in_hot.allowance_used,
            "{what}: DUE seals nothing"
        );
        apply(o, &mut self.tx.b);
        assert_eq!(self.tx.b.cold.epoch, self.e, "{what}: epoch kept");
        let obj = hdr_object_of(&self.tx.b, &what);
        let want = hdr_object(self.before, self.e, &self.pair.header);
        assert_eq!(obj, want, "{what}: the HDR object is header then MacHdr");
        obj
    }

    /// C(HDR, e) then C*(HDR, e) at the receiver: buffer row then transition
    /// 6 (R7-15: Encaps1 never runs at header completion).
    pub fn deliver_hdr(&mut self, obj: &[u8; HDR_OBJECT_LEN]) {
        let what = format!("epoch {}: C(HDR, e) (buffer)", self.e);
        let o = ok(
            call0(
                &self.rx.b,
                self.p,
                self.rx.queue_len(&what),
                ev_inc(self.e, ObjectKind::Hdr),
            ),
            &what,
        );
        assert_no_change(&o, &what);
        assert_eq!(o.state, None, "{what}: buffered, the state stays");

        let what = format!("epoch {}: transition 6 (C*(HDR, e))", self.e);
        let o = ok(
            call0(
                &self.rx.b,
                self.p,
                self.rx.queue_len(&what),
                ev_done(self.e, ObjectKind::Hdr, obj),
            ),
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
        apply(o, &mut self.rx.b);
    }

    /// The receiver's SLOT after the header: transition 7 (R7-15: never at
    /// header completion). Returns the CT1 object.
    pub fn transition_7(&mut self) -> [u8; CT1_OBJECT_LEN] {
        let what = format!("epoch {}: transition 7 (SLOT)", self.e);
        let qlen = self.rx.queue_len(&what);
        assert!(qlen < 2, "{what}: R7-16 premise (queue holds {qlen} keys)");
        let in_hot = self.rx.b.hot;
        let o = ok(
            call(&self.rx.b, self.p, qlen, ev_slot(), Some(&mut self.rx_rng)),
            &what,
        );
        let (ke, k, confirmed) = output_key(&o, &what);
        assert_eq!(ke, self.e, "{what}: the key is named by its epoch");
        assert!(
            !confirmed,
            "{what}: the receiver's key starts unconfirmed (§10.4)"
        );
        let (id, index) = send_chunk(&o, &what);
        assert_eq!(
            id,
            own_object_id(self.e, ObjectKind::Ct1),
            "{what}: CT1 emission"
        );
        assert_eq!(
            index, in_hot.emit_index,
            "{what}: the chunk of the armed index"
        );
        assert_eq!(
            o.hot.allowance_used,
            in_hot.allowance_used + 1,
            "{what}: the first chunk counts (R7-15)"
        );
        assert_kinds_set(
            &o,
            &[Kind::OutputKey(self.e, false), Kind::SendChunk(id, index)],
            &what,
        );
        assert_eq!(o.state, Some(BraidState::Ct1Sampled), "{what}: next state");
        assert_set(&o, &[SlotName::Encaps, SlotName::Ct1], &what);
        let want = own_k(&self.pair.ss, self.e);
        assert_eq!(k, *want.expose(), "{what}: K = KDF_OK(ss, e) (§10.4)");
        let committed = o
            .auth
            .as_ref()
            .unwrap_or_else(|| panic!("{what}: the updated authenticator is committed"));
        assert!(
            same_auth(committed, self.after, self.e, &self.pair.header),
            "{what}: Update(e, K) is committed (deviation 5)"
        );
        apply(o, &mut self.rx.b);
        self.rx
            .push_key(self.e, k, false, "transition 7 appends an unconfirmed key");
        ct1_object_of(&self.rx.b, &what)
    }

    /// C*(CT1, e) at the sender: transitions 2 and 3.
    pub fn deliver_ct1(&mut self, ct1: &[u8; CT1_OBJECT_LEN]) {
        let what = format!("epoch {}: transitions 2 and 3 (C*(CT1, e))", self.e);
        let o = ok(
            call0(
                &self.tx.b,
                self.p,
                self.tx.queue_len(&what),
                ev_done(self.e, ObjectKind::Ct1, ct1),
            ),
            &what,
        );
        assert_kinds_set(
            &o,
            &[
                Kind::OweAck(own_object_id(self.e, ObjectKind::Ct1)),
                Kind::StopEmitting,
            ],
            &what,
        );
        assert_eq!(o.state, Some(BraidState::Ct1Received), "{what}: next state");
        assert_set(&o, &[SlotName::Ct1], &what);
        assert_clear(&o, &[SlotName::Hdr], &what);
        apply(o, &mut self.tx.b);
    }

    /// C*(EK, e) at the receiver: transition 10, then A(CT1, e): transition
    /// 12 (arms CT2; the first CT2 chunk goes out at the next SLOT). Returns
    /// the CT2 object.
    pub fn deliver_ek_and_ack_ct1(&mut self, vector: &[u8; EK_VECTOR_LEN]) -> [u8; CT2_OBJECT_LEN] {
        let what = format!("epoch {}: transition 10 (C*(EK, e))", self.e);
        let o = ok(
            call0(
                &self.rx.b,
                self.p,
                self.rx.queue_len(&what),
                ev_done(self.e, ObjectKind::Ek, vector),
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
        apply(o, &mut self.rx.b);

        let what = format!("epoch {}: transition 12 (A(CT1, e))", self.e);
        let in_hot = self.rx.b.hot;
        let o = ok(
            call0(
                &self.rx.b,
                self.p,
                self.rx.queue_len(&what),
                ev_ack(self.e, ObjectKind::Ct1),
            ),
            &what,
        );
        assert_kinds_set(&o, &[], &what);
        assert_eq!(o.state, Some(BraidState::Ct2Sampled), "{what}: next state");
        assert_set(&o, &[SlotName::Ct2], &what);
        assert_clear(&o, &[SlotName::Encaps], &what);
        assert!(
            o.set.iter().all(|v| !matches!(v, SlotValue::Encaps(_))),
            "{what}: the Encaps1 state is erased at Encaps2"
        );
        apply(o, &mut self.rx.b);

        let what = format!("epoch {}: the first CT2 chunk (SLOT)", self.e);
        let o = ok(
            call0(&self.rx.b, self.p, self.rx.queue_len(&what), ev_slot()),
            &what,
        );
        let (id, index) = send_chunk(&o, &what);
        assert_eq!(
            id,
            own_object_id(self.e, ObjectKind::Ct2),
            "{what}: CT2 emission"
        );
        assert_eq!(index, 0, "{what}: the armed object starts at index 0");
        assert_kinds_set(&o, &[Kind::SendChunk(id, index)], &what);
        assert_eq!(
            o.hot.allowance_used,
            in_hot.allowance_used + 1,
            "{what}: the chunk counts"
        );
        apply(o, &mut self.rx.b);
        ct2_object_of(&self.rx.b, &what)
    }

    /// C*(CT2, e) at the sender: transitions 4 and 5. Returns the sender's
    /// output key.
    pub fn deliver_ct2(&mut self, ct2: &[u8; CT2_OBJECT_LEN]) -> [u8; 32] {
        let what = format!("epoch {}: transitions 4 and 5 (C*(CT2, e))", self.e);
        let qlen = self.tx.queue_len(&what);
        assert!(qlen < 2, "{what}: R7-16 premise (queue holds {qlen} keys)");
        // Ruling 10's premise (the Stage C review's required fix): make the
        // per-epoch counters live going into transition 5 — the sender sent
        // user-body frames this epoch and holds a partially-refilled
        // allowance — so the reset asserted below discriminates against a
        // Stage D implementation that carries the counts across the epoch.
        let emit_index_in = self.tx.b.hot.emit_index;
        self.tx.b.hot.user_frames = 5;
        self.tx.b.hot.refill_user_frames = 7;
        let o = ok(
            call0(
                &self.tx.b,
                self.p,
                qlen,
                ev_done(self.e, ObjectKind::Ct2, ct2),
            ),
            &what,
        );
        let (ke, k, confirmed) = output_key(&o, &what);
        assert_eq!(ke, self.e, "{what}: the key is named by its epoch");
        assert!(
            confirmed,
            "{what}: the sender's key is confirmed at transition 5 (§10.4)"
        );
        let want = own_k(&self.pair.ss, self.e);
        assert_eq!(k, *want.expose(), "{what}: K = KDF_OK(ss, e) (§10.4)");
        assert_kinds_set(
            &o,
            &[
                Kind::OutputKey(self.e, true),
                Kind::OweAck(own_object_id(self.e, ObjectKind::Ct2)),
                Kind::EpochAdvanced(true),
            ],
            &what,
        );
        assert_eq!(
            o.state,
            Some(BraidState::NoHeaderReceived),
            "{what}: next state"
        );
        assert_eq!(o.epoch, Some(self.e + 1), "{what}: e := e + 1");
        assert_set(&o, &[], &what);
        assert_clear(&o, &[SlotName::Ek, SlotName::Dk], &what);
        let committed = o
            .auth
            .as_ref()
            .unwrap_or_else(|| panic!("{what}: the updated authenticator is committed"));
        assert!(
            same_auth(committed, self.after, self.e, &self.pair.header),
            "{what}: Update(e, K) is committed (deviation 5)"
        );
        // Ruling 10: the epoch advance resets the per-epoch counters to 0;
        // emit_index is not reset by the epoch. A no-reset or reset-to-any-
        // thing-but-0 Stage D implementation fails these three.
        assert_eq!(
            o.hot.user_frames, 0,
            "{what}: user_frames resets to 0 at the epoch advance (ruling 10)"
        );
        assert_eq!(
            o.hot.allowance_used, 0,
            "{what}: allowance_used resets to 0 at the epoch advance (ruling 10)"
        );
        assert_eq!(
            o.hot.refill_user_frames, 0,
            "{what}: refill_user_frames resets to 0 at the epoch advance (ruling 10)"
        );
        assert_eq!(
            o.hot.emit_index, emit_index_in,
            "{what}: emit_index is not reset by the epoch (ruling 10)"
        );
        apply(o, &mut self.tx.b);
        self.tx
            .push_key(self.e, k, true, "transition 5 appends a confirmed key");
        k
    }

    /// A(CT2, e) at the receiver: transition 13.
    pub fn ack_ct2(&mut self) {
        let what = format!("epoch {}: transition 13 (A(CT2, e))", self.e);
        let qlen = self.rx.queue_len(&what);
        assert!(qlen < 2, "{what}: R7-16 premise (queue holds {qlen} keys)");
        // Ruling 10's premise (the Stage C review's required fix): the
        // receiver spent two chunks of its allowance this epoch (transition
        // 7's first chunk and the CT2 SLOT of `deliver_ek_and_ack_ct1`),
        // sent user-body frames, and holds a partially-refilled allowance —
        // so the reset asserted below discriminates.
        let in_hot = self.rx.b.hot;
        assert_eq!(
            in_hot.allowance_used, 2,
            "{what}: premise (the Stage C review): two chunks spent this epoch"
        );
        self.rx.b.hot.user_frames = 5;
        self.rx.b.hot.refill_user_frames = 7;
        let o = ok(
            call0(&self.rx.b, self.p, qlen, ev_ack(self.e, ObjectKind::Ct2)),
            &what,
        );
        assert_eq!(
            confirm_epoch(&o, &what),
            self.e,
            "{what}: Confirm {{ epoch: e }}"
        );
        assert_kinds_set(
            &o,
            &[Kind::Confirm(self.e), Kind::EpochAdvanced(true)],
            &what,
        );
        assert_eq!(
            o.state,
            Some(BraidState::KeysUnsampled),
            "{what}: next state"
        );
        assert_eq!(o.epoch, Some(self.e + 1), "{what}: e := e + 1");
        assert_clear(&o, &[SlotName::Ct2], &what);
        // Ruling 10: the epoch advance resets the per-epoch counters to 0
        // (allowance_used was 2 going in, so this bites); emit_index is not
        // reset by the epoch. A no-reset or reset-to-anything-but-0 Stage D
        // implementation fails these three.
        assert_eq!(
            o.hot.user_frames, 0,
            "{what}: user_frames resets to 0 at the epoch advance (ruling 10)"
        );
        assert_eq!(
            o.hot.allowance_used, 0,
            "{what}: allowance_used resets to 0 at the epoch advance (ruling 10)"
        );
        assert_eq!(
            o.hot.refill_user_frames, 0,
            "{what}: refill_user_frames resets to 0 at the epoch advance (ruling 10)"
        );
        assert_eq!(
            o.hot.emit_index, in_hot.emit_index,
            "{what}: emit_index is not reset by the epoch (ruling 10)"
        );
        apply(o, &mut self.rx.b);
        self.rx
            .confirm(self.e, "transition 13 confirms the receiver's key");
    }
}

/// Drives one full epoch: transitions 1, 6, 7, (2,3), 10, 12, (4,5), 13 in
/// wire order. Returns (the sender's output key, the receiver's output key).
#[allow(clippy::too_many_arguments)]
pub fn run_epoch<E: Entropy>(
    e: u64,
    tx: &mut Peer,
    rx: &mut Peer,
    p: &BraidParams,
    pair: &Encap,
    chain: &AuthChain,
    tx_rng: &mut CheckedEntropy<E>,
    rx_rng: &mut CheckedEntropy<E>,
) -> ([u8; 32], [u8; 32]) {
    let after = chain.updated_for(e, &pair.ss);
    let mut epoch = Epoch {
        e,
        tx,
        rx,
        p,
        pair,
        before: chain.before(),
        after: &after,
        tx_rng,
        rx_rng,
    };
    let hdr = epoch.transition_1();
    epoch.deliver_hdr(&hdr);
    let ct1 = epoch.transition_7();
    epoch.deliver_ct1(&ct1);
    let vector = ek_object_of(&epoch.tx.b, "the sender's ek vector");
    let ct2 = epoch.deliver_ek_and_ack_ct1(&vector);
    let sender_key = epoch.deliver_ct2(&ct2);
    epoch.ack_ct2();
    let receiver_key = epoch
        .rx
        .keys()
        .into_iter()
        .find(|(qe, _, _)| *qe == e)
        .map(|(_, k, _)| k)
        .expect("the receiver's queue holds the epoch key");
    (sender_key, receiver_key)
}
