//! WP04-A Store rows: open, lock, pointer and format (a01–a07), admission and
//! replay (a10–a12, a16), in-transaction cuts and write loss (a18–a19),
//! unresolved outcomes (a20 `lookup_unavailable`, `empty_queue`) and FX-03
//! disconnects (a21).
//!
//! Each #[test] is one CSV row, named from its first nine columns. Every row
//! runs on its own disposable domain under `WP04_TEST_ROOT` (or a tempdir).
//! State is set up and observed through production entries only. Faults are
//! probe stages, pointer edits and whole-file moves on closed disposable
//! domains, and SIGKILLed child processes. No SQL is issued.
//!
//! Owned elsewhere: a08/a09 and the queue (D); a12 (`new_key`, `matching_replay`,
//! `two_events`, `current_rev_match`), a13, a14, a15, a17 (tests_withdraw.rs);
//! a22 and the D3 a20 rows (tests.rs).
//!
//! Unreachable/deferred in WP04 (honest gaps): a06 `stale_derived_cache` (no derived cache),
//! a12 `newer_current_rev`
//! (withdrawal terminal, `set_read_if` has no command receipt), a18 `after_followup`
//! (no followup consumer).
//!
//! WP06 S1 / cases E17 retargets the storage constants to v3 (3/3/1/3,
//! user_version 3); a real v2 domain refused by the v3 binary is owned by the
//! WP06 tests (V1), not here.
//!
//! WP05 T01-10 / cases E15 (storage v2). The single writable combination is
//! (schema_version, writer_floor, object_version, checkpoint_version, SQLite
//! user_version) = `V3`. Former literal `1` controls now use the current constants
//! and former `2` counterexamples use `supported + 1`, one field at a time.
//! `e15` rows add re-signed single-variable counterexamples, mixed v1/v2
//! combinations and a v1 marker that only `Store::inspect` may decode. The
//! SQLite user_version is changed as header bytes 60..64 of a closed disposable
//! copy; no SQL is issued. A v2 domain missing only its Call tables uses the
//! product fault `omit_call_tables`. Not covered here (joint verification
//! owed): a real v1 domain written by the WP04 binary, and the WP04 binary
//! refusing to write a v2 domain.

use crate::diagnostics::{StartMode, inspect_start};
use crate::log::{Entry, Filter, Span};
use crate::queue::{Config as QueueConfig, Lane, Phase, Queue};
use crate::trace::{
    Capability, Control as TraceControl, CoverageState, Isolation, Point as TracePoint,
    catalog as trace_catalog,
};
use crate::{
    Backup, Binding, Credentials, Error, Handle, Inspection, Receipt, ReceiptOutcome, Recovery,
    SourceId, Status, Store, probe,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

const C: &str = "c";
const C2: &str = "c2";
const C_U: &str = "c_u";
const BEFORE: &str = "before_commit";
const AFTER: &str = "after_commit_before_receipt";
/// Child cut: park right after open, holding the writer lock.
const OPENED: &str = "opened";
const ACTIVE: &str = "active";
const DB: &str = "core.sqlite3";
const T_LEN: usize = 600;
/// WP06 single writable storage format v3 (plan S1, cases E17), replacing the
/// WP05 v2 values (cases E15).
const SCHEMA: u32 = 3;
const FLOOR: u32 = 3;
const OBJECT: u32 = 1;
const CHECKPOINT: u32 = 3;
const USER_VERSION: u32 = 3;
const V3: [u32; 4] = [SCHEMA, FLOOR, OBJECT, CHECKPOINT];
const MARKER_VERSIONS: [&str; 4] = [
    "schema_version",
    "writer_floor",
    "object_version",
    "checkpoint_version",
];
/// A floor one below the v3 writer with every other field at v3. E15/E17 freezes
/// a single writable v3 combination, so any lower floor is refused.
/// Keep in step with the same constant in tests_field_a.rs.
const FLOOR_BELOW_WRITABLE: bool = false;
/// Status deltas (tx_head, event_head, events, receipts, sources, references).
const ONE_WITH_X: [i128; 6] = [1, 1, 1, 1, 1, 2];
const ONE_TEXT: [i128; 6] = [1, 1, 1, 1, 1, 1];
const TX_STAGES: [&str; 5] = [
    "after_row",
    "after_event",
    "after_business_key",
    "after_edge",
    "after_receipt_write",
];
const PUBLISH_STAGES: [&str; 9] = [
    "temp_mid_write",
    "before_file_sync",
    "after_file_sync",
    "before_publish",
    "after_publish",
    "before_directory_sync",
    "after_directory_sync",
    "before_parent_sync",
    "after_parent_sync",
];

/// One CSV row per test. A SIGKILL child spawned for this row runs the
/// production append instead of the body. Thread-local hooks are reset first
/// because libtest may reuse a thread with --test-threads=1.
macro_rules! row {
    ($($(#[$m:meta])* $name:ident => $body:expr;)*) => {$(
        $(#[$m])*
        #[test]
        fn $name() {
            let n = stringify!($name);
            if child_entry(n) {
                return;
            }
            probe::observe(|_| {});
            probe::on_boundary(|_, _| {});
            run(n, $body);
        }
    )*};
}

fn run(n: &str, body: impl FnOnce(&str)) {
    body(n)
}

// ------------------------------------------------------------------ sample

fn t() -> &'static str {
    static T: OnceLock<String> = OnceLock::new();
    T.get_or_init(|| {
        let mut s: String = (0..254u8).map(|i| (b'a' + i % 26) as char).collect();
        s.push('中');
        s.extend((0..343u32).map(|j| (b'A' + (j % 26) as u8) as char));
        assert_eq!(
            (s.len(), &s.as_bytes()[254..257]),
            (T_LEN, &[0xE4, 0xB8, 0xAD][..])
        );
        s
    })
}

fn t_prime() -> String {
    format!("z{}", &t()[1..])
}

fn x() -> &'static [u8] {
    static X: OnceLock<Vec<u8>> = OnceLock::new();
    X.get_or_init(|| {
        (0..1usize << 20)
            .map(|i| ((7 * i + 3) % 256) as u8)
            .collect()
    })
}

fn u() -> &'static str {
    static U: OnceLock<String> = OnceLock::new();
    &U.get_or_init(|| "0123456789".repeat(7))[..64]
}

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn sha_file(p: &Path) -> String {
    sha(&fs::read(p).unwrap_or_else(|e| panic!("read {}: {e}", p.display())))
}

// ----------------------------------------------------------------- fixture

struct Fx {
    ws: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
}

fn workspace() -> tempfile::TempDir {
    let mut b = tempfile::Builder::new();
    b.prefix("wp04-store-");
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => b.tempdir_in(root),
        None => b.tempdir(),
    }
    .expect("private workspace")
}

fn creds_path(dir: &Path) -> PathBuf {
    dir.with_extension("creds.json")
}

impl Fx {
    /// A fresh domain d in its own private workspace. Credentials go to a
    /// 0600 file outside the domain and are never printed.
    fn new() -> (Fx, Store) {
        let ws = workspace();
        let dir = ws.path().join("d");
        let (store, creds) = Store::create(&dir).expect("create");
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(creds_path(&dir))
            .and_then(|mut f| f.write_all(&serde_json::to_vec(&creds).unwrap()))
            .expect("credentials file");
        (Fx { ws, dir, creds }, store)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn open(&self) -> Store {
        Store::open(&self.dir).unwrap_or_else(|e| panic!("cold open: {e:?}"))
    }

    fn p<'s>(&self, store: &'s Store) -> Handle<'s> {
        store.authenticate(&self.creds.p).unwrap()
    }

    fn g<'s>(&self, store: &'s Store) -> Handle<'s> {
        store.authenticate(&self.creds.g).unwrap()
    }
}

/// d with (c, T, X) committed by p.
fn committed() -> (Fx, Store, Receipt, Status) {
    let (fx, store) = Fx::new();
    let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
    let s = store.status().unwrap();
    (fx, store, r, s)
}

fn closed_committed() -> (Fx, Receipt, Status) {
    let (fx, store, r, s) = committed();
    drop(store);
    (fx, r, s)
}

fn deltas(b: &Status, a: &Status) -> [i128; 6] {
    let d = |x: u64, y: u64| y as i128 - x as i128;
    [
        d(b.tx_head, a.tx_head),
        d(b.event_head, a.event_head),
        d(b.events, a.events),
        d(b.receipts, a.receipts),
        d(b.sources, a.sources),
        d(b.references, a.references),
    ]
}

fn settings_ok(n: &str, s: &Status) {
    assert_eq!(
        (s.wal, s.foreign_keys, s.synchronous),
        (true, true, 2),
        "{n}: effective WAL, foreign keys, FULL"
    );
}

fn readback(n: &str, h: &Handle<'_>, r: &Receipt) {
    let p = h
        .read(&r.source_id, 0, T_LEN)
        .unwrap_or_else(|e| panic!("{n}: read: {e:?}"));
    assert!(p.done && p.bytes == t().as_bytes(), "{n}: T readback");
    let a = h
        .attachment(&r.source_id)
        .unwrap_or_else(|e| panic!("{n}: attachment: {e:?}"));
    assert!(a == x(), "{n}: X readback (len {})", a.len());
}

fn readback_u(n: &str, h: &Handle<'_>, src: &SourceId) {
    let p = h
        .read(src, 0, 64)
        .unwrap_or_else(|e| panic!("{n}: read u: {e:?}"));
    assert!(p.done && p.bytes == u().as_bytes(), "{n}: u readback");
}

/// Cold open: Σ equals `s`, c resolves to `r`, and the originals read back.
fn reopen_same(n: &str, fx: &Fx, r: &Receipt, s: &Status) {
    let store = fx.open();
    assert_eq!(&store.status().unwrap(), s, "{n}: Σ after cold open");
    let p = fx.p(&store);
    assert_eq!(
        p.receipt(C).unwrap().as_ref(),
        Some(r),
        "{n}: original receipt"
    );
    readback(n, &p, r);
}

/// Pointer, database and every CAS original, by digest.
fn snapshot(fx: &Fx) -> Vec<(PathBuf, String)> {
    let mut out: Vec<_> = [ACTIVE, DB]
        .iter()
        .map(|f| (fx.path(f), sha_file(&fx.path(f))))
        .collect();
    let mut dirs = vec![fx.path("objects")];
    while let Some(d) = dirs.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                dirs.push(p);
            } else {
                let h = sha_file(&p);
                out.push((p, h));
            }
        }
    }
    out.sort();
    out
}

/// Overwrites a closed domain's file in place, keeping its mode.
fn rewrite(path: &Path, bytes: &[u8]) {
    let mode = fs::metadata(path).unwrap().permissions();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(path, bytes).unwrap();
    fs::set_permissions(path, mode).unwrap();
}

// ------------------------------------------------------------ observation

type Trace = Rc<RefCell<Vec<String>>>;

/// Every observe stage, plus `stage@key` for each on_boundary report.
fn trace() -> Trace {
    let t: Trace = Rc::default();
    let c = t.clone();
    probe::observe(move |s| c.borrow_mut().push(s.to_owned()));
    let c = t.clone();
    probe::on_boundary(move |s, k| c.borrow_mut().push(format!("{s}@{k}")));
    t
}

fn take(t: &Trace) -> Vec<String> {
    std::mem::take(&mut *t.borrow_mut())
}

fn pos(n: &str, sites: &[String], site: &str) -> usize {
    sites
        .iter()
        .position(|s| s == site)
        .unwrap_or_else(|| panic!("{n}: {site} not reached in {sites:?}"))
}

fn committed_any(sites: &[String]) -> bool {
    sites
        .iter()
        .any(|s| s.starts_with(BEFORE) || s.starts_with(AFTER))
}

/// FX-07–09 development observation, recorded with the row name.
/// Persists JSONL under `WP04_EVIDENCE_DIR/tests_store_fx.jsonl` (mode 0600)
/// when `WP04_EVIDENCE_DIR` is set (must be an absolute path), serialized
/// across test threads with explicit write error handling, and also prints to
/// stderr (visible under `--show-output` / `--nocapture`).
fn emit_fx(n: &str, kind: &str, data: Value) {
    static FX_LOCK: Mutex<()> = Mutex::new(());
    let line = json!({ "test": n, "kind": kind, "data": data }).to_string();
    eprintln!("{line}");
    if let Some(dir) = std::env::var_os("WP04_EVIDENCE_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
    {
        assert!(
            dir.is_absolute(),
            "{n}: WP04_EVIDENCE_DIR must be an absolute path: {}",
            dir.display()
        );
        let _guard = FX_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .unwrap_or_else(|e| panic!("{n}: create evidence dir {}: {e}", dir.display()));
        let path = dir.join("tests_store_fx.jsonl");
        let mut f = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&path)
            .unwrap_or_else(|e| panic!("{n}: open evidence file {}: {e}", path.display()));
        let payload = format!("{line}\n");
        f.write_all(payload.as_bytes())
            .and_then(|()| f.flush())
            .unwrap_or_else(|e| panic!("{n}: write evidence file {}: {e}", path.display()));
    }
}

fn iso(revision: u64) -> Isolation {
    Isolation {
        storage: true,
        credentials: true,
        session: true,
        target: true,
        until_ms: u64::MAX,
        revision,
    }
}

fn is_uuid_v4(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && [8, 13, 18, 23].into_iter().all(|i| b[i] == b'-')
        && b[14] == b'4'
        && matches!(b[19], b'8' | b'9' | b'a' | b'b')
        && b.iter().enumerate().all(|(i, c)| {
            [8, 13, 18, 23].contains(&i) || c.is_ascii_digit() || matches!(c, b'a'..=b'f')
        })
}

/// Copies a directory tree recursively, preserving file permissions.
fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    fs::set_permissions(dst, fs::Permissions::from_mode(0o700)).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&from).unwrap();
        if meta.is_dir() {
            copy_tree(&from, &to);
        } else {
            fs::copy(&from, &to).unwrap();
            fs::set_permissions(&to, meta.permissions()).unwrap();
        }
    }
}

// --------------------------------------------------------- SIGKILL child

const ENV_CHILD: &str = "WP04_STORE_CHILD";
const ENV_DIR: &str = "WP04_STORE_DIR";
const ENV_CUT: &str = "WP04_STORE_CUT";
const ENV_FIXTURE: &str = "WP04_STORE_FIXTURE";
const HIT: &str = "WP04-STORE-HIT ";

fn lib_name(n: &str) -> String {
    let m = module_path!();
    format!("{}::{n}", m.split_once("::").map_or(m, |p| p.1))
}

/// Child side: open d, authenticate p and append (c, T, X), parking at the
/// on_boundary or observe stage named by the cut (or right after open for OPENED).
fn child_entry(n: &str) -> bool {
    if stderr_child_entry(n) {
        return true;
    }
    let Ok(target) = std::env::var(ENV_CHILD) else {
        return false;
    };
    assert_eq!(target, lib_name(n), "child routed to the wrong test");
    let dir = PathBuf::from(std::env::var(ENV_DIR).unwrap());
    let cut = std::env::var(ENV_CUT).unwrap();
    let fixture = std::env::var(ENV_FIXTURE).ok().as_deref() == Some("1");
    let creds: Credentials = serde_json::from_slice(&fs::read(creds_path(&dir)).unwrap()).unwrap();
    let store = Store::open(&dir).expect("child open");
    let p = store.authenticate(&creds.p).unwrap();
    if fixture {
        store
            .trace()
            .configure(Some(iso(1)))
            .expect("child fixture configure");
        assert!(store.trace().ready().fixture, "child fixture not enabled");
        let bp = p.binding().unwrap();
        let speak = store
            .trace()
            .grant(&bp.principal, "sess-1", "main", Capability::Speak)
            .unwrap();
        let obs = store
            .trace()
            .grant(&bp.principal, "sess-1", "main", Capability::Observe)
            .unwrap();
        assert!(store.trace().permits(&speak, Capability::Speak));
        assert!(store.trace().permits(&obs, Capability::Observe));
    }
    if cut == OPENED {
        park(OPENED, "");
    }
    if cut == BEFORE || cut == AFTER {
        let at = cut.clone();
        probe::on_boundary(move |stage, key| {
            if stage == at {
                park(stage, key)
            }
        });
    } else {
        let at = cut.clone();
        let target_hit: usize = if at == "after_publish" { 2 } else { 1 };
        let hits = Cell::new(0usize);
        probe::observe(move |stage| {
            if stage == at {
                let k = hits.get() + 1;
                hits.set(k);
                if k == target_hit {
                    park(stage, C);
                }
            }
        });
    }
    let r = p.append(C, t(), Some(x()));
    eprintln!("cut {cut} not reached; append ok={}", r.is_ok());
    true
}

fn park(stage: &str, key: &str) -> ! {
    let w = json!({ "pid": std::process::id(), "stage": stage, "key": key });
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "\n{HIT}{w}");
    let _ = out.flush();
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    std::process::exit(86)
}

fn cutoff() -> Duration {
    Duration::from_secs(
        std::env::var("WP04_CUTOFF_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(120),
    )
}

fn kill_at(n: &str, dir: &Path, cut: &str, parked: impl FnOnce()) -> Value {
    kill_at_mode(n, dir, cut, false, parked)
}

/// Parent side: run this row in a child, wait for its witness, run `parked`
/// while it still holds d, then Child::kill and require signal 9.
fn kill_at_mode(n: &str, dir: &Path, cut: &str, fixture: bool, parked: impl FnOnce()) -> Value {
    let name = lib_name(n);
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(ENV_CHILD, &name)
        .env(ENV_DIR, dir)
        .env(ENV_CUT, cut)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if fixture {
        cmd.env(ENV_FIXTURE, "1");
    }
    let mut child = cmd.spawn().expect("spawn child");
    let stdin = child.stdin.take();
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(i) = line.find(HIT) {
                let _ = tx.send(line[i + HIT.len()..].to_owned());
            }
        }
    });
    let child_pid = child.id();
    let witness: Value = match rx.recv_timeout(cutoff()) {
        Ok(line) => serde_json::from_str(&line).expect("witness"),
        Err(e) => {
            let _ = child.kill();
            let status = child.wait().ok();
            let mut err = String::new();
            let _ = child.stderr.take().unwrap().read_to_string(&mut err);
            emit_fx(
                n,
                "cut_hit",
                json!({
                    "pid": child_pid,
                    "stage": cut,
                    "key": Value::Null,
                    "hit": false,
                    "parked": false,
                    "reaped": status.is_some(),
                    "signal": status.and_then(|s| s.signal()),
                    "code": status.and_then(|s| s.code()),
                    "exit_status": status.map(|s| s.to_string()),
                }),
            );
            panic!("{n}: no cut-hit at {cut} ({e:?}); child stderr: {err}");
        }
    };
    assert_eq!(
        witness["pid"],
        json!(child_pid),
        "{n}: witness from another process"
    );
    let (parked_ok, status) = match child.try_wait().unwrap() {
        None => {
            parked();
            child.kill().unwrap();
            let status = child.wait().unwrap();
            (true, status)
        }
        Some(status) => (false, status),
    };
    drop(stdin);
    let mut record = witness.clone();
    if let Some(obj) = record.as_object_mut() {
        obj.insert("parked".into(), json!(parked_ok));
        obj.insert("reaped".into(), json!(true));
        obj.insert("signal".into(), json!(status.signal()));
        obj.insert("code".into(), json!(status.code()));
        obj.insert("exit_status".into(), json!(status.to_string()));
    }
    emit_fx(n, "cut_hit", record);
    assert!(parked_ok, "{n}: child not parked (status {status:?})");
    assert_eq!(
        status.signal(),
        Some(9),
        "{n}: child not SIGKILLed: {status:?}"
    );
    witness
}

// ---------------------------------------------------- a01 init and restart

row! {
    t01_10_format_floor_a01_open_init_none_c_normal_wp04 => |n| {
        let tr = trace();
        let (fx, store) = Fx::new();
        let sites = take(&tr);
        let r6 = [
            "after_create_commit",
            "before_marker_sync",
            "after_marker_sync",
            "before_active_publish",
            "after_active_rename",
            "after_active_publish",
        ];
        for pair in r6.windows(2) {
            assert!(
                pos(n, &sites, pair[0]) < pos(n, &sites, pair[1]),
                "{n}: R6 order {} before {}: {sites:?}",
                pair[0],
                pair[1]
            );
        }
        let s = store.status().unwrap();
        settings_ok(n, &s);
        assert_eq!(
            (s.tx_head, s.event_head, s.events, s.receipts, s.sources, s.references),
            (0, 0, 0, 0, 0, 0),
            "{n}: initial heads"
        );
        let m: Map<String, Value> = serde_json::from_slice(&fs::read(fx.path(ACTIVE)).unwrap()).unwrap();
        let want = [
            ("domain_id", json!(s.domain_id)),
            ("directory_id", json!(s.domain_id)),
            ("restore_epoch", json!(s.restore_epoch)),
            ("takeover_id", json!(s.takeover_id)),
            ("profile", json!("normal")),
            ("schema_version", json!(SCHEMA)),
            ("writer_floor", json!(FLOOR)),
            ("object_version", json!(OBJECT)),
            ("checkpoint_version", json!(CHECKPOINT)),
        ];
        for (k, v) in want {
            assert_eq!(m.get(k), Some(&v), "{n}: pointer field {k}");
        }
        assert!(
            m.get("completion").and_then(Value::as_str).is_some_and(|c| !c.is_empty()),
            "{n}: completion proof"
        );
        drop(store);
        assert!(!fx.path("core.sqlite3-wal").exists(), "{n}: WAL left after clean close");
        assert_eq!(header_user_version(&fs::read(fx.path(DB)).unwrap()), USER_VERSION, "{n}: SQLite user_version");
        let i = Store::inspect(&fx.dir).unwrap_or_else(|e| panic!("{n}: inspect {e:?}"));
        assert_eq!((i.writable_format, i.schema_version, i.writer_floor), (true, SCHEMA, FLOOR), "{n}: inspection");
        assert_eq!(Store::create(&fx.dir).err(), Some(Error::Domain), "{n}: second initialization");
        assert_eq!(fx.open().status().unwrap(), s, "{n}: Σ after refused reinit");
        // Creating fails before active publish -> domain is not openable.
        let partial = fx.ws.path().join("partial");
        probe::fail_next("before_active_publish");
        assert_eq!(Store::create(&partial).err(), Some(Error::Storage), "{n}: interrupted create");
        assert!(!partial.join(ACTIVE).exists(), "{n}: active published on failure");
        assert_eq!(Store::open(&partial).err(), Some(Error::Domain), "{n}: open without active");
    };

    t01_10_format_floor_a01_open_known_missing_db_none_c_normal_wp04 => |n| {
        let (fx, store, r, s) = committed();
        let repo = fx.ws.path().join("backup");
        let taken = store.backup(&repo).unwrap_or_else(|e| panic!("{n}: backup {e:?}"));
        let m = taken.manifest();
        assert!(m.complete && m.tx_head == s.tx_head && m.event_head == s.event_head, "{n}: {m:?}");
        drop(taken);
        drop(store);
        for f in [DB, "core.sqlite3-wal", "core.sqlite3-shm"] {
            if fx.path(f).exists() {
                fs::remove_file(fx.path(f)).unwrap();
            }
        }
        let e = Store::open(&fx.dir).err();
        assert!(matches!(e, Some(Error::Storage | Error::Domain)), "{n}: open gave {e:?}");
        assert!(!fx.path(DB).exists(), "{n}: missing database was recreated");
        assert_eq!(Store::create(&fx.dir).err(), Some(Error::Domain), "{n}: initialized over a known domain");
        assert!(!fx.path(DB).exists(), "{n}: create wrote a database");
        let diag = inspect_start(&fx.dir, StartMode::Reopen);
        assert!(!diag.ready && diag.error.is_some(), "{n}: inspect_start {diag:?}");
        assert!(!fx.path(DB).exists(), "{n}: inspect_start created db");
        // Detached offline verification: copy the full backup package to an
        // isolated directory and verify via Backup::open; never splice into d.
        let snap = fs::read_to_string(repo.join("current")).unwrap();
        let detached = fx.ws.path().join("detached_backup");
        fs::create_dir(&detached).unwrap();
        fs::set_permissions(&detached, fs::Permissions::from_mode(0o700)).unwrap();
        fs::copy(repo.join("current"), detached.join("current")).unwrap();
        fs::set_permissions(detached.join("current"), fs::Permissions::from_mode(0o400)).unwrap();
        copy_tree(&repo.join(&snap), &detached.join(&snap));
        assert!(!detached.join(ACTIVE).exists() && !detached.join(&snap).join(ACTIVE).exists(), "{n}: active in backup");
        assert_eq!(Store::open(&detached).err(), Some(Error::Domain), "{n}: offline backup cannot open as Store");
        assert_eq!(Store::open(&detached.join(&snap)).err(), Some(Error::Domain), "{n}: snapshot cannot open as Store");
        let b = Backup::open(&detached).unwrap_or_else(|e| panic!("{n}: detached Backup::open {e:?}"));
        let bm = b.manifest();
        assert_eq!(
            (&bm.domain_id, bm.restore_epoch, &bm.takeover_id, bm.tx_head, bm.event_head),
            (&s.domain_id, s.restore_epoch, &s.takeover_id, s.tx_head, s.event_head),
            "{n}: detached manifest identity and heads"
        );
        assert!(bm.complete && bm.missing.is_empty() && bm.snapshot_id == snap, "{n}: {bm:?}");
        let copy_db = detached.join(&snap).join(DB);
        assert_eq!(sha_file(&copy_db), bm.database_digest, "{n}: detached database digest");
        let text_obj = bm.objects.iter().find(|o| o.source_id == r.source_id && o.role == "text").expect("text object");
        let att_obj = bm.objects.iter().find(|o| o.source_id == r.source_id && o.role == "attachment").expect("attachment object");
        assert_eq!((text_obj.digest.as_str(), text_obj.length), (sha(t().as_bytes()).as_str(), T_LEN as u64), "{n}: text entry");
        assert_eq!((att_obj.digest.as_str(), att_obj.length), (sha(x()).as_str(), x().len() as u64), "{n}: attachment entry");
        assert!(!fx.path(DB).exists(), "{n}: active domain remained untouched");
    };

    t01_10_format_floor_a01_open_normal_restart_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        reopen_same(n, &fx, &r, &s);
        let store = fx.open();
        let ru = fx.p(&store).append(C_U, u(), None).unwrap();
        let s2 = store.status().unwrap();
        assert_eq!(deltas(&s, &s2), ONE_TEXT, "{n}: writable after restart");
        assert_eq!(
            (&ru.domain_id, ru.restore_epoch, &ru.takeover_id),
            (&s.domain_id, s.restore_epoch, &s.takeover_id),
            "{n}: domain triple retained"
        );
    };

    t01_10_format_floor_a01_open_distinct_domain_none_c_normal_wp04 => |n| {
        let (_d, sd) = Fx::new();
        let (_e, se) = Fx::new();
        let (a, b) = (sd.status().unwrap(), se.status().unwrap());
        assert_ne!(a.domain_id, b.domain_id, "{n}: domain id");
        assert_ne!(a.takeover_id, b.takeover_id, "{n}: takeover id");
        assert_eq!((b.tx_head, b.event_head), (0, 0), "{n}: second domain heads");
    };
}

