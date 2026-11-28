#![forbid(unsafe_code)]
//! The C8 API target (oracle round 2, finding C8O-5 of
//! `stages/03_verify/output/c8_oracle_review.md`): the public API of design
//! section 10 (`stages/00_design/output/u5_capabilities_design.md`) that the
//! checklist target `c8.rs` cannot name, because it must compile before the
//! build (the exchange gate's K-09 included). This target does not compile
//! until the API exists; it is not a
//! checklist target and not in `make verify`. The slice review of the C8
//! build runs it:
//! `cargo test --manifest-path conformance/Cargo.toml --locked --test c8_api`.
//!
//! Numbers come from the v0.4 draft (`docs/spec-drafts/v0.4/capabilities.md`)
//! and the frozen §7.1, read with `cairn_conformance::spec`, never from the
//! code under test. Seeds are arbitrary test bytes, not vectors.

use cairn_conformance::spec::{self, Spec};
use cairn_core::caps::{
    self, decode_statement, encode_statement, limits, Capabilities, CapsFailure, Statement,
};
use cairn_core::node::{InstallStatus, Node, NodeConfig, Output};
use cairn_core::{
    Fingerprint, FullSeed, Profile, Role, FAST_LINK, MESHCORE, MESHTASTIC, RETICULUM,
};
use cairn_primitives::{x25519, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;

const DRAFT: &str = include_str!("../../docs/spec-drafts/v0.4/capabilities.md");

fn draft() -> Spec<'static> {
    Spec::parse(DRAFT)
}

fn constant(name: &str) -> String {
    let rows = draft().table_after("§7.8.3");
    let hits: Vec<_> = rows.iter().filter(|row| row.cells[0] == name).collect();
    assert_eq!(hits.len(), 1, "draft §7.8.3 has one row {name:?}");
    hits[0].cells[1].clone()
}

fn number(cell: &str) -> u64 {
    let digits: String = cell.chars().take_while(char::is_ascii_digit).collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("{cell:?}: a number"))
}

fn hex(cell: &str) -> u8 {
    let digits = cell.strip_prefix("0x").expect("0x");
    u8::from_str_radix(&digits[..2], 16).expect("hex")
}

/// §7.1 "Frame: message" plus "Frame: DATA_RK plaintext": 21 + 33.
fn fixed() -> usize {
    spec::frame_total("message") + spec::frame_total("DATA_RK plaintext")
}

fn floor() -> Capabilities {
    Capabilities {
        max_frame: number(&constant("Floor max_frame")) as u16,
        max_body: number(&constant("Floor max_body")) as u16,
        chunk_payload: number(&constant("Floor chunk_payload")) as u8,
        fragmentation: hex(&constant("Fragmentation, reassembles §11 objects")),
        features: 0,
    }
}

/// Draft §7.8.2 "What a side states".
fn stated(profile: &Profile) -> Capabilities {
    Capabilities {
        max_frame: profile.max_frame as u16,
        max_body: (profile.max_frame - fixed()) as u16,
        chunk_payload: profile.chunk_payload as u8,
        fragmentation: hex(&constant("Fragmentation, reassembles §11 objects")),
        features: 0,
    }
}

/// Draft §7.8.4, with the application type byte of §7.8.1.
fn user_limit(own: &Capabilities, peer: &Capabilities) -> usize {
    let frame = usize::from(own.max_frame.min(peer.max_frame));
    (frame - fixed()).min(usize::from(peer.max_body)) - draft().frame_total("application message")
}

