//! WP06 read-only diagnostics and capability-separated fixture boundary.
//!
//! Normal diagnostics expose only a redacted, fixed allowlist of counts,
//! revisions, opaque digests, and safe reason codes. Fixture sessions require
//! an active, host-verified isolation proof on the domain's `Trace`, bind
//! separate authenticated `Speak` and `Observe` (plus optional `Output`)
//! connections, never expose the owner credential, never grant administrative
//! or approval capabilities, and never mutate business state on observation.
use crate::main::{SessionView, TextInput};
use crate::queue::{CallJob, Phase, Queue};
use crate::runtime::{Mode, TurnView};
use crate::trace::{Capability, EvidencePage, Grant, Isolation, OutputPage, Ready};
use crate::types::{Identity, Result, digest};
use crate::{Error, Receipt, SourceId};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_TOKEN_BYTES: usize = 256;
const DIAGNOSTIC_SCHEMA_VERSION: u32 = 1;

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn token_digest(token: &str) -> String {
    digest(token.as_bytes())
}

fn validate_fixture_token(token: &str) -> Result<()> {
    if token.trim().is_empty() || token.len() > MAX_TOKEN_BYTES {
        return Err(Error::Invalid);
    }
    Ok(())
}

fn value_contains_secret(value: &Value, secret: &str) -> bool {
    if secret.is_empty() {
        return false;
    }
    match value {
        Value::String(s) => s.contains(secret),
        Value::Array(items) => items.iter().any(|item| value_contains_secret(item, secret)),
        Value::Object(map) => map
            .iter()
            .any(|(k, v)| k.contains(secret) || value_contains_secret(v, secret)),
        _ => false,
    }
}

fn speaker_namespace(identity: &Identity, speaker_digest: &str) -> String {
    let tag = digest(
        format!(
            "fixture.v1:{}:{}:{}:{}",
            identity.domain_id, identity.restore_epoch, identity.takeover_id, speaker_digest
        )
        .as_bytes(),
    );
    format!("fixture/v1/{}/", &tag[..32])
}

fn turn_contains_secret(view: &TurnView, secret: &str) -> bool {
    if secret.is_empty() {
        return false;
    }
    view.output.as_deref().is_some_and(|s| s.contains(secret))
        || view.parked.as_deref().is_some_and(|s| s.contains(secret))
        || view.pending.as_deref().is_some_and(|s| s.contains(secret))
        || view.candidate.contains(secret)
        || view.response.as_deref().is_some_and(|s| s.contains(secret))
        || view.waits.iter().any(|s| s.contains(secret))
        || view.controls.iter().any(|s| s.contains(secret))
        || view.reads.iter().any(|r| {
            r.command_id.contains(secret)
                || r.call_id.contains(secret)
                || r.error.as_deref().is_some_and(|e| e.contains(secret))
                || r.result
                    .as_ref()
                    .is_some_and(|res| res.content.contains(secret))
        })
        || view.groups.iter().any(|g| {
            g.calls.iter().any(|c| value_contains_secret(c, secret))
                || g.results.iter().any(|r| r.content.contains(secret))
        })
}

fn session_contains_secret(view: &SessionView, secret: &str) -> bool {
    if secret.is_empty() {
        return false;
    }
    value_contains_secret(&view.work, secret)
        || value_contains_secret(&view.notices, secret)
        || view
            .settings
            .as_ref()
            .is_some_and(|s| s.instructions.contains(secret) || s.limits.evidence.contains(secret))
        || view
            .draft
            .as_ref()
            .is_some_and(|s| s.instructions.contains(secret) || s.limits.evidence.contains(secret))
        || view.inputs.iter().any(|i| {
            i.parked.as_deref().is_some_and(|p| p.contains(secret))
                || i.waits.iter().any(|w| w.contains(secret))
                || i.question.as_deref().is_some_and(|q| q.contains(secret))
                || i.notice.as_ref().is_some_and(|n| {
                    n.origin.contains(secret)
                        || n.purpose.contains(secret)
                        || n.opportunity.contains(secret)
                })
        })
}

fn count_json_items(value: &Value) -> usize {
    match value {
        Value::Null => 0,
        Value::Array(items) => items.len(),
        Value::Object(map) => {
            if let Some(items) = map.get("items").and_then(Value::as_array) {
                items.len()
            } else if let Some(notices) = map.get("notices").and_then(Value::as_array) {
                notices.len()
            } else {
                map.len()
            }
        }
        _ => 1,
    }
}

/// Always strip host-private session fields from any fixture observer view,
/// even when `Capability::Output` and capture are both active.
fn strip_session_private_fields(view: &mut SessionView) {
    if let Some(cfg) = &mut view.settings {
        cfg.instructions.clear();
        cfg.limits.evidence.clear();
    }
    view.staged = None;
    view.draft = None;
    for input in &mut view.inputs {
        input.notice = None;
        input.publication = None;
        input.question = None;
    }
}

