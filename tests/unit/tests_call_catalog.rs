//! WP05 #14 1T controlled supplement for P1: the single authenticated
//! `GET /inference/v1/models` (route.zh-CN.md, release order 1–2, and
//! interfaces.zh-CN.md 1B). Written by the independent Claude Code test author
//! against the frozen interface before the implementation landed.
//!
//! Evidence line: the production entry `provider::fetch_capabilities` against a
//! 127.0.0.1 receiver owned by each test. Only `Endpoint::Loopback` and the
//! synthetic `controlled-key` are used. `Endpoint::OpenCode` is never fetched,
//! so nothing leaves loopback. Admission is judged by the production
//! `provider::encode`, which runs the same gate as `prepare` and `begin_send`.
//!
//! Not repeated from tests_call_wire.rs: the parser's single-point catalog
//! mutations, limit arithmetic and the POST path. Here the field rows only cover
//! conditions that file does not (stream_usage, compatibility,
//! reasoning.supported, null and wrongly typed capability objects, base_url
//! pointing to a loopback address), to show the fetch entry applies the
//! validator.
//!
//! Interface assumptions (the integrator should confirm or adjust them):
//! - `CatalogSnapshot { raw, observed_ms, limits }` and `CatalogError {
//!   Transport, Http(u16), Invalid, Unsupported }` live in `call::provider`.
//! - `Loopback(port)` maps to `http://127.0.0.1:{port}/inference/v1/models` and
//!   is accepted only with `controlled-key`, like `SendPermit::send`.
//! - `observed_ms` comes from `call::now_ms()` on the calling thread, so
//!   `set_test_time` controls it.
//! - `limits.endpoint` is the endpoint that was fetched. The catalog never
//!   rewrites the target, and a loopback snapshot can never stand in for
//!   OpenCode.
//! - Limits derived from a snapshot (evidence other than the hand-built
//!   `controlled-v1` fixture label) are admitted only by the in-process
//!   binding that OpenCode uses as well. Serialized evidence in another
//!   process does not admit.
//!
//! NOT_TESTED here: certificate and host name checks (loopback is plain HTTP),
//! the connect and global timeouts.
use crate::call::provider::{
    CatalogDiagnostic, CatalogError, CatalogSnapshot, capabilities, encode, fetch_capabilities,
    fetch_capabilities_diagnosed,
};
use crate::call::{
    Budget, CallState, Calls, Endpoint, Layout, Limit, Limits, ModelLimits, RequestPlan, Resolved,
    now_ms, set_test_time,
};
use crate::log::{Author, Entry, InputRef, Span};
use crate::queue::{Config, Queue};
use crate::tests::support::libtest_name;
use crate::types::digest;
use crate::{Credentials, Error, SourceId, Store};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const MODEL: &str = "deepseek-v4.1-flash";
const BASE_URL: &str = "https://opencode.ai/inference/openai/v1";
const PATH: &str = "/inference/v1/models";
const CREDENTIAL: &str = "controlled-key";
const TTL_MS: u64 = 600_000;
const MAX_TOKENS: u64 = 128;
const MAX_BODY: usize = 8 * 1024 * 1024;
/// Lets a late duplicate connection reach the receiver before counting.
const SETTLE: Duration = Duration::from_millis(150);

const RULES: &str = "MK-RULE-1 Answer briefly in plain text.";
const TRUSTED: &str = "MK-HOST-1 Host state: plain text only, no tools.";
const HQ: &str = "MK-HIST-Q0 Which planet is known as the red planet?";
const HA: &str = "MK-HIST-A0 Mars is known as the red planet.";
const CUR: &str = "MK-CUR-0 Which planet is the largest?";

const REPLAY: &str = "opencode_models_fetch_snapshot_replay_other_process_none_c_normal_wp05";
const ENV_ROLE: &str = "SECRETARY_WP05_CATALOG_ROLE";
const ENV_PLAN: &str = "SECRETARY_WP05_CATALOG_PLAN";
const VERDICT: &str = "WP05-CATALOG-REPLAY ";

// ---------------------------------------------------------------- receiver

enum Reply {
    Bytes(Vec<u8>),
    /// Read the request, then close without any response.
    Close,
    /// Send the first part, wait, note the clock, then send the tail.
    Split(Vec<u8>, Duration, Vec<u8>),
}

struct Hit {
    head: String,
    body: Vec<u8>,
    tail_ms: Option<u64>,
}

/// Counts every accepted connection and answers each with the same reply.
struct Receiver {
    port: u16,
    arrivals: Arc<AtomicUsize>,
    hits: Arc<Mutex<Vec<Hit>>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Receiver {
    fn start(reply: Reply) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let arrivals = Arc::new(AtomicUsize::new(0));
        let hits = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (a, h, s) = (arrivals.clone(), hits.clone(), stop.clone());
        let worker = thread::spawn(move || {
            for conn in listener.incoming() {
                if s.load(SeqCst) {
                    break;
                }
                let Ok(stream) = conn else { continue };
                a.fetch_add(1, SeqCst);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let Some(mut hit) = read_request(&stream) else {
                    continue;
                };
                let mut w = &stream;
                match &reply {
                    Reply::Bytes(bytes) => {
                        h.lock().expect("hits").push(hit);
                        let _ = w.write_all(bytes);
                    }
                    Reply::Close => h.lock().expect("hits").push(hit),
                    Reply::Split(first, pause, tail) => {
                        let _ = w.write_all(first);
                        let _ = w.flush();
                        thread::sleep(*pause);
                        hit.tail_ms = now_ms().ok();
                        h.lock().expect("hits").push(hit);
                        let _ = w.write_all(tail);
                    }
                }
                let _ = w.flush();
                let _ = stream.shutdown(Shutdown::Write);
            }
        });
        Self {
            port,
            arrivals,
            hits,
            stop,
            worker: Some(worker),
        }
    }

    fn arrivals(&self) -> usize {
        thread::sleep(SETTLE);
        self.arrivals.load(SeqCst)
    }

    fn hits(&self) -> MutexGuard<'_, Vec<Hit>> {
        self.hits.lock().expect("hits")
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(t) = self.worker.take() {
            let _ = t.join();
        }
    }
}