#[test]
fn c8_api_constants_follow_the_draft() {
    let d = draft();
    let types = d.table_after("Application types");
    let code = |name: &str| {
        hex(&types
            .iter()
            .find(|row| row.cells[1] == name)
            .expect("type")
            .cells[0])
    };
    assert_eq!(caps::APP_USER, code("user message"));
    assert_eq!(caps::APP_CAPS, code("capability statement"));
    assert_eq!(caps::STATEMENT_VERSION, hex(&constant("Statement version")));
    assert_eq!(caps::STATEMENT_LEN, d.frame_total("capability statement"));
    assert_eq!(caps::FLAG_WANTS_ACK, hex(&constant("Flag wants_ack")));
    assert_eq!(
        caps::FRAG_CHUNKS,
        hex(&constant("Fragmentation, reassembles §11 objects"))
    );
    let ids: Vec<String> = d
        .table_after("§7.8.6")
        .iter()
        .map(|row| row.cells[0].clone())
        .collect();
    let all: Vec<String> = CapsFailure::all()
        .iter()
        .map(|f| f.as_str().to_string())
        .collect();
    assert_eq!(all, ids, "CapsFailure::all() is the draft's §7.8.6 rows");
}

#[test]
fn c8_api_capabilities_floor_and_limits() {
    assert_eq!(Capabilities::floor(), floor(), "the fixed floor of §7.8.3");
    assert_eq!(
        Capabilities::of(&MESHCORE),
        floor(),
        "MeshCore states the floor"
    );
    for profile in [FAST_LINK, MESHTASTIC, MESHCORE, RETICULUM] {
        let own = Capabilities::of(&profile);
        assert_eq!(own, stated(&profile), "{profile:?}");
        let before = limits(&own, None);
        assert_eq!(before.max_user_body, user_limit(&own, &floor()));
        assert_eq!(
            before.max_frame,
            usize::from(own.max_frame.min(floor().max_frame))
        );
        for peer_profile in [FAST_LINK, MESHTASTIC, RETICULUM] {
            let peer = Capabilities::of(&peer_profile);
            let after = limits(&own, Some(&peer));
            assert_eq!(after.max_user_body, user_limit(&own, &peer));
            assert_eq!(
                after.chunk_payload,
                usize::from(own.chunk_payload.min(peer.chunk_payload))
                    .min(after.max_frame - spec::frame_total("message") - 6)
            );
        }
    }
}

