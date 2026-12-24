//! WP05 package 4T controlled system tests (`tests_call::system`).
//!
//! Covers:
//! - C5 (`cases.zh-CN.md` §5 path 5): observation write failure, slow worker
//!   and bounded-queue saturation never block Call progress; authoritative
//!   `db_write_failed` retires the Store and stops the Queue, already-issued
//!   `SendPermit::send()` does not go outbound, new `begin_send` is refused,
//!   `trace().recover()` does not restart the authority writer, healthy domain
//!   `e` progresses, cold reopen reconciles the original command key (never
//!   trace logs alone), and a new independent Call advances after reopen.
//! - d04 (`WP05.zh-CN.md` D · T12-03): missing middle-frame usage across the
//!   four B03 arms (16/85/139/142 -> final `cache_read` 8448/0/0/512) persists
//!   across cold reopen without altering the business outcome; conflict check
//!   included on the final frame path.
//! - d06 (`WP05.zh-CN.md` D · T12-04): synthetic question-81 missing-evidence
//!   variants (`read_after_answer`, `missing_marker`, `bad_grade`,
//!   `judge_offline`) must never mark a Saved Call as a business failure or
//!   certify incomplete evidence as complete/published. Also includes the
//!   synthetic `c02` 7→6→5→4→3→2→1/1 denominator ledger.
//!   **API gap note**: the current codebase has no benchmark judge, grader or
//!   publication engine, so d06 and c02 are strictly synthetic and verify the
//!   real `Call` state isolation and `Trace`/`Coverage` non-certification
//!   boundary without inventing a judge or claiming business success.
//! - d07 (`WP05.zh-CN.md` D · T02-13): fixed history under authority
//!   revocation/restoration (denial without leakage, prefix re-comparison
//!   after restore, omitted usage stays `Metric::Unknown`) and pagination size
//!   changes (requests actually constructed from paginated results, then
//!   compared for wire prefix and source identity).
//!
//! All cases run on `127.0.0.1` loopback receivers with synthetic credentials
//! and real `Store`/`Queue` instances. No sleeps are used.

use super::fixture::{
    Clock, KB, KF, KP, Outbound, WAIT, arrival, check, close, dispatch, domain, domain_with, eq,
    expect, full, hard, healthy, no_new_permit, ok, open, reconcile, resolved, saved, set_read,
    snapshot, stage,
};
use super::receiver::{OUTPUT, REMOTE_ID, Receiver, Reply};
use super::{CRED, MODEL};
use crate::call::{CallState, Calls, Metric, Outcome, Stop, provider};
use crate::log::{Filter, Span};
use crate::queue::{CallJob, Phase};
use crate::tests::support::{Attempt, Meta, sha256_hex};
use crate::trace::{Capability, Control, Coverage, CoverageState, Isolation, Point};
use crate::{Error, SourceId, Store, probe};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_HEAD: usize = 64 * 1024;
const MAX_BODY: usize = 8 * 1024 * 1024;
const PAD_BYTES: usize = 1024;

fn run_system_case(
    name: &'static str,
    path: &'static str,
    row: &'static str,
    profile: &'static str,
    body: impl FnOnce(&Attempt),
) {
    let att = Attempt::new(
        name,
        Meta {
            path,
            variant: name,
            family_row: row,
            profile,
        },
    );
    let _clock = Clock::fixed();
    super::fixture::soft_begin();
    att.guard(|| {
        body(&att);
        super::fixture::soft_finish(&att)
    });
}

fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

// --------------------------------------------------- custom SSE loopback

