//! The multipart fountain code of BCR-2024-001 (MUR): the consensus stack
//! (Xoshiro256**, the Walker-Vose sampler, the degree and fragment choosers),
//! the encoder, the part CBOR, and a decoder with bounded memory.
//!
//! Every algorithm follows the BCR's reference text; the BCR's own test
//! vectors are in `tests/ur.rs`. The two deviations are bounds, never
//! behaviour on valid input: the decoder refuses a message over its limit and
//! a sequence over [`MAX_SEQ_LEN`] fragments, stores at most `seq_len + 16`
//! mixed parts, and checks the part's fields agree with one partition of the
//! message (the reference decoder would accept any). The sampler clamps an
//! index that floating-point rounding could push one past the end.

use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

use sha2::{Digest, Sha256};

use super::bytewords::crc32;
use super::cbor::{put_array_len, put_bytes, put_uint, Reader};
use super::UrError;

/// The most fragments a sequence may have. Bounds the shuffle's work per part
/// and the size of a part's fragment set.
pub const MAX_SEQ_LEN: usize = 1024;

/// The reference encoder's default minimum fragment length.
pub const DEFAULT_MIN_FRAGMENT_LEN: usize = 10;

// ---- Xoshiro256** -------------------------------------------------------

/// Xoshiro256**, seeded from SHA-256 as BCR-2024-001 specifies.
#[derive(Clone, Debug)]
pub struct Xoshiro256 {
    s: [u64; 4],
}

impl Xoshiro256 {
    /// State from a 32-byte digest, four big-endian words.
    #[must_use]
    pub fn from_digest(digest: &[u8; 32]) -> Self {
        let mut s = [0u64; 4];
        for (i, w) in s.iter_mut().enumerate() {
            let mut b = [0u8; 8];
            b.copy_from_slice(&digest[i * 8..i * 8 + 8]);
            *w = u64::from_be_bytes(b);
        }
        Xoshiro256 { s }
    }

    /// State from SHA-256 of `seed`.
    #[must_use]
    pub fn from_seed(seed: &[u8]) -> Self {
        let d: [u8; 32] = Sha256::digest(seed).into();
        Self::from_digest(&d)
    }

    pub fn next_u64(&mut self) -> u64 {
        let s = &mut self.s;
        let result = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        result
    }

    /// `next / (u64::MAX + 1)` in IEEE-754 double precision.
    pub fn next_double(&mut self) -> f64 {
        self.next_u64() as f64 / (u64::MAX as f64 + 1.0)
    }

    /// An integer in `lo..hi` (`hi > lo`), as the reference computes it
    /// (`Int(nextDouble() * count) + lo`), clamped below `hi`.
    pub fn next_int(&mut self, lo: usize, hi: usize) -> usize {
        let n = hi - lo;
        let v = (self.next_double() * n as f64) as usize;
        lo + v.min(n - 1)
    }

    pub fn next_byte(&mut self) -> u8 {
        self.next_int(0, 256) as u8
    }

    pub fn next_data(&mut self, count: usize) -> Vec<u8> {
        (0..count).map(|_| self.next_byte()).collect()
    }
}

// ---- Random sampler (Walker-Vose alias method) ----------------------------

/// Chooses an index with given relative probabilities, deterministically from
/// a stream of doubles. IEEE-754 doubles are REQUIRED by the BCR.
#[derive(Clone, Debug)]
pub struct Sampler {
    probs: Vec<f64>,
    aliases: Vec<usize>,
}

impl Sampler {
    /// `weights` must be non-empty, non-negative with a positive sum.
    pub fn new(weights: &[f64]) -> Result<Self, UrError> {
        let n = weights.len();
        let sum: f64 = weights.iter().sum();
        if n == 0
            || weights.iter().any(|w| !w.is_finite() || *w < 0.0)
            || !sum.is_finite()
            || sum <= 0.0
        {
            return Err(UrError::Fountain);
        }
        let mut p: Vec<f64> = weights.iter().map(|w| w * n as f64 / sum).collect();
        let mut small = Vec::new();
        let mut large = Vec::new();
        for i in (0..n).rev() {
            if p[i] < 1.0 {
                small.push(i);
            } else {
                large.push(i);
            }
        }
        let mut probs = vec![0.0; n];
        let mut aliases = vec![0usize; n];
        while !small.is_empty() && !large.is_empty() {
            let (Some(a), Some(g)) = (small.pop(), large.pop()) else {
                break;
            };
            probs[a] = p[a];
            aliases[a] = g;
            p[g] += p[a] - 1.0;
            if p[g] < 1.0 {
                small.push(g);
            } else {
                large.push(g);
            }
        }
        for i in large {
            probs[i] = 1.0;
        }
        for i in small {
            probs[i] = 1.0;
        }
        Ok(Sampler { probs, aliases })
    }