fn redact_session_for_observe_only(view: &mut SessionView) {
    strip_session_private_fields(view);
    view.work = Value::Null;
    view.notices = Value::Null;
    for input in &mut view.inputs {
        input.waits.clear();
        if let Some(raw) = input.parked.as_deref()
            && SafeParkReason::from_raw(Some(raw)) == SafeParkReason::RedactedOther
        {
            input.parked = Some("redacted".into());
        }
    }
}

fn redact_turn_for_observe_only(view: &mut TurnView) {
    view.output = None;
    view.candidate.clear();
    view.pending = None;
    view.waits.clear();
    view.controls.clear();
    view.groups.clear();
    view.response = None;
    if let Some(raw) = view.parked.as_deref()
        && SafeParkReason::from_raw(Some(raw)) == SafeParkReason::RedactedOther
    {
        view.parked = Some("redacted".into());
    }
    for read in &mut view.reads {
        read.response_id.clear();
        read.call_id.clear();
        read.command_id.clear();
        read.arguments_digest.clear();
        read.result = None;
        read.boot.clear();
        read.offset = None;
        read.error = None;
    }
}

/// Fixed allowlist of park reasons safe for normal diagnostics.
/// Any unrecognized or free-form string is collapsed to `RedactedOther`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum SafeParkReason {
    #[default]
    None,
    Capacity,
    Quota,
    Approval,
    Reply,
    Cancelled,
    Uncertain,
    Closed,
    InvalidResponse,
    ReadLimit,
    MissingRead,
    NoProgress,
    RedactedOther,
}

impl SafeParkReason {
    pub fn from_raw(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            None | Some("") => Self::None,
            Some(s) if s.eq_ignore_ascii_case("capacity") => Self::Capacity,
            Some(s) if s.eq_ignore_ascii_case("quota") => Self::Quota,
            Some(s) if s.eq_ignore_ascii_case("approval") => Self::Approval,
            Some(s) if s.eq_ignore_ascii_case("reply") => Self::Reply,
            Some(s) if s.eq_ignore_ascii_case("cancelled") => Self::Cancelled,
            Some(s) if s.eq_ignore_ascii_case("uncertain") => Self::Uncertain,
            Some(s) if s.eq_ignore_ascii_case("closed") => Self::Closed,
            Some(s)
                if s.eq_ignore_ascii_case("invalidresponse")
                    || s.eq_ignore_ascii_case("invalid_response") =>
            {
                Self::InvalidResponse
            }
            Some(s)
                if s.eq_ignore_ascii_case("readlimit") || s.eq_ignore_ascii_case("read_limit") =>
            {
                Self::ReadLimit
            }
            Some(s)
                if s.eq_ignore_ascii_case("missingread")
                    || s.eq_ignore_ascii_case("missing_read") =>
            {
                Self::MissingRead
            }
            Some(s)
                if s.eq_ignore_ascii_case("noprogress")
                    || s.eq_ignore_ascii_case("no_progress") =>
            {
                Self::NoProgress
            }
            Some(_) => Self::RedactedOther,
        }
    }
}

/// Fixed allowlist of role names safe for normal diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum SafeRole {
    #[default]
    Unknown,
    Main,
}

impl SafeRole {
    pub fn from_raw(raw: &str) -> Self {
        if raw == "Main" {
            Self::Main
        } else {
            Self::Unknown
        }
    }
}

/// Serializable allowlist mirror of `crate::queue::Phase`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum SafePhase {
    #[default]
    Closed,
    Ready,
    Stopping,
    Failed,
}

impl From<Phase> for SafePhase {
    fn from(phase: Phase) -> Self {
        match phase {
            Phase::Ready => Self::Ready,
            Phase::Stopping => Self::Stopping,
            Phase::Closed => Self::Closed,
            Phase::Failed => Self::Failed,
        }
    }
}

/// Redacted normal-mode diagnostic projection of a single Main input.
/// Contains no plaintext, prompt text, output body, or raw source ID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalInputDiagnostic {
    pub owner_digest: String,
    pub seq: u64,
    pub byte_len: usize,
    pub claimed: bool,
    pub parked: SafeParkReason,
    pub answered: bool,
    pub has_output: bool,
    pub reviewed: bool,
}

/// Redacted normal-mode diagnostic projection of `SessionView`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalSessionDiagnostic {
    pub schema_version: u32,
    pub revision: u64,
    pub settings_rev: u64,
    pub has_active: bool,
    pub active_digest: Option<String>,
    pub settings_present: bool,
    pub mode_strict: Option<bool>,
    pub allowance: Option<u64>,
    pub input_count: usize,
    pub claimed_count: usize,
    pub parked_count: usize,
    pub answered_count: usize,
    pub reviewed_count: usize,
    pub history_pairs: usize,
    pub work_items: usize,
    pub notice_count: usize,
    pub consumed: u64,
    pub inputs: Vec<NormalInputDiagnostic>,
}

/// Redacted normal-mode diagnostic projection of `TurnView`.
/// Excludes model output text, tool arguments, tool results, and raw IDs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalTurnDiagnostic {
    pub schema_version: u32,
    pub owner_digest: String,
    pub role: SafeRole,
    pub ordinal: u64,
    pub generation: u64,
    pub step_revision: u64,
    pub turn_revision: u64,
    pub used: u64,
    pub read_count: usize,
    pub settled_reads: usize,
    pub paired_reads: usize,
    pub read_attempts: u64,
    pub group_count: usize,
    pub has_output: bool,
    pub parked: SafeParkReason,
}

