//! WP04-C runtime trace and restricted observation: rows c01–c04, c07–c19,
//! c34 and c35 (docs/architecture/acceptance/decisions/WP04-C.en.md and .csv).
//!
//! One #[test] per CSV record, named by its first nine columns (lowercase,
//! hyphens to underscores, joined by underscores). Related records share a
//! driver that receives the record's own name and its variant and cut values.
//! Every assertion message carries that name.
//!
//! Every record runs on a fresh disposable domain under `WP04_TEST_ROOT`
//! (if set) or a tempdir. Setup and observation use production entries only:
//! Store, Handle, Trace, grants and the evidence view. There is no SQL, nothing
//! is written into the domain directly, and no state transition is
//! substituted. Process loss is a real SIGKILL of a child (this same test, run
//! with `--exact`) parked at a real probe site or after a real call.
//!
//! Scope / limitation notes for C1 remaining checks and f117:
//! - c12 `stale_revision` × {trial, rollback}: condition-level coverage only.
//!   WP04 sources are immutable (`src/schema.sql` `CHECK (content_revision = 1)`),
//!   so a stale persisted source cannot be created; withdrawal changes
//!   visibility/withdrawal revision, not `content_revision`. Invalid incoming
//!   `Span.rev = 2` is rejected with `Error::Conflict` at `log_sql.rs`
//!   `check_spans`, and `Error::Range` is a `domain::page` range error, not a
//!   SQL rollback.
//! - c14 `restore`, `takeover`: isolated input substitution via
//!   `Store::evidence_bound`, not an actual restore or takeover.
//! - c14 `mapping_lost`: per-view mapping eviction via `Trace::clear_mapping`.
//! - f117: deterministic `half_frame` regression with a frozen cursor.

use crate::log::{Author, Entry, Span, WalState};
use crate::trace::verify_pages;
use crate::trace::*;
use crate::{Credentials, Error, Handle, Receipt, Recovery, SourceId, Status, Store, probe};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

const TEXT: &str = "c-lane source text 0123456789abcdefghijklmnop";
const KEY: &str = "c-key";
const UNUSED: &str = "c-unused";
const OBS: &str = "observer";
const SPK: &str = "speaker";
const CAPS: [&str; 4] = ["speak", "observe", "output", "admin"];

fn cap(i: usize) -> Capability {
    match i {
        0 => Capability::Speak,
        1 => Capability::Observe,
        2 => Capability::Output,
        _ => Capability::Admin,
    }
}

fn proof(revision: u64) -> Isolation {
    Isolation {
        storage: true,
        credentials: true,
        session: true,
        target: true,
        until_ms: u64::MAX,
        revision,
    }
}

// ------------------------------------------------------------ environment

fn workspace() -> tempfile::TempDir {
    let mut b = tempfile::Builder::new();
    b.prefix("wp04-c-");
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => b.tempdir_in(root),
        None => b.tempdir(),
    }
    .expect("disposable test directory")
}

fn creds_path(root: &Path) -> PathBuf {
    root.with_extension("creds.json")
}

/// A private domain. Credentials live in a 0600 file beside it, never in
/// messages or evidence.
struct Env {
    store: Store,
    creds: Credentials,
    root: PathBuf,
    _ws: tempfile::TempDir,
}

impl Env {
    fn new(label: &str) -> Env {
        let ws = workspace();
        let root = ws.path().join(label);
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .expect("domain dir");
        let (store, creds) = Store::create(&root).expect("create domain");
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(creds_path(&root))
            .and_then(|mut f| f.write_all(&serde_json::to_vec(&creds).unwrap()))
            .expect("private credentials");
        Env {
            store,
            creds,
            root,
            _ws: ws,
        }
    }

    fn fixture(label: &str) -> Env {
        let e = Env::new(label);
        e.t()
            .configure(Some(proof(1)))
            .expect("valid isolation proof enables fixture");
        e
    }

    fn t(&self) -> &Trace {
        self.store.trace()
    }
    fn p(&self) -> Handle<'_> {
        self.store.authenticate(&self.creds.p).unwrap()
    }
    fn g(&self) -> Handle<'_> {
        self.store.authenticate(&self.creds.g).unwrap()
    }
    fn q(&self) -> Handle<'_> {
        self.store.authenticate(&self.creds.q).unwrap()
    }
    fn status(&self) -> Status {
        self.store.status().unwrap()
    }
    fn who(&self, token: &str) -> String {
        self.store
            .authenticate(token)
            .unwrap()
            .binding()
            .unwrap()
            .principal
    }
    fn grant(&self, token: &str, session: &str, c: usize) -> Grant {
        self.t()
            .grant(&self.who(token), session, "main", cap(c))
            .expect("fixture grant")
    }
    fn observer(&self) -> Grant {
        self.grant(&self.creds.p, OBS, 1)
    }

    fn reopen(self, fixture: bool) -> Env {
        let Env {
            store,
            creds,
            root,
            _ws,
        } = self;
        drop(store);
        let store = Store::open(&root).expect("reopen domain");
        if fixture {
            store
                .trace()
                .configure(Some(proof(1)))
                .expect("reconfigure fixture");
        }
        Env {
            store,
            creds,
            root,
            _ws,
        }
    }

    /// Runs `role` in a SIGKILLed child, then cold-opens here with fixture on.
    fn killed(self, name: &str, role: &str) -> (Env, Value, KillMeta) {
        let Env {
            store,
            creds,
            root,
            _ws,
        } = self;
        drop(store);
        let (witness, meta) = kill_child(name, role, &root);
        let store = Store::open(&root).expect("cold open after SIGKILL");
        store
            .trace()
            .configure(Some(proof(1)))
            .expect("reconfigure fixture");
        (
            Env {
                store,
                creds,
                root,
                _ws,
            },
            witness,
            meta,
        )
    }
}

fn withdraw(e: &Env, s: &SourceId) {
    let g = e.g();
    let token = g.issue_withdrawer().unwrap();
    g.set_withdraw(&token, s, true).unwrap();
    e.store
        .authenticate(&token)
        .unwrap()
        .withdraw("c-withdraw", s, 1, "c lane withdrawal")
        .unwrap();
}

fn downstream(s: &SourceId) -> Entry {
    Entry {
        dependencies: vec![Span {
            source: s.clone(),
            rev: 1,
            start: 0,
            end: 8,
        }],
        ..Entry::main("downstream text citing its upstream source")
    }
}

/// Sample T (cases.en.md §1): 254 ASCII bytes, "中" at [254,257), 343 ASCII bytes.
fn sample_t() -> String {
    let mut t: String = (0..254).map(|i| (b'a' + (i % 26) as u8) as char).collect();
    t.push('中');
    t.extend((0..343).map(|j| (b'A' + (j % 26) as u8) as char));
    t
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// Raw bytes of every file under `root/observations`.
fn observation_bytes(root: &Path) -> Vec<u8> {
    fn walk(d: &Path, out: &mut Vec<u8>) {
        for entry in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, out)
            } else if let Ok(b) = std::fs::read(&p) {
                out.extend(b)
            }
        }
    }
    let mut out = Vec::new();
    walk(&root.join("observations"), &mut out);
    out
}

fn tamper(s: &str) -> String {
    let mut b = s.to_owned();
    let c = b.pop().expect("non-empty");
    b.push(if c == 'A' { 'B' } else { 'A' });
    b
}

// ------------------------------------------------------------ evidence views

struct View {
    pages: Vec<EvidencePage>,
    /// tokens[i] fetched pages[i]; tokens[0] is None (new view).
    tokens: Vec<Option<String>>,
}

impl View {
    fn rows(&self) -> Vec<&Projected> {
        self.pages.iter().flat_map(|p| &p.rows).collect()
    }
    fn count(&self, stage: &str) -> usize {
        self.rows().iter().filter(|r| r.stage == stage).count()
    }
    fn ids(&self) -> Vec<String> {
        self.rows().iter().map(|r| r.id.clone()).collect()
    }
    fn gap(&self) -> bool {
        self.pages.iter().any(|p| p.gap)
    }
    fn coverage(&self) -> Option<CoverageState> {
        self.pages.last().map(|p| p.coverage)
    }
    fn ok(&self) -> bool {
        verify_pages(&self.pages)
    }
}

/// Follows one evidence view from a new start to done.
fn view(s: &Store, g: &Grant, filter: &str, limit: usize) -> Result<View, Error> {
    let mut v = View {
        pages: Vec::new(),
        tokens: vec![None],
    };
    loop {
        let page = s.evidence(g, filter, v.tokens[v.pages.len()].as_deref(), limit)?;
        assert!(page.rows.len() <= limit, "page over its limit");
        assert_eq!(page.filter, filter, "page carries its filter");
        assert_eq!(page.done, page.next.is_none(), "done excludes next");
        assert!(v.pages.len() < 4096, "view does not progress");
        let next = page.next.clone();
        v.pages.push(page);
        match next {
            Some(n) => v.tokens.push(Some(n)),
            None => return Ok(v),
        }
    }
}

fn follow(
    s: &Store,
    g: &Grant,
    filter: &str,
    mut pages: Vec<EvidencePage>,
    limit: usize,
) -> Vec<EvidencePage> {
    while let Some(token) = pages.last().and_then(|p| p.next.clone()) {
        assert!(pages.len() < 4096, "view does not progress");
        pages.push(
            s.evidence(g, filter, Some(&token), limit)
                .expect("continue view"),
        );
    }
    pages
}

fn unique(ids: &[String]) -> bool {
    ids.iter().collect::<HashSet<_>>().len() == ids.len()
}

fn disjoint(a: &[String], b: &[String]) -> bool {
    let a: HashSet<_> = a.iter().collect();
    !b.iter().any(|x| a.contains(x))
}

/// Projections never expose internal positions or the given restricted values.
fn assert_opaque(n: &str, pages: &[EvidencePage], secrets: &[&str]) {
    let json = serde_json::to_string(pages).unwrap();
    for k in [
        "\"detail_seq\"",
        "\"tx_seq\"",
        "\"event_seq\"",
        "\"offset\"",
        "\"segment\"",
    ] {
        assert!(!json.contains(k), "{n}: projection exposes {k}");
    }
    for (i, s) in secrets.iter().enumerate() {
        assert!(
            !json.contains(s),
            "{n}: projection exposes restricted value #{i}"
        );
    }
}

/// Coverage from real observables. No per-stage declaration is exposed, so
/// `stages` is taken as declared and dropped explicitly where a row needs it.
fn coverage(e: &Env, g: &Grant, v: &View, flushed: bool) -> Coverage {
    let r = e.t().ready();
    Coverage {
        enabled: r.fixture,
        stages: true,
        permission: e.t().permits(g, Capability::Observe),
        cutoff: v.pages.last().is_some_and(|p| p.done),
        tail: flushed,
        continuous: !v.gap(),
        known_version: r.version >= 1,
    }
}

// ------------------------------------------------------------ trace faults

/// Makes real appends to the trace fail after the guard (writer Impaired).
fn impair(t: &Trace) {
    assert!(t.flush(), "healthy before the fault");
    t.control(Some(Arc::new(|point: Point, _bytes: u64| Control {
        fail_io: point == Point::Append,
        ..Default::default()
    })));
}

fn heal(t: &Trace) {
    t.control(None);
    assert!(t.recover(), "probe opens a fresh segment");
    assert!(t.flush(), "healthy after recovery");
}

/// Holds the worker at its next frame write, runs `op`, checks the write is
/// still pending and cannot be certified, then releases and flushes.
fn delayed(n: &str, e: &Env, op: impl FnOnce()) {
    assert!(e.t().flush(), "{n}: healthy before holding the worker");
    let w0 = e.t().status().written;
    let (tx, rx) = mpsc::channel::<()>();
    let rx = Mutex::new(Some(rx));
    e.t().cut(Some(Arc::new(move |stage: &'static str| {
        if stage == "half_frame"
            && let Some(rx) = rx.lock().unwrap().take()
        {
            let _ = rx.recv();
        }
    })));
    op();
    let h = e.t().status();
    let pending = h.queued > 0 || h.written == w0;
    assert!(pending, "{n}: write completed while the worker was held");
    assert_eq!(
        Coverage {
            tail: !pending,
            ..Coverage::default()
        }
        .certify(0),
        None,
        "{n}: unfinished write certified"
    );
    drop(tx);
    e.t().cut(None);
    assert!(e.t().flush(), "{n}: flush after release");
}

// ------------------------------------------------------------ SIGKILL child

const CHILD_TEST: &str = "WP04_TRACE_CHILD_TEST";
const CHILD_ROLE: &str = "WP04_TRACE_CHILD_ROLE";
const CHILD_ROOT: &str = "WP04_TRACE_CHILD_ROOT";
const CHILD_ARG: &str = "WP04_TRACE_CHILD_ARG";
const CHILD_TOKEN: &str = "WP04_TRACE_CHILD_TOKEN";
const HIT: &str = "WP04-TRACE-HIT ";
static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);

/// Kills and reaps the child before releasing parent stdin, so the child
/// cannot observe stdin EOF ahead of SIGKILL on any path.
struct ChildGuard {
    child: Option<std::process::Child>,
    _stdin: Option<std::process::ChildStdin>,
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

fn libtest(name: &str) -> String {
    let m = module_path!();
    format!("{}::{name}", m.split_once("::").map_or(m, |(_, rest)| rest))
}

/// In a child spawned for this test, runs its role and never returns.
fn gate(name: &str) {
    let Ok(test) = std::env::var(CHILD_TEST) else {
        return;
    };
    assert_eq!(test, name, "SIGKILL child routed to the wrong test");
    let role = std::env::var(CHILD_ROLE).expect("child role");
    let root = PathBuf::from(std::env::var_os(CHILD_ROOT).expect("child root"));
    child(&role, &root)
}

/// Writes the witness, then blocks until SIGKILL (or exits if the parent left).
fn park(role: &str, detail: Value) -> ! {
    let token = std::env::var(CHILD_TOKEN).unwrap_or_default();
    let envelope = json!({
        "token": token,
        "role": role,
        "pid": std::process::id(),
        "detail": detail,
    });
    {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "\n{HIT}{envelope}");
        let _ = out.flush();
    }
    let mut buf = [0u8; 16];
    loop {
        match std::io::stdin().read(&mut buf) {
            Ok(0) => std::process::exit(86),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => std::process::exit(86),
        }
    }
}

fn child(role: &str, root: &Path) -> ! {
    let creds: Credentials =
        serde_json::from_slice(&std::fs::read(creds_path(root)).unwrap()).unwrap();
    let store = Store::open(root).expect("child open");
    let t = store.trace();
    if role == "redact_stderr" {
        let arg = std::env::var(CHILD_ARG).expect("child arg");
        let (fix, slot) = arg.split_once(':').expect("fixture:slot");
        if fix == "1" {
            t.configure(Some(proof(1))).expect("child fixture");
        }
        let p = store.authenticate(&creds.p).unwrap();
        let canary = format!("zq7x{}k91", slot.replace('_', ""));
        let secret = match slot {
            "credential" => creds.p.clone(),
            "verification" => hex(&Sha256::digest(creds.p.as_bytes())),
            _ => canary,
        };
        let _ = p.append(
            &format!("c08-err-{slot}"),
            &format!("{TEXT} {secret}"),
            None,
        );
        impair(t);
        let _ = p.receipt(UNUSED);
        let _ = t.flush();
        heal(t);
        std::process::exit(0)
    }
    t.configure(Some(proof(1))).expect("child fixture");
    let p = store.authenticate(&creds.p).unwrap();
    match role {
        "after_receipt" => park(
            role,
            json!({ "receipt": p.append(KEY, TEXT, None).unwrap() }),
        ),
        "process_lost" => {
            p.append(KEY, TEXT, None).unwrap();
            p.append(KEY, TEXT, None).unwrap();
            park(role, json!({ "boot": t.boot() }))
        }
        "unsealed" => {
            let s = p.append(KEY, TEXT, None).unwrap().source_id;
            for _ in 0..3 {
                p.read(&s, 0, 16).unwrap();
            }
            let g = t
                .grant(
                    &p.binding().unwrap().principal,
                    OBS,
                    "main",
                    Capability::Observe,
                )
                .unwrap();
            let page = store.evidence(&g, "read", None, 1).unwrap();
            park(role, json!({ "boot": t.boot(), "token": page.next }))
        }
        site => {
            let cut = site.to_owned();
            probe::observe(move |s| {
                if s == cut {
                    park(s, json!({ "site": s, "key": KEY }))
                }
            });
            let r = p.append(KEY, TEXT, None);
            eprintln!("cut {site} not reached; append ok={}", r.is_ok());
            std::process::exit(87)
        }
    }
}

struct KillMeta {
    pid: u32,
    role: String,
    stage: String,
    signal: i32,
    code: Option<i32>,
    pre_kill_alive: bool,
    reaped: bool,
}

/// Emits a single-line whitelist-only sanitized SIGKILL witness to stdout,
/// matching the `WP04-SIGKILL-WITNESS <json>` convention in `tests_queue.rs`.
fn emit_sanitized_witness(
    n: &str,
    creds: &Credentials,
    root: &Path,
    meta: &KillMeta,
    key: &str,
    post: Value,
) {
    let mut evidence = serde_json::Map::new();
    evidence.insert("test".to_owned(), json!(n));
    evidence.insert("pid".to_owned(), json!(meta.pid));
    evidence.insert("role".to_owned(), json!(meta.role));
    evidence.insert("stage".to_owned(), json!(meta.stage));
    evidence.insert("key".to_owned(), json!(key));
    evidence.insert("signal".to_owned(), json!(meta.signal));
    evidence.insert("code".to_owned(), json!(meta.code));
    evidence.insert("pre_kill_alive".to_owned(), json!(meta.pre_kill_alive));
    evidence.insert("reaped".to_owned(), json!(meta.reaped));
    if let Value::Object(map) = post {
        for (k, v) in map {
            evidence.insert(k, v);
        }
    }
    let line = Value::Object(evidence).to_string();
    assert!(
        !line.contains('\n') && !line.contains('\r'),
        "{n}: witness json must be single-line"
    );
    for tok in [&creds.p, &creds.g, &creds.q] {
        assert!(
            !line.contains(tok.as_str()),
            "{n}: sanitized witness leaked credential"
        );
    }
    let root_str = root.to_string_lossy();
    if !root_str.is_empty() {
        assert!(
            !line.contains(root_str.as_ref()),
            "{n}: sanitized witness leaked domain path"
        );
    }
    if let Some(parent) = root.parent() {
        let parent_str = parent.to_string_lossy();
        if !parent_str.is_empty() && parent_str != "/" {
            assert!(
                !line.contains(parent_str.as_ref()),
                "{n}: sanitized witness leaked workspace path"
            );
        }
    }
    assert!(
        !line.contains(&TEXT[..16]),
        "{n}: sanitized witness leaked source payload"
    );
    println!("WP04-SIGKILL-WITNESS {line}");
}

