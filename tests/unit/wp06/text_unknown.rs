//! WP06 §5.14 U1–U5, d16, and WP05 §5.11 unknown outcomes, queue stop,
//! lock loss, interrupted Call, HTTP 413 capacity, and metering handoff.
//!
//! Controlled offline only. Uses production entry paths on fresh isolated
//! temporary domains; no direct SQL, no fake receipts, no network outside
//! 127.0.0.1 loopback listeners.

use super::fixture::{KEY, Peer, WAIT, answer, fragment, limits, open, ref_args, stream};
use super::text_fixture::{
    TextDomain, TurnEnd, accept_and_claim, drive_turn, read_original_text, stage_and_activate,
};
use crate::call::{
    AttemptAdapter, Budget, CallState, Calls, Control, Disposition, Limit, Limits, Measure, Merge,
    Metric, Probe, Reading, RequestPlan, Unit, VerificationReply, now_ms,
};
use crate::log::{InputRef, Span};
use crate::queue::{Config, Lane, Phase, Queue};
use crate::{Credentials, Error, Recovery, Store, probe};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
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

fn open_with_fault(dir: &Path, fault: &'static str) -> (Queue, Arc<Mutex<Option<&'static str>>>) {
    let armed = Arc::new(Mutex::new(Some(fault)));
    let slot = Arc::clone(&armed);
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "before_dispatch"
                && let Some(name) = slot.lock().unwrap_or_else(PoisonError::into_inner).take()
            {
                probe::fail_next(name);
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(dir, cfg).expect("Queue::open with fault");
    (q, armed)
}

fn open_with_call_fault(
    dir: &Path,
    fault: &'static str,
) -> (Queue, Arc<Mutex<Option<&'static str>>>) {
    let armed = Arc::new(Mutex::new(None));
    let slot = Arc::clone(&armed);
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "before_dispatch"
                && let Some(name) = slot.lock().unwrap_or_else(PoisonError::into_inner).take()
            {
                probe::fail_next(name);
            }
        })),
        ..Config::default()
    };
    let _ = fault;
    let q = Queue::open(dir, cfg).expect("Queue::open with call fault");
    (q, armed)
}

struct CallDomain {
    dir: PathBuf,
    creds: Credentials,
    input: InputRef,
    grant_rev: u64,
    _tmp: tempfile::TempDir,
}

impl CallDomain {
    fn new(text: &str) -> Self {
        let tmp = tempfile::Builder::new()
            .prefix("wp06-unk-call-")
            .tempdir()
            .expect("tempdir");
        let dir = tmp.path().join("d");
        let (store, creds) = Store::create(&dir).expect("Store::create");
        let _ = store
            .record_input(&creds.p, "seed-input", text)
            .expect("record_input");
        let input = store
            .authenticate(&creds.p)
            .expect("auth")
            .input("seed-input")
            .expect("input lookup")
            .expect("input present");
        let grant_rev = store.status().expect("status").grant_revision;
        drop(store);
        Self {
            dir,
            creds,
            input,
            grant_rev,
            _tmp: tmp,
        }
    }

    fn plan(&self, port: u16) -> RequestPlan {
        let mut model_limits = limits(port);
        model_limits.adapter_rev = 1;
        model_limits.evidence = "controlled-v1".into();
        model_limits.valid_until_ms = now_ms().expect("now_ms").saturating_add(3_600_000);
        let native = Limits {
            window: Limit::Known(16_384),
            input: Limit::Known(14_000),
            output: Limit::Known(2_048),
        };
        RequestPlan {
            step: None,
            input: self.input.clone(),
            history: Vec::<Span>::new(),
            instructions: "Answer briefly.".into(),
            trusted: "Controlled unknown test.".into(),
            tools: Vec::new(),
            limits: model_limits,
            budget: Budget {
                configured: native,
                output: 2_048,
                reasoning: 0,
                growth: 512,
                safety: 512,
            },
            settings_rev: 1,
            context_rev: 1,
            grant_rev: self.grant_rev,
            credit: 2,
            timeout_ms: 2_000,
            retry_limit: 1,
            backoff_ms: 10,
        }
    }
}

