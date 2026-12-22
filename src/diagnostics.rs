//! Independent health and diagnostics. None of these records authorizes a
//! write, acknowledges an input or establishes a command's outcome.
use crate::types::{Identity, Result, digest, random_id};
use crate::{Error, Status, Store};
use serde::Serialize;
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartMode {
    New,
    Reopen,
    Upgrade,
    OfflineRestore,
}

#[derive(Debug)]
pub struct Startup {
    pub mode: StartMode,
    pub boot: String,
    pub status: Option<Status>,
    pub error: Option<Error>,
    pub ready: bool,
}

/// A startup symptom is visible even if the database is unavailable. Never
/// initialize or take a lock here. Only a successful writer open can be ready.
pub fn inspect_start(path: &Path, mode: StartMode) -> Startup {
    let mut outcome = Startup {
        mode,
        boot: random_id(),
        status: None,
        error: None,
        ready: false,
    };
    if mode == StartMode::New {
        match path.read_dir() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Ok(mut entries) => {
                if entries.next().is_some() {
                    outcome.error = Some(Error::Domain)
                }
            }
            Err(_) => outcome.error = Some(Error::Storage),
        }
        return outcome;
    }
    match Store::snapshot(path) {
        Ok(s) => outcome.status = Some(s),
        Err(e) => outcome.error = Some(e),
    }
    outcome
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum State {
    Disabled,
    Unknown,
    Healthy,
    Degraded,
    Recovering,
}

#[derive(Clone, Debug, Serialize)]
pub struct HealthSnapshot {
    pub state: State,
    pub epoch: u64,
    pub boot: String,
    pub observed_at: u64,
    pub valid_until: u64,
    pub reason: &'static str,
    pub recoveries: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum Signal {
    Enabled(bool),
    Probe(bool),
    Hard,
    Retry {
        remaining: u32,
    },
    Lag {
        elapsed_ms: u64,
        limit_ms: u64,
        advanced: bool,
    },
    Actual {
        success: bool,
        backlog: bool,
        advanced: bool,
    },
}

/// The health lease comes from the last successful probe. An unrelated
/// write or an observed lag cannot renew that lease. Expiry obscures the
/// old result but never erases a previous failure.
#[derive(Clone, Debug)]
pub struct Supervisor {
    snapshot: HealthSnapshot,
    optional: bool,
    fault: Option<&'static str>,
    ttl: u64,
}
impl Supervisor {
    pub fn new(optional: bool, enabled: bool, ttl_ms: u64, prior_fault: bool) -> Self {
        let state = if optional && !enabled {
            State::Disabled
        } else {
            State::Unknown
        };
        Self {
            snapshot: HealthSnapshot {
                state,
                epoch: 1,
                boot: random_id(),
                observed_at: 0,
                valid_until: 0,
                reason: if prior_fault {
                    "prior_fault"
                } else {
                    "startup"
                },
                recoveries: 0,
            },
            optional,
            fault: prior_fault.then_some("prior_fault"),
            ttl: ttl_ms,
        }
    }
    pub fn snapshot(&self, now_ms: u64) -> HealthSnapshot {
        let mut s = self.snapshot.clone();
        if !matches!(s.state, State::Disabled | State::Unknown) && now_ms >= s.valid_until {
            s.state = State::Unknown;
            s.reason = "expired";
            s.epoch = s.epoch.saturating_add(1);
        }
        s
    }
    fn transition(&mut self, state: State, reason: &'static str) {
        if self.snapshot.state != state {
            self.snapshot.epoch = self.snapshot.epoch.saturating_add(1);
        }
        self.snapshot.state = state;
        self.snapshot.reason = reason;
    }
    fn degrade(&mut self, now_ms: u64, reason: &'static str) {
        self.fault = Some(reason);
        self.snapshot.valid_until = now_ms.saturating_add(self.ttl);
        self.transition(State::Degraded, reason);
    }
    pub fn update(&mut self, now_ms: u64, signal: Signal) -> HealthSnapshot {
        if now_ms < self.snapshot.observed_at {
            return self.snapshot(self.snapshot.observed_at);
        }
        self.snapshot = self.snapshot(now_ms);
        self.snapshot.observed_at = now_ms;
        match signal {
            Signal::Enabled(false) if self.optional => self.transition(State::Disabled, "disabled"),
            Signal::Enabled(true) if self.snapshot.state == State::Disabled => {
                self.transition(State::Unknown, "enabled")
            }
            _ if self.snapshot.state == State::Disabled => (),
            Signal::Hard => self.degrade(now_ms, "hard_failure"),
            Signal::Retry { remaining: 0 } => self.degrade(now_ms, "retry_exhausted"),
            Signal::Retry { .. } => self.snapshot.reason = "retry_left",
            Signal::Lag {
                elapsed_ms,
                limit_ms,
                advanced: false,
            } if elapsed_ms > limit_ms => self.degrade(now_ms, "over_deadline"),
            Signal::Lag { advanced: true, .. } => self.snapshot.reason = "progressing",
            Signal::Lag { .. } => self.snapshot.reason = "within_deadline",
            Signal::Probe(true) => {
                self.snapshot.valid_until = now_ms.saturating_add(self.ttl);
                if self.fault.is_some() {
                    self.transition(State::Recovering, "verify_actual")
                } else {
                    self.transition(State::Healthy, "probe_ok")
                }
            }
            Signal::Probe(false) if self.fault.is_some() => self.degrade(now_ms, "probe_failed"),
            Signal::Probe(false) => self.transition(State::Unknown, "probe_pending"),
            Signal::Actual { success: false, .. } => self.degrade(now_ms, "actual_failed"),
            Signal::Actual {
                success: true,
                backlog,
                advanced,
            } if self.snapshot.state == State::Recovering && (!backlog || advanced) => {
                self.fault = None;
                self.snapshot.recoveries = self.snapshot.recoveries.saturating_add(1);
                self.transition(State::Healthy, "recovered");
            }
            _ => (),
        }
        self.snapshot(now_ms)
    }

