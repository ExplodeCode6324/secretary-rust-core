//! WP05 package 4C tests: f111 output capture, K1 steps 9–13 (controlled line),
//! C4/C5 revocation and observation-loss paths, c29 stage evidence, and secret
//! redaction boundaries.
//!
//! All tests run exclusively against fresh disposable domains and a local
//! `127.0.0.1` loopback receiver using the synthetic `controlled-key`
//! credential. No live endpoint, external network, or real secret is touched.
//! Irreversible `Handle::withdraw` is exercised only on isolated copies.

use crate::call::{
    Budget, CallRole, CallState, Calls, Endpoint, Layout, Limit, Limits, ModelLimits, RequestPlan,
    Snapshot, Stop, Transmission, now_ms,
};
use crate::log::{Author, Entry, Span};
use crate::queue::{CallJob, Config, Phase, Queue};
use crate::trace::{
    Capability, Grant, Isolation, OutputKind, OutputPage, OutputStage, Point, StageEvidence, Trace,
    entries, verify_output_pages,
};
use crate::types::digest;
use crate::{Credentials, Error, SourceId, Store};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const MODEL: &str = "deepseek-v4.1-flash";
const CRED: &str = "controlled-key";
const REMOTE_ID: &str = "chatcmpl-output-1";
const SESS: &str = "wp05-4c-session";
const SCOPE: &str = "main";
const RULES: &str = "Answer briefly in plain text.";
const TRUSTED: &str = "Host state: controlled 4C output trial, no tools.";
const HQ: &str = "Synthetic history question for 4C.";
const HA: &str = "Synthetic history answer for 4C.";
const CUR: &str = "Synthetic current question for 4C.";
const APPROVED: &[u8] = b"Controlled output text 0123456789";
const HIDDEN_MARKER: &str = "MK-HID-4C-9911";
const WAIT: Duration = Duration::from_secs(10);

fn isolation(revision: u64) -> Isolation {
    Isolation {
        storage: true,
        credentials: true,
        session: true,
        target: true,
        until_ms: u64::MAX,
        revision,
    }
}

fn enable_output(store: &Store, revision: u64) {
    store
        .trace()
        .configure(Some(isolation(revision)))
        .expect("configure fixture");
    store
        .trace()
        .set_output_capture(true)
        .expect("enable output capture");
}

fn principal(store: &Store, token: &str) -> String {
    store
        .authenticate(token)
        .expect("authenticate")
        .binding()
        .expect("binding")
        .principal
}

fn dual_grant(store: &Store, token: &str) -> (Grant, Grant) {
    let who = principal(store, token);
    let obs = store
        .trace()
        .grant(&who, SESS, SCOPE, Capability::Observe)
        .expect("grant Observe");
    let out = store.trace().grant_output(&obs).expect("grant Output");
    (obs, out)
}

fn span(source: &SourceId, text: &str) -> Span {
    Span {
        source: source.clone(),
        rev: 1,
        start: 0,
        end: text.len(),
    }
}

fn collect_output_pages(
    store: &Store,
    obs: &Grant,
    out: &Grant,
    view: &str,
    max_bytes: usize,
) -> Result<Vec<OutputPage>, Error> {
    let mut pages = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = store.output_page(obs, out, view, cursor.as_deref(), max_bytes)?;
        assert!(pages.len() < 1024, "output paging did not terminate");
        cursor = page.next.clone();
        pages.push(page);
        if cursor.is_none() {
            return Ok(pages);
        }
    }
}

