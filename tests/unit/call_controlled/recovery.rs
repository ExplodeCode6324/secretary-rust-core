//! WP05 4A controlled recovery, retry, renewal, control and metering tests
//! (docs/fix/2026-12-23-issue14-wp05/cases.zh-CN.md §3 E4–E6/E12, §4.3, §5 C3/C6;
//! route.zh-CN.md for OpenCode Chat Completions rejection/stream rules).
//!
//! Lane `c` only: real Store and Queue, production `SendPermit::send` against
//! `Endpoint::Loopback` on 127.0.0.1. No real endpoint, credential file, or
//! external network is touched. Test clocks are synchronized on both the caller
//! thread and the Queue writer thread.

use crate::Error;
use crate::call::{
    AttemptAdapter, CallSlot, CallState, CallStatus, Calls, Control, Disposition, Measure, Merge,
    Metric, Probe, Reading, Snapshot, Unit, Verification, VerificationReply, set_test_time,
};
use crate::queue::{Config, Queue};
use crate::tests::support::{
    Attempt, ChildCtx, libtest_name, run_child_and_kill, sha256_hex, write_secret,
};
use crate::{Store, probe};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::{CRED, MODEL, T0, fixture, receiver};
use fixture::{
    Fixture, KB, KF, KP, Park, check, close, dispatch, domain, eq, expect, full, hard, healthy, ok,
    open_refused, reconcile, saved, set_read, snapshot, stage,
};
use receiver::{OUTPUT, Receiver, Reply, sse};

macro_rules! case {
    ($name:ident, $row:literal, |$att:ident| $body:expr) => {
        #[test]
        fn $name() {
            const N: &str = stringify!($name);
            let $att = $crate::tests::support::Attempt::new(
                N,
                $crate::tests::support::Meta {
                    path: "wp05_4a",
                    variant: N,
                    family_row: $row,
                    profile: "normal",
                },
            );
            $crate::tests_call::fixture::soft_begin();
            $att.guard(|| {
                $body;
                $crate::tests_call::fixture::soft_finish(&$att)
            });
        }
    };
}

// -------------------------------------------------- dual-thread test clock

struct TestClock(Arc<AtomicU64>);

impl TestClock {
    fn new(ms: u64) -> Self {
        set_test_time(Some(ms));
        Self(Arc::new(AtomicU64::new(ms)))
    }

    fn set(&self, ms: u64) {
        self.0.store(ms, SeqCst);
        set_test_time(Some(ms));
    }

    fn shared(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.0)
    }
}

impl Drop for TestClock {
    fn drop(&mut self) {
        set_test_time(None);
    }
}

fn open_clocked(dir: &Path, clock: &TestClock) -> Result<Queue, Error> {
    let shared = clock.shared();
    let config = Config {
        hook: Some(Arc::new(move |point| {
            if matches!(point, "writer_started" | "before_dispatch") {
                set_test_time(Some(shared.load(SeqCst)));
            }
        })),
        ..Config::default()
    };
    Queue::open(dir, config)
}

// ------------------------------------------- scripted loopback receiver

#[derive(Clone)]
enum Script {
    HttpJson(u16, Value),
    SseComplete,
    RawSse(Vec<u8>),
    Drop,
}

struct ScriptReceiver {
    port: u16,
    arrivals: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ScriptReceiver {
    fn start(scripts: Vec<Script>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind script receiver");
        let port = listener.local_addr().expect("script receiver addr").port();
        let arrivals = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let queue = Arc::new(Mutex::new(VecDeque::from(scripts)));
        let (seen, halt) = (Arc::clone(&arrivals), Arc::clone(&stop));
        let thread = std::thread::Builder::new()
            .name("script-receiver".into())
            .spawn(move || {
                for conn in listener.incoming() {
                    if halt.load(SeqCst) {
                        break;
                    }
                    let Ok(mut stream) = conn else { continue };
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    if drain_http(&mut stream) {
                        seen.fetch_add(1, SeqCst);
                        let next = queue
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .pop_front();
                        match next.unwrap_or(Script::Drop) {
                            Script::HttpJson(status, body) => {
                                let raw = serde_json::to_vec(&body).expect("json body");
                                let head = format!(
                                    "HTTP/1.1 {status} Error\r\nContent-Type: application/json\r\n\
                                     Content-Length: {}\r\nConnection: close\r\n\r\n",
                                    raw.len()
                                );
                                let _ = stream.write_all(head.as_bytes());
                                let _ = stream.write_all(&raw);
                                let _ = stream.flush();
                            }
                            Script::SseComplete => {
                                let raw = sse();
                                let head = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                                     Content-Length: {}\r\nConnection: close\r\n\r\n",
                                    raw.len()
                                );
                                let _ = stream.write_all(head.as_bytes());
                                let _ = stream.write_all(&raw);
                                let _ = stream.flush();
                            }
                            Script::RawSse(raw) => {
                                let head = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                                     Content-Length: {}\r\nConnection: close\r\n\r\n",
                                    raw.len()
                                );
                                let _ = stream.write_all(head.as_bytes());
                                let _ = stream.write_all(&raw);
                                let _ = stream.flush();
                            }
                            Script::Drop => {}
                        }
                    }
                    let _ = stream.shutdown(Shutdown::Both);
                }
            })
            .expect("spawn script receiver");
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
        self.arrivals.load(SeqCst)
    }
}

impl Drop for ScriptReceiver {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn drain_http(stream: &mut TcpStream) -> bool {
    let Ok(cloned) = stream.try_clone() else {
        return false;
    };
    let mut r = BufReader::new(cloned);
    let mut line = String::new();
    if r.read_line(&mut line).unwrap_or(0) == 0 {
        return false;
    }
    let (mut length, mut chunked, mut head) = (0usize, false, line.len());
    loop {
        line.clear();
        let Ok(n) = r.read_line(&mut line) else {
            return false;
        };
        head += n;
        if n == 0 || head > 64 * 1024 {
            return false;
        }
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        let Some((k, v)) = trimmed.split_once(':') else {
            return false;
        };
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => {
                length = match v.trim().parse::<usize>() {
                    Ok(n) => n,
                    Err(_) => return false,
                };
            }
            "transfer-encoding" => chunked = v.trim().eq_ignore_ascii_case("chunked"),
            _ => {}
        }
    }
    if chunked {
        loop {
            let mut sz = String::new();
            if r.read_line(&mut sz).unwrap_or(0) == 0 {
                return false;
            }
            let hex = sz.trim().split(';').next().unwrap_or("");
            let Ok(n) = usize::from_str_radix(hex, 16) else {
                return false;
            };
            if n == 0 {
                let mut crlf = [0u8; 2];
                let _ = r.read_exact(&mut crlf);
                return true;
            }
            let mut buf = vec![0u8; n.min(1024 * 1024) + 2];
            if r.read_exact(&mut buf).is_err() {
                return false;
            }
        }
    } else if length > 0 {
        let mut buf = Vec::new();
        let _ = (&mut r)
            .take(length.min(8 * 1024 * 1024) as u64)
            .read_to_end(&mut buf);
    }
    true
}

// --------------------------------------------------- mock attempt adapter

struct MockAdapter {
    support: Option<bool>,
    reply: Mutex<Option<VerificationReply>>,
    calls: AtomicUsize,
    recorded: Mutex<Vec<(Probe, String)>>,
}

impl MockAdapter {
    fn new(support: Option<bool>, reply: VerificationReply) -> Self {
        Self {
            support,
            reply: Mutex::new(Some(reply)),
            calls: AtomicUsize::new(0),
            recorded: Mutex::new(Vec::new()),
        }
    }

    fn call_count(&self) -> usize {
        self.calls.load(SeqCst)
    }

    fn seen(&self) -> Vec<(Probe, String)> {
        self.recorded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl AttemptAdapter for MockAdapter {
    fn supported(&self, _op: Probe) -> Option<bool> {
        self.support
    }

    fn check(&self, op: Probe, attempt: &str) -> VerificationReply {
        self.calls.fetch_add(1, SeqCst);
        self.recorded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((op, attempt.to_owned()));
        self.reply
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .unwrap_or(VerificationReply::Failed)
    }
}

struct RaceGate {
    state: Mutex<(usize, bool, bool)>,
    cv: Condvar,
    order: Order,
}

impl RaceGate {
    fn new(order: Order) -> Self {
        Self {
            state: Mutex::new((0, false, false)),
            cv: Condvar::new(),
            order,
        }
    }

    fn enter_and_wait(&self, is_left: bool) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.0 += 1;
        self.cv.notify_all();
        let deadline = Instant::now() + Duration::from_secs(10);
        while st.0 < 2 && !st.2 {
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                st.2 = true;
                self.cv.notify_all();
                panic!("RaceGate timed out waiting for peer inside adapter.check");
            }
            let (next, res) = self
                .cv
                .wait_timeout(st, rem)
                .unwrap_or_else(PoisonError::into_inner);
            st = next;
            if res.timed_out() && st.0 < 2 && !st.2 {
                st.2 = true;
                self.cv.notify_all();
                panic!("RaceGate timed out waiting for peer inside adapter.check");
            }
        }
        if st.2 {
            panic!("RaceGate aborted by peer");
        }
        let is_first = (self.order == Order::LeftFirst) == is_left;
        if !is_first {
            while !st.1 && !st.2 {
                let rem = deadline.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    st.2 = true;
                    self.cv.notify_all();
                    panic!("RaceGate timed out waiting for winner commit");
                }
                let (next, res) = self
                    .cv
                    .wait_timeout(st, rem)
                    .unwrap_or_else(PoisonError::into_inner);
                st = next;
                if res.timed_out() && !st.1 && !st.2 {
                    st.2 = true;
                    self.cv.notify_all();
                    panic!("RaceGate timed out waiting for winner commit");
                }
            }
            if st.2 {
                panic!("RaceGate aborted by peer");
            }
        }
    }

    fn release_second(&self, is_left: bool) {
        let is_first = (self.order == Order::LeftFirst) == is_left;
        if is_first {
            let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            st.1 = true;
            self.cv.notify_all();
        }
    }

    fn abort(&self) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.2 = true;
        self.cv.notify_all();
    }
}

struct RaceGuard<'a> {
    gate: &'a RaceGate,
    is_left: bool,
    completed: bool,
}

impl Drop for RaceGuard<'_> {
    fn drop(&mut self) {
        if self.completed {
            self.gate.release_second(self.is_left);
        } else {
            self.gate.abort();
        }
    }
}

struct RaceAdapter<'a> {
    gate: &'a RaceGate,
    is_left: bool,
    reply: Mutex<Option<VerificationReply>>,
    calls: AtomicUsize,
}

impl<'a> RaceAdapter<'a> {
    fn new(gate: &'a RaceGate, is_left: bool, reply: VerificationReply) -> Self {
        Self {
            gate,
            is_left,
            reply: Mutex::new(Some(reply)),
            calls: AtomicUsize::new(0),
        }
    }

    fn call_count(&self) -> usize {
        self.calls.load(SeqCst)
    }
}

impl AttemptAdapter for RaceAdapter<'_> {
    fn supported(&self, _op: Probe) -> Option<bool> {
        Some(true)
    }

    fn check(&self, _op: Probe, _attempt: &str) -> VerificationReply {
        self.calls.fetch_add(1, SeqCst);
        self.gate.enter_and_wait(self.is_left);
        self.reply
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .unwrap_or(VerificationReply::Failed)
    }
}

fn alt_sse(output: &str, remote_id: &str) -> Vec<u8> {
    let chunk = |delta: Value, finish: Value| {
        json!({
            "id": remote_id,
            "object": "chat.completion.chunk",
            "created": 1_900_000_000u64,
            "model": MODEL,
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
        })
    };
    let usage = json!({
        "id": remote_id,
        "object": "chat.completion.chunk",
        "created": 1_900_000_000u64,
        "model": MODEL,
        "choices": [],
        "usage": {
            "prompt_tokens": 10,
            "completion_tokens": 3,
            "total_tokens": 13,
            "prompt_cache_hit_tokens": 0,
            "prompt_cache_miss_tokens": 10,
            "prompt_tokens_details": { "cached_tokens": 0 },
        },
    });
    let frames = [
        chunk(json!({ "role": "assistant", "content": "" }), Value::Null),
        chunk(json!({ "content": output }), Value::Null),
        chunk(json!({}), json!("stop")),
        usage,
    ];
    let mut out = Vec::new();
    for frame in frames {
        out.extend_from_slice(b"data: ");
        out.extend_from_slice(&serde_json::to_vec(&frame).expect("frame"));
        out.extend_from_slice(b"\n\n");
    }
    out.extend_from_slice(b"data: [DONE]\n\n");
    out
}

fn incomplete_sse() -> Vec<u8> {
    let raw = sse();
    let suffix = b"data: [DONE]\n\n";
    raw.strip_suffix(suffix).unwrap_or(&raw).to_vec()
}

fn partial_mid_text_sse() -> Vec<u8> {
    let chunk = json!({
        "id": "chatcmpl-partial-1",
        "object": "chat.completion.chunk",
        "created": 1_900_000_000u64,
        "model": MODEL,
        "choices": [{
            "index": 0,
            "delta": { "content": "partial" },
            "finish_reason": Value::Null
        }],
    });
    let mut out = Vec::from(b"data: ".as_slice());
    out.extend_from_slice(&serde_json::to_vec(&chunk).expect("chunk"));
    out.extend_from_slice(b"\n\n");
    out
}

fn rate_limit_body(accepted: Option<bool>) -> Value {
    let mut err = json!({ "type": "rate_limit_exceeded", "message": "busy" });
    if let Some(a) = accepted {
        err["accepted"] = json!(a);
    }
    json!({ "error": err })
}

