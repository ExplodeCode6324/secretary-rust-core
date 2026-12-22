//! WP04-C rows c20–c31: codec, streaming segments, UTC rotation, queue and
//! interrupted seals (docs/architecture/acceptance/decisions/WP04-C.en.md).
//!
//! One #[test] per CSV record, named from its first nine columns. Every test
//! runs on its own disposable private domain under `WP04_TEST_ROOT` (if set)
//! or the OS temp dir. Business state is created and read only through
//! production entries; trace files are inspected read-only (`catalog`,
//! `entries`, raw bytes) and damaged only on disposable copies with the store
//! closed. c26 and the stderr variants run the production writer in a child
//! (this test binary, `--exact`); c26 SIGKILLs the child while the worker is
//! parked at the named writer stage and checks for signal 9.
//!
use crate::trace::*;
use crate::{Credentials, Error, Receipt, Store};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt, symlink};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const D0: u64 = 20_000;
const CAP: u64 = VOLUME_LIMIT - FOOTER as u64;
const MIN_PAD: usize = OVERHEAD + 32;
const LIMIT: Duration = Duration::from_secs(60);
const CANARY: &str = "WP04-ROT-CANARY-5c1e";
const CHILD: &str = "WP04_ROT_CHILD";
const CHILD_DIR: &str = "WP04_ROT_DIR";
const TAG: &str = "WP04-ROT ";

// ------------------------------------------------------------------ cases

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Profile {
    Normal,
    Fixture,
}

struct Case {
    name: &'static str,
    profile: Profile,
    ev: Option<PathBuf>,
}

impl Case {
    fn new(name: &'static str, profile: Profile, variant: &str) -> Case {
        let p = format!("{profile:?}").to_lowercase();
        assert!(
            name.contains(&format!("_{variant}_")) && name.ends_with(&format!("_c_{p}_wp04")),
            "{name}: template mapping does not match variant {variant} / {p}"
        );
        let ev = std::env::var_os("WP04_EVIDENCE_DIR")
            .filter(|_| std::env::var_os(CHILD).is_none())
            .map(|root| {
                let label = |k: &str, d: String| std::env::var(k).unwrap_or(d);
                let base = PathBuf::from(root)
                    .join(label("WP04_CANDIDATE", "uncommitted".into()))
                    .join(label("WP04_RUN", format!("run-{}", std::process::id())))
                    .join(name);
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(&base)
                    .unwrap();
                (1..)
                    .map(|n| base.join(format!("{n:03}")))
                    .find(|p| fs::DirBuilder::new().mode(0o700).create(p).is_ok())
                    .unwrap()
            });
        Case { name, profile, ev }
    }

    fn note(&self, kind: &str, data: Value) {
        if let Some(d) = &self.ev {
            let line = json!({ "test": self.name, "kind": kind, "data": data });
            let _ = OpenOptions::new()
                .create(true)
                .append(true)
                .mode(0o600)
                .open(d.join("events.jsonl"))
                .and_then(|mut f| writeln!(f, "{line}"));
        }
    }

    fn fail(&self, msg: &str) -> ! {
        if let Some(d) = &self.ev {
            let _ = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(d.join("first_error.txt"))
                .and_then(|mut f| writeln!(f, "{}: {msg}", self.name));
        }
        panic!("{}: {msg}", self.name)
    }
}

macro_rules! ensure {
    ($c:expr, $cond:expr, $($fmt:tt)+) => {
        if !$cond { $c.fail(&format!($($fmt)+)) }
    };
}

trait Must<T> {
    fn must(self, c: &Case, what: &str) -> T;
}
impl<T, E: std::fmt::Debug> Must<T> for Result<T, E> {
    fn must(self, c: &Case, what: &str) -> T {
        self.unwrap_or_else(|e| c.fail(&format!("{what}: {e:?}")))
    }
}
impl<T> Must<T> for Option<T> {
    fn must(self, c: &Case, what: &str) -> T {
        self.unwrap_or_else(|| c.fail(&format!("{what}: missing")))
    }
}

macro_rules! cases {
    ($row:ident { $($name:ident: $p:ident $v:literal,)* }) => {$(
        #[test]
        fn $name() { $row(&Case::new(stringify!($name), Profile::$p, $v), $v) }
    )*};
}

// ----------------------------------------------------------------- domain

struct Dom<'c> {
    c: &'c Case,
    root: PathBuf,
    creds: Credentials,
    store: Option<Store>,
    tmp: Option<tempfile::TempDir>,
}

impl<'c> Dom<'c> {
    fn new(c: &'c Case) -> Self {
        let b = tempfile::Builder::new().prefix("wp04-rot-").to_owned();
        let tmp = match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
            Some(r) => b.tempdir_in(r),
            None => b.tempdir(),
        }
        .must(c, "private temp dir");
        let root = tmp.path().join("domain");
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .must(c, "domain dir");
        let (store, creds) = Store::create(&root).must(c, "Store::create");
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(tmp.path().join("creds.json"))
            .and_then(|mut f| f.write_all(&serde_json::to_vec(&creds).unwrap()))
            .must(c, "private creds");
        let d = Dom {
            c,
            root,
            creds,
            store: Some(store),
            tmp: Some(tmp),
        };
        d.setup();
        d
    }

    /// Child side: the parent created the domain and closed it.
    fn attach(c: &'c Case, root: PathBuf) -> Self {
        let creds = serde_json::from_slice(
            &fs::read(root.parent().unwrap().join("creds.json")).must(c, "creds"),
        )
        .must(c, "creds json");
        let store = Store::open(&root).must(c, "child Store::open");
        let d = Dom {
            c,
            root,
            creds,
            store: Some(store),
            tmp: None,
        };
        d.setup();
        d
    }

    fn setup(&self) {
        let proof = (self.c.profile == Profile::Fixture).then_some(Isolation {
            storage: true,
            credentials: true,
            session: true,
            target: true,
            until_ms: u64::MAX,
            revision: 1,
        });
        self.t().configure(proof).must(self.c, "configure profile");
        ensure!(self.c, self.t().flush(), "flush after configure");
    }

    fn store(&self) -> &Store {
        self.store.as_ref().must(self.c, "store open")
    }
    fn t(&self) -> &Trace {
        self.store().trace()
    }
    fn tmp(&self) -> &Path {
        self.root.parent().unwrap()
    }
    fn obs(&self) -> PathBuf {
        self.root.join("observations")
    }
    fn shutdown(&mut self) {
        self.store = None;
    }
    fn open_only(&mut self) {
        self.store = None;
        self.store = Some(Store::open(&self.root).must(self.c, "Store::open"));
    }
    fn reopen(&mut self) {
        self.open_only();
        self.setup();
    }

    fn append(&self, key: &str) -> Receipt {
        let p = self
            .store()
            .authenticate(&self.creds.p)
            .must(self.c, "authenticate p");
        p.append(key, &text(key), None)
            .must(self.c, &format!("append {key}"))
    }
    fn tx_head(&self) -> u64 {
        self.store()
            .status()
            .must(self.c, "business status")
            .tx_head
    }

    fn segs(&self) -> Vec<Segment> {
        let mut v = catalog(&self.root).must(self.c, "catalog");
        v.sort_by(|a, b| (&a.boot, a.seq).cmp(&(&b.boot, b.seq)));
        v
    }
    fn of_boot(&self, boot: &str) -> Vec<Segment> {
        self.segs().into_iter().filter(|s| s.boot == boot).collect()
    }
    fn mine(&self) -> Vec<Segment> {
        self.of_boot(&self.t().boot().to_string())
    }
    fn cur(&self) -> Segment {
        self.mine().pop().must(self.c, "current segment")
    }
    fn seg(&self, id: &SegId) -> Segment {
        self.segs()
            .into_iter()
            .find(|s| s.boot == id.0 && s.seq == id.1)
            .must(self.c, "segment by (boot, seq)")
    }
    fn frames(&self) -> Vec<Value> {
        entries(&self.root).must(self.c, "entries")
    }

    /// Regular files in the observation directory keyed by `(dev, ino)` so
    /// atomic `.open.trace` -> `.sealed.trace` renames preserve identity.
    fn snap(&self) -> BTreeMap<InoKey, (PathBuf, u64, String)> {
        files(&self.obs())
            .into_iter()
            .map(|p| {
                let key = ino_of(self.c, &p);
                let b = fs::read(&p).must(self.c, "read segment");
                (key, (p, b.len() as u64, sha(&b)))
            })
            .collect()
    }

    /// Every file in `before` survives by `(dev, ino)`; only `grow` may gain
    /// bytes, and then only as an append to its earlier contents.
    fn kept(&self, before: &BTreeMap<InoKey, (PathBuf, u64, String)>, grow: &[SegId]) {
        let now: BTreeMap<InoKey, PathBuf> = files(&self.obs())
            .into_iter()
            .map(|p| (ino_of(self.c, &p), p))
            .collect();
        let grow_inos: BTreeSet<InoKey> = self
            .segs()
            .into_iter()
            .filter(|s| grow.iter().any(|g| g.0 == s.boot && g.1 == s.seq))
            .map(|s| ino_of(self.c, &s.path))
            .collect();
        for (ino, (old_path, len, digest)) in before {
            let cur_path = now.get(ino).unwrap_or_else(|| {
                self.c
                    .fail(&format!("{} lost (ino {ino:?})", old_path.display()))
            });
            let b = fs::read(cur_path).unwrap_or_else(|e| {
                self.c
                    .fail(&format!("{} unreadable: {e}", cur_path.display()))
            });
            let ok = if grow_inos.contains(ino) {
                b.len() as u64 >= *len && sha(&b[..*len as usize]) == *digest
            } else {
                b.len() as u64 == *len && sha(&b) == *digest
            };
            ensure!(
                self.c,
                ok,
                "{} (now {}) rewritten (was {len} B, now {} B)",
                old_path.display(),
                cur_path.display(),
                b.len()
            );
        }
    }

    /// Per segment: on-disk length, cap, trusted tail and seal consistency.
    fn audit(&self, skip: &[&Path]) {
        let c = self.c;
        let mut ids = BTreeSet::new();
        for s in self
            .segs()
            .iter()
            .filter(|s| !skip.contains(&s.path.as_path()))
        {
            let d = s.path.display();
            ensure!(
                c,
                s.path.parent() == Some(self.obs().as_path()),
                "{d} outside observations"
            );
            ensure!(
                c,
                s.path.extension().is_some_and(|e| e == "trace"),
                "{d} not .trace"
            );
            ensure!(
                c,
                ids.insert((s.boot.clone(), s.seq)),
                "{d} reuses ordinal {}",
                s.seq
            );
            ensure!(
                c,
                flen(&s.path) == s.bytes,
                "{d} length {} != catalog {}",
                flen(&s.path),
                s.bytes
            );
            ensure!(
                c,
                s.bytes <= VOLUME_LIMIT && s.trusted <= s.bytes,
                "{d} over cap or tail"
            );
            if s.sealed {
                ensure!(
                    c,
                    s.trusted + FOOTER as u64 == s.bytes,
                    "{d} sealed but footer misplaced"
                );
            } else if s.trusted < s.bytes {
                ensure!(c, s.gap, "{d} untrusted tail without gap");
            }
        }
    }

    /// Only segment files exist: no independent catalog log, no compressed copies.
    fn only_traces(&self) {
        for p in files(&self.obs()) {
            ensure!(
                self.c,
                p.extension().is_some_and(|e| e == "trace"),
                "foreign file {}",
                p.display()
            );
        }
    }
}

type SegId = (String, u64);
type InoKey = (u64, u64);

fn seg_id(s: &Segment) -> SegId {
    (s.boot.clone(), s.seq)
}
fn ino_of(c: &Case, p: &Path) -> InoKey {
    let m = fs::symlink_metadata(p).must(c, "stat segment");
    (m.dev(), m.ino())
}

fn text(key: &str) -> String {
    format!("wp04 rotation sample {key} {CANARY}")
}
fn sha(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}
fn flen(p: &Path) -> u64 {
    fs::symlink_metadata(p).map(|m| m.len()).unwrap_or(0)
}
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    v.retain(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file()));
    v.sort();
    v
}
fn rows(v: &[Segment]) -> Vec<String> {
    v.iter()
        .map(|s| {
            format!(
                "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                s.path.display(),
                s.boot,
                s.seq,
                s.day,
                s.bytes,
                s.frames,
                s.trusted,
                s.sealed,
                s.gap,
                s.digest
            )
        })
        .collect()
}
fn str_of<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k)?.as_str()
}
/// Decoded frames correlated to one business transaction.
fn appended(frames: &[Value], tx: u64) -> usize {
    frames
        .iter()
        .filter(|f| {
            str_of(f, "operation") == Some("append")
                && f.get("tx_seq").and_then(Value::as_u64) == Some(tx)
        })
        .count()
}
fn is_gap_val(f: &Value) -> bool {
    ["stage", "operation"]
        .iter()
        .any(|k| str_of(f, k).is_some_and(|s| s.contains("gap")))
}
/// Gap details are ordinary frames whose stage or operation names a gap.
fn gaps(frames: &[Value]) -> usize {
    frames.iter().filter(|f| is_gap_val(f)).count()
}

struct RawFrame {
    seg: SegId,
    offset: u64,
    len: usize,
    item: [u8; 16],
    index: u64,
    is_pad: bool,
    is_gap: bool,
    raw_bytes: Vec<u8>,
    val: Value,
}

/// Independently scans every trusted physical frame in `catalog` order.
fn raw_frames(c: &Case, root: &Path) -> Vec<RawFrame> {
    let mut out = Vec::new();
    for seg in catalog(root).must(c, "catalog") {
        if seg.trusted == 0 {
            ensure!(
                c,
                seg.frames == 0,
                "segment {:?} has frames without trusted bytes",
                seg_id(&seg)
            );
            continue;
        }
        let b = fs::read(&seg.path).must(c, "read raw segment");
        ensure!(
            c,
            seg.trusted <= b.len() as u64,
            "trusted tail exceeds file size"
        );
        let sid = seg_id(&seg);
        let mut off = HEADER as u64;
        let mut count = 0u64;
        while off < seg.trusted {
            let start = off as usize;
            ensure!(
                c,
                start + 4 <= seg.trusted as usize,
                "truncated frame header at {sid:?}@{off}"
            );
            let len = u32::from_le_bytes(b[start..start + 4].try_into().unwrap()) as usize;
            ensure!(
                c,
                (OVERHEAD..=FRAME_LIMIT).contains(&len) && off + len as u64 <= seg.trusted,
                "invalid frame len {len} at {sid:?}@{off}"
            );
            let raw = &b[start..start + len];
            ensure!(
                c,
                Sha256::digest(&raw[..len - 32])[..] == raw[len - 32..],
                "frame checksum mismatch at {sid:?}@{off}"
            );
            let end = raw[4];
            let item: [u8; 16] = raw[5..21].try_into().unwrap();
            let index = u64::from_le_bytes(raw[21..29].try_into().unwrap());
            let total = u64::from_le_bytes(raw[29..37].try_into().unwrap());
            let digest = &raw[37..69];
            let payload = &raw[69..len - 32];
            ensure!(
                c,
                end == 1 && index == 0 && total == payload.len() as u64,
                "unexpected piece framing at {sid:?}@{off}"
            );
            ensure!(
                c,
                Sha256::digest(payload)[..] == *digest,
                "payload digest mismatch at {sid:?}@{off}"
            );
            let is_pad = payload.len() >= 15
                && &payload[..15] == br#"{"stage":"pad"}"#
                && payload[15..].iter().all(|&x| x == b' ');
            let val: Value = serde_json::from_slice(payload).must(c, "parse frame json");
            out.push(RawFrame {
                seg: sid.clone(),
                offset: off,
                len,
                item,
                index,
                is_pad,
                is_gap: is_gap_val(&val),
                raw_bytes: raw.to_vec(),
                val,
            });
            off += len as u64;
            count += 1;
        }
        ensure!(
            c,
            off == seg.trusted && count == seg.frames,
            "segment {sid:?} frame count {count} != catalog {}",
            seg.frames
        );
    }
    out
}

/// Independently audits physical frame identity, 1-to-1 `entries` decoding,
/// expected padding frames (count, segment, length, optional exact offset),
/// and per-boot uniqueness + strictly increasing `detail_seq` of non-pad/gap frames.
fn audit_frames(c: &Case, d: &Dom, expected_pads: &[(SegId, usize, Option<u64>)]) -> Vec<RawFrame> {
    let raw = raw_frames(c, &d.root);
    let decoded = d.frames();
    let mut items = BTreeSet::new();
    let mut locs = BTreeSet::new();
    for f in &raw {
        ensure!(
            c,
            items.insert((f.item, f.index)),
            "duplicate physical frame identity at {:?}@{}",
            f.seg,
            f.offset
        );
        ensure!(
            c,
            locs.insert((f.seg.clone(), f.offset)),
            "duplicate physical location {:?}@{}",
            f.seg,
            f.offset
        );
    }
    ensure!(
        c,
        decoded.len() == raw.len(),
        "entries read {} frames, physical has {}",
        decoded.len(),
        raw.len()
    );
    for (i, (dv, rf)) in decoded.iter().zip(&raw).enumerate() {
        ensure!(
            c,
            dv == &rf.val,
            "entries[{i}] mismatch at {:?}@{}",
            rf.seg,
            rf.offset
        );
    }
    let actual_pads: Vec<&RawFrame> = raw.iter().filter(|f| f.is_pad).collect();
    ensure!(
        c,
        actual_pads.len() == expected_pads.len(),
        "pad count {} != expected {}",
        actual_pads.len(),
        expected_pads.len()
    );
    for (i, (got, (exp_seg, exp_len, exp_off))) in actual_pads.iter().zip(expected_pads).enumerate()
    {
        ensure!(
            c,
            &got.seg == exp_seg && got.len == *exp_len,
            "pad[{i}] at {:?} len {} != expected {:?} len {}",
            got.seg,
            got.len,
            exp_seg,
            exp_len
        );
        if let Some(off) = exp_off {
            ensure!(
                c,
                got.offset == *off,
                "pad[{i}] offset {} != expected {off}",
                got.offset
            );
        }
        ensure!(
            c,
            got.val == json!({"stage": "pad"}),
            "pad[{i}] decoded value {}",
            got.val
        );
    }
    let mut last_seq: BTreeMap<String, u64> = BTreeMap::new();
    let mut last_gap_seq: BTreeMap<String, u64> = BTreeMap::new();
    let mut seen_non_pad: BTreeSet<(String, String)> = BTreeSet::new();
    for f in raw.iter().filter(|f| !f.is_pad) {
        let seq = f
            .val
            .get("detail_seq")
            .and_then(Value::as_u64)
            .must(c, "non-pad detail_seq");
        if let Some(prev) = last_seq.insert(f.seg.0.clone(), seq) {
            ensure!(
                c,
                seq > prev,
                "non-pad detail_seq regressed in boot {}: {prev} -> {seq}",
                f.seg.0
            );
        }
        ensure!(
            c,
            seen_non_pad.insert((f.seg.0.clone(), f.val.to_string())),
            "duplicate non-pad frame in boot {} at {:?}@{}",
            f.seg.0,
            f.seg,
            f.offset
        );
        if f.is_gap {
            if let Some(prev) = last_gap_seq.insert(f.seg.0.clone(), seq) {
                ensure!(
                    c,
                    seq > prev,
                    "gap detail_seq regressed in boot {}: {prev} -> {seq}",
                    f.seg.0
                );
            }
        }
    }
    raw
}

/// Verifies a sealed segment's `gap_digest` against SHA-256 of its raw gap frames.
fn verify_gap_digest(c: &Case, raw: &[RawFrame], seg: &Segment) {
    if !seg.sealed {
        return;
    }
    let sid = seg_id(seg);
    let mut h = Sha256::new();
    for f in raw.iter().filter(|f| f.seg == sid && f.is_gap) {
        h.update(&f.raw_bytes);
    }
    let want = hex::encode(h.finalize());
    ensure!(
        c,
        seg.gap_digest.as_deref() == Some(want.as_str()),
        "segment {sid:?} gap_digest {:?} != {want}",
        seg.gap_digest
    );
}

fn flip(c: &Case, p: &Path, at: u64) {
    let mut b = fs::read(p).must(c, "read for damage");
    b[at as usize] ^= 0x5a;
    fs::write(p, b).must(c, "write damage");
}

/// Fresh segment on forced day D0 holding one boundary frame.
fn start(d: &Dom) -> Segment {
    let t = d.t();
    t.set_day(D0);
    ensure!(d.c, t.rotate() && t.flush(), "rotate before start");
    ensure!(d.c, t.mark() && t.flush(), "boundary frame");
    let s = d.cur();
    ensure!(
        d.c,
        s.day == D0 && !s.sealed && s.frames >= 1,
        "fresh segment day {} frames {}",
        s.day,
        s.frames
    );
    s
}

/// Enqueues padding frames summing to exactly `total` bytes, returning their sizes.
fn pads(d: &Dom, total: u64) -> Vec<usize> {
    if total == 0 {
        return Vec::new();
    }
    let t = d.t();
    let n = total.div_ceil(FRAME_LIMIT as u64);
    let (base, extra) = (total / n, total % n);
    ensure!(
        d.c,
        base >= MIN_PAD as u64,
        "cannot split {total} B into legal frames"
    );
    let batch = (t.ready().queue / 2).max(1) as u64;
    let mut sizes = Vec::with_capacity(n as usize);
    for i in 0..n {
        let sz = (base + u64::from(i < extra)) as usize;
        ensure!(d.c, t.pad(sz), "pad {i} dropped");
        sizes.push(sz);
        if (i + 1) % batch == 0 {
            ensure!(d.c, t.flush(), "flush during fill");
        }
    }
    ensure!(d.c, t.flush(), "flush after fill");
    sizes
}

/// Fills segment `id` to exactly `target` bytes without rotating, returning pad sizes.
fn fill_to(d: &Dom, id: &SegId, target: u64) -> Vec<usize> {
    let s = d.seg(id);
    let sizes = pads(d, target - flen(&s.path));
    let cur = d.cur();
    ensure!(
        d.c,
        seg_id(&cur) == *id && flen(&cur.path) == target,
        "fill landed at {} B",
        flen(&cur.path)
    );
    sizes
}

// ------------------------------------------------------------ worker hold

#[derive(Default)]
struct Gate {
    armed: Option<&'static str>,
    held: bool,
    open: bool,
}

