//! M3 reply limiter (plan 2026-11-21, 4.2 "Limiter", `m3/limiter.rs`): line
//! 606 (Decision r3, r4) and R7-24. The schedule's numbers are read from the
//! text (`support::limiter_times_s`, `limiter_first_s`); the anomaly rules are
//! transcribed from R7-24 into `Rule` below, which the implementation must
//! match call for call.

use cairn_core::ReplyLimiter;

use crate::support::*;

const MS: u64 = 1_000;

/// The gaps of line 606: 60 s, doubling after each reply, then one hour after
/// the listed first-hour times ("at 0, 60, 180, 420, 900 and 1,860 seconds
/// ... and one per hour after").
fn gaps_ms() -> Vec<u64> {
    let times = limiter_times_s();
    assert_eq!(times[0], 0, "the first reply is at 0");
    assert_eq!(times[1], limiter_first_s(), "then one per 60 seconds");
    let mut gaps: Vec<u64> = times.windows(2).map(|w| (w[1] - w[0]) * MS).collect();
    for pair in gaps.windows(2) {
        assert_eq!(
            pair[1],
            2 * pair[0],
            "the interval doubles after each reply"
        );
    }
    gaps.push(HOUR_S * MS);
    gaps
}

/// R7-24 as written: "The limiter keeps a reference reading: the timer value
/// at the last reply, or at the last restart described here. If the timer
/// reads lower than the reference, the reference becomes the new reading and
/// the current interval is measured again from it. A second backward step is
/// compared with that reference, not with the time of the last reply. Sums
/// beyond the timer's range saturate and mean 'not yet'."
struct Rule {
    gaps: Vec<u64>,
    replies: usize,
    reference: Option<u64>,
    /// `None` before the first reply; `Some(None)` is a saturated sum ("not yet").
    next: Option<Option<u64>>,
}

impl Rule {
    fn new() -> Self {
        Self {
            gaps: gaps_ms(),
            replies: 0,
            reference: None,
            next: None,
        }
    }

    /// The current interval: the gap after the `replies`-th reply.
    fn current(&self) -> u64 {
        let i = self.replies.saturating_sub(1).min(self.gaps.len() - 1);
        self.gaps[i]
    }

    fn allow(&mut self, now: u64) -> bool {
        if let Some(reference) = self.reference {
            if now < reference {
                self.reference = Some(now);
                self.next = Some(now.checked_add(self.current()));
                return false;
            }
        }
        let due = match self.next {
            None => true,
            Some(None) => false,
            Some(Some(at)) => now >= at,
        };
        if due {
            self.replies += 1;
            self.reference = Some(now);
            self.next = Some(now.checked_add(self.current()));
        }
        due
    }
}

/// Line 606: "at most one reply per 60 seconds ... the interval doubling after
/// each such reply up to one hour"; "at most 6 replies in its first hour (at
/// 0, 60, 180, 420, 900 and 1,860 seconds) and one per hour after" (c4).
pub fn m3_limiter_schedule() {
    let times = limiter_times_s();
    for t0 in [0u64, 12_345 * MS] {
        let mut l = ReplyLimiter::new();
        let mut grants: Vec<u64> = times.iter().map(|t| t0 + t * MS).collect();
        let last = *grants.last().unwrap();
        for k in 1..=3 {
            grants.push(last + k * HOUR_S * MS);
        }
        let mut prev: Option<u64> = None;
        for g in grants {
            if let Some(p) = prev {
                let mut probe = p + 1;
                while probe < g {
                    assert!(!l.allow(probe), "refused at {probe} ms (next grant {g})");
                    probe += 10 * MS + 7;
                }
                assert!(!l.allow(g - 1), "refused 1 ms before {g}");
            }
            assert!(l.allow(g), "granted at {} s after the first", (g - t0) / MS);
            assert!(!l.allow(g), "a repeated reading at {g} grants nothing");
            prev = Some(g);
        }
    }
}

