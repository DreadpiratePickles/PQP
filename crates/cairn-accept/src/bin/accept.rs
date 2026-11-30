#![forbid(unsafe_code)]
//! `accept --conversations N --base-seed S --loss {0,20,40} --model {independent,bursty}`
//! Runs N seeded conversations; exits 0 only with zero violations and, when a
//! conversation was long enough for a ratchet step, at least one step. Every
//! conversation either delivers or is a violation (ruling R7-C7 removed the
//! `overtaken` class).
//!
//! `--strict-unread` (sim cells only) judges each conversation with
//! `run_strict`: a message that reached the peer and was never delivered is
//! then a violation too (`ArrivedUnread`). Without it the exit code is the
//! gate's. Either way one line reports the cell's `arrived_unread` count.

use std::time::Instant;

use cairn_accept::mailbox::HeldClass;
use cairn_accept::{generate, run, run_carrier, run_strict, Carrier, Cell};

/// The cell `internet-basic`: no loss, the mailbox carrier (plan unit S1-U1).
const INTERNET_BASIC: Cell = Cell {
    loss_pct: 0,
    bursty: false,
};

struct Args {
    conversations: u64,
    base_seed: u64,
    cell: Cell,
    /// `--cell internet-basic`: the conversations run over a relay.
    mailbox: bool,
    /// `--strict-unread`: each conversation is judged with `run_strict`.
    strict_unread: bool,
}