    pub fn next(&self, mut rng: impl FnMut() -> f64) -> usize {
        let r1 = rng();
        let r2 = rng();
        let n = self.probs.len();
        let i = ((n as f64 * r1) as usize).min(n - 1);
        if r2 < self.probs[i] {
            i
        } else {
            self.aliases[i]
        }
    }
}

// ---- Choosers --------------------------------------------------------------

/// Chooses a part's degree: harmonic weights 1/1 .. 1/`seq_len`.
#[derive(Clone, Debug)]
pub struct DegreeChooser {
    sampler: Sampler,
}

impl DegreeChooser {
    pub fn new(seq_len: usize) -> Result<Self, UrError> {
        if seq_len == 0 || seq_len > MAX_SEQ_LEN {
            return Err(UrError::Fountain);
        }
        let weights: Vec<f64> = (1..=seq_len).map(|i| 1.0 / i as f64).collect();
        Ok(DegreeChooser {
            sampler: Sampler::new(&weights)?,
        })
    }

    pub fn choose(&self, rng: &mut Xoshiro256) -> usize {
        self.sampler.next(|| rng.next_double()) + 1
    }
}

/// Fisher-Yates: the first `count` items of a shuffle of `items`.
pub fn shuffled(items: &[usize], rng: &mut Xoshiro256, count: usize) -> Vec<usize> {
    let mut remaining = items.to_vec();
    let mut out = Vec::with_capacity(count.min(remaining.len()));
    while out.len() != count && !remaining.is_empty() {
        let i = rng.next_int(0, remaining.len());
        out.push(remaining.remove(i));
    }
    out
}

/// Chooses which fragments a part mixes.
#[derive(Clone, Debug)]
pub struct FragmentChooser {
    degree: DegreeChooser,
    seq_len: usize,
    checksum: u32,
}

impl FragmentChooser {
    pub fn new(seq_len: usize, checksum: u32) -> Result<Self, UrError> {
        Ok(FragmentChooser {
            degree: DegreeChooser::new(seq_len)?,
            seq_len,
            checksum,
        })
    }

    /// The fragment indexes of part `seq_num` (1-based), sorted ascending.
    /// `seq_num == 0` is not a part and gives an empty set.
    #[must_use]
    pub fn choose(&self, seq_num: u32) -> Vec<usize> {
        if seq_num == 0 {
            return Vec::new();
        }
        if seq_num as usize <= self.seq_len {
            return vec![seq_num as usize - 1];
        }
        let mut seed = [0u8; 8];
        seed[..4].copy_from_slice(&seq_num.to_be_bytes());
        seed[4..].copy_from_slice(&self.checksum.to_be_bytes());
        let mut rng = Xoshiro256::from_seed(&seed);
        let degree = self.degree.choose(&mut rng);
        let indexes: Vec<usize> = (0..self.seq_len).collect();
        let mut chosen = shuffled(&indexes, &mut rng, degree);
        chosen.sort_unstable();
        chosen
    }
}

// ---- Fragments ---------------------------------------------------------------

/// The reference's linear search: the fewest fragments whose length is within
/// `max`, trying counts up to `message_len / min`.
///
/// # Errors
/// [`UrError::Fountain`] if a length is zero, `max < min`, or no count fits.
pub fn find_nominal_fragment_len(
    message_len: usize,
    min: usize,
    max: usize,
) -> Result<usize, UrError> {
    if message_len == 0 || min == 0 || max < min {
        return Err(UrError::Fountain);
    }
    let max_count = (message_len / min).max(1);
    for count in 1..=max_count {
        let len = message_len.div_ceil(count);
        if len <= max {
            return Ok(len);
        }
    }
    Err(UrError::Fountain)
}

