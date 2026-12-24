//! WP05 #14 4T backup, offline collection, CAS closure, and same-generation
//! call-pin repair tests (T01-12/13, a06–a08, b25, W4).
//!
//! Uses real `Store`, `Queue`, loopback OpenCode Chat Completions receiver
//! (`127.0.0.1`), `Store::backup`, `Backup::open` / `manifest`,
//! `Store::collect` / `collect_until`, `Handle::read_backup` / `repair`, and
//! the 4S interface `Handle::repair_call(&self, backup: &Backup, expected: &Snapshot)`.
//! No live endpoint, external network, credential file, or direct SQL write is
//! used; SQLite is opened strictly read-only for `cursor_key` rotation checks.
use crate::call::{
    Budget, CallSlot, CallState, Calls, Endpoint, Layout, Limit, Limits, ModelLimits, RequestPlan,
    Snapshot, Stop, Transmission, now_ms,
};
use crate::log::{Author, Entry, Span};
use crate::queue::{Config, Queue};
use crate::types::digest;
use crate::{Backup, BackupObject, Credentials, Error, Handle, SourceId, Store};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime};

const MODEL: &str = "deepseek-v4.1-flash";
const CRED: &str = "controlled-key";
const REMOTE_ID: &str = "chatcmpl-backup-1";
const RULES: &str = "Answer briefly in plain text.";
const TRUSTED: &str = "Host state: controlled backup trial, no tools.";
const HQ: &str = "Synthetic backup history question.";
const HA: &str = "Synthetic backup history answer.";
const CUR: &str = "Synthetic backup current question.";
const U_TEXT: &str = "independent-wp04-source-for-backup-isolation-check";
const DB: &str = "core.sqlite3";
const ACTIVE: &str = "active";
const WAIT: Duration = Duration::from_secs(10);

const CALL_ROLES: &[&str] = &[
    "checkpoint",
    "inspection",
    "tools",
    "wire",
    "frames",
    "output",
];
const PREPARE_ROLES: &[&str] = &["checkpoint", "inspection", "tools", "wire"];

// ------------------------------------------------------- loopback receiver

struct BackupReceiver {
    port: u16,
    arrivals: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl BackupReceiver {
    fn start(response: Vec<u8>) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let arrivals = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, halt) = (Arc::clone(&arrivals), Arc::clone(&stop));
        let worker = thread::Builder::new()
            .name("backup-receiver".into())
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
            .expect("spawn backup receiver");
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

impl Drop for BackupReceiver {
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

fn sse_body(text: &str, done: bool) -> Vec<u8> {
    let frames = [
        json!({
            "id": REMOTE_ID,
            "object": "chat.completion.chunk",
            "created": 1_900_000_000u64,
            "model": MODEL,
            "choices": [{
                "index": 0,
                "delta": { "role": "assistant", "content": "" },
                "finish_reason": Value::Null
            }],
        }),
        json!({
            "id": REMOTE_ID,
            "object": "chat.completion.chunk",
            "created": 1_900_000_000u64,
            "model": MODEL,
            "choices": [{
                "index": 0,
                "delta": { "content": text },
                "finish_reason": Value::Null
            }],
        }),
        json!({
            "id": REMOTE_ID,
            "object": "chat.completion.chunk",
            "created": 1_900_000_000u64,
            "model": MODEL,
            "choices": [{
                "index": 0,
                "delta": {},
                "finish_reason": "stop"
            }],
            "usage": {
                "prompt_tokens": 12,
                "completion_tokens": 4,
                "total_tokens": 16,
                "prompt_cache_hit_tokens": 0,
                "prompt_cache_miss_tokens": 12,
                "prompt_tokens_details": { "cached_tokens": 0 }
            }
        }),
    ];
    let mut out = Vec::new();
    for frame in frames {
        out.extend_from_slice(b"data: ");
        out.extend_from_slice(&serde_json::to_vec(&frame).expect("serialize frame"));
        out.extend_from_slice(b"\n\n");
    }
    if done {
        out.extend_from_slice(b"data: [DONE]\n\n");
    }
    out
}

// --------------------------------------------------------- domain helpers

struct Fx {
    ws: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
    u_source: SourceId,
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

fn make_plan(
    store: &Store,
    creds: &Credentials,
    tag: &str,
    current_text: &str,
    port: u16,
) -> RequestPlan {
    let q_key = format!("{tag}-hq");
    let a_key = format!("{tag}-ha");
    let c_key = format!("{tag}-cur");
    let q = store
        .record_input(&creds.p, &q_key, HQ)
        .expect("record history question");
    let answer = Entry {
        author: Author::Model,
        dependencies: vec![span(&q.source_id, HQ)],
        ..Entry::main(HA)
    };
    let a = store
        .append_events(&creds.p, &a_key, &[answer])
        .expect("append history answer");
    store
        .record_input(&creds.p, &c_key, current_text)
        .expect("record current input");
    let input = store
        .authenticate(&creds.p)
        .expect("auth p")
        .input(&c_key)
        .expect("lookup input")
        .expect("input exists");
    let grant_rev = store.status().expect("status").grant_revision;
    let limits = Limits {
        window: Limit::Known(16_384),
        input: Limit::Known(14_000),
        output: Limit::Known(2_048),
    };
    RequestPlan {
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
    }
}

impl Fx {
    fn new(port: u16) -> Self {
        let ws = tempfile::Builder::new()
            .prefix("wp05-call-backup-")
            .tempdir()
            .expect("private tempdir");
        let dir = ws.path().join("d");
        let (store, creds) = Store::create(&dir).expect("Store::create");
        let u = store
            .authenticate(&creds.p)
            .expect("auth p")
            .append("bk-u", U_TEXT, None)
            .expect("append independent u");
        let plan = make_plan(&store, &creds, "bk", CUR, port);
        drop(store);
        Self {
            ws,
            dir,
            creds,
            u_source: u.source_id,
            plan,
        }
    }

    fn open(&self) -> Store {
        Store::open(&self.dir).expect("Store::open")
    }

    fn p<'s>(&self, store: &'s Store) -> Handle<'s> {
        store.authenticate(&self.creds.p).expect("auth p")
    }

    fn g<'s>(&self, store: &'s Store) -> Handle<'s> {
        store.authenticate(&self.creds.g).expect("auth g")
    }

    fn q<'s>(&self, store: &'s Store) -> Handle<'s> {
        store.authenticate(&self.creds.q).expect("auth q")
    }

    fn obj(&self, d: &str) -> PathBuf {
        self.dir.join("objects").join(d)
    }

    fn owner(&self) -> SourceId {
        self.plan.input.receipt.source_id.clone()
    }
}

