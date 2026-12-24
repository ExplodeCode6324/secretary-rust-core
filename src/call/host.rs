//! The host authenticates and accounts for calls on the Store's single writer.
//! Network I/O and its credential never enter a transaction or a queued job.
use super::{
    AttemptAdapter, CallStatus, Control, Observation, Outcome, Probe, Reading, Verification,
    VerificationReply, transport,
};
#[cfg(test)]
use super::{CallEvidence, StorageAccounting, TransferTiming};
use super::{
    CallSlot, CallState, Calls, Endpoint, Frozen, RequestPlan, Resolved, SendPermit, Snapshot,
    Transmission, now_ms, provider,
};
use crate::queue::{CallJob, Queue};
use crate::types::{CommandId, Result};
use crate::{Error, Handle, trace};

impl Handle<'_> {
    /// Resolve only this original command's local receipt after reopening.
    /// A renewal may be queried with its original or successor slot.
    /// Neither a hit nor a miss grants permission to transmit.
    pub fn reconcile_call(&self, key: &str, slot: &CallSlot) -> Result<Option<Snapshot>> {
        let _scope = self
            .store
            .trace
            .operation("call_reconcile", Some(key), None);
        self.store
            .io
            .reconcile_call(&self.actor, CommandId::new(key)?, slot)
            .inspect(observe_lookup)
            .inspect_err(trace::read_failure)
    }

    fn assemble(&self, plan: RequestPlan) -> Result<(Resolved, Frozen)> {
        let io = &self.store.io;
        io.authorize_append(&self.actor)?;
        let current = self.store.status()?;
        let receipt = &plan.input.receipt;
        if receipt.domain_id != current.domain_id
            || receipt.restore_epoch != current.restore_epoch
            || receipt.takeover_id != current.takeover_id
            || receipt.principal != self.actor.0
            || plan.grant_rev != current.grant_revision
        {
            return Err(Error::Denied);
        }
        if [plan.settings_rev, plan.context_rev, plan.timeout_ms]
            .iter()
            .any(|&v| v == 0 || i64::try_from(v).is_err())
            || i64::try_from(plan.backoff_ms).is_err()
            || i64::try_from(plan.credit).is_err()
            || plan.retry_limit.checked_add(1).is_none()
        {
            return Err(Error::Invalid);
        }
        let now = now_ms()?;
        if now == 0
            || i64::try_from(plan.limits.valid_until_ms).is_err()
            || now >= plan.limits.valid_until_ms
        {
            return Err(Error::Unsupported);
        }
        // The legacy live owner approves only a tool-free first step.
        // Only a role-owned StepContext can reach adapter revision two.
        if plan.limits.endpoint == Endpoint::OpenCode
            && (plan.retry_limit != 0
                || plan.credit != 1
                || (plan.step.is_none() && !plan.tools.is_empty()))
        {
            return Err(Error::Denied);
        }
        let resolved = io.resolve_call(&self.actor, plan)?;
        let frozen = provider::encode(&resolved)?;
        Ok((resolved, frozen))
    }
}

fn observe_status(status: &CallStatus) {
    trace::call_state(&status.snapshot);
    trace::observed_revision(status.revision);
}

fn observe_lookup(found: &Option<Snapshot>) {
    if let Some(snapshot) = found {
        trace::call_state(snapshot);
    }
}

fn binding(input: &impl serde::Serialize) -> Result<(usize, String)> {
    let bytes = serde_json::to_vec(input).map_err(|_| Error::Invalid)?;
    Ok((bytes.len(), crate::types::digest(&bytes)))
}

fn encoded_size(plan: &impl serde::Serialize) -> Result<usize> {
    serde_json::to_vec(plan)
        .map(|bytes| bytes.len())
        .map_err(|_| Error::Invalid)
}

