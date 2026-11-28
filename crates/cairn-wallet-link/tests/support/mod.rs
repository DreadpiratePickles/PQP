//! Shared fixtures for the wallet-link tests. Seeds and fingerprints are fixed
//! test bytes, not values from any specification. The signer's key is the
//! P2WPKH private key of BIP-143's Native P2WPKH example (a published test
//! vector), read from `tests/vectors/bip143_p2wpkh.txt`.
#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;

use cairn_core::node::{InstallStatus, Node, NodeConfig, Output};
use cairn_core::{Audit, AuditEvent, Fingerprint, FullSeed, Role, MESHTASTIC};
use cairn_primitives::{x25519, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_wallet_link::psbt::{hash160, Pair, Psbt, Tx, TxIn, TxOut};

pub const BIP143: &str = include_str!("../vectors/bip143_p2wpkh.txt");
pub const BIP174: &str = include_str!("../vectors/bip174_parse.txt");
pub const BIP173: &str = include_str!("../vectors/bip173_segwit_v0.txt");

pub fn hex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2), "odd hex length");
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex digit"))
        .collect()
}

/// One field of a BIP-143 example.
pub fn bip143(example: &str, field: &str) -> Vec<u8> {
    for line in BIP143.lines() {
        if line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() == 3 && parts[0] == example && parts[1] == field {
            return hex(parts[2]);
        }
    }
    panic!("no BIP-143 field {example} {field}");
}

/// The test key: BIP-143 Native P2WPKH example's P2WPKH private key.
pub fn test_key() -> [u8; 32] {
    let mut k = [0u8; 32];
    k.copy_from_slice(&bip143("native_p2wpkh", "private_key"));
    k
}

pub fn test_pubkey() -> Vec<u8> {
    bip143("native_p2wpkh", "public_key")
}

pub fn p2wpkh(pkh: &[u8; 20]) -> Vec<u8> {
    let mut s = vec![0x00, 0x14];
    s.extend_from_slice(pkh);
    s
}

/// A small deterministic generator.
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

    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}

/// What a test PSBT spends and pays.
pub struct Spend {
    pub amounts: Vec<u64>,
    pub pay: u64,
    pub fee: u64,
}

/// A PSBT that spends `spend.amounts` from fake funding transactions paying
/// `pubkey`'s P2WPKH, pays `spend.pay` to a fixed test address and the rest
/// minus `spend.fee` back to `pubkey` (if any). Each input carries both
/// PSBT_IN_NON_WITNESS_UTXO and PSBT_IN_WITNESS_UTXO.
pub fn build_psbt(pubkey: &[u8], spend: &Spend, salt: u64) -> Vec<u8> {
    build_psbt_parts(pubkey, spend, salt).serialize()
}

pub fn build_psbt_parts(pubkey: &[u8], spend: &Spend, salt: u64) -> Psbt {
    let ours = p2wpkh(&hash160(pubkey));
    let mut inputs = Vec::new();
    let mut maps = Vec::new();
    for (n, amount) in spend.amounts.iter().enumerate() {
        let mut seed = [0u8; 32];
        seed[..8].copy_from_slice(&salt.to_le_bytes());
        seed[8] = n as u8;
        let funding = Tx {
            version: 2,
            inputs: vec![TxIn {
                prev_txid: seed,
                vout: 0,
                script_sig: Vec::new(),
                sequence: 0xffff_ffff,
            }],
            outputs: vec![
                TxOut {
                    value: 1_000,
                    script_pubkey: p2wpkh(&[0x77; 20]),
                },
                TxOut {
                    value: *amount,
                    script_pubkey: ours.clone(),
                },
            ],
            lock_time: 0,
            had_witness: false,
        };
        inputs.push(TxIn {
            prev_txid: funding.txid(),
            vout: 1,
            script_sig: Vec::new(),
            sequence: 0xffff_fffd,
        });
        let mut wu = amount.to_le_bytes().to_vec();
        wu.push(ours.len() as u8);
        wu.extend_from_slice(&ours);
        maps.push(vec![
            Pair {
                key: vec![0x00],
                key_type: 0x00,
                data_at: 1,
                value: funding.serialize_legacy(),
            },
            Pair {
                key: vec![0x01],
                key_type: 0x01,
                data_at: 1,
                value: wu,
            },
        ]);
    }
    let total: u64 = spend.amounts.iter().sum();
    let mut outputs = vec![TxOut {
        value: spend.pay,
        script_pubkey: p2wpkh(&[0xab; 20]),
    }];
    let change = total - spend.pay - spend.fee;
    if change > 0 {
        outputs.push(TxOut {
            value: change,
            script_pubkey: ours,
        });
    }
    let n_out = outputs.len();
    let tx = Tx {
        version: 2,
        inputs,
        outputs,
        lock_time: 0,
        had_witness: false,
    };
    Psbt {
        global: vec![Pair {
            key: vec![0x00],
            key_type: 0x00,
            data_at: 1,
            value: tx.serialize_legacy(),
        }],
        tx,
        inputs: maps,
        outputs: vec![Vec::new(); n_out],
    }
}

