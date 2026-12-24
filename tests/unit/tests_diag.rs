//! WP04-B supervisor, startup status, and diagnostics tests:
//! b30 (14 rows), b31 (9 rows), b32 (11 rows), b33 (7 rows + per-object damage/repair),
//! b34 (15 rows), b38 (11 rows), b39 (10 rows) = 77 exact CSV rows.
//!
//! Uses real `inspect_start`, `Queue`, `Supervisor`, `DiagnosticLog`, `Report`,
//! `ObjectHealth`, and `Backup` on isolated temporary domains. No direct DB writes.
#![allow(clippy::bool_assert_comparison)]

use crate::diagnostics::{
    Category, Component, DiagnosticLog, Field, Report, Signal, StartMode, State, Supervisor,
    inspect_start,
};
use crate::queue::{Config, Lane, Phase, Queue};
use crate::{Backup, Credentials, Error, Status, Store, probe};
use sha2::{Digest, Sha256};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, mpsc};
use std::time::{Duration, Instant};

const C: &str = "c";
const C_U: &str = "c_u";
const T_LEN: usize = 600;
const WAIT: Duration = Duration::from_secs(10);
const BOUND: Duration = Duration::from_secs(2);

fn t() -> &'static str {
    static T: OnceLock<String> = OnceLock::new();
    T.get_or_init(|| {
        let mut s: String = (0..254u8).map(|i| (b'a' + i % 26) as char).collect();
        s.push('中');
        s.extend((0..343u32).map(|j| (b'A' + (j % 26) as u8) as char));
        assert_eq!(s.len(), T_LEN);
        s
    })
}

fn u() -> &'static str {
    static U: OnceLock<String> = OnceLock::new();
    &U.get_or_init(|| "0123456789".repeat(7))[..64]
}

fn sha_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn workspace() -> tempfile::TempDir {
    let mut b = tempfile::Builder::new();
    b.prefix("wp04-diag-");
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => b.tempdir_in(root),
        None => b.tempdir(),
    }
    .expect("private workspace")
}

struct Domain {
    ws: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
}

impl Domain {
    fn new() -> (Self, Status) {
        let ws = workspace();
        let dir = ws.path().join("d");
        let (store, creds) = Store::create(&dir).expect("Store::create");
        let s0 = store.status().expect("status");
        drop(store);
        (Self { ws, dir, creds }, s0)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

fn reset_hooks() {
    probe::observe(|_| {});
    probe::on_boundary(|_, _| {});
}

fn field<'a>(rep: &'a Report, name: &str) -> &'a Field {
    rep.fields
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("missing diagnostic field {name:?}"))
}

fn rewrite_keep_mode(path: &Path, bytes: &[u8]) {
    let mode = fs::metadata(path).unwrap().permissions();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(path, bytes).unwrap();
    fs::set_permissions(path, mode).unwrap();
}

/// Builds a live Queue with populated trace batch, incident (`first_event`),
/// probe (`free_bytes`), and WAL reader sample (`reader_age`, `wal_pages`,
/// `checkpointed_pages`, `busy`), returning `(Domain, Queue, Report)`.
fn complete_report() -> (Domain, Queue, Report) {
    reset_hooks();
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open");
    // 1. Authorized write + brief wait so trace worker records batch_bytes.
    let _r = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), None)
        .unwrap()
        .wait(WAIT)
        .unwrap();
    // 2. Induce genuine denied command so first_event is populated.
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.q, "denied_first", u(), None)
            .unwrap()
            .wait(WAIT)
            .err(),
        Some(Error::Denied)
    );
    // 3. Pin an independent reader during q.checkpoint so reader_age & WAL fields populate.
    let (pin_tx, pin_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let reader_parked = Arc::new(AtomicBool::new(false));
    let reader_parked_c = Arc::clone(&reader_parked);
    let dir_r = dom.dir.clone();
    let once = Arc::new(AtomicUsize::new(0));
    let once_c = Arc::clone(&once);
    let reader = std::thread::spawn(move || {
        probe::observe(move |stage| {
            if stage == "snapshot_read" && once_c.fetch_add(1, SeqCst) == 0 {
                reader_parked_c.store(true, SeqCst);
                pin_tx.send(()).expect("complete_report pin notify");
                rel_rx
                    .recv_timeout(WAIT)
                    .expect("complete_report reader must stay parked until release");
                reader_parked_c.store(false, SeqCst);
            }
        });
        let res = Store::snapshot(&dir_r);
        probe::observe(|_| {});
        res
    });
    pin_rx.recv_timeout(WAIT).expect("reader pinned");
    let _ = q.checkpoint(WAIT).expect("checkpoint with pinned reader");
    assert!(
        reader_parked.load(SeqCst),
        "complete_report: reader must remain parked during checkpoint"
    );
    rel_tx.send(()).expect("complete_report release reader");
    reader.join().unwrap().expect("reader done");
    assert!(
        !reader_parked.load(SeqCst),
        "complete_report: reader resumed after release"
    );
    let _ = q.probe(WAIT).expect("probe");

    // Poll briefly for background trace worker to flush batch_bytes.
    let dl = Instant::now() + Duration::from_secs(2);
    let mut rep = q.diagnose(&dom.creds.g, None, 128).expect("diagnose");
    while field(&rep, "batch_bytes").value.is_none() && Instant::now() < dl {
        std::thread::sleep(Duration::from_millis(15));
        rep = q.diagnose(&dom.creds.g, None, 128).expect("diagnose");
    }
    (dom, q, rep)
}

// ===================================================================== b30

#[test]
fn t13_05_wal_progress_b30_status_new_domain_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_new_domain_none_c_normal_wp04";
    let ws = workspace();
    let fresh = ws.path().join("fresh");
    let st = inspect_start(&fresh, StartMode::New);
    assert_eq!(st.mode, StartMode::New, "{V}: mode");
    assert!(
        !st.ready && st.error.is_none() && st.status.is_none(),
        "{V}: {st:?}"
    );
    assert!(
        !fresh.exists(),
        "{V}: inspect_start must not initialize directory"
    );
    let (dom, _s0) = Domain::new();
    let occupied = inspect_start(&dom.dir, StartMode::New);
    assert_eq!(
        occupied.error,
        Some(Error::Domain),
        "{V}: non-empty dir rejected for New"
    );
}

#[test]
fn t13_05_wal_progress_b30_status_reopen_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_reopen_none_c_normal_wp04";
    let (dom, s0) = Domain::new();
    let pre = inspect_start(&dom.dir, StartMode::Reopen);
    assert_eq!(pre.mode, StartMode::Reopen, "{V}: mode");
    assert!(
        !pre.ready,
        "{V}: inspect_start never claims ready without Queue::open"
    );
    assert_eq!(pre.error, None, "{V}: no preflight error");
    assert_eq!(
        pre.status.as_ref().map(|s| &s.domain_id),
        Some(&s0.domain_id),
        "{V}: domain_id"
    );
    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open confirms reopen");
    let ctl = q.control();
    assert!(
        ctl.ready && ctl.phase == Phase::Ready && ctl.version == 1,
        "{V}: Queue ready"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b30_status_upgrade_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_upgrade_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let st = inspect_start(&dom.dir, StartMode::Upgrade);
    assert_eq!(st.mode, StartMode::Upgrade, "{V}: mode");
    assert!(
        !st.ready && st.status.is_some(),
        "{V}: upgrade preflight never ready"
    );
}

#[test]
fn t13_05_wal_progress_b30_status_offline_restore_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_offline_restore_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let st = inspect_start(&dom.dir, StartMode::OfflineRestore);
    assert_eq!(st.mode, StartMode::OfflineRestore, "{V}: mode");
    assert!(
        !st.ready && st.status.is_some(),
        "{V}: offline restore never ready"
    );
}

#[test]
fn t13_05_wal_progress_b30_status_lock_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_lock_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let holder = Store::open(&dom.dir).expect("holder acquires lock");
    assert_eq!(
        Queue::open(&dom.dir, Config::default()).err(),
        Some(Error::Busy),
        "{V}: Queue::open fails Busy when lock held"
    );
    drop(holder);
    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open after release");
    assert!(q.control().ready, "{V}: ready after holder released");
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b30_status_pointer_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_pointer_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let orig = fs::read(dom.path("active")).unwrap();
    rewrite_keep_mode(&dom.path("active"), b"{corrupt");
    let pre = inspect_start(&dom.dir, StartMode::Reopen);
    assert!(
        !pre.ready && pre.error == Some(Error::Domain),
        "{V}: preflight {pre:?}"
    );
    assert_eq!(
        Queue::open(&dom.dir, Config::default()).err(),
        Some(Error::Domain),
        "{V}: Queue::open"
    );
    rewrite_keep_mode(&dom.path("active"), &orig);
    Queue::open(&dom.dir, Config::default())
        .unwrap()
        .stop(WAIT)
        .unwrap();
}

#[test]
fn t13_05_wal_progress_b30_status_format_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_format_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let orig = fs::read(dom.path("active")).unwrap();
    let mut v: serde_json::Value = serde_json::from_slice(&orig).unwrap();
    // v3 (formerly WP05 v2): the writer floor is 3, so `supported + 1` keeps
    // this a real incompatible format instead of the writable value.
    let floor = v["writer_floor"].as_u64().unwrap();
    assert_eq!(floor, 3, "{V}: v3 writer_floor control");
    v["writer_floor"] = serde_json::json!(floor + 1);
    rewrite_keep_mode(&dom.path("active"), &serde_json::to_vec(&v).unwrap());
    let pre = inspect_start(&dom.dir, StartMode::Reopen);
    assert!(
        !pre.ready && pre.error == Some(Error::Domain),
        "{V}: incompatible format"
    );
    assert_eq!(
        Queue::open(&dom.dir, Config::default()).err(),
        Some(Error::Domain),
        "{V}: Queue::open"
    );
    rewrite_keep_mode(&dom.path("active"), &orig);
    Queue::open(&dom.dir, Config::default())
        .unwrap()
        .stop(WAIT)
        .unwrap();
}

#[test]
fn t13_05_wal_progress_b30_status_wal_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_wal_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let wal = dom.path("core.sqlite3-wal");
    fs::write(&wal, [0xDEu8; 32]).unwrap();
    assert_eq!(
        Queue::open(&dom.dir, Config::default()).err(),
        Some(Error::Domain),
        "{V}: bad WAL"
    );
    fs::remove_file(&wal).unwrap();
    Queue::open(&dom.dir, Config::default())
        .unwrap()
        .stop(WAIT)
        .unwrap();
}

#[test]
fn t13_05_wal_progress_b30_status_tables_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_tables_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let db = dom.path("core.sqlite3");
    let orig = fs::read(&db).unwrap();
    let mut bad = orig.clone();
    for b in &mut bad[4096..4224] {
        *b ^= 0xFF;
    }
    rewrite_keep_mode(&db, &bad);
    let pre = inspect_start(&dom.dir, StartMode::Reopen);
    assert!(
        !pre.ready && pre.error.is_some(),
        "{V}: corrupt tables/db preflight"
    );
    assert!(
        Queue::open(&dom.dir, Config::default()).is_err(),
        "{V}: Queue::open refuses"
    );
    rewrite_keep_mode(&db, &orig);
    Queue::open(&dom.dir, Config::default())
        .unwrap()
        .stop(WAIT)
        .unwrap();
}

#[test]
fn t13_05_wal_progress_b30_status_known_missing_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_known_missing_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    fs::remove_file(dom.path("core.sqlite3")).unwrap();
    let pre = inspect_start(&dom.dir, StartMode::Reopen);
    assert!(
        !pre.ready && pre.error.is_some(),
        "{V}: preflight detects missing DB"
    );
    assert!(
        Queue::open(&dom.dir, Config::default()).is_err(),
        "{V}: Queue::open refuses"
    );
    assert!(
        !dom.path("core.sqlite3").exists(),
        "{V}: never recreate known missing DB"
    );
}

#[test]
fn t13_05_wal_progress_b30_status_withdrawal_unloaded_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_withdrawal_unloaded_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    // Commit and withdraw s, then reopen cold and verify withdrawals are loaded
    // before any read/dependent access is permitted.
    let src = {
        let store = Store::open(&dom.dir).unwrap();
        let r = store
            .authenticate(&dom.creds.p)
            .unwrap()
            .append(C, t(), None)
            .unwrap();
        let g = store.authenticate(&dom.creds.g).unwrap();
        let w_tok = g.issue_withdrawer().unwrap();
        g.set_withdraw(&w_tok, &r.source_id, true).unwrap();
        store
            .authenticate(&w_tok)
            .unwrap()
            .withdraw("w_b30", &r.source_id, 1, "b30 withdraw")
            .unwrap();
        r.source_id
    };
    let pre = inspect_start(&dom.dir, StartMode::Reopen);
    assert!(!pre.ready, "{V}: preflight never exposes business reads");
    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open loads withdrawals");
    assert_eq!(
        q.read(&dom.creds.p, &src, 0, 64, WAIT).err(),
        Some(Error::Denied),
        "{V}: withdrawn source blocked after cold open"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b30_status_tail_missing_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_tail_missing_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let r_orig = {
        let store = Store::open(&dom.dir).unwrap();
        let p = store.authenticate(&dom.creds.p).unwrap();
        let r = p.append(C, t(), None).unwrap();
        assert!(
            store.trace().flush(),
            "{V}: initial trace flush must succeed"
        );
        assert!(store.trace().rotate(), "{V}: rotate first evidence volume");
        p.append("c_tail_vol2", u(), None).unwrap();
        assert!(
            store.trace().flush(),
            "{V}: second trace flush must succeed"
        );
        r
    };
    // 1. Prove sealed evidence volumes exist on disk before removal.
    let obs_dir = dom.path("observations");
    assert!(
        obs_dir.is_dir(),
        "{V}: observations directory must exist after flush"
    );
    let before = crate::trace::catalog(&dom.dir).expect("catalog before tail removal");
    assert!(
        before.len() >= 2 && before.iter().all(|s| s.sealed),
        "{V}: expected >=2 sealed evidence volumes before removal, got {}",
        before.len()
    );

    // 2. Remove every tail volume without ignoring errors and prove volumes are gone.
    let mut removed = 0usize;
    for seg in &before {
        fs::remove_file(&seg.path)
            .unwrap_or_else(|e| panic!("{V}: remove_file {} failed: {e}", seg.path.display()));
        removed += 1;
    }
    assert_eq!(removed, before.len(), "{V}: all evidence volumes removed");
    let after_del = crate::trace::catalog(&dom.dir).expect("catalog after tail removal");
    assert!(
        after_del.is_empty(),
        "{V}: observation tail must be absent after removal, found {}",
        after_del.len()
    );

    // 3. Reopen: missing runtime observation tail must NOT block business open/writes/reads.
    //    Note (product gap): Queue::control().trace_impaired and Queue::diagnose() only flag
    //    active trace I/O impairment; deleted prior volumes are not surfaced as restricted
    //    state on ControlStatus/Report (nor is Trace Health::previous_unconfirmed exposed).
    let q = Queue::open(&dom.dir, Config::default())
        .unwrap_or_else(|e| panic!("{V}: Queue::open must succeed without trace tail: {e:?}"));
    assert!(
        q.control().ready && q.control().phase == Phase::Ready,
        "{V}: Queue ready"
    );
    let r = q
        .submit(Lane::Normal, &dom.creds.p, C_U, u(), None)
        .unwrap()
        .wait(WAIT)
        .unwrap_or_else(|e| panic!("{V}: business write must succeed: {e:?}"));
    assert_eq!(r.command_id, C_U, "{V}: new business key committed");
    assert_eq!(
        q.read(&dom.creds.p, &r_orig.source_id, 0, T_LEN, WAIT)
            .unwrap()
            .bytes,
        t().as_bytes(),
        "{V}: prior business record intact"
    );
    let rep = q
        .diagnose(&dom.creds.g, None, 32)
        .expect("diagnose available");
    assert_eq!(
        field(&rep, "ready").value.as_deref(),
        Some("true"),
        "{V}: diagnose ready"
    );
    q.stop(WAIT).unwrap();
    drop(q);

    // 4. Confirm new evidence volume is written after reopen.
    let reopened_vols = crate::trace::catalog(&dom.dir).expect("catalog after reopen");
    assert!(
        !reopened_vols.is_empty(),
        "{V}: new evidence volume written on reopen"
    );
}

