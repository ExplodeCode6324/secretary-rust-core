//! Shared WP06 S1 controlled fixture (docs/fix/2026-12-24-issue16-wp06/
//! cases.zh-CN.md §2, §5.1). Used by control, fields, recovery and storage.
//!
//! Business state is built only through production entries: `Store::create`,
//! `Handle::append` for the original, `Queue::main_accept` and
//! `Queue::main_claim` for the turn, and the grant administrator on a cold
//! Store for revocation. No SQL and no fabricated receipt, slot or step.
//!
//! `Peer` is an independent HTTP/1.1 listener on 127.0.0.1 only. It shares no
//! code with the production encoder, transport or SSE parser. It records each
//! request before replying, so its count is fixed when the sender returns. It
//! serves only replies the test queued; an unscripted request is recorded and
//! answered with a non-success status, never with a model response. Separate
//! processes may connect to it (SIGKILL children).
#![allow(dead_code)]

use crate::call::{Endpoint, Layout, Limit, Limits, ModelLimits};
use crate::queue::{Config, Queue};
use crate::runtime::{Settings, StepRef, TurnView};
use crate::{Credentials, Receipt, SourceId, Store, probe};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The only credential the loopback transport accepts (cfg(test)).
pub(super) const KEY: &str = "controlled-key";
pub(super) const MODEL: &str = "deepseek-v4.1-flash";
/// The fixed Main input of every claimed turn.
pub(super) const INPUT: &str = "Ask for the code";
/// The chat path the production transport posts to on loopback.
pub(super) const CHAT: &str = "/inference/openai/v1/chat/completions";
/// Queue command and read timeout.
pub(super) const WAIT: Duration = Duration::from_secs(10);
/// Upper bound for one test body; a hung product call fails the test.
pub(super) const LIMIT: Duration = Duration::from_secs(120);

const MAX_HEAD: usize = 64 * 1024;
const MAX_BODY: usize = 8 * 1024 * 1024;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `body` on its own thread and fails if it does not finish within
/// `LIMIT`. Probe observers are thread local, so install them inside `body`.
/// A timed-out body thread is abandoned; the test process still exits.
pub(super) fn bounded(name: &str, body: impl FnOnce() + Send + 'static) {
    let (tx, rx) = mpsc::channel();
    let worker = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            body();
            let _ = tx.send(());
        })
        .expect("spawn bounded test body");
    match rx.recv_timeout(LIMIT) {
        Ok(()) => worker.join().expect("bounded body"),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            if let Err(panic) = worker.join() {
                std::panic::resume_unwind(panic)
            }
        }
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("{name}: exceeded {LIMIT:?}"),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_millis()
        .try_into()
        .expect("clock in u64 ms")
}

// ------------------------------------------------------------------ domain

/// Initializes a Store at the not yet existing `path`, stores `text` as an
/// original through the owner handle and closes the Store. Returns the owner
/// token and the original's id.
pub(super) fn seed(path: &Path, text: &str) -> (String, SourceId) {
    let (creds, source) = seed_with(path, text);
    (creds.p, source)
}

/// `seed` that also returns the grant administrator and unprivileged reader.
pub(super) fn seed_with(path: &Path, text: &str) -> (Credentials, SourceId) {
    let (store, creds) = Store::create(path).expect("Store::create");
    let source = store
        .authenticate(&creds.p)
        .expect("authenticate owner")
        .append("wp06-seed-original", text, None)
        .expect("append original")
        .source_id;
    drop(store);
    (creds, source)
}

/// Regular Queue open with the default configuration.
pub(super) fn open(path: &Path) -> Queue {
    Queue::open(path, Config::default()).expect("Queue::open")
}

/// Waits until the writer has released the Store.
pub(super) fn close(q: Queue) {
    q.stop(WAIT).expect("Queue::stop");
}

/// Changes the owner's read grant on `source` through the independent grant
/// administrator on a cold Store. The Queue must be closed.
pub(super) fn set_read(path: &Path, creds: &Credentials, source: &SourceId, allow: bool) {
    let store = Store::open(path).expect("cold Store::open");
    store
        .authenticate(&creds.g)
        .expect("authenticate grant administrator")
        .set_read(source, allow)
        .expect("set_read");
}

