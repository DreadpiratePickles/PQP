//! The API target of plan unit S1-U1, as signatures the compiler checks. The prose
//! version is `stages/02_build/loop/s1/progress.md` ("API target"). Nothing here runs:
//! `check_signatures` only coerces each public item to the function-pointer type the
//! units rely on, so a signature that drifts from the target stops this target from
//! compiling. The skeleton crates (`crates/cairn-mailbox`, `crates/cairn-relay`) meet it
//! with "not implemented" bodies.
#![allow(dead_code, clippy::type_complexity)]

use cairn_core::node::Disposition;
use cairn_mailbox::{
    cell_digest, open_cell, put_frame, recv_verifier, seal_cell, send_verifier, CellKeys,
    ClientError, CoreSink, CycleReport, DeriveError, OpenError, PutError, PutOutcome, QueueClient,
    QueueShape, RecvQueue, SealError, Transport, TransportError,
};
use cairn_primitives::SecretBytes;
use cairn_relay::{
    Change, CrashPoint, InProcessLink, MemStore, Policy, QueueRecord, Relay, RelayError,
    SharedRelay, Store, StoreError,
};

pub fn check_signatures() {
    // cairn-mailbox: the cell codec.
    let _: fn(&SecretBytes<32>) -> Result<CellKeys, DeriveError> = CellKeys::derive;
    let _: fn(&CellKeys) -> &SecretBytes<32> = CellKeys::send_cap;
    let _: fn(&CellKeys) -> &SecretBytes<32> = CellKeys::k_env;
    let _: fn(&CellKeys) -> &SecretBytes<32> = CellKeys::k_nonce;
    let _: fn(&SecretBytes<32>) -> [u8; 32] = send_verifier;
    let _: fn(&SecretBytes<32>) -> [u8; 32] = recv_verifier;
    let _: fn(&[u8]) -> [u8; 32] = cell_digest;
    let _: fn(&CellKeys, &QueueShape, &[u8]) -> Result<Vec<u8>, SealError> = seal_cell;
    let _: fn(&CellKeys, &QueueShape, &[u8]) -> Result<Vec<u8>, OpenError> = open_cell;
    let _ = QueueShape {
        send_id: [0; 16],
        cell_len: 212,
    };
    let _ = [OpenError::E01, OpenError::E02, OpenError::E03];
    let _ = [SealError::CellLen, SealError::FrameLen];
    // cairn-mailbox: the queue client.
    let _: fn(RecvQueue, u8) -> QueueClient = QueueClient::new;
    let _: fn(
        &mut QueueClient,
        &mut dyn Transport,
        &mut dyn CoreSink,
    ) -> Result<CycleReport, ClientError> = QueueClient::poll;
    let _: fn(&QueueClient, &[u8; 32]) -> bool = QueueClient::deleted_set_contains;
    let _: fn(&QueueClient) -> usize = QueueClient::deleted_set_len;
    let _: fn(&mut dyn Transport, &QueueShape, &CellKeys, &[u8]) -> Result<PutOutcome, PutError> =
        put_frame;
    let _ = [ClientError::Link, ClientError::BadResponse];
    let _ = [
        PutError::FrameTooLong,
        PutError::FrameTooShort,
        PutError::Link,
        PutError::BadResponse,
    ];
    let _ = [
        PutOutcome::NoQueue,
        PutOutcome::Quota,
        PutOutcome::Backoff,
        PutOutcome::Stored { dup: false },
    ];
    let _ = TransportError::Lost;
    fn core_sink<T: CoreSink>() {
        let _: fn(&T, u32) -> bool = T::serves;
        let _: fn(&mut T, u32, &[u8]) -> Disposition = T::offer;
    }
    fn transport<T: Transport>() {
        let _: fn(&mut T, &[u8]) -> Result<Vec<u8>, TransportError> = T::exchange;
    }
    // cairn-relay.
    let _: fn(&mut Relay<MemStore>, &[u8]) -> Result<Vec<u8>, RelayError> = Relay::handle;
    let _: fn(&mut Relay<MemStore>, Policy) = Relay::set_policy;
    let _: fn(&mut Relay<MemStore>) = Relay::restart;
    let _: fn(&Relay<MemStore>) -> &MemStore = Relay::store;
    let _: fn(&mut Relay<MemStore>) -> &mut MemStore = Relay::store_mut;
    let _: fn() -> MemStore = MemStore::new;
    let _: fn(&mut MemStore) = MemStore::fail_next_commit;
    let _: fn(&mut MemStore, CrashPoint) = MemStore::arm_crash;
    let _: fn(&MemStore) -> u64 = MemStore::commit_count;
    let _: fn(&MemStore) -> Vec<QueueRecord> = MemStore::snapshot;
    let _: for<'a> fn(&'a MemStore, &[u8; 16]) -> Option<&'a QueueRecord> =
        <MemStore as Store>::find_by_recv_id;
    let _: fn(&mut MemStore, Vec<Change>) -> Result<(), StoreError> = <MemStore as Store>::commit;
    let _: fn(SharedRelay) -> InProcessLink = InProcessLink::new;
    let _: fn(&mut InProcessLink) = InProcessLink::lose_next_request;
    let _: fn(&mut InProcessLink) = InProcessLink::lose_next_response;
    let _: fn(&InProcessLink) -> &[Vec<u8>] = InProcessLink::requests;
    let _: fn(&InProcessLink) -> &[Vec<u8>] = InProcessLink::responses;
    let _ = (
        core_sink::<cairn_conformance_marker::Never>,
        transport::<InProcessLink>,
    );
}

/// A type that implements `CoreSink` only so `check_signatures` can name the trait's methods.
mod cairn_conformance_marker {
    use cairn_core::node::Disposition;
    use cairn_mailbox::CoreSink;
    pub struct Never;
    impl CoreSink for Never {
        fn serves(&self, _: u32) -> bool {
            false
        }
        fn offer(&mut self, _: u32, _: &[u8]) -> Disposition {
            Disposition::NoTag
        }
    }
}
