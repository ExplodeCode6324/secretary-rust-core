//! The owner index is append-only. Each row points at exactly one immutable
//! Log command. Resolve all references under the requesting principal before
//! disclosing a projection or interpreting its persisted protocol content.
use super::Local;
use crate::application::UnitOfWork;
use crate::call::{CallPort, RequestPlan};
use crate::log::{Batch, InputRef, LogPort, Origin, Original};
use crate::main::{Control, SessionView, TextInput, notice_grant};
use crate::main_turn::{Op, Turn, TurnPort};
use crate::types::*;
use rusqlite::{Connection, Transaction, params};

fn origin(bytes: &[u8]) -> Result<Option<Origin>> {
    Origin::parse(&serde_json::from_slice(bytes).map_err(|_| Error::Domain)?)
}
fn proof(
    tx: u64,
    owner: &str,
    revision: u64,
    candidate: &Option<String>,
    intent: &str,
    registration: Option<&[u8]>,
) -> Result<String> {
    Ok(digest(
        &serde_json::to_vec(&(
            "turn.v3",
            tx,
            owner,
            revision,
            candidate,
            intent,
            registration.map(digest),
        ))
        .map_err(|_| Error::Domain)?,
    ))
}
fn ledger(db: &Connection, t: &mut Turn, before: u64) -> Result<()> {
    let step = &mut t.view.step;
    let (generation, used, highest): (u64, u64, Option<u64>) = db.query_row(
        "SELECT coalesce(max(generation) FILTER (WHERE ordinal=?2),0),
                count(*) FILTER (WHERE action='begin'), max(ordinal)
           FROM call_receipts WHERE source_id=?1 AND tx_seq<?3",
        params![step.owner.0, step.ordinal, before],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    if highest.is_some_and(|n| t.settings.is_none() || n > step.ordinal) || used < step.ordinal {
        return Err(Error::Domain);
    }
    step.generation = generation;
    // "Included" requires an actual send intent after the guidance event.
    // A late correction can supersede a saved draft but never alter its wire.
    if used > t.view.used && t.guidance_pending {
        t.guidance_pending = false;
        t.view.controls.push("GuidanceIncluded".into());
    }
    t.view.used = used;
    if used > t.settings.as_ref().map_or(0, |s| s.allowance) {
        return Err(Error::Domain);
    }
    Ok(())
}

fn reconstruct(db: &Connection, p: &str, owner: &SourceId, boot: &str) -> Result<Turn> {
    let mut st = db.prepare_cached(
        "SELECT t.tx_seq,t.revision,t.candidate,t.proof,r.args,r.source_id,r.intent_digest,r.principal,
                e.author,o.digest,o.length,t.registration
         FROM turn_events t JOIN receipts r USING(tx_seq) JOIN events e USING(event_seq,tx_seq,source_id)
          JOIN object_refs o USING(source_id)
         WHERE t.owner=?1 AND o.role='text' ORDER BY t.tx_seq")?;
    let mut rows = st.query([&owner.0])?;
    let mut turn: Option<Turn> = None;
    while let Some(row) = rows.next()? {
        let tx = row.get(0)?;
        let revision = row.get(1)?;
        let candidate: Option<String> = row.get(2)?;
        let raw: Vec<u8> = row.get(4)?;
        let intent = row.get::<_, String>(6)?;
        let registration: Option<Vec<u8>> = row.get(11)?;
        if row.get::<_, String>(7)? != p
            || digest(&raw) != intent
            || proof(
                tx,
                &owner.0,
                revision,
                &candidate,
                &intent,
                registration.as_deref(),
            )? != row.get::<_, String>(3)?
        {
            return Err(Error::Domain);
        }
        match (origin(&raw)?, &mut turn) {
            (Some(Origin::Accept(source)), None)
                if row.get::<_, String>(5)? == owner.0 && revision == 1 =>
            {
                let candidate = candidate
                    .filter(|c| issued_id(c) && c != &source.0 && c != &owner.0)
                    .ok_or(Error::Domain)?;
                let length: usize = db
                    .query_row(
                        "SELECT o.length FROM object_refs o JOIN sources s USING(source_id)
                     JOIN events e ON s.origin=e.event_seq WHERE o.source_id=?1 AND o.role='text'
                     AND s.actor=?2 AND e.tx_seq<?3 AND e.stream='Main' AND s.content_revision=1",
                        params![source.0, p, tx],
                        |r| r.get(0),
                    )
                    .map_err(|_| Error::Domain)?;
                turn = Some(Turn::accepted(
                    owner.clone(),
                    candidate,
                    source,
                    length,
                    boot.to_owned(),
                ));
            }
            (Some(Origin::Text(_, _)), None)
                if row.get::<_, String>(5)? == owner.0 && revision == 1 =>
            {
                let candidate = candidate
                    .filter(|c| issued_id(c) && c != &owner.0)
                    .ok_or(Error::Domain)?;
                let mut t = Turn::accepted(
                    owner.clone(),
                    candidate,
                    owner.clone(),
                    row.get(10)?,
                    boot.to_owned(),
                );
                t.text = true;
                let Registration(_, grant, review) = decode_registration(registration.as_deref())?;
                t.notice = grant;
                t.review = review;
                turn = Some(t);
            }
            (Some(Origin::Turn(cmd)), Some(t)) if cmd.owner == *owner => {
                ledger(db, t, tx)?;
                let entry = cmd.op.entry();
                if row.get::<_, String>(8)? != entry.author.name()
                    || row.get::<_, String>(9)? != digest(entry.text.as_bytes())
                {
                    return Err(Error::Domain);
                }
                t.apply(&cmd.op).map_err(|_| Error::Domain)?;
                // Host dispositions are addressed by their own Log original.
                // Never hand out the superseded provider draft as the answer.
                if matches!(
                    cmd.op,
                    Op::SourceGap(..)
                        | Op::Control(_, Control::Decline(_) | Control::Invalidate(_, _, true))
                ) {
                    t.view.response = Some(row.get(5)?);
                }
                if t.view.revision != revision {
                    return Err(Error::Domain);
                }
            }
            _ => return Err(Error::Domain),
        }
    }
    let mut t = turn.ok_or(Error::Conflict)?;
    ledger(db, &mut t, i64::MAX as u64)?;
    Ok(t)
}
pub(crate) fn verify_turns(db: &Connection) -> Result<()> {
    let mut stmt = db.prepare(
        "SELECT r.args,r.source_id,r.principal,t.owner
           FROM receipts r LEFT JOIN turn_events t USING(tx_seq)",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let owner: Option<String> = row.get(3)?;
        match origin(&row.get::<_, Vec<u8>>(0)?)? {
            Some(Origin::Accept(_) | Origin::Text(..)) => {
                let id = SourceId(row.get(1)?);
                if owner.as_ref() != Some(&id.0) {
                    return Err(Error::Domain);
                }
                reconstruct(db, &row.get::<_, String>(2)?, &id, "").map_err(|_| Error::Domain)?;
            }
            Some(Origin::Turn(cmd))
                if owner.as_ref() == Some(&cmd.owner.0)
                    && db
                        .prepare_cached("SELECT 1 FROM turn_events WHERE owner=?1 AND revision=1")?
                        .exists([&cmd.owner.0])? => {}
            None | Some(Origin::Input | Origin::Call(_) | Origin::Session(_))
                if owner.is_none() => {}
            _ => return Err(Error::Domain),
        }
    }
    Ok(())
}

impl TurnPort for Local {
    fn origin_at(&self, p: &Principal, r: &Receipt) -> Result<Origin> {
        self.require(p, "owner")?;
        self.check_scope(p, &r.source_id, true, None)?;
        let bytes: Vec<u8> = self.db.query_row(
            "SELECT args FROM receipts WHERE tx_seq=?1 AND principal=?2 AND source_id=?3",
            params![r.tx_seq, p.0, r.source_id.0],
            |row| row.get(0),
        )?;
        if digest(&bytes) != r.intent_digest {
            return Err(Error::Domain);
        }
        origin(&bytes)?.ok_or(Error::Conflict)
    }
    fn step_at(
        &self,
        p: &Principal,
        r: &Receipt,
        step: &crate::runtime::StepRef,
    ) -> Result<crate::runtime::StepRef> {
        self.load_turn(p, &step.owner)?;
        let revision = self.db.query_row(
            "SELECT revision FROM turn_events WHERE tx_seq=?1 AND owner=?2",
            params![r.tx_seq, step.owner.0],
            |row| row.get(0),
        )?;
        let mut successor = step.clone();
        successor.revision = revision;
        if let Origin::Turn(cmd) = self.origin_at(p, r)? {
            match cmd.op {
                Op::Control(_, Control::Replan(_, _, true)) => {
                    successor.generation = crate::application::revision_next(step.generation)?;
                }
                Op::Control(_, Control::CorrectReceipt) => {
                    successor.ordinal = crate::application::revision_next(step.ordinal)?;
                    successor.generation = 0;
                }
                _ => {}
            }
        }
        Ok(successor)
    }
    fn session_view(&self, p: &Principal) -> Result<SessionView> {
        self.session_view_at(p, i64::MAX as u64)
    }
    fn session_view_at(&self, p: &Principal, upper: u64) -> Result<SessionView> {
        self.project_session(p, true, upper)
    }
    fn load_turn(&self, p: &Principal, owner: &SourceId) -> Result<Turn> {
        self.require(p, "owner")?;
        self.check_scope(p, owner, true, None)?;
        let mut t = reconstruct(&self.db, &p.0, owner, &self.boot)?;
        self.check_scope(p, &t.source, true, None)?;
        let mut stmt = self.db.prepare_cached(
            "SELECT source_id FROM receipts JOIN turn_events USING(tx_seq) WHERE owner=?1",
        )?;
        let mut rows = stmt.query([&owner.0])?;
        while let Some(row) = rows.next()? {
            self.check_dependencies(p, &SourceId(row.get(0)?))?;
        }
        if t.text
            && t.settings.is_some()
            && t.view.output.is_none()
            && t.view.parked.is_none()
            && self
                .db
                .prepare_cached(
                    "SELECT 1 FROM turn_events WHERE owner<>?1 AND revision>1 AND tx_seq>
                (SELECT max(tx_seq) FROM turn_events WHERE owner=?1)",
                )?
                .exists([&owner.0])?
            && self.session_view(p)?.input(owner)?.parked.as_deref() == Some("AccessInterrupted")
        {
            t.view.parked = Some("AccessInterrupted".into());
        }
        Ok(t)
    }
    fn turn_input(&self, p: &Principal, owner: &SourceId) -> Result<InputRef> {
        let key: String = self
            .db
            .query_row(
                "SELECT command_id FROM receipts WHERE source_id=?1 AND principal=?2",
                params![owner.0, p.0],
                |r| r.get(0),
            )
            .map_err(|_| Error::Denied)?;
        match self.original(p, CommandId::new(&key)?)? {
            Some(Original::Input(input)) if input.receipt.source_id == *owner => Ok(*input),
            _ => Err(Error::Domain),
        }
    }
}
impl Local {
    pub(super) fn receipt_locators(&self, receipt: &mut Receipt, args: &[u8]) -> Result<()> {
        match origin(args)? {
            Some(Origin::Accept(source) | Origin::Text(Some(source), _)) => {
                self.check_scope(&Principal(receipt.principal.clone()), &source, true, None)?;
                self.link_accepted(receipt)?;
            }
            Some(Origin::Text(None, _)) => self.link_accepted(receipt)?,
            Some(Origin::Session(change)) => {
                // Legacy acknowledgements lacked durable dependency spans.
                // Reconstruct their basis at the commit, under today's grants.
                if let Some(id) = change.admin.notice_id()
                    && !self
                        .db
                        .prepare_cached("SELECT 1 FROM source_dependencies WHERE source_id=?1")?
                        .exists([&receipt.source_id.0])?
                {
                    let p = Principal(receipt.principal.clone());
                    self.session_view_at(&p, receipt.event_seq)?
                        .notice_dependencies(id)?;
                }
            }
            Some(Origin::Turn(cmd))
                if matches!(
                    cmd.op,
                    Op::Output(..)
                        | Op::SourceGap(..)
                        | Op::Control(_, Control::Decline(_) | Control::Invalidate(_, _, true))
                ) =>
            {
                receipt.result = Some(receipt.source_id.clone())
            }
            _ => {}
        }
        Ok(())
    }
    fn link_accepted(&self, receipt: &mut Receipt) -> Result<()> {
        if !self
            .db
            .prepare_cached(
                "SELECT 1 FROM turn_events WHERE tx_seq=?1 AND owner=?2 AND revision=1",
            )?
            .exists(params![receipt.tx_seq, receipt.source_id.0])?
        {
            return Err(Error::Domain);
        }
        receipt.followups.push(receipt.source_id.clone());
        Ok(())
    }

    pub(super) fn check_step_plan(&self, p: &Principal, plan: &RequestPlan) -> Result<()> {
        if plan.step.is_none() {
            if self
                .db
                .prepare_cached("SELECT 1 FROM turn_events WHERE owner=?1")?
                .exists([&plan.input.receipt.source_id.0])?
            {
                return Err(Error::Denied);
            }
            return Ok(());
        }
        self.check_active_step(p, plan, true)
    }

    pub(super) fn check_active_step(
        &self,
        p: &Principal,
        plan: &RequestPlan,
        pre_debit: bool,
    ) -> Result<()> {
        let turn = self.load_turn(p, &plan.input.receipt.source_id)?;
        let settings = turn.settings.as_ref().ok_or(Error::Conflict)?;
        if pre_debit
            && (turn.view.used >= settings.allowance || turn.expired(crate::call::now_ms()?))
        {
            return Err(Error::NoProgress);
        }
        let expected = if turn.text {
            turn.text_plan(plan.input.clone(), plan.grant_rev, &self.session_view(p)?)?
        } else {
            turn.plan(plan.input.clone(), plan.grant_rev)?
        };
        if expected != *plan {
            return Err(Error::Conflict);
        }
        Ok(())
    }
    pub(super) fn install_turn(
        &self,
        tx: &Transaction<'_>,
        p: &Principal,
        batch: &Batch<'_>,
        r: &mut Receipt,
    ) -> Result<()> {
        let mut registration = None;
        let (owner, revision, candidate) = match batch.origin() {
            Some(Origin::Accept(source)) => {
                self.check_scope(p, source, true, None)?;
                r.followups.push(r.source_id.clone());
                (r.source_id.clone(), 1, Some(random_id()))
            }
            Some(Origin::Text(source, explicit)) => {
                if let Some(s) = source {
                    self.check_scope(p, s, true, None)?;
                    if !self.db.prepare_cached("SELECT 1 FROM events WHERE source_id=?1 AND kind='Append' AND author='Master'")?.exists([&s.0])?{return Err(Error::Denied)}
                }
                // Derive the protected Work delta once, inside the admission
                // transaction, with the real source ID and acceptance order.
                let candidate = random_id();
                let text = &batch.iter().next().ok_or(Error::Invalid)?.0.text;
                let session = self.project_session(p, false, i64::MAX as u64)?;
                let next = crate::action::register(&session.work, &r.source_id, r.event_seq, text)?;
                let delta = (next != session.work).then_some(next);
                let grant = explicit.clone().or_else(|| notice_grant(text));
                // An independent later input can intersect a pending write.
                // Keep ordinary inputs on the unaugmented request path.
                let review = session
                    .inputs
                    .iter()
                    .any(|item| !item.closed && item.waits.iter().any(|w| w == "Approval"))
                    .then(|| crate::main::ReviewManifest::new(text));
                registration = Some(
                    serde_json::to_vec(&Registration(delta, grant, review))
                        .map_err(|_| Error::Invalid)?,
                );
                r.followups.push(r.source_id.clone());
                (r.source_id.clone(), 1, Some(candidate))
            }
            Some(Origin::Turn(cmd)) => {
                let mut t = self.load_turn(p, &cmd.owner)?;
                if t.text {
                    let session = self.session_view(p)?;
                    match &cmd.op {
                        Op::Control(_, Control::AutoGrant)
                            if t.expired(crate::call::now_ms()?)
                                || t.settings_rev != session.settings_rev =>
                        {
                            return Err(Error::NoProgress);
                        }
                        Op::TextClaim(cfg, rev, _)
                        | Op::TextClaimConfigured(cfg, rev, _, _)
                        | Op::Control(
                            _,
                            Control::Replan(cfg, rev, _) | Control::ReplanActive(cfg, rev),
                        ) => {
                            if matches!(
                                &cmd.op,
                                Op::Control(
                                    _,
                                    Control::Replan(_, _, true) | Control::ReplanActive(..)
                                )
                            ) && t.view.parked.is_none()
                            {
                                if session.active.as_ref() != Some(&cmd.owner) {
                                    return Err(Error::Conflict);
                                }
                            } else {
                                session.require_slot(&cmd.owner, t.settings.is_some())?;
                            }
                            if *rev != session.settings_rev
                                || session.settings.as_ref() != Some(cfg.as_ref())
                            {
                                return Err(Error::Conflict);
                            }
                        }
                        Op::Control(_, control @ (Control::Resume | Control::CorrectReceipt)) => {
                            session.require_slot(&cmd.owner, true)?;
                            if matches!(control, Control::CorrectReceipt)
                                && (t.expired(crate::call::now_ms()?)
                                    || !t.receipts_match(&session, &t.acceptance.join(" "))
                                    || self
                                        .call_snapshot(p, &t.view.step.slot())?
                                        .and_then(|s| s.saved)
                                        .is_none_or(|s| s.stop != crate::call::Stop::End))
                            {
                                return Err(Error::Conflict);
                            }
                            if t.view.waits == ["PendingReview"] {
                                let seq = session.input(&cmd.owner)?.seq;
                                if session
                                    .inputs
                                    .iter()
                                    .any(|input| input.seq > seq && !input.reviewed)
                                {
                                    return Err(Error::Conflict);
                                }
                            }
                            if t.view.waits == ["ExpiredUnsent"]
                                && self.call_status(p, &t.view.step.slot())?.disposition
                                    != Some(crate::call::Disposition::ExpiredUnsent)
                            {
                                return Err(Error::Conflict);
                            }
                            if t.view.waits == ["Uncertain"]
                                && self
                                    .call_snapshot(p, &t.view.step.slot())?
                                    .is_none_or(|s| s.saved.is_none())
                            {
                                return Err(Error::Conflict);
                            }
                            if session.input(&cmd.owner)?.parked.is_none() {
                                return Err(Error::Conflict);
                            }
                            if t.settings_rev != session.settings_rev {
                                return Err(Error::Conflict);
                            }
                        }
                        Op::Control(_, Control::Reply(question, answer, _)) => {
                            if session
                                .inputs
                                .iter()
                                .filter(|i| !i.closed && i.question.as_ref() == Some(question))
                                .count()
                                != 1
                            {
                                return Err(Error::Conflict);
                            }
                            let input = session.input(answer)?;
                            if input.claimed
                                || input.closed
                                || input.seq <= session.input(&cmd.owner)?.seq
                            {
                                return Err(Error::Conflict);
                            }
                        }
                        Op::Control(_, Control::Decide(_, true))
                            if t.stale_approval(
                                &session,
                                self.status()?.grant_revision,
                                crate::call::now_ms()?,
                            )?
                            .is_some() =>
                        {
                            return Err(Error::Denied);
                        }
                        Op::Control(_, Control::Invalidate(_, reason, _))
                            if *reason != crate::main::Invalidation::Revoked
                                && t.stale_approval(
                                    &session,
                                    self.status()?.grant_revision,
                                    crate::call::now_ms()?,
                                )? != Some(*reason) =>
                        {
                            return Err(Error::Conflict);
                        }
                        Op::Output(..) | Op::SourceGap(..) => {
                            if let Op::Output(_, _, text) = &cmd.op
                                && !t.receipts_match(&session, text)
                            {
                                return Err(Error::Conflict);
                            }
                            let gap = session.restricted && t.partial_read();
                            if gap != matches!(cmd.op, Op::SourceGap(..))
                                || session.active.as_ref() != Some(&cmd.owner)
                                || session.settings_rev != t.settings_rev
                            {
                                return Err(Error::Conflict);
                            }
                        }
                        Op::Effect(_, effect) => {
                            if (effect.attempt == 0 && session.revision != effect.revision)
                                || session.settings_rev != t.settings_rev
                                || session.active.as_ref() != Some(&cmd.owner)
                            {
                                return Err(Error::Conflict);
                            }
                            if self.status()?.grant_revision != effect.grant_rev {
                                return Err(Error::Denied);
                            }
                            let attempt = t
                                .view
                                .reads
                                .iter()
                                .find(|r| r.command_id == effect.key)
                                .ok_or(Error::Conflict)?;
                            if crate::call::now_ms()? >= attempt.deadline {
                                return Err(Error::NoProgress);
                            }
                            if effect.notices.is_some() || effect.work.is_some() {
                                if session.restricted {
                                    return Err(Error::Denied);
                                }
                                crate::stage!("commit_local");
                            }
                        }
                        _ => {}
                    }
                }
                let expected = match &cmd.op {
                    Op::Assess(_, assessment) => {
                        let session = self.session_view(p)?;
                        if t.settings_rev != session.settings_rev
                            || session.input(&cmd.owner)?.reviewed
                            || session.active.as_ref() != Some(&cmd.owner)
                            || self.status()?.grant_revision != assessment.grant
                            || (assessment.unrelated && session.restricted)
                            || self
                                .call_snapshot(p, &t.view.step.slot())?
                                .and_then(|c| c.saved)
                                .is_none_or(|s| s.output_digest != assessment.digest)
                        {
                            return Err(Error::Conflict);
                        }
                        Some(&assessment.response)
                    }
                    Op::Register(_, read) => {
                        if read.boot != self.boot || crate::call::now_ms()? >= read.deadline {
                            return Err(Error::NoProgress);
                        }
                        Some(&read.response_id)
                    }
                    Op::Close(_, response, _) | Op::Supersede(_, response) => Some(response),
                    Op::Control(_, Control::Decline(_) | Control::Invalidate(_, _, true)) => {
                        r.result = Some(r.source_id.clone());
                        None
                    }
                    Op::SourceGap(_, response) | Op::Output(_, response, _) => {
                        r.result = Some(r.source_id.clone());
                        Some(response)
                    }
                    _ => None,
                };
                if let Some(response) = expected {
                    let saved = self
                        .call_snapshot(p, &t.view.step.slot())?
                        .and_then(|s| s.saved)
                        .ok_or(Error::Conflict)?;
                    if &saved.response_id != response {
                        return Err(Error::Conflict);
                    }
                }
                t.apply(&cmd.op)?;
                (cmd.owner.clone(), t.view.revision, None)
            }
            _ => return Ok(()),
        };
        let binding = proof(
            r.tx_seq,
            &owner.0,
            revision,
            &candidate,
            &r.intent_digest,
            registration.as_deref(),
        )?;
        tx.execute(
            "INSERT INTO turn_events(tx_seq,owner,revision,candidate,proof,registration) VALUES(?1,?2,?3,?4,?5,?6)",
            params![r.tx_seq,owner.0,revision,candidate,binding,registration],
        )?;
        if revision == 1 {
            crate::stage!("after_followup");
        }
        Ok(())
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Registration(
    Option<serde_json::Value>,
    Option<crate::main::NoticeGrant>,
    #[serde(default, skip_serializing_if = "Option::is_none")] Option<crate::main::ReviewManifest>,
);
fn decode_registration(bytes: Option<&[u8]>) -> Result<Registration> {
    serde_json::from_slice(bytes.ok_or(Error::Domain)?).map_err(|_| Error::Domain)
}
impl Local {
    fn admitted_source(&self, p: &Principal, id: &SourceId) -> Result<bool> {
        match self.check_scope(p, id, true, None) {
            Ok(()) => Ok(true),
            Err(Error::Denied | Error::Withdrawn) => Ok(false),
            Err(e) => Err(e),
        }
    }
    fn project_session(&self, p: &Principal, filter: bool, upper: u64) -> Result<SessionView> {
        self.require(p, "owner")?;
        let mut session = SessionView::default();
        let mut exits = self.context_exits(p, upper)?.into_iter().peekable();
        let mut restricted = std::collections::HashSet::new();
        let mut hidden_inputs = std::collections::HashSet::new();
        let mut hidden_publications = std::collections::HashSet::new();
        let mut stmt = self.db.prepare_cached(
            "SELECT r.args,r.intent_digest,r.source_id,e.event_seq,o.length,t.registration,o.digest
            FROM receipts r JOIN events e USING(event_seq,tx_seq,source_id)
            JOIN object_refs o USING(source_id) LEFT JOIN turn_events t USING(tx_seq)
            WHERE r.principal=?1 AND o.role='text' AND e.stream='Main' AND e.event_seq<=?2 ORDER BY r.tx_seq",
        )?;
        let mut rows = stmt.query(params![p.0, upper])?;
        while let Some(row) = rows.next()? {
            let raw: Vec<u8> = row.get(0)?;
            let source = SourceId(row.get(2)?);
            let seq: u64 = row.get(3)?;
            while let Some((_, assembly)) = exits.next_if(|(e, _)| *e < seq) {
                session.retire(assembly)
            }
            if digest(&raw) != row.get::<_, String>(1)? {
                return Err(Error::Domain);
            }
            match origin(&raw)? {
                Some(Origin::Session(change)) => {
                    if let Some(id) = change.admin.notice_id() {
                        // Replay into the private projection in order. Withhold
                        // the affected notice, not the entire session.
                        if filter && !self.admitted_source(p, &source)? {
                            hidden_publications
                                .insert(crate::action::notice_source(&session.notices, id)?.0);
                        }
                    } else if !matches!(change.admin, crate::main::Admin::Review(..)) {
                        self.check_scope(p, &source, true, None)?;
                    }
                    session.apply_admin(&change, &source, seq)?;
                }
                Some(Origin::Text(..)) => {
                    if filter && !self.admitted_source(p, &source)? {
                        hidden_inputs.insert(source.0.clone());
                        restricted.insert(source.0.clone());
                    }
                    let length = row.get(4)?;
                    let registration: Vec<u8> = row.get(5)?;
                    let Registration(state, grant, _) = decode_registration(Some(&registration))?;
                    if let Some(work) = state {
                        session.work = work
                    }
                    #[cfg(test)]
                    {
                        let obj_digest: String = row.get(6)?;
                        session.source_digests.insert(source.0.clone(), obj_digest);
                    }
                    session.inputs.push(TextInput {
                        owner: source,
                        seq,
                        len: length,
                        claimed: false,
                        parked: None,
                        answered: false,
                        output: None,
                        reviewed: false,
                        closed: false,
                        waits: vec![],
                        question: None,
                        ready: None,
                        notice: grant,
                        publication: None,
                    });
                    session.revision = seq;
                }
                Some(Origin::Turn(cmd)) if session.inputs.iter().any(|x| x.owner == cmd.owner) => {
                    if filter && !self.admitted_source(p, &source)? {
                        if matches!(&cmd.op, Op::Effect(_, effect) if effect.notices.is_some()) {
                            hidden_publications.insert(cmd.owner.0.clone());
                        }
                        restricted.insert(cmd.owner.0.clone());
                    }
                    session.apply_turn(&cmd.owner, &cmd.op, &source, seq)?;
                }
                _ => {}
            }
        }
        for (_, assembly) in exits {
            session.retire(assembly)
        }
        // Repeated failed calls can stop a turn as part of group closure.
        // Closing that group and releasing the slot are one durable event.
        if upper == i64::MAX as u64
            && let Some(owner) = session.active.clone()
            && let Some(reason) = reconstruct(&self.db, &p.0, &owner, &self.boot)?.view.parked
        {
            let item = session
                .inputs
                .iter_mut()
                .find(|i| i.owner == owner)
                .ok_or(Error::Domain)?;
            item.parked = Some(reason.clone());
            item.waits.push(reason);
            session.active = None;
        }
        if !restricted.is_empty() || !hidden_publications.is_empty() {
            if session
                .active
                .as_ref()
                .is_some_and(|v| restricted.contains(&v.0))
            {
                session.active = None;
            }
            // A revoked dependency of a tool result hides the dependent
            // turn, not its independently authorized original user input.
            session
                .inputs
                .retain(|x| !hidden_inputs.contains(&x.owner.0));
            #[cfg(test)]
            session
                .source_digests
                .retain(|id, _| !hidden_inputs.contains(id));
            for input in &mut session.inputs {
                if hidden_publications.contains(&input.owner.0) {
                    input.publication = None;
                }
                if restricted.contains(&input.owner.0) {
                    input.output = None;
                    input.answered = false;
                    input.ready = None;
                    input.question = None;
                    input.waits.clear();
                    input.parked = None;
                }
            }
            session
                .forced_evicted
                .retain(|id| !restricted.contains(&id.0));
            session.evicted.retain(|id| !restricted.contains(&id.0));
            let mut times = std::mem::take(&mut session.close_seq).into_iter();
            session.history.retain(|(a, _)| {
                let time = times.next().expect("paired close sequence");
                if restricted.contains(&a.source.0) {
                    false
                } else {
                    session.close_seq.push(time);
                    true
                }
            });
            (session.work, session.notices) =
                crate::action::filter(&session.work, &session.notices, &session.inputs)?;
            session.restricted = true;
        }
        Ok(session)
    }
}
