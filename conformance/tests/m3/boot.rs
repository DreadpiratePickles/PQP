//! M3 units of the boot (plan 2026-11-21, 4.2 "Session behaviour"): §7.5
//! "Counter lease" (line 589), §7.6 rule (a) and "Send cap" (lines 602,
//! 603), §8 line 679 (the boot commit advances the generation), rulings G1,
//! G2, G7, G8, G10, R7-02 (W3), R7-05, R7-37 as reviewed, plan 1.7 step 8
//! (N10).
//!
//! X is R (direction r2i) unless the unit is about I. After a boot the
//! store's generation has advanced, so records are compared decoded and
//! re-encoded through the codec (`cap::core_state`), never as raw bytes.

use std::mem;

use cairn_core::{CoreError, FrameType, Notice, Released, Session, MESHTASTIC};
use cairn_store::{Medium, RecordSlot, Store, StoreError};

use crate::cap::{capped_r, core_state, count, messages, resyncs, stored_f};
use crate::support::*;

/// Power loss and `Store::boot` only, without `Session::load`: the records
/// as the store holds them at boot.
fn power_loss_and_boot(x: &mut Side) {
    let placeholder = new_store(&mut rng(0xbeef));
    let store = mem::replace(&mut x.store, placeholder);
    x.store = Store::boot(store.into_medium().reboot(), &mut x.rng)
        .unwrap()
        .0;
}

/// `Session::load` of session 0 after `power_loss_and_boot`.
fn load(x: &mut Side) -> Result<Released, CoreError> {
    let mut audit = x.audit.clone();
    let (s, released) =
        Session::load::<_, Seq>(&mut x.store, 0, MESHTASTIC, false, &mut audit, None)?;
    x.s = s;
    Ok(released)
}

/// Unit `m3-boot-resync-sealed-at-load` (R7-01 re-review, G8, line 602 rule
/// (a), line 589): R sealed one DATA frame (at (0, 0), lease 1) and reboots
/// with no message waiting: `load` itself releases exactly one RESYNC, at
/// block `send_lease` = 1, unflagged (1 < A + cap), reporting (0, 0); its
/// commit stores `send_lease` = 2, a = 1, F = the released bytes and m = 0
/// (G3); I opens it; R's next send releases only the message at (1, 0).
pub fn m3_boot_resync_sealed_at_load() {
    let mut p = pair();
    let first = must(p.r.send(b"before the boot"), "R's first send");
    assert_eq!(
        messages("r2i", &first),
        vec![(FrameType::Data, 0, 0)],
        "R's first frame is a message at (0, 0) (rule (b) is not evaluated at block 0)"
    );
    let released = must(p.r.reboot(), "load");
    assert_eq!(
        released.frames.len(),
        1,
        "load releases the boot RESYNC alone: {released:?}"
    );
    let (j, f) = as_resync("r2i", &released.frames[0], "the boot RESYNC");
    assert_eq!(j, 1, "line 589, G8: at block send_lease");
    assert_eq!(
        f,
        fields(1, 0, false),
        "epoch 0, block 1, report (0, 0), not flagged"
    );
    let state = p.r.stored();
    assert_eq!(state.hot.send.send_lease(), 2, "G3: send_lease = j + 1");
    assert_eq!(state.hot.send_resync.announced, 1, "G3: a = j");
    assert_eq!(
        stored_f(&p.r),
        Some(released.frames[0].clone()),
        "G3: F = the frame"
    );
    assert!(!state.hot.send_resync.sealed_since, "G3: m = 0");
    let opened = must(p.i.recv(&released.frames[0]), "I opens the boot RESYNC");
    assert!(opened.deliver.is_none(), "a RESYNC delivers no body");
    let next = must(p.r.send(b"after the boot"), "R's next send");
    assert_eq!(next.frames.len(), 1, "no second RESYNC: {next:?}");
    assert_eq!(
        messages("r2i", &next),
        vec![(FrameType::Data, 1, 0)],
        "G3 / §7.1: the next message frame is entry (j, 0)"
    );
}

