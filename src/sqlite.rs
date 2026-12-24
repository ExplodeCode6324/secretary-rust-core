//! SQLite installation and reads. Single-threaded by construction: a host
//! owns one connection and there is no SQL or CAS capability on a handle.
mod call;
mod turn;
pub(crate) use turn::verify_turns;
#[path = "log_sql.rs"]
mod log_sql;
use crate::application::{Store, UnitOfWork};
use crate::diagnostics::{Category, ReaderHealth};
use crate::domain::{self, ChangeSet, Object, Role};
use crate::files::Directory;
use crate::types::*;
pub(crate) use call::verify_calls;
pub(crate) use log_sql::verify_input;
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use std::cell::Cell;
use std::path::Path;
use std::sync::Arc;

impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Error::Storage
    }
}

pub(crate) fn verify_withdrawals(db: &Connection) -> Result<()> {
    Local::check_withdrawals(db)
}

struct Local {
    // Drop in declaration order: close SQLite before releasing the OS lock.
    db: Connection,
    dir: Directory,
    identity: Identity,
    boot: String,
    stopped: Cell<bool>,
    readers: Arc<ReaderHealth>,
}

fn settings(db: &Connection) -> Result<(bool, bool, i64, bool)> {
    let wal: String = db.pragma_query_value(None, "journal_mode", |r| r.get(0))?;
    let foreign_keys = db.pragma_query_value(None, "foreign_keys", |r| r.get(0))?;
    let sync = db.pragma_query_value(None, "synchronous", |r| r.get(0))?;
    let full = db.pragma_query_value(None, "fullfsync", |r| r.get(0))?;
    Ok((wal.eq_ignore_ascii_case("wal"), foreign_keys, sync, full))
}

pub(crate) fn connect(dir: &Directory, create: bool) -> Result<Connection> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    if !create {
        dir.validate_database()?;
    }
    let db = Connection::open_with_flags(dir.database(), flags)?;
    dir.bind_database()?;
    db.pragma_update(None, "trusted_schema", false)?;
    if create {
        db.pragma_update(None, "journal_mode", "WAL")?;
    }
    db.pragma_update(None, "foreign_keys", true)?;
    db.pragma_update(None, "synchronous", "FULL")?;
    db.pragma_update(None, "fullfsync", true)?;
    crate::stage!("wal_unavailable");
    crate::stage!("foreign_keys_unavailable");
    crate::stage!("full_sync_unavailable");
    if settings(&db)? != (true, true, 2, true) {
        return Err(Error::Domain);
    }
    Ok(db)
}

pub(crate) fn create(path: &Path) -> Result<(Store, Credentials)> {
    #[cfg(test)]
    let omit_grants = crate::probe::inject("omit_stream_grants").is_err();
    let dir = Directory::acquire(path, true)?;
    let db = connect(&dir, true)?;
    let tx = Transaction::new_unchecked(&db, TransactionBehavior::Immediate)?;
    let schema = include_str!("schema.sql");
    // Simulate an incomplete installation only in the initial transaction of
    // an empty test domain. Neither SQL nor a table name comes from the caller.
    #[cfg(test)]
    let schema = if omit_grants {
        let (prefix, definition) = schema
            .split_once("CREATE TABLE stream_grants (")
            .ok_or(Error::Domain)?;
        let (_, suffix) = definition.split_once(") STRICT;").ok_or(Error::Domain)?;
        tx.execute_batch(prefix)?;
        suffix
    } else {
        schema
    };
    #[cfg(test)]
    let schema = if crate::probe::inject("omit_call_tables").is_err() {
        schema
            .split_once("CREATE TABLE call_receipts (")
            .ok_or(Error::Domain)?
            .0
    } else {
        schema
    };
    tx.execute_batch(schema)?;
    let identity = Identity {
        domain_id: random_id(),
        restore_epoch: 0,
        takeover_id: random_id(),
    };
    tx.execute(
        "INSERT INTO domain(singleton,domain_id,restore_epoch,takeover_id,profile,main_session)
         VALUES(1,?1,?2,?3,'normal',?4)",
        params![
            identity.domain_id,
            identity.restore_epoch,
            identity.takeover_id,
            random_id()
        ],
    )?;
    let credentials = Credentials {
        p: random_id(),
        g: random_id(),
        q: random_id(),
    };
    for (token, capability) in [
        (&credentials.p, "owner"),
        (&credentials.g, "manage_read"),
        (&credentials.q, "none"),
    ] {
        tx.execute(
            "INSERT INTO principals(principal,domain_id,credential_hash,capability) VALUES(?1,?2,?3,?4)",
            params![random_id(), identity.domain_id, digest(token.as_bytes()), capability],
        )?;
    }
    tx.commit()?;
    crate::stage!("after_create_commit");
    dir.complete(&identity)?;
    let local = Local {
        readers: Arc::new(ReaderHealth::open(&dir.root, &identity)),
        db,
        dir,
        identity,
        boot: random_id(),
        stopped: Cell::new(false),
    };
    Ok((
        Store::new(crate::trace::Trace::open(path, &local.identity), local),
        credentials,
    ))
}

