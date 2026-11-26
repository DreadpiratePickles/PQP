//! Fixtures of the C8 oracle, copied verbatim from `conformance/tests/c8/units.rs`
//! at `ORACLE_c8` = `5dc6687` (lines 23 to 923: readers, nodes, entries,
//! `World` and `Solo`), so that the review probes can use them: the oracle's
//! helpers are private to its module. Only this header and the probes at the
//! end are new. Written by the C8 oracle review
//! (`stages/03_verify/output/c8_oracle_review.md`), not by the oracle writer.
#![allow(dead_code, unused_imports)]
use std::collections::VecDeque;

use cairn_conformance::spec::{self, Spec};
use cairn_core::node::{InstallStatus, Node, NodeConfig, Output};
use cairn_core::{
    open_frame, seal_frame, CoreError, Entry, Fingerprint, FrameType, FullSeed, Plain, Profile,
    Role, FAST_LINK, MESHTASTIC, RETICULUM,
};
use cairn_primitives::{hkdf_expand_sha256, x25519, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;

/// The v0.4 draft this oracle is written against (listed in `oracle_files.txt`).
const DRAFT: &str = include_str!("../../../docs/spec-drafts/v0.4/capabilities.md");
/// The frozen specification, for the one sentence `entries_per_block` reads.
const SPEC: &str = include_str!("../../../docs/spec/cairn-wire-v0.3.md");

/// Blocks of each epoch-0 chain the test derives: enough for every frame a
/// unit sends (a reboot skips the rest of a block, §7.5 counter lease).
const BLOCKS: u32 = 24;

fn draft() -> Spec<'static> {
    Spec::parse(DRAFT)
}

// ------------------------------------------------------------ the numbers

/// The five capability fields of a statement (draft §7.8.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Caps {
    max_frame: u64,
    max_body: u64,
    chunk_payload: u64,
    fragmentation: u64,
    features: u64,
}

/// One capability statement, field by field (draft "Frame: capability statement").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stmt {
    version: u64,
    flags: u64,
    generation: u64,
    ack_generation: u64,
    caps: Caps,
}

impl Stmt {
    fn field(&mut self, name: &str) -> &mut u64 {
        match name {
            "version" => &mut self.version,
            "flags" => &mut self.flags,
            "generation" => &mut self.generation,
            "ack_generation" => &mut self.ack_generation,
            "max_frame" => &mut self.caps.max_frame,
            "max_body" => &mut self.caps.max_body,
            "chunk_payload" => &mut self.caps.chunk_payload,
            "fragmentation" => &mut self.caps.fragmentation,
            "features" => &mut self.caps.features,
            other => {
                panic!("the draft's statement has a field {other:?} this oracle does not know")
            }
        }
    }
}

/// Every number a unit uses, read once from the frozen text and the draft.
struct K {
    /// §7.1 "Frame: message", Total: 21.
    overhead: usize,
    /// §7.1 "Frame: DATA_RK plaintext", Total: 33.
    rk_fixed: usize,
    /// §11 "Frame: chunk header", Total: 6.
    chunk_header: usize,
    /// §2 "Chunk payload length": the largest chunk payload.
    chunk_max: u64,
    /// Draft "Frame: application message", Total.
    app_len: usize,
    /// Draft "Frame: capability statement": fields in order, and its Total.
    fields: Vec<(String, usize)>,
    stmt_len: usize,
    /// Draft "Application types".
    user_type: u8,
    caps_type: u8,
    /// Draft §7.8.3.
    version: u8,
    wants_ack: u8,
    frag_chunks: u8,
    gap_ms: u64,
    /// §7.1 "Frame types": the RESYNC code.
    resync_code: u8,
    /// §7.2 "Frame: message entry": where the tag lies, and its length.
    tag_at: (usize, usize),
    per_block: u32,
    /// Draft §7.8.3 "Floor profile": the §12 row with the smallest numeric
    /// "Largest Cairn frame".
    floor: Caps,
}

fn hex(cell: &str) -> u8 {
    let digits = cell
        .strip_prefix("0x")
        .unwrap_or_else(|| panic!("{cell:?} does not start with 0x"));
    u8::from_str_radix(digits.get(..2).expect("two hex digits"), 16).expect("hex")
}

