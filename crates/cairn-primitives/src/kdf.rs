use crate::PrimError;
use hkdf::Hkdf;
use sha2::Sha512;
use zeroize::Zeroize;

/// HKDF (RFC 5869) with SHA-512: extract with `salt` and `ikm`, then expand
/// with `info` into all of `out`.
///
/// # Errors
/// [`PrimError::OutputTooLong`] when `out` is longer than 255 * 64 bytes; `out`
/// is then wiped, never partly filled.
pub fn hkdf_sha512(salt: &[u8], ikm: &[u8], info: &[u8], out: &mut [u8]) -> Result<(), PrimError> {
    let hk = Hkdf::<Sha512>::new(Some(salt), ikm);
    hk.expand(info, out).map_err(|_| {
        out.zeroize();
        PrimError::OutputTooLong
    })
}
