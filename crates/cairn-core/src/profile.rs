//! Carrier profiles of specification §12.
//!
//! The numbers are the table's. A conformance test reads that table and the
//! §10.5 allowances and compares them with these constants.

/// One carrier. `chunk_gap_ms` and `chunk_burst` are §12's pacing and burst.
/// Zero means this profile does not set them (Reticulum, the fast link).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Profile {
    pub name: &'static str,
    pub max_frame: usize,
    pub chunk_payload: usize,
    pub allowance_20: (u16, u16),
    pub allowance_40: (u16, u16),
    pub has_phy: bool,
    pub chunk_gap_ms: u32,
    pub chunk_burst: u8,
}

pub const MESHTASTIC: Profile = Profile {
    name: "Meshtastic",
    max_frame: 233,
    chunk_payload: 206,
    allowance_20: (12, 11),
    allowance_40: (17, 17),
    has_phy: true,
    chunk_gap_ms: 900,
    chunk_burst: 4,
};

pub const MESHCORE: Profile = Profile {
    name: "MeshCore",
    max_frame: 182,
    chunk_payload: 155,
    allowance_20: (15, 15),
    allowance_40: (22, 22),
    has_phy: true,
    chunk_gap_ms: 900,
    chunk_burst: 4,
};

pub const RETICULUM: Profile = Profile {
    name: "Reticulum",
    max_frame: 465,
    chunk_payload: 249,
    allowance_20: (10, 10),
    allowance_40: (15, 15),
    has_phy: false,
    chunk_gap_ms: 0,
    chunk_burst: 0,
};

pub const FAST_LINK: Profile = Profile {
    name: "Fast link",
    max_frame: 65535,
    chunk_payload: 249,
    allowance_20: (10, 10),
    allowance_40: (15, 15),
    has_phy: false,
    chunk_gap_ms: 0,
    chunk_burst: 0,
};
