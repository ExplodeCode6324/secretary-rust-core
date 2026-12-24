use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use thiserror::Error;
use uuid::Uuid;

pub(crate) type Result<T> = std::result::Result<T, Error>;

/// Errors safe to report to an unprivileged caller. Never interpolate the
/// supplied key, credentials, filesystem paths, queries or object locators.
#[derive(Debug, Error, Clone, Copy, Eq, PartialEq)]
pub enum Error {
    #[error("source withdrawn")]
    Withdrawn,
    #[error("resynchronization required")]
    ResyncRequired,
    #[error("no forward progress")]
    NoProgress,
    #[error("access denied")]
    Denied,
    #[error("key already used with another intent")]
    Conflict,
    #[error("unsupported provider capability")]
    Unsupported,
    #[error("invalid input")]
    Invalid,
    #[error("invalid byte offset")]
    Range,
    #[error("insufficient capacity, required {0}")]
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
#[serde(deny_unknown_fields)]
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

// A single ordered representation is used for SQLite lexical range scans.
pub(crate) fn valid_utc(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 24
        || !bytes
            .iter()
            .zip(b"0000-00-00T00:00:00.000Z")
            .all(|(b, pattern)| {
                if *pattern == b'0' {
                    b.is_ascii_digit()
                } else {
                    b == pattern
                }
            })
    {
        return false;
    }
    let number = |range: std::ops::Range<usize>| {
        bytes[range]
            .iter()
            .fold(0u32, |value, b| value * 10 + u32::from(*b - b'0'))
    };
    let year = number(0..4);
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match number(5..7) {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 28 + u32::from(leap),
        _ => return false,
    };
    (1..=days).contains(&number(8..10))
        && number(11..13) < 24
        && number(14..16) < 60
        && number(17..19) < 60
}

pub(crate) fn valid_digest(d: &str) -> bool {
    d.len() == 64
        && d.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}

/// IDs issued by this store have one spelling. Host-owned labels (keys,
/// task names and correlation IDs) are opaque strings, not UUIDs.
pub(crate) fn issued_id(s: &str) -> bool {
    Uuid::parse_str(s).is_ok_and(|id| id.get_version_num() == 4 && id.to_string() == s)
}

pub(crate) fn random_id() -> String {
    Uuid::new_v4().to_string()
}

/// A host key is scoped to the authenticated principal in one domain.
/// Only assign its role at ingress. Never resolve the bytes as a source ID.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub(crate) struct CommandId<'a>(&'a str);

impl<'a> CommandId<'a> {
    pub(crate) fn new(label: &'a str) -> Result<Self> {
        if label.is_empty() {
            return Err(Error::Invalid);
        }
        Ok(Self(label))
    }

    pub(crate) fn as_str(self) -> &'a str {
        self.0
    }
}

/// An event may use a supplied label or a fresh store-generated correlation.
/// The role is internal. Both variants retain the original text on disk.
#[derive(PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub(crate) struct CorrelationId<'a>(Cow<'a, str>);

impl<'a> CorrelationId<'a> {
    pub(crate) fn new(text: impl Into<Cow<'a, str>>) -> Result<Self> {
        let label = text.into();
        if label.trim().is_empty() {
            return Err(Error::Invalid);
        }
        Ok(Self(label))
    }

    pub(crate) fn generated() -> Self {
        Self(Cow::Owned(random_id()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn into_string(self) -> String {
        self.0.into_owned()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceId(pub(crate) String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Principal(pub String);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Identity {
    pub domain_id: String,
    pub restore_epoch: u64,
    pub takeover_id: String,
}

// Absent means no direct result. An explicit null is a malformed locator.
fn receipt_result<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<SourceId>, D::Error> {
    SourceId::deserialize(d).map(Some)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    /// Complete ordered subjects, including the primary source_id first.
    pub subjects: Vec<SourceId>,
    pub followups: Vec<SourceId>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "receipt_result"
    )]
    pub result: Option<SourceId>,
    pub outcome: ReceiptOutcome,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReceiptOutcome {
    Committed,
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
    pub visibility_epoch: u64,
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

/// Claimed command context. It cannot replace an authenticated handle.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub principal: String,
    pub domain_id: String,
    pub restore_epoch: u64,
    pub takeover_id: String,
}
