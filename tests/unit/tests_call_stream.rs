//! WP05 #14 1T OpenCode Chat Completions SSE streaming & metering tests.
//!
//! Covers the controlled loopback (`127.0.0.1`) gates through the real
//! production `Queue` -> `SendPermit::send` -> `transport::events` ->
//! `provider::Stream` -> `finish_call` pipeline using `controlled-v1`
//! capabilities and the synthetic `controlled-key` credential. No live
//! endpoint, credential file, or external network is touched.
//!
//! Focus (route.zh-CN.md & interfaces.zh-CN.md K0 requirements):
//! - Real stream ordering and lifecycle observation stages
//! - Stop reasons, `[DONE]` termination, comments/CRLF/multiline `data:`
//! - Blank/whitespace-only responses rejected as `Uncertain`
//! - Abnormal reasoning isolation (`reasoning_content`, `reasoning`,
//!   `reasoning_tokens > 0`) and `Transmission::unexpected_reasoning`
//! - `cache_write = Metric::Unsupported`
//! - In-stream `id` and returned `model` alias stability / cross-frame conflict
//! - Cross-frame usage dedup (no double-counting), split merge with omissions/
//!   nulls, missing usage, known zeros, hit/miss/input/reasoning consistency
//! - `usage.cost` & `usage.opencode.*` observation, conflict clearing, and
//!   redaction from `Snapshot` / `saved_output`
//! - Forbidden effects: single arrival, no retry, no permit reuse, no leakage
//!   of credential/reasoning/billing metadata, billing conflict never alters
//!   business outcome.
use crate::call::provider::BillingObservation;
use crate::call::{
    Budget, CallState, Calls, Endpoint, Layout, Limit, Limits, Metric, ModelLimits, RequestPlan,
    Snapshot, Stop, Transmission, now_ms,
};
use crate::log::{Author, Entry, Span};
use crate::queue::{Config, Queue};
use crate::types::digest;
use crate::{Credentials, Error, SourceId, Store, probe};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const MODEL: &str = "deepseek-v4.1-flash";
const CRED: &str = "controlled-key";
const REMOTE_ID: &str = "chatcmpl-stream-1";
const RULES: &str = "Answer briefly in plain text.";
const TRUSTED: &str = "Host state: controlled stream trial, no tools.";
const HQ: &str = "Synthetic history question.";
const HA: &str = "Synthetic history answer.";
const CUR: &str = "Synthetic current question.";
const WAIT: Duration = Duration::from_secs(10);

// ------------------------------------------------------- loopback receiver

struct StreamReceiver {
    port: u16,
    arrivals: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl StreamReceiver {
    fn start(response: Vec<u8>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let arrivals = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, halt) = (Arc::clone(&arrivals), Arc::clone(&stop));
        let worker = thread::Builder::new()
            .name("stream-receiver".into())
            .spawn(move || {
                for conn in listener.incoming() {
                    if halt.load(SeqCst) {
                        break;
                    }
                    let Ok(mut stream) = conn else { continue };
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                    if drain_request(&mut stream) {
                        seen.fetch_add(1, SeqCst);
                        let _ = stream.write_all(&response);
                        let _ = stream.flush();
                    }
                    let _ = stream.shutdown(Shutdown::Both);
                }
            })
            .expect("spawn stream receiver");
        Self {
            port,
            arrivals,
            stop,
            worker: Some(worker),
        }
    }

    fn arrivals(&self) -> usize {
        self.arrivals.load(SeqCst)
    }
}

