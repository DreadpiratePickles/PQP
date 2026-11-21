//! Reviewer experiments for M4 (worktree only, never committed).
//! Each test asserts what specification §9 / §7.5 requires. A failure is a finding.
#![forbid(unsafe_code)]

use cairn_core::{
    epoch_keys, AbsorbQueue, Audit, AuditEvent, CoreError, NoAudit, Ratchet, RatchetEffect,
    RatchetEvent, RatchetState, Role, Session, SessionSeed, MESHTASTIC,
};
use cairn_primitives::{x25519, CheckedEntropy, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_store::Store;

struct SeqEntropy {
    next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let bytes = self.next.to_le_bytes();
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = bytes[i % 16] ^ (i as u8);
        }
        Ok(())
    }
}

type Rng = CheckedEntropy<SeqEntropy>;
const S0: [u8; 32] = [0x5a; 32];

struct World {
    rng: Rng,
    store_i: Store<MemMedium>,
    store_r: Store<MemMedium>,
    i: Session,
    r: Session,
}

fn world() -> World {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let (x0, x0_public) =
        x25519::keygen(&mut CheckedEntropy::new(SeqEntropy { next: 50 })).unwrap();
    let mut store_i = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut store_r = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let seed = |role| SessionSeed {
        role,
        s0: SecretBytes::new(S0),
        th: [3; 32],
        fp_i: [1; 32],
        fp_r: [2; 32],
    };
    let i = Session::establish_ratcheted(
        &mut store_i,
        0,
        [2; 32],
        seed(Role::I),
        MESHTASTIC,
        &mut rng,
        x0_public,
        None,
    )
    .unwrap();
    let r = Session::establish_ratcheted(
        &mut store_r,
        0,
        [1; 32],
        seed(Role::R),
        MESHTASTIC,
        &mut rng,
        x0_public,
        Some(x0),
    )
    .unwrap();
    World {
        rng,
        store_i,
        store_r,
        i,
        r,
    }
}

impl World {
    fn i_send(&mut self, body: &[u8]) -> Vec<u8> {
        self.i
            .send::<_, SeqEntropy>(&mut self.store_i, body, &mut NoAudit, Some(&mut self.rng))
            .unwrap()
    }
    fn r_send(&mut self, body: &[u8]) -> Vec<u8> {
        self.r
            .send::<_, SeqEntropy>(&mut self.store_r, body, &mut NoAudit, Some(&mut self.rng))
            .unwrap()
    }
    fn i_recv(&mut self, frame: &[u8]) -> Result<Option<Vec<u8>>, CoreError> {
        self.i
            .recv::<_, SeqEntropy>(&mut self.store_i, frame, &mut NoAudit, None)
    }
    fn r_recv(&mut self, frame: &[u8]) -> Result<Option<Vec<u8>>, CoreError> {
        self.r
            .recv::<_, SeqEntropy>(&mut self.store_r, frame, &mut NoAudit, None)
    }
    /// I sends 32 DATA (delivered) and returns its first DATA_RK, undelivered.
    fn up_to_first_proposal(&mut self) -> Vec<u8> {
        for n in 0..32u8 {
            let f = self.i_send(&[n]);
            assert_eq!(f[0], 0x01);
            assert_eq!(self.r_recv(&f).unwrap().unwrap(), vec![n]);
        }
        let p = self.i_send(b"p1");
        assert_eq!(p[0], 0x02);
        p
    }
}

fn show(result: &Result<Option<Vec<u8>>, CoreError>) -> String {
    match result {
        Ok(Some(body)) => format!("Ok(Some({body:?}))"),
        Ok(None) => "Ok(None)".into(),
        Err(_) => "Err(..)".into(),
    }
}

