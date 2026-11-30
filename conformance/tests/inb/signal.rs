//! The signal and removal units of the inbox (design note section 11.1):
//! H-05 while unmarked, `kept`, removal at the next commit or at the tick,
//! release at boot, cuts of the removal and of the boot, the platform.

use cairn_core::node::{Disposition, NodeConfig};
use cairn_store::SessionStatus;

use crate::inbox;
use crate::receipt::quiet_unless_accepted;
use crate::support::{
    any_record_holds, contains, shows_count, some_x, stored_hot, stored_hot_at, Dev, Op, XorShift,
    PROFILE,
};
use crate::{need, premise};

const ACCEPTED: Option<Disposition> = Some(Disposition::Accepted);
const KEPT: Option<Disposition> = Some(Disposition::Kept);

fn x_id(dev: &Dev) -> Vec<u8> {
    dev.id_at(0, 0, 1)
}

/// The node holding X marked.
fn marked(content: &[u8]) -> Dev {
    let mut dev = Dev::holding(inbox::on(PROFILE), content);
    let id = x_id(&dev);
    dev.mark(&id, "X");
    dev
}

// ------------------------------------------------------------ H-05

/// `i-unkept-refuses-before-trial` (H-05): while X is unmarked, a frame
/// under a held tag of that session is `Kept` with no AEAD trial, nothing
/// committed, `Unkept` shown once; K-04 comes first; after the mark the
/// frame is accepted.
pub fn inb_unkept_refuses_before_trial() {
    let mut dev = Dev::holding(inbox::on(PROFILE), b"unmarked x");
    let y = dev.user(2, b"waiting y");
    let got = dev.offer(&y);
    need!(got.disposition == KEPT, "H-05: Kept: {:?}", got.disposition);
    need!(
        got.trials == 0,
        "H-05: no AEAD trial (audit AeadTrial): {}",
        got.trials
    );
    need!(!got.mutated && !got.changed, "H-05: nothing committed");
    need!(
        got.received.is_empty() && got.delivered.is_empty(),
        "H-05: nothing released"
    );
    need!(
        shows_count(&got.out, inbox::unkept()) == 1,
        "H-05: Unkept shown: {:?}",
        got.out
    );
    let z = dev.user(3, b"waiting z");
    let again = dev.offer(&z);
    need!(again.disposition == KEPT && again.trials == 0, "H-05 again");
    need!(
        shows_count(&again.out, inbox::unkept()) == 0,
        "H-05: shown once until a mark"
    );
    // K-04 is decided first: an over-long frame under a held tag is K-04.
    let mut long = dev.user(4, b"k-04");
    long.resize(PROFILE.max_frame + 1, 0);
    let k04 = dev.offer(&long);
    need!(
        k04.disposition == KEPT && !k04.mutated,
        "K-04 before H-05: Kept"
    );
    need!(
        shows_count(&k04.out, inbox::unkept()) == 0,
        "K-04 before H-05: the frame is K-04's, not H-05's: {:?}",
        k04.out
    );
    let id = x_id(&dev);
    dev.mark(&id, "X");
    let id_y = dev.id_at(0, 0, 2);
    dev.receive(&y, 0, b"waiting y", &id_y, "Y after the mark");
}

/// `i-unkept-moves-nothing`: while unmarked, a burst (user, statement,
/// DATA_RK, RESYNC, a tampered frame) leaves every stored byte and the RAM
/// state as it was: after the mark and the tick's removal, the record
/// equals that of a twin that saw no burst.
pub fn inb_unkept_moves_nothing() {
    let mut a = Dev::holding(inbox::on(PROFILE), b"unmarked x");
    let mut b = Dev::holding(inbox::on(PROFILE), b"unmarked x");
    let before = a.dump();
    let mut tampered = a.user(5, b"m-04");
    let last = tampered.len() - 1;
    tampered[last] ^= 0x04;
    let burst = vec![
        ("a user message", a.user(2, b"burst")),
        ("a statement", a.statement(3, 2, 1)),
        ("a DATA_RK", a.data_rk(4, some_x(0x53), 0, &a.k.user(b"rk"))),
        ("a RESYNC", a.resync(2, 0, false)),
        ("a tampered frame", tampered),
    ];
    for (what, frame) in &burst {
        let got = a.offer(frame);
        need!(!got.mutated, "{what}: nothing committed while unmarked");
        quiet_unless_accepted(&got, what);
        need!(
            got.received.is_empty(),
            "{what}: nothing released while unmarked"
        );
    }
    need!(a.dump() == before, "the burst left every stored byte");
    let id = x_id(&a);
    a.mark(&id, "a: X");
    b.mark(&id, "b: X");
    a.tick(1);
    b.tick(1);
    need!(
        a.stored(0) == b.stored(0),
        "after the removal, RAM state equals the twin's"
    );
    // Every burst frame is still acceptable after the mark.
    let got = a.offer(&burst[0].1);
    need!(
        got.disposition == ACCEPTED,
        "the burst's user message after the mark"
    );
}