fn prepare_one(dir: &Path, creds: &Credentials, key: &str, plan: &RequestPlan) -> Snapshot {
    let q = Queue::open(dir, Config::default()).expect("Queue::open");
    let snap = q
        .prepare_call(&creds.p, key, plan.clone())
        .expect("prepare_call");
    assert_eq!(snap.state, CallState::Prepared);
    q.stop(WAIT).expect("Queue::stop");
    snap
}

fn execute_call(
    dir: &Path,
    creds: &Credentials,
    tag: &str,
    plan: &RequestPlan,
) -> (Snapshot, Result<Vec<u8>, Error>) {
    let q = Queue::open(dir, Config::default()).expect("Queue::open");
    let p = creds.p.as_str();
    let prepared = q
        .prepare_call(p, &format!("{tag}-prep"), plan.clone())
        .expect("prepare_call");
    assert_eq!(prepared.state, CallState::Prepared);
    let permit = q
        .begin_send(p, &format!("{tag}-begin"), plan.clone(), CRED.into())
        .expect("begin_send");
    let tx: Transmission = permit.send();
    let snap = q
        .finish_call(p, &format!("{tag}-finish"), tx)
        .expect("finish_call");
    let output = q.saved_output(p, &snap.slot);
    q.stop(WAIT).expect("Queue::stop");
    (snap, output)
}

fn read_call_state(
    dir: &Path,
    creds: &Credentials,
    slot: &CallSlot,
) -> (Option<Snapshot>, Result<Vec<u8>, Error>) {
    let q = Queue::open(dir, Config::default()).expect("Queue::open");
    let snap = q.call_snapshot(&creds.p, slot).expect("call_snapshot");
    let out = q.saved_output(&creds.p, slot);
    q.stop(WAIT).expect("Queue::stop");
    (snap, out)
}

// ------------------------------------------------------ filesystem helpers

fn write_ro(path: &Path, bytes: &[u8]) {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut f| f.write_all(bytes))
        .expect("write_ro");
    fs::set_permissions(path, fs::Permissions::from_mode(0o400)).expect("chmod 0400");
}

fn rewrite_keep_mode(path: &Path, bytes: &[u8]) {
    let mode = fs::metadata(path).expect("metadata").permissions();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).expect("chmod 0600");
    fs::write(path, bytes).expect("rewrite");
    fs::set_permissions(path, mode).expect("restore mode");
}

fn flipped(bytes: &[u8]) -> Vec<u8> {
    assert!(!bytes.is_empty(), "cannot flip empty bytes");
    let mut out = bytes.to_vec();
    out[0] ^= 0xFF;
    out
}

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("mkdir");
    fs::set_permissions(dst, fs::Permissions::from_mode(0o700)).expect("chmod 0700");
    for entry in fs::read_dir(src).expect("read_dir") {
        let entry = entry.expect("entry");
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&from).expect("symlink_metadata");
        if meta.is_dir() {
            copy_tree(&from, &to);
        } else {
            fs::copy(&from, &to).expect("copy");
            fs::set_permissions(&to, meta.permissions()).expect("set_permissions");
        }
    }
}

fn clone_repo(repo: &Path, dst: &Path) -> (PathBuf, String) {
    let snap = fs::read_to_string(repo.join("current")).expect("read current");
    fs::create_dir_all(dst).expect("mkdir repo dst");
    fs::set_permissions(dst, fs::Permissions::from_mode(0o700)).expect("chmod 0700");
    fs::copy(repo.join("current"), dst.join("current")).expect("copy current");
    fs::set_permissions(dst.join("current"), fs::Permissions::from_mode(0o400))
        .expect("chmod current");
    copy_tree(&repo.join(&snap), &dst.join(&snap));
    (dst.join(&snap), snap)
}

fn edit_manifest(snap: &Path, f: impl FnOnce(&mut Map<String, Value>)) {
    let mp = snap.join("manifest.json");
    let mut m: Map<String, Value> =
        serde_json::from_slice(&fs::read(&mp).expect("read manifest")).expect("parse manifest");
    f(&mut m);
    rewrite_keep_mode(&mp, &serde_json::to_vec(&m).expect("encode manifest"));
}

fn call_pin<'a>(objects: &'a [BackupObject], owner: &SourceId, role: &str) -> &'a BackupObject {
    objects
        .iter()
        .find(|o| o.source_id == *owner && o.role == role)
        .unwrap_or_else(|| panic!("missing call pin {role} for {}", owner.0))
}

// ------------------------------------------------------------------- tests

