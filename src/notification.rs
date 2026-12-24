//! Local Notification inbox projection for WP06.
//!
//! Pure deterministic state: no SQL, no external delivery, no clock/random
//! access, and no hidden authority. The host exclusively resolves authority,
//! Master guards, approval consumption, and per-page source visibility.
use crate::types::{Result, digest, valid_digest};
use crate::{Error, SourceId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const NOTICE_ID_DOMAIN: &str = "notification.notice";
const FILTER_DIGEST_DOMAIN: &str = "notification.filter";
const SET_DIGEST_DOMAIN: &str = "notification.set";
const PAGE_DIGEST_DOMAIN: &str = "notification.page";

fn non_empty(value: &str) -> Result<()> {
    if value.trim().is_empty() {
        return Err(Error::Invalid);
    }
    Ok(())
}

/// Legacy triple-only identifier. Retained for validating stored v1 notices.
/// New references must use the ID returned by publication.
pub fn notice_id(origin: &str, purpose: &str, occurrence: &str) -> Result<String> {
    non_empty(origin)?;
    non_empty(purpose)?;
    non_empty(occurrence)?;
    let raw = serde_json::to_vec(&(1u8, NOTICE_ID_DOMAIN, origin, purpose, occurrence))
        .map_err(|_| Error::Invalid)?;
    Ok(format!("notice-{}", digest(&raw)))
}

// Independently initialized domains can receive the very same authorization
// triple. Bind a new identifier to its first domain-local source. A later
// restatement still finds the original notice by triple before deriving an ID.
fn publication_id(
    source: &SourceId,
    origin: &str,
    purpose: &str,
    occurrence: &str,
) -> Result<String> {
    non_empty(&source.0)?;
    let triple = notice_id(origin, purpose, occurrence)?;
    let raw =
        serde_json::to_vec(&(2u8, NOTICE_ID_DOMAIN, source, triple)).map_err(|_| Error::Invalid)?;
    Ok(format!("notice-{}", digest(&raw)))
}

/// Persisted local inbox notice.
///
/// Uniqueness is keyed by `(origin, purpose, occurrence)`. Publication,
/// per-client presentation (`presented`), and Master read (`read_ms`) remain
/// strictly separate facts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notice {
    pub id: String,
    pub source: SourceId,
    pub origin: String,
    pub purpose: String,
    pub occurrence: String,
    pub message: String,
    pub published_ms: u64,
    #[serde(default)]
    pub read_ms: Option<u64>,
    #[serde(default)]
    pub presented: BTreeMap<String, u64>,
}

impl Default for Notice {
    fn default() -> Self {
        Self {
            id: String::new(),
            source: SourceId(String::new()),
            origin: String::new(),
            purpose: String::new(),
            occurrence: String::new(),
            message: String::new(),
            published_ms: 0,
            read_ms: None,
            presented: BTreeMap::new(),
        }
    }
}

impl Notice {
    pub fn validate(&self) -> Result<()> {
        non_empty(&self.source.0)?;
        if self.id != publication_id(&self.source, &self.origin, &self.purpose, &self.occurrence)?
            && self.id != notice_id(&self.origin, &self.purpose, &self.occurrence)?
        {
            return Err(Error::Invalid);
        }
        non_empty(&self.message)?;
        for client in self.presented.keys() {
            non_empty(client)?;
        }
        Ok(())
    }
}

/// Filter criteria for stable local inbox pagination.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoticeFilter {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub source: Option<SourceId>,
    #[serde(default)]
    pub unread_only: bool,
}

impl NoticeFilter {
    pub fn validate(&self) -> Result<()> {
        if let Some(ref id) = self.id {
            non_empty(id)?;
        }
        if let Some(ref source) = self.source {
            non_empty(&source.0)?;
        }
        Ok(())
    }

    fn matches(&self, notice: &Notice) -> bool {
        if self.id.as_deref().is_some_and(|id| notice.id != id) {
            return false;
        }
        if self.source.as_ref().is_some_and(|s| &notice.source != s) {
            return false;
        }
        if self.unread_only && notice.read_ms.is_some() {
            return false;
        }
        true
    }

    fn digest(&self) -> Result<String> {
        let raw =
            serde_json::to_vec(&(1u8, FILTER_DIGEST_DOMAIN, self)).map_err(|_| Error::Invalid)?;
        Ok(digest(&raw))
    }
}

/// Continuation cursor binding the pinned snapshot upper bound, filter digest,
/// visible member set digest, and last returned notice ID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoticeCursor {
    pub filter_digest: String,
    pub set_digest: String,
    pub upper: usize,
    pub offset: usize,
    pub last_id: String,
}

/// One page of authorized, visible local notices.
///
/// `total` counts only notices currently visible to the caller and never
/// discloses hidden or withdrawn notices.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoticePage {
    pub notices: Vec<Notice>,
    pub total: usize,
    pub upper: usize,
    pub start: usize,
    pub end: usize,
    pub done: bool,
    pub next: Option<NoticeCursor>,
    pub page_digest: String,
    pub set_digest: String,
}

