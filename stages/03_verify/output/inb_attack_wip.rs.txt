//! ATK-INB: attacks on receipt-durable delivery (R7-C11) through the public
//! API and the bytes of a stored record. A failing test is a finding.
//! The frozen fixtures under `inb/` are included read-only.
#![forbid(unsafe_code)]

mod api {
    pub use cairn_core::node::Disposition;
    use cairn_core::node::{Node, Output};
    use cairn_primitives::Entropy;
    use cairn_store::Medium;

    pub fn receive<M: Medium, E: Entropy>(
        node: &mut Node<M, E>,
        frame: &[u8],
    ) -> (Vec<Output>, Option<Disposition>) {
        let (outputs, disposition) = node.on_carrier_with_disposition(frame);
        (outputs, Some(disposition))
    }

    pub fn name(disposition: Disposition) -> &'static str {
        match disposition {
            Disposition::Accepted => "Accepted",
            Disposition::NoTag => "NoTag",
            Disposition::Kept => "Kept",
            Disposition::NotCommitted => "NotCommitted",
        }
    }
}
#[path = "f0/support.rs"]
#[allow(dead_code, unused_imports)]
mod f0s;
#[path = "inb/api.rs"]
mod inbox;
#[path = "m3/support.rs"]
#[allow(dead_code, unused_imports)]
mod m3s;
#[path = "m4a/support.rs"]
#[allow(dead_code, unused_imports)]
mod m4as;
#[path = "s1a/support.rs"]
#[allow(dead_code, unused_imports)]
mod s1as;
#[path = "inb/support.rs"]
mod support;

use std::collections::BTreeMap;
use std::panic::AssertUnwindSafe;

use cairn_core::node::{Disposition, NodeConfig, Status};
use cairn_core::codec;

use inbox::Rel;
use support::{stored_hot, Dev, Draft, XorShift, PROFILE};

/// Deterministic stream for the wrapper fuzz. The case index plus this seed
/// is the reproduction.
const FUZZ_SEED: u64 = 0xA7C0_1B06;
const FUZZ_CASES: usize = 2_004;

#[derive(Clone, Copy, Debug)]
enum Corrupt {
    Flip,
    Trunc,
    LenPlus,
    LenMinus,
    LenMax,
    IdRandom,
}

const KINDS: [Corrupt; 6] = [
    Corrupt::Flip,
    Corrupt::Trunc,
    Corrupt::LenPlus,
    Corrupt::LenMinus,
    Corrupt::LenMax,
    Corrupt::IdRandom,
];

struct Layout {
    epoch_at: usize,
    epoch_len: usize,
    counter_at: usize,
    counter_len: usize,
    len_at: usize,
    len_len: usize,
}

fn layout(d: &Draft) -> Layout {
    let mut at = 0;
    let mut lay = Layout {
        epoch_at: 0,
        epoch_len: 0,
        counter_at: 0,
        counter_len: 0,
        len_at: 0,
        len_len: 0,
    };
    for (name, width) in &d.fixed_fields {
        match name.as_str() {
            "epoch" => {
                lay.epoch_at = at;
                lay.epoch_len = *width;
            }
            "counter" => {
                lay.counter_at = at;
                lay.counter_len = *width;
            }
            "len" => {
                lay.len_at = at;
                lay.len_len = *width;
            }
            _ => {}
        }
        at += width;
    }
    assert_eq!(at, d.fixed, "wrapper fields cover the fixed prefix");
    lay
}

fn read_int(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .fold(0usize, |acc, byte| (acc << 8) | usize::from(*byte))
}

fn write_int(dest: &mut [u8], value: usize) {
    let mut rest = value;
    for slot in dest.iter_mut().rev() {
        *slot = rest as u8;
        rest >>= 8;
    }
}

/// The body a fitting 0x83 record stores: `len` in range and inside the
/// buffer. `None` when the wrapper does not name such a body.
struct StoredBody {
    epoch: u32,
    counter: u32,
    content: Vec<u8>,
}