/// Split into `fragment_len` pieces, the last zero-padded.
#[must_use]
pub fn partition_message(message: &[u8], fragment_len: usize) -> Vec<Vec<u8>> {
    message
        .chunks(fragment_len)
        .map(|c| {
            let mut f = c.to_vec();
            f.resize(fragment_len, 0);
            f
        })
        .collect()
}

fn xor_into(dst: &mut [u8], src: &[u8]) {
    for (d, s) in dst.iter_mut().zip(src) {
        *d ^= s;
    }
}

// ---- Part --------------------------------------------------------------------

/// One multipart part: `[seqNum, seqLen, messageLen, checksum, data]`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    pub seq_num: u32,
    pub seq_len: u32,
    pub message_len: u32,
    pub checksum: u32,
    pub data: Vec<u8>,
}

impl Part {
    #[must_use]
    pub fn to_cbor(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data.len() + 24);
        put_array_len(&mut out, 5);
        put_uint(&mut out, u64::from(self.seq_num));
        put_uint(&mut out, u64::from(self.seq_len));
        put_uint(&mut out, u64::from(self.message_len));
        put_uint(&mut out, u64::from(self.checksum));
        put_bytes(&mut out, &self.data);
        out
    }

    /// Strict decode (see [`super::cbor`]).
    ///
    /// # Errors
    /// [`UrError::Cbor`] for anything but exactly that array.
    pub fn from_cbor(bytes: &[u8]) -> Result<Part, UrError> {
        let mut r = Reader::new(bytes);
        if r.array_len()? != 5 {
            return Err(UrError::Cbor);
        }
        let u32_field = |r: &mut Reader<'_>| -> Result<u32, UrError> {
            u32::try_from(r.uint()?).map_err(|_| UrError::Cbor)
        };
        let seq_num = u32_field(&mut r)?;
        let seq_len = u32_field(&mut r)?;
        let message_len = u32_field(&mut r)?;
        let checksum = u32_field(&mut r)?;
        let data = r.bytes()?.to_vec();
        r.finish()?;
        Ok(Part {
            seq_num,
            seq_len,
            message_len,
            checksum,
            data,
        })
    }
}

// ---- Encoder -------------------------------------------------------------------

/// Generates the parts of one message: first the `seq_len` simple parts, then
/// mixed parts without end (until `seq_num` would pass `u32::MAX`).
#[derive(Clone, Debug)]
pub struct FountainEncoder {
    message_len: usize,
    fragment_len: usize,
    checksum: u32,
    fragments: Vec<Vec<u8>>,
    chooser: FragmentChooser,
    seq_num: u32,
}

impl FountainEncoder {
    /// `max_message` bounds the message (use [`super::MAX_MESSAGE`] unless a
    /// test needs more). `first_seq_num` is the number before the first part
    /// (the first part is `first_seq_num + 1`).
    ///
    /// # Errors
    /// [`UrError::TooLong`] over `max_message`, [`UrError::Fountain`] if no
    /// partition fits `max_fragment_len` or it has over [`MAX_SEQ_LEN`]
    /// fragments.
    pub fn new(
        message: &[u8],
        max_fragment_len: usize,
        first_seq_num: u32,
        min_fragment_len: usize,
        max_message: usize,
    ) -> Result<Self, UrError> {
        if message.len() > max_message {
            return Err(UrError::TooLong);
        }
        let fragment_len =
            find_nominal_fragment_len(message.len(), min_fragment_len, max_fragment_len)?;
        let fragments = partition_message(message, fragment_len);
        if fragments.len() > MAX_SEQ_LEN {
            return Err(UrError::Fountain);
        }
        let checksum = crc32(message);
        Ok(FountainEncoder {
            message_len: message.len(),
            fragment_len,
            checksum,
            chooser: FragmentChooser::new(fragments.len(), checksum)?,
            fragments,
            seq_num: first_seq_num,
        })
    }

    #[must_use]
    pub fn seq_len(&self) -> usize {
        self.fragments.len()
    }

    #[must_use]
    pub fn is_single_part(&self) -> bool {
        self.fragments.len() == 1
    }

