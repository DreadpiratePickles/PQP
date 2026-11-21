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
