#![no_main]

use cairn_core::codec::{decode_cold, decode_hot};
use cairn_core::{combine, open_frame, split_fast_link, Component, FrameType, Plain};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = open_frame(&[], data);
    let _ = split_fast_link(data);
    let _ = decode_hot(data);
    let _ = decode_cold(data);
    for ty in [
        FrameType::Data,
        FrameType::DataRk,
        FrameType::Chunk,
        FrameType::Ack,
        FrameType::Resync,
    ] {
        let _ = Plain::parse(ty, data);
    }
    if data.len() >= 32 {
        let mut fp = [0u8; 32];
        fp.copy_from_slice(&data[..32]);
        let component = Component {
            name: "x",
            ss: data,
            ct: &[],
            pk: &[],
        };
        let _ = combine("cairn/v1/ratchet/step", data[0], &fp, &fp, &fp, data, &[component]);
    }
});