fn stored_body(d: &Draft, lay: &Layout, hot: &[u8]) -> Option<StoredBody> {
    if hot.first() != Some(&d.tag) || hot.len() < d.fixed {
        return None;
    }
    let len = read_int(&hot[lay.len_at..lay.len_at + lay.len_len]);
    if len == 0 || len > d.len_max {
        return None;
    }
    let end = d.fixed.checked_add(len)?;
    if end > hot.len() {
        return None;
    }
    let epoch = read_int(&hot[lay.epoch_at..lay.epoch_at + lay.epoch_len]);
    let counter = read_int(&hot[lay.counter_at..lay.counter_at + lay.counter_len]);
    Some(StoredBody {
        epoch: u32::try_from(epoch).ok()?,
        counter: u32::try_from(counter).ok()?,
        content: hot[d.fixed..end].to_vec(),
    })
}

fn plain_pair(dev: &mut Dev) -> (Vec<u8>, Vec<u8>) {
    let (hot, cold) = dev.records(0);
    assert_eq!(
        hot.first().copied(),
        Some(codec::HOT_VERSION),
        "the untouched record is the codec's"
    );
    (hot, cold)
}

fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else {
        "non-string panic".to_string()
    }
}

/// INB-R-6, first half. A 0x83 record whose `len` fits, then one corruption.
/// Boot never panics. The session loads that exact stored body, or it is
/// shown lost (S-02). A released body is the stored one.
#[test]
fn atk_wrapper_structured_fuzz() {
    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let draft = dev.d.clone();
    let lay = layout(&draft);
    let (inner, cold) = plain_pair(&mut dev);
    let mut rng = XorShift(FUZZ_SEED);
    for n in 0..FUZZ_CASES {
        let kind = KINDS[n % KINDS.len()];
        let content_len = 2 + rng.below(22);
        let mut content = vec![0u8; content_len];
        for byte in &mut content {
            *byte = rng.next() as u8;
        }
        let epoch = u32::try_from(rng.next() & 0xffff).unwrap_or(0);
        let counter = u32::try_from(rng.next() & 0xffff).unwrap_or(1);
        let mut hot = draft.wrap(epoch, counter, content.len(), &content, &inner);
        match kind {
            Corrupt::Flip => {
                let flips = 1 + rng.below(4);
                for _ in 0..flips {
                    let at = rng.below(hot.len());
                    hot[at] ^= 1 << rng.below(8);
                }
            }
            Corrupt::Trunc => {
                hot.pop();
            }
            Corrupt::LenPlus => {
                let len = read_int(&hot[lay.len_at..lay.len_at + lay.len_len]).saturating_add(1);
                write_int(&mut hot[lay.len_at..lay.len_at + lay.len_len], len);
            }
            Corrupt::LenMinus => {
                let len = read_int(&hot[lay.len_at..lay.len_at + lay.len_len]);
                write_int(
                    &mut hot[lay.len_at..lay.len_at + lay.len_len],
                    len.saturating_sub(1),
                );
            }
            Corrupt::LenMax => {
                write_int(&mut hot[lay.len_at..lay.len_at + lay.len_len], draft.len_max);
            }
            Corrupt::IdRandom => {
                write_int(
                    &mut hot[lay.epoch_at..lay.epoch_at + lay.epoch_len],
                    usize::try_from(rng.next()).unwrap_or(0),
                );
                write_int(
                    &mut hot[lay.counter_at..lay.counter_at + lay.counter_len],
                    usize::try_from(rng.next()).unwrap_or(0),
                );
            }
        }
        let label = format!("seed {FUZZ_SEED:#x} case {n} {kind:?} hot {} bytes", hot.len());
        let stored = stored_body(&draft, &lay, &hot);
        let booted = std::panic::catch_unwind(AssertUnwindSafe(|| {
            dev.replace_hot(0, &hot, Some(&cold))
        }));
        let booted = match booted {
            Ok(result) => result,
            Err(payload) => {
                let text = panic_text(payload);
                if text.contains("premise:") {
                    dev = Dev::open_i(inbox::on(PROFILE), 1);
                    let again = std::panic::catch_unwind(AssertUnwindSafe(|| {
                        dev.replace_hot(0, &hot, Some(&cold))
                    }));
                    match again {
                        Ok(result) => result,
                        Err(payload) => panic!("{label}: panic on boot: {}", panic_text(payload)),
                    }
                } else {
                    panic!("{label}: panic on boot: {text}");
                }
            }
        };
        let got = booted.unwrap_or_else(|error| {
            panic!("{label}: boot failed ({error:?}) instead of loading or S-02")
        });
        assert!(
            got.delivered.is_empty(),
            "{label}: a boot delivered a body: {:?}",
            got.delivered
        );
        match &stored {
            Some(body) if !got.received.is_empty() => {
                assert_eq!(got.received.len(), 1, "{label}: more than one release");
                assert_eq!(
                    got.received[0].body, body.content,
                    "{label}: released a body that differs from the stored bytes"
                );
                assert_eq!(
                    got.received[0].id,
                    dev.id(0, body.epoch, body.counter),
                    "{label}: the id is not the wrapper's epoch and counter"
                );
                assert!(
                    !got.has(Status::SessionLost),
                    "{label}: loaded the body and also showed the session lost"
                );
            }
            Some(_) => {
                assert!(
                    got.has(Status::SessionLost),
                    "{label}: fitting 0x83 released nothing and was not S-02: {:?}",
                    got.out
                );
            }
            None if hot.first() == Some(&draft.tag) => {
                assert!(
                    got.received.is_empty(),
                    "{label}: a malformed 0x83 released {:?}",
                    got.received
                );
                assert!(
                    got.has(Status::SessionLost),
                    "{label}: malformed 0x83 was not shown lost: {:?}",
                    got.out
                );
            }
            None => {
                assert!(
                    got.received.is_empty(),
                    "{label}: a record without the wrapper released {:?}",
                    got.received
                );
            }
        }
    }
}

