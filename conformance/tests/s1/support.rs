//! Fixtures of the S1-U1 units (plan unit S1-U1, ruling R7-C10, draft
//! `docs/spec-drafts/v0.4/internet-slice.md` sections 3 and 4).
//!
//! Every size, op code, status code, limit and label the units use is read from
//! the draft's tables (through `cairn_conformance::spec`) or from ruling R7-C10's
//! label table; none is typed here. Requests are built and responses parsed by
//! this file from those tables, not by the crates under test, so the relay and
//! the client are checked against an independent reading of the wire. The cell
//! is forged here too (`Indep`, `forge_cell`) from the ruling's labels and
//! `cairn-primitives`, as a second construction beside the known answers.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use cairn_conformance::spec::Spec;
use cairn_core::node::Disposition;
use cairn_mailbox::{CoreSink, Transport, TransportError};
use cairn_primitives::{aead, hash, hkdf_expand_sha256, hmac_sha256, SecretBytes};
use cairn_relay::{IdSource, InProcessLink, MemStore, QueueRecord, Relay, RelayError, SharedRelay};

const SLICE_DRAFT: &str = include_str!("../../../docs/spec-drafts/v0.4/internet-slice.md");
const RULINGS: &str = include_str!("../../../stages/00_design/output/revision7_rulings.md");
pub const VECTORS: &str =
    include_str!("../../../crates/cairn-mailbox/tests/vectors/cell_vectors.txt");

pub fn draft() -> Spec<'static> {
    Spec::parse(SLICE_DRAFT)
}

// ------------------------------------------------------------------ byte helpers

pub fn unhex(text: &str) -> Vec<u8> {
    assert!(text.len() % 2 == 0, "odd hex length");
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("hex digit"))
        .collect()
}

pub fn be(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0u64, |acc, b| (acc << 8) | u64::from(*b))
}

/// Fixed filler bytes for test inputs; the same pattern as the vector generator.
pub fn pattern(seed: u8, n: usize) -> Vec<u8> {
    (0..n).map(|i| seed.wrapping_add((7 * i) as u8)).collect()
}

pub fn arr<const N: usize>(bytes: &[u8]) -> [u8; N] {
    bytes
        .try_into()
        .unwrap_or_else(|_| panic!("expected {N} bytes, got {}", bytes.len()))
}

/// A frame of `len` bytes, unique for `n` (the cell codec treats it as opaque).
pub fn frame(n: u16, len: usize) -> Vec<u8> {
    let mut out = pattern((n as u8).wrapping_mul(31), len);
    out[0] = (n >> 8) as u8;
    out[1] = n as u8;
    out
}

// ------------------------------------------------------------------ the draft's tables

#[derive(Clone, Debug)]
pub struct Frame {
    pub title: String,
    /// (name, bytes if the Bytes cell is a number, description cell)
    pub fields: Vec<(String, Option<usize>, String, String)>,
}

fn read_frame(title: &str) -> Frame {
    let rows = draft().table_after(&format!("Frame: {title}"));
    Frame {
        title: title.to_string(),
        fields: rows
            .iter()
            .map(|r| {
                (
                    r.cells[0].clone(),
                    r.cells[1].trim().parse().ok(),
                    r.cells.get(2).cloned().unwrap_or_default(),
                    r.cells[1].clone(),
                )
            })
            .collect(),
    }
}