// --------------------------------------------------------- a02 lock

row! {
    t01_10_format_floor_a02_open_local_locked_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        let store = fx.open();
        assert!(fs::symlink_metadata(fx.path("writer.lock")).unwrap().is_file(), "{n}: lock file");
        let p = fx.p(&store);
        assert_eq!(p.receipt(C).unwrap(), Some(r), "{n}: receipt");
        p.append(C_U, u(), None).unwrap();
        assert_eq!(deltas(&s, &store.status().unwrap()), ONE_TEXT, "{n}: owner writes");
    };

    t01_10_format_floor_a02_open_network_location_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        let before = snapshot(&fx);
        let tr = trace();
        probe::fail_next("network_location");
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Storage), "{n}: open on non-local");
        probe::fail_next("network_location");
        let fresh = fx.ws.path().join("fresh");
        assert_eq!(Store::create(&fresh).err(), Some(Error::Storage), "{n}: create on non-local");
        let sites = take(&tr);
        assert_eq!(sites.iter().filter(|s| *s == "network_location").count(), 2, "{n}: {sites:?}");
        assert!(!fresh.join(DB).exists() && !fresh.join(ACTIVE).exists(), "{n}: wrote to the location");
        assert_eq!(snapshot(&fx), before, "{n}: domain changed");
        reopen_same(n, &fx, &r, &s);
    };

    t01_10_format_floor_a02_open_second_writer_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let p = fx.p(&store);
        let r = p.append(C, t(), Some(x())).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Busy), "{n}: second writer");
        let ru = p.append(C_U, u(), None).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Busy), "{n}: second writer during appends");
        let s = store.status().unwrap();
        drop(store);
        let store = fx.open();
        assert_eq!(store.status().unwrap(), s, "{n}: Σ after handover");
        let p = fx.p(&store);
        assert_eq!((p.receipt(C).unwrap(), p.receipt(C_U).unwrap()), (Some(r), Some(ru)), "{n}");
    };

    t01_10_format_floor_a02_open_stale_pid_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        kill_at(n, &fx.dir, OPENED, || {
            assert_eq!(Store::open(&fx.dir).err(), Some(Error::Busy), "{n}: live child holds d");
        });
        // The holder's PID is now stale. Only the OS lock decides ownership.
        reopen_same(n, &fx, &r, &s);
    };

    t01_10_format_floor_a02_open_stale_lockfile_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        let lock = fx.path("writer.lock");
        assert!(lock.is_file(), "{n}: lock file left after close");
        rewrite(&lock, format!("{}\n", u32::MAX).as_bytes());
        reopen_same(n, &fx, &r, &s);
    };
}

// ------------------------------------------- a03–a06 pointer and format

fn edit(f: impl FnOnce(&mut Map<String, Value>)) -> impl FnOnce(&str) -> String {
    move |raw: &str| -> String {
        let mut m: Map<String, Value> = serde_json::from_str(raw).expect("pointer object");
        f(&mut m);
        serde_json::to_string(&m).unwrap()
    }
}

fn set(k: &'static str, v: Value) -> impl FnOnce(&str) -> String {
    edit(move |m| {
        m.insert(k.to_owned(), v);
    })
}

/// The same identifier with its last character changed.
fn flip(v: &Value) -> Value {
    let mut s = v.as_str().unwrap().to_owned();
    let last = if s.pop() == Some('0') { '1' } else { '0' };
    s.push(last);
    json!(s)
}

fn undecodable(i: &Result<Inspection, Error>) -> bool {
    matches!(i, Err(Error::Domain))
}

fn read_only(i: &Result<Inspection, Error>) -> bool {
    !matches!(
        i,
        Ok(Inspection {
            writable_format: true,
            ..
        })
    )
}

fn decoded(schema: u32, floor: u32) -> impl FnOnce(&Result<Inspection, Error>) -> bool {
    move |i: &Result<Inspection, Error>| matches!(i, Ok(x) if !x.writable_format && x.schema_version == schema && x.writer_floor == floor)
}

/// The marker alone is the supported v3 format. Inspection is about format
/// only, never database health or authority to write.
fn marker_writable(i: &Result<Inspection, Error>) -> bool {
    i.as_ref()
        .is_ok_and(|x| x.writable_format && (x.schema_version, x.writer_floor) == (SCHEMA, FLOOR))
}

/// Replace all four marker versions and recompute `completion`, so the marker
/// proof holds and only the version decision can refuse it.
fn resigned_versions(v: [u32; 4]) -> impl FnOnce(&str) -> String {
    edit(move |m| {
        for (k, x) in MARKER_VERSIONS.iter().zip(v) {
            m.insert((*k).to_owned(), json!(x));
        }
        let c = marker_proof(m);
        m.insert("completion".into(), json!(c));
    })
}

/// SQLite header field "user version": 4 bytes big-endian at offset 60.
fn header_user_version(db: &[u8]) -> u32 {
    u32::from_be_bytes(db[60..64].try_into().unwrap())
}

/// Exact v3 strict table set: twelve WP04 tables, three Call tables, and `turn_events`.
const REQUIRED_TABLES: [&str; 16] = [
    "call_receipts",
    "call_refs",
    "call_sources",
    "domain",
    "event_causes",
    "events",
    "object_refs",
    "principals",
    "read_grants",
    "receipts",
    "source_dependencies",
    "sources",
    "stream_grants",
    "turn_events",
    "withdraw_grants",
    "withdraw_receipts",
];
const CALL_TABLES: [&str; 3] = ["call_receipts", "call_refs", "call_sources"];

fn table_set(names: &[&str]) -> std::collections::BTreeSet<String> {
    names.iter().map(|s| (*s).to_owned()).collect()
}

/// Strict tables of a closed domain, read through a read-only, query-only,
/// no-follow connection. Only the verified test-owned workspace is resolved.
fn strict_tables(n: &str, ws: &Path, dir: &Path) -> std::collections::BTreeSet<String> {
    use std::os::unix::fs::MetadataExt;
    let name = dir
        .file_name()
        .unwrap_or_else(|| panic!("{n}: domain dir missing name: {}", dir.display()));
    assert_eq!(
        dir.parent(),
        Some(ws),
        "{n}: domain dir {} must be direct child of workspace {}",
        dir.display(),
        ws.display()
    );
    let ws_meta = fs::symlink_metadata(ws)
        .unwrap_or_else(|e| panic!("{n}: stat workspace {}: {e}", ws.display()));
    assert!(
        !ws_meta.file_type().is_symlink() && ws_meta.is_dir(),
        "{n}: workspace {} must be a real directory (not a symlink)",
        ws.display()
    );
    // Resolve only the verified test-owned workspace ancestor so macOS
    // system aliases such as /var -> /private/var do not trigger
    // SQLITE_OPEN_NOFOLLOW; the final domain dir and DB file are not
    // canonicalized and remain strictly checked against symlinks.
    let phys_ws = fs::canonicalize(ws)
        .unwrap_or_else(|e| panic!("{n}: canonicalize workspace {}: {e}", ws.display()));
    let phys_ws_meta = fs::symlink_metadata(&phys_ws)
        .unwrap_or_else(|e| panic!("{n}: stat physical workspace {}: {e}", phys_ws.display()));
    assert!(
        !phys_ws_meta.file_type().is_symlink()
            && phys_ws_meta.is_dir()
            && (phys_ws_meta.dev(), phys_ws_meta.ino()) == (ws_meta.dev(), ws_meta.ino()),
        "{n}: physical workspace {} mismatch with {}",
        phys_ws.display(),
        ws.display()
    );
    let phys_dir = phys_ws.join(name);
    let dir_meta = fs::symlink_metadata(&phys_dir)
        .unwrap_or_else(|e| panic!("{n}: stat domain dir {}: {e}", phys_dir.display()));
    assert!(
        !dir_meta.file_type().is_symlink() && dir_meta.is_dir(),
        "{n}: domain dir {} must be a real directory (not a symlink)",
        phys_dir.display()
    );
    let phys_db = phys_dir.join(DB);
    let db_meta = fs::symlink_metadata(&phys_db)
        .unwrap_or_else(|e| panic!("{n}: stat db {}: {e}", phys_db.display()));
    assert!(
        !db_meta.file_type().is_symlink() && db_meta.is_file(),
        "{n}: database {} must be a regular file (not a symlink)",
        phys_db.display()
    );
    let ro = rusqlite::Connection::open_with_flags(
        &phys_db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .unwrap_or_else(|e| panic!("{n}: readonly sqlite open {}: {e}", phys_db.display()));
    ro.pragma_update(None, "trusted_schema", false).unwrap();
    ro.pragma_update(None, "query_only", true).unwrap();
    let mut stmt = ro
        .prepare(
            "SELECT name FROM pragma_table_list WHERE schema='main' AND type='table' AND strict ORDER BY name",
        )
        .unwrap();
    stmt.query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<rusqlite::Result<std::collections::BTreeSet<String>>>()
        .unwrap()
}

/// E15: on a closed, cleanly checkpointed copy publish a re-signed marker
/// with `marker` versions and/or a database header with user_version `uv`.
/// Inspection must satisfy `inspect`; open and initialization refuse without
/// converting, creating tables or writing; the originals then reopen to the
/// same receipt and Σ.
fn version_refused(
    n: &str,
    marker: Option<[u32; 4]>,
    uv: Option<u32>,
    inspect: impl FnOnce(&Result<Inspection, Error>) -> bool,
) {
    let (fx, r, s) = closed_committed();
    assert!(
        !fx.path("core.sqlite3-wal").exists(),
        "{n}: WAL left after clean close"
    );
    let orig_active = fs::read(fx.path(ACTIVE)).unwrap();
    let orig_db = fs::read(fx.path(DB)).unwrap();
    assert_eq!(
        header_user_version(&orig_db),
        USER_VERSION,
        "{n}: control user_version"
    );
    assert!(
        marker_writable(&Store::inspect(&fx.dir)),
        "{n}: control inspection"
    );
    if let Some(v) = marker {
        assert_ne!(v, V3, "{n}: a counterexample must differ from V3");
        let raw = resigned_versions(v)(std::str::from_utf8(&orig_active).unwrap());
        rewrite(&fx.path(ACTIVE), raw.as_bytes());
    }
    if let Some(v) = uv {
        assert_ne!(
            v, USER_VERSION,
            "{n}: a counterexample must differ from user_version"
        );
        let mut db = orig_db.clone();
        db[60..64].copy_from_slice(&v.to_be_bytes());
        rewrite(&fx.path(DB), &db);
    }
    let before = snapshot(&fx);
    let i = Store::inspect(&fx.dir);
    assert!(inspect(&i), "{n}: unexpected inspection {i:?}");
    assert_eq!(snapshot(&fx), before, "{n}: inspection wrote to the domain");
    refused(n, &fx);
    if let Some(v) = uv {
        let now = header_user_version(&fs::read(fx.path(DB)).unwrap());
        assert_eq!(now, v, "{n}: user_version converted");
    }
    rewrite(&fx.path(ACTIVE), &orig_active);
    rewrite(&fx.path(DB), &orig_db);
    reopen_same(n, &fx, &r, &s);
}

/// Open and initialization both refuse, writing nothing.
fn refused(n: &str, fx: &Fx) {
    let before = snapshot(fx);
    assert_eq!(
        Store::open(&fx.dir).err(),
        Some(Error::Domain),
        "{n}: open must refuse"
    );
    assert_eq!(
        Store::create(&fx.dir).err(),
        Some(Error::Domain),
        "{n}: initialized over it"
    );
    assert_eq!(snapshot(fx), before, "{n}: refusal wrote to the domain");
}

/// A pointer edit that must still open: inspection is writable at the v3
/// schema and floor.
fn pointer_ok(n: &str, change: impl FnOnce(&str) -> String) {
    let (fx, r, s) = closed_committed();
    let raw = fs::read_to_string(fx.path(ACTIVE)).unwrap();
    rewrite(&fx.path(ACTIVE), change(&raw).as_bytes());
    let i = Store::inspect(&fx.dir).unwrap_or_else(|e| panic!("{n}: inspect {e:?}"));
    assert_eq!(
        (i.writable_format, i.schema_version, i.writer_floor),
        (true, SCHEMA, FLOOR),
        "{n}: inspection"
    );
    reopen_same(n, &fx, &r, &s);
}

/// A defective pointer: read-only inspection gives `inspect`, open refuses,
/// nothing is written, and the original pointer reopens to the same receipt.
fn pointer_refused(
    n: &str,
    change: impl FnOnce(&str) -> String,
    inspect: impl FnOnce(&Result<Inspection, Error>) -> bool,
) {
    let (fx, r, s) = closed_committed();
    let orig = fs::read(fx.path(ACTIVE)).unwrap();
    rewrite(
        &fx.path(ACTIVE),
        change(std::str::from_utf8(&orig).unwrap()).as_bytes(),
    );
    let before = snapshot(&fx);
    let i = Store::inspect(&fx.dir);
    assert!(inspect(&i), "{n}: unexpected inspection (ok={})", i.is_ok());
    assert_eq!(snapshot(&fx), before, "{n}: inspection wrote to the domain");
    refused(n, &fx);
    rewrite(&fx.path(ACTIVE), &orig);
    reopen_same(n, &fx, &r, &s);
}

row! {
    // Reserialized but unchanged: proves the edit path itself keeps the proof valid.
    t01_10_format_floor_a03_open_verified_pointer_none_c_normal_wp04 => |n| pointer_ok(n, edit(|_| {}));
    // The same value twice, so only duplicate-key detection can refuse it.
    t01_10_format_floor_a03_open_ambiguous_pointer_none_c_normal_wp04 => |n| pointer_refused(n, |raw| {
        let m: Map<String, Value> = serde_json::from_str(raw).unwrap();
        let body = raw.trim_start().strip_prefix('{').unwrap();
        format!("{{\"domain_id\":{},{body}", m["domain_id"])
    }, read_only);
    t01_10_format_floor_a03_open_wrong_directory_none_c_normal_wp04 => |n| pointer_refused(n, edit(|m| {
        let v = flip(&m["directory_id"]);
        m.insert("directory_id".into(), v);
    }), read_only);
    t01_10_format_floor_a03_open_wrong_version_none_c_normal_wp04 =>
        |n| pointer_refused(n, set("schema_version", json!(0)), read_only);
    t01_10_format_floor_a03_open_absent_completion_none_c_normal_wp04 => |n| pointer_refused(n, edit(|m| {
        m.remove("completion");
    }), read_only);
    t01_10_format_floor_a03_open_unknown_formats_none_c_normal_wp04 => |n| pointer_refused(n, edit(|m| {
        for k in ["schema_version", "writer_floor", "object_version", "checkpoint_version"] {
            m.insert(k.into(), json!("v1"));
        }
    }), undecodable);
    t01_10_format_floor_a03_open_newer_inactive_timestamp_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        let raw = fs::read_to_string(fx.path(ACTIVE)).unwrap();
        let newer = edit(|m| {
            let v = flip(&m["domain_id"]);
            m.insert("domain_id".into(), v.clone());
            m.insert("directory_id".into(), v);
        })(&raw);
        fs::write(fx.path("active.new"), newer).unwrap();
        reopen_same(n, &fx, &r, &s);
        assert_eq!(fs::read_to_string(fx.path(ACTIVE)).unwrap(), raw, "{n}: active replaced");
    };

    t01_10_format_floor_a04_open_supported_none_c_normal_wp04 => |n| pointer_ok(n, str::to_owned);
    t01_10_format_floor_a04_open_schema_unknown_none_c_normal_wp04 =>
        |n| pointer_refused(n, set("schema_version", json!("x")), undecodable);
    t01_10_format_floor_a04_open_object_unknown_none_c_normal_wp04 =>
        |n| pointer_refused(n, set("object_version", json!("x")), undecodable);
    t01_10_format_floor_a04_open_checkpoint_unknown_none_c_normal_wp04 =>
        |n| pointer_refused(n, set("checkpoint_version", json!("x")), undecodable);
    t01_10_format_floor_a04_open_writer_floor_unknown_none_c_normal_wp04 =>
        |n| pointer_refused(n, set("writer_floor", json!("x")), undecodable);
    // WP05: incompatible means `supported + 1` for each field alone.
    t01_10_format_floor_a04_open_schema_incompatible_none_c_normal_wp04 =>
        |n| pointer_refused(n, set("schema_version", json!(SCHEMA + 1)), decoded(SCHEMA + 1, FLOOR));
    t01_10_format_floor_a04_open_object_incompatible_none_c_normal_wp04 =>
        |n| pointer_refused(n, set("object_version", json!(OBJECT + 1)), read_only);
    t01_10_format_floor_a04_open_checkpoint_incompatible_none_c_normal_wp04 =>
        |n| pointer_refused(n, set("checkpoint_version", json!(CHECKPOINT + 1)), read_only);
    t01_10_format_floor_a04_open_writer_floor_above_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        let orig = fs::read(fx.path(ACTIVE)).unwrap();
        fs::remove_file(fx.path("writer.lock")).unwrap();
        rewrite(&fx.path(ACTIVE), set("writer_floor", json!(FLOOR + 1))(std::str::from_utf8(&orig).unwrap()).as_bytes());
        let i = Store::inspect(&fx.dir);
        assert!(decoded(SCHEMA, FLOOR + 1)(&i), "{n}: unexpected inspection {i:?}");
        refused(n, &fx);
        assert!(!fx.path("writer.lock").exists(), "{n}: incompatible pointer created writer.lock");
        rewrite(&fx.path(ACTIVE), &orig);
        reopen_same(n, &fx, &r, &s);
    };
    t01_10_format_floor_a04_open_writer_floor_equal_none_c_normal_wp04 =>
        |n| pointer_ok(n, set("writer_floor", json!(FLOOR)));
    // v3: the writer makes floor 2 (former v2) a legal, decodable value. Re-signed so
    // only the version decision can refuse (see FLOOR_BELOW_WRITABLE). Floor 0
    // stays invalid and undecodable.
    t01_10_format_floor_a04_open_writer_floor_below_none_c_normal_wp04 => |n| {
        let below = [SCHEMA, FLOOR - 1, OBJECT, CHECKPOINT];
        if FLOOR_BELOW_WRITABLE {
            pointer_ok(n, resigned_versions(below));
        } else {
            version_refused(n, Some(below), None, decoded(SCHEMA, FLOOR - 1));
        }
        pointer_refused(n, set("writer_floor", json!(0)), undecodable);
    };

    t01_10_format_floor_a05_open_diagnostics_supported_none_c_normal_wp04 =>
        |n| pointer_refused(n, set("writer_floor", json!(FLOOR + 1)), decoded(SCHEMA, FLOOR + 1));
    t01_10_format_floor_a05_open_diagnostics_unsupported_none_c_normal_wp04 =>
        |n| pointer_refused(n, |_| format!("writer_floor={}\n", FLOOR + 1), undecodable);

    t01_10_format_floor_a06_open_validated_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        assert_eq!(
            (&r.domain_id, r.restore_epoch, &r.takeover_id),
            (&s.domain_id, s.restore_epoch, &s.takeover_id),
            "{n}: receipt carries the domain triple"
        );
        let i = Store::inspect(&fx.dir).unwrap_or_else(|e| panic!("{n}: inspect {e:?}"));
        assert!(i.writable_format, "{n}: inspection");
        settings_ok(n, &s);
        reopen_same(n, &fx, &r, &s);
    };
    // Recompute a valid completion proof so Store::inspect succeeds and DB
    // identity validation is the actual rejection point.
    t01_10_format_floor_a06_open_domain_mismatch_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        let orig = fs::read(fx.path(ACTIVE)).unwrap();
        let signed = edit(|m| {
            let v = flip(&m["domain_id"]);
            m.insert("domain_id".into(), v.clone());
            m.insert("directory_id".into(), v);
            let c = marker_proof(m);
            m.insert("completion".into(), json!(c));
        })(std::str::from_utf8(&orig).unwrap());
        rewrite(&fx.path(ACTIVE), signed.as_bytes());
        let i = Store::inspect(&fx.dir).unwrap_or_else(|e| panic!("{n}: valid pointer inspect {e:?}"));
        assert_eq!((i.writable_format, i.schema_version, i.writer_floor), (true, SCHEMA, FLOOR), "{n}: pointer itself valid");
        refused(n, &fx);
        rewrite(&fx.path(ACTIVE), &orig);
        reopen_same(n, &fx, &r, &s);
    };
    t01_10_format_floor_a06_open_profile_mismatch_none_c_normal_wp04 =>
        |n| pointer_refused(n, set("profile", json!("fixture")), read_only);
    // Recompute a valid completion proof so Store::inspect succeeds and DB
    // restore_epoch validation is the actual rejection point.
    t01_10_format_floor_a06_open_wrong_restore_epoch_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        let orig = fs::read(fx.path(ACTIVE)).unwrap();
        let signed = edit(|m| {
            let e = m["restore_epoch"].as_u64().unwrap();
            m.insert("restore_epoch".into(), json!(e + 1));
            let c = marker_proof(m);
            m.insert("completion".into(), json!(c));
        })(std::str::from_utf8(&orig).unwrap());
        rewrite(&fx.path(ACTIVE), signed.as_bytes());
        let i = Store::inspect(&fx.dir).unwrap_or_else(|e| panic!("{n}: valid pointer inspect {e:?}"));
        assert_eq!((i.writable_format, i.schema_version, i.writer_floor), (true, SCHEMA, FLOOR), "{n}: pointer itself valid");
        refused(n, &fx);
        rewrite(&fx.path(ACTIVE), &orig);
        reopen_same(n, &fx, &r, &s);
    };
    // Corrupt actual database page bytes on a closed copy while keeping a valid
    // active pointer, proving DB integrity refusal and clean restoration.
    t01_10_format_floor_a06_open_bad_db_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        assert!(!fx.path("core.sqlite3-wal").exists(), "{n}: WAL left after clean close");
        let orig_db = fs::read(fx.path(DB)).unwrap();
        assert!(orig_db.len() >= 8192, "{n}: unexpected small db ({})", orig_db.len());
        let mut corrupt = orig_db.clone();
        for b in &mut corrupt[4096..4224] {
            *b ^= 0xFF;
        }
        rewrite(&fx.path(DB), &corrupt);
        assert!(Store::inspect(&fx.dir).unwrap().writable_format, "{n}: pointer still valid");
        let before = snapshot(&fx);
        let err = Store::open(&fx.dir).err();
        assert!(matches!(err, Some(Error::Domain | Error::Storage)), "{n}: corrupt db open gave {err:?}");
        assert_eq!(Store::create(&fx.dir).err(), Some(Error::Domain), "{n}: create over corrupt db");
        assert_eq!(snapshot(&fx), before, "{n}: refusal wrote to domain");
        rewrite(&fx.path(DB), &orig_db);
        reopen_same(n, &fx, &r, &s);
    };
    // Cold open rejects both a malformed WAL header and a complete
    // current-generation WAL frame with an invalid checksum.
    t01_10_format_floor_a06_open_invalid_wal_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        let wal = fx.path("core.sqlite3-wal");
        assert!(!wal.exists(), "{n}: WAL left after clean close");
        // 1. Malformed WAL header.
        fs::OpenOptions::new().write(true).create_new(true).mode(0o600)
            .open(&wal).and_then(|mut f| f.write_all(&[0xDEu8; 32])).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: bad WAL header");
        assert_eq!(Store::create(&fx.dir).err(), Some(Error::Domain), "{n}: create with bad WAL");
        fs::remove_file(&wal).unwrap();
        reopen_same(n, &fx, &r, &s);
        // 2. Valid WAL header + complete current-generation frame with bad checksum.
        let bad_frame = build_invalid_wal_frame();
        fs::OpenOptions::new().write(true).create_new(true).mode(0o600)
            .open(&wal).and_then(|mut f| f.write_all(&bad_frame)).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: bad current-gen WAL frame");
        fs::remove_file(&wal).unwrap();
        let store = fx.open();
        assert_eq!(store.status().unwrap(), s, "{n}: Σ after WAL cleanup");
        let p = fx.p(&store);
        assert_eq!(p.receipt(C).unwrap(), Some(r.clone()), "{n}: original receipt");
        let ru = p.append(C_U, u(), None).unwrap();
        assert_eq!(deltas(&s, &store.status().unwrap()), ONE_TEXT, "{n}: next write after recovery");
        readback(n, &p, &r);
        readback_u(n, &p, &ru.source_id);
    };
    // Product-owned fault `omit_stream_grants` omits only `stream_grants` during
    // initial empty installation. Cold reopen with no fault set verifies that
    // `backup::validate` reaches `missing_required_table` (after integrity, FK,
    // identity, event heads, and receipt checks pass) and returns Error::Domain.
    t01_10_format_floor_a06_open_missing_key_table_none_c_normal_wp04 => |n| {
        let read_strict_tables = |ws: &Path, dir: &Path| strict_tables(n, ws, dir);
        let expected_required = table_set(&REQUIRED_TABLES);

        // Healthy equivalent empty control domain.
        let (ctrl_fx, ctrl_store) = Fx::new();
        let ctrl_s = ctrl_store.status().unwrap();
        settings_ok(n, &ctrl_s);
        assert_eq!(
            (ctrl_s.tx_head, ctrl_s.event_head, ctrl_s.events, ctrl_s.receipts, ctrl_s.sources, ctrl_s.references),
            (0, 0, 0, 0, 0, 0),
            "{n}: control initial heads"
        );
        drop(ctrl_store);
        let ctrl_tables = read_strict_tables(ctrl_fx.ws.path(), &ctrl_fx.dir);
        assert_eq!(ctrl_tables.len(), 16, "{n}: control strict table count: {ctrl_tables:?}");
        assert_eq!(ctrl_tables, expected_required, "{n}: control strict table set");
        let ctrl_diag = inspect_start(&ctrl_fx.dir, StartMode::Reopen);
        assert!(
            !ctrl_diag.ready && ctrl_diag.error.is_none() && ctrl_diag.status.as_ref() == Some(&ctrl_s),
            "{n}: control inspect_start {ctrl_diag:?}"
        );
        let ctrl_tr = trace();
        let ctrl_reopen = ctrl_fx.open();
        let ctrl_sites = take(&ctrl_tr);
        assert!(
            !ctrl_sites.iter().any(|s| s == "missing_required_table"),
            "{n}: control emitted missing_required_table: {ctrl_sites:?}"
        );
        assert_eq!(ctrl_reopen.status().unwrap(), ctrl_s, "{n}: control cold reopen status");
        drop(ctrl_reopen);

        // Isolated domain with `omit_stream_grants` consumed in sqlite::create.
        // No business operations are attempted on the incomplete Store.
        let bad_ws = workspace();
        let bad_dir = bad_ws.path().join("d");
        probe::fail_next("omit_stream_grants");
        let (bad_store, _bad_creds) = Store::create(&bad_dir).expect("faulted create");
        drop(bad_store);
        let bad_tables = read_strict_tables(bad_ws.path(), &bad_dir);
        let missing_tables: Vec<String> = ctrl_tables.difference(&bad_tables).cloned().collect();
        let extra_tables: Vec<String> = bad_tables.difference(&ctrl_tables).cloned().collect();
        assert_eq!(bad_tables.len(), 15, "{n}: faulted strict table count: {bad_tables:?}");
        assert_eq!(missing_tables, vec!["stream_grants".to_owned()], "{n}: faulted missing table diff");
        assert!(extra_tables.is_empty(), "{n}: unexpected extra strict tables: {extra_tables:?}");

        let active_raw = fs::read(bad_dir.join(ACTIVE)).unwrap();
        let active_meta: Map<String, Value> = serde_json::from_slice(&active_raw).unwrap();
        let bad_domain_id = active_meta["domain_id"].as_str().unwrap().to_owned();
        let bad_restore_epoch = active_meta["restore_epoch"].as_u64().unwrap();
        let bad_takeover_id = active_meta["takeover_id"].as_str().unwrap().to_owned();
        let bad_profile = active_meta["profile"].as_str().unwrap().to_owned();
        assert_eq!(bad_profile, "normal", "{n}: faulted domain profile");
        assert_eq!(active_meta["schema_version"], json!(SCHEMA), "{n}: schema_version");
        assert_eq!(active_meta["writer_floor"], json!(FLOOR), "{n}: writer_floor");
        assert_eq!(active_meta["object_version"], json!(OBJECT), "{n}: object_version");
        assert_eq!(active_meta["checkpoint_version"], json!(CHECKPOINT), "{n}: checkpoint_version");
        assert!(
            active_meta.get("completion").and_then(Value::as_str).is_some_and(|c| !c.is_empty()),
            "{n}: active completion proof"
        );

        // Independent read-only diagnostics before cold reopen.
        let ptr_i = Store::inspect(&bad_dir).unwrap_or_else(|e| panic!("{n}: faulted inspect {e:?}"));
        assert_eq!(
            (ptr_i.writable_format, ptr_i.schema_version, ptr_i.writer_floor),
            (true, SCHEMA, FLOOR),
            "{n}: active pointer valid on faulted domain"
        );
        let diag = inspect_start(&bad_dir, StartMode::Reopen);
        assert!(!diag.ready && diag.error.is_none(), "{n}: inspect_start {diag:?}");
        let diag_s = diag.status.as_ref().expect("independent read-only status");
        settings_ok(n, diag_s);
        assert_eq!(
            (&diag_s.domain_id, diag_s.restore_epoch, &diag_s.takeover_id),
            (&bad_domain_id, bad_restore_epoch, &bad_takeover_id),
            "{n}: identity match before cold reopen"
        );
        assert_eq!(
            (diag_s.tx_head, diag_s.event_head, diag_s.events, diag_s.receipts, diag_s.sources, diag_s.references),
            (0, 0, 0, 0, 0, 0),
            "{n}: faulted empty heads"
        );
        let before_digests = (
            sha_file(&bad_dir.join(ACTIVE)),
            sha_file(&bad_dir.join(DB)),
        );

        // Cold reopen on the same thread with no fault set.
        let tr = trace();
        assert_eq!(Store::open(&bad_dir).err(), Some(Error::Domain), "{n}: open missing stream_grants");
        let sites = take(&tr);
        assert!(
            sites.iter().any(|s| s == "missing_required_table"),
            "{n}: missing_required_table not observed in {sites:?}"
        );
        assert_eq!(Store::create(&bad_dir).err(), Some(Error::Domain), "{n}: create over faulted domain");
        let after_digests = (
            sha_file(&bad_dir.join(ACTIVE)),
            sha_file(&bad_dir.join(DB)),
        );
        assert_eq!(after_digests, before_digests, "{n}: refusal mutated faulted domain");

        // Unrelated healthy domain continues making progress.
        let (other_fx, other_store) = Fx::new();
        let other_s0 = other_store.status().unwrap();
        let other_p = other_fx.p(&other_store);
        let other_r = other_p.append(C_U, u(), None).unwrap();
        assert_eq!(deltas(&other_s0, &other_store.status().unwrap()), ONE_TEXT, "{n}: unrelated domain delta");
        readback_u(n, &other_p, &other_r.source_id);
        drop(other_store);

        // Second healthy creation and cold reopen on the same thread proves one-shot fault behavior.
        let (fresh_fx, fresh_store) = Fx::new();
        let fresh_s0 = fresh_store.status().unwrap();
        settings_ok(n, &fresh_s0);
        assert_eq!(
            (fresh_s0.tx_head, fresh_s0.event_head, fresh_s0.events, fresh_s0.receipts, fresh_s0.sources, fresh_s0.references),
            (0, 0, 0, 0, 0, 0),
            "{n}: one-shot fresh initial heads"
        );
        drop(fresh_store);
        let fresh_tr = trace();
        let fresh_reopen = fresh_fx.open();
        let fresh_sites = take(&fresh_tr);
        assert!(
            !fresh_sites.iter().any(|s| s == "missing_required_table"),
            "{n}: one-shot fresh reopen emitted missing_required_table: {fresh_sites:?}"
        );
        assert_eq!(fresh_reopen.status().unwrap(), fresh_s0, "{n}: one-shot fresh status");
        let fresh_p = fresh_fx.p(&fresh_reopen);
        let fresh_r = fresh_p.append(C_U, u(), None).unwrap();
        assert_eq!(deltas(&fresh_s0, &fresh_reopen.status().unwrap()), ONE_TEXT, "{n}: one-shot fresh write");
        readback_u(n, &fresh_p, &fresh_r.source_id);
        drop(fresh_reopen);

        // Original faulted domain remains refused with no lawful in-place recovery.
        let retry_tr = trace();
        assert_eq!(Store::open(&bad_dir).err(), Some(Error::Domain), "{n}: faulted domain still refused");
        let retry_sites = take(&retry_tr);
        assert!(
            retry_sites.iter().any(|s| s == "missing_required_table"),
            "{n}: missing_required_table not observed on retry: {retry_sites:?}"
        );
        assert_eq!(
            (sha_file(&bad_dir.join(ACTIVE)), sha_file(&bad_dir.join(DB))),
            before_digests,
            "{n}: faulted domain changed on retry"
        );

        emit_fx(
            n,
            "a06_missing_key_table",
            json!({
                "missing_table": missing_tables[0],
                "missing_tables": missing_tables,
                "extra_tables": extra_tables,
                "required_tables_present": bad_tables.len(),
                "required_tables_expected": ctrl_tables.len(),
                "witness_kind": "production_probe_and_readonly_sqlite",
                "rejection_stage": "missing_required_table",
                "open_error": "Domain",
                "production_probe": {
                    "rejection_stage": "missing_required_table",
                    "open_error": "Domain",
                    "probe_carries_counts_or_names": false
                },
                "readonly_sqlite_evidence": {
                    "open_flags": "SQLITE_OPEN_READ_ONLY|SQLITE_OPEN_NOFOLLOW",
                    "query_only": true,
                    "trusted_schema": false,
                    "control_strict_table_count": ctrl_tables.len(),
                    "control_strict_tables": ctrl_tables,
                    "faulted_strict_table_count": bad_tables.len(),
                    "faulted_strict_tables": bad_tables,
                    "missing_tables": missing_tables,
                    "extra_tables": extra_tables
                },
                "identity_matched": true,
                "profile": bad_profile,
                "schema_version": active_meta["schema_version"],
                "writer_floor": active_meta["writer_floor"],
                "earlier_checks_passed": [
                    format!("user_version={USER_VERSION}"),
                    "integrity_check=ok",
                    "foreign_key_check=empty",
                    "identity_match",
                    "event_heads_match",
                    "receipt_counts_match"
                ],
                "ctrl_missing_stage_seen": false,
                "one_shot_healthy_reopen": true,
                "unrelated_domain_progress": true,
                "recovery": "UNVERIFIED_NO_LAWFUL_RESTORE",
            }),
        );
    };
}