fn tag_frame(ty: u8, tag: [u8; 4], rest: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(1 + tag.len() + rest.len());
    frame.push(ty);
    frame.extend_from_slice(&tag);
    frame.extend_from_slice(rest);
    frame
}

fn body_eq(dev: &Dev, content: &[u8]) -> bool {
    match stored_hot(&dev.flash, 0) {
        Some(hot) => stored_body(&dev.d, &layout(&dev.d), &hot)
            .is_some_and(|body| body.content == content),
        None => false,
    }
}

/// INB-R-6, second half. Frames that carry a tag the session holds, while
/// an unmarked body sits there. Random and replayed frames leave that body
/// alone and release nothing of themselves. After `kept`, the next authentic
/// frame is received once.
#[test]
fn atk_held_tag_frames_leave_the_body() {
    let secret = b"unmarked body under attack";
    let next_body = b"authentic next";
    let mut dev = Dev::holding(inbox::on(PROFILE), secret);
    let id = dev.id_at(0, 0, 1);
    let authentic = dev.user(2, next_body);
    let original = dev.user(1, secret);
    let mut rng = XorShift(0x71A6_7A65);
    let mut frames = vec![authentic.clone(), original.clone()];
    for i in 2..8u8 {
        let tag = m3s::msg_tag(dev.peer_dir(), 0, i);
        let entry = m3s::msg_entry(dev.peer_dir(), 0, i);
        let mut plain = vec![dev.k.user_type];
        let n = rng.below(24);
        plain.extend((0..n).map(|_| rng.next() as u8));
        frames.push(m3s::raw_frame(&entry, dev.k.data, &plain));
        let rest_len = rng.below(PROFILE.max_frame);
        let rest: Vec<u8> = (0..rest_len).map(|_| rng.next() as u8).collect();
        frames.push(tag_frame(dev.k.data, tag, &rest));
        frames.push(tag_frame(dev.k.unknown_frame, tag, &rest[..rest.len().min(8)]));
    }
    let mut oversize = tag_frame(
        dev.k.data,
        m3s::msg_tag(dev.peer_dir(), 0, 2),
        &vec![0u8; PROFILE.max_frame],
    );
    oversize.truncate(PROFILE.max_frame + 1);
    frames.push(oversize);
    for _ in 0..8 {
        frames.push(authentic.clone());
    }
    for (n, frame) in frames.iter().enumerate() {
        let got = dev.offer(frame);
        assert!(
            got.received.is_empty() && got.delivered.is_empty(),
            "frame {n}: Deliver/Received while unmarked: {:?}",
            got.out
        );
        assert!(
            got.trials == 0,
            "frame {n}: an AEAD trial while an unmarked body is held"
        );
        assert!(
            body_eq(&dev, secret),
            "frame {n}: the held body changed"
        );
    }
    assert_eq!(
        dev.offer(&authentic).disposition,
        Some(Disposition::Kept),
        "the authentic next frame is refused while unmarked"
    );
    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, secret, &id, "the body survived the frames");
    assert_eq!(dev.kept(&id), Some(true), "kept marks the surviving body");
    let got = dev.receive(&authentic, 0, next_body, &dev.id_at(0, 0, 2), "after kept");
    assert_eq!(got.received.len(), 1, "the authentic frame is received once");
    let again = dev.offer(&authentic);
    assert!(
        again.received.is_empty() && again.delivered.is_empty(),
        "the authentic frame was delivered twice: {:?}",
        again.out
    );
}

