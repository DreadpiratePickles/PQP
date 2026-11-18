use core::fmt;

/// Why a primitive refused to produce output. Variants carry no data, so an
/// error can never carry plaintext or key material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimError {
    /// The entropy source failed or produced output judged unsafe to use.
    Entropy,
    /// An input had a length the primitive does not accept.
    InvalidLength,
    /// A public key failed validation (malformed, or a low-order X25519 point).
    InvalidPublicKey,
    /// A secret (decapsulation) key failed its integrity check: the encapsulation key
    /// stored in it does not match its hash, or the key is otherwise malformed.
    InvalidSecretKey,
    /// An authentication tag or signature did not verify.
    AuthenticationFailed,
    /// More output was requested than the construction can produce.
    OutputTooLong,
}

impl fmt::Display for PrimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PrimError::Entropy => "entropy source failed or was rejected",
            PrimError::InvalidLength => "input has an invalid length",
            PrimError::InvalidPublicKey => "public key failed validation",
            PrimError::InvalidSecretKey => "secret key failed validation",
            PrimError::AuthenticationFailed => "authentication failed",
            PrimError::OutputTooLong => "requested output is too long",
        })
    }
}

impl core::error::Error for PrimError {}