fn number_prefix(cell: &str) -> Option<u64> {
    let digits: String = cell.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn constant(name: &str) -> String {
    let rows = draft().table_after("§7.8.3");
    let hits: Vec<_> = rows.iter().filter(|row| row.cells[0] == name).collect();
    assert_eq!(hits.len(), 1, "draft §7.8.3 has one row {name:?}");
    hits[0].cells[1].clone()
}

fn app_type(name: &str) -> u8 {
    let rows = draft().table_after("Application types");
    let hits: Vec<_> = rows.iter().filter(|row| row.cells[1] == name).collect();
    assert_eq!(
        hits.len(),
        1,
        "draft \"Application types\" has one row {name:?}"
    );
    hex(&hits[0].cells[0])
}

fn frame_code(name: &str) -> u8 {
    let rows = spec::table_after("Frame types");
    let hits: Vec<_> = rows.iter().filter(|row| row.cells[1] == name).collect();
    assert_eq!(hits.len(), 1, "§7.1 \"Frame types\" has one row {name:?}");
    hex(&hits[0].cells[0])
}

fn field_at(title: &str, name: &str) -> (usize, usize) {
    let mut at = 0;
    for (field, bytes) in spec::frame_fields(title) {
        if field == name {
            return (at, bytes);
        }
        at += bytes;
    }
    panic!("{title} has no field {name}");
}

/// "each block key gives 32 message entries" (§7.2), read from the text.
fn entries_per_block() -> u32 {
    let anchor = "each block key gives ";
    let hits: Vec<usize> = SPEC.match_indices(anchor).map(|(i, _)| i).collect();
    assert_eq!(hits.len(), 1, "one \"{anchor}\" in the specification");
    let rest = &SPEC[hits[0] + anchor.len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    assert!(rest[digits.len()..].starts_with(" message entries"));
    digits.parse().expect("digits")
}

impl K {
    fn read() -> K {
        let overhead = spec::frame_total("message");
        let rk_fixed = spec::frame_total("DATA_RK plaintext");
        let chunk_header = spec::frame_total("chunk header");
        let chunk_max = spec::suite_constant("Chunk payload length")
            .split(' ')
            .filter_map(number_prefix)
            .max()
            .expect("§2 chunk payload length");
        let d = draft();
        let fields = d.frame_fields("capability statement");
        let stmt_len = d.frame_total("capability statement");
        assert_eq!(
            fields.iter().map(|(_, n)| n).sum::<usize>(),
            stmt_len,
            "the draft's statement fields add up to its Total"
        );
        let app_len = d.frame_total("application message");
        let gap_ms = number_prefix(&constant("Statement resend interval")).expect("interval");
        assert!(
            constant("Statement resend interval").starts_with(&format!("{gap_ms} ms")),
            "the interval is given in ms"
        );
        let floor_row = spec::table_after("§12")
            .iter()
            .filter_map(|row| Some((number_prefix(&row.cells[1])?, number_prefix(&row.cells[3])?)))
            .min_by_key(|(frame, _)| *frame)
            .expect("a §12 row with a numeric largest frame");
        let frag_chunks = hex(&constant("Fragmentation, reassembles §11 objects"));
        let floor = Caps {
            max_frame: floor_row.0,
            max_body: floor_row.0 - (overhead + rk_fixed) as u64,
            chunk_payload: floor_row.1,
            fragmentation: u64::from(frag_chunks),
            features: 0,
        };
        let entry_len = spec::frame_total("message entry");
        assert_eq!(entry_len, 48, "the entry arrays below are 48 bytes");
        K {
            overhead,
            rk_fixed,
            chunk_header,
            chunk_max,
            app_len,
            fields,
            stmt_len,
            user_type: app_type("user message"),
            caps_type: app_type("capability statement"),
            version: hex(&constant("Statement version")),
            wants_ack: hex(&constant("Flag wants_ack")),
            frag_chunks,
            gap_ms,
            resync_code: frame_code("RESYNC"),
            tag_at: field_at("message entry", "tag"),
            per_block: entries_per_block(),
            floor,
        }
    }

    /// What a side states for its profile (draft §7.8.2 "What a side states").
    fn caps_of(&self, profile: &Profile) -> Caps {
        Caps {
            max_frame: profile.max_frame as u64,
            max_body: (profile.max_frame - self.overhead - self.rk_fixed) as u64,
            chunk_payload: profile.chunk_payload as u64,
            fragmentation: u64::from(self.frag_chunks),
            features: 0,
        }
    }

    /// The largest user content a sender with `own` may send to a peer whose
    /// accepted statement (or the floor) is `peer` (draft §7.8.4).
    fn limit(&self, own: &Caps, peer: &Caps) -> usize {
        let frame = own.max_frame.min(peer.max_frame) as usize;
        let body = (frame - self.overhead - self.rk_fixed).min(peer.max_body as usize);
        body - self.app_len
    }

    /// The floor's own limit: what any full session sends before a statement.
    fn floor_limit(&self) -> usize {
        self.limit(&self.floor, &self.floor)
    }

    fn stmt(&self, generation: u64, caps: Caps) -> Stmt {
        Stmt {
            version: u64::from(self.version),
            flags: 0,
            generation,
            ack_generation: 0,
            caps,
        }
    }

    /// The statement's bytes, field by field in the draft's order, big-endian (§1).
    fn encode(&self, s: &Stmt) -> Vec<u8> {
        let mut s = *s;
        let mut out = Vec::new();
        for (name, bytes) in &self.fields {
            let value = *s.field(name);
            assert!(
                *bytes >= 8 || value < 1u64 << (8 * bytes),
                "{name} = {value} does not fit {bytes} bytes"
            );
            out.extend_from_slice(&value.to_be_bytes()[8 - bytes..]);
        }
        out
    }

    fn decode(&self, bytes: &[u8]) -> Stmt {
        assert_eq!(bytes.len(), self.stmt_len, "a statement's length");
        let mut s = self.stmt(0, self.floor);
        let mut at = 0;
        for (name, n) in &self.fields {
            let mut value = 0u64;
            for byte in &bytes[at..at + n] {
                value = (value << 8) | u64::from(*byte);
            }
            *s.field(name) = value;
            at += n;
        }
        s
    }

    fn app(&self, ty: u8, content: &[u8]) -> Vec<u8> {
        assert_eq!(self.app_len, 1, "the application type is one byte");
        let mut out = vec![ty];
        out.extend_from_slice(content);
        out
    }

    fn user(&self, content: &[u8]) -> Vec<u8> {
        self.app(self.user_type, content)
    }

    fn statement_body(&self, s: &Stmt) -> Vec<u8> {
        self.app(self.caps_type, &self.encode(s))
    }
}

// ------------------------------------------------------------ nodes

struct Seq {
    next: u128,
}

impl Entropy for Seq {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let mut state = self.next;
        for chunk in out.chunks_mut(16) {
            chunk.copy_from_slice(&state.to_le_bytes()[..chunk.len()]);
            state = state.wrapping_mul(0x9E37).wrapping_add(1);
        }
        Ok(())
    }
}

type N = Node<MemMedium, Seq>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    I,
    R,
}

