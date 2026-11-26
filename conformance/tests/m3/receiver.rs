//! M3 receiver rules at the machine level (plan 2026-11-21, 4.2 "Receiver
//! rules", `m3/receiver.rs`): `WindowTags`, `resync::{on_resync,
//! on_message_frame}` with `ResyncParams::spec()`. Expected tags are derived
//! by the test from line 595 (`support::resync_tag`); positions from lines
//! 604 and 605 and rulings G12, R7-01, R7-04, R7-08, R7-29, R7-36.

use cairn_core::resync::{
    on_message_frame, on_resync, RecvResync, ResyncReceipt, WindowHit, WindowTags,
};
use cairn_core::{FailureId, RecvChain, ResyncFields, Skipped};
use cairn_primitives::SecretBytes;

use crate::support::*;

const DIR: &str = "i2r";

fn rsk_i2r() -> SecretBytes<32> {
    SecretBytes::new(rsk(DIR))
}

fn tags_at(b: u32, opened: u32, kept: u32) -> WindowTags {
    must(
        WindowTags::build(&p(), &rsk_i2r(), b, &RecvResync { opened, kept }),
        "WindowTags::build",
    )
}

fn holds(w: &WindowTags, hit: WindowHit) -> bool {
    let j = match hit {
        WindowHit::Fresh(j) | WindowHit::Kept(j) => j,
    };
    w.lookup(resync_tag(DIR, j)).any(|h| h == hit)
}

fn rr(opened: u32, kept: u32) -> RecvResync {
    RecvResync { opened, kept }
}

/// Line 595: `resync_entry(j) = Expand(RSK_d,c, "cairn/v1/resync/msg" ||
/// u32(j), 48)`, tag bytes 44 to 47 (§7.2 "Frame: message entry"); line 604:
/// the window holds those tags for its blocks.
pub fn m3_entry_derivation() {
    let top = window();
    for b in [0u32, 10] {
        let w = tags_at(b, 0, 0);
        for j in b + 1..=b + top {
            assert!(
                holds(&w, WindowHit::Fresh(j)),
                "tag of resync_entry({j}) at b = {b}"
            );
        }
    }
}

/// G12 (R7-08 (ii) for r, R7-36 for the top): the window holds exactly
/// `resync_entry(j)` for j from w = max(b, r + 1) to min(b + 256, 2^19 - 1),
/// plus the kept block k below w; R7-04: a RESYNC at b + 256 is accepted, at
/// b + 257 there is no tag (f16, f20). Adjusted 2026-11-26 for ruling R7-C7
/// (w was max(b, r) + 1; owner's grant of 2026-11-22).
pub fn m3_window_bounds() {
    let top = window();
    for (b, opened, kept) in [
        (0u32, 0u32, 0u32),
        (10, 0, 0),
        (10, 20, 20),
        (10, 30, 25),
        (40, 30, 30),
    ] {
        let w = tags_at(b, opened, kept);
        let from = b.max(opened + 1);
        let to = (b + top).min(max_block() - 1);
        let k_extra = usize::from(kept != 0 && kept < from);
        assert_eq!(
            w.len(),
            (to - from + 1) as usize + k_extra,
            "size at b {b}, r {opened}, k {kept}"
        );
        for j in from..=to {
            assert!(
                holds(&w, WindowHit::Fresh(j)),
                "fresh {j} at b {b}, r {opened}"
            );
        }
        for j in [from - 1, to + 1] {
            if j != 0 {
                assert!(
                    !holds(&w, WindowHit::Fresh(j)),
                    "no fresh {j} at b {b}, r {opened}"
                );
            }
        }
        if kept != 0 {
            assert!(holds(&w, WindowHit::Kept(kept)), "kept {kept}");
        }
    }
    // A RESYNC at b + 256 is processed: it jumps.
    let b = 3u32;
    let at = b + top;
    let got = on_resync(
        &p(),
        &rr(0, 0),
        0,
        b,
        WindowHit::Fresh(at),
        &fields(at, 0, false),
    );
    assert_eq!(
        got,
        Ok((rr(at, at), ResyncReceipt::Accepted { jump_to: Some(at) })),
        "RESYNC at b + 256"
    );
    // Session: R (b = 0) accepts I's RESYNC(256); RESYNC(257) finds no tag.
    let mut pr = pair();
    let res = pr.r.recv(&resync(DIR, fields(top + 1, 0, false)));
    assert_eq!(
        res.map(|r| r.frames.len()).err(),
        Some(cairn_core::CoreError::Reject(FailureId::M03)),
        "b + 257: M-03"
    );
    let res = must(
        pr.r.recv(&resync(DIR, fields(top, 0, false))),
        "RESYNC at b + 256",
    );
    // G1: no F is stored, so L = 0, and under G10 rule (c) fires at b = 256
    // (M3 erratum of 2026-11-23): one RESYNC of R at block 1, reporting
    // (0, 256), unflagged; nothing delivered.
    assert!(res.deliver.is_none(), "a RESYNC delivers nothing");
    assert_eq!(res.frames.len(), 1, "rule (c): one frame: {res:?}");
    let (j, f) = as_resync("r2i", &res.frames[0], "rule (c)");
    assert_eq!(
        (j, f.ack_epoch, f.ack_block, f.capped),
        (1, 0, top, false),
        "rule (c): R's RESYNC at block 1 reports (0, 256), unflagged"
    );
    assert_eq!(
        pr.r.stored().hot.recv.current_block(),
        top,
        "b moved to 256"
    );
}