fn lcg(state: &mut u64) -> u64 {
    *state = state
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *state >> 11
}

/// R7-24 (f10, f10b, c3): repeated, decreasing and wrapping readings never
/// panic and never grant more than the schedule; after a backward step a grant
/// comes exactly one current interval after the new reading (at most one
/// interval, and never sooner). Checked call for call against `Rule`.
pub fn m3_timer_anomalies() {
    let first = limiter_first_s() * MS;
    // f10: a backward step after the first reply.
    let mut l = ReplyLimiter::new();
    assert!(l.allow(500 * MS));
    assert!(!l.allow(100 * MS), "a backward reading grants nothing");
    assert!(
        !l.allow(100 * MS + first - 1),
        "not sooner than one interval after it"
    );
    assert!(
        l.allow(100 * MS + first),
        "at most one current interval after it"
    );
    // f10b, c3: wrapping.
    let mut l = ReplyLimiter::new();
    assert!(l.allow(u64::MAX - 10));
    assert!(!l.allow(u64::MAX), "a saturated sum means not yet");
    assert!(!l.allow(3), "wrapped reading");
    assert!(!l.allow(3 + first - 1));
    assert!(l.allow(3 + first), "one interval after the wrapped reading");
    // Seeded walks with every kind of anomaly, against the transcription.
    for seed in 1..=40u64 {
        let mut state = seed;
        let mut l = ReplyLimiter::new();
        let mut rule = Rule::new();
        let mut now: u64 = lcg(&mut state) % (10_000 * MS);
        for step in 0..2_000 {
            now = match lcg(&mut state) % 10 {
                0 => now,
                1 => now.saturating_sub(lcg(&mut state) % (900 * MS)),
                2 => lcg(&mut state) % (50 * MS),
                3 => u64::MAX - lcg(&mut state) % (100 * MS),
                4 => now.wrapping_add(lcg(&mut state) % (8_000 * MS)),
                _ => now.saturating_add(lcg(&mut state) % (400 * MS)),
            };
            assert_eq!(
                l.allow(now),
                rule.allow(now),
                "seed {seed} step {step} reading {now}"
            );
        }
    }
}

/// R7-24: "A second backward step is compared with that reference, not with
/// the time of the last reply."
pub fn m3_timer_two_backward_steps() {
    let first = limiter_first_s() * MS;
    let mut l = ReplyLimiter::new();
    assert!(l.allow(1_000 * MS), "first reply");
    assert!(!l.allow(500 * MS), "first backward step: reference 500 s");
    // 700 s is below the last reply but above the reference: not a backward
    // step, and one interval after the reference has passed.
    assert!(
        l.allow(700 * MS),
        "measured from the reference set by the first step"
    );
    let mut l = ReplyLimiter::new();
    assert!(l.allow(1_000 * MS));
    assert!(!l.allow(500 * MS));
    assert!(!l.allow(300 * MS), "second backward step: reference 300 s");
    assert!(!l.allow(300 * MS + first - 1));
    assert!(
        l.allow(300 * MS + first),
        "one interval after the second step"
    );
}

/// The flagged RESYNC of I at `block` that R keeps (`k = block`).
fn flagged(block: u32) -> Vec<u8> {
    resync("i2r", fields(block, 0, true))
}

/// RESYNC frames released by R in a call.
fn replies(out: &cairn_core::Released) -> usize {
    out.frames
        .iter()
        .filter(|f| matches!(seen("r2i", f), Seen::Resync { .. }))
        .count()
}

