//! Append-only volumes. Opening and creating files use a pinned directory
//! descriptor. A closed name is published only after footer and directory sync.
use super::{codec::*, *};
use sha2::{Digest, Sha256};
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const HEADER: usize = 512;
pub const FOOTER: usize = 160;
const MAGIC: &[u8; 8] = b"SCTR0001";
const TAIL: &[u8; 8] = b"SEND0001";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Point {
    Open,
    Append,
    Gap,
    Seal,
    DirSync,
}
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub low: u64,
    pub high: u64,
    pub budget: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            low: 64 << 20,
            high: 128 << 20,
            budget: 1 << 20,
        }
    }
}
#[derive(Debug, Clone, Copy)]
pub struct Check {
    pub allowed: bool,
    pub rounded: Option<u64>,
    pub budget_ok: Option<bool>,
    pub space_ok: Option<bool>,
}
pub fn preflight(sample: Option<(u64, u64)>, bytes: u64, limits: Limits) -> Check {
    let mut check = Check {
        allowed: false,
        rounded: None,
        budget_ok: None,
        space_ok: None,
    };
    let Some((free, block)) = sample.filter(|s| s.1 > 0) else {
        return check;
    };
    let Some(w) = bytes.max(1).div_ceil(block).checked_mul(block) else {
        return check;
    };
    check.rounded = Some(w);
    check.budget_ok = Some(w <= limits.budget);
    if w > limits.budget {
        return check;
    }
    check.allowed = free.checked_sub(w).is_some_and(|left| left > limits.low);
    check.space_ok = Some(check.allowed);
    check
}
fn stats(dir: &File) -> io::Result<(u64, u64)> {
    let mut v = std::mem::MaybeUninit::uninit();
    // SAFETY: descriptor remains open; only success initializes the buffer.
    unsafe {
        if libc::fstatvfs(dir.as_raw_fd(), v.as_mut_ptr()) != 0 {
            return Err(io::Error::last_os_error());
        }
        let data = v.assume_init();
        #[allow(clippy::unnecessary_cast)]
        let (block, available) = (data.f_frsize as u64, data.f_bavail as u64);
        Ok((block.checked_mul(available).ok_or_else(invalid)?, block))
    }
}
fn directory(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
        .open(path)
}
pub fn sample(path: &Path) -> io::Result<(u64, u64)> {
    stats(&directory(path)?)
}
fn at(dir: &File, name: &str, create: bool) -> io::Result<File> {
    if name.contains('/') {
        return Err(invalid());
    }
    let name = CString::new(name).map_err(|_| invalid())?;
    let flags = libc::O_NOFOLLOW
        | libc::O_NONBLOCK
        | libc::O_CLOEXEC
        | if create {
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL
        } else {
            libc::O_RDONLY
        };
    // SAFETY: openat consumes a NUL-terminated relative filename; the returned
    // descriptor is transferred exactly once to the File owner.
    let file = unsafe {
        let fd = libc::openat(dir.as_raw_fd(), name.as_ptr(), flags, 0o600 as libc::c_int);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        File::from_raw_fd(fd)
    };
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 || meta.dev() != dir.metadata()?.dev() {
        return Err(invalid());
    }
    Ok(file)
}
fn ensure_same(dir: &File, path: &Path) -> io::Result<()> {
    let held = dir.metadata()?;
    let current = path.symlink_metadata()?;
    if !current.is_dir() || held.ino() != current.ino() || held.dev() != current.dev() {
        return Err(invalid());
    }
    Ok(())
}
fn make_dir(
    root: &Path,
    parent: &File,
    limits: Limits,
    shared: &Shared,
    probe: bool,
) -> io::Result<File> {
    ensure_same(parent, root)?;
    let name = c"observations";
    let path = root.join("observations");
    if !path.try_exists()? {
        // Bootstrap is itself bounded. Even creating the first directory
        // cannot consume space reserved for an authoritative transaction.
        shared
            .controls
            .check(parent, Point::Open, 8192, limits, probe, shared)?;
        // SAFETY: pinned descriptor and static single-component name.
        if unsafe { libc::mkdirat(parent.as_raw_fd(), name.as_ptr(), 0o700) } != 0 {
            return Err(io::Error::last_os_error());
        }
        shared
            .controls
            .check(parent, Point::DirSync, 4096, limits, false, shared)?;
        parent.sync_all()?;
    }
    // SAFETY: openat yields a fresh descriptor, never follows the last link.
    let dir = unsafe {
        let flags = libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_RDONLY | libc::O_DIRECTORY;
        let fd = libc::openat(parent.as_raw_fd(), name.as_ptr(), flags);
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        File::from_raw_fd(fd)
    };
    ensure_same(&dir, &path)?;
    let md = dir.metadata()?;
    if md.dev() != parent.metadata()?.dev()
        || md.mode() & 0o077 != 0
        || md.uid() != parent.metadata()?.uid()
    {
        return Err(invalid());
    }
    Ok(dir)
}