fn joined_bytes(pages: &[OutputPage]) -> Vec<u8> {
    pages.iter().flat_map(|p| p.bytes.iter().copied()).collect()
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn scan_dir(root: &Path, needles: &[&str]) -> Result<bool, String> {
    let root_meta =
        std::fs::symlink_metadata(root).map_err(|e| format!("stat {}: {e}", root.display()))?;
    if !root_meta.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let meta = std::fs::symlink_metadata(&path)
            .map_err(|e| format!("stat {}: {e}", path.display()))?;
        if meta.is_dir() {
            let read = std::fs::read_dir(&path)
                .map_err(|e| format!("read_dir {}: {e}", path.display()))?;
            for entry in read {
                let entry = entry.map_err(|e| format!("dir entry {}: {e}", path.display()))?;
                stack.push(entry.path());
            }
        } else if meta.is_file() {
            let bytes =
                std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
            if needles.iter().any(|n| contains_bytes(&bytes, n.as_bytes())) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

// ------------------------------------------------------- loopback receiver

struct LoopbackReceiver {
    port: u16,
    arrivals: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl LoopbackReceiver {
    fn start(response: Vec<u8>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let arrivals = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, halt) = (Arc::clone(&arrivals), Arc::clone(&stop));
        let worker = thread::Builder::new()
            .name("wp05-4c-receiver".into())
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
            .expect("spawn receiver");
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

impl Drop for LoopbackReceiver {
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

fn http_response(status: &str, mime: &str, body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\n\
         Cache-Control: no-cache\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

fn sse_body(frames: &[Value], done: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for frame in frames {
        out.extend_from_slice(b"data: ");
        out.extend_from_slice(&serde_json::to_vec(frame).expect("serialize frame"));
        out.extend_from_slice(b"\n\n");
    }
    if done {
        out.extend_from_slice(b"data: [DONE]\n\n");
    }
    out
}

fn chunk(delta: Value, finish: Value) -> Value {
    json!({
        "id": REMOTE_ID,
        "object": "chat.completion.chunk",
        "created": 1_900_000_000u64,
        "model": MODEL,
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
    })
}

fn role_chunk() -> Value {
    chunk(json!({ "role": "assistant", "content": "" }), Value::Null)
}

fn content_chunk(text: &str) -> Value {
    chunk(json!({ "content": text }), Value::Null)
}

fn approved_sse() -> Vec<u8> {
    let text = std::str::from_utf8(APPROVED).expect("utf8 approved");
    sse_body(
        &[
            role_chunk(),
            chunk(json!({ "reasoning_content": HIDDEN_MARKER }), Value::Null),
            content_chunk(&text[..12]),
            content_chunk(&text[12..]),
            chunk(json!({}), json!("stop")),
        ],
        true,
    )
}

// ------------------------------------------------------------ domain setup

struct Fx {
    _ws: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
    plan: RequestPlan,
    hq_source: SourceId,
    cur_source: SourceId,
}

fn create_fx(port: u16) -> Fx {
    let ws = tempfile::Builder::new()
        .prefix("wp05-4c-")
        .tempdir()
        .expect("private tempdir");
    let dir = ws.path().join("d");
    let (store, creds) = Store::create(&dir).expect("Store::create");
    let q = store
        .record_input(&creds.p, "c4-hq", HQ)
        .expect("record history question");
    let answer = Entry {
        author: Author::Model,
        dependencies: vec![span(&q.source_id, HQ)],
        ..Entry::main(HA)
    };
    let a = store
        .append_events(&creds.p, "c4-ha", &[answer])
        .expect("append history answer");
    let cur = store
        .record_input(&creds.p, "c4-cur", CUR)
        .expect("record current input");
    let input = store
        .authenticate(&creds.p)
        .expect("auth p")
        .input("c4-cur")
        .expect("input lookup")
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
        hq_source: q.source_id,
        cur_source: cur.source_id,
    }
}

fn prepare_and_send(fx: &Fx, tag: &str) -> (Snapshot, Transmission) {
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    let p = fx.creds.p.as_str();
    let prepared = q
        .prepare_call(p, &format!("{tag}-prepare"), fx.plan.clone())
        .expect("prepare_call");
    assert_eq!(prepared.state, CallState::Prepared);
    let permit = q
        .begin_send(p, &format!("{tag}-begin"), fx.plan.clone(), CRED.into())
        .expect("begin_send");
    let tx = permit.send();
    let sending = q
        .call_snapshot(p, &fx.plan.slot())
        .expect("call_snapshot")
        .expect("snapshot present");
    assert_eq!(sending.state, CallState::Sending);
    q.stop(WAIT).expect("Queue::stop");
    (sending, tx)
}

fn save_approved(fx: &Fx, tag: &str) -> Snapshot {
    let (sending, tx) = prepare_and_send(fx, tag);
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    let snap = q
        .finish_call(&fx.creds.p, &format!("{tag}-finish"), tx)
        .expect("finish_call");
    assert_eq!(snap.state, CallState::Saved);
    assert_eq!(snap.current_attempt, sending.current_attempt);
    let saved = snap.saved.as_ref().expect("saved present");
    assert_eq!(saved.stop, Stop::End);
    assert_eq!(saved.output_digest, digest(APPROVED));
    q.stop(WAIT).expect("Queue::stop");
    snap
}

fn copy_dir(src: &Path, dst: &Path) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    let src_meta = std::fs::symlink_metadata(src).expect("stat src dir");
    assert!(
        src_meta.is_dir(),
        "copy_dir source is not a directory: {}",
        src.display()
    );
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
    for entry in std::fs::read_dir(src).expect("read src dir") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        let target = dst.join(entry.file_name());
        let ft = entry.file_type().expect("file type");
        if ft.is_dir() {
            copy_dir(&path, &target);
        } else if ft.is_file() {
            std::fs::copy(&path, &target).expect("copy file");
        } else {
            panic!(
                "refusing to copy symlink or special file: {}",
                path.display()
            );
        }
    }
}

fn withdraw_source(store: &Store, creds: &Credentials, src: &SourceId, key: &str) {
    let g = store.authenticate(&creds.g).expect("auth g");
    let w_tok = g.issue_withdrawer().expect("issue_withdrawer");
    g.set_withdraw(&w_tok, src, true).expect("set_withdraw");
    store
        .authenticate(&w_tok)
        .expect("auth withdrawer")
        .withdraw(key, src, 1, "wp05 4C irreversible withdrawal")
        .expect("withdraw");
}

fn find_frame(dir: &Path, op: &str, stage: &str) -> Value {
    entries(dir)
        .expect("read trace entries")
        .into_iter()
        .find(|f| f["operation"] == op && f["stage"] == stage)
        .unwrap_or_else(|| panic!("missing frame for ({op}, {stage})"))
}

fn create_fx_transitive(port: u16) -> (Fx, SourceId) {
    let ws = tempfile::Builder::new()
        .prefix("wp05-4c-tr-")
        .tempdir()
        .expect("private tempdir");
    let dir = ws.path().join("d");
    let (store, creds) = Store::create(&dir).expect("Store::create");
    let q2_text = "Synthetic independent history question for 4C.";
    let q = store
        .record_input(&creds.p, "c4-hq", HQ)
        .expect("record history question");
    let q2 = store
        .record_input(&creds.p, "c4-q2", q2_text)
        .expect("record independent history question");
    let answer = Entry {
        author: Author::Model,
        dependencies: vec![span(&q.source_id, HQ)],
        ..Entry::main(HA)
    };
    let a = store
        .append_events(&creds.p, "c4-ha", &[answer])
        .expect("append history answer");
    let u = store
        .record_input(&creds.p, "c4-u", "Synthetic unrelated source U for 4C.")
        .expect("record unrelated source U");
    let cur = store
        .record_input(&creds.p, "c4-cur", CUR)
        .expect("record current input");
    let input = store
        .authenticate(&creds.p)
        .expect("auth p")
        .input("c4-cur")
        .expect("input lookup")
        .expect("input exists");
    let grant_rev = store.status().expect("status").grant_revision;
    let limits = Limits {
        window: Limit::Known(16_384),
        input: Limit::Known(14_000),
        output: Limit::Known(2_048),
    };
    let plan = RequestPlan {
        input,
        history: vec![span(&q2.source_id, q2_text), span(&a.source_id, HA)],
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
    (
        Fx {
            _ws: ws,
            dir,
            creds,
            plan,
            hq_source: q.source_id,
            cur_source: cur.source_id,
        },
        u.source_id,
    )
}

fn page_checksum(p: &OutputPage) -> String {
    digest(
        &serde_json::to_vec(&(
            &p.view,
            (p.stage, p.role, p.item, p.kind),
            p.revision,
            p.index,
            p.length,
            &p.digest,
            &p.set_digest,
            &p.cursor,
            &p.next,
            p.masked,
            p.complete,
        ))
        .expect("plain output metadata"),
    )
}

fn wait_phase(q: &Queue, want: Phase) {
    let start = std::time::Instant::now();
    while start.elapsed() < WAIT {
        if q.control().phase == want {
            return;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!(
        "queue did not reach phase {want:?}, got {:?}",
        q.control().phase
    );
}

// ============================================================================
// 1. Normal default-off & standalone Output grant cannot observe (f111, E7)
// ============================================================================

#[test]
fn f111_normal_default_off_and_output_grant_cannot_observe_c_normal_wp05() {
    let recv = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &approved_sse(),
    ));
    let fx = create_fx(recv.port);
    let snap = save_approved(&fx, "f111-off");
    assert_eq!(recv.arrivals(), 1);

    let store = Store::open(&fx.dir).expect("Store::open");
    let before = store.status().expect("status before");
    let t: &Trace = store.trace();
    let ready = t.ready();
    assert!(!ready.fixture, "default profile is normal");
    assert!(!ready.output, "Ready.output must default to false");
    assert!(
        !ready.modules.iter().any(|m| m == "provider"),
        "provider module hidden when output capture is off"
    );
    assert!(
        !ready.operations.iter().any(|o| o == "provider"),
        "provider op hidden when output capture is off"
    );
    assert_eq!(
        t.set_output_capture(true).err(),
        Some(Error::Denied),
        "cannot enable capture without fixture isolation"
    );
    assert_eq!(
        t.grant(
            &principal(&store, &fx.creds.p),
            SESS,
            SCOPE,
            Capability::Observe
        )
        .err(),
        Some(Error::Denied),
        "cannot grant Observe without fixture isolation"
    );

    let p = store.authenticate(&fx.creds.p).expect("auth p");
    assert_eq!(
        p.capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
            .err(),
        Some(Error::Denied),
        "capture denied while fixture/capture off"
    );

    // Enable fixture isolation, leave output capture explicitly off.
    t.configure(Some(isolation(1))).expect("configure fixture");
    assert!(t.ready().fixture);
    assert!(
        !t.ready().output,
        "capture still off until explicitly enabled"
    );
    assert_eq!(
        p.capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
            .err(),
        Some(Error::Denied),
        "capture denied while set_output_capture is false"
    );

    // Standalone Output grant cannot observe, speak, or derive another Output grant.
    let who = principal(&store, &fx.creds.p);
    let standalone_out = t
        .grant(&who, SESS, SCOPE, Capability::Output)
        .expect("standalone Output grant");
    assert_eq!(
        store.evidence(&standalone_out, "", None, 16).err(),
        Some(Error::Denied),
        "Output grant cannot observe"
    );
    assert_eq!(
        p.fixture_receipt(&standalone_out, "c4-cur").err(),
        Some(Error::Denied),
        "Output grant cannot speak"
    );
    assert_eq!(
        t.grant_output(&standalone_out).err(),
        Some(Error::Denied),
        "Output grant cannot mint another Output grant"
    );

    // Normal frame contains no output reference; malformed output fields are rejected.
    p.append("f111-normal-next", "unrelated progress", None)
        .expect("unrelated append");
    assert!(t.flush(), "flush trace");
    let frame = find_frame(&fx.dir, "append", "transaction");
    assert!(
        frame.get("output").is_none(),
        "non-provider frame omits output"
    );
    for bad in [Value::Null, json!(123), json!("not-a-digest")] {
        let mut forged = frame.clone();
        forged
            .as_object_mut()
            .expect("object")
            .insert("output".into(), bad);
        assert_eq!(
            t.decode_detail(&serde_json::to_vec(&forged).expect("json"))
                .err(),
            Some(Error::Invalid),
            "malformed output field must be rejected"
        );
    }

    let after = store.status().expect("status after");
    assert_eq!(
        after.tx_head,
        before.tx_head + 1,
        "only unrelated append wrote"
    );
    assert_eq!(recv.arrivals(), 1, "zero extra outbound");
}

// ============================================================================
// 2. K1 steps 9–13 controlled line: Saved reuse, dual grant, revoke, scan
// ============================================================================

#[test]
fn f111_k1_steps_9_to_13_saved_reuse_dual_grant_and_zero_outbound_c_fixture_wp05() {
    let recv = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &approved_sse(),
    ));
    let fx = create_fx(recv.port);
    let snap = save_approved(&fx, "k1-4c");
    assert_eq!(recv.arrivals(), 1);
    let saved_digest = snap.saved.as_ref().expect("saved").output_digest.clone();

    // Step 9: missing credential is refused before intent commit; zero extra sends.
    {
        let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
        assert_eq!(
            q.begin_send(
                &fx.creds.p,
                "k1-step9-no-cred",
                fx.plan.clone(),
                String::new()
            )
            .err(),
            Some(Error::Denied),
            "step 9: empty credential rejected before intent"
        );
        let check = q
            .call_snapshot(&fx.creds.p, &fx.plan.slot())
            .expect("snapshot")
            .expect("exists");
        assert_eq!(check.state, CallState::Saved);
        assert_eq!((check.attempts, check.debits), (1, 1));
        assert_eq!(recv.arrivals(), 1, "step 9: zero extra outbound");
        q.stop(WAIT).expect("Queue::stop");
    }

    // Step 10: fresh boot, enable fixture and output capture explicitly.
    let store = Store::open(&fx.dir).expect("Store::open fixture boot");
    let before = store.status().expect("status before fixture");
    enable_output(&store, 1);
    let ready = store.trace().ready();
    assert!(ready.fixture && ready.output);
    assert!(ready.modules.iter().any(|m| m == "provider"));

    let p = store.authenticate(&fx.creds.p).expect("auth p");
    let view = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture_saved_output");

    // Observe-only grant cannot read output pages.
    let obs = store
        .trace()
        .grant(
            &principal(&store, &fx.creds.p),
            SESS,
            SCOPE,
            Capability::Observe,
        )
        .expect("grant Observe");
    assert_eq!(
        store.output_page(&obs, &obs, &view, None, 16).err(),
        Some(Error::Denied),
        "step 10: Observe alone cannot read output"
    );

    // Step 11: dual grant on the same connection projects Reused pages.
    let out = store.trace().grant_output(&obs).expect("grant Output");
    assert_eq!(obs.connection, out.connection);
    assert_eq!(obs.principal, out.principal);
    assert_eq!(obs.session, out.session);
    assert_eq!(obs.scope, out.scope);

    let pages = collect_output_pages(&store, &obs, &out, &view, 10).expect("output pages");
    assert!(pages.len() >= 2, "multi-page projection");
    assert!(verify_output_pages(&pages), "verify_output_pages must pass");
    assert_eq!(joined_bytes(&pages), APPROVED);
    for (i, pg) in pages.iter().enumerate() {
        assert_eq!(pg.stage, OutputStage::Reused);
        assert_eq!(pg.role, CallRole::Main);
        assert_eq!(pg.kind, OutputKind::Text);
        assert!(!pg.masked);
        assert!(pg.revision > 0);
        assert_eq!(pg.set_digest, saved_digest);
        assert_eq!(pg.complete, i + 1 == pages.len());
    }

    // Single-pass: replaying initial cursor or a consumed continuation is denied.
    assert_eq!(
        store.output_page(&obs, &out, &view, None, 10).err(),
        Some(Error::Denied),
        "view cannot be restarted from cursor=None"
    );
    let consumed = pages[0].next.as_deref().expect("page 0 next");
    assert_eq!(
        store
            .output_page(&obs, &out, &view, Some(consumed), 10)
            .err(),
        Some(Error::Denied),
        "view cursor cannot be replayed"
    );

    // Disabling capture stops future captures without deleting Saved.
    store
        .trace()
        .set_output_capture(false)
        .expect("disable capture");
    assert!(!store.trace().ready().output);
    assert_eq!(
        p.capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
            .err(),
        Some(Error::Denied)
    );
    store
        .trace()
        .set_output_capture(true)
        .expect("re-enable capture");

    // Step 12a: revoke Output grant -> open view denied; fresh Output + capture works.
    let v_out = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture for output revoke");
    let _p0 = store
        .output_page(&obs, &out, &v_out, None, 8)
        .expect("page 0");
    store.trace().retract(&out);
    assert_eq!(
        store
            .output_page(&obs, &out, &v_out, _p0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "revoked Output denies continuation"
    );
    let out2 = store.trace().grant_output(&obs).expect("fresh Output");
    let v_out2 = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("fresh capture after Output restore");
    let restored = collect_output_pages(&store, &obs, &out2, &v_out2, 16).expect("restored pages");
    assert!(verify_output_pages(&restored) && joined_bytes(&restored) == APPROVED);

    // Step 12b: revoke Observe grant -> open view and grant_output denied.
    let v_obs = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture for observe revoke");
    let p0 = store
        .output_page(&obs, &out2, &v_obs, None, 8)
        .expect("page 0");
    store.trace().retract(&obs);
    assert_eq!(
        store
            .output_page(&obs, &out2, &v_obs, p0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "revoked Observe denies continuation"
    );
    assert_eq!(
        store.trace().grant_output(&obs).err(),
        Some(Error::Denied),
        "retracted Observe cannot mint Output"
    );
    let (obs3, out3) = dual_grant(&store, &fx.creds.p);

    // Step 12c: source read revoke invalidates view; restoring allows fresh capture.
    let v_src = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture for source revoke");
    let p0 = store
        .output_page(&obs3, &out3, &v_src, None, 8)
        .expect("page 0");
    let g = store.authenticate(&fx.creds.g).expect("auth g");
    g.set_read(&fx.cur_source, false)
        .expect("revoke source read");
    assert_eq!(
        store
            .output_page(&obs3, &out3, &v_src, p0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "revoked source denies continuation"
    );
    g.set_read(&fx.cur_source, true)
        .expect("restore source read");
    // Old view remains dead even after source read is restored.
    assert_eq!(
        store
            .output_page(&obs3, &out3, &v_src, p0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "old view stays invalidated after restore"
    );
    let v_fresh = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture after source restore");
    let fresh_pages = collect_output_pages(&store, &obs3, &out3, &v_fresh, 16).expect("fresh");
    assert!(verify_output_pages(&fresh_pages) && joined_bytes(&fresh_pages) == APPROVED);

    // Step 13: secret scan across raw projected bytes, JSON metadata, trace, snapshot, status, error, and dirs.
    assert!(store.trace().flush(), "flush trace");
    let frames = entries(&fx.dir).expect("read trace entries");
    let frames_json = serde_json::to_string(&frames).expect("serialize frames");
    let page_json = serde_json::to_string(&fresh_pages).expect("serialize pages");
    let page_bytes = joined_bytes(&fresh_pages);
    let snap_json = serde_json::to_string(&snap).expect("serialize snapshot");
    let status_dbg = format!("{:?}", store.status().expect("status"));
    let denied_dbg = format!(
        "{:?}",
        store
            .output_page(&obs3, &out3, &v_src, p0.next.as_deref(), 8)
            .err()
    );
    let dir_str = fx.dir.to_string_lossy();
    let secrets = [
        CRED,
        "Bearer ",
        HIDDEN_MARKER,
        "reasoning_content",
        "chat.completion.chunk",
        "data: {",
    ];
    for needle in secrets {
        assert!(
            !contains_bytes(&page_bytes, needle.as_bytes()),
            "output_page bytes leaked {needle}"
        );
        assert!(
            !page_json.contains(needle),
            "output_page json leaked {needle}"
        );
        assert!(!frames_json.contains(needle), "trace leaked {needle}");
        assert!(!snap_json.contains(needle), "snapshot leaked {needle}");
        assert!(!status_dbg.contains(needle), "status leaked {needle}");
        assert!(!denied_dbg.contains(needle), "denied error leaked {needle}");
        assert!(!dir_str.contains(needle), "domain path leaked {needle}");
    }
    assert!(
        !scan_dir(&fx.dir.join("observations"), &secrets).expect("scan observations dir"),
        "observations directory leaked restricted bytes"
    );

    let after = store.status().expect("status after fixture");
    assert_eq!(after.tx_head, before.tx_head, "zero business tx increments");
    assert_eq!(after.event_head, before.event_head, "zero event increments");
    assert_eq!(recv.arrivals(), 1, "zero extra outbound across steps 9-13");

    // Step 12d (isolated copy only): irreversible withdraw is terminal.
    drop(store);
    let copy_root = fx._ws.path().join("d-withdraw-copy");
    copy_dir(&fx.dir, &copy_root);
    let copy_store = Store::open(&copy_root).expect("open isolated copy");
    enable_output(&copy_store, 1);
    let (c_obs, c_out) = dual_grant(&copy_store, &fx.creds.p);
    let c_p = copy_store.authenticate(&fx.creds.p).expect("copy auth p");
    let c_view = c_p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("copy capture");
    let c_p0 = copy_store
        .output_page(&c_obs, &c_out, &c_view, None, 8)
        .expect("copy page 0");
    withdraw_source(&copy_store, &fx.creds, &fx.cur_source, "k1-withdraw-copy");
    assert_eq!(
        copy_store
            .output_page(&c_obs, &c_out, &c_view, c_p0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "withdraw invalidates open view"
    );
    assert_eq!(
        copy_store
            .authenticate(&fx.creds.g)
            .expect("copy auth g")
            .set_read(&fx.cur_source, true)
            .err(),
        Some(Error::Withdrawn),
        "withdraw is terminal: set_read(true) must return Withdrawn"
    );
    assert_eq!(
        c_p.capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
            .err(),
        Some(Error::Denied),
        "withdraw is terminal: capture stays denied"
    );
    assert_eq!(
        copy_store
            .output_page(&c_obs, &c_out, &c_view, c_p0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "withdraw is terminal: projection stays denied"
    );
    assert_eq!(recv.arrivals(), 1, "withdraw copy caused zero outbound");
}

// ============================================================================
// 3. C4: undelivered revocation, transitive source revoke, restrict_coverage
// ============================================================================

#[test]
fn f111_revocation_before_first_delivery_and_cross_page_c4_c_fixture_wp05() {
    let recv = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &approved_sse(),
    ));
    let fx = create_fx(recv.port);
    let snap = save_approved(&fx, "c4-revoke");
    let store = Store::open(&fx.dir).expect("Store::open");
    enable_output(&store, 1);
    let p = store.authenticate(&fx.creds.p).expect("auth p");

    // Undelivered capture dropped on Observe or Output retraction.
    let (obs1, out1) = dual_grant(&store, &fx.creds.p);
    let undelivered_a = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture undelivered_a");
    store.trace().retract(&obs1);
    let (obs2, out2) = dual_grant(&store, &fx.creds.p);
    assert_eq!(
        store
            .output_page(&obs2, &out2, &undelivered_a, None, 16)
            .err(),
        Some(Error::Denied),
        "undelivered capture must not survive Observe retraction"
    );

    let undelivered_b = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture undelivered_b");
    store.trace().retract(&out2);
    let (obs3, out3) = dual_grant(&store, &fx.creds.p);
    assert_eq!(
        store
            .output_page(&obs3, &out3, &undelivered_b, None, 16)
            .err(),
        Some(Error::Denied),
        "undelivered capture must not survive Output retraction"
    );

    // restrict_coverage invalidates an open view.
    let v_restrict = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture for restrict_coverage");
    let p0 = store
        .output_page(&obs3, &out3, &v_restrict, None, 8)
        .expect("page 0");
    store
        .trace()
        .restrict_coverage(&obs3)
        .expect("restrict_coverage");
    assert_eq!(
        store
            .output_page(&obs3, &out3, &v_restrict, p0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "restrict_coverage denies continuation"
    );

    // clear_mapping evicts a single output view without harming another.
    let (obs4, out4) = dual_grant(&store, &fx.creds.p);
    let v_drop = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("v_drop");
    let v_keep = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("v_keep");
    assert!(store.trace().clear_mapping(&v_drop));
    assert!(!store.trace().clear_mapping(&v_drop));
    assert_eq!(
        store.output_page(&obs4, &out4, &v_drop, None, 16).err(),
        Some(Error::Denied),
        "evicted view denied"
    );
    let kept = collect_output_pages(&store, &obs4, &out4, &v_keep, 16).expect("kept view");
    assert!(verify_output_pages(&kept));

    // Revoking transitive history source denies mid-view continuation.
    let v_hist = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("v_hist");
    let h0 = store
        .output_page(&obs4, &out4, &v_hist, None, 8)
        .expect("history page 0");
    let g = store.authenticate(&fx.creds.g).expect("auth g");
    g.set_read(&fx.hq_source, false)
        .expect("revoke history source");
    assert_eq!(
        store
            .output_page(&obs4, &out4, &v_hist, h0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "revoking transitive history source denies continuation"
    );
    g.set_read(&fx.hq_source, true)
        .expect("restore history source");

    // Observe and Output are independent capabilities: retracting obs1 does
    // not revoke out1, yet both old (obs1, out1) and mixed (obs2, out1) pairs
    // are rejected when reading output pages.
    assert!(!store.trace().permits(&obs1, Capability::Observe));
    assert!(store.trace().permits(&out1, Capability::Output));
    let v_pair = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture for pair isolation");
    assert_eq!(
        store.output_page(&obs1, &out1, &v_pair, None, 16).err(),
        Some(Error::Denied),
        "old (obs1, out1) denied after obs1 retract"
    );
    assert_eq!(
        store.output_page(&obs2, &out1, &v_pair, None, 16).err(),
        Some(Error::Denied),
        "mixed (obs2, out1) denied across connections"
    );
    store.trace().retract(&out1);
    assert!(!store.trace().permits(&out1, Capability::Output));
    assert_eq!(recv.arrivals(), 1);
}

// ============================================================================
// 4. Cross-principal, cross-connection, masked range, and boot boundary
// ============================================================================

#[test]
fn f111_cross_principal_connection_masked_and_boot_c_fixture_wp05() {
    let recv = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &approved_sse(),
    ));
    let fx = create_fx(recv.port);
    let snap = save_approved(&fx, "c4-bounds");
    let store = Store::open(&fx.dir).expect("Store::open");
    enable_output(&store, 1);
    let p = store.authenticate(&fx.creds.p).expect("auth p");
    let (obs_p1, out_p1) = dual_grant(&store, &fx.creds.p);
    let (obs_p2, out_p2) = dual_grant(&store, &fx.creds.p);
    let (obs_q, out_q) = dual_grant(&store, &fx.creds.q);

    // Invalid capture ranges and mismatched approved bytes are rejected.
    assert_eq!(
        p.capture_saved_output(&snap, APPROVED, 0..0).err(),
        Some(Error::Denied),
        "empty range rejected"
    );
    assert_eq!(
        p.capture_saved_output(&snap, APPROVED, 0..APPROVED.len() + 1)
            .err(),
        Some(Error::Denied),
        "out-of-bounds range rejected"
    );
    assert_eq!(
        p.capture_saved_output(&snap, b"tampered approved text", 0..10)
            .err(),
        Some(Error::Denied),
        "mismatched approved digest rejected"
    );

    let full = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture full");
    assert_eq!(
        store.output_page(&obs_p1, &out_p1, &full, None, 0).err(),
        Some(Error::Denied),
        "max_bytes == 0 rejected"
    );
    // Cross-principal denied.
    assert_eq!(
        store.output_page(&obs_q, &out_q, &full, None, 8).err(),
        Some(Error::Denied),
        "other principal q denied"
    );
    // Cross-connection pair denied.
    assert_eq!(
        store.output_page(&obs_p1, &out_p2, &full, None, 8).err(),
        Some(Error::Denied),
        "mismatched Observe/Output connection denied"
    );
    // Reading page 0 binds view to (obs_p1, out_p1); obs_p2 cannot continue.
    let p0 = store
        .output_page(&obs_p1, &out_p1, &full, None, 8)
        .expect("page 0");
    assert_eq!(
        store
            .output_page(&obs_p2, &out_p2, &full, p0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "different connection cannot continue bound view"
    );

    // Masked subrange: masked == true, complete == false, verify_output_pages == false.
    let masked_view = p
        .capture_saved_output(&snap, APPROVED, 2..14)
        .expect("capture masked");
    let masked_pages =
        collect_output_pages(&store, &obs_p1, &out_p1, &masked_view, 6).expect("masked pages");
    assert_eq!(joined_bytes(&masked_pages), &APPROVED[2..14]);
    assert!(masked_pages.iter().all(|pg| pg.masked && !pg.complete));
    assert!(
        !verify_output_pages(&masked_pages),
        "masked subrange must not pass verify_output_pages"
    );

    // Cold reopen invalidates prior boot's grants and views.
    drop(store);
    let reopened = Store::open(&fx.dir).expect("reopen");
    enable_output(&reopened, 1);
    assert_eq!(
        reopened
            .output_page(&obs_p1, &out_p1, &full, p0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "prior boot grant/view rejected after reopen"
    );
    assert_eq!(recv.arrivals(), 1);
}

// ============================================================================
// 5. Fragment & BeforeSave vs Saved separation (W3)
// ============================================================================

#[test]
fn f111_fragment_and_before_save_vs_saved_c_fixture_wp05() {
    // 5a. Complete stream captured before finish_call -> OutputStage::BeforeSave.
    let recv_ok = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &approved_sse(),
    ));
    let fx_ok = create_fx(recv_ok.port);
    let (_sending_ok, tx_ok) = prepare_and_send(&fx_ok, "before-save");
    {
        let store = Store::open(&fx_ok.dir).expect("open for before_save");
        enable_output(&store, 1);
        let (obs, out) = dual_grant(&store, &fx_ok.creds.p);
        let p = store.authenticate(&fx_ok.creds.p).expect("auth p");
        let view = p
            .capture_fragment(&tx_ok, APPROVED, 0..APPROVED.len())
            .expect("capture before_save");
        let pages = collect_output_pages(&store, &obs, &out, &view, 16).expect("before_save pages");
        assert!(verify_output_pages(&pages));
        assert!(pages.iter().all(|pg| pg.stage == OutputStage::BeforeSave));
        assert_eq!(joined_bytes(&pages), APPROVED);
    }
    let q = Queue::open(&fx_ok.dir, Config::default()).expect("reopen queue");
    let saved_snap = q
        .finish_call(&fx_ok.creds.p, "before-save-finish", tx_ok)
        .expect("finish_call");
    assert_eq!(saved_snap.state, CallState::Saved);
    q.stop(WAIT).expect("stop queue");
    assert_eq!(recv_ok.arrivals(), 1);

    // 5b. Unterminated 200 SSE captured before finish_call -> OutputStage::Fragment.
    let partial = b"partial-frag";
    let sse_partial = sse_body(
        &[
            role_chunk(),
            content_chunk(std::str::from_utf8(partial).expect("utf8")),
        ],
        false,
    );
    let recv_frag =
        LoopbackReceiver::start(http_response("200 OK", "text/event-stream", &sse_partial));
    let fx_frag = create_fx(recv_frag.port);
    let (_sending_frag, tx_frag) = prepare_and_send(&fx_frag, "frag");
    {
        let store = Store::open(&fx_frag.dir).expect("open for fragment");
        enable_output(&store, 1);
        let (obs, out) = dual_grant(&store, &fx_frag.creds.p);
        let p = store.authenticate(&fx_frag.creds.p).expect("auth p");
        let view = p
            .capture_fragment(&tx_frag, partial, 0..partial.len())
            .expect("capture fragment");
        let pages = collect_output_pages(&store, &obs, &out, &view, 6).expect("fragment pages");
        assert_eq!(joined_bytes(&pages), partial);
        assert!(
            pages
                .iter()
                .all(|pg| pg.stage == OutputStage::Fragment && !pg.complete)
        );
        assert!(
            !verify_output_pages(&pages),
            "Fragment must never pass verify_output_pages"
        );
    }
    let q = Queue::open(&fx_frag.dir, Config::default()).expect("reopen queue");
    let unc_snap = q
        .finish_call(&fx_frag.creds.p, "frag-finish", tx_frag)
        .expect("finish_call");
    assert_eq!(unc_snap.state, CallState::Uncertain);
    assert!(unc_snap.saved.is_none());
    assert!(q.saved_output(&fx_frag.creds.p, &unc_snap.slot).is_err());
    q.stop(WAIT).expect("stop queue");
    assert_eq!(recv_frag.arrivals(), 1);
}

// ============================================================================
// 6. HTTP 500 with valid-looking unfinished SSE: reject capture, keep raw
// ============================================================================

#[test]
fn f111_http_500_sse_fragment_rejected_raw_preserved_c_fixture_wp05() {
    let partial = b"partial-http-500";
    let sse_500 = sse_body(
        &[
            role_chunk(),
            content_chunk(std::str::from_utf8(partial).expect("utf8")),
        ],
        false,
    );
    let recv = LoopbackReceiver::start(http_response(
        "500 Internal Server Error",
        "text/event-stream",
        &sse_500,
    ));
    let fx = create_fx(recv.port);
    let (_sending, tx) = prepare_and_send(&fx, "http-500");

    // Raw response frame is preserved verbatim for diagnostics.
    assert_eq!(tx.raw(), sse_500.as_slice(), "HTTP 500 raw body preserved");

    // capture_fragment refuses non-200 HTTP bodies even when they parse as SSE.
    {
        let store = Store::open(&fx.dir).expect("open store");
        enable_output(&store, 1);
        let p = store.authenticate(&fx.creds.p).expect("auth p");
        assert_eq!(
            p.capture_fragment(&tx, partial, 0..partial.len()).err(),
            Some(Error::Denied),
            "HTTP 500 SSE-shaped body must not become a readable fragment"
        );
    }

    let q = Queue::open(&fx.dir, Config::default()).expect("reopen queue");
    let snap = q
        .finish_call(&fx.creds.p, "http-500-finish", tx)
        .expect("finish_call");
    assert_eq!(snap.state, CallState::Uncertain);
    assert!(snap.saved.is_none());
    assert!(q.saved_output(&fx.creds.p, &snap.slot).is_err());
    q.stop(WAIT).expect("stop queue");
    assert_eq!(recv.arrivals(), 1, "no retry after HTTP 500");
}

// ============================================================================
// 7. 200 SSE echoing synthetic credential across frames: scrub & no Saved
// ============================================================================

#[test]
fn f111_sse_200_cross_frame_credential_echo_scrubbed_c_fixture_wp05() {
    let split_a = "prefix controlled-";
    let split_b = "key suffix";
    let combined = format!("{split_a}{split_b}");
    assert!(combined.contains(CRED));
    assert!(!split_a.contains(CRED) && !split_b.contains(CRED));

    for (label, has_stop, done) in [
        ("terminated", true, true),
        ("stop_no_done", true, false),
        ("unterminated", false, false),
    ] {
        let mut frames = vec![role_chunk(), content_chunk(split_a), content_chunk(split_b)];
        if has_stop {
            frames.push(chunk(json!({}), json!("stop")));
        }
        let body = sse_body(&frames, done);
        let recv = LoopbackReceiver::start(http_response("200 OK", "text/event-stream", &body));
        let fx = create_fx(recv.port);
        let (_sending, tx) = prepare_and_send(&fx, label);

        assert!(
            tx.raw().is_empty(),
            "{label}: raw stream echoing credential across frames must be cleared"
        );
        {
            let store = Store::open(&fx.dir).expect("open store");
            enable_output(&store, 1);
            let p = store.authenticate(&fx.creds.p).expect("auth p");
            assert_eq!(
                p.capture_fragment(&tx, combined.as_bytes(), 0..combined.len())
                    .err(),
                Some(Error::Denied),
                "{label}: echoed credential stream cannot be captured"
            );
        }

        let q = Queue::open(&fx.dir, Config::default()).expect("reopen queue");
        let snap = q
            .finish_call(&fx.creds.p, &format!("{label}-finish"), tx)
            .expect("finish_call");
        assert_eq!(snap.state, CallState::Uncertain, "{label}: Uncertain");
        assert!(snap.saved.is_none(), "{label}: no Saved");
        assert!(
            q.saved_output(&fx.creds.p, &snap.slot).is_err(),
            "{label}: no saved_output"
        );
        q.stop(WAIT).expect("stop queue");

        let snap_json = serde_json::to_string(&snap).expect("serialize snapshot");
        assert!(!snap_json.contains(CRED), "{label}: Snapshot leaked CRED");
        assert!(
            !scan_dir(&fx.dir, &[CRED]).expect("scan domain dir"),
            "{label}: domain directory leaked CRED"
        );
        assert_eq!(recv.arrivals(), 1, "{label}: single arrival, no retry");
    }
}

// ============================================================================
// 8. c29 StageEvidence predicate
// ============================================================================

#[test]
fn c29_stage_evidence_is_public_answer_r1_wp05() {
    for kind in [
        OutputKind::Text,
        OutputKind::Proposal,
        OutputKind::Maintenance,
    ] {
        for adopted in [false, true] {
            for main_committed in [false, true] {
                let ev = StageEvidence {
                    kind,
                    adopted,
                    main_committed,
                };
                let want = kind == OutputKind::Text && adopted && main_committed;
                assert_eq!(
                    ev.is_public_answer(),
                    want,
                    "kind={kind:?} adopted={adopted} main_committed={main_committed}"
                );
            }
        }
    }
}

// ============================================================================
// 9. C5: observation loss allows business progress; recovery does not unblock
// ============================================================================

#[test]
fn c5_observation_loss_continues_and_recovery_does_not_unblock_c_fixture_wp05() {
    let recv_d = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &approved_sse(),
    ));
    let fx_d = create_fx(recv_d.port);
    let snap_d = save_approved(&fx_d, "c5-d");
    assert_eq!(recv_d.arrivals(), 1);

    let store = Store::open(&fx_d.dir).expect("Store::open");
    enable_output(&store, 1);
    let (obs, out) = dual_grant(&store, &fx_d.creds.p);
    let t = store.trace();
    t.control(Some(Arc::new(|point, _| crate::trace::Control {
        fail_io: point == Point::Append,
        ..Default::default()
    })));

    // Business write and Call output projection both succeed while observation writer is impaired.
    let p = store.authenticate(&fx_d.creds.p).expect("auth p");
    let r = p
        .append("c5-unrelated-write", "progress during trace failure", None)
        .expect("append succeeds despite observation loss");
    let view = p
        .capture_saved_output(&snap_d, APPROVED, 0..APPROVED.len())
        .expect("capture_saved_output succeeds under observation loss");
    let pages = collect_output_pages(&store, &obs, &out, &view, 16)
        .expect("output_page succeeds under observation loss");
    assert!(verify_output_pages(&pages) && joined_bytes(&pages) == APPROVED);
    assert!(!t.flush(), "observation writer must report failure");
    assert!(t.status().impaired, "trace health marked impaired");
    assert!(p.receipt("c5-unrelated-write").expect("receipt") == Some(r));

    // Recover observation; business state and Saved slot remain intact.
    t.control(None);
    assert!(t.recover(), "observation recovers");
    assert!(!t.status().impaired, "trace health cleared");
    drop(store);

    // Recovered observation never mints a fresh permit for the already Saved slot.
    let q = Queue::open(&fx_d.dir, Config::default()).expect("reopen queue");
    assert_eq!(
        q.begin_send(&fx_d.creds.p, "c5-d-begin", fx_d.plan.clone(), CRED.into())
            .err(),
        Some(Error::Conflict),
        "replay begin_send stays Conflict after trace recovery"
    );
    assert_eq!(
        q.saved_output(&fx_d.creds.p, &snap_d.slot)
            .expect("saved output intact"),
        APPROVED
    );
    q.stop(WAIT).expect("stop queue");
    assert_eq!(recv_d.arrivals(), 1, "zero extra outbound on d");

    // Isolated healthy domain e progresses independently.
    let recv_e = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &approved_sse(),
    ));
    let fx_e = create_fx(recv_e.port);
    let snap_e = save_approved(&fx_e, "c5-e");
    assert_eq!(snap_e.state, CallState::Saved);
    assert_eq!(recv_e.arrivals(), 1);
}

// ============================================================================
// 10. K2 C4: transitive ancestor revocation with unrelated U remaining readable
// ============================================================================

#[test]
fn c4_transitive_ancestor_revocation_and_unrelated_u_c_fixture_wp05() {
    let recv = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &approved_sse(),
    ));
    let (fx, u_source) = create_fx_transitive(recv.port);
    let snap = save_approved(&fx, "c4-transitive");
    let store = Store::open(&fx.dir).expect("Store::open");
    enable_output(&store, 1);
    let (obs, out) = dual_grant(&store, &fx.creds.p);
    let p = store.authenticate(&fx.creds.p).expect("auth p");
    let g = store.authenticate(&fx.creds.g).expect("auth g");

    let v_open = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture before transitive revoke");
    let p0 = store
        .output_page(&obs, &out, &v_open, None, 8)
        .expect("page 0 before revoke");

    // Revoke HQ, which is NOT directly listed in plan.history (only via ha dependencies).
    g.set_read(&fx.hq_source, false)
        .expect("revoke transitive ancestor HQ");
    assert_eq!(
        store
            .output_page(&obs, &out, &v_open, p0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "open view denied on transitive HQ revocation"
    );
    assert_eq!(
        p.capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
            .err(),
        Some(Error::Denied),
        "new capture denied while transitive HQ is revoked"
    );
    // Unrelated source U remains readable during HQ revocation.
    let u_page = p
        .read(&u_source, 0, 64)
        .expect("unrelated U stays readable during HQ revoke");
    assert!(u_page.done && u_page.bytes == b"Synthetic unrelated source U for 4C.");

    // Restore HQ: old view stays invalidated; fresh capture and projection succeed.
    g.set_read(&fx.hq_source, true)
        .expect("restore transitive ancestor HQ");
    assert_eq!(
        store
            .output_page(&obs, &out, &v_open, p0.next.as_deref(), 8)
            .err(),
        Some(Error::Denied),
        "old view remains invalidated after HQ restore"
    );
    let v_fresh = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("fresh capture after HQ restore");
    let fresh = collect_output_pages(&store, &obs, &out, &v_fresh, 16).expect("fresh pages");
    assert!(verify_output_pages(&fresh) && joined_bytes(&fresh) == APPROVED);
    assert_eq!(recv.arrivals(), 1);
}

// ============================================================================
// 11. K2 c10/c11: forged Saved captures & 3-page single-point mutations
// ============================================================================

#[test]
fn c10_c11_forged_saved_and_output_page_mutations_c_fixture_wp05() {
    let recv = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &approved_sse(),
    ));
    let fx = create_fx(recv.port);
    let snap = save_approved(&fx, "c10-c11");
    let store = Store::open(&fx.dir).expect("Store::open");
    enable_output(&store, 1);
    let (obs, out) = dual_grant(&store, &fx.creds.p);
    let p = store.authenticate(&fx.creds.p).expect("auth p");

    // c10: forged Saved call/attempt/state/stop/digest rejected by capture_saved_output.
    let mut forged_slot = snap.clone();
    forged_slot.slot.ordinal += 1;
    assert_eq!(
        p.capture_saved_output(&forged_slot, APPROVED, 0..APPROVED.len())
            .err(),
        Some(Error::Invalid),
        "non-zero call slot ordinal rejected as Invalid"
    );
    let mut forged_attempt = snap.clone();
    forged_attempt.current_attempt = Some(digest(b"forged-attempt"));
    assert_eq!(
        p.capture_saved_output(&forged_attempt, APPROVED, 0..APPROVED.len())
            .err(),
        Some(Error::Denied),
        "forged attempt rejected"
    );
    let mut forged_state = snap.clone();
    forged_state.state = CallState::Uncertain;
    assert_eq!(
        p.capture_saved_output(&forged_state, APPROVED, 0..APPROVED.len())
            .err(),
        Some(Error::Denied),
        "forged non-Saved state rejected"
    );
    let mut forged_stop = snap.clone();
    forged_stop.saved.as_mut().expect("saved").stop = Stop::Length;
    assert_eq!(
        p.capture_saved_output(&forged_stop, APPROVED, 0..APPROVED.len())
            .err(),
        Some(Error::Denied),
        "forged stop rejected"
    );
    let mut forged_digest = snap.clone();
    forged_digest.saved.as_mut().expect("saved").output_digest = digest(b"other");
    assert_eq!(
        p.capture_saved_output(&forged_digest, APPROVED, 0..APPROVED.len())
            .err(),
        Some(Error::Denied),
        "forged output_digest rejected"
    );

    // c11: 3-page baseline and single-point mutations on verify_output_pages.
    let view = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture 3-page baseline");
    let pages = collect_output_pages(&store, &obs, &out, &view, 12).expect("3-page projection");
    assert_eq!(pages.len(), 3, "baseline must have 3 pages");
    assert!(verify_output_pages(&pages), "3-page baseline valid");

    // Order swap.
    let mut swapped = pages.clone();
    swapped.swap(0, 1);
    assert!(!verify_output_pages(&swapped), "swapped order rejected");

    // Missing page.
    let missing = vec![pages[0].clone(), pages[2].clone()];
    assert!(!verify_output_pages(&missing), "missing page rejected");

    // Duplicate page.
    let dup = vec![
        pages[0].clone(),
        pages[1].clone(),
        pages[1].clone(),
        pages[2].clone(),
    ];
    assert!(!verify_output_pages(&dup), "duplicate page rejected");

    // Length mismatch (re-signed page_digest to isolate length check).
    let mut bad_len = pages.clone();
    bad_len[1].length += 1;
    bad_len[1].page_digest = page_checksum(&bad_len[1]);
    assert!(!verify_output_pages(&bad_len), "length mismatch rejected");

    // Equal-length different bytes (re-signed page_digest, digest unchanged).
    let mut eq_diff = pages.clone();
    eq_diff[1].bytes[0] ^= 0x01;
    eq_diff[1].page_digest = page_checksum(&eq_diff[1]);
    assert!(
        !verify_output_pages(&eq_diff),
        "equal-length different bytes rejected"
    );

    // Page digest (inner digest) mismatch.
    let mut bad_inner = pages.clone();
    bad_inner[1].digest = digest(b"wrong-inner");
    bad_inner[1].page_digest = page_checksum(&bad_inner[1]);
    assert!(
        !verify_output_pages(&bad_inner),
        "inner digest mismatch rejected"
    );

    // Set digest (outer digest) mismatch.
    let mut bad_set = pages.clone();
    bad_set[1].set_digest = digest(b"wrong-set");
    bad_set[1].page_digest = page_checksum(&bad_set[1]);
    assert!(
        !verify_output_pages(&bad_set),
        "set_digest mismatch rejected"
    );

    // Page checksum (page_digest) mismatch.
    let mut bad_chk = pages.clone();
    bad_chk[1].page_digest = digest(b"wrong-page-checksum");
    assert!(
        !verify_output_pages(&bad_chk),
        "page_digest mismatch rejected"
    );

    // Last-page complete flag false.
    let mut bad_last_complete = pages.clone();
    bad_last_complete[2].complete = false;
    bad_last_complete[2].page_digest = page_checksum(&bad_last_complete[2]);
    assert!(
        !verify_output_pages(&bad_last_complete),
        "last page complete=false rejected"
    );

    // Last-page next Some(...) instead of None.
    let mut bad_last_next = pages.clone();
    bad_last_next[2].next = Some(digest(b"trailing"));
    bad_last_next[2].page_digest = page_checksum(&bad_last_next[2]);
    assert!(
        !verify_output_pages(&bad_last_next),
        "last page next=Some rejected"
    );
    assert_eq!(recv.arrivals(), 1);
}

