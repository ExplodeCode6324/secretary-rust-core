//! Host-only fixture capture. Output bytes never enter the event encoder,
//! observer metadata, or a persistent trace volume. Only the holding host
//! can start a view. The opaque handle alone confers no read capability.
use super::*;
use crate::{
    call::{CallRole, CallSlot, CallState, Outcome, Snapshot, Stop, Transmission, probe_fragment},
    types::Principal,
};
use std::ops::Range;

// A field that is absent is different from malformed or explicit null.
// The reference is a digest of an unguessable capture handle, never of
// filtered bytes or an external provider ID.
pub(super) fn reference<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

pub(super) fn valid_reference(e: &Event) -> bool {
    if e.operation != "provider"
        || !matches!(e.stage.as_str(), "fragment" | "before_save" | "reused")
    {
        return e.output.is_none();
    }
    e.output.as_deref().is_some_and(valid_digest)
        && e.proof == "source"
        && e.call.as_ref().is_some_and(|call| {
            call.request.as_deref().is_some_and(valid_digest)
                && call.attempt.as_deref().is_some_and(valid_digest)
                && if e.stage == "reused" {
                    call.state == CallState::Saved && call.stop == Some(Stop::End)
                } else {
                    matches!(call.state, CallState::Sending | CallState::Uncertain)
                }
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum OutputStage {
    Fragment,
    BeforeSave,
    Reused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum OutputKind {
    Text,
    Proposal,
    Maintenance,
}

/// A predicate for synthetic stage evidence only. It does not publish,
/// deliver, or infer adoption from reception, storage or reuse.
#[derive(Clone, Copy, Debug)]
pub struct StageEvidence {
    pub kind: OutputKind,
    pub adopted: bool,
    pub main_committed: bool,
}
impl StageEvidence {
    pub fn is_public_answer(&self) -> bool {
        self.kind == OutputKind::Text && self.adopted && self.main_committed
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct OutputPage {
    pub view: String,
    pub stage: OutputStage,
    pub role: CallRole,
    pub item: usize,
    pub kind: OutputKind,
    pub revision: u64,
    pub index: usize,
    pub bytes: Vec<u8>,
    pub length: usize,
    pub digest: String,
    pub set_digest: String,
    pub cursor: Option<String>,
    pub next: Option<String>,
    pub masked: bool,
    /// End of a whole, unmasked reception. Never implies a Main answer.
    pub complete: bool,
    pub page_digest: String,
}

impl OutputPage {
    fn checksum(&self) -> String {
        digest(
            &serde_json::to_vec(&(
                &self.view,
                (self.stage, self.role, self.item, self.kind),
                self.revision,
                self.index,
                self.length,
                &self.digest,
                &self.set_digest,
                &self.cursor,
                &self.next,
                self.masked,
                self.complete,
            ))
            .expect("plain output metadata"),
        )
    }
}

/// Checks consistency of a complete visible item. A truncated stream and
/// a restricted subrange cannot establish the whole response.
pub fn verify_output_pages(pages: &[OutputPage]) -> bool {
    let Some(first) = pages.first() else {
        return false;
    };
    let mut hash = Sha256::new();
    let mut cursor = None;
    let mut seen = std::collections::HashSet::new();
    for (i, p) in pages.iter().enumerate() {
        let last = i + 1 == pages.len();
        if p.view != first.view
            || !issued_id(&p.view)
            || p.stage != first.stage
            || p.role != CallRole::Main
            || p.item != 0
            || p.kind != OutputKind::Text
            || p.stage == OutputStage::Fragment
            || p.masked
            || p.revision == 0
            || p.revision != first.revision
            || p.index != i
            || p.cursor.as_ref() != cursor
            || !seen.insert(&p.cursor)
            || p.bytes.is_empty()
            || p.length != p.bytes.len()
            || p.digest != digest(&p.bytes)
            || p.set_digest != first.set_digest
            || p.page_digest != p.checksum()
            || p.next.is_none() != last
            || p.complete != last
        {
            return false;
        }
        hash.update(&p.bytes);
        cursor = p.next.as_ref();
    }
    hex::encode(hash.finalize()) == first.set_digest
}

// Store no raw frames, credential, provider metadata, hidden fields or
// unapproved bytes. Saved bodies are fetched afresh through CallPort.
pub(super) struct Capture {
    actor: Principal,
    slot: CallSlot,
    binding: String,
    revision: u64,
    call_revision: u64,
    grants: u64,
    visibility: u64,
    stage: OutputStage,
    range: Range<usize>,
    masked: bool,
    set_digest: String,
    fragment: Option<Vec<u8>>,
    reader: Option<(Grant, Grant)>,
    position: usize,
    index: usize,
    next: Option<String>,
}

impl Trace {
    pub(super) fn drop_outputs(&self, grant: &Grant) {
        self.outputs.borrow_mut().retain(|_, capture| {
            match &capture.reader {
                Some((o, g)) => o != grant && g != grant,
                // Even an as-yet undelivered capture must not survive
                // revocation and become readable on a later connection.
                None => {
                    !matches!(grant.capability, Capability::Observe | Capability::Output)
                        || grant.principal != capture.actor.0
                }
            }
        });
    }

    fn output_permitted(&self, observe: &Grant, output: &Grant) -> bool {
        observe.scope == "main"
            && observe.connection == output.connection
            && self.permits(observe, Capability::Observe)
            && self.permits(output, Capability::Output)
            && !self.restricted(observe)
    }
}

fn snapshot_binding(snapshot: &Snapshot) -> Result<String, Error> {
    serde_json::to_vec(snapshot)
        .map(|bytes| digest(&bytes))
        .map_err(|_| Error::Denied)
}

impl Handle<'_> {
    /// The trusted host independently approves the complete public text
    /// from a known test input, never by echoing a provider response back as
    /// an allowlist. The range is the only portion it elects to disclose.
    pub fn capture_saved_output(
        &self,
        expected: &Snapshot,
        approved: &[u8],
        range: Range<usize>,
    ) -> Result<String, Error> {
        self.capture_output(&expected.slot, approved, range, |snapshot| {
            let saved = snapshot.saved.as_ref().ok_or(Error::Denied)?;
            if snapshot != expected
                || snapshot.state != CallState::Saved
                || snapshot.current_attempt.as_ref() != Some(&saved.attempt_id)
                || saved.stop != Stop::End
                || saved.output_digest != digest(approved)
            {
                return Err(Error::Denied);
            }
            let bytes = self.store.io.saved_output(&self.actor, &expected.slot)?;
            Ok((OutputStage::Reused, bytes))
        })
    }

    /// Inspect a genuine transport result while its original attempt is
    /// still unresolved. Never synthesize a terminator or consume a permit.
    pub fn capture_fragment(
        &self,
        transmission: &Transmission,
        approved: &[u8],
        range: Range<usize>,
    ) -> Result<String, Error> {
        self.capture_output(transmission.slot(), approved, range, |snapshot| {
            if !matches!(snapshot.state, CallState::Sending | CallState::Uncertain)
                || snapshot.current_attempt.as_deref() != Some(transmission.attempt_id())
            {
                return Err(Error::Denied);
            }
            match transmission.outcome() {
                Outcome::Complete {
                    stop: Stop::End,
                    output,
                    ..
                } => Ok((OutputStage::BeforeSave, output.clone())),
                Outcome::Uncertain => probe_fragment(transmission)
                    .map(|b| (OutputStage::Fragment, b))
                    .ok_or(Error::Denied),
                _ => Err(Error::Denied),
            }
        })
    }

    fn capture_output(
        &self,
        slot: &CallSlot,
        approved: &[u8],
        range: Range<usize>,
        resolve: impl FnOnce(&Snapshot) -> Result<(OutputStage, Vec<u8>), Error>,
    ) -> Result<String, Error> {
        let t = &self.store.trace;
        if !t.can_capture() || range.is_empty() || range.end > approved.len() {
            return Err(Error::Denied);
        }
        let _scope = t.operation("provider", None, None);
        actor(&self.actor.0);
        self.store.require_ready()?;
        let status = self.store.status()?;
        let state = self.store.io.call_status(&self.actor, slot)?;
        let snapshot = &state.snapshot;
        call_state(snapshot);
        let (stage, bytes) = resolve(snapshot)?;
        if bytes != approved || !t.can_capture() {
            return Err(Error::Denied);
        }
        let visible = &bytes[range.clone()];
        let capture = Capture {
            actor: self.actor.clone(),
            slot: slot.clone(),
            binding: snapshot_binding(snapshot)?,
            // Never expose the business transaction sequence as an output version.
            revision: t.next_output_revision()?,
            call_revision: state.revision,
            grants: status.grant_revision,
            visibility: status.visibility_epoch,
            stage,
            masked: range.len() != bytes.len(),
            range,
            set_digest: digest(visible),
            fragment: (stage != OutputStage::Reused).then(|| visible.to_vec()),
            reader: None,
            position: 0,
            index: 0,
            next: None,
        };
        let view = random_id();
        let mut outputs = t.outputs.borrow_mut();
        if outputs.len() >= view::MAX_VIEWS
            && let Some(old) = outputs.keys().next().cloned()
        {
            outputs.remove(&old);
        }
        outputs.insert(view.clone(), capture);
        update(|ctx| {
            ctx.base.output = Some(digest(view.as_bytes()));
            ctx.emit(match stage {
                OutputStage::Fragment => "fragment",
                OutputStage::BeforeSave => "before_save",
                OutputStage::Reused => "reused",
            });
            ctx.base.output = None;
        });
        Ok(view)
    }
}

impl Capture {
    fn read(&self, store: &Store) -> Result<Vec<u8>, Error> {
        store.require_ready()?;
        let status = store.status()?;
        let domain = &store.trace.identity;
        if domain.domain_id != status.domain_id
            || domain.restore_epoch != status.restore_epoch
            || domain.takeover_id != status.takeover_id
            || status.grant_revision != self.grants
            || status.visibility_epoch != self.visibility
        {
            return Err(Error::Denied);
        }
        // Both lookups recheck the exact owner, source revisions and
        // transitive access. Reuse also verifies every pin and raw frame.
        let state = store.io.call_status(&self.actor, &self.slot)?;
        if self.call_revision != state.revision
            || snapshot_binding(&state.snapshot)? != self.binding
        {
            return Err(Error::Denied);
        }
        let bytes = if let Some(fragment) = &self.fragment {
            fragment.clone()
        } else {
            let saved = store.io.saved_output(&self.actor, &self.slot)?;
            saved.get(self.range.clone()).ok_or(Error::Denied)?.to_vec()
        };
        if digest(&bytes) != self.set_digest {
            return Err(Error::Denied);
        }
        Ok(bytes)
    }
}

impl Store {
    /// An output view is single-pass and bound to one granted connection.
    /// A denied read returns no content, dimensions, reference or progress.
    pub fn output_page(
        &self,
        observe: &Grant,
        output: &Grant,
        view: &str,
        cursor: Option<&str>,
        max_bytes: usize,
    ) -> Result<OutputPage, Error> {
        let t = &self.trace;
        if !t.output_permitted(observe, output) || max_bytes == 0 {
            return Err(Error::Denied);
        }
        self.admit_list()?;
        let mut outputs = t.outputs.borrow_mut();
        let capture = outputs.get_mut(view).ok_or(Error::Denied)?;
        if capture.actor.0 != observe.principal
            || capture
                .reader
                .as_ref()
                .is_some_and(|(o, g)| o != observe || g != output)
            || capture.next.as_deref() != cursor
            || (cursor.is_none() && capture.index != 0)
        {
            return Err(Error::Denied);
        }
        let Ok(bytes) = capture.read(self) else {
            outputs.remove(view);
            return Err(Error::Denied);
        };
        if !t.output_permitted(observe, output) {
            outputs.remove(view);
            return Err(Error::Denied);
        }
        let end = capture.position.saturating_add(max_bytes).min(bytes.len());
        let visible = bytes[capture.position..end].to_vec();
        let next = (end < bytes.len()).then(random_id);
        let mut page = OutputPage {
            view: view.to_owned(),
            stage: capture.stage,
            role: capture.slot.role,
            item: 0,
            kind: OutputKind::Text,
            revision: capture.revision,
            index: capture.index,
            length: visible.len(),
            digest: digest(&visible),
            bytes: visible,
            set_digest: capture.set_digest.clone(),
            cursor: cursor.map(str::to_owned),
            next: next.clone(),
            masked: capture.masked,
            complete: next.is_none() && !capture.masked && capture.stage != OutputStage::Fragment,
            page_digest: String::new(),
        };
        page.page_digest = page.checksum();
        capture
            .reader
            .get_or_insert_with(|| (observe.clone(), output.clone()));
        capture.next = next;
        capture.position = end;
        capture.index += 1;
        Ok(page)
    }
}
