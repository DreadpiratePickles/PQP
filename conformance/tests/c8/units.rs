//! The units of proposed ruling R7-C8 (`stages/00_design/output/u5_capabilities_design.md`,
//! last section; draft text `docs/spec-drafts/v0.4/capabilities.md`, §7.8).
//!
//! Every unit drives real `Node`s through public API that exists today:
//! `Node::boot`, `install_session`, `send`, `on_carrier`, `tick`, `medium`
//! and `into_medium`. Two kinds of fixture:
//!
//! - `World`: two nodes, I (`fp(1)`) and R (`fp(2)`), paired from one seed;
//!   the test carries frames between them and may drop some.
//! - `Solo`: one node, and the test plays its peer: it seals DATA frames
//!   itself under entries of the peer's epoch-0 chain, derived from the seed
//!   by §7.2 and §9.1 (`Book`), so it can say things a real node never says.
//!
//! Frames a node releases are read back with the same derived entries.
//! Sizes and codes come from the frozen specification (§7.1, §7.2, §11, §12,
//! read through `cairn_conformance::spec`) and from the draft's tables (read
//! with the same reader), never from the code under test. The new failure rows
//! are read through the `Debug` form of `Output::Status`: R7-C8 item 8 names
//! the variant `Status::Capability(K0n)`. Seeds are arbitrary test bytes, not
//! vectors. Every session stays at classical epoch 0: no unit sends the 32
//! frames that would make I propose (§9.1 cadence (a)).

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

// ------------------------------------------------------------ units

/// Unit `c8-sender-uses-floor-before-statement` (draft §7.8.4 "until one is
/// accepted ... the floor"; R7-C8 item 3). Both sides on the fast link. I's
/// statement is lost, R's not yet sent: each side sends at most the floor's
/// largest body (the §12 row with the smallest frame), one byte more is
/// `BodyTooLong` with nothing written. After the exchange each sends up to the
/// fast link's own limit.
pub fn c8_sender_uses_floor_before_statement() {
    let mut w = World::new(FAST_LINK, FAST_LINK);
    let floor = w.k.floor_limit();
    let fast =
        w.k.limit(&w.k.caps_of(&FAST_LINK), &w.k.caps_of(&FAST_LINK));
    assert!(floor < fast);
    let code = w.k.resync_code;
    let hello: Vec<Vec<u8>> = carriers(&w.install)
        .into_iter()
        .filter(|f| f[0] == code)
        .collect();
    assert!(!hello.is_empty(), "I's install releases its hello");
    w.carry(Side::R, hello);

    w.refused(Side::I, floor + 1, "I before R's statement");
    w.delivered(Side::I, floor, "I before R's statement");
    w.refused(Side::R, floor + 1, "R before I's statement");
    w.delivered(Side::R, floor, "R before I's statement");

    w.pump();
    for side in [Side::I, Side::R] {
        w.refused(side, fast + 1, "after the exchange");
        w.delivered(side, floor + 1, "after the exchange");
        w.delivered(side, fast, "after the exchange");
    }
}

/// Unit `c8-mismatched-profiles-deliver-or-fail-loudly` (F3; draft §7.8.4,
/// property K1). I on the fast link, R on Meshtastic. For bodies across every
/// limit, before R's statement reaches I and after the exchange, each send
/// either is delivered exactly once with every frame within the receiver's
/// frame limit, or is `BodyTooLong` with nothing written. Never sent and lost.
pub fn c8_mismatched_profiles_deliver_or_fail_loudly() {
    let mut w = World::new(FAST_LINK, MESHTASTIC);
    let fast = w.k.caps_of(&FAST_LINK);
    let mesh = w.k.caps_of(&MESHTASTIC);
    let floor = w.k.floor_limit();
    let both = w.k.limit(&fast, &mesh);
    let fast_own = w.k.limit(&fast, &fast);
    let mut sizes = vec![1, floor, floor + 1, both, both + 1, fast_own];
    sizes.sort_unstable();
    sizes.dedup();
    // R receives I's install outputs, its statement included; I has nothing from R.
    let install = carriers(&w.install);
    w.carry(Side::R, install);

    let phases = [
        ("before R's statement reaches I", floor, both),
        ("after the exchange", both, both),
    ];
    for (index, (what, limit_i, limit_r)) in phases.into_iter().enumerate() {
        if index == 1 {
            w.pump();
        }
        for &n in &sizes {
            for (side, limit) in [(Side::I, limit_i), (Side::R, limit_r)] {
                let what = format!("{what}, {side:?} sends {n} bytes (limit {limit})");
                if n <= limit {
                    w.delivered(side, n, &what);
                } else {
                    w.refused(side, n, &what);
                }
            }
        }
    }
}

