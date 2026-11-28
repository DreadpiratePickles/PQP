//! Fixtures of the S1-U1a units (plan
//! `docs/superpowers/plans/2026-11-28-stage1-internet-slice.md`, unit S1-U1a;
//! draft `docs/spec-drafts/v0.4/internet-slice.md` §1.3).
//!
//! - `Gate`: the in-memory medium behind a wrapper that can refuse the key
//!   writes of one record id with `NoErasedLocation` (nothing written, the
//!   store not stopped: a refused commit, 1.4a), after letting a given number
//!   of them through. Power loss is the in-memory medium's own `fail_at`.
//! - `Twin`: two identical nodes, booted and installed from the same inputs.
//!   Node `a` takes every frame through the new call (`api::receive`), node
//!   `b` through today's `Node::on_carrier`. After each frame the outputs,
//!   the stored bytes, the session rows and the diagnostics of the two must
//!   be equal, so the new call changes no output, status, row or record.
//! - Frame builders: the test plays the peer and seals frames itself under
//!   the entries of the F0 pairing (`f0/support.rs` seed, `m3/support.rs`
//!   entries and RESYNC sealing), so it can send what a real node never sends.
//!
//! Sizes, codes and labels are read from the frozen specification
//! (`cairn_conformance::spec`), the capabilities draft (`capabilities.md`,
//! read with the same reader) and the slice draft (§1.3 table), never from
//! the code under test. Seeds and bodies are arbitrary test bytes, not vectors.
#![allow(dead_code)]

use cairn_conformance::spec::{self, Spec};
use cairn_core::node::{InstallStatus, Node, NodeConfig, Output, Status};
use cairn_core::{CapsFailure, Fingerprint, Profile, Role, MESHTASTIC};
use cairn_store::mem::MemMedium;
use cairn_store::{Medium, MediumError, RecordSlot, SlotAddr, KEY_SLOT_LEN};

use crate::api::{self, Disposition};
use crate::{f0s, m3s, m4as};

/// The capabilities draft (§7.8): statement fields, application types and
/// constants. Protected and hashed by the C8 oracle; read only.
const CAPS_DRAFT: &str = include_str!("../../../docs/spec-drafts/v0.4/capabilities.md");
/// The frozen specification, for the one M-06 sentence the CHUNK unit reads.
const SPEC: &str = include_str!("../../../docs/spec/cairn-wire-v0.3.md");
/// The slice draft: the §1.3 table names the four dispositions.
const SLICE_DRAFT: &str = include_str!("../../../docs/spec-drafts/v0.4/internet-slice.md");

pub type N = Node<Gate, m3s::Seq>;

/// The profile of every unit (§12 Meshtastic row, as the code names it).
pub const PROFILE: Profile = MESHTASTIC;

// ------------------------------------------------------------ the numbers

fn hex(cell: &str) -> u8 {
    let digits = cell
        .strip_prefix("0x")
        .unwrap_or_else(|| panic!("{cell:?} does not start with 0x"));
    u8::from_str_radix(digits.get(..2).expect("two hex digits"), 16).expect("hex")
}

fn caps_draft() -> Spec<'static> {
    Spec::parse(CAPS_DRAFT)
}

fn caps_constant(name: &str) -> u8 {
    let rows = caps_draft().table_after("§7.8.3");
    let hits: Vec<_> = rows.iter().filter(|row| row.cells[0] == name).collect();
    assert_eq!(hits.len(), 1, "draft §7.8.3 has one row {name:?}");
    hex(&hits[0].cells[1])
}

/// The four names of the slice draft's §1.3 table, in order, backticks off.
pub fn draft_dispositions() -> Vec<String> {
    Spec::parse(SLICE_DRAFT)
        .table_after("1.3")
        .iter()
        .map(|row| row.cells[0].trim_matches('`').to_string())
        .collect()
}

