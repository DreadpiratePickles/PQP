#![forbid(unsafe_code)]
//! `accept --conversations N --base-seed S --loss {0,20,40} --model {independent,bursty}`
//! Runs N seeded conversations; exits 0 only with zero violations and, when a
//! conversation was long enough for a ratchet step, at least one step. Every
//! conversation either delivers or is a violation (ruling R7-C7 removed the
//! `overtaken` class).

use std::time::Instant;

use cairn_accept::{generate, run, Cell};

struct Args {
    conversations: u64,
    base_seed: u64,
    cell: Cell,
}

/// `None` on anything unknown, repeated or without its value.
fn parse(args: &[String]) -> Option<Args> {
    let mut values: [Option<&str>; 4] = [None; 4];
    let mut rest = args.iter();
    while let Some(key) = rest.next() {
        let at = ["--conversations", "--base-seed", "--loss", "--model"]
            .iter()
            .position(|known| known == key)?;
        if values[at].replace(rest.next()?).is_some() {
            return None;
        }
    }
    let [conversations, base_seed, loss, model] = values;
    let loss_pct: u32 = loss?.parse().ok()?;
    let bursty = match model? {
        "independent" => false,
        "bursty" => true,
        _ => return None,
    };
    matches!(loss_pct, 0 | 20 | 40).then_some(Args {
        conversations: conversations?.parse().ok()?,
        base_seed: base_seed?.parse().ok()?,
        cell: Cell { loss_pct, bursty },
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(args) = parse(&args) else {
        eprintln!("usage: accept --conversations N --base-seed S --loss {{0,20,40}} --model {{independent,bursty}}");
        std::process::exit(2);
    };
    let (n, base, cell) = (args.conversations, args.base_seed, args.cell);
    let Cell { loss_pct, bursty } = cell;
    let (mut sent, mut delivered, mut reboots, mut power, mut refused) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut failing = 0u64;
    let (mut on_link, mut parted, mut k09) = (0u64, 0u64, 0u64);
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
        refused += outcome.stats.capped + outcome.stats.send_errors + outcome.stats.k09_refused;
        on_link += u64::from(outcome.stats.exchanged_on_link);
        parted += u64::from(!outcome.stats.stayed_connected);
        k09 += outcome.stats.k09_refused;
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
        "cell loss={loss_pct}% model={}: {n} conversations (seeds {base}..{}), {sent} messages sent, {delivered} delivered, {reboots} reboots ({power} injected power losses), {refused} sends refused ({k09} of them K-09), {on_link} conversations completed the exchange over the pairing link, {parted} parted early (exchange by carrier), {failing} conversations with violations",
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
