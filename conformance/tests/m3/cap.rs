//! M3 units of the send cap (plan 2026-11-21, 4.2 "Session behaviour"):
//! §7.3 step 1, §7.6 "Send cap" (line 603), §13 M-10, rulings G2, G4, G7, G9,
//! G13 and R7-37 as reviewed (`stages/03_verify/output/r7_37_review.md`,
//! plan 1.5 "The cap and LIMIT as levels").
//!
//! The capped sender X is R (direction r2i), so that rule (d) (I's hello)
//! does not mix into its frames; Y is I. A capped state is reached through
//! the codec (`boot_at`: a boot with `send_lease` = A + cap, W3) or by
//! booting at A + cap - 1 and filling that block with sends (the "filling
//! block A + 239" path of I5), never by 7,680 sends.

use cairn_core::codec::encode_state;
use cairn_core::{CoreError, FailureId, FrameType, Notice, Released, ResyncFields, SessionView};
use cairn_store::SessionStatus;

use crate::support::*;

// ---------------------------------------------------------------------------
// Helpers shared with `boot.rs`.
// ---------------------------------------------------------------------------

/// The RESYNC frames of `released`, read with the test's entries of `dir`:
/// `(block, fields, bytes)`, in release order.
pub(crate) fn resyncs(dir: &'static str, released: &Released) -> Vec<(u32, ResyncFields, Vec<u8>)> {
    released
        .frames
        .iter()
        .filter_map(|f| match seen(dir, f) {
            Seen::Resync { j, f: fields } => Some((j, fields, f.clone())),
            _ => None,
        })
        .collect()
}

/// The message frames (DATA, DATA_RK, CHUNK, ACK) of `released`: `(type, j, i)`.
pub(crate) fn messages(dir: &'static str, released: &Released) -> Vec<(FrameType, u32, u8)> {
    released
        .frames
        .iter()
        .filter_map(|f| match seen(dir, f) {
            Seen::Message { ty, j, i } => Some((ty, j, i)),
            _ => None,
        })
        .collect()
}

/// How many times `notice` is in `released`.
pub(crate) fn count(released: &Released, notice: Notice) -> usize {
    released.notices.iter().filter(|n| **n == notice).count()
}

/// The stored state re-encoded through the codec: the core's part of the
/// records without the store's generation (§8 line 679 makes raw bytes
/// differ after every boot commit).
pub(crate) fn core_state(x: &Side) -> (Vec<u8>, Vec<u8>) {
    let (hot, cold) = must(
        encode_state(&x.stored()),
        "encode_state of the stored state",
    );
    (hot.to_vec(), cold.to_vec())
}

/// Everything about a session the public API shows.
#[derive(Debug, PartialEq)]
pub(crate) struct Snap {
    pub encoded: (Vec<u8>, Vec<u8>),
    pub records: (Vec<u8>, Vec<u8>),
    pub view: SessionView,
    pub tags: Vec<[u8; 4]>,
    pub mutations: u64,
    pub commits: usize,
}

pub(crate) fn snap(x: &Side) -> Snap {
    Snap {
        encoded: x.encoded(),
        records: x.records(),
        view: x.s.view(),
        tags: x.s.tags(),
        mutations: x.mutations(),
        commits: x.audit.commits(),
    }
}

/// The stored F of X's current sending chain, as bytes.
pub(crate) fn stored_f(x: &Side) -> Option<Vec<u8>> {
    x.stored()
        .hot
        .send_resync
        .last
        .map(|last| last.frame.to_vec())
}

