//! A connection grant is issued by the privileged host. The observer never
//! receives the internal (boot_id, detail_seq), command ID or filesystem path.
//! Losing any server mapping makes its opaque continuation unusable.
use super::*;

#[derive(Debug, Clone)]
pub struct Isolation {
    pub storage: bool,
    pub credentials: bool,
    pub session: bool,
    pub target: bool,
    pub until_ms: u64,
    pub revision: u64,
}
impl Isolation {
    fn valid(&self) -> bool {
        self.storage
            && self.credentials
            && self.session
            && self.target
            && self.until_ms > now()
            && self.revision > 0
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    Speak,
    Observe,
    Output,
    Admin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub principal: String,
    pub session: String,
    pub scope: String,
    pub domain: String,
    pub connection: String,
    pub revision: u64,
    pub capability: Capability,
}
#[derive(Default)]
pub(super) struct Security {
    isolation: Option<Isolation>,
    pub(super) activation: Option<String>,
    baseline: u64,
    interval: u64,
    grants: HashMap<(String, Capability), Grant>,
    capture: bool,
    confidential: std::collections::HashSet<String>,
    serial: u64,
}
impl Security {
    pub(super) fn enabled(&self) -> bool {
        self.isolation.as_ref().is_some_and(Isolation::valid)
    }
    pub(super) fn revision(&self) -> u64 {
        self.isolation.as_ref().map_or(0, |p| p.revision)
    }
}
#[derive(Debug, Clone)]
pub struct Ready {
    pub fixture: bool,
    pub boot: String,
    pub config: u64,
    pub build: String,
    pub version: u32,
    pub queue: usize,
    pub volume: u64,
    pub frame: usize,
    pub output: bool,
    pub modules: Vec<String>,
    pub scope: String,
    pub operations: Vec<String>,
}
impl Trace {
    /// The host is responsible for proving isolation outside the business database.
    /// No proof, connection or view is inherited by a new boot.
    pub fn configure(&self, proof: Option<Isolation>) -> Result<(), Error> {
        self.revoke();
        if let Some(p) = proof {
            if !p.valid() {
                return Err(Error::Denied);
            }
            let mut sec = self.security.borrow_mut();
            sec.isolation = Some(p);
            sec.activation = Some(random_id());
            sec.baseline = self.status().dropped;
            sec.interval = sec.interval.saturating_add(1);
        }
        self.lifecycle("ready");
        Ok(())
    }
    pub fn revoke(&self) {
        let mut sec = self.security.borrow_mut();
        sec.grants.clear();
        sec.capture = false;
        sec.confidential.clear();
        sec.activation = None;
        self.attempts.borrow_mut().clear();
        sec.isolation = None;
        self.clear_views();
    }
    pub fn ready(&self) -> Ready {
        let sec = self.security.borrow();
        let output = sec.enabled() && sec.capture;
        let mut modules = vec!["store".into(), "log".into(), "grant".into(), "call".into()];
        if output {
            modules.push("provider".into());
        }
        Ready {
            fixture: sec.enabled(),
            boot: self.boot.clone(),
            config: sec.revision(),
            build: env!("CARGO_PKG_VERSION").to_owned(),
            version: 1,
            queue: MAX_QUEUE,
            volume: VOLUME_LIMIT,
            frame: FRAME_LIMIT,
            output,
            scope: "main".into(),
            operations: OPERATIONS
                .iter()
                .filter(|s| output || **s != "provider")
                .map(|s| s.to_string())
                .collect(),
            modules,
        }
    }
    pub fn grant(
        &self,
        principal: &str,
        session: &str,
        scope: &str,
        capability: Capability,
    ) -> Result<Grant, Error> {
        let mut security = self.security.borrow_mut();
        if !security.enabled()
            || [principal, session, scope]
                .iter()
                .any(|s| s.trim().is_empty() || s.len() > 256)
        {
            return Err(Error::Denied);
        }
        security.serial = security.serial.checked_add(1).ok_or(Error::Invalid)?;
        let grant = Grant {
            principal: principal.into(),
            session: session.into(),
            scope: scope.into(),
            domain: self.identity.domain_id.clone(),
            connection: random_id(),
            revision: security.serial,
            capability,
        };
        security
            .grants
            .insert((grant.connection.clone(), capability), grant.clone());
        Ok(grant)
    }
    /// Independent entitlement on an existing observation connection. This
    /// does not enable capture or add a capability to the original grant.
    pub fn grant_output(&self, observer: &Grant) -> Result<Grant, Error> {
        if !self.permits(observer, Capability::Observe) || observer.scope != "main" {
            return Err(Error::Denied);
        }
        let mut sec = self.security.borrow_mut();
        let key = (observer.connection.clone(), Capability::Output);
        if let Some(grant) = sec.grants.get(&key) {
            return Ok(grant.clone());
        }
        sec.serial = sec.serial.checked_add(1).ok_or(Error::Invalid)?;
        let grant = Grant {
            capability: Capability::Output,
            revision: sec.serial,
            ..observer.clone()
        };
        sec.grants.insert(key, grant.clone());
        Ok(grant)
    }
    /// Stops future collection independently of access to material already
    /// collected. Reconfigure/revoke to invalidate the whole isolation proof.
    pub fn set_output_capture(&self, enabled: bool) -> Result<(), Error> {
        let mut sec = self.security.borrow_mut();
        if !sec.enabled() {
            return Err(Error::Denied);
        }
        sec.capture = enabled;
        Ok(())
    }
    pub(super) fn next_output_revision(&self) -> Result<u64, Error> {
        let mut sec = self.security.borrow_mut();
        sec.serial = sec.serial.checked_add(1).ok_or(Error::Invalid)?;
        Ok(sec.serial)
    }
    pub(super) fn can_capture(&self) -> bool {
        let sec = self.security.borrow();
        sec.enabled() && sec.capture
    }
    pub(super) fn restricted(&self, g: &Grant) -> bool {
        self.security.borrow().confidential.contains(&g.connection)
    }
    pub fn permits(&self, g: &Grant, cap: Capability) -> bool {
        let security = self.security.borrow();
        security.enabled()
            && g.capability == cap
            && security.grants.get(&(g.connection.clone(), cap)) == Some(g)
    }
    /// When even the fact of filtering is confidential, the entire class
    /// has restricted coverage, regardless of how many records were filtered.
    pub fn restrict_coverage(&self, g: &Grant) -> Result<(), Error> {
        if !self.permits(g, Capability::Observe) {
            return Err(Error::Denied);
        }
        self.security
            .borrow_mut()
            .confidential
            .insert(g.connection.clone());
        self.views.borrow_mut().retain(|_, v| v.grant != *g);
        self.drop_outputs(g);
        Ok(())
    }
    pub fn retract(&self, g: &Grant) {
        if !self.permits(g, g.capability) {
            return;
        }
        if g.capability == Capability::Observe {
            self.security
                .borrow_mut()
                .confidential
                .remove(&g.connection);
        }
        self.security
            .borrow_mut()
            .grants
            .remove(&(g.connection.clone(), g.capability));
        self.views.borrow_mut().retain(|_, v| v.grant != *g);
        self.drop_outputs(g);
    }
    pub fn clear_views(&self) {
        self.views.borrow_mut().clear();
        self.outputs.borrow_mut().clear();
    }
    /// Evict just the host's detail map. Retained positions and opaque
    /// continuations cannot be used to regenerate identities on a reconnect.
    pub fn clear_mapping(&self, view: &str) -> bool {
        if self.outputs.borrow_mut().remove(view).is_some() {
            return true;
        }
        let mut views = self.views.borrow_mut();
        let Some(v) = views.get_mut(view) else {
            return false;
        };
        v.by_sequence.take().is_some()
    }
}
impl Handle<'_> {
    pub fn fixture_receipt(&self, g: &Grant, key: &str) -> Result<Option<Receipt>, Error> {
        if g.principal != self.actor.0
            || g.scope != "main"
            || !self.store.trace.permits(g, Capability::Speak)
        {
            return Err(Error::Denied);
        }
        self.receipt(key)
    }
}

