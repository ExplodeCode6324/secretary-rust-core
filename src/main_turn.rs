//! Minimal Main owner. A Turn is an ordered projection of committed Log
//! commands and Call intents. Never persist a second copy of the send state.
use crate::call::{self, CallStatus, RequestPlan, Saved, Snapshot, provider};
use crate::log::{self, Author, Entry, InputRef, Origin, Span, Stream};
use crate::queue::{CallJob, Queue};
use crate::runtime::*;
use crate::types::{Principal, Result, digest, issued_id};
use crate::{Error, Handle, Receipt, SourceId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Command {
    pub owner: SourceId,
    pub op: Op,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) enum Op {
    Claim(Box<Settings>),
    Guide(StepRef, String),
    Cancel(StepRef),
    Park(StepRef, String),
    Register(StepRef, ReadEvidence),
    Settle(StepRef, String, u32, NativeResult, Option<String>),
    Close(StepRef, String, NativeGroup),
    Output(StepRef, String, String),
}

impl Op {
    fn expected(&self) -> Option<&StepRef> {
        match self {
            Self::Claim(_) => None,
            Self::Guide(s, _)
            | Self::Cancel(s)
            | Self::Park(s, _)
            | Self::Register(s, _)
            | Self::Settle(s, ..)
            | Self::Close(s, ..)
            | Self::Output(s, ..) => Some(s),
        }
    }
    pub fn entry(&self) -> Entry {
        let (author, text) = match self {
            Self::Claim(_) => (Author::Environment, "turn.claimed".into()),
            Self::Cancel(_) => (Author::Master, "turn.cancelled".into()),
            Self::Guide(_, text) => (Author::Master, text.clone()),
            Self::Park(_, reason) => (Author::Environment, format!("turn.parked.{reason}")),
            Self::Register(..) => (Author::Environment, "read.registered".into()),
            Self::Settle(_, _, _, result, _) => (Author::Tool, result.content.clone()),
            Self::Close(..) => (Author::Environment, "group.closed".into()),
            Self::Output(_, _, text) => (Author::Model, text.clone()),
        };
        Entry {
            author,
            text,
            stream: Stream::Main,
            ..Entry::default()
        }
    }
}

pub(crate) struct Turn {
    pub view: TurnView,
    pub source: SourceId,
    pub length: usize,
    pub settings: Option<Settings>,
    pub guidance: Vec<String>,
    pub boot: String,
}
pub(crate) trait TurnPort {
    fn load_turn(&self, p: &Principal, owner: &SourceId) -> Result<Turn>;
    fn turn_input(&self, p: &Principal, owner: &SourceId) -> Result<InputRef>;
}

impl Turn {
    pub fn accepted(
        owner: SourceId,
        candidate: String,
        source: SourceId,
        length: usize,
        boot: String,
    ) -> Self {
        Self {
            source,
            length,
            boot,
            settings: None,
            guidance: vec![],
            view: TurnView {
                step: StepRef {
                    owner,
                    role: "Main".into(),
                    ordinal: 0,
                    generation: 0,
                    revision: 1,
                },
                candidate,
                used: 0,
                reads: vec![],
                groups: vec![],
                output: None,
                parked: None,
                revision: 1,
                response: None,
            },
        }
    }
    fn settings(&self) -> Result<&Settings> {
        self.settings.as_ref().ok_or(Error::Conflict)
    }
    pub fn check(&self, step: &StepRef) -> Result<()> {
        if &self.view.step != step || self.settings.is_none() {
            return Err(Error::Conflict);
        }
        Ok(())
    }
    // A new guidance revision does not un-register an in-flight pure read.
    // Only its existing attempt may settle. The next send or group close
    // still needs the current revision, and cancellation always wins.
    fn check_registered(&self, step: &StepRef) -> Result<()> {
        let current = &self.view.step;
        if self.settings.is_none()
            || current.slot() != step.slot()
            || current.role != step.role
            || current.revision < step.revision
        {
            return Err(Error::Conflict);
        }
        Ok(())
    }
    pub fn plan(&self, input: InputRef, grant_rev: u64) -> Result<RequestPlan> {
        let cfg = self.settings()?;
        if self.view.output.is_some() || self.view.parked.is_some() {
            return Err(Error::Conflict);
        }
        let reference = &self.view.candidate;
        let tools = vec![json!({"type":"function","function":{
            "name":"log_read","description":"Read one UTF-8 page of the authorized original. Pass the exact ref from trusted state. Optional offset is a UTF-8 byte boundary.",
            "parameters":{"type":"object","properties":{
                "ref":{"type":"string"},
                "offset":{"type":"integer"}
            },"required":["ref"],"additionalProperties":false}
        }})];
        // This minimal role has one immutable source and one active chain.
        // Every closed group contributes exactly one step. Each overflow
        // retires one whole group; an old page can be requested again.
        let retired = self
            .view
            .step
            .ordinal
            .saturating_sub(self.view.groups.len() as u64);
        let missing = self
            .view
            .reads
            .iter()
            .filter_map(|read| {
                let span = read.result.as_ref()?.source.as_ref()?;
                let present = self
                    .view
                    .groups
                    .iter()
                    .flat_map(|g| &g.results)
                    .filter_map(|r| r.source.as_ref())
                    .any(|s| s.start <= span.start && s.end >= span.end);
                (!present).then_some((span.start, span.end))
            })
            .collect::<std::collections::BTreeSet<_>>();
        let manifest = (!missing.is_empty())
            .then(|| digest(json!([reference, missing]).to_string().as_bytes()));
        let trusted = json!({"context_status":{
            "schema_version":1,"revision":self.view.step.revision,"context_generation":1,
            "reset_reason":null,"crop_strategy":if retired>0 {"safe"}else{"none"},
            "safe_evicted_groups":u64::from(retired>0),"forced_evicted_groups":0,
            "has_unrestored_forced_history":false,"history_manifest":manifest,
            "available_recovery_tools":["log_read"]},
            "authorized_source":{"ref":reference},"guidance":self.guidance,"mode":cfg.mode})
        .to_string();
        Ok(RequestPlan {
            input,
            history: vec![],
            instructions: cfg.instructions.clone(),
            trusted,
            tools,
            limits: cfg.limits.clone(),
            budget: cfg.budget.clone(),
            grant_rev,
            settings_rev: 1,
            context_rev: self.view.step.revision,
            credit: 1,
            timeout_ms: cfg.timeout_ms,
            retry_limit: 0,
            backoff_ms: 0,
            step: Some(StepContext {
                ordinal: self.view.step.ordinal,
                groups: self.view.groups.clone(),
            }),
        })
    }
    // Applied both before committing a mutation and while reconstructing a
    // cold Turn. The same guard rejects a stale owner or a mismatched result.
    pub fn apply(&mut self, op: &Op) -> Result<()> {
        if self.view.output.is_some() || self.view.parked.is_some() {
            return Err(Error::Conflict);
        }
        if let Op::Settle(expected, ..) = op {
            self.check_registered(expected)?;
        } else if let Some(expected) = op.expected() {
            self.check(expected)?;
        }
        let next = crate::application::revision_next(self.view.revision)?;
        match op {
            Op::Claim(settings) => {
                if self.settings.is_some() {
                    return Err(Error::Conflict);
                }
                if settings.allowance > i64::MAX as u64
                    || settings.timeout_ms == 0
                    || settings.page_bytes == 0
                    || settings.page_bytes > log::MAX_PAGE
                    || settings.retained_groups == 0
                    || settings.instructions.trim().is_empty()
                {
                    return Err(Error::Invalid);
                }
                self.settings = Some(*settings.clone());
                self.view.step.revision = next;
            }
            Op::Guide(_, text) => {
                if text.trim().is_empty() {
                    return Err(Error::Invalid);
                }
                self.guidance.push(text.clone());
                self.view.step.revision = next;
            }
            Op::Cancel(_) => self.view.parked = Some("Cancelled".into()),
            Op::Park(_, r) => self.view.parked = Some(r.clone()),
            Op::Register(_, new) => {
                if !issued_id(&new.response_id)
                    || !issued_id(&new.boot)
                    || new.paired
                    || new.result.is_some()
                    || new.command_id
                        != format!(
                            "tool/{}/{}/{}",
                            new.response_id,
                            new.ordinal,
                            digest(new.call_id.as_bytes())
                        )
                    || new.call_id.is_empty()
                    || new.offset.is_some_and(|n| n >= self.length)
                {
                    return Err(Error::Invalid);
                }
                if let Some(old) = self
                    .view
                    .reads
                    .iter_mut()
                    .find(|r| r.command_id == new.command_id)
                {
                    if old.result.is_some()
                        || old.boot == new.boot
                        || old.attempts != 1
                        || old.offset.is_none()
                    {
                        return Err(Error::Conflict);
                    }
                    let mut again = old.clone();
                    again.attempts += 1;
                    again.boot = new.boot.clone();
                    if &again != new {
                        return Err(Error::Conflict);
                    }
                    *old = again;
                } else {
                    let prior = self
                        .view
                        .reads
                        .iter()
                        .filter(|r| r.response_id == new.response_id);
                    if prior.clone().count() != new.ordinal
                        || prior
                            .into_iter()
                            .any(|r| r.result.is_none() || r.call_id == new.call_id)
                        || new.attempts != u32::from(new.offset.is_some())
                    {
                        return Err(Error::Conflict);
                    }
                    self.view.reads.push(new.clone());
                }
            }
            Op::Settle(_, key, attempt, result, error) => {
                let r = self
                    .view
                    .reads
                    .iter_mut()
                    .find(|r| r.command_id == *key)
                    .ok_or(Error::Conflict)?;
                if r.result.is_some()
                    || r.attempts != *attempt
                    || r.call_id != result.call_id
                    || result.content.is_empty()
                {
                    return Err(Error::Conflict);
                }
                match &result.source {
                    Some(s)
                        if s.source == self.source
                            && s.rev == 1
                            && Some(s.start) == r.offset
                            && s.end <= self.length
                            && s.end.checked_sub(s.start) == Some(result.content.len())
                            && error.is_none() => {}
                    None if error.is_some() => {}
                    _ => return Err(Error::Conflict),
                }
                r.result = Some(result.clone());
                r.error = error.clone();
            }
            Op::Close(_, response, group) => {
                let retain = self.settings()?.retained_groups;
                let results = &group.results;
                let rows: Vec<_> = self
                    .view
                    .reads
                    .iter_mut()
                    .filter(|r| r.response_id == *response)
                    .collect();
                if results.is_empty()
                    || rows.len() != results.len()
                    || group.calls.len() != results.len()
                {
                    return Err(Error::Conflict);
                }
                for (i, r) in rows.into_iter().enumerate() {
                    if r.paired
                        || r.ordinal != i
                        || r.result.as_ref() != Some(&results[i])
                        || group.calls[i]["id"] != r.call_id
                    {
                        return Err(Error::Conflict);
                    }
                    r.paired = true;
                }
                let mut current = self
                    .view
                    .reads
                    .iter()
                    .filter(|r| r.response_id == *response);
                if current.all(|r| {
                    r.error.is_some()
                        && self.view.reads.iter().any(|p| {
                            p.response_id != *response
                                && p.error == r.error
                                && p.arguments_digest == r.arguments_digest
                        })
                }) {
                    self.view.parked = Some("NoProgress".into());
                }
                self.view.groups.push(group.clone());
                if self.view.groups.len() > retain {
                    self.view.groups.remove(0);
                }
                self.view.step.ordinal = crate::application::revision_next(self.view.step.ordinal)?;
                self.view.step.generation = 0;
                self.view.step.revision = next;
            }
            Op::Output(_, response, text) => {
                if text.trim().is_empty()
                    || !issued_id(response)
                    || self.view.reads.iter().any(|r| !r.paired)
                {
                    return Err(Error::Invalid);
                }
                self.view.output = Some(text.clone());
                self.view.response = Some(response.clone());
            }
        }
        self.view.revision = next;
        Ok(())
    }
}

impl Handle<'_> {
    /// Resolve a sparse asynchronous receipt. The original command and actor
    /// must match; no locator can introduce another subject or confer access.
    pub fn resolve_followup(&self, key: &str, saved: &Receipt) -> Result<SourceId> {
        let mut original = self.receipt(key)?.ok_or(Error::Conflict)?;
        if original.followups.is_empty()
            || (saved.followups.is_empty() && saved.subjects.is_empty() && saved.result.is_none())
            || (!saved.followups.is_empty() && saved.followups != original.followups)
            || (!saved.subjects.is_empty() && saved.subjects != original.subjects)
            || saved
                .result
                .as_ref()
                .is_some_and(|id| id != &original.source_id)
        {
            return Err(Error::Conflict);
        }
        original.subjects.clone_from(&saved.subjects);
        original.followups.clone_from(&saved.followups);
        original.result.clone_from(&saved.result);
        if &original != saved {
            return Err(Error::Conflict);
        }
        self.store.io.load_turn(&self.actor, &original.source_id)?;
        if saved.result.is_some() {
            self.read(&original.source_id, 0, log::MAX_PAGE)?;
        }
        Ok(original.source_id)
    }
}