impl Frame {
    fn field(&self, name: &str) -> &(String, Option<usize>, String, String) {
        self.fields
            .iter()
            .find(|f| f.0 == name)
            .unwrap_or_else(|| panic!("frame {}: no field {name}", self.title))
    }
    pub fn size(&self, name: &str) -> usize {
        self.field(name)
            .1
            .unwrap_or_else(|| panic!("frame {}: field {name} has no fixed size", self.title))
    }
    pub fn desc(&self, name: &str) -> &str {
        &self.field(name).2
    }
    /// The sum of the fixed fields: the shortest request of this operation.
    pub fn fixed(&self) -> usize {
        self.fields.iter().filter_map(|f| f.1).sum()
    }
    /// Byte offset of a field: the sum of the fixed fields before it.
    pub fn offset(&self, name: &str) -> usize {
        let mut at = 0;
        for f in &self.fields {
            if f.0 == name {
                return at;
            }
            at +=
                f.1.unwrap_or_else(|| panic!("a variable field precedes {name}"));
        }
        panic!("frame {}: no field {name}", self.title)
    }
    /// Bytes per entry of a "N x count" field.
    pub fn per_entry(&self, name: &str) -> usize {
        let cell = &self.field(name).3;
        let (digits, rest) = cell
            .split_once(" x ")
            .unwrap_or_else(|| panic!("{cell:?} is not 'N x count'"));
        assert_eq!(rest, "count");
        digits.parse().expect("entry size")
    }
    /// The op code: the Description cell of the `op` row, `0xNN`.
    pub fn op(&self) -> u8 {
        let d = self.desc("op").trim();
        u8::from_str_radix(
            d.strip_prefix("0x")
                .unwrap_or_else(|| panic!("op cell {d:?}")),
            16,
        )
        .expect("op hex")
    }
    /// Encodes fields in the table's order; fixed fields must have their size.
    pub fn encode(&self, values: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, size, _, _) in &self.fields {
            let (_, v) = values
                .iter()
                .find(|(n, _)| n == name)
                .unwrap_or_else(|| panic!("frame {}: no value for {name}", self.title));
            if let Some(size) = size {
                assert_eq!(v.len(), *size, "frame {} field {name}", self.title);
            }
            out.extend_from_slice(v);
        }
        for (n, _) in values {
            assert!(
                self.fields.iter().any(|f| &f.0 == n),
                "frame {}: unknown field {n}",
                self.title
            );
        }
        out
    }
}

/// "from a to b" ranges in a Description cell: the last number is the upper bound.
fn numbers_in(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(cur.parse().expect("number"));
            cur.clear();
        }
    }
    out
}

/// "size tokens" of a Following-fields cell: `recv_id 16, cell_len u16, ...`, split at
/// top-level commas, parenthesised notes dropped, "then ..." dropped.
fn response_fields(cell: &str) -> Vec<(String, usize)> {
    let mut items = Vec::new();
    let (mut depth, mut cur) = (0i32, String::new());
    for c in cell.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                items.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        if depth == 0 && c != ')' {
            cur.push(c);
        }
    }
    items.push(cur);
    items
        .iter()
        .map(|s| s.split(':').next().unwrap_or(s).trim())
        .filter(|s| !s.is_empty() && !s.starts_with("then ") && *s != "none")
        .map(|s| {
            let (name, size) = s
                .rsplit_once(' ')
                .unwrap_or_else(|| panic!("field item {s:?}"));
            let bytes = match size {
                "u8" => 1,
                "u16" => 2,
                "u32" => 4,
                "u64" => 8,
                n => n
                    .parse()
                    .unwrap_or_else(|_| panic!("size token {n:?} in {cell:?}")),
            };
            (name.to_string(), bytes)
        })
        .collect()
}

/// The wire of draft section 4, read from its tables.
pub struct Wire {
    pub create: Frame,
    pub put: Frame,
    pub fetch: Frame,
    pub delete: Frame,
    pub status: HashMap<String, u8>,
    resp_fields: HashMap<String, Vec<(String, usize)>>,
    pub id_len: usize,
    pub cap_len: usize,
    pub digest_len: usize,
    pub token_max: usize,
    pub min_cell_len: usize,
    pub fetch_max_cells: u8,
    pub delete_max_count: u8,
    pub seq_len: usize,
    /// Overhead of a cell (draft 2.4 / 3.2): nonce + length field + tag.
    pub cell_overhead: usize,
    /// Shortest frame a cell may hold (draft 3.2: "21 to cell_len - 30").
    pub min_frame: usize,
    /// The deleted-digest set's size (draft 4.6 step 3).
    pub deleted_set_size: usize,
    /// The first sequence number of a queue (draft 4.3 PUT step 5).
    pub first_seq: u64,
}

