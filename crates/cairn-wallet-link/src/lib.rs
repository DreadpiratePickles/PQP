#![no_std]
#![forbid(unsafe_code)]
//! The wallet link's core (slice S7a): application messages between a wallet
//! and an air-gapped signer, carried over a Cairn session.
//!
//! **Unreviewed and unaudited.** No human cryptographer has reviewed this
//! crate or the Cairn specification under it (gate G3). It is for regtest and
//! test keys only and must not hold or move real funds.
//!
//! - [`protocol`]: the messages and their strict, versioned codec.
//! - [`ferry`]: pieces a message into bodies that fit one Cairn frame,
//!   reassembles, dedups, acks and retransmits, with bounded memory.
//! - [`psbt`]: a minimal BIP-174 parser and validator, and the BIP-143
//!   digest for P2WPKH.
//! - [`address`]: BIP-173 addresses for the signer's screen.
//! - [`signer`]: the signing device's state machine.
//! - [`adapters::node`]: drives a ferry over a `cairn-core` node. QR, USB and
//!   BLE adapters (slice S7b) drive the same carrier-agnostic ferry.

extern crate alloc;

pub mod address;
pub mod ferry;
pub mod protocol;
pub mod psbt;
pub mod signer;

pub mod adapters {
    //! Carrier adapters. Each one moves ferry bodies over one carrier.
    pub mod node;
}