#[derive(Default)]
struct Ledger {
    by_id: BTreeMap<Vec<u8>, Vec<u8>>,
    by_body: BTreeMap<Vec<u8>, Vec<u8>>,
}

impl Ledger {
    fn note(&mut self, rels: &[Rel], what: &str) {
        for rel in rels {
            if let Some(old) = self.by_id.get(&rel.id) {
                assert_eq!(old, &rel.body, "{what}: one id, two bodies");
            } else {
                self.by_id.insert(rel.id.clone(), rel.body.clone());
            }
            if let Some(old_id) = self.by_body.get(&rel.body) {
                assert_eq!(old_id, &rel.id, "{what}: one body, two ids");
            } else {
                self.by_body.insert(rel.body.clone(), rel.id.clone());
            }
        }
    }
}

fn receipt_span() -> u64 {
    let content = b"atk-once";
    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let frame = dev.user(1, content);
    let start = dev.mutations();
    let got = dev.offer(&frame);
    assert_eq!(got.disposition, Some(Disposition::Accepted), "uncut receipt");
    let steps = dev.mutations() - start;
    assert!(steps > 0, "the receipt mutates");
    steps
}

fn tick_span() -> u64 {
    let mut dev = Dev::holding(inbox::on(PROFILE), b"atk-once");
    assert_eq!(dev.kept(&dev.id_at(0, 0, 1)), Some(true));
    let start = dev.mutations();
    dev.tick(1);
    let steps = dev.mutations() - start;
    assert!(steps > 0, "the tick removal mutates");
    steps
}