    pub(crate) fn mark_open(&self, path: &Path) -> Result<()> {
        let mut marker = self.clone();
        marker.fault.get_or_insert("prior_fault");
        marker.persist(path)
    }
    /// Stores a redacted fault and reason together in a host-owned slot.
    /// An I/O error leaves the fault visible in memory; it is not clearance.
    pub fn persist(&self, path: &Path) -> Result<()> {
        // Never replace an unrelated file in a host-supplied slot.
        match path.symlink_metadata() {
            Ok(meta) if meta.is_file() => {
                Self::restore(path, self.ttl)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return Err(Error::Domain),
        }
        let reason = self.fault.unwrap_or("clear");
        write_marker(path, format!("v1:{reason}\n").as_bytes())
    }
    pub fn restore(path: &Path, ttl_ms: u64) -> Result<Self> {
        let mut s = String::new();
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        if !file.metadata()?.is_file() {
            return Err(Error::Domain);
        }
        file.take(128).read_to_string(&mut s)?;
        let mut supervisor = Self::new(false, true, ttl_ms, s != "v1:clear\n");
        if let Some(reason) = [
            "hard_failure",
            "actual_failed",
            "probe_failed",
            "retry_exhausted",
            "over_deadline",
            "prior_fault",
        ]
        .into_iter()
        .find(|reason| s == format!("v1:{reason}\n"))
        {
            supervisor.fault = Some(reason);
            supervisor.snapshot.reason = reason;
        } else if supervisor.fault.is_some() {
            return Err(Error::Domain);
        }
        Ok(supervisor)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Component {
    Store,
    Observation,
    Writer,
    Probe,
    Reader,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Category {
    Failure,
    Timeout,
    Unavailable,
    Recovery,
}
#[derive(Clone, Debug, Serialize)]
pub struct Incident {
    pub component: Component,
    pub object: String,
    pub category: Category,
    pub epoch: u64,
    pub first: u64,
    pub last: u64,
    pub count: u64,
}
#[derive(Default)]
pub struct DiagnosticLog {
    events: VecDeque<Incident>,
    revision: u64,
    lost: u64,
    first: Option<u64>,
}
impl DiagnosticLog {
    pub fn record(
        &mut self,
        component: Component,
        object: &str,
        category: Category,
        epoch: u64,
        now_ms: u64,
    ) {
        self.first.get_or_insert(now_ms);
        self.revision = self.revision.saturating_add(1);
        let object = digest(object.as_bytes());
        if let Some(item) = self.events.iter_mut().find(|e| {
            e.object == object
                && e.component == component
                && e.category == category
                && e.epoch == epoch
        }) {
            item.last = item.last.max(now_ms);
            item.count = item.count.saturating_add(1);
            return;
        }
        if self.events.len() == 256 {
            self.lost = self.lost.saturating_add(1);
            self.events.pop_front();
        }
        self.events.push_back(Incident {
            component,
            object,
            category,
            epoch,
            first: now_ms,
            last: now_ms,
            count: 1,
        });
    }
    pub(crate) fn first(&self) -> Option<u64> {
        self.first
    }
    pub fn events(&self) -> Vec<Incident> {
        self.events.iter().cloned().collect()
    }
    pub(crate) fn page(
        &self,
        health: &HealthSnapshot,
        now: u64,
        ttl: u64,
        cursor: Option<&Cursor>,
        limit: usize,
    ) -> Result<Report> {
        if !(1..=128).contains(&limit) {
            return Err(Error::Invalid);
        }
        let offset = if let Some(c) = cursor {
            if c.boot != health.boot
                || c.revision != self.revision
                || c.epoch != health.epoch
                || now >= c.expires
            {
                return Err(Error::ResyncRequired);
            }
            c.offset
        } else {
            0
        };
        let incidents: Vec<_> = self
            .events
            .iter()
            .skip(offset)
            .take(limit)
            .cloned()
            .collect();
        let end = offset + incidents.len();
        let next = (end < self.events.len()).then(|| Cursor {
            boot: health.boot.clone(),
            epoch: health.epoch,
            expires: cursor.map_or_else(|| now.saturating_add(ttl), |c| c.expires),
            revision: self.revision,
            offset: end,
        });
        Ok(Report {
            incidents,
            next,
            fields: Vec::new(),
            lost: self.lost,
        })
    }
}
#[derive(Clone, Debug, Serialize)]
pub struct Cursor {
    boot: String,
    epoch: u64,
    expires: u64,
    revision: u64,
    offset: usize,
}
#[derive(Debug, Serialize)]
pub struct Field {
    pub name: &'static str,
    pub value: Option<String>,
    pub reason: Option<&'static str>,
    pub owner: &'static str,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub fields: Vec<Field>,
    pub incidents: Vec<Incident>,
    pub next: Option<Cursor>,
    pub lost: u64,
}
impl Report {
    pub(crate) fn add(
        &mut self,
        name: &'static str,
        value: Option<impl ToString>,
        owner: &'static str,
    ) {
        self.fields.push(Field {
            name,
            owner,
            reason: value.is_none().then_some("no_current_sample"),
            value: value.map(|v| v.to_string()),
        })
    }
    /// Projection producers may lose one field independently at any time.
    /// Do not turn an unavailable field into an inferred zero.
    pub fn omit(&mut self, name: &str) {
        if let Some(f) = self.fields.iter_mut().find(|f| f.name == name) {
            f.value = None;
            f.reason = Some("unavailable");
        }
    }
}

fn write_marker(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or(Error::Invalid)?;
    let tmp = dir.join(format!(".health-{}", random_id()));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)?;
        File::open(dir)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

/// This health lease covers one authorized source and one role. Neither
/// equal bytes under another identity nor a store probe can renew it.
#[derive(Debug, Clone, Serialize)]
pub struct ObjectHealth {
    pub object: String,
    pub attachment: bool,
    pub cause: &'static str,
    pub health: HealthSnapshot,
}

#[derive(Clone, Copy, Serialize, serde::Deserialize)]
enum Cause {
    Missing,
    Corrupt,
}
impl Cause {
    fn label(self) -> &'static str {
        match self {
            Self::Missing => "missing_object",
            Self::Corrupt => "corrupt_object",
        }
    }
    fn error(self) -> Error {
        match self {
            Self::Missing => Error::MissingObject,
            Self::Corrupt => Error::CorruptObject,
        }
    }
}

struct Watch {
    supervisor: Supervisor,
    cause: Cause,
    attachment: bool,
}

const DAMAGE_LIMIT: usize = 256;
#[derive(Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Faults {
    domain: String,
    unresolved: std::collections::BTreeMap<String, (Cause, bool)>,
    gap: bool,
}
impl Faults {
    fn read(path: &Path, domain: &str) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.len() > 65536 {
            return Err(Error::Domain);
        }
        let saved: Self = serde_json::from_reader(file.take(65537)).map_err(|_| Error::Domain)?;
        if saved.domain != domain
            || saved.unresolved.len() > DAMAGE_LIMIT
            || saved
                .unresolved
                .keys()
                .any(|key| key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(Error::Domain);
        }
        Ok(saved)
    }
    pub(crate) fn save(&self, path: &Path) -> Result<()> {
        match path.symlink_metadata() {
            Ok(_) => {
                Self::read(path, &self.domain)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            _ => return Err(Error::Domain),
        }
        write_marker(path, &serde_json::to_vec(self).map_err(|_| Error::Domain)?)
    }
}

// stderr can itself block on a full pipe. Neither stopping nor reading
// independent process state may wait for it.
pub(crate) fn alert(message: &'static [u8]) {
    use std::sync::mpsc::{self, SyncSender};
    static ALERT: OnceLock<SyncSender<&'static [u8]>> = OnceLock::new();
    let sender = ALERT.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<&'static [u8]>(8);
        let _ = std::thread::Builder::new()
            .name("storage-alert".into())
            .spawn(move || {
                while let Ok(line) = rx.recv() {
                    // Never hold Rust's process-wide stderr lock across a
                    // blocking write. The duplicate belongs to this worker.
                    use std::os::fd::AsFd;
                    if let Ok(fd) = std::io::stderr().as_fd().try_clone_to_owned() {
                        let _ = File::from(fd).write_all(line);
                    }
                }
            });
        tx
    });
    let _ = sender.try_send(message);
}

type IncidentSink = Box<dyn Fn(&str, Category, u64) + Send + Sync>;

/// One monitor per open Store. A queued host shares only this diagnostic
/// projection with its independent control thread, never the DB or CAS.
pub(crate) struct ReaderHealth {
    start: Instant,
    log: Mutex<DamageLog>,
    sink: OnceLock<IncidentSink>,
}

impl ReaderHealth {
    pub(crate) fn open(root: &Path, identity: &Identity) -> Self {
        let domain = digest(
            format!(
                "{}:{}:{}",
                identity.domain_id, identity.restore_epoch, identity.takeover_id
            )
            .as_bytes(),
        );
        Self {
            start: Instant::now(),
            sink: OnceLock::new(),
            log: Mutex::new(DamageLog::open(
                &root.join("reader.health"),
                domain,
                random_id(),
                10_000,
            )),
        }
    }
    pub(crate) fn subscribe(&self, sink: impl Fn(&str, Category, u64) + Send + Sync + 'static) {
        self.sink.get_or_init(|| Box::new(sink));
    }
    pub(crate) fn notify(&self, key: &str, category: Category, epoch: u64) {
        if let Some(sink) = self.sink.get() {
            sink(key, category, epoch);
        }
        if category == Category::Failure {
            alert(b"storage: authorized source page failed verification\n");
        }
    }
    pub(crate) fn now(&self) -> u64 {
        self.start
            .elapsed()
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX)
    }
    pub(crate) fn lock(&self) -> MutexGuard<'_, DamageLog> {
        self.log.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(crate) fn key(source: &crate::SourceId, attachment: bool) -> String {
        digest(format!("{}:{}", attachment, source.0).as_bytes())
    }
    pub(crate) fn status(
        &self,
        source: &crate::SourceId,
        attachment: bool,
    ) -> Result<Option<ObjectHealth>> {
        let key = Self::key(source, attachment);
        let log = self.lock();
        let status = log.status(&key, self.now());
        if status.is_none() && log.gap {
            return Err(Error::Unknown);
        }
        Ok(status)
    }
}