// ============================================================================
// 12. K2 f111: provider.reused frame output binding & decode_detail cases
// ============================================================================

#[test]
fn f111_provider_reused_frame_output_binding_and_decode_c_fixture_wp05() {
    let recv = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &approved_sse(),
    ));
    let fx = create_fx(recv.port);
    let snap = save_approved(&fx, "f111-reused-frame");
    let store = Store::open(&fx.dir).expect("Store::open");
    enable_output(&store, 1);
    let p = store.authenticate(&fx.creds.p).expect("auth p");
    let view = p
        .capture_saved_output(&snap, APPROVED, 0..APPROVED.len())
        .expect("capture_saved_output");
    let t = store.trace();
    assert!(t.flush(), "flush trace");

    let frame = find_frame(&fx.dir, "provider", "reused");
    assert_eq!(frame["output"], json!(digest(view.as_bytes())));
    assert_eq!(frame["proof"], json!("source"));
    assert_eq!(frame["call"]["state"], json!("Saved"));
    assert_eq!(frame["call"]["stop"], json!("End"));
    // Positive decode_detail on real provider.reused frame.
    t.decode_detail(&serde_json::to_vec(&frame).expect("serialize frame"))
        .expect("valid provider.reused frame must decode");

    // Negative single-field mutations must return Err(Error::Invalid).
    let mut missing_output = frame.clone();
    missing_output
        .as_object_mut()
        .expect("obj")
        .remove("output");
    assert_eq!(
        t.decode_detail(&serde_json::to_vec(&missing_output).expect("json"))
            .err(),
        Some(Error::Invalid),
        "provider.reused without output rejected"
    );

    let mut bad_output = frame.clone();
    bad_output
        .as_object_mut()
        .expect("obj")
        .insert("output".into(), json!("not-a-digest"));
    assert_eq!(
        t.decode_detail(&serde_json::to_vec(&bad_output).expect("json"))
            .err(),
        Some(Error::Invalid),
        "provider.reused with invalid output digest rejected"
    );

    let mut bad_proof = frame.clone();
    bad_proof
        .as_object_mut()
        .expect("obj")
        .insert("proof".into(), json!("none"));
    assert_eq!(
        t.decode_detail(&serde_json::to_vec(&bad_proof).expect("json"))
            .err(),
        Some(Error::Invalid),
        "provider.reused with wrong proof rejected"
    );

    let mut bad_state = frame.clone();
    bad_state["call"]["state"] = json!("Sending");
    assert_eq!(
        t.decode_detail(&serde_json::to_vec(&bad_state).expect("json"))
            .err(),
        Some(Error::Invalid),
        "provider.reused with non-Saved state rejected"
    );

    let mut bad_stop = frame.clone();
    bad_stop["call"]["stop"] = json!("Length");
    assert_eq!(
        t.decode_detail(&serde_json::to_vec(&bad_stop).expect("json"))
            .err(),
        Some(Error::Invalid),
        "provider.reused with non-End stop rejected"
    );
    assert_eq!(recv.arrivals(), 1);
}