impl Wire {
    pub fn read() -> Wire {
        let create = read_frame("CREATE");
        let put = read_frame("PUT");
        let fetch = read_frame("FETCH");
        let delete = read_frame("DELETE");
        let mut status = HashMap::new();
        let mut resp_fields = HashMap::new();
        for row in draft().table_after("4.4") {
            let code =
                u8::from_str_radix(row.cells[0].trim_start_matches("0x"), 16).expect("status code");
            let name = row.cells[1].clone();
            if !row.cells[2].starts_with("none") {
                resp_fields.insert(name.clone(), response_fields(&row.cells[2]));
            }
            status.insert(name, code);
        }
        let cell = draft().table_after("3.2");
        let cell_size = |n: &str| -> usize {
            cell.iter().find(|r| r.cells[0] == n).unwrap().cells[1]
                .parse()
                .expect("size")
        };
        let plain = draft().table_after("Frame: cell plaintext");
        let len_field: usize = plain
            .iter()
            .find(|r| r.cells[0] == "frame_len")
            .unwrap()
            .cells[1]
            .parse()
            .expect("size");
        let cell_overhead = cell_size("nonce") + cell_size("aead_tag") + len_field;
        let min_frame = numbers_in(draft_find("| frame | variable | one §7 frame, "))[0];
        Wire {
            id_len: put.size("send_id"),
            cap_len: put.size("send_cap"),
            digest_len: create.size("recv_verifier"),
            token_max: *numbers_in(create.desc("token_len")).last().unwrap(),
            min_cell_len: *numbers_in(create.desc("cell_len")).last().unwrap(),
            fetch_max_cells: *numbers_in(fetch.desc("max_cells")).last().unwrap() as u8,
            delete_max_count: *numbers_in(delete.desc("count")).last().unwrap() as u8,
            seq_len: delete.per_entry("entries") - create.size("recv_verifier"),
            cell_overhead,
            min_frame,
            deleted_set_size: numbers_in(draft_find("the digests of the last "))[0],
            first_seq: numbers_in(draft_find("Assign the next sequence number (u64, from "))[0]
                as u64,
            create,
            put,
            fetch,
            delete,
            status,
            resp_fields,
        }
    }

    pub fn code(&self, name: &str) -> u8 {
        *self
            .status
            .get(name)
            .unwrap_or_else(|| panic!("no status {name}"))
    }

    // ------------------------------------------------------------- requests

    pub fn create_bytes(&self, r: &CreateReq) -> Vec<u8> {
        self.create.encode(&[
            ("op", &[self.create.op()]),
            ("recv_verifier", &r.recv_verifier),
            ("send_verifier", &r.send_verifier),
            ("cell_len", &r.cell_len.to_be_bytes()),
            ("quota_cells", &r.quota.to_be_bytes()),
            ("retention_s", &r.retention.to_be_bytes()),
            ("lifetime_s", &r.lifetime.to_be_bytes()),
            ("token_len", &[r.token.len() as u8]),
            ("token", &r.token),
        ])
    }

    pub fn put_bytes(&self, send_id: &[u8], send_cap: &[u8], cell: &[u8]) -> Vec<u8> {
        self.put.encode(&[
            ("op", &[self.put.op()]),
            ("send_id", send_id),
            ("send_cap", send_cap),
            ("cell", cell),
        ])
    }

    pub fn fetch_bytes(
        &self,
        recv_id: &[u8],
        recv_cap: &[u8],
        after_seq: u64,
        max_cells: u8,
    ) -> Vec<u8> {
        self.fetch.encode(&[
            ("op", &[self.fetch.op()]),
            ("recv_id", recv_id),
            ("recv_cap", recv_cap),
            ("after_seq", &after_seq.to_be_bytes()),
            ("max_cells", &[max_cells]),
        ])
    }

    /// A DELETE whose `count` field says `count` and whose entries are `entries`
    /// (the two may disagree, to test the length check).
    pub fn delete_bytes_with_count(
        &self,
        recv_id: &[u8],
        recv_cap: &[u8],
        count: u8,
        entries: &[(u64, [u8; 32])],
    ) -> Vec<u8> {
        let mut body = Vec::new();
        for (seq, digest) in entries {
            body.extend_from_slice(&seq.to_be_bytes());
            body.extend_from_slice(digest);
        }
        assert_eq!(body.len(), entries.len() * self.delete.per_entry("entries"));
        self.delete.encode(&[
            ("op", &[self.delete.op()]),
            ("recv_id", recv_id),
            ("recv_cap", recv_cap),
            ("count", &[count]),
            ("entries", &body),
        ])
    }

    pub fn delete_bytes(
        &self,
        recv_id: &[u8],
        recv_cap: &[u8],
        entries: &[(u64, [u8; 32])],
    ) -> Vec<u8> {
        self.delete_bytes_with_count(recv_id, recv_cap, entries.len() as u8, entries)
    }

    /// The entries of a DELETE request, as the client sent them.
    pub fn delete_entries(&self, request: &[u8]) -> Vec<(u64, [u8; 32])> {
        let per = self.delete.per_entry("entries");
        let at = self.delete.offset("entries");
        let count = request[self.delete.offset("count")] as usize;
        assert_eq!(request.len(), at + count * per, "DELETE length");
        (0..count)
            .map(|i| {
                let e = &request[at + i * per..at + (i + 1) * per];
                (be(&e[..self.seq_len]), arr(&e[self.seq_len..]))
            })
            .collect()
    }

