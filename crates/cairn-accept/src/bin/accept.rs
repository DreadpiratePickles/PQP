#![forbid(unsafe_code)]
//! `accept --conversations N --base-seed S --loss {0,20,40} --model {independent,bursty}`
//! Runs N seeded conversations; exits 0 only with zero violations and, when a
//! conversation was long enough for a ratchet step, at least one step.

use std::time::Instant;

use cairn_accept::{generate, run, Cell};

fn arg(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn parse(args: &[String]) -> Option<(u64, u64, u32, bool)> {
    let n: u64 = arg(args, "--conversations")?.parse().ok()?;
    let base: u64 = arg(args, "--base-seed")?.parse().ok()?;
    let loss: u32 = arg(args, "--loss")?.parse().ok()?;
    let bursty = match arg(args, "--model")?.as_str() {
        "independent" => false,
        "bursty" => true,
        _ => return None,
    };
    matches!(loss, 0 | 20 | 40).then_some((n, base, loss, bursty))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some((n, base, loss_pct, bursty)) = parse(&args) else {
        eprintln!("usage: accept --conversations N --base-seed S --loss {{0,20,40}} --model {{independent,bursty}}");
        std::process::exit(2);
    };
    let cell = Cell { loss_pct, bursty };
    let (mut sent, mut delivered, mut reboots, mut power, mut refused) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut failing = 0u64;
    let (mut steps, mut stepped, mut long, mut frames) = (0u64, 0u64, 0u64, 0u64);
    let start = Instant::now();
    for i in 0..n {
        let seed = base.wrapping_add(i);
        let outcome = run(&generate(seed, cell), false);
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
            failing += 1;
            if failing <= 10 {
                println!(
                    "VIOLATION seed {seed} cell loss={loss_pct} bursty={bursty}: {:?}",
                    outcome.violations
                );
            }
        }
    }
    println!(
        "cell loss={loss_pct}% model={}: {n} conversations (seeds {base}..{}), {sent} messages sent, {delivered} delivered, {reboots} reboots ({power} injected power losses), {refused} sends refused, {failing} conversations with violations",
        if bursty { "bursty" } else { "independent" },
        base.wrapping_add(n),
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
    std::process::exit(i32::from(failing != 0 || never));
}