/// Parks the worker inside the cut callback at `stage`. Dropping releases it.
struct Hold(Arc<(Mutex<Gate>, Condvar)>);

impl Hold {
    fn install(t: &Trace, stage: &'static str) -> Hold {
        let g = Arc::new((
            Mutex::new(Gate {
                armed: Some(stage),
                ..Gate::default()
            }),
            Condvar::new(),
        ));
        let k = g.clone();
        t.cut(Some(Arc::new(move |s: &'static str| {
            let (m, cv) = &*k;
            let mut st = m.lock().unwrap();
            if st.armed == Some(s) {
                st.armed = None;
                st.held = true;
                cv.notify_all();
                drop(cv.wait_while(st, |st| !st.open).unwrap());
            }
        })));
        Hold(g)
    }
    fn wait(&self, c: &Case) {
        let (m, cv) = &*self.0;
        let (st, _) = cv
            .wait_timeout_while(m.lock().unwrap(), LIMIT, |st| !st.held)
            .unwrap();
        ensure!(c, st.held, "worker never reached the cut");
    }
    fn release(&self) {
        let (m, cv) = &*self.0;
        m.lock().unwrap().open = true;
        cv.notify_all();
    }
}
impl Drop for Hold {
    fn drop(&mut self) {
        self.release();
    }
}

fn flood(t: &Trace, n: usize) -> usize {
    (0..n).filter(|_| !t.mark()).count()
}

/// Fails the first `times` guards at `at` after the guard check (race after check).
fn fail_at(t: &Trace, at: Point, times: usize) -> Arc<AtomicUsize> {
    let n = Arc::new(AtomicUsize::new(0));
    let k = n.clone();
    t.control(Some(Arc::new(move |p: Point, _b: u64| {
        if p == at && k.fetch_add(1, SeqCst) < times {
            Control {
                fail_io: true,
                ..Default::default()
            }
        } else {
            Control::default()
        }
    })));
    n
}

/// Restores a directory mode on drop so cleanup works after a failure.
struct Mode(PathBuf);
impl Mode {
    fn set(c: &Case, p: &Path, mode: u32) -> Mode {
        ensure!(
            c,
            unsafe { libc::geteuid() } != 0,
            "read-only media cannot be produced as root"
        );
        fs::set_permissions(p, fs::Permissions::from_mode(mode)).must(c, "chmod");
        Mode(p.to_path_buf())
    }
}
impl Drop for Mode {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700));
    }
}

// ------------------------------------------------------------ child runs

fn child_root(name: &str) -> Option<PathBuf> {
    (std::env::var(CHILD).ok()? == name)
        .then(|| PathBuf::from(std::env::var_os(CHILD_DIR).unwrap()))
}

fn say(kind: &str, data: Value) {
    let mut o = io::stdout().lock();
    let _ = writeln!(o, "\n{TAG}{}", json!({ "kind": kind, "data": data }));
    let _ = o.flush();
}

struct Kid {
    child: Child,
    _stdin: Option<ChildStdin>,
    pid: u32,
    reaped: bool,
    rx: mpsc::Receiver<Value>,
    log: Arc<Mutex<Vec<u8>>>,
}

impl Kid {
    /// Runs this test in a child on `root`. With `broken_stderr` the read end
    /// of its stderr pipe is closed at once, so every stderr write fails.
    /// Takes `stdin` out of `Child` immediately so `Child::wait()` never closes
    /// the write end before `SIGKILL` is delivered and the child is reaped.
    fn spawn(c: &Case, root: &Path, broken_stderr: bool) -> Kid {
        let test = match module_path!().split_once("::") {
            Some((_, rest)) => format!("{rest}::{}", c.name),
            None => c.name.to_string(),
        };
        let mut child = Command::new(std::env::current_exe().must(c, "current_exe"))
            .args([test.as_str(), "--exact", "--nocapture", "--test-threads=1"])
            .env(CHILD, c.name)
            .env(CHILD_DIR, root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .must(c, "spawn child");
        let pid = child.id();
        let stdin = child.stdin.take();
        let log = Arc::new(Mutex::new(Vec::new()));
        let err = child.stderr.take().unwrap();
        if broken_stderr {
            drop(err);
        } else {
            let l = log.clone();
            thread::spawn(move || {
                let mut v = Vec::new();
                let _ = BufReader::new(err).read_to_end(&mut v);
                l.lock().unwrap().extend(v);
            });
        }
        let (tx, rx) = mpsc::channel();
        let out = child.stdout.take().unwrap();
        let l = log.clone();
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                l.lock()
                    .unwrap()
                    .extend(line.as_bytes().iter().chain(b"\n"));
                if let Some(v) = line
                    .strip_prefix(TAG)
                    .and_then(|s| serde_json::from_str(s).ok())
                {
                    let _ = tx.send(v);
                }
            }
            let _ = tx.send(json!({ "kind": "eof" }));
        });
        Kid {
            child,
            _stdin: stdin,
            pid,
            reaped: false,
            rx,
            log,
        }
    }

    fn next(&mut self, c: &Case, kind: &str) -> Value {
        loop {
            match self.rx.recv_timeout(LIMIT) {
                Ok(v) if v["kind"] == kind => {
                    c.note(&format!("child_{kind}"), v["data"].clone());
                    return v["data"].clone();
                }
                Ok(v) if v["kind"] == "missed" => {
                    c.note("child_missed", v["data"].clone());
                    self.die(c, &format!("child missed cut before {kind}: {}", v["data"]))
                }
                Ok(v) if v["kind"] == "eof" => {
                    let st = self.child.try_wait().ok().flatten();
                    self.die(
                        c,
                        &format!("child exited unexpectedly (eof, status={st:?}) before {kind}"),
                    )
                }
                Ok(_) => {}
                Err(_) => self.die(c, &format!("timeout before child {kind}")),
            }
        }
    }

    fn die(&self, c: &Case, msg: &str) -> ! {
        let log = String::from_utf8_lossy(&self.log.lock().unwrap()).into_owned();
        c.note("child_output", json!(log));
        c.fail(&format!("{msg}; child output:\n{log}"))
    }

    fn kill9(mut self, c: &Case) {
        ensure!(
            c,
            matches!(self.child.try_wait(), Ok(None)),
            "child pid {} not parked at kill",
            self.pid
        );
        self.child.kill().must(c, "SIGKILL");
        let st = self.child.wait().must(c, "reap");
        self.reaped = true;
        drop(self._stdin.take());
        c.note(
            "child_exit",
            json!({ "pid": self.pid, "signal": st.signal(), "code": st.code() }),
        );
        ensure!(
            c,
            st.signal() == Some(9) && st.code().is_none(),
            "expected signal 9 for pid {}, got {st:?}",
            self.pid
        );
    }

    fn succeed(mut self, c: &Case) -> Value {
        let done = self.next(c, "done");
        self.next(c, "eof");
        let st = self.child.wait().must(c, "reap");
        self.reaped = true;
        drop(self._stdin.take());
        if !st.success() {
            self.die(c, &format!("child exit {st:?}"));
        }
        done
    }
}
impl Drop for Kid {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.child.kill();
            let _ = self.child.wait();
            self.reaped = true;
        }
        drop(self._stdin.take());
    }
}

// =================================================================== c20

/// Startup, degradation, retry, recovery with no reader. Returns the
/// correlations that must survive shutdown.
fn lifecycle(d: &Dom) -> Value {
    let (c, t) = (d.c, d.t());
    let r = t.ready();
    ensure!(
        c,
        r.fixture == (c.profile == Profile::Fixture) && !r.output,
        "ready profile"
    );
    ensure!(
        c,
        r.boot == t.boot() && r.volume == VOLUME_LIMIT && r.frame == FRAME_LIMIT,
        "ready limits"
    );
    ensure!(
        c,
        r.version >= 1 && r.queue > 0 && !r.modules.is_empty(),
        "ready manifest"
    );
    let h0 = t.status();
    ensure!(c, !h0.impaired && h0.written > 0, "healthy start");

    let r1 = d.append("c20-1");
    ensure!(c, t.flush(), "flush r1");
    let f = d.frames();
    ensure!(c, appended(&f, r1.tx_seq) >= 1, "append frame for r1");
    let fixture_seen = f
        .iter()
        .any(|e| e.get("fixture") == Some(&Value::Bool(true)));
    ensure!(
        c,
        fixture_seen == (c.profile == Profile::Fixture),
        "fixture frames present={fixture_seen}"
    );
    if c.profile == Profile::Fixture {
        let has_meta = f.iter().any(|e| {
            e.get("fixture") == Some(&Value::Bool(true))
                && ["decision", "subject", "source"]
                    .iter()
                    .any(|k| e.get(k).is_some_and(|v| !v.is_null()))
        });
        ensure!(c, has_meta, "fixture detail fields absent");
    }

    let failed = seg_id(&d.cur());
    let hits = fail_at(t, Point::Append, usize::MAX);
    ensure!(
        c,
        t.mark() && !t.flush(),
        "write failure must report unhealthy"
    );
    let h1 = t.status();
    ensure!(
        c,
        hits.load(SeqCst) >= 1 && h1.impaired && h1.alerts > h0.alerts,
        "impaired with alert"
    );
    ensure!(
        c,
        h1.first.is_some() && h1.last.is_some(),
        "first and latest error kept"
    );
    let tx = d.tx_head();
    let r2 = d.append("c20-2");
    ensure!(
        c,
        r2.tx_seq == tx + 1,
        "business commits while observation is impaired"
    );

    t.control(None);
    ensure!(c, t.recover() && t.flush(), "probe recovers");
    let h2 = t.status();
    ensure!(
        c,
        !h2.impaired && h2.probes == h1.probes + 1,
        "exactly one probe"
    );
    let r3 = d.append("c20-3");
    ensure!(c, t.flush(), "flush r3");
    let f = d.frames();
    ensure!(
        c,
        appended(&f, r3.tx_seq) >= 1 && seg_id(&d.cur()) != failed,
        "fresh segment after recovery"
    );
    ensure!(
        c,
        f.iter().all(|e| !e.to_string().contains(CANARY)),
        "body in decoded frame"
    );
    for p in files(&d.obs()) {
        let b = fs::read(&p).must(c, "raw segment");
        ensure!(
            c,
            !b.windows(CANARY.len()).any(|w| w == CANARY.as_bytes()),
            "body bytes in {}",
            p.display()
        );
    }
    json!({ "boot": t.boot(), "failed_seq": failed.1, "r1": r1.tx_seq, "r3": r3.tx_seq })
}

/// After shutdown: persisted frames, an unsealed failed segment, a sealed tail,
/// then a new boot that commits again.
fn after_lifecycle(c: &Case, d: &mut Dom, s: &Value) {
    let boot = s["boot"].as_str().unwrap();
    let failed_seq = s["failed_seq"].as_u64().unwrap();
    let mine = d.of_boot(boot);
    ensure!(
        c,
        mine.last().is_some_and(|l| l.sealed && l.complete),
        "shutdown seals the last segment"
    );
    ensure!(
        c,
        mine.iter().any(|x| x.seq == failed_seq && !x.sealed),
        "failed segment left unsealed"
    );
    d.audit(&[]);
    let f = d.frames();
    for k in ["r1", "r3"] {
        ensure!(
            c,
            appended(&f, s[k].as_u64().unwrap()) >= 1,
            "{k} not persisted"
        );
    }
    d.reopen();
    ensure!(c, d.t().boot() != boot, "fresh boot id");
    let r = d.append("c20-next");
    ensure!(
        c,
        d.t().flush() && appended(&d.frames(), r.tx_seq) >= 1,
        "next boot persists"
    );
}

fn c20(c: &Case, v: &str) {
    if let Some(root) = child_root(c.name) {
        let d = Dom::attach(c, root);
        return say("done", lifecycle(&d));
    }
    let mut d = Dom::new(c);
    let s = if v == "stderr_failure" {
        d.shutdown();
        Kid::spawn(c, &d.root, true).succeed(c)
    } else {
        let s = lifecycle(&d);
        d.shutdown();
        s
    };
    after_lifecycle(c, &mut d, &s);
}

cases!(c20 {
    fx_23_independent_sink_c20_lifecycle_no_reader_none_c_normal_wp04: Normal "no_reader",
    fx_23_independent_sink_c20_lifecycle_stderr_failure_none_c_normal_wp04: Normal "stderr_failure",
    fx_23_independent_sink_c20_lifecycle_no_reader_none_c_fixture_wp04: Fixture "no_reader",
    fx_23_independent_sink_c20_lifecycle_stderr_failure_none_c_fixture_wp04: Fixture "stderr_failure",
});

// =================================================================== c21

fn c21(c: &Case, v: &str) {
    const LAST: usize = 40_000;
    let d = Dom::new(c);
    let t = d.t();
    let s = start(&d);
    let sid = seg_id(&s);
    let l0 = flen(&s.path);
    ensure!(c, t.pad(LAST) && t.flush(), "probe pad");
    ensure!(
        c,
        flen(&s.path) == l0 + LAST as u64,
        "frame stored uncompressed and whole"
    );
    let mut expected_pads: Vec<(SegId, usize, Option<u64>)> = vec![(sid.clone(), LAST, Some(l0))];
    let (before, last, fits) = match v {
        "equal" => (CAP - LAST as u64, LAST, true),
        "one_below" => (CAP - LAST as u64 - 1, LAST, true),
        "page_cross" => ((flen(&s.path) / 4096 + 2) * 4096 - 100, 300, true),
        _ => (CAP - LAST as u64 + 1, LAST, false),
    };
    let mut off = l0 + LAST as u64;
    for sz in fill_to(&d, &sid, before) {
        expected_pads.push((sid.clone(), sz, Some(off)));
        off += sz as u64;
    }
    ensure!(c, off == before, "fill pad sizes sum {off} != {before}");
    let n0 = d.mine().len();
    ensure!(c, t.pad(last) && t.flush(), "final frame");
    let mine = d.mine();
    let old = d.seg(&sid);
    if fits {
        ensure!(
            c,
            mine.len() == n0 && !old.sealed,
            "{v}: rotated although the frame fits"
        );
        ensure!(c, flen(&old.path) == before + last as u64, "frame bytes");
        if v == "page_cross" {
            ensure!(
                c,
                before / 4096 != (before + last as u64 - 1) / 4096,
                "frame must cross a page"
            );
        }
        expected_pads.push((sid.clone(), last, Some(before)));
        ensure!(c, t.rotate() && t.flush(), "seal");
        let old = d.seg(&sid);
        let want = match v {
            "equal" => VOLUME_LIMIT,
            "one_below" => VOLUME_LIMIT - 1,
            _ => before + last as u64 + FOOTER as u64,
        };
        ensure!(
            c,
            old.sealed && old.bytes == want,
            "sealed size {} != {want}",
            old.bytes
        );
    } else {
        ensure!(
            c,
            mine.len() == n0 + 1,
            "{v}: one extra byte must rotate first"
        );
        ensure!(
            c,
            old.sealed && old.trusted == before && old.bytes == before + FOOTER as u64,
            "predecessor sealed at fill"
        );
        let new = mine.last().unwrap();
        ensure!(
            c,
            new.seq > old.seq && !new.sealed && new.trusted >= (HEADER + last) as u64,
            "frame in successor"
        );
        expected_pads.push((seg_id(new), last, Some(HEADER as u64)));
        match v {
            "compressible" => {
                ensure!(
                    c,
                    flen(&new.path) >= (HEADER + last) as u64,
                    "compressible frame shrank"
                )
            }
            "escaped" => {
                let b = fs::read(&new.path).must(c, "successor");
                let at = (new.trusted - last as u64) as usize;
                let len = u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize;
                ensure!(
                    c,
                    len == last,
                    "stored length {len} excludes checksum or escapes"
                );
            }
            _ => {}
        }
    }
    let r = d.append("c21");
    ensure!(c, t.flush(), "flush business");
    let f = d.frames();
    ensure!(
        c,
        appended(&f, r.tx_seq) >= 1,
        "append frame missing for tx {}",
        r.tx_seq
    );
    audit_frames(c, &d, &expected_pads);
    ensure!(c, t.status().dropped == 0, "padding dropped");
    d.audit(&[]);
}

cases!(c21 {
    fx_24_segment_edges_c21_append_equal_none_c_normal_wp04: Normal "equal",
    fx_24_segment_edges_c21_append_one_below_none_c_normal_wp04: Normal "one_below",
    fx_24_segment_edges_c21_append_one_above_none_c_normal_wp04: Normal "one_above",
    fx_24_segment_edges_c21_append_compressible_none_c_normal_wp04: Normal "compressible",
    fx_24_segment_edges_c21_append_escaped_none_c_normal_wp04: Normal "escaped",
    fx_24_segment_edges_c21_append_page_cross_none_c_normal_wp04: Normal "page_cross",
    fx_24_segment_edges_c21_append_equal_none_c_fixture_wp04: Fixture "equal",
    fx_24_segment_edges_c21_append_one_below_none_c_fixture_wp04: Fixture "one_below",
    fx_24_segment_edges_c21_append_one_above_none_c_fixture_wp04: Fixture "one_above",
    fx_24_segment_edges_c21_append_compressible_none_c_fixture_wp04: Fixture "compressible",
    fx_24_segment_edges_c21_append_escaped_none_c_fixture_wp04: Fixture "escaped",
    fx_24_segment_edges_c21_append_page_cross_none_c_fixture_wp04: Fixture "page_cross",
});

// =================================================================== c22

/// Exactly one rotation from `id`: verified predecessor, new ordinal and date.
fn rotated(d: &Dom, id: &SegId, n0: usize, sealed0: u64, day: u64) {
    let c = d.c;
    let mine = d.mine();
    let old = d.seg(id);
    ensure!(
        c,
        mine.len() == n0 + 1,
        "expected one rotation, got {} new",
        mine.len() as i64 - n0 as i64
    );
    ensure!(
        c,
        old.sealed && !old.gap && old.trusted + FOOTER as u64 == old.bytes,
        "predecessor verified"
    );
    let new = mine.last().unwrap();
    ensure!(
        c,
        new.seq > old.seq && new.day == day && !new.sealed && new.frames >= 1,
        "successor ordinal/day"
    );
    ensure!(
        c,
        d.t().status().sealed == sealed0 + 1,
        "one seal advertised"
    );
}

fn c22(c: &Case, v: &str) {
    let mut d = Dom::new(c);
    let s = start(&d);
    let sid = seg_id(&s);
    let (n0, sealed0) = (d.mine().len(), d.t().status().sealed);
    match v {
        "same_date" => {
            let t = d.t();
            ensure!(c, t.mark() && t.mark() && t.mark() && t.flush(), "marks");
            let n = d.cur();
            ensure!(
                c,
                seg_id(&n) == sid && n.frames >= s.frames + 3 && !n.sealed,
                "stayed on segment"
            );
            ensure!(c, t.status().sealed == sealed0, "no seal");
        }
        "midnight" | "rollback" => {
            let day = if v == "midnight" { D0 + 1 } else { D0 - 1 };
            d.t().set_day(day);
            ensure!(c, d.t().mark() && d.t().flush(), "mark");
            rotated(&d, &sid, n0, sealed0, day);
        }
        "oversize" | "midnight_oversize" => {
            fill_to(&d, &sid, CAP - 999);
            let day = if v == "oversize" { D0 } else { D0 + 1 };
            d.t().set_day(day);
            ensure!(c, d.t().pad(1000) && d.t().flush(), "pad");
            rotated(&d, &sid, n0, sealed0, day);
        }
        "same_day_boot" => {
            let b0 = d.t().boot().to_string();
            let old: BTreeSet<SegId> = d.segs().into_iter().map(|x| seg_id(&x)).collect();
            d.reopen();
            let b1 = d.t().boot().to_string();
            ensure!(c, b1 != b0, "boot id reused on same-day restart");
            ensure!(
                c,
                d.of_boot(&b0).iter().all(|x| x.sealed),
                "old boot sealed at shutdown"
            );
            let first = d.mine().into_iter().next().must(c, "startup segment");
            ensure!(
                c,
                first.day.abs_diff(today()) <= 1,
                "startup uses real UTC day"
            );
            let s1 = start(&d);
            ensure!(
                c,
                s1.boot == b1 && !old.contains(&seg_id(&s1)),
                "fresh identity on same day"
            );
        }
        "shutdown" => {
            let b0 = d.t().boot().to_string();
            ensure!(c, d.t().mark() && d.t().flush(), "mark");
            d.shutdown();
            let mine = d.of_boot(&b0);
            ensure!(c, mine.iter().all(|x| x.sealed && !x.gap), "shutdown seal");
            let snap = d.snap();
            d.reopen();
            ensure!(c, d.t().mark() && d.t().flush(), "next boot writes");
            d.kept(&snap, &[]);
            ensure!(
                c,
                rows(&d.of_boot(&b0)) == rows(&mine),
                "writes after shutdown seal"
            );
        }
        "idle" => {
            let t = d.t();
            ensure!(c, t.rotate() && t.flush() && t.flush(), "seal and idle");
            let n = d.mine().len();
            t.set_day(D0 + 1);
            ensure!(c, t.flush(), "idle across midnight");
            let mine = d.mine();
            ensure!(
                c,
                mine.len() == n && mine.iter().all(|x| x.sealed),
                "idle segment opened"
            );
            ensure!(
                c,
                t.mark() && t.flush() && d.mine().len() == n + 1,
                "boundary opens"
            );
        }
        _ => unreachable!(),
    }
    d.audit(&[]);
}

fn today() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        / 86_400
}

cases!(c22 {
    fx_25_utc_restart_c22_rotate_same_date_none_c_normal_wp04: Normal "same_date",
    fx_25_utc_restart_c22_rotate_midnight_none_c_normal_wp04: Normal "midnight",
    fx_25_utc_restart_c22_rotate_rollback_none_c_normal_wp04: Normal "rollback",
    fx_25_utc_restart_c22_rotate_oversize_none_c_normal_wp04: Normal "oversize",
    fx_25_utc_restart_c22_rotate_midnight_oversize_none_c_normal_wp04: Normal "midnight_oversize",
    fx_25_utc_restart_c22_rotate_same_day_boot_none_c_normal_wp04: Normal "same_day_boot",
    fx_25_utc_restart_c22_rotate_shutdown_none_c_normal_wp04: Normal "shutdown",
    fx_25_utc_restart_c22_rotate_idle_none_c_normal_wp04: Normal "idle",
    fx_25_utc_restart_c22_rotate_same_date_none_c_fixture_wp04: Fixture "same_date",
    fx_25_utc_restart_c22_rotate_midnight_none_c_fixture_wp04: Fixture "midnight",
    fx_25_utc_restart_c22_rotate_rollback_none_c_fixture_wp04: Fixture "rollback",
    fx_25_utc_restart_c22_rotate_oversize_none_c_fixture_wp04: Fixture "oversize",
    fx_25_utc_restart_c22_rotate_midnight_oversize_none_c_fixture_wp04: Fixture "midnight_oversize",
    fx_25_utc_restart_c22_rotate_same_day_boot_none_c_fixture_wp04: Fixture "same_day_boot",
    fx_25_utc_restart_c22_rotate_shutdown_none_c_fixture_wp04: Fixture "shutdown",
    fx_25_utc_restart_c22_rotate_idle_none_c_fixture_wp04: Fixture "idle",
});