// ============================================================================
// 12b. W2/c13 transport credential counterexamples (arguments, reasoning, JSON)
// ============================================================================

#[test]
fn w2_c13_transport_credential_counterexamples_c_fixture_wp05() {
    let tool_args_sse = sse_body(
        &[
            role_chunk(),
            chunk(
                json!({
                    "tool_calls": [{
                        "index": 0,
                        "id": "call_cred_1",
                        "type": "function",
                        "function": { "name": "lookup", "arguments": "{\"k\":\"controlled-" }
                    }]
                }),
                Value::Null,
            ),
            chunk(
                json!({
                    "tool_calls": [{
                        "index": 0,
                        "function": { "arguments": "key\"}" }
                    }]
                }),
                json!("tool_calls"),
            ),
        ],
        true,
    );
    let reasoning_sse = sse_body(
        &[
            role_chunk(),
            chunk(
                json!({ "reasoning_content": "pre controlled-" }),
                Value::Null,
            ),
            chunk(json!({ "reasoning_content": "key post" }), Value::Null),
            chunk(json!({}), json!("stop")),
        ],
        true,
    );
    let nested_err = br#"{"error":{"message":"rejected","detail":{"token":"controlled-key"}}}"#;
    let key_name_err = br#"{"error":{"controlled-key":"denied"}}"#;
    let escaped_err = br#"{"error":{"message":"\u0063ontrolled-key"}}"#;
    let http_500_split_sse = sse_body(
        &[
            role_chunk(),
            content_chunk("err controlled-"),
            content_chunk("key tail"),
        ],
        false,
    );

    let cases: [(&str, Vec<u8>); 6] = [
        (
            "tool_args_split",
            http_response("200 OK", "text/event-stream", &tool_args_sse),
        ),
        (
            "reasoning_split",
            http_response("200 OK", "text/event-stream", &reasoning_sse),
        ),
        (
            "nested_json_error",
            http_response("429 Too Many Requests", "application/json", nested_err),
        ),
        (
            "json_key_name",
            http_response("400 Bad Request", "application/json", key_name_err),
        ),
        (
            "json_escaped_error",
            http_response("429 Too Many Requests", "application/json", escaped_err),
        ),
        (
            "http_500_sse_split",
            http_response(
                "500 Internal Server Error",
                "text/event-stream",
                &http_500_split_sse,
            ),
        ),
    ];

    for (label, response) in cases {
        let recv = LoopbackReceiver::start(response);
        let fx = create_fx(recv.port);
        let (_sending, tx) = prepare_and_send(&fx, label);
        assert!(
            tx.raw().is_empty(),
            "{label}: transport must clear raw bytes containing credential"
        );
        {
            let store = Store::open(&fx.dir).expect("open store");
            enable_output(&store, 1);
            let p = store.authenticate(&fx.creds.p).expect("auth p");
            assert_eq!(
                p.capture_fragment(&tx, CRED.as_bytes(), 0..CRED.len())
                    .err(),
                Some(Error::Denied),
                "{label}: scrubbed response cannot be captured"
            );
        }
        let q = Queue::open(&fx.dir, Config::default()).expect("reopen queue");
        let snap = q
            .finish_call(&fx.creds.p, &format!("{label}-finish"), tx)
            .expect("finish_call");
        assert_eq!(snap.state, CallState::Uncertain, "{label}: Uncertain");
        assert!(snap.saved.is_none(), "{label}: no Saved");
        assert!(
            q.saved_output(&fx.creds.p, &snap.slot).is_err(),
            "{label}: no saved_output"
        );
        q.stop(WAIT).expect("stop queue");
        let snap_json = serde_json::to_string(&snap).expect("serialize snapshot");
        assert!(!snap_json.contains(CRED), "{label}: Snapshot leaked CRED");
        assert!(
            !scan_dir(&fx.dir, &[CRED]).expect("scan domain dir"),
            "{label}: domain dir leaked CRED"
        );
        assert_eq!(recv.arrivals(), 1, "{label}: single arrival, no retry");
    }
}