pub(crate) fn open(path: &Path) -> Result<Store> {
    let dir = Directory::acquire(path, false)?;
    let identity = dir.identity()?;
    let db = connect(&dir, false)?;
    crate::backup::validate(&db, &identity)?;
    let local = Local {
        readers: Arc::new(ReaderHealth::open(&dir.root, &identity)),
        db,
        dir,
        identity,
        boot: random_id(),
        stopped: Cell::new(false),
    };
    local.check()?;
    Ok(Store::new(
        crate::trace::Trace::open(path, &local.identity),
        local,
    ))
}

impl Local {
    // Only report real reads of declared, authorized objects. In particular
    // an omitted optional attachment is not a missing physical file.
    fn read_declared(&self, source: &SourceId, object: &Object) -> Result<Vec<u8>> {
        self.dir.read(object).inspect_err(|e| {
            if matches!(e, Error::MissingObject | Error::CorruptObject) {
                let attachment = matches!(object.role, Role::Attachment);
                let key = ReaderHealth::key(source, attachment);
                let epoch = self
                    .readers
                    .lock()
                    .failed(&key, attachment, *e, self.readers.now());
                self.record_reader(key, Category::Failure, epoch);
            }
        })
    }

    fn record_reader(&self, key: String, category: Category, epoch: u64) {
        let pending = self.readers.lock().pending();
        // No file I/O under the control lock. Failure to persist the alert
        // must not erase the first CAS error or imply that recovery succeeded.
        self.readers.notify(&key, category, epoch);
        let durable = self.dir.require_owned().is_ok()
            && pending.save(&self.dir.root.join("reader.health")).is_ok();
        self.readers.lock().durable = durable;
    }

    fn recovery_binding(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        intent: &str,
    ) -> Result<String> {
        let data = serde_json::to_vec(&(1, &self.identity, &actor.0, key, intent))
            .map_err(|_| Error::Domain)?;
        Ok(digest(&data))
    }

