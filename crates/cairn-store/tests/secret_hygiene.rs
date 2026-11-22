//! Compile-time checks for M1-F7 and M1-F12: no public type of the store that
//! carries a wrapping key or a record plaintext can be copied, cloned or
//! printed. If one of them gains `Clone`, `Copy` or `Debug`, this file stops
//! compiling.
//!
//! What a test cannot show under `forbid(unsafe_code)` is the content of freed
//! memory. The wiping itself is checked by the unit tests in `src/wipe.rs` and
//! by reading: every copy the store makes lives in `SecretBytes`, `SecretBuf`,
//! `KeySlots` or `OpenedRecord`, each of which zeroizes in `Drop`.
#![forbid(unsafe_code)]

/// Fails to compile when `$type` implements `$bound`: the call below is then
/// ambiguous between the two blanket implementations.
macro_rules! assert_not_impl {
    ($name:ident, $type:ty, $bound:path) => {
        #[allow(dead_code)]
        fn $name() {
            trait Probe<Marker> {
                fn probe() {}
            }
            struct Implements;
            impl<T: ?Sized> Probe<()> for T {}
            impl<T: ?Sized + $bound> Probe<Implements> for T {}
            let _ = <$type as Probe<_>>::probe;
        }
    };
}

assert_not_impl!(
    opened_record_is_not_clone,
    cairn_store::record::OpenedRecord,
    Clone
);
assert_not_impl!(
    opened_record_is_not_debug,
    cairn_store::record::OpenedRecord,
    core::fmt::Debug
);
assert_not_impl!(
    decoded_slot_is_not_clone,
    cairn_store::keyring::DecodedSlot,
    Clone
);
assert_not_impl!(
    decoded_slot_is_not_debug,
    cairn_store::keyring::DecodedSlot,
    core::fmt::Debug
);
assert_not_impl!(
    store_is_not_clone,
    cairn_store::Store<cairn_store::mem::MemMedium>,
    Clone
);
assert_not_impl!(medium_is_not_clone, cairn_store::mem::MemMedium, Clone);
assert_not_impl!(
    medium_is_not_debug,
    cairn_store::mem::MemMedium,
    core::fmt::Debug
);

// M1-F12: the log entry of the in-memory medium holds programmed key slots.
assert_not_impl!(mem_op_is_not_clone, cairn_store::mem::MemOp, Clone);
assert_not_impl!(mem_op_is_not_copy, cairn_store::mem::MemOp, Copy);

/// `MemOp` can be printed (a failing test shows which step it was) but its
/// `Debug` output never contains the bytes that were programmed.
#[test]
fn a_mem_op_prints_no_programmed_byte() {
    use cairn_store::mem::{MemMedium, MemOp};
    use cairn_store::{Medium, RecordSlot};
    let mut medium = MemMedium::new(2, 2);
    let slot = [0xa7u8; cairn_store::KEY_SLOT_LEN];
    let addr = medium.write_key_slot(&slot, None).expect("slot");
    medium
        .write_record(4, RecordSlot::A, &[0xa7u8; 40])
        .expect("record");
    medium.destroy_key_slot(addr).expect("destroy");
    medium.destroy_record(4, RecordSlot::A).expect("destroy");
    assert_eq!(medium.op_log().len(), 4);
    for op in medium.op_log() {
        let printed = format!("{op:?}");
        // 0xa7 is 167: neither spelling of the byte appears.
        assert!(!printed.contains("167"), "{printed}");
        assert!(!printed.to_lowercase().contains("a7"), "{printed}");
        if let MemOp::WriteKeySlot { .. } | MemOp::WriteRecord { .. } = op {
            assert!(printed.contains("redacted"), "{printed}");
        }
    }
}

/// `OpenedRecord` wipes its plaintext in `Drop`. A type with a `Drop`
/// implementation cannot be destructured by move, so this stays a borrow.
#[test]
fn an_opened_record_is_dropped_whole() {
    let key = cairn_primitives::SecretBytes::new([3u8; 32]);
    let frame = cairn_store::record::seal_record(5, 2, &key, b"plain").expect("seal");
    let opened = cairn_store::record::open_record(&frame, &key).expect("open");
    assert_eq!(opened.plaintext, b"plain");
    assert!(core::mem::needs_drop::<cairn_store::record::OpenedRecord>());
}
