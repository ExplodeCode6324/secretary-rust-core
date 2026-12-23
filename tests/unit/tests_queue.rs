//! WP04 queue, admission, stop, identity and system pressure/stop tests:
//! a08 (non-lockloss), a09, d01, d02, d03 (non-lockloss), d05,
//! plus system `stop` (graceful + forced SIGKILL) and system `pressure` (queue + WAL).
//!
//! Actual writer lock-loss tests live exclusively in `tests/unit/tests_lockloss.rs`.
#![allow(clippy::bool_assert_comparison)]

use crate::diagnostics::State;
use crate::log::{Entry, Filter, Span, WalMonitor, WalSample, WalState};
use crate::queue::{Config, Lane, Phase, Queue, revision_next};
use crate::{Credentials, Error, Receipt, Recovery, SourceId, Status, Store, probe};
use serde_json::{Value, json};
use std::cell::Cell;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, mpsc};
use std::time::{Duration, Instant};

const C: &str = "c";
const C2: &str = "c2";
const C_U: &str = "c_u";
const T_LEN: usize = 600;
const WAIT: Duration = Duration::from_secs(10);
const BOUND: Duration = Duration::from_secs(2);

const ENV_CHILD: &str = "WP04_QUEUE_CHILD";
const ENV_LOCK_PROBE: &str = "WP04_QUEUE_LOCK_PROBE";
const ENV_DIR: &str = "WP04_QUEUE_DIR";
const HIT: &str = "WP04-QUEUE-HIT ";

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

fn workspace() -> tempfile::TempDir {
    let mut b = tempfile::Builder::new();
    b.prefix("wp04-queue-");
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => b.tempdir_in(root),
        None => b.tempdir(),
    }
    .expect("private workspace")
}

fn creds_path(dir: &Path) -> PathBuf {
    dir.with_extension("creds.json")
}

struct Domain {
    _ws: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
}

impl Domain {
    fn new() -> (Self, Status) {
        let ws = workspace();
        let dir = ws.path().join("d");
        let (store, creds) = Store::create(&dir).expect("Store::create");
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(creds_path(&dir))
            .and_then(|mut f| f.write_all(&serde_json::to_vec(&creds).unwrap()))
            .expect("write creds");
        let s0 = store.status().expect("status");
        drop(store);
        (
            Self {
                _ws: ws,
                dir,
                creds,
            },
            s0,
        )
    }

    fn preload_u(&self) -> Receipt {
        let store = Store::open(&self.dir).expect("open preload");
        let r = store
            .authenticate(&self.creds.p)
            .unwrap()
            .append(C_U, u(), None)
            .unwrap();
        drop(store);
        r
    }
}

fn small_cfg() -> Config {
    Config {
        capacity: 4,
        foreground: 1,
        receipts: 1,
        ttl: Duration::from_secs(5),
        hook: None,
    }
}

fn lib_name(n: &str) -> String {
    let m = module_path!();
    format!("{}::{n}", m.split_once("::").map_or(m, |p| p.1))
}

fn reset_hooks() {
    probe::observe(|_| {});
    probe::on_boundary(|_, _| {});
}

// ------------------------------------------------ Cross-process lock probe child

fn child_lock_probe(n: &str) -> bool {
    let Ok(target) = std::env::var(ENV_LOCK_PROBE) else {
        return false;
    };
    assert_eq!(target, lib_name(n), "lock probe child routed to wrong test");
    let dir = PathBuf::from(std::env::var(ENV_DIR).unwrap());
    let res = Store::open(&dir);
    assert_eq!(
        res.err(),
        Some(Error::Busy),
        "{n}: cross-process Store::open must return Busy while parent holds lock"
    );
    let w = json!({
        "pid": std::process::id(),
        "result": "Busy",
    });
    {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "\n{HIT}{w}");
        let _ = out.flush();
    }
    true
}

fn probe_child_lock_busy(n: &str, dir: &Path) -> Value {
    let name = lib_name(n);
    let output = Command::new(std::env::current_exe().unwrap())
        .args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(ENV_LOCK_PROBE, &name)
        .env(ENV_DIR, dir)
        .env_remove(ENV_CHILD)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .expect("spawn lock probe child");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "{n}: lock probe child failed ({:?}); stderr: {stderr}",
        output.status
    );
    let line = stdout
        .lines()
        .find_map(|l| l.find(HIT).map(|idx| &l[idx + HIT.len()..]))
        .unwrap_or_else(|| {
            panic!("{n}: lock probe child did not emit witness; stdout: {stdout}; stderr: {stderr}")
        });
    let witness: Value = serde_json::from_str(line).expect("parse lock probe witness");
    assert_ne!(
        witness["pid"].as_u64(),
        Some(u64::from(std::process::id())),
        "{n}: lock probe must run in a separate process"
    );
    assert_eq!(
        witness["result"],
        json!("Busy"),
        "{n}: lock probe result must be Busy"
    );
    witness
}

// ------------------------------------------------ SIGKILL child for forced_exit

fn child_forced_stop(n: &str) -> bool {
    let Ok(target) = std::env::var(ENV_CHILD) else {
        return false;
    };
    assert_eq!(target, lib_name(n), "child routed to wrong test");
    let dir = PathBuf::from(std::env::var(ENV_DIR).unwrap());
    let creds: Credentials = serde_json::from_slice(&fs::read(creds_path(&dir)).unwrap()).unwrap();
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (_rel_tx, rel_rx) = mpsc::channel::<()>();
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let armed = Arc::new(AtomicBool::new(true));
    let parked = Arc::new(AtomicBool::new(false));
    let parked_c = Arc::clone(&parked);
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "writer_started" {
                let hit_tx = hit_tx.clone();
                let rel_rx = Arc::clone(&rel_rx);
                let armed = Arc::clone(&armed);
                let parked_c = Arc::clone(&parked_c);
                probe::on_boundary(move |stage, key| {
                    if stage == "before_commit" && key == C && armed.swap(false, SeqCst) {
                        parked_c.store(true, SeqCst);
                        hit_tx.send(()).expect("child notify before_commit");
                        // Park until SIGKILL (never released by child).
                        let _ = rel_rx
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .recv_timeout(Duration::from_secs(60));
                        parked_c.store(false, SeqCst);
                    }
                });
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&dir, cfg).expect("child Queue::open");
    let _ticket = q
        .submit(Lane::Normal, &creds.p, C, t(), Some(x()))
        .expect("child submit c");
    hit_rx.recv_timeout(WAIT).expect("child before_commit hit");
    // Issue stop with short timeout -> must time out Unknown within bound while still parked.
    let stop_t0 = Instant::now();
    let stop_res = q.stop(Duration::from_millis(40));
    let stop_elapsed = stop_t0.elapsed();
    assert_eq!(
        stop_res,
        Err(Error::Unknown),
        "child stop must time out Unknown"
    );
    assert!(stop_elapsed < BOUND, "child stop timeout must stay bounded");
    assert!(
        parked.load(SeqCst),
        "child writer must still be parked after stop timeout"
    );
    assert_eq!(
        q.submit(Lane::Normal, &creds.p, C2, u(), None).err(),
        Some(Error::Stopped),
        "child admission must stay closed"
    );
    let ctl_t0 = Instant::now();
    let ctl = q.control();
    assert!(
        ctl_t0.elapsed() < BOUND,
        "child control() must stay bounded"
    );
    // Witness intentionally omits all credentials/tokens.
    let w = json!({
        "pid": std::process::id(),
        "stage": "before_commit",
        "key": C,
        "phase": format!("{:?}", ctl.phase),
        "active": ctl.active,
        "boot": ctl.boot,
        "stop_elapsed_ms": stop_elapsed.as_millis() as u64,
    });
    {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "\n{HIT}{w}");
        let _ = out.flush();
    }
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    std::process::exit(86);
}

fn spawn_and_sigkill_stop_child(n: &str, dir: &Path, while_parked: impl FnOnce()) -> Value {
    let name = lib_name(n);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(ENV_CHILD, &name)
        .env(ENV_DIR, dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn forced_exit child");
    // Retain stdin pipe handle until after child.wait() so child stays parked until SIGKILL.
    let stdin = child.stdin.take();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(idx) = line.find(HIT) {
                let _ = tx.send(line[idx + HIT.len()..].to_owned());
            }
        }
    });
    let mut witness: Value = match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(line) => serde_json::from_str(&line).expect("parse witness"),
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            let mut err = String::new();
            let _ = child.stderr.take().unwrap().read_to_string(&mut err);
            panic!("{n}: child did not reach forced_exit witness ({e:?}); stderr: {err}");
        }
    };
    assert_eq!(
        witness["pid"],
        json!(child.id()),
        "{n}: witness pid mismatch"
    );
    assert!(child.try_wait().unwrap().is_none(), "{n}: child not parked");
    while_parked();
    child.kill().expect("SIGKILL child");
    let status = child.wait().expect("reap child");
    drop(stdin);
    assert_eq!(
        status.signal(),
        Some(9),
        "{n}: child must terminate by signal 9"
    );
    witness["signal"] = json!(9);
    witness
}

fn emit_sanitized_witness(variant: &str, creds: &Credentials, dir: &Path, evidence: &Value) {
    let line = evidence.to_string();
    for tok in [&creds.p, &creds.g, &creds.q] {
        assert!(
            !line.contains(tok.as_str()),
            "{variant}: witness must not leak credential token"
        );
    }
    let dir_str = dir.to_string_lossy();
    assert!(
        !line.contains(dir_str.as_ref()),
        "{variant}: witness must not leak private domain path"
    );
    if let Some(parent) = dir.parent() {
        let parent_str = parent.to_string_lossy();
        if !parent_str.is_empty() {
            assert!(
                !line.contains(parent_str.as_ref()),
                "{variant}: witness must not leak private workspace path"
            );
        }
    }
    assert!(
        !line.contains(&t()[..32]) && !line.contains(&u()[..16]),
        "{variant}: witness must not leak original payload"
    );
    println!("WP04-SIGKILL-WITNESS {line}");
}

// ------------------------------------------------------------------ a08

#[test]
fn t01_04_tx_cut_a08_append_held_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_a08_append_held_none_c_normal_wp04";
    let (dom, s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open");
    assert_eq!(q.control().phase, Phase::Ready, "{V}: Ready while held");
    assert_eq!(
        Store::open(&dom.dir).err(),
        Some(Error::Busy),
        "{V}: second writer refused while queue holds lock"
    );
    let r = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("append while held");
    assert_eq!(r.command_id, C);
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: committed"
    );
    let st = q.probe(WAIT).expect("probe");
    assert_eq!(st.tx_head, s0.tx_head + 1, "{V}: one tx committed");
    let pg = q.read(&dom.creds.p, &r.source_id, 0, T_LEN, WAIT).unwrap();
    assert!(pg.done && pg.bytes == t().as_bytes(), "{V}: readback");
    q.stop(WAIT).expect("clean stop");
}

#[test]
fn t01_04_tx_cut_a08_append_stopping_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_a08_append_stopping_none_c_normal_wp04";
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
                hit_tx
                    .send(())
                    .expect("a08_stopping notify before_dispatch");
                rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("a08_stopping writer must stay parked until explicit release");
                parked_c.store(false, SeqCst);
            }
        })),
        ..Config::default()
    };
    let q = Arc::new(Queue::open(&dom.dir, cfg).expect("Queue::open"));
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .expect("submit c");
    hit_rx.recv_timeout(WAIT).expect("writer active on c");

    let q_stop = Arc::clone(&q);
    let stopper = std::thread::spawn(move || q_stop.stop(WAIT));
    // Wait until phase becomes Stopping.
    let deadline = Instant::now() + WAIT;
    while q.control().phase != Phase::Stopping && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        q.control().phase,
        Phase::Stopping,
        "{V}: phase must be Stopping"
    );
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.p, C2, u(), None).err(),
        Some(Error::Stopped),
        "{V}: new work refused while Stopping"
    );
    assert_eq!(
        Store::open(&dom.dir).err(),
        Some(Error::Busy),
        "{V}: lock retained while stopping with active write"
    );
    assert!(
        parked.load(SeqCst),
        "{V}: writer must still be parked after Stopping checks"
    );
    rel_tx.send(()).expect("release a08_stopping writer");
    let r = t1.wait(WAIT).expect("in-flight c finishes");
    stopper.join().unwrap().expect("stop completes");
    assert!(
        !parked.load(SeqCst),
        "{V}: writer resumed after explicit release"
    );
    assert_eq!(q.control().phase, Phase::Closed, "{V}: Closed after drain");
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: c committed"
    );
    assert_eq!(
        q.committed(&dom.creds.p, C2, WAIT),
        Ok(false),
        "{V}: c2 absent"
    );
    drop(q);

    let store = Store::open(&dom.dir).expect("reopen");
    assert_eq!(
        store
            .authenticate(&dom.creds.p)
            .unwrap()
            .receipt(C)
            .unwrap(),
        Some(r)
    );
}