/// Every number a unit uses.
pub struct K {
    /// §7.1 "Frame: message", Total.
    pub overhead: usize,
    /// §7.1 "Frame: DATA_RK plaintext", Total.
    pub rk_fixed: usize,
    /// §7.1 "Frame: RESYNC plaintext", Total.
    pub resync_plain: usize,
    /// §7.1 "Frame: CHUNK plaintext"'s smallest valid length (M-06 row: "CHUNK shorter than 38").
    pub chunk_min: usize,
    /// §7.1 "Frame types": every code, and those the units send.
    pub codes: Vec<u8>,
    pub data: u8,
    pub data_rk: u8,
    pub resync: u8,
    pub chunk: u8,
    pub ack: u8,
    /// The smallest byte that is no frame type (M-02).
    pub unknown_frame: u8,
    /// Draft "Frame: capability statement" fields in order, and its Total.
    pub fields: Vec<(String, usize)>,
    pub stmt_len: usize,
    /// Draft "Application types": the user message, the statement, and the
    /// smallest value the table does not list (K-07).
    pub user_type: u8,
    pub caps_type: u8,
    pub unknown_app: u8,
    /// Draft §7.8.3.
    pub version: u8,
    pub frag: u8,
    /// §8 "Frame: state record": record_id 0 is the global record, 2s+1 the
    /// hot record of session s (the units' one session is s = 0).
    pub global_id: u16,
    pub hot_id: u16,
    /// §8 "Frame: wrap key slot": where `record_id` lies.
    pub key_id_at: usize,
}

fn number_before(cell: &str, word: &str) -> u16 {
    let at = cell
        .find(word)
        .unwrap_or_else(|| panic!("{cell:?} has no {word:?}"));
    let head = cell[..at].trim_end();
    let digits: String = head
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().expect("digits")
}

impl K {
    pub fn read() -> K {
        let types = spec::table_after("Frame types");
        let codes: Vec<u8> = types.iter().map(|row| hex(&row.cells[0])).collect();
        let code = |name: &str| {
            let hits: Vec<_> = types.iter().filter(|row| row.cells[1] == name).collect();
            assert_eq!(hits.len(), 1, "§7.1 \"Frame types\" has one row {name:?}");
            hex(&hits[0].cells[0])
        };
        let unknown_frame = (0u8..=255)
            .find(|c| !codes.contains(c))
            .expect("a free code");

        // §13 M-06: "CHUNK shorter than 38", the one line of the table that names it.
        let m06: Vec<&str> = SPEC.lines().filter(|l| l.starts_with("| M-06 |")).collect();
        assert_eq!(m06.len(), 1, "§13 has one M-06 row");
        let anchor = "CHUNK shorter than ";
        let rest =
            &m06[0][m06[0].find(anchor).expect("M-06 names the CHUNK length") + anchor.len()..];
        let chunk_min: usize = rest
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .expect("digits");

        let d = caps_draft();
        let fields = d.frame_fields("capability statement");
        let stmt_len = d.frame_total("capability statement");
        assert_eq!(
            fields.iter().map(|(_, n)| n).sum::<usize>(),
            stmt_len,
            "the draft's statement fields add up to its Total"
        );
        assert_eq!(
            d.frame_total("application message"),
            1,
            "the application type is one byte"
        );
        let apps = d.table_after("Application types");
        let app = |name: &str| {
            let hits: Vec<_> = apps.iter().filter(|row| row.cells[1] == name).collect();
            assert_eq!(
                hits.len(),
                1,
                "draft \"Application types\" has one row {name:?}"
            );
            hex(&hits[0].cells[0])
        };
        let listed: Vec<u8> = apps.iter().map(|row| hex(&row.cells[0])).collect();
        let unknown_app = (0u8..=255)
            .find(|c| !listed.contains(c))
            .expect("a free type");

        let record = spec::table_after("Frame: state record");
        let ids: Vec<_> = record
            .iter()
            .filter(|row| row.cells[0] == "record_id")
            .collect();
        assert_eq!(ids.len(), 1, "§8 state record has one record_id row");
        let cell = &ids[0].cells[2];
        assert!(
            cell.contains("2s+1 hot record of session s"),
            "§8: the hot record of session s is 2s+1: {cell:?}"
        );
        let global_id = number_before(cell, " global");
        let mut key_id_at = None;
        let mut at = 0;
        for (name, bytes) in spec::frame_fields("wrap key slot") {
            if name == "record_id" {
                assert_eq!(bytes, 2, "a u16 record_id");
                key_id_at = Some(at);
            }
            at += bytes;
        }
        assert_eq!(
            at, KEY_SLOT_LEN,
            "§8 wrap key slot Total is the slot length"
        );

        K {
            overhead: spec::frame_total("message"),
            rk_fixed: spec::frame_total("DATA_RK plaintext"),
            resync_plain: spec::frame_total("RESYNC plaintext"),
            chunk_min,
            data: code("DATA"),
            data_rk: code("DATA_RK"),
            resync: code("RESYNC"),
            chunk: code("CHUNK"),
            ack: code("ACK"),
            codes,
            unknown_frame,
            fields,
            stmt_len,
            user_type: app("user message"),
            caps_type: app("capability statement"),
            unknown_app,
            version: caps_constant("Statement version"),
            frag: caps_constant("Fragmentation, reassembles §11 objects"),
            global_id,
            hot_id: 2 * 0 + 1,
            key_id_at: key_id_at.expect("§8 wrap key slot has record_id"),
        }
    }

