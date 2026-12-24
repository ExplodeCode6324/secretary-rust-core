//! Call receipts are an append-only chain. Its prepare row owns all immutable
//! request pins. An intent row IS a debit. A result points at its exact intent.
//! Replaying rows can reconstruct state but never a transmission capability.
use super::{Local, verify_input};
use crate::application::UnitOfWork;
use crate::call::*;
use crate::domain::{Object, Role};
use crate::log::Span;
use crate::types::*;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

mod recovery;
use recovery::{Decision, Recovery, Renewal, Review};

fn canonical(value: &impl Serialize) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|_| Error::Invalid)
}

// The physical CAS stores whole byte strings, version 1. The logical role is
// checked separately: none of these rows can resolve as a Log attachment.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Pin {
    digest: String,
    length: usize,
}

impl Pin {
    fn from(bytes: &[u8]) -> Self {
        Self {
            digest: digest(bytes),
            length: bytes.len(),
        }
    }

    fn object(&self) -> Object {
        Object {
            role: Role::Attachment,
            digest: self.digest.clone(),
            length: self.length,
            format: "binary",
            version: 1,
        }
    }

    fn read(&self, local: &Local) -> Result<Vec<u8>> {
        local.dir.read(&self.object())
    }

    fn publish(local: &Local, bytes: &[u8]) -> Result<Self> {
        let pin = Self::from(bytes);
        local.publish(&pin.object(), bytes)?;
        Ok(pin)
    }

    fn verify(&self, local: &Local, expected: &[u8]) -> Result<()> {
        if self.read(local)? != expected {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Preparation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exits: Option<crate::context::Assembly>,
    request_id: String,
    predecessor: Option<Box<Snapshot>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    renewal: Option<Renewal>,
    settings_rev: u64,
    context_rev: u64,
    backoff_ms: u64,
    input: crate::log::InputRef,
    history: Vec<Span>,
    step: Option<u64>,
    pages: Vec<Span>,
    timeout_ms: u64,
    retry_limit: u32,
    grant_rev: u64,
    credit: u64,
    valid_until_ms: u64,
    checkpoint: Pin,
    inspection: Pin,
    tools: Pin,
    wire: Pin,
}

impl Preparation {
    // Re-planning is a compare-and-swap on the last durable version, not
    // an implicit permission to retry. Do not discard a previous intent.
    fn replaces(&self, previous: &Chain, at_ms: u64) -> bool {
        let s = &previous.snapshot;
        let old = &previous.first;
        if self.predecessor.as_deref() != Some(s)
            || self.step != old.step
            || self.input != old.input
            || self.grant_rev < old.grant_rev
            || self.settings_rev < old.settings_rev
            || self.context_rev < old.context_rev
            || self.backoff_ms != old.backoff_ms
        {
            return false;
        }
        if let Some(decision) = &self.renewal {
            return s.state == CallState::Closed
                && previous.recovery.disposition == Some(Disposition::ExpiredUnsent)
                && previous.tail == decision.revision
                && valid_digest(&decision.basis)
                && canonical(&previous.status("")).is_ok_and(|b| digest(&b) == decision.expected)
                && s.attempts == 0
                && s.debits == 0
                && previous.recovery.attempts.is_empty()
                && at_ms >= s.deadline_ms
                && self.retry_limit <= old.retry_limit
                && self.credit > 0
                && self.credit <= s.remaining
                && self.wire == old.wire
                && self.history == old.history
                && self.tools == old.tools
                && (self.step.is_some() || self.tools == Pin::from(b"[]"));
        }
        // A Main capacity successor is a separate, explicitly authorized
        // request. Its one permitted send is still charged to the same turn.
        let capacity = previous.rejected_step()
            && self.settings_rev > old.settings_rev
            && self.retry_limit == 0
            && self.credit == 1;
        let eligible = s.state == CallState::Prepared
            || capacity
            || (s.state == CallState::Closed
                && previous.recovery.disposition == Some(Disposition::Capacity)
                && self.wire != old.wire);
        // Only a newer settings revision can tighten inherited terms.
        // Elapsed time and all successful intent commits still count.
        let policy = (self.timeout_ms == old.timeout_ms && self.retry_limit == old.retry_limit)
            || (self.settings_rev > old.settings_rev
                && self.timeout_ms <= old.timeout_ms
                && self.retry_limit <= old.retry_limit);
        eligible
            && policy
            && (capacity || s.attempts <= self.retry_limit)
            && s.saved.is_none()
            && at_ms >= s.prepared_ms
            && at_ms < s.deadline_ms
            && deadline(s.prepared_ms, self.timeout_ms).is_ok_and(|d| at_ms < d)
            && self.credit == old.credit
            && self.checkpoint != old.checkpoint
    }

    fn pins(&self) -> Vec<Edge<'_>> {
        vec![
            ("checkpoint", "json", &self.checkpoint),
            ("inspection", "json", &self.inspection),
            ("tools", "json", &self.tools),
            ("wire", "json", &self.wire),
        ]
    }

    fn spans(&self) -> impl Iterator<Item = Span> + '_ {
        self.history
            .iter()
            .chain(&self.pages)
            .cloned()
            .chain(std::iter::once(Span {
                source: self.input.receipt.source_id.clone(),
                rev: 1,
                start: 0,
                end: self.input.length,
            }))
    }

    fn verify_frozen(&self, local: &Local, plan: &RequestPlan, frozen: &Frozen) -> Result<Vec<u8>> {
        self.checkpoint.verify(local, &canonical(plan)?)?;
        self.inspection
            .verify(local, &canonical(&frozen.inspection)?)?;
        self.tools.verify(local, &canonical(&plan.tools)?)?;
        let bytes = self.wire.read(local)?;
        if bytes != frozen.wire {
            return Err(Error::Conflict);
        }
        // Dispatch uses the bytes recovered from the pin, not a re-encoding.
        Ok(bytes)
    }
}

