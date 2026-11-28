//! Units of the relay (draft section 4.3, plan unit S1-U1): one unit per ordered
//! check of each request, then the store, quota, sequence and crash behaviour.
//! Requests are built and responses parsed by `support`, from the draft's tables.
#![allow(clippy::too_many_lines)]

use cairn_relay::{CrashPoint, Policy, RelayError};

use crate::support::*;

const CL: u16 = 212;

fn fx() -> Fx {
    Fx::new()
}

fn state(f: &Fx) -> Vec<cairn_relay::QueueRecord> {
    f.r.store().snapshot()
}

/// A request is refused with `want` and the relay's stored state does not change.
fn refused(f: &mut Fx, request: &[u8], want: Resp, why: &str) {
    let before = state(f);
    let answer = f.call(request, CL as usize);
    assert_eq!(answer, want, "{why}");
    assert_eq!(state(f), before, "{why}: the state must not change");
}

fn flip_at(bytes: &[u8], at: usize) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[at] ^= 0x01;
    out
}

// -------------------------------------------------------------------- any request

pub fn s1_relay_any_request_unknown_operation_is_size() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let ops = [
        f.w.create.op(),
        f.w.put.op(),
        f.w.fetch.op(),
        f.w.delete.op(),
    ];
    // 0x05 and 0x06 are CLOSE and DESTROY (draft 4.2), left out of this unit.
    let unknown: Vec<u8> = (0u8..=255)
        .filter(|b| !ops.contains(b) && !(0x05..=0x06).contains(b))
        .collect();
    assert!(unknown.len() > 200);
    for op in [
        unknown[0],
        unknown[1],
        unknown[unknown.len() / 2],
        *unknown.last().unwrap(),
    ] {
        for tail in [0usize, 1, 48, 49, 77, 78, 300] {
            let mut request = vec![op];
            request.extend(pattern(3, tail));
            refused(
                &mut f,
                &request,
                Resp::Size,
                &format!("op {op:#04x} with {tail} more bytes"),
            );
        }
    }
    refused(&mut f, &[], Resp::Size, "an empty request");
    let _ = q;
}

pub fn s1_relay_any_request_shorter_than_its_fixed_part_is_size() {
    let mut f = fx();
    let q = f.queue(2, CL, 8);
    for (name, op, fixed) in [
        ("CREATE", f.w.create.op(), f.w.create.fixed()),
        ("PUT", f.w.put.op(), f.w.put.fixed()),
        ("FETCH", f.w.fetch.op(), f.w.fetch.fixed()),
        ("DELETE", f.w.delete.op(), f.w.delete.fixed()),
    ] {
        for len in [1, fixed / 2, fixed - 1] {
            let mut request = vec![op];
            request.extend(pattern(9, len - 1));
            refused(
                &mut f,
                &request,
                Resp::Size,
                &format!("{name} of {len} bytes (fixed part {fixed})"),
            );
        }
    }
    // A request shorter than its fixed part is SIZE even with a valid queue's identifier in it.
    let mut put = f.w.put_bytes(&q.send_id, &q.send_cap(), &q.cell(1, 40));
    put.truncate(f.w.put.fixed() - 1);
    refused(&mut f, &put, Resp::Size, "a PUT cut inside its capability");
}

// -------------------------------------------------------------------------- CREATE

pub fn s1_relay_create_makes_a_queue_and_answers_created() {
    let mut f = fx();
    let commits = f.r.store().commit_count();
    let q = f.queue(1, CL, 8);
    assert_eq!(
        f.r.store().commit_count(),
        commits + 1,
        "one commit for one CREATE"
    );
    let rec = f.record(&q);
    assert_ne!(q.recv_id, q.send_id, "two independent identifiers");
    assert_eq!((rec.recv_id, rec.send_id), (q.recv_id, q.send_id));
    assert_eq!((rec.cell_len, rec.quota_cells), (CL, 8));
    assert_eq!((rec.retention_s, rec.lifetime_s), (RETENTION_S, LIFETIME_S));
    assert_eq!(rec.recv_verifier, q.ind.recv_verifier_of(&q.recv_cap));
    assert_eq!(rec.send_verifier, q.ind.send_verifier());
    assert_eq!(rec.next_seq, f.w.first_seq);
    assert!(rec.cells.is_empty());
    // The answer carries what was stored.
    let request = f.w.create_bytes(&q.create_req(RETENTION_S, LIFETIME_S));
    match f.call(&request, CL as usize) {
        Resp::Created {
            recv_id,
            send_id,
            cell_len,
            quota,
            retention,
            lifetime,
        } => {
            assert_eq!(
                (recv_id, send_id, cell_len, quota, retention, lifetime),
                (q.recv_id, q.send_id, CL, 8, RETENTION_S, LIFETIME_S)
            );
        }
        other => panic!("{other:?}"),
    }
}

pub fn s1_relay_create_ids_are_independent_draws() {
    let mut f = fx();
    let a = f.queue(1, CL, 8);
    let b = f.queue(2, CL, 8);
    let ids = [a.recv_id, a.send_id, b.recv_id, b.send_id];
    for i in 0..4 {
        for j in i + 1..4 {
            assert_ne!(ids[i], ids[j], "identifiers {i} and {j}");
        }
    }
}

