//! Host-side admission and control. A single thread owns the Store, from
//! acquisition through final release. Neither a ticket nor a queued closure
//! exposes that Store to its caller. Preparation is outside serialization.
use crate::diagnostics::{
    Category, Component, Cursor, DiagnosticLog, HealthSnapshot, ObjectHealth, ReaderHealth, Report,
    Signal, Supervisor, alert,
};
use crate::log::{Entry, Filter, ListPage, WalObservation, WalSample};
use crate::types::{CommandId, Identity, Result, digest};
use crate::{Backup, Error, Page, Receipt, SourceId, Status, Store};
use std::collections::VecDeque;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Condvar, Mutex, MutexGuard,
    mpsc::{self, Receiver, SyncSender},
};
use std::thread;
use std::time::{Duration, Instant};

pub use crate::application::revision_next;

/// Lane selection belongs to the host, never to a supplied command field.
/// One FIFO; receipt and foreground slots cannot displace one another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Normal,
    Foreground,
    Receipt,
}
#[derive(Clone)]
pub struct Config {
    pub capacity: usize,
    pub foreground: usize,
    pub receipts: usize,
    pub ttl: Duration,
    #[cfg(test)]
    pub hook: Option<Arc<dyn Fn(&'static str) + Send + Sync>>,
}
impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("capacity", &self.capacity)
            .field("foreground", &self.foreground)
            .field("receipts", &self.receipts)
            .field("ttl", &self.ttl)
            .finish_non_exhaustive()
    }
}
impl Default for Config {
    fn default() -> Self {
        Self {
            capacity: 64,
            foreground: 4,
            receipts: 4,
            ttl: Duration::from_secs(10),
            #[cfg(test)]
            hook: None,
        }
    }
}
impl Config {
    fn limits(&self) -> Result<[usize; 3]> {
        let shared = self
            .capacity
            .checked_sub(self.foreground)
            .and_then(|v| v.checked_sub(self.receipts))
            .ok_or(Error::Invalid)?;
        if shared == 0 || self.foreground == 0 || self.receipts == 0 || self.ttl.as_millis() == 0 {
            return Err(Error::Invalid);
        }
        Ok([shared, self.foreground, self.receipts])
    }
    #[cfg(test)]
    fn observe(&self, point: &'static str) {
        if let Some(hook) = &self.hook {
            hook(point)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Ready,
    Stopping,
    Closed,
    Failed,
}

#[derive(Debug, Clone)]
pub struct ControlStatus {
    pub version: u32,
    pub ready: bool,
    pub domain_id: String,
    pub restore_epoch: u64,
    pub takeover_id: String,
    pub capacity: usize,
    pub occupied: [usize; 3],
    pub active_for: Option<Duration>,
    /// At most 128 command key digests, active first. Neither this list
    /// nor an empty queue establishes a command outcome.
    pub pending: Vec<String>,
    pub pending_total: usize,
    /// An unclean prior session cannot reconstruct all pending commands.
    pub prior_gap: bool,
    pub phase: Phase,
    pub depth: usize,
    pub active: bool,
    pub oldest: Duration,
    pub rejections: u64,
    /// Retained input bytes in the waiting queue, excluding active work.
    pub bytes: usize,
    pub completed: u64,
    pub failed: u64,
    pub boot: String,
    pub first: Option<Error>,
    pub health: HealthSnapshot,
    pub wal: Option<WalObservation>,
    pub trace_impaired: bool,
}

#[derive(Debug)]
pub struct Ticket(Receiver<Result<Receipt>>);
impl Ticket {
    /// Timeout is uncertainty, never cancellation or a license to retry.
    pub fn wait(&self, timeout: Duration) -> Result<Receipt> {
        self.0.recv_timeout(timeout).map_err(|_| Error::Unknown)?
    }
}

fn millis(duration: Duration) -> u64 {
    duration.as_millis().try_into().unwrap_or(u64::MAX)
}

struct Lease {
    root: PathBuf,
    lock: (u64, u64),
}
impl Lease {
    fn inspect(root: &Path) -> Result<(u64, u64)> {
        let m = root
            .join("writer.lock")
            .symlink_metadata()
            .map_err(|_| Error::Domain)?;
        if !m.is_file() || m.nlink() != 1 {
            return Err(Error::Domain);
        }
        Ok((m.dev(), m.ino()))
    }
    fn current(&self) -> bool {
        Self::inspect(&self.root) == Ok(self.lock)
    }
    fn marker(&self) -> PathBuf {
        self.root.join("writer.health")
    }
}

type Dispatch = Box<dyn FnOnce(Option<&Store>) -> Completion + Send>;
struct Completion {
    error: Option<Error>,
    // Publish the ticket after the corresponding control update.
    reply: Box<dyn FnOnce()>,
}
#[derive(Clone, Copy)]
enum Operation {
    Mutation,
    Read,
    Repair,
    List,
    Checkpoint,
}
/// The call host chooses which work can use the reserved receipt seats.
pub(crate) enum CallJob {
    Prepare,
    Renew,
    Control,
    Meter,
    Begin,
    Finish,
    Read,
}
struct Item {
    operation: Operation,
    enqueued: Instant,
    slot: usize,
    bytes: usize,
    object: String,
    dispatch: Dispatch,
}
struct State {
    phase: Phase,
    #[cfg(test)]
    paused: bool,
    waiting: VecDeque<Item>,
    occupied: [usize; 3],
    bytes: usize,
    active: Option<Instant>,
    active_key: Option<String>,
    prior_gap: bool,
    completed: u64,
    failed: u64,
    rejections: u64,
    first: Option<Error>,
    fatal: Option<Error>,
    supervisor: Supervisor,
    incidents: DiagnosticLog,
    wal: Option<WalObservation>,
    free: Option<u64>,
    durable: bool,
}
impl State {
    fn record(&mut self, component: Component, object: &str, category: Category, now: u64) {
        let epoch = self.supervisor.snapshot(now).epoch;
        self.incidents
            .record(component, object, category, epoch, now);
    }
    fn fail(&mut self, error: Error, now: u64) {
        if self.fatal.is_none() {
            self.fatal = Some(error);
            self.first.get_or_insert(error);
            self.phase = Phase::Stopping;
            self.supervisor.update(now, Signal::Hard);
            self.record(Component::Store, "authority", Category::Failure, now);
            self.durable = false;
            alert(b"storage: writer disabled; reconcile pending commands on reopen\n");
        }
    }
    fn slot(&mut self, limits: [usize; 3], lane: Lane) -> Result<usize> {
        if self.phase != Phase::Ready {
            return Err(Error::Stopped);
        }
        let slot = if self.occupied[0] < limits[0] {
            0
        } else {
            lane as usize
        };
        if self.occupied[slot] >= limits[slot] {
            self.rejections = self.rejections.saturating_add(1);
            return Err(Error::Busy);
        }
        Ok(slot)
    }
}
struct Shared {
    readers: Arc<ReaderHealth>,
    lease: Lease,
    identity: Identity,
    admin: String,
    config: Config,
    limits: [usize; 3],
    start: Instant,
    state: Mutex<State>,
    changed: Condvar,
    observation: Box<dyn Fn() -> Option<crate::trace::Health> + Send + Sync>,
}
impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn now(&self) -> u64 {
        millis(self.start.elapsed())
    }

    fn bind(store: &Store, root: PathBuf, config: Config) -> Result<Self> {
        let limits = config.limits()?;
        let lease = Lease {
            lock: Lease::inspect(&root)?,
            root,
        };
        let status = store.status()?;
        let identity = Identity {
            domain_id: status.domain_id,
            restore_epoch: status.restore_epoch,
            takeover_id: status.takeover_id,
        };
        let admin = Store::diagnostic_role(&lease.root, &identity)?;
        let ttl = millis(config.ttl);
        let supervisor = match lease.marker().try_exists() {
            Ok(false) => Supervisor::new(false, true, ttl, false),
            _ => Supervisor::restore(&lease.marker(), ttl)
                .unwrap_or_else(|_| Supervisor::new(false, true, ttl, true)),
        };
        // An interrupted session cannot assert that a prior fault cleared.
        // Only a clean close replaces this conservative restart marker.
        let prior_gap = supervisor.snapshot(0).reason != "startup";
        let durable = lease.current() && supervisor.mark_open(&lease.marker()).is_ok();
        let free = crate::trace::sample(&lease.root).ok().map(|s| s.0);
        let readers = store.io.reader_health().clone();
        readers.lock().bind(supervisor.snapshot(0).boot, ttl);
        let state = State {
            phase: Phase::Ready,
            #[cfg(test)]
            paused: false,
            waiting: VecDeque::new(),
            occupied: [0; 3],
            bytes: 0,
            active: None,
            active_key: None,
            prior_gap,
            completed: 0,
            failed: 0,
            rejections: 0,
            first: None,
            fatal: None,
            supervisor,
            incidents: DiagnosticLog::default(),
            wal: None,
            free,
            durable,
        };
        Ok(Self {
            readers,
            lease,
            identity,
            admin,
            config,
            limits,
            start: Instant::now(),
            state: Mutex::new(state),
            changed: Condvar::new(),
            observation: Box::new(store.trace().health_reader()),
        })
    }

    fn take(&self) -> Option<Item> {
        let mut state = self.lock();
        loop {
            if state.fatal.is_some() {
                return None;
            }
            #[cfg(test)]
            let paused = state.paused && state.phase == Phase::Ready;
            #[cfg(not(test))]
            let paused = false;
            if !paused && let Some(item) = state.waiting.pop_front() {
                state.occupied[item.slot] -= 1;
                state.bytes -= item.bytes;
                state.active = Some(Instant::now());
                state.active_key = Some(item.object.clone());
                return Some(item);
            }
            if state.phase != Phase::Ready {
                return None;
            }
            state = self.changed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
    }
    fn run(&self, store: Store) {
        while let Some(item) = self.take() {
            #[cfg(test)]
            self.config.observe("before_dispatch");
            let held = self.lease.current();
            if !held {
                self.lock().fail(Error::Domain, self.now());
            }
            let dispatch = self.lock().fatal.is_none();
            let outcome = (item.dispatch)(dispatch.then_some(&store));
            // A foreign backup is rejected as Domain. It must not disable
            // the authoritative store. Check the real connection, including
            // its stopped flag and lease, before treating this as local.
            let bad_candidate = matches!(item.operation, Operation::Repair)
                && outcome.error == Some(Error::Domain)
                && store.status().is_ok();
            let wal = store.wal_observation();
            {
                let mut state = self.lock();
                let now = self.now();
                state.active = None;
                if outcome.error != Some(Error::Unknown) {
                    state.active_key = None;
                }
                state.wal = wal;
                if let Some(error) = outcome.error {
                    state.first.get_or_insert(error);
                    state.failed = state.failed.saturating_add(1);
                    if !bad_candidate
                        && matches!(
                            error,
                            Error::Domain | Error::Unknown | Error::Storage | Error::Stopped
                        )
                    {
                        state.fail(error, now)
                    }
                    if !matches!(item.operation, Operation::Read) {
                        state.record(Component::Writer, &item.object, Category::Failure, now);
                    }
                } else if matches!(item.operation, Operation::Mutation) {
                    state.completed = state.completed.saturating_add(1);
                    let backlog = !state.waiting.is_empty();
                    let before = state.supervisor.snapshot(now);
                    let after = state.supervisor.update(
                        now,
                        Signal::Actual {
                            success: true,
                            backlog,
                            advanced: true,
                        },
                    );
                    if after.recoveries > before.recoveries {
                        state.record(Component::Store, "authority", Category::Recovery, now);
                    }
                }
            }
            (outcome.reply)();
        }
        // No filesystem work under the control lock.
        let supervisor = self.lock().supervisor.clone();
        let durable = self.lease.current() && supervisor.persist(&self.lease.marker()).is_ok();
        self.lock().durable = durable;
        drop(store);
        #[cfg(test)]
        self.config.observe("writer_stopped");
    }

    fn finish(&self, panic: bool) {
        let mut state = self.lock();
        if panic {
            state.fail(Error::Unknown, self.now());
        }
        state.active = None;
        state.phase = if state.fatal.is_some() {
            Phase::Failed
        } else {
            Phase::Closed
        };
        state.bytes = 0;
        state.occupied = [0; 3];
        let pending = std::mem::take(&mut state.waiting);
        self.changed.notify_all();
        drop(state);
        // This work demonstrably never reached the Store. An active
        // command interrupted by a panic instead disconnects as Unknown.
        for item in pending {
            ((item.dispatch)(None).reply)();
        }
    }
}

// A single bounded mailbox per read path. Timeouts cannot create an
// unbounded collection of detached queries or starve receipt resolution.
type Read = Box<dyn FnOnce() + Send>;
fn reader(name: &str) -> Result<SyncSender<Read>> {
    let (tx, rx) = mpsc::sync_channel::<Read>(1);
    thread::Builder::new().name(name.into()).spawn(move || {
        while let Ok(query) = rx.recv() {
            query()
        }
    })?;
    Ok(tx)
}
fn query<T: Send + 'static>(
    tx: &SyncSender<Read>,
    timeout: Duration,
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    let (reply, rx) = mpsc::sync_channel(1);
    tx.try_send(Box::new(move || {
        let _ = reply.send(work());
    }))
    .map_err(|_| Error::Unknown)?;
    rx.recv_timeout(timeout).map_err(|_| Error::Unknown)?
}

pub struct Queue {
    shared: Arc<Shared>,
    probes: SyncSender<Read>,
    receipts: SyncSender<Read>,
}
impl std::fmt::Debug for Queue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Queue")
            .field("control", &self.control())
            .finish()
    }
}
impl Queue {
    pub fn open(path: &Path, config: Config) -> Result<Self> {
        config.limits()?;
        let path = path.to_owned();
        let probes = reader("store-probe")?;
        let receipts = reader("store-receipt")?;
        let (ready, rx) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("store-writer".into())
            .spawn(move || {
                let opened = Store::open(&path).and_then(|store| {
                    store.require_ready()?;
                    #[cfg(test)]
                    config.observe("writer_started");
                    store.io.reopen_calls()?;
                    let shared = Arc::new(Shared::bind(&store, path.canonicalize()?, config)?);
                    let target = Arc::downgrade(&shared);
                    store
                        .io
                        .reader_health()
                        .subscribe(move |key, category, epoch| {
                            if let Some(shared) = target.upgrade() {
                                shared.lock().incidents.record(
                                    Component::Reader,
                                    key,
                                    category,
                                    epoch,
                                    shared.now(),
                                );
                            }
                        });
                    Ok((store, shared))
                });
                let (store, shared) = match opened {
                    Ok(pair) => pair,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return;
                    }
                };
                if ready.send(Ok(Arc::clone(&shared))).is_err() {
                    return;
                }
                let run =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shared.run(store)));
                shared.finish(run.is_err());
            })?;
        Ok(Self {
            shared: rx.recv().map_err(|_| Error::Unknown)??,
            probes,
            receipts,
        })
    }
}