/// Unit `m3-boot-resync-only-for-a-chain-sealed-in-before-boot` (G8, R7-05
/// "Rule (a) applies to a sending chain in which a frame was sealed before
/// the boot, and to no other"; G1 "boot RESYNC due ... if the chain's stored
/// state shows a sealed frame"). Neither party has sealed anything: `load`
/// releases nothing for either. R's first send is then a message at (0, 0)
/// alone; I's first send is still the hello, `[RESYNC(1), DATA(1, 0)]`
/// (rule (d)).
pub fn m3_boot_resync_only_for_a_chain_sealed_in_before_boot() {
    let mut p = pair();
    for x in [&mut p.i, &mut p.r] {
        let released = must(x.reboot(), "load of a chain that sealed nothing");
        assert!(
            released.frames.is_empty(),
            "{:?}: nothing sealed at load: {released:?}",
            x.role
        );
    }
    let r_first = must(p.r.send(b"r"), "R's first send");
    assert_eq!(
        r_first.frames.len(),
        1,
        "R: no boot RESYNC was due: {r_first:?}"
    );
    assert_eq!(messages("r2i", &r_first), vec![(FrameType::Data, 0, 0)]);
    let i_first = must(p.i.send(b"i"), "I's first send");
    let seen = seen_all("i2r", &i_first);
    assert_eq!(i_first.frames.len(), 2, "I: the hello: {seen:?}");
    assert!(
        matches!(seen[0], Seen::Resync { j: 1, .. }),
        "rule (d): RESYNC(1) first: {seen:?}"
    );
    assert_eq!(
        seen[1],
        Seen::Message {
            ty: FrameType::Data,
            j: 1,
            i: 0
        }
    );
}

/// Unit `m3-capped-boot-seals-nothing` (W3, R7-02, G7 item 3, G8, line 679).
/// An idle sender that is not capped seals a boot RESYNC at block
/// `send_lease` at each boot, the lease rising by one (from cap - 2: RESYNCs
/// at cap - 2 and cap - 1, unflagged), until the boot whose lease is
/// A + cap seals the flagged RESYNC at A + cap (G7 item 1, which discharges
/// rule (a)). Then 1,000 further boots: each `load` releases nothing fresh
/// (at most F, byte-identical), carries `CappedAtLoad`, leaves the decoded
/// hot and cold records equal (raw bytes differ by the generation), with
/// `send_lease` = cap + 1 and a = cap: the headroom is unused.
pub fn m3_capped_boot_seals_nothing() {
    let mut p = pair();
    let released = must(boot_at(&mut p.r, cap() - 2, 0), "boot at cap - 2");
    let mut blocks = vec![resyncs("r2i", &released)];
    for _ in 0..2 {
        let released = must(p.r.reboot(), "reboot");
        blocks.push(resyncs("r2i", &released));
    }
    let want = [(cap() - 2, false), (cap() - 1, false), (cap(), true)];
    for (n, (got, (j, flag))) in blocks.iter().zip(want).enumerate() {
        assert_eq!(got.len(), 1, "boot {n}: one RESYNC");
        assert_eq!(
            (got[0].0, got[0].1.capped),
            (j, flag),
            "boot {n}: G8 at the lease, G4 flag"
        );
    }
    let f = blocks[2][0].2.clone();
    assert!(p.r.s.view().capped);
    let state = core_state(&p.r);
    for n in 0..1000 {
        let released = must(p.r.reboot(), "capped reboot");
        for frame in &released.frames {
            assert_eq!(
                *frame, f,
                "boot {n}: nothing fresh, at most F byte-identical"
            );
        }
        assert_eq!(
            count(&released, Notice::CappedAtLoad),
            1,
            "boot {n}: CappedAtLoad"
        );
        assert_eq!(core_state(&p.r), state, "boot {n}: stored state unchanged");
        assert!(p.r.s.view().capped, "boot {n}: capped");
    }
    let stored = p.r.stored();
    assert_eq!(
        stored.hot.send.send_lease(),
        cap() + 1,
        "W3: lease A + cap + 1"
    );
    assert_eq!(stored.hot.send_resync.announced, cap(), "W3: a = A + cap");
}