    /// The `after_seq` of a FETCH request.
    pub fn fetch_after_seq(&self, request: &[u8]) -> u64 {
        let at = self.fetch.offset("after_seq");
        be(&request[at..at + self.fetch.size("after_seq")])
    }

    /// A CELLS response made by hand (for answers an honest relay never gives).
    pub fn cells_bytes(&self, entries: &[(u64, Vec<u8>)]) -> Vec<u8> {
        let fields = &self.resp_fields["CELLS"];
        let mut out = vec![self.code("CELLS")];
        for (name, size) in fields {
            if name == "count" {
                out.push(entries.len() as u8);
            } else {
                out.extend(std::iter::repeat(0u8).take(*size));
            }
        }
        for (seq, cell) in entries {
            out.extend_from_slice(&seq.to_be_bytes());
            out.extend_from_slice(cell);
        }
        out
    }

    // ------------------------------------------------------------ responses

    fn take(&self, name: &str, bytes: &[u8]) -> HashMap<String, Vec<u8>> {
        let fields = self
            .resp_fields
            .get(name)
            .unwrap_or_else(|| panic!("no fields for {name}"));
        let mut at = 1;
        let mut out = HashMap::new();
        for (field, size) in fields {
            assert!(
                bytes.len() >= at + size,
                "{name}: response too short for {field}: {bytes:?}"
            );
            out.insert(field.clone(), bytes[at..at + size].to_vec());
            at += size;
        }
        out.insert("__end".into(), vec![at as u8]);
        out
    }

    pub fn parse(&self, bytes: &[u8], cell_len: usize) -> Resp {
        assert!(!bytes.is_empty(), "empty response");
        let name = self
            .status
            .iter()
            .find(|(_, c)| **c == bytes[0])
            .map(|(n, _)| n.as_str())
            .unwrap_or_else(|| panic!("unknown status byte {:#04x}", bytes[0]));
        let exact = |n: usize| assert_eq!(bytes.len(), n, "{name}: response length");
        match name {
            "CREATED" => {
                let f = self.take(name, bytes);
                exact(f["__end"][0] as usize);
                Resp::Created {
                    recv_id: arr(&f["recv_id"]),
                    send_id: arr(&f["send_id"]),
                    cell_len: be(&f["cell_len"]) as u16,
                    quota: be(&f["quota_cells"]) as u16,
                    retention: be(&f["retention_s"]) as u32,
                    lifetime: be(&f["lifetime_s"]) as u32,
                }
            }
            "STORED" => {
                let f = self.take(name, bytes);
                exact(f["__end"][0] as usize);
                Resp::Stored { dup: f["dup"][0] }
            }
            "DONE" => {
                let f = self.take(name, bytes);
                exact(f["__end"][0] as usize);
                Resp::Done { n: f["n"][0] }
            }
            "CELLS" => {
                let f = self.take(name, bytes);
                let count = f["count"][0] as usize;
                let mut at = f["__end"][0] as usize;
                let mut cells = Vec::new();
                for _ in 0..count {
                    assert!(
                        bytes.len() >= at + self.seq_len + cell_len,
                        "CELLS too short"
                    );
                    let seq = be(&bytes[at..at + self.seq_len]);
                    at += self.seq_len;
                    cells.push((seq, bytes[at..at + cell_len].to_vec()));
                    at += cell_len;
                }
                exact(at);
                Resp::Cells { cells }
            }
            "NOQUEUE" => {
                exact(1);
                Resp::NoQueue
            }
            "QUOTA" => {
                exact(1);
                Resp::Quota
            }
            "SIZE" => {
                exact(1);
                Resp::Size
            }
            "REFUSED" => {
                exact(1);
                Resp::Refused
            }
            "CONFLICT" => {
                exact(1);
                Resp::Conflict
            }
            "BUSY" => {
                exact(1);
                Resp::Busy
            }
            "RATE" => Resp::Rate,
            other => panic!("status {other} is not parsed"),
        }
    }
}