fn marker_proof(m: &Map<String, Value>) -> String {
    let bytes = serde_json::to_vec(&(
        m["directory_id"].as_str().unwrap(),
        m["domain_id"].as_str().unwrap(),
        m["takeover_id"].as_str().unwrap(),
        m["restore_epoch"].as_u64().unwrap(),
        m["profile"].as_str().unwrap(),
        m["schema_version"].as_u64().unwrap() as u32,
        m["writer_floor"].as_u64().unwrap() as u32,
        m["object_version"].as_u64().unwrap() as u32,
        m["checkpoint_version"].as_u64().unwrap() as u32,
    ))
    .unwrap();
    sha(&bytes)
}

// ------------------------------- WP05 E15 storage boundaries, retargeted to v3

row! {
    // supported + 1, one field at a time with a valid marker proof:
    // (schema, floor, object, checkpoint, user_version) = (4, 4, 2, 4, 4).
    t01_10_format_floor_e15_open_schema_plus_one_none_c_normal_wp05 =>
        |n| version_refused(n, Some([SCHEMA + 1, FLOOR, OBJECT, CHECKPOINT]), None, decoded(SCHEMA + 1, FLOOR));
    t01_10_format_floor_e15_open_writer_floor_plus_one_none_c_normal_wp05 =>
        |n| version_refused(n, Some([SCHEMA, FLOOR + 1, OBJECT, CHECKPOINT]), None, decoded(SCHEMA, FLOOR + 1));
    t01_10_format_floor_e15_open_object_plus_one_none_c_normal_wp05 =>
        |n| version_refused(n, Some([SCHEMA, FLOOR, OBJECT + 1, CHECKPOINT]), None, decoded(SCHEMA, FLOOR));
    t01_10_format_floor_e15_open_checkpoint_plus_one_none_c_normal_wp05 =>
        |n| version_refused(n, Some([SCHEMA, FLOOR, OBJECT, CHECKPOINT + 1]), None, decoded(SCHEMA, FLOOR));
    // The marker is untouched, so inspection stays positive (format only);
    // the shared open validation must refuse the database itself.
    t01_10_format_floor_e15_open_user_version_plus_one_none_c_normal_wp05 =>
        |n| version_refused(n, None, Some(USER_VERSION + 1), marker_writable);

    // Mixed v1/current combinations (names keep the WP05 "v2" = current
    // wording; the current values are now v3). The literal 1 values are
    // deliberately invalid and stay v1. Never writable, never converted.
    t01_10_format_floor_e15_open_mixed_schema_v1_none_c_normal_wp05 =>
        |n| version_refused(n, Some([1, FLOOR, OBJECT, CHECKPOINT]), None, decoded(1, FLOOR));
    t01_10_format_floor_e15_open_mixed_checkpoint_v1_none_c_normal_wp05 =>
        |n| version_refused(n, Some([SCHEMA, FLOOR, OBJECT, 1]), None, decoded(SCHEMA, FLOOR));
    t01_10_format_floor_e15_open_mixed_v2_marker_v1_db_none_c_normal_wp05 =>
        |n| version_refused(n, None, Some(1), marker_writable);
    t01_10_format_floor_e15_open_mixed_v1_marker_v2_db_none_c_normal_wp05 =>
        |n| version_refused(n, Some([1, 1, 1, 1]), None, decoded(1, 1));
    // A v1 marker and v1 header on a v2 table set. Only `Store::inspect` may
    // decode it; open and create refuse. This is a synthesized sample, not a
    // domain written by the WP04 binary.
    t01_10_format_floor_e15_open_v1_marker_and_db_none_c_normal_wp05 =>
        |n| version_refused(n, Some([1, 1, 1, 1]), Some(1), decoded(1, 1));

    // Product-owned fault `omit_call_tables` installs a fresh domain without
    // the three Call tables. Marker and user_version stay v3, so only the
    // required-table check can refuse. Cold open never creates the tables.
    t01_10_format_floor_e15_open_missing_call_tables_none_c_normal_wp05 => |n| {
        let required = table_set(&REQUIRED_TABLES);
        let without_call: std::collections::BTreeSet<String> =
            required.difference(&table_set(&CALL_TABLES)).cloned().collect();
        assert_eq!(without_call.len(), 13, "{n}: WP04 + Turn table set");
        assert!(without_call.contains("turn_events"), "{n}: turn_events remains present");

        // Healthy control: exact v3 table set, reopens without the stage.
        let (ctrl_fx, ctrl_store) = Fx::new();
        let ctrl_s = ctrl_store.status().unwrap();
        drop(ctrl_store);
        assert_eq!(strict_tables(n, ctrl_fx.ws.path(), &ctrl_fx.dir), required, "{n}: control tables");
        let ctrl_tr = trace();
        let ctrl_reopen = ctrl_fx.open();
        assert!(!take(&ctrl_tr).iter().any(|s| s == "missing_required_table"), "{n}: control stage");
        assert_eq!(ctrl_reopen.status().unwrap(), ctrl_s, "{n}: control cold reopen");
        drop(ctrl_reopen);

        // Faulted fresh domain. No business operation runs on it.
        let bad_ws = workspace();
        let bad_dir = bad_ws.path().join("d");
        probe::fail_next("omit_call_tables");
        let (bad_store, _bad_creds) = Store::create(&bad_dir).expect("faulted create");
        drop(bad_store);
        // Product clean-close evidence first, before any test-side audit. A
        // read-only SQLite connection on a WAL-mode file creates an empty
        // -wal/-shm pair it cannot remove, so the audit must come after.
        let wal = bad_dir.join("core.sqlite3-wal");
        assert!(!wal.exists(), "{n}: WAL left after clean close");
        let db = fs::read(bad_dir.join(DB)).unwrap();
        assert_eq!(header_user_version(&db), USER_VERSION, "{n}: faulted user_version");
        let digests = || (sha_file(&bad_dir.join(ACTIVE)), sha_file(&bad_dir.join(DB)));
        let before = digests();
        let i = Store::inspect(&bad_dir).unwrap_or_else(|e| panic!("{n}: inspect {e:?}"));
        assert!(marker_writable(&Ok(i)), "{n}: v3 marker on faulted domain");
        let bad_tables = strict_tables(n, bad_ws.path(), &bad_dir);
        assert_eq!(bad_tables, without_call, "{n}: exactly the Call tables are missing");
        // The read-only audit wrote no frame and did not touch the originals.
        let wal_len = fs::metadata(&wal).map(|m| m.len()).unwrap_or(0);
        assert_eq!(wal_len, 0, "{n}: read-only audit wrote WAL frames");
        assert_eq!(digests(), before, "{n}: read-only audit changed the domain");

        for attempt in ["first", "retry"] {
            let tr = trace();
            assert_eq!(Store::open(&bad_dir).err(), Some(Error::Domain), "{n}: {attempt} open");
            let sites = take(&tr);
            assert!(
                sites.iter().any(|s| s == "missing_required_table"),
                "{n}: {attempt}: missing_required_table not observed in {sites:?}"
            );
            assert_eq!(Store::create(&bad_dir).err(), Some(Error::Domain), "{n}: {attempt} create");
            assert_eq!(digests(), before, "{n}: {attempt}: refusal mutated the domain");
            let wal_len = fs::metadata(&wal).map(|m| m.len()).unwrap_or(0);
            assert_eq!(wal_len, 0, "{n}: {attempt}: refusal wrote WAL frames");
            assert_eq!(strict_tables(n, bad_ws.path(), &bad_dir), without_call, "{n}: {attempt}: tables created");
        }

        // Unrelated healthy domain progresses.
        let (other_fx, other_store) = Fx::new();
        let other_s0 = other_store.status().unwrap();
        let other_p = other_fx.p(&other_store);
        let other_r = other_p.append(C_U, u(), None).unwrap();
        assert_eq!(deltas(&other_s0, &other_store.status().unwrap()), ONE_TEXT, "{n}: unrelated delta");
        readback_u(n, &other_p, &other_r.source_id);

        emit_fx(n, "e15_missing_call_tables", json!({
            "fault": "omit_call_tables",
            "missing_tables": CALL_TABLES,
            "faulted_strict_table_count": bad_tables.len(),
            "marker_writable": true,
            "user_version": USER_VERSION,
            "open_error": "Domain",
            "rejection_stage": "missing_required_table",
            "tables_created_on_refusal": false,
            "unrelated_domain_progress": true,
            "recovery": "UNVERIFIED_NO_LAWFUL_RESTORE",
        }));
    };
}

fn wal_checksum_le(mut a: u32, mut b: u32, data: &[u8]) -> (u32, u32) {
    for word in data.chunks_exact(8) {
        a = a
            .wrapping_add(u32::from_le_bytes(word[..4].try_into().unwrap()))
            .wrapping_add(b);
        b = b
            .wrapping_add(u32::from_le_bytes(word[4..].try_into().unwrap()))
            .wrapping_add(a);
    }
    (a, b)
}

fn build_invalid_wal_frame() -> Vec<u8> {
    let mut out = Vec::with_capacity(32 + 24 + 4096);
    let mut hdr = [0u8; 32];
    hdr[0..4].copy_from_slice(&0x377f0682u32.to_be_bytes());
    hdr[4..8].copy_from_slice(&3007000u32.to_be_bytes());
    hdr[8..12].copy_from_slice(&4096u32.to_be_bytes());
    hdr[12..16].copy_from_slice(&0u32.to_be_bytes());
    hdr[16..20].copy_from_slice(&0x11223344u32.to_be_bytes());
    hdr[20..24].copy_from_slice(&0x55667788u32.to_be_bytes());
    let (a, b) = wal_checksum_le(0, 0, &hdr[..24]);
    hdr[24..28].copy_from_slice(&a.to_be_bytes());
    hdr[28..32].copy_from_slice(&b.to_be_bytes());
    out.extend_from_slice(&hdr);
    let mut frame = vec![0u8; 24 + 4096];
    frame[0..4].copy_from_slice(&1u32.to_be_bytes());
    frame[4..8].copy_from_slice(&1u32.to_be_bytes());
    frame[8..16].copy_from_slice(&hdr[16..24]);
    frame[16..20].copy_from_slice(&(!a).to_be_bytes());
    frame[20..24].copy_from_slice(&(!b).to_be_bytes());
    out.extend_from_slice(&frame);
    out
}

// ------------------------------------------------------- a07 settings

