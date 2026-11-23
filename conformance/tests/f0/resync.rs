//! F0 units added by the Stage E review of PR #28 (2026-11-23): the RESYNC
//! entry across reboots, and commit before release on `take_resync`.
//!
//! A RESYNC is sealed under the resync entry of the block it announces
//! (§7.6), whose nonce is fixed by the entry. Two different plaintexts under
//! one entry are AEAD nonce reuse; a byte-identical retransmission is not.
//! The units read every seal from the `Sealed` audit event (entry and frame
//! digests), which the core emits for each fresh seal.

use std::collections::HashMap;

use cairn_core::{AuditEvent, CoreError, Session, MESHTASTIC};
use cairn_primitives::hash::sha256;

use crate::support::*;

/// Every fresh seal seen so far, by entry digest: the frame digest it sealed.
#[derive(Default)]
struct Seals(HashMap<[u8; 32], ([u8; 32], String)>);

impl Seals {
    fn record(&mut self, events: Vec<AuditEvent>, when: &str) {
        for event in events {
            if let AuditEvent::Sealed {
                entry_digest,
                frame_digest,
                counter,
                resync,
                ..
            } = event
            {
                let here = format!("{when} (counter {counter}, resync {resync})");
                match self.0.get(&entry_digest) {
                    Some((seen, first)) => assert_eq!(
                        *seen, frame_digest,
                        "one entry sealed over two different plaintexts: first at {first}, again at {here}"
                    ),
                    None => {
                        self.0.insert(entry_digest, (frame_digest, here));
                    }
                }
            }
        }
    }
}

fn take_resync(
    s: &mut Session,
    store: &mut St,
    audit: &mut Events,
) -> Result<Option<Vec<u8>>, CoreError> {
    s.take_resync::<_, Seq>(store, audit)
}

/// `n` messages from R, every frame of each received by I in order (M3:
/// rule (b) may put a RESYNC before a message). R's and I's seals go to
/// `audit`, so a RESYNC that I seals on receipt (rule (c)) is checked too.
fn r_to_i(p: &mut Pair, i: &mut Session, n: usize, tag: &str, audit: &mut Events) {
    for k in 0..n {
        let body = format!("{tag} r{k}");
        let frames = message_frames(&must(
            p.r.send_message::<_, Seq>(&mut p.sr, body.as_bytes(), 0, audit, None),
            "R sends",
        ));
        forward(&frames, Some(body.as_bytes()), "I receives", |f| {
            i.on_frame::<_, Seq>(&mut p.si, f, 0, audit, None)
        });
    }
}

/// Power loss and boot of I, then `load` with I's seals going to `audit`
/// (M3, G8: `load` may seal the boot RESYNC itself). Returns the session and
/// the frames `load` released.
fn reboot_i_with(p: &mut Pair, audit: &mut Events) -> (Session, Vec<Vec<u8>>) {
    let medium = std::mem::replace(&mut p.si, new_store(&mut rng(0x51)));
    p.si = reboot(medium, &mut p.rng);
    let (s, released) = must(
        Session::load::<_, Seq>(&mut p.si, 0, MESHTASTIC, false, audit, None),
        "load",
    );
    (s, released.frames)
}

fn reboot_i(p: &mut Pair) -> Session {
    reboot_i_with(p, &mut Events::default()).0
}

/// The RESYNCs a reboot of I hands out: those `load` released (M3) and the
/// one `take_resync` returns (F0's legacy rule (a), or M3's rules).
fn boot_resyncs(p: &mut Pair, audit: &mut Events, when: &str) -> (Session, Vec<Vec<u8>>) {
    let (mut i, mut frames) = reboot_i_with(p, audit);
    if let Some(f) = must(take_resync(&mut i, &mut p.si, audit), when) {
        frames.push(f);
    }
    assert!(
        !frames.is_empty(),
        "{when}: a RESYNC is due after the reboot"
    );
    for f in &frames {
        assert!(is_resync(f), "{when}: a reboot releases RESYNC frames only");
    }
    (i, frames)
}

/// The review's sequence: I's boot RESYNC announces block 1 (not entered,
/// lease 2); I then receives 40 of R's frames, so the block it acknowledges
/// changes; after a second reboot the boot RESYNC announces block 1 again.
/// Its bytes must then be the first ones, or it must announce another block.
fn review_sequence() -> (Vec<Vec<u8>>, Vec<Vec<u8>>, Seals) {
    let mut p = legacy_pair(MESHTASTIC);
    let mut seals = Seals::default();
    let mut audit = Events::default();
    let (mut i, f1) = boot_resyncs(&mut p, &mut audit, "first boot RESYNC");
    seals.record(audit.take(), "first boot RESYNC");
    r_to_i(&mut p, &mut i, 40, "review", &mut audit);
    seals.record(audit.take(), "R's 40 frames");
    drop(i);
    let (_, f2) = boot_resyncs(&mut p, &mut audit, "second boot RESYNC");
    seals.record(audit.take(), "second boot RESYNC");
    (f1, f2, seals)
}

