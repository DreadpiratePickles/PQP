//! M3 sender rules at the machine level (plan 2026-11-21, 4.2 "Sender rules",
//! `m3/sender.rs`): `resync::{gate, is_capped, fresh_block, decide,
//! on_peer_ack}` with `ResyncParams::spec()` (checked against the text by
//! `support::p()`), plus the session-level halves some lines name, and the
//! S1 unit `m3-rule-b-at-every-block-start`.
//!
//! Expected values come from §7.6 (lines 600 to 605) and rulings G2 to G7,
//! never from the code under test.

use cairn_core::resync::{
    decide, fresh_block, gate, is_capped, on_peer_ack, DecisionPoint, MessageGate, Report,
    ResyncDecision, ResyncRule, RuleSet, SendResync, SendView,
};
use cairn_core::FrameType;

use crate::support::*;

use DecisionPoint::{BlockStart, Load, Poll, Reply};
use ResyncRule::{Boot, Capped, Hello, PeerBehind, QuietBlock, ReportStale};

/// `Some((block, capped, report, rules))` for a `Fresh` decision.
fn fresh(d: ResyncDecision) -> Option<(u32, bool, Report, RuleSet)> {
    match d {
        ResyncDecision::Fresh {
            block,
            capped,
            report,
            rules,
        } => Some((block, capped, report, rules)),
        _ => None,
    }
}

fn decide_with(
    v: &SendView,
    st: &SendResync,
    owed: RuleSet,
    heard: bool,
    rep: Report,
    at: DecisionPoint,
) -> ResyncDecision {
    let p = p();
    decide(&p, v, st, &ram_for(owed, heard), rep, owed, at)
}

/// The natural decision point of a rule owed on its own (plan 1.7: (a) at
/// load, (b), (d) and (g) at a block start, (c) and (f) after a receipt).
fn point_of(rule: ResyncRule) -> DecisionPoint {
    match rule {
        Boot => Load,
        QuietBlock | Hello | PeerBehind => BlockStart,
        ReportStale | ResyncRule::Reply => Reply,
        Capped => Poll,
    }
}

/// §7.6 "Sending a RESYNC" (line 600): "A RESYNC always announces the block it
/// starts, and never block 0 ... a sender at position (0, 0) of a chain moves
/// to block 1 first"; G5 "At (0, 0): block 1"; G3.
pub fn m3_never_announces_block_zero() {
    let p = p();
    assert_eq!(
        fresh_block(&p, &at_start(0), &st0()),
        Some(1),
        "(0, 0) announces 1"
    );
    for rule in [Hello, ResyncRule::Reply, ReportStale] {
        let d = decide_with(
            &at_start(0),
            &st0(),
            rules(&[rule]),
            false,
            report(3),
            point_of(rule),
        );
        let (block, ..) = fresh(d).unwrap_or_else(|| panic!("{rule:?} at (0, 0): {d:?}"));
        assert_eq!(block, 1, "{rule:?} at (0, 0) announces block 1, never 0");
    }
}