struct RawPeer {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl RawPeer {
    fn start(status_line: &'static str, content_type: &'static str, body: &'static str) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind raw peer");
        let port = listener.local_addr().expect("addr").port();
        let stop = Arc::new(AtomicBool::new(false));
        let halt = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("wp06-raw-peer".into())
            .spawn(move || {
                for conn in listener.incoming() {
                    if halt.load(SeqCst) {
                        break;
                    }
                    let Ok(mut stream) = conn else { continue };
                    let _ = drain_http_request(&mut stream);
                    let resp = format!(
                        "HTTP/1.1 {status_line}\r\nContent-Type: {content_type}\r\n\
                         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                    let _ = stream.flush();
                    let _ = stream.shutdown(Shutdown::Both);
                }
            })
            .expect("spawn raw peer");
        Self {
            port,
            stop,
            thread: Some(thread),
        }
    }

    fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for RawPeer {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn drain_http_request(stream: &mut TcpStream) -> Option<()> {
    stream.set_read_timeout(Some(WAIT)).ok()?;
    let mut r = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    if r.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut len = 0usize;
    loop {
        let mut h = String::new();
        let n = r.read_line(&mut h).ok()?;
        if n == 0 {
            return None;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            len = v.trim().parse().ok()?;
        }
    }
    let mut sink = Vec::new();
    (&mut r).take(len as u64).read_to_end(&mut sink).ok()?;
    Some(())
}

struct ScriptedAdapter {
    reply: Mutex<Option<VerificationReply>>,
}

impl AttemptAdapter for ScriptedAdapter {
    fn supported(&self, _op: Probe) -> Option<bool> {
        Some(true)
    }

    fn check(&self, _op: Probe, _attempt: &str) -> VerificationReply {
        self.reply
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .unwrap_or(VerificationReply::Inconclusive)
    }
}

// ------------------------------------------------------------------ U1..U5

#[test]
fn u1_accept_text_stage_faults_halt_and_preserve_domain_c_normal_wp06() {
    let stages = [
        "after_row",
        "after_event",
        "after_business_key",
        "after_edge",
        "after_followup",
        "after_receipt_write",
    ];
    for stage in stages {
        let d = TextDomain::new();
        let e = TextDomain::new();
        let (q_d, _armed) = open_with_fault(&d.dir, stage);
        let q_e = e.open_queue();

        let key = format!("u1-{stage}");
        let text = format!("U1 stage fault text for {stage}");
        let err = q_d
            .accept_text(d.token(), &key, &text)
            .expect_err("stage fault must fail accept_text");
        assert_eq!(err, Error::Storage, "stage {stage} should return Storage");
        wait_phase(&q_d, Phase::Failed);

        let after_err = q_d
            .accept_text(d.token(), "u1-after-fail", "blocked text")
            .expect_err("failed queue must reject subsequent writes");
        assert_eq!(after_err, Error::Stopped, "stage {stage} must stop queue");
        assert!(
            q_d.stop(WAIT).is_err(),
            "stage {stage}: stop on failed queue returns Err"
        );
        drop(q_d);

        // Healthy independent domain continues cleanly while d is failed.
        let r_e = q_e
            .accept_text(e.token(), "e-ok", "healthy progress")
            .expect("healthy domain accept_text");
        assert_eq!(
            read_original_text(&q_e, e.token(), &r_e.source_id).expect("read e"),
            "healthy progress"
        );
        q_e.stop(WAIT).expect("stop e");

        // Cold reopen confirms rollback, prior_gap, and safe retry of same key.
        let q2 = d.open_queue();
        assert!(
            q2.control().prior_gap,
            "stage {stage}: prior_gap must be set after fault"
        );
        assert_eq!(
            q2.committed(d.token(), &key, WAIT),
            Ok(false),
            "stage {stage}: rolled-back accept_text must be absent"
        );
        let r = q2
            .accept_text(d.token(), &key, &text)
            .expect("same key succeeds after recovery");
        assert_eq!(
            read_original_text(&q2, d.token(), &r.source_id).expect("read recovered"),
            text
        );
        q2.stop(WAIT).expect("clean stop");
    }
}

#[test]
fn u1_accept_text_lock_loss_pre_and_post_commit_c_normal_wp06() {
    let _g = serial();

    // Pre-commit lock loss on accept_text.
    {
        let d = TextDomain::new();
        let lock_path = d.dir.join("writer.lock");
        let moved_path = d.dir.join("writer.lock.moved");
        let (hit_tx, hit_rx) = mpsc::channel();
        let (rel_tx, rel_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let armed = Arc::new(AtomicBool::new(true));
        let rel_rx = Arc::new(Mutex::new(rel_rx));
        let cfg = Config {
            hook: Some(Arc::new(move |pt| match pt {
                "before_dispatch" if armed.swap(false, SeqCst) => {
                    let _ = hit_tx.send(());
                    let _ = rel_rx
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .recv_timeout(WAIT);
                }
                "writer_stopped" => {
                    let _ = stop_tx.send(());
                }
                _ => {}
            })),
            ..Config::default()
        };
        let q = Queue::open(&d.dir, cfg).expect("Queue::open");
        let tok = d.token();
        let err = std::thread::scope(|s| {
            let handle = s.spawn(|| q.accept_text(tok, "lock-pre", "pre-commit lock loss text"));
            hit_rx.recv_timeout(WAIT).expect("before_dispatch hit");
            fs::rename(&lock_path, &moved_path).expect("rename writer.lock");
            rel_tx.send(()).expect("release writer");
            handle.join().expect("join").expect_err("must fail")
        });
        assert_eq!(err, Error::Stopped);
        stop_rx.recv_timeout(WAIT).expect("writer_stopped");
        wait_phase(&q, Phase::Failed);
        assert!(q.stop(WAIT).is_err());
        drop(q);

        fs::rename(&moved_path, &lock_path).expect("restore writer.lock");
        let q2 = d.open_queue();
        assert!(q2.control().prior_gap);
        assert_eq!(q2.committed(d.token(), "lock-pre", WAIT), Ok(false));
        let r = q2
            .accept_text(d.token(), "lock-pre", "pre-commit lock loss text")
            .expect("retry after restore");
        assert_eq!(
            read_original_text(&q2, d.token(), &r.source_id).expect("readback"),
            "pre-commit lock loss text"
        );
        q2.stop(WAIT).expect("stop");
    }

    // Post-commit lock loss on accept_text.
    {
        let d = TextDomain::new();
        let lock_path = d.dir.join("writer.lock");
        let moved_path = d.dir.join("writer.lock.moved");
        let src = lock_path.clone();
        let dst = moved_path.clone();
        let (hit_tx, hit_rx) = mpsc::channel();
        let (stop_tx, stop_rx) = mpsc::channel();
        let armed = Arc::new(AtomicBool::new(true));
        let cfg = Config {
            hook: Some(Arc::new(move |pt| match pt {
                "writer_started" => {
                    let src = src.clone();
                    let dst = dst.clone();
                    let hit_tx = hit_tx.clone();
                    let armed = Arc::clone(&armed);
                    probe::on_boundary(move |stage, key| {
                        if stage == "after_commit_before_receipt"
                            && key == "lock-post"
                            && armed.swap(false, SeqCst)
                        {
                            fs::rename(&src, &dst).expect("rename writer.lock post-commit");
                            let _ = hit_tx.send(());
                        }
                    });
                }
                "writer_stopped" => {
                    let _ = stop_tx.send(());
                }
                _ => {}
            })),
            ..Config::default()
        };
        let q = Queue::open(&d.dir, cfg).expect("Queue::open");
        let err = q
            .accept_text(d.token(), "lock-post", "post-commit lock loss text")
            .expect_err("post-commit lock loss must surface Unknown");
        assert_eq!(err, Error::Unknown);
        hit_rx.recv_timeout(WAIT).expect("boundary hit");
        stop_rx.recv_timeout(WAIT).expect("writer_stopped");
        wait_phase(&q, Phase::Failed);
        assert!(q.stop(WAIT).is_err());
        drop(q);

        fs::rename(&moved_path, &lock_path).expect("restore writer.lock");
        let q2 = d.open_queue();
        assert!(
            q2.control().prior_gap,
            "prior_gap must be set after post-commit lock loss"
        );
        assert_eq!(q2.committed(d.token(), "lock-post", WAIT), Ok(true));
        let replayed = q2
            .accept_text(d.token(), "lock-post", "post-commit lock loss text")
            .expect("replay original accept_text key and intent");
        assert_eq!(
            read_original_text(&q2, d.token(), &replayed.source_id).expect("readback"),
            "post-commit lock loss text"
        );
        q2.stop(WAIT).expect("stop");

        // Mismatched command intent (Handle::recover checks main.append) must return Conflict.
        let store = Store::open(&d.dir).expect("cold Store::open");
        let p = store.authenticate(d.token()).expect("auth");
        assert_eq!(
            p.recover("lock-post", "post-commit lock loss text", None)
                .err(),
            Some(Error::Conflict)
        );
    }
}

#[test]
fn u2_dropped_commit_outcome_reused_reentered_unknown_c_normal_wp06() {
    // Unknown via dropped lookup on cold reopen.
    let d1 = TextDomain::new();
    let (q1, _) = open_with_fault(&d1.dir, "commit_failed");
    let err = q1
        .accept_text(d1.token(), "u2-unk", "unknown commit payload")
        .expect_err("commit_failed must return Unknown");
    assert_eq!(err, Error::Unknown);
    let _ = q1.stop(WAIT);
    drop(q1);

    {
        let store = Store::open(&d1.dir).expect("cold Store::open");
        let p = store.authenticate(d1.token()).expect("auth");
        probe::drop_next_lookup();
        let rec = p
            .recover("u2-unk", "unknown commit payload", None)
            .expect("recover with dropped lookup");
        assert!(
            matches!(rec, Recovery::Unknown),
            "dropped lookup must yield Recovery::Unknown, got {rec:?}"
        );
        // Original triple then resolves to either Reused or Reentered depending on commit boundary.
        let resolved = p
            .recover("u2-unk", "unknown commit payload", None)
            .expect("recover retry");
        assert!(
            matches!(resolved, Recovery::Reused(_) | Recovery::Reentered(_)),
            "original triple must resolve, got {resolved:?}"
        );
    }

    // Proven absent -> Reentered.
    let d2 = TextDomain::new();
    let (q2, _) = open_with_fault(&d2.dir, "after_row");
    assert_eq!(
        q2.accept_text(d2.token(), "u2-reenter", "reenter payload")
            .err(),
        Some(Error::Storage)
    );
    let _ = q2.stop(WAIT);
    drop(q2);
    {
        let store = Store::open(&d2.dir).expect("cold Store::open");
        let p = store.authenticate(d2.token()).expect("auth");
        let rec = p
            .recover("u2-reenter", "reenter payload", None)
            .expect("recover absent");
        assert!(
            matches!(rec, Recovery::Reentered(_)),
            "absent key must yield Recovery::Reentered, got {rec:?}"
        );
    }

    // Proven committed (matching main.append intent) -> Reused.
    let d3 = TextDomain::new();
    let q3 = d3.open_queue();
    let receipt = q3
        .submit(Lane::Normal, d3.token(), "u2-reuse", "reuse payload", None)
        .expect("submit committed")
        .wait(WAIT)
        .expect("committed receipt");
    q3.stop(WAIT).expect("stop");
    drop(q3);
    {
        let store = Store::open(&d3.dir).expect("cold Store::open");
        let p = store.authenticate(d3.token()).expect("auth");
        match p
            .recover("u2-reuse", "reuse payload", None)
            .expect("recover committed")
        {
            Recovery::Reused(r) => assert_eq!(r.source_id, receipt.source_id),
            other => panic!("committed key must yield Recovery::Reused, got {other:?}"),
        }
    }
}

#[test]
fn u3_queue_stop_outcomes_closed_failed_timeout_c_normal_wp06() {
    // Clean Closed.
    let d1 = TextDomain::new();
    let q1 = d1.open_queue();
    assert_eq!(q1.stop(WAIT), Ok(()));
    assert_eq!(q1.control().phase, Phase::Closed);

    // Failed.
    let d2 = TextDomain::new();
    let (q2, _) = open_with_fault(&d2.dir, "after_row");
    let _ = q2.accept_text(d2.token(), "u3-fail", "fail payload");
    wait_phase(&q2, Phase::Failed);
    assert_eq!(q2.stop(WAIT), Err(Error::Storage));
    assert_eq!(q2.control().phase, Phase::Failed);

    // Timeout while writer is blocked in before_dispatch -> Unknown & Stopping.
    let d3 = TextDomain::new();
    let (hit_tx, hit_rx) = mpsc::channel();
    let (rel_tx, rel_rx) = mpsc::channel();
    let armed = Arc::new(AtomicBool::new(true));
    let rel_rx = Arc::new(Mutex::new(rel_rx));
    let cfg = Config {
        hook: Some(Arc::new(move |pt| {
            if pt == "before_dispatch" && armed.swap(false, SeqCst) {
                let _ = hit_tx.send(());
                let _ = rel_rx
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(WAIT);
            }
        })),
        ..Config::default()
    };
    let q3 = Queue::open(&d3.dir, cfg).expect("Queue::open");
    let tok = d3.token();
    std::thread::scope(|s| {
        let worker = s.spawn(|| q3.accept_text(tok, "u3-slow", "slow payload"));
        hit_rx.recv_timeout(WAIT).expect("writer blocked");
        let stop_err = q3
            .stop(Duration::from_millis(50))
            .expect_err("timeout stop must return Err");
        assert_eq!(stop_err, Error::Unknown);
        assert_eq!(q3.control().phase, Phase::Stopping);

        rel_tx.send(()).expect("release writer");
        let _ = worker.join().expect("worker join");
    });
    assert_eq!(q3.stop(WAIT), Ok(()));
    assert_eq!(q3.control().phase, Phase::Closed);
}

#[test]
fn u4_cold_reopen_reconcile_requires_original_principal_key_intent_c_normal_wp06() {
    let d = TextDomain::new();
    let (q, _) = open_with_fault(&d.dir, "after_row");
    assert_eq!(
        q.accept_text(d.token(), "u4-key", "original intent").err(),
        Some(Error::Storage)
    );
    let _ = q.stop(WAIT);
    drop(q);

    let store = Store::open(&d.dir).expect("cold Store::open");
    let p = store.authenticate(d.token()).expect("auth owner");
    let other_p = store.authenticate(&d.creds.q).expect("auth non-owner");

    // Read fault produces Unknown and sets local hold.
    probe::drop_next_lookup();
    assert!(matches!(
        p.recover("u4-key", "original intent", None)
            .expect("recover"),
        Recovery::Unknown
    ));

    // Wrong principal is denied.
    assert_eq!(
        other_p.recover("u4-key", "original intent", None).err(),
        Some(Error::Denied)
    );

    // Mismatched intent or different key while pending/held stays Unknown.
    assert_eq!(
        p.recover("u4-key", "changed intent", None).err(),
        Some(Error::Unknown)
    );
    assert_eq!(
        p.recover("u4-other-key", "original intent", None).err(),
        Some(Error::Unknown)
    );

    // Exact original triple resolves.
    match p
        .recover("u4-key", "original intent", None)
        .expect("resolve")
    {
        Recovery::Reentered(_) | Recovery::Reused(_) => {}
        other => panic!("expected resolved outcome, got {other:?}"),
    }

    // Once committed, changed intent under the same key is a Conflict.
    assert_eq!(
        p.recover("u4-key", "changed intent", None).err(),
        Some(Error::Conflict)
    );
}

#[test]
fn u5_independent_progress_and_restored_agency_c_normal_wp06() {
    let d = TextDomain::new();
    let e = TextDomain::new();
    let (q_d, _) = open_with_fault(&d.dir, "after_row");
    let q_e = e.open_queue();

    assert_eq!(
        q_d.accept_text(d.token(), "u5-d-fail", "d original text")
            .err(),
        Some(Error::Storage)
    );
    wait_phase(&q_d, Phase::Failed);

    // Domain e completes a full Main turn while d is failed.
    stage_and_activate(&q_e, e.token(), "e-cfg", e.default_settings()).expect("e settings");
    let (_, step_e) = accept_and_claim(&q_e, e.token(), "e-turn", "hello from e").expect("e claim");
    e.peer.reply(answer("reply from e"));
    let run_e = drive_turn(&q_e, e.token(), step_e, KEY, 4, None, "e", None);
    let out_e = match run_e.end {
        TurnEnd::Output(ref id) => id.clone(),
        ref other => panic!("expected TurnEnd::Output on healthy domain e, got {other:?}"),
    };
    let view_e = q_e.turn(e.token(), &run_e.owner).expect("turn view e");
    assert_eq!(view_e.output.as_deref(), Some("reply from e"));
    assert_eq!(
        run_e
            .steps
            .last()
            .and_then(|s| s.snap.as_ref())
            .and_then(|s| s.saved.as_ref())
            .map(|s| s.response_id.as_str()),
        Some(out_e.as_str())
    );
    q_e.stop(WAIT).expect("stop e");
    assert!(q_d.stop(WAIT).is_err());
    drop(q_d);

    // Reconcile original key on d first, then restore full Main agency.
    {
        let store = Store::open(&d.dir).expect("cold Store::open d");
        let p = store.authenticate(d.token()).expect("auth d");
        assert!(matches!(
            p.recover("u5-d-fail", "d original text", None)
                .expect("recover d"),
            Recovery::Reentered(_)
        ));
    }
    let q_d2 = d.open_queue();
    stage_and_activate(&q_d2, d.token(), "d-cfg", d.default_settings()).expect("d settings");
    let (_, step_d) =
        accept_and_claim(&q_d2, d.token(), "d-turn", "hello from d").expect("d claim");
    d.peer.reply(answer("reply from d"));
    let run_d = drive_turn(&q_d2, d.token(), step_d, KEY, 4, None, "d", None);
    let out_d = match run_d.end {
        TurnEnd::Output(ref id) => id.clone(),
        ref other => panic!("expected TurnEnd::Output on restored domain d, got {other:?}"),
    };
    let view_d = q_d2.turn(d.token(), &run_d.owner).expect("turn view d");
    assert_eq!(view_d.output.as_deref(), Some("reply from d"));
    assert_eq!(
        run_d
            .steps
            .last()
            .and_then(|s| s.snap.as_ref())
            .and_then(|s| s.saved.as_ref())
            .map(|s| s.response_id.as_str()),
        Some(out_d.as_str())
    );
    q_d2.stop(WAIT).expect("stop d2");
}

// ------------------------------------------------------------ d16 & WP05

#[test]
fn d16_interrupted_call_begin_pre_and_post_commit_no_retry_c_normal_wp06() {
    // Pre-commit unknown on begin_send -> Prepared, 0 attempts, 0 debits.
    {
        let peer = Peer::new();
        let d = CallDomain::new("d16 pre-commit");
        let plan = d.plan(peer.port());
        let (q, armed) = open_with_call_fault(&d.dir, "call_before_unknown");
        let _ = q
            .prepare_call(&d.creds.p, "d16-pre-p", plan.clone())
            .expect("prepare");
        *armed.lock().unwrap_or_else(PoisonError::into_inner) = Some("call_before_unknown");
        assert_eq!(
            q.begin_send(&d.creds.p, "d16-pre-b", plan.clone(), KEY.into())
                .err(),
            Some(Error::Unknown)
        );
        assert_eq!(peer.count(), 0);
        let _ = q.stop(WAIT);
        drop(q);

        assert_eq!(
            Queue::open(&d.dir, Config::default()).err(),
            Some(Error::Unknown),
            "held call must refuse Queue::open before reconcile_call"
        );
        {
            let store = Store::open(&d.dir).expect("cold Store::open");
            let p = store.authenticate(&d.creds.p).expect("auth");
            assert_eq!(
                p.reconcile_call("d16-pre-b", &plan.slot())
                    .expect("reconcile pre-commit"),
                None
            );
        }

        let q2 = open(&d.dir);
        let snap = q2
            .call_snapshot(&d.creds.p, &plan.slot())
            .expect("snapshot")
            .expect("slot present");
        assert_eq!(snap.state, CallState::Prepared);
        assert_eq!(snap.attempts, 0);
        assert_eq!(snap.debits, 0);
        q2.stop(WAIT).expect("stop");
    }

    // Post-commit unknown on begin_send -> Uncertain, 1 attempt, 1 debit, no retry;
    // explicit Abandon closes it, late VerificationReply only appends evidence.
    {
        let peer = Peer::new();
        let d = CallDomain::new("d16 post-commit");
        let plan = d.plan(peer.port());
        let (q, armed) = open_with_call_fault(&d.dir, "call_after_unknown");
        let _ = q
            .prepare_call(&d.creds.p, "d16-post-p", plan.clone())
            .expect("prepare");
        *armed.lock().unwrap_or_else(PoisonError::into_inner) = Some("call_after_unknown");
        assert_eq!(
            q.begin_send(&d.creds.p, "d16-post-b", plan.clone(), KEY.into())
                .err(),
            Some(Error::Unknown)
        );
        assert_eq!(peer.count(), 0);
        let _ = q.stop(WAIT);
        drop(q);

        assert_eq!(
            Queue::open(&d.dir, Config::default()).err(),
            Some(Error::Unknown),
            "held call must refuse Queue::open before reconcile_call"
        );
        {
            let store = Store::open(&d.dir).expect("cold Store::open");
            let p = store.authenticate(&d.creds.p).expect("auth");
            let rec = p
                .reconcile_call("d16-post-b", &plan.slot())
                .expect("reconcile post-commit")
                .expect("committed intent present");
            assert!(matches!(
                rec.state,
                CallState::Sending | CallState::Uncertain
            ));
            assert_eq!(rec.attempts, 1);
            assert_eq!(rec.debits, 1);
        }

        let q2 = open(&d.dir);
        let snap = q2
            .call_snapshot(&d.creds.p, &plan.slot())
            .expect("snapshot")
            .expect("slot present");
        assert_eq!(snap.state, CallState::Uncertain);
        assert_eq!(snap.attempts, 1);
        assert_eq!(snap.debits, 1);
        let attempt = snap
            .current_attempt
            .clone()
            .expect("current_attempt present");

        let status = q2
            .call_status(&d.creds.p, &plan.slot())
            .expect("call_status");
        let abandoned = q2
            .control_call(
                &d.creds.p,
                "d16-abandon",
                &status,
                Control::Abandon("interrupted before send".into()),
            )
            .expect("abandon");
        assert_eq!(abandoned.disposition, Some(Disposition::Abandoned));
        let ev_before = abandoned.evidence_count;

        let adapter = ScriptedAdapter {
            reply: Mutex::new(Some(VerificationReply::Stream {
                attempt,
                raw: answer("late response").into_bytes(),
            })),
        };
        let checked = q2
            .check_attempt(
                &d.creds.p,
                "d16-late-lookup",
                &abandoned,
                Probe::Lookup,
                &adapter,
            )
            .expect("check_attempt");
        assert_eq!(checked.disposition, Some(Disposition::Abandoned));
        assert!(checked.evidence_count > ev_before);
        assert_eq!(peer.count(), 0);
        q2.stop(WAIT).expect("stop");
    }
}

#[test]
fn d16_partial_sse_frame_no_tool_dispatch_and_finish_post_commit_c_normal_wp06() {
    // Truncated SSE stream carrying partial tool_calls frame dispatches 0 reads.
    let d = TextDomain::new();
    let q = d.open_queue();
    stage_and_activate(&q, d.token(), "d16-cfg", d.default_settings()).expect("settings");
    let (_, step) = accept_and_claim(&q, d.token(), "d16-t", "read something").expect("claim");
    let partial = stream(
        &[fragment(
            0,
            Some("c1"),
            Some("log_read"),
            &ref_args("partial"),
        )],
        None,
    );
    d.peer.reply(partial);
    let stages = super::fixture::Stages::install();
    let run = drive_turn(&q, d.token(), step, KEY, 4, None, "d16", None);
    assert_eq!(stages.reads(), 0, "truncated SSE must never dispatch reads");
    assert!(
        !matches!(run.end, TurnEnd::Output(_)),
        "truncated SSE must not complete as Output"
    );
    q.stop(WAIT).expect("stop text domain");

    // Post-commit unknown on finish_call still preserves Saved on cold reopen.
    let peer = Peer::new();
    peer.reply(answer("saved answer"));
    let cd = CallDomain::new("d16 finish post-commit");
    let plan = cd.plan(peer.port());
    let (cq, armed) = open_with_call_fault(&cd.dir, "call_after_unknown");
    let _ = cq
        .prepare_call(&cd.creds.p, "d16-fin-p", plan.clone())
        .expect("prepare");
    let permit = cq
        .begin_send(&cd.creds.p, "d16-fin-b", plan.clone(), KEY.into())
        .expect("begin_send");
    let tx = permit.send();
    *armed.lock().unwrap_or_else(PoisonError::into_inner) = Some("call_after_unknown");
    assert_eq!(
        cq.finish_call(&cd.creds.p, "d16-fin-f", tx).err(),
        Some(Error::Unknown)
    );
    let _ = cq.stop(WAIT);
    drop(cq);

    assert_eq!(
        Queue::open(&cd.dir, Config::default()).err(),
        Some(Error::Unknown),
        "held call must refuse Queue::open before reconcile_call"
    );
    {
        let store = Store::open(&cd.dir).expect("cold Store::open");
        let p = store.authenticate(&cd.creds.p).expect("auth");
        let rec = p
            .reconcile_call("d16-fin-f", &plan.slot())
            .expect("reconcile finish_call")
            .expect("saved receipt present");
        assert_eq!(rec.state, CallState::Saved);
        assert_eq!(rec.attempts, 1);
        assert_eq!(rec.debits, 1);
    }

    let cq2 = open(&cd.dir);
    let snap = cq2
        .call_snapshot(&cd.creds.p, &plan.slot())
        .expect("snapshot")
        .expect("saved slot");
    assert_eq!(snap.state, CallState::Saved);
    assert_eq!(snap.attempts, 1);
    assert_eq!(snap.debits, 1);
    assert_eq!(
        cq2.saved_output(&cd.creds.p, &plan.slot())
            .expect("saved_output"),
        b"saved answer"
    );
    cq2.stop(WAIT).expect("stop");
}

#[test]
fn wp05_413_capacity_preserves_debit_and_requires_shrink_c_normal_wp06() {
    let raw = RawPeer::start(
        "413 Payload Too Large",
        "application/json",
        r#"{"error":{"code":"context_length_exceeded","message":"context too long"}}"#,
    );
    let d = CallDomain::new("wp05 413 capacity");
    let plan = d.plan(raw.port());
    let q = open(&d.dir);

    let _ = q
        .prepare_call(&d.creds.p, "cap-p", plan.clone())
        .expect("prepare");
    let permit = q
        .begin_send(&d.creds.p, "cap-b", plan.clone(), KEY.into())
        .expect("begin_send");
    let tx = permit.send();
    let snap = q
        .finish_call(&d.creds.p, "cap-f", tx)
        .expect("finish_call 413");
    assert_eq!(snap.state, CallState::Closed);
    assert_eq!(snap.attempts, 1);
    assert_eq!(snap.debits, 1);

    let status = q
        .call_status(&d.creds.p, &plan.slot())
        .expect("call_status");
    assert_eq!(status.disposition, Some(Disposition::Capacity));

    // Non-shrinking replan must be rejected with Conflict.
    assert_eq!(
        q.replan_call(&d.creds.p, "cap-replan-same", &snap, plan.clone())
            .err(),
        Some(Error::Conflict)
    );
    q.stop(WAIT).expect("stop");
}

#[test]
fn wp05_metering_handoff_merge_and_missing_never_zero_c_normal_wp06() {
    let peer = Peer::new();
    peer.reply(answer("metered"));
    let d = CallDomain::new("wp05 metering");
    let plan = d.plan(peer.port());
    let q = open(&d.dir);

    let _ = q
        .prepare_call(&d.creds.p, "met-p", plan.clone())
        .expect("prepare");
    let permit = q
        .begin_send(&d.creds.p, "met-b", plan.clone(), KEY.into())
        .expect("begin_send");
    let attempt = permit.attempt_id().to_owned();
    let tx = permit.send();
    let snap = q.finish_call(&d.creds.p, "met-f", tx).expect("finish_call");
    assert_eq!(snap.state, CallState::Saved);

    // Missing measures remain Unknown, never Known(0).
    let s0 = q.call_status(&d.creds.p, &plan.slot()).expect("s0");
    assert_eq!(s0.cost, Metric::Unknown);
    assert_eq!(s0.usage.reasoning, Metric::Unknown);

    // Matching Final keeps Known; conflicting Final produces Conflict.
    let s1 = q
        .record_usage(
            &d.creds.p,
            "met-cost-1",
            &plan.slot(),
            Reading {
                attempt_id: attempt.clone(),
                measure: Measure::Cost,
                unit: Unit::MicroUsd,
                merge: Merge::Final,
                value: Metric::Known(42),
            },
        )
        .expect("cost 1");
    assert_eq!(s1.cost, Metric::Known(42));

    let s2 = q
        .record_usage(
            &d.creds.p,
            "met-cost-2",
            &plan.slot(),
            Reading {
                attempt_id: attempt.clone(),
                measure: Measure::Cost,
                unit: Unit::MicroUsd,
                merge: Merge::Final,
                value: Metric::Known(99),
            },
        )
        .expect("cost conflict");
    assert_eq!(s2.cost, Metric::Conflict);

    // Delta sums unique keys; mixing Cumulative with Delta produces Conflict.
    let s3 = q
        .record_usage(
            &d.creds.p,
            "met-reas-d1",
            &plan.slot(),
            Reading {
                attempt_id: attempt.clone(),
                measure: Measure::Reasoning,
                unit: Unit::Tokens,
                merge: Merge::Delta("k1".into()),
                value: Metric::Known(10),
            },
        )
        .expect("delta 1");
    assert_eq!(s3.usage.reasoning, Metric::Known(10));

    let s4 = q
        .record_usage(
            &d.creds.p,
            "met-reas-d2",
            &plan.slot(),
            Reading {
                attempt_id: attempt.clone(),
                measure: Measure::Reasoning,
                unit: Unit::Tokens,
                merge: Merge::Delta("k2".into()),
                value: Metric::Known(15),
            },
        )
        .expect("delta 2");
    assert_eq!(s4.usage.reasoning, Metric::Known(25));

    let s5 = q
        .record_usage(
            &d.creds.p,
            "met-reas-cum",
            &plan.slot(),
            Reading {
                attempt_id: attempt,
                measure: Measure::Reasoning,
                unit: Unit::Tokens,
                merge: Merge::Cumulative(1),
                value: Metric::Known(30),
            },
        )
        .expect("cumulative mix");
    assert_eq!(s5.usage.reasoning, Metric::Conflict);

    q.stop(WAIT).expect("stop");
}
