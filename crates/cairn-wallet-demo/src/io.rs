//! File and argument helpers for the two binaries.

use std::fs;
use std::io::Read;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Write `text` to `path` atomically (temp file, then rename), so a reader
/// polling for the file never sees half of it. `-` writes to stdout.
///
/// # Errors
/// The I/O error, as text.
pub fn write_atomic(path: &str, text: &str) -> Result<(), String> {
    if path == "-" {
        print!("{text}");
        return Ok(());
    }
    let tmp = format!("{path}.tmp");
    fs::write(&tmp, text).map_err(|e| format!("write {tmp}: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename {tmp} to {path}: {e}"))
}

/// The text of `path`, waiting up to `wait_secs` for it to appear; `-` reads
/// all of stdin.
///
/// # Errors
/// Timeout or an I/O error, as text.
pub fn wait_read(path: &str, wait_secs: u64) -> Result<String, String> {
    if path == "-" {
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| format!("stdin: {e}"))?;
        return Ok(s);
    }
    let start = Instant::now();
    loop {
        if Path::new(path).exists() {
            return fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"));
        }
        if start.elapsed() >= Duration::from_secs(wait_secs) {
            return Err(format!("{path} did not appear within {wait_secs} s"));
        }
        sleep(Duration::from_millis(100));
    }
}

/// The value after `flag`, if present.
#[must_use]
pub fn opt(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1).cloned())
}

#[must_use]
pub fn has(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

/// Refuse arguments that are not among `known` flags (and their values).
///
/// # Errors
/// The first unknown argument.
pub fn check_args(args: &[String], flags: &[&str], valued: &[&str]) -> Result<(), String> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if valued.contains(&a) {
            i += 2;
        } else if flags.contains(&a) {
            i += 1;
        } else {
            return Err(format!("unknown argument {a}"));
        }
    }
    Ok(())
}

/// Parse a number option, with a default.
///
/// # Errors
/// If present and not a number.
pub fn num(args: &[String], flag: &str, default: u64) -> Result<u64, String> {
    match opt(args, flag) {
        None => Ok(default),
        Some(v) => v.parse().map_err(|_| format!("{flag} needs a number")),
    }
}