/// R7-36 (MR-8), G12: with b = 2^19 - 3 the highest tag held is for block
/// 2^19 - 1; none at or beyond 2^19 (line 560). Adjusted 2026-11-26 for ruling
/// R7-C7: with r = 0 < b the window also holds block b (w = max(b, r + 1)).
pub fn m3_window_stops_at_last_block() {
    let last = max_block() - 1;
    let w = tags_at(max_block() - 3, 0, 0);
    assert!(holds(&w, WindowHit::Fresh(last)), "block 2^19 - 1 is held");
    assert!(holds(&w, WindowHit::Fresh(last - 1)));
    assert!(
        holds(&w, WindowHit::Fresh(last - 2)),
        "block b is held (R7-C7)"
    );
    assert_eq!(w.len(), 3, "blocks 2^19 - 3 to 2^19 - 1 only");
}

/// R7-01 check (1), line 605 "If j' > b + 1, set b := j' ... Otherwise change
/// no position": with b = j - 1, RESYNC(j) moves nothing and RESYNC(j + 1)
/// then moves b to j + 1; with b = j, RESYNC(j + 1) moves nothing.
pub fn m3_receiver_after_two_resyncs() {
    let p = p();
    let j = 10u32;
    let first = on_resync(
        &p,
        &rr(0, 0),
        0,
        j - 1,
        WindowHit::Fresh(j),
        &fields(j, 0, false),
    );
    assert_eq!(
        first,
        Ok((rr(j, j), ResyncReceipt::Accepted { jump_to: None })),
        "b = j - 1, RESYNC(j)"
    );
    let second = on_resync(
        &p,
        &rr(j, j),
        0,
        j - 1,
        WindowHit::Fresh(j + 1),
        &fields(j + 1, 0, false),
    );
    assert_eq!(
        second,
        Ok((
            rr(j + 1, j + 1),
            ResyncReceipt::Accepted {
                jump_to: Some(j + 1)
            }
        )),
        "then RESYNC(j + 1) moves b to j + 1"
    );
    let at_j = on_resync(
        &p,
        &rr(0, 0),
        0,
        j,
        WindowHit::Fresh(j + 1),
        &fields(j + 1, 0, false),
    );
    assert_eq!(
        at_j,
        Ok((rr(j + 1, j + 1), ResyncReceipt::Accepted { jump_to: None })),
        "b = j, RESYNC(j + 1)"
    );
}

/// R7-08 (i): "A RESYNC is valid only if its epoch equals the epoch of the
/// chain whose resync entry opened it and its block equals that entry's block;
/// otherwise M-07"; line 605 "j' >= 2^19, drop (M-07)"; a kept hit with
/// matching fields reopens and changes nothing.
pub fn m3_resync_plaintext_must_match_entry() {
    let p = p();
    let st = rr(4, 4);
    let ok = |f: ResyncFields| on_resync(&p, &st, 0, 2, WindowHit::Fresh(9), &f);
    assert!(
        ok(fields(9, 0, false)).is_ok(),
        "matching fields are accepted"
    );
    let mut other_epoch = fields(9, 0, false);
    other_epoch.epoch = 1;
    assert_eq!(
        ok(other_epoch),
        Err(FailureId::M07),
        "epoch other than the chain's"
    );
    assert_eq!(
        ok(fields(10, 0, false)),
        Err(FailureId::M07),
        "block other than the entry's"
    );
    assert_eq!(
        ok(fields(8, 0, false)),
        Err(FailureId::M07),
        "block other than the entry's"
    );
    let beyond = on_resync(
        &p,
        &st,
        0,
        2,
        WindowHit::Fresh(9),
        &fields(max_block(), 0, false),
    );
    assert_eq!(beyond, Err(FailureId::M07), "block at 2^19");
    let kept = on_resync(&p, &st, 0, 2, WindowHit::Kept(4), &fields(4, 0, true));
    assert_eq!(
        kept,
        Ok((st, ResyncReceipt::ReopenedKept)),
        "kept entry reopens, nothing changes"
    );
    let mut kept_bad = fields(4, 0, true);
    kept_bad.epoch = 3;
    assert_eq!(
        on_resync(&p, &st, 0, 2, WindowHit::Kept(4), &kept_bad),
        Err(FailureId::M07),
        "a kept hit whose plaintext names another epoch"
    );
}