/// X = R capped by a boot with `send_lease` = A + cap (A = `acked`), W3:
/// capped, no capped announcement, so `load` seals one fresh flagged RESYNC
/// at A + cap (G7 item 1, G4, I5), which also discharges rule (a) (G8).
/// Returns the pair and that frame (F).
pub(crate) fn capped_r(acked: u32) -> (Pair, Vec<u8>) {
    let mut p = pair();
    let released = must(boot_at(&mut p.r, acked + cap(), acked), "boot at A + cap");
    let found = resyncs("r2i", &released);
    assert_eq!(
        released.frames.len(),
        1,
        "G7 item 1, G8: one fresh RESYNC at the capped boot: {released:?}"
    );
    assert_eq!(found.len(), 1, "the frame load released is a RESYNC");
    let (j, f, bytes) = found[0].clone();
    assert_eq!(j, acked + cap(), "I5: at A + cap");
    assert_eq!(f.block, j);
    assert!(f.capped, "G4: flagged at A + cap");
    assert!(p.r.s.view().capped, "G2: capped after the boot");
    (p, bytes)
}

/// X = R booted at A + cap - 1 (load seals the unflagged boot RESYNC there,
/// G8) and then filling block A + cap - 1 with `entries_per_block` sends:
/// its next entry is (A + cap, 0), capped (G2), with no capped announcement
/// (F is the unflagged boot RESYNC and m = 1).
pub(crate) fn filled_r(acked: u32) -> Pair {
    let mut p = pair();
    let top = acked + cap() - 1;
    let released = must(boot_at(&mut p.r, top, acked), "boot at A + cap - 1");
    let found = resyncs("r2i", &released);
    assert_eq!(found.len(), 1, "G8: the boot RESYNC at load: {released:?}");
    assert_eq!(found[0].0, top, "G8: at block send_lease");
    assert!(!found[0].1.capped, "G4: below A + cap, not flagged");
    for i in 0..entries_per_block() {
        let released = must(p.r.send(&[0x42, i as u8]), "fill send");
        let sent = messages("r2i", &released);
        assert_eq!(
            released.frames.len(),
            1,
            "send {i} of block {top}: one message frame (rule (b) at {top} is met by the boot RESYNC, G6 item 1): {released:?}"
        );
        assert_eq!(sent, vec![(FrameType::Data, top, i as u8)], "send {i}");
    }
    p
}

/// `body` refused with `Capped` and nothing changed.
fn assert_refused_unchanged(x: &mut Side, body: &[u8], what: &str) {
    let before = snap(x);
    match x.send(body) {
        Err(CoreError::Capped) => {}
        other => panic!("{what}: expected Err(Capped), got {other:?}"),
    }
    assert_eq!(snap(x), before, "{what}: M-10 \"None\": nothing changed");
}

// ---------------------------------------------------------------------------
// Units.
// ---------------------------------------------------------------------------

/// Unit `m3-send-cap` (f01): line 603 "A sender MUST NOT enter a block
/// j >= A + 240 for a user frame, chunk or ACK"; §7.3 step 1, M-10, R7-37
/// (i). No message frame is sealed at a block >= A + cap, by either way of
/// becoming capped and for A = 0 and A > 0; `send_message` there returns
/// `Err(Capped)` with the store unchanged; `poll` while capped releases no
/// message frame. CHUNK and ACK need the Braid (M5): not reachable here.
pub fn m3_send_cap() {
    for acked in [0, 3] {
        let mut p = filled_r(acked);
        assert!(p.r.s.view().capped, "A = {acked}: capped after filling");
        for n in 0..3 {
            assert_refused_unchanged(&mut p.r, b"over the cap", &format!("A = {acked}, send {n}"));
        }
        for n in 0..3 {
            let released = must(p.r.poll(), "poll while capped");
            let sent = messages("r2i", &released);
            assert!(
                sent.is_empty(),
                "A = {acked}, poll {n}: message frames {sent:?} while capped"
            );
        }
        let (mut q, _) = capped_r(acked);
        assert_refused_unchanged(
            &mut q.r,
            b"over the cap",
            &format!("A = {acked}, boot path"),
        );
    }
}

