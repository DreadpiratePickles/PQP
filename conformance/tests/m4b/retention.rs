//! M4b retention units of plan 2026-11-21, 4.3 (§7.5 lines 586 and 590,
//! R7-07, R7-05 and G14 of rulings Part 3): the previous epoch's receive
//! chain kept after the first frame of a new epoch, its entries counted with
//! the skipped rows, the end of retention at the 64th frame or at the next
//! epoch secret, the stored count, and the erasure of `RSK` with its chain.
//! Two `Session`s from `establish_full`, real stores, power loss and `load`;
//! fixtures in `m4b/rules.rs`. Expected entries are the test's own (§7.2
//! with the §3 labels); erasure is checked on the decoded records and with
//! `contains` on the stored plaintexts.

use std::collections::BTreeSet;

use cairn_core::session::SessionState;
use cairn_core::Role;

use crate::f0s;
use crate::m3s::{self, Side};
use crate::rules::{
    ck, cold_programs, duo, entry_at, forward, hot_programs, in_records, is_m03, keys0, log_len,
    recv_of, retained, rsk, send, send_norng, step_to_1, talk, until_proposal, Duo,
};

const SPEC: &str = include_str!("../../../docs/spec/cairn-wire-v0.3.md");

/// Line 586: "A contact holds at most 64 skipped entries across all its live
/// and retained chains".
fn cap() -> usize {
    let n = m3s::number_after("A contact holds at most ");
    assert!(SPEC.contains(&format!(
        "A contact holds at most {n} skipped entries across all its live and retained chains"
    )));
    usize::try_from(n).unwrap()
}

/// Line 590: "retained until 64 frames have been accepted in the new epoch"
/// (R7-07 item 3: the 64th frame, counting the one that made the epoch current).
fn retention_frames() -> usize {
    let n = m3s::number_after("is retained until ");
    assert!(SPEC.contains(&format!(
        "is retained until {n} frames have been accepted in the new epoch"
    )));
    usize::try_from(n).unwrap()
}

fn e() -> u32 {
    m3s::entries_per_block()
}

/// R (Wait at 0, nothing heard) seals one block and one frame more under
/// epoch 0; only the last message frame, entry (1, 0), reaches I. I then
/// holds the 32 entries of R's block 0 as skipped rows of epoch 0 and the
/// unused entries (1, 1) to (1, 31) in its epoch-0 chain.
fn r_epoch0_with_losses(d: &mut Duo) {
    let mut last = None;
    for k in 0..=e() {
        let rel = send(&mut d.r, format!("r0 {k}").as_bytes(), "R in epoch 0");
        last = Some(f0s::message_frames(&rel).pop().unwrap());
    }
    let got = m3s::must(d.i.recv(&last.unwrap()), "I reads R's (1, 0)");
    assert_eq!(
        f0s::delivered(&got).as_deref(),
        Some(format!("r0 {}", e()).as_bytes())
    );
    let st = d.i.stored();
    let rows = st.hot.skipped.tags().iter().filter(|r| r.1 == 0).count();
    assert_eq!(
        rows,
        e() as usize,
        "premise: I skipped R's block 0 of epoch 0"
    );
    assert_eq!(
        st.hot.recv.current_block(),
        1,
        "premise: I's epoch-0 b is 1"
    );
}

/// The (epoch, counter) of every entry counted toward the cap: the retained
/// chain's stored entries (block b) and the skipped rows. Each tag is checked
/// against the test's entry of R's chain of that epoch (`ck_of`).
fn counted(st: &SessionState, ck_of: &dyn Fn(u32) -> [u8; 32], what: &str) -> BTreeSet<(u32, u32)> {
    let mut out = BTreeSet::new();
    if let Some(o) = retained(st) {
        let epoch = o.chain.epoch();
        let b = o.chain.current_block();
        for (tag, at) in o.chain.tags() {
            if at.ahead != 0 {
                continue;
            }
            let want = m3s::tag_of(&entry_at(&ck_of(epoch), b, at.index));
            assert_eq!(tag, want, "{what}: retained entry ({b}, {})", at.index);
            assert!(out.insert((epoch, b * e() + u32::from(at.index))));
        }
    }
    for (tag, epoch, counter) in st.hot.skipped.tags() {
        let (j, i) = (counter / e(), (counter % e()) as u8);
        let want = m3s::tag_of(&entry_at(&ck_of(epoch), j, i));
        assert_eq!(tag, want, "{what}: skipped row ({epoch}, {counter})");
        assert!(out.insert((epoch, counter)), "{what}: one row per entry");
    }
    out
}