/// §9.1 Repetition + §9.2 row "Turn | RX_P(c-1, X, a) | X equals the stored X_c ... | Deliver body".
#[test]
fn e1_repeated_proposal_is_delivered_not_halted() {
    let mut w = world();
    let p1 = w.up_to_first_proposal();
    let p2 = w.i_send(b"p2");
    assert_eq!(p2[0], 0x02, "the proposer repeats the proposal");
    assert_eq!(w.r_recv(&p1).unwrap().unwrap(), b"p1");
    let second = w.r_recv(&p2);
    println!("E1 second DATA_RK at the receiver: {}", show(&second));
    assert_eq!(second.ok().flatten().as_deref(), Some(&b"p2"[..]));
    // And the session must still be usable.
    let back = w
        .r
        .send::<_, SeqEntropy>(&mut w.store_r, b"back", &mut NoAudit, Some(&mut w.rng));
    assert!(back.is_ok(), "responder must not be Halted");
}

/// Same row at the ratchet level, with no session code in the way.
#[test]
fn e2_ratchet_turn_row_echo_of_stored_x_c() {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 3 });
    let (secret, public) = x25519::keygen(&mut rng).unwrap();
    let mk = |role, own| {
        Ratchet::start(role, SecretBytes::new([9; 32]), own, public, [1; 32], [2; 32], [3; 32])
            .unwrap()
    };
    let mut i = mk(Role::I, None);
    let mut r = mk(Role::R, Some(secret));
    let mut iq = AbsorbQueue::new();
    let mut rq = AbsorbQueue::new();
    let mut prop = None;
    for _ in 0..40 {
        for e in i
            .on_event::<SeqEntropy>(RatchetEvent::Send, &mut iq, Some(&mut rng))
            .unwrap()
        {
            if let RatchetEffect::SendProposal { x, absorb, .. } = e {
                prop = Some((x, absorb));
            }
        }
        if prop.is_some() {
            break;
        }
    }
    let (x, absorb) = prop.unwrap();
    let ev = || RatchetEvent::RxProposal {
        epoch: 0,
        x: &x,
        absorb,
    };
    r.on_event::<SeqEntropy>(ev(), &mut rq, None).unwrap();
    assert_eq!(r.state(), RatchetState::Turn);
    let again = r.on_event::<SeqEntropy>(ev(), &mut rq, None).unwrap();
    println!("E2 state after the repeat: {:?}", r.state());
    assert!(matches!(again[0], RatchetEffect::Deliver));
    assert_eq!(r.state(), RatchetState::Turn);
}

/// R5 / §8 cold record: a reboot after accepting a proposal must not kill the session.
#[test]
fn e3_reboot_after_accepting_a_proposal_keeps_the_session_alive() {
    let mut w = world();
    let p1 = w.up_to_first_proposal();
    assert_eq!(w.r_recv(&p1).unwrap().unwrap(), b"p1");
    // Power loss at R after the commit; R boots from the store.
    w.r = Session::reload(&w.store_r, 0, MESHTASTIC).unwrap();
    let _ = w
        .r
        .take_resync::<_, SeqEntropy>(&mut w.store_r, &mut NoAudit);
    let reply = w.r_send(b"after-boot");
    let got = w.i_recv(&reply);
    println!("E3 I reads R's first frame after R's reboot: {}", show(&got));
    assert_eq!(got.ok().flatten().as_deref(), Some(&b"after-boot"[..]));
    // I is now in epoch 1 and sends under it. R must be able to read it.
    let f = w.i_send(b"epoch1");
    let got = w.r_recv(&f);
    println!("E3 R reads I's epoch-1 frame after R's reboot: {}", show(&got));
    assert_eq!(got.ok().flatten().as_deref(), Some(&b"epoch1"[..]));
}

/// Reboot of the proposer while Proposing.
#[test]
fn e3b_reboot_of_the_proposer_keeps_the_session_alive() {
    let mut w = world();
    let p1 = w.up_to_first_proposal();
    assert_eq!(w.r_recv(&p1).unwrap().unwrap(), b"p1");
    w.i = Session::reload(&w.store_i, 0, MESHTASTIC).unwrap();
    let reply = w.r_send(b"under-epoch-1");
    let got = w.i_recv(&reply);
    println!("E3b rebooted proposer reads the peer's epoch-1 frame: {}", show(&got));
    assert_eq!(got.ok().flatten().as_deref(), Some(&b"under-epoch-1"[..]));
}