fn header(head: &str, name: &str) -> Vec<String> {
    head.lines()
        .skip(1)
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_owned())
        })
        .collect()
}

fn read_request(stream: &TcpStream) -> Option<Hit> {
    let mut r = BufReader::new(stream);
    let mut head = String::new();
    loop {
        let mut line = String::new();
        if r.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let end = line == "\r\n" || line == "\n";
        head.push_str(&line);
        if end {
            break;
        }
        if head.len() > 65_536 {
            return None;
        }
    }
    let mut body = Vec::new();
    if let Some(n) = header(&head, "content-length")
        .first()
        .and_then(|v| v.parse::<usize>().ok())
    {
        if n > 1 << 20 {
            return None;
        }
        body.resize(n, 0);
        r.read_exact(&mut body).ok()?;
    }
    Some(Hit {
        head,
        body,
        tail_ms: None,
    })
}

fn http(status: &str, extra: &str, body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

fn ok_json(body: &[u8]) -> Vec<u8> {
    http("200 OK", "Content-Type: application/json\r\n", body)
}

// ----------------------------------------------------------------- catalog

fn entry(id: &str) -> Value {
    json!({
        "id": id,
        "object": "model",
        "type": "chat",
        "name": "DeepSeek V4.1 Flash 1214",
        "limit": { "context": 1_000_000, "output": 384_000 },
        "modalities": { "input": ["text"], "output": ["text"] },
        "capabilities": {
            "system_updates": true,
            "reasoning": { "supported": true, "toggle": true }
        },
        "api": {
            "chat-completions": {
                "base_url": BASE_URL,
                "capabilities": { "system_updates": true, "reasoning": { "toggle": true } }
            }
        }
    })
}

/// The free variant comes first so that only the exact paid ID can match.
fn catalog() -> Value {
    json!({ "object": "list", "data": [entry("deepseek-v4.1-flash-free"), entry(MODEL)] })
}

fn target(v: &mut Value) -> &mut Value {
    &mut v["data"][1]
}

fn chat(v: &mut Value) -> &mut Value {
    &mut v["data"][1]["api"]["chat-completions"]
}

fn remove(v: &mut Value, key: &str) {
    v.as_object_mut().expect("object").remove(key);
}

/// One labelled single-point change of the complete catalog.
type Mutation = (&'static str, fn(&mut Value));

fn body(f: fn(&mut Value)) -> Vec<u8> {
    let mut v = catalog();
    f(&mut v);
    serde_json::to_vec(&v).expect("catalog bytes")
}

// ------------------------------------------------------------------- fetch

fn fetch(port: u16) -> Result<CatalogSnapshot, CatalogError> {
    fetch_capabilities(Endpoint::Loopback(port), CREDENTIAL)
}

fn fetched(port: u16, what: &str) -> CatalogSnapshot {
    match fetch(port) {
        Ok(s) => s,
        Err(e) => panic!("{what}: fetch refused: {e:?}"),
    }
}

/// The error and its Debug text must not carry the credential or a marker.
fn refused(r: Result<CatalogSnapshot, CatalogError>, what: &str, markers: &[&str]) -> CatalogError {
    let e = match r {
        Ok(_) => panic!("{what}: accepted"),
        Err(e) => e,
    };
    let shown = format!("{e:?}");
    for m in [CREDENTIAL].iter().chain(markers.iter()) {
        assert!(
            !shown.contains(*m),
            "{what}: error Debug discloses a credential or marker"
        );
    }
    e
}

/// Resets the thread-local test clock even when an assertion fails.
struct Clock;

impl Clock {
    fn at(ms: u64) -> Self {
        set_test_time(Some(ms));
        Clock
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        set_test_time(None);
    }
}

// ----------------------------------------------------------------- domain

struct Fx {
    ws: tempfile::TempDir,
    creds: Credentials,
    input: InputRef,
    history: Vec<Span>,
    grant_rev: u64,
}

fn span(source: &SourceId, text: &str) -> Span {
    Span {
        source: source.clone(),
        rev: 1,
        start: 0,
        end: text.len(),
    }
}

/// One closed synthetic pair and the current input, recorded in a real Store.
fn domain() -> Fx {
    let ws = tempfile::Builder::new()
        .prefix("wp05-catalog-")
        .tempdir()
        .expect("private workspace");
    let (store, creds) = Store::create(&ws.path().join("d")).expect("Store::create");
    let q = store
        .record_input(&creds.p, "catalog-key-q", HQ)
        .expect("record history question");
    let answer = Entry {
        text: HA.to_owned(),
        author: Author::Model,
        ..Entry::default()
    };
    let a = store
        .append_events(&creds.p, "catalog-key-a", &[answer])
        .expect("append model answer");
    store
        .record_input(&creds.p, "catalog-key-cur", CUR)
        .expect("record current input");
    let input = store
        .authenticate(&creds.p)
        .expect("authenticate owner")
        .input("catalog-key-cur")
        .expect("input lookup")
        .expect("input recorded");
    let grant_rev = store.status().expect("status").grant_revision;
    Fx {
        ws,
        creds,
        input,
        history: vec![span(&q.source_id, HQ), span(&a.source_id, HA)],
        grant_rev,
    }
}

/// The first-run shape: one closed pair, no tools, max_tokens=128,
/// credit=1, retry_limit=0. Only the limits differ between variants.
fn resolved(fx: &Fx, limits: ModelLimits) -> Resolved {
    let budget = Budget {
        configured: Limits {
            window: limits.native.window,
            input: limits.native.input,
            output: Limit::Known(MAX_TOKENS),
        },
        output: MAX_TOKENS,
        reasoning: 0,
        growth: 512,
        safety: 512,
    };
    Resolved {
        plan: RequestPlan {
            input: fx.input.clone(),
            history: fx.history.clone(),
            instructions: RULES.into(),
            trusted: TRUSTED.into(),
            tools: Vec::new(),
            limits,
            budget,
            settings_rev: 1,
            context_rev: 1,
            grant_rev: fx.grant_rev,
            credit: 1,
            timeout_ms: 120_000,
            retry_limit: 0,
            backoff_ms: 10,
            step: None,
        },
        history: vec![HQ.into(), HA.into()],
        current: CUR.into(),
    }
}

fn admitted(r: &Resolved) -> bool {
    encode(r).is_ok()
}

fn admitted_at(r: &Resolved, ms: u64) -> bool {
    let _clock = Clock::at(ms);
    encode(r).is_ok()
}

fn expect_admitted(r: &Resolved, what: &str) {
    if let Err(e) = encode(r) {
        panic!("{what}: a fresh snapshot was refused: {e:?}");
    }
}

// ------------------------------------------------------------------ normal

/// One GET with exactly one bearer header and no body. The snapshot keeps the
/// received bytes unchanged and binds them, and the clock and the target.
#[test]
fn opencode_models_fetch_get_once_none_c_normal_wp05() {
    // Pretty bytes: the snapshot must keep them, not a re-serialized copy.
    let served = serde_json::to_vec_pretty(&catalog()).expect("pretty catalog");
    let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
    let before = now_ms().expect("clock");
    let snap = fetched(recv.port, "control");
    let after = now_ms().expect("clock");

    assert_eq!(recv.arrivals(), 1, "exactly one arrival");
    {
        let hits = recv.hits();
        assert_eq!(hits.len(), 1, "one parsed request");
        let hit = &hits[0];
        let line = hit.head.lines().next().unwrap_or_default();
        assert_eq!(
            line,
            format!("GET {PATH} HTTP/1.1"),
            "method and exact path"
        );
        assert_eq!(
            header(&hit.head, "authorization"),
            [format!("Bearer {CREDENTIAL}")],
            "exactly one bearer header"
        );
        assert!(
            header(&hit.head, "content-length").iter().all(|v| v == "0")
                && header(&hit.head, "transfer-encoding").is_empty()
                && hit.body.is_empty(),
            "GET carries no body"
        );
        for name in ["cookie", "proxy-authorization"] {
            assert!(header(&hit.head, name).is_empty(), "{name} header sent");
        }
    }

    assert!(
        snap.raw == served,
        "raw is the received body, byte for byte"
    );
    assert!(
        (before..=after).contains(&snap.observed_ms),
        "observed_ms {} outside the call [{before}, {after}]",
        snap.observed_ms
    );
    let m = &snap.limits;
    assert_eq!(
        m.valid_until_ms,
        snap.observed_ms + TTL_MS,
        "ten minute local cap"
    );
    assert_eq!(
        m.endpoint,
        Endpoint::Loopback(recv.port),
        "target is the fetched endpoint"
    );
    assert_eq!(m.model, MODEL);
    assert_eq!(m.adapter_rev, 1, "adapter revision 1");
    assert_eq!(m.layout, Layout::AfterHistory);
    assert!(m.no_truncation, "bounded no-tools shape");
    assert_eq!(m.native.window, Limit::Known(1_000_000), "limit.context");
    assert_eq!(m.native.output, Limit::Known(384_000), "limit.output");
    assert!(
        matches!(m.native.input, Limit::Unbounded | Limit::Known(1_000_000)),
        "absent limit.input shares the window"
    );
    assert!(
        !m.evidence.is_empty() && m.evidence != "controlled-v1",
        "snapshot evidence is not the hand-built controlled label"
    );
    assert!(
        m.evidence.contains(&digest(&served)),
        "evidence binds the digest of the received bytes"
    );
    assert!(
        !m.evidence.contains(CREDENTIAL)
            && !snap
                .raw
                .windows(CREDENTIAL.len())
                .any(|w| w == CREDENTIAL.as_bytes()),
        "credential in the snapshot"
    );
}

// ------------------------------------------------- no redirect, no retry

/// A redirect is a first error. Neither another receiver nor the same one is
/// contacted again, so authentication never reaches a second target.
#[test]
fn opencode_models_fetch_redirect_not_followed_none_c_normal_wp05() {
    let statuses = [
        "301 Moved Permanently",
        "302 Found",
        "307 Temporary Redirect",
        "308 Permanent Redirect",
    ];
    for status in statuses {
        let sink = Receiver::start(Reply::Bytes(ok_json(&body(|_| {}))));
        let location = format!("Location: http://127.0.0.1:{}{PATH}\r\n", sink.port);
        let recv = Receiver::start(Reply::Bytes(http(status, &location, b"MK-PATH-1")));
        let e = refused(fetch(recv.port), status, &["MK-PATH-1"]);
        assert!(
            matches!(e, CatalogError::Http(300..=399) | CatalogError::Transport),
            "{status}: unexpected error kind {e:?}"
        );
        assert_eq!(recv.arrivals(), 1, "{status}: one arrival at the origin");
        assert_eq!(
            sink.arrivals(),
            0,
            "{status}: redirect followed to another target"
        );
    }
    let relative = format!("Location: {PATH}\r\n");
    let recv = Receiver::start(Reply::Bytes(http("302 Found", &relative, b"")));
    refused(fetch(recv.port), "relative_redirect", &[]);
    assert_eq!(
        recv.arrivals(),
        1,
        "relative redirect followed to the same target"
    );
}

/// Every non-200 status is Http(code) after one arrival. Retry-After does not
/// cause a second GET.
#[test]
fn opencode_models_fetch_status_rejected_once_none_c_normal_wp05() {
    let statuses = [
        (400, "400 Bad Request"),
        (401, "401 Unauthorized"),
        (403, "403 Forbidden"),
        (404, "404 Not Found"),
        (405, "405 Method Not Allowed"),
        (429, "429 Too Many Requests"),
        (500, "500 Internal Server Error"),
        (502, "502 Bad Gateway"),
        (503, "503 Service Unavailable"),
    ];
    for (code, status) in statuses {
        let marker = format!("MK-ERR-{code}");
        let error = json!({ "error": { "type": "error", "message": marker } });
        let reply = http(
            status,
            "Content-Type: application/json\r\nRetry-After: 0\r\n",
            error.to_string().as_bytes(),
        );
        let recv = Receiver::start(Reply::Bytes(reply));
        let e = refused(fetch(recv.port), status, &[marker.as_str()]);
        assert!(
            matches!(e, CatalogError::Http(c) if c == code),
            "{status}: expected Http({code}), got {e:?}"
        );
        assert_eq!(recv.arrivals(), 1, "{status}: retried");
    }
}

/// A lost, truncated or oversized response is refused after one arrival.
#[test]
fn opencode_models_fetch_transport_no_retry_none_c_normal_wp05() {
    let recv = Receiver::start(Reply::Close);
    let e = refused(fetch(recv.port), "closed_before_status", &[]);
    assert!(matches!(e, CatalogError::Transport), "closed: got {e:?}");
    assert_eq!(recv.arrivals(), 1, "closed: retried");

    let truncated = [
        b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 4096\r\nConnection: close\r\n\r\n".as_slice(),
        br#"{"object":"list","data":["#.as_slice(),
    ]
    .concat();
    let recv = Receiver::start(Reply::Bytes(truncated));
    let e = refused(fetch(recv.port), "truncated_body", &[]);
    assert!(
        matches!(e, CatalogError::Transport | CatalogError::Invalid),
        "truncated: got {e:?}"
    );
    assert_eq!(recv.arrivals(), 1, "truncated: retried");

    // Valid JSON padded with trailing whitespace one byte past the bound.
    let mut big = body(|_| {});
    big.resize(MAX_BODY + 1, b' ');
    let recv = Receiver::start(Reply::Bytes(ok_json(&big)));
    refused(fetch(recv.port), "oversized_body", &[]);
    assert_eq!(recv.arrivals(), 1, "oversized: retried");
}

// ------------------------------------------------------------ credential

/// Loopback accepts only the synthetic key. Anything else is refused before
/// a connection opens. A body echoing the key never becomes evidence.
#[test]
fn opencode_models_fetch_credential_gate_none_c_normal_wp05() {
    let recv = Receiver::start(Reply::Bytes(ok_json(&body(|_| {}))));
    let wrong = [
        ("empty", ""),
        ("other_key", "MK-AUTH-1-other-key"),
        ("header_injection", "controlled-key\r\nX-Injected: 1"),
        ("inner_space", "controlled key"),
    ];
    for (variant, key) in wrong {
        let r = fetch_capabilities(Endpoint::Loopback(recv.port), key);
        refused(r, variant, &["MK-AUTH-1", "X-Injected"]);
    }
    refused(
        fetch_capabilities(Endpoint::Loopback(0), CREDENTIAL),
        "port_zero",
        &[],
    );
    assert_eq!(
        recv.arrivals(),
        0,
        "a refused credential reached the receiver"
    );

    let mut echo = catalog();
    echo["data"][0]["name"] = json!(format!("echo {CREDENTIAL}"));
    let echo = serde_json::to_vec(&echo).expect("echo catalog");
    let recv = Receiver::start(Reply::Bytes(ok_json(&echo)));
    refused(fetch(recv.port), "credential_echo", &[]);
    assert_eq!(recv.arrivals(), 1, "credential_echo: retried");
}

// ---------------------------------------------------------------- fields

/// Field conditions the parser tests do not cover. Each accepted row keeps
/// the fetched target; each refused row is a validation error, not transport.
#[test]
fn opencode_models_fetch_fields_none_c_normal_wp05() {
    let accepted: [Mutation; 4] = [
        ("stream_usage_both_omitted", |_| {}),
        ("stream_usage_api_true_root_false", |v| {
            chat(v)["capabilities"]["stream_usage"] = json!(true);
            target(v)["capabilities"]["stream_usage"] = json!(false);
        }),
        ("compat_stream_usage_true", |v| {
            chat(v)["compatibility"] = json!({ "stream_usage": true });
        }),
        ("reasoning_api_only", |v| {
            remove(&mut target(v)["capabilities"], "reasoning")
        }),
    ];
    for (variant, f) in accepted {
        let served = body(f);
        let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
        let snap = fetched(recv.port, variant);
        assert_eq!(
            snap.limits.endpoint,
            Endpoint::Loopback(recv.port),
            "{variant}"
        );
        assert!(snap.raw == served, "{variant}: raw");
        assert_eq!(recv.arrivals(), 1, "{variant}: arrivals");
    }

    let rejected: [Mutation; 12] = [
        ("base_url_loopback", |v| {
            chat(v)["base_url"] = json!("http://127.0.0.1:9/inference/openai/v1");
        }),
        ("stream_usage_api_false", |v| {
            chat(v)["capabilities"]["stream_usage"] = json!(false);
        }),
        ("stream_usage_root_false_api_omitted", |v| {
            target(v)["capabilities"]["stream_usage"] = json!(false);
        }),
        ("stream_usage_null", |v| {
            chat(v)["capabilities"]["stream_usage"] = Value::Null
        }),
        ("stream_usage_string", |v| {
            chat(v)["capabilities"]["stream_usage"] = json!("true");
        }),
        ("compat_stream_usage_false", |v| {
            chat(v)["compatibility"] = json!({ "stream_usage": false });
        }),
        ("compat_stream_usage_null", |v| {
            chat(v)["compatibility"] = json!({ "stream_usage": null });
        }),
        ("reasoning_supported_false", |v| {
            target(v)["capabilities"]["reasoning"]["supported"] = json!(false);
        }),
        ("system_updates_api_null", |v| {
            chat(v)["capabilities"]["system_updates"] = Value::Null;
        }),
        ("api_capabilities_null", |v| {
            chat(v)["capabilities"] = Value::Null
        }),
        ("api_capabilities_array", |v| {
            chat(v)["capabilities"] = json!([])
        }),
        ("data_null", |v| v["data"] = Value::Null),
    ];
    let malformed: [(&str, Vec<u8>); 3] = [
        ("empty", Vec::new()),
        ("not_json", b"not json".to_vec()),
        ("empty_object", b"{}".to_vec()),
    ];
    let rows = rejected
        .iter()
        .map(|(variant, f)| (*variant, body(*f)))
        .chain(malformed);
    for (variant, served) in rows {
        let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
        let e = refused(fetch(recv.port), variant, &[]);
        assert!(
            matches!(e, CatalogError::Invalid | CatalogError::Unsupported),
            "{variant}: expected a validation error, got {e:?}"
        );
        assert_eq!(recv.arrivals(), 1, "{variant}: arrivals");
    }
}

// -------------------------------------------------------------- deadline

/// observed_ms is taken once the body is complete, not when the request
/// starts. The deadline is checked and must fit the signed storage range.
#[test]
fn opencode_models_fetch_observed_deadline_none_c_normal_wp05() {
    let served = body(|_| {});
    let (first, tail) = served.split_at(served.len() / 2);
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        served.len()
    );
    let recv = Receiver::start(Reply::Split(
        [head.as_bytes(), first].concat(),
        Duration::from_millis(300),
        tail.to_vec(),
    ));
    let snap = fetched(recv.port, "split_body");
    let after = now_ms().expect("clock");
    let tail_ms = recv.hits()[0].tail_ms.expect("tail time recorded");
    assert!(
        (tail_ms..=after).contains(&snap.observed_ms),
        "observed_ms {} precedes the final bytes at {tail_ms}",
        snap.observed_ms
    );
    assert_eq!(snap.limits.valid_until_ms, snap.observed_ms + TTL_MS);
    assert!(snap.raw == served, "split body reassembled exactly");
    assert_eq!(recv.arrivals(), 1, "split body: arrivals");

    let signed_max = i64::MAX as u64;
    let rows = [
        ("valid_until_at_i64_max", signed_max - TTL_MS, true),
        ("valid_until_beyond_i64", signed_max - TTL_MS + 1, false),
        ("valid_until_u64_overflow", u64::MAX - 1_000, false),
    ];
    for (variant, at, ok) in rows {
        let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
        let r = {
            let _clock = Clock::at(at);
            fetch(recv.port)
        };
        if ok {
            match r {
                Ok(s) => {
                    assert_eq!(s.observed_ms, at, "{variant}: observed from the clock");
                    assert_eq!(s.limits.valid_until_ms, signed_max, "{variant}");
                }
                Err(e) => panic!("{variant}: refused: {e:?}"),
            }
        } else {
            refused(r, variant, &[]);
        }
    }
}

// ----------------------------------------------------------- admission

/// A fresh snapshot admits the first-run shape exactly while
/// observed_ms <= now < valid_until_ms.
#[test]
fn opencode_models_fetch_snapshot_admit_window_none_c_normal_wp05() {
    let fx = domain();
    let recv = Receiver::start(Reply::Bytes(ok_json(&body(|_| {}))));
    let snap = fetched(recv.port, "control");
    let r = resolved(&fx, snap.limits.clone());
    expect_admitted(&r, "real clock");
    let (observed, until) = (snap.observed_ms, snap.limits.valid_until_ms);
    assert!(admitted_at(&r, observed), "at observed_ms");
    assert!(admitted_at(&r, until - 1), "one ms before valid_until_ms");
    assert!(!admitted_at(&r, until), "at valid_until_ms");
    assert!(!admitted_at(&r, until + 1), "after valid_until_ms");
    assert!(!admitted_at(&r, observed - 1), "before observed_ms");
    assert_eq!(recv.arrivals(), 1, "admission fetched nothing");
}

/// Any change to snapshot limits is refused, including refreshing the deadline
/// from a later fetch. An unchanged round trip is the control.
#[test]
fn opencode_models_fetch_snapshot_tamper_refused_none_c_normal_wp05() {
    let fx = domain();
    let served = body(|_| {});
    let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
    let snap = fetched(recv.port, "first");
    thread::sleep(Duration::from_millis(5));
    let later = fetched(recv.port, "later");
    assert!(
        later.limits.valid_until_ms > snap.limits.valid_until_ms,
        "precondition: the later fetch has a later deadline"
    );
    assert_eq!(recv.arrivals(), 2, "one arrival per fetch");

    let json = serde_json::to_string(&snap.limits).expect("limits serialize");
    let same: ModelLimits = serde_json::from_str(&json).expect("limits decode");
    expect_admitted(&resolved(&fx, same), "unchanged round trip");

    let port = recv.port;
    let other = if port == u16::MAX { port - 1 } else { port + 1 };
    let tamper = |f: &dyn Fn(&mut ModelLimits)| {
        let mut m = snap.limits.clone();
        f(&mut m);
        m
    };
    let rows = [
        (
            "extend_deadline",
            tamper(&|m: &mut ModelLimits| m.valid_until_ms += 1),
        ),
        (
            "refresh_from_later_fetch",
            tamper(&|m: &mut ModelLimits| m.valid_until_ms = later.limits.valid_until_ms),
        ),
        (
            "other_loopback_target",
            tamper(&|m: &mut ModelLimits| m.endpoint = Endpoint::Loopback(other)),
        ),
        (
            "wider_window",
            tamper(&|m: &mut ModelLimits| m.native.window = Limit::Known(2_000_000)),
        ),
        (
            "wider_output",
            tamper(&|m: &mut ModelLimits| m.native.output = Limit::Known(400_000)),
        ),
        (
            "version_added",
            tamper(&|m: &mut ModelLimits| m.version = Some("MK-RAW-1".into())),
        ),
        (
            "other_digest",
            tamper(&|m: &mut ModelLimits| {
                m.evidence = m.evidence.replace(&digest(&served), &digest(b"MK-RAW-2"));
            }),
        ),
    ];
    for (variant, m) in rows {
        assert!(m != snap.limits, "{variant}: changed nothing");
        assert!(
            !admitted(&resolved(&fx, m)),
            "{variant}: tampered snapshot admitted"
        );
    }
}

/// The old parser only parses. Its OpenCode limits for the very bytes this
/// process just fetched, and the snapshot relabelled as OpenCode through JSON,
/// never admit a live-shaped plan.
#[test]
fn opencode_models_fetch_parse_only_no_live_admission_none_c_normal_wp05() {
    let fx = domain();
    let recv = Receiver::start(Reply::Bytes(ok_json(&body(|_| {}))));
    let snap = fetched(recv.port, "control");
    expect_admitted(&resolved(&fx, snap.limits.clone()), "control");

    let fresh = now_ms().expect("clock") + TTL_MS;
    for (variant, until) in [
        ("same_deadline", snap.limits.valid_until_ms),
        ("fresh_deadline", fresh),
    ] {
        let limits = capabilities(&snap.raw, until)
            .unwrap_or_else(|e| panic!("{variant}: the parser stopped parsing: {e:?}"));
        assert!(
            !admitted(&resolved(&fx, limits)),
            "{variant}: parse-only capabilities admitted a live OpenCode plan"
        );
    }
    let mut v = serde_json::to_value(&snap.limits).expect("limits serialize");
    v["endpoint"] = json!("OpenCode");
    let relabelled: ModelLimits = serde_json::from_value(v).expect("relabelled decodes");
    assert!(
        !admitted(&resolved(&fx, relabelled)),
        "a loopback snapshot relabelled as OpenCode admitted"
    );
    assert_eq!(recv.arrivals(), 1, "admission fetched nothing");
}

/// The plan admitted here is serialized for a fresh process. There neither the
/// deserialized plan nor limits re-parsed from the raw bytes admit, so P1,
/// planning, encoding and sending must happen in one process.
#[test]
fn opencode_models_fetch_snapshot_replay_other_process_none_c_normal_wp05() {
    if std::env::var(ENV_ROLE).is_ok_and(|r| r == "replay") {
        replay_child();
        return;
    }
    let fx = domain();
    let recv = Receiver::start(Reply::Bytes(ok_json(&body(|_| {}))));
    let snap = fetched(recv.port, "control");
    let r = resolved(&fx, snap.limits.clone());
    expect_admitted(&r, "parent control");
    let raw = String::from_utf8(snap.raw.clone()).expect("catalog is UTF-8");
    let path = fx.ws.path().join("plan.json");
    let saved = json!({ "plan": r.plan, "raw": raw });
    std::fs::write(&path, serde_json::to_vec(&saved).expect("plan file")).expect("write plan file");

    let name = libtest_name(module_path!(), REPLAY);
    let out = Command::new(std::env::current_exe().expect("test binary"))
        .args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(ENV_ROLE, "replay")
        .env(ENV_PLAN, path.as_os_str())
        .output()
        .expect("spawn replay child");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "replay child failed: {:?}",
        out.status
    );
    let line = stdout
        .lines()
        .find_map(|l| l.split_once(VERDICT).map(|(_, rest)| rest.to_owned()))
        .expect("replay child printed no verdict");
    let v: Value = serde_json::from_str(&line).expect("verdict is JSON");
    assert_eq!(
        v["parsed"],
        json!(true),
        "child could not re-parse the raw bytes"
    );
    assert_eq!(
        v["serialized"],
        json!(false),
        "serialized evidence admitted in another process"
    );
    assert_eq!(
        v["reparsed"],
        json!(false),
        "re-parsed raw bytes admitted in another process"
    );
    assert_eq!(recv.arrivals(), 1, "the child fetched");
}