impl Side {
    fn other(self) -> Side {
        match self {
            Side::I => Side::R,
            Side::R => Side::I,
        }
    }

    fn fp(self) -> Fingerprint {
        let mut out = [0x44; 32];
        out[0] = match self {
            Side::I => 1,
            Side::R => 2,
        };
        out
    }

    /// The chain this side sends on (§1 directions).
    fn dir(self) -> &'static str {
        match self {
            Side::I => "i2r",
            Side::R => "r2i",
        }
    }
}

/// `S_0` of the one test pairing (an arbitrary input, §9.1 epoch 0).
fn s0() -> [u8; 32] {
    let mut s = [0x5a; 32];
    s[0] = 1;
    s[1] = 2;
    s
}

fn seed(role: Role) -> FullSeed {
    let mut x0 = [0x6b; 32];
    x0[1] = 1;
    x0[2] = 2;
    let x0 = SecretBytes::new(x0);
    FullSeed {
        role,
        s0: SecretBytes::new(s0()),
        th: [0x11; 32],
        fp_i: Side::I.fp(),
        fp_r: Side::R.fp(),
        x0_public: x25519::public_key(&x0),
        x0_secret: (role == Role::R).then_some(x0),
        b_init: SecretBytes::new([0x7c; 32]),
    }
}

fn config(profile: Profile) -> NodeConfig {
    let mut config = NodeConfig::new(profile);
    config.boot_resync_gap_ms = 1_000;
    config
}

fn boot(medium: MemMedium, start: u128, profile: Profile) -> (N, Vec<Output>) {
    match N::boot(medium, Seq { next: start }, config(profile)) {
        Ok(booted) => booted,
        Err(error) => panic!("boot: {error:?}"),
    }
}

fn install(node: &mut N, side: Side) -> Vec<Output> {
    let (role, status) = match side {
        Side::I => (Role::I, InstallStatus::Paired),
        Side::R => (Role::R, InstallStatus::Pending),
    };
    match node.install_session(seed(role), status) {
        Ok(out) => out,
        Err(error) => panic!("install {side:?}: {error:?}"),
    }
}

fn carriers(out: &[Output]) -> Vec<Vec<u8>> {
    out.iter()
        .filter_map(|o| match o {
            Output::Carrier { frame, .. } => Some(frame.clone()),
            _ => None,
        })
        .collect()
}

fn deliveries(out: &[Output]) -> Vec<Vec<u8>> {
    out.iter()
        .filter_map(|o| match o {
            Output::Deliver { body, .. } => Some(body.clone()),
            _ => None,
        })
        .collect()
}

