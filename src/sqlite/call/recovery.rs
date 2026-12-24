//! Additional records in the immutable Call chain. Replaying decisions never
//! executes an adapter or recreates a permit.
use super::*;

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Renewal {
    pub(super) revision: u64,
    pub(super) basis: String,
    pub(super) expected: String,
}

impl Renewal {
    pub(super) fn new(expected: &CallStatus, basis: &str) -> Result<Self> {
        if expected.revision == 0
            || !valid_digest(basis)
            || expected.disposition != Some(Disposition::ExpiredUnsent)
            || expected.snapshot.state != CallState::Closed
            || expected.snapshot.debits != 0
            || expected.snapshot.attempts != 0
        {
            return Err(Error::Conflict);
        }
        Ok(Self {
            revision: expected.revision,
            basis: basis.into(),
            expected: digest(&canonical(expected)?),
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Review {
    pub(super) id: String,
    pub(super) prior: u64,
    pub(super) binding: String,
    pub(super) decision: Decision,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) enum Decision {
    Expire,
    Park(bool),
    Timeout,
    Abandon(String),
    CancelUnsent,
    Meter(Reading),
    Probe {
        attempt: String,
        operation: Probe,
        verification: Verification,
        evidence: Option<(Pin, Box<ResultKind>)>,
    },
}

impl Review {
    pub(super) fn pins(&self) -> Vec<Edge<'_>> {
        match &self.decision {
            Decision::Probe {
                evidence: Some((pin, outcome)),
                ..
            } => outcome.pins(pin),
            _ => vec![],
        }
    }
}

impl ResultKind {
    pub(super) fn failure(&self) -> Option<crate::trace::CallFailure> {
        use crate::trace::CallFailure;
        Some(match self {
            Self::Saved { .. } => return None,
            Self::Uncertain => CallFailure::Uncertain,
            Self::Transient => CallFailure::RateLimited,
            Self::Rejected(401 | 403) => CallFailure::Authentication,
            Self::Rejected(413) => CallFailure::Capacity,
            Self::Rejected(_) => CallFailure::Refused,
        })
    }
    pub(super) fn pins<'a>(&'a self, frames: &'a Pin) -> Vec<Edge<'a>> {
        let mut pins = vec![("frames", "sse", frames)];
        if let Self::Saved { output, .. } = self {
            pins.push(("output", "utf8", output));
        }
        pins
    }

    fn rejection(status: u16, raw: &[u8]) -> Self {
        let Ok(body) = provider::json::decode(raw) else {
            return Self::Uncertain;
        };
        let error = &body["error"];
        if !error.is_object() && !error.is_string() || error["accepted"] == true {
            return Self::Uncertain;
        }
        match status {
            429 if error["type"] == "rate_limit_exceeded" && error["accepted"] == false => {
                Self::Transient
            }
            400 if error["code"] == "context_length_exceeded" => Self::Rejected(413),
            400 | 401 | 403 | 404 | 405 | 413 | 422 => Self::Rejected(status),
            _ => Self::Uncertain,
        }
    }

    pub(super) fn publish(local: &Local, result: &Transmission) -> Result<(Pin, Box<Self>)> {
        let frames = Pin::publish(local, result.raw())?;
        let outcome = match result.outcome() {
            Outcome::Complete {
                stop,
                native_stop,
                output,
                remote_id,
                model,
                usage,
            } => {
                if frames.length == 0 || std::str::from_utf8(output).is_err() {
                    return Err(Error::Invalid);
                }
                let output = Pin::publish(local, output)?;
                let saved = Saved {
                    response_id: random_id(),
                    attempt_id: result.attempt_id().into(),
                    original_digest: frames.digest.clone(),
                    output_digest: output.digest.clone(),
                    native_stop: native_stop.clone(),
                    stop: *stop,
                    remote_id: remote_id.clone(),
                    model: model.clone(),
                    usage: usage.clone(),
                };
                Self::Saved {
                    saved: Box::new(saved),
                    output,
                }
            }
            Outcome::Uncertain => Self::Uncertain,
            Outcome::Rejected(status) => Self::rejection(*status, result.raw()),
        };
        frames.verify(local, result.raw())?;
        Ok((frames, Box::new(outcome)))
    }
}

#[derive(Default)]
pub(super) struct Recovery {
    // Derived from the append-only chain, not another persisted status.
    pub(super) first_failure: Option<crate::trace::CallFailure>,
    pub(super) disposition: Option<Disposition>,
    pub(super) retry_at_ms: Option<u64>,
    pub(super) parked: bool,
    pub(super) verification: Option<Verification>,
    pub(super) evidence_count: u64,
    pub(super) meter: Meter,
    pub(super) attempts: Vec<String>,
}

impl Chain {
    pub(super) fn status(&self, boot: &str) -> CallStatus {
        let mut snapshot = self.snapshot.clone();
        if snapshot.state == CallState::Sending && self.boot.as_deref() != Some(boot) {
            snapshot.state = CallState::Uncertain;
        }
        let (usage, cost) = self.recovery.meter.summary(
            self.recovery.attempts.last().map_or("", String::as_str),
            snapshot.saved.as_ref().map(|s| &s.usage),
        );
        CallStatus {
            snapshot,
            revision: self.tail,
            disposition: self.recovery.disposition,
            retry_at_ms: self.recovery.retry_at_ms,
            parked: self.recovery.parked,
            verification: self.recovery.verification,
            evidence_count: self.recovery.evidence_count,
            usage,
            cost,
        }
    }

    pub(super) fn ready(&self, at_ms: u64) -> bool {
        let s = &self.snapshot;
        s.state == CallState::Prepared
            && !self.recovery.parked
            && s.remaining > 0
            && s.attempts < s.max_attempts
            && at_ms < s.deadline_ms
            && self.recovery.retry_at_ms.is_none_or(|retry| at_ms >= retry)
            && at_ms >= s.prepared_ms
            && at_ms < self.first.valid_until_ms
    }

    fn close(&mut self, cause: Disposition) {
        self.snapshot.state = CallState::Closed;
        self.recovery.disposition = Some(cause);
        self.recovery.retry_at_ms = None;
    }

    pub(super) fn review(&mut self, review: Review, at_ms: u64) -> Result<()> {
        if self.tail != review.prior || !valid_digest(&review.binding) {
            return Err(Error::Domain);
        }
        let s = &self.snapshot;
        match review.decision {
            Decision::CancelUnsent
                if s.state == CallState::Prepared
                    && s.attempts == 0
                    && s.debits == 0
                    && self.recovery.attempts.is_empty() =>
            {
                self.close(Disposition::Abandoned);
            }
            Decision::Expire if at_ms >= s.deadline_ms && s.state == CallState::Prepared => {
                let disposition =
                    if s.attempts == 0 && s.debits == 0 && self.recovery.attempts.is_empty() {
                        Disposition::ExpiredUnsent
                    } else {
                        Disposition::Expired
                    };
                self.close(disposition);
            }
            Decision::Park(value)
                if s.state == CallState::Prepared
                    && at_ms < s.deadline_ms
                    && self.recovery.parked != value =>
            {
                self.recovery.parked = value;
            }
            Decision::Timeout if s.state == CallState::Sending => {
                self.snapshot.state = CallState::Uncertain;
            }
            Decision::Abandon(reason)
                if s.state == CallState::Uncertain && valid_digest(&reason) =>
            {
                self.close(Disposition::Abandoned);
            }
            Decision::Meter(reading) if self.recovery.attempts.contains(&reading.attempt_id) => {
                self.recovery.meter.push(reading);
                self.recovery.evidence_count += 1;
            }
            Decision::Probe {
                attempt,
                operation,
                verification,
                evidence,
            } if s.current_attempt.as_ref() == Some(&attempt) => {
                self.recovery.verification = Some(verification);
                if let Some((frames, outcome)) = evidence {
                    if operation != Probe::Lookup {
                        return Err(Error::Domain);
                    }
                    self.resolve(&attempt, frames, *outcome, at_ms)?;
                } else if matches!(s.state, CallState::Sending | CallState::Uncertain) {
                    self.recovery.evidence_count += 1;
                    if verification == Verification::Confirmed && operation == Probe::Cancel {
                        self.close(Disposition::Cancelled);
                    } else {
                        self.snapshot.state = CallState::Uncertain;
                    }
                } else {
                    self.recovery.evidence_count += 1;
                }
            }
            _ => return Err(Error::Domain),
        }
        Ok(())
    }

    pub(super) fn resolve(
        &mut self,
        attempt: &str,
        frames: Pin,
        outcome: ResultKind,
        at_ms: u64,
    ) -> Result<()> {
        if !self.recovery.attempts.iter().any(|a| a == attempt) {
            return Err(Error::Domain);
        }
        if let ResultKind::Saved { saved, output } = &outcome
            && (!issued_id(&saved.response_id)
                || saved.attempt_id != attempt
                || saved.original_digest != frames.digest
                || saved.output_digest != output.digest
                || frames.length == 0)
        {
            return Err(Error::Domain);
        }
        self.recovery.evidence_count += 1;
        let s = &mut self.snapshot;
        if !matches!(s.state, CallState::Sending | CallState::Uncertain)
            || s.current_attempt.as_deref() != Some(attempt)
        {
            // Late or conflicting evidence is pinned, but cannot rewrite a
            // business conclusion, even after cancellation or abandonment.
            if let Some(saved) = &s.saved
                && saved.original_digest != frames.digest
            {
                self.recovery.verification = Some(Verification::Conflict);
            }
            return Ok(());
        }
        if self.recovery.first_failure.is_none() {
            self.recovery.first_failure = outcome.failure();
        }
        match outcome {
            ResultKind::Saved { saved, output } => {
                s.state = CallState::Saved;
                s.saved = Some(*saved);
                self.result = Some((frames, output));
            }
            ResultKind::Uncertain => {
                s.state = CallState::Uncertain;
                if self.recovery.verification == Some(Verification::Confirmed) {
                    self.recovery.verification = Some(Verification::Inconclusive);
                }
            }
            ResultKind::Rejected(status) => self.close(match status {
                401 | 403 => Disposition::Authentication,
                413 => Disposition::Capacity,
                _ => Disposition::Refused,
            }),
            ResultKind::Transient => {
                let retry = at_ms.saturating_add(self.first.backoff_ms);
                if s.attempts >= s.max_attempts {
                    self.close(Disposition::Exhausted);
                } else if at_ms >= s.deadline_ms || retry >= s.deadline_ms {
                    self.close(Disposition::Expired);
                } else {
                    s.state = CallState::Prepared;
                    s.current_attempt = None;
                    self.recovery.retry_at_ms = Some(retry);
                }
            }
        }
        Ok(())
    }
}