// =================================================================== c23

/// The next file name, incrementing the leading decimal ordinal prefix.
fn next_name(c: &Case, s: &Segment) -> PathBuf {
    let name = s
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .must(c, "segment name");
    let (prefix, rest) = name.split_once('.').must(c, "segment dot");
    ensure!(
        c,
        !prefix.is_empty()
            && prefix.bytes().all(|b| b.is_ascii_digit())
            && prefix.parse::<u64>() == Ok(s.seq),
        "leading decimal ordinal not found in {name}"
    );
    s.path
        .with_file_name(format!("{:0w$}.{rest}", s.seq + 1, w = prefix.len()))
}

/// On panic inside `c23`, preserves isolated copies of observation regular
/// files plus basename-only metadata under `c.ev`, without leaking private
/// paths, symlink targets, or credentials.
struct ObsFailPreserve<'a> {
    c: &'a Case,
    obs: PathBuf,
    variant: String,
    planted_name: Option<String>,
}

impl Drop for ObsFailPreserve<'_> {
    fn drop(&mut self) {
        if !thread::panicking() {
            return;
        }
        let Some(ev) = &self.c.ev else {
            return;
        };
        let dst = ev.join("failed_observations");
        let _ = fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dst);
        let mut entries = Vec::new();
        if fs::symlink_metadata(&self.obs).is_ok_and(|m| m.is_dir()) {
            if let Ok(rd) = fs::read_dir(&self.obs) {
                let mut paths: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
                paths.sort();
                for p in paths {
                    let Some(name) = p.file_name().and_then(|n| n.to_str()).map(str::to_owned)
                    else {
                        continue;
                    };
                    if matches!(name.as_str(), "creds.json" | "core.sqlite3") {
                        continue;
                    }
                    let Ok(meta) = fs::symlink_metadata(&p) else {
                        continue;
                    };
                    if meta.file_type().is_symlink() {
                        entries.push(json!({ "name": name, "kind": "symlink" }));
                    } else if meta.is_file() {
                        if let Ok(bytes) = fs::read(&p) {
                            let _ = OpenOptions::new()
                                .create(true)
                                .write(true)
                                .truncate(true)
                                .mode(0o600)
                                .open(dst.join(&name))
                                .and_then(|mut f| f.write_all(&bytes));
                            entries.push(json!({
                                "name": name,
                                "kind": "file",
                                "size": bytes.len(),
                                "sha256": sha(&bytes)
                            }));
                        }
                    } else if meta.is_dir() {
                        entries.push(json!({ "name": name, "kind": "dir" }));
                    }
                }
            }
        }
        let report = json!({
            "test": self.c.name,
            "variant": self.variant,
            "planted_name": self.planted_name,
            "observations": entries
        });
        let _ = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(ev.join("c23_failure_evidence.json"))
            .and_then(|mut f| f.write_all(report.to_string().as_bytes()));
    }
}

fn c23(c: &Case, v: &str) {
    let mut d = Dom::new(c);
    let s = start(&d);
    let sid = seg_id(&s);
    let before = d.snap();
    let count = files(&d.obs()).len();
    let opened = |d: &Dom| {
        let t = d.t();
        t.rotate() && t.mark() && t.flush()
    };
    match v {
        "fresh" => {
            ensure!(c, opened(&d), "open");
            let n = d.cur();
            let dm = fs::symlink_metadata(d.obs()).must(c, "observations");
            let fm = fs::symlink_metadata(&n.path).must(c, "segment");
            ensure!(
                c,
                dm.is_dir() && dm.permissions().mode() & 0o077 == 0,
                "confined private directory"
            );
            ensure!(
                c,
                fm.is_file() && fm.permissions().mode() & 0o077 == 0,
                "private regular file"
            );
            ensure!(
                c,
                n.boot == d.t().boot() && n.seq > s.seq && n.day == D0,
                "header identity"
            );
            ensure!(
                c,
                n.frames >= 1 && !n.sealed && n.trusted > HEADER as u64,
                "durable header before frame"
            );
        }
        "collision" | "link" => {
            let planted = next_name(c, &s);
            let planted_name = planted
                .file_name()
                .and_then(|n| n.to_str())
                .must(c, "planted basename")
                .to_owned();
            c.note("planted", json!({ "variant": v, "name": planted_name }));
            let _preserve = ObsFailPreserve {
                c,
                obs: d.obs(),
                variant: v.to_owned(),
                planted_name: Some(planted_name),
            };
            let outside = d.tmp().join("outside.txt");
            fs::write(&outside, b"wp04 external target\n").must(c, "outside");
            if v == "collision" {
                fs::write(&planted, b"wp04 planted collision\n").must(c, "plant");
            } else {
                symlink(&outside, &planted).must(c, "plant link");
            }
            let ok = opened(&d);
            ensure!(
                c,
                fs::read(&outside).must(c, "outside") == b"wp04 external target\n",
                "external target touched"
            );
            let pm = fs::symlink_metadata(&planted).must(c, "planted");
            ensure!(
                c,
                (v == "link") == pm.file_type().is_symlink(),
                "planted entry replaced"
            );
            if v == "collision" {
                ensure!(
                    c,
                    fs::read(&planted).must(c, "planted") == b"wp04 planted collision\n",
                    "collision overwritten"
                );
                ensure!(
                    c,
                    ok && !d.t().status().impaired,
                    "collision must pick a fresh identity"
                );
            } else if !ok {
                ensure!(c, d.t().status().impaired, "link refusal must impair");
                fs::remove_file(&planted).must(c, "remove link");
                ensure!(
                    c,
                    d.t().recover() && d.t().mark() && d.t().flush(),
                    "recover after link"
                );
            }
            let n = d.cur();
            ensure!(
                c,
                n.path != planted && n.frames >= 1,
                "segment written through planted name"
            );
            d.kept(&before, &[sid]);
            d.audit(&[&planted]);
            return;
        }
        "escape" => {
            let _preserve = ObsFailPreserve {
                c,
                obs: d.obs(),
                variant: v.to_owned(),
                planted_name: Some("observations".into()),
            };
            let moved = d.tmp().join("moved-observations");
            let outside = d.tmp().join("outside-dir");
            d.shutdown();
            fs::rename(d.obs(), &moved).must(c, "move observations");
            fs::DirBuilder::new()
                .mode(0o700)
                .create(&outside)
                .must(c, "outside dir");
            symlink(&outside, d.obs()).must(c, "escape link");
            d.open_only();
            let proof = d.t().configure(None);
            c.note("configure_over_escape", json!(format!("{proof:?}")));
            ensure!(
                c,
                !(d.t().mark() && d.t().flush()),
                "writer followed an escaping directory"
            );
            ensure!(c, d.t().status().impaired, "escape must impair");
            ensure!(
                c,
                fs::read_dir(&outside).must(c, "outside").next().is_none(),
                "external dir written"
            );
            let tx = d.tx_head();
            ensure!(
                c,
                d.append("c23-escape").tx_seq == tx + 1,
                "business continues"
            );
            fs::remove_file(d.obs()).must(c, "remove escape link");
            fs::rename(&moved, d.obs()).must(c, "restore observations");
            ensure!(
                c,
                d.t().recover() && d.t().mark() && d.t().flush(),
                "recover after escape"
            );
            ensure!(
                c,
                d.cur().boot == d.t().boot(),
                "fresh segment in confined dir"
            );
        }
        "open_failure" | "header_failure" => {
            let _preserve = ObsFailPreserve {
                c,
                obs: d.obs(),
                variant: v.to_owned(),
                planted_name: None,
            };
            let t = d.t();
            let hits = if v == "open_failure" {
                fail_at(t, Point::Open, 1)
            } else {
                // Arm on exclusive creation, then fail the next guarded write.
                let armed = Arc::new(AtomicBool::new(false));
                let n = Arc::new(AtomicUsize::new(0));
                let (a, k) = (armed.clone(), n.clone());
                t.cut(Some(Arc::new(move |st: &'static str| {
                    if st == "create" {
                        a.store(true, SeqCst);
                    }
                })));
                t.control(Some(Arc::new(move |_p: Point, _b: u64| {
                    if armed.load(SeqCst) && k.fetch_add(1, SeqCst) == 0 {
                        Control {
                            fail_io: true,
                            ..Default::default()
                        }
                    } else {
                        Control::default()
                    }
                })));
                n
            };
            ensure!(c, !opened(&d), "{v} reported healthy");
            ensure!(
                c,
                hits.load(SeqCst) >= 1 && t.status().impaired,
                "{v} must impair"
            );
            let new: Vec<Segment> = d
                .segs()
                .into_iter()
                .filter(|x| x.boot == d.t().boot() && x.seq > s.seq)
                .collect();
            ensure!(
                c,
                v == "header_failure" || files(&d.obs()).len() == count,
                "open failure left a file"
            );
            ensure!(
                c,
                new.iter().all(|x| x.frames == 0 && !x.sealed),
                "frame appended without durable header"
            );
            let failed = d.snap();
            let tx = d.tx_head();
            ensure!(
                c,
                d.append("c23-fail").tx_seq == tx + 1,
                "business continues"
            );
            t.control(None);
            t.cut(None);
            ensure!(c, t.recover() && t.mark() && t.flush(), "recover");
            let n = d.cur();
            ensure!(
                c,
                !failed.contains_key(&ino_of(c, &n.path)) && n.frames >= 1,
                "fresh identity after failure"
            );
            d.kept(&failed, &[sid.clone()]);
        }
        "boundary_only" => {
            ensure!(c, opened(&d), "boundary opens");
            let n = d.cur();
            ensure!(c, n.seq > s.seq && n.frames >= 1, "boundary segment");
        }
        "empty" => {
            let t = d.t();
            ensure!(c, t.rotate() && t.flush() && t.flush(), "seal");
            ensure!(
                c,
                files(&d.obs()).len() == count && d.mine().iter().all(|x| x.sealed),
                "empty queue opened"
            );
        }
        _ => unreachable!(),
    }
    d.kept(&before, &[sid]);
    d.audit(&[]);
}

cases!(c23 {
    fx_25_utc_restart_c23_open_fresh_none_c_normal_wp04: Normal "fresh",
    fx_25_utc_restart_c23_open_collision_none_c_normal_wp04: Normal "collision",
    fx_25_utc_restart_c23_open_link_none_c_normal_wp04: Normal "link",
    fx_25_utc_restart_c23_open_escape_none_c_normal_wp04: Normal "escape",
    fx_25_utc_restart_c23_open_open_failure_none_c_normal_wp04: Normal "open_failure",
    fx_25_utc_restart_c23_open_header_failure_none_c_normal_wp04: Normal "header_failure",
    fx_25_utc_restart_c23_open_boundary_only_none_c_normal_wp04: Normal "boundary_only",
    fx_25_utc_restart_c23_open_empty_none_c_normal_wp04: Normal "empty",
    fx_25_utc_restart_c23_open_fresh_none_c_fixture_wp04: Fixture "fresh",
    fx_25_utc_restart_c23_open_collision_none_c_fixture_wp04: Fixture "collision",
    fx_25_utc_restart_c23_open_link_none_c_fixture_wp04: Fixture "link",
    fx_25_utc_restart_c23_open_escape_none_c_fixture_wp04: Fixture "escape",
    fx_25_utc_restart_c23_open_open_failure_none_c_fixture_wp04: Fixture "open_failure",
    fx_25_utc_restart_c23_open_header_failure_none_c_fixture_wp04: Fixture "header_failure",
    fx_25_utc_restart_c23_open_boundary_only_none_c_fixture_wp04: Fixture "boundary_only",
    fx_25_utc_restart_c23_open_empty_none_c_fixture_wp04: Fixture "empty",
});

// ============================================================== c24, c25

const TABLE: [u8; 512] = {
    let mut t = [0u8; 512];
    let mut i = 0;
    while i < 512 {
        t[i] = ((7 * i + 3) % 256) as u8;
        i += 1;
    }
    t
};

/// Synthetic stream, byte i = (7i+3) mod 256, generated on demand.
struct Cycle {
    pos: Arc<AtomicU64>,
    len: u64,
}
impl Read for Cycle {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let pos = self.pos.load(SeqCst);
        let n = (buf.len() as u64).min(self.len - pos) as usize;
        let mut o = 0;
        while o < n {
            let k = ((pos + o as u64) % 256) as usize;
            let m = (n - o).min(256);
            buf[o..o + m].copy_from_slice(&TABLE[k..k + m]);
            o += m;
        }
        self.pos.store(pos + n as u64, SeqCst);
        Ok(n)
    }
}
fn cycle_at(pos: u64, b: &[u8]) -> bool {
    b.chunks(256).enumerate().all(|(i, ch)| {
        let k = ((pos + 256 * i as u64) % 256) as usize;
        ch == &TABLE[k..k + ch.len()]
    })
}
fn cycle(len: usize) -> Vec<u8> {
    let mut v = vec![0; len];
    Cycle {
        pos: Arc::new(AtomicU64::new(0)),
        len: len as u64,
    }
    .read_exact(&mut v)
    .unwrap();
    v
}

fn pieces(c: &Case, input: &[u8], max: usize) -> Vec<Piece> {
    let mut v = Vec::new();
    encode(input, max, |p| {
        v.push(p);
        Ok(())
    })
    .must(c, "encode");
    v
}

/// Decodes on `page`; returns the reconstruction or the error, counting
/// emitted bytes so a rejection can be checked for partial exposure.
fn decoded(pieces: &[Piece], page: usize) -> (io::Result<()>, Vec<u8>) {
    let mut out = Vec::new();
    let r = decode(pieces, page, |b| {
        assert!(b.len() <= page, "chunk over page");
        out.extend_from_slice(b);
        Ok(())
    });
    (r, out)
}

/// Writer side of c24: a frame of `size` lands whole in the current segment
/// or is refused without bytes or impairment.
fn pad_lands(d: &Dom, size: usize, accepted: bool) {
    let (c, t) = (d.c, d.t());
    let s = d.cur();
    let l = flen(&s.path);
    ensure!(
        c,
        t.pad(size) == accepted,
        "pad({size}) accepted != {accepted}"
    );
    ensure!(c, t.flush() && !t.status().impaired, "writer healthy");
    ensure!(c, d.cur().path == s.path, "pad rotated");
    let grew = flen(&s.path) - l;
    ensure!(
        c,
        grew == if accepted { size as u64 } else { 0 },
        "segment grew {grew} B for pad({size})"
    );
}

fn c24(c: &Case, v: &str) {
    let d = Dom::new(c);
    start(&d);
    let chunk = FRAME_LIMIT - OVERHEAD;
    match v {
        "equal" | "one_below" | "one_above" => {
            let len = match v {
                "equal" => chunk,
                "one_below" => chunk - 1,
                _ => chunk + 1,
            };
            let input = cycle(len);
            let p = pieces(c, &input, FRAME_LIMIT);
            let sizes: Vec<usize> = p.iter().map(Piece::encoded_len).collect();
            let want = if v == "one_above" {
                vec![FRAME_LIMIT, OVERHEAD + 1]
            } else {
                vec![len + OVERHEAD]
            };
            ensure!(c, sizes == want, "piece sizes {sizes:?} != {want:?}");
            let last = p.last().unwrap();
            ensure!(
                c,
                last.end
                    && last.total == len as u64
                    && last.digest[..] == Sha256::digest(&input)[..],
                "closing record"
            );
            ensure!(
                c,
                p[..p.len() - 1]
                    .iter()
                    .all(|x| !x.end && x.total == 0 && x.digest == [0; 32]),
                "early close"
            );
            let (r, out) = decoded(&p, 1000);
            ensure!(c, r.is_ok() && out == input, "reconstruct on smaller pages");
            let frame = len + OVERHEAD;
            pad_lands(&d, frame, frame <= FRAME_LIMIT);
        }
        "huge" => {
            let total = (1u64 << 30) + 1;
            let pos = Arc::new(AtomicU64::new(0));
            let (mut hash, mut off, mut idx, mut item, mut fin) =
                (Sha256::new(), 0u64, 0u64, None, None);
            let before = (files(d.tmp()), files(&d.obs()));
            encode(
                Cycle {
                    pos: pos.clone(),
                    len: total,
                },
                FRAME_LIMIT,
                |p| {
                    let read = pos.load(SeqCst);
                    let item0 = *item.get_or_insert(p.item);
                    let ok = p.index == idx
                        && p.item == item0
                        && p.encoded_len() <= FRAME_LIMIT
                        && (p.end || p.bytes.len() == chunk)
                        && read <= off + p.bytes.len() as u64 + 2 * FRAME_LIMIT as u64
                        && cycle_at(off, &p.bytes);
                    if !ok {
                        return Err(io::Error::other(format!(
                            "piece {idx} at {off} (read {read})"
                        )));
                    }
                    hash.update(&p.bytes);
                    off += p.bytes.len() as u64;
                    idx += 1;
                    if p.end {
                        fin = Some((p.total, p.digest));
                    }
                    Ok(())
                },
            )
            .must(c, "streamed encode");
            let (t, dg) = fin.must(c, "closing record");
            ensure!(
                c,
                off == total && t == total && dg[..] == hash.finalize()[..],
                "length/digest"
            );
            ensure!(c, idx == total.div_ceil(chunk as u64), "piece count {idx}");
            ensure!(
                c,
                (files(d.tmp()), files(&d.obs())) == before,
                "temporary file staged"
            );
            pad_lands(&d, FRAME_LIMIT, true);
        }
        "no_min_frame" => {
            let reads = Arc::new(AtomicU64::new(0));
            let mut emitted = 0;
            for max in [OVERHEAD, FRAME_LIMIT + 1] {
                let r = encode(
                    Cycle {
                        pos: reads.clone(),
                        len: 10,
                    },
                    max,
                    |_| {
                        emitted += 1;
                        Ok(())
                    },
                );
                ensure!(
                    c,
                    r.is_err_and(|e| e.kind() == io::ErrorKind::InvalidData),
                    "max {max} accepted"
                );
            }
            ensure!(
                c,
                emitted == 0 && reads.load(SeqCst) == 0,
                "looped on an impossible frame"
            );
            let p = pieces(c, b"", MIN_PAD);
            ensure!(
                c,
                p.len() == 1 && p[0].end && p[0].total == 0,
                "empty item closes"
            );
            let input = cycle(1000);
            let (r, out) = decoded(&pieces(c, &input, MIN_PAD), 7);
            ensure!(c, r.is_ok() && out == input, "progress on valid input");
            pad_lands(&d, MIN_PAD - 1, false);
            pad_lands(&d, MIN_PAD, true);
        }
        _ => unreachable!(),
    }
}

cases!(c24 {
    fx_26_frame_edges_c24_encode_equal_none_c_normal_wp04: Normal "equal",
    fx_26_frame_edges_c24_encode_one_below_none_c_normal_wp04: Normal "one_below",
    fx_26_frame_edges_c24_encode_one_above_none_c_normal_wp04: Normal "one_above",
    fx_26_frame_edges_c24_encode_huge_none_c_normal_wp04: Normal "huge",
    fx_26_frame_edges_c24_encode_no_min_frame_none_c_normal_wp04: Normal "no_min_frame",
    fx_26_frame_edges_c24_encode_equal_none_c_fixture_wp04: Fixture "equal",
    fx_26_frame_edges_c24_encode_one_below_none_c_fixture_wp04: Fixture "one_below",
    fx_26_frame_edges_c24_encode_one_above_none_c_fixture_wp04: Fixture "one_above",
    fx_26_frame_edges_c24_encode_huge_none_c_fixture_wp04: Fixture "huge",
    fx_26_frame_edges_c24_encode_no_min_frame_none_c_fixture_wp04: Fixture "no_min_frame",
});

fn c25(c: &Case, v: &str) {
    if v == "bad_footer" {
        return bad_footer(c);
    }
    let input = cycle(100_000);
    let good = pieces(c, &input, 4096);
    ensure!(c, good.len() >= 8, "multi-piece item");
    let mut p = good.clone();
    let accept = match v {
        "whole" => {
            for page in [1, 7, 4096, usize::MAX] {
                let (r, out) = decoded(&p, page);
                ensure!(c, r.is_ok() && out == input, "page {page}");
            }
            ensure!(c, decoded(&p, 0).0.is_err(), "page 0 accepted");
            true
        }
        "missing_piece" => {
            p.remove(3);
            false
        }
        "wrong_item" => {
            p[3] = pieces(c, &input, 4096).swap_remove(3);
            false
        }
        "wrong_order" => {
            p[3].index = 4;
            false
        }
        "bad_length" => {
            p.last_mut().unwrap().total += 1;
            false
        }
        "bad_digest" => {
            p.last_mut().unwrap().digest[0] ^= 1;
            false
        }
        "missing_end" => {
            p.pop();
            false
        }
        "replay" => {
            p.extend([good[2].clone(), good[5].clone(), good[2].clone()]);
            true
        }
        "shuffled" => {
            p.reverse();
            p.swap(1, 4);
            true
        }
        _ => unreachable!(),
    };
    let (r, out) = decoded(&p, 4096);
    if accept {
        ensure!(
            c,
            r.is_ok() && out == input,
            "{v}: item not reconstructed exactly once"
        );
    } else {
        ensure!(
            c,
            r.is_err() && out.is_empty(),
            "{v}: accepted or partially exposed"
        );
        let (r, out) = decoded(&good, 4096);
        ensure!(c, r.is_ok() && out == input, "intact pieces recover");
    }
}

