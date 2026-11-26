//! Fixtures shared by the integration tests of `cairn-delivery`: I's node
//! with one Paired session to R, on a deterministic test source.
#![allow(dead_code)]

use cairn_core::node::{InstallStatus, Node, NodeConfig};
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
    let x0 = SecretBytes::new([0x6b; 32]);
    FullSeed {
        role: Role::I,
        s0: SecretBytes::new([0x5a; 32]),
        th: [0x11; 32],
        fp_i: FP_I,
        fp_r: FP_R,
        x0_public: x25519::public_key(&x0),
        x0_secret: None,
        b_init: SecretBytes::new([0x7c; 32]),
    }
}

pub fn node() -> N {
    let (mut i, _) = N::boot(
        MemMedium::new(8, 32),
        SeqEntropy { next: 1 },
        NodeConfig::new(MESHTASTIC),
    )
    .unwrap();
    i.install_session(seed(), InstallStatus::Paired).unwrap();
    i
}