/// Unit `m3-capped-flag-on-every-resync-while-capped`: line 603 "every
/// RESYNC sent while capped carries `flags` = 0x01, whatever rule sent it";
/// G4, G7. While X stays capped (A = 0), it releases the rule (e) RESYNC,
/// retransmissions of F (polls, rule (g) at G7 item 3, a boot), a rule (f)
/// reply with news and a rule (c) RESYNC with news (G7 item 2): every one is
/// flagged, and the fresh ones are at blocks cap, cap + 1, cap + 2.
pub fn m3_capped_flag_on_every_resync_while_capped() {
    let mut p = filled_r(0);
    let mut all: Vec<(u32, ResyncFields, Vec<u8>)> = Vec::new();
    fn note(
        x: &Side,
        released: &Released,
        what: &str,
        all: &mut Vec<(u32, ResyncFields, Vec<u8>)>,
    ) {
        assert!(x.s.view().capped, "{what}: still capped (A = 0)");
        assert!(
            messages("r2i", released).is_empty(),
            "{what}: no message frame"
        );
        all.extend(resyncs("r2i", released));
    }
    // Rule (e), then retransmissions.
    for n in 0..3 {
        let released = must(p.r.poll(), "poll");
        note(&p.r, &released, &format!("poll {n}"), &mut all);
    }
    // Rule (g): an unflagged peer RESYNC reporting 0 while X's block is cap.
    let released = must(
        p.r.recv(&resync("i2r", fields(2, 0, false))),
        "rule (g) trigger",
    );
    note(&p.r, &released, "rule (g)", &mut all);
    // Rule (f) with news: a flagged peer RESYNC at block 4 (X's b becomes 4).
    let released = must(
        p.r.recv(&resync("i2r", fields(4, 0, true))),
        "rule (f) trigger",
    );
    note(&p.r, &released, "rule (f)", &mut all);
    let released = must(p.r.poll(), "poll");
    note(&p.r, &released, "poll after (f)", &mut all);
    // Rule (c) with news: b moves to L + stale (L = 4, the report of the reply).
    let released = must(
        p.r.recv(&resync("i2r", fields(4 + stale(), 0, false))),
        "rule (c) trigger",
    );
    note(&p.r, &released, "rule (c)", &mut all);
    let released = must(p.r.poll(), "poll");
    note(&p.r, &released, "poll after (c)", &mut all);
    // A boot while capped.
    let released = must(p.r.reboot(), "reboot");
    note(&p.r, &released, "load", &mut all);
    let released = must(p.r.poll(), "poll after boot");
    note(&p.r, &released, "poll after boot", &mut all);

    assert!(!all.is_empty(), "the capped sender released RESYNCs");
    for (j, f, _) in &all {
        assert!(
            f.capped,
            "line 603: RESYNC({j}) released while capped is flagged"
        );
    }
    let mut blocks: Vec<u32> = all.iter().map(|(j, _, _)| *j).collect();
    blocks.sort_unstable();
    blocks.dedup();
    assert_eq!(
        blocks,
        vec![cap(), cap() + 1, cap() + 2],
        "G7: fresh RESYNCs only for (e), (f) with news and (c) with news"
    );
}

/// Unit `m3-capped-retransmits-latest-byte-identical`: line 603 "retransmits
/// its most recent RESYNC byte-identically"; G7 item 3, I3; §7.6 "the frame
/// retransmitted is always the most recent one". After each fresh RESYNC of a
/// capped sender (rule (e) at cap, rule (f) at cap + 1), `poll` returns that
/// frame, equal to the stored F, and commits nothing (records, mutation count
/// and audit commit count unchanged).
pub fn m3_capped_retransmits_latest_byte_identical() {
    let mut p = filled_r(0);
    let first = must(p.r.poll(), "first poll: rule (e)");
    let fresh = resyncs("r2i", &first);
    assert_eq!(fresh.len(), 1, "rule (e): one fresh RESYNC: {first:?}");
    assert_eq!(fresh[0].0, cap());
    let mut latest = fresh[0].2.clone();
    fn check(x: &mut Side, latest: &Vec<u8>, what: &str) {
        assert_eq!(
            stored_f(x).as_ref(),
            Some(latest),
            "{what}: F is the latest RESYNC"
        );
        for n in 0..3 {
            let before = snap(x);
            let released = must(x.poll(), "poll");
            assert_eq!(
                released.frames,
                vec![latest.clone()],
                "{what}, poll {n}: F byte-identical"
            );
            assert_eq!(
                snap(x),
                before,
                "{what}, poll {n}: a retransmission commits nothing"
            );
        }
    }
    check(&mut p.r, &latest, "after rule (e)");
    // Rule (f) with news: the reply is fresh, at cap + 1.
    let mut released = must(p.r.recv(&resync("i2r", fields(4, 0, true))), "rule (f)");
    if resyncs("r2i", &released)
        .iter()
        .all(|(j, _, _)| *j != cap() + 1)
    {
        released = must(p.r.poll(), "poll sealing the owed reply");
    }
    let reply: Vec<_> = resyncs("r2i", &released)
        .into_iter()
        .filter(|(j, _, _)| *j == cap() + 1)
        .collect();
    assert_eq!(reply.len(), 1, "G7 item 2: one fresh reply at cap + 1");
    latest = reply[0].2.clone();
    check(&mut p.r, &latest, "after rule (f)");
}

