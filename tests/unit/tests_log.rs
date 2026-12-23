//! WP04-B independent test-author cases: routes, dependencies, source
//! permissions and read integrity. Rows of WP04-B.csv: b02–b06, b08–b15,
//! b35–b36, plus a supplemental `b01 binary_fragment` check (`*_extra_wp04`,
//! distinct from the CSV row already in `tests/unit/tests.rs`). Each CSV #[test] is
//! named from its first nine columns (lowercase, '-' → '_'); no suffixes, so
//! the template name is the runnable name.
//!
//! Setup and observation go through production entries only (Store, Handle,
//! crate::log). No SQL. The only filesystem edits damage CAS or backup object
//! files of the test's own disposable domain (b13, b14). Kill cases SIGKILL a
//! child running this same test (`--exact`) and reopen cold in the parent.
//! Credentials stay in 0600 files beside each domain, never in evidence or
//! messages. Workspaces live under WP04_TEST_ROOT if set, else a tempdir.
//! Private evidence (JSONL) goes to WP04_EVIDENCE_DIR/<test>/ if set.
//!
//! Isolated internal cursor-binding checks (`View::verified_payload` and
//! `View::resume_body` on genuine tokens produced through public entries) cover
//! b04 restore_epoch/takeover_id/principal/role, b05
//! restore_epoch/takeover_id/principal/role/content_rev. Adjacent controls
//! (`*_extra_wp04`) cover b05 manifest-bound filter/order body cursors and b11
//! monotonic `event_seq` allocation, replay idempotency, cold reopen and wire
//! rejection of caller-injected `event_seq`. Remaining constraints with no
//! direct single-factor public entry: b05 direct `log.read` filter/last_key
//! (`BodyPosition` has no independent filter/last_key), b11 caller-selected
//! `event_reuse` (`event_seq` allocated by transaction). Cached page redelivery
//! after withdrawal is checked as a fresh read (no client cache redelivery
//! surface); `Entry.causes` is intra-domain u64 (b12 foreign covers absent
//! foreign `event_seq` and foreign-domain Span).

use crate::log::*;
use crate::queue::{Config, Queue};
use crate::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const T_LEN: usize = 600;
const CAP: usize = 65_536;
const C: &str = "c";
const K2: &str = "c2";
const BEFORE: &str = "before_commit";
const AFTER: &str = "after_commit_before_receipt";
const REASON: &str = "WP04-B test withdrawal";
const GROUP: [&str; 3] = ["alpha member", "beta member", "gamma member"];

// ------------------------------------------------------------- sample S

fn t() -> &'static str {
    static T: OnceLock<String> = OnceLock::new();
    T.get_or_init(|| {
        let lo: String = (0..254u32)
            .map(|i| char::from(b'a' + (i % 26) as u8))
            .collect();
        let up: String = (0..343u32)
            .map(|j| char::from(b'A' + (j % 26) as u8))
            .collect();
        let t = format!("{lo}中{up}");
        assert_eq!(
            (t.len(), &t.as_bytes()[254..257]),
            (T_LEN, &[0xE4u8, 0xB8, 0xAD][..])
        );
        t
    })
}
fn t_prime() -> String {
    format!("z{}", &t()[1..])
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
    U.get_or_init(|| "0123456789".repeat(7)[..64].to_owned())
}
fn long_text() -> String {
    (0..2 * CAP + 7)
        .map(|i| char::from(b'a' + (i % 26) as u8))
        .collect()
}
fn sha(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}
fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

// --------------------------------------------------------------- macros

/// Byte equality reporting only lengths and digests.
macro_rules! same {
    ($label:expr, $got:expr, $want:expr) => {
        match (&$got, &$want) {
            (got, want) => {
                let (got, want): (&[u8], &[u8]) = (got.as_ref(), want.as_ref());
                assert!(
                    got == want,
                    "{}: got {} bytes sha256 {}, want {} bytes sha256 {}",
                    $label,
                    got.len(),
                    sha(got),
                    want.len(),
                    sha(want)
                );
            }
        }
    };
}

/// The call must fail with one of the listed errors; Ok content is never printed.
macro_rules! fails {
    ($e:expr, $p:pat) => {
        match $e {
            Err($p) => {}
            other => panic!(
                "{}: expected Err({}), got {:?}",
                stringify!($e),
                stringify!($p),
                other.as_ref().map(|_| "Ok").map_err(|e| *e)
            ),
        }
    };
}

/// One CSV row. With `child = f`, a SIGKILL child spawned for this test runs
/// `f(dir, cut)` instead of the body.
macro_rules! case {
    ($name:ident, $(child = $child:path,)? |$r:ident| $body:block) => {
        #[test]
        fn $name() {
            $(if let Some((dir, cut)) = child_env(stringify!($name)) {
                return $child(&dir, &cut);
            })?
            let $r = Run::new(stringify!($name));
            $body
        }
    };
}

// ------------------------------------------------------ run and evidence

struct Run {
    name: &'static str,
    ws: tempfile::TempDir,
    ev: PathBuf,
}

impl Run {
    fn new(name: &'static str) -> Self {
        let ws = match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
            Some(root) => tempfile::Builder::new().prefix("wp04b-").tempdir_in(root),
            None => tempfile::tempdir(),
        }
        .expect("private workspace");
        let ev = match std::env::var_os("WP04_EVIDENCE_DIR").filter(|v| !v.is_empty()) {
            Some(d) => {
                let d = PathBuf::from(d).join(name);
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(&d)
                    .unwrap();
                d.join(format!("{}-{}.jsonl", std::process::id(), nanos()))
            }
            None => ws.path().join("evidence.jsonl"),
        };
        Run { name, ws, ev }
    }

    fn note(&self, kind: &str, data: Value) {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(&self.ev)
            .unwrap();
        writeln!(
            f,
            "{}",
            json!({ "test": self.name, "kind": kind, "data": data })
        )
        .unwrap();
    }

    fn path(&self, label: &str) -> PathBuf {
        self.ws.path().join(label)
    }

    /// A new domain through the production entry; credentials go to a 0600 file.
    fn domain(&self, label: &str) -> (PathBuf, Store, Credentials) {
        let dir = self.path(label);
        let (store, creds) = Store::create(&dir).unwrap();
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(creds_path(&dir))
            .and_then(|mut f| f.write_all(&serde_json::to_vec(&creds).unwrap()))
            .unwrap();
        self.note(
            "created",
            json!({ "label": label, "status": store.status().unwrap() }),
        );
        (dir, store, creds)
    }
}

fn creds_path(dir: &Path) -> PathBuf {
    dir.with_extension("creds.json")
}
fn read_creds(dir: &Path) -> Credentials {
    serde_json::from_slice(&fs::read(creds_path(dir)).unwrap()).unwrap()
}
fn unchanged(store: &Store, before: &Status, what: &str) {
    assert_eq!(
        &store.status().unwrap(),
        before,
        "{what}: business state changed"
    );
}
/// (tx_head, events, receipts, sources) deltas.
fn delta(b: &Status, a: &Status) -> [u64; 4] {
    [
        a.tx_head - b.tx_head,
        a.events - b.events,
        a.receipts - b.receipts,
        a.sources - b.sources,
    ]
}
fn refused<T>(what: &str, res: Result<T, Error>) -> Error {
    match res {
        Err(e) => e,
        Ok(_) => panic!("{what}: unexpectedly succeeded"),
    }
}

// --------------------------------------------------------------- fixture

/// Domain d per sample S: p appends (c, T, X) as s and u as su.
struct Fx<'s> {
    p: Handle<'s>,
    g: Handle<'s>,
    q: Handle<'s>,
    rc: Receipt,
    s: SourceId,
    su: SourceId,
}

fn load<'s>(store: &'s Store, creds: &Credentials) -> Fx<'s> {
    let p = store.authenticate(&creds.p).unwrap();
    let rc = p.append(C, t(), Some(x())).unwrap();
    let su = p.append("c_u", u(), None).unwrap().source_id;
    Fx {
        g: store.authenticate(&creds.g).unwrap(),
        q: store.authenticate(&creds.q).unwrap(),
        s: rc.source_id.clone(),
        rc,
        su,
        p,
    }
}

/// Creates d, loads S and releases the writer lock. Returns Σ.
fn prepared(r: &Run) -> (PathBuf, Status) {
    let (dir, store, creds) = r.domain("d");
    load(&store, &creds);
    let s0 = store.status().unwrap();
    (dir, s0)
}

fn span(s: &SourceId, start: usize, end: usize) -> Span {
    Span {
        source: s.clone(),
        rev: 1,
        start,
        end,
    }
}
fn task() -> Stream {
    Stream::Task {
        task: "t1".into(),
        execution: None,
    }
}
fn by(tag: &str) -> Filter {
    Filter {
        correlation: Some(tag.into()),
        ..Default::default()
    }
}
fn only(s: &SourceId) -> Filter {
    Filter {
        source: Some(s.clone()),
        ..Default::default()
    }
}

/// Three Main members correlated "g", one transaction each. With `cite` the
/// third cites [0,4) of the second.
fn group(store: &Store, creds: &Credentials, cite: bool) -> Vec<SourceId> {
    let mut out: Vec<SourceId> = Vec::new();
    for (i, text) in GROUP.iter().enumerate() {
        let dependencies = if cite && i == 2 {
            vec![span(&out[1], 0, 4)]
        } else {
            vec![]
        };
        let entry = Entry {
            correlation: Some("g".into()),
            dependencies,
            ..Entry::main(*text)
        };
        out.push(
            store
                .append_events(&creds.p, &format!("g{i}"), &[entry])
                .unwrap()
                .source_id,
        );
    }
    out
}

/// An admin withdrawer with object permission on `src`. Grant it before
/// taking cursors: permission changes are grant changes.
fn withdrawer<'s>(store: &'s Store, g: &Handle<'_>, src: &SourceId) -> Handle<'s> {
    let token = g.issue_withdrawer().unwrap();
    g.set_withdraw(&token, src, true).unwrap();
    store.authenticate(&token).unwrap()
}

fn member(p: &Handle<'_>, event: u64) -> Option<Member> {
    let f = Filter {
        event: Some(event),
        ..Default::default()
    };
    p.list(&f, 10, None)
        .unwrap()
        .members
        .into_iter()
        .find(|m| m.event_seq == event)
}

/// Whole text by direct reads, following next to done.
fn whole(p: &Handle<'_>, s: &SourceId) -> Result<Vec<u8>, Error> {
    let (mut off, mut all) = (0, Vec::new());
    loop {
        let pg = p.read(s, off, CAP)?;
        all.extend_from_slice(&pg.bytes);
        if pg.done {
            return Ok(all);
        }
        assert!(pg.end > off, "read made no progress at {off}");
        off = pg.end;
    }
}

/// Follows next from 0 to done. Checks the §8 page conventions independently
/// and with the production progress check. Returns the delivered spans.
fn assemble(
    label: &str,
    want: &[u8],
    mut read: impl FnMut(usize) -> Result<Page, Error>,
) -> Vec<(usize, usize)> {
    let digest = sha(want);
    let (mut off, mut all, mut spans) = (0, Vec::new(), Vec::new());
    loop {
        let pg = read(off).unwrap_or_else(|e| panic!("{label}: read at {off}: {e:?}"));
        assert_eq!(
            (
                pg.start,
                pg.end - pg.start,
                pg.length,
                pg.digest.as_str(),
                pg.next
            ),
            (
                off,
                pg.bytes.len(),
                want.len(),
                digest.as_str(),
                (!pg.done).then_some(pg.end)
            ),
            "{label}: page at {off}"
        );
        check_progress(pg.start, pg.end, pg.done, pg.next, false).unwrap();
        all.extend_from_slice(&pg.bytes);
        spans.push((pg.start, pg.end));
        if pg.done {
            break;
        }
        assert!(spans.len() <= want.len() + 1, "{label}: no termination");
        off = pg.end;
    }
    same!(label, all, want);
    spans
}

fn nonempty(spans: &[(usize, usize)]) -> Vec<(usize, usize)> {
    spans.iter().copied().filter(|(a, b)| a != b).collect()
}

/// Reads s through cursors from `off` to done.
fn resume(
    p: &Handle<'_>,
    s: &SourceId,
    mut off: usize,
    mut cur: Option<String>,
) -> Result<Vec<u8>, Error> {
    let mut all = Vec::new();
    loop {
        let (pg, next) = p.read_cursor(s, off, 256, cur.as_deref())?;
        assert_eq!(
            (pg.start, pg.end - pg.start),
            (off, pg.bytes.len()),
            "cursor page"
        );
        all.extend_from_slice(&pg.bytes);
        if pg.done {
            return Ok(all);
        }
        off = pg.end;
        cur = next;
    }
}

/// First body page [0,254) of T and its continuation.
fn body_cursor(p: &Handle<'_>, s: &SourceId) -> (Vec<u8>, String) {
    let (pg, cur) = p.read_cursor(s, 0, 256, None).unwrap();
    assert_eq!((pg.start, pg.end, pg.done), (0, 254, false));
    same!("[0,254)", pg.bytes, t().as_bytes()[..254]);
    (pg.bytes, cur.expect("body continuation"))
}

fn list_all(p: &Handle<'_>, f: &Filter, limit: usize) -> Result<Vec<ListPage>, Error> {
    let mut pages = vec![p.list(f, limit, None)?];
    while let Some(c) = pages.last().unwrap().next.clone() {
        assert!(pages.len() < 64, "listing does not terminate");
        pages.push(p.list(f, limit, Some(&c))?);
    }
    assert!(pages.last().unwrap().done, "listing ended without done");
    Ok(pages)
}
fn rest(p: &Handle<'_>, f: &Filter, mut cursor: String) -> Result<Vec<ListPage>, Error> {
    let mut out = Vec::new();
    loop {
        let pg = p.list(f, 1, Some(&cursor))?;
        let next = pg.next.clone();
        out.push(pg);
        match next {
            Some(c) => cursor = c,
            None => break,
        }
        assert!(out.len() < 64, "continuation does not terminate");
    }
    assert!(out.last().unwrap().done, "continuation ended without done");
    Ok(out)
}
fn srcs(pages: &[ListPage]) -> Vec<SourceId> {
    pages
        .iter()
        .flat_map(|p| p.members.iter().map(|m| m.source.clone()))
        .collect()
}
/// First page (limit 1) of a three-member listing, and its continuation.
fn list_cursor(p: &Handle<'_>, f: &Filter, first: &SourceId) -> String {
    let pg = p.list(f, 1, None).unwrap();
    assert_eq!(
        (srcs(std::slice::from_ref(&pg)), pg.total, pg.done),
        (vec![first.clone()], 3, false)
    );
    pg.next.expect("list continuation")
}
/// Nothing identifying the hidden source appears.
fn no_leak(pages: &[ListPage], hidden: &SourceId, text: &str) {
    let d = sha(text.as_bytes());
    for m in pages.iter().flat_map(|p| &p.members) {
        assert!(
            &m.source != hidden && m.digest != d,
            "hidden member leaked at event {}",
            m.event_seq
        );
    }
}

fn tamper(token: &str) -> String {
    let mut b = token.as_bytes().to_vec();
    let i = b.len() / 2;
    b[i] = if b[i] == b'A' { b'B' } else { b'A' };
    String::from_utf8(b).expect("ASCII token")
}

/// CAS object of `bytes` in domain `dir`, present and intact before damage.
fn object(dir: &Path, bytes: &[u8]) -> PathBuf {
    let p = dir.join("objects").join(sha(bytes));
    assert!(
        p.symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64),
        "CAS object present"
    );
    p
}
/// Replaces a file, keeping its permission bits.
fn rewrite(path: &Path, bytes: &[u8]) {
    let mode = fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777;
    fs::remove_file(path).unwrap();
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(path)
        .and_then(|mut f| f.write_all(bytes))
        .unwrap();
}
/// Damages one object file of a disposable domain or backup.
fn damage(path: &Path, how: &str, ws: &Path) {
    let mut bytes = fs::read(path).unwrap();
    match how {
        "missing" => fs::remove_file(path).unwrap(),
        "link" => {
            let target = ws.join(format!("link-target-{}", nanos()));
            fs::write(&target, &bytes).unwrap();
            fs::set_permissions(&target, fs::Permissions::from_mode(0o400)).unwrap();
            fs::remove_file(path).unwrap();
            std::os::unix::fs::symlink(&target, path).unwrap();
        }
        "short" => rewrite(path, &bytes[..bytes.len() - 1]),
        "long" => {
            bytes.push(b'A');
            rewrite(path, &bytes)
        }
        "flip" => {
            bytes[0] ^= 1;
            rewrite(path, &bytes)
        }
        other => panic!("unknown damage {other}"),
    }
}

// ------------------------------------------------------- SIGKILL children

const CHILD: &str = "WP04B_CHILD";
const CHILD_DIR: &str = "WP04B_DIR";
const CHILD_CUT: &str = "WP04B_CUT";
const CHILD_NONCE: &str = "WP04B_NONCE";
const HIT: &str = "WP04B-CUT-HIT ";

fn libtest(name: &str) -> String {
    let module = module_path!()
        .split_once("::")
        .map_or(module_path!(), |(_, m)| m);
    format!("{module}::{name}")
}

fn child_env(name: &str) -> Option<(PathBuf, String)> {
    (std::env::var(CHILD).ok()? == libtest(name)).then(|| {
        (
            std::env::var(CHILD_DIR).unwrap().into(),
            std::env::var(CHILD_CUT).unwrap(),
        )
    })
}

struct ChildGuard {
    child: Child,
    // Held outside `Child` so `Child::wait()` never closes stdin before SIGKILL takes effect.
    _stdin: Option<ChildStdin>,
    reaped: bool,
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.child.kill();
            let _ = self.child.wait();
            self.reaped = true;
        }
    }
}

/// Emits the cut-hit witness and blocks until SIGKILL (exits if the parent goes).
fn park(detail: Value) -> ! {
    let w = json!({ "nonce": std::env::var(CHILD_NONCE).unwrap_or_default(), "pid": std::process::id(), "detail": detail });
    {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "\n{HIT}{w}");
        let _ = out.flush();
    }
    let mut buf = [0u8; 8];
    loop {
        match std::io::stdin().read(&mut buf) {
            Ok(0) => std::process::exit(86),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => std::process::exit(86),
        }
    }
}

