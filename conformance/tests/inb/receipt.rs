//! The receipt units of the inbox (design note section 11.1): the body is
//! committed in the receipt and released after the commit returned; cuts
//! and refusals of that commit; the id; what enters; the budget.
//!
//! Every release asserted here is paired with the rule that no `Received`
//! appears in a call whose receipt commit did not return (note 11.1 lead).

use cairn_core::node::{Disposition, NodeConfig, Output};
use cairn_core::Profile;

use crate::inbox::{self, Rel};
use crate::support::{some_x, Dev, Got, Op, PROFILE};
use crate::{need, premise};

const ACCEPTED: Option<Disposition> = Some(Disposition::Accepted);

/// A call whose disposition is not `Accepted` released nothing.
pub fn quiet_unless_accepted(got: &Got, what: &str) {
    if got.disposition.is_some() && got.disposition != ACCEPTED {
        need!(
            got.received.is_empty(),
            "{what}: a Received in a call whose receipt commit did not return"
        );
    }
}

// ------------------------------------------------------------ release

/// `i-received-after-commit`: the receipt commit holds the body, then
/// `Received { peer, id, body }` with the id of draft §8.6.2; no `Deliver`.
pub fn inb_received_after_commit() {
    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let frame = dev.user(1, b"after the commit");
    let id = dev.id_at(0, 0, 1);
    premise!(id.len() == dev.d.id_len, "the draft's id adds up");
    let start = dev.mutations();
    let before = crate::support::stored_hot_at(&dev.flash, 0).map(|(g, _)| g);
    let got = dev.receive(&frame, 0, b"after the commit", &id, "a user message");
    premise!(got.mutated, "the receipt commits");
    // The H-05 units count trials through this audit event.
    premise!(
        got.trials > 0,
        "the audit counts the AEAD trial (AeadTrial)"
    );
    // Round 2 (B1): was `got.sealed.contains(&hot_id)`, a store audit event
    // the core never emits. The same fact from the medium, read as the call
    // returns its `Received` and before anything else runs: the call wrote
    // the hot record and a key slot, and the generation the next boot loads
    // advanced and is the wrapped form (its content, epoch and counter are
    // checked just below).
    let ops = dev.ops_since(start);
    need!(
        ops.contains(&Op::WriteRecord(dev.k.hot_id)) && ops.contains(&Op::WriteKey),
        "the receipt's commit wrote the hot record and its key slot: {ops:?}"
    );
    let after = crate::support::stored_hot_at(&dev.flash, 0);
    need!(
        after.as_ref().map(|(g, _)| *g) > before,
        "the receipt's commit returned: the loadable hot generation advanced ({before:?} to {:?})",
        after.as_ref().map(|(g, _)| *g)
    );
    need!(
        after
            .as_ref()
            .is_some_and(|(_, hot)| hot.first() == Some(&dev.d.tag)),
        "the generation committed before `Received` returned is the wrapped form"
    );
    let held = dev.held(0);
    need!(
        held.is_some(),
        "the stored hot record holds the body (draft §8.6.1)"
    );
    if let Some(w) = held {
        need!(
            w.content == b"after the commit",
            "the wrapper holds the content"
        );
        need!(
            w.epoch == 0 && w.counter == Dev::counter(0, 1),
            "the wrapper's epoch and counter"
        );
        need!(
            w.inner.first() == Some(&cairn_core::codec::HOT_VERSION),
            "the inner bytes are a version-3 hot record"
        );
    }
    need!(
        inbox::id_type_len() == dev.d.id_len,
        "INBOX_ID_LEN is the draft's §8.6.2 Total"
    );
    // The same id after a reboot: the boot releases it again, unmarked, and
    // before any other output for that session (draft §8.6.3 item 3).
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, b"after the commit", &id, "boot");
    let peer = dev.peer(0);
    let first = boot.out.iter().position(|o| output_peer(o) == Some(peer));
    need!(
        first.is_some_and(|at| inbox::name(&boot.out[at]) == "Received"),
        "boot: the release comes before any other output of the session: {:?}",
        boot.out
    );
}

/// The peer an output concerns, if any.
fn output_peer(output: &Output) -> Option<cairn_core::Fingerprint> {
    match output {
        Output::Carrier { peer, .. } | Output::Deliver { peer, .. } => Some(*peer),
        Output::Status { peer, .. } => *peer,
        other => inbox::received(std::slice::from_ref(other))
            .first()
            .map(|rel| rel.peer),
    }
}

