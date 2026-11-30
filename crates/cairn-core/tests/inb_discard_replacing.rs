//! R7-C11 O-6 on the replacing paths the first wiring tests do not reach
//! (ruling of 2026-11-29, `stages/00_design/output/decisions.md`; review
//! findings O6-R-1 and O6-R-2 in `stages/03_verify/output/inb_o6_review.md`):
//! a replacing pairing whose commit removes a row other than the one named
//! as `old`, and an R-side replacement that takes effect at promotion. Each
//! discarded unmarked body shows one `InboxDiscarded` for its peer; a marked
//! body shows none.
#![cfg(feature = "pairing")]
#![forbid(unsafe_code)]

mod wiring_support;

use cairn_core::controller::{Mode, PairResult};
use cairn_core::node::{InboxConfig, InboxId, InstallStatus, KeptReport, Output, Status};
use cairn_core::{Fingerprint, FullSeed, Role};
use cairn_primitives::SecretBytes;
use cairn_store::SessionStatus;
use wiring_support::*;

fn inbox_on() -> cairn_core::node::NodeConfig {
    let mut config = config();
    config.inbox = Some(InboxConfig::default());
    config
}

/// A provisioned node with receipt-durable delivery on.
fn provisioned_inbox(phone_seed: u64, start: u128) -> Side {
    let node = N::boot(medium(), SeqEntropy { next: start }, inbox_on())
        .expect("boot with the inbox on")
        .0;
    provision(node, cairn_sim::phone::Phone::from_seed(phone_seed))
}

/// Power loss and a boot that keeps the inbox on. The boot outputs are the
/// release a held body would take.
fn reboot_inbox(node: N, start: u128) -> (N, Vec<Output>) {
    N::boot(
        node.into_medium().reboot(),
        SeqEntropy { next: start },
        inbox_on(),
    )
    .expect("reboot with the inbox on")
}

fn discarded_peers(outputs: &[Output]) -> Vec<Option<Fingerprint>> {
    outputs
        .iter()
        .filter_map(|output| match output {
            Output::Status {
                peer,
                status: Status::InboxDiscarded,
            } => Some(*peer),
            _ => None,
        })
        .collect()
}

fn releases_for(outputs: &[Output], peer: Fingerprint) -> usize {
    outputs
        .iter()
        .filter(|output| {
            matches!(
                output,
                Output::Received { peer: p, .. } | Output::Deliver { peer: p, .. } if *p == peer
            )
        })
        .count()
}

fn assert_reboot_releases_nothing(node: N, peer: Fingerprint, start: u128) {
    let (_node, boot) = reboot_inbox(node, start);
    assert_eq!(
        releases_for(&boot, peer),
        0,
        "a reboot releases nothing for the replaced peer, got {boot:?}"
    );
}

fn status_of(node: &N) -> Vec<SessionStatus> {
    rows(node).into_iter().map(|(_, s)| s).collect()
}

/// A pairing-link chunk for R that is neither flight 1 nor flight 3: I's
/// hello, a §12 fast link record (as `wiring_replace.rs`).
fn is_hello_to_r(to: Who, bytes: &[u8]) -> bool {
    to == Who::R && !is_flight(bytes, 30993, 0x11) && !is_flight3(bytes)
}

/// Pair with I's hello on the pairing link withheld; returns the §12 records
/// withheld (as `wiring_replace.rs`).
fn pair_losing_hello(i: &mut Side, r: &mut Side) -> Vec<Vec<u8>> {
    let mut hello = Vec::new();
    let mut hook = |to: Who, bytes: &[u8], _: &mut N| {
        if is_hello_to_r(to, bytes) {
            hello.push(bytes.to_vec());
            return false;
        }
        true
    };
    pair(i, r, Mode::Optical, &mut hook);
    hello
}