/// The text of the line of the draft that contains `needle` (panics unless unique).
fn draft_find(needle: &str) -> &'static str {
    let hits: Vec<&str> = SLICE_DRAFT.lines().filter(|l| l.contains(needle)).collect();
    assert_eq!(
        hits.len(),
        1,
        "draft line containing {needle:?}: found {}",
        hits.len()
    );
    let line = hits[0];
    let at = line.find(needle).unwrap() + needle.len();
    &line[at..]
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Resp {
    Created {
        recv_id: [u8; 16],
        send_id: [u8; 16],
        cell_len: u16,
        quota: u16,
        retention: u32,
        lifetime: u32,
    },
    Stored {
        dup: u8,
    },
    Cells {
        cells: Vec<(u64, Vec<u8>)>,
    },
    Done {
        n: u8,
    },
    NoQueue,
    Quota,
    Size,
    Rate,
    Refused,
    Conflict,
    Busy,
}

#[derive(Clone, Debug)]
pub struct CreateReq {
    pub recv_verifier: [u8; 32],
    pub send_verifier: [u8; 32],
    pub cell_len: u16,
    pub quota: u16,
    pub retention: u32,
    pub lifetime: u32,
    pub token: Vec<u8>,
}

// ------------------------------------------------------------------ the ruling's labels

pub struct Labels {
    pub send_cap: String,
    pub envelope: String,
    pub cell_nonce: String,
    pub send_verifier: String,
    pub recv_verifier: String,
    pub cell_aad: String,
}

/// The six labels of R7-C10 item 1, read from the ruling's table.
pub fn labels() -> Labels {
    let rows = Spec::parse(RULINGS).table_after("R7-C10");
    assert_eq!(rows.len(), 6, "R7-C10 item 1 lists six labels");
    let get = |tail: &str| -> String {
        let hits: Vec<String> = rows
            .iter()
            .map(|r| r.cells[0].trim_matches('`').to_string())
            .filter(|l| l.rsplit('/').next() == Some(tail))
            .collect();
        assert_eq!(hits.len(), 1, "label ending {tail}");
        hits[0].clone()
    };
    Labels {
        send_cap: get("send-cap"),
        envelope: get("envelope"),
        cell_nonce: get("cell-nonce"),
        send_verifier: get("send-verifier"),
        recv_verifier: get("recv-verifier"),
        cell_aad: get("cell-aad"),
    }
}

/// An independent construction of a queue's values and cells, from the ruling's
/// labels and `cairn-primitives`.
pub struct Indep {
    pub queue_secret: [u8; 32],
    pub send_cap: [u8; 32],
    pub k_env: [u8; 32],
    pub k_nonce: [u8; 32],
    pub labels: Labels,
}

pub fn hkdf32(prk: &[u8; 32], info: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    hkdf_expand_sha256(&SecretBytes::new(*prk), info.as_bytes(), &mut out).expect("expand");
    out
}

pub fn sha(parts: &[&[u8]]) -> [u8; 32] {
    hash::sha256(parts)
}

impl Indep {
    pub fn new(queue_secret: [u8; 32]) -> Indep {
        let labels = labels();
        Indep {
            send_cap: hkdf32(&queue_secret, &labels.send_cap),
            k_env: hkdf32(&queue_secret, &labels.envelope),
            k_nonce: hkdf32(&queue_secret, &labels.cell_nonce),
            queue_secret,
            labels,
        }
    }
    pub fn send_verifier(&self) -> [u8; 32] {
        sha(&[self.labels.send_verifier.as_bytes(), &self.send_cap])
    }
    pub fn recv_verifier_of(&self, recv_cap: &[u8; 32]) -> [u8; 32] {
        sha(&[self.labels.recv_verifier.as_bytes(), recv_cap])
    }
    /// `nonce = HMAC(k_nonce, LP(frame))`, first 12 bytes (draft 3.2; LP of v0.3 section 1).
    pub fn nonce_for(&self, frame: &[u8]) -> [u8; 12] {
        let mut lp = (frame.len() as u32).to_be_bytes().to_vec();
        lp.extend_from_slice(frame);
        let tag = hmac_sha256(&self.k_nonce, &lp).expect("hmac");
        arr(&tag[..12])
    }
    /// The AAD with `cell_len_in_aad` (the true value, or a wrong one to forge a cell).
    pub fn aad(&self, send_id: &[u8; 16], cell_len_in_aad: u16) -> Vec<u8> {
        let mut aad = self.labels.cell_aad.as_bytes().to_vec();
        aad.extend_from_slice(send_id);
        aad.extend_from_slice(&cell_len_in_aad.to_be_bytes());
        aad
    }
    /// A cell of `cell_len` bytes holding `plaintext` (which must be `cell_len - 28`
    /// bytes), sealed under this queue's key with `nonce` and an AAD built from
    /// `aad_cell_len`.
    pub fn forge(
        &self,
        cell_len: usize,
        aad_cell_len: u16,
        send_id: &[u8; 16],
        nonce: [u8; 12],
        plaintext: &[u8],
    ) -> Vec<u8> {
        let sealed = aead::try_seal(
            &SecretBytes::new(self.k_env),
            &nonce,
            &self.aad(send_id, aad_cell_len),
            plaintext,
        )
        .expect("seal");
        let mut cell = nonce.to_vec();
        cell.extend_from_slice(&sealed);
        assert_eq!(cell.len(), cell_len, "forged cell length");
        cell
    }
    /// The honest cell for `frame`.
    pub fn cell(&self, send_id: &[u8; 16], cell_len: usize, frame: &[u8]) -> Vec<u8> {
        self.forge(
            cell_len,
            cell_len as u16,
            send_id,
            self.nonce_for(frame),
            &plain(frame.len() as u16, frame, cell_len - 28),
        )
    }
}

