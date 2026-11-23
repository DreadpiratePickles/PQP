#![forbid(unsafe_code)]
//! Signer side of the desktop demo. Reads the wallet's UR parts from a file
//! or stdin, shows the signer's own summary (outputs, amounts, fee), asks
//! y/n, and writes the response as UR parts.
//!
//! TEST KEYS ONLY. Unreviewed, unaudited, not for real funds.

use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::process::ExitCode;

use cairn_wallet_demo::apps::{summary_text, Request, SignerApp};
use cairn_wallet_demo::carry::{frames_to_ur, ur_to_frames};
use cairn_wallet_demo::io::{check_args, has, num, opt, wait_read, write_atomic};
use cairn_wallet_demo::pairing::pair_devices;
use cairn_wallet_demo::BANNER;

const USAGE: &str =
    "usage: signer-demo [--request FILE|-] [--response FILE|-] [--auto-confirm] [--wait-secs N]
  --request FILE    read the wallet's UR parts here (default -, stdin)
  --response FILE   write the response UR parts here (default signer-response.ur; - is stdout)
  --auto-confirm    answer yes without asking (for non-interactive runs such as make wallet-demo)
  --wait-secs N     wait up to N seconds for the request file (default 0)";

/// Ask y/n on the terminal. The request may be on stdin, so the answer comes
/// from /dev/tty when there is one.
fn ask(question: &str) -> Result<bool, String> {
    eprint!("{question} [y/N] ");
    std::io::stderr().flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    match File::open("/dev/tty") {
        Ok(tty) => BufReader::new(tty).read_line(&mut line),
        Err(_) => std::io::stdin().lock().read_line(&mut line),
    }
    .map_err(|e| format!("reading the answer: {e}"))?;
    Ok(matches!(line.trim(), "y" | "Y" | "yes" | "YES"))
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    check_args(
        args,
        &["--auto-confirm", "--help"],
        &["--request", "--response", "--wait-secs"],
    )?;
    if has(args, "--help") {
        println!("{USAGE}");
        return Ok(ExitCode::SUCCESS);
    }
    let request_path = opt(args, "--request").unwrap_or_else(|| "-".into());
    let response_path = opt(args, "--response").unwrap_or_else(|| "signer-response.ur".into());
    let wait = num(args, "--wait-secs", 0)?;
    let say = |s: &str| {
        if response_path == "-" {
            eprintln!("{s}");
        } else {
            println!("{s}");
        }
    };
    say(BANNER);
    say("signer: simulated pairing with the wallet (test phones, fixed seeds)...");
    let devices = pair_devices()?;
    let mut signer = SignerApp::new(devices.signer, devices.wallet_fp)?;
    let text = wait_read(&request_path, wait)?;
    let frames = ur_to_frames(&text)?;
    say(&format!(
        "signer: read {} Cairn frame(s) from the request",
        frames.len()
    ));
    let reply = match signer.on_frames(&frames, 2_000) {
        Request::Display(summary) => {
            say(&summary_text(&summary));
            say("signer: this signer shows addresses with the testnet prefix (tb); a regtest prefix is not in v1.");
            let approve = if has(args, "--auto-confirm") {
                say("signer: --auto-confirm given, answering yes (demo flag; a real signer asks the user).");
                true
            } else {
                ask("Sign this transaction?")?
            };
            signer.answer(&summary, approve, 2_000)?
        }
        Request::Answered => {
            say("signer: the request was refused by the signer's own checks; sending the refusal.");
            signer.frames_out(2_000)?
        }
        Request::None => return Err("no complete spend request in the input".into()),
    };
    let lines = frames_to_ur(&reply)?;
    let mut out = String::from(
        "# signer-demo response: UR parts of Cairn frames (type cairn-frame). TEST KEYS ONLY.\n",
    );
    for l in &lines {
        out.push_str(l);
        out.push('\n');
    }
    write_atomic(&response_path, &out)?;
    say(&format!(
        "signer: {} signature(s) made; response is {} frame(s), {} UR part(s), written to {response_path}",
        signer.signatures(),
        reply.len(),
        lines.len()
    ));
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("signer-demo: {e}\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}