/// §8 cold record / §9.1: RK_c is erased in the commit that computes S_(c+1).
#[test]
fn e4_rk0_is_not_in_the_store_after_the_step() {
    let mut w = world();
    let p1 = w.up_to_first_proposal();
    assert_eq!(w.r_recv(&p1).unwrap().unwrap(), b"p1");
    let reply = w.r_send(b"x");
    assert!(w.i_recv(&reply).unwrap().is_some());
    let rk0 = epoch_keys(SecretBytes::new(S0)).unwrap().rk;
    for (name, store) in [("I", &w.store_i), ("R", &w.store_r)] {
        let (_hot, cold) = store.load_session(0).unwrap();
        let cold = cairn_core::codec::decode_cold(&cold).unwrap();
        let held = cold.rk.expose() == rk0.expose();
        println!("E4 {name}'s cold record still holds RK_0 after epoch 1: {held}");
        assert!(!held, "{name} still stores RK_0");
    }
}

/// §13 R-01..R-03 "Session Halted": a halt must survive a reboot.
#[test]
fn e5_halt_survives_a_reboot() {
    let mut w = world();
    let p1 = w.up_to_first_proposal();
    let p2 = w.i_send(b"p2");
    assert!(w.r_recv(&p1).unwrap().is_some());
    let halted = w.r_recv(&p2); // halts today through finding E1
    if halted.is_ok() {
        println!("E5 not applicable: the second proposal did not halt");
        return;
    }
    assert!(w
        .r
        .send::<_, SeqEntropy>(&mut w.store_r, b"x", &mut NoAudit, Some(&mut w.rng))
        .is_err());
    w.r = Session::reload(&w.store_r, 0, MESHTASTIC).unwrap();
    let after = w
        .r
        .send::<_, SeqEntropy>(&mut w.store_r, b"x", &mut NoAudit, Some(&mut w.rng));
    println!("E5 send after halt and reboot is_ok: {}", after.is_ok());
    let replay = w.r_recv(&p2);
    println!("E5 the halting frame replayed after reboot: {}", show(&replay));
    assert!(after.is_err(), "a Halted session sends again after a reboot");
}

/// §9.2 row "Proposing | RX_P(c+1, X, a) | cs := c+1; then apply the Wait row".
/// A relay drops the responder's 32 DATA frames of epoch 1, so the proposer's first
/// frame under c+1 is the responder's own proposal.
#[test]
fn e6_first_frame_under_next_epoch_is_a_proposal() {
    let mut w = world();
    let p1 = w.up_to_first_proposal();
    assert!(w.r_recv(&p1).unwrap().is_some());
    for n in 0..32u8 {
        let f = w.r_send(&[n]); // dropped on air
        assert_eq!(f[0], 0x01);
    }
    let p = w.r_send(b"r-proposes-2");
    assert_eq!(p[0], 0x02);
    let got = w.i_recv(&p);
    println!("E6 I accepts R's proposal for epoch 2: {}", show(&got));
    assert_eq!(got.ok().flatten().as_deref(), Some(&b"r-proposes-2"[..]));
    let f = w.i_send(b"i-under-2");
    let got = w.r_recv(&f);
    println!("E6 R reads I's first epoch-2 frame: {}", show(&got));
    assert_eq!(got.ok().flatten().as_deref(), Some(&b"i-under-2"[..]));
    let f = w.r_send(b"r-under-2");
    let got = w.i_recv(&f);
    println!("E6 I reads R's first epoch-2 frame: {}", show(&got));
    assert_eq!(got.ok().flatten().as_deref(), Some(&b"r-under-2"[..]));
    let f = w.i_send(b"i-under-2-again");
    let got = w.r_recv(&f);
    println!("E6 R reads I's next epoch-2 frame: {}", show(&got));
    assert_eq!(got.ok().flatten().as_deref(), Some(&b"i-under-2-again"[..]));
}