struct CustomReceiver {
    port: u16,
    arrivals: Arc<Mutex<Vec<Vec<u8>>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl CustomReceiver {
    fn start(sse_body: Vec<u8>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind custom receiver");
        let port = listener.local_addr().expect("custom receiver addr").port();
        let arrivals = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, halt) = (Arc::clone(&arrivals), Arc::clone(&stop));
        let thread = std::thread::Builder::new()
            .name("custom-sse-receiver".into())
            .spawn(move || {
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                     Cache-Control: no-cache\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n",
                    sse_body.len()
                )
                .into_bytes();
                let payload = [response, sse_body].concat();
                for conn in listener.incoming() {
                    if halt.load(SeqCst) {
                        break;
                    }
                    let Ok(mut stream) = conn else { continue };
                    if let Some(body) = read_body(&mut stream) {
                        seen.lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push(body);
                        let _ = stream.write_all(&payload);
                        let _ = stream.flush();
                    }
                    let _ = stream.shutdown(Shutdown::Both);
                }
            })
            .expect("spawn custom receiver");
        Self {
            port,
            arrivals,
            stop,
            thread: Some(thread),
        }
    }

    fn port(&self) -> u16 {
        self.port
    }

    fn count(&self) -> usize {
        self.arrivals
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    fn bodies(&self) -> Vec<Vec<u8>> {
        self.arrivals
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for CustomReceiver {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn read_body(stream: &mut TcpStream) -> Option<Vec<u8>> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .ok()?;
    let mut r = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    if r.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let (mut length, mut chunked, mut head) = (0usize, false, line.len());
    loop {
        let mut h = String::new();
        let n = r.read_line(&mut h).ok()?;
        head += n;
        if n == 0 || head > MAX_HEAD {
            return None;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        let (k, v) = h.split_once(':')?;
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = v.trim().parse().ok()?,
            "transfer-encoding" => chunked = v.trim().eq_ignore_ascii_case("chunked"),
            _ => {}
        }
    }
    let mut body = Vec::new();
    if chunked {
        loop {
            let mut size_line = String::new();
            if r.read_line(&mut size_line).ok()? == 0 {
                break;
            }
            let hex = size_line.trim().split(';').next().unwrap_or("");
            let Ok(size) = usize::from_str_radix(hex, 16) else {
                break;
            };
            if size == 0 || body.len() + size > MAX_BODY {
                break;
            }
            let start = body.len();
            body.resize(start + size, 0);
            if r.read_exact(&mut body[start..]).is_err() {
                body.truncate(start);
                break;
            }
            let mut crlf = [0u8; 2];
            if r.read_exact(&mut crlf).is_err() {
                break;
            }
        }
    } else if length > 0 {
        let _ = (&mut r)
            .take(length.min(MAX_BODY) as u64)
            .read_to_end(&mut body);
    }
    Some(body)
}

fn sse_chunk(delta: Value, finish: Value) -> Value {
    json!({
        "id": REMOTE_ID,
        "object": "chat.completion.chunk",
        "created": 1_900_000_000u64,
        "model": MODEL,
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
    })
}

fn sse_encode(frames: &[Value]) -> Vec<u8> {
    let mut out = Vec::new();
    for frame in frames {
        out.extend_from_slice(b"data: ");
        out.extend_from_slice(&serde_json::to_vec(frame).expect("serialize sse frame"));
        out.extend_from_slice(b"\n\n");
    }
    out.extend_from_slice(b"data: [DONE]\n\n");
    out
}

fn sse_b03(hit: u64, prompt_tokens: u64, completion_tokens: u64) -> Vec<u8> {
    let miss = prompt_tokens - hit;
    let usage = json!({
        "id": REMOTE_ID,
        "object": "chat.completion.chunk",
        "created": 1_900_000_000u64,
        "model": MODEL,
        "choices": [],
        "usage": {
            "prompt_tokens": prompt_tokens,
            "completion_tokens": completion_tokens,
            "total_tokens": prompt_tokens + completion_tokens,
            "prompt_cache_hit_tokens": hit,
            "prompt_cache_miss_tokens": miss,
            "prompt_tokens_details": { "cached_tokens": hit },
        },
    });
    // Middle content frames deliberately omit `usage`.
    sse_encode(&[
        sse_chunk(json!({ "role": "assistant", "content": "" }), Value::Null),
        sse_chunk(json!({ "content": "MK-OUT-1 " }), Value::Null),
        sse_chunk(json!({ "content": "controlled answer" }), Value::Null),
        sse_chunk(json!({}), json!("stop")),
        usage,
    ])
}

// --------------------------------------------------- C5: path 5

#[test]
fn wp05_path5_observation_append_fail_call_progress_c_normal_wp05() {
    const N: &str = "wp05_path5_observation_append_fail_call_progress_c_normal_wp05";
    run_system_case(N, "wp05_path5", "C5 c24; E9", "normal", |att| {
        let (r, ru) = (
            Receiver::start(Reply::Complete),
            Receiver::start(Reply::Complete),
        );
        let (dir, fx) = domain(att, "d", r.port(), ru.port());
        let (q, _) = ok(att, "open", open(&dir, None));

        stage("inject_trace_append_fail");
        ok(
            att,
            "trace_arm",
            q.call_job(CallJob::Read, "trace_arm", 0, |store| {
                store.trace().control(Some(Arc::new(|point, _| Control {
                    fail_io: point == Point::Append,
                    ..Default::default()
                })));
                Ok(())
            }),
        );

        stage("call_under_impaired_trace");
        let (attempt, snap) = full(att, &q, &fx, &fx.plan, "c5-obs-io");
        expect(
            att,
            "c5_obs_io_saved",
            Some(&snap),
            Some((CallState::Saved, 1, 1)),
        );
        saved(att, &q, &fx, &snap, &attempt);
        check(att, "c5_obs_io_arrivals", eq("arrivals", r.count(), 1));
        no_new_permit(att, &q, &fx, &r, 1);

        // Flush observation worker so the failed append is reflected in health.
        let impaired = ok(
            att,
            "trace_flush_check",
            q.call_job(CallJob::Read, "trace_flush_check", 0, |store| {
                let _ = store.trace().flush();
                Ok(store.trace().status().impaired)
            }),
        );
        check(
            att,
            "c5_obs_io_impaired",
            eq("trace impaired", impaired, true),
        );
        check(
            att,
            "c5_obs_io_control_impaired",
            eq(
                "queue control trace_impaired",
                q.control().trace_impaired,
                true,
            ),
        );

        stage("unrelated_u_progress");
        let (ua, us) = full(att, &q, &fx, &fx.plan_u, "c5-obs-io-u");
        expect(
            att,
            "c5_obs_io_u_saved",
            Some(&us),
            Some((CallState::Saved, 1, 1)),
        );
        saved(att, &q, &fx, &us, &ua);
        check(att, "c5_obs_io_u_arrivals", eq("U arrivals", ru.count(), 1));

        // Clear fault and confirm trace recovery leaves the saved call untouched.
        let recovered = ok(
            att,
            "trace_clear_recover",
            q.call_job(CallJob::Read, "trace_clear_recover", 0, |store| {
                let t = store.trace();
                t.control(None);
                Ok(t.recover())
            }),
        );
        check(
            att,
            "c5_obs_io_recovered",
            eq("trace recover", recovered, true),
        );
        check(att, "close", eq("close", close(q), Ok(())));

        stage("cold_reopen");
        let (q, _) = ok(att, "reopen", open(&dir, None));
        let again = snapshot(att, &q, &fx);
        check(
            att,
            "c5_obs_io_reopen_unchanged",
            eq("snapshot after reopen", again.as_ref(), Some(&snap)),
        );
        saved(att, &q, &fx, &snap, &attempt);
        check(
            att,
            "c5_obs_io_reopen_arrivals",
            eq("arrivals", r.count(), 1),
        );
        check(att, "reclose", eq("close", close(q), Ok(())));
    });
}

#[test]
fn wp05_path5_observation_slow_and_queue_full_call_progress_c_normal_wp05() {
    const N: &str = "wp05_path5_observation_slow_and_queue_full_call_progress_c_normal_wp05";
    run_system_case(N, "wp05_path5", "C5 c24; E9", "normal", |att| {
        let r = Receiver::start(Reply::Complete);
        let (dir, fx) = domain(att, "d", r.port(), r.port());
        let (q, _) = ok(att, "open", open(&dir, None));

        stage("park_observation_worker_and_fill_queue");
        struct ReleaseGuard {
            tx: Option<mpsc::Sender<()>>,
        }
        impl ReleaseGuard {
            fn release(&mut self) {
                if let Some(tx) = self.tx.take() {
                    let _ = tx.send(());
                }
            }
        }
        impl Drop for ReleaseGuard {
            fn drop(&mut self) {
                self.release();
            }
        }

        let (hit_tx, hit_rx) = mpsc::channel::<()>();
        let (rel_tx, rel_rx) = mpsc::channel::<()>();
        let mut release_guard = ReleaseGuard { tx: Some(rel_tx) };
        let release = Arc::new(Mutex::new(Some(rel_rx)));
        let parked_once = Arc::new(AtomicBool::new(false));

        // Drain the startup lifecycle event first so `half_frame` fires reliably
        // on the next explicit `mark()`, matching `tests_trace.rs`.
        let (flushed_startup, drop0, gen0, marked) = ok(
            att,
            "trace_slow_arm",
            q.call_job(CallJob::Read, "trace_slow_arm", 0, move |store| {
                let t = store.trace();
                let flushed = t.flush();
                let st = t.status();
                let hit_tx = hit_tx.clone();
                let release = Arc::clone(&release);
                let parked_once = Arc::clone(&parked_once);
                t.cut(Some(Arc::new(move |site| {
                    if site == "half_frame"
                        && !parked_once.swap(true, SeqCst)
                        && let Some(rx) = release
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .take()
                    {
                        let _ = hit_tx.send(());
                        let _ = rx.recv();
                    }
                })));
                let marked = t.mark();
                Ok((flushed, st.dropped, st.generation, marked))
            }),
        );
        check(
            att,
            "c5_startup_flushed",
            eq("startup flushed before cut", flushed_startup, true),
        );
        check(att, "c5_mark_enqueued", eq("mark() enqueued", marked, true));

        // Wait for the `half_frame` hit outside `q.call_job` so the queue
        // writer thread is never blocked inside a job.
        if let Err(e) = hit_rx.recv_timeout(WAIT) {
            release_guard.release();
            let _ = q.call_job(CallJob::Read, "trace_clear_cut_on_timeout", 0, |store| {
                store.trace().cut(None);
                Ok(())
            });
            hard(att, "c5_half_frame_hit", &format!("timed out: {e}"));
        }

        // Saturate the bounded observation queue (MAX_QUEUE = 256) with a
        // bounded loop of 512 attempts without blocking or sleeping.
        let (dropped, last_cause, impaired, gen_during) = ok(
            att,
            "trace_fill_queue",
            q.call_job(CallJob::Read, "trace_fill_queue", 0, move |store| {
                let t = store.trace();
                for _ in 0..512 {
                    let _ = t.pad(PAD_BYTES);
                    if t.status().dropped > drop0 {
                        break;
                    }
                }
                let h = t.status();
                Ok((h.dropped, h.last, h.impaired, h.generation))
            }),
        );
        check(
            att,
            "c5_queue_full_dropped",
            eq(
                "dropped incremented when observation queue full",
                dropped > drop0,
                true,
            ),
        );
        check(
            att,
            "c5_queue_full_cause",
            eq("last loss cause", last_cause.as_deref(), Some("queue_full")),
        );
        check(
            att,
            "c5_queue_full_not_impaired",
            eq("queue_full must not impair trace", impaired, false),
        );
        check(
            att,
            "c5_queue_full_same_generation",
            eq("queue_full must not bump generation", gen_during, gen0),
        );

        stage("call_under_slow_full_trace");
        let (attempt, snap) = full(att, &q, &fx, &fx.plan, "c5-slow-full");
        expect(
            att,
            "c5_slow_full_saved",
            Some(&snap),
            Some((CallState::Saved, 1, 1)),
        );
        saved(att, &q, &fx, &snap, &attempt);
        check(att, "c5_slow_full_arrivals", eq("arrivals", r.count(), 1));

        // Release the parked observation worker and clear the cut before closing.
        release_guard.release();
        ok(
            att,
            "trace_clear_cut",
            q.call_job(CallJob::Read, "trace_clear_cut", 0, |store| {
                let t = store.trace();
                t.cut(None);
                let _ = t.flush();
                Ok(())
            }),
        );
        check(att, "close", eq("close", close(q), Ok(())));

        stage("cold_reopen");
        let (q, _) = ok(att, "reopen", open(&dir, None));
        let again = snapshot(att, &q, &fx);
        check(
            att,
            "c5_slow_full_reopen",
            eq("snapshot after reopen", again.as_ref(), Some(&snap)),
        );
        check(
            att,
            "c5_slow_full_reopen_arrivals",
            eq("arrivals", r.count(), 1),
        );
        check(att, "reclose", eq("close", close(q), Ok(())));
    });
}

#[test]
fn wp05_path5_authority_write_fail_trace_recover_stays_stopped_c_normal_wp05() {
    const N: &str = "wp05_path5_authority_write_fail_trace_recover_stays_stopped_c_normal_wp05";
    run_system_case(N, "wp05_path5", "C5 c24 c27; E9", "normal", |att| {
        let (r, ru) = (
            Receiver::start(Reply::Complete),
            Receiver::start(Reply::Complete),
        );
        let (dir, fx) = domain(att, "d", r.port(), ru.port());
        let p = fx.creds.p.as_str();
        let (q, _) = ok(att, "open", open(&dir, None));

        stage("prepare_and_mint_permit");
        ok(att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
        let permit = ok(
            att,
            "begin_send",
            q.begin_send(p, KB, fx.plan.clone(), CRED.into()),
        );
        let attempt = permit.attempt_id().to_owned();
        check(att, "arrivals_before_fault", eq("arrivals", r.count(), 0));

        stage("arm_trace_fail_and_trigger_authority_fail");
        ok(
            att,
            "trace_arm",
            q.call_job(CallJob::Read, "trace_arm", 0, |store| {
                store.trace().control(Some(Arc::new(|point, _| Control {
                    fail_io: point == Point::Append,
                    ..Default::default()
                })));
                Ok(())
            }),
        );
        let (witness_tx, witness_rx) = mpsc::channel();
        let owner = fx.creds.p.clone();
        let fail_res = q.call_job(CallJob::Prepare, "storage-fail", 0, move |store| {
            let h = store.authenticate(&owner)?;
            probe::fail_next("db_write_failed");
            let result = h.append("storage-fail", "text", None);
            let t = store.trace();
            // Flush before clearing the hook so the worker observes the I/O
            // failure and sets `impaired = true`.
            let flushed_before_recover = t.flush();
            let impaired_before_recover = t.status().impaired;
            t.control(None);
            let recovered = t.recover();
            let trace_impaired = t.status().impaired;
            let store_status = store.status().err();
            let _ = witness_tx.send((
                flushed_before_recover,
                impaired_before_recover,
                recovered,
                trace_impaired,
                store_status,
            ));
            result
        });
        check(
            att,
            "storage_fail_error",
            eq(
                "db_write_failed error",
                fail_res.err(),
                Some(Error::Storage),
            ),
        );
        let (
            flushed_before_recover,
            impaired_before_recover,
            recovered,
            trace_impaired,
            store_status,
        ) = witness_rx
            .recv_timeout(WAIT)
            .unwrap_or_else(|e| hard(att, "witness_recv", &format!("{e}")));
        att.note(
            "c5_authority_witness",
            json!({
                "flushed_before_recover": flushed_before_recover,
                "impaired_before_recover": impaired_before_recover,
                "trace_recovered": recovered,
                "trace_impaired": trace_impaired,
                "store_status_err": store_status.map(|e| format!("{e:?}")),
            }),
        );
        check(
            att,
            "c5_flush_before_clear_failed",
            eq(
                "trace flush before clearing hook",
                flushed_before_recover,
                false,
            ),
        );
        check(
            att,
            "c5_impaired_before_clear",
            eq(
                "trace impaired before clearing hook",
                impaired_before_recover,
                true,
            ),
        );
        check(
            att,
            "c5_trace_recovered_ok",
            eq("trace recover returned true", recovered, true),
        );
        check(
            att,
            "c5_trace_unimpaired",
            eq("trace impaired after recover", trace_impaired, false),
        );
        check(
            att,
            "c5_store_stays_stopped",
            eq(
                "store.status() after trace.recover()",
                store_status,
                Some(Error::Stopped),
            ),
        );

        stage("dispatch_blocked_on_failed_queue");
        let ctrl = q.control();
        check(
            att,
            "c5_queue_not_ready",
            eq("queue ready", ctrl.ready, false),
        );
        check(
            att,
            "c5_queue_phase_stopping_or_failed",
            eq(
                "queue phase",
                matches!(ctrl.phase, Phase::Stopping | Phase::Failed),
                true,
            ),
        );
        // Existing permit must NOT send outbound when the queue has stopped.
        let outbound = Outbound::install();
        let tx = permit.send();
        check(
            att,
            "c5_permit_no_outbound",
            eq("local outbound", outbound.count(), 0),
        );
        check(
            att,
            "c5_permit_zero_arrivals",
            eq("receiver arrivals", r.count(), 0),
        );
        check(
            att,
            "c5_permit_outcome_uncertain",
            eq(
                "transmission outcome is Uncertain",
                matches!(tx.outcome(), Outcome::Uncertain),
                true,
            ),
        );
        // New begin_send must be refused.
        check(
            att,
            "c5_new_begin_send_refused",
            eq(
                "new begin_send after authority failure",
                q.begin_send(p, "call-begin-after-fail", fx.plan_u.clone(), CRED.into())
                    .err(),
                Some(Error::Stopped),
            ),
        );

        stage("unrelated_healthy_domain_e");
        healthy(att);

        let stopped = close(q);
        check(
            att,
            "c5_queue_stop_failed",
            eq("Queue::stop returns Storage", stopped, Err(Error::Storage)),
        );

        stage("reconcile_original_keys");
        {
            let store = ok(att, "cold_store_open", Store::open(&dir));
            let h = ok(att, "auth_p", store.authenticate(p));
            check(
                att,
                "c5_storage_fail_absent",
                eq("storage-fail receipt", h.receipt("storage-fail"), Ok(None)),
            );
        }
        let found = reconcile(att, &dir, &fx, KB, false);
        check(
            att,
            "c5_original_kb_found",
            eq("original begin_send committed", found.is_some(), true),
        );
        if let Some(s) = &found {
            check(
                att,
                "c5_original_kb_attempt",
                eq(
                    "original attempt id",
                    s.current_attempt.as_deref(),
                    Some(attempt.as_str()),
                ),
            );
        }

        stage("reopen_and_advance_new_call");
        let (q, _) = ok(att, "reopen", open(&dir, None));
        let snap = snapshot(att, &q, &fx);
        expect(
            att,
            "c5_reopen_original_uncertain",
            snap.as_ref(),
            Some((CallState::Uncertain, 1, 1)),
        );
        no_new_permit(att, &q, &fx, &r, 0);
        // After reconciling the original key, a new independent call advances.
        let (ua, us) = full(att, &q, &fx, &fx.plan_u, "c5-after-reopen-u");
        expect(
            att,
            "c5_after_reopen_u_saved",
            Some(&us),
            Some((CallState::Saved, 1, 1)),
        );
        saved(att, &q, &fx, &us, &ua);
        check(
            att,
            "c5_after_reopen_u_arrivals",
            eq("U arrivals", ru.count(), 1),
        );
        check(att, "reclose", eq("close", close(q), Ok(())));
    });
}

// --------------------------------------------------- d04: B03 four arms

fn d04_case(att: &Attempt, arm: &str, hit: u64) {
    let prompt_tokens = 10_000u64;
    let completion_tokens = 12u64;
    let body = sse_b03(hit, prompt_tokens, completion_tokens);
    let r = CustomReceiver::start(body.clone());
    let (dir, fx) = domain(att, arm, r.port(), r.port());
    let p = fx.creds.p.as_str();
    let (q, _) = ok(att, "open", open(&dir, None));

    stage("send_and_save");
    let prepared = ok(att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
    expect(
        att,
        "prepared",
        Some(&prepared),
        Some((CallState::Prepared, 0, 0)),
    );
    let (attempt, tx) = dispatch(att, &q, &fx, KB, &fx.plan);
    let done = ok(att, "finish_call", q.finish_call(p, KF, tx));
    expect(att, "saved", Some(&done), Some((CallState::Saved, 1, 1)));
    let Some(s) = &done.saved else {
        hard(att, "saved_present", "Saved slot without saved metadata")
    };
    check(
        att,
        "d04_binding",
        eq(
            "attempt, stop, native, raw digest, output digest",
            (
                s.attempt_id.as_str(),
                s.stop,
                s.native_stop.as_deref(),
                s.original_digest.as_str(),
                s.output_digest.as_str(),
            ),
            (
                attempt.as_str(),
                Stop::End,
                Some("stop"),
                sha256_hex(&body).as_str(),
                sha256_hex(OUTPUT.as_bytes()).as_str(),
            ),
        ),
    );
    check(
        att,
        "d04_final_frame_usage",
        eq(
            "input, output, cache_read, cache_write",
            (
                s.usage.input,
                s.usage.output,
                s.usage.cache_read,
                s.usage.cache_write,
            ),
            (
                Metric::Known(prompt_tokens),
                Metric::Known(completion_tokens),
                Metric::Known(hit),
                Metric::Unsupported,
            ),
        ),
    );
    check(att, "d04_arrivals", eq("arrivals", r.count(), 1));
    check(att, "close", eq("close", close(q), Ok(())));

    stage("cold_reopen");
    let (q, _) = ok(att, "reopen", open(&dir, None));
    let again = snapshot(att, &q, &fx);
    check(
        att,
        "d04_reopen_persists",
        eq("snapshot after cold reopen", again.as_ref(), Some(&done)),
    );
    check(
        att,
        "d04_reopen_cache_read",
        eq(
            "cache_read after reopen",
            again
                .as_ref()
                .and_then(|snap| snap.saved.as_ref())
                .map(|saved| saved.usage.cache_read),
            Some(Metric::Known(hit)),
        ),
    );
    check(att, "d04_reopen_arrivals", eq("arrivals", r.count(), 1));
    check(att, "reclose", eq("close", close(q), Ok(())));
}

macro_rules! d04 {
    ($($name:ident => $arm:literal, $hit:expr,)*) => {$(
        #[test]
        fn $name() {
            const N: &str = stringify!($name);
            run_system_case(N, "wp05_d04", "d04 T12-03", "normal", |att| {
                d04_case(att, $arm, $hit);
            });
        }
    )*};
}

d04! {
    t12_03_usage_frames_d04_save_b03_1_none_c_normal_wp05 => "b03_1", 8448,
    t12_03_usage_frames_d04_save_b03_2_none_c_normal_wp05 => "b03_2", 0,
    t12_03_usage_frames_d04_save_b03_3_none_c_normal_wp05 => "b03_3", 0,
    t12_03_usage_frames_d04_save_b03_4_none_c_normal_wp05 => "b03_4", 512,
}

// --------------------------------------------------- d06: question-81 gaps

#[derive(Clone, Copy)]
enum D06Variant {
    ReadAfterAnswer,
    MissingMarker,
    BadGrade,
    JudgeOffline,
}

impl D06Variant {
    fn coverage(self) -> Coverage {
        match self {
            Self::ReadAfterAnswer => Coverage {
                cutoff: false,
                ..Coverage::default()
            },
            Self::MissingMarker => Coverage {
                stages: false,
                ..Coverage::default()
            },
            Self::BadGrade => Coverage {
                known_version: false,
                ..Coverage::default()
            },
            Self::JudgeOffline => Coverage {
                continuous: false,
                ..Coverage::default()
            },
        }
    }

    fn expected_state(self) -> CoverageState {
        match self {
            Self::ReadAfterAnswer => CoverageState::Delayed,
            Self::MissingMarker | Self::BadGrade => CoverageState::Unsupported,
            Self::JudgeOffline => CoverageState::Lost,
        }
    }
}

fn d06_case(att: &Attempt, variant: D06Variant) {
    let r = Receiver::start(Reply::Complete);
    let (dir, fx) = domain(att, "d", r.port(), r.port());
    let (q, _) = ok(att, "open", open(&dir, None));

    stage("business_call_saved");
    let (attempt, snap) = full(att, &q, &fx, &fx.plan, "d06");
    expect(
        att,
        "d06_saved",
        Some(&snap),
        Some((CallState::Saved, 1, 1)),
    );
    saved(att, &q, &fx, &snap, &attempt);
    check(att, "d06_arrivals", eq("arrivals", r.count(), 1));
    check(att, "close", eq("close", close(q), Ok(())));

    stage("fixture_evidence_non_certification");
    // Synthetic only: Q81 variants do not represent a real judge/grader or
    // certify business/publication success.
    att.note(
        "d06_synthetic_only",
        json!({
            "synthetic": true,
            "business_certified": false,
            "expected_state": format!("{:?}", variant.expected_state()),
        }),
    );
    let cov = variant.coverage();
    check(
        att,
        "d06_coverage_not_complete",
        eq("coverage state", cov.state(), variant.expected_state()),
    );
    check(
        att,
        "d06_not_certified_zero",
        eq("coverage certify(0)", cov.certify(0), None),
    );
    check(
        att,
        "d06_not_certified_published",
        eq("coverage certify(1)", cov.certify(1), None),
    );
    // Open in fixture mode on the same domain; observation must not alter the
    // saved business state or trigger any outbound request.
    let store = ok(att, "fixture_store_open", Store::open(&dir));
    let proof = Isolation {
        storage: true,
        credentials: true,
        session: true,
        target: true,
        until_ms: wall_ms() + 60_000,
        revision: 1,
    };
    ok(att, "trace_configure", store.trace().configure(Some(proof)));
    let obs = ok(
        att,
        "grant_observe",
        store
            .trace()
            .grant(&fx.creds.p, "d06-session", "main", Capability::Observe),
    );
    check(
        att,
        "d06_observe_only_no_output_capture",
        eq(
            "ready.output without capture",
            store.trace().ready().output,
            false,
        ),
    );
    store.trace().retract(&obs);
    drop(store);

    stage("cold_reopen_unchanged");
    let (q, _) = ok(att, "reopen", open(&dir, None));
    let again = snapshot(att, &q, &fx);
    check(
        att,
        "d06_saved_not_marked_failed",
        eq("Saved call unchanged", again.as_ref(), Some(&snap)),
    );
    check(att, "d06_reopen_arrivals", eq("arrivals", r.count(), 1));
    check(att, "reclose", eq("close", close(q), Ok(())));
}

macro_rules! d06 {
    ($($name:ident => $variant:ident,)*) => {$(
        #[test]
        fn $name() {
            const N: &str = stringify!($name);
            run_system_case(N, "wp05_d06", "d06 T12-04", "fixture", |att| {
                d06_case(att, D06Variant::$variant);
            });
        }
    )*};
}

d06! {
    t12_04_candidate_denominator_d06_evidence_read_after_answer_none_c_fixture_wp05 => ReadAfterAnswer,
    t12_04_candidate_denominator_d06_evidence_missing_marker_none_c_fixture_wp05 => MissingMarker,
    t12_04_candidate_denominator_d06_evidence_bad_grade_none_c_fixture_wp05 => BadGrade,
    t12_04_candidate_denominator_d06_evidence_judge_offline_none_c_fixture_wp05 => JudgeOffline,
}

// --------------------------------------------------- d07: fixed history

fn collect_pages(
    att: &Attempt,
    label: &str,
    q: &crate::queue::Queue,
    token: &str,
    limit: usize,
) -> Vec<(u64, String)> {
    let mut cursor: Option<String> = None;
    let mut items = Vec::new();
    let filter = Filter::default();
    loop {
        let page = ok(
            att,
            label,
            q.list(token, &filter, limit, cursor.as_deref(), WAIT),
        );
        for m in page.members {
            items.push((m.event_seq, m.source.0));
        }
        if page.done {
            break;
        }
        cursor = page.next;
    }
    items
}

fn fixed_history_texts(pairs: usize) -> Vec<String> {
    (0..pairs)
        .flat_map(|i| {
            [
                format!("fixed history question {i:02}: stable context marker"),
                format!("fixed history answer {i:02}: stable context reply"),
            ]
        })
        .collect()
}

#[test]
fn t02_13_prefix_history_d07_inspect_authority_none_c_normal_wp05() {
    const N: &str = "t02_13_prefix_history_d07_inspect_authority_none_c_normal_wp05";
    run_system_case(N, "wp05_d07", "d07 T02-13; b34-b36", "normal", |att| {
        let omit_usage = sse_encode(&[
            sse_chunk(json!({ "role": "assistant", "content": "" }), Value::Null),
            sse_chunk(json!({ "content": "MK-OUT-1 " }), Value::Null),
            sse_chunk(json!({ "content": "controlled answer" }), Value::Null),
            sse_chunk(json!({}), json!("stop")),
        ]);
        let r = CustomReceiver::start(omit_usage);
        let history = fixed_history_texts(4);
        let (dir, fx) = domain_with(att, "d", r.port(), r.port(), &history);
        let p = fx.creds.p.as_str();
        let baseline = ok(
            att,
            "encode_baseline",
            provider::encode(&resolved(&fx, &fx.plan)),
        );
        let baseline_u = ok(
            att,
            "encode_baseline_u",
            provider::encode(&resolved(&fx, &fx.plan_u)),
        );
        let boundary = baseline.inspection.stable_end;
        check(
            att,
            "d07_baseline_boundary",
            eq(
                "stable_end matches",
                baseline_u.inspection.stable_end,
                boundary,
            ),
        );

        stage("revoke_history_source");
        let revoked_src = fx.plan.history[2].source.clone();
        let revoked_text = fx.texts.get(&revoked_src.0).cloned().expect("revoked text");
        let rev_after_revoke = set_read(att, &dir, &fx, &revoked_src, false);
        let mut plan_revoked = fx.plan.clone();
        plan_revoked.grant_rev = rev_after_revoke;
        let (q, _) = ok(att, "open_revoked", open(&dir, None));
        let err = q.prepare_call(p, KP, plan_revoked).err();
        check(
            att,
            "d07_revoked_denied",
            eq("prepare with revoked history", err, Some(Error::Denied)),
        );
        check(
            att,
            "d07_revoked_no_outbound",
            eq("arrivals while revoked", r.count(), 0),
        );
        // Unprivileged read must not disclose revoked content.
        let read_err = q.read(p, &revoked_src, 0, revoked_text.len(), WAIT);
        check(
            att,
            "d07_revoked_read_denied",
            eq("read revoked source denied", read_err.is_err(), true),
        );
        check(att, "close_revoked", eq("close", close(q), Ok(())));

        stage("restore_and_recompare");
        let rev_after_restore = set_read(att, &dir, &fx, &revoked_src, true);
        let mut plan_restored = fx.plan.clone();
        plan_restored.grant_rev = rev_after_restore;
        let (q, _) = ok(att, "open_restored", open(&dir, None));
        let prepared = ok(
            att,
            "prepare_restored",
            q.prepare_call(p, "d07-prepare-restored", plan_restored.clone()),
        );
        let (_, tx) = dispatch(att, &q, &fx, "d07-begin-restored", &plan_restored);
        let done = ok(
            att,
            "finish_restored",
            q.finish_call(p, "d07-finish-restored", tx),
        );
        expect(
            att,
            "d07_restored_saved",
            Some(&done),
            Some((CallState::Saved, 1, 1)),
        );
        // Missing usage in response must stay Unknown, never imputed zero.
        check(
            att,
            "d07_unknown_hit_not_zero",
            eq(
                "cache_read when omitted",
                done.saved.as_ref().map(|s| s.usage.cache_read),
                Some(Metric::Unknown),
            ),
        );
        if let Some(body) = r.bodies().first() {
            let prefix = provider::prefix(&baseline.wire, body, boundary);
            check(
                att,
                "d07_restored_prefix_matches_baseline",
                eq("prefix >= boundary", prefix.is_ok(), true),
            );
            check(
                att,
                "d07_restored_wire_digest",
                eq("wire digest", sha256_hex(body), prepared.wire_digest),
            );
        } else {
            hard(
                att,
                "d07_restored_body",
                "expected one arrival after restore",
            );
        }
        check(att, "d07_final_arrivals", eq("arrivals", r.count(), 1));
        check(att, "close_restored", eq("close", close(q), Ok(())));
    });
}

fn history_from_pages(pages: &[(u64, String)], fx: &super::fixture::Fixture) -> Vec<Span> {
    let history_ids: std::collections::HashSet<&str> = fx
        .plan
        .history
        .iter()
        .map(|s| s.source.0.as_str())
        .collect();
    pages
        .iter()
        .filter(|(_, id)| history_ids.contains(id.as_str()))
        .map(|(_, id)| {
            let text = fx.texts.get(id).expect("known history text");
            Span {
                source: SourceId(id.clone()),
                rev: 1,
                start: 0,
                end: text.len(),
            }
        })
        .collect()
}

#[test]
fn t02_13_prefix_history_d07_inspect_page_size_none_c_normal_wp05() {
    const N: &str = "t02_13_prefix_history_d07_inspect_page_size_none_c_normal_wp05";
    run_system_case(N, "wp05_d07", "d07 T02-13; b34", "normal", |att| {
        let r = Receiver::start(Reply::Complete);
        let history = fixed_history_texts(6);
        let (dir, fx) = domain_with(att, "d", r.port(), r.port(), &history);
        let (q, _) = ok(att, "open", open(&dir, None));

        stage("compare_page_sizes");
        let small = collect_pages(att, "list_small", &q, &fx.creds.p, 2);
        let large = collect_pages(att, "list_large", &q, &fx.creds.p, 100);
        check(
            att,
            "d07_page_size_same_members",
            eq("small vs large list order", small.clone(), large.clone()),
        );

        // Actually construct RequestPlans from the paginated member lists.
        let mut plan_small = fx.plan.clone();
        plan_small.history = history_from_pages(&small, &fx);
        let mut plan_large = fx.plan_u.clone();
        plan_large.history = history_from_pages(&large, &fx);
        check(
            att,
            "d07_page_small_history_len",
            eq(
                "history reconstructed from page_size=2",
                plan_small.history.len(),
                fx.plan.history.len(),
            ),
        );
        check(
            att,
            "d07_page_large_history_len",
            eq(
                "history reconstructed from page_size=100",
                plan_large.history.len(),
                fx.plan.history.len(),
            ),
        );
        check(
            att,
            "d07_page_reconstructed_sources_match",
            eq(
                "reconstructed history spans match baseline",
                (&plan_small.history, &plan_large.history),
                (&fx.plan.history, &fx.plan.history),
            ),
        );

        stage("prefix_stable_across_page_sizes");
        let fa = ok(
            att,
            "encode_a",
            provider::encode(&resolved(&fx, &plan_small)),
        );
        let fb = ok(
            att,
            "encode_b",
            provider::encode(&resolved(&fx, &plan_large)),
        );
        let boundary = fa.inspection.stable_end;
        check(
            att,
            "d07_page_size_same_boundary",
            eq("stable_end", fb.inspection.stable_end, boundary),
        );
        // Compare wire-span sources and roles across both constructed requests.
        let spans_a: Vec<(&str, Option<&Span>)> = fa
            .inspection
            .spans
            .iter()
            .map(|s| (s.role.as_str(), s.source.as_ref()))
            .collect();
        let spans_b: Vec<(&str, Option<&Span>)> = fb
            .inspection
            .spans
            .iter()
            .map(|s| (s.role.as_str(), s.source.as_ref()))
            .collect();
        check(
            att,
            "d07_page_size_same_history_sources",
            eq(
                "history wire-span roles and sources",
                &spans_a[..spans_a.len().saturating_sub(1)],
                &spans_b[..spans_b.len().saturating_sub(1)],
            ),
        );
        full(att, &q, &fx, &plan_small, "d07-page-a");
        full(att, &q, &fx, &plan_large, "d07-page-b");
        let got = r.arrivals();
        check(att, "d07_page_arrivals", eq("arrivals", got.len(), 2));
        if let [a, b] = got.as_slice() {
            arrival(att, "d07_page_arrival_a", a, &sha256_hex(&fa.wire));
            arrival(att, "d07_page_arrival_b", b, &sha256_hex(&fb.wire));
            check(
                att,
                "d07_page_prefix_valid",
                eq(
                    "prefix across received bodies",
                    provider::prefix(&a.body, &b.body, boundary).is_ok(),
                    true,
                ),
            );
        }
        check(att, "close", eq("close", close(q), Ok(())));
    });
}

// --------------------------------------------------- c02: synthetic ledger

#[derive(Clone, Copy)]
struct C02Row {
    candidate: &'static str,
    executed: bool,
    finished: bool,
    observable: bool,
    evidence_valid: bool,
    judgeable: bool,
    passed: Option<bool>,
}

#[derive(Debug, PartialEq, Eq)]
struct C02Counts {
    planned: usize,
    executed: usize,
    finished: usize,
    observable: usize,
    evidence_valid: usize,
    judgeable: usize,
    passed: usize,
    known_fail: usize,
    executed_unjudged: usize,
    unexecuted: usize,
    planned_unjudged: usize,
}

fn c02_tally(rows: &[C02Row], candidate: &str) -> C02Counts {
    let subset: Vec<&C02Row> = rows.iter().filter(|r| r.candidate == candidate).collect();
    let planned = subset.len();
    let executed = subset.iter().filter(|r| r.executed).count();
    let finished = subset.iter().filter(|r| r.executed && r.finished).count();
    let observable = subset
        .iter()
        .filter(|r| r.executed && r.finished && r.observable)
        .count();
    let evidence_valid = subset
        .iter()
        .filter(|r| r.executed && r.finished && r.observable && r.evidence_valid)
        .count();
    let judgeable = subset
        .iter()
        .filter(|r| r.executed && r.finished && r.observable && r.evidence_valid && r.judgeable)
        .count();
    let passed = subset
        .iter()
        .filter(|r| {
            r.executed
                && r.finished
                && r.observable
                && r.evidence_valid
                && r.judgeable
                && r.passed == Some(true)
        })
        .count();
    let known_fail = subset
        .iter()
        .filter(|r| {
            r.executed
                && r.finished
                && r.observable
                && r.evidence_valid
                && r.judgeable
                && r.passed == Some(false)
        })
        .count();
    let executed_unjudged = executed - judgeable;
    let unexecuted = planned - executed;
    let planned_unjudged = planned - judgeable;
    C02Counts {
        planned,
        executed,
        finished,
        observable,
        evidence_valid,
        judgeable,
        passed,
        known_fail,
        executed_unjudged,
        unexecuted,
        planned_unjudged,
    }
}

/// Synthetic `c02` denominator ledger (`WP05-C.zh-CN.md`): 7→6→5→4→3→2→1/1.
/// Strictly synthetic: does not score a real model or certify publication.
#[test]
fn t12_04_candidate_denominator_c02_counts_synthetic_ledger_none_c_normal_wp05() {
    let base = vec![
        // complete
        C02Row {
            candidate: "v1",
            executed: true,
            finished: true,
            observable: true,
            evidence_valid: true,
            judgeable: true,
            passed: Some(true),
        },
        // known_fail
        C02Row {
            candidate: "v1",
            executed: true,
            finished: true,
            observable: true,
            evidence_valid: true,
            judgeable: true,
            passed: Some(false),
        },
        // judge_error
        C02Row {
            candidate: "v1",
            executed: true,
            finished: true,
            observable: true,
            evidence_valid: true,
            judgeable: false,
            passed: None,
        },
        // invalid
        C02Row {
            candidate: "v1",
            executed: true,
            finished: true,
            observable: true,
            evidence_valid: false,
            judgeable: false,
            passed: None,
        },
        // unobserved
        C02Row {
            candidate: "v1",
            executed: true,
            finished: true,
            observable: false,
            evidence_valid: false,
            judgeable: false,
            passed: None,
        },
        // aborted
        C02Row {
            candidate: "v1",
            executed: true,
            finished: false,
            observable: false,
            evidence_valid: false,
            judgeable: false,
            passed: None,
        },
        // preflight_rejected
        C02Row {
            candidate: "v1",
            executed: false,
            finished: false,
            observable: false,
            evidence_valid: false,
            judgeable: false,
            passed: None,
        },
    ];
    let want = C02Counts {
        planned: 7,
        executed: 6,
        finished: 5,
        observable: 4,
        evidence_valid: 3,
        judgeable: 2,
        passed: 1,
        known_fail: 1,
        executed_unjudged: 4,
        unexecuted: 1,
        planned_unjudged: 5,
    };
    assert_eq!(c02_tally(&base, "v1"), want);

    // Adding another version and a rerun leaves the original 7-row candidate
    // and every denominator unchanged.
    let mut extended = base;
    extended.push(C02Row {
        candidate: "v2",
        executed: true,
        finished: true,
        observable: true,
        evidence_valid: true,
        judgeable: true,
        passed: Some(true),
    });
    extended.push(C02Row {
        candidate: "v1-rerun",
        executed: true,
        finished: true,
        observable: true,
        evidence_valid: true,
        judgeable: true,
        passed: Some(true),
    });
    assert_eq!(c02_tally(&extended, "v1"), want);
    assert_eq!(c02_tally(&extended, "v2").planned, 1);
    assert_eq!(c02_tally(&extended, "v1-rerun").planned, 1);
}
