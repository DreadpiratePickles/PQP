//! The generic combiner of specification §4.2.
//!
//! `IKM` is the length-prefixed concatenation in that section. The salt is 32
//! zero bytes. The label is HKDF info and is also inside `IKM`.

use alloc::vec::Vec;
use cairn_primitives::{hkdf_expand_sha256, hkdf_extract_sha256, SecretBytes};
use zeroize::Zeroize;

use crate::error::CoreError;
use crate::Fingerprint;

/// One component: a name, its secret, and the ciphertext and public key (empty
/// when the component has none).
pub struct Component<'a> {
    pub name: &'a str,
    pub ss: &'a [u8],
    pub ct: &'a [u8],
    pub pk: &'a [u8],
}

/// `Combine` as §4.2 writes it. Rejects zero components, an empty secret, and a
/// field whose length does not fit in a `u32`.
pub fn combine(
    label: &str,
    suite: u8,
    fp_i: &Fingerprint,
    fp_r: &Fingerprint,
    th: &[u8; 32],
    ctx: &[u8],
    components: &[Component<'_>],
) -> Result<SecretBytes<32>, CoreError> {
    if components.is_empty()
        || components.len() > 255
        || components.iter().any(|component| component.ss.is_empty())
    {
        return Err(CoreError::Prim(cairn_primitives::PrimError::InvalidLength));
    }
    let mut ikm = Vec::new();
    push_lp(&mut ikm, label.as_bytes())?;
    ikm.push(suite);
    push_lp(&mut ikm, fp_i)?;
    push_lp(&mut ikm, fp_r)?;
    push_lp(&mut ikm, th)?;
    push_lp(&mut ikm, ctx)?;
    ikm.push(
        u8::try_from(components.len())
            .map_err(|_| CoreError::Prim(cairn_primitives::PrimError::InvalidLength))?,
    );
    for component in components {
        push_lp(&mut ikm, component.name.as_bytes())?;
        push_lp(&mut ikm, component.ss)?;
        push_lp(&mut ikm, component.ct)?;
        push_lp(&mut ikm, component.pk)?;
    }
    let prk = hkdf_extract_sha256(&[0u8; 32], &ikm);
    ikm.zeroize();
    let mut out = [0u8; 32];
    if hkdf_expand_sha256(&prk, label.as_bytes(), &mut out).is_err() {
        out.zeroize();
        return Err(CoreError::Prim(cairn_primitives::PrimError::OutputTooLong));
    }
    let secret = SecretBytes::new(out);
    out.zeroize();
    Ok(secret)
}

fn push_lp(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), CoreError> {
    let len = u32::try_from(bytes.len())
        .map_err(|_| CoreError::Prim(cairn_primitives::PrimError::InvalidLength))?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}