/// Line 600: "If the sender is in the middle of block j0, it first moves to
/// block j = j0 + 1 (the rest of j0 is skipped ...); its next message frame is
/// entry (j, 0)"; G5 first item. Session half: a rule (f) reply sealed in the
/// middle of block 0 announces block 1 and the next message is (1, 0).
pub fn m3_mid_block_skips_to_next() {
    let p = p();
    let epb = entries_per_block();
    for j0 in [0u32, 1, 7, 100, 300] {
        for used in [1u32, 5, epb - 1] {
            let v = mid(j0, used);
            let st = if j0 > 1 {
                st_after(j0 - 1, 0, true, 0)
            } else {
                st0()
            };
            assert_eq!(fresh_block(&p, &v, &st), Some(j0 + 1), "mid({j0}, {used})");
        }
    }
    // Session: R seals (0,0), (0,1), (0,2); I's flagged RESYNC owes a reply.
    let mut pr = pair();
    for n in 0..3u8 {
        let out = must(pr.r.send(&[n + 1]), "send_message");
        assert_eq!(
            out.frames.len(),
            1,
            "R's send {n}: one DATA (no rule at block 0)"
        );
        assert_eq!(
            as_message("r2i", &out.frames[0], "R's send"),
            (FrameType::Data, 0, n)
        );
    }
    let out = must(pr.r.recv(&resync("i2r", fields(1, 0, true))), "on_frame");
    assert_eq!(
        out.frames.len(),
        1,
        "one reply to the flagged RESYNC (rule (f))"
    );
    let (j, f) = as_resync("r2i", &out.frames[0], "the reply");
    assert_eq!(
        (j, f.block),
        (1, 1),
        "the reply mid-block (0, 3) announces block 1"
    );
    let out = must(pr.r.send(b"next"), "send_message");
    assert_eq!(
        out.frames.len(),
        1,
        "block 1 was announced: no second RESYNC"
    );
    assert_eq!(
        as_message("r2i", &out.frames[0], "next message"),
        (FrameType::Data, 1, 0),
        "the next message entry is (j0 + 1, 0)"
    );
}

/// G5 third item (R7-01): "At position (a, 0) with F current (the block was
/// announced and nothing has been sealed in it): block a + 1"; f03, e14 (a
/// resync entry is never used for two plaintexts). Session half: two fresh
/// replies in a row announce blocks 1 and 2.
pub fn m3_fresh_resync_at_announced_block_moves_on() {
    let p = p();
    for a in [1u32, 5, 100, cap() - 1] {
        for v in announced_start(a) {
            let st = st_after(a, 0, false, 0);
            assert_eq!(
                fresh_block(&p, &v, &st),
                Some(a + 1),
                "(a, 0) with F current, a = {a}: {v:?}"
            );
        }
        // After a reboot the chain stands at lease a + 1, not announced.
        let st = st_after(a, 0, false, 0);
        assert_eq!(
            fresh_block(&p, &at_start(a + 1), &st),
            Some(a + 1),
            "after a boot, a = {a}"
        );
    }
    // Session (e14): R replies to I's flagged RESYNC(1) with RESYNC(1); a
    // second flagged RESYNC(2) moves I's chain at R (b = 2), so the next reply
    // is fresh (news), from (1, 0) with F current: block 2.
    let mut pr = pair();
    let first = must(pr.r.recv(&resync("i2r", fields(1, 0, true))), "on_frame");
    assert_eq!(first.frames.len(), 1, "reply to RESYNC(1)");
    let (j1, _) = as_resync("r2i", &first.frames[0], "first reply");
    assert_eq!(j1, 1);
    let second = must(pr.r.recv(&resync("i2r", fields(2, 0, true))), "on_frame");
    assert_eq!(second.frames.len(), 1, "reply to RESYNC(2)");
    let (j2, f2) = as_resync("r2i", &second.frames[0], "second reply");
    assert_eq!(
        (j2, f2.block, f2.ack_block),
        (2, 2, 2),
        "fresh at a + 1, reporting b = 2"
    );
    assert_ne!(
        first.frames[0], second.frames[0],
        "two plaintexts, two entries"
    );
}

