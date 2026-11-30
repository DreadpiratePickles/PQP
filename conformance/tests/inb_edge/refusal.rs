//! Invariants 2 and 4 at the deletion the existing units do not drive.
//!
//! - A deletion whose global key write is refused with nothing written (the
//!   store stays usable) shows nothing, leaves the row and the body, and the
//!   next boot releases that body once. `o6_refused_delete_shows_nothing`
//!   covers only the unknown-peer refusal, which never calls the store.
//! - A deletion after the removal commit has already returned shows no
//!   `InboxDiscarded`: the body was released, and a discard is not a second
//!   notice. `o6_delete_marked_shows_nothing` deletes while the body is still
//!   stored.
//! - A deletion whose own commit is cut, and a deletion asked of a store that
//!   has already stopped, both return `Err` and the boot shows no
//!   `InboxDiscarded`. The boot releases the body if and only if the record
//!   still holds it.
//! - A session halted in RAM while it holds a marked body (the public path:
//!   a later receipt answered `Io`) makes no removal commit. Deleting it on
//!   that stopped store shows nothing, and the reboot releases the body.

use cairn_core::error::CoreError;
use cairn_core::node::{Disposition, Status};

use crate::common::{count_for, held_content};
use crate::inbox;
use crate::support::{Dev, PROFILE};

const BODY: &[u8] = b"edge refused delete";
const REMOVED: &[u8] = b"edge already removed";
const CUT: &[u8] = b"edge poisoned delete";
const HALTED: &[u8] = b"edge halted marked";

fn discarded(out: &[cairn_core::node::Output], peer: cairn_core::Fingerprint) -> usize {
    count_for(out, peer, Status::InboxDiscarded)
}

fn listed(dev: &Dev, peer: cairn_core::Fingerprint) -> bool {
    dev.sessions_rows().iter().any(|row| row.peer == peer)
}

/// The boot shows no `InboxDiscarded` and no `Deliver`. It releases `body`
/// once under `id` if and only if it loads the row. A commit that removed
/// the row and then stopped can leave the raw record bytes behind; the boot
/// does not load that row (O-6, call 3), so those bytes are not a second copy.
fn boot_matches(dev: &mut Dev, body: &[u8], id: &[u8], what: &str) {
    dev.power_off();
    let boot = dev.boot();
    let peer = dev.peer(0);
    assert_eq!(
        discarded(&boot.out, peer),
        0,
        "{what}: the boot shows no InboxDiscarded, got {:?}",
        boot.out
    );
    assert!(
        boot.delivered.is_empty(),
        "{what}: the boot does not Deliver, got {:?}",
        boot.delivered
    );
    if listed(dev, peer) {
        assert_eq!(
            held_content(dev, 0).as_deref(),
            Some(body),
            "{what}: a loaded row still holds the body"
        );
        assert_eq!(
            boot.received.len(),
            1,
            "{what}: the boot releases the loaded body once, got {:?}",
            boot.received
        );
        assert_eq!(boot.received[0].id, id, "{what}: under its id");
        assert_eq!(boot.received[0].body, body, "{what}: the same body");
    } else {
        assert!(
            boot.received.is_empty(),
            "{what}: a row the boot did not load releases nothing, got {:?}",
            boot.received
        );
    }
}

/// The session `sessions()` is serving for `peer`: its row is listed and its
/// RAM session is loaded. Listing alone reads the store table
/// (`Node::sessions` takes the peer from `entry`), so a refused deletion that
/// cleared only RAM would still look listed.
fn served<'a>(
    rows: &'a [cairn_core::node::SessionRow],
    peer: cairn_core::Fingerprint,
) -> &'a cairn_core::node::SessionRow {
    let found: Vec<_> = rows.iter().filter(|row| row.peer == peer).collect();
    assert_eq!(found.len(), 1, "one row for the peer, got {found:?}");
    found[0]
}