/// C1: token_len above the maximum, or a length other than fixed + token_len: SIZE.
pub fn s1_relay_create_c1_token_and_length() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let mut other = q.clone();
    other.n = 2;
    let w = Wire::read();
    let fresh = |token: Vec<u8>| -> Vec<u8> {
        let ind = Indep::new(arr(&pattern(40, 32)));
        let recv_cap: [u8; 32] = arr(&pattern(41, 32));
        w.create_bytes(&CreateReq {
            recv_verifier: ind.recv_verifier_of(&recv_cap),
            send_verifier: ind.send_verifier(),
            cell_len: CL,
            quota: 8,
            retention: RETENTION_S,
            lifetime: LIFETIME_S,
            token,
        })
    };
    let max = f.w.token_max;
    let at = f.w.create.offset("token_len");
    // token_len above the maximum, with a consistent length.
    let mut over = fresh(pattern(1, max + 1));
    over[at] = (max + 1) as u8;
    refused(&mut f, &over, Resp::Size, "token_len above the maximum");
    // The length byte lies in both directions.
    let mut claims_more = fresh(pattern(1, 3));
    claims_more[at] = 4;
    refused(
        &mut f,
        &claims_more,
        Resp::Size,
        "token_len 4, 3 token bytes",
    );
    let mut claims_less = fresh(pattern(1, 3));
    claims_less[at] = 2;
    refused(
        &mut f,
        &claims_less,
        Resp::Size,
        "token_len 2, 3 token bytes",
    );
    let mut trailing = fresh(Vec::new());
    trailing.push(0);
    refused(&mut f, &trailing, Resp::Size, "a byte after an empty token");
    // The maximum token itself is fine.
    let ok = fresh(pattern(1, max));
    assert!(
        matches!(f.call(&ok, CL as usize), Resp::Created { .. }),
        "token of the maximum length"
    );
}

/// C2: cell_len below the smallest, or quota, retention or lifetime 0: SIZE.
pub fn s1_relay_create_c2_field_ranges() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let base = |n: u8| CreateReq {
        recv_verifier: Indep::new(arr(&pattern(n, 32))).recv_verifier_of(&arr(&pattern(n ^ 1, 32))),
        send_verifier: Indep::new(arr(&pattern(n, 32))).send_verifier(),
        cell_len: CL,
        quota: 8,
        retention: RETENTION_S,
        lifetime: LIFETIME_S,
        token: Vec::new(),
    };
    let min = f.w.min_cell_len as u16;
    let mut bad: Vec<(&str, CreateReq)> = Vec::new();
    for (name, edit) in [
        (
            "cell_len below the smallest",
            Box::new(move |r: &mut CreateReq| r.cell_len = min - 1) as Box<dyn Fn(&mut CreateReq)>,
        ),
        ("cell_len 0", Box::new(|r| r.cell_len = 0)),
        ("quota 0", Box::new(|r| r.quota = 0)),
        ("retention 0", Box::new(|r| r.retention = 0)),
        ("lifetime 0", Box::new(|r| r.lifetime = 0)),
    ] {
        let mut r = base(50);
        edit(&mut r);
        bad.push((name, r));
    }
    for (name, r) in bad {
        let request = f.w.create_bytes(&r);
        refused(&mut f, &request, Resp::Size, name);
    }
    // The smallest values are accepted.
    let mut edge = base(51);
    edge.cell_len = min;
    edge.quota = 1;
    edge.retention = 1;
    edge.lifetime = 1;
    let request = f.w.create_bytes(&edge);
    assert!(
        matches!(f.call(&request, CL as usize), Resp::Created { .. }),
        "smallest accepted values"
    );
    let _ = q;
}

/// C2 is checked before C3: an invalid request that names an existing queue is SIZE.
pub fn s1_relay_create_c2_comes_before_c3() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let mut bad = q.create_req(RETENTION_S, LIFETIME_S);
    bad.quota = 0;
    let request = f.w.create_bytes(&bad);
    refused(
        &mut f,
        &request,
        Resp::Size,
        "quota 0 naming an existing queue",
    );
}

pub fn s1_relay_create_c3_equal_repeat_is_created_again() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let request = f.w.create_bytes(&q.create_req(RETENTION_S, LIFETIME_S));
    let before = state(&f);
    for _ in 0..3 {
        match f.call(&request, CL as usize) {
            Resp::Created {
                recv_id,
                send_id,
                quota,
                ..
            } => {
                assert_eq!((recv_id, send_id, quota), (q.recv_id, q.send_id, 8));
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(state(&f), before, "a repeat creates nothing");
    assert_eq!(state(&f).len(), 1);
}

/// S1D-10: the repeat is compared as requested, and answered whatever the policy is now.
pub fn s1_relay_create_c3_repeat_after_a_policy_change_is_created() {
    let mut f = fx();
    f.r.set_policy(Policy {
        max_quota_cells: 10,
        refuse_create: false,
    });
    let q = f.queue(1, CL, 1024);
    assert_eq!(q.quota, 10, "the relay lowered the quota");
    let request = f.w.create_bytes(&q.create_req(RETENTION_S, LIFETIME_S));
    for policy in [
        Policy {
            max_quota_cells: 5,
            refuse_create: false,
        },
        Policy {
            max_quota_cells: 5,
            refuse_create: true,
        },
        Policy::default(),
    ] {
        f.r.set_policy(policy);
        match f.call(&request, CL as usize) {
            Resp::Created {
                recv_id,
                send_id,
                quota,
                ..
            } => {
                assert_eq!((recv_id, send_id), (q.recv_id, q.send_id), "{policy:?}");
                assert_eq!(
                    quota, 10,
                    "the granted values as stored, not as the policy is now ({policy:?})"
                );
            }
            other => panic!("{policy:?}: {other:?}"),
        }
    }
    assert_eq!(state(&f).len(), 1);
}

pub fn s1_relay_create_c3_a_different_request_for_the_same_queue_is_conflict() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let same = q.create_req(RETENTION_S, LIFETIME_S);
    let edits: Vec<(&str, Box<dyn Fn(&mut CreateReq)>)> = vec![
        ("send_verifier", Box::new(|r| r.send_verifier[0] ^= 1)),
        ("cell_len", Box::new(|r| r.cell_len += 1)),
        ("quota_cells", Box::new(|r| r.quota += 1)),
        ("retention_s", Box::new(|r| r.retention += 1)),
        ("lifetime_s", Box::new(|r| r.lifetime += 1)),
        ("token", Box::new(|r| r.token = vec![1])),
    ];
    for (name, edit) in edits {
        let mut r = same.clone();
        edit(&mut r);
        let request = f.w.create_bytes(&r);
        refused(
            &mut f,
            &request,
            Resp::Conflict,
            &format!("a different {name}"),
        );
    }
}

pub fn s1_relay_create_c3_comes_before_c4() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    f.r.set_policy(Policy {
        max_quota_cells: u16::MAX,
        refuse_create: true,
    });
    let mut r = q.create_req(RETENTION_S, LIFETIME_S);
    r.quota += 1;
    let request = f.w.create_bytes(&r);
    refused(
        &mut f,
        &request,
        Resp::Conflict,
        "a conflicting request under a refusing policy",
    );
    let equal = f.w.create_bytes(&q.create_req(RETENTION_S, LIFETIME_S));
    assert!(
        matches!(f.call(&equal, CL as usize), Resp::Created { .. }),
        "an equal repeat under a refusing policy"
    );
}