/// Unit `c8-no-body-above-peer-stated-maximum` (draft §7.8.4; R7-C8 item 3).
/// I on the fast link; the test plays R. R states a `max_body` of 300 bytes on
/// a fast-link frame: I's largest user body is 299 and every body field it
/// sends is at most 300. R then lowers its frame to 200 bytes (generation 2):
/// every frame I sends is at most 200 bytes, and its largest body follows.
pub fn c8_no_body_above_peer_stated_maximum() {
    let mut s = Solo::new(Side::I, FAST_LINK);
    let k = K::read();
    let own = k.caps_of(&FAST_LINK);
    let wide = Caps {
        max_body: 300,
        ..own
    };
    let (_, out) = s.feed_stmt(&k.stmt(1, wide));
    s.assert_accepted(&out, "statement 1");
    let limit = k.limit(&own, &wide);
    assert_eq!(limit, 299);
    s.refused(limit + 1, "above R's max_body");
    for n in [1, k.floor_limit() + 1, limit] {
        for (_, body_len) in s.sent(n, "within R's max_body") {
            if let Some(len) = body_len {
                assert!(
                    len as u64 <= wide.max_body,
                    "a {len}-byte body field above 300"
                );
            }
        }
    }

    let small_frame = 200u64;
    let narrow = Caps {
        max_frame: small_frame,
        max_body: small_frame - (k.overhead + k.rk_fixed) as u64,
        chunk_payload: k
            .chunk_max
            .min(small_frame - (k.overhead + k.chunk_header) as u64),
        ..own
    };
    let (_, out) = s.feed_stmt(&k.stmt(2, narrow));
    s.assert_accepted(&out, "statement 2");
    let limit = k.limit(&own, &narrow);
    s.refused(limit + 1, "above R's lowered frame");
    for n in [1, k.floor_limit(), limit] {
        for (frame_len, body_len) in s.sent(n, "within R's lowered frame") {
            assert!(
                frame_len as u64 <= small_frame,
                "a {frame_len}-byte frame above R's stated 200"
            );
            if let Some(len) = body_len {
                assert!(len as u64 <= narrow.max_body);
            }
        }
    }
}

/// Unit `c8-replayed-statement-is-refused` (draft §7.8.5; property K2; §7.4
/// line 581). I on the fast link; the test plays R. A byte-identical replay of
/// an accepted statement, the newest or an older one, changes nothing and
/// writes nothing. The same statement resent in a new frame (equal
/// generation, identical fields) is accepted and changes nothing.
pub fn c8_replayed_statement_is_refused() {
    let mut s = Solo::new(Side::I, FAST_LINK);
    let k = K::read();
    let own = k.caps_of(&FAST_LINK);
    let first = Caps {
        max_body: 300,
        ..own
    };
    let second = Caps {
        max_body: 400,
        ..own
    };
    let (f1, out) = s.feed_stmt(&k.stmt(1, first));
    s.assert_accepted(&out, "generation 1");
    s.limit_is(k.limit(&own, &first), "after generation 1");
    let (f2, out) = s.feed_stmt(&k.stmt(2, second));
    s.assert_accepted(&out, "generation 2");
    let limit = k.limit(&own, &second);
    s.limit_is(limit, "after generation 2");

    for (frame, what) in [
        (&f2, "replay of generation 2"),
        (&f1, "replay of generation 1"),
    ] {
        let before = s.node().medium().mutations();
        let out = s.feed(frame);
        assert!(out.is_empty(), "{what}: no output at all: {out:?}");
        assert_eq!(
            s.node().medium().mutations(),
            before,
            "{what}: nothing written"
        );
        s.limit_is(limit, what);
    }

    let (_, out) = s.feed_stmt(&k.stmt(2, second));
    s.assert_accepted(&out, "generation 2 resent in a new frame");
    s.limit_is(limit, "after the resend");
}