#[test]
fn t13_05_wal_progress_b30_status_stop_clean_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b30_status_stop_clean_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).unwrap();
    let r = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), None)
        .unwrap()
        .wait(WAIT)
        .unwrap();
    q.stop(WAIT).expect("clean stop");
    assert_eq!(q.control().phase, Phase::Closed, "{V}: Closed");
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: receipt queryable"
    );
    drop(q);
    let q2 = Queue::open(&dom.dir, Config::default()).unwrap();
    assert!(
        !q2.control().prior_gap,
        "{V}: no prior_gap after clean stop"
    );
    assert_eq!(
        q2.read(&dom.creds.p, &r.source_id, 0, T_LEN, WAIT)
            .unwrap()
            .bytes,
        t().as_bytes()
    );
    q2.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b30_status_stop_timeout_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t13_05_wal_progress_b30_status_stop_timeout_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let armed = Arc::new(AtomicBool::new(true));
    let parked = Arc::new(AtomicBool::new(false));
    let parked_c = Arc::clone(&parked);
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "before_dispatch" && armed.swap(false, SeqCst) {
                parked_c.store(true, SeqCst);
                hit_tx.send(()).expect("notify before_dispatch");
                rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("b30 stop_timeout writer must stay parked until explicit release");
                parked_c.store(false, SeqCst);
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&dom.dir, cfg).unwrap();
    let tk = q.submit(Lane::Normal, &dom.creds.p, C, t(), None).unwrap();
    hit_rx.recv_timeout(WAIT).expect("before_dispatch");
    assert_eq!(
        q.stop(Duration::from_millis(30)),
        Err(Error::Unknown),
        "{V}: stop timeout Unknown"
    );
    assert_eq!(q.control().phase, Phase::Stopping, "{V}: still Stopping");
    assert_eq!(
        Store::open(&dom.dir).err(),
        Some(Error::Busy),
        "{V}: lock retained"
    );
    assert!(
        parked.load(SeqCst),
        "{V}: writer must still be parked after bounded timeout checks"
    );
    rel_tx.send(()).expect("release parked writer");
    let r = tk.wait(WAIT).unwrap();
    q.stop(WAIT).expect("drain completes");
    assert!(
        !parked.load(SeqCst),
        "{V}: writer resumed after explicit release"
    );
    assert_eq!(r.command_id, C);
}

// ===================================================================== b31

#[test]
fn t13_05_wal_progress_b31_supervisor_disabled_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b31_supervisor_disabled_none_c_normal_wp04";
    let mut sup = Supervisor::new(true, false, 100, false);
    assert_eq!(
        sup.snapshot(0).state,
        State::Disabled,
        "{V}: optional disabled starts Disabled"
    );
    // Required component cannot be disabled.
    let mut req = Supervisor::new(false, false, 100, false);
    assert_eq!(
        req.snapshot(0).state,
        State::Unknown,
        "{V}: required stays Unknown"
    );
    assert_eq!(
        req.update(10, Signal::Enabled(false)).state,
        State::Unknown,
        "{V}: required ignores disable"
    );
    // Optional disabled ignores probes until enabled.
    assert_eq!(
        sup.update(10, Signal::Probe(true)).state,
        State::Disabled,
        "{V}: probe ignored while disabled"
    );
}

#[test]
fn t13_05_wal_progress_b31_supervisor_enabled_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b31_supervisor_enabled_none_c_normal_wp04";
    let mut sup = Supervisor::new(true, false, 100, false);
    let s1 = sup.update(10, Signal::Enabled(true));
    assert_eq!(s1.state, State::Unknown, "{V}: enablement enters Unknown");
    assert_eq!(s1.reason, "enabled", "{V}: reason");
    let s2 = sup.update(20, Signal::Enabled(false));
    assert_eq!(s2.state, State::Disabled, "{V}: disable returns Disabled");
}

#[test]
fn t13_05_wal_progress_b31_supervisor_startup_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b31_supervisor_startup_none_c_normal_wp04";
    let sup = Supervisor::new(false, true, 100, false);
    let s = sup.snapshot(0);
    assert_eq!(
        (s.state, s.reason, s.epoch),
        (State::Unknown, "startup", 1),
        "{V}: startup Unknown"
    );
}

#[test]
fn t13_05_wal_progress_b31_supervisor_fresh_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b31_supervisor_fresh_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    let s = sup.update(50, Signal::Probe(true));
    assert_eq!(
        (s.state, s.observed_at, s.valid_until),
        (State::Healthy, 50, 150),
        "{V}: Healthy"
    );
    // One tick before expiry (half-open [50, 150)): still fresh Healthy.
    assert_eq!(
        sup.snapshot(149).state,
        State::Healthy,
        "{V}: valid at valid_until - 1"
    );
}

#[test]
fn t13_05_wal_progress_b31_supervisor_expired_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b31_supervisor_expired_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    let s = sup.update(50, Signal::Probe(true));
    let exp = sup.snapshot(150);
    assert_eq!(
        exp.state,
        State::Unknown,
        "{V}: expired at exact valid_until (half-open)"
    );
    assert_eq!(exp.reason, "expired", "{V}: reason expired");
    assert!(exp.epoch > s.epoch, "{V}: epoch bumped on expiry");
}

#[test]
fn t13_05_wal_progress_b31_supervisor_probe_ok_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b31_supervisor_probe_ok_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    let s = sup.update(10, Signal::Probe(true));
    assert_eq!(
        (s.state, s.reason),
        (State::Healthy, "probe_ok"),
        "{V}: first pass Healthy"
    );
}

#[test]
fn t13_05_wal_progress_b31_supervisor_probe_pending_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b31_supervisor_probe_pending_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    let s = sup.update(10, Signal::Probe(false));
    assert_eq!(
        (s.state, s.reason),
        (State::Unknown, "probe_pending"),
        "{V}: pending stays Unknown"
    );
}

#[test]
fn t13_05_wal_progress_b31_supervisor_prior_fault_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b31_supervisor_prior_fault_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, true);
    assert_eq!(
        sup.snapshot(0).state,
        State::Unknown,
        "{V}: starts Unknown with prior fault"
    );
    let s1 = sup.update(10, Signal::Probe(true));
    assert_eq!(
        s1.state,
        State::Recovering,
        "{V}: probe alone enters Recovering, not Healthy"
    );
    let s2 = sup.update(
        20,
        Signal::Actual {
            success: true,
            backlog: false,
            advanced: true,
        },
    );
    assert_eq!(
        (s2.state, s2.recoveries),
        (State::Healthy, 1),
        "{V}: cleared only after Actual"
    );
}

#[test]
fn t13_05_wal_progress_b31_supervisor_restart_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b31_supervisor_restart_none_c_normal_wp04";
    let ws = workspace();
    let marker = ws.path().join("sup.health");
    let mut sup1 = Supervisor::new(false, true, 100, false);
    sup1.update(10, Signal::Hard);
    sup1.persist(&marker).expect("persist fault marker");
    let mut sup2 = Supervisor::restore(&marker, 100).expect("restore after restart");
    assert_ne!(
        sup1.snapshot(10).boot,
        sup2.snapshot(0).boot,
        "{V}: restart changes boot id"
    );
    assert_eq!(
        sup2.snapshot(0).state,
        State::Unknown,
        "{V}: restored starts Unknown"
    );
    assert_eq!(
        sup2.update(10, Signal::Probe(true)).state,
        State::Recovering,
        "{V}: restored prior fault requires revalidation"
    );
}

// ===================================================================== b32

#[test]
fn t13_05_wal_progress_b32_supervisor_normal_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_normal_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    assert_eq!(
        sup.update(10, Signal::Probe(true)).state,
        State::Healthy,
        "{V}: healthy baseline"
    );
}

#[test]
fn t13_05_wal_progress_b32_supervisor_hard_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_hard_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    sup.update(10, Signal::Probe(true));
    let s = sup.update(20, Signal::Hard);
    assert_eq!(
        (s.state, s.reason),
        (State::Degraded, "hard_failure"),
        "{V}: hard degrades"
    );
}

#[test]
fn t13_05_wal_progress_b32_supervisor_retry_left_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_retry_left_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    sup.update(10, Signal::Probe(true));
    let s = sup.update(20, Signal::Retry { remaining: 1 });
    assert_eq!(
        (s.state, s.reason),
        (State::Healthy, "retry_left"),
        "{V}: remaining=1 not Degraded"
    );
}

#[test]
fn t13_05_wal_progress_b32_supervisor_retry_exhausted_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_retry_exhausted_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    sup.update(10, Signal::Probe(true));
    let s = sup.update(20, Signal::Retry { remaining: 0 });
    assert_eq!(
        (s.state, s.reason),
        (State::Degraded, "retry_exhausted"),
        "{V}: remaining=0 Degraded"
    );
}

#[test]
fn t13_05_wal_progress_b32_supervisor_just_before_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_just_before_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    sup.update(10, Signal::Probe(true));
    let s = sup.update(
        20,
        Signal::Lag {
            elapsed_ms: 99,
            limit_ms: 100,
            advanced: false,
        },
    );
    assert_eq!(s.state, State::Healthy, "{V}: limit-1 not over deadline");
}

#[test]
fn t13_05_wal_progress_b32_supervisor_deadline_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_deadline_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    sup.update(10, Signal::Probe(true));
    let s = sup.update(
        20,
        Signal::Lag {
            elapsed_ms: 100,
            limit_ms: 100,
            advanced: false,
        },
    );
    assert_eq!(
        s.state,
        State::Healthy,
        "{V}: equality is not beyond deadline"
    );
}

#[test]
fn t13_05_wal_progress_b32_supervisor_over_deadline_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_over_deadline_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    sup.update(10, Signal::Probe(true));
    let s = sup.update(
        20,
        Signal::Lag {
            elapsed_ms: 101,
            limit_ms: 100,
            advanced: false,
        },
    );
    assert_eq!(
        (s.state, s.reason),
        (State::Degraded, "over_deadline"),
        "{V}: limit+1 degrades"
    );
}

#[test]
fn t13_05_wal_progress_b32_supervisor_progressing_lag_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_progressing_lag_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    sup.update(10, Signal::Probe(true));
    let s = sup.update(
        20,
        Signal::Lag {
            elapsed_ms: 500,
            limit_ms: 100,
            advanced: true,
        },
    );
    assert_eq!(
        (s.state, s.reason),
        (State::Healthy, "progressing"),
        "{V}: progressing lag stays Healthy"
    );
}

#[test]
fn t13_05_wal_progress_b32_supervisor_transient_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_transient_none_c_normal_wp04";
    let mut sup = Supervisor::new(false, true, 100, false);
    sup.update(10, Signal::Probe(true));
    let s1 = sup.update(20, Signal::Retry { remaining: 2 });
    assert_eq!(
        s1.state,
        State::Healthy,
        "{V}: transient error with retries left stays Healthy"
    );
    let s2 = sup.update(30, Signal::Probe(true));
    assert_eq!(s2.state, State::Healthy, "{V}: remains Healthy after probe");
}

#[test]
fn t13_05_wal_progress_b32_supervisor_persisted_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_persisted_none_c_normal_wp04";
    let ws = workspace();
    let path = ws.path().join("fault.marker");
    let mut sup = Supervisor::new(false, true, 100, false);
    sup.update(10, Signal::Hard);
    sup.persist(&path).expect("persist");
    let restored = Supervisor::restore(&path, 100).expect("restore");
    assert_eq!(
        restored.snapshot(0).reason,
        "hard_failure",
        "{V}: persisted cause preserved"
    );
}

#[test]
fn t13_05_wal_progress_b32_supervisor_volatile_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_volatile_none_c_normal_wp04";
    let ws = workspace();
    let bad_path = ws.path().join("nonexistent_dir").join("fault.marker");
    let mut sup = Supervisor::new(false, true, 100, false);
    sup.update(10, Signal::Hard);
    assert!(
        sup.persist(&bad_path).is_err(),
        "{V}: persist to missing dir fails"
    );
    // In-memory fault remains visible despite persist failure.
    assert_eq!(
        sup.snapshot(20).state,
        State::Degraded,
        "{V}: volatile fault kept in memory"
    );
}

// b32.4 paired control: identical elapsed_ms=101, limit_ms=100, toggling only `advanced`.
// Original progressing_lag (500) and over_deadline (101) tests above are retained intact.
// Note: `Signal` is an enum dispatch, so the deadline guard is unevaluated when `advanced == true`;
// hard failure and retry exhaustion cannot be combined into a single `Signal` call (kept constrained).
#[test]
fn t13_05_wal_progress_b32_supervisor_pair_lag_elapsed_101_sub01_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_pair_lag_elapsed_101_sub01_wp04";
    let mut sup_stalled = Supervisor::new(false, true, 100, false);
    let mut sup_prog = Supervisor::new(false, true, 100, false);

    let b0_s = sup_stalled.snapshot(0);
    let b0_p = sup_prog.snapshot(0);
    assert_eq!(
        (b0_s.state, b0_s.reason, b0_s.epoch, b0_s.recoveries),
        (State::Unknown, "startup", 1, 0),
        "{V}: stalled baseline"
    );
    assert_eq!(
        (b0_p.state, b0_p.reason, b0_p.epoch, b0_p.recoveries),
        (State::Unknown, "startup", 1, 0),
        "{V}: progressing baseline"
    );

    let p_s = sup_stalled.update(10, Signal::Probe(true));
    let p_p = sup_prog.update(10, Signal::Probe(true));
    assert_eq!(
        (
            p_s.state,
            p_s.reason,
            p_s.epoch,
            p_s.observed_at,
            p_s.valid_until
        ),
        (State::Healthy, "probe_ok", 2, 10, 110),
        "{V}: stalled probe"
    );
    assert_eq!(
        (
            p_p.state,
            p_p.reason,
            p_p.epoch,
            p_p.observed_at,
            p_p.valid_until
        ),
        (State::Healthy, "probe_ok", 2, 10, 110),
        "{V}: progressing probe"
    );

    let out_s = sup_stalled.update(
        20,
        Signal::Lag {
            elapsed_ms: 101,
            limit_ms: 100,
            advanced: false,
        },
    );
    let out_p = sup_prog.update(
        20,
        Signal::Lag {
            elapsed_ms: 101,
            limit_ms: 100,
            advanced: true,
        },
    );
    assert_eq!(
        (
            out_s.state,
            out_s.reason,
            out_s.epoch,
            out_s.observed_at,
            out_s.valid_until
        ),
        (State::Degraded, "over_deadline", 3, 20, 120),
        "{V}: stalled lag at 101 degrades"
    );
    assert_eq!(
        (
            out_p.state,
            out_p.reason,
            out_p.epoch,
            out_p.observed_at,
            out_p.valid_until
        ),
        (State::Healthy, "progressing", 2, 20, 110),
        "{V}: progressing lag at 101 stays Healthy without renewing lease"
    );
}

