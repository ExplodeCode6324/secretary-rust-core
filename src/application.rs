use crate::domain::{self, ChangeSet, Object, Role};
use crate::types::*;
use std::cell::RefCell;

/// The port has no raw write primitive. Only a Log-approved ChangeSet can
/// reach the transaction installer. Reads return owned data, never live rows.
pub(crate) trait UnitOfWork {
    fn status(&self) -> Result<Status>;
    fn authenticate(&self, token: &str) -> Result<Principal>;
    fn set_read(&self, admin: &Principal, source: &SourceId, allow: bool) -> Result<u64>;
    fn authorize_append(&self, actor: &Principal) -> Result<()>;
    fn lookup(&self, actor: &Principal, key: &str) -> Result<Option<Receipt>>;
    fn publish(&self, object: &Object, data: &[u8]) -> Result<()>;
    fn commit(&self, actor: &Principal, key: &str, change: &ChangeSet) -> Result<Receipt>;
    fn read_object(
        &self,
        actor: &Principal,
        source: &SourceId,
        role: Role,
    ) -> Result<(Object, Vec<u8>)>;
}

pub struct Store {
    io: Box<dyn UnitOfWork>,
    // While a reconciliation is unproven, this process may only retry the
    // original lookup. The host owns outstanding requests across restarts.
    pending: RefCell<Option<(Principal, String, String)>>,
}

impl Store {
    pub(crate) fn new(io: impl UnitOfWork + 'static) -> Self {
        Self {
            io: Box::new(io),
            pending: RefCell::new(None),
        }
    }

    pub fn status(&self) -> Result<Status> {
        self.io.status()
    }

    pub fn authenticate(&self, token: &str) -> Result<Handle<'_>> {
        let actor = self.io.authenticate(token)?;
        Ok(Handle { store: self, actor })
    }

    fn require_ready(&self) -> Result<()> {
        if self.pending.borrow().is_some() {
            Err(Error::Unknown)
        } else {
            Ok(())
        }
    }
}

/// Bound to the authenticating store's lifetime. There is deliberately no
/// principal override in any command.
pub struct Handle<'a> {
    store: &'a Store,
    actor: Principal,
}

impl Handle<'_> {
    pub fn set_read(&self, source: &SourceId, allow: bool) -> Result<u64> {
        self.store.require_ready()?;
        self.store.io.set_read(&self.actor, source, allow)
    }

    pub fn append(&self, key: &str, text: &str, attachment: Option<&[u8]>) -> Result<Receipt> {
        self.store.require_ready()?;
        let io = self.store.io.as_ref();
        io.authorize_append(&self.actor)?;
        let change = domain::decide(key, text, attachment)?;
        // Avoid publishing or recreating any object on replay. The commit
        // path also checks the key in the same transaction as installation.
        if let Some(existing) = io.lookup(&self.actor, key)? {
            return domain::replay(existing, &change);
        }
        let parts = std::iter::once(text.as_bytes()).chain(attachment);
        for (object, bytes) in change.objects().zip(parts) {
            io.publish(object, bytes)?;
        }
        io.commit(&self.actor, key, &change)
    }

    pub fn receipt(&self, key: &str) -> Result<Option<Receipt>> {
        if key.is_empty() {
            return Err(Error::Invalid);
        }
        self.store.io.lookup(&self.actor, key)
    }

    /// Reconcile an interrupted append after reopening the original domain.
    /// Only this purely local operation has no additional external effects
    /// to check on a proven miss. Do not use this rule for external calls.
    pub fn recover(&self, key: &str, text: &str, attachment: Option<&[u8]>) -> Result<Recovery> {
        let change = domain::decide(key, text, attachment)?;
        self.store.io.authorize_append(&self.actor)?;
        let expected = (
            self.actor.clone(),
            key.to_owned(),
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
        let result = self.receipt(key);
        #[cfg(test)]
        let result = if crate::probe::lost() {
            Err(Error::Unknown)
        } else {
            result
        };
        match result {
            Err(Error::Unknown | Error::Storage | Error::Stopped | Error::Domain) => {
                self.store.pending.replace(Some(expected));
                crate::observe!("lookup_lost");
                Ok(Recovery::Unknown)
            }
            Err(other) => Err(other),
            Ok(Some(receipt)) => {
                self.store.pending.take();
                crate::observe!("committed");
                let receipt = domain::replay(receipt, &change)?;
                crate::observe!("reused");
                Ok(Recovery::Reused(receipt))
            }
            Ok(None) => {
                self.store.pending.take();
                crate::observe!("absent");
                crate::observe!("reenter");
                self.append(key, text, attachment).map(Recovery::Reentered)
            }
        }
    }

    pub fn read(&self, source: &SourceId, offset: usize, max_bytes: usize) -> Result<Page> {
        let (object, bytes) = self.store.io.read_object(&self.actor, source, Role::Text)?;
        domain::page(bytes, object.digest, offset, max_bytes)
    }

    pub fn attachment(&self, source: &SourceId) -> Result<Vec<u8>> {
        self.store
            .io
            .read_object(&self.actor, source, Role::Attachment)
            .map(|(_, bytes)| bytes)
    }
}
