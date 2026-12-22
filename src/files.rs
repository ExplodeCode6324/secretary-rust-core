//! Private local filesystem boundary. The sole writer holds a live OS lock
//! from before SQLite open through connection close, including CAS publication.
use crate::domain::Object;
use crate::types::*;
use sha2::{Digest, Sha256};
use std::cell::OnceCell;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Error::Storage
    }
}

struct WriterLock {
    file: File,
    owner: u32,
}

impl WriterLock {
    fn acquire(file: File) -> Result<Self> {
        file.try_lock().map_err(|err| match err {
            fs::TryLockError::WouldBlock => Error::Busy,
            fs::TryLockError::Error(_) => Error::Storage,
        })?;
        Ok(Self {
            file,
            owner: std::process::id(),
        })
    }

    fn owned_here(&self) -> bool {
        self.owner == std::process::id()
    }
}

impl Drop for WriterLock {
    fn drop(&mut self) {
        // A duplicate descriptor can outlive this File. Unlock the shared
        // description explicitly, but never release a parent's lock after fork.
        if self.owned_here() {
            let _ = self.file.unlock();
        }
    }
}

pub(crate) struct Directory {
    pub(crate) root: PathBuf,
    // Drop the named lock before admitting a new directory owner.
    lock: WriterLock,
    parent: WriterLock,
    objects: File,
    db_inode: OnceCell<(u64, u64)>,
    pointer: OnceCell<(u64, u64, i64, i64)>,
}

fn c_path(path: &Path) -> Result<CString> {
    CString::new(path.as_os_str().as_bytes()).map_err(|_| Error::Domain)
}

pub(crate) fn require_local(path: &Path) -> Result<()> {
    crate::stage!("network_location");
    let name = c_path(path)?;
    let mut buf = std::mem::MaybeUninit::uninit();
    // SAFETY: name is NUL-terminated; statfs initializes buf on success.
    let info = unsafe {
        if libc::statfs(name.as_ptr(), buf.as_mut_ptr()) != 0 {
            return Err(Error::Domain);
        }
        buf.assume_init()
    };
    #[cfg(target_os = "macos")]
    let local = info.f_flags & libc::MNT_LOCAL as u32 != 0;
    #[cfg(target_os = "linux")]
    // Limit this initial backend to known local filesystems (ext, xfs,
    // btrfs, tmpfs, overlay, f2fs). Do not guess for unknown mounts.
    let local = matches!(
        info.f_type as u32,
        0xef53 | 0x58465342 | 0x9123683e | 0x01021994 | 0x794c7630 | 0xf2f52010
    );
    if !local {
        return Err(Error::Domain);
    }
    Ok(())
}

pub(crate) fn directory(path: &Path) -> Result<File> {
    Ok(OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
        .open(path)?)
}

fn same(file: &File, path: &Path) -> Result<bool> {
    let held = file.metadata()?;
    let named = path.symlink_metadata()?;
    Ok((held.dev(), held.ino()) == (named.dev(), named.ino()))
}

impl Directory {
    /// Retain duplicate descriptors without giving tests control of the locks.
    #[cfg(test)]
    pub(crate) fn retain_lock_aliases(&self) -> Result<impl Sized + use<>> {
        Ok((self.parent.file.try_clone()?, self.lock.file.try_clone()?))
    }