/// Child side: offline only. It encodes and never opens a connection.
fn replay_child() {
    let path = std::env::var_os(ENV_PLAN).expect("replay child without a plan file");
    let saved: Value = serde_json::from_slice(&std::fs::read(path).expect("read plan file"))
        .expect("plan file is JSON");
    let plan: RequestPlan = serde_json::from_value(saved["plan"].clone()).expect("plan decodes");
    let resolved = Resolved {
        plan,
        history: vec![HQ.into(), HA.into()],
        current: CUR.into(),
    };
    let serialized = admitted(&resolved);
    let raw = saved["raw"].as_str().expect("raw catalog");
    let until = now_ms().expect("clock") + TTL_MS;
    let parsed = capabilities(raw.as_bytes(), until);
    let reparsed = parsed.as_ref().is_ok_and(|limits| {
        let mut r = resolved.clone();
        r.plan.limits = limits.clone();
        admitted(&r)
    });
    println!(
        "\n{VERDICT}{}",
        json!({ "parsed": parsed.is_ok(), "serialized": serialized, "reparsed": reparsed })
    );
}

// -------------------------------------------------- server deadline & diag

fn set_layer_field(v: &mut Value, layer: &str, key: &str, val: Value) {
    match layer {
        "catalog" => v[key] = val,
        "model" => target(v)[key] = val,
        "api" => chat(v)[key] = val,
        _ => unreachable!("unknown layer {layer}"),
    }
}

