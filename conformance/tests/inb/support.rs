//! Fixtures of the inbox core units (I-U1; ruling R7-C11, draft
//! `docs/spec-drafts/v0.4/inbox.md` §8.6, design note section 11.1).
//!
//! - `Draft`: every number of the draft the units use, read from its tables
//!   with the conformance reader (wrapper fields, tag, `len` range, the id's
//!   fields and its direction bytes, the per-profile budget table).
//! - `Flash`: the in-memory medium behind switches: refuse the key writes of
//!   one record id with `NoErasedLocation` after letting some through (a
//!   refused commit: nothing written, the store not stopped, as `s1a/support.rs`
//!   `Gate`); answer one mutation with `Io` while powered, before or after
//!   doing it (S1A-1); count every call (H-04: no store access). Power loss
//!   is the in-memory medium's own `fail_at`.
//! - `stored_hot`: the core hot bytes of a session as the next boot would
//!   load them, read from the medium the way a holder of the device can: the
//!   key slots are decoded with the store's `keyring::decode_slot`, the record
//!   opened with `record::open_record`, the hot envelope split by the layout
//!   the store README states. Read only.
//! - `Dev`: one node of the F0 pairing (one to three sessions with the same
//!   chain keys, so one sealed frame is acceptable to each session in turn;
//!   each session has its own `th` and peer), an audit log, a toy platform
//!   that stores released bodies by id, and the frame builders (the test plays
//!   the peer, as in `s1a/support.rs`).
//!
//! Sizes, codes and labels are read from the frozen specification, the
//! capabilities draft (through `s1a/support.rs` `K`), the inbox draft and the
//! code's constants (`codec::hot_bound`, `codec::HOT_VERSION`, the profiles),
//! never typed here. Seeds and bodies are arbitrary test bytes, not vectors.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use cairn_conformance::spec::{Row, Spec};
use cairn_core::error::CoreError;
use cairn_core::node::{Disposition, InstallStatus, Node, NodeConfig, Output, Status};
use cairn_core::{AuditEvent, Dir, Fingerprint, FullSeed, Profile, Role};
use cairn_store::keyring::decode_slot;
use cairn_store::mem::{MemMedium, MemOp};
use cairn_store::record::open_record;
use cairn_store::{Medium, MediumError, RecordSlot, SlotAddr, Store, KEY_SLOT_LEN};

use crate::inbox::{self, Rel};
use crate::{f0s, m3s, s1as};

/// The inbox draft (§8.6). Read only; hashed by this oracle.
const DRAFT: &str = include_str!("../../../docs/spec-drafts/v0.4/inbox.md");
/// The store README: the hot envelope's layout (draft §8.6.4 cites it).
const STORE_README: &str = include_str!("../../../crates/cairn-store/README.md");

pub type N = Node<Flash, m3s::Seq>;
pub use s1as::K;

/// Every unit's profile unless it says otherwise.
pub const PROFILE: Profile = cairn_core::MESHTASTIC;

/// An assertion that needs the inbox build: it fails the unit (`[inbox]`
/// prefix). In the harness check's stand-in (`inbox::BUILT == false`) it is
/// recorded instead and the unit goes on, so that every fixture step runs
/// against today's node; a failure there without the prefix is a fixture
/// fault.
#[macro_export]
macro_rules! need {
    ($cond:expr, $($arg:tt)+) => {
        if !$cond {
            $crate::support::needed(format!($($arg)+))
        }
    };
}

thread_local! {
    static NEEDED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub fn needed(message: String) {
    if inbox::BUILT {
        panic!("[inbox] {message}");
    }
    NEEDED.with(|n| n.borrow_mut().push(message));
}

/// Print what the stand-in run could not show (nothing once built).
pub fn report(unit: &str) {
    NEEDED.with(|n| {
        let mut n = n.borrow_mut();
        if !n.is_empty() {
            let lost = n.iter().filter(|m| m.contains("(lost)")).count();
            println!(
                "NEEDS {unit}: {} unmet ({lost} lost); first: {}",
                n.len(),
                n[0]
            );
        }
        n.clear();
    });
}

/// A premise on today's behaviour, which the build must keep.
#[macro_export]
macro_rules! premise {
    ($cond:expr, $($arg:tt)+) => {
        assert!($cond, "premise: {}", format!($($arg)+))
    };
}

// ------------------------------------------------------------ the draft

fn digits(text: &str) -> Option<usize> {
    let cleaned: String = text.chars().filter(|c| *c != ',').collect();
    cleaned.trim().parse().ok()
}

/// The leading number of a cell such as `233 (line 992)` or `10,506`.
fn leading_number(cell: &str) -> usize {
    let head: String = cell
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == ',')
        .collect();
    digits(&head).unwrap_or_else(|| panic!("draft cell {cell:?} starts with no number"))
}

fn hex_in(cell: &str) -> u8 {
    let at = cell
        .find("0x")
        .unwrap_or_else(|| panic!("{cell:?} names no 0x code"));
    u8::from_str_radix(&cell[at + 2..at + 4], 16).expect("two hex digits")
}

