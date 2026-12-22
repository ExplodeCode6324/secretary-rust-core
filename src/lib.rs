//! Secretary's host-side entry points. A Store owns a local domain exclusively;
//! adapters can be given an authenticated handle but never its write connection.
mod application;
mod backup;
pub mod diagnostics;
pub mod log;
mod marker;
pub mod queue;
pub mod trace;

pub use backup::{Backup, BackupObject, Collection, Manifest};
pub use marker::Inspection;
pub use types::Binding;
mod domain;
mod files;
mod sqlite;
mod types;

pub use application::{Handle, Store};
pub use types::{Credentials, Error, Page, Receipt, ReceiptOutcome, Recovery, SourceId, Status};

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
#[cfg(test)]
mod tests_backup;
#[cfg(test)]
mod tests_cas;
#[cfg(test)]
mod tests_damage;
#[cfg(test)]
mod tests_diag;
#[cfg(test)]
mod tests_field_a;
#[cfg(test)]
mod tests_field_b;
#[cfg(test)]
mod tests_field_c;
#[cfg(test)]
mod tests_field_d;
#[cfg(test)]
mod tests_lockloss;
#[cfg(test)]
mod tests_log;
#[cfg(test)]
mod tests_pages;
#[cfg(test)]
mod tests_pressure;
#[cfg(test)]
mod tests_queue;
#[cfg(test)]
mod tests_rotation;
#[cfg(test)]
mod tests_static;
#[cfg(test)]
mod tests_store;
#[cfg(test)]
mod tests_trace;
#[cfg(test)]
mod tests_withdraw;

macro_rules! observe {
    ($stage:literal) => {
        #[cfg(test)]
        crate::probe::emit($stage);
        crate::trace::record($stage);
    };
}
pub(crate) use observe;

// Keep injected failure branches out of release builds. Production tracing
// observes the actual stage rather than re-running the guard.
macro_rules! stage {
    ($stage:literal) => {{
        crate::observe!($stage);
        #[cfg(test)]
        crate::probe::inject($stage)?;
    }};
}
pub(crate) use stage;

macro_rules! boundary {
    ($stage:literal,$key:expr) => {{
        crate::observe!($stage);
        #[cfg(test)]
        crate::probe::boundary($stage, $key);
    }};
}
pub(crate) use boundary;