/// `u16(frame_len_field) || frame || zeros` up to `body_len` bytes.
pub fn plain(frame_len_field: u16, frame: &[u8], body_len: usize) -> Vec<u8> {
    let mut out = frame_len_field.to_be_bytes().to_vec();
    out.extend_from_slice(frame);
    assert!(out.len() <= body_len, "plaintext does not fit");
    out.resize(body_len, 0);
    out
}

// ------------------------------------------------------------------ vector file

pub struct Section {
    pub kind: String,
    pub name: String,
    fields: HashMap<String, String>,
}

impl Section {
    pub fn bytes(&self, key: &str) -> Vec<u8> {
        unhex(self.text(key))
    }
    pub fn text(&self, key: &str) -> &str {
        self.fields
            .get(key)
            .unwrap_or_else(|| panic!("vector {} {}: no field {key}", self.kind, self.name))
    }
    pub fn num(&self, key: &str) -> usize {
        self.text(key).parse().expect("number")
    }
}

pub struct Vectors {
    pub header: HashMap<String, String>,
    pub sections: Vec<Section>,
}

impl Vectors {
    pub fn read() -> Vectors {
        let mut header = HashMap::new();
        let mut sections: Vec<Section> = Vec::new();
        for line in VECTORS.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(title) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                let (kind, name) = title.split_once(' ').expect("section title");
                sections.push(Section {
                    kind: kind.into(),
                    name: name.into(),
                    fields: HashMap::new(),
                });
                continue;
            }
            let (key, value) = line
                .split_once(" = ")
                .unwrap_or_else(|| panic!("vector line {line:?}"));
            match sections.last_mut() {
                Some(s) => s.fields.insert(key.into(), value.into()),
                None => header.insert(key.into(), value.into()),
            };
        }
        Vectors { header, sections }
    }
    pub fn of(&self, kind: &str) -> Vec<&Section> {
        self.sections.iter().filter(|s| s.kind == kind).collect()
    }
}

// ------------------------------------------------------------------ the relay rig

/// Counter-based identifiers: distinct, reproducible, not random.
pub struct CounterIds(pub u64);

impl IdSource for CounterIds {
    fn draw_id(&mut self) -> [u8; 16] {
        self.0 += 1;
        let mut id = [0x5c; 16];
        id[8..].copy_from_slice(&self.0.to_be_bytes());
        id
    }
}

pub fn new_relay() -> Relay<MemStore> {
    Relay::new(MemStore::new(), Box::new(CounterIds(0)))
}

pub fn share(relay: Relay<MemStore>) -> SharedRelay {
    Arc::new(Mutex::new(relay))
}

/// What the test knows about a queue it created.
#[derive(Clone)]
pub struct Q {
    pub recv_id: [u8; 16],
    pub send_id: [u8; 16],
    pub recv_cap: [u8; 32],
    pub ind: Rc<Indep>,
    pub cell_len: u16,
    /// The quota the relay granted.
    pub quota: u16,
    /// The quota the CREATE asked for.
    pub requested_quota: u16,
    pub n: u8,
}

impl Q {
    pub fn send_cap(&self) -> [u8; 32] {
        self.ind.send_cap
    }
    pub fn create_req(&self, retention: u32, lifetime: u32) -> CreateReq {
        CreateReq {
            recv_verifier: self.ind.recv_verifier_of(&self.recv_cap),
            send_verifier: self.ind.send_verifier(),
            cell_len: self.cell_len,
            quota: self.requested_quota,
            retention,
            lifetime,
            token: Vec::new(),
        }
    }
    /// An honest cell for frame number `n`, of this queue's length.
    pub fn cell(&self, n: u16, frame_len: usize) -> Vec<u8> {
        self.ind
            .cell(&self.send_id, self.cell_len as usize, &frame(n, frame_len))
    }
}

