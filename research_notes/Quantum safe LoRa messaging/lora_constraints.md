# LoRa mesh radio: hard constraints for carrying cryptographic material (as of 2026-11-17)

Defensive design notes for a quantum-safe messaging system on ESP32-class LoRa boards. Labels: **[P]** primary (vendor code, spec, project source, regulator), **[S]** secondary (third-party calculator, forum, vendor product page, blog), **[SNIP]** only seen in a web-search result summary, not fetched (treat as [S], lower confidence). Every number computed by me is marked **[calc]** and the script is reproducible (formula in section 1). Nothing below was written from memory; items I could not source are in the Gaps of each section and in the final "Could not verify" section. Budget used: 25 searches, 25 fetch attempts (all spent; one Espressif datasheet fetch returned a redirect and was not completed).

## 1. LoRa physical layer: payload limit, time-on-air formula, bit rate, sensitivity

### Takeaway
A LoRa PHY frame carries at most 255 bytes. Time on air is fully determined by SF, BW, CR, preamble length, header mode, CRC flag and low-data-rate optimisation, and Semtech's own SX126x driver gives the exact integer arithmetic. The formula reproduces the published reference values (TTN calculator 61.7 ms and 1.483 s, forum 56.6 ms, third-party 354 ms) to the millisecond. I could not fetch Semtech's datasheet/AN1200.13 text itself, so the formula's authority is the Semtech driver code, not the PDF.

