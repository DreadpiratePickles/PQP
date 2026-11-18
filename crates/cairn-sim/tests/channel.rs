use cairn_airtime::LoraParams;
use cairn_sim::{Channel, ChannelConfig, LossModel, BURSTY_16};

const LONG_FAST: LoraParams = LoraParams {
    sf: 11,
    bw_hz: 250_000,
    cr: 1,
    preamble_symbols: 16,
    crc_on: true,
    explicit_header: true,
};

fn config(loss: LossModel, seed: u64) -> ChannelConfig {
    ChannelConfig {
        loss,
        seed,
        max_reorder: 0,
        duplicate_ppm: 0,
        radio: None,
    }
}

fn no_loss() -> LossModel {
    LossModel::Independent { loss_ppm: 0 }
}

fn tag(i: u32) -> Vec<u8> {
    i.to_be_bytes().to_vec()
}

fn untag(frame: &[u8]) -> u32 {
    u32::from_be_bytes(frame.try_into().expect("test frames are 4 bytes"))
}

/// Sends `n` tagged frames, then drains the channel. Returns delivered tags in order.
fn run(config: ChannelConfig, n: u32) -> Vec<u32> {
    let mut channel = Channel::new(config);
    for i in 0..n {
        channel.send(tag(i));
    }
    let mut out = Vec::new();
    while let Some(frame) = channel.deliver() {
        out.push(untag(&frame));
    }
    out
}

#[test]
fn same_seed_same_delivery() {
    let make = || ChannelConfig {
        max_reorder: 4,
        duplicate_ppm: 50_000,
        ..config(BURSTY_16, 1)
    };
    assert_eq!(run(make(), 10_000), run(make(), 10_000));
}

#[test]
fn different_seed_differs() {
    let a = run(
        config(LossModel::Independent { loss_ppm: 200_000 }, 1),
        10_000,
    );
    let b = run(
        config(LossModel::Independent { loss_ppm: 200_000 }, 2),
        10_000,
    );
    assert_ne!(a, b);
}

#[test]
fn independent_loss_rate() {
    let delivered = run(
        config(LossModel::Independent { loss_ppm: 200_000 }, 7),
        100_000,
    );
    assert!(
        (79_500..=80_500).contains(&delivered.len()),
        "delivered {}",
        delivered.len()
    );
}

#[test]
fn bursty_loss_rate_and_burst_len() {
    let n = 200_000u32;
    let delivered = run(config(BURSTY_16, 11), n);
    let loss_fraction = f64::from(n - delivered.len() as u32) / f64::from(n);
    assert!(
        (0.150..=0.185).contains(&loss_fraction),
        "loss fraction {loss_fraction}"
    );

    // Lost runs are the gaps in the (unreordered, undelivered-duplicate-free) tag sequence.
    let mut runs = 0u32;
    let mut lost = 0u32;
    let mut expected = 0u32;
    for tag in delivered {
        if tag > expected {
            runs += 1;
            lost += tag - expected;
        }
        expected = tag + 1;
    }
    if expected < n {
        runs += 1;
        lost += n - expected;
    }
    let mean_run = f64::from(lost) / f64::from(runs);
    assert!((3.6..=4.4).contains(&mean_run), "mean lost run {mean_run}");
}

#[test]
fn duplicates_rate() {
    let cfg = ChannelConfig {
        duplicate_ppm: 100_000,
        ..config(no_loss(), 3)
    };
    let delivered = run(cfg, 100_000);
    assert!(
        (109_500..=110_500).contains(&delivered.len()),
        "deliveries {}",
        delivered.len()
    );
}

#[test]
fn reorder_is_bounded() {
    let cfg = ChannelConfig {
        max_reorder: 4,
        ..config(no_loss(), 5)
    };
    let delivered = run(cfg, 5_000);
    assert_eq!(delivered.len(), 5_000, "every held frame must come out");
    let mut worst = 0usize;
    for (pos, &t) in delivered.iter().enumerate() {
        let overtaken_by = delivered[..pos]
            .iter()
            .filter(|&&earlier| earlier > t)
            .count();
        worst = worst.max(overtaken_by);
    }
    assert!(worst <= 4, "a frame was overtaken by {worst} later frames");
    assert!(worst > 0, "reordering never happened");
}

#[test]
fn no_reorder_when_zero() {
    let delivered = run(config(no_loss(), 5), 5_000);
    assert_eq!(delivered, (0..5_000).collect::<Vec<_>>());
}

#[test]
fn airtime_accumulates() {
    let cfg = ChannelConfig {
        radio: Some((LONG_FAST, 16)),
        ..config(no_loss(), 1)
    };
    let mut channel = Channel::new(cfg);
    for _ in 0..10 {
        channel.send(vec![0u8; 233]);
    }
    assert_eq!(channel.sent(), 10);
    assert_eq!(channel.airtime_us(), 10 * 2_115_584);
    assert_eq!(channel.oversize(), 0);
}