#[derive(Debug, Clone)]
pub struct Segment {
    pub path: PathBuf,
    pub boot: String,
    pub seq: u64,
    pub day: u64,
    pub bytes: u64,
    pub frames: u64,
    pub trusted: u64,
    pub sealed: bool,
    pub gap: bool,
    pub active: bool,
    pub missing_before: Option<Missing>,
    pub digest: String,
    pub previous: String,
    pub lost: u64,
    pub first: Option<u64>,
    pub last: Option<u64>,
    pub gap_digest: Option<String>,
    pub complete: bool,
    identity: Option<Identity>,
}
#[derive(Serialize, Deserialize)]
struct Header {
    identity: Identity,
    boot: String,
    seq: u64,
    day: u64,
    previous: String,
}
impl Header {
    fn build(&self) -> io::Result<[u8; HEADER]> {
        let mut buf = [0; HEADER];
        let data = serde_json::to_vec(self)?;
        if data.len() + 8 > HEADER - 32 {
            return Err(invalid());
        }
        buf[..8].copy_from_slice(MAGIC);
        buf[8..8 + data.len()].copy_from_slice(&data);
        let h = Sha256::digest(&buf[..HEADER - 32]);
        buf[HEADER - 32..].copy_from_slice(&h);
        Ok(buf)
    }
}
// A currently open segment has no persistent footer yet. Only this process
// can attest to the writer's complete prefix. Loss of this volatile mapping
// (including process death) leaves an unconfirmed tail after restart.
struct Live {
    seq: u64,
    digest: String,
    lost: u64,
    device: u64,
    inode: u64,
}
static LIVE: std::sync::LazyLock<Mutex<HashMap<String, Live>>> =
    std::sync::LazyLock::new(Default::default);