/// Combined normal-mode diagnostic snapshot with host-supplied observation time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NormalDomainDiagnostic {
    pub schema_version: u32,
    pub observed_at_ms: u64,
    pub domain_digest: String,
    pub restore_epoch: u64,
    pub ready: bool,
    pub phase: SafePhase,
    pub queue_depth: usize,
    pub active: bool,
    pub completed: u64,
    pub failed: u64,
    pub rejections: u64,
    pub trace_impaired: bool,
    pub fixture_enabled: bool,
    pub output_capture_enabled: bool,
    pub session: Option<NormalSessionDiagnostic>,
    pub turn: Option<NormalTurnDiagnostic>,
}

/// Redacted, serializable descriptor of an active `Fixture` binding.
/// Never carries raw credentials or raw connection handles.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixtureDescriptor {
    pub schema_version: u32,
    pub domain_id: String,
    pub restore_epoch: u64,
    pub takeover_id: String,
    pub boot: String,
    pub config_revision: u64,
    pub scope: String,
    pub speaker_connection_digest: String,
    pub observer_connection_digest: String,
    pub speaker_grant_revision: u64,
    pub observer_grant_revision: u64,
    pub output_grant_revision: Option<u64>,
    pub output_granted: bool,
}

/// Deterministic attribution check for C c24 / FX-04 (`input -> turn -> published output`).
/// Verifies ownership strictly by `SourceId`, never by matching text or ordering.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttributionCheck {
    pub input_owner_digest: String,
    pub turn_owner_digest: String,
    pub input_seq: u64,
    pub claimed: bool,
    pub answered: bool,
    pub has_output_source: bool,
    pub has_turn_output: bool,
    pub parked: SafeParkReason,
    pub attributed: bool,
}

/// Pure, deterministic redaction of a single `TextInput` to the normal safe allowlist.
pub fn redact_input(input: &TextInput) -> NormalInputDiagnostic {
    NormalInputDiagnostic {
        owner_digest: digest(input.owner.0.as_bytes()),
        seq: input.seq,
        byte_len: input.len,
        claimed: input.claimed,
        parked: SafeParkReason::from_raw(input.parked.as_deref()),
        answered: input.answered,
        has_output: input.output.is_some(),
        reviewed: input.reviewed,
    }
}

/// Pure, deterministic redaction of `SessionView` to the normal safe allowlist.
pub fn redact_session(view: &SessionView) -> NormalSessionDiagnostic {
    let inputs: Vec<NormalInputDiagnostic> = view.inputs.iter().map(redact_input).collect();
    let claimed_count = inputs.iter().filter(|i| i.claimed).count();
    let parked_count = inputs
        .iter()
        .filter(|i| i.parked != SafeParkReason::None)
        .count();
    let answered_count = inputs.iter().filter(|i| i.answered).count();
    let reviewed_count = inputs.iter().filter(|i| i.reviewed).count();
    NormalSessionDiagnostic {
        schema_version: DIAGNOSTIC_SCHEMA_VERSION,
        revision: view.revision,
        settings_rev: view.settings_rev,
        has_active: view.active.is_some(),
        active_digest: view.active.as_ref().map(|id| digest(id.0.as_bytes())),
        settings_present: view.settings.is_some(),
        mode_strict: view.settings.as_ref().map(|s| s.mode == Mode::Strict),
        allowance: view.settings.as_ref().map(|s| s.allowance),
        input_count: inputs.len(),
        claimed_count,
        parked_count,
        answered_count,
        reviewed_count,
        history_pairs: view.history.len(),
        work_items: count_json_items(&view.work),
        notice_count: count_json_items(&view.notices),
        consumed: view.consumed,
        inputs,
    }
}

/// Pure, deterministic redaction of `TurnView` to the normal safe allowlist.
pub fn redact_turn(view: &TurnView) -> NormalTurnDiagnostic {
    let settled_reads = view.reads.iter().filter(|r| r.result.is_some()).count();
    let paired_reads = view.reads.iter().filter(|r| r.paired).count();
    let read_attempts = view
        .reads
        .iter()
        .fold(0u64, |acc, r| acc.saturating_add(u64::from(r.attempts)));
    NormalTurnDiagnostic {
        schema_version: DIAGNOSTIC_SCHEMA_VERSION,
        owner_digest: digest(view.step.owner.0.as_bytes()),
        role: SafeRole::from_raw(&view.step.role),
        ordinal: view.step.ordinal,
        generation: view.step.generation,
        step_revision: view.step.revision,
        turn_revision: view.revision,
        used: view.used,
        read_count: view.reads.len(),
        settled_reads,
        paired_reads,
        read_attempts,
        group_count: view.groups.len(),
        has_output: view.output.is_some(),
        parked: SafeParkReason::from_raw(view.parked.as_deref()),
    }
}