/// Controlled loopback capability declaration (plan §S1, cases §2):
/// W=16384, I=14000, O=2048, adapter_rev 2, controlled-v2 evidence.
pub(super) fn limits(port: u16) -> ModelLimits {
    ModelLimits {
        endpoint: Endpoint::Loopback(port),
        model: MODEL.into(),
        version: None,
        adapter_rev: 2,
        valid_until_ms: now_ms() + 3_600_000,
        evidence: "controlled-v2".into(),
        layout: Layout::AfterHistory,
        no_truncation: true,
        tools: true,
        native: Limits {
            window: Limit::Known(16_384),
            input: Limit::Known(14_000),
            output: Limit::Known(2_048),
        },
    }
}

/// Default Main settings against `peer`.
pub(super) fn settings(peer: &Peer) -> Settings {
    Settings::new(limits(peer.port()))
}

/// `main.accept` of the fixed input under `<key>-accept`, bound to `source`.
pub(super) fn accept(q: &Queue, token: &str, source: &SourceId, key: &str) -> Receipt {
    q.main_accept(token, &format!("{key}-accept"), INPUT, source)
        .expect("main_accept")
}

/// Accepts the fixed input and claims it under keys prefixed by `key`.
pub(super) fn claim(
    q: &Queue,
    token: &str,
    source: &SourceId,
    key: &str,
    settings: Settings,
) -> StepRef {
    let receipt = accept(q, token, source, key);
    q.main_claim(token, &format!("{key}-claim"), &receipt.source_id, settings)
        .expect("main_claim")
}

/// Authorized turn view.
pub(super) fn turn(q: &Queue, token: &str, id: &SourceId) -> TurnView {
    q.turn(token, id).expect("Queue::turn")
}

/// An isolated domain: a private temporary directory, one original with a
/// per-run random code (multibyte included) and its own peer.
pub(super) struct Domain {
    pub dir: PathBuf,
    pub creds: Credentials,
    pub source: SourceId,
    pub text: String,
    pub peer: Peer,
    _tmp: tempfile::TempDir,
}

impl Domain {
    pub(super) fn new() -> Domain {
        let tmp = tempfile::Builder::new()
            .prefix("wp06-")
            .tempdir()
            .expect("temporary directory");
        let dir = tmp.path().join("d");
        let text = format!(
            "WP06 code {} 甲🙂Z",
            uuid::Uuid::new_v4().simple().to_string().to_uppercase()
        );
        let (creds, source) = seed_with(&dir, &text);
        Domain {
            dir,
            creds,
            source,
            text,
            peer: Peer::new(),
            _tmp: tmp,
        }
    }

    pub(super) fn token(&self) -> &str {
        &self.creds.p
    }
}

// ------------------------------------------------------------ stage probe

/// Records every probe stage emitted on the current thread, in order. The
/// optional hook runs after recording; it may act as a test-only sync point
/// but never decides anything for the code under test.
pub(super) struct Stages(Rc<RefCell<Vec<&'static str>>>);

impl Stages {
    pub(super) fn install() -> Stages {
        Stages::install_with(|_| {})
    }

    pub(super) fn install_with(hook: impl Fn(&'static str) + 'static) -> Stages {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&seen);
        probe::observe(move |stage| {
            sink.borrow_mut().push(stage);
            hook(stage);
        });
        Stages(seen)
    }

    pub(super) fn count(&self, stage: &str) -> usize {
        self.0.borrow().iter().filter(|s| **s == stage).count()
    }

    /// Actual read I/O: `runtime_read_io` is emitted immediately before
    /// `Queue::read`.
    pub(super) fn reads(&self) -> usize {
        self.count("runtime_read_io")
    }

    pub(super) fn list(&self) -> Vec<&'static str> {
        self.0.borrow().clone()
    }

    /// Index of the first occurrence of `stage` at or after `from`.
    pub(super) fn position(&self, stage: &str, from: usize) -> Option<usize> {
        self.0
            .borrow()
            .iter()
            .skip(from)
            .position(|s| *s == stage)
            .map(|i| i + from)
    }
}