fn submit<T: Send + 'static>(
    queue: &Queue,
    job: CallJob,
    token: &str,
    key: &str,
    payload: usize,
    work: impl FnOnce(&Handle<'_>, CommandId<'_>) -> Result<T> + Send + 'static,
) -> Result<T> {
    let id = key.to_owned();
    let bytes = payload
        .checked_add(token.len())
        .and_then(|n| n.checked_add(id.len()))
        .ok_or(Error::Busy)?;
    let token = token.to_owned();
    let name = match job {
        CallJob::Prepare => "call_prepare",
        CallJob::Renew => "call_renew",
        CallJob::Control => "call_control",
        CallJob::Meter => "call_meter",
        CallJob::Begin => "call_begin",
        CallJob::Finish => "call_finish",
        CallJob::Read => return Err(Error::Invalid),
    };
    queue.call_job(job, key, bytes, move |store| {
        let _scope = store.trace.operation(name, Some(&id), None);
        (|| {
            store.require_ready()?;
            let actor = store.authenticate(&token)?;
            work(&actor, CommandId::new(&id)?)
        })()
        .inspect_err(trace::failure)
    })
}

fn read<T: Send + 'static>(
    queue: &Queue,
    name: &'static str,
    token: &str,
    slot: &CallSlot,
    work: impl FnOnce(&Handle<'_>, &CallSlot) -> Result<T> + Send + 'static,
) -> Result<T> {
    let (token, slot) = (token.to_owned(), slot.clone());
    let bytes = token.len() + slot.owner.0.len();
    queue.call_job(CallJob::Read, name, bytes, move |store| {
        let _scope = store.trace.operation(name, None, None);
        store.require_ready()?;
        let actor = store.authenticate(&token)?;
        work(&actor, &slot).inspect_err(trace::read_failure)
    })
}

impl Calls for Queue {
    fn prepare_call(&self, token: &str, key: &str, plan: RequestPlan) -> Result<Snapshot> {
        if plan.step.is_some() {
            return Err(Error::Denied);
        }
        self.prepare_step_inner(token, key, plan)
    }

    fn replan_call(
        &self,
        token: &str,
        key: &str,
        expected: &Snapshot,
        replacement: RequestPlan,
    ) -> Result<Snapshot> {
        if replacement.step.is_some() {
            return Err(Error::Denied);
        }
        self.replan_inner(token, key, expected, replacement)
    }

    fn call_status(&self, token: &str, slot: &CallSlot) -> Result<CallStatus> {
        read(self, "call_status", token, slot, |host, slot| {
            host.store
                .io
                .call_status(&host.actor, slot)
                .inspect(observe_status)
        })
    }

    fn renew_call(
        &self,
        token: &str,
        key: &str,
        expected: &CallStatus,
        basis: &str,
        plan: RequestPlan,
    ) -> Result<Snapshot> {
        if plan.step.is_some() {
            return Err(Error::Denied);
        }
        self.renew_step_inner(token, key, expected, basis, plan)
    }

    fn control_call(
        &self,
        token: &str,
        key: &str,
        expected: &CallStatus,
        action: Control,
    ) -> Result<CallStatus> {
        let (size, binding) = binding(&(expected, &action))?;
        let observation = match action {
            Control::Lookup => {
                return self.check_attempt(
                    token,
                    key,
                    expected,
                    Probe::Lookup,
                    &super::recovery::Unavailable,
                );
            }
            Control::Cancel => {
                return self.check_attempt(
                    token,
                    key,
                    expected,
                    Probe::Cancel,
                    &super::recovery::Unavailable,
                );
            }
            Control::Park => Observation::Park(true),
            Control::Resume => Observation::Park(false),
            Control::Timeout => Observation::Timeout,
            Control::Abandon(text) if !text.trim().is_empty() => {
                Observation::Abandon(crate::types::digest(text.as_bytes()))
            }
            Control::Abandon(_) => return Err(Error::Invalid),
        };
        let expected = expected.clone();
        submit(self, CallJob::Control, token, key, size, move |host, id| {
            trace::expected_revision(expected.revision);
            host.store
                .io
                .review_call(&host.actor, id, &expected, binding, observation)
                .inspect(observe_status)
        })
    }

    fn begin_send(
        &self,
        token: &str,
        key: &str,
        current: RequestPlan,
        credential: String,
    ) -> Result<SendPermit> {
        if current.step.is_some() {
            return Err(Error::Denied);
        }
        self.begin_step_inner(token, key, current, credential)
    }

