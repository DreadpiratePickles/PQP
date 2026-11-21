//! Every label in specification §3, copied from that registry.
//!
//! A conformance test checks this set against the frozen file. A label not in
//! the registry is not defined here.

pub const LABEL_FP_IDENTITY: &str = "cairn/v1/fp/identity";
pub const LABEL_FP_CARD: &str = "cairn/v1/fp/card";
pub const LABEL_CERT: &str = "cairn/v1/cert";
pub const LABEL_REVOKE: &str = "cairn/v1/revoke";
pub const LABEL_PAIR_RNG: &str = "cairn/v1/pair/rng";
pub const LABEL_PAIR_TRANSCRIPT: &str = "cairn/v1/pair/transcript";
pub const LABEL_PAIR_TH12: &str = "cairn/v1/pair/th12";
pub const LABEL_PAIR_ROOT: &str = "cairn/v1/pair/root";
pub const LABEL_PAIR_CONFIRM_I: &str = "cairn/v1/pair/confirm-i";
pub const LABEL_PAIR_CONFIRM_R: &str = "cairn/v1/pair/confirm-r";
pub const LABEL_PAIR_SAS_COMMIT: &str = "cairn/v1/pair/sas-commit";
pub const LABEL_PAIR_SAS: &str = "cairn/v1/pair/sas";
pub const LABEL_SESSION_CLASSICAL_ROOT: &str = "cairn/v1/session/classical-root";
pub const LABEL_SESSION_BRAID_INIT: &str = "cairn/v1/session/braid-init";
pub const LABEL_SESSION_CONFIRM_KEY: &str = "cairn/v1/session/confirm-key";
pub const LABEL_RATCHET_STEP: &str = "cairn/v1/ratchet/step";
pub const LABEL_RATCHET_ROOT: &str = "cairn/v1/ratchet/root";
pub const LABEL_CHAIN_I2R: &str = "cairn/v1/chain/i2r";
pub const LABEL_CHAIN_R2I: &str = "cairn/v1/chain/r2i";
pub const LABEL_CHAIN_NEXT: &str = "cairn/v1/chain/next";
pub const LABEL_MSG: &str = "cairn/v1/msg";
pub const LABEL_RESYNC_I2R: &str = "cairn/v1/resync/i2r";
pub const LABEL_RESYNC_R2I: &str = "cairn/v1/resync/r2i";
pub const LABEL_RESYNC_MSG: &str = "cairn/v1/resync/msg";
pub const LABEL_BRAID_INFO: &str = "cairn/v1/braid_mlkem768_hmac-sha256";
pub const LABEL_STORE_RECORD: &str = "cairn/v1/store/record";
pub const LABEL_STORE_NEXT: &str = "cairn/v1/store/next";
pub const LABEL_STORE_SLOT: &str = "cairn/v1/store/slot";
pub const LABEL_STORE_COLD: &str = "cairn/v1/store/cold";

/// The registry, in the order §3 lists it.
pub static ALL: &[&str] = &[
    LABEL_FP_IDENTITY,
    LABEL_FP_CARD,
    LABEL_CERT,
    LABEL_REVOKE,
    LABEL_PAIR_RNG,
    LABEL_PAIR_TRANSCRIPT,
    LABEL_PAIR_TH12,
    LABEL_PAIR_ROOT,
    LABEL_PAIR_CONFIRM_I,
    LABEL_PAIR_CONFIRM_R,
    LABEL_PAIR_SAS_COMMIT,
    LABEL_PAIR_SAS,
    LABEL_SESSION_CLASSICAL_ROOT,
    LABEL_SESSION_BRAID_INIT,
    LABEL_SESSION_CONFIRM_KEY,
    LABEL_RATCHET_STEP,
    LABEL_RATCHET_ROOT,
    LABEL_CHAIN_I2R,
    LABEL_CHAIN_R2I,
    LABEL_CHAIN_NEXT,
    LABEL_MSG,
    LABEL_RESYNC_I2R,
    LABEL_RESYNC_R2I,
    LABEL_RESYNC_MSG,
    LABEL_BRAID_INFO,
    LABEL_STORE_RECORD,
    LABEL_STORE_NEXT,
    LABEL_STORE_SLOT,
    LABEL_STORE_COLD,
];

pub fn all() -> &'static [&'static str] {
    ALL
}