// ===================================================================== b33

fn degraded_sup() -> Supervisor {
    let mut sup = Supervisor::new(false, true, 100, false);
    sup.update(10, Signal::Probe(true));
    sup.update(20, Signal::Hard);
    assert_eq!(sup.snapshot(20).state, State::Degraded);
    sup
}

#[test]
fn t13_05_wal_progress_b33_supervisor_probe_fail_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b33_supervisor_probe_fail_none_c_normal_wp04";
    let mut sup = degraded_sup();
    let s = sup.update(30, Signal::Probe(false));
    assert_eq!(
        (s.state, s.reason),
        (State::Degraded, "probe_failed"),
        "{V}: failed probe stays Degraded"
    );
}

#[test]
fn t13_05_wal_progress_b33_supervisor_probe_pass_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b33_supervisor_probe_pass_none_c_normal_wp04";
    let mut sup = degraded_sup();
    let s = sup.update(30, Signal::Probe(true));
    assert_eq!(
        s.state,
        State::Recovering,
        "{V}: probe pass reaches Recovering only, never Healthy"
    );
    assert_eq!(s.recoveries, 0, "{V}: recoveries not incremented yet");
}

#[test]
fn t13_05_wal_progress_b33_supervisor_actual_failed_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b33_supervisor_actual_failed_none_c_normal_wp04";
    let mut sup = degraded_sup();
    sup.update(30, Signal::Probe(true));
    let s = sup.update(
        40,
        Signal::Actual {
            success: false,
            backlog: false,
            advanced: false,
        },
    );
    assert_eq!(
        (s.state, s.reason),
        (State::Degraded, "actual_failed"),
        "{V}: failed actual relapses"
    );
}

#[test]
fn t13_05_wal_progress_b33_supervisor_backlog_zero_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b33_supervisor_backlog_zero_none_c_normal_wp04";
    let mut sup = degraded_sup();
    sup.update(30, Signal::Probe(true));
    let s = sup.update(
        40,
        Signal::Actual {
            success: true,
            backlog: false,
            advanced: false,
        },
    );
    assert_eq!(
        (s.state, s.recoveries),
        (State::Healthy, 1),
        "{V}: backlog=0 + actual success -> Healthy"
    );
}

#[test]
fn t13_05_wal_progress_b33_supervisor_backlog_one_stalled_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b33_supervisor_backlog_one_stalled_none_c_normal_wp04";
    let mut sup = degraded_sup();
    sup.update(30, Signal::Probe(true));
    let s = sup.update(
        40,
        Signal::Actual {
            success: true,
            backlog: true,
            advanced: false,
        },
    );
    assert_eq!(
        s.state,
        State::Recovering,
        "{V}: backlog with no advancement stays Recovering"
    );
    assert_eq!(s.recoveries, 0, "{V}: recoveries stays 0");
}

#[test]
fn t13_05_wal_progress_b33_supervisor_backlog_one_advanced_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b33_supervisor_backlog_one_advanced_none_c_normal_wp04";
    // 1. Unit state-machine check on Supervisor.
    let mut sup = degraded_sup();
    sup.update(30, Signal::Probe(true));
    let s = sup.update(
        40,
        Signal::Actual {
            success: true,
            backlog: true,
            advanced: true,
        },
    );
    assert_eq!(
        (s.state, s.recoveries),
        (State::Healthy, 1),
        "{V}: backlog advanced -> Healthy"
    );

    // 2. End-to-end per-object damaged read -> repair -> Recovering -> authorized nonempty page -> Healthy,
    //    plus negative control for undeclared optional attachment.
    let (dom, _s0) = Domain::new();
    let (foreign, _f0) = Domain::new();
    let bk_dir = dom.ws.path().join("backup_good");
    let fk_dir = foreign.ws.path().join("backup_foreign");
    let (r_s, r_u) = {
        let store = Store::open(&dom.dir).unwrap();
        let p = store.authenticate(&dom.creds.p).unwrap();
        let r_s = p.append(C, t(), None).unwrap();
        let r_u = p.append(C_U, u(), None).unwrap();
        let _ = store.backup(&bk_dir).unwrap();
        (r_s, r_u)
    };
    {
        let fs_store = Store::open(&foreign.dir).unwrap();
        fs_store
            .authenticate(&foreign.creds.p)
            .unwrap()
            .append(C, t(), None)
            .unwrap();
        let _ = fs_store.backup(&fk_dir).unwrap();
    }
    let good_bk = Arc::new(Backup::open(&bk_dir).unwrap());
    let foreign_bk = Arc::new(Backup::open(&fk_dir).unwrap());

    // Damage s's CAS file while Store is closed.
    let digest_t = sha_hex(t().as_bytes());
    let obj_path = dom.path("objects").join(&digest_t[..2]).join(&digest_t);
    let obj_path = if obj_path.exists() {
        obj_path
    } else {
        dom.path("objects").join(&digest_t)
    };
    fs::remove_file(&obj_path).expect("remove s object file to induce MissingObject");

    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open");
    assert_eq!(
        q.object_health(&dom.creds.p, &r_s.source_id, false).err(),
        Some(Error::Denied)
    );
    assert!(
        q.object_health(&dom.creds.g, &r_s.source_id, false)
            .unwrap()
            .is_none()
    );

    // Negative control: undeclared optional attachment on u returns MissingObject
    // but never registers a damaged object in object_health.
    assert_eq!(
        q.read_binary(&dom.creds.p, &r_u.source_id, 0, 64, WAIT)
            .err(),
        Some(Error::MissingObject)
    );
    assert!(
        q.object_health(&dom.creds.g, &r_u.source_id, true)
            .unwrap()
            .is_none(),
        "{V}: undeclared attachment not damaged"
    );
    assert_eq!(
        q.read_binary(&dom.creds.q, &r_u.source_id, 0, 64, WAIT)
            .err(),
        Some(Error::Denied)
    );

    // Damaged read on s -> MissingObject, object_health Degraded, unrelated u intact.
    assert_eq!(
        q.read(&dom.creds.p, &r_s.source_id, 0, 256, WAIT).err(),
        Some(Error::MissingObject)
    );
    let oh1 = q
        .object_health(&dom.creds.g, &r_s.source_id, false)
        .unwrap()
        .expect("fault tracked");
    assert_eq!(
        (oh1.cause, oh1.health.state),
        ("missing_object", State::Degraded),
        "{V}: Degraded"
    );
    assert_eq!(
        q.read(&dom.creds.p, &r_u.source_id, 0, 64, WAIT)
            .unwrap()
            .bytes,
        u().as_bytes(),
        "{V}: u intact"
    );

    // Wrong (foreign) repair never clears fault.
    assert!(
        q.repair(
            &dom.creds.p,
            Arc::clone(&foreign_bk),
            &r_s.source_id,
            false,
            WAIT
        )
        .is_err()
    );
    assert_eq!(
        q.object_health(&dom.creds.g, &r_s.source_id, false)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Degraded,
        "{V}: wrong repair keeps Degraded"
    );

    // Good repair -> Recovering only; denied read or empty EOF page does NOT clear.
    q.repair(
        &dom.creds.p,
        Arc::clone(&good_bk),
        &r_s.source_id,
        false,
        WAIT,
    )
    .expect("good repair");
    let oh2 = q
        .object_health(&dom.creds.g, &r_s.source_id, false)
        .unwrap()
        .unwrap();
    assert_eq!(
        (oh2.health.state, oh2.health.recoveries),
        (State::Recovering, 0),
        "{V}: Recovering"
    );
    assert_eq!(
        q.read(&dom.creds.q, &r_s.source_id, 0, 256, WAIT).err(),
        Some(Error::Denied)
    );
    let eof = q
        .read(&dom.creds.p, &r_s.source_id, T_LEN, 3, WAIT)
        .expect("empty EOF");
    assert!(eof.bytes.is_empty() && eof.done);
    assert_eq!(
        q.object_health(&dom.creds.g, &r_s.source_id, false)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Recovering,
        "{V}: empty EOF does not clear Recovering"
    );

    // Authorized nonempty read transitions to Healthy & increments recoveries; read all 600 bytes.
    let mut assembled = Vec::new();
    let mut off = 0usize;
    loop {
        let pg = q
            .read(&dom.creds.p, &r_s.source_id, off, 256, WAIT)
            .expect("read repaired page");
        assert_eq!((pg.length, pg.digest.as_str()), (T_LEN, digest_t.as_str()));
        assembled.extend_from_slice(&pg.bytes);
        match pg.next {
            Some(n) if !pg.done => off = n,
            _ => break,
        }
    }
    assert_eq!(assembled, t().as_bytes(), "{V}: full 600 bytes verified");
    let oh3 = q
        .object_health(&dom.creds.g, &r_s.source_id, false)
        .unwrap()
        .unwrap();
    assert_eq!(
        (oh3.health.state, oh3.health.recoveries),
        (State::Healthy, 1),
        "{V}: Healthy after nonempty read"
    );

    let rep = q.diagnose(&dom.creds.g, None, 128).unwrap();
    assert!(
        rep.incidents
            .iter()
            .any(|i| i.component == Component::Reader
                && i.category == Category::Failure
                && i.object == oh3.object),
        "{V}: Reader Failure incident matching object"
    );
    assert!(
        rep.incidents
            .iter()
            .any(|i| i.component == Component::Reader
                && i.category == Category::Recovery
                && i.object == oh3.object),
        "{V}: Reader Recovery incident matching object"
    );
    q.stop(WAIT).unwrap();
    drop(q);

    // Cleared fault is absent on next cold boot.
    let q2 = Queue::open(&dom.dir, Config::default()).unwrap();
    assert!(
        q2.object_health(&dom.creds.g, &r_s.source_id, false)
            .unwrap()
            .is_none(),
        "{V}: cleared fault absent after restart"
    );
    q2.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b33_supervisor_relapse_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b33_supervisor_relapse_none_c_normal_wp04";
    let mut sup = degraded_sup();
    sup.update(30, Signal::Probe(true));
    assert_eq!(sup.snapshot(30).state, State::Recovering);
    let s = sup.update(40, Signal::Hard);
    assert_eq!(s.state, State::Degraded, "{V}: relapse returns Degraded");
    assert_eq!(s.recoveries, 0, "{V}: no recovery counted on relapse");
}

// b33.2 paired controls: isolate `Signal::Actual.success` from identical Recovering baselines.
// Scope notes:
// - b33.1 (`probe_pass` vs `probe_fail`) and b33.5 (`backlog_one_advanced` vs `relapse`) remain intact above.
// - b33.3 keeps local `Supervisor::update` advance distinct from end-to-end `Queue::read`/`repair`.
// - b33.4 short-circuits `advanced` when `backlog == false` (`!backlog || advanced`).
// - No fabricated processing batches, read receipts, watermarks, or health events.
fn recovering_sup_at_30(variant: &str) -> Supervisor {
    let mut sup = Supervisor::new(false, true, 100, false);
    assert_eq!(
        sup.update(10, Signal::Probe(true)).state,
        State::Healthy,
        "{variant}: probe ok at 10"
    );
    assert_eq!(
        sup.update(20, Signal::Hard).state,
        State::Degraded,
        "{variant}: hard fault at 20"
    );
    let s = sup.update(30, Signal::Probe(true));
    assert_eq!(
        (
            s.state,
            s.reason,
            s.epoch,
            s.observed_at,
            s.valid_until,
            s.recoveries
        ),
        (State::Recovering, "verify_actual", 4, 30, 130, 0),
        "{variant}: probe pass at 30 enters Recovering only"
    );
    sup
}

#[test]
fn t13_05_wal_progress_b33_supervisor_pair_actual_success_backlog_adv_sub01_wp04() {
    const V: &str = "t13_05_wal_progress_b33_supervisor_pair_actual_success_backlog_adv_sub01_wp04";
    let mut sup_ok = recovering_sup_at_30(V);
    let mut sup_fail = recovering_sup_at_30(V);
    let ok = sup_ok.update(
        40,
        Signal::Actual {
            success: true,
            backlog: true,
            advanced: true,
        },
    );
    let fail = sup_fail.update(
        40,
        Signal::Actual {
            success: false,
            backlog: true,
            advanced: true,
        },
    );
    assert_eq!(
        (
            ok.state,
            ok.reason,
            ok.epoch,
            ok.observed_at,
            ok.valid_until,
            ok.recoveries
        ),
        (State::Healthy, "recovered", 5, 40, 130, 1),
        "{V}: actual success with backlog+advanced recovers"
    );
    assert_eq!(
        (
            fail.state,
            fail.reason,
            fail.epoch,
            fail.observed_at,
            fail.valid_until,
            fail.recoveries
        ),
        (State::Degraded, "actual_failed", 5, 40, 140, 0),
        "{V}: actual failure with backlog+advanced degrades"
    );
}

// Closest legal pair without assuming `advanced: true` on a failed actual read.
#[test]
fn t13_05_wal_progress_b33_supervisor_pair_actual_success_idle_sub02_wp04() {
    const V: &str = "t13_05_wal_progress_b33_supervisor_pair_actual_success_idle_sub02_wp04";
    let mut sup_ok = recovering_sup_at_30(V);
    let mut sup_fail = recovering_sup_at_30(V);
    let ok = sup_ok.update(
        40,
        Signal::Actual {
            success: true,
            backlog: false,
            advanced: false,
        },
    );
    let fail = sup_fail.update(
        40,
        Signal::Actual {
            success: false,
            backlog: false,
            advanced: false,
        },
    );
    assert_eq!(
        (
            ok.state,
            ok.reason,
            ok.epoch,
            ok.observed_at,
            ok.valid_until,
            ok.recoveries
        ),
        (State::Healthy, "recovered", 5, 40, 130, 1),
        "{V}: actual success with backlog=false, advanced=false recovers"
    );
    assert_eq!(
        (
            fail.state,
            fail.reason,
            fail.epoch,
            fail.observed_at,
            fail.valid_until,
            fail.recoveries
        ),
        (State::Degraded, "actual_failed", 5, 40, 140, 0),
        "{V}: actual failure with backlog=false, advanced=false degrades"
    );
}

// ===================================================================== Supervisor edge transitions (WP04 #12)
// Uses normal `Supervisor::new`, `update`, and `snapshot` entry points with replayable clocks (ttl=100).
// Unreachable/unobservable notes:
// - `Supervisor.fault` is private; prior-fault retention across Disabled/Unknown/expiry is proved via
//   observable `update(t, Signal::Probe(true))` entering `Recovering` instead of `Healthy`.
// - End-to-end `Queue` component wiring is not exercised in these pure `Supervisor` transition controls.

