//! Area 1: the 0x83 record wrapper (draft §8.6.1, review finding INB-R-6).
//!
//! Each case plants one hot record for session 0 through a store booted on
//! the medium (`Dev::replace_hot`, the frozen fixture), then boots the node.
//! The rules every case is judged by (R9, draft §8.6.1 "Decoding"):
//! - the boot never panics and never fails as a whole;
//! - nothing is delivered, and at most one body is released;
//! - a released body is exactly the stored content under the id of the
//!   wrapper's epoch and counter, and the boot's commits carry it;
//! - a record with the tag whose wrapper is malformed is S-02
//!   (`SessionLost`), releases nothing, outputs nothing else for the peer,
//!   and its record is left on the medium byte for byte (nothing
//!   half-written).

use std::panic::AssertUnwindSafe;

use cairn_core::codec;
use cairn_core::node::{Output, Status};

use crate::common::{held_content, layout, panic_text, stored_body, write_int, Layout, StoredBody};
use crate::inbox;
use crate::support::{stored_hot, Dev, Draft, XorShift, PROFILE};

/// The seed of the structured fuzz; the case index plus this seed is the
/// reproduction.
const FUZZ_SEED: u64 = 0xA7C0_1B06_5EED_0001;
const FUZZ_CASES: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expect {
    /// The fitting wrapper around the untouched inner bytes: loads and
    /// releases its body.
    Load,
    /// Malformed: S-02.
    Lost,
    /// Judged by the general rules only.
    Any,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    Loaded(StoredBody),
    Lost,
    /// Served without a release (a record without the tag), or a wrapper
    /// whose inner bytes the boot refused with a store error.
    Other,
    /// The fixture could not plant the record (its own premise); not a
    /// judgement of the code under test.
    Unplanted,
}

#[derive(Default, Debug)]
struct Tally {
    loaded: usize,
    lost: usize,
    other: usize,
    unplanted: usize,
}

struct Bench {
    dev: Dev,
    d: Draft,
    lay: Layout,
    inner: Vec<u8>,
    cold: Vec<u8>,
    tally: Tally,
}

impl Bench {
    fn new() -> Bench {
        let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
        let d = dev.d.clone();
        let lay = layout(&d);
        let (inner, cold) = dev.records(0);
        assert_eq!(
            inner.first().copied(),
            Some(codec::HOT_VERSION),
            "premise: the untouched record is the codec's"
        );
        Bench {
            dev,
            d,
            lay,
            inner,
            cold,
            tally: Tally::default(),
        }
    }

    fn wrap(&self, epoch: u32, counter: u32, content: &[u8]) -> Vec<u8> {
        self.d
            .wrap(epoch, counter, content.len(), content, &self.inner)
    }

    fn set_len(&self, hot: &mut [u8], len: u64) {
        write_int(
            &mut hot[self.lay.len_at..self.lay.len_at + self.lay.len_len],
            len,
        );
    }