/// Verify strict per-input answer attribution (`input_id -> turn_id -> disposition`).
/// Rejects mismatched turn/input ownership (`Error::Conflict`) and never
/// conflates parked, refused, or duplicate-text inputs with a published answer.
pub fn verify_attribution(
    session: &SessionView,
    turn: &TurnView,
    expected_owner: &SourceId,
) -> Result<AttributionCheck> {
    if &turn.step.owner != expected_owner {
        return Err(Error::Conflict);
    }
    let input = session
        .inputs
        .iter()
        .find(|item| &item.owner == expected_owner)
        .ok_or(Error::Conflict)?;
    let parked = SafeParkReason::from_raw(turn.parked.as_deref().or(input.parked.as_deref()));
    let has_output_source = input.output.is_some();
    let has_turn_output = turn.output.is_some();
    let attributed = input.claimed
        && input.answered
        && has_output_source
        && has_turn_output
        && parked == SafeParkReason::None;
    Ok(AttributionCheck {
        input_owner_digest: digest(input.owner.0.as_bytes()),
        turn_owner_digest: digest(turn.step.owner.0.as_bytes()),
        input_seq: input.seq,
        claimed: input.claimed,
        answered: input.answered,
        has_output_source,
        has_turn_output,
        parked,
        attributed,
    })
}

impl Queue {
    /// Host-only configuration of the domain's runtime trace isolation proof.
    /// Enabling fixture mode requires an authenticated owner token, a ready
    /// store, and a valid, unexpired `Isolation` proof. Passing `None` revokes
    /// fixture mode and all active fixture grants/views.
    pub fn configure_fixture(&self, owner_token: &str, proof: Option<Isolation>) -> Result<Ready> {
        let token = owner_token.to_owned();
        let bytes = token.len();
        self.call_job(CallJob::Read, "fixture_configure", bytes, move |store| {
            if proof.is_some() {
                store.require_ready()?;
            }
            let actor = store.authenticate(&token)?;
            store.io.authorize_append(&actor.actor)?;
            store.trace().configure(proof)?;
            Ok(store.trace().ready())
        })
    }

    /// Host-only toggle for fixture model output capture. Independent of
    /// observer output grants; requires an active isolation proof.
    pub fn set_fixture_output_capture(&self, owner_token: &str, enabled: bool) -> Result<Ready> {
        let token = owner_token.to_owned();
        let bytes = token.len();
        self.call_job(
            CallJob::Read,
            "fixture_output_capture",
            bytes,
            move |store| {
                if enabled {
                    store.require_ready()?;
                }
                let actor = store.authenticate(&token)?;
                store.io.authorize_append(&actor.actor)?;
                store.trace().set_output_capture(enabled)?;
                Ok(store.trace().ready())
            },
        )
    }

    /// Host-only full revocation of fixture isolation, grants, output capture,
    /// and cached observation views.
    pub fn revoke_fixture(&self, owner_token: &str) -> Result<()> {
        let token = owner_token.to_owned();
        let bytes = token.len();
        self.call_job(CallJob::Read, "fixture_revoke", bytes, move |store| {
            let actor = store.authenticate(&token)?;
            store.io.authorize_append(&actor.actor)?;
            store.trace().revoke();
            Ok(())
        })
    }

    /// Read-only declaration of current trace/fixture readiness metadata.
    pub fn fixture_ready(&self) -> Result<Ready> {
        self.call_job(CallJob::Read, "fixture_ready", 0, move |store| {
            Ok(store.trace().ready())
        })
    }

    /// Read-only redacted diagnostic snapshot for normal mode.
    /// Requires an authorized owner credential to inspect session/turn state;
    /// returns only the safe allowlist (no plaintext, prompts, outputs, or
    /// raw credentials) and never mutates business state.
    pub fn normal_diagnostics(
        &self,
        token: &str,
        owner: Option<&SourceId>,
        now_ms: u64,
    ) -> Result<NormalDomainDiagnostic> {
        let session = self.session(token)?;
        let turn = match owner {
            Some(id) => Some(self.turn(token, id)?),
            None => None,
        };
        let ready = self.fixture_ready()?;
        let ctrl = self.control();
        Ok(NormalDomainDiagnostic {
            schema_version: DIAGNOSTIC_SCHEMA_VERSION,
            observed_at_ms: now_ms,
            domain_digest: digest(ctrl.domain_id.as_bytes()),
            restore_epoch: ctrl.restore_epoch,
            ready: ctrl.ready,
            phase: SafePhase::from(ctrl.phase),
            queue_depth: ctrl.depth,
            active: ctrl.active,
            completed: ctrl.completed,
            failed: ctrl.failed,
            rejections: ctrl.rejections,
            trace_impaired: ctrl.trace_impaired,
            fixture_enabled: ready.fixture,
            output_capture_enabled: ready.output,
            session: Some(redact_session(&session)),
            turn: turn.as_ref().map(redact_turn),
        })
    }
}