/// §7.5 retention across epochs: a late frame of the previous epoch is still accepted.
#[test]
fn e7_previous_epoch_receive_chain_is_retained() {
    let mut w = world();
    let late = w.r_send(b"late-epoch-0"); // R's frame under epoch 0, delayed
    let p1 = w.up_to_first_proposal();
    assert!(w.r_recv(&p1).unwrap().is_some());
    let reply = w.r_send(b"epoch-1");
    assert_eq!(w.i_recv(&reply).unwrap().unwrap(), b"epoch-1");
    let got = w.i_recv(&late);
    println!("E7 late epoch-0 frame after the first epoch-1 frame: {}", show(&got));
    assert_eq!(got.ok().flatten().as_deref(), Some(&b"late-epoch-0"[..]));
}

/// Same for the accepting side: frames the proposer sent under c before it switched.
#[test]
fn e7b_proposer_frames_under_c_after_the_switch() {
    let mut w = world();
    let p1 = w.up_to_first_proposal();
    assert!(w.r_recv(&p1).unwrap().is_some());
    let reply = w.r_send(b"epoch-1");
    // I has not heard the reply yet and sends one more frame under epoch 0 (a DATA_RK), delayed.
    let late = w.i_send(b"late");
    assert!(w.i_recv(&reply).unwrap().is_some());
    let first = w.i_send(b"first-under-1");
    assert_eq!(w.r_recv(&first).unwrap().unwrap(), b"first-under-1");
    let got = w.r_recv(&late);
    println!("E7b late epoch-0 DATA_RK after R accepted an epoch-1 frame: {}", show(&got));
    assert_eq!(got.ok().flatten().as_deref(), Some(&b"late"[..]));
}

/// R5: no resync entry (key, nonce, tag) is used for two plaintexts, across an epoch change and reboots.
#[test]
fn e8b_resync_entry_not_reused_across_epochs_after_reboot() {
    let mut w = world();
    w.r = Session::reload(&w.store_r, 0, MESHTASTIC).unwrap();
    let first = w
        .r
        .take_resync::<_, SeqEntropy>(&mut w.store_r, &mut NoAudit)
        .unwrap()
        .expect("boot RESYNC in epoch 0");
    // Same keys, same history up to the step, then a reboot of R in epoch 1.
    let mut w2 = world();
    let p1 = w2.up_to_first_proposal();
    assert!(w2.r_recv(&p1).unwrap().is_some());
    w2.r = Session::reload(&w2.store_r, 0, MESHTASTIC).unwrap();
    let second = w2
        .r
        .take_resync::<_, SeqEntropy>(&mut w2.store_r, &mut NoAudit)
        .unwrap()
        .expect("boot RESYNC in epoch 1");
    println!(
        "E8b tag epoch0-boot {:02x?} tag epoch1-boot {:02x?} frames equal: {}",
        &first[1..5],
        &second[1..5],
        first == second
    );
    assert!(
        first[1..5] != second[1..5] || first == second,
        "same resync entry sealed two different plaintexts"
    );
}

struct Count(u32);
impl Audit for Count {
    fn event(&mut self, e: AuditEvent) {
        if e == AuditEvent::AeadTrial {
            self.0 += 1;
        }
    }
}

