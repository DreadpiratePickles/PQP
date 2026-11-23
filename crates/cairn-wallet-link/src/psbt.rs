//! A minimal BIP-174 (PSBT version 0) parser and validator, the Bitcoin
//! transaction serialization it needs, and the BIP-143 digest for P2WPKH.
//!
//! Not a Bitcoin validator: it checks the PSBT's structure and the key and
//! value formats BIP-174 defines, and fails closed on the rest. Policy (what a
//! signer will sign) is [`crate::signer`]'s.
//!
//! Sources, copied, not typed from memory (each file's SHA-256 is of the bytes
//! fetched from that URL on 2026-11-23):
//! - BIP-174, <https://raw.githubusercontent.com/bitcoin/bips/fdcd8024595bc1e97db73883e716dbb91627c371/bip-0174.mediawiki>,
//!   SHA-256 `1c73b0d4afe3bf1805656968010261964a3657bf116aa371201dec6d0999047f`:
//!   the magic, the map grammar, every key type below, the version-0 rules,
//!   duplicate keys, the signer checks.
//! - BIP-143, <https://raw.githubusercontent.com/bitcoin/bips/fdcd8024595bc1e97db73883e716dbb91627c371/bip-0143.mediawiki>,
//!   SHA-256 `62bc71351563e68baeb12643c68355d217953ae9eb6a6e68b2b0323275b6beec`:
//!   the digest items 1 to 10, the P2WPKH scriptCode, hashPrevouts,
//!   hashSequence and hashOutputs for SIGHASH_ALL, `nHashType` 1 =
//!   SIGHASH_ALL, the compressed-key rule, and the witness serialization
//!   (marker `00`, flag `01`) shown in its Native P2WPKH example.
//! - Bitcoin wiki, Protocol documentation, <https://en.bitcoin.it/w/index.php?title=Protocol_documentation&action=raw>
//!   (the page BIP-174 links for compact size), SHA-256
//!   `8116cc8b93245e97b4908e46bd4ae6c8172ca1f62ffe7a5f51e749190d1119c4`:
//!   "Variable length integer" (compact size) and the `tx`, TxIn, OutPoint,
//!   TxOut and TxWitness layouts.

use alloc::vec::Vec;
use ripemd::Ripemd160;
use sha2::{Digest, Sha256};

/// BIP-174: `<magic> := 0x70 0x73 0x62 0x74 0xFF`.
pub const MAGIC: [u8; 5] = [0x70, 0x73, 0x62, 0x74, 0xFF];

// BIP-174 global types.
pub const PSBT_GLOBAL_UNSIGNED_TX: u64 = 0x00;
pub const PSBT_GLOBAL_XPUB: u64 = 0x01;
pub const PSBT_GLOBAL_VERSION: u64 = 0xFB;
pub const PSBT_GLOBAL_PROPRIETARY: u64 = 0xFC;
// BIP-174 per-input types.
pub const PSBT_IN_NON_WITNESS_UTXO: u64 = 0x00;
pub const PSBT_IN_WITNESS_UTXO: u64 = 0x01;
pub const PSBT_IN_PARTIAL_SIG: u64 = 0x02;
pub const PSBT_IN_SIGHASH_TYPE: u64 = 0x03;
pub const PSBT_IN_REDEEM_SCRIPT: u64 = 0x04;
pub const PSBT_IN_WITNESS_SCRIPT: u64 = 0x05;
pub const PSBT_IN_BIP32_DERIVATION: u64 = 0x06;
pub const PSBT_IN_FINAL_SCRIPTSIG: u64 = 0x07;
pub const PSBT_IN_FINAL_SCRIPTWITNESS: u64 = 0x08;
pub const PSBT_IN_RIPEMD160: u64 = 0x0a;
pub const PSBT_IN_SHA256: u64 = 0x0b;
pub const PSBT_IN_HASH160: u64 = 0x0c;
pub const PSBT_IN_HASH256: u64 = 0x0d;
pub const PSBT_IN_PROPRIETARY: u64 = 0xFC;
// BIP-174 per-output types.
pub const PSBT_OUT_REDEEM_SCRIPT: u64 = 0x00;
pub const PSBT_OUT_WITNESS_SCRIPT: u64 = 0x01;
pub const PSBT_OUT_BIP32_DERIVATION: u64 = 0x02;
pub const PSBT_OUT_PROPRIETARY: u64 = 0xFC;

