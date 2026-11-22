//! §7.6 resync rules, window and reply limiter.
#![forbid(unsafe_code)]

use cairn_core::{
    block_to_announce, resync_entry, seal_frame, CoreError, FailureId, NoAudit, Plain,
    ReplyLimiter, ResyncAccept, ResyncFields, ResyncRule, ResyncSend, ResyncWindow, Role, Session,
    SessionSeed, MESHTASTIC,
};
use cairn_primitives::{hkdf_expand_sha256, CheckedEntropy, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_store::Store;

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
fn m3_send_cap_and_fresh_headroom() {
    let mut send = ResyncSend::new();
    assert!(send.may_enter(239, false));
    assert!(!send.may_enter(240, false));
    assert!(send.may_enter(255, true));
    assert!(!send.may_enter(256, true));
    send.on_peer_ack(0, 10, 0);
    assert_eq!(send.ack_floor(), 10);
    assert!(send.may_enter(249, false));
    assert!(!send.may_enter(250, false));
    assert!(send.may_enter(265, true));
    assert!(!send.may_enter(266, true));
    send.on_peer_ack(1, 100, 0);
    assert_eq!(send.ack_floor(), 10);
}

#[test]
fn m3_rules_boot_quiet_stale_hello_capped_reply_behind() {
    let mut send = ResyncSend::new();
    assert_eq!(send.due(true, false, 0), Some(ResyncRule::QuietBlock));
    assert_eq!(send.due(true, true, 0), None);
    send.mark_boot();
    assert_eq!(send.due(true, false, 0), Some(ResyncRule::Boot));
    assert_eq!(send.due(false, false, 0), None);
    send.note_sent(ResyncRule::Boot, 3, b"boot".to_vec());
    assert_eq!(send.last_report(), 3);
    send.mark_hello();
    assert_eq!(send.due(true, true, 0), Some(ResyncRule::Hello));
    send.note_sent(ResyncRule::Hello, 3, b"hello".to_vec());
    assert_eq!(send.due(false, true, 67), Some(ResyncRule::ReportStale));
    send.note_sent(ResyncRule::ReportStale, 9, b"stale".to_vec());
    assert_eq!(send.due(false, true, 9), None);
    send.mark_capped();
    assert!(send.is_capped());
    assert_eq!(send.flag_byte(), 1);
    assert_eq!(send.due(false, true, 0), Some(ResyncRule::Capped));
    send.note_sent(ResyncRule::Capped, 9, b"cap".to_vec());
    assert_eq!(send.retransmit(), Some(b"cap".as_slice()));
    assert_eq!(send.flag_byte(), 1);
    send.mark_reply();
    assert_eq!(send.due(false, true, 0), Some(ResyncRule::Reply));
    send.note_sent(ResyncRule::Reply, 9, b"reply".to_vec());
    assert_eq!(send.retransmit(), Some(b"reply".as_slice()));
    send.note_peer_behind(10, 8, true);
    assert_eq!(send.due(true, true, 0), Some(ResyncRule::PeerBehind));
    send.note_sent(ResyncRule::PeerBehind, 9, b"g".to_vec());
    assert_eq!(send.due(true, true, 0), None);
    send.note_peer_behind(10, 9, false);
    assert_eq!(send.due(true, true, 0), None);
    send.relax_cap(send.ack_floor() + 239);
    assert!(!send.is_capped());
    assert_eq!(send.flag_byte(), 0);
}

#[test]
fn m3_window_bounds_kept_entry_and_older_finds_nothing() {
    let mut window = ResyncWindow::new(0, rsk());
    assert_eq!(window.floor(), 1);
    let tags = window.tags();
    assert_eq!(tags.len(), 256);
    assert_eq!(tags.first().unwrap().1, 1);
    assert_eq!(tags.last().unwrap().1, 256);
    assert_eq!(window.accept(1), ResyncAccept::Fresh);
    assert_eq!(window.accept(1), ResyncAccept::RetransmissionOfKept);
    assert_eq!(window.accept(0), ResyncAccept::Unknown);
    assert_eq!(window.accept(300), ResyncAccept::Unknown);
    window.drop_kept();
    assert_eq!(window.accept(1), ResyncAccept::Unknown);
    assert_eq!(window.kept_block(), None);
    window.set_receive_block(20);
    assert!(window.floor() >= 21);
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

struct SeqEntropy {
    next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = (self.next as u8).wrapping_add(i as u8);
        }
        Ok(())
    }
}

#[test]
fn m3_boot_resync_and_bad_epoch_is_m07() {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let mut store = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let secret = [0x5a; 32];
    let initiator = Session::establish(
        &mut store,
        0,
        [2; 32],
        SessionSeed {
            role: Role::I,
            s0: SecretBytes::new(secret),
            th: [0x11; 32],
            fp_i: [1; 32],
            fp_r: [2; 32],
        },
        MESHTASTIC,
        &mut rng,
    )
    .unwrap();
    drop(initiator);
    let mut reloaded = Session::reload(&store, 0, MESHTASTIC).unwrap();
    let frame = reloaded
        .take_resync::<_, SeqEntropy>(&mut store, &mut NoAudit)
        .unwrap()
        .expect("boot resync");
    assert_eq!(frame[0], 0x05);
    assert_ne!(frame[0], 0x01);
    let mut responder = Session::establish(
        &mut store,
        1,
        [1; 32],
        SessionSeed {
            role: Role::R,
            s0: SecretBytes::new(secret),
            th: [0x11; 32],
            fp_i: [1; 32],
            fp_r: [2; 32],
        },
        MESHTASTIC,
        &mut rng,
    )
    .unwrap();
    let mut info_key = [0u8; 32];
    hkdf_expand_sha256(
        &SecretBytes::new(secret),
        b"cairn/v1/resync/i2r",
        &mut info_key,
    )
    .unwrap();
    let send_rsk = SecretBytes::new(info_key);
    let entry = resync_entry(&send_rsk, 1);
    let bad = seal_frame(
        entry,
        &Plain::Resync(ResyncFields {
            epoch: 9,
            block: 1,
            ack_epoch: 0,
            ack_block: 0,
            capped: false,
        }),
    )
    .unwrap();
    let err = responder
        .recv::<_, SeqEntropy>(&mut store, &bad, &mut NoAudit, None)
        .unwrap_err();
    assert_eq!(err, CoreError::Reject(FailureId::M07));
}