pub(crate) struct DamageLog {
    domain: String,
    boot: String,
    ttl: u64,
    watches: std::collections::BTreeMap<String, Watch>,
    pub(crate) gap: bool,
    pub(crate) durable: bool,
}

impl DamageLog {
    pub(crate) fn open(path: &Path, domain: String, boot: String, ttl: u64) -> Self {
        let mut result = Self {
            domain,
            boot,
            ttl,
            watches: Default::default(),
            gap: false,
            durable: true,
        };
        if matches!(path.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound) {
            return result;
        }
        match Faults::read(path, &result.domain) {
            Ok(saved) => {
                result.gap = saved.gap;
                for (key, (cause, attachment)) in saved.unresolved {
                    result.watch(&key, cause, attachment);
                }
            }
            Err(_) => {
                result.gap = true;
                result.durable = false;
            }
        }
        result
    }

    // Called once before publishing the Queue. Restored observations stay
    // unknown and carry their original causes into the new session.
    pub(crate) fn bind(&mut self, boot: String, ttl: u64) {
        self.boot = boot;
        self.ttl = ttl;
        for watch in self.watches.values_mut() {
            watch.supervisor.snapshot.boot.clone_from(&self.boot);
            watch.supervisor.ttl = self.ttl;
        }
    }

    fn watch(&mut self, key: &str, cause: Cause, attachment: bool) -> Option<&mut Watch> {
        if self.watches.len() == DAMAGE_LIMIT && !self.watches.contains_key(key) {
            if let Some(old) = self
                .watches
                .iter()
                .find(|(_, w)| w.supervisor.fault.is_none())
                .map(|(k, _)| k.clone())
            {
                self.watches.remove(&old);
            } else {
                // Never silently replace an outstanding fault with success.
                self.gap = true;
                return None;
            }
        }
        Some(self.watches.entry(key.into()).or_insert_with(|| {
            let mut supervisor = Supervisor::new(false, true, self.ttl, true);
            supervisor.snapshot.boot.clone_from(&self.boot);
            Watch {
                supervisor,
                cause,
                attachment,
            }
        }))
    }
    pub(crate) fn status(&self, key: &str, now: u64) -> Option<ObjectHealth> {
        self.watches.get(key).map(|w| ObjectHealth {
            object: digest(key.as_bytes()),
            attachment: w.attachment,
            cause: w.cause.label(),
            health: w.supervisor.snapshot(now),
        })
    }
    pub(crate) fn count(&self) -> usize {
        self.watches
            .values()
            .filter(|w| w.supervisor.fault.is_some())
            .count()
    }
    pub(crate) fn pending(&self) -> Faults {
        Faults {
            domain: self.domain.clone(),
            gap: self.gap,
            unresolved: self
                .watches
                .iter()
                .filter(|(_, w)| w.supervisor.fault.is_some())
                .map(|(k, w)| (k.clone(), (w.cause, w.attachment)))
                .collect(),
        }
    }