    /// True once the simple parts have all been generated.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.seq_num as usize >= self.fragments.len()
    }

    /// The next part.
    ///
    /// # Errors
    /// [`UrError::Fountain`] when the sequence number would overflow.
    pub fn next_part(&mut self) -> Result<Part, UrError> {
        self.seq_num = self.seq_num.checked_add(1).ok_or(UrError::Fountain)?;
        let chosen = self.chooser.choose(self.seq_num);
        let mut data = vec![0u8; self.fragment_len];
        for i in chosen {
            xor_into(&mut data, &self.fragments[i]);
        }
        Ok(Part {
            seq_num: self.seq_num,
            seq_len: self.fragments.len() as u32,
            message_len: self.message_len as u32,
            checksum: self.checksum,
            data,
        })
    }
}

// ---- Decoder -------------------------------------------------------------------

/// A set of fragment indexes as a bitset.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Set(Vec<u64>);

impl Set {
    fn from_indexes(seq_len: usize, idx: &[usize]) -> Set {
        let mut w = vec![0u64; seq_len.div_ceil(64)];
        for &i in idx {
            w[i / 64] |= 1 << (i % 64);
        }
        Set(w)
    }

    fn count(&self) -> u32 {
        self.0.iter().map(|w| w.count_ones()).sum()
    }

    fn first(&self) -> Option<usize> {
        self.0
            .iter()
            .enumerate()
            .find(|(_, w)| **w != 0)
            .map(|(n, w)| n * 64 + w.trailing_zeros() as usize)
    }

    fn contains(&self, i: usize) -> bool {
        self.0[i / 64] >> (i % 64) & 1 == 1
    }

    fn is_strict_subset_of(&self, other: &Set) -> bool {
        self != other && self.0.iter().zip(&other.0).all(|(a, b)| a & !b == 0)
    }

    fn minus(&self, other: &Set) -> Set {
        Set(self.0.iter().zip(&other.0).map(|(a, b)| a & !b).collect())
    }
}

#[derive(Clone, Debug)]
struct DPart {
    set: Set,
    data: Vec<u8>,
}

impl DPart {
    fn is_simple(&self) -> bool {
        self.set.count() == 1
    }

    /// `self` reduced by `by`: if `by`'s fragments are a strict subset of
    /// `self`'s, remove them (XOR); otherwise unchanged.
    fn reduced_by(mut self, by: &DPart) -> DPart {
        if by.set.is_strict_subset_of(&self.set) {
            self.set = self.set.minus(&by.set);
            xor_into(&mut self.data, &by.data);
        }
        self
    }
}

struct Session {
    seq_len: usize,
    message_len: usize,
    checksum: u32,
    fragment_len: usize,
    chooser: FragmentChooser,
    simple: Vec<Option<Vec<u8>>>,
    received: usize,
    mixed: Vec<DPart>,
}

/// Reassembles a message from parts, in any order, with duplicates and losses.
///
/// The first valid part fixes the session's `seq_len`, `message_len`,
/// `checksum` and fragment length; a part that disagrees is refused and
/// changes nothing. A scanner that was fed a bad first part must call
/// [`FountainDecoder::reset`]. Memory: the simple fragments (under twice the
/// message), at most `seq_len + 16` mixed parts, and a queue that is empty
/// between calls.
pub struct FountainDecoder {
    max_message: usize,
    session: Option<Session>,
}

impl FountainDecoder {
    #[must_use]
    pub fn new(max_message: usize) -> Self {
        FountainDecoder {
            max_message,
            session: None,
        }
    }

    /// Forget the session.
    pub fn reset(&mut self) {
        self.session = None;
    }

    /// (fragments received, fragments expected), once a part was accepted.
    #[must_use]
    pub fn progress(&self) -> Option<(usize, usize)> {
        self.session.as_ref().map(|s| (s.received, s.seq_len))
    }

    /// Bytes held: fragment and mixed-part data and index sets.
    #[must_use]
    pub fn memory_used(&self) -> usize {
        let Some(s) = &self.session else { return 0 };
        let simple: usize = s.simple.iter().flatten().map(Vec::len).sum();
        let mixed: usize = s
            .mixed
            .iter()
            .map(|m| m.data.len() + m.set.0.len() * 8)
            .sum();
        simple + mixed
    }