/// The `Debug` forms of every capability status in `out`, for `peer`.
fn capability_statuses(out: &[Output], peer: Fingerprint) -> Vec<String> {
    out.iter()
        .filter_map(|o| match o {
            Output::Status {
                peer: Some(p),
                status,
            } if *p == peer => Some(format!("{status:?}")),
            _ => None,
        })
        .filter(|s| s.starts_with("Capability("))
        .collect()
}

fn shown(out: &[Output], peer: Fingerprint, id: &str) -> usize {
    let want = format!("Capability({id})");
    capability_statuses(out, peer)
        .iter()
        .filter(|s| **s == want)
        .count()
}

/// A body of `n` bytes; `salt` makes bodies of one unit differ.
fn body(n: usize, salt: u8) -> Vec<u8> {
    (0..n)
        .map(|x| (x as u8).wrapping_mul(31).wrapping_add(salt))
        .collect()
}

// ------------------------------------------------------------ entries

fn label(tail: &str) -> Vec<u8> {
    let want = format!("cairn/v1/{tail}");
    let found: Vec<String> = spec::labels().into_iter().filter(|l| *l == want).collect();
    assert_eq!(found.len(), 1, "label {want} is in the registry once");
    found[0].clone().into_bytes()
}

fn expand<const L: usize>(key: &[u8; 32], info: &[u8]) -> [u8; L] {
    let mut out = [0u8; L];
    hkdf_expand_sha256(&SecretBytes::new(*key), info, &mut out).expect("expand");
    out
}

/// Every message entry of blocks 0 to BLOCKS - 1 of one epoch-0 chain
/// (§7.2 `BK_0 = CK_d,0`, `entry(j, i)`; §9.1 `CK_d,0 = Expand(S_0, chain label)`).
struct Book {
    dir: &'static str,
    per_block: u32,
    tag_at: (usize, usize),
    rows: Vec<[u8; 48]>,
}

impl Book {
    fn new(k: &K, dir: &'static str) -> Book {
        let mut bk: [u8; 32] = expand(&s0(), &label(&format!("chain/{dir}")));
        let mut rows = Vec::new();
        for _ in 0..BLOCKS {
            for i in 0..k.per_block {
                let mut info = label("msg");
                info.push(u8::try_from(i).expect("index"));
                rows.push(expand::<48>(&bk, &info));
            }
            bk = expand(&bk, &label("chain/next"));
        }
        Book {
            dir,
            per_block: k.per_block,
            tag_at: k.tag_at,
            rows,
        }
    }

    fn entry(&self, j: u32, i: u32) -> [u8; 48] {
        assert!(j < BLOCKS && i < self.per_block);
        self.rows[(j * self.per_block + i) as usize]
    }

    fn tag(&self, entry: &[u8; 48]) -> [u8; 4] {
        let (at, len) = self.tag_at;
        entry[at..at + len].try_into().expect("4-byte tag")
    }

    /// A DATA frame the test seals under `entry(j, i)`.
    fn seal(&self, j: u32, i: u32, body: &[u8]) -> Vec<u8> {
        let plain = Plain::Data {
            body: body.to_vec(),
        };
        match seal_frame(Entry::from_bytes(&self.entry(j, i), false), &plain) {
            Ok(frame) => frame,
            Err(error) => panic!("seal: {error:?}"),
        }
    }
}

/// A frame a node released, read with the test's entries.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Resync,
    /// A user message: its content and the length of the `body` field.
    User {
        content: Vec<u8>,
        body_len: usize,
    },
    Statement(Stmt),
    Other,
}

fn seen(k: &K, book: &Book, frame: &[u8]) -> Seen {
    if frame.first() == Some(&k.resync_code) {
        return Seen::Resync;
    }
    let tag: [u8; 4] = frame[1..5].try_into().expect("tag");
    for row in book.rows.iter().filter(|row| book.tag(row) == tag) {
        let Ok((_, ty, plain)) = open_frame(&[&Entry::from_bytes(row, false)], frame) else {
            continue;
        };
        let body = match ty {
            FrameType::Data => plain,
            FrameType::DataRk => plain[k.rk_fixed..].to_vec(),
            _ => return Seen::Other,
        };
        let Some(&ty) = body.first() else {
            return Seen::Other;
        };
        let content = &body[k.app_len..];
        return if ty == k.user_type {
            Seen::User {
                content: content.to_vec(),
                body_len: body.len(),
            }
        } else if ty == k.caps_type && content.len() == k.stmt_len {
            Seen::Statement(k.decode(content))
        } else {
            Seen::Other
        };
    }
    panic!(
        "a released frame of type {:#04x} opens under no entry of the {} chain the test derives",
        frame[0], book.dir
    );
}

fn statements(k: &K, book: &Book, frames: &[Vec<u8>]) -> Vec<Stmt> {
    frames
        .iter()
        .filter_map(|f| match seen(k, book, f) {
            Seen::Statement(s) => Some(s),
            _ => None,
        })
        .collect()
}