#[test]
fn call_backup_manifest_closure_dedup_and_isolation_t01_12_wp05() {
    let recv = BackupReceiver::start(http_sse(&sse_body("saved-backup-output", true)));
    let fx = Fx::new(recv.port);
    let (snap, output) = execute_call(&fx.dir, &fx.creds, "bk1", &fx.plan);
    assert_eq!(snap.state, CallState::Saved);
    let saved = snap.saved.as_ref().expect("saved present");
    assert_eq!(saved.stop, Stop::End);
    assert_eq!(output.as_deref(), Ok(&b"saved-backup-output"[..]));
    assert_eq!(recv.arrivals(), 1);

    let store = fx.open();
    let repo = fx.ws.path().join("repo");
    let bk = store.backup(&repo).expect("backup call-bearing domain");
    let m = bk.manifest();
    // Storage v3 (WP06 S1, cases E17), formerly whole-v2.
    assert_eq!((m.schema_version, m.decoder_version), (3, 3));
    assert_eq!(m.format, "whole-v3");
    assert_eq!(m.settings, "normal/WAL/FULL/FK");
    assert!(m.complete && m.missing.is_empty());

    // Offline verification succeeds; runtime Store::open refuses the backup.
    let offline = Backup::open(&repo).expect("offline Backup::open");
    assert_eq!(offline.manifest(), m);
    let snap_dir = repo.join(&m.snapshot_id);
    assert_eq!(Store::open(&repo).err(), Some(Error::Domain));
    assert_eq!(Store::open(&snap_dir).err(), Some(Error::Domain));
    assert!(!repo.join(ACTIVE).exists() && !snap_dir.join(ACTIVE).exists());

    // Only declared package artifacts exist; decoder.sql covers call edges.
    let mut names: Vec<String> = fs::read_dir(&snap_dir)
        .expect("read snapshot dir")
        .map(|e| e.expect("entry").file_name().into_string().expect("utf8"))
        .collect();
    names.sort();
    assert_eq!(
        names,
        vec![
            "FORMAT.txt",
            "core.sqlite3",
            "decoder.sql",
            "manifest.json",
            "objects"
        ]
    );
    let decoder = fs::read_to_string(snap_dir.join("decoder.sql")).expect("read decoder.sql");
    assert!(decoder.contains("call_receipts") && decoder.contains("call_refs"));

    // cursor_key is rotated in the portable backup database.
    let live_db =
        Connection::open_with_flags(fx.dir.join(DB), OpenFlags::SQLITE_OPEN_READ_ONLY).expect("db");
    let bk_db = Connection::open_with_flags(snap_dir.join(DB), OpenFlags::SQLITE_OPEN_READ_ONLY)
        .expect("bk db");
    let k_live: Vec<u8> = live_db
        .query_row("SELECT cursor_key FROM domain WHERE singleton=1", [], |r| {
            r.get(0)
        })
        .expect("live cursor_key");
    let k_bk: Vec<u8> = bk_db
        .query_row("SELECT cursor_key FROM domain WHERE singleton=1", [], |r| {
            r.get(0)
        })
        .expect("backup cursor_key");
    assert_ne!(k_live, k_bk);

    // Log entries carry call_tx = None; all 6 call roles carry call_tx = Some.
    let owner = fx.owner();
    for obj in &m.objects {
        if obj.role == "text" || obj.role == "attachment" {
            assert_eq!(obj.call_tx, None, "log object must not carry call_tx");
        } else {
            assert!(
                CALL_ROLES.contains(&obj.role.as_str()),
                "unexpected call role {}",
                obj.role
            );
            assert!(
                obj.call_tx.is_some(),
                "call pin {} must carry call_tx",
                obj.role
            );
            assert_eq!(obj.version, 1);
            assert_eq!(obj.digest.len(), 64);
        }
    }
    let wire = call_pin(&m.objects, &owner, "wire");
    let frames = call_pin(&m.objects, &owner, "frames");
    let out_pin = call_pin(&m.objects, &owner, "output");
    assert_eq!(wire.digest, snap.wire_digest);
    assert_eq!(frames.digest, saved.original_digest);
    assert_eq!(out_pin.digest, saved.output_digest);
    assert_eq!(wire.format, "json");
    assert_eq!(frames.format, "sse");
    assert_eq!(out_pin.format, "utf8");
    assert_eq!(frames.call_tx, out_pin.call_tx);
    assert_ne!(wire.call_tx, frames.call_tx);

    // Ordinary read_backup stays scoped strictly to WP04 text/attachment.
    let p = fx.p(&store);
    assert_eq!(
        p.read_backup(&offline, &fx.u_source, false)
            .expect("read independent u"),
        U_TEXT.as_bytes()
    );
    assert_eq!(
        p.read_backup(&offline, &owner, false)
            .expect("read input text"),
        CUR.as_bytes()
    );
    assert_eq!(
        p.read_backup(&offline, &owner, true).err(),
        Some(Error::MissingObject),
        "input has no log attachment; must not route to call pins"
    );

    let snap_json = serde_json::to_string(&snap).expect("serialize snapshot");
    assert!(!snap_json.contains(CRED), "credential leaked in Snapshot");
}

#[test]
fn call_backup_shared_physical_cas_copied_once_a06_wp05() {
    const SHARED_OUT: &str = "shared-output-bytes-across-call-and-log";
    let recv = BackupReceiver::start(http_sse(&sse_body(SHARED_OUT, true)));
    let fx = Fx::new(recv.port);
    let (snap1, out1) = execute_call(&fx.dir, &fx.creds, "sh1", &fx.plan);
    assert_eq!(out1.as_deref(), Ok(SHARED_OUT.as_bytes()));

    let store = fx.open();
    let plan2 = make_plan(
        &store,
        &fx.creds,
        "sh2",
        "Second shared call question.",
        recv.port,
    );
    let shared_log = fx
        .p(&store)
        .append("sh-log", SHARED_OUT, None)
        .expect("append log sharing call output bytes");
    drop(store);

    let (snap2, out2) = execute_call(&fx.dir, &fx.creds, "sh2", &plan2);
    assert_eq!(out2.as_deref(), Ok(SHARED_OUT.as_bytes()));
    assert_eq!(recv.arrivals(), 2);

    let store = fx.open();
    let repo = fx.ws.path().join("shared_repo");
    let bk = store.backup(&repo).expect("backup shared domain");
    let m = bk.manifest();

    let out_digest = digest(SHARED_OUT.as_bytes());
    let sharing_entries: Vec<&BackupObject> = m
        .objects
        .iter()
        .filter(|o| o.digest == out_digest)
        .collect();
    assert_eq!(
        sharing_entries.len(),
        3,
        "two call outputs plus one log text share digest"
    );
    let call_txs: BTreeSet<u64> = sharing_entries.iter().filter_map(|o| o.call_tx).collect();
    assert_eq!(call_txs.len(), 2, "distinct call_tx per call");

    // Physical CAS directory stores each unique digest exactly once.
    let unique_digests: BTreeSet<&str> = m.objects.iter().map(|o| o.digest.as_str()).collect();
    let physical_files: BTreeSet<String> = fs::read_dir(repo.join(&m.snapshot_id).join("objects"))
        .expect("read backup objects")
        .map(|e| e.expect("entry").file_name().into_string().expect("utf8"))
        .collect();
    assert_eq!(physical_files.len(), unique_digests.len());
    assert!(physical_files.contains(&out_digest));

    // Withdrawing the log source that shared the bytes must not allow
    // collection to remove the physical object still pinned by both calls.
    let g = fx.g(&store);
    let w_tok = g.issue_withdrawer().expect("issue_withdrawer");
    g.set_withdraw(&w_tok, &shared_log.source_id, true)
        .expect("set_withdraw");
    store
        .authenticate(&w_tok)
        .expect("auth withdrawer")
        .withdraw("w-shared", &shared_log.source_id, 1, "withdraw shared log")
        .expect("withdraw");
    drop(store);

    let c1 = Store::collect(&fx.dir, Duration::ZERO).expect("collect pass 1");
    let c2 = Store::collect(&fx.dir, Duration::ZERO).expect("collect pass 2");
    assert!(c1.retained.contains(&out_digest));
    assert!(c2.retained.contains(&out_digest));
    assert!(!c2.removed.contains(&out_digest));
    assert!(fx.obj(&out_digest).exists());

    let (_, cold_out1) = read_call_state(&fx.dir, &fx.creds, &snap1.slot);
    let (_, cold_out2) = read_call_state(&fx.dir, &fx.creds, &snap2.slot);
    assert_eq!(cold_out1.as_deref(), Ok(SHARED_OUT.as_bytes()));
    assert_eq!(cold_out2.as_deref(), Ok(SHARED_OUT.as_bytes()));
    assert_eq!(recv.arrivals(), 2);
}

