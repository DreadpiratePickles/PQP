//! Q-5: a Pending session promotes itself on its first accepted frame, and the
//! node then commits the table. Here that table commit, or the commit before
//! it, is refused with nothing written and the store still running: the node
//! keeps the session silent until the table says Paired (§6.4: a Pending
//! session sends nothing).
#![forbid(unsafe_code)]

mod node_support;

use std::cell::Cell;
use std::rc::Rc;

use cairn_core::node::{InstallStatus, Node, Output, Status};
use cairn_core::{codec, resync_entry, seal_frame, Plain, ResyncFields, Role};
use cairn_primitives::CheckedEntropy;
use cairn_store::mem::MemMedium;
use cairn_store::{Medium, MediumError, RecordSlot, SessionStatus, SlotAddr, Store, KEY_SLOT_LEN};
use node_support::{
    boot, complete_exchange, config, delivered, forged_statement, fp, frames, medium, seed,
    statuses, SeqEntropy,
};

/// `MemMedium` that refuses key-slot programs: a commit then fails before
/// anything is written and the store is not stopped (1.4a). The refusals
/// start after `skip` programs.
struct Flaky {
    inner: MemMedium,
    skip: Rc<Cell<Option<u32>>>,
}

impl Flaky {
    fn refused(&mut self) -> bool {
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
        not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refused() {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner.write_key_slot(bytes, not_in_sector_of)
    }
    fn write_key_slot_avoiding(
        &mut self,
        bytes: &[u8; KEY_SLOT_LEN],
        not_in_sector_of: Option<SlotAddr>,
        prefer_not_in_sector_of: Option<SlotAddr>,
    ) -> Result<SlotAddr, MediumError> {
        if self.refused() {
            return Err(MediumError::NoErasedLocation);
        }
        self.inner
            .write_key_slot_avoiding(bytes, not_in_sector_of, prefer_not_in_sector_of)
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

fn take(node: &mut FN, frames: &[Vec<u8>]) -> Vec<Output> {
    frames
        .iter()
        .flat_map(|frame| node.on_carrier(frame))
        .collect()
}

fn status(node: &FN) -> SessionStatus {
    node.sessions()[0].status
}

/// The table's own status, as the next boot reads it.
fn listed(node: FN) -> (SessionStatus, MemMedium) {
    let inner = node.into_medium().inner.reboot();
    let (node, out) = boot(inner, 70);
    assert!(
        node.sessions()[0].status != SessionStatus::Pending || frames(&out).is_empty(),
        "a Pending session seals no boot RESYNC"
    );
    (node.sessions()[0].status, node.into_medium())
}

/// Programs 0 and 1 of the call are the receipt's and the table's: with the
/// first refused nothing is delivered; with the second refused the body is
/// delivered (its commit came first), no frame leaves, and no send or tick
/// releases anything until a retry of the table commit succeeds.
#[test]
fn a_refused_promotion_commit_keeps_the_session_silent_until_it_is_retried() {
    for after in [0u32, 1] {
        for retry in [false, true] {
            let skip = Rc::new(Cell::new(None));
            let flaky = Flaky {
                inner: medium(),
                skip: skip.clone(),
            };
            let (mut r, _) = FN::boot(flaky, SeqEntropy { next: 1_000 }, config()).unwrap();
            let (mut i, _) = boot(medium(), 1);
            let hello = i
                .install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
                .unwrap();
            r.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
                .unwrap();
            drop(hello);
            // R7-C8: I's first frame is its capability statement (no user
            // message goes before the exchange), which is never delivered.
            let first = frames(&i.tick(0));
            assert_eq!(first.len(), 1, "I's statement");
            skip.set(Some(after));
            let out = take(&mut r, &first);
            let shown = statuses(&out);
            assert!(
                shown.contains(&(Some(fp(1)), Status::StoreError)),
                "{out:?}"
            );
            assert!(!shown.contains(&(Some(fp(1)), Status::Paired)), "{out:?}");
            assert!(frames(&out).is_empty(), "{out:?}");
            let got = delivered(&out);
            assert!(got.is_empty(), "a statement is never delivered");
            // R7-C8: whether the receipt was committed is read from the
            // statement R holds, where the delivered body was read before.
            let taken = |r: &FN| r.capabilities(&fp(1)).is_some_and(|c| c.peer.is_some());
            if after == 0 {
                assert!(!taken(&r), "before its commit");
                assert_eq!(status(&r), SessionStatus::Pending);
            } else {
                assert!(taken(&r), "after its receipt commit");
            }
            // Still refused: nothing leaves.
            assert!(r.send(&fp(1), b"no").is_err());
            for t in [1, 200_000] {
                assert!(frames(&r.tick(t)).is_empty());
            }
            skip.set(None);
            if !retry {
                assert_eq!(listed(r).0, SessionStatus::Pending, "after {after}");
                continue;
            }
            if after == 0 {
                let out = take(&mut r, &first);
                assert!(delivered(&out).is_empty(), "a statement is never delivered");
                assert!(taken(&r), "taken at the retry");
                assert!(statuses(&out).contains(&(Some(fp(1)), Status::Paired)));
            } else {
                let out = r.tick(300_000);
                assert!(
                    statuses(&out).contains(&(Some(fp(1)), Status::Paired)),
                    "{out:?}"
                );
                assert!(take(&mut r, &first)
                    .iter()
                    .all(|o| !matches!(o, Output::Deliver { .. })));
            }
            // R7-C8: the rest of the exchange (R's answer, resent after the
            // interval, and I's), then R's first user message.
            complete_exchange(&mut i, &mut r, 400_000);
            let back = frames(&r.send(&fp(1), b"now").unwrap());
            let got: Vec<_> = back.iter().flat_map(|f| i.on_carrier(f)).collect();
            assert_eq!(delivered(&got), vec![(fp(2), b"now".to_vec())]);
            assert_eq!(listed(r).0, SessionStatus::Paired);
        }
    }
}

/// Pending R and what I needs: its node and its stored state's RESYNC key.
fn pending(skip: &Rc<Cell<Option<u32>>>) -> (FN, node_support::N) {
    let flaky = Flaky {
        inner: medium(),
        skip: skip.clone(),
    };
    let (mut r, _) = FN::boot(flaky, SeqEntropy { next: 1_000 }, config()).unwrap();
    let (mut i, _) = boot(medium(), 1);
    i.install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    r.install_session(seed(Role::R, 1, 2), InstallStatus::Pending)
        .unwrap();
    (r, i)
}

/// A send is the retry too: the table commit comes before its frames.
#[test]
fn a_send_after_a_refused_promotion_commits_the_table_first() {
    let skip = Rc::new(Cell::new(None));
    let (mut r, _i) = pending(&skip);
    // R7-C8: I's first frame is its statement (no user message goes before
    // the exchange), played by hand so that R may send.
    let first = vec![forged_statement(Role::I, 1, 2)];
    skip.set(Some(1));
    let out = take(&mut r, &first);
    assert!(!statuses(&out).contains(&(Some(fp(1)), Status::Paired)));
    skip.set(None);
    let out = r.send(&fp(1), b"now").unwrap();
    assert_eq!(
        statuses(&out).first(),
        Some(&(Some(fp(1)), Status::Paired)),
        "{out:?}"
    );
    assert_eq!(listed(r).0, SessionStatus::Paired);
}

/// The promoting frame is a capped RESYNC, which calls for a reply (§7.6 rule
/// (f)). With the table commit refused the reply is not released; with it
/// accepted it is.
#[test]
fn the_reply_to_a_promoting_frame_waits_for_the_table_commit() {
    for refuse in [true, false] {
        let skip = Rc::new(Cell::new(None));
        let (mut r, i) = pending(&skip);
        let mut rng = CheckedEntropy::new(SeqEntropy { next: 50_000 });
        let store = Store::boot(i.into_medium().reboot(), &mut rng).unwrap().0;
        let (hot, cold) = store.load_session(0).unwrap();
        let state = codec::decode_state(&hot, &cold).unwrap();
        let plain = Plain::Resync(ResyncFields {
            epoch: 0,
            block: 1,
            ack_epoch: 0,
            ack_block: 0,
            capped: true,
        });
        let frame = seal_frame(resync_entry(&state.hot.send_rsk, 1), &plain).unwrap();
        // Programs 0 and 1 are the receipt's and the reply's; the table's is
        // next.
        if refuse {
            skip.set(Some(2));
        }
        let out = take(&mut r, &[frame]);
        assert_eq!(frames(&out).len(), usize::from(!refuse), "{out:?}");
        assert_eq!(
            statuses(&out).contains(&(Some(fp(1)), Status::StoreError)),
            refuse,
            "{out:?}"
        );
        skip.set(None);
        let want = if refuse {
            SessionStatus::Pending
        } else {
            SessionStatus::Paired
        };
        assert_eq!(listed(r).0, want);
    }
}