/// Line 586 read over the retained chain and the skipped rows together: keep
/// the `cap` entries that are not "the lowest counter in the oldest epoch",
/// i.e. the largest (epoch, counter) pairs. Newcomers here are always of the
/// newest epoch, so R7-09's open case (the newcomer is the oldest) never arises.
fn model(all: &BTreeSet<(u32, u32)>, cap: usize) -> BTreeSet<(u32, u32)> {
    all.iter().rev().take(cap).copied().collect()
}

fn range(epoch: u32, j: u32, from: u32, to: u32) -> BTreeSet<(u32, u32)> {
    (from..=to).map(|i| (epoch, j * e() + i)).collect()
}

/// Unit `m4-retention-across-epochs` (plan 4.3 "Rules"; §7.5 line 590;
/// R7-07 items 1 and 2; e7, e7b): after the first frame under c + 1 is
/// accepted, a late frame under c opens and is delivered, once. (e7) At the
/// proposer: R's epoch-0 DATA, delayed past R's first epoch-1 frame. (e7b)
/// At the acceptor: I's repeated DATA_RK under 0, delayed past I's first
/// epoch-1 frame (the Turn/RX_P(c-1) echo row).
pub fn m4_retention_across_epochs() {
    // e7.
    let mut d = duo();
    let late = f0s::message_frames(&send(&mut d.r, b"late-epoch-0", "R in epoch 0"));
    step_to_1(&mut d);
    talk(&mut d.r, &mut d.i, b"epoch-1", "R's first frame under 1");
    let st = d.i.stored();
    assert_eq!(
        st.hot.recv.epoch(),
        1,
        "e7: epoch 1 is I's current receive chain"
    );
    assert_eq!(
        retained(&st).map(|o| o.chain.epoch()),
        Some(0),
        "e7: epoch 0 retained"
    );
    forward(
        &late,
        &mut d.i,
        b"late-epoch-0",
        "e7: the late frame under 0",
    );
    let again = d.i.recv(late.last().unwrap());
    assert!(is_m03(&again), "e7: delivered once, then no tag: {again:?}");

    // e7b.
    let mut d = duo();
    step_to_1(&mut d);
    let reply = f0s::message_frames(&send(&mut d.r, b"epoch-1", "R's reply under 1"));
    let late = f0s::message_frames(&send(&mut d.i, b"late", "I repeats under 0"));
    assert!(
        crate::rules::is_rk(late.last().unwrap()),
        "e7b: a DATA_RK repeat"
    );
    forward(&reply, &mut d.i, b"epoch-1", "e7b: I switches");
    talk(
        &mut d.i,
        &mut d.r,
        b"first-under-1",
        "e7b: I's first frame under 1",
    );
    let st = d.r.stored();
    assert_eq!(
        st.hot.recv.epoch(),
        1,
        "e7b: epoch 1 is R's current receive chain"
    );
    assert_eq!(
        retained(&st).map(|o| o.chain.epoch()),
        Some(0),
        "e7b: epoch 0 retained"
    );
    forward(&late, &mut d.r, b"late", "e7b: the late DATA_RK under 0");
    let again = d.r.recv(late.last().unwrap());
    assert!(
        is_m03(&again),
        "e7b: delivered once, then no tag: {again:?}"
    );
}