// --------------------------------------------------------- scripted SSE

static RESPONSES: AtomicU64 = AtomicU64::new(0);

/// A complete Chat Completions stream: an assistant role frame, `deltas`,
/// a separate finish frame, a usage frame and `[DONE]`. `finish: None`
/// truncates after the deltas (no finish frame, no usage, no `[DONE]`).
/// Each stream carries a fresh remote id.
pub(super) fn stream(deltas: &[Value], finish: Option<&str>) -> String {
    let id = format!("chatcmpl-wp06-{}", RESPONSES.fetch_add(1, SeqCst));
    let chunk = |delta: &Value, finish: Value| {
        json!({
            "id": id,
            "object": "chat.completion.chunk",
            "created": 1_900_000_000u64,
            "model": MODEL,
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
        })
    };
    let mut frames = vec![chunk(&json!({ "role": "assistant" }), Value::Null)];
    frames.extend(deltas.iter().map(|d| chunk(d, Value::Null)));
    let complete = finish.is_some();
    if let Some(reason) = finish {
        frames.push(chunk(&json!({}), json!(reason)));
        frames.push(json!({
            "id": id,
            "object": "chat.completion.chunk",
            "created": 1_900_000_000u64,
            "model": MODEL,
            "choices": [],
            "usage": {
                "prompt_tokens": 100,
                "completion_tokens": 10,
                "total_tokens": 110,
                "prompt_cache_hit_tokens": 0,
                "prompt_cache_miss_tokens": 100,
                "prompt_tokens_details": { "cached_tokens": 0 },
            },
        }));
    }
    let mut out = String::new();
    for frame in frames {
        out.push_str("data: ");
        out.push_str(&frame.to_string());
        out.push_str("\n\n");
    }
    if complete {
        out.push_str("data: [DONE]\n\n");
    }
    out
}

/// One tool-call delta fragment at `index`. `None` fields are omitted, so a
/// continuation fragment carries only arguments.
pub(super) fn fragment(index: usize, id: Option<&str>, name: Option<&str>, args: &str) -> Value {
    let mut function = json!({ "arguments": args });
    if let Some(name) = name {
        function["name"] = json!(name);
    }
    let mut call = json!({ "index": index, "function": function });
    if let Some(id) = id {
        call["id"] = json!(id);
        call["type"] = json!("function");
    }
    json!({ "tool_calls": [call] })
}

/// A complete stream with one `log_read` call.
pub(super) fn tool(id: &str, args: &str) -> String {
    calls(&[(id, "log_read", args)])
}

/// A complete stream with ordered calls `(id, name, arguments)`.
pub(super) fn calls(list: &[(&str, &str, &str)]) -> String {
    let deltas: Vec<Value> = list
        .iter()
        .enumerate()
        .map(|(i, (id, name, args))| fragment(i, Some(id), Some(name), args))
        .collect();
    stream(&deltas, Some("tool_calls"))
}

/// A complete text answer.
pub(super) fn answer(text: &str) -> String {
    stream(&[json!({ "content": text })], Some("stop"))
}

/// The only `log_read` argument object the model must supply.
pub(super) fn ref_args(candidate: &str) -> String {
    json!({ "ref": candidate }).to_string()
}

// ------------------------------------------------------------------- peer

#[derive(Clone)]
struct Arrival {
    method: String,
    path: String,
    bearer: bool,
    body: Vec<u8>,
}

