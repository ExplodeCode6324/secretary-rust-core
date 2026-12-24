//! Host-owned observation on a bounded, independent queue. The producer
//! never waits for disk, a reader or a diagnostics query. Nothing on this
//! channel is authoritative for the underlying commands or access policy.
mod codec;
mod output;
mod view;
mod volume;
pub use codec::*;
pub use output::*;
pub use view::*;
pub use volume::*;

use crate::{
    Error, Handle, Receipt, SourceId, Store,
    types::{Identity, digest, issued_id, random_id, valid_digest},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_QUEUE: usize = 256;
const ALERT_INTERVAL: Duration = Duration::from_secs(60);
const BACKOFF: Duration = Duration::from_millis(250);
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Debug, Default)]
pub struct Health {
    pub impaired: bool,
    pub previous_unconfirmed: bool,
    pub queued: usize,
    pub written: u64,
    pub dropped: u64,
    pub alerts: u64,
    pub probes: u64,
    pub sealed: u64,
    pub bytes: u64,
    pub first: Option<String>,
    pub last: Option<String>,
    pub proven_tail: u64,
    pub generation: u64,
    pub last_alert: Option<Instant>,
    pub next_probe: Option<Instant>,
    pub unassigned: u64,
    pub pending_loss: u64,
    pub pending_overflow: bool,
    pub batch_bytes: Option<u64>,
    pub first_missing: Option<u64>,
    pub last_missing: Option<u64>,
}

#[derive(Default)]
struct HealthState {
    status: Health,
    // Keep the subset arriving during a write separately. A saturated
    // total cannot tell us how many drops followed the writer's snapshot.
    since_snapshot: (u64, bool),
    #[cfg(test)]
    pending_capacity: Option<u64>,
}
impl HealthState {
    fn lost_one(&mut self) {
        #[cfg(test)]
        let max = self.pending_capacity.unwrap_or(u64::MAX);
        #[cfg(not(test))]
        let max = u64::MAX;
        // The bound is fixed for the lifetime of a non-empty counter.
        let increment = |n| if n == max { (n, true) } else { (n + 1, false) };
        self.since_snapshot = increment(self.since_snapshot.0);
        let h = &mut self.status;
        (h.pending_loss, h.pending_overflow) = increment(h.pending_loss);
        h.dropped = h.dropped.saturating_add(1);
    }
    fn snapshot(&mut self) -> Health {
        self.since_snapshot = (0, false);
        self.status.clone()
    }
}

#[derive(Default)]
struct Shared {
    health: Mutex<HealthState>,
    controls: volume::Controls,
    limits: Mutex<Limits>,
    accepted: Mutex<volume::Proof>,
    alerts: Mutex<HashMap<String, Instant>>,
    interval: Mutex<Option<Duration>>,
}
impl Shared {
    fn set_limits(&self, limits: Limits) -> bool {
        if limits.high <= limits.low {
            return false;
        }
        *lock(&self.limits) = limits;
        true
    }

    fn loss(&self, cause: &'static str, impaired: bool) {
        let mut state = lock(&self.health);
        state.lost_one();
        let health = &mut state.status;
        if !impaired {
            health.unassigned = health.unassigned.saturating_add(1);
        }
        if impaired && !health.impaired {
            health.generation = health.generation.saturating_add(1);
        }
        health.impaired |= impaired;
        health.first.get_or_insert_with(|| cause.to_owned());
        let changed = cause != "impaired" && health.last.as_deref() != Some(cause);
        if changed {
            health.last = Some(cause.to_owned());
        }
        let interval = lock(&self.interval).unwrap_or(ALERT_INTERVAL);
        let mut alerts = lock(&self.alerts);
        let cause = if cause == "impaired" {
            health.last.as_deref().unwrap_or("write")
        } else {
            cause
        };
        if alerts.get(cause).is_none_or(|t| t.elapsed() >= interval) {
            let when = Instant::now();
            alerts.insert(cause.to_owned(), when);
            health.last_alert = Some(when);
            health.alerts = health.alerts.saturating_add(1);
            drop(alerts);
            drop(state);
            // A lost frame may mean that the observation writer itself
            // cannot run. Use the independent, bounded terminal path.
            crate::diagnostics::alert(b"observation degraded\n");
        }
    }
}