/// Unit `m4-retained-entries-count-toward-skipped-cap` (plan 4.3 "Rules";
/// line 586 cap and eviction, line 590; plan 1.1 "other receive chains"):
/// at I, the retained epoch-0 chain's stored entries plus the skipped rows
/// never exceed the cap read from line 586, and each entry beyond it evicts
/// the lowest counter of the oldest epoch across both: first epoch-0 skipped
/// rows, then the retained chain's own entries, never an epoch-1 row while
/// an epoch-0 entry is held. The survivors open, the evicted find no tag.
pub fn m4_retained_entries_count_toward_skipped_cap() {
    let cap = cap();
    let mut d = duo();
    r_epoch0_with_losses(&mut d);
    let (k1, _) = step_to_1(&mut d);
    let k0 = keys0();
    let ck_of = move |epoch: u32| match epoch {
        0 => ck(&k0, Role::R),
        1 => ck(&k1, Role::R),
        other => panic!("no chain of epoch {other} expected"),
    };
    // R (Turn at 1, no entropy source: it never proposes, R-04) seals blocks
    // 0, 1 and 2 of epoch 1; only (0, 0), (1, 0) and (2, 0) reach I.
    let mut sent = Vec::new();
    for k in 0..(2 * e() + 1) {
        let body = format!("r1 {k}").into_bytes();
        let frames = f0s::message_frames(&send_norng(&mut d.r, &body, "R in epoch 1"));
        sent.push((frames.last().unwrap().clone(), body));
    }
    let mut all = range(0, 0, 0, e() - 1);
    all.extend(range(0, 1, 1, e() - 1));
    let mut evicted_rounds = Vec::new();
    for j in 0..=2u32 {
        let (frame, body) = &sent[(j * e()) as usize];
        let got = m3s::must(d.i.recv(frame), "I reads R's (j, 0) of epoch 1");
        assert_eq!(f0s::delivered(&got).as_deref(), Some(&body[..]));
        if j > 0 {
            all.extend(range(1, j - 1, 1, e() - 1));
        }
        let want = model(&all, cap);
        let what = format!("after (1, {j}, 0)");
        let st = d.i.stored();
        assert_eq!(
            retained(&st).map(|o| o.chain.epoch()),
            Some(0),
            "{what}: retained"
        );
        let got = counted(&st, &ck_of, &what);
        assert!(
            got.len() <= cap,
            "{what}: {} counted entries exceed {cap}",
            got.len()
        );
        assert_eq!(got, want, "{what}: the held set (line 586 across both)");
        evicted_rounds.push(all.len().saturating_sub(cap));
    }
    assert_eq!(
        evicted_rounds[0], 0,
        "premise: no eviction when the chain is retained"
    );
    assert!(
        evicted_rounds[1] > 0 && evicted_rounds[2] > 0,
        "premise: two eviction rounds"
    );
    let final_set = model(&all, cap);
    assert!(
        final_set.contains(&(0, e() + e() - 1)) && !final_set.contains(&(0, e() + 1)),
        "premise: the second round evicts retained entries and keeps the highest"
    );
    // Evicted entries find no tag; survivors open (I is in Wait at 1).
    for (j, i) in [(0u32, 0u8), (1, 1)] {
        let frame = crate::limit::data_under(&entry_at(&ck(&k0, Role::R), j, i), b"evicted");
        let got = d.i.recv(&frame);
        assert!(is_m03(&got), "evicted epoch-0 entry ({j}, {i}): {got:?}");
    }
    for (keys, epoch, j, i) in [(&k0, 0u32, 1u32, (e() - 1) as u8), (&k1, 1, 0, 5)] {
        let frame = crate::limit::data_under(&entry_at(&ck(keys, Role::R), j, i), b"kept");
        let got = m3s::must(d.i.recv(&frame), &format!("kept ({epoch}, {j}, {i}) opens"));
        assert_eq!(f0s::delivered(&got).as_deref(), Some(&b"kept"[..]));
    }
}

