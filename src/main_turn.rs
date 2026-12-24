//! Minimal Main owner. A Turn is an ordered projection of committed Log
//! commands and Call intents. Never persist a second copy of the send state.
use crate::call::{self, CallStatus, RequestPlan, Saved, Snapshot, provider};
use crate::log::{self, Author, Entry, InputRef, Origin, Span, Stream};
use crate::main::{ActionContext, ActionResult, Control, Effect, NoticeGrant, SessionView};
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
    Assess(StepRef, crate::main::Assessment),
    TextClaim(Box<Settings>, u64, Option<u64>),
    TextClaimConfigured(
        Box<Settings>,
        u64,
        Option<u64>,
        crate::main::TextClaimOptions,
    ),
    Control(StepRef, Control),
    Await(StepRef, String, String, u64, Option<Vec<Value>>),
    Effect(StepRef, Box<Effect>),
    Guide(StepRef, String),
    Cancel(StepRef),
    Park(StepRef, String),
    Register(StepRef, ReadEvidence),
    Settle(StepRef, String, u32, NativeResult, Option<String>),
    Close(StepRef, String, NativeGroup),
    SourceGap(StepRef, String),
    Supersede(StepRef, String),
    Output(StepRef, String, String),
}

const SOURCE_GAP: &str =
    "部分原始依据当前不可核验，无法确认最终结论。请恢复读取权限或提供可核验的新依据。";