// ------------------------------------------------------------ cuts

/// One receipt to sweep: a fresh device, the frame, the content and the id
/// its body is released under.
pub struct Case {
    pub dev: Dev,
    pub frame: Vec<u8>,
    pub content: Vec<u8>,
    pub id: Vec<u8>,
    pub n: u8,
}

fn data_case() -> Case {
    let dev = Dev::open_i(inbox::on(PROFILE), 1);
    let content = b"swept user message".to_vec();
    Case {
        frame: dev.user(1, &content),
        id: dev.id_at(0, 0, 1),
        dev,
        content,
        n: 0,
    }
}

/// A DATA_RK proposal from I carrying a user body to an open R (R in Wait).
fn data_rk_case() -> Case {
    let dev = Dev::open_r(inbox::on(PROFILE));
    let content = b"swept DATA_RK body".to_vec();
    Case {
        frame: dev.data_rk(1, some_x(0x51), 0, &dev.k.user(&content)),
        id: dev.id_at(0, 0, 1),
        dev,
        content,
        n: 0,
    }
}

/// A user message that promotes a reloaded Pending R (receipt commit, then
/// the promotion's table commit).
fn promotion_case() -> Case {
    let dev = Dev::pending_open_r(inbox::on(PROFILE));
    let content = b"swept promoting message".to_vec();
    Case {
        frame: dev.user(1, &content),
        id: dev.id_at(0, 0, 1),
        dev,
        content,
        n: 0,
    }
}

/// Cut the call at every mutation, plain and torn. Rules: a `Received` only
/// with `Accepted`; after the reboot, if the entry was consumed the boot
/// released the body exactly once under its id, and if it was not, nothing
/// was released and the frame is accepted again (and released then).
pub fn sweep(what: &str, make: fn() -> Case) {
    let mut dry = make();
    let start = dry.dev.mutations();
    let frame = dry.frame.clone();
    let got = dry.dev.offer(&frame);
    premise!(
        got.disposition == ACCEPTED,
        "{what}: the uncut call: {:?}",
        got.out
    );
    let steps = dry.dev.mutations() - start;
    premise!(steps > 0, "{what}: the receipt mutates");
    for k in 0..steps {
        for torn in [false, true] {
            let at = format!("{what}, cut at mutation {k} of {steps} (torn {torn})");
            let mut c = make();
            let m = c.dev.mutations();
            c.dev.flash.fail_at(m + k, torn);
            let frame = c.frame.clone();
            let got = c.dev.offer(&frame);
            quiet_unless_accepted(&got, &at);
            let boot = c.dev.reboot();
            let rels: Vec<Rel> = boot.received.clone();
            for rel in &rels {
                c.dev.platform.store(rel, &at);
            }
            if rels.is_empty() {
                let again = c.dev.offer(&frame);
                quiet_unless_accepted(&again, &at);
                if again.disposition == ACCEPTED {
                    c.dev.expect_release(
                        &again.received,
                        c.n,
                        &c.content,
                        &c.id,
                        &format!("{at}: offered again"),
                    );
                } else {
                    need!(
                        false,
                        "{at}: the entry is consumed but no boot released the body (lost): {:?}",
                        again.disposition
                    );
                }
            } else {
                c.dev
                    .expect_release(&rels, c.n, &c.content, &c.id, &format!("{at}: boot"));
                c.dev.mark(&c.id, &at);
                let again = c.dev.offer(&frame);
                need!(
                    again.disposition != ACCEPTED,
                    "{at}: released at boot, so its entry was consumed: not accepted again"
                );
                quiet_unless_accepted(&again, &at);
            }
        }
    }
}

/// `i-cut-every-receipt-step`: DATA, a DATA_RK with a user body, and the
/// promoting receipt of a reloaded Pending R, cut at every mutation of the
/// call (the later commits of the call included), plain and torn.
pub fn inb_cut_every_receipt_step() {
    sweep("a user message", data_case);
    sweep("a DATA_RK with a user body", data_rk_case);
    sweep("a promoting user message", promotion_case);
}

