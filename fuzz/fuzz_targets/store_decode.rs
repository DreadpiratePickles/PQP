#![no_main]

use cairn_primitives::SecretBytes;
use cairn_store::keyring::decode_slot;
use cairn_store::record::open_record;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let key = SecretBytes::new([0u8; 32]);
    let _ = decode_slot(data);
    let _ = open_record(data, &key);
});
