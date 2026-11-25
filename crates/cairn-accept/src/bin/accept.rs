#![forbid(unsafe_code)]
//! `accept --conversations N --base-seed S --loss {0,20,40} --model {independent,bursty}
//! [--strict] [--expect-overtaken none|SEED,SEED,...] [--max-overtaken-percent P]`
//! Runs N seeded conversations; exits 0 only with zero violations and, when a
//! conversation was long enough for a ratchet step, at least one step.
//!
//! A failed conversation that meets all three conditions of `OvertakenResync`
//! (`overtaken.rs`) is printed with its seed and counted as overtaken, not as
//! a violation. `--expect-overtaken`: the seeds so counted must be exactly
//! these. `--max-overtaken-percent`: at most this share of the conversations.
//! With neither, any such conversation fails the run. `--strict` turns the
//! class off: every failed conversation is a violation.

use std::collections::BTreeSet;
use std::time::Instant;

use cairn_accept::{classify_run, generate, run, Cell, Class, Limits};

struct Args {
    conversations: u64,
    base_seed: u64,
    cell: Cell,
    strict: bool,
    limits: Limits,
}

/// `None` on anything unknown, repeated or without its value.
fn parse(args: &[String]) -> Option<Args> {
    let mut values: [Option<&str>; 6] = [None; 6];
    let mut strict = false;
    let mut rest = args.iter();
    while let Some(key) = rest.next() {
        if key == "--strict" {
            strict = true;
            continue;
        }
        let at = [
            "--conversations",
            "--base-seed",
            "--loss",
            "--model",
            "--expect-overtaken",
            "--max-overtaken-percent",
        ]
        .iter()
        .position(|known| known == key)?;
        if values[at].replace(rest.next()?).is_some() {
            return None;
        }
    }
    let [conversations, base_seed, loss, model, expected, max_percent] = values;
    let loss_pct: u32 = loss?.parse().ok()?;
    let bursty = match model? {
        "independent" => false,
        "bursty" => true,
        _ => return None,
    };
    let expected = match expected {
        None => None,
        Some("none") => Some(BTreeSet::new()),
        Some(list) => Some(
            list.split(',')
                .map(|seed| seed.parse().ok())
                .collect::<Option<BTreeSet<u64>>>()?,
        ),
    };
    let max_percent = match max_percent {
        None => None,
        Some(text) => Some(text.parse::<u64>().ok().filter(|p| *p <= 100)?),
    };
    matches!(loss_pct, 0 | 20 | 40).then_some(Args {
        conversations: conversations?.parse().ok()?,
        base_seed: base_seed?.parse().ok()?,
        cell: Cell { loss_pct, bursty },
        strict,
        limits: Limits {
            expected,
            max_percent,
        },
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(args) = parse(&args) else {
        eprintln!("usage: accept --conversations N --base-seed S --loss {{0,20,40}} --model {{independent,bursty}} [--strict] [--expect-overtaken none|SEED,SEED,...] [--max-overtaken-percent P]");
        std::process::exit(2);
    };
    let (n, base, cell) = (args.conversations, args.base_seed, args.cell);
    let Cell { loss_pct, bursty } = cell;
    let (mut sent, mut delivered, mut reboots, mut power, mut refused) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut failing = 0u64;
    let mut overtaken: BTreeSet<u64> = BTreeSet::new();
    let (mut steps, mut stepped, mut long, mut frames) = (0u64, 0u64, 0u64, 0u64);
    let start = Instant::now();
    for i in 0..n {
        let seed = base.wrapping_add(i);
        let scenario = generate(seed, cell);
        let outcome = run(&scenario, false);
        steps += outcome.stats.steps;
        stepped += u64::from(outcome.stats.steps > 0);
        long += u64::from(outcome.stats.long);
        frames += outcome.stats.frames;
        sent += outcome.stats.sent;
        delivered += outcome.stats.delivered;
        reboots += outcome.stats.reboots;
        power += outcome.stats.power_losses;
        refused += outcome.stats.capped + outcome.stats.send_errors;
        if !outcome.violations.is_empty() {
            let mut why = None;
            if !args.strict {
                match classify_run(&scenario, &outcome) {
                    Class::OvertakenResync(resyncs) => {
                        overtaken.insert(seed);
                        println!(
                            "OVERTAKEN seed {seed} cell loss={loss_pct} bursty={bursty}: {:?}, RESYNCs overtaken in the drain: {resyncs:?}",
                            outcome.violations
                        );
                        continue;
                    }
                    Class::Violation(reason) => why = Some(reason),
                    Class::Clean => {}
                }
            }
            failing += 1;
            if failing <= 10 {
                println!(
                    "VIOLATION seed {seed} cell loss={loss_pct} bursty={bursty}: {:?}",
                    outcome.violations
                );
                if let Some(reason) = why {
                    println!("  not OvertakenResync: {reason:?}");
                }
            }
        }
    }
    println!(
        "cell loss={loss_pct}% model={}: {n} conversations (seeds {base}..{}), {sent} messages sent, {delivered} delivered, {reboots} reboots ({power} injected power losses), {refused} sends refused, {failing} conversations with violations, {} overtaken",
        if bursty { "bursty" } else { "independent" },
        base.wrapping_add(n),
        overtaken.len(),
    );
    let seconds = start.elapsed().as_secs_f64().max(0.001);
    println!(
        "  ratchet: {steps} steps in {stepped} conversations; {long} conversations were long enough that they must step. Throughput: {:.1} conversations/s, {:.0} messages/s, {:.0} frames/s ({seconds:.1} s)",
        n as f64 / seconds,
        sent as f64 / seconds,
        frames as f64 / seconds,
    );
    let never = long > 0 && stepped == 0;
    if never {
        println!("VIOLATION cell loss={loss_pct} bursty={bursty}: no conversation stepped");
    }
    let broken = args.limits.broken(&overtaken, n);
    for line in &broken {
        println!("OVERTAKEN LIMIT cell loss={loss_pct} bursty={bursty}: {line}");
    }
    std::process::exit(i32::from(failing != 0 || never || !broken.is_empty()));
}
