//! Area 2: frames under a tag the session holds (draft §8.6.5 H-05, review
//! finding INB-R-6 second half): random frames rarely carry a held tag, so
//! these units build them from the chain the session holds.

use cairn_core::node::{Disposition, Output, Status};

use crate::common::{count_for, held_content, tag_frame, Ledger};
use crate::inbox;
use crate::m3s;
use crate::support::{any_record_holds, Dev, XorShift, PROFILE};

const ACCEPTED: Option<Disposition> = Some(Disposition::Accepted);
const KEPT: Option<Disposition> = Some(Disposition::Kept);
const NO_TAG: Option<Disposition> = Some(Disposition::NoTag);

/// One attack frame and the disposition it must get while the session holds
/// an unmarked body.
struct Probe {
    what: String,
    frame: Vec<u8>,
    expect: Option<Disposition>,
}

/// Frames under session 0's held tags (entries (0, 2) to (0, 7)): authentic
/// ones with random plaintexts, forged ones (random bytes after the tag), an
/// unknown frame type, an oversize frame (K-04 first), and the held body's
/// own frame replayed (its entry is consumed: no tag).
fn probes(dev: &Dev, secret: &[u8], rng: &mut XorShift) -> Vec<Probe> {
    let mut out = vec![Probe {
        what: "the held body's own frame, replayed".to_string(),
        frame: dev.user(1, secret),
        expect: NO_TAG,
    }];
    for i in 2..8u8 {
        let tag = m3s::msg_tag(dev.peer_dir(), 0, i);
        let entry = m3s::msg_entry(dev.peer_dir(), 0, i);
        let mut plain = vec![dev.k.user_type];
        let n = 1 + rng.below(24);
        plain.extend((0..n).map(|_| rng.next() as u8));
        out.push(Probe {
            what: format!("an authentic user frame under (0, {i})"),
            frame: m3s::raw_frame(&entry, dev.k.data, &plain),
            expect: KEPT,
        });
        out.push(Probe {
            what: format!("an authentic statement under (0, {i})"),
            frame: dev.statement(i, 2, 1),
            expect: KEPT,
        });
        let rest_len = dev.k.overhead + rng.below(PROFILE.max_frame - dev.k.overhead - 5);
        let rest: Vec<u8> = (0..rest_len).map(|_| rng.next() as u8).collect();
        out.push(Probe {
            what: format!("a forged DATA frame under (0, {i})'s tag"),
            frame: tag_frame(dev.k.data, tag, &rest),
            expect: KEPT,
        });
        out.push(Probe {
            what: format!("a forged DATA_RK frame under (0, {i})'s tag"),
            frame: tag_frame(dev.k.data_rk, tag, &rest),
            expect: KEPT,
        });
        out.push(Probe {
            what: format!("an unknown frame type under (0, {i})'s tag"),
            frame: tag_frame(dev.k.unknown_frame, tag, &rest),
            expect: NO_TAG,
        });
    }
    let mut oversize = dev.user(2, b"oversize under a held tag");
    oversize.resize(PROFILE.max_frame + 1, 0);
    out.push(Probe {
        what: "an oversize frame under a held tag (K-04)".to_string(),
        frame: oversize,
        expect: KEPT,
    });
    out
}