/// `i-unkept-collision-tries-others`: one tag held by two sessions; s0
/// holds an unmarked body, so the frame is tried for s1 and accepted there.
pub fn inb_unkept_collision_tries_others() {
    let mut dev = Dev::open_i(inbox::on(PROFILE), 2);
    let x = dev.user(1, b"to s0");
    let id0 = dev.id_at(0, 0, 1);
    dev.receive(
        &x,
        0,
        b"to s0",
        &id0,
        "s0 takes the first frame (table order)",
    );
    let y = dev.user(2, b"tried for s1");
    let id1 = dev.id_at(1, 0, 2);
    let got = dev.receive(&y, 1, b"tried for s1", &id1, "the shared tag, s0 unmarked");
    need!(got.trials > 0, "s1 was tried");
    need!(
        dev.held(0).is_some_and(|w| w.content == b"to s0"),
        "s0 still holds its body"
    );
}

/// `i-unkept-not-removed-by-commits`: while unmarked, a send commit and a
/// boot's commits with its RESYNC emission each keep the body, and each boot
/// releases it again. A statement emission commit is not reached by these
/// fixtures while a body waits (progress.md, not pinned).
pub fn inb_unkept_not_removed_by_commits() {
    let mut dev = Dev::holding(inbox::on(PROFILE), b"unmarked x");
    let id = x_id(&dev);
    let sent = dev.send(0, b"a send");
    premise!(
        sent.as_ref().is_ok_and(|g| g.mutated),
        "the send commits: {:?}",
        sent.err()
    );
    need!(
        dev.held(0).is_some_and(|w| w.content == b"unmarked x"),
        "kept by a send commit"
    );
    // A tick commits nothing here (no statement is owed); if a build makes
    // it commit, that commit keeps the body too.
    dev.tick(60_001);
    need!(dev.held(0).is_some(), "kept across a tick while unmarked");
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, b"unmarked x", &id, "the first boot");
    need!(dev.held(0).is_some(), "kept by the boot's commits");
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, b"unmarked x", &id, "the second boot");
}

// ------------------------------------------------------------ kept

/// Extra: `kept` commits nothing (the stored bytes and the mutation count
/// are unchanged; `Dev::kept` checks every call).
pub fn inb_kept_commits_nothing() {
    let mut dev = Dev::holding(inbox::on(PROFILE), b"x");
    let before = dev.mutations();
    let id = x_id(&dev);
    dev.mark(&id, "X");
    need!(dev.mutations() == before, "kept mutated nothing");
    need!(dev.held(0).is_some(), "still held until a commit");
}

/// `i-kept-then-next-commit-removes`: after `kept`, the session's next
/// commit removes the body: (a) a send; (b) the next receipt, which holds
/// the new body. A reboot then releases nothing of X.
pub fn inb_kept_then_next_commit_removes() {
    let mut dev = marked(b"x");
    let sent = dev.send(0, b"the removing send");
    premise!(sent.is_ok(), "the send: {:?}", sent.err());
    need!(dev.held(0).is_none(), "(a) removed by the send commit");
    let boot = dev.reboot();
    need!(
        boot.received.is_empty(),
        "(a) nothing released after the removal"
    );

    let mut dev = marked(b"x");
    let y = dev.user(2, b"y");
    let id_y = dev.id_at(0, 0, 2);
    dev.receive(&y, 0, b"y", &id_y, "(b) Y's receipt");
    need!(
        dev.held(0).is_some_and(|w| w.content == b"y"),
        "(b) Y replaces X in one commit"
    );
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, b"y", &id_y, "(b) only Y at boot");
}

