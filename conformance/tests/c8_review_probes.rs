#![forbid(unsafe_code)]
//! Probes of the C8 oracle review (`stages/03_verify/output/c8_oracle_review.md`),
//! written by the reviewing session, not by the oracle writer. They are not
//! checklist units and are not in `make verify`. Each asks for a point of
//! proposed ruling R7-C8 and the v0.4 draft (`docs/spec-drafts/v0.4/capabilities.md`)
//! that the ten C8 units do not reach; each fails against the reviewer's
//! throwaway prototype mutant named in the review's section 6, and against
//! the baseline. The fixtures are a verbatim copy of the oracle's
//! (`c8_review_probes/fixtures.rs`).

#[path = "c8_review_probes/fixtures.rs"]
mod fixtures;

#[test]
fn c8_probe_k_rows_erase_the_entry() {
    fixtures::probe_k_rows_erase_the_entry()
}

#[test]
fn c8_probe_version_before_length() {
    fixtures::probe_version_before_length()
}

#[test]
fn c8_probe_resend_interval_doubles_to_ceiling() {
    fixtures::probe_resend_interval_doubles_to_ceiling()
}

#[test]
fn c8_probe_k_rows_counted() {
    fixtures::probe_k_rows_counted()
}

#[test]
fn c8_probe_refused_statement_acknowledges_nothing() {
    fixtures::probe_refused_statement_acknowledges_nothing()
}