fn bad_footer(c: &Case) {
    let mut d = Dom::new(c);
    let s = start(&d);
    let sid = seg_id(&s);
    let r = d.append("c25");
    ensure!(c, d.t().flush() && d.t().rotate() && d.t().flush(), "seal");
    let s = d.seg(&sid);
    ensure!(c, s.sealed, "sealed before damage");
    let (tx, n) = (d.tx_head(), appended(&d.frames(), r.tx_seq));
    d.shutdown();
    flip(c, &s.path, s.bytes - 1);
    let damaged = d.snap();
    let x = d.seg(&sid);
    ensure!(
        c,
        (!x.sealed || x.gap) && x.trusted == s.trusted,
        "bad footer must keep prefix with a gap"
    );
    ensure!(
        c,
        n >= 1 && appended(&d.frames(), r.tx_seq) == n,
        "trusted prefix frames lost"
    );
    d.kept(&damaged, &[]);
    d.reopen();
    ensure!(c, d.tx_head() == tx, "business work repeated");
    let r2 = d.append("c25-next");
    ensure!(
        c,
        d.t().flush() && appended(&d.frames(), r2.tx_seq) >= 1,
        "new continuous segment"
    );
    d.kept(&damaged, &[]);
}

cases!(c25 {
    fx_26_frame_edges_c25_decode_whole_none_c_normal_wp04: Normal "whole",
    fx_26_frame_edges_c25_decode_missing_piece_none_c_normal_wp04: Normal "missing_piece",
    fx_26_frame_edges_c25_decode_wrong_item_none_c_normal_wp04: Normal "wrong_item",
    fx_26_frame_edges_c25_decode_wrong_order_none_c_normal_wp04: Normal "wrong_order",
    fx_26_frame_edges_c25_decode_bad_length_none_c_normal_wp04: Normal "bad_length",
    fx_26_frame_edges_c25_decode_bad_digest_none_c_normal_wp04: Normal "bad_digest",
    fx_26_frame_edges_c25_decode_missing_end_none_c_normal_wp04: Normal "missing_end",
    fx_26_frame_edges_c25_decode_replay_none_c_normal_wp04: Normal "replay",
    fx_26_frame_edges_c25_decode_shuffled_none_c_normal_wp04: Normal "shuffled",
    fx_26_frame_edges_c25_decode_bad_footer_none_c_normal_wp04: Normal "bad_footer",
    fx_26_frame_edges_c25_decode_whole_none_c_fixture_wp04: Fixture "whole",
    fx_26_frame_edges_c25_decode_missing_piece_none_c_fixture_wp04: Fixture "missing_piece",
    fx_26_frame_edges_c25_decode_wrong_item_none_c_fixture_wp04: Fixture "wrong_item",
    fx_26_frame_edges_c25_decode_wrong_order_none_c_fixture_wp04: Fixture "wrong_order",
    fx_26_frame_edges_c25_decode_bad_length_none_c_fixture_wp04: Fixture "bad_length",
    fx_26_frame_edges_c25_decode_bad_digest_none_c_fixture_wp04: Fixture "bad_digest",
    fx_26_frame_edges_c25_decode_missing_end_none_c_fixture_wp04: Fixture "missing_end",
    fx_26_frame_edges_c25_decode_replay_none_c_fixture_wp04: Fixture "replay",
    fx_26_frame_edges_c25_decode_shuffled_none_c_fixture_wp04: Fixture "shuffled",
    fx_26_frame_edges_c25_decode_bad_footer_none_c_fixture_wp04: Fixture "bad_footer",
});

// =================================================================== c26

/// Child: one committed append, then pad, seal and open, parking the worker
/// at the first `stage` callback until SIGKILL.
fn c26_child(c: &Case, root: PathBuf, stage: &'static str) {
    let d = Dom::attach(c, root);
    let t = d.t();
    let pid = std::process::id();
    let r = d.append("c26");
    ensure!(c, t.flush(), "flush before cut");
    let cur = d.cur();
    let cur_ino = ino_of(c, &cur.path);
    let files: Vec<Value> = d
        .snap()
        .into_iter()
        .map(|((dev, ino), (p, l, h))| json!([dev, ino, p.display().to_string(), l, h]))
        .collect();
    say(
        "pre",
        json!({
            "pid": pid,
            "key": "c26",
            "boot": t.boot(),
            "seq": cur.seq,
            "tx": r.tx_seq,
            "cur_ino": [cur_ino.0, cur_ino.1],
            "trusted": cur.trusted,
            "files": files
        }),
    );
    t.cut(Some(Arc::new(move |s: &'static str| {
        if s == stage {
            say("hit", json!({ "pid": pid, "stage": s, "key": "c26" }));
            let mut buf = [0u8; 16];
            loop {
                match io::stdin().lock().read(&mut buf) {
                    Ok(0) => std::process::exit(86),
                    Ok(_) => {}
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => std::process::exit(86),
                }
            }
        }
    })));
    t.pad(4096);
    t.rotate();
    t.mark();
    t.flush();
    say(
        "missed",
        json!({ "pid": pid, "stage": stage, "key": "c26" }),
    );
}

fn c26(c: &Case, stage: &'static str) {
    if let Some(root) = child_root(c.name) {
        return c26_child(c, root, stage);
    }
    let mut d = Dom::new(c);
    let tx0 = d.tx_head();
    d.shutdown();
    let mut kid = Kid::spawn(c, &d.root, false);
    let child_pid = kid.pid;
    let pre = kid.next(c, "pre");
    ensure!(
        c,
        pre["pid"].as_u64() == Some(u64::from(child_pid)) && pre["key"] == "c26",
        "pre-witness pid/key mismatch (expected pid {child_pid}): {pre}"
    );
    let hit = kid.next(c, "hit");
    ensure!(
        c,
        hit["pid"].as_u64() == Some(u64::from(child_pid))
            && hit["stage"] == stage
            && hit["key"] == "c26",
        "cut-hit pid/stage/key mismatch (expected pid {child_pid}, stage {stage}): {hit}"
    );
    kid.kill9(c);

    // Read-only reopen of the evidence before any writer runs again.
    let segs = d.segs();
    ensure!(
        c,
        rows(&segs) == rows(&d.segs()),
        "catalog rebuild not deterministic"
    );
    let killed = d.snap();
    c.note("after_kill", json!(rows(&segs)));
    let boot = pre["boot"].as_str().unwrap();
    let seq = pre["seq"].as_u64().unwrap();
    let cur_ino = (
        pre["cur_ino"][0].as_u64().unwrap(),
        pre["cur_ino"][1].as_u64().unwrap(),
    );
    let now_map: BTreeMap<InoKey, PathBuf> = files(&d.obs())
        .into_iter()
        .map(|p| (ino_of(c, &p), p))
        .collect();
    for row in pre["files"].as_array().unwrap() {
        let key = (row[0].as_u64().unwrap(), row[1].as_u64().unwrap());
        let old_p = row[2].as_str().unwrap();
        let (l, h) = (row[3].as_u64().unwrap(), row[4].as_str().unwrap());
        let cur_p = now_map
            .get(&key)
            .must(c, &format!("pre-cut file {old_p} vanished"));
        let b = fs::read(cur_p).must(c, "pre-cut file");
        let grow = key == cur_ino;
        let ok = if grow {
            b.len() as u64 >= l && sha(&b[..l as usize]) == h
        } else {
            b.len() as u64 == l && sha(&b) == h
        };
        ensure!(
            c,
            ok,
            "pre-cut bytes changed in {old_p} (now {})",
            cur_p.display()
        );
    }
    d.audit(&[]);
    let s = d.seg(&(boot.to_string(), seq));
    ensure!(
        c,
        s.trusted >= pre["trusted"].as_u64().unwrap(),
        "trusted frames lost"
    );
    ensure!(
        c,
        appended(&d.frames(), pre["tx"].as_u64().unwrap()) >= 1,
        "committed frame unreadable"
    );
    let theirs = d.of_boot(boot);
    match stage {
        "half_frame" | "write_footer" | "sync_footer" | "sync_dir" => {
            ensure!(c, !s.sealed, "seal advertised before atomic publish rename");
        }
        "create" => {
            ensure!(c, s.sealed, "predecessor sealed before create");
            ensure!(
                c,
                theirs.iter().all(|x| x.seq <= s.seq || x.frames == 0),
                "frame before durable header"
            );
        }
        "catalog" => ensure!(
            c,
            s.sealed && !s.gap,
            "published seal not verified on reopen"
        ),
        _ => unreachable!(),
    }

    d.reopen();
    ensure!(
        c,
        d.t().boot() != boot && d.tx_head() == tx0 + 1,
        "new boot, one business commit"
    );
    {
        let p = d
            .store()
            .authenticate(&d.creds.p)
            .must(c, "auth p after reopen");
        let orig = p
            .receipt("c26")
            .must(c, "receipt c26")
            .must(c, "original key c26 missing");
        ensure!(
            c,
            orig.tx_seq == tx0 + 1 && Some(orig.tx_seq) == pre["tx"].as_u64(),
            "original key c26 tx mismatch"
        );
        let page = p
            .read(&orig.source_id, 0, 4096)
            .must(c, "read original c26");
        ensure!(
            c,
            page.bytes == text("c26").as_bytes(),
            "original c26 bytes mismatch"
        );
    }
    let r = d.append("c26-next");
    ensure!(
        c,
        d.t().flush() && d.t().rotate() && d.t().flush(),
        "fresh segment progress"
    );
    ensure!(
        c,
        appended(&d.frames(), r.tx_seq) >= 1,
        "fresh segment frames"
    );
    d.kept(&killed, &[]);
    ensure!(
        c,
        rows(&d.of_boot(boot)) == rows(&theirs),
        "old boot resumed or reused"
    );
    d.only_traces();
    d.audit(&[]);
}

cases!(c26 {
    fx_27_segment_cut_c26_reopen_power_loss_create_c_normal_wp04: Normal "create",
    fx_27_segment_cut_c26_reopen_power_loss_half_frame_c_normal_wp04: Normal "half_frame",
    fx_27_segment_cut_c26_reopen_power_loss_write_footer_c_normal_wp04: Normal "write_footer",
    fx_27_segment_cut_c26_reopen_power_loss_sync_footer_c_normal_wp04: Normal "sync_footer",
    fx_27_segment_cut_c26_reopen_power_loss_sync_dir_c_normal_wp04: Normal "sync_dir",
    fx_27_segment_cut_c26_reopen_power_loss_catalog_c_normal_wp04: Normal "catalog",
    fx_27_segment_cut_c26_reopen_power_loss_create_c_fixture_wp04: Fixture "create",
    fx_27_segment_cut_c26_reopen_power_loss_half_frame_c_fixture_wp04: Fixture "half_frame",
    fx_27_segment_cut_c26_reopen_power_loss_write_footer_c_fixture_wp04: Fixture "write_footer",
    fx_27_segment_cut_c26_reopen_power_loss_sync_footer_c_fixture_wp04: Fixture "sync_footer",
    fx_27_segment_cut_c26_reopen_power_loss_sync_dir_c_fixture_wp04: Fixture "sync_dir",
    fx_27_segment_cut_c26_reopen_power_loss_catalog_c_fixture_wp04: Fixture "catalog",
});

// =================================================================== c27

fn c27(c: &Case, v: &str) {
    let mut d = Dom::new(c);
    let s = start(&d);
    let sid = seg_id(&s);
    let r1 = d.append("c27");
    let t = d.t();
    ensure!(c, t.flush(), "flush r1");
    let h0 = t.status();
    if v == "success" {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let k = seen.clone();
        t.control(Some(Arc::new(move |p: Point, _b: u64| {
            k.lock().unwrap().push(p);
            Control::default()
        })));
        ensure!(c, t.rotate() && t.flush(), "seal");
        t.control(None);
        let pts = seen.lock().unwrap().clone();
        let at = |x| pts.iter().position(|p| *p == x);
        ensure!(
            c,
            matches!((at(Point::Seal), at(Point::DirSync)), (Some(a), Some(b)) if a < b),
            "guards {pts:?}"
        );
        let x = d.seg(&sid);
        ensure!(
            c,
            x.sealed && !x.gap && t.status().sealed == h0.sealed + 1,
            "seal after both syncs"
        );
        d.audit(&[]);
        return;
    }
    let hits = match v {
        "append_error" => fail_at(t, Point::Append, 1),
        "shutdown_impaired" => fail_at(t, Point::Append, usize::MAX),
        "seal_error" => fail_at(t, Point::Seal, 1),
        "dir_sync_error" => fail_at(t, Point::DirSync, 1),
        "footer_sync_error" => {
            // Footer bytes are written; fail the next guarded seal step (its sync).
            let armed = Arc::new(AtomicBool::new(false));
            let n = Arc::new(AtomicUsize::new(0));
            let (a, k) = (armed.clone(), n.clone());
            t.cut(Some(Arc::new(move |st: &'static str| {
                if st == "write_footer" {
                    a.store(true, SeqCst);
                }
            })));
            t.control(Some(Arc::new(move |p: Point, _b: u64| {
                if p == Point::Seal && armed.load(SeqCst) && k.fetch_add(1, SeqCst) == 0 {
                    Control {
                        fail_io: true,
                        ..Default::default()
                    }
                } else {
                    Control::default()
                }
            })));
            n
        }
        _ => unreachable!(),
    };
    let ok = if v.contains("append") || v == "shutdown_impaired" {
        t.pad(4096)
    } else {
        t.rotate()
    };
    ensure!(c, !(ok && t.flush()), "{v} reported healthy");
    let h = t.status();
    ensure!(
        c,
        hits.load(SeqCst) >= 1 && h.impaired && h.alerts > h0.alerts,
        "{v} must impair"
    );
    ensure!(c, h.sealed == h0.sealed, "failed seal advertised");
    ensure!(c, !d.seg(&sid).sealed, "segment sealed after {v}");
    let fault = d.snap();
    let tx = d.tx_head();
    ensure!(
        c,
        d.append("c27-during").tx_seq == tx + 1,
        "business continues"
    );
    if v == "shutdown_impaired" {
        let names = files(&d.obs());
        d.shutdown();
        ensure!(c, files(&d.obs()) == names, "shutdown created files");
        d.kept(&fault, &[]);
    } else {
        t.control(None);
        t.cut(None);
        ensure!(c, t.recover() && t.mark() && t.flush(), "probe recovers");
        ensure!(c, seg_id(&d.cur()) != sid, "fresh segment after fault");
        d.shutdown();
    }
    let unconfirmed = d.seg(&sid);
    ensure!(c, !unconfirmed.sealed, "tail repaired");
    let s_ino = ino_of(c, &unconfirmed.path);
    d.reopen();
    let x = d.seg(&sid);
    ensure!(
        c,
        rows(&[x]) == rows(&[unconfirmed]),
        "prior digest or loss range changed on restart"
    );
    d.kept(&BTreeMap::from([(s_ino, fault[&s_ino].clone())]), &[]);
    ensure!(
        c,
        appended(&d.frames(), r1.tx_seq) >= 1,
        "pre-fault frame lost"
    );
    let r3 = d.append("c27-next");
    ensure!(
        c,
        d.t().flush() && appended(&d.frames(), r3.tx_seq) >= 1,
        "fresh logs"
    );
    d.audit(&[]);
}

cases!(c27 {
    fx_27_segment_cut_c27_writer_success_none_c_normal_wp04: Normal "success",
    fx_27_segment_cut_c27_writer_append_error_none_c_normal_wp04: Normal "append_error",
    fx_27_segment_cut_c27_writer_seal_error_none_c_normal_wp04: Normal "seal_error",
    fx_27_segment_cut_c27_writer_footer_sync_error_none_c_normal_wp04: Normal "footer_sync_error",
    fx_27_segment_cut_c27_writer_dir_sync_error_none_c_normal_wp04: Normal "dir_sync_error",
    fx_27_segment_cut_c27_writer_shutdown_impaired_none_c_normal_wp04: Normal "shutdown_impaired",
    fx_27_segment_cut_c27_writer_success_none_c_fixture_wp04: Fixture "success",
    fx_27_segment_cut_c27_writer_append_error_none_c_fixture_wp04: Fixture "append_error",
    fx_27_segment_cut_c27_writer_seal_error_none_c_fixture_wp04: Fixture "seal_error",
    fx_27_segment_cut_c27_writer_footer_sync_error_none_c_fixture_wp04: Fixture "footer_sync_error",
    fx_27_segment_cut_c27_writer_dir_sync_error_none_c_fixture_wp04: Fixture "dir_sync_error",
    fx_27_segment_cut_c27_writer_shutdown_impaired_none_c_fixture_wp04: Fixture "shutdown_impaired",
});

// =================================================================== c28

fn pressure(t: &Trace) {
    let low = Limits::default().low;
    t.control(Some(Arc::new(move |_p: Point, _b: u64| Control {
        sample: Some((low, 4096)),
        ..Default::default()
    })));
}

fn c28(c: &Case, v: &str) {
    let mut d = Dom::new(c);
    let s = start(&d);
    let sid = seg_id(&s);
    let r0 = d.append("c28");
    ensure!(c, d.t().flush(), "flush");
    let before = d.snap();
    match v {
        "utc_days" => {
            for k in 1..=6 {
                d.t().set_day(D0 + k);
                ensure!(c, d.t().mark() && d.t().flush(), "day {k}");
            }
            ensure!(c, d.mine().len() >= 7, "date rotations");
        }
        "accumulated_size" => {
            for _ in 0..12 {
                pads(&d, 3 * FRAME_LIMIT as u64);
                ensure!(c, d.t().rotate() && d.t().flush(), "rotate");
            }
        }
        "no_reader" => {
            for _ in 0..4 {
                ensure!(c, (0..32).all(|_| d.t().mark()) && d.t().flush(), "marks");
            }
            d.t().clear_views();
        }
        "boot" => {
            for _ in 0..3 {
                d.reopen();
                ensure!(c, d.t().mark() && d.t().flush(), "boot writes");
            }
        }
        "config_change" => {
            let fixture = c.profile == Profile::Fixture;
            let other = (!fixture).then_some(Isolation {
                storage: true,
                credentials: true,
                session: true,
                target: true,
                until_ms: u64::MAX,
                revision: 2,
            });
            d.t().configure(other).must(c, "switch profile");
            ensure!(
                c,
                d.t().ready().fixture != fixture && d.t().mark() && d.t().flush(),
                "switched"
            );
            ensure!(c, d.t().limits(Limits::default()), "limits");
            d.setup();
        }
        "withdrawal" | "cas_collection" => {
            let r_del = d.append("c28-del");
            ensure!(c, d.t().flush(), "flush c28-del");
            let g = d.store().authenticate(&d.creds.g).must(c, "auth g");
            let tok = g.issue_withdrawer().must(c, "issue withdrawer");
            g.set_withdraw(&tok, &r_del.source_id, true)
                .must(c, "grant withdraw");
            let w = d.store().authenticate(&tok).must(c, "auth withdrawer");
            w.withdraw("c28-w", &r_del.source_id, 1, "c28 retention")
                .must(c, "withdraw");
            let p = d.store().authenticate(&d.creds.p).must(c, "auth p");
            ensure!(
                c,
                p.read(&r_del.source_id, 0, 64) == Err(Error::Denied),
                "withdrawn source still readable"
            );
            ensure!(
                c,
                p.receipt("c28-del") == Err(Error::Withdrawn),
                "withdrawn receipt not Withdrawn"
            );
            drop((p, w, g));
            d.shutdown();
            let obs_before = d.snap();
            let segs_before: BTreeSet<SegId> = d.segs().into_iter().map(|x| seg_id(&x)).collect();
            if v == "cas_collection" {
                let d_r0 = sha(text("c28").as_bytes());
                let d_del = sha(text("c28-del").as_bytes());
                let orphan_bytes = b"wp04 c28 unreferenced orphan payload";
                let d_orphan = sha(orphan_bytes);
                let orphan_obj = d.root.join("objects").join(&d_orphan);
                OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o400)
                    .open(&orphan_obj)
                    .and_then(|mut f| f.write_all(orphan_bytes))
                    .must(c, "plant orphan object");
                let c1 = Store::collect(&d.root, Duration::ZERO).must(c, "Store::collect pass 1");
                ensure!(
                    c,
                    c1.quarantined == vec![d_orphan.clone()] && c1.removed.is_empty(),
                    "collect pass 1 did not quarantine orphan: {c1:?}"
                );
                ensure!(
                    c,
                    c1.retained.contains(&d_r0) && c1.retained.contains(&d_del),
                    "collect pass 1 dropped retained digests: {c1:?}"
                );
                ensure!(
                    c,
                    !orphan_obj.exists() && d.root.join("quarantine").join(&d_orphan).exists(),
                    "orphan object not moved to quarantine"
                );
                let c2 = Store::collect(&d.root, Duration::ZERO).must(c, "Store::collect pass 2");
                ensure!(
                    c,
                    c2.removed == vec![d_orphan.clone()] && c2.quarantined.is_empty(),
                    "collect pass 2 did not remove orphan: {c2:?}"
                );
                ensure!(
                    c,
                    c2.retained.contains(&d_r0) && c2.retained.contains(&d_del),
                    "collect pass 2 dropped retained digests: {c2:?}"
                );
                ensure!(
                    c,
                    !d.root.join("quarantine").join(&d_orphan).exists(),
                    "quarantined orphan not removed on pass 2"
                );
            }
            d.reopen();
            let p = d
                .store()
                .authenticate(&d.creds.p)
                .must(c, "auth p after reopen");
            ensure!(
                c,
                p.read(&r_del.source_id, 0, 64) == Err(Error::Denied),
                "withdrawn source revived on reopen"
            );
            ensure!(
                c,
                p.receipt("c28-del") == Err(Error::Withdrawn),
                "withdrawn receipt revived on reopen"
            );
            d.kept(&obs_before, &[]);
            let segs_after: BTreeSet<SegId> = d.segs().into_iter().map(|x| seg_id(&x)).collect();
            ensure!(
                c,
                segs_before.is_subset(&segs_after),
                "observation segments lost across {v}"
            );
        }
        "restore_copy" => {
            let repo = d.tmp().join("backup");
            let b = d.store().backup(&repo).must(c, "backup");
            let mut stack = vec![repo.clone()];
            while let Some(p) = stack.pop() {
                for e in fs::read_dir(&p).must(c, "walk backup").flatten() {
                    let (path, name) = (e.path(), e.file_name());
                    let bad =
                        name == "observations" || path.extension().is_some_and(|x| x == "trace");
                    ensure!(c, !bad, "backup includes observation {}", path.display());
                    if e.file_type().is_ok_and(|t| t.is_dir()) {
                        stack.push(path);
                    }
                }
            }
            let p = d.store().authenticate(&d.creds.p).must(c, "auth");
            let got = p
                .read_backup(&b, &r0.source_id, false)
                .must(c, "restore copy");
            ensure!(c, got == text("c28").as_bytes(), "restored copy differs");
        }
        "compression" => {
            pressure(d.t());
            ensure!(
                c,
                !(d.t().pad(FRAME_LIMIT) && d.t().flush()),
                "write under pressure"
            );
            ensure!(c, d.t().status().impaired, "pressure must impair");
            d.kept(&before, &[sid.clone()]);
            d.only_traces();
            d.t().control(None);
            ensure!(
                c,
                d.t().recover() && d.t().mark() && d.t().flush(),
                "recover"
            );
        }
        _ => unreachable!(),
    }
    d.kept(&before, &[sid]);
    d.only_traces();
    let p = d.store().authenticate(&d.creds.p).must(c, "auth");
    let page = p.read(&r0.source_id, 0, 4096).must(c, "unrelated read");
    ensure!(
        c,
        page.bytes == text("c28").as_bytes(),
        "business bytes changed"
    );
    let r = d.append("c28-next");
    ensure!(
        c,
        d.t().flush() && appended(&d.frames(), r.tx_seq) >= 1,
        "fresh logs"
    );
    d.audit(&[]);
}

