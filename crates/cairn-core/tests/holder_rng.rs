//! C9O-12 (delta review of the C9 oracle): the six holder methods of ruling
//! R7-C9 item 8 refuse while the node's RNG test has failed, and a draw the
//! source refuses clears `rng_ok` (§6.5; §8 line 665). The outbox checks
//! `rng_ok()` itself before every call, so these gates are tested here, in
//! `Node`, which threat T7 relies on for any other holder.
#![forbid(unsafe_code)]

mod node_support;

use std::cell::Cell;
use std::rc::Rc;

use cairn_core::node::{Node, NodeConfig};
use cairn_core::MESHTASTIC;
use cairn_primitives::{Entropy, PrimError};
use cairn_store::mem::MemMedium;
use cairn_store::{SessionStatus, Store, StoreError};
use node_support::SeqEntropy;

/// A source that refuses every draw while told to.
struct Switched {
    inner: SeqEntropy,
    broken: Rc<Cell<bool>>,
}

impl Entropy for Switched {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        if self.broken.get() {
            return Err(PrimError::Entropy);
        }
        self.inner.fill(out)
    }
}

type SN = Node<MemMedium, Switched>;

fn switched(start: u128, config: NodeConfig) -> (SN, Rc<Cell<bool>>) {
    let broken = Rc::new(Cell::new(false));
    let entropy = Switched {
        inner: SeqEntropy { next: start },
        broken: broken.clone(),
    };
    (
        SN::boot(MemMedium::new(4, 8), entropy, config).unwrap().0,
        broken,
    )
}

fn fails(_: &[u8]) -> bool {
    false
}

/// A holder's store with one row, made through a node whose RNG test passed.
fn holder_store() -> Store<MemMedium> {
    let (mut good, _) = switched(1, NodeConfig::new(MESHTASTIC));
    let mut store = good.holder_format(MemMedium::new(4, 8)).unwrap();
    good.holder_create(
        &mut store,
        0,
        [7; 32],
        SessionStatus::Paired,
        b"hot",
        b"cold",
    )
    .unwrap();
    store
}

/// With the startup test failed, each of the six refuses `Entropy` and writes
/// nothing on the holder's medium or the node's; the two that take a medium
/// return it in `KeptMedium`; `holder_id` leaves its buffer alone.
#[test]
fn every_holder_method_refuses_while_the_rng_test_failed() {
    let config = NodeConfig {
        rng_startup_test: fails,
        ..NodeConfig::new(MESHTASTIC)
    };
    // A blank medium is not formatted after a failed test (P-10): the node
    // boots from one a passing boot formatted.
    let (good, _) = switched(1_000, NodeConfig::new(MESHTASTIC));
    let entropy = Switched {
        inner: SeqEntropy { next: 2_000 },
        broken: Rc::new(Cell::new(false)),
    };
    let (mut bad, _) = SN::boot(good.into_medium().reboot(), entropy, config).unwrap();
    assert!(!bad.rng_ok(), "premise: the startup test failed");
    let node_before = bad.medium().mutations();

    let blank = MemMedium::new(4, 8);
    let kept = bad.holder_boot(blank).expect_err("holder_boot refused");
    assert_eq!(kept.error, StoreError::Entropy);
    assert_eq!(kept.medium.mutations(), 0, "holder_boot wrote");
    assert!(kept.medium.op_log().is_empty(), "holder_boot wrote");

    let kept = bad
        .holder_format(kept.medium)
        .expect_err("holder_format refused");
    assert_eq!(kept.error, StoreError::Entropy);
    assert_eq!(kept.medium.mutations(), 0, "holder_format wrote");

    // A region that boots is refused as well, and comes back.
    let formatted = holder_store().into_medium().reboot();
    let log = formatted.op_log().len();
    let kept = bad.holder_boot(formatted).expect_err("holder_boot refused");
    assert_eq!(kept.error, StoreError::Entropy);
    assert_eq!(kept.medium.op_log().len(), log, "holder_boot wrote");

    let mut store = holder_store();
    let before = store.medium().mutations();
    let table = store.table().clone();
    assert_eq!(
        bad.holder_commit_table(&mut store, &table),
        Err(StoreError::Entropy)
    );
    assert_eq!(
        bad.holder_create(&mut store, 1, [8; 32], SessionStatus::Paired, b"h", b"c"),
        Err(StoreError::Entropy)
    );
    assert_eq!(bad.holder_delete(&mut store, 0), Err(StoreError::Entropy));
    assert_eq!(store.medium().mutations(), before, "a refusal wrote");
    assert_eq!(store.poisoned(), None);
    assert!(store.table().entries[0].is_some() && store.table().entries[1].is_none());

    let mut id = [0x5c; 16];
    assert_eq!(bad.holder_id(&mut id), Err(StoreError::Entropy));
    assert_eq!(id, [0x5c; 16], "holder_id drew");
    assert_eq!(bad.medium().mutations(), node_before, "the node wrote");
}

/// A refused `holder_id` draw clears `rng_ok`, zeroes the buffer, and every
/// holder method then refuses although the source works again.
#[test]
fn a_refused_identifier_draw_clears_rng_ok() {
    let (mut node, broken) = switched(1, NodeConfig::new(MESHTASTIC));
    assert!(node.rng_ok());
    let mut id = [0u8; 16];
    node.holder_id(&mut id).unwrap();
    assert_ne!(id, [0u8; 16], "premise: a drawn identifier");
    broken.set(true);
    assert_eq!(node.holder_id(&mut id), Err(StoreError::Entropy));
    assert_eq!(id, [0u8; 16], "a refused draw leaves no partial identifier");
    assert!(!node.rng_ok(), "the refusal cleared rng_ok");
    broken.set(false);
    assert_eq!(node.holder_id(&mut id), Err(StoreError::Entropy));
    let mut store = holder_store();
    assert_eq!(
        node.holder_create(&mut store, 1, [8; 32], SessionStatus::Paired, b"h", b"c"),
        Err(StoreError::Entropy)
    );
    assert!(node.holder_format(MemMedium::new(4, 8)).is_err());
}

/// A draw the store asks for and the source refuses (the first wrapping key
/// of a create) clears `rng_ok` too, and the create leaves the store usable.
#[test]
fn a_refused_draw_inside_a_holder_create_clears_rng_ok() {
    let (mut node, broken) = switched(1, NodeConfig::new(MESHTASTIC));
    let mut store = holder_store();
    let before = store.medium().mutations();
    broken.set(true);
    assert_eq!(
        node.holder_create(&mut store, 1, [8; 32], SessionStatus::Paired, b"h", b"c"),
        Err(StoreError::Entropy)
    );
    assert!(!node.rng_ok(), "the store's refused draw cleared rng_ok");
    assert_eq!(
        store.medium().mutations(),
        before,
        "the refused create wrote"
    );
    assert_eq!(store.poisoned(), None);
}