/// Store refuses the deletion's key write and does not stop. The call shows
/// nothing. Before any reboot the session is still served in RAM, a second
/// deletion reaches the store again, and a later commit is accepted, so the
/// store was not poisoned. The reboot then releases the body once.
pub fn refused_delete_keeps_row_and_body() {
    let mut dev = Dev::holding(inbox::on(PROFILE), BODY);
    let peer = dev.peer(0);
    let id = dev.id_at(0, 0, 1);
    let before = dev.mutations();
    dev.flash.refuse_key_writes(dev.k.global_id, 0);
    let result = dev.node().delete_session(&peer);
    assert!(
        matches!(result, Err(CoreError::Store(_))),
        "a refused deletion returns Store and no outputs, got {result:?}"
    );
    assert!(
        dev.flash.refused() > 0,
        "premise: the global key write was refused"
    );
    assert_eq!(
        dev.mutations(),
        before,
        "a refusal with nothing written does not mutate"
    );
    // Before any reboot. `listed` is the store table; `view` is the RAM session.
    let rows = dev.sessions_rows();
    let row = served(&rows, peer);
    assert!(
        row.view.is_some(),
        "the session is still served in RAM: a refused deletion that did not \
         poison the store does not clear the row"
    );
    assert_eq!(
        dev.held(0).map(|wrapped| wrapped.content),
        Some(BODY.to_vec()),
        "the body stays on the medium"
    );
    // The refusal is still armed. A cleared RAM row would make this call answer
    // "no such session" only if the lookup used RAM; it uses the store table,
    // so the call reaching the store is the table, and `view` above is the RAM.
    let refused_once = dev.flash.refused();
    let again = dev.node().delete_session(&peer);
    assert!(
        matches!(again, Err(CoreError::Store(_))),
        "a second deletion reaches the store and is refused, not 'no such session', got {again:?}"
    );
    assert!(
        dev.flash.refused() > refused_once,
        "the second deletion's key write was refused, so the call reached the store \
         rather than a store that had already stopped"
    );
    assert_eq!(
        dev.mutations(),
        before,
        "the second refusal writes nothing either"
    );
    assert!(
        served(&dev.sessions_rows(), peer).view.is_some(),
        "the session is still served after the second refusal"
    );
    // The refusal is lifted. A poisoned store would refuse this commit too.
    dev.flash.lift();
    let sent = dev
        .send(0, b"edge store still takes a commit")
        .expect("premise: the store is not poisoned; a later commit returns");
    assert!(
        sent.mutated,
        "premise: that commit wrote, so the store had not stopped"
    );
    assert_eq!(
        discarded(&sent.out, peer),
        0,
        "the later commit shows no InboxDiscarded, got {:?}",
        sent.out
    );
    assert!(
        sent.delivered.is_empty(),
        "the later commit does not Deliver the held body, got {:?}",
        sent.delivered
    );
    assert_eq!(
        dev.held(0).map(|wrapped| wrapped.content),
        Some(BODY.to_vec()),
        "the body is still held after the later commit"
    );
    boot_matches(&mut dev, BODY, &id, "after the refused deletion");
    assert_eq!(
        dev.held(0).map(|wrapped| wrapped.content),
        Some(BODY.to_vec()),
        "the body is still held after the boot released it"
    );
}

/// The removal commit has returned and the record no longer holds the body.
/// A later deletion shows no `InboxDiscarded` and releases nothing.
pub fn delete_after_removal_shows_nothing() {
    let mut dev = Dev::holding(inbox::on(PROFILE), REMOVED);
    let peer = dev.peer(0);
    let id = dev.id_at(0, 0, 1);
    dev.mark(&id, "edge already removed");
    let tick = dev.tick(1);
    assert!(
        dev.held(0).is_none(),
        "premise: the tick removed the marked body"
    );
    assert_eq!(
        tick.count(Status::InboxDiscarded),
        0,
        "removing a body that was already released shows no InboxDiscarded, got {:?}",
        tick.out
    );
    let outputs = dev
        .node()
        .delete_session(&peer)
        .expect("the deletion's commit returns");
    assert_eq!(
        discarded(&outputs, peer),
        0,
        "a deletion after the removal shows no InboxDiscarded, got {outputs:?}"
    );
    assert!(
        outputs.iter().all(|output| !matches!(
            output,
            cairn_core::node::Output::Received { .. } | cairn_core::node::Output::Deliver { .. }
        )),
        "the deletion does not release the body again, got {outputs:?}"
    );
    let boot = dev.reboot();
    assert!(
        boot.received.is_empty() && boot.delivered.is_empty(),
        "a reboot releases nothing, got received {:?} delivered {:?}",
        boot.received,
        boot.delivered
    );
    assert_eq!(
        discarded(&boot.out, peer),
        0,
        "the boot does not discard a body that was already removed, got {:?}",
        boot.out
    );
}

