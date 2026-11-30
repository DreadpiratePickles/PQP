#![forbid(unsafe_code)]
//! `accept --conversations N --base-seed S --loss {0,20,40} --model {independent,bursty}`
//! Runs N seeded conversations; exits 0 only with zero violations and, when a
//! conversation was long enough for a ratchet step, at least one step. Every
//! conversation either delivers or is a violation (ruling R7-C7 removed the
//! `overtaken` class).
//!
//! U11-STRICT: a message that reached the peer and was never read is a
//! violation (`ArrivedUnread`). A lossy cell exits 0 when clean; 3 when its
//! only violations are never-read cases and every one is on the known list
//! (`known_unread.txt`, compiled in), which is never a pass; 1 for anything
//! else (`cairn_accept::unread_outcome`). 2 is a usage error. The mailbox
//! cell exits 0 or 1 as before.
//!
//! `accept --suite {smoke,accept}` runs the five cells of the Makefile target
//! of that name in one process: exit 1 if any cell is 1, else 3 if any is 3,
//! else 0.

use std::time::Instant;

use cairn_accept::mailbox::HeldClass;
use cairn_accept::{
    generate, run, run_carrier, unread_outcome, Carrier, Cell, UnreadCase, Violation,
};

/// The known never-read cases (U11-STRICT), one per line.
const KNOWN_UNREAD: &str = include_str!("../../known_unread.txt");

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
}

/// The lossy cells of a suite: conversations, base seed, loss, bursty; then
/// the conversations of the cell `internet-basic` (base seed 1). As the
/// Makefile's targets `accept-smoke` and `accept` listed them.
type Suite = ([(u64, u64, u32, bool); 4], u64);

const SMOKE: Suite = (
    [
        (200, 1000, 20, false),
        (200, 2000, 20, true),
        (200, 3000, 40, false),
        (200, 4000, 40, true),
    ],
    50,
);
const ACCEPT: Suite = (
    [
        (2000, 10000, 20, false),
        (2000, 20000, 20, true),
        (2000, 30000, 40, false),
        (2000, 40000, 40, true),
    ],
    200,
);

enum Command {
    Cell(Args),
    Suite(&'static str, Suite),
}

/// `--suite NAME` alone, or one cell. `None` on anything unknown, repeated or
/// without its value.
fn parse_command(args: &[String]) -> Option<Command> {
    if args.first().map(String::as_str) == Some("--suite") {
        return match args {
            [_, name] if name == "smoke" => Some(Command::Suite("smoke", SMOKE)),
            [_, name] if name == "accept" => Some(Command::Suite("accept", ACCEPT)),
            _ => None,
        };
    }
    parse(args).map(Command::Cell)
}

/// `None` on anything unknown, repeated or without its value. `--cell
/// internet-basic` replaces `--loss` and `--model`, which it does not take.
fn parse(args: &[String]) -> Option<Args> {
    let mut values: [Option<&str>; 5] = [None; 5];
    let mut rest = args.iter();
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
        return (cell == "internet-basic" && loss.is_none() && model.is_none()).then_some(Args {
            conversations: conversations?.parse().ok()?,
            base_seed: base_seed?.parse().ok()?,
            cell: INTERNET_BASIC,
            mailbox: true,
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
    })
}

/// What one cell came to: its exit code and its never-read totals.
struct CellResult {
    code: i32,
    unread_messages: u64,
    unread_conversations: u64,
}

fn open_ruling(messages: u64, conversations: u64) -> String {
    format!("OPEN OWNER RULING: silent loss, {messages} messages in {conversations} conversations")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = parse_command(&args) else {
        eprintln!("usage: accept --conversations N --base-seed S --loss {{0,20,40}} --model {{independent,bursty}}");
        eprintln!("   or: accept --conversations N --base-seed S --cell internet-basic");
        eprintln!("   or: accept --suite {{smoke,accept}}");
        std::process::exit(2);
    };
    match command {
        Command::Cell(args) => {
            let result = run_cell(&args);
            if result.unread_conversations > 0 {
                println!(
                    "{}",
                    open_ruling(result.unread_messages, result.unread_conversations)
                );
            }
            std::process::exit(result.code);
        }
        Command::Suite(name, (lossy, mailbox_n)) => {
            let mut cells: Vec<Args> = lossy
                .iter()
                .map(|&(conversations, base_seed, loss_pct, bursty)| Args {
                    conversations,
                    base_seed,
                    cell: Cell { loss_pct, bursty },
                    mailbox: false,
                })
                .collect();
            cells.push(Args {
                conversations: mailbox_n,
                base_seed: 1,
                cell: INTERNET_BASIC,
                mailbox: true,
            });
            let (mut any_one, mut any_three) = (false, false);
            let (mut messages, mut conversations) = (0u64, 0u64);
            for args in &cells {
                let result = run_cell(args);
                any_one |= result.code == 1;
                any_three |= result.code == 3;
                messages += result.unread_messages;
                conversations += result.unread_conversations;
            }
            let code = if any_one {
                1
            } else if any_three {
                3
            } else {
                0
            };
            println!("accept suite {name}: exit {code}");
            if conversations > 0 {
                println!("{}", open_ruling(messages, conversations));
            }
            std::process::exit(code);
        }
    }
}

/// Runs one cell and prints its lines, all but the OPEN OWNER RULING line.
fn run_cell(args: &Args) -> CellResult {
    let (n, base, cell) = (args.conversations, args.base_seed, args.cell);
    let mailbox = args.mailbox;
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
    // U11-STRICT: the never-read cases, and whether any other violation.
    let mut cases: Vec<UnreadCase> = Vec::new();
    let mut other = false;
    let start = Instant::now();
    for i in 0..n {
        let seed = base.wrapping_add(i);
        let scenario = generate(seed, cell);
        let outcome = if mailbox {
            run_carrier(&scenario, false, Carrier::Mailbox)
        } else {
            run(&scenario, false)
        };
        for violation in &outcome.violations {
            match *violation {
                Violation::ArrivedUnread { from, class, count } => cases.push(UnreadCase {
                    seed,
                    from,
                    class,
                    count,
                }),
                _ => other = true,
            }
        }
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
            "  arrived unread: {arrived_unread} messages in {unread_in} conversations (send returned Ok, the frame reached the peer, never delivered; a violation)"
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
    let code = if mailbox {
        i32::from(failing != 0 || never)
    } else {
        let (code, lines) = unread_outcome(
            &cases,
            other || never,
            KNOWN_UNREAD,
            loss_pct as u8,
            bursty,
            base..base.wrapping_add(n),
        );
        for line in &lines {
            println!("{line}");
        }
        code
    };
    CellResult {
        code,
        unread_messages: arrived_unread,
        unread_conversations: unread_in,
    }
}
