//! Area 4: misuse of `Node::kept` (ruling R7-C11 item 3: it commits
//! nothing and marks the held body if, and only if, a loaded session holds a
//! body under exactly that id). A mark the platform did not earn would let
//! the next commit remove a body the platform never stored
//! (`RemovedBeforeKept`). Every call goes through `Dev::kept`, which also
//! checks that it committed nothing.

use cairn_core::node::{Disposition, Output, Status};
use cairn_core::Dir;

use crate::common::{count_for, held_content};
use crate::inbox;
use crate::support::{any_record_holds, Dev, PROFILE};

const ACCEPTED: Option<Disposition> = Some(Disposition::Accepted);
const KEPT: Option<Disposition> = Some(Disposition::Kept);

/// Session 0 still holds `content` unmarked: a tick does not remove it, and
/// the next frame under a held tag is refused (H-05).
fn still_unmarked(dev: &mut Dev, content: &[u8], next: u8, what: &str) {
    dev.tick(1);
    assert_eq!(
        held_content(dev, 0).as_deref(),
        Some(content),
        "{what}: expected the unmarked body to survive the tick (no mark was earned); it was \
         removed"
    );
    let got = dev.offer(&dev.user(next, b"probe while unmarked"));
    assert_eq!(
        got.disposition, KEPT,
        "{what}: expected the session still stalled (H-05: Kept); got {:?}",
        got.disposition
    );
}

/// Every wrong id: each byte of the right id flipped three ways, all zero,
/// all 0xff, the other direction byte, the next entry, the same counter in
/// epoch 1, counter 0. Each is NotHeld and marks nothing; the right id then
/// marks and the tick removes. (An id of the wrong length cannot be built:
/// `InboxId` is a fixed array, so the API makes it unrepresentable.)
pub fn every_wrong_id() {
    let x = b"only this body";
    let mut dev = Dev::holding(inbox::on(PROFILE), x);
    let id = dev.id_at(0, 0, 1);
    let mut wrong: Vec<(String, Vec<u8>)> = Vec::new();
    for at in 0..id.len() {
        for mask in [0x01u8, 0x80, 0xff] {
            let mut bad = id.clone();
            bad[at] ^= mask;
            wrong.push((format!("byte {at} xor {mask:#04x}"), bad));
        }
    }
    wrong.push(("all zero".to_string(), vec![0; id.len()]));
    wrong.push(("all 0xff".to_string(), vec![0xff; id.len()]));
    let other_dir = match dev.recv_dir() {
        Dir::I2R => Dir::R2I,
        Dir::R2I => Dir::I2R,
    };
    wrong.push((
        "the other direction".to_string(),
        dev.d.id(&dev.th(0), other_dir, 0, Dev::counter(0, 1)),
    ));
    wrong.push(("the next entry".to_string(), dev.id_at(0, 0, 2)));
    wrong.push(("epoch 1".to_string(), dev.id(0, 1, Dev::counter(0, 1))));
    wrong.push(("counter 0".to_string(), dev.id(0, 0, 0)));
    for (what, bad) in &wrong {
        assert_ne!(bad, &id, "premise: {what} differs from the id");
        assert_eq!(
            dev.kept(bad),
            Some(false),
            "{what}: expected NotHeld for a wrong id; got Marked"
        );
    }
    still_unmarked(&mut dev, x, 2, "after every wrong id");
    assert_eq!(dev.kept(&id), Some(true), "the right id marks");
    dev.tick(2);
    assert!(
        held_content(&dev, 0).is_none(),
        "expected the tick to remove the body marked by the right id"
    );
}