pub(super) struct Peer {
    port: u16,
    script: Arc<Mutex<VecDeque<String>>>,
    arrivals: Arc<Mutex<Vec<Arrival>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Peer {
    pub(super) fn new() -> Peer {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind controlled peer");
        let port = listener.local_addr().expect("peer address").port();
        let script: Arc<Mutex<VecDeque<String>>> = Arc::default();
        let arrivals: Arc<Mutex<Vec<Arrival>>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (queued, seen, halt) = (
            Arc::clone(&script),
            Arc::clone(&arrivals),
            Arc::clone(&stop),
        );
        let thread = std::thread::Builder::new()
            .name("wp06-peer".into())
            .spawn(move || {
                for conn in listener.incoming() {
                    if halt.load(SeqCst) {
                        break;
                    }
                    let Ok(mut stream) = conn else { continue };
                    if let Some(arrival) = read_request(&mut stream) {
                        let chat = arrival.method == "POST" && arrival.path == CHAT;
                        // Recorded before any reply byte is written.
                        lock(&seen).push(arrival);
                        let reply = if chat {
                            lock(&queued).pop_front()
                        } else {
                            None
                        };
                        let _ = stream.write_all(&response(reply.as_deref(), chat));
                        let _ = stream.flush();
                    }
                    let _ = stream.shutdown(Shutdown::Both);
                }
            })
            .expect("spawn controlled peer");
        Peer {
            port,
            script,
            arrivals,
            stop,
            thread: Some(thread),
        }
    }

    pub(super) fn port(&self) -> u16 {
        self.port
    }

    /// Queues one complete reply for the next chat request. Does not wait.
    pub(super) fn reply(&self, sse: String) {
        lock(&self.script).push_back(sse);
    }

    /// Decoded JSON bodies of all chat requests, in arrival order.
    pub(super) fn bodies(&self) -> Vec<Value> {
        lock(&self.arrivals)
            .iter()
            .filter(|a| a.method == "POST" && a.path == CHAT)
            .map(|a| serde_json::from_slice(&a.body).expect("chat request body is JSON"))
            .collect()
    }

    /// Number of chat requests received.
    pub(super) fn count(&self) -> usize {
        lock(&self.arrivals)
            .iter()
            .filter(|a| a.method == "POST" && a.path == CHAT)
            .count()
    }

    /// Whether every chat request carried exactly the controlled bearer.
    pub(super) fn authorized(&self) -> bool {
        lock(&self.arrivals)
            .iter()
            .filter(|a| a.path == CHAT)
            .all(|a| a.bearer)
    }

    /// Replies queued but not yet consumed.
    pub(super) fn pending(&self) -> usize {
        lock(&self.script).len()
    }

    /// Discards unconsumed replies so a later request cannot take them.
    pub(super) fn clear(&self) {
        lock(&self.script).clear();
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        // Wakes the blocking accept; it sends no request, so it is not recorded.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn response(reply: Option<&str>, chat: bool) -> Vec<u8> {
    let (status, mime, body) = match reply {
        Some(sse) => ("200 OK", "text/event-stream", sse.as_bytes().to_vec()),
        None if chat => (
            "503 Service Unavailable",
            "application/json",
            br#"{"error":"no scripted reply"}"#.to_vec(),
        ),
        None => (
            "404 Not Found",
            "application/json",
            br#"{"error":"not served"}"#.to_vec(),
        ),
    };
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nCache-Control: no-cache\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(&body);
    out
}

/// Minimal HTTP/1.1 request reader for Content-Length bodies, which is what
/// the production transport sends.
fn read_request(stream: &mut TcpStream) -> Option<Arrival> {
    stream.set_read_timeout(Some(WAIT)).ok()?;
    let mut r = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    if r.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let path = parts.next()?.to_owned();
    let (mut length, mut bearer, mut head) = (0usize, false, line.len());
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
            "authorization" => bearer = v.trim() == format!("Bearer {KEY}"),
            _ => {}
        }
    }
    let mut body = Vec::new();
    (&mut r)
        .take(length.min(MAX_BODY) as u64)
        .read_to_end(&mut body)
        .ok()?;
    Some(Arrival {
        method,
        path,
        bearer,
        body,
    })
}

// --------------------------------------------------------- request checks

/// Whether any JSON string in `v` (keys excluded) contains `needle`.
pub(super) fn mentions(v: &Value, needle: &str) -> bool {
    match v {
        Value::String(s) => s.contains(needle),
        Value::Array(a) => a.iter().any(|x| mentions(x, needle)),
        Value::Object(o) => o.values().any(|x| mentions(x, needle)),
        _ => false,
    }
}