#[test]
fn call_backup_manifest_tampering_refused_t01_12_a06_wp05() {
    let recv = BackupReceiver::start(http_sse(&sse_body("manifest-tamper-out", true)));
    let fx = Fx::new(recv.port);
    let (snap, _) = execute_call(&fx.dir, &fx.creds, "mt", &fx.plan);
    assert_eq!(snap.state, CallState::Saved);

    let store = fx.open();
    let repo = fx.ws.path().join("repo");
    let pristine = store.backup(&repo).expect("backup");
    let owner = fx.owner();
    let wire_tx = call_pin(&pristine.manifest().objects, &owner, "wire")
        .call_tx
        .expect("wire call_tx");
    drop(store);

    type Case<'a> = (&'static str, Box<dyn FnOnce(&Path) + 'a>);
    let cases: [Case<'_>; 8] = [
        (
            "log_object_with_call_tx",
            Box::new(|s: &Path| {
                edit_manifest(s, |m| {
                    let item = m["objects"]
                        .as_array_mut()
                        .expect("objects")
                        .iter_mut()
                        .find(|o| o["role"] == "text")
                        .expect("text entry");
                    item.as_object_mut()
                        .expect("obj")
                        .insert("call_tx".into(), json!(wire_tx));
                });
            }),
        ),
        (
            "call_object_wrong_call_tx",
            Box::new(|s: &Path| {
                edit_manifest(s, |m| {
                    let item = m["objects"]
                        .as_array_mut()
                        .expect("objects")
                        .iter_mut()
                        .find(|o| o["role"] == "wire")
                        .expect("wire entry");
                    item.as_object_mut()
                        .expect("obj")
                        .insert("call_tx".into(), json!(wire_tx + 99));
                });
            }),
        ),
        (
            "call_object_missing_call_tx",
            Box::new(|s: &Path| {
                edit_manifest(s, |m| {
                    let item = m["objects"]
                        .as_array_mut()
                        .expect("objects")
                        .iter_mut()
                        .find(|o| o["role"] == "frames")
                        .expect("frames entry");
                    item.as_object_mut()
                        .expect("obj")
                        .insert("call_tx".into(), Value::Null);
                });
            }),
        ),
        (
            "call_object_unknown_role",
            Box::new(|s: &Path| {
                edit_manifest(s, |m| {
                    let item = m["objects"]
                        .as_array_mut()
                        .expect("objects")
                        .iter_mut()
                        .find(|o| o["role"] == "wire")
                        .expect("wire entry");
                    item.as_object_mut()
                        .expect("obj")
                        .insert("role".into(), json!("unknown_call_role"));
                });
            }),
        ),
        (
            "call_object_bad_version",
            Box::new(|s: &Path| {
                edit_manifest(s, |m| {
                    let item = m["objects"]
                        .as_array_mut()
                        .expect("objects")
                        .iter_mut()
                        .find(|o| o["role"] == "output")
                        .expect("output entry");
                    item.as_object_mut()
                        .expect("obj")
                        .insert("version".into(), json!(2));
                });
            }),
        ),
        (
            "call_object_dropped_from_manifest",
            Box::new(|s: &Path| {
                edit_manifest(s, |m| {
                    let arr = m["objects"].as_array_mut().expect("objects");
                    let idx = arr
                        .iter()
                        .position(|o| o["role"] == "checkpoint")
                        .expect("checkpoint entry");
                    arr.remove(idx);
                });
            }),
        ),
        (
            "tampered_decoder_sql",
            Box::new(|s: &Path| {
                rewrite_keep_mode(&s.join("decoder.sql"), b"SELECT 1;");
            }),
        ),
        (
            "tampered_format_txt",
            Box::new(|s: &Path| {
                rewrite_keep_mode(&s.join("FORMAT.txt"), b"tampered format notes");
            }),
        ),
    ];

    for (label, edit) in cases {
        let detached = fx.ws.path().join(format!("detached_{label}"));
        let (det_snap, _) = clone_repo(&repo, &detached);
        edit(&det_snap);
        assert_eq!(
            Backup::open(&detached).err(),
            Some(Error::Domain),
            "{label}: Backup::open must reject"
        );
    }
    assert_eq!(
        Backup::open(&repo).expect("pristine ok").manifest(),
        pristine.manifest()
    );
}

#[test]
fn call_backup_missing_and_gapped_object_refused_a07_w4_wp05() {
    let recv = BackupReceiver::start(http_sse(&sse_body("gap-check-output", true)));
    let fx = Fx::new(recv.port);
    let (expected, out) = execute_call(&fx.dir, &fx.creds, "gap", &fx.plan);
    assert_eq!(out.as_deref(), Ok(&b"gap-check-output"[..]));

    let store = fx.open();
    let repo = fx.ws.path().join("repo");
    let pristine = store.backup(&repo).expect("backup");
    let owner = fx.owner();
    let wire_digest = call_pin(&pristine.manifest().objects, &owner, "wire")
        .digest
        .clone();
    drop(store);

    // 1. Undeclared missing call pin in backup -> MissingObject.
    let detached = fx.ws.path().join("detached_gap");
    let (det_snap, _) = clone_repo(&repo, &detached);
    fs::remove_file(det_snap.join("objects").join(&wire_digest)).expect("remove wire");
    assert_eq!(Backup::open(&detached).err(), Some(Error::MissingObject));

    // 2. Explicitly declared gap opens as partial; independent u stays readable.
    edit_manifest(&det_snap, |m| {
        m.insert("missing".into(), json!([wire_digest]));
        m.insert("complete".into(), json!(false));
    });
    let partial = Backup::open(&detached).expect("partial backup opens");
    assert!(!partial.manifest().complete);
    assert_eq!(partial.manifest().missing, vec![wire_digest.clone()]);

    // Corrupt live wire pin (with pre-damage `expected` captured above).
    let live_wire = fx.obj(&wire_digest);
    let orig_wire = fs::read(&live_wire).expect("read live wire");
    rewrite_keep_mode(&live_wire, &flipped(&orig_wire));

    let store = fx.open();
    let p = fx.p(&store);
    assert_eq!(
        p.read_backup(&partial, &fx.u_source, false)
            .expect("independent u readable"),
        U_TEXT.as_bytes()
    );
    assert!(
        matches!(
            p.repair_call(&partial, &expected).err(),
            Some(Error::MissingObject | Error::Domain)
        ),
        "gapped backup must be rejected by repair_call"
    );
    assert_eq!(
        fs::read(&live_wire).expect("wire still damaged"),
        flipped(&orig_wire),
        "failed repair_call must not fabricate bytes"
    );

    // 3. Valid complete backup repairs and re-verifies the damaged call pin.
    p.repair_call(&pristine, &expected)
        .expect("repair_call from pristine backup");
    drop(store);

    let (repaired_snap, repaired_out) = read_call_state(&fx.dir, &fx.creds, &expected.slot);
    assert_eq!(repaired_snap.as_ref(), Some(&expected));
    assert_eq!(repaired_out.as_deref(), Ok(&b"gap-check-output"[..]));
    assert_eq!(recv.arrivals(), 1);
}