/// Unit `m3-capped-load-leaves-retransmission-to-poll` (line 603 "retransmits
/// its most recent RESYNC byte-identically at the carrier's pacing"; G7 item
/// 3; plan 4.2 Interfaces: `poll` returns F, "the carrier's pacing of capped
/// retransmissions is the caller's"; decisions.md 2026-11-23, M3 Stage D item
/// 7: "`load` releases nothing on a `Retransmit` decision"). A sender with a
/// capped announcement that boots puts nothing on the air at `load` (a boot
/// loop adds no airtime) and commits nothing; its first `poll` returns F.
/// Stage E mutation P02 (finding M3R-3, 2026-11-24).
pub fn m3_capped_load_leaves_retransmission_to_poll() {
    let (mut p, f) = capped_r(0);
    let state = core_state(&p.r);
    for n in 0..3 {
        let released = must(p.r.reboot(), "capped reboot");
        assert!(
            released.frames.is_empty(),
            "boot {n}: F is the caller's to pace, through poll: {released:?}"
        );
        assert_eq!(count(&released, Notice::CappedAtLoad), 1, "boot {n}");
        assert_eq!(core_state(&p.r), state, "boot {n}: stored state unchanged");
    }
    let polled = must(p.r.poll(), "poll after the capped boot");
    assert_eq!(polled.frames, vec![f], "F, byte-identical");
}

/// Unit `m3-deferred-boot-resync-sealed-on-release` (G8, R7-02 "Against the
/// reviewer's replacement" item 1, f02). Y's b in X's chain is cap - 1. X
/// fills block cap - 1, is capped and seals the flagged RESYNC(cap) (rule
/// (e)); Y opens it (cap is b + 1: no position change) and replies reporting
/// cap - 1. X reboots (lease cap + 1, capped: the boot RESYNC stays due and
/// nothing fresh is sealed). X opens Y's reply: A = cap - 1, X is released,
/// and the boot RESYNC is sealed before any message frame, at cap + 1,
/// unflagged; Y opens it and moves to b = cap + 1, and X's next message,
/// entry (cap + 1, 0), is recognised and delivered.
pub fn m3_deferred_boot_resync_sealed_on_release() {
    let mut p = pair();
    must(recv_at(&mut p.i, cap() - 1), "Y at b = cap - 1");
    must(boot_at(&mut p.r, cap() - 1, 0), "X boots at cap - 1");
    for i in 0..entries_per_block() {
        must(p.r.send(&[0x46, i as u8]), "X fills block cap - 1");
    }
    assert!(p.r.s.view().capped, "G2: capped at (cap, 0)");
    let polled = must(p.r.poll(), "rule (e)");
    let announce = resyncs("r2i", &polled);
    assert_eq!(announce.len(), 1, "rule (e): one fresh RESYNC: {polled:?}");
    assert_eq!(announce[0].0, cap());
    assert!(announce[0].1.capped);
    let reply = must(p.i.recv(&announce[0].2), "Y opens RESYNC(cap)");
    assert_eq!(
        p.i.stored().hot.recv.current_block(),
        cap() - 1,
        "line 605: j' = b + 1 changes no position"
    );
    let reply = resyncs("i2r", &reply);
    assert_eq!(reply.len(), 1, "Y's rule (f) reply");
    assert_eq!(reply[0].1.ack_block, cap() - 1, "Y reports b = cap - 1");

    let at_boot = must(p.r.reboot(), "X reboots while capped");
    for frame in &at_boot.frames {
        assert_eq!(*frame, announce[0].2, "capped boot: nothing fresh (G7, G8)");
    }
    assert!(p.r.s.view().capped);

    let mut out = Vec::new();
    let got = must(p.r.recv(&reply[0].2), "X opens Y's reply");
    assert_eq!(
        p.r.stored().hot.send_resync.acked,
        cap() - 1,
        "line 605: A = cap - 1"
    );
    out.extend(got.frames.iter().cloned());
    let sent = must(p.r.send(b"first after the release"), "X sends");
    out.extend(sent.frames.iter().cloned());
    let seen: Vec<Seen> = out.iter().map(|f| seen("r2i", f)).collect();
    let first_message = seen
        .iter()
        .position(|s| matches!(s, Seen::Message { .. }))
        .expect("X's message");
    let boot_resync = seen[..first_message]
        .iter()
        .position(|s| matches!(s, Seen::Resync { j, .. } if *j == cap() + 1))
        .unwrap_or_else(|| {
            panic!("G8: the deferred boot RESYNC(cap + 1) before the message: {seen:?}")
        });
    match &seen[boot_resync] {
        Seen::Resync { f, .. } => assert!(!f.capped, "G4: cap + 1 < (cap - 1) + cap"),
        _ => unreachable!(),
    }
    assert_eq!(
        seen[first_message],
        Seen::Message {
            ty: FrameType::Data,
            j: cap() + 1,
            i: 0
        },
        "X's message is entry (cap + 1, 0)"
    );
    for (n, frame) in out.iter().enumerate() {
        must(p.i.recv(frame), &format!("Y receives frame {n}"));
    }
    assert_eq!(
        p.i.stored().hot.recv.current_block(),
        cap() + 1,
        "Y moved to cap + 1"
    );
}