#[test]
fn t01_04_tx_cut_a08_append_closed_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_a08_append_closed_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open");
    let r = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("commit c");
    q.stop(WAIT).expect("stop");
    assert_eq!(q.control().phase, Phase::Closed, "{V}: phase Closed");
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.p, C2, u(), None).err(),
        Some(Error::Stopped),
        "{V}: closed handle cannot write"
    );
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: committed lookup stays available until drop"
    );
    drop(q);
    let store = Store::open(&dom.dir).expect("reopen after close");
    let p = store.authenticate(&dom.creds.p).unwrap();
    assert_eq!(p.receipt(C).unwrap(), Some(r), "{V}: c survived");
    assert_eq!(p.receipt(C2).unwrap(), None, "{V}: c2 never written");
}

// ------------------------------------------------------------------ a09

#[test]
fn t01_04_tx_cut_a09_stop_drained_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_a09_stop_drained_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open");
    let r = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("commit c");
    q.stop(WAIT).expect("stop drained");
    let ctl = q.control();
    assert_eq!(
        (ctl.phase, ctl.depth, ctl.active),
        (Phase::Closed, 0, false),
        "{V}: drained"
    );
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: receipt available"
    );
    drop(q);
    let q2 = Queue::open(&dom.dir, Config::default()).expect("reopen");
    assert!(
        !q2.control().prior_gap,
        "{V}: clean stop leaves prior_gap false"
    );
    let r2 = q2
        .submit(Lane::Normal, &dom.creds.p, C_U, u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("next write");
    assert_ne!(r2.source_id, r.source_id);
    q2.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_a09_stop_pending_write_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_a09_stop_pending_write_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let armed = Arc::new(AtomicBool::new(true));
    let parked = Arc::new(AtomicBool::new(false));
    let parked_c = Arc::clone(&parked);
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "writer_started" {
                let hit_tx = hit_tx.clone();
                let rel_rx = Arc::clone(&rel_rx);
                let armed = Arc::clone(&armed);
                let parked_c = Arc::clone(&parked_c);
                probe::on_boundary(move |stage, key| {
                    if stage == "before_commit" && key == C && armed.swap(false, SeqCst) {
                        parked_c.store(true, SeqCst);
                        hit_tx.send(()).expect("a09_pending notify before_commit");
                        rel_rx
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .recv_timeout(WAIT)
                            .expect("a09_pending writer must stay parked until explicit release");
                        parked_c.store(false, SeqCst);
                    }
                });
            }
        })),
        ..Config::default()
    };
    let q = Arc::new(Queue::open(&dom.dir, cfg).expect("Queue::open"));
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .expect("submit c");
    hit_rx.recv_timeout(WAIT).expect("c at before_commit");
    // Stop while write is pending; release only after bounded checks confirm fault holds.
    let q_s = Arc::clone(&q);
    let stopper = std::thread::spawn(move || q_s.stop(WAIT));
    let dl = Instant::now() + WAIT;
    while q.control().phase != Phase::Stopping && Instant::now() < dl {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(q.control().phase, Phase::Stopping, "{V}: Stopping");
    assert_eq!(q.control().pending_total, 1, "{V}: pending write tracked");
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.p, C2, u(), None).err(),
        Some(Error::Stopped),
        "{V}: closed admission"
    );
    assert_eq!(
        Store::open(&dom.dir).err(),
        Some(Error::Busy),
        "{V}: lock held"
    );
    assert!(
        parked.load(SeqCst),
        "{V}: writer must still be parked after bounded checks"
    );
    rel_tx.send(()).expect("release a09_pending writer");
    let r = t1.wait(WAIT).expect("pending write commits");
    stopper.join().unwrap().expect("stop succeeds after drain");
    assert!(
        !parked.load(SeqCst),
        "{V}: writer resumed after explicit release"
    );
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: committed"
    );
    drop(q);
    let store = Store::open(&dom.dir).unwrap();
    assert_eq!(
        store
            .authenticate(&dom.creds.p)
            .unwrap()
            .receipt(C)
            .unwrap(),
        Some(r)
    );
}

fn stop_deadline_case(variant: &str, hold_ms: u64, stop_ms: u64, expect_ok: bool) {
    reset_hooks();
    let (dom, _s0) = Domain::new();
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let armed = Arc::new(AtomicBool::new(true));
    let parked = Arc::new(AtomicBool::new(false));
    let parked_c = Arc::clone(&parked);
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "writer_started" {
                let hit_tx = hit_tx.clone();
                let rel_rx = Arc::clone(&rel_rx);
                let armed = Arc::clone(&armed);
                let parked_c = Arc::clone(&parked_c);
                probe::on_boundary(move |stage, key| {
                    if stage == "before_commit" && key == C && armed.swap(false, SeqCst) {
                        parked_c.store(true, SeqCst);
                        hit_tx.send(()).expect("stop_deadline notify before_commit");
                        rel_rx
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .recv_timeout(WAIT)
                            .expect("stop_deadline writer must stay parked until explicit release");
                        parked_c.store(false, SeqCst);
                    }
                });
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&dom.dir, cfg).expect("Queue::open");
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .expect("submit c");
    hit_rx.recv_timeout(WAIT).expect("c at before_commit");

    if expect_ok {
        let parked_r = Arc::clone(&parked);
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(hold_ms));
            assert!(
                parked_r.load(SeqCst),
                "writer must stay parked until scheduled release"
            );
            rel_tx
                .send(())
                .expect("release stop_deadline_before writer");
        });
        let res = q.stop(Duration::from_millis(stop_ms));
        releaser.join().unwrap();
        assert_eq!(res, Ok(()), "{variant}: stop should finish within deadline");
        assert_eq!(q.control().phase, Phase::Closed, "{variant}: Closed");
    } else {
        let t0 = Instant::now();
        let res = q.stop(Duration::from_millis(stop_ms));
        assert!(
            t0.elapsed() < BOUND,
            "{variant}: stop timeout must stay bounded"
        );
        assert_eq!(
            res,
            Err(Error::Unknown),
            "{variant}: timeout must return Unknown, never prove noncommit"
        );
        assert!(
            parked.load(SeqCst),
            "{variant}: writer must still be parked when stop times out"
        );
        assert_eq!(
            q.control().phase,
            Phase::Stopping,
            "{variant}: phase stays Stopping"
        );
        assert_eq!(
            Store::open(&dom.dir).err(),
            Some(Error::Busy),
            "{variant}: lock held until write finishes"
        );
        rel_tx
            .send(())
            .expect("release stop_deadline timeout writer");
    }
    let r = t1.wait(WAIT).expect("writer completes c once released");
    q.stop(WAIT).expect("final stop after release");
    assert!(
        !parked.load(SeqCst),
        "{variant}: writer resumed after explicit release"
    );
    assert_eq!(
        q.control().phase,
        Phase::Closed,
        "{variant}: Closed after drain"
    );
    drop(q);

    let store = Store::open(&dom.dir).expect("reopen");
    let p = store.authenticate(&dom.creds.p).unwrap();
    assert_eq!(
        p.receipt(C).unwrap(),
        Some(r),
        "{variant}: c reconciled by original key"
    );
    p.append(C_U, u(), None).expect("next work after reopen");
}

#[test]
fn t01_04_tx_cut_a09_stop_deadline_before_none_c_normal_wp04() {
    // Finishes clearly before deadline.
    stop_deadline_case(
        "t01_04_tx_cut_a09_stop_deadline_before_none_c_normal_wp04",
        25,
        2_000,
        true,
    );
}

#[test]
fn t01_04_tx_cut_a09_stop_deadline_equal_none_c_normal_wp04() {
    // Zero-margin deadline while write is parked: timeout Unknown,
    // then drains cleanly once released.
    stop_deadline_case(
        "t01_04_tx_cut_a09_stop_deadline_equal_none_c_normal_wp04",
        0,
        20,
        false,
    );
}

#[test]
fn t01_04_tx_cut_a09_stop_deadline_after_none_c_normal_wp04() {
    // Exceeds deadline -> Unknown; does not prove noncommit; completes after release.
    stop_deadline_case(
        "t01_04_tx_cut_a09_stop_deadline_after_none_c_normal_wp04",
        0,
        25,
        false,
    );
}

#[test]
fn t01_04_tx_cut_a09_stop_forced_exit_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_a09_stop_forced_exit_none_c_normal_wp04";
    if child_forced_stop(V) {
        return;
    }
    reset_hooks();
    let (dom, _s0) = Domain::new();
    let ru = dom.preload_u();
    let witness = spawn_and_sigkill_stop_child(V, &dom.dir, || {
        assert_eq!(
            Store::open(&dom.dir).err(),
            Some(Error::Busy),
            "{V}: another process cannot steal lock while child writer is parked"
        );
    });
    let w_str = witness.to_string();
    for tok in [&dom.creds.p, &dom.creds.g, &dom.creds.q] {
        assert!(
            !w_str.contains(tok),
            "{V}: witness must not leak credential token"
        );
    }
    assert_eq!(
        witness["stage"],
        json!("before_commit"),
        "{V}: witness stage ({w_str})"
    );
    assert_eq!(witness["key"], json!(C), "{V}: witness key ({w_str})");
    assert_eq!(
        witness["phase"],
        json!("Stopping"),
        "{V}: child was Stopping ({w_str})"
    );
    assert_eq!(witness["signal"], json!(9), "{V}: child signal 9 ({w_str})");

    // Cold reopen in parent process: bounded control, prior_gap true, c absent, u intact.
    let q = Queue::open(&dom.dir, Config::default()).expect("cold reopen Queue");
    let ctl_t0 = Instant::now();
    let ctl = q.control();
    let ctl_elapsed = ctl_t0.elapsed();
    assert!(ctl_elapsed < BOUND, "{V}: cold reopen control() bounded");
    assert!(
        ctl.prior_gap,
        "{V}: forced exit must set prior_gap ({w_str})"
    );
    let c_committed = q.committed(&dom.creds.p, C, WAIT);
    let u_committed = q.committed(&dom.creds.p, C_U, WAIT);
    assert_eq!(c_committed, Ok(false), "{V}: c rolled back ({w_str})");
    assert_eq!(u_committed, Ok(true), "{V}: u intact ({w_str})");
    assert_ne!(
        ctl.boot,
        witness["boot"].as_str().unwrap_or(""),
        "{V}: new boot id"
    );
    q.stop(WAIT).expect("stop before store reconcile");
    drop(q);

    // Reconcile pending original key C once, verify real readback of C & next write C2.
    let store = Store::open(&dom.dir).expect("Store::open reconcile");
    let p = store.authenticate(&dom.creds.p).unwrap();
    let r = match p.recover(C, t(), Some(x())).unwrap() {
        Recovery::Reentered(r) => r,
        other => panic!("{V}: expected Reentered, got {other:?} ({w_str})"),
    };
    assert_eq!(
        p.append(C, t(), Some(x())).unwrap(),
        r,
        "{V}: original key C replays idempotently"
    );
    assert_eq!(
        p.read(&r.source_id, 0, T_LEN).unwrap().bytes,
        t().as_bytes(),
        "{V}: C text readback"
    );
    assert_eq!(
        p.attachment(&r.source_id).unwrap(),
        x(),
        "{V}: C attachment readback"
    );
    assert_eq!(p.receipt(C_U).unwrap(), Some(ru), "{V}: u unchanged");
    let r2 = p
        .append(C2, u(), None)
        .expect("new write after forced_exit recovery");
    assert_ne!(r2.source_id, r.source_id);
    assert_eq!(
        p.read(&r2.source_id, 0, 64).unwrap().bytes,
        u().as_bytes(),
        "{V}: next write C2 readback"
    );

    let evidence = json!({
        "test": V,
        "pid": witness["pid"],
        "key": witness["key"],
        "stage": witness["stage"],
        "phase": witness["phase"],
        "active": witness["active"],
        "stop_elapsed_ms": witness["stop_elapsed_ms"],
        "signal": witness["signal"],
        "child_boot": witness["boot"],
        "reopen_boot": ctl.boot,
        "reopen_prior_gap": ctl.prior_gap,
        "reopen_control_ms": ctl_elapsed.as_millis() as u64,
        "reopen_c_committed": matches!(c_committed, Ok(true)),
        "reopen_u_committed": matches!(u_committed, Ok(true)),
        "reconcile": "Reentered",
        "reconciled_key": r.command_id,
        "reconciled_source_id": r.source_id.0,
        "next_key": r2.command_id,
        "next_source_id": r2.source_id.0,
    });
    emit_sanitized_witness(V, &dom.creds, &dom.dir, &evidence);
}

// ------------------------------------------------------------------ d01

