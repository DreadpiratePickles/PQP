//! R7-C8, the capability exchange over the open pairing link (draft
//! `docs/spec-drafts/v0.4/capabilities.md` §7.8.5 "Over the open pairing
//! link"; design note section "Exchange over the open pairing link", a merge
//! condition of the slice review). While the §12 framing is in force on the
//! pairing link over which a session was paired, every frame a tick releases
//! for that session also goes on the link as a §12 record: the same sealed
//! frame the tick outputs by carrier, as the hello does. The install outputs
//! keep the hello alone (`wiring_replace.rs`, `wiring_pair.rs`).
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use cairn_core::controller::Mode;
use cairn_core::fast_link_record;
use cairn_core::node::Output;
use wiring_support::*;

fn paired() -> (Side, Side) {
    let (mut i, mut r) = (provisioned(31, 10_000), provisioned(32, 20_000));
    pair(&mut i, &mut r, Mode::Optical, &mut pass);
    assert_eq!(rows(&i.node).len(), 1, "I holds the session");
    assert_eq!(rows(&r.node).len(), 1, "R holds the session");
    (i, r)
}

/// One tick of `x` at 0: it releases exactly one frame (its statement),
/// output by carrier and on the pairing link as that frame's §12 record.
/// Returns the record.
fn ticked_once(x: &mut Side, what: &str) -> Vec<u8> {
    let out = x.node.tick(0);
    let carried = carrier_frames(&out);
    let link = link_bytes(&out);
    assert_eq!(carried.len(), 1, "{what}: one frame by carrier: {out:?}");
    assert_eq!(link.len(), 1, "{what}: one §12 record on the link: {out:?}");
    assert_eq!(
        link[0],
        fast_link_record(&carried[0]).unwrap(),
        "{what}: the link record holds the very frame sent by carrier"
    );
    assert!(
        out.iter().all(|o| !matches!(o, Output::Deliver { .. })),
        "{what}: a statement delivers nothing"
    );
    x.log.extend(out);
    link[0].clone()
}

#[test]
fn the_exchange_completes_over_the_open_pairing_link() {
    let (mut i, mut r) = paired();
    let (to_i, to_r) = (i.fp(), r.fp());
    assert_eq!(i.node.max_user_body(&to_r), None, "I's gate is shut");
    assert_eq!(r.node.max_user_body(&to_i), None, "R's gate is shut");

    // I's statement, R's answer, I's answer; nothing carried by carrier.
    let record = ticked_once(&mut i, "I's first tick");
    let out = r.node.on_pairing_link(&record);
    assert!(carrier_frames(&out).is_empty() && link_bytes(&out).is_empty());
    let record = ticked_once(&mut r, "R's first tick");
    let out = i.node.on_pairing_link(&record);
    assert!(carrier_frames(&out).is_empty() && link_bytes(&out).is_empty());
    let record = ticked_once(&mut i, "I's next tick");
    let out = r.node.on_pairing_link(&record);
    assert!(carrier_frames(&out).is_empty() && link_bytes(&out).is_empty());

    assert!(i.node.max_user_body(&to_r).is_some(), "I may send");
    assert!(r.node.max_user_body(&to_i).is_some(), "R may send");
    for (x, what) in [(&mut i, "I"), (&mut r, "R")] {
        let out = x.node.tick(0);
        assert!(
            carrier_frames(&out).is_empty() && link_bytes(&out).is_empty(),
            "{what}: nothing owed after the exchange: {out:?}"
        );
    }
    exchange(&mut i, &mut r, 3, "i to r");
    exchange(&mut r, &mut i, 3, "r to i");
}

/// After a PAIR_START the §6.2 framing is in force again: a tick's frames go
/// by carrier only.
#[test]
fn after_a_pair_start_tick_frames_go_by_carrier_only() {
    let (mut i, mut r) = paired();
    let (start, _) = i.phone.pair_start(Mode::Optical.byte(), &OS);
    let out = i.node.on_controller(&start);
    i.log.extend(out);
    let out = i.node.tick(0);
    assert_eq!(carrier_frames(&out).len(), 1, "I's statement by carrier");
    assert!(link_bytes(&out).is_empty(), "nothing on the link: {out:?}");
    for frame in carrier_frames(&out) {
        let back = r.node.on_carrier(&frame);
        assert!(carrier_frames(&back).is_empty());
    }
    let out = r.node.tick(0);
    assert_eq!(carrier_frames(&out).len(), 1, "R's answer by carrier");
    assert_eq!(
        link_bytes(&out).len(),
        1,
        "R's link is still in §12 framing: its answer also goes on the link"
    );
}