/// Unit `c8-older-statement-is-refused` (draft §7.8.5, row K-03; property K2).
/// I on the fast link; the test plays R and delivers generation 2 before
/// generation 1 (a relay reordered them; both entries are still held, §7.5).
/// Generation 1 is K-03; generation 2 with other fields is K-03; neither
/// changes the limits. After a reboot of I an older statement is still K-03,
/// and a newer one is accepted.
pub fn c8_older_statement_is_refused() {
    let mut s = Solo::new(Side::I, FAST_LINK);
    let k = K::read();
    let own = k.caps_of(&FAST_LINK);
    let with_body = |n: u64| Caps { max_body: n, ..own };
    let early = s
        .peer
        .seal(0, 0, &k.statement_body(&k.stmt(1, with_body(300))));
    s.next = 1;
    let (_, out) = s.feed_stmt(&k.stmt(2, with_body(400)));
    s.assert_accepted(&out, "generation 2");
    let limit = k.limit(&own, &with_body(400));
    s.limit_is(limit, "after generation 2");

    let out = s.feed(&early);
    s.assert_refused_as(&out, "K03", "generation 1 after generation 2");
    s.limit_is(limit, "after the older statement");
    let (_, out) = s.feed_stmt(&k.stmt(2, with_body(350)));
    s.assert_refused_as(&out, "K03", "generation 2 with other fields");
    s.limit_is(limit, "after the conflicting statement");

    s.reboot();
    s.limit_is(limit, "after the reboot");
    let (_, out) = s.feed_stmt(&k.stmt(1, with_body(300)));
    s.assert_refused_as(&out, "K03", "generation 1 after the reboot");
    s.limit_is(limit, "after the older statement, rebooted");
    let (_, out) = s.feed_stmt(&k.stmt(3, with_body(500)));
    s.assert_accepted(&out, "generation 3 after the reboot");
    s.limit_is(k.limit(&own, &with_body(500)), "after generation 3");
}

/// Unit `c8-incompatible-version-is-explicit-error` (draft §7.8.2, row K-02;
/// R7-C8 item 2; R9). I on the fast link; the test plays R. A statement of
/// any other version, or with fragmentation bit 0 clear, is shown as K-02 and
/// delivers nothing, and I stays at the floor. Reserved bits of fragmentation
/// and features are ignored: such a statement is accepted.
pub fn c8_incompatible_version_is_explicit_error() {
    let mut s = Solo::new(Side::I, FAST_LINK);
    let k = K::read();
    let own = k.caps_of(&FAST_LINK);
    let caps = Caps {
        max_body: 300,
        ..own
    };
    let mut generation = 1;
    for version in [0x00u64, 0x02, 0xff] {
        assert_ne!(version, u64::from(k.version));
        let stmt = Stmt {
            version,
            ..k.stmt(generation, caps)
        };
        let (_, out) = s.feed_stmt(&stmt);
        s.assert_refused_as(&out, "K02", &format!("version {version:#04x}"));
        generation += 1;
    }
    for fragmentation in [0x00u64, 0xfe] {
        let stmt = k.stmt(
            generation,
            Caps {
                fragmentation,
                ..caps
            },
        );
        let (_, out) = s.feed_stmt(&stmt);
        s.assert_refused_as(&out, "K02", &format!("fragmentation {fragmentation:#04x}"));
        generation += 1;
    }
    s.limit_is(k.floor_limit(), "after five refused statements, the floor");

    let tolerant = Caps {
        fragmentation: u64::from(k.frag_chunks) | 0x02,
        features: 0xffff,
        ..caps
    };
    let (_, out) = s.feed_stmt(&k.stmt(generation, tolerant));
    s.assert_accepted(&out, "reserved fragmentation and feature bits set");
    s.limit_is(k.limit(&own, &tolerant), "after the accepted statement");
}

