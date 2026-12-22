use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

pub(crate) type Result<T> = std::result::Result<T, Error>;

/// Errors safe to report to an unprivileged caller. Never interpolate the
/// supplied key, credentials, filesystem paths, queries or object locators.
#[derive(Debug, Error, Clone, Copy, Eq, PartialEq)]
pub enum Error {
    #[error("access denied")]
    Denied,
    #[error("key already used with another intent")]
    Conflict,
    #[error("invalid input")]
    Invalid,
    #[error("invalid byte offset")]
    Range,
    #[error("first character needs {0} bytes")]
    Capacity(usize),
    #[error("object missing")]
    MissingObject,
    #[error("object verification failed")]
    CorruptObject,
    #[error("domain already held")]
    Busy,
    #[error("unsafe or incompatible domain")]
    Domain,
    #[error("storage failure")]
    Storage,
    #[error("no further writes allowed on this connection")]
    Stopped,
    #[error("commit outcome unknown; reopen and reconcile the original key")]
    Unknown,
}

/// Generated once at creation. The host must store these separate credentials
/// privately. Only their fingerprints are stored in SQLite.
#[derive(Serialize, Deserialize)]
pub struct Credentials {
    /// Owner (append and read by source).
    pub p: String,
    /// Independent grant administrator, no content access.
    pub g: String,
    /// Authenticated guest with no source grants.
    pub q: String,
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub(crate) fn random_id() -> String {
    Uuid::new_v4().to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceId(pub(crate) String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Principal(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Identity {
    pub domain_id: String,
    pub restore_epoch: u64,
    pub takeover_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub command_id: String,
    pub intent_digest: String,
    pub tx_seq: u64,
    pub event_seq: u64,
    pub source_id: SourceId,
    pub domain_id: String,
    pub restore_epoch: u64,
    pub takeover_id: String,
    pub principal: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Recovery {
    Unknown,
    Reused(Receipt),
    Reentered(Receipt),
}

/// Host-only view; not a source of grants or a substitute for a keyed lookup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    pub domain_id: String,
    pub restore_epoch: u64,
    pub takeover_id: String,
    pub tx_head: u64,
    pub event_head: u64,
    pub events: u64,
    pub sources: u64,
    pub receipts: u64,
    pub references: u64,
    pub grant_revision: u64,
    pub wal: bool,
    pub foreign_keys: bool,
    pub synchronous: i64,
    pub full_fsync: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    pub bytes: Vec<u8>,
    pub start: usize,
    pub end: usize,
    pub length: usize,
    pub digest: String,
    /// Next UTF-8 byte boundary for direct reads of this immutable source.
    pub next: Option<usize>,
    pub done: bool,
}