/// `i-kept-then-tick-removes`: after `kept` with no other commit, the next
/// tick commits the removal (a hot commit leaving version-3 bytes); a reboot
/// releases nothing;
/// a second tick commits nothing more.
pub fn inb_kept_then_tick_removes() {
    let mut dev = marked(b"x");
    let start = dev.mutations();
    let before = stored_hot_at(&dev.flash, 0).map(|(g, _)| g);
    let tick = dev.tick(1);
    need!(tick.mutated, "the tick commits the removal");
    // Round 2 (B1): was `tick.sealed.contains(&hot_id)`, a store audit event
    // the core never emits. The same fact from the medium: the tick wrote the
    // hot record and a key slot, the loadable generation advanced, and it
    // holds plain version-3 bytes (no wrapper).
    let ops = dev.ops_since(start);
    need!(
        ops.contains(&Op::WriteRecord(dev.k.hot_id)) && ops.contains(&Op::WriteKey),
        "the removal is a hot commit: {ops:?}"
    );
    let after = stored_hot_at(&dev.flash, 0);
    need!(
        after.as_ref().map(|(g, _)| *g) > before,
        "the removal's commit returned: the loadable hot generation advanced"
    );
    need!(
        after
            .as_ref()
            .is_some_and(|(_, hot)| hot.first() == Some(&cairn_core::codec::HOT_VERSION)),
        "the removal leaves plain version-3 bytes"
    );
    need!(dev.held(0).is_none(), "removed");
    let second = dev.tick(2);
    need!(!second.mutated, "nothing left to remove");
    let boot = dev.reboot();
    need!(
        boot.received.is_empty(),
        "nothing released after the removal"
    );
}

/// `i-kept-wrong-or-stale-id`: `NotHeld` before any release, for a wrong
/// id, another session's id, a short id, and an id already removed; nothing
/// changes and an unmarked session stays stalled.
pub fn inb_kept_wrong_or_stale_id() {
    let mut fresh = Dev::open_i(inbox::on(PROFILE), 2);
    let id = x_id(&fresh);
    need!(fresh.kept(&id) == Some(false), "NotHeld before any release");

    let mut dev = Dev::open_i(inbox::on(PROFILE), 2);
    let x = dev.user(1, b"x");
    let id = x_id(&dev);
    dev.receive(&x, 0, b"x", &id, "X");
    let mut wrong = id.clone();
    let last = wrong.len() - 1;
    wrong[last] ^= 1;
    let other = dev.id_at(1, 0, 1);
    for (what, bad) in [
        ("a wrong counter", wrong),
        ("another session's id", other),
        ("a short id", id[..id.len() - 1].to_vec()),
    ] {
        need!(dev.kept(&bad) == Some(false), "{what}: NotHeld");
    }
    // Still stalled: s0 refuses; the shared tag is taken by s1.
    let y = dev.user(2, b"y");
    let got = dev.offer(&y);
    need!(
        got.received.first().is_some_and(|r| r.peer == dev.peer(1)),
        "s0 still unmarked: the frame goes to s1"
    );
    dev.mark(&id, "X");
    dev.tick(1);
    need!(
        dev.kept(&id) == Some(false),
        "an id already removed: NotHeld"
    );
}

/// `i-cut-between-kept-and-removal`: a cut after `kept` and before any
/// removing commit: the boot releases the same id, unmarked; the session
/// refuses frames until `kept` again.
pub fn inb_cut_between_kept_and_removal() {
    let mut dev = marked(b"x");
    let id = x_id(&dev);
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, b"x", &id, "after the cut");
    let y = dev.user(2, b"y");
    let got = dev.offer(&y);
    need!(
        got.disposition == KEPT,
        "unmarked again after the boot: H-05"
    );
    dev.mark(&id, "X again");
    let id_y = dev.id_at(0, 0, 2);
    dev.receive(&y, 0, b"y", &id_y, "Y after the second mark");
}

/// The removing call: the tick's own commit, or a send.
#[derive(Clone, Copy, Debug)]
enum Remover {
    Tick,
    Send,
}

