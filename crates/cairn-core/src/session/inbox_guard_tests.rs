//! INB-R-3 (`stages/03_verify/output/inbox_build_review.md`): H-05 at the
//! session layer, not only at the node (draft §8.6.5, IB7, IB8). A session
//! whose inbox budget is set and which holds an unmarked body X must refuse
//! to stage a new body when a frame reaches it directly through
//! `on_frame_shared`, bypassing the node's guard (`node/carrier.rs`): X stays
//! held, unmarked, under its id and on the medium; Y is not released; Y's
//! entry stays held, so Y is received once X is marked.
//!
//! Test code only. The fixture follows `tests/m4b_session.rs` (two full
//! sessions over their own stores) and `tests/caps_support/mod.rs` (the
//! completed capability exchange written into the stored record).

use alloc::vec::Vec;

use cairn_primitives::{x25519, CheckedEntropy, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_store::Store;

use super::commit;
use super::inbox::{ID_LEN, WRAPPER_FIXED, WRAPPER_TAG};
use super::{FullSeed, Session};
use crate::audit::{Audit, AuditEvent, NoAudit};
use crate::codec;
use crate::frame::MAX_CANDIDATES;
use crate::node::test_checked_entropy;
use crate::profile::MESHTASTIC;
use crate::Role;

/// The largest content the receiver holds: well above the test bodies, so
/// both X and Y are held when the guard lets them through.
const BUDGET: usize = 1_024;

struct SeqEntropy {
    next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let bytes = self.next.to_le_bytes();
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = bytes[i % 16] ^ (i as u8);
        }
        Ok(())
    }
}

/// Counts AEAD-Open calls.
#[derive(Default)]
struct Trials(usize);

impl Audit for Trials {
    fn event(&mut self, event: AuditEvent) {
        if matches!(event, AuditEvent::AeadTrial) {
            self.0 += 1;
        }
    }
}

struct Side {
    store: Store<MemMedium>,
    session: Session,
    rng: CheckedEntropy<SeqEntropy>,
}

impl Side {
    fn new(role: Role) -> Self {
        let mut rng = test_checked_entropy(SeqEntropy { next: 1 });
        let (x0, x0_public) =
            x25519::keygen(&mut test_checked_entropy(SeqEntropy { next: 50 })).expect("x0");
        let mut store =
            commit::test_format_keeping(MemMedium::new(8, 16), &mut rng).expect("format the store");
        let seed = FullSeed {
            role,
            s0: SecretBytes::new([0x31; 32]),
            th: [3; 32],
            fp_i: [1; 32],
            fp_r: [2; 32],
            x0_public,
            x0_secret: (role == Role::R).then_some(x0),
            b_init: SecretBytes::new([0x32; 32]),
        };
        let peer = match role {
            Role::I => [2; 32],
            Role::R => [1; 32],
        };
        Session::establish_full(&mut store, 0, peer, seed, MESHTASTIC, false, &mut rng)
            .expect("establish");
        // R7-C8: the exchange completed before the first user message.
        let (hot, cold) = commit::read_records(&store, 0).expect("stored session");
        let mut state = codec::decode_state(&hot, &cold).expect("decode");
        let caps = &mut state.hot.counters.caps;
        caps.peer_generation = 1;
        caps.peer = caps.own;
        caps.acked = 1;
        let (hot, cold) = codec::encode_state(&state).expect("encode");
        commit::test_commit_session::<MemMedium, SeqEntropy>(
            &mut store,
            0,
            &hot,
            Some(&cold),
            None,
        )
        .expect("commit the exchanged state");
        let (session, released) = Session::load::<MemMedium, SeqEntropy>(
            &mut store,
            0,
            MESHTASTIC,
            false,
            &mut NoAudit,
            None,
        )
        .expect("load");
        assert!(
            released.frames.is_empty() && released.deliver.is_none(),
            "premise: the load releases nothing"
        );
        Side {
            store,
            session,
            rng,
        }
    }

    /// One user message: its frames, the message last (a block-start
    /// RESYNC may come before it).
    fn send_all(&mut self, body: &[u8]) -> Vec<Vec<u8>> {
        let frames = self
            .session
            .send_message(&mut self.store, body, 0, &mut NoAudit, Some(&mut self.rng))
            .expect("send")
            .frames;
        assert!(!frames.is_empty(), "premise: the message is sealed");
        frames
    }

    /// One user message that is one carrier frame.
    fn send(&mut self, body: &[u8]) -> Vec<u8> {
        let mut frames = self.send_all(body);
        assert_eq!(frames.len(), 1, "premise: one frame for this message");
        frames.remove(0)
    }

    /// The held body's id and content, copied.
    fn held(&self) -> Option<([u8; ID_LEN], Vec<u8>)> {
        self.session
            .held_release()
            .map(|(id, content)| (id, content.to_vec()))
    }

    /// The content behind the wrapper of the committed hot record, if any.
    fn stored_body(&self) -> Option<Vec<u8>> {
        let (hot, _) = commit::read_records(&self.store, 0).expect("stored session");
        if hot.first() != Some(&WRAPPER_TAG) {
            return None;
        }
        let len = usize::from(u16::from_be_bytes([
            *hot.get(WRAPPER_FIXED - 2)?,
            *hot.get(WRAPPER_FIXED - 1)?,
        ]));
        hot.get(WRAPPER_FIXED..WRAPPER_FIXED + len)
            .map(<[u8]>::to_vec)
    }
}

