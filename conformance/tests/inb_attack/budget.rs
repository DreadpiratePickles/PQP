//! Area 5: the byte budget (draft §8.6.4, H-01) and a node at
//! `MAX_SESSIONS`. A figure is draft §8.6.4's 10,317 plus the wrapper's
//! fixed prefix (draft §8.6.1, read as `Draft::fixed`) plus the content
//! room. It does not call `codec::hot_bound()`. The rooms (20, and the
//! draft's `len_min`) are arbitrary test numbers, not cryptographic sizes.

use cairn_core::error::CoreError;
use cairn_core::node::{Disposition, InstallStatus, NodeConfig, Output, Status};
use cairn_core::{Dir, Role};
use cairn_store::MAX_SESSIONS;

use crate::common::{count_for, held_content, wrapped};
use crate::inbox::{self, Rel};
use crate::m3s;
use crate::support::{
    any_record_holds, seed, shows_count, statuses, stored_hot, Dev, Draft, Flash, K, N, PROFILE,
};

const ACCEPTED: Option<Disposition> = Some(Disposition::Accepted);
const KEPT: Option<Disposition> = Some(Disposition::Kept);

/// The figure whose budget is `room` bytes of content.
///
/// Draft §8.6.4: a content of `len` bytes is held only if
/// `11 + len <= record_plaintext_bytes - hot_bound()`, and `hot_bound()` is
/// 10,317 bytes. `d.fixed` is that 11, summed from the §8.6.1 wrapper table.
fn figure_for(d: &Draft, room: usize) -> u32 {
    // Copied from docs/spec-drafts/v0.4/inbox.md §8.6.4 ("10,317 bytes").
    const HOT_BOUND: usize = 10_317;
    u32::try_from(HOT_BOUND + d.fixed + room).expect("figure")
}

/// A body exactly at the budget is held and its record stays within the
/// figure; one byte over is H-01 (`Deliver`, `NotHeld` shown once per
/// session, counted, never on the flash, not released at boot); a second
/// body over the budget is delivered without a second `NotHeld`; a body at
/// the budget after H-01 is held again; a body over the budget while an
/// unmarked body waits is refused first (H-05), and after the mark its
/// receipt removes the marked body and delivers.
pub fn exact_and_one_over() {
    let d = Draft::read();
    let room = 20;
    let figure = figure_for(&d, room);
    let config = inbox::on_with(PROFILE, figure);
    let mut dev = Dev::open_i(config, 1);
    assert!(
        dev.largest_content(&PROFILE) > room + 1,
        "premise: the profile carries a content above this budget"
    );
    let peer = dev.peer(0);

    let exact = vec![0x41; room];
    let id1 = dev.id_at(0, 0, 1);
    dev.receive(&dev.user(1, &exact), 0, &exact, &id1, "exactly the budget");
    assert_eq!(
        held_content(&dev, 0).as_deref(),
        Some(exact.as_slice()),
        "expected the body at the budget held"
    );
    assert!(
        dev.stored(0).len() <= figure as usize,
        "expected the record holding a body at the budget within the figure {figure}; got {}",
        dev.stored(0).len()
    );
    let boot = dev.reboot();
    dev.expect_release(
        &boot.received,
        0,
        &exact,
        &id1,
        "the body at the budget, at boot",
    );

    // One over while the body at the budget is unmarked: H-05 first.
    let over = vec![0x4f; room + 1];
    let f_over = dev.user(2, &over);
    let got = dev.offer(&f_over);
    assert_eq!(
        got.disposition, KEPT,
        "expected H-05 before the budget check; got {:?}",
        got.disposition
    );
    assert!(got.delivered.is_empty() && got.received.is_empty());

    // After the mark: H-01, and the receipt removes the marked body.
    assert_eq!(dev.kept(&id1), Some(true), "the mark");
    let got = dev.offer(&f_over);
    assert_eq!(got.disposition, ACCEPTED, "one over the budget is accepted");
    assert!(
        got.received.is_empty(),
        "expected one over the budget not Received"
    );
    assert_eq!(
        got.delivered,
        vec![over.clone()],
        "expected H-01 to deliver the body once"
    );
    assert_eq!(
        count_for(&got.out, peer, Status::NotHeld),
        1,
        "expected H-01 to show NotHeld once: {:?}",
        got.out
    );
    assert!(
        !wrapped(&dev, 0),
        "expected the H-01 receipt to remove the marked body and hold nothing"
    );
    assert!(
        !any_record_holds(&dev.flash, &over),
        "expected a body over the budget never on the flash"
    );
    assert_eq!(
        dev.node_ref().inbox_not_held(&peer),
        Some(1),
        "H-01 counted once"
    );

    let over2 = vec![0x50; room + 1];
    let got = dev.offer(&dev.user(3, &over2));
    assert_eq!(
        got.delivered,
        vec![over2.clone()],
        "the second H-01 delivers"
    );
    assert_eq!(
        shows_count(&got.out, inbox::not_held()),
        0,
        "expected NotHeld shown once per session; shown again: {:?}",
        got.out
    );
    assert_eq!(
        dev.node_ref().inbox_not_held(&peer),
        Some(2),
        "H-01 counted twice"
    );

    let exact2 = vec![0x42; room];
    let id4 = dev.id_at(0, 0, 4);
    dev.receive(
        &dev.user(4, &exact2),
        0,
        &exact2,
        &id4,
        "the budget after H-01",
    );
    let boot = dev.reboot();
    dev.expect_release(
        &boot.received,
        0,
        &exact2,
        &id4,
        "only the held body at boot",
    );
    assert!(
        boot.delivered.is_empty(),
        "expected no body over the budget delivered again at boot; got {:?}",
        boot.delivered
    );
}