/// Spawns this test as a child at `cut`, waits for its witness (no sleeps),
/// SIGKILLs it and checks signal 9. The domain must be closed here.
fn kill_at(r: &Run, dir: &Path, cut: &str) -> Value {
    let nonce = format!("{}-{}", std::process::id(), nanos());
    let name = libtest(r.name);
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, &name)
        .env(CHILD_DIR, dir)
        .env(CHILD_CUT, cut)
        .env(CHILD_NONCE, &nonce)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take();
    let out = child.stdout.take().unwrap();
    let mut guard = ChildGuard {
        child,
        _stdin: stdin,
        reaped: false,
    };
    let pid = guard.child.id();
    let (tx, rx) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(w) = line.strip_prefix(HIT) {
                let _ = tx.send(w.to_owned());
            }
        }
    });
    let cutoff = std::env::var("WP04_CUTOFF_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(120);
    let got = rx.recv_timeout(Duration::from_secs(cutoff));
    let (parked, status) = match guard.child.try_wait().expect("poll child state") {
        None => {
            guard.child.kill().expect("SIGKILL parked child");
            let status = guard.child.wait().expect("reap killed child");
            guard.reaped = true;
            (true, status)
        }
        Some(status) => {
            guard.reaped = true;
            (false, status)
        }
    };
    let _ = reader.join();
    let Ok(line) = got else {
        panic!("UNKNOWN: no cut-hit at {cut} before the {cutoff}s cutoff (status {status:?})")
    };
    let w: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(
        (w["nonce"].as_str(), w["pid"].as_u64(), parked),
        (Some(nonce.as_str()), Some(u64::from(pid)), true),
        "cut-hit witness belongs to this parked child"
    );
    assert_eq!(
        (status.signal(), status.code()),
        (Some(9), None),
        "terminated by SIGKILL"
    );
    r.note(
        "cut_hit",
        json!({ "cut": cut, "witness": w, "signal": status.signal() }),
    );
    w
}

fn pair() -> Vec<Entry> {
    ["first of pair", "second of pair"]
        .map(|t| Entry {
            correlation: Some("pair".into()),
            ..Entry::main(t)
        })
        .to_vec()
}

/// Child for b11 cuts: a fresh process appends the two-event group under K2.
fn child_events(dir: &Path, cut: &str) {
    let creds = read_creds(dir);
    let store = Store::open(dir).unwrap();
    let cut = cut.to_owned();
    crate::probe::on_boundary(move |stage, key| {
        if stage == cut {
            park(json!({ "stage": stage, "key": key }))
        }
    });
    let res = store.append_events(&creds.p, K2, &pair());
    eprintln!("cut not reached; ok={}", res.is_ok());
}

/// Child for b08 cuts: a reader delivers [0,254) (and [254,510) for
/// after_page), keeps its continuation and is killed at the client cut.
fn child_reader(dir: &Path, cut: &str) {
    let creds = read_creds(dir);
    let store = Store::open(dir).unwrap();
    let p = store.authenticate(&creds.p).unwrap();
    let s = p.receipt(C).unwrap().unwrap().source_id;
    let (mut off, mut cur, mut pages) = (0, None::<String>, Vec::new());
    for _ in 0..if cut == "after_page" { 2 } else { 1 } {
        let (pg, next) = p.read_cursor(&s, off, 256, cur.as_deref()).unwrap();
        pages.push(json!({ "start": pg.start, "end": pg.end, "sha256": sha(&pg.bytes) }));
        (off, cur) = (pg.end, next);
    }
    park(json!({ "cut": cut, "pages": pages, "cursor": cur }))
}

// ============================================================ b01 · b36

case!(
    t06_01_utf8_offsets_b01_log_read_binary_fragment_extra_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        // Binary has no character boundaries: an odd interior slice is exact.
        let pg = f.p.read_binary(&f.s, 255, 3).unwrap();
        assert_eq!(
            (pg.start, pg.end, pg.length, pg.done, pg.next),
            (255, 258, x().len(), false, Some(258))
        );
        same!("X[255,258)", pg.bytes, x()[255..258]);
        let spans = assemble("X", x(), |o| f.p.read_binary(&f.s, o, CAP));
        assert!(
            spans.len() <= 17 && nonempty(&spans).len() == 16,
            "X in 16 full pages: {spans:?}"
        );
        fails!(f.p.read_binary(&f.s, x().len() + 1, 1), Error::Range);
        fails!(f.q.read_binary(&f.s, 0, CAP), Error::Denied);
        unchanged(&store, &s0, "binary reads");
        r.note(
            "binary_fragment",
            json!({ "pages": spans.len(), "sha256": sha(x()) }),
        );
    }
);

/// b36: an authorized ASCII object longer than two caps, read from 0 with `max`.
fn capped(r: &Run, max: usize) -> Result<Page, Error> {
    let (_dir, store, creds) = r.domain("d");
    let p = store.authenticate(&creds.p).unwrap();
    let text = long_text();
    let s = p.append(C, &text, None).unwrap().source_id;
    let s0 = store.status().unwrap();
    let res = p.read(&s, 0, max);
    unchanged(&store, &s0, "capped read");
    if let Ok(pg) = &res {
        assert_eq!(
            (pg.start, pg.length, pg.next),
            (0, text.len(), Some(pg.end))
        );
        same!("prefix", pg.bytes, text.as_bytes()[..pg.end]);
    }
    r.note("cap", json!({ "max": max, "end": res.as_ref().ok().map(|p| p.end), "err": res.as_ref().err().map(|e| format!("{e:?}")) }));
    res
}

case!(
    t06_01_utf8_offsets_b36_log_read_cap_minus_none_c_normal_wp04,
    |r| {
        assert_eq!(capped(&r, CAP - 1).unwrap().end, CAP - 1);
    }
);
case!(
    t06_01_utf8_offsets_b36_log_read_cap_exact_none_c_normal_wp04,
    |r| {
        assert_eq!(capped(&r, CAP).unwrap().end, CAP);
    }
);
case!(
    t06_01_utf8_offsets_b36_log_read_cap_plus_none_c_normal_wp04,
    |r| {
        // Either contract is allowed: limit to the cap, or reject; recorded above.
        match capped(&r, CAP + 1) {
            Ok(pg) => assert_eq!(pg.end, CAP, "excess limited to the cap"),
            Err(e) => assert_eq!(e, Error::Invalid),
        }
    }
);
case!(
    t06_01_utf8_offsets_b36_log_read_format_allowed_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let pg = f.p.read_binary(&f.s, 0, CAP).unwrap();
        assert_eq!(
            (pg.start, pg.end, pg.length, pg.digest),
            (0, CAP, x().len(), sha(x()))
        );
        same!("X[0,cap)", pg.bytes, x()[..CAP]);
        fails!(f.p.read_binary(&f.s, 0, CAP + 1), Error::Invalid);
        fails!(f.p.read_binary(&f.s, 0, 0), Error::Invalid);
    }
);
case!(
    t06_01_utf8_offsets_b36_log_read_format_denied_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        // su has a UTF-8 text original only: no binary chunk format to deliver.
        let e = refused(
            "binary chunk of a text-only source",
            f.p.read_binary(&f.su, 0, 16),
        );
        r.note("format_denied", json!({ "error": format!("{e:?}") }));
        unchanged(&store, &s0, "format denial");
        same!(
            "text route still serves u",
            whole(&f.p, &f.su).unwrap(),
            u()
        );
    }
);

// ================================================================= b02

/// Appends a derivative citing `sp` (a range of T). On success checks one
/// commit, the provenance edge and that the range reads back from s; on
/// rejection checks that nothing changed.
fn cite(
    store: &Store,
    creds: &Credentials,
    p: &Handle<'_>,
    key: &str,
    sp: Span,
) -> Result<Member, Error> {
    let s0 = store.status().unwrap();
    let entry = Entry {
        dependencies: vec![sp.clone()],
        ..Entry::main("derivative citing T")
    };
    let rc = match store.append_events(&creds.p, key, &[entry]) {
        Ok(rc) => rc,
        Err(e) => {
            unchanged(store, &s0, "rejected reference");
            assert_eq!(p.receipt(key).unwrap(), None);
            return Err(e);
        }
    };
    assert_eq!(delta(&s0, &store.status().unwrap()), [1, 1, 1, 1]);
    let m = member(p, rc.event_seq).expect("derivative listed");
    assert_eq!(m.dependencies, vec![sp.clone()], "provenance edge");
    let pg = p.read(&sp.source, sp.start, sp.end - sp.start).unwrap();
    assert_eq!((pg.start, pg.end), (sp.start, sp.end), "provable coverage");
    same!("cited range", pg.bytes, t().as_bytes()[sp.start..sp.end]);
    Ok(m)
}

fn b02(r: &Run, make: impl FnOnce(&SourceId) -> Span) -> Result<Member, Error> {
    let (_dir, store, creds) = r.domain("d");
    let f = load(&store, &creds);
    let sp = make(&f.s);
    let res = cite(&store, &creds, &f.p, "derived", sp.clone());
    r.note(
        "cite",
        json!({ "span": sp, "err": res.as_ref().err().map(|e| format!("{e:?}")) }),
    );
    res
}

case!(
    t06_01_utf8_offsets_b02_append_span_valid_none_c_normal_wp04,
    |r| {
        b02(&r, |s| span(s, 254, 257)).unwrap();
    }
);
case!(
    t06_01_utf8_offsets_b02_append_span_reversed_none_c_normal_wp04,
    |r| {
        fails!(b02(&r, |s| span(s, 257, 254)), Error::Invalid);
    }
);
case!(
    t06_01_utf8_offsets_b02_append_span_past_end_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        fails!(
            cite(&store, &creds, &f.p, "past", span(&f.s, 254, 601)),
            Error::Invalid
        );
        // Endpoint edges: an interior UTF-8 endpoint is invalid, 600 is the last valid one.
        fails!(
            cite(&store, &creds, &f.p, "mid", span(&f.s, 255, 257)),
            Error::Invalid
        );
        cite(&store, &creds, &f.p, "edge", span(&f.s, 254, T_LEN)).unwrap();
    }
);
case!(
    t06_01_utf8_offsets_b02_append_span_empty_none_c_normal_wp04,
    |r| {
        // Supplied API: spans must be nonempty, so [254,254) proves no body read.
        fails!(b02(&r, |s| span(s, 254, 254)), Error::Invalid);
    }
);
case!(
    t06_01_utf8_offsets_b02_append_span_full_none_c_normal_wp04,
    |r| {
        b02(&r, |s| span(s, 0, T_LEN)).unwrap();
    }
);
case!(
    t06_01_utf8_offsets_b02_append_source_missing_none_c_normal_wp04,
    |r| {
        fails!(
            b02(&r, |_| span(&SourceId("absent-source".into()), 0, 3)),
            Error::Denied | Error::Invalid
        );
    }
);
case!(
    t06_01_utf8_offsets_b02_append_rev_wrong_none_c_normal_wp04,
    |r| {
        fails!(
            b02(&r, |s| Span {
                rev: 2,
                ..span(s, 254, 257)
            }),
            Error::Conflict | Error::Invalid
        );
    }
);
case!(
    t06_01_utf8_offsets_b02_append_source_cross_domain_none_c_normal_wp04,
    |r| {
        let (_e, store_e, ce) = r.domain("e");
        let se = store_e
            .authenticate(&ce.p)
            .unwrap()
            .append(C, t(), None)
            .unwrap()
            .source_id;
        // Same bytes and range in e; only the domain of the cited source differs.
        fails!(
            b02(&r, |_| span(&se, 254, 257)),
            Error::Denied | Error::Invalid
        );
    }
);

// ================================================================= b03

fn progress(r: &Run, (s, e, d, n, rr): (usize, usize, bool, Option<usize>, bool), ok: bool) {
    let got = check_progress(s, e, d, n, rr);
    r.note(
        "progress",
        json!({ "start": s, "end": e, "done": d, "next": n, "reread": rr, "ok": got.is_ok() }),
    );
    assert_eq!(
        got,
        if ok { Ok(()) } else { Err(Error::NoProgress) },
        "check_progress({s},{e},{d},{n:?},{rr})"
    );
}

case!(
    t06_02_empty_progress_b03_log_list_empty_next_none_c_normal_wp04,
    |r| {
        progress(&r, (5, 5, false, Some(6), false), true);
        // Real listing: every production page passes the same check and ends done.
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let ids = group(&store, &creds, false);
        let pages = list_all(&p, &by("g"), 1).unwrap();
        for pg in &pages {
            check_progress(
                pg.start,
                pg.end,
                pg.done,
                pg.next.as_ref().map(|_| pg.end),
                false,
            )
            .unwrap();
        }
        assert_eq!(srcs(&pages), ids);
    }
);
case!(
    t06_02_empty_progress_b03_log_list_empty_stuck_none_c_normal_wp04,
    |r| {
        progress(&r, (5, 5, false, Some(5), false), false);
    }
);
case!(
    t06_02_empty_progress_b03_log_list_empty_done_none_c_normal_wp04,
    |r| {
        progress(&r, (5, 5, true, None, false), true);
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let pg = f.p.list(&by("nothing"), 20, None).unwrap();
        assert_eq!(
            (
                pg.members.len(),
                pg.total,
                pg.start == pg.end,
                pg.done,
                pg.next.is_some()
            ),
            (0, 0, true, true, false)
        );
        check_progress(pg.start, pg.end, pg.done, None, false).unwrap();
    }
);
case!(
    t06_02_empty_progress_b03_log_list_empty_no_next_none_c_normal_wp04,
    |r| {
        progress(&r, (5, 5, false, None, false), false);
    }
);
case!(
    t06_02_empty_progress_b03_log_list_done_with_next_none_c_normal_wp04,
    |r| {
        progress(&r, (5, 5, true, Some(6), false), false);
    }
);
case!(
    t06_02_empty_progress_b03_log_list_backwards_none_c_normal_wp04,
    |r| {
        progress(&r, (5, 9, false, Some(4), false), false);
    }
);
case!(
    t06_02_empty_progress_b03_log_list_repeat_nonempty_none_c_normal_wp04,
    |r| {
        progress(&r, (5, 9, false, Some(9), false), true);
        progress(&r, (5, 9, false, Some(5), false), false);
    }
);
case!(
    t06_02_empty_progress_b03_log_list_explicit_reread_none_c_normal_wp04,
    |r| {
        progress(&r, (5, 5, false, Some(5), true), true);
        // A real explicit reread returns the same page and counts once in the union.
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let ids = group(&store, &creds, false);
        let (a, b) = (
            p.list(&by("g"), 1, None).unwrap(),
            p.list(&by("g"), 1, None).unwrap(),
        );
        assert_eq!(
            (&a.members, &a.page_digest, a.start, a.end),
            (&b.members, &b.page_digest, b.start, b.end)
        );
        let mut seen = srcs(&[a, b]);
        seen.dedup();
        assert_eq!(seen, ids[..1]);
    }
);

// ================================================================= b04

/// Three grouped members; returns their sources and the cursor after [g0].
fn b04_start(store: &Store, creds: &Credentials, p: &Handle<'_>) -> (Vec<SourceId>, String) {
    let ids = group(store, creds, false);
    let c = list_cursor(p, &by("g"), &ids[0]);
    (ids, c)
}
/// The continuation must be refused; a fresh snapshot rebuilds the set.
fn resync_then_fresh(p: &Handle<'_>, res: Result<ListPage, Error>, ids: &[SourceId]) {
    fails!(res, Error::ResyncRequired);
    let pages = list_all(p, &by("g"), 1).unwrap();
    assert_eq!(
        (srcs(&pages), pages[0].total),
        (ids.to_vec(), 3),
        "fresh snapshot from the start"
    );
}

case!(
    t06_03_cursor_binding_b04_log_list_valid_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let (ids, c) = b04_start(&store, &creds, &p);
        let pages = rest(&p, &by("g"), c.clone()).unwrap();
        assert_eq!(srcs(&pages), ids[1..]);
        // The same valid cursor is reusable.
        assert_eq!(srcs(&rest(&p, &by("g"), c).unwrap()), ids[1..]);
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_domain_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let ids = group(&store, &creds, false);
        let (_e, store_e, ce) = r.domain("e");
        let pe = store_e.authenticate(&ce.p).unwrap();
        let (_, ce_cursor) = b04_start(&store_e, &ce, &pe);
        resync_then_fresh(&p, p.list(&by("g"), 1, Some(&ce_cursor)), &ids);
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_grant_rev_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (ids, c) = b04_start(&store, &creds, &f.p);
        let r1 = f.g.set_read(&f.su, false).unwrap();
        let r2 = f.g.set_read(&f.su, true).unwrap();
        assert!(
            r2 > r1,
            "grant revision advanced; access to the group never changed"
        );
        resync_then_fresh(&f.p, f.p.list(&by("g"), 1, Some(&c)), &ids);
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_visibility_epoch_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let w = withdrawer(&store, &f.g, &f.su);
        let (ids, c) = b04_start(&store, &creds, &f.p);
        let g0 = store.status().unwrap().grant_revision;
        w.withdraw("w", &f.su, 1, REASON).unwrap();
        assert_eq!(
            store.status().unwrap().grant_revision,
            g0,
            "withdrawal changes visibility only"
        );
        resync_then_fresh(&f.p, f.p.list(&by("g"), 1, Some(&c)), &ids);
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_filter_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let (ids, c) = b04_start(&store, &creds, &p);
        // Same members under a different filter value.
        let other = Filter {
            stream: Some(Stream::Main),
            ..by("g")
        };
        assert_eq!(srcs(&list_all(&p, &other, 1).unwrap()), ids);
        resync_then_fresh(&p, p.list(&other, 1, Some(&c)), &ids);
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_snapshot_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let ids = group(&store, &creds, false);
        let m = p.freeze(&by("g"), 3, Duration::from_secs(30)).unwrap();
        let mc = p
            .manifest_list(&m, 1, None)
            .unwrap()
            .next
            .expect("manifest continuation");
        resync_then_fresh(&p, p.list(&by("g"), 1, Some(&mc)), &ids);
    }
);
/// Copies a closed disposable domain directory to construct a genuine fork
/// with identical domain identity and HMAC secret (no SQL writes).
fn copy_dir(src: &Path, dst: &Path) {
    let mode = fs::symlink_metadata(src).unwrap().permissions().mode() & 0o7777;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(mode)
        .create(dst)
        .unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&from).unwrap();
        if meta.is_dir() {
            copy_dir(&from, &to);
        } else {
            fs::copy(&from, &to).unwrap();
            fs::set_permissions(
                &to,
                fs::Permissions::from_mode(meta.permissions().mode() & 0o7777),
            )
            .unwrap();
        }
    }
}

fn main_scope(p: &Handle<'_>, m: &Member) -> ManifestScope {
    ManifestScope {
        binding: p.binding().unwrap(),
        stream: Stream::Main,
        session: m.session.clone(),
        residency: 1,
    }
}

fn manifest_item(m: &Member, projection: Option<Projection>) -> ManifestItem {
    ManifestItem {
        event_seq: m.event_seq,
        source: m.source.clone(),
        rev: 1,
        projection,
    }
}