/// Unit `m3-resync-state-stored-and-restored` (G1, R7-06, f04, f05). After
/// an exchange that sets every stored field of G1 on both parties (X: a, F,
/// A = cap, m = 1, r = k = 1; Y: a, F, m = 0, r = k = cap), each party's
/// sending resync part, receiving resync part, both `RSK`s and the lease are
/// unchanged by a power loss and boot (read before `load`). RAM restarts as
/// G1 says: each party sealed before the boot, so each `load` seals its boot
/// RESYNC at its lease (boot due), leaving A, r, k and the `RSK`s as they
/// were; the reply limiter restarts at its first interval (a reopened kept
/// RESYNC is answered, a second one 1 s later is not, before the reboot; one
/// more 1 s later is answered after it). "Heard" and the rule (g) block restart
/// unobservably here: after a boot the chain stands at a block the boot
/// RESYNC announced, so rule (b) and rule (g) are met there (G6 item 1).
pub fn m3_resync_state_stored_and_restored() {
    let (mut p, f) = capped_r(0);
    let reply = resyncs("i2r", &must(p.i.recv_at(&f, 1_000), "Y opens F"));
    assert_eq!(reply.len(), 1, "Y's reply");
    must(p.r.recv(&reply[0].2), "X opens the reply");
    must(p.r.send(b"m = 1"), "X sends a message");
    let x = p.r.stored();
    assert_eq!(x.hot.send_resync.acked, cap(), "X: A = cap");
    assert!(x.hot.send_resync.sealed_since, "X: m = 1");
    assert_eq!(
        (x.hot.recv_resync.opened, x.hot.recv_resync.kept),
        (1, 1),
        "X: r = k = 1"
    );
    let y = p.i.stored();
    assert_eq!(
        (y.hot.recv_resync.opened, y.hot.recv_resync.kept),
        (cap(), cap()),
        "Y: r = k = cap"
    );

    // The limiter before the reboot: a kept reopen 1 s after the first reply
    // is not answered (line 606: at most one reply per 60 s).
    let first = must(p.i.recv_at(&f, 2_000), "Y reopens the kept F");
    assert_eq!(
        first.frames.len(),
        1,
        "line 606: the first reply to the kept entry is granted"
    );
    let second = must(p.i.recv_at(&f, 3_000), "Y reopens it again 1 s later");
    assert!(
        second.frames.is_empty(),
        "line 606: at most one reply per 60 s"
    );

    for side in [&mut p.r, &mut p.i] {
        let before = side.stored();
        power_loss_and_boot(side);
        let after = side.stored();
        let who = format!("{:?}", side.role);
        assert_eq!(
            after.hot.send_resync, before.hot.send_resync,
            "{who}: a, F, m, A stored"
        );
        assert_eq!(
            after.hot.recv_resync, before.hot.recv_resync,
            "{who}: r, k stored"
        );
        assert_eq!(
            after.hot.send_rsk.expose(),
            before.hot.send_rsk.expose(),
            "{who}: send RSK"
        );
        assert_eq!(
            after.hot.recv_rsk.expose(),
            before.hot.recv_rsk.expose(),
            "{who}: recv RSK"
        );
        assert_eq!(
            after.hot.send.send_lease(),
            before.hot.send.send_lease(),
            "{who}: lease"
        );
        let released = must(load(side), "load");
        let sealed = resyncs(side.dir(), &released);
        assert_eq!(
            sealed.len(),
            1,
            "{who}: G8 boot RESYNC at load: {released:?}"
        );
        assert_eq!(
            sealed[0].0,
            before.hot.send.send_lease(),
            "{who}: at the lease"
        );
        let loaded = side.stored();
        assert_eq!(
            loaded.hot.send_resync.announced, sealed[0].0,
            "{who}: a = the boot block"
        );
        assert!(!loaded.hot.send_resync.sealed_since, "{who}: m = 0");
        assert_eq!(
            loaded.hot.send_resync.acked, before.hot.send_resync.acked,
            "{who}: A kept"
        );
        assert_eq!(
            loaded.hot.recv_resync, before.hot.recv_resync,
            "{who}: r, k kept"
        );
        assert_eq!(
            loaded.hot.send_rsk.expose(),
            before.hot.send_rsk.expose(),
            "{who}: RSK kept"
        );
    }
    // The limiter restarted at boot (line 606 Decision r4).
    let after = must(
        p.i.recv_at(&f, 4_000),
        "Y reopens the kept F after its boot",
    );
    assert_eq!(
        resyncs("i2r", &after).len(),
        1,
        "R7-24, r4: the first reply after a boot is granted"
    );
}

