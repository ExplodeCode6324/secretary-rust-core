//! Secretary's host-side entry points. A Store owns a local domain exclusively;
//! adapters can be given an authenticated handle but never its write connection.
mod application;
mod domain;
mod files;
mod sqlite;
mod types;

pub use application::{Handle, Store};
pub use types::{Credentials, Error, Page, Receipt, Recovery, SourceId, Status};

#[cfg(test)]
mod probe;
// Composition root. The application and domain never import the backend.
impl Store {
    /// Initialize a private local directory and issue credentials for the
    /// owner, independent grant administrator and unprivileged reader.
    pub fn create(path: &std::path::Path) -> types::Result<(Self, Credentials)> {
        crate::sqlite::create(path)
    }

    /// A missing database on restart is never interpreted as a new domain.
    pub fn open(path: &std::path::Path) -> types::Result<Self> {
        crate::sqlite::open(path)
    }
}

#[cfg(test)]
mod tests;

macro_rules! observe {
    ($stage:literal) => {
        #[cfg(test)]
        crate::probe::emit($stage)
    };
}
pub(crate) use observe;