/// While session 0 holds an unmarked body: every probe frame is refused
/// before any trial, commits nothing, releases nothing, leaves the stored
/// body, and `Unkept` is shown once in all. After the mark, forged frames
/// are tried and refused (M-04) without committing, so they do not remove
/// the marked body either; the authentic next frame is then received once.
pub fn frames_while_unmarked() {
    let secret = b"unmarked body under attack";
    let mut dev = Dev::holding(inbox::on(PROFILE), secret);
    let id = dev.id_at(0, 0, 1);
    let peer = dev.peer(0);
    let mut rng = XorShift(0x71A6_7A65_0002);
    let list = probes(&dev, secret, &mut rng);
    let mut unkept = 0;
    for round in 0..3 {
        for probe in &list {
            let what = format!("round {round}, {}", probe.what);
            let got = dev.offer(&probe.frame);
            assert_eq!(
                got.disposition, probe.expect,
                "{what}: expected {:?} while the body is unmarked; got {:?}",
                probe.expect, got.disposition
            );
            assert!(
                got.received.is_empty() && got.delivered.is_empty(),
                "{what}: expected nothing released while unmarked; got {:?}",
                got.out
            );
            assert_eq!(
                got.trials, 0,
                "{what}: expected no AEAD trial while an unmarked body is held"
            );
            assert!(
                !got.mutated,
                "{what}: expected nothing committed while unmarked"
            );
            assert_eq!(
                held_content(&dev, 0).as_deref(),
                Some(secret.as_slice()),
                "{what}: expected the held body unchanged on the medium"
            );
            unkept += count_for(&got.out, peer, Status::Unkept);
        }
    }
    assert_eq!(
        unkept, 1,
        "expected Unkept shown once until a mark across every refused frame; got {unkept}"
    );

    assert_eq!(dev.kept(&id), Some(true), "kept marks the held body");
    let forged: Vec<&Probe> = list
        .iter()
        .filter(|p| p.what.starts_with("a forged"))
        .collect();
    for probe in &forged {
        let what = format!("after the mark, {}", probe.what);
        let got = dev.offer(&probe.frame);
        assert!(
            got.received.is_empty() && got.delivered.is_empty(),
            "{what}: expected a forged frame to release nothing; got {:?}",
            got.out
        );
        assert!(
            !got.mutated,
            "{what}: expected a refused trial (M-04) to commit nothing"
        );
        assert_eq!(
            held_content(&dev, 0).as_deref(),
            Some(secret.as_slice()),
            "{what}: expected the marked body still on the medium until a commit"
        );
    }
    let next = b"authentic next";
    let id2 = dev.id_at(0, 0, 2);
    dev.receive(
        &dev.user(2, next),
        0,
        next,
        &id2,
        "the next frame after the mark",
    );
    assert_eq!(
        held_content(&dev, 0).as_deref(),
        Some(next.as_slice()),
        "expected the next receipt to replace the marked body in one commit"
    );
    let again = dev.offer(&dev.user(2, next));
    assert!(
        again.received.is_empty() && again.delivered.is_empty(),
        "expected the accepted frame replayed to release nothing; got {:?}",
        again.out
    );
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, next, &id2, "only the new body at boot");
}

/// One frame of the reorder run.
#[derive(Clone)]
struct Cell {
    i: u8,
    frame: Vec<u8>,
    content: Vec<u8>,
}

/// Six user frames offered in a seeded order with replays, a mailbox-like
/// platform that keeps every cell refused with `Kept` and offers it again,
/// signals each release after a seeded delay, and a reboot in the middle.
/// Every content is released as new exactly once, under the id of its own
/// entry; no frame is accepted twice; a replay never releases; at the end
/// nothing is held, the flash holds none of the contents, and a reboot
/// releases nothing.
pub fn replay_and_reorder() {
    for seed in 1..=64u64 {
        reorder_run(seed);
    }
}

