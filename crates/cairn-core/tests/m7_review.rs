//! Independent review of the M7 slice "node on the ratcheting session"
//! (`stages/03_verify/output/m7_node_review.md`). Each test names the
//! specification text, the mutation it kills, or the open finding (M7R-n) it
//! reproduces; a reproduction is ignored and fails until the finding is fixed.
#![forbid(unsafe_code)]

mod node_support;

use std::cell::Cell;
use std::rc::Rc;

use cairn_core::chain::{EntryRef, MAX_BLOCK};
use cairn_core::node::{InstallStatus, Node, Output, Status};
use cairn_core::session::ChainRole;
use cairn_core::{
    codec, seal_frame, CoreError, Entry, FailureId, Plain, RatchetState, Role, Skipped,
};
use cairn_primitives::{x25519, CheckedEntropy, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_store::{Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, Store, KEY_SLOT_LEN};
use node_support::*;

fn store_of(medium: MemMedium) -> Store<MemMedium> {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 77_000 });
    Store::boot(medium, &mut rng).unwrap().0
}

/// Power loss, the stored state of session `s` edited, the store returned.
fn edit_stored(
    store: &mut Store<MemMedium>,
    s: u8,
    edit: impl FnOnce(&mut cairn_core::session::SessionState),
) {
    let (hot, cold) = store.load_session(s).unwrap();
    let mut state = codec::decode_state(&hot, &cold).unwrap();
    edit(&mut state);
    let (hot, cold) = codec::encode_state(&state).unwrap();
    store
        .commit_session::<SeqEntropy>(s, &hot, Some(&cold), None)
        .unwrap();
}

/// `MemMedium` that refuses key-slot programs after `skip` of them: a commit
/// then fails with nothing written and the store still running (1.4a).
struct Flaky {
    inner: MemMedium,
    skip: Rc<Cell<Option<u32>>>,
}

impl Flaky {
    fn refused(&self) -> bool {
        match self.skip.get() {
            None => false,
            Some(0) => true,
            Some(n) => {
                self.skip.set(Some(n - 1));
                false
            }
        }
    }
}