    fn new_source_id(&self) -> Result<SourceId> {
        let source = SourceId(random_id());
        #[cfg(test)]
        let source = crate::probe::take_source().unwrap_or(source);
        if self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sources WHERE source_id=?1)",
            [&source.0],
            |r| r.get(0),
        )? {
            return Err(Error::Conflict);
        }
        Ok(source)
    }

    fn reference(&self, source: &SourceId, role: Role) -> Result<Object> {
        let object = self
            .db
            .query_row(
                "SELECT digest,length FROM object_refs
             WHERE source_id=?1 AND role=?2 AND format=?3 AND version=1",
                params![source.0, role.name(), role.format()],
                |r| {
                    Ok(Object {
                        role,
                        digest: r.get(0)?,
                        length: r.get(1)?,
                        format: role.format(),
                        version: 1,
                    })
                },
            )
            .optional()?
            .ok_or(Error::MissingObject)?;
        Ok(object)
    }
    fn retire(&self) {
        if !self.stopped.replace(true) {
            crate::diagnostics::alert(
                b"storage: connection retired; check original key on reopen\n",
            );
        }
    }

    fn check(&self) -> Result<()> {
        if self.stopped.get() {
            return Err(Error::Stopped);
        }
        self.dir.require_owned().inspect_err(|_| self.retire())?;
        let matches: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM domain WHERE singleton=1 AND domain_id=?1
              AND restore_epoch=?2 AND takeover_id=?3 AND profile='normal')",
            params![
                self.identity.domain_id,
                self.identity.restore_epoch,
                self.identity.takeover_id
            ],
            |r| r.get(0),
        )?;
        if !matches {
            self.retire();
            return Err(Error::Domain);
        }
        Ok(())
    }

    fn require(&self, actor: &Principal, capability: &str) -> Result<()> {
        crate::trace::actor(&actor.0);
        self.check()?;
        let allowed: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM principals
                WHERE principal=?1 AND domain_id=?2 AND capability=?3)",
            params![actor.0, self.identity.domain_id, capability],
            |r| r.get(0),
        )?;
        if !allowed {
            crate::observe!("denied");
            return Err(Error::Denied);
        }
        Ok(())
    }

    fn visible(&self, actor: &Principal, source: &SourceId) -> Result<u64> {
        self.check_dependencies(actor, source)?;
        let revision: Option<u64> = self
            .db
            .query_row(
                "SELECT g.revision FROM read_grants g JOIN sources s USING(source_id)
             WHERE g.source_id=?1 AND g.principal=?2 AND g.allowed=1
             AND s.actor=g.principal AND s.visibility='Available'",
                params![source.0, actor.0],
                |r| r.get(0),
            )
            .optional()?;
        match revision {
            Some(revision) => {
                crate::trace::observed_revision(revision);
                crate::observe!("visible");
                Ok(revision)
            }
            None => {
                crate::observe!("denied");
                Err(Error::Denied)
            }
        }
    }

    // Any failed durable write retires the connection. COMMIT failure is
    // ambiguous, so subsequent queries must use a newly opened store.
    fn write<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        let result = work().inspect_err(crate::trace::failure);
        if matches!(
            result,
            Err(Error::Unknown | Error::Storage | Error::Domain | Error::Stopped)
        ) {
            self.retire();
        }
        result
    }

    fn install(
        &self,
        tx: &Transaction<'_>,
        actor: &Principal,
        key: CommandId<'_>,
        change: &ChangeSet,
    ) -> Result<Receipt> {
        crate::stage!("db_write_failed");
        let (tx_seq, event_seq, grant_revision): (u64, u64, u64) = tx.query_row(
            "UPDATE domain SET tx_head=tx_head+1, event_head=event_head+1
             WHERE singleton=1 AND tx_head<9223372036854775807 AND event_head<9223372036854775807
             RETURNING tx_head,event_head,grant_revision",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        crate::stage!("after_row");
        let source = self.new_source_id()?;
        crate::stage!("log_append_failed");
        tx.execute(
            "INSERT INTO events(event_seq,tx_seq,stream,session_id,recorded_at,kind,correlation_id,source_id)
             SELECT ?1,?2,'Main',main_session,strftime('%Y-%m-%dT%H:%M:%fZ','now'),'Append',?3,?4
             FROM domain WHERE singleton=1",
            params![event_seq, tx_seq, CorrelationId::generated().as_str(), source.0],
        )?;
        crate::stage!("after_event");
        tx.execute(
            "INSERT INTO sources(source_id,origin,actor,content_revision,visibility)
            VALUES(?1,?2,?3,1,'Available')",
            params![source.0, event_seq, actor.0],
        )?;
        crate::stage!("after_business_key");
        for object in change.objects() {
            tx.execute(
                "INSERT INTO object_refs(source_id,role,digest,length,format,version)
                VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    source.0,
                    object.role.name(),
                    object.digest,
                    object.length,
                    object.format,
                    object.version
                ],
            )?;
        }
        crate::stage!("after_edge");
        tx.execute(
            "INSERT INTO read_grants(source_id,principal,revision,allowed)
            VALUES(?1,?2,?3,1)",
            params![source.0, actor.0, grant_revision],
        )?;
        tx.execute(
            "INSERT INTO receipts(principal,command_id,domain_id,restore_epoch,takeover_id,
                op,args,intent_digest,tx_seq,event_seq,source_id,outcome)
             VALUES(?1,?2,?3,?4,?5,'log.append',?6,?7,?8,?9,?10,'Committed')",
            params![
                actor.0,
                key.as_str(),
                self.identity.domain_id,
                self.identity.restore_epoch,
                self.identity.takeover_id,
                change.canonical(),
                change.intent(),
                tx_seq,
                event_seq,
                source.0
            ],
        )?;
        crate::stage!("after_receipt_write");
        Ok(Receipt {
            subjects: vec![source.clone()],
            followups: vec![],
            result: None,
            outcome: ReceiptOutcome::Committed,
            command_id: key.as_str().to_owned(),
            principal: actor.0.clone(),
            tx_seq,
            event_seq,
            source_id: source,
            intent_digest: change.intent().into(),
            domain_id: self.identity.domain_id.clone(),
            restore_epoch: self.identity.restore_epoch,
            takeover_id: self.identity.takeover_id.clone(),
        })
    }
}