cases!(c28 {
    fx_28_retention_c28_retain_utc_days_none_c_normal_wp04: Normal "utc_days",
    fx_28_retention_c28_retain_accumulated_size_none_c_normal_wp04: Normal "accumulated_size",
    fx_28_retention_c28_retain_no_reader_none_c_normal_wp04: Normal "no_reader",
    fx_28_retention_c28_retain_boot_none_c_normal_wp04: Normal "boot",
    fx_28_retention_c28_retain_config_change_none_c_normal_wp04: Normal "config_change",
    fx_28_retention_c28_retain_withdrawal_none_c_normal_wp04: Normal "withdrawal",
    fx_28_retention_c28_retain_cas_collection_none_c_normal_wp04: Normal "cas_collection",
    fx_28_retention_c28_retain_restore_copy_none_c_normal_wp04: Normal "restore_copy",
    fx_28_retention_c28_retain_compression_none_c_normal_wp04: Normal "compression",
    fx_28_retention_c28_retain_utc_days_none_c_fixture_wp04: Fixture "utc_days",
    fx_28_retention_c28_retain_accumulated_size_none_c_fixture_wp04: Fixture "accumulated_size",
    fx_28_retention_c28_retain_no_reader_none_c_fixture_wp04: Fixture "no_reader",
    fx_28_retention_c28_retain_boot_none_c_fixture_wp04: Fixture "boot",
    fx_28_retention_c28_retain_config_change_none_c_fixture_wp04: Fixture "config_change",
    fx_28_retention_c28_retain_withdrawal_none_c_fixture_wp04: Fixture "withdrawal",
    fx_28_retention_c28_retain_cas_collection_none_c_fixture_wp04: Fixture "cas_collection",
    fx_28_retention_c28_retain_restore_copy_none_c_fixture_wp04: Fixture "restore_copy",
    fx_28_retention_c28_retain_compression_none_c_fixture_wp04: Fixture "compression",
});

// =================================================================== c29

/// Impair through `fault`, show business continuing, recover, and return the
/// tx of a post-recovery append. `poll` controls whether status is read
/// during the fault.
fn impaired_cycle(d: &Dom, poll: bool) -> u64 {
    let (c, t) = (d.c, d.t());
    let h0 = t.status();
    let hits = fail_at(t, Point::Append, usize::MAX);
    ensure!(c, !(t.pad(4096) && t.flush()), "fault reported healthy");
    if poll {
        let h = t.status();
        ensure!(c, h.impaired && h.alerts > h0.alerts, "independent status");
    }
    let tx = d.tx_head();
    ensure!(
        c,
        d.append("c29-during").tx_seq == tx + 1,
        "observation loss blocked business"
    );
    t.control(None);
    ensure!(
        c,
        hits.load(SeqCst) >= 1 && t.recover() && t.flush(),
        "recover"
    );
    let h = t.status();
    ensure!(
        c,
        !h.impaired && h.alerts > h0.alerts && h.probes > h0.probes && h.first.is_some(),
        "history kept"
    );
    let r = d.append("c29-after");
    ensure!(c, t.flush(), "flush after");
    r.tx_seq
}

fn c29(c: &Case, v: &str) {
    if let Some(root) = child_root(c.name) {
        let d = Dom::attach(c, root);
        return say("done", json!({ "tx": impaired_cycle(&d, true) }));
    }
    let mut d = Dom::new(c);
    let s = start(&d);
    let sid = seg_id(&s);
    let before = d.snap();
    let tx = match v {
        "stderr_lost" => {
            d.shutdown();
            let done = Kid::spawn(c, &d.root, true).succeed(c);
            d.reopen();
            done["tx"].as_u64().unwrap()
        }
        "status_lost" => impaired_cycle(&d, false),
        "post_check_race" => impaired_cycle(&d, true),
        "disk_full" => {
            let t = d.t();
            let w0 = t.status().written;
            pressure(t);
            ensure!(c, !(t.pad(4096) && t.flush()), "write below low watermark");
            let h = t.status();
            ensure!(
                c,
                h.impaired && h.written == w0,
                "refused write counted as written"
            );
            let tx = d.tx_head();
            ensure!(
                c,
                d.append("c29-full").tx_seq == tx + 1,
                "business continues"
            );
            t.control(None);
            ensure!(c, t.recover() && t.flush(), "recover");
            let r = d.append("c29-after");
            ensure!(c, t.flush(), "flush");
            r.tx_seq
        }
        "queue_full" => {
            let t = d.t();
            let (cap, h0) = (t.ready().queue, t.status());
            let hold = Hold::install(t, "half_frame");
            ensure!(c, t.pad(MIN_PAD), "pad");
            hold.wait(c);
            let lost = flood(t, cap + 16);
            let h = t.status();
            ensure!(
                c,
                lost >= 16 && h.dropped - h0.dropped == lost as u64,
                "dropped {lost} vs {}",
                h.dropped - h0.dropped
            );
            ensure!(c, h.queued <= cap, "unbounded queue {} > {cap}", h.queued);
            let tx = d.tx_head();
            ensure!(
                c,
                d.append("c29-held").tx_seq == tx + 1,
                "business waited on the writer"
            );
            hold.release();
            t.cut(None);
            ensure!(
                c,
                t.flush() && !t.status().impaired && gaps(&d.frames()) >= 1,
                "gap recorded"
            );
            let r = d.append("c29-after");
            ensure!(c, t.flush(), "flush");
            r.tx_seq
        }
        "readonly" | "business_lost" => {
            let snap0 = Store::snapshot(&d.root).must(c, "snapshot before fault");
            let tx = snap0.tx_head;
            let p = (v == "business_lost")
                .then(|| d.store().authenticate(&d.creds.p).must(c, "auth p"));
            let ro = Mode::set(c, &d.obs(), 0o500);
            let objects =
                (v == "business_lost").then(|| Mode::set(c, &d.root.join("objects"), 0o500));
            let t = d.t();
            ensure!(
                c,
                !(t.rotate() && t.mark() && t.flush()),
                "read-only media reported healthy"
            );
            ensure!(c, t.status().impaired, "read-only must impair");
            if let Some(p) = p {
                ensure!(
                    c,
                    p.append("c29-lost", &text("c29-lost"), None) == Err(Error::Storage),
                    "first write without storage must fail with Error::Storage"
                );
                ensure!(
                    c,
                    d.store().status() == Err(Error::Stopped),
                    "retired connection status must be Stopped"
                );
                ensure!(
                    c,
                    p.append("c29-lost-2", &text("c29-lost-2"), None) == Err(Error::Stopped),
                    "subsequent write must be Stopped"
                );
                ensure!(
                    c,
                    d.store().authenticate(&d.creds.p).err() == Some(Error::Stopped),
                    "new auth must be Stopped"
                );
                let snap1 = Store::snapshot(&d.root).must(c, "independent snapshot during fault");
                ensure!(
                    c,
                    snap1.tx_head == tx
                        && snap1.event_head == snap0.event_head
                        && snap1.receipts == snap0.receipts,
                    "unexpected transaction while retired"
                );
                ensure!(
                    c,
                    t.ready().boot == t.boot() && t.status().impaired,
                    "control channel unavailable while retired"
                );
                drop(ro);
                ensure!(c, t.recover() && t.mark() && t.flush(), "log recovery");
                ensure!(
                    c,
                    !t.status().impaired,
                    "log channel still impaired after recovery"
                );
                ensure!(
                    c,
                    p.append("c29-lost-3", &text("c29-lost-3"), None) == Err(Error::Stopped),
                    "log recovery cleared Stopped"
                );
                ensure!(
                    c,
                    d.store().status() == Err(Error::Stopped),
                    "log recovery cleared store Stopped"
                );
                let snap2 =
                    Store::snapshot(&d.root).must(c, "independent snapshot after log recovery");
                ensure!(
                    c,
                    snap2.tx_head == tx
                        && snap2.event_head == snap0.event_head
                        && snap2.receipts == snap0.receipts,
                    "unexpected transaction after log recovery"
                );
                drop(p);
                // Cold reopen before storage repair: original keys absent, no unexpected tx.
                d.reopen();
                ensure!(
                    c,
                    d.tx_head() == tx,
                    "tx_head changed on pre-repair cold reopen"
                );
                {
                    let p_ro = d
                        .store()
                        .authenticate(&d.creds.p)
                        .must(c, "auth p on pre-repair reopen");
                    for k in ["c29-lost", "c29-lost-2", "c29-lost-3"] {
                        ensure!(
                            c,
                            p_ro.receipt(k) == Ok(None),
                            "old key {k} unexpectedly committed before repair"
                        );
                    }
                }
                // Repair storage, cold reopen again, verify old keys absent, then commit and log.
                drop(objects);
                d.reopen();
                ensure!(
                    c,
                    d.tx_head() == tx,
                    "tx_head changed across post-repair reopen"
                );
                {
                    let p_ok = d
                        .store()
                        .authenticate(&d.creds.p)
                        .must(c, "auth p after repair");
                    for k in ["c29-lost", "c29-lost-2", "c29-lost-3"] {
                        ensure!(
                            c,
                            p_ok.receipt(k) == Ok(None),
                            "old key {k} unexpectedly present after repair"
                        );
                    }
                }
                let rep = d.append("c29-repaired");
                ensure!(
                    c,
                    rep.tx_seq == tx + 1 && d.t().flush() && appended(&d.frames(), rep.tx_seq) >= 1,
                    "business after repair"
                );
                {
                    let p_ok = d
                        .store()
                        .authenticate(&d.creds.p)
                        .must(c, "auth p verify repaired");
                    ensure!(
                        c,
                        p_ok.receipt("c29-repaired") == Ok(Some(rep)),
                        "repaired receipt mismatch"
                    );
                }
            } else {
                ensure!(c, d.append("c29-ro").tx_seq == tx + 1, "business continues");
                drop(ro);
                ensure!(c, t.recover() && t.mark() && t.flush(), "recover");
            }
            let r = d.append("c29-after");
            ensure!(c, r.tx_seq == tx + 2 && d.t().flush(), "flush");
            r.tx_seq
        }
        _ => unreachable!(),
    };
    ensure!(c, appended(&d.frames(), tx) >= 1, "fresh logs after repair");
    d.kept(&before, &[sid]);
    d.audit(&[]);
}

cases!(c29 {
    fx_29_correlated_loss_c29_writer_queue_full_none_c_normal_wp04: Normal "queue_full",
    fx_29_correlated_loss_c29_writer_readonly_none_c_normal_wp04: Normal "readonly",
    fx_29_correlated_loss_c29_writer_disk_full_none_c_normal_wp04: Normal "disk_full",
    fx_29_correlated_loss_c29_writer_business_lost_none_c_normal_wp04: Normal "business_lost",
    fx_29_correlated_loss_c29_writer_stderr_lost_none_c_normal_wp04: Normal "stderr_lost",
    fx_29_correlated_loss_c29_writer_status_lost_none_c_normal_wp04: Normal "status_lost",
    fx_29_correlated_loss_c29_writer_post_check_race_none_c_normal_wp04: Normal "post_check_race",
    fx_29_correlated_loss_c29_writer_queue_full_none_c_fixture_wp04: Fixture "queue_full",
    fx_29_correlated_loss_c29_writer_readonly_none_c_fixture_wp04: Fixture "readonly",
    fx_29_correlated_loss_c29_writer_disk_full_none_c_fixture_wp04: Fixture "disk_full",
    fx_29_correlated_loss_c29_writer_business_lost_none_c_fixture_wp04: Fixture "business_lost",
    fx_29_correlated_loss_c29_writer_stderr_lost_none_c_fixture_wp04: Fixture "stderr_lost",
    fx_29_correlated_loss_c29_writer_status_lost_none_c_fixture_wp04: Fixture "status_lost",
    fx_29_correlated_loss_c29_writer_post_check_race_none_c_fixture_wp04: Fixture "post_check_race",
});

// =================================================================== c30

fn c30(c: &Case, v: &str) {
    let mut d = Dom::new(c);
    start(&d);
    for k in 0..3 {
        d.append(&format!("c30-{k}"));
        ensure!(
            c,
            d.t().flush() && d.t().rotate() && d.t().flush(),
            "seal {k}"
        );
    }
    if v == "stale_cursor" {
        return stale_cursor(&d);
    }
    let mine = d.mine();
    ensure!(
        c,
        mine.len() >= 4 && mine.iter().all(|x| x.sealed),
        "three sealed segments"
    );
    let mid = &mine[mine.len() - 2];
    let mid_id = seg_id(mid);
    let mid_path = mid.path.clone();
    let mid_boot = mid.boot.clone();
    let mid_seq = mid.seq;
    let mid_digest = mid.digest.clone();
    let mid_bytes = fs::read(&mid_path).must(c, "save original middle segment");
    let tx = d.tx_head();
    d.shutdown();
    let others: Vec<String> = rows(&d.segs())
        .into_iter()
        .filter(|r| !r.starts_with(&mid.path.display().to_string()))
        .collect();
    match v {
        "unexplained_missing" => {
            fs::remove_file(&mid.path).must(c, "remove middle");
            let segs = d.segs();
            ensure!(
                c,
                segs.iter().all(|x| seg_id(x) != mid_id),
                "missing segment fabricated"
            );
            ensure!(
                c,
                segs.iter().any(|x| x.gap),
                "unexplained loss not flagged"
            );
        }
        "manual_verified" => {
            fs::remove_file(&mid.path).must(c, "remove middle");
            let p_admin = catalog_page(&d.root, None, 64, std::slice::from_ref(mid))
                .must(c, "catalog_page verified");
            let succ_admin = p_admin
                .rows
                .iter()
                .find(|x| x.boot == mid.boot && x.seq > mid.seq)
                .must(c, "successor after verified removal");
            ensure!(
                c,
                succ_admin.gap && succ_admin.missing_before == Some(Missing::Administrative),
                "verified removal must mark Missing::Administrative, got {:?}",
                succ_admin.missing_before
            );
            let p_unk = catalog_page(&d.root, None, 64, &[]).must(c, "catalog_page unverified");
            let succ_unk = p_unk
                .rows
                .iter()
                .find(|x| x.boot == mid.boot && x.seq > mid.seq)
                .must(c, "successor without verification");
            ensure!(
                c,
                succ_unk.gap && succ_unk.missing_before == Some(Missing::Unknown),
                "unverified removal must mark Missing::Unknown, got {:?}",
                succ_unk.missing_before
            );
        }
        "damaged_digest" => {
            flip(
                c,
                &mid.path,
                HEADER as u64 + (mid.trusted - HEADER as u64) / 2,
            );
            let x = d.seg(&mid_id);
            ensure!(
                c,
                x.gap && (x.trusted < mid.trusted || !x.sealed || x.digest != mid.digest),
                "bad digest not a gap"
            );
        }
        "damaged_catalog" => {
            c.note(
                "scope_constraint",
                json!("physical footer truncation and deterministic rebuild only; no persistent sidecar catalog exists to corrupt in-memory catalog"),
            );
            OpenOptions::new()
                .write(true)
                .open(&mid.path)
                .and_then(|f| f.set_len(mid.bytes - FOOTER as u64 / 2))
                .must(c, "truncate footer");
            ensure!(
                c,
                rows(&d.segs()) == rows(&d.segs()),
                "catalog rebuild not deterministic"
            );
            let x = d.seg(&mid_id);
            ensure!(
                c,
                !x.sealed && x.gap && x.trusted == mid.trusted,
                "damaged footer page"
            );
        }
        _ => unreachable!(),
    }
    let damaged = d.snap();
    let now: Vec<String> = rows(&d.segs())
        .into_iter()
        .filter(|r| !r.starts_with(&mid.path.display().to_string()))
        .collect();
    ensure!(
        c,
        now.iter().filter(|r| others.contains(r)).count() + 1 >= others.len(),
        "undamaged segments changed"
    );
    d.reopen();
    ensure!(c, d.tx_head() == tx, "business reversed by log damage");
    let r = d.append("c30-next");
    ensure!(
        c,
        d.t().flush() && appended(&d.frames(), r.tx_seq) >= 1,
        "fresh logs"
    );
    d.kept(&damaged, &[]);

    // Restore the original middle segment and verify permissions, continuity, and cutoff.
    let next_boot = d.t().boot().to_string();
    d.shutdown();
    OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&mid_path)
        .and_then(|mut f| f.write_all(&mid_bytes))
        .must(c, "restore original middle segment");
    fs::set_permissions(&mid_path, fs::Permissions::from_mode(0o600))
        .must(c, "chmod restored middle segment");
    let dm = fs::symlink_metadata(d.obs()).must(c, "obs permissions after restore");
    let fm = fs::symlink_metadata(&mid_path).must(c, "restored segment permissions");
    ensure!(
        c,
        dm.is_dir() && dm.permissions().mode() & 0o077 == 0,
        "observations permissions widened after restore"
    );
    ensure!(
        c,
        fm.is_file() && fm.permissions().mode() & 0o077 == 0,
        "restored segment permissions widened"
    );
    let restored = catalog_page(&d.root, None, 64, &[]).must(c, "catalog_page after restore");
    let r_mid = restored
        .rows
        .iter()
        .find(|x| x.boot == mid_boot && x.seq == mid_seq)
        .must(c, "restored middle segment missing");
    ensure!(
        c,
        r_mid.sealed && !r_mid.gap && r_mid.digest == mid_digest && r_mid.missing_before.is_none(),
        "restored middle segment not clean: {r_mid:?}"
    );
    let r_succ = restored
        .rows
        .iter()
        .find(|x| x.boot == mid_boot && x.seq == mid_seq + 1)
        .must(c, "successor of restored middle segment missing");
    ensure!(
        c,
        r_succ.sealed && !r_succ.gap && r_succ.missing_before.is_none(),
        "continuity not restored at successor: {r_succ:?}"
    );
    let cutoff = restored
        .rows
        .iter()
        .filter(|x| x.boot == next_boot)
        .last()
        .must(c, "cutoff segment for next boot missing");
    ensure!(
        c,
        cutoff.sealed && !cutoff.gap && cutoff.missing_before.is_none(),
        "cutoff segment not cleanly sealed: {cutoff:?}"
    );
    ensure!(
        c,
        appended(&d.frames(), r.tx_seq) >= 1,
        "c30-next frame lost after restore"
    );
    d.reopen();
    ensure!(
        c,
        d.tx_head() == tx + 1,
        "tx_head mismatch after restore reopen"
    );
    let who = d
        .store()
        .authenticate(&d.creds.p)
        .must(c, "auth p after restore")
        .binding()
        .must(c, "binding")
        .principal;
    let g = d
        .t()
        .grant(&who, "session-restore", "main", Capability::Observe);
    if c.profile == Profile::Normal {
        ensure!(
            c,
            g.is_err(),
            "normal profile issued observe grant after restore"
        );
    } else {
        let g = g.must(c, "observe grant after restore");
        let mut pages = Vec::new();
        let mut cur: Option<String> = None;
        for _ in 0..10_000 {
            let p = d
                .store()
                .evidence(&g, "", cur.as_deref(), 4)
                .must(c, "evidence after restore");
            let (done, next) = (p.done, p.next.clone());
            pages.push(p);
            if done {
                break;
            }
            cur = Some(next.must(c, "next before done"));
        }
        ensure!(
            c,
            !pages.is_empty()
                && pages.last().unwrap().done
                && verify_pages(&pages)
                && pages.iter().all(|p| !p.gap),
            "fixture evidence view failed after restore"
        );
    }
    d.audit(&[]);
}