#[test]
fn t01_04_tx_cut_d01_enqueue_free_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d01_enqueue_free_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, small_cfg()).expect("Queue::open");
    q.pause(true);
    // Shared partition has 2 slots; fill 1, leaving 1 free ordinary slot.
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, "n1", u(), None)
        .unwrap();
    assert_eq!(q.control().occupied, [1, 0, 0], "{V}: 1 shared occupied");
    let t2 = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap();
    let ctl = q.control();
    assert_eq!(
        ctl.occupied,
        [2, 0, 0],
        "{V}: second ordinary enters free slot"
    );
    assert_eq!(
        (ctl.depth, ctl.rejections),
        (2, 0),
        "{V}: depth 2, 0 rejections"
    );
    assert!(ctl.bytes > T_LEN, "{V}: retained bytes tracked");
    q.pause(false);
    let r1 = t1.wait(WAIT).unwrap();
    let r2 = t2.wait(WAIT).unwrap();
    assert_ne!(r1.source_id, r2.source_id);
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: c committed"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d01_enqueue_normal_full_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d01_enqueue_normal_full_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, small_cfg()).expect("Queue::open");
    q.pause(true);
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, "n1", u(), None)
        .unwrap();
    let t2 = q
        .submit(Lane::Normal, &dom.creds.p, "n2", u(), None)
        .unwrap();
    // Shared partition full (2/2); ordinary work MUST NOT consume FG or Receipt reserves.
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
            .err(),
        Some(Error::Busy),
        "{V}: normal cannot consume reserves"
    );
    let ctl = q.control();
    assert_eq!(ctl.occupied, [2, 0, 0], "{V}: reserves untouched");
    assert_eq!(ctl.rejections, 1, "{V}: rejection counted");
    q.pause(false);
    t1.wait(WAIT).unwrap();
    t2.wait(WAIT).unwrap();
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(false),
        "{V}: Busy key must never late-commit"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d01_enqueue_foreground_reserved_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d01_enqueue_foreground_reserved_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, small_cfg()).expect("Queue::open");
    q.pause(true);
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, "n1", u(), None)
        .unwrap();
    let t2 = q
        .submit(Lane::Normal, &dom.creds.p, "n2", u(), None)
        .unwrap();
    let tfg = q
        .submit(Lane::Foreground, &dom.creds.p, C, t(), Some(x()))
        .expect("FG enters FG reserve");
    let ctl = q.control();
    assert_eq!(ctl.occupied, [2, 1, 0], "{V}: FG reserve occupied");
    assert_eq!(ctl.depth, 3, "{V}: depth 3");
    q.pause(false);
    t1.wait(WAIT).unwrap();
    t2.wait(WAIT).unwrap();
    let r = tfg.wait(WAIT).expect("FG commits");
    assert_eq!(r.command_id, C);
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: FG receipt committed"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d01_enqueue_receipt_reserved_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d01_enqueue_receipt_reserved_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, small_cfg()).expect("Queue::open");
    q.pause(true);
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, "n1", u(), None)
        .unwrap();
    let t2 = q
        .submit(Lane::Normal, &dom.creds.p, "n2", u(), None)
        .unwrap();
    let trec = q
        .submit(Lane::Receipt, &dom.creds.p, C, t(), Some(x()))
        .expect("Receipt enters Receipt reserve");
    let ctl = q.control();
    assert_eq!(ctl.occupied, [2, 0, 1], "{V}: Receipt reserve occupied");
    assert_eq!(ctl.depth, 3, "{V}: depth 3");
    q.pause(false);
    t1.wait(WAIT).unwrap();
    t2.wait(WAIT).unwrap();
    let r = trec.wait(WAIT).expect("Receipt commits");
    assert_eq!(r.command_id, C);
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: Receipt committed"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d01_enqueue_all_full_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d01_enqueue_all_full_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, small_cfg()).expect("Queue::open");
    q.pause(true);
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, "n1", u(), None)
        .unwrap();
    let t2 = q
        .submit(Lane::Normal, &dom.creds.p, "n2", u(), None)
        .unwrap();
    let tfg = q
        .submit(Lane::Foreground, &dom.creds.p, "fg1", u(), None)
        .unwrap();
    let trec = q
        .submit(Lane::Receipt, &dom.creds.p, "rc1", u(), None)
        .unwrap();
    assert_eq!(q.control().occupied, [2, 1, 1], "{V}: all partitions full");
    assert_eq!(
        q.submit(Lane::Foreground, &dom.creds.p, C, t(), Some(x()))
            .err(),
        Some(Error::Busy),
        "{V}: fresh FG rejected Busy when all full"
    );
    assert_eq!(q.control().rejections, 1, "{V}: rejection counted");
    q.pause(false);
    for (k, tk) in [("n1", t1), ("n2", t2), ("fg1", tfg), ("rc1", trec)] {
        let r = tk
            .wait(WAIT)
            .unwrap_or_else(|e| panic!("{V}: accepted {k} failed: {e:?}"));
        assert_eq!(r.command_id, k);
    }
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(false),
        "{V}: rejected FG key must not commit"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d01_enqueue_drained_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d01_enqueue_drained_none_c_normal_wp04";
    let (dom, s0) = Domain::new();
    let q = Queue::open(&dom.dir, small_cfg()).expect("Queue::open");
    q.pause(true);
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, "n1", u(), None)
        .unwrap();
    let t2 = q
        .submit(Lane::Normal, &dom.creds.p, "n2", u(), None)
        .unwrap();
    let tfg = q
        .submit(Lane::Foreground, &dom.creds.p, "fg1", u(), None)
        .unwrap();
    let trec = q
        .submit(Lane::Receipt, &dom.creds.p, "rc1", u(), None)
        .unwrap();
    assert_eq!(
        q.submit(Lane::Foreground, &dom.creds.p, C, t(), Some(x()))
            .err(),
        Some(Error::Busy),
        "{V}: initially Busy"
    );
    q.pause(false);
    for tk in [t1, t2, tfg, trec] {
        tk.wait(WAIT).unwrap();
    }
    assert_eq!(q.control().depth, 0, "{V}: drained");
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(false),
        "{V}: still absent before retry"
    );
    let r = q
        .submit(Lane::Foreground, &dom.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("resubmitted C commits once");
    assert_eq!(r.command_id, C);
    let st = q.probe(WAIT).unwrap();
    assert_eq!(st.tx_head, s0.tx_head + 5, "{V}: exactly 5 commits total");
    q.stop(WAIT).unwrap();
}

fn assert_invalid_open_preserves_domain(variant: &str, cfg: Config) {
    reset_hooks();
    let (dom, s0) = Domain::new();
    let err = Queue::open(&dom.dir, cfg).expect_err("invalid config must be rejected");
    assert_eq!(
        err,
        Error::Invalid,
        "{variant}: Queue::open must return Invalid"
    );
    let store =
        Store::open(&dom.dir).expect("rejected Queue::open must not hold lock or corrupt domain");
    assert_eq!(
        store.status().unwrap(),
        s0,
        "{variant}: rejected open leaves domain counters unchanged"
    );
    drop(store);
    let q = Queue::open(&dom.dir, small_cfg()).expect("valid reopen after invalid open");
    assert_eq!(
        q.control().phase,
        Phase::Ready,
        "{variant}: valid reopen enters Ready"
    );
    let r = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("new work after invalid open");
    assert_eq!(r.command_id, C);
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{variant}: new work committed"
    );
    q.stop(WAIT).expect("clean stop after valid reopen");
}

#[test]
fn t01_04_tx_cut_d01_config_limits_first_sub_underflow_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d01_config_limits_first_sub_underflow_none_c_normal_wp04";
    // capacity (4) < foreground (5): fails at the first checked_sub before the second runs.
    assert_invalid_open_preserves_domain(
        V,
        Config {
            foreground: 5,
            ..small_cfg()
        },
    );
}

#[test]
fn t01_04_tx_cut_d01_config_limits_second_sub_underflow_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d01_config_limits_second_sub_underflow_none_c_normal_wp04";
    // capacity (4) - foreground (1) = 3, then 3 < receipts (4): fails at the second checked_sub.
    assert_invalid_open_preserves_domain(
        V,
        Config {
            receipts: 4,
            ..small_cfg()
        },
    );
}

#[test]
fn t01_04_tx_cut_d01_config_limits_shared_zero_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d01_config_limits_shared_zero_none_c_normal_wp04";
    // capacity (2) == foreground (1) + receipts (1): both checked_sub succeed, shared == 0.
    assert_invalid_open_preserves_domain(
        V,
        Config {
            capacity: 2,
            ..small_cfg()
        },
    );
}

#[test]
fn t01_04_tx_cut_d01_config_limits_shared_one_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d01_config_limits_shared_one_none_c_normal_wp04";
    let (dom, s0) = Domain::new();
    // Positive boundary: capacity (3) - foreground (1) - receipts (1) == 1 shared slot.
    let cfg = Config {
        capacity: 3,
        ..small_cfg()
    };
    let q = Queue::open(&dom.dir, cfg).expect("shared=1 config must start");
    let ctl0 = q.control();
    assert_eq!(
        (ctl0.phase, ctl0.capacity),
        (Phase::Ready, 3),
        "{V}: Ready with capacity 3"
    );
    q.pause(true);
    let tn = q
        .submit(Lane::Normal, &dom.creds.p, "s1_n", u(), None)
        .unwrap();
    assert_eq!(
        q.control().occupied,
        [1, 0, 0],
        "{V}: single shared slot occupied"
    );
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.p, "s1_n_rej", u(), None)
            .err(),
        Some(Error::Busy),
        "{V}: second normal cannot consume reserves when shared=1 is full"
    );
    let tfg = q
        .submit(Lane::Foreground, &dom.creds.p, "s1_fg", u(), None)
        .unwrap();
    let trec = q
        .submit(Lane::Receipt, &dom.creds.p, "s1_rc", u(), None)
        .unwrap();
    assert_eq!(
        q.control().occupied,
        [1, 1, 1],
        "{V}: all three 1-slot partitions full"
    );
    assert_eq!(
        q.submit(Lane::Foreground, &dom.creds.p, "s1_fg_rej", u(), None)
            .err(),
        Some(Error::Busy),
        "{V}: extra foreground rejected when all partitions full"
    );
    assert_eq!(
        q.control().rejections,
        2,
        "{V}: two Busy rejections recorded"
    );
    q.pause(false);
    for (k, tk) in [("s1_n", tn), ("s1_fg", tfg), ("s1_rc", trec)] {
        let r = tk
            .wait(WAIT)
            .unwrap_or_else(|e| panic!("{V}: accepted {k} failed: {e:?}"));
        assert_eq!(r.command_id, k);
    }
    assert_eq!(
        q.committed(&dom.creds.p, "s1_n_rej", WAIT),
        Ok(false),
        "{V}: rejected normal absent"
    );
    assert_eq!(
        q.committed(&dom.creds.p, "s1_fg_rej", WAIT),
        Ok(false),
        "{V}: rejected FG absent"
    );
    assert_eq!(
        q.probe(WAIT).unwrap().tx_head,
        s0.tx_head + 3,
        "{V}: exactly 3 commits"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d01_config_limits_foreground_zero_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d01_config_limits_foreground_zero_none_c_normal_wp04";
    assert_invalid_open_preserves_domain(
        V,
        Config {
            foreground: 0,
            ..small_cfg()
        },
    );
}

#[test]
fn t01_04_tx_cut_d01_config_limits_receipts_zero_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d01_config_limits_receipts_zero_none_c_normal_wp04";
    assert_invalid_open_preserves_domain(
        V,
        Config {
            receipts: 0,
            ..small_cfg()
        },
    );
}

#[test]
fn t01_04_tx_cut_d01_config_limits_ttl_rounds_to_zero_ms_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d01_config_limits_ttl_rounds_to_zero_ms_none_c_normal_wp04";
    // Effective TTL rounds down via Duration::as_millis() to 0ms.
    assert_invalid_open_preserves_domain(
        &format!("{V}:sub_ms"),
        Config {
            ttl: Duration::from_nanos(999_999),
            ..small_cfg()
        },
    );
    assert_invalid_open_preserves_domain(
        &format!("{V}:zero"),
        Config {
            ttl: Duration::ZERO,
            ..small_cfg()
        },
    );
}