/// The most satoshis any amount or sum may hold: Bitcoin Core
/// `src/consensus/amount.h`, `COIN{100'000'000}` and
/// `MAX_MONEY{21'000'000 * COIN}`, copied from
/// <https://raw.githubusercontent.com/bitcoin/bitcoin/19128e8b77553e4362fcbf3cb8f3f7dc5a2e4253/src/consensus/amount.h>,
/// SHA-256 `fbaf7f3186b066f911e74720117299e9b88132cf612a1b27dfe34ab55752a393`
/// (fetched 2026-11-23). An output above it is refused at parse, as Core's
/// `MoneyRange` would.
pub const MAX_MONEY: u64 = 21_000_000 * 100_000_000;

/// BIP-143 example: "nHashType of 1 (SIGHASH_ALL)".
pub const SIGHASH_ALL: u32 = 1;

/// BIP-32 serialized extended key length, as BIP-174 PSBT_GLOBAL_XPUB states
/// ("The 78 byte serialized extended public key").
const XPUB_LEN: usize = 78;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PsbtError {
    /// Not the BIP-174 magic.
    BadMagic,
    /// Input ended inside a field.
    Truncated,
    /// A compact size not minimally encoded, or above the platform's range.
    BadCompactSize,
    /// The same key twice in one map (BIP-174 "Handling Duplicated Keys").
    DuplicateKey,
    /// A key type this build does not know. BIP-174 asks signers to pass
    /// unknown pairs through; v1 refuses them (fail closed).
    UnknownKeyType,
    /// A key or value that does not match its type's format.
    BadKeyData,
    BadValue,
    /// PSBT_GLOBAL_VERSION other than 0.
    UnsupportedVersion,
    /// No PSBT_GLOBAL_UNSIGNED_TX (version 0 requires it).
    MissingUnsignedTx,
    /// The unsigned transaction has a scriptSig or witness serialization.
    UnsignedTxNotEmpty,
    /// A transaction that does not parse.
    BadTransaction,
    /// Bytes after the last output map.
    Trailing,
}

/// One compact size, minimally encoded.
fn compact(bytes: &[u8], at: &mut usize) -> Result<u64, PsbtError> {
    let first = *bytes.get(*at).ok_or(PsbtError::Truncated)?;
    *at += 1;
    let (len, min) = match first {
        0xFD => (2, 0xFD),
        0xFE => (4, 0x1_0000),
        0xFF => (8, 0x1_0000_0000),
        n => return Ok(u64::from(n)),
    };
    let raw = bytes.get(*at..*at + len).ok_or(PsbtError::Truncated)?;
    *at += len;
    let mut buf = [0u8; 8];
    buf[..len].copy_from_slice(raw);
    let value = u64::from_le_bytes(buf);
    if value < min {
        return Err(PsbtError::BadCompactSize);
    }
    Ok(value)
}

fn put_compact(out: &mut Vec<u8>, n: usize) {
    // `usize` fits in `u64` on every target this crate builds for.
    let n = n as u64;
    if n < 0xFD {
        out.push(n as u8);
    } else if n <= 0xFFFF {
        out.push(0xFD);
        out.extend_from_slice(&(n as u16).to_le_bytes());
    } else if n <= 0xFFFF_FFFF {
        out.push(0xFE);
        out.extend_from_slice(&(n as u32).to_le_bytes());
    } else {
        out.push(0xFF);
        out.extend_from_slice(&n.to_le_bytes());
    }
}

fn take<'a>(bytes: &'a [u8], at: &mut usize, len: u64) -> Result<&'a [u8], PsbtError> {
    let len = usize::try_from(len).map_err(|_| PsbtError::Truncated)?;
    let end = at.checked_add(len).ok_or(PsbtError::Truncated)?;
    let out = bytes.get(*at..end).ok_or(PsbtError::Truncated)?;
    *at = end;
    Ok(out)
}

fn le_u32(b: &[u8]) -> u32 {
    let mut a = [0u8; 4];
    a.copy_from_slice(&b[..4]);
    u32::from_le_bytes(a)
}

#[must_use]
pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

#[must_use]
pub fn sha256d(data: &[u8]) -> [u8; 32] {
    sha256(&sha256(data))
}