fn uncertain_slot(
    att: &Attempt,
    dir: &Path,
    clock: &TestClock,
    fx: &Fixture,
) -> (Queue, CallStatus, String) {
    let q = ok(att, "open", open_clocked(dir, clock));
    let p = fx.creds.p.as_str();
    ok(att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
    let (attempt, tx) = dispatch(att, &q, fx, KB, &fx.plan);
    let snap = ok(att, "finish_drop", q.finish_call(p, KF, tx));
    expect(
        att,
        "uncertain",
        Some(&snap),
        Some((CallState::Uncertain, 1, 1)),
    );
    let st = ok(att, "status", q.call_status(p, &snap.slot));
    (q, st, attempt)
}

// ----------------------------------------- E5: rejections, backoff, limits

case!(
    wp05_4a_transient_429_backoff_retry_and_exhaustion_c_normal_wp05,
    "E5 a14 c22 d02",
    |att| {
        let clock = TestClock::new(T0);
        let r = ScriptReceiver::start(vec![
            Script::HttpJson(429, rate_limit_body(Some(false))),
            Script::SseComplete,
        ]);
        let (dir, fx) = domain(&att, "d", r.port(), r.port());
        let p = fx.creds.p.as_str();
        let q = ok(&att, "open", open_clocked(&dir, &clock));

        stage("first_transient");
        let prep = ok(&att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
        let (a1, tx1) = dispatch(&att, &q, &fx, KB, &fx.plan);
        let s1 = ok(&att, "finish_429", q.finish_call(p, KF, tx1));
        expect(
            &att,
            "back_to_prepared",
            Some(&s1),
            Some((CallState::Prepared, 1, 1)),
        );
        let st1 = ok(&att, "status_after_429", q.call_status(p, &prep.slot));
        check(
            &att,
            "retry_at_set",
            eq(
                "retry_at_ms",
                st1.retry_at_ms,
                Some(T0 + fx.plan.backoff_ms),
            ),
        );
        check(
            &att,
            "current_attempt_cleared",
            eq("current_attempt", st1.snapshot.current_attempt, None),
        );

        stage("too_early");
        clock.set(T0 + fx.plan.backoff_ms - 1);
        check(
            &att,
            "retry_before_backoff_refused",
            eq(
                "begin_send before backoff",
                q.begin_send(p, "begin-early", fx.plan.clone(), CRED.into())
                    .err(),
                Some(Error::Conflict),
            ),
        );
        check(&att, "arrivals_still_one", eq("arrivals", r.count(), 1));

        stage("retry_at_backoff");
        clock.set(T0 + fx.plan.backoff_ms);
        let (a2, tx2) = dispatch(&att, &q, &fx, "begin-2", &fx.plan);
        check(&att, "new_attempt_id", eq("a2 != a1", a2 != a1, true));
        let done = ok(&att, "finish_2", q.finish_call(p, "finish-2", tx2));
        expect(
            &att,
            "saved_on_retry",
            Some(&done),
            Some((CallState::Saved, 2, 2)),
        );
        saved(&att, &q, &fx, &done, &a2);
        check(&att, "arrivals_two", eq("arrivals", r.count(), 2));
        check(&att, "close", eq("close", close(q), Ok(())));

        stage("exhausted_when_retry_limit_zero");
        let r_ex = ScriptReceiver::start(vec![Script::HttpJson(429, rate_limit_body(Some(false)))]);
        let (dir_ex, mut fx_ex) = domain(&att, "ex", r_ex.port(), r_ex.port());
        let p_ex = fx_ex.creds.p.as_str();
        fx_ex.plan.retry_limit = 0;
        let q_ex = ok(&att, "open_ex", open_clocked(&dir_ex, &clock));
        ok(
            &att,
            "prepare_ex",
            q_ex.prepare_call(p_ex, KP, fx_ex.plan.clone()),
        );
        let (_, tx_ex) = dispatch(&att, &q_ex, &fx_ex, KB, &fx_ex.plan);
        let s_ex = ok(&att, "finish_ex", q_ex.finish_call(p_ex, KF, tx_ex));
        let st_ex = ok(&att, "status_ex", q_ex.call_status(p_ex, &s_ex.slot));
        check(
            &att,
            "exhausted_disposition",
            eq(
                "state, disposition",
                (st_ex.snapshot.state, st_ex.disposition),
                (CallState::Closed, Some(Disposition::Exhausted)),
            ),
        );
        check(&att, "close_ex", eq("close", close(q_ex), Ok(())));

        stage("transient_past_deadline");
        clock.set(T0);
        let r_dl = ScriptReceiver::start(vec![Script::HttpJson(429, rate_limit_body(Some(false)))]);
        let (dir_dl, mut fx_dl) = domain(&att, "dl", r_dl.port(), r_dl.port());
        let p_dl = fx_dl.creds.p.as_str();
        fx_dl.plan.backoff_ms = fx_dl.plan.timeout_ms;
        let q_dl = ok(&att, "open_dl", open_clocked(&dir_dl, &clock));
        ok(
            &att,
            "prepare_dl",
            q_dl.prepare_call(p_dl, KP, fx_dl.plan.clone()),
        );
        let (_, tx_dl) = dispatch(&att, &q_dl, &fx_dl, KB, &fx_dl.plan);
        let s_dl = ok(&att, "finish_dl", q_dl.finish_call(p_dl, KF, tx_dl));
        let st_dl = ok(&att, "status_dl", q_dl.call_status(p_dl, &s_dl.slot));
        check(
            &att,
            "expired_after_backoff_past_deadline",
            eq(
                "state, disposition",
                (st_dl.snapshot.state, st_dl.disposition),
                (CallState::Closed, Some(Disposition::Expired)),
            ),
        );
        check(&att, "close_dl", eq("close", close(q_dl), Ok(())));
    }
);

case!(
    wp05_4a_rejection_classification_matrix_c_normal_wp05,
    "E5 a14 d03 d05",
    |att| {
        let cases: [(&'static str, Script, CallState, Option<Disposition>); 9] = [
            (
                "429_missing_accepted",
                Script::HttpJson(429, rate_limit_body(None)),
                CallState::Uncertain,
                None,
            ),
            (
                "429_accepted_true",
                Script::HttpJson(429, rate_limit_body(Some(true))),
                CallState::Uncertain,
                None,
            ),
            (
                "503_upstream",
                Script::HttpJson(503, json!({ "error": { "message": "down" } })),
                CallState::Uncertain,
                None,
            ),
            (
                "401_auth",
                Script::HttpJson(401, json!({ "error": { "message": "bad key" } })),
                CallState::Closed,
                Some(Disposition::Authentication),
            ),
            (
                "403_forbidden",
                Script::HttpJson(403, json!({ "error": { "message": "forbidden" } })),
                CallState::Closed,
                Some(Disposition::Authentication),
            ),
            (
                "400_refused",
                Script::HttpJson(400, json!({ "error": { "message": "bad req" } })),
                CallState::Closed,
                Some(Disposition::Refused),
            ),
            (
                "422_refused",
                Script::HttpJson(422, json!({ "error": { "message": "unprocessable" } })),
                CallState::Closed,
                Some(Disposition::Refused),
            ),
            (
                "413_capacity",
                Script::HttpJson(413, json!({ "error": { "message": "too large" } })),
                CallState::Closed,
                Some(Disposition::Capacity),
            ),
            (
                "400_context_length_capacity",
                Script::HttpJson(
                    400,
                    json!({ "error": { "code": "context_length_exceeded", "message": "long" } }),
                ),
                CallState::Closed,
                Some(Disposition::Capacity),
            ),
        ];
        for (name, script, want_state, want_disp) in cases {
            stage(name);
            let clock = TestClock::new(T0);
            let r = ScriptReceiver::start(vec![script]);
            let (dir, fx) = domain(&att, name, r.port(), r.port());
            let p = fx.creds.p.as_str();
            let q = ok(&att, "open", open_clocked(&dir, &clock));
            ok(&att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
            let (_, tx) = dispatch(&att, &q, &fx, KB, &fx.plan);
            let snap = ok(&att, "finish", q.finish_call(p, KF, tx));
            let st = ok(&att, "status", q.call_status(p, &snap.slot));
            check(
                &att,
                &format!("{name}_outcome"),
                eq(
                    "state, disposition, arrivals",
                    (st.snapshot.state, st.disposition, r.count()),
                    (want_state, want_disp, 1),
                ),
            );
            check(
                &att,
                &format!("{name}_no_resend"),
                eq(
                    "begin_send refused",
                    q.begin_send(p, "begin-retry", fx.plan.clone(), CRED.into())
                        .is_err(),
                    true,
                ),
            );
            check(&att, "close", eq("close", close(q), Ok(())));
        }
    }
);

case!(
    wp05_4a_capacity_replan_shrinks_and_revocation_blocks_retry_c_normal_wp05,
    "E5 E3 a14 b31",
    |att| {
        let clock = TestClock::new(T0);
        let r = ScriptReceiver::start(vec![
            Script::HttpJson(413, json!({ "error": { "message": "too large" } })),
            Script::SseComplete,
        ]);
        let (dir, fx) = domain(&att, "cap", r.port(), r.port());
        let p = fx.creds.p.as_str();
        let q = ok(&att, "open", open_clocked(&dir, &clock));
        ok(&att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
        let (_, tx) = dispatch(&att, &q, &fx, KB, &fx.plan);
        let closed = ok(&att, "finish_413", q.finish_call(p, KF, tx));

        stage("same_wire_replan_rejected");
        let mut same = fx.plan.clone();
        same.context_rev += 1;
        check(
            &att,
            "capacity_same_wire_refused",
            eq(
                "replan same wire",
                q.replan_call(p, "replan-same", &closed, same).err(),
                Some(Error::Conflict),
            ),
        );

        stage("shrunk_replan_succeeds");
        let mut shrunk = fx.plan.clone();
        shrunk.history.truncate(2);
        shrunk.context_rev += 1;
        let gen1 = ok(
            &att,
            "replan_shrunk",
            q.replan_call(p, "replan-shrunk", &closed, shrunk.clone()),
        );
        check(&att, "gen1", eq("generation", gen1.slot.generation, 1));
        let (a2, tx2) = dispatch(&att, &q, &fx, "begin-shrunk", &shrunk);
        let done = ok(
            &att,
            "finish_shrunk",
            q.finish_call(p, "finish-shrunk", tx2),
        );
        expect(
            &att,
            "cap_saved",
            Some(&done),
            Some((CallState::Saved, 2, 2)),
        );
        saved(&att, &q, &fx, &done, &a2);
        check(&att, "cap_arrivals", eq("arrivals", r.count(), 2));
        check(&att, "close_cap", eq("close", close(q), Ok(())));

        stage("revocation_blocks_transient_retry");
        let r_rev = ScriptReceiver::start(vec![
            Script::HttpJson(429, rate_limit_body(Some(false))),
            Script::SseComplete,
        ]);
        let (dir_rev, fx_rev) = domain(&att, "rev", r_rev.port(), r_rev.port());
        let p_rev = fx_rev.creds.p.as_str();
        let q_rev = ok(&att, "open_rev", open_clocked(&dir_rev, &clock));
        ok(
            &att,
            "prepare_rev",
            q_rev.prepare_call(p_rev, KP, fx_rev.plan.clone()),
        );
        let (_, tx_rev) = dispatch(&att, &q_rev, &fx_rev, KB, &fx_rev.plan);
        ok(&att, "finish_rev", q_rev.finish_call(p_rev, KF, tx_rev));
        check(&att, "close_for_revoke", eq("close", close(q_rev), Ok(())));
        set_read(
            &att,
            &dir_rev,
            &fx_rev,
            &fx_rev.plan.input.receipt.source_id,
            false,
        );
        clock.set(T0 + fx_rev.plan.backoff_ms);
        let q_rev = ok(&att, "reopen_rev", open_clocked(&dir_rev, &clock));
        check(
            &att,
            "revoked_retry_refused",
            eq(
                "begin_send after revoke",
                q_rev
                    .begin_send(
                        p_rev,
                        "begin-after-revoke",
                        fx_rev.plan.clone(),
                        CRED.into(),
                    )
                    .err(),
                Some(Error::Denied),
            ),
        );
        check(
            &att,
            "revoked_no_extra_arrival",
            eq("arrivals", r_rev.count(), 1),
        );
        check(&att, "close_rev", eq("close", close(q_rev), Ok(())));
    }
);

// ------------------------------------ E4 / C3: uncertain, probe, abandon

case!(
    wp05_4a_uncertain_c3_unrelated_progress_and_control_c_normal_wp05,
    "E4 C3 a17 a18 a19 a38 c23",
    |att| {
        let clock = TestClock::new(T0);
        let r = ScriptReceiver::start(vec![Script::Drop]);
        let ru = Receiver::start(Reply::Complete);
        let (dir, fx) = domain(&att, "d", r.port(), ru.port());
        let p = fx.creds.p.as_str();
        let (q, st, _) = uncertain_slot(&att, &dir, &clock, &fx);

        stage("unrelated_u_in_same_domain");
        let (au, done_u) = full(&att, &q, &fx, &fx.plan_u, "u");
        expect(
            &att,
            "u_saved",
            Some(&done_u),
            Some((CallState::Saved, 1, 1)),
        );
        saved(&att, &q, &fx, &done_u, &au);
        check(
            &att,
            "u_arrivals",
            eq("U, A arrivals", (ru.count(), r.count()), (1, 1)),
        );

        stage("default_control_lookup_cancel_unsupported");
        let lu = ok(
            &att,
            "ctrl_lookup",
            q.control_call(p, "ctrl-lookup", &st, Control::Lookup),
        );
        check(
            &att,
            "lookup_unsupported",
            eq(
                "state, verification",
                (lu.snapshot.state, lu.verification),
                (CallState::Uncertain, Some(Verification::Unsupported)),
            ),
        );
        let cu = ok(
            &att,
            "ctrl_cancel",
            q.control_call(p, "ctrl-cancel", &lu, Control::Cancel),
        );
        check(
            &att,
            "cancel_unsupported",
            eq(
                "state, verification",
                (cu.snapshot.state, cu.verification),
                (CallState::Uncertain, Some(Verification::Unsupported)),
            ),
        );

        stage("abandon_requires_reason_and_ignores_late_stream");
        check(
            &att,
            "empty_abandon_invalid",
            eq(
                "empty abandon",
                q.control_call(p, "abandon-empty", &cu, Control::Abandon("  ".into()))
                    .err(),
                Some(Error::Invalid),
            ),
        );
        check(
            &att,
            "q_cannot_control",
            eq(
                "q abandon",
                q.control_call(&fx.creds.q, "abandon-q", &cu, Control::Abandon("no".into()))
                    .err(),
                Some(Error::Denied),
            ),
        );
        let ab = ok(
            &att,
            "abandon_ok",
            q.control_call(
                p,
                "abandon-ok",
                &cu,
                Control::Abandon("master decision".into()),
            ),
        );
        check(
            &att,
            "abandoned_state",
            eq(
                "state, disposition",
                (ab.snapshot.state, ab.disposition),
                (CallState::Closed, Some(Disposition::Abandoned)),
            ),
        );
        let attempt = ab.snapshot.current_attempt.clone().unwrap_or_default();
        let late = MockAdapter::new(
            Some(true),
            VerificationReply::Stream {
                attempt,
                raw: sse(),
            },
        );
        let after_late = ok(
            &att,
            "late_lookup",
            q.check_attempt(p, "late-lu", &ab, Probe::Lookup, &late),
        );
        check(
            &att,
            "late_keeps_abandoned",
            eq(
                "state, disposition, evidence grew",
                (
                    after_late.snapshot.state,
                    after_late.disposition,
                    after_late.evidence_count > ab.evidence_count,
                ),
                (CallState::Closed, Some(Disposition::Abandoned), true),
            ),
        );
        check(&att, "no_resend_total", eq("A arrivals", r.count(), 1));
        check(&att, "close", eq("close", close(q), Ok(())));
    }
);

case!(
    wp05_4a_check_attempt_matrix_and_replay_c_normal_wp05,
    "E4 E5 a18 a38 c23",
    |att| {
        let clock = TestClock::new(T0);

        stage("unsupported_and_unknown_never_call_adapter");
        for op in [Probe::Lookup, Probe::Cancel] {
            let op_name = if op == Probe::Lookup {
                "lookup"
            } else {
                "cancel"
            };
            for (name, support, want) in [
                ("unknown", None, Verification::Unknown),
                ("absent", Some(false), Verification::Unsupported),
            ] {
                let tag = format!("{op_name}_{name}");
                let r = ScriptReceiver::start(vec![Script::Drop]);
                let (dir, fx) = domain(&att, &tag, r.port(), r.port());
                let (q, st, attempt) = uncertain_slot(&att, &dir, &clock, &fx);
                let adapter = MockAdapter::new(
                    support,
                    VerificationReply::ConfirmedCancel {
                        attempt: attempt.clone(),
                    },
                );
                let out = ok(
                    &att,
                    "check",
                    q.check_attempt(&fx.creds.p, "probe-1", &st, op, &adapter),
                );
                check(
                    &att,
                    &format!("{tag}_result"),
                    eq(
                        "state, verification, adapter calls",
                        (out.snapshot.state, out.verification, adapter.call_count()),
                        (CallState::Uncertain, Some(want), 0),
                    ),
                );
                if op == Probe::Cancel {
                    let lookup = MockAdapter::new(Some(true), VerificationReply::Inconclusive);
                    let lu = ok(
                        &att,
                        "lookup_after_unavailable_cancel",
                        q.check_attempt(&fx.creds.p, "probe-lookup", &out, Probe::Lookup, &lookup),
                    );
                    check(
                        &att,
                        &format!("{tag}_independent_lookup"),
                        eq(
                            "state, verification, attempt, lookup calls",
                            (
                                lu.snapshot.state,
                                lu.verification,
                                lu.snapshot.current_attempt.as_deref(),
                                lookup.call_count(),
                            ),
                            (
                                CallState::Uncertain,
                                Some(Verification::Inconclusive),
                                Some(attempt.as_str()),
                                1,
                            ),
                        ),
                    );
                }
                check(&att, "close", eq("close", close(q), Ok(())));
            }
        }

        stage("supported_replies");
        for (name, op, mk_reply, want_state, want_ver, want_disp) in [
            (
                "failed",
                Probe::Lookup,
                (|_: &str| VerificationReply::Failed) as fn(&str) -> VerificationReply,
                CallState::Uncertain,
                Verification::Failed,
                None,
            ),
            (
                "cancel_failed",
                Probe::Cancel,
                |_| VerificationReply::Failed,
                CallState::Uncertain,
                Verification::Failed,
                None,
            ),
            (
                "inconclusive",
                Probe::Lookup,
                |_| VerificationReply::Inconclusive,
                CallState::Uncertain,
                Verification::Inconclusive,
                None,
            ),
            (
                "wrong_cancel_attempt",
                Probe::Cancel,
                |_| VerificationReply::ConfirmedCancel {
                    attempt: "wrong-attempt".into(),
                },
                CallState::Uncertain,
                Verification::Conflict,
                None,
            ),
            (
                "confirmed_cancel",
                Probe::Cancel,
                |a| VerificationReply::ConfirmedCancel {
                    attempt: a.to_owned(),
                },
                CallState::Closed,
                Verification::Confirmed,
                Some(Disposition::Cancelled),
            ),
            (
                "proven_not_accepted_429",
                Probe::Lookup,
                |a| VerificationReply::NotAccepted {
                    attempt: a.to_owned(),
                    status: 429,
                    body: serde_json::to_vec(&rate_limit_body(Some(false))).expect("body"),
                },
                CallState::Prepared,
                Verification::Confirmed,
                None,
            ),
            (
                "stream_incomplete",
                Probe::Lookup,
                |a| VerificationReply::Stream {
                    attempt: a.to_owned(),
                    raw: b"data: {\"choices\":[]}\n\n".to_vec(),
                },
                CallState::Uncertain,
                Verification::Inconclusive,
                None,
            ),
            (
                "stream_complete_saves_and_replays",
                Probe::Lookup,
                |a| VerificationReply::Stream {
                    attempt: a.to_owned(),
                    raw: sse(),
                },
                CallState::Saved,
                Verification::Confirmed,
                None,
            ),
        ] {
            let r = ScriptReceiver::start(vec![Script::Drop]);
            let (dir, fx) = domain(&att, name, r.port(), r.port());
            let (q, st, attempt) = uncertain_slot(&att, &dir, &clock, &fx);
            let adapter = MockAdapter::new(Some(true), mk_reply(&attempt));
            let key = "probe-op";
            let out = ok(
                &att,
                "check",
                q.check_attempt(&fx.creds.p, key, &st, op, &adapter),
            );
            check(
                &att,
                &format!("{name}_outcome"),
                eq(
                    "state, verification, disposition, calls",
                    (
                        out.snapshot.state,
                        out.verification,
                        out.disposition,
                        adapter.call_count(),
                    ),
                    (want_state, Some(want_ver), want_disp, 1),
                ),
            );
            let replay = ok(
                &att,
                "replay",
                q.check_attempt(&fx.creds.p, key, &st, op, &adapter),
            );
            check(
                &att,
                &format!("{name}_replay_no_second_probe"),
                eq(
                    "replay, calls",
                    (replay.clone(), adapter.call_count()),
                    (out, 1),
                ),
            );
            if name == "cancel_failed" {
                let lookup = MockAdapter::new(
                    Some(true),
                    VerificationReply::Stream {
                        attempt: attempt.clone(),
                        raw: sse(),
                    },
                );
                let lu = ok(
                    &att,
                    "lookup_after_cancel_failed",
                    q.check_attempt(
                        &fx.creds.p,
                        "probe-lookup-after-cancel-fail",
                        &replay,
                        Probe::Lookup,
                        &lookup,
                    ),
                );
                check(
                    &att,
                    "cancel_failed_allows_independent_lookup",
                    eq(
                        "state, verification, lookup calls",
                        (lu.snapshot.state, lu.verification, lookup.call_count()),
                        (CallState::Saved, Some(Verification::Confirmed), 1),
                    ),
                );
                saved(&att, &q, &fx, &lu.snapshot, &attempt);
            }
            check(&att, "close", eq("close", close(q), Ok(())));
        }

        stage("park_resume_and_timeout");
        let r = Receiver::start(Reply::Complete);
        let (dir, fx) = domain(&att, "park", r.port(), r.port());
        let p = fx.creds.p.as_str();
        let q = ok(&att, "open_park", open_clocked(&dir, &clock));
        let prep = ok(&att, "prep_park", q.prepare_call(p, KP, fx.plan.clone()));
        let st = ok(&att, "st_park", q.call_status(p, &prep.slot));
        let parked = ok(
            &att,
            "park_on",
            q.control_call(p, "park-on", &st, Control::Park),
        );
        check(&att, "parked_flag", eq("parked", parked.parked, true));
        check(
            &att,
            "parked_blocks_send",
            eq(
                "begin_send while parked",
                q.begin_send(p, KB, fx.plan.clone(), CRED.into()).err(),
                Some(Error::Conflict),
            ),
        );
        check(&att, "parked_zero_arrivals", eq("arrivals", r.count(), 0));
        let resumed = ok(
            &att,
            "park_off",
            q.control_call(p, "park-off", &parked, Control::Resume),
        );
        check(&att, "resumed_flag", eq("parked", resumed.parked, false));
        let permit = ok(
            &att,
            "begin_resumed",
            q.begin_send(p, KB, fx.plan.clone(), CRED.into()),
        );
        let sending = ok(&att, "st_sending", q.call_status(p, &prep.slot));
        let timed = ok(
            &att,
            "ctrl_timeout",
            q.control_call(p, "ctrl-timeout", &sending, Control::Timeout),
        );
        check(
            &att,
            "timeout_to_uncertain",
            eq("state", timed.snapshot.state, CallState::Uncertain),
        );
        drop(permit);
        check(&att, "timeout_zero_arrivals", eq("arrivals", r.count(), 0));
        check(&att, "close_park", eq("close", close(q), Ok(())));
    }
);

// ----------------------------- E6 / C6: deadline, valid_until, renew_call

case!(
    wp05_4a_deadline_valid_until_boundaries_c_normal_wp05,
    "E6 a04 a05",
    |att| {
        for (name, delta, expect_send) in [
            ("dl_minus_1", -1i64, true),
            ("dl_equal", 0, false),
            ("dl_plus_1", 1, false),
        ] {
            stage(name);
            let clock = TestClock::new(T0);
            let r = Receiver::start(Reply::Complete);
            let (dir, fx) = domain(&att, name, r.port(), r.port());
            let p = fx.creds.p.as_str();
            let q = ok(&att, "open", open_clocked(&dir, &clock));
            let prep = ok(&att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
            clock.set((prep.deadline_ms as i64 + delta) as u64);
            let res = q.begin_send(p, KB, fx.plan.clone(), CRED.into());
            check(
                &att,
                &format!("{name}_begin"),
                eq("begin ok", res.is_ok(), expect_send),
            );
            if let Ok(permit) = res {
                let done = ok(&att, "finish", q.finish_call(p, KF, permit.send()));
                expect(
                    &att,
                    &format!("{name}_saved"),
                    Some(&done),
                    Some((CallState::Saved, 1, 1)),
                );
                check(
                    &att,
                    &format!("{name}_arrivals"),
                    eq("arrivals", r.count(), 1),
                );
            } else {
                let st = ok(&att, "status", q.call_status(p, &prep.slot));
                check(
                    &att,
                    &format!("{name}_expired_unsent"),
                    eq(
                        "state, disposition, arrivals",
                        (st.snapshot.state, st.disposition, r.count()),
                        (CallState::Closed, Some(Disposition::ExpiredUnsent), 0),
                    ),
                );
            }
            check(&att, "close", eq("close", close(q), Ok(())));
        }

        for (name, delta, expect_ok) in [
            ("vu_minus_1", -1i64, true),
            ("vu_equal", 0, false),
            ("vu_plus_1", 1, false),
        ] {
            stage(name);
            let clock = TestClock::new(T0);
            let r = Receiver::start(Reply::Complete);
            let (dir, mut fx) = domain(&att, name, r.port(), r.port());
            fx.plan.limits.valid_until_ms = T0 + 500;
            let q = ok(&att, "open", open_clocked(&dir, &clock));
            clock.set((fx.plan.limits.valid_until_ms as i64 + delta) as u64);
            let res = q.prepare_call(&fx.creds.p, KP, fx.plan.clone());
            check(
                &att,
                &format!("{name}_prepare"),
                eq("prepare ok", res.is_ok(), expect_ok),
            );
            check(
                &att,
                &format!("{name}_arrivals"),
                eq("arrivals", r.count(), 0),
            );
            check(&att, "close", eq("close", close(q), Ok(())));
        }
    }
);

case!(
    wp05_4a_renew_call_c6_zero_intent_replay_and_no_second_successor_c_normal_wp05,
    "E6 C6 a25 a26 a27 a28 a29 a30 d01",
    |att| {
        let clock = TestClock::new(T0);
        let r = Receiver::start(Reply::Complete);
        let (dir, fx) = domain(&att, "renew", r.port(), r.port());
        let p = fx.creds.p.as_str();
        let q = ok(&att, "open", open_clocked(&dir, &clock));
        let prep = ok(&att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
        clock.set(prep.deadline_ms);
        let still_prepared = ok(&att, "status_before_expire", q.call_status(p, &prep.slot));
        check(
            &att,
            "read_only_status_does_not_expire",
            eq(
                "state, disposition",
                (still_prepared.snapshot.state, still_prepared.disposition),
                (CallState::Prepared, None),
            ),
        );
        check(
            &att,
            "begin_send_at_deadline_refused",
            eq(
                "begin_send at deadline refused",
                q.begin_send(p, KB, fx.plan.clone(), CRED.into()).is_err(),
                true,
            ),
        );
        let expired = ok(&att, "status_expired", q.call_status(p, &prep.slot));
        check(
            &att,
            "expired_unsent",
            eq(
                "state, disposition, attempts, debits",
                (
                    expired.snapshot.state,
                    expired.disposition,
                    expired.snapshot.attempts,
                    expired.snapshot.debits,
                ),
                (CallState::Closed, Some(Disposition::ExpiredUnsent), 0, 0),
            ),
        );

        stage("invalid_renew_inputs");
        check(
            &att,
            "empty_basis_rejected",
            eq(
                "empty basis",
                q.renew_call(p, "rn-bad", &expired, " ", fx.plan.clone())
                    .err(),
                Some(Error::Invalid),
            ),
        );
        check(
            &att,
            "q_cannot_renew",
            eq(
                "q renew",
                q.renew_call(&fx.creds.q, "rn-q", &expired, "master ok", fx.plan.clone())
                    .err(),
                Some(Error::Denied),
            ),
        );

        stage("valid_renew_and_replay");
        let gen1 = ok(
            &att,
            "renew_ok",
            q.renew_call(
                p,
                "rn-1",
                &expired,
                "master authorized retry",
                fx.plan.clone(),
            ),
        );
        check(
            &att,
            "gen1_slot_and_fresh_deadline",
            eq(
                "generation, state, attempts, debits, deadline",
                (
                    gen1.slot.generation,
                    gen1.state,
                    gen1.attempts,
                    gen1.debits,
                    gen1.deadline_ms > expired.snapshot.deadline_ms,
                ),
                (1, CallState::Prepared, 0, 0, true),
            ),
        );
        let second = q.renew_call(
            p,
            "rn-2",
            &expired,
            "master authorized retry",
            fx.plan.clone(),
        );
        check(
            &att,
            "second_successor_refused",
            eq("second successor", second.err(), Some(Error::Conflict)),
        );
        let replay = ok(
            &att,
            "renew_replay",
            q.renew_call(
                p,
                "rn-1",
                &expired,
                "master authorized retry",
                fx.plan.clone(),
            ),
        );
        check(&att, "replay_exact_snapshot", eq("replay", &replay, &gen1));
        let bad_basis = q.renew_call(p, "rn-1", &expired, "different basis", fx.plan.clone());
        check(
            &att,
            "replay_different_basis_conflict",
            eq("diff basis", bad_basis.err(), Some(Error::Conflict)),
        );

        stage("send_successor_and_replay_after_send");
        let (a1, tx1) = dispatch(&att, &q, &fx, "rn-begin", &fx.plan);
        let saved1 = ok(&att, "rn_finish", q.finish_call(p, "rn-finish", tx1));
        expect(
            &att,
            "gen1_saved",
            Some(&saved1),
            Some((CallState::Saved, 1, 1)),
        );
        saved(&att, &q, &fx, &saved1, &a1);
        check(&att, "rn_arrivals_once", eq("arrivals", r.count(), 1));
        let replay_after = ok(
            &att,
            "renew_replay_after_send",
            q.renew_call(
                p,
                "rn-1",
                &expired,
                "master authorized retry",
                fx.plan.clone(),
            ),
        );
        check(
            &att,
            "replay_after_send_returns_original_prepared",
            eq("replay after send", replay_after, gen1),
        );
        check(&att, "close", eq("close", close(q), Ok(())));

        stage("cannot_renew_after_sent_intent");
        let r2 = ScriptReceiver::start(vec![Script::Drop]);
        let (dir2, fx2) = domain(&att, "renew-sent", r2.port(), r2.port());
        let p2 = fx2.creds.p.as_str();
        let q2 = ok(&att, "open2", open_clocked(&dir2, &clock));
        ok(&att, "prep2", q2.prepare_call(p2, KP, fx2.plan.clone()));
        let (_, tx2) = dispatch(&att, &q2, &fx2, KB, &fx2.plan);
        let unc = ok(&att, "finish2", q2.finish_call(p2, KF, tx2));
        let st_unc = ok(&att, "st_unc", q2.call_status(p2, &unc.slot));
        check(
            &att,
            "renew_after_intent_conflict",
            eq(
                "renew on uncertain",
                q2.renew_call(p2, "rn-unc", &st_unc, "not allowed", fx2.plan.clone())
                    .err(),
                Some(Error::Conflict),
            ),
        );
        check(&att, "close2", eq("close", close(q2), Ok(())));

        stage("c6_413_replan_expires_inherits_intent_and_no_renew");
        clock.set(T0);
        let r3 = ScriptReceiver::start(vec![Script::HttpJson(
            413,
            json!({ "error": { "message": "too large" } }),
        )]);
        let (dir3, fx3) = domain(&att, "c6-413-exp", r3.port(), r3.port());
        let p3 = fx3.creds.p.as_str();
        let q3 = ok(&att, "open3", open_clocked(&dir3, &clock));
        let prep3 = ok(&att, "prep3", q3.prepare_call(p3, KP, fx3.plan.clone()));
        let (_, tx3) = dispatch(&att, &q3, &fx3, KB, &fx3.plan);
        let closed413 = ok(&att, "finish_413", q3.finish_call(p3, KF, tx3));
        check(
            &att,
            "c6_413_closed_one_debit",
            eq(
                "state, attempts, debits, remaining",
                (
                    closed413.state,
                    closed413.attempts,
                    closed413.debits,
                    closed413.remaining,
                ),
                (CallState::Closed, 1, 1, 1),
            ),
        );
        let mut shrunk = fx3.plan.clone();
        shrunk.history.truncate(2);
        shrunk.context_rev += 1;
        let gen1 = ok(
            &att,
            "c6_replan_shrunk",
            q3.replan_call(p3, "c6-replan-413", &closed413, shrunk.clone()),
        );
        check(
            &att,
            "c6_gen1_inherits_intent_and_deadline",
            eq(
                "gen, state, attempts, debits, remaining, deadline",
                (
                    gen1.slot.generation,
                    gen1.state,
                    gen1.attempts,
                    gen1.debits,
                    gen1.remaining,
                    gen1.deadline_ms,
                ),
                (1, CallState::Prepared, 1, 1, 1, prep3.deadline_ms),
            ),
        );
        clock.set(gen1.deadline_ms);
        check(
            &att,
            "c6_gen1_expired_send_refused",
            eq(
                "begin_send past deadline",
                q3.begin_send(p3, "c6-exp-send", shrunk.clone(), CRED.into())
                    .is_err(),
                true,
            ),
        );
        let exp_gen1 = ok(&att, "c6_status_expired", q3.call_status(p3, &gen1.slot));
        check(
            &att,
            "c6_gen1_expired_not_unsent",
            eq(
                "state, disposition, attempts, debits, remaining",
                (
                    exp_gen1.snapshot.state,
                    exp_gen1.disposition,
                    exp_gen1.snapshot.attempts,
                    exp_gen1.snapshot.debits,
                    exp_gen1.snapshot.remaining,
                ),
                (CallState::Closed, Some(Disposition::Expired), 1, 1, 1),
            ),
        );
        check(
            &att,
            "c6_gen1_renew_refused",
            eq(
                "renew after inherited intent",
                q3.renew_call(p3, "c6-renew-413", &exp_gen1, BASIS, shrunk)
                    .err(),
                Some(Error::Conflict),
            ),
        );
        check(&att, "c6_arrivals_still_one", eq("arrivals", r3.count(), 1));
        check(&att, "close3", eq("close", close(q3), Ok(())));
    }
);

// ------------------------------------------- E12: metering a31–a35 & reopen

fn reading(attempt: &str, measure: Measure, unit: Unit, merge: Merge, value: Metric) -> Reading {
    Reading {
        attempt_id: attempt.to_owned(),
        measure,
        unit,
        merge,
        value,
    }
}

case!(
    wp05_4a_metering_a31_a35_and_cold_reopen_c_normal_wp05,
    "E12 a31 a32 a33 a34 a35 c01",
    |att| {
        let clock = TestClock::new(T0);
        let r = ScriptReceiver::start(vec![Script::Drop]);
        let (dir, fx) = domain(&att, "meter", r.port(), r.port());
        let p = fx.creds.p.as_str();
        let (q, _, attempt) = uncertain_slot(&att, &dir, &clock, &fx);
        let slot: CallSlot = fx.plan.slot();

        stage("delta_dedup_and_sum");
        ok(
            &att,
            "d1",
            q.record_usage(
                p,
                "m-d1",
                &slot,
                reading(
                    &attempt,
                    Measure::Input,
                    Unit::Tokens,
                    Merge::Delta("k1".into()),
                    Metric::Known(2),
                ),
            ),
        );
        ok(
            &att,
            "d1_dup",
            q.record_usage(
                p,
                "m-d1-dup",
                &slot,
                reading(
                    &attempt,
                    Measure::Input,
                    Unit::Tokens,
                    Merge::Delta("k1".into()),
                    Metric::Known(2),
                ),
            ),
        );
        let st = ok(
            &att,
            "d2",
            q.record_usage(
                p,
                "m-d2",
                &slot,
                reading(
                    &attempt,
                    Measure::Input,
                    Unit::Tokens,
                    Merge::Delta("k2".into()),
                    Metric::Known(3),
                ),
            ),
        );
        check(
            &att,
            "delta_sum_is_5",
            eq("input", st.usage.input, Metric::Known(5)),
        );

        stage("cumulative_versions_and_cost_unit");
        ok(
            &att,
            "cum1",
            q.record_usage(
                p,
                "m-c1",
                &slot,
                reading(
                    &attempt,
                    Measure::Output,
                    Unit::Tokens,
                    Merge::Cumulative(1),
                    Metric::Known(8),
                ),
            ),
        );
        ok(
            &att,
            "cum2",
            q.record_usage(
                p,
                "m-c2",
                &slot,
                reading(
                    &attempt,
                    Measure::Output,
                    Unit::Tokens,
                    Merge::Cumulative(2),
                    Metric::Known(11),
                ),
            ),
        );
        ok(
            &att,
            "wrong_unit_cost",
            q.record_usage(
                p,
                "m-cost-bad",
                &slot,
                reading(
                    &attempt,
                    Measure::Cost,
                    Unit::Tokens,
                    Merge::Final,
                    Metric::Known(99),
                ),
            ),
        );
        let st = ok(
            &att,
            "cost_ok",
            q.record_usage(
                p,
                "m-cost",
                &slot,
                reading(
                    &attempt,
                    Measure::Cost,
                    Unit::MicroUsd,
                    Merge::Final,
                    Metric::Known(42),
                ),
            ),
        );
        check(
            &att,
            "cumulative_and_cost",
            eq(
                "output, cost",
                (st.usage.output, st.cost),
                (Metric::Known(11), Metric::Known(42)),
            ),
        );

        stage("conflict_and_unknown_attempt");
        let st = ok(
            &att,
            "delta_conflict",
            q.record_usage(
                p,
                "m-dc",
                &slot,
                reading(
                    &attempt,
                    Measure::CacheRead,
                    Unit::Tokens,
                    Merge::Final,
                    Metric::Known(0),
                ),
            ),
        );
        check(
            &att,
            "known_zero",
            eq("cache_read 0", st.usage.cache_read, Metric::Known(0)),
        );
        let st = ok(
            &att,
            "zero_vs_512",
            q.record_usage(
                p,
                "m-512",
                &slot,
                reading(
                    &attempt,
                    Measure::CacheRead,
                    Unit::Tokens,
                    Merge::Final,
                    Metric::Known(512),
                ),
            ),
        );
        check(
            &att,
            "zero_vs_512_conflict",
            eq("cache_read", st.usage.cache_read, Metric::Conflict),
        );
        let st = ok(
            &att,
            "pending_reasoning",
            q.record_usage(
                p,
                "m-pend",
                &slot,
                reading(
                    &attempt,
                    Measure::Reasoning,
                    Unit::Tokens,
                    Merge::Unknown,
                    Metric::Pending,
                ),
            ),
        );
        check(
            &att,
            "pending_preserved",
            eq("reasoning", st.usage.reasoning, Metric::Pending),
        );
        check(
            &att,
            "unknown_attempt_refused",
            eq(
                "bad attempt",
                q.record_usage(
                    p,
                    "m-bad",
                    &slot,
                    reading(
                        "no-such-attempt",
                        Measure::Input,
                        Unit::Tokens,
                        Merge::Final,
                        Metric::Known(1),
                    ),
                )
                .err(),
                Some(Error::Conflict),
            ),
        );
        check(&att, "close", eq("close", close(q), Ok(())));

        stage("cold_reopen_preserves_usage_and_state");
        let q = ok(&att, "reopen", open_clocked(&dir, &clock));
        let after = ok(&att, "status_reopen", q.call_status(p, &slot));
        check(
            &att,
            "reopen_status_matches",
            eq("status after reopen", after, st),
        );
        check(
            &att,
            "reopen_no_extra_arrival",
            eq("arrivals", r.count(), 1),
        );
        check(&att, "reclose", eq("close", close(q), Ok(())));
    }
);

case!(
    wp05_4a_sending_reopen_becomes_uncertain_c_normal_wp05,
    "E1 E4 a13 c21",
    |att| {
        let clock = TestClock::new(T0);
        let r = Receiver::start(Reply::Complete);
        let (dir, fx) = domain(&att, "boot", r.port(), r.port());
        let p = fx.creds.p.as_str();
        let q = ok(&att, "open", open_clocked(&dir, &clock));
        ok(&att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
        let permit = ok(
            &att,
            "begin",
            q.begin_send(p, KB, fx.plan.clone(), CRED.into()),
        );
        let attempt = permit.attempt_id().to_owned();
        let snap_before: Snapshot =
            snapshot(&att, &q, &fx).unwrap_or_else(|| hard(&att, "snap", "missing"));
        check(
            &att,
            "before_sending",
            eq("state", snap_before.state, CallState::Sending),
        );
        // Drop the permit untransmitted and restart with a fresh boot id.
        drop(permit);
        check(&att, "close", eq("close", close(q), Ok(())));

        stage("reopen_new_boot");
        let q = ok(&att, "reopen", open_clocked(&dir, &clock));
        let st = ok(&att, "status_reopen", q.call_status(p, &fx.plan.slot()));
        check(
            &att,
            "reopen_transitions_to_uncertain",
            eq(
                "state, attempt, debits, arrivals",
                (
                    st.snapshot.state,
                    st.snapshot.current_attempt.as_deref(),
                    st.snapshot.debits,
                    r.count(),
                ),
                (CallState::Uncertain, Some(attempt.as_str()), 1, 0),
            ),
        );
        check(
            &att,
            "no_second_permit_after_reopen",
            eq(
                "begin_send refused",
                q.begin_send(p, "begin-after-boot", fx.plan.clone(), CRED.into())
                    .is_err(),
                true,
            ),
        );
        check(&att, "reclose", eq("close", close(q), Ok(())));
    }
);

// ---------------------------- WP05 4T: d01 renew, control SIGKILL, a21/29/30/36/37, d02/d03

const RENEW_BEFORE: &str = "call_renew_before_commit";
const RENEW_AFTER: &str = "call_renew_after_commit";
const CONTROL_BEFORE: &str = "call_control_before_commit";
const CONTROL_AFTER: &str = "call_control_after_commit";
const KR: &str = "wp05-renew-1";
const KR2: &str = "wp05-renew-2";
const KC: &str = "wp05-ctrl-abandon";
const BASIS: &str = "master authorized renewal basis";
const BASIS2: &str = "conflicting renewal basis";

#[derive(Serialize, Deserialize)]
struct RenewChild {
    fx: Fixture,
    expected: CallStatus,
    now_ms: u64,
    key: String,
    basis: String,
}

#[derive(Serialize, Deserialize)]
struct ControlChild {
    fx: Fixture,
    expected: CallStatus,
    now_ms: u64,
    key: String,
    reason: String,
}

fn clone_fixture(fx: &Fixture) -> Fixture {
    Fixture {
        creds: crate::Credentials {
            p: fx.creds.p.clone(),
            g: fx.creds.g.clone(),
            q: fx.creds.q.clone(),
        },
        plan: fx.plan.clone(),
        plan_u: fx.plan_u.clone(),
        texts: fx.texts.clone(),
    }
}

fn child_state_path(dir: &Path) -> std::path::PathBuf {
    dir.with_extension("wp05_child.json")
}

fn open_clocked_park(dir: &Path, now_ms: u64, park: Option<Park>) -> Result<Queue, Error> {
    let shared = Arc::new(AtomicU64::new(now_ms));
    let config = Config {
        hook: Some(Arc::new(move |point| match point {
            "writer_started" => {
                set_test_time(Some(shared.load(SeqCst)));
                if let Some(park) = &park {
                    let cb = Arc::clone(park);
                    probe::on_boundary(move |site, key| cb(site, key));
                }
            }
            "before_dispatch" => {
                set_test_time(Some(shared.load(SeqCst)));
            }
            _ => {}
        })),
        ..Config::default()
    };
    Queue::open(dir, config)
}

fn open_clocked_arm(dir: &Path, now_ms: u64, fault: &'static str) -> Result<Queue, Error> {
    let shared = Arc::new(AtomicU64::new(now_ms));
    let armed = Arc::new(Mutex::new(Some(fault)));
    let config = Config {
        hook: Some(Arc::new(move |point| match point {
            "writer_started" => {
                set_test_time(Some(shared.load(SeqCst)));
            }
            "before_dispatch" => {
                set_test_time(Some(shared.load(SeqCst)));
                if let Some(name) = armed.lock().unwrap_or_else(PoisonError::into_inner).take() {
                    probe::fail_next(name);
                }
            }
            _ => {}
        })),
        ..Config::default()
    };
    Queue::open(dir, config)
}

fn business_counters(s: &crate::Status) -> [u64; 5] {
    [s.event_head, s.events, s.receipts, s.sources, s.references]
}

/// Reconcile a renewal command against its predecessor slot. When found,
/// verify the returned slot is the exact successor (generation + 1).
fn reconcile_renew(
    att: &Attempt,
    dir: &Path,
    fx: &Fixture,
    key: &str,
    held: bool,
) -> Option<Snapshot> {
    let store = ok(att, "cold_store_open", Store::open(dir));
    let predecessor = fx.plan.slot();
    let before = ok(att, "cold_status", store.status());
    {
        let q = ok(att, "auth_q", store.authenticate(&fx.creds.q));
        check(
            att,
            "reconcile_denied_q",
            eq(
                "q reconciles p's renewal",
                q.reconcile_call(key, &predecessor).is_err(),
                true,
            ),
        );
    }
    let p = ok(att, "auth_p", store.authenticate(&fx.creds.p));
    if held {
        check(
            att,
            "held_new_write_blocked",
            eq(
                "new append while held",
                p.append("held-new-write", "new write", None).is_err(),
                true,
            ),
        );
    }
    let found = ok(att, "reconcile_call", p.reconcile_call(key, &predecessor));
    let after = ok(att, "cold_status_after", store.status());
    att.note(
        "reconcile_renew",
        json!({ "key": key, "found": found, "before": before, "after": after }),
    );
    check(
        att,
        "reconcile_no_business_write",
        eq(
            "business counters",
            business_counters(&after),
            business_counters(&before),
        ),
    );
    if let Some(s) = &found {
        check(
            att,
            "reconcile_renew_successor",
            eq(
                "predecessor -> successor",
                (
                    s.slot.role,
                    &s.slot.owner,
                    s.slot.ordinal,
                    s.slot.generation,
                ),
                (
                    predecessor.role,
                    &predecessor.owner,
                    predecessor.ordinal,
                    predecessor.generation + 1,
                ),
            ),
        );
    }
    found
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    LeftFirst,
    RightFirst,
}

impl Order {
    fn label(self) -> &'static str {
        match self {
            Self::LeftFirst => "left_first",
            Self::RightFirst => "right_first",
        }
    }
}

/// Deterministic two-party synchronization gate with zero sleeps: both threads
/// wait until the shared predecessor is ready, then proceed strictly in `order`.
struct TwoPartyGate {
    state: Mutex<(usize, bool, bool)>,
    cv: Condvar,
    order: Order,
}

impl TwoPartyGate {
    fn new(order: Order) -> Self {
        Self {
            state: Mutex::new((0, false, false)),
            cv: Condvar::new(),
            order,
        }
    }

    fn arrive(&self, is_left: bool) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.0 += 1;
        self.cv.notify_all();
        let deadline = Instant::now() + Duration::from_secs(10);
        while st.0 < 2 && !st.2 {
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                st.2 = true;
                self.cv.notify_all();
                panic!("TwoPartyGate timed out waiting for peer arrival");
            }
            let (next, res) = self
                .cv
                .wait_timeout(st, rem)
                .unwrap_or_else(PoisonError::into_inner);
            st = next;
            if res.timed_out() && st.0 < 2 && !st.2 {
                st.2 = true;
                self.cv.notify_all();
                panic!("TwoPartyGate timed out waiting for peer arrival");
            }
        }
        if st.2 {
            panic!("TwoPartyGate aborted by peer");
        }
        let is_first = (self.order == Order::LeftFirst) == is_left;
        if !is_first {
            while !st.1 && !st.2 {
                let rem = deadline.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    st.2 = true;
                    self.cv.notify_all();
                    panic!("TwoPartyGate timed out waiting for first party");
                }
                let (next, res) = self
                    .cv
                    .wait_timeout(st, rem)
                    .unwrap_or_else(PoisonError::into_inner);
                st = next;
                if res.timed_out() && !st.1 && !st.2 {
                    st.2 = true;
                    self.cv.notify_all();
                    panic!("TwoPartyGate timed out waiting for first party");
                }
            }
            if st.2 {
                panic!("TwoPartyGate aborted by peer");
            }
        }
    }

    fn finish(&self, is_left: bool) {
        let is_first = (self.order == Order::LeftFirst) == is_left;
        if is_first {
            let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            st.1 = true;
            self.cv.notify_all();
        }
    }

    fn abort(&self) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        st.2 = true;
        self.cv.notify_all();
    }
}

struct GateGuard<'a> {
    gate: &'a TwoPartyGate,
    is_left: bool,
    completed: bool,
}

impl Drop for GateGuard<'_> {
    fn drop(&mut self) {
        if self.completed {
            self.gate.finish(self.is_left);
        } else {
            self.gate.abort();
        }
    }
}

fn run_ordered<L, R, FL, FR>(order: Order, left: FL, right: FR) -> (L, R)
where
    L: Send,
    R: Send,
    FL: FnOnce() -> L + Send,
    FR: FnOnce() -> R + Send,
{
    let gate = TwoPartyGate::new(order);
    std::thread::scope(|s| {
        let h_left = s.spawn(|| {
            let mut guard = GateGuard {
                gate: &gate,
                is_left: true,
                completed: false,
            };
            gate.arrive(true);
            let out = left();
            guard.completed = true;
            out
        });
        let h_right = s.spawn(|| {
            let mut guard = GateGuard {
                gate: &gate,
                is_left: false,
                completed: false,
            };
            gate.arrive(false);
            let out = right();
            guard.completed = true;
            out
        });
        (
            h_left.join().expect("left thread"),
            h_right.join().expect("right thread"),
        )
    })
}

fn verify_d01_revoke_and_restore(
    att: &Attempt,
    dir: &Path,
    fx: &Fixture,
    expired: &CallStatus,
    gen1: &Snapshot,
    now_ms: u64,
    r: &Receiver,
) {
    let clock = TestClock::new(now_ms);
    let p = fx.creds.p.as_str();
    set_read(att, dir, fx, &fx.plan.input.receipt.source_id, false);
    let q = ok(att, "reopen_revoked", open_clocked(dir, &clock));
    check(
        att,
        "revoked_replay_denied",
        eq(
            "err",
            q.renew_call(p, KR, expired, BASIS, fx.plan.clone()).err(),
            Some(Error::Denied),
        ),
    );
    check(att, "arrivals_revoked_zero", eq("arrivals", r.count(), 0));
    check(att, "close_revoked", eq("close", close(q), Ok(())));

    let restored_grant_rev = set_read(att, dir, fx, &fx.plan.input.receipt.source_id, true);
    let q = ok(att, "reopen_restored", open_clocked(dir, &clock));
    let restored = ok(
        att,
        "restored_replay_original_key",
        q.renew_call(p, KR, expired, BASIS, fx.plan.clone()),
    );
    check(
        att,
        "restored_unique_key_and_deadline",
        eq(
            "slot, request_id, wire_digest, prepared_ms, deadline_ms",
            (
                &restored.slot,
                restored.request_id.as_str(),
                restored.wire_digest.as_str(),
                restored.prepared_ms,
                restored.deadline_ms,
            ),
            (
                &gen1.slot,
                gen1.request_id.as_str(),
                gen1.wire_digest.as_str(),
                gen1.prepared_ms,
                gen1.deadline_ms,
            ),
        ),
    );
    check(
        att,
        "restored_diff_key_old_grant_denied",
        eq(
            "err",
            q.renew_call(p, KR2, expired, BASIS, fx.plan.clone()).err(),
            Some(Error::Denied),
        ),
    );
    let mut refreshed_plan = fx.plan.clone();
    refreshed_plan.grant_rev = restored_grant_rev;
    check(
        att,
        "restored_diff_key_still_conflict",
        eq(
            "err",
            q.renew_call(p, KR2, expired, BASIS, refreshed_plan).err(),
            Some(Error::Conflict),
        ),
    );
    check(att, "arrivals_restored_zero", eq("arrivals", r.count(), 0));
    check(att, "close_restored", eq("close", close(q), Ok(())));
}

fn copy_dir(src: &Path, dst: &Path) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    fn copy_entries(src: &Path, dst: &Path) {
        for entry in std::fs::read_dir(src).expect("read src dir") {
            let entry = entry.expect("dir entry");
            let path = entry.path();
            let target = dst.join(entry.file_name());
            let ft = entry.file_type().expect("file type");
            if ft.is_dir() {
                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&target)
                    .expect("create copy subdir");
                let sub_meta = std::fs::symlink_metadata(&target).expect("stat copy subdir");
                assert!(
                    sub_meta.is_dir() && sub_meta.permissions().mode() & 0o077 == 0,
                    "copy_dir target must be a private directory: {}",
                    target.display()
                );
                copy_entries(&path, &target);
            } else if ft.is_file() {
                let _ = std::fs::copy(&path, &target).expect("copy file");
            } else {
                panic!(
                    "refusing to copy symlink or special file: {}",
                    path.display()
                );
            }
        }
    }

    let src_meta = std::fs::symlink_metadata(src).expect("stat src dir");
    assert!(
        src_meta.is_dir(),
        "copy_dir source is not a directory: {}",
        src.display()
    );
    match std::fs::symlink_metadata(dst) {
        Ok(meta) => {
            assert!(
                meta.is_dir() && meta.permissions().mode() & 0o077 == 0,
                "copy_dir destination must be an empty private directory: {}",
                dst.display()
            );
            assert!(
                std::fs::read_dir(dst)
                    .expect("read existing copy dir")
                    .next()
                    .is_none(),
                "refusing to overwrite non-empty directory: {}",
                dst.display()
            );
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(dst)
                .expect("create copy dir");
            let dst_meta = std::fs::symlink_metadata(dst).expect("stat copy dir");
            assert!(
                dst_meta.is_dir() && dst_meta.permissions().mode() & 0o077 == 0,
                "copy_dir target must be a private directory: {}",
                dst.display()
            );
        }
        Err(e) => panic!("stat copy dir {}: {e}", dst.display()),
    }
    copy_entries(src, dst);
}