/// Line 606: replies to a retransmission of the kept entry are rate-limited
/// and the limit is "reset to 60 seconds when any other authenticated frame
/// from the peer is accepted"; R7-03 / f12: a fresh RESYNC included; G13: a
/// reopened kept RESYNC does not reset it.
pub fn m3_limiter_resets_on_other_frame() {
    let first = limiter_first_s() * MS;
    let mut pr = pair();
    let k1 = flagged(5);
    let out = must(pr.r.recv_at(&k1, 0), "fresh flagged RESYNC(5)");
    assert_eq!(
        replies(&out),
        1,
        "a fresh flagged RESYNC is answered at once"
    );
    let mut t = 10 * MS;
    let reopen = |pr: &mut Pair, frame: &[u8], at: u64| {
        replies(&must(pr.r.recv_at(frame, at), "reopened kept RESYNC"))
    };
    assert_eq!(reopen(&mut pr, &k1, t), 1, "first reply to the kept entry");
    assert_eq!(reopen(&mut pr, &k1, t + first / 2), 0, "within 60 s");
    t += first;
    assert_eq!(reopen(&mut pr, &k1, t), 1, "60 s later");
    assert_eq!(
        reopen(&mut pr, &k1, t + first),
        0,
        "the interval is now 120 s"
    );
    // A message frame of I from block 0 (a skipped key after the jump to 5,
    // below k) is accepted: the limiter resets; k stays (R7-29).
    let late = data("i2r", 0, 3, b"late");
    let out = must(pr.r.recv_at(&late, t + first + 1), "late DATA");
    assert!(out.deliver.is_some(), "the late DATA is delivered");
    assert_eq!(pr.r.stored().hot.recv_resync.kept, 5, "k stays (R7-29)");
    assert_eq!(
        reopen(&mut pr, &k1, t + first + 2),
        1,
        "reset: granted at once"
    );
    assert_eq!(reopen(&mut pr, &k1, t + first + 3), 0, "then 60 s again");
    // A fresh RESYNC (f12) resets it too; its own reply is not limited.
    let t2 = t + 2 * first;
    let k2 = flagged(6);
    assert_eq!(replies(&must(pr.r.recv_at(&k2, t2), "fresh RESYNC(6)")), 1);
    assert_eq!(
        reopen(&mut pr, &k2, t2 + 1),
        1,
        "after the fresh RESYNC: granted at once"
    );
    assert_eq!(reopen(&mut pr, &k2, t2 + 2), 0);
    // Reopening the kept entry does not reset the limiter.
    assert_eq!(reopen(&mut pr, &k2, t2 + first + 1), 1, "60 s after");
    assert_eq!(
        reopen(&mut pr, &k2, t2 + first + 2),
        0,
        "a reopen is not 'any other frame'"
    );
}

/// Line 606 Decision r4: "the limiter state lives in RAM only; it is not part
/// of any store record and restarts at 60 seconds when the node boots" (S3).
pub fn m3_limiter_ram_only() {
    let first = limiter_first_s() * MS;
    let mut pr = pair();
    let k1 = flagged(5);
    must(pr.r.recv_at(&k1, 0), "fresh flagged RESYNC(5)");
    let before = (pr.r.encoded(), pr.r.records(), pr.r.mutations());
    let mut granted = 0;
    for (n, at) in [10 * MS, 20 * MS, 10 * MS + first, 10 * MS + first + 5]
        .into_iter()
        .enumerate()
    {
        granted += replies(&must(pr.r.recv_at(&k1, at), "reopen"));
        let now = (pr.r.encoded(), pr.r.records(), pr.r.mutations());
        assert!(
            now == before,
            "limiter grants and refusals change no stored byte (call {n})"
        );
    }
    assert_eq!(granted, 2, "granted at 10 s and 70 s");
    // Reboot; a stored limiter would refuse until 190 s.
    must(pr.r.reboot(), "load");
    assert_eq!(pr.r.stored().hot.recv_resync.kept, 5, "k is stored");
    let at = 10 * MS + first + 10;
    assert_eq!(
        replies(&must(pr.r.recv_at(&k1, at), "reopen after boot")),
        1,
        "restarted: granted"
    );
    assert_eq!(
        replies(&must(pr.r.recv_at(&k1, at + first - 1), "reopen")),
        0
    );
    assert_eq!(
        replies(&must(pr.r.recv_at(&k1, at + first), "reopen")),
        1,
        "first interval 60 s"
    );
}
