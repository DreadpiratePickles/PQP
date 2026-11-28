//! Review gap test S1A-3: a power cut AFTER the receipt commit has returned
//! is `Accepted` (`stages/03_verify/output/s1a_review.md`).
//!
//! The frozen sweeps (`conformance/tests/s1a`) accept `NotCommitted` for a
//! cut at any mutation inside the call, so they cannot tell a build that
//! reports `NotCommitted` for a failure after the receipt commit (the table
//! commit of a promotion, the mirror of a halt) from the real one. This file
//! pins it for the promotion, the DATA_RK and the halting frame.
//!
//! For one frame and a cut at mutation `n` of the `total` the uncut call
//! makes, the receipt commit's last mutation is the destruction of the old
//! key slot. Let `d` be the first cut after which the entry is consumed once
//! the node reboots (the new record is complete, the destroy is not done) and
//! `e` the first cut for which the call reports `Accepted`. Asserted:
//! `e == d + 1` (the commit returns right after its last mutation), every cut
//! from `e` on, plain and torn, reports `Accepted` and leaves the entry
//! consumed, and there are such cuts (`e < total`).
#![forbid(unsafe_code)]

mod node_support;

use cairn_core::node::{Disposition, InstallStatus};
use cairn_core::session::{ChainRole, SessionState};
use cairn_core::{codec, seal_frame, EntryRef, Plain, RatchetState, Role, Skipped};
use cairn_primitives::{x25519, CheckedEntropy, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_store::Store;
use node_support::*;

const DATA_RK: u8 = 0x02;

type Setup = fn() -> (N, Vec<u8>);

/// A Pending R and the statement that promotes it.
fn promotion() -> (N, Vec<u8>) {
    let (_i, r, _hello) = pair_pending();
    (r, forged_statement(Role::I, 1, 2))
}

/// A Pending R and a ratchet proposal (DATA_RK, no body) from I's first
/// entry: the frame promotes R as well, so cuts exist after its receipt
/// commit. (To a Paired R the same frame makes only the three mutations of
/// the receipt commit, so no cut follows it.) Sealed as `forged_statement`
/// is, from a twin that installed the same seed.
fn data_rk() -> (N, Vec<u8>) {
    let (_i, r, _hello) = pair_pending();
    let (mut twin, _) = boot(medium(), 77_000);
    twin.install_session(seed(Role::I, 1, 2), InstallStatus::Paired)
        .unwrap();
    let store = store_of(twin.into_medium().reboot());
    let (hot, cold) = store.load_session(0).unwrap();
    let mut state: SessionState = codec::decode_state(&hot, &cold).unwrap();
    let (entry, _) = state.hot.send.next_entry().unwrap();
    let plain = Plain::DataRk {
        ratchet_pk: x25519::public_key(&SecretBytes::new([0x51; 32])),
        absorb: false,
        body: Vec::new(),
    };
    (r, seal_frame(entry, &plain).unwrap())
}

fn store_of(medium: MemMedium) -> Store<MemMedium> {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 77_000 });
    Store::boot(medium, &mut rng).unwrap().0
}

/// I, and a frame R could have sealed under epoch 1 that halts I: a proposal
/// of R's at the first frame of its epoch, which §9.2 does not allow there.
fn halt() -> (N, Vec<u8>) {
    let (mut i, mut r) = pair();
    for n in 0..33u8 {
        let out = frames(&i.send(&fp(2), &[n]).unwrap());
        let proposed = out.last().unwrap()[0] == DATA_RK;
        feed(&mut r, &out);
        if proposed {
            break;
        }
    }
    assert_eq!(view(&i, fp(2)).ratchet, Some(RatchetState::Proposing));
    let store = store_of(i.into_medium().reboot());
    let (hot, cold) = store.load_session(0).unwrap();
    let mut state: SessionState = codec::decode_state(&hot, &cold).unwrap();
    let ahead = state
        .hot
        .others
        .iter_mut()
        .find(|other| other.role == ChainRole::Ahead)
        .unwrap();
    let entry = ahead
        .chain
        .take(EntryRef { ahead: 0, index: 3 }, &mut Skipped::new())
        .unwrap();
    let plain = Plain::DataRk {
        ratchet_pk: x25519::public_key(&SecretBytes::new([0x21; 32])),
        absorb: true,
        body: b"\x00never".to_vec(),
    };
    let (i, _) = boot(store.into_medium(), 59);
    (i, seal_frame(entry, &plain).unwrap())
}

/// What one cut did: the disposition of the call, and whether the entry was
/// consumed once the node rebooted.
struct Cut {
    disposition: Disposition,
    consumed: bool,
}

fn cut_at(setup: Setup, n: u64, torn: bool, case: &str) -> Cut {
    let (mut node, frame) = setup();
    let at = node.medium().mutations() + n;
    node.medium_mut().fail_at(at, torn);
    let (_, disposition) = node.on_carrier_with_disposition(&frame);
    let (mut node, _) = reboot(node, 90_000);
    let (_, again) = node.on_carrier_with_disposition(&frame);
    assert!(
        matches!(again, Disposition::NoTag | Disposition::Accepted),
        "{case}: offered again after the reboot: {again:?}"
    );
    Cut {
        disposition,
        consumed: again == Disposition::NoTag,
    }
}

fn sweep(what: &str, setup: Setup) {
    let (mut node, frame) = setup();
    let start = node.medium().mutations();
    let (_, uncut) = node.on_carrier_with_disposition(&frame);
    assert_eq!(uncut, Disposition::Accepted, "{what}: premise");
    let total = node.medium().mutations() - start;
    let plain: Vec<Cut> = (0..total)
        .map(|n| cut_at(setup, n, false, &format!("{what}: cut {n}, plain")))
        .collect();
    let consumed_from = plain
        .iter()
        .position(|cut| cut.consumed)
        .unwrap_or_else(|| panic!("{what}: no cut consumes the entry"));
    let accepted_from = plain
        .iter()
        .position(|cut| cut.disposition == Disposition::Accepted)
        .unwrap_or_else(|| panic!("{what}: no cut before the end is Accepted"));
    println!(
        "{what}: {total} mutations, consumed from cut {consumed_from}, Accepted from cut {accepted_from}"
    );
    assert_eq!(
        accepted_from,
        consumed_from + 1,
        "{what}: the commit returns right after the destroy that follows the new record"
    );
    for n in accepted_from..total as usize {
        for torn in [false, true] {
            let case = format!("{what}: cut {n} of {total}, torn {torn}");
            let cut = cut_at(setup, n as u64, torn, &case);
            assert_eq!(
                cut.disposition,
                Disposition::Accepted,
                "{case}: the receipt commit had returned"
            );
            assert!(cut.consumed, "{case}: and the entry is consumed");
        }
    }
}

#[test]
fn a_cut_after_the_promoting_receipt_commit_is_accepted() {
    sweep("promotion", promotion);
}

#[test]
fn a_cut_after_the_data_rk_receipt_commit_is_accepted() {
    sweep("data_rk", data_rk);
}

#[test]
fn a_cut_after_the_halting_receipt_commit_is_accepted() {
    sweep("halt", halt);
}