    /// The largest `body` field this side accepts (draft §7.8.2 "What a side
    /// states": max_frame - 21 - 33).
    pub fn own_max_body(&self) -> usize {
        PROFILE.max_frame - self.overhead - self.rk_fixed
    }

    /// The largest value a statement field of `bytes` bytes holds.
    pub fn field_max(&self, name: &str) -> u64 {
        let bytes = self
            .fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|(_, n)| *n)
            .unwrap_or_else(|| panic!("statement field {name}"));
        (1u64 << (8 * bytes)) - 1
    }

    /// A user message: the type byte, then `content`.
    pub fn user(&self, content: &[u8]) -> Vec<u8> {
        let mut out = vec![self.user_type];
        out.extend_from_slice(content);
        out
    }

    /// A statement body: the type byte, then every field of the draft in
    /// order, big-endian (§1). The capability fields are what a side on
    /// `PROFILE` states (draft §7.8.2); `version` and `flags` are given.
    pub fn statement_with(&self, version: u8, generation: u64, ack: u64) -> Vec<u8> {
        let mut out = vec![self.caps_type];
        for (name, bytes) in &self.fields {
            let value: u64 = match name.as_str() {
                "version" => u64::from(version),
                "flags" => 0,
                "generation" => generation,
                "ack_generation" => ack,
                "max_frame" => PROFILE.max_frame as u64,
                "max_body" => self.own_max_body() as u64,
                "chunk_payload" => PROFILE.chunk_payload as u64,
                "fragmentation" => u64::from(self.frag),
                "features" => 0,
                other => {
                    panic!("the draft's statement has a field {other:?} this oracle does not know")
                }
            };
            assert!(
                *bytes >= 8 || value < 1u64 << (8 * bytes),
                "{name} = {value} does not fit {bytes} bytes"
            );
            out.extend_from_slice(&value.to_be_bytes()[8 - bytes..]);
        }
        out
    }

    pub fn statement(&self, generation: u64, ack: u64) -> Vec<u8> {
        self.statement_with(self.version, generation, ack)
    }
}

// ------------------------------------------------------------ the medium

/// A refusal of key writes for one record id: the first `pass` of them go
/// through, every later one is refused with nothing written.
#[derive(Clone, Copy, Debug)]
struct Refusal {
    record_id: u16,
    pass: u32,
}

/// The in-memory medium with a refusal switch (module comment).
pub struct Gate {
    pub inner: MemMedium,
    key_id_at: usize,
    refusal: Option<Refusal>,
    /// Key writes refused so far.
    pub refused: u32,
}

impl Gate {
    pub fn new(k: &K) -> Gate {
        Gate {
            inner: MemMedium::new(4, 16),
            key_id_at: k.key_id_at,
            refusal: None,
            refused: 0,
        }
    }

    /// Refuse every key write for `record_id` after the next `pass` of them.
    pub fn refuse_key_writes(&mut self, record_id: u16, pass: u32) {
        self.refusal = Some(Refusal { record_id, pass });
    }

    pub fn lift(&mut self) {
        self.refusal = None;
    }