    fn finish_call(&self, token: &str, key: &str, result: Transmission) -> Result<Snapshot> {
        // A matching late result still belongs to its original attempt. Do
        // not re-run the guards for *new* transmissions on this receipt.
        submit(
            self,
            CallJob::Finish,
            token,
            key,
            result.raw().len(),
            move |host, id| host.store.io.finish_call_tx(&host.actor, id, &result),
        )
    }

    fn call_snapshot(&self, token: &str, slot: &CallSlot) -> Result<Option<Snapshot>> {
        read(self, "call_snapshot", token, slot, |host, slot| {
            host.store
                .io
                .call_snapshot(&host.actor, slot)
                .inspect(observe_lookup)
        })
    }

    fn saved_output(&self, token: &str, slot: &CallSlot) -> Result<Vec<u8>> {
        read(self, "call_output", token, slot, |host, slot| {
            host.store
                .io
                .saved_output(&host.actor, slot)
                .inspect(|_| trace::record("reused"))
        })
    }
}

impl Queue {
    /// Owner-only read of the frozen request, inspection, status, and (when
    /// Saved) raw SSE stream for a committed Call slot in unit tests.
    ///
    /// Re-verifies live authorization over every referenced source before and
    /// after reading CAS pins; never mutates business state or mints a permit.
    #[cfg(test)]
    pub(crate) fn call_evidence(&self, token: &str, slot: &CallSlot) -> Result<CallEvidence> {
        read(self, "call_snapshot", token, slot, |host, slot| {
            host.store.io.call_evidence(&host.actor, slot)
        })
    }

    /// Owner-only read of storage, WAL, and deduplicated CAS byte accounting in tests.
    #[cfg(test)]
    pub(crate) fn storage_accounting(&self, token: &str) -> Result<StorageAccounting> {
        let cred = token.to_owned();
        self.call_job(
            CallJob::Read,
            "storage_accounting",
            token.len(),
            move |store| {
                store.require_ready()?;
                let actor = store.authenticate(&cred)?;
                store.io.storage_accounting(&actor.actor)
            },
        )
    }

    // These paths still require a fresh owner and slot check at commit.
    // The public Calls API never upgrades a caller-supplied step.
    pub(crate) fn replan_step(
        &self,
        token: &str,
        key: &str,
        expected: &Snapshot,
        replacement: RequestPlan,
    ) -> Result<Snapshot> {
        if replacement.step.is_none() {
            return Err(Error::Denied);
        }
        self.replan_inner(token, key, expected, replacement)
    }

    fn replan_inner(
        &self,
        token: &str,
        key: &str,
        expected: &Snapshot,
        replacement: RequestPlan,
    ) -> Result<Snapshot> {
        if !matches!(expected.state, CallState::Prepared | CallState::Closed)
            || expected.saved.is_some()
            || expected.slot.owner != replacement.slot().owner
            || expected.slot.ordinal != replacement.slot().ordinal
        {
            return Err(Error::Conflict);
        }
        let expected = expected.clone();
        let size = encoded_size(&replacement)?
            .checked_add(expected.request_id.len())
            .and_then(|n| n.checked_add(expected.wire_digest.len()))
            .ok_or(Error::Busy)?;
        submit(self, CallJob::Prepare, token, key, size, move |host, id| {
            let (resolved, frozen) = host.assemble(replacement)?;
            host.store
                .io
                .prepare_call_tx(&host.actor, id, &resolved, &frozen, Some(&expected), None)
                .inspect(trace::call_state)
        })
    }

    pub(crate) fn prepare_step(
        &self,
        token: &str,
        key: &str,
        plan: RequestPlan,
    ) -> Result<Snapshot> {
        if plan.step.is_none() {
            return Err(Error::Denied);
        }
        self.prepare_step_inner(token, key, plan)
    }

    fn prepare_step_inner(&self, token: &str, key: &str, plan: RequestPlan) -> Result<Snapshot> {
        submit(
            self,
            CallJob::Prepare,
            token,
            key,
            encoded_size(&plan)?,
            move |host, id| {
                let (resolved, frozen) = host.assemble(plan)?;
                host.store
                    .io
                    .prepare_call_tx(&host.actor, id, &resolved, &frozen, None, None)
                    .inspect(trace::call_state)
            },
        )
    }

