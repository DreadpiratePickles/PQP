//! Area 3: nothing delivered twice across power cuts (ruling R7-C11 items 1
//! to 4; the checker's `ReleasedAfterRemoval` and `IdConflict`). Each unit
//! cuts power at every mutation of one call, plain and torn, then follows
//! the platform through reboots, signals and later frames with a
//! [`Ledger`]: one body is never released under two ids, an id never
//! carries two bodies, no body within the budget is ever a `Deliver`, and
//! once a removal is seen on the medium that id is never released again. A
//! boot releases a body if and only if the record it loads holds it.

use cairn_core::node::{Disposition, Status};

use crate::common::{count_for, held_content, Ledger};
use crate::inbox::{self, Rel};
use crate::support::{Dev, PROFILE};

const ACCEPTED: Option<Disposition> = Some(Disposition::Accepted);
const NO_TAG: Option<Disposition> = Some(Disposition::NoTag);

const X: &[u8] = b"atk cut body x";
const Y: &[u8] = b"atk cut body y";

fn rel(dev: &Dev, id: &[u8], body: &[u8]) -> Rel {
    Rel {
        peer: dev.peer(0),
        id: id.to_vec(),
        body: body.to_vec(),
    }
}

/// Power off, read what the record the next boot loads holds, boot, and
/// check the boot released exactly that (or nothing). Returns the boot's
/// held content.
fn boot_judged(dev: &mut Dev, ledger: &mut Ledger, what: &str) -> Option<Vec<u8>> {
    dev.power_off();
    let on_medium = held_content(dev, 0);
    let boot = dev.boot();
    ledger.note(&boot, what);
    match &on_medium {
        Some(content) => {
            assert!(
                boot.received.len() == 1 && &boot.received[0].body == content,
                "{what}: expected the boot to release the body its record holds, once; got {} \
                 releases",
                boot.received.len()
            );
        }
        None => assert!(
            boot.received.is_empty(),
            "{what}: expected no release from a record that holds no body; got {:?}",
            boot.received
                .iter()
                .map(|r| r.body.clone())
                .collect::<Vec<_>>()
        ),
    }
    on_medium
}

/// The platform's step: store (the ledger did) and signal `id`, which the
/// node must hold.
fn signal(dev: &mut Dev, id: &[u8], what: &str) {
    assert_eq!(
        dev.kept(id),
        Some(true),
        "{what}: expected kept of the released id to mark it"
    );
}

/// The rest of every chain, from a node that holds X marked and nothing
/// else owed: the tick removes X, a boot releases nothing, X's frame
/// replayed releases nothing, Y is received once and survives a boot under
/// its id, and once removed is never released again.
fn finish(dev: &mut Dev, ledger: &mut Ledger, what: &str) {
    let id_x = dev.id_at(0, 0, 1);
    let id_y = dev.id_at(0, 0, 2);
    let tick = dev.tick(1);
    ledger.note(&tick, &format!("{what}: the removing tick"));
    assert!(
        held_content(dev, 0).is_none(),
        "{what}: expected the uncut tick to remove the marked body"
    );
    ledger.retire(&id_x);
    boot_judged(dev, ledger, &format!("{what}: the boot after the removal"));
    let replay = dev.offer(&dev.user(1, X));
    ledger.note(&replay, &format!("{what}: X replayed"));
    assert!(
        replay.disposition != ACCEPTED && replay.received.is_empty(),
        "{what}: expected X's consumed frame replayed to release nothing; got {:?}",
        replay.disposition
    );
    let got = dev.offer(&dev.user(2, Y));
    ledger.note(&got, &format!("{what}: Y"));
    assert!(
        got.disposition == ACCEPTED && got.received.len() == 1 && got.received[0].id == id_y,
        "{what}: expected Y accepted and released once under its id; got {:?}",
        got.out
    );
    let held = boot_judged(dev, ledger, &format!("{what}: the boot holding Y"));
    assert_eq!(
        held.as_deref(),
        Some(Y),
        "{what}: expected Y held across the boot"
    );
    signal(dev, &id_y, what);
    let tick = dev.tick(2);
    ledger.note(&tick, &format!("{what}: Y's removing tick"));
    ledger.retire(&id_y);
    boot_judged(dev, ledger, &format!("{what}: the last boot"));
    assert_eq!(
        ledger.id_of(X),
        Some(&id_x),
        "{what}: expected X released as new exactly once, under its id"
    );
    assert_eq!(
        ledger.id_of(Y),
        Some(&id_y),
        "{what}: expected Y released as new exactly once, under its id"
    );
}