fn remove(dev: &mut Dev, by: Remover) {
    match by {
        Remover::Tick => {
            dev.tick(1);
        }
        Remover::Send => {
            let _ = dev.send(0, b"removing send");
        }
    }
}

/// `i-cut-every-removal-step`: cuts at every mutation of the removing
/// commit (the tick's and a send's), plain and torn. Before the record
/// program of the new generation has landed (e0, e1) the boot releases X
/// again under its id; from the old slot's destroy (e2) it does not. Each
/// cut is judged against the medium: X released iff the record the boot
/// loads still holds it.
pub fn inb_cut_every_removal_step() {
    for by in [Remover::Tick, Remover::Send] {
        let mut dry = marked(b"x");
        let start = dry.mutations();
        remove(&mut dry, by);
        let steps = dry.mutations() - start;
        let ops = dry.ops_since(start);
        need!(steps > 0, "{by:?}: the removal commits");
        let destroy = ops.iter().position(|op| *op == Op::DestroyKey);
        for k in 0..steps {
            for torn in [false, true] {
                let at = format!(
                    "{by:?} removal cut at {k} of {steps} ({:?}, torn {torn})",
                    ops.get(k as usize)
                );
                let mut dev = marked(b"x");
                let m = dev.mutations();
                dev.flash.fail_at(m + k, torn);
                remove(&mut dev, by);
                dev.power_off();
                let still = stored_hot(&dev.flash, 0)
                    .and_then(|h| dev.d.unwrap(&h))
                    .is_some();
                let boot = dev.boot();
                let id = x_id(&dev);
                if destroy.is_some_and(|d| (k as usize) < d) && !still {
                    need!(false, "{at}: a cut before e2 left X removed");
                }
                if still {
                    dev.expect_release(&boot.received, 0, b"x", &id, &at);
                    let y = dev.user(2, b"y");
                    let got = dev.offer(&y);
                    need!(got.disposition == KEPT, "{at}: released again, unmarked");
                } else {
                    need!(boot.received.is_empty(), "{at}: removed, nothing released");
                }
            }
        }
    }
}

/// `i-send-removal-poisons` (H-03): the removing commit made by a send that
/// stops the store. `Io` at its first key write: after the reboot X is
/// released again, same id. `Io` at its old slot's destroy, after the new
/// generation landed: the removal is durable and nothing is released (the
/// note's wording "released again" holds only before the record program;
/// see progress.md, finding F8).
pub fn inb_send_removal_poisons() {
    let mut dry = marked(b"x");
    let start = dry.mutations();
    let _ = dry.send(0, b"removing send");
    let ops = dry.ops_since(start);
    let destroy = ops
        .iter()
        .position(|op| *op == Op::DestroyKey)
        .map(|d| d as u64);
    for (what, offset, released) in [
        ("Io at the send's first key write", Some(0u64), true),
        ("Io at the send's destroy", destroy, false),
    ] {
        let Some(offset) = offset else {
            need!(
                false,
                "{what}: the removing send destroys an old slot: {ops:?}"
            );
            continue;
        };
        let mut dev = marked(b"x");
        let m = dev.mutations();
        dev.flash.io_at(m + offset, false);
        let sent = dev.send(0, b"removing send");
        premise!(dev.flash.io_hits() == 1, "{what}: the fault was hit");
        let poisoned = dev.send(0, b"after the fault");
        premise!(
            sent.is_err() || poisoned.is_err(),
            "{what}: the store stopped: {:?}",
            poisoned.as_ref().map(|g| g.out.clone())
        );
        let boot = dev.reboot();
        let id = x_id(&dev);
        if released {
            dev.expect_release(&boot.received, 0, b"x", &id, what);
        } else {
            need!(
                boot.received.is_empty(),
                "{what}: the removal landed; nothing released"
            );
        }
    }
}

// ------------------------------------------------------------ boot