/// Unit `f0-resync-entry-never-seals-two-plaintexts` (Stage E review of
/// PR #28, BLOCKING). No (entry, tag) is ever sealed over two different
/// plaintexts, across any sequence of reboots: the review's sequence, then a
/// sweep of reboots between which I receives 0, 1, 31, 32, 40 or 64 of R's
/// frames and sends one of its own.
pub fn f0_resync_entry_never_seals_two_plaintexts() {
    let (f1, f2, _) = review_sequence();
    let (tag_at, tag_len) = field_at("message", "tag");
    let tag = tag_at..tag_at + tag_len;
    for a in &f1 {
        for b in &f2 {
            assert!(
                a[tag.clone()] != b[tag.clone()] || a == b,
                "a boot RESYNC after the second reboot reuses the tag {:02x?} of the first with different bytes",
                &a[tag.clone()]
            );
        }
    }

    let mut p = legacy_pair(MESHTASTIC);
    let mut seals = Seals::default();
    let mut audit = Events::default();
    let (mut i, mut boot) = reboot_i_with(&mut p, &mut audit);
    for (round, n) in [0usize, 40, 1, 31, 32, 64, 0, 40].into_iter().enumerate() {
        let when = format!("round {round}");
        if let Some(f) = must(take_resync(&mut i, &mut p.si, &mut audit), &when) {
            boot.push(f);
        }
        seals.record(audit.take(), &format!("{when}, boot RESYNC"));
        r_to_i(&mut p, &mut i, n, &when, &mut audit);
        seals.record(audit.take(), &format!("{when}, R's frames"));
        let frames = message_frames(&must(
            i.send_message::<_, Seq>(&mut p.si, when.as_bytes(), 0, &mut audit, None),
            &when,
        ));
        seals.record(audit.take(), &format!("{when}, I's message"));
        // The boot RESYNCs first (R may refuse one it can no longer open,
        // but none delivers a body), then the message frames.
        for f in &boot {
            if let Ok(got) = on_frame(&mut p.r, &mut p.sr, f) {
                assert_eq!(delivered(&got), None, "{when}: a RESYNC delivers no body");
            }
        }
        forward(
            &frames,
            Some(when.as_bytes()),
            &format!("{when}: R receives"),
            |f| on_frame(&mut p.r, &mut p.sr, f),
        );
        drop(i);
        (i, boot) = reboot_i_with(&mut p, &mut audit);
        seals.record(audit.take(), &format!("{when}, reboot"));
    }
}

/// Unit `f0-failed-resync-commit-is-never-retransmitted` (plan 1.4a, commit
/// before release; Stage E review of PR #28). If a commit of `take_resync`
/// fails at any mutation, refused or torn, the call returns an error and the
/// frame it sealed is never handed out later from RAM, by a retransmission
/// (the capped path) or by any later `take_resync` on the stopped store.
pub fn f0_failed_resync_commit_is_never_retransmitted() {
    let reference = {
        let mut p = legacy_pair(MESHTASTIC);
        let mut i = reboot_i(&mut p);
        let m0 = p.si.medium().mutations();
        let mut audit = Events::default();
        must(take_resync(&mut i, &mut p.si, &mut audit), "reference")
            .expect("a boot RESYNC is due");
        p.si.medium().mutations() - m0
    };
    assert!(reference > 0, "the boot RESYNC commits");
    for k in 0..reference {
        for torn in [false, true] {
            let what = format!("mutation {k}, torn {torn}");
            let mut p = legacy_pair(MESHTASTIC);
            let mut i = reboot_i(&mut p);
            let m0 = p.si.medium().mutations();
            p.si.medium_mut().fail_at(m0 + k, torn);
            let mut audit = Events::default();
            let result = take_resync(&mut i, &mut p.si, &mut audit);
            assert!(
                result.is_err(),
                "{what}: Ok({result:?}) from a failed commit"
            );
            let sealed: Vec<[u8; 32]> = audit
                .take()
                .into_iter()
                .filter_map(|e| match e {
                    AuditEvent::Sealed { frame_digest, .. } => Some(frame_digest),
                    _ => None,
                })
                .collect();
            for attempt in 0..3 {
                if let Ok(Some(frame)) = take_resync(&mut i, &mut p.si, &mut audit) {
                    assert!(
                        !sealed.contains(&sha256(&[&frame])),
                        "{what}: attempt {attempt} hands out the frame of the failed commit"
                    );
                }
            }
        }
    }
}