#[test]
fn t01_04_tx_cut_d01_config_limits_ttl_one_ms_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d01_config_limits_ttl_one_ms_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    // Positive boundary: exact 1ms TTL starts normally, with lease bounded to 1ms.
    let cfg = Config {
        ttl: Duration::from_millis(1),
        ..small_cfg()
    };
    let q = Queue::open(&dom.dir, cfg).expect("ttl=1ms config must start");
    assert_eq!(q.control().phase, Phase::Ready, "{V}: Ready with ttl=1ms");
    let _st = q.probe(BOUND).expect("probe succeeds with ttl=1ms");
    let sup = q.supervisor();
    assert_eq!(
        sup.valid_until,
        sup.observed_at.saturating_add(1),
        "{V}: probe lease window is strictly 1ms"
    );
    // Avoid depending on millisecond scheduling luck: short TTL may already be expired.
    assert!(
        matches!(
            (sup.state, sup.reason),
            (State::Healthy, "probe_ok") | (State::Unknown, "expired")
        ),
        "{V}: short 1ms TTL does not guarantee remaining Healthy ({sup:?})"
    );
    let r = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("write commits with ttl=1ms");
    assert_eq!(r.command_id, C);
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: committed with ttl=1ms"
    );
    q.stop(WAIT).unwrap();
}

// ------------------------------------------------------------------ d02