case!(
    t06_03_cursor_binding_b04_log_list_tamper_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let (ids, c) = b04_start(&store, &creds, &p);
        resync_then_fresh(&p, p.list(&by("g"), 1, Some(&tamper(&c))), &ids);
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_upper_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let ids = group(&store, &creds, false);
        let p1 = p.list(&by("g"), 1, None).unwrap();
        let (u1, c1) = (p1.upper, p1.next.clone().expect("c1"));
        let m1 = p.freeze(&by("g"), 3, Duration::from_secs(30)).unwrap();
        let mc1 = p.manifest_list(&m1, 1, None).unwrap().next.expect("mc1");
        // Append a 4th correlated member, advancing upper.
        let g3 = store
            .append_events(
                &creds.p,
                "g3",
                &[Entry {
                    correlation: Some("g".into()),
                    ..Entry::main("delta member")
                }],
            )
            .unwrap()
            .source_id;
        let m2 = p.freeze(&by("g"), 4, Duration::from_secs(30)).unwrap();
        let mc2 = p.manifest_list(&m2, 1, None).unwrap().next.expect("mc2");
        // Old cursor stays pinned to u1 (3 members); fresh listing sees u2 (4).
        let tail = rest(&p, &by("g"), c1).unwrap();
        assert_eq!(srcs(&tail), ids[1..]);
        assert!(tail.iter().all(|pg| pg.upper == u1 && pg.total == 3));
        let fresh = list_all(&p, &by("g"), 1).unwrap();
        assert!(fresh[0].upper > u1 && fresh[0].total == 4 && srcs(&fresh).contains(&g3));
        // Swapping cursors across legal independent manifests with different uppers fails.
        fails!(p.manifest_list(&m1, 1, Some(&mc2)), Error::ResyncRequired);
        fails!(p.manifest_list(&m2, 1, Some(&mc1)), Error::ResyncRequired);
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_last_key_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let _ids = group(&store, &creds, false);
        let ms: Vec<Member> = list_all(&p, &by("g"), 10)
            .unwrap()
            .into_iter()
            .flat_map(|pg| pg.members)
            .collect();
        let scope = main_scope(&p, &ms[0]);
        // Two legal independent manifests over the exact same 3 members in distinct order.
        let items_a: Vec<ManifestItem> = ms.iter().map(|m| manifest_item(m, None)).collect();
        let items_b = vec![
            manifest_item(&ms[1], None),
            manifest_item(&ms[0], None),
            manifest_item(&ms[2], None),
        ];
        let ma = store
            .freeze_ordered(
                &creds.p,
                &scope,
                &scope,
                &items_a,
                3,
                Duration::from_secs(30),
            )
            .unwrap();
        let mb = store
            .freeze_ordered(
                &creds.p,
                &scope,
                &scope,
                &items_b,
                3,
                Duration::from_secs(30),
            )
            .unwrap();
        let a0 = p.manifest_list(&ma, 1, None).unwrap();
        let b0 = p.manifest_list(&mb, 1, None).unwrap();
        let ca = a0.next.clone().expect("ca");
        let cb = b0.next.clone().expect("cb");
        // Cross-manifest continuation (mismatched order/last_key) is rejected.
        fails!(p.manifest_list(&ma, 1, Some(&cb)), Error::ResyncRequired);
        fails!(p.manifest_list(&mb, 1, Some(&ca)), Error::ResyncRequired);
        // Each manifest's own continuation succeeds and passes verify_manifest_pages.
        let a1 = p.manifest_list(&ma, 1, Some(&ca)).unwrap();
        let a2 = p.manifest_list(&ma, 1, a1.next.as_deref()).unwrap();
        let b1 = p.manifest_list(&mb, 1, Some(&cb)).unwrap();
        let b2 = p.manifest_list(&mb, 1, b1.next.as_deref()).unwrap();
        p.verify_manifest_pages(&ma, &[a0.clone(), a1.clone(), a2.clone()])
            .unwrap();
        p.verify_manifest_pages(&mb, &[b0, b1.clone(), b2.clone()])
            .unwrap();
        fails!(
            p.verify_manifest_pages(&ma, &[a0, b1, a2]),
            Error::ResyncRequired
        );
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_expired_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (ids, c) = b04_start(&store, &creds, &f.p);
        // Control: valid 60s deadline continues normally.
        let live = f.p.limit_cursor(&c, Duration::from_secs(60)).unwrap();
        assert_eq!(srcs(&rest(&f.p, &by("g"), live).unwrap()), ids[1..]);
        // Immediately expired cursor is rejected with ResyncRequired; stored data stays intact.
        let expired = f.p.limit_cursor(&c, Duration::ZERO).unwrap();
        resync_then_fresh(&f.p, f.p.list(&by("g"), 1, Some(&expired)), &ids);
        // Lost authorization stays distinct (Denied), not ResyncRequired.
        f.g.set_read(&ids[1], false).unwrap();
        fails!(f.p.list(&by("g"), 1, Some(&c)), Error::Denied);
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_fork_none_c_normal_wp04,
    |r| {
        let (dir, store, creds) = r.domain("d");
        let _ids = group(&store, &creds, false);
        store.checkpoint().unwrap();
        drop(store);
        let fork_dir = r.path("d-fork");
        copy_dir(&dir, &fork_dir);
        // Diverge d and d-fork at the exact same next event_seq with identical identity/secret.
        let store_a = Store::open(&dir).unwrap();
        let pa = store_a.authenticate(&creds.p).unwrap();
        store_a
            .append_events(
                &creds.p,
                "branch-a",
                &[Entry {
                    correlation: Some("g".into()),
                    ..Entry::main("branch A text")
                }],
            )
            .unwrap();
        let ca = pa.list(&by("g"), 1, None).unwrap().next.expect("ca");
        let ma = pa.freeze(&by("g"), 4, Duration::from_secs(30)).unwrap();
        drop(store_a);
        let store_b = Store::open(&fork_dir).unwrap();
        let pb = store_b.authenticate(&creds.p).unwrap();
        store_b
            .append_events(
                &creds.p,
                "branch-b",
                &[Entry {
                    correlation: Some("g".into()),
                    ..Entry::main("branch B text")
                }],
            )
            .unwrap();
        fails!(pb.list(&by("g"), 1, Some(&ca)), Error::ResyncRequired);
        fails!(pb.manifest_list(&ma, 1, None), Error::ResyncRequired);
        assert_eq!(list_all(&pb, &by("g"), 1).unwrap()[0].total, 4);
    }
);

/// Isolated internal check: verifies trusted view.subject() matches p.binding(),
/// confirms the genuine token passes verified_payload, then alters exactly one
/// subject component on the original authorized view and expects ResyncRequired.
fn check_subject_binding(r: &Run, p: &Handle<'_>, purpose: &str, raw: &str, field: &str) {
    let view = p.store.io.view(&p.actor).unwrap();
    let binding = p.binding().unwrap();
    assert_eq!(
        (
            view.identity.domain_id.as_str(),
            view.identity.restore_epoch,
            view.identity.takeover_id.as_str(),
            view.principal.as_str(),
            view.subject().role,
        ),
        (
            binding.domain_id.as_str(),
            binding.restore_epoch,
            binding.takeover_id.as_str(),
            binding.principal.as_str(),
            "owner",
        ),
        "trusted view.subject() matches binding"
    );
    assert!(
        view.verified_payload(view.subject(), purpose, raw).is_ok(),
        "unaltered {purpose} token accepted"
    );
    match field {
        "restore_epoch" => {
            let alt_id = crate::types::Identity {
                restore_epoch: view.identity.restore_epoch + 1,
                ..view.identity.clone()
            };
            let bad = crate::log::CursorSubject {
                identity: &alt_id,
                ..view.subject()
            };
            fails!(
                view.verified_payload(bad, purpose, raw),
                Error::ResyncRequired
            );
        }
        "takeover_id" => {
            let (_e, store_e, ce) = r.domain("e");
            let eb = store_e.authenticate(&ce.p).unwrap().binding().unwrap();
            assert_ne!(
                eb.takeover_id, view.identity.takeover_id,
                "distinct takeover_id"
            );
            let alt_id = crate::types::Identity {
                takeover_id: eb.takeover_id,
                ..view.identity.clone()
            };
            let bad = crate::log::CursorSubject {
                identity: &alt_id,
                ..view.subject()
            };
            fails!(
                view.verified_payload(bad, purpose, raw),
                Error::ResyncRequired
            );
        }
        "principal" => {
            let (_e, store_e, ce) = r.domain("e");
            let eb = store_e.authenticate(&ce.p).unwrap().binding().unwrap();
            assert_ne!(eb.principal, view.principal, "distinct owner principal");
            let bad = crate::log::CursorSubject {
                principal: &eb.principal,
                ..view.subject()
            };
            fails!(
                view.verified_payload(bad, purpose, raw),
                Error::ResyncRequired
            );
        }
        "role" => {
            let bad = crate::log::CursorSubject {
                role: "manage_read",
                ..view.subject()
            };
            fails!(
                view.verified_payload(bad, purpose, raw),
                Error::ResyncRequired
            );
        }
        other => panic!("unknown subject field {other}"),
    }
}

fn b04_subject_check(r: &Run, field: &str) {
    let (_dir, store, creds) = r.domain("d");
    let f = load(&store, &creds);
    let (ids, c) = b04_start(&store, &creds, &f.p);
    let s0 = store.status().unwrap();
    check_subject_binding(r, &f.p, "history", &c, field);
    unchanged(&store, &s0, field);
    assert_eq!(
        srcs(&rest(&f.p, &by("g"), c).unwrap()),
        ids[1..],
        "original path still resumes"
    );
    assert_eq!(
        srcs(&list_all(&f.p, &by("g"), 1).unwrap()),
        ids,
        "fresh recovery works"
    );
    same!("u still reads", whole(&f.p, &f.su).unwrap(), u());
    fails!(f.q.list(&by("g"), 1, None), Error::Denied);
    r.note(
        "subject_binding",
        json!({ "route": "history", "field": field, "result": "ResyncRequired" }),
    );
}

case!(
    t06_03_cursor_binding_b04_log_list_restore_epoch_none_c_normal_wp04,
    |r| {
        b04_subject_check(&r, "restore_epoch");
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_takeover_id_none_c_normal_wp04,
    |r| {
        b04_subject_check(&r, "takeover_id");
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_principal_none_c_normal_wp04,
    |r| {
        b04_subject_check(&r, "principal");
    }
);
case!(
    t06_03_cursor_binding_b04_log_list_role_none_c_normal_wp04,
    |r| {
        b04_subject_check(&r, "role");
    }
);

// ================================================================= b05

/// The continuation at 254 must be refused; a fresh query reads the same range.
fn body_resync(p: &Handle<'_>, s: &SourceId, res: Result<(Page, Option<String>), Error>) {
    fails!(res, Error::ResyncRequired);
    let pg = p.read(s, 254, 256).unwrap();
    same!("fresh [254,510)", pg.bytes, t().as_bytes()[254..510]);
}

case!(
    t06_03_cursor_binding_b05_log_read_valid_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (head, c) = body_cursor(&f.p, &f.s);
        let tail = resume(&f.p, &f.s, 254, Some(c)).unwrap();
        same!("union", [head, tail].concat(), t());
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_domain_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (_, c) = body_cursor(&f.p, &f.s);
        // e holds the same source_id (forced collision), bytes and offset.
        let (_e, store_e, ce) = r.domain("e");
        crate::probe::next_source(&f.s);
        let pe = store_e.authenticate(&ce.p).unwrap();
        assert_eq!(
            pe.append(C, t(), None).unwrap().source_id,
            f.s,
            "forced source id"
        );
        body_resync(&pe, &f.s, pe.read_cursor(&f.s, 254, 256, Some(&c)));
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_grant_rev_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (_, c) = body_cursor(&f.p, &f.s);
        f.g.set_read(&f.s, false).unwrap();
        f.g.set_read(&f.s, true).unwrap();
        body_resync(&f.p, &f.s, f.p.read_cursor(&f.s, 254, 256, Some(&c)));
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_visibility_epoch_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let w = withdrawer(&store, &f.g, &f.su);
        let (_, c) = body_cursor(&f.p, &f.s);
        w.withdraw("w", &f.su, 1, REASON).unwrap();
        body_resync(&f.p, &f.s, f.p.read_cursor(&f.s, 254, 256, Some(&c)));
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_source_id_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s2 = f.p.append(K2, t(), None).unwrap().source_id;
        let (_, c) = body_cursor(&f.p, &f.s);
        // Identical bytes under another source_id cannot continue this body.
        body_resync(&f.p, &s2, f.p.read_cursor(&s2, 254, 256, Some(&c)));
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_offset_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (_, c) = body_cursor(&f.p, &f.s);
        // 257 is a valid boundary; only the cursor's next byte differs.
        body_resync(&f.p, &f.s, f.p.read_cursor(&f.s, 257, 256, Some(&c)));
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_tamper_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (_, c) = body_cursor(&f.p, &f.s);
        body_resync(
            &f.p,
            &f.s,
            f.p.read_cursor(&f.s, 254, 256, Some(&tamper(&c))),
        );
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_upper_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let m1 = f.p.freeze(&only(&f.s), 1, Duration::from_secs(30)).unwrap();
        let (_, mc1) = f.p.read_manifest(&m1, &f.s, 0, 256, None).unwrap();
        let mc1 = mc1.expect("mc1");
        f.p.append(K2, "newer event advancing upper", None).unwrap();
        let m2 = f.p.freeze(&only(&f.s), 1, Duration::from_secs(30)).unwrap();
        let (_, mc2) = f.p.read_manifest(&m2, &f.s, 0, 256, None).unwrap();
        let mc2 = mc2.expect("mc2");
        // Manifest-bound body cursors from different uppers cannot swap.
        body_resync(
            &f.p,
            &f.s,
            f.p.read_manifest(&m1, &f.s, 254, 256, Some(&mc2)),
        );
        body_resync(
            &f.p,
            &f.s,
            f.p.read_manifest(&m2, &f.s, 254, 256, Some(&mc1)),
        );
        // Each valid cursor still finishes T.
        let (pg, _) = f.p.read_manifest(&m1, &f.s, 254, 256, Some(&mc1)).unwrap();
        same!("m1 [254,510)", pg.bytes, t().as_bytes()[254..510]);
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_expired_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (head, c) = body_cursor(&f.p, &f.s);
        let live = f.p.limit_cursor(&c, Duration::from_secs(60)).unwrap();
        same!(
            "live union",
            [head, resume(&f.p, &f.s, 254, Some(live)).unwrap()].concat(),
            t()
        );
        let expired = f.p.limit_cursor(&c, Duration::ZERO).unwrap();
        body_resync(&f.p, &f.s, f.p.read_cursor(&f.s, 254, 256, Some(&expired)));
        // Lost authorization stays distinct (Denied).
        f.g.set_read(&f.s, false).unwrap();
        fails!(f.p.read_cursor(&f.s, 254, 256, Some(&c)), Error::Denied);
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_body_snapshot_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let m1 = f.p.freeze(&only(&f.s), 1, Duration::from_secs(30)).unwrap();
        let m2 =
            f.p.freeze(&Filter::default(), 4, Duration::from_secs(30))
                .unwrap();
        let (head, mc1) = f.p.read_manifest(&m1, &f.s, 0, 256, None).unwrap();
        let mc1 = mc1.expect("mc1");
        let (_, c) = body_cursor(&f.p, &f.s);
        // Manifest-bound body cursor cannot be used against ordinary history or another manifest.
        body_resync(&f.p, &f.s, f.p.read_cursor(&f.s, 254, 256, Some(&mc1)));
        body_resync(
            &f.p,
            &f.s,
            f.p.read_manifest(&m2, &f.s, 254, 256, Some(&mc1)),
        );
        body_resync(&f.p, &f.s, f.p.read_manifest(&m1, &f.s, 254, 256, Some(&c)));
        // Valid manifest-bound continuation completes T.
        let (pg2, mc2) = f.p.read_manifest(&m1, &f.s, 254, 256, Some(&mc1)).unwrap();
        let (pg3, mc3) =
            f.p.read_manifest(&m1, &f.s, 510, 256, mc2.as_deref())
                .unwrap();
        assert!(pg3.done && mc3.is_none());
        same!(
            "manifest body",
            [head.bytes, pg2.bytes, pg3.bytes].concat(),
            t()
        );
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_fork_none_c_normal_wp04,
    |r| {
        let (dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        p.append("c_u", u(), None).unwrap();
        store.checkpoint().unwrap();
        drop(store);
        let fork_dir = r.path("d-fork");
        copy_dir(&dir, &fork_dir);
        let store_a = Store::open(&dir).unwrap();
        let pa = store_a.authenticate(&creds.p).unwrap();
        let sa = pa.append(C, t(), None).unwrap().source_id;
        let (_, ca) = body_cursor(&pa, &sa);
        drop(store_a);
        // Fork branch installs different bytes under the same source_id at the same upper.
        let store_b = Store::open(&fork_dir).unwrap();
        let pb = store_b.authenticate(&creds.p).unwrap();
        crate::probe::next_source(&sa);
        assert_eq!(pb.append(C, &t_prime(), None).unwrap().source_id, sa);
        fails!(
            pb.read_cursor(&sa, 254, 256, Some(&ca)),
            Error::ResyncRequired
        );
        same!("fork fresh read", whole(&pb, &sa).unwrap(), t_prime());
    }
);

fn b05_subject_check(r: &Run, field: &str) {
    let (_dir, store, creds) = r.domain("d");
    let f = load(&store, &creds);
    let (head, c) = body_cursor(&f.p, &f.s);
    let s0 = store.status().unwrap();
    check_subject_binding(r, &f.p, "body", &c, field);
    unchanged(&store, &s0, field);
    same!(
        "original path still resumes",
        [head, resume(&f.p, &f.s, 254, Some(c)).unwrap()].concat(),
        t()
    );
    same!("fresh recovery works", whole(&f.p, &f.s).unwrap(), t());
    same!("u still reads", whole(&f.p, &f.su).unwrap(), u());
    fails!(f.q.read_cursor(&f.s, 0, 256, None), Error::Denied);
    r.note(
        "subject_binding",
        json!({ "route": "body", "field": field, "result": "ResyncRequired" }),
    );
}

case!(
    t06_03_cursor_binding_b05_log_read_restore_epoch_none_c_normal_wp04,
    |r| {
        b05_subject_check(&r, "restore_epoch");
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_takeover_id_none_c_normal_wp04,
    |r| {
        b05_subject_check(&r, "takeover_id");
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_principal_none_c_normal_wp04,
    |r| {
        b05_subject_check(&r, "principal");
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_role_none_c_normal_wp04,
    |r| {
        b05_subject_check(&r, "role");
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_content_rev_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (head, c) = body_cursor(&f.p, &f.s);
        let s0 = store.status().unwrap();
        let view = f.p.store.io.view(&f.p.actor).unwrap();
        assert!(
            view.resume_body(&c, None, &f.s, 254, 1).is_ok(),
            "content_rev 1 accepted"
        );
        assert_eq!(
            view.resume_body(&c, None, &f.s, 254, 2).err(),
            Some(Error::ResyncRequired),
            "content_rev 2 rejected"
        );
        unchanged(&store, &s0, "content_rev");
        same!(
            "original path still resumes",
            [head, resume(&f.p, &f.s, 254, Some(c)).unwrap()].concat(),
            t()
        );
        same!("fresh recovery works", whole(&f.p, &f.s).unwrap(), t());
        same!("u still reads", whole(&f.p, &f.su).unwrap(), u());
        fails!(f.q.read_cursor(&f.s, 0, 256, None), Error::Denied);
        r.note(
            "content_rev",
            json!({ "expected_rev": 1, "rejected_rev": 2, "result": "ResyncRequired" }),
        );
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_manifest_filter_adjacent_extra_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        // Same single member under two distinct filter selectors produces distinct manifest tokens.
        let m1 = f.p.freeze(&only(&f.s), 1, Duration::from_secs(30)).unwrap();
        let m2 =
            f.p.freeze(
                &Filter {
                    stream: Some(Stream::Main),
                    ..only(&f.s)
                },
                1,
                Duration::from_secs(30),
            )
            .unwrap();
        let (p1, c1) = f.p.read_manifest(&m1, &f.s, 0, 256, None).unwrap();
        let (p2, c2) = f.p.read_manifest(&m2, &f.s, 0, 256, None).unwrap();
        let (c1, c2) = (c1.expect("c1"), c2.expect("c2"));
        body_resync(
            &f.p,
            &f.s,
            f.p.read_manifest(&m1, &f.s, 254, 256, Some(&c2)),
        );
        body_resync(
            &f.p,
            &f.s,
            f.p.read_manifest(&m2, &f.s, 254, 256, Some(&c1)),
        );
        let (t1, _) = f.p.read_manifest(&m1, &f.s, 254, 256, Some(&c1)).unwrap();
        let (t2, _) = f.p.read_manifest(&m2, &f.s, 254, 256, Some(&c2)).unwrap();
        same!(
            "m1 [254,510)",
            [p1.bytes, t1.bytes].concat(),
            t().as_bytes()[..510]
        );
        same!(
            "m2 [254,510)",
            [p2.bytes, t2.bytes].concat(),
            t().as_bytes()[..510]
        );
    }
);
case!(
    t06_03_cursor_binding_b05_log_read_manifest_order_adjacent_extra_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let _ids = group(&store, &creds, false);
        let ms: Vec<Member> = list_all(&p, &by("g"), 10)
            .unwrap()
            .into_iter()
            .flat_map(|pg| pg.members)
            .collect();
        let scope = main_scope(&p, &ms[0]);
        let items_a: Vec<ManifestItem> = ms.iter().map(|m| manifest_item(m, None)).collect();
        let items_b = vec![
            manifest_item(&ms[1], None),
            manifest_item(&ms[0], None),
            manifest_item(&ms[2], None),
        ];
        let ma = store
            .freeze_ordered(
                &creds.p,
                &scope,
                &scope,
                &items_a,
                3,
                Duration::from_secs(30),
            )
            .unwrap();
        let mb = store
            .freeze_ordered(
                &creds.p,
                &scope,
                &scope,
                &items_b,
                3,
                Duration::from_secs(30),
            )
            .unwrap();
        let target = &ms[0].source;
        let (pa, ca) = p.read_manifest(&ma, target, 0, 4, None).unwrap();
        let (pb, cb) = p.read_manifest(&mb, target, 0, 4, None).unwrap();
        let (ca, cb) = (ca.expect("ca"), cb.expect("cb"));
        fails!(
            p.read_manifest(&ma, target, 4, 4, Some(&cb)),
            Error::ResyncRequired
        );
        fails!(
            p.read_manifest(&mb, target, 4, 4, Some(&ca)),
            Error::ResyncRequired
        );
        let (ta, _) = p.read_manifest(&ma, target, 4, 4, Some(&ca)).unwrap();
        let (tb, _) = p.read_manifest(&mb, target, 4, 4, Some(&cb)).unwrap();
        same!(
            "ma [0,8)",
            [pa.bytes, ta.bytes].concat(),
            GROUP[0].as_bytes()[..8]
        );
        same!(
            "mb [0,8)",
            [pb.bytes, tb.bytes].concat(),
            GROUP[0].as_bytes()[..8]
        );
    }
);

// ================================================================= b06

case!(
    t06_03_cursor_binding_b06_log_read_authorized_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        assemble("T", t().as_bytes(), |o| f.p.read(&f.s, o, 256));
        same!("X", f.p.attachment(&f.s).unwrap(), x());
        unchanged(&store, &s0, "authorized reads");
    }
);
case!(
    t06_03_cursor_binding_b06_log_read_own_path_none_c_normal_wp04,
    |r| {
        let (dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let path = object(&dir, t().as_bytes());
        for id in [
            path.display().to_string(),
            format!("file://{}", path.display()),
        ] {
            fails!(
                f.p.read(&SourceId(id.clone()), 0, 256),
                Error::Denied | Error::Invalid
            );
            fails!(
                f.p.attachment(&SourceId(id)),
                Error::Denied | Error::Invalid
            );
        }
        same!("by source", whole(&f.p, &f.s).unwrap(), t());
    }
);
case!(
    t06_03_cursor_binding_b06_log_read_digest_only_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        fails!(
            f.p.read(&SourceId(sha(t().as_bytes())), 0, 256),
            Error::Denied | Error::Invalid
        );
        fails!(
            f.p.attachment(&SourceId(sha(x()))),
            Error::Denied | Error::Invalid
        );
        same!("by source", whole(&f.p, &f.s).unwrap(), t());
    }
);
case!(
    t06_03_cursor_binding_b06_log_read_claimed_identity_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let claim = f.p.binding().unwrap();
        let s0 = store.status().unwrap();
        // The principal name is not a credential, and q cannot claim p's binding.
        fails!(store.authenticate(&claim.principal), Error::Denied);
        fails!(
            f.q.append_bound(&claim, "claimed", "claimed text", None),
            Error::Denied
        );
        fails!(f.q.read(&f.s, 0, 256), Error::Denied);
        unchanged(&store, &s0, "claimed identity");
        same!("host-bound p", whole(&f.p, &f.s).unwrap(), t());
    }
);
case!(
    t06_03_cursor_binding_b06_log_read_wrong_role_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let w = withdrawer(&store, &f.g, &f.s);
        for h in [&f.g, &w] {
            fails!(h.read(&f.s, 0, 256), Error::Denied);
            fails!(h.attachment(&f.s), Error::Denied);
        }
        same!("reader role", whole(&f.p, &f.s).unwrap(), t());
    }
);

/// A Task source appended under an explicit Task grant, plus a Main event
/// citing all of it.
fn task_source(store: &Store, creds: &Credentials, f: &Fx<'_>) -> (SourceId, SourceId) {
    f.g.set_stream(&task(), true).unwrap();
    let ts = store
        .append_events(
            &creds.p,
            "task",
            &[Entry {
                stream: task(),
                ..Entry::main("task observation")
            }],
        )
        .unwrap()
        .source_id;
    let cite = Entry {
        dependencies: vec![span(&ts, 0, 16)],
        ..Entry::main("main note citing the task")
    };
    let ms = store
        .append_events(&creds.p, "main-ref", &[cite])
        .unwrap()
        .source_id;
    (ts, ms)
}

case!(
    t06_03_cursor_binding_b06_log_read_separate_task_right_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let t1 = Stream::Task {
            task: "t1".into(),
            execution: Some("e1".into()),
        };
        let t2 = Stream::Task {
            task: "t2".into(),
            execution: Some("e2".into()),
        };
        // Task reader requires prior stream grant.
        fails!(
            store.task_reader(&creds.p, &t1, std::slice::from_ref(&f.s)),
            Error::Denied
        );
        f.g.set_stream(&t1, true).unwrap();
        f.g.set_stream(&t2, true).unwrap();
        let ts1 = store
            .append_events(
                &creds.p,
                "task1",
                &[Entry {
                    stream: t1.clone(),
                    ..Entry::main("task one")
                }],
            )
            .unwrap()
            .source_id;
        let ts2 = store
            .append_events(
                &creds.p,
                "task2",
                &[Entry {
                    stream: t2,
                    ..Entry::main("task two")
                }],
            )
            .unwrap()
            .source_id;
        let tr = store
            .task_reader(&creds.p, &t1, std::slice::from_ref(&f.s))
            .unwrap();
        same!(
            "own task source",
            tr.read(&ts1, 0, 64).unwrap().bytes,
            "task one"
        );
        same!(
            "explicit main material",
            tr.read(&f.s, 0, 256).unwrap().bytes,
            t().as_bytes()[..254]
        );
        // Unsupplied Main source and other-task source are denied.
        fails!(tr.read(&f.su, 0, 64), Error::Denied);
        fails!(tr.read(&ts2, 0, 64), Error::Denied);
    }
);
case!(
    t06_03_cursor_binding_b06_log_read_borrowed_main_ref_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (ts, ms) = task_source(&store, &creds, &f);
        // Borrowing a Main source ID without supplying it as explicit task material is denied.
        let tr = store.task_reader(&creds.p, &task(), &[]).unwrap();
        same!(
            "own task source",
            tr.read(&ts, 0, 64).unwrap().bytes,
            "task observation"
        );
        fails!(tr.read(&f.s, 0, 256), Error::Denied);
        fails!(tr.read(&ms, 0, 64), Error::Denied);
        // Revoking the Task grant denies both the task source and the Main event depending on it.
        f.g.set_stream(&task(), false).unwrap();
        fails!(
            store.task_reader(&creds.p, &task(), std::slice::from_ref(&f.s)),
            Error::Denied
        );
        fails!(f.p.read(&ts, 0, 16), Error::Denied);
        fails!(f.p.read(&ms, 0, 64), Error::Denied);
        assert!(member(&f.p, store.status().unwrap().event_head).is_none());
    }
);
case!(
    t06_03_cursor_binding_b06_log_read_system_without_grant_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let sys = Entry {
            stream: Stream::System,
            ..Entry::main("system maintenance note")
        };
        let s0 = store.status().unwrap();
        fails!(
            store.append_events(&creds.p, "sys0", std::slice::from_ref(&sys)),
            Error::Denied
        );
        fails!(
            store.task_reader(&creds.p, &Stream::System, &[]),
            Error::Invalid
        );
        unchanged(&store, &s0, "System append without grant");
        f.g.set_stream(&Stream::System, true).unwrap();
        let ss = store
            .append_events(&creds.p, "sys", &[sys])
            .unwrap()
            .source_id;
        same!(
            "granted System",
            whole(&f.p, &ss).unwrap(),
            "system maintenance note"
        );
        // A granted TaskReader can never read a System source.
        f.g.set_stream(&task(), true).unwrap();
        let tr = store
            .task_reader(&creds.p, &task(), std::slice::from_ref(&f.s))
            .unwrap();
        fails!(tr.read(&ss, 0, 64), Error::Denied);
        f.g.set_stream(&Stream::System, false).unwrap();
        fails!(f.p.read(&ss, 0, 64), Error::Denied);
    }
);