impl UnitOfWork for Local {
    fn no_hold(&self) -> Result<()> {
        self.dir.no_hold()
    }
    fn begin_recovery(
        &self,
        actor: &Principal,
        key: CommandId<'_>,
        intent: &str,
    ) -> Result<String> {
        self.require(actor, "owner")?;
        let binding = self.recovery_binding(actor, key, intent)?;
        if self.dir.held()?.is_some_and(|held| held != binding) {
            return Err(Error::Unknown);
        }
        Ok(binding)
    }
    fn hold(&self, binding: &str) -> Result<()> {
        self.dir.hold(binding)
    }
    fn release(&self, binding: &str) -> Result<()> {
        self.dir.release(binding)
    }

    fn backup(&self, repository: &Path) -> Result<crate::Backup> {
        self.check()?;
        crate::backup::capture(&self.dir, repository)
    }

    fn repair_call(
        &self,
        actor: &Principal,
        backup: &crate::Backup,
        expected: &crate::call::Snapshot,
    ) -> Result<()> {
        use crate::call::CallPort;
        let authorize = || {
            self.check()?;
            self.dir.no_hold()?;
            if self.call_snapshot(actor, &expected.slot)?.as_ref() != Some(expected) {
                return Err(Error::Conflict);
            }
            Ok(())
        };
        authorize()?;
        let repair = backup.call_repair(&self.dir, &self.db, &self.status()?, &expected.slot)?;
        self.write(|| repair.restore(&self.dir, authorize))?;
        for source in repair.sources() {
            let key = ReaderHealth::key(source, false);
            self.readers.lock().repaired(&key, self.readers.now());
        }
        Ok(())
    }

    fn backup_object(
        &self,
        actor: &Principal,
        backup: &crate::Backup,
        source: &SourceId,
        role: Role,
        repair: bool,
    ) -> Result<Vec<u8>> {
        self.require(actor, "owner")?;
        crate::trace::dependency(source, 1);
        let rev = self.visible(actor, source)?;
        let object = self.reference(source, role)?;
        let live = self.status()?;
        let bytes = backup.verified_bytes(&live, source, &object)?;
        if !repair {
            self.verify_upstream_bytes(source)?;
        }
        self.require(actor, "owner")?;
        if self.visible(actor, source)? != rev {
            return Err(Error::Denied);
        }
        if !repair {
            return Ok(bytes);
        }
        match self.dir.read(&object) {
            Ok(_) => (),
            Err(Error::MissingObject) => self.publish(&object, &bytes)?,
            Err(Error::CorruptObject) => {
                self.dir.quarantine_corrupt(&object)?;
                self.publish(&object, &bytes)?;
            }
            Err(e) => return Err(e),
        }
        let (_, bytes) = self.read_object(actor, source, role)?;
        let key = ReaderHealth::key(source, matches!(role, Role::Attachment));
        self.readers.lock().repaired(&key, self.readers.now());
        Ok(bytes)
    }

    fn status(&self) -> Result<Status> {
        self.check()?;
        counters(&self.db)
    }

    fn authenticate(&self, token: &str) -> Result<Principal> {
        self.check()?;
        self.db
            .query_row(
                "SELECT principal FROM principals WHERE credential_hash=?1 AND domain_id=?2",
                params![digest(token.as_bytes()), self.identity.domain_id],
                |r| Ok(Principal(r.get(0)?)),
            )
            .optional()?
            .ok_or(Error::Denied)
    }

