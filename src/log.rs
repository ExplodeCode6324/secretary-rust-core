//! Host-side event submission and authenticated history. No SQL connection,
//! client-supplied principal, raw object locator or administrative grant lives
//! on a continuation token.
use crate::domain::{Object, Role};
use crate::types::*;
use crate::{Handle, Store};
use serde::{Deserialize, Serialize};
mod original;
pub use original::*;
mod paging;
mod sync;
mod wal;
pub use paging::*;
pub use sync::*;
pub use wal::*;

pub const MAX_PAGE: usize = 65_536;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Stream {
    #[default]
    Main,
    Task {
        task: String,
        execution: Option<String>,
    },
    System,
}

impl Stream {
    pub(crate) fn validate(&self) -> Result<()> {
        match self {
            Self::Task { task, execution }
                if task.trim().is_empty()
                    || execution.as_deref().is_some_and(|s| s.trim().is_empty()) =>
            {
                Err(Error::Invalid)
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Author {
    #[default]
    Master,
    Timer,
    Environment,
    Model,
    Tool,
    Executor,
}

impl Author {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Master => "Master",
            Self::Timer => "Timer",
            Self::Environment => "Environment",
            Self::Model => "Model",
            Self::Tool => "Tool",
            Self::Executor => "Executor",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub source: SourceId,
    pub rev: u64,
    pub start: usize,
    pub end: usize,
}

/// Supplied by the host. A client handle cannot select the role of an event.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub text: String,
    pub stream: Stream,
    pub author: Author,
    pub dependencies: Vec<Span>,
    pub causes: Vec<u64>,
    pub correlation: Option<String>,
    pub corrects: Option<u64>,
}

impl Entry {
    pub(crate) fn correlation_id(&self) -> Result<Option<CorrelationId<'_>>> {
        self.correlation
            .as_deref()
            .map(CorrelationId::new)
            .transpose()
    }

    pub fn main(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projection: Option<Projection>,
    pub tx_seq: u64,
    pub event_seq: u64,
    pub recorded_at: String,
    pub stream: Stream,
    pub session: String,
    pub author: Author,
    pub source: SourceId,
    pub correlation: String,
    pub length: usize,
    pub digest: String,
    pub causes: Vec<u64>,
    pub dependencies: Vec<Span>,
    pub corrects: Option<u64>,
}

#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    pub stream: Option<Stream>,
    pub session: Option<String>,
    pub from_utc: Option<String>,
    pub until_utc: Option<String>,
    pub after_seq: Option<u64>,
    pub correlation: Option<String>,
    pub source: Option<SourceId>,
    pub event: Option<u64>,
}

pub(crate) fn canonical_batch(
    metadata: &impl Serialize,
    objects: &[Object],
    origin: Option<&Origin>,
) -> Result<Vec<u8>> {
    match origin {
        None => serde_json::to_vec(&(1, "log.append_events", metadata, objects)),
        Some(origin) => serde_json::to_vec(&(1, "log.append_events", metadata, objects, origin)),
    }
    .map_err(|_| Error::Invalid)
}

/// The constructor is confined to log decisions, before installation.
pub(crate) struct Batch<'a> {
    entries: &'a [Entry],
    objects: Vec<Object>,
    origin: Option<Origin>,
    encoded: Vec<u8>,
}

impl<'a> Batch<'a> {
    fn decide(
        entries: &'a [Entry],
        origin: Option<Origin>,
        attachment: Option<&[u8]>,
    ) -> Result<Self> {
        if entries.is_empty() {
            return Err(Error::Invalid);
        }
        let mut objects = Vec::with_capacity(entries.len());
        let mut metadata = Vec::with_capacity(entries.len());
        for entry in entries {
            entry.stream.validate()?;
            if entry.text.is_empty()
                || entry
                    .dependencies
                    .iter()
                    .any(|s| s.start >= s.end || s.rev == 0)
                || entry.causes.contains(&0)
                || entry.corrects == Some(0)
                || entry
                    .causes
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    != entry.causes.len()
            {
                return Err(Error::Invalid);
            }
            objects.push(Object::new(Role::Text, entry.text.as_bytes()));
            metadata.push((
                &entry.stream,
                entry.author,
                &entry.dependencies,
                &entry.causes,
                entry.correlation_id()?,
                entry.corrects,
            ));
        }
        if let Some(bytes) = attachment {
            objects.push(Object::new(Role::Attachment, bytes));
        }
        let encoded = canonical_batch(&metadata, &objects, origin.as_ref())?;
        Ok(Self {
            entries,
            objects,
            origin,
            encoded,
        })
    }
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&Entry, &Object)> {
        self.entries.iter().zip(&self.objects)
    }
    pub(crate) fn attachment(&self) -> Option<&Object> {
        self.objects.get(self.entries.len())
    }
    pub(crate) fn input(&self) -> Option<&InputRef> {
        match &self.origin {
            Some(Origin::Call(input)) => Some(input),
            _ => None,
        }
    }
    pub(crate) fn origin(&self) -> Option<&Origin> {
        self.origin.as_ref()
    }
    pub(crate) fn canonical(&self) -> &[u8] {
        &self.encoded
    }
    pub(crate) fn intent(&self) -> String {
        digest(&self.encoded)
    }
}