/// A seed for a session with a made-up peer, installed only to occupy row 0
/// (as `wiring_replace.rs`).
fn filler_seed(me: Fingerprint) -> FullSeed {
    FullSeed {
        role: Role::I,
        s0: SecretBytes::new([0x31; 32]),
        th: [0x11; 32],
        fp_i: me,
        fp_r: [0x77; 32],
        x0_public: [0x09; 32],
        x0_secret: None,
        b_init: SecretBytes::new([0x32; 32]),
    }
}

/// `sender` sends `body` to `holder` (inbox on, the pair's exchange done);
/// the holder's carrier input holds it as one `Received` and does not
/// deliver it. `kept` is not called.
fn hold_unmarked(holder: &mut Side, sender: &mut Side, body: &[u8]) -> InboxId {
    let sender_fp = sender.fp();
    let sent = sender
        .node
        .send(&holder.fp(), body)
        .expect("the sender sends one message");
    let frames = carrier_frames(&sent);
    assert_eq!(frames.len(), 1, "one carrier frame");
    let got = holder.node.on_carrier(&frames[0]);
    let held: Vec<(Fingerprint, InboxId, Vec<u8>)> = got
        .iter()
        .filter_map(|output| match output {
            Output::Received {
                peer,
                id,
                body: held,
            } => Some((*peer, *id, held.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        held.len(),
        1,
        "the holder's carrier input yields one Received, got {got:?}"
    );
    assert_eq!(held[0].0, sender_fp, "Received names the sender");
    assert_eq!(held[0].2, body, "Received body is the message");
    assert!(
        delivered(&got).is_empty(),
        "an unmarked body is not Delivered"
    );
    held[0].1
}

/// O6-R-1 state. Holder D (inbox on) is R. A filler session holds row 0, so
/// D's working row A for P takes row 1; P sends a body that A holds (marked
/// with `kept` when `mark`). The filler is deleted, then a replacing pairing
/// with D as R and its hello lost leaves a Pending row B for P at row 0,
/// beside A. Then D sets role I and runs another replacing pairing with P:
/// `row_of(P)` is B, but the commit removes A and its body too. Returns the
/// ceremony's outputs on both sides and D's node.
fn o6r1_run(mark: bool, seeds: (u64, u64), start: u128) -> (Vec<Output>, Side, Fingerprint) {
    let mut d = provisioned_inbox(seeds.0, start);
    let mut p = provisioned(seeds.1, start + 10_000);
    let (d_fp, p_fp) = (d.fp(), p.fp());
    let filler = filler_seed(d_fp).fp_r;
    d.node
        .install_session(filler_seed(d_fp), InstallStatus::Paired)
        .expect("filler at row 0");
    // P is I, D is R: A takes row 1.
    pair(&mut p, &mut d, Mode::Optical, &mut pass);
    d.node.delete_session(&filler).expect("delete the filler");
    assert_eq!(
        rows(&d.node),
        vec![(p_fp, SessionStatus::Paired)],
        "A alone"
    );
    complete_exchange(&mut p, &mut d);
    let id = hold_unmarked(&mut d, &mut p, b"unmarked body in row A");
    if mark {
        assert_eq!(d.node.kept(id), KeptReport::Marked, "kept marks the body");
    }
    // Run 2: P is I, D is R, "accept and replace", hello lost: B Pending at
    // row 0 beside A at row 1.
    p.replace = true;
    d.replace = true;
    let hello = pair_losing_hello(&mut p, &mut d);
    assert_eq!(hello.len(), 1, "run 2's hello withheld");
    assert_eq!(
        rows(&d.node),
        vec![
            (p_fp, SessionStatus::Pending),
            (p_fp, SessionStatus::Paired)
        ],
        "D holds Pending B at row 0 and Paired A at row 1 before run 3"
    );
    assert_eq!(rows(&p.node), vec![(d_fp, SessionStatus::Paired)]);
    // Run 3: D is I, P is R, "accept and replace".
    d.log.clear();
    p.log.clear();
    pair(&mut d, &mut p, Mode::Optical, &mut pass);
    assert_eq!(d.results(), vec![PairResult::Paired], "D's save succeeded");
    assert_eq!(
        rows(&d.node),
        vec![(p_fp, SessionStatus::Paired)],
        "run 3 removed every older row of P on D"
    );
    let mut ceremony = d.log.clone();
    ceremony.extend(p.log.iter().cloned());
    (ceremony, d, p_fp)
}

#[test]
fn o6r1_replacing_counts_every_row_of_the_peer() {
    let (ceremony, d, p_fp) = o6r1_run(false, (91, 92), 510_000);
    assert_eq!(
        discarded_peers(&ceremony),
        vec![Some(p_fp)],
        "the replacing ceremony shows InboxDiscarded for P exactly once, got {ceremony:?}"
    );
    assert_reboot_releases_nothing(d.node, p_fp, 540_000);
}

#[test]
fn o6r1_marked_body_shows_nothing() {
    let (ceremony, d, p_fp) = o6r1_run(true, (93, 94), 550_000);
    assert!(
        discarded_peers(&ceremony).is_empty(),
        "a marked body shows no InboxDiscarded, got {ceremony:?}"
    );
    assert_reboot_releases_nothing(d.node, p_fp, 580_000);
}

/// O6-R-2 state. Holder D (inbox on) is R with working row A for P, which
/// holds a body from P (marked with `kept` when `mark`). A replacing pairing
/// with D as R again and I's hello lost leaves B Pending beside A. The lost
/// hello, I's first frame of the new session, then reaches D by carrier and
/// promotes B, superseding A. Returns that `on_carrier`'s outputs and D.
fn o6r2_run(mark: bool, seeds: (u64, u64), start: u128) -> (Vec<Output>, Side, Fingerprint) {
    let mut d = provisioned_inbox(seeds.0, start);
    let mut p = provisioned(seeds.1, start + 10_000);
    let p_fp = p.fp();
    pair(&mut p, &mut d, Mode::Optical, &mut pass);
    complete_exchange(&mut p, &mut d);
    let id = hold_unmarked(&mut d, &mut p, b"unmarked body in row A on R");
    if mark {
        assert_eq!(d.node.kept(id), KeptReport::Marked, "kept marks the body");
    }
    p.replace = true;
    d.replace = true;
    let hello = pair_losing_hello(&mut p, &mut d);
    assert_eq!(hello.len(), 1, "the new I's hello withheld");
    assert_eq!(
        status_of(&d.node),
        vec![SessionStatus::Paired, SessionStatus::Pending],
        "D holds Paired A and Pending B beside it"
    );
    assert!(
        discarded_peers(&d.log).is_empty(),
        "the Beside install keeps A and discards nothing, got {:?}",
        d.log
    );
    let out = d.node.on_carrier(&hello[0][2..]);
    assert_eq!(
        results(&out),
        vec![PairResult::Paired],
        "the new I's first frame promotes B, got {out:?}"
    );
    assert_eq!(
        rows(&d.node),
        vec![(p_fp, SessionStatus::Paired)],
        "promotion superseded A"
    );
    (out, d, p_fp)
}

#[test]
fn o6r2_promote_supersede_shows_discarded() {
    let (out, d, p_fp) = o6r2_run(false, (95, 96), 600_000);
    assert_eq!(
        discarded_peers(&out),
        vec![Some(p_fp)],
        "the promotion that supersedes A shows InboxDiscarded for P exactly once, got {out:?}"
    );
    assert_eq!(
        releases_for(&out, p_fp),
        0,
        "the promotion does not Received or Deliver A's body, got {out:?}"
    );
    assert_reboot_releases_nothing(d.node, p_fp, 630_000);
}

#[test]
fn o6r2_marked_body_shows_nothing() {
    let (out, d, p_fp) = o6r2_run(true, (97, 98), 640_000);
    assert!(
        discarded_peers(&out).is_empty(),
        "a marked body shows no InboxDiscarded, got {out:?}"
    );
    assert_reboot_releases_nothing(d.node, p_fp, 670_000);
}