/// `i-never-kept-two-boots`: a platform that never signals: across two
/// boots X is released at each, same id; every frame of the session is
/// refused; nothing lost, nothing under two ids.
pub fn inb_never_kept_two_boots() {
    let mut dev = Dev::holding(inbox::on(PROFILE), b"never kept");
    let id = x_id(&dev);
    let rel = crate::inbox::Rel {
        peer: dev.peer(0),
        id: id.clone(),
        body: b"never kept".to_vec(),
    };
    dev.platform.store(&rel, "the receipt");
    for n in 1..=2 {
        let boot = dev.reboot();
        dev.expect_release(&boot.received, 0, b"never kept", &id, &format!("boot {n}"));
        for r in &boot.received {
            dev.platform.store(r, &format!("boot {n}"));
        }
        let y = dev.user(1 + n, b"refused");
        let got = dev.offer(&y);
        need!(
            got.disposition == KEPT,
            "boot {n}: the session's frames are refused"
        );
    }
    need!(dev.platform.stored.len() == 1, "one id for the one body");
}

/// `i-boot-then-carrier-without-tick`: a boot releases X; (a) unmarked, the
/// next frame is refused (H-05); (b) marked, the next receipt (no tick)
/// removes X and holds Y.
pub fn inb_boot_then_carrier_without_tick() {
    let mut dev = Dev::holding(inbox::on(PROFILE), b"x");
    let id = x_id(&dev);
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, b"x", &id, "(a) boot");
    let y = dev.user(2, b"y");
    let got = dev.offer(&y);
    need!(got.disposition == KEPT, "(a) unmarked: H-05");
    need!(
        shows_count(&got.out, inbox::unkept()) == 1,
        "(a) Unkept shown"
    );

    let mut dev = Dev::holding(inbox::on(PROFILE), b"x");
    dev.reboot();
    dev.mark(&id, "(b) X after the boot");
    let id_y = dev.id_at(0, 0, 2);
    dev.receive(&y, 0, b"y", &id_y, "(b) Y with no tick");
    need!(
        dev.held(0).is_some_and(|w| w.content == b"y"),
        "(b) Y held, X removed"
    );
    let boot = dev.reboot();
    dev.expect_release(
        &boot.received,
        0,
        b"y",
        &id_y,
        "(b) only Y at the next boot",
    );
}

/// `i-boot-second-power-loss`: a power loss at every mutation of the boot
/// that releases X (plain and torn); the next boot releases the same id
/// once, and the platform sees no second content under it.
pub fn inb_boot_second_power_loss() {
    let mut dry = Dev::holding(inbox::on(PROFILE), b"x");
    dry.power_off();
    let start = dry.mutations();
    dry.boot();
    let steps = dry.mutations() - start;
    let id = x_id(&dry);
    if steps == 0 {
        println!("i-boot-second-power-loss: the boot makes no mutation; two plain boots checked");
    }
    for k in 0..steps.max(1) {
        for torn in [false, true] {
            let at = format!("boot cut at {k} of {steps} (torn {torn})");
            let mut dev = Dev::holding(inbox::on(PROFILE), b"x");
            dev.power_off();
            let m = dev.mutations();
            if steps > 0 {
                dev.flash.fail_at(m + k, torn);
            }
            if let Ok(first) = dev.try_boot() {
                for r in &first.received {
                    dev.platform.store(r, &at);
                }
            }
            let second = dev.reboot();
            dev.expect_release(&second.received, 0, b"x", &id, &at);
            for r in &second.received {
                dev.platform.store(r, &at);
            }
        }
    }
}

// ------------------------------------------------------------ every state