/// The least figure that holds a body (`hot_bound + fixed + len_min`): a
/// content of `len_min` is held, one more is H-01; one figure below is
/// refused at boot (H-04, `CoreError::InboxConfig`). The largest figure
/// (`u32::MAX`) holds the profile's largest content.
pub fn smallest_and_largest_figure() {
    let d = Draft::read();
    let least = figure_for(&d, d.len_min);
    let mut dev = Dev::open_i(inbox::on_with(PROFILE, least), 1);
    let small = vec![0x31; d.len_min];
    let id = dev.id_at(0, 0, 1);
    dev.receive(
        &dev.user(1, &small),
        0,
        &small,
        &id,
        "len_min at the least figure",
    );
    assert_eq!(dev.kept(&id), Some(true), "the mark");
    let more = vec![0x32; d.len_min + 1];
    let got = dev.offer(&dev.user(2, &more));
    assert_eq!(
        got.delivered,
        vec![more.clone()],
        "expected len_min + 1 at the least figure to be H-01; got {:?}",
        got.out
    );

    let k = K::read();
    let refused = N::boot(
        Flash::new(&k, 4),
        m3s::Seq { next: 7 },
        inbox::on_with(PROFILE, least - 1),
    );
    assert!(
        matches!(refused, Err(CoreError::InboxConfig)),
        "expected one figure below the least to be refused at boot (H-04); got {:?}",
        refused.as_ref().err()
    );

    let mut big = Dev::open_i(inbox::on_with(PROFILE, u32::MAX), 1);
    let largest = vec![0x5a; big.largest_content(&PROFILE)];
    let id = big.id_at(0, 0, 1);
    big.receive(
        &big.user(1, &largest),
        0,
        &largest,
        &id,
        "the profile's largest content at the largest figure",
    );
}

/// A user message with an empty content is refused (M-06): not held, not
/// delivered, not wrapped, and the outputs and disposition are those of the
/// inbox-off twin.
pub fn empty_content() {
    let mut on = Dev::open_i(inbox::on(PROFILE), 1);
    let mut off = Dev::open_i(NodeConfig::new(PROFILE), 1);
    let a = on.offer(&on.user(1, b""));
    let b = off.offer(&off.user(1, b""));
    assert!(
        a.received.is_empty() && a.delivered.is_empty(),
        "expected an empty content neither held nor delivered; got {:?}",
        a.out
    );
    assert!(!wrapped(&on, 0), "expected an empty content not wrapped");
    assert_eq!(
        shows_count(&a.out, inbox::not_held()),
        0,
        "expected an empty content not to be H-01"
    );
    assert_eq!(
        a.disposition, b.disposition,
        "the disposition of the off twin"
    );
    assert_eq!(a.out, b.out, "the outputs of the off twin");
}

// ------------------------------------------------------------ MAX_SESSIONS

