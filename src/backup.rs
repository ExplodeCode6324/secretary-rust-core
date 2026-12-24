//! Immutable snapshots and offline-only collection. The writer's process
//! lock covers reads, publication and SQLite backup. Collection takes that
//! same lock exclusively, so a live object can never race a sweep.
use crate::Store;
use crate::domain::{Object, Role};
use crate::files::{Directory, directory, publish_new, require_local};
use crate::types::*;
use rusqlite::{Connection, OpenFlags, backup::StepResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const DECODER: &[u8] = b"SELECT e.event_seq,e.tx_seq,e.kind,r.source_id,r.role,r.digest,r.length,
    r.format,r.version,NULL AS generation,NULL AS upstream,NULL AS ordinal,
    NULL AS rev,NULL AS first_byte,NULL AS end_byte,NULL AS step_ordinal
FROM events e JOIN object_refs r USING(source_id) WHERE e.kind!='Call'
UNION ALL SELECT c.event_seq,c.tx_seq,'Call',c.source_id,r.role,r.digest,r.length,
    r.format,r.version,c.generation,NULL,NULL,NULL,NULL,NULL,c.ordinal
FROM call_receipts c JOIN call_refs r USING(tx_seq)
UNION ALL SELECT c.event_seq,c.tx_seq,'CallSource',c.source_id,r.role,r.digest,r.length,
    r.format,r.version,c.generation,s.upstream,s.ordinal,s.rev,s.first_byte,s.end_byte,c.ordinal
FROM call_receipts c JOIN call_sources s USING(tx_seq)
JOIN object_refs r ON r.source_id=s.upstream AND r.role='text'
UNION ALL SELECT e.event_seq,e.tx_seq,'Dependency',e.source_id,r.role,r.digest,r.length,
    r.format,r.version,NULL,s.upstream,s.ordinal,s.rev,s.first_byte,s.end_byte,NULL
FROM events e JOIN source_dependencies s USING(source_id)
JOIN object_refs r ON r.source_id=s.upstream AND r.role='text' WHERE e.kind='Append'
ORDER BY 1,3,5,12;";
const FORMAT: &[u8] = b"WP06 v3. Private snapshot. Open core.sqlite3 read-only. decoder.sql lists historical references. Follow CallSource and Dependency upstreams for the transitive source graph. Spans are half-open byte ranges. Each objects/<sha256> is one immutable whole object, possibly shared. No activation, clock or network authority. Only live grants authorize content. Call pins, including restricted protocol frames, cannot be read as log attachments or exported. Continuation signing keys are rotated in this copy.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupObject {
    pub source_id: SourceId,
    /// A Call pin belongs to an immutable receipt, never to a Log role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_tx: Option<u64>,
    /// Preparations relying on this Log text directly or transitively.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub referring_calls: Vec<u64>,
    pub role: String,
    pub digest: String,
    pub length: u64,
    pub format: String,
    pub version: u32,
}
impl BackupObject {
    fn object(&self) -> Result<Object> {
        // CAS operates on whole byte strings. Retain the logical format
        // and role in the inventory even for shared physical objects.
        let (role, format) = match (self.call_tx, self.role.as_str()) {
            (None, "text") => (Role::Text, "utf8"),
            (None, "attachment") => (Role::Attachment, "binary"),
            (Some(_), "checkpoint" | "inspection" | "tools" | "wire") => (Role::Attachment, "json"),
            (Some(_), "frames") => (Role::Attachment, "sse"),
            (Some(_), "output") => (Role::Attachment, "utf8"),
            _ => return Err(Error::Domain),
        };
        if self.format != format
            || self
                .call_tx
                .is_some_and(|tx| tx == 0 || tx > i64::MAX as u64)
            || self.version != 1
            || !valid_digest(&self.digest)
            || self.length > i64::MAX as u64
            || (matches!(role, Role::Text) && self.length == 0)
            || !issued_id(&self.source_id.0)
        {
            return Err(Error::Domain);
        }
        Ok(Object {
            role,
            digest: self.digest.clone(),
            format: role.format(),
            version: 1,
            length: usize::try_from(self.length).map_err(|_| Error::Domain)?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub snapshot_id: String,
    pub domain_id: String,
    pub restore_epoch: u64,
    pub takeover_id: String,
    pub schema_version: u32,
    pub tx_head: u64,
    pub event_head: u64,
    pub database_digest: String,
    pub objects: Vec<BackupObject>,
    pub format: String,
    pub decoder_version: u32,
    pub settings: String,
    pub missing: Vec<String>,
    pub complete: bool,
}

/// No write, activation or unguarded content methods. The current domain
/// authorizes each object; possession of this handle confers no grant.
pub struct Backup {
    snapshot: PathBuf,
    manifest: Manifest,
    grant_revision: u64,
    visibility_epoch: u64,
}

impl std::fmt::Debug for Backup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Backup")
            .field("snapshot_id", &self.manifest.snapshot_id)
            .finish_non_exhaustive()
    }
}

fn file(path: &Path) -> Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                Error::MissingObject
            } else {
                Error::Storage
            }
        })?;
    let meta = f.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err(Error::CorruptObject);
    }
    Ok(f)
}
fn content(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file(path)?.read_to_end(&mut bytes)?;
    Ok(bytes)
}
fn hash(path: &Path) -> Result<String> {
    let mut hasher = Sha256::new();
    io::copy(&mut file(path)?, &mut hasher)?;
    Ok(hex::encode(hasher.finalize()))
}
fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)?;
    f.set_permissions(fs::Permissions::from_mode(0o400))?;
    f.sync_all()?;
    Ok(())
}
fn snapshot_object(snapshot: &Path, object: &Object) -> Result<Vec<u8>> {
    directory(&snapshot.join("objects"))?;
    let bytes = content(&snapshot.join("objects").join(&object.digest))?;
    if bytes.len() != object.length || digest(&bytes) != object.digest {
        return Err(Error::CorruptObject);
    }
    Ok(bytes)
}