fn set_digest_for(notices: &[&Notice]) -> Result<String> {
    let items: Vec<(&str, &str, u64, String)> = notices
        .iter()
        .map(|n| {
            (
                n.id.as_str(),
                n.source.0.as_str(),
                n.published_ms,
                digest(n.message.as_bytes()),
            )
        })
        .collect();
    let raw = serde_json::to_vec(&(1u8, SET_DIGEST_DOMAIN, items)).map_err(|_| Error::Invalid)?;
    Ok(digest(&raw))
}

fn page_digest_for(notices: &[Notice]) -> Result<String> {
    let raw =
        serde_json::to_vec(&(1u8, PAGE_DIGEST_DOMAIN, notices)).map_err(|_| Error::Invalid)?;
    Ok(digest(&raw))
}

/// Verify that a sequence of pages assembled by a consumer is complete,
/// contiguous, deterministically ordered, and consistent with its digests.
///
/// Bounds are derived from the supplied pages rather than trusting `total`, so
/// spoofed counts cannot trigger capacity panics or uncontrolled allocations.
pub fn verify_pages(pages: &[NoticePage]) -> Result<()> {
    let first = pages.first().ok_or(Error::NoProgress)?;
    if !valid_digest(&first.set_digest) {
        return Err(Error::ResyncRequired);
    }
    let actual_total = pages
        .iter()
        .try_fold(0usize, |acc, page| acc.checked_add(page.notices.len()))
        .ok_or(Error::ResyncRequired)?;
    if actual_total != first.total || first.total > first.upper {
        return Err(Error::ResyncRequired);
    }

    let mut assembled: Vec<&Notice> = Vec::with_capacity(actual_total);
    let mut filter_digest: Option<&str> = None;

    for (index, page) in pages.iter().enumerate() {
        if page.upper != first.upper
            || page.total != first.total
            || page.set_digest != first.set_digest
            || page.start != assembled.len()
            || page.end.checked_sub(page.start) != Some(page.notices.len())
            || page.end > first.total
            || page.done != (page.end == first.total)
            || page.done != (index + 1 == pages.len())
            || page.done != page.next.is_none()
            || (page.notices.is_empty() && (index != 0 || page.total != 0))
            || page.page_digest != page_digest_for(&page.notices)?
        {
            return Err(Error::ResyncRequired);
        }
        if let Some(ref cursor) = page.next {
            if !valid_digest(&cursor.filter_digest)
                || cursor.set_digest != first.set_digest
                || cursor.upper != first.upper
                || cursor.offset != page.end
                || page
                    .notices
                    .last()
                    .is_none_or(|last| last.id != cursor.last_id)
            {
                return Err(Error::ResyncRequired);
            }
            if let Some(expected) = filter_digest {
                if expected != cursor.filter_digest {
                    return Err(Error::ResyncRequired);
                }
            } else {
                filter_digest = Some(&cursor.filter_digest);
            }
        }
        for notice in &page.notices {
            notice.validate().map_err(|_| Error::ResyncRequired)?;
            assembled.push(notice);
        }
    }

    if assembled.len() != first.total
        || assembled
            .windows(2)
            .any(|w| (w[0].published_ms, w[0].id.as_str()) >= (w[1].published_ms, w[1].id.as_str()))
        || set_digest_for(&assembled)? != first.set_digest
    {
        return Err(Error::ResyncRequired);
    }
    Ok(())
}

/// Persisted local notification inbox projected from committed events.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inbox {
    pub notices: Vec<Notice>,
}

impl Inbox {
    /// Validate internal invariants of a persisted or reconstructed inbox.
    pub fn validate(&self) -> Result<()> {
        let mut ids = BTreeSet::new();
        let mut triples = BTreeSet::new();
        for notice in &self.notices {
            notice.validate()?;
            if !ids.insert(notice.id.as_str()) {
                return Err(Error::Conflict);
            }
            if !triples.insert((
                notice.origin.as_str(),
                notice.purpose.as_str(),
                notice.occurrence.as_str(),
            )) {
                return Err(Error::Conflict);
            }
        }
        Ok(())
    }

    /// Look up a notice by its unique `(origin, purpose, occurrence)` triple.
    ///
    /// Returns `Ok(Some(original))` when published with identical message bytes,
    /// `Err(Error::Conflict)` on changed bytes for the same triple, and
    /// `Ok(None)` when not yet published.
    pub fn lookup(
        &self,
        origin: &str,
        purpose: &str,
        occurrence: &str,
        message: &str,
    ) -> Result<Option<Notice>> {
        non_empty(origin)?;
        non_empty(purpose)?;
        non_empty(occurrence)?;
        non_empty(message)?;
        let Some(existing) = self
            .notices
            .iter()
            .find(|n| n.origin == origin && n.purpose == purpose && n.occurrence == occurrence)
        else {
            return Ok(None);
        };
        if existing.message.as_bytes() == message.as_bytes() {
            Ok(Some(existing.clone()))
        } else {
            Err(Error::Conflict)
        }
    }

