//! Authenticated host decisions, trusted adapter observations and per-attempt
//! accounting. None of these values is a send capability.
use super::{Metric, Snapshot, Usage};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Disposition {
    ExpiredUnsent,
    Expired,
    Exhausted,
    Authentication,
    Refused,
    Capacity,
    Cancelled,
    Abandoned,
    Replaced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verification {
    Unsupported,
    Unknown,
    Failed,
    Inconclusive,
    Confirmed,
    Conflict,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallStatus {
    pub snapshot: Snapshot,
    pub revision: u64,
    pub disposition: Option<Disposition>,
    pub retry_at_ms: Option<u64>,
    pub parked: bool,
    pub evidence_count: u64,
    pub verification: Option<Verification>,
    /// Latest evidence for the indicated attempt. Saved remains immutable.
    pub usage: Usage,
    pub cost: Metric,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Control {
    Park,
    Resume,
    Abandon(String),
    Timeout,
    Cancel,
    Lookup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Probe {
    Lookup,
    Cancel,
}

pub(crate) trait AttemptAdapter {
    fn supported(&self, op: Probe) -> Option<bool>;
    fn check(&self, op: Probe, attempt: &str) -> VerificationReply;
}

// This adapter's protocol exposes no way to query or cancel by local attempt.
// Absence of that capability must never be interpreted as non-acceptance.
pub(super) struct Unavailable;

impl AttemptAdapter for Unavailable {
    fn supported(&self, _: Probe) -> Option<bool> {
        Some(false)
    }
    fn check(&self, _: Probe, _: &str) -> VerificationReply {
        VerificationReply::Failed
    }
}

// Constructed by host adapters only. OpenCode currently supports neither
// operation, so its adapter produces no positive attestations.
#[allow(dead_code)]
pub(crate) enum VerificationReply {
    Failed,
    Inconclusive,
    ConfirmedCancel {
        attempt: String,
    },
    NotAccepted {
        attempt: String,
        status: u16,
        body: Vec<u8>,
    },
    Stream {
        attempt: String,
        raw: Vec<u8>,
    },
}

pub(crate) enum Observation {
    Park(bool),
    Timeout,
    Abandon(String),
    Probe(Probe, Verification, Option<Box<super::Transmission>>),
    Meter(Reading),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Measure {
    Input,
    Output,
    CacheRead,
    CacheWrite,
    Reasoning,
    Cost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Tokens,
    MicroUsd,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Merge {
    Delta(String),
    Cumulative(u64),
    Final,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reading {
    pub attempt_id: String,
    pub measure: Measure,
    pub unit: Unit,
    pub merge: Merge,
    pub value: Metric,
}

#[derive(Default)]
pub(crate) struct Meter {
    readings: Vec<Reading>,
}

impl Meter {
    pub(crate) fn push(&mut self, reading: Reading) {
        self.readings.push(reading);
    }

    pub(crate) fn summary(&self, attempt: &str, saved: Option<&Usage>) -> (Usage, Metric) {
        let mut usage = saved.cloned().unwrap_or_default();
        let mut cost = Metric::Unknown;
        for (measure, value) in [
            (Measure::Input, &mut usage.input),
            (Measure::Output, &mut usage.output),
            (Measure::CacheRead, &mut usage.cache_read),
            (Measure::CacheWrite, &mut usage.cache_write),
            (Measure::Reasoning, &mut usage.reasoning),
            (Measure::Cost, &mut cost),
        ] {
            *value = self.resolve(attempt, measure, *value);
        }
        (usage, cost)
    }

    fn resolve(&self, attempt: &str, measure: Measure, original: Metric) -> Metric {
        use Metric::*;
        let mut deltas = std::collections::BTreeMap::new();
        let mut cumulative = std::collections::BTreeMap::new();
        let mut final_value = None;
        let mut missing = Unknown;
        for reading in self
            .readings
            .iter()
            .filter(|r| r.attempt_id == attempt && r.measure == measure)
        {
            if (reading.unit == Unit::MicroUsd) != (measure == Measure::Cost) {
                continue;
            }
            let value = match reading.value {
                Unknown => continue,
                Pending => {
                    missing = Pending;
                    continue;
                }
                Unsupported => {
                    if missing == Unknown {
                        missing = Unsupported;
                    }
                    continue;
                }
                Conflict => return Conflict,
                Known(n) => n,
            };
            let prior = match &reading.merge {
                Merge::Delta(key) if !key.trim().is_empty() => deltas.insert(key, value),
                Merge::Cumulative(version) => cumulative.insert(*version, value),
                Merge::Final => final_value.replace(value),
                Merge::Unknown | Merge::Delta(_) => return Conflict,
            };
            if prior.is_some_and(|old| old != value) {
                return Conflict;
            }
        }
        if matches!(original, Conflict) {
            return Conflict;
        }
        if let Known(n) = original {
            return if final_value.is_some_and(|v| v != n) {
                Conflict
            } else {
                original
            };
        }
        if let Some(n) = final_value {
            return Known(n);
        }
        if let Some((_, n)) = cumulative.last_key_value() {
            return if deltas.is_empty() {
                Known(*n)
            } else {
                Conflict
            };
        }
        if !deltas.is_empty() {
            return deltas
                .into_values()
                .try_fold(0_u64, u64::checked_add)
                .map_or(Conflict, Known);
        }
        if missing != Unknown {
            missing
        } else {
            original
        }
    }
}
