//! Driving the two pairing machines in memory with known entropy.

use std::sync::OnceLock;

use cairn_core::controller::{ControllerMsg, Mode, PairResult, PairStart};
use cairn_core::pairing::{
    Initiator, NewSession, PairContext, PairEffect, PairEvent, PairFailure, Responder,
};
use cairn_core::{FailureId, Fingerprint};
use cairn_primitives::{xwing, SecretBytes};

use super::{device, Device};

/// One side's node: its device, its session table summary and known-bad list.
pub struct Node {
    pub dev: Device,
    pub sessions_held: usize,
    pub holds: Vec<Fingerprint>,
    pub known_bad: Vec<[u8; xwing::PK_LEN]>,
}

impl Node {
    pub fn new(seed: u64) -> Node {
        Node {
            dev: device(seed),
            sessions_held: 0,
            holds: Vec::new(),
            known_bad: Vec::new(),
        }
    }

    /// Calls `f` with this node's pairing context.
    pub fn with<T>(&self, f: impl FnOnce(&PairContext<'_>) -> T) -> T {
        let holds = |fp: &Fingerprint| self.holds.contains(fp);
        let ctx = PairContext {
            own_cert: &self.dev.cert,
            own_static: &self.dev.dk,
            sessions_held: self.sessions_held,
            holds_session_with: &holds,
            known_bad: &self.known_bad,
        };
        f(&ctx)
    }

    pub fn fp(&self) -> Fingerprint {
        cairn_core::cert::device_fingerprint(&self.dev.cert[..cairn_core::cert::CARD_LEN])
    }
}

pub const I_SEED: u64 = 1001;
pub const R_SEED: u64 = 2002;
pub const OS: [u8; 32] = [0x5C; 32];
pub const I_PHONE_ENTROPY: [u8; 32] = [0x11; 32];
pub const I_NODE_ENTROPY: [u8; 32] = [0x22; 32];
pub const R_PHONE_ENTROPY: [u8; 32] = [0x33; 32];
pub const R_NODE_ENTROPY: [u8; 32] = [0x44; 32];

pub fn os_for(mode: Mode) -> [u8; 32] {
    match mode {
        Mode::Optical => OS,
        Mode::Sas => [0; 32],
    }
}

pub fn start(mode: Mode, phone: [u8; 32], node: Option<[u8; 32]>) -> PairEvent<'static> {
    PairEvent::Start {
        start: PairStart {
            mode,
            os: SecretBytes::new(os_for(mode)),
            phone_entropy: SecretBytes::new(phone),
        },
        node_entropy: node.map(SecretBytes::new),
    }
}

pub fn i_start(mode: Mode) -> PairEvent<'static> {
    start(mode, I_PHONE_ENTROPY, Some(I_NODE_ENTROPY))
}

pub fn r_start(mode: Mode) -> PairEvent<'static> {
    start(mode, R_PHONE_ENTROPY, Some(R_NODE_ENTROPY))
}

/// The four flights of an honest run, and what each side ended with.
pub struct Honest {
    pub f1: Vec<u8>,
    pub f2: Vec<u8>,
    pub f3: Vec<u8>,
    pub f4: Vec<u8>,
    pub i_sas: Option<u32>,
    pub r_sas: Option<u32>,
    pub i_session: NewSession,
    pub r_session: NewSession,
}

pub fn sent_flight(effects: &[PairEffect]) -> Option<Vec<u8>> {
    effects.iter().find_map(|e| match e {
        PairEffect::SendFlight(f) => Some(f.clone()),
        _ => None,
    })
}

pub fn sas_shown(effects: &[PairEffect]) -> Option<u32> {
    effects.iter().find_map(|e| match e {
        PairEffect::ToPhone(ControllerMsg::SasShow(v)) => Some(*v),
        _ => None,
    })
}

pub fn take_session(effects: Vec<PairEffect>) -> Option<NewSession> {
    effects.into_iter().find_map(|e| match e {
        PairEffect::SavePending(s) | PairEffect::SavePaired(s) => Some(s),
        _ => None,
    })
}