#[must_use]
pub fn hash160(data: &[u8]) -> [u8; 20] {
    Ripemd160::digest(sha256(data)).into()
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TxIn {
    /// The previous transaction's hash, in serialization order.
    pub prev_txid: [u8; 32],
    pub vout: u32,
    pub script_sig: Vec<u8>,
    pub sequence: u32,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TxOut {
    /// Satoshis. A negative value or one above [`MAX_MONEY`] is refused at
    /// parse.
    pub value: u64,
    pub script_pubkey: Vec<u8>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Tx {
    pub version: u32,
    pub inputs: Vec<TxIn>,
    pub outputs: Vec<TxOut>,
    pub lock_time: u32,
    /// The transaction was in witness serialization.
    pub had_witness: bool,
}

fn txout(bytes: &[u8], at: &mut usize) -> Result<TxOut, PsbtError> {
    let raw = take(bytes, at, 8)?;
    let mut v = [0u8; 8];
    v.copy_from_slice(raw);
    let value = i64::from_le_bytes(v);
    let value = u64::try_from(value).map_err(|_| PsbtError::BadTransaction)?;
    if value > MAX_MONEY {
        return Err(PsbtError::BadTransaction);
    }
    let len = compact(bytes, at)?;
    let script_pubkey = take(bytes, at, len)?.to_vec();
    Ok(TxOut {
        value,
        script_pubkey,
    })
}

impl Tx {
    /// Parse exactly all of `bytes`. With `allow_witness` false the witness
    /// serialization (marker `00`, flag `01` after the version) is refused.
    ///
    /// # Errors
    /// [`PsbtError::BadTransaction`] (or a compact size error) for anything
    /// that does not parse, and for trailing bytes.
    pub fn parse(bytes: &[u8], allow_witness: bool) -> Result<Tx, PsbtError> {
        Self::parse_inner(bytes, allow_witness).map_err(|e| match e {
            PsbtError::BadCompactSize | PsbtError::UnsignedTxNotEmpty => e,
            _ => PsbtError::BadTransaction,
        })
    }

    fn parse_inner(bytes: &[u8], allow_witness: bool) -> Result<Tx, PsbtError> {
        let mut at = 0usize;
        let version = le_u32(take(bytes, &mut at, 4)?);
        let had_witness = bytes.get(at) == Some(&0x00) && bytes.get(at + 1) == Some(&0x01);
        if had_witness {
            if !allow_witness {
                return Err(PsbtError::UnsignedTxNotEmpty);
            }
            at += 2;
        }
        let n_in = compact(bytes, &mut at)?;
        let mut inputs = Vec::new();
        for _ in 0..n_in {
            let mut prev_txid = [0u8; 32];
            prev_txid.copy_from_slice(take(bytes, &mut at, 32)?);
            let vout = le_u32(take(bytes, &mut at, 4)?);
            let len = compact(bytes, &mut at)?;
            let script_sig = take(bytes, &mut at, len)?.to_vec();
            let sequence = le_u32(take(bytes, &mut at, 4)?);
            inputs.push(TxIn {
                prev_txid,
                vout,
                script_sig,
                sequence,
            });
        }
        let n_out = compact(bytes, &mut at)?;
        let mut outputs = Vec::new();
        for _ in 0..n_out {
            outputs.push(txout(bytes, &mut at)?);
        }
        if had_witness {
            for _ in 0..inputs.len() {
                let items = compact(bytes, &mut at)?;
                for _ in 0..items {
                    let len = compact(bytes, &mut at)?;
                    take(bytes, &mut at, len)?;
                }
            }
        }
        let lock_time = le_u32(take(bytes, &mut at, 4)?);
        if at != bytes.len() {
            return Err(PsbtError::BadTransaction);
        }
        Ok(Tx {
            version,
            inputs,
            outputs,
            lock_time,
            had_witness,
        })
    }

    /// The non-witness serialization.
    #[must_use]
    pub fn serialize_legacy(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.version.to_le_bytes());
        put_compact(&mut out, self.inputs.len());
        for i in &self.inputs {
            out.extend_from_slice(&i.prev_txid);
            out.extend_from_slice(&i.vout.to_le_bytes());
            put_compact(&mut out, i.script_sig.len());
            out.extend_from_slice(&i.script_sig);
            out.extend_from_slice(&i.sequence.to_le_bytes());
        }
        put_compact(&mut out, self.outputs.len());
        for o in &self.outputs {
            serialize_txout(&mut out, o);
        }
        out.extend_from_slice(&self.lock_time.to_le_bytes());
        out
    }

    /// The txid (double SHA-256 of the non-witness serialization), in
    /// serialization order, as an input's `prev_txid` holds it.
    #[must_use]
    pub fn txid(&self) -> [u8; 32] {
        sha256d(&self.serialize_legacy())
    }
}

fn serialize_txout(out: &mut Vec<u8>, o: &TxOut) {
    out.extend_from_slice(&o.value.to_le_bytes());
    put_compact(out, o.script_pubkey.len());
    out.extend_from_slice(&o.script_pubkey);
}

/// One key-value pair: `key` is `<keytype> <keydata>` as serialized.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pair {
    pub key: Vec<u8>,
    pub key_type: u64,
    /// Offset of `<keydata>` in `key`.
    pub data_at: usize,
    pub value: Vec<u8>,
}

impl Pair {
    #[must_use]
    pub fn key_data(&self) -> &[u8] {
        self.key.get(self.data_at..).unwrap_or(&[])
    }
}

/// A parsed, structurally valid version-0 PSBT.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Psbt {
    pub tx: Tx,
    pub global: Vec<Pair>,
    pub inputs: Vec<Vec<Pair>>,
    pub outputs: Vec<Vec<Pair>>,
}