/// §7.6 rule (a) with §9: the boot RESYNC of a party whose sending chain is in epoch 1
/// must be recognised and accepted by the peer once the peer reads epoch 1.
#[test]
fn e8_boot_resync_after_a_ratchet_step() {
    let mut w = world();
    let p1 = w.up_to_first_proposal();
    assert!(w.r_recv(&p1).unwrap().is_some());
    let reply = w.r_send(b"epoch-1");
    assert!(w.i_recv(&reply).unwrap().is_some()); // I now reads and sends epoch 1
    w.r = Session::reload(&w.store_r, 0, MESHTASTIC).unwrap();
    let frame = w
        .r
        .take_resync::<_, SeqEntropy>(&mut w.store_r, &mut NoAudit)
        .unwrap()
        .expect("boot RESYNC");
    assert_eq!(frame[0], 0x05);
    let mut count = Count(0);
    let got = w
        .i
        .recv::<_, SeqEntropy>(&mut w.store_i, &frame, &mut count, None);
    println!(
        "E8 boot RESYNC of epoch 1 at the peer: {} with {} AEAD trials",
        show(&got),
        count.0
    );
    assert!(count.0 >= 1, "the peer holds no tag for the RESYNC");
    assert!(got.is_ok());
}

/// R9: no panic on any event of the public machine.
#[test]
fn e9_no_overflow_on_epoch_u32_max() {
    let outcome = std::panic::catch_unwind(|| {
        let mut rng = CheckedEntropy::new(SeqEntropy { next: 3 });
        let (secret, public) = x25519::keygen(&mut rng).unwrap();
        let mut r = Ratchet::start(
            Role::R,
            SecretBytes::new([9; 32]),
            Some(secret),
            public,
            [1; 32],
            [2; 32],
            [3; 32],
        )
        .unwrap();
        let mut q = AbsorbQueue::new();
        let (_, x1) = x25519::keygen(&mut rng).unwrap();
        r.on_event::<SeqEntropy>(
            RatchetEvent::RxProposal {
                epoch: 0,
                x: &x1,
                absorb: false,
            },
            &mut q,
            None,
        )
        .unwrap();
        for _ in 0..33 {
            r.on_event::<SeqEntropy>(RatchetEvent::Send, &mut q, Some(&mut rng))
                .unwrap();
        }
        assert_eq!(r.state(), RatchetState::Proposing);
        let _ = r.on_event::<SeqEntropy>(
            RatchetEvent::RxProposal {
                epoch: u32::MAX,
                x: &x1,
                absorb: false,
            },
            &mut q,
            None,
        );
    });
    println!("E9 panicked: {}", outcome.is_err());
    assert!(outcome.is_ok(), "arithmetic overflow panic");
}

/// §13 R-04 exactly: cadence IS met, the RNG test failed, so DATA is sent and no proposal is made.
#[test]
fn e10_r04_with_cadence_met() {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 3 });
    let (_, public) = x25519::keygen(&mut rng).unwrap();
    let mut i = Ratchet::start(
        Role::I,
        SecretBytes::new([9; 32]),
        None,
        public,
        [1; 32],
        [2; 32],
        [3; 32],
    )
    .unwrap();
    let mut q = AbsorbQueue::new();
    for _ in 0..32 {
        i.on_event::<SeqEntropy>(RatchetEvent::Send, &mut q, Some(&mut rng))
            .unwrap();
    }
    assert!(i.proposal_due(&q));
    let effects = i
        .on_event::<SeqEntropy>(RatchetEvent::Send, &mut q, None)
        .unwrap();
    assert_eq!(effects.len(), 1);
    assert!(matches!(effects[0], RatchetEffect::SendData { epoch: 0 }));
    assert_eq!(i.state(), RatchetState::Turn);
}

/// §9.2 row "Turn | LIMIT | Treat cadence as met at the next SEND".
#[test]
fn e11_limit_forces_the_proposal() {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 3 });
    let (_, public) = x25519::keygen(&mut rng).unwrap();
    let mut i = Ratchet::start(
        Role::I,
        SecretBytes::new([9; 32]),
        None,
        public,
        [1; 32],
        [2; 32],
        [3; 32],
    )
    .unwrap();
    let mut q = AbsorbQueue::new();
    let effects = i
        .on_event::<SeqEntropy>(RatchetEvent::Limit, &mut q, None)
        .unwrap();
    println!(
        "E11 Turn+LIMIT effect is Refuse: {}",
        matches!(effects[0], RatchetEffect::Refuse)
    );
    let effects = i
        .on_event::<SeqEntropy>(RatchetEvent::Send, &mut q, Some(&mut rng))
        .unwrap();
    assert!(effects
        .iter()
        .any(|e| matches!(e, RatchetEffect::SendProposal { .. })));
}

