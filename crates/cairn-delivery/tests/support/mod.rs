//! Fixtures shared by the integration tests of `cairn-delivery`: I's node
//! with one Paired session to R, on a deterministic test source.
#![allow(dead_code)]

use cairn_core::node::{InstallStatus, Node, NodeConfig, Output};
use cairn_core::{FullSeed, Role, MESHTASTIC};
use cairn_delivery::Outbox;
use cairn_primitives::{x25519, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;

pub struct SeqEntropy {
    pub next: u128,
}

impl Entropy for SeqEntropy {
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

pub type N = Node<MemMedium, SeqEntropy>;
pub type O = Outbox<MemMedium>;

pub const FP_I: [u8; 32] = [0x51; 32];
pub const FP_R: [u8; 32] = [0x52; 32];

pub fn seed() -> FullSeed {
    seed_of(Role::I)
}

/// The seed of `role`'s side of the one pairing.
pub fn seed_of(role: Role) -> FullSeed {
    let x0 = SecretBytes::new([0x6b; 32]);
    let x0_public = x25519::public_key(&x0);
    FullSeed {
        role,
        s0: SecretBytes::new([0x5a; 32]),
        th: [0x11; 32],
        fp_i: FP_I,
        fp_r: FP_R,
        x0_public,
        x0_secret: (role == Role::R).then_some(x0),
        b_init: SecretBytes::new([0x7c; 32]),
    }
}

/// I's node with one Paired session to R, the capability exchange done
/// (R7-C8, design note `u5_capabilities_design.md` section 13 category 2): a
/// real R takes I's hello, then I's statement, R's answer and I's answer are
/// carried by three ticks, and R is dropped. Nothing is owed afterwards.
pub fn node() -> N {
    let (mut i, _) = N::boot(
        MemMedium::new(8, 32),
        SeqEntropy { next: 1 },
        NodeConfig::new(MESHTASTIC),
    )
    .unwrap();
    let (mut r, _) = N::boot(
        MemMedium::new(8, 32),
        SeqEntropy { next: 1 << 40 },
        NodeConfig::new(MESHTASTIC),
    )
    .unwrap();
    let hello = i.install_session(seed(), InstallStatus::Paired).unwrap();
    r.install_session(seed_of(Role::R), InstallStatus::Pending)
        .unwrap();
    carry(&hello, &mut r);
    exchange(&mut i, &mut r);
    i
}

/// R7-C8: I's statement, R's answer and I's answer, each released by a tick
/// at 0 and carried to the other side; asserts the gate open at both ends
/// and nothing owed at I afterwards.
pub fn exchange(i: &mut N, r: &mut N) {
    for i_ticks in [true, false, true] {
        if i_ticks {
            let out = i.tick(0);
            carry(&out, r);
        } else {
            let out = r.tick(0);
            carry(&out, i);
        }
    }
    assert!(
        i.max_user_body(&FP_R).is_some() && r.max_user_body(&FP_I).is_some(),
        "the capability exchange opened the gate at both ends"
    );
    assert!(i.tick(0).is_empty(), "nothing owed at I after the exchange");
}

/// Every carrier frame of `outputs`, fed to `to`.
pub fn carry(outputs: &[Output], to: &mut N) {
    for output in outputs {
        if let Output::Carrier { frame, .. } = output {
            let _ = to.on_carrier(frame);
        }
    }
}