/// `kept` twice (Marked both times, nothing committed, the body still
/// stored until a commit), then after the removal (NotHeld), after a reboot
/// (NotHeld), and the old id against a newer body (NotHeld, the newer body
/// stays unmarked and survives a tick and a boot).
pub fn twice_and_stale() {
    let x = b"signalled twice";
    let y = b"the newer body";
    let mut dev = Dev::holding(inbox::on(PROFILE), x);
    let id_x = dev.id_at(0, 0, 1);
    let id_y = dev.id_at(0, 0, 2);
    assert_eq!(dev.kept(&id_x), Some(true), "the first signal marks");
    assert_eq!(
        dev.kept(&id_x),
        Some(true),
        "expected a repeated signal to answer Marked again (the platform signals again for a \
         repeated id)"
    );
    assert_eq!(
        held_content(&dev, 0).as_deref(),
        Some(x.as_slice()),
        "expected the twice-marked body still stored until a commit"
    );
    let tick = dev.tick(1);
    assert!(tick.mutated, "the tick commits the removal");
    assert!(held_content(&dev, 0).is_none(), "removed by the tick");
    assert_eq!(
        dev.kept(&id_x),
        Some(false),
        "expected NotHeld after the removal"
    );
    let again = dev.tick(2);
    assert!(
        !again.mutated,
        "expected nothing left for a second tick to remove"
    );
    let boot = dev.reboot();
    assert!(
        boot.received.is_empty(),
        "expected nothing released after the removal"
    );
    assert_eq!(
        dev.kept(&id_x),
        Some(false),
        "expected NotHeld after the reboot"
    );

    dev.receive(&dev.user(2, y), 0, y, &id_y, "the newer body");
    assert_eq!(
        dev.kept(&id_x),
        Some(false),
        "expected the old id NotHeld against the newer body"
    );
    still_unmarked(&mut dev, y, 3, "after the old id");
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, y, &id_y, "the newer body at the boot");
    assert_eq!(dev.kept(&id_x), Some(false), "the old id after the boot");
    still_unmarked(&mut dev, y, 3, "after the old id, after the boot");
    assert_eq!(dev.kept(&id_y), Some(true), "the newer id marks");
    dev.tick(3);
    assert!(held_content(&dev, 0).is_none(), "the newer body removed");
}

/// `kept` before the receipt: of the entry about to be received and of a
/// later one, NotHeld, and the body received afterwards is unmarked. `kept`
/// after a receipt whose commit was refused (store not stopped) and after a
/// receipt cut by a power loss at each mutation: NotHeld, and the body the
/// boot or the next offer releases is unmarked.
pub fn before_receipt() {
    let x = b"signalled too early";
    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let id = dev.id_at(0, 0, 1);
    assert_eq!(dev.kept(&id), Some(false), "NotHeld before the receipt");
    assert_eq!(
        dev.kept(&dev.id_at(0, 0, 2)),
        Some(false),
        "NotHeld for a later entry"
    );
    dev.receive(
        &dev.user(1, x),
        0,
        x,
        &id,
        "the receipt after an early signal",
    );
    still_unmarked(&mut dev, x, 2, "after an early signal");

    // A refused receipt commit: nothing written, the store goes on.
    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let frame = dev.user(1, x);
    dev.flash.refuse_key_writes(dev.k.hot_id, 0);
    let got = dev.offer(&frame);
    assert!(
        dev.flash.refused() > 0 && got.disposition != ACCEPTED,
        "premise: the receipt was refused: {:?}",
        got.disposition
    );
    assert_eq!(
        dev.kept(&id),
        Some(false),
        "expected NotHeld after a refused receipt"
    );
    dev.flash.lift();
    dev.receive(&frame, 0, x, &id, "the frame after the refusal");
    still_unmarked(&mut dev, x, 2, "after a signal for a refused receipt");

    // A receipt cut at every mutation.
    let mut dry = Dev::open_i(inbox::on(PROFILE), 1);
    let start = dry.mutations();
    dry.offer(&frame);
    let steps = dry.mutations() - start;
    assert!(steps > 0, "premise: the receipt mutates");
    for k in 0..steps {
        for torn in [false, true] {
            let what = format!("receipt cut at {k} of {steps} (torn {torn})");
            let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
            let m = dev.mutations();
            dev.flash.fail_at(m + k, torn);
            let got = dev.offer(&frame);
            if got.disposition != ACCEPTED {
                assert_eq!(
                    dev.kept(&id),
                    Some(false),
                    "{what}: expected NotHeld after a receipt that did not return"
                );
            }
            let boot = dev.reboot();
            if boot.received.is_empty() {
                dev.receive(&frame, 0, x, &id, &format!("{what}: offered again"));
            } else {
                dev.expect_release(&boot.received, 0, x, &id, &what);
            }
            still_unmarked(&mut dev, x, 2, &what);
        }
    }
}

