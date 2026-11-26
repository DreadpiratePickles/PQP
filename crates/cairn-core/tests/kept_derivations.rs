//! Kept derivation tests: moved verbatim by the controller from `resync.rs` and
//! `ratchet.rs` when the rest of those files was retired by the rebuild (plan
//! 2026-11-21, section 1.9, task C0).
// Runs on the legacy session calls (`test-hooks`; `loop/m7/legacy_removal.md`).
#![cfg(feature = "test-hooks")]
#![forbid(unsafe_code)]

use cairn_core::{
    block_to_announce, epoch_keys, resync_entry, step, NoAudit, ReplyLimiter, Role, Session,
    SessionSeed, MESHTASTIC,
};
use cairn_primitives::{
    hkdf_expand_sha256, x25519, CheckedEntropy, Entropy, PrimError, SecretBytes,
};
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

fn rsk() -> SecretBytes<32> {
    SecretBytes::new([0x42; 32])
}

#[test]
fn m3_entry_derivation() {
    let key = rsk();
    let entry = resync_entry(&key, 7);
    let mut info = b"cairn/v1/resync/msg".to_vec();
    info.extend_from_slice(&7u32.to_be_bytes());
    let mut out = [0u8; 48];
    hkdf_expand_sha256(&key, &info, &mut out).unwrap();
    let mut tag = [0u8; 4];
    tag.copy_from_slice(&out[44..48]);
    assert_eq!(entry.tag(), tag);
    assert!(entry.is_resync());
    assert_ne!(resync_entry(&key, 7).tag(), resync_entry(&key, 8).tag());
}

#[test]
fn m3_never_announces_block_zero_and_mid_block_skips() {
    assert_eq!(block_to_announce(0, true), 1);
    assert_eq!(block_to_announce(0, false), 1);
    assert_eq!(block_to_announce(4, true), 4);
    assert_eq!(block_to_announce(4, false), 5);
}

#[test]
fn m3_limiter_schedule_anomalies_and_reset() {
    let mut limiter = ReplyLimiter::new();
    let times = [0u64, 60_000, 180_000, 420_000, 900_000, 1_860_000];
    for time in times {
        assert!(limiter.allow(time), "{time}");
        assert!(!limiter.allow(time), "repeat {time}");
    }
    assert!(!limiter.allow(1_860_000 + 3_600_000 - 1));
    assert!(limiter.allow(1_860_000 + 3_600_000));
    assert!(!limiter.allow(1_000));
    assert!(!limiter.allow(0));
    limiter.reset();
    assert!(limiter.allow(5));
    let mut wrapped = ReplyLimiter::new();
    assert!(wrapped.allow(u64::MAX - 10));
    assert!(!wrapped.allow(3));
}

#[test]
fn m4_step_matches_combine_and_five_derivations() {
    let rk = SecretBytes::new([4u8; 32]);
    let dh = SecretBytes::new([5u8; 32]);
    let x_next = [6u8; 32];
    let x_c = [7u8; 32];
    let fp_i = [1u8; 32];
    let fp_r = [2u8; 32];
    let th = [3u8; 32];
    let secret = step(rk, &dh, &x_next, &x_c, None, &fp_i, &fp_r, &th, 1).unwrap();
    let keys = epoch_keys(secret).unwrap();
    assert_eq!(keys.rk.expose().len(), 32);
    assert_ne!(keys.ck_i2r.expose(), keys.ck_r2i.expose());
}

#[test]
fn session_proposes_on_the_33rd_frame_and_the_peer_reads_it() {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let (x0, x0_public) =
        x25519::keygen(&mut CheckedEntropy::new(SeqEntropy { next: 50 })).unwrap();
    let mut store_i = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut store_r = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let secret = [0x5a; 32];
    let seed = |role| SessionSeed {
        role,
        s0: SecretBytes::new(secret),
        th: [3; 32],
        fp_i: [1; 32],
        fp_r: [2; 32],
    };
    let mut initiator = Session::establish_ratcheted(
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
    let mut responder = Session::establish_ratcheted(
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
    for n in 0..32u8 {
        let frame = initiator
            .send::<_, SeqEntropy>(&mut store_i, &[n], &mut NoAudit, Some(&mut rng))
            .unwrap();
        assert_eq!(frame[0], 0x01, "frame {n} is data");
        let body = responder
            .recv::<_, SeqEntropy>(&mut store_r, &frame, &mut NoAudit, None)
            .unwrap();
        assert_eq!(body.unwrap(), vec![n]);
    }
    let proposal = initiator
        .send::<_, SeqEntropy>(&mut store_i, b"rk", &mut NoAudit, Some(&mut rng))
        .unwrap();
    assert_eq!(proposal[0], 0x02);
    let body = responder
        .recv::<_, SeqEntropy>(&mut store_r, &proposal, &mut NoAudit, None)
        .unwrap();
    assert_eq!(body.unwrap(), b"rk");
    let reply = responder
        .send::<_, SeqEntropy>(&mut store_r, b"back", &mut NoAudit, Some(&mut rng))
        .unwrap();
    let back = initiator
        .recv::<_, SeqEntropy>(&mut store_i, &reply, &mut NoAudit, None)
        .unwrap();
    assert_eq!(back.unwrap(), b"back");
}
