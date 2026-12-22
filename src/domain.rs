//! Log decisions operate on immutable values. This slice has one event per
//! append, one immutable text source and at most one binary attachment.
use crate::types::*;
use serde::Serialize;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Role {
    Text,
    Attachment,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Attachment => "attachment",
        }
    }
    pub fn format(self) -> &'static str {
        match self {
            Self::Text => "utf8",
            Self::Attachment => "binary",
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Object {
    pub role: Role,
    pub length: usize,
    pub digest: String,
    pub format: &'static str,
    pub version: u32,
}

impl Object {
    pub fn new(role: Role, data: &[u8]) -> Self {
        Self {
            role,
            length: data.len(),
            digest: digest(data),
            format: role.format(),
            version: 1,
        }
    }
}

pub(crate) struct ChangeSet {
    text: Object,
    attachment: Option<Object>,
    canonical: Vec<u8>,
    intent: String,
}

impl ChangeSet {
    pub fn objects(&self) -> impl Iterator<Item = &Object> {
        std::iter::once(&self.text).chain(self.attachment.iter())
    }
    pub fn canonical(&self) -> &[u8] {
        &self.canonical
    }
    pub fn intent(&self) -> &str {
        &self.intent
    }
}

pub(crate) fn canonical_append(text: &Object, attachment: Option<&Object>) -> Result<Vec<u8>> {
    serde_json::to_vec(&(1, "log.append", "Main", text, attachment)).map_err(|_| Error::Invalid)
}

/// Versioned positional encoding, never an unordered map. This create route
/// has no input target or expected revision; generated IDs are not intent.
pub(crate) fn decide(text: &str, attachment: Option<&[u8]>) -> Result<ChangeSet> {
    if text.is_empty() {
        return Err(Error::Invalid);
    }
    let text = Object::new(Role::Text, text.as_bytes());
    let attachment = attachment.map(|data| Object::new(Role::Attachment, data));
    let canonical = canonical_append(&text, attachment.as_ref())?;
    let intent = digest(&canonical);
    Ok(ChangeSet {
        text,
        attachment,
        canonical,
        intent,
    })
}

pub(crate) fn replay(receipt: Receipt, change: &ChangeSet) -> Result<Receipt> {
    if receipt.intent_digest != change.intent {
        crate::observe!("conflict");
        return Err(Error::Conflict);
    }
    crate::observe!("replay");
    Ok(receipt)
}

pub(crate) fn page(bytes: Vec<u8>, digest: String, offset: usize, limit: usize) -> Result<Page> {
    if limit == 0 {
        return Err(Error::Invalid);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| Error::CorruptObject)?;
    let rest = text.get(offset..).ok_or(Error::Range)?;
    let count = rest.floor_char_boundary(limit.min(rest.len()));
    if count == 0 && !rest.is_empty() {
        let required = rest.chars().next().ok_or(Error::CorruptObject)?.len_utf8();
        crate::observe!("capacity");
        return Err(Error::Capacity(required));
    }
    let end = offset + count;
    let done = end == bytes.len();
    crate::observe!("page");
    Ok(Page {
        start: offset,
        end,
        length: bytes.len(),
        digest,
        bytes: bytes[offset..end].to_vec(),
        next: (!done).then_some(end),
        done,
    })
}