fn reorder_run(seed: u64) {
    let mut rng = XorShift(0x5EED_0000_0000_0000 | seed);
    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let cells: Vec<Cell> = (1..=6u8)
        .map(|i| {
            let content = format!("reorder body {i} of seed {seed}").into_bytes();
            Cell {
                i,
                frame: dev.user(i, &content),
                content,
            }
        })
        .collect();
    // A seeded order, with every cell appearing once or twice (replays).
    let mut queue: Vec<Cell> = cells.clone();
    for _ in 0..4 {
        let c = cells[rng.below(cells.len())].clone();
        queue.push(c);
    }
    for at in (1..queue.len()).rev() {
        let j = rng.below(at + 1);
        queue.swap(at, j);
    }
    let mut ledger = Ledger::default();
    let mut accepted: Vec<u8> = Vec::new();
    let mut unsignalled: Vec<Vec<u8>> = Vec::new();
    let mut rebooted = false;
    let mut calls = 0usize;
    while !queue.is_empty() {
        calls += 1;
        assert!(calls < 400, "seed {seed}: the run does not settle");
        let cell = queue.remove(0);
        let what = format!("seed {seed}, call {calls}, cell (0, {})", cell.i);
        let got = dev.offer(&cell.frame);
        ledger.note(&got, &what);
        match got.disposition {
            ACCEPTED => {
                assert!(
                    !accepted.contains(&cell.i),
                    "{what}: expected an entry accepted at most once; accepted again"
                );
                accepted.push(cell.i);
                assert!(
                    got.received.len() == 1
                        && got.received[0].body == cell.content
                        && got.received[0].id == dev.id_at(0, 0, cell.i),
                    "{what}: expected one release of this cell's content under its entry's \
                     id; got {:?}",
                    got.received
                );
                unsignalled.push(got.received[0].id.clone());
            }
            KEPT => {
                assert!(
                    !accepted.contains(&cell.i),
                    "{what}: expected a consumed entry to be NoTag, not Kept"
                );
                assert!(
                    got.received.is_empty() && !got.mutated,
                    "{what}: expected Kept to release and commit nothing"
                );
                // The mailbox keeps the cell and offers it again later.
                queue.push(cell.clone());
            }
            NO_TAG => {
                assert!(
                    accepted.contains(&cell.i),
                    "{what}: expected NoTag only for a consumed entry; this one was never \
                     accepted (lost)"
                );
                assert!(got.received.is_empty() && !got.mutated);
            }
            other => panic!("{what}: unexpected disposition {other:?}"),
        }
        // The platform signals after a seeded delay.
        if !unsignalled.is_empty() && rng.below(3) == 0 {
            for id in std::mem::take(&mut unsignalled) {
                assert_eq!(
                    dev.kept(&id),
                    Some(true),
                    "{what}: expected kept of the latest released id to mark it"
                );
            }
        }
        if !rebooted && calls == 5 {
            rebooted = true;
            let boot = dev.reboot();
            ledger.note(&boot, &format!("seed {seed}: the mid-run boot"));
            // A repeated id is the same message: store nothing new, signal again.
            unsignalled = boot.received.iter().map(|r| r.id.clone()).collect();
        }
    }
    for id in std::mem::take(&mut unsignalled) {
        assert_eq!(dev.kept(&id), Some(true), "seed {seed}: the last signal");
    }
    let tick = dev.tick(1);
    ledger.note(&tick, &format!("seed {seed}: the last tick"));
    for cell in &cells {
        assert_eq!(
            ledger.id_of(&cell.content),
            Some(&dev.id_at(0, 0, cell.i)),
            "seed {seed}: expected cell (0, {}) released exactly once as new under its id",
            cell.i
        );
        assert!(
            !any_record_holds(&dev.flash, &cell.content),
            "seed {seed}: expected no record on the flash to hold cell (0, {}) after the removal",
            cell.i
        );
    }
    assert!(
        held_content(&dev, 0).is_none(),
        "seed {seed}: expected nothing held at the end"
    );
    let boot = dev.reboot();
    ledger.note(&boot, &format!("seed {seed}: the last boot"));
    assert!(
        boot.received.is_empty(),
        "seed {seed}: expected nothing released after every removal; got {}",
        boot.received.len()
    );
}

/// After `kept` and before the removing commit: the held body's frame
/// replayed is NoTag and commits nothing (the marked body stays until a
/// commit); the next frame is received once and its receipt removes the
/// marked body in the same commit; the old id is stale; after the tick the
/// replays of both frames release nothing, and the boot releases nothing.
pub fn after_kept() {
    let x = b"kept then replayed";
    let y = b"after the mark";
    let mut dev = Dev::holding(inbox::on(PROFILE), x);
    let id_x = dev.id_at(0, 0, 1);
    let id_y = dev.id_at(0, 0, 2);
    let fx = dev.user(1, x);
    let fy = dev.user(2, y);
    assert_eq!(dev.kept(&id_x), Some(true), "kept marks X");
    let replay = dev.offer(&fx);
    assert_eq!(
        replay.disposition, NO_TAG,
        "expected X's frame replayed after kept to be NoTag; got {:?}",
        replay.disposition
    );
    assert!(
        replay.received.is_empty() && !replay.mutated,
        "expected the replay to release and commit nothing"
    );
    assert_eq!(
        held_content(&dev, 0).as_deref(),
        Some(x.as_slice()),
        "expected the marked X on the medium until a commit"
    );
    dev.receive(&fy, 0, y, &id_y, "Y after kept");
    assert!(
        !any_record_holds(&dev.flash, x),
        "expected Y's receipt to have removed X from every record that opens"
    );
    for (what, frame) in [("X replayed", &fx), ("Y replayed", &fy)] {
        let got = dev.offer(frame);
        assert!(
            got.received.is_empty() && got.delivered.is_empty() && !got.mutated,
            "{what} while Y is unmarked: expected nothing released or committed; got {:?}",
            got.out
        );
    }
    assert_eq!(dev.kept(&id_x), Some(false), "expected X's id to be stale");
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, y, &id_y, "only Y at the boot");
    assert_eq!(dev.kept(&id_y), Some(true), "kept marks Y after the boot");
    dev.tick(1);
    assert!(
        held_content(&dev, 0).is_none(),
        "expected the tick to remove Y"
    );
    for (what, frame) in [("X replayed", &fx), ("Y replayed", &fy)] {
        let got = dev.offer(frame);
        assert!(
            got.received.is_empty() && got.delivered.is_empty() && !got.mutated,
            "{what} after the removal: expected nothing released or committed; got {:?}",
            got.out
        );
    }
    let boot = dev.reboot();
    assert!(
        boot.received.is_empty() && boot.delivered.is_empty(),
        "expected nothing released after both removals; got {:?}",
        boot.out
    );
}

