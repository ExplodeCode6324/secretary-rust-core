use crate::domain::{self, ChangeSet, Object, Role};
use crate::types::*;
use std::cell::RefCell;

/// The persistent revision type is a positive SQLite integer.
pub fn revision_next(rev: u64) -> Result<u64> {
    rev.checked_add(1)
        .filter(|v| i64::try_from(*v).is_ok())
        .ok_or(Error::Invalid)
}

/// The port has no raw write primitive. Only a Log-approved ChangeSet can
/// reach the transaction installer. Reads return owned data, never live rows.
pub(crate) trait UnitOfWork:
    crate::log::LogPort + crate::call::CallPort + crate::main_turn::TurnPort
{
    fn repair_call(
        &self,
        actor: &Principal,
        backup: &crate::Backup,
        expected: &crate::call::Snapshot,
    ) -> Result<()>;
    fn no_hold(&self) -> Result<()>;
    fn begin_recovery(&self, actor: &Principal, key: CommandId<'_>, intent: &str)
    -> Result<String>;
    fn hold(&self, binding: &str) -> Result<()>;
    fn release(&self, binding: &str) -> Result<()>;
    fn backup(&self, repository: &std::path::Path) -> Result<crate::Backup>;
    fn backup_object(
        &self,
        actor: &Principal,
        backup: &crate::Backup,
        source: &SourceId,
        role: Role,
        repair: bool,
    ) -> Result<Vec<u8>>;
    fn status(&self) -> Result<Status>;
    fn authenticate(&self, token: &str) -> Result<Principal>;
    fn set_read(
        &self,
        admin: &Principal,
        source: &SourceId,
        allow: bool,
        expected: Option<u64>,
    ) -> Result<u64>;
    fn authorize_append(&self, actor: &Principal) -> Result<()>;
    fn preflight(&self, actor: &Principal, key: CommandId<'_>) -> Result<Option<Receipt>>;
    fn lookup(&self, actor: &Principal, key: CommandId<'_>) -> Result<Option<Receipt>>;
    fn publish(&self, object: &Object, data: &[u8]) -> Result<()>;
    fn commit(&self, actor: &Principal, key: CommandId<'_>, change: &ChangeSet) -> Result<Receipt>;
    fn reader_health(&self) -> &std::sync::Arc<crate::diagnostics::ReaderHealth>;
    fn require_manager(&self, actor: &Principal) -> Result<()>;
    fn verified_page(&self, source: &SourceId, attachment: bool, nonempty: bool) -> Result<()>;
    fn read_object(
        &self,
        actor: &Principal,
        source: &SourceId,
        role: Role,
    ) -> Result<(Object, Vec<u8>)>;
}

pub struct Store {
    pub(crate) wal: RefCell<crate::log::WalMonitor>,
    pub(crate) trace: crate::trace::Trace,
    pub(crate) io: Box<dyn UnitOfWork>,
    // While a reconciliation is unproven, this process may only retry the
    // original lookup. A synced private hint also inhibits new work after
    // reopen. The host retains the request itself, including after a kill.
    pending: RefCell<Option<(Principal, String, String)>>,
}

impl Store {
    pub(crate) fn new(trace: crate::trace::Trace, io: impl UnitOfWork + 'static) -> Self {
        Self {
            wal: RefCell::default(),
            trace,
            io: Box::new(io),
            pending: RefCell::new(None),
        }
    }

    pub fn backup(&self, repository: &std::path::Path) -> Result<crate::Backup> {
        let _scope = self.trace.operation("backup", None, None);
        self.require_ready()?;
        self.io.backup(repository)
    }

    pub fn status(&self) -> Result<Status> {
        self.io.status()
    }

    pub fn authenticate(&self, token: &str) -> Result<Handle<'_>> {
        let actor = self.io.authenticate(token)?;
        Ok(Handle { store: self, actor })
    }

    pub(crate) fn require_ready(&self) -> Result<()> {
        if self.pending.borrow().is_some() {
            Err(Error::Unknown)
        } else {
            self.io.no_hold()
        }
    }
}

/// Bound to the authenticating store's lifetime. There is deliberately no
/// principal override in any command.
pub struct Handle<'a> {
    pub(crate) store: &'a Store,
    pub(crate) actor: Principal,
}

impl Handle<'_> {
    pub fn binding(&self) -> Result<Binding> {
        let status = self.store.status()?;
        Ok(Binding {
            principal: self.actor.0.clone(),
            domain_id: status.domain_id,
            restore_epoch: status.restore_epoch,
            takeover_id: status.takeover_id,
        })
    }
    pub fn append_bound(
        &self,
        binding: &Binding,
        key: &str,
        text: &str,
        attachment: Option<&[u8]>,
    ) -> Result<Receipt> {
        if binding != &self.binding()? {
            return Err(Error::Denied);
        }
        self.append(key, text, attachment)
    }

    pub fn read_backup(
        &self,
        backup: &crate::Backup,
        source: &SourceId,
        attachment: bool,
    ) -> Result<Vec<u8>> {
        let _scope = self
            .store
            .trace
            .operation("read_backup", None, Some(source));
        let role = if attachment {
            Role::Attachment
        } else {
            Role::Text
        };
        self.store
            .io
            .backup_object(&self.actor, backup, source, role, false)
    }
    pub fn repair(
        &self,
        backup: &crate::Backup,
        source: &SourceId,
        attachment: bool,
    ) -> Result<()> {
        let _scope = self.store.trace.operation("repair", None, Some(source));
        self.store.require_ready()?;
        let role = if attachment {
            Role::Attachment
        } else {
            Role::Text
        };
        self.store
            .io
            .backup_object(&self.actor, backup, source, role, true)
            .map(drop)
    }

    pub fn set_read(&self, source: &SourceId, allow: bool) -> Result<u64> {
        self.change_read(source, allow, None)
    }

    /// Compare the authorization revision from preparation against the
    /// current revision *inside* the installation transaction.
    pub fn set_read_if(
        &self,
        source: &SourceId,
        allow: bool,
        expected_revision: u64,
    ) -> Result<u64> {
        self.change_read(source, allow, Some(expected_revision))
    }

    fn change_read(&self, source: &SourceId, allow: bool, expected: Option<u64>) -> Result<u64> {
        let _scope = self.store.trace.operation("set_read", None, Some(source));
        // Revocation is protective even during a lost lookup. New grants
        // must wait; an unhealthy connection still rejects all writes.
        if allow {
            self.store.require_ready()?;
        }
        if expected.is_some() {
            crate::observe!("grant_prepared");
        }
        self.store.io.set_read(&self.actor, source, allow, expected)
    }

    pub fn append(&self, key: &str, text: &str, attachment: Option<&[u8]>) -> Result<Receipt> {
        let _scope = self.store.trace.operation("append", Some(key), None);
        self.store.require_ready()?;
        let io = self.store.io.as_ref();
        io.authorize_append(&self.actor)?;
        let key = CommandId::new(key)?;
        let change = domain::decide(text, attachment)?;
        self.install_append(key, text, attachment, &change)
    }

    pub(crate) fn append_prepared(
        &self,
        key: &str,
        text: &str,
        attachment: Option<&[u8]>,
        change: &ChangeSet,
    ) -> Result<Receipt> {
        let _scope = self.store.trace.operation("append", Some(key), None);
        self.store.require_ready()?;
        self.store.io.authorize_append(&self.actor)?;
        self.install_append(CommandId::new(key)?, text, attachment, change)
    }

    fn install_append(
        &self,
        key: CommandId<'_>,
        text: &str,
        attachment: Option<&[u8]>,
        change: &ChangeSet,
    ) -> Result<Receipt> {
        let io = self.store.io.as_ref();
        // Avoid publishing or recreating any object on replay. The commit
        // path also checks the key in the same transaction as installation.
        if let Some(existing) = io.preflight(&self.actor, key)? {
            return domain::replay(existing, change);
        }
        let parts = std::iter::once(text.as_bytes()).chain(attachment);
        for (object, bytes) in change.objects().zip(parts) {
            io.publish(object, bytes)?;
        }
        io.commit(&self.actor, key, change)
    }

    pub fn receipt(&self, key: &str) -> Result<Option<Receipt>> {
        let _scope = self.store.trace.operation("receipt", Some(key), None);
        let key = CommandId::new(key).inspect_err(|_| crate::trace::independent_receipt())?;
        let receipt = self.store.io.lookup(&self.actor, key)?;
        if receipt.is_none() {
            crate::trace::independent_receipt();
        }
        Ok(receipt)
    }

    /// Verify a saved append receipt against the original key after reconnect.
    /// Decoding a receipt alone neither proves commitment nor grants access.
    pub fn verify_receipt(&self, key: &str, saved: &Receipt) -> Result<()> {
        if self.receipt(key)?.as_ref() == Some(saved) {
            Ok(())
        } else {
            Err(Error::Conflict)
        }
    }

    /// Reconcile an interrupted append after reopening the original domain.
    /// Only this purely local operation has no additional external effects
    /// to check on a proven miss. Do not use this rule for external calls.
    pub fn recover(&self, key: &str, text: &str, attachment: Option<&[u8]>) -> Result<Recovery> {
        let _scope = self.store.trace.operation("recover", Some(key), None);
        let key = CommandId::new(key)?;
        let change = domain::decide(text, attachment)?;
        let io = self.store.io.as_ref();
        // Authentication is required, but a protective revocation must not
        // deadlock reconciliation. Any actual re-entry rechecks Main access.
        let binding = io.begin_recovery(&self.actor, key, change.intent())?;
        let expected = (
            self.actor.clone(),
            key.as_str().to_owned(),
            change.intent().to_owned(),
        );
        if self
            .store
            .pending
            .borrow()
            .as_ref()
            .is_some_and(|p| p != &expected)
        {
            return Err(Error::Unknown);
        }
        let result = self.receipt(key.as_str());
        #[cfg(test)]
        let result = if crate::probe::lost() {
            Err(Error::Unknown)
        } else {
            result
        };
        match result {
            Err(Error::Unknown | Error::Storage | Error::Stopped | Error::Domain) => {
                self.store.pending.replace(Some(expected));
                // If the device itself is unavailable the memory guard still
                // blocks this instance. A failed sync never becomes proof.
                let _ = io.hold(&binding);
                crate::observe!("lookup_lost");
                Ok(Recovery::Unknown)
            }
            Err(e @ (Error::Denied | Error::Withdrawn)) => {
                // The authenticated lookup checks the key before any content
                // grant. A restricted hit is conclusive but not disclosable.
                io.release(&binding)?;
                self.store.pending.take();
                Err(e)
            }
            Err(other) => Err(other),
            Ok(Some(receipt)) => {
                io.release(&binding)?;
                self.store.pending.take();
                crate::observe!("committed");
                let receipt = domain::replay(receipt, &change)?;
                crate::observe!("reused");
                Ok(Recovery::Reused(receipt))
            }
            Ok(None) => {
                io.release(&binding)?;
                self.store.pending.take();
                crate::observe!("absent");
                crate::observe!("reenter");
                self.append(key.as_str(), text, attachment)
                    .map(Recovery::Reentered)
            }
        }
    }

    pub fn read(&self, source: &SourceId, offset: usize, max_bytes: usize) -> Result<Page> {
        let _scope = self.store.trace.operation("read", None, Some(source));
        if max_bytes > crate::log::MAX_PAGE {
            return Err(Error::Invalid);
        }
        let (object, bytes) = self.store.io.read_object(&self.actor, source, Role::Text)?;
        let page = domain::page(bytes, object.digest, offset, max_bytes)?;
        self.store
            .io
            .verified_page(source, false, !page.bytes.is_empty())?;
        Ok(page)
    }

    /// A management query never reads the object or renews its health.
    pub fn object_health(
        &self,
        source: &SourceId,
        attachment: bool,
    ) -> Result<Option<crate::diagnostics::ObjectHealth>> {
        self.store.io.require_manager(&self.actor)?;
        self.store.io.reader_health().status(source, attachment)
    }

    pub fn attachment(&self, source: &SourceId) -> Result<Vec<u8>> {
        let _scope = self.store.trace.operation("attachment", None, Some(source));
        self.store
            .io
            .read_object(&self.actor, source, Role::Attachment)
            .map(|(_, bytes)| bytes)
    }
}