pub fn s1_relay_create_c4_policy_refusal() {
    let mut f = fx();
    f.r.set_policy(Policy {
        max_quota_cells: u16::MAX,
        refuse_create: true,
    });
    let ind = Indep::new(arr(&pattern(60, 32)));
    let r = CreateReq {
        recv_verifier: ind.recv_verifier_of(&arr(&pattern(61, 32))),
        send_verifier: ind.send_verifier(),
        cell_len: CL,
        quota: 8,
        retention: RETENTION_S,
        lifetime: LIFETIME_S,
        token: Vec::new(),
    };
    let request = f.w.create_bytes(&r);
    refused(&mut f, &request, Resp::Refused, "a refusing policy");
    assert!(state(&f).is_empty());
    f.r.set_policy(Policy::default());
    assert!(
        matches!(f.call(&request, CL as usize), Resp::Created { .. }),
        "the same request once the policy allows it"
    );
}

/// C5: the relay may lower the quota, never raise it, never change cell_len.
pub fn s1_relay_create_c5_policy_may_lower_the_quota_never_raise_it() {
    let mut f = fx();
    f.r.set_policy(Policy {
        max_quota_cells: 10,
        refuse_create: false,
    });
    let big = f.queue(1, CL, 1024);
    let small = f.queue(2, CL, 4);
    assert_eq!((big.quota, small.quota), (10, 4));
    assert_eq!(
        (f.record(&big).cell_len, f.record(&small).cell_len),
        (CL, CL)
    );
    // The lowered quota is the one enforced.
    for n in 0..10u16 {
        assert_eq!(
            f.put(&big, &big.cell(n, 40)),
            Resp::Stored { dup: 0 },
            "cell {n}"
        );
    }
    assert_eq!(f.put(&big, &big.cell(10, 40)), Resp::Quota);
}

pub fn s1_relay_create_store_failure_is_busy_and_creates_nothing() {
    let mut f = fx();
    let ind = Indep::new(arr(&pattern(70, 32)));
    let r = CreateReq {
        recv_verifier: ind.recv_verifier_of(&arr(&pattern(71, 32))),
        send_verifier: ind.send_verifier(),
        cell_len: CL,
        quota: 8,
        retention: RETENTION_S,
        lifetime: LIFETIME_S,
        token: Vec::new(),
    };
    let request = f.w.create_bytes(&r);
    f.r.store_mut().fail_next_commit();
    refused(&mut f, &request, Resp::Busy, "the store fails the commit");
    assert!(state(&f).is_empty());
    assert!(
        matches!(f.call(&request, CL as usize), Resp::Created { .. }),
        "a retry after BUSY"
    );
    assert_eq!(state(&f).len(), 1);
}

// ----------------------------------------------------------------------------- PUT

pub fn s1_relay_put_then_fetch_returns_it() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let cell = q.cell(1, 60);
    let commits = f.r.store().commit_count();
    assert_eq!(f.put(&q, &cell), Resp::Stored { dup: 0 });
    assert_eq!(
        f.r.store().commit_count(),
        commits + 1,
        "committed before it answered"
    );
    assert_eq!(
        f.fetch(&q, 0, 16),
        Resp::Cells {
            cells: vec![(f.w.first_seq, cell)]
        }
    );
}

/// P1: unknown, mismatched: NOQUEUE, with nothing stored.
pub fn s1_relay_put_p1_unknown_or_wrong_capability_is_noqueue() {
    let mut f = fx();
    let a = f.queue(1, CL, 8);
    let b = f.queue(2, CL, 8);
    let cell = a.cell(1, 60);
    let good = f.w.put_bytes(&a.send_id, &a.send_cap(), &cell);
    let at_cap = f.w.put.offset("send_cap");
    let at_id = f.w.put.offset("send_id");
    for (why, request) in [
        (
            "an unknown send_id",
            f.w.put_bytes(&[0u8; 16], &a.send_cap(), &cell),
        ),
        ("a wrong capability (one bit)", flip_at(&good, at_cap)),
        ("a wrong send_id (one bit)", flip_at(&good, at_id)),
        (
            "another queue's capability",
            f.w.put_bytes(&a.send_id, &b.send_cap(), &cell),
        ),
        (
            "the receive capability as the send capability",
            f.w.put_bytes(&a.send_id, &a.recv_cap, &cell),
        ),
        (
            "recv_id as send_id",
            f.w.put_bytes(&a.recv_id, &a.send_cap(), &cell),
        ),
        (
            "an all-zero capability",
            f.w.put_bytes(&a.send_id, &[0u8; 32], &cell),
        ),
    ] {
        refused(&mut f, &request, Resp::NoQueue, why);
    }
}

/// P1 comes before P2: a holder of a wrong capability is not told the cell length.
pub fn s1_relay_put_noqueue_comes_before_size() {
    let mut f = fx();
    let a = f.queue(1, CL, 8);
    for len in [0usize, CL as usize - 1, CL as usize + 1] {
        let request = f.w.put_bytes(&a.send_id, &a.recv_cap, &pattern(1, len));
        refused(
            &mut f,
            &request,
            Resp::NoQueue,
            &format!("wrong capability, cell of {len} bytes"),
        );
    }
    let request =
        f.w.put_bytes(&a.send_id, &a.send_cap(), &pattern(1, CL as usize - 1));
    refused(&mut f, &request, Resp::Size, "right capability, short cell");
}