/// `i-tick-removal-every-state` (INB-22): the tick removes a marked body of
/// a session (a) Pending, (b) holding a boot RESYNC (three sessions, one
/// RESYNC released per tick), (c) capped within its gap. (d) A session
/// halted by a protocol row holding a marked body is not reachable through
/// the API (progress.md finding F1); the reachable part is pinned: an
/// unmarked body refuses the halting frame (H-05), and after the mark the
/// halting receipt itself removes the body.
pub fn inb_tick_removal_every_state() {
    // (a) Pending: the body's receipt returned, the promotion's table commit
    // refused, so the session stays Pending.
    let mut dev = Dev::pending_open_r(inbox::on(PROFILE));
    let global = dev.k.global_id;
    dev.flash.refuse_key_writes(global, 0);
    let x = dev.user(1, b"pending x");
    let id = dev.id_at(0, 0, 1);
    dev.receive(&x, 0, b"pending x", &id, "(a) a Pending R's receipt");
    // The table still says Pending: the boot loads the session Pending,
    // holding the body.
    let boot = dev.reboot();
    premise!(
        dev.status_of(0) == Some(SessionStatus::Pending),
        "(a) Pending after the boot: {:?}",
        dev.sessions_rows()
    );
    dev.expect_release(&boot.received, 0, b"pending x", &id, "(a) boot");
    dev.mark(&id, "(a)");
    dev.flash.refuse_key_writes(global, 0);
    dev.tick(1);
    premise!(
        dev.status_of(0) == Some(SessionStatus::Pending),
        "(a) Pending at the tick: {:?}",
        dev.sessions_rows()
    );
    need!(
        dev.held(0).is_none(),
        "(a) the tick removed the Pending session's body"
    );

    // (b) holding a boot RESYNC.
    let mut dev = Dev::open_i(inbox::on(PROFILE), 3);
    let x = dev.user(1, b"resync x");
    let id = dev.id_at(0, 0, 1);
    dev.receive(&x, 0, b"resync x", &id, "(b) s0's receipt");
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, b"resync x", &id, "(b) boot");
    dev.mark(&id, "(b)");
    let tick = dev.tick(1);
    need!(
        dev.held(0).is_none(),
        "(b) removed before the held RESYNCs are released"
    );
    premise!(
        !crate::support::carriers(&tick.out).is_empty()
            || !crate::support::carriers(&boot.out).is_empty(),
        "(b) a RESYNC is emitted at boot or at the tick"
    );

    // (c) capped within its gap (the store edited as c9's `cap_i`).
    let mut dev = Dev::holding(inbox::on(PROFILE), b"capped x");
    let id = x_id(&dev);
    let d = dev.d.clone();
    dev.edit(|store| {
        let (hot, cold) = store.load_session(0).expect("premise: load");
        let wrapped = d.unwrap(&hot);
        let inner = wrapped.as_ref().map_or(hot.clone(), |w| w.inner.clone());
        let mut state = cairn_core::codec::decode_state(&inner, &cold).expect("premise: decode");
        let c = crate::m3s::cap();
        state.hot.send = crate::m3s::send_chain("i2r", c, None, c);
        state.hot.send_resync = cairn_core::resync::SendResync {
            announced: 0,
            last: None,
            sealed_since: false,
            acked: 0,
        };
        let records = cairn_core::codec::encode_state(&state).expect("premise: encode");
        let (new_hot, new_cold) = records;
        let new_hot = match wrapped {
            Some(w) => d.wrap(w.epoch, w.counter, w.content.len(), &w.content, &new_hot),
            None => new_hot.to_vec(),
        };
        store
            .commit_session::<crate::m3s::Seq>(0, &new_hot, Some(&new_cold), None)
            .expect("premise: commit the capped state");
    });
    let boot = dev.boot();
    premise!(
        dev.sessions_rows().first().is_some_and(|row| row.capped()),
        "(c) I capped from load"
    );
    dev.expect_release(&boot.received, 0, b"capped x", &id, "(c) boot");
    dev.mark(&id, "(c)");
    dev.tick(1);
    need!(
        dev.held(0).is_none(),
        "(c) the tick removed a capped session's body"
    );

    // (d) the halting frame.
    let mut dev = Dev::holding(inbox::on(PROFILE), b"halt x");
    let halting = dev.data_rk(2, some_x(0x01), 0, &[]);
    let got = dev.offer(&halting);
    need!(
        got.disposition == KEPT,
        "(d) unmarked: the halting frame is refused (H-05)"
    );
    let id = x_id(&dev);
    dev.mark(&id, "(d)");
    let got = dev.offer(&halting);
    need!(
        got.disposition == ACCEPTED,
        "(d) the halting frame after the mark"
    );
    need!(
        dev.held(0).is_none(),
        "(d) the halting receipt removed the marked body"
    );
}