/// Unit `m4-retention-ends-at-64-or-next-step` (plan 4.3 "Rulings Part 4";
/// R7-07 item 3; line 590): (A) at I, the retained epoch-0 chain and every
/// epoch-0 skipped row are held after 63 counted frames and erased in the
/// commit of the 64th (64 read from line 590), counting the frame that made
/// epoch 1 current, fresh RESYNCs and a late frame under the retained epoch
/// (open-point ruling), and not a reopened kept RESYNC, which commits
/// nothing; (B) at R, the commit of its proposal for epoch 2 erases them
/// (a further epoch secret, before 64); (C) at I, the commit accepting that
/// proposal erases them. Afterwards frames under epoch-0 entries find no tag.
pub fn m4_retention_ends_at_64_or_next_step() {
    let n64 = retention_frames();
    let k0 = keys0();
    let epoch0_gone = |x: &Side, what: &str| {
        let st = x.stored();
        assert!(retained(&st).is_none(), "{what}: no retained chain");
        assert!(recv_of(&st, 0).is_none(), "{what}: no chain of epoch 0");
        let rows = st.hot.skipped.tags().iter().filter(|r| r.1 == 0).count();
        assert_eq!(rows, 0, "{what}: no skipped row of epoch 0");
    };
    let epoch0_held = |x: &Side, what: &str| {
        let st = x.stored();
        assert_eq!(
            retained(&st).map(|o| o.chain.epoch()),
            Some(0),
            "{what}: retained"
        );
        let rows = st.hot.skipped.tags().iter().filter(|r| r.1 == 0).count();
        assert!(rows > 0, "{what}: epoch-0 skipped rows held");
    };

    // (A) The 64th frame.
    let mut d = duo();
    r_epoch0_with_losses(&mut d);
    step_to_1(&mut d);
    let (mut count, mut k) = (0usize, 0u32);
    let (mut kept_reopened, mut late_counted) = (false, false);
    'frames: loop {
        k += 1;
        assert!(k < 200, "(A): no end of retention");
        let body = format!("r1 {k}").into_bytes();
        let frames = f0s::message_frames(&send_norng(&mut d.r, &body, "R in epoch 1"));
        for frame in &frames {
            if count > 0 {
                epoch0_held(&d.i, &format!("(A) after {count} frames"));
            }
            m3s::must(d.i.recv(frame), &format!("(A) frame {}", count + 1));
            count += 1;
            if count == n64 {
                break 'frames;
            }
            if f0s::is_resync(frame) && !kept_reopened {
                let (mark, before) = (log_len(&d.i), d.i.records());
                let got = m3s::must(d.i.recv(frame), "(A) the kept RESYNC again");
                assert!(got.deliver.is_none() && got.frames.is_empty());
                assert_eq!(
                    hot_programs(&d.i, mark),
                    0,
                    "(A) a reopened kept RESYNC commits nothing"
                );
                assert_eq!(log_len(&d.i), mark, "(A) nothing written to the medium");
                assert_eq!(d.i.records(), before, "(A) the records are unchanged");
                kept_reopened = true;
            }
        }
        if count >= 10 && !late_counted {
            // Open-point ruling: a frame accepted under the retained epoch counts.
            let late = crate::limit::data_under(&entry_at(&ck(&k0, Role::R), 1, 5), b"late");
            let got = m3s::must(d.i.recv(&late), "(A) a late frame under epoch 0");
            assert_eq!(f0s::delivered(&got).as_deref(), Some(&b"late"[..]));
            count += 1;
            late_counted = true;
        }
    }
    assert!(
        kept_reopened,
        "premise: R sealed a RESYNC in epoch 1 (rule (b))"
    );
    epoch0_gone(&d.i, "(A) the commit of frame 64");
    for (j, i) in [(1u32, 6u8), (0, 3)] {
        let frame = crate::limit::data_under(&entry_at(&ck(&k0, Role::R), j, i), b"after");
        let got = d.i.recv(&frame);
        assert!(
            is_m03(&got),
            "(A) epoch-0 entry ({j}, {i}) after retention: {got:?}"
        );
    }

    // (B) and (C) The next epoch secret.
    let mut d = duo();
    r_epoch0_with_losses(&mut d);
    step_to_1(&mut d);
    talk(&mut d.r, &mut d.i, b"r1", "R's first frame under 1");
    talk(&mut d.i, &mut d.r, b"i1", "I's first frame under 1");
    epoch0_held(&d.i, "(C) before");
    epoch0_held(&d.r, "(B) before (R skipped I's block 0 at the hello)");
    let p = until_proposal(&mut d.r, &mut d.i, "R in epoch 1");
    epoch0_gone(&d.r, "(B) R's proposal commit");
    let count = usize::from(d.i.stored().hot.counters.retention);
    assert!(
        count < n64,
        "premise: I counted {count} frames, fewer than {n64}"
    );
    epoch0_held(&d.i, "(C) before the proposal is accepted");
    forward(&p.frames, &mut d.i, &p.body, "I accepts epoch 2");
    epoch0_gone(&d.i, "(C) I's acceptance commit");
    let got = d.i.recv(&crate::limit::data_under(
        &entry_at(&ck(&k0, Role::R), 1, 7),
        b"x",
    ));
    assert!(is_m03(&got), "(C) epoch-0 entry at I: {got:?}");
    let got = d.r.recv(&crate::limit::data_under(
        &entry_at(&ck(&k0, Role::I), 0, 3),
        b"x",
    ));
    assert!(is_m03(&got), "(B) epoch-0 skipped entry at R: {got:?}");
}

