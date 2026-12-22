//! SQLite installation and reads. Single-threaded by construction: a host
//! owns one connection and there is no SQL or CAS capability on a handle.
use crate::application::{Store, UnitOfWork};
use crate::domain::{self, ChangeSet, Object, Role};
use crate::files::Directory;
use crate::types::*;
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use std::cell::Cell;
use std::path::Path;

impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Error::Storage
    }
}

struct Local {
    // Drop in declaration order: close SQLite before releasing the OS lock.
    db: Connection,
    dir: Directory,
    identity: Identity,
    stopped: Cell<bool>,
}

fn settings(db: &Connection) -> Result<(bool, bool, i64, bool)> {
    let wal: String = db.pragma_query_value(None, "journal_mode", |r| r.get(0))?;
    let foreign_keys = db.pragma_query_value(None, "foreign_keys", |r| r.get(0))?;
    let sync = db.pragma_query_value(None, "synchronous", |r| r.get(0))?;
    let full = db.pragma_query_value(None, "fullfsync", |r| r.get(0))?;
    Ok((wal.eq_ignore_ascii_case("wal"), foreign_keys, sync, full))
}

fn connect(dir: &Directory, create: bool) -> Result<Connection> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let db = Connection::open_with_flags(dir.database(), flags)?;
    if create {
        db.pragma_update(None, "journal_mode", "WAL")?;
    }
    db.pragma_update(None, "foreign_keys", true)?;
    db.pragma_update(None, "synchronous", "FULL")?;
    db.pragma_update(None, "fullfsync", true)?;
    if settings(&db)? != (true, true, 2, true) {
        return Err(Error::Domain);
    }
    Ok(db)
}

pub(crate) fn create(path: &Path) -> Result<(Store, Credentials)> {
    let dir = Directory::acquire(path, true)?;
    let db = connect(&dir, true)?;
    let tx = Transaction::new_unchecked(&db, TransactionBehavior::Immediate)?;
    tx.execute_batch(include_str!("schema.sql"))?;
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
    dir.complete(&identity)?;
    let local = Local {
        db,
        dir,
        identity,
        stopped: Cell::new(false),
    };
    Ok((Store::new(local), credentials))
}

pub(crate) fn open(path: &Path) -> Result<Store> {
    let dir = Directory::acquire(path, false)?;
    let identity = dir.identity()?;
    let db = connect(&dir, false)?;
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version != 1 {
        return Err(Error::Domain);
    }
    let local = Local {
        db,
        dir,
        identity,
        stopped: Cell::new(false),
    };
    // Do not classify a missing receipt as a proven rollback in an
    // inconsistent domain. This slice installs one source and event per key.
    let status = local.status()?;
    if status.sources != status.events
        || status.events != status.event_head
        || status.receipts != status.tx_head
        || status.events != status.receipts
        || local.db.prepare("PRAGMA foreign_key_check")?.exists([])?
    {
        return Err(Error::Domain);
    }
    Ok(Store::new(local))
}

impl Local {
    fn check(&self) -> Result<()> {
        if self.stopped.get() {
            return Err(Error::Stopped);
        }
        self.dir
            .require_owned()
            .inspect_err(|_| self.stopped.set(true))?;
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
            self.stopped.set(true);
            return Err(Error::Domain);
        }
        Ok(())
    }

    fn require(&self, actor: &Principal, capability: &str) -> Result<()> {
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
        let result = work();
        if matches!(
            result,
            Err(Error::Unknown | Error::Storage | Error::Domain | Error::Stopped)
        ) {
            self.stopped.set(true);
        }
        result
    }

    fn install(
        &self,
        tx: &Transaction<'_>,
        actor: &Principal,
        key: &str,
        change: &ChangeSet,
    ) -> Result<Receipt> {
        let (tx_seq, event_seq, grant_revision): (u64, u64, u64) = tx.query_row(
            "UPDATE domain SET tx_head=tx_head+1, event_head=event_head+1
             WHERE singleton=1 AND tx_head<9223372036854775807 AND event_head<9223372036854775807
             RETURNING tx_head,event_head,grant_revision",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let source = SourceId(random_id());
        tx.execute(
            "INSERT INTO events(event_seq,tx_seq,stream,session_id,recorded_at,kind,correlation_id,source_id)
             SELECT ?1,?2,'Main',main_session,strftime('%Y-%m-%dT%H:%M:%fZ','now'),'Append',?3,?4
             FROM domain WHERE singleton=1",
            params![event_seq, tx_seq, random_id(), source.0],
        )?;
        tx.execute(
            "INSERT INTO sources(source_id,origin,actor,content_revision,visibility)
            VALUES(?1,?2,?3,1,'Available')",
            params![source.0, event_seq, actor.0],
        )?;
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
                key,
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
        self.lookup(actor, key)?.ok_or(Error::Storage)
    }
}