/// Both sides derive the same epoch keys over three steps, with an absorbed key at step 2,
/// and RK is replaced at every step (two-party consistency of §9.1).
#[test]
fn e12_three_steps_agree_with_absorption() {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 3 });
    let (secret, public) = x25519::keygen(&mut rng).unwrap();
    let mk = |role, own| {
        Ratchet::start(role, SecretBytes::new([9; 32]), own, public, [1; 32], [2; 32], [3; 32])
            .unwrap()
    };
    let mut a = mk(Role::I, None);
    let mut b = mk(Role::R, Some(secret));
    let mut aq = AbsorbQueue::new();
    let mut bq = AbsorbQueue::new();
    let mut seen: Vec<[u8; 32]> = Vec::new();
    for stepno in 1..=3u32 {
        let (p, pq, r, rq) = if stepno % 2 == 1 {
            (&mut a, &mut aq, &mut b, &mut bq)
        } else {
            (&mut b, &mut bq, &mut a, &mut aq)
        };
        if stepno == 2 {
            pq.push(1, SecretBytes::new([0x77; 32]), true).unwrap();
            rq.push(1, SecretBytes::new([0x77; 32]), false).unwrap();
            pq.push(2, SecretBytes::new([0x78; 32]), false).unwrap();
            rq.push(2, SecretBytes::new([0x78; 32]), false).unwrap();
        }
        let mut prop = None;
        let mut pkeys = None;
        for _ in 0..40 {
            for e in p
                .on_event::<SeqEntropy>(RatchetEvent::Send, pq, Some(&mut rng))
                .unwrap()
            {
                match e {
                    RatchetEffect::SendProposal { epoch, x, absorb } => {
                        prop = Some((epoch, x, absorb))
                    }
                    RatchetEffect::NewEpoch(k, n) => pkeys = Some((k, n)),
                    _ => {}
                }
            }
            if prop.is_some() {
                break;
            }
        }
        let (epoch, x, absorb) = prop.unwrap();
        assert_eq!(epoch, stepno - 1);
        assert_eq!(absorb, stepno == 2, "absorb only when the oldest is confirmed");
        let mut rkeys = None;
        for e in r
            .on_event::<SeqEntropy>(
                RatchetEvent::RxProposal {
                    epoch,
                    x: &x,
                    absorb,
                },
                rq,
                None,
            )
            .unwrap()
        {
            if let RatchetEffect::NewEpoch(k, n) = e {
                rkeys = Some((k, n));
            }
        }
        let (pk, pn) = pkeys.unwrap();
        let (rk, rn) = rkeys.unwrap();
        assert_eq!((pn, rn), (stepno, stepno));
        assert_eq!(pk.rk.expose(), rk.rk.expose());
        assert_eq!(pk.ck_i2r.expose(), rk.ck_i2r.expose());
        assert_eq!(pk.ck_r2i.expose(), rk.ck_r2i.expose());
        assert_eq!(pk.rsk_i2r.expose(), rk.rsk_i2r.expose());
        assert_eq!(pk.rsk_r2i.expose(), rk.rsk_r2i.expose());
        assert!(!seen.contains(pk.rk.expose()), "root key repeats");
        seen.push(*pk.rk.expose());
        assert_eq!(pq.len(), rq.len(), "both sides pop at the same step");
        if stepno == 2 {
            assert_eq!(pq.len(), 1);
        }
        // proposer hears a frame under the new epoch
        p.on_event::<SeqEntropy>(RatchetEvent::RxData { epoch: stepno }, pq, None)
            .unwrap();
        assert_eq!(p.state(), RatchetState::Wait);
        assert_eq!(r.state(), RatchetState::Turn);
    }
}