    /// Plant `hot`, boot, judge (module comment).
    fn run(&mut self, hot: &[u8], expect: Expect, label: &str) -> Outcome {
        let cold = self.cold.clone();
        let booted = std::panic::catch_unwind(AssertUnwindSafe(|| {
            self.dev.replace_hot(0, hot, Some(&cold))
        }));
        let got = match booted {
            Ok(Ok(got)) => got,
            Ok(Err(error)) => panic!(
                "{label}: expected the node to boot (a bad session record is S-02 for that \
                 row, never a boot failure); got Err({error:?})"
            ),
            Err(payload) => {
                let text = panic_text(&*payload);
                if text.starts_with("premise:") {
                    // The fixture's own edit could not plant this record.
                    let tally = std::mem::take(&mut self.tally);
                    *self = Bench::new();
                    self.tally = tally;
                    self.tally.unplanted += 1;
                    return Outcome::Unplanted;
                }
                panic!("{label}: expected no panic on any stored record; got a panic: {text}");
            }
        };
        let stored = stored_body(&self.d, &self.lay, hot);
        let peer = self.dev.peer(0);
        assert!(
            got.delivered.is_empty(),
            "{label}: expected no Deliver at boot; got {:?}",
            got.delivered
        );
        assert!(
            got.received.len() <= 1,
            "{label}: expected at most one release for one record; got {}",
            got.received.len()
        );
        if let Some(rel) = got.received.first() {
            let Some(body) = stored else {
                panic!(
                    "{label}: expected no release from a record without a well-formed wrapper; \
                     got Received of {} bytes",
                    rel.body.len()
                );
            };
            assert_eq!(
                rel.body, body.content,
                "{label}: expected the released body to be the stored content byte for byte"
            );
            assert_eq!(
                rel.id,
                self.dev.id(0, body.epoch, body.counter),
                "{label}: expected the id th || dir || epoch || counter of the wrapper's fields"
            );
            assert_eq!(
                rel.peer, peer,
                "{label}: expected the release for session 0's peer"
            );
            assert!(
                !got.has(Status::SessionLost),
                "{label}: expected a loaded body not to be shown lost too: {:?}",
                got.out
            );
            assert_eq!(
                held_content(&self.dev, 0).as_deref(),
                Some(body.content.as_slice()),
                "{label}: expected the boot's commits to carry the loaded body"
            );
            assert!(
                expect != Expect::Lost,
                "{label}: expected S-02 for this malformed wrapper; got a release of {} bytes",
                body.content.len()
            );
            self.tally.loaded += 1;
            return Outcome::Loaded(body);
        }
        assert!(
            expect != Expect::Load,
            "{label}: expected the fitting wrapper to load and release its body; got {:?}",
            got.out
        );
        let tagged = hot.first() == Some(&self.d.tag);
        if tagged && stored.is_none() {
            assert!(
                got.has(Status::SessionLost),
                "{label}: expected a malformed wrapper to be S-02 (SessionLost); got {:?}",
                got.out
            );
        } else if tagged {
            assert!(
                got.has(Status::SessionLost) || got.has(Status::StoreError),
                "{label}: expected a well-formed wrapper whose inner bytes do not load to leave \
                 the row out of service (SessionLost or StoreError); got {:?}",
                got.out
            );
        }
        if expect == Expect::Lost {
            assert!(
                got.has(Status::SessionLost),
                "{label}: expected S-02 (SessionLost); got {:?}",
                got.out
            );
        }
        if got.has(Status::SessionLost) {
            assert!(
                !got.out.iter().any(|output| matches!(
                    output,
                    Output::Carrier { .. } | Output::Received { .. } | Output::Deliver { .. }
                )),
                "{label}: expected an S-02 row to output nothing but its status; got {:?}",
                got.out
            );
            assert!(
                stored_hot(&self.dev.flash, 0).as_deref() == Some(hot),
                "{label}: expected the S-02 row's record left on the medium byte for byte; \
                 it changed (half-written)"
            );
            self.tally.lost += 1;
            return Outcome::Lost;
        }
        self.tally.other += 1;
        Outcome::Other
    }
}