/// Unit `c8-statement-survives-reboot` (draft §7.8.5, §7.8.7; R7-C8 items 5
/// and 7). I on the fast link, R on Reticulum. After the exchange each side
/// keeps the other's limits across a power loss of either side, and neither
/// sends a statement again while its own is acknowledged and its profile
/// unchanged. R then boots on Meshtastic: it states generation 2, and both
/// sides follow the smaller limit.
pub fn c8_statement_survives_reboot() {
    let mut w = World::new(FAST_LINK, RETICULUM);
    let install = carriers(&w.install);
    w.carry(Side::R, install);
    w.pump();
    let fast = w.k.caps_of(&FAST_LINK);
    let ret = w.k.caps_of(&RETICULUM);
    let limit = w.k.limit(&fast, &ret);
    assert!(limit > w.k.floor_limit());
    for side in [Side::I, Side::R] {
        w.refused(side, limit + 1, "after the exchange");
        w.delivered(side, limit, "after the exchange");
    }

    let gap = w.k.gap_ms;
    for side in [Side::I, Side::R] {
        let what = format!("after a reboot of {side:?}");
        let profile = w.profiles[ix(side)];
        w.reboot(side, profile);
        for s in [Side::I, Side::R] {
            w.refused(s, limit + 1, &what);
            w.delivered(s, limit, &what);
        }
        let mark = w.sent[ix(side)].len();
        for t in [1, gap, 3 * gap, 10 * gap] {
            let frames = w.tick(side, t);
            w.carry(side.other(), frames);
        }
        assert_eq!(
            w.statements_since(side, mark),
            Vec::new(),
            "{what}: an acknowledged, unchanged statement is not sent again"
        );
    }

    let mark = w.sent[ix(Side::R)].len();
    w.reboot(Side::R, MESHTASTIC);
    w.pump();
    let mesh = w.k.caps_of(&MESHTASTIC);
    let restated = w.statements_since(Side::R, mark);
    assert!(
        !restated.is_empty(),
        "R restates after booting with a new profile"
    );
    for stmt in &restated {
        assert_eq!(stmt.generation, 2, "the restatement is generation 2");
        assert_eq!(stmt.caps, mesh, "it states the new profile");
    }
    let limit = w.k.limit(&fast, &mesh);
    for side in [Side::I, Side::R] {
        w.refused(side, limit + 1, "after R's new profile");
        w.delivered(side, limit, "after R's new profile");
    }
}

/// Unit `c8-lost-statement-is-resent` (draft §7.8.5 "Sending",
/// "Acknowledgement", §7.8.3 resend interval; R7-C8 item 5). I's statement
/// from its install and R's first statement are lost. I sends nothing before
/// the interval and resends at it: same generation and fields, a new frame.
/// R answers it (acknowledging generation 1, asking for its own); I answers
/// with `wants_ack` clear; then neither side sends another statement.
pub fn c8_lost_statement_is_resent() {
    let mut w = World::new(FAST_LINK, FAST_LINK);
    let k = K::read();
    let gap = k.gap_ms;
    let fast = k.caps_of(&FAST_LINK);
    let wants = u64::from(k.wants_ack);
    let install = carriers(&w.install);
    let first = statements(&k, w.book(Side::I), &install);
    assert_eq!(
        first.len(),
        1,
        "I's install releases one statement, after its hello"
    );
    let expect = Stmt {
        flags: wants,
        ..k.stmt(1, fast)
    };
    assert_eq!(first[0], expect, "I's first statement");
    let first_frame: Vec<u8> = install
        .iter()
        .find(|f| matches!(seen(&k, w.book(Side::I), f), Seen::Statement(_)))
        .cloned()
        .expect("statement frame");
    let hello: Vec<Vec<u8>> = install
        .into_iter()
        .filter(|f| f[0] == k.resync_code)
        .collect();
    w.carry(Side::R, hello);

    let lost = w.tick(Side::R, 1);
    let r_first = statements(&k, w.book(Side::R), &lost);
    assert_eq!(
        r_first.len(),
        1,
        "R's first tick after its promotion sends its statement"
    );
    assert_eq!(
        r_first[0], expect,
        "R's first statement (R has not heard I's)"
    );

    let early = w.tick(Side::I, gap - 1);
    assert!(
        statements(&k, w.book(Side::I), &early).is_empty(),
        "no resend before the interval"
    );
    let resent = w.tick(Side::I, gap);
    let again = statements(&k, w.book(Side::I), &resent);
    assert_eq!(again, vec![expect], "one resend at the interval, unchanged");
    let resent_frame = resent
        .iter()
        .find(|f| matches!(seen(&k, w.book(Side::I), f), Seen::Statement(_)))
        .cloned()
        .expect("resent frame");
    assert_ne!(resent_frame, first_frame, "a resend is a new frame");
    w.carry(Side::R, vec![resent_frame]);

    let answer = w.tick(Side::R, gap / 2);
    let got = statements(&k, w.book(Side::R), &answer);
    assert_eq!(
        got,
        vec![Stmt {
            flags: wants,
            ack_generation: 1,
            ..k.stmt(1, fast)
        }],
        "R answers once: acknowledges generation 1 and asks for its own"
    );
    w.carry(Side::I, answer);

    let last = w.tick(Side::I, gap + 1);
    let got = statements(&k, w.book(Side::I), &last);
    assert_eq!(
        got,
        vec![Stmt {
            ack_generation: 1,
            ..k.stmt(1, fast)
        }],
        "I answers once, wants_ack clear"
    );
    w.carry(Side::R, last);

    for (side, t) in [
        (Side::R, gap / 2 + 1),
        (Side::I, 100 * gap),
        (Side::R, 100 * gap),
    ] {
        let frames = w.tick(side, t);
        assert!(
            statements(&k, w.book(side), &frames).is_empty(),
            "{side:?} at {t} ms: no statement after both are acknowledged"
        );
        w.carry(side.other(), frames);
    }
    let limit = k.limit(&fast, &fast);
    for side in [Side::I, Side::R] {
        w.delivered(side, limit, "after the exchange");
    }
}