pub fn s1_relay_put_p2_wrong_cell_length_is_size() {
    let mut f = fx();
    let a = f.queue(1, CL, 8);
    let cl = CL as usize;
    for len in [0usize, 1, cl - 1, cl + 1, 2 * cl] {
        let request = f.w.put_bytes(&a.send_id, &a.send_cap(), &pattern(7, len));
        refused(
            &mut f,
            &request,
            Resp::Size,
            &format!("a cell of {len} bytes in a queue of {cl}"),
        );
    }
    // A queue of another cell_len wants its own length.
    let big = f.queue(2, 300, 8);
    let request =
        f.w.put_bytes(&big.send_id, &big.send_cap(), &pattern(7, cl));
    refused(
        &mut f,
        &request,
        Resp::Size,
        "a 212-byte cell in a 300-byte queue",
    );
    assert_eq!(f.put(&big, &big.cell(1, 50)), Resp::Stored { dup: 0 });
}

pub fn s1_relay_put_p3_the_same_cell_twice_is_stored_once() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let cell = q.cell(1, 60);
    assert_eq!(f.put(&q, &cell), Resp::Stored { dup: 0 });
    let before = state(&f);
    assert_eq!(f.put(&q, &cell), Resp::Stored { dup: 1 });
    assert_eq!(f.put(&q, &cell), Resp::Stored { dup: 1 });
    assert_eq!(
        state(&f),
        before,
        "a duplicate stores nothing and uses no sequence number"
    );
    assert_eq!(f.held(&q), vec![(f.w.first_seq, digest_of(&cell))]);
    // The next different cell takes the next number.
    let next = q.cell(2, 60);
    assert_eq!(f.put(&q, &next), Resp::Stored { dup: 0 });
    assert_eq!(f.held(&q)[1].0, f.w.first_seq + 1);
}

pub fn s1_relay_put_p3_comes_before_p4() {
    let mut f = fx();
    let q = f.queue(1, CL, 2);
    let (a, b) = (q.cell(1, 60), q.cell(2, 60));
    assert_eq!(f.put(&q, &a), Resp::Stored { dup: 0 });
    assert_eq!(f.put(&q, &b), Resp::Stored { dup: 0 });
    assert_eq!(
        f.put(&q, &a),
        Resp::Stored { dup: 1 },
        "a held cell again at the quota is a duplicate, not QUOTA"
    );
    assert_eq!(f.put(&q, &q.cell(3, 60)), Resp::Quota);
}

pub fn s1_relay_put_p4_quota_and_nothing_is_evicted() {
    let mut f = fx();
    let q = f.queue(1, CL, 3);
    let cells: Vec<Vec<u8>> = (1..=4u16).map(|n| q.cell(n, 60)).collect();
    for c in &cells[..3] {
        assert_eq!(f.put(&q, c), Resp::Stored { dup: 0 });
    }
    let before = state(&f);
    assert_eq!(f.put(&q, &cells[3]), Resp::Quota);
    assert_eq!(f.put(&q, &cells[3]), Resp::Quota, "still full");
    assert_eq!(state(&f), before, "QUOTA stores nothing and evicts nothing");
    let held: Vec<[u8; 32]> = f.held(&q).into_iter().map(|(_, d)| d).collect();
    assert_eq!(
        held,
        cells[..3].iter().map(|c| digest_of(c)).collect::<Vec<_>>()
    );
    // Room is made only by DELETE; then the refused cell goes in.
    let first = f.held(&q)[0];
    assert_eq!(f.delete(&q, &[first]), Resp::Done { n: 1 });
    assert_eq!(f.put(&q, &cells[3]), Resp::Stored { dup: 0 });
}

pub fn s1_relay_put_p5_sequence_numbers_strictly_increase_from_the_first() {
    let mut f = fx();
    let q = f.queue(1, CL, 16);
    for n in 0..8u16 {
        assert_eq!(f.put(&q, &q.cell(n, 40)), Resp::Stored { dup: 0 });
    }
    let seqs: Vec<u64> = f.held(&q).iter().map(|(s, _)| *s).collect();
    assert_eq!(seqs, (f.w.first_seq..f.w.first_seq + 8).collect::<Vec<_>>());
    assert_eq!(f.record(&q).next_seq, f.w.first_seq + 8);
}

/// "Never reused in the queue's life" (draft 4.3): also after a delete, including of the highest.
pub fn s1_relay_put_sequence_numbers_are_never_reused_after_a_delete() {
    let mut f = fx();
    let q = f.queue(1, CL, 16);
    let cells: Vec<Vec<u8>> = (0..3u16).map(|n| q.cell(n, 40)).collect();
    for c in &cells {
        f.put(&q, c);
    }
    let held = f.held(&q);
    let highest = *held.last().unwrap();
    assert_eq!(f.delete(&q, &[highest]), Resp::Done { n: 1 });
    let next = q.cell(10, 40);
    assert_eq!(f.put(&q, &next), Resp::Stored { dup: 0 });
    let seq_of_next = f.held(&q).last().unwrap().0;
    assert!(
        seq_of_next > highest.0,
        "{seq_of_next} must be above the deleted {}",
        highest.0
    );
    // Delete everything: the next number is still above every number ever used.
    let all = f.held(&q);
    assert_eq!(f.delete(&q, &all), Resp::Done { n: all.len() as u8 });
    assert!(f.held(&q).is_empty());
    assert_eq!(f.put(&q, &q.cell(11, 40)), Resp::Stored { dup: 0 });
    assert!(f.held(&q)[0].0 > seq_of_next);
    // A deleted cell put again is a new cell with a new number.
    assert_eq!(f.put(&q, &cells[0]), Resp::Stored { dup: 0 });
    assert!(f.held(&q).last().unwrap().0 > seq_of_next);
}