### Cited Findings
- Max LoRa payload is 255 bytes: Meshtastic firmware defines `MAX_LORA_PAYLOAD_LEN 255 // max length of 255 per Semtech's datasheets on SX12xx` [P: firmware source] — [RadioInterface.h](https://raw.githubusercontent.com/meshtastic/firmware/master/src/mesh/RadioInterface.h) (GPL-3.0, 8598 stars, pushed 2026-11-17, not archived, via `gh api`).
- Semtech's reference driver implements time on air as follows (read directly from source) [P: vendor code] — [sx126x.c, `sx126x_get_lora_time_on_air_numerator`](https://raw.githubusercontent.com/Lora-net/sx126x_driver/master/src/sx126x.c) (BSD-3-Clause-Clear, 193 stars, last push 2025-10-15, not archived):
  - `cr_denom = cr + 4` where `cr` is 1..4 (4/5..4/8).
  - `ceil_numerator = 8*PL + (CRC_on ? 16 : 0) - 4*SF + (implicit_header ? 0 : 20)`.
  - If SF<=6: `ceil_denominator = 4*SF`. If SF>=7: `ceil_numerator += 8` and `ceil_denominator = LDRO ? 4*(SF-2) : 4*SF`.
  - `ceil_numerator = max(ceil_numerator, 0)`.
  - `intermed = ceil(ceil_numerator / ceil_denominator) * cr_denom + N_preamble + 12`, and `+2` if SF<=6.
  - `numerator = (4*intermed + 1) * 2^(SF-2)`; `ToA_ms = ceil(1000 * numerator / BW_Hz)`.
  - Bandwidth table in the driver includes 7812, 10417, 15625, 20833, 31250, 41667, 62500 Hz, and up to 500000 Hz.
- Term definitions (from the code's variable names; the same code): PL = payload length in bytes (`pld_len_in_bytes`, the whole PHY payload including any MAC/mesh header); SF = spreading factor; BW = bandwidth in Hz; CR = coding-rate index 1..4; N_preamble = programmed preamble symbols (`preamble_len_in_symb`); CRC_on = payload CRC enabled; implicit_header = header-less mode; LDRO = low-data-rate optimisation flag (`mod_p->ldro`).
- Equivalent standard form [calc, my algebra from the code above]: `T_sym = 2^SF / BW`; `ToA = (N_preamble + 12 + N_pay_sym + 0.25) * T_sym` for SF>=7, where `N_pay_sym = ceil(ceil_numerator/ceil_denominator) * (CR+4)`; i.e. preamble 4.25 symbols plus 8 header/payload base symbols, matching the usual "n_preamble + 4.25" form.
- LDRO: TTN states "Low data rate optimisation applies to SF11 and SF12 at 125 kHz" and uses an 8-symbol preamble, explicit header, CR 4/5; uplinks include the 16-bit CRC, downlinks do not [S/P: TTN tool page] — [TTN airtime calculator](https://www.thethingsnetwork.org/airtime-calculator).
- LoRaWAN adds 13 bytes (MHDR, DevAddr, FCtrl, FCnt, FPort, 4-byte MIC) to application payload [P: TTN tool page, same URL].
- Reference values (the formula can be checked against these):
  1. TTN calculator default: 10 B app payload + 13 = 23 B on air, SF7/125 kHz (EU868 DR5), time on air **61.7 ms** [P/S: TTN tool page above]. My formula: 61.696 ms [calc]. Match.
  2. TTN forum report: SF7, 7 B app payload, EU868, calculator gave **56.6 ms** [SNIP: forum thread summarised in search result; thread https://www.thethingsnetwork.org/forum/t/spreadsheet-for-lora-airtime-calculation/1190 not fetched]. 7+13 = 20 B PHY: formula 56.576 ms [calc]. Match.
  3. TTN calculator list: SF12/125 kHz at **1.483 s** [SNIP: search-result summary of the same TTN calculator; payload not stated there]. The default 10 B app payload (23 B PHY) with LDRO on gives 1482.8 ms [calc]. Match under that assumption (assumption flagged).
  4. Third-party calculator quoted by search result: 16 B packet on Meshtastic LongFast (SF11/250 kHz) **~354 ms** [SNIP: d-central.tech calculator, https://d-central.tech/lora-airtime-calculator/ not fetched]. My formula gives 354.30 ms with a 16-symbol preamble, and 288.77 ms with an 8-symbol preamble [calc]. So the quoted figure implies a 16-symbol preamble. I did not fetch a source stating Meshtastic's preamble length; 16 symbols is an inference from this match, so all Meshtastic airtimes below carry that caveat.
- Bit rate: Meshtastic's published data rates (SF/BW/CR table, section 2) agree with `Rb = SF * BW / 2^SF * 4/(4+CR_index)` recomputed by me: 21.875, 10.938, 6.25, 3.516, 1.953, 1.074, 0.336 (CR4/8 SF11/125k) and 1.343 (CR4/8 SF11/500k) kbps, versus the published 21.88, 10.94, 6.25, 3.52, 1.95, 1.07, 0.34, 1.34 [calc vs P: Meshtastic page]. The formula is therefore consistent, but I did not fetch it from a Semtech document.
- LoRaWAN EU868 data rates for SF/BW pairs: SF12/125k 250 bit/s, SF11 440, SF10 980, SF9 1760, SF8 3125, SF7/125k 5470, SF7/250k 11000 bit/s; max app payload N: DR0-2 51 B, DR3 115 B, DR4-7 222 B [P: TTN regional parameters page] — [EU868](https://www.thethingsnetwork.org/docs/lorawan/regional-parameters/eu868/).
- Link budgets quoted by Meshtastic (22 dBm TX, 0 dB antenna): Short Turbo 140 dB, Short Fast 143, Short Slow 145.5, Medium Turbo 145, Medium Fast 148, Medium Slow 150.5, Long Turbo 150, Long Fast 153, Long Moderate 156 dB [P: Meshtastic docs] — [radio settings](https://meshtastic.org/docs/overview/radio-settings/).
- Lab measurement, guided link, 915 MHz, all eight Meshtastic presets: SF7-8 presets failed at 110-120 dB attenuation, SF9-10 held to 135-150 dB, SF11-12 longest, "Long Slow" reached 180 dB; demodulation to -18 dB SNR at SF12; failure abrupt within 2-4 dB of the limit [P: arXiv 2605.17063, submitted 2026-05-16] — [abstract](https://arxiv.org/abs/2605.17063).

### Worked airtime table [calc, Semtech driver formula, explicit header, CRC on, 16-symbol preamble, LDRO auto-on when T_sym > 16 ms]
Total PHY bytes in packet (255 = maximum; 100; 50); Meshtastic presets use the CR/BW/SF listed on the Meshtastic page.

| Preset (SF / BW / CR) | 255 B | 100 B | 50 B | Rb (bit/s) |
|---|---:|---:|---:|---:|
| Short Turbo (7/500/4:5) | 102.0 ms | 45.6 ms | 26.4 ms | 21 875 |
| Short Fast (7/250/4:5) | 203.9 ms | 91.3 ms | 52.9 ms | 10 938 |
| Short Slow (8/250/4:5) | 361.7 ms | 162.0 ms | 95.5 ms | 6 250 |
| Medium Fast (9/250/4:5) | 641.5 ms | 293.4 ms | 180.7 ms | 3 516 |
| Medium Slow (10/250/4:5) | 1180.7 ms | 545.8 ms | 341.0 ms | 1 953 |
| Long Fast (11/250/4:5) | 2156.5 ms | 1009.7 ms | 641.0 ms | 1 074 |
| Long Turbo (11/500/4:8) | 1655.8 ms | 738.3 ms | 443.4 ms | 1 343 |
| Long Moderate (11/125/4:8, LDRO assumed on) | 7934.0 ms | 3477.5 ms | 2035.7 ms | 336 |
| MeshCore US preset (7/62.5/4:5) | 815.6 ms | 365.1 ms | 211.5 ms | 2 734 |

Script: `/private/tmp/claude-501/-Users-builder--claude-spares-spare-OSVPW7/abe6a0a8-1669-4146-a65b-860d089e80c4/scratchpad/toa.py` (run with `python3 -I`). Long Moderate with LDRO off would be 6623.2 ms; which setting Meshtastic uses was not verified.

### Inferences
- A 1 KB key transfer is not meaningfully different from many small packets: every extra byte costs about 8.5 ms at Long Fast (2156.5 ms / 255 B) and 0.8 ms at Short Fast.
- Fixed overhead dominates short packets: at SF11/250 a 50 B packet costs 641 ms, only 3.4x cheaper than 255 B, so fragments should be as large as the link layer allows.

### Gaps
- Semtech datasheet / AN1200.13 text not fetched (the semtech.com PDF URL redirected to a landing page; the Farnell mirror timed out; the Semtech forum host refused the connection).
- Sensitivity per SF and BW (dBm table) not fetched. Only Meshtastic's link-budget column above and the -18 dB SNR demod figure were obtained. Do not use sensitivity numbers until fetched from the SX1261/2 datasheet.
- Semtech LoRa Calculator values not obtained (JavaScript tool).

## 2. Mesh protocol budgets: Meshtastic, MeshCore, Reticulum

### Takeaway
Meshtastic gives 233 B of application payload per packet (less PKC overhead), MeshCore 184 B (before encryption/MAC overhead), Reticulum 465 B per packet but only on interfaces that support its 500 B MTU (RNode LoRa fragments below that via the interface, not shown here). None has transparent large-object fragmentation except Reticulum Resources; Meshtastic and MeshCore need an application-layer chunk protocol.

### Cited Findings
**Meshtastic**
- Header is 16 bytes outside the Data protobuf: `to` (4), `from` (4), `id` (4), `flags` (1), `channel` (1, channel hash), `next_hop` (1), `relay_node` (1) [P: firmware source] — [RadioInterface.h](https://raw.githubusercontent.com/meshtastic/firmware/master/src/mesh/RadioInterface.h) (`MESHTASTIC_HEADER_LENGTH 16`, struct PacketHeader).
- `flags` bits: hop_limit mask 0x07 (3 bits, max 7), want_ack 0x08, via_mqtt 0x10, hop_start mask 0xE0 (shift 5) [P: same file].
- `MESHTASTIC_PKC_OVERHEAD 12` is defined in the same file [P]. Search result says the 12 bytes are an 8-byte AES-CCM tag plus 4-byte extra nonce, for AES-CCM; unclear whether channel and direct-message paths share it [SNIP: [meshtastic.org encryption pages](https://meshtastic.org/docs/overview/encryption), not fetched].
- `DATA_PAYLOAD_LEN = 233` is "ONLY the bytes that are sent inside of the Data protobuf (excluding protobuf overhead)" [P: [mesh.proto](https://raw.githubusercontent.com/meshtastic/protobufs/master/meshtastic/mesh.proto), GPL-3.0, 182 stars, pushed 2026-11-17]. 233 + 16 = 249 B, which fits under 255 with 6 B left for protobuf framing [calc].
- Hop limit: default 3, maximum 7 [P: [Meshtastic LoRa config docs](https://meshtastic.org/docs/configuration/radio/lora/)].
- Routing: managed flooding; each node rebroadcasts unless it hears someone else rebroadcast first; ROUTER and ROUTER_LATE rebroadcast regardless; contention window depends on SNR (low SNR gets a small window, so distant nodes go first); since 2.6, direct messages use learned next-hop routing and fall back to flooding on the final retry [P: [mesh-algo docs](https://meshtastic.org/docs/overview/mesh-algo/)].
- Acks/retries: "A reliable broadcast is sent a maximum of three times in total"; reliable direct messages at most five times; broadcast implicit ack by hearing a rebroadcast; retry timeout derives from airtime, channel utilisation and processing delay [P: same mesh-algo page].
- Large-mesh scaling: periodic intervals scale as `Interval * (1.0 + (N_online - 40) * 2^SF / (BW_kHz * 100))` above 40 online nodes; NodeInfo broadcast every 3 h by default [P: same page].
- No built-in fragmentation or large-transfer mechanism was found in these sources. Third-party app-layer chunking exists: voicetastic uses a 16 B header (12 B logical + 4 B tag), MAX_PACKET_SIZE 231, MAX_BODY_SIZE 215, up to 255 chunks plus up to 128 parity chunks, max message 54 825 B, NACK rounds, and recommended parity of 10% (short/quiet), 20% (medium), 33% (long/lossy), 100% when loss exceeds 40% [S: project wiki] — [voicetastic Constants and Limits](https://raw.githubusercontent.com/wiki/voicetastic/voicetastic-core/Constants-and-Limits.md). Its sender pacing: Short Turbo 150 ms, Short Fast 250, Short Slow 400, Medium Fast 500, Medium Slow 700, Long Fast 900, Long Moderate 1200, Long Slow 1800 ms; recommended chunk 199 B at Long Fast, 48 B at Long Moderate/Slow.
- Presets: Short Turbo SF7/500k CR4:5; Short Fast SF7/250k; Short Slow SF8/250k; Medium Turbo SF9/500k; Medium Fast SF9/250k; Medium Slow SF10/250k; Long Turbo SF11/500k CR4:8; Long Fast SF11/250k CR4:5 (the default); Long Moderate SF11/125k CR4:8; narrowband Lite/Narrow/Tiny (125, 62.5, 15.6 kHz) for specific regions. Turbo presets are unavailable in EU_868 [P: [radio settings](https://meshtastic.org/docs/overview/radio-settings/)].
- Reported mesh behaviour: Wellington (NZ) saw channel utilisation over 65% at busy sites on Long Fast with 150+ nodes; project blog suggests leaving Long Fast beyond ~60 nodes [P: project blog, anecdotal] — [why your mesh should switch from LongFast](https://meshtastic.org/blog/why-your-mesh-should-switch-from-longfast/).

**MeshCore** (MIT, 4084 stars, pushed 2026-11-16, not archived)
- Layout: `[header 1B][transport_codes 4B optional][path_length 1B][path][payload]`. Header bits: route type (bits 0-1: transport flood, flood, direct, transport direct), payload type (bits 2-5), payload version (bits 6-7). path_length: hop count in bits 0-5, hash size minus one in bits 6-7 [P: [packet_format.md](https://raw.githubusercontent.com/meshcore-dev/MeshCore/main/docs/packet_format.md)].
- `MAX_PATH_SIZE` 64 bytes; `MAX_PACKET_PAYLOAD` 184 bytes; 3-byte hashes give 21 hops max; v1 payload uses 1-byte source/destination hashes and a 2-byte MAC [P: same file]. Payload types include REQ, RESPONSE, TXT_MSG, ACK, ADVERT, GRP_TXT, GRP_DATA, ANON_REQ, PATH, TRACE, MULTIPART (0x0A), CONTROL, RAW_CUSTOM [P: same file]. A MULTIPART type exists; its semantics were not read.
- Firmware hop limit 64; 2-byte path hashes reach 32 hops, 3-byte 21; flood limit set per repeater by `set flood.max`; known paths retry 3 times, with a flood on the last retry by default; repeater flood advert every 12 h by default; recommended USA/Canada preset 910.525 MHz SF7 BW62.5 CR5; build default frequency 869.618 MHz; TX power example Heltec V4 10 dBm standard / 22 dBm high output, Station G2 19 dBm for US915 [P: [MeshCore FAQ](https://raw.githubusercontent.com/meshcore-dev/MeshCore/main/docs/faq.md)].
- The MeshCore docs fetched give no airtime budget or duty-cycle setting. Community data (self-published, 2026-05-30, 109 980 rx packets, 1962 nodes): median real hop path 10, P90 18, max 32, about 2.1x the geographically needed hops [SNIP, non-peer-reviewed: [calibrated simulation page](https://onlinekb75-sys.github.io/MeshCore-MHR-advanced-Routing-V1/MHR/sim/MeshCore_Simulation_v3_Realdaten/)].

**Reticulum** (repo markqvist/Reticulum: 7736 stars, pushed 2026-11-17, licence field NOASSERTION, not archived)
- Wire layout `[HEADER 2B][ADDRESSES 16/32B][CONTEXT 1B][DATA 0-465B]`, physical MTU 500 B, hop count in the header, up to 128 hops; IFAC 1-64 B when enabled. Overhead 19 B (one address) or 35 B (two addresses), derived by the doc reader's arithmetic (500 - 35 = 465) [P: [Reticulum manual, understanding](https://reticulum.network/manual/understanding.html)].
- On-wire sizes: announce 167 B, link request 83 B, link proof 115 B, link RTT 99 B (link setup = 3 packets, 297 B total), keepalive 20 B, path request 51 B; announces capped at 2% of interface bandwidth by default [P: same page].
- Token encryption is Fernet-like AES-256-CBC with HMAC-SHA256, without version/timestamp fields [P: same page]; byte counts for IV/HMAC/ephemeral key not stated there.
- Resources: reliable transfer of arbitrary data over a Link with compression (bz2), segmentation, sequencing, integrity check, reassembly. Constants [P: [RNS/Resource.py](https://raw.githubusercontent.com/markqvist/Reticulum/master/RNS/Resource.py)]: WINDOW 4, WINDOW_MIN 2, WINDOW_MAX_SLOW 10, WINDOW_MAX_VERY_SLOW 4, WINDOW_MAX_FAST 75, RATE_FAST 6250 B/s, RATE_VERY_SLOW 250 B/s, MAX_EFFICIENT_SIZE 1 048 575 B, MAPHASH_LEN 4, RANDOM_HASH_SIZE 4, ResourceAdvertisement.OVERHEAD 134, MAX_RETRIES 16, MAX_ADV_RETRIES 4, SENDER_GRACE_TIME 10 s, PART_TIMEOUT_FACTOR 4, AUTO_COMPRESS_MAX_SIZE 64 MiB. SDU = RNS.Packet.MDU. Resources therefore send a 4-byte map hash per part and have no forward error correction; loss is repaired by retransmission requests.

### Inferences
- A post-quantum public key plus signature does not fit in one packet on any of the three: Meshtastic 233 B, MeshCore 184 B, Reticulum 465 B (see budget sheet). Anything beyond a couple hundred bytes needs an application-layer chunk protocol on Meshtastic and MeshCore.
- Meshtastic's 3-transmission cap for reliable broadcast and 5 for direct messages bound how many retries the network layer provides; end-to-end repair for multi-packet transfers must be built at the application layer (FEC or selective NACK).
- With MeshCore's 1-byte source/destination hashes and 2-byte MAC, authentication at the mesh layer is weak; a PQ design must authenticate payloads itself.

### Gaps
- Meshtastic preamble length and CRC setting not verified from source (see section 1).
- Meshtastic Data protobuf wrapper overhead (portnum, flags, etc.) not itemised; I only know 233 B is for the payload bytes field and 6 B slack to 255.
- Whether PKC 12 B overhead applies to DMs and channel packets alike was not confirmed.
- MeshCore MULTIPART semantics, AES key/MAC sizes beyond "2-byte MAC", and default radio parameters at runtime not confirmed.
- Reticulum on RNode LoRa: how the 500 B MTU is split across LoRa's 255 B limit not read; no measured Resource transfer speeds over LoRa found (search returned only design targets).

## 3. Regulation

### Takeaway
EU/UK 868 MHz: duty cycle (0.1% to 10% by sub-band) is the binding limit; one node in the 1% sub-bands gets 36 s of airtime per hour, in the 10% sub-band 360 s. US 902-928 MHz has no duty cycle but a 400 ms dwell limit when treated as a hybrid system, which excludes 250 kHz and above SF11/125 kHz long packets for FCC-type certification (inference). Encryption is banned on amateur bands in the US and apparently the UK, but allowed on licence-free ISM bands.

### Cited Findings
- EU863-870 sub-bands per ETSI EN 300 220 as listed by TTN: 863-865 MHz 0.1% 25 mW ERP; 865-868 MHz 1% 25 mW; 868-868.6 MHz 1% 25 mW; 868.7-869.2 MHz 0.1% 25 mW; 869.4-869.65 MHz 10% 500 mW; 869.7-870 MHz 1% 25 mW [S: TTN docs summarising ETSI] — [TTN EU868](https://www.thethingsnetwork.org/docs/lorawan/regional-parameters/eu868/). LoRa Alliance recommends 1%; TTN fair-access limit 30 s uplink airtime per day and 10 downlinks per day per node (TTN network policy, not law) [same page]. TTN tool: duty cycle means waiting 99x the airtime on the same 1% sub-band [P: TTN tool page].
- Cross-check: an older CEPT/ERC annex gives 500 mW e.r.p. at 869.4-869.65 MHz with duty cycle below 10%, 25 mW below 1% at 868.0-868.6, below 0.1% at 868.7-869.2, and 5 mW at 869.7-870 MHz (conflicts with TTN's 25 mW for 869.7-870) [SNIP: [CEPT annex](https://efis.cept.org/adhoc_grabber.jsp?annex=10), not fetched]. I did not obtain the current EN 300 220 text.
- Meshtastic's own region table: US 902-928 MHz, duty 100%, 30 dBm; EU_868 869.4-869.65 MHz, duty 10%, 27 dBm; EU_866 865.6-867.6, 2.5/10%, 27 dBm; EU_433 433-434, 10%, 10 dBm; ANZ 915-928, 100%, 30 dBm; IN 865-867, 100%, 30 dBm; CN 470-510, 19 dBm; JP 920.5-923.5, 13 dBm; KR 920-923, 23 dBm; NZ_865 864-868, 36 dBm; LORA_24 2400-2483.5 MHz, 10 dBm; amateur ITU regions only in licensed mode [P: project config table, which encodes the firmware's assumptions and is not itself law] — [Meshtastic LoRa config](https://meshtastic.org/docs/configuration/radio/lora/). Meshtastic says EU 868 "maximum power ... +27 dBm ERP" and a "duty cycle of 10%" [P: [radio settings](https://meshtastic.org/docs/overview/radio-settings/)], which only applies to the 869.4-869.65 MHz sub-band.
- FCC 15.247, 902-928 MHz: 1 W for digital modulation and frequency hopping; hopping systems with 20 dB bandwidth under 250 kHz need at least 50 channels with 400 ms average dwell per channel in 20 s; at 250 kHz and above, at least 25 channels with 400 ms in 10 s; digital modulation requires 6 dB bandwidth of at least 500 kHz, which 125 kHz LoRa does not meet, so 125 kHz LoRa is certified as a "hybrid" system; US915 LoRaWAN has no duty cycle but a 400 ms maximum dwell per message on 125 kHz channels [SNIP: search-result summary of [15.247 text](https://www.ecfr.gov/current/title-47/chapter-I/subchapter-A/part-15/subpart-C/subject-group-ECFR2f2e5828339709e/section-15.247) and TTN/Helium pages; none fetched. Helium compliance note [docs.helium.com](https://docs.helium.com/hotspot-makers/fcc-compliance) reports ~329 ms packet time for SF7-10 at 125 kHz].
- Canada: licence-exempt 902-928 MHz under ISED RSS-247, digital modulation up to 1 W conducted; Meshtastic users use the US region [SNIP, d-central.tech summary; not a regulator source].
- Australia: ACMA LIPD class licence for 915-928 MHz; one source says 1 W EIRP, 20 hopping channels minimum; one blog table says 36 dBm EIRP, which conflicts [SNIP, secondary]. Meshtastic's ANZ region uses 30 dBm [P: config table above].
- UK: Ofcom IR 2030 reportedly mirrors EU 868 MHz limits [SNIP]; no UK 915 or 865-867 figure found.
- India: 865-867 MHz; Sigfox-compliance table cites the 2008 Gazette: 4 W ERP, 1 W transmit [SNIP: [Sigfox radio constraints](https://support.sigfox.com/docs/radio-constraints-for-international-certification)]; Meshtastic table lists 30 dBm and no duty cycle. Sources disagree on EIRP vs ERP.
- Encryption and amateur radio: Meshtastic docs say encryption is optional and is turned off in "Ham mode", where nodes sign packets instead; the FCC provision cited is 47 CFR 97.113(a)(4) (messages "encoded for the purpose of obscuring their meaning") [SNIP: [Meshtastic encryption comments](https://meshtastic.org/docs/about/overview/encryption/comments/) and BayMesh guide https://bayme.sh/docs/licensed-operations/; rule text itself not fetched]. A forum thread says the UK amateur licence also bars encryption [SNIP: forum, weak]. Meshtastic's amateur-band regions (ITU 144-148 MHz, 220-225, 420-450 MHz) are selectable only in licensed mode [P: config table]. Operating in licence-free bands (US 902-928 MHz, EU 868 MHz, UK 868 MHz) does not carry the amateur ban; this is the working position in forum posts, not a regulator statement I fetched.

### Worked duty-cycle numbers [calc]
Airtime allowed per hour at duty cycle d: 36 s (1%), 3.6 s (0.1%), 360 s (10%). At 255 B packets with the table above: Short Fast 17.7 / 176.6 / 1765 packets per hour at 0.1% / 1% / 10%; Medium Fast 5.6 / 56.1 / 561; Long Fast 1.7 / 16.7 / 167; Long Moderate (255 B) 0.5 / 4.5 / 45; Short Turbo 35 / 353 / 3531.

### Inferences
- In EU 868 MHz, one node on the 10% sub-band (869.4-869.65 MHz, which is 250 kHz wide) has 360 s/hour; Long Fast (250 kHz) at 255 B gives ~167 packets/hour; and Turbo presets (500 kHz) cannot fit this sub-band, consistent with Meshtastic disabling them for EU_868.
- A US node faces no duty cycle but a 400 ms dwell if certified as a hybrid system. 255 B at Long Fast (2.16 s) would break a 400 ms dwell limit if the regulation applies to that device; Meshtastic's US region applies 100% duty without a dwell limit in its table. How dwell is handled by firmware/certification was not verified.
- Because a PQ key transfer (tens of kilobytes) can take dozens of hours at 1% in EU, it should not be attempted over the radio at pairing time on 0.1% sub-bands.

### Gaps
- Current EN 300 220 text, current FCC 15.247 text, UK Ofcom IR 2030, Canadian RSS-247, ACMA LIPD and India Gazette were not fetched; the above is mostly search-result level. Do not cite them as primary.
- Legal text of 97.113 and the UK, Canadian and EU amateur rules on encryption not fetched; the position for each country is unverified (Canada and EU not found at all).

## 4. Reliability measured in real deployments

### Takeaway
No peer-reviewed measurement of multi-hop, multi-packet transfer delivery in Meshtastic or MeshCore was found. The few measurements show per-link PDR from 41% to 92% depending on setup, abrupt range cliffs, and congestion above ~65% channel utilisation in a large mesh. A designer must assume substantial loss and use FEC with at least 33% parity as a starting point.

### Cited Findings
- Zürich field test, Meshtastic range-test module, 10 nodes (one fixed sender, nine receivers moving), 868 MHz Long Fast: PDR 92.00%, max distance 1274 m, mean SNR -3.68 dB; 868 MHz Short Fast 58.57% (786 m); 433 MHz Long Fast 40.98% (576 m); 433 MHz Short Fast 51.06% (281 m). PDR drops abruptly to zero at max range. Hop counts, collision counts, channel utilisation and airtime were not reported; the text also says "approximately 85" for 868 Long Fast, contradicting the table's 92.00% [P: [arXiv 2509.22568v2](https://arxiv.org/html/2509.22568v2), Khamaisi et al., 2025-09-29].
- Guided-link lab study (see section 1) shows link failure within 2-4 dB of the limit, so loss is a cliff rather than a slope [P: [arXiv 2605.17063](https://arxiv.org/abs/2605.17063)].
- Wellington mesh: over 65% observed channel utilisation at busy sites on Long Fast with 150+ nodes; Short Fast described as "very reliable"; no loss figures [P, anecdotal: [Meshtastic blog](https://meshtastic.org/blog/why-your-mesh-should-switch-from-longfast/)].
- Meshtastic's own protocol caps: reliable broadcast 3 transmissions, DM 5, with implicit acks via rebroadcast [P: mesh-algo page].
- A personal-project simulation (MeshRoute, 2026, not peer reviewed) says half-duplex operation reduces managed flooding delivery to 0-87% across scenarios [SNIP: https://clemenssimon.github.io/MeshRoute/summary.html, not fetched].
- Campus deployment paper (arXiv 2605.20379) exists; its PDR figures were not read [SNIP].

### Inferences
- Design assumption (labelled as an assumption, not a measurement): plan on 10-30% per-packet loss on a single quiet link, higher with hops and congestion; plan for 40%+ in busy mesh; use the voicetastic project's recommended parity ratios (20% medium meshes, 33% long/lossy, 100% above 40% loss) as the practical starting point [S: voicetastic wiki]. No source ties these ratios to measured transfers across several hops.
- Each hop in managed flooding adds a retransmission that competes for the same channel; hop count effects are reported qualitatively only.

### Gaps
- No source gives packet loss versus hop count for Meshtastic or MeshCore; MeshCore delivery data not found (only path-length statistics).
- Collision rates and channel utilisation versus delivery ratio not found in a citable paper.

## 5. Sending large objects: FEC, fountain codes, transfer times

### Takeaway
LoRaWAN FUOTA (TS004) uses an LDPC-style fixed-redundancy FEC for multicast, Reticulum Resources and Meshtastic have no FEC (retransmission only), and community Meshtastic chunk protocols add Reed-Solomon-like parity of 10-33%. Measured end-to-end times for 1 KB, 10 KB and 300 KB over LoRa were not found, so I give recomputed airtime lower bounds.

### Cited Findings
- LoRaWAN Fragmented Data Block Transport (TS004): the block is split into equal-length fragments; the sender adds redundancy so devices can rebuild the block despite lost fragments; devices continue to listen for recovery fragments; the TS004 scheme sends a predefined amount of redundancy (not rateless), so some devices may not recover; designed for blocks of a few hundred kilobytes [SNIP: [LoRa Alliance TS004 listing](https://resources.lora-alliance.org/document/lorawan-fragmented-data-block-transport-specification-v1-0-0), [Dragino FUOTA](https://www.learn.dragino.com/lorawan/fuota/fuota.html), search summary; spec text not fetched].
- RaptorQ and LT libraries found: nanorq (C, RFC 6330 RaptorQ, MIT, 66 stars, pushed 2026-11-14) [P: `gh api repos/sleepybishop/nanorq`]; libRaptorQ (C++11 header-only, needs Eigen, LGPL-3.0 per a mirror listing) [SNIP]; Rust `raptorq` crate (Apache-2.0) [SNIP]; Librecast LCRQ (C, RFC 6330, Linux/BSD focus) [SNIP]. None was shown to run on ESP32; nanorq is described as multi-gigabit desktop-class [SNIP]. Plain LT (XOR) is simpler to port [SNIP, a general remark, not a library].
- UR (Uniform Resources, BCR-2020-005) uses Luby transform fountain codes over CBOR/Bytewords for animated QR; reference code includes bc-ur (C++; `gh api`: 18 stars, last push 2023-09-05, licence NOASSERTION), URKit (Swift), Rust and TypeScript ports [SNIP: [Blockchain Commons](https://developer.blockchaincommons.com/animated-qrs/)].
- Reticulum Resources have no FEC; they use windowed selective retransmission, with RATE_FAST of 6250 B/s and RATE_VERY_SLOW of 250 B/s as the thresholds for window adaptation [P: Resource.py]. These are classification thresholds, not measured LoRa throughputs.

### Airtime lower bounds [calc]
200 B of application payload + 16 B Meshtastic header = 216 B PHY, 16-symbol preamble, no acks, no retransmission, no FEC overhead, single hop.

| Preset | 1 KB (6 pkts) | 10 KB (52 pkts) | 300 KB (1536 pkts) | Wall-clock at EU 1% for 300 KB | at EU 10% |
|---|---:|---:|---:|---:|---:|
| Short Fast | 1.1 s | 9.1 s | 4.5 min | 7.5 h | 0.75 h |
| Medium Fast | 3.4 s | 29.1 s | 14.3 min | 23.9 h | 2.4 h |
| Long Fast | 11.2 s | 97.2 s (1.6 min) | 47.9 min | 79.8 h | 8.0 h |
| MeshCore US (SF7/62.5k) | 4.2 s | 36.6 s | 18.0 min | 30.0 h | 3.0 h |

Add 33% parity and loss/retransmission overhead: multiply by about 1.33-1.5 for a quiet single hop, and by the hop count for flooded multi-hop (each hop retransmits). For 1 KB over Long Fast with 33% parity: 8 packets, about 15 s of airtime; ~1 hour of EU 1% budget cost is 0.31 h wall-clock at 100% efficiency [calc].

### Inferences
- A 300 KB object (for example a full post-quantum key set from a large scheme such as classic McEliece) is infeasible over Long Fast in the EU (about 80 h at 1%) and only barely acceptable at Short Fast on 10% (45 min). It must move out of band.
- 10 KB over Long Fast is about 1.6 min of airtime, or 2.7 h wall-clock at 1% EU duty; feasible on the 10% sub-band (about 16 min of budget) but not on 0.1% sub-bands (about 27 h).

### Gaps
- No measured end-to-end times found for 1 KB / 10 KB / 300 KB over LoRa with Meshtastic, MeshCore or Reticulum Resources; all times above are recomputed lower bounds.
- TS004 FEC parameters (code definition, overhead ratios) not read; no microcontroller benchmarks for RaptorQ/LT found.

## 6. Out-of-band channels at pairing time, and newer Semtech radios

### Takeaway
BLE (about 100 KB/s on ESP32-S3 2M PHY in the best forum report, about 1 Mbit/s on nRF52840 2M PHY with DLE) and USB or SD card carry 300 KB in seconds. QR codes cap at about 2.9 KB per symbol, so animated/fountain QR or BLE is needed above a few KB. Newer Semtech parts raise data rate but not range, and 2.4 GHz brings its own limits.

### Cited Findings
- QR capacity, version 40 (177x177 modules), byte mode: 2953 B (L, ~7% recovery), 2331 B (M, ~15%), 1663 B (Q, ~25%), 1273 B (H, ~30%) [S: Thonky, LeadTools agree per search] — [Thonky character capacities](https://www.thonky.com/qr-code-tutorial/character-capacities) (not fetched; SNIP).
- Animated/fountain QR: UR spec BCR-2020-005 v2.1.0 (2023-08-21), LT fountain codes over CBOR + Bytewords, each fragment one frame [SNIP: Blockchain Commons pages].
- BLE throughput: Espressif FAQ says ESP BLE between ESP32 boards reaches ~700 kbit/s (~90 KB/s) at 1M PHY and ~1.4 Mbit/s (~170 KB/s) at 2M PHY, not S3-specific; one forum user measured 102.5 KB/s on 2M PHY with logging disabled, another 46 KB/s with the stock demo on ESP32-S3, IDF 5.0.2 [SNIP: [Espressif FAQ](https://docs.espressif.com/projects/esp-faq/en/latest/software-framework/bt/ble.html), esp32.com thread].
- nRF52840: Nordic's demo ceiling about 1365 kbit/s for 2M PHY; independent test with DLE (251 B) measured 1317 kbit/s at 400 ms interval and 1047 kbit/s at 7.5 ms interval, both 2M PHY [SNIP: [Nordic throughput blog](https://devzone.nordicsemi.com/blogs/1078/throughput-and-long-range-demo/), [EngeniusTech](https://www.engeniustech.com/bluetooth-low-energy-5-0-throughput-testing/)].
- Semtech LR2021 (LoRa Plus): FLRC up to 2.6 Mbit/s in sub-GHz and 2.4 GHz; LoRa up to 125 kbit/s sub-GHz and about 203 kbit/s at 2.4 GHz (preliminary datasheet); FLRC 250 kbit/s sensitivity about -103 dBm at 2.4 GHz and about -111 dBm sub-GHz at 260 kbit/s per a vendor comparison table [SNIP, vendor/distributor: [Semtech blog](https://blog.semtech.com/fast-long-range-communication-semtech-lr2021-enables-high-speed-image-transfer-without-compromise), [NiceRF comparison](https://www.nicerf.com/news/lr2021-vs-sx1262-vs-lr1121.html)]. SX1280 is 2.4 GHz LoRa/FLRC; the LR1121 lacks FLRC [SNIP]. Meshtastic lists LORA_24 2400-2483.5 MHz at 10 dBm with no duty cycle [P: config table]. Regulatory limits for FLRC at 2.4 GHz (EN 300 328, FCC 15.247) not found.

### Inferences (recommendation basis)
- Moving a key by BLE is fast but exposes the key to the radio environment; the pairing handshake should run an authenticated key exchange over BLE with a QR or short authentication string. USB serial and SD card avoid all radio exposure.
- A sub-2.9 KB payload can be a single high-ECC QR; 10 KB needs 4-6 low-ECC symbols or a UR animation; 300 KB needs roughly 100+ symbols or an animation, which is slow to scan (see gaps).

### Gaps
- Wi-Fi throughput on ESP32-S3, USB serial throughput, SD card interface, NFC capacity and speed, animated-QR measured scan rates not researched with sources.
- BLE benchmarks are forum and vendor-lab figures, not one controlled comparison; no measurement for S3 + nRF52840 in the same test.

## 7. Hardware: boards, ESP32-S3 security, secure elements

### Takeaway
Only the Heltec V4 was documented. The ESP32-S3 has flash encryption, secure boot v2, eFuse key storage, HMAC and Digital Signature peripherals, but has no glitch detector, and Espressif's own June 2026 advisory (AR2026-005) shows AES key recovery by voltage fault injection with physical access. Post-quantum secure elements exist only as samples (SEALSQ QS7001); TROPIC01 is in production but PQ support was not confirmed.

### Cited Findings
- Heltec WiFi LoRa 32 V4: ESP32-S3R2 (2 MB PSRAM), 16 MB external flash, SX1262, 28 +/-1 dBm maximum TX, listed price range about $26-30 USD standard (EUR 24.95 at one shop, NZD 89, CAD 59 at others) [S/vendor-reported: [CNX Software, 2025-11-27](https://www.cnx-software.com/2025/11/27/heltec-wifi-lora-32-v4-an-esp32-s3-off-grid-lora-meshtastic-communicator-with-solar-input-gnss-and-28dbm-tx-power/), retailer pages; not fetched]. V3: ESP32-S3FN8 with 8 MB integrated flash [SNIP]. MeshCore FAQ lists Heltec V4 10 dBm/22 dBm and Station G2 19 dBm (US915) as examples [P: MeshCore FAQ].
- ESP32-S3 security features [SNIP: [Espressif security features](https://docs.espressif.com/projects/esp-product-security/en/latest/security-features.html)]: Secure Boot V2 (up to 3 signature blocks); flash encryption (firmware flashed plaintext then encrypted in place on first boot); Digital Signature peripheral (RSA signing with the HMAC peripheral, key not accessible to software); keys in eFuse; JTAG soft-disable and UART download disabling via eFuse or HMAC.
- Published attacks: (a) AR2026-005, issued 2026-06-10: general-purpose AES accelerator of the ESP32-S3, AES-128 key recovery via differential fault analysis with an external crowbar glitch on the CPU core supply rail, requiring physical access, board modification (removing the CPU rail bypass capacitor), FPGA glitcher and power side-channel timing; distinct from the XTS-AES used for flash encryption; the advisory does not claim recovery of flash-encryption, HMAC or DS keys; "no complete fix"; mitigations: tamper-resistant enclosure, short-lived keys, unique per-device keys, flash encryption plus secure boot together, newer SoCs with a glitch detector for high-risk models; overall impact rated "low"; no CVE; the ESP32-S3 has no hardware glitch detector [P: [Espressif AR2026-005](https://documentation.espressif.com/AR2026-005_Security_Advisory_Concerning_AES_Key_Recovery_Using_Voltage_Fault_Injection_on%20ESP32-S3_EN.html)]. (b) CVE-2019-17391: eFuse read-protected key extraction by fault injection on the original ESP32 (LimitedResults, 2019); Espressif said ESP32-D0WD-V3 is not affected [SNIP: [NVD](https://nvd.nist.gov/vuln/detail/CVE-2019-17391), Espressif advisory]; this is the older chip, not the S3.
- TROPIC01 (Tropic Square): full production and global availability announced October 2025, used in Trezor Safe 7; sample about EUR 5, USB devkit about EUR 50 per third-party listing; no post-quantum feature found in the results [SNIP: [Tropic Square press release](https://www.tropicsquare.com/news-and-events/tropic01-the-future-proof-secure-element-now-in-full-production-and-available-worldwide)].
- SEALSQ QS7001: V1 production samples March 2026, supports ML-KEM-1024 and ML-DSA-87 plus RSA/ECC/AES/SHA; passed SERMA fault-injection and side-channel testing (April 2026 update); V2 production samples targeted October 2026 (not confirmed met); a release claiming volume production conflicts with the roadmap, so unverified; VaultIC409 built on the same platform announced 2026-10-12, Common Criteria EAL5+ in progress [SNIP, vendor-reported: [SEALSQ roadmap](https://www.sealsq.com/investors/news-releases/sealsq-announces-comprehensive-2026-certification-roadmap-for-qs7001-secure-element-and-qvault-tpm-product-lines)].

### Inferences
- On an ESP32-S3, treat device-resident long-term keys as protected against casual flash dumping (flash encryption and secure boot v2) but not against a funded attacker with physical access (no glitch detector, AES key recovery shown).
- A PQ-capable secure element is not yet a purchasable design input; plan a software ML-KEM/ML-DSA implementation first.

### Gaps
- Not obtained: T-Deck, T-Beam, RAK4631, Seeed XIAO and Wio Tracker, Station G2 specifications and prices; Microchip, NXP, Infineon, STMicro secure-element offerings; hardware RNG entropy conditions (Espressif documents that RF must be enabled for true randomness; not fetched); eFuse HMAC/DS attack literature beyond the two above; TROPIC01 algorithm list and price from the vendor.

## 8. Energy

### Takeaway
At 22 dBm the SX1262 draws about 118 mA (typical, third-party), so one 255 B packet costs about 254 mC at Long Fast versus 24 mC at Short Fast; ESP32-S3 and nRF52840 compute currents were not obtained.

### Cited Findings
- SX1262: 118 mA at +22 dBm (868/915 MHz, typical operating point, not a maximum) and 4.2 mA RX (FSK 4.8 kb/s, DC-DC) in a third-party application guide; Semtech product text gives 4.6 mA low RX current; the datasheet note says figures are given for DC-DC regulation [SNIP, secondary: [flux.ai SX1262 guide](https://www.flux.ai/jecstronic/sx1262imltrt~l3n/files), [Semtech SX1262 page](https://www.semtech.com/products/wireless-rf/lora-connect/sx1262)]. A module datasheet (LPRS eRIC SX1262) also lists 118 mA at +22 dBm, a module figure [SNIP].
- Espressif datasheet gives the ESP32-S3 current tables (RF active mode, other modes), but the fetch redirected and was not completed [https://documentation.espressif.com/esp32-s3_datasheet_en.pdf].

### Worked energy [calc, 118 mA assumed constant, supply voltage not stated in source]
Charge per 255 B packet: Long Fast 0.118 A x 2.1565 s = 254.5 mC (about 1.0 mC per byte); Short Fast 0.118 x 0.2039 = 24.1 mC (about 0.094 mC per byte). For a 3.3 V supply, multiply by 3.3 for millijoules (not source-given). Transmitting 300 KB at Long Fast would take 1536 packets, about 391 C, i.e. about 109 mAh at the 118 mA figure [calc].

### Gaps
- ESP32-S3 active current while computing (e.g. ML-KEM), nRF52840 CPU and TX current, and measured SX1262 TX current at 10/14/17/20 dBm not obtained.

## 9. Budget sheet (one page)

**Per-packet bytes** [P unless noted]

| Stack | Link header | Max app payload | Notes |
|---|---|---|---|
| LoRa PHY | explicit header (PHY) | 255 B total frame | Semtech limit via Meshtastic source |
| Meshtastic | 16 B | 233 B (Data payload field); 6 B slack to 255 B; minus 12 B PKC/AEAD overhead where applied = about 221 B [calc, unconfirmed whether the overhead is inside the 233] | hop_limit default 3, max 7 |
| MeshCore | 1 + (4 opt.) + 1 + path (up to 64) | 184 B (before MAC, 2 B in v1) | hop limit 64, 3 retries |
| Reticulum | 2 + 16/32 + 1 | 465 B (500 B MTU), IFAC up to 64 B | link setup 297 B, 128 hops |
| LoRaWAN EU868 | 13 B | 51 B (SF12) to 222 B (SF7-SF8) | fair use 30 s/day (TTN policy) |

**Airtime per 255 B packet [calc]:** Short Turbo 0.10 s; Short Fast 0.20 s; Short Slow 0.36 s; Medium Fast 0.64 s; Medium Slow 1.18 s; Long Turbo 1.66 s; Long Fast 2.16 s; Long Moderate 7.93 s; MeshCore US SF7/62.5k 0.82 s. Per 100 B: 0.05 / 0.09 / 0.16 / 0.29 / 0.55 / 0.74 / 1.01 / 3.48 / 0.37 s. 16-symbol preamble assumed.

**Packets per hour per node, 255 B [calc, duty-cycle rows from sub-band limits above]**

| Preset | EU 0.1% (3.6 s/h) | EU 1% (36 s/h) | EU 10% (360 s/h) | US (no duty cycle; 400 ms dwell if hybrid-certified) |
|---|---:|---:|---:|---|
| Short Fast | 17 | 176 | 1765 | dwell 400 ms met (0.20 s) |
| Medium Fast | 5 | 56 | 561 | dwell 400 ms exceeded (0.64 s) |
| Long Fast | 1 | 16 | 166 | dwell 400 ms exceeded (2.16 s) |
| Long Moderate | 0 | 4 | 45 | dwell 400 ms exceeded (7.9 s) |
| Short Turbo (500 kHz) | 35 | 353 | 3531 | not available in EU_868 |

(US dwell column: whether dwell limits bind on a given product depends on its FCC certification path; unverified for Meshtastic devices.)

**Assumed loss rate:** no measured multi-hop, multi-packet loss exists in the sources. Design assumption: 20% per packet on a single quiet link, 40% in a busy mesh [assumption, anchored to single-link PDR of 41-92% in Zürich (arXiv 2509.22568) and voicetastic's parity guidance of 33% for lossy and 100% above 40% loss]. Treat as planning values only.

**Energy:** 118 mA at 22 dBm [S]: 254 mC per 255 B packet at Long Fast, 24 mC at Short Fast [calc].

## 10. Recommended out-of-band channel for moving a key at pairing time

| Key size | Recommendation | Basis |
|---|---|---|
| 1 KB | One or two QR codes (low ECC, binary mode, fits well under the 2953 B version-40 limit; a dense version-40 L code is hard to scan, so 2-3 codes of 400-500 B are easier), or BLE; fallback: LoRa at Short Fast / Medium Fast with FEC, about 15 s airtime at Long Fast | QR capacity [SNIP], airtime table [calc]; LoRa also fits in the EU 1% budget (0.31 h at 100% efficiency at Long Fast) |
| 10 KB | BLE (about 100 KB/s on ESP32-S3 2M PHY best report; seconds), or USB serial/SD card for fixed devices; animated UR QR as a no-radio alternative (4-6 full symbols or a fountain animation) | BLE figures [SNIP]; LoRa not recommended (1.6 min airtime at Long Fast, 2.7 h at EU 1% wall-clock) |
| 300 KB | USB serial or SD card first; BLE second (about 3 s at 100 KB/s, but exposes the transfer to the radio environment, so authenticate the channel); never LoRa (47.9 min airtime at Long Fast, about 80 h at EU 1%); animated QR is impractical (hundreds of frames) | [calc] and BLE/QR sources above |

The BLE and USB figures rest on unverified secondary sources; Wi-Fi, USB and SD speeds were not researched.

## 11. Could not verify

- Semtech datasheet/AN1200.13 text (formula taken from Semtech's driver code instead) and the sensitivity table per SF/BW.
- Meshtastic preamble length (16 symbols inferred from a 354 ms match), CRC setting, LDRO setting for Long Moderate, and the Data protobuf wrapper overhead.
- Whether Meshtastic's 12-byte PKC overhead applies to both channel and direct-message packets.
- Current ETSI EN 300 220, FCC 15.247 and Ofcom/ISED/ACMA/India rule text; encryption rules for amateur bands in Canada, EU and UK; regulatory limits for 2.4 GHz FLRC.
- Any measured multi-hop, multi-packet loss in Meshtastic or MeshCore; measured 1 KB / 10 KB / 300 KB transfer times over LoRa.
- ESP32-S3 and nRF52840 compute current; SX1262 TX current at other power levels from Semtech's own table.
- Specs and prices for T-Deck, T-Beam, RAK4631, Seeed XIAO/Wio Tracker, Station G2; Microchip, NXP, Infineon, ST secure elements; TROPIC01 PQ support; QS7001 volume availability and price.
- ESP32-S3 RNG entropy conditions; Wi-Fi, USB, SD, NFC throughput.
- Microcontroller-class RaptorQ/LT library with a verified licence and footprint (nanorq is MIT but size and MCU suitability unverified).

## Sources and access status

Fetched (read in full or by targeted prompt): Meshtastic radio-settings, mesh-algo, LoRa config docs, mesh.proto (first 100 000 characters of 110 125), RadioInterface.h, blog "why your mesh should switch"; voicetastic wiki (raw); MeshCore packet_format.md and faq.md; Reticulum manual (understanding) and Resource.py; Lora-net/sx126x_driver sx126x.c; TTN airtime calculator, TTN EU868 page, TTN battery-life article (no table); arXiv 2509.22568v2 (HTML), arXiv 2605.17063 (abstract); Espressif AR2026-005; RAK appendix (no airtime table). Failed/blocked: semtech.com DS_SX1261-2 PDF (301 to a landing page), farnell.com datasheet (timeout), Semtech developer forum (connection refused), TTN docs airtime-calculations page (404), Espressif datasheet (redirect, not completed because the fetch budget was spent).

Seen only as search-result summaries (SNIP): FCC 15.247, ETSI/CEPT annex, TS004 FUOTA, QR capacity, BLE throughput, LR2021, TROPIC01, SEALSQ QS7001, amateur encryption discussions, regional rules for AU/CA/IN/UK, Heltec V4 specs and prices, SX1262 current, nanorq/libRaptorQ/LCRQ, MeshRoute, MeshCore live-data page, Meshtastic encryption pages.

GitHub facts (`gh api`, read-only, 2026-11-17): meshtastic/firmware GPL-3.0, 8598 stars, pushed 2026-11-17, not archived; meshcore-dev/MeshCore MIT, 4084, 2026-11-16; markqvist/Reticulum licence NOASSERTION, 7736, 2026-11-17; meshtastic/protobufs GPL-3.0, 182, 2026-11-17; BlockchainCommons/bc-ur NOASSERTION, 18, 2023-09-05; sleepybishop/nanorq MIT, 66, 2026-11-14; Lora-net/sx126x_driver BSD-3-Clause-Clear, 193, 2025-10-15; none archived.