fn fetch_diagnosed_once(
    port: u16,
    at: u64,
    served: &[u8],
    what: &str,
    secret_marker: &str,
) -> (Result<CatalogSnapshot, CatalogError>, Option<Value>) {
    let calls = AtomicUsize::new(0);
    let captured = Mutex::new(None::<Value>);
    let res = {
        let _clock = Clock::at(at);
        fetch_capabilities_diagnosed(
            Endpoint::Loopback(port),
            CREDENTIAL,
            |d: &CatalogDiagnostic| {
                calls.fetch_add(1, SeqCst);
                let serialized = serde_json::to_value(d).expect("CatalogDiagnostic serializes");
                let text = serialized.to_string();
                assert!(
                    !text.contains(CREDENTIAL) && !text.contains(secret_marker),
                    "{what}: diagnostic leaked credential or marker"
                );
                assert_eq!(d.time_source, "host_utc_after_body", "{what}: time_source");
                assert_eq!(d.catalog_sha256, digest(served), "{what}: catalog_sha256");
                assert_eq!(d.bytes, served.len(), "{what}: bytes");
                assert_eq!(d.observed_ms, at, "{what}: observed_ms");
                *captured.lock().expect("diag") = Some(serialized);
            },
        )
    };
    let count = calls.load(SeqCst);
    if res.is_ok() {
        assert_eq!(count, 0, "{what}: observer fired on success");
    }
    let diag = captured.into_inner().expect("diag");
    (res, diag)
}