/// Unit `c8-oversize-frame-is-loud` (draft §7.8.5 "Receiving frames", rows
/// K-04 and K-05; R7-C8 item 6). R on Meshtastic; the test plays I. A frame
/// one byte over R's frame limit, under an entry R holds, is shown as K-04,
/// writes nothing and keeps the entry; a second one is not shown again until a
/// frame from I is accepted. An oversize frame under a tag nobody holds stays
/// silent. A frame within the limit whose body is above R's `max_body` is
/// K-05; the largest body R stated is delivered.
pub fn c8_oversize_frame_is_loud() {
    let mut s = Solo::new(Side::R, MESHTASTIC);
    let k = K::read();
    let max = MESHTASTIC.max_frame;
    let i = Side::I.fp();
    let content_for = |frame_len: usize| frame_len - k.overhead - k.app_len;

    let promote = s.forge(&k.user(b"hi"));
    let out = s.feed(&promote);
    assert_eq!(
        deliveries(&out),
        vec![b"hi".to_vec()],
        "the content of a user message"
    );

    let long = s.peer.seal(0, 1, &k.user(&body(content_for(max + 1), 1)));
    assert_eq!(long.len(), max + 1);
    let before = s.node().medium().mutations();
    let out = s.feed(&long);
    assert!(
        deliveries(&out).is_empty(),
        "an oversize frame delivers nothing"
    );
    assert_eq!(
        shown(&out, i, "K04"),
        1,
        "an oversize frame with a held tag is shown"
    );
    assert_eq!(s.node().medium().mutations(), before, "K-04 writes nothing");
    let again = s.peer.seal(0, 1, &k.user(&body(content_for(max + 7), 2)));
    let out = s.feed(&again);
    assert!(deliveries(&out).is_empty());
    assert_eq!(
        shown(&out, i, "K04"),
        0,
        "shown once until a frame is accepted"
    );
    assert_eq!(s.node().medium().mutations(), before);

    let kept = s.peer.seal(0, 1, &k.user(b"kept"));
    let out = s.feed(&kept);
    assert_eq!(
        deliveries(&out),
        vec![b"kept".to_vec()],
        "the entry an oversize frame named is kept"
    );
    let long = s.peer.seal(0, 2, &k.user(&body(content_for(max + 1), 3)));
    let out = s.feed(&long);
    assert_eq!(
        shown(&out, i, "K04"),
        1,
        "shown again after an accepted frame"
    );

    let stray = s
        .peer
        .seal(BLOCKS - 1, 0, &k.user(&body(content_for(max + 1), 4)));
    let out = s.feed(&stray);
    assert!(
        out.is_empty(),
        "an oversize frame nobody holds stays silent: {out:?}"
    );

    let wide = s.peer.seal(0, 3, &k.user(&body(content_for(max), 5)));
    assert_eq!(wide.len(), max, "a frame at R's limit");
    let out = s.feed(&wide);
    assert!(deliveries(&out).is_empty());
    assert_eq!(
        shown(&out, i, "K05"),
        1,
        "a body above R's max_body is K-05"
    );
    let out = s.feed(&wide);
    assert!(out.is_empty(), "K-05 erased the entry: {out:?}");

    let stated = k.caps_of(&MESHTASTIC).max_body as usize;
    let content = body(stated - k.app_len, 6);
    let fits = s.peer.seal(0, 4, &k.user(&content));
    let out = s.feed(&fits);
    assert_eq!(
        deliveries(&out),
        vec![content],
        "the largest stated body is delivered"
    );
}

