//! The generic combiner of specification §4.2.
//!
//! `IKM` is the length-prefixed concatenation in that section. The salt is 32
//! zero bytes. The label is HKDF info and is also inside `IKM`.

use alloc::vec::Vec;
use cairn_primitives::{hkdf_expand_sha256, hkdf_extract_sha256, SecretBytes};
use zeroize::{Zeroize, Zeroizing};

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
    // The whole IKM in one buffer of its final size: a buffer that grew would
    // give back each smaller one with the secrets already pushed (M7FR-2,
    // line 612 and R10). Wiped on every path, its full capacity included.
    let mut ikm = Zeroizing::new(Vec::with_capacity(ikm_len(
        label, fp_i, fp_r, th, ctx, components,
    )?));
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
    drop(ikm);
    let mut out = [0u8; 32];
    if hkdf_expand_sha256(&prk, label.as_bytes(), &mut out).is_err() {
        out.zeroize();
        return Err(CoreError::Prim(cairn_primitives::PrimError::OutputTooLong));
    }
    let secret = SecretBytes::new(out);
    out.zeroize();
    Ok(secret)
}

/// The length of the IKM `combine` builds from these fields.
fn ikm_len(
    label: &str,
    fp_i: &Fingerprint,
    fp_r: &Fingerprint,
    th: &[u8; 32],
    ctx: &[u8],
    components: &[Component<'_>],
) -> Result<usize, CoreError> {
    let too_long = || CoreError::Prim(cairn_primitives::PrimError::InvalidLength);
    let lp = |bytes: &[u8]| bytes.len().checked_add(4).ok_or_else(too_long);
    // The suite byte and the component count.
    let mut len: usize = 2;
    for field in [label.as_bytes(), fp_i, fp_r, th, ctx] {
        len = len.checked_add(lp(field)?).ok_or_else(too_long)?;
    }
    for component in components {
        for field in [
            component.name.as_bytes(),
            component.ss,
            component.ct,
            component.pk,
        ] {
            len = len.checked_add(lp(field)?).ok_or_else(too_long)?;
        }
    }
    Ok(len)
}

fn push_lp(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), CoreError> {
    let len = u32::try_from(bytes.len())
        .map_err(|_| CoreError::Prim(cairn_primitives::PrimError::InvalidLength))?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}
