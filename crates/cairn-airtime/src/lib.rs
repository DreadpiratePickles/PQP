#![no_std]
#![forbid(unsafe_code)]
//! LoRa time on air, in integer arithmetic, from the Semtech SX126x formula
//! (`sx126x_get_lora_time_on_air_numerator` in `Lora-net/sx126x_driver`).

/// LoRa modulation and framing parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoraParams {
    /// Spreading factor, 7 to 12.
    pub sf: u8,
    /// Bandwidth in hertz: 125000, 250000 or 500000.
    pub bw_hz: u32,
    /// Coding rate 1 to 4, meaning 4/5 to 4/8.
    pub cr: u8,
    pub preamble_symbols: u16,
    pub crc_on: bool,
    pub explicit_header: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AirtimeError {
    UnsupportedSpreadingFactor,
    UnsupportedBandwidth,
    UnsupportedCodingRate,
    /// A duty cycle above 1,000,000 parts per million (more than 100%).
    DutyCycleOutOfRange,
}

/// True when the symbol time `2^sf / bw` is 16 ms or more.
pub fn low_data_rate_optimize(sf: u8, bw_hz: u32) -> bool {
    // 2^sf / bw >= 16 / 1000  <=>  2^sf * 1000 >= 16 * bw. Widen to u64; clamp the shift.
    let symbol = 1u64 << u32::from(sf.min(32));
    symbol * 1000 >= 16 * u64::from(bw_hz)
}

/// Time on air in microseconds for a PHY payload of `phy_payload_len` bytes, rounded down.
pub fn time_on_air_us(p: &LoraParams, phy_payload_len: u8) -> Result<u64, AirtimeError> {
    if !(7..=12).contains(&p.sf) {
        return Err(AirtimeError::UnsupportedSpreadingFactor);
    }
    if !matches!(p.bw_hz, 125_000 | 250_000 | 500_000) {
        return Err(AirtimeError::UnsupportedBandwidth);
    }
    if !(1..=4).contains(&p.cr) {
        return Err(AirtimeError::UnsupportedCodingRate);
    }
    let sf = i64::from(p.sf);
    let ldro = low_data_rate_optimize(p.sf, p.bw_hz);
    let num = 8 * i64::from(phy_payload_len) + if p.crc_on { 16 } else { 0 } - 4 * sf
        + if p.explicit_header { 20 } else { 0 }
        + 8;
    let den = if ldro { 4 * (sf - 2) } else { 4 * sf };
    let blocks = (num.max(0) + den - 1) / den;
    let n = 4 * (blocks * (i64::from(p.cr) + 4) + i64::from(p.preamble_symbols) + 12) + 1;
    // n is positive and small; the cast cannot lose information.
    let n = n as u64;
    Ok(n * (1u64 << (p.sf - 2)) * 1_000_000 / u64::from(p.bw_hz))
}

/// Packets per hour allowed by a duty cycle given in parts per million, rounded down.
/// Saturates at `u32::MAX`. A duty cycle above 1,000,000 ppm is an error.
pub fn packets_per_hour(
    p: &LoraParams,
    phy_payload_len: u8,
    duty_cycle_ppm: u32,
) -> Result<u32, AirtimeError> {
    if duty_cycle_ppm > 1_000_000 {
        return Err(AirtimeError::DutyCycleOutOfRange);
    }
    let toa = time_on_air_us(p, phy_payload_len)?;
    let count = (3_600 * u64::from(duty_cycle_ppm))
        .checked_div(toa)
        .unwrap_or(0);
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}