#[test]
fn t13_05_wal_progress_b31_supervisor_edge_disable_reenable_sub01_wp04() {
    const V: &str = "t13_05_wal_progress_b31_supervisor_edge_disable_reenable_sub01_wp04";

    // Optional enabled from Healthy -> Disabled -> probe ignored -> re-enable Unknown -> Healthy (no fault).
    let mut sup_h = Supervisor::new(true, true, 100, false);
    let b = sup_h.snapshot(0);
    assert_eq!(
        (
            b.state,
            b.reason,
            b.epoch,
            b.observed_at,
            b.valid_until,
            b.recoveries
        ),
        (State::Unknown, "startup", 1, 0, 0, 0),
        "{V}: healthy path baseline"
    );
    let h1 = sup_h.update(10, Signal::Probe(true));
    assert_eq!(
        (
            h1.state,
            h1.reason,
            h1.epoch,
            h1.observed_at,
            h1.valid_until,
            h1.recoveries
        ),
        (State::Healthy, "probe_ok", 2, 10, 110, 0),
        "{V}: healthy pre"
    );
    let h2 = sup_h.update(20, Signal::Enabled(false));
    assert_eq!(
        (
            h2.state,
            h2.reason,
            h2.epoch,
            h2.observed_at,
            h2.valid_until,
            h2.recoveries
        ),
        (State::Disabled, "disabled", 3, 20, 110, 0),
        "{V}: healthy -> disabled"
    );
    let h3 = sup_h.update(30, Signal::Probe(true));
    assert_eq!(
        (
            h3.state,
            h3.reason,
            h3.epoch,
            h3.observed_at,
            h3.valid_until,
            h3.recoveries
        ),
        (State::Disabled, "disabled", 3, 30, 110, 0),
        "{V}: disabled ignores probe (from healthy)"
    );
    let h4 = sup_h.update(40, Signal::Enabled(true));
    assert_eq!(
        (
            h4.state,
            h4.reason,
            h4.epoch,
            h4.observed_at,
            h4.valid_until,
            h4.recoveries
        ),
        (State::Unknown, "enabled", 4, 40, 110, 0),
        "{V}: re-enable enters Unknown (from healthy)"
    );
    let h5 = sup_h.update(50, Signal::Probe(true));
    assert_eq!(
        (
            h5.state,
            h5.reason,
            h5.epoch,
            h5.observed_at,
            h5.valid_until,
            h5.recoveries
        ),
        (State::Healthy, "probe_ok", 5, 50, 150, 0),
        "{V}: no fault probe reaches Healthy"
    );

    // Optional enabled from Degraded -> Disabled -> probe ignored -> re-enable Unknown -> Recovering (fault retained).
    let mut sup_d = Supervisor::new(true, true, 100, false);
    assert_eq!(
        sup_d.update(10, Signal::Probe(true)).state,
        State::Healthy,
        "{V}: degraded path healthy"
    );
    let d1 = sup_d.update(20, Signal::Hard);
    assert_eq!(
        (
            d1.state,
            d1.reason,
            d1.epoch,
            d1.observed_at,
            d1.valid_until,
            d1.recoveries
        ),
        (State::Degraded, "hard_failure", 3, 20, 120, 0),
        "{V}: degraded pre"
    );
    let d2 = sup_d.update(30, Signal::Enabled(false));
    assert_eq!(
        (
            d2.state,
            d2.reason,
            d2.epoch,
            d2.observed_at,
            d2.valid_until,
            d2.recoveries
        ),
        (State::Disabled, "disabled", 4, 30, 120, 0),
        "{V}: degraded -> disabled"
    );
    let d3 = sup_d.update(40, Signal::Probe(true));
    assert_eq!(
        (
            d3.state,
            d3.reason,
            d3.epoch,
            d3.observed_at,
            d3.valid_until,
            d3.recoveries
        ),
        (State::Disabled, "disabled", 4, 40, 120, 0),
        "{V}: disabled ignores probe (from degraded)"
    );
    let d4 = sup_d.update(50, Signal::Enabled(true));
    assert_eq!(
        (
            d4.state,
            d4.reason,
            d4.epoch,
            d4.observed_at,
            d4.valid_until,
            d4.recoveries
        ),
        (State::Unknown, "enabled", 5, 50, 120, 0),
        "{V}: re-enable enters Unknown (from degraded)"
    );
    let d5 = sup_d.update(60, Signal::Probe(true));
    assert_eq!(
        (
            d5.state,
            d5.reason,
            d5.epoch,
            d5.observed_at,
            d5.valid_until,
            d5.recoveries
        ),
        (State::Recovering, "verify_actual", 6, 60, 160, 0),
        "{V}: unresolved fault probe must enter Recovering, never Healthy"
    );

    // Optional enabled from Recovering -> Disabled -> probe ignored -> re-enable Unknown -> Recovering (fault retained).
    let mut sup_r = Supervisor::new(true, true, 100, false);
    assert_eq!(
        sup_r.update(10, Signal::Probe(true)).state,
        State::Healthy,
        "{V}: recovering path healthy"
    );
    assert_eq!(
        sup_r.update(20, Signal::Hard).state,
        State::Degraded,
        "{V}: recovering path degraded"
    );
    let r1 = sup_r.update(30, Signal::Probe(true));
    assert_eq!(
        (
            r1.state,
            r1.reason,
            r1.epoch,
            r1.observed_at,
            r1.valid_until,
            r1.recoveries
        ),
        (State::Recovering, "verify_actual", 4, 30, 130, 0),
        "{V}: recovering pre"
    );
    let r2 = sup_r.update(40, Signal::Enabled(false));
    assert_eq!(
        (
            r2.state,
            r2.reason,
            r2.epoch,
            r2.observed_at,
            r2.valid_until,
            r2.recoveries
        ),
        (State::Disabled, "disabled", 5, 40, 130, 0),
        "{V}: recovering -> disabled"
    );
    let r3 = sup_r.update(50, Signal::Probe(true));
    assert_eq!(
        (
            r3.state,
            r3.reason,
            r3.epoch,
            r3.observed_at,
            r3.valid_until,
            r3.recoveries
        ),
        (State::Disabled, "disabled", 5, 50, 130, 0),
        "{V}: disabled ignores probe (from recovering)"
    );
    let r4 = sup_r.update(60, Signal::Enabled(true));
    assert_eq!(
        (
            r4.state,
            r4.reason,
            r4.epoch,
            r4.observed_at,
            r4.valid_until,
            r4.recoveries
        ),
        (State::Unknown, "enabled", 6, 60, 130, 0),
        "{V}: re-enable enters Unknown (from recovering)"
    );
    let r5 = sup_r.update(70, Signal::Probe(true));
    assert_eq!(
        (
            r5.state,
            r5.reason,
            r5.epoch,
            r5.observed_at,
            r5.valid_until,
            r5.recoveries
        ),
        (State::Recovering, "verify_actual", 7, 70, 170, 0),
        "{V}: unresolved fault probe must enter Recovering, never Healthy"
    );

    // Required component cannot be disabled from Healthy, Degraded, or Recovering.
    let mut req = Supervisor::new(false, true, 100, false);
    assert_eq!(
        req.update(10, Signal::Probe(true)).state,
        State::Healthy,
        "{V}: required healthy pre"
    );
    let q1 = req.update(15, Signal::Enabled(false));
    assert_eq!(
        (
            q1.state,
            q1.reason,
            q1.epoch,
            q1.observed_at,
            q1.valid_until,
            q1.recoveries
        ),
        (State::Healthy, "probe_ok", 2, 15, 110, 0),
        "{V}: required ignores disable from Healthy"
    );
    assert_eq!(
        req.update(20, Signal::Hard).state,
        State::Degraded,
        "{V}: required degraded pre"
    );
    let q2 = req.update(25, Signal::Enabled(false));
    assert_eq!(
        (
            q2.state,
            q2.reason,
            q2.epoch,
            q2.observed_at,
            q2.valid_until,
            q2.recoveries
        ),
        (State::Degraded, "hard_failure", 3, 25, 120, 0),
        "{V}: required ignores disable from Degraded"
    );
    assert_eq!(
        req.update(30, Signal::Probe(true)).state,
        State::Recovering,
        "{V}: required recovering pre"
    );
    let q3 = req.update(35, Signal::Enabled(false));
    assert_eq!(
        (
            q3.state,
            q3.reason,
            q3.epoch,
            q3.observed_at,
            q3.valid_until,
            q3.recoveries
        ),
        (State::Recovering, "verify_actual", 4, 35, 130, 0),
        "{V}: required ignores disable from Recovering"
    );
}

#[test]
fn t13_05_wal_progress_b32_supervisor_edge_healthy_probe_fail_vs_hard_sub01_wp04() {
    const V: &str = "t13_05_wal_progress_b32_supervisor_edge_healthy_probe_fail_vs_hard_sub01_wp04";

    // No prior fault, within TTL: Healthy + Probe(false) -> Unknown("probe_pending"), then Probe(true) -> Healthy.
    let mut sup_p = Supervisor::new(false, true, 100, false);
    let b0 = sup_p.snapshot(0);
    assert_eq!(
        (
            b0.state,
            b0.reason,
            b0.epoch,
            b0.observed_at,
            b0.valid_until,
            b0.recoveries
        ),
        (State::Unknown, "startup", 1, 0, 0, 0),
        "{V}: probe path baseline"
    );
    let p1 = sup_p.update(10, Signal::Probe(true));
    assert_eq!(
        (
            p1.state,
            p1.reason,
            p1.epoch,
            p1.observed_at,
            p1.valid_until,
            p1.recoveries
        ),
        (State::Healthy, "probe_ok", 2, 10, 110, 0),
        "{V}: first probe pass reaches Healthy"
    );
    let p2 = sup_p.update(20, Signal::Probe(false));
    assert_eq!(
        (
            p2.state,
            p2.reason,
            p2.epoch,
            p2.observed_at,
            p2.valid_until,
            p2.recoveries
        ),
        (State::Unknown, "probe_pending", 3, 20, 110, 0),
        "{V}: Healthy without fault + Probe(false) within TTL -> Unknown"
    );
    let p3 = sup_p.update(30, Signal::Probe(true));
    assert_eq!(
        (
            p3.state,
            p3.reason,
            p3.epoch,
            p3.observed_at,
            p3.valid_until,
            p3.recoveries
        ),
        (State::Healthy, "probe_ok", 4, 30, 130, 0),
        "{V}: subsequent Probe(true) returns Healthy without counting recovery"
    );

    // Control: fresh enabled Unknown without prior fault receiving Hard enters Degraded, recoveries stays 0.
    let mut sup_h = Supervisor::new(false, true, 100, false);
    let h0 = sup_h.snapshot(0);
    assert_eq!(
        (
            h0.state,
            h0.reason,
            h0.epoch,
            h0.observed_at,
            h0.valid_until,
            h0.recoveries
        ),
        (State::Unknown, "startup", 1, 0, 0, 0),
        "{V}: hard path baseline"
    );
    let h1 = sup_h.update(10, Signal::Hard);
    assert_eq!(
        (
            h1.state,
            h1.reason,
            h1.epoch,
            h1.observed_at,
            h1.valid_until,
            h1.recoveries
        ),
        (State::Degraded, "hard_failure", 2, 10, 110, 0),
        "{V}: Unknown + Hard -> Degraded with recoveries=0"
    );
}

#[test]
fn t13_05_wal_progress_b33_supervisor_edge_recovering_probes_backlog_sub03_wp04() {
    const V: &str = "t13_05_wal_progress_b33_supervisor_edge_recovering_probes_backlog_sub03_wp04";

    // Path A: multiple probes + stalled backlog keep Recovering; advancing actual clears fault once.
    let mut sup_rec = recovering_sup_at_30(V);
    let a1 = sup_rec.update(40, Signal::Probe(true));
    assert_eq!(
        (
            a1.state,
            a1.reason,
            a1.epoch,
            a1.observed_at,
            a1.valid_until,
            a1.recoveries
        ),
        (State::Recovering, "verify_actual", 4, 40, 140, 0),
        "{V}: repeat probe keeps Recovering and renews lease"
    );
    let a2 = sup_rec.update(
        50,
        Signal::Actual {
            success: true,
            backlog: true,
            advanced: false,
        },
    );
    assert_eq!(
        (
            a2.state,
            a2.reason,
            a2.epoch,
            a2.observed_at,
            a2.valid_until,
            a2.recoveries
        ),
        (State::Recovering, "verify_actual", 4, 50, 140, 0),
        "{V}: stalled backlog keeps Recovering"
    );
    let a3 = sup_rec.update(60, Signal::Probe(true));
    assert_eq!(
        (
            a3.state,
            a3.reason,
            a3.epoch,
            a3.observed_at,
            a3.valid_until,
            a3.recoveries
        ),
        (State::Recovering, "verify_actual", 4, 60, 160, 0),
        "{V}: third probe still keeps Recovering"
    );
    let a4 = sup_rec.update(
        70,
        Signal::Actual {
            success: true,
            backlog: true,
            advanced: true,
        },
    );
    assert_eq!(
        (
            a4.state,
            a4.reason,
            a4.epoch,
            a4.observed_at,
            a4.valid_until,
            a4.recoveries
        ),
        (State::Healthy, "recovered", 5, 70, 160, 1),
        "{V}: advancing actual transitions Healthy and increments recoveries once"
    );

    // Path B: stalled backlog then actual failure returns to Degraded, recoveries stays 0.
    let mut sup_err = recovering_sup_at_30(V);
    let b1 = sup_err.update(
        40,
        Signal::Actual {
            success: true,
            backlog: true,
            advanced: false,
        },
    );
    assert_eq!(
        (
            b1.state,
            b1.reason,
            b1.epoch,
            b1.observed_at,
            b1.valid_until,
            b1.recoveries
        ),
        (State::Recovering, "verify_actual", 4, 40, 130, 0),
        "{V}: stalled backlog pre-error"
    );
    let b2 = sup_err.update(
        50,
        Signal::Actual {
            success: false,
            backlog: true,
            advanced: false,
        },
    );
    assert_eq!(
        (
            b2.state,
            b2.reason,
            b2.epoch,
            b2.observed_at,
            b2.valid_until,
            b2.recoveries
        ),
        (State::Degraded, "actual_failed", 5, 50, 150, 0),
        "{V}: actual failure relapses to Degraded with recoveries=0"
    );

    // Path C: failed probe while Recovering with unresolved fault relapses to Degraded.
    let mut sup_pf = recovering_sup_at_30(V);
    let c1 = sup_pf.update(40, Signal::Probe(false));
    assert_eq!(
        (
            c1.state,
            c1.reason,
            c1.epoch,
            c1.observed_at,
            c1.valid_until,
            c1.recoveries
        ),
        (State::Degraded, "probe_failed", 5, 40, 140, 0),
        "{V}: failed probe from Recovering relapses to Degraded with recoveries=0"
    );
}