#[derive(Clone, Copy)]
enum Scope {
    Global,
    Input,
    Output,
}

fn read_map(bytes: &[u8], at: &mut usize) -> Result<Vec<Pair>, PsbtError> {
    let mut pairs: Vec<Pair> = Vec::new();
    loop {
        let key_len = compact(bytes, at)?;
        if key_len == 0 {
            return Ok(pairs);
        }
        let key = take(bytes, at, key_len)?;
        let mut k = 0usize;
        let key_type = compact(key, &mut k)?;
        let value_len = compact(bytes, at)?;
        let value = take(bytes, at, value_len)?;
        if pairs.iter().any(|p| p.key.as_slice() == key) {
            return Err(PsbtError::DuplicateKey);
        }
        pairs.push(Pair {
            key: key.to_vec(),
            key_type,
            data_at: k,
            value: value.to_vec(),
        });
    }
}

fn is_pubkey(data: &[u8]) -> bool {
    // BIP-143 "Restrictions on public key type": compressed keys are 33
    // bytes starting 0x02 or 0x03. An uncompressed key (65 bytes, 0x04) is
    // also a BIP-174 pubkey for non-witness inputs.
    match data.len() {
        33 => data[0] == 0x02 || data[0] == 0x03,
        65 => data[0] == 0x04,
        _ => false,
    }
}

/// `<4 byte fingerprint> <32-bit little endian uint path element>*`.
fn is_keypath(value: &[u8]) -> bool {
    value.len() >= 4 && value.len().is_multiple_of(4)
}

fn check_proprietary(data: &[u8]) -> Result<(), PsbtError> {
    // `<compact size uint identifier length> <bytes identifier> <compact
    // size uint subtype> <bytes subkeydata>`.
    let mut at = 0usize;
    let id_len = compact(data, &mut at).map_err(|_| PsbtError::BadKeyData)?;
    take(data, &mut at, id_len).map_err(|_| PsbtError::BadKeyData)?;
    compact(data, &mut at).map_err(|_| PsbtError::BadKeyData)?;
    Ok(())
}

fn check_witness_stack(value: &[u8]) -> Result<(), PsbtError> {
    let mut at = 0usize;
    let items = compact(value, &mut at).map_err(|_| PsbtError::BadValue)?;
    for _ in 0..items {
        let len = compact(value, &mut at).map_err(|_| PsbtError::BadValue)?;
        take(value, &mut at, len).map_err(|_| PsbtError::BadValue)?;
    }
    if at != value.len() {
        return Err(PsbtError::BadValue);
    }
    Ok(())
}

fn no_key_data(p: &Pair) -> Result<(), PsbtError> {
    if p.key_data().is_empty() {
        Ok(())
    } else {
        Err(PsbtError::BadKeyData)
    }
}