    /// Offer a part. `Ok(Some(message))` when the message is complete (the
    /// decoder is then empty again); `Ok(None)` when more parts are needed
    /// or the part added nothing.
    ///
    /// # Errors
    /// [`UrError::BadPart`] for a part whose fields cannot be one partition of
    /// a message within the limit, [`UrError::Mismatch`] for a part from
    /// another sequence, [`UrError::Checksum`] when the reassembled message
    /// fails its CRC-32 (the decoder is then reset).
    pub fn receive(&mut self, part: &Part) -> Result<Option<Vec<u8>>, UrError> {
        let seq_len = part.seq_len as usize;
        let message_len = part.message_len as usize;
        let fragment_len = part.data.len();
        if part.seq_num == 0
            || seq_len == 0
            || seq_len > MAX_SEQ_LEN
            || message_len == 0
            || message_len > self.max_message
            || fragment_len == 0
            || seq_len * fragment_len < message_len
            || (seq_len - 1) * fragment_len >= message_len
        {
            return Err(UrError::BadPart);
        }
        match &self.session {
            None => {
                self.session = Some(Session {
                    seq_len,
                    message_len,
                    checksum: part.checksum,
                    fragment_len,
                    chooser: FragmentChooser::new(seq_len, part.checksum)?,
                    simple: vec![None; seq_len],
                    received: 0,
                    mixed: Vec::new(),
                });
            }
            Some(s) => {
                if s.seq_len != seq_len
                    || s.message_len != message_len
                    || s.checksum != part.checksum
                    || s.fragment_len != fragment_len
                {
                    return Err(UrError::Mismatch);
                }
            }
        }
        let Some(s) = self.session.as_mut() else {
            return Err(UrError::Mismatch);
        };
        let set = Set::from_indexes(s.seq_len, &s.chooser.choose(part.seq_num));
        let mut queue = VecDeque::new();
        queue.push_back(DPart {
            set,
            data: part.data.clone(),
        });
        let mut finished = None;
        while let Some(p) = queue.pop_front() {
            if p.is_simple() {
                if s.process_simple(p, &mut queue) {
                    finished = Some(s.assemble());
                    break;
                }
            } else {
                s.process_mixed(p, &mut queue);
            }
        }
        match finished {
            None => Ok(None),
            Some(result) => {
                self.session = None;
                result.map(Some)
            }
        }
    }
}

impl Session {
    /// True when every fragment is now present.
    fn process_simple(&mut self, p: DPart, queue: &mut VecDeque<DPart>) -> bool {
        let Some(idx) = p.set.first() else {
            return false;
        };
        if self.simple[idx].is_some() {
            return false;
        }
        self.simple[idx] = Some(p.data.clone());
        self.received += 1;
        if self.received == self.seq_len {
            return true;
        }
        self.reduce_mixed(&p, queue);
        false
    }

    fn reduce_mixed(&mut self, by: &DPart, queue: &mut VecDeque<DPart>) {
        let old = core::mem::take(&mut self.mixed);
        let mut kept: Vec<DPart> = Vec::with_capacity(old.len());
        for m in old {
            let r = m.reduced_by(by);
            if r.is_simple() {
                queue.push_back(r);
            } else if !kept.iter().any(|k| k.set == r.set) {
                kept.push(r);
            }
        }
        self.mixed = kept;
    }

    fn process_mixed(&mut self, p: DPart, queue: &mut VecDeque<DPart>) {
        if self.mixed.iter().any(|m| m.set == p.set) {
            return;
        }
        let mut p = p;
        for (i, frag) in self.simple.iter().enumerate() {
            if let Some(data) = frag {
                if p.set.count() > 1 && p.set.contains(i) {
                    let single = DPart {
                        set: Set::from_indexes(self.seq_len, &[i]),
                        data: data.clone(),
                    };
                    p = p.reduced_by(&single);
                }
            }
        }
        for m in &self.mixed {
            p = p.reduced_by(m);
        }
        if p.is_simple() {
            queue.push_back(p);
        } else {
            self.reduce_mixed(&p, queue);
            if self.mixed.len() < self.seq_len + 16 && !self.mixed.iter().any(|m| m.set == p.set) {
                self.mixed.push(p);
            }
        }
    }

    fn assemble(&self) -> Result<Vec<u8>, UrError> {
        let mut message = Vec::with_capacity(self.seq_len * self.fragment_len);
        for f in &self.simple {
            message.extend_from_slice(f.as_deref().ok_or(UrError::Fountain)?);
        }
        message.truncate(self.message_len);
        if crc32(&message) == self.checksum {
            Ok(message)
        } else {
            Err(UrError::Checksum)
        }
    }
}