fn prepare_expired_domain(
    att: &Attempt,
    label: &str,
    port: u16,
) -> (std::path::PathBuf, Fixture, CallStatus, u64) {
    let clock = TestClock::new(T0);
    let (dir, fx) = domain(att, label, port, port);
    let p = fx.creds.p.as_str();
    let q = ok(att, "open", open_clocked(&dir, &clock));
    let prep = ok(att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
    let expired_at = prep.deadline_ms;
    clock.set(expired_at);
    let _ = q.begin_send(p, KB, fx.plan.clone(), CRED.into());
    let expired = ok(att, "status_expired", q.call_status(p, &prep.slot));
    check(
        att,
        "setup_expired_unsent",
        eq(
            "state, disposition, attempts, debits",
            (
                expired.snapshot.state,
                expired.disposition,
                expired.snapshot.attempts,
                expired.snapshot.debits,
            ),
            (CallState::Closed, Some(Disposition::ExpiredUnsent), 0, 0),
        ),
    );
    check(att, "setup_close", eq("close", close(q), Ok(())));
    (dir, fx, expired, expired_at)
}

fn renew_child(ctx: ChildCtx) {
    let raw = std::fs::read(child_state_path(&ctx.dir)).expect("renew child state");
    let st: RenewChild = serde_json::from_slice(&raw).expect("renew child json");
    set_test_time(Some(st.now_ms));
    let ctx = Arc::new(ctx);
    let at = Arc::clone(&ctx);
    let want_key = st.key.clone();
    let park: Park = Arc::new(move |site: &'static str, k: &str| {
        if site == at.cut && k == want_key {
            at.hit_and_park(json!({ "site": site, "key": k }));
        }
    });
    let q = open_clocked_park(&ctx.dir, st.now_ms, Some(park)).expect("renew child open");
    let r = q.renew_call(
        &st.fx.creds.p,
        &st.key,
        &st.expected,
        &st.basis,
        st.fx.plan.clone(),
    );
    eprintln!("renew cut not reached; ok={}", r.is_ok());
}

