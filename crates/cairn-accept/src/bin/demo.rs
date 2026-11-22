#![forbid(unsafe_code)]
//! A short simulated conversation between two Cairn devices over a lossy
//! channel, with one power loss on each side. Exits 0 only if no invariant is
//! violated. The devices start from a shared test seed (no pairing wiring
//! yet); there is no ratchet healing, no Braid and no radio.

use cairn_accept::{run, Scenario, Step};
use cairn_sim::LossModel;

fn main() {
    let mut steps = Vec::new();
    for n in 0..20u8 {
        let side = n % 2;
        if n == 6 {
            steps.push(Step::PowerLoss {
                side: 0,
                after: 2,
                torn: true,
            });
        }
        if n == 13 {
            steps.push(Step::PowerLoss {
                side: 1,
                after: 1,
                torn: false,
            });
        }
        steps.push(Step::Send {
            side,
            len: 8 + usize::from(n),
        });
    }
    let scenario = Scenario {
        seed: 11,
        loss: LossModel::Independent { loss_ppm: 200_000 },
        duplicate_ppm: 0,
        steps,
    };
    let outcome = run(&scenario, true);
    println!("Cairn demo: 10 messages each way, 20% frame loss, one power loss on each side.");
    println!("(I = the device that paired first, R = the other.)\n");
    for line in &outcome.log {
        println!("{line}");
    }
    let s = outcome.stats;
    println!(
        "\nsummary: {} sent, {} delivered, {} frames on the air, {} reboots ({} from injected power loss), {} sends refused, {} violations",
        s.sent,
        s.delivered,
        s.frames,
        s.reboots,
        s.power_losses,
        s.capped + s.send_errors,
        outcome.violations.len()
    );
    for v in &outcome.violations {
        println!("VIOLATION: {v:?}");
    }
    std::process::exit(i32::from(!outcome.violations.is_empty()));
}