/// X's receipt (a fresh session) cut at every mutation of the call. A
/// release only from an `Accepted` call; after the boot, either the body is
/// released under its id and its frame is no longer accepted, or nothing was
/// durable and the frame is accepted again, once. Then the chain of
/// [`finish`].
pub fn receipt_then_chain() {
    let mut dry = Dev::open_i(inbox::on(PROFILE), 1);
    let frame = dry.user(1, X);
    let start = dry.mutations();
    let got = dry.offer(&frame);
    assert_eq!(got.disposition, ACCEPTED, "premise: the uncut receipt");
    let steps = dry.mutations() - start;
    assert!(steps > 0, "premise: the receipt mutates");
    println!("atk_cut_receipt_then_chain: {steps} mutations, each cut plain and torn");
    for k in 0..steps {
        for torn in [false, true] {
            let what = format!("receipt cut at {k} of {steps} (torn {torn})");
            let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
            let id = dev.id_at(0, 0, 1);
            let mut ledger = Ledger::default();
            let m = dev.mutations();
            dev.flash.fail_at(m + k, torn);
            let got = dev.offer(&frame);
            ledger.note(&got, &format!("{what}: the cut call"));
            if got.disposition == ACCEPTED {
                assert!(
                    got.received.len() == 1 && got.received[0].id == id,
                    "{what}: expected an Accepted call to release X under its id"
                );
            } else {
                assert!(
                    got.received.is_empty(),
                    "{what}: expected no release from a call whose receipt did not return; got \
                     {:?}",
                    got.disposition
                );
                assert_eq!(
                    dev.kept(&id),
                    Some(false),
                    "{what}: expected kept to find nothing held after a receipt that did not \
                     return"
                );
            }
            let held = boot_judged(&mut dev, &mut ledger, &format!("{what}: the first boot"));
            let again = dev.offer(&frame);
            ledger.note(&again, &format!("{what}: X offered again"));
            if held.is_some() {
                assert!(
                    again.disposition != ACCEPTED && again.received.is_empty(),
                    "{what}: expected X's frame refused after the boot released it (its entry \
                     is consumed); got {:?}",
                    again.disposition
                );
            } else {
                assert!(
                    again.disposition == ACCEPTED && again.received.len() == 1,
                    "{what}: expected X's frame accepted again when nothing was durable \
                     (else the body is lost); got {:?}",
                    again.disposition
                );
            }
            assert_eq!(
                ledger.id_of(X),
                Some(&id),
                "{what}: expected X released under its id by now"
            );
            signal(&mut dev, &id, &what);
            finish(&mut dev, &mut ledger, &what);
        }
    }
}

/// X held, a reboot (its release again, the mark lost), `kept`: the node a
/// removing tick starts from, with the platform's ledger so far.
fn marked_after_boot() -> (Dev, Ledger) {
    let mut dev = Dev::holding(inbox::on(PROFILE), X);
    let id = dev.id_at(0, 0, 1);
    let mut ledger = Ledger::default();
    ledger.note_rels(&[rel(&dev, &id, X)], "the first receipt");
    let boot = dev.reboot();
    ledger.note(&boot, "the boot before the signal");
    signal(&mut dev, &id, "the signal");
    (dev, ledger)
}

/// The tick that removes the marked X, cut at every mutation (the removal's
/// commit and any later commit of the tick). After the boot, X is released
/// again under its id if and only if its record still holds it; once the
/// medium showed it removed it never comes back. Then the chain of
/// [`finish`].
pub fn tick_removal_then_chain() {
    let (mut dry, _) = marked_after_boot();
    let start = dry.mutations();
    dry.tick(1);
    let steps = dry.mutations() - start;
    assert!(steps > 0, "premise: the removing tick mutates");
    println!("atk_cut_tick_removal_then_chain: {steps} mutations, each cut plain and torn");
    for k in 0..steps {
        for torn in [false, true] {
            let what = format!("tick removal cut at {k} of {steps} (torn {torn})");
            let (mut dev, mut ledger) = marked_after_boot();
            let id = dev.id_at(0, 0, 1);
            let m = dev.mutations();
            dev.flash.fail_at(m + k, torn);
            let tick = dev.tick(1);
            ledger.note(&tick, &format!("{what}: the cut tick"));
            dev.power_off();
            if held_content(&dev, 0).is_none() {
                ledger.retire(&id);
            }
            let held = boot_judged(&mut dev, &mut ledger, &format!("{what}: the boot"));
            if held.is_some() {
                signal(&mut dev, &id, &format!("{what}: the signal again"));
            }
            finish(&mut dev, &mut ledger, &what);
        }
    }
}