/// Unit `m3-capped-send-refused-without-state-change` (f18): R7-37 as
/// reviewed (i), plan 1.5 item 1, §13 M-10 "None", G2, G7 item 1.
///
/// Run 1, a capped announcement stored (the capped boot); run 2, none (block
/// A + cap - 1 just filled). In both, `send_message` returns `Err(Capped)`,
/// releases nothing, and `encode_state()`, the stored records, `view()`,
/// `tags()` (the window tags), the medium's mutation count and the audit
/// commit count are equal before and after. Checked indirectly (the RAM of
/// G1 and the limiter are not readable through the public API; a test hook
/// is parked in progress.md): the refused send sealed no rule (e) RESYNC and
/// left no owed state behind: in run 1 the next `poll` returns F unchanged
/// and commits nothing; in run 2 the next `poll` seals exactly one fresh
/// flagged RESYNC at A + cap and the one after retransmits it. Run 3 (the
/// RAM clause "boot RESYNC due"): a capped boot with a capped announcement
/// stored keeps the boot RESYNC due (G8); after refused sends and the
/// release, RESYNC(`send_lease`) goes out before the first message, entry
/// (`send_lease`, 0). Precedence: halted or lost `Halted`, Pending `Pending`, an empty or a
/// too-long body `BodyEmpty` or `BodyTooLong`, each before `Capped`, each
/// with nothing changed.
pub fn m3_capped_send_refused_without_state_change() {
    // Run 1.
    let (mut p, f) = capped_r(0);
    for n in 0..3 {
        assert_refused_unchanged(&mut p.r, b"held by the caller", &format!("run 1, send {n}"));
    }
    let before = snap(&p.r);
    let released = must(p.r.poll(), "run 1 poll");
    assert_eq!(
        released.frames,
        vec![f.clone()],
        "run 1: poll retransmits F"
    );
    assert_eq!(snap(&p.r), before, "run 1: poll commits nothing");

    // Run 2.
    let mut p = filled_r(0);
    assert_eq!(
        p.r.stored().hot.send_resync.announced,
        cap() - 1,
        "run 2: no capped announcement yet (F is the boot RESYNC at cap - 1)"
    );
    for n in 0..3 {
        assert_refused_unchanged(&mut p.r, b"held by the caller", &format!("run 2, send {n}"));
    }
    let first = must(p.r.poll(), "run 2 first poll");
    let fresh = resyncs("r2i", &first);
    assert_eq!(
        first.frames.len(),
        1,
        "run 2: the next poll seals exactly one: {first:?}"
    );
    assert_eq!(fresh.len(), 1);
    assert_eq!(fresh[0].0, cap(), "G7 item 1, I5: at A + cap");
    assert!(fresh[0].1.capped, "G4: flagged");
    let before = snap(&p.r);
    let again = must(p.r.poll(), "run 2 second poll");
    assert_eq!(
        again.frames,
        vec![fresh[0].2.clone()],
        "run 2: then F byte-identical"
    );
    assert_eq!(
        snap(&p.r),
        before,
        "run 2: the retransmission commits nothing"
    );

    // Run 3 (the RAM clause, Stage C review fix 2): a capped boot with a
    // capped announcement already stored, so the boot RESYNC stays due in RAM
    // (G8). Refused sends must leave it due: once X is released, RESYNC at
    // `send_lease` goes out before X's first message. A refused send that
    // cleared "boot RESYNC due" fails here.
    let (mut p, f) = capped_r(0);
    let at_boot = must(p.r.reboot(), "run 3: reboot while capped");
    for frame in &at_boot.frames {
        assert_eq!(*frame, f, "run 3: the capped boot seals nothing fresh (G8)");
    }
    assert!(p.r.s.view().capped, "run 3: capped after the boot");
    let lease = p.r.stored().hot.send.send_lease();
    for n in 0..3 {
        assert_refused_unchanged(&mut p.r, b"held by the caller", &format!("run 3, send {n}"));
    }
    let reply = must(p.i.recv(&f), "run 3: Y opens F");
    let mut out = Vec::new();
    for frame in &reply.frames {
        out.extend(must(p.r.recv(frame), "run 3: X opens Y's reply").frames);
    }
    assert!(!p.r.s.view().capped, "run 3: X released by Y's report");
    out.extend(must(p.r.send(b"first after the release"), "run 3: X sends").frames);
    let seen: Vec<Seen> = out.iter().map(|f| seen("r2i", f)).collect();
    let first_message = seen
        .iter()
        .position(|s| matches!(s, Seen::Message { .. }))
        .unwrap_or_else(|| panic!("run 3: X's message: {seen:?}"));
    assert!(
        seen[..first_message]
            .iter()
            .any(|s| matches!(s, Seen::Resync { j, .. } if *j == lease)),
        "run 3: RESYNC(send_lease = {lease}) before the first message (G8): {seen:?}"
    );
    assert_eq!(
        seen[first_message],
        Seen::Message {
            ty: FrameType::Data,
            j: lease,
            i: 0
        },
        "run 3: the first message is entry (send_lease, 0)"
    );

    // Precedence, each on its own capped session.
    let cases: [(&str, Option<SessionStatus>, Vec<u8>, CoreError); 5] = [
        (
            "halted",
            Some(SessionStatus::Halted),
            b"x".to_vec(),
            CoreError::Halted,
        ),
        (
            "lost",
            Some(SessionStatus::Lost),
            b"x".to_vec(),
            CoreError::Halted,
        ),
        (
            "pending",
            Some(SessionStatus::Pending),
            b"x".to_vec(),
            CoreError::Pending,
        ),
        ("empty body", None, Vec::new(), CoreError::BodyEmpty),
        (
            "body too long",
            None,
            vec![0x6c; cairn_core::MESHTASTIC.max_frame],
            CoreError::BodyTooLong,
        ),
    ];
    for (what, status, body, want) in cases {
        let (mut p, _) = capped_r(0);
        if let Some(status) = status {
            p.r.s.set_status(status);
        }
        let before = snap(&p.r);
        match p.r.send(&body) {
            Err(e) => assert_eq!(e, want, "{what}: reported before Capped"),
            Ok(r) => panic!("{what}: sent {r:?}"),
        }
        assert_eq!(snap(&p.r), before, "{what}: nothing changed");
    }
}