fn scan(
    path: PathBuf,
    mut file: File,
    seq: u64,
    mut consume: impl FnMut(&Piece),
) -> io::Result<Segment> {
    let size = file.metadata()?.len();
    let mut seg = Segment {
        path,
        boot: String::new(),
        seq,
        day: 0,
        bytes: size,
        frames: 0,
        trusted: 0,
        sealed: false,
        gap: true,
        active: false,
        missing_before: None,
        digest: String::new(),
        previous: String::new(),
        first: None,
        last: None,
        gap_digest: None,
        complete: false,
        identity: None,
        lost: 0,
    };
    let mut header = [0; HEADER];
    if file.read_exact(&mut header).is_err()
        || &header[..8] != MAGIC
        || Sha256::digest(&header[..HEADER - 32])[..] != header[HEADER - 32..]
    {
        return Ok(seg);
    }
    let end = header[8..HEADER - 32]
        .iter()
        .position(|v| *v == 0)
        .unwrap_or(HEADER - 40);
    let Ok(h) = serde_json::from_slice::<Header>(&header[8..8 + end]) else {
        return Ok(seg);
    };
    if h.seq != seq {
        return Ok(seg);
    }
    seg.identity = Some(h.identity);
    seg.boot = h.boot;
    seg.day = h.day;
    seg.previous = h.previous;
    seg.trusted = HEADER as u64;
    let mut sha = Sha256::new();
    sha.update(header);
    let mut frame = vec![0; FRAME_LIMIT];
    while seg.trusted < size && seg.trusted < VOLUME_LIMIT {
        if size - seg.trusted == FOOTER as u64 {
            let mut tail = [0; FOOTER];
            if file.read_exact(&mut tail).is_err() {
                break;
            }
            if &tail[..8] == TAIL {
                let n = |i| u64::from_le_bytes(tail[i..i + 8].try_into().unwrap());
                if size <= VOLUME_LIMIT
                    && tail[128..] == Sha256::digest(&tail[..128])[..]
                    && tail[80..112] == sha.clone().finalize()[..]
                    && n(24) == seg.frames
                    && seg.path.to_string_lossy().ends_with(".sealed.trace")
                {
                    seg.sealed = true;
                    seg.lost = n(32);
                    if seg.frames > 0 {
                        seg.first = Some(n(8));
                        seg.last = Some(n(16));
                    }
                    seg.complete = tail[40] == 1;
                    seg.gap_digest = Some(hex::encode(&tail[48..80]));
                    seg.gap = seg.lost != 0 || tail[40] != 1;
                    sha.update(tail);
                }
                break;
            }
            frame[..FOOTER].copy_from_slice(&tail);
            if u32::from_le_bytes(frame[..4].try_into().unwrap()) as usize != FOOTER {
                break;
            }
        } else {
            if file.read_exact(&mut frame[..4]).is_err() {
                break;
            }
            let len = u32::from_le_bytes(frame[..4].try_into().unwrap()) as usize;
            if !(OVERHEAD..=FRAME_LIMIT).contains(&len)
                || seg.trusted + len as u64 > VOLUME_LIMIT
                || file.read_exact(&mut frame[4..len]).is_err()
            {
                break;
            }
        }
        let len = u32::from_le_bytes(frame[..4].try_into().unwrap()) as usize;
        let Ok(piece) = Piece::parse(&frame[..len]) else {
            break;
        };
        consume(&piece);
        sha.update(&frame[..len]);
        seg.trusted += len as u64;
        seg.frames += 1;
    }
    seg.digest = hex::encode(sha.finalize());
    if !seg.sealed && seg.trusted == seg.bytes {
        let metadata = file.metadata()?;
        if let Some(tail) = lock(&LIVE).get(&seg.boot)
            && tail.seq == seg.seq
            && tail.digest == seg.digest
            && tail.device == metadata.dev()
            && tail.inode == metadata.ino()
        {
            seg.active = true;
            seg.lost = tail.lost;
            seg.gap = tail.lost != 0;
        }
    }
    Ok(seg)
}
fn number(name: &str) -> io::Result<u64> {
    name.split('.')
        .next()
        .and_then(|v| v.parse::<u64>().ok())
        .ok_or_else(invalid)
}