/// The draft's numbers.
#[derive(Clone, Debug)]
pub struct Draft {
    /// Wrapper `tag` (0x83 in the draft).
    pub tag: u8,
    /// Bytes of the wrapper before `content`: tag, epoch, counter, len.
    pub fixed: usize,
    /// Byte width of each fixed field, by name.
    pub fixed_fields: Vec<(String, usize)>,
    /// `len` range.
    pub len_min: usize,
    pub len_max: usize,
    /// The id's fields in order and its Total.
    pub id_fields: Vec<(String, usize)>,
    pub id_len: usize,
    /// The direction byte for frames received on the I-to-R and R-to-I chains.
    pub dir_i2r: u8,
    pub dir_r2i: u8,
    /// §8.6.4 table rows: profile name, max_frame, largest content, fullest hot
    /// bytes, record slot.
    pub budget: Vec<BudgetRow>,
}

#[derive(Clone, Debug)]
pub struct BudgetRow {
    pub profile: String,
    pub max_frame: usize,
    pub largest: usize,
    pub held: String,
    pub fullest: usize,
    pub slot: usize,
}

fn rows_numeric(rows: &[Row]) -> Vec<(String, Option<usize>, String)> {
    rows.iter()
        .map(|row| {
            (
                row.cells[0].clone(),
                digits(&row.cells[1]),
                row.cells.get(2).cloned().unwrap_or_default(),
            )
        })
        .collect()
}

impl Draft {
    pub fn read() -> Draft {
        let d = Spec::parse(DRAFT);
        let wrapper = rows_numeric(&d.table_after("Record wrapper: held body"));
        let field = |name: &str| {
            wrapper
                .iter()
                .find(|(n, _, _)| n == name)
                .unwrap_or_else(|| panic!("draft wrapper has a field {name:?}"))
                .clone()
        };
        let (_, tag_len, tag_desc) = field("tag");
        assert_eq!(tag_len, Some(1), "draft: the tag is one byte");
        let tag = hex_in(&tag_desc);
        let mut fixed_fields = Vec::new();
        for name in ["tag", "epoch", "counter", "len"] {
            let (_, bytes, desc) = field(name);
            let bytes = bytes.unwrap_or_else(|| panic!("draft wrapper field {name} has a size"));
            if name != "tag" {
                assert!(
                    desc.contains("big-endian"),
                    "draft wrapper field {name} is big-endian"
                );
            }
            fixed_fields.push((name.to_string(), bytes));
        }
        let names: Vec<&str> = wrapper.iter().map(|(n, _, _)| n.as_str()).collect();
        assert_eq!(
            names,
            ["tag", "epoch", "counter", "len", "content", "inner", "Total"],
            "draft wrapper field order"
        );
        let fixed: usize = fixed_fields.iter().map(|(_, n)| n).sum();
        let (_, _, _) = field("Total");
        let wrapper_rows = d.table_after("Record wrapper: held body");
        let total_cell = &wrapper_rows.last().expect("wrapper Total row").cells[1];
        assert!(
            total_cell.starts_with(&format!("{fixed} + len")),
            "draft wrapper Total {total_cell:?} is {fixed} + len + inner"
        );
        let (_, _, len_desc) = field("len");
        let anchor = "length of content, ";
        let range = &len_desc[len_desc.find(anchor).expect("len range") + anchor.len()..];
        let mut parts = range.split(" to ");
        let len_min = leading_number(parts.next().expect("len min"));
        let len_max = leading_number(parts.next().expect("len max"));

        let id_rows = rows_numeric(&d.table_after("§8.6.2"));
        let id_fields: Vec<(String, usize)> = id_rows
            .iter()
            .filter(|(n, _, _)| n != "Total")
            .map(|(n, b, _)| (n.clone(), b.expect("id field size")))
            .collect();
        let id_len = id_rows
            .iter()
            .find(|(n, _, _)| n == "Total")
            .and_then(|(_, b, _)| *b)
            .expect("id Total");
        assert_eq!(
            id_fields.iter().map(|(_, n)| n).sum::<usize>(),
            id_len,
            "draft §8.6.2 fields add up to its Total"
        );
        let names: Vec<&str> = id_fields.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["th", "dir", "epoch", "counter"], "draft id order");
        let dir_desc = &id_rows.iter().find(|(n, _, _)| n == "dir").unwrap().2;
        let code_before = |words: &str| {
            let at = dir_desc
                .find(words)
                .unwrap_or_else(|| panic!("draft dir names {words:?}"));
            hex_in(&dir_desc[at.saturating_sub(5)..at])
        };
        let dir_i2r = code_before("I to R");
        let dir_r2i = code_before("R to I");
        for (name, _) in &id_fields[2..] {
            let desc = &id_rows.iter().find(|(n, _, _)| n == name).unwrap().2;
            assert!(
                desc.contains("big-endian") || desc.contains("as in the wrapper"),
                "draft id field {name} byte order"
            );
        }