#[test]
fn t13_05_wal_progress_b31_supervisor_edge_expiry_projection_vs_update_sub02_wp04() {
    const V: &str =
        "t13_05_wal_progress_b31_supervisor_edge_expiry_projection_vs_update_sub02_wp04";

    // From Healthy (no fault): last valid tick -> Healthy; expiry tick -> projected Unknown; read-only check; update Probe(true) -> Healthy.
    let mut sup_h = Supervisor::new(false, true, 100, false);
    let h0 = sup_h.update(10, Signal::Probe(true));
    assert_eq!(
        (
            h0.state,
            h0.reason,
            h0.epoch,
            h0.observed_at,
            h0.valid_until,
            h0.recoveries
        ),
        (State::Healthy, "probe_ok", 2, 10, 110, 0),
        "{V}: healthy base"
    );
    let h_last = sup_h.snapshot(109);
    assert_eq!(
        (
            h_last.state,
            h_last.reason,
            h_last.epoch,
            h_last.observed_at,
            h_last.valid_until,
            h_last.recoveries
        ),
        (State::Healthy, "probe_ok", 2, 10, 110, 0),
        "{V}: healthy at valid_until-1"
    );
    let h_exp = sup_h.snapshot(110);
    assert_eq!(
        (
            h_exp.state,
            h_exp.reason,
            h_exp.epoch,
            h_exp.observed_at,
            h_exp.valid_until,
            h_exp.recoveries
        ),
        (State::Unknown, "expired", 3, 10, 110, 0),
        "{V}: healthy expired projection"
    );
    let h_ro = sup_h.snapshot(109);
    assert_eq!(
        (
            h_ro.state,
            h_ro.reason,
            h_ro.epoch,
            h_ro.observed_at,
            h_ro.valid_until,
            h_ro.recoveries
        ),
        (State::Healthy, "probe_ok", 2, 10, 110, 0),
        "{V}: snapshot(110) must not mutate stored healthy state"
    );
    let h_next = sup_h.update(110, Signal::Probe(true));
    assert_eq!(
        (
            h_next.state,
            h_next.reason,
            h_next.epoch,
            h_next.observed_at,
            h_next.valid_until,
            h_next.recoveries
        ),
        (State::Healthy, "probe_ok", 4, 110, 210, 0),
        "{V}: probe after expiry without fault returns Healthy"
    );

    // From Degraded (fault set): expiry projection must not clear fault; update Probe(true) -> Recovering.
    let mut sup_d = Supervisor::new(false, true, 100, false);
    assert_eq!(
        sup_d.update(10, Signal::Probe(true)).state,
        State::Healthy,
        "{V}: degraded expiry healthy"
    );
    let d0 = sup_d.update(20, Signal::Hard);
    assert_eq!(
        (
            d0.state,
            d0.reason,
            d0.epoch,
            d0.observed_at,
            d0.valid_until,
            d0.recoveries
        ),
        (State::Degraded, "hard_failure", 3, 20, 120, 0),
        "{V}: degraded base"
    );
    let d_last = sup_d.snapshot(119);
    assert_eq!(
        (
            d_last.state,
            d_last.reason,
            d_last.epoch,
            d_last.observed_at,
            d_last.valid_until,
            d_last.recoveries
        ),
        (State::Degraded, "hard_failure", 3, 20, 120, 0),
        "{V}: degraded at valid_until-1"
    );
    let d_exp = sup_d.snapshot(120);
    assert_eq!(
        (
            d_exp.state,
            d_exp.reason,
            d_exp.epoch,
            d_exp.observed_at,
            d_exp.valid_until,
            d_exp.recoveries
        ),
        (State::Unknown, "expired", 4, 20, 120, 0),
        "{V}: degraded expired projection"
    );
    let d_ro = sup_d.snapshot(119);
    assert_eq!(
        (
            d_ro.state,
            d_ro.reason,
            d_ro.epoch,
            d_ro.observed_at,
            d_ro.valid_until,
            d_ro.recoveries
        ),
        (State::Degraded, "hard_failure", 3, 20, 120, 0),
        "{V}: snapshot(120) must not mutate stored degraded state"
    );
    let d_next = sup_d.update(120, Signal::Probe(true));
    assert_eq!(
        (
            d_next.state,
            d_next.reason,
            d_next.epoch,
            d_next.observed_at,
            d_next.valid_until,
            d_next.recoveries
        ),
        (State::Recovering, "verify_actual", 5, 120, 220, 0),
        "{V}: probe after expiry with fault enters Recovering, recoveries=0"
    );

    // From Recovering (fault set): expiry projection must not clear fault; update Probe(true) -> Recovering.
    let mut sup_r = recovering_sup_at_30(V);
    let r_last = sup_r.snapshot(129);
    assert_eq!(
        (
            r_last.state,
            r_last.reason,
            r_last.epoch,
            r_last.observed_at,
            r_last.valid_until,
            r_last.recoveries
        ),
        (State::Recovering, "verify_actual", 4, 30, 130, 0),
        "{V}: recovering at valid_until-1"
    );
    let r_exp = sup_r.snapshot(130);
    assert_eq!(
        (
            r_exp.state,
            r_exp.reason,
            r_exp.epoch,
            r_exp.observed_at,
            r_exp.valid_until,
            r_exp.recoveries
        ),
        (State::Unknown, "expired", 5, 30, 130, 0),
        "{V}: recovering expired projection"
    );
    let r_ro = sup_r.snapshot(129);
    assert_eq!(
        (
            r_ro.state,
            r_ro.reason,
            r_ro.epoch,
            r_ro.observed_at,
            r_ro.valid_until,
            r_ro.recoveries
        ),
        (State::Recovering, "verify_actual", 4, 30, 130, 0),
        "{V}: snapshot(130) must not mutate stored recovering state"
    );
    let r_next = sup_r.update(130, Signal::Probe(true));
    assert_eq!(
        (
            r_next.state,
            r_next.reason,
            r_next.epoch,
            r_next.observed_at,
            r_next.valid_until,
            r_next.recoveries
        ),
        (State::Recovering, "verify_actual", 6, 130, 230, 0),
        "{V}: probe after expiry from Recovering with fault returns Recovering, recoveries=0"
    );
}

// ===================================================================== b34

#[test]
fn t13_05_wal_progress_b34_diagnose_authorized_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_authorized_none_c_normal_wp04";
    let (_dom, q, rep) = complete_report();
    for name in [
        "component",
        "epoch",
        "state",
        "reason",
        "first_event",
        "affected",
        "next_probe",
        "observed_at",
        "valid_until",
        "alternative",
        "next_action",
    ] {
        assert!(
            field(&rep, name).value.is_some(),
            "{V}: expected populated field {name}"
        );
    }
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b34_diagnose_denied_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_denied_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).unwrap();
    assert_eq!(
        q.diagnose(&dom.creds.p, None, 32).err(),
        Some(Error::Denied),
        "{V}: owner denied"
    );
    assert_eq!(
        q.diagnose(&dom.creds.q, None, 32).err(),
        Some(Error::Denied),
        "{V}: guest denied"
    );
    assert_eq!(
        q.diagnose("forged-token", None, 32).err(),
        Some(Error::Denied),
        "{V}: forged denied"
    );
    assert!(
        q.diagnose(&dom.creds.g, None, 32).is_ok(),
        "{V}: admin g authorized"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b34_diagnose_next_page_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_next_page_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).unwrap();
    // Create 3 distinct incidents via genuine unauthorized submissions under distinct keys.
    for k in ["k_page_1", "k_page_2", "k_page_3"] {
        assert_eq!(
            q.submit(Lane::Normal, &dom.creds.q, k, u(), None)
                .unwrap()
                .wait(WAIT)
                .err(),
            Some(Error::Denied)
        );
    }
    let p1 = q.diagnose(&dom.creds.g, None, 2).expect("page 1");
    assert_eq!(p1.incidents.len(), 2, "{V}: page 1 size 2");
    let cur = p1.next.as_ref().expect("cursor for page 2");
    let p2 = q.diagnose(&dom.creds.g, Some(cur), 2).expect("page 2");
    assert_eq!(p2.incidents.len(), 1, "{V}: page 2 size 1");
    assert!(p2.next.is_none(), "{V}: done");
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b34_diagnose_missing_field_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_missing_field_none_c_normal_wp04";
    let (_dom, q, mut rep) = complete_report();
    let owner_before = field(&rep, "free_bytes").owner;
    let low_before = field(&rep, "low").value.clone();
    rep.omit("free_bytes");
    let f = field(&rep, "free_bytes");
    assert_eq!(
        (f.value.as_deref(), f.reason, f.owner),
        (None, Some("unavailable"), owner_before),
        "{V}: omitted"
    );
    assert_eq!(
        field(&rep, "low").value,
        low_before,
        "{V}: other fields unchanged"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b34_diagnose_sample_lost_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_sample_lost_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let armed = Arc::new(AtomicBool::new(true));
    let parked = Arc::new(AtomicBool::new(false));
    let parked_c = Arc::clone(&parked);
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "probe" && armed.swap(false, SeqCst) {
                parked_c.store(true, SeqCst);
                hit_tx.send(()).expect("notify probe stall");
                rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("b34 sample_lost probe must stay parked until explicit release");
                parked_c.store(false, SeqCst);
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&dom.dir, cfg).unwrap();
    assert_eq!(
        q.probe(Duration::from_millis(30)).err(),
        Some(Error::Unknown)
    );
    hit_rx.recv_timeout(WAIT).unwrap();
    let rep = q.diagnose(&dom.creds.g, None, 32).unwrap();
    let fb = field(&rep, "free_bytes");
    assert!(
        fb.value.is_none() && fb.reason.is_some(),
        "{V}: lost probe sample leaves free_bytes None"
    );
    assert!(
        parked.load(SeqCst),
        "{V}: probe must still be parked when diagnose completes"
    );
    rel_tx.send(()).expect("release stalled probe");
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b34_diagnose_gap_unknown_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_gap_unknown_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).unwrap();
    // Before any WAL checkpoint sample, WAL fields stay None (no fabricated zero).
    let rep = q.diagnose(&dom.creds.g, None, 32).unwrap();
    for name in ["reader_age", "wal_pages", "checkpointed_pages", "busy"] {
        let f = field(&rep, name);
        assert!(
            f.value.is_none() && f.reason == Some("no_current_sample"),
            "{V}: {name} stays unknown"
        );
    }
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b34_diagnose_duplicate_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_duplicate_none_c_normal_wp04";
    let mut log = DiagnosticLog::default();
    log.record(Component::Writer, "obj1", Category::Failure, 1, 100);
    log.record(Component::Writer, "obj1", Category::Failure, 1, 250);
    let ev = log.events();
    assert_eq!(ev.len(), 1, "{V}: identical key merges");
    assert_eq!(
        (ev[0].first, ev[0].last, ev[0].count),
        (100, 250, 2),
        "{V}: first/last/count"
    );
    assert_eq!(ev[0].object, sha_hex(b"obj1"), "{V}: object hashed");
}

#[test]
fn t13_05_wal_progress_b34_diagnose_component_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_component_none_c_normal_wp04";
    let mut log = DiagnosticLog::default();
    log.record(Component::Writer, "obj1", Category::Failure, 1, 100);
    log.record(Component::Probe, "obj1", Category::Failure, 1, 200);
    assert_eq!(
        log.events().len(),
        2,
        "{V}: different component must not merge"
    );
}

#[test]
fn t13_05_wal_progress_b34_diagnose_object_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_object_none_c_normal_wp04";
    let mut log = DiagnosticLog::default();
    log.record(Component::Writer, "obj1", Category::Failure, 1, 100);
    log.record(Component::Writer, "obj2", Category::Failure, 1, 200);
    assert_eq!(
        log.events().len(),
        2,
        "{V}: different object must not merge"
    );
}

#[test]
fn t13_05_wal_progress_b34_diagnose_category_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_category_none_c_normal_wp04";
    let mut log = DiagnosticLog::default();
    log.record(Component::Writer, "obj1", Category::Failure, 1, 100);
    log.record(Component::Writer, "obj1", Category::Timeout, 1, 200);
    assert_eq!(
        log.events().len(),
        2,
        "{V}: different category must not merge"
    );
}

#[test]
fn t13_05_wal_progress_b34_diagnose_epoch_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_epoch_none_c_normal_wp04";
    let mut log = DiagnosticLog::default();
    log.record(Component::Writer, "obj1", Category::Failure, 1, 100);
    log.record(Component::Writer, "obj1", Category::Failure, 2, 200);
    assert_eq!(log.events().len(), 2, "{V}: different epoch must not merge");
}

// b34.3–6 paired same-time control: first=100, second=200 on independent empty logs.
// Original duplicate (250) and 4 mismatch tests (200) above remain intact.
// Note: `DiagnosticLog::record` compares object, component, category, epoch in order;
// an earlier mismatch skips later comparisons.
#[test]
fn t13_05_wal_progress_b34_diagnose_pair_dedup_same_time_sub01_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_pair_dedup_same_time_sub01_wp04";
    let h1 = sha_hex(b"obj1");
    let h2 = sha_hex(b"obj2");

    // Shared control: identical key merges.
    let mut log_dup = DiagnosticLog::default();
    log_dup.record(Component::Writer, "obj1", Category::Failure, 1, 100);
    log_dup.record(Component::Writer, "obj1", Category::Failure, 1, 200);
    let dup = log_dup.events();
    assert_eq!(dup.len(), 1, "{V}: identical key merges at 100/200");
    assert_eq!(
        (
            dup[0].component,
            dup[0].object.as_str(),
            dup[0].category,
            dup[0].epoch,
            dup[0].first,
            dup[0].last,
            dup[0].count
        ),
        (
            Component::Writer,
            h1.as_str(),
            Category::Failure,
            1,
            100,
            200,
            2
        ),
        "{V}: merged fields"
    );

    // Toggle only component.
    let mut log_comp = DiagnosticLog::default();
    log_comp.record(Component::Writer, "obj1", Category::Failure, 1, 100);
    log_comp.record(Component::Probe, "obj1", Category::Failure, 1, 200);
    let ev_comp = log_comp.events();
    assert_eq!(ev_comp.len(), 2, "{V}: component mismatch stays 2");
    assert_eq!(
        (
            ev_comp[0].component,
            ev_comp[0].object.as_str(),
            ev_comp[0].category,
            ev_comp[0].epoch,
            ev_comp[0].first,
            ev_comp[0].last,
            ev_comp[0].count
        ),
        (
            Component::Writer,
            h1.as_str(),
            Category::Failure,
            1,
            100,
            100,
            1
        ),
        "{V}: component first untouched"
    );
    assert_eq!(
        (
            ev_comp[1].component,
            ev_comp[1].object.as_str(),
            ev_comp[1].category,
            ev_comp[1].epoch,
            ev_comp[1].first,
            ev_comp[1].last,
            ev_comp[1].count
        ),
        (
            Component::Probe,
            h1.as_str(),
            Category::Failure,
            1,
            200,
            200,
            1
        ),
        "{V}: component second"
    );

    // Toggle only object.
    let mut log_obj = DiagnosticLog::default();
    log_obj.record(Component::Writer, "obj1", Category::Failure, 1, 100);
    log_obj.record(Component::Writer, "obj2", Category::Failure, 1, 200);
    let ev_obj = log_obj.events();
    assert_eq!(ev_obj.len(), 2, "{V}: object mismatch stays 2");
    assert_eq!(
        (
            ev_obj[0].component,
            ev_obj[0].object.as_str(),
            ev_obj[0].category,
            ev_obj[0].epoch,
            ev_obj[0].first,
            ev_obj[0].last,
            ev_obj[0].count
        ),
        (
            Component::Writer,
            h1.as_str(),
            Category::Failure,
            1,
            100,
            100,
            1
        ),
        "{V}: object first untouched"
    );
    assert_eq!(
        (
            ev_obj[1].component,
            ev_obj[1].object.as_str(),
            ev_obj[1].category,
            ev_obj[1].epoch,
            ev_obj[1].first,
            ev_obj[1].last,
            ev_obj[1].count
        ),
        (
            Component::Writer,
            h2.as_str(),
            Category::Failure,
            1,
            200,
            200,
            1
        ),
        "{V}: object second"
    );

    // Toggle only category.
    let mut log_cat = DiagnosticLog::default();
    log_cat.record(Component::Writer, "obj1", Category::Failure, 1, 100);
    log_cat.record(Component::Writer, "obj1", Category::Timeout, 1, 200);
    let ev_cat = log_cat.events();
    assert_eq!(ev_cat.len(), 2, "{V}: category mismatch stays 2");
    assert_eq!(
        (
            ev_cat[0].component,
            ev_cat[0].object.as_str(),
            ev_cat[0].category,
            ev_cat[0].epoch,
            ev_cat[0].first,
            ev_cat[0].last,
            ev_cat[0].count
        ),
        (
            Component::Writer,
            h1.as_str(),
            Category::Failure,
            1,
            100,
            100,
            1
        ),
        "{V}: category first untouched"
    );
    assert_eq!(
        (
            ev_cat[1].component,
            ev_cat[1].object.as_str(),
            ev_cat[1].category,
            ev_cat[1].epoch,
            ev_cat[1].first,
            ev_cat[1].last,
            ev_cat[1].count
        ),
        (
            Component::Writer,
            h1.as_str(),
            Category::Timeout,
            1,
            200,
            200,
            1
        ),
        "{V}: category second"
    );

    // Toggle only epoch.
    let mut log_ep = DiagnosticLog::default();
    log_ep.record(Component::Writer, "obj1", Category::Failure, 1, 100);
    log_ep.record(Component::Writer, "obj1", Category::Failure, 2, 200);
    let ev_ep = log_ep.events();
    assert_eq!(ev_ep.len(), 2, "{V}: epoch mismatch stays 2");
    assert_eq!(
        (
            ev_ep[0].component,
            ev_ep[0].object.as_str(),
            ev_ep[0].category,
            ev_ep[0].epoch,
            ev_ep[0].first,
            ev_ep[0].last,
            ev_ep[0].count
        ),
        (
            Component::Writer,
            h1.as_str(),
            Category::Failure,
            1,
            100,
            100,
            1
        ),
        "{V}: epoch first untouched"
    );
    assert_eq!(
        (
            ev_ep[1].component,
            ev_ep[1].object.as_str(),
            ev_ep[1].category,
            ev_ep[1].epoch,
            ev_ep[1].first,
            ev_ep[1].last,
            ev_ep[1].count
        ),
        (
            Component::Writer,
            h1.as_str(),
            Category::Failure,
            2,
            200,
            200,
            1
        ),
        "{V}: epoch second"
    );
}