    /// Power returns: the in-memory medium's reboot; the refusal is lifted.
    pub fn reboot(self) -> Gate {
        Gate {
            inner: self.inner.reboot(),
            key_id_at: self.key_id_at,
            refusal: None,
            refused: self.refused,
        }
    }

    fn refuses(&mut self, bytes: &[u8; KEY_SLOT_LEN]) -> bool {
        let at = self.key_id_at;
        let id = u16::from_be_bytes([bytes[at], bytes[at + 1]]);
        let Some(refusal) = self.refusal.as_mut() else {
            return false;
        };
        if refusal.record_id != id {
            return false;
        }
        if refusal.pass > 0 {
            refusal.pass -= 1;
            return false;
        }
        self.refused += 1;
        true
    }
}

impl Medium for Gate {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }

    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refuses(bytes) {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner.write_key_slot(bytes, not_in_sector_of)
    }

    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refuses(bytes) {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner
            .write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
    }

    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.inner.destroy_key_slot(at)
    }

    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.inner.record_ids()
    }

    fn read_record(
        &self,
        record_id: u16,
        slot: RecordSlot,
    ) -> Result<Option<Vec<u8>>, MediumError> {
        self.inner.read_record(record_id, slot)
    }

    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        self.inner.write_record(record_id, slot, bytes)
    }

    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(record_id, slot)
    }
}

// ------------------------------------------------------------ outputs

pub fn deliveries(out: &[Output]) -> Vec<Vec<u8>> {
    out.iter()
        .filter_map(|o| match o {
            Output::Deliver { body, .. } => Some(body.clone()),
            _ => None,
        })
        .collect()
}

pub fn carriers(out: &[Output]) -> usize {
    out.iter()
        .filter(|o| matches!(o, Output::Carrier { .. }))
        .count()
}

pub fn statuses(out: &[Output]) -> Vec<Status> {
    out.iter()
        .filter_map(|o| match o {
            Output::Status { status, .. } => Some(*status),
            _ => None,
        })
        .collect()
}

pub fn has_status(out: &[Output], status: Status) -> bool {
    statuses(out).contains(&status)
}

pub fn capability(row: CapsFailure) -> Status {
    Status::Capability(row)
}

// ------------------------------------------------------------ two nodes

fn config() -> NodeConfig {
    let mut config = NodeConfig::new(PROFILE);
    config.boot_resync_gap_ms = 1_000;
    config
}

fn boot(medium: Gate, start: u128) -> (N, Vec<Output>) {
    match N::boot(medium, m3s::Seq { next: start }, config()) {
        Ok(booted) => booted,
        Err(error) => panic!("boot: {error:?}"),
    }
}

/// What one frame did on the twin.
#[derive(Debug)]
pub struct Offer {
    pub out: Vec<Output>,
    /// `None` only in the oracle session's harness check (`api.rs`).
    pub disposition: Option<Disposition>,
    /// The stored bytes changed.
    pub changed: bool,
    /// The medium counted a mutation (a failed or torn one included).
    pub mutated: bool,
    pub delivered: usize,
}

impl Offer {
    /// The disposition is `want` (not checked in the harness check).
    pub fn expect(&self, want: Disposition, what: &str) {
        if let Some(got) = self.disposition {
            assert_eq!(
                got,
                want,
                "{what}: disposition {} expected {}; outputs {:?}",
                api::name(got),
                api::name(want),
                self.out
            );
        }
        if want != Disposition::Accepted {
            assert!(
                !self.changed,
                "{what}: a frame that is not Accepted leaves every stored byte as it was"
            );
        }
    }

    pub fn is(&self, want: Disposition) -> Option<bool> {
        self.disposition.map(|got| got == want)
    }
}

/// Two identical nodes (module comment).
pub struct Twin {
    pub k: K,
    pub role: Role,
    a: Option<N>,
    b: Option<N>,
    boots: u128,
    /// Every disposition returned, one per offered frame.
    pub log: Vec<Option<Disposition>>,
}