impl Queue {
    /// Private host access for the interpreter, not an output permission.
    pub(crate) fn native_originals(
        &self,
        token: &str,
        saved: &Snapshot,
    ) -> Result<(Vec<u8>, Vec<u8>)> {
        let expected = saved.clone();
        self.inspect_turn(token, &saved.slot.owner, move |_, host| {
            host.store.io.native_originals(&host.actor, &expected)
        })
    }

    pub fn main_accept(
        &self,
        token: &str,
        key: &str,
        text: &str,
        source: &SourceId,
    ) -> Result<Receipt> {
        let (token, id, text, source) = (
            token.to_owned(),
            key.to_owned(),
            text.to_owned(),
            source.clone(),
        );
        self.call_job(
            CallJob::Prepare,
            key,
            token.len() + key.len() + text.len() + source.0.len(),
            move |store| {
                store.record_batch(
                    &token,
                    &id,
                    &[Entry::main(text)],
                    Some(Origin::Accept(source)),
                    None,
                )
            },
        )
    }

    fn change_turn(&self, token: &str, key: &str, owner: &SourceId, op: Op) -> Result<Receipt> {
        let (token, id, owner) = (token.to_owned(), key.to_owned(), owner.clone());
        let size = serde_json::to_vec(&op).map_err(|_| Error::Invalid)?.len()
            + token.len()
            + id.len()
            + owner.0.len();
        let job = if matches!(op, Op::Claim(_)) {
            CallJob::Prepare
        } else {
            CallJob::Control
        };
        self.call_job(job, key, size, move |store| {
            let actor = store.authenticate(&token)?;
            // Replaying an identical registration is not a permit to read.
            // This check and the registration run in a single queue job.
            if matches!(op, Op::Register(..)) && actor.receipt(&id)?.is_some() {
                return Err(Error::Busy);
            }
            let io = &store.io;
            let turn = io.load_turn(&actor.actor, &owner)?;
            let input = io.turn_input(&actor.actor, &owner)?;
            let mut entry = op.entry();
            entry.correlation = Some(input.correlation.clone());
            entry.causes.push(input.receipt.event_seq);
            if matches!(op, Op::Settle(..) | Op::Close(..) | Op::Output(..)) {
                entry.dependencies.push(Span {
                    source: owner.clone(),
                    start: 0,
                    end: input.length,
                    rev: 1,
                });
                if let Op::Settle(_, _, _, result, _) = &op {
                    entry.dependencies.extend(result.source.iter().cloned());
                } else {
                    entry.dependencies.extend(
                        turn.view
                            .reads
                            .iter()
                            .filter_map(|r| r.result.as_ref()?.source.clone()),
                    );
                }
            }
            let cmd = Command { owner, op };
            store.record_batch(
                &token,
                &id,
                &[entry],
                Some(Origin::Turn(Box::new(cmd))),
                None,
            )
        })
    }