fn identity(db: &Connection) -> Result<Identity> {
    Ok(db.query_row("SELECT domain_id,restore_epoch,takeover_id FROM domain WHERE singleton=1 AND profile='normal'",[],|r|Ok(Identity{domain_id:r.get(0)?,restore_epoch:r.get(1)?,takeover_id:r.get(2)?}))?)
}
fn heads(db: &Connection) -> Result<(u64, u64)> {
    Ok(db.query_row(
        "SELECT tx_head,event_head FROM domain WHERE singleton=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

// The immutable intent is also an independent witness to the dependency
// closure. Foreign keys alone cannot detect a deleted reverse edge.
fn verify_metadata(db: &Connection, tx: u64, actor: &str, raw: &[u8]) -> Result<()> {
    // A generated correlation is omitted from the intent. Use that one bit
    // from the original, then reconstruct the exact bytes from real rows.
    // A parsed Value alone would collapse duplicate keys and lose precision.
    let intent: serde_json::Value = serde_json::from_slice(raw).map_err(|_| Error::Domain)?;
    let single = intent[1] == "log.append";
    if intent[0] != 1 || (single && intent[2] != "Main") {
        return Err(Error::Domain);
    }
    let mut stmt = db.prepare_cached(
        "SELECT event_seq,source_id,stream,task_id,execution_id,author,correlation_id,corrects
         FROM events WHERE tx_seq=?1 ORDER BY event_seq",
    )?;
    let mut rows = stmt.query([tx])?;
    let mut metadata = Vec::new();
    while let Some(row) = rows.next()? {
        let seq: u64 = row.get(0)?;
        let source: String = row.get(1)?;
        let stream = match row.get::<_, String>(2)?.as_str() {
            "Task" => crate::log::Stream::Task {
                task: row.get(3)?,
                execution: row.get(4)?,
            },
            "Main" => crate::log::Stream::Main,
            "System" => crate::log::Stream::System,
            _ => return Err(Error::Domain),
        };
        stream.validate().map_err(|_| Error::Domain)?;
        let mut deps=db.prepare_cached(
            "SELECT upstream,rev,first_byte,end_byte FROM source_dependencies WHERE source_id=?1 ORDER BY ordinal")?;
        let spans = deps
            .query_map([source], |r| {
                Ok(crate::log::Span {
                    source: SourceId(r.get(0)?),
                    rev: r.get(1)?,
                    start: r.get(2)?,
                    end: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut causes = db
            .prepare_cached("SELECT cause FROM event_causes WHERE event_seq=?1 ORDER BY ordinal")?;
        let ids = causes
            .query_map([seq], |r| r.get::<_, u64>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let id = CorrelationId::new(row.get::<_, String>(6)?).map_err(|_| Error::Domain)?;
        let correlation = if single || intent[2][metadata.len()][4].is_null() {
            if !issued_id(id.as_str()) {
                return Err(Error::Domain);
            }
            None
        } else {
            Some(id)
        };
        metadata.push((
            stream,
            row.get::<_, String>(5)?,
            spans,
            ids,
            correlation,
            row.get::<_, Option<u64>>(7)?,
        ));
    }
    let mut refs = db.prepare_cached(
        "SELECT r.source_id,r.role,r.digest,r.length,r.format,r.version FROM events e
         JOIN object_refs r USING(source_id) WHERE e.tx_seq=?1 ORDER BY e.event_seq,r.role DESC",
    )?;
    let objects = refs
        .query_map([tx], backup_object)?
        .map(|r| r?.object())
        .collect::<Result<Vec<_>>>()?;
    let canonical = if single {
        if !matches!(&metadata[..], [(crate::log::Stream::Main, author, spans, causes, None, None)]
            if author == "Master" && spans.is_empty() && causes.is_empty())
            || !(1..=2).contains(&objects.len())
        {
            return Err(Error::Domain);
        }
        crate::domain::canonical_append(&objects[0], objects.get(1))?
    } else {
        use crate::log::Origin;
        let origin = Origin::parse(&intent)?;
        match &origin {
            None | Some(Origin::Turn(_) | Origin::Session(_) | Origin::Text(..)) => {
                if metadata.is_empty() || metadata.len() != objects.len() {
                    return Err(Error::Domain);
                }
            }
            Some(Origin::Input | Origin::Accept(_)) => {
                if objects.len() != 1
                    || !matches!(&metadata[..], [(crate::log::Stream::Main, author, spans, causes, None, None)]
                    if author == "Master" && spans.is_empty() && causes.is_empty())
                {
                    return Err(Error::Domain);
                }
            }
            Some(Origin::Call(input)) => {
                crate::sqlite::verify_input(db, actor, input).map_err(|_| Error::Domain)?;
                let [(stream, author, spans, causes, correlation, None)] = metadata.as_slice()
                else {
                    return Err(Error::Domain);
                };
                let entry = input.request_entry(stream).map_err(|_| Error::Domain)?;
                if objects.len() != 2
                    || objects[1].length == 0
                    || !matches!(objects[1].role, Role::Attachment)
                    || objects[0].digest != digest(entry.text.as_bytes())
                    || objects[0].length != entry.text.len()
                    || author != entry.author.name()
                    || *spans != entry.dependencies
                    || *causes != entry.causes
                    || *correlation != entry.correlation_id().map_err(|_| Error::Domain)?
                {
                    return Err(Error::Domain);
                }
            }
        }
        crate::log::canonical_batch(&metadata, &objects, origin.as_ref())?
    };
    if raw != canonical {
        return Err(Error::Domain);
    }
    Ok(())
}

// Authority checks shared by cold open, backup and collection. A missing
// receipt is only meaningful if every committed transaction has exactly one
// receipt and the append event chain still reaches the full reference graph.
pub(crate) fn validate(db: &Connection, expected: &Identity) -> Result<()> {
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let integrity: String = db.pragma_query_value(None, "integrity_check", |r| r.get(0))?;
    if version != 3
        || integrity != "ok"
        || db.prepare("PRAGMA foreign_key_check")?.exists([])?
        || identity(db)? != *expected
    {
        return Err(Error::Domain);
    }
    let (tx_head, event_head) = heads(db)?;
    let (events,high,transactions,last):(u64,u64,u64,u64)=db.query_row("SELECT count(*),coalesce(max(event_seq),0),count(DISTINCT tx_seq),coalesce(max(tx_seq),0) FROM events",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
    if events != event_head || high != event_head || transactions != tx_head || last != tx_head {
        return Err(Error::Domain);
    }
    let required:i64=db.query_row(
        "SELECT count(*) FROM pragma_table_list WHERE schema='main' AND type='table' AND strict
         AND name IN ('domain','principals','events','sources','object_refs','read_grants','receipts',
           'event_causes','source_dependencies','stream_grants','withdraw_grants','withdraw_receipts',
           'call_receipts','call_refs','call_sources','turn_events')",
        [], |r| r.get(0))?;
    #[cfg(test)]
    if required != 16 {
        crate::probe::emit("missing_required_table");
    }
    if required != 16
        || db
            .prepare("SELECT 1 FROM sqlite_schema WHERE type IN ('view','trigger')")?
            .exists([])?
    {
        return Err(Error::Domain);
    }
    let (count,unique):(u64,u64)=db.query_row("SELECT count(*),count(DISTINCT tx_seq) FROM (SELECT tx_seq FROM receipts UNION ALL SELECT tx_seq FROM withdraw_receipts UNION ALL SELECT tx_seq FROM call_receipts)",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
    if count != tx_head || unique != tx_head {
        return Err(Error::Domain);
    }
    crate::sqlite::verify_calls(db, expected)?;
    crate::sqlite::verify_turns(db)?;
    crate::sqlite::verify_withdrawals(db)?;
    let session: String = db.query_row("SELECT main_session FROM domain", [], |r| r.get(0))?;
    if !issued_id(&expected.domain_id) || !issued_id(&expected.takeover_id) || !issued_id(&session)
    {
        return Err(Error::Domain);
    }
    let mut principals = db.prepare("SELECT principal,credential_hash FROM principals")?;
    let mut principals = principals.query([])?;
    while let Some(row) = principals.next()? {
        if !issued_id(&row.get::<_, String>(0)?) || !valid_digest(&row.get::<_, String>(1)?) {
            return Err(Error::Domain);
        }
    }
    let mut streams = db.prepare("SELECT scope FROM stream_grants")?;
    let mut streams = streams.query([])?;
    while let Some(row) = streams.next()? {
        let raw: String = row.get(0)?;
        let stream: crate::log::Stream = serde_json::from_str(&raw).map_err(|_| Error::Domain)?;
        if stream.validate().is_err()
            || serde_json::to_string(&stream).map_err(|_| Error::Domain)? != raw
        {
            return Err(Error::Domain);
        }
    }
    for query in [
        "SELECT 1 WHERE (SELECT count(*) FROM principals WHERE capability='owner')!=1
           OR (SELECT count(*) FROM principals WHERE capability='manage_read')!=1
           OR (SELECT count(*) FROM principals WHERE capability='none')!=1",
        "SELECT 1 FROM domain WHERE visibility_epoch!=1+(SELECT count(*) FROM withdraw_receipts)",
        "SELECT 1 FROM read_grants g JOIN principals p USING(principal)
         WHERE p.capability!='owner' OR g.revision>(SELECT grant_revision FROM domain)",
        "SELECT 1 FROM withdraw_grants g JOIN principals p USING(principal) WHERE p.capability!='withdraw'",
        "SELECT 1 FROM events WHERE strftime('%Y-%m-%dT%H:%M:%fZ',recorded_at,'+0 seconds') IS NOT recorded_at",
        "SELECT 1 FROM sources s JOIN events a ON s.origin=a.event_seq
          LEFT JOIN events w ON s.withdrawal=w.event_seq
          WHERE a.source_id!=s.source_id OR a.kind!='Append'
             OR s.revision!=1+(s.withdrawal IS NOT NULL)
             OR (w.event_seq IS NOT NULL AND (w.kind!='Withdrawal' OR w.event_seq<=s.origin
                OR w.source_id!=s.source_id OR w.stream!=a.stream OR w.task_id IS NOT a.task_id
                OR w.execution_id IS NOT a.execution_id OR w.correlation_id!=a.correlation_id
                OR w.corrects IS NOT NULL OR w.author!='Master'))",
        "SELECT 1 FROM event_causes c JOIN events e USING(event_seq) JOIN events a ON a.event_seq=c.cause
         WHERE e.kind!='Append' OR a.kind!='Append' OR a.tx_seq>=e.tx_seq",
        "SELECT 1 FROM events e JOIN events a ON a.event_seq=e.corrects
         WHERE a.kind!='Append' OR a.tx_seq>=e.tx_seq",
        "SELECT 1 FROM source_dependencies d JOIN sources s ON s.source_id=d.source_id
           JOIN sources u ON u.source_id=d.upstream JOIN events a ON a.event_seq=u.origin
           JOIN events e ON e.event_seq=s.origin
           WHERE a.tx_seq>=e.tx_seq OR (a.author='Model' AND e.author='Master')",
        "SELECT 1 FROM events e JOIN receipts r USING(tx_seq) JOIN sources s ON s.source_id=e.source_id
         WHERE e.kind!='Append' OR r.principal!=s.actor OR e.event_seq<r.event_seq",
        "SELECT 1 FROM events e JOIN events prev ON prev.event_seq+1=e.event_seq WHERE prev.tx_seq>e.tx_seq",
        "SELECT 1 FROM sources s LEFT JOIN withdraw_receipts w USING(source_id) WHERE s.withdrawal IS NOT w.event_seq",
        "SELECT 1 FROM events e JOIN sources s USING(source_id) WHERE
           (e.kind='Append' AND (s.origin!=e.event_seq OR NOT EXISTS(SELECT 1 FROM receipts r WHERE r.tx_seq=e.tx_seq)))
           OR (e.kind='Withdrawal' AND (s.withdrawal IS NOT e.event_seq OR NOT EXISTS(SELECT 1 FROM withdraw_receipts w WHERE w.event_seq=e.event_seq)))",
        "SELECT 1 FROM sources s WHERE NOT EXISTS(SELECT 1 FROM object_refs r WHERE s.source_id=r.source_id AND role='text')
           OR NOT EXISTS(SELECT 1 FROM read_grants g WHERE s.source_id=g.source_id AND s.actor=g.principal)",
        "SELECT 1 FROM source_dependencies d JOIN sources s ON s.source_id=d.source_id JOIN sources u ON u.source_id=d.upstream
           JOIN object_refs r ON r.source_id=u.source_id AND r.role='text'
           WHERE s.origin<=u.origin OR u.content_revision!=d.rev OR d.end_byte>r.length",
        "SELECT 1 FROM withdraw_grants WHERE allowed NOT IN(0,1)",
        "SELECT 1 FROM stream_grants WHERE allowed NOT IN(0,1)",
        "SELECT 1 FROM event_causes WHERE cause>=event_seq",
    ]{
        if db.prepare(query)?.exists([])? {return Err(Error::Domain)}
    }
    let mut stmt = db.prepare(
        "SELECT tx_seq,args,intent_digest,domain_id,restore_epoch,takeover_id,principal FROM receipts",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let raw: Vec<u8> = row.get(1)?;
        if digest(&raw) != row.get::<_, String>(2)?
            || row.get::<_, String>(3)? != expected.domain_id
            || row.get::<_, u64>(4)? != expected.restore_epoch
            || row.get::<_, String>(5)? != expected.takeover_id
        {
            return Err(Error::Domain);
        }
        verify_metadata(db, row.get(0)?, &row.get::<_, String>(6)?, &raw)?;
    }
    Ok(())
}
fn backup_object(r: &rusqlite::Row<'_>) -> rusqlite::Result<BackupObject> {
    Ok(BackupObject {
        source_id: SourceId(r.get(0)?),
        call_tx: None,
        referring_calls: Vec::new(),
        role: r.get(1)?,
        digest: r.get(2)?,
        length: r.get(3)?,
        format: r.get(4)?,
        version: r.get(5)?,
    })
}
fn pin(r: &rusqlite::Row<'_>) -> rusqlite::Result<BackupObject> {
    Ok(BackupObject {
        call_tx: r.get(6)?,
        ..backup_object(r)?
    })
}
fn inventory(db: &Connection) -> Result<Vec<BackupObject>> {
    let mut stmt = db.prepare(
        "SELECT source_id,role,digest,length,format,version,NULL AS call_tx FROM object_refs
         UNION ALL SELECT c.source_id,r.role,r.digest,r.length,r.format,r.version,r.tx_seq
         FROM call_receipts c JOIN call_refs r USING(tx_seq) ORDER BY 7,1,2",
    )?;
    let mut objects = stmt
        .query_map([], pin)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut upstreams = db.prepare(
        "WITH RECURSIVE uses(tx_seq,id) AS (
             SELECT tx_seq,upstream FROM call_sources
             UNION SELECT u.tx_seq,d.upstream FROM uses u JOIN source_dependencies d ON d.source_id=u.id
         ) SELECT id,tx_seq FROM uses ORDER BY id,tx_seq",
    )?;
    let mut used_by = BTreeMap::<String, Vec<u64>>::new();
    let mut rows = upstreams.query([])?;
    while let Some(row) = rows.next()? {
        used_by.entry(row.get(0)?).or_default().push(row.get(1)?);
    }
    for obj in &mut objects {
        if obj.role == "text" {
            obj.referring_calls = used_by.remove(&obj.source_id.0).unwrap_or_default();
        }
    }
    if !used_by.is_empty() {
        return Err(Error::Domain);
    }
    Ok(objects)
}
fn offline(path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    db.pragma_update(None, "trusted_schema", false)?;
    db.pragma_update(None, "query_only", true)?;
    Ok(db)
}
impl Backup {
    pub fn open(repository: &Path) -> Result<Self> {
        require_local(repository)?;
        directory(repository)?;
        let name =
            String::from_utf8(content(&repository.join("current"))?).map_err(|_| Error::Domain)?;
        if !issued_id(&name) {
            return Err(Error::Domain);
        }
        Self::verify(&repository.canonicalize()?.join(name))
    }
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    fn verify(snapshot: &Path) -> Result<Self> {
        directory(snapshot)?;
        let m: Manifest = serde_json::from_slice(&content(&snapshot.join("manifest.json"))?)
            .map_err(|_| Error::Domain)?;
        if snapshot.file_name() != Some(m.snapshot_id.as_ref())
            || m.schema_version != 3
            || m.decoder_version != 3
            || m.format != "whole-v3"
            || m.settings != "normal/WAL/FULL/FK"
            || !valid_digest(&m.database_digest)
            || m.complete != m.missing.is_empty()
            || content(&snapshot.join("FORMAT.txt"))? != FORMAT
            || content(&snapshot.join("decoder.sql"))? != DECODER
        {
            return Err(Error::Domain);
        }
        let path = snapshot.join("core.sqlite3");
        if hash(&path)? != m.database_digest {
            return Err(Error::CorruptObject);
        }
        // A published package may contain only its declared artifacts.
        // In particular SQLite sidecars, credentials and activation metadata
        // are never part of the portable read-only image.
        for item in snapshot.read_dir()? {
            if !matches!(
                item?.file_name().to_str(),
                Some("manifest.json" | "core.sqlite3" | "FORMAT.txt" | "decoder.sql" | "objects")
            ) {
                return Err(Error::Domain);
            }
        }
        let object_dir = snapshot.join("objects");
        directory(&object_dir)?;
        let declared: BTreeSet<_> = m.objects.iter().map(|r| r.digest.as_str()).collect();
        for item in object_dir.read_dir()? {
            if !item?
                .file_name()
                .to_str()
                .is_some_and(|n| declared.contains(n))
            {
                return Err(Error::Domain);
            }
        }
        // A standalone image must not start WAL recovery (or create
        // sidecars) merely because someone opened it for verification.
        let mut header = [0u8; 20];
        file(&path)?.read_exact(&mut header)?;
        if &header[..16] != b"SQLite format 3\0" || header[18..] != [1, 1] {
            return Err(Error::Domain);
        }
        let db = offline(&path)?;
        let (grant_revision, visibility_epoch) = db.query_row(
            "SELECT grant_revision,visibility_epoch FROM domain",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let id = Identity {
            domain_id: m.domain_id.clone(),
            restore_epoch: m.restore_epoch,
            takeover_id: m.takeover_id.clone(),
        };
        validate(&db, &id)?;
        if heads(&db)? != (m.tx_head, m.event_head) || inventory(&db)? != m.objects {
            return Err(Error::Domain);
        }
        let mut gaps = BTreeSet::new();
        for r in &m.objects {
            let obj = r.object()?;
            match snapshot_object(snapshot, &obj) {
                Ok(_) => (),
                Err(Error::MissingObject) => {
                    gaps.insert(r.digest.clone());
                }
                Err(e) => return Err(e),
            }
        }
        if gaps.into_iter().collect::<Vec<_>>() != m.missing {
            return Err(Error::MissingObject);
        }
        if !m.objects.is_empty()
            && !db
                .prepare(std::str::from_utf8(DECODER).map_err(|_| Error::Domain)?)?
                .exists([])?
        {
            return Err(Error::Domain);
        }
        Ok(Self {
            snapshot: snapshot.into(),
            manifest: m,
            grant_revision,
            visibility_epoch,
        })
    }

    fn verified_manifest(&self, live: &Status) -> Result<Manifest> {
        let verified = Self::verify(&self.snapshot)?;
        let m = &verified.manifest;
        if m.database_digest != self.manifest.database_digest
            || m.domain_id != live.domain_id
            || m.takeover_id != live.takeover_id
            || m.restore_epoch != live.restore_epoch
            || live.tx_head < m.tx_head
            || live.event_head < m.event_head
            || live.grant_revision < verified.grant_revision
            || live.visibility_epoch < verified.visibility_epoch
        {
            return Err(Error::Domain);
        }
        Ok(verified.manifest)
    }

    pub(crate) fn verified_bytes(
        &self,
        live: &Status,
        source: &SourceId,
        obj: &Object,
    ) -> Result<Vec<u8>> {
        let m = self.verified_manifest(live)?;
        let entry = m
            .objects
            .iter()
            .find(|e| e.call_tx.is_none() && e.source_id == *source && e.role == obj.role.name())
            .ok_or(Error::MissingObject)?;
        if entry.digest != obj.digest
            || entry.length != obj.length as u64
            || entry.version != obj.version
            || entry.format != obj.format
        {
            return Err(Error::CorruptObject);
        }
        if !m.missing.is_empty() {
            // Explicit gaps may only be bypassed by independent content.
            // Recheck the whole upstream closure in this copy, even when
            // the corresponding live objects are still present.
            let db = offline(&self.snapshot.join("core.sqlite3"))?;
            let mut stmt = db.prepare(
                "WITH RECURSIVE chain(id) AS (
                SELECT upstream FROM source_dependencies WHERE source_id=?1
                UNION SELECT d.upstream FROM source_dependencies d JOIN chain c ON d.source_id=c.id)
                SELECT digest FROM chain JOIN object_refs ON source_id=id WHERE role='text'",
            )?;
            let mut rows = stmt.query([&source.0])?;
            while let Some(row) = rows.next()? {
                if m.missing.contains(&row.get::<_, String>(0)?) {
                    return Err(Error::MissingObject);
                }
            }
        }
        snapshot_object(&self.snapshot, obj)
    }

    /// Only repair the original, validated generation. All matching and
    /// authorization precedes publication. No bytes leave the storage adapter.
    pub(crate) fn call_repair(
        &self,
        dir: &Directory,
        db: &Connection,
        live: &Status,
        slot: &crate::call::CallSlot,
    ) -> Result<CallRepair<'_>> {
        let manifest = self.verified_manifest(live)?;
        if !manifest.complete {
            return Err(Error::MissingObject);
        }
        validate(db, &dir.identity()?)?;
        let originals = call_originals(db, slot)?;
        let copy = offline(&self.snapshot.join("core.sqlite3"))?;
        if originals.is_empty() || originals != call_originals(&copy, slot)? {
            return Err(Error::Conflict);
        }
        Ok(CallRepair {
            snapshot: &self.snapshot,
            originals: originals.into_iter().map(|(entry, _)| entry).collect(),
        })
    }
}

/// Constructed only by matching the verified original receipts. Separate
/// this write phase so rejecting an unrelated backup never retires a writer.
pub(crate) struct CallRepair<'a> {
    snapshot: &'a Path,
    originals: Vec<BackupObject>,
}
impl CallRepair<'_> {
    pub(crate) fn restore(
        &self,
        dir: &Directory,
        authorize: impl Fn() -> Result<()>,
    ) -> Result<()> {
        let mut repaired = BTreeSet::new();
        for entry in &self.originals {
            let obj = entry.object()?;
            if !repaired.insert(&entry.digest) {
                continue;
            }
            let damaged = match dir.read(&obj) {
                Ok(_) => continue,
                Err(Error::MissingObject) => false,
                Err(Error::CorruptObject) => true,
                Err(e) => return Err(e),
            };
            let bytes = snapshot_object(self.snapshot, &obj)?;
            authorize()?;
            if damaged {
                dir.quarantine_corrupt(&obj)?;
            }
            dir.publish(&obj, &bytes)?;
        }
        for entry in &self.originals {
            dir.read(&entry.object()?)?;
        }
        authorize()
    }

    pub(crate) fn sources(&self) -> impl Iterator<Item = &SourceId> {
        self.originals
            .iter()
            .filter(|r| r.call_tx.is_none())
            .map(|r| &r.source_id)
    }
}

// Receipt proofs bind a pin to the exact preparation or attempt. Text
// dependencies are resolved through the whole upstream graph in each image.
// Finish the SQL read before doing any filesystem work.
fn call_originals(
    db: &Connection,
    slot: &crate::call::CallSlot,
) -> Result<Vec<(BackupObject, String)>> {
    let mut stmt = db.prepare(
        "WITH RECURSIVE generation AS (
             SELECT tx_seq,source_id,proof FROM call_receipts WHERE source_id=?1 AND generation=?2 AND ordinal=?3
         ), chain(id) AS (
             SELECT upstream FROM generation JOIN call_sources USING(tx_seq)
             UNION SELECT d.upstream FROM source_dependencies d JOIN chain ON d.source_id=chain.id
         )
         SELECT g.source_id,r.role,r.digest,r.length,r.format,r.version,g.tx_seq,g.proof
         FROM generation g JOIN call_refs r USING(tx_seq)
         UNION ALL SELECT r.source_id,r.role,r.digest,r.length,r.format,r.version,NULL,a.intent_digest
         FROM chain JOIN object_refs r ON r.source_id=chain.id AND r.role='text'
         JOIN sources s ON s.source_id=chain.id JOIN events e ON s.origin=e.event_seq
         JOIN receipts a ON e.tx_seq=a.tx_seq ORDER BY 7,1,2",
    )?;
    Ok(stmt
        .query_map(
            rusqlite::params![slot.owner.0, slot.generation, slot.ordinal],
            |r| Ok((pin(r)?, r.get(7)?)),
        )?
        .collect::<rusqlite::Result<_>>()?)
}

impl crate::Handle<'_> {
    /// Restore exact CAS bytes for a reconciled Call and its sources. Never
    /// advances the Call, grants access, or creates a transmission permit.
    pub fn repair_call(&self, backup: &Backup, expected: &crate::call::Snapshot) -> Result<()> {
        let _scope = self
            .store
            .trace
            .operation("repair", None, Some(&expected.slot.owner));
        self.store.require_ready()?;
        self.store.io.repair_call(&self.actor, backup, expected)
    }
}

fn copy(dir: &Directory, destination: &Path) -> Result<()> {
    let source = offline(&dir.database())?;
    let mut target = Connection::open(destination)?;
    crate::stage!("copy_failed");
    {
        let _reader = crate::log::observe_reader(&dir.identity()?.domain_id);
        let copy = rusqlite::backup::Backup::new(&source, &mut target)?;
        // Use a distinct read connection. Activity on the live writer while
        // copying either restarts the snapshot or lies outside its upper bound.
        for n in [1, -1] {
            match copy.step(n)? {
                StepResult::Done => break,
                StepResult::Busy | StepResult::Locked => return Err(Error::Busy),
                StepResult::More => crate::stage!("backup_copy"),
                _ => return Err(Error::Storage),
            }
        }
        if copy.progress().remaining != 0 {
            return Err(Error::Busy);
        }
    }
    target.pragma_update(None, "journal_mode", "DELETE")?;
    target.execute("UPDATE domain SET cursor_key=randomblob(32)", [])?;
    target.execute_batch("VACUUM")?;
    target.close().map_err(|_| Error::Storage)?;
    Ok(())
}

fn prepare_private(path: &Path) -> Result<()> {
    if !path.try_exists()? {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        require_local(parent)?;
        fs::DirBuilder::new().mode(0o700).create(path)?;
        directory(parent)?.sync_all()?;
    }
    require_local(path)?;
    let d = directory(path)?;
    if d.metadata()?.mode() & 0o077 != 0 {
        // A caller-supplied empty destination is initialized privately.
        if path.read_dir()?.next().is_some() {
            return Err(Error::Domain);
        }
        d.set_permissions(fs::Permissions::from_mode(0o700))?;
        d.sync_all()?;
    }
    Ok(())
}
pub(crate) fn capture(dir: &Directory, repository: &Path) -> Result<Backup> {
    dir.require_owned()?;
    crate::stage!("collector_not_paused");
    let root = if repository.try_exists()? {
        repository.canonicalize()?
    } else {
        let parent = repository
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        parent
            .canonicalize()?
            .join(repository.file_name().ok_or(Error::Domain)?)
    };
    if root.starts_with(&dir.root) || dir.root.starts_with(&root) {
        return Err(Error::Domain);
    }
    prepare_private(repository)?;
    if root != repository.canonicalize()?
        || root.join("active").symlink_metadata().is_ok()
        || root.join("core.sqlite3").symlink_metadata().is_ok()
    {
        return Err(Error::Domain);
    }
    let lease = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(root.join(".capture"))?;
    if !lease.metadata()?.is_file() || lease.metadata()?.nlink() != 1 {
        return Err(Error::Domain);
    }
    lease.try_lock().map_err(|_| Error::Busy)?;
    let current = root.join("current");
    if current.symlink_metadata().is_ok() {
        let old = Backup::open(&root)?;
        if old.manifest.domain_id != dir.identity()?.domain_id {
            return Err(Error::Domain);
        }
    }
    crate::stage!("pin_failed");
    let name = random_id();
    let snapshot = root.join(&name);
    fs::DirBuilder::new().mode(0o700).create(&snapshot)?;
    let objects = snapshot.join("objects");
    prepare_private(&objects)?;
    let path = snapshot.join("core.sqlite3");
    copy(dir, &path)?;
    let db = offline(&path)?;
    let id = dir.identity()?;
    validate(&db, &id)?;
    let (tx_head, event_head) = heads(&db)?;
    let refs = inventory(&db)?;
    drop(db);
    let mut copied = BTreeSet::new();
    for r in &refs {
        if copied.insert(&r.digest) {
            write(&objects.join(&r.digest), &dir.read(&r.object()?)?)?;
        }
    }
    let manifest = Manifest {
        snapshot_id: name.clone(),
        domain_id: id.domain_id,
        restore_epoch: id.restore_epoch,
        takeover_id: id.takeover_id,
        schema_version: 3,
        tx_head,
        event_head,
        database_digest: hash(&path)?,
        objects: refs,
        format: "whole-v3".into(),
        decoder_version: 3,
        settings: "normal/WAL/FULL/FK".into(),
        missing: vec![],
        complete: true,
    };
    write(&snapshot.join("decoder.sql"), DECODER)?;
    write(&snapshot.join("FORMAT.txt"), FORMAT)?;
    write(
        &snapshot.join("manifest.json"),
        &serde_json::to_vec(&manifest).map_err(|_| Error::Domain)?,
    )?;
    let backup = Backup::verify(&snapshot)?;
    crate::stage!("before_backup_sync");
    crate::stage!("backup_sync");
    let dbfile = file(&path)?;
    dbfile.set_permissions(fs::Permissions::from_mode(0o400))?;
    dbfile.sync_all()?;
    directory(&objects)?.sync_all()?;
    directory(&snapshot)?.sync_all()?;
    directory(&root)?.sync_all()?;
    crate::stage!("after_backup_sync");
    let pending = root.join(format!(".current-{name}"));
    write(&pending, name.as_bytes())?;
    dir.require_owned()?;
    crate::stage!("before_manifest_publish");
    // Reconfirm the synced, immutable set and pointer before replacing
    // the only published name, retaining the old set on any discrepancy.
    if Backup::verify(&snapshot)?.manifest != manifest || content(&pending)? != name.as_bytes() {
        return Err(Error::Domain);
    }
    dir.require_owned()?;
    fs::rename(pending, current)?;
    directory(&root)?.sync_all()?;
    crate::stage!("after_manifest_publish");
    Ok(backup)
}

#[derive(Debug, Default)]
pub struct Collection {
    pub retained: Vec<String>,
    pub quarantined: Vec<String>,
    pub removed: Vec<String>,
}

fn candidates(path: &Path, live: &BTreeSet<String>) -> Result<Vec<String>> {
    let mut names = vec![];
    let dev = directory(path)?.metadata()?.dev();
    for item in path.read_dir()? {
        let item = item?;
        let Ok(name) = item.file_name().into_string() else {
            continue;
        };
        if !valid_digest(&name) || live.contains(&name) {
            continue;
        }
        let meta = file(&item.path())?.metadata()?;
        if meta.dev() != dev || !meta.permissions().readonly() || hash(&item.path())? != name {
            return Err(Error::CorruptObject);
        }
        names.push(name)
    }
    names.sort();
    Ok(names)
}

fn quarantine_proof(id: &Identity, name: &str, path: &Path) -> Result<String> {
    let meta = file(path)?.metadata()?;
    let bytes = serde_json::to_vec(&(
        id,
        name,
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime(),
        meta.mtime_nsec(),
    ))
    .map_err(|_| Error::Domain)?;
    Ok(digest(&bytes))
}

impl Store {
    /// Exclusive offline diagnostics. Preserve all logical reverse edges
    /// for a damaged physical object, even if several Calls share it.
    pub fn damaged_objects(path: &Path) -> Result<Vec<BackupObject>> {
        let dir = Directory::acquire(path, false)?;
        dir.no_hold()?;
        let db = crate::sqlite::connect(&dir, false)?;
        validate(&db, &dir.identity()?)?;
        let mut damaged = Vec::new();
        for entry in inventory(&db)? {
            match dir.read(&entry.object()?) {
                Ok(_) => (),
                Err(Error::MissingObject | Error::CorruptObject) => damaged.push(entry),
                Err(e) => return Err(e),
            }
        }
        Ok(damaged)
    }

    /// An exclusive, offline sweep. Every invocation rechecks SQLite, the
    /// full reference graph and referenced bytes before considering deletion.
    /// Temporary and damaged artifacts are left for explicit investigation.
    pub fn collect(path: &Path, retention: Duration) -> Result<Collection> {
        Self::sweep(path, SystemTime::now().checked_sub(retention))
    }

    /// An explicit inclusive expiration bound for scheduled offline
    /// maintenance. Future cutoffs are invalid. Even an expired object must
    /// have a matching quarantine proof from an earlier invocation.
    pub fn collect_until(path: &Path, through: SystemTime) -> Result<Collection> {
        if through > SystemTime::now() {
            return Err(Error::Invalid);
        }
        Self::sweep(path, Some(through))
    }

    fn sweep(path: &Path, through: Option<SystemTime>) -> Result<Collection> {
        let dir = Directory::acquire(path, false)?;
        dir.no_hold()?;
        let id = dir.identity()?;
        let db = crate::sqlite::connect(&dir, false)?;
        validate(&db, &id)?;
        let mut live = BTreeSet::new();
        for r in inventory(&db)? {
            dir.read(&r.object()?)?;
            live.insert(r.digest);
        }
        let quarantine = dir.root.join("quarantine");
        let objects = dir.root.join("objects");
        prepare_private(&quarantine)?;
        let old = candidates(&quarantine, &live)?;
        let fresh = candidates(&objects, &live)?;
        let mut report = Collection {
            retained: live.into_iter().collect(),
            ..Default::default()
        };
        let now = SystemTime::now();
        // Sweep only the previous pass. Even zero retention needs two
        // independent scans. A digest that is live again cannot be swept.
        for name in old {
            let path = quarantine.join(&name);
            let proof = quarantine.join(format!(".{name}.pin"));
            if !proof.try_exists()?
                || content(&proof)? != quarantine_proof(&id, &name, &path)?.as_bytes()
            {
                continue;
            }
            let since = file(&path)?.metadata()?.modified()?;
            if through.is_some_and(|cutoff| since <= cutoff && cutoff <= now) {
                dir.require_owned()?;
                fs::remove_file(path)?;
                fs::remove_file(proof)?;
                report.removed.push(name);
            }
        }
        directory(&quarantine)?.sync_all()?;
        for name in fresh {
            let from = objects.join(&name);
            let to = quarantine.join(&name);
            let proof = quarantine.join(format!(".{name}.pin"));
            if to.try_exists()? || proof.try_exists()? {
                continue;
            }
            dir.require_owned()?;
            let f = file(&from)?;
            f.set_modified(now)?;
            f.sync_all()?;
            publish_new(&from, &to)?;
            write(&proof, quarantine_proof(&id, &name, &to)?.as_bytes())?;
            report.quarantined.push(name);
        }
        directory(&quarantine)?.sync_all()?;
        directory(&objects)?.sync_all()?;
        Ok(report)
    }
}