pub(crate) struct Withdrawal<'a> {
    pub(crate) source: &'a SourceId,
    pub(crate) reason: &'a str,
    pub(crate) rev: u64,
    intent: String,
}
impl Withdrawal<'_> {
    pub(crate) fn digest(source: &SourceId, rev: u64, reason: &str) -> Result<String> {
        let raw = serde_json::to_vec(&(1, "log.withdraw", source, rev, reason))
            .map_err(|_| Error::Invalid)?;
        Ok(digest(&raw))
    }
    pub(crate) fn intent(&self) -> &str {
        &self.intent
    }
    pub(crate) fn decide(&self, available: bool, current: u64) -> Result<()> {
        if !available {
            return Err(Error::Withdrawn);
        }
        if current != self.rev {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}

pub(crate) trait LogPort {
    fn original(&self, p: &Principal, key: CommandId<'_>) -> Result<Option<Original>>;
    fn mint_withdrawer(&self, g: &Principal) -> Result<String>;
    fn grant_withdraw(
        &self,
        g: &Principal,
        token: &str,
        source: &SourceId,
        allow: bool,
    ) -> Result<u64>;
    fn grant_stream(&self, g: &Principal, scope: &Stream, allow: bool) -> Result<u64>;
    fn withdrawal_revision(&self, w: &Principal, source: &SourceId) -> Result<u64>;
    fn withdraw(
        &self,
        w: &Principal,
        key: CommandId<'_>,
        request: &Withdrawal<'_>,
    ) -> Result<Receipt>;
    fn withdraw_receipt(&self, w: &Principal, key: CommandId<'_>) -> Result<Option<Receipt>>;
    fn validate_batch(&self, p: &Principal, batch: &Batch<'_>) -> Result<()>;
    fn append_batch(&self, p: &Principal, key: CommandId<'_>, batch: &Batch<'_>)
    -> Result<Receipt>;
    fn current_version(&self, principal: &str, source: &SourceId) -> Result<u64>;
    fn task_access(
        &self,
        p: &Principal,
        stream: &Stream,
        materials: &[SourceId],
        source: Option<&SourceId>,
    ) -> Result<()>;
    fn view(&self, p: &Principal) -> Result<View>;
    fn members(
        &self,
        p: &Principal,
        filter: &Filter,
        upper: u64,
        pin: Option<&Pin>,
    ) -> Result<Vec<Member>>;
    fn wal_sample(&self) -> Result<(WalSample, Option<u64>, Option<BusyReason>)>;
}

impl Store {
    pub(crate) fn trace_owner(&self, principal: &str) -> bool {
        self.io
            .authorize_append(&Principal(principal.to_owned()))
            .is_ok()
    }
    pub(crate) fn trace_visible(&self, principal: &str, source: &SourceId) -> Option<u64> {
        self.io.current_version(principal, source).ok()
    }

    pub fn append_events(&self, token: &str, key: &str, entries: &[Entry]) -> Result<Receipt> {
        self.record_batch(token, key, entries, None, None)
    }

    pub(crate) fn record_batch(
        &self,
        token: &str,
        key: &str,
        entries: &[Entry],
        origin: Option<Origin>,
        attachment: Option<&[u8]>,
    ) -> Result<Receipt> {
        let _scope = self.trace.operation("append_events", Some(key), None);
        self.require_ready()?;
        let actor = self.io.authenticate(token)?;
        // The host route checks each entry's own stream (not always Main).
        self.io.view(&actor)?;
        crate::trace::actor(&actor.0);
        let key = CommandId::new(key)?;
        let batch = Batch::decide(entries, origin, attachment)?;
        if let Some(old) = self.io.preflight(&actor, key)? {
            if old.intent_digest != batch.intent() {
                crate::observe!("conflict");
                return Err(Error::Conflict);
            }
            crate::observe!("replay");
            return Ok(old);
        }
        self.io
            .validate_batch(&actor, &batch)
            .inspect_err(crate::trace::failure)?;
        for (entry, object) in batch.iter() {
            self.io.publish(object, entry.text.as_bytes())?;
        }
        if let (Some(object), Some(bytes)) = (batch.attachment(), attachment) {
            self.io.publish(object, bytes)?;
        }
        self.io
            .append_batch(&actor, key, &batch)
            .inspect_err(crate::trace::failure)
    }
    pub fn checkpoint(&self) -> Result<WalSample> {
        use std::sync::OnceLock;
        use std::time::Instant;
        static EPOCH: OnceLock<Instant> = OnceLock::new();
        let now = EPOCH.get_or_init(Instant::now).elapsed();
        self.checkpoint_at(now.as_millis().try_into().unwrap_or(u64::MAX), 1000)
    }

    /// Host-driven maintenance. One timebase and one window must be used
    /// throughout an observation series. Calling status does not advance it.
    pub fn checkpoint_at(&self, now_ms: u64, window_ms: u64) -> Result<WalSample> {
        self.require_ready()?;
        let (sample, age, busy_reason) = self.io.wal_sample()?;
        let mut wal = self.wal.borrow_mut();
        let before = wal.state();
        let after = wal.observe(sample, now_ms, window_ms, age, busy_reason);
        if before != after && after == WalState::Backoff {
            // This signal must remain independent of the WAL and trace writer.
            crate::diagnostics::alert(
                b"storage: WAL checkpoint stalled; list admission suspended\n",
            );
        }
        Ok(sample)
    }
    pub fn wal_observation(&self) -> Option<WalObservation> {
        self.wal.borrow().observation()
    }
    pub fn wal_state(&self) -> WalState {
        self.wal.borrow().state()
    }
    pub fn admit_list(&self) -> Result<()> {
        self.wal.borrow().admit()
    }
}

impl Handle<'_> {
    pub fn issue_withdrawer(&self) -> Result<String> {
        let _scope = self.store.trace.operation("issue_withdrawer", None, None);
        self.store.require_ready()?;
        self.store.io.mint_withdrawer(&self.actor)
    }
    pub fn set_withdraw(&self, token: &str, source: &SourceId, allow: bool) -> Result<u64> {
        let _scope = self
            .store
            .trace
            .operation("set_withdraw", None, Some(source));
        if allow {
            self.store.require_ready()?;
        }
        self.store
            .io
            .grant_withdraw(&self.actor, token, source, allow)
    }
    pub fn set_stream(&self, stream: &Stream, allow: bool) -> Result<u64> {
        let _scope = self.store.trace.operation("set_stream", None, None);
        if allow {
            self.store.require_ready()?;
        }
        stream.validate()?;
        self.store.io.grant_stream(&self.actor, stream, allow)
    }
    /// The managing principal may prepare a compare-and-set withdrawal
    /// and inspect its terminal revision without acquiring a content grant.
    pub fn withdrawal_revision(&self, source: &SourceId) -> Result<u64> {
        let _scope = self
            .store
            .trace
            .operation("withdrawal_revision", None, Some(source));
        self.store
            .io
            .withdrawal_revision(&self.actor, source)
            .inspect_err(crate::trace::failure)
    }

    pub fn withdraw(
        &self,
        key: &str,
        source: &SourceId,
        expected_rev: u64,
        reason: &str,
    ) -> Result<Receipt> {
        let _scope = self
            .store
            .trace
            .operation("withdraw", Some(key), Some(source));
        self.store.require_ready()?;
        let key = CommandId::new(key)?;
        if reason.trim().is_empty() || expected_rev == 0 {
            return Err(Error::Invalid);
        }
        let request = Withdrawal {
            source,
            rev: expected_rev,
            reason,
            intent: Withdrawal::digest(source, expected_rev, reason)?,
        };
        crate::trace::expected_revision(expected_rev);
        self.store
            .io
            .withdraw(&self.actor, key, &request)
            .inspect_err(crate::trace::failure)
    }
    pub fn withdraw_receipt(&self, key: &str) -> Result<Option<Receipt>> {
        let _scope = self
            .store
            .trace
            .operation("withdraw_receipt", Some(key), None);
        self.store
            .io
            .withdraw_receipt(&self.actor, CommandId::new(key)?)
    }
    pub fn read_binary(&self, source: &SourceId, offset: usize, max: usize) -> Result<Page> {
        let _scope = self
            .store
            .trace
            .operation("read_binary", None, Some(source));
        if !(1..=MAX_PAGE).contains(&max) {
            crate::observe!("invalid_limit");
            return Err(Error::Invalid);
        }
        let (object, bytes) = self
            .store
            .io
            .read_object(&self.actor, source, Role::Attachment)
            .inspect_err(crate::trace::read_failure)?;
        if offset > bytes.len() {
            return Err(Error::Range);
        }
        let end = offset.saturating_add(max).min(bytes.len());
        let done = end == bytes.len();
        crate::observe!("page");
        self.store.io.verified_page(source, true, end > offset)?;
        Ok(Page {
            start: offset,
            end,
            bytes: bytes[offset..end].to_vec(),
            next: (!done).then_some(end),
            done,
            length: bytes.len(),
            digest: object.digest,
        })
    }
}

/// A host-created task capability. The task receives neither the owner's
/// credential nor the ability to choose a different stream or more materials.
pub struct TaskReader<'a> {
    owner: Handle<'a>,
    stream: Stream,
    materials: Vec<SourceId>,
}

impl Store {
    pub fn task_reader(
        &self,
        token: &str,
        stream: &Stream,
        materials: &[SourceId],
    ) -> Result<TaskReader<'_>> {
        if !matches!(stream, Stream::Task { .. }) {
            return Err(Error::Invalid);
        }
        stream.validate()?;
        let owner = self.authenticate(token)?;
        self.io.task_access(&owner.actor, stream, materials, None)?;
        let reader = TaskReader {
            owner,
            stream: stream.clone(),
            materials: materials.to_vec(),
        };
        for id in materials {
            reader.check(id)?;
        }
        Ok(reader)
    }
}

impl TaskReader<'_> {
    fn check(&self, id: &SourceId) -> Result<()> {
        self.owner
            .store
            .io
            .task_access(&self.owner.actor, &self.stream, &self.materials, Some(id))
    }
    pub fn read(&self, id: &SourceId, offset: usize, max: usize) -> Result<Page> {
        let _scope = self
            .owner
            .store
            .trace
            .operation("task_read", None, Some(id));
        self.check(id)?;
        let page = self.owner.read(id, offset, max)?;
        self.check(id)?;
        Ok(page)
    }
}
