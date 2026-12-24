//! Host-owned step slots, one move-only permit per committed attempt.
//! These are typed boundaries. Deserializing a reference never grants access.
use crate::log::{InputRef, Span};
use crate::types::{CommandId, Principal, Result};
use crate::{Error, SourceId};
use serde::{Deserialize, Serialize};

mod host;
pub mod provider;
mod recovery;
mod transport;
pub(crate) use recovery::{AttemptAdapter, Meter, Observation, VerificationReply};
pub use recovery::{
    CallStatus, Control, Disposition, Measure, Merge, Probe, Reading, Unit, Verification,
};
pub(crate) use transport::probe_fragment;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Endpoint {
    OpenCode,
    #[cfg(test)]
    Loopback(u16),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Limit {
    Known(u64),
    Unbounded,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    AfterHistory,
    HeadOnly,
    Metadata,
    UserText,
    WeakPriority,
    FakeResult,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub window: Limit,
    pub input: Limit,
    pub output: Limit,
}

/// A host assertion about an observed model and protocol, scoped to a target.
/// The transport must never infer this evidence from a model name alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelLimits {
    pub endpoint: Endpoint,
    pub model: String,
    pub version: Option<String>,
    pub adapter_rev: u64,
    pub valid_until_ms: u64,
    pub evidence: String,
    pub layout: Layout,
    pub no_truncation: bool,
    pub tools: bool,
    pub native: Limits,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    pub configured: Limits,
    pub output: u64,
    pub reasoning: u64,
    pub growth: u64,
    pub safety: u64,
}

