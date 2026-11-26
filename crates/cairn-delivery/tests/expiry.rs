//! T13's order inside one pump (design note section 3: T7 and T5, then T13
//! for the entries that were not sent before this pump). Found by the build's
//! hand mutation: with the `fresh` skip removed, all 21 C9 units still pass,
//! because their retention is never 0. An entry made not sent by a pump is
//! shown `NotSent` by that pump and expires at a later one, even with a
//! retention of 0, so the application always sees why a message was not
//! sent before it is gone.
#![forbid(unsafe_code)]

mod support;

use cairn_core::MESHTASTIC;
use cairn_delivery::{Carriers, EntryState, Event, NotSentReason, OutboxConfig};
use cairn_store::mem::MemMedium;
use support::{node, FP_R, O};

#[test]
fn an_entry_made_not_sent_is_shown_before_it_expires_at_retention_zero() {
    let mut config = OutboxConfig::new(MESHTASTIC);
    config.not_sent_retention_ms = 0;
    let mut i = node();
    let (mut ob, _) = O::open(MemMedium::new(8, 16), &mut i, config).unwrap();
    let queued = ob.accept(&mut i, &FP_R, b"queued", Carriers::MESH).unwrap();
    let sealed = ob.accept(&mut i, &FP_R, b"sealed", Carriers::MESH).unwrap();
    // Seal the first; the second waits behind it as the peer's next head.
    let pumped = ob.pump(&mut i, 1_000);
    assert_eq!(pumped.error, None, "{pumped:?}");
    let pumped = ob.pump(&mut i, 2_000);
    assert_eq!(pumped.error, None, "{pumped:?}");
    let states: Vec<EntryState> = ob.entries().iter().map(|e| e.state).collect();
    assert_eq!(states, vec![EntryState::Sealed, EntryState::Sealed]);

    let late = ob.accept(&mut i, &FP_R, b"late", Carriers::MESH).unwrap();
    i.delete_session(&FP_R).unwrap();
    let pumped = ob.pump(&mut i, 3_000);
    assert_eq!(pumped.error, None, "{pumped:?}");
    assert_eq!(
        pumped.events,
        vec![
            Event::NotSent {
                id: queued,
                reason: NotSentReason::NoSession
            },
            Event::NotSent {
                id: sealed,
                reason: NotSentReason::NoSession
            },
            Event::NotSent {
                id: late,
                reason: NotSentReason::NoSession
            },
        ],
        "a pump shows the entries it made not sent and expires none of them"
    );
    assert_eq!(ob.entries().len(), 3);

    // The next pump, at the same time: retention 0 has passed for all three.
    let pumped = ob.pump(&mut i, 3_000);
    assert_eq!(pumped.error, None, "{pumped:?}");
    assert_eq!(
        pumped.events,
        vec![
            Event::Expired { id: queued },
            Event::Expired { id: sealed },
            Event::Expired { id: late },
        ]
    );
    assert!(ob.entries().is_empty());
}