pub const RETENTION_S: u32 = 1_209_600;
pub const LIFETIME_S: u32 = 2_592_000;

pub struct Fx {
    pub w: Wire,
    pub r: Relay<MemStore>,
}

impl Fx {
    pub fn new() -> Fx {
        Fx {
            w: Wire::read(),
            r: new_relay(),
        }
    }

    pub fn from_relay(r: Relay<MemStore>) -> Fx {
        Fx { w: Wire::read(), r }
    }

    pub fn raw(&mut self, request: &[u8]) -> Result<Vec<u8>, RelayError> {
        self.r.handle(request)
    }

    /// Handles `request` and parses the answer (cells parsed at `cell_len`).
    pub fn call(&mut self, request: &[u8], cell_len: usize) -> Resp {
        let bytes = self.r.handle(request).expect("the relay answers");
        self.w.parse(&bytes, cell_len)
    }

    pub fn call_default(&mut self, request: &[u8]) -> Resp {
        let len = self.w.min_cell_len;
        self.call(request, len)
    }

    /// Creates a queue with the standard request and returns what the test needs.
    pub fn queue(&mut self, n: u8, cell_len: u16, quota: u16) -> Q {
        let ind = Rc::new(Indep::new(arr(&pattern(n, 32))));
        let mut q = Q {
            recv_id: [0; 16],
            send_id: [0; 16],
            recv_cap: arr(&pattern(n ^ 0x5A, 32)),
            ind,
            cell_len,
            quota,
            requested_quota: quota,
            n,
        };
        let request = self.w.create_bytes(&q.create_req(RETENTION_S, LIFETIME_S));
        match self.call_default(&request) {
            Resp::Created {
                recv_id,
                send_id,
                cell_len: granted,
                quota: granted_quota,
                ..
            } => {
                assert_eq!(granted, cell_len, "the relay never changes cell_len");
                q.recv_id = recv_id;
                q.send_id = send_id;
                q.quota = granted_quota;
            }
            other => panic!("CREATE answered {other:?}"),
        }
        q
    }

    pub fn put(&mut self, q: &Q, cell: &[u8]) -> Resp {
        let request = self.w.put_bytes(&q.send_id, &q.send_cap(), cell);
        self.call(&request, q.cell_len as usize)
    }

    pub fn fetch(&mut self, q: &Q, after_seq: u64, max_cells: u8) -> Resp {
        let request = self
            .w
            .fetch_bytes(&q.recv_id, &q.recv_cap, after_seq, max_cells);
        self.call(&request, q.cell_len as usize)
    }

    pub fn delete(&mut self, q: &Q, entries: &[(u64, [u8; 32])]) -> Resp {
        let request = self.w.delete_bytes(&q.recv_id, &q.recv_cap, entries);
        self.call(&request, q.cell_len as usize)
    }

    pub fn record(&self, q: &Q) -> QueueRecord {
        use cairn_relay::Store;
        self.r
            .store()
            .find_by_recv_id(&q.recv_id)
            .expect("queue in the store")
            .clone()
    }

    /// (seq, digest) of every held cell, in the store's order.
    pub fn held(&self, q: &Q) -> Vec<(u64, [u8; 32])> {
        self.record(q)
            .cells
            .iter()
            .map(|c| (c.seq, c.digest))
            .collect()
    }
}

pub fn digest_of(cell: &[u8]) -> [u8; 32] {
    sha(&[cell])
}

/// The queues of a snapshot without their identifiers: what "the same state" means
/// after a crash and a retry (draws that were lost with a crash change ids only).
pub fn shape_of_state(records: &[QueueRecord]) -> Vec<(u16, u16, u64, Vec<(u64, [u8; 32])>)> {
    records
        .iter()
        .map(|r| {
            (
                r.cell_len,
                r.quota_cells,
                r.next_seq,
                r.cells.iter().map(|c| (c.seq, c.digest)).collect(),
            )
        })
        .collect()
}

// ------------------------------------------------------------------ client fixtures

#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Offer(Vec<u8>),
    Request { op: u8, bytes: Vec<u8> },
}

pub type EvLog = Rc<RefCell<Vec<Ev>>>;

pub fn new_log() -> EvLog {
    Rc::new(RefCell::new(Vec::new()))
}