pub fn s1_relay_put_store_failure_is_busy_and_stores_nothing() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let cell = q.cell(1, 60);
    let request = f.w.put_bytes(&q.send_id, &q.send_cap(), &cell);
    f.r.store_mut().fail_next_commit();
    refused(&mut f, &request, Resp::Busy, "the store fails the commit");
    assert!(f.held(&q).is_empty());
    assert_eq!(f.put(&q, &cell), Resp::Stored { dup: 0 });
    assert_eq!(
        f.held(&q)[0].0,
        f.w.first_seq,
        "a failed attempt used no sequence number"
    );
}

// --------------------------------------------------------------------------- FETCH

/// F1: length or max_cells wrong: SIZE, before any lookup.
pub fn s1_relay_fetch_f1_size_checks() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let good = f.w.fetch_bytes(&q.recv_id, &q.recv_cap, 0, 4);
    let mut short = good.clone();
    short.pop();
    let mut long = good.clone();
    long.push(0);
    refused(&mut f, &short, Resp::Size, "one byte short");
    refused(&mut f, &long, Resp::Size, "one byte long");
    let max = f.w.fetch_max_cells;
    for bad in [0u8, max + 1, 255] {
        let request = f.w.fetch_bytes(&q.recv_id, &q.recv_cap, 0, bad);
        refused(&mut f, &request, Resp::Size, &format!("max_cells {bad}"));
        // Before the lookup: a wrong capability does not turn it into NOQUEUE.
        let wrong = f.w.fetch_bytes(&q.recv_id, &q.send_cap(), 0, bad);
        refused(
            &mut f,
            &wrong,
            Resp::Size,
            &format!("max_cells {bad} with a wrong capability"),
        );
    }
    for ok in [1u8, max] {
        let request = f.w.fetch_bytes(&q.recv_id, &q.recv_cap, 0, ok);
        assert_eq!(
            f.call(&request, CL as usize),
            Resp::Cells { cells: vec![] },
            "max_cells {ok}"
        );
    }
}

pub fn s1_relay_fetch_f2_unknown_or_wrong_capability_is_noqueue() {
    let mut f = fx();
    let a = f.queue(1, CL, 8);
    let b = f.queue(2, CL, 8);
    f.put(&a, &a.cell(1, 60));
    let good = f.w.fetch_bytes(&a.recv_id, &a.recv_cap, 0, 4);
    for (why, request) in [
        (
            "an unknown recv_id",
            f.w.fetch_bytes(&[0u8; 16], &a.recv_cap, 0, 4),
        ),
        (
            "a wrong capability (one bit)",
            flip_at(&good, f.w.fetch.offset("recv_cap")),
        ),
        (
            "a wrong recv_id (one bit)",
            flip_at(&good, f.w.fetch.offset("recv_id")),
        ),
        (
            "another queue's capability",
            f.w.fetch_bytes(&a.recv_id, &b.recv_cap, 0, 4),
        ),
        (
            "the send capability as the receive capability",
            f.w.fetch_bytes(&a.recv_id, &a.send_cap(), 0, 4),
        ),
        (
            "send_id as recv_id",
            f.w.fetch_bytes(&a.send_id, &a.recv_cap, 0, 4),
        ),
    ] {
        refused(&mut f, &request, Resp::NoQueue, why);
    }
}