fn check_pair(scope: Scope, p: &Pair) -> Result<(), PsbtError> {
    let data = p.key_data();
    let value = p.value.as_slice();
    match (scope, p.key_type) {
        (Scope::Global, PSBT_GLOBAL_UNSIGNED_TX) => no_key_data(p),
        (Scope::Global, PSBT_GLOBAL_XPUB) => {
            if data.len() != XPUB_LEN {
                return Err(PsbtError::BadKeyData);
            }
            if !is_keypath(value) {
                return Err(PsbtError::BadValue);
            }
            Ok(())
        }
        (Scope::Global, PSBT_GLOBAL_VERSION) => {
            no_key_data(p)?;
            if value.len() != 4 {
                return Err(PsbtError::BadValue);
            }
            if le_u32(value) != 0 {
                return Err(PsbtError::UnsupportedVersion);
            }
            Ok(())
        }
        (Scope::Input, PSBT_IN_NON_WITNESS_UTXO) => {
            no_key_data(p)?;
            Tx::parse(value, true).map_err(|_| PsbtError::BadValue)?;
            Ok(())
        }
        (Scope::Input, PSBT_IN_WITNESS_UTXO) => {
            no_key_data(p)?;
            let mut at = 0usize;
            txout(value, &mut at).map_err(|_| PsbtError::BadValue)?;
            if at != value.len() {
                return Err(PsbtError::BadValue);
            }
            Ok(())
        }
        (Scope::Input, PSBT_IN_PARTIAL_SIG) => {
            if !is_pubkey(data) {
                return Err(PsbtError::BadKeyData);
            }
            if value.is_empty() {
                return Err(PsbtError::BadValue);
            }
            Ok(())
        }
        (Scope::Input, PSBT_IN_SIGHASH_TYPE) => {
            no_key_data(p)?;
            if value.len() != 4 {
                return Err(PsbtError::BadValue);
            }
            Ok(())
        }
        (
            Scope::Input,
            PSBT_IN_REDEEM_SCRIPT | PSBT_IN_WITNESS_SCRIPT | PSBT_IN_FINAL_SCRIPTSIG,
        )
        | (Scope::Output, PSBT_OUT_REDEEM_SCRIPT | PSBT_OUT_WITNESS_SCRIPT) => no_key_data(p),
        (Scope::Input, PSBT_IN_FINAL_SCRIPTWITNESS) => {
            no_key_data(p)?;
            check_witness_stack(value)
        }
        (Scope::Input, PSBT_IN_BIP32_DERIVATION) | (Scope::Output, PSBT_OUT_BIP32_DERIVATION) => {
            if !is_pubkey(data) {
                return Err(PsbtError::BadKeyData);
            }
            if !is_keypath(value) {
                return Err(PsbtError::BadValue);
            }
            Ok(())
        }
        (Scope::Input, PSBT_IN_RIPEMD160 | PSBT_IN_HASH160) => {
            let want: [u8; 20] = match p.key_type {
                PSBT_IN_RIPEMD160 => Ripemd160::digest(value).into(),
                _ => hash160(value),
            };
            if data.len() != 20 {
                return Err(PsbtError::BadKeyData);
            }
            if data != want {
                return Err(PsbtError::BadValue);
            }
            Ok(())
        }
        (Scope::Input, PSBT_IN_SHA256 | PSBT_IN_HASH256) => {
            let want = match p.key_type {
                PSBT_IN_SHA256 => sha256(value),
                _ => sha256d(value),
            };
            if data.len() != 32 {
                return Err(PsbtError::BadKeyData);
            }
            if data != want {
                return Err(PsbtError::BadValue);
            }
            Ok(())
        }
        (Scope::Global, PSBT_GLOBAL_PROPRIETARY)
        | (Scope::Input, PSBT_IN_PROPRIETARY)
        | (Scope::Output, PSBT_OUT_PROPRIETARY) => check_proprietary(data),
        _ => Err(PsbtError::UnknownKeyType),
    }
}

fn serialize_map(out: &mut Vec<u8>, map: &[Pair]) {
    for p in map {
        put_compact(out, p.key.len());
        out.extend_from_slice(&p.key);
        put_compact(out, p.value.len());
        out.extend_from_slice(&p.value);
    }
    out.push(0x00);
}

impl Psbt {
    /// Parse and validate exactly all of `bytes`.
    ///
    /// # Errors
    /// Any [`PsbtError`]; nothing is returned on error.
    pub fn parse(bytes: &[u8]) -> Result<Psbt, PsbtError> {
        if bytes.get(..MAGIC.len()) != Some(&MAGIC[..]) {
            return Err(PsbtError::BadMagic);
        }
        let mut at = MAGIC.len();
        let global = read_map(bytes, &mut at)?;
        for p in &global {
            check_pair(Scope::Global, p)?;
        }
        let unsigned = global
            .iter()
            .find(|p| p.key_type == PSBT_GLOBAL_UNSIGNED_TX)
            .ok_or(PsbtError::MissingUnsignedTx)?;
        let tx = Tx::parse(&unsigned.value, false)?;
        if tx.inputs.iter().any(|i| !i.script_sig.is_empty()) {
            return Err(PsbtError::UnsignedTxNotEmpty);
        }
        let mut inputs = Vec::new();
        for _ in 0..tx.inputs.len() {
            let map = read_map(bytes, &mut at)?;
            for p in &map {
                check_pair(Scope::Input, p)?;
            }
            inputs.push(map);
        }
        let mut outputs = Vec::new();
        for _ in 0..tx.outputs.len() {
            let map = read_map(bytes, &mut at)?;
            for p in &map {
                check_pair(Scope::Output, p)?;
            }
            outputs.push(map);
        }
        if at != bytes.len() {
            return Err(PsbtError::Trailing);
        }
        Ok(Psbt {
            tx,
            global,
            inputs,
            outputs,
        })
    }