        let budget = d
            .table_after("§8.6.4")
            .iter()
            .map(|row| BudgetRow {
                profile: row.cells[0].clone(),
                max_frame: leading_number(&row.cells[1]),
                largest: leading_number(&row.cells[2]),
                held: row.cells[3].clone(),
                fullest: leading_number(&row.cells[4]),
                slot: leading_number(&row.cells[5]),
            })
            .collect();
        Draft {
            tag,
            fixed,
            fixed_fields,
            len_min,
            len_max,
            id_fields,
            id_len,
            dir_i2r,
            dir_r2i,
            budget,
        }
    }

    fn width(&self, name: &str) -> usize {
        self.fixed_fields
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, w)| *w)
            .expect("wrapper field")
    }

    /// The direction byte of a frame received on `dir`.
    pub fn dir_byte(&self, dir: Dir) -> u8 {
        match dir {
            Dir::I2R => self.dir_i2r,
            Dir::R2I => self.dir_r2i,
        }
    }

    /// The id of draft §8.6.2, field by field in the draft's order.
    pub fn id(&self, th: &[u8; 32], dir: Dir, epoch: u32, counter: u32) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, bytes) in &self.id_fields {
            match name.as_str() {
                "th" => {
                    assert_eq!(*bytes, th.len());
                    out.extend_from_slice(th);
                }
                "dir" => {
                    assert_eq!(*bytes, 1);
                    out.push(self.dir_byte(dir));
                }
                "epoch" => out.extend_from_slice(&be(u64::from(epoch), *bytes)),
                "counter" => out.extend_from_slice(&be(u64::from(counter), *bytes)),
                other => panic!("draft id field {other}"),
            }
        }
        out
    }

    /// A wrapper around `inner` holding `content` for `(epoch, counter)`.
    pub fn wrap(
        &self,
        epoch: u32,
        counter: u32,
        len: usize,
        content: &[u8],
        inner: &[u8],
    ) -> Vec<u8> {
        let mut out = vec![self.tag];
        out.extend_from_slice(&be(u64::from(epoch), self.width("epoch")));
        out.extend_from_slice(&be(u64::from(counter), self.width("counter")));
        out.extend_from_slice(&be(len as u64, self.width("len")));
        out.extend_from_slice(content);
        out.extend_from_slice(inner);
        out
    }

    /// The parts of a record holding a body, or `None` for one that does not
    /// start with the tag. Panics on a malformed wrapper (only well-formed
    /// records are read with it).
    pub fn unwrap(&self, hot: &[u8]) -> Option<Wrapped> {
        if hot.first() != Some(&self.tag) {
            return None;
        }
        let mut at = 1;
        let mut take = |w: usize| {
            let v = hot[at..at + w]
                .iter()
                .fold(0u64, |acc, b| (acc << 8) | u64::from(*b));
            at += w;
            v
        };
        let epoch = take(self.width("epoch")) as u32;
        let counter = take(self.width("counter")) as u32;
        let len = take(self.width("len")) as usize;
        let content = hot[at..at + len].to_vec();
        let inner = hot[at + len..].to_vec();
        Some(Wrapped {
            epoch,
            counter,
            content,
            inner,
        })
    }
}

fn be(value: u64, bytes: usize) -> Vec<u8> {
    value.to_be_bytes()[8 - bytes..].to_vec()
}

/// A record holding a body (draft §8.6.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrapped {
    pub epoch: u32,
    pub counter: u32,
    pub content: Vec<u8>,
    pub inner: Vec<u8>,
}

// ------------------------------------------------------------ the medium

/// One medium mutation, by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    WriteKey,
    DestroyKey,
    WriteRecord(u16),
    DestroyRecord(u16),
    Erase,
}

#[derive(Clone, Copy, Debug)]
struct Refusal {
    record_id: u16,
    pass: u32,
}

#[derive(Clone, Copy, Debug)]
struct IoFault {
    /// The mutation index (the in-memory medium's count) answered with `Io`.
    at: u64,
    /// Do the mutation first, then answer `Io` (a write that completed).
    after: bool,
}

struct FlashState {
    mem: Option<MemMedium>,
    refusal: Option<Refusal>,
    refused: u32,
    io: Option<IoFault>,
    io_hits: u32,
    /// Every call on the medium, reads included.
    touched: u64,
}

/// The in-memory medium with switches (module comment). A handle: clones
/// share one medium, so the test keeps the medium when `Node::boot` fails
/// and drops its own copy (a power loss inside the store's boot).
#[derive(Clone)]
pub struct Flash {
    state: Rc<RefCell<FlashState>>,
    key_id_at: usize,
}

impl Flash {
    pub fn new(k: &K, sectors: u16) -> Flash {
        Flash {
            state: Rc::new(RefCell::new(FlashState {
                mem: Some(MemMedium::new(sectors, 16)),
                refusal: None,
                refused: 0,
                io: None,
                io_hits: 0,
                touched: 0,
            })),
            key_id_at: k.key_id_at,
        }
    }

    fn mem<R>(&self, f: impl FnOnce(&MemMedium) -> R) -> R {
        f(self.state.borrow().mem.as_ref().expect("medium"))
    }

    pub fn dump(&self) -> Vec<u8> {
        self.mem(MemMedium::dump)
    }

    pub fn mutations(&self) -> u64 {
        self.mem(MemMedium::mutations)
    }

    /// Program order since the medium was created (one op per mutation
    /// while power holds), as kinds (`MemOp` holds key bytes and is not
    /// `Clone`).
    pub fn ops(&self) -> Vec<Op> {
        self.mem(|m| {
            m.op_log()
                .iter()
                .map(|op| match op {
                    MemOp::WriteKeySlot { .. } => Op::WriteKey,
                    MemOp::DestroyKeySlot { .. } => Op::DestroyKey,
                    MemOp::WriteRecord { record_id, .. } => Op::WriteRecord(*record_id),
                    MemOp::DestroyRecord { record_id, .. } => Op::DestroyRecord(*record_id),
                    MemOp::EraseSector { .. } => Op::Erase,
                })
                .collect()
        })
    }

    /// The in-memory medium's power loss at mutation `at`, torn or not.
    pub fn fail_at(&self, at: u64, torn: bool) {
        self.state
            .borrow_mut()
            .mem
            .as_mut()
            .expect("medium")
            .fail_at(at, torn);
    }