    pub fn main_claim(
        &self,
        token: &str,
        key: &str,
        owner: &SourceId,
        settings: Settings,
    ) -> Result<StepRef> {
        self.change_turn(token, key, owner, Op::Claim(Box::new(settings)))?;
        Ok(StepRef {
            owner: owner.clone(),
            role: "Main".into(),
            ordinal: 0,
            generation: 0,
            revision: 2,
        })
    }

    fn inspect_turn<R: Send + 'static>(
        &self,
        token: &str,
        owner: &SourceId,
        inspect: impl FnOnce(Turn, &Handle<'_>) -> Result<R> + Send + 'static,
    ) -> Result<R> {
        let (token, owner) = (token.to_owned(), owner.clone());
        self.call_job(
            CallJob::Read,
            "turn",
            token.len() + owner.0.len(),
            move |store| {
                store.require_ready()?;
                let actor = store.authenticate(&token)?;
                let turn = store.io.load_turn(&actor.actor, &owner)?;
                inspect(turn, &actor)
            },
        )
    }

    pub fn turn(&self, token: &str, owner: &SourceId) -> Result<TurnView> {
        self.inspect_turn(token, owner, |turn, _| Ok(turn.view))
    }

    pub fn guide_turn(
        &self,
        token: &str,
        key: &str,
        step: &StepRef,
        text: &str,
    ) -> Result<Receipt> {
        self.change_turn(
            token,
            key,
            &step.owner,
            Op::Guide(step.clone(), text.into()),
        )
    }
    pub fn cancel_turn(&self, token: &str, key: &str, step: &StepRef) -> Result<Receipt> {
        self.change_turn(token, key, &step.owner, Op::Cancel(step.clone()))
    }