/// I sends X to R (budget set); R's receipt commit holds X, unmarked.
/// Returns (I, R, X's id).
fn holding_x(x: &[u8]) -> (Side, Side, [u8; ID_LEN]) {
    let mut i = Side::new(Role::I);
    let mut r = Side::new(Role::R);
    r.session.set_inbox_budget(Some(BUDGET));
    let mut frames = i.send_all(x);
    let frame_x = frames.pop().expect("premise: X's frame");
    // What came before X (a block-start RESYNC) reaches R first.
    for frame in &frames {
        let shared = r
            .session
            .on_frame_shared::<MemMedium, SeqEntropy>(
                &mut r.store,
                frame,
                &mut NoAudit,
                MAX_CANDIDATES,
            )
            .expect("premise: the frame before X is received");
        assert!(!shared.held, "premise: no body before X");
    }
    assert!(r.held().is_none(), "premise: nothing held before X");
    let shared = r
        .session
        .on_frame_shared::<MemMedium, SeqEntropy>(
            &mut r.store,
            &frame_x,
            &mut NoAudit,
            MAX_CANDIDATES,
        )
        .expect("premise: X is received");
    assert!(shared.held, "premise: X's receipt commit holds it");
    let released = shared.released.expect("premise: X opened");
    assert!(
        released.deliver.is_none(),
        "premise: a held X is not delivered"
    );
    assert!(r.session.holds_unmarked(), "premise: X is held, unmarked");
    let (id_x, content) = r.held().expect("premise: X is held");
    assert_eq!(content, x, "premise: the held content is X");
    assert_eq!(
        r.stored_body().as_deref(),
        Some(x),
        "premise: X is on the medium"
    );
    (i, r, id_x)
}

#[test]
fn inb_r3_session_refuses_staging_over_unmarked_body() {
    let x = b"body X, unmarked";
    let y = b"body Y, offered too early";
    let (mut i, mut r, id_x) = holding_x(x);
    let frame_y = i.send(y);

    // Y reaches the session directly, as a future entry point would
    // (a mailbox fetch), without the node's H-05 guard.
    let mut trials = Trials::default();
    let result = r.session.on_frame_shared::<MemMedium, SeqEntropy>(
        &mut r.store,
        &frame_y,
        &mut trials,
        MAX_CANDIDATES,
    );

    // X is still held, unmarked, under its id (IB7, IB8).
    let held = r.held();
    assert_eq!(
        held.as_ref().map(|(id, content)| (*id, content.as_slice())),
        Some((id_x, x.as_slice())),
        "X must still be held under its id after Y reached the session directly \
         (INB-R-3: the receipt for Y replaced the unmarked X; {} AEAD trials run)",
        trials.0
    );
    assert!(r.session.holds_unmarked(), "X is still unmarked");
    // X is still in the committed hot record.
    assert_eq!(
        r.stored_body().as_deref(),
        Some(x.as_slice()),
        "the committed hot record still holds X"
    );
    // Y is not released: neither held nor delivered.
    if let Ok(shared) = &result {
        assert!(!shared.held, "Y is not held");
        assert!(
            shared
                .released
                .as_ref()
                .is_none_or(|released| released.deliver.is_none()),
            "Y is not delivered"
        );
    }

    // Y's entry is still held: once X is marked, Y is received.
    assert!(r.session.mark_kept(&id_x), "kept(X) marks X");
    let shared = r
        .session
        .on_frame_shared::<MemMedium, SeqEntropy>(
            &mut r.store,
            &frame_y,
            &mut NoAudit,
            MAX_CANDIDATES,
        )
        .expect("Y is received after X is marked");
    assert!(shared.held, "Y's entry was still held: its receipt holds Y");
    assert_eq!(
        r.held().map(|(_, content)| content).as_deref(),
        Some(y.as_slice()),
        "Y is held now"
    );
    assert_eq!(
        r.stored_body().as_deref(),
        Some(y.as_slice()),
        "Y is on the medium"
    );
}

#[test]
fn inb_r3_marked_body_allows_next() {
    let x = b"body X, marked";
    let y = b"body Y, after the mark";
    let (mut i, mut r, id_x) = holding_x(x);
    assert!(r.session.mark_kept(&id_x), "kept(X) marks X");
    assert!(!r.session.holds_unmarked(), "X is marked");
    let frame_y = i.send(y);
    let shared = r
        .session
        .on_frame_shared::<MemMedium, SeqEntropy>(
            &mut r.store,
            &frame_y,
            &mut NoAudit,
            MAX_CANDIDATES,
        )
        .expect("Y is received");
    assert!(shared.held, "Y's receipt commit holds Y");
    assert!(
        shared
            .released
            .as_ref()
            .is_some_and(|released| released.deliver.is_none()),
        "Y opened and is not delivered"
    );
    let (id_y, content) = r.held().expect("Y is held");
    assert_ne!(id_y, id_x, "Y has its own id");
    assert_eq!(content, y, "the held content is Y");
    assert!(r.session.holds_unmarked(), "Y is unmarked");
    assert_eq!(
        r.stored_body().as_deref(),
        Some(y.as_slice()),
        "Y is on the medium"
    );
}