const NOT_ACCEPTED: &str = "本次新增承诺未获批准，未接受。已有承诺保持不变，本组剩余操作未执行。";
impl Op {
    fn expected(&self) -> Option<&StepRef> {
        match self {
            Self::Claim(_) | Self::TextClaim(..) | Self::TextClaimConfigured(..) => None,
            Self::Assess(s, _)
            | Self::Control(s, _)
            | Self::Await(s, ..)
            | Self::Effect(s, _)
            | Self::Guide(s, _)
            | Self::Cancel(s)
            | Self::Park(s, _)
            | Self::Register(s, _)
            | Self::Settle(s, ..)
            | Self::Close(s, ..)
            | Self::SourceGap(s, ..)
            | Self::Supersede(s, ..)
            | Self::Output(s, ..) => Some(s),
        }
    }
    pub fn entry(&self) -> Entry {
        let (author, text) = match self {
            Self::Claim(_) | Self::TextClaim(..) | Self::TextClaimConfigured(..) => {
                (Author::Environment, "turn.claimed".into())
            }
            Self::Assess(..) => (Author::Environment, "input.assessed".into()),
            Self::Await(..) => (Author::Environment, "approval.pending".into()),
            Self::Control(_, control) => (
                if matches!(control, Control::Decline(_) | Control::Invalidate(..)) {
                    Author::Environment
                } else {
                    Author::Master
                },
                match control {
                    Control::Reply(..) => "turn.reply",
                    Control::Wait(_) => "turn.wait",
                    Control::Resume | Control::CorrectReceipt => "turn.resume",
                    Control::Replan(..) | Control::ReplanActive(..) => "turn.replan",
                    Control::End(_) => "turn.end",
                    Control::Grant(_) => "turn.grant",
                    Control::AutoGrant => "turn.auto_grant",
                    Control::Decide(..) => "approval.decide",
                    Control::Decline(_) | Control::Invalidate(_, _, true) => NOT_ACCEPTED,
                    Control::Invalidate(_, reason, false) => reason.label(),
                }
                .into(),
            ),
            Self::Effect(_, e) => (Author::Tool, e.result.content.clone()),
            Self::Cancel(_) => (Author::Master, "turn.cancelled".into()),
            Self::Guide(_, text) => (Author::Master, text.clone()),
            Self::Park(_, reason) => (Author::Environment, format!("turn.parked.{reason}")),
            Self::Register(..) => (Author::Environment, "read.registered".into()),
            Self::Settle(_, _, _, result, _) => (Author::Tool, result.content.clone()),
            Self::Close(..) => (Author::Environment, "group.closed".into()),
            Self::SourceGap(..) => (Author::Environment, SOURCE_GAP.into()),
            Self::Supersede(..) => (Author::Environment, "turn.superseded".into()),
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
    pub text: bool,
    pub settings_rev: u64,
    pub notice: Option<NoticeGrant>,
    pub review: Option<crate::main::ReviewManifest>,
    assessed: Option<String>,
    pub decision: Option<bool>,
    pub awaiting: Option<(String, u64)>,
    pub question: Option<String>,
    pub(crate) commitment_calls: Option<Vec<Value>>,
    pub(crate) acceptance: Vec<String>,
    pub(crate) correcting_receipt: bool,
    pub length: usize,
    pub settings: Option<Settings>,
    pub guidance: Vec<String>,
    pub guidance_pending: bool,
    pub clock_ms: Option<u64>,
    #[cfg(test)]
    pub source_refs: crate::main::SourceRefMode,
    batch_start: usize,
    pub boot: String,
}
pub(crate) trait TurnPort {
    fn session_view(&self, p: &Principal) -> Result<SessionView>;
    fn session_view_at(&self, p: &Principal, upper: u64) -> Result<SessionView>;
    fn origin_at(&self, p: &Principal, r: &Receipt) -> Result<Origin>;
    fn step_at(&self, p: &Principal, r: &Receipt, step: &StepRef) -> Result<StepRef>;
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
            text: false,
            settings_rev: 1,
            notice: None,
            review: None,
            assessed: None,
            decision: None,
            awaiting: None,
            question: None,
            commitment_calls: None,
            acceptance: vec![],
            correcting_receipt: false,
            length,
            boot,
            settings: None,
            guidance: vec![],
            guidance_pending: false,
            clock_ms: None,
            #[cfg(test)]
            source_refs: crate::main::SourceRefMode::PerTurnRandom,
            batch_start: 0,
            view: TurnView {
                settings_rev: 0,
                end_reason: None,
                step: StepRef {
                    owner,
                    role: "Main".into(),
                    ordinal: 0,
                    generation: 0,
                    revision: 1,
                },
                candidate,
                pending: None,
                waits: vec![],
                controls: vec![],
                used: 0,
                allowance: 0,
                quota_expires_at: None,
                renewals: 0,
                reads: vec![],
                groups: vec![],
                output: None,
                parked: None,
                revision: 1,
                response: None,
            },
        }
    }
    // An acceptance citation must be a whole visible Work receipt. A
    // leading substring of a fabricated identifier cannot acknowledge it.
    pub(crate) fn receipts_match(&self, session: &SessionView, text: &str) -> bool {
        let cited: Vec<_> = text
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter(|word| word.starts_with("wacc_"))
            .collect();
        self.acceptance
            .iter()
            .all(|id| cited.contains(&id.as_str()))
            && cited.iter().all(|id| {
                session.work["items"].as_array().is_some_and(|items| {
                    items.iter().any(|item| {
                        item["acceptance_receipt"] == *id
                            && (!self.acceptance.iter().any(|proof| proof == id)
                                || item["state"] == "Open")
                    })
                })
            })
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
    pub(crate) fn partial_read(&self) -> bool {
        self.view
            .reads
            .iter()
            .any(|r| r.error.as_deref() == Some("UnauthorizedReference"))
            && self
                .view
                .reads
                .iter()
                .any(|r| r.paired && r.result.as_ref().is_some_and(|p| p.source.is_some()))
    }

    // Applied both before committing a mutation and while reconstructing a
    // cold Turn. The same guard rejects a stale owner or a mismatched result.
    pub fn apply(&mut self, op: &Op) -> Result<()> {
        if self.view.output.is_some()
            || self.view.parked.as_deref() == Some("Cancelled")
            || (self.view.parked.is_some()
                && !(self.text && matches!(op, Op::Control(..) | Op::Cancel(_) | Op::Guide(..))))
        {
            return Err(Error::Conflict);
        }
        match op {
            Op::Settle(expected, ..) => self.check_registered(expected)?,
            Op::Effect(expected, e) if e.attempt > 0 && e.work.is_none() && e.notices.is_none() => {
                self.check_registered(expected)?
            }
            _ => {
                if let Some(expected) = op.expected() {
                    self.check(expected)?
                }
            }
        }
        let next = crate::application::revision_next(self.view.revision)?;
        match op {
            Op::Claim(settings)
            | Op::TextClaim(settings, ..)
            | Op::TextClaimConfigured(settings, ..) => {
                let is_text = matches!(op, Op::TextClaim(..) | Op::TextClaimConfigured(..));
                if self.text != is_text {
                    return Err(Error::Conflict);
                }
                self.view.allowance = settings.allowance;
                match op {
                    Op::TextClaim(_, revision, deadline) => {
                        self.view.quota_expires_at = *deadline;
                        self.settings_rev = *revision;
                        self.view.settings_rev = *revision;
                    }
                    Op::TextClaimConfigured(_, revision, deadline, opts) => {
                        opts.validate()?;
                        self.view.quota_expires_at = *deadline;
                        self.settings_rev = *revision;
                        self.view.settings_rev = *revision;
                        self.clock_ms = opts.clock_ms;
                        #[cfg(test)]
                        {
                            self.source_refs = opts.source_refs;
                        }
                    }
                    _ => {}
                }
                if self.settings.is_some() {
                    return Err(Error::Conflict);
                }
                if settings.fair_batch == 0
                    || settings.allowance > i64::MAX as u64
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
            Op::Assess(_, decision) => {
                if self.review.is_none() || self.assessed.as_ref() == Some(&decision.response) {
                    return Err(Error::Conflict);
                }
                self.assessed = Some(decision.response.clone());
                self.view.controls.push(
                    if decision.unrelated {
                        "ReviewUnrelated"
                    } else {
                        "ReviewNeedsDecision"
                    }
                    .into(),
                );
            }
            Op::Guide(_, text) => {
                if text.trim().is_empty() {
                    return Err(Error::Invalid);
                }
                self.guidance.push(text.clone());
                self.guidance_pending = self.text;
                self.view.controls.push("GuidanceAccepted".into());
                self.view.step.revision = next;
            }
            Op::Cancel(_) => {
                self.view.parked = Some("Cancelled".into());
                self.view.controls.push("Cancelled".into());
            }
            Op::Park(_, r) => {
                self.view.parked = Some(r.clone());
                self.view.waits.push(r.clone());
            }
            Op::Control(_, c) => {
                if !self.text {
                    return Err(Error::Conflict);
                }
                self.apply_control(c, next)?;
            }
            Op::Await(_, key, binding, grant, calls) => {
                self.commitment_calls = calls.clone();
                if !self.text
                    || self.awaiting.is_some()
                    || !self
                        .view
                        .reads
                        .iter()
                        .any(|r| r.command_id == *key && r.result.is_none())
                {
                    return Err(Error::Conflict);
                }
                self.awaiting = Some((key.clone(), *grant));
                self.view.pending = Some(binding.clone());
                self.view.parked = Some("Approval".into());
                self.view.waits.push("Approval".into());
            }
            Op::Effect(_, e) => {
                if !self.text || e.result.content.is_empty() {
                    return Err(Error::Invalid);
                }
                let r = self
                    .view
                    .reads
                    .iter_mut()
                    .find(|r| r.command_id == e.key)
                    .ok_or(Error::Conflict)?;
                if r.result.is_some() || r.attempts != e.attempt || r.call_id != e.result.call_id {
                    return Err(Error::Conflict);
                }
                if let Some((ref key, grant)) = self.awaiting {
                    if key != &e.key || grant != e.grant_rev || self.decision.is_none() {
                        return Err(Error::Conflict);
                    }
                    if (e.work.is_some() || e.notices.is_some()) && !e.consumed {
                        return Err(Error::Denied);
                    }
                }
                if e.consumed && (self.decision != Some(true) || self.awaiting.is_none()) {
                    return Err(Error::Denied);
                }
                if e.work.is_some() {
                    let receipt: Value =
                        serde_json::from_str(&e.result.content).map_err(|_| Error::Domain)?;
                    if receipt["first_commitment"] == true {
                        let proof = receipt["acceptance_receipt"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .ok_or(Error::Domain)?;
                        self.acceptance.push(proof.into());
                    }
                }
                self.decision = None;
                self.commitment_calls = None;
                self.awaiting = None;
                self.view.pending = None;
                r.result = Some(e.result.clone());
                r.error = e.error.clone();
            }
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
                    || (!self.text && new.offset.is_some_and(|n| n >= self.length))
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
                    self.view.waits.push("NoProgress".into());
                }
                self.view.groups.push(group.clone());
                if self.view.groups.len() > retain {
                    self.view.groups.remove(0);
                }
                self.view.step.ordinal = crate::application::revision_next(self.view.step.ordinal)?;
                self.view.step.generation = 0;
                self.view.step.revision = next;
            }
            Op::SourceGap(_, response) => {
                if !self.text
                    || !self.partial_read()
                    || !issued_id(response)
                    || self.view.reads.iter().any(|r| !r.paired)
                {
                    return Err(Error::Conflict);
                }
                self.view.controls.push("SourceGap".into());
                self.view.output = Some(SOURCE_GAP.into());
            }
            Op::Supersede(_, response) => {
                if !self.text
                    || !self.guidance_pending
                    || !issued_id(response)
                    || self.view.reads.iter().any(|r| !r.paired)
                {
                    return Err(Error::Conflict);
                }
                self.view.controls.push("DraftSuperseded".into());
                self.view.step.ordinal = crate::application::revision_next(self.view.step.ordinal)?;
                self.view.step.generation = 0;
                self.view.step.revision = next;
            }
            Op::Output(_, response, text) => {
                if self.guidance_pending {
                    return Err(Error::Conflict);
                }
                if text.trim().is_empty()
                    || !issued_id(response)
                    || self.view.reads.iter().any(|r| !r.paired)
                {
                    return Err(Error::Invalid);
                }
                if !self.guidance.is_empty() {
                    self.view.controls.push("GuidanceConfirmed".into());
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

    pub(crate) fn change_turn(
        &self,
        token: &str,
        key: &str,
        owner: &SourceId,
        op: Op,
    ) -> Result<Receipt> {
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
            Self::write_turn(store, &token, &id, &owner, op)
        })
    }
    pub(crate) fn write_turn(
        store: &crate::Store,
        token: &str,
        id: &str,
        owner: &SourceId,
        op: Op,
    ) -> Result<Receipt> {
        let actor = store.authenticate(token)?;
        // Replaying an identical registration is not a permit to read.
        // This check and the registration run in a single queue job.
        if matches!(op, Op::Register(..)) && actor.receipt(id)?.is_some() {
            return Err(Error::Busy);
        }
        let io = &store.io;
        let turn = io.load_turn(&actor.actor, owner)?;
        let input = io.turn_input(&actor.actor, owner)?;
        let mut entry = op.entry();
        entry.correlation = Some(input.correlation.clone());
        entry.causes.push(input.receipt.event_seq);
        if matches!(
            op,
            Op::Settle(..) | Op::Close(..) | Op::Output(..) | Op::SourceGap(..)
        ) {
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
        if turn.text
            && matches!(
                op,
                Op::TextClaim(..)
                    | Op::TextClaimConfigured(..)
                    | Op::Control(..)
                    | Op::Await(..)
                    | Op::Assess(..)
                    | Op::Guide(..)
                    | Op::Cancel(..)
            )
        {
            entry
                .dependencies
                .push(crate::main::span(owner, input.length));
        }
        if let Op::Control(_, Control::Reply(_, source, text)) = &op {
            entry
                .dependencies
                .push(crate::main::span(source, text.len()));
        }
        if let Op::Effect(_, effect) = &op {
            entry
                .dependencies
                .push(crate::main::span(owner, input.length));
            entry
                .dependencies
                .extend(effect.result.source.iter().cloned());
            entry.dependencies.extend_from_slice(&effect.dependencies);
        }
        let cmd = Command {
            owner: owner.clone(),
            op,
        };
        store.record_batch(token, id, &[entry], Some(Origin::Turn(Box::new(cmd))), None)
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

    pub(crate) fn inspect_turn<R: Send + 'static>(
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
        if self.inspect_turn(token, &step.owner, |turn, _| Ok(turn.text))? {
            return self.turn_end_with_reason(token, key, step, "MasterCancelled");
        }
        self.change_turn(token, key, &step.owner, Op::Cancel(step.clone()))
    }

    /// Stage a `Prepared` Call checkpoint for the current Main step without
    /// minting a `SendPermit` or transmitting.
    ///
    /// Uses the exact same role authorization, allowance/expiry check, Context
    /// assembly, and Call pinning as `Runtime::advance`.
    pub fn prepare_turn_step(
        &self,
        token: &str,
        key: &str,
        step: &StepRef,
    ) -> Result<call::Snapshot> {
        let role = MainRole { queue: self, token };
        let plan = role.context(step)?;
        self.prepare_step(token, key, plan)
    }

    /// Re-assemble the current Main step from live state and open a single-use
    /// `SendPermit` only if the previously staged `Prepared` checkpoint still
    /// matches live grants, settings, instructions, tool definitions, history,
    /// and residency byte-for-byte.
    ///
    /// Any intervening grant, settings, tool/schema, guidance, or history change
    /// invalidates the staged plan with zero transmission and zero debit.
    pub fn begin_turn_step(
        &self,
        token: &str,
        key: &str,
        step: &StepRef,
        credential: String,
    ) -> Result<call::SendPermit> {
        let role = MainRole { queue: self, token };
        let plan = role.context(step)?;
        self.begin_step(token, key, plan, credential)
    }

    /// Reassemble a stale unsent checkpoint or a confirmed capacity refusal
    /// from the original role and current authorization. Never mint a permit.
    pub fn replace_turn_step(
        &self,
        token: &str,
        key: &str,
        step: &StepRef,
        expected: &Snapshot,
    ) -> Result<Snapshot> {
        if expected.slot != step.slot() {
            return Err(Error::Conflict);
        }
        let role = MainRole { queue: self, token };
        let now = self.turn(token, &step.owner)?;
        if now.step.ordinal != step.ordinal
            || now.step.role != step.role
            || now.step.revision != step.revision
            || !(now.step.generation == step.generation
                || Some(now.step.generation) == step.generation.checked_add(1))
        {
            return Err(Error::Conflict);
        }
        let plan = role.context(&now.step)?;
        self.replan_step(token, key, expected, plan)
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
        let turn = self.load(step)?;
        // The host can settle a definitively invalid first commitment from
        // its Saved group alone. It must not pay for a model rewrite.
        if turn.view.output.is_none()
            && turn.commitment_calls.is_some()
            && let Some(binding) = &turn.view.pending
        {
            match self.queue.approval_recheck(
                self.token,
                &step.key(&format!("invalidate/{binding}")),
                step,
                binding,
            ) {
                Ok(_) => return self.queue.turn(self.token, &step.owner),
                Err(Error::NoProgress) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(turn.view)
    }
    fn context(&self, step: &StepRef) -> Result<RequestPlan> {
        let expected = step.clone();
        self.queue
            .inspect_turn(self.token, &step.owner, move |t, host| {
                t.check(&expected)?;
                if t.view.used >= t.settings()?.allowance || t.expired(call::now_ms()?) {
                    return Err(Error::NoProgress);
                }
                let input = host.store.io.turn_input(&host.actor, &expected.owner)?;
                let grant = host.store.status()?.grant_revision;
                if t.text {
                    t.text_plan(input, grant, &host.store.io.session_view(&host.actor)?)
                } else {
                    t.plan(input, grant)
                }
            })
    }
    fn originals(&self, saved: &Snapshot) -> Result<(Vec<u8>, Vec<u8>)> {
        self.queue.native_originals(self.token, saved)
    }
    fn check_model(&self, step: &StepRef, snapshot: &Snapshot) -> Result<()> {
        let saved = snapshot.saved.as_ref().ok_or(Error::Domain)?;
        let turn = self.load(step)?;
        provider::verify_step_model(&turn.settings()?.limits, saved)?;
        if turn.review.is_none()
            || turn.assessed.as_ref() == Some(&saved.response_id)
            || !matches!(saved.stop, call::Stop::End | call::Stop::Tools)
        {
            return Ok(());
        }
        let original = snapshot.clone();
        let decision = self
            .queue
            .inspect_turn(self.token, &step.owner, move |turn, host| {
                let session = host.store.io.session_view(&host.actor)?;
                if session.input(&original.slot.owner)?.reviewed {
                    return Ok(None);
                }
                let saved = original.saved.as_ref().ok_or(Error::Domain)?;
                let (wire, _) = host.store.io.native_originals(&host.actor, &original)?;
                let content = host.store.io.saved_output(&host.actor, &original.slot)?;
                if digest(&content) != saved.output_digest {
                    return Err(Error::CorruptObject);
                }
                Ok(Some(crate::main::Assessment {
                    response: saved.response_id.clone(),
                    digest: saved.output_digest.clone(),
                    grant: host.store.status()?.grant_revision,
                    unrelated: !session.restricted
                        && turn.proposal_matches(host, &session, &wire, &content)?,
                }))
            })?;
        if let Some(decision) = decision {
            self.commit(
                step,
                &step.key("assess"),
                Op::Assess(step.clone(), decision),
            )?;
        }
        Ok(())
    }
    fn interrupted(&self, step: &StepRef, snapshot: &Snapshot) -> Result<Yield> {
        use crate::call::Calls;
        let current = self.load(step)?;
        let reason = if snapshot.state == call::CallState::Uncertain {
            "Uncertain"
        } else {
            "Closed"
        };
        if !current.text {
            return Ok(Yield::Wait(reason.into()));
        }
        let status = self.queue.call_status(self.token, &snapshot.slot)?;
        if status.snapshot != *snapshot {
            return Err(Error::Conflict);
        }
        let reason = match status.disposition {
            Some(call::Disposition::Capacity) => "Capacity",
            Some(call::Disposition::ExpiredUnsent) => "ExpiredUnsent",
            _ => reason,
        };
        self.park(step, reason)
    }
    fn park(&self, step: &StepRef, reason: &str) -> Result<Yield> {
        self.commit(
            step,
            &step.key(&format!("park/{}", step.revision)),
            Op::Park(step.clone(), reason.into()),
        )?;
        Ok(Yield::Wait(reason.into()))
    }
    fn complete(&self, step: &StepRef, saved: &Saved, text: String) -> Result<Yield> {
        let current = self.load(step)?;
        let text = if current.review.is_some() {
            match crate::main::review_answer(&text) {
                Ok(answer) => answer,
                Err(_) => return self.park(step, "InvalidResponse"),
            }
        } else {
            text
        };
        if text.trim().is_empty()
            || !current.text
                && !self.state(step)?.reads.iter().any(|r| {
                    r.paired && r.result.as_ref().is_some_and(|page| page.source.is_some())
                })
        {
            return self.park(step, "MissingRead");
        }
        let id = saved.response_id.clone();
        if current.text
            && (!current.acceptance.is_empty() || text.contains("wacc_"))
            && !current.receipts_match(&self.queue.session(self.token)?, &text)
        {
            return self.park(step, "InvalidCommitmentReceipt");
        }
        if current.guidance_pending {
            self.commit(
                step,
                &step.key(&format!("supersede/{id}")),
                Op::Supersede(step.clone(), id),
            )?;
            return Ok(Yield::Next(self.queue.turn(self.token, &step.owner)?.step));
        }
        // Never convert a partial, access-restricted retrieval into a
        // positive assertion merely because the model supplied an answer.
        let op =
            if current.text && current.partial_read() && self.queue.session(self.token)?.restricted
            {
                Op::SourceGap(step.clone(), id.clone())
            } else {
                Op::Output(step.clone(), id.clone(), text)
            };
        let host_message = matches!(op, Op::SourceGap(..));
        let receipt = self.commit(step, &step.key(&format!("output/{id}")), op)?;
        Ok(Yield::Output(if host_message {
            receipt.source_id.0
        } else {
            id
        }))
    }
    fn blocked(&self, step: &StepRef, invocation: &Invocation) -> Result<Yield> {
        let state = self.state(step)?;
        // A prior settlement can already have closed or parked this step.
        if let Some(id) = state.response {
            return Ok(Yield::Output(id));
        }
        if let Some(reason) = state.parked {
            return Ok(Yield::Wait(reason));
        }
        // Only reads have a retry ceiling. A local write may time out
        // before registration or at settlement. Keep its binding available
        // for an explicit invalidation that rechecks the durable evidence.
        let reason = if matches!(
            invocation.intent.name.as_str(),
            "conscious_update" | "master_notify"
        ) {
            if state.pending.is_some() {
                crate::main::Invalidation::Expired.label()
            } else {
                "OperationExpired"
            }
        } else {
            "ReadLimit"
        };
        self.park(step, reason)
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
    fn execute(&self, step: &StepRef, inv: &Invocation, calls: &[Value]) -> Result<NativeResult> {
        let t = self.load(step)?;
        if t.text {
            return self.execute_text(step, inv, t, calls);
        }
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

impl Turn {
    pub(crate) fn expired(&self, now: u64) -> bool {
        self.view
            .quota_expires_at
            .is_some_and(|deadline| now >= deadline)
    }

    // New call IDs and repeated coverage of old bytes do not count.
    fn advanced(&self) -> bool {
        let mut spans = Vec::<&Span>::new();
        for (i, read) in self.view.reads.iter().enumerate() {
            if !read.paired {
                continue;
            }
            if let Some(span) = read.result.as_ref().and_then(|r| r.source.as_ref()) {
                if i >= self.batch_start {
                    let mut cursor = span.start;
                    while let Some(next) = spans
                        .iter()
                        .filter(|s| s.source == span.source && s.start <= cursor && cursor < s.end)
                        .map(|s| s.end)
                        .max()
                    {
                        cursor = next;
                    }
                    if cursor < span.end {
                        return true;
                    }
                }
                spans.push(span);
            }
        }
        false
    }
    pub(crate) fn stale_approval(
        &self,
        session: &SessionView,
        grant: u64,
        now: u64,
    ) -> Result<Option<crate::main::Invalidation>> {
        use crate::main::Invalidation;
        let (key, rev) = self.awaiting.as_ref().ok_or(Error::Conflict)?;
        let row = self
            .view
            .reads
            .iter()
            .find(|row| row.command_id == *key && row.result.is_none())
            .ok_or(Error::Conflict)?;
        Ok(if self.settings_rev != session.settings_rev {
            Some(Invalidation::SettingsChanged)
        } else if grant != *rev {
            Some(Invalidation::GrantChanged)
        } else if self.guidance_pending {
            Some(Invalidation::GuidanceChanged)
        } else if now >= row.deadline {
            Some(Invalidation::Expired)
        } else {
            None
        })
    }
    fn apply_control(&mut self, control: &Control, next: u64) -> Result<()> {
        let parked = self.view.parked.as_deref();
        let phase = match control {
            Control::Wait(id) => {
                if id.trim().is_empty() || self.question.is_some() {
                    return Err(Error::Conflict);
                }
                self.view.parked = Some("Reply".into());
                self.view.waits.push("Reply".into());
                self.question = Some(id.clone());
                "QuestionAccepted"
            }
            Control::Reply(id, _, text) => {
                if self.question.as_ref() != Some(id) || text.trim().is_empty() {
                    return Err(Error::Conflict);
                }
                self.guidance.push(text.clone());
                self.guidance_pending = self.text;
                self.view.waits.retain(|x| x != "Reply");
                self.question = None;
                "ReplyBound"
            }
            Control::Grant(_) | Control::AutoGrant => {
                // The last allowed send may itself require a replan or a
                // receipt correction. An explicit grant replenishes only the
                // exhausted allowance, leaving that other dependency in place.
                let exhausted = matches!(control, Control::Grant(_))
                    && self.view.used == self.view.allowance
                    && (self.view.waits == ["Capacity"]
                        || (!self.correcting_receipt
                            && self.view.waits == ["InvalidCommitmentReceipt"]));
                if !exhausted && !self.view.waits.iter().any(|w| w == "Quota") {
                    return Err(Error::Conflict);
                }
                let (count, base) = match control {
                    Control::Grant(extra) if *extra > 0 => {
                        self.view.quota_expires_at = None;
                        (*extra, self.view.used)
                    }
                    Control::AutoGrant => {
                        let policy = self.settings()?.auto_renew.as_ref().ok_or(Error::Denied)?;
                        if self.view.quota_expires_at.is_none()
                            || self.view.renewals >= policy.max_batches
                            || !self.advanced()
                        {
                            return Err(Error::NoProgress);
                        }
                        let extra = policy.batch_size;
                        self.view.renewals = crate::application::revision_next(self.view.renewals)?;
                        (extra, self.view.allowance)
                    }
                    _ => return Err(Error::Invalid),
                };
                let ceiling = base
                    .checked_add(count)
                    .filter(|v| *v <= i64::MAX as u64)
                    .ok_or(Error::Invalid)?;
                self.view.allowance = ceiling;
                self.settings.as_mut().ok_or(Error::Conflict)?.allowance = ceiling;
                self.batch_start = self.view.reads.len();
                self.view.waits.retain(|x| x != "Quota");
                "QuotaGranted"
            }
            Control::Invalidate(binding, reason, false) => {
                if self.view.pending.as_ref() != Some(binding)
                    || self.commitment_calls.is_some()
                    || self.decision == Some(false)
                {
                    return Err(Error::Conflict);
                }
                self.view.pending = None;
                self.awaiting = None;
                self.decision = None;
                self.view
                    .waits
                    .retain(|w| w != "Approval" && w != reason.label());
                self.view.waits.push(reason.label().into());
                reason.label()
            }
            Control::Decline(binding) | Control::Invalidate(binding, _, true) => {
                let (key, _) = self.awaiting.as_ref().ok_or(Error::Conflict)?;
                if let Control::Invalidate(_, reason, true) = control {
                    self.view.controls.push(reason.label().into());
                }
                if self.view.pending.as_ref() != Some(binding)
                    || self.decision == Some(false)
                    || (self.decision.is_some() && matches!(control, Control::Decline(_)))
                {
                    return Err(Error::Conflict);
                }
                let calls = self.commitment_calls.clone().ok_or(Error::Conflict)?;
                let pending = self
                    .view
                    .reads
                    .iter()
                    .find(|r| r.command_id == *key)
                    .ok_or(Error::Conflict)?;
                let response = pending.response_id.clone();
                let ordinal = pending.ordinal;
                let mut results = Vec::with_capacity(calls.len());
                for (index, item) in calls.iter().enumerate() {
                    let id = item["id"].as_str().ok_or(Error::Domain)?;
                    let denied = NativeResult {
                        call_id: id.into(),
                        source: None,
                        content: if index == ordinal {
                            json!({"error":"Denied","accepted":false})
                        } else {
                            json!({"error":"NotExecuted"})
                        }
                        .to_string(),
                    };
                    if index <= ordinal {
                        let row = self
                            .view
                            .reads
                            .iter_mut()
                            .find(|r| {
                                r.response_id == response && r.ordinal == index && r.call_id == id
                            })
                            .ok_or(Error::Domain)?;
                        if index == ordinal {
                            row.result = Some(denied);
                            row.error = Some("Denied".into());
                        }
                        results.push(row.result.clone().ok_or(Error::Domain)?);
                        row.paired = true;
                    } else {
                        results.push(denied)
                    }
                }
                self.view.groups.push(NativeGroup { calls, results });
                if self.view.groups.len() > self.settings()?.retained_groups {
                    self.view.groups.remove(0);
                }
                self.view.pending = None;
                self.awaiting = None;
                self.decision = None;
                self.view.output = Some(NOT_ACCEPTED.into());
                self.view.parked = None;
                self.view.waits.clear();
                "NotAccepted"
            }
            Control::Decide(binding, allow) => {
                if self.view.pending.as_ref() != Some(binding) || self.decision.is_some() {
                    return Err(Error::Conflict);
                }
                self.decision = Some(*allow);
                self.view.waits.retain(|x| x != "Approval");
                if *allow { "Approved" } else { "Denied" }
            }
            Control::CorrectReceipt => {
                if self.correcting_receipt
                    || self.view.waits != ["InvalidCommitmentReceipt"]
                    || self.view.used >= self.view.allowance
                    || self.view.reads.iter().any(|r| !r.paired)
                {
                    return Err(Error::Conflict);
                }
                // Preserve the original Saved draft and the committed Work
                // result. The owner authorizes just one answer-only step.
                self.correcting_receipt = true;
                self.view.step.ordinal = crate::application::revision_next(self.view.step.ordinal)?;
                self.view.step.generation = 0;
                self.view.waits.clear();
                self.view.parked = None;
                "CorrectingReceipt"
            }
            Control::Resume => {
                // The serialized writer checks the session's prior slot,
                // including displacement caused by withdrawn visibility.
                // Expiry remains Closed in Call. Resume can only restore the
                // slot to its owner. Only call.renew can issue a new binding.
                if self.view.waits == ["Uncertain"]
                    || self.view.waits == ["ExpiredUnsent"]
                    || self.view.waits == ["PendingReview"]
                {
                    self.view.waits.clear();
                }
                if !self.view.waits.is_empty() {
                    return Err(Error::Conflict);
                }
                self.view.parked = None;
                "Resumed"
            }
            Control::Replan(cfg, rev, replace) => {
                let eligible = (*replace && parked.is_none() && self.view.waits.is_empty())
                    || (parked == Some("Capacity") && self.view.waits == ["Capacity"]);
                if !eligible || *rev <= self.settings_rev {
                    return Err(Error::Conflict);
                }
                let mut fresh = cfg.as_ref().clone();
                if matches!(self.settings()?.mode, Mode::Strict) {
                    fresh.mode = Mode::Strict;
                }
                fresh.allowance = self.settings()?.allowance;
                fresh.auto_renew = self.settings()?.auto_renew.clone();
                self.settings = Some(fresh);
                self.settings_rev = *rev;
                self.view.settings_rev = *rev;
                if *replace {
                    self.view.step.generation =
                        crate::application::revision_next(self.view.step.generation)?;
                }
                self.view.waits.clear();
                self.view.parked = None;
                "Replanned"
            }
            Control::ReplanActive(cfg, rev) => {
                if parked.is_some() || !self.view.waits.is_empty() || *rev <= self.settings_rev {
                    return Err(Error::Conflict);
                }
                let mut fresh = cfg.as_ref().clone();
                if matches!(self.settings()?.mode, Mode::Strict) {
                    fresh.mode = Mode::Strict;
                }
                fresh.allowance = self.settings()?.allowance;
                fresh.auto_renew = self.settings()?.auto_renew.clone();
                self.settings = Some(fresh);
                self.settings_rev = *rev;
                self.view.settings_rev = *rev;
                "Replanned"
            }
            Control::End(reason) => {
                if reason.trim().is_empty() {
                    return Err(Error::Invalid);
                }
                self.view.end_reason = Some(reason.clone());
                self.view.waits.clear();
                self.view.pending = None;
                self.view.parked = Some("Cancelled".into());
                "Ended"
            }
        };
        if !self.view.waits.is_empty() && !matches!(control, Control::End(_)) {
            self.view.parked = self.view.waits.first().cloned();
        }
        self.view.controls.push(phase.into());
        self.view.step.revision = next;
        Ok(())
    }
}

impl MainRole<'_> {
    fn execute_text(
        &self,
        step: &StepRef,
        inv: &Invocation,
        t: Turn,
        calls: &[Value],
    ) -> Result<NativeResult> {
        let i = &inv.intent;
        if step.owner != i.owner || t.view.parked.is_some() {
            return Err(Error::Conflict);
        }
        if t.correcting_receipt {
            self.park(step, "InvalidCommitmentReceipt")?;
            return Err(Error::NoProgress);
        }
        let args: Value = serde_json::from_str(&i.arguments).map_err(|_| Error::Invalid)?;
        let fingerprint = digest(json!([i.name, args]).to_string().as_bytes());
        let key = inv.key();
        let pure =
            inv.valid && matches!(i.name.as_str(), "log_read" | "log_list" | "conscious_query");
        let offset = pure.then_some(args["offset"].as_u64().unwrap_or(0) as usize);
        let now = call::now_ms()?;
        let old = t.view.reads.iter().find(|r| r.command_id == key);
        let record = if let Some(old) = old {
            if old.arguments_digest != fingerprint
                || old.call_id != i.call_id
                || old.offset != offset
            {
                return Err(Error::Conflict);
            }
            if let Some(result) = &old.result {
                return Ok(result.clone());
            }
            let mut row = old.clone();
            if pure {
                if row.boot == t.boot {
                    return Err(Error::Busy);
                }
                if row.attempts >= 2 || now >= row.deadline {
                    return Err(Error::NoProgress);
                }
                row.attempts += 1;
                row.boot = t.boot.clone();
            }
            row
        } else {
            ReadEvidence {
                response_id: i.response_id.clone(),
                ordinal: i.ordinal,
                call_id: i.call_id.clone(),
                command_id: key.clone(),
                arguments_digest: fingerprint,
                attempts: u32::from(pure),
                result: None,
                paired: false,
                boot: t.boot.clone(),
                deadline: now
                    .checked_add(t.settings()?.timeout_ms)
                    .ok_or(Error::Invalid)?,
                offset,
                error: None,
            }
        };
        if old.is_none() || pure {
            crate::observe!("before_register");
            self.commit(
                step,
                &format!("{key}/begin/{}", record.attempts),
                Op::Register(step.clone(), record.clone()),
            )?;
        }
        let command = key.clone();
        let expected = step.clone();
        let name = i.name.clone();
        let commitment =
            name == "conscious_update" && args["op"] == "create" && args["kind"] == "commitment";
        let valid = inv.valid;
        let registered = record.clone();
        if pure {
            crate::observe!("before_read");
        }
        // The read is on the queue worker. Report execution to the
        // thread-local test observer after joining, including failed I/O.
        #[cfg(test)]
        let read_io = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        #[cfg(test)]
        let worker = read_io.clone();
        let dispatched=self.queue.inspect_turn(self.token,&step.owner,move |current,host|{
            if pure {
                current.check_registered(&expected)?;
            }else{
                current.check(&expected)?;
            }
            if current.view.parked.is_some()||!current.view.reads.contains(&registered){
                return Err(Error::Conflict)
            }
            let now=call::now_ms()?;
            if now>=registered.deadline {
                return Err(Error::NoProgress)
            }
            let session=host.store.io.session_view(&host.actor)?;
            let grant=host.store.status()?.grant_revision;
            if session.active.as_ref()!=Some(&expected.owner)||current.settings_rev!=session.settings_rev{
                return Err(Error::Conflict)
            }
            if let Some((key,rev))=&current.awaiting
                && (&command!=key || grant!=*rev ||current.decision.is_none()){
                return Err(Error::Denied)
            }
            let sources = current.sources(&session)?;
            let active_tools = session.tools.clone().unwrap_or_else(crate::action::tools);
            let notice=session.input(&expected.owner)?.notice.clone().unwrap_or_default();
            let ctx=ActionContext{
                session:&session,
                sources:&sources,
                step:&expected,
                settings:current.settings()?,
                key:&command,
                now_ms:now,
                deadline_ms:registered.deadline,
                grant_rev:grant,
                origin:notice.origin,
                purpose:notice.purpose,
                opportunity:notice.opportunity,
                settings_rev:current.settings_rev,
                host,
                approved:current.decision,
                #[cfg(test)]
                read_io:&worker,
            };
            let result=if valid && (pure || !current.guidance_pending){
                crate::action::execute(&ctx,&name,&args,&active_tools)?
            }else{
                let code=if valid{
                    "StaleGuidance"
                }else if active_tools.iter().any(|v|v["function"]["name"]==name){
                    "InvalidArguments"
                }else{"UnlistedTool"};
                let content=json!({
                    "error":code,"field":name,
                    "correct":"Use only the fields and values of the current authorized tool definition."
                }).to_string();
                ActionResult{content,source:None,error:Some(code.into()),work:None,notices:None,approval:false}
            };
            let dependencies = if valid && name!="log_read" && result.error.is_none(){
                sources.iter().filter(|s|s.id!=expected.owner).map(|s|crate::main::span(&s.id,s.length)).collect()
            }else{vec![]};
            Ok((result,session.revision,grant,current.decision,dependencies))
        });
        #[cfg(test)]
        if read_io.load(std::sync::atomic::Ordering::Acquire) {
            crate::observe!("runtime_read_io");
        }
        let (result, rev, grant, approved, dependencies) = match dispatched {
            Err(Error::CorruptObject | Error::MissingObject) if pure => {
                self.park(step, "SourceUnavailable")?;
                return Err(Error::NoProgress);
            }
            other => other?,
        };
        if pure {
            crate::observe!("after_read");
        }
        if result.approval {
            let binding = digest(
                json!([
                    step,
                    key,
                    record.arguments_digest,
                    t.settings_rev,
                    grant,
                    record.deadline
                ])
                .to_string()
                .as_bytes(),
            );
            self.commit(
                step,
                &format!("{key}/approval"),
                Op::Await(
                    step.clone(),
                    key,
                    binding,
                    grant,
                    commitment.then(|| calls.to_vec()),
                ),
            )?;
            return Err(Error::NoProgress);
        }
        if approved == Some(true) && result.error.as_deref() == Some("PendingReview") {
            // A later correction is unresolved. Keep the original approval
            // and ToolKey, so resumption must recheck rather than consume it.
            self.park(step, "PendingReview")?;
            return Err(Error::NoProgress);
        }
        let local = result.work.is_some() || result.notices.is_some();
        let native = NativeResult {
            call_id: record.call_id,
            content: result.content,
            source: result.source,
        };
        let effect = Effect {
            key: key.clone(),
            attempt: record.attempts,
            result: native.clone(),
            error: result.error,
            work: result.work,
            notices: result.notices,
            consumed: local && approved == Some(true),
            dependencies,
            revision: rev,
            grant_rev: grant,
        };
        if local {
            crate::observe!("before_local_commit");
        }
        self.commit(step, &key, Op::Effect(step.clone(), Box::new(effect)))?;
        if local {
            crate::observe!("after_local_commit");
        }
        crate::observe!("after_settle");
        Ok(native)
    }
}