    /// Refuse every key write for `record_id` after the next `pass` of them.
    pub fn refuse_key_writes(&self, record_id: u16, pass: u32) {
        self.state.borrow_mut().refusal = Some(Refusal { record_id, pass });
    }

    pub fn refused(&self) -> u32 {
        self.state.borrow().refused
    }

    pub fn lift(&self) {
        let mut st = self.state.borrow_mut();
        st.refusal = None;
        st.io = None;
    }

    /// Answer mutation `at` with `Io`, power on; after doing it if `after`.
    pub fn io_at(&self, at: u64, after: bool) {
        self.state.borrow_mut().io = Some(IoFault { at, after });
    }

    pub fn io_hits(&self) -> u32 {
        self.state.borrow().io_hits
    }

    pub fn touched(&self) -> u64 {
        self.state.borrow().touched
    }

    /// Power returns: the switches are lifted, the medium kept.
    pub fn reboot(&self) {
        let mut st = self.state.borrow_mut();
        let mem = st.mem.take().expect("medium");
        st.mem = Some(mem.reboot());
        st.refusal = None;
        st.io = None;
    }

    fn touch(&self) {
        self.state.borrow_mut().touched += 1;
    }

    fn refuses(&self, bytes: &[u8; KEY_SLOT_LEN]) -> bool {
        let at = self.key_id_at;
        let id = u16::from_be_bytes([bytes[at], bytes[at + 1]]);
        let mut st = self.state.borrow_mut();
        let Some(refusal) = st.refusal.as_mut() else {
            return false;
        };
        if refusal.record_id != id {
            return false;
        }
        if refusal.pass > 0 {
            refusal.pass -= 1;
            return false;
        }
        st.refused += 1;
        true
    }

    fn mutate<T>(
        &mut self,
        op: impl FnOnce(&mut MemMedium) -> Result<T, MediumError>,
    ) -> Result<T, MediumError> {
        let mut st = self.state.borrow_mut();
        st.touched += 1;
        let now = st.mem.as_ref().expect("medium").mutations();
        let fault = st.io.filter(|fault| fault.at == now);
        if fault.is_some() {
            st.io = None;
            st.io_hits += 1;
        }
        let mem = st.mem.as_mut().expect("medium");
        match fault {
            None => op(mem),
            Some(IoFault { after: false, .. }) => Err(MediumError::Io),
            Some(IoFault { after: true, .. }) => {
                op(mem)?;
                Err(MediumError::Io)
            }
        }
    }
}

impl Medium for Flash {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.touch();
        self.mem(MemMedium::key_slots)
    }

    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refuses(bytes) {
            self.touch();
            return Err(MediumError::NoErasedLocation);
        }
        self.mutate(|m| m.write_key_slot(bytes, not_in_sector_of))
    }

    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refuses(bytes) {
            self.touch();
            return Err(MediumError::NoErasedLocation);
        }
        self.mutate(|m| m.write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of))
    }

    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.mutate(|m| m.destroy_key_slot(at))
    }

    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.touch();
        self.mem(MemMedium::record_ids)
    }

    fn read_record(
        &self,
        record_id: u16,
        slot: RecordSlot,
    ) -> Result<Option<Vec<u8>>, MediumError> {
        self.touch();
        self.mem(|m| m.read_record(record_id, slot))
    }

    fn write_record(
        &mut self,
        record_id: u16,
        slot: RecordSlot,
        bytes: &[u8],
    ) -> Result<(), MediumError> {
        self.mutate(|m| m.write_record(record_id, slot, bytes))
    }

    fn destroy_record(&mut self, record_id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.mutate(|m| m.destroy_record(record_id, slot))
    }
}

// ------------------------------------------------------------ reading records

/// Offsets of the store's hot envelope, from the README's layout block
/// (`version u8 | cold slot u8 | cold generation u64 | cold key 32 | hot
/// length u32 | hot bytes`): where the hot length lies and its width.
fn envelope_layout() -> (usize, usize) {
    let start = STORE_README
        .find("version u8 | cold slot u8")
        .expect("the store README states the hot envelope");
    let block = &STORE_README[start..];
    let end = block.find("```").expect("layout block ends");
    let mut at = 0;
    for field in block[..end].split('|') {
        // A field is `name width`, perhaps followed by a parenthesised note.
        let field = field.split('(').next().unwrap_or("").trim();
        let width = field.rsplit(' ').next().unwrap_or("");
        let bytes = match width {
            "u8" => 1,
            "u32" => 4,
            "u64" => 8,
            "bytes" => panic!("hot length precedes the hot bytes"),
            n => n
                .parse::<usize>()
                .unwrap_or_else(|_| panic!("envelope field {field:?}")),
        };
        if field.starts_with("hot length") {
            return (at, bytes);
        }
        at += bytes;
    }
    panic!("the README layout has no hot length")
}

/// The core hot bytes of session `s` as the next boot would load them: the
/// highest generation whose key slot checks and whose record opens under it.
/// `None` when no record of the session opens.
pub fn stored_hot(medium: &impl Medium, s: usize) -> Option<Vec<u8>> {
    stored_hot_at(medium, s).map(|(_, hot)| hot)
}

