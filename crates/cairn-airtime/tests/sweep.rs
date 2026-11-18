use cairn_airtime::{
    low_data_rate_optimize, packets_per_hour, time_on_air_us, AirtimeError, LoraParams,
};

const BANDWIDTHS_HZ: [u32; 3] = [125_000, 250_000, 500_000];

fn params(sf: u8, bw_hz: u32, cr: u8, crc_on: bool, explicit_header: bool) -> LoraParams {
    LoraParams {
        sf,
        bw_hz,
        cr,
        preamble_symbols: 8,
        crc_on,
        explicit_header,
    }
}

#[test]
fn every_valid_setting_is_ok() {
    let mut checked = 0u32;
    for sf in 7..=12u8 {
        for bw_hz in BANDWIDTHS_HZ {
            for cr in 1..=4u8 {
                for crc_on in [false, true] {
                    for explicit_header in [false, true] {
                        let p = params(sf, bw_hz, cr, crc_on, explicit_header);
                        let mut previous = 0u64;
                        for len in 0..=255u8 {
                            let toa = time_on_air_us(&p, len)
                                .unwrap_or_else(|e| panic!("{p:?} len {len}: {e:?}"));
                            assert!(toa > 0, "{p:?} len {len}");
                            assert!(toa >= previous, "airtime fell at {p:?} len {len}");
                            previous = toa;
                            checked += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(checked, 6 * 3 * 4 * 2 * 2 * 256);
}

/// Independent restatement of the Semtech numerator, written with `div_ceil`.
fn reference_us(p: &LoraParams, len: u8) -> u64 {
    let sf = i64::from(p.sf);
    let ldro = low_data_rate_optimize(p.sf, p.bw_hz);
    let crc = if p.crc_on { 16 } else { 0 };
    let header = if p.explicit_header { 20 } else { 0 };
    let num = (8 * i64::from(len) + crc - 4 * sf + 8 + header).max(0);
    let den = if ldro { 4 * (sf - 2) } else { 4 * sf };
    let blocks = (num as u64).div_ceil(den as u64) as i64;
    let n = (4 * (blocks * (i64::from(p.cr) + 4) + i64::from(p.preamble_symbols) + 12) + 1) as u64;
    n * (1u64 << (p.sf - 2)) * 1_000_000 / u64::from(p.bw_hz)
}

#[test]
fn crc_off_and_implicit_header_match_formula() {
    // Hand-worked: SF7, 125 kHz, CR 4/5, 8 preamble symbols, CRC off, implicit header.
    // len 0: numerator 0 - 28 + 8 < 0, so 0 blocks; n = 4 * (8 + 12) + 1 = 81;
    //        81 * 2^5 * 1e6 / 125000 = 20_736.
    // len 10: numerator 80 - 28 + 8 = 60, denominator 28, 3 blocks;
    //        n = 4 * (3 * 5 + 8 + 12) + 1 = 141; 141 * 32 * 8 = 36_096.
    let p = params(7, 125_000, 1, false, false);
    assert_eq!(time_on_air_us(&p, 0), Ok(20_736));
    assert_eq!(time_on_air_us(&p, 10), Ok(36_096));
    for sf in 7..=12u8 {
        for bw_hz in BANDWIDTHS_HZ {
            for cr in 1..=4u8 {
                for (crc_on, explicit_header) in [(false, false), (false, true), (true, false)] {
                    let p = params(sf, bw_hz, cr, crc_on, explicit_header);
                    for len in 0..=255u8 {
                        assert_eq!(
                            time_on_air_us(&p, len),
                            Ok(reference_us(&p, len)),
                            "{p:?} len {len}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn duty_cycle_above_one_million_ppm_is_rejected() {
    let p = params(11, 250_000, 1, true, true);
    assert_eq!(
        packets_per_hour(&p, 100, 1_000_000).map(|n| n > 0),
        Ok(true)
    );
    for ppm in [1_000_001, u32::MAX] {
        assert_eq!(
            packets_per_hour(&p, 100, ppm),
            Err(AirtimeError::DutyCycleOutOfRange)
        );
    }
}