fn stale_cursor(d: &Dom) {
    let (c, t) = (d.c, d.t());
    // Host-side CatalogCursor is reachable in both Normal and Fixture profiles.
    let p1 = catalog_page(&d.root, None, 1, &[]).must(c, "host catalog_page 1");
    let cur1 = p1.next.clone().must(c, "host cursor 1");
    let p2 = catalog_page(&d.root, Some(&cur1), 1, &[]).must(c, "host catalog_page 2");
    ensure!(
        c,
        p2.rows.len() == 1 && p2.rows[0].seq > p1.rows[0].seq,
        "host cursor did not advance"
    );
    let other_root = d.tmp().join("other-cursor-domain");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&other_root)
        .must(c, "other cursor root");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(other_root.join("observations"))
        .must(c, "other cursor obs");
    ensure!(
        c,
        catalog_page(&other_root, Some(&cur1), 1, &[]).is_err(),
        "host cursor accepted on wrong root"
    );
    let copy_root = d.tmp().join("cursor-copy-domain");
    let copy_obs = copy_root.join("observations");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&copy_root)
        .must(c, "copy cursor root");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&copy_obs)
        .must(c, "copy cursor obs");
    for src in files(&d.obs()) {
        let name = src.file_name().must(c, "segment filename");
        let bytes = fs::read(&src).must(c, "read segment for cursor copy");
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(copy_obs.join(name))
            .and_then(|mut f| f.write_all(&bytes))
            .must(c, "write segment copy");
    }
    let cp1 = catalog_page(&copy_root, None, 1, &[]).must(c, "copy catalog_page 1");
    let ccur = cp1.next.clone().must(c, "copy cursor 1");
    let anchor_path = cp1.rows[0].path.clone();
    let anchor_bytes = fs::read(&anchor_path).must(c, "read anchor copy");
    flip(c, &anchor_path, anchor_bytes.len() as u64 - 1);
    ensure!(
        c,
        catalog_page(&copy_root, Some(&ccur), 1, &[]).is_err(),
        "stale host cursor accepted after anchor tamper"
    );
    fs::write(&anchor_path, &anchor_bytes).must(c, "restore anchor copy");
    let mut total_rows = 0usize;
    let mut host_cur: Option<CatalogCursor> = None;
    for _ in 0..10_000 {
        let page =
            catalog_page(&copy_root, host_cur.as_ref(), 2, &[]).must(c, "fresh host catalog_page");
        ensure!(
            c,
            page.rows.iter().all(|r| !r.gap),
            "fresh host catalog_page reported unexpected gap"
        );
        total_rows += page.rows.len();
        host_cur = page.next;
        if host_cur.is_none() {
            break;
        }
    }
    ensure!(
        c,
        host_cur.is_none() && total_rows == d.segs().len(),
        "fresh host traversal incomplete ({total_rows})"
    );

    // Executor observation view cursor: refused in Normal, verified in Fixture.
    let who = d
        .store()
        .authenticate(&d.creds.p)
        .must(c, "auth p")
        .binding()
        .must(c, "binding")
        .principal;
    let g = t.grant(&who, "session-1", "main", Capability::Observe);
    if c.profile == Profile::Normal {
        ensure!(c, g.is_err(), "normal profile issued an observation grant");
        c.note(
            "profile_constraint",
            json!("Normal profile refuses Capability::Observe; host CatalogCursor staleness verified above"),
        );
        return;
    }
    let g = g.must(c, "observe grant");
    let first = d.store().evidence(&g, "", None, 1).must(c, "first page");
    let token = first.next.clone().must(c, "continuation");
    t.clear_views();
    ensure!(
        c,
        d.store().evidence(&g, "", Some(&token), 1).is_err(),
        "stale cursor accepted"
    );
    let mut pages = Vec::new();
    let mut cur: Option<String> = None;
    for _ in 0..10_000 {
        let p = d
            .store()
            .evidence(&g, "", cur.as_deref(), 2)
            .must(c, "fresh view");
        let (done, next) = (p.done, p.next.clone());
        pages.push(p);
        if done {
            break;
        }
        cur = Some(next.must(c, "next before done"));
    }
    ensure!(
        c,
        pages.len() >= 2 && pages.last().unwrap().done,
        "fresh view completes"
    );
    ensure!(
        c,
        verify_pages(&pages) && pages.iter().all(|p| !p.gap),
        "fresh view verifies"
    );
}

cases!(c30 {
    fx_30_manifest_damage_c30_catalog_unexplained_missing_none_c_normal_wp04: Normal "unexplained_missing",
    fx_30_manifest_damage_c30_catalog_manual_verified_none_c_normal_wp04: Normal "manual_verified",
    fx_30_manifest_damage_c30_catalog_damaged_digest_none_c_normal_wp04: Normal "damaged_digest",
    fx_30_manifest_damage_c30_catalog_damaged_catalog_none_c_normal_wp04: Normal "damaged_catalog",
    fx_30_manifest_damage_c30_catalog_stale_cursor_none_c_normal_wp04: Normal "stale_cursor",
    fx_30_manifest_damage_c30_catalog_unexplained_missing_none_c_fixture_wp04: Fixture "unexplained_missing",
    fx_30_manifest_damage_c30_catalog_manual_verified_none_c_fixture_wp04: Fixture "manual_verified",
    fx_30_manifest_damage_c30_catalog_damaged_digest_none_c_fixture_wp04: Fixture "damaged_digest",
    fx_30_manifest_damage_c30_catalog_damaged_catalog_none_c_fixture_wp04: Fixture "damaged_catalog",
    fx_30_manifest_damage_c30_catalog_stale_cursor_none_c_fixture_wp04: Fixture "stale_cursor",
});

// =================================================================== c31

/// Parks the worker at `stage` (reached by `trigger`), drops observations,
/// then releases. Returns the exact number dropped.
fn losses(
    d: &Dom,
    stage: &'static str,
    trigger: impl FnOnce(&Trace) -> bool,
    then: impl FnOnce(&Trace),
) -> u64 {
    let (c, t) = (d.c, d.t());
    let d0 = t.status().dropped;
    let hold = Hold::install(t, stage);
    ensure!(c, trigger(t), "trigger");
    hold.wait(c);
    let lost = flood(t, t.ready().queue + 8) as u64;
    ensure!(
        c,
        lost >= 8 && t.status().dropped - d0 == lost,
        "drop count"
    );
    then(t);
    drop(hold);
    t.cut(None);
    lost
}

fn same_tail(c: &Case, label: &str, a: &Segment, b: &Segment) {
    ensure!(
        c,
        a.sealed == b.sealed
            && a.gap == b.gap
            && a.complete == b.complete
            && a.lost == b.lost
            && a.first == b.first
            && a.last == b.last
            && a.gap_digest == b.gap_digest
            && a.digest == b.digest
            && a.trusted == b.trusted
            && a.bytes == b.bytes,
        "{label}: segment tail changed across reopen: before={a:?} after={b:?}"
    );
}

/// Submits ordinary `mark()` frames until exactly `target` queue rejections
/// occur (requiring the worker to be parked so the bounded queue fills).
fn reject_exact(c: &Case, t: &Trace, target: u64) -> (u64, u64) {
    let cap = t.ready().queue;
    let mut accepted = 0u64;
    let mut rejected = 0u64;
    let max_attempts = cap as u64 + target + 16;
    for _ in 0..max_attempts {
        if rejected == target {
            break;
        }
        if t.mark() {
            accepted += 1;
        } else {
            rejected += 1;
        }
    }
    ensure!(
        c,
        rejected == target,
        "expected {target} rejections, got {rejected} (accepted {accepted}, cap {cap})"
    );
    (accepted, rejected)
}

#[derive(Default)]
struct GapGate {
    armed: bool,
    seen: usize,
    target: usize,
    held: bool,
    open: bool,
}

/// Parks the worker inside the existing `GuardHook` at `Point::Gap` while
/// returning `Control::default()` (no fake sampling or synthetic I/O error).
struct GapHold(Arc<(Mutex<GapGate>, Condvar)>);

impl GapHold {
    fn install(t: &Trace, target_hit: usize) -> GapHold {
        let g = Arc::new((
            Mutex::new(GapGate {
                armed: true,
                target: target_hit,
                ..GapGate::default()
            }),
            Condvar::new(),
        ));
        let k = g.clone();
        t.control(Some(Arc::new(move |p: Point, _b: u64| {
            if p == Point::Gap {
                let (m, cv) = &*k;
                let mut st = m.lock().unwrap();
                if st.armed {
                    st.seen += 1;
                    if st.seen == st.target {
                        st.armed = false;
                        st.held = true;
                        cv.notify_all();
                        drop(cv.wait_while(st, |st| !st.open).unwrap());
                    }
                }
            }
            Control::default()
        })));
        GapHold(g)
    }
    fn wait(&self, c: &Case) {
        let (m, cv) = &*self.0;
        let (st, _) = cv
            .wait_timeout_while(m.lock().unwrap(), LIMIT, |st| !st.held)
            .unwrap();
        ensure!(c, st.held, "worker never reached Point::Gap guard");
    }
    fn release(&self) {
        let (m, cv) = &*self.0;
        m.lock().unwrap().open = true;
        cv.notify_all();
    }
}
impl Drop for GapHold {
    fn drop(&mut self) {
        self.release();
    }
}

/// Verifies a sealed segment's fixed-width 160-byte footer directly on disk
/// alongside `gap_digest` and the catalog entry fields.
fn verify_footer_bytes(
    c: &Case,
    raw: &[RawFrame],
    seg: &Segment,
    want_lost: u64,
    want_complete: bool,
) {
    let sid = seg_id(seg);
    ensure!(
        c,
        seg.sealed && seg.bytes == seg.trusted + FOOTER as u64,
        "{sid:?}: footer misplaced"
    );
    ensure!(
        c,
        seg.first.is_some() && seg.last.is_some() && seg.first <= seg.last,
        "{sid:?}: tail range invalid {:?}..{:?}",
        seg.first,
        seg.last
    );
    let b = fs::read(&seg.path).must(c, "read sealed segment for footer");
    ensure!(
        c,
        b.len() == seg.bytes as usize && b.len() >= HEADER + FOOTER,
        "{sid:?}: file len mismatch"
    );
    let tail = &b[b.len() - FOOTER..];
    ensure!(
        c,
        &tail[..8] == b"SEND0001",
        "{sid:?}: footer magic mismatch"
    );
    ensure!(
        c,
        Sha256::digest(&tail[..128])[..] == tail[128..],
        "{sid:?}: footer checksum mismatch"
    );
    let frame_count = u64::from_le_bytes(tail[24..32].try_into().unwrap());
    let foot_lost = u64::from_le_bytes(tail[32..40].try_into().unwrap());
    let foot_complete = tail[40];
    let mut gap_sha = Sha256::new();
    for f in raw.iter().filter(|f| f.seg == sid && f.is_gap) {
        gap_sha.update(&f.raw_bytes);
    }
    let want_gap_digest = gap_sha.finalize();
    ensure!(
        c,
        frame_count == seg.frames,
        "{sid:?}: footer frames {frame_count} != {}",
        seg.frames
    );
    ensure!(
        c,
        foot_lost == want_lost,
        "{sid:?}: footer lost {foot_lost} != {want_lost}"
    );
    ensure!(
        c,
        foot_complete == u8::from(want_complete),
        "{sid:?}: footer complete {foot_complete} != {}",
        u8::from(want_complete)
    );
    ensure!(
        c,
        &tail[48..80] == want_gap_digest.as_slice(),
        "{sid:?}: footer gap_digest bytes mismatch"
    );
    let want_hex = hex::encode(want_gap_digest);
    ensure!(
        c,
        seg.lost == want_lost
            && seg.complete == want_complete
            && seg.gap == (want_lost != 0 || !want_complete)
            && seg.gap_digest.as_deref() == Some(want_hex.as_str()),
        "{sid:?}: catalog footer fields mismatch: {seg:?} (want lost={want_lost}, complete={want_complete})"
    );
}

fn check_gap_frame(c: &Case, f: &RawFrame, want_lost: u64, want_known: bool) -> u64 {
    ensure!(
        c,
        f.val.get("stage").and_then(Value::as_str) == Some("gap"),
        "gap frame stage != gap: {}",
        f.val
    );
    ensure!(
        c,
        f.val.get("lost").and_then(Value::as_u64) == Some(want_lost),
        "gap frame lost != {want_lost}: {}",
        f.val
    );
    ensure!(
        c,
        f.val.get("known").and_then(Value::as_bool) == Some(want_known),
        "gap frame known != {want_known}: {}",
        f.val
    );
    f.val
        .get("detail_seq")
        .and_then(Value::as_u64)
        .must(c, "gap detail_seq")
}

fn check_receipt_intact(c: &Case, d: &Dom, key: &str, expected_tx: u64) {
    let p = d
        .store()
        .authenticate(&d.creds.p)
        .must(c, "auth p for receipt check");
    let rec = p
        .receipt(key)
        .must(c, "receipt lookup")
        .must(c, &format!("receipt {key} missing"));
    ensure!(
        c,
        rec.tx_seq == expected_tx,
        "receipt {key} tx mismatch: {} != {expected_tx}",
        rec.tx_seq
    );
    let page = p
        .read(&rec.source_id, 0, 4096)
        .must(c, "read original business bytes");
    ensure!(
        c,
        page.bytes == text(key).as_bytes(),
        "business bytes mismatch for {key}"
    );
}

fn run_concurrent_gap_case(c: &Case, label: &str, limit: u64, second_rejects: u64) {
    let mut d = Dom::new(c);
    ensure!(
        c,
        d.t().pending_capacity(limit),
        "{label}: pending_capacity({limit})"
    );
    let s = start(&d);
    let sid = seg_id(&s);
    let key = format!("c31-ovf-{label}");
    let r = d.append(&key);
    ensure!(c, d.t().flush(), "{label}: flush before hold");

    let hold = Hold::install(d.t(), "half_frame");
    ensure!(c, d.t().pad(MIN_PAD), "{label}: pad");
    hold.wait(c);

    let d0 = d.t().status().dropped;
    let (_acc1, rej1) = reject_exact(c, d.t(), limit + 1);
    let st1 = d.t().status();
    ensure!(
        c,
        rej1 == limit + 1
            && st1.dropped - d0 == limit + 1
            && st1.pending_loss == limit
            && st1.pending_overflow,
        "{label}: pre-gap overflow state mismatch: {st1:?}"
    );

    let gap_hold = GapHold::install(d.t(), 1);
    hold.release();
    d.t().cut(None);
    gap_hold.wait(c);

    let st_parked = d.t().status();
    ensure!(
        c,
        st_parked.pending_loss == limit && st_parked.pending_overflow,
        "{label}: pending batch acknowledged before gap write finished: {st_parked:?}"
    );
    let (_acc2, rej2) = reject_exact(c, d.t(), second_rejects);
    let st_during = d.t().status();
    ensure!(
        c,
        rej2 == second_rejects
            && st_during.dropped - d0 == (limit + 1) + second_rejects
            && st_during.pending_loss == limit
            && st_during.pending_overflow,
        "{label}: concurrent loss while parked corrupted pending state: {st_during:?}"
    );

    gap_hold.release();
    d.t().control(None);
    ensure!(
        c,
        d.t().flush() && d.t().rotate() && d.t().flush(),
        "{label}: flush and seal affected volume"
    );
    let affected = d.seg(&sid);

    // A later clean interval may proceed normally, without certifying the earlier unknown volume.
    ensure!(
        c,
        d.t().mark() && d.t().flush() && d.t().rotate() && d.t().flush(),
        "{label}: clean interval"
    );
    let clean = d.cur();
    let clean_id = seg_id(&clean);
    ensure!(
        c,
        clean_id != sid && clean.sealed && !clean.gap && clean.complete && clean.lost == 0,
        "{label}: clean interval failed: {clean:?}"
    );

    let raw = audit_frames(c, &d, &[(sid.clone(), MIN_PAD, None)]);
    let gfs: Vec<&RawFrame> = raw.iter().filter(|f| f.seg == sid && f.is_gap).collect();
    ensure!(
        c,
        gfs.len() == 2,
        "{label}: expected 2 successive gap frames, got {}",
        gfs.len()
    );
    let seq0 = check_gap_frame(c, gfs[0], limit, false);
    let (want_lost2, want_known2) = if second_rejects > limit {
        (limit, false)
    } else {
        (second_rejects, true)
    };
    let seq1 = check_gap_frame(c, gfs[1], want_lost2, want_known2);
    ensure!(
        c,
        seq1 > seq0,
        "{label}: gap detail_seq did not advance: {seq0} -> {seq1}"
    );

    verify_footer_bytes(c, &raw, &affected, u64::MAX, false);
    verify_footer_bytes(c, &raw, &clean, 0, true);
    ensure!(
        c,
        appended(&d.frames(), r.tx_seq) >= 1,
        "{label}: business append frame missing"
    );
    d.audit(&[]);

    d.reopen();
    same_tail(c, &format!("{label} affected"), &affected, &d.seg(&sid));
    same_tail(c, &format!("{label} clean"), &clean, &d.seg(&clean_id));
    check_receipt_intact(c, &d, &key, r.tx_seq);
}

fn c31_overflow_extra(c: &Case) {
    const OVF_LIMIT: u64 = 8;

    // 1. Reduced-capacity contract, at-capacity vs. +1 rejection, unknown footer,
    //    subsequent clean interval, and reopen verification by (boot, seq).
    let mut d_cap = Dom::new(c);
    ensure!(
        c,
        !d_cap.t().pending_capacity(0),
        "pending_capacity(0) must be rejected"
    );
    ensure!(
        c,
        d_cap.t().pending_capacity(OVF_LIMIT),
        "first pending_capacity({OVF_LIMIT}) must succeed"
    );
    ensure!(
        c,
        !d_cap.t().pending_capacity(OVF_LIMIT + 1),
        "second pending_capacity must be rejected"
    );
    let s = start(&d_cap);
    let sid = seg_id(&s);
    let r = d_cap.append("c31-ovf-cap");
    ensure!(c, d_cap.t().flush(), "ovf-cap: flush");
    let hold = Hold::install(d_cap.t(), "half_frame");
    ensure!(c, d_cap.t().pad(MIN_PAD), "ovf-cap: pad");
    hold.wait(c);
    let d0 = d_cap.t().status().dropped;
    let (_acc, rej) = reject_exact(c, d_cap.t(), OVF_LIMIT);
    let st_exact = d_cap.t().status();
    ensure!(
        c,
        rej == OVF_LIMIT
            && st_exact.dropped - d0 == OVF_LIMIT
            && st_exact.pending_loss == OVF_LIMIT
            && !st_exact.pending_overflow,
        "at-capacity state mismatch: {st_exact:?}"
    );
    ensure!(
        c,
        !d_cap.t().mark(),
        "one more mark at capacity must be rejected"
    );
    let st_over = d_cap.t().status();
    ensure!(
        c,
        st_over.dropped - d0 == OVF_LIMIT + 1
            && st_over.pending_loss == OVF_LIMIT
            && st_over.pending_overflow,
        "one-past-capacity state mismatch: {st_over:?}"
    );
    hold.release();
    d_cap.t().cut(None);
    ensure!(
        c,
        d_cap.t().flush() && d_cap.t().rotate() && d_cap.t().flush(),
        "ovf-cap: flush and seal"
    );
    let affected = d_cap.seg(&sid);

    ensure!(
        c,
        d_cap.t().mark() && d_cap.t().flush() && d_cap.t().rotate() && d_cap.t().flush(),
        "ovf-cap: clean interval"
    );
    let clean = d_cap.cur();
    let clean_id = seg_id(&clean);
    ensure!(
        c,
        clean_id != sid && clean.sealed && !clean.gap && clean.complete && clean.lost == 0,
        "ovf-cap: clean interval failed: {clean:?}"
    );
    let raw = audit_frames(c, &d_cap, &[(sid.clone(), MIN_PAD, None)]);
    let gfs: Vec<&RawFrame> = raw.iter().filter(|f| f.seg == sid && f.is_gap).collect();
    ensure!(
        c,
        gfs.len() == 1,
        "ovf-cap: expected 1 gap frame, got {}",
        gfs.len()
    );
    check_gap_frame(c, gfs[0], OVF_LIMIT, false);
    verify_footer_bytes(c, &raw, &affected, u64::MAX, false);
    verify_footer_bytes(c, &raw, &clean, 0, true);
    ensure!(
        c,
        appended(&d_cap.frames(), r.tx_seq) >= 1,
        "ovf-cap: business frame missing"
    );
    d_cap.audit(&[]);
    d_cap.reopen();
    same_tail(c, "overflow cap affected", &affected, &d_cap.seg(&sid));
    same_tail(c, "overflow cap clean", &clean, &d_cap.seg(&clean_id));
    check_receipt_intact(c, &d_cap, "c31-ovf-cap", r.tx_seq);

    // 2. pending_capacity must be rejected once pending_loss is nonzero.
    let d_nonzero = Dom::new(c);
    start(&d_nonzero);
    let hold_nz = Hold::install(d_nonzero.t(), "half_frame");
    ensure!(c, d_nonzero.t().pad(MIN_PAD), "ovf-nz: pad");
    hold_nz.wait(c);
    reject_exact(c, d_nonzero.t(), 1);
    ensure!(
        c,
        d_nonzero.t().status().pending_loss == 1 && !d_nonzero.t().pending_capacity(4),
        "pending_capacity must be rejected when pending_loss > 0"
    );
    hold_nz.release();
    d_nonzero.t().cut(None);
    ensure!(c, d_nonzero.t().flush(), "ovf-nz: flush");

    // 3. Concurrent batches while an overflowing first gap write is parked at Point::Gap.
    run_concurrent_gap_case(c, "conc_small", OVF_LIMIT, 2);
    run_concurrent_gap_case(c, "conc_ovf", OVF_LIMIT, OVF_LIMIT + 1);

    // 4. Failed overflowing Point::Gap write retains (OVF_LIMIT, overflow=true).
    let mut d_fail = Dom::new(c);
    ensure!(
        c,
        d_fail.t().pending_capacity(OVF_LIMIT),
        "ovf-fail: pending_capacity"
    );
    let sf = start(&d_fail);
    let sf_id = seg_id(&sf);
    let rf = d_fail.append("c31-ovf-fail");
    ensure!(c, d_fail.t().flush(), "ovf-fail: flush");
    let hits: Arc<Mutex<Vec<(Point, u64)>>> = Arc::new(Mutex::new(Vec::new()));
    let h_rec = hits.clone();
    let hold_f = Hold::install(d_fail.t(), "half_frame");
    ensure!(c, d_fail.t().pad(MIN_PAD), "ovf-fail: pad");
    hold_f.wait(c);
    reject_exact(c, d_fail.t(), OVF_LIMIT + 1);
    d_fail.t().control(Some(Arc::new(move |p: Point, b: u64| {
        if matches!(p, Point::Gap | Point::Append) {
            h_rec.lock().unwrap().push((p, b));
            Control {
                fail_io: true,
                ..Default::default()
            }
        } else {
            Control::default()
        }
    })));
    hold_f.release();
    d_fail.t().cut(None);
    ensure!(
        c,
        !d_fail.t().flush(),
        "ovf-fail: failed overflowing gap write reported healthy"
    );
    ensure!(
        c,
        hits.lock().unwrap().iter().any(|(p, _)| *p == Point::Gap),
        "ovf-fail: Point::Gap not hit"
    );
    let st_fail = d_fail.t().status();
    ensure!(
        c,
        st_fail.impaired
            && st_fail.pending_loss == OVF_LIMIT
            && st_fail.pending_overflow
            && st_fail.first_missing.is_some()
            && st_fail.last_missing.is_some(),
        "ovf-fail: failed gap write did not retain overflowing pending losses: {st_fail:?}"
    );
    let abandoned = d_fail.seg(&sf_id);
    ensure!(
        c,
        !abandoned.sealed && abandoned.gap && !abandoned.complete,
        "ovf-fail: abandoned segment certified"
    );
    d_fail.t().control(None);
    ensure!(
        c,
        d_fail.t().recover()
            && d_fail.t().mark()
            && d_fail.t().flush()
            && d_fail.t().rotate()
            && d_fail.t().flush(),
        "ovf-fail: recover and seal successor"
    );
    let succ = d_fail.cur();
    let succ_id = seg_id(&succ);
    ensure!(
        c,
        succ_id != sf_id && succ.sealed && succ.gap && !succ.complete && succ.lost == u64::MAX,
        "ovf-fail: successor lost overflow state: {succ:?}"
    );
    let raw_f = audit_frames(c, &d_fail, &[(sf_id.clone(), MIN_PAD, None)]);
    let gfs_f: Vec<&RawFrame> = raw_f
        .iter()
        .filter(|f| f.seg == succ_id && f.is_gap)
        .collect();
    ensure!(
        c,
        gfs_f.len() == 1,
        "ovf-fail: expected 1 gap frame in successor, got {}",
        gfs_f.len()
    );
    check_gap_frame(c, gfs_f[0], OVF_LIMIT, false);
    verify_footer_bytes(c, &raw_f, &succ, u64::MAX, false);
    ensure!(
        c,
        appended(&d_fail.frames(), rf.tx_seq) >= 1,
        "ovf-fail: business frame missing"
    );
    d_fail.audit(&[]);
    d_fail.reopen();
    same_tail(
        c,
        "overflow fail abandoned",
        &abandoned,
        &d_fail.seg(&sf_id),
    );
    same_tail(c, "overflow fail successor", &succ, &d_fail.seg(&succ_id));
    check_receipt_intact(c, &d_fail, "c31-ovf-fail", rf.tx_seq);
}