// ---- Node fixtures (as in cairn-core's tests/node_support) ----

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

pub fn fp(n: u8) -> Fingerprint {
    let mut out = [0x44; 32];
    out[0] = n;
    out
}

pub fn seed(role: Role, i: u8, r: u8) -> FullSeed {
    let mut s0 = [0x5a; 32];
    s0[0] = i;
    s0[1] = r;
    let x0 = SecretBytes::new([0x6b; 32]);
    FullSeed {
        role,
        s0: SecretBytes::new(s0),
        th: [0x11; 32],
        fp_i: fp(i),
        fp_r: fp(r),
        x0_public: x25519::public_key(&x0),
        x0_secret: (role == Role::R).then_some(x0),
        b_init: SecretBytes::new([0x7c; 32]),
    }
}

pub fn boot(start: u128) -> N {
    N::boot(
        MemMedium::new(4, 16),
        SeqEntropy { next: start },
        NodeConfig::new(MESHTASTIC),
    )
    .unwrap()
    .0
}

pub fn carriers(outputs: &[Output]) -> Vec<Vec<u8>> {
    outputs
        .iter()
        .filter_map(|o| match o {
            Output::Carrier { frame, .. } => Some(frame.clone()),
            _ => None,
        })
        .collect()
}

/// Every `Sealed` event of a node: (session, dir, epoch, counter, resync,
/// entry digest).
pub type Seal = ([u8; 32], cairn_core::Dir, u32, u32, bool, [u8; 32]);

pub struct Recorder(pub Rc<RefCell<Vec<Seal>>>);

impl Audit for Recorder {
    fn event(&mut self, event: AuditEvent) {
        if let AuditEvent::Sealed {
            session,
            dir,
            epoch,
            counter,
            resync,
            entry_digest,
            ..
        } = event
        {
            self.0
                .borrow_mut()
                .push((session, dir, epoch, counter, resync, entry_digest));
        }
    }
}

/// Wallet node I (`fp(1)`) and signer node R (`fp(2)`), both Paired once I's
/// hello reached R. Each node records its seals.
pub type Seals = Rc<RefCell<Vec<Seal>>>;

pub fn pair() -> (N, N, Seals, Seals) {
    let mut i = boot(1);
    let mut r = boot(1_000);
    let wi = Rc::new(RefCell::new(Vec::new()));
    let wr = Rc::new(RefCell::new(Vec::new()));
    i.set_audit(Box::new(Recorder(wi.clone())));
    r.set_audit(Box::new(Recorder(wr.clone())));
    let hello = i
        .install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    r.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
        .unwrap();
    for frame in carriers(&hello) {
        r.on_carrier(&frame);
    }
    complete_exchange(&mut i, &mut r);
    (i, r, wi, wr)
}

/// R7-C8 (draft §7.8.5 "Exchange gate"): the capability statements, released
/// by ticks at 0 and carried both ways (I's statement, R's answer, I's
/// answer), so that both may send user messages. Each statement takes a
/// message entry and is recorded among the seals.
pub fn complete_exchange(i: &mut N, r: &mut N) {
    for _ in 0..4 {
        let mut moved = false;
        for first in [true, false] {
            let (a, b) = if first {
                (&mut *i, &mut *r)
            } else {
                (&mut *r, &mut *i)
            };
            let mut queue: Vec<(bool, Vec<u8>)> = carriers(&a.tick(0))
                .into_iter()
                .map(|f| (true, f))
                .collect();
            moved |= !queue.is_empty();
            while !queue.is_empty() {
                let (to_b, frame) = queue.remove(0);
                let out = if to_b {
                    b.on_carrier(&frame)
                } else {
                    a.on_carrier(&frame)
                };
                queue.extend(carriers(&out).into_iter().map(|f| (!to_b, f)));
            }
        }
        if !moved {
            break;
        }
    }
    assert!(
        i.max_user_body(&fp(2)).is_some() && r.max_user_body(&fp(1)).is_some(),
        "the capability exchange opened the gate at both ends"
    );
}