/// An in-process link that also writes each request into the shared event log.
pub struct Tap {
    pub inner: InProcessLink,
    pub log: EvLog,
    sent: usize,
    lose_request_at: Option<usize>,
    lose_response_at: Option<usize>,
}

impl Tap {
    pub fn new(relay: &SharedRelay, log: &EvLog) -> Tap {
        Tap {
            inner: InProcessLink::new(relay.clone()),
            log: log.clone(),
            sent: 0,
            lose_request_at: None,
            lose_response_at: None,
        }
    }
    /// The `index`-th request this tap carries (counting from 0) never reaches the relay.
    pub fn lose_request_at(mut self, index: usize) -> Tap {
        self.lose_request_at = Some(index);
        self
    }
    /// The relay handles the `index`-th request but its response is lost.
    pub fn lose_response_at(mut self, index: usize) -> Tap {
        self.lose_response_at = Some(index);
        self
    }
}

impl Transport for Tap {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        self.log.borrow_mut().push(Ev::Request {
            op: request.first().copied().unwrap_or(0xFF),
            bytes: request.to_vec(),
        });
        if self.lose_request_at == Some(self.sent) {
            self.inner.lose_next_request();
        }
        if self.lose_response_at == Some(self.sent) {
            self.inner.lose_next_response();
        }
        self.sent += 1;
        self.inner.exchange(request)
    }
}

/// A transport that answers from a script (for responses an honest relay never gives).
pub struct Scripted {
    pub answers: Vec<Result<Vec<u8>, TransportError>>,
    pub requests: Vec<Vec<u8>>,
}

impl Transport for Scripted {
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        self.requests.push(request.to_vec());
        if self.answers.is_empty() {
            Err(TransportError::Lost)
        } else {
            self.answers.remove(0)
        }
    }
}

/// The node, as the client sees it: a scripted disposition per frame.
pub struct ScriptCore {
    pub served: bool,
    accepts: HashMap<Vec<u8>, Option<Vec<u8>>>,
    not_committed: HashSet<Vec<u8>>,
    kept: HashSet<Vec<u8>>,
    consumed: HashSet<Vec<u8>>,
    pub offers: Vec<Vec<u8>>,
    pub log: EvLog,
}

impl ScriptCore {
    pub fn new(log: &EvLog) -> ScriptCore {
        ScriptCore {
            served: true,
            accepts: HashMap::new(),
            not_committed: HashSet::new(),
            kept: HashSet::new(),
            consumed: HashSet::new(),
            offers: Vec::new(),
            log: log.clone(),
        }
    }
    /// `frame` returns Accepted when offered (once; later offers find no tag).
    pub fn accept(&mut self, frame: &[u8]) {
        self.accepts.insert(frame.to_vec(), None);
    }
    /// `frame` returns Accepted only once `prerequisite` has been accepted.
    pub fn accept_after(&mut self, frame: &[u8], prerequisite: &[u8]) {
        self.accepts
            .insert(frame.to_vec(), Some(prerequisite.to_vec()));
    }
    pub fn refuse_commit(&mut self, frame: &[u8]) {
        self.not_committed.insert(frame.to_vec());
    }
    pub fn lift_refusal(&mut self, frame: &[u8]) {
        self.not_committed.remove(frame);
    }
    pub fn keep(&mut self, frame: &[u8]) {
        self.kept.insert(frame.to_vec());
    }
    pub fn consumed(&self, frame: &[u8]) -> bool {
        self.consumed.contains(frame)
    }
    pub fn times_offered(&self, frame: &[u8]) -> usize {
        self.offers.iter().filter(|f| f.as_slice() == frame).count()
    }
}

impl CoreSink for ScriptCore {
    fn serves(&self, _session: u32) -> bool {
        self.served
    }
    fn offer(&mut self, _session: u32, frame: &[u8]) -> Disposition {
        self.offers.push(frame.to_vec());
        self.log.borrow_mut().push(Ev::Offer(frame.to_vec()));
        if self.consumed.contains(frame) {
            return Disposition::NoTag;
        }
        if self.not_committed.contains(frame) {
            return Disposition::NotCommitted;
        }
        if let Some(pre) = self.accepts.get(frame) {
            if pre.as_ref().is_none_or(|p| self.consumed.contains(p)) {
                self.consumed.insert(frame.to_vec());
                return Disposition::Accepted;
            }
            return Disposition::NoTag;
        }
        if self.kept.contains(frame) {
            return Disposition::Kept;
        }
        Disposition::NoTag
    }
}