impl UnitOfWork for Local {
    fn status(&self) -> Result<Status> {
        self.check()?;
        let (wal, foreign_keys, synchronous, full_fsync) = settings(&self.db)?;
        Ok(self.db.query_row(
            "SELECT domain_id,restore_epoch,takeover_id,tx_head,event_head,grant_revision,
                (SELECT count(*) FROM events), (SELECT count(*) FROM sources),
                (SELECT count(*) FROM receipts), (SELECT count(*) FROM object_refs)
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
                    wal,
                    foreign_keys,
                    synchronous,
                    full_fsync,
                })
            },
        )?)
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

    fn set_read(&self, admin: &Principal, source: &SourceId, allow: bool) -> Result<u64> {
        self.require(admin, "manage_read")?;
        self.write(|| {
            let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
            self.require(admin, "manage_read")?;
            let revision: u64 = tx.query_row(
                "UPDATE domain SET grant_revision=grant_revision+1
                 WHERE singleton=1 AND grant_revision<9223372036854775807 RETURNING grant_revision",
                [],
                |r| r.get(0),
            )?;
            let changed = tx.execute(
                "UPDATE read_grants SET revision=?1,allowed=?2 WHERE source_id=?3",
                params![revision, allow, source.0],
            )?;
            if changed != 1 {
                return Err(Error::Denied);
            }
            tx.commit().map_err(|_| Error::Unknown)?;
            Ok(revision)
        })
    }

    fn authorize_append(&self, actor: &Principal) -> Result<()> {
        self.require(actor, "owner")
    }

    fn lookup(&self, actor: &Principal, key: &str) -> Result<Option<Receipt>> {
        self.require(actor, "owner")?;
        // No visibility filter on this lookup: an inaccessible hit must
        // never become an apparent miss and trigger an automatic retry.
        let hit = self.db.query_row(
            "SELECT tx_seq,event_seq,source_id,intent_digest,domain_id,restore_epoch,takeover_id,args
             FROM receipts WHERE principal=?1 AND command_id=?2",
            params![actor.0, key],
            |r| {
                let receipt = Receipt {
                    command_id: key.to_owned(),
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
        let Some((receipt, args)) = hit else {
            return Ok(None);
        };
        if receipt.domain_id != self.identity.domain_id
            || receipt.restore_epoch != self.identity.restore_epoch
            || receipt.takeover_id != self.identity.takeover_id
            || digest(&args) != receipt.intent_digest
        {
            return Err(Error::Domain);
        }
        self.visible(actor, &receipt.source_id)?;
        Ok(Some(receipt))
    }

    fn publish(&self, object: &Object, data: &[u8]) -> Result<()> {
        self.write(|| self.dir.publish(object, data))
    }

    fn commit(&self, actor: &Principal, key: &str, change: &ChangeSet) -> Result<Receipt> {
        self.write(|| {
            self.check()?;
            let tx = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
            if let Some(existing) = self.lookup(actor, key)? {
                return domain::replay(existing, change);
            }
            let receipt = self.install(&tx, actor, key, change)?;
            self.dir.require_owned()?;
            crate::observe!("before_commit");
            tx.commit().map_err(|_| Error::Unknown)?;
            crate::observe!("after_commit_before_receipt");
            Ok(receipt)
        })
    }

    fn read_object(
        &self,
        actor: &Principal,
        source: &SourceId,
        role: Role,
    ) -> Result<(Object, Vec<u8>)> {
        self.require(actor, "owner")?;
        let revision = self.visible(actor, source)?;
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
        // No SQLite snapshot survives the filesystem read.
        let bytes = self.dir.read(&object)?;
        self.require(actor, "owner")?;
        if self.visible(actor, source)? != revision {
            return Err(Error::Denied);
        }
        Ok((object, bytes))
    }
}