/// One startup setting unavailable: no store, nothing written. Then the
/// healthy configuration is certified with a real receipt.
fn startup_fault(n: &str, stage: &'static str) {
    let (fx, r, s) = closed_committed();
    let before = snapshot(&fx);
    let tr = trace();
    probe::fail_next(stage);
    assert_eq!(
        Store::open(&fx.dir).err(),
        Some(Error::Storage),
        "{n}: open with {stage}"
    );
    let sites = take(&tr);
    assert!(
        sites.iter().any(|s| s == stage),
        "{n}: {stage} not evaluated: {sites:?}"
    );
    assert_eq!(snapshot(&fx), before, "{n}: failed startup wrote");
    let store = fx.open();
    settings_ok(n, &store.status().unwrap());
    let p = fx.p(&store);
    assert_eq!(p.receipt(C).unwrap(), Some(r), "{n}: original receipt");
    p.append(C_U, u(), None).unwrap();
    assert_eq!(
        deltas(&s, &store.status().unwrap()),
        ONE_TEXT,
        "{n}: durable write after repair"
    );
}

fn full_flush(n: &str, supported: bool) {
    let (fx, store, r, _) = committed();
    let s = store.status().unwrap();
    settings_ok(n, &s);
    drop(store);
    let s2 = fx.open().status().unwrap();
    settings_ok(n, &s2);
    emit_fx(
        n,
        "platform",
        json!({ "os": std::env::consts::OS, "full_fsync": [s.full_fsync, s2.full_fsync] }),
    );
    if supported {
        assert!(s.full_fsync && s2.full_fsync, "{n}: full flush not active");
    }
    reopen_same(n, &fx, &r, &s2);
}

row! {
    t01_10_format_floor_a07_open_durable_none_c_normal_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        settings_ok(n, &s);
        reopen_same(n, &fx, &r, &s);
    };
    t01_10_format_floor_a07_open_wal_unavailable_none_c_normal_wp04 => |n| startup_fault(n, "wal_unavailable");
    t01_10_format_floor_a07_open_foreign_keys_unavailable_none_c_normal_wp04 =>
        |n| startup_fault(n, "foreign_keys_unavailable");
    t01_10_format_floor_a07_open_full_sync_unavailable_none_c_normal_wp04 =>
        |n| startup_fault(n, "full_sync_unavailable");
    #[cfg(target_os = "macos")]
    t01_10_format_floor_a07_open_full_flush_supported_none_c_normal_wp04 => |n| full_flush(n, true);
    #[cfg(not(target_os = "macos"))]
    t01_10_format_floor_a07_open_full_flush_unsupported_none_c_normal_wp04 => |n| full_flush(n, false);
}

// ------------------------------------------------------- a10 admission

row! {
    t01_01_replay_a10_append_host_decided_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s0 = store.status().unwrap();
        let p = fx.p(&store);
        let r = p.append(C, t(), Some(x())).unwrap();
        let s1 = store.status().unwrap();
        assert_eq!(deltas(&s0, &s1), ONE_WITH_X, "{n}: one source, two references");
        assert_eq!(r.principal, p.binding().unwrap().principal, "{n}: receipt principal");
        assert_eq!(r.outcome, ReceiptOutcome::Committed, "{n}: outcome");
        assert_eq!(r.subjects, vec![r.source_id.clone()], "{n}: primary subject");
        assert!(r.followups.is_empty(), "{n}: synchronous followups");
        assert!(
            r.intent_digest.len() == 64 && r.intent_digest.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')),
            "{n}: canonical intent digest"
        );
        readback(n, &p, &r);
        let r2 = p.append(C2, t(), Some(x())).unwrap();
        let ids = [&r.source_id.0, &r2.source_id.0];
        assert_ne!(ids[0], ids[1], "{n}: source identity reused");
        for id in ids {
            assert!(is_uuid_v4(id), "{n}: host-allocated UUIDv4 expected, got {id}");
            assert!(
                ![C, C2, s1.domain_id.as_str(), s1.takeover_id.as_str(), r.intent_digest.as_str()].contains(&id.as_str()),
                "{n}: source identity derived from another identifier"
            );
        }
    };
    t01_01_replay_a10_append_untrusted_caller_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s = store.status().unwrap();
        assert_eq!(store.authenticate("not-a-credential").err(), Some(Error::Denied), "{n}: forged credential");
        let q = store.authenticate(&fx.creds.q).unwrap();
        assert_eq!(q.append(C, t(), Some(x())).err(), Some(Error::Denied), "{n}: q append");
        assert_eq!(store.status().unwrap(), s, "{n}: rejected caller left an effect");
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        assert_eq!(deltas(&s, &store.status().unwrap()), ONE_WITH_X, "{n}: authorized resubmission");
        assert_eq!(q.receipt(C).err(), Some(Error::Denied), "{n}: q lookup");
        readback(n, &fx.p(&store), &r);
    };
    t01_01_replay_a10_append_invalid_source_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let (e, es) = Fx::new();
        let foreign = e.p(&es).append(C, t(), None).unwrap().source_id;
        let p = fx.p(&store);
        let r = p.append(C, t(), Some(x())).unwrap();
        let ru = p.append(C_U, u(), None).unwrap();
        assert_ne!(foreign, r.source_id, "{n}: foreign id collides with local source");
        let s0 = store.status().unwrap();
        let tr = trace();
        // 1. Foreign-domain source reference via append_events must be rejected.
        let bad_foreign = Entry {
            dependencies: vec![Span {
                source: foreign,
                rev: 1,
                start: 0,
                end: 16,
            }],
            ..Entry::main("derived from foreign source")
        };
        assert_eq!(
            store.append_events(&fx.creds.p, C2, &[bad_foreign]).err(),
            Some(Error::Denied),
            "{n}: foreign source reference"
        );
        let sites = take(&tr);
        assert!(!committed_any(&sites), "{n}: foreign ref reached commit: {sites:?}");
        assert_eq!(store.status().unwrap(), s0, "{n}: foreign ref left an effect");
        assert_eq!(p.receipt(C2).unwrap(), None, "{n}: C2 consumed by foreign ref");
        // 2. Non-existent source reference must also be rejected with no effect.
        let bad_absent = Entry {
            dependencies: vec![Span {
                source: SourceId("00000000-0000-4000-8000-000000000000".into()),
                rev: 1,
                start: 0,
                end: 16,
            }],
            ..Entry::main("derived from absent source")
        };
        assert_eq!(
            store.append_events(&fx.creds.p, C2, &[bad_absent]).err(),
            Some(Error::Denied),
            "{n}: absent source reference"
        );
        let sites = take(&tr);
        assert!(!committed_any(&sites), "{n}: absent ref reached commit: {sites:?}");
        assert_eq!(store.status().unwrap(), s0, "{n}: absent ref left an effect");
        assert_eq!(p.receipt(C2).unwrap(), None, "{n}: C2 consumed by absent ref");
        assert_eq!(
            p.list(&Filter::default(), 64, None).unwrap().members.len(),
            2,
            "{n}: partial event or association installed"
        );
        readback(n, &p, &r);
        readback_u(n, &p, &ru.source_id);
        // 3. Repair with a valid local source reference under the original key C2.
        let derived_text = "derived from valid source";
        let good_span = Span {
            source: r.source_id.clone(),
            rev: 1,
            start: 0,
            end: 254,
        };
        let good = Entry {
            causes: vec![r.event_seq],
            dependencies: vec![good_span.clone()],
            ..Entry::main(derived_text)
        };
        let r2 = store.append_events(&fx.creds.p, C2, std::slice::from_ref(&good)).unwrap();
        let sites = take(&tr);
        assert_eq!(
            sites.iter().filter(|s| s.as_str() == "before_commit@c2").count(),
            1,
            "{n}: single before_commit expected: {sites:?}"
        );
        assert_eq!(
            sites.iter().filter(|s| s.as_str() == "after_commit_before_receipt@c2").count(),
            1,
            "{n}: single after_commit_before_receipt expected: {sites:?}"
        );
        let s1 = store.status().unwrap();
        assert_eq!(deltas(&s0, &s1), ONE_TEXT, "{n}: repaired append committed once");
        assert_eq!(r2.command_id, C2, "{n}: receipt key");
        assert_eq!(r2.subjects, vec![r2.source_id.clone()], "{n}: receipt subject");
        assert_eq!(p.receipt(C2).unwrap(), Some(r2.clone()), "{n}: C2 receipt lookup");
        // Replay under C2 reuses receipt without new commit.
        assert_eq!(store.append_events(&fx.creds.p, C2, &[good]).unwrap(), r2, "{n}: C2 replay");
        assert!(!committed_any(&take(&tr)), "{n}: replay triggered commit");
        assert_eq!(store.status().unwrap(), s1, "{n}: replay changed Σ");
        // Verify full associations (event, source, digest, length, causes, dependencies).
        let page = p
            .list(&Filter { event: Some(r2.event_seq), ..Filter::default() }, 16, None)
            .unwrap();
        assert_eq!(page.members.len(), 1, "{n}: expected single linked member");
        let m = &page.members[0];
        assert_eq!(
            (&m.source, m.tx_seq, m.event_seq, m.length, m.digest.as_str()),
            (&r2.source_id, r2.tx_seq, r2.event_seq, derived_text.len(), sha(derived_text.as_bytes()).as_str()),
            "{n}: member identity and object digest"
        );
        assert_eq!(m.causes, vec![r.event_seq], "{n}: cause linkage");
        assert_eq!(m.dependencies, vec![good_span.clone()], "{n}: dependency linkage");
        let body = p.read(&r2.source_id, 0, derived_text.len()).unwrap();
        assert!(body.done && body.bytes == derived_text.as_bytes(), "{n}: derived text readback");
        drop(store);
        // Cold reopen preserves full associations and originals.
        let store = fx.open();
        assert_eq!(store.status().unwrap(), s1, "{n}: Σ after cold open");
        let p = fx.p(&store);
        assert_eq!(p.receipt(C2).unwrap(), Some(r2.clone()), "{n}: cold C2 receipt");
        let cold_page = p
            .list(&Filter { event: Some(r2.event_seq), ..Filter::default() }, 16, None)
            .unwrap();
        assert_eq!(cold_page.members.len(), 1, "{n}: cold member count");
        assert_eq!(cold_page.members[0].causes, vec![r.event_seq], "{n}: cold cause linkage");
        assert_eq!(cold_page.members[0].dependencies, vec![good_span], "{n}: cold dep linkage");
        readback(n, &p, &r);
        readback_u(n, &p, &ru.source_id);
    };
    // Remove the just-published attachment object right after CAS publication and
    // parent sync finish (`after_parent_sync`, 2nd hit) and before `commit()`
    // re-reads objects and opens BEGIN IMMEDIATE.
    t01_01_replay_a10_append_missing_object_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let ru = fx.p(&store).append(C_U, u(), None).unwrap();
        let s0 = store.status().unwrap();
        let x_obj = fx.path("objects").join(sha(x()));
        let removed_dst = fx.ws.path().join("removed_x_obj");
        let sites_rc: Trace = Rc::default();
        let sync_hits = Rc::new(Cell::new(0usize));
        let removed = Rc::new(Cell::new(false));
        {
            let sites_obs = sites_rc.clone();
            let hits_obs = sync_hits.clone();
            let rem_obs = removed.clone();
            let src_obs = x_obj.clone();
            let dst_obs = removed_dst.clone();
            probe::observe(move |stage| {
                sites_obs.borrow_mut().push(stage.to_owned());
                if stage == "after_parent_sync" {
                    let k = hits_obs.get() + 1;
                    hits_obs.set(k);
                    if k == 2 && !rem_obs.get() {
                        fs::rename(&src_obs, &dst_obs).expect("remove just-published attachment");
                        rem_obs.set(true);
                    }
                }
            });
            let sites_b = sites_rc.clone();
            probe::on_boundary(move |s, k| sites_b.borrow_mut().push(format!("{s}@{k}")));
            let p = fx.p(&store);
            let res = p.append(C, t(), Some(x()));
            probe::observe(|_| {});
            probe::on_boundary(|_, _| {});
            assert_eq!(res.err(), Some(Error::MissingObject), "{n}: missing object before commit");
            let sites = take(&sites_rc);
            assert!(removed.get(), "{n}: object removal hook did not fire at 2nd after_parent_sync");
            assert!(!x_obj.exists(), "{n}: removed object still exists");
            assert!(!committed_any(&sites), "{n}: missing object reached commit: {sites:?}");
            assert!(
                !sites.iter().any(|s| TX_STAGES.contains(&s.as_str())),
                "{n}: missing object entered install transaction: {sites:?}"
            );
            assert_eq!(store.status().unwrap(), s0, "{n}: missing object left a partial effect");
            assert_eq!(p.receipt(C).unwrap(), None, "{n}: C receipt installed on missing object");
            assert_eq!(
                p.list(&Filter::default(), 64, None).unwrap().members.len(),
                1,
                "{n}: partial event or association visible"
            );
            readback_u(n, &p, &ru.source_id);
        }
        drop(store);
        // Cold reopen: still clean prior state s0, original key C absent.
        let store = fx.open();
        assert_eq!(store.status().unwrap(), s0, "{n}: Σ changed after cold open");
        let p = fx.p(&store);
        assert_eq!(p.receipt(C).unwrap(), None, "{n}: C visible after cold open");
        readback_u(n, &p, &ru.source_id);
        // Recover using the original key C: re-publishes and commits exactly once.
        let tr = trace();
        let r = match p.recover(C, t(), Some(x())).unwrap() {
            Recovery::Reentered(r) => r,
            other => panic!("{n}: expected reentry for C, got {other:?}"),
        };
        let sites = take(&tr);
        assert_eq!(
            sites.iter().filter(|s| s.as_str() == "before_commit@c").count(),
            1,
            "{n}: single before_commit expected: {sites:?}"
        );
        assert_eq!(
            sites.iter().filter(|s| s.as_str() == "after_commit_before_receipt@c").count(),
            1,
            "{n}: single after_commit_before_receipt expected: {sites:?}"
        );
        let s1 = store.status().unwrap();
        assert_eq!(deltas(&s0, &s1), ONE_WITH_X, "{n}: single commit with text + attachment");
        assert_eq!(r.command_id, C, "{n}: receipt key");
        assert_eq!(r.subjects, vec![r.source_id.clone()], "{n}: receipt subject");
        assert_eq!(p.receipt(C).unwrap(), Some(r.clone()), "{n}: C receipt lookup");
        assert!(x_obj.is_file(), "{n}: repaired attachment object missing in CAS");
        assert_eq!(sha_file(&x_obj), sha(x()), "{n}: repaired attachment digest");
        // Trace full associations (event, source, digest, length, text & attachment readback).
        let page = p
            .list(&Filter { event: Some(r.event_seq), ..Filter::default() }, 16, None)
            .unwrap();
        assert_eq!(page.members.len(), 1, "{n}: expected single committed member");
        let m = &page.members[0];
        assert_eq!(
            (&m.source, m.tx_seq, m.event_seq, m.length, m.digest.as_str()),
            (&r.source_id, r.tx_seq, r.event_seq, T_LEN, sha(t().as_bytes()).as_str()),
            "{n}: full member association"
        );
        readback(n, &p, &r);
        readback_u(n, &p, &ru.source_id);
        // Replay under C reuses r without another commit.
        assert_eq!(p.append(C, t(), Some(x())).unwrap(), r, "{n}: replay after recovery");
        assert!(!committed_any(&take(&tr)), "{n}: replay triggered commit");
        assert_eq!(store.status().unwrap(), s1, "{n}: replay changed Σ");
        drop(store);
        reopen_same(n, &fx, &r, &s1);
    };
    t01_01_replay_a10_append_owner_reject_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s = store.status().unwrap();
        let p = fx.p(&store);
        assert_eq!(p.append(C, "", Some(x())).err(), Some(Error::Invalid), "{n}: empty text");
        assert_eq!(p.append("", t(), Some(x())).err(), Some(Error::Invalid), "{n}: empty key");
        assert_eq!(store.status().unwrap(), s, "{n}: rejected group left an effect");
        assert_eq!(p.receipt(C).unwrap(), None, "{n}: key consumed by a rejection");
        let r = p.append(C, t(), Some(x())).unwrap();
        assert_eq!(deltas(&s, &store.status().unwrap()), ONE_WITH_X, "{n}: corrected input");
        readback(n, &p, &r);
    };
    t01_01_replay_a10_append_mixed_id_type_none_c_normal_wp04 => |n| {
        let (fx, store, r, s) = committed();
        let (p, g) = (fx.p(&store), fx.g(&store));
        for other in [&r.command_id, &r.domain_id, &r.takeover_id, &r.intent_digest] {
            let id = SourceId(other.clone());
            assert_eq!(p.read(&id, 0, 16).err(), Some(Error::Denied), "{n}: read by foreign id");
            assert_eq!(p.attachment(&id).err(), Some(Error::Denied), "{n}: attachment by foreign id");
            assert_eq!(g.set_read(&id, false).err(), Some(Error::Denied), "{n}: grant by foreign id");
        }
        assert_eq!(store.status().unwrap(), s, "{n}: foreign ids left an effect");
        readback(n, &p, &r);
    };
    t01_01_replay_a10_append_nonowner_connection_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let g = fx.g(&store);
        let q = store.authenticate(&fx.creds.q).unwrap();
        let w_tok = g.issue_withdrawer().unwrap();
        let w = store.authenticate(&w_tok).unwrap();
        let s = store.status().unwrap();
        assert_eq!(g.append(C, t(), Some(x())).err(), Some(Error::Denied), "{n}: grant admin append");
        assert_eq!(g.recover(C, t(), Some(x())).err(), Some(Error::Denied), "{n}: grant admin recover");
        assert_eq!(q.append(C, t(), Some(x())).err(), Some(Error::Denied), "{n}: guest append");
        assert_eq!(q.recover(C, t(), Some(x())).err(), Some(Error::Denied), "{n}: guest recover");
        assert_eq!(w.append(C, t(), Some(x())).err(), Some(Error::Denied), "{n}: withdrawer append");
        assert_eq!(w.recover(C, t(), Some(x())).err(), Some(Error::Denied), "{n}: withdrawer recover");
        assert_eq!(store.append_events(&fx.creds.g, C, &[Entry::main(u())]).err(), Some(Error::Denied), "{n}: g batch");
        assert_eq!(store.append_events(&fx.creds.q, C, &[Entry::main(u())]).err(), Some(Error::Denied), "{n}: q batch");
        assert_eq!(store.append_events(&w_tok, C, &[Entry::main(u())]).err(), Some(Error::Denied), "{n}: w batch");
        assert_eq!(store.status().unwrap(), s, "{n}: non-owner left an effect");
        let p = fx.p(&store);
        assert_eq!(p.receipt(C).unwrap(), None, "{n}: key taken by non-owner");
        let r = p.append(C, t(), Some(x())).unwrap();
        assert_eq!(deltas(&s, &store.status().unwrap()), ONE_WITH_X, "{n}: owner still succeeds");
        readback(n, &p, &r);
    };
}

// ------------------------------------------------------- a11 binding

/// With c committed under p's binding, a binding with one changed field is
/// Denied for replay and fresh work, without effect. The real binding then
/// returns the original receipt.
fn tampered(n: &str, change: impl FnOnce(&mut Binding, &Binding, &Binding)) {
    let (fx, store) = Fx::new();
    let (e, es) = Fx::new();
    let p = fx.p(&store);
    let b = p.binding().unwrap();
    let r = p.append_bound(&b, C, t(), Some(x())).unwrap();
    let s = store.status().unwrap();
    let qb = store.authenticate(&fx.creds.q).unwrap().binding().unwrap();
    let eb = e.p(&es).binding().unwrap();
    let mut bad = b.clone();
    change(&mut bad, &qb, &eb);
    assert_eq!(
        p.append_bound(&bad, C, t(), Some(x())).err(),
        Some(Error::Denied),
        "{n}: replay"
    );
    assert_eq!(
        p.append_bound(&bad, C2, u(), None).err(),
        Some(Error::Denied),
        "{n}: fresh key"
    );
    assert_eq!(
        store.status().unwrap(),
        s,
        "{n}: tampered binding left an effect"
    );
    assert_eq!(
        p.append_bound(&b, C, t(), Some(x())).unwrap(),
        r,
        "{n}: original receipt"
    );
    assert_eq!(p.receipt(C2).unwrap(), None, "{n}: fresh key installed");
}

row! {
    t01_02_intent_route_target_rev_a11_append_bound_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let p = fx.p(&store);
        let b = p.binding().unwrap();
        let r = p.append_bound(&b, C, t(), Some(x())).unwrap();
        assert_eq!(
            (&r.principal, &r.domain_id, r.restore_epoch, &r.takeover_id),
            (&b.principal, &b.domain_id, b.restore_epoch, &b.takeover_id),
            "{n}: receipt identity"
        );
        drop(p);
        drop(store);
        let store = fx.open();
        let p = fx.p(&store);
        let b2 = p.binding().unwrap();
        assert_eq!((&b2.principal, &b2.domain_id), (&b.principal, &b.domain_id), "{n}: binding after reopen");
        assert_eq!(p.append_bound(&b2, C, t(), Some(x())).unwrap(), r, "{n}: replay after reopen");
        readback(n, &p, &r);
    };
    t01_02_intent_route_target_rev_a11_append_principal_spoof_none_c_normal_wp04 =>
        |n| tampered(n, |b, q, _| b.principal = q.principal.clone());
    t01_02_intent_route_target_rev_a11_append_domain_mismatch_none_c_normal_wp04 =>
        |n| tampered(n, |b, _, e| b.domain_id = e.domain_id.clone());
    t01_02_intent_route_target_rev_a11_append_wrong_epoch_none_c_normal_wp04 =>
        |n| tampered(n, |b, _, _| b.restore_epoch += 1);
    t01_02_intent_route_target_rev_a11_append_wrong_takeover_none_c_normal_wp04 =>
        |n| tampered(n, |b, _, e| b.takeover_id = e.takeover_id.clone());
    // Domain has one owner for append, so verify same-number independence across
    // two authorized withdrawer principals on distinct targets while retaining
    // the owner-only constraint on append.
    t01_02_intent_route_target_rev_a11_append_same_number_other_principal_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let (p, g) = (fx.p(&store), fx.g(&store));
        let r1 = p.append("s1", t(), None).unwrap();
        let r2 = p.append("s2", u(), None).unwrap();
        let w1_tok = g.issue_withdrawer().unwrap();
        let w2_tok = g.issue_withdrawer().unwrap();
        g.set_withdraw(&w1_tok, &r1.source_id, true).unwrap();
        g.set_withdraw(&w2_tok, &r2.source_id, true).unwrap();
        let w1 = store.authenticate(&w1_tok).unwrap();
        let w2 = store.authenticate(&w2_tok).unwrap();
        assert_ne!(w1.binding().unwrap().principal, w2.binding().unwrap().principal, "{n}: distinct principals");
        // Append remains owner-only.
        assert_eq!(w1.append(C, t(), None).err(), Some(Error::Denied), "{n}: withdrawer cannot append");
        // Both principals reuse the same command number C independently.
        let rw1 = w1.withdraw(C, &r1.source_id, 1, "reason-1").unwrap();
        let rw2 = w2.withdraw(C, &r2.source_id, 1, "reason-2").unwrap();
        assert_eq!((rw1.command_id.as_str(), rw2.command_id.as_str()), (C, C), "{n}: same command number");
        assert!(rw1.principal != rw2.principal && rw1.tx_seq != rw2.tx_seq && rw1.source_id != rw2.source_id, "{n}: independent receipts");
        assert_eq!(w1.withdraw_receipt(C).unwrap(), Some(rw1), "{n}: w1 lookup");
        assert_eq!(w2.withdraw_receipt(C).unwrap(), Some(rw2), "{n}: w2 lookup");
        assert_eq!(p.receipt(C).unwrap(), None, "{n}: owner namespace untouched");
        let rp = p.append(C, t(), Some(x())).unwrap();
        assert_eq!(p.receipt(C).unwrap(), Some(rp.clone()), "{n}: owner uses same number C");
        readback(n, &p, &rp);
    };
    t01_02_intent_route_target_rev_a11_append_same_number_other_domain_none_c_normal_wp04 => |n| {
        let (d, ds) = Fx::new();
        let (e, es) = Fx::new();
        let (p, pe) = (d.p(&ds), e.p(&es));
        let (b, be) = (p.binding().unwrap(), pe.binding().unwrap());
        let r = p.append_bound(&b, C, t(), Some(x())).unwrap();
        let s = ds.status().unwrap();
        assert_eq!(pe.append_bound(&b, C, u(), None).err(), Some(Error::Denied), "{n}: d binding in e");
        let re = pe.append_bound(&be, C, u(), None).unwrap();
        assert_eq!(re.command_id, r.command_id, "{n}: same command number");
        assert!(re.domain_id != r.domain_id && re.takeover_id != r.takeover_id, "{n}: receipts not separated");
        assert_eq!(ds.status().unwrap(), s, "{n}: e's write reached d");
        assert_eq!((p.receipt(C).unwrap(), pe.receipt(C).unwrap()), (Some(r.clone()), Some(re.clone())), "{n}");
        readback(n, &p, &r);
        readback_u(n, &pe, &re.source_id);
    };
}