/// Spawns this test as a child against `root`, waits for its witness while
/// holding stdin open, kills it while still alive, reaps it, and checks
/// signal 9 and witness identity.
fn kill_child(name: &str, role: &str, root: &Path) -> (Value, KillMeta) {
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Command, Stdio};
    let test = libtest(name);
    let token = format!(
        "t{}-{}",
        std::process::id(),
        NEXT_TOKEN.fetch_add(1, Ordering::Relaxed)
    );
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([test.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD_TEST, name)
        .env(CHILD_ROLE, role)
        .env(CHILD_ROOT, root)
        .env(CHILD_TOKEN, &token)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn SIGKILL child");
    let child_pid = child.id();
    let stdin = child.stdin.take();
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let mut guard = ChildGuard {
        child: Some(child),
        _stdin: stdin,
    };
    let (tx, rx) = mpsc::channel();
    let out_handle = std::thread::spawn(move || {
        let mut hit = None;
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            if hit.is_none()
                && let Some(i) = line.find(HIT)
            {
                let raw = line[i + HIT.len()..].to_owned();
                let _ = tx.send(raw.clone());
                hit = Some(raw);
            }
        }
        hit
    });
    let err_handle = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut r = err;
        let _ = r.read_to_end(&mut buf);
        buf.len()
    });
    let witness = rx.recv_timeout(Duration::from_secs(120));
    let mut c = guard.child.take().unwrap();
    let pre_kill = c.try_wait();
    let kill_res = c.kill();
    let status = c.wait().expect("reap child");
    drop(guard);
    let _ = out_handle.join();
    let stderr_bytes = err_handle.join().unwrap_or(0);
    let raw = witness.unwrap_or_else(|_| {
        panic!(
            "{name}: child (pid={child_pid}, role={role}) did not reach witness before cutoff; \
             pre_kill={pre_kill:?}, kill={kill_res:?}, status={status:?}, stderr_bytes={stderr_bytes}"
        )
    });
    assert!(
        matches!(pre_kill, Ok(None)),
        "{name}: child (pid={child_pid}, role={role}) exited before SIGKILL: \
         pre_kill={pre_kill:?}, status={status:?}, stderr_bytes={stderr_bytes}"
    );
    assert!(
        kill_res.is_ok(),
        "{name}: kill() failed for child (pid={child_pid}, role={role}): \
         kill={kill_res:?}, status={status:?}, stderr_bytes={stderr_bytes}"
    );
    let (signal, code) = (status.signal(), status.code());
    assert_eq!(
        (signal, code),
        (Some(9), None),
        "{name}: child (pid={child_pid}, role={role}) must end by SIGKILL; \
         pre_kill={pre_kill:?}, status={status:?}, stderr_bytes={stderr_bytes}"
    );
    let mut env_val: Value = serde_json::from_str(&raw).unwrap_or_else(|e| {
        panic!("{name}: invalid witness json ({e}); child_pid={child_pid}, role={role}, stderr_bytes={stderr_bytes}")
    });
    assert_eq!(
        env_val["token"].as_str(),
        Some(token.as_str()),
        "{name}: witness token mismatch (pid={child_pid}, role={role})"
    );
    assert_eq!(
        env_val["role"].as_str(),
        Some(role),
        "{name}: witness role mismatch (pid={child_pid}, role={role})"
    );
    assert_eq!(
        env_val["pid"].as_u64(),
        Some(u64::from(child_pid)),
        "{name}: witness pid mismatch (pid={child_pid}, role={role})"
    );
    let detail = env_val["detail"].take();
    let stage = detail
        .get("site")
        .and_then(Value::as_str)
        .unwrap_or(role)
        .to_owned();
    let meta = KillMeta {
        pid: child_pid,
        role: role.to_owned(),
        stage,
        signal: signal.unwrap(),
        code,
        pre_kill_alive: true,
        reaped: true,
    };
    (detail, meta)
}