/// `kept` after the session was deleted: (a) unmarked (the deletion shows
/// `InboxDiscarded`), (b) marked (it shows nothing): NotHeld before and
/// after a reboot, nothing released. (c) Two sessions each holding a body:
/// the id of one marks only that one; the deletion of the other leaves the
/// first's mark and body alone.
pub fn after_delete() {
    for marked in [false, true] {
        let what = if marked { "(b) marked" } else { "(a) unmarked" };
        let x = b"held when deleted";
        let mut dev = Dev::holding(inbox::on(PROFILE), x);
        let id = dev.id_at(0, 0, 1);
        let peer = dev.peer(0);
        if marked {
            assert_eq!(dev.kept(&id), Some(true), "{what}: the mark");
        }
        let outputs: Vec<Output> = dev
            .node()
            .delete_session(&peer)
            .expect("premise: the deletion goes ahead");
        let shown = count_for(&outputs, peer, Status::InboxDiscarded);
        assert_eq!(
            shown,
            usize::from(!marked),
            "{what}: expected InboxDiscarded iff the body was unmarked (O-6); got {outputs:?}"
        );
        assert_eq!(
            dev.kept(&id),
            Some(false),
            "{what}: expected NotHeld after the deletion"
        );
        let boot = dev.reboot();
        assert!(
            boot.received.is_empty() && boot.delivered.is_empty(),
            "{what}: expected nothing released after the deletion; got {:?}",
            boot.out
        );
        assert_eq!(
            dev.kept(&id),
            Some(false),
            "{what}: expected NotHeld after the reboot"
        );
        assert!(
            !any_record_holds(&dev.flash, x),
            "{what}: expected the deleted body gone from the flash"
        );
    }

    // (c) Two sessions share the chain keys (fixture): s0 takes X; while s0
    // is unmarked, Y under the next entry goes to s1.
    let x = b"held by session zero";
    let y = b"held by session one";
    let mut dev = Dev::open_i(inbox::on(PROFILE), 2);
    let id0 = dev.id_at(0, 0, 1);
    let id1 = dev.id_at(1, 0, 2);
    dev.receive(&dev.user(1, x), 0, x, &id0, "(c) s0 holds X");
    dev.receive(&dev.user(2, y), 1, y, &id1, "(c) s1 holds Y");
    assert_eq!(
        dev.kept(&dev.id_at(1, 0, 1)),
        Some(false),
        "(c) expected s1's id for X's entry NotHeld"
    );
    assert_eq!(
        dev.kept(&dev.id_at(0, 0, 2)),
        Some(false),
        "(c) expected s0's id for Y's entry NotHeld"
    );
    assert_eq!(dev.kept(&id1), Some(true), "(c) Y's id marks Y");
    let peer0 = dev.peer(0);
    let outputs: Vec<Output> = dev
        .node()
        .delete_session(&peer0)
        .expect("premise: s0's deletion goes ahead");
    assert_eq!(
        count_for(&outputs, peer0, Status::InboxDiscarded),
        1,
        "(c) expected s0's unmarked X shown discarded; got {outputs:?}"
    );
    assert_eq!(dev.kept(&id0), Some(false), "(c) X's id after its deletion");
    assert_eq!(
        held_content(&dev, 1).as_deref(),
        Some(y.as_slice()),
        "(c) expected s1's Y untouched by s0's deletion"
    );
    dev.tick(1);
    assert!(
        held_content(&dev, 1).is_none(),
        "(c) expected s1's mark to survive s0's deletion, so the tick removes Y"
    );
    let boot = dev.reboot();
    assert!(
        boot.received.is_empty(),
        "(c) expected nothing released after both bodies went; got {:?}",
        boot.received
            .iter()
            .map(|r| r.body.clone())
            .collect::<Vec<_>>()
    );
}