/// X marked; Y's receipt, which removes X and holds Y in one commit, cut at
/// every mutation of the call. The record holds X or Y, never neither and
/// never both; the boot releases exactly that one; if it is X, Y's frame is
/// accepted again once; X is never released after a record holding Y was
/// seen.
pub fn next_receipt_removal() {
    let prepare = || {
        let mut dev = Dev::holding(inbox::on(PROFILE), X);
        let id = dev.id_at(0, 0, 1);
        let mut ledger = Ledger::default();
        ledger.note_rels(&[rel(&dev, &id, X)], "the first receipt");
        signal(&mut dev, &id, "X");
        (dev, ledger)
    };
    let (mut dry, _) = prepare();
    let fy = dry.user(2, Y);
    let start = dry.mutations();
    let got = dry.offer(&fy);
    assert_eq!(got.disposition, ACCEPTED, "premise: Y uncut");
    let steps = dry.mutations() - start;
    assert!(steps > 0, "premise: Y's receipt mutates");
    println!("atk_cut_next_receipt_removal: {steps} mutations, each cut plain and torn");
    for k in 0..steps {
        for torn in [false, true] {
            let what = format!("Y's receipt cut at {k} of {steps} (torn {torn})");
            let (mut dev, mut ledger) = prepare();
            let id_x = dev.id_at(0, 0, 1);
            let id_y = dev.id_at(0, 0, 2);
            let m = dev.mutations();
            dev.flash.fail_at(m + k, torn);
            let got = dev.offer(&fy);
            ledger.note(&got, &format!("{what}: the cut call"));
            if got.disposition != ACCEPTED {
                assert!(
                    got.received.is_empty(),
                    "{what}: expected no release from a receipt that did not return"
                );
            }
            dev.power_off();
            let on_medium = held_content(&dev, 0);
            assert!(
                on_medium.as_deref() == Some(X) || on_medium.as_deref() == Some(Y),
                "{what}: expected the record to hold X or Y; got {on_medium:?}"
            );
            if on_medium.as_deref() == Some(Y) {
                ledger.retire(&id_x);
            }
            let held = boot_judged(&mut dev, &mut ledger, &format!("{what}: the boot"));
            if held.as_deref() == Some(X) {
                signal(&mut dev, &id_x, &format!("{what}: X again"));
                let again = dev.offer(&fy);
                ledger.note(&again, &format!("{what}: Y offered again"));
                assert!(
                    again.disposition == ACCEPTED
                        && again.received.len() == 1
                        && again.received[0].id == id_y,
                    "{what}: expected Y accepted again once when its receipt was not durable \
                     (else Y is lost); got {:?}",
                    again.disposition
                );
                ledger.retire(&id_x);
            } else {
                let again = dev.offer(&fy);
                ledger.note(&again, &format!("{what}: Y replayed"));
                assert!(
                    again.disposition != ACCEPTED && again.received.is_empty(),
                    "{what}: expected Y's consumed frame refused; got {:?}",
                    again.disposition
                );
            }
            signal(&mut dev, &id_y, &format!("{what}: Y"));
            let tick = dev.tick(1);
            ledger.note(&tick, &format!("{what}: the tick"));
            assert!(
                held_content(&dev, 0).is_none(),
                "{what}: expected the tick to remove Y"
            );
            ledger.retire(&id_y);
            boot_judged(&mut dev, &mut ledger, &format!("{what}: the last boot"));
            let replay = dev.offer(&dev.user(1, X));
            ledger.note(&replay, &format!("{what}: X replayed"));
            assert_eq!(
                replay.disposition, NO_TAG,
                "{what}: expected X's consumed frame to be NoTag"
            );
            assert_eq!(ledger.id_of(X), Some(&id_x), "{what}: X under one id");
            assert_eq!(ledger.id_of(Y), Some(&id_y), "{what}: Y under one id");
        }
    }
}