    pub fn acquire(path: &Path, create: bool) -> Result<Self> {
        if create && !path.try_exists()? {
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            require_local(parent)?;
            fs::DirBuilder::new().mode(0o700).create(path)?;
            File::open(parent)?.sync_all()?;
        }
        require_local(path)?;
        let dir = directory(path)?;
        let root = path.canonicalize()?;
        if !same(&dir, &root)? {
            return Err(Error::Domain);
        }
        // A renamed lock file cannot allow a second writer while the
        // first one's SQLite connection is still closing.
        let dir = WriterLock::acquire(dir)?;
        // Do not create lock files in unrelated existing directories.
        if create {
            for item in root.read_dir()? {
                if item?.file_name() != "writer.lock" {
                    return Err(Error::Domain);
                }
            }
        } else {
            // Do not even create a missing writer.lock for an unknown
            // or incompatible format. Recheck the pointer after locking.
            crate::marker::identity(&root)?;
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .mode(0o600)
            .open(root.join("writer.lock"))?;
        if !lock.metadata()?.is_file() || lock.metadata()?.nlink() != 1 {
            return Err(Error::Domain);
        }
        let lock = WriterLock::acquire(lock)?;
        let objects = root.join("objects");
        if create {
            for item in root.read_dir()? {
                if item?.file_name() != "writer.lock" {
                    return Err(Error::Domain);
                }
            }
            dir.file
                .set_permissions(fs::Permissions::from_mode(0o700))?;
            fs::DirBuilder::new().mode(0o700).create(&objects)?;
            dir.file.sync_all()?;
        }
        let objects = directory(&objects)?;
        if dir.file.metadata()?.mode() & 0o077 != 0
            || objects.metadata()?.mode() & 0o077 != 0
            || dir.file.metadata()?.dev() != objects.metadata()?.dev()
        {
            return Err(Error::Domain);
        }
        Ok(Self {
            root,
            lock,
            parent: dir,
            objects,
            db_inode: OnceCell::new(),
            pointer: OnceCell::new(),
        })
    }

    pub fn database(&self) -> PathBuf {
        self.root.join("core.sqlite3")
    }

    pub fn validate_database(&self) -> Result<()> {
        Self::validate_files(&self.root, true)
    }
    pub(crate) fn validate_path(root: &Path) -> Result<()> {
        Self::validate_files(root, false)
    }
    fn validate_files(root: &Path, cold: bool) -> Result<()> {
        let db = root.join("core.sqlite3");
        let db_meta = db.symlink_metadata().map_err(|_| Error::Domain)?;
        if !db_meta.is_file()
            || db_meta.nlink() != 1
            || db_meta.len() < 100
            || db_meta.dev() != root.metadata()?.dev()
        {
            return Err(Error::Domain);
        }
        // Reject malformed or redirected sidecars before SQLite can reset
        // them. A diagnostic reader must not scan a live writer’s WAL tail.
        for name in [
            "core.sqlite3-wal",
            "core.sqlite3-shm",
            "core.sqlite3-journal",
        ] {
            let file = root.join(name);
            let meta = match file.symlink_metadata() {
                Ok(m) => m,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e.into()),
            };
            if !meta.is_file() || meta.nlink() != 1 || meta.dev() != db_meta.dev() {
                return Err(Error::Domain);
            }
            if name.ends_with("-wal") && meta.len() > 0 {
                let mut header = [0u8; 32];
                let mut wal = OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(file)?;
                wal.read_exact(&mut header).map_err(|_| Error::Domain)?;
                let magic = u32::from_be_bytes(header[0..4].try_into().unwrap());
                let version = u32::from_be_bytes(header[4..8].try_into().unwrap());
                let size = u32::from_be_bytes(header[8..12].try_into().unwrap());
                if !matches!(magic, 0x377f0682 | 0x377f0683)
                    || version != 3007000
                    || !(512..=65536).contains(&size)
                    || !size.is_power_of_two()
                {
                    return Err(Error::Domain);
                }
                let decode = if magic == 0x377f0682 {
                    u32::from_le_bytes
                } else {
                    u32::from_be_bytes
                };
                let checksum = |mut a: u32, mut b: u32, data: &[u8]| {
                    for word in data.chunks_exact(8) {
                        a = a
                            .wrapping_add(decode(word[..4].try_into().unwrap()))
                            .wrapping_add(b);
                        b = b
                            .wrapping_add(decode(word[4..].try_into().unwrap()))
                            .wrapping_add(a);
                    }
                    (a, b)
                };
                let (mut a, mut b) = checksum(0, 0, &header[..24]);
                if header[24..28] != a.to_be_bytes() || header[28..] != b.to_be_bytes() {
                    return Err(Error::Domain);
                }
                if cold {
                    // SQLite can treat a damaged last commit as an absent
                    // transaction. Before opening the sole writer, reject a
                    // complete, current-generation frame with a bad checksum.
                    // Ignore trailing prior-generation storage after WAL
                    // reset. SQLite itself handles an incomplete final frame.
                    let mut frame = vec![0; 24 + size as usize];
                    for _ in 0..(meta.len() - 32) / frame.len() as u64 {
                        wal.read_exact(&mut frame)?;
                        if frame[8..16] != header[16..24] {
                            break;
                        }
                        (a, b) = checksum(a, b, &frame[..8]);
                        (a, b) = checksum(a, b, &frame[24..]);
                        if frame[..4] == [0; 4]
                            || frame[16..20] != a.to_be_bytes()
                            || frame[20..24] != b.to_be_bytes()
                        {
                            return Err(Error::Domain);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn pointer_tag(&self) -> Result<(u64, u64, i64, i64)> {
        let m = self.root.join("active").symlink_metadata()?;
        if !m.is_file() || m.nlink() != 1 {
            return Err(Error::Domain);
        }
        Ok((m.dev(), m.ino(), m.mtime(), m.mtime_nsec()))
    }

    pub fn bind_database(&self) -> Result<()> {
        let m = self.database().symlink_metadata()?;
        if !m.is_file() || m.nlink() != 1 {
            return Err(Error::Domain);
        }
        self.db_inode
            .set((m.dev(), m.ino()))
            .map_err(|_| Error::Domain)
    }

    pub fn require_owned(&self) -> Result<()> {
        if !self.parent.owned_here()
            || !self.lock.owned_here()
            || !same(&self.parent.file, &self.root).unwrap_or(false)
            || !same(&self.lock.file, &self.root.join("writer.lock")).unwrap_or(false)
            || !same(&self.objects, &self.root.join("objects")).unwrap_or(false)
            || self.lock.file.metadata()?.nlink() != 1
            || self.parent.file.metadata()?.mode() & 0o077 != 0
            || self.objects.metadata()?.mode() & 0o077 != 0
            || self
                .pointer
                .get()
                .is_some_and(|tag| self.pointer_tag().as_ref().ok() != Some(tag))
            || self.db_inode.get().is_some_and(|id| {
                !self
                    .database()
                    .symlink_metadata()
                    .is_ok_and(|m| m.is_file() && m.nlink() == 1 && (m.dev(), m.ino()) == *id)
            })
        {
            return Err(Error::Stopped);
        }
        Ok(())
    }

    // A negative admission guard only. It contains no command text, result,
    // receipt or source. Neither its presence nor its absence can establish
    // the outcome of a request. Only the authenticated SQLite lookup can.
    pub fn held(&self) -> Result<Option<String>> {
        self.require_owned()?;
        let path = self.root.join("reconcile");
        let f = match OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
        {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let m = f.metadata()?;
        if !m.is_file() || m.nlink() != 1 || m.len() != 64 || m.mode() & 0o077 != 0 {
            return Err(Error::Domain);
        }
        let mut value = String::new();
        f.take(65).read_to_string(&mut value)?;
        if !valid_digest(&value) {
            return Err(Error::Domain);
        }
        Ok(Some(value))
    }

    pub fn no_hold(&self) -> Result<()> {
        if self.held()?.is_some() {
            return Err(Error::Unknown);
        }
        Ok(())
    }

    pub fn hold(&self, binding: &str) -> Result<()> {
        if let Some(existing) = self.held()? {
            return if existing == binding {
                Ok(())
            } else {
                Err(Error::Unknown)
            };
        }
        let tmp = self.root.join(format!(".reconcile-{}", random_id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(binding.as_bytes())?;
        file.sync_all()?;
        self.require_owned()?;
        publish_new(&tmp, &self.root.join("reconcile"))?;
        self.parent.file.sync_all()?;
        Ok(())
    }

    pub fn release(&self, binding: &str) -> Result<()> {
        if let Some(existing) = self.held()? {
            if existing != binding {
                return Err(Error::Unknown);
            }
            fs::remove_file(self.root.join("reconcile"))?;
            self.parent.file.sync_all()?;
        }
        Ok(())
    }

    pub fn complete(&self, identity: &Identity) -> Result<()> {
        self.require_owned()?;
        crate::marker::publish(&self.root, identity)?;
        if self.identity()? != *identity {
            return Err(Error::Domain);
        }
        Ok(())
    }

    pub fn identity(&self) -> Result<Identity> {
        let tag = self.pointer_tag()?;
        let id = crate::marker::identity(&self.root)?;
        if *self.pointer.get_or_init(|| tag) != tag || self.pointer_tag()? != tag {
            return Err(Error::Domain);
        }
        Ok(id)
    }

    pub fn quarantine_corrupt(&self, object: &Object) -> Result<()> {
        self.require_owned()?;
        let path = self.path(object)?;
        if let Ok(meta) = path.symlink_metadata() {
            if !meta.is_file() || meta.nlink() != 1 {
                return Err(Error::CorruptObject);
            }
            publish_new(
                &path,
                &self
                    .root
                    .join("objects")
                    .join(format!(".damaged-{}", random_id())),
            )?;
            self.objects.sync_all()?;
        }
        Ok(())
    }

    fn path(&self, object: &Object) -> Result<PathBuf> {
        if !valid_digest(&object.digest) {
            return Err(Error::CorruptObject);
        }
        Ok(self.root.join("objects").join(&object.digest))
    }

    pub fn read(&self, object: &Object) -> Result<Vec<u8>> {
        self.read_checked(object, false)
    }

    fn read_checked(&self, object: &Object, sync_existing: bool) -> Result<Vec<u8>> {
        self.require_owned()?;
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.path(object)?)
            .map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => Error::MissingObject,
                _ => Error::CorruptObject,
            })?;
        let meta = file.metadata()?;
        if !meta.is_file()
            || meta.nlink() != 1
            || meta.dev() != self.objects.metadata()?.dev()
            || meta.len() != object.length as u64
            || !meta.permissions().readonly()
        {
            return Err(Error::CorruptObject);
        }
        let mut bytes = Vec::new();
        (&file)
            .take(meta.len().saturating_add(1))
            .read_to_end(&mut bytes)?;
        if bytes.len() != object.length || digest(&bytes) != object.digest {
            return Err(Error::CorruptObject);
        }
        if sync_existing {
            // A competing publisher may have won without completing sync.
            // Sync the same descriptor whose verified bytes will be reused.
            file.sync_all()?;
        }
        Ok(bytes)
    }

    pub fn publish(&self, object: &Object, data: &[u8]) -> Result<()> {
        self.require_owned()?;
        let path = self.path(object)?;
        let exists = match path.symlink_metadata() {
            Ok(_) => true,
            Err(e) if e.kind() == io::ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };
        let mut reuse = exists;
        if !exists {
            let tmp = path.with_file_name(format!(".{}.tmp", random_id()));
            let mut file = OpenOptions::new()
                .create_new(true)
                .read(true)
                .write(true)
                .mode(0o600)
                .open(&tmp)?;
            // A crash can leave private, unreferenced bytes here. No recovery
            // path treats this directory as the authority for committed data.
            let (a, b) = data.split_at(data.len() / 2);
            file.write_all(a)?;
            crate::stage!("temp_mid_write");
            file.write_all(b)?;
            crate::stage!("before_file_sync");
            self.require_owned()?;
            if !same(&file, &tmp)? || file.metadata()?.mode() & 0o077 != 0 {
                return Err(Error::CorruptObject);
            }
            file.set_permissions(fs::Permissions::from_mode(0o400))?;
            file.sync_all()?;
            crate::stage!("after_file_sync");
            self.require_owned()?;
            crate::stage!("before_publish");
            self.require_owned()?;
            let meta = file.metadata()?;
            if !same(&file, &tmp)?
                || meta.dev() != self.objects.metadata()?.dev()
                || !meta.is_file()
                || meta.nlink() != 1
                || meta.mode() & 0o377 != 0
                || meta.len() != object.length as u64
            {
                return Err(Error::CorruptObject);
            }
            // Verify the file itself before allowing it to claim an
            // immutable digest. A successful write is not a byte witness.
            file.rewind()?;
            let mut sha = Sha256::new();
            if io::copy(&mut file, &mut sha)? != object.length as u64
                || hex::encode(sha.finalize()) != object.digest
            {
                return Err(Error::CorruptObject);
            }
            self.require_owned()?;
            if !same(&file, &tmp)? {
                return Err(Error::CorruptObject);
            }
            reuse = !publish_new(&tmp, &path)?;
            crate::stage!("after_publish");
        }
        self.read_checked(object, reuse)?;
        crate::stage!("before_directory_sync");
        self.objects.sync_all()?;
        crate::stage!("after_directory_sync");
        crate::stage!("before_parent_sync");
        self.require_owned()?;
        self.parent.file.sync_all()?;
        crate::stage!("after_parent_sync");
        Ok(())
    }
}

/// Never replace an existing digest. An AlreadyExists winner is subject to
/// the same length/type/digest verification as a successful new publication.
pub(crate) fn publish_new(from: &Path, to: &Path) -> Result<bool> {
    let source = c_path(from)?;
    let target = c_path(to)?;
    // SAFETY: both paths remain valid C strings throughout this single syscall.
    let rc = unsafe {
        #[cfg(target_os = "macos")]
        {
            libc::renamex_np(source.as_ptr(), target.as_ptr(), libc::RENAME_EXCL)
        }
        #[cfg(target_os = "linux")]
        {
            libc::renameat2(
                libc::AT_FDCWD,
                source.as_ptr(),
                libc::AT_FDCWD,
                target.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        }
    };
    if rc != 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::AlreadyExists
            || from.extension().is_none_or(|e| e != "tmp")
        {
            return Err(error.into());
        }
        fs::remove_file(from)?;
        return Ok(false);
    }
    Ok(true)
}