/// The index, within the uncut receipt, of its first key-slot destroy (the
/// commit's last step, v0.3 §8 step 4).
fn destroy_index(make: fn() -> Case) -> u64 {
    let mut dry = make();
    let start = dry.dev.mutations();
    let frame = dry.frame.clone();
    dry.dev.offer(&frame);
    let ops = dry.dev.ops_since(start);
    premise!(
        ops.len() as u64 == dry.dev.mutations() - start,
        "one logged op per mutation: {ops:?}"
    );
    let at = ops
        .iter()
        .position(|op| *op == Op::DestroyKey)
        .unwrap_or_else(|| panic!("premise: the receipt destroys the old key slot: {ops:?}"));
    at as u64
}

/// `i-destroy-io-releases-after-reboot` (S1A-1): `Io` with power on at the
/// receipt's destroy step, before and after doing it. The call releases
/// nothing (`NotCommitted`); the boot releases the body under its id.
pub fn inb_destroy_io_releases_after_reboot() {
    let destroy = destroy_index(data_case);
    for after in [false, true] {
        let what = format!("Io at the destroy step (after doing it: {after})");
        let mut c = data_case();
        let m = c.dev.mutations();
        c.dev.flash.io_at(m + destroy, after);
        let frame = c.frame.clone();
        let got = c.dev.offer(&frame);
        premise!(c.dev.flash.io_hits() == 1, "{what}: the fault was hit");
        premise!(
            got.disposition == Some(Disposition::NotCommitted),
            "{what}: S1A-1, NotCommitted: {:?}",
            got.disposition
        );
        need!(
            got.received.is_empty(),
            "{what}: nothing released in the call"
        );
        let boot = c.dev.reboot();
        c.dev.expect_release(
            &boot.received,
            0,
            &c.content,
            &c.id,
            &format!("{what}: boot"),
        );
        let again = c.dev.offer(&frame);
        premise!(
            again.disposition != ACCEPTED,
            "{what}: the entry was consumed"
        );
    }
}

/// `i-refused-receipt-leaves-no-body` (INB-19). (A) A receipt refused at m0
/// by `NoErasedLocation` (store not stopped), then a send commit and a boot:
/// nothing is released for the unconsumed entry, which is accepted later.
/// (B) With X held and marked, Y's refused receipt leaves X marked in RAM
/// (the tick removes it) and held on the medium.
pub fn inb_refused_receipt_leaves_no_body() {
    // (A)
    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let y = dev.user(1, b"refused y");
    dev.flash.refuse_key_writes(dev.k.hot_id, 0);
    let got = dev.offer(&y);
    premise!(
        dev.flash.refused() > 0,
        "(A) the receipt's key write was refused"
    );
    premise!(
        got.disposition == Some(Disposition::NotCommitted),
        "(A) a refused receipt is NotCommitted: {:?}",
        got.disposition
    );
    need!(
        got.received.is_empty(),
        "(A) nothing released by a refused receipt"
    );
    need!(dev.held(0).is_none(), "(A) nothing held on the medium");
    dev.flash.lift();
    let sent = dev.send(0, b"a send commit");
    premise!(
        sent.as_ref().is_ok_and(|g| g.mutated),
        "(A) the send commits: {:?}",
        sent.err()
    );
    need!(
        dev.held(0).is_none(),
        "(A) the send commit holds no body (INB-19)"
    );
    let boot = dev.reboot();
    need!(boot.received.is_empty(), "(A) the boot releases nothing");
    let id = dev.id_at(0, 0, 1);
    dev.receive(&y, 0, b"refused y", &id, "(A) the refused frame later");

    // (B)
    let mut dev = Dev::holding(inbox::on(PROFILE), b"held x");
    let x = dev.id_at(0, 0, 1);
    dev.mark(&x, "(B) X");
    let y = dev.user(2, b"refused y");
    dev.flash.refuse_key_writes(dev.k.hot_id, 0);
    let got = dev.offer(&y);
    premise!(
        got.disposition == Some(Disposition::NotCommitted),
        "(B) Y's receipt refused: {:?}",
        got.disposition
    );
    need!(got.received.is_empty(), "(B) nothing released");
    dev.flash.lift();
    need!(
        dev.held(0).is_some_and(|w| w.content == b"held x"),
        "(B) X still held on the medium"
    );
    let tick = dev.tick(1);
    need!(
        tick.mutated,
        "(B) X is still marked in RAM: the tick removes it"
    );
    need!(dev.held(0).is_none(), "(B) removed by the tick");
    let id_y = dev.id_at(0, 0, 2);
    dev.receive(&y, 0, b"refused y", &id_y, "(B) Y later");
}