    pub(crate) fn begin_step(
        &self,
        token: &str,
        key: &str,
        current: RequestPlan,
        credential: String,
    ) -> Result<SendPermit> {
        if current.step.is_none() {
            return Err(Error::Denied);
        }
        self.begin_step_inner(token, key, current, credential)
    }

    fn begin_step_inner(
        &self,
        token: &str,
        key: &str,
        current: RequestPlan,
        credential: String,
    ) -> Result<SendPermit> {
        // A missing or malformed transport credential must not cost an intent.
        if credential.is_empty() || !credential.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::Denied);
        }
        #[cfg(test)]
        if matches!(current.limits.endpoint, Endpoint::Loopback(_))
            && credential != "controlled-key"
        {
            return Err(Error::Denied);
        }
        provider::verify_credential(&current.limits, &credential)?;
        let grant = current.grant_rev;
        let (actor, dispatch) = submit(
            self,
            CallJob::Begin,
            token,
            key,
            encoded_size(&current)?,
            move |host, id| {
                host.store.io.check_deadline(&host.actor, &current.slot())?;
                let (resolved, frozen) = host.assemble(current)?;
                let dispatch = host
                    .store
                    .io
                    .begin_send_tx(&host.actor, id, &resolved, &frozen)?;
                Ok((host.actor.clone(), dispatch))
            },
        )?;

        let slot = dispatch.slot.clone();
        let attempt = dispatch.attempt_id.clone();
        let active = self.call_guard(move |store| {
            store.io.authorize_append(&actor)?;
            Ok(store.status()?.grant_revision == grant
                && store.io.step_sendable(&actor, &slot)?
                && store.io.call_snapshot(&actor, &slot)?.is_some_and(|s| {
                    s.state == CallState::Sending && s.current_attempt.as_ref() == Some(&attempt)
                }))
        });
        Ok(SendPermit {
            dispatch,
            credential,
            active,
        })
    }

    pub(crate) fn renew_step(
        &self,
        token: &str,
        key: &str,
        expected: &CallStatus,
        basis: &str,
        plan: RequestPlan,
    ) -> Result<Snapshot> {
        if plan.step.is_none() {
            return Err(Error::Denied);
        }
        self.renew_step_inner(token, key, expected, basis, plan)
    }

    fn renew_step_inner(
        &self,
        token: &str,
        key: &str,
        expected: &CallStatus,
        basis: &str,
        plan: RequestPlan,
    ) -> Result<Snapshot> {
        if basis.trim().is_empty()
            || key.trim().is_empty()
            || (plan.step.is_none() && !plan.tools.is_empty())
            || expected.snapshot.slot.owner != plan.slot().owner
            || expected.snapshot.slot.ordinal != plan.slot().ordinal
            || expected.revision == 0
        {
            return Err(Error::Invalid);
        }
        let expected = expected.clone();
        let size = encoded_size(&plan)?
            .checked_add(encoded_size(&expected)?)
            .and_then(|n| n.checked_add(basis.len()))
            .ok_or(Error::Busy)?;
        let basis = crate::types::digest(basis.as_bytes());
        submit(self, CallJob::Renew, token, key, size, move |host, id| {
            trace::expected_revision(expected.revision);
            if let Some(original) =
                host.store
                    .io
                    .renew_replay(&host.actor, id, &expected, &basis, &plan)?
            {
                trace::call_state(&original);
                return Ok(original);
            }
            let (resolved, frozen) = host.assemble(plan)?;
            host.store
                .io
                .prepare_call_tx(
                    &host.actor,
                    id,
                    &resolved,
                    &frozen,
                    Some(&expected.snapshot),
                    Some((&expected, &basis)),
                )
                .inspect(trace::call_state)
        })
    }

    /// Never invoke a provider inside the writer. A second authorization and
    /// version check protects the commit if other work progressed meanwhile.
    pub(crate) fn check_attempt(
        &self,
        token: &str,
        key: &str,
        expected: &CallStatus,
        op: Probe,
        adapter: &impl AttemptAdapter,
    ) -> Result<CallStatus> {
        let (size, binding) = binding(&(expected, op))?;
        let preflight = expected.clone();
        let check = binding.clone();
        let command = key.to_owned();
        if let Some(hit) = read(
            self,
            "call_probe",
            token,
            &expected.snapshot.slot,
            move |host, slot| {
                let io = &host.store.io;
                if let Some(hit) =
                    io.review_replay(&host.actor, CommandId::new(&command)?, slot, &check)?
                {
                    return Ok(Some(hit));
                }
                if io.call_status(&host.actor, slot)? != preflight {
                    return Err(Error::Conflict);
                }
                Ok(None)
            },
        )? {
            return Ok(hit);
        }
        let snapshot = &expected.snapshot;
        let attempt = snapshot.current_attempt.as_deref().ok_or(Error::Conflict)?;
        if !matches!(snapshot.state, CallState::Sending | CallState::Uncertain)
            && !(op == Probe::Lookup
                && (snapshot.state == CallState::Saved
                    || expected.disposition == Some(super::Disposition::Abandoned)))
        {
            return Err(Error::Conflict);
        }
        let (verification, proof) = match adapter.supported(op) {
            None => (Verification::Unknown, None),
            Some(false) => (Verification::Unsupported, None),
            Some(true) => verify_reply(&snapshot.slot, attempt, op, adapter.check(op, attempt)),
        };
        let payload = size
            .checked_add(proof.as_ref().map_or(0, |t| t.raw().len()))
            .ok_or(Error::Busy)?;
        let observation = Observation::Probe(op, verification, proof.map(Box::new));
        let expected = expected.clone();
        submit(
            self,
            CallJob::Control,
            token,
            key,
            payload,
            move |host, id| {
                trace::expected_revision(expected.revision);
                host.store
                    .io
                    .review_call(&host.actor, id, &expected, binding, observation)
                    .inspect(observe_status)
            },
        )
    }

    /// Only trusted adapters can attach a delayed usage observation. No
    /// independent billing feed is declared for the live backend yet.
    #[allow(dead_code)]
    pub(crate) fn record_usage(
        &self,
        token: &str,
        key: &str,
        slot: &CallSlot,
        reading: Reading,
    ) -> Result<CallStatus> {
        let (size, binding) = binding(&(slot, &reading))?;
        let slot = slot.clone();
        submit(self, CallJob::Meter, token, key, size, move |host, id| {
            let io = &host.store.io;
            let expected = io.call_status(&host.actor, &slot)?;
            io.review_call(
                &host.actor,
                id,
                &expected,
                binding,
                Observation::Meter(reading),
            )
            .inspect(observe_status)
        })
    }
}