impl Twin {
    /// `role`'s node, its session of the F0 pairing installed with `status`.
    pub fn new(role: Role, status: InstallStatus) -> Twin {
        let k = K::read();
        let mut nodes = Vec::new();
        let mut installs = Vec::new();
        for _ in 0..2 {
            let (mut node, _) = boot(Gate::new(&k), 7);
            let out = match node.install_session(f0s::full_seed(role), status) {
                Ok(out) => out,
                Err(error) => panic!("install {role:?} {status:?}: {error:?}"),
            };
            installs.push(out);
            nodes.push(node);
        }
        assert_eq!(installs[0], installs[1], "the twins install alike");
        let b = nodes.pop();
        let a = nodes.pop();
        let mut twin = Twin {
            k,
            role,
            a,
            b,
            boots: 1,
            log: Vec::new(),
        };
        twin.same("install");
        twin
    }

    /// I, Paired (§6.4).
    pub fn i() -> Twin {
        Twin::new(Role::I, InstallStatus::Paired)
    }

    /// R, Pending (§6.4).
    pub fn r() -> Twin {
        Twin::new(Role::R, InstallStatus::Pending)
    }

    pub fn a(&mut self) -> &mut N {
        self.a.as_mut().expect("node a")
    }

    fn b(&mut self) -> &mut N {
        self.b.as_mut().expect("node b")
    }

    pub fn peer(&self) -> Fingerprint {
        match self.role {
            Role::I => f0s::fp(2),
            Role::R => f0s::fp(1),
        }
    }