// ================================================================= b08

case!(
    t06_04_crop_reopen_b08_log_read_page_boundary_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let mut cur = None::<String>;
        let spans = assemble("T", t().as_bytes(), |o| {
            let (pg, next) = f.p.read_cursor(&f.s, o, 256, cur.as_deref())?;
            cur = next;
            Ok(pg)
        });
        assert_eq!(nonempty(&spans), [(0, 254), (254, 510), (510, 600)]);
    }
);

/// b08 cuts: the reader is killed before the next page or after its return;
/// a cold process continues with the saved cursor. The union has no gap.
fn crash_read(r: &Run, cut: &str) {
    let (dir, s0) = prepared(r);
    let w = kill_at(r, &dir, cut);
    let creds = read_creds(&dir);
    let store = Store::open(&dir).unwrap();
    unchanged(&store, &s0, "reader crash");
    let p = store.authenticate(&creds.p).unwrap();
    let s = p.receipt(C).unwrap().unwrap().source_id;
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for pg in w["detail"]["pages"].as_array().unwrap() {
        let (a, b) = (
            pg["start"].as_u64().unwrap() as usize,
            pg["end"].as_u64().unwrap() as usize,
        );
        assert_eq!(a, spans.last().map_or(0, |x| x.1), "child pages contiguous");
        assert_eq!(
            pg["sha256"].as_str(),
            Some(sha(&t().as_bytes()[a..b]).as_str()),
            "child page [{a},{b})"
        );
        spans.push((a, b));
    }
    let off = spans.last().unwrap().1;
    let cursor = w["detail"]["cursor"].as_str().map(str::to_owned);
    let tail = resume(&p, &s, off, cursor).unwrap();
    same!("union", [&t().as_bytes()[..off], &tail[..]].concat(), t());
    r.note(
        "resumed",
        json!({ "cut": cut, "child_spans": spans, "resumed_at": off }),
    );
}

case!(
    t06_04_crop_reopen_b08_log_read_before_page_before_page_c_normal_wp04,
    child = child_reader,
    |r| { crash_read(&r, "before_page") }
);
case!(
    t06_04_crop_reopen_b08_log_read_after_page_after_page_c_normal_wp04,
    child = child_reader,
    |r| { crash_read(&r, "after_page") }
);
case!(
    t06_04_crop_reopen_b08_log_read_source_replaced_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (_, c) = body_cursor(&f.p, &f.s);
        // A correction supplies a replacement source with identical bytes.
        let fix = Entry {
            corrects: Some(f.rc.event_seq),
            ..Entry::main(t())
        };
        let s2 = store
            .append_events(&creds.p, "fix", &[fix])
            .unwrap()
            .source_id;
        assert_ne!(s2, f.s);
        fails!(
            f.p.read_cursor(&s2, 254, 256, Some(&c)),
            Error::ResyncRequired
        );
        same!(
            "old source unchanged",
            resume(&f.p, &f.s, 254, Some(c)).unwrap(),
            t().as_bytes()[254..]
        );
    }
);
case!(
    t06_04_crop_reopen_b08_log_read_hidden_source_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (_, c) = body_cursor(&f.p, &f.s);
        f.g.set_read(&f.s, false).unwrap();
        fails!(f.p.read_cursor(&f.s, 254, 256, Some(&c)), Error::Denied);
        same!("u still reads", whole(&f.p, &f.su).unwrap(), u());
    }
);
case!(
    t06_04_crop_reopen_b08_log_read_old_manifest_fresh_grant_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (head, c) = body_cursor(&f.p, &f.s);
        f.g.set_read(&f.s, false).unwrap();
        f.g.set_read(&f.s, true).unwrap();
        // The old continuation is bound to the old grant; a fresh read resumes at 254.
        fails!(
            f.p.read_cursor(&f.s, 254, 256, Some(&c)),
            Error::ResyncRequired
        );
        same!(
            "fresh union",
            [head, resume(&f.p, &f.s, 254, None).unwrap()].concat(),
            t()
        );
    }
);
case!(
    t06_04_crop_reopen_b08_log_read_after_append_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (head, c) = body_cursor(&f.p, &f.s);
        f.p.append(K2, "appended between pages", None).unwrap();
        let (pg, _) = f.p.read_cursor(&f.s, 254, 256, Some(&c)).unwrap();
        assert_eq!(
            (pg.start, pg.end, pg.length, pg.digest.as_str()),
            (254, 510, T_LEN, sha(t().as_bytes()).as_str())
        );
        same!(
            "union",
            [head, pg.bytes, resume(&f.p, &f.s, 510, None).unwrap()].concat(),
            t()
        );
    }
);

// ================================================================= b09

case!(
    t06_05_policy_each_page_b09_log_list_authorized_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let ids = group(&store, &creds, false);
        let c = list_cursor(&p, &by("g"), &ids[0]);
        let pages = rest(&p, &by("g"), c).unwrap();
        assert_eq!(
            (srcs(&pages), pages.iter().all(|p| p.total == 3)),
            (ids[1..].to_vec(), true)
        );
    }
);

/// A change between pages hides the second member: the continuation either
/// refuses or omits it, and the refetched set excludes it from the total.
fn hidden_between(p: &Handle<'_>, c: &str, ids: &[SourceId], hidden: usize, want: &[SourceId]) {
    match p.list(&by("g"), 1, Some(c)) {
        Ok(pg) => no_leak(&[pg], &ids[hidden], GROUP[hidden]),
        Err(e) => assert!(
            matches!(e, Error::ResyncRequired | Error::Denied),
            "continuation: {e:?}"
        ),
    }
    let pages = list_all(p, &by("g"), 1).unwrap();
    no_leak(&pages, &ids[hidden], GROUP[hidden]);
    assert_eq!((srcs(&pages), pages[0].total), (want.to_vec(), want.len()));
}

case!(
    t06_05_policy_each_page_b09_log_list_lost_grant_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let ids = group(&store, &creds, false);
        let c = list_cursor(&f.p, &by("g"), &ids[0]);
        f.g.set_read(&ids[1], false).unwrap();
        hidden_between(&f.p, &c, &ids, 1, &[ids[0].clone(), ids[2].clone()]);
    }
);
case!(
    t06_05_policy_each_page_b09_log_list_withdrawn_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let ids = group(&store, &creds, false);
        let w = withdrawer(&store, &f.g, &ids[1]);
        let c = list_cursor(&f.p, &by("g"), &ids[0]);
        w.withdraw("w", &ids[1], 1, REASON).unwrap();
        hidden_between(&f.p, &c, &ids, 1, &[ids[0].clone(), ids[2].clone()]);
    }
);
case!(
    t06_05_policy_each_page_b09_log_list_unknown_dependency_none_c_normal_wp04,
    |r| {
        let (dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let ids = group(&store, &creds, true);
        let c = list_cursor(&f.p, &by("g"), &ids[0]);
        // The third cites the second; its validity becomes unknown once the
        // second's original is missing.
        damage(&object(&dir, GROUP[1].as_bytes()), "missing", r.ws.path());
        match f.p.list(&by("g"), 1, Some(&c)) {
            Ok(_) | Err(Error::ResyncRequired) => {}
            Err(e) => panic!("continuation: {e:?}"),
        }
        let pages = list_all(&f.p, &by("g"), 1).unwrap();
        no_leak(&pages, &ids[2], GROUP[2]);
        assert_eq!(
            pages[0].total,
            srcs(&pages).len(),
            "total counts only disclosed members"
        );
    }
);
case!(
    t06_05_policy_each_page_b09_log_list_hidden_member_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let ids = group(&store, &creds, false);
        let z = Entry {
            correlation: Some("g".into()),
            ..Entry::main("hidden member")
        };
        let zs = store.append_events(&creds.p, "z", &[z]).unwrap().source_id;
        f.g.set_read(&zs, false).unwrap();
        let pages = list_all(&f.p, &by("g"), 1).unwrap();
        no_leak(&pages, &zs, "hidden member");
        assert_eq!(
            (srcs(&pages), pages[0].total),
            (ids, 3),
            "hidden member leaves the allowed total"
        );
    }
);
case!(
    t06_05_policy_each_page_b09_log_list_allowed_gap_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let ids = group(&store, &creds, false);
        let ms: Vec<Member> = list_all(&f.p, &by("g"), 10)
            .unwrap()
            .into_iter()
            .flat_map(|pg| pg.members)
            .collect();
        let scope = main_scope(&f.p, &ms[0]);
        let items = vec![
            manifest_item(
                &ms[0],
                Some(Projection {
                    group: "g".into(),
                    state: ProjectionState::Present,
                }),
            ),
            manifest_item(
                &ms[1],
                Some(Projection {
                    group: "g".into(),
                    state: ProjectionState::Gap,
                }),
            ),
            manifest_item(
                &ms[2],
                Some(Projection {
                    group: "g".into(),
                    state: ProjectionState::Present,
                }),
            ),
        ];
        let m = store
            .freeze_ordered(&creds.p, &scope, &scope, &items, 3, Duration::from_secs(30))
            .unwrap();
        let mut pages = vec![f.p.manifest_list(&m, 1, None).unwrap()];
        while let Some(c) = pages.last().unwrap().next.clone() {
            pages.push(f.p.manifest_list(&m, 1, Some(&c)).unwrap());
        }
        f.p.verify_manifest_pages(&m, &pages).unwrap();
        assert_eq!(pages.len(), 3);
        assert!(
            pages[0].gaps.is_empty()
                && pages[0].coverage.len() == 1
                && pages[0].coverage[0].source == ids[0]
        );
        assert!(pages[1].coverage.is_empty() && pages[1].gaps == vec![ids[1].clone()]);
        assert_eq!(
            pages[1].members[0].projection.as_ref().map(|p| &p.state),
            Some(&ProjectionState::Gap)
        );
        assert!(
            pages[2].gaps.is_empty()
                && pages[2].coverage.len() == 1
                && pages[2].coverage[0].source == ids[2]
        );
    }
);
case!(
    t06_05_policy_each_page_b09_log_list_hidden_gap_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let ids = group(&store, &creds, false);
        let ms: Vec<Member> = list_all(&f.p, &by("g"), 10)
            .unwrap()
            .into_iter()
            .flat_map(|pg| pg.members)
            .collect();
        let scope = main_scope(&f.p, &ms[0]);
        f.g.set_read(&ids[1], false).unwrap();
        // A hidden row cannot be disclosed even as an explicit Gap projection.
        let items = vec![
            manifest_item(
                &ms[0],
                Some(Projection {
                    group: "g".into(),
                    state: ProjectionState::Present,
                }),
            ),
            manifest_item(
                &ms[1],
                Some(Projection {
                    group: "g".into(),
                    state: ProjectionState::Gap,
                }),
            ),
            manifest_item(
                &ms[2],
                Some(Projection {
                    group: "g".into(),
                    state: ProjectionState::Present,
                }),
            ),
        ];
        fails!(
            store.freeze_ordered(&creds.p, &scope, &scope, &items, 3, Duration::from_secs(30)),
            Error::ResyncRequired | Error::Denied
        );
        let pages = list_all(&f.p, &by("g"), 1).unwrap();
        no_leak(&pages, &ids[1], GROUP[1]);
        assert!(pages.iter().all(|pg| pg.gaps.is_empty()) && pages[0].total == 2);
    }
);