/// `i-two-receipts-in-a-row`: X marked, Y's receipt (which removes X and
/// holds Y in one commit) cut at every step: the boot releases X again
/// before Y's commit point, Y after it; never both, never neither.
pub fn inb_two_receipts_in_a_row() {
    let make = || {
        let mut dev = Dev::holding(inbox::on(PROFILE), b"first x");
        let x = dev.id_at(0, 0, 1);
        dev.mark(&x, "X");
        dev
    };
    let mut dry = make();
    let y = dry.user(2, b"second y");
    let start = dry.mutations();
    let got = dry.offer(&y);
    premise!(got.disposition == ACCEPTED, "Y uncut");
    let steps = dry.mutations() - start;
    for k in 0..steps {
        for torn in [false, true] {
            let at = format!("Y cut at mutation {k} of {steps} (torn {torn})");
            let mut dev = make();
            let m = dev.mutations();
            dev.flash.fail_at(m + k, torn);
            let got = dev.offer(&y);
            quiet_unless_accepted(&got, &at);
            let held = dev.flash.clone();
            let boot = dev.reboot();
            let on_medium = crate::support::stored_hot(&held, 0).and_then(|h| dev.d.unwrap(&h));
            let x_id = dev.id_at(0, 0, 1);
            let y_id = dev.id_at(0, 0, 2);
            match on_medium.map(|w| w.content) {
                Some(c) if c == b"first x" => {
                    dev.expect_release(&boot.received, 0, b"first x", &x_id, &at);
                }
                Some(c) if c == b"second y" => {
                    dev.expect_release(&boot.received, 0, b"second y", &y_id, &at);
                }
                other => need!(false, "{at}: the medium holds X or Y, found {other:?}"),
            }
        }
    }
}

// ------------------------------------------------------------ ids

/// `i-ids-unique`: ids across entries, a skipped key, a RESYNC jump, and the
/// two directions are distinct and computed from the entry. A ratchet step
/// (a DATA_RK at epoch 0) gives an epoch-0 id. Not reachable here: a later
/// epoch's frames and a retained epoch (the fixtures seal under epoch 0
/// only), and a replacing pairing (the `pairing` feature is not built for
/// conformance); see progress.md.
pub fn inb_ids_unique() {
    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let mut seen: Vec<Vec<u8>> = Vec::new();
    let mut step = |dev: &mut Dev, frame: Vec<u8>, content: &[u8], id: Vec<u8>, what: &str| {
        let got = dev.receive(&frame, 0, content, &id, what);
        for rel in &got.received {
            need!(!seen.contains(&rel.id), "{what}: an id seen before");
            seen.push(rel.id.clone());
        }
        dev.mark(&id, what);
    };
    let f = dev.user(1, b"first");
    let id = dev.id_at(0, 0, 1);
    step(&mut dev, f, b"first", id, "entry (0, 1)");
    let f = dev.user(3, b"third, skipping 2");
    let id = dev.id_at(0, 0, 3);
    step(&mut dev, f, b"third, skipping 2", id, "entry (0, 3)");
    let f = dev.user(2, b"second, from a skipped key");
    let id = dev.id_at(0, 0, 2);
    step(
        &mut dev,
        f,
        b"second, from a skipped key",
        id,
        "skipped key (0, 2)",
    );
    let jump = dev.resync(3, 0, false);
    let got = dev.offer(&jump);
    premise!(
        got.disposition == ACCEPTED,
        "the RESYNC jump: {:?}",
        got.out
    );
    need!(got.received.is_empty(), "a RESYNC holds nothing");
    let f = dev.user_at(3, 0, b"after the jump");
    let id = dev.id_at(0, 3, 0);
    step(
        &mut dev,
        f,
        b"after the jump",
        id,
        "after a RESYNC jump, entry (3, 0)",
    );

    // The other direction: R receives on the I-to-R chain of the same th.
    let mut r = Dev::open_r(inbox::on(PROFILE));
    let f = r.user(1, b"first");
    let id_r = r.id_at(0, 0, 1);
    r.receive(&f, 0, b"first", &id_r, "R, entry (0, 1)");
    premise!(r.th(0) == dev.th(0), "both nodes hold one th");
    let id_i = dev.id_at(0, 0, 1);
    premise!(
        id_i != id_r,
        "the two directions' ids differ (draft dir byte)"
    );
    premise!(
        id_r[32] == dev.d.dir_i2r && id_i[32] == dev.d.dir_r2i,
        "the dir byte follows the th"
    );

    // A DATA_RK (a ratchet step) carrying a body is released under its own
    // epoch-0 entry.
    let f = r.data_rk(2, some_x(0x52), 0, &r.k.user(b"ratchet step"));
    let id = r.id_at(0, 0, 2);
    r.mark(&id_r, "R's first");
    r.receive(&f, 0, b"ratchet step", &id, "R, a DATA_RK at (0, 2)");
}