pub(super) fn messages(body: &Value) -> &[Value] {
    body["messages"]
        .as_array()
        .map(Vec::as_slice)
        .expect("request messages array")
}

/// The one native pairing of call `id` in an encoded request: exactly one
/// `assistant(tool_calls)` message carries it, its results follow that
/// message contiguously and in call order, and exactly one `tool` message in
/// the whole request answers it. Returns the call entry and its result.
pub(super) fn paired(body: &Value, id: &str) -> (Value, Value) {
    let msgs = messages(body);
    let holders: Vec<usize> = msgs
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            m["role"] == "assistant"
                && m["tool_calls"]
                    .as_array()
                    .is_some_and(|c| c.iter().any(|e| e["id"] == id))
        })
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        holders.len(),
        1,
        "call {id}: assistant(tool_calls) carriers"
    );
    let at = holders[0];
    let entries = msgs[at]["tool_calls"].as_array().expect("tool_calls");
    let results: Vec<&Value> = msgs[at + 1..]
        .iter()
        .take_while(|m| m["role"] == "tool")
        .collect();
    assert_eq!(
        results.len(),
        entries.len(),
        "call {id}: contiguous results, one per call"
    );
    for (entry, result) in entries.iter().zip(&results) {
        assert_eq!(result["tool_call_id"], entry["id"], "results in call order");
    }
    let answers = msgs
        .iter()
        .filter(|m| m["role"] == "tool" && m["tool_call_id"] == id)
        .count();
    assert_eq!(answers, 1, "call {id}: tool results in the whole request");
    let i = entries.iter().position(|e| e["id"] == id).expect("entry");
    (entries[i].clone(), results[i].clone())
}

/// Number of `tool` messages in an encoded request.
pub(super) fn tool_messages(body: &Value) -> usize {
    messages(body)
        .iter()
        .filter(|m| m["role"] == "tool")
        .count()
}

/// Names that the host binds and the model must never be asked to supply
/// (fields-store host field assignment, cases §5.2 H1).
pub(super) const HOST_FIELDS: [&str; 14] = [
    "author",
    "route",
    "command_id",
    "command",
    "key",
    "principal",
    "source_id",
    "source",
    "session",
    "scope",
    "tool_key",
    "correlation",
    "owner",
    "turn",
];

/// S1 exposes exactly one tool, `log_read`, with `ref` as its only required
/// argument, optional numeric `offset`, no host-bound names and
/// `additionalProperties: false` on every object schema.
pub(super) fn log_read_only(body: &Value) {
    let tools = body["tools"].as_array().expect("tools array in request");
    assert_eq!(tools.len(), 1, "S1 exposes exactly one tool");
    let def = &tools[0];
    assert_eq!(def["type"], "function");
    assert_eq!(def["function"]["name"], "log_read");
    let params = &def["function"]["parameters"];
    assert_eq!(params["type"], "object");
    assert_eq!(params["required"], json!(["ref"]), "required arguments");
    let props = params["properties"].as_object().expect("properties");
    let mut names: Vec<&str> = props.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert!(
        names == ["ref"] || names == ["offset", "ref"],
        "log_read properties: {names:?}"
    );
    assert_eq!(props["ref"]["type"], "string");
    if let Some(offset) = props.get("offset") {
        assert!(
            offset["type"] == "integer" || offset["type"] == "number",
            "offset type: {}",
            offset["type"]
        );
    }
    for name in HOST_FIELDS {
        assert!(!props.contains_key(name), "host-bound field {name} exposed");
    }
    closed_objects(params);
}

fn closed_objects(schema: &Value) {
    if schema["type"] == "object" {
        assert_eq!(
            schema["additionalProperties"],
            json!(false),
            "object schema must set additionalProperties=false: {schema}"
        );
    }
    if let Some(props) = schema["properties"].as_object() {
        props.values().for_each(closed_objects);
    }
    if schema.get("items").is_some() {
        closed_objects(&schema["items"]);
    }
}