type Edge<'a> = (&'static str, &'static str, &'a Pin);

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum ResultKind {
    Saved { saved: Box<Saved>, output: Pin },
    Uncertain,
    Rejected(u16),
    Transient,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Change {
    Prepare(Box<Preparation>),
    Review(Box<Review>),
    Begin {
        attempt: String,
        boot: String,
    },
    Finish {
        attempt: String,
        frames: Pin,
        outcome: Box<ResultKind>,
    },
}

impl Change {
    fn index(&self) -> (&'static str, &str) {
        match self {
            Self::Prepare(prep) => ("prepare", &prep.request_id),
            Self::Review(review) => ("finish", &review.id),
            Self::Begin { attempt, .. } => ("begin", attempt),
            Self::Finish { attempt, .. } => ("finish", attempt),
        }
    }

    fn pins(&self) -> Vec<Edge<'_>> {
        match self {
            Self::Prepare(prep) => prep.pins(),
            Self::Begin { .. } => vec![],
            Self::Finish {
                frames, outcome, ..
            } => outcome.pins(frames),
            Self::Review(review) => review.pins(),
        }
    }

    fn boundary(&self, key: CommandId<'_>, after: bool) {
        // Each boundary is outside the interval in which the commit itself
        // may be ambiguous. The marker covers the actual COMMIT syscall.
        let _ = key;
        match (self, after) {
            (Self::Prepare(first), false) if first.renewal.is_some() => {
                crate::boundary!("call_renew_before_commit", key.as_str())
            }
            (Self::Prepare(first), true) if first.renewal.is_some() => {
                crate::boundary!("call_renew_after_commit", key.as_str())
            }
            (Self::Review(_), false) => {
                crate::boundary!("call_control_before_commit", key.as_str())
            }
            (Self::Review(_), true) => crate::boundary!("call_control_after_commit", key.as_str()),
            (Self::Prepare(_), false) => {
                crate::boundary!("call_prepare_before_commit", key.as_str())
            }
            (Self::Prepare(_), true) => crate::boundary!("call_prepare_after_commit", key.as_str()),
            (Self::Begin { .. }, false) => {
                crate::boundary!("call_begin_before_commit", key.as_str())
            }
            (Self::Begin { .. }, true) => crate::boundary!("call_begin_after_commit", key.as_str()),
            (Self::Finish { .. }, false) => {
                crate::boundary!("call_save_before_commit", key.as_str())
            }
            (Self::Finish { .. }, true) => crate::boundary!("call_save_after_commit", key.as_str()),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Transition {
    slot: CallSlot,
    at_ms: u64,
    change: Change,
}

fn stamp(
    id: &Identity,
    actor: &str,
    key: &str,
    tx: u64,
    event: u64,
    body: &[u8],
) -> Result<String> {
    Ok(digest(&canonical(&(
        "call.v2",
        id,
        actor,
        key,
        tx,
        event,
        digest(body),
    ))?))
}

fn deadline(at_ms: u64, timeout_ms: u64) -> Result<u64> {
    at_ms
        .checked_add(timeout_ms)
        .filter(|n| at_ms > 0 && timeout_ms > 0 && *n <= i64::MAX as u64)
        .ok_or(Error::Invalid)
}

struct Chain {
    first: Box<Preparation>,
    recovery: Recovery,
    snapshot: Snapshot,
    boot: Option<String>,
    result: Option<(Pin, Pin)>,
    saved_event: Option<u64>,
    tail: u64,
}

impl Chain {
    fn rejected_step(&self) -> bool {
        self.first.step.is_some()
            && self.snapshot.state == CallState::Closed
            && self.recovery.disposition == Some(Disposition::Capacity)
            && self.snapshot.attempts == self.snapshot.max_attempts
            && self.snapshot.remaining == 0
    }

    // Ending an unsent binding is distinct from renewing an entire
    // never-sent chain. Only the latter needs zero lifetime debits.
    fn can_cancel_unsent(&self) -> bool {
        let s = &self.snapshot;
        if s.state != CallState::Prepared || s.current_attempt.is_some() {
            return false;
        }
        if s.attempts == 0 {
            return s.debits == 0 && self.recovery.attempts.is_empty();
        }
        // Chain::apply admits a charged Closed predecessor of a Main
        // preparation only on a verified capacity rejection. Every recorded
        // intent must have belonged to that predecessor.
        self.first.step.is_some()
            && self.first.predecessor.as_ref().is_some_and(|old| {
                old.state == CallState::Closed
                    && s.attempts == old.attempts
                    && s.debits == old.debits
                    && self.recovery.attempts.len() == old.attempts as usize
            })
    }

    // A replan may have dropped history. A disclosure about this request
    // cannot be used to reveal an attempt from an earlier generation.
    fn observe_history(&self) {
        let inherited = self
            .first
            .predecessor
            .as_ref()
            .map_or(0, |s| s.attempts as usize);
        let attempts = self.recovery.attempts.get(inherited..).unwrap_or_default();
        crate::trace::call_history(
            &self.snapshot.request_id,
            attempts.iter().rev().nth(1).map(String::as_str),
            self.recovery.first_failure,
        );
    }

    // Rebuild only from durable, typed decisions. No present-day clock,
    // credentials, template, price, or model limits can alter an old receipt.
    fn apply(prev: Option<Self>, tx: u64, event: u64, change: Transition) -> Result<Self> {
        let Transition {
            slot,
            at_ms,
            change,
        } = change;
        if at_ms == 0 || at_ms > i64::MAX as u64 || !issued_id(change.index().1) {
            return Err(Error::Domain);
        }
        match change {
            Change::Prepare(first) => {
                if first.input.receipt.source_id != slot.owner
                    || first.step.unwrap_or(0) != slot.ordinal
                    || first.settings_rev == 0
                    || first.context_rev == 0
                    || first.credit > i64::MAX as u64
                    || first.grant_rev == 0
                    || first.valid_until_ms <= at_ms
                    || !first.history.len().is_multiple_of(2)
                {
                    return Err(Error::Domain);
                }
                let mut recovery = Recovery::default();
                let mut max_attempts = first.retry_limit.checked_add(1).ok_or(Error::Domain)?;
                let (prepared_ms, deadline_ms, attempts, debits, remaining) = match prev {
                    None if slot.generation == 0
                        && first.predecessor.is_none()
                        && first.renewal.is_none() =>
                    {
                        (
                            at_ms,
                            deadline(at_ms, first.timeout_ms).map_err(|_| Error::Domain)?,
                            0,
                            0,
                            first.credit,
                        )
                    }
                    Some(parent)
                        if parent.snapshot.slot.generation.checked_add(1)
                            == Some(slot.generation)
                            && first.replaces(&parent, at_ms) =>
                    {
                        let old = &parent.snapshot;
                        let capacity = parent.rejected_step();
                        if capacity {
                            // No automatic retries: one intent for this generation,
                            // with the original deadline and cumulative ledger.
                            max_attempts = old.attempts.checked_add(1).ok_or(Error::Domain)?;
                        }
                        recovery = parent.recovery;
                        recovery.disposition = None;
                        // The next generation can drop history. Preserve the
                        // old failure in its original chain only.
                        recovery.first_failure = None;
                        if first.renewal.is_some() {
                            (
                                at_ms,
                                deadline(at_ms, first.timeout_ms).map_err(|_| Error::Domain)?,
                                0,
                                0,
                                first.credit,
                            )
                        } else {
                            (
                                old.prepared_ms,
                                deadline(old.prepared_ms, first.timeout_ms)
                                    .map_err(|_| Error::Domain)?,
                                old.attempts,
                                old.debits,
                                if capacity {
                                    first.credit
                                } else {
                                    old.remaining
                                },
                            )
                        }
                    }
                    _ => return Err(Error::Domain),
                };
                let snapshot = Snapshot {
                    slot,
                    state: CallState::Prepared,
                    request_id: first.request_id.clone(),
                    wire_digest: first.wire.digest.clone(),
                    prepared_ms,
                    deadline_ms,
                    attempts,
                    max_attempts,
                    debits,
                    remaining,
                    current_attempt: None,
                    saved: None,
                };
                Ok(Self {
                    first,
                    recovery,
                    snapshot,
                    boot: None,
                    result: None,
                    saved_event: None,
                    tail: tx,
                })
            }
            Change::Begin { attempt, boot } => {
                let mut chain = prev.ok_or(Error::Domain)?;
                if chain.snapshot.slot != slot || !chain.ready(at_ms) || !issued_id(&boot) {
                    return Err(Error::Domain);
                }
                chain.recovery.attempts.push(attempt.clone());
                chain.recovery.retry_at_ms = None;
                chain.recovery.verification = None;
                let s = &mut chain.snapshot;
                s.attempts += 1;
                s.debits += 1;
                s.remaining -= 1;
                s.state = CallState::Sending;
                s.current_attempt = Some(attempt);
                chain.boot = Some(boot);
                chain.tail = tx;
                Ok(chain)
            }
            Change::Finish {
                attempt,
                frames,
                outcome,
            } => {
                let mut chain = prev.ok_or(Error::Domain)?;
                if chain.snapshot.slot != slot {
                    return Err(Error::Domain);
                }
                // A Review can also resolve a call. Neither that decision nor
                // late evidence for an existing result is a saved Finish.
                let finishing = matches!(*outcome, ResultKind::Saved { .. })
                    && chain.snapshot.state != CallState::Saved;
                chain.resolve(&attempt, frames, *outcome, at_ms)?;
                if finishing && chain.snapshot.state == CallState::Saved {
                    chain.saved_event = Some(event);
                }
                chain.tail = tx;
                Ok(chain)
            }
            Change::Review(review) => {
                let mut chain = prev.ok_or(Error::Domain)?;
                if chain.snapshot.slot != slot {
                    return Err(Error::Domain);
                }
                chain.review(*review, at_ms)?;
                chain.tail = tx;
                Ok(chain)
            }
        }
    }

    fn current(mut self, boot: &str) -> Snapshot {
        if self.snapshot.state == CallState::Sending && self.boot.as_deref() != Some(boot) {
            self.snapshot.state = CallState::Uncertain;
        }
        self.snapshot
    }
}

fn verify_edges(db: &Connection, tx: u64, change: &Change) -> Result<()> {
    let pins = change.pins();
    let mut refs = db.prepare_cached(
        "SELECT role,digest,length,format,version FROM call_refs WHERE tx_seq=?1",
    )?;
    let mut rows = refs.query([tx])?;
    let mut count = 0;
    while let Some(row) = rows.next()? {
        let name: String = row.get(0)?;
        let (_, format, pin) = pins.iter().find(|p| p.0 == name).ok_or(Error::Domain)?;
        if !valid_digest(&pin.digest)
            || row.get::<_, String>(1)? != pin.digest
            || row.get::<_, usize>(2)? != pin.length
            || row.get::<_, String>(3)? != *format
            || row.get::<_, u32>(4)? != 1
        {
            return Err(Error::Domain);
        }
        count += 1;
    }
    if count != pins.len() {
        return Err(Error::Domain);
    }
    let mut spans=db.prepare_cached(
        "SELECT ordinal,upstream,rev,first_byte,end_byte FROM call_sources WHERE tx_seq=?1 ORDER BY ordinal")?;
    let mut rows = spans.query([tx])?;
    if let Change::Prepare(first) = change {
        for (i, span) in first.spans().enumerate() {
            let row = rows.next()?.ok_or(Error::Domain)?;
            if row.get::<_, usize>(0)? != i
                || row.get::<_, String>(1)? != span.source.0
                || row.get::<_, u64>(2)? != span.rev
                || row.get::<_, usize>(3)? != span.start
                || row.get::<_, usize>(4)? != span.end
            {
                return Err(Error::Domain);
            }
        }
    }
    if rows.next()?.is_some() {
        return Err(Error::Domain);
    }
    Ok(())
}

// Validate the logical source edges even if their original content is
// withdrawn, or temporarily unavailable during offline recovery.
fn history_metadata(db: &Connection, input: &crate::log::InputRef, history: &[Span]) -> Result<()> {
    if !history.len().is_multiple_of(2) {
        return Err(Error::Invalid);
    }
    let mut prior = 0;
    let mut stmt = db.prepare_cached(
        "SELECT e.event_seq FROM events e JOIN sources s ON s.origin=e.event_seq
         JOIN object_refs o ON o.source_id=s.source_id AND o.role='text'
         WHERE e.source_id=?1 AND e.stream='Main' AND e.kind='Append' AND e.author=?2
           AND e.session_id=?3 AND s.actor=?4 AND s.content_revision=?5
           AND o.length>=?6 AND s.source_id=e.source_id",
    )?;
    for (i, span) in history.iter().enumerate() {
        if span.rev != 1 || span.start >= span.end || span.end > i64::MAX as usize {
            return Err(Error::Invalid);
        }
        let author = if i % 2 == 0 { "Master" } else { "Model" };
        let event: u64 = stmt
            .query_row(
                params![
                    span.source.0,
                    author,
                    input.session,
                    input.receipt.principal,
                    span.rev,
                    span.end
                ],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(Error::Denied)?;
        if event <= prior || event >= input.receipt.event_seq {
            return Err(Error::Conflict);
        }
        prior = event;
    }
    Ok(())
}

fn latest_slot(db: &Connection, slot: &CallSlot) -> Result<CallSlot> {
    let generation = db.query_row(
        "SELECT coalesce(max(generation),0) FROM call_receipts WHERE source_id=?1 AND ordinal=?2",
        params![slot.owner.0, slot.ordinal],
        |row| row.get(0),
    )?;
    Ok(CallSlot {
        generation,
        ..slot.clone()
    })
}

fn load_chain(
    db: &Connection,
    id: &Identity,
    actor: &str,
    slot: &CallSlot,
) -> Result<Option<Chain>> {
    if slot.ordinal > i64::MAX as u64
        || slot.generation > i64::MAX as u64
        || !issued_id(&slot.owner.0)
    {
        return Err(Error::Invalid);
    }
    if slot.ordinal != 0
        && !db
            .prepare_cached("SELECT 1 FROM turn_events WHERE owner=?1 AND revision=1")?
            .exists([&slot.owner.0])?
    {
        return Err(Error::Invalid);
    }
    // A Begin is both the intent and the debit. Check its independent
    // event edge here as well as on cold-open, including inside the writer
    // transaction. A missing receipt is never a zero-attempt predecessor.
    if db
        .prepare_cached(
            "SELECT 1 FROM events e LEFT JOIN call_receipts c
          ON c.event_seq=e.event_seq AND c.tx_seq=e.tx_seq AND c.source_id=e.source_id
         WHERE e.source_id=?1 AND e.kind='Call' AND c.tx_seq IS NULL
         UNION ALL
         SELECT 1 FROM call_receipts c LEFT JOIN events e
          ON e.event_seq=c.event_seq AND e.tx_seq=c.tx_seq AND e.source_id=c.source_id
         WHERE c.source_id=?1 AND (e.event_seq IS NULL OR e.kind!='Call')",
        )?
        .exists([&slot.owner.0])?
    {
        return Err(Error::Domain);
    }
    let mut stmt = db.prepare_cached(
        "SELECT c.tx_seq,c.event_seq,c.principal,c.command_id,c.body,c.proof,c.action,c.subject,c.generation
           FROM call_receipts c WHERE c.source_id=?1 AND c.generation<=?2 AND c.ordinal=?3 ORDER BY c.tx_seq",
    )?;
    let mut rows = stmt.query(params![slot.owner.0, slot.generation, slot.ordinal])?;
    let mut chain = None;
    while let Some(row) = rows.next()? {
        let tx: u64 = row.get(0)?;
        let event: u64 = row.get(1)?;
        let key: String = row.get(3)?;
        let raw: Vec<u8> = row.get(4)?;
        let record: Transition = serde_json::from_slice(&raw).map_err(|_| Error::Domain)?;
        let (action, subject) = record.change.index();
        if row.get::<_, String>(2)? != actor
            || record.slot.owner != slot.owner
            || record.slot.ordinal != slot.ordinal
            || record.slot.role != slot.role
            || record.slot.generation != row.get::<_, u64>(8)?
            || row.get::<_, String>(6)? != action
            || row.get::<_, String>(7)? != subject
            || canonical(&record)? != raw
            || stamp(id, actor, &key, tx, event, &raw)? != row.get::<_, String>(5)?
        {
            return Err(Error::Domain);
        }
        if let Change::Prepare(prep) = &record.change {
            verify_input(db, actor, &prep.input).map_err(|_| Error::Domain)?;
            history_metadata(db, &prep.input, &prep.history).map_err(|_| Error::Domain)?;
            let owned = db
                .prepare_cached(
                    "SELECT 1 FROM turn_events WHERE owner=?1 AND revision=1 AND tx_seq<?2",
                )?
                .exists(params![slot.owner.0, tx])?;
            if owned != prep.step.is_some() || (!owned && !prep.pages.is_empty()) {
                return Err(Error::Domain);
            }
            for page in &prep.pages {
                if page.start >= page.end
                    || page.rev != 1
                    || !db.prepare_cached(
                        "SELECT 1 FROM object_refs WHERE source_id=?1 AND role='text' AND length>=?2",
                    )?.exists(params![page.source.0, page.end])?
                {
                    return Err(Error::Domain);
                }
            }
        }
        verify_edges(db, tx, &record.change)?;
        chain = Some(Chain::apply(chain, tx, event, record)?);
    }
    let Some(mut chain) = chain.filter(|c| c.snapshot.slot == *slot) else {
        return Ok(None);
    };
    // The next preparation doubles as the atomic closure of this binding.
    // Authoritative previous receipts and their pins are never overwritten.
    if latest_slot(db, slot)?.generation > slot.generation {
        chain.snapshot.state = CallState::Closed;
        chain
            .recovery
            .disposition
            .get_or_insert(Disposition::Replaced);
        chain.recovery.retry_at_ms = None;
    }
    Ok(Some(chain))
}

pub(crate) fn verify_calls(db: &Connection, id: &Identity) -> Result<()> {
    // Both directions matter: a row missing from either ledger is never
    // evidence of no dispatch. The normal command namespace is shared.
    if db.prepare(
        "SELECT 1 FROM events e LEFT JOIN call_receipts c ON c.event_seq=e.event_seq
         WHERE (e.kind='Call')!=(c.tx_seq IS NOT NULL)
         UNION ALL
         SELECT 1 FROM call_receipts c JOIN events e USING(event_seq)
         JOIN sources s ON s.source_id=c.source_id JOIN events a ON a.event_seq=s.origin
         JOIN principals p ON p.principal=c.principal
         WHERE e.stream!='Main' OR e.author!='Environment' OR e.corrects IS NOT NULL
            OR c.tx_seq<=a.tx_seq OR e.correlation_id!=a.correlation_id OR p.capability!='owner'
            OR c.principal!=s.actor
            OR EXISTS(SELECT 1 FROM receipts r WHERE r.principal=c.principal AND r.command_id=c.command_id)")?
        .exists([])? {return Err(Error::Domain);}
    let mut stmt =
        db.prepare("SELECT source_id,principal,max(generation),ordinal FROM call_receipts GROUP BY source_id,principal,ordinal")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let slot = CallSlot {
            role: CallRole::Main,
            owner: SourceId(row.get(0)?),
            ordinal: row.get(3)?,
            generation: row.get(2)?,
        };
        let actor: String = row.get(1)?;
        load_chain(db, id, &actor, &slot)?.ok_or(Error::Domain)?;
    }
    Ok(())
}

// A Main command owns the receipt. The optional Call transition is
// installed in that same SQLite transaction using the ordinary Call guard.
// No permit or debit is created by a settings switch.
pub(super) struct Handoff {
    key: String,
    old: CallSlot,
    tail: Option<u64>,
    plan: Option<RequestPlan>,
    transition: Option<Transition>,
}

impl Local {
    pub(super) fn stage_turn_change(
        &self,
        actor: &Principal,
        origin: Option<&crate::log::Origin>,
    ) -> Result<Option<Handoff>> {
        use crate::main::Control;
        use crate::main_turn::{Op, TurnPort};
        let Some(crate::log::Origin::Turn(cmd)) = origin else {
            return Ok(None);
        };
        let Op::Control(
            step,
            control @ (Control::Replan(..) | Control::ReplanActive(..) | Control::End(_)),
        ) = &cmd.op
        else {
            return Ok(None);
        };
        let mut turn = self.load_turn(actor, &cmd.owner)?;
        turn.check(step)?;
        let old = step.slot();
        let prior = self.call_chain(actor, &old)?;
        let mut staged = Handoff {
            old: old.clone(),
            key: step.key("end"),
            tail: prior.as_ref().map(|c| c.tail),
            plan: None,
            transition: None,
        };
        let now = now_ms()?;
        if let Control::End(reason) = control {
            if let Some(chain) = prior {
                match chain.snapshot.state {
                    CallState::Sending | CallState::Uncertain => return Err(Error::Conflict),
                    CallState::Prepared => {
                        if !chain.can_cancel_unsent() {
                            return Err(Error::Conflict);
                        }
                        let review = Review {
                            id: random_id(),
                            prior: chain.tail,
                            binding: digest(&canonical(&(step, reason, chain.tail))?),
                            decision: Decision::CancelUnsent,
                        };
                        staged.transition = Some(Transition {
                            slot: old,
                            at_ms: now,
                            change: Change::Review(Box::new(review)),
                        });
                    }
                    CallState::Saved | CallState::Closed => {}
                }
            }
            return Ok(Some(staged));
        }
        let (cfg, expect_prior) = match control {
            Control::Replan(cfg, _, replace) => (cfg, *replace),
            Control::ReplanActive(cfg, _) => (cfg, false),
            _ => return Err(Error::Domain),
        };
        if expect_prior != prior.is_some() {
            return Err(Error::Conflict);
        }
        let capacity = turn.view.parked.as_deref() == Some("Capacity");
        if let Some(chain) = &prior {
            let eligible = if capacity {
                chain.rejected_step() && turn.view.used < turn.view.allowance && !turn.expired(now)
            } else {
                chain.snapshot.state == CallState::Prepared
                    && chain.snapshot.attempts == 0
                    && chain.snapshot.debits == 0
            };
            if !eligible || chain.recovery.parked || now >= chain.snapshot.deadline_ms {
                return Err(Error::Conflict);
            }
            for (_, _, pin) in chain.first.pins() {
                pin.read(self)?;
            }
        }
        crate::settings::validate_replan(turn.settings.as_ref().ok_or(Error::Conflict)?, cfg)?;
        turn.apply(&cmd.op)?;
        let mut session = self.session_view(actor)?;
        let seq = session.input(&cmd.owner)?.seq;
        if session
            .inputs
            .iter()
            .any(|i| i.seq > seq && !i.reviewed && !i.answered)
        {
            return Err(Error::Conflict);
        }
        let status = self.status()?;
        session.apply_turn(
            &cmd.owner,
            &cmd.op,
            &cmd.owner,
            crate::application::revision_next(status.event_head)?,
        )?;
        let (plan, assembly) = turn.text_assembly(
            self.turn_input(actor, &cmd.owner)?,
            status.grant_revision,
            &session,
        )?;
        let resolved = self.resolve_originals(actor, plan)?;
        let frozen = provider::encode(&resolved)?;
        provider::verify_mapping(&resolved, &frozen)?;
        for (q, a) in &session.history {
            if assembly.forced_exits.contains(&q.source) {
                self.read_object(actor, &q.source, Role::Text)?;
                self.read_object(actor, &a.source, Role::Text)?;
            }
        }
        if let Some(prior) = prior {
            if capacity {
                let original: RequestPlan =
                    serde_json::from_slice(&prior.first.checkpoint.read(self)?)
                        .map_err(|_| Error::CorruptObject)?;
                let plan = &resolved.plan;
                let old_window = provider::usable(&original.limits.native, &original.budget)?;
                let new_window = provider::usable(&plan.limits.native, &plan.budget)?;
                // Decreasing only the safety margin or changing a revision
                // cannot establish new capacity. WP06 fixes output at 2048.
                let mut comparable = original.budget;
                comparable.configured = plan.budget.configured.clone();
                let larger = new_window > old_window
                    && provider::usable(&plan.limits.native, &comparable)? > old_window;
                if !larger && frozen.wire.len() >= prior.first.wire.length {
                    return Err(Error::Conflict);
                }
            }
            let exits = (!assembly.safe_exits.is_empty() || !assembly.forced_exits.is_empty())
                .then_some(assembly);
            let first =
                self.publish_step(&resolved.plan, &frozen, Some(&prior.snapshot), None, exits)?;
            staged.key = turn.view.step.key("prepare");
            staged.transition = Some(Transition {
                slot: turn.view.step.slot(),
                at_ms: now,
                change: Change::Prepare(Box::new(first)),
            });
        }
        staged.plan = Some(resolved.plan);
        Ok(Some(staged))
    }
    pub(super) fn install_turn_change(
        &self,
        tx: &Transaction<'_>,
        actor: &Principal,
        staged: &mut Handoff,
    ) -> Result<()> {
        let at = now_ms()?;
        if let Some(plan) = staged.plan.as_ref()
            && !provider::fresh_at(&plan.limits, at)
        {
            return Err(Error::Unsupported);
        }
        if let Some(record) = staged.transition.as_mut() {
            record.at_ms = at;
            self.install_checked(
                tx,
                actor,
                CommandId::new(&staged.key)?,
                record,
                staged.tail,
                staged.plan.as_ref(),
            )?;
        } else {
            if latest_slot(tx, &staged.old)? != staged.old
                || load_chain(tx, &self.identity, &actor.0, &staged.old)?.map(|c| c.tail)
                    != staged.tail
            {
                return Err(Error::Conflict);
            }
            if let Some(plan) = &staged.plan {
                self.call_authorized(actor, plan)?;
            }
        }
        Ok(())
    }
    fn install_checked(
        &self,
        tx: &Transaction<'_>,
        actor: &Principal,
        key: CommandId<'_>,
        record: &Transition,
        expected_tail: Option<u64>,
        plan: Option<&RequestPlan>,
    ) -> Result<(u64, u64, Chain, Option<Chain>)> {
        if self.call_replay(actor, key, &record.slot)?.is_some() {
            return Err(Error::Conflict);
        }
        let active = latest_slot(tx, &record.slot)?;
        let previous = load_chain(tx, &self.identity, &actor.0, &active)?;
        if previous.as_ref().map(|c| c.tail) != expected_tail {
            return Err(Error::Conflict);
        }
        match &record.change {
            Change::Prepare(first) if first.predecessor.is_some() => {
                let prior = previous.as_ref().ok_or(Error::Conflict)?;
                if !first.replaces(prior, record.at_ms)
                    || first.renewal.is_none()
                        && tx
                            .prepare_cached(
                                "SELECT 1 FROM call_refs r JOIN call_receipts c USING(tx_seq)
                         WHERE c.source_id=?1 AND r.role='checkpoint' AND r.digest=?2",
                            )?
                            .exists(params![active.owner.0, first.checkpoint.digest])?
                {
                    return Err(Error::Conflict);
                }
            }
            _ if active != record.slot => return Err(Error::Conflict),
            _ => {}
        }
        if let Some(plan) = plan {
            self.call_authorized(actor, plan)?;
        }
        let (seq, event) = self.install_transition(tx, actor, key, record)?;
        let next = load_chain(tx, &self.identity, &actor.0, &record.slot)?.ok_or(Error::Domain)?;
        Ok((seq, event, next, previous))
    }
    fn resolve_originals(&self, actor: &Principal, plan: RequestPlan) -> Result<Resolved> {
        if plan.settings_rev == 0
            || plan.context_rev == 0
            || plan.retry_limit == u32::MAX
            || [
                plan.settings_rev,
                plan.context_rev,
                plan.credit,
                plan.backoff_ms,
                plan.limits.valid_until_ms,
            ]
            .into_iter()
            .any(|n| n > i64::MAX as u64)
        {
            return Err(Error::Invalid);
        }
        // Revalidate each retained page against the authorized original, just
        // as for ordinary history. A receipt alone cannot replace the source.
        if let Some(step) = &plan.step {
            for result in step.groups.iter().flat_map(|group| &group.results) {
                if let Some(span) = &result.source {
                    let (_, bytes) = self.read_object(actor, &span.source, Role::Text)?;
                    if bytes.get(span.start..span.end) != Some(result.content.as_bytes()) {
                        return Err(Error::CorruptObject);
                    }
                }
            }
        }
        let mut history = Vec::with_capacity(plan.history.len());
        for span in &plan.history {
            let (_, bytes) = self.read_object(actor, &span.source, Role::Text)?;
            let text = std::str::from_utf8(&bytes).map_err(|_| Error::CorruptObject)?;
            history.push(
                text.get(span.start..span.end)
                    .ok_or(Error::Invalid)?
                    .to_owned(),
            );
        }
        let (_, bytes) = self.read_object(actor, &plan.input.receipt.source_id, Role::Text)?;
        let current = String::from_utf8(bytes).map_err(|_| Error::CorruptObject)?;
        Ok(Resolved {
            plan,
            history,
            current,
        })
    }

    fn publish_step(
        &self,
        plan: &RequestPlan,
        frozen: &Frozen,
        predecessor: Option<&Snapshot>,
        renewal: Option<Renewal>,
        exits: Option<crate::context::Assembly>,
    ) -> Result<Preparation> {
        let first = Preparation {
            exits,
            request_id: random_id(),
            predecessor: predecessor.cloned().map(Box::new),
            renewal,
            settings_rev: plan.settings_rev,
            context_rev: plan.context_rev,
            backoff_ms: plan.backoff_ms,
            input: plan.input.clone(),
            history: plan.history.clone(),
            step: plan.step.as_ref().map(|s| s.ordinal),
            pages: plan
                .step
                .iter()
                .flat_map(|s| s.groups.iter())
                .flat_map(|g| g.results.iter())
                .filter_map(|r| r.source.clone())
                .collect(),
            timeout_ms: plan.timeout_ms,
            retry_limit: plan.retry_limit,
            grant_rev: plan.grant_rev,
            credit: plan.credit,
            valid_until_ms: plan.limits.valid_until_ms,
            checkpoint: Pin::publish(self, &canonical(plan)?)?,
            inspection: Pin::publish(self, &canonical(&frozen.inspection)?)?,
            tools: Pin::publish(self, &canonical(&plan.tools)?)?,
            wire: Pin::publish(self, &frozen.wire)?,
        };
        first.verify_frozen(self, plan, frozen)?;
        Ok(first)
    }

    // Read committed preparation facts without reopening any historical
    // permission or touching a provider. No retirement on a failed preflight.
    pub(super) fn context_exits(
        &self,
        p: &Principal,
        upper: u64,
    ) -> Result<Vec<(u64, crate::context::Assembly)>> {
        // The SQL index groups reviews, failures and responses as "finish".
        // Replay only candidate chains through the canonical verifier, including
        // proofs, predecessor identity, event edges and attempt disposition.
        let mut stmt = self.db.prepare_cached(
            "SELECT source_id,ordinal,generation FROM call_receipts
             WHERE principal=?1 AND action='prepare' AND event_seq<=?2
             AND json_type(CAST(body AS TEXT), '$.change.Prepare.exits')='object'",
        )?;
        let mut rows = stmt.query(params![p.0, upper])?;
        let mut out = vec![];
        while let Some(row) = rows.next()? {
            let slot = CallSlot {
                role: CallRole::Main,
                owner: SourceId(row.get(0)?),
                ordinal: row.get(1)?,
                generation: row.get(2)?,
            };
            let chain = load_chain(&self.db, &self.identity, &p.0, &slot)?.ok_or(Error::Domain)?;
            if let Some(event) = chain.saved_event.filter(|event| *event <= upper) {
                out.push((event, chain.first.exits.ok_or(Error::Domain)?));
            }
        }
        out.sort_unstable_by_key(|(event, _)| *event);
        Ok(out)
    }

    pub(super) fn call_key_used(&self, actor: &Principal, key: CommandId<'_>) -> Result<bool> {
        self.db
            .prepare_cached("SELECT 1 FROM call_receipts WHERE principal=?1 AND command_id=?2")?
            .exists(params![actor.0, key.as_str()])
            .map_err(Into::into)
    }

    fn call_replay(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        slot: &CallSlot,
    ) -> Result<Option<String>> {
        if self
            .db
            .prepare_cached("SELECT 1 FROM receipts WHERE principal=?1 AND command_id=?2")?
            .exists(params![actor.0, key.as_str()])?
        {
            return Err(Error::Conflict);
        }
        let hit:Option<(String,u64,String,u64)>=self.db.query_row(
            "SELECT source_id,generation,action,ordinal FROM call_receipts WHERE principal=?1 AND command_id=?2",
            params![actor.0,key.as_str()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional()?;
        match hit {
            Some((owner, generation, action, ordinal))
                if owner == slot.owner.0
                    && generation == slot.generation
                    && slot.ordinal == ordinal =>
            {
                Ok(Some(action))
            }
            Some(_) => Err(Error::Conflict),
            None => Ok(None),
        }
    }

    fn call_sources(
        &self,
        actor: &Principal,
        input: &crate::log::InputRef,
        history: &[Span],
    ) -> Result<()> {
        crate::trace::call_sources_checked(false);
        self.require(actor, "owner")?;
        verify_input(&self.db, &actor.0, input)?;
        history_metadata(&self.db, input, history)?;
        for source in history
            .iter()
            .map(|s| &s.source)
            .chain(std::iter::once(&input.receipt.source_id))
        {
            self.check_scope(actor, source, true, None)?;
            crate::trace::dependency(source, 1);
        }
        crate::trace::call_sources_checked(true);
        Ok(())
    }

    fn call_authorized(&self, actor: &Principal, plan: &RequestPlan) -> Result<()> {
        self.call_sources(actor, &plan.input, &plan.history)?;
        self.check_step_plan(actor, plan)?;
        let revision: u64 = self.db.query_row(
            "SELECT grant_revision FROM domain WHERE singleton=1",
            [],
            |r| r.get(0),
        )?;
        if revision != plan.grant_rev {
            return Err(Error::Conflict);
        }
        Ok(())
    }

    fn call_chain(&self, actor: &Principal, slot: &CallSlot) -> Result<Option<Chain>> {
        self.require(actor, "owner")?;
        let loaded = load_chain(&self.db, &self.identity, &actor.0, slot)?;
        if let Some(chain) = &loaded {
            if chain.first.step.is_some() {
                crate::main_turn::TurnPort::load_turn(self, actor, &slot.owner)?;
            }
            self.call_sources(actor, &chain.first.input, &chain.first.history)?;
            for page in &chain.first.pages {
                self.check_scope(actor, &page.source, true, None)?;
                crate::trace::dependency(&page.source, page.rev);
            }
            chain.observe_history();
        }
        Ok(loaded)
    }

    fn call_hold(&self, actor: &Principal, key: CommandId<'_>, slot: &CallSlot) -> Result<String> {
        // Not a raw digest. An append recovery intent can never match this
        // operation, even if it uses the same label and original bytes.
        self.recovery_binding(actor, key, &format!("call:{}", digest(&canonical(slot)?)))
    }

    fn renewal_hold(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        successor: &CallSlot,
    ) -> Result<String> {
        self.recovery_binding(
            actor,
            key,
            &format!("renew:{}", digest(&canonical(successor)?)),
        )
    }

    fn install_transition(
        &self,
        tx: &Transaction<'_>,
        actor: &Principal,
        key: CommandId<'_>,
        record: &Transition,
    ) -> Result<(u64, u64)> {
        let (seq, event): (u64, u64) = tx.query_row(
            "UPDATE domain SET tx_head=tx_head+1,event_head=event_head+1 WHERE singleton=1
              AND tx_head<9223372036854775807 AND event_head<9223372036854775807
              RETURNING tx_head,event_head",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let owner = &record.slot.owner.0;
        if tx.execute(
            "INSERT INTO events(event_seq,tx_seq,stream,session_id,author,recorded_at,kind,correlation_id,source_id)
            SELECT ?1,?2,'Main',session_id,'Environment',strftime('%Y-%m-%dT%H:%M:%fZ','now'),'Call',correlation_id,source_id
            FROM events WHERE source_id=?3 AND kind='Append' AND stream='Main' AND author='Master'",
            params![event,seq,owner])?!=1 {return Err(Error::Domain);}
        let body = canonical(record)?;
        let proof = stamp(&self.identity, &actor.0, key.as_str(), seq, event, &body)?;
        let (action, subject) = record.change.index();
        tx.execute("INSERT INTO call_receipts(tx_seq,event_seq,source_id,generation,principal,command_id,action,subject,body,proof,ordinal)
                    VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![seq,event,owner,record.slot.generation,actor.0,key.as_str(),action,subject,body,proof,record.slot.ordinal])?;
        for (name, format, pin) in record.change.pins() {
            tx.execute("INSERT INTO call_refs(tx_seq,role,digest,length,format,version) VALUES(?1,?2,?3,?4,?5,1)",
                params![seq,name,pin.digest,pin.length,format])?;
        }
        if let Change::Prepare(prep) = &record.change {
            for (i, span) in prep.spans().enumerate() {
                tx.execute(
                    "INSERT INTO call_sources(tx_seq,ordinal,upstream,rev,first_byte,end_byte)
                    VALUES(?1,?2,?3,?4,?5,?6)",
                    params![seq, i, span.source.0, span.rev, span.start, span.end],
                )?;
            }
        }
        Ok((seq, event))
    }

    fn command_record(&self, actor: &Principal, key: CommandId<'_>) -> Result<Transition> {
        let raw: Vec<u8> = self.db.query_row(
            "SELECT body FROM call_receipts WHERE principal=?1 AND command_id=?2",
            params![actor.0, key.as_str()],
            |r| r.get(0),
        )?;
        serde_json::from_slice(&raw).map_err(|_| Error::Domain)
    }

    // This is host recovery of a committed slot only. No CAS reads, outbound
    // effects, new authorization or grant are needed to close a deadline.
    fn refresh_call(&self, actor: &Principal, slot: &CallSlot) -> Result<()> {
        let Some(chain) = load_chain(&self.db, &self.identity, &actor.0, slot)? else {
            return Ok(());
        };
        let at_ms = now_ms()?;
        let decision = match chain.snapshot.state {
            CallState::Prepared if at_ms >= chain.snapshot.deadline_ms => Decision::Expire,
            CallState::Sending
                if chain.boot.as_ref() != Some(&self.boot)
                    || at_ms >= chain.snapshot.deadline_ms =>
            {
                Decision::Timeout
            }
            _ => return Ok(()),
        };
        let review = Review {
            id: random_id(),
            prior: chain.tail,
            binding: digest(&canonical(&("recovery", chain.tail, slot))?),
            decision,
        };
        let record = Transition {
            slot: slot.clone(),
            at_ms,
            change: Change::Review(Box::new(review)),
        };
        self.advance_call(
            actor,
            CommandId::new(&random_id())?,
            record,
            Some(chain.tail),
            None,
            true,
        )?;
        Ok(())
    }

    // All expensive CAS operations run before this short SQL writer section.
    // Require the exact predecessor read there and validate every edge again.
    fn advance_call(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        record: Transition,
        expected_tail: Option<u64>,
        plan: Option<&RequestPlan>,
        recovery: bool,
    ) -> Result<Snapshot> {
        self.write(|| {
            self.require(actor, "owner")?;
            self.dir.no_hold()?;
            let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
            let (seq,event,next,previous)=self.install_checked(&tx,actor,key,&record,expected_tail,plan)?;
            if recovery {
                // An interrupted local housekeeping commit can be replayed
                // solely from the immutable slot. No client owns its key.
                self.dir.require_owned()?;
                tx.commit().map_err(|_| Error::Unknown)?;
                self.dir.require_owned().map_err(|_| Error::Unknown)?;
                crate::trace::transaction(seq, event, &record.slot.owner);
                return Ok(next.current(&self.boot));
            }
            record.change.boundary(key, false);
            self.dir.require_owned()?;
            #[cfg(test)]
            crate::probe::inject("call_before_failed")?;
            let binding = if matches!(&record.change,Change::Prepare(first) if first.renewal.is_some()){
                self.renewal_hold(actor,key,&record.slot)?
            }else{self.call_hold(actor,key,&record.slot)?};
            // A failed marker sync is a failed write *before* COMMIT. Even a
            // lost disk cannot leave an issued permit with no durable guard.
            self.dir.hold(&binding)?;
            #[cfg(test)]
            if crate::probe::inject("call_before_unknown").is_err() {
                return Err(Error::Unknown);
            }
            if let Some(plan) = plan {
                let fresh = now_ms().is_ok_and(|now| {
                    provider::fresh_at(&plan.limits, now)
                        && now >= next.snapshot.prepared_ms
                        && now < next.snapshot.deadline_ms
                        && (!matches!(record.change, Change::Begin { .. })
                            || previous.as_ref().is_some_and(|prior| prior.ready(now)))
                });
                if !fresh {
                    tx.rollback()?;
                    self.dir.release(&binding)?;
                    return Err(Error::Conflict);
                }
            }
            self.dir.require_owned()?;
            tx.commit().map_err(|_| Error::Unknown)?;
            #[cfg(test)]
            if crate::probe::inject("call_after_unknown").is_err() {
                return Err(Error::Unknown);
            }
            self.dir.require_owned().map_err(|_| Error::Unknown)?;
            self.dir.release(&binding).map_err(|_| Error::Unknown)?;
            record.change.boundary(key, true);
            self.dir.require_owned().map_err(|_| Error::Unknown)?;
            crate::trace::transaction(seq, event, &record.slot.owner);
            next.observe_history();
            Ok(next.current(&self.boot))
        })
    }
}

impl CallPort for Local {
    fn step_sendable(&self, actor: &Principal, slot: &CallSlot) -> Result<bool> {
        let chain = self.call_chain(actor, slot)?.ok_or(Error::Denied)?;
        if chain.first.step.is_none() {
            return Ok(true);
        }
        let plan: RequestPlan = serde_json::from_slice(&chain.first.checkpoint.read(self)?)
            .map_err(|_| Error::CorruptObject)?;
        self.check_active_step(actor, &plan, false)?;
        Ok(true)
    }

    fn native_originals(
        &self,
        actor: &Principal,
        snapshot: &Snapshot,
    ) -> Result<(Vec<u8>, Vec<u8>)> {
        let chain = self
            .call_chain(actor, &snapshot.slot)?
            .ok_or(Error::Denied)?;
        if chain.snapshot != *snapshot || chain.first.step.is_none() {
            return Err(Error::Conflict);
        }
        let (frames, _) = chain.result.ok_or(Error::Denied)?;
        let wire = chain.first.wire.read(self)?;
        let original = frames.read(self)?;
        self.call_chain(actor, &snapshot.slot)?
            .ok_or(Error::Denied)?;
        Ok((wire, original))
    }

    fn reopen_calls(&self) -> Result<()> {
        let mut statement = self.db.prepare(
            "SELECT principal,source_id,max(generation),ordinal FROM call_receipts GROUP BY principal,source_id,ordinal"
        )?;
        let slots = statement
            .query_map([], |row| {
                let actor = Principal(row.get(0)?);
                let slot = CallSlot {
                    role: CallRole::Main,
                    owner: SourceId(row.get(1)?),
                    ordinal: row.get(3)?,
                    generation: row.get(2)?,
                };
                Ok((actor, slot))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (actor, slot) in slots {
            self.refresh_call(&actor, &slot)?;
        }
        Ok(())
    }

    fn call_status(&self, actor: &Principal, slot: &CallSlot) -> Result<CallStatus> {
        Ok(self
            .call_chain(actor, slot)?
            .ok_or(Error::Conflict)?
            .status(&self.boot))
    }

    fn renew_replay(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        expected: &CallStatus,
        basis: &str,
        plan: &RequestPlan,
    ) -> Result<Option<Snapshot>> {
        self.require(actor, "owner")?;
        let mut slot = expected.snapshot.slot.clone();
        slot.generation = slot.generation.checked_add(1).ok_or(Error::Invalid)?;
        if self.call_replay(actor, key, &slot)?.is_none() {
            return Ok(None);
        }
        let chain = self.call_chain(actor, &slot)?.ok_or(Error::Conflict)?;
        let record = self.command_record(actor, key)?;
        let Change::Prepare(first) = record.change else {
            return Err(Error::Conflict);
        };
        if first.renewal != Some(Renewal::new(expected, basis)?)
            || first.predecessor.as_deref() != Some(&expected.snapshot)
            || first.checkpoint != Pin::from(&canonical(plan)?)
            || first.request_id != chain.snapshot.request_id
        {
            return Err(Error::Conflict);
        }
        // Even a subsequently expired or sent successor replays this original
        // decision receipt, never another generation or a send permit.
        Ok(Some(Snapshot {
            slot,
            state: CallState::Prepared,
            request_id: first.request_id,
            wire_digest: first.wire.digest,
            prepared_ms: record.at_ms,
            deadline_ms: deadline(record.at_ms, first.timeout_ms)?,
            attempts: 0,
            max_attempts: first.retry_limit.checked_add(1).ok_or(Error::Domain)?,
            debits: 0,
            remaining: first.credit,
            current_attempt: None,
            saved: None,
        }))
    }

    fn review_replay(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        slot: &CallSlot,
        binding: &str,
    ) -> Result<Option<CallStatus>> {
        self.require(actor, "owner")?;
        if self.call_replay(actor, key, slot)?.is_none() {
            return Ok(None);
        }
        if !matches!(self.command_record(actor,key)?.change,Change::Review(r) if r.binding==binding)
        {
            return Err(Error::Conflict);
        }
        Ok(Some(self.call_status(actor, slot)?))
    }

    fn review_call(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        expected: &CallStatus,
        binding: String,
        observation: Observation,
    ) -> Result<CallStatus> {
        let slot = &expected.snapshot.slot;
        if let Some(hit) = self.review_replay(actor, key, slot, &binding)? {
            return Ok(hit);
        }
        let mut chain = self.call_chain(actor, slot)?.ok_or(Error::Conflict)?;
        let actual = chain.status(&self.boot);
        let same_attempt = actual.snapshot.current_attempt.is_some()
            && actual.snapshot.current_attempt == expected.snapshot.current_attempt;
        if actual != *expected && !(same_attempt && matches!(&observation, Observation::Probe(..)))
        {
            return Err(Error::Conflict);
        }
        let decision = match observation {
            Observation::Park(value) => Decision::Park(value),
            Observation::Timeout => Decision::Timeout,
            Observation::Meter(reading) => Decision::Meter(reading),
            Observation::Abandon(reason) => Decision::Abandon(reason),
            Observation::Probe(operation, verification, proof) => {
                let attempt = actual
                    .snapshot
                    .current_attempt
                    .clone()
                    .ok_or(Error::Conflict)?;
                let evidence = proof
                    .map(|proof| {
                        if proof.slot() != slot || proof.attempt_id() != attempt {
                            return Err(Error::Conflict);
                        }
                        ResultKind::publish(self, &proof)
                    })
                    .transpose()?;
                Decision::Probe {
                    attempt,
                    operation,
                    verification,
                    evidence,
                }
            }
        };
        let review = Review {
            id: random_id(),
            prior: chain.tail,
            binding,
            decision,
        };
        let at_ms = now_ms()?;
        chain
            .review(review.clone(), at_ms)
            .map_err(|_| Error::Conflict)?;
        let record = Transition {
            slot: slot.clone(),
            at_ms,
            change: Change::Review(Box::new(review)),
        };
        self.advance_call(actor, key, record, Some(chain.tail), None, false)?;
        self.call_status(actor, slot)
    }

    fn resolve_call(&self, actor: &Principal, plan: RequestPlan) -> Result<Resolved> {
        self.call_authorized(actor, &plan)?;
        let resolved = self.resolve_originals(actor, plan)?;
        self.call_authorized(actor, &resolved.plan)?;
        Ok(resolved)
    }

    fn prepare_call_tx(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        resolved: &Resolved,
        frozen: &Frozen,
        predecessor: Option<&Snapshot>,
        renewal: Option<(&CallStatus, &str)>,
    ) -> Result<Snapshot> {
        let plan = &resolved.plan;
        let mut slot = plan.slot();
        let expected_status = renewal.map(|(e, _)| e);
        let renewal = renewal.map(|(e, b)| Renewal::new(e, b)).transpose()?;
        if let Some(parent) = predecessor {
            slot.generation = parent
                .slot
                .generation
                .checked_add(1)
                .filter(|generation| *generation <= i64::MAX as u64)
                .ok_or(Error::Invalid)?;
        }
        self.require(actor, "owner")?;
        self.dir.no_hold()?;
        let replay = self.call_replay(actor, key, &slot)?;
        if replay.as_deref().is_some_and(|action| action != "prepare") {
            return Err(Error::Conflict);
        }
        if let Some(chain) = self.call_chain(actor, &slot)? {
            if chain.first.renewal != renewal
                || chain.first.predecessor.as_deref() != predecessor
                || predecessor.is_some() && replay.is_none()
            {
                return Err(Error::Conflict);
            }
            chain.first.verify_frozen(self, plan, frozen)?;
            return Ok(chain.current(&self.boot));
        }
        if replay.is_some() {
            return Err(Error::Domain);
        }
        let at_ms = now_ms()?;
        let expected_tail = if let Some(expected) = predecessor {
            // A superseded history edge may now be withdrawn. Read only the
            // internal receipt, never disclose it. The new plan independently
            // proves the current input and all remaining live sources.
            let prior = load_chain(&self.db, &self.identity, &actor.0, &expected.slot)?
                .ok_or(Error::Conflict)?;
            if &prior.snapshot != expected {
                return Err(Error::Conflict);
            }
            if let Some(status) = expected_status {
                deadline(at_ms, plan.timeout_ms)?;
                if self.call_status(actor, &expected.slot)? != *status
                    || plan.credit == 0
                    || plan.credit > expected.remaining
                    || plan.retry_limit > prior.first.retry_limit
                    || prior.first.wire != Pin::from(&frozen.wire)
                    || plan.history != prior.first.history
                {
                    return Err(Error::Conflict);
                }
                // Verify original evidence before publishing anything. A
                // matching new payload is not a repair authorization.
                let original: RequestPlan =
                    serde_json::from_slice(&prior.first.checkpoint.read(self)?)
                        .map_err(|_| Error::CorruptObject)?;
                if original.limits.endpoint != plan.limits.endpoint
                    || original.limits.model != plan.limits.model
                    || original.limits.adapter_rev != plan.limits.adapter_rev
                    || original.step != plan.step
                    || (plan.step.is_none() && !original.tools.is_empty())
                    || original.tools != plan.tools
                {
                    return Err(Error::Conflict);
                }
                prior.first.inspection.read(self)?;
                prior.first.tools.verify(self, &canonical(&plan.tools)?)?;
                prior.first.wire.verify(self, &frozen.wire)?;
            } else if prior.recovery.disposition == Some(Disposition::Capacity) {
                // A role-owned step needs a Master turn.replan and its
                // atomic handoff. A bare Call replacement cannot grant it.
                if prior.first.step.is_some() {
                    return Err(Error::Conflict);
                }
                let original: RequestPlan =
                    serde_json::from_slice(&prior.first.checkpoint.read(self)?)
                        .map_err(|_| Error::CorruptObject)?;
                if frozen.wire.len() >= prior.first.wire.length
                    && plan.budget.output >= original.budget.output
                {
                    return Err(Error::Conflict);
                }
            }
            Some(prior.tail)
        } else {
            deadline(at_ms, plan.timeout_ms)?;
            None
        };
        if at_ms == 0 || at_ms >= plan.limits.valid_until_ms {
            return Err(Error::Unsupported);
        }
        provider::verify_mapping(resolved, frozen)?;
        let exits = if plan.step.is_some() {
            use crate::main_turn::TurnPort;
            let turn = self.load_turn(actor, &plan.input.receipt.source_id)?;
            if turn.text {
                let session = self.session_view(actor)?;
                let (checked, assembly) =
                    turn.text_assembly(plan.input.clone(), plan.grant_rev, &session)?;
                if &checked != plan {
                    return Err(Error::Conflict);
                }
                // Exiting a protected group requires verified direct readback.
                // This preflight runs before opening the write transaction.
                if !assembly.forced_exits.is_empty() {
                    for (q, a) in &session.history {
                        if assembly.forced_exits.contains(&q.source) {
                            self.read_object(actor, &q.source, Role::Text)?;
                            self.read_object(actor, &a.source, Role::Text)?;
                        }
                    }
                }
                (!assembly.safe_exits.is_empty() || !assembly.forced_exits.is_empty())
                    .then_some(assembly)
            } else {
                None
            }
        } else {
            None
        };
        let first = self.publish_step(plan, frozen, predecessor, renewal, exits)?;
        if self.resolve_call(actor, plan.clone())? != *resolved {
            return Err(Error::Conflict);
        }
        let record = Transition {
            slot,
            at_ms,
            change: Change::Prepare(Box::new(first)),
        };
        self.advance_call(actor, key, record, expected_tail, Some(plan), false)
    }

    fn check_deadline(&self, actor: &Principal, initial: &CallSlot) -> Result<()> {
        self.require(actor, "owner")?;
        let slot = latest_slot(&self.db, initial)?;
        self.refresh_call(actor, &slot)
    }

    fn begin_send_tx(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        resolved: &Resolved,
        frozen: &Frozen,
    ) -> Result<Dispatch> {
        let plan = &resolved.plan;
        self.require(actor, "owner")?;
        self.dir.no_hold()?;
        let slot = latest_slot(&self.db, &plan.slot())?;
        if self.call_replay(actor, key, &slot)?.is_some() {
            return Err(Error::Conflict);
        }
        let chain = self.call_chain(actor, &slot)?.ok_or(Error::Conflict)?;
        let s = &chain.snapshot;
        if s.state != CallState::Prepared || s.attempts >= s.max_attempts || s.remaining == 0 {
            return Err(Error::Conflict);
        }
        let wire = chain.first.verify_frozen(self, plan, frozen)?;
        if self.resolve_call(actor, plan.clone())? != *resolved
            || provider::inspect(resolved, &wire)? != frozen.inspection
        {
            return Err(Error::Conflict);
        }
        let at_ms = now_ms()?;
        if !chain.ready(at_ms) {
            if at_ms >= s.deadline_ms {
                self.refresh_call(actor, &slot)?;
            }
            return Err(Error::Conflict);
        }
        let attempt_id = random_id();
        let record = Transition {
            slot: slot.clone(),
            at_ms,
            change: Change::Begin {
                attempt: attempt_id.clone(),
                boot: self.boot.clone(),
            },
        };
        let snapshot =
            match self.advance_call(actor, key, record, Some(chain.tail), Some(plan), false) {
                Err(Error::Conflict) => {
                    self.refresh_call(actor, &slot)?;
                    return Err(Error::Conflict);
                }
                other => other?,
            };
        crate::trace::call_state(&snapshot);
        Ok(Dispatch {
            slot,
            attempt_id,
            endpoint: plan.limits.endpoint,
            wire,
            wire_digest: snapshot.wire_digest,
            deadline_ms: snapshot.deadline_ms.min(plan.limits.valid_until_ms),
        })
    }

    fn finish_call_tx(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        result: &Transmission,
    ) -> Result<Snapshot> {
        // A revocation during a stream must not erase the outcome of the
        // already dispatched attempt. Check authority to reveal it separately.
        self.require(actor, "owner")?;
        self.dir.no_hold()?;
        let slot = result.slot();
        let chain = load_chain(&self.db, &self.identity, &actor.0, slot)?.ok_or(Error::Conflict)?;
        if !chain
            .recovery
            .attempts
            .iter()
            .any(|a| a == result.attempt_id())
        {
            return Err(Error::Conflict);
        }
        if let Some(action) = self.call_replay(actor, key, slot)? {
            if action != "finish" {
                return Err(Error::Conflict);
            }
            let t = self.command_record(actor, key)?;
            if !matches!(t.change,Change::Finish {ref frames,ref attempt,..} if attempt==result.attempt_id() && *frames==Pin::from(result.raw()))
            {
                return Err(Error::Conflict);
            }
            return self
                .call_snapshot(actor, slot)?
                .ok_or(Error::Domain)
                .inspect(crate::trace::call_state);
        }
        if self
            .db
            .prepare_cached("SELECT 1 FROM call_receipts WHERE action='finish' AND subject=?1")?
            .exists([result.attempt_id()])?
        {
            return Err(Error::Conflict);
        }
        let attempt = result.attempt_id().to_owned();
        let (frames, outcome) = ResultKind::publish(self, result)?;
        let record = Transition {
            slot: slot.clone(),
            at_ms: now_ms()?,
            change: Change::Finish {
                attempt,
                frames,
                outcome,
            },
        };
        let snapshot = self.advance_call(actor, key, record, Some(chain.tail), None, false)?;
        self.call_chain(actor, slot)?.ok_or(Error::Denied)?;
        crate::trace::call_finish(&snapshot, result);
        Ok(snapshot)
    }

    fn call_snapshot(&self, actor: &Principal, slot: &CallSlot) -> Result<Option<Snapshot>> {
        Ok(self.call_chain(actor, slot)?.map(|c| c.current(&self.boot)))
    }

    #[cfg(test)]
    fn call_evidence(&self, actor: &Principal, slot: &CallSlot) -> Result<CallEvidence> {
        let chain = self.call_chain(actor, slot)?.ok_or(Error::Conflict)?;
        let status = chain.status(&self.boot);
        let plan: RequestPlan = serde_json::from_slice(&chain.first.checkpoint.read(self)?)
            .map_err(|_| Error::CorruptObject)?;
        let inspection: Inspection = serde_json::from_slice(&chain.first.inspection.read(self)?)
            .map_err(|_| Error::CorruptObject)?;
        let wire = chain.first.wire.read(self)?;
        let (saved_frames, saved_output) = if let Some((frames, output)) = &chain.result {
            (Some(frames.read(self)?), Some(output.read(self)?))
        } else {
            (None, None)
        };
        self.call_chain(actor, slot)?.ok_or(Error::Denied)?;
        Ok(CallEvidence {
            status,
            plan,
            wire,
            inspection,
            saved_frames,
            saved_output,
        })
    }

    #[cfg(test)]
    fn storage_accounting(&self, actor: &Principal) -> Result<StorageAccounting> {
        self.require(actor, "owner")?;
        let status = self.status()?;
        let file_len = |name: &str| -> Result<u64> {
            match self.dir.root.join(name).symlink_metadata() {
                Ok(m) => Ok(m.len()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
                Err(e) => Err(e.into()),
            }
        };
        let sqlite_bytes = file_len("core.sqlite3")?;
        let wal_bytes = file_len("core.sqlite3-wal")?;
        let sum_role = |role: &str| -> Result<u64> {
            let v: i64 = self.db.query_row(
                "SELECT coalesce(sum(length),0) FROM (SELECT DISTINCT digest,length FROM call_refs WHERE role=?1)",
                [role],
                |r| r.get(0),
            )?;
            u64::try_from(v).map_err(|_| Error::Domain)
        };
        let original_unique_bytes: u64 = {
            let v: i64 = self.db.query_row(
                "SELECT coalesce(sum(length),0) FROM (SELECT DISTINCT digest,length FROM object_refs)",
                [],
                |r| r.get(0),
            )?;
            u64::try_from(v).map_err(|_| Error::Domain)?
        };
        let total_dedup_cas_bytes: u64 = {
            let v: i64 = self.db.query_row(
                "SELECT coalesce(sum(length),0) FROM (
                    SELECT digest,length FROM object_refs
                    UNION
                    SELECT digest,length FROM call_refs
                )",
                [],
                |r| r.get(0),
            )?;
            u64::try_from(v).map_err(|_| Error::Domain)?
        };
        Ok(StorageAccounting {
            tx_head: status.tx_head,
            event_head: status.event_head,
            receipts: status.receipts,
            references: status.references,
            sqlite_bytes,
            wal_bytes,
            original_unique_bytes,
            wire_unique_bytes: sum_role("wire")?,
            checkpoint_unique_bytes: sum_role("checkpoint")?,
            inspection_unique_bytes: sum_role("inspection")?,
            tools_unique_bytes: sum_role("tools")?,
            frames_unique_bytes: sum_role("frames")?,
            output_unique_bytes: sum_role("output")?,
            total_dedup_cas_bytes,
        })
    }

    fn saved_output(&self, actor: &Principal, slot: &CallSlot) -> Result<Vec<u8>> {
        let chain = self.call_chain(actor, slot)?.ok_or(Error::Denied)?;
        let (frames, output) = chain.result.ok_or(Error::Denied)?;
        let prep = &chain.first;
        for span in prep.spans() {
            self.read_object(actor, &span.source, Role::Text)?;
        }
        for (_, _, pin) in prep.pins() {
            pin.read(self)?;
        }
        frames.read(self)?;
        let bytes = output.read(self)?;
        self.call_sources(actor, &prep.input, &prep.history)?;
        Ok(bytes)
    }

    fn reconcile_call(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        slot: &CallSlot,
    ) -> Result<Option<Snapshot>> {
        self.require(actor, "owner")?;
        // A renewal caller can lose the receipt before learning the
        // successor slot. Accept its exact predecessor as well. Separate
        // marker namespaces prevent matching an unrelated next-generation
        // prepare or send in the absence of a receipt.
        let mut successor = slot.clone();
        successor.generation = successor.generation.checked_add(1).ok_or(Error::Invalid)?;
        let normal = self.call_hold(actor, key, slot)?;
        let new_slot = self.renewal_hold(actor, key, slot)?;
        let old_slot = self.renewal_hold(actor, key, &successor)?;
        let binding = self.dir.held()?.unwrap_or_else(|| normal.clone());
        if binding != normal && binding != new_slot && binding != old_slot {
            return Err(Error::Unknown);
        }
        let tx = self.db.unchecked_transaction()?;
        let mut target = slot;
        if self.call_key_used(actor, key)? {
            let record = self.command_record(actor, key)?;
            if record.slot == successor
                && matches!(record.change,Change::Prepare(first) if first.renewal.is_some() &&
                    first.predecessor.as_ref().is_some_and(|parent| parent.slot==*slot))
            {
                target = &successor;
            }
        }
        let found = self.call_replay(actor, key, target)?.is_some();
        // A confirmed but subsequently restricted hit releases this exact
        // local hold without disclosing a snapshot or deadlocking re-grant.
        let snapshot = if found {
            match self.call_snapshot(actor, target) {
                Ok(Some(snapshot)) => Ok(Some(snapshot)),
                Ok(None) => return Err(Error::Domain),
                Err(error @ (Error::Denied | Error::Withdrawn)) => Err(error),
                Err(error) => return Err(error),
            }
        } else {
            Ok(None)
        };
        tx.rollback()?;
        self.dir.require_owned()?;
        self.dir.release(&binding)?;
        snapshot
    }
}