// ------------------------------------------------------------ what enters

/// `i-only-user-bodies-enter`: statements (0x01), K-05, K-07, K-09, M-05,
/// M-06, a halting DATA_RK with a user body, and §9-only frames (a RESYNC,
/// a DATA_RK with no body) hold nothing: with the inbox on, outputs and the
/// stored hot bytes equal the inbox-off twin's, and no `Received`.
pub fn inb_only_user_bodies_enter() {
    let probe = Dev::i(NodeConfig::new(PROFILE));
    let k = &probe.k;
    let mut unknown = k.statement(1, 0);
    unknown[0] = k.unknown_app;
    let long_body = k.user(&vec![0x42; k.own_max_body()]);
    // (what, opened first, frame)
    let cases: Vec<(&str, bool, Vec<u8>)> = vec![
        ("a statement (0x01)", true, probe.statement(1, 2, 1)),
        (
            "K-05: a body longer than the own max_body",
            true,
            probe.data(0, 1, &long_body),
        ),
        (
            "K-07: an unlisted application type",
            true,
            probe.data(0, 1, &unknown),
        ),
        (
            "K-09: a user message before any statement",
            false,
            probe.user(1, b"too early"),
        ),
        (
            "M-05: a RESYNC type under a message entry",
            false,
            probe.raw(0, 6, k.resync, &vec![0u8; k.resync_plain]),
        ),
        ("M-06: an empty DATA body", false, probe.data(0, 7, &[])),
        (
            "M-06: a user message with empty content",
            true,
            probe.data(0, 8, &k.user(&[])),
        ),
        (
            "a halting DATA_RK carrying a user body",
            true,
            probe.data_rk(1, some_x(0x01), 0, &k.user(b"halting")),
        ),
        ("a RESYNC (§9 only)", false, probe.resync(1, 0, false)),
    ];
    drop(probe);
    for (what, open, frame) in cases {
        let (mut on, mut off) = if open {
            (
                Dev::open_i(inbox::on(PROFILE), 1),
                Dev::open_i(NodeConfig::new(PROFILE), 1),
            )
        } else {
            (Dev::i(inbox::on(PROFILE)), Dev::i(NodeConfig::new(PROFILE)))
        };
        let a = on.offer(&frame);
        let b = off.offer(&frame);
        need!(a.received.is_empty(), "{what}: nothing released");
        need!(
            a.out == b.out,
            "{what}: outputs equal the inbox-off twin's: {:?} / {:?}",
            a.out,
            b.out
        );
        premise!(a.disposition == b.disposition, "{what}: one disposition");
        need!(on.held(0).is_none(), "{what}: nothing held");
        need!(
            on.stored(0) == off.stored(0),
            "{what}: stored hot bytes equal the twin's"
        );
    }
    // The R side: a non-halting DATA_RK with no body holds nothing.
    let mut on = Dev::open_r(inbox::on(PROFILE));
    let mut off = Dev::open_r(NodeConfig::new(PROFILE));
    let f = on.data_rk(1, some_x(0x51), 0, &[]);
    let a = on.offer(&f);
    let b = off.offer(&f);
    need!(
        a.received.is_empty() && a.out == b.out,
        "a DATA_RK with no body: as the twin"
    );
    need!(
        on.stored(0) == off.stored(0),
        "a DATA_RK with no body: stored bytes equal"
    );
}

// ------------------------------------------------------------ budget

/// The budget of draft §8.6.4 for a slot figure: the largest content held.
pub fn budget(dev: &Dev, slot: u32) -> usize {
    (slot as usize)
        .checked_sub(cairn_core::codec::hot_bound() + dev.d.fixed)
        .expect("premise: the slot figure holds a body")
}