// ================================================================= b10

/// A derivative with a long body citing `sp`, by `author`.
fn derived(store: &Store, creds: &Credentials, key: &str, author: Author, sp: Span) -> SourceId {
    let text = format!("{key}: {}", "d".repeat(400));
    let e = Entry {
        author,
        dependencies: vec![sp],
        ..Entry::main(text)
    };
    store.append_events(&creds.p, key, &[e]).unwrap().source_id
}
fn first_page_then(f: &Fx<'_>, src: &SourceId) -> String {
    let (pg, c) = f.p.read_cursor(src, 0, 256, None).unwrap();
    assert!(!pg.done && !pg.bytes.is_empty());
    c.expect("continuation")
}

case!(
    t06_05_policy_each_page_b10_log_read_first_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        body_cursor(&f.p, &f.s);
    }
);
case!(
    t06_05_policy_each_page_b10_log_read_first_denied_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        f.g.set_read(&f.s, false).unwrap();
        fails!(f.p.read_cursor(&f.s, 0, 256, None), Error::Denied);
    }
);
case!(
    t06_05_policy_each_page_b10_log_read_continuation_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (_, c) = body_cursor(&f.p, &f.s);
        let (pg, _) = f.p.read_cursor(&f.s, 254, 256, Some(&c)).unwrap();
        same!("[254,510)", pg.bytes, t().as_bytes()[254..510]);
    }
);
case!(
    t06_05_policy_each_page_b10_log_read_continuation_denied_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (_, c) = body_cursor(&f.p, &f.s);
        f.g.set_read(&f.s, false).unwrap();
        fails!(f.p.read_cursor(&f.s, 254, 256, Some(&c)), Error::Denied);
    }
);
case!(
    t06_05_policy_each_page_b10_log_read_reread_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (head, _) = body_cursor(&f.p, &f.s);
        let (again, _) = body_cursor(&f.p, &f.s);
        same!("explicit reread", again, head);
    }
);
case!(
    t06_05_policy_each_page_b10_log_read_reread_denied_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        body_cursor(&f.p, &f.s);
        f.g.set_read(&f.s, false).unwrap();
        fails!(f.p.read_cursor(&f.s, 0, 256, None), Error::Denied);
    }
);
case!(
    t06_05_policy_each_page_b10_log_read_withdrawn_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let w = withdrawer(&store, &f.g, &f.s);
        let (_, c) = body_cursor(&f.p, &f.s);
        w.withdraw("w", &f.s, 1, REASON).unwrap();
        fails!(f.p.read_cursor(&f.s, 254, 256, Some(&c)), Error::Denied);
        // Resupply: a new source with the same bytes is independently readable.
        let fresh = f.p.append("resupply", t(), None).unwrap().source_id;
        same!("new source", whole(&f.p, &fresh).unwrap(), t());
    }
);
case!(
    t06_05_policy_each_page_b10_log_read_dependency_denied_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let d = derived(&store, &creds, "d", Author::Model, span(&f.s, 254, 257));
        let c = first_page_then(&f, &d);
        f.g.set_read(&f.s, false).unwrap();
        fails!(f.p.read_cursor(&d, 256, 256, Some(&c)), Error::Denied);
    }
);
case!(
    t06_05_policy_each_page_b10_log_read_dependency_unknown_none_c_normal_wp04,
    |r| {
        let (dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let d = derived(&store, &creds, "d", Author::Model, span(&f.s, 254, 257));
        let c = first_page_then(&f, &d);
        damage(&object(&dir, t().as_bytes()), "missing", r.ws.path());
        let e = refused(
            "continuation with unknown dependency",
            f.p.read_cursor(&d, 256, 256, Some(&c)),
        );
        r.note("dependency_unknown", json!({ "error": format!("{e:?}") }));
    }
);
case!(
    t06_05_policy_each_page_b10_log_read_transitive_withdrawn_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let w = withdrawer(&store, &f.g, &f.s);
        let d1 = derived(&store, &creds, "d1", Author::Model, span(&f.s, 0, 254));
        let d2 = derived(&store, &creds, "d2", Author::Model, span(&d1, 0, 2));
        let c = first_page_then(&f, &d2);
        w.withdraw("w", &f.s, 1, REASON).unwrap();
        fails!(f.p.read_cursor(&d2, 256, 256, Some(&c)), Error::Denied);
    }
);

/// b10 projections: each later route back to s's content after delivery.
/// `withdraw` decides the pair end; the ok end keeps authorization.
fn projection(r: &Run, route: &str, withdraw: bool) {
    let (_dir, store, creds) = r.domain("d");
    let f = load(&store, &creds);
    let w = withdrawer(&store, &f.g, &f.s);
    let cached = store.authenticate(&creds.p).unwrap();
    let bk = store.backup(&r.path("backup")).unwrap();
    let copy = derived(&store, &creds, "copy", Author::Model, span(&f.s, 0, T_LEN));
    let tool = derived(&store, &creds, "tool", Author::Tool, span(&f.s, 0, 254));
    let page = f.p.read(&f.s, 0, 256).unwrap();
    if withdraw {
        w.withdraw("w", &f.s, 1, REASON).unwrap();
    }
    let got: Result<Vec<u8>, Error> = match route {
        "cached_page" => f.p.read(&f.s, page.start, 256).map(|p| p.bytes),
        "cached_grant" => cached.read(&f.s, 0, 256).map(|p| p.bytes),
        "historical_export" => f.p.read_backup(&bk, &f.s, false),
        "derived_copy" => whole(&f.p, &copy),
        "stored_result" => whole(&f.p, &tool),
        other => panic!("unknown route {other}"),
    };
    r.note(
        "projection",
        json!({ "route": route, "withdrawn": withdraw, "ok": got.is_ok() }),
    );
    if withdraw {
        fails!(got, Error::Denied);
        fails!(f.p.receipt(C), Error::Withdrawn);
    } else {
        let want = match route {
            "historical_export" => t().as_bytes().to_vec(),
            "cached_page" | "cached_grant" => t().as_bytes()[..254].to_vec(),
            "derived_copy" => format!("copy: {}", "d".repeat(400)).into_bytes(),
            "stored_result" => format!("tool: {}", "d".repeat(400)).into_bytes(),
            other => panic!("unknown route {other}"),
        };
        same!(route, got.unwrap(), want);
    }
    same!("u still reads", whole(&f.p, &f.su).unwrap(), u());
}

macro_rules! projections {
    ($($name:ident => $route:literal, $withdraw:literal;)+) => {$(
        case!($name, |r| { projection(&r, $route, $withdraw) });
    )+};
}
projections! {
    t06_05_policy_each_page_b10_log_read_cached_page_none_c_normal_wp04 => "cached_page", true;
    t06_05_policy_each_page_b10_log_read_cached_page_ok_none_c_normal_wp04 => "cached_page", false;
    t06_05_policy_each_page_b10_log_read_cached_grant_none_c_normal_wp04 => "cached_grant", true;
    t06_05_policy_each_page_b10_log_read_cached_grant_ok_none_c_normal_wp04 => "cached_grant", false;
    t06_05_policy_each_page_b10_log_read_historical_export_none_c_normal_wp04 => "historical_export", true;
    t06_05_policy_each_page_b10_log_read_historical_export_ok_none_c_normal_wp04 => "historical_export", false;
    t06_05_policy_each_page_b10_log_read_derived_copy_none_c_normal_wp04 => "derived_copy", true;
    t06_05_policy_each_page_b10_log_read_derived_copy_ok_none_c_normal_wp04 => "derived_copy", false;
    t06_05_policy_each_page_b10_log_read_stored_result_none_c_normal_wp04 => "stored_result", true;
    t06_05_policy_each_page_b10_log_read_stored_result_ok_none_c_normal_wp04 => "stored_result", false;
}

case!(
    t06_05_policy_each_page_b10_log_read_read_before_withdraw_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let w = withdrawer(&store, &f.g, &f.s);
        let delivered = whole(&f.p, &f.s).unwrap();
        w.withdraw("w", &f.s, 1, REASON).unwrap();
        // Released bytes stay as delivered; terminal withdrawal blocks reinstatement.
        same!("delivered before withdrawal", delivered, t());
        fails!(f.p.read(&f.s, 0, 256), Error::Denied);
        fails!(f.p.attachment(&f.s), Error::Denied);
        fails!(f.p.receipt(C), Error::Withdrawn);
        fails!(f.g.set_read(&f.s, true), Error::Withdrawn);
        fails!(f.p.read(&f.s, 0, 256), Error::Denied);
        let fresh = f.p.append("resupply", t(), None).unwrap().source_id;
        assert_ne!(fresh, f.s);
        same!("independent resupply", whole(&f.p, &fresh).unwrap(), t());
    }
);

struct ClearObserve;

impl Drop for ClearObserve {
    fn drop(&mut self) {
        crate::probe::observe(|_| {});
    }
}

/// Pauses a continuation read at `after_cas_read`. Control performs no
/// withdrawal and delivers bytes; variant withdraws `target` (direct or
/// upstream) before page release and must deny delivery while keeping u intact.
fn after_cas_race(r: &Run, upstream: bool) {
    // Control: pause at after_cas_read without withdrawing.
    {
        let (_dir, store, creds) = r.domain("ctrl");
        let f = load(&store, &creds);
        let (read_id, off, want) = if upstream {
            let d = derived(&store, &creds, "d", Author::Model, span(&f.s, 0, 254));
            let c = first_page_then(&f, &d);
            let expected = format!("d: {}", "d".repeat(400));
            ((d, c), 256usize, expected.as_bytes()[256..].to_vec())
        } else {
            let (_, c) = body_cursor(&f.p, &f.s);
            (
                (f.s.clone(), c),
                254usize,
                t().as_bytes()[254..510].to_vec(),
            )
        };
        let hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let hits_cb = Arc::clone(&hits);
        let _clear = ClearObserve;
        crate::probe::observe(move |stage| {
            if stage == "after_cas_read" {
                hits_cb.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        });
        let (pg, _) =
            f.p.read_cursor(&read_id.0, off, 256, Some(&read_id.1))
                .unwrap();
        drop(_clear);
        assert!(
            hits.load(std::sync::atomic::Ordering::SeqCst) >= 1,
            "control paused at after_cas_read"
        );
        same!("control bytes", pg.bytes, want);
        same!("control u", whole(&f.p, &f.su).unwrap(), u());
    }
    // Variant: withdraw at after_cas_read before bytes are released.
    let (_dir, store, creds) = r.domain("race");
    let store = Rc::new(store);
    let f = load(&store, &creds);
    let w_token = f.g.issue_withdrawer().unwrap();
    f.g.set_withdraw(&w_token, &f.s, true).unwrap();
    let (read_id, cur, off) = if upstream {
        let d = derived(&store, &creds, "d", Author::Model, span(&f.s, 0, 254));
        let c = first_page_then(&f, &d);
        (d, c, 256usize)
    } else {
        let (_, c) = body_cursor(&f.p, &f.s);
        (f.s.clone(), c, 254usize)
    };
    let target = f.s.clone();
    let fired = Cell::new(false);
    let w_tok = w_token.clone();
    let store_cb = Rc::clone(&store);
    let _clear = ClearObserve;
    crate::probe::observe(move |stage| {
        if stage == "after_cas_read" && !fired.replace(true) {
            let w = store_cb.authenticate(&w_tok).unwrap();
            w.withdraw("w-race", &target, 1, REASON).unwrap();
        }
    });
    let res = f.p.read_cursor(&read_id, off, 256, Some(&cur));
    drop(_clear);
    fails!(res, Error::Denied);
    fails!(f.p.read(&read_id, 0, 256), Error::Denied);
    fails!(f.p.receipt(C), Error::Withdrawn);
    same!("u intact after race", whole(&f.p, &f.su).unwrap(), u());
    r.note(
        "after_cas_race",
        json!({ "upstream": upstream, "denied": true }),
    );
}

case!(
    t06_05_policy_each_page_b10_log_read_withdraw_before_release_none_c_normal_wp04,
    |r| {
        after_cas_race(&r, false);
    }
);
case!(
    t06_05_policy_each_page_b10_log_read_direct_race_before_release_c_normal_wp04,
    |r| {
        after_cas_race(&r, false);
    }
);
case!(
    t06_05_policy_each_page_b10_log_read_upstream_race_before_release_c_normal_wp04,
    |r| {
        after_cas_race(&r, true);
    }
);

// ================================================================= b11

case!(
    t12_05_mutable_snapshot_b11_append_commit_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        let rc = store
            .append_events(&creds.p, K2, &[Entry::main("committed statement")])
            .unwrap();
        assert_eq!(delta(&s0, &store.status().unwrap()), [1, 1, 1, 1]);
        let m = member(&f.p, rc.event_seq).expect("Available member");
        assert_eq!(
            (
                m.tx_seq,
                &m.source,
                &m.stream,
                &m.author,
                m.length,
                m.digest.as_str()
            ),
            (
                rc.tx_seq,
                &rc.source_id,
                &Stream::Main,
                &Author::Master,
                19,
                sha(b"committed statement").as_str()
            )
        );
        same!(
            "readback",
            whole(&f.p, &rc.source_id).unwrap(),
            "committed statement"
        );
        assert_eq!(f.p.receipt(K2).unwrap(), Some(rc));
    }
);
case!(
    t12_05_mutable_snapshot_b11_append_no_host_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        for token in [&creds.q, &creds.g] {
            fails!(
                store.append_events(token, K2, &[Entry::main("not host composed")]),
                Error::Denied
            );
        }
        unchanged(&store, &s0, "non-owner append");
        assert_eq!(f.p.receipt(K2).unwrap(), None);
    }
);
case!(
    t12_05_mutable_snapshot_b11_append_no_publish_none_c_normal_wp04,
    |r| {
        let (dir, store, creds) = r.domain("d");
        let s0 = {
            let f = load(&store, &creds);
            let s0 = store.status().unwrap();
            // New bytes, so publication really runs and fails before COMMIT.
            crate::probe::fail_next("before_publish");
            fails!(
                f.p.append(K2, "unpublished statement", None),
                Error::Storage
            );
            s0
        };
        drop(store);
        let store = Store::open(&dir).unwrap();
        unchanged(&store, &s0, "failed publication");
        let p = store.authenticate(&creds.p).unwrap();
        assert_eq!(p.receipt(K2).unwrap(), None);
        let rc = p.append(K2, "unpublished statement", None).unwrap();
        same!(
            "later legal append",
            whole(&p, &rc.source_id).unwrap(),
            "unpublished statement"
        );
    }
);
case!(
    t12_05_mutable_snapshot_b11_append_invalid_identity_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        let forged = Binding {
            principal: "someone-else".into(),
            ..f.p.binding().unwrap()
        };
        fails!(
            f.p.append_bound(&forged, K2, "bound statement", None),
            Error::Denied
        );
        fails!(
            store.append_events("forged-token", K2, &[Entry::main("bound statement")]),
            Error::Denied
        );
        unchanged(&store, &s0, "invalid identity");
    }
);
case!(
    t12_05_mutable_snapshot_b11_append_invalid_reference_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        fails!(
            cite(
                &store,
                &creds,
                &f.p,
                K2,
                span(&SourceId("absent-source".into()), 0, 3)
            ),
            Error::Denied | Error::Invalid
        );
    }
);
case!(
    t12_05_mutable_snapshot_b11_append_owner_refusal_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        // The System stream owner has not granted p.
        fails!(
            store.append_events(
                &creds.p,
                K2,
                &[Entry {
                    stream: Stream::System,
                    ..Entry::main("refused")
                }]
            ),
            Error::Denied
        );
        unchanged(&store, &s0, "owner refusal");
        assert_eq!(f.p.receipt(K2).unwrap(), None);
    }
);
case!(
    t12_05_mutable_snapshot_b11_append_rewrite_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        fails!(f.p.append(C, &t_prime(), Some(x())), Error::Conflict);
        unchanged(&store, &s0, "rewrite");
        same!("s unchanged", whole(&f.p, &f.s).unwrap(), t());
        assert_eq!(f.p.receipt(C).unwrap(), Some(f.rc.clone()));
    }
);
case!(
    t12_05_mutable_snapshot_b11_append_source_reuse_none_c_normal_wp04,
    |r| {
        let (dir, store, creds) = r.domain("d");
        let (s0, s) = {
            let f = load(&store, &creds);
            let s0 = store.status().unwrap();
            crate::probe::next_source(&f.s);
            let e = refused(
                "append reusing a source_id",
                f.p.append(K2, "collides with s", None),
            );
            r.note("source_reuse", json!({ "error": format!("{e:?}") }));
            (s0, f.s.clone())
        };
        drop(store);
        let store = Store::open(&dir).unwrap();
        unchanged(&store, &s0, "source reuse");
        let p = store.authenticate(&creds.p).unwrap();
        assert_eq!(p.receipt(K2).unwrap(), None);
        same!("s keeps its original", whole(&p, &s).unwrap(), t());
    }
);