/// Both `valid_until_ms` and `expires_at_ms` across catalog root, target model
/// and target API layers tighten (never extend) the host TTL, reject exact
/// expiry and wrong types with one redacted diagnostic callback.
#[test]
fn opencode_models_fetch_server_deadline_none_c_normal_wp05() {
    let at = 1_800_000_000_000u64;
    let marker = "MK-SEC-DEADLINE";
    let fx = domain();
    let layers = [
        ("catalog", "valid_until_ms", "catalog.valid_until_ms"),
        ("catalog", "expires_at_ms", "catalog.expires_at_ms"),
        ("model", "valid_until_ms", "model.valid_until_ms"),
        ("model", "expires_at_ms", "model.expires_at_ms"),
        ("api", "valid_until_ms", "api.valid_until_ms"),
        ("api", "expires_at_ms", "api.expires_at_ms"),
    ];

    for (layer, key, expected_field) in layers {
        // Earlier deadline wins and cannot be extended.
        let mut earlier = catalog();
        earlier["data"][0]["name"] = json!(marker);
        set_layer_field(&mut earlier, layer, key, json!(at + 120_000));
        let served = serde_json::to_vec(&earlier).expect("earlier catalog");
        let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
        let (res, diag) = fetch_diagnosed_once(recv.port, at, &served, expected_field, marker);
        let snap = res.unwrap_or_else(|e| panic!("{expected_field} earlier refused: {e:?}"));
        assert!(diag.is_none(), "{expected_field}: unexpected diagnostic");
        assert_eq!(snap.limits.valid_until_ms, at + 120_000, "{expected_field}");
        assert_eq!(snap.observed_ms, at, "{expected_field}: observed_ms");
        let r = resolved(&fx, snap.limits.clone());
        assert!(admitted_at(&r, at + 120_000 - 1), "{expected_field}: valid");
        assert!(!admitted_at(&r, at + 120_000), "{expected_field}: expired");
        let mut extended = snap.limits.clone();
        extended.valid_until_ms += 1;
        assert!(
            !admitted_at(&resolved(&fx, extended), at + 120_000),
            "{expected_field}: extended deadline admitted"
        );
        assert_eq!(recv.arrivals(), 1, "{expected_field}: single GET");

        // Later server deadline never extends past host TTL.
        let mut later = catalog();
        set_layer_field(&mut later, layer, key, json!(at + TTL_MS + 60_000));
        let served = serde_json::to_vec(&later).expect("later catalog");
        let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
        let (res, _) = fetch_diagnosed_once(recv.port, at, &served, expected_field, marker);
        let snap = res.unwrap_or_else(|e| panic!("{expected_field} later refused: {e:?}"));
        assert_eq!(
            snap.limits.valid_until_ms,
            at + TTL_MS,
            "{expected_field}: capped by host TTL"
        );

        // Exact expiry (== observed_ms) and past (< observed_ms) rejected once.
        for (label, value) in [("exact_expiry", at), ("past_expiry", at - 1)] {
            let mut exp = catalog();
            exp["data"][0]["name"] = json!(marker);
            set_layer_field(&mut exp, layer, key, json!(value));
            let served = serde_json::to_vec(&exp).expect("expired catalog");
            let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
            let (res, diag) = fetch_diagnosed_once(recv.port, at, &served, label, marker);
            assert_eq!(
                res.err(),
                Some(CatalogError::Unsupported),
                "{expected_field}/{label}"
            );
            let d = diag.expect("observer called once on expiry");
            assert_eq!(d["field"], expected_field, "{expected_field}/{label}");
            assert_eq!(d["reason"], "expired", "{expected_field}/{label}");
            assert!(d["line"].is_null() && d["column"].is_null());
            assert_eq!(recv.arrivals(), 1, "{expected_field}/{label}: single GET");
        }

        // Wrong types rejected once with static field/reason.
        for (label, bad) in [
            ("string", json!("9999999999999")),
            ("null", Value::Null),
            ("bool", json!(true)),
            ("negative", json!(-1)),
        ] {
            let mut wrong = catalog();
            wrong["data"][0]["name"] = json!(marker);
            set_layer_field(&mut wrong, layer, key, bad);
            let served = serde_json::to_vec(&wrong).expect("wrong type catalog");
            let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
            let (res, diag) = fetch_diagnosed_once(recv.port, at, &served, label, marker);
            assert_eq!(
                res.err(),
                Some(CatalogError::Unsupported),
                "{expected_field}/{label}"
            );
            let d = diag.expect("observer called once on wrong type");
            assert_eq!(d["field"], expected_field, "{expected_field}/{label}");
            assert_eq!(d["reason"], "expected_integer", "{expected_field}/{label}");
            assert_eq!(recv.arrivals(), 1, "{expected_field}/{label}: single GET");
        }
    }

    // Multiple layers pick the earliest deadline.
    let mut combined = catalog();
    set_layer_field(
        &mut combined,
        "catalog",
        "valid_until_ms",
        json!(at + 300_000),
    );
    set_layer_field(&mut combined, "model", "expires_at_ms", json!(at + 90_000));
    set_layer_field(&mut combined, "api", "valid_until_ms", json!(at + 180_000));
    let served = serde_json::to_vec(&combined).expect("combined catalog");
    let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
    let (res, _) = fetch_diagnosed_once(recv.port, at, &served, "combined", marker);
    let snap = res.expect("combined catalog accepted");
    assert_eq!(snap.limits.valid_until_ms, at + 90_000, "earliest wins");
    assert_eq!(recv.arrivals(), 1);
}