/// `stored_hot` with the generation it was loaded from (round 2, B1: the
/// medium's view of "a hot commit returned", as no store audit hook exists).
pub fn stored_hot_at(medium: &impl Medium, s: usize) -> Option<(u64, Vec<u8>)> {
    let hot_id = u16::try_from(2 * s + 1).expect("record id");
    let slots = medium.key_slots().ok()?;
    let mut best: Option<(u64, Vec<u8>)> = None;
    for (_, bytes) in slots {
        let Some(slot) = decode_slot(&bytes) else {
            continue;
        };
        if slot.record_id != hot_id {
            continue;
        }
        for which in [RecordSlot::A, RecordSlot::B] {
            let Ok(Some(record)) = medium.read_record(hot_id, which) else {
                continue;
            };
            let Some(opened) = open_record(&record, &slot.key) else {
                continue;
            };
            if opened.generation != slot.generation || opened.record_id != hot_id {
                continue;
            }
            if best.as_ref().is_none_or(|(g, _)| slot.generation > *g) {
                best = Some((slot.generation, opened.plaintext.clone()));
            }
        }
    }
    let (generation, plain) = best?;
    let (len_at, len_width) = envelope_layout();
    let len = plain[len_at..len_at + len_width]
        .iter()
        .fold(0usize, |acc, b| (acc << 8) | usize::from(*b));
    let hot = plain[len_at + len_width..].to_vec();
    assert_eq!(hot.len(), len, "the hot envelope's length field");
    Some((generation, hot))
}

/// Whether any record on the medium that opens under any key slot still on
/// it (the view of whoever holds the device, P11) holds `needle` in its
/// plaintext.
pub fn any_record_holds(medium: &impl Medium, needle: &[u8]) -> bool {
    let Ok(slots) = medium.key_slots() else {
        return false;
    };
    let Ok(ids) = medium.record_ids() else {
        return false;
    };
    for (_, bytes) in slots {
        let Some(slot) = decode_slot(&bytes) else {
            continue;
        };
        if !ids.contains(&slot.record_id) {
            continue;
        }
        for which in [RecordSlot::A, RecordSlot::B] {
            let Ok(Some(record)) = medium.read_record(slot.record_id, which) else {
                continue;
            };
            if let Some(opened) = open_record(&record, &slot.key) {
                if contains(&opened.plaintext, needle) {
                    return true;
                }
            }
        }
    }
    false
}

pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

// ------------------------------------------------------------ the platform

/// A platform that stores each released body durably by id (design 5.4):
/// `IdConflict` (two contents under one id) fails the unit.
#[derive(Default, Clone, Debug)]
pub struct Platform {
    pub stored: BTreeMap<Vec<u8>, Vec<u8>>,
    pub releases: usize,
}

impl Platform {
    /// Store `rel`; `true` when the id was new.
    pub fn store(&mut self, rel: &Rel, what: &str) -> bool {
        self.releases += 1;
        match self.stored.get(&rel.id) {
            Some(old) => {
                need!(
                    old == &rel.body,
                    "{what}: one id, two contents (IdConflict)"
                );
                false
            }
            None => {
                self.stored.insert(rel.id.clone(), rel.body.clone());
                true
            }
        }
    }
}

// ------------------------------------------------------------ the device

/// The seed of session `n` of `role`'s node: the F0 pairing's chain keys
/// (so every session holds the same tags), its own peer fingerprint and `th`.
pub fn seed(role: Role, n: u8) -> FullSeed {
    let mut seed = f0s::full_seed(role);
    if n > 0 {
        match role {
            Role::I => seed.fp_r = f0s::fp(2 + n),
            Role::R => seed.fp_i = f0s::fp(10 + n),
        }
        seed.th[31] ^= n;
    }
    seed
}

fn peer_of(role: Role, n: u8) -> Fingerprint {
    let s = seed(role, n);
    match role {
        Role::I => s.fp_r,
        Role::R => s.fp_i,
    }
}

/// What one call did.
#[derive(Debug)]
pub struct Got {
    pub out: Vec<Output>,
    pub disposition: Option<Disposition>,
    pub changed: bool,
    pub mutated: bool,
    pub received: Vec<Rel>,
    pub delivered: Vec<Vec<u8>>,
    /// AEAD-Open calls the audit saw.
    pub trials: usize,
    /// Record ids sealed, in order.
    pub sealed: Vec<u16>,
    /// (dir, epoch, counter) of every entry opened, from the audit.
    pub opened: Vec<(Dir, u32, u32)>,
}

impl Got {
    pub fn has(&self, status: Status) -> bool {
        statuses(&self.out).contains(&status)
    }

    pub fn count(&self, status: Status) -> usize {
        statuses(&self.out).iter().filter(|s| **s == status).count()
    }
}

pub fn statuses(out: &[Output]) -> Vec<Status> {
    out.iter()
        .filter_map(|o| match o {
            Output::Status { status, .. } => Some(*status),
            _ => None,
        })
        .collect()
}

pub fn deliveries(out: &[Output]) -> Vec<Vec<u8>> {
    out.iter()
        .filter_map(|o| match o {
            Output::Deliver { body, .. } => Some(body.clone()),
            _ => None,
        })
        .collect()
}

pub fn carriers(out: &[Output]) -> Vec<Vec<u8>> {
    out.iter()
        .filter_map(|o| match o {
            Output::Carrier { frame, .. } => Some(frame.clone()),
            _ => None,
        })
        .collect()
}

/// `status` is one of the outputs, when the build names it.
pub fn shows(out: &[Output], status: Option<Status>) -> bool {
    status.is_some_and(|s| statuses(out).contains(&s))
}

pub fn shows_count(out: &[Output], status: Option<Status>) -> usize {
    status.map_or(0, |s| statuses(out).iter().filter(|x| **x == s).count())
}