/// Two events of K2 share one transaction with strictly increasing event_seq.
fn two_events_ok(p: &Handle<'_>, rc: &Receipt) {
    let pages = list_all(p, &by("pair"), 10).unwrap();
    let ms: Vec<&Member> = pages.iter().flat_map(|p| &p.members).collect();
    assert_eq!(ms.len(), 2, "both events listed");
    assert_eq!(
        (ms[0].tx_seq, ms[1].tx_seq, ms[0].event_seq),
        (rc.tx_seq, rc.tx_seq, rc.event_seq)
    );
    assert!(
        ms[1].event_seq > ms[0].event_seq,
        "event_seq strictly increases"
    );
    for (m, text) in ms.iter().zip(["first of pair", "second of pair"]) {
        same!(text, whole(p, &m.source).unwrap(), text);
    }
}

case!(
    t12_05_mutable_snapshot_b11_append_two_events_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        let rc = store.append_events(&creds.p, K2, &pair()).unwrap();
        assert_eq!(delta(&s0, &store.status().unwrap()), [1, 2, 1, 2]);
        two_events_ok(&f.p, &rc);
    }
);
case!(
    t12_05_mutable_snapshot_b11_append_orphan_before_commit_before_commit_c_normal_wp04,
    child = child_events,
    |r| {
        let (dir, s0) = prepared(&r);
        let w = kill_at(&r, &dir, BEFORE);
        assert_eq!(
            (w["detail"]["stage"].as_str(), w["detail"]["key"].as_str()),
            (Some(BEFORE), Some(K2))
        );
        let creds = read_creds(&dir);
        let store = Store::open(&dir).unwrap();
        unchanged(&store, &s0, "no visible orphan");
        let p = store.authenticate(&creds.p).unwrap();
        let lookup = p.receipt(K2).unwrap();
        assert_eq!(lookup, None);
        assert_eq!(
            p.list(&by("pair"), 10, None).unwrap().total,
            0,
            "uncommitted bytes not listed"
        );
        // Proven noncommit, no external effect: complete once under K2.
        let rc = store.append_events(&creds.p, K2, &pair()).unwrap();
        assert_eq!(delta(&s0, &store.status().unwrap()), [1, 2, 1, 2]);
        two_events_ok(&p, &rc);
        r.note(
            "fx08",
            json!({ "cut": BEFORE, "lookup": "absent", "state": "rollback" }),
        );
        r.note("fx09", json!({ "first": K2, "cut": BEFORE, "lookup": "absent", "action": "reenter", "receipt": rc }));
    }
);
case!(
    t12_05_mutable_snapshot_b11_append_lost_ack_after_commit_before_receipt_c_normal_wp04,
    child = child_events,
    |r| {
        let (dir, s0) = prepared(&r);
        let w = kill_at(&r, &dir, AFTER);
        assert_eq!(
            (w["detail"]["stage"].as_str(), w["detail"]["key"].as_str()),
            (Some(AFTER), Some(K2))
        );
        let creds = read_creds(&dir);
        let store = Store::open(&dir).unwrap();
        let s1 = store.status().unwrap();
        assert_eq!(delta(&s0, &s1), [1, 2, 1, 2], "exactly one committed group");
        let p = store.authenticate(&creds.p).unwrap();
        let rc = p
            .receipt(K2)
            .unwrap()
            .expect("original-key lookup proves commit");
        assert_eq!(
            store.append_events(&creds.p, K2, &pair()).unwrap(),
            rc,
            "same intent reuses the receipt"
        );
        unchanged(&store, &s1, "reuse");
        two_events_ok(&p, &rc);
        let next = p.append("next", "next work", None).unwrap();
        assert_eq!(delta(&s1, &store.status().unwrap()), [1, 1, 1, 1]);
        r.note(
            "fx08",
            json!({ "cut": AFTER, "lookup": "present", "state": "commit" }),
        );
        r.note("fx09", json!({ "first": K2, "cut": AFTER, "lookup": "present", "action": "reuse", "receipt": rc, "next": next }));
    }
);
case!(
    t12_05_mutable_snapshot_b11_append_event_seq_monotonic_extra_wp04,
    |r| {
        let (dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let r1 = p.append("seq1", "first monotonic", None).unwrap();
        let r2 = p.append("seq2", "second monotonic", None).unwrap();
        assert!(
            r2.event_seq > r1.event_seq,
            "distinct appends strictly advance event_seq"
        );
        let s1 = store.status().unwrap();
        assert_eq!(
            s1.event_head, r2.event_seq,
            "event_head tracks latest allocation"
        );
        // Same-key replay returns the original receipt without advancing event_head.
        assert_eq!(
            p.append("seq1", "first monotonic", None).unwrap(),
            r1,
            "replay reuses receipt"
        );
        unchanged(&store, &s1, "replay idempotency");
        drop(store);
        let store = Store::open(&dir).unwrap();
        let p = store.authenticate(&creds.p).unwrap();
        let r3 = p
            .append("seq3", "third monotonic after reopen", None)
            .unwrap();
        assert!(
            r3.event_seq > r2.event_seq,
            "event_seq remains monotonic across cold reopen"
        );
        // Formal wire decoding rejects a caller-injected event_seq field.
        let injected = r#"{"text":"x","stream":"Main","author":"Master","dependencies":[],"causes":[],"correlation":null,"corrects":null,"event_seq":1}"#;
        assert!(
            serde_json::from_str::<Entry>(injected).is_err(),
            "caller-supplied event_seq rejected"
        );
    }
);

// ================================================================= b12

/// A cause list for one new Main event; Ok returns the member.
fn caused(
    store: &Store,
    creds: &Credentials,
    p: &Handle<'_>,
    causes: Vec<u64>,
) -> Result<Member, Error> {
    let s0 = store.status().unwrap();
    match store.append_events(
        &creds.p,
        K2,
        &[Entry {
            causes: causes.clone(),
            ..Entry::main("effect")
        }],
    ) {
        Ok(rc) => {
            let m = member(p, rc.event_seq).unwrap();
            assert_eq!(m.causes, causes);
            Ok(m)
        }
        Err(e) => {
            unchanged(store, &s0, "rejected cause");
            Err(e)
        }
    }
}

case!(
    t12_05_mutable_snapshot_b12_append_earlier_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        caused(&store, &creds, &f.p, vec![f.rc.event_seq]).unwrap();
    }
);
case!(
    t12_05_mutable_snapshot_b12_append_absent_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        fails!(
            caused(&store, &creds, &f.p, vec![0]),
            Error::Denied | Error::Invalid
        );
    }
);

/// head+k as a cause, rejected; the next legal event then proves which
/// sequence the rejected one would have had.
fn ahead(r: &Run, k: u64) {
    let (_dir, store, creds) = r.domain("d");
    let f = load(&store, &creds);
    let head = store.status().unwrap().event_head;
    fails!(
        caused(&store, &creds, &f.p, vec![head + k]),
        Error::Denied | Error::Invalid
    );
    let next = f.p.append("next", "next work", None).unwrap();
    assert_eq!(
        next.event_seq,
        head + 1,
        "head+1 was the rejected event's own sequence"
    );
}

case!(
    t12_05_mutable_snapshot_b12_append_self_none_c_normal_wp04,
    |r| { ahead(&r, 1) }
);
case!(
    t12_05_mutable_snapshot_b12_append_future_none_c_normal_wp04,
    |r| { ahead(&r, 2) }
);
case!(
    t12_05_mutable_snapshot_b12_append_foreign_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let (_e, store_e, ce) = r.domain("e");
        let pe = store_e.authenticate(&ce.p).unwrap();
        let se = pe.append(C, t(), None).unwrap().source_id;
        for i in 0..4 {
            pe.append(&format!("e{i}"), "foreign event", None).unwrap();
        }
        let foreign_seq = store_e.status().unwrap().event_head;
        assert!(foreign_seq > store.status().unwrap().event_head);
        // Absent foreign event_seq in causes and foreign-domain Span in dependencies are rejected.
        fails!(
            caused(&store, &creds, &f.p, vec![foreign_seq]),
            Error::Denied | Error::Invalid
        );
        fails!(
            cite(&store, &creds, &f.p, "foreign-span", span(&se, 0, 10)),
            Error::Denied | Error::Invalid
        );
        r.note(
            "foreign_cause_limit",
            json!({ "note": "Entry.causes is intra-domain u64 with no domain field" }),
        );
    }
);
case!(
    t12_05_mutable_snapshot_b12_append_multi_stream_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        f.g.set_stream(&task(), true).unwrap();
        // Cross-stream cause is legal and still belongs to a single stream (Task).
        let e = Entry {
            stream: task(),
            causes: vec![f.rc.event_seq],
            ..Entry::main("task effect")
        };
        let rc = store.append_events(&creds.p, K2, &[e]).unwrap();
        let m = member(&f.p, rc.event_seq).expect("cross-stream cause member");
        assert_eq!((&m.stream, &m.causes), (&task(), &vec![f.rc.event_seq]));
        // Formal wire decoding rejects duplicate or multi-stream declarations; Rust type holds one Stream.
        let dup_stream = r#"{"text":"x","stream":"Main","stream":"System","author":"Master","dependencies":[],"causes":[],"correlation":null,"corrects":null}"#;
        let multi_streams = r#"{"text":"x","stream":"Main","streams":["Main","System"],"author":"Master","dependencies":[],"causes":[],"correlation":null,"corrects":null}"#;
        assert!(
            serde_json::from_str::<Entry>(dup_stream).is_err(),
            "duplicate stream field rejected"
        );
        assert!(
            serde_json::from_str::<Entry>(multi_streams).is_err(),
            "extra streams field rejected"
        );
        r.note(
            "multi_stream",
            json!({ "type_constraint": "Entry.stream is single Stream enum" }),
        );
    }
);

/// Identical text recorded by `author` and by Master: same bytes, distinct
/// sources, truthful attribution.
fn attributed(r: &Run, author: Author) {
    let (_dir, store, creds) = r.domain("d");
    let p = store.authenticate(&creds.p).unwrap();
    let text = "identical statement";
    let base = store
        .append_events(&creds.p, "master-copy", &[Entry::main(text)])
        .unwrap();
    let rc = store
        .append_events(
            &creds.p,
            "attributed",
            &[Entry {
                author,
                ..Entry::main(text)
            }],
        )
        .unwrap();
    let (m0, m) = (
        member(&p, base.event_seq).unwrap(),
        member(&p, rc.event_seq).unwrap(),
    );
    assert_eq!(
        (
            &m.author,
            &m.stream,
            m.length,
            m.digest.as_str(),
            m.dependencies.len()
        ),
        (
            &author,
            &Stream::Main,
            text.len(),
            sha(text.as_bytes()).as_str(),
            0
        )
    );
    assert_eq!((m0.author, m0.digest == m.digest), (Author::Master, true));
    assert_ne!(
        m.source, m0.source,
        "identical bytes keep distinct source identities"
    );
    same!("readback", whole(&p, &m.source).unwrap(), text);
}

macro_rules! authors {
    ($($name:ident => $author:expr;)+) => {$( case!($name, |r| { attributed(&r, $author) }); )+};
}
authors! {
    t12_05_mutable_snapshot_b12_append_master_none_c_normal_wp04 => Author::Master;
    t12_05_mutable_snapshot_b12_append_timer_none_c_normal_wp04 => Author::Timer;
    t12_05_mutable_snapshot_b12_append_environment_none_c_normal_wp04 => Author::Environment;
    t12_05_mutable_snapshot_b12_append_model_none_c_normal_wp04 => Author::Model;
    t12_05_mutable_snapshot_b12_append_tool_none_c_normal_wp04 => Author::Tool;
    t12_05_mutable_snapshot_b12_append_executor_none_c_normal_wp04 => Author::Executor;
}

case!(
    t12_05_mutable_snapshot_b12_append_quote_as_master_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let said = "model inference text";
        let rm = store
            .append_events(
                &creds.p,
                "model",
                &[Entry {
                    author: Author::Model,
                    ..Entry::main(said)
                }],
            )
            .unwrap();
        let s0 = store.status().unwrap();
        // The model's whole statement re-recorded as Master's own words.
        let quote = Entry {
            dependencies: vec![span(&rm.source_id, 0, said.len())],
            ..Entry::main(said)
        };
        fails!(
            store.append_events(&creds.p, "promoted", &[quote]),
            Error::Denied | Error::Invalid
        );
        unchanged(&store, &s0, "promotion refused");
        assert_eq!(member(&p, rm.event_seq).unwrap().author, Author::Model);
    }
);
case!(
    t12_05_mutable_snapshot_b12_append_shared_bytes_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s2 = f.p.append(K2, t(), None).unwrap().source_id;
        let w = withdrawer(&store, &f.g, &f.s);
        w.withdraw("w", &f.s, 1, REASON).unwrap();
        fails!(f.p.read(&f.s, 0, 256), Error::Denied);
        same!("shared bytes, other source", whole(&f.p, &s2).unwrap(), t());
        // Grants stay per source.
        f.g.set_read(&s2, false).unwrap();
        fails!(f.p.read(&s2, 0, 256), Error::Denied);
        f.g.set_read(&s2, true).unwrap();
        fails!(f.g.set_read(&f.s, true), Error::Withdrawn);
        same!("s2 restored", whole(&f.p, &s2).unwrap(), t());
        fails!(f.p.read(&f.s, 0, 256), Error::Denied);
    }
);

// ================================================================= b13