    pub(crate) fn failed(&mut self, key: &str, attachment: bool, error: Error, now: u64) -> u64 {
        self.durable = false;
        let cause = if error == Error::MissingObject {
            Cause::Missing
        } else {
            Cause::Corrupt
        };
        let Some(w) = self.watch(key, cause, attachment) else {
            return 0;
        };
        w.cause = cause;
        w.supervisor.update(now, Signal::Hard);
        w.supervisor.snapshot.reason = cause.label();
        w.supervisor.snapshot.epoch
    }
    pub(crate) fn repaired(&mut self, key: &str, now: u64) {
        if let Some(w) = self.watches.get_mut(key)
            && w.supervisor.fault.is_some()
        {
            w.supervisor.update(now, Signal::Probe(true));
        }
    }
    pub(crate) fn read(&mut self, key: &str, nonempty: bool, now: u64) -> Result<Option<u64>> {
        let Some(w) = self.watches.get_mut(key) else {
            return Ok(None);
        };
        if w.supervisor.fault.is_none() {
            return Ok(None);
        }
        if w.supervisor.snapshot(now).state != State::Recovering {
            return Err(w.cause.error());
        }
        if !nonempty {
            return Ok(None);
        }
        self.durable = false;
        let s = w.supervisor.update(
            now,
            Signal::Actual {
                success: true,
                backlog: false,
                advanced: true,
            },
        );
        Ok(Some(s.epoch))
    }
}
