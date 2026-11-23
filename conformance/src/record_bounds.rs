//! Readers the F0 oracle needs (rebuild plan 2026-11-21, Section 2 Stage A
//! item 3): the §8 "Record size bound" bullet (line 687), the last chunk
//! index of §10.5 (line 908) and the Braid info suffixes of the label
//! registry (line 97).
//!
//! The plan places these in `conformance/src/spec.rs`, which is a protected
//! path; this new file holds them instead (the move into `spec.rs` is parked
//! for the owner). Same rule as `spec.rs`: every number is read from the
//! frozen text, and anything unexpected panics, naming what was asked for.

const SPEC_TEXT: &str = include_str!("../../docs/spec/cairn-wire-v0.3.md");

/// The hot and cold terms of §8 "Record size bound" (line 687).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordBounds {
    /// "at most 11,932 bytes of plaintext".
    pub hot_total: usize,
    /// The `2` of "2 x 1,700": sending chains counted.
    pub send_chains: usize,
    /// "at most 1,700 bytes each" (one sending chain).
    pub send_chain: usize,
    /// The `3` of "3 x 1,616": receive chains counted.
    pub recv_chains: usize,
    /// "at most 1,616 bytes each" (one receive chain).
    pub recv_chain: usize,
    /// The `64` of "64 skipped entries of 56 bytes".
    pub skipped_rows: usize,
    /// The `56` of "64 skipped entries of 56 bytes".
    pub skipped_row: usize,
    /// "3,584 bytes" (all skipped rows).
    pub skipped_total: usize,
    /// "at most 100 bytes of status, cadence counters and A values".
    pub status: usize,
    /// The cold terms with a byte count, in text order: the decapsulation key,
    /// the four objects (HDR, EK, CT1, CT2), the authenticator keys, the
    /// ratchet state ("about 300") and the Encaps1 state.
    pub cold_terms: Vec<usize>,
    /// "about 7.3 KB in all", as bytes (7.3 x 1,000).
    pub cold_about: usize,
    /// 1-based line of the bullet.
    pub line: usize,
}

/// `N` or `N,NNN` at the start of `text` (after spaces), and the rest.
fn leading_number(text: &str, what: &str) -> (usize, usize) {
    let trimmed = text.trim_start();
    let skipped = text.len() - trimmed.len();
    let len = trimmed
        .char_indices()
        .take_while(|(_, c)| c.is_ascii_digit() || *c == ',')
        .map(|(i, c)| i + c.len_utf8())
        .last()
        .unwrap_or(0);
    let digits: String = trimmed[..len]
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let value = digits
        .parse::<usize>()
        .unwrap_or_else(|_| panic!("record bound: no number for {what} in {text:?}"));
    (value, skipped + len)
}

/// The number that follows `anchor`, which must occur exactly once in `text`.
fn number_after(text: &str, anchor: &str) -> usize {
    let hits = text.matches(anchor).count();
    if hits != 1 {
        panic!("record bound: {anchor:?} occurs {hits} times in the bullet, expected 1");
    }
    let at = text.find(anchor).unwrap() + anchor.len();
    leading_number(&text[at..], anchor).0
}

/// The number that ends just before `suffix`, which must occur exactly once.
fn number_before(text: &str, suffix: &str) -> usize {
    let hits = text.matches(suffix).count();
    if hits != 1 {
        panic!("record bound: {suffix:?} occurs {hits} times in the bullet, expected 1");
    }
    let end = text.find(suffix).unwrap();
    let head = &text[..end];
    let start = head
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_digit() || *c == ',')
        .last()
        .map(|(i, _)| i)
        .unwrap_or_else(|| panic!("record bound: no number before {suffix:?}"));
    leading_number(&head[start..], suffix).0
}