// ============================================================================
// 12c. 4C TransferFacts, retry_parent, first_failure & normal omission
// ============================================================================

#[test]
fn r0_call_transfer_facts_and_retry_parent_c_fixture_wp05() {
    // Normal mode omits transfer and first_failure from trace call frames.
    {
        let recv = LoopbackReceiver::start(http_response(
            "200 OK",
            "text/event-stream",
            &approved_sse(),
        ));
        let fx = create_fx(recv.port);
        let _snap = save_approved(&fx, "normal-no-facts");
        assert_eq!(recv.arrivals(), 1);
        let finish_frame = find_frame(&fx.dir, "call_finish", "end");
        let call_obj = finish_frame.get("call").expect("call object present");
        assert!(call_obj.get("transfer").is_none(), "normal omits transfer");
        assert!(
            call_obj.get("first_failure").is_none(),
            "normal omits first_failure"
        );
    }

    // Fixture mode: 429 on request 1, 200 SSE on request 2, observed on the same Queue.
    let first_reply = http_response(
        "429 Too Many Requests",
        "application/json",
        br#"{"error":{"type":"rate_limit_exceeded","accepted":false,"message":"slow down"}}"#,
    );
    let second_reply = http_response("200 OK", "text/event-stream", &approved_sse());
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind seq loopback");
    let port = listener.local_addr().expect("local addr").port();
    let arrivals = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let (seen, halt) = (Arc::clone(&arrivals), Arc::clone(&stop));
    let worker = thread::Builder::new()
        .name("wp05-4c-seq-receiver".into())
        .spawn(move || {
            for conn in listener.incoming() {
                if halt.load(SeqCst) {
                    break;
                }
                let Ok(mut stream) = conn else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                if drain_request(&mut stream) {
                    let idx = seen.fetch_add(1, SeqCst);
                    let bytes = if idx == 0 {
                        &first_reply
                    } else {
                        &second_reply
                    };
                    let _ = stream.write_all(bytes);
                    let _ = stream.flush();
                }
                let _ = stream.shutdown(Shutdown::Both);
            }
        })
        .expect("spawn seq receiver");

    let fx = create_fx(port);
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    let p_tok = fx.creds.p.clone();
    let obs = q
        .call_job(CallJob::Read, "r0-cfg-grant", 0, move |store| {
            enable_output(store, 1);
            let (obs, _) = dual_grant(store, &p_tok);
            Ok(obs)
        })
        .expect("configure fixture and grant Observe on same Queue");

    let p = fx.creds.p.as_str();
    let prep = q
        .prepare_call(p, "r0-prep", fx.plan.clone())
        .expect("prepare_call");
    assert_eq!(prep.state, CallState::Prepared);

    let permit1 = q
        .begin_send(p, "r0-begin-1", fx.plan.clone(), CRED.into())
        .expect("begin_send 1");
    let tx1 = permit1.send();
    let snap1 = q.finish_call(p, "r0-finish-1", tx1).expect("finish_call 1");
    assert_eq!(snap1.attempts, 1);
    assert_ne!(snap1.state, CallState::Saved);

    thread::sleep(Duration::from_millis(fx.plan.backoff_ms + 25));

    let permit2 = q
        .begin_send(p, "r0-begin-2", fx.plan.clone(), CRED.into())
        .expect("begin_send 2 after 429");
    let tx2 = permit2.send();
    let snap2 = q.finish_call(p, "r0-finish-2", tx2).expect("finish_call 2");
    assert_eq!(snap2.state, CallState::Saved);
    assert_eq!(snap2.attempts, 2);

    let obs_ev = obs.clone();
    let page = q
        .call_job(CallJob::Read, "r0-evidence", 0, move |store| {
            store.evidence(&obs_ev, "", None, 1024)
        })
        .expect("Store::evidence via CallJob::Read");

    let begin_calls: Vec<_> = page
        .rows
        .iter()
        .filter(|r| r.operation == "call_begin" && r.stage == "end")
        .filter_map(|r| r.call.as_ref())
        .collect();
    assert!(!begin_calls.is_empty(), "call_begin end row present");
    for c in begin_calls {
        assert_eq!(c.outbound, None, "call_begin has intent only");
        assert_eq!(c.first_byte, None);
        assert_eq!(c.first_frame, None);
        assert_eq!(c.first_visible, None);
        assert_eq!(c.terminal, None);
    }

    let mut finish_calls: Vec<_> = page
        .rows
        .iter()
        .filter(|r| r.operation == "call_finish" && r.stage == "end")
        .filter_map(|r| r.call.as_ref())
        .collect();
    finish_calls.sort_by_key(|c| c.attempts.unwrap_or(0));
    assert_eq!(finish_calls.len(), 2, "two call_finish end rows");

    let f1 = finish_calls[0];
    assert_eq!(f1.outbound, Some(true), "429 sent request body");
    assert_eq!(f1.first_byte, Some(true), "429 received error body byte");
    assert_eq!(f1.first_frame, Some(false), "429 has no SSE frame");
    assert_eq!(f1.first_visible, Some(false));
    assert_eq!(f1.terminal, Some(false));
    assert_eq!(f1.first_failure.as_deref(), Some("rate_limited"));

    let f2 = finish_calls[1];
    assert_eq!(f2.outbound, Some(true));
    assert_eq!(f2.first_byte, Some(true));
    assert_eq!(f2.first_frame, Some(true));
    assert_eq!(f2.first_visible, Some(true));
    assert_eq!(f2.terminal, Some(true));
    assert_eq!(f2.first_failure.as_deref(), Some("rate_limited"));
    assert!(f2.retry_parent.is_some(), "retry_parent links attempt 1");
    assert_eq!(
        f2.retry_parent, f1.attempt,
        "retry_parent matches attempt 1"
    );

    q.stop(WAIT).expect("stop queue");
    stop.store(true, SeqCst);
    let _ = TcpStream::connect(("127.0.0.1", port));
    let _ = worker.join();
    assert_eq!(arrivals.load(SeqCst), 2, "exact 429 then 200 arrivals");
}