// ------------------------------------------------------- a12 key reuse
// Note: new_key, matching_replay, two_events, current_rev_match live in tests_withdraw.rs.

row! {
    // WP04 has no multi-encoding normalization rule for append; this proves only
    // that identical canonical bytes across append_bound and recover reuse r.
    t01_01_replay_a12_append_canonical_equivalent_none_c_normal_wp04 => |n| {
        let (fx, store, r, s) = committed();
        let p = fx.p(&store);
        let (text, att) = (t().to_owned(), x().to_vec());
        let b = p.binding().unwrap();
        assert_eq!(p.append_bound(&b, C, &text, Some(&att)).unwrap(), r, "{n}: bound replay");
        assert_eq!(p.recover(C, &text, Some(&att)).unwrap(), Recovery::Reused(r), "{n}: recover");
        assert_eq!(store.status().unwrap(), s, "{n}: equivalent replay left an effect");
        emit_fx(n, "scope", json!({ "note": "identical canonical bytes only; no multi-encoding normalization in WP04" }));
    };
}

// ------------------------------------------------- a16 source identity

row! {
    t01_04_tx_cut_a16_append_absent_none_c_normal_wp04 => |n| {
        let (fx, store, r, s) = committed();
        let p = fx.p(&store);
        let r2 = p.append(C2, u(), None).unwrap();
        assert_ne!(r2.source_id, r.source_id, "{n}: identity not fresh");
        assert_eq!(deltas(&s, &store.status().unwrap()), ONE_TEXT, "{n}");
        readback_u(n, &p, &r2.source_id);
    };
    t01_04_tx_cut_a16_append_already_available_none_c_normal_wp04 => |n| {
        let (fx, store, r, s) = committed();
        let tr = trace();
        let res = {
            let p = fx.p(&store);
            probe::next_source(&r.source_id);
            p.append(C2, u(), None)
        };
        let sites = take(&tr);
        assert_eq!(res.err(), Some(Error::Conflict), "{n}: collision must return Conflict");
        assert!(sites.iter().any(|st| st == "after_row") && !committed_any(&sites), "{n}: {sites:?}");
        assert_eq!(store.status().unwrap(), s, "{n}: refused collision left an effect");
        emit_fx(n, "collision", json!({ "target": "available", "sites": sites }));
        drop(store);
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.receipt(C).unwrap(), Some(r.clone()), "{n}: collided receipt");
        assert_eq!(p.receipt(C2).unwrap(), None, "{n}: failed key must stay absent");
        readback(n, &p, &r);
        let r2 = match p.recover(C2, u(), None).unwrap() {
            Recovery::Reentered(r2) => r2,
            other => panic!("{n}: expected reentry, got {other:?}"),
        };
        assert_ne!(r2.source_id, r.source_id, "{n}: available identity reused");
        assert_eq!(deltas(&s, &store.status().unwrap()), ONE_TEXT, "{n}");
        readback_u(n, &p, &r2.source_id);
    };
    t01_04_tx_cut_a16_append_already_withdrawn_none_c_normal_wp04 => |n| {
        let (fx, store, r, _) = committed();
        let g = fx.g(&store);
        let w_tok = g.issue_withdrawer().unwrap();
        g.set_withdraw(&w_tok, &r.source_id, true).unwrap();
        let w = store.authenticate(&w_tok).unwrap();
        assert_eq!(w.withdrawal_revision(&r.source_id).unwrap(), 1, "{n}: initial rev");
        w.withdraw("w_a16", &r.source_id, 1, "withdrawn before collision").unwrap();
        assert_eq!(w.withdrawal_revision(&r.source_id).unwrap(), 2, "{n}: terminal rev");
        let s0 = store.status().unwrap();
        let tr = trace();
        let p = fx.p(&store);
        probe::next_source(&r.source_id);
        assert_eq!(p.append(C2, t(), Some(x())).err(), Some(Error::Conflict), "{n}: single append collision");
        let sites = take(&tr);
        assert!(sites.iter().any(|st| st == "after_row") && !committed_any(&sites), "{n}: {sites:?}");
        assert_eq!(store.status().unwrap(), s0, "{n}: single collision left an effect");
        assert_eq!(p.receipt(C2).unwrap(), None, "{n}: C2 absent after collision");
        // Batch append collision also returns Conflict and rolls back whole group.
        probe::next_source(&r.source_id);
        assert_eq!(
            store.append_events(&fx.creds.p, "c_batch", &[Entry::main(u())]).err(),
            Some(Error::Conflict),
            "{n}: batch collision"
        );
        assert_eq!(store.status().unwrap(), s0, "{n}: batch collision left an effect");
        assert_eq!(p.receipt("c_batch").unwrap(), None, "{n}: batch key absent");
        // Next submission with fresh identity succeeds; withdrawn source stays terminal.
        let r2 = p.append(C2, t(), Some(x())).unwrap();
        assert_ne!(r2.source_id, r.source_id, "{n}: withdrawn identity reused");
        assert_eq!(deltas(&s0, &store.status().unwrap()), ONE_WITH_X, "{n}: one clean install");
        readback(n, &p, &r2);
        assert_eq!(p.receipt(C).err(), Some(Error::Withdrawn), "{n}: original stays withdrawn");
        assert_eq!(p.read(&r.source_id, 0, 16).err(), Some(Error::Denied), "{n}: withdrawn unreadable");
        emit_fx(n, "collision", json!({ "target": "withdrawn", "sites": sites }));
    };
    t01_04_tx_cut_a16_append_same_bytes_new_source_none_c_normal_wp04 => |n| {
        let (fx, store, r, s) = committed();
        let (p, g) = (fx.p(&store), fx.g(&store));
        let r2 = p.append(C2, t(), Some(x())).unwrap();
        assert_ne!(r2.source_id, r.source_id, "{n}: shared identity");
        assert_eq!(deltas(&s, &store.status().unwrap()), ONE_WITH_X, "{n}: separate history");
        g.set_read(&r2.source_id, false).unwrap();
        assert_eq!(p.read(&r2.source_id, 0, 16).err(), Some(Error::Denied), "{n}: separate grant");
        readback(n, &p, &r);
    };
}

// ----------------------------------------- a18 / a19 transaction cuts

fn counters_of(s: &Status) -> (u64, u64, u64, u64, u64, u64) {
    (
        s.tx_head,
        s.event_head,
        s.events,
        s.receipts,
        s.sources,
        s.references,
    )
}

fn read_snapshot(dir: &Path) -> Status {
    let d = dir.to_path_buf();
    std::thread::spawn(move || Store::snapshot(&d))
        .join()
        .expect("snapshot thread")
        .expect("Store::snapshot")
}

/// u is preloaded. The append of (c, T, X) fails at `stage` with `want`,
/// never reaching COMMIT, while an independent reader snapshot taken at
/// `stage` sees only prior state `s0`. The connection accepts nothing more.
/// Cold open shows `s0`; c is absent, u still reads, and the original key
/// then completes once.
fn tx_fault(n: &str, stage: &'static str, want: Error) {
    let (fx, store) = Fx::new();
    let ru = fx.p(&store).append(C_U, u(), None).unwrap();
    let s0 = store.status().unwrap();
    let sites_rc: Trace = Rc::default();
    let checked = Rc::new(Cell::new(false));
    {
        let sites_obs = sites_rc.clone();
        let checked_obs = checked.clone();
        let dir_obs = fx.dir.clone();
        let s0_obs = s0.clone();
        let n_obs = n.to_owned();
        probe::observe(move |s| {
            sites_obs.borrow_mut().push(s.to_owned());
            if s == stage && !checked_obs.get() {
                let snap = read_snapshot(&dir_obs);
                assert_eq!(
                    counters_of(&snap),
                    counters_of(&s0_obs),
                    "{n_obs}: independent snapshot saw uncommitted write at {stage}"
                );
                checked_obs.set(true);
            }
        });
        let sites_b = sites_rc.clone();
        probe::on_boundary(move |s, k| sites_b.borrow_mut().push(format!("{s}@{k}")));
        let p = fx.p(&store);
        probe::fail_next(stage);
        assert_eq!(
            p.append(C, t(), Some(x())).err(),
            Some(want),
            "{n}: injected {stage}"
        );
        probe::observe(|_| {});
        probe::on_boundary(|_, _| {});
        let sites = take(&sites_rc);
        assert!(
            checked.get(),
            "{n}: independent snapshot did not run at {stage}"
        );
        assert!(
            sites.iter().any(|s| s == stage),
            "{n}: {stage} not reached: {sites:?}"
        );
        assert!(!committed_any(&sites), "{n}: reached commit: {sites:?}");
        emit_fx(
            n,
            "fx08",
            json!({ "cut": stage, "outcome": "rollback", "sites": sites }),
        );
        assert!(
            p.append(C, t(), Some(x())).is_err(),
            "{n}: retired connection accepted"
        );
        assert!(
            p.append(C2, u(), None).is_err(),
            "{n}: retired connection accepted new work"
        );
    }
    drop(store);
    let store = fx.open();
    assert_eq!(
        store.status().unwrap(),
        s0,
        "{n}: partial transaction visible"
    );
    let p = fx.p(&store);
    assert_eq!(p.receipt(C).unwrap(), None, "{n}: c visible after rollback");
    readback_u(n, &p, &ru.source_id);
    let r = match p.recover(C, t(), Some(x())).unwrap() {
        Recovery::Reentered(r) => r,
        other => panic!("{n}: expected reentry, got {other:?}"),
    };
    let s1 = store.status().unwrap();
    assert_eq!(deltas(&s0, &s1), ONE_WITH_X, "{n}: one completion");
    assert_eq!(
        (r.tx_seq, r.event_seq),
        (s1.tx_head, s1.event_head),
        "{n}: heads at last event"
    );
    emit_fx(
        n,
        "fx09",
        json!({ "cut": stage, "lookup": "absent", "action": "reenter", "receipt_tx": r.tx_seq }),
    );
    readback(n, &p, &r);
}

/// Real child SIGKILL at `cut` (`after_event` or `after_publish`): while the
/// child is parked holding `d`, an independent reader snapshot sees only `s0`,
/// `d` refuses a second writer with `Busy`, and an independent healthy domain
/// `e` writes and reads back. After kill and cold open, no commit or orphan
/// authority is visible, recovery with the original key completes once, and an
/// additional fresh command commits and reads back.
fn rollback_kill(n: &str, cut: &str) {
    let (fx, store) = Fx::new();
    let ru = fx.p(&store).append(C_U, u(), None).unwrap();
    let s0 = store.status().unwrap();
    drop(store);
    let (e, es) = Fx::new();
    let e_s0 = es.status().unwrap();
    kill_at(n, &fx.dir, cut, || {
        let snap = read_snapshot(&fx.dir);
        assert_eq!(
            counters_of(&snap),
            counters_of(&s0),
            "{n}: snapshot while child parked at {cut} saw uncommitted state"
        );
        assert_eq!(
            Store::open(&fx.dir).err(),
            Some(Error::Busy),
            "{n}: child must exclusively hold d while parked at {cut}"
        );
        let pe = e.p(&es);
        let re = pe.append(C, u(), None).unwrap();
        assert_eq!(
            deltas(&e_s0, &es.status().unwrap()),
            ONE_TEXT,
            "{n}: independent domain e must progress while child parked at {cut}"
        );
        readback_u(n, &pe, &re.source_id);
    });
    let store = fx.open();
    assert_eq!(
        store.status().unwrap(),
        s0,
        "{n}: state changed after SIGKILL at {cut}"
    );
    let p = fx.p(&store);
    assert_eq!(
        p.receipt(C).unwrap(),
        None,
        "{n}: c visible after SIGKILL at {cut}"
    );
    readback_u(n, &p, &ru.source_id);
    let r = match p.recover(C, t(), Some(x())).unwrap() {
        Recovery::Reentered(r) => r,
        other => panic!("{n}: expected reentry after SIGKILL at {cut}, got {other:?}"),
    };
    let s1 = store.status().unwrap();
    assert_eq!(
        deltas(&s0, &s1),
        ONE_WITH_X,
        "{n}: single recovery after SIGKILL at {cut}"
    );
    assert_eq!(
        (r.tx_seq, r.event_seq),
        (s1.tx_head, s1.event_head),
        "{n}: heads after SIGKILL"
    );
    readback(n, &p, &r);
    let next_text = format!("post-rollback-recovery-{cut}");
    let r_next = p.append(C2, &next_text, None).unwrap();
    let s2 = store.status().unwrap();
    assert_eq!(
        deltas(&s1, &s2),
        ONE_TEXT,
        "{n}: fresh command after recovery at {cut}"
    );
    assert_eq!(
        (r_next.tx_seq, r_next.event_seq),
        (s2.tx_head, s2.event_head),
        "{n}: heads after fresh command at {cut}"
    );
    assert_eq!(
        p.receipt(C2).unwrap(),
        Some(r_next.clone()),
        "{n}: fresh receipt after recovery at {cut}"
    );
    let next_body = p.read(&r_next.source_id, 0, next_text.len()).unwrap();
    assert!(
        next_body.done && next_body.bytes == next_text.as_bytes(),
        "{n}: fresh payload readback after recovery at {cut}"
    );
    emit_fx(
        n,
        "rollback_kill_recovery",
        json!({
            "cut": cut,
            "d_exclusive_during_cut": "Busy",
            "independent_e_during_cut": true,
            "recovered_tx": r.tx_seq,
            "fresh_key": C2,
            "fresh_tx": r_next.tx_seq,
            "fresh_readback": true
        }),
    );
}

row! {
    t01_04_tx_cut_a18_commit_complete_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s0 = store.status().unwrap();
        let sites_rc: Trace = Rc::default();
        let checked = Rc::new(Cell::new(false));
        let sites_obs = sites_rc.clone();
        probe::observe(move |s| sites_obs.borrow_mut().push(s.to_owned()));
        let sites_b = sites_rc.clone();
        let checked_b = checked.clone();
        let dir_b = fx.dir.clone();
        let s0_b = s0.clone();
        let n_b = n.to_owned();
        probe::on_boundary(move |s, k| {
            sites_b.borrow_mut().push(format!("{s}@{k}"));
            if s == BEFORE && !checked_b.get() {
                let snap = read_snapshot(&dir_b);
                assert_eq!(
                    counters_of(&snap),
                    counters_of(&s0_b),
                    "{n_b}: snapshot before_commit saw uncommitted write"
                );
                checked_b.set(true);
            }
        });
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        probe::observe(|_| {});
        probe::on_boundary(|_, _| {});
        let sites = take(&sites_rc);
        assert!(checked.get(), "{n}: before_commit snapshot did not run");
        let commit = pos(n, &sites, "before_commit@c");
        for st in TX_STAGES {
            assert!(pos(n, &sites, st) < commit, "{n}: {st} after COMMIT: {sites:?}");
        }
        assert!(commit < pos(n, &sites, "after_commit_before_receipt@c"), "{n}: {sites:?}");
        let s1 = store.status().unwrap();
        assert_eq!(deltas(&s0, &s1), ONE_WITH_X, "{n}");
        assert_eq!((r.tx_seq, r.event_seq), (s1.tx_head, s1.event_head), "{n}: heads at last event");
    };
    t01_04_tx_cut_a18_commit_rollback_after_row_c_normal_wp04 =>
        |n| tx_fault(n, "after_row", Error::Storage);
    t01_04_tx_cut_a18_commit_rollback_after_business_key_c_normal_wp04 =>
        |n| tx_fault(n, "after_business_key", Error::Storage);
    t01_04_tx_cut_a18_commit_rollback_after_event_c_normal_wp04 => |n| {
        tx_fault(n, "after_event", Error::Storage);
        rollback_kill(n, "after_event");
    };
    t01_04_tx_cut_a18_commit_rollback_after_edge_c_normal_wp04 =>
        |n| tx_fault(n, "after_edge", Error::Storage);
    t01_04_tx_cut_a18_commit_rollback_after_receipt_write_c_normal_wp04 =>
        |n| tx_fault(n, "after_receipt_write", Error::Storage);

    t01_04_tx_cut_a19_commit_writable_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s0 = store.status().unwrap();
        let p = fx.p(&store);
        let r = p.append(C, t(), Some(x())).unwrap();
        p.append(C_U, u(), None).unwrap();
        assert_eq!(deltas(&s0, &store.status().unwrap()), [2, 2, 2, 2, 2, 3], "{n}: acceptance continues");
        readback(n, &p, &r);
    };
    // Direct Store::append verifies rollback, connection retirement, recovery,
    // and the single-transition independent stderr retirement alert in a child
    // process (without Queue).
    t01_04_tx_cut_a19_commit_db_write_failed_none_c_normal_wp04 => |n| {
        tx_fault(n, "db_write_failed", Error::Storage);
        direct_retire_stderr(n, "db_write_failed");
    };
    t01_04_tx_cut_a19_commit_log_append_failed_none_c_normal_wp04 => |n| {
        tx_fault(n, "log_append_failed", Error::Storage);
        direct_retire_stderr(n, "log_append_failed");
    };
    // Publication, including every sync, completes before the earliest in-tx
    // probe (`db_write_failed`, prior to first row write `after_row`). During
    // delayed publication (at `before_publish` and `after_publish`), an
    // independent snapshot completes without waiting and sees only s0, and a
    // real SIGKILL at `after_publish` leaves no authority for orphan objects.
    // Note: sqlite::Local::commit has no dedicated `after_begin` probe between
    // BEGIN IMMEDIATE and `db_write_failed`; that gap is recorded explicitly.
    t01_04_tx_cut_a19_commit_delayed_object_publish_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s0 = store.status().unwrap();
        let sites_rc: Trace = Rc::default();
        let pre_pub_hits = Rc::new(Cell::new(0usize));
        let pub_hits = Rc::new(Cell::new(0usize));
        let checked_delay = Rc::new(Cell::new(false));
        let checked_after = Rc::new(Cell::new(false));
        let sites_obs = sites_rc.clone();
        let pre_obs = pre_pub_hits.clone();
        let hits_obs = pub_hits.clone();
        let delay_obs = checked_delay.clone();
        let after_obs = checked_after.clone();
        let dir_obs = fx.dir.clone();
        let s0_obs = s0.clone();
        let n_obs = n.to_owned();
        probe::observe(move |s| {
            sites_obs.borrow_mut().push(s.to_owned());
            if s == "before_publish" {
                let k = pre_obs.get() + 1;
                pre_obs.set(k);
                if k == 2 {
                    // Delay publication while an independent reader completes cleanly.
                    let snap = read_snapshot(&dir_obs);
                    assert_eq!(
                        counters_of(&snap),
                        counters_of(&s0_obs),
                        "{n_obs}: snapshot during delayed object publish saw uncommitted state"
                    );
                    delay_obs.set(true);
                }
            } else if s == "after_publish" {
                let k = hits_obs.get() + 1;
                hits_obs.set(k);
                if k == 2 {
                    let snap = read_snapshot(&dir_obs);
                    assert_eq!(
                        counters_of(&snap),
                        counters_of(&s0_obs),
                        "{n_obs}: snapshot after object publish saw uncommitted state"
                    );
                    after_obs.set(true);
                }
            }
        });
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        probe::observe(|_| {});
        let sites = take(&sites_rc);
        assert!(checked_delay.get(), "{n}: snapshot during delayed 2nd before_publish did not run");
        assert!(checked_after.get(), "{n}: snapshot after 2nd after_publish did not run");
        let first_tx = pos(n, &sites, "db_write_failed");
        let first_row = pos(n, &sites, "after_row");
        assert!(first_tx < first_row, "{n}: db_write_failed must precede after_row: {sites:?}");
        assert_eq!(sites.iter().filter(|s| *s == "after_publish").count(), 2, "{n}: {sites:?}");
        assert_eq!(sites.iter().filter(|s| *s == "after_parent_sync").count(), 2, "{n}: {sites:?}");
        for st in PUBLISH_STAGES {
            let last = sites
                .iter()
                .rposition(|s| s == st)
                .unwrap_or_else(|| panic!("{n}: {st} not reached in {sites:?}"));
            assert!(last < first_tx, "{n}: last {st} did not precede earliest in-tx probe: {sites:?}");
        }
        let inside: Vec<&String> = sites[first_tx..]
            .iter()
            .filter(|s| PUBLISH_STAGES.contains(&s.as_str()))
            .collect();
        assert!(inside.is_empty(), "{n}: publication inside the transaction: {sites:?}");
        emit_fx(
            n,
            "probe_gap",
            json!({
                "earliest_in_tx_probe": "db_write_failed",
                "missing_probe": "after_begin",
                "note": "sqlite::Local::commit opens BEGIN IMMEDIATE before lookup/authorize_append/db_write_failed without a dedicated after_begin probe"
            }),
        );
        readback(n, &fx.p(&store), &r);
        drop(store);
        rollback_kill(n, "after_publish");
    };
    // A delayed read-only snapshot held open at `snapshot_read` sees consistent
    // pre-commit state `s0` without blocking the writer's full commit. Proves
    // write completion strictly precedes reader release (timeout is a failure).
    t01_04_tx_cut_a19_commit_delayed_reader_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let ru = fx.p(&store).append(C_U, u(), None).unwrap();
        let s0 = store.status().unwrap();
        let deadline = Duration::from_secs(10).min(cutoff());
        let (entered_tx, entered_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel::<u64>();
        let reader_released = Arc::new(AtomicBool::new(false));
        let released_flag = Arc::clone(&reader_released);
        let reader_dir = fx.dir.clone();
        let reader = std::thread::spawn(move || {
            let sent = Cell::new(false);
            type WaitOut = Option<(Result<u64, mpsc::RecvTimeoutError>, Instant)>;
            let wait_out: Rc<Cell<WaitOut>> = Rc::new(Cell::new(None));
            let wait_obs = Rc::clone(&wait_out);
            probe::observe(move |stage| {
                if stage == "snapshot_read" && !sent.get() {
                    sent.set(true);
                    let _ = entered_tx.send(());
                    let got = release_rx.recv_timeout(deadline);
                    let released_at = Instant::now();
                    released_flag.store(true, Ordering::SeqCst);
                    wait_obs.set(Some((got, released_at)));
                }
            });
            let res = Store::snapshot(&reader_dir);
            probe::observe(|_| {});
            (res, wait_out.get())
        });
        entered_rx
            .recv_timeout(deadline)
            .expect("reader did not reach snapshot_read before deadline");
        let p = fx.p(&store);
        let r = p.append(C, t(), Some(x())).unwrap();
        let s1 = store.status().unwrap();
        let commit_done_at = Instant::now();
        assert_eq!(deltas(&s0, &s1), ONE_WITH_X, "{n}: writer blocked by delayed reader");
        assert!(
            !reader_released.load(Ordering::SeqCst),
            "{n}: reader released itself before writer finished commit"
        );
        release_tx
            .send(r.tx_seq)
            .expect("reader exited before parent release signal");
        let (snap_res, wait_out) = reader.join().expect("reader thread");
        let (wait_res, reader_released_at) =
            wait_out.expect("reader did not execute snapshot_read wait");
        assert_eq!(
            wait_res,
            Ok(r.tx_seq),
            "{n}: reader wait timed out or disconnected instead of receiving parent release"
        );
        assert!(
            commit_done_at <= reader_released_at,
            "{n}: write completion did not precede reader release"
        );
        let snap_before = snap_res.expect("reader snapshot");
        assert_eq!(
            counters_of(&snap_before),
            counters_of(&s0),
            "{n}: delayed reader saw post-commit state"
        );
        let snap_after = read_snapshot(&fx.dir);
        assert_eq!(
            counters_of(&snap_after),
            counters_of(&s1),
            "{n}: fresh snapshot after release missed commit"
        );
        readback(n, &p, &r);
        readback_u(n, &p, &ru.source_id);
    };
}