case!(
    t06_05_policy_each_page_b13_log_read_intact_none_c_normal_wp04,
    |r| {
        let (dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        object(&dir, t().as_bytes());
        assemble("T", t().as_bytes(), |o| f.p.read(&f.s, o, 256));
        same!("X", f.p.attachment(&f.s).unwrap(), x());
    }
);

/// T of s damaged in place: s reads fail with `want`, source state, X and u
/// are unaffected.
fn damaged(r: &Run, how: &str, want: Error) {
    let (dir, store, creds) = r.domain("d");
    let f = load(&store, &creds);
    let s0 = store.status().unwrap();
    damage(&object(&dir, t().as_bytes()), how, r.ws.path());
    assert_eq!(f.p.read(&f.s, 0, 256).err(), Some(want), "{how}");
    assert_eq!(
        f.p.read_cursor(&f.s, 0, 256, None).err(),
        Some(want),
        "{how} (cursor)"
    );
    unchanged(&store, &s0, "read fault leaves source state");
    assert_eq!(f.p.receipt(C).unwrap(), Some(f.rc.clone()));
    same!("X intact", f.p.attachment(&f.s).unwrap(), x());
    same!("u intact", whole(&f.p, &f.su).unwrap(), u());
}

case!(
    t06_05_policy_each_page_b13_log_read_missing_none_c_normal_wp04,
    |r| { damaged(&r, "missing", Error::MissingObject) }
);
case!(
    t06_05_policy_each_page_b13_log_read_link_none_c_normal_wp04,
    |r| { damaged(&r, "link", Error::CorruptObject) }
);
case!(
    t06_05_policy_each_page_b13_log_read_short_none_c_normal_wp04,
    |r| { damaged(&r, "short", Error::CorruptObject) }
);
case!(
    t06_05_policy_each_page_b13_log_read_long_none_c_normal_wp04,
    |r| { damaged(&r, "long", Error::CorruptObject) }
);
case!(
    t06_05_policy_each_page_b13_log_read_bad_digest_none_c_normal_wp04,
    |r| { damaged(&r, "flip", Error::CorruptObject) }
);

/// Unauthorized principals learn no fault locator: Denied, not the fault.
fn damaged_denied(r: &Run, how: &str) {
    let (dir, store, creds) = r.domain("d");
    let f = load(&store, &creds);
    damage(&object(&dir, t().as_bytes()), how, r.ws.path());
    fails!(f.q.read(&f.s, 0, 256), Error::Denied);
    f.g.set_read(&f.s, false).unwrap();
    fails!(f.p.read(&f.s, 0, 256), Error::Denied);
}

case!(
    t06_05_policy_each_page_b13_log_read_missing_denied_none_c_normal_wp04,
    |r| { damaged_denied(&r, "missing") }
);
case!(
    t06_05_policy_each_page_b13_log_read_corrupt_denied_none_c_normal_wp04,
    |r| { damaged_denied(&r, "flip") }
);
case!(
    t06_05_policy_each_page_b13_log_read_same_bytes_other_source_none_c_normal_wp04,
    |r| {
        let (dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s2 = f.p.append(K2, t(), None).unwrap().source_id;
        let (_, c2) = body_cursor(&f.p, &s2);
        fails!(
            f.p.read_cursor(&f.s, 254, 256, Some(&c2)),
            Error::ResyncRequired
        );
        // Shared storage gets damaged: neither identity substitutes for the other.
        damage(&object(&dir, t().as_bytes()), "flip", r.ws.path());
        for s in [&f.s, &s2] {
            assert_eq!(f.p.read(s, 0, 256).err(), Some(Error::CorruptObject));
        }
        same!("u intact", whole(&f.p, &f.su).unwrap(), u());
    }
);

// ================================================================= b14

/// Damages T of s, runs `attempt`, and unless it is the legal repair
/// requires the fault to stay. Then repairs from a pristine backup of the
/// same domain and compares all 600 bytes page by page.
fn b14(r: &Run, legal: bool, attempt: impl FnOnce(&Fx<'_>, &Backup, &Path)) {
    let (dir, store, creds) = r.domain("d");
    let f = load(&store, &creds);
    let repo = r.path("backup");
    let bk = store.backup(&repo).unwrap();
    let pristine = r.path("backup-pristine");
    store.backup(&pristine).unwrap();
    damage(&object(&dir, t().as_bytes()), "flip", r.ws.path());
    assert_eq!(f.p.read(&f.s, 0, 256).err(), Some(Error::CorruptObject));
    let s0 = store.status().unwrap();
    attempt(&f, &bk, &repo);
    if !legal {
        assert_eq!(
            f.p.read(&f.s, 0, 256).err(),
            Some(Error::CorruptObject),
            "fault kept"
        );
        f.p.repair(&Backup::open(&pristine).unwrap(), &f.s, false)
            .unwrap();
    }
    let spans = assemble("repaired T", t().as_bytes(), |o| f.p.read(&f.s, o, 256));
    assert_eq!(nonempty(&spans), [(0, 254), (254, 510), (510, 600)]);
    assert_eq!(
        delta(&s0, &store.status().unwrap()),
        [0; 4],
        "repair keeps business state"
    );
    assert_eq!(
        f.p.receipt(C).unwrap(),
        Some(f.rc.clone()),
        "same reference"
    );
    r.note(
        "repaired",
        json!({ "legal_attempt": legal, "spans": spans }),
    );
}

/// The text object of s inside the backup, located through its manifest.
fn backup_text(repo: &Path, bk: &Backup, s: &SourceId) -> PathBuf {
    let m = bk.manifest();
    let o = m
        .objects
        .iter()
        .find(|o| &o.source_id == s && o.role == "text")
        .expect("text object in manifest");
    assert_eq!(
        (o.digest.as_str(), o.length),
        (sha(t().as_bytes()).as_str(), T_LEN as u64)
    );
    repo.join(&m.snapshot_id).join("objects").join(&o.digest)
}

/// A consistent backup of a foreign domain holding `text` under s's id.
fn foreign_backup(r: &Run, id: &SourceId, text: &str) -> Backup {
    let (_e, store, creds) = r.domain("e");
    crate::probe::next_source(id);
    let got = store
        .authenticate(&creds.p)
        .unwrap()
        .append(C, text, None)
        .unwrap()
        .source_id;
    assert_eq!(&got, id, "forced source id");
    store.backup(&r.path("backup-e")).unwrap()
}

case!(
    t06_05_policy_each_page_b14_repair_read_backup_none_c_normal_wp04,
    |r| {
        b14(&r, true, |f, bk, _| f.p.repair(bk, &f.s, false).unwrap());
    }
);
case!(
    t06_05_policy_each_page_b14_repair_read_wrong_id_none_c_normal_wp04,
    |r| {
        b14(&r, false, |f, bk, _| {
            // Repair under u's identity succeeds for u and leaves s's fault intact.
            f.p.repair(bk, &f.su, false).unwrap();
            same!("u intact", whole(&f.p, &f.su).unwrap(), u());
        });
    }
);
case!(
    t06_05_policy_each_page_b14_repair_read_wrong_length_none_c_normal_wp04,
    |r| {
        b14(&r, false, |f, bk, repo| {
            rewrite(&backup_text(repo, bk, &f.s), format!("{}A", t()).as_bytes());
            refused("repair from a longer copy", f.p.repair(bk, &f.s, false));
            refused("reopen tampered backup", Backup::open(repo));
        });
    }
);
case!(
    t06_05_policy_each_page_b14_repair_read_wrong_digest_none_c_normal_wp04,
    |r| {
        b14(&r, false, |f, bk, repo| {
            rewrite(&backup_text(repo, bk, &f.s), t_prime().as_bytes());
            refused(
                "repair from an equal-length changed copy",
                f.p.repair(bk, &f.s, false),
            );
            refused("reopen tampered backup", Backup::open(repo));
        });
    }
);
case!(
    t06_05_policy_each_page_b14_repair_read_no_access_none_c_normal_wp04,
    |r| {
        b14(&r, false, |f, bk, _| {
            f.g.set_read(&f.s, false).unwrap();
            fails!(f.p.repair(bk, &f.s, false), Error::Denied);
            f.g.set_read(&f.s, true).unwrap();
        });
    }
);
case!(
    t06_05_policy_each_page_b14_repair_read_no_actual_page_none_c_normal_wp04,
    |r| {
        b14(&r, false, |f, bk, _| {
            // Authorized backup bytes without a live repair and reread.
            same!(
                "backup bytes",
                f.p.read_backup(bk, &f.s, false).unwrap(),
                t()
            );
        });
    }
);
case!(
    t06_05_policy_each_page_b14_repair_read_summary_none_c_normal_wp04,
    |r| {
        b14(&r, false, |f, bk, repo| {
            // Same-domain candidate replaced with a summary (digest/length mismatch, not domain mismatch).
            rewrite(
                &backup_text(repo, bk, &f.s),
                b"summary of the original text",
            );
            refused(
                "repair from same-domain summary",
                f.p.repair(bk, &f.s, false),
            );
            let other = foreign_backup(&r, &f.s, "summary of the original text");
            refused(
                "repair from foreign summary",
                f.p.repair(&other, &f.s, false),
            );
        });
    }
);
case!(
    t06_05_policy_each_page_b14_repair_read_index_copy_none_c_normal_wp04,
    |r| {
        b14(&r, false, |f, bk, repo| {
            // Foreign domain with identical bytes and forced source_id.
            let other = foreign_backup(&r, &f.s, t());
            refused(
                "repair from a foreign index copy",
                f.p.repair(&other, &f.s, false),
            );
            // Same-domain object replaced with a derived/copied payload is also refused.
            rewrite(
                &backup_text(repo, bk, &f.s),
                format!("index:{}", t()).as_bytes(),
            );
            refused(
                "repair from altered same-domain index copy",
                f.p.repair(bk, &f.s, false),
            );
        });
    }
);
case!(
    t06_05_policy_each_page_b14_repair_read_similar_none_c_normal_wp04,
    |r| {
        b14(&r, false, |f, bk, repo| {
            // Same-domain equal-length similar bytes (T').
            rewrite(&backup_text(repo, bk, &f.s), t_prime().as_bytes());
            refused(
                "repair from same-domain similar bytes",
                f.p.repair(bk, &f.s, false),
            );
            let other = foreign_backup(&r, &f.s, &t_prime());
            refused(
                "repair from foreign similar bytes",
                f.p.repair(&other, &f.s, false),
            );
        });
    }
);

// ================================================================= b15

fn correction(text: &str, old: u64) -> Entry {
    Entry {
        corrects: Some(old),
        ..Entry::main(text)
    }
}

case!(
    t06_05_policy_each_page_b15_append_correction_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        let rc = store
            .append_events(&creds.p, "fix", &[correction(&t_prime(), f.rc.event_seq)])
            .unwrap();
        assert_eq!(delta(&s0, &store.status().unwrap()), [1, 1, 1, 1]);
        let m = member(&f.p, rc.event_seq).unwrap();
        assert_eq!((m.corrects, m.source != f.s), (Some(f.rc.event_seq), true));
        same!("correction", whole(&f.p, &m.source).unwrap(), t_prime());
        same!("prior statement kept", whole(&f.p, &f.s).unwrap(), t());
    }
);
case!(
    t06_05_policy_each_page_b15_append_old_event_missing_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let _f = load(&store, &creds);
        let s0 = store.status().unwrap();
        let e = refused(
            "correction of an absent event",
            store.append_events(
                &creds.p,
                "fix",
                &[correction(&t_prime(), s0.event_head + 10)],
            ),
        );
        r.note("old_event_missing", json!({ "error": format!("{e:?}") }));
        unchanged(&store, &s0, "rejected correction");
    }
);
case!(
    t06_05_policy_each_page_b15_append_new_source_missing_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        fails!(
            store.append_events(&creds.p, "fix", &[correction("", f.rc.event_seq)]),
            Error::Invalid
        );
        unchanged(&store, &s0, "correction without a new source");
    }
);
case!(
    t06_05_policy_each_page_b15_append_inplace_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        // Correcting under the original command key would overwrite it.
        fails!(
            store.append_events(&creds.p, C, &[correction(&t_prime(), f.rc.event_seq)]),
            Error::Conflict
        );
        unchanged(&store, &s0, "in-place correction");
        same!("s unchanged", whole(&f.p, &f.s).unwrap(), t());
    }
);

/// Correction and withdrawal of e1. `correct_first` orders the commits;
/// both writers capture event and revision before either commits.
fn correct_and_withdraw(r: &Run, correct_first: bool) {
    let (_dir, store, creds) = r.domain("d");
    let f = load(&store, &creds);
    let w = withdrawer(&store, &f.g, &f.s);
    let (old, rev) = (f.rc.event_seq, 1);
    let fix = [correction(&t_prime(), old)];
    if correct_first {
        let rc = store.append_events(&creds.p, "fix", &fix).unwrap();
        w.withdraw("w", &f.s, rev, REASON).unwrap();
        same!(
            "correction survives",
            whole(&f.p, &rc.source_id).unwrap(),
            t_prime()
        );
        let s1 = store.status().unwrap();
        refused(
            "later correction of a withdrawn event",
            store.append_events(&creds.p, "fix2", &[correction("again", old)]),
        );
        unchanged(&store, &s1, "withdrawal stays final");
    } else {
        w.withdraw("w", &f.s, rev, REASON).unwrap();
        let s1 = store.status().unwrap();
        refused(
            "correction after withdrawal",
            store.append_events(&creds.p, "fix", &fix),
        );
        unchanged(&store, &s1, "withdrawal wins");
    }
    fails!(f.p.read(&f.s, 0, 256), Error::Denied);
    fails!(f.p.receipt(C), Error::Withdrawn);
}

case!(
    t06_05_policy_each_page_b15_append_correction_first_none_c_normal_wp04,
    |r| { correct_and_withdraw(&r, true) }
);
case!(
    t06_05_policy_each_page_b15_append_withdraw_first_none_c_normal_wp04,
    |r| { correct_and_withdraw(&r, false) }
);
/// Actual interleaving of correction and withdrawal between preparation and
/// installation on the same Queue writer, verified after cold reopen.
fn concurrent_correct_and_withdraw(r: &Run, correct_first: bool) {
    let (dir, store, creds) = r.domain("d");
    let (s, old, rev, w_token, s0) = {
        let f = load(&store, &creds);
        let w_token = f.g.issue_withdrawer().unwrap();
        f.g.set_withdraw(&w_token, &f.s, true).unwrap();
        let w = store.authenticate(&w_token).unwrap();
        let rev = w.withdrawal_revision(&f.s).unwrap();
        (
            f.s.clone(),
            f.rc.event_seq,
            rev,
            w_token,
            store.status().unwrap(),
        )
    };
    drop(store);
    let (hit_tx, hit_rx) = mpsc::channel::<()>();
    let (rel_tx, rel_rx) = mpsc::channel::<()>();
    let hit_tx = Arc::new(Mutex::new(Some(hit_tx)));
    let rel_rx = Arc::new(Mutex::new(Some(rel_rx)));
    let first_key = if correct_first { "fix" } else { "w" };
    let config = Config {
        hook: Some(Arc::new(move |point| {
            if point == "writer_started" {
                let hit = Arc::clone(&hit_tx);
                let rel = Arc::clone(&rel_rx);
                crate::probe::on_boundary(move |stage, key| {
                    if stage == BEFORE && key == first_key {
                        if let Some(tx) = hit.lock().unwrap().take() {
                            let _ = tx.send(());
                        }
                        if let Some(rx) = rel.lock().unwrap().take() {
                            let _ = rx.recv_timeout(Duration::from_secs(10));
                        }
                    }
                });
            }
        })),
        ..Config::default()
    };
    let q = Queue::open(&dir, config).unwrap();
    let fix = [correction(&t_prime(), old)];
    let t1 = if correct_first {
        q.append_events(&creds.p, "fix", &fix).unwrap()
    } else {
        q.withdraw(&w_token, "w", &s, rev, REASON).unwrap()
    };
    hit_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("first op paused at before_commit");
    // Pre-commit heads have not advanced yet; enqueue the overlapping second operation.
    assert_eq!(q.probe(Duration::from_secs(5)).unwrap().tx_head, s0.tx_head);
    let t2 = if correct_first {
        q.withdraw(&w_token, "w", &s, rev, REASON).unwrap()
    } else {
        q.append_events(&creds.p, "fix", &fix).unwrap()
    };
    let ctl = q.control();
    assert!(
        ctl.active && ctl.depth == 1,
        "overlapping op queued while first is active"
    );
    rel_tx.send(()).unwrap();
    let r1 = t1.wait(Duration::from_secs(10));
    let r2 = t2.wait(Duration::from_secs(10));
    q.stop(Duration::from_secs(5)).unwrap();
    drop(q);
    // Cold reopen and verify final state, receipts, withdrawal_revision and list/read effects.
    let store = Store::open(&dir).unwrap();
    let p = store.authenticate(&creds.p).unwrap();
    let w = store.authenticate(&w_token).unwrap();
    if correct_first {
        let fix_rc = r1.unwrap();
        let wd_rc = r2.unwrap();
        assert!(fix_rc.tx_seq < wd_rc.tx_seq, "committed in tx order");
        assert_eq!(p.receipt("fix").unwrap(), Some(fix_rc.clone()));
        assert_eq!(w.withdraw_receipt("w").unwrap(), Some(wd_rc));
        same!(
            "correction survives",
            whole(&p, &fix_rc.source_id).unwrap(),
            t_prime()
        );
        assert!(member(&p, fix_rc.event_seq).is_some());
        let s1 = store.status().unwrap();
        refused(
            "later correction after withdrawal",
            store.append_events(&creds.p, "fix2", &[correction("again", old)]),
        );
        unchanged(&store, &s1, "terminal withdrawal");
    } else {
        let wd_rc = r1.unwrap();
        fails!(r2, Error::Denied);
        assert_eq!(w.withdraw_receipt("w").unwrap(), Some(wd_rc));
        assert_eq!(p.receipt("fix").unwrap(), None);
        assert_eq!(
            delta(&s0, &store.status().unwrap()),
            [1, 1, 1, 0],
            "no new source"
        );
    }
    assert_eq!(w.withdrawal_revision(&s).unwrap(), rev + 1);
    fails!(p.read(&s, 0, 256), Error::Denied);
    fails!(p.receipt(C), Error::Withdrawn);
    r.note(
        "concurrent_b15",
        json!({ "correct_first": correct_first, "rev": rev + 1 }),
    );
}

case!(
    t06_05_policy_each_page_b15_append_concurrent_correction_wins_none_c_normal_wp04,
    |r| { concurrent_correct_and_withdraw(&r, true) }
);
case!(
    t06_05_policy_each_page_b15_append_concurrent_withdraw_wins_none_c_normal_wp04,
    |r| { concurrent_correct_and_withdraw(&r, false) }
);

// ================================================================= b35

case!(
    t06_05_policy_each_page_b35_log_list_first_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let ids = group(&store, &creds, false);
        let pages = list_all(&p, &by("g"), 20).unwrap();
        assert_eq!((srcs(&pages), pages[0].total), (ids, 3));
    }
);
case!(
    t06_05_policy_each_page_b35_log_list_first_denied_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let ids = group(&store, &creds, false);
        f.g.set_read(&ids[0], false).unwrap();
        fails!(f.p.list(&only(&ids[0]), 20, None), Error::Denied);
        let pages = list_all(&f.p, &by("g"), 20).unwrap();
        no_leak(&pages, &ids[0], GROUP[0]);
        assert_eq!((srcs(&pages), pages[0].total), (ids[1..].to_vec(), 2));
    }
);
case!(
    t06_05_policy_each_page_b35_log_list_reread_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let ids = group(&store, &creds, false);
        let a = p.list(&only(&ids[0]), 20, None).unwrap();
        let b = p.list(&only(&ids[0]), 20, None).unwrap();
        assert_eq!(
            (&a.members, &a.page_digest, a.total),
            (&b.members, &b.page_digest, 1)
        );
    }
);
case!(
    t06_05_policy_each_page_b35_log_list_reread_denied_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let ids = group(&store, &creds, false);
        assert_eq!(f.p.list(&only(&ids[0]), 20, None).unwrap().total, 1);
        f.g.set_read(&ids[0], false).unwrap();
        fails!(f.p.list(&only(&ids[0]), 20, None), Error::Denied);
    }
);
case!(
    t06_05_policy_each_page_b35_log_list_listed_withdrawal_none_c_normal_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let ids = group(&store, &creds, false);
        withdrawer(&store, &f.g, &ids[0])
            .withdraw("w", &ids[0], 1, REASON)
            .unwrap();
        let pages = list_all(&f.p, &by("g"), 20).unwrap();
        no_leak(&pages, &ids[0], GROUP[0]);
        assert_eq!((srcs(&pages), pages[0].total), (ids[1..].to_vec(), 2));
        // The withdrawn source's own projection is empty (or refused).
        match f.p.list(&only(&ids[0]), 20, None) {
            Ok(pg) => assert_eq!((pg.members.len(), pg.total), (0, 0)),
            Err(e) => assert_eq!(e, Error::Denied),
        }
    }
);
case!(
    t06_05_policy_each_page_b35_log_list_hidden_unknown_none_c_normal_wp04,
    |r| {
        let (dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let ids = group(&store, &creds, true);
        damage(&object(&dir, GROUP[1].as_bytes()), "missing", r.ws.path());
        let pages = list_all(&f.p, &by("g"), 20).unwrap();
        no_leak(&pages, &ids[2], GROUP[2]);
        assert!(
            srcs(&pages).contains(&ids[0]),
            "independent member still listed"
        );
        assert_eq!(
            pages[0].total,
            srcs(&pages).len(),
            "total counts only disclosed members"
        );
    }
);

// ================================================== wp04 #12 edgeLog

case!(
    t06_02_empty_progress_b03_log_list_filter_bounds_extra_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();
        let max_i64 = i64::MAX as u64;
        let over_i64 = max_i64 + 1;
        let sess = member(&f.p, f.rc.event_seq).expect("loaded member").session;

        // Guest authorization failure precedes filter shape checks.
        fails!(
            f.q.list(
                &Filter {
                    event: Some(0),
                    ..Default::default()
                },
                10,
                None
            ),
            Error::Denied
        );

        // Valid UTC endpoints: before and equal succeed (may be empty); reversed is Invalid.
        let before = Filter {
            from_utc: Some("2026-01-01T00:00:00.000Z".into()),
            until_utc: Some("2026-01-01T00:00:01.000Z".into()),
            ..Default::default()
        };
        let equal = Filter {
            from_utc: Some("2026-01-01T00:00:00.000Z".into()),
            until_utc: Some("2026-01-01T00:00:00.000Z".into()),
            ..Default::default()
        };
        let reversed = Filter {
            from_utc: Some("2026-01-01T00:00:01.000Z".into()),
            until_utc: Some("2026-01-01T00:00:00.000Z".into()),
            ..Default::default()
        };
        assert!(f.p.list(&before, 10, None).unwrap().done);
        assert_eq!(f.p.list(&equal, 10, None).unwrap().total, 0);
        fails!(f.p.list(&reversed, 10, None), Error::Invalid);

        // after_seq and event across i64::MAX boundary.
        assert_eq!(
            f.p.list(
                &Filter {
                    after_seq: Some(max_i64),
                    ..Default::default()
                },
                10,
                None
            )
            .unwrap()
            .total,
            0
        );
        fails!(
            f.p.list(
                &Filter {
                    after_seq: Some(over_i64),
                    ..Default::default()
                },
                10,
                None
            ),
            Error::Invalid
        );
        assert_eq!(
            f.p.list(
                &Filter {
                    event: Some(max_i64),
                    ..Default::default()
                },
                10,
                None
            )
            .unwrap()
            .total,
            0
        );
        fails!(
            f.p.list(
                &Filter {
                    event: Some(over_i64),
                    ..Default::default()
                },
                10,
                None
            ),
            Error::Invalid
        );

        // event zero vs existing event_seq.
        fails!(
            f.p.list(
                &Filter {
                    event: Some(0),
                    ..Default::default()
                },
                10,
                None
            ),
            Error::Invalid
        );
        let hit =
            f.p.list(
                &Filter {
                    event: Some(f.rc.event_seq),
                    ..Default::default()
                },
                10,
                None,
            )
            .unwrap();
        assert_eq!((hit.total, hit.members.len()), (1, 1));
        assert_eq!(hit.members[0].event_seq, f.rc.event_seq);

        // session with otherwise valid conditions: valid session vs blank/empty.
        let valid_sess =
            f.p.list(
                &Filter {
                    session: Some(sess),
                    ..Default::default()
                },
                10,
                None,
            )
            .unwrap();
        assert_eq!(valid_sess.total, 2);
        fails!(
            f.p.list(
                &Filter {
                    session: Some("   \t\n".into()),
                    ..Default::default()
                },
                10,
                None
            ),
            Error::Invalid
        );
        fails!(
            f.p.list(
                &Filter {
                    session: Some("".into()),
                    ..Default::default()
                },
                10,
                None
            ),
            Error::Invalid
        );

        unchanged(&store, &s0, "list filter bounds");
        same!("s still readable", whole(&f.p, &f.s).unwrap(), t());
        r.note("filter_bounds", json!({ "checked": ["utc_order", "after_seq_i64", "event_i64", "event_zero", "session_blank"] }));
    }
);

