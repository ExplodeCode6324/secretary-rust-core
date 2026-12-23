//! WP04 actual writer lock loss tests: a08 (`lost_before_write`, `lost_after_commit`),
//! d03 (`lock_lost`), and the serial lock-loss leg of system `stop`.
//!
//! Serialized via `SERIAL` so lock-loss experiments never overlap. Only isolated
//! temporary domains are mutated (`writer.lock` renamed within the domain's own
//! temp directory and restored only after `writer_stopped` confirms holder release).
#![allow(clippy::bool_assert_comparison)]

use crate::diagnostics::{Category, Component, State};
use crate::queue::{Config, Lane, Phase, Queue};
use crate::{Credentials, Error, Recovery, Status, Store, probe};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::time::Duration;

const C: &str = "c";
const C2: &str = "c2";
const C_U: &str = "c_u";
const T_LEN: usize = 600;
const WAIT: Duration = Duration::from_secs(10);

static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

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
    b.prefix("wp04-lockloss-");
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => b.tempdir_in(root),
        None => b.tempdir(),
    }
    .expect("private workspace")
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

    fn lock_path(&self) -> PathBuf {
        self.dir.join("writer.lock")
    }

    fn moved_lock_path(&self) -> PathBuf {
        self.dir.join("writer.lock.moved")
    }
}

fn lock_id(path: &Path) -> (u64, u64) {
    let m = fs::symlink_metadata(path).expect("lock metadata");
    (m.dev(), m.ino())
}

fn wait_phase(q: &Queue, want: Phase) {
    let start = std::time::Instant::now();
    while start.elapsed() < WAIT {
        if q.control().phase == want {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!(
        "queue did not reach phase {want:?}, got {:?}",
        q.control().phase
    );
}

/// Independent sanitized FX witness writer for lock-loss tests.
/// Persists JSONL under `WP04_EVIDENCE_DIR/tests_lockloss_fx.jsonl` (mode 0600)
/// when `WP04_EVIDENCE_DIR` is set (must be an absolute path), serialized
/// across threads, and panics on any directory, open, write, flush, or sync
/// failure. Never pass credentials, tokens, or raw payload bytes in `data`.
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
        let _guard = FX_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .unwrap_or_else(|e| panic!("{n}: create evidence dir {}: {e}", dir.display()));
        let path = dir.join("tests_lockloss_fx.jsonl");
        let mut f = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&path)
            .unwrap_or_else(|e| panic!("{n}: open evidence file {}: {e}", path.display()));
        let payload = format!("{line}\n");
        f.write_all(payload.as_bytes())
            .and_then(|()| f.flush())
            .and_then(|()| f.sync_data())
            .unwrap_or_else(|e| {
                panic!(
                    "{n}: write/flush/sync evidence file {}: {e}",
                    path.display()
                )
            });
    }
}

fn take_release_wait(
    slot: &Arc<Mutex<Option<Result<(), mpsc::RecvTimeoutError>>>>,
    test: &str,
    point: &str,
) {
    let res = slot
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .unwrap_or_else(|| panic!("{test}: {point} release wait never recorded"));
    assert_eq!(
        res,
        Ok(()),
        "{test}: {point} release wait timed out or disconnected instead of receiving explicit release"
    );
}