impl Shared {
    fn admission(&self, lane: Lane) -> Result<(MutexGuard<'_, State>, usize)> {
        let held = self.lease.current();
        let mut state = self.lock();
        if state.phase != Phase::Ready {
            return Err(Error::Stopped);
        }
        if !held {
            state.fail(Error::Domain, self.now());
            self.changed.notify_all();
            return Err(Error::Stopped);
        }
        let slot = state.slot(self.limits, lane)?;
        Ok((state, slot))
    }
    fn enqueue<T: Send + 'static>(
        &self,
        lane: Lane,
        operation: Operation,
        key: &str,
        bytes: usize,
        work: impl FnOnce(&Store) -> Result<T> + Send + 'static,
    ) -> Result<Receiver<Result<T>>> {
        let (tx, rx) = mpsc::sync_channel(1);
        let object = digest(key.as_bytes());
        let dispatch = Box::new(move |store: Option<&Store>| {
            let result = store.ok_or(Error::Stopped).and_then(work);
            Completion {
                error: result.as_ref().err().copied(),
                reply: Box::new(move || {
                    let _ = tx.send(result);
                }),
            }
        });
        let (mut state, slot) = self.admission(lane)?;
        state.bytes = state.bytes.checked_add(bytes).ok_or(Error::Busy)?;
        state.occupied[slot] += 1;
        state.waiting.push_back(Item {
            operation,
            enqueued: Instant::now(),
            slot,
            bytes,
            object,
            dispatch,
        });
        self.changed.notify_one();
        Ok(rx)
    }

    fn call<T: Send + 'static>(
        &self,
        job: CallJob,
        key: &str,
        bytes: usize,
        work: impl FnOnce(&Store) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (lane, op) = match job {
            CallJob::Prepare | CallJob::Begin | CallJob::Renew => {
                (Lane::Normal, Operation::Mutation)
            }
            CallJob::Finish | CallJob::Control | CallJob::Meter => {
                (Lane::Receipt, Operation::Mutation)
            }
            CallJob::Read => (Lane::Receipt, Operation::Read),
        };
        // Dropping a timed-out reply never cancels a write or reissues a permit.
        self.enqueue(lane, op, key, bytes, work)?
            .recv_timeout(self.config.ttl)
            .map_err(|_| Error::Unknown)?
    }
}

