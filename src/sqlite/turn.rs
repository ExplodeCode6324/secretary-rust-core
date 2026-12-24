//! The owner index is append-only. Each row points at exactly one immutable
//! Log command. Resolve all references under the requesting principal before
//! disclosing a projection or interpreting its persisted protocol content.
use super::Local;
use crate::call::{CallPort, RequestPlan};
use crate::log::{Batch, InputRef, LogPort, Origin, Original};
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
) -> Result<String> {
    Ok(digest(
        &serde_json::to_vec(&("turn.v3", tx, owner, revision, candidate, intent))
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
    t.view.used = used;
    if used > t.settings.as_ref().map_or(0, |s| s.allowance) {
        return Err(Error::Domain);
    }
    Ok(())
}

fn reconstruct(db: &Connection, p: &str, owner: &SourceId, boot: &str) -> Result<Turn> {
    let mut st = db.prepare_cached(
        "SELECT t.tx_seq,t.revision,t.candidate,t.proof,r.args,r.source_id,r.intent_digest,r.principal,
                e.author,o.digest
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
        if row.get::<_, String>(7)? != p
            || digest(&raw) != intent
            || proof(tx, &owner.0, revision, &candidate, &intent)? != row.get::<_, String>(3)?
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
            (Some(Origin::Turn(cmd)), Some(t)) if cmd.owner == *owner => {
                ledger(db, t, tx)?;
                let entry = cmd.op.entry();
                if row.get::<_, String>(8)? != entry.author.name()
                    || row.get::<_, String>(9)? != digest(entry.text.as_bytes())
                {
                    return Err(Error::Domain);
                }
                t.apply(&cmd.op).map_err(|_| Error::Domain)?;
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
            Some(Origin::Accept(_)) => {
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
            None | Some(Origin::Input | Origin::Call(_)) if owner.is_none() => {}
            _ => return Err(Error::Domain),
        }
    }
    Ok(())
}

impl TurnPort for Local {
    fn load_turn(&self, p: &Principal, owner: &SourceId) -> Result<Turn> {
        self.require(p, "owner")?;
        self.check_scope(p, owner, true, None)?;
        let t = reconstruct(&self.db, &p.0, owner, &self.boot)?;
        self.check_scope(p, &t.source, true, None)?;
        let mut stmt = self.db.prepare_cached(
            "SELECT source_id FROM receipts JOIN turn_events USING(tx_seq) WHERE owner=?1",
        )?;
        let mut rows = stmt.query([&owner.0])?;
        while let Some(row) = rows.next()? {
            self.check_dependencies(p, &SourceId(row.get(0)?))?;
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
            Some(Origin::Accept(source)) => {
                self.check_scope(&Principal(receipt.principal.clone()), &source, true, None)?;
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
            }
            Some(Origin::Turn(cmd)) if matches!(cmd.op, Op::Output(..)) => {
                receipt.result = Some(receipt.source_id.clone())
            }
            _ => {}
        }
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
        if pre_debit && turn.view.used >= settings.allowance {
            return Err(Error::NoProgress);
        }
        let expected = turn.plan(plan.input.clone(), plan.grant_rev)?;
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
        let (owner, revision, candidate) = match batch.origin() {
            Some(Origin::Accept(source)) => {
                self.check_scope(p, source, true, None)?;
                r.followups.push(r.source_id.clone());
                (r.source_id.clone(), 1, Some(random_id()))
            }
            Some(Origin::Turn(cmd)) => {
                let mut t = self.load_turn(p, &cmd.owner)?;
                let expected = match &cmd.op {
                    Op::Register(_, read) => {
                        if read.boot != self.boot || crate::call::now_ms()? >= read.deadline {
                            return Err(Error::NoProgress);
                        }
                        Some(&read.response_id)
                    }
                    Op::Close(_, response, _) => Some(response),
                    Op::Output(_, response, _) => {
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
        let binding = proof(r.tx_seq, &owner.0, revision, &candidate, &r.intent_digest)?;
        tx.execute(
            "INSERT INTO turn_events(tx_seq,owner,revision,candidate,proof) VALUES(?1,?2,?3,?4,?5)",
            params![r.tx_seq, owner.0, revision, candidate, binding],
        )?;
        if revision == 1 {
            crate::stage!("after_followup");
        }
        Ok(())
    }
}