// ============================================================================
// 12d. Incomplete call_step closes Call projection while U remains readable
// ============================================================================

#[test]
fn r0_trace_incomplete_call_step_closes_projection_c_fixture_wp05() {
    let recv = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &approved_sse(),
    ));
    let (fx, u_source) = create_fx_transitive(recv.port);
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    let p_tok = fx.creds.p.clone();
    let g_tok = fx.creds.g.clone();
    let hq = fx.hq_source.clone();
    let obs = q
        .call_job(CallJob::Read, "r0-step-cfg", 0, move |store| {
            enable_output(store, 1);
            let (obs, _) = dual_grant(store, &p_tok);
            // Revoke transitive HQ so call_sources fails before call_sources_checked(true),
            // emitting a call operation whose end frame lacks a consecutive call_step.
            store.authenticate(&g_tok)?.set_read(&hq, false)?;
            Ok(obs)
        })
        .expect("configure fixture and revoke HQ");

    let denied_call = q
        .prepare_call(&fx.creds.p, "r0-incomplete-step", fx.plan.clone())
        .err();
    assert_eq!(denied_call, Some(Error::Denied));

    let p_read = fx.creds.p.clone();
    let u_read = u_source.clone();
    let (u_bytes, u_done, page) = q
        .call_job(CallJob::Read, "r0-step-ev", 0, move |store| {
            let p = store.authenticate(&p_read)?;
            let u_page = p.read(&u_read, 0, 64)?;
            assert!(store.trace().flush(), "flush trace");
            let ev = store.evidence(&obs, "", None, 1024)?;
            Ok((u_page.bytes, u_page.done, ev))
        })
        .expect("read unrelated U and evidence");

    assert!(u_done && u_bytes == b"Synthetic unrelated source U for 4C.");
    // Revoking HQ bumps grant_revision so assemble() rejects at host.rs:40 before
    // call_sources_checked(true); view.rs excludes the incomplete attempt from
    // allowed and sets permission = false, which takes precedence over stages.
    assert_eq!(
        page.coverage,
        crate::trace::CoverageState::Restricted,
        "incomplete call_step excluded from allowed marks coverage Restricted"
    );
    assert!(page.gap, "incomplete call_step sets gap");
    assert!(
        page.rows.iter().all(|r| r.call.is_none()),
        "incomplete call attempt must not project Call details"
    );
    q.stop(WAIT).expect("stop queue");
    assert_eq!(recv.arrivals(), 0, "zero outbound on denied prepare_call");
}