#[test]
fn call_backup_bad_length_and_equal_length_corrupt_a08_b25_wp05() {
    const OUT: &str = "corrupt-and-repair-output";
    let recv = BackupReceiver::start(http_sse(&sse_body(OUT, true)));
    let fx = Fx::new(recv.port);
    let (expected, out) = execute_call(&fx.dir, &fx.creds, "cor", &fx.plan);
    assert_eq!(out.as_deref(), Ok(OUT.as_bytes()));

    let store = fx.open();
    let repo = fx.ws.path().join("repo");
    let pristine = store.backup(&repo).expect("backup");
    let owner = fx.owner();
    drop(store);

    // 1. Every call role rejects equal-length different-content (bad digest).
    for role in CALL_ROLES {
        let d = &call_pin(&pristine.manifest().objects, &owner, role).digest;
        let detached = fx.ws.path().join(format!("det_flip_{role}"));
        let (det_snap, _) = clone_repo(&repo, &detached);
        let path = det_snap.join("objects").join(d);
        let orig = fs::read(&path).expect("read backup pin");
        let bad = flipped(&orig);
        assert_eq!(bad.len(), orig.len(), "{role}: equal length");
        assert_ne!(bad, orig, "{role}: different bytes");
        rewrite_keep_mode(&path, &bad);
        assert_eq!(
            Backup::open(&detached).err(),
            Some(Error::CorruptObject),
            "{role}: equal-length corruption rejected"
        );
    }

    // 2. Truncated length rejected on wire, frames, output.
    for role in ["wire", "frames", "output"] {
        let d = &call_pin(&pristine.manifest().objects, &owner, role).digest;
        let detached = fx.ws.path().join(format!("det_trunc_{role}"));
        let (det_snap, _) = clone_repo(&repo, &detached);
        let path = det_snap.join("objects").join(d);
        let orig = fs::read(&path).expect("read backup pin");
        rewrite_keep_mode(&path, &orig[..orig.len() - 1]);
        assert_eq!(
            Backup::open(&detached).err(),
            Some(Error::CorruptObject),
            "{role}: truncated length rejected"
        );
    }

    // 3. Post-open tampering of backup object is caught on repair_call.
    let detached_after = fx.ws.path().join("det_after_open");
    let (det_snap, _) = clone_repo(&repo, &detached_after);
    let bk_after = Backup::open(&detached_after).expect("open before tamper");
    let out_d = &call_pin(&pristine.manifest().objects, &owner, "output").digest;
    let bk_out_path = det_snap.join("objects").join(out_d);
    let orig_out = fs::read(&bk_out_path).expect("read output");
    rewrite_keep_mode(&bk_out_path, &flipped(&orig_out));
    let store = fx.open();
    assert_eq!(
        fx.p(&store).repair_call(&bk_after, &expected).err(),
        Some(Error::CorruptObject),
        "repair_call must re-verify backup bytes"
    );
    drop(store);

    // 4. Corrupt live wire, frames, and output (equal-length different bytes).
    for role in ["wire", "frames", "output"] {
        let d = &call_pin(&pristine.manifest().objects, &owner, role).digest;
        let live_path = fx.obj(d);
        let orig = fs::read(&live_path).expect("read live pin");
        rewrite_keep_mode(&live_path, &flipped(&orig));
    }

    // Ordinary Handle::repair only covers WP04 text/attachment, not call pins.
    let store = fx.open();
    fx.p(&store)
        .repair(&pristine, &owner, false)
        .expect("ordinary text repair succeeds independently");
    drop(store);
    let (_, still_bad) = read_call_state(&fx.dir, &fx.creds, &expected.slot);
    assert_eq!(
        still_bad.err(),
        Some(Error::CorruptObject),
        "ordinary repair must not route to call pins"
    );

    // repair_call restores all call pins and re-verifies; returns unit (no frames).
    let store = fx.open();
    let s_before = store.status().expect("status before repair");
    let () = fx
        .p(&store)
        .repair_call(&pristine, &expected)
        .expect("repair_call succeeds");
    assert_eq!(
        store.status().expect("status after repair"),
        s_before,
        "repair_call must not advance heads or receipts"
    );
    drop(store);

    let (after_snap, after_out) = read_call_state(&fx.dir, &fx.creds, &expected.slot);
    assert_eq!(after_snap.as_ref(), Some(&expected));
    assert_eq!(after_out.as_deref(), Ok(OUT.as_bytes()));
    assert_eq!(recv.arrivals(), 1);
}

#[test]
fn call_backup_prepared_corrupt_refuses_send_then_repairs_b25_w4_wp05() {
    let recv = BackupReceiver::start(http_sse(&sse_body("post-repair-send", true)));
    let fx = Fx::new(recv.port);
    let expected = prepare_one(&fx.dir, &fx.creds, "prep-b25", &fx.plan);
    assert_eq!(expected.attempts, 0);
    assert_eq!(expected.debits, 0);

    let store = fx.open();
    let repo = fx.ws.path().join("repo");
    let bk = store.backup(&repo).expect("backup prepared call");
    let owner = fx.owner();
    for role in PREPARE_ROLES {
        assert!(
            call_pin(&bk.manifest().objects, &owner, role)
                .call_tx
                .is_some()
        );
    }
    assert!(
        !bk.manifest()
            .objects
            .iter()
            .any(|o| o.source_id == owner && matches!(o.role.as_str(), "frames" | "output")),
        "prepared call must have no frames or output pin"
    );
    let wire_d = call_pin(&bk.manifest().objects, &owner, "wire")
        .digest
        .clone();
    let cp_d = call_pin(&bk.manifest().objects, &owner, "checkpoint")
        .digest
        .clone();
    drop(store);

    // Equal-length different bytes in live wire pin blocks begin_send (0 arrivals).
    let wire_orig = fs::read(fx.obj(&wire_d)).expect("read wire");
    rewrite_keep_mode(&fx.obj(&wire_d), &flipped(&wire_orig));
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    assert!(
        q.begin_send(
            &fx.creds.p,
            "send-corrupt-wire",
            fx.plan.clone(),
            CRED.into()
        )
        .is_err(),
        "corrupt wire pin must refuse send before dispatch"
    );
    assert_eq!(recv.arrivals(), 0);
    q.stop(WAIT).expect("Queue::stop");

    // Restore wire before removing checkpoint so both failures are attributed independently.
    rewrite_keep_mode(&fx.obj(&wire_d), &wire_orig);

    // Missing live checkpoint pin also blocks begin_send (0 arrivals).
    fs::remove_file(fx.obj(&cp_d)).expect("remove checkpoint");
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    assert!(
        q.begin_send(&fx.creds.p, "send-missing-cp", fx.plan.clone(), CRED.into())
            .is_err(),
        "missing checkpoint pin must refuse send before dispatch"
    );
    assert_eq!(recv.arrivals(), 0);
    q.stop(WAIT).expect("Queue::stop");

    // Repair from same-generation backup restores both pins cleanly.
    let store = fx.open();
    fx.p(&store)
        .repair_call(&bk, &expected)
        .expect("repair prepared call");
    drop(store);

    // After repair, dispatch proceeds with exactly 1 arrival and saves normally.
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    let permit = q
        .begin_send(
            &fx.creds.p,
            "send-after-repair",
            fx.plan.clone(),
            CRED.into(),
        )
        .expect("begin_send after repair");
    let tx = permit.send();
    let saved = q
        .finish_call(&fx.creds.p, "finish-after-repair", tx)
        .expect("finish_call");
    assert_eq!(saved.state, CallState::Saved);
    assert_eq!(saved.attempts, 1);
    assert_eq!(saved.debits, 1);
    assert_eq!(
        q.saved_output(&fx.creds.p, &saved.slot).as_deref(),
        Ok(&b"post-repair-send"[..])
    );
    assert_eq!(recv.arrivals(), 1);
    q.stop(WAIT).expect("Queue::stop");
}

