//! R7: completion rate of a 2368-byte object (k = 12 at payload 206) over a
//! lossy channel when the sender emits a fixed budget of chunks.

use cairn_chunk::{Chunker, Reassembler};
use cairn_sim::{Channel, ChannelConfig, LossModel, BURSTY_16};

const SEEDS: u64 = 2_000;
const OBJECT_LEN: usize = 2368;
const PAYLOAD: usize = 206;
const REQUIRED: usize = 1_940;

fn object() -> Vec<u8> {
    (0..OBJECT_LEN)
        .map(|i| (i as u8).wrapping_mul(13).wrapping_add(5))
        .collect()
}

fn completions(loss: LossModel, budget: usize) -> usize {
    let object = object();
    let mut complete = 0;
    for seed in 0..SEEDS {
        let mut channel = Channel::new(ChannelConfig {
            loss,
            seed,
            max_reorder: 0,
            duplicate_ppm: 0,
            radio: None,
        });
        let mut chunker = Chunker::new(seed as u16, &object, PAYLOAD).unwrap();
        for _ in 0..budget {
            channel.send(chunker.next_chunk().expect("budget is below 255"));
        }
        let mut reassembler = Reassembler::new(1);
        let mut rebuilt = None;
        while let Some(frame) = channel.deliver() {
            if let Some(result) = reassembler.push(&frame).expect("valid chunk") {
                rebuilt = Some(result);
            }
        }
        if rebuilt == Some((seed as u16, object.clone())) {
            complete += 1;
        }
    }
    complete
}

#[test]
fn completes_at_20_percent_loss() {
    let n = completions(LossModel::Independent { loss_ppm: 200_000 }, 20);
    assert!(n >= REQUIRED, "{n} of {SEEDS} complete");
}

#[test]
fn completes_at_40_percent_loss() {
    let n = completions(LossModel::Independent { loss_ppm: 400_000 }, 30);
    assert!(n >= REQUIRED, "{n} of {SEEDS} complete");
}

#[test]
fn completes_under_burst_loss() {
    let n = completions(BURSTY_16, 30);
    assert!(n >= REQUIRED, "{n} of {SEEDS} complete");
}

#[test]
fn burst_loss_needs_more_than_20() {
    let n = completions(BURSTY_16, 20);
    assert!(n < 1_900, "{n} of {SEEDS} complete");
}