    /// Explicit decision on an expired, never dispatched step. The Call
    /// ledger checks the exact predecessor, budget and wire equivalence.
    pub fn renew_turn(
        &self,
        token: &str,
        key: &str,
        step: &StepRef,
        expected: &CallStatus,
        basis: &str,
    ) -> Result<Snapshot> {
        if expected.snapshot.slot != step.slot() {
            return Err(Error::Conflict);
        }
        let role = MainRole { queue: self, token };
        let current = self.turn(token, &step.owner)?;
        if current.step.ordinal != step.ordinal
            || current.step.role != step.role
            || current.step.revision != step.revision
            || !(current.step.generation == step.generation
                || current.step.generation
                    == step.generation.checked_add(1).ok_or(Error::Conflict)?)
        {
            return Err(Error::Conflict);
        }
        let plan = role.context(&current.step)?;
        self.renew_step(token, key, expected, basis, plan)
    }
}

struct MainRole<'a> {
    queue: &'a Queue,
    token: &'a str,
}
impl<'a> Runtime<'a> {
    pub fn new(queue: &'a Queue, token: &'a str) -> Self {
        Self {
            role: Box::new(MainRole { queue, token }),
        }
    }
}

impl MainRole<'_> {
    fn load(&self, step: &StepRef) -> Result<Turn> {
        let turn = self
            .queue
            .inspect_turn(self.token, &step.owner, |t, _| Ok(t))?;
        turn.check(step)?;
        Ok(turn)
    }
    fn commit(&self, step: &StepRef, key: &str, op: Op) -> Result<Receipt> {
        self.queue.change_turn(self.token, key, &step.owner, op)
    }
}