/// G2 (R7-02): "A sender is capped when its next message entry is the first
/// entry of a block n with n >= A + 240. A sender in the middle of a block is
/// not capped. This is evaluated from stored state, also directly after a
/// boot"; line 603; v04. `gate` is `Capped` exactly then.
pub fn m3_capped_is_derived_from_stored_state() {
    let p = p();
    let c = cap();
    let epb = entries_per_block();
    for acked in [0u32, 7, 1000] {
        for n in acked + c - 2..=acked + c + 2 {
            let want = n >= acked + c;
            let st_prev = st_after(n - 3, 0, true, acked);
            let mut cases: Vec<(SendView, SendResync, bool, &str)> = vec![
                (
                    at_start(n),
                    st_prev.clone(),
                    want,
                    "block start, not entered",
                ),
                (
                    full(n - 1),
                    st_prev.clone(),
                    want,
                    "all entries of n - 1 used",
                ),
            ];
            for v in announced_start(n) {
                cases.push((
                    v,
                    st_after(n, 0, false, acked),
                    want,
                    "at (a, 0), F current",
                ));
            }
            for used in [1u32, epb - 1] {
                cases.push((mid(n, used), st_prev.clone(), false, "mid-block"));
            }
            for (v, st, want, what) in cases {
                assert_eq!(is_capped(&p, &v, &st), want, "A {acked}, n {n}: {what}");
                let g = gate(&p, &v, &st);
                if want {
                    assert_eq!(g, MessageGate::Capped, "A {acked}, n {n}: {what}");
                } else {
                    assert_eq!(g, MessageGate::Open, "A {acked}, n {n}: {what}");
                }
            }
        }
    }
    // After a reload: a chain booted at lease L with A stored is capped iff
    // L >= A + cap, read from `view()` and from the stored state.
    for acked in [0u32, 2] {
        for lease in [acked + c - 2, acked + c - 1, acked + c] {
            let mut pr = pair();
            must(boot_at(&mut pr.r, lease, acked), "load after the edit");
            let want = lease >= acked + c;
            assert_eq!(
                pr.r.s.view().capped,
                want,
                "view().capped, lease {lease}, A {acked}"
            );
            let state = pr.r.stored();
            let (epoch, block, index) = state.hot.send.position();
            let v = SendView {
                epoch,
                block,
                index: u32::from(index),
                entered: state.hot.send.entered(),
                lease: state.hot.send.send_lease(),
            };
            assert_eq!(
                is_capped(&p, &v, &state.hot.send_resync),
                want,
                "is_capped from the stored state, lease {lease}, A {acked}"
            );
        }
    }
}