/// `i-ram-halt-keeps-body` (INB-22, D-14): X marked; Y's receipt commit
/// answered `Io` at its first key write (the store stops, the session is
/// halted in RAM); the tick commits nothing; after the reboot X is released
/// again and Y is acceptable once X is marked.
pub fn inb_ram_halt_keeps_body() {
    let mut dev = marked(b"x");
    let y = dev.user(2, b"y");
    let m = dev.mutations();
    dev.flash.io_at(m, false);
    let got = dev.offer(&y);
    premise!(dev.flash.io_hits() == 1, "the fault was hit");
    premise!(
        got.disposition == Some(Disposition::NotCommitted),
        "Y not committed"
    );
    need!(got.received.is_empty(), "nothing released");
    let tick = dev.tick(1);
    need!(!tick.mutated, "a session halted in RAM makes no commit");
    let id = x_id(&dev);
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, b"x", &id, "after the reboot");
    dev.mark(&id, "X after the reboot");
    let id_y = dev.id_at(0, 0, 2);
    dev.receive(&y, 0, b"y", &id_y, "Y after the reboot");
}

// ------------------------------------------------------------ H-02

/// `i-erase-refused-retried` (H-02): a removing commit refused by
/// `NoErasedLocation` keeps the body, is retried at every tick and shown
/// once; once the refusal lifts the next tick removes it.
pub fn inb_erase_refused_retried() {
    let mut dev = marked(b"x");
    dev.flash.refuse_key_writes(dev.k.hot_id, 0);
    let first = dev.tick(1);
    need!(
        dev.flash.refused() >= 1,
        "the removal was tried and refused"
    );
    need!(dev.held(0).is_some(), "H-02: kept");
    need!(
        first.count(cairn_core::node::Status::StoreError) == 1,
        "H-02: shown once: {:?}",
        first.out
    );
    let refused = dev.flash.refused();
    let second = dev.tick(2);
    need!(
        dev.flash.refused() > refused,
        "H-02: retried at the next tick"
    );
    need!(
        second.count(cairn_core::node::Status::StoreError) == 0,
        "H-02: shown once, not at each retry"
    );
    dev.flash.lift();
    dev.tick(3);
    need!(dev.held(0).is_none(), "removed once the refusal lifted");
}

// ------------------------------------------------------------ platform

/// `i-platform-store-cut` (INB-20): the platform cut (a) between `Received`
/// and its store, (b) between its store and `kept`. No body is lost: the
/// boot releases it again and the platform ends holding it once.
pub fn inb_platform_store_cut() {
    for store_first in [false, true] {
        let what = if store_first {
            "(b) stored, cut before kept"
        } else {
            "(a) cut before the store"
        };
        let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
        let x = dev.user(1, b"platform x");
        let id = x_id(&dev);
        let got = dev.receive(&x, 0, b"platform x", &id, what);
        if store_first {
            for r in &got.received {
                dev.platform.store(r, what);
            }
        }
        let boot = dev.reboot();
        dev.expect_release(&boot.received, 0, b"platform x", &id, what);
        let rels = boot.received.clone();
        dev.keep_all(&rels, what);
        dev.tick(1);
        need!(
            dev.held(0).is_none(),
            "{what}: removed after the store and the signal"
        );
        need!(
            dev.platform
                .stored
                .get(&id)
                .is_some_and(|b| b == b"platform x"),
            "{what}: the platform holds the body: no AcceptedLost"
        );
    }
}

/// `i-mailbox-keep-between-offers` (core part; the cycle and the deletion
/// are I-U3's): two frames of one session offered back to back. A client
/// that stores and signals between offers has both accepted; one that does
/// not gets `Kept` for the second (its entry kept, so the cell is not
/// deleted) and has it accepted after signalling; a cut between the two
/// offers loses nothing.
pub fn inb_mailbox_keep_between_offers() {
    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let (a, b) = (dev.user(1, b"cell a"), dev.user(2, b"cell b"));
    let (ia, ib) = (dev.id_at(0, 0, 1), dev.id_at(0, 0, 2));
    let got = dev.receive(&a, 0, b"cell a", &ia, "keeping client: a");
    dev.keep_all(&got.received, "keeping client: a");
    dev.receive(&b, 0, b"cell b", &ib, "keeping client: b");

    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let got = dev.receive(&a, 0, b"cell a", &ia, "slow client: a");
    let second = dev.offer(&b);
    need!(
        second.disposition == KEPT,
        "slow client: b is Kept, its cell stays"
    );
    dev.keep_all(&got.received, "slow client: a, later");
    dev.receive(&b, 0, b"cell b", &ib, "slow client: b in a later cycle");

    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    dev.receive(&a, 0, b"cell a", &ia, "cut: a");
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, b"cell a", &ia, "cut: a again at boot");
    let rels = boot.received.clone();
    dev.keep_all(&rels, "cut: a");
    dev.receive(&b, 0, b"cell b", &ib, "cut: b");
}