    /// The direction the peer sends in, whose entries the test seals under.
    pub fn peer_dir(&self) -> &'static str {
        match self.role {
            Role::I => "r2i",
            Role::R => "i2r",
        }
    }

    pub fn dump(&self) -> Vec<u8> {
        self.a.as_ref().expect("node a").medium().inner.dump()
    }

    pub fn mutations(&self) -> u64 {
        self.a.as_ref().expect("node a").medium().inner.mutations()
    }

    /// The same change to both media.
    pub fn arm(&mut self, f: impl Fn(&mut Gate)) {
        f(self.a().medium_mut());
        f(self.b().medium_mut());
    }

    /// Both nodes agree on everything the test can read.
    fn same(&mut self, what: &str) {
        let peer = self.peer();
        let (a, b) = (
            self.a.as_ref().expect("node a"),
            self.b.as_ref().expect("node b"),
        );
        assert!(
            a.medium().inner.dump() == b.medium().inner.dump(),
            "{what}: the stored bytes of the two nodes differ"
        );
        assert_eq!(
            a.medium().inner.mutations(),
            b.medium().inner.mutations(),
            "{what}: the two nodes made different numbers of mutations"
        );
        assert_eq!(a.sessions(), b.sessions(), "{what}: session rows differ");
        assert_eq!(
            a.diagnostics(&peer),
            b.diagnostics(&peer),
            "{what}: diagnostics differ"
        );
    }

    /// One frame: the new call on `a`, `on_carrier` on `b`.
    pub fn offer(&mut self, frame: &[u8], what: &str) -> Offer {
        let before = self.dump();
        let count = self.mutations();
        let (out, disposition) = api::receive(self.a(), frame);
        let old = self.b().on_carrier(frame);
        assert_eq!(
            out, old,
            "{what}: the new call's outputs equal on_carrier's, byte for byte"
        );
        self.same(what);
        self.log.push(disposition);
        let delivered = deliveries(&out).len();
        Offer {
            changed: self.dump() != before,
            mutated: self.mutations() != count,
            out,
            disposition,
            delivered,
        }
    }

    /// `offer`, then check the disposition.
    pub fn expect(&mut self, frame: &[u8], want: Disposition, what: &str) -> Offer {
        let offer = self.offer(frame, what);
        offer.expect(want, what);
        offer
    }

    /// A frame whose entry this node consumed: offered again it writes
    /// nothing, delivers nothing and is not Accepted (a RESYNC that reopens
    /// its kept entry is `Accepted` and writes nothing: see `consumed_resync`).
    pub fn consumed(&mut self, frame: &[u8], what: &str) {
        let again = self.offer(frame, &format!("{what}, offered again"));
        assert!(
            !again.changed && !again.mutated && again.delivered == 0,
            "{what}: offered again, the frame finds its entry consumed: {:?}",
            again.out
        );
        assert_ne!(
            again.is(Disposition::Accepted),
            Some(true),
            "{what}: offered again, a consumed frame is not Accepted"
        );
    }

    /// Both nodes send `body` to the peer; their outputs agree.
    pub fn send(&mut self, body: &[u8], what: &str) -> Vec<Output> {
        let peer = self.peer();
        let out = self.a().send(&peer, body);
        let old = self.b().send(&peer, body);
        assert_eq!(out, old, "{what}: send outputs agree");
        self.same(what);
        match out {
            Ok(out) => out,
            Err(error) => panic!("{what}: {error:?}"),
        }
    }

    /// Both nodes tick at `t`; their outputs agree.
    pub fn tick(&mut self, t: u64, what: &str) -> Vec<Output> {
        let out = self.a().tick(t);
        let old = self.b().tick(t);
        assert_eq!(out, old, "{what}: tick outputs agree");
        self.same(what);
        out
    }

    /// Power loss of both nodes and a boot of each from its medium.
    pub fn reboot(&mut self, what: &str) -> Vec<Output> {
        self.boots += 1;
        let start = self.boots * 1_000;
        let a = self.a.take().expect("node a").into_medium().reboot();
        let b = self.b.take().expect("node b").into_medium().reboot();
        let (a, out_a) = boot(a, start);
        let (b, out_b) = boot(b, start);
        assert_eq!(out_a, out_b, "{what}: boot outputs agree");
        self.a = Some(a);
        self.b = Some(b);
        self.same(what);
        out_a
    }

    // -------------------------------------------------------- frames

    /// A DATA frame under an entry of block 1000 of the peer's chain, far
    /// beyond any look-ahead (§7.5): its tag is held by no entry (M-03).
    pub fn unheld(&self) -> Vec<u8> {
        self.data(1_000, 0, b"far ahead")
    }

    /// A DATA frame from the peer under its epoch-0 entry `(j, i)`.
    pub fn data(&self, j: u32, i: u8, body: &[u8]) -> Vec<u8> {
        m3s::data(self.peer_dir(), j, i, body)
    }

    /// A frame of type `ty` with raw `plaintext` under the peer's entry `(j, i)`.
    pub fn raw(&self, j: u32, i: u8, ty: u8, plaintext: &[u8]) -> Vec<u8> {
        m3s::raw_frame(&m3s::msg_entry(self.peer_dir(), j, i), ty, plaintext)
    }

    /// A DATA_RK from the peer under `(0, i)`: `x`, `absorb`, then `body`, in
    /// the §7.1 field order.
    pub fn data_rk(&self, i: u8, x: [u8; 32], absorb: u8, body: &[u8]) -> Vec<u8> {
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
        self.raw(0, i, self.k.data_rk, &plain)
    }

    /// A RESYNC from the peer, sealed under the resync entry of `block`
    /// (§7.6 line 595), epoch 0, reporting `ack_block` of epoch 0.
    pub fn resync(&self, block: u32, ack_block: u32, capped: bool) -> Vec<u8> {
        m3s::resync(self.peer_dir(), m3s::fields(block, ack_block, capped))
    }

    /// The peer's statement of `generation`, acknowledging `ack`, in DATA
    /// under `(0, i)`.
    pub fn statement(&self, i: u8, generation: u64, ack: u64) -> Vec<u8> {
        self.data(0, i, &self.k.statement(generation, ack))
    }

    /// A user message in DATA under `(0, i)`.
    pub fn user(&self, i: u8, content: &[u8]) -> Vec<u8> {
        self.data(0, i, &self.k.user(content))
    }
}

/// A public key the test draws (not a vector).
pub fn some_x(seed: u128) -> [u8; 32] {
    m4as::keypair(seed).1
}

/// An I twin that accepted the peer's statement under `(0, 0)`: its
/// exchange gate is open (draft §7.8.5), so user messages are delivered.
pub fn open_i() -> Twin {
    let mut t = Twin::i();
    let frame = t.statement(0, 1, 0);
    t.expect(&frame, Disposition::Accepted, "the peer's first statement");
    t
}