fn c31(c: &Case, v: &str) {
    let mut d = Dom::new(c);
    let s = start(&d);
    let sid = seg_id(&s);
    let r = d.append("c31");
    ensure!(c, d.t().flush(), "flush");
    let mut expected_pads: Vec<(SegId, usize, Option<u64>)> = Vec::new();
    match v {
        "fits" | "repeated_loss" => {
            let rounds = if v == "fits" { 1 } else { 3 };
            let mut lost = 0;
            for _ in 0..rounds {
                lost += losses(&d, "half_frame", |t| t.pad(MIN_PAD), |_| {});
                expected_pads.push((sid.clone(), MIN_PAD, None));
                ensure!(c, d.t().flush(), "flush after loss");
            }
            let n = gaps(&d.frames());
            ensure!(
                c,
                (1..=rounds).contains(&n),
                "{n} gap frames for {lost} losses in {rounds} rounds"
            );
            ensure!(
                c,
                seg_id(&d.cur()) == sid,
                "gap detail spilled although it fits"
            );
            ensure!(c, d.t().rotate() && d.t().flush(), "seal");
            let x = d.seg(&sid);
            ensure!(
                c,
                x.sealed && x.gap && x.complete && x.lost == lost,
                "gap footer lost {} != {lost} (complete={})",
                x.lost,
                x.complete
            );
            ensure!(
                c,
                x.first.is_some() && x.last.is_some() && x.first <= x.last,
                "tail range {:?}..{:?}",
                x.first,
                x.last
            );
            ensure!(c, x.trusted + FOOTER as u64 == x.bytes, "gap footer");
            d.reopen();
            same_tail(c, v, &x, &d.seg(&sid));
        }
        "next_segment" => {
            let mut off = flen(&d.seg(&sid).path);
            for sz in fill_to(&d, &sid, CAP) {
                expected_pads.push((sid.clone(), sz, Some(off)));
                off += sz as u64;
            }
            ensure!(c, off == CAP, "fill_to CAP pad sum {off} != {CAP}");
            let lost = losses(&d, "create", |t| t.mark(), |_| {});
            ensure!(
                c,
                d.t().flush() && d.t().rotate() && d.t().flush(),
                "seal successor"
            );
            let (old, new) = (d.seg(&sid), d.cur());
            let new_id = seg_id(&new);
            ensure!(
                c,
                old.sealed
                    && !old.gap
                    && old.complete
                    && old.lost == 0
                    && old.bytes == VOLUME_LIMIT,
                "full predecessor: {old:?}"
            );
            ensure!(
                c,
                old.first.is_some() && old.last.is_some() && old.first <= old.last,
                "predecessor tail range"
            );
            ensure!(
                c,
                new_id != sid
                    && new.sealed
                    && new.gap
                    && new.complete
                    && new.lost == lost
                    && gaps(&d.frames()) >= 1,
                "detail in successor: {new:?} (expected lost={lost})"
            );
            ensure!(
                c,
                new.first.is_some()
                    && new.last.is_some()
                    && new.first <= new.last
                    && new.trusted + FOOTER as u64 == new.bytes,
                "successor tail bounds"
            );
            d.reopen();
            same_tail(c, "next_segment old", &old, &d.seg(&sid));
            same_tail(c, "next_segment new", &new, &d.seg(&new_id));
        }
        "detail_lost" => {
            let hits: Arc<Mutex<Vec<(Point, u64)>>> = Arc::new(Mutex::new(Vec::new()));
            let h_rec = hits.clone();
            let lost0 = losses(
                &d,
                "half_frame",
                |t| t.pad(MIN_PAD),
                move |t| {
                    t.control(Some(Arc::new(move |p: Point, b: u64| {
                        if matches!(p, Point::Gap | Point::Append) {
                            h_rec.lock().unwrap().push((p, b));
                            Control {
                                fail_io: true,
                                ..Default::default()
                            }
                        } else {
                            Control::default()
                        }
                    })));
                },
            );
            expected_pads.push((sid.clone(), MIN_PAD, None));
            ensure!(c, !d.t().flush(), "detail write failure reported healthy");
            let pts = hits.lock().unwrap().clone();
            c.note(
                "detail_lost_hits",
                json!(
                    pts.iter()
                        .map(|(p, b)| json!({ "point": format!("{p:?}"), "bytes": b }))
                        .collect::<Vec<_>>()
                ),
            );
            ensure!(
                c,
                pts.iter().any(|(p, _)| *p == Point::Gap),
                "Point::Gap was not hit: {pts:?}"
            );
            let st = d.t().status();
            ensure!(
                c,
                st.impaired
                    && st.pending_loss >= lost0
                    && st.first_missing.is_some()
                    && st.last_missing.is_some(),
                "detail loss health state incomplete: {st:?}"
            );
            let x = d.seg(&sid);
            ensure!(
                c,
                !x.sealed && x.gap && !x.complete,
                "abandoned segment certified without gap details: {x:?}"
            );
            d.t().control(None);
            ensure!(
                c,
                d.t().recover() && d.t().mark() && d.t().flush() && d.t().rotate() && d.t().flush(),
                "recover"
            );
            let succ = d.cur();
            let succ_id = seg_id(&succ);
            ensure!(
                c,
                succ_id != sid && succ.sealed && succ.gap && succ.complete && succ.lost >= lost0,
                "successor after detail_lost missing gap record: {succ:?}"
            );
            ensure!(
                c,
                succ.first.is_some()
                    && succ.last.is_some()
                    && succ.first <= succ.last
                    && succ.trusted + FOOTER as u64 == succ.bytes,
                "successor tail bounds"
            );
            d.reopen();
            same_tail(c, "detail_lost abandoned", &x, &d.seg(&sid));
            same_tail(c, "detail_lost successor", &succ, &d.seg(&succ_id));
        }
        "overflow" => {
            ensure!(
                c,
                merge_loss(Some(u64::MAX), Some(1)).is_none(),
                "u64::MAX + 1 must overflow to None"
            );
            ensure!(
                c,
                merge_loss(Some(u64::MAX), Some(0)) == Some(u64::MAX),
                "u64::MAX + 0 stays Some(u64::MAX)"
            );
            ensure!(
                c,
                merge_loss(None, Some(1)).is_none(),
                "None + 1 stays None"
            );
            ensure!(
                c,
                merge_loss(Some(5), None).is_none(),
                "5 + None stays None"
            );
            ensure!(
                c,
                merge_loss(None, None).is_none(),
                "None + None stays None"
            );
            ensure!(c, merge_loss(Some(3), Some(4)) == Some(7), "3 + 4 == 7");
            let lost = losses(&d, "half_frame", |t| t.pad(MIN_PAD), |_| {});
            expected_pads.push((sid.clone(), MIN_PAD, None));
            ensure!(
                c,
                d.t().flush() && d.t().rotate() && d.t().flush(),
                "seal after loss"
            );
            let x = d.seg(&sid);
            ensure!(
                c,
                x.sealed && x.gap && x.complete && x.lost == lost,
                "known loss footer lost {} != {lost} (complete={})",
                x.lost,
                x.complete
            );
            ensure!(
                c,
                x.first.is_some()
                    && x.last.is_some()
                    && x.first <= x.last
                    && x.trusted + FOOTER as u64 == x.bytes,
                "known loss tail bounds"
            );
            d.reopen();
            same_tail(c, "overflow known", &x, &d.seg(&sid));
            c31_overflow_extra(c);
            c.note(
                "overflow_scope",
                json!({
                    "exact_u64_merge_loss_boundary": "verified directly via merge_loss(Some(u64::MAX), Some(1)) == None and related cases",
                    "reduced_capacity_writer_check": "verified via cfg(test) Trace::pending_capacity(8) on real queue rejections, Point::Gap GuardHook parking, detail bytes, 160-byte footer bytes, gap_digest, catalog, and reopen",
                    "unexecuted_physical_2_pow_64": "not executed (2^64 physical queue rejections are infeasible in a test run)"
                }),
            );
        }
        _ => unreachable!(),
    }
    let f = d.frames();
    ensure!(
        c,
        appended(&f, r.tx_seq) >= 1,
        "append frame missing for tx {}",
        r.tx_seq
    );
    let raw = audit_frames(c, &d, &expected_pads);
    for seg in d.segs() {
        verify_gap_digest(c, &raw, &seg);
    }
    d.audit(&[]);
}

cases!(c31 {
    fx_31_gap_overflow_c31_footer_fits_none_c_normal_wp04: Normal "fits",
    fx_31_gap_overflow_c31_footer_next_segment_none_c_normal_wp04: Normal "next_segment",
    fx_31_gap_overflow_c31_footer_detail_lost_none_c_normal_wp04: Normal "detail_lost",
    fx_31_gap_overflow_c31_footer_repeated_loss_none_c_normal_wp04: Normal "repeated_loss",
    fx_31_gap_overflow_c31_footer_overflow_none_c_normal_wp04: Normal "overflow",
    fx_31_gap_overflow_c31_footer_fits_none_c_fixture_wp04: Fixture "fits",
    fx_31_gap_overflow_c31_footer_next_segment_none_c_fixture_wp04: Fixture "next_segment",
    fx_31_gap_overflow_c31_footer_detail_lost_none_c_fixture_wp04: Fixture "detail_lost",
    fx_31_gap_overflow_c31_footer_repeated_loss_none_c_fixture_wp04: Fixture "repeated_loss",
    fx_31_gap_overflow_c31_footer_overflow_none_c_fixture_wp04: Fixture "overflow",
});

// ================================================== edgeRot coverage follow-up

fn rewrite_frame_checksum(frame: &mut [u8]) {
    let split = frame.len() - 32;
    let sum = Sha256::digest(&frame[..split]);
    frame[split..].copy_from_slice(&sum);
}

fn rewrite_footer_checksum(tail: &mut [u8]) {
    let sum = Sha256::digest(&tail[..128]);
    tail[128..160].copy_from_slice(&sum);
}

fn copy_obs_domain(c: &Case, d: &Dom, label: &str) -> PathBuf {
    let root = d.tmp().join(format!("edgerot-copy-{label}"));
    let obs = root.join("observations");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&obs)
        .must(c, "copy obs dir");
    for src in files(&d.obs()) {
        let name = src.file_name().must(c, "segment filename");
        let bytes = fs::read(&src).must(c, "read source segment");
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(obs.join(name))
            .and_then(|mut f| f.write_all(&bytes))
            .must(c, "write copied segment");
    }
    root
}

fn find_first_frame_offset(c: &Case, seg_bytes: &[u8], trusted: u64) -> (usize, usize) {
    ensure!(c, trusted > HEADER as u64, "segment has no trusted frames");
    let start = HEADER;
    let len = u32::from_le_bytes(seg_bytes[start..start + 4].try_into().unwrap()) as usize;
    ensure!(
        c,
        (OVERHEAD..=FRAME_LIMIT).contains(&len) && start + len <= trusted as usize,
        "invalid first frame"
    );
    (start, len)
}

fn build_valid_frame_of_len(item: [u8; 16], index: u64, payload: &[u8], end: bool) -> Vec<u8> {
    let total_len = OVERHEAD + payload.len();
    let mut frame = Vec::with_capacity(total_len);
    frame.extend((total_len as u32).to_le_bytes());
    frame.push(u8::from(end));
    frame.extend(item);
    frame.extend(index.to_le_bytes());
    frame.extend((payload.len() as u64).to_le_bytes());
    frame.extend(Sha256::digest(payload));
    frame.extend(payload);
    frame.extend([0u8; 32]);
    rewrite_frame_checksum(&mut frame);
    frame
}

#[test]
fn fx_26_frame_edges_c25_verifier_direct_codec_edges_c_normal_wp04() {
    let c = Case::new(
        "fx_26_frame_edges_c25_verifier_direct_codec_edges_c_normal_wp04",
        Profile::Normal,
        "c25",
    );
    let input_a = cycle(10_000);
    let input_b = cycle(10_000);
    let good_a = pieces(&c, &input_a, 4096);
    let good_b = pieces(&c, &input_b, 4096);
    ensure!(
        &c,
        good_a.len() >= 3 && good_b.len() >= 3,
        "need multi-piece items"
    );

    // 1. After a failed push, subsequent push and finish both stay failed (codec.rs:125, 155).
    let mut v_fail = Verifier::default();
    ensure!(
        &c,
        v_fail.push(&good_a[1]).is_err(),
        "out-of-order first piece must fail"
    );
    ensure!(
        &c,
        v_fail.push(&good_a[0]).is_err(),
        "push after failure must stay rejected"
    );
    ensure!(
        &c,
        v_fail.finish().is_err(),
        "finish after failure must stay rejected"
    );

    // 2. Push after closing piece is rejected (codec.rs:129).
    let single = pieces(&c, b"wp04-single", 4096);
    let mut v_end = Verifier::default();
    ensure!(
        &c,
        v_end.push(&single[0]).is_ok(),
        "valid closing piece accepted"
    );
    ensure!(
        &c,
        v_end.push(&single[0]).is_err(),
        "push after end must fail"
    );
    ensure!(
        &c,
        v_end.finish().is_err(),
        "finish after post-end failure must fail"
    );

    // 3. Different item id on subsequent piece is rejected (codec.rs:131).
    let mut v_item = Verifier::default();
    ensure!(
        &c,
        v_item.push(&good_a[0]).is_ok(),
        "item A piece 0 accepted"
    );
    ensure!(
        &c,
        v_item.push(&good_b[1]).is_err(),
        "item B piece 1 must be rejected"
    );
    ensure!(
        &c,
        v_item.finish().is_err(),
        "mismatched item verifier must fail"
    );

    // 4. Oversized piece exceeding FRAME_LIMIT is rejected (codec.rs:132).
    let mut big = single[0].clone();
    big.bytes = vec![b'x'; FRAME_LIMIT - OVERHEAD + 1];
    ensure!(
        &c,
        big.encoded_len() > FRAME_LIMIT,
        "piece must exceed FRAME_LIMIT"
    );
    let mut v_big = Verifier::default();
    ensure!(&c, v_big.push(&big).is_err(), "oversized piece must fail");
    ensure!(&c, v_big.finish().is_err(), "oversized verifier must fail");

    // Control: fresh verifier succeeds on intact item A.
    let mut v_ok = Verifier::default();
    for p in &good_a {
        v_ok.push(p).must(&c, "valid piece");
    }
    ensure!(
        &c,
        v_ok.finish().must(&c, "valid finish") == input_a.len() as u64,
        "size mismatch"
    );
}

#[test]
fn fx_26_frame_edges_c25_disposable_frame_copy_edges_c_normal_wp04() {
    let c = Case::new(
        "fx_26_frame_edges_c25_disposable_frame_copy_edges_c_normal_wp04",
        Profile::Normal,
        "c25",
    );
    let mut d = Dom::new(&c);
    let s = start(&d);
    let sid = seg_id(&s);
    ensure!(
        &c,
        d.t().mark() && d.t().flush() && d.t().rotate() && d.t().flush(),
        "seal baseline"
    );
    let seg = d.seg(&sid);
    let orig_bytes = fs::read(&seg.path).must(&c, "read baseline segment");
    let seg_name = seg.path.file_name().must(&c, "segment name").to_owned();
    let (f_off, f_len) = find_first_frame_offset(&c, &orig_bytes, seg.trusted);
    d.shutdown();
    let orig_segs = catalog(&d.root).must(&c, "baseline catalog");
    let orig_count = entries(&d.root).must(&c, "baseline entries").len();

    let copy_case = |label: &str, mutate: &dyn Fn(&mut [u8])| -> (Vec<Segment>, Vec<Value>) {
        let copy_root = copy_obs_domain(&c, &d, label);
        let target = copy_root.join("observations").join(&seg_name);
        let mut bytes = orig_bytes.clone();
        mutate(&mut bytes[f_off..f_off + f_len]);
        fs::write(&target, &bytes).must(&c, &format!("write {label}"));
        let segs = catalog(&copy_root).must(&c, &format!("catalog {label}"));
        let ents = entries(&copy_root).must(&c, &format!("entries {label}"));
        (segs, ents)
    };

    // Baseline disposable copy matches original frozen post-shutdown state.
    let (base_segs, base_ents) = copy_case("base", &|_| {});
    ensure!(
        &c,
        base_ents.len() == orig_count
            && base_segs.len() == orig_segs.len()
            && base_segs.iter().all(|x| !x.gap),
        "base copy mismatch"
    );

    // 1. buf[4] > 1 rejected by Piece::parse (codec.rs:49:16).
    let (segs_flag, ents_flag) = copy_case("end_gt1", &|f| {
        f[4] = 2;
        rewrite_frame_checksum(f);
    });
    let s_flag = segs_flag
        .iter()
        .find(|x| seg_id(x) == sid)
        .must(&c, "end_gt1 seg");
    ensure!(
        &c,
        !s_flag.sealed && s_flag.gap && s_flag.trusted == HEADER as u64,
        "end>1 must fail parse"
    );
    ensure!(
        &c,
        ents_flag.len() < orig_count,
        "end>1 frame must not decode"
    );

    // 2. buf[4] == 0 accepted by Piece::parse, omitted by entries() (codec.rs:63, volume.rs:587).
    let (segs_nonend, ents_nonend) = copy_case("end_zero", &|f| {
        f[4] = 0;
        rewrite_frame_checksum(f);
    });
    let s_ne = segs_nonend
        .iter()
        .find(|x| seg_id(x) == sid)
        .must(&c, "end_zero seg");
    ensure!(
        &c,
        s_ne.gap && !s_ne.sealed && s_ne.trusted > HEADER as u64,
        "end=0 should parse frame"
    );
    ensure!(
        &c,
        ents_nonend.len() == orig_count - 1,
        "end=0 frame must be omitted by entries()"
    );

    // 3. p.index != 0 omitted by entries() (volume.rs:588).
    let (_, ents_idx) = copy_case("idx_nonzero", &|f| {
        f[21..29].copy_from_slice(&1u64.to_le_bytes());
        rewrite_frame_checksum(f);
    });
    ensure!(
        &c,
        ents_idx.len() == orig_count - 1,
        "index!=0 frame must be omitted by entries()"
    );

    // 4. p.total != p.bytes.len() omitted by entries() (volume.rs:589).
    let (_, ents_tot) = copy_case("bad_total", &|f| {
        let wrong = (f.len() - OVERHEAD + 1) as u64;
        f[29..37].copy_from_slice(&wrong.to_le_bytes());
        rewrite_frame_checksum(f);
    });
    ensure!(
        &c,
        ents_tot.len() == orig_count - 1,
        "bad total frame must be omitted by entries()"
    );

    // 5. Payload digest mismatch omitted by entries() (volume.rs:590).
    let (_, ents_dig) = copy_case("bad_digest", &|f| {
        f[37] ^= 0x01;
        rewrite_frame_checksum(f);
    });
    ensure!(
        &c,
        ents_dig.len() == orig_count - 1,
        "bad digest frame must be omitted by entries()"
    );

    // 6. Non-JSON payload with valid digest & checksum omitted by entries() (volume.rs:591).
    let (_, ents_json) = copy_case("bad_json", &|f| {
        let split = f.len() - 32;
        for b in &mut f[69..split] {
            *b = b'!';
        }
        let d_sum = Sha256::digest(&f[69..split]);
        f[37..69].copy_from_slice(&d_sum);
        rewrite_frame_checksum(f);
    });
    ensure!(
        &c,
        ents_json.len() == orig_count - 1,
        "non-json frame must be omitted by entries()"
    );
}

