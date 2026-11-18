use cairn_airtime::LoraParams;
use cairn_sim::{
    Channel, ChannelConfig, ConfigError, LossModel, Oversize, BURSTY_16, BURSTY_20, BURSTY_40,
};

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

#[test]
fn try_new_rejects_ppm_above_one_million() {
    assert!(Channel::try_new(config(no_loss(), 1)).is_ok());
    let at_limit = config(
        LossModel::Independent {
            loss_ppm: 1_000_000,
        },
        1,
    );
    assert!(Channel::try_new(at_limit).is_ok());
    let bad = [
        config(
            LossModel::Independent {
                loss_ppm: 1_000_001,
            },
            1,
        ),
        ChannelConfig {
            duplicate_ppm: 1_000_001,
            ..config(no_loss(), 1)
        },
        config(
            LossModel::GilbertElliott {
                good_to_bad_ppm: 1_000_001,
                bad_to_good_ppm: 1,
                loss_good_ppm: 0,
                loss_bad_ppm: 0,
            },
            1,
        ),
        config(
            LossModel::GilbertElliott {
                good_to_bad_ppm: 1,
                bad_to_good_ppm: 1_000_001,
                loss_good_ppm: 0,
                loss_bad_ppm: 0,
            },
            1,
        ),
        config(
            LossModel::GilbertElliott {
                good_to_bad_ppm: 1,
                bad_to_good_ppm: 1,
                loss_good_ppm: 1_000_001,
                loss_bad_ppm: 0,
            },
            1,
        ),
        config(
            LossModel::GilbertElliott {
                good_to_bad_ppm: 1,
                bad_to_good_ppm: 1,
                loss_good_ppm: 0,
                loss_bad_ppm: u32::MAX,
            },
            1,
        ),
    ];
    for c in bad {
        assert!(
            matches!(Channel::try_new(c), Err(ConfigError::PpmOutOfRange)),
            "{c:?}"
        );
    }
}

#[test]
fn send_checked_refuses_oversize() {
    let mut c = Channel::try_new(ChannelConfig {
        radio: Some((LONG_FAST, 21)),
        ..config(no_loss(), 3)
    })
    .unwrap();
    // 21 + 234 = 255 fits; 21 + 235 = 256 does not.
    assert_eq!(c.send_checked(vec![0; 234]), Ok(()));
    assert_eq!(c.send_checked(vec![0; 235]), Err(Oversize));
    // The refused frame is not counted as sent, lost or charged, and not delivered.
    assert_eq!(c.sent(), 1);
    assert_eq!(c.oversize(), 1);
    let airtime_after_one = c.airtime_us();
    assert!(airtime_after_one > 0);
    assert_eq!(c.send_checked(vec![0; 300]), Err(Oversize));
    assert_eq!(c.airtime_us(), airtime_after_one);
    assert_eq!(c.deliver().map(|f| f.len()), Some(234));
    assert_eq!(c.deliver(), None);
    // Invalid radio parameters refuse every frame.
    let bad_radio = LoraParams { sf: 5, ..LONG_FAST };
    let mut c = Channel::try_new(ChannelConfig {
        radio: Some((bad_radio, 0)),
        ..config(no_loss(), 3)
    })
    .unwrap();
    assert_eq!(c.send_checked(vec![0; 10]), Err(Oversize));
    assert_eq!(c.sent(), 0);
}

/// Frames per seed in the statistical tests. With 32 seeds the pooled sample is
/// 32 * 20_000 = 640_000 frames. The pooled-loss standard deviation for an
/// independent 40% model is sqrt(0.4 * 0.6 / 640_000) = 0.00061; for a burst model
/// runs inflate the variance by (1 + L) / (1 - L), L = 1 - g - b with g and b the
/// transition probabilities: 5.4 for BURSTY_20 (L = 0.6875) and 3.8 for BURSTY_40
/// (L = 0.583). The pooled standard deviation is then at most
/// sqrt(5.4 * 0.2 * 0.8 / 640_000) = 0.0012 (20%) and sqrt(3.8 * 0.4 * 0.6 / 640_000)
/// = 0.0012 (40%), so the tolerance of 0.01 (1 percentage point) is more than 8
/// standard deviations for every model tested, and the realizations
/// are fixed (seeds 0 to 31), so the test is deterministic either way.
const FRAMES_PER_SEED: u32 = 20_000;
const LOSS_TOLERANCE_PPM: u64 = 10_000;