#[test]
fn airtime_is_charged_for_lost_frames_but_not_duplicates() {
    let cfg = ChannelConfig {
        duplicate_ppm: 1_000_000,
        radio: Some((LONG_FAST, 16)),
        ..config(
            LossModel::Independent {
                loss_ppm: 1_000_000,
            },
            1,
        )
    };
    let mut channel = Channel::new(cfg);
    channel.send(vec![0u8; 233]);
    assert_eq!(channel.deliver(), None);
    assert_eq!(channel.airtime_us(), 2_115_584);

    let cfg = ChannelConfig {
        duplicate_ppm: 1_000_000,
        radio: Some((LONG_FAST, 16)),
        ..config(no_loss(), 1)
    };
    let mut channel = Channel::new(cfg);
    channel.send(vec![0u8; 233]);
    assert!(channel.deliver().is_some());
    assert!(channel.deliver().is_some());
    assert_eq!(channel.deliver(), None);
    assert_eq!(channel.airtime_us(), 2_115_584);
}

#[test]
fn oversize_frame_is_lost_with_zero_airtime() {
    let cfg = ChannelConfig {
        radio: Some((LONG_FAST, 16)),
        ..config(no_loss(), 1)
    };
    let mut channel = Channel::new(cfg);
    channel.send(vec![0u8; 240]); // 16 + 240 = 256 > 255
    assert_eq!(channel.sent(), 1);
    assert_eq!(channel.oversize(), 1);
    assert_eq!(channel.airtime_us(), 0);
    assert_eq!(channel.deliver(), None);
    channel.send(vec![0u8; 239]); // 255 fits
    assert_eq!(channel.oversize(), 1);
    assert!(channel.deliver().is_some());
}

#[test]
fn invalid_radio_counts_every_frame_as_oversize() {
    let bad = LoraParams {
        sf: 99,
        ..LONG_FAST
    };
    let cfg = ChannelConfig {
        radio: Some((bad, 16)),
        ..config(no_loss(), 1)
    };
    let mut channel = Channel::new(cfg);
    channel.send(vec![0u8; 10]);
    channel.send(vec![0u8; 10]);
    assert_eq!(channel.oversize(), 2);
    assert_eq!(channel.airtime_us(), 0);
    assert_eq!(channel.deliver(), None);
}

/// Tags of frames never delivered, out of `n` sent. Interleaved mode delivers after each send.
fn lost_tags(config: ChannelConfig, n: u32, interleaved: bool) -> Vec<u32> {
    let mut channel = Channel::new(config);
    let mut seen = vec![false; n as usize];
    for i in 0..n {
        channel.send(tag(i));
        if interleaved {
            if let Some(frame) = channel.deliver() {
                seen[untag(&frame) as usize] = true;
            }
        }
    }
    while let Some(frame) = channel.deliver() {
        seen[untag(&frame) as usize] = true;
    }
    (0..n).filter(|&i| !seen[i as usize]).collect()
}

fn lossy(seed: u64) -> ChannelConfig {
    config(BURSTY_16, seed)
}

#[test]
fn lost_set_independent_of_max_reorder() {
    let reordered = ChannelConfig {
        max_reorder: 4,
        ..lossy(9)
    };
    let base = lost_tags(lossy(9), 20_000, false);
    assert!(!base.is_empty());
    assert_eq!(base, lost_tags(reordered, 20_000, false));
}

#[test]
fn lost_set_independent_of_interleaving() {
    let reordered = ChannelConfig {
        max_reorder: 4,
        ..lossy(9)
    };
    assert_eq!(
        lost_tags(reordered, 20_000, false),
        lost_tags(reordered, 20_000, true)
    );
}

#[test]
fn lost_set_independent_of_duplicate_rate() {
    let duplicating = ChannelConfig {
        duplicate_ppm: 100_000,
        ..lossy(9)
    };
    assert_eq!(
        lost_tags(lossy(9), 20_000, false),
        lost_tags(duplicating, 20_000, false)
    );
}

#[test]
fn single_frame_with_reorder_comes_out_on_first_deliver() {
    let cfg = ChannelConfig {
        max_reorder: 4,
        ..config(no_loss(), 1)
    };
    let mut channel = Channel::new(cfg);
    channel.send(tag(7));
    assert_eq!(channel.deliver(), Some(tag(7)));
    assert_eq!(channel.deliver(), None);
}

#[test]
fn drain_returns_every_surviving_frame_even_when_last_sends_are_lost() {
    let n = 5_000u32;
    let cfg = ChannelConfig {
        max_reorder: 4,
        duplicate_ppm: 100_000,
        ..lossy(13)
    };
    let lost_set = lost_tags(cfg, n, false);
    // End the run right after a lost frame, so the last send leaves nothing ready.
    let end = (0..n)
        .rev()
        .find(|i| lost_set.contains(i))
        .expect("some frame is lost")
        + 1;
    let mut channel = Channel::new(cfg);
    for i in 0..end {
        channel.send(tag(i));
    }
    let mut delivered = Vec::new();
    while let Some(frame) = channel.deliver() {
        delivered.push(untag(&frame));
    }
    delivered.sort_unstable();
    delivered.dedup();
    let expected: Vec<u32> = (0..end).filter(|i| !lost_set.contains(i)).collect();
    assert_eq!(delivered, expected);
}