/// `len` set to every value from 0 to the bytes after the fixed fields plus
/// two, and to the draft's upper edge (`len_max - 1`, `len_max`,
/// `len_max + 1`) and the field's largest value. Only the true length loads;
/// 0, above `len_max` and beyond the record are S-02. Then a wrapper of
/// `len_min - 1` and one of `len_max + 1` whose content fits exactly: S-02.
pub fn len_every_value() {
    let mut b = Bench::new();
    let content = b"wrapper len sweep".to_vec();
    let base = b.wrap(0, 1, &content);
    let room = (base.len() - b.d.fixed) as u64;
    let field_max = (1u64 << (8 * b.lay.len_len)) - 1;
    let top = b.d.len_max as u64;
    let mut lens: Vec<u64> = (0..=room + 2).collect();
    lens.extend([top - 1, top, top + 1, field_max]);
    for len in lens {
        let mut hot = base.clone();
        b.set_len(&mut hot, len);
        let fits = b.d.fixed as u64 + len <= hot.len() as u64;
        let expect = if len == content.len() as u64 {
            Expect::Load
        } else if len < b.d.len_min as u64 || len > top || !fits {
            Expect::Lost
        } else {
            Expect::Any
        };
        let label = format!("len = {len} (true length {}, room {room})", content.len());
        let outcome = b.run(&hot, expect, &label);
        assert!(
            outcome != Outcome::Unplanted,
            "{label}: premise: the fixture plants every length"
        );
    }
    // The out-of-range lengths with content that fits them exactly, the
    // untouched inner bytes behind: only the range check can refuse these.
    for len in [b.d.len_min - 1, b.d.len_max + 1] {
        let content = vec![0x6c; len];
        let hot = b.d.wrap(0, 1, len, &content, &b.inner.clone());
        let label = format!("a fitting wrapper of len {len}, outside the draft's range");
        let outcome = b.run(&hot, Expect::Lost, &label);
        assert!(
            outcome != Outcome::Unplanted,
            "{label}: premise: the fixture plants it"
        );
    }
    println!("atk_wrapper_len_every_value: {:?}", b.tally);
}

/// The record cut at every length (inner bytes included: a truncated
/// version-3 record behind a fitting wrapper), and lengthened by trailing
/// bytes. Every truncation is S-02. A lengthened record is S-02 too: the
/// extra bytes sit in the inner slice, and draft §8.6.1 Decoding says inner
/// bytes the codec does not decode fail the record (the session is lost).
pub fn truncated_and_extended() {
    let mut b = Bench::new();
    let content = b"wrapper truncation".to_vec();
    let base = b.wrap(7, 9, &content);
    for n in 0..base.len() {
        let hot = base[..n].to_vec();
        let label = format!("record cut to {n} of {} bytes", base.len());
        let outcome = b.run(&hot, Expect::Lost, &label);
        assert!(
            outcome != Outcome::Unplanted || n == 0,
            "{label}: premise: the fixture plants every non-empty record"
        );
    }
    let inner = b.inner.clone();
    for (what, tail) in [
        ("one zero byte", vec![0u8]),
        ("three 0xff bytes", vec![0xff; 3]),
        ("a second copy of the inner bytes", inner),
    ] {
        let mut hot = base.clone();
        hot.extend_from_slice(&tail);
        let label = format!("record lengthened by {what}");
        let outcome = b.run(&hot, Expect::Lost, &label);
        assert!(
            outcome != Outcome::Unplanted,
            "{label}: premise: the fixture plants the lengthened record"
        );
    }
    println!("atk_wrapper_truncated_and_extended: {:?}", b.tally);
}

/// Every value of the first byte of a fitting wrapper; a wrapper inside a
/// wrapper; a wrapper around no inner bytes. Only the tag releases.
pub fn tag_every_byte() {
    let mut b = Bench::new();
    let content = b"wrapper tag sweep".to_vec();
    let base = b.wrap(0, 1, &content);
    let tag = b.d.tag;
    for value in 0..=u8::MAX {
        let mut hot = base.clone();
        hot[0] = value;
        let expect = if value == tag {
            Expect::Load
        } else {
            Expect::Any
        };
        let label = format!("first byte {value:#04x} (tag {tag:#04x})");
        let outcome = b.run(&hot, expect, &label);
        if value != tag {
            assert!(
                !matches!(outcome, Outcome::Loaded(_)),
                "{label}: expected no release without the tag"
            );
        }
    }
    let nested = b.d.wrap(0, 2, content.len(), &content, &base);
    b.run(
        &nested,
        Expect::Lost,
        "a wrapper whose inner bytes are another wrapper",
    );
    let empty_inner = b.d.wrap(0, 1, content.len(), &content, &[]);
    b.run(
        &empty_inner,
        Expect::Lost,
        "a wrapper around no inner bytes",
    );
    println!("atk_wrapper_tag_every_byte: {:?}", b.tally);
}