// b34 capacity boundary (cand04 atom 1317, diagnostics.rs:308).
// `DiagnosticLog` has no public `lost` counter or log-level `first()` getter,
// so tests assert only observable `events()` boundaries without reading private fields.
fn fill_distinct_incidents(count: usize) -> DiagnosticLog {
    let mut log = DiagnosticLog::default();
    for i in 0..count {
        let key = format!("cap_obj_{i:03}");
        log.record(
            Component::Writer,
            &key,
            Category::Failure,
            1,
            100 + i as u64,
        );
    }
    log
}

#[test]
fn t13_05_wal_progress_b34_diagnose_capacity_255_256_sub01_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_capacity_255_256_sub01_wp04";
    let mut log = fill_distinct_incidents(255);
    let ev255 = log.events();
    assert_eq!(ev255.len(), 255, "{V}: 255 distinct events retained");
    assert_eq!(
        ev255[0].object,
        sha_hex(b"cap_obj_000"),
        "{V}: oldest at 255"
    );
    assert_eq!(
        (ev255[0].first, ev255[0].last, ev255[0].count),
        (100, 100, 1),
        "{V}: oldest fields at 255"
    );
    assert_eq!(
        ev255[254].object,
        sha_hex(b"cap_obj_254"),
        "{V}: newest at 255"
    );
    assert_eq!(
        (ev255[254].first, ev255[254].last, ev255[254].count),
        (354, 354, 1),
        "{V}: newest fields at 255"
    );

    log.record(Component::Writer, "cap_obj_255", Category::Failure, 1, 355);
    let ev256 = log.events();
    assert_eq!(
        ev256.len(),
        256,
        "{V}: 256 distinct events retained without eviction"
    );
    assert_eq!(
        ev256[0].object,
        sha_hex(b"cap_obj_000"),
        "{V}: oldest unchanged at 256"
    );
    assert_eq!(
        ev256[255].object,
        sha_hex(b"cap_obj_255"),
        "{V}: newest at 256"
    );
    assert_eq!(
        (ev256[255].first, ev256[255].last, ev256[255].count),
        (355, 355, 1),
        "{V}: newest fields at 256"
    );
}

#[test]
fn t13_05_wal_progress_b34_diagnose_capacity_full_duplicate_sub02_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_capacity_full_duplicate_sub02_wp04";
    let mut log = fill_distinct_incidents(256);
    log.record(Component::Writer, "cap_obj_000", Category::Failure, 1, 900);
    let ev = log.events();
    assert_eq!(
        ev.len(),
        256,
        "{V}: duplicate at full capacity does not evict"
    );
    assert_eq!(
        ev[0].object,
        sha_hex(b"cap_obj_000"),
        "{V}: oldest key stays at front"
    );
    assert_eq!(
        (ev[0].first, ev[0].last, ev[0].count),
        (100, 900, 2),
        "{V}: duplicate merges in place"
    );
    assert_eq!(
        ev[1].object,
        sha_hex(b"cap_obj_001"),
        "{V}: second entry retained"
    );
    assert_eq!(
        ev[255].object,
        sha_hex(b"cap_obj_255"),
        "{V}: tail entry retained"
    );
    assert_eq!(ev[255].count, 1, "{V}: tail entry untouched");
}

#[test]
fn t13_05_wal_progress_b34_diagnose_capacity_full_evict_257_sub03_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_capacity_full_evict_257_sub03_wp04";
    let mut log = fill_distinct_incidents(256);
    log.record(Component::Writer, "cap_obj_256", Category::Failure, 1, 356);
    let ev = log.events();
    assert_eq!(
        ev.len(),
        256,
        "{V}: 257th distinct event maintains capacity 256"
    );
    assert!(
        !ev.iter().any(|e| e.object == sha_hex(b"cap_obj_000")),
        "{V}: earliest entry evicted"
    );
    // Current oldest retained entry is cap_obj_001 (first=101), distinct from log-level first recorded time (100).
    assert_eq!(
        ev[0].object,
        sha_hex(b"cap_obj_001"),
        "{V}: current oldest retained is cap_obj_001"
    );
    assert_eq!(
        (ev[0].first, ev[0].last, ev[0].count),
        (101, 101, 1),
        "{V}: current oldest fields"
    );
    assert_eq!(
        ev[255].object,
        sha_hex(b"cap_obj_256"),
        "{V}: new 257th entry retained at tail"
    );
    assert_eq!(
        (ev[255].first, ev[255].last, ev[255].count),
        (356, 356, 1),
        "{V}: new entry fields"
    );
}

struct RestoreDirMode(PathBuf);
impl Drop for RestoreDirMode {
    fn drop(&mut self) {
        if self.0.is_dir() {
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700));
        }
    }
}

#[test]
fn t13_05_wal_progress_b34_diagnose_observation_failed_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_observation_failed_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    // 1. Ensure observations/ exists with a real sealed volume before making it read-only.
    {
        let store = Store::open(&dom.dir).unwrap();
        store
            .authenticate(&dom.creds.p)
            .unwrap()
            .append("pre_obs", u(), None)
            .unwrap();
        assert!(
            store.trace().flush(),
            "{V}: pre-fault trace flush must succeed"
        );
    }
    let obs_dir = dom.path("observations");
    assert!(
        obs_dir.is_dir(),
        "{V}: observations directory must exist before chmod"
    );
    let before_vols = crate::trace::catalog(&dom.dir)
        .expect("catalog before chmod")
        .len();
    assert!(
        before_vols >= 1,
        "{V}: must have >=1 sealed volume before fault injection"
    );

    // 2. Make observations/ read-only (0o500) so observation writes genuinely fail.
    let _guard = RestoreDirMode(obs_dir.clone());
    fs::set_permissions(&obs_dir, fs::Permissions::from_mode(0o500))
        .unwrap_or_else(|e| panic!("{V}: chmod 0o500 failed: {e}"));
    assert_eq!(
        fs::metadata(&obs_dir).unwrap().permissions().mode() & 0o777,
        0o500,
        "{V}: observations/ must be 0o500"
    );

    // 3. Business writes must still succeed while observation fails.
    let q = Queue::open(&dom.dir, Config::default())
        .unwrap_or_else(|e| panic!("{V}: Queue::open must succeed despite unwritable obs: {e:?}"));
    let r = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), None)
        .unwrap()
        .wait(WAIT)
        .unwrap_or_else(|e| panic!("{V}: observation failure must permit business writes: {e:?}"));
    assert_eq!(r.command_id, C, "{V}: business key committed");
    assert_eq!(
        q.read(&dom.creds.p, &r.source_id, 0, T_LEN, WAIT)
            .unwrap()
            .bytes,
        t().as_bytes(),
        "{V}: business readback intact"
    );

    // 4. Prove the observation fault actually occurred on control + diagnose + disk.
    let dl = Instant::now() + BOUND;
    while !q.control().trace_impaired && Instant::now() < dl {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        q.control().trace_impaired,
        "{V}: control().trace_impaired must be true when observations/ is read-only"
    );
    let rep = q.diagnose(&dom.creds.g, None, 32).expect("diagnose works");
    assert_eq!(
        field(&rep, "observation_impaired").value.as_deref(),
        Some("true"),
        "{V}: diagnose must report observation_impaired=true"
    );
    assert_ne!(
        field(&rep, "observation_gap").value.as_deref(),
        Some("0"),
        "{V}: observation_gap must not report 0 while impaired"
    );
    assert_eq!(
        crate::trace::catalog(&dom.dir)
            .expect("catalog during fault")
            .len(),
        before_vols,
        "{V}: no new evidence volume may be created while observations/ is read-only"
    );
    q.stop(WAIT).unwrap();
    drop(q);

    // 5. Restore 0o700 and prove observation recovers on reopen and resumes writing volumes.
    fs::set_permissions(&obs_dir, fs::Permissions::from_mode(0o700))
        .unwrap_or_else(|e| panic!("{V}: restore 0o700 failed: {e}"));
    let q2 = Queue::open(&dom.dir, Config::default()).expect("reopen after chmod restore");
    q2.submit(Lane::Normal, &dom.creds.p, C_U, u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("write after recovery");
    let dl2 = Instant::now() + BOUND;
    let mut rep2 = q2
        .diagnose(&dom.creds.g, None, 32)
        .expect("diagnose after recovery");
    while field(&rep2, "batch_bytes").value.is_none() && Instant::now() < dl2 {
        std::thread::sleep(Duration::from_millis(15));
        rep2 = q2
            .diagnose(&dom.creds.g, None, 32)
            .expect("diagnose after recovery");
    }
    assert!(
        !q2.control().trace_impaired,
        "{V}: trace_impaired cleared after recovery"
    );
    assert_eq!(
        field(&rep2, "observation_impaired").value.as_deref(),
        Some("false"),
        "{V}: diagnose reports observation_impaired=false after recovery"
    );
    q2.stop(WAIT).unwrap();
    drop(q2);
    assert!(
        crate::trace::catalog(&dom.dir)
            .expect("catalog after recovery")
            .len()
            > before_vols,
        "{V}: recovery must resume writing evidence volumes"
    );
}

#[test]
fn t13_05_wal_progress_b34_diagnose_authority_failed_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t13_05_wal_progress_b34_diagnose_authority_failed_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let armed = Arc::new(AtomicBool::new(true));
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "before_dispatch" && armed.swap(false, SeqCst) {
                probe::fail_next("db_write_failed");
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&dom.dir, cfg).unwrap();
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.p, C, t(), None)
            .unwrap()
            .wait(WAIT)
            .err(),
        Some(Error::Storage),
        "{V}: authoritative write fails"
    );
    // Subsequent business writes stop immediately; diagnose stays available and reports fault.
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.p, C_U, u(), None).err(),
        Some(Error::Stopped),
        "{V}: authority failure stops new writes"
    );
    let rep = q
        .diagnose(&dom.creds.g, None, 32)
        .expect("diagnose independent");
    assert!(
        field(&rep, "authority_fault").value.is_some(),
        "{V}: authority_fault reported"
    );
    assert!(
        q.stop(WAIT).is_err(),
        "{V}: stop returns Err after authority failure"
    );
}

#[test]
fn t13_05_wal_progress_b34_diagnose_database_hung_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t13_05_wal_progress_b34_diagnose_database_hung_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let armed = Arc::new(AtomicBool::new(true));
    let parked = Arc::new(AtomicBool::new(false));
    let parked_c = Arc::clone(&parked);
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "before_dispatch" && armed.swap(false, SeqCst) {
                parked_c.store(true, SeqCst);
                hit_tx.send(()).expect("notify writer hang");
                rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("b34 database_hung writer must stay parked until explicit release");
                parked_c.store(false, SeqCst);
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&dom.dir, cfg).unwrap();
    let tk = q.submit(Lane::Normal, &dom.creds.p, C, t(), None).unwrap();
    hit_rx.recv_timeout(WAIT).unwrap();

    let start = Instant::now();
    let ctl = q.control();
    let rep = q
        .diagnose(&dom.creds.g, None, 32)
        .expect("diagnose bounded during DB hang");
    assert!(start.elapsed() < BOUND, "{V}: bounded");
    assert!(ctl.active, "{V}: writer hung/active");
    assert!(!rep.fields.is_empty(), "{V}: sanitized fields returned");
    assert!(
        parked.load(SeqCst),
        "{V}: writer must still be parked after bounded diagnose"
    );

    rel_tx.send(()).expect("release hung writer");
    tk.wait(WAIT).unwrap();
    assert!(!parked.load(SeqCst), "{V}: writer resumed after release");
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b34_diagnose_both_hung_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t13_05_wal_progress_b34_diagnose_both_hung_none_c_normal_wp04";
    // Scoped evidence: WP04 has no connected semantic dependency yet; this test
    // verifies bounded independent control/diagnose only under dual writer + probe hang
    // (it does NOT claim to exercise a semantic dependency hang).
    let (dom, _s0) = Domain::new();
    let (w_hit_tx, w_hit_rx) = mpsc::channel::<()>();
    let (w_rel_tx, w_rel_rx) = mpsc::channel::<()>();
    let (p_hit_tx, p_hit_rx) = mpsc::channel::<()>();
    let (p_rel_tx, p_rel_rx) = mpsc::channel::<()>();
    let w_rel_rx = Arc::new(Mutex::new(w_rel_rx));
    let p_rel_rx = Arc::new(Mutex::new(p_rel_rx));
    let w_armed = Arc::new(AtomicBool::new(true));
    let p_armed = Arc::new(AtomicBool::new(true));
    let w_parked = Arc::new(AtomicBool::new(false));
    let p_parked = Arc::new(AtomicBool::new(false));
    let w_parked_c = Arc::clone(&w_parked);
    let p_parked_c = Arc::clone(&p_parked);
    let cfg = Config {
        hook: Some(Arc::new(move |pt| match pt {
            "before_dispatch" if w_armed.swap(false, SeqCst) => {
                w_parked_c.store(true, SeqCst);
                w_hit_tx.send(()).expect("notify dual writer hang");
                w_rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("b34 both_hung writer must stay parked until explicit release");
                w_parked_c.store(false, SeqCst);
            }
            "probe" if p_armed.swap(false, SeqCst) => {
                p_parked_c.store(true, SeqCst);
                p_hit_tx.send(()).expect("notify dual probe hang");
                p_rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("b34 both_hung probe must stay parked until explicit release");
                p_parked_c.store(false, SeqCst);
            }
            _ => {}
        })),
        ..Config::default()
    };
    let q = Queue::open(&dom.dir, cfg).unwrap();
    let tk = q.submit(Lane::Normal, &dom.creds.p, C, t(), None).unwrap();
    w_hit_rx.recv_timeout(WAIT).unwrap();
    assert_eq!(
        q.probe(Duration::from_millis(30)).err(),
        Some(Error::Unknown)
    );
    p_hit_rx.recv_timeout(WAIT).unwrap();

    let start = Instant::now();
    let ctl = q.control();
    let rep = q
        .diagnose(&dom.creds.g, None, 32)
        .expect("bounded diagnose under dual hang");
    assert!(start.elapsed() < BOUND, "{V}: bounded");
    assert!(
        ctl.active && field(&rep, "free_bytes").value.is_none(),
        "{V}: partial status"
    );
    assert!(
        w_parked.load(SeqCst) && p_parked.load(SeqCst),
        "{V}: both writer and probe must remain parked when bounded diagnose finishes"
    );

    p_rel_tx.send(()).expect("release dual probe");
    w_rel_tx.send(()).expect("release dual writer");
    tk.wait(WAIT).unwrap();
    assert!(!w_parked.load(SeqCst), "{V}: writer resumed after release");
    q.stop(WAIT).unwrap();
}

