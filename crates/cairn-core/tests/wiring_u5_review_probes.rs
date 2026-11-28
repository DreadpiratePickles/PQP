//! U5 slice review (`stages/03_verify/output/c8_build_review.md`, task 6):
//! the pairing-link mirror of ruling R7-C8 item 10 sends only the frames of
//! the session paired over the link. A device that paired with one peer and
//! then pairs with a second over the same link must not put the first
//! peer's statements on the link that now belongs to the second. Written by
//! the reviewer; a passing probe is kept as a regression test.
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use cairn_core::controller::Mode;
use cairn_core::fast_link_record;
use cairn_core::node::Output;
use wiring_support::*;

#[test]
fn the_link_carries_only_the_frames_of_the_peer_paired_over_it() {
    let mut i = provisioned(41, 10_000);
    let mut r1 = provisioned(42, 20_000);
    let mut r2 = provisioned(43, 30_000);
    pair(&mut i, &mut r1, Mode::Optical, &mut pass);
    pair(&mut i, &mut r2, Mode::Optical, &mut pass);
    assert_eq!(rows(&i.node).len(), 2, "premise: I holds both sessions");
    let (fp1, fp2) = (r1.fp(), r2.fp());

    // Neither exchange has run: I's first tick owes a statement to each peer.
    let out = i.node.tick(0);
    let by_peer = |peer| {
        out.iter()
            .filter_map(|o| match o {
                Output::Carrier { peer: p, frame } if *p == peer => Some(frame.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let (to_r1, to_r2) = (by_peer(fp1), by_peer(fp2));
    assert_eq!(to_r1.len(), 1, "premise: a statement for the first peer");
    assert_eq!(to_r2.len(), 1, "premise: a statement for the second peer");
    let link = link_bytes(&out);
    assert_eq!(
        link,
        vec![fast_link_record(&to_r2[0]).unwrap()],
        "only the second peer's frame, the one paired over the link, is mirrored: {out:?}"
    );
}