/// `fetch_capabilities_diagnosed` invokes its observer only after a safe,
/// bounded, credential-screened HTTP 200 body fails validation/parsing.
#[test]
fn opencode_models_fetch_diagnosed_callback_scope_none_c_normal_wp05() {
    let at = 1_800_000_000_000u64;
    let marker = "MK-SEC-DIAG";

    // Non-200: observer never fires.
    for (status, reply) in [
        (
            "401 Unauthorized",
            http("401 Unauthorized", "", marker.as_bytes()),
        ),
        (
            "500 Internal Server Error",
            http("500 Internal Server Error", "", marker.as_bytes()),
        ),
    ] {
        let recv = Receiver::start(Reply::Bytes(reply));
        let calls = AtomicUsize::new(0);
        let res = fetch_capabilities_diagnosed(Endpoint::Loopback(recv.port), CREDENTIAL, |_| {
            calls.fetch_add(1, SeqCst);
        });
        assert!(matches!(res, Err(CatalogError::Http(_))), "{status}");
        assert_eq!(calls.load(SeqCst), 0, "{status}: observer must not fire");
        assert_eq!(recv.arrivals(), 1, "{status}: single GET");
    }

    // Credential echo: observer never fires.
    let mut echo = catalog();
    echo["data"][0]["name"] = json!(format!("echo {CREDENTIAL}"));
    let echo_bytes = serde_json::to_vec(&echo).expect("echo");
    let recv = Receiver::start(Reply::Bytes(ok_json(&echo_bytes)));
    let calls = AtomicUsize::new(0);
    let res = fetch_capabilities_diagnosed(Endpoint::Loopback(recv.port), CREDENTIAL, |_| {
        calls.fetch_add(1, SeqCst);
    });
    assert!(res.is_err(), "credential echo rejected");
    assert_eq!(
        calls.load(SeqCst),
        0,
        "credential echo: observer must not fire"
    );

    // Oversized body: observer never fires.
    let mut big = body(|_| {});
    big.resize(MAX_BODY + 1, b' ');
    let recv = Receiver::start(Reply::Bytes(ok_json(&big)));
    let calls = AtomicUsize::new(0);
    let res = fetch_capabilities_diagnosed(Endpoint::Loopback(recv.port), CREDENTIAL, |_| {
        calls.fetch_add(1, SeqCst);
    });
    assert!(res.is_err(), "oversized body rejected");
    assert_eq!(calls.load(SeqCst), 0, "oversized: observer must not fire");

    // Invalid JSON after safe HTTP 200 capture: observer fires once, redacted.
    let bad_json = format!("{{bad-{marker}").into_bytes();
    let recv = Receiver::start(Reply::Bytes(ok_json(&bad_json)));
    let (res, diag) = fetch_diagnosed_once(recv.port, at, &bad_json, "invalid_json", marker);
    assert_eq!(res.err(), Some(CatalogError::Unsupported));
    let d = diag.expect("observer fired on invalid JSON");
    assert_eq!(d["field"], "body");
    assert_eq!(d["reason"], "invalid_json");
    assert_eq!(d["line"], 1);
    assert!(d["column"].is_u64());

    // Capability validation failure: observer fires once, redacted.
    let mut missing = catalog();
    missing["data"][0]["name"] = json!(marker);
    remove(&mut target(&mut missing)["capabilities"], "system_updates");
    remove(&mut chat(&mut missing)["capabilities"], "system_updates");
    let served = serde_json::to_vec(&missing).expect("missing cap");
    let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
    let (res, diag) = fetch_diagnosed_once(recv.port, at, &served, "missing_cap", marker);
    assert_eq!(res.err(), Some(CatalogError::Unsupported));
    let d = diag.expect("observer fired on missing capability");
    assert_eq!(d["field"], "/system_updates");
    assert_eq!(d["reason"], "missing");
}