/// One receipt, a reboot, `kept`, and the tick removal. `cut_receipt` and
/// `cut_tick` are mutation offsets inside those calls, torn or not.
fn sequence(what: &str, cut_receipt: Option<(u64, bool)>, cut_tick: Option<(u64, bool)>) {
    let content = b"atk-once";
    let mut dev = Dev::open_i(inbox::on(PROFILE), 1);
    let frame = dev.user(1, content);
    let expect_id = dev.id_at(0, 0, 1);
    if let Some((k, torn)) = cut_receipt {
        let at = dev.mutations();
        dev.flash.fail_at(at + k, torn);
    }
    let got = dev.offer(&frame);
    let mut ledger = Ledger::default();
    ledger.note(&got.received, &format!("{what}: receipt"));
    if got.disposition == Some(Disposition::Accepted) {
        assert!(
            got.received.iter().any(|rel| rel.body == content),
            "{what}: Accepted released no body"
        );
    }
    let boot = dev.reboot();
    ledger.note(&boot.received, &format!("{what}: reboot"));
    let Some(id) = ledger.by_body.get(content.as_slice()).cloned() else {
        assert_eq!(dev.kept(&expect_id), Some(false), "{what}: kept invented a body");
        let tick = dev.tick(1);
        ledger.note(&tick.received, &format!("{what}: tick with nothing held"));
        assert!(
            ledger.by_body.get(content.as_slice()).is_none(),
            "{what}: a body appeared without a durable receipt"
        );
        return;
    };
    assert_eq!(id, expect_id, "{what}: the body was released under another id");
    assert_eq!(dev.kept(&id), Some(true), "{what}: kept");
    if let Some((k, torn)) = cut_tick {
        let at = dev.mutations();
        dev.flash.fail_at(at + k, torn);
    }
    let tick = dev.tick(1);
    ledger.note(&tick.received, &format!("{what}: tick"));
    let still = body_eq(&dev, content);
    let after = dev.reboot();
    if still {
        ledger.note(&after.received, &format!("{what}: reboot, body still stored"));
        assert_eq!(
            ledger.by_body.get(content.as_slice()),
            Some(&id),
            "{what}: the stored body changed id"
        );
    } else {
        assert!(
            after
                .received
                .iter()
                .all(|rel| rel.id != id && rel.body != content)
                && after.delivered.iter().all(|body| body != content),
            "{what}: released after the removal commit reached the medium: {:?}",
            after.out
        );
    }
}

/// Every cut of a receipt and of the tick that removes the marked body.
/// The same id is never released after that removal has reached the medium,
/// and one body never appears under two ids.
#[test]
fn atk_no_second_release_across_cuts() {
    let receipt = receipt_span();
    let tick = tick_span();
    sequence("uncut", None, None);
    for k in 0..receipt {
        for torn in [false, true] {
            sequence(&format!("receipt cut {k} of {receipt} torn {torn}"), Some((k, torn)), None);
        }
    }
    for k in 0..tick {
        for torn in [false, true] {
            sequence(&format!("tick cut {k} of {tick} torn {torn}"), None, Some((k, torn)));
        }
    }
}

fn held_content(dev: &Dev) -> Option<Vec<u8>> {
    stored_hot(&dev.flash, 0).and_then(|hot| stored_body(&dev.d, &layout(&dev.d), &hot).map(|b| b.content))
}

/// `kept` with a wrong id, a stale id after reboot, the same id twice, and
/// another session's id. The wrong body is never marked, and an unmarked
/// body is never removed.
#[test]
fn atk_kept_misuse_marks_nothing_else() {
    let secret = b"only this body";
    let mut dev = Dev::open_i(inbox::on(PROFILE), 2);
    let frame = dev.user(1, secret);
    let id = dev.id_at(0, 0, 1);
    dev.receive(&frame, 0, secret, &id, "session 0 holds the body");
    let other = dev.id_at(1, 0, 1);
    let mut wrong = id.clone();
    let last = wrong.len() - 1;
    wrong[last] ^= 0xff;

    for (name, bad) in [("a wrong id", wrong), ("another session's id", other)] {
        assert_eq!(dev.kept(&bad), Some(false), "{name}: NotHeld");
        assert_eq!(held_content(&dev), Some(secret.to_vec()), "{name}: body changed");
        dev.tick(1);
        assert_eq!(
            held_content(&dev),
            Some(secret.to_vec()),
            "{name}: an unmarked body was removed"
        );
        assert_eq!(
            dev.offer(&dev.user(2, b"still stalled")).disposition,
            Some(Disposition::Kept),
            "{name}: the session was no longer stalled"
        );
    }

    assert_eq!(dev.kept(&id), Some(true), "the real id marks");
    assert_eq!(dev.kept(&id), Some(true), "the same id a second time stays marked");
    assert_eq!(
        held_content(&dev),
        Some(secret.to_vec()),
        "the second kept removed the body"
    );
    dev.tick(1);
    assert!(held_content(&dev).is_none(), "the marked body is removed by the tick");
    let boot = dev.reboot();
    assert!(boot.received.is_empty(), "nothing released after removal");
    assert_eq!(dev.kept(&id), Some(false), "the removed id is stale after reboot");

    let second = b"after the stale id";
    let id2 = dev.id_at(0, 0, 2);
    dev.receive(&dev.user(2, second), 0, second, &id2, "a later body");
    assert_eq!(dev.kept(&id), Some(false), "the stale id does not mark the new body");
    assert_eq!(held_content(&dev), Some(second.to_vec()));
    dev.tick(1);
    assert_eq!(
        held_content(&dev),
        Some(second.to_vec()),
        "the stale id caused the new unmarked body to be removed"
    );

    let boot = dev.reboot();
    dev.expect_release(&boot.received, 0, second, &id2, "reboot of the new body");
    let mut stale = id2.clone();
    stale[stale.len() - 1] ^= 0x5a;
    assert_eq!(dev.kept(&stale), Some(false), "a stale id after reboot");
    assert_eq!(held_content(&dev), Some(second.to_vec()));
    dev.tick(1);
    assert_eq!(held_content(&dev), Some(second.to_vec()));
    assert_eq!(dev.kept(&id2), Some(true), "the id from the reboot still marks it");
}