/// Epoch and counter at 0, 1 and their largest values, and content of
/// `len_min`, around a byte boundary, at the default budget and at `len_max`
/// (above the running budget: decoding never reads the configuration, ruling
/// R7-C11 item 7). Each loads and releases under its own id; for the edges a
/// second boot releases the same id, `kept` marks it, the tick removes it,
/// and a third boot releases nothing.
pub fn field_extremes() {
    let mut b = Bench::new();
    let epoch_max = u32::try_from((1u64 << (8 * b.lay.epoch_len)) - 1).unwrap_or(u32::MAX);
    let counter_max = u32::try_from((1u64 << (8 * b.lay.counter_len)) - 1).unwrap_or(u32::MAX);
    let mut cases: Vec<(u32, u32, usize, bool)> = Vec::new();
    for epoch in [0, 1, epoch_max / 2, epoch_max] {
        for counter in [0, 1, counter_max] {
            let edge = epoch == epoch_max && counter == counter_max;
            cases.push((epoch, counter, b.d.len_min, edge));
        }
    }
    let default_budget = budget_of(&b, inbox::default_bytes().expect("the default figure"));
    for len in [
        b.d.len_min + 1,
        255,
        256,
        257,
        default_budget,
        default_budget + 1,
    ] {
        cases.push((0, 1, len, false));
    }
    cases.push((0, 1, b.d.len_max, true));
    for (epoch, counter, len, edge) in cases {
        let content: Vec<u8> = (0..len).map(|i| (i % 251) as u8 ^ 0x5a).collect();
        let hot = b.wrap(epoch, counter, &content);
        let label = format!("epoch {epoch:#x} counter {counter:#x} len {len}");
        let outcome = b.run(&hot, Expect::Load, &label);
        assert!(
            outcome != Outcome::Unplanted,
            "{label}: premise: the fixture plants the record"
        );
        if !edge {
            continue;
        }
        let id = b.dev.id(0, epoch, counter);
        let again = b.dev.reboot();
        assert!(
            again.received.len() == 1 && again.received[0].id == id,
            "{label}: expected a second boot to release the same id once; got {:?}",
            again
                .received
                .iter()
                .map(|r| r.id.clone())
                .collect::<Vec<_>>()
        );
        assert_eq!(
            b.dev.kept(&id),
            Some(true),
            "{label}: expected kept to mark the loaded body"
        );
        b.dev.tick(1);
        assert!(
            held_content(&b.dev, 0).is_none(),
            "{label}: expected the tick to remove the marked body"
        );
        let after = b.dev.reboot();
        assert!(
            after.received.is_empty(),
            "{label}: expected nothing released after the removal; got {} releases",
            after.received.len()
        );
    }
    println!("atk_wrapper_field_extremes: {:?}", b.tally);
}

/// The largest content a figure holds (draft §8.6.4), from the code's
/// `hot_bound` and the draft's fixed wrapper bytes.
fn budget_of(b: &Bench, figure: u32) -> usize {
    (figure as usize)
        .checked_sub(codec::hot_bound() + b.d.fixed)
        .expect("premise: the figure holds a body")
}

#[derive(Clone, Copy, Debug)]
enum Corrupt {
    /// Bits flipped inside the inner (version-3) bytes only (INB-R-6).
    InnerFlip,
    /// A random run of the inner bytes replaced.
    InnerSplice,
    /// The inner bytes cut short.
    InnerTrunc,
    /// Bits flipped inside the content only.
    ContentFlip,
    /// Bits flipped inside the fixed fields (tag, epoch, counter, len).
    FixedFlip,
    /// `len` set to a random value.
    LenRandom,
    /// Epoch and counter random.
    IdRandom,
    /// Bits flipped anywhere.
    AnyFlip,
}

const KINDS: [Corrupt; 8] = [
    Corrupt::InnerFlip,
    Corrupt::InnerSplice,
    Corrupt::InnerTrunc,
    Corrupt::ContentFlip,
    Corrupt::FixedFlip,
    Corrupt::LenRandom,
    Corrupt::IdRandom,
    Corrupt::AnyFlip,
];

