//! Random bytes into `Node::on_controller` and `Node::on_pairing_link` never
//! panic (R9), idle, during a pairing and after Done. Seeded, a few thousand
//! inputs.
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use cairn_core::controller::{body_len, Mode};
use cairn_core::Role;
use wiring_support::*;

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}

/// A controller message: random bytes, or a known type with a body of the
/// listed length and random contents, so that the parser's later checks run.
fn controller_input(rng: &mut XorShift) -> Vec<u8> {
    if rng.below(2) == 0 {
        let len = rng.below(80) as usize;
        return rng.bytes(len);
    }
    let kind = 1 + rng.below(10) as u8;
    let len = body_len(kind).map_or(rng.below(8) as usize, |(len, _)| len);
    let mut out = vec![kind];
    out.extend(rng.bytes(len));
    if kind == 0x03 && rng.below(2) == 0 {
        out[1] = 0x01;
        out[2] = 1 + rng.below(2) as u8;
    }
    out
}

/// Pairing-link input: random bytes, a §6.2 header with a flight length, or
/// a §12 header.
fn link_input(rng: &mut XorShift) -> Vec<u8> {
    let len = rng.below(64) as usize;
    let mut out = match rng.below(3) {
        0 => Vec::new(),
        1 => {
            let lens = [30993u32, 32224, 1185, 33];
            lens[rng.below(4) as usize].to_be_bytes().to_vec()
        }
        _ => (rng.below(300) as u16).to_be_bytes().to_vec(),
    };
    out.extend(rng.bytes(len));
    out
}

fn hammer(node: &mut N, rng: &mut XorShift, rounds: usize) {
    for _ in 0..rounds {
        if rng.below(2) == 0 {
            let input = controller_input(rng);
            let _ = node.on_controller(&input);
        } else {
            let input = link_input(rng);
            let _ = node.on_pairing_link(&input);
        }
    }
}

#[test]
fn random_bytes_into_an_idle_node_never_panic() {
    let mut rng = XorShift(0x5eed_0001);
    for role in [Role::I, Role::R] {
        let mut side = provisioned(31, 1_000);
        side.node.set_pairing_role(role);
        hammer(&mut side.node, &mut rng, 1_500);
    }
    // An unprovisioned node too.
    let mut node = boot(medium(), 2_000);
    hammer(&mut node, &mut rng, 500);
}

#[test]
fn random_bytes_during_and_after_a_pairing_never_panic() {
    let mut rng = XorShift(0x5eed_0002);
    // During: R waits for flight 1, I for flight 2.
    for role in [Role::R, Role::I] {
        let mut side = provisioned(32, 3_000);
        for _ in 0..20 {
            side.node.set_pairing_role(role);
            let (start, _) = side.phone.pair_start(0x01, &OS);
            let _ = side.node.on_controller(&start);
            hammer(&mut side.node, &mut rng, 50);
        }
    }
    // After Done: the §12 framing is in force on both nodes.
    let (mut i, mut r) = (provisioned(33, 4_000), provisioned(34, 5_000));
    pair(&mut i, &mut r, Mode::Optical, &mut pass);
    hammer(&mut i.node, &mut rng, 500);
    hammer(&mut r.node, &mut rng, 500);
    exchange(&mut i, &mut r, 2, "still works");
}