    fn set_read(
        &self,
        admin: &Principal,
        source: &SourceId,
        allow: bool,
        expected: Option<u64>,
    ) -> Result<u64> {
        self.require(admin, "manage_read")?;
        self.write(|| {
            let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
            self.require(admin, "manage_read")?;
            if allow && tx.query_row("SELECT EXISTS(SELECT 1 FROM sources WHERE source_id=?1 AND visibility='Withdrawn')",[&source.0],|r|r.get(0))? {
                return Err(Error::Withdrawn);
            }
            let current: u64 = tx.query_row(
                "SELECT grant_revision FROM domain WHERE singleton=1",
                [],
                |r| r.get(0),
            )?;
            if expected.is_some_and(|revision| revision!=current) {
                return Err(Error::Conflict);
            }
            let revision=crate::application::revision_next(current)?;
            tx.execute("UPDATE domain SET grant_revision=?1 WHERE singleton=1",[revision])?;
            let changed = tx.execute(
                "UPDATE read_grants SET revision=?1,allowed=?2 WHERE source_id=?3",
                params![revision, allow, source.0],
            )?;
            if changed != 1 {
                return Err(Error::Denied);
            }
            self.dir.require_owned()?;
            tx.commit().map_err(|_| Error::Unknown)?;
            self.dir.require_owned().map_err(|_| Error::Unknown)?;
            Ok(revision)
        })
    }

    fn authorize_append(&self, actor: &Principal) -> Result<()> {
        self.require(actor, "owner")?;
        if !self.granted_stream(&crate::log::Stream::Main)? {
            crate::observe!("denied");
            return Err(Error::Denied);
        }
        Ok(())
    }

    fn preflight(&self, actor: &Principal, key: CommandId<'_>) -> Result<Option<Receipt>> {
        self.write(|| {
            self.check()?;
            // Replays need the same serialization point as installations.
            // Release it before any file work. On a miss commit() checks
            // the key again in the installation transaction.
            let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
            let hit = self.lookup(actor, key)?;
            tx.rollback()?;
            Ok(hit)
        })
    }

    fn lookup(&self, actor: &Principal, key: CommandId<'_>) -> Result<Option<Receipt>> {
        self.require(actor, "owner")?;
        if self.call_key_used(actor, key)? {
            return Err(Error::Conflict);
        }
        // No visibility filter on this lookup: an inaccessible hit must
        // never become an apparent miss and trigger an automatic retry.
        let hit = self.db.query_row(
            "SELECT tx_seq,event_seq,source_id,intent_digest,domain_id,restore_epoch,takeover_id,args
             FROM receipts WHERE principal=?1 AND command_id=?2",
            params![actor.0, key.as_str()],
            |r| {
                let receipt = Receipt {
                    subjects: Vec::new(),
                    followups: vec![],
                    result: None,
                    outcome: ReceiptOutcome::Committed,
                    command_id: key.as_str().to_owned(),
                    principal: actor.0.clone(),
                    tx_seq: r.get(0)?,
                    event_seq: r.get(1)?,
                    source_id: SourceId(r.get(2)?),
                    intent_digest: r.get(3)?,
                    domain_id: r.get(4)?,
                    restore_epoch: r.get(5)?,
                    takeover_id: r.get(6)?,
                };
                Ok((receipt, r.get::<_, Vec<u8>>(7)?))
            },
        ).optional()?;
        let Some((mut receipt, args)) = hit else {
            return Ok(None);
        };
        if receipt.domain_id != self.identity.domain_id
            || receipt.restore_epoch != self.identity.restore_epoch
            || receipt.takeover_id != self.identity.takeover_id
            || digest(&args) != receipt.intent_digest
        {
            return Err(Error::Domain);
        }
        crate::trace::dependency(&receipt.source_id, 1);
        if self.withdrawn(actor, &receipt.source_id)? {
            return Err(Error::Withdrawn);
        }
        self.visible(actor, &receipt.source_id)?;
        receipt.subjects = self.authorize_transaction(actor, receipt.tx_seq)?;
        if receipt.subjects.first() != Some(&receipt.source_id) {
            return Err(Error::Domain);
        }
        self.receipt_locators(&mut receipt, &args)?;
        crate::trace::resolved(&receipt);
        Ok(Some(receipt))
    }

    fn publish(&self, object: &Object, data: &[u8]) -> Result<()> {
        self.write(|| self.dir.publish(object, data))
    }