// ===================================================================== b38 & b39

const B38_FIELDS: [&str; 9] = [
    "free_bytes",
    "low",
    "high",
    "batch_bytes",
    "observation_gap",
    "reader_age",
    "wal_pages",
    "checkpointed_pages",
    "busy",
];

const B39_FIELDS: [&str; 8] = [
    "component",
    "epoch",
    "reason",
    "first_event",
    "affected",
    "next_probe",
    "observed_at",
    "valid_until",
];

// Scope note: `Report::omit` exercises aggregation-layer field omission (unavailable/omitted
// marking without substituting defaults); it does not trigger per-field live collector failures.
fn assert_omit_single(variant: &str, group: &[&str], target: &str) {
    let (_dom, q, mut rep) = complete_report();
    let before: Vec<(&'static str, Option<String>, &'static str)> = group
        .iter()
        .map(|name| {
            let f = field(&rep, name);
            (f.name, f.value.clone(), f.owner)
        })
        .collect();
    rep.omit(target);
    for (name, old_val, old_owner) in before {
        let f = field(&rep, name);
        assert_eq!(f.owner, old_owner, "{variant}: owner preserved for {name}");
        if name == target {
            assert_eq!(
                (f.value.as_deref(), f.reason),
                (None, Some("unavailable")),
                "{variant}: omitted {target} must be None/unavailable, never fabricated"
            );
        } else {
            assert_eq!(
                f.value, old_val,
                "{variant}: sibling {name} must stay unchanged"
            );
        }
    }
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b38_diagnose_complete_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b38_diagnose_complete_none_c_normal_wp04";
    let (_dom, q, rep) = complete_report();
    for name in B38_FIELDS {
        let f = field(&rep, name);
        assert!(
            f.value.is_some(),
            "{V}: expected populated b38 field {name}, got {f:?}"
        );
        assert!(!f.owner.is_empty(), "{V}: owner present for {name}");
    }
    q.stop(WAIT).unwrap();
}

macro_rules! b38_omit_tests {
    ($($fn_name:ident => $field:literal;)*) => {$(
        #[test]
        fn $fn_name() {
            assert_omit_single(stringify!($fn_name), &B38_FIELDS, $field);
        }
    )*};
}

b38_omit_tests! {
    t13_05_wal_progress_b38_diagnose_no_free_none_c_normal_wp04 => "free_bytes";
    t13_05_wal_progress_b38_diagnose_no_low_none_c_normal_wp04 => "low";
    t13_05_wal_progress_b38_diagnose_no_high_none_c_normal_wp04 => "high";
    t13_05_wal_progress_b38_diagnose_no_batch_none_c_normal_wp04 => "batch_bytes";
    t13_05_wal_progress_b38_diagnose_no_gap_none_c_normal_wp04 => "observation_gap";
    t13_05_wal_progress_b38_diagnose_no_reader_age_none_c_normal_wp04 => "reader_age";
    t13_05_wal_progress_b38_diagnose_no_wal_pages_none_c_normal_wp04 => "wal_pages";
    t13_05_wal_progress_b38_diagnose_no_checkpointed_none_c_normal_wp04 => "checkpointed_pages";
    t13_05_wal_progress_b38_diagnose_no_busy_none_c_normal_wp04 => "busy";
}

#[test]
fn t13_05_wal_progress_b38_diagnose_redaction_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b38_diagnose_redaction_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let secret = "SECRET-SYNTHETIC-MARKER-987654321";
    let q = Queue::open(&dom.dir, Config::default()).unwrap();
    // Submit authorized payload and denied key containing the synthetic secret.
    q.submit(Lane::Normal, &dom.creds.p, "k_sec", secret, None)
        .unwrap()
        .wait(WAIT)
        .unwrap();
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.q, secret, secret, None)
            .unwrap()
            .wait(WAIT)
            .err(),
        Some(Error::Denied)
    );
    let rep = q.diagnose(&dom.creds.g, None, 128).unwrap();
    let raw_rep = serde_json::to_string(&rep).unwrap();
    let raw_ctl = format!("{:?}", q.control());
    for needle in [secret, &dom.creds.p, &dom.creds.g, &dom.creds.q] {
        assert!(
            !raw_rep.contains(needle),
            "{V}: secret/credential leaked in Report"
        );
        assert!(
            !raw_ctl.contains(needle),
            "{V}: secret/credential leaked in ControlStatus"
        );
    }
    q.stop(WAIT).unwrap();
}

#[test]
fn t13_05_wal_progress_b39_diagnose_complete_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b39_diagnose_complete_none_c_normal_wp04";
    let (_dom, q, rep) = complete_report();
    for name in B39_FIELDS {
        let f = field(&rep, name);
        assert!(
            f.value.is_some(),
            "{V}: expected populated b39 field {name}, got {f:?}"
        );
        assert!(!f.owner.is_empty(), "{V}: owner present for {name}");
    }
    q.stop(WAIT).unwrap();
}

macro_rules! b39_omit_tests {
    ($($fn_name:ident => $field:literal;)*) => {$(
        #[test]
        fn $fn_name() {
            assert_omit_single(stringify!($fn_name), &B39_FIELDS, $field);
        }
    )*};
}

b39_omit_tests! {
    t13_05_wal_progress_b39_diagnose_no_component_none_c_normal_wp04 => "component";
    t13_05_wal_progress_b39_diagnose_no_epoch_none_c_normal_wp04 => "epoch";
    t13_05_wal_progress_b39_diagnose_no_reason_none_c_normal_wp04 => "reason";
    t13_05_wal_progress_b39_diagnose_no_first_none_c_normal_wp04 => "first_event";
    t13_05_wal_progress_b39_diagnose_no_affected_none_c_normal_wp04 => "affected";
    t13_05_wal_progress_b39_diagnose_no_probe_none_c_normal_wp04 => "next_probe";
    t13_05_wal_progress_b39_diagnose_no_observed_none_c_normal_wp04 => "observed_at";
    t13_05_wal_progress_b39_diagnose_no_expiry_none_c_normal_wp04 => "valid_until";
}

#[test]
fn t13_05_wal_progress_b39_diagnose_stale_cursor_none_c_normal_wp04() {
    const V: &str = "t13_05_wal_progress_b39_diagnose_stale_cursor_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let cfg = Config {
        ttl: Duration::from_millis(60),
        ..Config::default()
    };
    let q = Queue::open(&dom.dir, cfg).unwrap();
    for k in ["st_1", "st_2", "st_3"] {
        assert_eq!(
            q.submit(Lane::Normal, &dom.creds.q, k, u(), None)
                .unwrap()
                .wait(WAIT)
                .err(),
            Some(Error::Denied)
        );
    }
    let p1 = q.diagnose(&dom.creds.g, None, 1).unwrap();
    let cur_incident = p1.next.clone().expect("cursor 1");
    // 1. Incident revision change invalidates cursor.
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.q, "st_4", u(), None)
            .unwrap()
            .wait(WAIT)
            .err(),
        Some(Error::Denied)
    );
    assert_eq!(
        q.diagnose(&dom.creds.g, Some(&cur_incident), 1).err(),
        Some(Error::ResyncRequired),
        "{V}: incident revision change invalidates cursor"
    );
    // 2. TTL expiry invalidates cursor; fresh refetch without cursor succeeds.
    let p2 = q.diagnose(&dom.creds.g, None, 1).unwrap();
    let cur_ttl = p2.next.clone().expect("cursor 2");
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(
        q.diagnose(&dom.creds.g, Some(&cur_ttl), 1).err(),
        Some(Error::ResyncRequired),
        "{V}: expired cursor rejected ResyncRequired"
    );
    let fresh = q
        .diagnose(&dom.creds.g, None, 128)
        .expect("fresh refetch succeeds");
    assert_eq!(
        fresh.incidents.len(),
        4,
        "{V}: all 4 incidents visible on fresh view"
    );
    q.stop(WAIT).unwrap();
}

// ===================================================================== negative diagnostics (#12)

fn denied_incidents(q: &Queue, dom: &Domain, keys: &[&str]) {
    for k in keys {
        let e = q
            .submit(Lane::Normal, &dom.creds.q, k, u(), None)
            .unwrap()
            .wait(WAIT);
        assert_eq!(e.err(), Some(Error::Denied), "seed incident {k}");
    }
}

fn write_ok(q: &Queue, dom: &Domain, key: &str, v: &str) {
    let r = q
        .submit(Lane::Normal, &dom.creds.p, key, u(), None)
        .unwrap()
        .wait(WAIT);
    let r = r.unwrap_or_else(|e| panic!("{v}: unrelated write {key}: {e:?}"));
    let page = q.read(&dom.creds.p, &r.source_id, 0, 64, WAIT).unwrap();
    assert_eq!(page.bytes, u().as_bytes(), "{v}: unrelated read {key}");
}

// diagnostics.rs:336 range guard; queue.rs authorization precedes the limit check.
#[test]
fn t13_05_wal_progress_b34_diagnose_denied_limit_bounds_sub01_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_denied_limit_bounds_sub01_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).unwrap();
    denied_incidents(&q, &dom, &["lim_1", "lim_2", "lim_3"]);
    for (cred, limit) in [
        (dom.creds.p.as_str(), 0),
        (dom.creds.q.as_str(), 129),
        ("forged", 0),
        ("forged", 129),
    ] {
        assert_eq!(
            q.diagnose(cred, None, limit).err(),
            Some(Error::Denied),
            "{V}: denied before limit={limit}"
        );
    }
    for limit in [0usize, 129, usize::MAX] {
        assert_eq!(
            q.diagnose(&dom.creds.g, None, limit).err(),
            Some(Error::Invalid),
            "{V}: limit={limit}"
        );
    }
    let p1 = q.diagnose(&dom.creds.g, None, 1).expect("limit 1");
    assert_eq!(p1.incidents.len(), 1, "{V}: lower bound page");
    let cur = p1.next.clone().expect("cursor");
    // Invalid limit with a live cursor is refused without consuming or invalidating it.
    for limit in [0usize, 129] {
        assert_eq!(
            q.diagnose(&dom.creds.g, Some(&cur), limit).err(),
            Some(Error::Invalid),
            "{V}: cursor+{limit}"
        );
    }
    let p2 = q
        .diagnose(&dom.creds.g, Some(&cur), 128)
        .expect("cursor still valid");
    assert_eq!(
        p2.incidents.len(),
        2,
        "{V}: remaining incidents after refusals"
    );
    assert!(p2.next.is_none(), "{V}: upper bound drains");
    let all = q.diagnose(&dom.creds.g, None, 128).unwrap();
    assert_eq!(
        all.incidents.len(),
        3,
        "{V}: refusals recorded no incidents"
    );
    write_ok(&q, &dom, "lim_ok", V);
    q.stop(WAIT).unwrap();
}

// diagnostics.rs:340 boot binding: a cursor from a previous process is never replayed.
#[test]
fn t13_05_wal_progress_b39_diagnose_stale_cursor_boot_sub01_wp04() {
    const V: &str = "t13_05_wal_progress_b39_diagnose_stale_cursor_boot_sub01_wp04";
    let (dom, _s0) = Domain::new();
    let q1 = Queue::open(&dom.dir, Config::default()).unwrap();
    denied_incidents(&q1, &dom, &["bt_1", "bt_2", "bt_3"]);
    let p1 = q1.diagnose(&dom.creds.g, None, 1).unwrap();
    let boot1 = field(&p1, "boot").value.clone();
    let cur = p1.next.clone().expect("cursor in boot 1");
    q1.stop(WAIT).unwrap();
    drop(q1);
    let q2 = Queue::open(&dom.dir, Config::default()).unwrap();
    // Same incident count, offset and revision shape as boot 1; only the boot differs.
    denied_incidents(&q2, &dom, &["bt_1", "bt_2", "bt_3"]);
    assert_eq!(
        q2.diagnose(&dom.creds.g, Some(&cur), 1).err(),
        Some(Error::ResyncRequired),
        "{V}: cross-boot cursor"
    );
    let fresh = q2.diagnose(&dom.creds.g, None, 1).expect("fresh view");
    assert_ne!(field(&fresh, "boot").value, boot1, "{V}: new boot id");
    assert_eq!(fresh.incidents.len(), 1, "{V}: fresh page");
    let next = fresh.next.clone().expect("fresh cursor");
    assert_eq!(
        q2.diagnose(&dom.creds.g, Some(&next), 128)
            .unwrap()
            .incidents
            .len(),
        2,
        "{V}: fresh cursor works"
    );
    write_ok(&q2, &dom, "bt_ok", V);
    q2.stop(WAIT).unwrap();
}