/// Unit `c8-invalid-statement-is-refused` (draft §7.8.2 "Valid statement",
/// rows K-01, K-06, K-07). I on the fast link; the test plays R. A statement
/// of the wrong length, with a reserved flag bit, or with any field outside its
/// range is K-01; one that acknowledges a generation I never stated is K-06;
/// an unknown application type is K-07. None delivers anything or moves I off
/// the floor. A statement exactly at the floor, and then a wide one, are accepted.
pub fn c8_invalid_statement_is_refused() {
    let mut s = Solo::new(Side::I, FAST_LINK);
    let k = K::read();
    let own = k.caps_of(&FAST_LINK);
    let f = k.floor;
    let valid = k.stmt(
        1,
        Caps {
            max_body: 300,
            ..own
        },
    );
    let top_body = own.max_frame - (k.overhead + k.rk_fixed) as u64;
    let with = |caps: Caps| Stmt { caps, ..valid };
    let mut cases: Vec<(String, Vec<u8>, &str)> = Vec::new();
    let full = k.encode(&valid);
    cases.push((
        "one byte short".into(),
        k.app(k.caps_type, &full[..k.stmt_len - 1]),
        "K01",
    ));
    let mut long = full.clone();
    long.push(0);
    cases.push(("one byte long".into(), k.app(k.caps_type, &long), "K01"));
    for flags in [0x02u64, 0x80] {
        cases.push((
            format!("flags {flags:#04x}"),
            k.statement_body(&Stmt { flags, ..valid }),
            "K01",
        ));
    }
    let ranges = [
        (
            "max_frame below the floor",
            Caps {
                max_frame: f.max_frame - 1,
                max_body: f.max_body - 1,
                chunk_payload: f.chunk_payload,
                ..own
            },
        ),
        (
            "max_body below the floor",
            Caps {
                max_body: f.max_body - 1,
                ..own
            },
        ),
        (
            "max_body above max_frame - 54",
            Caps {
                max_body: top_body + 1,
                ..own
            },
        ),
        (
            "chunk_payload below the floor",
            Caps {
                chunk_payload: f.chunk_payload - 1,
                ..valid.caps
            },
        ),
        (
            "chunk_payload above §11",
            Caps {
                chunk_payload: k.chunk_max + 1,
                ..valid.caps
            },
        ),
        (
            "chunk_payload above max_frame - 27",
            Caps {
                chunk_payload: f.max_frame - (k.overhead + k.chunk_header) as u64 + 1,
                ..f
            },
        ),
    ];
    for (what, caps) in ranges {
        cases.push((what.into(), k.statement_body(&with(caps)), "K01"));
    }
    cases.push((
        "ack_generation above I's own".into(),
        k.statement_body(&Stmt {
            ack_generation: 2,
            ..valid
        }),
        "K06",
    ));
    for ty in [0x02u8, 0xff] {
        assert!(ty != k.user_type && ty != k.caps_type);
        cases.push((
            format!("application type {ty:#04x}"),
            k.app(ty, &full),
            "K07",
        ));
    }
    for (what, bytes, id) in cases {
        let frame = s.forge(&bytes);
        let out = s.feed(&frame);
        s.assert_refused_as(&out, id, &what);
    }
    s.limit_is(k.floor_limit(), "after every refused statement, the floor");

    let (_, out) = s.feed_stmt(&k.stmt(1, f));
    s.assert_accepted(&out, "a statement exactly at the floor");
    s.limit_is(k.floor_limit(), "at the floor");
    let (_, out) = s.feed_stmt(&Stmt {
        generation: 2,
        ..valid
    });
    s.assert_accepted(&out, "a wide statement");
    s.limit_is(k.limit(&own, &valid.caps), "after the wide statement");
}
