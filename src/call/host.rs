//! The host authenticates and accounts for calls on the Store's single writer.
//! Network I/O and its credential never enter a transaction or a queued job.
use super::{
    CallSlot, CallState, Calls, Endpoint, Frozen, RequestPlan, Resolved, SendPermit, Snapshot,
    Transmission, now_ms, provider,
};
use crate::queue::{CallJob, Queue};
use crate::types::{CommandId, Result};
use crate::{Error, Handle, trace};

impl Handle<'_> {
    /// Resolve only this original command's local receipt after reopening.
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
        // The live owner approves only a single, tool-free first step.
        // Neither a model response nor a caller's quota value can widen it.
        if plan.limits.endpoint == Endpoint::OpenCode
            && (plan.retry_limit != 0 || plan.credit != 1 || !plan.tools.is_empty())
        {
            return Err(Error::Denied);
        }
        let resolved = io.resolve_call(&self.actor, plan)?;
        let frozen = provider::encode(&resolved)?;
        Ok((resolved, frozen))
    }
}

fn observe_lookup(found: &Option<Snapshot>) {
    if let Some(snapshot) = found {
        trace::call_state(snapshot);
    }
}

fn request_size(plan: &RequestPlan) -> Result<usize> {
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
        submit(
            self,
            CallJob::Prepare,
            token,
            key,
            request_size(&plan)?,
            move |host, id| {
                let (resolved, frozen) = host.assemble(plan)?;
                host.store
                    .io
                    .prepare_call_tx(&host.actor, id, &resolved, &frozen, None)
                    .inspect(trace::call_state)
            },
        )
    }

    fn replan_call(
        &self,
        token: &str,
        key: &str,
        expected: &Snapshot,
        replacement: RequestPlan,
    ) -> Result<Snapshot> {
        if expected.state != CallState::Prepared
            || expected.attempts != 0
            || expected.debits != 0
            || expected.saved.is_some()
            || expected.current_attempt.is_some()
            || expected.slot.owner != replacement.slot().owner
        {
            return Err(Error::Conflict);
        }
        let expected = expected.clone();
        let size = request_size(&replacement)?
            .checked_add(expected.request_id.len())
            .and_then(|n| n.checked_add(expected.wire_digest.len()))
            .ok_or(Error::Busy)?;
        submit(self, CallJob::Prepare, token, key, size, move |host, id| {
            let (resolved, frozen) = host.assemble(replacement)?;
            host.store
                .io
                .prepare_call_tx(&host.actor, id, &resolved, &frozen, Some(&expected))
                .inspect(trace::call_state)
        })
    }

    fn begin_send(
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
            request_size(&current)?,
            move |host, id| {
                let (resolved, frozen) = host.assemble(current)?;
                let dispatch = host
                    .store
                    .io
                    .begin_send_tx(&host.actor, id, &resolved, &frozen)?;
                trace::call_intent(&dispatch.attempt_id);
                Ok((host.actor.clone(), dispatch))
            },
        )?;

        let slot = dispatch.slot.clone();
        let attempt = dispatch.attempt_id.clone();
        let active = self.call_guard(move |store| {
            store.io.authorize_append(&actor)?;
            Ok(store.status()?.grant_revision == grant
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

    fn finish_call(&self, token: &str, key: &str, result: Transmission) -> Result<Snapshot> {
        // A matching late result still belongs to its original attempt. Do
        // not re-run the guards for *new* transmissions on this receipt.
        submit(
            self,
            CallJob::Finish,
            token,
            key,
            result.raw().len(),
            move |host, id| {
                host.store
                    .io
                    .finish_call_tx(&host.actor, id, &result)
                    .inspect(trace::call_state)
            },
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
