//! Pairing runs for real in both modes: the log shows each step and the
//! conversation after it is clean.
#![forbid(unsafe_code)]

use cairn_accept::{generate, pairing_mode, run, Cell, Mode};

#[test]
fn pairing_runs_in_both_modes() {
    let cell = Cell {
        loss_pct: 0,
        bursty: false,
    };
    let mut seen = Vec::new();
    for seed in [1u64, 2] {
        let outcome = run(&generate(seed, cell), true);
        let mode = pairing_mode(seed);
        let name = if mode == Mode::Optical {
            "optical"
        } else {
            "sas"
        };
        assert_eq!(outcome.pairing_mode, mode);
        assert!(outcome.violations.is_empty(), "{:?}", outcome.violations);
        for line in [
            "-- I and R provisioned",
            &format!("-- paired ({name}), trust: {name}"),
            "-- R promoted by hello",
        ] {
            assert!(
                outcome.log.iter().any(|l| l.starts_with(line)),
                "seed {seed}: no log line {line:?}"
            );
        }
        seen.push(mode);
    }
    assert!(seen.contains(&Mode::Optical) && seen.contains(&Mode::Sas));
}