#[derive(Clone, Debug)]
pub struct Coverage {
    pub enabled: bool,
    pub stages: bool,
    pub permission: bool,
    pub cutoff: bool,
    pub tail: bool,
    pub continuous: bool,
    pub known_version: bool,
}
impl Default for Coverage {
    fn default() -> Self {
        Self {
            enabled: true,
            stages: true,
            permission: true,
            cutoff: true,
            tail: true,
            continuous: true,
            known_version: true,
        }
    }
}
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum CoverageState {
    Disabled,
    Unsupported,
    Delayed,
    Restricted,
    Lost,
    Complete,
}
impl Coverage {
    pub fn state(&self) -> CoverageState {
        if !self.permission {
            CoverageState::Restricted
        } else if !self.enabled {
            CoverageState::Disabled
        } else if !self.stages || !self.known_version {
            CoverageState::Unsupported
        } else if !self.cutoff || !self.tail {
            CoverageState::Delayed
        } else if !self.continuous {
            CoverageState::Lost
        } else {
            CoverageState::Complete
        }
    }
    pub fn certify(&self, count: usize) -> Option<usize> {
        (self.state() == CoverageState::Complete).then_some(count)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectedCall {
    pub state: crate::call::CallState,
    pub request: Option<String>,
    pub attempt: Option<String>,
    pub attempts: Option<u32>,
    pub debits: Option<u64>,
    pub stop: Option<crate::call::Stop>,
    pub usage: Option<crate::call::Usage>,
    /// Local body handoff only, never an assertion of remote acceptance.
    /// None means no transport observation accompanied this operation.
    pub outbound: Option<bool>,
    pub first_byte: Option<bool>,
    pub first_frame: Option<bool>,
    pub first_visible: Option<bool>,
    pub terminal: Option<bool>,
    pub retry_parent: Option<String>,
    pub first_failure: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Projected {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call: Option<ProjectedCall>,
    pub id: String,
    pub operation: String,
    pub stage: String,
    pub attempt: String,
    pub correlation: String,
    pub commit: Option<String>,
    pub permitted: Option<Truth>,
    pub committed: Option<Truth>,
    pub replay: Option<Truth>,
    pub parent: Option<String>,
    pub predecessor: Option<String>,
    pub source: Option<String>,
    pub subject: Option<String>,
    pub event: Option<String>,
    pub module: String,
    pub scope: String,
    pub schema_version: u32,
    pub observed_at: u64,
    pub elapsed_us: u64,
    pub evaluations: u64,
    pub rule_version: Option<u32>,
    pub reason: Option<String>,
    pub blocked: Option<Truth>,
    pub next_action: Option<String>,
    pub expected_revision: Option<String>,
    pub actual_revision: Option<String>,
    pub revision_matches: Option<Truth>,
    pub before: Option<String>,
    pub after: Option<String>,
    pub evidence: Option<String>,
    pub provenance: String,
    pub first_error: Option<String>,
    pub last_error: Option<String>,
}
#[derive(Debug, Clone, Serialize)]
pub struct EvidencePage {
    pub view: String,
    pub filter: String,
    pub rows: Vec<Projected>,
    pub next: Option<String>,
    pub done: bool,
    pub gap: bool,
    pub coverage: CoverageState,
    pub page_digest: String,
    pub set_digest: String,
    pub cursor: Option<String>,
}
impl EvidencePage {
    fn checksum(&self) -> String {
        digest(
            &serde_json::to_vec(&(
                &self.view,
                &self.filter,
                &self.rows,
                &self.next,
                self.done,
                self.gap,
                self.coverage,
                &self.set_digest,
                &self.cursor,
            ))
            .expect("plain evidence data"),
        )
    }
}
fn collection(view: &str, filter: &str, rows: &[Projected]) -> String {
    digest(&serde_json::to_vec(&(view, filter, rows)).expect("plain evidence data"))
}
pub fn verify_pages(pages: &[EvidencePage]) -> bool {
    let Some(first) = pages.first() else {
        return false;
    };
    let mut rows = Vec::new();
    let mut cursor = None;
    let mut ids = std::collections::HashSet::new();
    let mut positions = std::collections::HashSet::new();
    for (i, p) in pages.iter().enumerate() {
        if p.view != first.view
            || p.filter != first.filter
            || p.set_digest != first.set_digest
            || p.gap
            || p.coverage != CoverageState::Complete
            || p.cursor != cursor
            || !positions.insert(&p.cursor)
            || p.done != (i + 1 == pages.len())
            || p.done != p.next.is_none()
            || p.page_digest != p.checksum()
        {
            return false;
        }
        for row in &p.rows {
            if !ids.insert(&row.id) {
                return false;
            }
            rows.push(row.clone());
        }
        cursor = p.next.clone();
    }
    collection(&first.view, &first.filter, &rows) == first.set_digest
}

pub(super) struct View {
    identity: Identity,
    grant: Grant,
    filter: String,
    revision: u64,
    visibility_epoch: u64,
    // A view belongs to one boot. Position and server-only sequence
    // survive eviction of the separate, per-view identity map.
    order: Vec<u64>,
    by_sequence: Option<HashMap<u64, Projected>>,
    dependencies: HashMap<String, u64>,
    tokens: HashMap<usize, String>,
    coverage: Coverage,
    digest: String,
    proof: volume::Proof,
    generation: u64,
    dropped: u64,
}
const OPERATIONS: &[&str] = &[
    "call_prepare",
    "call_begin",
    "call_finish",
    "call_snapshot",
    "call_output",
    "call_reconcile",
    "call_renew",
    "call_control",
    "call_meter",
    "call_probe",
    "call_status",
    "provider",
    "append",
    "receipt",
    "read",
    "recover",
    "set_read",
    "attachment",
    "append_events",
    "read_binary",
    "lifecycle",
    "log_list",
    "evidence_list",
    "manifest_list",
    "withdraw",
    "withdraw_receipt",
    "withdrawal_revision",
    "issue_withdrawer",
    "set_withdraw",
    "set_stream",
    "freeze",
    "snapshot",
    "sync",
    "apply_sync",
    "backup",
    "freeze_ordered",
    "limit_cursor",
    "read_backup",
    "read_manifest",
    "repair",
    "restricted_snapshot",
    "restricted_sync",
    "task_read",
];
// The event vocabulary is versioned. Unknown records cannot support a
// positive visibility decision, even when their frame checksum is valid.
pub(super) fn stage_known(stage: &str) -> bool {
    matches!(
        stage,
        "absent"
            | "after_active_publish"
            | "after_active_rename"
            | "after_backup_sync"
            | "after_business_key"
            | "after_cas_read"
            | "after_commit_before_receipt"
            | "after_create_commit"
            | "after_directory_sync"
            | "after_edge"
            | "after_event"
            | "after_file_sync"
            | "after_manifest_publish"
            | "after_marker_sync"
            | "after_parent_sync"
            | "after_publish"
            | "after_receipt_write"
            | "after_row"
            | "backup_copy"
            | "backup_sync"
            | "before_active_publish"
            | "before_backup_sync"
            | "before_cas_read"
            | "before_commit"
            | "before_commit_check"
            | "before_copy"
            | "before_db_write"
            | "before_directory_sync"
            | "before_file_sync"
            | "before_list_release"
            | "before_log_append"
            | "before_manifest_publish"
            | "before_marker_sync"
            | "before_parent_sync"
            | "before_pin"
            | "before_publish"
            | "boundary"
            | "capacity"
            | "call_prepare_before_commit"
            | "call_prepare_after_commit"
            | "call_begin_before_commit"
            | "call_begin_after_commit"
            | "call_save_before_commit"
            | "call_save_after_commit"
            | "call_renew_before_commit"
            | "call_renew_after_commit"
            | "call_control_before_commit"
            | "call_control_after_commit"
            | "fragment"
            | "before_save"
            | "collector_not_paused"
            | "commit_unknown"
            | "committed"
            | "conflict"
            | "denied"
            | "dependency"
            | "dependency_unavailable"
            | "end"
            | "foreign_keys_unavailable"
            | "full_sync_unavailable"
            | "grant_prepared"
            | "invalid_limit"
            | "log_event_installed"
            | "lookup_lost"
            | "network_location"
            | "page"
            | "ready"
            | "recovered"
            | "reenter"
            | "replay"
            | "resolved"
            | "reused"
            | "revision_changed"
            | "revision_conflict"
            | "revision_verified"
            | "rollback"
            | "shutdown"
            | "snapshot_read"
            | "start"
            | "startup"
            | "temp_mid_write"
            | "transaction"
            | "unverifiable"
            | "visible"
            | "wal_unavailable"
            | "withdraw_installed"
            | "write_error"
    )
}

impl Trace {
    // Only a decoder, never a grant. freeze additionally requires a matching
    // accepted volume prefix, complete attempt and live source closure.
    pub(crate) fn decode_detail(&self, bytes: &[u8]) -> Result<Option<Event>, Error> {
        let e: Event = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
        let sec = self.security.borrow();
        if !e.fixture
            || !sec.enabled()
            || e.activation != sec.activation
            || e.config_revision != sec.revision()
        {
            return Ok(None);
        }
        let provenance = match e.proof.as_str() {
            "source" => {
                !e.independent && e.source.as_ref().is_some_and(reference) && e.revision == Some(1)
            }
            "lifecycle" => {
                e.independent
                    && e.operation == "lifecycle"
                    && e.source.is_none()
                    && e.revision.is_none()
            }
            "no_source" => {
                e.independent
                    && e.operation == "receipt"
                    && e.stage == "end"
                    && e.source.is_none()
                    && e.revision.is_none()
                    && e.tx_seq.is_none()
            }
            "unverified" => !e.independent && e.source.is_none() && e.revision.is_none(),
            _ => false,
        };
        // Trace::base uses a domain-scoped key digest for keyed operations.
        // The key itself is never logged. All other operations use their own
        // attempt identity, so a different well-formed UUID is still invalid.
        let correlation_ok = match e.operation.as_str() {
            "append" | "append_events" | "receipt" | "recover" | "withdraw"
            | "withdraw_receipt" | "call_prepare" | "call_begin" | "call_finish"
            | "call_reconcile" | "call_renew" | "call_control" | "call_meter" => {
                valid_digest(&e.correlation_id)
            }
            _ => e.correlation_id == e.attempt_id,
        };
        if !provenance
            || !output::valid_reference(&e)
            || e.schema_version != 1
            || e.domain != self.identity
            || e.boot_id != self.boot
            || e.detail_seq == 0
            || e.attempt == 0
            || !issued_id(&e.attempt_id)
            || !correlation_ok
            || e.parent
                .iter()
                .chain(&e.predecessor)
                .any(|id| !issued_id(id) || id == &e.attempt_id)
            || !OPERATIONS.contains(&e.operation.as_str())
            || e.module != module(&e.operation)
            || !stage_known(&e.stage)
            || e.scope != "main"
            || e.elapsed_ms != e.elapsed_us / 1_000
            || e.decision.as_ref().is_some_and(|d| d.rule_version != 1)
            || !matches!(
                (e.tx_seq, e.event_seq),
                (None, None) | (Some(1..), Some(1..))
            )
            || (matches!(e.stage.as_str(), "transaction" | "resolved") && e.tx_seq.is_none())
        {
            return Err(Error::Invalid);
        }
        Ok(Some(e))
    }
}

pub(super) const MAX_VIEWS: usize = 16;
const MAX_MEMBERS: usize = 16384;
impl Store {
    // Used only after dependency evidence is established. This comparison
    // cannot itself prove independence or authorize a projection.
    pub(crate) fn trace_dependencies_match(
        &self,
        principal: &str,
        dependencies: &HashMap<String, u64>,
    ) -> bool {
        dependencies.iter().all(|(source, revision)| {
            self.trace_visible(principal, &SourceId(source.clone())) == Some(*revision)
        })
    }

    fn freeze(&self, grant: &Grant, filter: &str, view: &str) -> Result<View, Error> {
        // Pin the authority first. No store snapshot, transaction or handle
        // survives the observer's wait for the independent writer.
        let upper = self.status()?;
        #[cfg(test)]
        crate::probe::emit("evidence_cutoff");
        let t = &self.trace;
        let flushed = t.flush();
        let h = t.status();
        let owner = self.trace_owner(&grant.principal);
        let mut coverage = Coverage {
            enabled: t.ready().fixture,
            stages: filter.is_empty()
                || (OPERATIONS.contains(&filter) && (filter != "provider" || t.can_capture())),
            permission: owner && !t.security.borrow().confidential.contains(&grant.connection),
            cutoff: true,
            tail: flushed && !h.impaired && h.queued == 0,
            continuous: h.dropped != u64::MAX
                && h.dropped == t.security.borrow().baseline
                && !(h.previous_unconfirmed && t.security.borrow().interval == 1),
            known_version: true,
        };
        let mut members = Vec::new();
        let mut order = Vec::new();
        let mut dependencies = HashMap::new();
        let mut identities = HashMap::new();
        let mut opaque = |key: String| identities.entry(key).or_insert_with(random_id).clone();
        let mut seen = std::collections::HashSet::new();
        let mut attempts = HashMap::<String, HashMap<String, u64>>::new();
        let mut events = Vec::new();
        let mut ready = false;
        let proof = lock(&t.sender.shared.accepted).clone();
        let mut overflow = false;
        let prefix = proof.read(t, |bytes| {
            if overflow {
                return;
            }
            let e = match t.decode_detail(bytes) {
                Ok(Some(e)) if e.scope == grant.scope => e,
                Ok(None) => return,
                _ => {
                    if ready {
                        coverage.continuous = false;
                    }
                    return;
                }
            };
            if e.operation == "lifecycle" && e.stage == "ready" {
                ready = true
            }
            if e.tx_seq.is_some_and(|tx| tx > upper.tx_head)
                || e.event_seq.is_some_and(|seq| seq > upper.event_head)
            {
                coverage.cutoff = false;
                return;
            }
            if !filter.is_empty() && e.operation != filter {
                return;
            }
            if events.len() >= MAX_MEMBERS {
                overflow = true;
                return;
            }
            if !seen.insert(e.detail_seq) {
                coverage.continuous = false;
                return;
            }
            if let (Some(id), Some(ver)) = (&e.source, e.revision) {
                attempts
                    .entry(e.attempt_id.clone())
                    .or_default()
                    .insert(id.0.clone(), ver);
            }
            events.push(e);
        });
        // Never project rows parsed before a failed proof. A new view may
        // still declare that this interval cannot be reconstructed.
        if prefix.is_err() {
            coverage.continuous = false;
            attempts.clear();
            events.clear();
        } else {
            coverage.enabled &= ready;
        }
        if overflow {
            return Err(Error::Capacity(MAX_MEMBERS));
        }
        // Start and terminal records are both required to certify a full attempt.
        let mut stages = HashMap::<&str, (bool, bool)>::new();
        // A queue gap may have removed just one dependency while leaving the
        // terminal event and several other sources intact. Never authorize
        // that subset or disqualify an unrelated complete operation.
        let mut call_steps = HashMap::<&str, u64>::new();
        let mut incomplete = std::collections::HashSet::new();
        for event in &events {
            if event.operation != "lifecycle" {
                let marks = stages.entry(&event.attempt_id).or_default();
                if matches!(event.module.as_str(), "call" | "provider") {
                    let n = call_steps.entry(&event.attempt_id).or_default();
                    *n += 1;
                    if marks.1
                        || (*n == 1) != (event.stage == "start")
                        || event.call_step != Some(*n)
                    {
                        incomplete.insert(&event.attempt_id);
                    }
                }
                marks.0 |= event.stage == "start";
                marks.1 |= event.stage == "end";
            }
        }
        coverage.stages &=
            incomplete.is_empty() && stages.values().all(|(start, end)| *start && *end);
        let mut allowed = std::collections::HashSet::new();
        for (id, deps) in &attempts {
            if call_steps.contains_key(id.as_str())
                && (incomplete.contains(id) || stages.get(id.as_str()) != Some(&(true, true)))
            {
                continue;
            }
            if self.trace_dependencies_match(&grant.principal, deps) {
                allowed.insert(id.clone());
                dependencies.extend(deps.clone());
            }
        }
        for event in &events {
            if event.independent
                && matches!(event.proof.as_str(), "lifecycle" | "no_source")
                && event.source.is_none()
                && !attempts.contains_key(&event.attempt_id)
            {
                allowed.insert(event.attempt_id.clone());
            }
        }
        // Suppress before assigning any external identifiers. Trial/rollback
        // rows may resolve only through this attempt's actual dependency proof.
        for e in events {
            if !owner || !allowed.contains(&e.attempt_id) {
                coverage.permission = false;
                continue;
            }
            let decision = e.decision;
            order.push(e.detail_seq);
            members.push(Projected {
                call: e.call.map(|facts| ProjectedCall {
                    state: facts.state,
                    request: facts.request.map(|id| opaque(format!("request:{id}"))),
                    attempt: facts.attempt.map(|id| opaque(format!("attempt:{id}"))),
                    attempts: facts.attempts,
                    debits: facts.debits,
                    stop: facts.stop,
                    usage: facts.usage,
                    outbound: facts.transfer.map(|f| f.outbound),
                    first_byte: facts.transfer.map(|f| f.first_byte),
                    first_frame: facts.transfer.map(|f| f.first_frame),
                    first_visible: facts.transfer.map(|f| f.first_visible),
                    terminal: facts.transfer.map(|f| f.terminal),
                    retry_parent: facts.retry_parent.map(|id| opaque(format!("attempt:{id}"))),
                    first_failure: facts.first_failure.map(|error| error.label().to_owned()),
                }),
                id: random_id(),
                operation: e.operation,
                stage: e.stage,
                attempt: opaque(format!("a:{}", e.attempt_id)),
                correlation: opaque(format!("c:{}", e.correlation_id)),
                commit: e.tx_seq.map(|tx| opaque(format!("t:{tx}"))),
                permitted: decision.as_ref().map(|d| d.permitted.clone()),
                committed: decision.as_ref().map(|d| d.committed.clone()),
                module: e.module,
                scope: e.scope,
                schema_version: e.schema_version,
                observed_at: e.observed_at,
                elapsed_us: e.elapsed_us,
                evaluations: e.evaluations,
                source: e.source.map(|s| opaque(format!("s:{}", s.0))),
                event: e.event_seq.map(|ev| opaque(format!("e:{ev}"))),
                subject: e.subject.map(|s| opaque(format!("p:{s}"))),
                parent: e
                    .parent
                    .filter(|a| allowed.contains(a))
                    .map(|a| opaque(format!("a:{a}"))),
                predecessor: e
                    .predecessor
                    .filter(|a| allowed.contains(a))
                    .map(|a| opaque(format!("a:{a}"))),
                rule_version: decision.as_ref().map(|d| d.rule_version),
                reason: decision.as_ref().and_then(|d| d.reason.clone()),
                blocked: decision.as_ref().map(|d| d.blocked.clone()),
                next_action: decision.as_ref().and_then(|d| d.next.clone()),
                expected_revision: e.expected_revision.map(|r| opaque(format!("r:{r}"))),
                actual_revision: e.actual_revision.map(|r| opaque(format!("r:{r}"))),
                revision_matches: decision.as_ref().map(|d| d.revision_matches.clone()),
                before: decision.as_ref().map(|d| d.before.clone()),
                after: decision.as_ref().map(|d| d.after.clone()),
                evidence: decision
                    .as_ref()
                    .and_then(|d| d.evidence.as_ref())
                    .map(|v| opaque(format!("ref:{v}"))),
                provenance: e.proof,
                first_error: e.first_error,
                last_error: e.last_error,
                replay: decision.map(|d| d.replay),
            });
        }
        let digest = collection(view, filter, &members);
        let by_sequence = order.iter().copied().zip(members).collect();
        Ok(View {
            identity: t.identity.clone(),
            grant: grant.clone(),
            filter: filter.into(),
            revision: upper.grant_revision,
            visibility_epoch: upper.visibility_epoch,
            order,
            by_sequence: Some(by_sequence),
            dependencies,
            tokens: HashMap::new(),
            coverage,
            digest,
            proof,
            generation: h.generation,
            dropped: h.dropped,
        })
    }
    /// The same continuation validation is used for live reads, reconnects
    /// and replays. A cursor has no serialized offset or editable identity.
    pub fn evidence(
        &self,
        g: &Grant,
        filter: &str,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<EvidencePage, Error> {
        self.evidence_bound(&self.trace.identity, g, filter, cursor, limit)
    }

    // The host supplies its connection's domain binding. The authoritative
    // store is rechecked separately, never selected by these values.
    pub(crate) fn evidence_bound(
        &self,
        binding: &Identity,
        g: &Grant,
        filter: &str,
        cursor: Option<&str>,
        limit: usize,
    ) -> Result<EvidencePage, Error> {
        let t = &self.trace;
        if !t.permits(g, Capability::Observe) || g.scope != "main" {
            return Err(Error::Denied);
        }
        if limit == 0
            || limit > 1024
            || filter.len() > 128
            || !filter
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-')
        {
            return Err(Error::Invalid);
        }
        self.admit_list()?;
        let (id, pos) = if let Some(token) = cursor {
            t.views
                .borrow()
                .iter()
                .find_map(|(id, v)| {
                    v.tokens
                        .iter()
                        .find_map(|(p, val)| (val == token).then_some((id.clone(), *p)))
                })
                .ok_or(Error::ResyncRequired)?
        } else {
            let id = random_id();
            let v = self.freeze(g, filter, &id)?;
            let mut views = t.views.borrow_mut();
            if views.len() >= MAX_VIEWS
                && let Some(first) = views.keys().next().cloned()
            {
                views.remove(&first);
            }
            views.insert(id.clone(), v);
            (id, 0)
        };
        let mut views = t.views.borrow_mut();
        let v = views.get_mut(&id).ok_or(Error::ResyncRequired)?;
        if v.identity != *binding || v.grant != *g || v.filter != filter {
            return Err(Error::ResyncRequired);
        }
        let current = t.status();
        let domain = self.status()?;
        if v.identity.domain_id != domain.domain_id
            || v.identity.restore_epoch != domain.restore_epoch
            || v.identity.takeover_id != domain.takeover_id
            || v.by_sequence.is_none()
            || (cursor.is_some()
                && (current.generation != v.generation
                    || current.dropped != v.dropped
                    || v.proof.read(t, |_| {}).is_err()))
            || (!v.order.is_empty() && !self.trace_owner(&g.principal))
            || v.revision != domain.grant_revision
            || v.visibility_epoch != domain.visibility_epoch
            || !self.trace_dependencies_match(&g.principal, &v.dependencies)
            || !t.permits(g, Capability::Observe)
        {
            views.remove(&id);
            return Err(Error::ResyncRequired);
        }
        let map = v.by_sequence.as_ref().ok_or(Error::ResyncRequired)?;
        let end = pos.saturating_add(limit).min(v.order.len());
        let rows = v.order[pos..end]
            .iter()
            .map(|seq| map.get(seq).cloned().ok_or(Error::ResyncRequired))
            .collect::<Result<Vec<_>, _>>()?;
        let done = end == v.order.len();
        let next = (!done).then(|| v.tokens.entry(end).or_insert_with(random_id).clone());
        let mut page = EvidencePage {
            view: id,
            filter: filter.to_owned(),
            rows,
            next,
            done,
            gap: v.coverage.certify(v.order.len()).is_none(),
            coverage: v.coverage.state(),
            page_digest: String::new(),
            set_digest: v.digest.clone(),
            cursor: cursor.map(String::from),
        };
        page.page_digest = page.checksum();
        Ok(page)
    }
}