#[test]
fn t01_04_tx_cut_a08_append_lost_before_write_none_c_normal_wp04() {
    let _g = serial();
    const V: &str = "t01_04_tx_cut_a08_append_lost_before_write_none_c_normal_wp04";
    let (dom, _s0) = Domain::new();

    // Preload u before testing lock loss.
    {
        let store = Store::open(&dom.dir).expect("open preload");
        store
            .authenticate(&dom.creds.p)
            .unwrap()
            .append(C_U, u(), None)
            .unwrap();
    }
    let orig_lock = lock_id(&dom.lock_path());

    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let (stopped_tx, stopped_rx) = mpsc::channel::<()>();
    let armed = Arc::new(AtomicBool::new(true));
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let rel_wait = Arc::new(Mutex::new(None));
    let rel_wait_hook = Arc::clone(&rel_wait);
    let cfg = Config {
        hook: Some(Arc::new(move |pt| match pt {
            "before_dispatch" if armed.swap(false, SeqCst) => {
                let _ = hit_tx.send(());
                let res = rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT);
                *rel_wait_hook.lock().unwrap_or_else(PoisonError::into_inner) = Some(res);
            }
            "writer_stopped" => {
                let _ = stopped_tx.send(());
            }
            _ => {}
        })),
        ..Config::default()
    };

    let q = Queue::open(&dom.dir, cfg).expect("Queue::open");
    let ticket = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .expect("submit c");
    hit_rx.recv_timeout(WAIT).expect("before_dispatch hit");

    // Simulate actual lock loss in isolated domain before dispatch installs.
    fs::rename(dom.lock_path(), dom.moved_lock_path()).expect("rename writer.lock");
    rel_tx
        .send(())
        .expect("send release signal after writer.lock rename");

    let err = ticket.wait(WAIT).expect_err("lost lock must refuse write");
    assert_eq!(
        err,
        Error::Stopped,
        "{V}: undispatched write after lock loss"
    );
    let new_err = q.submit(Lane::Normal, &dom.creds.p, C2, u(), None).err();
    assert_eq!(
        new_err,
        Some(Error::Stopped),
        "{V}: new admission after lock loss must be Stopped"
    );
    stopped_rx
        .recv_timeout(WAIT)
        .expect("writer_stopped after lock loss");
    take_release_wait(&rel_wait, V, "before_dispatch");
    wait_phase(&q, Phase::Failed);
    let ctl = q.control();
    assert_eq!(ctl.phase, Phase::Failed, "{V}: phase Failed");
    assert_eq!(ctl.first, Some(Error::Domain), "{V}: first error Domain");
    assert!(
        q.stop(WAIT).is_err(),
        "{V}: stop after fatal lock loss returns Err"
    );
    drop(q);

    // Restore lock file only after holder released, then cold reopen and reconcile.
    fs::rename(dom.moved_lock_path(), dom.lock_path()).expect("restore writer.lock");
    let restored_lock = lock_id(&dom.lock_path());
    assert_eq!(restored_lock, orig_lock, "{V}: lock identity restored");

    let store = Store::open(&dom.dir).expect("cold reopen");
    let p = store.authenticate(&dom.creds.p).unwrap();
    assert_eq!(
        p.receipt(C).unwrap(),
        None,
        "{V}: c must not have committed"
    );
    assert!(p.receipt(C_U).unwrap().is_some(), "{V}: preloaded u intact");
    let r = match p.recover(C, t(), Some(x())).unwrap() {
        Recovery::Reentered(r) => r,
        other => panic!("{V}: expected Reentered after proven absence, got {other:?}"),
    };
    let page = p.read(&r.source_id, 0, T_LEN).unwrap();
    assert!(page.done && page.bytes == t().as_bytes(), "{V}: T readback");
    assert_eq!(p.attachment(&r.source_id).unwrap(), x(), "{V}: X readback");
    let r2 = p.append(C2, u(), None).unwrap();
    assert_ne!(r2.source_id, r.source_id, "{V}: fresh write after recovery");

    emit_fx(
        V,
        "lockloss",
        json!({
            "lock_before": { "dev": orig_lock.0, "ino": orig_lock.1 },
            "lock_after_restore": { "dev": restored_lock.0, "ino": restored_lock.1 },
            "lock_identity_preserved": restored_lock == orig_lock,
            "hit_point": "before_dispatch",
            "release_wait": "ok",
            "first_rejection": format!("{err:?}"),
            "new_admission_err": format!("{new_err:?}"),
            "ctl_first": format!("{:?}", ctl.first),
            "phase": format!("{:?}", ctl.phase),
            "stop_is_err": true,
            "writer_stopped": true,
            "prior_gap": Value::Null,
            "prior_gap_note": "store-only cold reopen; not observed via Queue",
            "orig_key": C,
            "orig_key_pre_recover": "absent",
            "orig_key_outcome": "reentered",
            "orig_key_tx_seq": r.tx_seq,
            "new_key": C2,
            "new_key_outcome": "committed",
            "new_key_tx_seq": r2.tx_seq,
            "preloaded_key": C_U,
            "preloaded_intact": true,
            "healthy_domain_progress": Value::Null,
        }),
    );
}