// ------------------------------------------------------------ two nodes

struct World {
    k: K,
    nodes: [Option<N>; 2],
    profiles: [Profile; 2],
    clocks: [u64; 2],
    books: [Book; 2],
    boots: u128,
    /// I's install outputs, not yet carried anywhere.
    install: Vec<Output>,
    /// Every frame each side released, in order.
    sent: [Vec<Vec<u8>>; 2],
    /// Every body each side delivered, in order.
    got: [Vec<Vec<u8>>; 2],
    salt: u8,
}

fn ix(side: Side) -> usize {
    match side {
        Side::I => 0,
        Side::R => 1,
    }
}

impl World {
    /// I (profile `pi`) and R (profile `pr`) paired; I's install outputs
    /// (the hello and, under R7-C8, its statement) are held, not carried.
    fn new(pi: Profile, pr: Profile) -> World {
        let k = K::read();
        let books = [Book::new(&k, "i2r"), Book::new(&k, "r2i")];
        let (mut i, _) = boot(MemMedium::new(4, 16), 1, pi);
        let (mut r, _) = boot(MemMedium::new(4, 16), 1_000, pr);
        let install = install(&mut i, Side::I);
        let pending = install_r(&mut r);
        assert!(carriers(&pending).is_empty(), "a Pending R sends nothing");
        let sent_i = carriers(&install);
        World {
            k,
            nodes: [Some(i), Some(r)],
            profiles: [pi, pr],
            clocks: [0, 0],
            books,
            boots: 10,
            install,
            sent: [sent_i, Vec::new()],
            got: [Vec::new(), Vec::new()],
            salt: 0,
        }
    }

    fn node(&mut self, side: Side) -> &mut N {
        self.nodes[ix(side)].as_mut().expect("node")
    }

    fn book(&self, side: Side) -> &Book {
        &self.books[ix(side)]
    }

    /// Carry `frames` to `to`, and everything the receivers answer back and
    /// forth, until nothing more is released.
    fn carry(&mut self, to: Side, frames: Vec<Vec<u8>>) {
        let mut queue: VecDeque<(Side, Vec<u8>)> = frames.into_iter().map(|f| (to, f)).collect();
        let mut steps = 0;
        while let Some((dest, frame)) = queue.pop_front() {
            steps += 1;
            assert!(steps < 2_000, "the exchange does not settle");
            let out = self.node(dest).on_carrier(&frame);
            self.got[ix(dest)].extend(deliveries(&out));
            for reply in carriers(&out) {
                self.sent[ix(dest)].push(reply.clone());
                queue.push_back((dest.other(), reply));
            }
        }
    }

    /// `side`'s node at time `t`: the frames it releases, recorded, not carried.
    fn tick(&mut self, side: Side, t: u64) -> Vec<Vec<u8>> {
        self.clocks[ix(side)] = t;
        let out = self.node(side).tick(t);
        let frames = carriers(&out);
        self.sent[ix(side)].extend(frames.iter().cloned());
        frames
    }

    /// Both nodes tick one millisecond at a time, every frame carried, until
    /// a round moves nothing. No resend interval passes inside a pump.
    fn pump(&mut self) {
        for _ in 0..12 {
            let mut moved = false;
            for side in [Side::I, Side::R] {
                let t = self.clocks[ix(side)] + 1;
                let frames = self.tick(side, t);
                moved |= !frames.is_empty();
                self.carry(side.other(), frames);
            }
            if !moved {
                return;
            }
        }
    }

    /// Power loss of `side`, booted with `profile`; its boot outputs are carried.
    fn reboot(&mut self, side: Side, profile: Profile) {
        let node = self.nodes[ix(side)].take().expect("node");
        self.boots += 1;
        let (node, out) = boot(node.into_medium().reboot(), self.boots * 1_000, profile);
        self.nodes[ix(side)] = Some(node);
        self.profiles[ix(side)] = profile;
        self.clocks[ix(side)] = 0;
        let frames = carriers(&out);
        self.sent[ix(side)].extend(frames.iter().cloned());
        self.carry(side.other(), frames);
    }

    /// A body of `n` bytes from `side` is refused as too long, with nothing written.
    fn refused(&mut self, side: Side, n: usize, what: &str) {
        self.salt = self.salt.wrapping_add(1);
        let message = body(n, self.salt);
        let peer = side.other().fp();
        let before = self.node(side).medium().mutations();
        let got = self.node(side).send(&peer, &message);
        assert_eq!(
            got.err(),
            Some(CoreError::BodyTooLong),
            "{what}: {side:?} sending {n} bytes is BodyTooLong"
        );
        assert_eq!(
            self.node(side).medium().mutations(),
            before,
            "{what}: a refused send of {n} bytes writes nothing"
        );
    }