/// G4 (R7-02): "A RESYNC that announces block j carries flags = 0x01 if and
/// only if j >= A + 240 at the time it is sealed"; line 603.
pub fn m3_flag_iff_block_at_or_past_a_plus_240() {
    let c = cap();
    let (mut flagged, mut plain) = (0, 0);
    for acked in [0u32, 5] {
        for n in acked + c - 3..=acked + c + 5 {
            let mut cases = vec![
                (at_start(n), st_after(n - 2, 0, true, acked)),
                (mid(n, 3), st_after(n - 1, 0, true, acked)),
                (full(n), st_after(n - 1, 0, true, acked)),
            ];
            for v in announced_start(n) {
                cases.push((v, st_after(n, 0, false, acked)));
            }
            for (v, st) in cases {
                for owed in [
                    rules(&[ResyncRule::Reply]),
                    rules(&[ReportStale]),
                    rules(&[QuietBlock]),
                    rules(&[Boot]),
                    rules(&[ReportStale, ResyncRule::Reply]),
                ] {
                    for at in [Load, BlockStart, Reply, Poll] {
                        if let Some((block, capped, ..)) =
                            fresh(decide_with(&v, &st, owed, false, report(n + 7), at))
                        {
                            assert_eq!(
                                capped,
                                block >= st.acked + c,
                                "flag of Fresh at {block}, A {}",
                                st.acked
                            );
                            if capped {
                                flagged += 1;
                            } else {
                                plain += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(
        flagged > 0 && plain > 0,
        "both kinds were decided ({flagged} flagged, {plain} not)"
    );
}

/// I5 (rulings Part 3): "The first RESYNC a sender seals in a capped period is
/// at a block of at most A + 240", for the three ways of becoming capped:
/// filling block A + 239, a fresh RESYNC that moves there, and a boot whose
/// lease is A + 240; G7 item 1 (rule (e)), G4.
pub fn m3_first_resync_of_capped_period_at_most_a_plus_240() {
    let p = p();
    let c = cap();
    for acked in [0u32, 9] {
        // (1) Block A + 239 filled; F unflagged at an earlier block, m = 1.
        let v = full(acked + c - 1);
        let st = st_after(acked + c - 10, 0, true, acked);
        assert!(is_capped(&p, &v, &st), "filled A + 239: capped");
        for at in [Poll, BlockStart] {
            let (block, capped, _, rules_) =
                fresh(decide_with(&v, &st, NONE, false, report(3), at))
                    .unwrap_or_else(|| panic!("rule (e) seals one fresh RESYNC ({at:?})"));
            assert!(
                block <= acked + c,
                "first of the period at {block} <= A + cap"
            );
            assert!(capped, "flagged (G4)");
            assert!(has(rules_, Capped), "rule (e) is in the rule set");
        }
        // (2) A fresh RESYNC that moves to A + 240: at (A + 239, 0) with F
        // current, unflagged, a rule (f) reply with news.
        for v in announced_start(acked + c - 1) {
            let st = st_after(acked + c - 1, 0, false, acked);
            assert!(!is_capped(&p, &v, &st), "at (A + 239, 0): not capped");
            let (block, capped, ..) = fresh(decide_with(
                &v,
                &st,
                rules(&[ResyncRule::Reply]),
                true,
                report(5),
                Reply,
            ))
            .expect("the reply with news is fresh (G9)");
            assert_eq!(block, acked + c, "it moves to A + 240");
            assert!(capped, "and is flagged (G4)");
        }
        // (3) A boot whose lease is A + 240; F unflagged at A + 239.
        for m in [false, true] {
            let v = at_start(acked + c);
            let st = st_after(acked + c - 1, 0, m, acked);
            assert!(is_capped(&p, &v, &st), "boot at lease A + 240: capped");
            let (block, capped, ..) =
                fresh(decide_with(&v, &st, rules(&[Boot]), false, report(0), Load))
                    .expect("no capped announcement: rule (e) seals (G7 item 1)");
            assert!(
                block <= acked + c,
                "first of the period at {block} <= A + cap"
            );
            assert!(capped, "flagged");
        }
    }
}

/// Line 603: "Fresh RESYNC frames of a capped sender (rules (c), (e) and (f))
/// may use blocks up to j = A + 255 and no further"; G7 item 2; I2.
pub fn m3_fresh_resync_headroom() {
    let p = p();
    let (c, top) = (cap(), headroom_top());
    for acked in [0u32, 4] {
        for a in acked + c..=acked + top + 1 {
            let st = st(a, Some(last(a, 0, 1, true)), false, acked);
            let mut views = announced_start(a).to_vec();
            views.push(at_start(a + 1));
            for v in views {
                assert!(is_capped(&p, &v, &st), "capped at a = {a}");
                let next = fresh_block(&p, &v, &st).expect("a block below 2^19");
                assert_eq!(next, a + 1, "G5 from {v:?}");
                for rule in [ResyncRule::Reply, ReportStale] {
                    let d = decide_with(&v, &st, rules(&[rule]), true, report(9), Reply);
                    if next <= acked + top {
                        let (block, capped, ..) = fresh(d).unwrap_or_else(|| {
                            panic!("{rule:?} with news, block {next} <= A + top: {d:?}")
                        });
                        assert_eq!(block, next);
                        assert!(capped);
                    } else {
                        assert_eq!(
                            d,
                            ResyncDecision::Retransmit,
                            "{rule:?}: block {next} > A + top retransmits F"
                        );
                    }
                }
            }
        }
    }
}

/// G7 (R7-02): a capped sender with a capped announcement seals a fresh
/// RESYNC "only for rule (c) or rule (f), only when there is news, and only if
/// its block (G5) is at most A + 255"; "In every other case nothing is sealed.
/// The sender retransmits F"; line 603's closed list "(rules (c), (e) and (f))".
/// The uncapped counterpart (Stage C review fix 4): with nothing owed, `Poll`
/// on a sender that is not capped decides `Nothing`.
pub fn m3_capped_fresh_only_c_e_f_with_news() {
    let c = cap();
    let acked = 3u32;
    let a = acked + c;
    // F flagged at a, current, reporting (0, 10).
    let st = st(a, Some(last(a, 0, 10, true)), false, acked);
    let mut views = announced_start(a).to_vec();
    views.push(at_start(a + 1));
    for v in views {
        for (rep, news) in [(report(11), true), (report(10), false)] {
            for rule in [Boot, QuietBlock, Hello, PeerBehind] {
                let d = decide_with(&v, &st, rules(&[rule]), false, rep, point_of(rule));
                assert_eq!(
                    d,
                    ResyncDecision::Retransmit,
                    "{rule:?} capped, news {news}: {v:?}"
                );
            }
            for rule in [ReportStale, ResyncRule::Reply] {
                let d = decide_with(&v, &st, rules(&[rule]), true, rep, Reply);
                if news {
                    let (block, capped, r, rs) =
                        fresh(d).unwrap_or_else(|| panic!("{rule:?} with news: {d:?}"));
                    assert_eq!((block, capped), (fresh_block(&p(), &v, &st).unwrap(), true));
                    assert_eq!(r, rep, "it carries the report");
                    assert!(has(rs, rule));
                } else {
                    assert_eq!(
                        d,
                        ResyncDecision::Retransmit,
                        "{rule:?} without news retransmits F"
                    );
                }
            }
            let d = decide_with(&v, &st, NONE, false, rep, Poll);
            assert_eq!(
                d,
                ResyncDecision::Retransmit,
                "capped, nothing owed: F at the carrier's pacing"
            );
        }
    }
    // Not capped, nothing owed: `Poll` seals and retransmits nothing (Stage C
    // review fix 4; G7 applies only while capped, line 603).
    let top = acked + c - 1;
    let cases: [(SendResync, Vec<SendView>, &str); 5] = [
        (
            crate::support::st(0, None, false, acked),
            vec![at_start(0), at_start(6), mid(6, 3), full(6)],
            "no announcement",
        ),
        (
            st_after(5, 4, false, acked),
            announced_start(5).to_vec(),
            "F current at 5, m = 0",
        ),
        (
            st_after(5, 4, true, acked),
            vec![mid(5, 3), full(5), at_start(6), mid(6, 3)],
            "F at 5, m = 1",
        ),
        (
            st_after(top, 4, false, acked),
            announced_start(top).to_vec(),
            "F at A + cap - 1, m = 0",
        ),
        (
            st_after(top, 4, true, acked),
            vec![mid(top, 3)],
            "F at A + cap - 1, m = 1",
        ),
    ];
    for (st, views, what) in cases {
        for v in views {
            assert!(!is_capped(&p(), &v, &st), "{what}, {v:?}: not capped");
            for heard in [false, true] {
                for rep in [report(4), report(9)] {
                    assert_eq!(
                        decide_with(&v, &st, NONE, heard, rep, Poll),
                        ResyncDecision::Nothing,
                        "{what}, {v:?}, heard {heard}, {rep:?}: an uncapped poll with nothing owed seals nothing"
                    );
                }
            }
        }
    }
}

/// G3 (R7-01 check (2)): "No RESYNC is sealed ... for a block of 2^19 or
/// more (line 560); when the next block would be 2^19, the chain is at its
/// limit (R7-33)"; with a = 2^19 - 1 and F current no decision is `Fresh`.
pub fn m3_no_resync_at_2_pow_19() {
    let p = p();
    let last_block = max_block() - 1;
    let st_at = st(
        last_block,
        Some(last(last_block, 0, 1, false)),
        false,
        last_block - 5,
    );
    for v in announced_start(last_block) {
        assert_eq!(
            fresh_block(&p, &v, &st_at),
            None,
            "a = 2^19 - 1, F current: {v:?}"
        );
        for rule in [
            Boot,
            QuietBlock,
            ReportStale,
            Hello,
            Capped,
            ResyncRule::Reply,
            PeerBehind,
        ] {
            for at in [Load, BlockStart, Reply, Poll] {
                let d = decide_with(&v, &st_at, rules(&[rule]), false, report(last_block), at);
                assert!(fresh(d).is_none(), "{rule:?} at {at:?}: {d:?}");
            }
        }
    }
    let st_prev = st(
        last_block - 1,
        Some(last(last_block - 1, 0, 1, false)),
        true,
        last_block - 5,
    );
    for v in [mid(last_block, 4), full(last_block)] {
        assert_eq!(
            fresh_block(&p, &v, &st_prev),
            None,
            "past the last block: {v:?}"
        );
    }
    // The last block itself can still be announced.
    assert_eq!(
        fresh_block(&p, &at_start(last_block), &st_prev),
        Some(last_block)
    );
}

/// G5 last item (R7-02 re-review): "When one accepted frame, or one boot,
/// calls for a RESYNC under more than one rule, one fresh RESYNC is sealed and
/// satisfies them all"; G6 item 1: a RESYNC that announced block j satisfies
/// rules (a), (b) and (d) for block j.
pub fn m3_one_resync_serves_several_rules() {
    let owed = rules(&[Boot, QuietBlock, ResyncRule::Reply]);
    let d = decide_with(
        &at_start(5),
        &st_after(3, 0, true, 0),
        owed,
        false,
        report(2),
        BlockStart,
    );
    let (block, _, _, set) = fresh(d).unwrap_or_else(|| panic!("one Fresh: {d:?}"));
    assert_eq!(block, 5);
    for rule in [Boot, QuietBlock, ResyncRule::Reply] {
        assert!(
            has(set, rule),
            "{rule:?} is served by the one RESYNC: {set:?}"
        );
    }
    // Session: I's first send owes (d) and (b) for block 1: one RESYNC, then
    // the message at (1, 0).
    let mut pr = pair();
    let out = must(pr.i.send(b"hello"), "send_message");
    let got = seen_all("i2r", &out);
    assert_eq!(got.len(), 2, "one RESYNC and the message: {got:?}");
    assert!(matches!(got[0], Seen::Resync { j: 1, .. }), "{got:?}");
    assert_eq!(
        got[1],
        Seen::Message {
            ty: FrameType::Data,
            j: 1,
            i: 0
        }
    );
    // Session: R seals (0, 0), reboots; load seals the boot RESYNC (a) at 1;
    // R's next send at (1, 0) owes (b) for block 1, which that RESYNC serves.
    let mut pr = pair();
    must(pr.r.send(b"x"), "send_message");
    let boot = must(pr.r.reboot(), "load");
    assert_eq!(boot.frames.len(), 1, "the boot RESYNC");
    assert!(matches!(
        seen("r2i", &boot.frames[0]),
        Seen::Resync { j: 1, .. }
    ));
    let out = must(pr.r.send(b"y"), "send_message");
    assert_eq!(
        seen_all("r2i", &out),
        vec![Seen::Message {
            ty: FrameType::Data,
            j: 1,
            i: 0
        }],
        "no second RESYNC for block 1"
    );
}

/// G6 item 1: "Rule (b) is not evaluated at block 0 of a chain" (R7-01
/// proposed wording); line 600.
pub fn m3_rule_b_not_at_block_zero() {
    let d = decide_with(
        &at_start(0),
        &st0(),
        rules(&[QuietBlock]),
        false,
        report(0),
        BlockStart,
    );
    assert_eq!(
        d,
        ResyncDecision::Nothing,
        "rule (b) at block 0 with nothing heard"
    );
    // Control: the same at block 1 owes it.
    let d = decide_with(
        &at_start(1),
        &st0(),
        rules(&[QuietBlock]),
        false,
        report(0),
        BlockStart,
    );
    assert_eq!(fresh(d).map(|f| f.0), Some(1), "rule (b) at block 1: {d:?}");
    // Session: R's first frame, nothing heard, is a lone DATA at (0, 0).
    let mut pr = pair();
    let out = must(pr.r.send(b"first"), "send_message");
    assert_eq!(
        seen_all("r2i", &out),
        vec![Seen::Message {
            ty: FrameType::Data,
            j: 0,
            i: 0
        }]
    );
}

/// Line 605: "raise A to ack_block if ack_epoch equals the receiver's current
/// sending epoch and ack_block is larger"; R7-06; nothing else changes.
pub fn m3_on_receipt_raises_a_only_for_current_epoch() {
    let base = st(4, Some(last(4, 0, 2, false)), true, 5);
    let cases = [
        (
            Report {
                ack_epoch: 0,
                ack_block: 9,
            },
            0,
            9,
        ),
        (
            Report {
                ack_epoch: 0,
                ack_block: 5,
            },
            0,
            5,
        ),
        (
            Report {
                ack_epoch: 0,
                ack_block: 3,
            },
            0,
            5,
        ),
        (
            Report {
                ack_epoch: 1,
                ack_block: 100,
            },
            0,
            5,
        ),
        (
            Report {
                ack_epoch: 2,
                ack_block: 100,
            },
            2,
            100,
        ),
        (
            Report {
                ack_epoch: 1,
                ack_block: 100,
            },
            2,
            5,
        ),
        (
            Report {
                ack_epoch: 3,
                ack_block: 100,
            },
            2,
            5,
        ),
    ];
    for (ack, sending, want) in cases {
        let got = on_peer_ack(&base, ack, sending);
        assert_eq!(got.acked, want, "{ack:?} at sending epoch {sending}");
        assert_eq!(
            (got.announced, got.last, got.sealed_since),
            (base.announced, base.last, base.sealed_since),
            "only A changes"
        );
    }
}

/// S1 finding (`origin/s1/rule-b` 1bacee9, ruling G1, line 602 rule (b)):
/// "the start of a block" is every position whose next entry is entry 0 of a
/// block, also the position after all 32 entries of a block are used, and
/// "heard" is false at each block entry. Machine: `full(j)` is a block start
/// of j + 1. Session: rule (b) fires at natural block starts; a frame heard in
/// block j - 1 suppresses it at j, one heard only in block j - 2 does not.
pub fn m3_rule_b_at_every_block_start() {
    let p = p();
    let c = cap();
    let epb = entries_per_block();
    for j in [0u32, 1, 9] {
        let st = if j > 0 {
            st_after(j, 0, true, 0)
        } else {
            st0()
        };
        assert_eq!(fresh_block(&p, &full(j), &st), Some(j + 1), "full({j})");
        let d = decide_with(
            &full(j),
            &st,
            rules(&[QuietBlock]),
            false,
            report(0),
            BlockStart,
        );
        assert_eq!(
            fresh(d).map(|f| f.0),
            Some(j + 1),
            "rule (b) after block {j} is full: {d:?}"
        );
    }
    assert!(
        is_capped(&p, &full(c - 1), &st_after(c - 2, 0, true, 0)),
        "full(A + cap - 1) is capped"
    );

    let mut pr = pair();
    let send = |pr: &mut Pair, what: &str| seen_all("r2i", &must(pr.r.send(b"r"), what));
    // Block 0: 32 lone DATA frames.
    for i in 0..epb as u8 {
        assert_eq!(
            send(&mut pr, "block 0"),
            vec![Seen::Message {
                ty: FrameType::Data,
                j: 0,
                i
            }]
        );
    }
    // Natural start of block 1, nothing heard: [RESYNC(1), DATA(1, 0)].
    let out = send(&mut pr, "block 1 start");
    assert!(
        matches!(
            out.as_slice(),
            [Seen::Resync { j: 1, .. }, Seen::Message { j: 1, i: 0, .. }]
        ),
        "{out:?}"
    );
    // Heard in block 1 (I's hello).
    let hello = must(pr.i.send(b"i"), "I's first send");
    for f in &hello.frames {
        must(pr.r.recv(f), "R receives I's hello");
    }
    for _ in 1..epb {
        assert_eq!(send(&mut pr, "rest of block 1").len(), 1);
    }
    let out = send(&mut pr, "block 2 start");
    assert_eq!(
        out,
        vec![Seen::Message {
            ty: FrameType::Data,
            j: 2,
            i: 0
        }],
        "heard in block 1"
    );
    for _ in 1..epb {
        assert_eq!(send(&mut pr, "rest of block 2").len(), 1);
    }
    // Nothing heard since block 2 began (heard was cleared when it was entered).
    let out = send(&mut pr, "block 3 start");
    assert!(
        matches!(
            out.as_slice(),
            [Seen::Resync { j: 3, .. }, Seen::Message { j: 3, i: 0, .. }]
        ),
        "{out:?}"
    );
    for _ in 1..epb {
        assert_eq!(send(&mut pr, "rest of block 3").len(), 1);
    }
    // Heard after the last entry of block 3, before block 4 is entered.
    let late = must(pr.i.send(b"i2"), "I's second send");
    must(pr.r.recv(&late.frames[0]), "R receives I's DATA");
    let out = send(&mut pr, "block 4 start");
    assert_eq!(
        out,
        vec![Seen::Message {
            ty: FrameType::Data,
            j: 4,
            i: 0
        }],
        "heard since block 3 began"
    );
}

/// Unit `m3-rule-f-reply-stale-report-is-fresh` (§7.6 line 606, as ruled by
/// G9, R7-03). An uncapped party owes a rule (f) reply. It is F only if F is
/// current, F.ack equals the report (both `ack_epoch` and `ack_block`) and
/// F is unflagged; otherwise it is a fresh RESYNC carrying the report. A
/// differing report is fresh whichever way it differs: a comparison of
/// `ack_block` alone, or `<=` for equality, is wrong. A report of a newer
/// epoch at the same or an older block is reached from M4b on; a lower block
/// of the same epoch is not reachable (I4) and is checked as the rule reads.
/// Stage E mutation P03 (finding M3R-1, 2026-11-24).
pub fn m3_rule_f_reply_stale_report_is_fresh() {
    let acked = 3u32;
    // F current at block 5, reporting (0, 4), unflagged.
    let st_cur = st_after(5, 4, false, acked);
    let views = announced_start(5).to_vec();
    let owed = rules(&[ResyncRule::Reply]);
    // Equal report: F again (G9), in both current views.
    for v in &views {
        let d = decide_with(
            v,
            &st_cur,
            owed,
            true,
            Report {
                ack_epoch: 0,
                ack_block: 4,
            },
            Reply,
        );
        assert_eq!(d, ResyncDecision::Retransmit, "{v:?}: same report: F");
    }
    // Differing reports: fresh, carrying the report, serving the reply rule.
    for rep in [
        Report {
            ack_epoch: 0,
            ack_block: 3,
        }, // stale block
        Report {
            ack_epoch: 1,
            ack_block: 4,
        }, // newer epoch, same block
        Report {
            ack_epoch: 1,
            ack_block: 2,
        }, // newer epoch, older block
        Report {
            ack_epoch: 0,
            ack_block: 5,
        }, // ahead
    ] {
        for v in &views {
            let d = decide_with(v, &st_cur, owed, true, rep, Reply);
            let (_, _, r, rs) = fresh(d).unwrap_or_else(|| panic!("{rep:?}, {v:?}: fresh"));
            assert_eq!(r, rep, "it carries the report");
            assert!(has(rs, ResyncRule::Reply), "the reply rule is served");
        }
    }
    // Not current (a message sealed since F): even an equal report is
    // fresh, never F.
    let st_m = st(0, Some(last(5, 0, 4, false)), true, acked);
    for v in [at_start(5), mid(5, 3)] {
        let d = decide_with(
            &v,
            &st_m,
            owed,
            true,
            Report {
                ack_epoch: 0,
                ack_block: 4,
            },
            Reply,
        );
        assert!(
            fresh(d).is_some(),
            "{v:?}: not current: fresh, not F: {d:?}"
        );
    }
}