#[test]
fn r0_trace_paired_complete_and_dropped_call_step_c_fixture_wp05() {
    let text = std::str::from_utf8(APPROVED).expect("utf8 approved");
    let sse_with_usage = sse_body(
        &[
            role_chunk(),
            content_chunk(&text[..12]),
            content_chunk(&text[12..]),
            chunk(json!({}), json!("stop")),
            json!({
                "id": REMOTE_ID,
                "object": "chat.completion.chunk",
                "created": 1_900_000_000u64,
                "model": MODEL,
                "choices": [],
                "usage": {
                    "prompt_tokens": 100,
                    "completion_tokens": 20,
                    "prompt_cache_hit_tokens": 40,
                    "prompt_cache_miss_tokens": 60,
                    "completion_tokens_details": { "reasoning_tokens": 0 }
                }
            }),
        ],
        true,
    );
    let recv = LoopbackReceiver::start(http_response(
        "200 OK",
        "text/event-stream",
        &sse_with_usage,
    ));
    let (fx, u_source) = create_fx_transitive(recv.port);
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    let p_tok = fx.creds.p.clone();
    let obs = q
        .call_job(CallJob::Read, "r0-pair-cfg", 0, move |store| {
            enable_output(store, 1);
            let (obs, _) = dual_grant(store, &p_tok);
            Ok(obs)
        })
        .expect("configure fixture and grant Observe");

    // Complete attempt under the same permission and dependencies.
    let p = fx.creds.p.as_str();
    let prep = q
        .prepare_call(p, "r0-pair-prep", fx.plan.clone())
        .expect("prepare_call");
    assert_eq!(prep.state, CallState::Prepared);
    let permit = q
        .begin_send(p, "r0-pair-begin", fx.plan.clone(), CRED.into())
        .expect("begin_send");
    let tx = permit.send();
    let snap = q.finish_call(p, "r0-pair-finish", tx).expect("finish_call");
    assert_eq!(snap.state, CallState::Saved);
    assert_eq!(recv.arrivals(), 1);

    // Flush complete attempt frames, then park the observation worker so a
    // subsequent call_snapshot with identical permission and dependencies drops
    // its trailing frames (missing dependency / end call_step).
    let (parked_tx, parked_rx) = std::sync::mpsc::sync_channel::<()>(1);
    let (release_tx, release_rx) = std::sync::mpsc::sync_channel::<()>(1);
    let release_rx = Arc::new(std::sync::Mutex::new(release_rx));
    let armed = Arc::new(AtomicBool::new(true));
    let queue_cap = q
        .call_job(CallJob::Read, "r0-pair-park", 0, move |store| {
            let t = store.trace();
            assert!(t.flush(), "flush complete attempt before parking");
            let cap = t.ready().queue;
            let armed_hook = Arc::clone(&armed);
            let rx_hook = Arc::clone(&release_rx);
            t.control(Some(Arc::new(move |point, _| {
                if point == Point::Append && armed_hook.swap(false, SeqCst) {
                    let _ = parked_tx.send(());
                    let _ = rx_hook
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .recv_timeout(WAIT);
                }
                crate::trace::Control::default()
            })));
            assert!(t.mark(), "enqueue lifecycle mark to park worker");
            parked_rx
                .recv_timeout(WAIT)
                .expect("observation worker parked");
            let fill = cap.saturating_sub(2);
            for _ in 0..fill {
                assert!(t.try_queue_flush(), "fill observation queue");
            }
            Ok(cap)
        })
        .expect("park observation worker and fill queue");
    assert!(queue_cap >= 4, "expected bounded observation queue");

    // Same permission, same dependencies: only start + first dependency fit.
    let seen_snap = q
        .call_snapshot(p, &snap.slot)
        .expect("call_snapshot")
        .expect("snapshot exists");
    assert_eq!(seen_snap.state, CallState::Saved);

    // Release parked worker, drain, and read unrelated U + evidence.
    let _ = release_tx.send(());
    let p_read = fx.creds.p.clone();
    let u_read = u_source.clone();
    let (u_bytes, u_done, page) = q
        .call_job(CallJob::Read, "r0-pair-ev", 0, move |store| {
            let t = store.trace();
            t.control(None);
            assert!(t.flush(), "flush trace after unparking");
            let p = store.authenticate(&p_read)?;
            let u_page = p.read(&u_read, 0, 64)?;
            let ev = store.evidence(&obs, "", None, 1024)?;
            Ok((u_page.bytes, u_page.done, ev))
        })
        .expect("read unrelated U and evidence");

    assert!(u_done && u_bytes == b"Synthetic unrelated source U for 4C.");
    assert!(page.gap, "dropped call_step must set gap");
    assert_eq!(
        page.coverage,
        crate::trace::CoverageState::Restricted,
        "dropped call_step excluded from allowed sets Restricted"
    );
    assert!(
        !page.rows.iter().any(|r| r.operation == "call_snapshot"),
        "incomplete call_snapshot attempt must disappear completely"
    );
    let finish_row = page
        .rows
        .iter()
        .find(|r| r.operation == "call_finish" && r.stage == "end")
        .expect("complete call_finish end row must remain visible");
    let finish_call = finish_row.call.as_ref().expect("call projection present");
    let usage = finish_call
        .usage
        .as_ref()
        .expect("usage present on complete attempt");
    assert_eq!(usage.input, crate::call::Metric::Known(100));
    assert_eq!(usage.output, crate::call::Metric::Known(20));
    assert_eq!(usage.cache_read, crate::call::Metric::Known(40));
    assert_eq!(usage.cache_write, crate::call::Metric::Unsupported);
    q.stop(WAIT).expect("stop queue");
    assert_eq!(recv.arrivals(), 1, "single outbound arrival");
}