    /// A body of `n` bytes from `side` is sent, every frame fits the
    /// receiver's own profile, and the receiver delivers it exactly once.
    fn delivered(&mut self, side: Side, n: usize, what: &str) {
        self.salt = self.salt.wrapping_add(1);
        let message = body(n, self.salt);
        let peer = side.other().fp();
        let out = match self.node(side).send(&peer, &message) {
            Ok(out) => out,
            Err(error) => panic!("{what}: {side:?} sending {n} bytes: {error:?}"),
        };
        let frames = carriers(&out);
        let limit = self.profiles[ix(side.other())].max_frame;
        for frame in &frames {
            assert!(
                frame.len() <= limit,
                "{what}: {side:?} released a {}-byte frame for a {n}-byte body; the receiver's \
                 frame limit is {limit}, so the receiver would drop it",
                frame.len()
            );
        }
        self.sent[ix(side)].extend(frames.iter().cloned());
        let from = self.got[ix(side.other())].len();
        self.carry(side.other(), frames);
        let new = &self.got[ix(side.other())][from..];
        assert_eq!(
            new.len(),
            1,
            "{what}: the receiver delivers exactly one body for one {n}-byte send"
        );
        assert!(
            new[0] == message,
            "{what}: the receiver delivers the {n} bytes sent, not {} bytes",
            new[0].len()
        );
    }

    /// The statements `side` released from frame `from` of its log on.
    fn statements_since(&self, side: Side, from: usize) -> Vec<Stmt> {
        statements(&self.k, self.book(side), &self.sent[ix(side)][from..])
    }
}

fn install_r(node: &mut N) -> Vec<Output> {
    install(node, Side::R)
}

// ------------------------------------------------------------ one node

/// One node; the test plays its peer with frames it seals itself.
struct Solo {
    k: K,
    side: Side,
    node: Option<N>,
    profile: Profile,
    /// The node's own sending chain, to read what it releases.
    own: Book,
    /// The peer's sending chain, which the test seals under.
    peer: Book,
    /// Next entry of block 0 of the peer's chain the test uses.
    next: u32,
    boots: u128,
    salt: u8,
}

impl Solo {
    fn new(side: Side, profile: Profile) -> Solo {
        let k = K::read();
        let own = Book::new(&k, side.dir());
        let peer = Book::new(&k, side.other().dir());
        let (mut node, _) = boot(MemMedium::new(4, 16), 7, profile);
        install(&mut node, side);
        Solo {
            k,
            side,
            node: Some(node),
            profile,
            own,
            peer,
            next: 0,
            boots: 1,
            salt: 0,
        }
    }

    fn node(&mut self) -> &mut N {
        self.node.as_mut().expect("node")
    }

    /// A DATA frame from the peer with `body`, under its next unused entry of block 0.
    fn forge(&mut self, body: &[u8]) -> Vec<u8> {
        let frame = self.peer.seal(0, self.next, body);
        self.next += 1;
        frame
    }

    fn feed(&mut self, frame: &[u8]) -> Vec<Output> {
        self.node().on_carrier(frame)
    }

    fn feed_stmt(&mut self, s: &Stmt) -> (Vec<u8>, Vec<Output>) {
        let body = self.k.statement_body(s);
        let frame = self.forge(&body);
        let out = self.feed(&frame);
        (frame, out)
    }

    fn peer_fp(&self) -> Fingerprint {
        self.side.other().fp()
    }

    /// A statement was accepted: nothing delivered, no capability status, no reply.
    fn assert_accepted(&self, out: &[Output], what: &str) {
        assert!(
            deliveries(out).is_empty(),
            "{what}: a statement is never delivered"
        );
        assert_eq!(
            capability_statuses(out, self.peer_fp()),
            Vec::<String>::new(),
            "{what}: accepted without a capability status"
        );
    }

    /// Refused as `id`: shown once, nothing delivered, no other capability status.
    fn assert_refused_as(&self, out: &[Output], id: &str, what: &str) {
        assert!(deliveries(out).is_empty(), "{what}: nothing delivered (R9)");
        assert_eq!(
            capability_statuses(out, self.peer_fp()),
            vec![format!("Capability({id})")],
            "{what}: shown as {id}, once"
        );
    }

    fn refused(&mut self, n: usize, what: &str) {
        self.salt = self.salt.wrapping_add(1);
        let message = body(n, self.salt);
        let peer = self.peer_fp();
        let before = self.node().medium().mutations();
        let got = self.node().send(&peer, &message);
        assert_eq!(
            got.err(),
            Some(CoreError::BodyTooLong),
            "{what}: sending {n} bytes is BodyTooLong"
        );
        assert_eq!(
            self.node().medium().mutations(),
            before,
            "{what}: a refused send writes nothing"
        );
    }