fn verify_reply(
    slot: &CallSlot,
    attempt: &str,
    op: Probe,
    reply: VerificationReply,
) -> (Verification, Option<Transmission>) {
    use VerificationReply::*;
    let (verification, raw, outcome) = match reply {
        Failed => return (Verification::Failed, None),
        Inconclusive => return (Verification::Inconclusive, None),
        ConfirmedCancel { attempt: id } if id == attempt && op == Probe::Cancel => {
            return (Verification::Confirmed, None);
        }
        NotAccepted {
            attempt: id,
            status,
            body,
        } if id == attempt && op == Probe::Lookup => {
            (Verification::Confirmed, body, Outcome::Rejected(status))
        }
        Stream { attempt: id, raw } if id == attempt && op == Probe::Lookup => {
            let outcome = transport::probe_stream(&raw);
            let result = if matches!(outcome, Outcome::Complete { .. }) {
                Verification::Confirmed
            } else {
                Verification::Inconclusive
            };
            (result, raw, outcome)
        }
        _ => return (Verification::Conflict, None),
    };
    (
        verification,
        Some(Transmission {
            slot: slot.clone(),
            attempt_id: attempt.to_owned(),
            facts: None,
            #[cfg(test)]
            timing: TransferTiming::default(),
            raw: super::RawResponse {
                bytes: raw,
                event_stream: false,
            },
            outcome,
        }),
    )
}
