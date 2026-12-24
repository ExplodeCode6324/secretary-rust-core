//! Storage adapter for Log. The actor comes from a live authenticated handle.
//! CAS I/O is completed before the installation transaction is opened.
use super::Local;
use crate::application::UnitOfWork;
use crate::domain::Role;
use crate::log::*;
use crate::types::*;
use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

fn scope(s: &Stream) -> Result<String> {
    serde_json::to_string(s).map_err(|_| Error::Invalid)
}
fn stream(name: String, task: Option<String>, execution: Option<String>) -> Result<Stream> {
    match name.as_str() {
        "Main" => Ok(Stream::Main),
        "System" => Ok(Stream::System),
        "Task" => Ok(Stream::Task {
            task: task.ok_or(Error::Domain)?,
            execution,
        }),
        _ => Err(Error::Domain),
    }
}
/// Shared by preflight, the writer transaction, and cold-open graph checks.
/// The caller separately enforces visibility for a live read or a new write.
/// Historical records must remain verifiable after a withdrawal.
pub(crate) fn verify_input(db: &rusqlite::Connection, actor: &str, input: &InputRef) -> Result<()> {
    let r = &input.receipt;
    if r.principal != actor
        || r.subjects.as_slice() != std::slice::from_ref(&r.source_id)
        || r.restore_epoch > i64::MAX as u64
        || r.tx_seq > i64::MAX as u64
        || r.event_seq > i64::MAX as u64
    {
        return Err(Error::Denied);
    }
    let mut stmt = db.prepare_cached(
        "SELECT r.args,e.session_id,e.correlation_id,o.length,o.digest FROM receipts r
         JOIN events e USING(event_seq,tx_seq,source_id)
         JOIN object_refs o USING(source_id)
         WHERE r.principal=?1 AND r.command_id=?2 AND r.domain_id=?3 AND r.restore_epoch=?4
           AND r.takeover_id=?5 AND r.tx_seq=?6 AND r.event_seq=?7 AND r.source_id=?8
           AND r.intent_digest=?9 AND e.kind='Append' AND e.stream='Main'
           AND e.author='Master' AND o.role='text'",
    )?;
    let mut rows = stmt.query(params![
        actor,
        CommandId::new(&r.command_id)
            .map_err(|_| Error::Denied)?
            .as_str(),
        r.domain_id,
        r.restore_epoch,
        r.takeover_id,
        r.tx_seq,
        r.event_seq,
        r.source_id.0,
        r.intent_digest
    ])?;
    let row = rows.next()?.ok_or(Error::Denied)?;
    let args: Vec<u8> = row.get(0)?;
    let actual = InputRef::from_record(
        r.clone(),
        row.get(1)?,
        CorrelationId::new(row.get::<_, String>(2)?).map_err(|_| Error::Domain)?,
        row.get(3)?,
        row.get(4)?,
    );
    let locators_valid =
        match Origin::parse(&serde_json::from_slice(&args).map_err(|_| Error::Domain)?)? {
            Some(Origin::Input) => r.followups.is_empty(),
            Some(Origin::Accept(_) | Origin::Text(..)) => {
                r.followups.as_slice() == std::slice::from_ref(&r.source_id)
            }
            _ => false,
        };
    if actual != *input || digest(&args) != r.intent_digest || r.result.is_some() || !locators_valid
    {
        return Err(Error::Denied);
    }
    Ok(())
}

impl Local {
    pub(super) fn authorize_transaction(
        &self,
        p: &Principal,
        tx_seq: u64,
    ) -> Result<Vec<SourceId>> {
        let mut subjects = Vec::new();
        let mut st = self.db.prepare_cached(
            "SELECT source_id FROM events WHERE kind='Append' AND tx_seq=?1 ORDER BY event_seq",
        )?;
        let mut rows = st.query([tx_seq])?;
        while let Some(row) = rows.next()? {
            let source = SourceId(row.get(0)?);
            self.check_dependencies(p, &source)?;
            crate::trace::dependency(&source, 1);
            subjects.push(source);
        }
        Ok(subjects)
    }