#[test]
fn call_backup_uncertain_call_backup_and_repair_a06_a08_wp05() {
    // Missing `[DONE]` leaves the committed attempt in CallState::Uncertain.
    let recv = BackupReceiver::start(http_sse(&sse_body("partial-never-saved", false)));
    let fx = Fx::new(recv.port);
    let (expected, out) = execute_call(&fx.dir, &fx.creds, "unc", &fx.plan);
    assert_eq!(expected.state, CallState::Uncertain);
    assert_eq!(expected.saved, None);
    assert_eq!(expected.attempts, 1);
    assert_eq!(expected.debits, 1);
    assert!(out.is_err());
    assert_eq!(recv.arrivals(), 1);

    let store = fx.open();
    let repo = fx.ws.path().join("repo");
    let bk = store.backup(&repo).expect("backup uncertain call");
    let owner = fx.owner();
    for role in ["checkpoint", "inspection", "tools", "wire", "frames"] {
        assert!(
            call_pin(&bk.manifest().objects, &owner, role)
                .call_tx
                .is_some()
        );
    }
    assert!(
        !bk.manifest()
            .objects
            .iter()
            .any(|o| o.source_id == owner && o.role == "output"),
        "uncertain call must have no output pin"
    );
    let frames_d = call_pin(&bk.manifest().objects, &owner, "frames")
        .digest
        .clone();
    let wire_d = call_pin(&bk.manifest().objects, &owner, "wire")
        .digest
        .clone();
    drop(store);

    // Flip live frames (equal-length different bytes) and delete live wire.
    let frames_orig = fs::read(fx.obj(&frames_d)).expect("read frames");
    rewrite_keep_mode(&fx.obj(&frames_d), &flipped(&frames_orig));
    fs::remove_file(fx.obj(&wire_d)).expect("remove wire");

    let store = fx.open();
    fx.p(&store)
        .repair_call(&bk, &expected)
        .expect("repair uncertain call");
    drop(store);

    assert_eq!(
        fs::read(fx.obj(&frames_d)).expect("frames restored"),
        frames_orig
    );
    assert!(fx.obj(&wire_d).exists());

    // Repair preserves Uncertain state and never restores a send permit.
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    let after = q
        .call_snapshot(&fx.creds.p, &expected.slot)
        .expect("call_snapshot")
        .expect("snapshot exists");
    assert_eq!(after, expected);
    assert!(q.saved_output(&fx.creds.p, &after.slot).is_err());
    assert!(
        q.begin_send(&fx.creds.p, "unc-resend", fx.plan.clone(), CRED.into())
            .is_err(),
        "repairing an Uncertain call must never re-enable sending"
    );
    assert_eq!(recv.arrivals(), 1);
    q.stop(WAIT).expect("Queue::stop");
}