// ------------------------------------------------- a20 unresolved outcome

row! {
    // Actual commit, then the database is unavailable for the first reopen.
    t01_05_commit_unknown_a20_receipt_lookup_unavailable_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s0 = store.status().unwrap();
        drop(store);
        let (e, es) = Fx::new();
        kill_at(n, &fx.dir, AFTER, || {});
        let offline = fx.ws.path().join("offline");
        fs::create_dir(&offline).unwrap();
        let moved: Vec<&str> = [DB, "core.sqlite3-wal", "core.sqlite3-shm"]
            .into_iter()
            .filter(|f| fx.path(f).exists())
            .collect();
        assert!(moved.contains(&DB), "{n}: database missing before the fault");
        for f in &moved {
            fs::rename(fx.path(f), offline.join(f)).unwrap();
        }
        let first = Store::open(&fx.dir).err();
        assert!(matches!(first, Some(Error::Storage | Error::Domain)), "{n}: reopen gave {first:?}");
        assert!(!fx.path(DB).exists(), "{n}: unavailable database recreated");
        emit_fx(n, "fx07", json!({ "L": 0, "C": "–", "E": "–", "first": format!("{first:?}") }));
        // Domain-wide failure: an independent healthy domain still writes and reads.
        let pe = e.p(&es);
        let re = pe.append(C, u(), None).unwrap();
        readback_u(n, &pe, &re.source_id);
        for f in &moved {
            fs::rename(offline.join(f), fx.path(f)).unwrap();
        }
        let store = fx.open();
        let s1 = store.status().unwrap();
        assert_eq!(deltas(&s0, &s1), ONE_WITH_X, "{n}: the commit survived");
        let tr = trace();
        let p = fx.p(&store);
        let r = match p.recover(C, t(), Some(x())).unwrap() {
            Recovery::Reused(r) => r,
            other => panic!("{n}: expected reuse, got {other:?}"),
        };
        let sites = take(&tr);
        assert!(!sites.iter().any(|s| s == "reenter"), "{n}: reentered: {sites:?}");
        emit_fx(n, "fx07", json!({ "L": 1, "C": 1, "E": "–", "order": sites }));
        assert_eq!(store.status().unwrap(), s1, "{n}: reuse left an effect");
        readback(n, &p, &r);
    };

    // An empty in-memory queue after Unknown is not proof. The durable
    // `reconcile` hold survives cold open and blocks new work, backup, and
    // collection (Busy while live, Unknown when dropped) until `recover`
    // proves the outcome; `receipt` does not clear the hold, while emergency
    // revocation remains permitted.
    t01_05_commit_unknown_a20_receipt_empty_queue_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let ru = fx.p(&store).append(C_U, u(), None).unwrap();
        let s0 = store.status().unwrap();
        let tr = trace();
        {
            let p = fx.p(&store);
            probe::fail_next("commit_failed");
            assert_eq!(p.append(C, t(), Some(x())).err(), Some(Error::Unknown), "{n}: commit outcome");
            let sites = take(&tr);
            assert!(sites.iter().any(|s| s == "commit_failed"), "{n}: {sites:?}");
            assert!(fx.path("reconcile").exists(), "{n}: durable reconcile hold missing");
            assert_eq!(Store::collect(&fx.dir, Duration::ZERO).err(), Some(Error::Busy), "{n}: collect while live");
            assert_eq!(store.backup(&fx.ws.path().join("bk_live_pending")).err(), Some(Error::Unknown), "{n}: backup while pending");
            let again = p.recover(C, t(), Some(x()));
            assert!(
                !matches!(again, Ok(Recovery::Reused(_) | Recovery::Reentered(_))),
                "{n}: resolved on the uncertain connection: {again:?}"
            );
            assert!(p.append(C, t(), Some(x())).is_err(), "{n}: resent on the uncertain connection");
        }
        drop(store);
        assert!(fx.path("reconcile").exists(), "{n}: reconcile hold vanished on drop");
        assert_eq!(Store::collect(&fx.dir, Duration::ZERO).err(), Some(Error::Unknown), "{n}: collect while closed+pending");
        let store = fx.open();
        assert_eq!(store.status().unwrap(), s0, "{n}: Σ on cold open");
        assert!(fx.path("reconcile").exists(), "{n}: reconcile hold cleared by cold open");
        let (p, g) = (fx.p(&store), fx.g(&store));
        // Plain receipt lookup does not release the reconcile hold.
        assert_eq!(p.receipt(C).unwrap(), None, "{n}: plain lookup");
        assert!(fx.path("reconcile").exists(), "{n}: receipt lookup cleared reconcile hold");
        assert_eq!(p.append(C2, u(), None).err(), Some(Error::Unknown), "{n}: new work after plain receipt");
        probe::drop_next_lookup();
        assert_eq!(p.recover(C, t(), Some(x())).unwrap(), Recovery::Unknown, "{n}: lost lookup");
        emit_fx(n, "fx07", json!({ "L": 0, "C": "–", "E": "–", "order": take(&tr) }));
        assert_eq!(p.append(C2, u(), None).err(), Some(Error::Unknown), "{n}: new work while pending");
        assert_eq!(p.recover(C2, u(), None).err(), Some(Error::Unknown), "{n}: alternate key while pending");
        assert_eq!(store.backup(&fx.ws.path().join("bk_reopen_pending")).err(), Some(Error::Unknown), "{n}: backup after reopen pending");
        assert_eq!(g.set_read(&ru.source_id, true).err(), Some(Error::Unknown), "{n}: grant restore while pending");
        let rev = g.set_read(&ru.source_id, false).unwrap_or_else(|e| panic!("{n}: emergency revoke {e:?}"));
        let s1 = store.status().unwrap();
        assert!(s1.grant_revision == rev && rev > s0.grant_revision, "{n}: revocation revision");
        assert_eq!(Status { grant_revision: s0.grant_revision, ..s1.clone() }, s0, "{n}: pending effect");
        let r = match p.recover(C, t(), Some(x())).unwrap() {
            Recovery::Reentered(r) => r,
            other => panic!("{n}: expected reentry, got {other:?}"),
        };
        let sites = take(&tr);
        emit_fx(n, "fx07", json!({ "L": 1, "C": 0, "E": "–", "order": sites }));
        assert!(!fx.path("reconcile").exists(), "{n}: reconcile hold not cleared after recover");
        assert_eq!(deltas(&s1, &store.status().unwrap()), ONE_WITH_X, "{n}: exactly one reentry");
        g.set_read(&ru.source_id, true).unwrap();
        assert!(store.backup(&fx.ws.path().join("bk_after_recover")).is_ok(), "{n}: backup after hold cleared");
        readback(n, &p, &r);
        readback_u(n, &p, &ru.source_id);
    };
}

// ------------------------------------------------------ a21 FX-03

/// The child enables the FX-03 fixture (Isolation + Speak/Observe grants),
/// submits c, and is SIGKILLed at `cut`. On cold open, neither isolation nor
/// grants carry over across boots; the new process re-configures isolation,
/// re-authenticates, issues separated Speak/Observe grants, resolves c via
/// `fixture_receipt`, checks replay/conflict, inspects `store.evidence`
/// (including unconfirmed prior-boot gap signaling), and retracts grants.
fn disconnect(n: &str, cut: &str, changed: bool) {
    let (fx, store) = Fx::new();
    let s0 = store.status().unwrap();
    drop(store);
    let w = kill_at_mode(n, &fx.dir, cut, true, || {});
    assert_eq!(
        (w["stage"].as_str(), w["key"].as_str()),
        (Some(cut), Some(C)),
        "{n}: boundary witness"
    );
    let store = fx.open();
    assert!(
        !store.trace().ready().fixture,
        "{n}: fixture isolation must not inherit across boot"
    );
    store
        .trace()
        .configure(Some(iso(2)))
        .expect("parent fixture configure");
    assert!(
        store.trace().ready().fixture,
        "{n}: parent fixture not enabled"
    );
    let s1 = store.status().unwrap();
    let tr = trace();
    let obs = fx.p(&store);
    let bp = obs.binding().unwrap();
    let speak = store
        .trace()
        .grant(&bp.principal, "sess-2", "main", Capability::Speak)
        .unwrap();
    let view = store
        .trace()
        .grant(&bp.principal, "sess-2", "main", Capability::Observe)
        .unwrap();
    assert_eq!(
        obs.fixture_receipt(&view, C).err(),
        Some(Error::Denied),
        "{n}: Observe cannot call fixture_receipt"
    );
    assert_eq!(
        store.evidence(&speak, "", None, 16).err(),
        Some(Error::Denied),
        "{n}: Speak cannot call evidence"
    );
    let (r, lookup) = match (cut, obs.fixture_receipt(&speak, C).unwrap()) {
        (BEFORE, None) => {
            assert_eq!(s1, s0, "{n}: rollback not confirmed");
            match obs.recover(C, t(), Some(x())).unwrap() {
                Recovery::Reentered(r) => (r, "absent"),
                other => panic!("{n}: expected reentry, got {other:?}"),
            }
        }
        (AFTER, Some(r)) => {
            assert_eq!(deltas(&s0, &s1), ONE_WITH_X, "{n}");
            (r, "committed")
        }
        (_, hit) => panic!("{n}: lookup after {cut} gave {hit:?}"),
    };
    let s2 = store.status().unwrap();
    assert_eq!(
        deltas(&s0, &s2),
        ONE_WITH_X,
        "{n}: one acceptance, one event"
    );
    let replay = if changed {
        obs.append(C, &t_prime(), Some(x()))
    } else {
        obs.append(C, t(), Some(x()))
    };
    match (changed, replay) {
        (true, Err(Error::Conflict)) => {}
        (false, Ok(again)) => assert_eq!(again, r, "{n}: replay receipt"),
        (_, other) => panic!("{n}: replay gave {other:?}"),
    }
    assert_eq!(store.status().unwrap(), s2, "{n}: replay left an effect");
    readback(n, &obs, &r);
    let page = store
        .evidence(&view, "", None, 64)
        .unwrap_or_else(|e| panic!("{n}: evidence {e:?}"));
    assert!(!page.rows.is_empty(), "{n}: empty evidence page");
    assert!(
        page.rows.iter().any(|row| row.operation == "receipt"),
        "{n}: receipt evidence missing"
    );
    if !changed {
        assert!(
            page.rows.iter().any(|row| row.operation == "append"),
            "{n}: append evidence missing"
        );
    }
    if store.trace().status().previous_unconfirmed {
        assert!(
            page.gap
                && matches!(
                    page.coverage,
                    CoverageState::Lost | CoverageState::Restricted
                ),
            "{n}: unconfirmed prior boot must surface gap: {:?}",
            page.coverage
        );
    }
    store.trace().retract(&speak);
    store.trace().retract(&view);
    assert!(
        !store.trace().permits(&speak, Capability::Speak),
        "{n}: speak still permitted"
    );
    assert!(
        !store.trace().permits(&view, Capability::Observe),
        "{n}: observe still permitted"
    );
    assert_eq!(
        obs.fixture_receipt(&speak, C).err(),
        Some(Error::Denied),
        "{n}: retracted speak accepted"
    );
    assert_eq!(
        store.evidence(&view, "", None, 16).err(),
        Some(Error::Denied),
        "{n}: retracted observe accepted"
    );
    emit_fx(
        n,
        "fx08",
        json!({ "cut": cut, "lookup": lookup, "coverage": page.coverage }),
    );
    emit_fx(
        n,
        "fx09",
        json!({
            "attempt": w, "cut": cut, "lookup": lookup, "receipt_tx": r.tx_seq,
            "replay": if changed { "conflict" } else { "reuse" }, "sites": take(&tr),
        }),
    );
}

row! {
    fx_03_disconnect_key_a21_receipt_same_before_commit_c_fixture_wp04 => |n| disconnect(n, BEFORE, false);
    fx_03_disconnect_key_a21_receipt_same_after_commit_before_receipt_c_fixture_wp04 =>
        |n| disconnect(n, AFTER, false);
    fx_03_disconnect_key_a21_receipt_changed_before_commit_c_fixture_wp04 => |n| disconnect(n, BEFORE, true);
    fx_03_disconnect_key_a21_receipt_changed_after_commit_before_receipt_c_fixture_wp04 =>
        |n| disconnect(n, AFTER, true);
}

// ----------------------------------------------- #12 stderr child tests

const ENV_STDERR_CHILD: &str = "WP04_STDERR_CHILD";
const ENV_STDERR_MODE: &str = "WP04_STDERR_MODE";
const ENV_STDERR_STAGE: &str = "WP04_STDERR_STAGE";
const ENV_STDERR_DIR: &str = "WP04_STDERR_DIR";
const ENV_STDERR_OTHER_DIR: &str = "WP04_STDERR_OTHER_DIR";
const ENV_STDERR_NONCE: &str = "WP04_STDERR_NONCE";
const STDERR_IPC: &str = "WP04-STDERR-IPC ";
const RETIRE_ALERT_LINE: &str = "storage: connection retired; check original key on reopen";

const STDERR_HEALTHY_KEY: &str = "k_stderr_healthy_canary";
const STDERR_HEALTHY_TEXT: &str = "healthy-canary-payload-991";
const STDERR_FAULT_KEY: &str = "k_stderr_fault_canary";
const STDERR_FAULT_TEXT: &str = "secret-fault-text-canary-773";
const STDERR_FAULT_ATT: &[u8] = b"secret-att-canary-884";
const STDERR_NEXT_KEY: &str = "k_stderr_next_rejected_canary";
const STDERR_OTHER_KEY: &str = "k_stderr_other_ok_canary";

fn next_stderr_nonce(n: &str) -> String {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("wp04-stderr-{}-{seq}-{}", std::process::id(), n.len())
}

fn send_stderr_ipc(nonce: &str, phase: &str, extra: Value) {
    let msg = json!({
        "pid": std::process::id(),
        "nonce": nonce,
        "phase": phase,
        "extra": extra,
    });
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "\n{STDERR_IPC}{msg}");
    let _ = out.flush();
}

fn wait_parent_ack(expected: &str) {
    let mut line = String::new();
    let mut stdin = BufReader::new(std::io::stdin().lock());
    let n = stdin.read_line(&mut line).expect("read parent ack");
    assert!(n > 0, "parent closed stdin before ack {expected}");
    assert_eq!(line.trim(), expected, "unexpected parent ack");
}

struct StderrChild {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    pid: u32,
}

impl StderrChild {
    fn spawn(
        mut cmd: Command,
    ) -> (
        Self,
        Option<std::process::ChildStdout>,
        Option<std::process::ChildStderr>,
    ) {
        let mut child = cmd.spawn().expect("spawn stderr child");
        let pid = child.id();
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        (
            Self {
                child: Some(child),
                stdin,
                pid,
            },
            stdout,
            stderr,
        )
    }

    fn pid(&self) -> u32 {
        self.pid
    }

    fn send_line(&mut self, line: &str) {
        if let Some(stdin) = self.stdin.as_mut() {
            writeln!(stdin, "{line}").expect("write child stdin");
            stdin.flush().expect("flush child stdin");
        }
    }

    fn close_stdin(&mut self) {
        self.stdin.take();
    }

    fn wait_until(&mut self, deadline: Instant) -> Option<std::process::ExitStatus> {
        let child = self.child.as_mut()?;
        loop {
            if let Some(status) = child.try_wait().expect("try_wait stderr child") {
                self.child = None;
                return Some(status);
            }
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5).min(rem));
        }
    }

    fn kill_and_reap(&mut self) -> Option<std::process::ExitStatus> {
        self.stdin.take();
        let mut child = self.child.take()?;
        let _ = child.kill();
        child.wait().ok()
    }
}

impl Drop for StderrChild {
    fn drop(&mut self) {
        let _ = self.kill_and_reap();
    }
}

fn recv_ipc_phase(
    n: &str,
    rx: &mpsc::Receiver<Value>,
    child_pid: u32,
    nonce: &str,
    want_phase: &str,
    deadline: Instant,
) -> Value {
    let rem = deadline.saturating_duration_since(Instant::now());
    assert!(
        !rem.is_zero(),
        "{n}: deadline expired waiting for IPC phase {want_phase}"
    );
    let msg = rx
        .recv_timeout(rem)
        .unwrap_or_else(|e| panic!("{n}: missing IPC phase {want_phase}: {e:?}"));
    assert_eq!(
        msg["pid"],
        json!(child_pid),
        "{n}: IPC from unexpected pid: {msg}"
    );
    assert_eq!(msg["nonce"], json!(nonce), "{n}: IPC nonce mismatch: {msg}");
    assert_eq!(
        msg["phase"],
        json!(want_phase),
        "{n}: unexpected IPC phase: {msg}"
    );
    msg
}

fn stderr_child_entry(n: &str) -> bool {
    let Ok(target) = std::env::var(ENV_STDERR_CHILD) else {
        return false;
    };
    assert_eq!(target, lib_name(n), "stderr child routed to the wrong test");
    let mode = std::env::var(ENV_STDERR_MODE).expect("stderr child mode");
    let nonce = std::env::var(ENV_STDERR_NONCE).expect("stderr child nonce");
    probe::observe(|_| {});
    probe::on_boundary(|_, _| {});
    match mode.as_str() {
        "direct_retire" => direct_retire_child(&nonce),
        "blocked_pipe" => blocked_stderr_child(&nonce),
        other => panic!("unknown stderr child mode: {other}"),
    }
    true
}

fn direct_retire_child(nonce: &str) {
    let dir = PathBuf::from(std::env::var(ENV_STDERR_DIR).expect("dir"));
    let other_dir = PathBuf::from(std::env::var(ENV_STDERR_OTHER_DIR).expect("other_dir"));
    let stage = std::env::var(ENV_STDERR_STAGE).expect("stage");
    let creds: Credentials = serde_json::from_slice(&fs::read(creds_path(&dir)).unwrap()).unwrap();
    let other_creds: Credentials =
        serde_json::from_slice(&fs::read(creds_path(&other_dir)).unwrap()).unwrap();

    // 1. Healthy direct Store path (no Queue): append + trace flush.
    let store = Store::open(&dir).expect("child open d");
    let p = store.authenticate(&creds.p).expect("child auth p");
    let r_healthy = p
        .append(STDERR_HEALTHY_KEY, STDERR_HEALTHY_TEXT, None)
        .expect("healthy append");
    let s_healthy = store.status().expect("healthy status");
    assert!(store.trace().flush(), "healthy trace flush");
    send_stderr_ipc(
        nonce,
        "healthy",
        json!({ "stage": stage, "healthy_tx": r_healthy.tx_seq, "tx_head": s_healthy.tx_head }),
    );
    wait_parent_ack("go_fault");

    // 2. Inject real write failure at `stage` and verify rollback + retirement.
    let hit = Rc::new(Cell::new(false));
    let hit_obs = Rc::clone(&hit);
    let stage_want = stage.clone();
    probe::observe(move |s| {
        if s == stage_want {
            hit_obs.set(true);
        }
    });
    probe::fail_next(match stage.as_str() {
        "db_write_failed" => "db_write_failed",
        "log_append_failed" => "log_append_failed",
        other => panic!("unexpected direct retire stage: {other}"),
    });
    let fault_res = p.append(STDERR_FAULT_KEY, STDERR_FAULT_TEXT, Some(STDERR_FAULT_ATT));
    probe::observe(|_| {});
    assert!(hit.get(), "fault stage {stage} was not reached");
    assert_eq!(
        fault_res.err(),
        Some(Error::Storage),
        "fault at {stage} must return Storage"
    );

    // Unchanged state confirmed via independent snapshot.
    let snap = read_snapshot(&dir);
    assert_eq!(
        counters_of(&snap),
        counters_of(&s_healthy),
        "state changed on {stage}"
    );

    // Next key and retry on the retired connection are rejected without re-alerting.
    assert!(
        p.append(STDERR_NEXT_KEY, u(), None).is_err(),
        "retired connection accepted next key"
    );
    assert!(
        p.append(STDERR_FAULT_KEY, STDERR_FAULT_TEXT, Some(STDERR_FAULT_ATT))
            .is_err(),
        "retired connection accepted original key retry"
    );

    // Separate authorized domain continues making progress while d's connection is retired.
    let other_store = Store::open(&other_dir).expect("child open other");
    let op = other_store
        .authenticate(&other_creds.p)
        .expect("child auth other p");
    let r_other = op
        .append(STDERR_OTHER_KEY, u(), None)
        .expect("other domain append");
    readback_u("direct_retire_child", &op, &r_other.source_id);
    drop(other_store);

    // Keep child alive until parent witnesses the async stderr alert line.
    send_stderr_ipc(
        nonce,
        "retired",
        json!({
            "stage": stage,
            "snap_tx_head": snap.tx_head,
            "other_tx": r_other.tx_seq,
        }),
    );
    wait_parent_ack("go_exit");
    drop(store);
}

