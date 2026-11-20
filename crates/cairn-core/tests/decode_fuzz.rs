//! Decoder fuzz for the host gate. A fixed generator, a few hundred inputs.
//! The same calls are the libFuzzer targets in `fuzz/fuzz_targets/frame_decode.rs`.
#![forbid(unsafe_code)]

use cairn_core::codec::{decode_cold, decode_hot};
use cairn_core::{combine, open_frame, split_fast_link, Component, Entry, FrameType, Plain};
use cairn_primitives::SecretBytes;

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u8 {
        self.0 = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(1);
        (self.0 >> 33) as u8
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next()).collect()
    }
}

#[test]
fn random_frames_and_records_do_not_panic() {
    let mut g = Lcg(0xC0FFEE);
    for n in 0..48usize {
        let buf = g.bytes(n);
        let _ = open_frame(&[], &buf);
        let _ = split_fast_link(&buf);
        let _ = decode_hot(&buf);
        let _ = decode_cold(&buf);
        for ty in [
            FrameType::Data,
            FrameType::DataRk,
            FrameType::Chunk,
            FrameType::Ack,
            FrameType::Resync,
        ] {
            let _ = Plain::parse(ty, &buf);
        }
        let fp = [g.next(); 32];
        let th = [g.next(); 32];
        let ss = g.bytes(1 + (n % 4));
        let ct = g.bytes(n % 3);
        let pk = g.bytes(n % 5);
        let component = Component {
            name: "x",
            ss: ss.as_slice(),
            ct: ct.as_slice(),
            pk: pk.as_slice(),
        };
        let _ = combine(
            "cairn/v1/ratchet/step",
            g.next(),
            &fp,
            &fp,
            &th,
            &buf,
            &[component],
        );
        let _ = combine("cairn/v1/ratchet/step", 1, &fp, &fp, &th, b"", &[]);
    }
    let entry = Entry::from_bytes(&[9u8; 48], false);
    let mut frame = g.bytes(40);
    frame[0] = 0x01;
    frame[1..5].copy_from_slice(&entry.tag());
    let _ = open_frame(&[&entry], &frame);
    let _ = SecretBytes::<32>::new([0u8; 32]);
}