#[test]
fn call_backup_repair_permissions_identity_and_stale_snapshot_wp05() {
    let recv = BackupReceiver::start(http_sse(&sse_body("perm-repair-out", true)));
    let fx = Fx::new(recv.port);
    let fx_other = Fx::new(recv.port);

    // Domain B backup for cross-domain refusal.
    let store_other = fx_other.open();
    let other_repo = fx_other.ws.path().join("other_repo");
    let other_bk = store_other.backup(&other_repo).expect("backup domain B");
    drop(store_other);

    // Prepare gen 0, capture stale snapshot and gen 0 backup.
    let stale_gen0 = prepare_one(&fx.dir, &fx.creds, "perm-prep-0", &fx.plan);
    let store = fx.open();
    let repo_gen0 = fx.ws.path().join("repo_gen0");
    let bk_gen0 = store.backup(&repo_gen0).expect("backup gen 0");
    drop(store);

    // Replan to gen 1, then execute to Saved.
    let mut plan_gen1 = fx.plan.clone();
    plan_gen1.instructions = "Answer concisely in plain text (gen 1).".into();
    plan_gen1.context_rev = 2;
    let q = Queue::open(&fx.dir, Config::default()).expect("Queue::open");
    let snap_gen1 = q
        .replan_call(&fx.creds.p, "perm-replan-1", &stale_gen0, plan_gen1.clone())
        .expect("replan_call");
    assert_eq!(snap_gen1.slot.generation, 1);
    let permit = q
        .begin_send(&fx.creds.p, "perm-begin-1", plan_gen1, CRED.into())
        .expect("begin_send gen 1");
    let expected = q
        .finish_call(&fx.creds.p, "perm-finish-1", permit.send())
        .expect("finish_call gen 1");
    assert_eq!(expected.state, CallState::Saved);
    q.stop(WAIT).expect("Queue::stop");

    let store = fx.open();
    let repo = fx.ws.path().join("repo_gen1");
    let bk = store.backup(&repo).expect("backup gen 1");
    let owner = fx.owner();
    let out_d = call_pin(&bk.manifest().objects, &owner, "output")
        .digest
        .clone();
    let status_before = store.status().expect("status");

    // Corrupt live output pin before checking authorization & stale guards.
    let out_orig = fs::read(fx.obj(&out_d)).expect("read output");
    rewrite_keep_mode(&fx.obj(&out_d), &flipped(&out_orig));

    // Non-owner principals rejected.
    assert_eq!(
        fx.g(&store).repair_call(&bk, &expected).err(),
        Some(Error::Denied)
    );
    assert_eq!(
        fx.q(&store).repair_call(&bk, &expected).err(),
        Some(Error::Denied)
    );

    // Cross-domain backup rejected.
    assert_eq!(
        fx.p(&store).repair_call(&other_bk, &expected).err(),
        Some(Error::Domain)
    );

    // Stale generation / stale state snapshots rejected.
    assert!(
        matches!(
            fx.p(&store).repair_call(&bk_gen0, &stale_gen0).err(),
            Some(Error::Conflict | Error::Domain)
        ),
        "gen 0 backup with stale gen 0 snapshot must be refused on gen 1"
    );
    assert!(
        matches!(
            fx.p(&store).repair_call(&bk, &stale_gen0).err(),
            Some(Error::Conflict | Error::Domain)
        ),
        "stale gen 0 snapshot must be refused against gen 1 backup"
    );
    assert!(
        matches!(
            fx.p(&store).repair_call(&bk, &snap_gen1).err(),
            Some(Error::Conflict | Error::Domain)
        ),
        "stale Prepared snapshot must be refused after Saved"
    );

    // Revoked owner read permission blocks repair_call without restoring rights.
    fx.g(&store)
        .set_read(&owner, false)
        .expect("revoke owner read");
    assert_eq!(
        fx.p(&store).repair_call(&bk, &expected).err(),
        Some(Error::Denied)
    );
    assert_eq!(
        fs::read(fx.obj(&out_d)).expect("output untouched"),
        flipped(&out_orig)
    );

    // Re-granting read allows repair_call to succeed.
    fx.g(&store)
        .set_read(&owner, true)
        .expect("restore owner read");
    fx.p(&store)
        .repair_call(&bk, &expected)
        .expect("repair_call succeeds after re-grant");
    assert_eq!(fs::read(fx.obj(&out_d)).expect("output restored"), out_orig);
    assert_eq!(
        store.status().expect("status").tx_head,
        status_before.tx_head
    );
    assert_eq!(
        store.status().expect("status").event_head,
        status_before.event_head
    );

    // Withdrawn source blocks repair_call and never restores withdrawn content.
    rewrite_keep_mode(&fx.obj(&out_d), &flipped(&out_orig));
    let g = fx.g(&store);
    let w_tok = g.issue_withdrawer().expect("issue_withdrawer");
    g.set_withdraw(&w_tok, &owner, true).expect("set_withdraw");
    store
        .authenticate(&w_tok)
        .expect("auth withdrawer")
        .withdraw("w-owner", &owner, 1, "withdraw call owner")
        .expect("withdraw owner");
    assert!(
        matches!(
            fx.p(&store).repair_call(&bk, &expected).err(),
            Some(Error::Withdrawn | Error::Denied)
        ),
        "withdrawn source must refuse repair_call"
    );
    assert_eq!(recv.arrivals(), 1);
}

#[test]
fn call_backup_collect_retains_call_pins_and_cold_open_t01_13_wp05() {
    const OUT: &str = "collect-safe-output";
    let recv = BackupReceiver::start(http_sse(&sse_body(OUT, true)));
    let fx = Fx::new(recv.port);
    let (saved_snap, saved_out) = execute_call(&fx.dir, &fx.creds, "col", &fx.plan);
    assert_eq!(saved_snap.state, CallState::Saved);
    assert_eq!(saved_out.as_deref(), Ok(OUT.as_bytes()));

    let store = fx.open();
    let repo = fx.ws.path().join("repo");
    let bk = store.backup(&repo).expect("backup before collect");
    let owner = fx.owner();
    let call_digests: BTreeSet<String> = bk
        .manifest()
        .objects
        .iter()
        .filter(|o| o.source_id == owner && o.call_tx.is_some())
        .map(|o| o.digest.clone())
        .collect();
    assert!(
        !call_digests.is_empty(),
        "expected call pin digests in manifest"
    );

    // Live writer lock blocks offline collection.
    assert_eq!(
        Store::collect(&fx.dir, Duration::ZERO).err(),
        Some(Error::Busy)
    );
    drop(store);

    // Future cutoff is invalid.
    assert_eq!(
        Store::collect_until(&fx.dir, SystemTime::now() + Duration::from_secs(60)).err(),
        Some(Error::Invalid)
    );

    // Place an unreferenced orphan object in objects/.
    let orphan = b"unreferenced-orphan-alongside-call-pins";
    let orphan_d = digest(orphan);
    write_ro(&fx.obj(&orphan_d), orphan);

    // Pass 1: quarantines only the orphan; retains every call pin.
    let c1 = Store::collect(&fx.dir, Duration::ZERO).expect("collect pass 1");
    assert_eq!(c1.quarantined, vec![orphan_d.clone()]);
    assert!(c1.removed.is_empty());
    for d in &call_digests {
        assert!(c1.retained.contains(d), "pass 1 must retain call pin {d}");
        assert!(fx.obj(d).exists());
    }

    // Pass 2: removes only the orphan; retains every call pin.
    let c2 = Store::collect(&fx.dir, Duration::ZERO).expect("collect pass 2");
    assert_eq!(c2.removed, vec![orphan_d.clone()]);
    assert!(!fx.dir.join("quarantine").join(&orphan_d).exists());
    for d in &call_digests {
        assert!(c2.retained.contains(d), "pass 2 must retain call pin {d}");
        assert!(fx.obj(d).exists());
    }

    // Cold open after collection verifies exact Saved snapshot and output.
    let (cold_snap, cold_out) = read_call_state(&fx.dir, &fx.creds, &saved_snap.slot);
    assert_eq!(cold_snap.as_ref(), Some(&saved_snap));
    assert_eq!(cold_out.as_deref(), Ok(OUT.as_bytes()));
    assert_eq!(recv.arrivals(), 1);

    // Corrupting a call pin causes collect to fail without touching orphans.
    let orphan2 = b"orphan-must-survive-corrupt-call-pin-collect";
    let orphan2_d = digest(orphan2);
    write_ro(&fx.obj(&orphan2_d), orphan2);
    let frames_d = call_pin(&bk.manifest().objects, &owner, "frames")
        .digest
        .clone();
    let frames_orig = fs::read(fx.obj(&frames_d)).expect("read frames");
    rewrite_keep_mode(&fx.obj(&frames_d), &flipped(&frames_orig));
    assert_eq!(
        Store::collect(&fx.dir, Duration::ZERO).err(),
        Some(Error::CorruptObject),
        "corrupt call pin must abort collect"
    );
    assert!(
        fx.obj(&orphan2_d).exists(),
        "orphan must remain untouched when call pin verification fails"
    );
}