    fn commit(&self, actor: &Principal, key: CommandId<'_>, change: &ChangeSet) -> Result<Receipt> {
        self.write(|| {
            self.check()?;
            // The prepared closure must still match in full. No CAS I/O
            // takes place under SQLite's writer transaction.
            for object in change.objects() {
                self.dir.read(object)?;
            }
            let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
            if let Some(existing) = self.lookup(actor, key)? {
                return domain::replay(existing, change);
            }
            self.authorize_append(actor)?;
            let receipt = self.install(&tx, actor, key, change)?;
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
        .inspect_err(|e| {
            // Outside the retired installation transaction. A dead device or
            // lost lock cannot be assumed to retain the hint; callers keep
            // the request until a successful original-key reconciliation.
            if *e == Error::Unknown
                && let Ok(binding) = self.recovery_binding(actor, key, change.intent())
            {
                let _ = self.dir.hold(&binding);
            }
        })
    }

    fn reader_health(&self) -> &Arc<ReaderHealth> {
        &self.readers
    }

    fn require_manager(&self, actor: &Principal) -> Result<()> {
        self.require(actor, "manage_read")
    }

    fn verified_page(&self, source: &SourceId, attachment: bool, nonempty: bool) -> Result<()> {
        let key = ReaderHealth::key(source, attachment);
        let transition = self
            .readers
            .lock()
            .read(&key, nonempty, self.readers.now())?;
        if let Some(epoch) = transition {
            self.record_reader(key, Category::Recovery, epoch);
        }
        Ok(())
    }

    fn read_object(
        &self,
        actor: &Principal,
        source: &SourceId,
        role: Role,
    ) -> Result<(Object, Vec<u8>)> {
        self.require(actor, "owner")
            .inspect_err(crate::trace::read_failure)?;
        crate::trace::dependency(source, 1);
        let revision = self
            .visible(actor, source)
            .inspect_err(crate::trace::read_failure)?;
        let object = self.reference(source, role)?;
        // No SQLite snapshot survives the filesystem read.
        crate::stage!("before_cas_read");
        let bytes = self.read_declared(source, &object)?;
        crate::stage!("after_cas_read");
        self.verify_upstream_bytes(source)?;
        self.require(actor, "owner")
            .inspect_err(crate::trace::read_failure)?;
        crate::trace::expected_revision(revision);
        if self
            .visible(actor, source)
            .inspect_err(crate::trace::read_failure)?
            != revision
        {
            crate::observe!("revision_changed");
            return Err(Error::Denied);
        }
        crate::observe!("revision_verified");
        Ok((object, bytes))
    }
}

fn counters(db: &Connection) -> Result<Status> {
    let (wal, foreign_keys, synchronous, full_fsync) = settings(db)?;
    Ok(db.query_row(
            "SELECT domain_id,restore_epoch,takeover_id,tx_head,event_head,grant_revision,
                (SELECT count(*) FROM events), (SELECT count(*) FROM sources),
                (SELECT count(*) FROM receipts)+(SELECT count(*) FROM withdraw_receipts)+(SELECT count(*) FROM call_receipts),
                (SELECT count(*) FROM object_refs)+(SELECT count(*) FROM call_refs),visibility_epoch
             FROM domain WHERE singleton=1",
            [],
            |r| {
                Ok(Status {
                    domain_id: r.get(0)?,
                    restore_epoch: r.get(1)?,
                    takeover_id: r.get(2)?,
                    tx_head: r.get(3)?,
                    event_head: r.get(4)?,
                    grant_revision: r.get(5)?,
                    events: r.get(6)?,
                    sources: r.get(7)?,
                    receipts: r.get(8)?,
                    references: r.get(9)?,
                    visibility_epoch: r.get(10)?,
                    wal,
                    foreign_keys,
                    synchronous,
                    full_fsync,
                })
            },
        )?)
}

impl Store {
    /// Host diagnostics only. This short independent read sees whole committed
    /// transactions, even when the writer is paused before COMMIT. Settings
    /// describe this read-only connection. No data, authority or CAS pins
    /// escape it, and these counts never prove a command's outcome.
    pub fn snapshot(path: &Path) -> Result<Status> {
        let (db, expected) = diagnostic_connection(path)?;
        let reader = crate::log::observe_reader(&expected.domain_id);
        let tx = db.unchecked_transaction()?;
        let result = counters(&tx)?;
        crate::stage!("snapshot_read");
        tx.rollback()?;
        drop(reader);
        if !result.wal
            || result.domain_id != expected.domain_id
            || result.restore_epoch != expected.restore_epoch
            || result.takeover_id != expected.takeover_id
        {
            return Err(Error::Domain);
        }
        Ok(result)
    }
}

fn diagnostic_connection(path: &Path) -> Result<(Connection, Identity)> {
    crate::files::require_local(path)?;
    crate::files::directory(path)?;
    let root = path.canonicalize()?;
    let expected = crate::marker::identity(&root)?;
    let path = root.join("core.sqlite3");
    Directory::validate_path(&root)?;
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.pragma_update(None, "trusted_schema", false)?;
    db.pragma_update(None, "query_only", true)?;
    db.pragma_update(None, "foreign_keys", true)?;
    db.pragma_update(None, "synchronous", "FULL")?;
    db.pragma_update(None, "fullfsync", true)?;
    Ok((db, expected))
}

impl Store {
    // The management role is immutable for this domain incarnation. Capture only
    // its fingerprint while the writer lease is held. Management cannot fetch
    // source content, command keys or raw diagnostic strings.
    pub(crate) fn diagnostic_role(path: &Path, identity: &Identity) -> Result<String> {
        let (db, named) = diagnostic_connection(path)?;
        if named != *identity {
            return Err(Error::Domain);
        }
        Ok(db.query_row("SELECT min(credential_hash) FROM principals WHERE domain_id=?1 AND capability='manage_read' HAVING COUNT(*)=1",[&identity.domain_id],|r|r.get(0))?)
    }

    // Only a simple, standalone Main append is resolved here. A batch or
    // dependency-bearing receipt requires the full authenticated replay path.
    // A denied hit must never look like absence.
    pub(crate) fn committed(
        path: &Path,
        identity: &Identity,
        credential_hash: &str,
        key: CommandId<'_>,
    ) -> Result<bool> {
        let (db, named) = diagnostic_connection(path)?;
        if named != *identity {
            return Err(Error::Domain);
        }
        let _reader = crate::log::observe_reader(&identity.domain_id);
        let tx = db.unchecked_transaction()?;
        let owner:String=tx.query_row(
        "SELECT p.principal FROM principals p JOIN domain d USING(domain_id)
        WHERE p.credential_hash=?1 AND p.capability='owner' AND d.domain_id=?2 AND d.restore_epoch=?3 AND d.takeover_id=?4",
        params![credential_hash,identity.domain_id,identity.restore_epoch,identity.takeover_id],|r|r.get(0)
    ).optional()?.ok_or(Error::Denied)?;
        if tx
            .prepare("SELECT 1 FROM call_receipts WHERE principal=?1 AND command_id=?2")?
            .exists(params![owner, key.as_str()])?
        {
            return Err(Error::Conflict);
        }
        let hit=tx.query_row(
        "SELECT coalesce(r.domain_id=?3 AND r.restore_epoch=?4 AND r.takeover_id=?5
            AND r.outcome='Committed' AND e.kind='Append' AND e.stream='Main'
            AND s.actor=?1 AND s.visibility='Available' AND g.principal=?1 AND g.allowed=1
            AND NOT EXISTS(SELECT 1 FROM stream_grants WHERE scope=?6 AND allowed=0)
            AND NOT EXISTS(SELECT 1 FROM source_dependencies WHERE source_id=r.source_id)
            AND NOT EXISTS(SELECT 1 FROM events WHERE tx_seq=r.tx_seq AND event_seq!=r.event_seq),0),
            r.intent_digest,r.args
          FROM receipts r LEFT JOIN sources s USING(source_id)
          LEFT JOIN read_grants g USING(source_id)
          LEFT JOIN events e USING(source_id,tx_seq,event_seq)
          WHERE r.principal=?1 AND r.command_id=?2",
        params![owner,key.as_str(),identity.domain_id,identity.restore_epoch,identity.takeover_id,serde_json::to_string(&crate::log::Stream::Main).map_err(|_|Error::Domain)?],
        |row|Ok((row.get::<_,bool>(0)?,row.get::<_,String>(1)?,row.get::<_,Vec<u8>>(2)?))
    ).optional()?;
        tx.rollback()?;
        if crate::marker::identity(path)? != *identity {
            return Err(Error::Domain);
        }
        match hit {
            None => Ok(false),
            Some((false, _, _)) => Err(Error::Denied),
            Some((true, expected, args)) if digest(&args) == expected => Ok(true),
            _ => Err(Error::Domain),
        }
    }
}