fn direct_retire_stderr(n: &str, stage: &'static str) {
    let (fx, store) = Fx::new();
    let ru = fx.p(&store).append(C_U, u(), None).unwrap();
    let s0 = store.status().unwrap();
    drop(store);

    let (other, other_store) = Fx::new();
    drop(other_store);

    let nonce = next_stderr_nonce(n);
    let name = lib_name(n);
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(ENV_STDERR_CHILD, &name)
        .env(ENV_STDERR_MODE, "direct_retire")
        .env(ENV_STDERR_STAGE, stage)
        .env(ENV_STDERR_DIR, &fx.dir)
        .env(ENV_STDERR_OTHER_DIR, &other.dir)
        .env(ENV_STDERR_NONCE, &nonce)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let (mut child, stdout, stderr) = StderrChild::spawn(cmd);
    let child_pid = child.pid();
    let deadline = Instant::now() + Duration::from_secs(30).min(cutoff());

    let out = stdout.expect("child stdout");
    let (ipc_tx, ipc_rx) = mpsc::channel();
    let out_thread = std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(i) = line.find(STDERR_IPC)
                && let Ok(v) = serde_json::from_str::<Value>(&line[i + STDERR_IPC.len()..])
            {
                let _ = ipc_tx.send(v);
            }
        }
    });

    let err = stderr.expect("child stderr");
    let (err_tx, err_rx) = mpsc::channel();
    let err_thread = std::thread::spawn(move || {
        let mut reader = BufReader::new(err);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    while matches!(buf.last(), Some(b'\n' | b'\r')) {
                        buf.pop();
                    }
                    let _ = err_tx.send(String::from_utf8_lossy(&buf).into_owned());
                }
                Err(_) => break,
            }
        }
    });

    // Witness healthy phase before triggering the fault.
    let healthy = recv_ipc_phase(n, &ipc_rx, child_pid, &nonce, "healthy", deadline);
    let mut stderr_lines = Vec::new();
    while let Ok(line) = err_rx.try_recv() {
        stderr_lines.push(line);
    }
    assert!(
        !stderr_lines.iter().any(|l| l == RETIRE_ALERT_LINE),
        "{n}: retirement alert emitted during healthy path: {stderr_lines:?}"
    );

    child.send_line("go_fault");
    let retired = recv_ipc_phase(n, &ipc_rx, child_pid, &nonce, "retired", deadline);
    assert_eq!(
        retired["extra"]["snap_tx_head"], healthy["extra"]["tx_head"],
        "{n}: snapshot drifted"
    );

    // Event-driven bounded wait for async stderr retirement line while child is still alive.
    let mut witnessed = false;
    while !witnessed {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            let status = child.kill_and_reap();
            emit_fx(
                n,
                "stderr_direct_retire",
                json!({
                    "pid": child_pid,
                    "stage": stage,
                    "witnessed": false,
                    "stderr_lines": stderr_lines,
                    "reaped": status.is_some(),
                    "signal": status.and_then(|s| s.signal()),
                    "code": status.and_then(|s| s.code()),
                    "exit_status": status.map(|s| s.to_string()),
                }),
            );
            panic!(
                "{n}: timed out waiting for direct retirement stderr line at {stage}; seen: {stderr_lines:?}"
            );
        }
        match err_rx.recv_timeout(rem) {
            Ok(line) => {
                if line == RETIRE_ALERT_LINE {
                    witnessed = true;
                }
                stderr_lines.push(line);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    assert!(
        witnessed,
        "{n}: child stderr closed without retirement alert at {stage}; seen: {stderr_lines:?}"
    );

    // Release child and verify clean exit + full stderr stream up to EOF.
    child.send_line("go_exit");
    child.close_stdin();
    let status = match child.wait_until(deadline) {
        Some(s) => s,
        None => {
            let killed = child.kill_and_reap();
            emit_fx(
                n,
                "stderr_direct_retire",
                json!({
                    "pid": child_pid,
                    "stage": stage,
                    "witnessed": true,
                    "reaped": killed.is_some(),
                    "signal": killed.and_then(|s| s.signal()),
                    "code": killed.and_then(|s| s.code()),
                    "exit_status": killed.map(|s| s.to_string()),
                }),
            );
            panic!("{n}: child did not exit cleanly after go_exit");
        }
    };
    let _ = out_thread.join();
    let _ = err_thread.join();
    while let Ok(line) = err_rx.try_recv() {
        stderr_lines.push(line);
    }

    let retire_count = stderr_lines
        .iter()
        .filter(|l| l.as_str() == RETIRE_ALERT_LINE)
        .count();
    emit_fx(
        n,
        "stderr_direct_retire",
        json!({
            "pid": child_pid,
            "stage": stage,
            "retire_alert_count": retire_count,
            "stderr_line_count": stderr_lines.len(),
            "reaped": true,
            "signal": status.signal(),
            "code": status.code(),
            "exit_status": status.to_string(),
        }),
    );

    assert!(
        status.success() && status.code() == Some(0) && status.signal().is_none(),
        "{n}: stderr child failed ({status:?}); stderr: {stderr_lines:?}"
    );
    assert_eq!(
        retire_count, 1,
        "{n}: retirement alert must fire exactly once on first transition; got {stderr_lines:?}"
    );

    // Redaction check: no credentials, domain paths, keys, or payload/attachment canaries.
    let fx_dir_s = fx.dir.to_string_lossy().into_owned();
    let fx_ws_s = fx.ws.path().to_string_lossy().into_owned();
    let other_dir_s = other.dir.to_string_lossy().into_owned();
    let other_ws_s = other.ws.path().to_string_lossy().into_owned();
    let fault_att_s = std::str::from_utf8(STDERR_FAULT_ATT).unwrap();
    let forbidden = [
        fx.creds.p.as_str(),
        fx.creds.g.as_str(),
        fx.creds.q.as_str(),
        other.creds.p.as_str(),
        other.creds.g.as_str(),
        other.creds.q.as_str(),
        fx_dir_s.as_str(),
        fx_ws_s.as_str(),
        other_dir_s.as_str(),
        other_ws_s.as_str(),
        STDERR_HEALTHY_KEY,
        STDERR_HEALTHY_TEXT,
        STDERR_FAULT_KEY,
        STDERR_FAULT_TEXT,
        fault_att_s,
        STDERR_NEXT_KEY,
        STDERR_OTHER_KEY,
    ];
    for line in &stderr_lines {
        for secret in &forbidden {
            assert!(
                !secret.is_empty() && !line.contains(secret),
                "{n}: stderr leaked restricted content in line: {line:?}"
            );
        }
    }

    // Cold reopen: unchanged state, fault key absent, next key absent, original key recovers.
    let store = fx.open();
    let s_after = store.status().unwrap();
    assert_eq!(
        deltas(&s0, &s_after),
        ONE_TEXT,
        "{n}: only healthy append should be durable"
    );
    let p = fx.p(&store);
    assert!(
        p.receipt(STDERR_HEALTHY_KEY).unwrap().is_some(),
        "{n}: healthy receipt missing"
    );
    assert_eq!(
        p.receipt(STDERR_FAULT_KEY).unwrap(),
        None,
        "{n}: fault key visible on cold open"
    );
    assert_eq!(
        p.receipt(STDERR_NEXT_KEY).unwrap(),
        None,
        "{n}: next key visible on cold open"
    );
    readback_u(n, &p, &ru.source_id);
    let rec = match p
        .recover(STDERR_FAULT_KEY, STDERR_FAULT_TEXT, Some(STDERR_FAULT_ATT))
        .unwrap()
    {
        Recovery::Reentered(r) => r,
        other => panic!("{n}: expected reentry on cold recovery, got {other:?}"),
    };
    assert_eq!(
        deltas(&s_after, &store.status().unwrap()),
        ONE_WITH_X,
        "{n}: cold recovery delta"
    );
    let body = p.read(&rec.source_id, 0, STDERR_FAULT_TEXT.len()).unwrap();
    assert!(
        body.done && body.bytes == STDERR_FAULT_TEXT.as_bytes(),
        "{n}: recovered text"
    );
    assert_eq!(
        p.attachment(&rec.source_id).unwrap(),
        STDERR_FAULT_ATT,
        "{n}: recovered att"
    );
    drop(store);

    // Separate authorized domain persisted cleanly.
    let other_reopen = other.open();
    let op = other.p(&other_reopen);
    let ro = op
        .receipt(STDERR_OTHER_KEY)
        .unwrap()
        .expect("other domain receipt");
    readback_u(n, &op, &ro.source_id);
}

fn make_blocked_pipe(n: &str) -> (OwnedFd, OwnedFd, usize) {
    const MAX_PIPE_FILL: usize = 4 * 1024 * 1024;
    let mut fds = [-1i32; 2];
    // SAFETY: valid pointer to 2-element i32 array for pipe(2).
    let rc = unsafe { libc::pipe(fds.as_mut_ptr()) };
    assert_eq!(
        rc,
        0,
        "{n}: pipe(2) failed: {}",
        std::io::Error::last_os_error()
    );
    // SAFETY: pipe(2) succeeded and returned two newly opened unique fds.
    let read_fd = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    let write_fd = unsafe { OwnedFd::from_raw_fd(fds[1]) };
    for fd in [read_fd.as_raw_fd(), write_fd.as_raw_fd()] {
        // SAFETY: fd is a valid open descriptor owned above.
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
        assert!(
            flags >= 0,
            "{n}: fcntl(F_GETFD) failed: {}",
            std::io::Error::last_os_error()
        );
        // SAFETY: fd is valid and flags | FD_CLOEXEC is a valid descriptor flag.
        let set = unsafe { libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) };
        assert_eq!(
            set,
            0,
            "{n}: fcntl(F_SETFD) failed: {}",
            std::io::Error::last_os_error()
        );
    }
    let wfd = write_fd.as_raw_fd();
    // SAFETY: wfd is a valid open descriptor.
    let orig_flags = unsafe { libc::fcntl(wfd, libc::F_GETFL) };
    assert!(
        orig_flags >= 0,
        "{n}: fcntl(F_GETFL) failed: {}",
        std::io::Error::last_os_error()
    );
    // SAFETY: wfd is valid; setting O_NONBLOCK to fill only this pipe without blocking parent.
    assert_eq!(
        unsafe { libc::fcntl(wfd, libc::F_SETFL, orig_flags | libc::O_NONBLOCK) },
        0,
        "{n}: fcntl(F_SETFL, O_NONBLOCK) failed: {}",
        std::io::Error::last_os_error()
    );
    let chunk = [b'x'; 4096];
    let mut filled = 0usize;
    let mut saw_would_block = false;
    for step in [chunk.len(), 1usize] {
        while filled < MAX_PIPE_FILL {
            let to_write = step.min(MAX_PIPE_FILL - filled);
            // SAFETY: wfd is valid and chunk[..to_write] is a valid readable buffer.
            let nw = unsafe { libc::write(wfd, chunk.as_ptr().cast(), to_write) };
            if nw > 0 {
                filled += nw as usize;
                continue;
            }
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            if err.kind() == std::io::ErrorKind::WouldBlock {
                saw_would_block = true;
                break;
            }
            panic!("{n}: unexpected error filling stderr pipe: {err}");
        }
    }
    assert!(
        filled > 0 && filled <= MAX_PIPE_FILL && saw_would_block,
        "{n}: failed to saturate isolated pipe (filled={filled}, would_block={saw_would_block})"
    );
    let blocking_flags = orig_flags & !libc::O_NONBLOCK;
    // SAFETY: wfd is valid; restoring blocking mode before spawning child.
    assert_eq!(
        unsafe { libc::fcntl(wfd, libc::F_SETFL, blocking_flags) },
        0,
        "{n}: fcntl(F_SETFL, blocking) failed: {}",
        std::io::Error::last_os_error()
    );
    // SAFETY: wfd is valid; verifying O_NONBLOCK is cleared.
    let verified_flags = unsafe { libc::fcntl(wfd, libc::F_GETFL) };
    assert!(
        verified_flags >= 0 && (verified_flags & libc::O_NONBLOCK) == 0,
        "{n}: write end still nonblocking after restore (flags={verified_flags})"
    );
    (read_fd, write_fd, filled)
}

fn blocked_stderr_child(nonce: &str) {
    let store_dir = PathBuf::from(std::env::var(ENV_STDERR_DIR).expect("store_dir"));
    let queue_dir = PathBuf::from(std::env::var(ENV_STDERR_OTHER_DIR).expect("queue_dir"));
    let store_creds: Credentials =
        serde_json::from_slice(&fs::read(creds_path(&store_dir)).unwrap()).unwrap();
    let queue_creds: Credentials =
        serde_json::from_slice(&fs::read(creds_path(&queue_dir)).unwrap()).unwrap();
    let op_timeout = Duration::from_secs(10);

    // 1. Healthy trace startup while child stderr is a full blocking pipe.
    let store = Store::open(&store_dir).expect("blocked child open store");
    let boot1 = store.trace().boot().to_owned();
    assert!(
        store.trace().flush(),
        "healthy trace flush on blocked stderr"
    );
    let h0 = store.trace().status();
    assert!(
        !h0.impaired && h0.written > 0,
        "healthy trace startup expected: {h0:?}"
    );
    send_stderr_ipc(
        nonce,
        "trace_healthy",
        json!({ "boot": boot1, "written": h0.written }),
    );

    // 2. Real business append, receipt, and readback.
    let p = store
        .authenticate(&store_creds.p)
        .expect("blocked child auth p");
    let r1 = p.append(C, t(), Some(x())).expect("blocked child append C");
    assert_eq!(
        p.receipt(C).unwrap(),
        Some(r1.clone()),
        "blocked child receipt C"
    );
    readback("blocked_stderr_child", &p, &r1);
    send_stderr_ipc(nonce, "store_append", json!({ "tx_seq": r1.tx_seq }));

    // 3. Real observation alert condition via existing trace hook: business still succeeds,
    //    alert increments under blocked stderr, then trace recovers.
    let alerts0 = store.trace().status().alerts;
    store
        .trace()
        .control(Some(Arc::new(|point, _| TraceControl {
            fail_io: point == TracePoint::Append,
            ..Default::default()
        })));
    let r2 = p
        .append(C2, u(), None)
        .expect("business append during trace fault");
    readback_u("blocked_stderr_child", &p, &r2.source_id);
    let _ = store.trace().flush();
    let h_fault = store.trace().status();
    assert!(
        h_fault.impaired && h_fault.alerts > alerts0,
        "trace alert condition not reached: before={alerts0}, after={h_fault:?}"
    );
    store.trace().control(None);
    assert!(
        store.trace().recover(),
        "trace recover under blocked stderr"
    );
    assert!(store.trace().flush(), "trace flush after recover");
    assert!(
        !store.trace().status().impaired,
        "trace stayed impaired after recover"
    );
    send_stderr_ipc(
        nonce,
        "trace_alert",
        json!({ "alerts_before": alerts0, "alerts_after": h_fault.alerts }),
    );

    // 4. Trace rotation and sealing on close while stderr remains blocked.
    assert!(store.trace().rotate(), "trace rotate under blocked stderr");
    assert!(store.trace().flush(), "trace flush after rotate");
    drop(store);
    let segs = trace_catalog(&store_dir).expect("catalog after close");
    assert!(
        segs.iter().any(|s| s.boot == boot1 && s.sealed),
        "expected sealed trace segment for boot {boot1}: {segs:?}"
    );
    send_stderr_ipc(
        nonce,
        "trace_sealed",
        json!({ "boot": boot1, "segments": segs.len() }),
    );

    // 5. Cold reopen verifies receipts & readback, and direct write-fault retirement
    //    still completes without stalling on blocked stderr.
    let store2 = Store::open(&store_dir).expect("blocked child cold reopen");
    let p2 = store2
        .authenticate(&store_creds.p)
        .expect("blocked child auth p2");
    assert_eq!(
        p2.receipt(C).unwrap(),
        Some(r1.clone()),
        "cold reopen receipt C"
    );
    assert_eq!(
        p2.receipt(C2).unwrap(),
        Some(r2.clone()),
        "cold reopen receipt C2"
    );
    readback("blocked_stderr_child", &p2, &r1);
    readback_u("blocked_stderr_child", &p2, &r2.source_id);
    probe::fail_next("db_write_failed");
    assert_eq!(
        p2.append("k_blocked_retire", u(), None).err(),
        Some(Error::Storage),
        "direct retire under blocked stderr"
    );
    drop(store2);
    send_stderr_ipc(nonce, "cold_reopen", json!({ "reopen_ok": true }));

    // 6. Queue::stop on a separate disposable domain completes cleanly while stderr is blocked.
    let q = Queue::open(&queue_dir, QueueConfig::default()).expect("blocked child Queue::open");
    let rq = q
        .submit(Lane::Normal, &queue_creds.p, C, t(), Some(x()))
        .expect("blocked child Queue::submit")
        .wait(op_timeout)
        .expect("blocked child Queue::wait");
    assert!(
        q.committed(&queue_creds.p, C, op_timeout)
            .expect("blocked child Queue::committed"),
        "queue commit not confirmed"
    );
    q.stop(op_timeout).expect("blocked child Queue::stop");
    assert_eq!(
        q.control().phase,
        Phase::Closed,
        "queue did not reach Closed"
    );
    drop(q);
    send_stderr_ipc(nonce, "queue_stopped", json!({ "queue_tx": rq.tx_seq }));
}

#[test]
fn stderr_blocked_pipe_does_not_block_store_trace_or_queue_stop() {
    let n = "stderr_blocked_pipe_does_not_block_store_trace_or_queue_stop";
    if stderr_child_entry(n) {
        return;
    }
    let (store_fx, store) = Fx::new();
    drop(store);
    let (queue_fx, qstore) = Fx::new();
    drop(qstore);

    let (read_fd, write_fd, filled_bytes) = make_blocked_pipe(n);
    let nonce = next_stderr_nonce(n);
    let name = lib_name(n);
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(ENV_STDERR_CHILD, &name)
        .env(ENV_STDERR_MODE, "blocked_pipe")
        .env(ENV_STDERR_DIR, &store_fx.dir)
        .env(ENV_STDERR_OTHER_DIR, &queue_fx.dir)
        .env(ENV_STDERR_NONCE, &nonce)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(write_fd));

    let (mut child, stdout, _stderr) = StderrChild::spawn(cmd);
    let child_pid = child.pid();
    let deadline = Instant::now() + Duration::from_secs(30).min(cutoff());

    let out = stdout.expect("blocked child stdout");
    let (ipc_tx, ipc_rx) = mpsc::channel();
    let out_thread = std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(i) = line.find(STDERR_IPC)
                && let Ok(v) = serde_json::from_str::<Value>(&line[i + STDERR_IPC.len()..])
            {
                let _ = ipc_tx.send(v);
            }
        }
    });

    // Wait for every phase witness while `read_fd` stays open and UNREAD.
    let expected_phases = [
        "trace_healthy",
        "store_append",
        "trace_alert",
        "trace_sealed",
        "cold_reopen",
        "queue_stopped",
    ];
    let mut boot1 = String::new();
    for phase in expected_phases {
        let msg = recv_ipc_phase(n, &ipc_rx, child_pid, &nonce, phase, deadline);
        if phase == "trace_healthy" {
            boot1 = msg["extra"]["boot"].as_str().unwrap_or_default().to_owned();
        }
    }

    let status = match child.wait_until(deadline) {
        Some(s) => s,
        None => {
            let killed = child.kill_and_reap();
            emit_fx(
                n,
                "stderr_blocked_pipe",
                json!({
                    "pid": child_pid,
                    "filled_bytes": filled_bytes,
                    "completed": false,
                    "reaped": killed.is_some(),
                    "signal": killed.and_then(|s| s.signal()),
                    "code": killed.and_then(|s| s.code()),
                    "exit_status": killed.map(|s| s.to_string()),
                }),
            );
            panic!("{n}: child stalled with blocked stderr pipe");
        }
    };
    let _ = out_thread.join();

    // Release the unread read end ONLY after the child has exited and been reaped.
    drop(read_fd);

    emit_fx(
        n,
        "stderr_blocked_pipe",
        json!({
            "pid": child_pid,
            "filled_bytes": filled_bytes,
            "phases": expected_phases,
            "completed": status.success(),
            "reaped": true,
            "signal": status.signal(),
            "code": status.code(),
            "exit_status": status.to_string(),
        }),
    );
    assert!(
        status.success() && status.code() == Some(0) && status.signal().is_none(),
        "{n}: blocked-stderr child failed: {status:?}"
    );

    // Independent parent cold-reopen verification of both domains and sealed trace.
    assert!(!boot1.is_empty(), "{n}: missing boot1 from child witness");
    let segs = trace_catalog(&store_fx.dir).expect("parent catalog");
    assert!(
        segs.iter().any(|s| s.boot == boot1 && s.sealed),
        "{n}: sealed trace segment missing for boot {boot1}: {segs:?}"
    );
    let s_reopen = store_fx.open();
    let sp = store_fx.p(&s_reopen);
    let r1 = sp.receipt(C).unwrap().expect("parent C receipt");
    let r2 = sp.receipt(C2).unwrap().expect("parent C2 receipt");
    assert_eq!(
        sp.receipt("k_blocked_retire").unwrap(),
        None,
        "{n}: failed retire key persisted"
    );
    readback(n, &sp, &r1);
    readback_u(n, &sp, &r2.source_id);
    drop(s_reopen);

    let q_reopen = queue_fx.open();
    let qp = queue_fx.p(&q_reopen);
    let rq = qp.receipt(C).unwrap().expect("parent queue C receipt");
    readback(n, &qp, &rq);
}

// ------------------------------------- #12 edgeStore coverage follow-up

fn wal_checksum_be(mut a: u32, mut b: u32, data: &[u8]) -> (u32, u32) {
    for word in data.chunks_exact(8) {
        a = a
            .wrapping_add(u32::from_be_bytes(word[..4].try_into().unwrap()))
            .wrapping_add(b);
        b = b
            .wrapping_add(u32::from_be_bytes(word[4..].try_into().unwrap()))
            .wrapping_add(a);
    }
    (a, b)
}

fn wal_header(
    magic: u32,
    version: u32,
    size: u32,
    salt1: u32,
    salt2: u32,
    xor_a: u32,
    xor_b: u32,
) -> [u8; 32] {
    let mut hdr = [0u8; 32];
    hdr[0..4].copy_from_slice(&magic.to_be_bytes());
    hdr[4..8].copy_from_slice(&version.to_be_bytes());
    hdr[8..12].copy_from_slice(&size.to_be_bytes());
    hdr[12..16].copy_from_slice(&0u32.to_be_bytes());
    hdr[16..20].copy_from_slice(&salt1.to_be_bytes());
    hdr[20..24].copy_from_slice(&salt2.to_be_bytes());
    let (a, b) = if magic == 0x377f0682 {
        wal_checksum_le(0, 0, &hdr[..24])
    } else {
        wal_checksum_be(0, 0, &hdr[..24])
    };
    hdr[24..28].copy_from_slice(&(a ^ xor_a).to_be_bytes());
    hdr[28..32].copy_from_slice(&(b ^ xor_b).to_be_bytes());
    hdr
}