/// `None` on anything unknown, repeated or without its value. `--cell
/// internet-basic` replaces `--loss` and `--model`, which it does not take.
/// `--strict-unread` takes no value, at most once, and not with `--cell`
/// (the mailbox carrier does not count arrivals).
fn parse(args: &[String]) -> Option<Args> {
    let flags = args.iter().filter(|arg| *arg == "--strict-unread").count();
    if flags > 1 {
        return None;
    }
    let strict_unread = flags == 1;
    let mut values: [Option<&str>; 5] = [None; 5];
    let mut rest = args.iter().filter(|arg| *arg != "--strict-unread");
    while let Some(key) = rest.next() {
        let at = [
            "--conversations",
            "--base-seed",
            "--loss",
            "--model",
            "--cell",
        ]
        .iter()
        .position(|known| known == key)?;
        if values[at].replace(rest.next()?).is_some() {
            return None;
        }
    }
    let [conversations, base_seed, loss, model, cell] = values;
    if let Some(cell) = cell {
        return (cell == "internet-basic" && loss.is_none() && model.is_none() && !strict_unread)
            .then_some(Args {
                conversations: conversations?.parse().ok()?,
                base_seed: base_seed?.parse().ok()?,
                cell: INTERNET_BASIC,
                mailbox: true,
                strict_unread,
            });
    }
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
        mailbox: false,
        strict_unread,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(args) = parse(&args) else {
        eprintln!("usage: accept --conversations N --base-seed S --loss {{0,20,40}} --model {{independent,bursty}} [--strict-unread]");
        eprintln!("   or: accept --conversations N --base-seed S --cell internet-basic");
        std::process::exit(2);
    };
    let (n, base, cell) = (args.conversations, args.base_seed, args.cell);
    let mailbox = args.mailbox;
    let strict_unread = args.strict_unread;
    let Cell { loss_pct, bursty } = cell;
    let (mut sent, mut delivered, mut reboots, mut power, mut refused) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    let mut failing = 0u64;
    let (mut on_link, mut parted, mut k09) = (0u64, 0u64, 0u64);
    let (mut steps, mut stepped, mut long, mut frames) = (0u64, 0u64, 0u64, 0u64);
    // Mailbox carrier: cells held at the end, and in how many conversations.
    let (mut held_reput, mut held_lost, mut held_other, mut held_in) = (0u64, 0u64, 0u64, 0u64);
    let mut held_lost_messages = 0u64;
    let (mut reversed, mut held_back, mut duplicated) = (0u64, 0u64, 0u64);
    // U11: messages that reached the peer and were never delivered.
    let (mut arrived_unread, mut unread_in) = (0u64, 0u64);
    let mut all_stats = Vec::new();
    let start = Instant::now();
    for i in 0..n {
        let seed = base.wrapping_add(i);
        let scenario = generate(seed, cell);
        let outcome = if mailbox {
            run_carrier(&scenario, false, Carrier::Mailbox)
        } else if strict_unread {
            run_strict(&scenario, false)
        } else {
            run(&scenario, false)
        };
        arrived_unread += outcome.stats.arrived_unread as u64;
        unread_in += u64::from(outcome.stats.arrived_unread > 0);
        if !outcome.held.is_empty() {
            held_in += 1;
            let list: Vec<String> = outcome
                .held
                .iter()
                .map(|h| {
                    let how = match h.class {
                        HeldClass::LostAtCommit => {
                            held_lost += 1;
                            if h.is_message {
                                held_lost_messages += 1;
                                "data frame lost at a power cut in its receipt commit"
                            } else {
                                "ACK or RESYNC lost at a power cut in its receipt commit"
                            }
                        }
                        HeldClass::RePutResidue => {
                            held_reput += 1;
                            "accepted frame, copy re-put after a delete"
                        }
                        HeldClass::NeverDeleted => {
                            held_other += 1;
                            "accepted frame, never deleted: VIOLATION"
                        }
                        HeldClass::NotReoffered => {
                            held_other += 1;
                            "never offered again: VIOLATION"
                        }
                        HeldClass::NeverAccepted => {
                            held_other += 1;
                            "never accepted: VIOLATION"
                        }
                    };
                    format!("queue {} seq {} ({how})", h.queue, h.seq)
                })
                .collect();
            println!("HELD seed {seed}: {}", list.join(", "));
        }
        reversed += outcome.relay_chaos.pages_reversed;
        held_back += outcome.relay_chaos.pages_held_back;
        duplicated += outcome.relay_chaos.puts_duplicated;
        all_stats.push(outcome.stats);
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
    let name = if mailbox {
        "internet-basic".to_string()
    } else {
        format!(
            "loss={loss_pct}% model={}",
            if bursty { "bursty" } else { "independent" }
        )
    };
    let held_note = if mailbox {
        format!(
            ", {} cells still held at the end in {held_in} conversations: {held_lost_messages} data frames (DATA, DATA_RK or CHUNK: the messages; the sent and delivered counts above are the exact tally) and {} other frames (ACK or RESYNC) lost at a power cut in their receipt's commit (the core said NoTag at the frame's first re-offer after the reboot: state saved, body never released; allowed by spec v0.3 7.4 today), {held_reput} copies of accepted frames re-put after the reader rebooted, {held_other} unexplained (violations). Relay misbehaviour survived: {reversed} FETCH pages reversed (each refused by the client), {held_back} pages served without their lowest cell, {duplicated} PUTs handled twice",
            held_lost + held_reput + held_other,
            held_lost - held_lost_messages,
        )
    } else {
        String::new()
    };
    println!(
        "cell {name}: {n} conversations (seeds {base}..{}), {sent} messages sent, {delivered} delivered, {reboots} reboots ({power} injected power losses), {refused} sends refused ({k09} of them K-09), {on_link} conversations completed the exchange over the pairing link, {parted} parted early (exchange by carrier), {failing} conversations with violations{held_note}",
        base.wrapping_add(n),
    );
    if mailbox {
        println!("  arrived unread: not counted on the mailbox carrier");
    } else {
        println!(
            "  arrived unread: {arrived_unread} messages in {unread_in} conversations (send returned Ok, the frame reached the peer, never delivered; {})",
            if strict_unread {
                "--strict-unread: each such conversation is counted with violations above"
            } else {
                "counted, not a violation"
            }
        );
    }
    let seconds = start.elapsed().as_secs_f64().max(0.001);
    println!(
        "  ratchet: {steps} steps in {stepped} conversations; {long} conversations were long enough that they must step. Throughput: {:.1} conversations/s, {:.0} messages/s, {:.0} frames/s ({seconds:.1} s)",
        n as f64 / seconds,
        sent as f64 / seconds,
        frames as f64 / seconds,
    );
    let w = cairn_accept::summarize_waits(&all_stats);
    println!(
        "  probe wait: longest {} ms; {} conversations over 60 s; {} at the bound; {} did not reach the probe phase",
        w.longest_ms, w.over_minute, w.at_bound, w.not_reached
    );
    let never = long > 0 && stepped == 0;
    if never {
        println!("VIOLATION cell loss={loss_pct} bursty={bursty}: no conversation stepped");
    }
    std::process::exit(i32::from(failing != 0 || never));
}
