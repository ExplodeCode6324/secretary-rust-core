//! Continuations carry immutable bounds; authorization is always live. Selection
//! snapshots are reproducible from append-only history, not cached process state.
use super::{Filter, Member, Span, Stream};
use crate::Handle;
use crate::types::*;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

pub(crate) struct View {
    pub(crate) identity: Identity,
    pub(crate) principal: String,
    pub(crate) session: String,
    pub(crate) upper: u64,
    pub(crate) tx: u64,
    pub(crate) grant: u64,
    pub(crate) visibility: u64,
    pub(crate) secret: Vec<u8>,
}

/// Trusted context of a cursor operation. This comes from the authorized
/// view, never from a client claim or from the token it is verifying.
pub(crate) struct CursorSubject<'a> {
    pub(crate) identity: &'a Identity,
    pub(crate) principal: &'a str,
    pub(crate) role: &'a str,
}

impl View {
    pub(crate) fn subject(&self) -> CursorSubject<'_> {
        CursorSubject {
            identity: &self.identity,
            principal: &self.principal,
            role: "owner",
        }
    }

    fn mac(&self, purpose: &str, input: &[u8], subject: CursorSubject<'_>) -> Result<Hmac<Sha256>> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.secret).map_err(|_| Error::Domain)?;
        let bind = serde_json::to_vec(&(
            1,
            purpose,
            subject.identity,
            subject.principal,
            subject.role,
        ))
        .map_err(|_| Error::Domain)?;
        mac.update(&bind);
        mac.update(input);
        Ok(mac)
    }

    pub(super) fn marker(&self, purpose: &str, data: &impl Serialize) -> Result<String> {
        let bytes = serde_json::to_vec(data).map_err(|_| Error::Invalid)?;
        Ok(hex::encode(
            self.mac(purpose, &bytes, self.subject())?
                .finalize()
                .into_bytes(),
        ))
    }

    pub(super) fn sign(&self, purpose: &str, data: &impl Serialize) -> Result<String> {
        let bytes = serde_json::to_vec(data).map_err(|_| Error::Invalid)?;
        let tag = self
            .mac(purpose, &bytes, self.subject())?
            .finalize()
            .into_bytes();
        Ok(format!("{}.{}", hex::encode(bytes), hex::encode(tag)))
    }

    /// Only checks the token envelope. Decoding, position validation and
    /// reauthorization are separate and still required before delivery.
    pub(crate) fn verified_payload(
        &self,
        subject: CursorSubject<'_>,
        purpose: &str,
        s: &str,
    ) -> Result<Vec<u8>> {
        let invalid = Error::ResyncRequired;
        let (payload, tag) = s.split_once('.').ok_or(invalid)?;
        if tag.len() != 64 || s.bytes().any(|b| b.is_ascii_uppercase()) {
            return Err(invalid);
        }
        let bytes = hex::decode(payload).map_err(|_| invalid)?;
        self.mac(purpose, &bytes, subject)?
            .verify_slice(&hex::decode(tag).map_err(|_| invalid)?)
            .map_err(|_| invalid)?;
        Ok(bytes)
    }

    pub(super) fn parse<T: DeserializeOwned + Serialize>(
        &self,
        purpose: &str,
        s: &str,
    ) -> Result<T> {
        let invalid = Error::ResyncRequired;
        let bytes = self.verified_payload(self.subject(), purpose, s)?;
        let value = serde_json::from_slice(&bytes).map_err(|_| invalid)?;
        if serde_json::to_vec(&value).map_err(|_| invalid)? != bytes {
            return Err(invalid);
        }
        Ok(value)
    }

    pub(super) fn check(&self, live: &Self) -> Result<()> {
        if self.identity != live.identity
            || self.principal != live.principal
            || self.session != live.session
            || self.upper > live.upper
        {
            return Err(Error::ResyncRequired);
        }
        if self.grant != live.grant || self.visibility != live.visibility {
            return Err(Error::Denied);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListPage {
    /// Authorized, addressable source ranges, not a claim that a caller has read them.
    pub coverage: Vec<Span>,
    /// Explicit, disclosable gaps only. Hidden rows are never counted here.
    pub gaps: Vec<SourceId>,
    pub members: Vec<Member>,
    pub next: Option<String>,
    pub done: bool,
    pub total: usize,
    pub upper: u64,
    pub start: usize,
    pub end: usize,
    pub page_digest: String,
    pub set_digest: String,
}

fn page_ranges(members: &[Member]) -> (Vec<Span>, Vec<SourceId>) {
    let mut coverage = Vec::new();
    let mut gaps = Vec::new();
    for member in members {
        if matches!(
            member.projection.as_ref().map(|p| &p.state),
            Some(ProjectionState::Gap | ProjectionState::Unavailable(_))
        ) {
            gaps.push(member.source.clone());
        } else {
            coverage.push(Span {
                source: member.source.clone(),
                rev: 1,
                start: 0,
                end: member.length,
            });
        }
    }
    (coverage, gaps)
}

/// Immutable selector plus its version proof. Caller-provided copies are
/// authenticated before they can supply a selector, position or upper bound.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub token: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    ordered: Option<Ordered>,
    upper: u64,
    grant: u64,
    visibility: u64,
    filter: Filter,
    set_digest: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Position {
    expires: Option<u64>,
    select: Selection,
    index: usize,
    last_key: u64,
    manifest: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BodyPosition {
    expires: Option<u64>,
    digest: String,
    manifest: Option<String>,
    upper: u64,
    grant: u64,
    visibility: u64,
    source: SourceId,
    rev: u64,
    offset: usize,
}

impl View {
    /// A direct read selects one immutable source by its primary key. For
    /// selection-scoped reads the manifest digest also binds the filter and
    /// ordered membership. The byte offset is never a membership ordinal.
    pub(crate) fn resume_body(
        &self,
        raw: &str,
        manifest: Option<&str>,
        source: &SourceId,
        offset: usize,
        content_rev: u64,
    ) -> Result<BodyPosition> {
        let position: BodyPosition = self.parse("body", raw)?;
        live(position.expires)?;
        if position.manifest.as_deref() != manifest
            || position.offset != offset
            || position.source != *source
            || position.upper > self.upper
            || position.rev != content_rev
        {
            return Err(Error::ResyncRequired);
        }
        Ok(position)
    }
}

pub fn list_digest(members: &[Member]) -> String {
    let mut hash = Sha256::new();
    for m in members {
        // All Member fields serialize infallibly to JSON primitives.
        let bytes = serde_json::to_vec(m).expect("JSON member");
        hash.update((bytes.len() as u64).to_be_bytes());
        hash.update(bytes);
    }
    hex::encode(hash.finalize())
}

pub fn check_progress(
    start: usize,
    end: usize,
    done: bool,
    next: Option<usize>,
    explicit_reread: bool,
) -> Result<()> {
    let valid = end >= start
        && match (done, next) {
            (true, None) => true,
            (false, Some(n)) => n >= end && (n > start || explicit_reread),
            _ => false,
        };
    if valid {
        Ok(())
    } else {
        Err(Error::NoProgress)
    }
}

/// Check an ordered result assembled by a consumer. This verifies consistency,
/// not continued permission to disclose an old result.
pub fn verify_pages(pages: &[ListPage]) -> Result<()> {
    verify_layout(pages, true)
}
// Recomputing a checksum over missing fields cannot prove completeness.
fn valid_member(m: &Member) -> bool {
    let mut causes = std::collections::BTreeSet::new();
    m.tx_seq > 0
        && m.tx_seq <= m.event_seq
        && m.event_seq <= i64::MAX as u64
        && issued_id(&m.source.0)
        && issued_id(&m.session)
        && valid_utc(&m.recorded_at)
        && m.stream.validate().is_ok()
        && CorrelationId::new(m.correlation.as_str()).is_ok()
        && m.length > 0
        && m.length <= i64::MAX as usize
        && valid_digest(&m.digest)
        && m.projection.as_ref().is_none_or(Projection::valid)
        && m.causes
            .iter()
            .all(|id| *id > 0 && *id < m.event_seq && causes.insert(*id))
        && m.corrects.is_none_or(|id| id > 0 && id < m.event_seq)
        && m.dependencies.iter().all(|span| {
            span.rev == 1
                && span.start < span.end
                && span.end <= i64::MAX as usize
                && span.source != m.source
                && issued_id(&span.source.0)
        })
}

fn verify_layout(pages: &[ListPage], history: bool) -> Result<()> {
    let first = pages.first().ok_or(Error::NoProgress)?;
    let mut members = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let (coverage, gaps) = page_ranges(&page.members);
        if page.coverage != coverage
            || page.gaps != gaps
            || page.upper != first.upper
            || page.total != first.total
            || page.set_digest != first.set_digest
            || page.start != members.len()
            || page.end.checked_sub(page.start) != Some(page.members.len())
            || page.end > first.total
            || page.done != (page.end == first.total)
            || page.done != (index + 1 == pages.len())
            || page.done != page.next.is_none()
            || page.next.as_ref().is_some_and(String::is_empty)
            || (page.members.is_empty() && (index != 0 || page.total != 0))
            || page.page_digest != list_digest(&page.members)
        {
            return Err(Error::ResyncRequired);
        }
        members.extend_from_slice(&page.members);
    }
    let mut sources = std::collections::BTreeSet::new();
    let mut events = std::collections::BTreeSet::new();
    if members.len() != first.total
        || first.upper > i64::MAX as u64
        || members.windows(2).any(|w| {
            w[0].session != w[1].session
                || (history && (w[0].event_seq >= w[1].event_seq || w[0].tx_seq > w[1].tx_seq))
        })
        || members.iter().any(|m| {
            !valid_member(m)
                || m.event_seq > first.upper
                || !sources.insert(&m.source.0)
                || !events.insert(m.event_seq)
        })
        || list_digest(&members) != first.set_digest
    {
        return Err(Error::ResyncRequired);
    }
    Ok(())
}

impl Handle<'_> {
    pub fn list(&self, filter: &Filter, limit: usize, cursor: Option<&str>) -> Result<ListPage> {
        self.list_query(Some(filter), None, limit, cursor)
    }
    pub fn manifest_list(
        &self,
        manifest: &Manifest,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<ListPage> {
        self.list_query(None, Some(manifest), limit, cursor)
    }
    /// Absent selection means all currently authorized history. Even a
    /// default-valued explicit filter cannot be combined with a manifest.
    pub fn list_query(
        &self,
        filter: Option<&Filter>,
        manifest: Option<&Manifest>,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<ListPage> {
        match (filter, manifest) {
            (Some(_), Some(_)) => Err(Error::Invalid),
            (None, Some(m)) => {
                let _scope = self.store.trace.operation("manifest_list", None, None);
                self.enumerate("manifest_page", None, Some(m), limit, cursor)
            }
            (f, None) => {
                let _scope = self.store.trace.operation("log_list", None, None);
                self.enumerate(
                    "history",
                    Some(f.unwrap_or(&Filter::default())),
                    None,
                    limit,
                    cursor,
                )
            }
        }
    }
    pub fn evidence_list(
        &self,
        manifest: &Manifest,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<ListPage> {
        let _scope = self.store.trace.operation("evidence_list", None, None);
        self.enumerate("evidence_page", None, Some(manifest), limit, cursor)
    }

    pub fn freeze(&self, filter: &Filter, capacity: usize, timeout: Duration) -> Result<Manifest> {
        let _scope = self.store.trace.operation("freeze", None, None);
        self.store.admit_list()?;
        self.pin(filter, None, Pin::new(capacity, timeout))
    }

    fn pin(&self, filter: &Filter, ordered: Option<Ordered>, pin: Pin) -> Result<Manifest> {
        pin.check(0)?;
        let io = &self.store.io;
        let view = io.view(&self.actor)?;
        let mut selection = Selection {
            ordered,
            upper: view.upper,
            grant: view.grant,
            visibility: view.visibility,
            filter: filter.clone(),
            set_digest: String::new(),
        };
        if selection
            .ordered
            .as_ref()
            .is_some_and(|v| v.scope.session != view.session)
        {
            return Err(Error::ResyncRequired);
        }
        let members = self.rebuild(&selection, Some(&pin))?;
        selection.set_digest = list_digest(&members);
        let token = view.sign("manifest", &selection)?;
        view.check(&io.view(&self.actor)?)?;
        pin.check(members.len())?;
        Ok(Manifest { token })
    }

    fn rebuild(&self, select: &Selection, pin: Option<&Pin>) -> Result<Vec<Member>> {
        let io = &self.store.io;
        let Some(ordered) = &select.ordered else {
            return io.members(&self.actor, &select.filter, select.upper, pin);
        };
        let mut members = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for item in &ordered.items {
            if let Some(pin) = pin {
                pin.check(members.len() + 1)?;
            }
            if item.rev != 1
                || !seen.insert(item.event_seq)
                || item.projection.as_ref().is_some_and(|p| !p.valid())
            {
                return Err(Error::ResyncRequired);
            }
            let selected = Filter {
                event: Some(item.event_seq),
                source: Some(item.source.clone()),
                ..select.filter.clone()
            };
            let mut member = io
                .members(&self.actor, &selected, select.upper, pin)?
                .pop()
                .ok_or(Error::ResyncRequired)?;
            if member.stream != ordered.scope.stream || member.session != ordered.scope.session {
                return Err(Error::ResyncRequired);
            }
            member.projection = item.projection.clone();
            members.push(member);
        }
        Ok(members)
    }

    fn enumerate(
        &self,
        purpose: &str,
        filter: Option<&Filter>,
        manifest: Option<&Manifest>,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<ListPage> {
        self.store.admit_list()?;
        if limit == 0 {
            return Err(Error::Invalid);
        }
        let io = &self.store.io;
        let view = io.view(&self.actor)?;
        let proof = manifest.map(|m| digest(m.token.as_bytes()));
        let mut expires = None;
        let (mut select, start, last_key) = if let Some(raw) = cursor {
            let page: Position = view.parse(purpose, raw)?;
            expires = page.expires;
            live(expires)?;
            if filter.is_some_and(|f| *f != page.select.filter) || proof != page.manifest {
                return Err(Error::ResyncRequired);
            }
            (page.select, page.index, page.last_key)
        } else if let Some(m) = manifest {
            (view.parse("manifest", &m.token)?, 0, 0)
        } else {
            (
                Selection {
                    ordered: None,
                    upper: view.upper,
                    grant: view.grant,
                    visibility: view.visibility,
                    filter: filter.ok_or(Error::Invalid)?.clone(),
                    set_digest: String::new(),
                },
                0,
                0,
            )
        };
        if select.upper > view.upper {
            return Err(Error::ResyncRequired);
        }
        let all = self.rebuild(&select, None)?;
        let hash = list_digest(&all);
        if select.grant != view.grant || select.visibility != view.visibility {
            return Err(if select.set_digest == hash {
                Error::ResyncRequired
            } else {
                Error::Denied
            });
        }
        if (!select.set_digest.is_empty() && select.set_digest != hash)
            || (cursor.is_some()
                && (start == 0
                    || start >= all.len()
                    || (if manifest.is_some() {
                        start as u64
                    } else {
                        all[start - 1].event_seq
                    }) != last_key))
        {
            return Err(Error::ResyncRequired);
        }
        let end = start.saturating_add(limit).min(all.len());
        let members = all[start..end].to_vec();
        let done = end == all.len();
        let upper = select.upper;
        select.set_digest = hash.clone();
        let next = if done {
            None
        } else {
            let last_key = if manifest.is_some() {
                end as u64
            } else {
                all[end - 1].event_seq
            };
            Some(view.sign(
                purpose,
                &Position {
                    expires,
                    select,
                    index: end,
                    last_key,
                    manifest: proof,
                },
            )?)
        };
        check_progress(start, end, done, next.as_ref().map(|_| end), false)?;
        crate::stage!("before_list_release");
        live(expires)?;
        view.check(&io.view(&self.actor)?)?;
        crate::observe!("page");
        let (coverage, gaps) = page_ranges(&members);
        Ok(ListPage {
            coverage,
            gaps,
            page_digest: list_digest(&members),
            members,
            next,
            done,
            total: all.len(),
            upper,
            start,
            end,
            set_digest: hash,
        })
    }

    pub fn read_cursor(
        &self,
        source: &SourceId,
        offset: usize,
        max: usize,
        cursor: Option<&str>,
    ) -> Result<(Page, Option<String>)> {
        self.read_bound(None, source, offset, max, cursor)
    }

    pub fn read_manifest(
        &self,
        manifest: &Manifest,
        source: &SourceId,
        offset: usize,
        max: usize,
        cursor: Option<&str>,
    ) -> Result<(Page, Option<String>)> {
        let _scope = self
            .store
            .trace
            .operation("read_manifest", None, Some(source));
        let selection = self.manifest_list(manifest, usize::MAX, None)?;
        if !selection.members.iter().any(|m| &m.source == source) {
            return Err(Error::Denied);
        }
        self.read_bound(
            Some(digest(manifest.token.as_bytes())),
            source,
            offset,
            max,
            cursor,
        )
    }

    fn read_bound(
        &self,
        manifest: Option<String>,
        source: &SourceId,
        offset: usize,
        max: usize,
        cursor: Option<&str>,
    ) -> Result<(Page, Option<String>)> {
        let io = &self.store.io;
        let view = io.view(&self.actor)?;
        // Immutable sources have CHECK(content_revision = 1).
        const REV: u64 = 1;
        let mut position = match cursor {
            None => BodyPosition {
                expires: None,
                digest: String::new(),
                manifest,
                source: source.clone(),
                upper: view.upper,
                grant: view.grant,
                visibility: view.visibility,
                offset,
                rev: REV,
            },
            Some(raw) => view.resume_body(raw, manifest.as_deref(), source, offset, REV)?,
        };
        // Authorization precedes continuation validation of grant changes:
        // actual denial must not be mistaken for a stale-but-usable cursor.
        let page = self.read(source, offset, max)?;
        if position.grant != view.grant
            || position.visibility != view.visibility
            || (cursor.is_some() && position.digest != page.digest)
        {
            return Err(Error::ResyncRequired);
        }
        let next = match page.next {
            Some(n) => {
                position.digest = page.digest.clone();
                position.offset = n;
                Some(view.sign("body", &position)?)
            }
            None => None,
        };
        live(position.expires)?;
        view.check(&io.view(&self.actor)?)?;
        Ok((page, next))
    }
}

pub(crate) struct Pin {
    start: Instant,
    capacity: usize,
    timeout: Duration,
}
impl Pin {
    fn new(capacity: usize, timeout: Duration) -> Self {
        Self {
            start: Instant::now(),
            timeout,
            capacity,
        }
    }
    pub(crate) fn check(&self, count: usize) -> Result<()> {
        if count > self.capacity || self.timeout.is_zero() || self.start.elapsed() > self.timeout {
            return Err(Error::ResyncRequired);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestScope {
    pub binding: Binding,
    pub stream: Stream,
    pub session: String,
    pub residency: u64,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestItem {
    pub event_seq: u64,
    pub source: SourceId,
    pub rev: u64,
    pub projection: Option<Projection>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Projection {
    pub group: String,
    pub state: ProjectionState,
}
impl Projection {
    fn valid(&self) -> bool {
        !self.group.trim().is_empty()
            && match &self.state {
                ProjectionState::Forced(s) | ProjectionState::Unavailable(s) => {
                    !s.trim().is_empty()
                }
                _ => true,
            }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum ProjectionState {
    Present,
    Gap,
    Pending,
    Forced(String),
    Unavailable(String),
    Absent,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ordered {
    scope: ManifestScope,
    items: Vec<ManifestItem>,
}

impl crate::Store {
    /// The host supplies current scope from the owning context. A manifest
    /// can narrow that scope but cannot grant access to a different stream.
    pub fn freeze_ordered(
        &self,
        token: &str,
        current: &ManifestScope,
        requested: &ManifestScope,
        items: &[ManifestItem],
        capacity: usize,
        timeout: Duration,
    ) -> Result<Manifest> {
        let _scope = self.trace.operation("freeze_ordered", None, None);
        self.admit_list()?;
        let pin = Pin::new(capacity, timeout);
        pin.check(items.len())?;
        let reader = self.authenticate(token)?;
        if requested != current
            || current.binding != reader.binding()?
            || current.residency == 0
            || current.session.is_empty()
        {
            return Err(Error::ResyncRequired);
        }
        current.stream.validate()?;
        let filter = Filter {
            stream: Some(current.stream.clone()),
            session: Some(current.session.clone()),
            ..Filter::default()
        };
        reader.pin(
            &filter,
            Some(Ordered {
                scope: current.clone(),
                items: items.to_vec(),
            }),
            pin,
        )
    }
}

impl Handle<'_> {
    pub fn verify_manifest_pages(&self, manifest: &Manifest, pages: &[ListPage]) -> Result<()> {
        verify_layout(pages, false)?;
        let view = self.store.io.view(&self.actor)?;
        let binding = Some(digest(manifest.token.as_bytes()));
        let mut cursor_kind = None;
        for page in pages {
            let Some(raw) = &page.next else {
                continue;
            };
            let (purpose, position) = match view.parse::<Position>("manifest_page", raw) {
                Ok(p) => ("manifest_page", p),
                Err(_) => (
                    "evidence_page",
                    view.parse::<Position>("evidence_page", raw)?,
                ),
            };
            live(position.expires)?;
            if cursor_kind.is_some_and(|kind| kind != purpose)
                || position.manifest != binding
                || position.index != page.end
                || position.last_key != page.end as u64
                || position.select.upper != page.upper
                || position.select.set_digest != page.set_digest
            {
                return Err(Error::ResyncRequired);
            }
            cursor_kind = Some(purpose);
        }
        let proof = self.manifest_list(manifest, usize::MAX, None)?;
        if pages[0].set_digest != proof.set_digest
            || pages[0].upper != proof.upper
            || pages[0].total != proof.total
        {
            return Err(Error::ResyncRequired);
        }
        Ok(())
    }
}

fn wall_ms() -> Result<u64> {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::ResyncRequired)?
        .as_millis()
        .try_into()
        .map_err(|_| Error::ResyncRequired)
}
fn live(expires: Option<u64>) -> Result<()> {
    if let Some(deadline) = expires
        && wall_ms()? >= deadline
    {
        return Err(Error::ResyncRequired);
    }
    Ok(())
}

impl Handle<'_> {
    /// Apply an optional deadline to a continuation, including its successors.
    /// Deadlines never extend. This operation does not expire any saved data.
    pub fn limit_cursor(&self, cursor: &str, lifetime: Duration) -> Result<String> {
        let _scope = self.store.trace.operation("limit_cursor", None, None);
        let view = self.store.io.view(&self.actor)?;
        let deadline =
            wall_ms()?.saturating_add(lifetime.as_millis().try_into().unwrap_or(u64::MAX));
        let shorten = |old: Option<u64>| Some(old.map_or(deadline, |d| d.min(deadline)));
        for purpose in ["history", "manifest_page", "evidence_page"] {
            if let Ok(mut page) = view.parse::<Position>(purpose, cursor) {
                live(page.expires)?;
                page.expires = shorten(page.expires);
                return view.sign(purpose, &page);
            }
        }
        let mut body = view.parse::<BodyPosition>("body", cursor)?;
        live(body.expires)?;
        body.expires = shorten(body.expires);
        view.sign("body", &body)
    }
}