// An immutable in-memory prefix commitment for this boot. Re-reading from
// disk must reproduce it, even after the last open volume has been sealed.
// No sidecar index is trusted and no cursor contains physical coordinates.
#[derive(Clone, Default)]
pub(super) struct Proof {
    hash: Sha256,
    count: u64,
}
impl Proof {
    fn include(&mut self, seq: u64, piece: &Piece) {
        self.hash.update(seq.to_le_bytes());
        self.hash.update(piece.frame());
        self.count = self.count.saturating_add(1);
    }
    pub(super) fn read(&self, trace: &Trace, mut consume: impl FnMut(&[u8])) -> io::Result<()> {
        let path = trace.root.join("observations");
        let dir = directory(&path)?;
        let mut names = Vec::new();
        let suffix = format!(".{}.", trace.boot);
        for ent in fs::read_dir(&path)? {
            let name = ent?.file_name().into_string().map_err(|_| invalid())?;
            if !name.ends_with(".trace") || !name.contains(&suffix) {
                continue;
            }
            if names.len() >= 16384 {
                return Err(invalid());
            }
            names.push((number(&name)?, name));
        }
        ensure_same(&dir, &path)?;
        names.sort_unstable();
        // Clone before invoking user code so a reader can rotate this
        // trace or disarm the hook without holding a RefCell borrow.
        #[cfg(test)]
        let hook = trace.proof_hook.borrow().clone();
        let mut proof = Self::default();
        let mut prev = None;
        for (seq, name) in names {
            if proof.count == self.count {
                break;
            }
            // The writer may seal and rename between listing and open.
            // Only follow that exact transition for this boot and sequence.
            #[cfg(test)]
            if let Some(f) = &hook {
                f(trace, "listed", &name);
            }
            let (name, file) = match at(&dir, &name, false) {
                Ok(file) => (name, file),
                Err(e) if e.kind() == ErrorKind::NotFound && name.ends_with(".open.trace") => {
                    let sealed = format!("{seq:020}.{}.sealed.trace", trace.boot);
                    #[cfg(test)]
                    if let Some(f) = &hook {
                        f(trace, "retry", &sealed);
                    }
                    let file = at(&dir, &sealed, false)?;
                    (sealed, file)
                }
                Err(e) => return Err(e),
            };
            let seg = scan(path.join(&name), file, seq, |p| {
                if proof.count < self.count {
                    proof.include(seq, p);
                    consume(&p.bytes);
                }
            })?;
            // Recovery leaves the abandoned volume open. Traversal to its
            // successor requires a clean frame boundary and the digest link
            // below. Only the final pinned prefix can ignore a later partial
            // frame. Neither case certifies coverage across a loss.
            let usable_open = name.ends_with(".open.trace")
                && (seg.trusted == seg.bytes || proof.count == self.count);
            if seg.boot != trace.boot
                || seg.identity.as_ref() != Some(&trace.identity)
                || (!seg.sealed && !usable_open)
                || prev.is_some_and(|(n, hash): (u64, String)| {
                    n.checked_add(1) != Some(seq) || seg.previous != hash
                })
            {
                return Err(invalid());
            }
            prev = Some((seq, seg.digest));
        }
        ensure_same(&dir, &path)?;
        if proof.count != self.count || proof.hash.finalize() != self.hash.clone().finalize() {
            return Err(invalid());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Unknown,
    Administrative,
}

/// Private, host-side cursor. A directory move or change to the observed
/// boundary forces reconstruction. This cursor is never given to an executor.
#[derive(Debug, Clone)]
pub struct CatalogCursor {
    seq: u64,
    digest: String,
    name: String,
    root: PathBuf,
}

#[derive(Debug, Clone)]
pub struct CatalogPage {
    pub rows: Vec<Segment>,
    pub next: Option<CatalogCursor>,
}

// An independently verified host archive may explain an absent volume. A
// digest match on both sides is still required. It never repairs coverage.
fn explanation(prior: u64, previous: &str, row: &Segment, verified: &[Segment]) -> Missing {
    let Some(number) = prior.checked_add(1) else {
        return Missing::Unknown;
    };
    if number.checked_add(1) == Some(row.seq)
        && verified.iter().any(|p| {
            p.seq == number
                && p.sealed
                && p.previous == previous
                && p.digest == row.previous
                && !p.digest.is_empty()
                && p.identity == row.identity
        })
    {
        Missing::Administrative
    } else {
        Missing::Unknown
    }
}

fn page(
    root: &Path,
    cursor: Option<&CatalogCursor>,
    limit: usize,
    verified: &[Segment],
    mut consume: impl FnMut(&Piece),
) -> io::Result<CatalogPage> {
    if !(1..=1024).contains(&limit) {
        return Err(invalid());
    }
    let path = root.join("observations");
    let dir = directory(&path)?;
    let mut previous = String::new();
    let mut last = 0u64;
    if let Some(c) = cursor {
        if c.root != root {
            return Err(invalid());
        }
        let anchor = scan(path.join(&c.name), at(&dir, &c.name, false)?, c.seq, |_| {})?;
        if anchor.digest != c.digest {
            return Err(invalid());
        }
        previous = c.digest.clone();
        last = c.seq;
    }
    let mut names = std::collections::BTreeMap::new();
    for entry in fs::read_dir(&path)? {
        let name = entry?.file_name().into_string().map_err(|_| invalid())?;
        if !name.ends_with(".trace") {
            continue;
        }
        let seq = number(&name)?;
        if seq == 0 {
            return Err(invalid());
        }
        if seq <= last {
            continue;
        }
        if names.insert(seq, name).is_some() {
            return Err(invalid());
        }
        if names.len() > limit + 1 {
            names.pop_last();
        }
    }
    ensure_same(&dir, &path)?;
    let more = names.len() > limit;
    let mut rows = Vec::with_capacity(limit);
    let mut next = None;
    for (seq, name) in names.into_iter().take(limit) {
        let mut row = scan(path.join(&name), at(&dir, &name, false)?, seq, &mut consume)?;
        if last.checked_add(1) != Some(seq) || row.previous != previous {
            row.gap = true;
            row.missing_before = Some(explanation(last, &previous, &row, verified));
        }
        previous = row.digest.clone();
        last = seq;
        rows.push(row);
        if more && rows.len() == limit {
            next = Some(CatalogCursor {
                seq,
                digest: previous.clone(),
                name,
                root: root.into(),
            });
        }
    }
    ensure_same(&dir, &path)?;
    Ok(CatalogPage { rows, next })
}
/// Forensic host API. Pass only archive rows verified independently by the
/// administrator. Unexplained gaps stay unknown even in an otherwise valid set.
pub fn catalog_page(
    root: &Path,
    cursor: Option<&CatalogCursor>,
    limit: usize,
    verified: &[Segment],
) -> io::Result<CatalogPage> {
    page(root, cursor, limit, verified, |_| {})
}

fn visit(
    root: &Path,
    mut rows: impl FnMut(Vec<Segment>),
    mut consume: impl FnMut(&Piece),
) -> io::Result<()> {
    let mut cursor = None;
    loop {
        let p = page(root, cursor.as_ref(), 128, &[], &mut consume)?;
        rows(p.rows);
        cursor = p.next;
        if cursor.is_none() {
            return Ok(());
        }
    }
}
pub fn catalog(root: &Path) -> io::Result<Vec<Segment>> {
    let mut output = Vec::new();
    visit(root, |rows| output.extend(rows), |_| {})?;
    Ok(output)
}
pub fn entries(root: &Path) -> io::Result<Vec<serde_json::Value>> {
    let mut items = Vec::new();
    visit(
        root,
        |_| {},
        |p| {
            if p.end
                && p.index == 0
                && p.total == p.bytes.len() as u64
                && Sha256::digest(&p.bytes)[..] == p.digest
                && let Ok(val) = serde_json::from_slice(&p.bytes)
            {
                items.push(val)
            }
        },
    )?;
    Ok(items)
}

#[derive(Default)]
pub struct Control {
    pub sample: Option<(u64, u64)>,
    pub fail_sample: bool,
    pub fail_io: bool,
}
#[cfg(test)]
pub(super) type GuardHook = Arc<dyn Fn(Point, u64) -> Control + Send + Sync>;
#[cfg(test)]
pub(super) type CutHook = Arc<dyn Fn(&'static str) + Send + Sync>;
/// A copy of one writer decision, just after sampling and after preflight.
/// The callback has no return channel for a fabricated sample or decision.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct PreflightWitness {
    pub point: Point,
    pub bytes: u64,
    pub sample: Option<(u64, u64)>,
    pub real: bool,
    pub limits: Limits,
    pub probe: bool,
    pub check: Option<Check>,
}
#[cfg(test)]
pub(super) type WitnessHook = Arc<dyn Fn(PreflightWitness) + Send + Sync>;
#[derive(Default)]
pub(super) struct Controls {
    pub day: AtomicU64,
    #[cfg(test)]
    pub guard: Mutex<Option<GuardHook>>,
    #[cfg(test)]
    pub cut: Mutex<Option<CutHook>>,
    #[cfg(test)]
    pub witness: Mutex<Option<WitnessHook>>,
}
impl Controls {
    #[cfg(test)]
    pub(super) fn worker_cut(&self, stage: &'static str) {
        self.cut(stage);
    }
    fn cut(&self, _stage: &'static str) {
        #[cfg(test)]
        let hook = lock(&self.cut).clone();
        #[cfg(test)]
        if let Some(hook) = hook {
            hook(_stage);
        }
    }
    fn day(&self) -> u64 {
        match self.day.load(Ordering::Relaxed) {
            0 => now() / 86_400_000,
            n => n,
        }
    }
    fn check(
        &self,
        dir: &File,
        _point: Point,
        bytes: u64,
        limits: Limits,
        probe: bool,
        shared: &Shared,
    ) -> io::Result<()> {
        #[cfg(test)]
        let hook = lock(&self.guard).clone();
        #[cfg(test)]
        let control = hook.map(|f| f(_point, bytes)).unwrap_or_default();
        #[cfg(not(test))]
        let control = Control::default();
        let sampled = if control.fail_sample {
            None
        } else {
            control.sample.or_else(|| stats(dir).ok())
        };
        #[cfg(test)]
        let witness = lock(&self.witness).clone();
        #[cfg(test)]
        let batch = PreflightWitness {
            point: _point,
            bytes,
            sample: sampled,
            real: !control.fail_sample && control.sample.is_none() && sampled.is_some(),
            limits,
            probe,
            check: None,
        };
        // A test host can set thresholds through Trace::limits while the
        // writer is parked. Never hold a queue or limits lock at a witness.
        #[cfg(test)]
        let limits = if let Some(f) = &witness {
            f(batch);
            *lock(&shared.limits)
        } else {
            limits
        };
        let check = preflight(sampled, bytes, limits);
        #[cfg(test)]
        if let Some(f) = witness {
            f(PreflightWitness {
                limits,
                check: Some(check),
                ..batch
            });
        }
        lock(&shared.health).status.batch_bytes = check.rounded;
        if probe && sampled.is_none_or(|s| s.0 < limits.high) {
            return Err(invalid());
        }
        if !check.allowed {
            return Err(io::Error::from(ErrorKind::StorageFull));
        }
        if probe {
            let h = &mut lock(&shared.health).status;
            h.probes = h.probes.saturating_add(1);
        }
        if control.fail_io {
            return Err(io::Error::other("observation write failed"));
        }
        Ok(())
    }
}

/// Fixed-width footer arithmetic. Absence of a count and overflow both
/// make the total unprovable, even if a later batch has an exact count.
pub fn merge_loss(total: Option<u64>, batch: Option<u64>) -> Option<u64> {
    total?.checked_add(batch?)
}
struct Current {
    file: File,
    name: String,
    day: u64,
    written: u64,
    first: u64,
    last: u64,
    count: u64,
    lost: Option<u64>,
    sha: Sha256,
    gaps: Sha256,
}
pub(super) struct Writer {
    parent: Option<File>,
    dir: Option<File>,
    root: PathBuf,
    seq: u64,
    previous: String,
    open: Option<Current>,
    boot: String,
    identity: Identity,

    shared: Arc<Shared>,
}
impl Current {
    fn check(&self, path: &Path) -> io::Result<()> {
        let held = self.file.metadata()?;
        let linked = path.join(&self.name).symlink_metadata()?;
        if !linked.is_file()
            || held.nlink() != 1
            || held.dev() != linked.dev()
            || held.ino() != linked.ino()
            || held.len() != self.written
        {
            return Err(invalid());
        }
        Ok(())
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        lock(&LIVE).remove(&self.boot);
    }
}
impl Writer {
    pub fn new(root: PathBuf, boot: String, identity: Identity, shared: Arc<Shared>) -> Self {
        Self {
            parent: directory(&root).ok(),
            root,
            dir: None,
            seq: 0,
            previous: String::new(),
            open: None,
            boot,
            identity,

            shared,
        }
    }
    fn check(&self, point: Point, bytes: u64, probe: bool) -> io::Result<()> {
        ensure_same(self.parent.as_ref().ok_or_else(invalid)?, &self.root)?;
        let d = self.dir.as_ref().ok_or_else(invalid)?;
        ensure_same(d, &self.root.join("observations"))?;
        let limits = *lock(&self.shared.limits);
        self.shared
            .controls
            .check(d, point, bytes, limits, probe, &self.shared)
    }
    fn init(&mut self, probe: bool) -> io::Result<()> {
        if self.dir.is_none() {
            let limits = *lock(&self.shared.limits);
            let dir = make_dir(
                &self.root,
                self.parent.as_ref().ok_or_else(invalid)?,
                limits,
                &self.shared,
                probe,
            )?;
            let mut last = None;
            for entry in fs::read_dir(self.root.join("observations"))? {
                let name = entry?.file_name().into_string().map_err(|_| invalid())?;
                if !name.ends_with(".trace") {
                    continue;
                }
                let seq = number(&name)?;
                if last.as_ref().is_none_or(|(n, _)| *n < seq) {
                    last = Some((seq, name))
                }
            }
            if let Some((seq, name)) = last {
                let last = scan(
                    self.root.join("observations").join(&name),
                    at(&dir, &name, false)?,
                    seq,
                    |_| {},
                )?;
                if self.seq == 0 && last.boot != self.boot && !last.complete {
                    lock(&self.shared.health).status.previous_unconfirmed = true;
                }
                self.seq = self.seq.max(last.seq);
                self.previous = last.digest;
            }
            self.dir = Some(dir);
        }
        Ok(())
    }
    pub fn abandon(&mut self) {
        lock(&LIVE).remove(&self.boot);
        self.open = None;
        self.dir = None;
    }
    fn create(&mut self, probe: bool) -> io::Result<()> {
        let before = lock(&self.shared.health).status.probes;
        self.init(probe)?;
        let probe = probe && lock(&self.shared.health).status.probes == before;
        // One directory entry, a header and a margin for metadata.
        let bytes = HEADER as u64 + 8192;
        self.check(Point::Open, bytes, probe)?;
        let dir = self.dir.as_ref().ok_or_else(invalid)?;
        let day = self.shared.controls.day();
        let (file, name) = loop {
            self.seq = self.seq.checked_add(1).ok_or_else(invalid)?;
            let name = format!("{:020}.{}.open.trace", self.seq, self.boot);
            match at(dir, &name, true) {
                Ok(file) => break (file, name),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    at(dir, &name, false)?;
                    continue;
                }
                Err(e) => return Err(e),
            }
        };
        self.shared.controls.cut("create");
        let header = Header {
            identity: self.identity.clone(),
            boot: self.boot.clone(),
            seq: self.seq,
            day,
            previous: self.previous.clone(),
        }
        .build()?;
        let mut file = file;
        file.write_all(&header)?;
        file.sync_all()?;
        self.check(Point::DirSync, 4096, false)?;
        dir.sync_all()?;
        let mut sha = Sha256::new();
        sha.update(header);
        self.open = Some(Current {
            file,
            name,
            day,
            written: HEADER as u64,
            first: 0,
            last: 0,
            count: 0,
            lost: Some(0),
            sha,
            gaps: Sha256::new(),
        });
        Ok(())
    }
    pub fn seal(&mut self) -> io::Result<()> {
        if self.open.is_none() {
            return Ok(());
        }
        self.check(Point::Seal, FOOTER as u64, false)?;
        let mut cur = self.open.take().unwrap();
        lock(&LIVE).remove(&self.boot);
        cur.check(&self.root.join("observations"))?;
        let mut tail = [0; FOOTER];
        tail[..8].copy_from_slice(TAIL);
        for (i, val) in [cur.first, cur.last, cur.count, cur.lost.unwrap_or(u64::MAX)]
            .into_iter()
            .enumerate()
        {
            tail[8 + i * 8..16 + i * 8].copy_from_slice(&val.to_le_bytes());
        }
        tail[40] = u8::from(cur.lost.is_some());
        tail[48..80].copy_from_slice(&cur.gaps.clone().finalize());
        tail[80..112].copy_from_slice(&cur.sha.clone().finalize());
        let checksum = Sha256::digest(&tail[..128]);
        tail[128..].copy_from_slice(&checksum);
        cur.file.write_all(&tail)?;
        cur.written += FOOTER as u64;
        self.shared.controls.cut("write_footer");
        self.check(Point::Seal, FOOTER as u64, false)?;
        cur.file.sync_all()?;
        self.shared.controls.cut("sync_footer");
        self.check(Point::DirSync, 4096, false)?;
        let fd = self.dir.as_ref().unwrap();
        fd.sync_all()?;
        self.shared.controls.cut("sync_dir");
        cur.check(&self.root.join("observations"))?;
        let old = CString::new(cur.name.as_bytes()).map_err(|_| invalid())?;
        let new = CString::new(cur.name.replace(".open.", ".sealed.")).map_err(|_| invalid())?;
        // SAFETY: two single-component names relative to the same live fd.
        // Never overwrite another segment or redirect through a symlink.
        let raw = fd.as_raw_fd();
        #[cfg(target_os = "linux")]
        let rc = unsafe {
            libc::renameat2(raw, old.as_ptr(), raw, new.as_ptr(), libc::RENAME_NOREPLACE)
        };
        #[cfg(target_os = "macos")]
        let rc =
            unsafe { libc::renameatx_np(raw, old.as_ptr(), raw, new.as_ptr(), libc::RENAME_EXCL) };
        if rc != 0 {
            return Err(io::Error::last_os_error());
        }
        fd.sync_all()?;
        cur.sha.update(tail);
        self.previous = hex::encode(cur.sha.finalize());
        self.shared.controls.cut("catalog");
        let h = &mut lock(&self.shared.health).status;
        h.sealed = h.sealed.saturating_add(1);
        Ok(())
    }
    pub fn append(
        &mut self,
        payload: &[u8],
        seq: u64,
        lost: Option<u64>,
        probe: bool,
    ) -> io::Result<()> {
        encode(payload, FRAME_LIMIT, |piece| {
            let frame = piece.frame();
            if self.open.as_ref().is_some_and(|cur| {
                cur.day != self.shared.controls.day()
                    || cur.written + frame.len() as u64 + FOOTER as u64 > VOLUME_LIMIT
            }) {
                self.seal()?;
            }
            if self.open.is_none() {
                self.create(probe)?;
            }
            self.check(
                if lost != Some(0) {
                    Point::Gap
                } else {
                    Point::Append
                },
                frame.len() as u64,
                false,
            )?;
            let cur = self.open.as_mut().ok_or_else(invalid)?;
            cur.check(&self.root.join("observations"))?;
            let mid = frame.len() / 2;
            cur.file.write_all(&frame[..mid])?;
            self.shared.controls.cut("half_frame");
            cur.file.write_all(&frame[mid..])?;
            cur.sha.update(&frame);
            cur.written += frame.len() as u64;
            if cur.count == 0 {
                cur.first = seq;
            }
            cur.last = seq;
            cur.count += 1;
            if lost != Some(0) {
                cur.lost = merge_loss(cur.lost, lost);
                cur.gaps.update(&frame);
            }
            let metadata = cur.file.metadata()?;
            let tail = Live {
                seq: self.seq,
                digest: hex::encode(cur.sha.clone().finalize()),
                lost: cur.lost.unwrap_or(u64::MAX),
                device: metadata.dev(),
                inode: metadata.ino(),
            };
            lock(&LIVE).insert(self.boot.clone(), tail);
            lock(&self.shared.accepted).include(self.seq, &piece);
            let h = &mut lock(&self.shared.health).status;
            h.bytes = h.bytes.saturating_add(frame.len() as u64);
            h.written = h.written.saturating_add(1);
            Ok(())
        })
    }
}
