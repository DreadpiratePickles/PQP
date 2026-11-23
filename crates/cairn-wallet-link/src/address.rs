//! Segwit version 0 addresses (BIP-173 Bech32), for the signer's screen.
//!
//! Source, copied, not typed from memory: BIP-173,
//! <https://raw.githubusercontent.com/bitcoin/bips/fdcd8024595bc1e97db73883e716dbb91627c371/bip-0173.mediawiki>,
//! SHA-256 `b19eab06b264bbd15ad7f7d640fa34de8f4a8809fba8a6ecc3e165545b27a543`
//! (fetched 2026-11-23): the character table, `bech32_polymod` with its `GEN`
//! constants, `bech32_hrp_expand`, `bech32_create_checksum`, the separator
//! "1", the human-readable parts "bc" and "tb", and the segwit address rules.
//! Only version 0 programs of 20 bytes (P2WPKH) and 32 bytes (P2WSH) are
//! rendered: version 1 and above use Bech32m (BIP-350), which v1 does not
//! build, so such outputs are refused by the signer.

use alloc::string::String;
use alloc::vec::Vec;

/// BIP-173 character table, values 0 to 31.
const CHARSET: &[u8; 32] = b"qpzry9x8gf2tvdw0s3jn54khce6mua7l";

/// BIP-173 `bech32_polymod` generator.
const GEN: [u32; 5] = [0x3b6a57b2, 0x26508e6d, 0x1ea119fa, 0x3d4233dd, 0x2a1462b3];

/// Which human-readable part the screen uses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Network {
    /// BIP-173: "tb" for testnet. The only network v1 renders: the signer is
    /// for test keys, and its screen marks every address as a test address.
    Testnet,
}

impl Network {
    #[must_use]
    pub fn hrp(self) -> &'static str {
        match self {
            Network::Testnet => "tb",
        }
    }
}

fn polymod(values: &[u8]) -> u32 {
    let mut chk: u32 = 1;
    for v in values {
        let b = chk >> 25;
        chk = ((chk & 0x1ff_ffff) << 5) ^ u32::from(*v);
        for (i, g) in GEN.iter().enumerate() {
            if (b >> i) & 1 == 1 {
                chk ^= g;
            }
        }
    }
    chk
}

fn hrp_expand(hrp: &str) -> Vec<u8> {
    let mut out: Vec<u8> = hrp.bytes().map(|c| c >> 5).collect();
    out.push(0);
    out.extend(hrp.bytes().map(|c| c & 31));
    out
}

fn create_checksum(hrp: &str, data: &[u8]) -> [u8; 6] {
    let mut values = hrp_expand(hrp);
    values.extend_from_slice(data);
    values.extend_from_slice(&[0; 6]);
    let pm = polymod(&values) ^ 1;
    let mut out = [0u8; 6];
    for (i, o) in out.iter_mut().enumerate() {
        *o = ((pm >> (5 * (5 - i))) & 31) as u8;
    }
    out
}

/// 8-bit groups to 5-bit groups, most significant bit first, zero padded.
fn to_base32(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for b in bytes {
        acc = (acc << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(((acc >> bits) & 31) as u8);
        }
    }
    if bits > 0 {
        out.push(((acc << (5 - bits)) & 31) as u8);
    }
    out
}

/// The address of a segwit version 0 `script_pubkey` (`0x00 0x14 <20>` or
/// `0x00 0x20 <32>`), or `None` for any other script.
#[must_use]
pub fn segwit_v0_address(network: Network, script_pubkey: &[u8]) -> Option<String> {
    segwit_v0_address_hrp(network.hrp(), script_pubkey)
}

/// Same as [`segwit_v0_address`] with an explicit human-readable part, for
/// the BIP-173 test vectors (which include "bc"). Not used by the signer.
#[doc(hidden)]
#[must_use]
pub fn segwit_v0_address_hrp(hrp: &str, script_pubkey: &[u8]) -> Option<String> {
    let program = match script_pubkey {
        [0x00, 0x14, rest @ ..] if rest.len() == 20 => rest,
        [0x00, 0x20, rest @ ..] if rest.len() == 32 => rest,
        _ => return None,
    };
    let mut data = alloc::vec![0u8]; // witness version 0
    data.extend(to_base32(program));
    let checksum = create_checksum(hrp, &data);
    let mut s = String::new();
    s.push_str(hrp);
    s.push('1');
    for v in data.iter().chain(checksum.iter()) {
        s.push(char::from(CHARSET[usize::from(*v & 31)]));
    }
    Some(s)
}