fn control_child(ctx: ChildCtx) {
    let raw = std::fs::read(child_state_path(&ctx.dir)).expect("control child state");
    let st: ControlChild = serde_json::from_slice(&raw).expect("control child json");
    set_test_time(Some(st.now_ms));
    let ctx = Arc::new(ctx);
    let at = Arc::clone(&ctx);
    let want_key = st.key.clone();
    let park: Park = Arc::new(move |site: &'static str, k: &str| {
        if site == at.cut && k == want_key {
            at.hit_and_park(json!({ "site": site, "key": k }));
        }
    });
    let q = open_clocked_park(&ctx.dir, st.now_ms, Some(park)).expect("control child open");
    let r = q.control_call(
        &st.fx.creds.p,
        &st.key,
        &st.expected,
        Control::Abandon(st.reason),
    );
    eprintln!("control cut not reached; ok={}", r.is_ok());
}

#[test]
fn wp05_4a_d01_renew_before_commit_sigkill_c_normal_wp05() {
    const N: &str = "wp05_4a_d01_renew_before_commit_sigkill_c_normal_wp05";
    if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
        return renew_child(ctx);
    }
    let att = Attempt::new(
        N,
        crate::tests::support::Meta {
            path: "wp05_4a",
            variant: N,
            family_row: "d01 E6 C6 renew before_commit",
            profile: "normal",
        },
    );
    fixture::soft_begin();
    att.guard(|| {
        let r = Receiver::start(Reply::Complete);
        let (dir, fx, expired, now_ms) = prepare_expired_domain(&att, "rn-bc", r.port());
        let state = RenewChild {
            fx: clone_fixture(&fx),
            expected: expired.clone(),
            now_ms,
            key: KR.into(),
            basis: BASIS.into(),
        };
        write_secret(
            &child_state_path(&dir),
            &serde_json::to_vec(&state).expect("renew child json"),
        );

        stage("sigkill_before_commit");
        let rep = run_child_and_kill(&att, &libtest_name(module_path!(), N), RENEW_BEFORE, &dir);
        check(
            &att,
            "cut_witness",
            eq(
                "site, key",
                (
                    rep.witness["detail"]["site"].as_str(),
                    rep.witness["detail"]["key"].as_str(),
                ),
                (Some(RENEW_BEFORE), Some(KR)),
            ),
        );
        check(&att, "arrivals_zero_at_kill", eq("arrivals", r.count(), 0));
        healthy(&att);

        stage("reconcile_before_commit");
        let found = reconcile(&att, &dir, &fx, KR, false);
        check(&att, "reconcile_none", eq("found", found, None));

        stage("cold_reopen_4cases");
        let clock = TestClock::new(now_ms);
        let q = ok(&att, "reopen", open_clocked(&dir, &clock));
        let p = fx.creds.p.as_str();
        let gen1 = ok(
            &att,
            "replay_same_key_same_basis",
            q.renew_call(p, KR, &expired, BASIS, fx.plan.clone()),
        );
        check(
            &att,
            "gen1_prepared",
            eq(
                "state, gen",
                (gen1.state, gen1.slot.generation),
                (CallState::Prepared, 1),
            ),
        );
        check(
            &att,
            "same_key_diff_basis_conflict",
            eq(
                "err",
                q.renew_call(p, KR, &expired, BASIS2, fx.plan.clone()).err(),
                Some(Error::Conflict),
            ),
        );
        check(
            &att,
            "diff_key_no_second_successor",
            eq(
                "err",
                q.renew_call(p, KR2, &expired, BASIS, fx.plan.clone()).err(),
                Some(Error::Conflict),
            ),
        );
        check(&att, "close_before_revoke", eq("close", close(q), Ok(())));

        stage("revoke_and_restore_original_key");
        verify_d01_revoke_and_restore(&att, &dir, &fx, &expired, &gen1, now_ms, &r);
        fixture::soft_finish(&att);
    });
}

