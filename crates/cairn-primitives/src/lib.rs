#![no_std]
#![forbid(unsafe_code)]
//! Fail-closed wrappers over vetted cryptographic libraries.
//!
//! This crate implements no primitive. It wraps maintained libraries behind a
//! small interface in which every failure returns a [`PrimError`] and delivers
//! no output, and it proves each wrapper against published known-answer
//! vectors (see `tests/vectors/SOURCE.md`). All randomness enters through the
//! [`Entropy`] trait; the crate has no operating-system random source, so it
//! builds for bare-metal targets.

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod aead;
mod entropy;
mod error;
#[cfg(feature = "pairing-frodo")]
pub mod frodo1344;
pub mod hash;
mod kdf;
pub mod mlkem1024;
pub mod mlkem768;
pub mod mlkem768_inc;
mod mlkem_impl;
mod secret;
pub mod sig;
pub mod x25519;
pub mod xwing;

pub use entropy::{CheckedEntropy, Entropy};
pub use error::PrimError;
pub use kdf::{
    hkdf_expand_sha256, hkdf_extract_sha256, hkdf_sha256, hmac_sha256, hmac_sha256_verify,
};
pub use secret::SecretBytes;