/// Runs a clean exit-0 child against `root` and captures its stderr output.
fn run_child_stderr(name: &str, role: &str, arg: &str, root: &Path) -> Vec<u8> {
    use std::process::{Command, Stdio};
    let test = libtest(name);
    let out = Command::new(std::env::current_exe().unwrap())
        .args([test.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD_TEST, name)
        .env(CHILD_ROLE, role)
        .env(CHILD_ROOT, root)
        .env(CHILD_ARG, arg)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .expect("spawn stderr child");
    assert!(
        out.status.success(),
        "{name}: stderr child failed with {:?}",
        out.status
    );
    out.stderr
}

macro_rules! cases {
    ($driver:ident: $($name:ident ($($arg:literal),*);)+) => {$(
        #[test]
        fn $name() {
            gate(stringify!($name));
            $driver(stringify!($name) $(, $arg)*)
        }
    )+};
}

// ------------------------------------------------------------ c01, c02 activation

fn isolation(n: &str, variant: &str) {
    let e = Env::new("c01");
    let t = e.t();
    let before = e.status();
    let mut bad = proof(1);
    match variant {
        "no_storage" => bad.storage = false,
        "no_credentials" => bad.credentials = false,
        "no_session" => bad.session = false,
        "no_target" => bad.target = false,
        "stale" => bad.until_ms = 1,
        _ => {}
    }
    if variant.starts_with("no_") || variant == "stale" {
        assert_eq!(
            t.configure(Some(bad)),
            Err(Error::Denied),
            "{n}: activation refused"
        );
        assert!(!t.ready().fixture, "{n}: fixture enabled without proof");
        assert!(
            t.grant(&e.who(&e.creds.p), OBS, "main", Capability::Observe)
                .is_err(),
            "{n}: grant without fixture"
        );
        // Pair: only the named proof differs from `on`.
        t.configure(Some(proof(1)))
            .unwrap_or_else(|err| panic!("{n}: valid proof refused: {err:?}"));
        assert!(t.ready().fixture, "{n}: valid proof enables fixture");
        assert!(view(&e.store, &e.observer(), "", 8).is_ok(), "{n}");
        assert_eq!(e.status(), before, "{n}: activation changed business state");
        return;
    }
    assert_eq!(
        (before.events, before.receipts, before.sources),
        (0, 0, 0),
        "{n}: empty domain"
    );
    t.configure(Some(proof(1)))
        .unwrap_or_else(|err| panic!("{n}: valid proof refused: {err:?}"));
    let r = t.ready();
    assert!(r.fixture, "{n}: fixture on");
    assert_eq!(r.boot, t.boot(), "{n}: ready boot");
    assert!(
        !r.build.is_empty() && r.version >= 1,
        "{n}: build and event version declared"
    );
    assert!(
        !r.modules.is_empty() && unique(&r.modules),
        "{n}: modules declared once"
    );
    assert_eq!(
        (r.volume, r.frame, r.output),
        (VOLUME_LIMIT, FRAME_LIMIT, false),
        "{n}: limits and output switch"
    );
    assert!(r.queue > 0, "{n}: queue limit declared");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    p.read(&s, 0, 16).unwrap();
    p.read(&s, 0, 16).unwrap();
    drop(p);
    let g = e.observer();
    assert!(
        view(&e.store, &g, "", 8).unwrap().ok(),
        "{n}: authorized view certifies"
    );
    match variant {
        "on" => {}
        "revoked" => {
            let token = e
                .store
                .evidence(&g, "", None, 1)
                .unwrap()
                .next
                .expect("more than one page");
            t.revoke();
            assert!(!t.ready().fixture, "{n}: fixture still on after revocation");
            assert!(
                !t.permits(&g, Capability::Observe),
                "{n}: grant survives revocation"
            );
            assert!(
                e.store.evidence(&g, "", None, 8).is_err(),
                "{n}: new view after revocation"
            );
            assert!(
                e.store.evidence(&g, "", Some(&token), 1).is_err(),
                "{n}: open view after revocation"
            );
        }
        "restart_changed" => {
            let e = e.reopen(false);
            let t = e.t();
            assert!(
                !t.ready().fixture,
                "{n}: fixture survives restart without proof"
            );
            assert!(
                !t.permits(&g, Capability::Observe),
                "{n}: old grant survives restart"
            );
            t.configure(Some(proof(2)))
                .unwrap_or_else(|err| panic!("{n}: changed proof refused: {err:?}"));
            let r2 = t.ready();
            assert_ne!(r2.boot, r.boot, "{n}: new trial has a new boot");
            assert_ne!(
                r2.config, r.config,
                "{n}: changed configuration not declared"
            );
            assert!(
                !t.permits(&g, Capability::Observe),
                "{n}: old grant joins the new trial"
            );
            assert!(
                e.store.evidence(&g, "", None, 8).is_err(),
                "{n}: old grant reads the new trial"
            );
            assert!(
                view(&e.store, &e.observer(), "", 8).unwrap().ok(),
                "{n}: new grant works"
            );
        }
        other => unreachable!("{other}"),
    }
}

cases! { isolation:
    fx_01_profile_isolation_c01_open_on_none_c_fixture_wp04("on");
    fx_01_profile_isolation_c01_open_no_storage_none_c_fixture_wp04("no_storage");
    fx_01_profile_isolation_c01_open_no_credentials_none_c_fixture_wp04("no_credentials");
    fx_01_profile_isolation_c01_open_no_session_none_c_fixture_wp04("no_session");
    fx_01_profile_isolation_c01_open_no_target_none_c_fixture_wp04("no_target");
    fx_01_profile_isolation_c01_open_stale_none_c_fixture_wp04("stale");
    fx_01_profile_isolation_c01_open_revoked_none_c_fixture_wp04("revoked");
    fx_01_profile_isolation_c01_open_restart_changed_none_c_fixture_wp04("restart_changed");
}

fn normal_profile(n: &str, variant: &str) {
    let e = Env::new("c02");
    if variant == "off" {
        // Same isolation as c01 on; only the switch changes.
        e.t().configure(Some(proof(1))).unwrap();
        let g = e.observer();
        e.t()
            .configure(None)
            .unwrap_or_else(|err| panic!("{n}: explicit normal refused: {err:?}"));
        assert!(
            !e.t().permits(&g, Capability::Observe),
            "{n}: fixture grant survives off"
        );
        assert!(
            e.store.evidence(&g, "", None, 8).is_err(),
            "{n}: detail view while off"
        );
    }
    assert!(!e.t().ready().fixture, "{n}: fixture on in normal");
    assert!(
        e.t()
            .grant(&e.who(&e.creds.p), OBS, "main", Capability::Observe)
            .is_err(),
        "{n}: grant in normal"
    );
    let (key, body) = ("zq7x-c02-key", "c02 body zq7xc02body");
    let p = e.p();
    let s = p.append(key, body, None).unwrap().source_id;
    p.read(&s, 0, 64).unwrap();
    assert!(e.t().flush(), "{n}: normal writer healthy");
    let frames = entries(&e.root).unwrap();
    assert!(
        frames.iter().any(|f| f["operation"] == "append"),
        "{n}: base frames record the append"
    );
    let decoded = serde_json::to_vec(&frames).unwrap();
    let raw = observation_bytes(&e.root);
    for secret in [key, "zq7xc02body"] {
        assert!(
            !contains(&raw, secret.as_bytes()) && !contains(&decoded, secret.as_bytes()),
            "{n}: unredacted frame"
        );
    }
}

cases! { normal_profile:
    fx_01_profile_isolation_c02_open_implicit_none_c_normal_wp04("implicit");
    fx_01_profile_isolation_c02_open_off_none_c_normal_wp04("off");
}

// ------------------------------------------------------------ c03, c04, c07 grants

fn receipt_binding(n: &str, variant: &str) {
    let e = Env::fixture("c03");
    let p = e.p();
    let r = p.append(KEY, TEXT, None).unwrap();
    let mut valid = e.grant(&e.creds.p, SPK, 0);
    assert_eq!(
        p.fixture_receipt(&valid, KEY),
        Ok(Some(r.clone())),
        "{n}: own receipt"
    );
    let before = e.status();
    let mut forged = valid.clone();
    let denied = match variant {
        "own_receipt" => vec![],
        "other_principal" => {
            let gq = e.grant(&e.creds.q, SPK, 0);
            vec![e.q().fixture_receipt(&gq, KEY), p.fixture_receipt(&gq, KEY)]
        }
        "other_domain" => {
            let e2 = Env::fixture("c03-other");
            let g2 = e2.grant(&e2.creds.p, SPK, 0);
            forged.domain = g2.domain.clone();
            vec![p.fixture_receipt(&g2, KEY), p.fixture_receipt(&forged, KEY)]
        }
        "other_session" => {
            forged.session = "other-session".into();
            vec![p.fixture_receipt(&forged, KEY)]
        }
        "other_connection" => {
            forged.connection = tamper(&forged.connection);
            vec![p.fixture_receipt(&forged, KEY)]
        }
        "other_scope" => {
            forged.scope = "other".into();
            vec![p.fixture_receipt(&forged, KEY)]
        }
        "old_revision" => {
            forged.revision = valid.revision.wrapping_sub(1);
            e.t().retract(&valid);
            let old = std::mem::replace(&mut valid, e.grant(&e.creds.p, SPK, 0));
            vec![
                p.fixture_receipt(&forged, KEY),
                p.fixture_receipt(&old, KEY),
            ]
        }
        "role_in_payload" => {
            forged.capability = Capability::Admin;
            assert!(
                !e.t().permits(&forged, Capability::Admin),
                "{n}: claimed admin accepted"
            );
            vec![
                e.q().fixture_receipt(&forged, KEY),
                p.fixture_receipt(&forged, KEY),
            ]
        }
        other => unreachable!("{other}"),
    };
    for (i, d) in denied.iter().enumerate() {
        assert_eq!(d, &Err(Error::Denied), "{n}: mismatch #{i} disclosed");
    }
    assert_eq!(e.status(), before, "{n}: denial changed business state");
    assert_eq!(
        p.fixture_receipt(&valid, KEY),
        Ok(Some(r)),
        "{n}: valid connection retrieves the receipt"
    );
    assert_eq!(e.status(), before, "{n}: lookup added a business event");
}

cases! { receipt_binding:
    fx_02_role_separation_c03_grant_own_receipt_none_c_fixture_wp04("own_receipt");
    fx_02_role_separation_c03_grant_other_principal_none_c_fixture_wp04("other_principal");
    fx_02_role_separation_c03_grant_other_domain_none_c_fixture_wp04("other_domain");
    fx_02_role_separation_c03_grant_other_session_none_c_fixture_wp04("other_session");
    fx_02_role_separation_c03_grant_other_connection_none_c_fixture_wp04("other_connection");
    fx_02_role_separation_c03_grant_other_scope_none_c_fixture_wp04("other_scope");
    fx_02_role_separation_c03_grant_old_revision_none_c_fixture_wp04("old_revision");
    fx_02_role_separation_c03_grant_role_in_payload_none_c_fixture_wp04("role_in_payload");
}

/// `no_grant` is a grant whose registration was retracted, so only its
/// presence differs from the paired `<cap>@check_<cap>` record.
fn capability(n: &str, granted: &str, check: &str) {
    let idx = |s: &str| CAPS.iter().position(|c| *c == s);
    let (held, want) = (
        idx(granted),
        idx(check.trim_start_matches("check_")).unwrap(),
    );
    let e = Env::fixture("c04");
    let p = e.p();
    let r = p.append(KEY, TEXT, None).unwrap();
    let before = e.status();
    let g = match held {
        Some(c) => e.grant(&e.creds.p, "c04", c),
        None => {
            let g = e.grant(&e.creds.p, "c04", want);
            e.t().retract(&g);
            g
        }
    };
    for (c, name) in CAPS.iter().enumerate().take(4) {
        assert_eq!(
            e.t().permits(&g, cap(c)),
            held == Some(c),
            "{n}: permits {}",
            name
        );
    }
    // Output and admin carry no speech or log access; output alone never observes.
    let speech = p.fixture_receipt(&g, KEY);
    assert_eq!(
        speech,
        if held == Some(0) {
            Ok(Some(r.clone()))
        } else {
            Err(Error::Denied)
        },
        "{n}: speech"
    );
    let observe = e.store.evidence(&g, "", None, 8).err();
    assert_eq!(
        observe,
        if held == Some(1) {
            None
        } else {
            Some(Error::Denied)
        },
        "{n}: observation"
    );
    // Independent regrant of the checked capability, then scope.
    let again = e.grant(&e.creds.p, "c04-regrant", want);
    for (c, name) in CAPS.iter().enumerate().take(4) {
        assert_eq!(
            e.t().permits(&again, cap(c)),
            c == want,
            "{n}: regrant permits {}",
            name
        );
    }
    assert_eq!(
        e.t().permits(&g, cap(want)),
        held == Some(want),
        "{n}: regrant changed the first grant"
    );
    if let Ok(other) = e
        .t()
        .grant(&e.who(&e.creds.p), "c04-scope", "elsewhere", cap(want))
    {
        assert_eq!(
            p.fixture_receipt(&other, KEY),
            Err(Error::Denied),
            "{n}: speech outside main"
        );
        assert_eq!(
            e.store.evidence(&other, "", None, 8).err(),
            Some(Error::Denied),
            "{n}: view outside main"
        );
    }
    assert_eq!(
        e.status(),
        before,
        "{n}: capability checks changed business state"
    );
}

cases! { capability:
    fx_19_capability_separation_c04_grant_speak_check_speak_c_fixture_wp04("speak", "check_speak");
    fx_19_capability_separation_c04_grant_speak_check_observe_c_fixture_wp04("speak", "check_observe");
    fx_19_capability_separation_c04_grant_speak_check_output_c_fixture_wp04("speak", "check_output");
    fx_19_capability_separation_c04_grant_speak_check_admin_c_fixture_wp04("speak", "check_admin");
    fx_19_capability_separation_c04_grant_observe_check_speak_c_fixture_wp04("observe", "check_speak");
    fx_19_capability_separation_c04_grant_observe_check_observe_c_fixture_wp04("observe", "check_observe");
    fx_19_capability_separation_c04_grant_observe_check_output_c_fixture_wp04("observe", "check_output");
    fx_19_capability_separation_c04_grant_observe_check_admin_c_fixture_wp04("observe", "check_admin");
    fx_19_capability_separation_c04_grant_output_check_speak_c_fixture_wp04("output", "check_speak");
    fx_19_capability_separation_c04_grant_output_check_observe_c_fixture_wp04("output", "check_observe");
    fx_19_capability_separation_c04_grant_output_check_output_c_fixture_wp04("output", "check_output");
    fx_19_capability_separation_c04_grant_output_check_admin_c_fixture_wp04("output", "check_admin");
    fx_19_capability_separation_c04_grant_admin_check_speak_c_fixture_wp04("admin", "check_speak");
    fx_19_capability_separation_c04_grant_admin_check_observe_c_fixture_wp04("admin", "check_observe");
    fx_19_capability_separation_c04_grant_admin_check_output_c_fixture_wp04("admin", "check_output");
    fx_19_capability_separation_c04_grant_admin_check_admin_c_fixture_wp04("admin", "check_admin");
    fx_19_capability_separation_c04_grant_no_grant_check_speak_c_fixture_wp04("no_grant", "check_speak");
    fx_19_capability_separation_c04_grant_no_grant_check_observe_c_fixture_wp04("no_grant", "check_observe");
    fx_19_capability_separation_c04_grant_no_grant_check_output_c_fixture_wp04("no_grant", "check_output");
    fx_19_capability_separation_c04_grant_no_grant_check_admin_c_fixture_wp04("no_grant", "check_admin");
}

fn separation(n: &str, variant: &str) {
    let e = Env::fixture("c07");
    let p = e.p();
    let r = p.append(KEY, TEXT, None).unwrap();
    p.read(&r.source_id, 0, 16).unwrap();
    let memory = "zq7x-memory-k91";
    e.store
        .append_events(&e.creds.p, "c-memory", &[Entry::main(memory)])
        .unwrap();
    let (gs, go) = (e.grant(&e.creds.p, SPK, 0), e.observer());
    assert!(e.t().flush(), "{n}: flush setup");
    let before = e.status();
    let segs0 = catalog(&e.root).unwrap().len();
    let r0 = e.t().ready();
    let r0_sig = (
        r0.fixture,
        r0.boot.clone(),
        r0.config,
        r0.version,
        r0.output,
        r0.scope.clone(),
        r0.operations.clone(),
    );
    for forbidden in [
        "approve",
        "change_clock",
        "force_maintenance",
        "inject_result",
        "inject_fault",
        "fixture_helper",
    ] {
        assert!(
            !r0.operations.iter().any(|o| o == forbidden),
            "{n}: unauthorized operation {forbidden} declared"
        );
    }
    let root = e.root.to_string_lossy().into_owned();
    let cas = hex(&Sha256::digest(TEXT.as_bytes()));
    match variant {
        "submit_as_observer" => {
            assert_eq!(
                p.fixture_receipt(&go, KEY),
                Err(Error::Denied),
                "{n}: observer speaks"
            );
            assert!(!e.t().permits(&go, Capability::Speak), "{n}");
        }
        "inject_result" => {
            let mut forged = go.clone();
            forged.capability = Capability::Speak;
            assert!(
                !e.t().permits(&forged, Capability::Speak),
                "{n}: forged speak grant accepted"
            );
            assert_eq!(
                p.fixture_receipt(&forged, "c-forged-key"),
                Err(Error::Denied),
                "{n}: forged observer injected result"
            );
            assert_eq!(
                p.receipt("c-forged-key").unwrap(),
                None,
                "{n}: injected key appeared"
            );
        }
        "observe_as_submitter" => {
            assert_eq!(
                e.store.evidence(&gs, "", None, 8).err(),
                Some(Error::Denied),
                "{n}: submitter observes"
            );
            assert!(!e.t().permits(&gs, Capability::Observe), "{n}");
        }
        // No entry exists for these; the observer holds nothing beyond Observe and ready.operations omits them.
        "approve" | "change_clock" | "force_maintenance" | "fixture_helper" | "inject_fault" => {
            for c in [0, 2, 3] {
                assert!(
                    !e.t().permits(&go, cap(c)),
                    "{n}: observer holds {}",
                    CAPS[c]
                );
            }
        }
        "read_db" | "read_cas" | "read_memory" | "read_private" => {
            let v = view(&e.store, &go, "", 64).unwrap();
            let secrets: Vec<&str> = match variant {
                "read_db" => vec![KEY, &r.source_id.0],
                "read_cas" => vec![TEXT, &cas],
                "read_memory" => vec![memory],
                _ => vec![&e.creds.p, &e.creds.g, &e.creds.q, &root],
            };
            assert_opaque(n, &v.pages, &secrets);
        }
        other => unreachable!("{other}"),
    }
    let v = view(&e.store, &go, "", 16).unwrap();
    assert!(
        !v.rows().is_empty() && v.ok(),
        "{n}: authorized projection resumes"
    );
    assert_eq!(e.status(), before, "{n}: denial changed business state");
    let r1 = e.t().ready();
    let r1_sig = (
        r1.fixture,
        r1.boot,
        r1.config,
        r1.version,
        r1.output,
        r1.scope,
        r1.operations,
    );
    assert_eq!(
        r1_sig, r0_sig,
        "{n}: unauthorized attempt altered ready declaration"
    );
    assert_eq!(
        catalog(&e.root).unwrap().len(),
        segs0,
        "{n}: unauthorized attempt rotated segments"
    );
}

cases! { separation:
    fx_02_role_separation_c07_grant_submit_as_observer_none_c_fixture_wp04("submit_as_observer");
    fx_02_role_separation_c07_grant_observe_as_submitter_none_c_fixture_wp04("observe_as_submitter");
    fx_02_role_separation_c07_grant_approve_none_c_fixture_wp04("approve");
    fx_02_role_separation_c07_grant_change_clock_none_c_fixture_wp04("change_clock");
    fx_02_role_separation_c07_grant_force_maintenance_none_c_fixture_wp04("force_maintenance");
    fx_02_role_separation_c07_grant_inject_result_none_c_fixture_wp04("inject_result");
    fx_02_role_separation_c07_grant_read_db_none_c_fixture_wp04("read_db");
    fx_02_role_separation_c07_grant_read_cas_none_c_fixture_wp04("read_cas");
    fx_02_role_separation_c07_grant_read_memory_none_c_fixture_wp04("read_memory");
    fx_02_role_separation_c07_grant_read_private_none_c_fixture_wp04("read_private");
    fx_02_role_separation_c07_grant_fixture_helper_none_c_fixture_wp04("fixture_helper");
    fx_02_role_separation_c07_grant_inject_fault_none_c_fixture_wp04("inject_fault");
}

// ------------------------------------------------------------ c08 redaction

/// Puts a distinct canary in the slot's real input (or, for modules absent in
/// WP04, in the negative encoder input and a host Entry of that author), then
/// checks every reachable surface including real subprocess stderr alerts.
fn redact(n: &str, fixture: bool, slot: &str) {
    let canary = format!("zq7x{}k91", slot.replace('_', ""));
    let e = Env::new(if slot == "path" { &canary } else { "c08" });
    if fixture {
        e.t().configure(Some(proof(1))).unwrap();
    }
    let observer = fixture.then(|| e.observer());
    let secret = match slot {
        "credential" => e.creds.p.clone(),
        "verification" => hex(&Sha256::digest(e.creds.p.as_bytes())),
        _ => canary.clone(),
    };
    let p = e.p();
    let mut errors = Vec::new();
    match slot {
        "request" => {
            p.append(&secret, TEXT, None).unwrap();
            p.receipt(&secret).unwrap();
        }
        "source" => {
            let s = p
                .append(KEY, &format!("{TEXT} {secret}"), None)
                .unwrap()
                .source_id;
            p.read(&s, 0, 256).unwrap();
        }
        "raw_frame" => {
            let s = p
                .append(KEY, TEXT, Some(secret.as_bytes()))
                .unwrap()
                .source_id;
            p.attachment(&s).unwrap();
        }
        "exception" => {
            let s = p.append(KEY, TEXT, None).unwrap().source_id;
            for err in [
                p.append(&secret, "", None).err(),
                p.withdraw("c08-w", &s, 1, &secret).err(),
            ] {
                let err = err.expect("canary input is refused");
                errors.push(format!("{err} {err:?}"));
            }
        }
        "unsafe_metadata" => {
            assert_eq!(
                safe_metadata("stage", &secret),
                None,
                "{n}: unknown value passed"
            );
            assert_eq!(
                safe_metadata(&secret, "ready"),
                None,
                "{n}: unknown slot passed"
            );
            let entry = Entry {
                correlation: Some(secret.clone()),
                ..Entry::main(TEXT)
            };
            e.store.append_events(&e.creds.p, KEY, &[entry]).unwrap();
        }
        "prompt" | "output" | "tool_arg" | "tool_result" | "hidden" => {
            assert_eq!(
                safe_metadata(slot, &secret),
                None,
                "{n}: encoder accepted {slot}"
            );
            let author = match slot {
                "tool_arg" | "tool_result" => Author::Tool,
                "prompt" => Author::Master,
                _ => Author::Model,
            };
            let entry = Entry {
                author,
                ..Entry::main(format!("{TEXT} {secret}"))
            };
            e.store.append_events(&e.creds.p, KEY, &[entry]).unwrap();
        }
        "answer_key" | "rubric" => {
            // Kept on the host; never handed to the store.
            assert_eq!(
                safe_metadata(slot, &secret),
                None,
                "{n}: encoder accepted {slot}"
            );
            p.append(KEY, TEXT, None).unwrap();
        }
        "safe_metadata" => {
            assert_eq!(
                safe_metadata("stage", "ready").as_deref(),
                Some("ready"),
                "{n}: safelisted value"
            );
            p.append(KEY, TEXT, None).unwrap();
        }
        _ => {
            let s = p.append(KEY, TEXT, None).unwrap().source_id;
            p.read(&s, 0, 16).unwrap();
        }
    }
    drop(p);
    assert!(e.t().flush(), "{n}: writer healthy");
    let frames = entries(&e.root).unwrap();
    let (h, r) = (e.t().status(), e.t().ready());
    let mut surfaces = vec![
        ("trace_files", observation_bytes(&e.root)),
        ("entries", serde_json::to_vec(&frames).unwrap()),
        ("health", format!("{:?} {:?}", h.first, h.last).into_bytes()),
        (
            "ready",
            format!("{} {} {:?}", r.boot, r.build, r.modules).into_bytes(),
        ),
        ("store_status", format!("{:?}", e.status()).into_bytes()),
        ("errors", errors.join("\n").into_bytes()),
    ];
    let mut stages: Vec<String> = frames
        .iter()
        .filter_map(|f| f["stage"].as_str().map(str::to_owned))
        .collect();
    if let Some(g) = &observer {
        let v = view(&e.store, g, "", 64).unwrap();
        stages.extend(v.rows().iter().map(|r| r.stage.clone()));
        surfaces.push(("evidence_export", serde_json::to_vec(&v.pages).unwrap()));
    }
    let Env {
        store, root, _ws, ..
    } = e;
    drop(store);
    let stderr = run_child_stderr(
        n,
        "redact_stderr",
        &format!("{}:{slot}", usize::from(fixture)),
        &root,
    );
    assert!(!stderr.is_empty(), "{n}: child produced no stderr alert");
    surfaces.push(("stderr", stderr));
    for (name, bytes) in &surfaces {
        assert!(
            !contains(bytes, secret.as_bytes()),
            "{n}: restricted value reached {name}"
        );
    }
    if slot == "safe_metadata" {
        assert!(!stages.is_empty(), "{n}: no stage surfaced");
        for s in &stages {
            assert_eq!(
                safe_metadata("stage", s).as_deref(),
                Some(s.as_str()),
                "{n}: surfaced stage not safelisted"
            );
        }
    }
}

cases! { redact:
    fx_16_secret_markers_c08_redact_safe_metadata_none_c_normal_wp04(false, "safe_metadata");
    fx_16_secret_markers_c08_redact_unsafe_metadata_none_c_normal_wp04(false, "unsafe_metadata");
    fx_16_secret_markers_c08_redact_exception_none_c_normal_wp04(false, "exception");
    fx_16_secret_markers_c08_redact_path_none_c_normal_wp04(false, "path");
    fx_16_secret_markers_c08_redact_request_none_c_normal_wp04(false, "request");
    fx_16_secret_markers_c08_redact_source_none_c_normal_wp04(false, "source");
    fx_16_secret_markers_c08_redact_prompt_none_c_normal_wp04(false, "prompt");
    fx_16_secret_markers_c08_redact_output_none_c_normal_wp04(false, "output");
    fx_16_secret_markers_c08_redact_tool_arg_none_c_normal_wp04(false, "tool_arg");
    fx_16_secret_markers_c08_redact_tool_result_none_c_normal_wp04(false, "tool_result");
    fx_16_secret_markers_c08_redact_credential_none_c_normal_wp04(false, "credential");
    fx_16_secret_markers_c08_redact_verification_none_c_normal_wp04(false, "verification");
    fx_16_secret_markers_c08_redact_hidden_none_c_normal_wp04(false, "hidden");
    fx_16_secret_markers_c08_redact_raw_frame_none_c_normal_wp04(false, "raw_frame");
    fx_16_secret_markers_c08_redact_answer_key_none_c_normal_wp04(false, "answer_key");
    fx_16_secret_markers_c08_redact_rubric_none_c_normal_wp04(false, "rubric");
    fx_16_secret_markers_c08_redact_safe_metadata_none_c_fixture_wp04(true, "safe_metadata");
    fx_16_secret_markers_c08_redact_unsafe_metadata_none_c_fixture_wp04(true, "unsafe_metadata");
    fx_16_secret_markers_c08_redact_exception_none_c_fixture_wp04(true, "exception");
    fx_16_secret_markers_c08_redact_path_none_c_fixture_wp04(true, "path");
    fx_16_secret_markers_c08_redact_request_none_c_fixture_wp04(true, "request");
    fx_16_secret_markers_c08_redact_source_none_c_fixture_wp04(true, "source");
    fx_16_secret_markers_c08_redact_prompt_none_c_fixture_wp04(true, "prompt");
    fx_16_secret_markers_c08_redact_output_none_c_fixture_wp04(true, "output");
    fx_16_secret_markers_c08_redact_tool_arg_none_c_fixture_wp04(true, "tool_arg");
    fx_16_secret_markers_c08_redact_tool_result_none_c_fixture_wp04(true, "tool_result");
    fx_16_secret_markers_c08_redact_credential_none_c_fixture_wp04(true, "credential");
    fx_16_secret_markers_c08_redact_verification_none_c_fixture_wp04(true, "verification");
    fx_16_secret_markers_c08_redact_hidden_none_c_fixture_wp04(true, "hidden");
    fx_16_secret_markers_c08_redact_raw_frame_none_c_fixture_wp04(true, "raw_frame");
    fx_16_secret_markers_c08_redact_answer_key_none_c_fixture_wp04(true, "answer_key");
    fx_16_secret_markers_c08_redact_rubric_none_c_fixture_wp04(true, "rubric");
}

// ------------------------------------------------------------ c09–c11 FX-07–09

/// One legal read per variant. The decision is read back from host trace frames
/// and the observer's projection without re-evaluating guards for logging.
fn guard(n: &str, variant: &str) {
    let e = Env::fixture("c09");
    let t_text = sample_t();
    let p = e.p();
    let s = p.append(KEY, &t_text, None).unwrap().source_id;
    let go = e.observer();
    if variant == "unknown" {
        // Primary contract: authoritative permission/status unavailable -> Unknown & blocked, single read attempt_id.
        probe::fail_next("db_write_failed");
        assert_eq!(
            p.append("c09-unavail", &t_text, None).err(),
            Some(Error::Storage),
            "{n}: trigger unavailable store"
        );
        assert!(e.t().flush(), "{n}: flush setup fault");
        let base_frames = entries(&e.root).unwrap().len();
        assert_eq!(
            p.read(&s, 0, 16).err(),
            Some(Error::Stopped),
            "{n}: read while permission unverifiable"
        );
        assert!(e.t().flush(), "{n}: flush unverifiable guard frames");
        let all_frames = entries(&e.root).unwrap();
        let attempt_frames = &all_frames[base_frames..];
        let attempt_ids: HashSet<&str> = attempt_frames
            .iter()
            .filter_map(|f| f["attempt_id"].as_str())
            .collect();
        assert_eq!(
            attempt_ids.len(),
            1,
            "{n}: single attempt_id for unverifiable guard evaluation"
        );
        let unv: Vec<&Value> = attempt_frames
            .iter()
            .filter(|f| f["operation"] == "read" && f["stage"] == "unverifiable")
            .collect();
        assert_eq!(unv.len(), 1, "{n}: unverifiable guard recorded once");
        assert!(
            unv[0]["evaluations"].as_u64().unwrap_or(0) >= 1,
            "{n}: unverifiable missing evaluation count"
        );
        assert_eq!(
            unv[0]["first_error"].as_str(),
            Some("unverifiable"),
            "{n}: unverifiable first_error"
        );
        assert_eq!(
            unv[0]["decision"]["permitted"].as_str(),
            Some("Unknown"),
            "{n}: unverifiable decision.permitted"
        );
        assert_eq!(
            unv[0]["decision"]["committed"].as_str(),
            Some("Skipped"),
            "{n}: unverifiable decision.committed"
        );
        assert_eq!(
            unv[0]["decision"]["blocked"].as_str(),
            Some("Yes"),
            "{n}: unverifiable decision.blocked"
        );
        assert_eq!(
            unv[0]["decision"]["reason"].as_str(),
            Some("unverifiable"),
            "{n}: unverifiable decision.reason"
        );
        for x in ["visible", "page", "denied", "capacity"] {
            assert!(
                !attempt_frames.iter().any(|f| f["stage"] == x),
                "{n}: unverifiable recorded unevaluated stage {x}"
            );
        }
        drop(p);
        let e = e.reopen(true);
        let p = e.p();
        let go = e.observer();
        assert_eq!(
            p.read(&s, 0, 16).unwrap().bytes,
            &t_text.as_bytes()[..16],
            "{n}: read recovers after reopen"
        );
        // Auxiliary comparison: recover invokes nested receipt (two attempt_ids linked by parent).
        assert!(e.t().flush(), "{n}: flush before lookup_lost");
        let base2 = entries(&e.root).unwrap().len();
        probe::drop_next_lookup();
        assert_eq!(
            p.recover(KEY, &t_text, None).unwrap(),
            Recovery::Unknown,
            "{n}: recover lookup lost"
        );
        assert!(e.t().flush(), "{n}: flush lookup_lost frames");
        let all2 = entries(&e.root).unwrap();
        let rec_frames = &all2[base2..];
        let rec_ids: HashSet<&str> = rec_frames
            .iter()
            .filter_map(|f| f["attempt_id"].as_str())
            .collect();
        assert_eq!(
            rec_ids.len(),
            2,
            "{n}: recover outer + nested receipt attempt_id"
        );
        let outer: Vec<&Value> = rec_frames
            .iter()
            .filter(|f| f["operation"] == "recover")
            .collect();
        assert!(!outer.is_empty(), "{n}: missing outer recover frames");
        let outer_id = outer[0]["attempt_id"].as_str().expect("outer attempt_id");
        assert!(
            outer
                .iter()
                .all(|f| f["attempt_id"].as_str() == Some(outer_id) && f["parent"].is_null()),
            "{n}: outer recover frames must share root attempt_id"
        );
        let nested: Vec<&Value> = rec_frames
            .iter()
            .filter(|f| f["operation"] == "receipt")
            .collect();
        assert!(
            !nested.is_empty()
                && nested
                    .iter()
                    .all(|f| f["parent"].as_str() == Some(outer_id)),
            "{n}: nested receipt must link parent to outer recover"
        );
        let lost: Vec<&Value> = outer
            .iter()
            .copied()
            .filter(|f| f["stage"] == "lookup_lost")
            .collect();
        assert_eq!(lost.len(), 1, "{n}: lookup_lost recorded once");
        assert!(
            lost[0]["evaluations"].as_u64().unwrap_or(0) >= 1,
            "{n}: lookup_lost missing evaluation count"
        );
        assert_eq!(
            lost[0]["first_error"].as_str(),
            Some("unknown"),
            "{n}: lookup_lost first_error"
        );
        assert_eq!(
            lost[0]["decision"]["permitted"].as_str(),
            Some("Unknown"),
            "{n}: lookup_lost decision.permitted"
        );
        for x in ["committed", "absent", "reused", "reenter"] {
            assert!(
                !rec_frames.iter().any(|f| f["stage"] == x),
                "{n}: lookup_lost recorded unevaluated stage {x}"
            );
        }
        let before = e.status();
        let v = view(&e.store, &go, "recover", 32).unwrap();
        assert_eq!(
            v.count("lookup_lost"),
            1,
            "{n}: observer view missing lookup_lost"
        );
        for x in ["committed", "absent", "reused", "reenter"] {
            assert_eq!(
                v.count(x),
                0,
                "{n}: observer view recorded unevaluated stage {x}"
            );
        }
        assert_eq!(
            e.status(),
            before,
            "{n}: observation changed business state"
        );
        assert!(
            matches!(p.recover(KEY, &t_text, None).unwrap(), Recovery::Reused(_)),
            "{n}: recover reuses after repair"
        );
        assert_eq!(
            p.read(&s, 0, 16).unwrap().bytes,
            &t_text.as_bytes()[..16],
            "{n}: authorized read"
        );
        return;
    }
    let stale_cursor = if variant == "multiple_failures" {
        let (p0, next) = p.read_cursor(&s, 0, 256, None).unwrap();
        assert_eq!(p0.end, 254, "{n}: first page stops before multi-byte char");
        Some((p0.end, next.expect("continuation cursor before revocation")))
    } else {
        None
    };
    if matches!(variant, "false" | "multiple_failures") {
        e.g().set_read(&s, false).unwrap();
    }
    assert!(e.t().flush(), "{n}: flush setup");
    let base_frames = entries(&e.root).unwrap().len();
    let (filter, must, never): (&str, &[&str], &[&str]) = match variant {
        "true" => {
            p.read(&s, 0, 16).unwrap();
            ("read", &["visible", "page"], &["denied"])
        }
        "false" => {
            assert_eq!(p.read(&s, 0, 16).err(), Some(Error::Denied), "{n}");
            ("read", &["denied"], &["visible", "page"])
        }
        "short_circuit" => {
            assert_eq!(e.q().read(&s, 0, 16).err(), Some(Error::Denied), "{n}");
            ("read", &["denied"], &["visible", "page", "capacity"])
        }
        "not_applicable" => {
            let (page, next) = p.read_cursor(&s, 0, 256, None).unwrap();
            assert_eq!(
                (page.start, next.is_some()),
                (0, true),
                "{n}: first read without continuation"
            );
            ("", &["visible", "page"], &["denied", "capacity"])
        }
        "multiple_failures" => {
            let (pos, cur) = stale_cursor.as_ref().expect("stale cursor");
            assert_eq!(
                p.read_cursor(&s, *pos, 256, Some(cur.as_str())).err(),
                Some(Error::Denied),
                "{n}: revocation precedes stale/expired continuation"
            );
            ("read", &["denied"], &["visible", "page", "capacity"])
        }
        other => unreachable!("{other}"),
    };
    assert!(e.t().flush(), "{n}: flush guard frames");
    let all_frames = entries(&e.root).unwrap();
    let attempt_frames = &all_frames[base_frames..];
    let attempt_ids: HashSet<&str> = attempt_frames
        .iter()
        .filter_map(|f| f["attempt_id"].as_str())
        .collect();
    assert_eq!(
        attempt_ids.len(),
        1,
        "{n}: single attempt_id for guard evaluation"
    );
    for m in must {
        assert!(
            attempt_frames.iter().any(|f| f["stage"] == *m),
            "{n}: host frame missing evaluated stage {m}"
        );
    }
    for x in never {
        assert!(
            !attempt_frames.iter().any(|f| f["stage"] == *x),
            "{n}: host frame recorded unevaluated stage {x}"
        );
    }
    if must == ["denied"] {
        let denied_frames: Vec<&Value> = attempt_frames
            .iter()
            .filter(|f| f["stage"] == "denied")
            .collect();
        assert_eq!(
            denied_frames.len(),
            1,
            "{n}: guard re-evaluated for logging"
        );
        assert!(
            denied_frames[0]["evaluations"].as_u64().unwrap_or(0) >= 1,
            "{n}: missing evaluation count"
        );
        assert!(
            denied_frames[0]["first_error"].is_string(),
            "{n}: denied frame missing first_error"
        );
    }
    let before = e.status();
    let v = view(&e.store, &go, filter, 32).unwrap();
    if matches!(variant, "false" | "multiple_failures") {
        // Revoked source must not leak through observer projection before permission is restored.
        assert!(
            v.rows().is_empty(),
            "{n}: revoked source read leaked into observer view"
        );
        assert!(
            v.gap() && !v.ok() && v.coverage() == Some(CoverageState::Restricted),
            "{n}: restricted coverage not declared"
        );
    } else {
        for m in must {
            assert!(v.count(m) >= 1, "{n}: evaluated stage {m} missing");
        }
        for x in never {
            assert_eq!(v.count(x), 0, "{n}: unevaluated stage {x} recorded");
        }
        if must == ["denied"] {
            assert_eq!(v.count("denied"), 1, "{n}: guard re-evaluated in view");
        }
    }
    assert_eq!(
        e.status(),
        before,
        "{n}: observation changed business state"
    );
    // Repair the first fault, re-verify observer projection, check the next guard, then read after full repair.
    match variant {
        "false" => {
            e.g().set_read(&s, true).unwrap();
            let restored = view(&e.store, &go, "read", 32).unwrap();
            assert_eq!(
                restored.count("denied"),
                1,
                "{n}: restored view missing denied stage"
            );
            assert_eq!(
                restored.count("visible") + restored.count("page"),
                0,
                "{n}: restored view has unevaluated stage"
            );
            assert!(
                restored.ok() && !restored.gap(),
                "{n}: restored view certifies"
            );
        }
        "multiple_failures" => {
            e.g().set_read(&s, true).unwrap();
            let restored = view(&e.store, &go, "read", 32).unwrap();
            let denied_rows: Vec<_> = restored
                .rows()
                .into_iter()
                .filter(|r| r.stage == "denied")
                .collect();
            assert_eq!(
                denied_rows.len(),
                1,
                "{n}: restored view missing denied stage"
            );
            let denied_attempt = &denied_rows[0].attempt;
            assert!(
                !restored
                    .rows()
                    .into_iter()
                    .any(|r| &r.attempt == denied_attempt
                        && matches!(r.stage.as_str(), "visible" | "page" | "capacity")),
                "{n}: denied attempt recorded unevaluated stage in restored view"
            );
            assert!(
                restored.ok() && !restored.gap(),
                "{n}: restored view certifies"
            );
            let (pos, cur) = stale_cursor.as_ref().expect("stale cursor");
            assert_eq!(
                p.read_cursor(&s, *pos, 256, Some(cur.as_str())).err(),
                Some(Error::ResyncRequired),
                "{n}: after restoring read, stale-revision cursor fails with ResyncRequired"
            );
            let (p_fresh, next2) = p.read_cursor(&s, 0, 256, None).unwrap();
            let expired = p
                .limit_cursor(next2.as_deref().expect("fresh cursor"), Duration::ZERO)
                .unwrap();
            assert_eq!(
                p.read_cursor(&s, p_fresh.end, 256, Some(expired.as_str()))
                    .err(),
                Some(Error::ResyncRequired),
                "{n}: expired continuation cursor fails with ResyncRequired"
            );
            assert_eq!(p.read(&s, 254, 3).unwrap().bytes, "中".as_bytes(), "{n}");
        }
        _ => {}
    }
    assert_eq!(
        p.read(&s, 0, 16).unwrap().bytes,
        &t_text.as_bytes()[..16],
        "{n}: authorized read"
    );
}

cases! { guard:
    fx_07_guard_result_c09_decide_true_none_c_fixture_wp04("true");
    fx_07_guard_result_c09_decide_false_none_c_fixture_wp04("false");
    fx_07_guard_result_c09_decide_unknown_none_c_fixture_wp04("unknown");
    fx_07_guard_result_c09_decide_short_circuit_none_c_fixture_wp04("short_circuit");
    fx_07_guard_result_c09_decide_not_applicable_none_c_fixture_wp04("not_applicable");
    fx_07_guard_result_c09_decide_multiple_failures_none_c_fixture_wp04("multiple_failures");
}

/// Asserts which reconciliation branch the observer saw for `recover`.
fn recovered_as(n: &str, e: &Env, committed: bool) {
    let v = view(&e.store, &e.observer(), "recover", 32).unwrap();
    let (must, never) = if committed {
        (["committed", "reused"], ["absent", "reenter"])
    } else {
        (["absent", "reenter"], ["committed", "reused"])
    };
    for m in must {
        assert_eq!(v.count(m), 1, "{n}: {m} once");
    }
    for x in never {
        assert_eq!(v.count(x), 0, "{n}: {x} recorded");
    }
}

fn commit_boundary(n: &str, cut: &str) {
    let e = Env::fixture("c10");
    let s0 = e.status();
    let (e, saved, kill_meta) = match cut {
        "rollback" => {
            probe::fail_next("after_event");
            assert_eq!(
                e.p().append(KEY, TEXT, None).err(),
                Some(Error::Storage),
                "{n}"
            );
            assert!(e.t().flush(), "{n}");
            (e.reopen(true), None, None)
        }
        "after_receipt" => {
            let (e, w, meta) = e.killed(n, "after_receipt");
            (
                e,
                Some(serde_json::from_value::<Receipt>(w["receipt"].clone()).unwrap()),
                Some(meta),
            )
        }
        _ => {
            let site = match cut {
                "preflight" => "temp_mid_write",
                "precommit" => "before_commit",
                _ => "after_commit_before_receipt",
            };
            let (e, w, meta) = e.killed(n, site);
            assert_eq!(
                (w["site"].as_str(), w["key"].as_str()),
                (Some(site), Some(KEY)),
                "{n}: SIGKILL child witness did not prove site {site} (site={:?}, key={:?})",
                w["site"].as_str(),
                w["key"].as_str()
            );
            (e, None, Some(meta))
        }
    };
    let committed = matches!(cut, "before_receipt" | "after_receipt");
    if !committed {
        let frames = entries(&e.root).unwrap();
        assert!(
            !frames
                .iter()
                .any(|f| f["stage"] == "after_commit_before_receipt"),
            "{n}: detail manufactures a commit"
        );
    }
    let s1 = e.status();
    let (tx_delta, receipts_delta) = (s1.tx_head - s0.tx_head, s1.receipts - s0.receipts);
    assert_eq!(
        (tx_delta, receipts_delta),
        (committed as u64, committed as u64),
        "{n}: only commit publishes"
    );
    let p = e.p();
    let found = p.receipt(KEY).unwrap();
    let found_before_recover = found.is_some();
    assert_eq!(found_before_recover, committed, "{n}: original-key lookup");
    let saved_receipt_matched = saved.as_ref().map(|sv| found.as_ref() == Some(sv));
    if let Some(saved) = &saved {
        assert_eq!(found.as_ref(), Some(saved), "{n}: delivered receipt");
    }
    let r = match (committed, p.recover(KEY, TEXT, None).unwrap()) {
        (true, Recovery::Reused(r)) | (false, Recovery::Reentered(r)) => r,
        (_, other) => panic!("{n}: unexpected {other:?}"),
    };
    if let Some(f) = found {
        assert_eq!(r, f, "{n}: reuse the committed receipt");
    }
    let s2 = e.status();
    let final_receipts = s2.receipts - s0.receipts;
    assert_eq!(final_receipts, 1, "{n}: exactly one business result");
    assert_eq!(r.tx_seq, s0.tx_head + 1, "{n}: transaction order");
    assert_eq!(
        (
            r.domain_id.as_str(),
            r.restore_epoch,
            r.takeover_id.as_str()
        ),
        (
            s2.domain_id.as_str(),
            s2.restore_epoch,
            s2.takeover_id.as_str()
        ),
        "{n}: generation"
    );
    recovered_as(n, &e, committed);
    assert_eq!(p.append(KEY, TEXT, None).unwrap(), r, "{n}: replay reuses");
    assert_eq!(e.status(), s2, "{n}: replay changed state");
    if let Some(meta) = kill_meta {
        let mut post = json!({
            "committed": committed,
            "tx_delta": tx_delta,
            "receipts_delta": receipts_delta,
            "found_before_recover": found_before_recover,
            "recover": if committed { "Reused" } else { "Reentered" },
            "final_receipts": final_receipts,
            "replay_same": true,
        });
        if let Some(matched) = saved_receipt_matched {
            post["saved_receipt_matched"] = json!(matched);
        }
        emit_sanitized_witness(n, &e.creds, &e.root, &meta, KEY, post);
    }
}

cases! { commit_boundary:
    fx_08_commit_boundary_c10_append_original_key_preflight_c_fixture_wp04("preflight");
    fx_08_commit_boundary_c10_append_original_key_precommit_c_fixture_wp04("precommit");
    fx_08_commit_boundary_c10_append_original_key_before_receipt_c_fixture_wp04("before_receipt");
    fx_08_commit_boundary_c10_append_original_key_after_receipt_c_fixture_wp04("after_receipt");
    fx_08_commit_boundary_c10_append_original_key_rollback_c_fixture_wp04("rollback");
}

fn retry_chain(n: &str, variant: &str) {
    let e = Env::fixture("c11");
    let s0 = e.status();
    match variant {
        "first_error" | "retry" | "recovered" => {
            let p = e.p();
            probe::fail_next("db_write_failed");
            assert_eq!(
                p.append(KEY, TEXT, None).err(),
                Some(Error::Storage),
                "{n}: first write failure"
            );
            assert_eq!(
                p.append(KEY, TEXT, None).err(),
                Some(Error::Stopped),
                "{n}: writes continue after a failed write"
            );
            assert_eq!(
                e.store.authenticate(&e.creds.p).err(),
                Some(Error::Stopped),
                "{n}: new handle allowed while stopped"
            );
            drop(p);
            assert!(
                e.t().flush(),
                "{n}: trace remains flushable while store is stopped"
            );
            assert!(
                !e.t().status().impaired,
                "{n}: trace impaired by business write fault"
            );
            let frames = entries(&e.root).unwrap();
            let errs: Vec<&Value> = frames
                .iter()
                .filter(|f| f["operation"] == "append" && f["stage"] == "write_error")
                .collect();
            assert_eq!(errs.len(), 1, "{n}: first failure recorded once");
            assert_eq!(
                errs[0]["first_error"].as_str(),
                Some("storage"),
                "{n}: first_error classification"
            );
            assert!(
                frames
                    .iter()
                    .filter(|f| f["stage"] == "before_db_write")
                    .all(|f| f["first_error"].is_null()),
                "{n}: checkpoint carried first_error"
            );
            let e = e.reopen(true);
            assert_eq!(e.status(), s0, "{n}: failed write left business state");
            assert_eq!(
                e.p().receipt(KEY).unwrap(),
                None,
                "{n}: absence proven by lookup"
            );
            if variant == "first_error" {
                return;
            }
            assert!(
                matches!(
                    e.p().recover(KEY, TEXT, None).unwrap(),
                    Recovery::Reentered(_)
                ),
                "{n}"
            );
            recovered_as(n, &e, false);
            assert_eq!(
                e.status().receipts - s0.receipts,
                1,
                "{n}: one retry result"
            );
            if variant == "recovered" {
                e.p().append("c-next", TEXT, None).unwrap();
                assert_eq!(
                    e.status().receipts - s0.receipts,
                    2,
                    "{n}: new attempt after recovery"
                );
            }
        }
        "reuse" => {
            let (e, w, meta) = e.killed(n, "after_commit_before_receipt");
            assert_eq!(
                (w["site"].as_str(), w["key"].as_str()),
                (Some("after_commit_before_receipt"), Some(KEY)),
                "{n}: SIGKILL child witness did not prove site after_commit_before_receipt (site={:?}, key={:?})",
                w["site"].as_str(),
                w["key"].as_str()
            );
            assert!(
                matches!(e.p().recover(KEY, TEXT, None).unwrap(), Recovery::Reused(_)),
                "{n}"
            );
            recovered_as(n, &e, true);
            let final_receipts = e.status().receipts - s0.receipts;
            assert_eq!(final_receipts, 1, "{n}: reuse adds nothing");
            emit_sanitized_witness(
                n,
                &e.creds,
                &e.root,
                &meta,
                KEY,
                json!({
                    "recover": "Reused",
                    "final_receipts": final_receipts,
                }),
            );
        }
        "commit_unknown" => {
            let p = e.p();
            probe::fail_next("commit_failed");
            assert_eq!(
                p.append(KEY, TEXT, None).err(),
                Some(Error::Unknown),
                "{n}: uncertain commit"
            );
            assert_eq!(
                p.append(KEY, TEXT, None).err(),
                Some(Error::Unknown),
                "{n}: persistent uncertain hold refuses blind retry"
            );
            assert_eq!(
                e.store.authenticate(&e.creds.p).err(),
                Some(Error::Stopped),
                "{n}: new handle allowed while uncertain"
            );
            drop(p);
            assert!(
                e.t().flush(),
                "{n}: trace remains flushable while commit uncertain"
            );
            let frames = entries(&e.root).unwrap();
            let unk: Vec<&Value> = frames
                .iter()
                .filter(|f| f["operation"] == "append" && f["stage"] == "commit_unknown")
                .collect();
            assert_eq!(unk.len(), 1, "{n}: commit_unknown recorded once");
            assert_eq!(
                unk[0]["first_error"].as_str(),
                Some("unknown"),
                "{n}: commit_unknown first_error"
            );
            assert!(
                frames
                    .iter()
                    .filter(|f| f["stage"] == "before_commit_check")
                    .all(|f| f["first_error"].is_null()),
                "{n}: checkpoint carried first_error"
            );
            for x in ["transaction", "committed", "reused", "reenter"] {
                assert!(
                    !frames.iter().any(|f| f["stage"] == x),
                    "{n}: uncertain commit recorded unevaluated stage {x}"
                );
            }
            let e = e.reopen(true);
            assert_eq!(
                e.status(),
                s0,
                "{n}: rolled-back uncertain commit must leave business state clean"
            );
            let p = e.p();
            assert_eq!(
                p.receipt(KEY).unwrap(),
                None,
                "{n}: absence proven by original key after reopen"
            );
            let r = match p.recover(KEY, TEXT, None).unwrap() {
                Recovery::Reentered(r) => r,
                other => {
                    panic!("{n}: expected Reentered after commit_failed rollback, got {other:?}")
                }
            };
            recovered_as(n, &e, false);
            assert_eq!(
                e.status().receipts - s0.receipts,
                1,
                "{n}: one business result"
            );
            assert_eq!(
                p.recover(KEY, TEXT, None).unwrap(),
                Recovery::Reused(r),
                "{n}: reconnect by original key"
            );
        }
        other => unreachable!("{other}"),
    }
}

cases! { retry_chain:
    fx_09_retry_chain_c11_receipt_first_error_none_c_fixture_wp04("first_error");
    fx_09_retry_chain_c11_receipt_retry_none_c_fixture_wp04("retry");
    fx_09_retry_chain_c11_receipt_reuse_none_c_fixture_wp04("reuse");
    fx_09_retry_chain_c11_receipt_commit_unknown_none_c_fixture_wp04("commit_unknown");
    fx_09_retry_chain_c11_receipt_recovered_none_c_fixture_wp04("recovered");
}

// ------------------------------------------------------------ c12, c34 dependency closure

/// Records: reads of s (direct), reads of s2 which cites s (indirect/closure),
/// a read of a source from another domain (no provable dependency), and a
/// lookup of an unused key (truly independent). trial completes the attempt;
/// rollback fails it after its guards. Both records are always present and
/// each is judged on its own proof.
fn closure(n: &str, variant: &str, cut: &str) {
    let rollback = cut == "rollback";
    let e = Env::fixture("c12");
    if variant == "stale_revision" {
        // Condition-level coverage: WP04 sources are immutable
        // (CHECK content_revision = 1), so a stale persisted source cannot exist.
        let p = e.p();
        let owner = e.who(&e.creds.p);
        let s = p.append(KEY, TEXT, None).unwrap().source_id;
        let go = e.observer();
        let before = e.status();
        assert!(e.t().flush(), "{n}: flush setup");
        let base_frames = entries(&e.root).unwrap().len();
        if rollback {
            assert_eq!(
                p.read(&s, TEXT.len() + 1, 3).err(),
                Some(Error::Range),
                "{n}: domain::page range error (not a SQL rollback)"
            );
        } else {
            p.read(&s, 0, 16).unwrap();
        }
        assert!(e.t().flush(), "{n}: flush attempt frames");
        let all_frames = entries(&e.root).unwrap();
        let attempt_frames = &all_frames[base_frames..];
        if rollback {
            assert!(
                !attempt_frames.iter().any(|f| f["stage"] == "rollback"),
                "{n}: range error must not report a SQL rollback"
            );
        }
        let frame = attempt_frames
            .iter()
            .find(|f| f["operation"] == "read" && f["source"].is_string() && f["revision"].is_u64())
            .unwrap_or_else(|| panic!("{n}: missing real read frame with source and revision"));
        let frame_source = frame["source"].as_str().expect("frame source").to_owned();
        let frame_rev = frame["revision"].as_u64().expect("frame revision");
        assert_eq!(
            (frame_source.as_str(), frame_rev),
            (s.0.as_str(), 1),
            "{n}: real frame carries immutable source revision 1"
        );
        let mut deps = HashMap::new();
        deps.insert(frame_source.clone(), frame_rev);
        let mut stale_deps = HashMap::new();
        stale_deps.insert(frame_source.clone(), frame_rev + 1);
        assert!(
            e.store.trace_dependencies_match(&owner, &deps),
            "{n}: original source revision matches production guard"
        );
        assert!(
            !e.store.trace_dependencies_match(&owner, &stale_deps),
            "{n}: changed source revision rejected by production guard"
        );
        assert!(
            !e.store.trace_dependencies_match(&e.who(&e.creds.q), &deps),
            "{n}: non-owner principal rejected by production guard"
        );
        let raw_frame = serde_json::to_vec(frame).expect("serialize real fixture frame");
        assert!(
            matches!(e.t().decode_detail(&raw_frame), Ok(Some(_))),
            "{n}: real fixture frame decodes"
        );
        let mut stale_frame = frame.clone();
        stale_frame["revision"] = json!(frame_rev + 1);
        let stale_bytes = serde_json::to_vec(&stale_frame).expect("serialize stale frame copy");
        assert_eq!(
            e.t().decode_detail(&stale_bytes).err(),
            Some(Error::Invalid),
            "{n}: Trace::decode_detail rejects stale revision in memory copy"
        );
        let bad_entry = Entry {
            dependencies: vec![Span {
                source: s.clone(),
                rev: 2,
                start: 0,
                end: 8,
            }],
            ..Entry::main("stale dependency span")
        };
        assert_eq!(
            e.store
                .append_events(&e.creds.p, "c12-stale-span", &[bad_entry])
                .err(),
            Some(Error::Conflict),
            "{n}: invalid incoming Span.rev=2 rejected with Conflict at check_spans"
        );
        assert_eq!(
            e.status(),
            before,
            "{n}: rejected stale span changed business state"
        );
        p.receipt(UNUSED).unwrap();
        let v_read = view(&e.store, &go, "read", 16).unwrap();
        assert!(
            !v_read.rows().is_empty() && !v_read.gap() && v_read.ok(),
            "{n}: unmodified source read remains visible and certified"
        );
        assert_opaque(n, &v_read.pages, &[&s.0, KEY]);
        let v_rcpt = view(&e.store, &go, "receipt", 16).unwrap();
        assert!(
            !v_rcpt.rows().is_empty() && !v_rcpt.gap() && v_rcpt.ok(),
            "{n}: independent receipt remains visible and certified"
        );
        assert_eq!(
            p.read(&s, 0, 16).unwrap().bytes,
            &TEXT.as_bytes()[..16],
            "{n}: unmodified source remains readable"
        );
        assert_eq!(
            e.status(),
            before,
            "{n}: stale_revision condition checks changed business state"
        );
        return;
    }
    let foreign = Env::new("c12-foreign");
    let alien = foreign.p().append(KEY, TEXT, None).unwrap().source_id;
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    let s2 = e
        .store
        .append_events(&e.creds.p, "c-down", &[downstream(&s)])
        .unwrap()
        .source_id;
    let target = match variant {
        "independent" | "proven_independent" => None,
        "indirect" | "indirect_withdrawn" | "closure" => Some(&s2),
        "missing_proof" | "unproven" => Some(&alien),
        _ => Some(&s),
    };
    let outcome = match (target, rollback) {
        (None, false) => p.receipt(UNUSED).map(drop),
        (None, true) => p.receipt("").map(drop),
        (Some(src), false) => p.read(src, 0, 16).map(drop),
        (Some(src), true) => p.read(src, TEXT.len() + 1, 3).map(drop),
    };
    let expected = match (target, rollback) {
        (Some(t), _) if *t == alien => Err(Error::Denied),
        (None, true) => Err(Error::Invalid),
        (Some(_), true) => Err(Error::Range),
        _ => Ok(()),
    };
    assert_eq!(outcome, expected, "{n}: attempt outcome");
    let (filter, other) = if target.is_some() {
        ("read", "receipt")
    } else {
        ("receipt", "read")
    };
    match target {
        Some(_) => p.receipt(UNUSED).map(drop).unwrap(),
        None => p.read(&s, 0, 16).map(drop).unwrap(),
    }
    let go = e.observer();
    let pair = view(&e.store, &go, other, 16).unwrap();
    assert!(
        !pair.rows().is_empty() && !pair.gap(),
        "{n}: the other record is hidden"
    );
    match variant {
        "revoked" => e.g().set_read(&s, false).map(drop).unwrap(),
        "withdrawn" | "indirect_withdrawn" => withdraw(&e, &s),
        // Independence holds even when the unrelated source is revoked.
        "independent" | "proven_independent" => e.g().set_read(&s, false).map(drop).unwrap(),
        _ => {}
    }
    let before = e.status();
    let v = view(&e.store, &go, filter, 16).unwrap();
    if matches!(
        variant,
        "missing_proof" | "unproven" | "revoked" | "withdrawn" | "indirect_withdrawn"
    ) {
        assert!(
            v.rows().is_empty(),
            "{n}: detail without current proof disclosed"
        );
        assert!(
            v.gap() && !v.ok(),
            "{n}: missing evidence not indicated or certified"
        );
    } else {
        assert!(
            !v.rows().is_empty() && !v.gap() && v.ok(),
            "{n}: proven detail hidden"
        );
    }
    assert_eq!(
        e.status(),
        before,
        "{n}: observation changed business state"
    );
    match variant {
        "revoked" => {
            e.g().set_read(&s, true).unwrap();
            let v = view(&e.store, &go, filter, 16).unwrap();
            assert!(
                !v.rows().is_empty() && !v.gap() && v.ok(),
                "{n}: projection not reacquired after repair"
            );
        }
        "withdrawn" => {
            let fresh = p.append("c-new-basis", TEXT, None).unwrap().source_id;
            assert_ne!(fresh, s, "{n}: new basis is a new source");
            p.read(&fresh, 0, 16).unwrap();
            assert!(
                !view(&e.store, &go, filter, 16).unwrap().rows().is_empty(),
                "{n}: new basis not disclosed"
            );
            assert_eq!(
                p.read(&s, 0, 16).err(),
                Some(Error::Denied),
                "{n}: withdrawn source readable"
            );
        }
        _ => {}
    }
}

cases! { closure:
    fx_21_dependency_closure_c12_detail_direct_trial_c_fixture_wp04("direct", "trial");
    fx_21_dependency_closure_c12_detail_direct_rollback_c_fixture_wp04("direct", "rollback");
    fx_21_dependency_closure_c12_detail_indirect_trial_c_fixture_wp04("indirect", "trial");
    fx_21_dependency_closure_c12_detail_indirect_rollback_c_fixture_wp04("indirect", "rollback");
    fx_21_dependency_closure_c12_detail_independent_trial_c_fixture_wp04("independent", "trial");
    fx_21_dependency_closure_c12_detail_independent_rollback_c_fixture_wp04("independent", "rollback");
    fx_21_dependency_closure_c12_detail_missing_proof_trial_c_fixture_wp04("missing_proof", "trial");
    fx_21_dependency_closure_c12_detail_missing_proof_rollback_c_fixture_wp04("missing_proof", "rollback");
    fx_21_dependency_closure_c12_detail_stale_revision_trial_c_fixture_wp04("stale_revision", "trial");
    fx_21_dependency_closure_c12_detail_stale_revision_rollback_c_fixture_wp04("stale_revision", "rollback");
    fx_21_dependency_closure_c12_detail_revoked_trial_c_fixture_wp04("revoked", "trial");
    fx_21_dependency_closure_c12_detail_revoked_rollback_c_fixture_wp04("revoked", "rollback");
    fx_21_dependency_closure_c12_detail_withdrawn_trial_c_fixture_wp04("withdrawn", "trial");
    fx_21_dependency_closure_c12_detail_withdrawn_rollback_c_fixture_wp04("withdrawn", "rollback");
    fx_21_dependency_closure_c12_detail_indirect_withdrawn_trial_c_fixture_wp04("indirect_withdrawn", "trial");
    fx_21_dependency_closure_c12_detail_indirect_withdrawn_rollback_c_fixture_wp04("indirect_withdrawn", "rollback");
    fx_21_dependency_closure_c34_detail_unproven_trial_c_fixture_wp04("unproven", "trial");
    fx_21_dependency_closure_c34_detail_unproven_rollback_c_fixture_wp04("unproven", "rollback");
    fx_21_dependency_closure_c34_detail_closure_trial_c_fixture_wp04("closure", "trial");
    fx_21_dependency_closure_c34_detail_closure_rollback_c_fixture_wp04("closure", "rollback");
    fx_21_dependency_closure_c34_detail_proven_independent_trial_c_fixture_wp04("proven_independent", "trial");
    fx_21_dependency_closure_c34_detail_proven_independent_rollback_c_fixture_wp04("proven_independent", "rollback");
}

// ------------------------------------------------------------ c13 page integrity

fn integrity(n: &str, variant: &str) {
    let e = Env::fixture("c13");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    for _ in 0..4 {
        p.read(&s, 0, 16).unwrap();
    }
    p.receipt(UNUSED).unwrap();
    let go = e.observer();
    let before = e.status();
    let v = view(&e.store, &go, "", 2).unwrap();
    assert!(v.pages.len() > 2, "{n}: needs more than two pages");
    assert!(
        v.ok() && !v.gap() && unique(&v.ids()),
        "{n}: unrepaired real view"
    );
    let mut pages = v.pages.clone();
    let last = pages.len() - 1;
    let mid = (1..last)
        .find(|&i| !pages[i].rows.is_empty())
        .expect("non-empty middle page");
    match variant {
        "ordered" => {}
        "reordered" => pages.swap(0, mid),
        "empty" => {
            assert!(!verify_pages(&[]), "{n}: empty page set certified");
            pages[mid].rows.clear();
            let none = view(&e.store, &go, "withdraw", 2).unwrap();
            assert!(
                none.rows().is_empty() && none.ok(),
                "{n}: complete empty view"
            );
        }
        "duplicate" => {
            let again = e
                .store
                .evidence(&go, "", v.tokens[mid].as_deref(), 2)
                .unwrap();
            assert_eq!(
                again.page_digest, pages[mid].page_digest,
                "{n}: replay differs"
            );
            assert_eq!(
                again.rows.iter().map(|r| &r.id).collect::<Vec<_>>(),
                pages[mid].rows.iter().map(|r| &r.id).collect::<Vec<_>>(),
                "{n}"
            );
            pages.insert(mid + 1, again);
        }
        "missing" => drop(pages.remove(mid)),
        "corrupt" => pages[mid].rows[0].stage.push('x'),
        "wrong_filter" => pages[mid] = view(&e.store, &go, "read", 2).unwrap().pages[0].clone(),
        "stalled" => pages[mid].next = v.tokens[mid].clone(),
        "bad_set" => pages[last].set_digest = tamper(&pages[last].set_digest),
        "premature_end" => {
            pages.truncate(mid + 1);
            pages[mid].next = None;
            pages[mid].done = true;
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(
        verify_pages(&pages),
        variant == "ordered",
        "{n}: certification"
    );
    let fresh = view(&e.store, &go, "", 2).unwrap();
    assert!(
        fresh.ok() && fresh.rows().len() == v.rows().len(),
        "{n}: reacquired full view"
    );
    assert_eq!(
        e.status(),
        before,
        "{n}: observation changed business state"
    );
}

cases! { integrity:
    fx_11_page_integrity_c13_evidence_list_ordered_none_c_fixture_wp04("ordered");
    fx_11_page_integrity_c13_evidence_list_reordered_none_c_fixture_wp04("reordered");
    fx_11_page_integrity_c13_evidence_list_empty_none_c_fixture_wp04("empty");
    fx_11_page_integrity_c13_evidence_list_duplicate_none_c_fixture_wp04("duplicate");
    fx_11_page_integrity_c13_evidence_list_missing_none_c_fixture_wp04("missing");
    fx_11_page_integrity_c13_evidence_list_corrupt_none_c_fixture_wp04("corrupt");
    fx_11_page_integrity_c13_evidence_list_wrong_filter_none_c_fixture_wp04("wrong_filter");
    fx_11_page_integrity_c13_evidence_list_stalled_none_c_fixture_wp04("stalled");
    fx_11_page_integrity_c13_evidence_list_bad_set_none_c_fixture_wp04("bad_set");
    fx_11_page_integrity_c13_evidence_list_premature_end_none_c_fixture_wp04("premature_end");
}

// ------------------------------------------------------------ c14, c35 reconnect and mapping

fn reconnect(n: &str, variant: &str) {
    let e = Env::fixture("c14");
    if variant == "unsealed" {
        let (e, w, meta) = e.killed(n, "unsealed");
        let token = w["token"]
            .as_str()
            .expect("child view had a next page")
            .to_owned();
        let boot = w["boot"].as_str().unwrap();
        assert_ne!(e.t().boot(), boot, "{n}: restart keeps the boot");
        assert!(
            catalog(&e.root)
                .unwrap()
                .iter()
                .any(|s| s.boot == boot && !s.sealed),
            "{n}: killed boot left no unsealed tail"
        );
        let go = e.observer();
        assert!(
            e.store.evidence(&go, "read", Some(&token), 1).is_err(),
            "{n}: view resumed across a missing seal"
        );
        let fresh = view(&e.store, &go, "read", 1).unwrap();
        assert!(
            fresh.gap() && !fresh.ok(),
            "{n}: unprovable prior tail not declared"
        );
        emit_sanitized_witness(
            n,
            &e.creds,
            &e.root,
            &meta,
            KEY,
            json!({
                "boot_changed": true,
                "unsealed_tail": true,
                "old_token_rejected": true,
                "fresh_gap": true,
                "fresh_ok": false,
            }),
        );
        return;
    }
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    for _ in 0..3 {
        p.read(&s, 0, 16).unwrap();
    }
    let mut go = e.observer();
    let first = e.store.evidence(&go, "read", None, 1).unwrap();
    let token = first.next.clone().expect("more than one page");
    if matches!(variant, "restore" | "takeover") {
        // Isolated input substitution via Store::evidence_bound (not an actual restore/takeover).
        let before = e.status();
        let base_id = crate::types::Identity {
            domain_id: before.domain_id.clone(),
            restore_epoch: before.restore_epoch,
            takeover_id: before.takeover_id.clone(),
        };
        let valid_next = e
            .store
            .evidence_bound(&base_id, &go, "read", Some(&token), 1)
            .expect("valid identity binding resumes");
        let valid_replay = e
            .store
            .evidence(&go, "read", Some(&token), 1)
            .expect("evidence delegates with matching binding");
        assert_eq!(
            valid_next.view, first.view,
            "{n}: valid binding stays on same view"
        );
        assert_eq!(
            valid_next.rows.iter().map(|r| &r.id).collect::<Vec<_>>(),
            valid_replay.rows.iter().map(|r| &r.id).collect::<Vec<_>>(),
            "{n}: valid binding preserves opaque IDs"
        );
        let mut claimed = base_id.clone();
        if variant == "restore" {
            claimed.restore_epoch = base_id.restore_epoch.checked_add(1).unwrap();
        } else {
            let other = Env::new("c14-takeover-other");
            let other_id = other.status().takeover_id;
            assert_ne!(
                other_id, base_id.takeover_id,
                "{n}: distinct isolated takeover_id required"
            );
            claimed.takeover_id = other_id;
        }
        assert!(
            matches!(
                e.store
                    .evidence_bound(&claimed, &go, "read", Some(&token), 1),
                Err(Error::ResyncRequired)
            ),
            "{n}: mismatched {variant} binding must return ResyncRequired"
        );
        assert_eq!(
            e.status(),
            before,
            "{n}: binding mismatch changed business state"
        );
        let fresh = view(&e.store, &go, "read", 1).unwrap();
        assert!(
            fresh.ok() && !fresh.gap() && !fresh.rows().is_empty(),
            "{n}: fresh authorized projection after {variant} mismatch"
        );
        assert!(
            fresh.pages.iter().all(|pg| pg.view != first.view),
            "{n}: fresh projection must not splice old view"
        );
        let old_ids: Vec<String> = first.rows.iter().map(|r| r.id.clone()).collect();
        assert!(
            disjoint(&old_ids, &fresh.ids()),
            "{n}: fresh projection must issue new opaque IDs"
        );
        return;
    }
    if variant == "mapping_lost" {
        let before = e.status();
        let first_ids: Vec<String> = first.rows.iter().map(|r| r.id.clone()).collect();
        let other_first = e.store.evidence(&go, "read", None, 1).unwrap();
        let other_token = other_first
            .next
            .clone()
            .expect("unaffected view has a next page");
        assert_ne!(
            other_first.view, first.view,
            "{n}: unaffected view must be distinct"
        );
        assert!(
            e.t().clear_mapping(&first.view),
            "{n}: first mapping eviction must succeed"
        );
        assert!(
            !e.t().clear_mapping(&first.view),
            "{n}: second mapping eviction must return false"
        );
        assert!(
            matches!(
                e.store.evidence(&go, "read", Some(&token), 1),
                Err(Error::ResyncRequired)
            ),
            "{n}: evicted mapping must reject continuation with ResyncRequired"
        );
        let other_next = e
            .store
            .evidence(&go, "read", Some(&other_token), 1)
            .expect("unaffected view still resumes");
        assert!(
            verify_pages(&follow(
                &e.store,
                &go,
                "read",
                vec![other_first, other_next],
                1
            )),
            "{n}: unaffected view completes cleanly"
        );
        let fresh = view(&e.store, &go, "read", 1).unwrap();
        assert!(
            fresh.ok() && !fresh.gap() && !fresh.rows().is_empty(),
            "{n}: fresh authorized projection after mapping_lost"
        );
        assert!(
            fresh.pages.iter().all(|pg| pg.view != first.view),
            "{n}: fresh projection must not splice old view"
        );
        assert!(
            disjoint(&first_ids, &fresh.ids()),
            "{n}: fresh projection must issue new opaque IDs"
        );
        assert_eq!(
            e.status(),
            before,
            "{n}: mapping_lost checks changed business state"
        );
        return;
    }
    // Disconnect, change exactly one binding, reconnect with the same token.
    let resumed = match variant {
        "valid" => e.store.evidence(&go, "read", Some(&token), 1),
        "domain" => {
            let e2 = Env::fixture("c14-other");
            let g2 = e2.observer();
            assert!(
                e2.store.evidence(&g2, "read", Some(&token), 1).is_err(),
                "{n}: token accepted by another domain"
            );
            e.store.evidence(&g2, "read", Some(&token), 1)
        }
        "principal" => e
            .store
            .evidence(&e.grant(&e.creds.q, OBS, 1), "read", Some(&token), 1),
        "grant" => {
            e.t().retract(&go);
            go = e.observer();
            e.store.evidence(&go, "read", Some(&token), 1)
        }
        "visibility" => {
            e.g().set_read(&s, false).unwrap();
            e.store.evidence(&go, "read", Some(&token), 1)
        }
        "filter" => e.store.evidence(&go, "receipt", Some(&token), 1),
        "boot_tail" => {
            assert!(
                e.t().flush() && e.t().rotate() && e.t().flush(),
                "{n}: rotate"
            );
            let sealed = catalog(&e.root)
                .unwrap()
                .into_iter()
                .find(|seg| seg.sealed)
                .expect("sealed segment after rotate");
            let mut raw = std::fs::read(&sealed.path).expect("read sealed segment");
            *raw.last_mut().expect("non-empty sealed segment") ^= 0x01;
            std::fs::write(&sealed.path, &raw).expect("corrupt sealed tail");
            e.store.evidence(&go, "read", Some(&token), 1)
        }
        "position" => e.store.evidence(&go, "read", Some(&tamper(&token)), 1),
        "view_lost" => {
            e.t().clear_views();
            e.store.evidence(&go, "read", Some(&token), 1)
        }
        "continuity_unknown" => {
            impair(e.t());
            p.receipt(UNUSED).unwrap();
            assert!(!e.t().flush(), "{n}: impaired writer reports healthy");
            e.store.evidence(&go, "read", Some(&token), 1)
        }
        other => unreachable!("{other}"),
    };
    if variant == "valid" {
        let pages = follow(&e.store, &go, "read", vec![first, resumed.unwrap()], 1);
        assert!(verify_pages(&pages), "{n}: resumed view certifies");
        return;
    }
    assert!(
        resumed.is_err(),
        "{n}: old view resumed after its binding changed"
    );
    let fresh = view(&e.store, &go, "read", 1).unwrap();
    match variant {
        "visibility" => assert!(
            fresh.rows().is_empty() && fresh.coverage() == Some(CoverageState::Restricted),
            "{n}: revoked rows in the new snapshot"
        ),
        "boot_tail" => assert!(
            fresh.gap()
                && !fresh.ok()
                && fresh.rows().is_empty()
                && fresh.coverage() == Some(CoverageState::Lost),
            "{n}: corrupted tail not declared lost"
        ),
        "continuity_unknown" => {
            assert!(
                fresh.gap() && !fresh.ok(),
                "{n}: irrecoverable range not identified"
            );
            heal(e.t());
        }
        _ => assert!(
            fresh.ok() && !fresh.rows().is_empty(),
            "{n}: authorized snapshot not reacquired"
        ),
    }
}

cases! { reconnect:
    fx_12_reconnect_epoch_c14_reconnect_valid_none_c_fixture_wp04("valid");
    fx_12_reconnect_epoch_c14_reconnect_domain_none_c_fixture_wp04("domain");
    fx_12_reconnect_epoch_c14_reconnect_principal_none_c_fixture_wp04("principal");
    fx_12_reconnect_epoch_c14_reconnect_grant_none_c_fixture_wp04("grant");
    fx_12_reconnect_epoch_c14_reconnect_visibility_none_c_fixture_wp04("visibility");
    fx_12_reconnect_epoch_c14_reconnect_filter_none_c_fixture_wp04("filter");
    fx_12_reconnect_epoch_c14_reconnect_boot_tail_none_c_fixture_wp04("boot_tail");
    fx_12_reconnect_epoch_c14_reconnect_position_none_c_fixture_wp04("position");
    fx_12_reconnect_epoch_c14_reconnect_view_lost_none_c_fixture_wp04("view_lost");
    fx_12_reconnect_epoch_c14_reconnect_unsealed_none_c_fixture_wp04("unsealed");
    fx_12_reconnect_epoch_c14_reconnect_continuity_unknown_none_c_fixture_wp04("continuity_unknown");
    fx_12_reconnect_epoch_c14_reconnect_restore_none_c_fixture_wp04("restore");
    fx_12_reconnect_epoch_c14_reconnect_takeover_none_c_fixture_wp04("takeover");
    fx_12_reconnect_epoch_c14_reconnect_mapping_lost_none_c_fixture_wp04("mapping_lost");
}

#[test]
fn fx_12_reconnect_epoch_c14_reconnect_half_frame_f117_c_fixture_wp04() {
    let n = "fx_12_reconnect_epoch_c14_reconnect_half_frame_f117_c_fixture_wp04";
    gate(n);
    struct CutGuard<'a> {
        trace: &'a Trace,
        release: Option<mpsc::Sender<()>>,
        released: Arc<AtomicBool>,
    }
    impl CutGuard<'_> {
        fn release(&mut self) -> bool {
            self.released.store(true, Ordering::SeqCst);
            self.release.take().is_some_and(|tx| tx.send(()).is_ok())
        }
    }
    impl Drop for CutGuard<'_> {
        fn drop(&mut self) {
            let _ = self.release.take();
            self.trace.cut(None);
        }
    }

    let e = Env::fixture("f117");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    for _ in 0..3 {
        p.read(&s, 0, 16).unwrap();
    }
    assert!(e.t().flush(), "{n}: flush setup before freezing cursor");
    let go = e.observer();
    let first = e.store.evidence(&go, "read", None, 1).unwrap();
    let token = first.next.clone().expect("frozen cursor has a next page");
    let frozen_view = first.view.clone();
    let frozen_set_digest = first.set_digest.clone();
    let written_before = e.t().status().written;

    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let (outcome_tx, outcome_rx) = mpsc::channel::<Result<(), &'static str>>();
    let released = Arc::new(AtomicBool::new(false));
    let released_cb = Arc::clone(&released);
    let entered_tx = Mutex::new(Some(entered_tx));
    let release_rx = Mutex::new(Some(release_rx));
    let outcome_tx = Mutex::new(Some(outcome_tx));
    e.t().cut(Some(Arc::new(move |stage: &'static str| {
        if stage == "half_frame"
            && let Some(rx) = release_rx.lock().unwrap().take()
        {
            if let Some(tx) = entered_tx.lock().unwrap().take() {
                let _ = tx.send(());
            }
            let outcome = match rx.recv_timeout(Duration::from_secs(10)) {
                Ok(()) => {
                    if released_cb.load(Ordering::SeqCst) {
                        Ok(())
                    } else {
                        Err("released_flag_unset")
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => Err("timeout"),
                Err(mpsc::RecvTimeoutError::Disconnected) => Err("disconnected"),
            };
            if let Some(tx) = outcome_tx.lock().unwrap().take() {
                let _ = tx.send(outcome);
            }
        }
    })));
    let mut guard = CutGuard {
        trace: e.t(),
        release: Some(release_tx),
        released: Arc::clone(&released),
    };

    // Trigger a later legitimate read; writer parks mid-frame without calling flush().
    p.read(&s, 0, 16).unwrap();
    entered_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("writer parked at half_frame cut");
    let parked = e.t().status();
    assert!(
        parked.queued > 0 || parked.written == written_before,
        "{n}: later write must remain incomplete while parked at half_frame"
    );

    // While later bytes are incomplete, resume the already-frozen cursor.
    let resumed = e
        .store
        .evidence(&go, "read", Some(&token), 1)
        .expect("frozen cursor resumes while later half_frame is parked");
    let frozen_pages = follow(&e.store, &go, "read", vec![first, resumed], 1);
    assert!(
        verify_pages(&frozen_pages),
        "{n}: frozen prefix and complete set must certify"
    );
    assert!(
        frozen_pages
            .iter()
            .all(|pg| pg.view == frozen_view && pg.set_digest == frozen_set_digest),
        "{n}: frozen replay must stay on original view and set digest"
    );
    assert_opaque(n, &frozen_pages, &[&s.0, KEY]);
    let frozen_count: usize = frozen_pages.iter().map(|pg| pg.rows.len()).sum();

    // Confirm the writer is still parked (no timeout/early exit) before releasing.
    assert!(
        !released.load(Ordering::SeqCst),
        "{n}: writer released before verification finished"
    );
    assert!(
        matches!(outcome_rx.try_recv(), Err(mpsc::TryRecvError::Empty)),
        "{n}: half_frame cut exited or timed out before explicit release"
    );
    let parked_after = e.t().status();
    assert!(
        parked_after.queued > 0 || parked_after.written == written_before,
        "{n}: later write completed before explicit release"
    );

    // Release the writer explicitly, require Ok(()) cut outcome, then flush.
    assert!(guard.release(), "{n}: explicit release signal failed");
    drop(guard);
    let cut_outcome = outcome_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("half_frame cut completion notification after explicit release");
    assert_eq!(
        cut_outcome,
        Ok(()),
        "{n}: half_frame cut must exit via explicit release, not timeout/disconnect"
    );
    assert!(e.t().flush(), "{n}: flush after releasing half_frame cut");
    assert!(
        e.t().status().written > written_before,
        "{n}: later legitimate read must complete after release"
    );
    let frozen_replay = e
        .store
        .evidence(&go, "read", Some(&token), 1)
        .expect("frozen cursor still replays its original set after flush");
    assert_eq!(
        frozen_replay.view, frozen_view,
        "{n}: replay stays on frozen view"
    );
    assert_eq!(
        frozen_replay.set_digest, frozen_set_digest,
        "{n}: replay keeps frozen set digest"
    );

    let fresh = view(&e.store, &go, "read", 1).unwrap();
    assert!(
        fresh.ok() && !fresh.gap(),
        "{n}: fresh projection certifies after flush"
    );
    assert!(
        fresh.pages.iter().all(|pg| pg.view != frozen_view),
        "{n}: later work must appear in a distinct fresh projection"
    );
    assert!(
        fresh.rows().len() > frozen_count,
        "{n}: fresh projection must include later read work"
    );

    // Damaged pinned prefix / sealed footer negative must fail closed.
    let pinned = e.store.evidence(&go, "read", None, 1).unwrap();
    let pinned_token = pinned.next.clone().expect("pinned cursor has a next page");
    assert!(
        e.t().flush() && e.t().rotate() && e.t().flush(),
        "{n}: rotate to seal segment"
    );
    let sealed = catalog(&e.root)
        .unwrap()
        .into_iter()
        .find(|seg| seg.sealed)
        .expect("sealed segment after rotate");
    let mut raw = std::fs::read(&sealed.path).expect("read sealed segment");
    *raw.last_mut().expect("non-empty sealed segment") ^= 0x01;
    std::fs::write(&sealed.path, &raw).expect("corrupt sealed footer");
    assert!(
        matches!(
            e.store.evidence(&go, "read", Some(&pinned_token), 1),
            Err(Error::ResyncRequired)
        ),
        "{n}: damaged sealed footer must fail closed with ResyncRequired"
    );
    let lost = view(&e.store, &go, "read", 1).unwrap();
    assert!(
        lost.gap()
            && !lost.ok()
            && lost.rows().is_empty()
            && lost.coverage() == Some(CoverageState::Lost),
        "{n}: damaged sealed footer must report Lost with empty rows"
    );

    // Independent evidence, parent authority and business progress remain intact.
    assert_eq!(
        p.read(&s, 0, 16).unwrap().bytes,
        &TEXT.as_bytes()[..16],
        "{n}: read still works"
    );
    assert!(
        p.receipt(KEY).unwrap().is_some(),
        "{n}: original receipt still accessible"
    );
    let after = p.append("f117-after", TEXT, None).unwrap();
    assert_eq!(
        p.receipt("f117-after").unwrap(),
        Some(after),
        "{n}: business progress continues"
    );
}

fn mapping(n: &str, variant: &str) {
    let e = Env::fixture("c35");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    for _ in 0..3 {
        p.read(&s, 0, 16).unwrap();
    }
    p.receipt(UNUSED).unwrap();
    drop(p);
    let go = e.observer();
    let a = view(&e.store, &go, "", 2).unwrap();
    let ids = a.ids();
    assert!(
        a.pages.len() > 1 && unique(&ids) && ids.iter().all(|i| !i.is_empty()),
        "{n}: one id per member"
    );
    match variant {
        "repeat" => {
            for (i, token) in a.tokens.iter().enumerate().skip(1) {
                let again = e.store.evidence(&go, "", token.as_deref(), 2).unwrap();
                let got: Vec<&String> = again.rows.iter().map(|r| &r.id).collect();
                let want: Vec<&String> = a.pages[i].rows.iter().map(|r| &r.id).collect();
                assert_eq!(got, want, "{n}: mapping unstable on replay");
            }
        }
        "new_sequence" => {}
        "new_view" => {
            let b = view(&e.store, &go, "", 2).unwrap();
            assert_eq!(b.rows().len(), a.rows().len(), "{n}");
            assert!(disjoint(&ids, &b.ids()), "{n}: mapping reused across views");
        }
        "new_boot" => {
            let e = e.reopen(true);
            let b = view(&e.store, &e.observer(), "", 2).unwrap();
            assert!(disjoint(&ids, &b.ids()), "{n}: mapping reused across boots");
        }
        "restricted" => {
            let reads = view(&e.store, &go, "read", 2).unwrap();
            assert!(!reads.rows().is_empty(), "{n}");
            e.g().set_read(&s, false).unwrap();
            let b = view(&e.store, &go, "read", 2).unwrap();
            assert!(
                b.rows().is_empty(),
                "{n}: id allocated to a restricted member"
            );
            assert!(
                disjoint(&ids, &view(&e.store, &go, "", 2).unwrap().ids()),
                "{n}"
            );
        }
        other => unreachable!("{other}"),
    }
}

cases! { mapping:
    fx_12_reconnect_epoch_c35_map_repeat_none_c_fixture_wp04("repeat");
    fx_12_reconnect_epoch_c35_map_new_boot_none_c_fixture_wp04("new_boot");
    fx_12_reconnect_epoch_c35_map_new_sequence_none_c_fixture_wp04("new_sequence");
    fx_12_reconnect_epoch_c35_map_new_view_none_c_fixture_wp04("new_view");
    fx_12_reconnect_epoch_c35_map_restricted_none_c_fixture_wp04("restricted");
}

// ------------------------------------------------------------ c15 revoked view

/// WP04 exposes a single `Store::evidence` entry for paging, reconnect, export,
/// and cache replay: `page` uses the next unfetched token; `reconnect` refetches
/// page 1 after two pages; `export` uses the final token after full delivery;
/// `cache` replays page 1 after full delivery.
fn revoked_view(n: &str, cond: &str, cut: &str) {
    let e = Env::fixture("c15");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    let s2 = e
        .store
        .append_events(&e.creds.p, "c-down", &[downstream(&s)])
        .unwrap()
        .source_id;
    let target = if cond == "indirect_withdrawn" {
        &s2
    } else {
        &s
    };
    for _ in 0..3 {
        p.read(target, 0, 16).unwrap();
    }
    p.receipt(UNUSED).unwrap();
    let go = e.observer();
    let p0 = e.store.evidence(&go, "read", None, 1).unwrap();
    let p1 = e
        .store
        .evidence(&go, "read", p0.next.as_deref(), 1)
        .unwrap();
    let full = view(&e.store, &go, "read", 1).unwrap();
    assert!(full.pages.len() >= 3, "{n}: needs three pages");
    let (token, reused) = match cut {
        "page" => (p1.next.clone().expect("third page"), None),
        "reconnect" => (p0.next.clone().unwrap(), Some(p1.page_digest.clone())),
        "export" => (
            full.tokens.last().unwrap().clone().unwrap(),
            Some(full.pages.last().unwrap().page_digest.clone()),
        ),
        _ => (
            full.tokens[1].clone().unwrap(),
            Some(full.pages[1].page_digest.clone()),
        ),
    };
    match cond {
        "allowed" => {}
        "revoked" => e.g().set_read(&s, false).map(drop).unwrap(),
        "withdrawn" | "indirect_withdrawn" => withdraw(&e, &s),
        "stale_token" => e.t().clear_views(),
        other => unreachable!("{other}"),
    }
    let before = e.status();
    let again = e.store.evidence(&go, "read", Some(&token), 1);
    if cond == "allowed" {
        let page =
            again.unwrap_or_else(|err| panic!("{n}: authorized continuation refused: {err:?}"));
        assert_eq!(
            page.coverage,
            CoverageState::Complete,
            "{n}: allowed page coverage"
        );
        match reused {
            Some(d) => assert_eq!(page.page_digest, d, "{n}: replayed page differs"),
            None => assert!(
                verify_pages(&follow(&e.store, &go, "read", vec![p0, p1, page], 1)),
                "{n}: chain"
            ),
        }
    } else {
        assert!(again.is_err(), "{n}: restricted view continued");
        let fresh = view(&e.store, &go, "read", 1).unwrap();
        if cond == "stale_token" {
            assert!(
                !fresh.rows().is_empty()
                    && fresh.ok()
                    && fresh.coverage() == Some(CoverageState::Complete),
                "{n}: fresh view after stale token"
            );
        } else {
            assert!(
                fresh.rows().is_empty() && fresh.gap() && !fresh.ok(),
                "{n}: id allocated to a restricted member"
            );
            assert_eq!(
                fresh.coverage(),
                Some(CoverageState::Restricted),
                "{n}: restricted coverage"
            );
        }
        assert_opaque(n, &fresh.pages, &[&s.0, &s2.0, KEY]);
    }
    let unrelated = view(&e.store, &go, "receipt", 4).unwrap();
    assert!(
        !unrelated.rows().is_empty() && unrelated.ok(),
        "{n}: unrelated authorized rows"
    );
    assert_opaque(n, &unrelated.pages, &[&s.0, &s2.0, KEY]);
    assert_eq!(
        e.status(),
        before,
        "{n}: observation changed business state"
    );
}

cases! { revoked_view:
    fx_15_revoked_view_c15_project_allowed_page_c_fixture_wp04("allowed", "page");
    fx_15_revoked_view_c15_project_allowed_reconnect_c_fixture_wp04("allowed", "reconnect");
    fx_15_revoked_view_c15_project_allowed_export_c_fixture_wp04("allowed", "export");
    fx_15_revoked_view_c15_project_allowed_cache_c_fixture_wp04("allowed", "cache");
    fx_15_revoked_view_c15_project_revoked_page_c_fixture_wp04("revoked", "page");
    fx_15_revoked_view_c15_project_revoked_reconnect_c_fixture_wp04("revoked", "reconnect");
    fx_15_revoked_view_c15_project_revoked_export_c_fixture_wp04("revoked", "export");
    fx_15_revoked_view_c15_project_revoked_cache_c_fixture_wp04("revoked", "cache");
    fx_15_revoked_view_c15_project_withdrawn_page_c_fixture_wp04("withdrawn", "page");
    fx_15_revoked_view_c15_project_withdrawn_reconnect_c_fixture_wp04("withdrawn", "reconnect");
    fx_15_revoked_view_c15_project_withdrawn_export_c_fixture_wp04("withdrawn", "export");
    fx_15_revoked_view_c15_project_withdrawn_cache_c_fixture_wp04("withdrawn", "cache");
    fx_15_revoked_view_c15_project_indirect_withdrawn_page_c_fixture_wp04("indirect_withdrawn", "page");
    fx_15_revoked_view_c15_project_indirect_withdrawn_reconnect_c_fixture_wp04("indirect_withdrawn", "reconnect");
    fx_15_revoked_view_c15_project_indirect_withdrawn_export_c_fixture_wp04("indirect_withdrawn", "export");
    fx_15_revoked_view_c15_project_indirect_withdrawn_cache_c_fixture_wp04("indirect_withdrawn", "cache");
    fx_15_revoked_view_c15_project_stale_token_page_c_fixture_wp04("stale_token", "page");
    fx_15_revoked_view_c15_project_stale_token_reconnect_c_fixture_wp04("stale_token", "reconnect");
    fx_15_revoked_view_c15_project_stale_token_export_c_fixture_wp04("stale_token", "export");
    fx_15_revoked_view_c15_project_stale_token_cache_c_fixture_wp04("stale_token", "cache");
}

// ------------------------------------------------------------ c16, c17 completeness

/// The target is a replay of KEY: zero has none, one has exactly one.
struct ClearProbe;

impl Drop for ClearProbe {
    fn drop(&mut self) {
        probe::observe(|_| {});
    }
}

fn completeness(n: &str, variant: &str) {
    let replays = |e: &Env, g: &Grant| {
        let v = view(&e.store, g, "append", 64).unwrap();
        let c = v.count("replay");
        (v, c)
    };
    if variant == "cutoff_race" {
        let Env {
            store,
            creds,
            root: _,
            _ws,
        } = Env::fixture("c16");
        let store = Rc::new(store);
        let p = store.authenticate(&creds.p).unwrap();
        let s = p.append(KEY, TEXT, None).unwrap().source_id;
        p.read(&s, 0, 16).unwrap();
        let go = store
            .trace()
            .grant(
                &p.binding().unwrap().principal,
                OBS,
                "main",
                Capability::Observe,
            )
            .unwrap();
        drop(p);
        assert!(store.trace().flush(), "{n}: flush setup");
        let s0 = store.status().unwrap();
        let fired = Rc::new(Cell::new(false));
        let fired_cb = Rc::clone(&fired);
        let store_cb = Rc::clone(&store);
        let cred_cb = creds.p.clone();
        let _clear = ClearProbe;
        probe::observe(move |site| {
            if site == "evidence_cutoff" && !fired_cb.replace(true) {
                let p_cb = store_cb.authenticate(&cred_cb).unwrap();
                p_cb.append("c16-race", TEXT, None).unwrap();
            }
        });
        // Filter "read" keeps only complete read attempts while the raced append's tx_seq > upper.tx_head
        // drops cutoff to false -> exact CoverageState::Delayed.
        let raced = view(&store, &go, "read", 64).unwrap();
        drop(_clear);
        assert!(fired.get(), "{n}: evidence_cutoff probe never fired");
        let s1 = store.status().unwrap();
        assert_eq!(
            (
                s1.tx_head - s0.tx_head,
                s1.event_head - s0.event_head,
                s1.receipts - s0.receipts
            ),
            (1, 1, 1),
            "{n}: raced append must commit once"
        );
        let p = store.authenticate(&creds.p).unwrap();
        assert!(
            p.receipt(KEY).unwrap().is_some(),
            "{n}: original key receipt intact"
        );
        assert!(
            p.receipt("c16-race").unwrap().is_some(),
            "{n}: raced key receipt intact"
        );
        assert!(
            raced.gap() && !raced.ok() && raced.coverage() == Some(CoverageState::Delayed),
            "{n}: cutoff race must declare Delayed gap, got coverage={:?} gap={} ok={}",
            raced.coverage(),
            raced.gap(),
            raced.ok()
        );
        let cov_raced = Coverage {
            cutoff: false,
            ..Coverage::default()
        };
        assert_eq!(
            cov_raced.certify(0),
            None,
            "{n}: cutoff race must not certify zero"
        );
        assert_eq!(
            cov_raced.certify(1),
            None,
            "{n}: cutoff race must not certify one"
        );
        assert!(store.trace().flush(), "{n}: flush after cutoff race");
        let fresh = view(&store, &go, "read", 64).unwrap();
        assert!(
            fresh.ok() && !fresh.gap() && fresh.coverage() == Some(CoverageState::Complete),
            "{n}: fresh view after cutoff race must certify Complete"
        );
        return;
    }
    if variant == "process_lost" {
        let (e, w, meta) = Env::fixture("c16").killed(n, "process_lost");
        let boot = w["boot"].as_str().unwrap();
        let lost = catalog(&e.root)
            .unwrap()
            .into_iter()
            .find(|s| s.boot == boot)
            .expect("killed boot segment");
        assert!(!lost.sealed, "{n}: killed boot sealed");
        let go = e.observer();
        let (v, c) = replays(&e, &go);
        assert!(
            v.gap() && !v.ok() && v.coverage() == Some(CoverageState::Lost),
            "{n}: process loss not marked lost"
        );
        let cov = Coverage {
            tail: lost.sealed,
            ..coverage(&e, &go, &v, e.t().flush())
        };
        assert_eq!(cov.certify(c), None, "{n}: lost process state certified");
        assert!(
            e.p().receipt(KEY).unwrap().is_some(),
            "{n}: business result by original key"
        );
        emit_sanitized_witness(
            n,
            &e.creds,
            &e.root,
            &meta,
            KEY,
            json!({
                "unsealed_tail": true,
                "view_gap": true,
                "view_ok": false,
                "coverage": "Lost",
                "certify_none": true,
                "original_key_present": true,
            }),
        );
        return;
    }
    if variant == "disabled" {
        let e = Env::new("c16");
        e.p().append(KEY, TEXT, None).unwrap();
        assert!(e.t().flush(), "{n}");
        assert!(
            e.t()
                .grant(&e.who(&e.creds.p), OBS, "main", Capability::Observe)
                .is_err(),
            "{n}"
        );
        let cov = Coverage {
            enabled: e.t().ready().fixture,
            ..Coverage::default()
        };
        assert_eq!(cov.state(), CoverageState::Disabled, "{n}: disabled state");
        assert_eq!(
            cov.certify(0),
            None,
            "{n}: zero certified with detail disabled"
        );
        return;
    }
    let e = Env::fixture("c16");
    let p = e.p();
    p.append(KEY, TEXT, None).unwrap();
    let go = e.observer();
    match variant {
        "one" => drop(p.append(KEY, TEXT, None).unwrap()),
        "pending_write" => delayed(n, &e, || drop(p.append(KEY, TEXT, None).unwrap())),
        "tail_unconfirmed" | "interval_gap" => {
            impair(e.t());
            p.receipt(UNUSED).unwrap();
        }
        _ => {}
    }
    if variant == "interval_gap" {
        assert!(!e.t().flush(), "{n}: loss not reported");
        heal(e.t());
    }
    let flushed = e.t().flush();
    let (v, c) = replays(&e, &go);
    let want = matches!(variant, "one" | "pending_write") as usize;
    assert_eq!(c, want, "{n}: target count");
    let cov = coverage(&e, &go, &v, flushed);
    let got = match variant {
        "missing_stage" => {
            let unsupported = view(&e.store, &go, "provider", 64).unwrap();
            assert!(
                unsupported.gap()
                    && !unsupported.ok()
                    && unsupported.coverage() == Some(CoverageState::Unsupported),
                "{n}: unsupported filter"
            );
            Coverage {
                stages: false,
                ..cov
            }
            .certify(c)
        }
        "unknown_version" => Coverage {
            known_version: false,
            ..cov
        }
        .certify(c),
        "permission_gap" => {
            e.t().restrict_coverage(&go).unwrap();
            let restricted = view(&e.store, &go, "append", 8).unwrap();
            assert!(
                restricted.gap()
                    && !restricted.ok()
                    && restricted.coverage() == Some(CoverageState::Restricted),
                "{n}: restricted coverage"
            );
            e.t().retract(&go);
            assert!(e.store.evidence(&go, "append", None, 8).is_err(), "{n}");
            coverage(&e, &go, &v, flushed).certify(c)
        }
        "cutoff_unknown" => {
            let first = e.store.evidence(&go, "", None, 1).unwrap();
            assert!(!first.done, "{n}: needs more than one page");
            let part = View {
                pages: vec![first],
                tokens: vec![None],
            };
            coverage(&e, &go, &part, flushed).certify(part.rows().len())
        }
        _ => cov.certify(c),
    };
    let certified = matches!(variant, "zero" | "one" | "pending_write");
    assert_eq!(got, certified.then_some(want), "{n}: certification");
    if certified {
        assert_eq!(
            v.coverage(),
            Some(CoverageState::Complete),
            "{n}: complete coverage"
        );
    }
    if variant == "tail_unconfirmed" {
        assert!(
            !flushed && e.t().status().impaired,
            "{n}: tail confirmed while impaired"
        );
        assert_eq!(
            v.coverage(),
            Some(CoverageState::Delayed),
            "{n}: delayed coverage while impaired"
        );
        heal(e.t());
    }
    if variant == "interval_gap" {
        assert!(
            flushed && v.gap() && v.coverage() == Some(CoverageState::Lost),
            "{n}: gap not visible after recovery"
        );
    }
}

cases! { completeness:
    fx_14_completeness_c16_coverage_zero_none_c_fixture_wp04("zero");
    fx_14_completeness_c16_coverage_disabled_none_c_fixture_wp04("disabled");
    fx_14_completeness_c16_coverage_missing_stage_none_c_fixture_wp04("missing_stage");
    fx_14_completeness_c16_coverage_permission_gap_none_c_fixture_wp04("permission_gap");
    fx_14_completeness_c16_coverage_cutoff_unknown_none_c_fixture_wp04("cutoff_unknown");
    fx_14_completeness_c16_coverage_cutoff_race_none_c_fixture_wp04("cutoff_race");
    fx_14_completeness_c16_coverage_tail_unconfirmed_none_c_fixture_wp04("tail_unconfirmed");
    fx_14_completeness_c16_coverage_interval_gap_none_c_fixture_wp04("interval_gap");
    fx_14_completeness_c16_coverage_unknown_version_none_c_fixture_wp04("unknown_version");
    fx_14_completeness_c16_coverage_one_none_c_fixture_wp04("one");
    fx_14_completeness_c16_coverage_pending_write_none_c_fixture_wp04("pending_write");
    fx_14_completeness_c16_coverage_process_lost_none_c_fixture_wp04("process_lost");
}

fn declared(n: &str, variant: &str) {
    let e = Env::fixture("c17");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    p.read(&s, 0, 16).unwrap();
    let go = e.observer();
    let r = e.t().ready();
    let complete = |e: &Env| {
        assert!(e.t().flush(), "{n}");
        let v = view(&e.store, &go, "", 64).unwrap();
        assert!(
            v.ok() && !v.gap() && v.coverage() == Some(CoverageState::Complete),
            "{n}: complete interval"
        );
        let k = v.rows().len();
        assert_eq!(
            coverage(e, &go, &v, true).certify(k),
            Some(k),
            "{n}: complete interval not certified"
        );
    };
    match variant {
        "enabled" => {
            assert!(
                r.fixture && !r.modules.is_empty() && r.version >= 1,
                "{n}: declarations"
            );
            complete(&e);
        }
        "complete" => complete(&e),
        "unsupported" | "undeclared" => {
            // No Provider in WP04; unknown filter triggers real Unsupported coverage.
            assert!(
                !r.modules.iter().any(|m| m == "provider"),
                "{n}: absent module declared"
            );
            let u = view(&e.store, &go, "provider", 64).unwrap();
            assert!(
                u.gap() && !u.ok() && u.coverage() == Some(CoverageState::Unsupported),
                "{n}: unsupported filter coverage"
            );
            let cov = if variant == "unsupported" {
                Coverage {
                    stages: false,
                    ..Coverage::default()
                }
            } else {
                Coverage {
                    known_version: false,
                    ..Coverage::default()
                }
            };
            assert_eq!(
                cov.state(),
                CoverageState::Unsupported,
                "{n}: unsupported state"
            );
            assert_eq!(cov.certify(0), None, "{n}: undeclared coverage certified");
        }
        "delayed" => {
            delayed(n, &e, || drop(p.read(&s, 0, 16).unwrap()));
            complete(&e);
        }
        "filtered" => {
            let all = view(&e.store, &go, "", 64).unwrap();
            let f = view(&e.store, &go, "read", 64).unwrap();
            assert!(
                !f.rows().is_empty() && f.rows().iter().all(|r| r.operation == "read"),
                "{n}: filter"
            );
            assert!(
                f.rows().len() < all.rows().len()
                    && f.ok()
                    && f.coverage() == Some(CoverageState::Complete),
                "{n}: filtered before paging"
            );
        }
        "confidential_filter" => {
            let shape = |v: &View| (v.pages.len(), v.rows().len(), v.gap(), v.ok(), v.coverage());
            let gq = e.grant(&e.creds.q, OBS, 1);
            let hidden = view(&e.store, &gq, "read", 4).unwrap();
            let blank = Env::fixture("c17-blank");
            let none = view(
                &blank.store,
                &blank.grant(&blank.creds.q, OBS, 1),
                "read",
                4,
            )
            .unwrap();
            assert!(hidden.rows().is_empty(), "{n}: restricted rows shown");
            assert_eq!(
                shape(&hidden),
                shape(&none),
                "{n}: restricted view reveals filtering"
            );
            e.t().restrict_coverage(&go).unwrap();
            let conf = view(&e.store, &go, "read", 4).unwrap();
            assert!(
                conf.gap() && !conf.ok() && conf.coverage() == Some(CoverageState::Restricted),
                "{n}: confidential coverage"
            );
        }
        "lost" => {
            impair(e.t());
            p.read(&s, 0, 16).unwrap();
            let flushed = e.t().flush();
            let v = view(&e.store, &go, "", 64).unwrap();
            assert!(
                !flushed && v.gap() && v.coverage() == Some(CoverageState::Delayed),
                "{n}: impaired state not declared"
            );
            assert_eq!(
                coverage(&e, &go, &v, flushed).certify(v.rows().len()),
                None,
                "{n}: impaired interval certified"
            );
            heal(e.t());
            let v2 = view(&e.store, &go, "", 64).unwrap();
            assert!(
                v2.gap() && !v2.ok() && v2.coverage() == Some(CoverageState::Lost),
                "{n}: post-recovery loss not declared"
            );
            assert_eq!(
                coverage(&e, &go, &v2, true).certify(v2.rows().len()),
                None,
                "{n}: lost interval certified"
            );
        }
        other => unreachable!("{other}"),
    }
}

cases! { declared:
    fx_14_completeness_c17_coverage_enabled_none_c_fixture_wp04("enabled");
    fx_14_completeness_c17_coverage_unsupported_none_c_fixture_wp04("unsupported");
    fx_14_completeness_c17_coverage_delayed_none_c_fixture_wp04("delayed");
    fx_14_completeness_c17_coverage_filtered_none_c_fixture_wp04("filtered");
    fx_14_completeness_c17_coverage_confidential_filter_none_c_fixture_wp04("confidential_filter");
    fx_14_completeness_c17_coverage_lost_none_c_fixture_wp04("lost");
    fx_14_completeness_c17_coverage_complete_none_c_fixture_wp04("complete");
    fx_14_completeness_c17_coverage_undeclared_none_c_fixture_wp04("undeclared");
}

// ------------------------------------------------------------ c18, c19 reader overhead

/// Independent expected business outcomes for `workload` derived from constants.
/// `Page.digest` is the full-source SHA-256 digest; `page.bytes` holds the slice.
fn expected_workload() -> Vec<Value> {
    let source_digest = hex(&Sha256::digest(TEXT.as_bytes()));
    let slice_hex = hex(&TEXT.as_bytes()[..16]);
    vec![
        json!(["c-w1", 1, 1]),
        json!(["c-w2", 2, 2]),
        json!(true),
        json!("Some(Conflict)"),
        json!([
            0,
            16,
            TEXT.len(),
            false,
            Some(16usize),
            slice_hex,
            source_digest
        ]),
        json!(true),
        json!([2, 2, 2, 2]),
    ]
}

/// The reference workload and recovery action. Returns domain-independent
/// business outcomes: keys, relative sequence numbers, errors and deltas.
fn workload(e: &Env, mut between: impl FnMut()) -> Vec<Value> {
    let p = e.p();
    let base = e.status();
    let sig = |r: &Receipt| {
        json!([
            r.command_id,
            r.tx_seq - base.tx_head,
            r.event_seq - base.event_head
        ])
    };
    let two = TEXT.repeat(2);
    let mut out = Vec::new();
    let r1 = p.append("c-w1", TEXT, None).unwrap();
    out.push(sig(&r1));
    between();
    let r2 = p.append("c-w2", &two, Some(b"attachment")).unwrap();
    out.push(sig(&r2));
    between();
    out.push(json!(p.append("c-w1", TEXT, None).unwrap() == r1));
    between();
    out.push(json!(format!(
        "{:?}",
        p.append("c-w1", "changed", None).err()
    )));
    between();
    let page = p.read(&r1.source_id, 0, 16).unwrap();
    out.push(json!([
        page.start,
        page.end,
        page.length,
        page.done,
        page.next,
        hex(&page.bytes),
        page.digest
    ]));
    between();
    out.push(json!(
        p.recover("c-w2", &two, Some(b"attachment")).unwrap() == Recovery::Reused(r2)
    ));
    between();
    let now = e.status();
    out.push(json!([
        now.tx_head - base.tx_head,
        now.event_head - base.event_head,
        now.receipts - base.receipts,
        now.sources - base.sources
    ]));
    out
}

fn overhead(n: &str, mode: &str) {
    let expected = expected_workload();
    let reference = workload(&Env::new("c18-detail-off"), || {});
    assert_eq!(reference, expected, "{n}: reference workload mismatch");
    let e = Env::fixture("c18");
    let go = e.observer();
    let h0 = e.t().status();
    let start = Instant::now();
    let got = match mode {
        "no_reader" => workload(&e, || {}),
        "slow_reader" => {
            let first = e.store.evidence(&go, "", None, 1).unwrap();
            let sig = workload(&e, || {});
            assert!(e.t().flush(), "{n}: slow reader blocked writer flush");
            let w = e.store.checkpoint().unwrap();
            let obs = e
                .store
                .wal_observation()
                .expect("wal observation after checkpoint");
            assert!(
                !w.busy,
                "{n}: slow reader WAL checkpoint reported busy: {w:?}"
            );
            assert_eq!(
                w.checkpointed, w.pages,
                "{n}: slow reader left uncheckpointed WAL pages: {w:?}"
            );
            assert_eq!(
                w.tx_head,
                e.status().tx_head,
                "{n}: slow reader WAL sample tx_head mismatch: {w:?}"
            );
            assert_eq!(
                (obs.sample, obs.backlog, obs.state),
                (w, 0, WalState::Normal),
                "{n}: slow reader WAL observation unhealthy: {obs:?}"
            );
            assert_eq!(
                e.store.wal_state(),
                WalState::Normal,
                "{n}: slow reader blocked WAL checkpoint"
            );
            assert!(
                verify_pages(&follow(&e.store, &go, "", vec![first], 1)),
                "{n}: paused view completes"
            );
            sig
        }
        "polling" => workload(&e, || {
            assert!(view(&e.store, &go, "", 8).unwrap().ok(), "{n}: poll")
        }),
        other => unreachable!("{other}"),
    };
    assert!(
        start.elapsed() < Duration::from_secs(30),
        "{n}: workload exceeded time bound"
    );
    assert_eq!(got, expected, "{n}: observation changed business outcomes");
    assert!(e.t().flush(), "{n}");
    let w_after = e.store.checkpoint().unwrap();
    let obs_after = e
        .store
        .wal_observation()
        .expect("wal observation after checkpoint");
    assert!(
        !w_after.busy,
        "{n}: WAL checkpoint reported busy after workload: {w_after:?}"
    );
    assert_eq!(
        w_after.checkpointed, w_after.pages,
        "{n}: uncheckpointed WAL pages after workload: {w_after:?}"
    );
    assert_eq!(
        w_after.tx_head,
        e.status().tx_head,
        "{n}: WAL sample tx_head mismatch after workload: {w_after:?}"
    );
    assert_eq!(
        (obs_after.sample, obs_after.backlog, obs_after.state),
        (w_after, 0, WalState::Normal),
        "{n}: WAL observation unhealthy after workload: {obs_after:?}"
    );
    assert_eq!(
        e.store.wal_state(),
        WalState::Normal,
        "{n}: WAL checkpoint unhealthy after workload"
    );
    let (b, w) = (e.status(), e.t().status().written);
    for _ in 0..3 {
        view(&e.store, &go, "", 4).unwrap();
    }
    assert!(e.t().flush(), "{n}");
    assert_eq!(
        (e.status(), e.t().status().written),
        (b, w),
        "{n}: readers wrote business state or observations"
    );
    e.p().append("c-after", TEXT, None).unwrap();
    assert!(e.t().flush(), "{n}: post-read write flush");
    let h = e.t().status();
    assert_eq!(
        (h.queued, h.dropped, h.alerts),
        (0, 0, 0),
        "{n}: unexpected backlog, drops, or alerts"
    );
    assert!(
        h.written > w && h.written > h0.written && h.bytes > h0.bytes,
        "{n}: post-read progress not recorded"
    );
}

cases! { overhead:
    fx_17_reader_overhead_c18_diagnose_no_reader_none_c_fixture_wp04("no_reader");
    fx_17_reader_overhead_c18_diagnose_slow_reader_none_c_fixture_wp04("slow_reader");
    fx_17_reader_overhead_c18_diagnose_polling_none_c_fixture_wp04("polling");
}

fn detail_off(n: &str) {
    let e = Env::new("c19");
    assert!(!e.t().ready().fixture, "{n}: detail on");
    let expected = expected_workload();
    let h0 = e.t().status();
    let start = Instant::now();
    let got = workload(&e, || {});
    assert!(
        start.elapsed() < Duration::from_secs(30),
        "{n}: detail-off workload exceeded time bound"
    );
    assert_eq!(got, expected, "{n}: outcomes differ from expected oracle");
    assert_eq!(
        got,
        workload(&Env::fixture("c19-fixture"), || {}),
        "{n}: outcomes differ from the c18 reference"
    );
    assert!(e.t().flush(), "{n}");
    let w = e.store.checkpoint().unwrap();
    let obs = e
        .store
        .wal_observation()
        .expect("wal observation after checkpoint");
    assert!(
        !w.busy,
        "{n}: WAL checkpoint reported busy with detail off: {w:?}"
    );
    assert_eq!(
        w.checkpointed, w.pages,
        "{n}: uncheckpointed WAL pages with detail off: {w:?}"
    );
    assert_eq!(
        w.tx_head,
        e.status().tx_head,
        "{n}: WAL sample tx_head mismatch with detail off: {w:?}"
    );
    assert_eq!(
        (obs.sample, obs.backlog, obs.state),
        (w, 0, WalState::Normal),
        "{n}: WAL observation unhealthy with detail off: {obs:?}"
    );
    assert_eq!(
        e.store.wal_state(),
        WalState::Normal,
        "{n}: WAL checkpoint unhealthy with detail off"
    );
    let h = e.t().status();
    assert_eq!(
        (h.queued, h.dropped, h.alerts),
        (0, 0, 0),
        "{n}: unexpected backlog, drops, or alerts"
    );
    assert!(
        h.written > h0.written && h.bytes > h0.bytes,
        "{n}: normal logs not written"
    );
    assert!(
        entries(&e.root)
            .unwrap()
            .iter()
            .any(|f| f["operation"] == "recover"),
        "{n}: normal logs not retained"
    );
}

cases! { detail_off:
    fx_17_reader_overhead_c19_diagnose_detail_off_none_c_normal_wp04();
}

// ------------------------------------------------------------ edgeTrace (WP04 #12 follow-up)

#[test]
fn fx_02_role_separation_edge_trace_01_grant_and_capability_boundaries_wp04() {
    let n = "fx_02_role_separation_edge_trace_01_grant_and_capability_boundaries_wp04";
    gate(n);
    let e = Env::fixture("edge-trace-01");
    let before = e.status();
    let owner = e.who(&e.creds.p);
    let ok_256 = "s".repeat(256);
    let bad_257 = "s".repeat(257);

    // view.rs:131 s.len() > 256 boundary (256 allowed vs 257 denied) for session, scope, and principal.
    let g_ok = e
        .t()
        .grant(&owner, &ok_256, &ok_256, Capability::Speak)
        .expect("length-256 grant fields accepted");
    assert!(
        e.t().permits(&g_ok, Capability::Speak),
        "{n}: length-256 grant permitted"
    );
    assert_eq!(
        e.t().grant(&owner, &bad_257, "main", Capability::Observe),
        Err(Error::Denied),
        "{n}: session length 257 refused"
    );
    assert_eq!(
        e.t().grant(&owner, OBS, &bad_257, Capability::Observe),
        Err(Error::Denied),
        "{n}: scope length 257 refused"
    );
    assert_eq!(
        e.t().grant(&bad_257, OBS, "main", Capability::Observe),
        Err(Error::Denied),
        "{n}: principal length 257 refused"
    );

    // view.rs:157 restrict_coverage rejects non-Observe and retracted grants.
    let speak = e.grant(&e.creds.p, SPK, 0);
    assert_eq!(
        e.t().restrict_coverage(&speak),
        Err(Error::Denied),
        "{n}: restrict_coverage must reject Speak grant"
    );
    let retracted_obs = e.observer();
    e.t().retract(&retracted_obs);
    assert_eq!(
        e.t().restrict_coverage(&retracted_obs),
        Err(Error::Denied),
        "{n}: restrict_coverage must reject retracted Observe grant"
    );

    // view.rs:168 retract is a no-op for already-retracted or tampered grants without affecting active grants.
    let active_obs = e.observer();
    let mut forged = active_obs.clone();
    forged.connection = tamper(&forged.connection);
    e.t().retract(&retracted_obs);
    e.t().retract(&forged);
    assert!(
        e.t().permits(&active_obs, Capability::Observe),
        "{n}: active grant survived invalid retracts"
    );
    let v = view(&e.store, &active_obs, "", 8).unwrap();
    assert!(
        v.ok() && !v.gap() && v.coverage() == Some(CoverageState::Complete),
        "{n}: active observer view intact"
    );
    assert_eq!(
        e.status(),
        before,
        "{n}: boundary checks changed business state"
    );
}

#[test]
fn fx_11_page_integrity_edge_trace_02_evidence_filter_and_limit_boundaries_wp04() {
    let n = "fx_11_page_integrity_edge_trace_02_evidence_filter_and_limit_boundaries_wp04";
    gate(n);
    let e = Env::fixture("edge-trace-02");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    p.read(&s, 0, 16).unwrap();
    drop(p);
    let go = e.observer();
    let before = e.status();

    // view.rs:791 limit == 0 and view.rs:792 limit > 1024 rejected; 1024 accepted.
    assert_eq!(
        e.store.evidence(&go, "", None, 0).err(),
        Some(Error::Invalid),
        "{n}: limit 0 refused"
    );
    assert_eq!(
        e.store.evidence(&go, "", None, 1025).err(),
        Some(Error::Invalid),
        "{n}: limit 1025 refused"
    );
    let at_max = e
        .store
        .evidence(&go, "", None, 1024)
        .expect("limit 1024 accepted");
    assert!(
        at_max.done && verify_pages(&[at_max]),
        "{n}: limit 1024 completes and certifies"
    );

    // view.rs:796 allowed ASCII filter punctuation ('_', '.', '-') and length 128 vs 129.
    let v_underscore = view(&e.store, &go, "set_read", 8).expect("underscore filter allowed");
    assert!(
        v_underscore.ok() && v_underscore.coverage() == Some(CoverageState::Complete),
        "{n}: valid underscore op filter"
    );
    let v_dot = view(&e.store, &go, "a.b", 8).expect("dot filter passes syntax check");
    assert_eq!(
        v_dot.coverage(),
        Some(CoverageState::Unsupported),
        "{n}: unknown dot filter is Unsupported, not Invalid"
    );
    let v_dash = view(&e.store, &go, "a-b", 8).expect("dash filter passes syntax check");
    assert_eq!(
        v_dash.coverage(),
        Some(CoverageState::Unsupported),
        "{n}: unknown dash filter is Unsupported, not Invalid"
    );
    let f_128 = "f".repeat(128);
    let v_128 = view(&e.store, &go, &f_128, 8).expect("length-128 filter passes syntax check");
    assert_eq!(
        v_128.coverage(),
        Some(CoverageState::Unsupported),
        "{n}: length-128 unknown filter is Unsupported"
    );
    let f_129 = "f".repeat(129);
    assert_eq!(
        e.store.evidence(&go, &f_129, None, 8).err(),
        Some(Error::Invalid),
        "{n}: length-129 filter refused"
    );
    assert_eq!(
        e.store.evidence(&go, "a/b", None, 8).err(),
        Some(Error::Invalid),
        "{n}: slash filter refused"
    );
    assert_eq!(
        e.store.evidence(&go, "a b", None, 8).err(),
        Some(Error::Invalid),
        "{n}: space filter refused"
    );

    assert_eq!(
        e.status(),
        before,
        "{n}: invalid queries changed business state"
    );
    let healthy = view(&e.store, &go, "", 8).unwrap();
    assert!(
        healthy.ok() && !healthy.gap(),
        "{n}: valid view still certifies"
    );
}

#[test]
fn fx_11_page_integrity_edge_trace_03_verify_pages_single_field_branches_wp04() {
    let n = "fx_11_page_integrity_edge_trace_03_verify_pages_single_field_branches_wp04";
    gate(n);
    let e = Env::fixture("edge-trace-03");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    for _ in 0..4 {
        p.read(&s, 0, 16).unwrap();
    }
    drop(p);
    let go = e.observer();
    let before = e.status();
    let v = view(&e.store, &go, "", 2).unwrap();
    assert!(
        v.pages.len() >= 3 && v.ok(),
        "{n}: baseline real multi-page view certifies"
    );

    // view.rs:336 p.filter != first.filter (with p.view == first.view).
    let mut wrong_filter = v.pages.clone();
    wrong_filter[1].filter = "read".into();
    assert!(
        !verify_pages(&wrong_filter),
        "{n}: mismatched filter with same view rejected"
    );

    // view.rs:341 !positions.insert(&p.cursor) (cursor repeats across pages while matching expected cursor).
    let mut dup_cursor = v.pages.clone();
    let repeated = Some("dup-tok".to_owned());
    dup_cursor[0].next = repeated.clone();
    dup_cursor[1].cursor = repeated.clone();
    dup_cursor[1].next = repeated.clone();
    dup_cursor[2].cursor = repeated;
    assert!(
        !verify_pages(&dup_cursor),
        "{n}: repeated cursor position rejected"
    );

    // view.rs:342 p.done != (i + 1 == pages.len()).
    let short_not_done = v.pages[..1].to_vec();
    assert!(
        !short_not_done[0].done,
        "{n}: first page of multi-page view is not done"
    );
    assert!(
        !verify_pages(&short_not_done),
        "{n}: truncated non-done last page rejected"
    );

    // view.rs:343 p.done != p.next.is_none() (done=true on only page, next=Some).
    let single = e.store.evidence(&go, "", None, 1024).unwrap();
    assert!(
        single.done && single.next.is_none(),
        "{n}: single-page baseline"
    );
    let mut done_with_next = vec![single];
    done_with_next[0].next = Some("extra".into());
    assert!(
        !verify_pages(&done_with_next),
        "{n}: done page carrying next cursor rejected"
    );

    assert_eq!(
        e.status(),
        before,
        "{n}: verify_pages checks changed business state"
    );
}

#[test]
fn fx_01_profile_isolation_edge_trace_04_decode_detail_inactive_and_activation_mismatch_wp04() {
    let n =
        "fx_01_profile_isolation_edge_trace_04_decode_detail_inactive_and_activation_mismatch_wp04";
    gate(n);
    let e = Env::fixture("edge-trace-04");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    p.read(&s, 0, 16).unwrap();
    drop(p);
    assert!(e.t().flush(), "{n}: flush setup");
    let before = e.status();

    let frame = entries(&e.root)
        .unwrap()
        .into_iter()
        .find(|f| f["fixture"] == true && f["operation"] == "read" && f["source"].is_string())
        .expect("real fixture read frame");
    let raw = serde_json::to_vec(&frame).unwrap();
    assert!(
        matches!(e.t().decode_detail(&raw), Ok(Some(_))),
        "{n}: active frame decodes"
    );

    // view.rs:501 e.activation != sec.activation (same revision=1, new activation ID).
    e.t()
        .configure(Some(proof(1)))
        .expect("re-activate with same revision");
    assert!(
        matches!(e.t().decode_detail(&raw), Ok(None)),
        "{n}: frame from previous activation ignored"
    );

    // view.rs:500 !sec.enabled() (normal mode).
    e.t().configure(None).expect("disable fixture");
    assert!(
        matches!(e.t().decode_detail(&raw), Ok(None)),
        "{n}: frame ignored while fixture disabled"
    );

    // Recovery: re-enable fixture and verify fresh observer view certifies.
    e.t().configure(Some(proof(1))).expect("re-enable fixture");
    let fresh = view(&e.store, &e.observer(), "", 16).unwrap();
    assert!(
        fresh.ok() && !fresh.gap(),
        "{n}: fresh view certifies after re-enable"
    );
    assert_eq!(
        e.status(),
        before,
        "{n}: profile transitions changed business state"
    );
}

#[test]
fn fx_12_reconnect_epoch_edge_trace_05_view_eviction_at_max_views_wp04() {
    let n = "fx_12_reconnect_epoch_edge_trace_05_view_eviction_at_max_views_wp04";
    gate(n);
    let e = Env::fixture("edge-trace-05");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    for _ in 0..3 {
        p.read(&s, 0, 16).unwrap();
    }
    drop(p);
    let go = e.observer();
    let before = e.status();

    // view.rs:815-816 MAX_VIEWS == 16 eviction when creating the 17th view.
    let mut opened = Vec::new();
    let mut view_ids = HashSet::new();
    for i in 0..17 {
        let page = e.store.evidence(&go, "read", None, 1).unwrap();
        let next = page.next.expect("multi-page read view has next cursor");
        assert!(
            view_ids.insert(page.view.clone()),
            "{n}: view #{i} reused an existing view id"
        );
        opened.push((page.view, next));
    }

    let mut evicted = 0usize;
    let mut live = 0usize;
    for (i, (_vid, token)) in opened.iter().enumerate() {
        match e.store.evidence(&go, "read", Some(token), 1) {
            Ok(_) => live += 1,
            Err(Error::ResyncRequired) => evicted += 1,
            Err(other) => panic!("{n}: unexpected error resuming view #{i}: {other:?}"),
        }
    }
    assert_eq!(
        (evicted, live),
        (1, 16),
        "{n}: opening 17th view must evict exactly one prior view"
    );

    let fresh = view(&e.store, &go, "read", 4).unwrap();
    assert!(
        fresh.ok() && !fresh.gap() && !fresh.rows().is_empty(),
        "{n}: fresh view works after eviction"
    );
    assert_eq!(
        e.status(),
        before,
        "{n}: view eviction changed business state"
    );
}

#[test]
fn fx_14_completeness_edge_trace_06_limits_alert_interval_recover_and_backoff_wp04() {
    let n = "fx_14_completeness_edge_trace_06_limits_alert_interval_recover_and_backoff_wp04";
    gate(n);
    // trace.rs:153 safe_metadata accepts "degraded" and "gap".
    assert_eq!(
        safe_metadata("stage", "degraded").as_deref(),
        Some("degraded"),
        "{n}: degraded safelisted"
    );
    assert_eq!(
        safe_metadata("stage", "gap").as_deref(),
        Some("gap"),
        "{n}: gap safelisted"
    );

    let e = Env::fixture("edge-trace-06");
    let before = e.status();
    let t = e.t();

    // trace.rs:106 limits.high <= limits.low rejected; high > low accepted.
    assert!(
        !t.limits(Limits {
            low: 100,
            high: 100,
            budget: 1 << 20
        }),
        "{n}: equal high/low refused"
    );
    assert!(
        !t.limits(Limits {
            low: 200,
            high: 100,
            budget: 1 << 20
        }),
        "{n}: inverted high/low refused"
    );
    assert!(
        t.limits(Limits {
            low: 100,
            high: 200,
            budget: 1 << 20
        }),
        "{n}: valid limits accepted"
    );

    // trace.rs:632 zero alert_interval rejected; non-zero accepted.
    assert!(
        !t.alert_interval(Duration::ZERO),
        "{n}: zero alert interval refused"
    );
    assert!(
        t.alert_interval(Duration::from_millis(50)),
        "{n}: positive alert interval accepted"
    );

    // trace.rs:615 healthy recover() returns true without emitting a "recovered" frame.
    assert!(t.flush(), "{n}: healthy before no-op recover");
    let base_len = entries(&e.root).unwrap().len();
    assert!(t.recover(), "{n}: recover on healthy writer succeeds");
    assert!(t.flush(), "{n}: flush after healthy recover");
    let after_healthy = entries(&e.root).unwrap();
    assert!(
        !after_healthy[base_len..]
            .iter()
            .any(|f| f["stage"] == "recovered"),
        "{n}: healthy recover must not emit recovered lifecycle frame"
    );

    // trace.rs:860/862 rotate() while impaired fails; trace.rs:864 immediate repeat recover() hits backoff without probing again.
    impair(t);
    e.p().receipt(UNUSED).unwrap();
    assert!(
        !t.flush() && t.status().impaired,
        "{n}: writer impaired after failed append"
    );
    assert!(!t.rotate(), "{n}: rotate must fail while impaired");
    let probes_before = t.status().probes;
    assert_eq!(
        probes_before, 0,
        "{n}: no probe attempted before impaired recover"
    );
    // Fail Point::Open on the abandoned writer so the real probe increments `probes`,
    // fails I/O, stays impaired, and schedules BACKOFF.
    t.control(Some(Arc::new(|point: Point, _bytes: u64| Control {
        fail_io: point == Point::Open,
        ..Default::default()
    })));
    assert!(
        !t.recover(),
        "{n}: first probe fails while Open I/O fault active"
    );
    let after_first = t.status();
    assert_eq!(
        after_first.probes,
        probes_before + 1,
        "{n}: first probe attempted once"
    );
    assert!(
        after_first.impaired,
        "{n}: writer remains impaired after failed probe"
    );
    assert!(
        after_first.next_probe.is_some(),
        "{n}: backoff scheduled after failed probe"
    );
    assert!(
        !t.recover(),
        "{n}: immediate second probe refused by backoff"
    );
    let after_second = t.status();
    assert_eq!(
        after_second.probes, after_first.probes,
        "{n}: backoff prevented duplicate probe"
    );
    assert!(
        after_second.impaired,
        "{n}: writer remains impaired during backoff"
    );
    t.control(None);
    assert_eq!(
        e.p().receipt(KEY).unwrap(),
        None,
        "{n}: business lookup remains usable during trace backoff"
    );
    assert_eq!(
        e.status(),
        before,
        "{n}: trace control checks changed business state"
    );

    // trace.rs:628 limit_control returns false after Store/Shared is dropped.
    let ctrl = t.limit_control();
    assert!(
        ctrl(Limits {
            low: 100,
            high: 200,
            budget: 1 << 20
        }),
        "{n}: limit_control works while alive"
    );
    drop(e);
    assert!(
        !ctrl(Limits {
            low: 100,
            high: 200,
            budget: 1 << 20
        }),
        "{n}: limit_control returns false after drop"
    );
}

#[test]
fn fx_21_dependency_closure_edge_trace_07_invalid_source_reference_wp04() {
    let n = "fx_21_dependency_closure_edge_trace_07_invalid_source_reference_wp04";
    gate(n);
    let e = Env::fixture("edge-trace-07");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    let before = e.status();
    assert!(e.t().flush(), "{n}: flush setup");
    let base_len = entries(&e.root).unwrap().len();

    // trace.rs:501 !reference(source) reached via sqlite.rs read_object -> trace::dependency.
    let bad = SourceId("not-an-issued-id".into());
    assert_eq!(
        p.read(&bad, 0, 16).err(),
        Some(Error::Denied),
        "{n}: non-issued source id denied"
    );
    assert!(e.t().flush(), "{n}: flush after invalid source read");
    let all = entries(&e.root).unwrap();
    let bad_frames: Vec<&Value> = all[base_len..]
        .iter()
        .filter(|f| f["operation"] == "read")
        .collect();
    assert!(
        !bad_frames.is_empty(),
        "{n}: missing read trace frames for invalid source"
    );
    assert!(
        bad_frames
            .iter()
            .all(|f| f["source"].is_null() && f["revision"].is_null()),
        "{n}: unverified source id must not populate source/revision"
    );
    assert!(
        bad_frames.iter().any(|f| f["proof"] == "unverified"),
        "{n}: invalid source id must retain unverified proof"
    );
    assert_eq!(
        e.status(),
        before,
        "{n}: invalid source read changed business state"
    );
    assert_eq!(
        p.read(&s, 0, 16).unwrap().bytes,
        &TEXT.as_bytes()[..16],
        "{n}: valid read continues"
    );
}

#[test]
fn fx_17_reader_overhead_edge_trace_08_attempt_history_cap_at_1024_wp04() {
    let n = "fx_17_reader_overhead_edge_trace_08_attempt_history_cap_at_1024_wp04";
    gate(n);
    let e = Env::fixture("edge-trace-08");
    let p = e.p();
    let before = e.status();

    // trace.rs:669 history.len() >= 1024 && !history.contains_key(&correlation).
    for i in 0..1024 {
        assert_eq!(
            p.receipt(&format!("edge-k-{i}")).unwrap(),
            None,
            "{n}: lookup #{i} absent"
        );
    }
    // Existing key at cap: history.len() >= 1024 (true), !contains_key (false).
    assert_eq!(
        p.receipt("edge-k-0").unwrap(),
        None,
        "{n}: existing key lookup at cap"
    );
    // New key at cap: history.len() >= 1024 (true), !contains_key (true) -> clears history.
    assert_eq!(
        p.receipt("edge-k-1024").unwrap(),
        None,
        "{n}: new key lookup triggers cap clear"
    );

    assert!(
        e.t().flush(),
        "{n}: writer stays healthy across history cap"
    );
    assert_eq!(
        e.status(),
        before,
        "{n}: read-only lookups changed business state"
    );
}

#[test]
fn fx_12_reconnect_epoch_edge_trace_09_drop_invalidates_view_without_impairment_wp04() {
    let n = "fx_12_reconnect_epoch_edge_trace_09_drop_invalidates_view_without_impairment_wp04";
    gate(n);
    struct CutGuard<'a> {
        trace: &'a Trace,
        release: Option<mpsc::Sender<()>>,
    }
    impl Drop for CutGuard<'_> {
        fn drop(&mut self) {
            let _ = self.release.take();
            self.trace.cut(None);
        }
    }

    let e = Env::fixture("edge-trace-09");
    let p = e.p();
    let s = p.append(KEY, TEXT, None).unwrap().source_id;
    for _ in 0..3 {
        p.read(&s, 0, 16).unwrap();
    }
    assert!(e.t().flush(), "{n}: flush setup");
    let go = e.observer();
    let first = e.store.evidence(&go, "read", None, 1).unwrap();
    let token = first.next.expect("multi-page read view has next cursor");
    let (gen0, drop0) = {
        let h = e.t().status();
        (h.generation, h.dropped)
    };
    let before = e.status();

    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let entered_tx = Mutex::new(Some(entered_tx));
    let release_rx = Mutex::new(Some(release_rx));
    e.t().cut(Some(Arc::new(move |stage: &'static str| {
        if stage == "half_frame"
            && let Some(rx) = release_rx.lock().unwrap().take()
        {
            if let Some(tx) = entered_tx.lock().unwrap().take() {
                let _ = tx.send(());
            }
            let _ = rx.recv_timeout(Duration::from_secs(10));
        }
    })));
    let guard = CutGuard {
        trace: e.t(),
        release: Some(release_tx),
    };

    assert!(
        e.t().mark(),
        "{n}: enqueue marker to park writer at half_frame"
    );
    entered_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("writer parked at half_frame");

    // Fill MAX_QUEUE (256) so queue_full increments dropped without impairing or advancing generation.
    for _ in 0..512 {
        let _ = e.t().mark();
        if e.t().status().dropped > drop0 {
            break;
        }
    }
    let during = e.t().status();
    assert!(
        during.dropped > drop0,
        "{n}: expected queue_full drop while writer parked"
    );
    assert!(
        !during.impaired && during.generation == gen0,
        "{n}: queue_full must not impair or bump generation"
    );

    drop(guard);
    assert!(e.t().flush(), "{n}: flush after releasing writer");

    // view.rs:836 current.dropped != v.dropped rejects continuation with ResyncRequired.
    assert_eq!(
        e.store.evidence(&go, "read", Some(&token), 1).err(),
        Some(Error::ResyncRequired),
        "{n}: drop without generation change must invalidate open view"
    );
    let fresh = view(&e.store, &go, "read", 1).unwrap();
    assert!(
        fresh.gap() && !fresh.ok(),
        "{n}: fresh view declares gap after drop"
    );
    assert_eq!(e.status(), before, "{n}: trace drop changed business state");
}