fn flip(rng: &mut XorShift, hot: &mut [u8], from: usize, to: usize) {
    if to <= from {
        return;
    }
    for _ in 0..1 + rng.below(4) {
        let at = from + rng.below(to - from);
        hot[at] ^= 1 << rng.below(8);
    }
}

/// A fitting wrapper (its `len` is the content's length), then one seeded
/// corruption, mostly of the inner bytes (INB-R-6: "set len so the content
/// fits, then fuzz the inner bytes"). Judged by the module's rules.
pub fn structured_fuzz() {
    let mut b = Bench::new();
    let mut rng = XorShift(FUZZ_SEED);
    for n in 0..FUZZ_CASES {
        let kind = KINDS[n % KINDS.len()];
        let content_len = if rng.below(8) == 0 {
            256 + rng.below(1_400)
        } else {
            1 + rng.below(64)
        };
        let content: Vec<u8> = (0..content_len).map(|_| rng.next() as u8).collect();
        let epoch = (rng.next() & 0xffff) as u32;
        let counter = (rng.next() & 0xffff) as u32;
        let mut hot = b.wrap(epoch, counter, &content);
        let inner_at = b.d.fixed + content_len;
        let end = hot.len();
        match kind {
            Corrupt::InnerFlip => flip(&mut rng, &mut hot, inner_at, end),
            Corrupt::InnerSplice => {
                let at = inner_at + rng.below(end - inner_at);
                let run = 1 + rng.below(16).min(end - at - 1);
                for byte in &mut hot[at..at + run] {
                    *byte = rng.next() as u8;
                }
            }
            Corrupt::InnerTrunc => {
                let cut = 1 + rng.below(end - inner_at);
                hot.truncate(end - cut);
            }
            Corrupt::ContentFlip => flip(&mut rng, &mut hot, b.d.fixed, inner_at),
            Corrupt::FixedFlip => flip(&mut rng, &mut hot, 0, b.d.fixed),
            Corrupt::LenRandom => {
                let len = rng.next() & ((1u64 << (8 * b.lay.len_len)) - 1);
                b.set_len(&mut hot, len);
            }
            Corrupt::IdRandom => {
                let lay = b.lay;
                write_int(
                    &mut hot[lay.epoch_at..lay.epoch_at + lay.epoch_len],
                    rng.next(),
                );
                write_int(
                    &mut hot[lay.counter_at..lay.counter_at + lay.counter_len],
                    rng.next(),
                );
            }
            Corrupt::AnyFlip => flip(&mut rng, &mut hot, 0, end),
        }
        let label = format!(
            "seed {FUZZ_SEED:#x} case {n} {kind:?} content {content_len} record {} bytes",
            hot.len()
        );
        let outcome = b.run(&hot, Expect::Any, &label);
        assert!(
            matches!(outcome, Outcome::Loaded(_) | Outcome::Lost | Outcome::Other),
            "{label}: a record the fixture did not plant is a failure; got {outcome:?}"
        );
    }
    // ContentFlip and IdRandom leave a fitting wrapper around the untouched
    // inner bytes (draft §8.6.1: that record loads). The case count divides
    // the eight kinds evenly, so those two kinds are 2/8 of the cases.
    let min_loaded = FUZZ_CASES / KINDS.len() * 2;
    assert_eq!(
        b.tally.unplanted, 0,
        "every generated record was planted; the tally is {:?}",
        b.tally
    );
    assert_eq!(
        b.tally.loaded + b.tally.lost + b.tally.other,
        FUZZ_CASES,
        "every case was judged by the wrapper rules; the tally is {:?}",
        b.tally
    );
    assert!(
        b.tally.loaded >= min_loaded,
        "expected at least {min_loaded} well-formed wrappers to load; the tally is {:?}",
        b.tally
    );
    println!("atk_wrapper_structured_fuzz: {:?}", b.tally);
}