/// Unit `m3-rule-c-survives-reboot` (N10, plan 1.7 step 8, G10, rule (c) of
/// line 602). R has sealed nothing (so no boot RESYNC is due, G8, and L = 0,
/// G1). A RESYNC of I at block `stale` moves R's b to `stale`: rule (c) is
/// owed (b >= L + stale) and the emission commit would seal it. Power loss at
/// each mutation of that call: whenever the store after the boot holds the
/// receipt (b = stale) and no F reporting it, `load` or the first `poll`
/// seals a fresh RESYNC with `ack_block` = b, recomputed from stored state;
/// at least one failure point is of that kind (the emission commit's first
/// mutation).
pub fn m3_rule_c_survives_reboot() {
    let trigger = resync("i2r", fields(stale(), 0, false));
    let reference = {
        let mut p = pair();
        let start = p.r.mutations();
        let released = must(p.r.recv(&trigger), "reference receipt");
        let sealed = resyncs("r2i", &released);
        assert_eq!(
            sealed.len(),
            1,
            "rule (c) RESYNC in the reference run: {released:?}"
        );
        assert_eq!(sealed[0].1.ack_block, stale(), "reference: ack_block = b");
        p.r.mutations() - start
    };
    let mut lost_emission = 0;
    for k in 0..reference {
        let mut p = pair();
        let at = p.r.mutations() + k;
        p.r.store.medium_mut().fail_at(at, false);
        if let Ok(released) = p.r.recv(&trigger) {
            assert!(
                released.frames.is_empty(),
                "mutation {k}: no frame after a failed commit"
            );
        }
        power_loss_and_boot(&mut p.r);
        let state = p.r.stored();
        let b = state.hot.recv.current_block();
        let reported = state.hot.send_resync.last.map(|l| l.ack_block);
        if b != stale() || reported == Some(stale()) {
            continue;
        }
        lost_emission += 1;
        let mut out = resyncs("r2i", &must(load(&mut p.r), "load"));
        out.extend(resyncs("r2i", &must(p.r.poll(), "first poll")));
        assert!(
            out.iter()
                .any(|(_, f, _)| f.ack_block == stale() && f.ack_epoch == 0),
            "mutation {k}: N10, rule (c) is owed again from stored state: {out:?}"
        );
    }
    assert!(
        lost_emission > 0,
        "some failure point keeps the receipt and loses the emission"
    );
}