impl RecordBounds {
    /// Parse the bullet out of a specification text. Panics unless exactly one
    /// line starts with `- **Record size bound` and its hot terms add up to
    /// its stated total, as the bullet's own sum says.
    pub fn parse(text: &str) -> RecordBounds {
        let hits: Vec<(usize, &str)> = text
            .lines()
            .enumerate()
            .filter(|(_, line)| line.starts_with("- **Record size bound"))
            .collect();
        if hits.len() != 1 {
            panic!(
                "record bound: expected one \"Record size bound\" bullet, found {}",
                hits.len()
            );
        }
        let (index, bullet) = hits[0];
        let hot_total = number_after(bullet, "That is at most ");
        // The bullet's own sum: "(2 x 1,700 + 3 x 1,616 + 3,584 + 100)".
        let open = bullet
            .find("bytes of plaintext (")
            .unwrap_or_else(|| panic!("record bound: no sum after the hot total"));
        let sum = &bullet[open + "bytes of plaintext (".len()..];
        let sum = &sum[..sum
            .find(')')
            .unwrap_or_else(|| panic!("record bound: unclosed sum"))];
        let terms: Vec<&str> = sum.split(" + ").collect();
        if terms.len() != 4 {
            panic!("record bound: expected four hot terms, found {sum:?}");
        }
        let product = |term: &str| -> (usize, usize) {
            let (count, rest) = term
                .split_once(" x ")
                .unwrap_or_else(|| panic!("record bound: {term:?} is not \"N x M\""));
            (
                leading_number(count, "count").0,
                leading_number(rest, "term").0,
            )
        };
        let (send_chains, send_chain) = product(terms[0]);
        let (recv_chains, recv_chain) = product(terms[1]);
        let skipped_total = leading_number(terms[2], "skipped term").0;
        let status = leading_number(terms[3], "status term").0;
        let skipped_rows = number_before(bullet, " skipped entries of ");
        let skipped_row = number_after(bullet, " skipped entries of ");
        // The prose states each term once more; they must agree with the sum.
        let prose = [
            (
                number_before(bullet, " bytes each; three receive"),
                send_chain,
            ),
            (number_before(bullet, " bytes each; 64 skipped"), recv_chain),
            (number_before(bullet, " bytes; and at most"), skipped_total),
            (number_before(bullet, " bytes of status"), status),
        ];
        for (stated, summed) in prose {
            if stated != summed {
                panic!("record bound: prose term {stated} differs from the sum's {summed}");
            }
        }
        if send_chains * send_chain + recv_chains * recv_chain + skipped_total + status != hot_total
            || skipped_rows * skipped_row != skipped_total
        {
            panic!("record bound: the hot terms do not add up to {hot_total}");
        }
        let objects_at = bullet
            .find("for re-emission (")
            .unwrap_or_else(|| panic!("record bound: no object sizes"));
        let objects = &bullet[objects_at + "for re-emission (".len()..];
        let objects = &objects[..objects
            .find(" bytes)")
            .unwrap_or_else(|| panic!("record bound: unclosed object sizes"))];
        let mut cold_terms = vec![number_after(bullet, "decapsulation key (")];
        cold_terms.extend(
            objects
                .split(" + ")
                .map(|term| leading_number(term, "object").0),
        );
        cold_terms.push(number_after(bullet, "authenticator keys ("));
        cold_terms.push(number_before(bullet, " bytes of ratchet state"));
        cold_terms.push(number_after(bullet, "Encaps1 state of "));
        let about = bullet
            .find(" KB in all")
            .unwrap_or_else(|| panic!("record bound: no cold total"));
        let head = &bullet[..about];
        let figure = head
            .rsplit(' ')
            .next()
            .unwrap_or_else(|| panic!("record bound: no cold figure"));
        let (whole, tenth) = figure
            .split_once('.')
            .unwrap_or_else(|| panic!("record bound: cold figure {figure:?} is not N.N"));
        let cold_about =
            leading_number(whole, "cold KB").0 * 1000 + leading_number(tenth, "cold tenth").0 * 100;
        RecordBounds {
            hot_total,
            send_chains,
            send_chain,
            recv_chains,
            recv_chain,
            skipped_rows,
            skipped_row,
            skipped_total,
            status,
            cold_terms,
            cold_about,
            line: index + 1,
        }
    }
}

/// The bounds of the frozen file.
pub fn record_bounds() -> RecordBounds {
    RecordBounds::parse(SPEC_TEXT)
}

/// The last chunk index before emission restarts at 0, from the §10.5 bullet
/// "... rateless up to index N; after index N emission restarts at index 0"
/// (line 908). Panics unless the bullet occurs once and names one index twice.
pub fn braid_last_index_in(text: &str) -> u8 {
    let hits: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("rateless up to index "))
        .collect();
    if hits.len() != 1 {
        panic!(
            "braid last index: expected one bullet, found {}",
            hits.len()
        );
    }
    let first = number_after(hits[0], "rateless up to index ");
    let second = number_after(hits[0], "; after index ");
    if first != second {
        panic!("braid last index: the bullet names {first} and {second}");
    }
    u8::try_from(first).unwrap_or_else(|_| panic!("braid last index {first} is not a byte"))
}

/// [`braid_last_index_in`] of the frozen file.
pub fn braid_last_index() -> u8 {
    braid_last_index_in(SPEC_TEXT)
}

/// The strings the Braid appends to `PROTOCOL_INFO`, in the order of the
/// label registry's description of `cairn/v1/braid_mlkem768_hmac-sha256`
/// (line 97): every double-quoted string of that row's description cell.
pub fn braid_info_suffixes_in(text: &str) -> Vec<String> {
    let rows: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("| `cairn/v1/braid_"))
        .collect();
    if rows.len() != 1 {
        panic!(
            "braid info: expected one registry row, found {}",
            rows.len()
        );
    }
    let cells: Vec<&str> = rows[0].split('|').map(str::trim).collect();
    let description = cells
        .get(3)
        .unwrap_or_else(|| panic!("braid info: the row has no description cell"));
    let parts: Vec<&str> = description.split('"').collect();
    let quoted: Vec<String> = parts
        .iter()
        .skip(1)
        .step_by(2)
        .map(|s| s.to_string())
        .collect();
    if quoted.is_empty() || parts.len() % 2 == 0 {
        panic!("braid info: no balanced quoted strings in {description:?}");
    }
    quoted
}

/// [`braid_info_suffixes_in`] of the frozen file.
pub fn braid_info_suffixes() -> Vec<String> {
    braid_info_suffixes_in(SPEC_TEXT)
}