#[test]
fn t01_04_tx_cut_a08_append_lost_after_commit_none_c_normal_wp04() {
    let _g = serial();
    const V: &str = "t01_04_tx_cut_a08_append_lost_after_commit_none_c_normal_wp04";
    let (dom, s0) = Domain::new();
    let orig_lock = lock_id(&dom.lock_path());
    let lock_src = dom.lock_path();
    let lock_dst = dom.moved_lock_path();
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (stopped_tx, stopped_rx) = mpsc::channel::<()>();
    let armed = Arc::new(AtomicBool::new(true));

    let cfg = Config {
        hook: Some(Arc::new(move |pt| match pt {
            "writer_started" => {
                let src = lock_src.clone();
                let dst = lock_dst.clone();
                let hit_tx = hit_tx.clone();
                let armed = Arc::clone(&armed);
                probe::on_boundary(move |stage, key| {
                    if stage == "after_commit_before_receipt"
                        && key == C
                        && armed.swap(false, SeqCst)
                    {
                        fs::rename(&src, &dst).expect("rename writer.lock after commit");
                        let _ = hit_tx.send(());
                    }
                });
            }
            "writer_stopped" => {
                let _ = stopped_tx.send(());
            }
            _ => {}
        })),
        ..Config::default()
    };

    let q = Queue::open(&dom.dir, cfg).expect("Queue::open");
    let ticket = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .expect("submit c");
    let first_err = ticket.wait(WAIT).err();
    assert_eq!(
        first_err,
        Some(Error::Unknown),
        "{V}: lock loss after commit must surface Unknown"
    );
    hit_rx
        .recv_timeout(WAIT)
        .expect("after_commit_before_receipt hit");
    let new_err = q.submit(Lane::Normal, &dom.creds.p, C2, u(), None).err();
    assert_eq!(
        new_err,
        Some(Error::Stopped),
        "{V}: subsequent admission stopped"
    );
    stopped_rx
        .recv_timeout(WAIT)
        .expect("writer_stopped after post-commit lock loss");
    wait_phase(&q, Phase::Failed);
    let ctl = q.control();
    assert!(
        q.stop(WAIT).is_err(),
        "{V}: stop returns Err after lock loss"
    );
    drop(q);

    fs::rename(dom.moved_lock_path(), dom.lock_path()).expect("restore writer.lock");
    let restored_lock = lock_id(&dom.lock_path());
    assert_eq!(restored_lock, orig_lock, "{V}: lock identity restored");
    let store = Store::open(&dom.dir).expect("cold reopen");
    let s1 = store.status().unwrap();
    assert_eq!(
        s1.tx_head,
        s0.tx_head + 1,
        "{V}: preceding commit must survive"
    );
    let p = store.authenticate(&dom.creds.p).unwrap();
    let r = match p.recover(C, t(), Some(x())).unwrap() {
        Recovery::Reused(r) => r,
        other => panic!("{V}: expected Reused for surviving commit, got {other:?}"),
    };
    assert_eq!(
        store.status().unwrap(),
        s1,
        "{V}: reuse leaves no new effect"
    );
    let page = p.read(&r.source_id, 0, T_LEN).unwrap();
    assert!(page.done && page.bytes == t().as_bytes(), "{V}: T readback");
    assert_eq!(p.attachment(&r.source_id).unwrap(), x(), "{V}: X readback");
    let ru = p.append(C_U, u(), None).unwrap();
    assert_eq!(
        store.status().unwrap().tx_head,
        s1.tx_head + 1,
        "{V}: next write commits"
    );
    assert_ne!(ru.source_id, r.source_id);

    emit_fx(
        V,
        "lockloss",
        json!({
            "lock_before": { "dev": orig_lock.0, "ino": orig_lock.1 },
            "lock_after_restore": { "dev": restored_lock.0, "ino": restored_lock.1 },
            "lock_identity_preserved": restored_lock == orig_lock,
            "hit_point": "after_commit_before_receipt",
            "release_wait": Value::Null,
            "first_rejection": format!("{first_err:?}"),
            "new_admission_err": format!("{new_err:?}"),
            "ctl_first": format!("{:?}", ctl.first),
            "phase": format!("{:?}", ctl.phase),
            "stop_is_err": true,
            "writer_stopped": true,
            "prior_gap": Value::Null,
            "prior_gap_note": "store-only cold reopen; not observed via Queue",
            "orig_key": C,
            "orig_key_outcome": "reused",
            "orig_key_tx_seq": r.tx_seq,
            "new_key": C_U,
            "new_key_outcome": "committed",
            "new_key_tx_seq": ru.tx_seq,
            "healthy_domain_progress": Value::Null,
        }),
    );
}

