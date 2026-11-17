use cairn_airtime::{
    low_data_rate_optimize, packets_per_hour, time_on_air_us, AirtimeError, LoraParams,
};

fn params(sf: u8, bw_hz: u32, cr: u8, preamble_symbols: u16) -> LoraParams {
    LoraParams {
        sf,
        bw_hz,
        cr,
        preamble_symbols,
        crc_on: true,
        explicit_header: true,
    }
}

fn toa(len: u8, sf: u8, bw: u32, cr: u8, preamble: u16) -> u64 {
    time_on_air_us(&params(sf, bw, cr, preamble), len).unwrap()
}

fn long_fast() -> LoraParams {
    params(11, 250_000, 1, 16)
}

fn with_sf(sf: u8) -> LoraParams {
    LoraParams { sf, ..long_fast() }
}

fn with_cr(cr: u8) -> LoraParams {
    LoraParams { cr, ..long_fast() }
}

fn with_bw(bw_hz: u32) -> LoraParams {
    LoraParams {
        bw_hz,
        ..long_fast()
    }
}

fn pph(len: u8, p: LoraParams, ppm: u32) -> u32 {
    packets_per_hour(&p, len, ppm).unwrap()
}

#[test]
fn matches_semtech_reference_values() {
    assert_eq!(toa(23, 7, 125_000, 1, 8), 61_696);
    assert_eq!(toa(23, 12, 125_000, 1, 8), 1_482_752);
    assert_eq!(toa(77, 11, 250_000, 1, 16), 804_864);
    assert_eq!(toa(249, 11, 250_000, 1, 16), 2_115_584);
    assert_eq!(toa(255, 11, 250_000, 1, 16), 2_156_544);
    assert_eq!(toa(255, 9, 250_000, 1, 16), 641_536);
    assert_eq!(toa(255, 7, 250_000, 1, 16), 203_904);
    assert_eq!(toa(255, 11, 125_000, 4, 16), 7_933_952);
    assert_eq!(toa(0, 7, 125_000, 1, 8), 25_856);
}

#[test]
fn low_data_rate_optimisation_threshold() {
    assert!(low_data_rate_optimize(12, 125_000) && low_data_rate_optimize(11, 125_000));
    assert!(!low_data_rate_optimize(11, 250_000));
}

#[test]
fn packets_per_hour_respects_duty_cycle() {
    assert_eq!(pph(249, long_fast(), 100_000), 170);
    assert_eq!(pph(249, long_fast(), 10_000), 17);
}

#[test]
fn rejects_unsupported_parameters() {
    assert_eq!(
        time_on_air_us(&with_sf(5), 10),
        Err(AirtimeError::UnsupportedSpreadingFactor)
    );
    assert_eq!(
        time_on_air_us(&with_sf(13), 10),
        Err(AirtimeError::UnsupportedSpreadingFactor)
    );
    assert_eq!(
        time_on_air_us(&with_cr(0), 10),
        Err(AirtimeError::UnsupportedCodingRate)
    );
    assert_eq!(
        time_on_air_us(&with_bw(200_000), 10),
        Err(AirtimeError::UnsupportedBandwidth)
    );
}