/// The removing tick cut at every mutation, then the next boot cut at every
/// mutation, then a clean boot: no boot brings back a body whose removal
/// reached the medium, and the clean boot releases X if and only if its
/// record holds it.
pub fn removal_then_boot_cut() {
    let (mut dry, _) = marked_after_boot();
    let start = dry.mutations();
    dry.tick(1);
    let tick_steps = dry.mutations() - start;
    let mut runs = 0usize;
    for k in 0..tick_steps {
        for torn_k in [false, true] {
            // How many mutations the boot after this cut makes.
            let (mut probe, _) = marked_after_boot();
            let m = probe.mutations();
            probe.flash.fail_at(m + k, torn_k);
            probe.tick(1);
            probe.power_off();
            let from = probe.mutations();
            probe.boot();
            let boot_steps = probe.mutations() - from;
            for j in 0..boot_steps.max(1) {
                for torn_j in [false, true] {
                    runs += 1;
                    let what = format!(
                        "tick cut at {k} of {tick_steps} (torn {torn_k}), boot cut at {j} of \
                         {boot_steps} (torn {torn_j})"
                    );
                    let (mut dev, mut ledger) = marked_after_boot();
                    let id = dev.id_at(0, 0, 1);
                    let m = dev.mutations();
                    dev.flash.fail_at(m + k, torn_k);
                    let tick = dev.tick(1);
                    ledger.note(&tick, &format!("{what}: the cut tick"));
                    dev.power_off();
                    let removed = held_content(&dev, 0).is_none();
                    if removed {
                        ledger.retire(&id);
                    }
                    if boot_steps > 0 {
                        let m = dev.mutations();
                        dev.flash.fail_at(m + j, torn_j);
                    }
                    if let Ok(first) = dev.try_boot() {
                        ledger.note(&first, &format!("{what}: the cut boot"));
                    }
                    dev.power_off();
                    let still = held_content(&dev, 0).is_some();
                    assert!(
                        !(removed && still),
                        "{what}: expected a cut boot never to bring back a removed body"
                    );
                    let held =
                        boot_judged(&mut dev, &mut ledger, &format!("{what}: the clean boot"));
                    if held.is_some() {
                        signal(&mut dev, &id, &format!("{what}: the signal again"));
                    }
                    finish(&mut dev, &mut ledger, &what);
                }
            }
        }
    }
    assert!(runs > 0, "premise: at least one double cut ran");
    println!("atk_cut_removal_then_boot_cut: {tick_steps} tick mutations, {runs} double cuts");
}

/// The deletion of a session holding an unmarked X, cut at every mutation
/// (ruling O-6, item 3: a deletion whose commit did not return shows
/// nothing; the next boot either loads the row and releases X again under
/// its id, or does not and releases nothing). A call that returned `Ok`
/// shows `InboxDiscarded` once and its row never comes back. Never another
/// id, never a release of a row the table no longer lists.
pub fn delete_with_unmarked() {
    let mut dry = Dev::holding(inbox::on(PROFILE), X);
    let peer = dry.peer(0);
    let start = dry.mutations();
    let _ = dry.node().delete_session(&peer);
    let steps = dry.mutations() - start;
    assert!(steps > 0, "premise: the deletion mutates");
    println!("atk_cut_delete_with_unmarked: {steps} mutations, each cut plain and torn");
    for k in 0..steps {
        for torn in [false, true] {
            let what = format!("deletion cut at {k} of {steps} (torn {torn})");
            let mut dev = Dev::holding(inbox::on(PROFILE), X);
            let id = dev.id_at(0, 0, 1);
            let mut ledger = Ledger::default();
            ledger.note_rels(&[rel(&dev, &id, X)], "the first receipt");
            let m = dev.mutations();
            dev.flash.fail_at(m + k, torn);
            let result = dev.node().delete_session(&peer);
            let returned = result.is_ok();
            if let Ok(outputs) = &result {
                assert_eq!(
                    count_for(outputs, peer, Status::InboxDiscarded),
                    1,
                    "{what}: expected a returned deletion to show InboxDiscarded once; got \
                     {outputs:?}"
                );
            }
            dev.power_off();
            let boot = dev.boot();
            ledger.note(&boot, &format!("{what}: the boot"));
            let listed = dev.sessions_rows().iter().any(|row| row.peer == peer);
            if returned {
                assert!(
                    !listed && boot.received.is_empty(),
                    "{what}: expected a returned deletion to stay deleted with nothing released"
                );
            }
            if listed {
                dev.expect_release(
                    &boot.received,
                    0,
                    X,
                    &id,
                    &format!("{what}: the row loaded"),
                );
            } else {
                assert!(
                    boot.received.is_empty(),
                    "{what}: expected no release for a row the table no longer lists; got {:?}",
                    boot.received
                );
            }
            let again = dev.offer(&dev.user(1, X));
            ledger.note(&again, &format!("{what}: X replayed"));
            assert!(
                again.received.is_empty(),
                "{what}: expected X's consumed frame replayed to release nothing"
            );
        }
    }
}