#[test]
fn t01_04_tx_cut_d03_commit_lock_lost_none_c_normal_wp04() {
    let _g = serial();
    const V: &str = "t01_04_tx_cut_d03_commit_lock_lost_none_c_normal_wp04";
    let (dom, s0) = Domain::new();
    let (dom_e, _e0) = Domain::new();
    let orig_lock = lock_id(&dom.lock_path());
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let (stopped_tx, stopped_rx) = mpsc::channel::<()>();
    let armed = Arc::new(AtomicBool::new(true));
    let parent_sync_hits = Arc::new(AtomicUsize::new(0));
    let saw_db_write_failed = Arc::new(AtomicBool::new(false));
    let saw_after_row = Arc::new(AtomicBool::new(false));
    let saw_before_commit = Arc::new(AtomicBool::new(false));
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let rel_wait = Arc::new(Mutex::new(None));
    let rel_wait_hook = Arc::clone(&rel_wait);
    let parent_sync_hits_hook = Arc::clone(&parent_sync_hits);
    let saw_db_write_failed_hook = Arc::clone(&saw_db_write_failed);
    let saw_after_row_hook = Arc::clone(&saw_after_row);
    let saw_before_commit_hook = Arc::clone(&saw_before_commit);

    let cfg = Config {
        hook: Some(Arc::new(move |pt| match pt {
            "writer_started" => {
                let hit_tx = hit_tx.clone();
                let rel_rx = Arc::clone(&rel_rx);
                let rel_wait_hook = Arc::clone(&rel_wait_hook);
                let armed = Arc::clone(&armed);
                let parent_sync_hits = Arc::clone(&parent_sync_hits_hook);
                let saw_db_write_failed = Arc::clone(&saw_db_write_failed_hook);
                let saw_after_row = Arc::clone(&saw_after_row_hook);
                let saw_before_commit = Arc::clone(&saw_before_commit_hook);
                // Pause after the 2nd after_parent_sync (T then X prepared, before Local::commit).
                probe::observe(move |stage| match stage {
                    "after_parent_sync" => {
                        let n = parent_sync_hits.fetch_add(1, SeqCst) + 1;
                        if n == 2 && armed.swap(false, SeqCst) {
                            let _ = hit_tx.send(());
                            let res = rel_rx
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .recv_timeout(WAIT);
                            *rel_wait_hook.lock().unwrap_or_else(PoisonError::into_inner) =
                                Some(res);
                        }
                    }
                    "db_write_failed" => {
                        saw_db_write_failed.store(true, SeqCst);
                    }
                    "after_row" => {
                        saw_after_row.store(true, SeqCst);
                    }
                    "before_commit" => {
                        saw_before_commit.store(true, SeqCst);
                    }
                    _ => {}
                });
            }
            "writer_stopped" => {
                let _ = stopped_tx.send(());
            }
            _ => {}
        })),
        ..Config::default()
    };

    let q = Queue::open(&dom.dir, cfg).expect("Queue::open");
    let q_e = Queue::open(&dom_e.dir, Config::default()).expect("Queue::open e");
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .expect("submit c");
    hit_rx
        .recv_timeout(WAIT)
        .expect("after_parent_sync hit (T+X)");

    // Queue c2 while c has prepared T+X but has not entered installation, then remove writer.lock.
    let t2 = q
        .submit(Lane::Normal, &dom.creds.p, C2, u(), None)
        .expect("submit queued c2");
    assert_eq!(q.control().depth, 1, "{V}: c2 queued behind active c");
    fs::rename(dom.lock_path(), dom.moved_lock_path()).expect("rename writer.lock");
    rel_tx
        .send(())
        .expect("send release signal after writer.lock rename");

    let e1 = t1.wait(WAIT).expect_err("c must fail on lock loss");
    assert_eq!(
        e1,
        Error::Stopped,
        "{V}: pre-install lock loss check in Local::commit must return Stopped"
    );
    let e2 = t2.wait(WAIT).err();
    assert_eq!(
        e2,
        Some(Error::Stopped),
        "{V}: positively undispatched queued work must return Stopped"
    );
    let new_err = q.submit(Lane::Normal, &dom.creds.p, C_U, u(), None).err();
    assert_eq!(
        new_err,
        Some(Error::Stopped),
        "{V}: admission after lock loss must return Stopped"
    );
    stopped_rx.recv_timeout(WAIT).expect("writer_stopped");
    take_release_wait(&rel_wait, V, "after_parent_sync");
    wait_phase(&q, Phase::Failed);
    let ctl = q.control();
    assert_eq!(ctl.phase, Phase::Failed, "{V}: phase Failed");
    assert_eq!(
        ctl.first,
        Some(Error::Stopped),
        "{V}: first error must be Stopped"
    );
    assert!(q.stop(WAIT).is_err(), "{V}: stop reports fatal error");
    let sync_hits = parent_sync_hits.load(SeqCst);
    let hit_db_write_failed = saw_db_write_failed.load(SeqCst);
    let hit_after_row = saw_after_row.load(SeqCst);
    let hit_before_commit = saw_before_commit.load(SeqCst);
    assert_eq!(
        sync_hits, 2,
        "{V}: T and X each completed after_parent_sync"
    );
    assert!(
        !hit_db_write_failed,
        "{V}: pre-install lock loss must not reach db_write_failed"
    );
    assert!(
        !hit_after_row,
        "{V}: pre-install lock loss must not reach after_row"
    );
    assert!(
        !hit_before_commit,
        "{V}: pre-install lock loss must not reach before_commit"
    );
    // Healthy independent domain e continues full write & read while d is stopped after lock loss.
    let r_e = q_e
        .submit(Lane::Normal, &dom_e.creds.p, C, u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("e commits while d is stopped after lock loss");
    let pg_e = q_e
        .read(&dom_e.creds.p, &r_e.source_id, 0, 64, WAIT)
        .expect("e reads while d is stopped after lock loss");
    assert!(
        pg_e.done && pg_e.bytes == u().as_bytes(),
        "{V}: e readback during d outage"
    );
    q_e.stop(WAIT).expect("stop e");
    drop(q_e);
    drop(q);

    fs::rename(dom.moved_lock_path(), dom.lock_path()).expect("restore writer.lock");
    let restored_lock = lock_id(&dom.lock_path());
    assert_eq!(restored_lock, orig_lock, "{V}: lock identity restored");
    // Reopen Queue first to verify prior_gap and absent receipts, then reconcile via Store.
    let q2 = Queue::open(&dom.dir, Config::default()).expect("reopen queue");
    let prior_gap = q2.control().prior_gap;
    assert!(
        prior_gap,
        "{V}: prior_gap must be true after lock-loss failure"
    );
    let c_pre = q2.committed(&dom.creds.p, C, WAIT);
    let c2_pre = q2.committed(&dom.creds.p, C2, WAIT);
    assert_eq!(c_pre, Ok(false), "{V}: c absent via queue committed");
    assert_eq!(c2_pre, Ok(false), "{V}: c2 absent via queue committed");
    q2.stop(WAIT).expect("clean stop");
    drop(q2);

    let store = Store::open(&dom.dir).expect("cold reopen store");
    assert_eq!(
        store.status().unwrap(),
        s0,
        "{V}: pre-install lock loss left no effect"
    );
    let p = store.authenticate(&dom.creds.p).unwrap();
    assert_eq!(p.receipt(C).unwrap(), None, "{V}: c absent");
    assert_eq!(p.receipt(C2).unwrap(), None, "{V}: c2 absent");
    let r = match p.recover(C, t(), Some(x())).unwrap() {
        Recovery::Reentered(r) => r,
        other => panic!("{V}: expected Reentered, got {other:?}"),
    };
    let page = p.read(&r.source_id, 0, T_LEN).unwrap();
    assert!(page.done && page.bytes == t().as_bytes(), "{V}: T readback");
    assert_eq!(p.attachment(&r.source_id).unwrap(), x(), "{V}: X readback");
    let r2 = p.append(C2, u(), None).unwrap();
    assert_ne!(
        r2.source_id, r.source_id,
        "{V}: healthy write after recovery"
    );
    let pg2 = p.read(&r2.source_id, 0, 64).unwrap();
    assert!(
        pg2.done && pg2.bytes == u().as_bytes(),
        "{V}: healthy readback after recovery"
    );

    emit_fx(
        V,
        "lockloss",
        json!({
            "lock_before": { "dev": orig_lock.0, "ino": orig_lock.1 },
            "lock_after_restore": { "dev": restored_lock.0, "ino": restored_lock.1 },
            "lock_identity_preserved": restored_lock == orig_lock,
            "hit_point": "after_parent_sync",
            "parent_sync_hits": sync_hits,
            "saw_db_write_failed": hit_db_write_failed,
            "saw_after_row": hit_after_row,
            "saw_before_commit": hit_before_commit,
            "release_wait": "ok",
            "first_rejection": format!("{e1:?}"),
            "queued_c2_err": format!("{e2:?}"),
            "new_admission_err": format!("{new_err:?}"),
            "ctl_first": format!("{:?}", ctl.first),
            "phase": format!("{:?}", ctl.phase),
            "stop_is_err": true,
            "writer_stopped": true,
            "prior_gap": prior_gap,
            "orig_key": C,
            "orig_key_pre_recover": "absent",
            "orig_key_outcome": "reentered",
            "orig_key_tx_seq": r.tx_seq,
            "new_key": C2,
            "new_key_pre_recover": "absent",
            "new_key_outcome": "committed",
            "new_key_tx_seq": r2.tx_seq,
            "healthy_domain_progress": {
                "observed": true,
                "key": C2,
                "tx_seq": r2.tx_seq,
                "readback_len": pg2.bytes.len(),
            },
            "independent_domain_e_during_outage": {
                "observed": true,
                "key": C,
                "tx_seq": r_e.tx_seq,
                "readback_len": pg_e.bytes.len(),
            },
        }),
    );
}

#[test]
fn d03_installed_before_commit_lock_lost_rollback_c_normal_wp04() {
    let _g = serial();
    const V: &str = "d03_installed_before_commit_lock_lost_rollback_c_normal_wp04";
    let (dom, s0) = Domain::new();
    let (dom_e, _e0) = Domain::new();
    let orig_lock = lock_id(&dom.lock_path());
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let (stopped_tx, stopped_rx) = mpsc::channel::<()>();
    let armed = Arc::new(AtomicBool::new(true));
    let saw_db_write_failed = Arc::new(AtomicBool::new(false));
    let saw_after_row = Arc::new(AtomicBool::new(false));
    let saw_before_commit = Arc::new(AtomicBool::new(false));
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let rel_wait = Arc::new(Mutex::new(None));
    let rel_wait_hook = Arc::clone(&rel_wait);
    let saw_db_write_failed_hook = Arc::clone(&saw_db_write_failed);
    let saw_after_row_hook = Arc::clone(&saw_after_row);
    let saw_before_commit_hook = Arc::clone(&saw_before_commit);

    let cfg = Config {
        hook: Some(Arc::new(move |pt| match pt {
            "writer_started" => {
                let hit_tx = hit_tx.clone();
                let rel_rx = Arc::clone(&rel_rx);
                let rel_wait_hook = Arc::clone(&rel_wait_hook);
                let armed = Arc::clone(&armed);
                let saw_db_write_failed = Arc::clone(&saw_db_write_failed_hook);
                let saw_after_row = Arc::clone(&saw_after_row_hook);
                let saw_before_commit = Arc::clone(&saw_before_commit_hook);
                probe::observe(move |stage| match stage {
                    "db_write_failed" => {
                        saw_db_write_failed.store(true, SeqCst);
                    }
                    "after_row" => {
                        saw_after_row.store(true, SeqCst);
                    }
                    "before_commit" => {
                        saw_before_commit.store(true, SeqCst);
                    }
                    _ => {}
                });
                probe::on_boundary(move |stage, key| {
                    if stage == "before_commit" && key == C && armed.swap(false, SeqCst) {
                        let _ = hit_tx.send(());
                        let res = rel_rx
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .recv_timeout(WAIT);
                        *rel_wait_hook.lock().unwrap_or_else(PoisonError::into_inner) = Some(res);
                    }
                });
            }
            "writer_stopped" => {
                let _ = stopped_tx.send(());
            }
            _ => {}
        })),
        ..Config::default()
    };

    let q = Queue::open(&dom.dir, cfg).expect("Queue::open");
    let q_e = Queue::open(&dom_e.dir, Config::default()).expect("Queue::open e");
    let t1 = q
        .submit(Lane::Normal, &dom.creds.p, C, t(), Some(x()))
        .expect("submit c");
    hit_rx.recv_timeout(WAIT).expect("before_commit hit");

    // Queue a second item while c is active inside install, then remove lock before COMMIT.
    let t2 = q
        .submit(Lane::Normal, &dom.creds.p, C2, u(), None)
        .expect("submit queued c2");
    assert_eq!(q.control().depth, 1, "{V}: c2 queued behind active c");
    fs::rename(dom.lock_path(), dom.moved_lock_path()).expect("rename writer.lock");
    rel_tx
        .send(())
        .expect("send release signal after writer.lock rename");

    let e1 = t1.wait(WAIT).expect_err("c must fail on lock loss");
    assert_eq!(
        e1,
        Error::Stopped,
        "{V}: require_owned before COMMIT must return Stopped"
    );
    let e2 = t2.wait(WAIT).err();
    assert_eq!(
        e2,
        Some(Error::Stopped),
        "{V}: positively undispatched queued work must return Stopped"
    );
    let new_err = q.submit(Lane::Normal, &dom.creds.p, C_U, u(), None).err();
    assert_eq!(
        new_err,
        Some(Error::Stopped),
        "{V}: admission after lock loss must return Stopped"
    );
    stopped_rx.recv_timeout(WAIT).expect("writer_stopped");
    take_release_wait(&rel_wait, V, "before_commit");
    wait_phase(&q, Phase::Failed);
    let ctl = q.control();
    assert_eq!(ctl.phase, Phase::Failed, "{V}: phase Failed");
    assert_eq!(
        ctl.first,
        Some(Error::Stopped),
        "{V}: first error must be Stopped"
    );
    assert!(q.stop(WAIT).is_err(), "{V}: stop reports fatal error");
    let hit_db_write_failed = saw_db_write_failed.load(SeqCst);
    let hit_after_row = saw_after_row.load(SeqCst);
    let hit_before_commit = saw_before_commit.load(SeqCst);
    assert!(hit_db_write_failed, "{V}: must have entered install");
    assert!(hit_after_row, "{V}: must have executed first install write");
    assert!(hit_before_commit, "{V}: must have reached before_commit");
    // Healthy independent domain e continues full write & read while d is stopped after lock loss.
    let r_e = q_e
        .submit(Lane::Normal, &dom_e.creds.p, C, u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("e commits while d is stopped after lock loss");
    let pg_e = q_e
        .read(&dom_e.creds.p, &r_e.source_id, 0, 64, WAIT)
        .expect("e reads while d is stopped after lock loss");
    assert!(
        pg_e.done && pg_e.bytes == u().as_bytes(),
        "{V}: e readback during d outage"
    );
    q_e.stop(WAIT).expect("stop e");
    drop(q_e);
    drop(q);

    fs::rename(dom.moved_lock_path(), dom.lock_path()).expect("restore writer.lock");
    let restored_lock = lock_id(&dom.lock_path());
    assert_eq!(restored_lock, orig_lock, "{V}: lock identity restored");
    // Reopen Queue first to verify prior_gap and absent receipts, then reconcile via Store.
    let q2 = Queue::open(&dom.dir, Config::default()).expect("reopen queue");
    let prior_gap = q2.control().prior_gap;
    assert!(
        prior_gap,
        "{V}: prior_gap must be true after lock-loss failure"
    );
    let c_pre = q2.committed(&dom.creds.p, C, WAIT);
    let c2_pre = q2.committed(&dom.creds.p, C2, WAIT);
    assert_eq!(c_pre, Ok(false), "{V}: c absent via queue committed");
    assert_eq!(c2_pre, Ok(false), "{V}: c2 absent via queue committed");
    q2.stop(WAIT).expect("clean stop");
    drop(q2);

    let store = Store::open(&dom.dir).expect("cold reopen store");
    assert_eq!(
        store.status().unwrap(),
        s0,
        "{V}: rolled-back commit left no effect"
    );
    let p = store.authenticate(&dom.creds.p).unwrap();
    assert_eq!(p.receipt(C).unwrap(), None, "{V}: c absent");
    assert_eq!(p.receipt(C2).unwrap(), None, "{V}: c2 absent");
    let r = match p.recover(C, t(), Some(x())).unwrap() {
        Recovery::Reentered(r) => r,
        other => panic!("{V}: expected Reentered, got {other:?}"),
    };
    let page = p.read(&r.source_id, 0, T_LEN).unwrap();
    assert!(page.done && page.bytes == t().as_bytes(), "{V}: T readback");
    assert_eq!(p.attachment(&r.source_id).unwrap(), x(), "{V}: X readback");
    let r2 = p.append(C2, u(), None).unwrap();
    assert_ne!(
        r2.source_id, r.source_id,
        "{V}: healthy write after recovery"
    );
    let pg2 = p.read(&r2.source_id, 0, 64).unwrap();
    assert!(
        pg2.done && pg2.bytes == u().as_bytes(),
        "{V}: healthy readback after recovery"
    );

    emit_fx(
        V,
        "lockloss",
        json!({
            "lock_before": { "dev": orig_lock.0, "ino": orig_lock.1 },
            "lock_after_restore": { "dev": restored_lock.0, "ino": restored_lock.1 },
            "lock_identity_preserved": restored_lock == orig_lock,
            "hit_point": "before_commit",
            "saw_db_write_failed": hit_db_write_failed,
            "saw_after_row": hit_after_row,
            "saw_before_commit": hit_before_commit,
            "release_wait": "ok",
            "first_rejection": format!("{e1:?}"),
            "queued_c2_err": format!("{e2:?}"),
            "new_admission_err": format!("{new_err:?}"),
            "ctl_first": format!("{:?}", ctl.first),
            "phase": format!("{:?}", ctl.phase),
            "stop_is_err": true,
            "writer_stopped": true,
            "prior_gap": prior_gap,
            "orig_key": C,
            "orig_key_pre_recover": "absent",
            "orig_key_outcome": "reentered",
            "orig_key_tx_seq": r.tx_seq,
            "new_key": C2,
            "new_key_pre_recover": "absent",
            "new_key_outcome": "committed",
            "new_key_tx_seq": r2.tx_seq,
            "healthy_domain_progress": {
                "observed": true,
                "key": C2,
                "tx_seq": r2.tx_seq,
                "readback_len": pg2.bytes.len(),
            },
            "independent_domain_e_during_outage": {
                "observed": true,
                "key": C,
                "tx_seq": r_e.tx_seq,
                "readback_len": pg_e.bytes.len(),
            },
        }),
    );
}

#[test]
fn system_stop_actual_lock_loss_c_normal_wp04() {
    let _g = serial();
    const V: &str = "system_stop_actual_lock_loss_c_normal_wp04";
    let (dom_d, _s0) = Domain::new();
    let (dom_e, _e0) = Domain::new();

    // Preload u in d.
    {
        let s = Store::open(&dom_d.dir).unwrap();
        s.authenticate(&dom_d.creds.p)
            .unwrap()
            .append(C_U, u(), None)
            .unwrap();
    }
    let id_before = lock_id(&dom_d.lock_path());

    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let (stopped_tx, stopped_rx) = mpsc::channel::<()>();
    let armed = Arc::new(AtomicBool::new(true));
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let rel_wait = Arc::new(Mutex::new(None));
    let rel_wait_hook = Arc::clone(&rel_wait);

    let cfg = Config {
        hook: Some(Arc::new(move |pt| match pt {
            "before_dispatch" if armed.swap(false, SeqCst) => {
                let _ = hit_tx.send(());
                let res = rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT);
                *rel_wait_hook.lock().unwrap_or_else(PoisonError::into_inner) = Some(res);
            }
            "writer_stopped" => {
                let _ = stopped_tx.send(());
            }
            _ => {}
        })),
        ..Config::default()
    };

    let q_d = Queue::open(&dom_d.dir, cfg).expect("Queue::open d");
    let q_e = Queue::open(&dom_e.dir, Config::default()).expect("Queue::open e");

    let t_c = q_d
        .submit(Lane::Normal, &dom_d.creds.p, C, t(), Some(x()))
        .expect("submit c");
    hit_rx.recv_timeout(WAIT).expect("before_dispatch");
    fs::rename(dom_d.lock_path(), dom_d.moved_lock_path()).expect("induce lock loss on d");
    rel_tx
        .send(())
        .expect("send release signal after writer.lock rename on d");

    let first_err = t_c.wait(WAIT).err();
    assert_eq!(first_err, Some(Error::Stopped), "{V}: c refused");
    let new_err = q_d
        .submit(Lane::Normal, &dom_d.creds.p, C2, u(), None)
        .err();
    assert_eq!(new_err, Some(Error::Stopped), "{V}: new work on d refused");
    stopped_rx.recv_timeout(WAIT).expect("writer_stopped on d");
    take_release_wait(&rel_wait, V, "before_dispatch");
    wait_phase(&q_d, Phase::Failed);

    // Diagnostics & control remain bounded and report Store failure.
    let ctl = q_d.control();
    assert_eq!(ctl.phase, Phase::Failed, "{V}: d phase Failed");
    assert_eq!(
        ctl.health.state,
        State::Degraded,
        "{V}: supervisor Degraded"
    );
    let rep = q_d.diagnose(&dom_d.creds.g, None, 32).expect("diagnose d");
    let store_failure_incident = rep
        .incidents
        .iter()
        .any(|i| i.component == Component::Store && i.category == Category::Failure);
    assert!(
        store_failure_incident,
        "{V}: diagnose must record Store Failure incident"
    );

    // Healthy independent domain e continues full write & read during d's outage.
    let r_e = q_e
        .submit(Lane::Normal, &dom_e.creds.p, C, u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("e commits during d outage");
    let pg_e = q_e
        .read(&dom_e.creds.p, &r_e.source_id, 0, 64, WAIT)
        .expect("e reads during d outage");
    assert_eq!(pg_e.bytes, u().as_bytes(), "{V}: e readback");

    assert!(
        q_d.stop(WAIT).is_err(),
        "{V}: stop on faulted d returns Err"
    );
    drop(q_d);
    q_e.stop(WAIT).expect("stop e");
    drop(q_e);

    // Restore lock file and verify recovery on d.
    fs::rename(dom_d.moved_lock_path(), dom_d.lock_path()).expect("restore writer.lock");
    let id_after = lock_id(&dom_d.lock_path());
    assert_eq!(id_after, id_before, "{V}: lock identity preserved");

    let q_re = Queue::open(&dom_d.dir, Config::default()).expect("cold reopen d");
    let prior_gap = q_re.control().prior_gap;
    assert!(prior_gap, "{V}: prior_gap after lock loss");
    assert_eq!(
        q_re.committed(&dom_d.creds.p, C, WAIT),
        Ok(false),
        "{V}: c not committed"
    );
    assert_eq!(
        q_re.committed(&dom_d.creds.p, C_U, WAIT),
        Ok(true),
        "{V}: u still committed"
    );
    let r_c = q_re
        .submit(Lane::Normal, &dom_d.creds.p, C, t(), Some(x()))
        .unwrap()
        .wait(WAIT)
        .expect("reenter c");
    let r_next = q_re
        .submit(Lane::Normal, &dom_d.creds.p, C2, u(), None)
        .unwrap()
        .wait(WAIT)
        .expect("next write after recovery");
    assert_ne!(r_c.source_id, r_next.source_id);
    let pg_c = q_re
        .read(&dom_d.creds.p, &r_c.source_id, 0, T_LEN, WAIT)
        .expect("read reentered c after recovery");
    assert!(
        pg_c.done && pg_c.bytes == t().as_bytes(),
        "{V}: reentered c text readback after recovery"
    );
    let mut att_bytes = Vec::with_capacity(x().len());
    let mut offset = 0;
    loop {
        let pg = q_re
            .read_binary(
                &dom_d.creds.p,
                &r_c.source_id,
                offset,
                crate::log::MAX_PAGE,
                WAIT,
            )
            .expect("read reentered c attachment page after recovery");
        att_bytes.extend_from_slice(&pg.bytes);
        if pg.done {
            break;
        }
        offset = pg.next.expect("next offset when attachment page not done");
    }
    assert_eq!(
        att_bytes,
        x(),
        "{V}: reentered c attachment readback after recovery"
    );
    let pg_next = q_re
        .read(&dom_d.creds.p, &r_next.source_id, 0, 64, WAIT)
        .expect("read next key c2 after recovery");
    assert!(
        pg_next.done && pg_next.bytes == u().as_bytes(),
        "{V}: next key c2 readback after recovery"
    );
    q_re.stop(WAIT).expect("clean stop after recovery");

    emit_fx(
        V,
        "lockloss",
        json!({
            "lock_before": { "dev": id_before.0, "ino": id_before.1 },
            "lock_after_restore": { "dev": id_after.0, "ino": id_after.1 },
            "lock_identity_preserved": id_after == id_before,
            "hit_point": "before_dispatch",
            "release_wait": "ok",
            "first_rejection": format!("{first_err:?}"),
            "new_admission_err": format!("{new_err:?}"),
            "ctl_first": format!("{:?}", ctl.first),
            "phase": format!("{:?}", ctl.phase),
            "health_state": format!("{:?}", ctl.health.state),
            "store_failure_incident": store_failure_incident,
            "stop_is_err": true,
            "writer_stopped": true,
            "prior_gap": prior_gap,
            "orig_key": C,
            "orig_key_pre_recover": "absent",
            "orig_key_outcome": "reentered",
            "orig_key_tx_seq": r_c.tx_seq,
            "orig_key_readback_len": pg_c.bytes.len(),
            "orig_key_attachment_len": att_bytes.len(),
            "new_key": C2,
            "new_key_outcome": "committed",
            "new_key_tx_seq": r_next.tx_seq,
            "new_key_readback_len": pg_next.bytes.len(),
            "preloaded_key": C_U,
            "preloaded_intact": true,
            "healthy_domain_progress": {
                "observed": true,
                "key": C,
                "tx_seq": r_e.tx_seq,
                "readback_len": pg_e.bytes.len(),
            },
        }),
    );
}
