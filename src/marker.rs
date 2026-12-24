//! Only a completed, atomically published marker selects a domain.
//! This bootstrap version does not perform upgrades or infer an active
//! directory from names, timestamps or a stray SQLite file.
use crate::Store;
use crate::files::{directory, publish_new, require_local};
use crate::types::*;
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspection {
    pub writable_format: bool,
    pub schema_version: u32,
    pub writer_floor: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Marker {
    directory_id: String,
    domain_id: String,
    takeover_id: String,
    restore_epoch: u64,
    profile: String,
    schema_version: u32,
    writer_floor: u32,
    object_version: u32,
    checkpoint_version: u32,
    completion: String,
}

impl Marker {
    fn proof(&self) -> Result<String> {
        let bytes = serde_json::to_vec(&(
            &self.directory_id,
            &self.domain_id,
            &self.takeover_id,
            self.restore_epoch,
            &self.profile,
            self.schema_version,
            self.writer_floor,
            self.object_version,
            self.checkpoint_version,
        ))
        .map_err(|_| Error::Domain)?;
        Ok(digest(&bytes))
    }

    fn read(root: &Path) -> Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(root.join("active"))
            .map_err(|_| Error::Domain)?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.nlink() != 1 || meta.len() > 4096 {
            return Err(Error::Domain);
        }
        let m: Self = serde_json::from_reader(file).map_err(|_| Error::Domain)?;
        if m.domain_id != m.directory_id
            || m.profile != "normal"
            || !issued_id(&m.domain_id)
            || !issued_id(&m.takeover_id)
            || m.restore_epoch > i64::MAX as u64
            || m.schema_version == 0
            || m.writer_floor == 0
            || m.object_version == 0
            || m.checkpoint_version == 0
            || !valid_digest(&m.completion)
        {
            return Err(Error::Domain);
        }
        Ok(m)
    }

    fn inspection(&self) -> Result<Inspection> {
        let supported = self.schema_version == 2
            && self.object_version == 1
            && self.checkpoint_version == 2
            && self.writer_floor == 2;
        if supported && self.proof()? != self.completion {
            return Err(Error::Domain);
        }
        Ok(Inspection {
            writable_format: supported,
            schema_version: self.schema_version,
            writer_floor: self.writer_floor,
        })
    }
}

impl Store {
    /// Decode just the marker. A positive answer concerns format only,
    /// never database health, lock ownership or authority to write.
    pub fn inspect(path: &Path) -> Result<Inspection> {
        require_local(path)?;
        directory(path)?;
        Marker::read(path)?.inspection()
    }
}

pub(crate) fn identity(root: &Path) -> Result<Identity> {
    let m = Marker::read(root)?;
    if !m.inspection()?.writable_format {
        return Err(Error::Domain);
    }
    Ok(Identity {
        domain_id: m.domain_id,
        takeover_id: m.takeover_id,
        restore_epoch: m.restore_epoch,
    })
}

pub(crate) fn publish(root: &Path, id: &Identity) -> Result<()> {
    let mut m = Marker {
        directory_id: id.domain_id.clone(),
        domain_id: id.domain_id.clone(),
        takeover_id: id.takeover_id.clone(),
        restore_epoch: id.restore_epoch,
        profile: "normal".into(),
        schema_version: 2,
        writer_floor: 2,
        object_version: 1,
        checkpoint_version: 2,
        completion: String::new(),
    };
    m.completion = m.proof()?;
    let tmp = root.join(format!(".init-{}", random_id()));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(&serde_json::to_vec(&m).map_err(|_| Error::Domain)?)?;
    crate::stage!("before_marker_sync");
    f.sync_all()?;
    crate::stage!("after_marker_sync");
    crate::stage!("before_active_publish");
    publish_new(&tmp, &root.join("active"))?;
    crate::stage!("after_active_rename");
    directory(root)?.sync_all()?;
    crate::stage!("after_active_publish");
    Ok(())
}
