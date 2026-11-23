#![forbid(unsafe_code)]
//! Wallet side of the desktop demo. Builds a regtest-style P2WPKH PSBT from
//! the fixed test key and test UTXO, sends it to the signer over a simulated
//! Cairn session, shows the request as terminal QR codes and writes it as UR
//! strings to a file, then reads the response and verifies the signature.
//!
//! TEST KEYS ONLY. Unreviewed, unaudited, not for real funds.

use std::process::ExitCode;

use cairn_wallet_demo::apps::{Outcome, WalletApp};
use cairn_wallet_demo::carry::{frames_to_ur, qr_art, ur_to_frames};
use cairn_wallet_demo::io::{check_args, has, num, opt, wait_read, write_atomic};
use cairn_wallet_demo::keys::{FEE_SATS, PAY_SATS, UTXO_SATS};
use cairn_wallet_demo::pairing::pair_devices;
use cairn_wallet_demo::BANNER;

const USAGE: &str = "usage: wallet-demo [--request FILE] [--response FILE|-] [--wait-secs N] [--qr-max N] [--no-qr]
  --request FILE    write the request UR parts here (default wallet-request.ur; - is stdout)
  --response FILE   read the signer's response UR parts here (default signer-response.ur; - is stdin)
  --wait-secs N     wait up to N seconds for the response file (default 0)
  --qr-max N        show at most N terminal QR codes (default all)
  --no-qr           show no terminal QR codes";

fn run(args: &[String]) -> Result<ExitCode, String> {
    check_args(
        args,
        &["--no-qr", "--help"],
        &["--request", "--response", "--wait-secs", "--qr-max"],
    )?;
    if has(args, "--help") {
        println!("{USAGE}");
        return Ok(ExitCode::SUCCESS);
    }
    let request_path = opt(args, "--request").unwrap_or_else(|| "wallet-request.ur".into());
    let response_path = opt(args, "--response").unwrap_or_else(|| "signer-response.ur".into());
    let wait = num(args, "--wait-secs", 0)?;
    let qr_max = usize::try_from(num(args, "--qr-max", u64::MAX)?).unwrap_or(usize::MAX);

    // The request's stdout is the UR text itself when it is "-": keep the
    // human text on stderr then.
    let say = |s: &str| {
        if request_path == "-" {
            eprintln!("{s}");
        } else {
            println!("{s}");
        }
    };
    say(BANNER);
    say("wallet: simulated pairing with the signer (test phones, fixed seeds)...");
    let devices = pair_devices()?;
    let mut wallet = WalletApp::new(devices.wallet, devices.signer_fp)?;
    say(&format!(
        "wallet: spend request: test UTXO {UTXO_SATS} sat, pay {PAY_SATS} sat to a made-up address, fee {FEE_SATS} sat, change to the test key"
    ));
    let frames = wallet.request_frames(1_000)?;
    let lines = frames_to_ur(&frames)?;
    let mut text = String::from(
        "# wallet-demo request: UR parts of Cairn frames (type cairn-frame). TEST KEYS ONLY.\n",
    );
    for l in &lines {
        text.push_str(l);
        text.push('\n');
    }
    write_atomic(&request_path, &text)?;
    say(&format!(
        "wallet: request is {} Cairn frame(s), {} UR part(s), written to {request_path}",
        frames.len(),
        lines.len()
    ));
    if !has(args, "--no-qr") {
        for (n, l) in lines.iter().take(qr_max).enumerate() {
            say(&format!(
                "--- QR {} of {} ---\n{}",
                n + 1,
                lines.len(),
                qr_art(l)?
            ));
        }
        if qr_max < lines.len() {
            say(&format!(
                "({} more parts in the file)",
                lines.len() - qr_max
            ));
        }
    }
    say(&format!(
        "wallet: waiting for the response in {response_path} ..."
    ));
    let response = wait_read(&response_path, wait)?;
    let reply = ur_to_frames(&response)?;
    match wallet.finish(&reply, 3_000)? {
        Outcome::Approved { inputs, .. } => {
            say(&format!(
                "wallet: APPROVED. Signed PSBT received; {inputs} input signature(s) verified against the BIP-143 digest of the requested transaction."
            ));
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Rejected(reason) => {
            say(&format!(
                "wallet: the signer REJECTED the request ({reason:?})."
            ));
            Ok(ExitCode::from(3))
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("wallet-demo: {e}\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}