// diagnostics.rs:158: a regressing clock neither applies the signal nor moves observed_at.
#[test]
fn t13_05_wal_progress_b31_supervisor_fresh_regressing_clock_sub01_wp04() {
    const V: &str = "t13_05_wal_progress_b31_supervisor_fresh_regressing_clock_sub01_wp04";
    let key = |s: &crate::diagnostics::HealthSnapshot| {
        (
            s.state,
            s.reason,
            s.epoch,
            s.observed_at,
            s.valid_until,
            s.recoveries,
        )
    };
    let mut sup = Supervisor::new(false, true, 100, false);
    let h = sup.update(50, Signal::Probe(true));
    assert_eq!(
        key(&h),
        (State::Healthy, "probe_ok", 2, 50, 150, 0),
        "{V}: baseline"
    );
    assert_eq!(
        key(&sup.update(40, Signal::Hard)),
        key(&h),
        "{V}: late Hard ignored"
    );
    assert_eq!(
        key(&sup.update(40, Signal::Retry { remaining: 0 })),
        key(&h),
        "{V}: late exhaustion ignored"
    );
    assert_eq!(
        key(&sup.snapshot(60)),
        (State::Healthy, "probe_ok", 2, 50, 150, 0),
        "{V}: no hidden fault"
    );
    let d = sup.update(60, Signal::Hard);
    assert_eq!(
        key(&d),
        (State::Degraded, "hard_failure", 3, 60, 160, 0),
        "{V}: first error"
    );
    for sig in [
        Signal::Probe(true),
        Signal::Actual {
            success: true,
            backlog: false,
            advanced: true,
        },
    ] {
        assert_eq!(
            key(&sup.update(55, sig)),
            key(&d),
            "{V}: late {sig:?} cannot clear first error"
        );
    }
    let r = sup.update(70, Signal::Probe(true));
    assert_eq!(
        key(&r),
        (State::Recovering, "verify_actual", 4, 70, 170, 0),
        "{V}: fault retained"
    );
    let ok = Signal::Actual {
        success: true,
        backlog: false,
        advanced: false,
    };
    assert_eq!(
        key(&sup.update(65, ok)),
        key(&r),
        "{V}: late actual cannot recover"
    );
    let done = sup.update(80, ok);
    assert_eq!(
        key(&done),
        (State::Healthy, "recovered", 5, 80, 170, 1),
        "{V}: in-order recovery"
    );
}

// diagnostics.rs:492-503, 605, 631-643: an untrusted reader.health marker at open
// turns per-object health into an explicit gap; it never reads as healthy or leaks.
#[test]
fn t13_05_wal_progress_b34_diagnose_gap_unknown_reader_marker_sub01_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_gap_unknown_reader_marker_sub01_wp04";
    const SECRET: &str = "ADVERSE-MARKER-7f3c";
    type Variant = (&'static str, fn(&Path, &Path));
    let variants: [Variant; 5] = [
        ("garbage", |m, _| {
            fs::write(m, format!("{{{SECRET}")).unwrap()
        }),
        ("oversized", |m, _| {
            fs::write(m, format!("{SECRET}{}", " ".repeat(65537))).unwrap()
        }),
        ("foreign_domain", |m, _| {
            fs::write(
                m,
                format!(r#"{{"domain":"{SECRET}","unresolved":{{}},"gap":false}}"#),
            )
            .unwrap()
        }),
        ("directory", |m, _| fs::create_dir(m).unwrap()),
        ("symlink", |m, t| {
            fs::write(t, format!(r#"{{"secret":"{SECRET}"}}"#)).unwrap();
            std::os::unix::fs::symlink(t, m).unwrap();
        }),
    ];
    for (id, plant) in variants {
        let v = format!("{V}[{id}]");
        let (dom, _s0) = Domain::new();
        let seeded = {
            let q = Queue::open(&dom.dir, Config::default()).unwrap();
            let r = q
                .submit(Lane::Normal, &dom.creds.p, C, t(), None)
                .unwrap()
                .wait(WAIT)
                .unwrap();
            q.stop(WAIT).unwrap();
            r.source_id
        };
        let marker = dom.path("reader.health");
        let target = dom.ws.path().join("outside.json");
        assert!(
            marker.symlink_metadata().is_err(),
            "{v}: no marker before plant"
        );
        plant(&marker, &target);
        let before = fs::read(&marker).ok();
        let target_before = fs::read(&target).ok();

        let q =
            Queue::open(&dom.dir, Config::default()).unwrap_or_else(|e| panic!("{v}: open {e:?}"));
        let check_gap = |q: &Queue, stage: &str| {
            assert_eq!(
                q.object_health(&dom.creds.g, &seeded, false).err(),
                Some(Error::Unknown),
                "{v}: {stage} object"
            );
            assert_eq!(
                q.object_health(&dom.creds.g, &seeded, true).err(),
                Some(Error::Unknown),
                "{v}: {stage} attachment"
            );
            assert_eq!(
                q.object_health(&dom.creds.p, &seeded, false).err(),
                Some(Error::Denied),
                "{v}: {stage} denied first"
            );
            let rep = q.diagnose(&dom.creds.g, None, 128).unwrap();
            let dmg = field(&rep, "damaged_objects");
            assert!(
                dmg.value.is_none() && dmg.reason == Some("no_current_sample"),
                "{v}: {stage} no inferred zero"
            );
            assert_eq!(
                field(&rep, "damage_gap").value.as_deref(),
                Some("true"),
                "{v}: {stage} gap"
            );
            assert_eq!(
                field(&rep, "damage_marker").value.as_deref(),
                Some("process_only"),
                "{v}: {stage} marker"
            );
            let json = serde_json::to_string(&rep).unwrap();
            assert!(
                !json.contains(SECRET) && !json.contains("reader.health"),
                "{v}: {stage} leak"
            );
        };
        check_gap(&q, "open");
        // Unrelated business progress continues, and a verified read does not clear the gap.
        assert_eq!(
            q.read(&dom.creds.p, &seeded, 0, T_LEN, WAIT).unwrap().bytes,
            t().as_bytes(),
            "{v}: read"
        );
        write_ok(&q, &dom, "mk_ok", &v);
        check_gap(&q, "after_progress");
        q.stop(WAIT).unwrap();
        drop(q);
        assert_eq!(
            fs::read(&marker).ok(),
            before,
            "{v}: untrusted marker never replaced"
        );
        assert_eq!(
            fs::read(&target).ok(),
            target_before,
            "{v}: symlink target untouched"
        );
        assert!(
            marker.symlink_metadata().is_ok(),
            "{v}: marker kept for operator"
        );

        // Host operator removes the untrusted slot; next boot regains a known empty view.
        match marker.symlink_metadata().unwrap().is_dir() {
            true => fs::remove_dir(&marker).unwrap(),
            false => fs::remove_file(&marker).unwrap(),
        }
        let q = Queue::open(&dom.dir, Config::default()).unwrap();
        assert!(
            matches!(q.object_health(&dom.creds.g, &seeded, false), Ok(None)),
            "{v}: recovered status"
        );
        let rep = q.diagnose(&dom.creds.g, None, 128).unwrap();
        assert_eq!(
            field(&rep, "damaged_objects").value.as_deref(),
            Some("0"),
            "{v}: recovered count"
        );
        assert_eq!(
            field(&rep, "damage_gap").value.as_deref(),
            Some("false"),
            "{v}: recovered gap"
        );
        assert_eq!(
            field(&rep, "damage_marker").value.as_deref(),
            Some("persistent"),
            "{v}: recovered marker"
        );
        q.stop(WAIT).unwrap();
    }
}

// diagnostics.rs:496-503: a genuine reader.health marker admits only canonical
// 64-char lowercase-hex internal digest keys. A rewritten key must turn into a
// process-only gap (Unknown), never a silent Ok(None) beside damaged_objects=1.
#[test]
fn t13_05_wal_progress_b34_diagnose_gap_unknown_marker_key_canonical_sub02_wp04() {
    const V: &str = "t13_05_wal_progress_b34_diagnose_gap_unknown_marker_key_canonical_sub02_wp04";
    fn extra(n: usize) -> impl Iterator<Item = String> {
        (0..n).map(|i| sha_hex(format!("extra-{i}").as_bytes()))
    }
    fn with(key: String, n: usize) -> Vec<String> {
        std::iter::once(key).chain(extra(n)).collect()
    }
    // (id, admissible, key set derived from the genuine key)
    type KeyVariant = (&'static str, bool, fn(&str) -> Vec<String>);
    let variants: [KeyVariant; 7] = [
        ("control", true, |k| vec![k.into()]),
        ("upper", false, |k| vec![k.to_ascii_uppercase()]),
        ("mixed", false, |k| {
            let mut up = false;
            vec![
                k.chars()
                    .map(|c| {
                        if c.is_ascii_alphabetic() {
                            up = !up;
                            if up { c.to_ascii_uppercase() } else { c }
                        } else {
                            c
                        }
                    })
                    .collect(),
            ]
        }),
        ("short", false, |k| vec![k[..63].into()]),
        ("nonhex", false, |k| vec![format!("{}g", &k[..63])]),
        ("entries_256", true, |k| with(k.into(), 255)),
        ("entries_257", false, |k| with(k.into(), 256)),
    ];
    for (id, admissible, keys) in variants {
        let v = format!("{V}[{id}]");
        let (dom, _s0) = Domain::new();
        let (r_s, r_u) = {
            let store = Store::open(&dom.dir).unwrap();
            let p = store.authenticate(&dom.creds.p).unwrap();
            (
                p.append(C, t(), None).unwrap(),
                p.append(C_U, u(), None).unwrap(),
            )
        };
        // Genuine marker: real MissingObject read through the product path.
        let digest_t = sha_hex(t().as_bytes());
        let nested = dom.path("objects").join(&digest_t[..2]).join(&digest_t);
        let obj = if nested.exists() {
            nested
        } else {
            dom.path("objects").join(&digest_t)
        };
        fs::remove_file(&obj).unwrap();
        let first_obj = {
            let q = Queue::open(&dom.dir, Config::default()).unwrap();
            assert_eq!(
                q.read(&dom.creds.p, &r_s.source_id, 0, 256, WAIT).err(),
                Some(Error::MissingObject),
                "{v}: genuine fault"
            );
            let oh = q
                .object_health(&dom.creds.g, &r_s.source_id, false)
                .unwrap()
                .expect("tracked");
            q.stop(WAIT).unwrap();
            oh.object
        };
        let marker = dom.path("reader.health");
        let genuine = fs::read(&marker).unwrap_or_else(|e| panic!("{v}: marker {e:?}"));
        let mut doc: serde_json::Value = serde_json::from_slice(&genuine).unwrap();
        let unresolved = doc["unresolved"].as_object().unwrap().clone();
        assert_eq!(unresolved.len(), 1, "{v}: one genuine key");
        let (key, entry) = unresolved.into_iter().next().unwrap();
        assert!(
            key.len() == 64 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
            "{v}: genuine key canonical"
        );
        let new_keys = keys(&key);
        assert_eq!(
            new_keys[0] == key,
            id == "control" || id.starts_with("entries"),
            "{v}: mutation applied"
        );
        doc["unresolved"] = new_keys
            .iter()
            .map(|k| (k.clone(), entry.clone()))
            .collect::<serde_json::Map<_, _>>()
            .into();
        let planted = serde_json::to_vec(&doc).unwrap();
        rewrite_keep_mode(&marker, &planted);
        let planted_key = new_keys[0].clone();

        // Direct Store route.
        {
            let store = Store::open(&dom.dir).unwrap();
            let g = store.authenticate(&dom.creds.g).unwrap();
            let got = g.object_health(&r_s.source_id, false);
            if admissible {
                let oh = got
                    .unwrap()
                    .unwrap_or_else(|| panic!("{v}: direct reconstructed"));
                assert_eq!(
                    (oh.object, oh.cause, oh.health.state),
                    (first_obj.clone(), "missing_object", State::Unknown),
                    "{v}: direct identity"
                );
            } else {
                assert_eq!(
                    got.err(),
                    Some(Error::Unknown),
                    "{v}: direct unknown, not Ok(None)"
                );
                assert_eq!(
                    g.object_health(&r_u.source_id, false).err(),
                    Some(Error::Unknown),
                    "{v}: direct no reliable clean"
                );
            }
        }
        // Queue route + diagnose + unrelated progress.
        let q = Queue::open(&dom.dir, Config::default()).unwrap();
        let check = |q: &Queue, stage: &str| {
            assert_eq!(
                q.object_health(&dom.creds.p, &r_s.source_id, false).err(),
                Some(Error::Denied),
                "{v}: {stage} denied"
            );
            let got = q.object_health(&dom.creds.g, &r_s.source_id, false);
            let rep = q.diagnose(&dom.creds.g, None, 128).unwrap();
            let (dmg, gap, mk) = (
                field(&rep, "damaged_objects"),
                field(&rep, "damage_gap"),
                field(&rep, "damage_marker"),
            );
            let json = serde_json::to_string(&rep).unwrap();
            assert!(
                !json.contains(&planted_key) && !json.contains("reader.health"),
                "{v}: {stage} leak"
            );
            if admissible {
                let oh = got
                    .unwrap()
                    .unwrap_or_else(|| panic!("{v}: {stage} queue reconstructed"));
                assert_eq!(
                    (oh.object, oh.cause, oh.attachment),
                    (first_obj.clone(), "missing_object", false),
                    "{v}: {stage} identity"
                );
                let n = new_keys.len().to_string();
                assert_eq!(
                    (
                        dmg.value.as_deref(),
                        gap.value.as_deref(),
                        mk.value.as_deref()
                    ),
                    (Some(n.as_str()), Some("false"), Some("persistent")),
                    "{v}: {stage} counts"
                );
            } else {
                assert_eq!(
                    got.err(),
                    Some(Error::Unknown),
                    "{v}: {stage} queue unknown, not Ok(None)"
                );
                assert_eq!(
                    q.object_health(&dom.creds.g, &r_s.source_id, true).err(),
                    Some(Error::Unknown),
                    "{v}: {stage} attachment unknown"
                );
                assert!(
                    dmg.value.is_none(),
                    "{v}: {stage} no reliable count, got {:?}",
                    dmg.value
                );
                assert_eq!(
                    (gap.value.as_deref(), mk.value.as_deref()),
                    (Some("true"), Some("process_only")),
                    "{v}: {stage} gap"
                );
            }
        };
        check(&q, "open");
        write_ok(&q, &dom, "mk_ok", &v);
        assert_eq!(
            q.read(&dom.creds.p, &r_u.source_id, 0, 64, WAIT)
                .unwrap()
                .bytes,
            u().as_bytes(),
            "{v}: unaffected read"
        );
        check(&q, "after_progress");
        q.stop(WAIT).unwrap();
        drop(q);
        if admissible {
            continue;
        }
        assert_eq!(
            fs::read(&marker).unwrap(),
            planted,
            "{v}: invalid marker preserved"
        );

        // Operator restores the genuine marker; valid control reopens with exact identity.
        rewrite_keep_mode(&marker, &genuine);
        let q = Queue::open(&dom.dir, Config::default()).unwrap();
        let oh = q
            .object_health(&dom.creds.g, &r_s.source_id, false)
            .unwrap()
            .unwrap_or_else(|| panic!("{v}: restored"));
        assert_eq!(
            (oh.object, oh.cause, oh.health.state),
            (first_obj, "missing_object", State::Unknown),
            "{v}: restored identity"
        );
        let rep = q.diagnose(&dom.creds.g, None, 128).unwrap();
        assert_eq!(
            (
                field(&rep, "damaged_objects").value.as_deref(),
                field(&rep, "damage_gap").value.as_deref()
            ),
            (Some("1"), Some("false")),
            "{v}: restored counts"
        );
        q.stop(WAIT).unwrap();
    }
}
