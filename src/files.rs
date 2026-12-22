//! Private local filesystem boundary. The sole writer holds a live OS lock
//! from before SQLite open through connection close, including CAS publication.
use crate::domain::Object;
use crate::types::*;
use fs2::FileExt;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Error::Storage
    }
}

pub(crate) struct Directory {
    root: PathBuf,
    lock: File,
    objects: File,
}

fn c_path(path: &Path) -> Result<CString> {
    CString::new(path.as_os_str().as_bytes()).map_err(|_| Error::Domain)
}

fn require_local(path: &Path) -> Result<()> {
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

fn directory(path: &Path) -> Result<File> {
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
        // Do not create lock files in unrelated existing directories.
        if create {
            for item in root.read_dir()? {
                if item?.file_name() != "writer.lock" {
                    return Err(Error::Domain);
                }
            }
        } else if !root.join("active").symlink_metadata()?.is_file() {
            return Err(Error::Domain);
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
        lock.try_lock_exclusive().map_err(|_| Error::Busy)?;
        let objects = root.join("objects");
        if create {
            for item in root.read_dir()? {
                if item?.file_name() != "writer.lock" {
                    return Err(Error::Domain);
                }
            }
            dir.set_permissions(fs::Permissions::from_mode(0o700))?;
            fs::DirBuilder::new().mode(0o700).create(&objects)?;
            dir.sync_all()?;
        }
        let objects = directory(&objects)?;
        if dir.metadata()?.mode() & 0o077 != 0 || dir.metadata()?.dev() != objects.metadata()?.dev()
        {
            return Err(Error::Domain);
        }
        Ok(Self {
            root,
            lock,
            objects,
        })
    }

    pub fn database(&self) -> PathBuf {
        self.root.join("core.sqlite3")
    }

    pub fn require_owned(&self) -> Result<()> {
        if !same(&self.lock, &self.root.join("writer.lock"))?
            || !same(&self.objects, &self.root.join("objects"))?
        {
            return Err(Error::Stopped);
        }
        Ok(())
    }

    pub fn complete(&self, identity: &Identity) -> Result<()> {
        let mut marker = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(self.root.join("active"))?;
        let body = serde_json::to_vec(identity).map_err(|_| Error::Domain)?;
        marker.write_all(&body)?;
        marker.sync_all()?;
        directory(&self.root)?.sync_all()?;
        Ok(())
    }

    pub fn identity(&self) -> Result<Identity> {
        let active = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.root.join("active"))?;
        if !active.metadata()?.is_file() || active.metadata()?.len() > 4096 {
            return Err(Error::Domain);
        }
        serde_json::from_reader(active).map_err(|_| Error::Domain)
    }

    fn path(&self, object: &Object) -> Result<PathBuf> {
        if object.digest.len() != 64 || !object.digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::CorruptObject);
        }
        Ok(self.root.join("objects").join(&object.digest))
    }

    pub fn read(&self, object: &Object) -> Result<Vec<u8>> {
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
        file.take(meta.len().saturating_add(1))
            .read_to_end(&mut bytes)?;
        if bytes.len() != object.length || digest(&bytes) != object.digest {
            return Err(Error::CorruptObject);
        }
        Ok(bytes)
    }

    pub fn publish(&self, object: &Object, data: &[u8]) -> Result<()> {
        self.require_owned()?;
        let path = self.path(object)?;
        if !path.try_exists()? {
            let tmp = path.with_file_name(format!(".{}.tmp", random_id()));
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&tmp)?;
            // A crash can leave private, unreferenced bytes here. No recovery
            // path treats this directory as the authority for committed data.
            file.write_all(data)?;
            file.set_permissions(fs::Permissions::from_mode(0o400))?;
            file.sync_all()?;
            drop(file);
            self.require_owned()?;
            publish_new(&tmp, &path)?;
        }
        self.read(object)?;
        self.objects.sync_all()?;
        Ok(())
    }
}

/// Never replace an existing digest. An AlreadyExists winner is subject to
/// the same length/type/digest verification as a successful new publication.
fn publish_new(from: &Path, to: &Path) -> Result<()> {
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
        if error.kind() != io::ErrorKind::AlreadyExists {
            return Err(error.into());
        }
        fs::remove_file(from)?;
    }
    Ok(())
}
