//! How many `OvertakenResync` conversations a run of `accept` may have.

use std::collections::BTreeSet;

/// Both limits are independent; with neither, none is allowed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// The classified seeds must be exactly these.
    pub expected: Option<BTreeSet<u64>>,
    /// At most this share of the conversations may be classified.
    pub max_percent: Option<u64>,
}

impl Limits {
    /// Every limit the classified seeds of `conversations` runs break.
    #[must_use]
    pub fn broken(&self, classified: &BTreeSet<u64>, conversations: u64) -> Vec<String> {
        let mut out = Vec::new();
        if self.expected.is_none() && self.max_percent.is_none() && !classified.is_empty() {
            out.push(format!(
                "overtaken seeds {classified:?}, and no limit was given"
            ));
        }
        if let Some(expected) = &self.expected {
            if expected != classified {
                out.push(format!(
                    "overtaken seeds {classified:?}, expected exactly {expected:?}"
                ));
            }
        }
        if let Some(percent) = self.max_percent {
            let count = classified.len() as u64;
            if u128::from(count) * 100 > u128::from(percent) * u128::from(conversations) {
                out.push(format!(
                    "{count} of {conversations} conversations overtaken, more than {percent}%"
                ));
            }
        }
        out
    }
}