#[test]
fn wp05_4a_d01_renew_after_commit_sigkill_c_normal_wp05() {
    const N: &str = "wp05_4a_d01_renew_after_commit_sigkill_c_normal_wp05";
    if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
        return renew_child(ctx);
    }
    let att = Attempt::new(
        N,
        crate::tests::support::Meta {
            path: "wp05_4a",
            variant: N,
            family_row: "d01 E6 C6 renew after_commit",
            profile: "normal",
        },
    );
    fixture::soft_begin();
    att.guard(|| {
        let r = Receiver::start(Reply::Complete);
        let (dir, fx, expired, now_ms) = prepare_expired_domain(&att, "rn-ac", r.port());
        let state = RenewChild {
            fx: clone_fixture(&fx),
            expected: expired.clone(),
            now_ms,
            key: KR.into(),
            basis: BASIS.into(),
        };
        write_secret(
            &child_state_path(&dir),
            &serde_json::to_vec(&state).expect("renew child json"),
        );

        stage("sigkill_after_commit_no_hold");
        let rep = run_child_and_kill(&att, &libtest_name(module_path!(), N), RENEW_AFTER, &dir);
        check(
            &att,
            "cut_witness",
            eq(
                "site, key",
                (
                    rep.witness["detail"]["site"].as_str(),
                    rep.witness["detail"]["key"].as_str(),
                ),
                (Some(RENEW_AFTER), Some(KR)),
            ),
        );
        check(&att, "arrivals_zero_at_kill", eq("arrivals", r.count(), 0));

        // release(binding) runs before call_renew_after_commit, so no hold exists here.
        let found = reconcile_renew(&att, &dir, &fx, KR, false);
        let gen1 = found.unwrap_or_else(|| hard(&att, "reconcile_missing", "expected gen1"));
        check(
            &att,
            "reconcile_gen1",
            eq(
                "generation, state, attempts, debits",
                (gen1.slot.generation, gen1.state, gen1.attempts, gen1.debits),
                (1, CallState::Prepared, 0, 0),
            ),
        );

        stage("cold_reopen_replay_and_no_second_successor");
        let clock = TestClock::new(now_ms);
        let q = ok(&att, "reopen", open_clocked(&dir, &clock));
        let p = fx.creds.p.as_str();
        let replay = ok(
            &att,
            "replay_same_key_same_basis",
            q.renew_call(p, KR, &expired, BASIS, fx.plan.clone()),
        );
        check(&att, "replay_eq_gen1", eq("replay", replay, gen1.clone()));
        check(
            &att,
            "same_key_diff_basis_conflict",
            eq(
                "err",
                q.renew_call(p, KR, &expired, BASIS2, fx.plan.clone()).err(),
                Some(Error::Conflict),
            ),
        );
        check(
            &att,
            "diff_key_conflict",
            eq(
                "err",
                q.renew_call(p, KR2, &expired, BASIS, fx.plan.clone()).err(),
                Some(Error::Conflict),
            ),
        );
        check(&att, "arrivals_still_zero", eq("arrivals", r.count(), 0));
        check(&att, "close_before_revoke", eq("close", close(q), Ok(())));

        stage("revoke_and_restore_original_key");
        verify_d01_revoke_and_restore(&att, &dir, &fx, &expired, &gen1, now_ms, &r);

        stage("after_unknown_real_hold");
        let r_h = Receiver::start(Reply::Complete);
        let (dir_h, fx_h, expired_h, now_h) = prepare_expired_domain(&att, "rn-au", r_h.port());
        let p_h = fx_h.creds.p.as_str();
        let q_h = ok(
            &att,
            "open_h",
            open_clocked_arm(&dir_h, now_h, "call_after_unknown"),
        );
        check(
            &att,
            "renew_after_unknown_err",
            eq(
                "err",
                q_h.renew_call(p_h, KR, &expired_h, BASIS, fx_h.plan.clone())
                    .err(),
                Some(Error::Unknown),
            ),
        );
        let _ = close(q_h);
        open_refused(&att, &dir_h);

        let dir_h_rev = att.fresh_dir("rn-au-rev");
        copy_dir(&dir_h, &dir_h_rev);

        let found_h = reconcile_renew(&att, &dir_h, &fx_h, KR, true);
        let gen1_h = found_h.unwrap_or_else(|| hard(&att, "reconcile_h_missing", "expected gen1"));
        check(
            &att,
            "reconcile_h_gen1",
            eq(
                "generation, state, attempts, debits",
                (
                    gen1_h.slot.generation,
                    gen1_h.state,
                    gen1_h.attempts,
                    gen1_h.debits,
                ),
                (1, CallState::Prepared, 0, 0),
            ),
        );

        set_read(
            &att,
            &dir_h_rev,
            &fx_h,
            &fx_h.plan.input.receipt.source_id,
            false,
        );
        {
            let store = ok(&att, "rev_store_open", Store::open(&dir_h_rev));
            let p_rev = ok(&att, "rev_auth_p", store.authenticate(&fx_h.creds.p));
            check(
                &att,
                "revoked_reconcile_denied",
                eq(
                    "reconcile_call after revoke",
                    p_rev.reconcile_call(KR, &fx_h.plan.slot()).err(),
                    Some(Error::Denied),
                ),
            );
        }
        let clock_h = TestClock::new(now_h);
        let q_h_rev = ok(
            &att,
            "rev_reopen_after_clear",
            open_clocked(&dir_h_rev, &clock_h),
        );
        check(&att, "rev_close", eq("close", close(q_h_rev), Ok(())));

        let q_h_after = ok(&att, "reopen_h_after", open_clocked(&dir_h, &clock_h));
        let replay_h = ok(
            &att,
            "replay_h_same_key",
            q_h_after.renew_call(p_h, KR, &expired_h, BASIS, fx_h.plan.clone()),
        );
        check(&att, "replay_h_eq_gen1", eq("replay_h", replay_h, gen1_h));
        check(&att, "arrivals_h_zero", eq("arrivals", r_h.count(), 0));
        check(&att, "close_h", eq("close", close(q_h_after), Ok(())));
        fixture::soft_finish(&att);
    });
}