#[test]
fn c8_api_statement_codec() {
    let s = Statement {
        version: caps::STATEMENT_VERSION,
        wants_ack: true,
        generation: 0x0102_0304,
        ack_generation: 7,
        caps: Capabilities::of(&RETICULUM),
    };
    let bytes = encode_statement(&s);
    let mut expect = vec![
        caps::STATEMENT_VERSION,
        caps::FLAG_WANTS_ACK,
        1,
        2,
        3,
        4,
        0,
        0,
        0,
        7,
    ];
    let c = Capabilities::of(&RETICULUM);
    expect.extend_from_slice(&c.max_frame.to_be_bytes());
    expect.extend_from_slice(&c.max_body.to_be_bytes());
    expect.push(c.chunk_payload);
    expect.push(c.fragmentation);
    expect.extend_from_slice(&c.features.to_be_bytes());
    assert_eq!(bytes.to_vec(), expect, "draft field order, big-endian");
    assert_eq!(decode_statement(&bytes), Ok(s));
    assert_eq!(decode_statement(&[]), Err(CapsFailure::K01), "empty");
    let mut v2 = bytes.to_vec();
    v2[0] = 2;
    v2.push(0);
    assert_eq!(
        decode_statement(&v2),
        Err(CapsFailure::K02),
        "version first"
    );
    let mut zero = bytes;
    zero[2..6].copy_from_slice(&[0; 4]);
    assert_eq!(
        decode_statement(&zero),
        Err(CapsFailure::K01),
        "generation 0"
    );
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

fn fp(n: u8) -> Fingerprint {
    let mut out = [0x44; 32];
    out[0] = n;
    out
}

fn seed(role: Role) -> FullSeed {
    let mut s0 = [0x5a; 32];
    s0[0] = 1;
    s0[1] = 2;
    let mut x0 = [0x6b; 32];
    x0[1] = 1;
    x0[2] = 2;
    let x0 = SecretBytes::new(x0);
    FullSeed {
        role,
        s0: SecretBytes::new(s0),
        th: [0x11; 32],
        fp_i: fp(1),
        fp_r: fp(2),
        x0_public: x25519::public_key(&x0),
        x0_secret: (role == Role::R).then_some(x0),
        b_init: SecretBytes::new([0x7c; 32]),
    }
}

fn node(profile: Profile, role: Role, gap: Option<u64>) -> (N, Vec<Output>) {
    let mut config = NodeConfig::new(profile);
    config.boot_resync_gap_ms = 1_000;
    if let Some(gap) = gap {
        config.caps_resend_gap_ms = gap;
    }
    let (mut n, _) = N::boot(MemMedium::new(4, 16), Seq { next: 7 }, config).expect("boot");
    let status = match role {
        Role::I => InstallStatus::Paired,
        Role::R => InstallStatus::Pending,
    };
    let out = n.install_session(seed(role), status).expect("install");
    (n, out)
}

fn carriers(out: &[Output]) -> Vec<Vec<u8>> {
    out.iter()
        .filter_map(|o| match o {
            Output::Carrier { frame, .. } => Some(frame.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn c8_api_node_views() {
    let (mut i, hello) = node(FAST_LINK, Role::I, None);
    let (mut r, _) = node(MESHTASTIC, Role::R, None);
    assert!(i.capabilities(&fp(9)).is_none(), "no session, no view");
    assert!(i.max_user_body(&fp(9)).is_none());
    let view = i.capabilities(&fp(2)).expect("a view of R");
    assert_eq!(view.own_generation, 1);
    assert_eq!(view.own, Capabilities::of(&FAST_LINK));
    assert_eq!(view.peer, None, "no statement from R yet");
    assert_eq!(view.acked, 0);
    assert_eq!(view.oversize_frames, 0);
    assert_eq!(view.limits, limits(&view.own, None));
    assert_eq!(
        i.max_user_body(&fp(2)),
        None,
        "no user body before the exchange (K-09)"
    );
    for frame in carriers(&hello) {
        r.on_carrier(&frame);
    }
    for frame in carriers(&i.tick(1)) {
        r.on_carrier(&frame);
    }
    for frame in carriers(&r.tick(1)) {
        i.on_carrier(&frame);
    }
    let view = i.capabilities(&fp(2)).expect("a view of R");
    assert_eq!(view.peer, Some((1, Capabilities::of(&MESHTASTIC))));
    assert_eq!(
        i.max_user_body(&fp(2)),
        Some(user_limit(
            &Capabilities::of(&FAST_LINK),
            &Capabilities::of(&MESHTASTIC)
        )),
        "R's stated limits"
    );

    // K-04 is counted: a genuine frame of I padded past R's max_frame keeps its tag.
    let out = i.send(&fp(2), b"padded").expect("send");
    let frame = carriers(&out).remove(0);
    let mut long = frame.clone();
    long.resize(MESHTASTIC.max_frame + 1, 0);
    r.on_carrier(&long);
    assert_eq!(
        r.capabilities(&fp(1)).expect("a view of I").oversize_frames,
        1,
        "K-04 counted"
    );
    r.on_carrier(&frame);
}

#[test]
fn c8_api_resend_gap_is_configured() {
    let gap = number(&constant("Statement resend interval"));
    assert_eq!(NodeConfig::new(FAST_LINK).caps_resend_gap_ms, gap);
    let (mut i, _) = node(FAST_LINK, Role::I, Some(5_000));
    assert_eq!(carriers(&i.tick(1)).len(), 1, "the first statement");
    assert!(carriers(&i.tick(5_000)).is_empty(), "not before 5000 ms");
    assert_eq!(
        carriers(&i.tick(5_001)).len(),
        1,
        "resent at the configured gap"
    );
}