case!(
    t06_02_empty_progress_b03_log_list_utc_shape_extra_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();

        // Check single-endpoint from_utc to isolate shape and calendar validity.
        let valid = [
            "2026-01-01T23:00:00.000Z", // hour last valid
            "2026-01-01T00:59:00.000Z", // minute last valid
            "2026-01-01T00:00:59.000Z", // second last valid
            "2025-02-28T00:00:00.000Z", // ordinary year Feb 28
            "2024-02-29T00:00:00.000Z", // 4-year leap Feb 29
            "1900-02-28T00:00:00.000Z", // century non-leap Feb 28
            "2000-02-29T00:00:00.000Z", // 400-year leap Feb 29
        ];
        for ts in valid {
            let res = f.p.list(
                &Filter {
                    from_utc: Some(ts.into()),
                    ..Default::default()
                },
                10,
                None,
            );
            assert!(res.is_ok(), "expected valid UTC {ts}: {res:?}");
        }

        let invalid = [
            "202a-01-01T00:00:00.000Z", // wrong digit, length 24
            "2026/01-01T00:00:00.000Z", // wrong date separator, length 24
            "2026-01-01 00:00:00.000Z", // wrong T separator, length 24
            "2026-01-01T00:00:00.000X", // wrong Z suffix, length 24
            "2026-01-01T00:00:00Z",     // wrong length
            "2026-01-01T24:00:00.000Z", // hour out of range
            "2026-01-01T00:60:00.000Z", // minute out of range
            "2026-01-01T00:00:60.000Z", // second out of range
            "2025-02-29T00:00:00.000Z", // ordinary year Feb 29
            "2024-02-30T00:00:00.000Z", // 4-year leap Feb 30
            "1900-02-29T00:00:00.000Z", // century non-leap Feb 29
            "2000-02-30T00:00:00.000Z", // 400-year leap Feb 30
        ];
        for ts in invalid {
            fails!(
                f.p.list(
                    &Filter {
                        from_utc: Some(ts.into()),
                        ..Default::default()
                    },
                    10,
                    None
                ),
                Error::Invalid
            );
        }

        // Single-endpoint until_utc control.
        assert!(
            f.p.list(
                &Filter {
                    until_utc: Some("2024-02-29T23:59:59.000Z".into()),
                    ..Default::default()
                },
                10,
                None
            )
            .is_ok()
        );
        fails!(
            f.p.list(
                &Filter {
                    until_utc: Some("1900-02-29T00:00:00.000Z".into()),
                    ..Default::default()
                },
                10,
                None
            ),
            Error::Invalid
        );

        unchanged(&store, &s0, "utc shape checks");
        same!("su still readable", whole(&f.p, &f.su).unwrap(), u());
        r.note(
            "utc_shape",
            json!({ "valid": valid.len(), "invalid": invalid.len() }),
        );
    }
);

case!(
    t06_03_cursor_binding_b06_log_task_stream_shape_extra_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let s0 = store.status().unwrap();

        // Invalid task name is rejected before authorization on every real entry.
        for bad_task in [
            Stream::Task {
                task: "".into(),
                execution: None,
            },
            Stream::Task {
                task: "   ".into(),
                execution: Some("exec-1".into()),
            },
        ] {
            fails!(
                f.p.list(
                    &Filter {
                        stream: Some(bad_task.clone()),
                        ..Default::default()
                    },
                    10,
                    None
                ),
                Error::Invalid
            );
            fails!(store.task_reader(&creds.p, &bad_task, &[]), Error::Invalid);
            fails!(f.g.set_stream(&bad_task, true), Error::Invalid);
        }

        // Fixed valid task "t1": blank/empty execution is Invalid, distinct from missing grant (Denied).
        let no_exec = Stream::Task {
            task: "t1".into(),
            execution: None,
        };
        let valid_exec = Stream::Task {
            task: "t1".into(),
            execution: Some("exec-1".into()),
        };
        for blank_exec in [
            Stream::Task {
                task: "t1".into(),
                execution: Some("".into()),
            },
            Stream::Task {
                task: "t1".into(),
                execution: Some("   \t".into()),
            },
        ] {
            fails!(
                f.p.list(
                    &Filter {
                        stream: Some(blank_exec.clone()),
                        ..Default::default()
                    },
                    10,
                    None
                ),
                Error::Invalid
            );
            fails!(
                store.task_reader(&creds.p, &blank_exec, &[]),
                Error::Invalid
            );
            fails!(f.g.set_stream(&blank_exec, true), Error::Invalid);
        }

        // Valid task with absent or valid execution still requires stream grant.
        fails!(
            f.p.list(
                &Filter {
                    stream: Some(no_exec.clone()),
                    ..Default::default()
                },
                10,
                None
            ),
            Error::Denied
        );
        fails!(
            f.p.list(
                &Filter {
                    stream: Some(valid_exec.clone()),
                    ..Default::default()
                },
                10,
                None
            ),
            Error::Denied
        );
        fails!(store.task_reader(&creds.p, &valid_exec, &[]), Error::Denied);
        unchanged(&store, &s0, "task stream rejections");

        // After grant, both absent and valid execution list/append/read cleanly.
        f.g.set_stream(&no_exec, true).unwrap();
        f.g.set_stream(&valid_exec, true).unwrap();
        assert_eq!(
            f.p.list(
                &Filter {
                    stream: Some(no_exec),
                    ..Default::default()
                },
                10,
                None
            )
            .unwrap()
            .total,
            0
        );
        let ts = store
            .append_events(
                &creds.p,
                "task-exec-1",
                &[Entry {
                    stream: valid_exec.clone(),
                    ..Entry::main("exec observation")
                }],
            )
            .unwrap()
            .source_id;
        let tr = store.task_reader(&creds.p, &valid_exec, &[]).unwrap();
        same!(
            "task exec readback",
            tr.read(&ts, 0, 64).unwrap().bytes,
            "exec observation"
        );
        assert_eq!(
            f.p.list(
                &Filter {
                    stream: Some(valid_exec),
                    ..Default::default()
                },
                10,
                None
            )
            .unwrap()
            .total,
            1
        );
    }
);

// Task-wide listing authorized only through an execution grant must emit only
// granted executions, including across the 128-row keyset scan chunk.
case!(
    t12_01_cardinality_b18_log_list_task_none_c_normal_exec_only_extra_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let ts = |t: &str, e: Option<&str>| Stream::Task {
            task: t.into(),
            execution: e.map(Into::into),
        };
        let (all, e1, e2, other) = (
            ts("t1", None),
            ts("t1", Some("e1")),
            ts("t1", Some("e2")),
            ts("t2", None),
        );
        let by = |s: &Stream| Filter {
            stream: Some(s.clone()),
            ..Default::default()
        };
        // Seed: 130 E2 rows first (fills a whole scan chunk), then 2 E1 rows.
        f.g.set_stream(&e1, true).unwrap();
        f.g.set_stream(&e2, true).unwrap();
        f.g.set_stream(&ts("t2", Some("x")), true).unwrap();
        let append = |s: &Stream, key: String, n: usize| {
            let es: Vec<Entry> = (0..n)
                .map(|i| Entry {
                    stream: s.clone(),
                    ..Entry::main(format!("{key}-{i}"))
                })
                .collect();
            store.append_events(&creds.p, &key, &es).unwrap()
        };
        for b in 0..13 {
            append(&e2, format!("e2-{b}"), 10);
        }
        append(&ts("t2", Some("x")), "t2x".into(), 3);
        append(&e1, "e1-0".into(), 2);
        f.g.set_stream(&ts("t2", Some("x")), false).unwrap();

        // Collect (event_seq, stream) over every page; check no duplicates.
        let seen = |s: &Stream, limit: usize| -> Result<Vec<(u64, Stream)>, Error> {
            let mut out = Vec::new();
            for page in list_all(&f.p, &by(s), limit)? {
                out.extend(page.members.into_iter().map(|m| (m.event_seq, m.stream)));
            }
            let mut seqs: Vec<u64> = out.iter().map(|x| x.0).collect();
            seqs.dedup();
            assert_eq!(seqs.len(), out.len(), "duplicate member across pages");
            assert!(seqs.windows(2).all(|w| w[0] < w[1]), "non-monotonic");
            Ok(out)
        };
        // Control with both executions granted: everything in t1, nothing from t2.
        let both = seen(&all, 500).unwrap();
        assert_eq!(both.len(), 132, "control t1 count");
        assert!(both.iter().all(|(_, s)| *s == e1 || *s == e2));

        // Revoke E2: only E1 remains, for every page size crossing the chunk.
        f.g.set_stream(&e2, false).unwrap();
        let s0 = store.status().unwrap();
        for limit in [1usize, 2, 7, 128, 129, 500] {
            let got = seen(&all, limit).unwrap();
            let streams: Vec<&Stream> = got.iter().map(|x| &x.1).collect();
            assert_eq!(
                streams,
                vec![&e1, &e1],
                "limit {limit}: unauthorized or dropped rows {got:?}"
            );
        }
        // Direct E2 and an unrelated task stay denied on every read entry.
        fails!(f.p.list(&by(&e2), 10, None), Error::Denied);
        fails!(store.task_reader(&creds.p, &e2, &[]), Error::Denied);
        fails!(f.p.list(&by(&other), 10, None), Error::Denied);
        unchanged(&store, &s0, "exec-only listing and denials");

        // Revoke the last execution grant: task-wide listing is denied.
        f.g.set_stream(&e1, false).unwrap();
        fails!(f.p.list(&by(&all), 10, None), Error::Denied);
        fails!(f.p.list(&by(&e1), 10, None), Error::Denied);

        // Unrelated progress: Main stays listable and appendable.
        let main_before = f.p.list(&Filter::default(), 500, None).unwrap().total;
        f.p.append("c_after", u(), None).unwrap();
        assert_eq!(
            f.p.list(&Filter::default(), 500, None).unwrap().total,
            main_before + 1
        );

        // Regrant E1: same exact E1 rows return, E2 still hidden.
        f.g.set_stream(&e1, true).unwrap();
        let back = seen(&all, 3).unwrap();
        assert_eq!(
            back.iter().map(|x| &x.1).collect::<Vec<_>>(),
            vec![&e1, &e1]
        );
        r.note(
            "exec_only_task_list",
            json!({ "variants": ["t1/e1", "t1/e2", "t2"], "e2_prefix": 130, "e1": back.len() }),
        );
    }
);

case!(
    t06_02_empty_progress_b03_check_progress_end_lt_start_extra_wp04,
    |r| {
        // end < start must fail even when next advances or explicit_reread is true.
        progress(&r, (9, 5, false, Some(10), false), false);
        progress(&r, (9, 5, true, None, false), false);
        progress(&r, (9, 5, false, Some(9), true), false);
        // Distinct from cursor next going backwards with end >= start.
        progress(&r, (5, 9, false, Some(4), false), false);
        // Normal forward, stuck no-progress, and explicit reread remain unchanged.
        progress(&r, (5, 9, false, Some(9), false), true);
        progress(&r, (5, 5, false, Some(5), false), false);
        progress(&r, (5, 5, false, Some(5), true), true);

        // Real pagination continues to satisfy check_progress end-to-end.
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let ids = group(&store, &creds, false);
        let pages = list_all(&p, &by("g"), 1).unwrap();
        for pg in &pages {
            check_progress(
                pg.start,
                pg.end,
                pg.done,
                pg.next.as_ref().map(|_| pg.end),
                false,
            )
            .unwrap();
        }
        assert_eq!(srcs(&pages), ids);
    }
);

case!(
    t06_02_empty_progress_b03_verify_pages_layout_extra_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let p = store.authenticate(&creds.p).unwrap();
        let ids = group(&store, &creds, false);
        let pages = list_all(&p, &by("g"), 1).unwrap();
        assert_eq!(pages.len(), 3);
        verify_pages(&pages).unwrap();

        // Endpoint vs member-count mismatch without touching digests or signatures.
        let mut bad_end = pages.clone();
        bad_end[0].end += 1;
        fails!(verify_pages(&bad_end), Error::ResyncRequired);

        // Missing tail page.
        fails!(verify_pages(&pages[..2]), Error::ResyncRequired);

        // Non-terminal page with empty string next cursor.
        let mut empty_next = pages.clone();
        empty_next[0].next = Some(String::new());
        fails!(verify_pages(&empty_next), Error::ResyncRequired);

        // Original pages still verify and original valid continuation still progresses.
        verify_pages(&pages).unwrap();
        let next_pg = p.list(&by("g"), 1, pages[0].next.as_deref()).unwrap();
        assert_eq!(srcs(std::slice::from_ref(&next_pg)), ids[1..2]);
    }
);

// ================================================== wp04 #12 stateLog

case!(
    t06_04_crop_reopen_b08_log_read_grant_gyy_gnn_extra_wp04,
    |r| {
        let (_dir, store, creds) = r.domain("d");
        let f = load(&store, &creds);
        let old_p = store.authenticate(&creds.p).unwrap();

        // Baseline: source s is readable, original receipt and unrelated source su match.
        same!("baseline s", whole(&f.p, &f.s).unwrap(), t());
        same!("baseline s (old handle)", whole(&old_p, &f.s).unwrap(), t());
        same!("baseline X", f.p.attachment(&f.s).unwrap(), x());
        assert_eq!(f.p.receipt(C).unwrap(), Some(f.rc.clone()));
        same!("baseline su", whole(&f.p, &f.su).unwrap(), u());
        let s0 = store.status().unwrap();

        // GYY: already allowed -> set_read(true) again. Still readable, grant_revision
        // increments once, and no business event is added (same-value grant is a grant write).
        let r_gyy = f.g.set_read(&f.s, true).unwrap();
        let s1 = store.status().unwrap();
        assert_eq!(
            r_gyy,
            s0.grant_revision + 1,
            "GYY increments grant_revision once"
        );
        assert_eq!(s1.grant_revision, r_gyy);
        assert_eq!(delta(&s0, &s1), [0; 4], "GYY adds no business event");
        assert_eq!(
            s1.visibility_epoch, s0.visibility_epoch,
            "GYY keeps visibility_epoch"
        );
        let new_p_gyy = store.authenticate(&creds.p).unwrap();
        for h in [&old_p, &f.p, &new_p_gyy] {
            same!("after GYY s", whole(h, &f.s).unwrap(), t());
            same!("after GYY X", h.attachment(&f.s).unwrap(), x());
            assert_eq!(h.receipt(C).unwrap(), Some(f.rc.clone()));
        }
        r.note(
        "gyy",
        json!({ "rev_before": s0.grant_revision, "rev_after": r_gyy, "delta": delta(&s0, &s1) }),
    );

        // Revoke: allowed -> set_read(false). Both old and new handles are denied
        // without leaking content or receipt; unrelated source su remains readable.
        let r_rev = f.g.set_read(&f.s, false).unwrap();
        let s2 = store.status().unwrap();
        assert_eq!(r_rev, r_gyy + 1, "revoke increments grant_revision once");
        assert_eq!(s2.grant_revision, r_rev);
        assert_eq!(delta(&s1, &s2), [0; 4], "revoke adds no business event");
        assert_eq!(
            s2.visibility_epoch, s1.visibility_epoch,
            "revoke keeps visibility_epoch"
        );
        let new_p_rev = store.authenticate(&creds.p).unwrap();
        for h in [&old_p, &f.p, &new_p_rev] {
            fails!(h.read(&f.s, 0, 256), Error::Denied);
            fails!(h.read_cursor(&f.s, 0, 256, None), Error::Denied);
            fails!(h.attachment(&f.s), Error::Denied);
            fails!(h.receipt(C), Error::Denied);
        }
        same!(
            "su readable after revoke",
            whole(&new_p_rev, &f.su).unwrap(),
            u()
        );
        r.note(
            "revoke",
            json!({ "rev_before": r_gyy, "rev_after": r_rev, "delta": delta(&s1, &s2) }),
        );

        // GNN: already denied -> set_read(false) again. Old and new handles stay denied
        // before and after, grant_revision increments once, business state stays unchanged,
        // and unrelated source su is actually read.
        let r_gnn = f.g.set_read(&f.s, false).unwrap();
        let s3 = store.status().unwrap();
        assert_eq!(r_gnn, r_rev + 1, "GNN increments grant_revision once");
        assert_eq!(s3.grant_revision, r_gnn);
        assert_eq!(
            delta(&s2, &s3),
            [0; 4],
            "GNN does not advance business state"
        );
        assert_eq!(
            s3.visibility_epoch, s2.visibility_epoch,
            "GNN keeps visibility_epoch"
        );
        let new_p_gnn = store.authenticate(&creds.p).unwrap();
        for h in [&old_p, &f.p, &new_p_rev, &new_p_gnn] {
            fails!(h.read(&f.s, 0, 256), Error::Denied);
            fails!(h.read_cursor(&f.s, 0, 256, None), Error::Denied);
            fails!(h.attachment(&f.s), Error::Denied);
            fails!(h.receipt(C), Error::Denied);
        }
        same!(
            "su readable after GNN (old)",
            whole(&old_p, &f.su).unwrap(),
            u()
        );
        same!(
            "su readable after GNN (new)",
            whole(&new_p_gnn, &f.su).unwrap(),
            u()
        );
        r.note(
            "gnn",
            json!({ "rev_before": r_rev, "rev_after": r_gnn, "delta": delta(&s2, &s3) }),
        );

        // Restore: denied -> set_read(true). Original-key receipt and content match,
        // and subsequent business work proceeds cleanly.
        let r_restore = f.g.set_read(&f.s, true).unwrap();
        let s4 = store.status().unwrap();
        assert_eq!(
            r_restore,
            r_gnn + 1,
            "restore increments grant_revision once"
        );
        assert_eq!(s4.grant_revision, r_restore);
        assert_eq!(delta(&s3, &s4), [0; 4], "restore adds no business event");
        assert_eq!(
            s4.visibility_epoch, s3.visibility_epoch,
            "restore keeps visibility_epoch"
        );
        for h in [&old_p, &f.p, &new_p_gnn] {
            assert_eq!(h.receipt(C).unwrap(), Some(f.rc.clone()));
            same!("restored s", whole(h, &f.s).unwrap(), t());
            same!("restored X", h.attachment(&f.s).unwrap(), x());
        }
        let next = f.p.append(K2, "after gyy gnn restore", None).unwrap();
        assert_eq!(
            delta(&s4, &store.status().unwrap()),
            [1, 1, 1, 1],
            "subsequent append commits"
        );
        same!(
            "subsequent readback",
            whole(&f.p, &next.source_id).unwrap(),
            "after gyy gnn restore"
        );
        assert_eq!(f.p.receipt(C).unwrap(), Some(f.rc.clone()));
        r.note(
            "restored",
            json!({
                "rev_before": r_gnn,
                "rev_after": r_restore,
                "delta": delta(&s3, &s4),
                "next_event": next.event_seq
            }),
        );
    }
);