/// Unit `m3-capped-state-reported-at-boot` (R7-37 as reviewed (iv), plan 1.5
/// item 3, G2, line 589). Hot records written through the codec with chosen
/// `send_lease` and A: `load` returns `CappedAtLoad` iff `send_lease >=
/// A + cap`, and `view().capped` agrees (A in {0, 7}, lease A + cap - 2 to
/// A + cap). Covered too: capped before the reboot; not capped before it
/// with a = A + cap - 1 and `send_lease` = A + cap (G2: the next entry is
/// (a, 0)), capped after it; A raised by a RESYNC whose receipt commit
/// completed just before `into_medium` (no `CappedAtLoad`, and the G8 boot
/// RESYNC sealed at load); a halted record (`HaltedAtLoad`, no
/// `CappedAtLoad`); a lost record (no session).
pub fn m3_capped_state_reported_at_boot() {
    for acked in [0, 7] {
        for lease in [acked + cap() - 2, acked + cap() - 1, acked + cap()] {
            let mut p = pair();
            let released = must(boot_at(&mut p.r, lease, acked), "boot");
            let want = lease >= acked + cap();
            assert_eq!(
                count(&released, Notice::CappedAtLoad),
                usize::from(want),
                "A = {acked}, lease = {lease}: CappedAtLoad iff lease >= A + cap"
            );
            assert_eq!(
                p.r.s.view().capped,
                want,
                "A = {acked}, lease = {lease}: view().capped"
            );
        }
    }
    // Not capped before the reboot (a = cap - 1, lease = cap), capped after.
    let mut p = pair();
    must(boot_at(&mut p.r, cap() - 1, 0), "boot at cap - 1");
    let state = p.r.stored();
    assert_eq!(state.hot.send_resync.announced, cap() - 1);
    assert_eq!(state.hot.send.send_lease(), cap());
    assert!(
        !p.r.s.view().capped,
        "G2: next entry (cap - 1, 0), not capped (SessionView doc: needs F0 change)"
    );
    let released = must(p.r.reboot(), "reboot");
    assert_eq!(
        count(&released, Notice::CappedAtLoad),
        1,
        "capped after the reboot"
    );
    assert!(p.r.s.view().capped);
    // Capped before the reboot.
    let released = must(p.r.reboot(), "reboot while capped");
    assert_eq!(
        count(&released, Notice::CappedAtLoad),
        1,
        "capped before and after"
    );
    // A raised just before the power loss.
    let (mut p, f) = capped_r(0);
    let reply = resyncs("i2r", &must(p.i.recv(&f), "Y opens F"));
    must(p.r.recv(&reply[0].2), "X opens the reply: A = cap");
    let released = must(p.r.reboot(), "reboot after the receipt commit");
    assert_eq!(
        count(&released, Notice::CappedAtLoad),
        0,
        "not capped at load"
    );
    assert!(!p.r.s.view().capped);
    let sealed = resyncs("r2i", &released);
    assert_eq!(
        sealed.len(),
        1,
        "G8: the boot RESYNC sealed at load: {released:?}"
    );
    assert_eq!(sealed[0].0, cap() + 1, "at the lease");
    assert!(!sealed[0].1.capped, "G4: cap + 1 < cap + cap");
    // A halted record.
    let (mut p, _) = capped_r(0);
    p.r.edit_stored(|state| state.hot.counters.halted = true);
    let released = must(p.r.reboot(), "load of a halted record");
    assert_eq!(
        count(&released, Notice::HaltedAtLoad),
        1,
        "R7-26: HaltedAtLoad"
    );
    assert_eq!(
        count(&released, Notice::CappedAtLoad),
        0,
        "never for a halted session"
    );
    assert!(released.frames.is_empty(), "a halted session seals nothing");
    assert!(p.r.s.view().halted);
    // A lost record: the hot record no longer opens (S-01), no session.
    let (mut p, _) = capped_r(0);
    let placeholder = new_store(&mut rng(0xbeef));
    let store = mem::replace(&mut p.r.store, placeholder);
    let mut medium = store.into_medium().reboot();
    for slot in [RecordSlot::A, RecordSlot::B] {
        if let Some(mut bytes) = medium.read_record(1, slot).unwrap() {
            let last = bytes.len() - 1;
            bytes[last] ^= 0x01;
            medium.write_record(1, slot, &bytes).unwrap();
        }
    }
    p.r.store = Store::boot(medium, &mut p.r.rng).unwrap().0;
    match load(&mut p.r) {
        Err(CoreError::Store(StoreError::Lost)) => {}
        Err(e) => panic!("lost record: expected Store(Lost), got {e:?}"),
        Ok(released) => panic!("lost record: a session was loaded: {released:?}"),
    }
}