/// Capability-separated fixture wrapper over an isolated domain `Queue`.
///
/// The owner credential and `Queue` reference are strictly private and never
/// exposed. Speaker and observer identities are authenticated separately via
/// distinct tokens and live `Trace` grants (`Capability::Speak`,
/// `Capability::Observe`, and optional `Capability::Output`). Neither speaker
/// nor observer ever receives admin, approval, mark-read, or raw owner access.
pub struct Fixture<'a> {
    queue: &'a Queue,
    owner_token: &'a str,
    owner_digest: String,
    owner_principal: String,
    speaker_digest: String,
    speaker_prefix: String,
    observer_digest: String,
    identity: Identity,
    boot: String,
    config_revision: u64,
    speak_grant: Grant,
    observe_grant: Grant,
    output_grant: Option<Grant>,
    restricted: AtomicBool,
}

impl std::fmt::Debug for Fixture<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fixture")
            .field("domain_id", &self.identity.domain_id)
            .field("restore_epoch", &self.identity.restore_epoch)
            .field("boot", &self.boot)
            .field("config_revision", &self.config_revision)
            .field("output_granted", &self.output_grant.is_some())
            .finish_non_exhaustive()
    }
}

impl Drop for Fixture<'_> {
    fn drop(&mut self) {
        if self.queue.control().phase != Phase::Ready {
            return;
        }
        let speak = self.speak_grant.clone();
        let observe = self.observe_grant.clone();
        let output = self.output_grant.clone();
        let _ = self
            .queue
            .call_job(CallJob::Read, "fixture_drop", 0, move |store| {
                let trace = store.trace();
                if let Some(og) = &output {
                    trace.retract(og);
                }
                trace.retract(&observe);
                trace.retract(&speak);
                Ok(())
            });
    }
}

impl<'a> Fixture<'a> {
    /// Open a capability-separated fixture session on an already isolated domain.
    ///
    /// Preconditions verified against the live `Queue` / `Store` / `Trace`:
    /// - `owner_token` authenticates as the domain's `owner` with Main access.
    /// - `speaker` and `observer` are non-empty, distinct, and neither matches
    ///   `owner_token`, the domain `owner`, or the `manage_read` admin.
    /// - `Trace::ready().fixture` is `true` (host isolation proof configured
    ///   and unexpired) and `scope == "main"`.
    /// - Separate `Capability::Speak` and `Capability::Observe` grants are
    ///   issued on distinct connections; `Capability::Output` is additionally
    ///   granted on the observer connection iff `output == true` (this does
    ///   not alter the independent `Trace::set_output_capture` switch).
    pub fn open(
        q: &'a Queue,
        owner_token: &'a str,
        speaker: &str,
        observer: &str,
        output: bool,
    ) -> Result<Fixture<'a>> {
        validate_fixture_token(owner_token)?;
        validate_fixture_token(speaker)?;
        validate_fixture_token(observer)?;

        let owner_digest = token_digest(owner_token);
        let speaker_digest = token_digest(speaker);
        let observer_digest = token_digest(observer);
        if constant_time_eq(speaker_digest.as_bytes(), observer_digest.as_bytes())
            || constant_time_eq(speaker_digest.as_bytes(), owner_digest.as_bytes())
            || constant_time_eq(observer_digest.as_bytes(), owner_digest.as_bytes())
        {
            return Err(Error::Denied);
        }

        let owner_tok = owner_token.to_owned();
        let speaker_tok = speaker.to_owned();
        let observer_tok = observer.to_owned();
        let spk_digest = speaker_digest.clone();
        let obs_digest = observer_digest.clone();
        let bytes = owner_tok
            .len()
            .saturating_add(speaker_tok.len())
            .saturating_add(observer_tok.len());

        let (
            owner_principal,
            identity,
            boot,
            config_revision,
            speak_grant,
            observe_grant,
            output_grant,
        ) = q.call_job(CallJob::Read, "fixture_open", bytes, move |store| {
            store.require_ready()?;
            let owner = store.authenticate(&owner_tok)?;
            store.io.authorize_append(&owner.actor)?;
            let binding = owner.binding()?;

            // Never permit raw owner or admin credentials as speaker/observer.
            for tok in [&speaker_tok, &observer_tok] {
                if let Ok(other) = store.authenticate(tok)
                    && (other.actor == owner.actor
                        || store.io.require_manager(&other.actor).is_ok())
                {
                    return Err(Error::Denied);
                }
            }

            let trace = store.trace();
            let ready = trace.ready();
            if !ready.fixture || ready.scope != "main" {
                return Err(Error::Denied);
            }

            let identity = Identity {
                domain_id: binding.domain_id.clone(),
                restore_epoch: binding.restore_epoch,
                takeover_id: binding.takeover_id.clone(),
            };
            let speaker_session = format!(
                "fixture-speaker-{}",
                &digest(
                    format!(
                        "{}:{}:speaker:{}",
                        identity.domain_id, ready.boot, spk_digest
                    )
                    .as_bytes()
                )[..16]
            );
            let observer_session = format!(
                "fixture-observer-{}",
                &digest(
                    format!(
                        "{}:{}:observer:{}",
                        identity.domain_id, ready.boot, obs_digest
                    )
                    .as_bytes()
                )[..16]
            );

            let speak_grant = trace.grant(
                &binding.principal,
                &speaker_session,
                "main",
                Capability::Speak,
            )?;
            let observe_grant = match trace.grant(
                &binding.principal,
                &observer_session,
                "main",
                Capability::Observe,
            ) {
                Ok(grant) => grant,
                Err(err) => {
                    trace.retract(&speak_grant);
                    return Err(err);
                }
            };
            let output_grant = if output {
                match trace.grant_output(&observe_grant) {
                    Ok(grant) => Some(grant),
                    Err(err) => {
                        trace.retract(&observe_grant);
                        trace.retract(&speak_grant);
                        return Err(err);
                    }
                }
            } else {
                None
            };

            Ok((
                binding.principal,
                identity,
                ready.boot,
                ready.config,
                speak_grant,
                observe_grant,
                output_grant,
            ))
        })?;