    pub(super) fn check_withdrawals(db: &rusqlite::Connection) -> Result<()> {
        let mut st=db.prepare("SELECT w.source_id,w.reason,w.expected_rev,w.intent_digest,
            coalesce(e.kind='Withdrawal' AND e.tx_seq=w.tx_seq AND e.source_id=w.source_id
                     AND s.visibility='Withdrawn' AND s.withdrawal=w.event_seq AND s.revision=w.expected_rev+1
                     AND p.capability='withdraw',0)
            FROM withdraw_receipts w LEFT JOIN events e ON e.event_seq=w.event_seq
            LEFT JOIN sources s ON s.source_id=w.source_id LEFT JOIN principals p ON p.principal=w.principal")?;
        let mut rows = st.query([])?;
        while let Some(row) = rows.next()? {
            let source = SourceId(row.get(0)?);
            let reason: String = row.get(1)?;
            if !row.get::<_, bool>(4)?
                || reason.trim().is_empty()
                || Withdrawal::digest(&source, row.get(2)?, &reason)? != row.get::<_, String>(3)?
            {
                return Err(Error::Domain);
            }
        }
        Ok(())
    }

    pub(super) fn granted_stream(&self, s: &Stream) -> Result<bool> {
        let permission: Option<bool> = self
            .db
            .query_row(
                "SELECT allowed FROM stream_grants WHERE scope=?1",
                [scope(s)?],
                |r| r.get(0),
            )
            .optional()?;
        Ok(permission.unwrap_or(*s == Stream::Main))
    }

    fn list_granted(&self, selector: &Stream) -> Result<bool> {
        if self.granted_stream(selector)? {
            return Ok(true);
        }
        let Stream::Task {
            task,
            execution: None,
        } = selector
        else {
            return Ok(false);
        };
        // A task-wide filter can also enumerate individually granted executions.
        let mut stmt = self
            .db
            .prepare_cached("SELECT scope FROM stream_grants WHERE allowed=1")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let granted: Stream =
                serde_json::from_str(&row.get::<_, String>(0)?).map_err(|_| Error::Domain)?;
            if matches!(granted, Stream::Task{task:ref id,execution:Some(_)} if id==task) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Metadata can authorize a dependency without proving that its bytes
    /// are intact. Finish the short SQL read before doing any filesystem I/O.
    /// The root's own bytes are handled by the caller (e.g. backup repair).
    pub(super) fn verify_upstream_bytes(&self, source: &SourceId) -> Result<()> {
        let upstream = {
            let _reader = observe_reader(&self.identity.domain_id);
            let mut st=self.db.prepare_cached(
                "WITH RECURSIVE chain(id) AS (
                 SELECT upstream FROM source_dependencies WHERE source_id=?1
                 UNION SELECT d.upstream FROM source_dependencies d JOIN chain c ON d.source_id=c.id)
                 SELECT id FROM chain")?;
            st.query_map([&source.0], |r| Ok(SourceId(r.get(0)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?
        };
        for id in upstream {
            let bytes = self
                .reference(&id, Role::Text)
                .and_then(|object| self.read_declared(&id, &object));
            match bytes {
                Ok(_) => (),
                Err(Error::CorruptObject | Error::MissingObject) => {
                    crate::observe!("dependency_unavailable");
                    return Err(Error::Denied);
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    /// Unavailable, incomplete or cross-owner dependency closures cannot authorize release.
    /// The recursive UNION also bounds work when several paths reach the same source.
    pub(super) fn check_dependencies(&self, p: &Principal, id: &SourceId) -> Result<()> {
        self.check_scope(p, id, false, None)
    }
    pub(super) fn check_scope(
        &self,
        p: &Principal,
        id: &SourceId,
        main_only: bool,
        task: Option<(&Stream, &[SourceId])>,
    ) -> Result<()> {
        let _reader = observe_reader(&self.identity.domain_id);
        let mut st = self.db.prepare_cached(
            "WITH RECURSIVE chain(id) AS (SELECT ?1 UNION SELECT d.upstream
               FROM source_dependencies d JOIN chain c ON d.source_id=c.id)
             SELECT e.stream,e.task_id,e.execution_id,
                coalesce(s.visibility='Available' AND s.actor=?2 AND g.allowed=1
                   AND g.principal=?2 AND o.role='text' AND e.kind='Append' AND (?3=0 OR e.stream='Main')
                   AND NOT EXISTS (
                    SELECT 1 FROM source_dependencies d
                    JOIN sources u ON u.source_id=d.upstream
                    JOIN object_refs r ON r.source_id=d.upstream AND r.role='text'
                    WHERE d.source_id=c.id AND (d.rev!=u.content_revision OR d.end_byte>r.length
                        OR u.origin>=s.origin)
                   ),0),c.id
             FROM chain c LEFT JOIN sources s ON s.source_id=c.id
             LEFT JOIN events e ON e.event_seq=s.origin AND e.source_id=c.id
             LEFT JOIN read_grants g ON g.source_id=c.id
             LEFT JOIN object_refs o ON o.source_id=c.id AND o.role='text'",
        )?;
        let mut rows = st.query(params![id.0, p.0, main_only])?;
        while let Some(row) = rows.next()? {
            if !row.get::<_, bool>(3)? {
                crate::observe!("denied");
                return Err(Error::Denied);
            }
            let scope = stream(row.get(0)?, row.get(1)?, row.get(2)?)?;
            let source = SourceId(row.get(4)?);
            if !self.granted_stream(&scope)?
                || task.is_some_and(|(own, materials)| {
                    scope != *own && !(scope == Stream::Main && materials.contains(&source))
                })
            {
                crate::observe!("denied");
                return Err(Error::Denied);
            }
        }
        Ok(())
    }

    pub(super) fn withdrawn(&self, p: &Principal, id: &SourceId) -> Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM sources WHERE source_id=?1 AND actor=?2 AND visibility='Withdrawn')",params![id.0,p.0],|r|r.get(0))?)
    }

    fn atomic<T>(&self, f: impl FnOnce(&Transaction<'_>) -> Result<T>) -> Result<T> {
        self.write(|| {
            self.check()?;
            let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
            let result = f(&tx)?;
            self.dir.require_owned()?;
            tx.commit().map_err(|_| Error::Unknown)?;
            self.dir.require_owned().map_err(|_| Error::Unknown)?;
            Ok(result)
        })
    }

    fn command(
        &self,
        key: CommandId<'_>,
        intent: &str,
        lookup: impl FnOnce() -> Result<Option<Receipt>>,
        install: impl FnOnce(&Transaction<'_>) -> Result<Receipt>,
    ) -> Result<Receipt> {
        self.write(|| {
            self.check()?;
            let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
            if let Some(old) = lookup()? {
                tx.rollback()?;
                if old.intent_digest != intent {
                    crate::observe!("conflict");
                    return Err(Error::Conflict);
                }
                crate::observe!("replay");
                return Ok(old);
            }
            let receipt = install(&tx)?;
            if CommandId::new(&receipt.command_id).map_err(|_| Error::Domain)? != key
                || receipt.intent_digest != intent
            {
                return Err(Error::Domain);
            }
            crate::boundary!("before_commit", key.as_str());
            self.dir.require_owned()?;
            crate::stage!("commit_failed");
            self.dir.require_owned()?;
            tx.commit().map_err(|_| Error::Unknown)?;
            crate::boundary!("after_commit_before_receipt", key.as_str());
            crate::trace::committed(&receipt);
            self.dir.require_owned().map_err(|_| Error::Unknown)?;
            Ok(receipt)
        })
    }

    fn revise(&self) -> Result<u64> {
        Ok(self.db.query_row(
            "UPDATE domain SET grant_revision=grant_revision+1
            WHERE singleton=1 AND grant_revision<9223372036854775807 RETURNING grant_revision",
            [],
            |r| r.get(0),
        )?)
    }

    fn withdrawal_right(&self, w: &Principal, source: &SourceId) -> Result<()> {
        let ok:bool=self.db.query_row("SELECT EXISTS(SELECT 1 FROM withdraw_grants WHERE principal=?1 AND source_id=?2 AND allowed=1)",params![w.0,source.0],|r|r.get(0))?;
        if !ok {
            crate::observe!("denied");
            return Err(Error::Denied);
        }
        Ok(())
    }

    fn receipt_for(
        &self,
        p: &Principal,
        key: CommandId<'_>,
        source: SourceId,
        intent: &str,
        tx_seq: u64,
        event_seq: u64,
    ) -> Receipt {
        Receipt {
            subjects: vec![source.clone()],
            followups: vec![],
            result: None,
            outcome: ReceiptOutcome::Committed,
            command_id: key.as_str().to_owned(),
            principal: p.0.clone(),
            source_id: source,
            intent_digest: intent.into(),
            tx_seq,
            event_seq,
            domain_id: self.identity.domain_id.clone(),
            restore_epoch: self.identity.restore_epoch,
            takeover_id: self.identity.takeover_id.clone(),
        }
    }

    fn dependencies(&self, source: &str) -> Result<Vec<Span>> {
        let mut st=self.db.prepare_cached("SELECT upstream,rev,first_byte,end_byte FROM source_dependencies WHERE source_id=?1 ORDER BY ordinal")?;
        Ok(st
            .query_map([source], |r| {
                Ok(Span {
                    source: SourceId(r.get(0)?),
                    rev: r.get(1)?,
                    start: r.get(2)?,
                    end: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    fn causes(&self, event: u64) -> Result<Vec<u64>> {
        let mut st = self
            .db
            .prepare_cached("SELECT cause FROM event_causes WHERE event_seq=?1 ORDER BY ordinal")?;
        Ok(st
            .query_map([event], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }
    fn event_source(&self, event: u64) -> Result<SourceId> {
        self.db
            .query_row(
                "SELECT source_id FROM events WHERE event_seq=?1 AND kind='Append'",
                [event],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .map(SourceId)
            .ok_or(Error::Invalid)
    }

    /// An earlier event is only a link. Spans additionally depend on the
    /// entire source closure, including the visibility of its own inputs.
    fn check_entry(&self, p: &Principal, entry: &Entry, upper: u64) -> Result<()> {
        if !self.granted_stream(&entry.stream)? {
            crate::observe!("denied");
            return Err(Error::Denied);
        }
        for id in entry.causes.iter().copied().chain(entry.corrects) {
            if id > upper {
                return Err(Error::Invalid);
            }
            let src = self.event_source(id)?;
            self.visible(p, &src)?;
        }
        for span in &entry.dependencies {
            self.visible(p, &span.source)?;
            // An attributed quotation keeps the model's authorship. A new
            // independent statement may still cite the event as a cause.
            if entry.author==Author::Master && self.db.query_row(
               "SELECT EXISTS(SELECT 1 FROM events WHERE source_id=?1 AND kind='Append' AND author='Model')",
               [&span.source.0], |r|r.get::<_,bool>(0))?{
                crate::observe!("denied");
                return Err(Error::Denied);
            }
        }
        Ok(())
    }

    fn check_spans(&self, p: &Principal, batch: &Batch<'_>) -> Result<()> {
        for (entry, _) in batch.iter() {
            for span in &entry.dependencies {
                if span.rev != 1 {
                    return Err(Error::Conflict);
                }
                // A scoped listing or Work projection carries access edges,
                // not a quotation. Requiring a payload read here would turn
                // metadata enumeration into an unregistered bulk read.
                if let Some(Origin::Turn(cmd)) = batch.origin()
                    && let crate::main_turn::Op::Effect(_, effect) = &cmd.op
                    && effect.dependencies.contains(span)
                {
                    self.check_scope(p, &span.source, true, None)?;
                    if span.start != 0
                        || self.reference(&span.source, Role::Text)?.length != span.end
                    {
                        return Err(Error::Conflict);
                    }
                    continue;
                }
                let (_, bytes) = self.read_object(p, &span.source, Role::Text)?;
                let text = std::str::from_utf8(&bytes).map_err(|_| Error::CorruptObject)?;
                if text.get(span.start..span.end).is_none() {
                    return Err(Error::Invalid);
                }
            }
        }
        Ok(())
    }
}

impl LogPort for Local {
    fn original(&self, p: &Principal, key: CommandId<'_>) -> Result<Option<Original>> {
        let Some(receipt) = self.lookup(p, key)? else {
            crate::trace::independent_receipt();
            return Ok(None);
        };
        let (args, session, correlation, scope) = self.db.query_row(
            "SELECT r.args,e.session_id,e.correlation_id,e.stream,e.task_id,e.execution_id
             FROM receipts r JOIN events e USING(event_seq,tx_seq,source_id) WHERE r.tx_seq=?1",
            [receipt.tx_seq],
            |r| {
                Ok((
                    r.get::<_, Vec<u8>>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    stream(r.get(3)?, r.get(4)?, r.get(5)?),
                ))
            },
        )?;
        let scope = scope?;
        let correlation = CorrelationId::new(correlation).map_err(|_| Error::Domain)?;
        let intent = serde_json::from_slice(&args).map_err(|_| Error::Domain)?;
        match Origin::parse(&intent)? {
            Some(Origin::Input | Origin::Accept(_) | Origin::Text(..)) => {
                let object = self.reference(&receipt.source_id, Role::Text)?;
                let input = InputRef::from_record(
                    receipt,
                    session,
                    correlation,
                    object.length,
                    object.digest,
                );
                verify_input(&self.db, &p.0, &input)?;
                Ok(Some(Original::Input(Box::new(input))))
            }
            Some(Origin::Call(input)) => {
                verify_input(&self.db, &p.0, &input)?;
                if session != input.session
                    || correlation
                        != CorrelationId::new(input.correlation.as_str())
                            .map_err(|_| Error::Domain)?
                {
                    return Err(Error::Domain);
                }
                let object = self.reference(&receipt.source_id, Role::Attachment)?;
                let call =
                    CallRef::from_record(receipt, *input, scope, object.length, object.digest);
                Ok(Some(Original::Call(Box::new(call))))
            }
            Some(Origin::Turn(_) | Origin::Session(_)) | None => Err(Error::Conflict),
        }
    }

    fn mint_withdrawer(&self, g: &Principal) -> Result<String> {
        self.atomic(|tx|{
            self.require(g,"manage_read")?;
            let secret=random_id();
            tx.execute("INSERT INTO principals(principal,domain_id,credential_hash,capability) VALUES(?1,?2,?3,'withdraw')",
                params![random_id(),self.identity.domain_id,digest(secret.as_bytes())])?;
            Ok(secret)
        })
    }
    fn grant_withdraw(
        &self,
        g: &Principal,
        token: &str,
        source: &SourceId,
        allow: bool,
    ) -> Result<u64> {
        self.atomic(|tx| {
            self.require(g, "manage_read")?;
            let actor = self.authenticate(token)?;
            self.require(&actor, "withdraw")?;
            let changed = tx.execute(
                "INSERT INTO withdraw_grants(principal,source_id,allowed)
                SELECT ?1,source_id,?3 FROM sources WHERE source_id=?2
                ON CONFLICT(principal,source_id) DO UPDATE SET allowed=excluded.allowed",
                params![actor.0, source.0, allow],
            )?;
            if changed != 1 {
                return Err(Error::Denied);
            }
            self.revise()
        })
    }
    fn grant_stream(&self, g: &Principal, s: &Stream, allow: bool) -> Result<u64> {
        self.atomic(|tx| {
            self.require(g, "manage_read")?;
            tx.execute(
                "INSERT INTO stream_grants(scope,allowed) VALUES(?1,?2)
                ON CONFLICT(scope) DO UPDATE SET allowed=excluded.allowed",
                params![scope(s)?, allow],
            )?;
            self.revise()
        })
    }

    fn withdraw_receipt(&self, w: &Principal, key: CommandId<'_>) -> Result<Option<Receipt>> {
        self.require(w, "withdraw")?;
        crate::trace::actor(&w.0);
        let hit = self
            .db
            .query_row(
                "SELECT source_id,intent_digest,tx_seq,event_seq FROM withdraw_receipts
             WHERE principal=?1 AND command_id=?2",
                params![w.0, key.as_str()],
                |r| {
                    Ok(self.receipt_for(
                        w,
                        key,
                        SourceId(r.get(0)?),
                        &r.get::<_, String>(1)?,
                        r.get(2)?,
                        r.get(3)?,
                    ))
                },
            )
            .optional()?;
        if let Some(ref receipt) = hit {
            crate::trace::dependency(&receipt.source_id, 1);
            self.withdrawal_right(w, &receipt.source_id)?;
            crate::trace::resolved(receipt);
            let (reason,rev):(String,u64)=self.db.query_row(
                "SELECT reason,expected_rev FROM withdraw_receipts WHERE principal=?1 AND command_id=?2",
                params![w.0,key.as_str()],|r|Ok((r.get(0)?,r.get(1)?)))?;
            if Withdrawal::digest(&receipt.source_id, rev, &reason)? != receipt.intent_digest {
                return Err(Error::Domain);
            }
        }
        Ok(hit)
    }

    fn withdrawal_revision(&self, w: &Principal, source: &SourceId) -> Result<u64> {
        self.require(w, "withdraw")?;
        self.withdrawal_right(w, source)?;
        let revision = self.db.query_row(
            "SELECT revision FROM sources WHERE source_id=?1",
            [&source.0],
            |r| r.get(0),
        )?;
        crate::trace::observed_revision(revision);
        Ok(revision)
    }

    fn withdraw(
        &self,
        w: &Principal,
        key: CommandId<'_>,
        request: &Withdrawal<'_>,
    ) -> Result<Receipt> {
        self.command(
            key,
            request.intent(),
            || self.withdraw_receipt(w, key),
            |tx| self.install_withdrawal(tx, w, key, request),
        )
    }

    fn validate_batch(&self, p: &Principal, batch: &Batch<'_>) -> Result<()> {
        // A rejected grant or broken reference should not create an orphan
        // object. Repeat metadata checks in the writer after CAS publication.
        let upper = self.view(p)?.upper;
        if let Some(input) = batch.input() {
            verify_input(&self.db, &p.0, input)?;
        }
        for (entry, _) in batch.iter() {
            self.check_entry(p, entry, upper)?;
        }
        self.check_spans(p, batch)
    }

    fn append_batch(
        &self,
        p: &Principal,
        key: CommandId<'_>,
        batch: &Batch<'_>,
    ) -> Result<Receipt> {
        // Earlier parts or dependencies may have failed during subsequent
        // publication. Recheck the whole set before BEGIN IMMEDIATE.
        for (_, object) in batch.iter() {
            self.dir.read(object)?;
        }
        if let Some(object) = batch.attachment() {
            self.dir.read(object)?;
        }
        self.check_spans(p, batch)?;
        let mut change = self.stage_turn_change(p, batch.origin())?;
        self.command(
            key,
            &batch.intent(),
            || self.lookup(p, key),
            |tx| {
                let receipt = self.install_batch(tx, p, key, batch)?;
                if let Some(staged) = change.as_mut() {
                    self.install_turn_change(tx, p, staged)?;
                }
                Ok(receipt)
            },
        )
    }

    fn task_access(
        &self,
        p: &Principal,
        stream: &Stream,
        materials: &[SourceId],
        source: Option<&SourceId>,
    ) -> Result<()> {
        self.require(p, "owner")?;
        if !self.granted_stream(stream)? {
            return Err(Error::Denied);
        }
        if let Some(source) = source {
            self.check_scope(p, source, false, Some((stream, materials)))?;
        }
        Ok(())
    }

    fn current_version(&self, principal: &str, source: &SourceId) -> Result<u64> {
        self.check()?;
        let (actor, rev, tx): (String, u64, u64) = self.db.query_row(
            "SELECT s.actor,s.content_revision,e.tx_seq FROM sources s
            JOIN events e ON e.event_seq=s.origin WHERE s.source_id=?1",
            [&source.0],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        if actor != principal {
            return Err(Error::Denied);
        }
        let actor = Principal(actor);
        self.require(&actor, "owner")?;
        // Main-only trace viewers cannot infer the existence of material
        // from another stream through a shared transaction or dependency.
        let mut st = self
            .db
            .prepare_cached("SELECT source_id FROM events WHERE tx_seq=?1 AND kind='Append'")?;
        let sources = st
            .query_map([tx], |r| Ok(SourceId(r.get(0)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(st);
        for id in sources {
            self.check_scope(&actor, &id, true, None)?;
            self.verify_upstream_bytes(&id)?;
        }
        Ok(rev)
    }

    fn view(&self, p: &Principal) -> Result<View> {
        self.require(p, "owner")?;
        Ok(self.db.query_row("SELECT event_head,tx_head,grant_revision,visibility_epoch,cursor_key,main_session FROM domain WHERE singleton=1",[],
            |r|Ok(View{identity:self.identity.clone(),principal:p.0.clone(),upper:r.get(0)?,tx:r.get(1)?,grant:r.get(2)?,visibility:r.get(3)?,secret:r.get(4)?,session:r.get(5)?}))?)
    }

    fn members(
        &self,
        p: &Principal,
        f: &Filter,
        upper: u64,
        pin: Option<&Pin>,
    ) -> Result<Vec<Member>> {
        self.require(p, "owner")?;
        if f.from_utc.iter().chain(&f.until_utc).any(|t| !valid_utc(t))
            || f.from_utc
                .as_ref()
                .zip(f.until_utc.as_ref())
                .is_some_and(|(a, b)| a > b)
            || f.after_seq
                .into_iter()
                .chain(f.event)
                .any(|n| n > i64::MAX as u64)
            || f.event == Some(0)
            || f.session.as_deref().is_some_and(|s| s.trim().is_empty())
        {
            return Err(Error::Invalid);
        }
        let correlation = f
            .correlation
            .as_deref()
            .map(CorrelationId::new)
            .transpose()?;
        let (name, task, exec) = match &f.stream {
            None => (None, None, None),
            Some(Stream::Main) => (Some("Main"), None, None),
            Some(Stream::System) => (Some("System"), None, None),
            Some(Stream::Task { task, execution }) => {
                (Some("Task"), Some(task), execution.as_ref())
            }
        };
        if let Some(s) = &f.stream {
            s.validate()?;
            if !self.list_granted(s)? {
                return Err(Error::Denied);
            }
        }
        if let Some(source) = &f.source {
            self.visible(p, source)?;
        }
        let mut st=self.db.prepare_cached(
            "SELECT e.tx_seq,e.event_seq,e.recorded_at,e.stream,e.task_id,e.execution_id,e.session_id,e.author,e.source_id,e.correlation_id,
                    o.length,o.digest,e.corrects
             FROM events e JOIN object_refs o ON o.source_id=e.source_id AND o.role='text'
             WHERE e.kind='Append' AND e.event_seq<=?1 AND e.event_seq>?2
               AND (?3 IS NULL OR e.stream=?3) AND (?4 IS NULL OR e.task_id=?4)
               AND (?5 IS NULL OR e.execution_id=?5) AND (?6 IS NULL OR e.session_id=?6)
               AND (?7 IS NULL OR e.recorded_at>=?7) AND (?8 IS NULL OR e.recorded_at<?8)
               AND (?9 IS NULL OR e.correlation_id=?9) AND (?10 IS NULL OR e.source_id=?10)
               AND (?11 IS NULL OR e.event_seq=?11)
             ORDER BY e.event_seq LIMIT 128")?;
        // Release the SQLite read lock between short keyset scans. No cursor,
        // CAS access or slow consumer can retain this read snapshot.
        let mut members = Vec::new();
        let mut after = f.after_seq.unwrap_or_default();
        loop {
            let _reader = observe_reader(&self.identity.domain_id);
            let mut count = 0;
            let mut rows = st.query(params![
                upper,
                after,
                name,
                task,
                exec,
                f.session,
                f.from_utc,
                f.until_utc,
                correlation.as_ref().map(CorrelationId::as_str),
                f.source.as_ref().map(|id| &id.0),
                f.event
            ])?;
            while let Some(r) = rows.next()? {
                after = r.get(1)?;
                count += 1;
                if let Some(pin) = pin {
                    pin.check(members.len())?;
                }
                let source = SourceId(r.get(8)?);
                match self.visible(p, &source) {
                    Err(Error::Denied) => continue,
                    other => other?,
                };
                if let Some(pin) = pin {
                    pin.check(members.len() + 1)?;
                }
                let event_seq = after;
                let mut causes = self.causes(event_seq)?;
                let mut corrects = r.get::<_, Option<u64>>(12)?;
                for id in causes.clone().into_iter().chain(corrects) {
                    if let Err(e) = self.visible(p, &self.event_source(id)?) {
                        if e != Error::Denied {
                            return Err(e);
                        }
                        causes.retain(|x| *x != id);
                        if corrects == Some(id) {
                            corrects = None;
                        }
                    }
                }
                let author = match r.get::<_, String>(7)?.as_str() {
                    "Master" => Author::Master,
                    "Tool" => Author::Tool,
                    "Model" => Author::Model,
                    "Timer" => Author::Timer,
                    "Environment" => Author::Environment,
                    "Executor" => Author::Executor,
                    _ => return Err(Error::Domain),
                };
                members.push(Member {
                    projection: None,
                    tx_seq: r.get(0)?,
                    event_seq,
                    recorded_at: r.get(2)?,
                    stream: stream(r.get(3)?, r.get(4)?, r.get(5)?)?,
                    session: r.get(6)?,
                    author,
                    correlation: CorrelationId::new(r.get::<_, String>(9)?)
                        .map_err(|_| Error::Domain)?
                        .into_string(),
                    length: r.get(10)?,
                    digest: r.get(11)?,
                    dependencies: self.dependencies(&source.0)?,
                    source,
                    causes,
                    corrects,
                });
            }
            if count < 128 {
                break;
            }
        }
        drop(st);
        // Missing or corrupt dependencies hide only their dependents. Never
        // expose those identities indirectly in a cause or correction link.
        let mut result = Vec::with_capacity(members.len());
        for mut member in members {
            if let Some(pin) = pin {
                pin.check(result.len())?;
            }
            if !member.dependencies.is_empty() {
                match self.verify_upstream_bytes(&member.source) {
                    Err(Error::Denied) => continue,
                    other => other?,
                }
            }
            for id in member.causes.clone().into_iter().chain(member.corrects) {
                if let Err(e) = self.verify_upstream_bytes(&self.event_source(id)?) {
                    if e != Error::Denied {
                        return Err(e);
                    }
                    member.causes.retain(|c| *c != id);
                    if member.corrects == Some(id) {
                        member.corrects = None;
                    }
                }
            }
            result.push(member);
        }
        Ok(result)
    }

    fn wal_sample(&self) -> Result<(WalSample, Option<u64>, Option<BusyReason>)> {
        use std::io::Read;
        self.check()?;
        let (busy, pages, checkpointed): (i64, i64, i64) =
            self.db
                .query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?;
        // SQLite may report unavailable counters when another checkpoint
        // owns the lock. Unknown counters must not reset a stalled window.
        if pages < 0 || checkpointed < 0 || checkpointed > pages {
            return Err(Error::Busy);
        }
        let mut header = [0u8; 24];
        let generation = if pages == 0 {
            0
        } else {
            let name = self.dir.database().into_os_string();
            let mut wal = name;
            wal.push("-wal");
            use std::os::unix::fs::OpenOptionsExt;
            let mut f = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(wal)?;
            if !f.metadata()?.is_file() {
                return Err(Error::Storage);
            }
            f.read_exact(&mut header)?;
            u64::from_be_bytes(header[16..24].try_into().map_err(|_| Error::Storage)?)
        };
        let reason = if busy != 0 {
            Some(BusyReason::CheckpointBusy)
        } else if checkpointed < pages {
            Some(BusyReason::Incomplete)
        } else {
            None
        };
        Ok((
            WalSample {
                busy: busy != 0 || checkpointed < pages,
                pages: pages.max(0) as u64,
                checkpointed: checkpointed.max(0) as u64,
                generation,
                tx_head: self.db.query_row(
                    "SELECT tx_head FROM domain WHERE singleton=1",
                    [],
                    |r| r.get(0),
                )?,
            },
            reader_age(&self.identity.domain_id),
            reason,
        ))
    }
}

impl Local {
    fn install_withdrawal(
        &self,
        tx: &Transaction<'_>,
        w: &Principal,
        key: CommandId<'_>,
        request: &Withdrawal<'_>,
    ) -> Result<Receipt> {
        let source = request.source;
        self.withdrawal_right(w, source)?;
        let (available, rev): (bool, u64) = tx.query_row(
            "SELECT visibility='Available',revision FROM sources WHERE source_id=?1",
            [&source.0],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        crate::trace::observed_revision(rev);
        request.decide(available, rev)?;
        let (tx_seq,event_seq):(u64,u64)=tx.query_row(
                "UPDATE domain SET tx_head=tx_head+1,event_head=event_head+1,visibility_epoch=visibility_epoch+1
                   WHERE singleton=1 AND tx_head<9223372036854775807 AND event_head<9223372036854775807
                   AND visibility_epoch<9223372036854775807 RETURNING tx_head,event_head",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
        tx.execute("INSERT INTO events(event_seq,tx_seq,stream,task_id,execution_id,session_id,recorded_at,kind,correlation_id,source_id)
                 SELECT ?1,?2,stream,task_id,execution_id,session_id,strftime('%Y-%m-%dT%H:%M:%fZ','now'),'Withdrawal',correlation_id,source_id
                 FROM events WHERE source_id=?3 AND kind='Append'",params![event_seq,tx_seq,source.0])?;
        let changes=tx.execute("UPDATE sources SET visibility='Withdrawn',revision=revision+1,withdrawal=?1 WHERE source_id=?2 AND revision=?3 AND visibility='Available'",params![event_seq,source.0,rev])?;
        if changes != 1 {
            return Err(Error::Conflict);
        }
        tx.execute("INSERT INTO withdraw_receipts(principal,command_id,source_id,reason,expected_rev,tx_seq,event_seq,intent_digest)
                      VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",params![w.0,key.as_str(),source.0,request.reason,request.rev,tx_seq,event_seq,request.intent()])?;
        crate::stage!("withdraw_installed");
        Ok(self.receipt_for(w, key, source.clone(), request.intent(), tx_seq, event_seq))
    }
    fn install_batch(
        &self,
        tx: &Transaction<'_>,
        p: &Principal,
        key: CommandId<'_>,
        batch: &Batch<'_>,
    ) -> Result<Receipt> {
        let (upper, grant): (u64, u64) = tx.query_row(
            "SELECT event_head,grant_revision FROM domain WHERE singleton=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if let Some(input) = batch.input() {
            verify_input(tx, &p.0, input)?;
        }
        for (entry, _) in batch.iter() {
            self.check_entry(p, entry, upper)?;
        }
        let count = batch.iter().count();
        let (tx_seq,last):(u64,u64)=tx.query_row(
                "UPDATE domain SET tx_head=tx_head+1,event_head=event_head+?1
                 WHERE singleton=1 AND tx_head<9223372036854775807 AND event_head<=9223372036854775807-?1
                 RETURNING tx_head,event_head",[count],|r|Ok((r.get(0)?,r.get(1)?)))?;
        let accepting = matches!(batch.origin(), Some(Origin::Accept(_) | Origin::Text(..)));
        if accepting {
            crate::stage!("after_row");
        }
        let mut subjects = Vec::new();
        for (idx, (entry, obj)) in batch.iter().enumerate() {
            let seq = upper + 1 + idx as u64;
            let id = self.new_source_id()?;
            let (name, task, execution) = match &entry.stream {
                Stream::Main => ("Main", None, None),
                Stream::System => ("System", None, None),
                Stream::Task { task, execution } => ("Task", Some(task), execution.as_ref()),
            };
            let correlation = entry
                .correlation_id()?
                .unwrap_or_else(CorrelationId::generated);
            tx.execute("INSERT INTO events(event_seq,tx_seq,stream,task_id,execution_id,author,corrects,session_id,recorded_at,kind,correlation_id,source_id)
                     SELECT ?1,?2,?3,?4,?5,?6,?7,main_session,strftime('%Y-%m-%dT%H:%M:%fZ','now'),'Append',?8,?9 FROM domain WHERE singleton=1",
                     params![seq,tx_seq,name,task,execution,entry.author.name(),entry.corrects,correlation.as_str(),id.0])?;
            if accepting {
                crate::stage!("after_event");
            }
            tx.execute("INSERT INTO sources(source_id,origin,actor,content_revision,visibility) VALUES(?1,?2,?3,1,'Available')",params![id.0,seq,p.0])?;
            if accepting {
                crate::stage!("after_business_key");
            }
            tx.execute("INSERT INTO object_refs(source_id,role,digest,length,format,version) VALUES(?1,'text',?2,?3,'utf8',1)",params![id.0,obj.digest,obj.length])?;
            if let Some(object) = batch.attachment() {
                tx.execute(
                    "INSERT INTO object_refs(source_id,role,digest,length,format,version)
                     VALUES(?1,?2,?3,?4,?5,?6)",
                    params![
                        id.0,
                        object.role.name(),
                        object.digest,
                        object.length,
                        object.format,
                        object.version
                    ],
                )?;
            }
            tx.execute(
                "INSERT INTO read_grants(source_id,principal,revision,allowed) VALUES(?1,?2,?3,1)",
                params![id.0, p.0, grant],
            )?;
            for (n, cause) in entry.causes.iter().enumerate() {
                tx.execute(
                    "INSERT INTO event_causes VALUES(?1,?2,?3)",
                    params![seq, cause, n],
                )?;
            }
            for (n, span) in entry.dependencies.iter().enumerate() {
                tx.execute(
                    "INSERT INTO source_dependencies VALUES(?1,?2,?3,?4,?5,?6)",
                    params![id.0, n, span.source.0, span.rev, span.start, span.end],
                )?;
            }
            crate::trace::dependency(&id, 1);
            subjects.push(id);
            crate::stage!("log_event_installed");
        }
        if accepting {
            crate::stage!("after_edge");
        }
        let source = subjects.first().cloned().ok_or(Error::Invalid)?;
        let intent = batch.intent();
        debug_assert_eq!(upper + count as u64, last);
        let mut receipt = self.receipt_for(p, key, source.clone(), &intent, tx_seq, upper + 1);
        receipt.subjects = subjects;
        self.install_turn(tx, p, batch, &mut receipt)?;
        tx.execute(
            "INSERT INTO receipts(principal,command_id,domain_id,restore_epoch,takeover_id,
                 op,args,intent_digest,tx_seq,event_seq,source_id,outcome)
                 VALUES(?1,?2,?3,?4,?5,'log.append',?6,?7,?8,?9,?10,'Committed')",
            params![
                p.0,
                key.as_str(),
                self.identity.domain_id,
                self.identity.restore_epoch,
                self.identity.takeover_id,
                batch.canonical(),
                intent,
                tx_seq,
                upper + 1,
                source.0
            ],
        )?;
        if accepting {
            crate::stage!("after_receipt_write");
        }
        Ok(receipt)
    }
}