case!(
    wp05_4a_d01_renew_after_receipt_4cases_c_normal_wp05,
    "d01 E6 C6 renew after_receipt",
    |att| {
        let r = Receiver::start(Reply::Complete);
        let (dir, fx, expired, now_ms) = prepare_expired_domain(&att, "rn-ar", r.port());
        let clock = TestClock::new(now_ms);
        let q = ok(&att, "open", open_clocked(&dir, &clock));
        let p = fx.creds.p.as_str();
        let gen1 = ok(
            &att,
            "initial_renew",
            q.renew_call(p, KR, &expired, BASIS, fx.plan.clone()),
        );
        let replay = ok(
            &att,
            "same_key_same_basis",
            q.renew_call(p, KR, &expired, BASIS, fx.plan.clone()),
        );
        check(&att, "same_key_exact", eq("replay", replay, gen1.clone()));
        check(
            &att,
            "same_key_diff_basis",
            eq(
                "err",
                q.renew_call(p, KR, &expired, BASIS2, fx.plan.clone()).err(),
                Some(Error::Conflict),
            ),
        );
        check(
            &att,
            "diff_key_no_second",
            eq(
                "err",
                q.renew_call(p, KR2, &expired, BASIS, fx.plan.clone()).err(),
                Some(Error::Conflict),
            ),
        );
        check(&att, "close_before_revoke", eq("close", close(q), Ok(())));

        stage("revoke_and_restore_original_key");
        verify_d01_revoke_and_restore(&att, &dir, &fx, &expired, &gen1, now_ms, &r);
    }
);

#[test]
fn wp05_4a_control_before_commit_sigkill_c_normal_wp05() {
    const N: &str = "wp05_4a_control_before_commit_sigkill_c_normal_wp05";
    if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
        return control_child(ctx);
    }
    let att = Attempt::new(
        N,
        crate::tests::support::Meta {
            path: "wp05_4a",
            variant: N,
            family_row: "E4 C3 control before_commit",
            profile: "normal",
        },
    );
    fixture::soft_begin();
    att.guard(|| {
        let clock = TestClock::new(T0);
        let r = ScriptReceiver::start(vec![Script::Drop]);
        let (dir, fx) = domain(&att, "ctrl-bc", r.port(), r.port());
        let (q, unc, _) = uncertain_slot(&att, &dir, &clock, &fx);
        check(&att, "close_unc", eq("close", close(q), Ok(())));

        let state = ControlChild {
            fx: clone_fixture(&fx),
            expected: unc.clone(),
            now_ms: T0,
            key: KC.into(),
            reason: "master abandon bc".into(),
        };
        write_secret(
            &child_state_path(&dir),
            &serde_json::to_vec(&state).expect("control child json"),
        );

        stage("sigkill_before_commit");
        let rep = run_child_and_kill(&att, &libtest_name(module_path!(), N), CONTROL_BEFORE, &dir);
        check(
            &att,
            "cut_witness",
            eq(
                "site, key",
                (
                    rep.witness["detail"]["site"].as_str(),
                    rep.witness["detail"]["key"].as_str(),
                ),
                (Some(CONTROL_BEFORE), Some(KC)),
            ),
        );
        let found = reconcile(&att, &dir, &fx, KC, false);
        check(&att, "reconcile_none", eq("found", found, None));

        let q = ok(&att, "reopen", open_clocked(&dir, &clock));
        let st = ok(
            &att,
            "status",
            q.call_status(&fx.creds.p, &unc.snapshot.slot),
        );
        check(
            &att,
            "still_uncertain",
            eq("state", st.snapshot.state, CallState::Uncertain),
        );
        let ab = ok(
            &att,
            "abandon_after_reopen",
            q.control_call(
                &fx.creds.p,
                KC,
                &st,
                Control::Abandon("master abandon bc".into()),
            ),
        );
        check(
            &att,
            "abandoned_ok",
            eq(
                "state, disp",
                (ab.snapshot.state, ab.disposition),
                (CallState::Closed, Some(Disposition::Abandoned)),
            ),
        );
        check(&att, "arrivals_one", eq("arrivals", r.count(), 1));
        check(&att, "close", eq("close", close(q), Ok(())));
        fixture::soft_finish(&att);
    });
}

#[test]
fn wp05_4a_control_after_commit_sigkill_c_normal_wp05() {
    const N: &str = "wp05_4a_control_after_commit_sigkill_c_normal_wp05";
    if let Some(ctx) = ChildCtx::from_env(&libtest_name(module_path!(), N)) {
        return control_child(ctx);
    }
    let att = Attempt::new(
        N,
        crate::tests::support::Meta {
            path: "wp05_4a",
            variant: N,
            family_row: "E4 C3 control after_commit",
            profile: "normal",
        },
    );
    fixture::soft_begin();
    att.guard(|| {
        let clock = TestClock::new(T0);
        let r = ScriptReceiver::start(vec![Script::Drop]);
        let (dir, fx) = domain(&att, "ctrl-ac", r.port(), r.port());
        let (q, unc, _) = uncertain_slot(&att, &dir, &clock, &fx);
        check(&att, "close_unc", eq("close", close(q), Ok(())));

        let state = ControlChild {
            fx: clone_fixture(&fx),
            expected: unc.clone(),
            now_ms: T0,
            key: KC.into(),
            reason: "master abandon ac".into(),
        };
        write_secret(
            &child_state_path(&dir),
            &serde_json::to_vec(&state).expect("control child json"),
        );

        stage("sigkill_after_commit_no_hold");
        let rep = run_child_and_kill(&att, &libtest_name(module_path!(), N), CONTROL_AFTER, &dir);
        check(
            &att,
            "cut_witness",
            eq(
                "site, key",
                (
                    rep.witness["detail"]["site"].as_str(),
                    rep.witness["detail"]["key"].as_str(),
                ),
                (Some(CONTROL_AFTER), Some(KC)),
            ),
        );

        // release(binding) runs before call_control_after_commit, so no hold exists here.
        let found = reconcile(&att, &dir, &fx, KC, false);
        let snap = found.unwrap_or_else(|| hard(&att, "reconcile_missing", "expected closed"));
        check(
            &att,
            "reconcile_closed",
            eq("state", snap.state, CallState::Closed),
        );

        let q = ok(&att, "reopen", open_clocked(&dir, &clock));
        let st = ok(
            &att,
            "status",
            q.call_status(&fx.creds.p, &unc.snapshot.slot),
        );
        check(
            &att,
            "stays_abandoned",
            eq(
                "state, disp",
                (st.snapshot.state, st.disposition),
                (CallState::Closed, Some(Disposition::Abandoned)),
            ),
        );
        check(&att, "arrivals_one", eq("arrivals", r.count(), 1));
        check(&att, "close", eq("close", close(q), Ok(())));

        stage("after_unknown_real_hold");
        let r_h = ScriptReceiver::start(vec![Script::Drop]);
        let (dir_h, fx_h) = domain(&att, "ctrl-au", r_h.port(), r_h.port());
        let (q_h, unc_h, _) = uncertain_slot(&att, &dir_h, &clock, &fx_h);
        check(&att, "close_unc_h", eq("close", close(q_h), Ok(())));

        let q_h = ok(
            &att,
            "open_h",
            open_clocked_arm(&dir_h, T0, "call_after_unknown"),
        );
        check(
            &att,
            "control_after_unknown_err",
            eq(
                "err",
                q_h.control_call(
                    &fx_h.creds.p,
                    KC,
                    &unc_h,
                    Control::Abandon("master abandon au".into()),
                )
                .err(),
                Some(Error::Unknown),
            ),
        );
        let _ = close(q_h);
        open_refused(&att, &dir_h);

        let dir_h_rev = att.fresh_dir("ctrl-au-rev");
        copy_dir(&dir_h, &dir_h_rev);

        let found_h = reconcile(&att, &dir_h, &fx_h, KC, true);
        let snap_h =
            found_h.unwrap_or_else(|| hard(&att, "reconcile_h_missing", "expected closed"));
        check(
            &att,
            "reconcile_h_closed",
            eq("state", snap_h.state, CallState::Closed),
        );

        set_read(
            &att,
            &dir_h_rev,
            &fx_h,
            &fx_h.plan.input.receipt.source_id,
            false,
        );
        {
            let store = ok(&att, "rev_store", Store::open(&dir_h_rev));
            let p_rev = ok(&att, "rev_p", store.authenticate(&fx_h.creds.p));
            check(
                &att,
                "revoked_reconcile_denied",
                eq(
                    "reconcile_call after revoke",
                    p_rev.reconcile_call(KC, &unc_h.snapshot.slot).err(),
                    Some(Error::Denied),
                ),
            );
        }
        let q_h_rev = ok(&att, "rev_reopen", open_clocked(&dir_h_rev, &clock));
        check(&att, "rev_close", eq("close", close(q_h_rev), Ok(())));

        let q_h_after = ok(&att, "reopen_h", open_clocked(&dir_h, &clock));
        let st_h = ok(
            &att,
            "status_h",
            q_h_after.call_status(&fx_h.creds.p, &unc_h.snapshot.slot),
        );
        check(
            &att,
            "stays_abandoned_h",
            eq(
                "state, disp",
                (st_h.snapshot.state, st_h.disposition),
                (CallState::Closed, Some(Disposition::Abandoned)),
            ),
        );
        check(&att, "arrivals_h_one", eq("arrivals", r_h.count(), 1));
        check(&att, "close_h", eq("close", close(q_h_after), Ok(())));
        fixture::soft_finish(&att);
    });
}