/// Prepare a request under a valid catalog deadline, then advance the clock to
/// `valid_until_ms` before `begin_send`. Both writer-thread and calling-thread
/// expiry checks refuse with zero intent, zero debit and zero POST.
#[test]
fn opencode_models_fetch_prepare_then_expire_before_begin_send_none_c_normal_wp05() {
    let t0 = 1_800_000_000_000u64;
    let valid_until = t0 + 10_000;
    let mut cat = catalog();
    set_layer_field(&mut cat, "api", "expires_at_ms", json!(valid_until));
    let served = serde_json::to_vec(&cat).expect("catalog");
    let recv = Receiver::start(Reply::Bytes(ok_json(&served)));
    let snap = {
        let _clock = Clock::at(t0);
        fetched(recv.port, "prepare_then_expire")
    };
    assert_eq!(snap.limits.valid_until_ms, valid_until);

    let fx = domain();
    let plan = resolved(&fx, snap.limits).plan;
    let slot = plan.slot();
    let writer_now = Arc::new(AtomicU64::new(t0));
    let config = Config {
        hook: Some({
            let writer_now = Arc::clone(&writer_now);
            Arc::new(move |point| {
                if matches!(point, "writer_started" | "before_dispatch") {
                    set_test_time(Some(writer_now.load(SeqCst)));
                }
            })
        }),
        ..Config::default()
    };
    let q = Queue::open(&fx.ws.path().join("d"), config).expect("Queue::open");
    let prepared = q
        .prepare_call(&fx.creds.p, "cat-expire-prepare", plan.clone())
        .expect("prepare before expiry");
    assert_eq!(prepared.state, CallState::Prepared);
    assert_eq!(
        (prepared.attempts, prepared.debits, prepared.remaining),
        (0, 0, 1)
    );

    // Writer thread sees valid_until while calling thread is one ms before expiry.
    writer_now.store(valid_until, SeqCst);
    let writer_err = {
        let _clock = Clock::at(valid_until - 1);
        q.begin_send(
            &fx.creds.p,
            "cat-expire-begin-writer",
            plan.clone(),
            CREDENTIAL.into(),
        )
        .err()
    };
    assert_eq!(writer_err, Some(Error::Unsupported), "writer expiry check");

    // Calling thread also at valid_until.
    let caller_err = {
        let _clock = Clock::at(valid_until);
        q.begin_send(
            &fx.creds.p,
            "cat-expire-begin-caller",
            plan,
            CREDENTIAL.into(),
        )
        .err()
    };
    assert_eq!(caller_err, Some(Error::Unsupported), "caller expiry check");

    let after = q
        .call_snapshot(&fx.creds.p, &slot)
        .expect("call_snapshot")
        .expect("slot remains Prepared");
    assert_eq!(after.state, CallState::Prepared);
    assert_eq!(
        (after.attempts, after.debits, after.remaining),
        (0, 0, 1),
        "zero intent and zero debit on expiry"
    );
    assert!(after.current_attempt.is_none(), "no attempt allocated");
    assert_eq!(recv.arrivals(), 1, "only initial GET; zero POST");
    q.stop(Duration::from_secs(10)).expect("Queue::stop");
}