/// R7-04: "reaching BK_(j') takes j' - b - 2 chain steps (at most 254) and
/// holding the look-ahead for the new position takes j' - b (at most 256)" one
/// `Expand` of chain/next per block, plus the entries of blocks j' and j' + 1
/// (§7.5 look-ahead, counted by `RecvChain::expands`); `WindowTags::build`
/// costs at most window + 2 derivations (line 604 as amended by R7-C7: "257
/// Expand calls plus the kept entry"; adjusted 2026-11-26 from window + 1),
/// and at b = 5, r = 0, k = 3 exactly that: blocks 5 to 261 and k.
pub fn m3_jump_walk_bound() {
    let top = window();
    let w = tags_at(5, 0, 3);
    assert!(
        w.expands() <= u64::from(top) + 2,
        "build: {} derivations",
        w.expands()
    );
    assert_eq!(
        w.len(),
        top as usize + 2,
        "b 5, r 0, k 3: 257 fresh tags and k (R7-C7)"
    );
    assert!(
        w.expands() >= w.len() as u64,
        "one derivation per held tag at least"
    );
    let b = 7u32;
    let mut chain: RecvChain = recv_chain(DIR, b);
    let before = chain.expands();
    let mut skipped = Skipped::new();
    chain.jump_to(b + top, &mut skipped).unwrap();
    let walk = chain.expands() - before;
    let bound = u64::from(top) + 2 * u64::from(entries_per_block());
    assert!(walk <= bound, "jump to b + 256 cost {walk} > {bound}");
    assert_eq!(chain.current_block(), b + top);
}

/// R7-29 (MR-1), G12: "k is cleared in the commit that accepts a DATA,
/// DATA_RK, CHUNK or ACK frame from an entry of block k or a later block of
/// that chain, and not by a frame from an earlier block" (W5 first case).
pub fn m3_late_frame_does_not_drop_kept_entry() {
    let st = rr(240, 240);
    for block in [0u32, 1, 7, 100, 239] {
        assert_eq!(
            on_message_frame(&st, block),
            st,
            "a late frame from block {block} < k"
        );
    }
    // W5 first case at session level: R opens I's flagged RESYNC(240) (b
    // jumps to 240, k = 240) and replies; a DATA frame I sealed long before
    // arrives late and opens under a skipped key of block 1; k stays, and the
    // next retransmission of RESYNC(240) reopens and is answered (the late
    // frame reset the limiter, line 606).
    let mut pr = pair();
    let capped = resync(DIR, fields(240, 0, true));
    let out = must(pr.r.recv(&capped), "RESYNC(240)");
    assert_eq!(out.frames.len(), 1, "the rule (f) reply");
    assert_eq!(pr.r.stored().hot.recv_resync, rr(240, 240), "r = k = 240");
    let late = must(pr.r.recv(&data(DIR, 1, 7, b"late")), "late DATA (1, 7)");
    assert!(late.deliver.is_some(), "the late frame is delivered");
    assert_eq!(pr.r.stored().hot.recv_resync.kept, 240, "k kept (R7-29)");
    let again = must(pr.r.recv(&capped), "retransmission of RESYNC(240)");
    assert_eq!(
        again.frames.len(),
        1,
        "the kept entry reopens and owes a reply"
    );
    assert!(
        matches!(seen("r2i", &again.frames[0]), Seen::Resync { .. }),
        "the reply is a RESYNC"
    );
}

/// G12: a message frame from block k or later clears k (and leaves r).
pub fn m3_kept_entry_dropped_by_frame_at_or_after_its_block() {
    let st = rr(240, 240);
    for block in [240u32, 241, 300] {
        assert_eq!(
            on_message_frame(&st, block),
            rr(240, 0),
            "frame from block {block} >= k"
        );
    }
    assert_eq!(
        on_message_frame(&rr(9, 0), 12),
        rr(9, 0),
        "nothing kept: unchanged"
    );
}