/// A node with `MAX_SESSIONS` sessions of the F0 pairing (one chain, so one
/// entry's frame is acceptable to each session in turn), on a medium large
/// enough for them. The frozen `Dev` sizes its medium for at most three.
struct Full {
    k: K,
    d: Draft,
    flash: Flash,
    node: Option<N>,
    config: NodeConfig,
    boots: u128,
}

impl Full {
    fn new(config: NodeConfig) -> Full {
        let k = K::read();
        let d = Draft::read();
        let flash = Flash::new(&k, 64);
        let (node, _) = N::boot(flash.clone(), m3s::Seq { next: 7 }, config)
            .unwrap_or_else(|e| panic!("premise: boot: {e:?}"));
        let mut full = Full {
            k,
            d,
            flash,
            node: Some(node),
            config,
            boots: 1,
        };
        for n in 0..MAX_SESSIONS {
            let s = u8::try_from(n).expect("index");
            if let Err(error) = full
                .node()
                .install_session(seed(Role::I, s), InstallStatus::Paired)
            {
                panic!("premise: install session {n}: {error:?}");
            }
        }
        let stmt = full.frame(0, &full.k.statement(1, 1));
        for n in 0..MAX_SESSIONS {
            let (_, disposition) = full.node().on_carrier_with_disposition(&stmt);
            assert_eq!(
                disposition,
                Disposition::Accepted,
                "premise: the peer's statement opens session {n}"
            );
        }
        full
    }

    fn node(&mut self) -> &mut N {
        self.node.as_mut().expect("node")
    }

    fn frame(&self, i: u8, body: &[u8]) -> Vec<u8> {
        m3s::data(m3s::dir_of(Role::R), 0, i, body)
    }

    fn user(&self, i: u8, content: &[u8]) -> Vec<u8> {
        self.frame(i, &self.k.user(content))
    }

    fn peer(n: usize) -> cairn_core::Fingerprint {
        seed(Role::I, u8::try_from(n).expect("index")).fp_r
    }

    fn id(&self, n: usize, i: u8) -> Vec<u8> {
        let th = seed(Role::I, u8::try_from(n).expect("index")).th;
        self.d.id(&th, Dir::R2I, 0, Dev::counter(0, i))
    }

    fn reboot(&mut self) -> Vec<Output> {
        if let Some(node) = self.node.take() {
            drop(node.into_medium());
        }
        self.flash.reboot();
        self.boots += 1;
        let (node, out) = N::boot(
            self.flash.clone(),
            m3s::Seq {
                next: self.boots * 1_000,
            },
            self.config,
        )
        .unwrap_or_else(|e| panic!("premise: boot: {e:?}"));
        self.node = Some(node);
        out
    }

    fn content(n: usize, room: usize) -> Vec<u8> {
        let mut content = format!("session {n:02} body ").into_bytes();
        content.resize(room, b'.');
        content
    }

    /// Every session holds its own body at the budget, unmarked, received
    /// in table order under entry (0, 1).
    fn fill(&mut self, room: usize) {
        for n in 0..MAX_SESSIONS {
            let content = Full::content(n, room);
            let frame = self.user(1, &content);
            let (out, disposition) = self.node().on_carrier_with_disposition(&frame);
            let rels = inbox::received(&out);
            assert_eq!(
                disposition,
                Disposition::Accepted,
                "session {n}: expected the frame tried past every stalled session and \
                 accepted; got {disposition:?}"
            );
            assert!(
                rels.len() == 1
                    && rels[0].peer == Full::peer(n)
                    && rels[0].id == self.id(n, 1)
                    && rels[0].body == content,
                "session {n}: expected one release of its body under its id; got {rels:?}"
            );
        }
    }
}

fn expect_all(full: &Full, rels: &[Rel], room: usize, what: &str) {
    assert_eq!(
        rels.len(),
        MAX_SESSIONS,
        "{what}: expected one release per session; got {}",
        rels.len()
    );
    for (n, rel) in rels.iter().enumerate() {
        assert!(
            rel.peer == Full::peer(n)
                && rel.id == full.id(n, 1)
                && rel.body == Full::content(n, room),
            "{what}: expected session {n}'s body under its id, in table order"
        );
    }
}