/// The deletion's own commit is cut at its first mutation and at its last,
/// plain and torn. `Err` carries no status. The boot discards nothing and
/// releases the body if and only if the record holds it.
pub fn poisoned_delete_shows_nothing() {
    let mut dry = Dev::holding(inbox::on(PROFILE), CUT);
    let peer = dry.peer(0);
    let start = dry.mutations();
    let result = dry.node().delete_session(&peer);
    assert!(result.is_ok(), "premise: the uncut deletion returns");
    let steps = dry.mutations() - start;
    assert!(steps > 0, "premise: the deletion mutates");
    for (k, torn) in [(0, false), (0, true), (steps - 1, false), (steps - 1, true)] {
        let what = format!("deletion cut at {k} of {steps} (torn {torn})");
        let mut dev = Dev::holding(inbox::on(PROFILE), CUT);
        let id = dev.id_at(0, 0, 1);
        let m = dev.mutations();
        dev.flash.fail_at(m + k, torn);
        let result = dev.node().delete_session(&peer);
        assert!(
            matches!(result, Err(CoreError::Store(_))),
            "{what}: a cut deletion shows nothing, got {result:?}"
        );
        boot_matches(&mut dev, CUT, &id, &what);
    }

    // The store has already stopped, on a send, before the deletion is asked.
    let mut dev = Dev::holding(inbox::on(PROFILE), CUT);
    let id = dev.id_at(0, 0, 1);
    let m = dev.mutations();
    dev.flash.io_at(m, false);
    let sent = dev.send(0, b"edge poison first");
    assert!(
        sent.is_err(),
        "premise: the send stops the store, got {sent:?}"
    );
    assert_eq!(dev.flash.io_hits(), 1, "premise: the Io fault was hit");
    let result = dev.node().delete_session(&peer);
    assert!(
        matches!(result, Err(CoreError::Store(_))),
        "a deletion on a stopped store shows nothing, got {result:?}"
    );
    boot_matches(
        &mut dev,
        CUT,
        &id,
        "a deletion asked after the store had stopped",
    );
}

/// Marked body, then a later receipt answered `Io`: the session is halted in
/// RAM and the tick does not remove the body. The deletion on that stopped
/// store shows nothing. The reboot releases the body once.
pub fn ram_halt_marked_delete_shows_nothing() {
    let mut dev = Dev::holding(inbox::on(PROFILE), HALTED);
    let peer = dev.peer(0);
    let id = dev.id_at(0, 0, 1);
    dev.mark(&id, "edge halted marked");
    let later = dev.user(2, b"edge later");
    let m = dev.mutations();
    dev.flash.io_at(m, false);
    let got = dev.offer(&later);
    assert_eq!(dev.flash.io_hits(), 1, "premise: the Io fault was hit");
    assert_eq!(
        got.disposition,
        Some(Disposition::NotCommitted),
        "premise: the later receipt did not return, got {:?}",
        got.disposition
    );
    assert!(
        got.received.is_empty(),
        "premise: the later receipt released nothing"
    );
    let tick = dev.tick(1);
    assert!(
        !tick.mutated,
        "a session halted in RAM, holding a marked body, makes no removal commit"
    );
    assert_eq!(
        dev.held(0).map(|wrapped| wrapped.content),
        Some(HALTED.to_vec()),
        "the marked body is still on the medium"
    );
    let result = dev.node().delete_session(&peer);
    assert!(
        matches!(result, Err(CoreError::Store(_))),
        "deleting on the stopped store shows nothing, got {result:?}"
    );
    boot_matches(
        &mut dev,
        HALTED,
        &id,
        "halted while marked, then a deletion on the stopped store",
    );
}