/// Unit `m4-retention-count-starts-with-first-frame-and-is-stored` (plan 4.3
/// "Rulings Part 4"; R7-07 item 3; plan 1.1 session counters): the stored hot
/// `retention` is 1 in the commit of the frame that made epoch 1 current and
/// the number of frames counted after every later one; it changes with no
/// cold program; a power loss and `load` keep it, and the retained chain is
/// still erased at exactly the 64th frame after the reboot.
pub fn m4_retention_count_starts_with_first_frame_and_is_stored() {
    let n64 = retention_frames();
    let mut d = duo();
    step_to_1(&mut d);
    talk(&mut d.r, &mut d.i, b"r1", "R's first frame under 1");
    let st = d.i.stored();
    assert_eq!(st.hot.recv.epoch(), 1, "epoch 1 is current");
    assert!(retained(&st).is_some(), "epoch 0 retained");
    assert_eq!(st.hot.counters.retention, 1, "the first frame is counted");
    let (mut count, mut k, mut rebooted) = (1usize, 0u32, false);
    'frames: loop {
        k += 1;
        assert!(k < 200, "no end of retention");
        let body = format!("r1 {k}").into_bytes();
        let frames = f0s::message_frames(&send_norng(&mut d.r, &body, "R in epoch 1"));
        for frame in &frames {
            let mark = log_len(&d.i);
            m3s::must(d.i.recv(frame), &format!("frame {}", count + 1));
            count += 1;
            let st = d.i.stored();
            assert_eq!(
                cold_programs(&d.i, mark),
                0,
                "frame {count}: the count is hot"
            );
            if count == n64 {
                assert!(
                    retained(&st).is_none(),
                    "erased at frame {n64} after the reboot"
                );
                break 'frames;
            }
            assert!(retained(&st).is_some(), "retained after {count} frames");
            assert_eq!(
                usize::from(st.hot.counters.retention),
                count,
                "stored count"
            );
            if count >= 40 && !rebooted {
                m3s::must(d.i.reboot(), "I reboots");
                let st = d.i.stored();
                assert_eq!(
                    usize::from(st.hot.counters.retention),
                    count,
                    "after the reboot"
                );
                rebooted = true;
            }
        }
    }
    assert!(rebooted);
}

/// Unit `m4-rsk-erased-with-chain` (plan 4.3 "Moved from M3"; G14, R7-05,
/// R7-07 item 2; plan 1.1 hot table erasure points): the old sending chain's
/// `RSK` is absent from both stored plaintexts from the commit of the switch
/// (R at the acceptance, I at its first epoch-1 receipt), and the retained
/// chain's `RSK` from the commit that makes it retained (I and R), checked
/// with `contains` and on the decoded record, also after a reboot; the
/// current chains' `RSK`s, the test's own, are present.
pub fn m4_rsk_erased_with_chain() {
    let k0 = keys0();
    let mut d = duo();
    for (x, what) in [(&d.i, "I"), (&d.r, "R")] {
        for sender in [Role::I, Role::R] {
            assert!(
                in_records(x, &rsk(&k0, sender)).0,
                "premise: {what} holds RSK_{sender:?},0"
            );
        }
    }
    let (k1, _) = step_to_1(&mut d);
    assert_eq!(
        in_records(&d.r, &rsk(&k0, Role::R)),
        (false, false),
        "R: old sending RSK"
    );
    assert!(
        in_records(&d.r, &rsk(&k1, Role::R)).0,
        "R: new sending RSK in hot"
    );
    assert!(
        in_records(&d.r, &rsk(&k0, Role::I)).0,
        "R: current epoch-0 receive RSK kept"
    );
    talk(&mut d.r, &mut d.i, b"r1", "R's first frame under 1");
    assert_eq!(
        in_records(&d.i, &rsk(&k0, Role::I)),
        (false, false),
        "I: old sending RSK"
    );
    assert_eq!(
        in_records(&d.i, &rsk(&k0, Role::R)),
        (false, false),
        "I: retained chain's RSK"
    );
    for sender in [Role::I, Role::R] {
        assert!(
            in_records(&d.i, &rsk(&k1, sender)).0,
            "I: RSK_{sender:?},1 in hot"
        );
    }
    talk(&mut d.i, &mut d.r, b"i1", "I's first frame under 1");
    assert_eq!(
        in_records(&d.r, &rsk(&k0, Role::I)),
        (false, false),
        "R: retained chain's RSK"
    );
    for (x, what) in [(&mut d.i, "I"), (&mut d.r, "R")] {
        m3s::must(x.reboot(), "reboot");
        let st = x.stored();
        let o = retained(&st).unwrap_or_else(|| panic!("{what}: retained chain"));
        assert!(
            o.resync.is_none(),
            "{what}: a retained chain has no resync part (G14)"
        );
        for sender in [Role::I, Role::R] {
            assert_eq!(
                in_records(x, &rsk(&k0, sender)),
                (false, false),
                "{what} after a reboot: RSK_{sender:?},0"
            );
        }
    }
}
