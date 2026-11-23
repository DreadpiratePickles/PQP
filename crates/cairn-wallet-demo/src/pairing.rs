//! Simulated pairing of two Cairn nodes, the way `cairn-sim` and
//! `cairn-accept` do it: a test phone (`cairn_sim::phone::Phone`) stands in
//! for each device's phone app, issues its certificate, and the two nodes pair
//! in optical mode over an in-memory pairing link.
//!
//! Everything is seeded, so two processes that call [`pair_devices`] get the
//! same two nodes in the same paired state. That is how `wallet-demo` and
//! `signer-demo` (two separate processes) share a session without a real
//! pairing ceremony. Every key here is a test key from a fixed seed.

use std::collections::VecDeque;

use cairn_core::controller::{ControllerMsg, Mode, PairResult};
use cairn_core::node::{Node, NodeConfig, Output};
use cairn_core::{Fingerprint, Role, MESHTASTIC};
use cairn_primitives::{Entropy, PrimError};
use cairn_sim::phone::Phone;
use cairn_store::mem::MemMedium;
use cairn_store::SessionStatus;
use rand_chacha::rand_core::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;

const ISSUED_AT: u64 = 1_000;
const NOT_AFTER: u64 = 4_000_000_000;
const PHONE_NOW: u64 = 2_000_000;
/// The optical secret both test phones share.
const OPTICAL_SECRET: [u8; 32] = [0x5C; 32];
/// Seed of everything in the demo's simulated pairing (a label, not a secret).
pub const DEMO_SEED: u64 = 0x57_414C_4C45_5444;

/// Test entropy: a seeded ChaCha8 stream. Not for real keys.
pub struct SeededEntropy(ChaCha8Rng);

impl Entropy for SeededEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.0.fill_bytes(out);
        Ok(())
    }
}

pub type DemoNode = Node<MemMedium, SeededEntropy>;

/// Two paired nodes: the wallet is role I, the signer role R.
pub struct Devices {
    pub wallet: DemoNode,
    pub signer: DemoNode,
    pub wallet_fp: Fingerprint,
    pub signer_fp: Fingerprint,
}

fn controller_msgs(outputs: &[Output]) -> Vec<Vec<u8>> {
    outputs
        .iter()
        .filter_map(|o| match o {
            Output::Controller(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

fn results(outputs: &[Output]) -> Vec<PairResult> {
    controller_msgs(outputs)
        .iter()
        .filter_map(|m| match ControllerMsg::parse_from_node(m) {
            Ok(ControllerMsg::Result(r)) => Some(r),
            _ => None,
        })
        .collect()
}

fn boot(seed: u64) -> Result<DemoNode, String> {
    let entropy = SeededEntropy(ChaCha8Rng::seed_from_u64(seed));
    DemoNode::boot(MemMedium::new(8, 32), entropy, NodeConfig::new(MESHTASTIC))
        .map(|(n, _)| n)
        .map_err(|e| format!("boot: {e:?}"))
}

fn provision(node: &mut DemoNode, phone: &mut Phone) -> Result<(), String> {
    let report = node
        .key_report()
        .map_err(|e| format!("key report: {e:?}"))?;
    let msgs = controller_msgs(&report);
    let [msg] = msgs.as_slice() else {
        return Err("key report: not exactly one message".into());
    };
    let install = phone
        .on_key_report(msg, ISSUED_AT, NOT_AFTER)
        .ok_or("the test phone refused the KEY_REPORT")?;
    let out = node.on_controller(&install);
    if out.iter().any(|o| matches!(o, Output::Status { .. })) {
        return Err(format!("CERT_INSTALL refused: {out:?}"));
    }
    node.fingerprint()
        .map(|_| ())
        .ok_or_else(|| "no fingerprint after CERT_INSTALL".into())
}

enum Ev {
    Link(usize, Vec<u8>),
    Ctl(usize, Vec<u8>),
}

fn run_pairing(nodes: &mut [DemoNode; 2], phones: &mut [Phone; 2]) -> Result<(), String> {
    nodes[0].set_pairing_role(Role::I);
    nodes[1].set_pairing_role(Role::R);
    let mut got: [Vec<PairResult>; 2] = [Vec::new(), Vec::new()];
    let mut queue = VecDeque::new();
    let (start_r, _) = phones[1].pair_start(Mode::Optical.byte(), &OPTICAL_SECRET);
    let (start_i, _) = phones[0].pair_start(Mode::Optical.byte(), &OPTICAL_SECRET);
    queue.push_back(Ev::Ctl(1, start_r));
    queue.push_back(Ev::Ctl(0, start_i));
    let mut steps = 0u32;
    while let Some(ev) = queue.pop_front() {
        steps += 1;
        if steps > 10_000 {
            return Err("pairing did not settle".into());
        }
        let (to, out) = match ev {
            Ev::Link(to, bytes) => (to, nodes[to].on_pairing_link(&bytes)),
            Ev::Ctl(to, bytes) => (to, nodes[to].on_controller(&bytes)),
        };
        got[to].extend(results(&out));
        for o in &out {
            match o {
                Output::PairingLink(b) => queue.push_back(Ev::Link(1 - to, b.clone())),
                Output::Controller(m) => match ControllerMsg::parse_from_node(m) {
                    Ok(ControllerMsg::PeerCert(cert)) => {
                        let v = phones[to].peer_verdict(&cert[..], PHONE_NOW, false);
                        queue.push_back(Ev::Ctl(to, v));
                    }
                    Ok(_) => {}
                    Err(e) => return Err(format!("bad controller message: {e:?}")),
                },
                _ => {}
            }
        }
    }
    if got.iter().any(|g| g.contains(&PairResult::Failed)) {
        return Err(format!("pairing failed (I {:?}, R {:?})", got[0], got[1]));
    }
    Ok(())
}

/// Boot, provision and pair the wallet and signer nodes, deterministically.
///
/// # Errors
/// A description of the step that failed.
pub fn pair_devices() -> Result<Devices, String> {
    let wallet = boot(DEMO_SEED ^ 1)?;
    let signer = boot(DEMO_SEED ^ 2)?;
    let mut nodes = [wallet, signer];
    let mut phones = [
        Phone::from_seed(DEMO_SEED ^ 0x5048_4F4E_4549),
        Phone::from_seed(DEMO_SEED ^ 0x5048_4F4E_4552),
    ];
    for side in 0..2 {
        provision(&mut nodes[side], &mut phones[side])?;
    }
    run_pairing(&mut nodes, &mut phones)?;
    let (Some(wallet_fp), Some(signer_fp)) = (nodes[0].fingerprint(), nodes[1].fingerprint())
    else {
        return Err("a node lost its fingerprint".into());
    };
    let paired = |n: &DemoNode, peer| n.sessions() == vec![(peer, SessionStatus::Paired)];
    if !paired(&nodes[0], signer_fp) || !paired(&nodes[1], wallet_fp) {
        return Err("the nodes are not both Paired".into());
    }
    let [wallet, signer] = nodes;
    Ok(Devices {
        wallet,
        signer,
        wallet_fp,
        signer_fp,
    })
}