/// One node (module comment).
pub struct Dev {
    pub k: K,
    pub d: Draft,
    pub role: Role,
    pub config: NodeConfig,
    pub sessions: u8,
    node: Option<N>,
    /// The node's medium (a shared handle).
    pub flash: Flash,
    boots: u128,
    events: m3s::Events,
    pub platform: Platform,
}

impl Dev {
    /// `role`'s node with `sessions` sessions installed with `status`.
    pub fn new(role: Role, status: InstallStatus, config: NodeConfig, sessions: u8) -> Dev {
        let k = K::read();
        let d = Draft::read();
        let sectors = if sessions > 1 { 8 } else { 4 };
        let medium = Flash::new(&k, sectors);
        let events = m3s::Events::default();
        let mut dev = Dev {
            k,
            d,
            role,
            config,
            sessions,
            node: None,
            flash: medium.clone(),
            boots: 1,
            events,
            platform: Platform::default(),
        };
        let (mut node, _) = dev.boot_node(medium, 7);
        for n in 0..sessions {
            if let Err(error) = node.install_session(seed(role, n), status) {
                panic!("premise: install {role:?} {status:?} session {n}: {error:?}");
            }
        }
        dev.node = Some(node);
        dev.events.take();
        dev
    }

    /// I, Paired, one session, `config`.
    pub fn i(config: NodeConfig) -> Dev {
        Dev::new(Role::I, InstallStatus::Paired, config, 1)
    }

    /// R, Pending, one session, `config`.
    pub fn r(config: NodeConfig) -> Dev {
        Dev::new(Role::R, InstallStatus::Pending, config, 1)
    }

    /// I with the peer's statement accepted on every session: user messages
    /// are delivered (draft §7.8.5 exchange gate).
    pub fn open_i(config: NodeConfig, sessions: u8) -> Dev {
        let mut dev = Dev::new(Role::I, InstallStatus::Paired, config, sessions);
        dev.open_all();
        dev
    }

    /// R promoted by the peer's statement, its gate open.
    pub fn open_r(config: NodeConfig) -> Dev {
        let mut dev = Dev::r(config);
        dev.open_all();
        dev
    }

    /// R Pending with its gate open: the peer's statement accepted by its
    /// receipt commit, the promotion's table commit refused (global key
    /// writes), then a reboot, so the session loads Pending with the peer's
    /// generation stored. Its next authentic frame promotes it.
    pub fn pending_open_r(config: NodeConfig) -> Dev {
        let mut dev = Dev::r(config);
        let global = dev.k.global_id;
        dev.flash.refuse_key_writes(global, 0);
        let stmt = dev.statement(0, 1, 1);
        let got = dev.offer(&stmt);
        premise!(
            got.disposition == Some(Disposition::Accepted),
            "the peer's statement to a Pending R: {:?}",
            got.out
        );
        premise!(
            dev.flash.refused() > 0,
            "the promotion's table commit was refused"
        );
        dev.reboot();
        premise!(
            dev.status_of(0) == Some(cairn_store::SessionStatus::Pending),
            "R loads Pending: {:?}",
            dev.sessions_rows()
        );
        dev
    }

    /// Offer `frame`; expect it accepted with one `Received` of
    /// `content` from session `n` under `id` (and no `Deliver`).
    pub fn receive(&mut self, frame: &[u8], n: u8, content: &[u8], id: &[u8], what: &str) -> Got {
        let got = self.offer(frame);
        need!(
            got.disposition == Some(Disposition::Accepted),
            "{what}: accepted: {:?}",
            got.out
        );
        self.expect_release(&got.received, n, content, id, what);
        need!(
            got.delivered.is_empty(),
            "{what}: released as Received, not Deliver"
        );
        got
    }

    /// `rels` is exactly one release of `content` from session `n` under `id`.
    pub fn expect_release(&self, rels: &[Rel], n: u8, content: &[u8], id: &[u8], what: &str) {
        need!(rels.len() == 1, "{what}: one Received, got {}", rels.len());
        if let Some(rel) = rels.first() {
            need!(
                rel.id == id,
                "{what}: the id is th || dir || epoch || counter: {:02x?}",
                rel.id
            );
            need!(rel.body == content, "{what}: the body is the content");
            need!(rel.peer == self.peer(n), "{what}: the peer of session {n}");
        }
    }

    /// The node after `content` was released by session 0 under entry (0, 1)
    /// and not marked (one session).
    pub fn holding(config: NodeConfig, content: &[u8]) -> Dev {
        let mut dev = Dev::open_i(config, 1);
        let frame = dev.user(1, content);
        let id = dev.id_at(0, 0, 1);
        let got = dev.receive(&frame, 0, content, &id, "the held body");
        premise!(
            got.disposition == Some(Disposition::Accepted),
            "the held body's frame is accepted: {:?}",
            got.out
        );
        dev
    }

    fn open_all(&mut self) {
        let stmt = self.statement(0, 1, 1);
        for n in 0..self.sessions {
            let got = self.offer(&stmt);
            premise!(
                got.disposition == Some(Disposition::Accepted),
                "the peer's statement opens session {n}: {:?}",
                got.out
            );
        }
    }

    fn boot_node(&mut self, medium: Flash, start: u128) -> (N, Vec<Output>) {
        let audit = Box::new(self.events.clone());
        match N::boot_with_audit(medium, m3s::Seq { next: start }, self.config, audit) {
            Ok(booted) => booted,
            Err(error) => panic!("premise: boot: {error:?}"),
        }
    }

    pub fn node(&mut self) -> &mut N {
        self.node.as_mut().expect("node")
    }