/// The host authenticates the principal separately and supplies the pinned
/// settings. Source bytes and roles must be resolved from the local store.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RequestPlan {
    /// Only role-owned slots may bind tool groups. Public Calls reject this
    /// extension even if the plan was obtained from a genuine checkpoint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<crate::runtime::StepContext>,
    pub input: InputRef,
    pub history: Vec<Span>,
    pub instructions: String,
    pub trusted: String,
    pub tools: Vec<serde_json::Value>,
    pub limits: ModelLimits,
    pub budget: Budget,
    pub settings_rev: u64,
    pub context_rev: u64,
    pub grant_rev: u64,
    pub credit: u64,
    pub timeout_ms: u64,
    pub retry_limit: u32,
    pub backoff_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallSlot {
    pub role: CallRole,
    pub owner: SourceId,
    pub ordinal: u64,
    pub generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallRole {
    Main,
}

impl RequestPlan {
    /// The initial slot of the first Main step. The host assigns subsequent
    /// generations under the writer lock and returns them in Snapshot::slot.
    /// No externally supplied owner, role, ordinal or generation is accepted.
    pub fn slot(&self) -> CallSlot {
        CallSlot {
            role: CallRole::Main,
            owner: self.input.receipt.source_id.clone(),
            ordinal: self.step.as_ref().map_or(0, |s| s.ordinal),
            generation: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetEvidence {
    pub binding: String,
    pub unit: String,
    pub estimate: u64,
    pub usable: i64,
    pub method: String,
    pub method_rev: u64,
    pub length: usize,
    pub digest: String,
}

/// Byte offsets are half-open, in the actual frozen request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireSpan {
    pub content_digest: String,
    pub transform: String,
    pub start: usize,
    pub end: usize,
    pub role: String,
    pub source: Option<Span>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inspection {
    pub spans: Vec<WireSpan>,
    pub stable_end: usize,
    pub budget: BudgetEvidence,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Resolved {
    pub plan: RequestPlan,
    /// Complete, alternating Master/Model pairs. One text per history span.
    pub history: Vec<String>,
    pub current: String,
}

#[derive(PartialEq, Eq)]
pub(crate) struct Frozen {
    pub wire: Vec<u8>,
    pub inspection: Inspection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallState {
    Prepared,
    Sending,
    Uncertain,
    Saved,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stop {
    End,
    Tools,
    Length,
    Refusal,
    Cancelled,
    Error,
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Metric {
    Known(u64),
    #[default]
    Unknown,
    Unsupported,
    Pending,
    Conflict,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Usage {
    /// Includes any cached input already counted by the protocol.
    pub input: Metric,
    pub output: Metric,
    pub cache_read: Metric,
    pub cache_write: Metric,
    pub reasoning: Metric,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub response_id: String,
    pub attempt_id: String,
    pub original_digest: String,
    pub output_digest: String,
    pub native_stop: Option<String>,
    pub stop: Stop,
    pub remote_id: Option<String>,
    pub model: Option<String>,
    pub usage: Usage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub slot: CallSlot,
    pub state: CallState,
    pub request_id: String,
    pub wire_digest: String,
    pub prepared_ms: u64,
    pub deadline_ms: u64,
    pub attempts: u32,
    pub max_attempts: u32,
    pub debits: u64,
    pub remaining: u64,
    pub current_attempt: Option<String>,
    pub saved: Option<Saved>,
}

/// Only the trusted transport can return a provider observation. No public
/// serializer, cloning, caller-supplied destination, request or result.
pub struct SendPermit {
    dispatch: Dispatch,
    credential: String,
    active: Box<dyn Fn() -> bool + Send>,
}

impl SendPermit {
    pub fn attempt_id(&self) -> &str {
        &self.dispatch.attempt_id
    }
}

// HTTP error bodies may themselves contain valid-looking SSE. Keep the
// transport provenance separate from the bytes pinned as restricted evidence.
struct RawResponse {
    bytes: Vec<u8>,
    event_stream: bool,
}

// Captured at the transport on its own thread. No identity, raw response,
// credential or callback into the Store crosses this observation boundary.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TransferFacts {
    pub(crate) outbound: bool,
    pub(crate) first_byte: bool,
    pub(crate) first_frame: bool,
    pub(crate) first_visible: bool,
    pub(crate) terminal: bool,
}

/// Monotonic in-process transport timings captured during `SendPermit::send`
/// for unit/measurement verification (`a50`).
///
/// Measured strictly from `std::time::Instant` on the transport thread and
/// never persisted to storage or used for business decisions. Absent stages
/// remain `Metric::Unknown` so unknown is never conflated with `Metric::Known(0)`.
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TransferTiming {
    pub(crate) first_byte_us: Metric,
    pub(crate) first_frame_us: Metric,
    pub(crate) first_visible_us: Metric,
    pub(crate) complete_us: Metric,
}

/// Owner-only, read-only inspection bundle for a committed Call slot in tests.
///
/// Re-verifies live authorization over every referenced source before and after
/// reading CAS pins; never mutates business state or mints a permit.
#[cfg(test)]
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct CallEvidence {
    pub(crate) status: CallStatus,
    pub(crate) plan: RequestPlan,
    pub(crate) wire: Vec<u8>,
    pub(crate) inspection: Inspection,
    pub(crate) saved_frames: Option<Vec<u8>>,
    pub(crate) saved_output: Option<Vec<u8>>,
}

#[cfg(test)]
impl std::fmt::Debug for CallEvidence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CallEvidence")
            .field("slot", &self.status.snapshot.slot)
            .field("state", &self.status.snapshot.state)
            .field("wire_bytes", &self.wire.len())
            .field("stable_end", &self.inspection.stable_end)
            .field("has_saved_frames", &self.saved_frames.is_some())
            .finish_non_exhaustive()
    }
}

/// Owner-only, read-only storage and CAS byte accounting snapshot for tests (`a50`).
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StorageAccounting {
    pub(crate) tx_head: u64,
    pub(crate) event_head: u64,
    pub(crate) receipts: u64,
    pub(crate) references: u64,
    pub(crate) sqlite_bytes: u64,
    pub(crate) wal_bytes: u64,
    pub(crate) original_unique_bytes: u64,
    pub(crate) wire_unique_bytes: u64,
    pub(crate) checkpoint_unique_bytes: u64,
    pub(crate) inspection_unique_bytes: u64,
    pub(crate) tools_unique_bytes: u64,
    pub(crate) frames_unique_bytes: u64,
    pub(crate) output_unique_bytes: u64,
    pub(crate) total_dedup_cas_bytes: u64,
}

pub struct Transmission {
    slot: CallSlot,
    attempt_id: String,
    raw: RawResponse,
    outcome: Outcome,
    facts: Option<TransferFacts>,
    #[cfg(test)]
    timing: TransferTiming,
}

impl Transmission {
    /// Monotonic transport timing deltas captured during this `SendPermit::send`.
    #[cfg(test)]
    pub(crate) fn timing(&self) -> TransferTiming {
        self.timing
    }
    pub(crate) fn facts(&self) -> Option<TransferFacts> {
        self.facts
    }
    pub(crate) fn slot(&self) -> &CallSlot {
        &self.slot
    }
    pub(crate) fn attempt_id(&self) -> &str {
        &self.attempt_id
    }
    pub(crate) fn raw(&self) -> &[u8] {
        &self.raw.bytes
    }
    pub(crate) fn outcome(&self) -> &Outcome {
        &self.outcome
    }
}

pub(crate) enum Outcome {
    Complete {
        stop: Stop,
        native_stop: Option<String>,
        output: Vec<u8>,
        remote_id: Option<String>,
        model: Option<String>,
        usage: Usage,
    },
    Uncertain,
    Rejected(u16),
}

/// Only returned on a *fresh* committed begin transaction, never on replay.
pub(crate) struct Dispatch {
    pub slot: CallSlot,
    pub attempt_id: String,
    pub endpoint: Endpoint,
    pub wire: Vec<u8>,
    pub wire_digest: String,
    pub deadline_ms: u64,
}

/// Host commands run on the single writer. Network waits stay outside it.
/// The API key is consumed by transport only, never by a storage command.
pub trait Calls {
    fn prepare_call(&self, token: &str, key: &str, plan: RequestPlan) -> Result<Snapshot>;
    /// Replace only a proven unsent or conclusively unaccepted request.
    /// A new generation closes the previous binding in the same commit.
    /// The new slot is returned in the snapshot. Its deadline and grant
    /// remain bounded by the original call; this operation never sends.
    fn replan_call(
        &self,
        token: &str,
        key: &str,
        expected: &Snapshot,
        replacement: RequestPlan,
    ) -> Result<Snapshot>;
    /// Resolve the current generation and require its exact frozen plan.
    fn begin_send(
        &self,
        token: &str,
        key: &str,
        current: RequestPlan,
        credential: String,
    ) -> Result<SendPermit>;
    fn finish_call(&self, token: &str, key: &str, result: Transmission) -> Result<Snapshot>;
    fn call_snapshot(&self, token: &str, slot: &CallSlot) -> Result<Option<Snapshot>>;
    /// Read committed status without expiring or resuming a call. Queue open
    /// and sender admission reconcile deadlines on the owning writer.
    fn call_status(&self, token: &str, slot: &CallSlot) -> Result<CallStatus>;
    /// Compare the entire observed revision before applying a host decision.
    /// No control returns a permit or adds credit.
    fn control_call(
        &self,
        token: &str,
        key: &str,
        expected: &CallStatus,
        action: Control,
    ) -> Result<CallStatus>;
    /// Explicit owner decision for an expired, never-sent, tool-free first
    /// step. Replays return the original successor receipt, never a permit.
    fn renew_call(
        &self,
        token: &str,
        key: &str,
        expected: &CallStatus,
        basis: &str,
        plan: RequestPlan,
    ) -> Result<Snapshot>;
    fn saved_output(&self, token: &str, slot: &CallSlot) -> Result<Vec<u8>>;
}

/// All writes below include the event, bindings and receipt in the same
/// transaction. Storage must recheck current authorization and source closure.
pub(crate) trait CallPort {
    fn step_sendable(&self, actor: &Principal, slot: &CallSlot) -> Result<bool>;
    fn native_originals(
        &self,
        actor: &Principal,
        snapshot: &Snapshot,
    ) -> Result<(Vec<u8>, Vec<u8>)>;
    fn reopen_calls(&self) -> Result<()>;
    fn call_status(&self, actor: &Principal, slot: &CallSlot) -> Result<CallStatus>;
    fn renew_replay(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        expected: &CallStatus,
        basis: &str,
        plan: &RequestPlan,
    ) -> Result<Option<Snapshot>>;
    fn review_replay(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        slot: &CallSlot,
        binding: &str,
    ) -> Result<Option<CallStatus>>;
    fn review_call(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        expected: &CallStatus,
        binding: String,
        observation: Observation,
    ) -> Result<CallStatus>;
    fn resolve_call(&self, actor: &Principal, plan: RequestPlan) -> Result<Resolved>;
    fn prepare_call_tx(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        resolved: &Resolved,
        frozen: &Frozen,
        predecessor: Option<&Snapshot>,
        renewal: Option<(&CallStatus, &str)>,
    ) -> Result<Snapshot>;
    fn check_deadline(&self, actor: &Principal, initial: &CallSlot) -> Result<()>;
    fn begin_send_tx(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        resolved: &Resolved,
        frozen: &Frozen,
    ) -> Result<Dispatch>;
    fn finish_call_tx(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        result: &Transmission,
    ) -> Result<Snapshot>;
    fn call_snapshot(&self, actor: &Principal, slot: &CallSlot) -> Result<Option<Snapshot>>;
    #[cfg(test)]
    fn call_evidence(&self, actor: &Principal, slot: &CallSlot) -> Result<CallEvidence>;
    #[cfg(test)]
    fn storage_accounting(&self, actor: &Principal) -> Result<StorageAccounting>;
    fn saved_output(&self, actor: &Principal, slot: &CallSlot) -> Result<Vec<u8>>;
    /// The original command, scoped to the principal and slot. Only a
    /// conclusive lookup on a healthy connection can clear its local hold.
    fn reconcile_call(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        slot: &CallSlot,
    ) -> Result<Option<Snapshot>>;
}

#[cfg(test)]
thread_local! {
    static TEST_NOW: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn set_test_time(ms: Option<u64>) {
    TEST_NOW.set(ms);
}

/// Read again inside the intent transaction. Elapsed transport timings use
/// Instant separately. Never persist or accept a caller's monotonic clock.
pub(crate) fn now_ms() -> Result<u64> {
    #[cfg(test)]
    if let Some(now) = TEST_NOW.get() {
        return Ok(now);
    }
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| Error::Invalid)?
        .as_millis()
        .try_into()
        .map_err(|_| Error::Invalid)
}
