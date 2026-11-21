//! Shared fixtures for the M2 fix tests. Values are derived here from the
//! specification text (§7.2, §9.1), never read back from the code under test.
#![allow(dead_code)]

use cairn_core::{
    seal_frame, Audit, AuditEvent, CoreError, Entry, NoAudit, Plain, Role, Session, SessionSeed,
    MESHTASTIC,
};
use cairn_primitives::{hkdf_expand_sha256, CheckedEntropy, Entropy, PrimError, SecretBytes};
use cairn_store::mem::MemMedium;
use cairn_store::Store;

pub struct SeqEntropy {
    pub next: u128,
}

impl Entropy for SeqEntropy {
    fn fill(&mut self, out: &mut [u8]) -> Result<(), PrimError> {
        self.next += 1;
        let mut state = self.next;
        for chunk in out.chunks_mut(16) {
            chunk.copy_from_slice(&state.to_le_bytes()[..chunk.len()]);
            state = state.wrapping_mul(0x9E37).wrapping_add(1);
        }
        Ok(())
    }
}

pub type Rng = CheckedEntropy<SeqEntropy>;
pub type St = Store<MemMedium>;

pub const SECRET: [u8; 32] = [0x5a; 32];
/// §7.2: block index `j < 2^19`.
pub const BLOCK_LIMIT: u32 = 1 << 19;

pub fn fp(n: u8) -> [u8; 32] {
    let mut out = [0x44; 32];
    out[0] = n;
    out
}

pub fn seed(role: Role) -> SessionSeed {
    SessionSeed {
        role,
        s0: SecretBytes::new(SECRET),
        th: [0x11; 32],
        fp_i: fp(1),
        fp_r: fp(2),
    }
}

/// Two nodes, each with its own store, session index 0 on both.
pub fn pair() -> (Rng, St, Session, St, Session) {
    let mut rng = CheckedEntropy::new(SeqEntropy { next: 1 });
    let mut si = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let mut sr = Store::format_keeping(MemMedium::new(4, 8), &mut rng).unwrap();
    let i = Session::establish(&mut si, 0, fp(2), seed(Role::I), MESHTASTIC, &mut rng).unwrap();
    let r = Session::establish(&mut sr, 0, fp(1), seed(Role::R), MESHTASTIC, &mut rng).unwrap();
    (rng, si, i, sr, r)
}

pub fn send(s: &mut Session, store: &mut St, body: &[u8]) -> Result<Vec<u8>, CoreError> {
    s.send::<_, SeqEntropy>(store, body, &mut NoAudit, None)
}

pub fn recv(s: &mut Session, store: &mut St, frame: &[u8]) -> Result<Option<Vec<u8>>, CoreError> {
    s.recv::<_, SeqEntropy>(store, frame, &mut NoAudit, None)
}

pub fn reboot(store: St, rng: &mut Rng) -> St {
    let medium = store.into_medium().reboot();
    Store::boot(medium, rng).unwrap().0
}

pub fn reload(store: &St) -> Session {
    Session::reload(store, 0, MESHTASTIC).unwrap()
}

pub fn expand<const N: usize>(key: &[u8; 32], info: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    hkdf_expand_sha256(&SecretBytes::new(*key), info, &mut out).unwrap();
    out
}

/// `BK_j` of the i2r chain of epoch 0 (§7.2, §9.1).
pub fn block_key(j: u32) -> [u8; 32] {
    let mut bk: [u8; 32] = expand(&SECRET, b"cairn/v1/chain/i2r");
    for _ in 0..j {
        bk = expand(&bk, b"cairn/v1/chain/next");
    }
    bk
}

/// `entry(j, i)` of the i2r chain of epoch 0: key 0..32, nonce 32..44, tag 44..48.
pub fn spec_entry(j: u32, i: u8) -> [u8; 48] {
    let mut info = b"cairn/v1/msg".to_vec();
    info.push(i);
    expand(&block_key(j), &info)
}

pub fn tag_of(j: u32, i: u8) -> [u8; 4] {
    spec_entry(j, i)[44..48].try_into().unwrap()
}

/// A DATA frame sealed by this test under the given 48 entry bytes.
pub fn data_under(entry: &[u8; 48], body: &[u8]) -> Vec<u8> {
    seal_frame(
        Entry::from_bytes(entry, false),
        &Plain::Data {
            body: body.to_vec(),
        },
    )
    .unwrap()
}

pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// The hot plaintext of session 0 as the store holds it.
pub fn hot(store: &St) -> Vec<u8> {
    store.load_session(0).unwrap().0
}

/// Replace the hot record of session 0.
pub fn put_hot(store: &mut St, hot: &[u8]) {
    store
        .commit_session::<SeqEntropy>(0, hot, None, None)
        .unwrap();
}

/// Offsets of the version-1 hot record, sending chain first.
pub mod at {
    pub const SEND_BLOCK: usize = 5;
    pub const SEND_INDEX: usize = 9;
    pub const SEND_ENTERED: usize = 10;
    pub const SEND_LEASE: usize = 11;
    pub const SEND_COUNT: usize = 47;
}

/// A fresh hot record rewritten so that the sending chain has used every
/// entry of `block` and holds `lease`.
pub fn hot_with_spent_block(fresh: &[u8], block: u32, lease: u32) -> Vec<u8> {
    let mut record = fresh.to_vec();
    assert_eq!(record[at::SEND_COUNT], 0, "a fresh chain holds no entry");
    record[at::SEND_BLOCK..at::SEND_BLOCK + 4].copy_from_slice(&block.to_be_bytes());
    record[at::SEND_INDEX] = 32;
    record[at::SEND_ENTERED] = 1;
    record[at::SEND_LEASE..at::SEND_LEASE + 4].copy_from_slice(&lease.to_be_bytes());
    record
}

/// Append skipped rows `(epoch, counter, entry)` to a hot record that holds none.
pub fn with_skipped(mut record: Vec<u8>, rows: &[(u32, u32, [u8; 48])]) -> Vec<u8> {
    let count = record.len() - 1;
    assert_eq!(
        record[count], 0,
        "the record must hold no skipped entry yet"
    );
    record[count] = u8::try_from(rows.len()).unwrap();
    for (epoch, counter, entry) in rows {
        record.extend_from_slice(&epoch.to_be_bytes());
        record.extend_from_slice(&counter.to_be_bytes());
        record.extend_from_slice(entry);
    }
    record
}

/// Counts and keeps every audit event.
#[derive(Default)]
pub struct Events {
    pub all: Vec<AuditEvent>,
}

impl Events {
    pub fn lookups(&self) -> usize {
        self.all
            .iter()
            .filter(|event| matches!(event, AuditEvent::TagLookup))
            .count()
    }

    pub fn trials(&self) -> usize {
        self.all
            .iter()
            .filter(|event| matches!(event, AuditEvent::AeadTrial))
            .count()
    }
}

impl Audit for Events {
    fn event(&mut self, event: AuditEvent) {
        self.all.push(event);
    }
}

pub fn recv_counted(
    s: &mut Session,
    store: &mut St,
    frame: &[u8],
) -> (Result<Option<Vec<u8>>, CoreError>, usize, usize) {
    let mut events = Events::default();
    let out = s.recv::<_, SeqEntropy>(store, frame, &mut events, None);
    (out, events.lookups(), events.trials())
}