    pub fn node_ref(&self) -> &N {
        self.node.as_ref().expect("node")
    }

    pub fn peer(&self, n: u8) -> Fingerprint {
        peer_of(self.role, n)
    }

    /// `th` of session `n`, from its seed.
    pub fn th(&self, n: u8) -> [u8; 32] {
        seed(self.role, n).th
    }

    /// The chain this node receives on.
    pub fn recv_dir(&self) -> Dir {
        match self.role {
            Role::I => Dir::R2I,
            Role::R => Dir::I2R,
        }
    }

    /// The expected id of a body that session `n` received under `(epoch, counter)`.
    pub fn id(&self, n: u8, epoch: u32, counter: u32) -> Vec<u8> {
        self.d.id(&self.th(n), self.recv_dir(), epoch, counter)
    }

    /// The counter of entry `(j, i)` (§7.2: block j, index i).
    pub fn counter(j: u32, i: u8) -> u32 {
        j * m3s::entries_per_block() + u32::from(i)
    }

    /// The id of an epoch-0 body under `(j, i)` for session `n`.
    pub fn id_at(&self, n: u8, j: u32, i: u8) -> Vec<u8> {
        self.id(n, 0, Dev::counter(j, i))
    }

    pub fn dump(&self) -> Vec<u8> {
        self.flash.dump()
    }

    pub fn mutations(&self) -> u64 {
        self.flash.mutations()
    }

    /// The session's core hot bytes as the next boot loads them.
    pub fn stored(&self, s: usize) -> Vec<u8> {
        stored_hot(&self.flash, s).expect("premise: the session's record opens")
    }

    /// The medium ops since mutation `from` (one per mutation, power on).
    pub fn ops_since(&self, from: u64) -> Vec<Op> {
        let ops = self.flash.ops();
        ops[usize::try_from(from).expect("index")..].to_vec()
    }

    /// The held body of session `s` on the medium, if any.
    pub fn held(&self, s: usize) -> Option<Wrapped> {
        self.d.unwrap(&self.stored(s))
    }

    fn observe(
        &mut self,
        before: Vec<u8>,
        count: u64,
        out: Vec<Output>,
        disposition: Option<Disposition>,
    ) -> Got {
        let events = self.events.take();
        let trials = events
            .iter()
            .filter(|e| matches!(e, AuditEvent::AeadTrial))
            .count();
        let sealed = events
            .iter()
            .filter_map(|e| match e {
                AuditEvent::RecordSealed { record_id, .. } => Some(*record_id),
                _ => None,
            })
            .collect();
        let opened = events
            .iter()
            .filter_map(|e| match e {
                AuditEvent::Opened {
                    dir,
                    epoch,
                    counter,
                    resync: false,
                    ..
                } => Some((*dir, *epoch, *counter)),
                _ => None,
            })
            .collect();
        Got {
            changed: self.dump() != before,
            mutated: self.mutations() != count,
            received: inbox::received(&out),
            delivered: deliveries(&out),
            out,
            disposition,
            trials,
            sealed,
            opened,
        }
    }

    /// One carrier frame, with its disposition.
    pub fn offer(&mut self, frame: &[u8]) -> Got {
        let before = self.dump();
        let count = self.mutations();
        self.events.take();
        let (out, disposition) = self.node().on_carrier_with_disposition(frame);
        self.observe(before, count, out, Some(disposition))
    }

    pub fn tick(&mut self, t: u64) -> Got {
        let before = self.dump();
        let count = self.mutations();
        self.events.take();
        let out = self.node().tick(t);
        self.observe(before, count, out, None)
    }

    /// A send to session `n`'s peer.
    pub fn send(&mut self, n: u8, body: &[u8]) -> Result<Got, CoreError> {
        let before = self.dump();
        let count = self.mutations();
        self.events.take();
        let peer = self.peer(n);
        let out = self.node().send(&peer, body)?;
        Ok(self.observe(before, count, out, None))
    }

    /// `Node::kept`, with the stored bytes and mutation count before and
    /// after: `kept` commits nothing.
    pub fn kept(&mut self, id: &[u8]) -> Option<bool> {
        let before = self.dump();
        let count = self.mutations();
        let report = inbox::kept(self.node(), id);
        need!(
            self.dump() == before && self.mutations() == count,
            "kept commits nothing: stored bytes identical"
        );
        report
    }

    /// `kept` must answer `Marked`.
    pub fn mark(&mut self, id: &[u8], what: &str) {
        let report = self.kept(id);
        need!(report == Some(true), "{what}: kept marks the held id");
    }

    /// The platform's step for every `Received` of `out`: store, then signal.
    pub fn keep_all(&mut self, out: &[Rel], what: &str) {
        for rel in out {
            self.platform.store(rel, what);
            let report = self.kept(&rel.id);
            need!(
                report == Some(true),
                "{what}: kept of a released id marks it"
            );
        }
    }

    /// Power loss and a boot from the medium with `config`.
    pub fn reboot_with(&mut self, config: NodeConfig) -> Got {
        self.config = config;
        self.power_off();
        match self.try_boot() {
            Ok(got) => got,
            Err(error) => panic!("premise: boot: {error:?}"),
        }
    }

    pub fn reboot(&mut self) -> Got {
        let config = self.config;
        self.reboot_with(config)
    }

    /// Power loss: RAM is gone, the medium kept (and powered again).
    pub fn power_off(&mut self) {
        if let Some(node) = self.node.take() {
            drop(node.into_medium());
        }
        self.flash.reboot();
    }