fn delivered_count(loss: LossModel, seed: u64, frames: u32) -> u64 {
    let mut c = Channel::new(config(loss, seed));
    for i in 0..frames {
        c.send(i.to_be_bytes().to_vec());
    }
    let mut n = 0;
    while c.deliver().is_some() {
        n += 1;
    }
    n
}

#[test]
fn loss_rate_within_tolerance_for_32_seeds() {
    let models = [
        (
            "independent 20%",
            LossModel::Independent { loss_ppm: 200_000 },
            200_000u64,
        ),
        (
            "independent 40%",
            LossModel::Independent { loss_ppm: 400_000 },
            400_000,
        ),
        ("burst 20%", BURSTY_20, 200_000),
        ("burst 40%", BURSTY_40, 400_000),
    ];
    for (name, model, expected_ppm) in models {
        let total = u64::from(FRAMES_PER_SEED) * 32;
        let delivered: u64 = (0..32)
            .map(|s| delivered_count(model, s, FRAMES_PER_SEED))
            .sum();
        let loss_ppm = (total - delivered) * 1_000_000 / total;
        assert!(
            loss_ppm.abs_diff(expected_ppm) <= LOSS_TOLERANCE_PPM,
            "{name}: measured {loss_ppm} ppm, expected {expected_ppm}"
        );
    }
}

/// Mean length of runs of consecutive lost frames, over the fixed seeds 0 to 31.
/// A run has mean 1 / bad_to_good = 4 frames; the number of runs per seed is
/// about 20_000 * loss / 4: 833 for BURSTY_16, 1_000 for BURSTY_20, 2_000 for
/// BURSTY_40, so at least 26_000 in all (the test asserts more than 20_000); the standard deviation of the mean run
/// length is about 3.5 / sqrt(26_000) = 0.022, so a tolerance of 0.2 is 9 sigma.
#[test]
fn bursty_models_have_mean_run_of_four() {
    for (name, model) in [("16", BURSTY_16), ("20", BURSTY_20), ("40", BURSTY_40)] {
        let (mut lost_frames, mut runs) = (0u64, 0u64);
        for seed in 0..32u64 {
            let mut c = Channel::new(config(model, seed));
            for i in 0..FRAMES_PER_SEED {
                c.send(i.to_be_bytes().to_vec());
            }
            let mut seen = vec![false; FRAMES_PER_SEED as usize];
            while let Some(f) = c.deliver() {
                seen[u32::from_be_bytes(f.try_into().unwrap()) as usize] = true;
            }
            let mut in_run = false;
            for &arrived in &seen {
                if !arrived {
                    lost_frames += 1;
                    if !in_run {
                        runs += 1;
                    }
                }
                in_run = !arrived;
            }
        }
        assert!(runs > 20_000, "burst {name}: only {runs} runs");
        let mean_x1000 = lost_frames * 1000 / runs;
        assert!(
            mean_x1000.abs_diff(4000) <= 200,
            "burst {name}: mean run {mean_x1000}/1000"
        );
    }
}

#[test]
fn reorder_bound_holds_for_32_seeds_with_loss() {
    const FRAMES: u32 = 2_000;
    for seed in 0..32u64 {
        for max_reorder in [1usize, 3, 8] {
            let mut c = Channel::new(ChannelConfig {
                max_reorder,
                duplicate_ppm: 0,
                ..config(LossModel::Independent { loss_ppm: 200_000 }, seed)
            });
            for i in 0..FRAMES {
                c.send(i.to_be_bytes().to_vec());
            }
            let mut order = Vec::new();
            while let Some(f) = c.deliver() {
                order.push(u32::from_be_bytes(f.try_into().unwrap()));
            }
            assert!(order.len() > 1_000, "seed {seed}: loss too high");
            // Count, for every delivered frame, later-sent frames delivered before it.
            for (pos, &tag) in order.iter().enumerate() {
                let overtaken = order[..pos]
                    .iter()
                    .filter(|&&earlier| earlier > tag)
                    .count();
                assert!(
                    overtaken <= max_reorder,
                    "seed {seed} bound {max_reorder}: frame {tag} overtaken {overtaken} times"
                );
            }
        }
    }
}