// A fixed, non-extensible metadata boundary. Untrusted payloads, exception
// strings, prompt/output data and key names never enter the frame encoder.
pub fn safe_metadata(slot: &str, value: &str) -> Option<String> {
    (slot == "stage" && (view::stage_known(value) || matches!(value, "degraded" | "gap")))
        .then(|| value.to_owned())
}

fn module(operation: &str) -> &'static str {
    match operation {
        "call_prepare" | "call_begin" | "call_finish" | "call_snapshot" | "call_output"
        | "call_reconcile" | "call_renew" | "call_control" | "call_meter" | "call_probe"
        | "call_status" => "call",
        "provider" => "provider",
        "issue_withdrawer" | "set_read" | "set_withdraw" | "set_stream" => "grant",
        "lifecycle" | "append" | "receipt" | "read" | "attachment" | "recover" => "store",
        _ => "log",
    }
}

// No provider-supplied strings, original references, hidden data or wire
// payloads. Unknown usage is distinct from known zero even after a reopen.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CallFailure {
    RateLimited,
    Authentication,
    Capacity,
    Refused,
    Uncertain,
}

impl CallFailure {
    fn label(self) -> &'static str {
        match self {
            Self::RateLimited => "rate_limited",
            Self::Authentication => "authentication",
            Self::Capacity => "capacity",
            Self::Refused => "refused",
            Self::Uncertain => "uncertain",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CallFacts {
    state: crate::call::CallState,
    request: Option<String>,
    attempt: Option<String>,
    attempts: Option<u32>,
    debits: Option<u64>,
    stop: Option<crate::call::Stop>,
    usage: Option<crate::call::Usage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    transfer: Option<crate::call::TransferFacts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    retry_parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_failure: Option<CallFailure>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Event {
    schema_version: u32,
    scope: String,
    activation: Option<String>,
    subject: Option<String>,
    domain: Identity,
    predecessor: Option<String>,
    attempt: u64,
    evaluations: u64,
    first_error: Option<String>,
    last_error: Option<String>,
    expected_revision: Option<u64>,
    actual_revision: Option<u64>,
    health_generation: u64,
    probe_after_ms: Option<u64>,
    build: String,
    proof: String,
    dropped: u64,
    written: u64,
    probes: u64,
    queued: usize,
    lost_before: Option<String>,
    lost_latest: Option<String>,
    boot_id: String,
    module: String,
    operation: String,
    stage: String,
    observed_at: u64,
    elapsed_us: u64,
    elapsed_ms: u64,
    detail_seq: u64,
    attempt_id: String,
    correlation_id: String,
    parent: Option<String>,
    fixture: bool,
    config_revision: u64,
    source: Option<SourceId>,
    revision: Option<u64>,
    independent: bool,
    tx_seq: Option<u64>,
    event_seq: Option<u64>,
    decision: Option<Decision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    call: Option<CallFacts>,
    // Producer ordinal, distinct from the sequence assigned after dequeue.
    // The end marker is issued only with a complete source check.
    #[serde(skip_serializing_if = "Option::is_none")]
    call_step: Option<u64>,
    // Private reference only, never an item body or an observation grant.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "output::reference"
    )]
    output: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Truth {
    Yes,
    No,
    Unknown,
    Skipped,
    NotApplicable,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    rule_version: u32,
    permitted: Truth,
    committed: Truth,
    replay: Truth,
    reason: Option<String>,
    blocked: Truth,
    next: Option<String>,
    before: String,
    after: String,
    revision_matches: Truth,
    object: Option<String>,
    evidence: Option<String>,
}
impl Decision {
    fn at(stage: &str, event: &Event) -> Option<Self> {
        use Truth::*;
        let (permitted, committed, replay, reason) = match stage {
            "visible" | "revision_verified" => (Yes, NotApplicable, NotApplicable, None),
            "revision_changed" => (No, NotApplicable, NotApplicable, Some("stale")),
            "unverifiable" => (Unknown, Skipped, Skipped, Some("unverifiable")),
            "dependency_unavailable" => (Unknown, Skipped, Skipped, Some("dependency_unavailable")),
            "denied" => (No, Skipped, Skipped, Some("denied")),
            "lookup_lost" | "commit_unknown" => (Unknown, Unknown, Skipped, Some("unknown")),
            "write_error" => (Unknown, Unknown, Skipped, Some("storage")),
            "rollback" => (Unknown, No, Skipped, Some("rollback")),
            "transaction" => (Yes, Yes, No, None),
            "reenter" => (Yes, No, No, None),
            "committed" => (Yes, Yes, NotApplicable, None),
            "absent" => (Yes, No, NotApplicable, None),
            "replay" | "reused" => (Yes, Yes, Yes, None),
            "conflict" => (Yes, Yes, No, Some("conflict")),
            "revision_conflict" => (Yes, No, NotApplicable, Some("stale")),
            "resolved" => (Yes, Yes, NotApplicable, None),
            "capacity" => (Yes, NotApplicable, NotApplicable, Some("capacity")),
            "page" => (Yes, NotApplicable, NotApplicable, None),
            _ => return None,
        };
        Some(Self {
            rule_version: 1,
            before: event.stage.clone(),
            after: stage.into(),
            object: event.source.as_ref().map(|s| s.0.clone()),
            evidence: event
                .tx_seq
                .map(|n| format!("tx:{n}"))
                .or_else(|| event.source.as_ref().map(|s| s.0.clone())),
            revision_matches: match stage {
                "revision_verified" => Yes,
                "revision_changed" => No,
                "denied" => Skipped,
                "unverifiable" | "dependency_unavailable" => Unknown,
                _ => NotApplicable,
            },
            permitted,
            committed,
            replay,
            reason: reason.map(str::to_owned),
            blocked: if reason.is_some() { Yes } else { No },
            next: match stage {
                "commit_unknown" | "lookup_lost" | "write_error" | "unverifiable" => {
                    Some("reopen_lookup")
                }
                "denied" => Some("check_grant"),
                "absent" => Some("recheck"),
                "committed" => Some("reuse"),
                _ => None,
            }
            .map(str::to_owned),
        })
    }
}

enum Task {
    Frame(Box<Event>),
    #[cfg(test)]
    Padding(usize),
    Barrier(Barrier, SyncSender<bool>),
    Finish,
}
enum Barrier {
    Flush,
    Rotate,
    Probe,
}

#[derive(Clone)]
struct Sender {
    tx: SyncSender<Task>,
    shared: Arc<Shared>,
}
impl Sender {
    fn post(&self, task: Task) -> bool {
        {
            let mut state = lock(&self.shared.health);
            let h = &mut state.status;
            if h.impaired {
                // Refuse immediately. No sequence was assigned and no
                // disk output can be made until a successful probe.
                drop(state);
                self.shared.loss("impaired", false);
                return false;
            }
            h.queued += 1;
        }
        if self.tx.try_send(task).is_err() {
            lock(&self.shared.health).status.queued -= 1;
            self.shared.loss("queue_full", false);
            false
        } else {
            true
        }
    }
}

struct CallHistory {
    request: String,
    parent: Option<String>,
    first_failure: Option<CallFailure>,
}

struct Context {
    sender: Sender,
    base: Event,
    start: Instant,
    sources_checked: bool,
    // Read from the verified request's own receipts. A replacement request
    // may have different dependencies and must not inherit this disclosure.
    history: Option<CallHistory>,
}
thread_local! {
    static CONTEXT: RefCell<Vec<Context>> = const { RefCell::new(Vec::new()) };
}
struct Scope;
impl Drop for Scope {
    fn drop(&mut self) {
        CONTEXT.with_borrow_mut(|stack| {
            if let Some(mut ctx) = stack.pop() {
                ctx.emit("end");
                if let Some(parent) = stack.last_mut()
                    && parent.base.correlation_id == ctx.base.correlation_id
                    && parent.base.source.is_none()
                    // An independent miss proves only the lookup. The caller
                    // may still create a dependent source on a fresh attempt.
                    && ctx.base.source.is_some()
                {
                    parent.base.source = ctx.base.source;
                    parent.base.proof = ctx.base.proof;
                    parent.base.revision = ctx.base.revision;
                    parent.base.tx_seq = ctx.base.tx_seq;
                    parent.base.event_seq = ctx.base.event_seq;
                    parent.base.subject = ctx.base.subject;
                }
            }
        })
    }
}
impl Context {
    fn emit(&mut self, stage: &'static str) {
        if self.base.fixture && matches!(self.base.module.as_str(), "call" | "provider") {
            self.base.call_step = (stage != "end" || self.sources_checked)
                .then(|| self.base.call_step.unwrap_or(0).saturating_add(1));
        }
        let decision = Decision::at(stage, &self.base);
        self.base.stage = stage.into();
        if let Some(d) = &decision {
            self.base.evaluations = self.base.evaluations.saturating_add(1);
            if let Some(reason) = &d.reason {
                self.base.first_error.get_or_insert_with(|| reason.clone());
                self.base.last_error = Some(reason.clone());
            }
        }
        let mut event = self.base.clone();
        event.observed_at = now();
        event.elapsed_us = self
            .start
            .elapsed()
            .as_micros()
            .try_into()
            .unwrap_or(u64::MAX);
        event.elapsed_ms = event.elapsed_us / 1_000;
        if event.fixture {
            event.decision = decision
        } else {
            event.source = None;
            event.proof = "redacted".into();
            event.revision = None;
            event.subject = None;
            event.actual_revision = None;
            event.expected_revision = None;
        }
        self.sender.post(Task::Frame(Box::new(event)));
    }
}
pub(crate) fn record(stage: &'static str) {
    // Fault injection points are reached on healthy paths too.
    let stage = match stage {
        "db_write_failed" => "before_db_write",
        "log_append_failed" => "before_log_append",
        "commit_failed" => "before_commit_check",
        "copy_failed" => "before_copy",
        "pin_failed" => "before_pin",
        other => other,
    };
    CONTEXT.with_borrow_mut(|stack| {
        if let Some(ctx) = stack.last_mut()
            && (ctx.base.fixture
                || matches!(
                    stage,
                    "lookup_lost"
                        | "reused"
                        | "reenter"
                        | "conflict"
                        | "rollback"
                        | "denied"
                        | "capacity"
                ))
        {
            ctx.emit(stage);
        }
    })
}
fn update(mut change: impl FnMut(&mut Context)) {
    CONTEXT.with_borrow_mut(|stack| {
        if let Some(ctx) = stack.last_mut() {
            change(ctx)
        }
    })
}
pub(crate) fn actor(principal: &str) {
    update(|ctx| {
        if ctx.base.fixture {
            ctx.base.subject = Some(digest(principal.as_bytes()))
        }
    });
}
pub(crate) fn call_state(snapshot: &crate::call::Snapshot) {
    update(|ctx| {
        let history = ctx
            .history
            .as_ref()
            .filter(|h| h.request == snapshot.request_id);
        ctx.base.call = Some(CallFacts {
            state: snapshot.state,
            request: Some(digest(snapshot.request_id.as_bytes())),
            attempt: snapshot
                .current_attempt
                .as_ref()
                .map(|s| digest(s.as_bytes())),
            attempts: Some(snapshot.attempts),
            debits: Some(snapshot.debits),
            stop: snapshot.saved.as_ref().map(|s| s.stop),
            usage: snapshot.saved.as_ref().map(|s| s.usage.clone()),
            transfer: None,
            retry_parent: history.and_then(|h| h.parent.clone()),
            first_failure: history.and_then(|h| h.first_failure),
        });
    });
}
pub(crate) fn call_sources_checked(checked: bool) {
    update(|ctx| ctx.sources_checked = checked);
}

pub(crate) fn call_history(
    request: &str,
    parent: Option<&str>,
    first_failure: Option<CallFailure>,
) {
    update(|ctx| {
        if ctx.base.fixture {
            ctx.history = Some(CallHistory {
                request: request.to_owned(),
                parent: parent.map(|id| digest(id.as_bytes())),
                first_failure,
            });
        }
    });
}

// Attach transport facts only to the actual local delivery. A replay, lookup,
// or a marker for a different attempt cannot manufacture an observed send.
pub(crate) fn call_finish(
    snapshot: &crate::call::Snapshot,
    transmission: &crate::call::Transmission,
) {
    call_state(snapshot);
    update(|ctx| {
        if ctx.base.fixture
            && let Some(facts) = &mut ctx.base.call
            && snapshot
                .current_attempt
                .as_deref()
                .is_none_or(|id| id == transmission.attempt_id())
        {
            facts.attempt = Some(digest(transmission.attempt_id().as_bytes()));
            facts.transfer = transmission.facts();
        }
    });
}
pub(crate) fn expected_revision(rev: u64) {
    update(|ctx| ctx.base.expected_revision = Some(rev));
}
pub(crate) fn observed_revision(rev: u64) {
    update(|ctx| ctx.base.actual_revision = Some(rev));
}
pub(crate) fn read_failure(error: &Error) {
    if matches!(
        error,
        Error::Stopped | Error::Domain | Error::Storage | Error::Unknown
    ) {
        record_failure("unverifiable");
    }
}
pub(crate) fn failure(error: &Error) {
    record_failure(match error {
        Error::Unknown => "commit_unknown",
        Error::Storage | Error::Domain | Error::Stopped => "write_error",
        Error::Denied | Error::Withdrawn => "denied",
        Error::Conflict => "revision_conflict",
        _ => "rollback",
    })
}
fn record_failure(stage: &'static str) {
    update(|ctx| ctx.emit(stage))
}
fn reference(source: &SourceId) -> bool {
    issued_id(&source.0)
}
/// Only the receipt route can assert this after a syntactic rejection or
/// a successful, unfiltered lookup of an absent key. Never on lookup error.
pub(crate) fn independent_receipt() {
    update(|ctx| {
        if ctx.base.operation == "receipt" && ctx.base.source.is_none() {
            ctx.base.independent = true;
            ctx.base.proof = "no_source".into();
        }
    });
}
pub(crate) fn dependency(source: &SourceId, revision: u64) {
    CONTEXT.with_borrow_mut(|stack| {
        if let Some(ctx) = stack.last_mut() {
            if !reference(source) {
                ctx.base.proof = "unverified".into();
                return;
            }
            ctx.base.source = Some(source.clone());
            ctx.base.proof = "source".into();
            ctx.base.revision = Some(revision);
            if ctx.base.fixture {
                ctx.emit("dependency");
            }
        }
    })
}
pub(crate) fn transaction(tx_seq: u64, event_seq: u64, source: &SourceId) {
    CONTEXT.with_borrow_mut(|stack| {
        if let Some(ctx) = stack.last_mut() {
            if !reference(source) {
                return;
            }
            ctx.base.source = Some(source.clone());
            ctx.base.proof = "source".into();
            ctx.base.revision = Some(1);
            ctx.base.tx_seq = Some(tx_seq);
            ctx.base.event_seq = Some(event_seq);
            ctx.emit("transaction");
        }
    })
}
pub(crate) fn resolved(receipt: &Receipt) {
    update(|ctx| {
        ctx.base.tx_seq = Some(receipt.tx_seq);
        ctx.base.event_seq = Some(receipt.event_seq);
        if ctx.base.fixture {
            ctx.emit("resolved");
        }
    })
}
pub(crate) fn committed(receipt: &Receipt) {
    actor(&receipt.principal);
    transaction(receipt.tx_seq, receipt.event_seq, &receipt.source_id)
}

#[cfg(test)]
type ProofHook = Arc<dyn Fn(&Trace, &'static str, &str) + Send + Sync>;

pub struct Trace {
    identity: Identity,
    boot: String,
    sender: Sender,
    worker: Option<JoinHandle<()>>,
    security: RefCell<Security>,
    attempts: RefCell<HashMap<String, (u64, String)>>,
    views: RefCell<HashMap<String, view::View>>,
    outputs: RefCell<HashMap<String, output::Capture>>,
    #[cfg(test)]
    proof_hook: RefCell<Option<ProofHook>>,
    root: PathBuf,
}
impl Store {
    pub fn trace(&self) -> &Trace {
        &self.trace
    }
}
impl Trace {
    pub(crate) fn open(path: &Path, identity: &Identity) -> Self {
        let root = path.to_path_buf();
        let (tx, rx) = mpsc::sync_channel(MAX_QUEUE);
        let sender = Sender {
            tx,
            shared: Arc::new(Shared::default()),
        };
        let boot = random_id();
        let writer = volume::Writer::new(
            root.clone(),
            boot.clone(),
            identity.clone(),
            sender.shared.clone(),
        );
        let shared = sender.shared.clone();
        let worker = thread::Builder::new()
            .name("observation".into())
            .spawn(move || run(rx, writer, shared))
            .ok();
        let this = Self {
            identity: identity.clone(),
            boot,
            sender,
            worker,
            security: RefCell::default(),
            attempts: RefCell::default(),
            views: RefCell::default(),
            outputs: RefCell::default(),
            #[cfg(test)]
            proof_hook: RefCell::default(),
            root,
        };
        if this.worker.is_none() {
            this.sender.shared.loss("offline", true);
        }
        this.lifecycle("startup");
        this
    }
    pub fn boot(&self) -> &str {
        &self.boot
    }
    /// Read-only control view, independent of writer availability.
    pub(crate) fn health_reader(&self) -> impl Fn() -> Option<Health> + Send + Sync + use<> {
        let shared = Arc::clone(&self.sender.shared);
        move || shared.health.try_lock().ok().map(|h| h.status.clone())
    }
    pub fn status(&self) -> Health {
        lock(&self.sender.shared.health).status.clone()
    }
    fn barrier(&self, op: Barrier) -> bool {
        let (tx, rx) = mpsc::sync_channel(1);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut task = Task::Barrier(op, tx);
        loop {
            match self.sender.tx.try_send(task) {
                Ok(()) => break,
                Err(mpsc::TrySendError::Full(pending)) if Instant::now() < deadline => {
                    task = pending;
                    thread::sleep(Duration::from_millis(1));
                }
                Err(_) => return false,
            }
        }
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .unwrap_or(false)
    }
    pub fn flush(&self) -> bool {
        self.barrier(Barrier::Flush)
    }
    pub fn rotate(&self) -> bool {
        self.barrier(Barrier::Rotate)
    }
    pub fn recover(&self) -> bool {
        let impaired = self.status().impaired;
        let healthy = self.barrier(Barrier::Probe);
        if healthy && impaired {
            self.lifecycle("recovered");
        }
        healthy
    }
    pub fn limits(&self, limits: Limits) -> bool {
        self.sender.shared.set_limits(limits)
    }
    /// Keep the thread-local Trace on its owner. A witness registered on
    /// Shared must not keep that same Shared alive through its callback.
    #[cfg(test)]
    pub(crate) fn limit_control(&self) -> impl Fn(Limits) -> bool + Send + Sync + 'static + use<> {
        let shared = Arc::downgrade(&self.sender.shared);
        move |limits| shared.upgrade().is_some_and(|s| s.set_limits(limits))
    }
    /// Host configuration. It affects the bounded diagnostic channel only.
    pub fn alert_interval(&self, value: Duration) -> bool {
        if value.is_zero() {
            return false;
        }
        *lock(&self.sender.shared.interval) = Some(value);
        true
    }
    pub fn mark(&self) -> bool {
        self.lifecycle("boundary")
    }
    fn lifecycle(&self, stage: &'static str) -> bool {
        let mut event = self.base("lifecycle", None, None);
        let Some(label) = safe_metadata("stage", stage) else {
            return false;
        };
        event.stage = label;
        event.proof = "lifecycle".into();
        event.independent = true;
        self.sender.post(Task::Frame(Box::new(event)))
    }
    fn base(&self, name: &'static str, key: Option<&str>, source: Option<&SourceId>) -> Event {
        let security = self.security.borrow();
        let attempt = random_id();
        let h = self.status();
        let correlation = key
            .map(|k| {
                hex::encode(
                    Sha256::new()
                        .chain_update(&self.identity.domain_id)
                        .chain_update(b":")
                        .chain_update(k)
                        .finalize(),
                )
            })
            .unwrap_or_else(|| attempt.clone());
        let source = source.filter(|s| reference(s));
        let (number, predecessor) = if key.is_some() {
            let mut history = self.attempts.borrow_mut();
            if history.len() >= 1024 && !history.contains_key(&correlation) {
                history.clear();
            }
            let previous = history.get(&correlation).cloned();
            let number = previous.as_ref().map_or(1, |(n, _)| n.saturating_add(1));
            history.insert(correlation.clone(), (number, attempt.clone()));
            (number, previous.map(|(_, id)| id))
        } else {
            (1, None)
        };
        Event {
            schema_version: 1,
            scope: "main".into(),
            activation: security.activation.clone(),
            subject: None,
            domain: self.identity.clone(),
            predecessor,
            attempt: number,
            evaluations: 0,
            first_error: None,
            last_error: None,
            expected_revision: None,
            actual_revision: None,
            health_generation: h.generation,
            probe_after_ms: h
                .next_probe
                .map(|t| t.saturating_duration_since(Instant::now()).as_millis() as u64),
            build: env!("CARGO_PKG_VERSION").into(),
            proof: if source.is_some() {
                "source".into()
            } else {
                "unverified".into()
            },
            dropped: h.dropped,
            written: h.written,
            probes: h.probes,
            queued: h.queued,
            lost_before: h.first,
            lost_latest: h.last,
            boot_id: self.boot.clone(),
            module: module(name).into(),
            operation: name.into(),
            stage: "start".into(),
            observed_at: now(),
            elapsed_us: 0,
            elapsed_ms: 0,
            detail_seq: 0,
            attempt_id: attempt.clone(),
            correlation_id: correlation,
            parent: None,
            fixture: security.enabled(),
            config_revision: security.revision(),
            source: source.cloned(),
            revision: source.map(|_| 1),
            independent: false,
            tx_seq: None,
            event_seq: None,
            decision: None,
            call: None,
            call_step: None,
            output: None,
        }
    }
    pub(crate) fn operation(
        &self,
        name: &'static str,
        key: Option<&str>,
        source: Option<&SourceId>,
    ) -> impl Drop + use<> {
        let mut base = self.base(name, key, source);
        CONTEXT.with_borrow_mut(|stack| {
            base.parent = stack.last().map(|ctx| ctx.base.attempt_id.clone());
            let mut ctx = Context {
                sender: self.sender.clone(),
                base,
                start: Instant::now(),
                sources_checked: false,
                history: None,
            };
            ctx.emit("start");
            stack.push(ctx);
        });
        Scope
    }

    /// Narrow the pending counter before a loss, never its current value.
    #[cfg(test)]
    pub(crate) fn pending_capacity(&self, max: u64) -> bool {
        let mut state = lock(&self.sender.shared.health);
        if max == 0 || state.pending_capacity.is_some() || state.status.pending_loss != 0 {
            return false;
        }
        state.pending_capacity = Some(max);
        true
    }
    #[cfg(test)]
    pub(crate) fn control(&self, f: Option<volume::GuardHook>) {
        *lock(&self.sender.shared.controls.guard) = f;
    }
    #[cfg(test)]
    pub(crate) fn cut(&self, f: Option<volume::CutHook>) {
        *lock(&self.sender.shared.controls.cut) = f;
    }
    #[cfg(test)]
    pub(crate) fn on_proof_open(&self, hook: Option<ProofHook>) {
        self.proof_hook.replace(hook);
    }
    // Fill the real queue while the worker is parked. Unlike a frame,
    // a flush barrier cannot consume a pending loss before Rotate or Finish.
    #[cfg(test)]
    pub(crate) fn try_queue_flush(&self) -> bool {
        let (tx, _rx) = mpsc::sync_channel(1);
        self.sender
            .tx
            .try_send(Task::Barrier(Barrier::Flush, tx))
            .is_ok()
    }
    #[cfg(test)]
    pub(crate) fn witness_preflight(&self, f: Option<volume::WitnessHook>) {
        *lock(&self.sender.shared.controls.witness) = f;
    }
    #[cfg(test)]
    pub(crate) fn pad(&self, n: usize) -> bool {
        (OVERHEAD + 32..=FRAME_LIMIT).contains(&n) && self.sender.post(Task::Padding(n))
    }
    #[cfg(test)]
    pub(crate) fn set_day(&self, day: u64) {
        self.sender
            .shared
            .controls
            .day
            .store(day, std::sync::atomic::Ordering::Relaxed);
    }
}
impl Drop for Trace {
    fn drop(&mut self) {
        self.lifecycle("shutdown");
        #[cfg(test)]
        self.sender.shared.controls.worker_cut("before_finish");
        // Drain and seal while the Store still holds its writer lease.
        // Only the separate process-wide alert sink can wait on stderr.
        let _ = self.sender.tx.send(Task::Finish);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn gap(snapshot: &Health, lost: u64, seq: u64) -> Vec<u8> {
    serde_json::json!({
        "schema_version":1,"stage":"gap","lost":lost,"detail_seq":seq,
        "first_missing":snapshot.first_missing,"last_missing":snapshot.last_missing,
        "known":!snapshot.pending_overflow,
        "proven_tail":snapshot.proven_tail,"generation":snapshot.generation,
        "unassigned":snapshot.unassigned,"first_error":snapshot.first,"last_error":snapshot.last,
    })
    .to_string()
    .into_bytes()
}
fn acknowledge(shared: &Shared, tail: u64) {
    let mut state = lock(&shared.health);
    let remaining = state.since_snapshot;
    let h = &mut state.status;
    (h.pending_loss, h.pending_overflow) = remaining;
    // Only the single writer can assign sequence numbers and mark them
    // missing. Producers dropping during this append are unassigned.
    h.first_missing = None;
    h.last_missing = None;
    h.proven_tail = tail;
}
fn missing(shared: &Shared, seq: u64) {
    let h = &mut lock(&shared.health).status;
    h.first_missing.get_or_insert(seq);
    h.last_missing = Some(seq);
}
fn run(rx: Receiver<Task>, mut writer: volume::Writer, shared: Arc<Shared>) {
    let mut seq = 0u64;

    while let Ok(task) = rx.recv() {
        let snapshot = lock(&shared.health).snapshot();
        let lost = snapshot.pending_loss;
        let batch = (!snapshot.pending_overflow).then_some(lost);
        let mut impaired = snapshot.impaired;
        // A saturated queue can drop the final lifecycle frame. Do not
        // publish a clean seal if the only remaining task is shutdown.
        if lost != 0
            && !impaired
            && matches!(task, Task::Finish | Task::Barrier(Barrier::Rotate, _))
        {
            seq = seq.saturating_add(1);
            #[cfg(test)]
            shared.controls.worker_cut("final_gap");
            if writer
                .append(&gap(&snapshot, lost, seq), seq, batch, false)
                .is_ok()
            {
                acknowledge(&shared, seq);
            } else {
                writer.abandon();
                missing(&shared, seq);
                shared.loss("write", true);
                impaired = true;
            }
        }
        let result = match task {
            Task::Finish => {
                if !impaired && writer.seal().is_err() {
                    shared.loss("seal", true);
                }
                break;
            }
            Task::Barrier(request, reply) => {
                let success = match request {
                    Barrier::Flush => !impaired,
                    Barrier::Rotate => !impaired && writer.seal().is_ok(),
                    Barrier::Probe => {
                        if !impaired {
                            true
                        } else if snapshot.next_probe.is_some_and(|t| Instant::now() < t) {
                            false
                        } else {
                            let data = gap(&snapshot, lost, seq.saturating_add(1));
                            let attempts = lock(&shared.health).status.probes;
                            if writer
                                .append(&data, seq.saturating_add(1), batch, true)
                                .is_ok()
                            {
                                seq = seq.saturating_add(1);
                                acknowledge(&shared, seq);
                                let h = &mut lock(&shared.health).status;
                                h.impaired = false;
                                h.next_probe = None;
                                h.generation = h.generation.saturating_add(1);
                                h.proven_tail = seq;

                                true
                            } else {
                                writer.abandon();
                                if attempts != lock(&shared.health).status.probes {
                                    lock(&shared.health).status.next_probe =
                                        Some(Instant::now() + BACKOFF);
                                    shared.loss("probe", true);
                                }
                                false
                            }
                        }
                    }
                };
                if !success && !impaired {
                    writer.abandon();
                    shared.loss("seal", true);
                }
                let _ = reply.send(success);
                continue;
            }
            work => {
                lock(&shared.health).status.queued -= 1;
                seq = seq.saturating_add(1);
                if impaired {
                    missing(&shared, seq);
                    shared.loss("impaired", true);
                    continue;
                }
                if lost > 0 {
                    let detail = gap(&snapshot, lost, seq);
                    if writer.append(&detail, seq, batch, false).is_err() {
                        impaired = true;
                    } else {
                        acknowledge(&shared, seq);
                        seq = seq.saturating_add(1);
                    }
                }
                let data = match work {
                    Task::Frame(mut event) => {
                        event.detail_seq = seq;
                        if event.operation == "lifecycle" {
                            use crate::diagnostics::alert;
                            match event.stage.as_str() {
                                "startup" => alert(b"observation startup\n"),
                                "recovered" => alert(b"observation recovered\n"),
                                "shutdown" => alert(b"observation shutdown\n"),
                                _ => {}
                            }
                        }
                        serde_json::to_vec(&event).ok()
                    }
                    #[cfg(test)]
                    Task::Padding(n) => {
                        let mut bytes = vec![b' '; n - OVERHEAD];
                        bytes[..15].copy_from_slice(br#"{"stage":"pad"}"#);
                        Some(bytes)
                    }
                    _ => unreachable!(),
                };
                !impaired
                    && data.is_some_and(|data| writer.append(&data, seq, Some(0), false).is_ok())
            }
        };
        if result {
            lock(&shared.health).status.proven_tail = seq;
        } else {
            writer.abandon();
            missing(&shared, seq);
            shared.loss("write", true);
        }
    }
}
