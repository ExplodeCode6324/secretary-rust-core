//! Secretary's host-side entry points. A Store owns a local domain exclusively;
//! adapters can be given an authenticated handle but never its write connection.
pub mod action;
mod application;
mod backup;
pub mod call;
pub mod context;
pub mod diagnostics;
pub mod log;
#[path = "session.rs"]
pub mod main;
mod main_turn;
mod marker;
pub mod notification;
pub mod observation;
pub mod queue;
pub mod runtime;
pub mod settings;
pub mod trace;
pub mod work;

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
#[path = "../tests/unit/probe.rs"]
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
#[path = "../tests/unit/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "../tests/unit/tests_backup.rs"]
mod tests_backup;
#[cfg(test)]
#[path = "../tests/unit/tests_call.rs"]
mod tests_call;
#[cfg(test)]
#[path = "../tests/unit/tests_call_backup.rs"]
mod tests_call_backup;
#[cfg(test)]
#[path = "../tests/unit/tests_call_budget.rs"]
mod tests_call_budget;
#[cfg(test)]
#[path = "../tests/unit/tests_call_catalog.rs"]
mod tests_call_catalog;
#[cfg(test)]
#[path = "../tests/unit/tests_call_live.rs"]
mod tests_call_live;
#[cfg(test)]
#[path = "../tests/unit/tests_call_output.rs"]
mod tests_call_output;
#[cfg(test)]
#[path = "../tests/unit/tests_call_stream.rs"]
mod tests_call_stream;
#[cfg(test)]
#[path = "../tests/unit/tests_call_wire.rs"]
mod tests_call_wire;
#[cfg(test)]
#[path = "../tests/unit/tests_cas.rs"]
mod tests_cas;
#[cfg(test)]
#[path = "../tests/unit/tests_damage.rs"]
mod tests_damage;
#[cfg(test)]
#[path = "../tests/unit/tests_diag.rs"]
mod tests_diag;
#[cfg(test)]
#[path = "../tests/unit/tests_field_a.rs"]
mod tests_field_a;
#[cfg(test)]
#[path = "../tests/unit/tests_field_b.rs"]
mod tests_field_b;
#[cfg(test)]
#[path = "../tests/unit/tests_field_c.rs"]
mod tests_field_c;
#[cfg(test)]
#[path = "../tests/unit/tests_field_d.rs"]
mod tests_field_d;
#[cfg(test)]
#[path = "../tests/unit/tests_lockloss.rs"]
mod tests_lockloss;
#[cfg(test)]
#[path = "../tests/unit/tests_log.rs"]
mod tests_log;
#[cfg(test)]
#[path = "../tests/unit/tests_pages.rs"]
mod tests_pages;
#[cfg(test)]
#[path = "../tests/unit/tests_pressure.rs"]
mod tests_pressure;
#[cfg(test)]
#[path = "../tests/unit/tests_queue.rs"]
mod tests_queue;
#[cfg(test)]
#[path = "../tests/unit/tests_rotation.rs"]
mod tests_rotation;
#[cfg(test)]
#[path = "../tests/unit/tests_static.rs"]
mod tests_static;
#[cfg(test)]
#[path = "../tests/unit/tests_store.rs"]
mod tests_store;
#[cfg(test)]
#[path = "../tests/unit/tests_trace.rs"]
mod tests_trace;
#[cfg(test)]
#[path = "../tests/unit/tests_withdraw.rs"]
mod tests_withdraw;

#[cfg(test)]
#[path = "../tests/unit/tests_wp06.rs"]
mod tests_wp06;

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