#[test]
fn t01_04_tx_cut_d02_control_ready_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d02_control_ready_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open");
    let st = q.probe(BOUND).expect("probe ready");
    let t0 = Instant::now();
    let ctl = q.control();
    let sup = q.supervisor();
    assert!(t0.elapsed() < BOUND, "{V}: control bounded");
    assert_eq!(ctl.phase, Phase::Ready, "{V}: Ready");
    assert_eq!(sup.state, State::Healthy, "{V}: Healthy after probe");
    assert_eq!(ctl.domain_id, st.domain_id, "{V}: identity matches");
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d02_control_stalled_writer_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d02_control_stalled_writer_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let armed = Arc::new(AtomicBool::new(true));
    let parked = Arc::new(AtomicBool::new(false));
    let parked_c = Arc::clone(&parked);
    let cfg = Config {
        ttl: Duration::from_millis(80),
        hook: Some(Arc::new(move |pt| {
            if pt == "before_dispatch" && armed.swap(false, SeqCst) {
                parked_c.store(true, SeqCst);
                hit_tx.send(()).expect("d02_stalled_writer notify");
                rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("d02_stalled_writer must stay parked until explicit release");
                parked_c.store(false, SeqCst);
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&dom.dir, cfg).expect("Queue::open");
    let tk = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap();
    hit_rx.recv_timeout(WAIT).expect("writer stalled");
    std::thread::sleep(Duration::from_millis(100));

    // Control, supervisor, diagnose, and probe all bypass writer queue within bound.
    let start = Instant::now();
    let ctl = q.control();
    let _sup = q.supervisor();
    let _diag = q
        .diagnose(&dom.creds.g, None, 32)
        .expect("diagnose bounded");
    let _st = q.probe(BOUND).expect("probe succeeds while writer stalled");
    assert!(start.elapsed() < BOUND, "{V}: control/probe bounded");
    assert!(ctl.active, "{V}: writer active");
    // Probe saw writer stalled longer than TTL -> supervisor must not report Healthy.
    assert_ne!(
        q.supervisor().state,
        State::Healthy,
        "{V}: stalled writer past TTL must not appear Healthy"
    );
    assert!(
        parked.load(SeqCst),
        "{V}: writer must still be parked after bounded checks"
    );

    rel_tx.send(()).expect("release d02_stalled_writer");
    tk.wait(WAIT).unwrap();
    q.stop(WAIT).unwrap();
    assert!(
        !parked.load(SeqCst),
        "{V}: writer resumed after explicit release"
    );
}

#[test]
fn t01_04_tx_cut_d02_control_stalled_probe_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d02_control_stalled_probe_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let armed = Arc::new(AtomicBool::new(true));
    let parked = Arc::new(AtomicBool::new(false));
    let parked_c = Arc::clone(&parked);
    let cfg = Config {
        ttl: Duration::from_secs(5),
        hook: Some(Arc::new(move |pt| {
            if pt == "probe" && armed.swap(false, SeqCst) {
                parked_c.store(true, SeqCst);
                hit_tx.send(()).expect("d02_stalled_probe notify");
                rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("d02_stalled_probe must stay parked until explicit release");
                parked_c.store(false, SeqCst);
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&dom.dir, cfg).expect("Queue::open");
    let err = q
        .probe(Duration::from_millis(40))
        .expect_err("probe times out");
    assert_eq!(err, Error::Unknown, "{V}: probe timeout is Unknown");
    hit_rx.recv_timeout(WAIT).expect("probe stalled");

    let start = Instant::now();
    let ctl = q.control();
    let sup = q.supervisor();
    let rep = q
        .diagnose(&dom.creds.g, None, 32)
        .expect("diagnose bounded");
    assert!(start.elapsed() < BOUND, "{V}: control & diagnose bounded");
    assert_eq!(ctl.phase, Phase::Ready, "{V}: writer still Ready");
    // Single probe timeout must NOT infer hard fault (Degraded).
    assert_eq!(
        sup.state,
        State::Unknown,
        "{V}: single timeout stays Unknown"
    );
    assert!(
        rep.fields
            .iter()
            .any(|f| f.name == "free_bytes" && f.value.is_none()),
        "{V}: free_bytes unavailable on probe timeout"
    );
    // Writer continues committing independently while probe is stalled.
    let r = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("writer commits despite stalled probe");
    assert_eq!(r.command_id, C);
    assert!(
        parked.load(SeqCst),
        "{V}: probe must still be parked after writer commit"
    );

    rel_tx.send(()).expect("release d02_stalled_probe");
    q.stop(WAIT).unwrap();
    let dl = Instant::now() + WAIT;
    while parked.load(SeqCst) && Instant::now() < dl {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        !parked.load(SeqCst),
        "{V}: probe resumed after explicit release"
    );
}

#[test]
fn t01_04_tx_cut_d02_control_both_stalled_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d02_control_both_stalled_none_c_normal_wp04";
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
        ttl: Duration::from_secs(5),
        hook: Some(Arc::new(move |pt| match pt {
            "before_dispatch" if w_armed.swap(false, SeqCst) => {
                w_parked_c.store(true, SeqCst);
                w_hit_tx.send(()).expect("d02_both_stalled writer notify");
                w_rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("d02_both_stalled writer must stay parked until explicit release");
                w_parked_c.store(false, SeqCst);
            }
            "probe" if p_armed.swap(false, SeqCst) => {
                p_parked_c.store(true, SeqCst);
                p_hit_tx.send(()).expect("d02_both_stalled probe notify");
                p_rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("d02_both_stalled probe must stay parked until explicit release");
                p_parked_c.store(false, SeqCst);
            }
            _ => {}
        })),
        ..Config::default()
    };
    let q = Queue::open(&dom.dir, cfg).expect("Queue::open");
    let tk = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap();
    w_hit_rx.recv_timeout(WAIT).expect("writer stalled");
    assert_eq!(
        q.probe(Duration::from_millis(40)).err(),
        Some(Error::Unknown)
    );
    p_hit_rx.recv_timeout(WAIT).expect("probe stalled");

    let start = Instant::now();
    let ctl = q.control();
    let sup = q.supervisor();
    let rep = q
        .diagnose(&dom.creds.g, None, 32)
        .expect("diagnose bounded");
    assert!(
        start.elapsed() < BOUND,
        "{V}: control/supervisor/diagnose stay bounded"
    );
    assert!(ctl.active, "{V}: writer active");
    assert_eq!(sup.state, State::Unknown, "{V}: state Unknown");
    assert!(!rep.fields.is_empty(), "{V}: sanitized fields present");
    assert!(
        w_parked.load(SeqCst),
        "{V}: writer must still be parked after bounded checks"
    );
    assert!(
        p_parked.load(SeqCst),
        "{V}: probe must still be parked after bounded checks"
    );

    p_rel_tx.send(()).expect("release d02_both_stalled probe");
    w_rel_tx.send(()).expect("release d02_both_stalled writer");
    tk.wait(WAIT).unwrap();
    q.stop(WAIT).unwrap();
    let dl = Instant::now() + WAIT;
    while (w_parked.load(SeqCst) || p_parked.load(SeqCst)) && Instant::now() < dl {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(
        !w_parked.load(SeqCst),
        "{V}: writer resumed after explicit release"
    );
    assert!(
        !p_parked.load(SeqCst),
        "{V}: probe resumed after explicit release"
    );
}

#[test]
fn t01_04_tx_cut_d02_control_recovered_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d02_control_recovered_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let (p_hit_tx, p_hit_rx) = mpsc::channel::<()>();
    let (p_rel_tx, p_rel_rx) = mpsc::channel::<()>();
    let p_rel_rx = Arc::new(Mutex::new(p_rel_rx));
    let p_armed = Arc::new(AtomicBool::new(true));
    let p_parked = Arc::new(AtomicBool::new(false));
    let p_parked_c = Arc::clone(&p_parked);
    let cfg = Config {
        ttl: Duration::from_secs(5),
        hook: Some(Arc::new(move |pt| {
            if pt == "probe" && p_armed.swap(false, SeqCst) {
                p_parked_c.store(true, SeqCst);
                p_hit_tx.send(()).expect("d02_recovered probe notify");
                p_rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("d02_recovered probe must stay parked until explicit release");
                p_parked_c.store(false, SeqCst);
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&dom.dir, cfg).expect("Queue::open");
    assert_eq!(
        q.probe(Duration::from_millis(40)).err(),
        Some(Error::Unknown)
    );
    p_hit_rx.recv_timeout(WAIT).expect("probe stalled");
    let before_epoch = q.supervisor().epoch;
    assert!(
        p_parked.load(SeqCst),
        "{V}: probe must still be parked before release"
    );
    p_rel_tx.send(()).expect("release d02_recovered probe");

    // Wait briefly for detached probe thread to finish its stalled call, then probe + write.
    let mut ok = false;
    for _ in 0..40 {
        if q.probe(Duration::from_millis(200)).is_ok() {
            ok = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(ok, "{V}: probe recovered after stall released");
    assert!(
        !p_parked.load(SeqCst),
        "{V}: stalled probe resumed after explicit release"
    );
    let r = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("actual write after recovery");
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: c committed"
    );
    let sup = q.supervisor();
    assert_eq!(
        sup.state,
        State::Healthy,
        "{V}: Healthy after probe + write"
    );
    assert!(sup.epoch > before_epoch, "{V}: health epoch advanced");
    assert_eq!(r.command_id, C);
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d02_committed_empty_key_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d02_committed_empty_key_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open");
    let r1 = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("commit baseline c");
    let s_before = q.probe(WAIT).expect("probe before committed queries");
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: baseline authorized committed key returns true"
    );
    assert_eq!(
        q.committed(&dom.creds.p, "", WAIT),
        Err(Error::Invalid),
        "{V}: empty key must return Invalid"
    );
    assert_eq!(
        q.committed(&dom.creds.p, "missing_key", WAIT),
        Ok(false),
        "{V}: valid absent key must be distinguished as Ok(false)"
    );
    assert_eq!(
        q.committed(&dom.creds.q, C, WAIT),
        Err(Error::Denied),
        "{V}: insufficient auth must be distinguished as Denied"
    );
    let s_after = q.probe(WAIT).expect("probe after committed queries");
    assert_eq!(
        (
            s_after.tx_head,
            s_after.event_head,
            s_after.events,
            s_after.sources,
            s_after.receipts,
        ),
        (
            s_before.tx_head,
            s_before.event_head,
            s_before.events,
            s_before.sources,
            s_before.receipts,
        ),
        "{V}: committed checks must not add business actions"
    );
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(true),
        "{V}: original key remains committed"
    );
    let pg = q.read(&dom.creds.p, &r1.source_id, 0, T_LEN, WAIT).unwrap();
    assert!(
        pg.done && pg.bytes == t().as_bytes(),
        "{V}: original key payload intact"
    );
    let r2 = q
        .submit(Lane::Normal, &dom.creds.p, C2, u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("independent follow-up write commits");
    assert_ne!(r2.source_id, r1.source_id);
    assert_eq!(
        q.committed(&dom.creds.p, C2, WAIT),
        Ok(true),
        "{V}: follow-up key committed"
    );
    assert_eq!(
        q.probe(WAIT).unwrap().tx_head,
        s_before.tx_head + 1,
        "{V}: exactly one follow-up commit recorded"
    );
    q.stop(WAIT).unwrap();
}

// ------------------------------------------------------------------ d03

#[test]
fn t01_04_tx_cut_d03_commit_prepared_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d03_commit_prepared_none_c_normal_wp04";
    let (dom, s0) = Domain::new();
    let order = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let ord_c = Arc::clone(&order);
    // Product gap note: `sqlite.rs:540` opens `BEGIN IMMEDIATE` without a dedicated
    // `after_begin` probe; `db_write_failed` is the first probe inside the IMMEDIATE
    // transaction immediately after `BEGIN IMMEDIATE` (and after `dir.read`).
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "writer_started" {
                let ord_obs = Arc::clone(&ord_c);
                probe::observe(move |stage| {
                    if matches!(stage, "db_write_failed" | "after_row") {
                        ord_obs.lock().unwrap().push(stage);
                    }
                });
                let ord_bnd = Arc::clone(&ord_c);
                probe::on_boundary(move |stage, key| {
                    if key == C && matches!(stage, "before_commit" | "after_commit_before_receipt")
                    {
                        ord_bnd.lock().unwrap().push(stage);
                    }
                });
            } else if matches!(pt, "before_prepare" | "before_dispatch") {
                ord_c.lock().unwrap().push(pt);
            }
        })),
        ..Config::default()
    };
    let q = Arc::new(Queue::open(&dom.dir, cfg).expect("Queue::open"));
    let q_chk = Arc::clone(&q);
    let ord_prep = Arc::clone(&order);
    let r = q
        .submit_with(Lane::Normal, &dom.creds.p, C, move || {
            assert!(
                !q_chk.control().active,
                "{V}: writer must not be active during external prepare"
            );
            ord_prep.lock().unwrap().push("in_prepare");
            Ok((t().to_owned(), Some(x().to_vec())))
        })
        .unwrap()
        .wait(WAIT)
        .expect("prepared commit");
    let seq = order.lock().unwrap().clone();
    let pos = |label: &'static str| {
        seq.iter()
            .position(|s| *s == label)
            .unwrap_or_else(|| panic!("{V}: missing {label} in {seq:?}"))
    };
    let p_idx = pos("before_prepare");
    let in_idx = pos("in_prepare");
    let d_idx = pos("before_dispatch");
    let w_idx = pos("db_write_failed");
    let row_idx = pos("after_row");
    let bc_idx = pos("before_commit");
    let ac_idx = pos("after_commit_before_receipt");
    assert!(
        p_idx < in_idx
            && in_idx < d_idx
            && d_idx < w_idx
            && w_idx < row_idx
            && row_idx < bc_idx
            && bc_idx < ac_idx,
        "{V}: preparation must complete before dispatch/BEGIN IMMEDIATE/install/commit: {seq:?}"
    );
    assert_eq!(
        q.probe(WAIT).unwrap().tx_head,
        s0.tx_head + 1,
        "{V}: committed"
    );
    assert_eq!(r.command_id, C);
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d03_commit_io_suspended_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d03_commit_io_suspended_none_c_normal_wp04";
    let (dom, s0) = Domain::new();
    let q = Arc::new(Queue::open(&dom.dir, Config::default()).expect("Queue::open"));
    let (in_prep_tx, in_prep_rx) = mpsc::channel::<()>();
    let (resume_tx, resume_rx) = mpsc::channel::<()>();
    let prep_parked = Arc::new(AtomicBool::new(false));
    let prep_parked_c = Arc::clone(&prep_parked);

    let q_bg = Arc::clone(&q);
    let p_tok = dom.creds.p.clone();
    let suspended = std::thread::spawn(move || {
        q_bg.submit_with(Lane::Normal, &p_tok, C, move || {
            prep_parked_c.store(true, SeqCst);
            in_prep_tx
                .send(())
                .expect("d03_io_suspended notify prepare");
            resume_rx
                .recv_timeout(WAIT)
                .expect("d03_io_suspended must stay parked until explicit release");
            prep_parked_c.store(false, SeqCst);
            Ok((t().to_owned(), Some(x().to_vec())))
        })
    });

    in_prep_rx
        .recv_timeout(WAIT)
        .expect("entered submit_with prepare");
    // While preparation is suspended, no write transaction is held: an unrelated
    // same-domain command must commit immediately!
    assert!(
        !q.control().active,
        "{V}: no active write tx during external prepare"
    );
    let ru = q
        .submit(Lane::Normal, &dom.creds.p, C_U, u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("unrelated write commits while prep suspended");
    assert_eq!(
        q.probe(WAIT).unwrap().tx_head,
        s0.tx_head + 1,
        "{V}: unrelated committed"
    );
    assert!(
        prep_parked.load(SeqCst),
        "{V}: prepare must still be parked after unrelated commit"
    );

    resume_tx
        .send(())
        .expect("release d03_io_suspended prepare");
    let rc = suspended
        .join()
        .unwrap()
        .expect("submit_with succeeds after resume")
        .wait(WAIT)
        .expect("resumed c commits");
    assert!(
        !prep_parked.load(SeqCst),
        "{V}: prepare resumed after explicit release"
    );
    assert_ne!(rc.source_id, ru.source_id);
    assert_eq!(
        q.probe(WAIT).unwrap().tx_head,
        s0.tx_head + 2,
        "{V}: both committed"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d03_commit_revision_changed_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d03_commit_revision_changed_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let store = std::rc::Rc::new(Store::open(&dom.dir).expect("Store::open"));
    let r = store
        .authenticate(&dom.creds.p)
        .unwrap()
        .append(C, t(), Some(x()))
        .unwrap();
    let s1 = store.status().unwrap();
    let initial_rev = s1.grant_revision;

    // 1. Reentrant grant change at "grant_prepared" advances grant_revision before
    //    g.set_read_if installs -> must return Err(Error::Conflict) with no extra bump.
    let store_obs = std::rc::Rc::clone(&store);
    let g_tok = dom.creds.g.clone();
    let src_obs = r.source_id.clone();
    let fired = std::rc::Rc::new(Cell::new(false));
    let fired_obs = std::rc::Rc::clone(&fired);
    probe::observe(move |stage| {
        if stage == "grant_prepared" && !fired_obs.get() {
            fired_obs.set(true);
            let g2 = store_obs.authenticate(&g_tok).unwrap();
            let bumped = g2.set_read(&src_obs, false).expect("competing grant write");
            assert!(
                bumped > initial_rev,
                "competing grant must advance revision"
            );
        }
    });
    let g = store.authenticate(&dom.creds.g).unwrap();
    let err = g
        .set_read_if(&r.source_id, false, initial_rev)
        .expect_err("stale expected_revision must Conflict");
    probe::observe(|_| {});
    assert!(fired.get(), "{V}: grant_prepared hook must fire");
    assert_eq!(
        err,
        Error::Conflict,
        "{V}: stale revision_changed gives Conflict"
    );
    assert_eq!(
        store.status().unwrap().grant_revision,
        initial_rev + 1,
        "{V}: only competing grant advanced revision"
    );

    // 2. Restore read grant and verify matching original-key replay still returns r.
    let rev_now = g.set_read(&r.source_id, true).unwrap();
    assert!(rev_now > initial_rev + 1);
    let p = store.authenticate(&dom.creds.p).unwrap();
    assert_eq!(
        p.append(C, t(), Some(x())).unwrap(),
        r,
        "{V}: original-key replay"
    );

    // 3. Separately verify withdrawal terminal vs stale revision order:
    //    log::Withdrawal::decide checks Available first -> terminal returns Withdrawn,
    //    never Conflict.
    let w_tok = g.issue_withdrawer().unwrap();
    g.set_withdraw(&w_tok, &r.source_id, true).unwrap();
    let w = store.authenticate(&w_tok).unwrap();
    assert_eq!(w.withdrawal_revision(&r.source_id).unwrap(), 1);
    w.withdraw("w1", &r.source_id, 1, "terminal").unwrap();
    assert_eq!(w.withdrawal_revision(&r.source_id).unwrap(), 2);
    assert_eq!(
        w.withdraw("w2", &r.source_id, 1, "stale on terminal").err(),
        Some(Error::Withdrawn),
        "{V}: terminal withdrawal checks Available before rev comparison"
    );
}

// ------------------------------------------------------------------ d05

#[test]
fn t01_04_tx_cut_d05_append_unique_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d05_append_unique_none_c_normal_wp04";
    let (dom, s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open");
    let r1 = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .unwrap();
    let r2 = q
        .submit(Lane::Normal, &dom.creds.p, C2, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .unwrap();
    assert_ne!(
        r1.source_id, r2.source_id,
        "{V}: identical bytes get distinct SourceId"
    );
    assert_eq!(
        q.probe(WAIT).unwrap().sources,
        s0.sources + 2,
        "{V}: two sources"
    );
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d05_append_reused_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d05_append_reused_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let store = Store::open(&dom.dir).expect("Store::open");
    let p = store.authenticate(&dom.creds.p).unwrap();
    let r1 = p.append(C, t(), Some(x())).unwrap();
    let s1 = store.status().unwrap();
    probe::next_source(&r1.source_id);
    assert_eq!(
        p.append(C2, u(), None).err(),
        Some(Error::Conflict),
        "{V}: forced source_id collision must fail Conflict"
    );
    assert_eq!(
        store.status().unwrap(),
        s1,
        "{V}: original record preserved"
    );
    assert_eq!(p.receipt(C).unwrap(), Some(r1), "{V}: c intact");
    assert_eq!(p.receipt(C2).unwrap(), None, "{V}: c2 absent");
}

#[test]
fn t01_04_tx_cut_d05_append_foreign_key_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d05_append_foreign_key_none_c_normal_wp04";
    let (dom, s0) = Domain::new();
    let q = Queue::open(&dom.dir, Config::default()).expect("Queue::open");
    assert!(
        q.probe(WAIT).unwrap().foreign_keys,
        "{V}: foreign_keys pragma enabled"
    );

    // Note: `log_sql.rs:validate_batch`/`check_entry` validates dependencies (`visible` ->
    // `Error::Denied`) and `corrects` (`id > upper` -> `Error::Invalid`) before SQL `INSERT`,
    // so public API calls are rejected at the log validation layer rather than hitting SQLite's
    // FK constraint engine directly. We assert both exact pre-validation rejections and read-only
    // schema FK definitions + `PRAGMA foreign_key_check` without mutating any business DB table.
    let bad_dep = Entry {
        dependencies: vec![Span {
            source: SourceId("00000000-0000-4000-8000-000000000000".into()),
            rev: 1,
            start: 0,
            end: 1,
        }],
        ..Entry::main(u())
    };
    let e_dep = q
        .append_events(&dom.creds.p, "fk_dep", &[bad_dep])
        .unwrap()
        .wait(WAIT)
        .expect_err("missing dependency target must fail");
    assert_eq!(
        e_dep,
        Error::Denied,
        "{V}: missing dependency rejected by visibility check"
    );

    let bad_corr = Entry {
        corrects: Some(999_999),
        ..Entry::main(u())
    };
    let e_corr = q
        .append_events(&dom.creds.p, "fk_corr", &[bad_corr])
        .unwrap()
        .wait(WAIT)
        .expect_err("missing corrects target must fail");
    assert_eq!(
        e_corr,
        Error::Invalid,
        "{V}: out-of-range corrects rejected before SQL insert"
    );

    let st = q.probe(WAIT).unwrap();
    assert_eq!(
        (st.tx_head, st.events, st.sources),
        (s0.tx_head, s0.events, s0.sources),
        "{V}: rollback"
    );
    let ok = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("legal append after FK refusal");
    assert_eq!(ok.command_id, C);

    // Read-only SQLite schema & integrity audit: verify declared FK constraints and 0 violations.
    {
        let ro = rusqlite::Connection::open_with_flags(
            dom.dir.join("core.sqlite3"),
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .expect("open read-only core.sqlite3");
        ro.pragma_update(None, "query_only", true)
            .expect("query_only");
        let fk_targets = |table: &str| -> Vec<String> {
            let mut stmt = ro
                .prepare(&format!("PRAGMA foreign_key_list({table})"))
                .expect("prepare foreign_key_list");
            stmt.query_map([], |row| row.get::<_, String>(2))
                .expect("query foreign_key_list")
                .map(|r| r.expect("fk target row"))
                .collect()
        };
        let ev_fks = fk_targets("events");
        assert!(
            ev_fks.iter().any(|t| t == "events")
                && ev_fks.iter().any(|t| t == "sources")
                && ev_fks.iter().any(|t| t == "domain"),
            "{V}: events FK declarations incomplete: {ev_fks:?}"
        );
        let dep_fks = fk_targets("source_dependencies");
        assert!(
            dep_fks.iter().filter(|t| t.as_str() == "sources").count() >= 2,
            "{V}: source_dependencies must reference sources twice: {dep_fks:?}"
        );
        let rc_fks = fk_targets("receipts");
        assert!(
            rc_fks.iter().any(|t| t == "events")
                && rc_fks.iter().any(|t| t == "principals")
                && rc_fks.iter().any(|t| t == "domain"),
            "{V}: receipts FK declarations incomplete: {rc_fks:?}"
        );
        let mut chk = ro
            .prepare("PRAGMA foreign_key_check")
            .expect("prepare fk_check");
        let violations: Vec<String> = chk
            .query_map([], |row| row.get::<_, String>(0))
            .expect("query fk_check")
            .map(|r| r.expect("fk_check row"))
            .collect();
        assert!(
            violations.is_empty(),
            "{V}: foreign_key_check violations: {violations:?}"
        );
    }
    q.stop(WAIT).unwrap();
}

#[test]
fn t01_04_tx_cut_d05_revision_next_last_valid_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d05_revision_next_last_valid_none_c_normal_wp04";
    let m = i64::MAX as u64;
    assert_eq!(
        revision_next(m - 1),
        Ok(m),
        "{V}: M-1 must advance cleanly to M (i64::MAX)"
    );
}

#[test]
fn t01_04_tx_cut_d05_revision_next_revision_wrap_none_c_normal_wp04() {
    const V: &str = "t01_04_tx_cut_d05_revision_next_revision_wrap_none_c_normal_wp04";
    let m = i64::MAX as u64;
    assert_eq!(
        revision_next(m),
        Err(Error::Invalid),
        "{V}: M must reject without wrap, lossy cast, or saturation"
    );
    assert_eq!(
        revision_next(u64::MAX),
        Err(Error::Invalid),
        "{V}: u64::MAX must reject without wrap"
    );
}

#[test]
fn t01_04_tx_cut_d05_commit_current_after_restart_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d05_commit_current_after_restart_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let (r, s1) = {
        let store = Store::open(&dom.dir).unwrap();
        let r = store
            .authenticate(&dom.creds.p)
            .unwrap()
            .append(C, t(), Some(x()))
            .unwrap();
        let s1 = store.status().unwrap();
        (r, s1)
    };
    // Ordinary cold reopen retains triple & persistent uniqueness; current expected_rev succeeds.
    let store = Store::open(&dom.dir).expect("cold reopen");
    let s2 = store.status().unwrap();
    assert_eq!(
        (
            &s2.domain_id,
            s2.restore_epoch,
            &s2.takeover_id,
            s2.grant_revision
        ),
        (
            &s1.domain_id,
            s1.restore_epoch,
            &s1.takeover_id,
            s1.grant_revision
        ),
        "{V}: triple & grant_revision retained across cold reopen"
    );
    let g = store.authenticate(&dom.creds.g).unwrap();
    let next_rev = g
        .set_read_if(&r.source_id, false, s2.grant_revision)
        .expect("current expected_rev after restart must succeed");
    assert_eq!(next_rev, s2.grant_revision + 1, "{V}: revision incremented");
    assert_eq!(
        store
            .authenticate(&dom.creds.p)
            .unwrap()
            .read(&r.source_id, 0, 16)
            .err(),
        Some(Error::Denied),
        "{V}: grant change took effect"
    );
}

#[test]
fn t01_04_tx_cut_d05_commit_stale_after_restart_none_c_normal_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_d05_commit_stale_after_restart_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let (r, stale_rev, current_rev) = {
        let store = Store::open(&dom.dir).unwrap();
        let r = store
            .authenticate(&dom.creds.p)
            .unwrap()
            .append(C, t(), Some(x()))
            .unwrap();
        let stale = store.status().unwrap().grant_revision;
        let g = store.authenticate(&dom.creds.g).unwrap();
        let cur = g.set_read(&r.source_id, true).unwrap();
        (r, stale, cur)
    };
    assert!(current_rev > stale_rev);
    let store = Store::open(&dom.dir).expect("cold reopen");
    let g = store.authenticate(&dom.creds.g).unwrap();
    assert_eq!(
        g.set_read_if(&r.source_id, false, stale_rev).err(),
        Some(Error::Conflict),
        "{V}: stale expected_rev after restart must return Conflict"
    );
    assert_eq!(
        store.status().unwrap().grant_revision,
        current_rev,
        "{V}: stale refusal leaves revision unchanged"
    );
    // Matching original-key replay still retrieves the prior receipt.
    let p = store.authenticate(&dom.creds.p).unwrap();
    assert_eq!(
        p.append(C, t(), Some(x())).unwrap(),
        r,
        "{V}: original-key replay"
    );
}

// ------------------------------------------------ System paths: stop & pressure

#[test]
fn system_stop_graceful_and_forced_sigkill_c_normal_wp04() {
    const V: &str = "system_stop_graceful_and_forced_sigkill_c_normal_wp04";
    if child_lock_probe(V) {
        return;
    }
    if child_forced_stop(V) {
        return;
    }
    reset_hooks();
    // Leg 1: Graceful stop with in-time release.
    let (dom_g, _sg0) = Domain::new();
    let ru = dom_g.preload_u();
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let armed = Arc::new(AtomicBool::new(true));
    let parked = Arc::new(AtomicBool::new(false));
    let parked_c = Arc::clone(&parked);
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "writer_started" {
                let hit_tx = hit_tx.clone();
                let rel_rx = Arc::clone(&rel_rx);
                let armed = Arc::clone(&armed);
                let parked_c = Arc::clone(&parked_c);
                probe::on_boundary(move |stage, key| {
                    if stage == "before_commit" && key == C && armed.swap(false, SeqCst) {
                        parked_c.store(true, SeqCst);
                        hit_tx.send(()).expect("system_stop graceful notify");
                        rel_rx
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .recv_timeout(WAIT)
                            .expect("system_stop graceful writer must stay parked until release");
                        parked_c.store(false, SeqCst);
                    }
                });
            }
        })),
        ..Config::default()
    };
    let q = Arc::new(Queue::open(&dom_g.dir, cfg).expect("Queue::open graceful"));
    let tk = q
        .submit(Lane::Normal, &dom_g.creds.p, C, t(), Some(x()))
        .unwrap();
    hit_rx.recv_timeout(WAIT).expect("before_commit");
    let q_s = Arc::clone(&q);
    let stopper = std::thread::spawn(move || q_s.stop(WAIT));
    let dl = Instant::now() + WAIT;
    while q.control().phase != Phase::Stopping && Instant::now() < dl {
        std::thread::sleep(Duration::from_millis(5));
    }
    let ctl_g_t0 = Instant::now();
    let ctl_g = q.control();
    let ctl_g_elapsed = ctl_g_t0.elapsed();
    assert!(
        ctl_g_elapsed < BOUND,
        "{V}: graceful stopping control() bounded"
    );
    assert_eq!(ctl_g.phase, Phase::Stopping, "{V}: graceful Stopping");
    let c_pending_t0 = Instant::now();
    let c_pending = q.committed(&dom_g.creds.p, C, BOUND);
    let c_pending_elapsed = c_pending_t0.elapsed();
    assert!(
        c_pending_elapsed < BOUND,
        "{V}: graceful stopping pending committed() bounded"
    );
    assert_eq!(
        c_pending,
        Ok(false),
        "{V}: uncommitted c not visible while parked before_commit"
    );
    assert_eq!(
        q.submit(Lane::Normal, &dom_g.creds.p, C2, u(), None).err(),
        Some(Error::Stopped)
    );
    assert_eq!(Store::open(&dom_g.dir).err(), Some(Error::Busy));
    let lock_probe_g = probe_child_lock_busy(V, &dom_g.dir);
    assert!(
        parked.load(SeqCst),
        "{V}: graceful writer must still be parked before release"
    );
    rel_tx
        .send(())
        .expect("release system_stop graceful writer");
    let rc = tk.wait(WAIT).unwrap();
    stopper.join().unwrap().expect("graceful stop succeeds");
    assert!(
        !parked.load(SeqCst),
        "{V}: graceful writer resumed after release"
    );
    assert_eq!(q.committed(&dom_g.creds.p, C, WAIT), Ok(true));
    drop(q);
    let q_re = Queue::open(&dom_g.dir, Config::default()).unwrap();
    assert!(
        !q_re.control().prior_gap,
        "{V}: graceful stop has prior_gap=false"
    );
    assert_eq!(
        q_re.read(&dom_g.creds.p, &ru.source_id, 0, 64, WAIT)
            .unwrap()
            .bytes,
        u().as_bytes()
    );
    assert_eq!(
        q_re.read(&dom_g.creds.p, &rc.source_id, 0, T_LEN, WAIT)
            .unwrap()
            .bytes,
        t().as_bytes()
    );
    let r_g_next = q_re
        .submit(Lane::Normal, &dom_g.creds.p, C2, u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("new write after graceful stop reopen");
    assert_ne!(
        r_g_next.source_id, ru.source_id,
        "{V}: graceful reopen fresh write distinct from u"
    );
    assert_ne!(
        r_g_next.source_id, rc.source_id,
        "{V}: graceful reopen fresh write distinct from c"
    );
    assert_eq!(
        q_re.read(&dom_g.creds.p, &r_g_next.source_id, 0, 64, WAIT)
            .unwrap()
            .bytes,
        u().as_bytes(),
        "{V}: graceful reopen fresh write C2 readback"
    );
    q_re.stop(WAIT).unwrap();
    drop(q_re);

    // Leg 2: Timeout + real child SIGKILL -> cold reopen checks prior_gap, original key, new write.
    let (dom_f, _sf0) = Domain::new();
    dom_f.preload_u();
    let witness = spawn_and_sigkill_stop_child(V, &dom_f.dir, || {
        assert_eq!(Store::open(&dom_f.dir).err(), Some(Error::Busy));
    });
    let w_str = witness.to_string();
    for tok in [&dom_f.creds.p, &dom_f.creds.g, &dom_f.creds.q] {
        assert!(
            !w_str.contains(tok),
            "{V}: witness must not leak credential token"
        );
    }
    assert_eq!(
        witness["stage"],
        json!("before_commit"),
        "{V}: witness stage ({w_str})"
    );
    assert_eq!(witness["key"], json!(C), "{V}: witness key ({w_str})");
    assert_eq!(
        witness["phase"],
        json!("Stopping"),
        "{V}: witness phase ({w_str})"
    );
    assert_eq!(
        witness["signal"],
        json!(9),
        "{V}: witness signal 9 ({w_str})"
    );

    let q_f = Queue::open(&dom_f.dir, Config::default()).expect("reopen after SIGKILL");
    let ctl_t0 = Instant::now();
    let ctl_f = q_f.control();
    let ctl_f_elapsed = ctl_t0.elapsed();
    assert!(ctl_f_elapsed < BOUND, "{V}: cold reopen control() bounded");
    assert!(
        ctl_f.prior_gap,
        "{V}: forced SIGKILL sets prior_gap=true ({w_str})"
    );
    let c_committed = q_f.committed(&dom_f.creds.p, C, WAIT);
    let u_committed = q_f.committed(&dom_f.creds.p, C_U, WAIT);
    assert_eq!(c_committed, Ok(false));
    assert_eq!(u_committed, Ok(true));
    let r_new = q_f
        .submit(Lane::Normal, &dom_f.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("reenter C");
    let r_replay = q_f
        .submit(Lane::Normal, &dom_f.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("replay C idempotently");
    assert_eq!(
        r_replay, r_new,
        "{V}: original key C replay must return identical receipt"
    );
    assert_eq!(
        q_f.read(&dom_f.creds.p, &r_new.source_id, 0, T_LEN, WAIT)
            .unwrap()
            .bytes,
        t().as_bytes(),
        "{V}: reentered C readback"
    );
    let r_next = q_f
        .submit(Lane::Normal, &dom_f.creds.p, C2, u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("next write");
    assert_ne!(r_new.source_id, r_next.source_id);
    assert_eq!(
        q_f.read(&dom_f.creds.p, &r_next.source_id, 0, 64, WAIT)
            .unwrap()
            .bytes,
        u().as_bytes(),
        "{V}: next write C2 readback"
    );
    q_f.stop(WAIT).unwrap();

    let evidence = json!({
        "test": V,
        "graceful_ctl_ms": ctl_g_elapsed.as_millis() as u64,
        "graceful_pending_ms": c_pending_elapsed.as_millis() as u64,
        "graceful_pending_committed": matches!(c_pending, Ok(true)),
        "graceful_lock_probe_pid": lock_probe_g["pid"],
        "graceful_lock_probe_result": lock_probe_g["result"],
        "graceful_next_key": r_g_next.command_id,
        "graceful_next_source_id": r_g_next.source_id.0,
        "pid": witness["pid"],
        "key": witness["key"],
        "stage": witness["stage"],
        "phase": witness["phase"],
        "active": witness["active"],
        "stop_elapsed_ms": witness["stop_elapsed_ms"],
        "signal": witness["signal"],
        "child_boot": witness["boot"],
        "reopen_boot": ctl_f.boot,
        "reopen_prior_gap": ctl_f.prior_gap,
        "reopen_control_ms": ctl_f_elapsed.as_millis() as u64,
        "reopen_c_committed": matches!(c_committed, Ok(true)),
        "reopen_u_committed": matches!(u_committed, Ok(true)),
        "reconciled_key": r_new.command_id,
        "reconciled_source_id": r_new.source_id.0,
        "replay_identical": r_replay == r_new,
        "next_key": r_next.command_id,
        "next_source_id": r_next.source_id.0,
    });
    emit_sanitized_witness(V, &dom_f.creds, &dom_f.dir, &evidence);
}

#[test]
fn system_queue_pressure_and_wal_c_normal_wp04() {
    reset_hooks();
    const V: &str = "system_queue_pressure_and_wal_c_normal_wp04";
    let (dom, _s0) = Domain::new();
    let q = Queue::open(&dom.dir, small_cfg()).expect("Queue::open");

    // Part 1: Queue partitions under pause (reserves-only & all-full), then retry rejected key.
    q.pause(true);
    let n1 = q
        .submit(Lane::Normal, &dom.creds.p, "p_n1", u(), None)
        .unwrap();
    let n2 = q
        .submit(Lane::Normal, &dom.creds.p, "p_n2", u(), None)
        .unwrap();
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.p, "p_rej_n", u(), None)
            .err(),
        Some(Error::Busy)
    );
    let fg1 = q
        .submit(Lane::Foreground, &dom.creds.p, "p_fg1", u(), None)
        .unwrap();
    let rc1 = q
        .submit(Lane::Receipt, &dom.creds.p, "p_rc1", u(), None)
        .unwrap();
    assert_eq!(
        q.submit(Lane::Foreground, &dom.creds.p, "p_rej_fg", u(), None)
            .err(),
        Some(Error::Busy)
    );
    let part1_rejections = q.control().rejections;
    assert_eq!(part1_rejections, 2, "{V}: two Busy rejections");
    q.pause(false);
    for tk in [n1, n2, fg1, rc1] {
        tk.wait(WAIT).unwrap();
    }
    assert_eq!(
        q.committed(&dom.creds.p, "p_rej_n", WAIT),
        Ok(false),
        "{V}: Busy never commits"
    );
    assert_eq!(
        q.committed(&dom.creds.p, "p_rej_fg", WAIT),
        Ok(false),
        "{V}: Busy never commits"
    );
    let r_retry = q
        .submit(Lane::Normal, &dom.creds.p, "p_rej_n", u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("resubmitted rejected key commits once");
    let tx_after_retry = q.probe(WAIT).unwrap().tx_head;
    let r_replay = q
        .submit(Lane::Normal, &dom.creds.p, "p_rej_n", u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("original key replay returns identical receipt");
    assert_eq!(
        r_replay, r_retry,
        "{V}: retry replay returns identical receipt"
    );
    assert_eq!(
        q.probe(WAIT).unwrap().tx_head,
        tx_after_retry,
        "{V}: replay does not advance tx_head"
    );

    // Part 2: Parallel slow reader pinned at snapshot_read + sustained writes ->
    // Normal -> Limited -> Backoff -> release -> Normal (list quota restored).
    // Note: full b28-b29 WAL state-machine matrix lives in `tests/unit/tests_pages.rs`.
    let (pin_tx, pin_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let dir_r = dom.dir.clone();
    let pinned = Arc::new(AtomicUsize::new(0));
    let pinned_c = Arc::clone(&pinned);
    let reader_parked = Arc::new(AtomicBool::new(false));
    let reader_parked_c = Arc::clone(&reader_parked);
    let reader = std::thread::spawn(move || {
        probe::observe(move |stage| {
            if stage == "snapshot_read" && pinned_c.fetch_add(1, SeqCst) == 0 {
                reader_parked_c.store(true, SeqCst);
                pin_tx.send(()).expect("slow reader notify snapshot_read");
                rel_rx
                    .recv_timeout(WAIT)
                    .expect("slow reader must stay parked until explicit release");
                reader_parked_c.store(false, SeqCst);
            }
        });
        let res = Store::snapshot(&dir_r);
        probe::observe(|_| {});
        res
    });
    pin_rx
        .recv_timeout(WAIT)
        .expect("slow reader pinned at snapshot_read");

    for i in 0..8 {
        q.submit(Lane::Normal, &dom.creds.p, &format!("wal_{i}"), t(), None)
            .unwrap()
            .wait(WAIT)
            .unwrap();
    }
    let s1 = q.checkpoint(WAIT).expect("first checkpoint sample");
    let o1 = q.control().wal.expect("wal obs 1");
    assert_eq!(
        o1.state,
        WalState::Normal,
        "{V}: first sample starts Normal"
    );

    // Write more while reader remains pinned -> same-gen stall enters Limited.
    for i in 8..16 {
        q.submit(Lane::Normal, &dom.creds.p, &format!("wal_{i}"), t(), None)
            .unwrap()
            .wait(WAIT)
            .unwrap();
    }
    let s2 = q.checkpoint(WAIT).expect("second checkpoint sample");
    let o2 = q.control().wal.expect("wal obs 2");
    assert!(
        reader_parked.load(SeqCst),
        "{V}: slow reader must still be parked at Limited"
    );
    assert_eq!(
        s2.generation, s1.generation,
        "{V}: same WAL generation at Limited"
    );
    assert!(
        s2.tx_head > s1.tx_head,
        "{V}: writes committed while checkpoint stalled"
    );
    assert_eq!(
        o2.advanced,
        Some(0),
        "{V}: zero checkpoint progress while pinned"
    );
    assert!(o2.backlog > 0, "{V}: WAL backlog present at Limited");
    assert!(
        o2.oldest_local_reader_ms.is_some(),
        "{V}: oldest reader age observed at Limited"
    );
    assert_eq!(
        o2.state,
        WalState::Limited,
        "{V}: same-gen stall enters Limited"
    );
    let limited_list_err = q
        .list(&dom.creds.p, &Filter::default(), 30, None, WAIT)
        .err();
    assert_eq!(
        limited_list_err,
        Some(Error::Busy),
        "{V}: list throttled under WalState::Limited"
    );

    // Wait past 1s default window while reader remains pinned -> enters Backoff.
    std::thread::sleep(Duration::from_millis(1_150));
    let s3 = q
        .checkpoint(WAIT)
        .expect("third checkpoint sample past window");
    let o3 = q.control().wal.expect("wal obs 3");
    assert!(
        reader_parked.load(SeqCst),
        "{V}: slow reader must still be parked at Backoff"
    );
    assert_eq!(
        s3.generation, s2.generation,
        "{V}: same WAL generation at Backoff"
    );
    assert_eq!(o3.advanced, Some(0), "{V}: still zero progress at Backoff");
    assert!(o3.backlog > 0, "{V}: WAL backlog present at Backoff");
    assert!(
        o3.oldest_local_reader_ms.is_some(),
        "{V}: oldest reader age observed at Backoff"
    );
    assert_eq!(
        o3.state,
        WalState::Backoff,
        "{V}: sustained stall past window enters Backoff"
    );
    let backoff_list_err = q
        .list(&dom.creds.p, &Filter::default(), 30, None, WAIT)
        .err();
    assert_eq!(
        backoff_list_err,
        Some(Error::Busy),
        "{V}: list throttled under WalState::Backoff"
    );

    // Release slow reader, advance checkpoint, verify list quota restored.
    rel_tx.send(()).expect("release slow reader");
    reader.join().unwrap().expect("reader finished");
    assert!(
        !reader_parked.load(SeqCst),
        "{V}: slow reader resumed after release"
    );
    let s4 = q.checkpoint(WAIT).expect("checkpoint after reader release");
    let o4 = q.control().wal.expect("wal obs 4");
    assert_eq!(
        o4.state,
        WalState::Normal,
        "{V}: WAL state returns Normal after advancement"
    );
    assert!(
        o4.advanced.unwrap_or(0) > 0
            || s4.checkpointed == s4.pages
            || s4.generation != s3.generation,
        "{V}: real checkpoint progress required for recovery ({o4:?})"
    );
    let same_gen_recovery = s4.generation == s3.generation;
    let recovery_branch = if !same_gen_recovery {
        "generation_changed"
    } else if o4.advanced.unwrap_or(0) > 0 && s4.checkpointed == s4.pages {
        "same_gen_advanced_and_complete"
    } else if o4.advanced.unwrap_or(0) > 0 {
        "same_gen_advanced"
    } else {
        "same_gen_complete"
    };
    let page = q
        .list(&dom.creds.p, &Filter::default(), 30, None, WAIT)
        .expect("list quota restored after real checkpoint advancement");
    assert!(
        !page.members.is_empty(),
        "{V}: list returns members after recovery"
    );
    assert_eq!(
        page.coverage.len(),
        page.members.len(),
        "{V}: coverage aligns with members"
    );
    assert_eq!(page.total, 21, "{V}: 5 Part-1 + 16 Part-2 sources visible");
    let r_after = q
        .submit(Lane::Normal, &dom.creds.p, "wal_after", t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("fresh write after WAL recovery");
    let pg_after = q
        .read(&dom.creds.p, &r_after.source_id, 0, T_LEN, WAIT)
        .expect("read fresh payload after WAL recovery");
    assert!(
        pg_after.done && pg_after.bytes == t().as_bytes(),
        "{V}: fresh command payload readback after WAL recovery"
    );
    let wal_evidence = json!({
        "test": V,
        "part1_rejections": part1_rejections,
        "limited_list_err": format!("{limited_list_err:?}"),
        "backoff_list_err": format!("{backoff_list_err:?}"),
        "s1": {
            "generation": s1.generation,
            "pages": s1.pages,
            "checkpointed": s1.checkpointed,
            "tx_head": s1.tx_head,
            "busy": s1.busy,
        },
        "s2": {
            "generation": s2.generation,
            "pages": s2.pages,
            "checkpointed": s2.checkpointed,
            "tx_head": s2.tx_head,
            "busy": s2.busy,
        },
        "s3": {
            "generation": s3.generation,
            "pages": s3.pages,
            "checkpointed": s3.checkpointed,
            "tx_head": s3.tx_head,
            "busy": s3.busy,
        },
        "s4": {
            "generation": s4.generation,
            "pages": s4.pages,
            "checkpointed": s4.checkpointed,
            "tx_head": s4.tx_head,
            "busy": s4.busy,
        },
        "o1": {
            "state": format!("{:?}", o1.state),
            "advanced": o1.advanced,
            "backlog": o1.backlog,
            "oldest_local_reader_ms": o1.oldest_local_reader_ms,
        },
        "o2": {
            "state": format!("{:?}", o2.state),
            "advanced": o2.advanced,
            "backlog": o2.backlog,
            "oldest_local_reader_ms": o2.oldest_local_reader_ms,
        },
        "o3": {
            "state": format!("{:?}", o3.state),
            "advanced": o3.advanced,
            "backlog": o3.backlog,
            "oldest_local_reader_ms": o3.oldest_local_reader_ms,
        },
        "o4": {
            "state": format!("{:?}", o4.state),
            "advanced": o4.advanced,
            "backlog": o4.backlog,
            "oldest_local_reader_ms": o4.oldest_local_reader_ms,
        },
        "same_gen_recovery": same_gen_recovery,
        "recovery_branch": recovery_branch,
        "list_total": page.total,
        "after_key": r_after.command_id,
        "after_source_id": r_after.source_id.0,
        "after_readback_len": pg_after.bytes.len(),
        "after_readback_done": pg_after.done,
    });
    let wal_line = wal_evidence.to_string();
    for tok in [&dom.creds.p, &dom.creds.g, &dom.creds.q] {
        assert!(
            !wal_line.contains(tok.as_str()),
            "{V}: pressure witness must not leak credential token"
        );
    }
    let dir_str = dom.dir.to_string_lossy();
    assert!(
        !wal_line.contains(dir_str.as_ref()),
        "{V}: pressure witness must not leak private domain path"
    );
    if let Some(parent) = dom.dir.parent() {
        let parent_str = parent.to_string_lossy();
        if !parent_str.is_empty() {
            assert!(
                !wal_line.contains(parent_str.as_ref()),
                "{V}: pressure witness must not leak private workspace path"
            );
        }
    }
    assert!(
        !wal_line.contains(&t()[..32]) && !wal_line.contains(&u()[..16]),
        "{V}: pressure witness must not leak original payload"
    );
    println!("WP04-PRESSURE-WITNESS {wal_line}");
    q.stop(WAIT).unwrap();

    // Part 3: Deterministic WalMonitor generation-change baseline rebuild.
    let mut mon = WalMonitor::default();
    let base = WalSample {
        busy: true,
        pages: 12,
        checkpointed: 4,
        generation: 1,
        tx_head: 10,
    };
    assert_eq!(
        mon.update(base, 1_000, 1_000),
        WalState::Normal,
        "{V}: initial sample Normal"
    );
    assert_eq!(mon.admit(), Ok(()));
    let stall1 = WalSample {
        busy: true,
        pages: 16,
        checkpointed: 4,
        generation: 1,
        tx_head: 12,
    };
    assert_eq!(
        mon.update(stall1, 1_100, 1_000),
        WalState::Limited,
        "{V}: same-gen stall Limited"
    );
    assert_eq!(mon.admit(), Err(Error::Busy));
    assert_eq!(
        mon.update(stall1, 2_200, 1_000),
        WalState::Backoff,
        "{V}: past window Backoff"
    );
    assert_eq!(mon.admit(), Err(Error::Busy));
    let new_gen = WalSample {
        busy: true,
        pages: 2,
        checkpointed: 0,
        generation: 2,
        tx_head: 12,
    };
    assert_eq!(
        mon.update(new_gen, 2_300, 1_000),
        WalState::Normal,
        "{V}: generation change rebuilds baseline to Normal"
    );
    assert_eq!(
        mon.observation().unwrap().advanced,
        None,
        "{V}: cross-gen diff dropped"
    );
    assert_eq!(mon.admit(), Ok(()));
    let stall2 = WalSample {
        busy: true,
        pages: 4,
        checkpointed: 0,
        generation: 2,
        tx_head: 13,
    };
    assert_eq!(
        mon.update(stall2, 2_400, 1_000),
        WalState::Limited,
        "{V}: new-gen stall re-enters Limited"
    );
    assert_eq!(mon.admit(), Err(Error::Busy));
}

// ------------------------------------------------------------------ QSS (WP04 #12)
// Combines a08/a09 normal Stopping trajectory with b34 single-shot db_write_failed
// on the writer's own thread, keeping the phase at Stopping until writer_stopped
// releases into finish() -> Phase::Failed (never Closed or Ok).
// Boundary note: `store` is dropped in `queue.rs` immediately before `writer_stopped`,
// so lock retention (`Store::open -> Busy`) is asserted at `before_dispatch` while
// `store` is still held, and not at `writer_stopped`.

#[test]
fn t01_04_tx_cut_a09_stop_authority_failed_stopping_sub01_wp04() {
    reset_hooks();
    const V: &str = "t01_04_tx_cut_a09_stop_authority_failed_stopping_sub01_wp04";
    let (dom, _s0) = Domain::new();
    let ru = dom.preload_u();

    let (bd_hit_tx, bd_hit_rx) = mpsc::channel::<()>();
    let (bd_rel_tx, bd_rel_rx) = mpsc::channel::<()>();
    let (ws_hit_tx, ws_hit_rx) = mpsc::channel::<()>();
    let (ws_rel_tx, ws_rel_rx) = mpsc::channel::<()>();
    let bd_rel_rx = Arc::new(Mutex::new(bd_rel_rx));
    let ws_rel_rx = Arc::new(Mutex::new(ws_rel_rx));
    let bd_armed = Arc::new(AtomicBool::new(true));
    let ws_armed = Arc::new(AtomicBool::new(true));
    let bd_parked = Arc::new(AtomicBool::new(false));
    let ws_parked = Arc::new(AtomicBool::new(false));
    let saw_db_write_failed = Arc::new(AtomicBool::new(false));

    let bd_parked_h = Arc::clone(&bd_parked);
    let ws_parked_h = Arc::clone(&ws_parked);
    let saw_fault_h = Arc::clone(&saw_db_write_failed);

    let cfg = Config {
        hook: Some(Arc::new(move |pt| match pt {
            "writer_started" => {
                let saw = Arc::clone(&saw_fault_h);
                probe::observe(move |stage| {
                    if stage == "db_write_failed" {
                        saw.store(true, SeqCst);
                    }
                });
            }
            "before_dispatch" if bd_armed.swap(false, SeqCst) => {
                bd_parked_h.store(true, SeqCst);
                bd_hit_tx.send(()).expect("qss notify before_dispatch");
                bd_rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("qss writer must stay parked at before_dispatch until release");
                bd_parked_h.store(false, SeqCst);
                // Arm single-shot fault on the writer thread itself, strictly after Stopping.
                probe::fail_next("db_write_failed");
            }
            "writer_stopped" if ws_armed.swap(false, SeqCst) => {
                ws_parked_h.store(true, SeqCst);
                ws_hit_tx.send(()).expect("qss notify writer_stopped");
                ws_rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT)
                    .expect("qss writer must stay parked at writer_stopped until release");
                ws_parked_h.store(false, SeqCst);
                probe::observe(|_| {});
            }
            _ => {}
        })),
        ..Config::default()
    };

    let q = Arc::new(Queue::open(&dom.dir, cfg).expect("Queue::open"));
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .expect("submit c");
    bd_hit_rx
        .recv_timeout(WAIT)
        .expect("writer paused at before_dispatch");

    // Initiate normal stop while C is paused before dispatch.
    let (stop_done_tx, stop_done_rx) = mpsc::channel();
    let q_stop = Arc::clone(&q);
    let stopper = std::thread::spawn(move || {
        let res = q_stop.stop(WAIT);
        let _ = stop_done_tx.send(res);
        res
    });
    let deadline = Instant::now() + WAIT;
    while q.control().phase != Phase::Stopping && Instant::now() < deadline {
        std::thread::yield_now();
    }

    // Check 1: Stopping entered, no fatal first error yet, subsequent admission closed, lock held.
    let ctl_pre = q.control();
    assert_eq!(
        ctl_pre.phase,
        Phase::Stopping,
        "{V}: phase must enter Stopping"
    );
    assert!(!ctl_pre.ready, "{V}: not ready while Stopping");
    assert_eq!(
        ctl_pre.first, None,
        "{V}: no fatal first error before fault dispatch"
    );
    assert_eq!(
        ctl_pre.failed, 0,
        "{V}: zero failures before fault dispatch"
    );
    assert!(ctl_pre.active, "{V}: writer active on c");
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.p, C2, u(), None).err(),
        Some(Error::Stopped),
        "{V}: new submission refused while Stopping"
    );
    assert_eq!(
        Store::open(&dom.dir).err(),
        Some(Error::Busy),
        "{V}: domain lock retained while writer holds store"
    );
    let diag_pre = q
        .diagnose(&dom.creds.g, None, 32)
        .expect("diagnose bounded before fault");
    assert!(
        diag_pre
            .fields
            .iter()
            .any(|f| f.name == "phase" && f.value.as_deref() == Some("Stopping")),
        "{V}: diagnose reports Stopping before fault"
    );
    assert!(
        diag_pre
            .fields
            .iter()
            .any(|f| f.name == "authority_fault" && f.value.is_none()),
        "{V}: diagnose authority_fault absent before fault"
    );
    assert!(
        bd_parked.load(SeqCst),
        "{V}: writer still parked at before_dispatch"
    );
    assert_eq!(
        stop_done_rx.try_recv().err(),
        Some(mpsc::TryRecvError::Empty),
        "{V}: stop must remain in progress while parked"
    );

    // Release before_dispatch so C hits db_write_failed on writer thread, then pause at writer_stopped.
    bd_rel_tx.send(()).expect("release before_dispatch");
    ws_hit_rx
        .recv_timeout(WAIT)
        .expect("writer reached writer_stopped before finish");
    assert!(!bd_parked.load(SeqCst), "{V}: before_dispatch resumed");
    assert!(
        saw_db_write_failed.load(SeqCst),
        "{V}: writer actually hit db_write_failed"
    );

    // Ticket reply is published before writer_stopped, so wait is non-blocking and bounded.
    assert_eq!(
        t1.wait(WAIT).err(),
        Some(Error::Storage),
        "{V}: in-flight c must fail with Storage"
    );

    // Check 2: After fatal write failure during Stopping and before finish(),
    // control stays Stopping with first error recorded and admission still closed.
    let ctl_mid = q.control();
    assert_eq!(
        ctl_mid.phase,
        Phase::Stopping,
        "{V}: phase must remain Stopping before finish"
    );
    assert_ne!(
        ctl_mid.phase,
        Phase::Closed,
        "{V}: must never report Closed on fatal error"
    );
    assert!(!ctl_mid.ready, "{V}: not ready after fatal error");
    assert_eq!(
        ctl_mid.first,
        Some(Error::Storage),
        "{V}: first error recorded as Storage"
    );
    assert_eq!(ctl_mid.failed, 1, "{V}: failed counter incremented once");
    assert_eq!(ctl_mid.completed, 0, "{V}: completed counter stays zero");
    assert!(!ctl_mid.active, "{V}: active cleared after failure");
    assert_eq!(
        ctl_mid.health.state,
        State::Degraded,
        "{V}: supervisor degraded"
    );
    assert_eq!(
        ctl_mid.health.reason, "hard_failure",
        "{V}: supervisor reason hard_failure"
    );
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.p, C2, u(), None).err(),
        Some(Error::Stopped),
        "{V}: admission stays closed after fatal error"
    );
    let diag_mid = q
        .diagnose(&dom.creds.g, None, 32)
        .expect("diagnose bounded at writer_stopped");
    let storage_str = Error::Storage.to_string();
    assert!(
        diag_mid
            .fields
            .iter()
            .any(|f| f.name == "phase" && f.value.as_deref() == Some("Stopping")),
        "{V}: diagnose still reports Stopping before finish"
    );
    assert!(
        diag_mid.fields.iter().any(
            |f| f.name == "authority_fault" && f.value.as_deref() == Some(storage_str.as_str())
        ),
        "{V}: diagnose records Storage authority_fault before finish"
    );
    assert!(
        ws_parked.load(SeqCst),
        "{V}: writer still parked at writer_stopped"
    );
    assert_eq!(
        stop_done_rx.try_recv().err(),
        Some(mpsc::TryRecvError::Empty),
        "{V}: stop must not complete before finish"
    );

    // Release writer_stopped -> finish() transitions strictly to Failed (never Closed or Ok).
    ws_rel_tx.send(()).expect("release writer_stopped");
    let stop_res = stop_done_rx
        .recv_timeout(WAIT)
        .expect("stop completes after finish");
    assert_eq!(
        stopper.join().expect("stopper thread join"),
        stop_res,
        "{V}: stopper join result matches channel"
    );
    assert_eq!(
        stop_res,
        Err(Error::Storage),
        "{V}: stop must return Storage error"
    );
    assert!(!ws_parked.load(SeqCst), "{V}: writer_stopped resumed");

    let ctl_end = q.control();
    assert_eq!(
        ctl_end.phase,
        Phase::Failed,
        "{V}: terminal phase must be Failed"
    );
    assert_ne!(
        ctl_end.phase,
        Phase::Closed,
        "{V}: terminal phase must never be Closed"
    );
    assert_eq!(
        ctl_end.first,
        Some(Error::Storage),
        "{V}: first error preserved at Failed"
    );
    assert_eq!(ctl_end.failed, 1, "{V}: failed count preserved at Failed");
    assert_eq!(
        q.submit(Lane::Normal, &dom.creds.p, C2, u(), None).err(),
        Some(Error::Stopped),
        "{V}: Failed handle refuses new writes"
    );
    assert_eq!(
        q.committed(&dom.creds.p, C, WAIT),
        Ok(false),
        "{V}: failed c absent"
    );
    assert_eq!(
        q.committed(&dom.creds.p, C2, WAIT),
        Ok(false),
        "{V}: rejected c2 absent"
    );
    assert_eq!(
        q.committed(&dom.creds.p, C_U, WAIT),
        Ok(true),
        "{V}: prior u intact"
    );
    drop(q);

    // Cold reopen: query original key first, confirm absence, recover, and verify follow-up write/read.
    let store = Store::open(&dom.dir).expect("cold reopen after QSS failure");
    let p = store.authenticate(&dom.creds.p).unwrap();
    assert_eq!(p.receipt(C).unwrap(), None, "{V}: c absent on cold reopen");
    assert_eq!(
        p.receipt(C2).unwrap(),
        None,
        "{V}: c2 absent on cold reopen"
    );
    assert_eq!(
        p.receipt(C_U).unwrap(),
        Some(ru),
        "{V}: prior u receipt intact on cold reopen"
    );

    let r_c = match p.recover(C, t(), Some(x())).unwrap() {
        Recovery::Reentered(r) => r,
        other => panic!("{V}: expected Reentered for c, got {other:?}"),
    };
    assert_eq!(
        p.append(C, t(), Some(x())).unwrap(),
        r_c,
        "{V}: recovered original key c replays idempotently"
    );
    assert_eq!(
        p.read(&r_c.source_id, 0, T_LEN).unwrap().bytes,
        t().as_bytes(),
        "{V}: recovered c text readback"
    );
    assert_eq!(
        p.attachment(&r_c.source_id).unwrap(),
        x(),
        "{V}: recovered c attachment readback"
    );

    let r2 = p
        .append(C2, u(), None)
        .expect("follow-up write c2 after QSS recovery");
    assert_ne!(
        r2.source_id, r_c.source_id,
        "{V}: c2 gets distinct source_id"
    );
    assert_eq!(
        p.read(&r2.source_id, 0, 64).unwrap().bytes,
        u().as_bytes(),
        "{V}: follow-up c2 readback"
    );
}