    /// Send `n` bytes; every released frame is read back. Returns, per
    /// frame, its length and the `body` field length of a user message.
    fn sent(&mut self, n: usize, what: &str) -> Vec<(usize, Option<usize>)> {
        self.salt = self.salt.wrapping_add(1);
        let message = body(n, self.salt);
        let peer = self.peer_fp();
        let out = match self.node().send(&peer, &message) {
            Ok(out) => out,
            Err(error) => panic!("{what}: sending {n} bytes: {error:?}"),
        };
        let mut users = 0;
        let mut read = Vec::new();
        for frame in carriers(&out) {
            match seen(&self.k, &self.own, &frame) {
                Seen::User { content, body_len } => {
                    assert!(
                        content == message,
                        "{what}: the user message carries the body"
                    );
                    users += 1;
                    read.push((frame.len(), Some(body_len)));
                }
                _ => read.push((frame.len(), None)),
            }
        }
        assert_eq!(users, 1, "{what}: one user message for one send");
        read
    }

    /// The largest user body the node sends now is exactly `limit`.
    fn limit_is(&mut self, limit: usize, what: &str) {
        self.refused(limit + 1, what);
        self.sent(limit, what);
    }

    fn reboot(&mut self) {
        let node = self.node.take().expect("node");
        self.boots += 1;
        let (node, _) = boot(
            node.into_medium().reboot(),
            self.boots * 1_000,
            self.profile,
        );
        self.node = Some(node);
    }
}

// ------------------------------------------------------------ probes (review)

/// Probe for C8O-4: every K-row that drops "erases the entry" (draft §7.8.6,
/// K-01, K-02, K-03, K-06, K-07; only K-05 is checked by the oracle). The same
/// frame again finds no tag (M-03): no output and nothing written.
pub fn probe_k_rows_erase_the_entry() {
    let mut s = Solo::new(Side::I, FAST_LINK);
    let k = K::read();
    let own = k.caps_of(&FAST_LINK);
    let wide = Caps {
        max_body: 300,
        ..own
    };
    let (_, out) = s.feed_stmt(&k.stmt(2, wide));
    s.assert_accepted(&out, "generation 2");
    let full = k.encode(&k.stmt(3, wide));
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        (
            "one byte short",
            k.app(k.caps_type, &full[..k.stmt_len - 1]),
            "K01",
        ),
        (
            "version 0x02",
            k.statement_body(&Stmt {
                version: 2,
                ..k.stmt(3, wide)
            }),
            "K02",
        ),
        (
            "generation 1 after generation 2",
            k.statement_body(&k.stmt(1, wide)),
            "K03",
        ),
        (
            "ack_generation above I's own",
            k.statement_body(&Stmt {
                ack_generation: 2,
                ..k.stmt(3, wide)
            }),
            "K06",
        ),
        ("application type 0x02", k.app(0x02, &full), "K07"),
    ];
    for (what, bytes, id) in cases {
        let frame = s.forge(&bytes);
        let out = s.feed(&frame);
        s.assert_refused_as(&out, id, what);
        let before = s.node().medium().mutations();
        let out = s.feed(&frame);
        assert!(
            out.is_empty(),
            "{what}: the same frame again finds no tag, its entry was erased: {out:?}"
        );
        assert_eq!(
            s.node().medium().mutations(),
            before,
            "{what}: the second copy writes nothing"
        );
    }
}

/// Probe for C8O-3: an unknown version is K-02 whatever its length. The draft
/// says "A later version keeps the version byte first" but lists the length
/// check first; this probe asks for the version check first.
pub fn probe_version_before_length() {
    let mut s = Solo::new(Side::I, FAST_LINK);
    let k = K::read();
    let own = k.caps_of(&FAST_LINK);
    let v2 = k.encode(&Stmt {
        version: 2,
        ..k.stmt(1, own)
    });
    let mut longer = v2.clone();
    longer.extend_from_slice(&[0, 0]);
    let cases = [
        ("version 0x02, 20 bytes", longer),
        ("version 0x02, 17 bytes", v2[..k.stmt_len - 1].to_vec()),
        ("version 0x02, 1 byte", v2[..1].to_vec()),
    ];
    for (what, content) in cases {
        let frame = s.forge(&k.app(k.caps_type, &content));
        let out = s.feed(&frame);
        s.assert_refused_as(&out, "K02", what);
    }
    s.limit_is(k.floor_limit(), "after three refused statements, the floor");
}