/// Unit `m3-core-holds-no-message-queue`: R7-37 as reviewed (i) to (iii),
/// plan 1.5 item 6, D-5. X capped; five sends refused; power loss, boot and
/// `load`: the decoded records (re-encoded through the codec, so the store's
/// generation, advanced by the boot commit, is left out) equal those before
/// the five sends. X is released by Y's reply to F; that `on_frame` (with
/// its emission commit) and 100 `poll` calls release no DATA, DATA_RK or
/// CHUNK frame; one `send_message` then releases exactly one message frame.
/// The hygiene clause (`m3_refused_body_leaves_no_marker`, a heap scan) is
/// parked for the protected `m2_heap_scan.rs` (progress.md).
pub fn m3_core_holds_no_message_queue() {
    let (mut p, f) = capped_r(0);
    let before = core_state(&p.r);
    for n in 0..5u8 {
        match p.r.send(&[0x51, n]) {
            Err(CoreError::Capped) => {}
            other => panic!("send {n}: expected Err(Capped), got {other:?}"),
        }
    }
    let at_boot = must(p.r.reboot(), "reboot while capped");
    assert!(
        messages("r2i", &at_boot).is_empty(),
        "load releases no message frame"
    );
    assert_eq!(
        core_state(&p.r),
        before,
        "no refused body reached the store"
    );
    // Y opens F, replies (rule (f)); X opens the reply and is released.
    let reply = must(p.i.recv(&f), "Y opens F");
    assert!(
        !reply.frames.is_empty(),
        "Y replies to the flagged RESYNC (rule (f))"
    );
    let mut released = Vec::new();
    for frame in &reply.frames {
        released.push(must(p.r.recv(frame), "X opens Y's reply"));
    }
    assert!(!p.r.s.view().capped, "X released by Y's report");
    for n in 0..100 {
        released.push(must(p.r.poll(), &format!("poll {n}")));
    }
    for r in &released {
        for (ty, j, i) in messages("r2i", r) {
            assert!(
                !matches!(ty, FrameType::Data | FrameType::DataRk | FrameType::Chunk),
                "a {ty:?} frame at ({j}, {i}) released without a send: the core held a message"
            );
        }
    }
    let sent = must(p.r.send(b"offered again"), "send after the release");
    let msgs = messages("r2i", &sent);
    assert_eq!(msgs.len(), 1, "exactly one message frame: {sent:?}");
    assert_eq!(msgs[0].0, FrameType::Data);
}