impl Medium for Flaky {
    fn key_slots(&self) -> Result<Vec<(SlotAddr, [u8; KEY_SLOT_LEN])>, MediumError> {
        self.inner.key_slots()
    }
    fn write_key_slot(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refused() {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner.write_key_slot(bytes, not_in)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in: Option<SlotAddr>,
        prefer_not: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refused() {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner
            .write_key_slot_avoiding(bytes, not_in, prefer_not)
    }
    fn destroy_key_slot(&mut self, at: SlotAddr) -> Result<(), MediumError> {
        self.inner.destroy_key_slot(at)
    }
    fn record_ids(&self) -> Result<Vec<u16>, MediumError> {
        self.inner.record_ids()
    }
    fn read_record(&self, id: u16, slot: RecordSlot) -> Result<Option<Vec<u8>>, MediumError> {
        self.inner.read_record(id, slot)
    }
    fn write_record(&mut self, id: u16, slot: RecordSlot, b: &[u8]) -> Result<(), MediumError> {
        self.inner.write_record(id, slot, b)
    }
    fn destroy_record(&mut self, id: u16, slot: RecordSlot) -> Result<(), MediumError> {
        self.inner.destroy_record(id, slot)
    }
}

type FN = Node<Flaky, SeqEntropy>;

fn flaky(skip: &Rc<Cell<Option<u32>>>, start: u128) -> FN {
    let medium = Flaky {
        inner: medium(),
        skip: skip.clone(),
    };
    FN::boot(medium, SeqEntropy { next: start }, config())
        .unwrap()
        .0
}

// -------------------------------------------------------- open findings

/// M7R-1 (minor). §6.4 "Session status": "R's node then sends RESULT paired to
/// its phone". When the table commit of a promotion was refused and the next
/// `send` retries it, the commit succeeds; if that send is then refused for
/// its own reason (here an empty body), the outputs of the promotion are
/// dropped with the error. The table says Paired, so nothing sends them again.
#[test]
#[ignore = "M7R-1: RESULT paired is lost when the retrying send is refused"]
fn a_promotion_committed_by_a_refused_send_is_still_shown() {
    let skip = Rc::new(Cell::new(None));
    let mut r = flaky(&skip, 1_000);
    let (mut i, _) = boot(medium(), 1);
    i.install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    r.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
        .unwrap();
    let first = frames(&i.send(&fp(2), b"first").unwrap());
    skip.set(Some(1));
    let mut shown = Vec::new();
    for frame in &first {
        shown.extend(statuses(&r.on_carrier(frame)));
    }
    assert!(!shown.contains(&(Some(fp(1)), Status::Paired)));
    skip.set(None);
    assert_eq!(r.send(&fp(1), b""), Err(CoreError::BodyEmpty));
    for t in [10, 100_000, 200_000] {
        shown.extend(statuses(&r.tick(t)));
    }
    shown.extend(statuses(&r.send(&fp(1), b"now").unwrap()));
    assert!(
        shown.contains(&(Some(fp(1)), Status::Paired)),
        "the promotion was never shown: {shown:?}"
    );
}

/// I (index 1: session with `fp(2)`) is Proposing; index 0 is a session with
/// `fp(3)`. Returns the node booted again with the boot RESYNC of index 1 held
/// (Q-3), and a frame that halts index 1.
fn held_and_halting() -> (N, Vec<u8>, Vec<Output>) {
    let (mut i, _) = boot(medium(), 1);
    let (mut r, _) = boot(medium(), 1_000);
    let (mut third, _) = boot(medium(), 2_000);
    for (node, n) in [(&mut third, 3u8), (&mut r, 2u8)] {
        let hello = i
            .install_session(seed(Role::I, 1, n), InstallStatus::Paired)
            .unwrap();
        node.install_session(seed(Role::R, 1, n), InstallStatus::Pending)
            .unwrap();
        feed(node, &frames(&hello));
    }
    feed(&mut third, &frames(&i.send(&fp(3), b"x").unwrap()));
    for n in 0..33u8 {
        i.send(&fp(2), &[n]).unwrap();
    }
    assert_eq!(view(&i, fp(2)).ratchet, Some(RatchetState::Proposing));
    let mut store = store_of(i.into_medium().reboot());
    let mut frame = None;
    let (hot, cold) = store.load_session(1).unwrap();
    let mut state = codec::decode_state(&hot, &cold).unwrap();
    for other in &mut state.hot.others {
        if other.role == ChainRole::Ahead {
            let at = EntryRef { ahead: 0, index: 3 };
            let entry = other.chain.take(at, &mut Skipped::new()).unwrap();
            let plain = Plain::DataRk {
                ratchet_pk: x25519::public_key(&SecretBytes::new([0x21; 32])),
                absorb: true,
                body: b"never".to_vec(),
            };
            frame = Some(seal_frame(entry, &plain).unwrap());
        }
    }
    drop(state);
    edit_stored(&mut store, 1, |_| {});
    let (i, out) = boot(store.into_medium(), 59);
    (i, frame.unwrap(), out)
}

/// M7R-2 (minor). §9.2 "Halted | any | Reject", line 894 "no frame is sent or
/// accepted": a boot RESYNC still held when the session halts is released
/// later by `tick`.
#[test]
#[ignore = "M7R-2: a held boot RESYNC of a session that halted is sent"]
fn a_held_boot_resync_of_a_halted_session_is_not_sent() {
    let (mut i, frame, out) = held_and_halting();
    assert_eq!(carriers(&out).len(), 1, "one released, one held");
    assert_eq!(carriers(&out)[0].0, fp(3));
    let out = i.on_carrier(&frame);
    assert!(statuses(&out).contains(&(Some(fp(2)), Status::RePairInPerson)));
    for t in [10 * GAP_MS, 20 * GAP_MS] {
        for (peer, _) in carriers(&i.tick(t)) {
            assert_ne!(peer, fp(2), "a halted session sent a frame");
        }
    }
}

/// M7R-3 (minor). §13 M-08: "Store commit fails before transmit: do not
/// transmit; show error". A RESYNC whose commit is refused with nothing
/// written (`CoreError::Store`, 1.4a: the store goes on) is not shown by
/// `tick`.
#[test]
#[ignore = "M7R-3: a commit refused in tick is not shown"]
fn a_resync_commit_refused_in_tick_is_shown() {
    let skip = Rc::new(Cell::new(None));
    let mut i = flaky(&skip, 1);
    // Creation programs the hot slot and the table's; the hello's is next.
    skip.set(Some(2));
    let out = i
        .install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    assert!(frames(&out).is_empty(), "the hello was refused: {out:?}");
    assert!(statuses(&out).contains(&(Some(fp(2)), Status::StoreError)));
    let out = i.tick(1_000);
    assert!(frames(&out).is_empty());
    assert!(
        statuses(&out).contains(&(Some(fp(2)), Status::StoreError)),
        "M-08 not shown: {out:?}"
    );
}

// --------------------------------------------- tests that hold mutations

/// A skipped row with a key nobody holds, whose tag is `tag`.
fn junk(tag: [u8; 4], n: u8) -> Entry {
    let mut bytes = [0xA0 | n; 48];
    bytes[44..].copy_from_slice(&tag);
    Entry::from_bytes(&bytes, false)
}

/// V-08, §7.4 step 4: the four AEAD trials of one frame are shared by every
/// session that holds its tag, in table order, and the lookup is one. With
/// `first` colliding rows in session 0 and `second` before the genuine entry
/// in session 1, the frame opens exactly when `first + second <= 3`.
#[test]
fn the_four_trials_are_shared_between_sessions() {
    for (first, second) in [
        (0u8, 3u8),
        (1, 2),
        (2, 1),
        (3, 0),
        (4, 0),
        (2, 2),
        (3, 1),
        (0, 4),
    ] {
        let (mut i, _) = boot(medium(), 1);
        let (mut a, _) = boot(medium(), 1_000);
        let (mut b, _) = boot(medium(), 2_000);
        for (node, n) in [(&mut a, 2u8), (&mut b, 3u8)] {
            let hello = i
                .install_session(seed(Role::I, 1, n), InstallStatus::Paired)
                .unwrap();
            node.install_session(seed(Role::R, 1, n), InstallStatus::Pending)
                .unwrap();
            feed(node, &frames(&hello));
        }
        // b's frames 0..31 are delivered; frame 32 lies in I's next block.
        let mut frame = Vec::new();
        for n in 0..33u8 {
            let out = b.send(&fp(1), &[n]).unwrap();
            frame = frames(&out).last().unwrap().clone();
            if n < 32 {
                feed(&mut i, &frames(&out));
            }
        }
        let tag: [u8; 4] = frame[1..5].try_into().unwrap();
        let mut store = store_of(i.into_medium().reboot());
        for (s, count) in [(0u8, first), (1, second)] {
            edit_stored(&mut store, s, |state| {
                for n in 0..count {
                    let epoch = state.hot.recv.epoch();
                    state.hot.skipped.push(epoch, u32::from(n), junk(tag, n));
                }
            });
        }
        let (mut i, _) = boot(store.into_medium(), 60);
        let writes = i.medium().mutations();
        let counts = counting(&mut i);
        let got = delivered(&i.on_carrier(&frame));
        let (lookups, trials) = (counts.borrow().lookups, counts.borrow().trials);
        let context = format!("{first} and {second}");
        assert_eq!(lookups, 1, "{context}");
        if first + second <= 3 {
            assert_eq!(got, vec![(fp(3), vec![32])], "{context}");
            assert_eq!(trials, u64::from(first + second) + 1, "{context}");
        } else {
            assert!(got.is_empty(), "{context}: a fifth trial ran");
            assert_eq!(trials, 4, "{context}");
            assert_eq!(i.medium().mutations(), writes, "{context}");
        }
    }
}

/// R7-33, R-04: the turn holder at LIMIT with a failed RNG test has nothing it
/// may seal. `send` says so with R-04, writes nothing, and the caller knows
/// the message was not taken (decisions.md 2026-11-25 item 5). It never
/// returns `Ok` with no frame.
#[test]
fn a_send_at_turn_limit_with_a_failed_rng_is_r04() {
    let (i, _r) = pair();
    let mut store = store_of(i.into_medium().reboot());
    edit_stored(&mut store, 0, |state| {
        state.hot.send = cairn_core::SendChain::restored(
            0,
            MAX_BLOCK - 1,
            0,
            Vec::new(),
            SecretBytes::new([9; 32]),
            false,
            MAX_BLOCK - 1,
        );
        state.hot.send_resync.acked = MAX_BLOCK - 1;
    });
    let mut failing = config();
    failing.rng_startup_test = |_| false;
    let (mut i, _) = N::boot(store.into_medium(), SeqEntropy { next: 91 }, failing).unwrap();
    assert_eq!(view(&i, fp(2)).ratchet, Some(RatchetState::Turn));
    let writes = i.medium().mutations();
    for _ in 0..2 {
        assert_eq!(i.send(&fp(2), b"x"), Err(CoreError::Reject(FailureId::R04)));
    }
    assert_eq!(i.medium().mutations(), writes);
}

/// `load_served`: the records must name the peer the table lists (§8 S-02).
/// Two sessions whose records changed places are both refused as lost, nothing
/// is sealed, and nothing is accepted under either name.
#[test]
fn a_record_that_names_another_peer_is_not_served() {
    let (mut i, _) = boot(medium(), 1);
    let (mut a, _) = boot(medium(), 1_000);
    for n in [2u8, 3] {
        i.install_session(seed(Role::I, 1, n), InstallStatus::Paired)
            .unwrap();
    }
    a.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
        .unwrap();
    feed(&mut a, &frames(&i.send(&fp(2), b"x").unwrap()));
    let genuine = frames(&a.send(&fp(1), b"y").unwrap());
    let mut store = store_of(i.into_medium().reboot());
    // The records of the two sessions change places; each still decodes.
    let (hot0, cold0) = store.load_session(0).unwrap();
    let (hot1, cold1) = store.load_session(1).unwrap();
    for (s, hot, cold) in [(0, &hot1, &cold1), (1, &hot0, &cold0)] {
        store
            .commit_session::<SeqEntropy>(s, hot, Some(cold), None)
            .unwrap();
    }
    let (mut i, out) = boot(store.into_medium(), 92);
    assert!(frames(&out).is_empty(), "{out:?}");
    assert_eq!(
        rows(&i),
        vec![(fp(2), SessionStatus::Lost), (fp(3), SessionStatus::Lost)]
    );
    assert!(feed(&mut i, &genuine).is_empty());
}