/// Probe for C8O-5: the resend interval doubles after each resend up to the
/// draft's ceiling (§7.8.3, "doubling after each resend up to 3600000 ms").
/// Nothing is carried, so every statement of I is lost.
pub fn probe_resend_interval_doubles_to_ceiling() {
    let mut w = World::new(FAST_LINK, FAST_LINK);
    let k = K::read();
    let text = constant("Statement resend interval");
    let ceiling = text
        .split("up to ")
        .nth(1)
        .and_then(number_prefix)
        .expect("the interval's ceiling");
    let mut at = 0u64;
    let mut gap = k.gap_ms;
    for round in 0..9 {
        let due = at + gap;
        let early = w.tick(Side::I, due - 1);
        assert!(
            statements(&k, w.book(Side::I), &early).is_empty(),
            "resend {round}: nothing at {} ms",
            due - 1
        );
        let now = w.tick(Side::I, due);
        assert_eq!(
            statements(&k, w.book(Side::I), &now).len(),
            1,
            "resend {round}: one statement at {due} ms (gap {gap})"
        );
        at = due;
        gap = (gap * 2).min(ceiling);
    }
}

/// Probe for C8O-5: K-01, K-05 and K-07 are counted ("Drop, count, show",
/// draft §7.8.6); K-02, K-03 and K-06 are not. The design names M-06's
/// counter for K-01 only, so the probe reads the sum of the two `Diagnostics`
/// counters.
pub fn probe_k_rows_counted() {
    let mut s = Solo::new(Side::I, FAST_LINK);
    let k = K::read();
    let own = k.caps_of(&FAST_LINK);
    let peer = s.peer_fp();
    let total = |s: &mut Solo| {
        let d = s.node().diagnostics(&peer).expect("a loaded session");
        d.aead_failures + d.invalid_plaintexts
    };
    let (_, out) = s.feed_stmt(&k.stmt(2, own));
    s.assert_accepted(&out, "generation 2");
    let full = k.encode(&k.stmt(3, own));
    let over = own.max_body as usize + 1 - k.app_len;
    let cases: Vec<(&str, Vec<u8>, &str, u32)> = vec![
        (
            "K-01",
            k.app(k.caps_type, &full[..k.stmt_len - 1]),
            "K01",
            1,
        ),
        ("K-05", k.user(&body(over, 9)), "K05", 1),
        ("K-07", k.app(0x02, &full), "K07", 1),
        (
            "K-02",
            k.statement_body(&Stmt {
                version: 2,
                ..k.stmt(3, own)
            }),
            "K02",
            0,
        ),
        ("K-03", k.statement_body(&k.stmt(1, own)), "K03", 0),
        (
            "K-06",
            k.statement_body(&Stmt {
                ack_generation: 2,
                ..k.stmt(3, own)
            }),
            "K06",
            0,
        ),
    ];
    for (what, bytes, id, more) in cases {
        let before = total(&mut s);
        let frame = s.forge(&bytes);
        let out = s.feed(&frame);
        s.assert_refused_as(&out, id, what);
        assert_eq!(
            total(&mut s),
            before + more,
            "{what}: counted {more} time(s)"
        );
    }
}

/// Probe for C8O-4: a refused statement acknowledges nothing and leaves no
/// answer owed ("A refused statement changes no capability state", draft
/// §7.8.5; design note §8, K-02 "not acknowledged").
pub fn probe_refused_statement_acknowledges_nothing() {
    let mut s = Solo::new(Side::I, FAST_LINK);
    let k = K::read();
    let own = k.caps_of(&FAST_LINK);
    let wants = u64::from(k.wants_ack);
    let (_, out) = s.feed_stmt(&Stmt {
        version: 2,
        flags: wants,
        ..k.stmt(1, own)
    });
    s.assert_refused_as(&out, "K02", "version 0x02 asking for an answer");
    let out = s.node().tick(1);
    assert!(
        statements(&k, &s.own, &carriers(&out)).is_empty(),
        "a refused statement is not answered"
    );
    let wide = Caps {
        max_body: 300,
        ..own
    };
    let (_, out) = s.feed_stmt(&k.stmt(2, wide));
    s.assert_accepted(&out, "generation 2");
    let (_, out) = s.feed_stmt(&Stmt {
        ack_generation: 1,
        ..k.stmt(
            2,
            Caps {
                max_body: 350,
                ..own
            },
        )
    });
    s.assert_refused_as(&out, "K03", "conflicting, acknowledging generation 1");
    let out = s.node().tick(k.gap_ms);
    assert_eq!(
        statements(&k, &s.own, &carriers(&out)),
        vec![Stmt {
            flags: wants,
            ack_generation: 2,
            ..k.stmt(1, own)
        }],
        "I's resend still asks for an answer (the refused acknowledgement was not \
         taken) and acknowledges generation 2"
    );
}
