#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
use alloc::vec::Vec;
use OQSNativeDomain::KeyEncapsulating;
use OQSNativeFrodoKEM::FrodoKEM;

pub fn decaps(ct: &[u8], sk: &[u8]) -> Result<Vec<u8>, OQSNativeEntities::OQSError> {
    let ss = FrodoKEM::frodoKEM1344SHAKE.decapsulate(ct, sk)?;
    Ok(ss.bytes().to_vec())
}