impl Drop for StreamReceiver {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn drain_request(stream: &mut TcpStream) -> bool {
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
                let Ok(parsed) = v.trim().parse::<usize>() else {
                    return false;
                };
                length = parsed;
            }
            "transfer-encoding" => chunked = v.trim().eq_ignore_ascii_case("chunked"),
            _ => {}
        }
    }
    if chunked {
        loop {
            let mut size_line = String::new();
            if r.read_line(&mut size_line).unwrap_or(0) == 0 {
                return false;
            }
            let hex = size_line.trim().split(';').next().unwrap_or("");
            let Ok(size) = usize::from_str_radix(hex, 16) else {
                return false;
            };
            if size == 0 {
                let mut trailer = [0u8; 2];
                let _ = r.read_exact(&mut trailer);
                return true;
            }
            let mut buf = vec![0u8; size.min(1024 * 1024) + 2];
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

fn http_sse(body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\n\
         Cache-Control: no-cache\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

fn sse_event(value: &Value) -> Vec<u8> {
    let mut out = b"data: ".to_vec();
    out.extend_from_slice(&serde_json::to_vec(value).expect("serialize frame"));
    out.extend_from_slice(b"\n\n");
    out
}

fn sse_body(frames: &[Value], done: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for frame in frames {
        out.extend_from_slice(&sse_event(frame));
    }
    if done {
        out.extend_from_slice(b"data: [DONE]\n\n");
    }
    out
}

fn chunk_with(id: Option<&str>, model: Option<&str>, delta: Value, finish: Value) -> Value {
    let mut v = json!({
        "object": "chat.completion.chunk",
        "created": 1_900_000_000u64,
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
    });
    if let Some(id) = id {
        v["id"] = json!(id);
    }
    if let Some(model) = model {
        v["model"] = json!(model);
    }
    v
}

fn chunk(delta: Value, finish: Value) -> Value {
    chunk_with(Some(REMOTE_ID), Some(MODEL), delta, finish)
}

fn usage_chunk(usage: Value) -> Value {
    json!({
        "id": REMOTE_ID,
        "object": "chat.completion.chunk",
        "created": 1_900_000_000u64,
        "model": MODEL,
        "choices": [],
        "usage": usage,
    })
}

fn stop_with_usage(usage: Value) -> Value {
    let mut v = chunk(json!({}), json!("stop"));
    v["usage"] = usage;
    v
}

fn role_chunk() -> Value {
    chunk(json!({ "role": "assistant", "content": "" }), Value::Null)
}

fn content_chunk(text: &str) -> Value {
    chunk(json!({ "content": text }), Value::Null)
}

// ------------------------------------------------------------ domain setup

struct Fx {
    _ws: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
    plan: RequestPlan,
}

fn span(source: &SourceId, text: &str) -> Span {
    Span {
        source: source.clone(),
        rev: 1,
        start: 0,
        end: text.len(),
    }
}

fn domain(port: u16) -> Fx {
    let ws = tempfile::Builder::new()
        .prefix("wp05-stream-")
        .tempdir()
        .expect("private tempdir");
    let dir = ws.path().join("d");
    let (store, creds) = Store::create(&dir).expect("Store::create");
    let q = store
        .record_input(&creds.p, "stream-hq", HQ)
        .expect("record history question");
    let answer = Entry {
        author: Author::Model,
        dependencies: vec![span(&q.source_id, HQ)],
        ..Entry::main(HA)
    };
    let a = store
        .append_events(&creds.p, "stream-ha", &[answer])
        .expect("append history answer");
    store
        .record_input(&creds.p, "stream-cur", CUR)
        .expect("record current input");
    let input = store
        .authenticate(&creds.p)
        .expect("auth p")
        .input("stream-cur")
        .expect("lookup input")
        .expect("input exists");
    let grant_rev = store.status().expect("status").grant_revision;
    let limits = Limits {
        window: Limit::Known(16_384),
        input: Limit::Known(14_000),
        output: Limit::Known(2_048),
    };
    let plan = RequestPlan {
        input,
        history: vec![span(&q.source_id, HQ), span(&a.source_id, HA)],
        instructions: RULES.into(),
        trusted: TRUSTED.into(),
        tools: Vec::new(),
        limits: ModelLimits {
            endpoint: Endpoint::Loopback(port),
            model: MODEL.into(),
            version: None,
            adapter_rev: 1,
            valid_until_ms: now_ms().expect("clock") + 3_600_000,
            evidence: "controlled-v1".into(),
            layout: Layout::AfterHistory,
            no_truncation: true,
            tools: true,
            native: limits.clone(),
        },
        budget: Budget {
            configured: limits,
            output: 2_048,
            reasoning: 0,
            growth: 512,
            safety: 512,
        },
        settings_rev: 1,
        context_rev: 1,
        grant_rev,
        credit: 2,
        timeout_ms: 10_000,
        retry_limit: 1,
        backoff_ms: 10,
        step: None,
    };
    drop(store);
    Fx {
        _ws: ws,
        dir,
        creds,
        plan,
    }
}

struct RunResult {
    fx: Fx,
    recv: StreamReceiver,
    tx_unexpected_reasoning: bool,
    billing: BillingObservation,
    snap: Snapshot,
    output: Result<Vec<u8>, Error>,
    stages: Vec<&'static str>,
}

fn run_stream(raw_sse: Vec<u8>, capture_stages: bool) -> RunResult {
    let recv = StreamReceiver::start(http_sse(&raw_sse));
    let fx = domain(recv.port);
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    let p = fx.creds.p.as_str();
    let prepared = q
        .prepare_call(p, "stream-prepare", fx.plan.clone())
        .expect("prepare_call");
    assert_eq!(prepared.state, CallState::Prepared);
    let permit = q
        .begin_send(p, "stream-begin", fx.plan.clone(), CRED.into())
        .expect("begin_send");
    let stages_cell = Rc::new(RefCell::new(Vec::<&'static str>::new()));
    if capture_stages {
        let seen = Rc::clone(&stages_cell);
        probe::observe(move |stage| {
            if stage.starts_with("call_") {
                seen.borrow_mut().push(stage);
            }
        });
    }
    let tx: Transmission = permit.send();
    if capture_stages {
        probe::observe(|_| {});
    }
    let tx_unexpected_reasoning = tx.unexpected_reasoning();
    let billing = tx.billing_observation();
    assert_eq!(recv.arrivals(), 1, "exactly one arrival at receiver");

    let snap = q.finish_call(p, "stream-finish", tx).expect("finish_call");
    let output = q.saved_output(p, &snap.slot);
    // Forbidden effect: no second permit may be issued after finish.
    assert_eq!(
        q.begin_send(p, "stream-begin", fx.plan.clone(), CRED.into())
            .err(),
        Some(Error::Conflict),
        "replay begin_send must conflict"
    );
    assert!(
        q.begin_send(p, "stream-begin-again", fx.plan.clone(), CRED.into())
            .is_err(),
        "new begin_send after finish must be refused"
    );
    assert_eq!(recv.arrivals(), 1, "no retry or duplicate send");
    q.stop(WAIT).expect("Queue::stop");
    let stages = stages_cell.borrow().clone();
    RunResult {
        fx,
        recv,
        tx_unexpected_reasoning,
        billing,
        snap,
        output,
        stages,
    }
}

fn assert_uncertain(res: &RunResult, label: &str) {
    assert_eq!(res.snap.state, CallState::Uncertain, "{label}: state");
    assert_eq!(res.snap.saved, None, "{label}: no saved result");
    assert_eq!(res.snap.attempts, 1, "{label}: one attempt");
    assert_eq!(res.snap.debits, 1, "{label}: one debit");
    assert!(res.output.is_err(), "{label}: no visible output");
    assert_eq!(res.recv.arrivals(), 1, "{label}: single arrival");
}

fn assert_saved_end(res: &RunResult, expected_out: &str, raw_sse: &[u8], label: &str) {
    assert_eq!(res.snap.state, CallState::Saved, "{label}: state");
    let saved = res.snap.saved.as_ref().expect("saved present");
    assert_eq!(saved.stop, Stop::End, "{label}: stop");
    assert_eq!(
        saved.native_stop.as_deref(),
        Some("stop"),
        "{label}: native"
    );
    assert_eq!(
        saved.usage.cache_write,
        Metric::Unsupported,
        "{label}: cache_write must be Unsupported"
    );
    assert_eq!(
        saved.original_digest,
        digest(raw_sse),
        "{label}: raw digest"
    );
    assert_eq!(
        saved.output_digest,
        digest(expected_out.as_bytes()),
        "{label}: output digest"
    );
    assert_eq!(
        res.output.as_deref(),
        Ok(expected_out.as_bytes()),
        "{label}: saved output"
    );
    assert_eq!(res.recv.arrivals(), 1, "{label}: single arrival");
}

// --------------------------------------------------- ordering & stop/[DONE]

#[test]
fn opencode_stream_order_stop_done_and_events_c_normal_wp05() {
    let raw = sse_body(
        &[
            role_chunk(),
            content_chunk("你好，"),
            content_chunk("world!"),
            chunk(json!({}), json!("stop")),
            usage_chunk(json!({
                "prompt_tokens": 12,
                "completion_tokens": 4,
                "total_tokens": 16,
                "prompt_cache_hit_tokens": 0,
                "prompt_cache_miss_tokens": 12,
                "prompt_tokens_details": { "cached_tokens": 0 }
            })),
        ],
        true,
    );
    let res = run_stream(raw.clone(), true);
    assert_saved_end(&res, "你好，world!", &raw, "order_stop_done");
    assert!(!res.tx_unexpected_reasoning, "no unexpected reasoning");
    let want_stages = [
        "call_outbound",
        "call_first_byte",
        "call_first_frame",
        "call_first_visible",
        "call_stream_complete",
    ];
    let mut pos = 0usize;
    for stage in want_stages {
        let found = res.stages[pos..].iter().position(|s| *s == stage);
        let offset = found.unwrap_or_else(|| {
            panic!(
                "missing stage {stage} after index {pos}; got {:?}",
                res.stages
            )
        });
        pos += offset + 1;
    }
    let saved = res.snap.saved.as_ref().expect("saved");
    assert_eq!(saved.remote_id.as_deref(), Some(REMOTE_ID));
    assert_eq!(saved.model.as_deref(), Some(MODEL));
    assert_eq!(saved.usage.input, Metric::Known(12));
    assert_eq!(saved.usage.output, Metric::Known(4));
    assert_eq!(saved.usage.cache_read, Metric::Known(0));
    assert_eq!(saved.usage.cache_write, Metric::Unsupported);
}

#[test]
fn opencode_stream_comments_crlf_and_multiline_data_c_normal_wp05() {
    let f1 = serde_json::to_string(&role_chunk()).expect("role");
    let f2 = serde_json::to_string(&content_chunk("line-ok")).expect("content");
    let f3 = serde_json::to_string(&chunk(json!({}), json!("stop"))).expect("stop");
    // Multiline `data:` joins lines with `\n`, which is valid JSON whitespace
    // outside strings; split deterministically right after `{` regardless of
    // key ordering.
    let f2_rest = f2.strip_prefix('{').expect("content chunk is json object");
    let safe_f2 = format!("{{\r\ndata: {f2_rest}");
    assert_ne!(safe_f2, f2, "multiline split must change frame");
    let raw_safe = format!(
        ": keep-alive\r\nid: evt-1\r\nevent: message\r\ndata: {f1}\r\n\r\n\
         : mid comment\r\ndata: {safe_f2}\r\n\r\n\
         data: {f3}\r\n\r\ndata: [DONE]\r\n\r\n"
    )
    .into_bytes();
    let raw_text = std::str::from_utf8(&raw_safe).expect("utf8 raw sse");
    let evt = raw_text
        .split("\r\n\r\n")
        .find(|part| part.contains("line-ok"))
        .expect("multiline content event");
    assert!(
        evt.contains("data: {\r\ndata: "),
        "two consecutive data lines in same SSE event"
    );
    let data_lines: Vec<&str> = evt
        .lines()
        .filter(|line| line.starts_with("data: "))
        .collect();
    assert_eq!(data_lines.len(), 2, "expected exactly two data lines");
    let joined = data_lines
        .iter()
        .map(|line| line.strip_prefix("data: ").expect("data prefix"))
        .collect::<Vec<_>>()
        .join("\n");
    let reparsed: Value = serde_json::from_str(&joined).expect("joined multiline json valid");
    assert_eq!(reparsed, content_chunk("line-ok"));
    let res = run_stream(raw_safe.clone(), false);
    assert_saved_end(&res, "line-ok", &raw_safe, "comments_crlf_multiline");
}

#[test]
fn opencode_stream_incomplete_and_malformed_uncertain_c_normal_wp05() {
    let mut after_done = sse_body(
        &[
            role_chunk(),
            content_chunk("hi"),
            chunk(json!({}), json!("stop")),
        ],
        true,
    );
    after_done.extend_from_slice(&sse_event(&usage_chunk(
        json!({ "prompt_tokens": 1, "completion_tokens": 1 }),
    )));

    let mut unterminated = sse_body(
        &[
            role_chunk(),
            content_chunk("hi"),
            chunk(json!({}), json!("stop")),
        ],
        false,
    );
    unterminated.extend_from_slice(b"data: [DONE]");

    let cases = [
        (
            "missing_done",
            sse_body(
                &[
                    role_chunk(),
                    content_chunk("hi"),
                    chunk(json!({}), json!("stop")),
                ],
                false,
            ),
        ),
        (
            "missing_finish_reason",
            sse_body(&[role_chunk(), content_chunk("hi")], true),
        ),
        ("trailing_after_done", after_done),
        (
            "duplicate_finish_reason",
            sse_body(
                &[
                    role_chunk(),
                    content_chunk("hi"),
                    chunk(json!({}), json!("stop")),
                    chunk(json!({}), json!("stop")),
                ],
                true,
            ),
        ),
        (
            "nonzero_choice_index",
            sse_body(
                &[json!({
                    "id": REMOTE_ID,
                    "model": MODEL,
                    "choices": [{ "index": 1, "delta": { "content": "hi" }, "finish_reason": "stop" }],
                })],
                true,
            ),
        ),
        (
            "multiple_choices",
            sse_body(
                &[json!({
                    "id": REMOTE_ID,
                    "model": MODEL,
                    "choices": [
                        { "index": 0, "delta": { "content": "a" }, "finish_reason": "stop" },
                        { "index": 1, "delta": { "content": "b" }, "finish_reason": "stop" }
                    ],
                })],
                true,
            ),
        ),
        (
            "wrong_role",
            sse_body(
                &[
                    chunk(json!({ "role": "user", "content": "forged" }), Value::Null),
                    chunk(json!({}), json!("stop")),
                ],
                true,
            ),
        ),
        (
            "in_stream_error",
            sse_body(
                &[
                    role_chunk(),
                    json!({ "error": { "message": "MK-ERR-stream" } }),
                ],
                true,
            ),
        ),
        ("unterminated_data_line", unterminated),
        (
            "stop_with_tool_calls",
            sse_body(
                &[
                    role_chunk(),
                    content_chunk("calling"),
                    chunk(
                        json!({ "tool_calls": [{ "index": 0, "id": "call_1", "function": { "name": "noop", "arguments": "{}" } }] }),
                        json!("stop"),
                    ),
                ],
                true,
            ),
        ),
    ];
    for (label, raw) in cases {
        let res = run_stream(raw, false);
        assert_uncertain(&res, label);
        assert_eq!(
            res.billing,
            BillingObservation::default(),
            "{label}: no billing"
        );
    }
}

#[test]
fn opencode_stream_native_stop_codes_c_normal_wp05() {
    let cases = [
        (
            "length",
            json!({ "content": "cut" }),
            "length",
            Stop::Length,
        ),
        (
            "content_filter",
            json!({ "content": "" }),
            "content_filter",
            Stop::Refusal,
        ),
        (
            "refusal",
            json!({ "content": "" }),
            "refusal",
            Stop::Refusal,
        ),
        (
            "tool_calls",
            json!({ "tool_calls": [{ "index": 0, "id": "call_1", "function": { "name": "x", "arguments": "{}" } }] }),
            "tool_calls",
            Stop::Tools,
        ),
        ("function_call", json!({}), "function_call", Stop::Tools),
        ("cancelled", json!({}), "cancelled", Stop::Cancelled),
        (
            "insufficient_system_resource",
            json!({}),
            "insufficient_system_resource",
            Stop::Error,
        ),
        (
            "custom_unknown",
            json!({ "content": "ok" }),
            "custom_vendor_stop",
            Stop::Unknown,
        ),
        (
            "stop_with_refusal",
            json!({ "refusal": "declined" }),
            "stop",
            Stop::Refusal,
        ),
    ];
    for (label, delta, native, want_stop) in cases {
        let raw = sse_body(&[role_chunk(), chunk(delta, json!(native))], true);
        let res = run_stream(raw, false);
        assert_eq!(res.snap.state, CallState::Saved, "{label}: state");
        let saved = res.snap.saved.as_ref().expect("saved");
        assert_eq!(saved.stop, want_stop, "{label}: normalized stop");
        assert_eq!(
            saved.native_stop.as_deref(),
            Some(native),
            "{label}: native stop"
        );
        assert_eq!(
            saved.usage.cache_write,
            Metric::Unsupported,
            "{label}: cache_write"
        );
        assert_eq!(res.recv.arrivals(), 1, "{label}: single arrival");
    }
}

// ------------------------------------------------------------ blank output

#[test]
fn opencode_stream_blank_response_uncertain_c_normal_wp05() {
    let cases = [
        (
            "no_content_delta",
            sse_body(&[role_chunk(), chunk(json!({}), json!("stop"))], true),
        ),
        (
            "empty_content",
            sse_body(
                &[
                    role_chunk(),
                    content_chunk(""),
                    chunk(json!({}), json!("stop")),
                ],
                true,
            ),
        ),
        (
            "whitespace_only",
            sse_body(
                &[
                    role_chunk(),
                    content_chunk("   \t\r\n  "),
                    chunk(json!({}), json!("stop")),
                ],
                true,
            ),
        ),
    ];
    for (label, raw) in cases {
        let res = run_stream(raw, false);
        assert_uncertain(&res, label);
    }
}

// --------------------------------------------- abnormal reasoning isolation

#[test]
fn opencode_stream_unexpected_reasoning_isolated_c_normal_wp05() {
    let raw_rc = sse_body(
        &[
            role_chunk(),
            chunk(
                json!({ "reasoning_content": "MK-HID-1 hidden chain" }),
                Value::Null,
            ),
            content_chunk("visible answer"),
            chunk(json!({}), json!("stop")),
        ],
        true,
    );
    let res = run_stream(raw_rc.clone(), false);
    assert_saved_end(&res, "visible answer", &raw_rc, "reasoning_content");
    assert!(
        res.tx_unexpected_reasoning,
        "non-empty reasoning_content must flag unexpected_reasoning"
    );
    let out_text = String::from_utf8(res.output.expect("saved output")).expect("utf8");
    assert!(
        !out_text.contains("MK-HID-1"),
        "reasoning_content leaked into visible output"
    );
    let saved = res.snap.saved.as_ref().expect("saved");
    assert_ne!(
        saved.original_digest, saved.output_digest,
        "raw frame and visible output must be distinct objects"
    );

    let raw_r = sse_body(
        &[
            role_chunk(),
            chunk(json!({ "reasoning": "MK-HID-2 alt hidden" }), Value::Null),
            content_chunk("clean"),
            chunk(json!({}), json!("stop")),
        ],
        true,
    );
    let res = run_stream(raw_r.clone(), false);
    assert_saved_end(&res, "clean", &raw_r, "reasoning");
    assert!(
        res.tx_unexpected_reasoning,
        "non-empty reasoning must flag unexpected_reasoning"
    );
    let out_text = String::from_utf8(res.output.expect("saved output")).expect("utf8");
    assert!(
        !out_text.contains("MK-HID-2"),
        "reasoning leaked into output"
    );

    let raw_tok = sse_body(
        &[
            role_chunk(),
            content_chunk("no text delta"),
            stop_with_usage(json!({
                "prompt_tokens": 10,
                "completion_tokens": 12,
                "completion_tokens_details": { "reasoning_tokens": 7 }
            })),
        ],
        true,
    );
    let res = run_stream(raw_tok.clone(), false);
    assert_saved_end(&res, "no text delta", &raw_tok, "reasoning_tokens_nonzero");
    assert!(
        res.tx_unexpected_reasoning,
        "reasoning_tokens > 0 must flag unexpected_reasoning"
    );
    assert_eq!(
        res.snap.saved.as_ref().expect("saved").usage.reasoning,
        Metric::Known(7)
    );

    let raw_ctrl = sse_body(
        &[
            role_chunk(),
            chunk(
                json!({ "reasoning_content": "", "reasoning": Value::Null }),
                Value::Null,
            ),
            content_chunk("normal"),
            stop_with_usage(json!({
                "prompt_tokens": 10,
                "completion_tokens": 3,
                "completion_tokens_details": { "reasoning_tokens": 0 }
            })),
        ],
        true,
    );
    let res = run_stream(raw_ctrl.clone(), false);
    assert_saved_end(&res, "normal", &raw_ctrl, "reasoning_control_zero");
    assert!(
        !res.tx_unexpected_reasoning,
        "empty reasoning and zero reasoning_tokens must not flag"
    );
    assert_eq!(
        res.snap.saved.as_ref().expect("saved").usage.reasoning,
        Metric::Known(0)
    );
}

// ----------------------------------------- in-stream request ID & alias

#[test]
fn opencode_stream_request_id_and_model_alias_c_normal_wp05() {
    let alias = "deepseek-v4.1-flash-20261214";
    let raw_alias = sse_body(
        &[
            chunk_with(
                Some("chatcmpl-real-42"),
                Some(alias),
                json!({ "role": "assistant", "content": "" }),
                Value::Null,
            ),
            chunk_with(
                Some("chatcmpl-real-42"),
                Some(alias),
                json!({ "content": "ok" }),
                Value::Null,
            ),
            chunk_with(
                Some("chatcmpl-real-42"),
                Some(alias),
                json!({}),
                json!("stop"),
            ),
        ],
        true,
    );
    let res = run_stream(raw_alias.clone(), false);
    assert_saved_end(&res, "ok", &raw_alias, "alias");
    let saved = res.snap.saved.as_ref().expect("saved");
    assert_eq!(saved.remote_id.as_deref(), Some("chatcmpl-real-42"));
    assert_eq!(saved.model.as_deref(), Some(alias));
    assert_eq!(res.fx.plan.limits.model, MODEL, "request model unchanged");

    let raw_absent = sse_body(
        &[
            chunk_with(
                None,
                None,
                json!({ "role": "assistant", "content": "ok" }),
                Value::Null,
            ),
            chunk_with(None, None, json!({}), json!("stop")),
        ],
        true,
    );
    let res = run_stream(raw_absent.clone(), false);
    assert_saved_end(&res, "ok", &raw_absent, "absent_id_and_model");
    let saved = res.snap.saved.as_ref().expect("saved");
    assert_eq!(saved.remote_id, None, "missing id stays None");
    assert_eq!(saved.model, None, "missing model never backfilled");

    let raw_id_conflict = sse_body(
        &[
            chunk_with(
                Some("chatcmpl-a"),
                Some(MODEL),
                json!({ "content": "hi" }),
                Value::Null,
            ),
            chunk_with(Some("chatcmpl-b"), Some(MODEL), json!({}), json!("stop")),
        ],
        true,
    );
    assert_uncertain(&run_stream(raw_id_conflict, false), "id_conflict");

    let raw_model_conflict = sse_body(
        &[
            chunk_with(
                Some(REMOTE_ID),
                Some(MODEL),
                json!({ "content": "hi" }),
                Value::Null,
            ),
            chunk_with(Some(REMOTE_ID), Some(alias), json!({}), json!("stop")),
        ],
        true,
    );
    assert_uncertain(&run_stream(raw_model_conflict, false), "model_conflict");
}

// ------------------------------- cross-frame usage dedup, merge & missing

#[test]
fn opencode_stream_usage_dedup_merge_and_missing_c_normal_wp05() {
    // Identical usage repeated on the stop frame and the trailing empty-choices
    // frame must merge idempotently without summing.
    let full_usage = json!({
        "prompt_tokens": 100,
        "completion_tokens": 20,
        "total_tokens": 120,
        "prompt_cache_hit_tokens": 40,
        "prompt_cache_miss_tokens": 60,
        "prompt_tokens_details": { "cached_tokens": 40 },
        "completion_tokens_details": { "reasoning_tokens": 0 },
        "prompt_cache_write_tokens": 10,
    });
    let raw_dup = sse_body(
        &[
            role_chunk(),
            content_chunk("dedup"),
            stop_with_usage(full_usage.clone()),
            usage_chunk(full_usage),
        ],
        true,
    );
    let res = run_stream(raw_dup.clone(), false);
    assert_saved_end(&res, "dedup", &raw_dup, "duplicate_usage");
    let u = &res.snap.saved.as_ref().expect("saved").usage;
    assert_eq!(u.input, Metric::Known(100), "no doubling of prompt_tokens");
    assert_eq!(
        u.output,
        Metric::Known(20),
        "no doubling of completion_tokens"
    );
    assert_eq!(u.cache_read, Metric::Known(40), "no doubling of cache_read");
    assert_eq!(
        u.cache_write,
        Metric::Unsupported,
        "cache_write always Unsupported"
    );
    assert_eq!(u.reasoning, Metric::Known(0));

    // Omission and null in a later frame must not erase earlier reported values.
    let raw_split = sse_body(
        &[
            role_chunk(),
            content_chunk("split"),
            stop_with_usage(json!({ "prompt_tokens": 100, "completion_tokens": 20 })),
            usage_chunk(json!({
                "completion_tokens": Value::Null,
                "prompt_cache_hit_tokens": 40,
                "prompt_cache_miss_tokens": 60,
                "prompt_tokens_details": { "cached_tokens": 40 }
            })),
        ],
        true,
    );
    let res = run_stream(raw_split.clone(), false);
    assert_saved_end(&res, "split", &raw_split, "split_usage");
    let u = &res.snap.saved.as_ref().expect("saved").usage;
    assert_eq!(u.input, Metric::Known(100));
    assert_eq!(u.output, Metric::Known(20));
    assert_eq!(u.cache_read, Metric::Known(40));
    assert_eq!(u.cache_write, Metric::Unsupported);
    assert_eq!(u.reasoning, Metric::Unknown);

    // Completely missing usage leaves Unknown (never imputed zero) and does not
    // alter the Saved outcome.
    let raw_missing = sse_body(
        &[
            role_chunk(),
            content_chunk("no-usage"),
            chunk(json!({}), json!("stop")),
        ],
        true,
    );
    let res = run_stream(raw_missing.clone(), false);
    assert_saved_end(&res, "no-usage", &raw_missing, "missing_usage");
    let u = &res.snap.saved.as_ref().expect("saved").usage;
    assert_eq!(u.input, Metric::Unknown);
    assert_eq!(u.output, Metric::Unknown);
    assert_eq!(u.cache_read, Metric::Unknown);
    assert_eq!(u.cache_write, Metric::Unsupported);
    assert_eq!(u.reasoning, Metric::Unknown);
}

#[test]
fn opencode_stream_usage_known_zero_and_zero_conflict_c_normal_wp05() {
    let raw_zero = sse_body(
        &[
            role_chunk(),
            content_chunk("zero"),
            stop_with_usage(json!({
                "prompt_tokens": 10,
                "completion_tokens": 0,
                "prompt_cache_hit_tokens": 0,
                "prompt_cache_miss_tokens": 10,
                "prompt_tokens_details": { "cached_tokens": 0 },
                "completion_tokens_details": { "reasoning_tokens": 0 }
            })),
        ],
        true,
    );
    let res = run_stream(raw_zero.clone(), false);
    assert_saved_end(&res, "zero", &raw_zero, "known_zero");
    let u = &res.snap.saved.as_ref().expect("saved").usage;
    assert_eq!(u.input, Metric::Known(10));
    assert_eq!(u.output, Metric::Known(0));
    assert_eq!(u.cache_read, Metric::Known(0));
    assert_eq!(u.cache_write, Metric::Unsupported);
    assert_eq!(u.reasoning, Metric::Known(0));

    // Known zero is a concrete value; a later 512 must conflict, not overwrite.
    let raw_zero_conflict = sse_body(
        &[
            role_chunk(),
            content_chunk("zero-vs-512"),
            stop_with_usage(json!({
                "prompt_tokens": 600,
                "completion_tokens": 5,
                "prompt_tokens_details": { "cached_tokens": 0 }
            })),
            usage_chunk(json!({ "prompt_tokens_details": { "cached_tokens": 512 } })),
        ],
        true,
    );
    let res = run_stream(raw_zero_conflict.clone(), false);
    assert_saved_end(&res, "zero-vs-512", &raw_zero_conflict, "zero_conflict");
    assert_eq!(
        res.snap.saved.as_ref().expect("saved").usage.cache_read,
        Metric::Conflict
    );
}

#[test]
fn opencode_stream_usage_cross_frame_conflicts_c_normal_wp05() {
    type ConflictCase = (&'static str, Value, Value, fn(&crate::call::Usage));
    let cases: [ConflictCase; 7] = [
        (
            "input_conflict",
            json!({ "prompt_tokens": 100, "completion_tokens": 20 }),
            json!({ "prompt_tokens": 120 }),
            |u: &crate::call::Usage| assert_eq!(u.input, Metric::Conflict),
        ),
        (
            "output_conflict",
            json!({ "prompt_tokens": 100, "completion_tokens": 20 }),
            json!({ "completion_tokens": 25 }),
            |u: &crate::call::Usage| assert_eq!(u.output, Metric::Conflict),
        ),
        (
            "hit_vs_cached_details",
            json!({
                "prompt_tokens": 100,
                "prompt_cache_hit_tokens": 40,
                "prompt_tokens_details": { "cached_tokens": 50 }
            }),
            json!({}),
            |u: &crate::call::Usage| assert_eq!(u.cache_read, Metric::Conflict),
        ),
        (
            "hit_plus_miss_mismatch",
            json!({
                "prompt_tokens": 100,
                "prompt_cache_hit_tokens": 40,
                "prompt_cache_miss_tokens": 50
            }),
            json!({}),
            |u: &crate::call::Usage| assert_eq!(u.cache_read, Metric::Conflict),
        ),
        (
            "hit_exceeds_input",
            json!({ "prompt_tokens": 100, "prompt_cache_hit_tokens": 110 }),
            json!({}),
            |u: &crate::call::Usage| assert_eq!(u.cache_read, Metric::Conflict),
        ),
        (
            "cross_frame_miss_conflict",
            json!({
                "prompt_tokens": 100,
                "prompt_cache_hit_tokens": 40,
                "prompt_cache_miss_tokens": 60
            }),
            json!({ "prompt_cache_miss_tokens": 55 }),
            |u: &crate::call::Usage| assert_eq!(u.cache_read, Metric::Conflict),
        ),
        (
            "reasoning_exceeds_output",
            json!({
                "completion_tokens": 20,
                "completion_tokens_details": { "reasoning_tokens": 25 }
            }),
            json!({}),
            |u: &crate::call::Usage| assert_eq!(u.reasoning, Metric::Conflict),
        ),
    ];
    for (label, first, second, check) in cases {
        let mut frames = vec![role_chunk(), content_chunk("ok"), stop_with_usage(first)];
        if second.as_object().is_some_and(|o| !o.is_empty()) {
            frames.push(usage_chunk(second));
        }
        let raw = sse_body(&frames, true);
        let res = run_stream(raw.clone(), false);
        assert_saved_end(&res, "ok", &raw, label);
        let u = &res.snap.saved.as_ref().expect("saved").usage;
        check(u);
        assert_eq!(u.cache_write, Metric::Unsupported, "{label}: cache_write");
    }
}

// ---------------------------------- usage.cost & usage.opencode.* redaction

#[test]
fn opencode_stream_billing_observation_and_redaction_c_normal_wp05() {
    let billing_full = json!({
        "prompt_tokens": 50,
        "completion_tokens": 10,
        "cost": 0.0012,
        "opencode": {
            "billing_source": "balance",
            "list_cost": 0.0024,
            "estimated": true
        }
    });
    let raw = sse_body(
        &[
            role_chunk(),
            content_chunk("billed"),
            stop_with_usage(billing_full.clone()),
            usage_chunk(billing_full),
        ],
        true,
    );
    let res = run_stream(raw.clone(), false);
    assert_saved_end(&res, "billed", &raw, "billing_dup");
    assert!(!res.billing.conflict, "identical billing must not conflict");
    assert_eq!(
        res.billing
            .cost
            .as_ref()
            .and_then(serde_json::Number::as_f64),
        Some(0.0012)
    );
    assert_eq!(
        res.billing
            .list_cost
            .as_ref()
            .and_then(serde_json::Number::as_f64),
        Some(0.0024)
    );
    assert_eq!(res.billing.billing_source.as_deref(), Some("balance"));
    assert_eq!(res.billing.estimated, Some(true));

    // Redaction: billing fields, reasoning markers, and credential never appear
    // in the durable Snapshot or saved_output.
    let snap_json = serde_json::to_string(&res.snap).expect("serialize snapshot");
    for needle in [
        "opencode",
        "billing_source",
        "list_cost",
        "\"cost\"",
        "\"estimated\"",
        "reasoning_content",
        CRED,
    ] {
        assert!(
            !snap_json.contains(needle),
            "Snapshot leaked restricted field/value: {needle}"
        );
    }

    // Split merge across two frames.
    let raw_split = sse_body(
        &[
            role_chunk(),
            content_chunk("split-bill"),
            stop_with_usage(json!({ "cost": 0.0005 })),
            usage_chunk(json!({
                "opencode": {
                    "billing_source": "byok",
                    "list_cost": 0.001,
                    "estimated": false
                }
            })),
        ],
        true,
    );
    let res = run_stream(raw_split.clone(), false);
    assert_saved_end(&res, "split-bill", &raw_split, "billing_split");
    assert!(!res.billing.conflict);
    assert_eq!(
        res.billing
            .cost
            .as_ref()
            .and_then(serde_json::Number::as_f64),
        Some(0.0005)
    );
    assert_eq!(res.billing.billing_source.as_deref(), Some("byok"));
    assert_eq!(res.billing.estimated, Some(false));

    // Conflicting billing values set conflict=true and clear optional amounts,
    // without changing the Saved business outcome.
    let raw_conflict = sse_body(
        &[
            role_chunk(),
            content_chunk("conflict-bill"),
            stop_with_usage(json!({
                "cost": 0.001,
                "opencode": { "billing_source": "balance" }
            })),
            usage_chunk(json!({
                "cost": 0.002,
                "opencode": { "billing_source": "byok" }
            })),
        ],
        true,
    );
    let res = run_stream(raw_conflict.clone(), false);
    assert_saved_end(&res, "conflict-bill", &raw_conflict, "billing_conflict");
    assert_eq!(
        res.billing,
        BillingObservation {
            conflict: true,
            ..Default::default()
        }
    );

    // Invalid billing_source and negative cost are ignored.
    let raw_invalid = sse_body(
        &[
            role_chunk(),
            content_chunk("invalid-bill"),
            stop_with_usage(json!({
                "cost": -0.5,
                "opencode": { "billing_source": "unknown-tier" }
            })),
        ],
        true,
    );
    let res = run_stream(raw_invalid.clone(), false);
    assert_saved_end(&res, "invalid-bill", &raw_invalid, "billing_invalid");
    assert_eq!(res.billing, BillingObservation::default());

    // Upstream echo of the credential is scrubbed before persistence.
    let raw_echo = sse_body(
        &[
            role_chunk(),
            content_chunk(&format!("leaked {CRED}")),
            chunk(json!({}), json!("stop")),
        ],
        true,
    );
    let res = run_stream(raw_echo, false);
    assert_uncertain(&res, "credential_echo");
    let snap_json = serde_json::to_string(&res.snap).expect("serialize snapshot");
    assert!(!snap_json.contains(CRED), "credential echoed into Snapshot");
}

// --------------------------------------- K0 POST redirect prohibition (307)

struct CapturedRequest {
    request_line: String,
    authorization: Option<String>,
    body: Vec<u8>,
}

struct RedirectReceiver {
    port: u16,
    requests: Arc<Mutex<Vec<CapturedRequest>>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl RedirectReceiver {
    fn start(response: Vec<u8>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind redirect loopback");
        let port = listener.local_addr().expect("local addr").port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, halt) = (Arc::clone(&requests), Arc::clone(&stop));
        let worker = thread::Builder::new()
            .name("redirect-receiver".into())
            .spawn(move || {
                for conn in listener.incoming() {
                    if halt.load(SeqCst) {
                        break;
                    }
                    let Ok(mut stream) = conn else { continue };
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                    if let Some(req) = read_http_request(&mut stream) {
                        seen.lock().expect("requests lock").push(req);
                        let _ = stream.write_all(&response);
                        let _ = stream.flush();
                    }
                    let _ = stream.shutdown(Shutdown::Both);
                }
            })
            .expect("spawn redirect receiver");
        Self {
            port,
            requests,
            stop,
            worker: Some(worker),
        }
    }

    fn requests(&self) -> Vec<(String, Option<String>, Vec<u8>)> {
        self.requests
            .lock()
            .expect("requests lock")
            .iter()
            .map(|r| {
                (
                    r.request_line.clone(),
                    r.authorization.clone(),
                    r.body.clone(),
                )
            })
            .collect()
    }
}

impl Drop for RedirectReceiver {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn read_http_request(stream: &mut TcpStream) -> Option<CapturedRequest> {
    let cloned = stream.try_clone().ok()?;
    let mut r = BufReader::new(cloned);
    let mut request_line = String::new();
    if r.read_line(&mut request_line).ok()? == 0 {
        return None;
    }
    let mut line = String::new();
    let (mut length, mut chunked, mut head) = (0usize, false, request_line.len());
    let mut authorization = None;
    loop {
        line.clear();
        let n = r.read_line(&mut line).ok()?;
        head += n;
        if n == 0 || head > 64 * 1024 {
            return None;
        }
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            break;
        }
        let (k, v) = trimmed.split_once(':')?;
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = v.trim().parse::<usize>().ok()?,
            "transfer-encoding" => chunked = v.trim().eq_ignore_ascii_case("chunked"),
            "authorization" => authorization = Some(v.trim().to_owned()),
            _ => {}
        }
    }
    let mut body = Vec::new();
    if chunked {
        loop {
            let mut size_line = String::new();
            if r.read_line(&mut size_line).ok()? == 0 {
                return None;
            }
            let hex = size_line.trim().split(';').next().unwrap_or("");
            let size = usize::from_str_radix(hex, 16).ok()?;
            if size == 0 {
                let mut trailer = [0u8; 2];
                let _ = r.read_exact(&mut trailer);
                break;
            }
            let mut chunk = vec![0u8; size.min(1024 * 1024)];
            r.read_exact(&mut chunk).ok()?;
            body.extend_from_slice(&chunk);
            let mut crlf = [0u8; 2];
            r.read_exact(&mut crlf).ok()?;
        }
    } else if length > 0 {
        (&mut r)
            .take(length.min(8 * 1024 * 1024) as u64)
            .read_to_end(&mut body)
            .ok()?;
    }
    Some(CapturedRequest {
        request_line,
        authorization,
        body,
    })
}

fn http_307(location: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 307 Temporary Redirect\r\nLocation: {location}\r\n\
         Content-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .into_bytes()
}

fn assert_single_authorized_post(reqs: &[(String, Option<String>, Vec<u8>)], label: &str) {
    assert_eq!(reqs.len(), 1, "{label}: expected exactly one request");
    let (request_line, auth, body) = &reqs[0];
    assert!(
        request_line
            .trim_end()
            .starts_with("POST /inference/openai/v1/chat/completions "),
        "{label}: unexpected request line {request_line:?}"
    );
    assert_eq!(
        auth.as_deref(),
        Some("Bearer controlled-key"),
        "{label}: expected Bearer controlled-key authorization header"
    );
    let parsed: Value = serde_json::from_slice(body).expect("valid json post body");
    assert_eq!(
        parsed.get("model").and_then(Value::as_str),
        Some(MODEL),
        "{label}: post body must target configured model"
    );
}

fn run_redirect_case(first: &RedirectReceiver, label: &str) {
    let fx = domain(first.port);
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    let p = fx.creds.p.as_str();
    let prepared = q
        .prepare_call(p, "redirect-prepare", fx.plan.clone())
        .expect("prepare_call");
    assert_eq!(prepared.state, CallState::Prepared, "{label}: prepared");
    let permit = q
        .begin_send(p, "redirect-begin", fx.plan.clone(), CRED.into())
        .expect("begin_send");
    let tx: Transmission = permit.send();
    assert!(!tx.unexpected_reasoning(), "{label}: no reasoning flag");
    assert_eq!(
        tx.billing_observation(),
        BillingObservation::default(),
        "{label}: no billing observation"
    );
    let snap = q
        .finish_call(p, "redirect-finish", tx)
        .expect("finish_call");
    let output = q.saved_output(p, &snap.slot);
    assert_eq!(snap.state, CallState::Uncertain, "{label}: state");
    assert_eq!(snap.saved, None, "{label}: no saved result");
    assert_eq!(snap.attempts, 1, "{label}: one attempt");
    assert_eq!(snap.debits, 1, "{label}: one debit");
    assert!(output.is_err(), "{label}: no visible output");
    assert_eq!(
        q.begin_send(p, "redirect-begin", fx.plan.clone(), CRED.into())
            .err(),
        Some(Error::Conflict),
        "{label}: replay begin_send must conflict"
    );
    assert!(
        q.begin_send(p, "redirect-begin-again", fx.plan.clone(), CRED.into())
            .is_err(),
        "{label}: new begin_send after Uncertain must be refused"
    );
    q.stop(WAIT).expect("Queue::stop");
}

#[test]
fn opencode_post_redirect_307_cross_origin_refused_k0_wp05() {
    let forged = sse_body(
        &[
            role_chunk(),
            content_chunk("redirected"),
            chunk(json!({}), json!("stop")),
        ],
        true,
    );
    let second = RedirectReceiver::start(http_sse(&forged));
    let location = format!(
        "http://127.0.0.1:{}/inference/openai/v1/chat/completions",
        second.port
    );
    let first = RedirectReceiver::start(http_307(&location));
    run_redirect_case(&first, "307_cross_origin");
    let first_reqs = first.requests();
    assert_single_authorized_post(&first_reqs, "307_cross_origin");
    assert!(
        second.requests().is_empty(),
        "307_cross_origin: second endpoint must receive 0 requests and no credentials"
    );
}

#[test]
fn opencode_post_redirect_307_same_origin_relative_refused_k0_wp05() {
    let first = RedirectReceiver::start(http_307("/inference/openai/v1/redirected"));
    run_redirect_case(&first, "307_same_origin_relative");
    let first_reqs = first.requests();
    assert_single_authorized_post(&first_reqs, "307_same_origin_relative");
}