        let speaker_prefix = speaker_namespace(&identity, &speaker_digest);

        Ok(Fixture {
            queue: q,
            owner_token,
            owner_digest,
            owner_principal,
            speaker_digest,
            speaker_prefix,
            observer_digest,
            identity,
            boot,
            config_revision,
            speak_grant,
            observe_grant,
            output_grant,
            restricted: AtomicBool::new(false),
        })
    }

    fn scoped_speaker_key(&self, key: &str) -> Result<String> {
        if key.is_empty() {
            return Err(Error::Invalid);
        }
        Ok(format!("{}{}", self.speaker_prefix, key))
    }

    fn verify_owner(&self, owner_token: &str) -> Result<()> {
        let candidate = token_digest(owner_token);
        if !constant_time_eq(candidate.as_bytes(), self.owner_digest.as_bytes()) {
            return Err(Error::Denied);
        }
        let token = owner_token.to_owned();
        let expected_principal = self.owner_principal.clone();
        self.queue
            .call_job(CallJob::Read, "fixture_owner", token.len(), move |store| {
                let actor = store.authenticate(&token)?;
                if actor.actor.0 != expected_principal {
                    return Err(Error::Denied);
                }
                Ok(())
            })
    }

    fn speaker_guard(
        &self,
        token: &str,
    ) -> Result<impl FnOnce(&crate::Store) -> Result<()> + Send + 'static> {
        let candidate = token_digest(token);
        if !constant_time_eq(candidate.as_bytes(), self.speaker_digest.as_bytes()) {
            return Err(Error::Denied);
        }
        let owner_tok = self.owner_token.to_owned();
        let expected_principal = self.owner_principal.clone();
        let identity = self.identity.clone();
        let boot = self.boot.clone();
        let grant = self.speak_grant.clone();
        Ok(move |store: &crate::Store| {
            store.require_ready()?;
            let status = store.status()?;
            if status.domain_id != identity.domain_id
                || status.restore_epoch != identity.restore_epoch
                || status.takeover_id != identity.takeover_id
            {
                return Err(Error::Denied);
            }
            let owner = store.authenticate(&owner_tok)?;
            if owner.actor.0 != expected_principal {
                return Err(Error::Denied);
            }
            store.io.authorize_append(&owner.actor)?;
            let trace = store.trace();
            let ready = trace.ready();
            if !ready.fixture || ready.boot != boot || !trace.permits(&grant, Capability::Speak) {
                return Err(Error::Denied);
            }
            Ok(())
        })
    }

    /// Returns `Ok(output_authorized)` where `output_authorized` is `true` iff
    /// `ready.output` (capture switch), `Capability::Output` grant, and
    /// unrestricted coverage are all simultaneously active.
    fn verify_observer(&self, token: &str) -> Result<bool> {
        let candidate = token_digest(token);
        if !constant_time_eq(candidate.as_bytes(), self.observer_digest.as_bytes()) {
            return Err(Error::Denied);
        }
        let owner_tok = self.owner_token.to_owned();
        let expected_principal = self.owner_principal.clone();
        let identity = self.identity.clone();
        let boot = self.boot.clone();
        let observe_grant = self.observe_grant.clone();
        let output_grant = self.output_grant.clone();
        let restricted = self.restricted.load(Ordering::Acquire);
        self.queue.call_job(
            CallJob::Read,
            "fixture_observe_check",
            owner_tok.len(),
            move |store| {
                store.require_ready()?;
                let status = store.status()?;
                if status.domain_id != identity.domain_id
                    || status.restore_epoch != identity.restore_epoch
                    || status.takeover_id != identity.takeover_id
                {
                    return Err(Error::Denied);
                }
                let owner = store.authenticate(&owner_tok)?;
                if owner.actor.0 != expected_principal {
                    return Err(Error::Denied);
                }
                store.io.authorize_append(&owner.actor)?;
                let trace = store.trace();
                let ready = trace.ready();
                if !ready.fixture
                    || ready.boot != boot
                    || !trace.permits(&observe_grant, Capability::Observe)
                {
                    return Err(Error::Denied);
                }
                let output_allowed = !restricted
                    && ready.output
                    && output_grant
                        .as_ref()
                        .is_some_and(|og| trace.permits(og, Capability::Output));
                Ok(output_allowed)
            },
        )
    }

    /// Submit ordinary Main text input as the authenticated fixture speaker.
    /// Runs speaker/isolation verification and `Queue::accept_text_checked`
    /// atomically in the same Queue job using a deterministic
    /// speaker+domain+epoch+takeover key prefix so fixture submissions cannot
    /// collide with arbitrary owner receipts and remain idempotent across
    /// cold reboots.
    pub fn accept_text(&self, token: &str, key: &str, text: &str) -> Result<Receipt> {
        let scoped_key = self.scoped_speaker_key(key)?;
        let guard = self.speaker_guard(token)?;
        self.queue
            .accept_text_checked(self.owner_token, &scoped_key, text, guard)
    }

    /// Read-only receipt lookup for the authenticated fixture speaker using
    /// `Handle::fixture_receipt` (bounded to `Capability::Speak` and this
    /// speaker's deterministic key namespace).
    pub fn receipt(&self, token: &str, key: &str) -> Result<Option<Receipt>> {
        let scoped_key = self.scoped_speaker_key(key)?;
        let guard = self.speaker_guard(token)?;
        let owner_tok = self.owner_token.to_owned();
        let expected_principal = self.owner_principal.clone();
        let identity = self.identity.clone();
        let grant = self.speak_grant.clone();
        let bytes = owner_tok.len().saturating_add(scoped_key.len());
        self.queue
            .call_job(CallJob::Read, "fixture_receipt", bytes, move |store| {
                guard(store)?;
                let actor = store.authenticate(&owner_tok)?;
                let receipt = actor.fixture_receipt(&grant, &scoped_key)?;
                if let Some(ref found) = receipt
                    && (found.command_id != scoped_key
                        || found.principal != expected_principal
                        || found.domain_id != identity.domain_id
                        || found.restore_epoch != identity.restore_epoch
                        || found.takeover_id != identity.takeover_id)
                {
                    return Err(Error::Denied);
                }
                Ok(receipt)
            })
    }

    /// Read-only session projection for the authenticated fixture observer.
    /// Does not mutate state, refresh activity, approve writes, or mark notices read.
    /// Host-private fields (`settings.instructions`, `settings.limits.evidence`,
    /// `staged`, `draft`, `inputs[*].notice`, `inputs[*].question`) are always
    /// stripped. `work`, `notices`, `inputs[*].waits`, and non-allowlisted
    /// `parked` strings are additionally cleared whenever either the pre-read or
    /// post-read output check fails or the session is marked restricted.
    pub fn observe_session(&self, token: &str) -> Result<SessionView> {
        let output_before = self.verify_observer(token)?;
        let mut view = self.queue.session(self.owner_token)?;
        let output_after = self.verify_observer(token)?;
        strip_session_private_fields(&mut view);
        if !(output_before && output_after) || view.restricted {
            redact_session_for_observe_only(&mut view);
        }
        if session_contains_secret(&view, self.owner_token) {
            return Err(Error::Denied);
        }
        Ok(view)
    }

    /// Read-only turn projection for the authenticated fixture observer.
    /// Rechecks live isolation, observer grant, and direct/indirect source
    /// grants via `Queue::turn`. Model output, tool proposals, pending bindings,
    /// waits, controls, and action result/replay data are disclosed only when
    /// BOTH capture is enabled and `Capability::Output` is active before and
    /// after the read; otherwise cleared to structural state.
    pub fn observe_turn(&self, token: &str, owner: &SourceId) -> Result<TurnView> {
        let output_before = self.verify_observer(token)?;
        let mut view = self.queue.turn(self.owner_token, owner)?;
        // This free-text Master control is never a captured model output.
        view.end_reason = None;
        let output_after = self.verify_observer(token)?;
        if !(output_before && output_after) {
            redact_turn_for_observe_only(&mut view);
        }
        if turn_contains_secret(&view, self.owner_token) {
            return Err(Error::Denied);
        }
        Ok(view)
    }

    /// Read-only evidence page projection (`evidence.list`) for the
    /// authenticated fixture observer, bound to this fixture's pinned domain.
    pub fn evidence(
        &self,
        token: &str,
        filter: &str,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<EvidencePage> {
        self.verify_observer(token)?;
        let identity = self.identity.clone();
        let grant = self.observe_grant.clone();
        let filter_owned = filter.to_owned();
        let cursor_owned = cursor.map(str::to_owned);
        let bytes = filter_owned
            .len()
            .saturating_add(cursor_owned.as_deref().map_or(0, str::len));
        self.queue
            .call_job(CallJob::Read, "fixture_evidence", bytes, move |store| {
                store.evidence_bound(
                    &identity,
                    &grant,
                    &filter_owned,
                    cursor_owned.as_deref(),
                    limit,
                )
            })
    }

    /// Read-only captured output page projection (`model.output`) for the
    /// authenticated fixture observer. Requires active `Observe`, `Output`,
    /// capture switch, and unrestricted coverage.
    pub fn output_page(
        &self,
        token: &str,
        view: &str,
        cursor: Option<&str>,
        max_bytes: usize,
    ) -> Result<OutputPage> {
        let output_allowed = self.verify_observer(token)?;
        if !output_allowed {
            return Err(Error::Denied);
        }
        let observe_grant = self.observe_grant.clone();
        let output_grant = self.output_grant.clone().ok_or(Error::Denied)?;
        let view_owned = view.to_owned();
        let cursor_owned = cursor.map(str::to_owned);
        let bytes = view_owned
            .len()
            .saturating_add(cursor_owned.as_deref().map_or(0, str::len));
        self.queue
            .call_job(CallJob::Read, "fixture_output_page", bytes, move |store| {
                store.output_page(
                    &observe_grant,
                    &output_grant,
                    &view_owned,
                    cursor_owned.as_deref(),
                    max_bytes,
                )
            })
    }

    /// Read-only redacted session diagnostics for the authenticated observer.
    pub fn observe_normal_session(&self, token: &str) -> Result<NormalSessionDiagnostic> {
        let session = self.observe_session(token)?;
        Ok(redact_session(&session))
    }

    /// Read-only redacted turn diagnostics for the authenticated observer.
    pub fn observe_normal_turn(
        &self,
        token: &str,
        owner: &SourceId,
    ) -> Result<NormalTurnDiagnostic> {
        self.verify_observer(token)?;
        let turn = self.queue.turn(self.owner_token, owner)?;
        self.verify_observer(token)?;
        Ok(redact_turn(&turn))
    }

    /// Query whether visible output disclosure is currently permitted for the
    /// authenticated observer (capture switch ON + live `Output` grant + unrestricted).
    pub fn output_authorized(&self, token: &str) -> Result<bool> {
        self.verify_observer(token)
    }

    /// Current readiness declaration of the underlying trace channel.
    pub fn ready(&self) -> Result<Ready> {
        self.queue.fixture_ready()
    }

    /// Redacted, serializable descriptor of this fixture binding.
    pub fn descriptor(&self) -> FixtureDescriptor {
        FixtureDescriptor {
            schema_version: DIAGNOSTIC_SCHEMA_VERSION,
            domain_id: self.identity.domain_id.clone(),
            restore_epoch: self.identity.restore_epoch,
            takeover_id: self.identity.takeover_id.clone(),
            boot: self.boot.clone(),
            config_revision: self.config_revision,
            scope: self.observe_grant.scope.clone(),
            speaker_connection_digest: digest(self.speak_grant.connection.as_bytes()),
            observer_connection_digest: digest(self.observe_grant.connection.as_bytes()),
            speaker_grant_revision: self.speak_grant.revision,
            observer_grant_revision: self.observe_grant.revision,
            output_grant_revision: self.output_grant.as_ref().map(|g| g.revision),
            output_granted: self.output_grant.is_some(),
        }
    }

    /// Host-only revocation of this fixture's speaker capability.
    /// Observer grants remain unaffected.
    pub fn retract_speaker(&self, owner_token: &str) -> Result<()> {
        self.verify_owner(owner_token)?;
        let grant = self.speak_grant.clone();
        self.queue
            .call_job(CallJob::Read, "fixture_retract_speaker", 0, move |store| {
                store.trace().retract(&grant);
                Ok(())
            })
    }

    /// Host-only revocation of this fixture's observer capability (and output
    /// capability if granted). Speaker grants remain unaffected.
    pub fn retract_observer(&self, owner_token: &str) -> Result<()> {
        self.verify_owner(owner_token)?;
        let observe = self.observe_grant.clone();
        let output = self.output_grant.clone();
        self.queue
            .call_job(CallJob::Read, "fixture_retract_observer", 0, move |store| {
                let trace = store.trace();
                if let Some(og) = &output {
                    trace.retract(og);
                }
                trace.retract(&observe);
                Ok(())
            })
    }

    /// Host-only revocation of this fixture's output capability only.
    /// `observe_session` and structural `observe_turn` continue to work with
    /// model outputs redacted.
    pub fn retract_output(&self, owner_token: &str) -> Result<()> {
        self.verify_owner(owner_token)?;
        let Some(output) = self.output_grant.clone() else {
            return Ok(());
        };
        self.queue
            .call_job(CallJob::Read, "fixture_retract_output", 0, move |store| {
                store.trace().retract(&output);
                Ok(())
            })
    }

    /// Host-only confidentiality restriction on this fixture's observer coverage.
    /// Drops cached output views and suppresses further output disclosure.
    pub fn restrict_coverage(&self, owner_token: &str) -> Result<()> {
        self.verify_owner(owner_token)?;
        let observe = self.observe_grant.clone();
        self.queue.call_job(
            CallJob::Read,
            "fixture_restrict_coverage",
            0,
            move |store| store.trace().restrict_coverage(&observe),
        )?;
        self.restricted.store(true, Ordering::Release);
        Ok(())
    }

    /// Host-only complete revocation of the domain's fixture isolation proof,
    /// all grants, output capture, and cached observation views.
    pub fn revoke(&self, owner_token: &str) -> Result<()> {
        self.verify_owner(owner_token)?;
        self.queue
            .call_job(CallJob::Read, "fixture_revoke", 0, move |store| {
                store.trace().revoke();
                Ok(())
            })
    }
}