#[test]
fn call_backup_damaged_objects_shared_reverse_edges_and_transitive_refs_a08_w4_wp05() {
    const SHARED_OUT: &str = "shared-output-for-damaged-objects-lookup";
    let recv = BackupReceiver::start(http_sse(&sse_body(SHARED_OUT, true)));
    let fx = Fx::new(recv.port);

    // Build a transitive upstream chain: u1 -> u2 -> call history.
    // Keep q_tr ordered strictly between u1 and u2, and before plan_tr's input,
    // so history events are strictly increasing and precede the current input.
    let store = fx.open();
    let u1_text = "upstream-root-text-for-transitive-call-ref";
    let u1 = store
        .record_input(&fx.creds.p, "tr-u1", u1_text)
        .expect("record u1");
    let q_tr_text = "Independent question paired with derived answer u2.";
    let q_tr = store
        .record_input(&fx.creds.p, "tr-q", q_tr_text)
        .expect("record q_tr");
    let u2_text = "derived-model-answer-referencing-u1";
    let u2_entry = Entry {
        author: Author::Model,
        dependencies: vec![span(&u1.source_id, u1_text)],
        ..Entry::main(u2_text)
    };
    let u2 = store
        .append_events(&fx.creds.p, "tr-u2", &[u2_entry])
        .expect("append u2");
    let shared_log = fx
        .p(&store)
        .append("tr-shared-log", SHARED_OUT, None)
        .expect("append log sharing call output digest");
    let mut plan_tr = make_plan(
        &store,
        &fx.creds,
        "tr1",
        "Transitive call question.",
        recv.port,
    );
    // Keep u1 strictly transitive via u2's source_dependencies (not directly in history).
    plan_tr.history = vec![
        span(&q_tr.source_id, q_tr_text),
        span(&u2.source_id, u2_text),
    ];
    let plan2 = make_plan(
        &store,
        &fx.creds,
        "tr2",
        "Second shared call question.",
        recv.port,
    );
    drop(store);

    let (snap1, out1) = execute_call(&fx.dir, &fx.creds, "tr1", &plan_tr);
    assert_eq!(out1.as_deref(), Ok(SHARED_OUT.as_bytes()));
    let (snap2, out2) = execute_call(&fx.dir, &fx.creds, "tr2", &plan2);
    assert_eq!(out2.as_deref(), Ok(SHARED_OUT.as_bytes()));

    let store = fx.open();
    let repo = fx.ws.path().join("repo_tr");
    let bk = store.backup(&repo).expect("backup transitive domain");
    let m = bk.manifest();

    // Verify direct (u2) and transitive (u1) upstream text entries list call 1's tx_seq.
    let call1_tx = call_pin(&m.objects, &plan_tr.input.receipt.source_id, "wire")
        .call_tx
        .expect("call 1 wire call_tx");
    let u1_entry = m
        .objects
        .iter()
        .find(|o| o.source_id == u1.source_id && o.role == "text")
        .expect("u1 text manifest entry");
    let u2_entry = m
        .objects
        .iter()
        .find(|o| o.source_id == u2.source_id && o.role == "text")
        .expect("u2 text manifest entry");
    assert!(
        u2_entry.referring_calls.contains(&call1_tx),
        "direct upstream u2 must list call 1 tx_seq"
    );
    assert!(
        u1_entry.referring_calls.contains(&call1_tx),
        "transitive upstream u1 must list call 1 tx_seq"
    );

    // a08: chunked format is unsupported and must be rejected, never falsely accepted.
    let det_chunked = fx.ws.path().join("det_chunked");
    let (det_snap, _) = clone_repo(&repo, &det_chunked);
    edit_manifest(&det_snap, |map| {
        map.insert("format".into(), json!("chunked-v2"));
    });
    assert_eq!(
        Backup::open(&det_chunked).err(),
        Some(Error::Domain),
        "unsupported chunked format must be rejected"
    );

    // Store::damaged_objects refuses while live writer lock is held.
    assert_eq!(
        Store::damaged_objects(&fx.dir).err(),
        Some(Error::Busy),
        "damaged_objects is offline-only"
    );
    drop(store);

    // Clean domain reports zero damaged objects.
    assert!(
        Store::damaged_objects(&fx.dir)
            .expect("damaged_objects clean")
            .is_empty()
    );

    // Corrupt shared physical digest and verify all 3 logical reverse edges are reported.
    let out_d = digest(SHARED_OUT.as_bytes());
    let out_orig = fs::read(fx.obj(&out_d)).expect("read shared output");
    rewrite_keep_mode(&fx.obj(&out_d), &flipped(&out_orig));
    let damaged = Store::damaged_objects(&fx.dir).expect("damaged_objects shared");
    let damaged_out: Vec<&BackupObject> = damaged.iter().filter(|o| o.digest == out_d).collect();
    assert_eq!(
        damaged_out.len(),
        3,
        "shared digest damage must preserve all 3 reverse edges (2 calls + 1 log)"
    );
    assert!(
        damaged_out
            .iter()
            .any(|o| o.call_tx.is_none() && o.source_id == shared_log.source_id),
        "shared log reverse edge must be reported"
    );
    let damaged_call_txs: BTreeSet<u64> = damaged_out.iter().filter_map(|o| o.call_tx).collect();
    assert_eq!(
        damaged_call_txs.len(),
        2,
        "both call reverse edges reported"
    );

    // Revoke upstream u1 read permission: repair_call must refuse and never restore rights.
    let store = fx.open();
    fx.g(&store)
        .set_read(&u1.source_id, false)
        .expect("revoke u1 read");
    assert_eq!(
        fx.p(&store).repair_call(&bk, &snap1).err(),
        Some(Error::Denied),
        "revoked transitive upstream must block repair_call"
    );
    assert_eq!(
        fx.p(&store).read(&u1.source_id, 0, 1024).err(),
        Some(Error::Denied),
        "failed repair_call must not restore revoked u1 read permission"
    );

    // Re-grant u1 read, repair call 1, then verify shared bytes are restored while
    // independent call 2 output and revoked permissions behave properly.
    fx.g(&store)
        .set_read(&u1.source_id, true)
        .expect("re-grant u1 read");
    fx.p(&store)
        .repair_call(&bk, &snap1)
        .expect("repair_call restores shared object");
    assert_eq!(fs::read(fx.obj(&out_d)).expect("shared restored"), out_orig);
    drop(store);

    let (_, cold_out2) = read_call_state(&fx.dir, &fx.creds, &snap2.slot);
    assert_eq!(cold_out2.as_deref(), Ok(SHARED_OUT.as_bytes()));
    assert!(
        Store::damaged_objects(&fx.dir)
            .expect("damaged_objects after repair")
            .is_empty()
    );
    assert_eq!(recv.arrivals(), 2);
}
