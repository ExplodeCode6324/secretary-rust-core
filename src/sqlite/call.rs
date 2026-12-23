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

fn canonical(value: &impl Serialize) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|_| Error::Invalid)
}

// The physical CAS stores whole byte strings, version 1. The logical role is
// checked separately: none of these rows can resolve as a Log attachment.
#[derive(Serialize, Deserialize, PartialEq, Eq)]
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
    request_id: String,
    predecessor: Option<Box<Snapshot>>,
    settings_rev: u64,
    context_rev: u64,
    backoff_ms: u64,
    input: crate::log::InputRef,
    history: Vec<Span>,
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
        self.predecessor.as_deref() == Some(s)
            && s.state == CallState::Prepared
            && s.attempts == 0
            && s.debits == 0
            && s.current_attempt.is_none()
            && s.saved.is_none()
            && at_ms < s.deadline_ms
            && self.input == old.input
            && self.timeout_ms == old.timeout_ms
            && self.retry_limit == old.retry_limit
            && self.backoff_ms == old.backoff_ms
            && self.credit == s.remaining
            && self.grant_rev >= old.grant_rev
            && self.settings_rev >= old.settings_rev
            && self.context_rev >= old.context_rev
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
        self.history.iter().cloned().chain(std::iter::once(Span {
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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum ResultKind {
    Saved { saved: Box<Saved>, output: Pin },
    Uncertain,
    Rejected(u16),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
enum Change {
    Prepare(Box<Preparation>),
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
            } => {
                let mut pins = vec![("frames", "sse", frames)];
                if let ResultKind::Saved { output, .. } = &**outcome {
                    pins.push(("output", "utf8", output));
                }
                pins
            }
        }
    }

    fn boundary(&self, key: CommandId<'_>, after: bool) {
        // Each boundary is outside the interval in which the commit itself
        // may be ambiguous. The marker covers the actual COMMIT syscall.
        let _ = key;
        match (self, after) {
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
    snapshot: Snapshot,
    boot: Option<String>,
    result: Option<(Pin, Pin)>,
    tail: u64,
}

impl Chain {
    // Rebuild only from durable, typed decisions. No present-day clock,
    // credentials, template, price, or model limits can alter an old receipt.
    fn apply(prev: Option<Self>, tx: u64, change: Transition) -> Result<Self> {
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
                    || slot.ordinal != 0
                    || first.settings_rev == 0
                    || first.context_rev == 0
                    || first.credit > i64::MAX as u64
                    || first.grant_rev == 0
                    || first.valid_until_ms <= at_ms
                    || !first.history.len().is_multiple_of(2)
                {
                    return Err(Error::Domain);
                }
                let (prepared_ms, deadline_ms) = match prev {
                    None if slot.generation == 0 && first.predecessor.is_none() => (
                        at_ms,
                        deadline(at_ms, first.timeout_ms).map_err(|_| Error::Domain)?,
                    ),
                    Some(parent)
                        if parent.snapshot.slot.generation.checked_add(1)
                            == Some(slot.generation)
                            && first.replaces(&parent, at_ms) =>
                    {
                        (parent.snapshot.prepared_ms, parent.snapshot.deadline_ms)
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
                    attempts: 0,
                    max_attempts: first.retry_limit.checked_add(1).ok_or(Error::Domain)?,
                    debits: 0,
                    remaining: first.credit,
                    current_attempt: None,
                    saved: None,
                };
                Ok(Self {
                    first,
                    snapshot,
                    boot: None,
                    result: None,
                    tail: tx,
                })
            }
            Change::Begin { attempt, boot } => {
                let mut chain = prev.ok_or(Error::Domain)?;
                let s = &mut chain.snapshot;
                if s.slot != slot
                    || s.state != CallState::Prepared
                    || s.remaining == 0
                    || s.attempts >= s.max_attempts
                    || at_ms >= s.deadline_ms
                    || at_ms >= chain.first.valid_until_ms
                    || !issued_id(&boot)
                {
                    return Err(Error::Domain);
                }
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
                let s = &mut chain.snapshot;
                if s.slot != slot
                    || s.state != CallState::Sending
                    || s.current_attempt.as_deref() != Some(&attempt)
                {
                    return Err(Error::Domain);
                }
                match *outcome {
                    ResultKind::Saved { saved, output } => {
                        if !issued_id(&saved.response_id)
                            || saved.attempt_id != attempt
                            || saved.original_digest != frames.digest
                            || saved.output_digest != output.digest
                            || frames.length == 0
                        {
                            return Err(Error::Domain);
                        }
                        s.state = CallState::Saved;
                        s.saved = Some(*saved);
                        chain.result = Some((frames, output));
                    }
                    ResultKind::Uncertain => s.state = CallState::Uncertain,
                    ResultKind::Rejected(_) => s.state = CallState::Closed,
                }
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
        "SELECT coalesce(max(generation),0) FROM call_receipts WHERE source_id=?1",
        [&slot.owner.0],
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
    if slot.ordinal != 0 || slot.generation > i64::MAX as u64 || !issued_id(&slot.owner.0) {
        return Err(Error::Invalid);
    }
    let mut stmt = db.prepare_cached(
        "SELECT c.tx_seq,c.event_seq,c.principal,c.command_id,c.body,c.proof,c.action,c.subject,c.generation
           FROM call_receipts c WHERE c.source_id=?1 AND c.generation<=?2 ORDER BY c.tx_seq",
    )?;
    let mut rows = stmt.query(params![slot.owner.0, slot.generation])?;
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
        }
        verify_edges(db, tx, &record.change)?;
        chain = Some(Chain::apply(chain, tx, record)?);
    }
    let Some(mut chain) = chain.filter(|c| c.snapshot.slot == *slot) else {
        return Ok(None);
    };
    // The next preparation doubles as the atomic closure of this binding.
    // Authoritative previous receipts and their pins are never overwritten.
    if latest_slot(db, slot)?.generation > slot.generation {
        chain.snapshot.state = CallState::Closed;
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
        db.prepare("SELECT source_id,principal,max(generation) FROM call_receipts GROUP BY source_id,principal")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let slot = CallSlot {
            role: CallRole::Main,
            owner: SourceId(row.get(0)?),
            ordinal: 0,
            generation: row.get(2)?,
        };
        let actor: String = row.get(1)?;
        load_chain(db, id, &actor, &slot)?.ok_or(Error::Domain)?;
    }
    Ok(())
}

impl Local {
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
        let hit:Option<(String,u64,String)>=self.db.query_row(
            "SELECT source_id,generation,action FROM call_receipts WHERE principal=?1 AND command_id=?2",
            params![actor.0,key.as_str()],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
        match hit {
            Some((owner, generation, action))
                if owner == slot.owner.0 && generation == slot.generation && slot.ordinal == 0 =>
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
        Ok(())
    }

    fn call_authorized(&self, actor: &Principal, plan: &RequestPlan) -> Result<()> {
        self.call_sources(actor, &plan.input, &plan.history)?;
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
            self.call_sources(actor, &chain.first.input, &chain.first.history)?;
        }
        Ok(loaded)
    }

    fn call_hold(&self, actor: &Principal, key: CommandId<'_>, slot: &CallSlot) -> Result<String> {
        // Not a raw digest. An append recovery intent can never match this
        // operation, even if it uses the same label and original bytes.
        self.recovery_binding(actor, key, &format!("call:{}", digest(&canonical(slot)?)))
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
        tx.execute("INSERT INTO call_receipts(tx_seq,event_seq,source_id,generation,principal,command_id,action,subject,body,proof)
                    VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![seq,event,owner,record.slot.generation,actor.0,key.as_str(),action,subject,body,proof])?;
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

    // All expensive CAS operations run before this short SQL writer section.
    // Require the exact predecessor read there and validate every edge again.
    fn advance_call(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        record: Transition,
        expected_tail: Option<u64>,
        plan: Option<&RequestPlan>,
    ) -> Result<Snapshot> {
        self.write(|| {
            self.require(actor, "owner")?;
            self.dir.no_hold()?;
            let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
            if self.call_replay(actor, key, &record.slot)?.is_some() {
                return Err(Error::Conflict);
            }
            let active = latest_slot(&tx, &record.slot)?;
            let previous = load_chain(&tx, &self.identity, &actor.0, &active)?;
            if previous.as_ref().map(|c| c.tail) != expected_tail {
                return Err(Error::Conflict);
            }
            match &record.change {
                Change::Prepare(first) if first.predecessor.is_some() => {
                    let prior = previous.as_ref().ok_or(Error::Conflict)?;
                    if !first.replaces(prior, record.at_ms)
                        || tx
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
            let (seq, event) = self.install_transition(&tx, actor, key, &record)?;
            let next =
                load_chain(&tx, &self.identity, &actor.0, &record.slot)?.ok_or(Error::Domain)?;
            record.change.boundary(key, false);
            self.dir.require_owned()?;
            #[cfg(test)]
            crate::probe::inject("call_before_failed")?;
            let binding = self.call_hold(actor, key, &record.slot)?;
            // A failed marker sync is a failed write *before* COMMIT. Even a
            // lost disk cannot leave an issued permit with no durable guard.
            self.dir.hold(&binding)?;
            #[cfg(test)]
            if crate::probe::inject("call_before_unknown").is_err() {
                return Err(Error::Unknown);
            }
            if let Some(plan) = plan {
                let fresh = now_ms().is_ok_and(|now| {
                    provider::fresh_at(&plan.limits, now) && now < next.snapshot.deadline_ms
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
            Ok(next.current(&self.boot))
        })
    }
}

impl CallPort for Local {
    fn resolve_call(&self, actor: &Principal, plan: RequestPlan) -> Result<Resolved> {
        self.call_authorized(actor, &plan)?;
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
        self.call_authorized(actor, &plan)?;
        Ok(Resolved {
            plan,
            history,
            current,
        })
    }

    fn prepare_call_tx(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        resolved: &Resolved,
        frozen: &Frozen,
        predecessor: Option<&Snapshot>,
    ) -> Result<Snapshot> {
        let plan = &resolved.plan;
        let mut slot = plan.slot();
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
            if chain.first.predecessor.as_deref() != predecessor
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
            if &prior.snapshot != expected
                || at_ms >= expected.deadline_ms
                || prior.first.input != plan.input
                || prior.first.credit != plan.credit
                || prior.first.timeout_ms != plan.timeout_ms
                || prior.first.retry_limit != plan.retry_limit
                || prior.first.backoff_ms != plan.backoff_ms
                || plan.context_rev < prior.first.context_rev
                || plan.settings_rev < prior.first.settings_rev
            {
                return Err(Error::Conflict);
            }
            Some(prior.tail)
        } else {
            deadline(at_ms, plan.timeout_ms)?;
            None
        };
        if at_ms == 0 || at_ms >= plan.limits.valid_until_ms {
            return Err(Error::Unsupported);
        }
        if provider::inspect(resolved, &frozen.wire)? != frozen.inspection {
            return Err(Error::Conflict);
        }
        let first = Preparation {
            request_id: random_id(),
            predecessor: predecessor.cloned().map(Box::new),
            settings_rev: plan.settings_rev,
            context_rev: plan.context_rev,
            backoff_ms: plan.backoff_ms,
            input: plan.input.clone(),
            history: plan.history.clone(),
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
        if self.resolve_call(actor, plan.clone())? != *resolved {
            return Err(Error::Conflict);
        }
        let record = Transition {
            slot,
            at_ms,
            change: Change::Prepare(Box::new(first)),
        };
        self.advance_call(actor, key, record, expected_tail, Some(plan))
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
        if at_ms == 0 || at_ms >= s.deadline_ms || at_ms >= plan.limits.valid_until_ms {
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
        let snapshot = self.advance_call(actor, key, record, Some(chain.tail), Some(plan))?;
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
        if chain.snapshot.current_attempt.as_deref() != Some(result.attempt_id()) {
            return Err(Error::Conflict);
        }
        if let Some(action) = self.call_replay(actor, key, slot)? {
            if action != "finish" {
                return Err(Error::Conflict);
            }
            let raw: Vec<u8> = self.db.query_row(
                "SELECT body FROM call_receipts WHERE principal=?1 AND command_id=?2",
                params![actor.0, key.as_str()],
                |r| r.get(0),
            )?;
            let t: Transition = serde_json::from_slice(&raw).map_err(|_| Error::Domain)?;
            if !matches!(t.change,Change::Finish {ref frames,..} if *frames==Pin::from(result.raw()))
            {
                return Err(Error::Conflict);
            }
            return self.call_snapshot(actor, slot)?.ok_or(Error::Domain);
        }
        if chain.snapshot.state != CallState::Sending {
            return Err(Error::Conflict);
        }
        let attempt = result.attempt_id().to_owned();
        let frames = Pin::publish(self, result.raw())?;
        let outcome = match result.outcome() {
            Outcome::Complete {
                stop,
                native_stop,
                output,
                remote_id,
                model,
                usage,
            } => {
                if frames.length == 0 || std::str::from_utf8(output).is_err() {
                    return Err(Error::Invalid);
                }
                let output = Pin::publish(self, output)?;
                let saved = Saved {
                    response_id: random_id(),
                    attempt_id: attempt.clone(),
                    original_digest: frames.digest.clone(),
                    output_digest: output.digest.clone(),
                    native_stop: native_stop.clone(),
                    stop: *stop,
                    remote_id: remote_id.clone(),
                    model: model.clone(),
                    usage: usage.clone(),
                };
                ResultKind::Saved {
                    saved: Box::new(saved),
                    output,
                }
            }
            Outcome::Uncertain => ResultKind::Uncertain,
            Outcome::Rejected(status) => ResultKind::Rejected(*status),
        };
        frames.verify(self, result.raw())?;
        let record = Transition {
            slot: slot.clone(),
            at_ms: now_ms()?,
            change: Change::Finish {
                attempt,
                frames,
                outcome: Box::new(outcome),
            },
        };
        let snapshot = self.advance_call(actor, key, record, Some(chain.tail), None)?;
        self.call_sources(actor, &chain.first.input, &chain.first.history)?;
        Ok(snapshot)
    }

    fn call_snapshot(&self, actor: &Principal, slot: &CallSlot) -> Result<Option<Snapshot>> {
        Ok(self.call_chain(actor, slot)?.map(|c| c.current(&self.boot)))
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
        let binding = self.call_hold(actor, key, slot)?;
        if self.dir.held()?.is_some_and(|held| held != binding) {
            return Err(Error::Unknown);
        }
        let tx = self.db.unchecked_transaction()?;
        let found = self.call_replay(actor, key, slot)?.is_some();
        // A confirmed but subsequently restricted hit releases this exact
        // local hold without disclosing a snapshot or deadlocking re-grant.
        let snapshot = if found {
            match self.call_snapshot(actor, slot) {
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