/// A short description of each effect, for comparing with the tables.
pub fn describe(effects: &[PairEffect]) -> Vec<String> {
    effects
        .iter()
        .map(|e| match e {
            PairEffect::SendFlight(f) => {
                format!("SendFlight({:#04x})", f.first().copied().unwrap_or(0))
            }
            PairEffect::ToPhone(m) => match m {
                ControllerMsg::PeerCert(_) => "ToPhone(PeerCert)".into(),
                ControllerMsg::SasShow(_) => "ToPhone(SasShow)".into(),
                ControllerMsg::Result(PairResult::Failed) => "ToPhone(Failed)".into(),
                ControllerMsg::Result(PairResult::Pending) => "ToPhone(Pending)".into(),
                ControllerMsg::Result(PairResult::Paired) => "ToPhone(Paired)".into(),
                other => format!("ToPhone({:#04x})", other.msg_type()),
            },
            PairEffect::SavePending(_) => "SavePending".into(),
            PairEffect::SavePaired(_) => "SavePaired".into(),
            PairEffect::EraseOldSession(_) => "EraseOldSession".into(),
            PairEffect::SendHello => "SendHello".into(),
            PairEffect::Reject => "Reject".into(),
            PairEffect::Fail(PairFailure::Row(id)) => format!("Fail({})", id.as_str()),
            PairEffect::Fail(f) => format!("Fail({f:?})"),
        })
        .collect()
}

pub fn failed(id: FailureId) -> Vec<String> {
    vec!["ToPhone(Failed)".into(), format!("Fail({})", id.as_str())]
}

pub fn failed_with(f: PairFailure) -> Vec<String> {
    vec!["ToPhone(Failed)".into(), format!("Fail({f:?})")]
}

pub fn reject() -> Vec<String> {
    vec!["Reject".into()]
}

/// Runs an honest pairing between fresh nodes `i` and `r`, asserting each step.
pub fn run_honest(mode: Mode, i: &Node, r: &Node) -> Honest {
    let mut im = Initiator::new();
    let mut rm = Responder::new();
    let e = i.with(|c| im.on_event(i_start(mode), c));
    assert_eq!(describe(&e), ["SendFlight(0x11)"]);
    let f1 = sent_flight(&e).unwrap();
    assert_eq!(im.state_name(), "WaitF2");
    let e = r.with(|c| rm.on_event(r_start(mode), c));
    assert!(e.is_empty(), "{:?}", describe(&e));
    assert_eq!(rm.state_name(), "WaitF1");
    let e = r.with(|c| rm.on_event(PairEvent::Flight(&f1), c));
    assert_eq!(describe(&e), ["ToPhone(PeerCert)"]);
    assert_eq!(rm.state_name(), "WaitPeer");
    let e = r.with(|c| rm.on_event(PairEvent::PeerOk { replace: false }, c));
    assert_eq!(describe(&e), ["SendFlight(0x12)"]);
    let f2 = sent_flight(&e).unwrap();
    assert_eq!(rm.state_name(), "WaitF3");
    let e = i.with(|c| im.on_event(PairEvent::Flight(&f2), c));
    assert_eq!(describe(&e), ["ToPhone(PeerCert)"]);
    assert_eq!(im.state_name(), "WaitPeer");
    let e = i.with(|c| im.on_event(PairEvent::PeerOk { replace: false }, c));
    let f3 = sent_flight(&e).unwrap();
    let i_sas = sas_shown(&e);
    match mode {
        Mode::Optical => {
            assert_eq!(describe(&e), ["SendFlight(0x13)"]);
            assert_eq!(im.state_name(), "WaitF4");
        }
        Mode::Sas => {
            assert_eq!(describe(&e), ["SendFlight(0x13)", "ToPhone(SasShow)"]);
            assert_eq!(im.state_name(), "WaitSas");
        }
    }
    let e = r.with(|c| rm.on_event(PairEvent::Flight(&f3), c));
    let (r_sas, pending) = match mode {
        Mode::Optical => {
            assert_eq!(describe(&e), ["SavePending"]);
            (None, e)
        }
        Mode::Sas => {
            assert_eq!(describe(&e), ["ToPhone(SasShow)"]);
            assert_eq!(rm.state_name(), "WaitSas");
            let shown = sas_shown(&e);
            let e = r.with(|c| rm.on_event(PairEvent::SasOk, c));
            assert_eq!(describe(&e), ["SavePending"]);
            (shown, e)
        }
    };
    assert_eq!(rm.state_name(), "Committing");
    let r_session = take_session(pending).unwrap();
    let e = r.with(|c| rm.on_event(PairEvent::CommitOk, c));
    assert_eq!(describe(&e), ["SendFlight(0x14)", "ToPhone(Pending)"]);
    let f4 = sent_flight(&e).unwrap();
    assert_eq!(rm.state_name(), "Done");
    if mode == Mode::Sas {
        let e = i.with(|c| im.on_event(PairEvent::SasOk, c));
        assert!(e.is_empty());
        assert_eq!(im.state_name(), "WaitF4");
    }
    let e = i.with(|c| im.on_event(PairEvent::Flight(&f4), c));
    assert_eq!(describe(&e), ["SavePaired", "ToPhone(Paired)", "SendHello"]);
    assert_eq!(im.state_name(), "Done");
    let i_session = take_session(e).unwrap();
    assert!(!im.holds_secret_material());
    assert!(!rm.holds_secret_material());
    Honest {
        f1,
        f2,
        f3,
        f4,
        i_sas,
        r_sas,
        i_session,
        r_session,
    }
}