/// `i-budget-refuses-before-commit` (H-01): a content one byte above the
/// budget is not held, is delivered as `Deliver`, shown "message not held";
/// a content of exactly the budget is held; the record never exceeds the
/// declared figure. At a declared figure 20 bytes above the minimum, and on
/// the fast link at the default figure.
pub fn inb_budget_refuses_before_commit() {
    let probe = Dev::i(NodeConfig::new(PROFILE));
    let small = (cairn_core::codec::hot_bound() + probe.d.fixed + 20) as u32;
    drop(probe);
    over_and_at(
        PROFILE,
        Some(small),
        "a declared figure 20 above the minimum",
    );
    over_and_at(
        cairn_core::FAST_LINK,
        None,
        "the fast link at the default figure",
    );
}

fn over_and_at(profile: Profile, slot: Option<u32>, what: &str) {
    let config = |p: Profile| match slot {
        Some(s) => inbox::on_with(p, s),
        None => inbox::on(p),
    };
    let probe = Dev::i(NodeConfig::new(profile));
    let figure = slot
        .or_else(inbox::default_bytes)
        .unwrap_or(cairn_conformance::record_bounds::record_bounds().hot_total as u32);
    let limit = budget(&probe, figure);
    premise!(
        probe.largest_content(&profile) > limit,
        "{what}: the profile carries a content above the budget"
    );
    drop(probe);

    let mut dev = Dev::open_i(config(profile), 1);
    let over = vec![0x4f; limit + 1];
    let got = dev.offer(&dev.user(1, &over));
    premise!(
        got.disposition == ACCEPTED,
        "{what}: the over-budget frame: {:?}",
        got.out
    );
    need!(
        got.received.is_empty(),
        "{what}: above the budget, not Received"
    );
    need!(
        got.delivered == vec![over.clone()],
        "{what}: above the budget, Deliver (H-01)"
    );
    need!(
        crate::support::shows_count(&got.out, inbox::not_held()) == 1,
        "{what}: shown 'message not held' (H-01)"
    );
    need!(dev.held(0).is_none(), "{what}: not held");

    let at = vec![0x41; limit];
    let id = dev.id_at(0, 0, 2);
    let frame = dev.user(2, &at);
    dev.receive(&frame, 0, &at, &id, &format!("{what}: exactly the budget"));
    let hot = dev.stored(0);
    need!(
        hot.len() <= figure as usize,
        "{what}: the hot bytes {} never exceed the declared figure {figure}",
        hot.len()
    );
    need!(
        dev.held(0).is_some_and(|w| w.content.len() == limit),
        "{what}: the budget's content is held"
    );
}

/// Extra: the §8.6.4 table against the code. Each profile's largest content
/// is `max_frame - 21 - 33 - 1` (`Dev::largest_content`); a profile whose
/// largest content fits the default budget is "every body" with fullest hot
/// bytes `hot_bound() + 11 + largest`; the fast link's row names the budget
/// itself and its fullest is the default figure. The default figure is the
/// v0.3 line 687 bound.
pub fn inb_record_bound_per_profile() {
    let dev = Dev::i(NodeConfig::new(PROFILE));
    let bound = cairn_conformance::record_bounds::record_bounds().hot_total;
    need!(
        inbox::default_bytes() == Some(bound as u32),
        "InboxConfig::default() is the v0.3 line 687 bound"
    );
    let limit = budget(&dev, bound as u32);
    let hb = cairn_core::codec::hot_bound();
    for profile in [
        cairn_core::MESHTASTIC,
        cairn_core::MESHCORE,
        cairn_core::RETICULUM,
        cairn_core::FAST_LINK,
    ] {
        let row = dev
            .d
            .budget
            .iter()
            .find(|r| r.max_frame == profile.max_frame)
            .unwrap_or_else(|| panic!("draft §8.6.4 has a row for {}", profile.name));
        let largest = dev.largest_content(&profile);
        assert_eq!(
            row.largest, largest,
            "draft §8.6.4 {}: largest content",
            row.profile
        );
        let fullest = if largest <= limit {
            assert!(
                row.held.contains("every body"),
                "draft §8.6.4 {}: held",
                row.profile
            );
            hb + dev.d.fixed + largest
        } else {
            let named = row
                .held
                .split_whitespace()
                .find_map(|w| w.replace(',', "").parse::<usize>().ok())
                .expect("the held cell names the budget");
            assert_eq!(named, limit, "draft §8.6.4 {}: the budget", row.profile);
            bound
        };
        assert_eq!(
            row.fullest, fullest,
            "draft §8.6.4 {}: fullest hot bytes",
            row.profile
        );
        assert!(row.slot > row.fullest, "draft §8.6.4 {}: slot", row.profile);
    }
}