case!(
    wp05_4a_a30_renew_cold_reopen_expires_c_normal_wp05,
    "E6 a30 C6",
    |att| {
        let clock = TestClock::new(T0);
        let r = Receiver::start(Reply::Complete);
        let (dir, fx) = domain(&att, "a30", r.port(), r.port());
        let p = fx.creds.p.as_str();
        let q = ok(&att, "open", open_clocked(&dir, &clock));
        let prep = ok(&att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
        check(&att, "close_before_dl", eq("close", close(q), Ok(())));

        clock.set(prep.deadline_ms);
        let q = ok(&att, "reopen_after_dl", open_clocked(&dir, &clock));
        let st = ok(&att, "status_after_reopen", q.call_status(p, &prep.slot));
        check(
            &att,
            "cold_reopen_expired_unsent",
            eq(
                "state, disposition, attempts, debits",
                (
                    st.snapshot.state,
                    st.disposition,
                    st.snapshot.attempts,
                    st.snapshot.debits,
                ),
                (CallState::Closed, Some(Disposition::ExpiredUnsent), 0, 0),
            ),
        );
        let gen1 = ok(
            &att,
            "renew_after_reopen",
            q.renew_call(p, KR, &st, BASIS, fx.plan.clone()),
        );
        check(
            &att,
            "renew_gen1_prepared",
            eq(
                "gen, state",
                (gen1.slot.generation, gen1.state),
                (1, CallState::Prepared),
            ),
        );
        check(&att, "arrivals_zero", eq("arrivals", r.count(), 0));
        check(&att, "close", eq("close", close(q), Ok(())));
    }
);

case!(
    wp05_4a_a21_replan_vs_send_barrier_c_normal_wp05,
    "E3 a21",
    |att| {
        for order in [Order::LeftFirst, Order::RightFirst] {
            let tag = order.label();
            stage(tag);
            let clock = TestClock::new(T0);
            let r = Receiver::start(Reply::Complete);
            let (dir, fx) = domain(&att, &format!("a21-{tag}"), r.port(), r.port());
            let p = fx.creds.p.as_str();
            let q = ok(&att, "open", open_clocked(&dir, &clock));
            let prep = ok(&att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
            let mut next_plan = fx.plan.clone();
            next_plan.context_rev += 1;

            let (send_res, replan_res) = run_ordered(
                order,
                || q.begin_send(p, KB, fx.plan.clone(), CRED.into()),
                || q.replan_call(p, "replan-race", &prep, next_plan.clone()),
            );

            match order {
                Order::LeftFirst => {
                    check(
                        &att,
                        &format!("{tag}_replan_conflict"),
                        eq("replan err", replan_res.err(), Some(Error::Conflict)),
                    );
                    let permit = ok(&att, "send_won", send_res);
                    let done = ok(&att, "finish", q.finish_call(p, KF, permit.send()));
                    expect(
                        &att,
                        &format!("{tag}_saved"),
                        Some(&done),
                        Some((CallState::Saved, 1, 1)),
                    );
                    check(
                        &att,
                        &format!("{tag}_arrivals_once"),
                        eq("arrivals", r.count(), 1),
                    );
                }
                Order::RightFirst => {
                    check(
                        &att,
                        &format!("{tag}_send_conflict"),
                        eq("send err", send_res.err(), Some(Error::Conflict)),
                    );
                    let gen1 = ok(&att, "replan_won", replan_res);
                    check(
                        &att,
                        &format!("{tag}_gen1_prepared"),
                        eq(
                            "gen, state, attempts, debits",
                            (gen1.slot.generation, gen1.state, gen1.attempts, gen1.debits),
                            (1, CallState::Prepared, 0, 0),
                        ),
                    );
                    check(
                        &att,
                        &format!("{tag}_arrivals_zero_before_new_send"),
                        eq("arrivals", r.count(), 0),
                    );
                    let (a2, tx2) = dispatch(&att, &q, &fx, "begin-gen1", &next_plan);
                    let done = ok(&att, "finish_gen1", q.finish_call(p, "finish-gen1", tx2));
                    expect(
                        &att,
                        &format!("{tag}_gen1_saved"),
                        Some(&done),
                        Some((CallState::Saved, 1, 1)),
                    );
                    saved(&att, &q, &fx, &done, &a2);
                    check(
                        &att,
                        &format!("{tag}_arrivals_once_after_gen1"),
                        eq("arrivals", r.count(), 1),
                    );
                }
            }
            check(&att, "close", eq("close", close(q), Ok(())));
        }
    }
);

case!(
    wp05_4a_a29_renew_two_party_barrier_c_normal_wp05,
    "E6 a29 C6",
    |att| {
        for order in [Order::LeftFirst, Order::RightFirst] {
            let tag = order.label();
            stage(tag);
            let r1 = Receiver::start(Reply::Complete);
            let (dir1, fx1, exp1, now1) =
                prepare_expired_domain(&att, &format!("a29-same-{tag}"), r1.port());
            let clock = TestClock::new(now1);
            let q1 = ok(&att, "open_same", open_clocked(&dir1, &clock));
            let p1 = fx1.creds.p.as_str();
            let (res_a, res_b) = run_ordered(
                order,
                || q1.renew_call(p1, KR, &exp1, BASIS, fx1.plan.clone()),
                || q1.renew_call(p1, KR, &exp1, BASIS, fx1.plan.clone()),
            );
            let g_a = ok(&att, "same_a", res_a);
            let g_b = ok(&att, "same_b", res_b);
            check(
                &att,
                &format!("{tag}_same_key_identical"),
                eq("g_a == g_b", g_a, g_b),
            );
            check(
                &att,
                &format!("{tag}_same_arrivals_zero"),
                eq("arrivals", r1.count(), 0),
            );
            check(&att, "close_same", eq("close", close(q1), Ok(())));

            let r2 = Receiver::start(Reply::Complete);
            let (dir2, fx2, exp2, now2) =
                prepare_expired_domain(&att, &format!("a29-diff-{tag}"), r2.port());
            clock.set(now2);
            let q2 = ok(&att, "open_diff", open_clocked(&dir2, &clock));
            let p2 = fx2.creds.p.as_str();
            let (res_c, res_d) = run_ordered(
                order,
                || q2.renew_call(p2, KR, &exp2, BASIS, fx2.plan.clone()),
                || q2.renew_call(p2, KR2, &exp2, BASIS, fx2.plan.clone()),
            );
            match order {
                Order::LeftFirst => {
                    let g = ok(&att, "diff_left_won", res_c);
                    check(
                        &att,
                        &format!("{tag}_diff_right_conflict"),
                        eq("right err", res_d.err(), Some(Error::Conflict)),
                    );
                    check(
                        &att,
                        &format!("{tag}_diff_left_gen1"),
                        eq(
                            "gen, attempts, debits",
                            (g.slot.generation, g.attempts, g.debits),
                            (1, 0, 0),
                        ),
                    );
                }
                Order::RightFirst => {
                    let g = ok(&att, "diff_right_won", res_d);
                    check(
                        &att,
                        &format!("{tag}_diff_left_conflict"),
                        eq("left err", res_c.err(), Some(Error::Conflict)),
                    );
                    check(
                        &att,
                        &format!("{tag}_diff_right_gen1"),
                        eq(
                            "gen, attempts, debits",
                            (g.slot.generation, g.attempts, g.debits),
                            (1, 0, 0),
                        ),
                    );
                }
            }
            check(
                &att,
                &format!("{tag}_diff_arrivals_zero"),
                eq("arrivals", r2.count(), 0),
            );
            check(&att, "close_diff", eq("close", close(q2), Ok(())));
        }
    }
);

case!(
    wp05_4a_a36_begin_send_two_party_barrier_c_normal_wp05,
    "E1 a36",
    |att| {
        for order in [Order::LeftFirst, Order::RightFirst] {
            let tag = order.label();
            stage(tag);
            let clock = TestClock::new(T0);
            let r = Receiver::start(Reply::Complete);
            let (dir, fx) = domain(&att, &format!("a36-{tag}"), r.port(), r.port());
            let p = fx.creds.p.as_str();
            let q = ok(&att, "open", open_clocked(&dir, &clock));
            ok(&att, "prepare", q.prepare_call(p, KP, fx.plan.clone()));
            let (res_a, res_b) = run_ordered(
                order,
                || q.begin_send(p, "begin-a", fx.plan.clone(), CRED.into()),
                || q.begin_send(p, "begin-b", fx.plan.clone(), CRED.into()),
            );
            let winner = match order {
                Order::LeftFirst => {
                    check(
                        &att,
                        &format!("{tag}_right_conflict"),
                        eq("right err", res_b.err(), Some(Error::Conflict)),
                    );
                    ok(&att, "left_won", res_a)
                }
                Order::RightFirst => {
                    check(
                        &att,
                        &format!("{tag}_left_conflict"),
                        eq("left err", res_a.err(), Some(Error::Conflict)),
                    );
                    ok(&att, "right_won", res_b)
                }
            };
            let done = ok(&att, "finish", q.finish_call(p, KF, winner.send()));
            expect(
                &att,
                &format!("{tag}_saved"),
                Some(&done),
                Some((CallState::Saved, 1, 1)),
            );
            check(
                &att,
                &format!("{tag}_arrivals_once"),
                eq("arrivals", r.count(), 1),
            );
            check(&att, "close", eq("close", close(q), Ok(())));
        }
    }
);

case!(
    wp05_4a_a37_finish_call_two_party_barrier_c_normal_wp05,
    "E4 a37",
    |att| {
        const ALT_OUT: &str = "MK-OUT-2 alternate answer";
        const ALT_ID: &str = "chatcmpl-controlled-2";
        let sse_a = sse();
        let sse_b = alt_sse(ALT_OUT, ALT_ID);
        let digest_a = sha256_hex(&sse_a);
        let digest_b = sha256_hex(&sse_b);

        for variant in [
            "same_saved",
            "other_attempt",
            "different_success",
            "late_after_reopen",
        ] {
            for order in [Order::LeftFirst, Order::RightFirst] {
                let tag = format!("{variant}_{}", order.label());
                stage(variant);
                let clock = TestClock::new(T0);
                let r = ScriptReceiver::start(vec![Script::Drop]);
                let (dir, fx) = domain(&att, &format!("a37-{tag}"), r.port(), r.port());
                let (q, unc, attempt) = uncertain_slot(&att, &dir, &clock, &fx);
                check(
                    &att,
                    &format!("{tag}_unc_evidence_baseline"),
                    eq("unc.evidence_count", unc.evidence_count, 1),
                );
                let p = fx.creds.p.as_str();
                let (q, unc) = if variant == "late_after_reopen" {
                    check(&att, "close_before_reopen", eq("close", close(q), Ok(())));
                    let q = ok(&att, "reopen_uncertain", open_clocked(&dir, &clock));
                    let unc = ok(
                        &att,
                        "status_after_reopen",
                        q.call_status(p, &unc.snapshot.slot),
                    );
                    (q, unc)
                } else {
                    (q, unc)
                };

                let gate = RaceGate::new(order);
                let a_left = RaceAdapter::new(
                    &gate,
                    true,
                    VerificationReply::Stream {
                        attempt: attempt.clone(),
                        raw: sse_a.clone(),
                    },
                );
                let right_reply = match variant {
                    "same_saved" => VerificationReply::Stream {
                        attempt: attempt.clone(),
                        raw: sse_a.clone(),
                    },
                    "other_attempt" => VerificationReply::Stream {
                        attempt: "wrong-attempt".into(),
                        raw: sse_b.clone(),
                    },
                    _ => VerificationReply::Stream {
                        attempt: attempt.clone(),
                        raw: sse_b.clone(),
                    },
                };
                let a_right = RaceAdapter::new(&gate, false, right_reply);

                let (r1, r2) = std::thread::scope(|s| {
                    let h_left = s.spawn(|| {
                        let mut guard = RaceGuard {
                            gate: &gate,
                            is_left: true,
                            completed: false,
                        };
                        let out =
                            q.check_attempt(p, "probe-race-left", &unc, Probe::Lookup, &a_left);
                        guard.completed = true;
                        out
                    });
                    let h_right = s.spawn(|| {
                        let mut guard = RaceGuard {
                            gate: &gate,
                            is_left: false,
                            completed: false,
                        };
                        let out =
                            q.check_attempt(p, "probe-race-right", &unc, Probe::Lookup, &a_right);
                        guard.completed = true;
                        out
                    });
                    (
                        h_left.join().expect("left probe thread"),
                        h_right.join().expect("right probe thread"),
                    )
                });

                check(
                    &att,
                    &format!("{tag}_both_entered_adapter"),
                    eq(
                        "left calls, right calls",
                        (a_left.call_count(), a_right.call_count()),
                        (1, 1),
                    ),
                );
                let _s1 = ok(&att, &format!("{tag}_left_ok"), r1);
                let _s2 = ok(&att, &format!("{tag}_right_ok"), r2);

                let (want_digest, want_output, want_ver) = match (variant, order) {
                    ("same_saved", _) => (digest_a.as_str(), OUTPUT, Verification::Confirmed),
                    ("other_attempt", Order::LeftFirst) => {
                        (digest_a.as_str(), OUTPUT, Verification::Conflict)
                    }
                    ("other_attempt", Order::RightFirst) => {
                        (digest_a.as_str(), OUTPUT, Verification::Confirmed)
                    }
                    (_, Order::LeftFirst) => (digest_a.as_str(), OUTPUT, Verification::Conflict),
                    (_, Order::RightFirst) => (digest_b.as_str(), ALT_OUT, Verification::Conflict),
                };

                let final_st = ok(&att, "final_status", q.call_status(p, &unc.snapshot.slot));
                let saved_rec = final_st
                    .snapshot
                    .saved
                    .as_ref()
                    .unwrap_or_else(|| hard(&att, &format!("{tag}_missing_saved"), "no saved"));
                check(
                    &att,
                    &format!("{tag}_single_authoritative_state"),
                    eq(
                        "state, attempts, debits, remaining, arrivals, verification, evidence",
                        (
                            final_st.snapshot.state,
                            final_st.snapshot.attempts,
                            final_st.snapshot.debits,
                            final_st.snapshot.remaining,
                            r.count(),
                            final_st.verification,
                            final_st.evidence_count,
                        ),
                        (CallState::Saved, 1, 1, 1, 1, Some(want_ver), 3),
                    ),
                );
                check(
                    &att,
                    &format!("{tag}_saved_original_and_output"),
                    eq(
                        "attempt, original_digest, output_digest",
                        (
                            saved_rec.attempt_id.as_str(),
                            saved_rec.original_digest.as_str(),
                            saved_rec.output_digest.as_str(),
                        ),
                        (
                            attempt.as_str(),
                            want_digest,
                            sha256_hex(want_output.as_bytes()).as_str(),
                        ),
                    ),
                );
                check(
                    &att,
                    &format!("{tag}_saved_output_bytes"),
                    eq(
                        "saved_output",
                        q.saved_output(p, &final_st.snapshot.slot),
                        Ok(want_output.as_bytes().to_vec()),
                    ),
                );

                if variant == "late_after_reopen" {
                    check(
                        &att,
                        &format!("{tag}_close_for_late_reopen"),
                        eq("close", close(q), Ok(())),
                    );
                    let q = ok(&att, "reopen_for_late", open_clocked(&dir, &clock));
                    let reopened = ok(
                        &att,
                        "status_reopened_saved",
                        q.call_status(p, &unc.snapshot.slot),
                    );
                    let late_raw = if order == Order::LeftFirst {
                        sse_b.clone()
                    } else {
                        sse_a.clone()
                    };
                    let late = MockAdapter::new(
                        Some(true),
                        VerificationReply::Stream {
                            attempt: attempt.clone(),
                            raw: late_raw,
                        },
                    );
                    let after_late = ok(
                        &att,
                        &format!("{tag}_late_probe"),
                        q.check_attempt(p, "probe-late-reopen", &reopened, Probe::Lookup, &late),
                    );
                    let after_saved = after_late
                        .snapshot
                        .saved
                        .as_ref()
                        .unwrap_or_else(|| hard(&att, "late_missing_saved", "no saved"));
                    check(
                        &att,
                        &format!("{tag}_late_preserves_winner"),
                        eq(
                            "state, original_digest, verification, evidence, late_calls, arrivals",
                            (
                                after_late.snapshot.state,
                                after_saved.original_digest.as_str(),
                                after_late.verification,
                                after_late.evidence_count,
                                late.call_count(),
                                r.count(),
                            ),
                            (
                                CallState::Saved,
                                want_digest,
                                Some(Verification::Conflict),
                                4,
                                1,
                                1,
                            ),
                        ),
                    );
                    check(
                        &att,
                        &format!("{tag}_late_output_unchanged"),
                        eq(
                            "saved_output",
                            q.saved_output(p, &after_late.snapshot.slot),
                            Ok(want_output.as_bytes().to_vec()),
                        ),
                    );
                    check(&att, "close", eq("close", close(q), Ok(())));
                } else {
                    check(&att, "close", eq("close", close(q), Ok(())));
                }
            }
        }
    }
);

case!(
    wp05_4a_d02_d03_accident_params_c_normal_wp05,
    "d02 d03 E4 E5",
    |att| {
        stage("d02_arms_5_76_155_transient_reopen_no_autodispatch");
        for arm in [5u32, 76, 155] {
            let clock = TestClock::new(T0);
            let r_d02 = ScriptReceiver::start(vec![
                Script::HttpJson(429, rate_limit_body(Some(false))),
                Script::SseComplete,
            ]);
            let (dir_d02, fx_d02) =
                domain(&att, &format!("d02-arm-{arm}"), r_d02.port(), r_d02.port());
            let p = fx_d02.creds.p.as_str();
            let q = ok(&att, "open_d02", open_clocked(&dir_d02, &clock));
            let prep = ok(&att, "prep_d02", q.prepare_call(p, KP, fx_d02.plan.clone()));
            let (a1, tx1) = dispatch(&att, &q, &fx_d02, &format!("d02-b-{arm}"), &fx_d02.plan);
            let s1 = ok(
                &att,
                &format!("d02_f_{arm}"),
                q.finish_call(p, &format!("d02-f-{arm}"), tx1),
            );
            check(
                &att,
                &format!("d02_arm_{arm}_prepared"),
                eq(
                    "state, attempts, debits, remaining",
                    (s1.state, s1.attempts, s1.debits, s1.remaining),
                    (CallState::Prepared, 1, 1, 1),
                ),
            );
            let st_before = ok(&att, "d02_st_before", q.call_status(p, &prep.slot));
            let retry_at = st_before.retry_at_ms.unwrap_or(T0);
            check(
                &att,
                &format!("d02_arm_{arm}_retry_at_set"),
                eq(
                    "retry_at_ms",
                    st_before.retry_at_ms,
                    Some(T0 + fx_d02.plan.backoff_ms),
                ),
            );
            check(
                &att,
                "d02_stop_before_reopen",
                eq("close", close(q), Ok(())),
            );

            clock.set(retry_at);
            let q = ok(&att, "reopen_d02", open_clocked(&dir_d02, &clock));
            let st_after = ok(&att, "d02_st_after", q.call_status(p, &prep.slot));
            check(
                &att,
                &format!("d02_arm_{arm}_reopen_no_autodispatch"),
                eq(
                    "state, attempts, debits, arrivals, retry_at",
                    (
                        st_after.snapshot.state,
                        st_after.snapshot.attempts,
                        st_after.snapshot.debits,
                        r_d02.count(),
                        st_after.retry_at_ms,
                    ),
                    (CallState::Prepared, 1, 1, 1, Some(retry_at)),
                ),
            );
            let (a2, tx2) = dispatch(&att, &q, &fx_d02, &format!("d02-retry-{arm}"), &fx_d02.plan);
            check(
                &att,
                &format!("d02_arm_{arm}_new_attempt"),
                eq("a2 != a1", a2 != a1, true),
            );
            let done = ok(
                &att,
                &format!("d02_finish_retry_{arm}"),
                q.finish_call(p, &format!("d02-finish-retry-{arm}"), tx2),
            );
            expect(
                &att,
                &format!("d02_arm_{arm}_saved"),
                Some(&done),
                Some((CallState::Saved, 2, 2)),
            );
            saved(&att, &q, &fx_d02, &done, &a2);
            check(
                &att,
                &format!("d02_arm_{arm}_arrivals_two"),
                eq("arrivals", r_d02.count(), 2),
            );
            check(&att, "d02_close", eq("close", close(q), Ok(())));
        }

        stage("d03_arms_43_137_pos56_uncertain_original_attempt_reopen");
        let clock = TestClock::new(T0);
        for (label, accident_id, script) in [
            ("d03-arm-43", 43u32, Script::Drop),
            ("d03-arm-137", 137, Script::RawSse(incomplete_sse())),
            ("d03-pos-56", 56, Script::RawSse(partial_mid_text_sse())),
        ] {
            clock.set(T0);
            let r_d03 = ScriptReceiver::start(vec![script]);
            let ru = Receiver::start(Reply::Complete);
            let (dir, fx) = domain(&att, label, r_d03.port(), ru.port());
            let (q, st, attempt) = uncertain_slot(&att, &dir, &clock, &fx);
            let p = fx.creds.p.as_str();
            check(
                &att,
                &format!("{label}_original_attempt_before_reopen"),
                eq(
                    "state, attempt, cost",
                    (
                        st.snapshot.state,
                        st.snapshot.current_attempt.as_deref(),
                        st.cost,
                    ),
                    (
                        CallState::Uncertain,
                        Some(attempt.as_str()),
                        Metric::Unknown,
                    ),
                ),
            );
            if accident_id == 56 {
                let cancel = MockAdapter::new(Some(true), VerificationReply::Inconclusive);
                let canceled = ok(
                    &att,
                    "d03_cancel_unconfirmed",
                    q.check_attempt(p, "d03-cancel", &st, Probe::Cancel, &cancel),
                );
                check(
                    &att,
                    "d03_pos_56_cancel_unconfirmed_stays_uncertain",
                    eq(
                        "state, verification, attempt, cost, cancel calls, seen",
                        (
                            canceled.snapshot.state,
                            canceled.verification,
                            canceled.snapshot.current_attempt.as_deref(),
                            canceled.cost,
                            cancel.call_count(),
                            cancel.seen(),
                        ),
                        (
                            CallState::Uncertain,
                            Some(Verification::Inconclusive),
                            Some(attempt.as_str()),
                            Metric::Unknown,
                            1,
                            vec![(Probe::Cancel, attempt.clone())],
                        ),
                    ),
                );
                clock.set(st.snapshot.deadline_ms + 1);
            }
            let (ua, done_u) = full(&att, &q, &fx, &fx.plan_u, "u");
            saved(&att, &q, &fx, &done_u, &ua);
            check(
                &att,
                &format!("{label}_arrivals"),
                eq("U, A", (ru.count(), r_d03.count()), (1, 1)),
            );
            check(
                &att,
                "d03_close_before_reopen",
                eq("close", close(q), Ok(())),
            );

            let q = ok(&att, "reopen_d03", open_clocked(&dir, &clock));
            let after = ok(
                &att,
                "d03_status_after_reopen",
                q.call_status(p, &st.snapshot.slot),
            );
            att.note(
                "d03_accident",
                json!({
                    "accident_id": accident_id,
                    "label": label,
                    "attempt": attempt,
                    "after_state": after.snapshot.state,
                }),
            );
            check(
                &att,
                &format!("{label}_original_attempt_after_reopen"),
                eq(
                    "state, attempt, attempts, debits, cost, arrivals",
                    (
                        after.snapshot.state,
                        after.snapshot.current_attempt.as_deref(),
                        after.snapshot.attempts,
                        after.snapshot.debits,
                        after.cost,
                        r_d03.count(),
                    ),
                    (
                        CallState::Uncertain,
                        Some(attempt.as_str()),
                        1,
                        1,
                        Metric::Unknown,
                        1,
                    ),
                ),
            );
            match accident_id {
                43 => {
                    let lookup = MockAdapter::new(Some(true), VerificationReply::Inconclusive);
                    let lu = ok(
                        &att,
                        "d03_43_lookup",
                        q.check_attempt(p, "d03-lookup", &after, Probe::Lookup, &lookup),
                    );
                    check(
                        &att,
                        "d03_arm_43_lookup_original_attempt",
                        eq(
                            "state, verification, attempt, lookup calls, seen",
                            (
                                lu.snapshot.state,
                                lu.verification,
                                lu.snapshot.current_attempt.as_deref(),
                                lookup.call_count(),
                                lookup.seen(),
                            ),
                            (
                                CallState::Uncertain,
                                Some(Verification::Inconclusive),
                                Some(attempt.as_str()),
                                1,
                                vec![(Probe::Lookup, attempt.clone())],
                            ),
                        ),
                    );
                }
                137 => {
                    let lookup = MockAdapter::new(
                        Some(true),
                        VerificationReply::Stream {
                            attempt: attempt.clone(),
                            raw: sse(),
                        },
                    );
                    let lu = ok(
                        &att,
                        "d03_137_lookup",
                        q.check_attempt(p, "d03-lookup", &after, Probe::Lookup, &lookup),
                    );
                    check(
                        &att,
                        "d03_arm_137_lookup_saves_original_attempt",
                        eq(
                            "state, verification, lookup calls, seen",
                            (
                                lu.snapshot.state,
                                lu.verification,
                                lookup.call_count(),
                                lookup.seen(),
                            ),
                            (
                                CallState::Saved,
                                Some(Verification::Confirmed),
                                1,
                                vec![(Probe::Lookup, attempt.clone())],
                            ),
                        ),
                    );
                    saved(&att, &q, &fx, &lu.snapshot, &attempt);
                }
                _ => {
                    let lookup = MockAdapter::new(Some(true), VerificationReply::Failed);
                    let lu = ok(
                        &att,
                        "d03_56_lookup",
                        q.check_attempt(p, "d03-lookup", &after, Probe::Lookup, &lookup),
                    );
                    check(
                        &att,
                        "d03_pos_56_lookup_original_attempt",
                        eq(
                            "state, verification, attempt, lookup calls, seen",
                            (
                                lu.snapshot.state,
                                lu.verification,
                                lu.snapshot.current_attempt.as_deref(),
                                lookup.call_count(),
                                lookup.seen(),
                            ),
                            (
                                CallState::Uncertain,
                                Some(Verification::Failed),
                                Some(attempt.as_str()),
                                1,
                                vec![(Probe::Lookup, attempt.clone())],
                            ),
                        ),
                    );
                }
            }
            check(
                &att,
                &format!("{label}_no_resend_after_reopen"),
                eq(
                    "begin_send refused",
                    q.begin_send(p, "d03-resend", fx.plan.clone(), CRED.into())
                        .is_err(),
                    true,
                ),
            );
            check(
                &att,
                &format!("{label}_arrivals_still_one"),
                eq("arrivals", r_d03.count(), 1),
            );
            check(&att, "d03_close", eq("close", close(q), Ok(())));
        }
    }
);

case!(
    wp05_4a_missing_begin_receipt_cold_open_refused_c_normal_wp05,
    "E4 a12 a13 R0",
    |att| {
        let clock = TestClock::new(T0);
        let r = ScriptReceiver::start(vec![Script::Drop]);
        let (dir, fx) = domain(&att, "missing-begin", r.port(), r.port());
        let (q, st, _) = uncertain_slot(&att, &dir, &clock, &fx);
        let owner = st.snapshot.slot.owner.0.clone();
        check(&att, "close_before_fault", eq("close", close(q), Ok(())));

        {
            let db = Connection::open_with_flags(
                dir.join("core.sqlite3"),
                OpenFlags::SQLITE_OPEN_READ_WRITE,
            )
            .expect("open core.sqlite3 offline");
            let deleted = db
                .execute(
                    "DELETE FROM call_receipts WHERE source_id = ?1 AND action = 'begin'",
                    [owner.as_str()],
                )
                .expect("delete begin receipt");
            check(&att, "deleted_one_begin_receipt", eq("deleted", deleted, 1));
            let call_events: i64 = db
                .query_row(
                    "SELECT count(*) FROM events WHERE source_id = ?1 AND kind = 'Call'",
                    [owner.as_str()],
                    |row| row.get(0),
                )
                .expect("count call events");
            check(
                &att,
                "call_events_retained",
                eq("call_events >= 1", call_events >= 1, true),
            );
        }

        check(
            &att,
            "store_open_refused_missing_begin_receipt",
            eq(
                "Store::open err",
                Store::open(&dir).err(),
                Some(Error::Domain),
            ),
        );
        check(
            &att,
            "queue_open_refused_missing_begin_receipt",
            eq(
                "Queue::open err",
                open_clocked(&dir, &clock).err(),
                Some(Error::Domain),
            ),
        );
        healthy(&att);
    }
);