impl Queue {
    pub(crate) fn call_job<T: Send + 'static>(
        &self,
        job: CallJob,
        key: &str,
        bytes: usize,
        work: impl FnOnce(&Store) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        self.shared.call(job, key, bytes, work)
    }

    /// A pending permit does not own the writer, its lease or a Store.
    /// Recheck the live connection on its owning thread before transport.
    pub(crate) fn call_guard(
        &self,
        check: impl Fn(&Store) -> Result<bool> + Send + Sync + 'static,
    ) -> Box<dyn Fn() -> bool + Send> {
        let writer = Arc::downgrade(&self.shared);
        let check = Arc::new(check);
        Box::new(move || {
            writer.upgrade().is_some_and(|shared| {
                let check = Arc::clone(&check);
                shared.call(CallJob::Read, "call_guard", 0, move |store| {
                    store.require_ready()?;
                    check(store)
                }) == Ok(true)
                    && shared.lease.current()
                    && shared.lock().phase == Phase::Ready
            })
        })
    }

    fn enqueue<T: Send + 'static>(
        &self,
        lane: Lane,
        operation: Operation,
        key: &str,
        bytes: usize,
        work: impl FnOnce(&Store) -> Result<T> + Send + 'static,
    ) -> Result<Receiver<Result<T>>> {
        self.shared.enqueue(lane, operation, key, bytes, work)
    }

    pub fn submit(
        &self,
        lane: Lane,
        credential: &str,
        key: &str,
        text: &str,
        attachment: Option<&[u8]>,
    ) -> Result<Ticket> {
        self.submit_with(lane, credential, key, || {
            Ok((text.to_owned(), attachment.map(<[u8]>::to_vec)))
        })
    }

    /// The host may have to read an attachment or prepare expensive data.
    /// No seat, write lock on SQLite, or control mutex is held during this
    /// callback. The admission and role checks that follow remain mandatory.
    pub fn submit_with(
        &self,
        lane: Lane,
        credential: &str,
        key: &str,
        prepare: impl FnOnce() -> Result<(String, Option<Vec<u8>>)>,
    ) -> Result<Ticket> {
        drop(self.shared.admission(lane)?);
        #[cfg(test)]
        self.shared.config.observe("before_prepare");
        let (text, attachment) = prepare()?;
        CommandId::new(key)?;
        let change = crate::domain::decide(&text, attachment.as_deref())?;
        let bytes =
            credential.len() + key.len() + text.len() + attachment.as_ref().map_or(0, Vec::len);
        let (token, id) = (credential.to_owned(), key.to_owned());
        self.enqueue(lane, Operation::Mutation, key, bytes, move |store| {
            store
                .authenticate(&token)?
                .append_prepared(&id, &text, attachment.as_deref(), &change)
        })
        .map(Ticket)
    }

    /// Host-authored entries, including corrections, are serialized by
    /// exactly the same writer as withdrawals. Authorization, references
    /// and dependencies are rechecked at installation by the Log port.
    pub fn append_events(&self, credential: &str, key: &str, entries: &[Entry]) -> Result<Ticket> {
        drop(self.shared.admission(Lane::Normal)?);
        #[cfg(test)]
        self.shared.config.observe("before_prepare");
        let bytes = credential.len()
            + key.len()
            + serde_json::to_vec(entries)
                .map_err(|_| Error::Invalid)?
                .len();
        let (token, id, entries) = (credential.to_owned(), key.to_owned(), entries.to_vec());
        self.enqueue(
            Lane::Normal,
            Operation::Mutation,
            key,
            bytes,
            move |store| store.append_events(&token, &id, &entries),
        )
        .map(Ticket)
    }

    pub fn withdraw(
        &self,
        credential: &str,
        key: &str,
        source: &SourceId,
        expected_rev: u64,
        reason: &str,
    ) -> Result<Ticket> {
        drop(self.shared.admission(Lane::Normal)?);
        #[cfg(test)]
        self.shared.config.observe("before_prepare");
        let bytes = credential.len() + key.len() + source.0.len() + reason.len();
        let (token, id, source, reason) = (
            credential.to_owned(),
            key.to_owned(),
            source.clone(),
            reason.to_owned(),
        );
        self.enqueue(
            Lane::Normal,
            Operation::Mutation,
            key,
            bytes,
            move |store| {
                store
                    .authenticate(&token)?
                    .withdraw(&id, &source, expected_rev, &reason)
            },
        )
        .map(Ticket)
    }

    pub fn read(
        &self,
        credential: &str,
        source: &SourceId,
        offset: usize,
        max: usize,
        timeout: Duration,
    ) -> Result<Page> {
        self.page(credential, source, false, offset, max, timeout)
    }

    pub fn read_binary(
        &self,
        credential: &str,
        source: &SourceId,
        offset: usize,
        max: usize,
        timeout: Duration,
    ) -> Result<Page> {
        self.page(credential, source, true, offset, max, timeout)
    }

    fn page(
        &self,
        credential: &str,
        source: &SourceId,
        attachment: bool,
        offset: usize,
        max: usize,
        timeout: Duration,
    ) -> Result<Page> {
        let key = ReaderHealth::key(source, attachment);
        let bytes = credential.len() + source.0.len();
        let (token, source) = (credential.to_owned(), source.clone());
        self.enqueue(Lane::Normal, Operation::Read, &key, bytes, move |store| {
            let actor = store.authenticate(&token)?;
            if attachment {
                actor.read_binary(&source, offset, max)
            } else {
                actor.read(&source, offset, max)
            }
        })?
        .recv_timeout(timeout)
        .map_err(|_| Error::Unknown)?
    }

    /// A verified installation is a probe only. A fresh, authorized page
    /// of this same source and role is still required for recovery.
    pub fn repair(
        &self,
        credential: &str,
        backup: Arc<Backup>,
        source: &SourceId,
        attachment: bool,
        timeout: Duration,
    ) -> Result<()> {
        let key = ReaderHealth::key(source, attachment);
        let bytes = credential.len() + source.0.len();
        let (token, source) = (credential.to_owned(), source.clone());
        self.enqueue(Lane::Normal, Operation::Repair, &key, bytes, move |store| {
            store
                .authenticate(&token)?
                .repair(&backup, &source, attachment)
        })?
        .recv_timeout(timeout)
        .map_err(|_| Error::Unknown)?
    }

    /// Same immutable management role as diagnose. This view neither
    /// reads CAS nor grants permission to read or repair it.
    pub fn object_health(
        &self,
        admin_token: &str,
        source: &SourceId,
        attachment: bool,
    ) -> Result<Option<ObjectHealth>> {
        if digest(admin_token.as_bytes()) != self.shared.admin {
            return Err(Error::Denied);
        }
        self.shared.readers.status(source, attachment)
    }

    /// Normal (non-control) enumeration uses the active WAL admission
    /// decision on the same Store as checkpointing. Independent process
    /// status and receipt checks do not consume this budget.
    pub fn list(
        &self,
        credential: &str,
        filter: &Filter,
        limit: usize,
        cursor: Option<&str>,
        timeout: Duration,
    ) -> Result<ListPage> {
        let bytes = credential.len()
            + cursor.map_or(0, str::len)
            + serde_json::to_vec(filter)
                .map_err(|_| Error::Invalid)?
                .len();
        let (token, filter, cursor) = (
            credential.to_owned(),
            filter.clone(),
            cursor.map(str::to_owned),
        );
        self.enqueue(Lane::Normal, Operation::List, "list", bytes, move |store| {
            store
                .authenticate(&token)?
                .list(&filter, limit, cursor.as_deref())
        })?
        .recv_timeout(timeout)
        .map_err(|_| Error::Unknown)?
    }

    pub fn checkpoint(&self, timeout: Duration) -> Result<WalSample> {
        self.enqueue(
            Lane::Normal,
            Operation::Checkpoint,
            "checkpoint",
            0,
            Store::checkpoint,
        )?
        .recv_timeout(timeout)
        .map_err(|_| Error::Unknown)?
    }

    #[cfg(test)]
    pub fn pause(&self, paused: bool) {
        self.shared.lock().paused = paused;
        self.shared.changed.notify_all();
    }

    fn begin_stop(&self) {
        let mut state = self.shared.lock();
        if state.phase == Phase::Ready {
            state.phase = Phase::Stopping;
        }
        self.shared.changed.notify_all();
    }
    pub fn stop(&self, timeout: Duration) -> Result<()> {
        self.begin_stop();
        let (mut state, _) = self
            .shared
            .changed
            .wait_timeout_while(self.shared.lock(), timeout, |s| s.phase == Phase::Stopping)
            .unwrap_or_else(|e| e.into_inner());
        match state.phase {
            Phase::Closed => Ok(()),
            Phase::Failed => Err(state.fatal.unwrap_or(Error::Unknown)),
            _ => {
                state.record(
                    Component::Writer,
                    "stop",
                    Category::Timeout,
                    self.shared.now(),
                );
                alert(b"storage: stop timeout; pending outcomes unknown\n");
                Err(Error::Unknown)
            }
        }
    }

    pub fn supervisor(&self) -> HealthSnapshot {
        self.shared.lock().supervisor.snapshot(self.shared.now())
    }

    pub fn control(&self) -> ControlStatus {
        let trace = (self.shared.observation)();
        let state = self.shared.lock();
        let health = state.supervisor.snapshot(self.shared.now());
        ControlStatus {
            phase: state.phase,
            version: 1,
            ready: state.phase == Phase::Ready,
            domain_id: self.shared.identity.domain_id.clone(),
            restore_epoch: self.shared.identity.restore_epoch,
            takeover_id: self.shared.identity.takeover_id.clone(),
            capacity: self.shared.config.capacity,
            occupied: state.occupied,
            pending: state
                .active_key
                .iter()
                .chain(state.waiting.iter().map(|i| &i.object))
                .take(128)
                .cloned()
                .collect(),
            pending_total: state.waiting.len() + usize::from(state.active_key.is_some()),
            prior_gap: state.prior_gap,
            active: state.active.is_some(),
            active_for: state.active.map(|start| start.elapsed()),
            depth: state.waiting.len(),
            oldest: state
                .waiting
                .front()
                .map_or(Duration::ZERO, |item| item.enqueued.elapsed()),
            bytes: state.bytes,
            rejections: state.rejections,
            completed: state.completed,
            failed: state.failed,
            boot: health.boot.clone(),
            first: state.first,
            health,
            wal: state.wal,
            trace_impaired: trace.is_none_or(|t| t.impaired),
        }
    }

    /// Probe from a short read-only snapshot. A late answer is discarded.
    pub fn probe(&self, timeout: Duration) -> Result<Status> {
        let shared = Arc::clone(&self.shared);
        let result = query(&self.probes, timeout, move || {
            #[cfg(test)]
            shared.config.observe("probe");
            let status = Store::snapshot(&shared.lease.root)?;
            if status.domain_id != shared.identity.domain_id
                || status.restore_epoch != shared.identity.restore_epoch
                || status.takeover_id != shared.identity.takeover_id
            {
                return Err(Error::Domain);
            }
            let free = crate::trace::sample(&shared.lease.root).ok().map(|s| s.0);
            Ok((status, free))
        });
        let mut state = self.shared.lock();
        let now = self.shared.now();
        match result {
            Ok((status, free)) => {
                state.free = free;
                if state.phase == Phase::Ready {
                    // A snapshot can succeed even while the writer has not
                    // moved for an entire health lease.
                    let progressing = state
                        .active
                        .is_none_or(|start| start.elapsed() < self.shared.config.ttl);
                    state.supervisor.update(now, Signal::Probe(progressing));
                }
                Ok(status)
            }
            Err(error) => {
                state.first.get_or_insert(error);
                state.free = None;
                if state.phase == Phase::Ready {
                    state.supervisor.update(now, Signal::Probe(false));
                }
                state.record(
                    Component::Probe,
                    "read",
                    if error == Error::Unknown {
                        Category::Timeout
                    } else {
                        Category::Failure
                    },
                    now,
                );
                alert(b"storage: independent probe unavailable\n");
                Err(error)
            }
        }
    }

    /// Authorized status only, not replay. A miss during a pending write
    /// says nothing about whether that write will subsequently commit.
    pub fn committed(&self, credential: &str, key: &str, timeout: Duration) -> Result<bool> {
        if key.is_empty() {
            return Err(Error::Invalid);
        }
        let shared = Arc::clone(&self.shared);
        let (hash, key) = (digest(credential.as_bytes()), key.to_owned());
        query(&self.receipts, timeout, move || {
            Store::committed(
                &shared.lease.root,
                &shared.identity,
                &hash,
                CommandId::new(&key)?,
            )
        })
    }

    pub fn diagnose(
        &self,
        admin_token: &str,
        cursor: Option<&Cursor>,
        limit: usize,
    ) -> Result<Report> {
        if digest(admin_token.as_bytes()) != self.shared.admin {
            return Err(Error::Denied);
        }
        let trace = (self.shared.observation)();
        let state = self.shared.lock();
        let health = state.supervisor.snapshot(self.shared.now());
        let mut report = state.incidents.page(
            &health,
            self.shared.now(),
            millis(self.shared.config.ttl),
            cursor,
            limit,
        )?;
        let first = state.incidents.first();
        let (damaged, gap, stored) = {
            let damage = self.shared.readers.lock();
            (damage.count(), damage.gap, damage.durable)
        };
        let (fatal, depth, prior_gap) = (state.fatal, state.waiting.len(), state.prior_gap);
        let (wal, free, durable, phase) = (state.wal, state.free, state.durable, state.phase);
        drop(state);
        let limits = crate::trace::Limits::default();
        report.add("version", Some(1), "control");
        report.add(
            "domain_id",
            Some(&self.shared.identity.domain_id),
            "control",
        );
        report.add(
            "restore_epoch",
            Some(self.shared.identity.restore_epoch),
            "control",
        );
        report.add(
            "takeover_id",
            Some(&self.shared.identity.takeover_id),
            "control",
        );
        report.add("component", Some("store"), "supervisor");
        report.add("epoch", Some(health.epoch), "supervisor");
        report.add("state", Some(format!("{:?}", health.state)), "supervisor");
        report.add("phase", Some(format!("{phase:?}")), "control");
        report.add("ready", Some(phase == Phase::Ready), "control");
        report.add("authority_fault", fatal, "control");
        report.add("queue_depth", Some(depth), "control");
        report.add(
            "damaged_objects",
            (!gap).then_some(damaged),
            "object_health",
        );
        report.add("damage_gap", Some(gap), "object_health");
        report.add(
            "damage_marker",
            Some(if stored { "persistent" } else { "process_only" }),
            "object_health",
        );
        report.add("prior_gap", Some(prior_gap), "control");
        report.add("boot", Some(health.boot), "supervisor");
        report.add("reason", Some(health.reason), "supervisor");
        report.add("first_event", first, "diagnose");
        report.add("affected", Some("domain_writes"), "control");
        report.add("next_probe", Some("probe"), "supervisor");
        report.add("observed_at", Some(health.observed_at), "supervisor");
        report.add("valid_until", Some(health.valid_until), "supervisor");
        report.add("recoveries", Some(health.recoveries), "supervisor");
        report.add("alternative", Some("snapshot"), "control");
        report.add("next_action", Some("reconcile_original_key"), "control");
        report.add(
            "fault_marker",
            Some(if durable {
                "persistent"
            } else {
                "process_only"
            }),
            "supervisor",
        );
        report.add("free_bytes", free, "probe");
        report.add("low", Some(limits.low), "observation");
        report.add("high", Some(limits.high), "observation");
        report.add(
            "batch_bytes",
            trace.as_ref().and_then(|s| s.batch_bytes),
            "observation",
        );
        report.add("batch_budget", Some(limits.budget), "observation");
        report.add(
            "observation_gap",
            trace
                .as_ref()
                .filter(|s| s.unassigned == 0)
                .map(|s| s.pending_loss),
            "observation",
        );
        report.add(
            "observation_impaired",
            trace.as_ref().map(|s| s.impaired),
            "observation",
        );
        report.add(
            "reader_age",
            wal.and_then(|w| w.oldest_local_reader_ms),
            "checkpoint",
        );
        report.add("wal_pages", wal.map(|w| w.sample.pages), "checkpoint");
        report.add(
            "checkpointed_pages",
            wal.map(|w| w.sample.checkpointed),
            "checkpoint",
        );
        report.add("busy", wal.map(|w| w.sample.busy), "checkpoint");
        report.add(
            "wal_generation",
            wal.map(|w| w.sample.generation),
            "checkpoint",
        );
        report.add("wal_advanced", wal.and_then(|w| w.advanced), "checkpoint");
        report.add("wal_backlog", wal.map(|w| w.backlog), "checkpoint");
        Ok(report)
    }
}
impl Drop for Queue {
    fn drop(&mut self) {
        self.begin_stop();
    }
}