fn budget_of(dev: &Dev, slot: u32) -> usize {
    (slot as usize)
        .checked_sub(codec::hot_bound() + dev.d.fixed)
        .expect("the slot figure holds a body")
}

/// Exactly the budget is held. One byte over is H-01 (`Deliver`, `NotHeld`,
/// not held). A 0-length user content is refused (M-06): not held, not
/// delivered, the same outputs as the inbox-off twin.
#[test]
fn atk_budget_edges() {
    let probe = Dev::i(NodeConfig::new(PROFILE));
    let figure = (codec::hot_bound() + probe.d.fixed + 20) as u32;
    let limit = budget_of(&probe, figure);
    assert!(
        probe.largest_content(&PROFILE) > limit,
        "the profile can carry a content above this budget"
    );
    drop(probe);
    let config = inbox::on_with(PROFILE, figure);

    let mut at = Dev::open_i(config, 1);
    let exact = vec![0x41; limit];
    let id = at.id_at(0, 0, 1);
    at.receive(&at.user(1, &exact), 0, &exact, &id, "exactly the budget");
    assert!(at.held(0).is_some_and(|w| w.content == exact));
    assert!(at.stored(0).len() <= figure as usize, "the record exceeds the figure");

    let mut over = Dev::open_i(config, 1);
    let extra = vec![0x4f; limit + 1];
    let got = over.offer(&over.user(1, &extra));
    assert_eq!(got.disposition, Some(Disposition::Accepted));
    assert!(got.received.is_empty(), "above the budget, not Received");
    assert_eq!(got.delivered, vec![extra.clone()], "H-01 delivers the body");
    assert_eq!(
        support::shows_count(&got.out, inbox::not_held()),
        1,
        "H-01 shows NotHeld once: {:?}",
        got.out
    );
    assert!(over.held(0).is_none(), "above the budget, not held");

    let mut on = Dev::open_i(inbox::on(PROFILE), 1);
    let mut off = Dev::open_i(NodeConfig::new(PROFILE), 1);
    let empty = on.user(1, b"");
    let a = on.offer(&empty);
    let b = off.offer(&off.user(1, b""));
    assert!(a.received.is_empty(), "0-length content is not held");
    assert!(a.delivered.is_empty(), "0-length content is not delivered");
    assert!(on.held(0).is_none(), "0-length content left a body");
    assert_eq!(
        support::shows_count(&a.out, inbox::not_held()),
        0,
        "0-length content is not H-01"
    );
    assert_eq!(a.disposition, b.disposition, "0-length matches the inbox-off refusal");
    assert_eq!(a.out, b.out, "0-length outputs match the inbox-off twin");
    assert_ne!(
        on.stored(0).first().copied(),
        Some(on.d.tag),
        "0-length content was wrapped"
    );
}