// ============================================================================
// 13. K2 C5: lock loss blocks new Call dispatch; restore keeps Saved receipt
// ============================================================================

mod tests_lockloss {
    use super::*;

    #[test]
    fn c5_lock_loss_blocks_call_dispatch_and_reopen_reconciles_c_fixture_wp05() {
        let recv = LoopbackReceiver::start(http_response(
            "200 OK",
            "text/event-stream",
            &approved_sse(),
        ));
        let fx = create_fx(recv.port);
        let snap = save_approved(&fx, "c5-lockloss");
        assert_eq!(recv.arrivals(), 1);

        let lock_src = fx.dir.join("writer.lock");
        let lock_dst = fx.dir.join("writer.lock.moved");
        let armed = Arc::new(AtomicBool::new(true));
        let cfg = Config {
            hook: Some(Arc::new(move |pt| {
                if pt == "before_dispatch" && armed.swap(false, SeqCst) {
                    std::fs::rename(&lock_src, &lock_dst).expect("rename writer.lock");
                }
            })),
            ..Config::default()
        };

        let q = Queue::open(&fx.dir, cfg).expect("Queue::open");
        let first_err = q
            .prepare_call(&fx.creds.p, "c5-ll-prepare", fx.plan.clone())
            .err();
        assert_eq!(
            first_err,
            Some(Error::Stopped),
            "lock loss before dispatch must stop prepare_call"
        );
        wait_phase(&q, Phase::Failed);
        assert_eq!(q.control().first, Some(Error::Domain));
        assert_eq!(
            q.begin_send(&fx.creds.p, "c5-ll-begin", fx.plan.clone(), CRED.into())
                .err(),
            Some(Error::Stopped),
            "new dispatch blocked after lock loss"
        );
        assert!(q.stop(WAIT).is_err(), "stop reports fatal lock loss");
        drop(q);

        // Restore lock file only after writer stopped, then reopen and verify Saved receipt.
        std::fs::rename(fx.dir.join("writer.lock.moved"), fx.dir.join("writer.lock"))
            .expect("restore writer.lock");
        let q2 = Queue::open(&fx.dir, Config::default()).expect("reopen queue");
        assert!(q2.control().prior_gap, "prior_gap set after lock loss");
        assert_eq!(
            q2.call_snapshot(&fx.creds.p, &snap.slot)
                .expect("snapshot")
                .expect("exists")
                .state,
            CallState::Saved
        );
        assert_eq!(
            q2.saved_output(&fx.creds.p, &snap.slot)
                .expect("saved output intact after repair"),
            APPROVED
        );
        q2.stop(WAIT).expect("clean stop");
        assert_eq!(recv.arrivals(), 1, "zero extra outbound during lock loss");
    }
}