    /// A boot from the medium with the current config. On `Err` there is no
    /// node; the medium is kept (the handle).
    pub fn try_boot(&mut self) -> Result<Got, CoreError> {
        self.boots += 1;
        let start = self.boots * 1_000;
        let before = self.dump();
        let count = self.mutations();
        self.events.take();
        let audit = Box::new(self.events.clone());
        let booted = N::boot_with_audit(
            self.flash.clone(),
            m3s::Seq { next: start },
            self.config,
            audit,
        )?;
        let (node, out) = booted;
        self.node = Some(node);
        Ok(self.observe(before, count, out, None))
    }

    /// A boot that must succeed.
    pub fn boot(&mut self) -> Got {
        match self.try_boot() {
            Ok(got) => got,
            Err(error) => panic!("premise: boot: {error:?}"),
        }
    }

    /// Power off, edit the stored records through a store booted on the
    /// medium (as `c9/units.rs` `cap_i` does), power off again. The caller
    /// boots the node afterwards.
    pub fn edit(&mut self, f: impl FnOnce(&mut Store<Flash>)) {
        self.power_off();
        let mut rng = m3s::rng(77_000 + self.boots);
        let (mut store, _) = match Store::boot(self.flash.clone(), &mut rng) {
            Ok(booted) => booted,
            Err(error) => panic!("premise: Store::boot for an edit: {error:?}"),
        };
        f(&mut store);
        drop(store);
        self.flash.reboot();
    }

    /// The stored hot and cold plaintexts of session `s`, through a store
    /// booted on the medium (an extra power cycle).
    pub fn records(&mut self, s: u8) -> (Vec<u8>, Vec<u8>) {
        let mut got = None;
        self.edit(|store| {
            got = Some(
                store
                    .load_session(s)
                    .unwrap_or_else(|e| panic!("premise: load_session: {e:?}")),
            );
        });
        self.boot();
        got.expect("records")
    }

    /// Put `hot` (and `cold`) as session `s`'s next generation, then boot.
    pub fn replace_hot(
        &mut self,
        s: u8,
        hot: &[u8],
        cold: Option<&[u8]>,
    ) -> Result<Got, CoreError> {
        self.edit(|store| {
            if let Err(e) = store.commit_session::<m3s::Seq>(s, hot, cold, None) {
                panic!("premise: commit the edited record: {e:?}");
            }
        });
        self.try_boot()
    }

    pub fn sessions_rows(&self) -> Vec<cairn_core::node::SessionRow> {
        self.node_ref().sessions()
    }

    pub fn status_of(&self, n: u8) -> Option<cairn_store::SessionStatus> {
        let peer = self.peer(n);
        self.sessions_rows()
            .into_iter()
            .find(|row| row.peer == peer)
            .map(|row| row.status)
    }

    // -------------------------------------------------------- frames

    pub fn peer_dir(&self) -> &'static str {
        match self.role {
            Role::I => "r2i",
            Role::R => "i2r",
        }
    }

    /// A DATA frame from the peer under its epoch-0 entry `(j, i)`.
    pub fn data(&self, j: u32, i: u8, body: &[u8]) -> Vec<u8> {
        m3s::data(self.peer_dir(), j, i, body)
    }

    pub fn raw(&self, j: u32, i: u8, ty: u8, plaintext: &[u8]) -> Vec<u8> {
        m3s::raw_frame(&m3s::msg_entry(self.peer_dir(), j, i), ty, plaintext)
    }

    /// A user message in DATA under `(0, i)`.
    pub fn user(&self, i: u8, content: &[u8]) -> Vec<u8> {
        self.data(0, i, &self.k.user(content))
    }

    pub fn user_at(&self, j: u32, i: u8, content: &[u8]) -> Vec<u8> {
        self.data(j, i, &self.k.user(content))
    }

    pub fn statement(&self, i: u8, generation: u64, ack: u64) -> Vec<u8> {
        self.data(0, i, &self.k.statement(generation, ack))
    }

    /// A DATA_RK under `(0, i)`: `x`, `absorb`, then `body` (§7.1 order).
    pub fn data_rk(&self, i: u8, x: [u8; 32], absorb: u8, body: &[u8]) -> Vec<u8> {
        let mut plain = Vec::new();
        for (name, len) in cairn_conformance::spec::frame_fields("DATA_RK plaintext") {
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

    pub fn resync(&self, block: u32, ack_block: u32, capped: bool) -> Vec<u8> {
        m3s::resync(self.peer_dir(), m3s::fields(block, ack_block, capped))
    }

    /// A DATA frame far beyond any look-ahead: no session holds its tag.
    pub fn unheld(&self) -> Vec<u8> {
        self.data(1_000, 0, b"far ahead")
    }

    /// The largest user content `profile` carries in one frame (draft §7.8.2:
    /// max_frame - 21 - 33, minus the application type byte).
    pub fn largest_content(&self, profile: &Profile) -> usize {
        profile.max_frame - self.k.overhead - self.k.rk_fixed - 1
    }
}

/// A public key the test draws (not a vector).
pub fn some_x(seed: u128) -> [u8; 32] {
    crate::m4as::keypair(seed).1
}

/// A small seeded generator (not a vector).
pub struct XorShift(pub u64);

impl XorShift {
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// SHA-256 over a transcript, for the inbox-off regression digest.
pub fn digest(parts: &[Vec<u8>]) -> String {
    let refs: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
    cairn_primitives::hash::sha256(&refs)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