/// The default pair of nodes.
pub fn nodes() -> (Node, Node) {
    (Node::new(I_SEED), Node::new(R_SEED))
}

/// Recorded flights of the honest run between the default nodes (deterministic).
pub fn honest(mode: Mode) -> &'static Honest {
    static OPTICAL: OnceLock<Honest> = OnceLock::new();
    static SAS: OnceLock<Honest> = OnceLock::new();
    let cell = match mode {
        Mode::Optical => &OPTICAL,
        Mode::Sas => &SAS,
    };
    cell.get_or_init(|| {
        let (i, r) = nodes();
        run_honest(mode, &i, &r)
    })
}

/// Initiator states reachable with the recorded flights.
pub fn initiator_at(mode: Mode, state: &str, i: &Node) -> Initiator {
    let h = honest(mode);
    let mut m = Initiator::new();
    let steps: &[&str] = match state {
        "Idle" => &[],
        "WaitF2" => &["start"],
        "WaitPeer" => &["start", "f2"],
        "WaitSas" | "WaitF4" => &["start", "f2", "peer"],
        "Done" => &["start", "f2", "peer", "sas", "f4"],
        "Failed" => &["start", "cancel"],
        _ => panic!("unknown state {state}"),
    };
    for step in steps {
        let _ = i.with(|c| match *step {
            "start" => m.on_event(i_start(mode), c),
            "f2" => m.on_event(PairEvent::Flight(&h.f2), c),
            "peer" => m.on_event(PairEvent::PeerOk { replace: false }, c),
            "sas" if mode == Mode::Sas => m.on_event(PairEvent::SasOk, c),
            "sas" => Vec::new(),
            "f4" => m.on_event(PairEvent::Flight(&h.f4), c),
            "cancel" => m.on_event(PairEvent::Cancel, c),
            _ => unreachable!(),
        });
    }
    if state == "WaitF4" && mode == Mode::Sas {
        let _ = i.with(|c| m.on_event(PairEvent::SasOk, c));
    }
    assert_eq!(m.state_name(), state, "drive initiator to {state}");
    m
}

/// Responder states reachable with the recorded flights.
pub fn responder_at(mode: Mode, state: &str, r: &Node) -> Responder {
    let h = honest(mode);
    let mut m = Responder::new();
    let steps: &[&str] = match state {
        "Idle" => &[],
        "WaitF1" => &["start"],
        "WaitPeer" => &["start", "f1"],
        "WaitF3" => &["start", "f1", "peer"],
        "WaitSas" => &["start", "f1", "peer", "f3"],
        "Committing" => &["start", "f1", "peer", "f3", "sas"],
        "Done" => &["start", "f1", "peer", "f3", "sas", "commit"],
        "Failed" => &["start", "cancel"],
        _ => panic!("unknown state {state}"),
    };
    for step in steps {
        let _ = r.with(|c| match *step {
            "start" => m.on_event(r_start(mode), c),
            "f1" => m.on_event(PairEvent::Flight(&h.f1), c),
            "peer" => m.on_event(PairEvent::PeerOk { replace: false }, c),
            "f3" => m.on_event(PairEvent::Flight(&h.f3), c),
            "sas" if mode == Mode::Sas => m.on_event(PairEvent::SasOk, c),
            "sas" => Vec::new(),
            "commit" => m.on_event(PairEvent::CommitOk, c),
            "cancel" => m.on_event(PairEvent::Cancel, c),
            _ => unreachable!(),
        });
    }
    assert_eq!(m.state_name(), state, "drive responder to {state}");
    m
}