fn write_wal_file(wal: &Path, bytes: &[u8]) {
    if wal.exists() {
        fs::remove_file(wal).unwrap();
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(wal)
        .and_then(|mut f| f.write_all(bytes))
        .unwrap();
}

row! {
    // src/application.rs:273:12, 278:30 — in-memory pending guard rejects a
    // mismatched key or intent even when the on-disk `reconcile` hold could
    // not be created (e.g. read-only 0o500 domain dir).
    t01_05_commit_unknown_a20_recover_pending_mismatch_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s0 = store.status().unwrap();
        let p = fx.p(&store);
        // 0o500 passes require_owned (mode & 0o077 == 0) while preventing hold creation.
        fs::set_permissions(&fx.dir, fs::Permissions::from_mode(0o500)).unwrap();
        probe::drop_next_lookup();
        let res = p.recover(C, t(), Some(x()));
        fs::set_permissions(&fx.dir, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(res.unwrap(), Recovery::Unknown, "{n}: lost lookup must stay Unknown");
        assert!(
            !fx.path("reconcile").exists(),
            "{n}: reconcile hold unexpectedly created on 0o500 dir"
        );
        // Different key hits in-memory pending != expected.
        assert_eq!(
            p.recover(C2, u(), None).err(),
            Some(Error::Unknown),
            "{n}: mismatched key while pending"
        );
        // Same key with different intent also hits in-memory pending != expected.
        assert_eq!(
            p.recover(C, &t_prime(), Some(x())).err(),
            Some(Error::Unknown),
            "{n}: mismatched intent while pending"
        );
        // Original key and intent still reconcile and commit exactly once.
        let r = match p.recover(C, t(), Some(x())).unwrap() {
            Recovery::Reentered(r) => r,
            other => panic!("{n}: expected reentry for original request, got {other:?}"),
        };
        assert_eq!(deltas(&s0, &store.status().unwrap()), ONE_WITH_X, "{n}: single commit");
        assert_eq!(p.receipt(C2).unwrap(), None, "{n}: rejected key must remain absent");
        readback(n, &p, &r);
    };

    // src/files.rs:39:12, 114:43, 124:20, 133:12, 134:16 — filesystem entry
    // boundary checks during inspect/create/open.
    t01_10_format_floor_a02_open_edge_fs_statfs_nonempty_modes_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        // Nonexistent path triggers statfs != 0 -> Error::Domain.
        let missing = fx.ws.path().join("nonexistent_domain");
        assert_eq!(Store::inspect(&missing).err(), Some(Error::Domain), "{n}: inspect missing path");
        assert_eq!(Store::open(&missing).err(), Some(Error::Domain), "{n}: open missing path");
        // Non-empty directory containing an unrelated file refuses create.
        let nonempty = fx.ws.path().join("nonempty_dir");
        fs::DirBuilder::new().mode(0o700).create(&nonempty).unwrap();
        let unrelated = nonempty.join("unrelated.txt");
        fs::write(&unrelated, b"keep").unwrap();
        assert_eq!(Store::create(&nonempty).err(), Some(Error::Domain), "{n}: create over nonempty");
        assert_eq!(fs::read(&unrelated).unwrap(), b"keep", "{n}: unrelated file modified");
        assert!(!nonempty.join(ACTIVE).exists(), "{n}: active created in nonempty dir");
        // Hardlinked writer.lock (nlink != 1) refuses open.
        let lock_hl = fx.ws.path().join("writer.lock.hl");
        fs::hard_link(fx.path("writer.lock"), &lock_hl).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: hardlinked writer.lock");
        fs::remove_file(&lock_hl).unwrap();
        // World/group-accessible domain dir (mode & 0o077 != 0) refuses open.
        fs::set_permissions(&fx.dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: loose domain dir mode");
        fs::set_permissions(&fx.dir, fs::Permissions::from_mode(0o700)).unwrap();
        // World/group-accessible objects dir (mode & 0o077 != 0) refuses open.
        fs::set_permissions(fx.path("objects"), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: loose objects dir mode");
        fs::set_permissions(fx.path("objects"), fs::Permissions::from_mode(0o700)).unwrap();
        // Restored domain reopens cleanly with unchanged state.
        reopen_same(n, &fx, &r, &s);
    };

    // src/files.rs:162:12, 163:16, 164:16, 182:16, 182:35 — database and
    // sidecar file type, link-count, and minimum-size guards.
    t01_10_format_floor_a06_open_edge_db_sidecar_checks_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        let db = fx.path(DB);
        let saved_db = fx.ws.path().join("saved_core.sqlite3");
        // Hardlinked database (nlink != 1).
        let db_hl = fx.ws.path().join("db.hl");
        fs::hard_link(&db, &db_hl).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: hardlinked db");
        fs::remove_file(&db_hl).unwrap();
        // Database replaced with a directory (!is_file).
        fs::rename(&db, &saved_db).unwrap();
        fs::create_dir(&db).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: db is directory");
        fs::remove_dir(&db).unwrap();
        // Truncated database (< 100 bytes).
        fs::write(&db, [0u8; 50]).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: db smaller than 100B");
        fs::remove_file(&db).unwrap();
        fs::rename(&saved_db, &db).unwrap();
        // Sidecar `-wal` replaced with a directory (!is_file).
        let wal = fx.path("core.sqlite3-wal");
        fs::create_dir(&wal).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: wal is directory");
        fs::remove_dir(&wal).unwrap();
        // Sidecar `-shm` hardlinked (nlink != 1).
        let shm = fx.path("core.sqlite3-shm");
        let shm_hl = fx.ws.path().join("shm.hl");
        fs::write(&shm, [0u8; 16]).unwrap();
        fs::hard_link(&shm, &shm_hl).unwrap();
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: hardlinked shm");
        fs::remove_file(&shm_hl).unwrap();
        fs::remove_file(&shm).unwrap();
        reopen_same(n, &fx, &r, &s);
    };

    // src/files.rs:196:24, 197:24, 198:24, 202:33, 219:20, 219:57, 231:28,
    // 236:28, 238:32 — WAL header and frame boundary checks on cold open.
    t01_10_format_floor_a06_open_edge_wal_header_frame_checks_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        let wal = fx.path("core.sqlite3-wal");
        // Wrong WAL format version.
        write_wal_file(&wal, &wal_header(0x377f0682, 3007001, 4096, 1, 2, 0, 0));
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: wrong WAL version");
        // Page size below 512.
        write_wal_file(&wal, &wal_header(0x377f0682, 3007000, 256, 1, 2, 0, 0));
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: WAL page size < 512");
        // Non-power-of-two page size.
        write_wal_file(&wal, &wal_header(0x377f0682, 3007000, 3000, 1, 2, 0, 0));
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: WAL non-pow2 page size");
        // Header checksum mismatch in word A only.
        write_wal_file(&wal, &wal_header(0x377f0682, 3007000, 4096, 1, 2, 1, 0));
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: WAL header cksum A");
        // Header checksum mismatch in word B only.
        write_wal_file(&wal, &wal_header(0x377f0682, 3007000, 4096, 1, 2, 0, 1));
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: WAL header cksum B");
        // Big-endian WAL magic (0x377f0683) with bad current-gen frame.
        {
            let hdr = wal_header(0x377f0683, 3007000, 4096, 0x11223344, 0x55667788, 0, 0);
            let mut buf = hdr.to_vec();
            let mut frame = vec![0u8; 24 + 4096];
            frame[0..4].copy_from_slice(&1u32.to_be_bytes());
            frame[8..16].copy_from_slice(&hdr[16..24]);
            frame[16..24].copy_from_slice(&[0xFF; 8]);
            buf.extend_from_slice(&frame);
            write_wal_file(&wal, &buf);
            assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: BE WAL bad frame");
        }
        // Current-generation frame with page number 0.
        {
            let hdr = wal_header(0x377f0682, 3007000, 4096, 0x11112222, 0x33334444, 0, 0);
            let mut a = u32::from_be_bytes(hdr[24..28].try_into().unwrap());
            let mut b = u32::from_be_bytes(hdr[28..32].try_into().unwrap());
            let mut frame = vec![0u8; 24 + 4096];
            frame[8..16].copy_from_slice(&hdr[16..24]);
            (a, b) = wal_checksum_le(a, b, &frame[..8]);
            (a, b) = wal_checksum_le(a, b, &frame[24..]);
            frame[16..20].copy_from_slice(&a.to_be_bytes());
            frame[20..24].copy_from_slice(&b.to_be_bytes());
            let mut buf = hdr.to_vec();
            buf.extend_from_slice(&frame);
            write_wal_file(&wal, &buf);
            assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: WAL frame page 0");
        }
        // Current-generation frame with valid checksum A and bad checksum B.
        {
            let hdr = wal_header(0x377f0682, 3007000, 4096, 0x11112222, 0x33334444, 0, 0);
            let mut a = u32::from_be_bytes(hdr[24..28].try_into().unwrap());
            let mut b = u32::from_be_bytes(hdr[28..32].try_into().unwrap());
            let mut frame = vec![0u8; 24 + 4096];
            frame[0..4].copy_from_slice(&1u32.to_be_bytes());
            frame[8..16].copy_from_slice(&hdr[16..24]);
            (a, b) = wal_checksum_le(a, b, &frame[..8]);
            (a, b) = wal_checksum_le(a, b, &frame[24..]);
            frame[16..20].copy_from_slice(&a.to_be_bytes());
            frame[20..24].copy_from_slice(&(b ^ 1).to_be_bytes());
            let mut buf = hdr.to_vec();
            buf.extend_from_slice(&frame);
            write_wal_file(&wal, &buf);
            assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: WAL frame bad cksum B");
        }
        // Prior-generation frame (salt mismatch) is ignored and cold open succeeds.
        {
            let hdr = wal_header(0x377f0682, 3007000, 4096, 0xAAAA0001, 0xBBBB0002, 0, 0);
            let mut buf = hdr.to_vec();
            let mut frame = vec![0u8; 24 + 4096];
            frame[0..4].copy_from_slice(&1u32.to_be_bytes());
            frame[8..12].copy_from_slice(&0xCCCC0003u32.to_be_bytes());
            frame[12..16].copy_from_slice(&0xDDDD0004u32.to_be_bytes());
            buf.extend_from_slice(&frame);
            write_wal_file(&wal, &buf);
            reopen_same(n, &fx, &r, &s);
        }
        if wal.exists() {
            fs::remove_file(&wal).unwrap();
        }
        reopen_same(n, &fx, &r, &s);
    };

    // src/files.rs:251:12, 251:28, 268:12, 271:16, 272:16, 273:16, 274:16,
    // 277:36, 278:16, 279:17, 282:36, 282:51, 282:69 — live require_owned()
    // and pointer_tag() mutations stop the connection without masking state.
    t01_10_format_floor_a06_open_edge_live_ownership_wp04 => |n| {
        // 1. Parent directory renamed while live.
        {
            let (fx, store, r, s) = committed();
            let moved = fx.ws.path().join("d_moved");
            fs::rename(&fx.dir, &moved).unwrap();
            assert_eq!(store.status().err(), Some(Error::Stopped), "{n}: renamed domain dir");
            drop(store);
            fs::rename(&moved, &fx.dir).unwrap();
            reopen_same(n, &fx, &r, &s);
        }
        // 2. writer.lock hardlinked while live.
        {
            let (fx, store, r, s) = committed();
            let hl = fx.ws.path().join("lock.hl");
            fs::hard_link(fx.path("writer.lock"), &hl).unwrap();
            assert_eq!(store.status().err(), Some(Error::Stopped), "{n}: live lock hardlink");
            drop(store);
            fs::remove_file(&hl).unwrap();
            reopen_same(n, &fx, &r, &s);
        }
        // 3. Domain dir mode loosened while live.
        {
            let (fx, store, r, s) = committed();
            fs::set_permissions(&fx.dir, fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(store.status().err(), Some(Error::Stopped), "{n}: live dir mode");
            drop(store);
            fs::set_permissions(&fx.dir, fs::Permissions::from_mode(0o700)).unwrap();
            reopen_same(n, &fx, &r, &s);
        }
        // 4. Objects dir mode loosened while live.
        {
            let (fx, store, r, s) = committed();
            fs::set_permissions(fx.path("objects"), fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(store.status().err(), Some(Error::Stopped), "{n}: live objects mode");
            drop(store);
            fs::set_permissions(fx.path("objects"), fs::Permissions::from_mode(0o700)).unwrap();
            reopen_same(n, &fx, &r, &s);
        }
        // 5. active pointer hardlinked while live (pointer_tag nlink != 1).
        {
            let (fx, store, r, s) = committed();
            let hl = fx.ws.path().join("active.hl");
            fs::hard_link(fx.path(ACTIVE), &hl).unwrap();
            assert_eq!(store.status().err(), Some(Error::Stopped), "{n}: live active hardlink");
            drop(store);
            fs::remove_file(&hl).unwrap();
            reopen_same(n, &fx, &r, &s);
        }
        // 6. active pointer replaced with directory while live (pointer_tag !is_file).
        {
            let (fx, store, r, s) = committed();
            let saved = fx.ws.path().join("active.saved");
            fs::rename(fx.path(ACTIVE), &saved).unwrap();
            fs::create_dir(fx.path(ACTIVE)).unwrap();
            assert_eq!(store.status().err(), Some(Error::Stopped), "{n}: live active dir");
            drop(store);
            fs::remove_dir(fx.path(ACTIVE)).unwrap();
            fs::rename(&saved, fx.path(ACTIVE)).unwrap();
            reopen_same(n, &fx, &r, &s);
        }
        // 7. db replaced with directory while live (db_inode !is_file).
        {
            let (fx, store, r, s) = committed();
            let saved = fx.ws.path().join("db.saved");
            fs::rename(fx.path(DB), &saved).unwrap();
            fs::create_dir(fx.path(DB)).unwrap();
            assert_eq!(store.status().err(), Some(Error::Stopped), "{n}: live db dir");
            drop(store);
            fs::remove_dir(fx.path(DB)).unwrap();
            fs::rename(&saved, fx.path(DB)).unwrap();
            reopen_same(n, &fx, &r, &s);
        }
        // 8. db hardlinked while live (db_inode nlink != 1).
        {
            let (fx, store, r, s) = committed();
            let hl = fx.ws.path().join("db.hl");
            fs::hard_link(fx.path(DB), &hl).unwrap();
            assert_eq!(store.status().err(), Some(Error::Stopped), "{n}: live db hardlink");
            drop(store);
            fs::remove_file(&hl).unwrap();
            reopen_same(n, &fx, &r, &s);
        }
        // 9. db replaced with copied file (different inode) while live.
        {
            let (fx, store, r, s) = committed();
            let copy = fx.ws.path().join("db.copy");
            fs::copy(fx.path(DB), &copy).unwrap();
            fs::set_permissions(&copy, fs::Permissions::from_mode(0o600)).unwrap();
            fs::rename(&copy, fx.path(DB)).unwrap();
            assert_eq!(store.status().err(), Some(Error::Stopped), "{n}: live db inode swap");
            drop(store);
            reopen_same(n, &fx, &r, &s);
        }
    };

    // src/files.rs:302:23, 306:12, 306:28, 306:46, 306:63, 311:12 — invalid
    // `reconcile` guard shapes refuse new writes without consuming keys.
    t01_05_commit_unknown_a20_edge_reconcile_guard_wp04 => |n| {
        let (fx, store, r, s) = committed();
        let rec = fx.path("reconcile");
        let p = fx.p(&store);
        let valid_hex = "a".repeat(64);
        // Mode 0o000 -> open returns PermissionDenied (not NotFound) -> Storage.
        fs::write(&rec, &valid_hex).unwrap();
        fs::set_permissions(&rec, fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(p.append(C2, u(), None).err(), Some(Error::Storage), "{n}: unreadable reconcile");
        fs::set_permissions(&rec, fs::Permissions::from_mode(0o600)).unwrap();
        fs::remove_file(&rec).unwrap();
        // Directory (!is_file) -> Domain.
        fs::create_dir(&rec).unwrap();
        assert_eq!(p.append(C2, u(), None).err(), Some(Error::Domain), "{n}: dir reconcile");
        fs::remove_dir(&rec).unwrap();
        // Hardlink (nlink != 1) -> Domain.
        let hl = fx.ws.path().join("reconcile.hl");
        fs::write(&rec, &valid_hex).unwrap();
        fs::set_permissions(&rec, fs::Permissions::from_mode(0o600)).unwrap();
        fs::hard_link(&rec, &hl).unwrap();
        assert_eq!(p.append(C2, u(), None).err(), Some(Error::Domain), "{n}: hardlinked reconcile");
        fs::remove_file(&hl).unwrap();
        fs::remove_file(&rec).unwrap();
        // Wrong length (!= 64) -> Domain.
        fs::write(&rec, "a".repeat(63)).unwrap();
        fs::set_permissions(&rec, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(p.append(C2, u(), None).err(), Some(Error::Domain), "{n}: short reconcile");
        fs::remove_file(&rec).unwrap();
        // Loose permissions (mode & 0o077 != 0) -> Domain.
        fs::write(&rec, &valid_hex).unwrap();
        fs::set_permissions(&rec, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(p.append(C2, u(), None).err(), Some(Error::Domain), "{n}: loose mode reconcile");
        fs::remove_file(&rec).unwrap();
        // Non-hex digest -> Domain.
        fs::write(&rec, "g".repeat(64)).unwrap();
        fs::set_permissions(&rec, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(p.append(C2, u(), None).err(), Some(Error::Domain), "{n}: non-hex reconcile");
        fs::remove_file(&rec).unwrap();
        // Removing invalid guard leaves prior state intact and allows normal write.
        assert_eq!(store.status().unwrap(), s, "{n}: invalid reconcile left effect");
        let r2 = p.append(C2, u(), None).unwrap();
        assert_eq!(deltas(&s, &store.status().unwrap()), ONE_TEXT, "{n}: write after cleanup");
        readback(n, &p, &r);
        readback_u(n, &p, &r2.source_id);
    };

    // src/files.rs:379:16, 379:35, 420:16, 444:23 — CAS object readonly check,
    // quarantine_corrupt refusing non-file/hardlinked entries, and publish
    // metadata failure on non-NotFound error.
    t01_04_tx_cut_a16_edge_object_and_quarantine_wp04 => |n| {
        let (fx, store, r, s) = committed();
        let repo = fx.ws.path().join("bk");
        let backup = store.backup(&repo).unwrap();
        let att_obj = fx.path("objects").join(sha(x()));
        let p = fx.p(&store);
        // Writable object (!readonly) is rejected as CorruptObject.
        fs::set_permissions(&att_obj, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            p.attachment(&r.source_id).err(),
            Some(Error::CorruptObject),
            "{n}: writable object rejected"
        );
        fs::set_permissions(&att_obj, fs::Permissions::from_mode(0o400)).unwrap();
        // Hardlinked object refuses quarantine_corrupt during repair.
        let obj_hl = fx.ws.path().join("att.hl");
        fs::hard_link(&att_obj, &obj_hl).unwrap();
        assert_eq!(
            p.repair(&backup, &r.source_id, true).err(),
            Some(Error::CorruptObject),
            "{n}: repair refuses hardlinked object"
        );
        fs::remove_file(&obj_hl).unwrap();
        // Directory at object path refuses quarantine_corrupt during repair.
        let saved_att = fx.ws.path().join("att.saved");
        fs::rename(&att_obj, &saved_att).unwrap();
        fs::create_dir(&att_obj).unwrap();
        assert_eq!(
            p.repair(&backup, &r.source_id, true).err(),
            Some(Error::CorruptObject),
            "{n}: repair refuses directory object"
        );
        fs::remove_dir(&att_obj).unwrap();
        fs::rename(&saved_att, &att_obj).unwrap();
        // Objects dir 0o600 passes require_owned but causes EACCES on publish stat.
        fs::set_permissions(fx.path("objects"), fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(
            p.append(C2, u(), None).err(),
            Some(Error::Storage),
            "{n}: publish stat EACCES"
        );
        fs::set_permissions(fx.path("objects"), fs::Permissions::from_mode(0o700)).unwrap();
        drop(store);
        let store = fx.open();
        assert_eq!(store.status().unwrap(), s, "{n}: failed publish left effect");
        let p = fx.p(&store);
        assert_eq!(p.receipt(C2).unwrap(), None, "{n}: failed publish consumed C2");
        readback(n, &p, &r);
    };

    // src/marker.rs:59:12, 59:31, 59:52, 65:16, 71:16 — marker metadata and
    // schema field bounds on inspect/open.
    t01_10_format_floor_a03_open_edge_marker_bounds_wp04 => |n| {
        let (fx, r, s) = closed_committed();
        let active = fx.path(ACTIVE);
        let orig = fs::read(&active).unwrap();
        let orig_str = std::str::from_utf8(&orig).unwrap();
        // Directory (!is_file).
        let saved = fx.ws.path().join("active.saved");
        fs::rename(&active, &saved).unwrap();
        fs::create_dir(&active).unwrap();
        assert_eq!(Store::inspect(&fx.dir).err(), Some(Error::Domain), "{n}: active is dir");
        fs::remove_dir(&active).unwrap();
        fs::rename(&saved, &active).unwrap();
        // Hardlink (nlink != 1).
        let hl = fx.ws.path().join("active.hl");
        fs::hard_link(&active, &hl).unwrap();
        assert_eq!(Store::inspect(&fx.dir).err(), Some(Error::Domain), "{n}: hardlinked active");
        fs::remove_file(&hl).unwrap();
        // Oversized marker (> 4096 bytes).
        let mut big = orig_str.to_owned();
        big.push_str(&" ".repeat(4097 - big.len()));
        rewrite(&active, big.as_bytes());
        assert_eq!(Store::inspect(&fx.dir).err(), Some(Error::Domain), "{n}: oversized active");
        // Invalid domain_id (!issued_id).
        rewrite(
            &active,
            edit(|m| {
                m.insert("domain_id".into(), json!("not-a-uuid"));
                m.insert("directory_id".into(), json!("not-a-uuid"));
            })(orig_str)
            .as_bytes(),
        );
        assert_eq!(Store::inspect(&fx.dir).err(), Some(Error::Domain), "{n}: invalid domain_id");
        // checkpoint_version == 0.
        rewrite(&active, set("checkpoint_version", json!(0))(orig_str).as_bytes());
        assert_eq!(Store::inspect(&fx.dir).err(), Some(Error::Domain), "{n}: checkpoint_version 0");
        // Restore original marker and reopen cleanly.
        rewrite(&active, &orig);
        reopen_same(n, &fx, &r, &s);
    };

    // src/sqlite.rs:162:16, 180:16 — read_declared ignores Stopped for object
    // health, and failing to save reader.health does not mask CorruptObject.
    t01_04_tx_cut_a19_edge_reader_health_boundaries_wp04 => |n| {
        // 1. Stopped during CAS read does not record MissingObject/CorruptObject health alert.
        {
            let (fx, store, r, _s) = committed();
            let dir_obs = fx.dir.clone();
            let tripped = Rc::new(Cell::new(false));
            let tripped_obs = Rc::clone(&tripped);
            probe::observe(move |stage| {
                if stage == "before_cas_read" && !tripped_obs.get() {
                    fs::set_permissions(&dir_obs, fs::Permissions::from_mode(0o755)).unwrap();
                    tripped_obs.set(true);
                }
            });
            let p = fx.p(&store);
            let res = p.read(&r.source_id, 0, T_LEN);
            probe::observe(|_| {});
            fs::set_permissions(&fx.dir, fs::Permissions::from_mode(0o700)).unwrap();
            assert!(tripped.get(), "{n}: before_cas_read did not fire");
            assert_eq!(res.err(), Some(Error::Stopped), "{n}: expected Stopped");
            let g = fx.g(&store);
            assert!(
                g.object_health(&r.source_id, false).unwrap().is_none(),
                "{n}: Stopped must not record CAS object failure"
            );
        }
        // 2. reader.health replaced with a directory -> pending.save fails without masking error.
        {
            let (fx, store, r, _s) = committed();
            let health = fx.path("reader.health");
            if health.exists() {
                fs::remove_file(&health).unwrap();
            }
            fs::create_dir(&health).unwrap();
            let att_obj = fx.path("objects").join(sha(x()));
            fs::set_permissions(&att_obj, fs::Permissions::from_mode(0o600)).unwrap();
            let p = fx.p(&store);
            assert_eq!(
                p.attachment(&r.source_id).err(),
                Some(Error::CorruptObject),
                "{n}: CorruptObject preserved when reader.health save fails"
            );
            fs::set_permissions(&att_obj, fs::Permissions::from_mode(0o400)).unwrap();
            fs::remove_dir(&health).unwrap();
            drop(store);
            let store = fx.open();
            readback(n, &fx.p(&store), &r);
        }
    };
}

// ------------------------------- A/D writer handoff: retained lock aliases

/// Independent open file descriptions of d and d/writer.lock (no create).
fn lock_contenders(n: &str, fx: &Fx) -> (fs::File, fs::File) {
    let dir = crate::files::directory(&fx.dir).unwrap_or_else(|e| panic!("{n}: open d: {e:?}"));
    let lock = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(fx.path("writer.lock"))
        .unwrap_or_else(|e| panic!("{n}: open writer.lock: {e}"));
    (dir, lock)
}

fn would_block(r: std::result::Result<(), fs::TryLockError>) -> bool {
    matches!(r, Err(fs::TryLockError::WouldBlock))
}

#[test]
fn a_d_writer_handoff_lock_alias_survival_does_not_block_cold_reopen_wp04() {
    let n = "a_d_writer_handoff_lock_alias_survival_does_not_block_cold_reopen_wp04";
    let (fx, r, s) = closed_committed();
    let before = snapshot(&fx);
    let lock_sha = sha_file(&fx.path("writer.lock"));

    let held = crate::files::Directory::acquire(&fx.dir, false)
        .unwrap_or_else(|e| panic!("{n}: acquire closed valid d: {e:?}"));
    let aliases = held
        .retain_lock_aliases()
        .unwrap_or_else(|e| panic!("{n}: retain aliases: {e:?}"));

    // Ownership is exclusive while held; aliases do not cause premature release.
    {
        let (dir, lock) = lock_contenders(n, &fx);
        assert!(would_block(dir.try_lock()), "{n}: d lock not held by owner");
        assert!(
            would_block(lock.try_lock()),
            "{n}: writer.lock not held by owner"
        );
    }
    assert_eq!(
        Store::open(&fx.dir).err(),
        Some(Error::Busy),
        "{n}: competing opener"
    );
    assert_eq!(
        crate::files::Directory::acquire(&fx.dir, false).err(),
        Some(Error::Busy),
        "{n}: competing acquire"
    );

    drop(held);
    // `aliases` stays alive until the explicit drop at the end.
    {
        let (dir, lock) = lock_contenders(n, &fx);
        assert!(
            dir.try_lock().is_ok(),
            "{n}: d lock survives owner drop via alias"
        );
        assert!(
            lock.try_lock().is_ok(),
            "{n}: writer.lock survives owner drop via alias"
        );
    } // contenders closed (releasing their locks) before Store reopen

    assert_eq!(snapshot(&fx), before, "{n}: domain changed by acquire/drop");
    assert_eq!(
        sha_file(&fx.path("writer.lock")),
        lock_sha,
        "{n}: writer.lock bytes"
    );
    reopen_same(n, &fx, &r, &s);

    // Legitimate subsequent work on a fresh cold reopen, aliases still alive.
    let store = fx.open();
    assert_eq!(
        Store::open(&fx.dir).err(),
        Some(Error::Busy),
        "{n}: reopened Store owns d"
    );
    let p = fx.p(&store);
    let ru = p
        .append(C_U, u(), None)
        .unwrap_or_else(|e| panic!("{n}: append u: {e:?}"));
    readback_u(n, &p, &ru.source_id);
    let s2 = store.status().unwrap();
    assert_eq!(deltas(&s, &s2)[3], 1, "{n}: one new receipt");
    drop(p);
    drop(store);
    let store = fx.open();
    let p = fx.p(&store);
    assert_eq!(
        (p.receipt(C).unwrap(), p.receipt(C_U).unwrap()),
        (Some(r), Some(ru)),
        "{n}"
    );
    drop(p);
    drop(store);
    drop(aliases);
}
