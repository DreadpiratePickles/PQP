# cairn-airtime

LoRa time on air in integer arithmetic, from the Semtech SX126x formula (`sx126x_get_lora_time_on_air_numerator` in `Lora-net/sx126x_driver`), and a packets-per-hour figure under a duty-cycle limit (requirement R8). `no_std`, no `unsafe`, no dependencies.

`time_on_air_us` takes a `LoraParams` (spreading factor 7 to 12, bandwidth 125, 250 or 500 kHz, coding rate 1 to 4, preamble, CRC, header mode) and a PHY payload length of 0 to 255 bytes, and returns microseconds rounded down, or an `AirtimeError` for an unsupported parameter. Checked against reference values in `tests/reference.rs`; `tests/sweep.rs` runs every valid sf, bandwidth, coding rate, CRC and header setting over lengths 0 to 255, and checks CRC-off and implicit-header airtime against an independent restatement of the formula.

`packets_per_hour` rejects a duty cycle above 1,000,000 ppm with `AirtimeError::DutyCycleOutOfRange`.