/// Unit `m3-release-is-reported-to-caller`: R7-37 as reviewed (iv), plan 1.5
/// item 2, `Notice::CapReleased` (release R1, a fresh RESYNC raising A, G13).
/// (i) Y's reply raises A: `CapReleased` exactly once, `view().capped` false.
/// (ii) A rises from 0 to 1 while the next block is cap + 1 (after a boot):
/// still capped, no `CapReleased` (the plan's example uses block 250; 241 is
/// the same case without spending headroom). (iii) the reopened kept RESYNC:
/// no `CapReleased`, no commit. (iv) `fail_at` on each mutation of the
/// receipt commit: `Err(Reject(M09))`, `view().capped` still true,
/// `encode_state` unchanged, and after a reboot the state before (A = 0) or
/// after (A = cap) the receipt (B6), before at the first mutation. (v) the
/// re-cap execution of the review's section 3: at (cap, 0) with F current, a
/// flagged peer RESYNC raises A from 0 to 1: no `CapReleased`, and the call
/// releases the flagged RESYNC(cap + 1). (vi) a session not capped before a
/// call never gets `CapReleased`. (vii) a frame that halts needs a ratchet
/// or Braid halt (M4, M5): not reachable with M3's sessions; parked
/// (progress.md).
pub fn m3_release_is_reported_to_caller() {
    // (i)
    let (mut p, f) = capped_r(0);
    let reply = must(p.i.recv(&f), "Y opens F");
    let reply = resyncs("i2r", &reply);
    assert_eq!(reply.len(), 1, "(i): Y's rule (f) reply");
    assert_eq!(reply[0].1.ack_block, cap(), "(i): Y reports b = cap");
    let got = must(p.r.recv(&reply[0].2), "(i) X opens the reply");
    assert_eq!(count(&got, Notice::CapReleased), 1, "(i): CapReleased once");
    assert!(!p.r.s.view().capped, "(i): view().capped false");

    // (ii) and (iii)
    let (mut p, _) = capped_r(0);
    must(p.r.reboot(), "(ii) reboot: next entry (cap + 1, 0)");
    assert!(p.r.s.view().capped);
    let peer = resync("i2r", fields(5, 1, false));
    let got = must(p.r.recv(&peer), "(ii) A from 0 to 1");
    assert_eq!(
        p.r.stored().hot.send_resync.acked,
        1,
        "(ii): line 605 raised A"
    );
    assert_eq!(count(&got, Notice::CapReleased), 0, "(ii): no CapReleased");
    assert!(
        p.r.s.view().capped,
        "(ii): still capped (cap + 1 >= 1 + cap)"
    );
    let before = snap(&p.r);
    let got = must(p.r.recv(&peer), "(iii) the kept RESYNC again");
    assert_eq!(count(&got, Notice::CapReleased), 0, "(iii): no CapReleased");
    let after = snap(&p.r);
    assert_eq!(after.records, before.records, "(iii): no commit");
    assert_eq!(after.mutations, before.mutations, "(iii): nothing written");
    assert_eq!(after.commits, before.commits, "(iii): no commit");

    // (iv)
    let reference = {
        let (mut p, f) = capped_r(0);
        let reply = resyncs("i2r", &must(p.i.recv(&f), "Y opens F"))[0]
            .2
            .clone();
        let start = p.r.mutations();
        must(p.r.recv(&reply), "(iv) reference receipt");
        (reply, p.r.mutations() - start)
    };
    assert!(reference.1 > 0, "(iv): the receipt commits");
    for k in 0..reference.1 {
        let (mut p, f) = capped_r(0);
        let reply = resyncs("i2r", &must(p.i.recv(&f), "Y opens F"))[0]
            .2
            .clone();
        assert_eq!(reply, reference.0, "(iv): the same reply");
        let encoded = p.r.encoded();
        let at = p.r.mutations() + k;
        p.r.store.medium_mut().fail_at(at, false);
        match p.r.recv(&reply) {
            Err(CoreError::Reject(FailureId::M09)) => {}
            other => panic!("(iv) mutation {k}: expected Err(Reject(M09)), got {other:?}"),
        }
        assert!(
            p.r.s.view().capped,
            "(iv) mutation {k}: view().capped still true"
        );
        assert_eq!(p.r.encoded(), encoded, "(iv) mutation {k}: RAM unchanged");
        must(p.r.reboot(), "(iv) reboot");
        let acked = p.r.stored().hot.send_resync.acked;
        assert!(
            acked == 0 || acked == cap(),
            "(iv) mutation {k}: B6, the state before or after the receipt (A = {acked})"
        );
        if k == 0 {
            assert_eq!(
                acked, 0,
                "(iv): a failure at the first mutation keeps the state before"
            );
        }
    }

    // (v)
    let (mut p, f) = capped_r(0);
    let got = must(
        p.r.recv(&resync("i2r", fields(5, 1, true))),
        "(v) flagged, A 0 -> 1",
    );
    assert_eq!(
        count(&got, Notice::CapReleased),
        0,
        "(v): re-capped in the same call"
    );
    let sealed = resyncs("r2i", &got);
    assert_eq!(sealed.len(), 1, "(v): the reply is released: {got:?}");
    assert_ne!(
        sealed[0].2, f,
        "(v): G9, F's flag differs from the present state: fresh"
    );
    assert_eq!(
        sealed[0].0,
        cap() + 1,
        "(v): G5 at (a, 0) with F current: a + 1"
    );
    assert!(sealed[0].1.capped, "(v): G4, cap + 1 >= 1 + cap");
    assert!(p.r.s.view().capped, "(v): capped again");

    // (vi)
    let mut p = pair();
    let booted = must(boot_at(&mut p.r, 10, 0), "(vi) boot at 10");
    assert_eq!(count(&booted, Notice::CapReleased), 0);
    let boot_resync = resyncs("r2i", &booted);
    assert_eq!(boot_resync.len(), 1, "(vi): G8 boot RESYNC");
    must(p.i.recv(&boot_resync[0].2), "(vi) Y opens it");
    let hello = must(p.i.send(b"hello"), "(vi) Y's first send");
    for frame in &hello.frames {
        let got = must(p.r.recv(frame), "(vi) X receives");
        assert_eq!(
            count(&got, Notice::CapReleased),
            0,
            "(vi): never capped, no CapReleased"
        );
    }
    assert_eq!(p.r.stored().hot.send_resync.acked, 10, "(vi): A rose to 10");
}