    /// Publish a local notice into the inbox.
    ///
    /// Idempotent on `(origin, purpose, occurrence)` with identical message
    /// bytes: returns the original notice without altering `published_ms`,
    /// `presented`, or `read_ms`. Returns `Err(Error::Conflict)` on changed
    /// bytes for the same triple. No state changes occur on failed validation.
    pub fn publish(
        &mut self,
        source: &SourceId,
        origin: &str,
        purpose: &str,
        occurrence: &str,
        message: &str,
        now_ms: u64,
    ) -> Result<Notice> {
        non_empty(&source.0)?;
        if let Some(existing) = self.lookup(origin, purpose, occurrence, message)? {
            return Ok(existing);
        }
        let id = publication_id(source, origin, purpose, occurrence)?;
        if self.notices.iter().any(|n| n.id == id) {
            return Err(Error::Conflict);
        }
        let notice = Notice {
            id,
            source: source.clone(),
            origin: origin.to_owned(),
            purpose: purpose.to_owned(),
            occurrence: occurrence.to_owned(),
            message: message.to_owned(),
            published_ms: now_ms,
            read_ms: None,
            presented: BTreeMap::new(),
        };
        self.notices.push(notice.clone());
        Ok(notice)
    }

    /// Record a receipt for an existing notice and return the first-recorded
    /// timestamp in milliseconds.
    ///
    /// - `client == Some(client_id)`: `Presented`, deduplicated per client;
    ///   never modifies `read_ms`.
    /// - `client == None`: `Read` (host enforces Master guard); preserves first
    ///   `read_ms` and never fabricates `presented`.
    pub fn acknowledge(&mut self, id: &str, client: Option<&str>, now_ms: u64) -> Result<u64> {
        non_empty(id)?;
        if let Some(client_id) = client {
            non_empty(client_id)?;
        }
        let notice = self
            .notices
            .iter_mut()
            .find(|n| n.id == id)
            .ok_or(Error::MissingObject)?;
        match client {
            Some(client_id) => Ok(*notice
                .presented
                .entry(client_id.to_owned())
                .or_insert(now_ms)),
            None => Ok(*notice.read_ms.get_or_insert(now_ms)),
        }
    }

    /// Stable local pagination with id/source/unread filtering and per-page
    /// host source visibility checks.
    pub fn page<F>(
        &self,
        filter: &NoticeFilter,
        limit: usize,
        cursor: Option<&NoticeCursor>,
        mut is_visible: F,
    ) -> Result<NoticePage>
    where
        F: FnMut(&SourceId) -> Result<bool>,
    {
        if limit == 0 {
            return Err(Error::Invalid);
        }
        filter.validate()?;
        let filter_digest = filter.digest()?;

        let (upper, start) = match cursor {
            None => (self.notices.len(), 0usize),
            Some(c) => {
                if !valid_digest(&c.filter_digest)
                    || !valid_digest(&c.set_digest)
                    || c.filter_digest != filter_digest
                    || c.upper > self.notices.len()
                    || c.offset == 0
                    || c.last_id.trim().is_empty()
                {
                    return Err(Error::ResyncRequired);
                }
                (c.upper, c.offset)
            }
        };

        let mut visible: Vec<&Notice> = Vec::new();
        for notice in &self.notices[..upper] {
            if filter.matches(notice) && is_visible(&notice.source)? {
                visible.push(notice);
            }
        }
        visible.sort_by(|a, b| {
            a.published_ms
                .cmp(&b.published_ms)
                .then_with(|| a.id.cmp(&b.id))
        });

        let set_digest = set_digest_for(&visible)?;
        if let Some(c) = cursor
            && (c.set_digest != set_digest
                || start >= visible.len()
                || visible[start - 1].id != c.last_id)
        {
            return Err(Error::ResyncRequired);
        }

        let total = visible.len();
        let end = start.saturating_add(limit).min(total);
        let notices: Vec<Notice> = visible[start..end].iter().map(|n| (*n).clone()).collect();
        let done = end == total;
        let next = if done {
            None
        } else {
            let last_id = notices.last().ok_or(Error::NoProgress)?.id.clone();
            Some(NoticeCursor {
                filter_digest,
                set_digest: set_digest.clone(),
                upper,
                offset: end,
                last_id,
            })
        };
        let page_digest = page_digest_for(&notices)?;

        Ok(NoticePage {
            notices,
            total,
            upper,
            start,
            end,
            done,
            next,
            page_digest,
            set_digest,
        })
    }
}