/// After a discard (ruling O-6: a deletion with an unmarked body goes ahead
/// and shows `InboxDiscarded`): every frame under the deleted session's tags
/// is NoTag and outputs nothing; `kept` of the discarded id is NotHeld; the
/// boot releases nothing. A refused deletion (unknown peer, P-14; or a
/// table commit the store refuses) is not a discard: the body stays held,
/// the frames stay refused (H-05), and a boot releases it again.
pub fn after_discard() {
    let x = b"discarded by the deletion";
    let mut dev = Dev::holding(inbox::on(PROFILE), x);
    let id_x = dev.id_at(0, 0, 1);
    let peer = dev.peer(0);
    let mut rng = XorShift(0xD15C_A4D0);
    let list = probes(&dev, x, &mut rng);

    let unknown = peer.map(|byte| byte ^ 0xff);
    let refused = dev.node().delete_session(&unknown);
    assert!(refused.is_err(), "premise: an unknown peer is refused");
    for probe in &list {
        let got = dev.offer(&probe.frame);
        assert_eq!(
            got.disposition, probe.expect,
            "after a refused deletion, {}: expected {:?}; got {:?}",
            probe.what, probe.expect, got.disposition
        );
        assert!(got.received.is_empty() && !got.mutated);
    }

    // A deletion whose table commit the store refuses (nothing written, the
    // store goes on): ruling O-6 item 3, nothing changes and nothing is
    // shown; the body stays held and the frames stay refused.
    dev.flash.refuse_key_writes(dev.k.global_id, 0);
    let refused = dev.node().delete_session(&peer);
    assert!(
        refused.is_err() && dev.flash.refused() > 0,
        "premise: the deletion's commit was refused: {refused:?}"
    );
    dev.flash.lift();
    assert_eq!(
        held_content(&dev, 0).as_deref(),
        Some(x.as_slice()),
        "expected a refused deletion to leave the body held"
    );
    for probe in &list {
        let got = dev.offer(&probe.frame);
        assert_eq!(
            got.disposition, probe.expect,
            "after a refused store commit, {}: expected {:?}; got {:?}",
            probe.what, probe.expect, got.disposition
        );
        assert!(got.received.is_empty() && !got.mutated);
    }
    let boot = dev.reboot();
    dev.expect_release(
        &boot.received,
        0,
        x,
        &id_x,
        "the body after a refused deletion",
    );

    let outputs: Vec<Output> = dev
        .node()
        .delete_session(&peer)
        .expect("premise: the deletion of a session holding an unmarked body goes ahead");
    assert_eq!(
        count_for(&outputs, peer, Status::InboxDiscarded),
        1,
        "expected the deletion to show InboxDiscarded once (O-6); got {outputs:?}"
    );
    for probe in &list {
        let what = format!("after the discard, {}", probe.what);
        let got = dev.offer(&probe.frame);
        assert!(
            got.disposition == NO_TAG,
            "{what}: expected NoTag, no session holds the tag; got {:?}",
            got.disposition
        );
        assert!(
            got.out.is_empty() && !got.mutated,
            "{what}: expected no output and no commit; got {:?}",
            got.out
        );
    }
    assert_eq!(
        dev.kept(&id_x),
        Some(false),
        "expected kept of a discarded id to be NotHeld"
    );
    assert!(
        !any_record_holds(&dev.flash, x),
        "expected the discarded body gone from every record that opens"
    );
    let boot = dev.reboot();
    assert!(
        boot.received.is_empty() && boot.delivered.is_empty(),
        "expected nothing released after the discard; got {:?}",
        boot.out
    );
    for probe in &list {
        let got = dev.offer(&probe.frame);
        assert!(
            got.received.is_empty() && got.delivered.is_empty() && !got.mutated,
            "after the discard and a boot, {}: expected nothing; got {:?}",
            probe.what,
            got.out
        );
    }
}
