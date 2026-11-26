#![forbid(unsafe_code)]
//! Probes of the C7 oracle review (`stages/03_verify/output/c7_oracle_review.md`),
//! written by the reviewing session, not by the oracle writer. They are not
//! checklist units and are not in `make verify`. Each one asks for a point of
//! ruling R7-C7 (`stages/00_design/output/revision7_rulings.md`, as amended on
//! 2026-11-26) that the ten C7 units do not reach:
//!
//! - `c7_probe_rule_g_not_on_older_report`: item 3 (amended) at the session
//!   level, with a control that shows the probe sees rule (g).
//! - `c7_probe_window_top_with_b_held`: the top of the window (G12, R7-36)
//!   with block b held, which the retired `m3-window-stops-at-last-block`
//!   asserted for the old window.
//! - `c7_probe_build_cost`: the amended cost line, "257 Expand calls plus the
//!   kept entry", which the retired `m3-jump-walk-bound` asserted at 256 + 1.
//!
//! Constants come from the specification through `support`, never from the
//! code under test.

#[path = "m3/support.rs"]
mod support;

use cairn_core::resync::{RecvResync, WindowHit, WindowTags};
use cairn_primitives::SecretBytes;

use support::*;

const I2R: &str = "i2r";

fn window_at(b: u32, opened: u32, kept: u32) -> WindowTags {
    must(
        WindowTags::build(
            &p(),
            &SecretBytes::new(rsk(I2R)),
            b,
            &RecvResync { opened, kept },
        ),
        "WindowTags::build",
    )
}

fn holds(w: &WindowTags, hit: WindowHit) -> bool {
    let j = match hit {
        WindowHit::Fresh(j) | WindowHit::Kept(j) => j,
    };
    w.lookup(resync_tag(I2R, j)).any(|h| h == hit)
}

/// R7-C7 item 3 (amended 2026-11-26): rule (g) acts on the acknowledgement
/// fields of a late RESYNC(b) only where they are ahead of the report already
/// acted on. R is at the start of its announced block 8 (its boot RESYNC), so
/// rule (g), when owed, is served at once by a retransmission of that RESYNC
/// (G6 item 2) and shows in the receipt's release. I's hello reports 6 and is
/// overtaken by DATA (1, 0). With A = 7 held, 6 is older: nothing is released
/// (under the first wording, 8 >= 6 + 2 would owe rule (g)). Control, A = 5:
/// the report is ahead, A rises to 6 and rule (g) is owed (8 >= 6 + 2), so
/// the probe does see rule (g). The state is set through the codec, as in
/// `c7-older-report-changes-nothing`.
pub fn c7_probe_rule_g_not_on_older_report() {
    let report_b = 6u32;
    let r_block = 8u32;
    assert!(
        report_b + behind() <= r_block,
        "premise: the first wording owes (g)"
    );
    for (held, g_owed) in [(7u32, false), (5, true)] {
        let what = format!("A = {held}, report {report_b}, R at block {r_block}");
        let mut q = pair();
        must(recv_at(&mut q.i, report_b), "I's receive chain at b = 6");
        let boot = must(boot_at(&mut q.r, r_block, held), "R at block 8");
        assert_eq!(boot.frames.len(), 1, "{what}: R's boot RESYNC");
        let (bj, _) = as_resync("r2i", &boot.frames[0], "R's boot RESYNC");
        assert_eq!(bj, r_block, "{what}: announced block 8");
        assert!(r_block < held + cap(), "{what}: premise: R is not capped");
        let hello = must(q.i.send(b"m0"), "I's first send");
        assert_eq!(hello.frames.len(), 2);
        let (j, f) = as_resync(I2R, &hello.frames[0], "I's hello");
        assert_eq!((j, f.ack_block), (1, report_b), "{what}: I reports 6");
        let got = must(q.r.recv(&hello.frames[1]), "DATA (1, 0) first");
        assert!(got.frames.is_empty(), "{what}: DATA owes nothing: {got:?}");
        let got = must(q.r.recv(&hello.frames[0]), "the overtaken RESYNC(1)");
        assert_eq!(
            q.r.stored().hot.send_resync.acked,
            held.max(report_b),
            "{what}: A only rises"
        );
        if g_owed {
            assert!(
                !got.frames.is_empty(),
                "{what}: control: rule (g) acts on a report ahead of A"
            );
            for frame in &got.frames {
                assert_eq!(
                    *frame, boot.frames[0],
                    "{what}: control: (g) served by F at (a, 0)"
                );
            }
        } else {
            assert!(
                got.frames.is_empty(),
                "{what}: item 3: rule (g) does not act on an older report: {got:?}"
            );
            // Nor later: the next block start of R owes no RESYNC.
            let sent = must(q.r.send(b"r0"), "R's next send");
            assert_eq!(
                sent.frames.len(),
                1,
                "{what}: item 3: R's next send is its message only: {sent:?}"
            );
        }
    }
}

/// G12 and R7-36 (top unchanged by R7-C7): with r < b, the window holds b and
/// every block up to 2^19 - 1, none at or beyond 2^19, and nothing else.
pub fn c7_probe_window_top_with_b_held() {
    let last = max_block() - 1;
    for (b, r) in [
        (last - 2, 0u32),
        (last - 2, last - 3),
        (last, 0),
        (last, last - 1),
    ] {
        let w = window_at(b, r, 0);
        let from = b.max(r + 1);
        for j in from..=last {
            assert!(
                holds(&w, WindowHit::Fresh(j)),
                "b {b}, r {r}: fresh {j} held"
            );
        }
        assert!(
            !holds(&w, WindowHit::Fresh(from - 1)),
            "b {b}, r {r}: nothing below w = {from}"
        );
        assert_eq!(
            w.len(),
            (last - from + 1) as usize,
            "b {b}, r {r}: exactly the blocks w ..= 2^19 - 1"
        );
    }
}

/// R7-C7 "Cost" (amended 2026-11-26): rebuilding the window costs at most 257
/// Expand calls plus the kept entry, one per held tag.
pub fn c7_probe_build_cost() {
    let top = window();
    for (b, r, k) in [
        (5u32, 0u32, 0u32),
        (5, 3, 3),
        (10, 0, 0),
        (0, 0, 0),
        (10, 10, 10),
    ] {
        let w = window_at(b, r, k);
        assert!(
            w.expands() <= u64::from(top) + 2,
            "b {b}, r {r}, k {k}: {} derivations > 257 + 1",
            w.expands()
        );
        assert_eq!(
            w.expands(),
            w.len() as u64,
            "b {b}, r {r}, k {k}: one derivation per held tag"
        );
    }
    let w = window_at(5, 0, 0);
    assert_eq!(w.len(), top as usize + 1, "b 5, r 0: 257 fresh tags");
}

#[test]
fn c7_probe_rule_g_not_on_older_report_test() {
    c7_probe_rule_g_not_on_older_report()
}

#[test]
fn c7_probe_window_top_with_b_held_test() {
    c7_probe_window_top_with_b_held()
}

#[test]
fn c7_probe_build_cost_test() {
    c7_probe_build_cost()
}