/// `MAX_SESSIONS` sessions each holding an unmarked body exactly at the
/// budget. One more install is refused (P-12). The next frame under the
/// shared tag is refused for every session before any trial, `Unkept` at
/// most once per session; a boot releases every body once, in table order,
/// each under its own id; every `kept` marks; one tick removes all; a boot
/// releases nothing; then one over the budget is H-01 at session 0.
pub fn max_sessions_all_hold() {
    let d = Draft::read();
    let room = 24;
    let mut full = Full::new(inbox::on_with(PROFILE, figure_for(&d, room)));
    let extra = full
        .node()
        .install_session(seed(Role::I, MAX_SESSIONS as u8), InstallStatus::Paired);
    assert!(
        extra.is_err(),
        "expected an install beyond MAX_SESSIONS refused"
    );
    full.fill(room);
    for s in 0..MAX_SESSIONS {
        let hot = stored_hot(&full.flash, s).expect("premise: the session's record opens");
        assert!(
            hot.len() <= figure_for(&d, room) as usize,
            "session {s}: expected the record within the figure"
        );
    }

    let probe = full.user(2, b"one frame too many");
    let before = full.flash.mutations();
    let (out, disposition) = full.node().on_carrier_with_disposition(&probe);
    assert_eq!(
        disposition,
        Disposition::Kept,
        "expected the frame refused for every stalled session (H-05)"
    );
    assert!(
        inbox::received(&out).is_empty() && full.flash.mutations() == before,
        "expected nothing released or committed"
    );
    for n in 0..MAX_SESSIONS {
        assert!(
            count_for(&out, Full::peer(n), Status::Unkept) <= 1,
            "session {n}: expected Unkept at most once"
        );
    }
    let (again, _) = full.node().on_carrier_with_disposition(&probe);
    assert!(
        !statuses(&again).contains(&Status::Unkept),
        "expected Unkept shown once until a mark; shown again"
    );

    let boot = full.reboot();
    let rels = inbox::received(&boot);
    expect_all(&full, &rels, room, "the boot");
    for rel in &rels {
        assert_eq!(
            inbox::kept(full.node(), &rel.id),
            Some(true),
            "expected kept to mark each session's body"
        );
    }
    full.node().tick(1);
    for s in 0..MAX_SESSIONS {
        assert!(
            stored_hot(&full.flash, s).is_some_and(|hot| hot.first() != Some(&full.d.tag)),
            "session {s}: expected the one tick to remove every marked body"
        );
    }
    let boot = full.reboot();
    assert!(
        inbox::received(&boot).is_empty(),
        "expected nothing released after the removals"
    );
    let over = vec![0x6f; room + 1];
    let frame = full.user(2, &over);
    let (out, disposition) = full.node().on_carrier_with_disposition(&frame);
    assert_eq!(disposition, Disposition::Accepted);
    assert!(
        inbox::received(&out).is_empty()
            && out
                .iter()
                .any(|o| matches!(o, Output::Deliver { body, .. } if *body == over))
            && count_for(&out, Full::peer(0), Status::NotHeld) == 1,
        "expected one over the budget delivered with NotHeld at session 0; got {out:?}"
    );
}

/// `MAX_SESSIONS` sessions each holding an unmarked body: deleting every one
/// shows `InboxDiscarded` once for its peer (ruling O-6), the owed list
/// never overflows, and a boot releases nothing and lists no session.
pub fn max_sessions_delete_all_unmarked() {
    let d = Draft::read();
    let room = 24;
    let mut full = Full::new(inbox::on_with(PROFILE, figure_for(&d, room)));
    full.fill(room);
    for n in 0..MAX_SESSIONS {
        let peer = Full::peer(n);
        let out = full
            .node()
            .delete_session(&peer)
            .unwrap_or_else(|e| panic!("session {n}: expected the deletion to go ahead: {e:?}"));
        assert_eq!(
            out,
            vec![Output::Status {
                peer: Some(peer),
                status: Status::InboxDiscarded
            }],
            "session {n}: expected exactly InboxDiscarded for its peer"
        );
    }
    let tick = full.node().tick(1);
    assert!(
        !statuses(&tick).contains(&Status::InboxDiscarded),
        "expected no discard shown twice; the tick showed {tick:?}"
    );
    let boot = full.reboot();
    assert!(
        inbox::received(&boot).is_empty(),
        "expected nothing released after every deletion"
    );
    assert!(
        full.node().sessions().is_empty(),
        "expected no session listed after every deletion"
    );
    for n in 0..MAX_SESSIONS {
        assert!(
            !any_record_holds(&full.flash, &Full::content(n, room)),
            "session {n}: expected its body gone from the flash"
        );
    }
}