impl Role for MainRole<'_> {
    fn queue(&self) -> &Queue {
        self.queue
    }
    fn token(&self) -> &str {
        self.token
    }
    fn state(&self, step: &StepRef) -> Result<TurnView> {
        Ok(self.load(step)?.view)
    }
    fn context(&self, step: &StepRef) -> Result<RequestPlan> {
        let expected = step.clone();
        self.queue
            .inspect_turn(self.token, &step.owner, move |t, host| {
                t.check(&expected)?;
                if t.view.used >= t.settings()?.allowance {
                    return Err(Error::NoProgress);
                }
                let input = host.store.io.turn_input(&host.actor, &expected.owner)?;
                t.plan(input, host.store.status()?.grant_revision)
            })
    }
    fn originals(&self, saved: &Snapshot) -> Result<(Vec<u8>, Vec<u8>)> {
        self.queue.native_originals(self.token, saved)
    }
    fn check_model(&self, step: &StepRef, saved: &Saved) -> Result<()> {
        provider::verify_step_model(&self.load(step)?.settings()?.limits, saved)
    }
    fn park(&self, step: &StepRef, reason: &str) -> Result<Yield> {
        self.commit(
            step,
            &step.key("park"),
            Op::Park(step.clone(), reason.into()),
        )?;
        Ok(Yield::Wait(reason.into()))
    }
    fn complete(&self, step: &StepRef, saved: &Saved, text: String) -> Result<Yield> {
        if text.trim().is_empty()
            || !self
                .state(step)?
                .reads
                .iter()
                .any(|r| r.paired && r.result.as_ref().is_some_and(|page| page.source.is_some()))
        {
            return self.park(step, "MissingRead");
        }
        let id = saved.response_id.clone();
        self.commit(
            step,
            &step.key(&format!("output/{id}")),
            Op::Output(step.clone(), id.clone(), text),
        )?;
        Ok(Yield::Output(id))
    }
    fn close(&self, step: &StepRef, saved: &Saved, group: NativeGroup) -> Result<Yield> {
        self.commit(
            step,
            &step.key("close"),
            Op::Close(step.clone(), saved.response_id.clone(), group),
        )?;
        let now = self.queue.turn(self.token, &step.owner)?;
        Ok(match now.parked {
            Some(reason) => Yield::Wait(reason),
            None => Yield::Next(now.step),
        })
    }
    fn execute(&self, step: &StepRef, inv: &Invocation) -> Result<NativeResult> {
        let t = self.load(step)?;
        let cfg = t.settings()?;
        let i = &inv.intent;
        if step.owner != i.owner || t.view.parked.is_some() {
            return Err(Error::Conflict);
        }
        let args: Value = serde_json::from_str(&i.arguments).map_err(|_| Error::Invalid)?;
        let fingerprint = digest(json!([i.name, args]).to_string().as_bytes());
        let key = inv.key();
        let offset = if inv.valid && i.name == "log_read" && args["ref"] == t.view.candidate {
            match args.get("offset") {
                Some(n) => n
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .filter(|n| *n < t.length),
                None => Some(0),
            }
        } else {
            None
        };
        let old = t.view.reads.iter().find(|r| r.command_id == key);
        let now = call::now_ms()?;
        let record = if let Some(r) = old {
            if r.arguments_digest != fingerprint || r.offset != offset {
                return Err(Error::Conflict);
            }
            if let Some(result) = &r.result {
                return Ok(result.clone());
            }
            if r.boot == t.boot && r.offset.is_some() {
                return Err(Error::Busy);
            }
            if r.attempts >= 2 || now >= r.deadline {
                return Err(Error::NoProgress);
            }
            let mut retry = r.clone();
            if offset.is_some() {
                retry.boot = t.boot.clone();
                retry.attempts += 1;
            }
            retry
        } else {
            ReadEvidence {
                response_id: i.response_id.clone(),
                ordinal: i.ordinal,
                call_id: i.call_id.clone(),
                command_id: key.clone(),
                arguments_digest: fingerprint,
                attempts: u32::from(offset.is_some()),
                result: None,
                paired: false,
                boot: t.boot.clone(),
                deadline: now.checked_add(cfg.timeout_ms).ok_or(Error::Invalid)?,
                offset,
                error: None,
            }
        };
        if old.is_none() || offset.is_some() {
            crate::observe!("before_register");
            self.commit(
                step,
                &format!("{key}/begin/{}", record.attempts),
                Op::Register(step.clone(), record.clone()),
            )?;
        }
        let (content, source, error) = if let Some(start) = offset {
            crate::observe!("before_read");
            let current = self.queue.turn(self.token, &step.owner)?;
            if current.parked.is_some()
                || !current.reads.contains(&record)
                || call::now_ms()? >= record.deadline
            {
                return Err(Error::NoProgress);
            }
            crate::observe!("runtime_read_io");
            let expected = step.clone();
            let attempt = record.clone();
            let original = t.source.clone();
            let page = self
                .queue
                .inspect_turn(self.token, &step.owner, move |active, actor| {
                    active.check_registered(&expected)?;
                    if active.view.parked.is_some()
                        || active.source != original
                        || active.length != t.length
                        || active.boot != attempt.boot
                        || !active.view.reads.contains(&attempt)
                        || call::now_ms()? >= attempt.deadline
                    {
                        return Err(Error::NoProgress);
                    }
                    actor.read(&active.source, start, active.settings()?.page_bytes)
                });
            crate::observe!("after_read");
            match page {
                Ok(page) => {
                    let text = String::from_utf8(page.bytes).map_err(|_| Error::CorruptObject)?;
                    (
                        text,
                        Some(Span {
                            source: t.source,
                            rev: 1,
                            start,
                            end: page.end,
                        }),
                        None,
                    )
                }
                Err(Error::Range | Error::Capacity(_)) => rejected("InvalidOffset"),
                Err(e) => return Err(e),
            }
        } else if i.name != "log_read" {
            rejected("UnlistedTool")
        } else if !inv.valid
            || args
                .get("offset")
                .is_some_and(|n| n.as_u64().is_none_or(|v| v >= t.length as u64))
        {
            rejected("InvalidArguments")
        } else {
            rejected("UnauthorizedReference")
        };
        let result = NativeResult {
            call_id: record.call_id.clone(),
            content,
            source,
        };
        self.commit(
            step,
            &key,
            Op::Settle(
                step.clone(),
                key.clone(),
                record.attempts,
                result.clone(),
                error,
            ),
        )?;
        crate::observe!("after_settle");
        Ok(result)
    }
}

fn rejected(reason: &str) -> (String, Option<Span>, Option<String>) {
    let content = json!({
        "error": reason,
        "field": "log_read.arguments",
        "correct": "Use only the current authorized ref and an optional UTF-8 byte offset inside that source."
    });
    (content.to_string(), None, Some(reason.into()))
}