    /// Serialize: the maps in their parsed order, pairs in their order.
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        serialize_map(&mut out, &self.global);
        for map in &self.inputs {
            serialize_map(&mut out, map);
        }
        for map in &self.outputs {
            serialize_map(&mut out, map);
        }
        out
    }

    /// The value of the pair of `key_type` with no key data in input `i`.
    #[must_use]
    pub fn input_value(&self, i: usize, key_type: u64) -> Option<&[u8]> {
        self.inputs
            .get(i)?
            .iter()
            .find(|p| p.key_type == key_type && p.key_data().is_empty())
            .map(|p| p.value.as_slice())
    }
}

/// The parsed PSBT_IN_WITNESS_UTXO value.
///
/// # Errors
/// [`PsbtError::BadValue`].
pub fn parse_txout(value: &[u8]) -> Result<TxOut, PsbtError> {
    let mut at = 0usize;
    let out = txout(value, &mut at).map_err(|_| PsbtError::BadValue)?;
    if at != value.len() {
        return Err(PsbtError::BadValue);
    }
    Ok(out)
}

/// BIP-143 item 5 for P2WPKH: "the scriptCode is
/// `0x1976a914{20-byte-pubkey-hash}88ac`".
#[must_use]
pub fn p2wpkh_script_code(pubkey_hash: &[u8; 20]) -> Vec<u8> {
    let mut out = Vec::with_capacity(26);
    out.extend_from_slice(&[0x19, 0x76, 0xa9, 0x14]);
    out.extend_from_slice(pubkey_hash);
    out.extend_from_slice(&[0x88, 0xac]);
    out
}

/// BIP-143 digest of input `index` of `tx` with SIGHASH_ALL (no
/// ANYONECANPAY, SINGLE or NONE, so hashPrevouts, hashSequence and
/// hashOutputs all cover every input or output). `script_code` is item 5 as
/// serialized (length prefix included), `amount` item 6. Returns `None` for
/// an index out of range. Other sighash types are not built (v1 scope).
#[must_use]
pub fn bip143_sighash_all(
    tx: &Tx,
    index: usize,
    script_code: &[u8],
    amount: u64,
) -> Option<[u8; 32]> {
    let input = tx.inputs.get(index)?;
    let mut prevouts = Vec::new();
    let mut sequences = Vec::new();
    for i in &tx.inputs {
        prevouts.extend_from_slice(&i.prev_txid);
        prevouts.extend_from_slice(&i.vout.to_le_bytes());
        sequences.extend_from_slice(&i.sequence.to_le_bytes());
    }
    let mut outputs = Vec::new();
    for o in &tx.outputs {
        serialize_txout(&mut outputs, o);
    }
    let mut pre = Vec::new();
    pre.extend_from_slice(&tx.version.to_le_bytes()); // 1. nVersion
    pre.extend_from_slice(&sha256d(&prevouts)); // 2. hashPrevouts
    pre.extend_from_slice(&sha256d(&sequences)); // 3. hashSequence
    pre.extend_from_slice(&input.prev_txid); // 4. outpoint
    pre.extend_from_slice(&input.vout.to_le_bytes());
    pre.extend_from_slice(script_code); // 5. scriptCode
    pre.extend_from_slice(&amount.to_le_bytes()); // 6. value
    pre.extend_from_slice(&input.sequence.to_le_bytes()); // 7. nSequence
    pre.extend_from_slice(&sha256d(&outputs)); // 8. hashOutputs
    pre.extend_from_slice(&tx.lock_time.to_le_bytes()); // 9. nLocktime
    pre.extend_from_slice(&SIGHASH_ALL.to_le_bytes()); // 10. sighash type
    Some(sha256d(&pre))
}