pub fn s1_relay_fetch_does_not_delete() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let cells: Vec<Vec<u8>> = (1..=3u16).map(|n| q.cell(n, 60)).collect();
    for c in &cells {
        f.put(&q, c);
    }
    let before = state(&f);
    let commits = f.r.store().commit_count();
    let first = f.fetch(&q, 0, 16);
    let again = f.fetch(&q, 0, 16);
    assert_eq!(
        first, again,
        "the same request returns the same cells until they are deleted"
    );
    match first {
        Resp::Cells { cells: got } => {
            assert_eq!(
                got.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>(),
                cells,
                "the stored cells, byte for byte"
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(state(&f), before);
    assert_eq!(f.r.store().commit_count(), commits, "FETCH commits nothing");
}

pub fn s1_relay_fetch_after_seq_skips_lower_cells() {
    let mut f = fx();
    let q = f.queue(1, CL, 16);
    let cells: Vec<Vec<u8>> = (1..=5u16).map(|n| q.cell(n, 60)).collect();
    for c in &cells {
        f.put(&q, c);
    }
    let seqs: Vec<u64> = f.held(&q).iter().map(|(s, _)| *s).collect();
    for (i, after) in seqs.iter().enumerate() {
        let want: Vec<(u64, Vec<u8>)> = seqs[i + 1..]
            .iter()
            .copied()
            .zip(cells[i + 1..].iter().cloned())
            .collect();
        assert_eq!(
            f.fetch(&q, *after, 16),
            Resp::Cells { cells: want },
            "after_seq {after}"
        );
    }
    assert_eq!(
        f.fetch(&q, 0, 16),
        Resp::Cells {
            cells: seqs.iter().copied().zip(cells.iter().cloned()).collect()
        }
    );
    assert_eq!(f.fetch(&q, u64::MAX, 16), Resp::Cells { cells: vec![] });
    // A number between two held ones (after a delete leaves a gap).
    let gap = f.held(&q)[1];
    f.delete(&q, &[gap]);
    let after_gap = f.fetch(&q, gap.0, 16);
    match after_gap {
        Resp::Cells { cells } => assert_eq!(
            cells.iter().map(|(s, _)| *s).collect::<Vec<_>>(),
            seqs[2..].to_vec()
        ),
        other => panic!("{other:?}"),
    }
}

/// Paging as the client does it: lowest first, at most max_cells, after_seq the last number; ends with 0.
pub fn s1_relay_fetch_pages_and_terminates() {
    let mut f = fx();
    let q = f.queue(1, CL, 32);
    let cells: Vec<Vec<u8>> = (0..10u16).map(|n| q.cell(n, 50)).collect();
    for c in &cells {
        f.put(&q, c);
    }
    let mut after = 0;
    let mut got: Vec<Vec<u8>> = Vec::new();
    let mut sizes = Vec::new();
    for _ in 0..20 {
        match f.fetch(&q, after, 4) {
            Resp::Cells { cells: page } => {
                sizes.push(page.len());
                assert!(page.len() <= 4, "at most max_cells");
                assert!(page.windows(2).all(|w| w[0].0 < w[1].0), "lowest first");
                if page.is_empty() {
                    break;
                }
                assert!(page[0].0 > after);
                after = page.last().unwrap().0;
                got.extend(page.into_iter().map(|(_, c)| c));
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(sizes, vec![4, 4, 2, 0], "pages end with an empty one");
    assert_eq!(got, cells);
}

pub fn s1_relay_fetch_returns_the_lowest_first() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let cells: Vec<Vec<u8>> = (1..=3u16).map(|n| q.cell(n, 60)).collect();
    for c in cells.iter().rev() {
        f.put(&q, c);
    }
    // Sequence numbers follow arrival, whatever the cell contents.
    let want = Resp::Cells {
        cells: vec![(f.w.first_seq, cells[2].clone())],
    };
    assert_eq!(f.fetch(&q, 0, 1), want);
}

// -------------------------------------------------------------------------- DELETE

/// D1: count 0 or above the maximum, or a length other than fixed + 40 x count: SIZE (before lookup).
pub fn s1_relay_delete_d1_size_checks() {
    let mut f = fx();
    let q = f.queue(1, CL, 32);
    let entry = (1u64, [7u8; 32]);
    let max = f.w.delete_max_count;
    let request = f.w.delete_bytes_with_count(&q.recv_id, &q.recv_cap, 0, &[]);
    refused(&mut f, &request, Resp::Size, "count 0");
    let many: Vec<(u64, [u8; 32])> = (0..=u64::from(max)).map(|i| (i + 1, [9u8; 32])).collect();
    let request =
        f.w.delete_bytes_with_count(&q.recv_id, &q.recv_cap, max + 1, &many);
    refused(&mut f, &request, Resp::Size, "count above the maximum");
    let request =
        f.w.delete_bytes_with_count(&q.recv_id, &q.recv_cap, 2, &[entry]);
    refused(&mut f, &request, Resp::Size, "count 2, one entry");
    let request =
        f.w.delete_bytes_with_count(&q.recv_id, &q.recv_cap, 1, &[entry, entry]);
    refused(&mut f, &request, Resp::Size, "count 1, two entries");
    let mut trailing = f.w.delete_bytes(&q.recv_id, &q.recv_cap, &[entry]);
    trailing.push(0);
    refused(&mut f, &trailing, Resp::Size, "a byte after the entries");
    // Before the lookup: a wrong capability does not turn it into NOQUEUE.
    let request =
        f.w.delete_bytes_with_count(&q.recv_id, &q.send_cap(), 0, &[]);
    refused(
        &mut f,
        &request,
        Resp::Size,
        "count 0 with a wrong capability",
    );
    // The maximum count itself is accepted (nothing to erase: DONE 0).
    let max_entries: Vec<(u64, [u8; 32])> =
        (0..u64::from(max)).map(|i| (i + 1, [9u8; 32])).collect();
    assert_eq!(f.delete(&q, &max_entries), Resp::Done { n: 0 });
}

pub fn s1_relay_delete_d2_unknown_or_wrong_capability_is_noqueue() {
    let mut f = fx();
    let a = f.queue(1, CL, 8);
    let b = f.queue(2, CL, 8);
    let cell = a.cell(1, 60);
    f.put(&a, &cell);
    let entry = f.held(&a)[0];
    let good = f.w.delete_bytes(&a.recv_id, &a.recv_cap, &[entry]);
    for (why, request) in [
        (
            "an unknown recv_id",
            f.w.delete_bytes(&[0u8; 16], &a.recv_cap, &[entry]),
        ),
        (
            "a wrong capability (one bit)",
            flip_at(&good, f.w.delete.offset("recv_cap")),
        ),
        (
            "another queue's capability",
            f.w.delete_bytes(&a.recv_id, &b.recv_cap, &[entry]),
        ),
        (
            "the send capability as the receive capability",
            f.w.delete_bytes(&a.recv_id, &a.send_cap(), &[entry]),
        ),
        (
            "send_id as recv_id",
            f.w.delete_bytes(&a.send_id, &a.recv_cap, &[entry]),
        ),
    ] {
        refused(&mut f, &request, Resp::NoQueue, why);
    }
    assert_eq!(f.held(&a), vec![entry], "nothing was erased");
}

/// S1D-30: both the sequence number and the digest must match.
pub fn s1_relay_delete_needs_the_matching_seq_and_digest() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let cells: Vec<Vec<u8>> = (1..=3u16).map(|n| q.cell(n, 60)).collect();
    for c in &cells {
        f.put(&q, c);
    }
    let held = f.held(&q);
    let (s1, d1) = held[0];
    let (s2, d2) = held[1];
    let mut bad_digest = d1;
    bad_digest[0] ^= 1;
    let before = state(&f);
    for (why, entry) in [
        ("the right seq, a wrong digest", (s1, bad_digest)),
        ("a wrong seq, the right digest", (s2 + 100, d1)),
        ("another cell's seq with this cell's digest", (s2, d1)),
        ("seq 0", (0, d1)),
    ] {
        assert_eq!(f.delete(&q, &[entry]), Resp::Done { n: 0 }, "{why}");
        assert_eq!(state(&f), before, "{why}: nothing erased");
    }
    assert_eq!(f.delete(&q, &[(s1, d1)]), Resp::Done { n: 1 });
    assert_eq!(f.held(&q), vec![held[1], held[2]]);
    let _ = d2;
}

pub fn s1_relay_delete_ignores_unknown_entries_and_counts_the_erased() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    for n in 1..=4u16 {
        f.put(&q, &q.cell(n, 60));
    }
    let held = f.held(&q);
    let unknown = (900u64, [3u8; 32]);
    assert_eq!(f.delete(&q, &[unknown]), Resp::Done { n: 0 });
    assert_eq!(
        f.delete(&q, &[unknown, held[0], unknown, held[2]]),
        Resp::Done { n: 2 }
    );
    assert_eq!(f.held(&q), vec![held[1], held[3]]);
    assert_eq!(
        f.delete(&q, &[held[0], held[2]]),
        Resp::Done { n: 0 },
        "a repeat erases nothing more"
    );
    assert_eq!(f.held(&q), vec![held[1], held[3]]);
    // The same entry twice in one request erases one cell once.
    assert_eq!(f.delete(&q, &[held[1], held[1]]), Resp::Done { n: 1 });
    assert_eq!(f.held(&q), vec![held[3]]);
}

pub fn s1_relay_delete_commits_before_it_answers_and_failure_is_busy() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    f.put(&q, &q.cell(1, 60));
    let entry = f.held(&q)[0];
    let request = f.w.delete_bytes(&q.recv_id, &q.recv_cap, &[entry]);
    f.r.store_mut().fail_next_commit();
    refused(&mut f, &request, Resp::Busy, "the store fails the commit");
    assert_eq!(f.held(&q), vec![entry], "nothing erased on BUSY");
    let commits = f.r.store().commit_count();
    assert_eq!(f.call(&request, CL as usize), Resp::Done { n: 1 });
    assert_eq!(f.r.store().commit_count(), commits + 1);
    assert!(f.held(&q).is_empty());
}

// ------------------------------------------------------------------- crash and retry

fn after_crash(f: &mut Fx, request: &[u8], point: CrashPoint) {
    f.r.store_mut().arm_crash(point);
    assert_eq!(
        f.raw(request),
        Err(RelayError::Crashed),
        "{point:?}: no answer"
    );
    assert_eq!(
        f.raw(request),
        Err(RelayError::Crashed),
        "{point:?}: a dead relay stays silent until restarted"
    );
    f.r.restart();
}

pub fn s1_relay_crash_between_create_and_its_answer() {
    let ind = Indep::new(arr(&pattern(80, 32)));
    let q = Q {
        recv_id: [0; 16],
        send_id: [0; 16],
        recv_cap: arr(&pattern(81, 32)),
        ind: std::rc::Rc::new(ind),
        cell_len: CL,
        quota: 8,
        requested_quota: 8,
        n: 80,
    };
    // The reference: one CREATE.
    let mut reference = fx();
    let request = reference
        .w
        .create_bytes(&q.create_req(RETENTION_S, LIFETIME_S));
    assert!(matches!(
        reference.call(&request, CL as usize),
        Resp::Created { .. }
    ));
    for point in [CrashPoint::BeforeCommit, CrashPoint::AfterCommit] {
        let mut f = fx();
        after_crash(&mut f, &request, point);
        let committed = state(&f);
        match point {
            CrashPoint::BeforeCommit => {
                assert!(committed.is_empty(), "nothing stored before the commit")
            }
            CrashPoint::AfterCommit => {
                assert_eq!(committed.len(), 1, "stored: commit came before the answer")
            }
        }
        match f.call(&request, CL as usize) {
            Resp::Created {
                recv_id, send_id, ..
            } => {
                if point == CrashPoint::AfterCommit {
                    assert_eq!(
                        (recv_id, send_id),
                        (committed[0].recv_id, committed[0].send_id),
                        "the same identifiers"
                    );
                }
            }
            other => panic!("{point:?}: the retry answered {other:?}"),
        }
        assert_eq!(
            shape_of_state(&state(&f)),
            shape_of_state(&state(&reference)),
            "{point:?}: one request's state"
        );
    }
}

pub fn s1_relay_crash_between_put_and_its_answer() {
    let cell_of = |f: &mut Fx| {
        let q = f.queue(1, CL, 8);
        let cell = q.cell(1, 60);
        (q, cell)
    };
    let mut reference = fx();
    let (rq, rcell) = cell_of(&mut reference);
    assert_eq!(reference.put(&rq, &rcell), Resp::Stored { dup: 0 });
    for point in [CrashPoint::BeforeCommit, CrashPoint::AfterCommit] {
        let mut f = fx();
        let (q, cell) = cell_of(&mut f);
        let request = f.w.put_bytes(&q.send_id, &q.send_cap(), &cell);
        after_crash(&mut f, &request, point);
        let held = f.held(&q);
        let want_dup = match point {
            CrashPoint::BeforeCommit => {
                assert!(held.is_empty(), "nothing stored before the commit");
                0
            }
            CrashPoint::AfterCommit => {
                assert_eq!(
                    held,
                    vec![(f.w.first_seq, digest_of(&cell))],
                    "stored before the answer"
                );
                1
            }
        };
        assert_eq!(
            f.call(&request, CL as usize),
            Resp::Stored { dup: want_dup },
            "{point:?}: the retry"
        );
        assert_eq!(
            shape_of_state(&state(&f)),
            shape_of_state(&state(&reference)),
            "{point:?}: one request's state"
        );
    }
}

pub fn s1_relay_crash_between_delete_and_its_answer() {
    let setup = |f: &mut Fx| {
        let q = f.queue(1, CL, 8);
        for n in 1..=3u16 {
            f.put(&q, &q.cell(n, 60));
        }
        let entry = f.held(&q)[1];
        (q, entry)
    };
    let mut reference = fx();
    let (rq, rentry) = setup(&mut reference);
    assert_eq!(reference.delete(&rq, &[rentry]), Resp::Done { n: 1 });
    for point in [CrashPoint::BeforeCommit, CrashPoint::AfterCommit] {
        let mut f = fx();
        let (q, entry) = setup(&mut f);
        let request = f.w.delete_bytes(&q.recv_id, &q.recv_cap, &[entry]);
        after_crash(&mut f, &request, point);
        let want_n = match point {
            CrashPoint::BeforeCommit => {
                assert!(f.held(&q).contains(&entry), "not erased before the commit");
                1
            }
            CrashPoint::AfterCommit => {
                assert!(!f.held(&q).contains(&entry), "erased before the answer");
                0
            }
        };
        assert_eq!(
            f.call(&request, CL as usize),
            Resp::Done { n: want_n },
            "{point:?}: the retry"
        );
        assert_eq!(
            shape_of_state(&state(&f)),
            shape_of_state(&state(&reference)),
            "{point:?}: one request's state"
        );
    }
}

/// A crash leaves what was committed and nothing else, for every state-changing request in turn.
pub fn s1_relay_a_crash_never_acknowledges_what_it_did_not_commit() {
    let mut f = fx();
    let q = f.queue(1, CL, 8);
    let cell = q.cell(1, 60);
    let request = f.w.put_bytes(&q.send_id, &q.send_cap(), &cell);
    let commits = f.r.store().commit_count();
    f.r.store_mut().arm_crash(CrashPoint::BeforeCommit);
    assert_eq!(f.raw(&request), Err(RelayError::Crashed));
    assert_eq!(
        f.r.store().commit_count(),
        commits,
        "no commit reached the store"
    );
    f.r.restart();
    assert!(f.held(&q).is_empty());
    // After the restart the relay answers again, from what the store holds.
    assert_eq!(f.put(&q, &cell), Resp::Stored { dup: 0 });
    f.r.store_mut().arm_crash(CrashPoint::AfterCommit);
    let next = q.cell(2, 60);
    let request = f.w.put_bytes(&q.send_id, &q.send_cap(), &next);
    assert_eq!(f.raw(&request), Err(RelayError::Crashed));
    f.r.restart();
    assert_eq!(f.held(&q).len(), 2, "both cells survive the restart");
    assert_eq!(
        f.fetch(&q, 0, 16),
        Resp::Cells {
            cells: vec![(f.w.first_seq, cell), (f.w.first_seq + 1, next)]
        }
    );
}

/// Draft 4.3 CREATE step 3: the repeat is compared "as requested, not as granted".
pub fn s1_relay_create_c3_compares_as_requested_not_as_granted() {
    let mut f = fx();
    f.r.set_policy(Policy {
        max_quota_cells: 10,
        refuse_create: false,
    });
    let q = f.queue(1, CL, 1024);
    assert_eq!(q.quota, 10, "granted lower than requested");
    // A request that asks for what was granted is a different request from the stored one.
    let mut as_granted = q.create_req(RETENTION_S, LIFETIME_S);
    as_granted.quota = 10;
    let request = f.w.create_bytes(&as_granted);
    refused(
        &mut f,
        &request,
        Resp::Conflict,
        "a request equal to the granted values, not to the requested ones",
    );
    let original = f.w.create_bytes(&q.create_req(RETENTION_S, LIFETIME_S));
    assert!(matches!(
        f.call(&original, CL as usize),
        Resp::Created { quota: 10, .. }
    ));
}

/// R7-C10 item 3 and draft 3.1: the two verifiers have separate domains, so a value is never both.
/// A hostile CREATE that gives one capability's hash in the wrong domain still lets that
/// capability act only in its own role.
pub fn s1_relay_verifier_domains_are_separate() {
    let mut f = fx();
    let l = labels();
    let cap: [u8; 32] = arr(&pattern(90, 32));
    let other: [u8; 32] = arr(&pattern(91, 32));
    let h = |label: &str, c: &[u8; 32]| sha(&[label.as_bytes(), c]);
    // Queue A: the send verifier is the hash of `cap` in the RECEIVE domain; the receive verifier is honest for `other`.
    // `cap` presented as a send capability must not work.
    let a = CreateReq {
        recv_verifier: h(&l.recv_verifier, &other),
        send_verifier: h(&l.recv_verifier, &cap),
        cell_len: CL,
        quota: 8,
        retention: RETENTION_S,
        lifetime: LIFETIME_S,
        token: Vec::new(),
    };
    let (a_send_id, a_recv_id) = match f.call_default(&f.w.create_bytes(&a)) {
        Resp::Created {
            send_id, recv_id, ..
        } => (send_id, recv_id),
        other => panic!("{other:?}"),
    };
    let cell = pattern(3, CL as usize);
    let request = f.w.put_bytes(&a_send_id, &cap, &cell);
    refused(
        &mut f,
        &request,
        Resp::NoQueue,
        "a value hashed in the receive domain, presented as a send capability",
    );
    // Queue B: the receive verifier is the hash of `cap` in the SEND domain.
    let b = CreateReq {
        recv_verifier: h(&l.send_verifier, &cap),
        send_verifier: h(&l.send_verifier, &other),
        cell_len: CL,
        quota: 8,
        retention: RETENTION_S,
        lifetime: LIFETIME_S,
        token: Vec::new(),
    };
    let b_recv_id = match f.call_default(&f.w.create_bytes(&b)) {
        Resp::Created { recv_id, .. } => recv_id,
        other => panic!("{other:?}"),
    };
    let request = f.w.fetch_bytes(&b_recv_id, &cap, 0, 4);
    refused(
        &mut f,
        &request,
        Resp::NoQueue,
        "a value hashed in the send domain, presented as a receive capability",
    );
    let request = f.w.delete_bytes(&b_recv_id, &cap, &[(1, [0u8; 32])]);
    refused(&mut f, &request, Resp::NoQueue, "the same, for DELETE");
    // A capability works in the role its own domain gave it: `other` is queue A's receive capability.
    let request = f.w.fetch_bytes(&a_recv_id, &other, 0, 4);
    assert_eq!(f.call(&request, CL as usize), Resp::Cells { cells: vec![] });
}
