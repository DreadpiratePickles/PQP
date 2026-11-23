#![forbid(unsafe_code)]
//! Desktop demo of the wallet link over animated QR (slice S7b). Host only:
//! `std` is allowed here, as in `cairn-sim` (ruling in `decisions.md`).
//!
//! **TEST KEYS ONLY. Unreviewed, unaudited, not for real funds.** Every key,
//! the UTXO and the session are fixed test values; the pairing is simulated
//! with test phones.
//!
//! - [`pairing`]: the simulated pairing of a wallet node and a signer node.
//! - [`keys`]: the labelled test key, test UTXO and the PSBT built from them.
//! - [`carry`]: Cairn frames as UR lines, and terminal QR codes.
//! - [`io`]: file and argument helpers.
//! - [`apps`]: the wallet and signer halves the binaries and tests drive.

pub mod apps;
pub mod carry;
pub mod io;
pub mod keys;
pub mod pairing;

/// Printed at the top of both binaries.
pub const BANNER: &str = "TEST KEYS ONLY: unreviewed, unaudited, regtest-style test data, not for real funds.\n\
Every key here is a labelled test key (BIP-143 example key); the session comes from a simulated pairing with test phones.";