#[test]
fn fx_30_manifest_damage_c30_preflight_and_catalog_edges_c_normal_wp04() {
    let c = Case::new(
        "fx_30_manifest_damage_c30_preflight_and_catalog_edges_c_normal_wp04",
        Profile::Normal,
        "c30",
    );
    // 1. preflight with zero block size (volume.rs:55:49 false).
    let chk = preflight(Some((1024, 0)), 100, Limits::default());
    ensure!(
        &c,
        !chk.allowed && chk.rounded.is_none() && chk.budget_ok.is_none() && chk.space_ok.is_none(),
        "zero block size must be rejected: {chk:?}"
    );

    let mut d = Dom::new(&c);
    let s = start(&d);
    // 2. Writer::seal with self.open.is_none() is a clean no-op (volume.rs:886).
    ensure!(
        &c,
        d.t().rotate() && d.t().rotate() && d.t().flush(),
        "consecutive rotates"
    );
    d.shutdown();
    let segs0 = d.segs();
    ensure!(
        &c,
        !segs0.is_empty() && segs0.iter().all(|x| x.sealed && !x.gap),
        "baseline post-shutdown catalog unexpected"
    );
    let sealed_name = segs0
        .iter()
        .find(|x| x.boot == s.boot && x.seq == s.seq)
        .must(&c, "sealed seg")
        .path
        .file_name()
        .must(&c, "sealed seg name")
        .to_owned();

    // 3. Invalid catalog_page limit (volume.rs:487).
    ensure!(
        &c,
        catalog_page(&d.root, None, 0, &[]).is_err(),
        "limit 0 accepted"
    );
    ensure!(
        &c,
        catalog_page(&d.root, None, 1025, &[]).is_err(),
        "limit 1025 accepted"
    );

    // 4. Non-.trace file ignored by catalog_page (volume.rs:508) and Writer::init (volume.rs:804).
    let c_ign = copy_obs_domain(&c, &d, "ignore_file");
    let p_ign_before =
        catalog_page(&c_ign, None, 64, &[]).must(&c, "catalog_page before notes.txt");
    ensure!(
        &c,
        p_ign_before.rows.len() == segs0.len(),
        "copied catalog mismatch before notes.txt"
    );
    fs::write(c_ign.join("observations").join("notes.txt"), b"ignore me")
        .must(&c, "write notes.txt");
    let p_ign = catalog_page(&c_ign, None, 64, &[]).must(&c, "catalog_page with notes.txt");
    ensure!(
        &c,
        rows(&p_ign.rows) == rows(&p_ign_before.rows),
        "notes.txt affected catalog"
    );
    ensure!(
        &c,
        p_ign
            .rows
            .iter()
            .map(|x| (&x.boot, x.seq, x.digest.as_str(), x.sealed, x.gap))
            .collect::<Vec<_>>()
            == segs0
                .iter()
                .map(|x| (&x.boot, x.seq, x.digest.as_str(), x.sealed, x.gap))
                .collect::<Vec<_>>(),
        "notes.txt catalog records differ from frozen baseline"
    );
    fs::write(d.obs().join("notes.txt"), b"ignore me").must(&c, "write notes.txt in dom");
    d.reopen();
    ensure!(
        &c,
        d.t().mark() && d.t().flush(),
        "Writer::init skipped non-.trace"
    );
    let _ = fs::remove_file(d.obs().join("notes.txt"));
    d.shutdown();

    // 5. seq == 0 filename rejected by catalog_page (volume.rs:512).
    let c_zero = copy_obs_domain(&c, &d, "seq_zero");
    fs::write(
        c_zero
            .join("observations")
            .join("00000000000000000000.zero.sealed.trace"),
        b"x",
    )
    .must(&c, "write seq 0");
    ensure!(
        &c,
        catalog_page(&c_zero, None, 64, &[]).is_err(),
        "seq 0 accepted"
    );

    // 6. Duplicate seq filename rejected by catalog_page (volume.rs:518).
    let c_dup = copy_obs_domain(&c, &d, "dup_seq");
    let dup_open = sealed_name.to_string_lossy().replace(".sealed.", ".open.");
    let bytes = fs::read(c_dup.join("observations").join(&sealed_name)).must(&c, "read sealed");
    fs::write(c_dup.join("observations").join(dup_open), &bytes).must(&c, "write dup open");
    ensure!(
        &c,
        catalog_page(&c_dup, None, 64, &[]).is_err(),
        "duplicate seq accepted"
    );

    // 7. Directory masquerading as .trace rejected by at() (volume.rs:115:8).
    let c_dir = copy_obs_domain(&c, &d, "dir_as_trace");
    let p_dir = c_dir.join("observations").join(&sealed_name);
    fs::remove_file(&p_dir).must(&c, "rm file for dir");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&p_dir)
        .must(&c, "mkdir as trace");
    ensure!(
        &c,
        catalog_page(&c_dir, None, 64, &[]).is_err(),
        "directory accepted as trace"
    );

    // 8. Hard-linked .trace (nlink != 1) rejected by at() (volume.rs:115:27).
    let c_hl = copy_obs_domain(&c, &d, "hardlink_trace");
    let p_hl = c_hl.join("observations").join(&sealed_name);
    fs::hard_link(&p_hl, c_hl.join("observations").join("hardlink.bak")).must(&c, "hard link");
    ensure!(
        &c,
        catalog_page(&c_hl, None, 64, &[]).is_err(),
        "hard-linked trace accepted"
    );

    // 9. Multi-page visit() / catalog() across > 128 tiny segments (volume.rs:571:12 false).
    let c_many = d.tmp().join("edgerot-copy-many-129");
    let c_many_obs = c_many.join("observations");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&c_many_obs)
        .must(&c, "many obs");
    for seq in 1..=129u64 {
        let name = format!("{seq:020}.many.sealed.trace");
        fs::write(c_many_obs.join(name), b"tiny").must(&c, "write tiny seg");
    }
    let many = catalog(&c_many).must(&c, "catalog >128");
    ensure!(
        &c,
        many.len() == 129,
        "expected 129 rows from multi-page visit, got {}",
        many.len()
    );
}

#[test]
fn fx_30_manifest_damage_c30_scan_header_footer_copy_edges_c_normal_wp04() {
    let c = Case::new(
        "fx_30_manifest_damage_c30_scan_header_footer_copy_edges_c_normal_wp04",
        Profile::Normal,
        "c30",
    );
    let mut d = Dom::new(&c);
    let s = start(&d);
    let sid = seg_id(&s);
    ensure!(&c, d.t().rotate() && d.t().flush(), "seal baseline");
    let seg = d.seg(&sid);
    let orig_bytes = fs::read(&seg.path).must(&c, "read baseline segment");
    let seg_name = seg.path.file_name().must(&c, "segment name").to_owned();
    let header_bytes: [u8; HEADER] = orig_bytes[..HEADER].try_into().unwrap();
    d.shutdown();
    let predecessors: Vec<(Segment, Vec<u8>)> = catalog(&d.root)
        .must(&c, "baseline catalog")
        .into_iter()
        .filter(|x| x.seq < seg.seq)
        .map(|x| {
            let b = fs::read(&x.path).must(&c, "read predecessor segment");
            (x, b)
        })
        .collect();
    ensure!(
        &c,
        predecessors.len() as u64 == seg.seq - 1
            && predecessors
                .iter()
                .enumerate()
                .all(|(i, (x, _))| x.seq == (i as u64) + 1 && x.sealed && !x.gap),
        "contiguous predecessor baseline missing for seq {}",
        seg.seq
    );

    let scan_copy = |label: &str, name: &str, bytes: &[u8]| -> Segment {
        let copy_root = d.tmp().join(format!("edgerot-scan-{label}"));
        let obs = copy_root.join("observations");
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&obs)
            .must(&c, "scan obs");
        for (pred, pred_bytes) in &predecessors {
            let pred_name = pred.path.file_name().must(&c, "pred filename");
            fs::write(obs.join(pred_name), pred_bytes).must(&c, "write pred copy");
        }
        fs::write(obs.join(name), bytes).must(&c, "write scan copy");
        let rows = catalog(&copy_root).must(&c, &format!("catalog {label}"));
        ensure!(
            &c,
            rows.len() == predecessors.len() + 1,
            "{label}: expected {} rows, got {}",
            predecessors.len() + 1,
            rows.len()
        );
        for (got, (want, _)) in rows.iter().zip(&predecessors) {
            ensure!(
                &c,
                got.seq == want.seq && got.sealed && !got.gap && got.digest == want.digest,
                "{label}: predecessor {} altered: {got:?}",
                want.seq
            );
        }
        rows.into_iter()
            .find(|x| x.path.file_name().and_then(|n| n.to_str()) == Some(name))
            .must(&c, &format!("{label}: target row {name} missing"))
    };

    let nm = seg_name.to_string_lossy();

    // 1. Bad header MAGIC (volume.rs:259).
    let mut b_magic = orig_bytes.clone();
    b_magic[0] ^= 0x01;
    let r_magic = scan_copy("bad_magic", &nm, &b_magic);
    ensure!(
        &c,
        r_magic.trusted == 0 && r_magic.gap && !r_magic.sealed,
        "bad magic accepted"
    );

    // 2. Bad header checksum with valid MAGIC (volume.rs:260).
    let mut b_hchk = orig_bytes.clone();
    b_hchk[HEADER - 1] ^= 0x01;
    let r_hchk = scan_copy("bad_hchk", &nm, &b_hchk);
    ensure!(
        &c,
        r_hchk.trusted == 0 && r_hchk.gap && !r_hchk.sealed,
        "bad header checksum accepted"
    );

    // 3. Header seq mismatch vs filename ordinal (volume.rs:271).
    let renamed = format!("{:020}.{}.sealed.trace", seg.seq + 7, seg.boot);
    let r_seq = scan_copy("seq_mismatch", &renamed, &orig_bytes);
    ensure!(
        &c,
        r_seq.trusted == 0 && r_seq.gap && !r_seq.sealed,
        "header seq mismatch accepted"
    );

    // 4. Footer chain sha mismatch with valid footer checksum (volume.rs:292 false).
    let mut b_fsha = orig_bytes.clone();
    let fstart = b_fsha.len() - FOOTER;
    b_fsha[fstart + 80] ^= 0x01;
    rewrite_footer_checksum(&mut b_fsha[fstart..]);
    let r_fsha = scan_copy("bad_fsha", &nm, &b_fsha);
    ensure!(
        &c,
        !r_fsha.sealed && r_fsha.gap && r_fsha.trusted == seg.trusted,
        "bad footer sha accepted"
    );

    // 5. Footer frame count mismatch with valid footer checksum (volume.rs:293 false).
    let mut b_fcnt = orig_bytes.clone();
    let fstart = b_fcnt.len() - FOOTER;
    let wrong_cnt = seg.frames + 1;
    b_fcnt[fstart + 24..fstart + 32].copy_from_slice(&wrong_cnt.to_le_bytes());
    rewrite_footer_checksum(&mut b_fcnt[fstart..]);
    let r_fcnt = scan_copy("bad_fcnt", &nm, &b_fcnt);
    ensure!(
        &c,
        !r_fcnt.sealed && r_fcnt.gap && r_fcnt.trusted == seg.trusted,
        "bad footer count accepted"
    );

    // 6. Valid sealed segment with 0 frames (volume.rs:298 false).
    let mut b_empty = Vec::with_capacity(HEADER + FOOTER);
    b_empty.extend(header_bytes);
    let mut empty_tail = [0u8; FOOTER];
    empty_tail[..8].copy_from_slice(b"SEND0001");
    empty_tail[40] = 1;
    empty_tail[48..80].copy_from_slice(&Sha256::digest(b""));
    empty_tail[80..112].copy_from_slice(&Sha256::digest(header_bytes));
    rewrite_footer_checksum(&mut empty_tail);
    b_empty.extend(empty_tail);
    let r_empty = scan_copy("empty_sealed", &nm, &b_empty);
    ensure!(
        &c,
        r_empty.sealed
            && r_empty.frames == 0
            && r_empty.first.is_none()
            && r_empty.last.is_none()
            && !r_empty.gap
            && r_empty.missing_before.is_none(),
        "empty sealed mismatch: {r_empty:?}"
    );

    // 7. Footer with lost == 0 and complete == 0 (volume.rs:304:48 true).
    let mut b_inc = orig_bytes.clone();
    let fstart = b_inc.len() - FOOTER;
    b_inc[fstart + 32..fstart + 40].copy_from_slice(&0u64.to_le_bytes());
    b_inc[fstart + 40] = 0;
    rewrite_footer_checksum(&mut b_inc[fstart..]);
    let r_inc = scan_copy("incomplete_zero_lost", &nm, &b_inc);
    ensure!(
        &c,
        r_inc.sealed && r_inc.lost == 0 && !r_inc.complete && r_inc.gap,
        "incomplete with lost=0 must be gap: {r_inc:?}"
    );

    // 8. Truncated 2-byte trailing frame header (volume.rs:314).
    let mut b_trunc = orig_bytes[..seg.trusted as usize].to_vec();
    b_trunc.extend([0xaa, 0xbb]);
    let r_trunc = scan_copy("trunc2", &nm, &b_trunc);
    ensure!(
        &c,
        !r_trunc.sealed && r_trunc.gap && r_trunc.trusted == seg.trusted,
        "trunc2 mismatch"
    );

    // 9. 160-byte non-TAIL trailing bytes with len != FOOTER (volume.rs:288 false, 310 true).
    let mut b_garb160 = orig_bytes[..seg.trusted as usize].to_vec();
    let mut garb = [0x11u8; FOOTER];
    garb[..4].copy_from_slice(&200u32.to_le_bytes());
    b_garb160.extend(garb);
    let r_garb160 = scan_copy("garb160", &nm, &b_garb160);
    ensure!(
        &c,
        !r_garb160.sealed && r_garb160.gap && r_garb160.trusted == seg.trusted,
        "garb160 mismatch"
    );

    // 10. Valid 160-byte frame trailing with no TAIL footer (volume.rs:288 false, 310 false).
    let mut b_frame160 = orig_bytes[..seg.trusted as usize].to_vec();
    let payload160 = vec![b' '; FOOTER - OVERHEAD];
    let frame160 = build_valid_frame_of_len([7u8; 16], 0, &payload160, true);
    ensure!(&c, frame160.len() == FOOTER, "frame160 len");
    b_frame160.extend(frame160);
    let r_frame160 = scan_copy("frame160", &nm, &b_frame160);
    ensure!(
        &c,
        !r_frame160.sealed
            && r_frame160.trusted == b_frame160.len() as u64
            && r_frame160.frames == seg.frames + 1,
        "frame160 mismatch: {r_frame160:?}"
    );
}

#[test]
fn fx_30_manifest_damage_c30_explanation_mismatch_controls_c_normal_wp04() {
    let c = Case::new(
        "fx_30_manifest_damage_c30_explanation_mismatch_controls_c_normal_wp04",
        Profile::Normal,
        "c30",
    );
    let mut d = Dom::new(&c);
    start(&d);
    for k in 0..2 {
        d.append(&format!("exp-{k}"));
        ensure!(
            &c,
            d.t().flush() && d.t().rotate() && d.t().flush(),
            "seal {k}"
        );
    }
    let mine = d.mine();
    let mid = mine[mine.len() - 2].clone();
    d.shutdown();
    fs::remove_file(&mid.path).must(&c, "remove middle");

    // Separate domain provides a genuine Segment with a different private Identity.
    let mut other_d = Dom::new(&c);
    start(&other_d);
    ensure!(
        &c,
        other_d.t().rotate() && other_d.t().flush(),
        "seal other"
    );
    let other_seg = other_d.mine().into_iter().next().must(&c, "other seg");
    other_d.shutdown();

    let check_missing = |label: &str, verified: &[Segment], want: Missing| {
        let page = catalog_page(&d.root, None, 64, verified).must(&c, label);
        let succ = page
            .rows
            .iter()
            .find(|x| x.boot == mid.boot && x.seq > mid.seq)
            .must(&c, "successor");
        ensure!(
            &c,
            succ.gap && succ.missing_before == Some(want),
            "{label}: got {:?}",
            succ.missing_before
        );
    };

    // Baseline matching row -> Administrative.
    check_missing("match", std::slice::from_ref(&mid), Missing::Administrative);

    // Single-variable mismatches (volume.rs:466-471 false) -> Unknown.
    let mut bad_seq = mid.clone();
    bad_seq.seq += 10;
    check_missing("bad_seq", &[bad_seq], Missing::Unknown);

    let mut bad_sealed = mid.clone();
    bad_sealed.sealed = false;
    check_missing("bad_sealed", &[bad_sealed], Missing::Unknown);

    let mut bad_prev = mid.clone();
    bad_prev.previous = "0".repeat(64);
    check_missing("bad_prev", &[bad_prev], Missing::Unknown);

    let mut bad_dig = mid.clone();
    bad_dig.digest = "1".repeat(64);
    check_missing("bad_digest", &[bad_dig], Missing::Unknown);

    let mut empty_dig = mid.clone();
    empty_dig.digest.clear();
    check_missing("empty_digest", &[empty_dig], Missing::Unknown);

    check_missing("wrong_identity", &[other_seg], Missing::Unknown);
}

#[test]
fn fx_25_utc_restart_c23_dir_and_current_checks_c_normal_wp04() {
    let c = Case::new(
        "fx_25_utc_restart_c23_dir_and_current_checks_c_normal_wp04",
        Profile::Normal,
        "c23",
    );
    // 1. Widened observations directory mode (volume.rs:165:12).
    {
        let mut d = Dom::new(&c);
        d.shutdown();
        fs::set_permissions(d.obs(), fs::Permissions::from_mode(0o755)).must(&c, "chmod 0755");
        d.open_only();
        ensure!(
            &c,
            !(d.t().mark() && d.t().flush()),
            "writer accepted mode 0755"
        );
        ensure!(&c, d.t().status().impaired, "widened mode must impair");
        fs::set_permissions(d.obs(), fs::Permissions::from_mode(0o700)).must(&c, "restore 0700");
        ensure!(
            &c,
            d.t().recover() && d.t().mark() && d.t().flush(),
            "recover after chmod restore"
        );
    }

    // 2. ensure_same mismatch: observations replaced by file (!is_dir) and by new dir (ino) (volume.rs:123:8, 123:29).
    for kind in ["file", "new_dir"] {
        let d = Dom::new(&c);
        start(&d);
        let moved = d.tmp().join(format!("moved-obs-{kind}"));
        let hold = Hold::install(d.t(), "half_frame");
        ensure!(&c, d.t().pad(MIN_PAD), "pad");
        hold.wait(&c);
        fs::rename(d.obs(), &moved).must(&c, "move obs");
        if kind == "file" {
            fs::write(d.obs(), b"not a dir").must(&c, "plant file");
        } else {
            fs::DirBuilder::new()
                .mode(0o700)
                .create(d.obs())
                .must(&c, "plant new dir");
        }
        hold.release();
        d.t().cut(None);
        ensure!(
            &c,
            !(d.t().rotate() && d.t().flush()),
            "{kind}: ensure_same must refuse"
        );
        ensure!(&c, d.t().status().impaired, "{kind}: must impair");
        if kind == "file" {
            fs::remove_file(d.obs()).must(&c, "rm planted file");
        } else {
            fs::remove_dir(d.obs()).must(&c, "rm planted dir");
        }
        fs::rename(&moved, d.obs()).must(&c, "restore obs");
        ensure!(
            &c,
            d.t().recover() && d.t().mark() && d.t().flush(),
            "{kind}: recover"
        );
    }

    // 3. Current::check failures: !is_file, nlink != 1, ino mismatch (+ LIVE ino), len mismatch (volume.rs:341, 751-755).
    for kind in ["dir", "hardlink", "replaced_ino", "extra_byte"] {
        let d = Dom::new(&c);
        let s = start(&d);
        let seg_path = s.path.clone();
        let bak = d.tmp().join(format!("seg-bak-{kind}"));
        match kind {
            "dir" => {
                fs::rename(&seg_path, &bak).must(&c, "move open seg");
                fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&seg_path)
                    .must(&c, "mkdir at open seg");
            }
            "hardlink" => {
                fs::hard_link(&seg_path, &bak).must(&c, "hardlink open seg");
            }
            "replaced_ino" => {
                let bytes = fs::read(&seg_path).must(&c, "read open seg");
                fs::write(&bak, &bytes).must(&c, "write copy");
                fs::rename(&bak, &seg_path).must(&c, "replace open seg inode");
                // Also verify LIVE check rejects mismatched inode (volume.rs:341 false).
                let cur = d.cur();
                ensure!(&c, !cur.active, "replaced inode must not stay active");
            }
            "extra_byte" => {
                OpenOptions::new()
                    .append(true)
                    .open(&seg_path)
                    .and_then(|mut f| f.write_all(&[0x55]))
                    .must(&c, "append extra byte");
            }
            _ => unreachable!(),
        }
        ensure!(
            &c,
            !(d.t().rotate() && d.t().flush()),
            "{kind}: Current::check must refuse"
        );
        ensure!(&c, d.t().status().impaired, "{kind}: must impair");
        match kind {
            "dir" => {
                fs::remove_dir(&seg_path).must(&c, "rm planted dir");
                fs::rename(&bak, &seg_path).must(&c, "restore open seg");
            }
            "hardlink" => {
                fs::remove_file(&bak).must(&c, "rm hardlink");
            }
            _ => {}
        }
        d.t().control(None);
        ensure!(
            &c,
            d.t().recover() && d.t().mark() && d.t().flush(),
            "{kind}: recover"
        );
    }

    // 4. Writer::create probe check when init(true) recreates missing observations dir (volume.rs:837 false).
    {
        let d = Dom::new(&c);
        start(&d);
        let hits = fail_at(d.t(), Point::Append, 1);
        ensure!(
            &c,
            d.t().mark() && !d.t().flush(),
            "impair before missing dir"
        );
        ensure!(
            &c,
            hits.load(SeqCst) >= 1 && d.t().status().impaired,
            "impaired"
        );
        d.t().control(None);
        let moved = d.tmp().join("moved-obs-recreate");
        fs::rename(d.obs(), &moved).must(&c, "move obs before recover");
        let probes0 = d.t().status().probes;
        ensure!(
            &c,
            d.t().recover() && d.t().mark() && d.t().flush(),
            "recover recreates obs"
        );
        ensure!(
            &c,
            d.obs().is_dir() && d.t().status().probes > probes0,
            "probe counted during init"
        );
    }
}

#[test]
fn fx_30_manifest_damage_c30_proof_read_edges_c_fixture_wp04() {
    let c = Case::new(
        "fx_30_manifest_damage_c30_proof_read_edges_c_fixture_wp04",
        Profile::Fixture,
        "c30",
    );
    let d = Dom::new(&c);
    start(&d);
    for k in 0..2 {
        d.append(&format!("pr-{k}"));
        ensure!(
            &c,
            d.t().flush() && d.t().rotate() && d.t().flush(),
            "seal {k}"
        );
    }
    // Non-.trace file in observations is skipped by Proof::read (volume.rs:378).
    fs::write(d.obs().join("notes.txt"), b"ignore in proof").must(&c, "write notes.txt");
    let who = d
        .store()
        .authenticate(&d.creds.p)
        .must(&c, "auth p")
        .binding()
        .must(&c, "binding")
        .principal;
    let g = d
        .t()
        .grant(&who, "s-proof", "main", Capability::Observe)
        .must(&c, "observe grant");
    let p = d
        .store()
        .evidence(&g, "", None, 4)
        .must(&c, "evidence read");
    ensure!(&c, !p.gap, "non-.trace file caused gap in Proof::read");
}