/// `i-residue-cell-reported` (core part; the relay's `expired_total` is
/// I-U3's): a cell refused by H-05 is `Kept`, never `NoTag` or
/// `NotCommitted`, so a mailbox client keeps it at the relay, where only
/// retention can erase it.
pub fn inb_residue_cell_core() {
    let mut dev = Dev::holding(inbox::on(PROFILE), b"x");
    let y = dev.user(2, b"residue");
    let got = dev.offer(&y);
    need!(
        got.disposition == KEPT,
        "an H-05 cell is Kept: {:?}",
        got.disposition
    );
}

/// `i-removed-body-is-gone` (core part; the heap scan is I-U2's): while
/// held, the body opens from the medium under a key slot still on it (P11:
/// erasure, not secrecy); its plaintext never appears in the raw dump;
/// after the removal no record that opens holds it, and not after the next
/// boot either.
pub fn inb_removed_body_is_gone() {
    let secret = b"a body that must be gone after removal";
    let mut dev = Dev::holding(inbox::on(PROFILE), secret);
    need!(
        any_record_holds(&dev.flash, secret),
        "held: the body opens from the medium"
    );
    premise!(
        !contains(&dev.dump(), secret),
        "the raw dump never shows the plaintext"
    );
    let id = x_id(&dev);
    dev.mark(&id, "X");
    dev.tick(1);
    need!(
        !any_record_holds(&dev.flash, secret),
        "after the removal no record holds it"
    );
    dev.reboot();
    need!(
        !any_record_holds(&dev.flash, secret),
        "after the next boot neither"
    );
}

/// `i-accept-no-loss` (core part; `cairn-accept` is I-U3's): seeds 1 to
/// 200 of offers, platform keeps (sometimes skipped, sometimes cut before
/// the store), ticks and reboots. At the end, after draining, every content
/// whose frame was accepted is stored by the platform under one id; no id
/// carries two contents; no `Received` in a call that was not `Accepted`.
pub fn inb_accept_no_loss() {
    for seed in 1..=200u64 {
        let mut rng = XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
        let mut next = 1u8;
        let mut accepted: Vec<Vec<u8>> = Vec::new();
        let mut pending: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
        let mut last: Vec<crate::inbox::Rel> = Vec::new();
        for step in 0..12 {
            let at = format!("seed {seed} step {step}");
            match rng.below(5) {
                0 | 1 => {
                    if next < 30 {
                        let content = format!("seed {seed} body {next}").into_bytes();
                        pending.push((dev.user(next, &content), content));
                        next += 1;
                    }
                    if let Some((frame, content)) = pending.first().cloned() {
                        let got = dev.offer(&frame);
                        quiet_unless_accepted(&got, &at);
                        if got.disposition == ACCEPTED {
                            accepted.push(content);
                            pending.remove(0);
                        }
                        last = got.received.clone();
                    }
                }
                2 => {
                    // Store then signal, unless the platform is slow this step.
                    if rng.below(3) > 0 {
                        let rels = std::mem::take(&mut last);
                        dev.keep_all(&rels, &at);
                    }
                }
                3 => {
                    dev.tick(1 + step);
                }
                _ => {
                    let boot = dev.reboot();
                    last = boot.received.clone();
                }
            }
        }
        // Drain: reboot, store and signal, tick.
        let boot = dev.reboot();
        let rels = boot.received.clone();
        dev.keep_all(&rels, &format!("seed {seed} drain"));
        let rels = std::mem::take(&mut last);
        for r in &rels {
            dev.platform.store(r, &format!("seed {seed} drain, last"));
        }
        dev.tick(100);
        for content in &accepted {
            need!(
                dev.platform.stored.values().any(|b| b == content),
                "seed {seed}: an accepted body never reached the platform (AcceptedLost)"
            );
        }
        let _ = NodeConfig::new(PROFILE);
    }
}
