//! WP04-B history pages, pinned views, snapshots, sync and WAL progress:
//! rows b07, b18–b29 and b37 of docs/architecture/acceptance/decisions/WP04-B.csv,
//! expectations frozen by WP04-B.en.md and docs/fix/2026-12-22-issue12-wp04/cases.en.md.
//!
//! One #[test] per CSV row, named from its first nine columns. Grouped rows share
//! a runner that dispatches on the CSV variant and names the row in every
//! assertion. Each test owns a disposable private domain under WP04_TEST_ROOT
//! (or a fresh temp dir). State is created and observed only through production
//! entries. The single direct SQLite use is an external short READ ONLY
//! transaction over core.sqlite3 that holds a real WAL snapshot (b28–b29).
//! Interrupted appends run in a child copy of the test, parked at the armed
//! boundary and SIGKILLed.
//!
//! Mappings where the log cannot express the CSV wording literally:
//! - Lost pinned version (b07 version_lost/reopen_lost, b20/b22 snapshot_lost,
//!   b24 pin_lost, b37 version_unavailable): tested under both original
//!   authority (expired cursor via limit_cursor, real directory-copy fork,
//!   missing/tampered manifest, or unverifiable member revision) and
//!   grant-revision retirement. Expect ResyncRequired.
//! - Withdrawn pinned member (b20/b22 remove, b21/b23 withdrawn,
//!   b37 latest_deleted): the old view must not continue (Denied and
//!   ResyncRequired both reject) and a fresh view omits the member.
//! - Explicit evidence gaps (not claimed as literal coverage):
//!   - b25 `reclaimable` / `protection_lost`: CAS objects have no public GC or
//!     reclaimable protection-loss trigger; `reclaimable` proves WAL reclamation
//!     only, and `protection_lost` exercises expired cursor / lost read grant as
//!     the closest fail-closed control rather than actual CAS object protection loss.
//!   - b29 `write_failure`: `Store` exposes `wal_observation()` and
//!     `Error::Stopped` on write failure, with no separate health-alert API.
//!
//! Isolated internal checks: b27 restore_epoch/takeover_id/principal alter a
//! single subject component on `View::verified_payload` against the genuine
//! "sync" watermark token (no public API mutates restore_epoch or takeover_id
//! or issues a second owner principal credential).

use crate::log::*;
use crate::trace::{Capability, Isolation};
use crate::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::rc::Rc;
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

type Pin = crate::log::Manifest;
type Key = (u64, SourceId);

const PAGE: usize = 20;
/// Freeze bound that is never waited for. ZERO is the failing control.
const AMPLE: Duration = Duration::from_secs(600);
const BIG: usize = 1 << 24;
/// Synthetic WalMonitor window in ms. Monitor clocks are inputs, never sleeps.
const W: u64 = 1_000;
const CHILD: &str = "WP04_PAGES_CHILD";
const HIT: &str = "WP04-PAGES-CUT ";
const KILL_KEY: &str = "cut";

macro_rules! rows {
    ($run:expr; $($name:ident = $variant:literal),+ $(,)?) => {$(
        #[test]
        fn $name() {
            if child(module_path!(), stringify!($name)) {
                return;
            }
            ($run)(stringify!($name), $variant);
        }
    )+};
}

// ------------------------------------------------------------------ fixture

fn scratch() -> tempfile::TempDir {
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => tempfile::Builder::new()
            .prefix("wp04-pages-")
            .tempdir_in(root),
        None => tempfile::tempdir(),
    }
    .expect("private scratch directory")
}

struct Dom {
    tmp: tempfile::TempDir,
    store: Store,
    creds: Credentials,
}

impl Dom {
    fn new() -> Dom {
        let tmp = scratch();
        let (store, creds) = Store::create(&tmp.path().join("d")).expect("create domain");
        Dom { tmp, store, creds }
    }
    fn dir(&self) -> PathBuf {
        self.tmp.path().join("d")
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
    /// Business heads and the grant revision.
    fn sigma(&self) -> [u64; 6] {
        let s = self.store.status().unwrap();
        [
            s.tx_head,
            s.event_head,
            s.events,
            s.receipts,
            s.sources,
            s.grant_revision,
        ]
    }
    /// Cold restart. Callers must authenticate again.
    fn reopen(self) -> Dom {
        let Dom { tmp, store, creds } = self;
        drop(store);
        let store = Store::open(&tmp.path().join("d")).expect("cold reopen");
        Dom { tmp, store, creds }
    }
    fn texts(&self, prefix: &str, n: usize) -> Vec<Receipt> {
        let p = self.p();
        (0..n)
            .map(|i| {
                p.append(&format!("{prefix}-{i}"), &body(prefix, i), None)
                    .unwrap()
            })
            .collect()
    }
    fn events(&self, key: &str, entries: &[Entry]) -> Receipt {
        self.store
            .append_events(&self.creds.p, key, entries)
            .unwrap()
    }
    fn grant(&self, stream: &Stream, allow: bool) {
        self.g().set_stream(stream, allow).unwrap();
    }
    fn withdraw(&self, source: &SourceId, key: &str) {
        let g = self.g();
        let token = g.issue_withdrawer().unwrap();
        g.set_withdraw(&token, source, true).unwrap();
        let w = self.store.authenticate(&token).unwrap();
        w.withdraw(key, source, 1, "wp04 pages").unwrap();
    }
    /// Retires the pinned grant revision without touching membership or p's access.
    fn retire_grant_revision(&self) {
        self.grant(&task("unrelated", None), true);
    }
    /// Reads, lists and rejections leave business state and grants unchanged.
    fn quiet<T>(&self, row: &str, f: impl FnOnce() -> T) -> T {
        let before = self.sigma();
        let out = f();
        assert_eq!(self.sigma(), before, "{row}: a read or rejection changed Σ");
        out
    }
}

fn body(prefix: &str, i: usize) -> String {
    format!("{prefix} body {i:03}")
}
fn task(t: &str, e: Option<&str>) -> Stream {
    Stream::Task {
        task: t.into(),
        execution: e.map(Into::into),
    }
}
/// Sample T of cases §1: 254 ASCII, “中”, 343 ASCII.
fn text_t() -> String {
    let mut t: String = (0..254u8).map(|i| char::from(b'a' + i % 26)).collect();
    t.push('中');
    t.extend((0..343u16).map(|j| char::from(b'A' + (j % 26) as u8)));
    assert_eq!(t.len(), 600);
    t
}
fn attachment_x() -> Vec<u8> {
    (0..1usize << 20)
        .map(|i| ((7 * i + 3) % 256) as u8)
        .collect()
}
fn ids(rs: &[Receipt]) -> Vec<Key> {
    rs.iter()
        .map(|r| (r.event_seq, r.source_id.clone()))
        .collect()
}
fn keys(ms: &[Member]) -> Vec<Key> {
    ms.iter().map(|m| (m.event_seq, m.source.clone())).collect()
}
fn flat(pages: &[ListPage]) -> Vec<Member> {
    pages
        .iter()
        .flat_map(|p| p.members.iter().cloned())
        .collect()
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn sha(b: &[u8]) -> String {
    hex(&Sha256::digest(b))
}
/// Independent set encoding: SHA-256 over u64-BE length + JSON of each member.
fn digest_of(members: &[Member]) -> String {
    let mut h = Sha256::new();
    for m in members {
        let b = serde_json::to_vec(m).unwrap();
        h.update((b.len() as u64).to_be_bytes());
        h.update(&b);
    }
    hex(&h.finalize())
}
fn flip(s: &mut String) {
    let c = s.pop().expect("nonempty token");
    s.push(if c == '0' { '1' } else { '0' });
}
fn scope_of(p: &Handle<'_>, stream: Stream, session: String, residency: u64) -> ManifestScope {
    ManifestScope {
        binding: p.binding().unwrap(),
        stream,
        session,
        residency,
    }
}
fn item_of(r: &Receipt, rev: u64, projection: Option<Projection>) -> ManifestItem {
    ManifestItem {
        event_seq: r.event_seq,
        source: r.source_id.clone(),
        rev,
        projection,
    }
}
fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn utc_now() -> String {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let (s, ms) = (t.as_secs() as i64, t.subsec_millis());
    let (days, sod) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{ms:03}Z",
        sod / 3600,
        sod % 3600 / 60,
        sod % 60
    )
}

// ---------------------------------------------------------- page enumeration

enum Src {
    List(Filter),
    Manifest(Pin),
    Evidence(Pin),
}

impl Src {
    fn page(&self, h: &Handle<'_>, limit: usize, cursor: Option<&str>) -> Result<ListPage, Error> {
        match self {
            Src::List(f) => h.list(f, limit, cursor),
            Src::Manifest(m) => h.manifest_list(m, limit, cursor),
            Src::Evidence(m) => h.evidence_list(m, limit, cursor),
        }
    }
    fn all(&self, row: &str, h: &Handle<'_>, limit: usize) -> Result<Vec<ListPage>, Error> {
        walk(row, Vec::new(), |c| self.page(h, limit, c))
    }
    fn resume(
        &self,
        row: &str,
        h: &Handle<'_>,
        first: ListPage,
        limit: usize,
    ) -> Result<Vec<ListPage>, Error> {
        walk(row, vec![first], |c| self.page(h, limit, c))
    }
}

#[derive(Clone, Copy)]
enum Mode {
    List,
    Evidence,
}

fn view(mode: Mode, p: &Handle<'_>, f: &Filter) -> Src {
    match mode {
        Mode::List => Src::List(f.clone()),
        Mode::Evidence => Src::Evidence(p.freeze(f, 64, AMPLE).unwrap()),
    }
}

/// Follows `next` to done. Every page must advance or finish (check_progress).
fn walk(
    row: &str,
    mut pages: Vec<ListPage>,
    mut fetch: impl FnMut(Option<&str>) -> Result<ListPage, Error>,
) -> Result<Vec<ListPage>, Error> {
    loop {
        if let Some(last) = pages.last() {
            let next = last.next.as_ref().map(|_| last.end);
            assert_eq!(
                check_progress(last.start, last.end, last.done, next, false),
                Ok(()),
                "{row}: page [{}, {}) must advance or finish",
                last.start,
                last.end
            );
            if last.done {
                return Ok(pages);
            }
            assert!(
                pages.len() <= last.total + 1,
                "{row}: enumeration does not terminate"
            );
        }
        let cursor = pages.last().and_then(|p| p.next.clone());
        pages.push(fetch(cursor.as_deref())?);
    }
}

fn sizes(total: usize, size: usize) -> Vec<usize> {
    if total == 0 {
        return vec![0];
    }
    (0..total)
        .step_by(size)
        .map(|s| size.min(total - s))
        .collect()
}

/// Independent certification of a complete enumeration against the expected
/// ordered membership: intervals, totals, version, digests and termination.
fn audit(row: &str, pages: &[ListPage], want: &[Key], size: usize) {
    let all = flat(pages);
    assert_eq!(keys(&all), want, "{row}: members, order and total");
    let got: Vec<usize> = pages.iter().map(|p| p.members.len()).collect();
    assert_eq!(got, sizes(want.len(), size), "{row}: page sizes");
    let set = digest_of(&all);
    assert_eq!(
        list_digest(&all),
        set,
        "{row}: list_digest equals the independent encoding"
    );
    let mut at = 0;
    for (i, p) in pages.iter().enumerate() {
        let last = i + 1 == pages.len();
        assert_eq!(
            (p.start, p.end, p.total, p.upper),
            (at, at + p.members.len(), want.len(), pages[0].upper),
            "{row}: page {i} interval, total and version"
        );
        assert_eq!(
            (&p.page_digest, &p.set_digest),
            (&digest_of(&p.members), &set),
            "{row}: page {i} digests"
        );
        assert_eq!(
            (p.done, p.next.is_some()),
            (last, !last),
            "{row}: page {i} termination"
        );
        at = p.end;
    }
    assert!(
        all.iter().all(|m| m.event_seq <= pages[0].upper),
        "{row}: member above the pinned upper bound"
    );
    assert_eq!(
        verify_pages(pages),
        Ok(()),
        "{row}: verify_pages certifies the set"
    );
}

// ---------------------------------------------------------- SIGKILL children

fn libtest(module: &str, name: &str) -> String {
    module
        .split_once("::")
        .map_or(name.to_string(), |(_, rest)| format!("{rest}::{name}"))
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

struct ClearObserve;

impl Drop for ClearObserve {
    fn drop(&mut self) {
        crate::probe::observe(|_| {});
    }
}

fn nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

/// Child side: true when this process is the SIGKILL child of `name`. Runs the
/// production append and parks at the armed boundary for KILL_KEY.
fn child(module: &str, name: &str) -> bool {
    let Ok(spec) = std::env::var(CHILD) else {
        return false;
    };
    let parts: Vec<&str> = spec.splitn(5, '|').collect();
    let &[test, cut, op, nonce, dir] = &parts[..] else {
        panic!("malformed child spec");
    };
    assert_eq!(
        test,
        libtest(module, name),
        "child routed to the wrong test"
    );
    let dir = PathBuf::from(dir);
    let creds: Credentials =
        serde_json::from_slice(&std::fs::read(dir.with_extension("creds")).unwrap()).unwrap();
    let store = Store::open(&dir).unwrap();
    let cut = cut.to_string();
    let op_s = op.to_string();
    let nonce_s = nonce.to_string();
    crate::probe::on_boundary(move |stage, key| {
        if stage == cut && key == KILL_KEY {
            park(stage, key, &op_s, &nonce_s)
        }
    });
    let ok = match op {
        "one" => store
            .authenticate(&creds.p)
            .unwrap()
            .append(KILL_KEY, "interrupted body", None)
            .is_ok(),
        _ => store
            .append_events(
                &creds.p,
                KILL_KEY,
                &[Entry::main("interrupted a"), Entry::main("interrupted b")],
            )
            .is_ok(),
    };
    eprintln!("cut not reached (ok={ok})");
    true
}

fn park(stage: &str, key: &str, op: &str, nonce: &str) -> ! {
    let witness = json!({
        "nonce": nonce,
        "pid": std::process::id(),
        "stage": stage,
        "key": key,
        "op": op,
    });
    {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "\n{HIT}{witness}");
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

fn ev_component(raw: &str, label: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    assert!(
        !s.is_empty() && s != "." && s != "..",
        "{label}: invalid path component {raw:?}"
    );
    s
}

fn ev_run_id() -> &'static str {
    static RUN: OnceLock<String> = OnceLock::new();
    RUN.get_or_init(
        || match std::env::var("WP04_RUN").ok().filter(|v| !v.is_empty()) {
            Some(v) => ev_component(&v, "WP04_RUN"),
            None => {
                let secs = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                format!("run-{secs}-{}", std::process::id())
            }
        },
    )
}

fn ev_attempt_dir(row: &str) -> Option<PathBuf> {
    let root = std::env::var_os("WP04_EVIDENCE_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)?;
    assert!(
        root.is_absolute(),
        "{row}: WP04_EVIDENCE_DIR must be an absolute path: {}",
        root.display()
    );
    let candidate = std::env::var("WP04_CANDIDATE")
        .ok()
        .filter(|v| !v.is_empty())
        .map(|v| ev_component(&v, "WP04_CANDIDATE"))
        .unwrap_or_else(|| "uncommitted".to_string());
    let parent = root
        .join(candidate)
        .join(ev_run_id())
        .join(ev_component(row, "test_name"));
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&parent)
        .unwrap_or_else(|e| panic!("{row}: create evidence dir {}: {e}", parent.display()));
    for attempt in 1u32.. {
        let dir = parent.join(format!("{attempt:03}"));
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => return Some(dir),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("{row}: create attempt dir {}: {e}", dir.display()),
        }
    }
    unreachable!()
}

fn write_evidence(row: &str, dir: &Path, name: &str, value: &Value) {
    let path = dir.join(name);
    let mut bytes =
        serde_json::to_vec_pretty(value).unwrap_or_else(|e| panic!("{row}: serialize {name}: {e}"));
    bytes.push(b'\n');
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .unwrap_or_else(|e| panic!("{row}: open evidence file {}: {e}", path.display()));
    f.write_all(&bytes)
        .and_then(|()| f.flush())
        .unwrap_or_else(|e| panic!("{row}: write evidence file {}: {e}", path.display()));
}

/// Runs the append `op` in a child of this test, waits for the cut-hit witness
/// (bounded by WP04_CUTOFF_SECS, no sleeps), SIGKILLs it and reopens cold.
/// When `WP04_EVIDENCE_DIR` is set, writes raw witness/signal facts to
/// `<candidate>/<run>/<row>/<attempt>/cut_hit.json` and returns the attempt
/// directory for cold-reopen verification persistence (never logging credentials).
fn kill_at(module: &str, row: &str, d: Dom, cut: &str, op: &str) -> (Dom, Option<PathBuf>) {
    let ev_dir = ev_attempt_dir(row);
    let Dom { tmp, store, creds } = d;
    drop(store);
    let dir = tmp.path().join("d");
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dir.with_extension("creds"))
        .and_then(|mut f| f.write_all(&serde_json::to_vec(&creds).unwrap()))
        .expect("private credential file");
    let test = libtest(module, row);
    let nonce = format!("{}-{}", std::process::id(), nanos());
    let mut kid = Command::new(std::env::current_exe().unwrap())
        .args([test.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(
            CHILD,
            format!("{test}|{cut}|{op}|{nonce}|{}", dir.display()),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdin = kid.stdin.take();
    let out = kid.stdout.take().unwrap();
    let mut guard = ChildGuard {
        child: kid,
        _stdin: stdin,
        reaped: false,
    };
    let pid = guard.child.id();
    let (tx, rx) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(witness) = line.strip_prefix(HIT) {
                let _ = tx.send(witness.to_string());
            }
        }
    });
    let secs = std::env::var("WP04_CUTOFF_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(120);
    let hit = rx.recv_timeout(Duration::from_secs(secs));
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
    let Ok(line) = hit else {
        if let Some(ev) = ev_dir.as_deref() {
            write_evidence(
                row,
                ev,
                "cut_hit.json",
                &json!({
                    "test": row,
                    "cut": cut,
                    "op": op,
                    "cutoff_secs": secs,
                    "expected_nonce": nonce,
                    "expected_pid": pid,
                    "hit": false,
                    "witness": Value::Null,
                    "parked": parked,
                    "reaped": guard.reaped,
                    "signal": status.signal(),
                    "code": status.code(),
                    "exit_status": status.to_string(),
                }),
            );
        }
        panic!("{row}: UNKNOWN: no cut-hit at {cut} before the {secs}s cutoff (status {status:?})");
    };
    let w: Value = match serde_json::from_str(&line) {
        Ok(v) => v,
        Err(e) => {
            if let Some(ev) = ev_dir.as_deref() {
                write_evidence(
                    row,
                    ev,
                    "cut_hit.json",
                    &json!({
                        "test": row,
                        "cut": cut,
                        "op": op,
                        "cutoff_secs": secs,
                        "expected_nonce": nonce,
                        "expected_pid": pid,
                        "hit": true,
                        "witness_parse_error": e.to_string(),
                        "parked": parked,
                        "reaped": guard.reaped,
                        "signal": status.signal(),
                        "code": status.code(),
                        "exit_status": status.to_string(),
                    }),
                );
            }
            panic!("{row}: cut-hit witness JSON parse error: {e}");
        }
    };
    if let Some(ev) = ev_dir.as_deref() {
        write_evidence(
            row,
            ev,
            "cut_hit.json",
            &json!({
                "test": row,
                "cut": cut,
                "op": op,
                "cutoff_secs": secs,
                "expected_nonce": &nonce,
                "expected_pid": pid,
                "hit": true,
                "witness": &w,
                "parked": parked,
                "reaped": guard.reaped,
                "signal": status.signal(),
                "code": status.code(),
                "exit_status": status.to_string(),
            }),
        );
    }
    assert_eq!(
        (
            w["nonce"].as_str(),
            w["pid"].as_u64(),
            w["stage"].as_str(),
            w["key"].as_str(),
            w["op"].as_str(),
            parked,
        ),
        (
            Some(nonce.as_str()),
            Some(u64::from(pid)),
            Some(cut),
            Some(KILL_KEY),
            Some(op),
            true,
        ),
        "{row}: cut-hit witness belongs to this parked child"
    );
    assert_eq!(
        (status.signal(), status.code()),
        (Some(9), None),
        "{row}: child ended by SIGKILL"
    );
    let store = match Store::open(&dir) {
        Ok(s) => s,
        Err(e) => {
            if let Some(ev) = ev_dir.as_deref() {
                write_evidence(
                    row,
                    ev,
                    "cold_open.json",
                    &json!({
                        "test": row,
                        "cut": cut,
                        "op": op,
                        "cold_reopen_ok": false,
                        "error": format!("{e:?}"),
                    }),
                );
            }
            panic!("{row}: cold reopen after SIGKILL failed: {e:?}");
        }
    };
    (Dom { tmp, store, creds }, ev_dir)
}

// --------------------------------------------------------------- b07 crop

rows!(crop;
    t06_04_crop_reopen_b07_log_list_after_20_none_c_normal_wp04 = "after_20",
    t06_04_crop_reopen_b07_log_list_append_22_none_c_normal_wp04 = "append_22",
    t06_04_crop_reopen_b07_log_list_reopen_bound_none_c_normal_wp04 = "reopen_bound",
    t06_04_crop_reopen_b07_log_list_reopen_lost_none_c_normal_wp04 = "reopen_lost",
    t06_04_crop_reopen_b07_log_list_rotate_trace_none_c_normal_wp04 = "rotate_trace",
    t06_04_crop_reopen_b07_log_list_manifest_advanced_none_c_normal_wp04 = "manifest_advanced",
    t06_04_crop_reopen_b07_log_list_manifest_missing_none_c_normal_wp04 = "manifest_missing",
    t06_04_crop_reopen_b07_log_list_version_lost_none_c_normal_wp04 = "version_lost",
    t06_04_crop_reopen_b07_log_list_pin_timeout_none_c_normal_wp04 = "pin_timeout",
    t06_04_crop_reopen_b07_log_list_pin_capacity_none_c_normal_wp04 = "pin_capacity",
    t06_04_crop_reopen_b07_log_list_ordinal_as_offset_none_c_normal_wp04 = "ordinal_as_offset",
    t06_04_crop_reopen_b07_log_list_pin_exact_none_c_normal_wp04 = "pin_exact",
    t06_04_crop_reopen_b07_log_list_pin_in_time_none_c_normal_wp04 = "pin_in_time",
);

fn crop(row: &str, variant: &str) {
    let d = Dom::new();
    let rs = d.texts("m", 21);
    let want = ids(&rs);
    let all = Filter::default();
    let narrow = Filter {
        after_seq: Some(rs[0].event_seq),
        ..Filter::default()
    };
    let list = Src::List(all.clone());
    match variant {
        "after_20" | "append_22" | "rotate_trace" => {
            let p = d.p();
            let first = d.quiet(row, || list.page(&p, PAGE, None)).unwrap();
            assert_eq!(
                keys(&first.members),
                &want[..20],
                "{row}: first page holds members 1–20"
            );
            let late = match variant {
                "append_22" => d.texts("late", 1),
                "rotate_trace" => {
                    assert!(d.store.trace().rotate(), "{row}: runtime log rotation");
                    vec![]
                }
                _ => vec![],
            };
            audit(
                row,
                &d.quiet(row, || list.resume(row, &p, first, PAGE)).unwrap(),
                &want,
                PAGE,
            );
            if !late.is_empty() {
                let fresh = list.all(row, &p, PAGE).unwrap();
                audit(row, &fresh, &[want.clone(), ids(&late)].concat(), PAGE);
            }
        }
        "reopen_bound" | "reopen_lost" => {
            let first = list.page(&d.p(), PAGE, None).unwrap();
            let cursor = first.next.clone().unwrap();
            if variant == "reopen_bound" {
                let d = d.reopen();
                let p = d.p();
                audit(
                    row,
                    &d.quiet(row, || list.resume(row, &p, first, PAGE)).unwrap(),
                    &want,
                    PAGE,
                );
            } else {
                // Original authority: expired cursor and real directory-copy fork after reopen.
                let exp = d.p().limit_cursor(&cursor, Duration::ZERO).unwrap();
                let _ = d.store.checkpoint().unwrap();
                let Dom { tmp, store, creds } = d;
                drop(store);
                copy_dir(&tmp.path().join("d"), &tmp.path().join("f"));
                let d = Dom {
                    store: Store::open(&tmp.path().join("d")).unwrap(),
                    tmp,
                    creds,
                };
                let fork = Store::open(&d.tmp.path().join("f")).unwrap();
                let fp = fork.authenticate(&d.creds.p).unwrap();
                fp.append("fork-only", "fork divergent body", None).unwrap();
                let fork_cursor = list.page(&fp, PAGE, None).unwrap().next.unwrap();
                let p = d.p();
                assert_eq!(
                    d.quiet(row, || list.page(&p, PAGE, Some(&exp))).err(),
                    Some(Error::ResyncRequired),
                    "{row}: expired cursor after reopen under original authority"
                );
                assert_eq!(
                    d.quiet(row, || list.page(&p, PAGE, Some(&fork_cursor)))
                        .err(),
                    Some(Error::ResyncRequired),
                    "{row}: forked cursor after reopen under original authority"
                );
                // Grant-revision retirement also requires resync.
                d.retire_grant_revision();
                let r = d.quiet(row, || list.page(&p, PAGE, Some(&cursor)));
                assert_eq!(
                    r.err(),
                    Some(Error::ResyncRequired),
                    "{row}: retired grant revision after restart"
                );
                audit(row, &list.all(row, &p, PAGE).unwrap(), &want, PAGE);
            }
        }
        "manifest_advanced" | "manifest_missing" | "version_lost" => {
            let p = d.p();
            let m1 = p.freeze(&all, 21, AMPLE).unwrap();
            let old = Src::Manifest(m1.clone());
            let first = old.page(&p, PAGE, None).unwrap();
            let cursor = first.next.clone().unwrap();
            match variant {
                "manifest_advanced" => {
                    let late = d.texts("late", 1);
                    let new = Src::Manifest(p.freeze(&all, 64, AMPLE).unwrap());
                    audit(
                        row,
                        &d.quiet(row, || old.resume(row, &p, first, PAGE)).unwrap(),
                        &want,
                        PAGE,
                    );
                    audit(
                        row,
                        &new.all(row, &p, PAGE).unwrap(),
                        &[want.clone(), ids(&late)].concat(),
                        PAGE,
                    );
                }
                "manifest_missing" => {
                    let mut lost = m1.clone();
                    lost.token.clear();
                    for c in [Some(cursor.as_str()), None] {
                        let r = d.quiet(row, || p.manifest_list(&lost, PAGE, c));
                        assert_eq!(
                            r.err(),
                            Some(Error::ResyncRequired),
                            "{row}: missing manifest, cursor {}",
                            c.is_some()
                        );
                    }
                    let again = Src::Manifest(p.freeze(&all, 21, AMPLE).unwrap());
                    audit(row, &again.all(row, &p, PAGE).unwrap(), &want, PAGE);
                }
                _ => {
                    // Original authority: expired cursor, unverifiable member revision, and tampered manifest.
                    let exp = p.limit_cursor(&cursor, Duration::ZERO).unwrap();
                    assert_eq!(
                        d.quiet(row, || old.page(&p, PAGE, Some(&exp))).err(),
                        Some(Error::ResyncRequired),
                        "{row}: expired manifest cursor under original authority"
                    );
                    let scope = scope_of(&p, Stream::Main, first.members[0].session.clone(), 1);
                    let bad_rev = d.quiet(row, || {
                        d.store.freeze_ordered(
                            &d.creds.p,
                            &scope,
                            &scope,
                            &[item_of(&rs[0], 2, None)],
                            21,
                            AMPLE,
                        )
                    });
                    assert_eq!(
                        bad_rev.err(),
                        Some(Error::ResyncRequired),
                        "{row}: unverifiable member revision under original authority"
                    );
                    let mut tampered = m1.clone();
                    flip(&mut tampered.token);
                    assert_eq!(
                        d.quiet(row, || p.manifest_list(&tampered, PAGE, None))
                            .err(),
                        Some(Error::ResyncRequired),
                        "{row}: tampered manifest under original authority"
                    );
                    d.retire_grant_revision();
                    let r = d.quiet(row, || old.page(&p, PAGE, Some(&cursor)));
                    assert_eq!(
                        r.err(),
                        Some(Error::ResyncRequired),
                        "{row}: retired grant revision"
                    );
                    let again = Src::Manifest(p.freeze(&all, 21, AMPLE).unwrap());
                    audit(row, &again.all(row, &p, PAGE).unwrap(), &want, PAGE);
                }
            }
        }
        "ordinal_as_offset" => {
            let p = d.p();
            let first = list.page(&p, PAGE, None).unwrap();
            let seq = first.members[19].event_seq;
            for forged in [first.end.to_string(), seq.to_string(), "254".to_string()] {
                let r = d.quiet(row, || list.page(&p, PAGE, Some(&forged)));
                assert_eq!(
                    r.err(),
                    Some(Error::ResyncRequired),
                    "{row}: positional cursor {forged}"
                );
            }
            let pages = list.resume(row, &p, first, PAGE).unwrap();
            assert_eq!(
                (pages[1].start, pages[1].end),
                (20, 21),
                "{row}: continuation addressed by ordinal"
            );
            audit(row, &pages, &want, PAGE);
        }
        _ => {
            // pin_timeout ↔ pin_in_time (deadline), pin_capacity ↔ pin_exact (capacity).
            let p = d.p();
            let (cap, timeout) = match variant {
                "pin_timeout" => (64, Duration::ZERO),
                "pin_capacity" => (20, AMPLE),
                "pin_exact" => (21, AMPLE),
                _ => (64, AMPLE),
            };
            let r = d.quiet(row, || p.freeze(&all, cap, timeout));
            if matches!(variant, "pin_timeout" | "pin_capacity") {
                assert_eq!(
                    r.err(),
                    Some(Error::ResyncRequired),
                    "{row}: initial pin refused"
                );
                let narrowed = Src::Manifest(p.freeze(&narrow, 20, AMPLE).unwrap());
                audit(row, &narrowed.all(row, &p, PAGE).unwrap(), &want[1..], PAGE);
            } else {
                audit(
                    row,
                    &Src::Manifest(r.unwrap()).all(row, &p, PAGE).unwrap(),
                    &want,
                    PAGE,
                );
            }
        }
    }
}

// ------------------------------------------------------------ b18 filters

rows!(filters;
    t12_01_cardinality_b18_log_list_defaults_none_c_normal_wp04 = "defaults",
    t12_01_cardinality_b18_log_list_main_none_c_normal_wp04 = "main",
    t12_01_cardinality_b18_log_list_task_none_c_normal_wp04 = "task",
    t12_01_cardinality_b18_log_list_task_exec_none_c_normal_wp04 = "task_exec",
    t12_01_cardinality_b18_log_list_system_none_c_normal_wp04 = "system",
    t12_01_cardinality_b18_log_list_session_miss_none_c_normal_wp04 = "session_miss",
    t12_01_cardinality_b18_log_list_task_miss_none_c_normal_wp04 = "task_miss",
    t12_01_cardinality_b18_log_list_execution_miss_none_c_normal_wp04 = "execution_miss",
    t12_01_cardinality_b18_log_list_system_denied_none_c_normal_wp04 = "system_denied",
    t12_01_cardinality_b18_log_list_utc_before_none_c_normal_wp04 = "utc_before",
    t12_01_cardinality_b18_log_list_utc_lower_none_c_normal_wp04 = "utc_lower",
    t12_01_cardinality_b18_log_list_utc_last_none_c_normal_wp04 = "utc_last",
    t12_01_cardinality_b18_log_list_utc_upper_none_c_normal_wp04 = "utc_upper",
    t12_01_cardinality_b18_log_list_native_clock_none_c_normal_wp04 = "native_clock",
    t12_01_cardinality_b18_log_list_after_equal_none_c_normal_wp04 = "after_equal",
    t12_01_cardinality_b18_log_list_after_above_none_c_normal_wp04 = "after_above",
    t12_01_cardinality_b18_log_list_group_none_c_normal_wp04 = "group",
    t12_01_cardinality_b18_log_list_unrelated_none_c_normal_wp04 = "unrelated",
    t12_01_cardinality_b18_log_list_manifest_none_c_normal_wp04 = "manifest",
    t12_01_cardinality_b18_log_list_mixed_none_c_normal_wp04 = "mixed",
    t12_01_cardinality_b18_log_list_wrong_manifest_role_none_c_normal_wp04 = "wrong_manifest_role",
    t12_01_cardinality_b18_log_list_wrong_session_none_c_normal_wp04 = "wrong_session",
    t12_01_cardinality_b18_log_list_wrong_residency_none_c_normal_wp04 = "wrong_residency",
    t12_01_cardinality_b18_log_list_zero_limit_none_c_normal_wp04 = "zero_limit",
    t12_01_cardinality_b18_log_list_wrong_manifest_domain_none_c_normal_wp04 = "wrong_manifest_domain",
    t12_01_cardinality_b18_log_list_wrong_execution_none_c_normal_wp04 = "wrong_execution",
);

struct Fx {
    visible: Vec<Key>,
    main: Vec<Key>,
    t1: Vec<Key>,
    e1: Vec<Key>,
    sys: Key,
    g1: Vec<Key>,
    g2: Vec<Key>,
}

/// Main, Task t1 (no execution, e1, e2) and System events, one transaction each.
/// Grants cover every stream named here. System is revoked again at the end.
fn streams(d: &Dom) -> Fx {
    let t1 = |e| task("t1", e);
    for s in [
        t1(None),
        t1(Some("e1")),
        t1(Some("e2")),
        t1(Some("e9")),
        task("t2", None),
        Stream::System,
    ] {
        d.grant(&s, true);
    }
    let one = |key: &str, stream: Stream, corr: Option<&str>| {
        let entry = Entry {
            stream,
            correlation: corr.map(Into::into),
            ..Entry::main(format!("{key} text"))
        };
        let r = d.events(key, &[entry]);
        (r.event_seq, r.source_id)
    };
    let m0 = one("m0", Stream::Main, None);
    let tn = one("tn", t1(None), None);
    let e1a = one("e1a", t1(Some("e1")), None);
    let e1b = one("e1b", t1(Some("e1")), None);
    let e2a = one("e2a", t1(Some("e2")), None);
    let e2b = one("e2b", t1(Some("e2")), None);
    let sys = one("sys", Stream::System, None);
    let g1a = one("g1a", Stream::Main, Some("g1"));
    let g1b = one("g1b", Stream::Main, Some("g1"));
    let g2a = one("g2a", Stream::Main, Some("g2"));
    d.grant(&Stream::System, false);
    Fx {
        visible: vec![
            m0.clone(),
            tn.clone(),
            e1a.clone(),
            e1b.clone(),
            e2a.clone(),
            e2b.clone(),
            g1a.clone(),
            g1b.clone(),
            g2a.clone(),
        ],
        main: vec![m0, g1a.clone(), g1b.clone(), g2a.clone()],
        t1: vec![tn, e1a.clone(), e1b.clone(), e2a, e2b],
        e1: vec![e1a, e1b],
        sys,
        g1: vec![g1a, g1b],
        g2: vec![g2a],
    }
}

fn filters(row: &str, variant: &str) {
    if variant.starts_with("utc_") || variant == "native_clock" {
        return clock(row, variant);
    }
    let d = Dom::new();
    let fx = streams(&d);
    let p = d.p();
    let by = |stream: Stream| Filter {
        stream: Some(stream),
        ..Filter::default()
    };
    let session = p.list(&by(Stream::Main), 1, None).unwrap().members[0]
        .session
        .clone();
    let corr = |c: &str| Filter {
        correlation: Some(c.into()),
        ..Filter::default()
    };
    let listed = |f: &Filter| {
        d.quiet(row, || Src::List(f.clone()).all(row, &p, PAGE))
            .map(|ps| keys(&flat(&ps)))
    };
    let first = |src: &Src| src.page(&p, 1, None).unwrap().next.unwrap();
    let resync = Some(Error::ResyncRequired);
    match variant {
        "defaults" => assert_eq!(
            listed(&Filter::default()),
            Ok(fx.visible),
            "{row}: authorized streams only"
        ),
        "zero_limit" => {
            assert_eq!(
                d.quiet(row, || p.list(&Filter::default(), 0, None)).err(),
                Some(Error::Invalid),
                "{row}"
            );
            let m = p.freeze(&Filter::default(), 64, AMPLE).unwrap();
            assert_eq!(
                p.manifest_list(&m, 0, None).err(),
                Some(Error::Invalid),
                "{row}: manifest"
            );
            assert_eq!(
                p.evidence_list(&m, 0, None).err(),
                Some(Error::Invalid),
                "{row}: evidence"
            );
            assert_eq!(
                listed(&Filter::default()),
                Ok(fx.visible),
                "{row}: control with a valid limit"
            );
        }
        "main" => {
            let f = Filter {
                session: Some(session),
                ..by(Stream::Main)
            };
            assert_eq!(listed(&f), Ok(fx.main), "{row}: Main session");
        }
        "session_miss" => {
            let f = Filter {
                session: Some("no-such-session".into()),
                ..by(Stream::Main)
            };
            assert_eq!(listed(&f), Ok(vec![]), "{row}");
        }
        "task" => assert_eq!(
            listed(&by(task("t1", None))),
            Ok(fx.t1),
            "{row}: every execution of t1"
        ),
        "task_miss" => assert_eq!(listed(&by(task("t2", None))), Ok(vec![]), "{row}"),
        "task_exec" => assert_eq!(listed(&by(task("t1", Some("e1")))), Ok(fx.e1), "{row}"),
        "execution_miss" => assert_eq!(listed(&by(task("t1", Some("e9")))), Ok(vec![]), "{row}"),
        "system" => {
            d.grant(&Stream::System, true);
            assert_eq!(
                listed(&by(Stream::System)),
                Ok(vec![fx.sys]),
                "{row}: separately granted System"
            );
        }
        "system_denied" => assert_eq!(listed(&by(Stream::System)), Err(Error::Denied), "{row}"),
        "after_equal" | "after_above" => {
            let k = fx.visible[3].0;
            let after = if variant == "after_equal" { k } else { k - 1 };
            let want: Vec<Key> = fx.visible.iter().filter(|m| m.0 > after).cloned().collect();
            let got = listed(&Filter {
                after_seq: Some(after),
                ..Filter::default()
            })
            .unwrap();
            assert_eq!(got, want, "{row}: strictly after {after}");
            assert_eq!(
                got.contains(&fx.visible[3]),
                variant == "after_above",
                "{row}: event {k}"
            );
        }
        "group" => assert_eq!(listed(&corr("g1")), Ok(fx.g1), "{row}"),
        "unrelated" => {
            let got = listed(&corr("g2")).unwrap();
            assert_eq!(got, fx.g2, "{row}");
            assert!(
                fx.g1.iter().all(|k| !got.contains(k)),
                "{row}: other group leaked"
            );
            assert_eq!(
                listed(&corr("g-none")),
                Ok(vec![]),
                "{row}: no such correlation"
            );
        }
        "manifest" => {
            let m = Src::Manifest(p.freeze(&by(task("t1", Some("e1"))), 64, AMPLE).unwrap());
            audit(
                row,
                &d.quiet(row, || m.all(row, &p, PAGE)).unwrap(),
                &fx.e1,
                PAGE,
            );
        }
        "mixed" => {
            let f = by(task("t1", None));
            let m = p.freeze(&f, 64, AMPLE).unwrap();
            // Passing both selectors to list_query is invalid, even with a default Filter.
            assert_eq!(
                d.quiet(row, || p.list_query(Some(&f), Some(&m), PAGE, None))
                    .err(),
                Some(Error::Invalid),
                "{row}: filter + manifest rejected"
            );
            assert_eq!(
                d.quiet(row, || p.list_query(
                    Some(&Filter::default()),
                    Some(&m),
                    PAGE,
                    None
                ))
                .err(),
                Some(Error::Invalid),
                "{row}: default filter + manifest rejected"
            );
            assert!(
                p.list_query(Some(&f), None, PAGE, None).is_ok()
                    && p.list_query(None, Some(&m), PAGE, None).is_ok(),
                "{row}: single-selector controls"
            );
            let (list, man, ev) = (Src::List(f), Src::Manifest(m.clone()), Src::Evidence(m));
            let (lc, mc) = (first(&list), first(&man));
            for (src, c) in [(&man, &lc), (&ev, &mc), (&list, &mc)] {
                let r = d.quiet(row, || src.page(&p, 1, Some(c)));
                assert_eq!(r.err(), resync, "{row}: cursor crossed list kinds");
            }
            assert!(
                man.page(&p, 1, Some(&mc)).is_ok() && list.page(&p, 1, Some(&lc)).is_ok(),
                "{row}: controls"
            );
        }
        "wrong_manifest_role" => {
            let m = p.freeze(&Filter::default(), 64, AMPLE).unwrap();
            let q = d.q();
            assert_eq!(
                d.quiet(row, || q.manifest_list(&m, PAGE, None)).err(),
                Some(Error::Denied),
                "{row}"
            );
            assert!(
                p.manifest_list(&m, PAGE, None).is_ok(),
                "{row}: owner control"
            );
        }
        "wrong_session" => {
            let cur = scope_of(&p, Stream::Main, session.clone(), 1);
            let bad_req = ManifestScope {
                session: "other-session".into(),
                ..cur.clone()
            };
            let items = vec![ManifestItem {
                event_seq: fx.main[0].0,
                source: fx.main[0].1.clone(),
                rev: 1,
                projection: None,
            }];
            assert_eq!(
                d.quiet(row, || d
                    .store
                    .freeze_ordered(&d.creds.p, &cur, &bad_req, &items, 64, AMPLE))
                    .err(),
                resync,
                "{row}: freeze_ordered mismatched requested session"
            );
            assert_eq!(
                d.quiet(row, || d.store.freeze_ordered(
                    &d.creds.p, &bad_req, &bad_req, &items, 64, AMPLE
                ))
                .err(),
                resync,
                "{row}: freeze_ordered non-live session"
            );
            let ok_m = d
                .store
                .freeze_ordered(&d.creds.p, &cur, &cur, &items, 64, AMPLE)
                .unwrap();
            let pages = Src::Manifest(ok_m.clone()).all(row, &p, PAGE).unwrap();
            assert_eq!(
                p.verify_manifest_pages(&ok_m, &pages),
                Ok(()),
                "{row}: matching session control"
            );
            let a = Src::Manifest(
                p.freeze(
                    &Filter {
                        session: Some(session),
                        ..by(Stream::Main)
                    },
                    64,
                    AMPLE,
                )
                .unwrap(),
            );
            let b = Src::Manifest(p.freeze(&by(Stream::Main), 64, AMPLE).unwrap());
            let c = first(&a);
            assert_eq!(
                d.quiet(row, || b.page(&p, 1, Some(&c))).err(),
                resync,
                "{row}"
            );
            assert!(
                a.page(&p, 1, Some(&c)).is_ok(),
                "{row}: control on its own manifest"
            );
        }
        "wrong_execution" => {
            let cur = scope_of(&p, task("t1", Some("e1")), session.clone(), 1);
            let bad_req = ManifestScope {
                stream: task("t1", Some("e2")),
                ..cur.clone()
            };
            let items_e1 = vec![ManifestItem {
                event_seq: fx.e1[0].0,
                source: fx.e1[0].1.clone(),
                rev: 1,
                projection: None,
            }];
            let e2_key = fx
                .t1
                .iter()
                .find(|k| !fx.e1.contains(k) && k.0 > fx.e1[1].0)
                .unwrap();
            let items_e2 = vec![ManifestItem {
                event_seq: e2_key.0,
                source: e2_key.1.clone(),
                rev: 1,
                projection: None,
            }];
            assert_eq!(
                d.quiet(row, || d.store.freeze_ordered(
                    &d.creds.p, &cur, &bad_req, &items_e1, 64, AMPLE
                ))
                .err(),
                resync,
                "{row}: freeze_ordered mismatched execution"
            );
            assert_eq!(
                d.quiet(row, || d
                    .store
                    .freeze_ordered(&d.creds.p, &cur, &cur, &items_e2, 64, AMPLE))
                    .err(),
                resync,
                "{row}: item from other execution"
            );
            let ok_m = d
                .store
                .freeze_ordered(&d.creds.p, &cur, &cur, &items_e1, 64, AMPLE)
                .unwrap();
            let pages = Src::Manifest(ok_m.clone()).all(row, &p, PAGE).unwrap();
            assert_eq!(
                p.verify_manifest_pages(&ok_m, &pages),
                Ok(()),
                "{row}: matching execution control"
            );
            let a = Src::Manifest(p.freeze(&by(task("t1", Some("e1"))), 64, AMPLE).unwrap());
            let b = Src::Manifest(p.freeze(&by(task("t1", Some("e2"))), 64, AMPLE).unwrap());
            let c = first(&a);
            assert_eq!(
                d.quiet(row, || b.page(&p, 1, Some(&c))).err(),
                resync,
                "{row}"
            );
            assert!(
                a.page(&p, 1, Some(&c)).is_ok(),
                "{row}: control on its own manifest"
            );
        }
        "wrong_residency" => {
            let cur = scope_of(&p, Stream::Main, session, 1);
            let bad_req = ManifestScope {
                residency: 2,
                ..cur.clone()
            };
            let zero_res = ManifestScope {
                residency: 0,
                ..cur.clone()
            };
            let items = vec![ManifestItem {
                event_seq: fx.main[0].0,
                source: fx.main[0].1.clone(),
                rev: 1,
                projection: None,
            }];
            assert_eq!(
                d.quiet(row, || d
                    .store
                    .freeze_ordered(&d.creds.p, &cur, &bad_req, &items, 64, AMPLE))
                    .err(),
                resync,
                "{row}: mismatched residency"
            );
            assert_eq!(
                d.quiet(row, || d.store.freeze_ordered(
                    &d.creds.p, &zero_res, &zero_res, &items, 64, AMPLE
                ))
                .err(),
                resync,
                "{row}: zero residency"
            );
            let ok_m = d
                .store
                .freeze_ordered(&d.creds.p, &cur, &cur, &items, 64, AMPLE)
                .unwrap();
            let pages = Src::Manifest(ok_m.clone()).all(row, &p, PAGE).unwrap();
            assert_eq!(
                keys(&flat(&pages)),
                vec![fx.main[0].clone()],
                "{row}: valid residency control"
            );
            assert_eq!(
                p.verify_manifest_pages(&ok_m, &pages),
                Ok(()),
                "{row}: manifest verification"
            );
        }
        _ => {
            // wrong_manifest_domain
            let e = Dom::new();
            e.texts("e", 2);
            let foreign = e.p().freeze(&Filter::default(), 64, AMPLE).unwrap();
            assert_eq!(
                d.quiet(row, || p.manifest_list(&foreign, PAGE, None)).err(),
                resync,
                "{row}"
            );
        }
    }
}

/// Ticks a−1, a, b−1, b with strictly increasing ingestion times. Only [a, b) matches.
fn clock(row: &str, variant: &str) {
    let d = Dom::new();
    let p = d.p();
    let start = utc_now();
    let mut ms: Vec<Member> = Vec::new();
    for i in 0..4 {
        if let Some(prev) = ms.last() {
            // Wait for the next observable clock tick, never a fixed delay.
            while utc_now().as_str() <= prev.recorded_at.as_str() {
                std::hint::spin_loop();
            }
        }
        let r = p
            .append(&format!("tick-{i}"), &body("tick", i), None)
            .unwrap();
        let page = p
            .list(
                &Filter {
                    source: Some(r.source_id.clone()),
                    ..Filter::default()
                },
                PAGE,
                None,
            )
            .unwrap();
        assert_eq!(keys(&page.members), ids(&[r]), "{row}: lookup by source");
        ms.extend(page.members);
    }
    let end = utc_now();
    let at: Vec<&str> = ms.iter().map(|m| m.recorded_at.as_str()).collect();
    assert!(
        at.windows(2).all(|w| w[0] < w[1]),
        "{row}: distinct increasing ingestion times {at:?}"
    );
    let range = Filter {
        from_utc: Some(at[1].into()),
        until_utc: Some(at[3].into()),
        ..Filter::default()
    };
    let got = keys(&flat(
        &d.quiet(row, || Src::List(range).all(row, &p, PAGE))
            .unwrap(),
    ));
    assert_eq!(got, keys(&ms[1..3]), "{row}: [a, b) holds a and b−1 only");
    let (idx, inside) = match variant {
        "utc_before" => (0, false),
        "utc_lower" => (1, true),
        "utc_last" => (2, true),
        "utc_upper" => (3, false),
        _ => {
            // native_clock: Core stamps UTC itself, independent of the local zone.
            for t in &at {
                assert!(
                    t.ends_with('Z') && t.as_bytes()[10] == b'T',
                    "{row}: {t} is not ISO UTC"
                );
                assert!(
                    start.as_str() <= *t && *t <= end.as_str(),
                    "{row}: {t} outside UTC [{start}, {end}]"
                );
            }
            return;
        }
    };
    assert_eq!(
        got.contains(&(ms[idx].event_seq, ms[idx].source.clone())),
        inside,
        "{row}: tick {idx}"
    );
}

// -------------------------------------------------------------- b19 shape

rows!(shape;
    t12_01_cardinality_b19_log_list_ordinary_none_c_normal_wp04 = "ordinary",
    t12_01_cardinality_b19_log_list_manifest_none_c_normal_wp04 = "manifest",
    t12_01_cardinality_b19_log_list_pending_none_c_normal_wp04 = "pending",
    t12_01_cardinality_b19_log_list_forced_none_c_normal_wp04 = "forced",
    t12_01_cardinality_b19_log_list_gap_none_c_normal_wp04 = "gap",
    t12_01_cardinality_b19_log_list_unavailable_none_c_normal_wp04 = "unavailable",
    t12_01_cardinality_b19_log_list_reread_hidden_none_c_normal_wp04 = "reread_hidden",
    t12_01_cardinality_b19_log_list_projection_missing_none_c_normal_wp04 = "projection_missing",
);

fn shape(row: &str, variant: &str) {
    let d = Dom::new();
    let p = d.p();
    let all = Filter::default();
    if matches!(variant, "ordinary" | "manifest") {
        let t = text_t();
        let s = p.append("s", &t, None).unwrap();
        let span = Span {
            source: s.source_id.clone(),
            rev: 1,
            start: 254,
            end: 257,
        };
        let quote = Entry {
            author: Author::Model,
            causes: vec![s.event_seq],
            dependencies: vec![span.clone()],
            ..Entry::main("derived quote")
        };
        let derived = d.events("derived", &[quote]);
        let src = match variant {
            "manifest" => Src::Manifest(p.freeze(&all, 64, AMPLE).unwrap()),
            _ => Src::List(all.clone()),
        };
        let pages = d.quiet(row, || src.all(row, &p, PAGE)).unwrap();
        audit(row, &pages, &ids(&[s.clone(), derived.clone()]), PAGE);
        let m = flat(&pages);
        assert!(
            m.iter().all(|x| x.projection.is_none()),
            "{row}: ordinary/unprojected manifest has no projection"
        );
        assert!(
            pages[0].gaps.is_empty() && pages[0].coverage.len() == 2,
            "{row}: coverage without gaps"
        );
        assert_eq!(
            (
                m[0].length,
                &m[0].digest,
                m[0].author,
                &m[0].stream,
                m[0].tx_seq
            ),
            (
                600,
                &sha(t.as_bytes()),
                Author::Master,
                &Stream::Main,
                s.tx_seq
            ),
            "{row}: original"
        );
        assert_eq!(
            (
                m[1].length,
                &m[1].digest,
                m[1].author,
                &m[1].causes,
                &m[1].dependencies,
                m[1].tx_seq
            ),
            (
                13,
                &sha(b"derived quote"),
                Author::Model,
                &vec![s.event_seq],
                &vec![span],
                derived.tx_seq
            ),
            "{row}: derivative with provenance"
        );
        if variant == "manifest" {
            assert_eq!(
                m,
                flat(&Src::List(all).all(row, &p, PAGE).unwrap()),
                "{row}: same members as the ordinary list"
            );
        }
        return;
    }
    if matches!(
        variant,
        "pending" | "forced" | "unavailable" | "projection_missing"
    ) {
        let a = d.events("a", &[Entry::main("projected a")]);
        let b = d.events("b", &[Entry::main("projected b")]);
        let session = p.list(&all, 1, None).unwrap().members[0].session.clone();
        let cur = scope_of(&p, Stream::Main, session, 1);
        let proj = |state: ProjectionState| {
            Some(Projection {
                group: "g1".into(),
                state,
            })
        };
        match variant {
            "pending" => {
                let items = vec![
                    item_of(&a, 1, proj(ProjectionState::Pending)),
                    item_of(&b, 1, proj(ProjectionState::Present)),
                ];
                let m = d
                    .store
                    .freeze_ordered(&d.creds.p, &cur, &cur, &items, 64, AMPLE)
                    .unwrap();
                let first = d.quiet(row, || p.manifest_list(&m, 1, None)).unwrap();
                let reread = d.quiet(row, || p.manifest_list(&m, 1, None)).unwrap();
                assert_eq!(
                    first, reread,
                    "{row}: reread preserves Pending state without clearing it"
                );
                assert_eq!(
                    reread.members[0].projection,
                    proj(ProjectionState::Pending),
                    "{row}: Pending preserved"
                );
                assert!(
                    reread.gaps.is_empty() && reread.coverage.len() == 1,
                    "{row}: Pending stays in coverage"
                );
                let pages = Src::Manifest(m.clone()).all(row, &p, 1).unwrap();
                assert_eq!(
                    p.verify_manifest_pages(&m, &pages),
                    Ok(()),
                    "{row}: manifest verified"
                );
            }
            "forced" => {
                let bad = vec![item_of(&a, 1, proj(ProjectionState::Forced("   ".into())))];
                assert_eq!(
                    d.quiet(row, || d
                        .store
                        .freeze_ordered(&d.creds.p, &cur, &cur, &bad, 64, AMPLE))
                        .err(),
                    Some(Error::ResyncRequired),
                    "{row}: blank Forced reason rejected"
                );
                let items = vec![item_of(
                    &a,
                    1,
                    proj(ProjectionState::Forced("policy".into())),
                )];
                let m = d
                    .store
                    .freeze_ordered(&d.creds.p, &cur, &cur, &items, 64, AMPLE)
                    .unwrap();
                let pages = Src::Manifest(m.clone()).all(row, &p, PAGE).unwrap();
                assert_eq!(
                    pages[0].members[0].projection,
                    proj(ProjectionState::Forced("policy".into())),
                    "{row}: Forced reason kept"
                );
                assert!(
                    pages[0].gaps.is_empty() && pages[0].coverage.len() == 1,
                    "{row}: Forced in coverage"
                );
                assert_eq!(
                    p.verify_manifest_pages(&m, &pages),
                    Ok(()),
                    "{row}: verified"
                );
            }
            "unavailable" => {
                let bad = vec![item_of(
                    &a,
                    1,
                    proj(ProjectionState::Unavailable(String::new())),
                )];
                assert_eq!(
                    d.quiet(row, || d
                        .store
                        .freeze_ordered(&d.creds.p, &cur, &cur, &bad, 64, AMPLE))
                        .err(),
                    Some(Error::ResyncRequired),
                    "{row}: blank Unavailable reason rejected"
                );
                let items = vec![item_of(
                    &a,
                    1,
                    proj(ProjectionState::Unavailable("offline".into())),
                )];
                let m = d
                    .store
                    .freeze_ordered(&d.creds.p, &cur, &cur, &items, 64, AMPLE)
                    .unwrap();
                let pages = Src::Manifest(m.clone()).all(row, &p, PAGE).unwrap();
                assert_eq!(
                    pages[0].members[0].projection,
                    proj(ProjectionState::Unavailable("offline".into())),
                    "{row}: Unavailable kept"
                );
                assert_eq!(
                    pages[0].gaps,
                    vec![a.source_id.clone()],
                    "{row}: Unavailable surfaced in gaps"
                );
                assert!(
                    pages[0].coverage.is_empty(),
                    "{row}: Unavailable excluded from coverage"
                );
                assert_eq!(
                    p.verify_manifest_pages(&m, &pages),
                    Ok(()),
                    "{row}: verified"
                );
            }
            _ => {
                // projection_missing: None, Absent, and invalid empty group rejected.
                let bad_group = vec![item_of(
                    &a,
                    1,
                    Some(Projection {
                        group: " ".into(),
                        state: ProjectionState::Absent,
                    }),
                )];
                assert_eq!(
                    d.quiet(row, || d
                        .store
                        .freeze_ordered(&d.creds.p, &cur, &cur, &bad_group, 64, AMPLE))
                        .err(),
                    Some(Error::ResyncRequired),
                    "{row}: blank projection group rejected"
                );
                let items = vec![
                    item_of(&a, 1, None),
                    item_of(&b, 1, proj(ProjectionState::Absent)),
                ];
                let m = d
                    .store
                    .freeze_ordered(&d.creds.p, &cur, &cur, &items, 64, AMPLE)
                    .unwrap();
                let pages = Src::Manifest(m.clone()).all(row, &p, PAGE).unwrap();
                assert_eq!(
                    pages[0].members[0].projection, None,
                    "{row}: absent projection stays None"
                );
                assert_eq!(
                    pages[0].members[1].projection,
                    proj(ProjectionState::Absent),
                    "{row}: explicit Absent preserved"
                );
                assert!(
                    pages[0].gaps.is_empty() && pages[0].coverage.len() == 2,
                    "{row}: coverage without gaps"
                );
                assert_eq!(
                    p.verify_manifest_pages(&m, &pages),
                    Ok(()),
                    "{row}: verified"
                );
            }
        }
        return;
    }
    d.grant(&Stream::System, true);
    let a = d.events("a", &[Entry::main("visible a")]);
    let x = d.events(
        "x",
        &[Entry {
            stream: Stream::System,
            ..Entry::main("hidden x")
        }],
    );
    let b = d.events(
        "b",
        &[Entry {
            causes: vec![x.event_seq],
            ..Entry::main("visible b")
        }],
    );
    d.grant(&Stream::System, false);
    let want = ids(&[a.clone(), b]);
    let concealed = |ms: &[Member]| {
        ms.iter().all(|m| {
            m.source != x.source_id
                && m.event_seq != x.event_seq
                && !m.causes.contains(&x.event_seq)
                && m.stream != Stream::System
        })
    };
    let list = Src::List(all);
    if variant == "gap" {
        let pages = d.quiet(row, || list.all(row, &p, PAGE)).unwrap();
        audit(row, &pages, &want, PAGE);
        assert!(
            concealed(&flat(&pages)),
            "{row}: hidden gap identity disclosed"
        );
        assert!(
            pages[0].gaps.is_empty(),
            "{row}: hidden row never counted in gaps"
        );
        // Explicit authorized Gap projection surfaces in page.gaps and excludes coverage.
        let cur = scope_of(&p, Stream::Main, pages[0].members[0].session.clone(), 1);
        let gap_proj = Some(Projection {
            group: "g1".into(),
            state: ProjectionState::Gap,
        });
        let m = d
            .store
            .freeze_ordered(
                &d.creds.p,
                &cur,
                &cur,
                &[item_of(&a, 1, gap_proj.clone())],
                64,
                AMPLE,
            )
            .unwrap();
        let gpages = Src::Manifest(m.clone()).all(row, &p, PAGE).unwrap();
        assert_eq!(
            gpages[0].gaps,
            vec![a.source_id.clone()],
            "{row}: authorized Gap in page.gaps"
        );
        assert!(
            gpages[0].coverage.is_empty(),
            "{row}: Gap excluded from coverage"
        );
        assert_eq!(
            gpages[0].members[0].projection, gap_proj,
            "{row}: Gap state preserved"
        );
        assert_eq!(
            p.verify_manifest_pages(&m, &gpages),
            Ok(()),
            "{row}: Gap manifest verified"
        );
    } else {
        let first = list.page(&p, 1, None).unwrap();
        let c = first.next.clone().unwrap();
        let again = d.quiet(row, || list.page(&p, 1, Some(&c))).unwrap();
        let reread = d.quiet(row, || list.page(&p, 1, Some(&c))).unwrap();
        assert_eq!(
            again, reread,
            "{row}: explicit reread returns the same page"
        );
        assert!(
            concealed(&reread.members),
            "{row}: reread revealed the hidden member"
        );
        audit(row, &[first, reread], &want, 1);
    }
}

// ------------------------------------------------- b20/b22 cardinality

rows!(|n, v| cardinality(n, Mode::List, v);
    t12_01_cardinality_b20_log_list_n0_none_c_normal_wp04 = "n0",
    t12_01_cardinality_b20_log_list_n1_none_c_normal_wp04 = "n1",
    t12_01_cardinality_b20_log_list_n19_none_c_normal_wp04 = "n19",
    t12_01_cardinality_b20_log_list_n20_none_c_normal_wp04 = "n20",
    t12_01_cardinality_b20_log_list_n21_none_c_normal_wp04 = "n21",
    t12_01_cardinality_b20_log_list_n41_none_c_normal_wp04 = "n41",
    t12_01_cardinality_b20_log_list_add_none_c_normal_wp04 = "add",
    t12_01_cardinality_b20_log_list_remove_none_c_normal_wp04 = "remove",
    t12_01_cardinality_b20_log_list_revoke_none_c_normal_wp04 = "revoke",
    t12_01_cardinality_b20_log_list_snapshot_lost_none_c_normal_wp04 = "snapshot_lost",
    t12_01_cardinality_b20_log_list_display_cap_none_c_normal_wp04 = "display_cap",
);

rows!(|n, v| cardinality(n, Mode::Evidence, v);
    t12_01_cardinality_b22_evidence_list_n0_none_c_normal_wp04 = "n0",
    t12_01_cardinality_b22_evidence_list_n1_none_c_normal_wp04 = "n1",
    t12_01_cardinality_b22_evidence_list_n19_none_c_normal_wp04 = "n19",
    t12_01_cardinality_b22_evidence_list_n20_none_c_normal_wp04 = "n20",
    t12_01_cardinality_b22_evidence_list_n21_none_c_normal_wp04 = "n21",
    t12_01_cardinality_b22_evidence_list_n41_none_c_normal_wp04 = "n41",
    t12_01_cardinality_b22_evidence_list_add_none_c_normal_wp04 = "add",
    t12_01_cardinality_b22_evidence_list_remove_none_c_normal_wp04 = "remove",
    t12_01_cardinality_b22_evidence_list_revoke_none_c_normal_wp04 = "revoke",
    t12_01_cardinality_b22_evidence_list_snapshot_lost_none_c_normal_wp04 = "snapshot_lost",
    t12_01_cardinality_b22_evidence_list_display_cap_none_c_normal_wp04 = "display_cap",
);

fn cardinality(row: &str, mode: Mode, variant: &str) {
    let n = match variant {
        "n0" => 0,
        "n1" => 1,
        "n19" => 19,
        "n20" => 20,
        "n21" => 21,
        _ => 41,
    };
    let d = Dom::new();
    let rs = d.texts("m", n);
    let want = ids(&rs);
    let p = d.p();
    let all = Filter::default();
    let src = view(mode, &p, &all);
    if variant.starts_with('n') || variant == "display_cap" {
        let size = if variant == "display_cap" { 1 } else { PAGE };
        let pages = d.quiet(row, || src.all(row, &p, size)).unwrap();
        audit(row, &pages, &want, size);
        for (i, m) in flat(&pages).iter().enumerate() {
            let b = body("m", i);
            assert_eq!(
                (m.length, &m.digest),
                (b.len(), &sha(b.as_bytes())),
                "{row}: member {i} bytes"
            );
        }
        if size == 1 {
            let full = src.all(row, &p, PAGE).unwrap();
            assert_eq!(
                full[0].set_digest, pages[0].set_digest,
                "{row}: display cap keeps the full set"
            );
        }
        return;
    }
    let first = src.page(&p, PAGE, None).unwrap();
    let cursor = first.next.clone().unwrap();
    let victim = &rs[30].source_id;
    match variant {
        "add" => {
            let late = d.texts("late", 1);
            audit(
                row,
                &d.quiet(row, || src.resume(row, &p, first, PAGE)).unwrap(),
                &want,
                PAGE,
            );
            let fresh = view(mode, &p, &all).all(row, &p, PAGE).unwrap();
            audit(row, &fresh, &[want.clone(), ids(&late)].concat(), PAGE);
        }
        "remove" => {
            d.withdraw(victim, "w-remove");
            let r = d.quiet(row, || src.page(&p, PAGE, Some(&cursor)));
            assert!(
                matches!(r, Err(Error::Denied | Error::ResyncRequired)),
                "{row}: old set continued: {r:?}"
            );
            let kept: Vec<Key> = want.iter().filter(|k| k.1 != *victim).cloned().collect();
            audit(
                row,
                &view(mode, &p, &all).all(row, &p, PAGE).unwrap(),
                &kept,
                PAGE,
            );
        }
        "revoke" => {
            d.g().set_read(victim, false).unwrap();
            let r = d.quiet(row, || src.page(&p, PAGE, Some(&cursor)));
            assert_eq!(r.err(), Some(Error::Denied), "{row}: lost access");
            d.g().set_read(victim, true).unwrap();
            audit(
                row,
                &view(mode, &p, &all).all(row, &p, PAGE).unwrap(),
                &want,
                PAGE,
            );
        }
        _ => {
            // snapshot_lost: original-authority expired cursor (+ missing manifest for Evidence) and retired grant.
            let exp = p.limit_cursor(&cursor, Duration::ZERO).unwrap();
            assert_eq!(
                d.quiet(row, || src.page(&p, PAGE, Some(&exp))).err(),
                Some(Error::ResyncRequired),
                "{row}: expired cursor under original authority"
            );
            if matches!(mode, Mode::Evidence) {
                let lost = Pin {
                    token: String::new(),
                };
                assert_eq!(
                    d.quiet(row, || p.evidence_list(&lost, PAGE, Some(&cursor)))
                        .err(),
                    Some(Error::ResyncRequired),
                    "{row}: missing evidence manifest under original authority"
                );
            }
            d.retire_grant_revision();
            let r = d.quiet(row, || src.page(&p, PAGE, Some(&cursor)));
            assert_eq!(
                r.err(),
                Some(Error::ResyncRequired),
                "{row}: retired grant revision"
            );
            audit(
                row,
                &view(mode, &p, &all).all(row, &p, PAGE).unwrap(),
                &want,
                PAGE,
            );
        }
    }
}

// ------------------------------------------------------- b21/b23 broken

rows!(|n, v| broken(n, Mode::List, v);
    t12_02_broken_page_b21_log_list_complete_none_c_normal_wp04 = "complete",
    t12_02_broken_page_b21_log_list_missing_none_c_normal_wp04 = "missing",
    t12_02_broken_page_b21_log_list_repeat_none_c_normal_wp04 = "repeat",
    t12_02_broken_page_b21_log_list_reordered_none_c_normal_wp04 = "reordered",
    t12_02_broken_page_b21_log_list_empty_none_c_normal_wp04 = "empty",
    t12_02_broken_page_b21_log_list_page_digest_none_c_normal_wp04 = "page_digest",
    t12_02_broken_page_b21_log_list_set_digest_none_c_normal_wp04 = "set_digest",
    t12_02_broken_page_b21_log_list_wrong_total_none_c_normal_wp04 = "wrong_total",
    t12_02_broken_page_b21_log_list_wrong_range_none_c_normal_wp04 = "wrong_range",
    t12_02_broken_page_b21_log_list_wrong_version_none_c_normal_wp04 = "wrong_version",
    t12_02_broken_page_b21_log_list_no_done_none_c_normal_wp04 = "no_done",
    t12_02_broken_page_b21_log_list_withdrawn_none_c_normal_wp04 = "withdrawn",
    t12_02_broken_page_b21_log_list_unknown_none_c_normal_wp04 = "unknown",
);

rows!(|n, v| broken(n, Mode::Evidence, v);
    t12_02_broken_page_b23_evidence_list_complete_none_c_normal_wp04 = "complete",
    t12_02_broken_page_b23_evidence_list_missing_none_c_normal_wp04 = "missing",
    t12_02_broken_page_b23_evidence_list_repeat_none_c_normal_wp04 = "repeat",
    t12_02_broken_page_b23_evidence_list_reordered_none_c_normal_wp04 = "reordered",
    t12_02_broken_page_b23_evidence_list_empty_none_c_normal_wp04 = "empty",
    t12_02_broken_page_b23_evidence_list_page_digest_none_c_normal_wp04 = "page_digest",
    t12_02_broken_page_b23_evidence_list_set_digest_none_c_normal_wp04 = "set_digest",
    t12_02_broken_page_b23_evidence_list_wrong_total_none_c_normal_wp04 = "wrong_total",
    t12_02_broken_page_b23_evidence_list_wrong_range_none_c_normal_wp04 = "wrong_range",
    t12_02_broken_page_b23_evidence_list_wrong_version_none_c_normal_wp04 = "wrong_version",
    t12_02_broken_page_b23_evidence_list_no_done_none_c_normal_wp04 = "no_done",
    t12_02_broken_page_b23_evidence_list_withdrawn_none_c_normal_wp04 = "withdrawn",
    t12_02_broken_page_b23_evidence_list_unknown_none_c_normal_wp04 = "unknown",
);

/// Three valid pages of 41 (20 + 20 + 1), then one independent change.
fn broken(row: &str, mode: Mode, variant: &str) {
    let d = Dom::new();
    let rs = d.texts("m", 41);
    let want = ids(&rs);
    let p = d.p();
    let src = view(mode, &p, &Filter::default());
    let pages = src.all(row, &p, PAGE).unwrap();
    audit(row, &pages, &want, PAGE);
    if variant == "withdrawn" {
        let victim = &rs[25].source_id;
        d.withdraw(victim, "w-broken");
        let r = d.quiet(row, || src.page(&p, PAGE, pages[0].next.as_deref()));
        assert!(
            matches!(r, Err(Error::Denied | Error::ResyncRequired)),
            "{row}: withdrawn set completed: {r:?}"
        );
        let kept: Vec<Key> = want.iter().filter(|k| k.1 != *victim).cloned().collect();
        let fresh = view(mode, &p, &Filter::default())
            .all(row, &p, PAGE)
            .unwrap();
        audit(row, &fresh, &kept, PAGE);
        assert_eq!(
            fresh.len(),
            2,
            "{row}: 40 remaining items form two pages of 20"
        );
        let spliced = [pages[0].clone(), fresh[fresh.len() - 1].clone()];
        assert!(
            verify_pages(&spliced).is_err(),
            "{row}: old page spliced into the refetched set"
        );
        return;
    }
    let before = d.sigma();
    let mut bad = pages.clone();
    match variant {
        "complete" => {}
        "missing" => {
            bad.remove(1);
        }
        "repeat" => bad.insert(2, bad[1].clone()),
        "reordered" => bad.swap(1, 2),
        "empty" => {
            // Claimed span [20, 40) kept, members dropped, page digest made consistent.
            bad[1].members.clear();
            bad[1].page_digest = digest_of(&[]);
        }
        "page_digest" => flip(&mut bad[1].page_digest),
        "set_digest" => flip(&mut bad[2].set_digest),
        "wrong_total" => bad[1].total += 1,
        "wrong_range" => {
            bad[1].start += 1;
            bad[1].end += 1;
        }
        "wrong_version" => bad[1].upper += 1,
        "no_done" => bad[2].done = false,
        "unknown" => {
            // A required member field unknown, with every digest recomputed to match.
            bad[1].members[5].digest.clear();
            bad[1].page_digest = digest_of(&bad[1].members);
            let set = digest_of(&flat(&bad));
            for page in &mut bad {
                page.set_digest = set.clone();
            }
        }
        other => panic!("{row}: unmapped variant {other}"),
    }
    let verdict = verify_pages(&bad);
    if variant == "complete" {
        assert_eq!(verdict, Ok(()), "{row}");
    } else {
        assert!(verdict.is_err(), "{row}: damaged pages certified");
    }
    assert_eq!(
        d.sigma(),
        before,
        "{row}: certification changed business state"
    );
    let again = src.all(row, &p, PAGE).unwrap();
    audit(row, &again, &want, PAGE);
    assert_eq!(
        again[0].set_digest, pages[0].set_digest,
        "{row}: refetch reproduces the original set"
    );
}

// ---------------------------------------------------------- b24 mutable

rows!(mutable;
    t12_05_mutable_snapshot_b24_log_list_pin_none_c_normal_wp04 = "pin",
    t12_05_mutable_snapshot_b24_log_list_append_none_c_normal_wp04 = "append",
    t12_05_mutable_snapshot_b24_log_list_uncommitted_none_c_normal_wp04 = "uncommitted",
    t12_05_mutable_snapshot_b24_log_list_event_not_ordinal_none_c_normal_wp04 = "event_not_ordinal",
    t12_05_mutable_snapshot_b24_log_list_split_tx_none_c_normal_wp04 = "split_tx",
    t12_05_mutable_snapshot_b24_log_list_pin_lost_none_c_normal_wp04 = "pin_lost",
    t12_05_mutable_snapshot_b24_log_list_restart_none_c_normal_wp04 = "restart",
);

fn mutable(row: &str, variant: &str) {
    let list = Src::List(Filter::default());
    match variant {
        "uncommitted" => {
            let d = Dom::new();
            let want = ids(&d.texts("m", 20));
            let before = d.sigma();
            let (d, ev) = kill_at(module_path!(), row, d, "before_commit", "one");
            let after = d.sigma();
            let p = d.p();
            let receipt = p.receipt(KILL_KEY);
            let pages = d.quiet(row, || list.all(row, &p, PAGE));
            if let Some(ev) = ev.as_deref() {
                write_evidence(
                    row,
                    ev,
                    "cold_open.json",
                    &json!({
                        "test": row,
                        "variant": variant,
                        "cut": "before_commit",
                        "op": "one",
                        "cold_reopen_ok": true,
                        "sigma_before": before,
                        "sigma_after": after,
                        "key": KILL_KEY,
                        "receipt_present": matches!(&receipt, Ok(Some(_))),
                        "receipt_error": receipt.as_ref().err().map(|e| format!("{e:?}")),
                        "list_ok": pages.is_ok(),
                        "list_members": pages.as_ref().ok().map(|ps| flat(ps).len()),
                        "expected_members": want.len(),
                    }),
                );
            }
            assert_eq!(after, before, "{row}: interrupted append left no commit");
            assert_eq!(receipt, Ok(None), "{row}: original key proves absence");
            audit(row, &pages.unwrap(), &want, PAGE);
        }
        "event_not_ordinal" => {
            let d = Dom::new();
            d.grant(&task("t1", None), true);
            let mut want = Vec::new();
            for i in 0..21 {
                want.extend(ids(&d.texts(&format!("m{i}"), 1)));
                d.events(
                    &format!("t{i}"),
                    &[Entry {
                        stream: task("t1", None),
                        ..Entry::main(body("t", i))
                    }],
                );
            }
            let main = Src::List(Filter {
                stream: Some(Stream::Main),
                ..Filter::default()
            });
            let p = d.p();
            let pages = d.quiet(row, || main.all(row, &p, PAGE)).unwrap();
            audit(row, &pages, &want, PAGE);
            assert!(
                want.windows(2).all(|w| w[1].0 > w[0].0 + 1),
                "{row}: Main event_seq is noncontiguous"
            );
            assert_eq!(
                (pages[1].start, pages[1].members[0].event_seq),
                (20, want[20].0),
                "{row}: ordinal 20 resolves to event {}",
                want[20].0
            );
        }
        "split_tx" => {
            let d = Dom::new();
            let mut want = ids(&d.texts("m", 19));
            let texts = ["split a", "split b", "split c"];
            let r = d.events("split", &texts.map(Entry::main));
            let p = d.p();
            let pages = d.quiet(row, || list.all(row, &p, PAGE)).unwrap();
            let ms = flat(&pages);
            let tx: Vec<&Member> = ms.iter().filter(|m| m.tx_seq == r.tx_seq).collect();
            assert_eq!(tx.len(), 3, "{row}: one transaction, three events");
            assert_eq!(
                tx[0].event_seq, r.event_seq,
                "{row}: receipt names the first event"
            );
            let digests: Vec<String> = tx.iter().map(|m| m.digest.clone()).collect();
            assert_eq!(
                digests,
                texts.map(|t| sha(t.as_bytes())),
                "{row}: event bodies"
            );
            want.extend(tx.iter().map(|m| (m.event_seq, m.source.clone())));
            audit(row, &pages, &want, PAGE);
            assert_eq!(
                pages[0].members[19].tx_seq, r.tx_seq,
                "{row}: transaction starts on page 1"
            );
            assert!(
                pages[1].members.iter().all(|m| m.tx_seq == r.tx_seq),
                "{row}: and continues on page 2"
            );
        }
        _ => {
            let d = Dom::new();
            let want = ids(&d.texts("m", 21));
            let first = list.page(&d.p(), PAGE, None).unwrap();
            let cursor = first.next.clone().unwrap();
            if variant == "pin_lost" {
                // Original authority: expired continuation cursor before grant retirement.
                let p = d.p();
                let exp = p.limit_cursor(&cursor, Duration::ZERO).unwrap();
                assert_eq!(
                    d.quiet(row, || list.page(&p, PAGE, Some(&exp))).err(),
                    Some(Error::ResyncRequired),
                    "{row}: expired cursor under original authority"
                );
                d.retire_grant_revision();
                let r = d.quiet(row, || list.page(&p, PAGE, Some(&cursor)));
                assert_eq!(
                    r.err(),
                    Some(Error::ResyncRequired),
                    "{row}: retired grant revision"
                );
                audit(row, &list.all(row, &p, PAGE).unwrap(), &want, PAGE);
                return;
            }
            let d = match variant {
                "append" => {
                    d.texts("late", 1);
                    d
                }
                "restart" => d.reopen(),
                _ => d,
            };
            let p = d.p();
            audit(
                row,
                &d.quiet(row, || list.resume(row, &p, first, PAGE)).unwrap(),
                &want,
                PAGE,
            );
        }
    }
}

// ------------------------------------------------------------ b25 bodies

rows!(bodies;
    t12_05_mutable_snapshot_b25_log_read_immutable_none_c_normal_wp04 = "immutable",
    t12_05_mutable_snapshot_b25_log_read_reclaimable_none_c_normal_wp04 = "reclaimable",
    t12_05_mutable_snapshot_b25_log_read_protection_lost_none_c_normal_wp04 = "protection_lost",
    t12_05_mutable_snapshot_b25_log_read_slow_cas_none_c_normal_wp04 = "slow_cas",
    t12_05_mutable_snapshot_b25_log_read_delayed_consumer_none_c_normal_wp04 = "delayed_consumer",
    t12_05_mutable_snapshot_b25_log_read_revocation_in_wait_none_c_normal_wp04 = "revocation_in_wait",
);

fn bodies(row: &str, variant: &str) {
    let d = Dom::new();
    let (t, x) = (text_t(), attachment_x());
    if variant == "slow_cas" {
        let s = d.p().append("s", &t, Some(x.as_slice())).unwrap().source_id;
        let Dom {
            tmp: _tmp,
            store,
            creds,
        } = d;
        let store = Rc::new(store);
        let p = store.authenticate(&creds.p).unwrap();
        // Pause inside before_cas_read to prove writes and WAL reclamation progress during CAS I/O.
        let fired = Rc::new(Cell::new(false));
        let fired_cb = Rc::clone(&fired);
        let store_cb = Rc::clone(&store);
        let tok = creds.p.clone();
        let row_s = row.to_string();
        let _clear = ClearObserve;
        crate::probe::observe(move |stage| {
            if stage == "before_cas_read" && !fired_cb.replace(true) {
                let before = store_cb.status().unwrap().tx_head;
                store_cb
                    .authenticate(&tok)
                    .unwrap()
                    .append("during-cas-io", "concurrent write during cas", None)
                    .unwrap();
                assert_eq!(
                    store_cb.status().unwrap().tx_head,
                    before + 1,
                    "{row_s}: write committed while paused in CAS read"
                );
                let w = store_cb.checkpoint().unwrap();
                assert_eq!(
                    w.checkpointed, w.pages,
                    "{row_s}: WAL reclaimed while paused in CAS read"
                );
            }
        });
        let (mut got, mut at) = (Vec::new(), 0);
        loop {
            let page = p.read_binary(&s, at, MAX_PAGE).unwrap();
            assert_eq!(page.start, at, "{row}: chunk position");
            got.extend_from_slice(&page.bytes);
            at = page.end;
            if page.done {
                break;
            }
        }
        drop(_clear);
        assert!(fired.get(), "{row}: before_cas_read observer fired");
        assert_eq!(
            (got.len(), sha(&got)),
            (x.len(), sha(&x)),
            "{row}: attachment bytes intact"
        );
        return;
    }
    let p = d.p();
    let s = p.append("s", &t, Some(x.as_slice())).unwrap().source_id;
    let write = |key: &str| {
        let before = d.sigma();
        p.append(key, "concurrent write", None).unwrap();
        assert_eq!(
            d.sigma()[0],
            before[0] + 1,
            "{row}: a write commits while the reader waits"
        );
    };
    // A passive checkpoint that reclaims every frame proves no read transaction is held.
    let drained = |label: &str| {
        let w = d.store.checkpoint().unwrap();
        assert_eq!(
            w.checkpointed, w.pages,
            "{row}: {label}: a waiting reader pins the WAL"
        );
    };
    let (first, mut cursor) = d.quiet(row, || p.read_cursor(&s, 0, 256, None)).unwrap();
    assert_eq!(
        (first.start, first.end),
        (0, 254),
        "{row}: first page stops before 中"
    );
    let (mut got, mut at) = (first.bytes.clone(), first.end);
    match variant {
        "immutable" => write("between-pages"),
        "reclaimable" => {
            // Evidence gap: CAS objects have no public GC/reclaimable protection-loss trigger;
            // this proves WAL reclamation with an open body cursor only, not CAS object reclamation.
            write("rec-1");
            write("rec-2");
            let w = d.store.checkpoint_at(0, W).unwrap();
            assert_eq!(
                w.checkpointed, w.pages,
                "{row}: WAL fully reclaimable with open body cursor"
            );
            let obs = d.store.wal_observation().unwrap();
            assert_eq!(obs.backlog, 0, "{row}: zero WAL backlog");
            assert_eq!(
                obs.oldest_local_reader_ms, None,
                "{row}: paused body cursor holds no local reader"
            );
        }
        "protection_lost" => {
            // Evidence gap: CAS objects have no public GC/reclaimable protection-loss trigger;
            // exercises expired cursor / lost read grant as the closest fail-closed control
            // rather than claiming actual CAS object protection loss.
            let exp = p
                .limit_cursor(cursor.as_deref().unwrap(), Duration::ZERO)
                .unwrap();
            assert_eq!(
                d.quiet(row, || p.read_cursor(&s, at, 256, Some(&exp)))
                    .err(),
                Some(Error::ResyncRequired),
                "{row}: expired continuation fails closed"
            );
            d.g().set_read(&s, false).unwrap();
            assert_eq!(
                d.quiet(row, || p.read_cursor(&s, at, 256, cursor.as_deref()))
                    .err(),
                Some(Error::Denied),
                "{row}: lost read grant denied"
            );
            d.g().set_read(&s, true).unwrap();
            assert_eq!(
                d.quiet(row, || p.read_cursor(&s, at, 256, cursor.as_deref()))
                    .err(),
                Some(Error::ResyncRequired),
                "{row}: old cursor rejected after grant round-trip"
            );
            cursor = None;
        }
        "delayed_consumer" => {
            write("while-waiting");
            drained("consumer paused between pages");
        }
        _ => {
            // revocation_in_wait
            d.g().set_read(&s, false).unwrap();
            let r = d.quiet(row, || p.read_cursor(&s, at, 256, cursor.as_deref()));
            assert_eq!(
                r.err(),
                Some(Error::Denied),
                "{row}: delivery after revocation"
            );
            d.g().set_read(&s, true).unwrap();
            cursor = None;
        }
    }
    loop {
        let (page, next) = d
            .quiet(row, || p.read_cursor(&s, at, 256, cursor.as_deref()))
            .unwrap();
        assert_eq!(page.start, at, "{row}: continuation position");
        got.extend_from_slice(&page.bytes);
        at = page.end;
        if page.done {
            assert_eq!(next, None, "{row}: done carries no cursor");
            break;
        }
        cursor = next;
    }
    assert!(
        got == t.as_bytes(),
        "{row}: reassembled {} bytes, sha {}",
        got.len(),
        sha(&got)
    );
}

// ---------------------------------------------------------- b26 snapshot

rows!(snapshots;
    t01_09_reconnect_scope_b26_snapshot_before_commit_none_c_normal_wp04 = "before_commit",
    t01_09_reconnect_scope_b26_snapshot_after_commit_none_c_normal_wp04 = "after_commit",
    t01_09_reconnect_scope_b26_snapshot_during_two_events_none_c_normal_wp04 = "during_two_events",
    t01_09_reconnect_scope_b26_snapshot_restricted_none_c_normal_wp04 = "restricted",
    t01_09_reconnect_scope_b26_snapshot_full_none_c_normal_wp04 = "full",
    t01_09_reconnect_scope_b26_snapshot_wrong_domain_none_c_normal_wp04 = "wrong_domain",
    t01_09_reconnect_scope_b26_snapshot_no_grant_none_c_normal_wp04 = "no_grant",
);

fn snapshots(row: &str, variant: &str) {
    let all = Filter::default();
    match variant {
        "before_commit" | "after_commit" => {
            let d = Dom::new();
            let rs = d.texts("m", 2);
            let s0 = d.p().snapshot(&all).unwrap();
            let b = d.sigma();
            let cut = if variant == "before_commit" {
                "before_commit"
            } else {
                "after_commit_before_receipt"
            };
            let (d, ev) = kill_at(module_path!(), row, d, cut, "one");
            let after = d.sigma();
            let p = d.p();
            let s1 = d.quiet(row, || p.snapshot(&all)).unwrap();
            let receipt = p.receipt(KILL_KEY).unwrap();
            if let Some(ev) = ev.as_deref() {
                write_evidence(
                    row,
                    ev,
                    "cold_open.json",
                    &json!({
                        "test": row,
                        "variant": variant,
                        "cut": cut,
                        "op": "one",
                        "cold_reopen_ok": true,
                        "sigma_before": b,
                        "sigma_after": after,
                        "key": KILL_KEY,
                        "receipt_present": receipt.is_some(),
                        "receipt_tx_seq": receipt.as_ref().map(|r| r.tx_seq),
                        "receipt_event_seq": receipt.as_ref().map(|r| r.event_seq),
                        "snapshot_before_count": s0.members.len(),
                        "snapshot_after_count": s1.members.len(),
                        "snapshot_unchanged": s1.members == s0.members,
                    }),
                );
            }
            if variant == "before_commit" {
                assert_eq!((receipt, after), (None, b), "{row}: nothing accepted");
                assert_eq!(s1.members, s0.members, "{row}: projection unchanged");
            } else {
                let r = receipt.expect("original receipt after reconnect");
                assert_eq!(
                    keys(&s1.members),
                    [ids(&rs), ids(&[r])].concat(),
                    "{row}: committed event projected"
                );
                assert_eq!(
                    after,
                    [b[0] + 1, b[1] + 1, b[2] + 1, b[3] + 1, b[4] + 1, b[5]],
                    "{row}: exactly one commit"
                );
            }
        }
        "during_two_events" => {
            // In-process visibility during transaction installation before COMMIT.
            {
                let d = Dom::new();
                let rs = d.texts("m", 2);
                let dir = d.dir();
                let before = Store::snapshot(&dir).unwrap();
                let hits = Rc::new(Cell::new(0usize));
                let hits_cb = Rc::clone(&hits);
                let row_s = row.to_string();
                crate::probe::observe(move |stage| {
                    if stage == "log_event_installed" {
                        hits_cb.set(hits_cb.get() + 1);
                        let mid = Store::snapshot(&dir).unwrap();
                        assert_eq!(
                            (mid.tx_head, mid.events),
                            (before.tx_head, before.events),
                            "{row_s}: partial event visible during tx install"
                        );
                    }
                });
                let r = d.events("in-tx", &[Entry::main("tx a"), Entry::main("tx b")]);
                crate::probe::observe(|_| {});
                assert_eq!(hits.get(), 2, "{row}: both event installations observed");
                let after = Store::snapshot(&d.dir()).unwrap();
                assert_eq!(
                    (after.tx_head, after.events),
                    (before.tx_head + 1, before.events + 2),
                    "{row}: both events visible atomically after commit"
                );
                let snap = d.p().snapshot(&all).unwrap();
                let added: Vec<&Member> = snap
                    .members
                    .iter()
                    .filter(|m| rs.iter().all(|b| b.source_id != m.source))
                    .collect();
                assert_eq!(added.len(), 2, "{row}: snapshot projects full two-event tx");
                assert_eq!(
                    (added[0].tx_seq, added[1].tx_seq, added[0].event_seq),
                    (r.tx_seq, r.tx_seq, r.event_seq),
                    "{row}: tx_seq matches receipt"
                );
            }
            for (cut, n) in [("before_commit", 0), ("after_commit_before_receipt", 2)] {
                let d = Dom::new();
                let rs = d.texts("m", 2);
                let before = d.sigma();
                let (d, ev) = kill_at(module_path!(), row, d, cut, "two");
                let after = d.sigma();
                let p = d.p();
                let snap = p.snapshot(&all).unwrap();
                let new: Vec<&Member> = snap
                    .members
                    .iter()
                    .filter(|m| rs.iter().all(|r| r.source_id != m.source))
                    .collect();
                let receipt = p.receipt(KILL_KEY).unwrap();
                if let Some(ev) = ev.as_deref() {
                    write_evidence(
                        row,
                        ev,
                        "cold_open.json",
                        &json!({
                            "test": row,
                            "variant": variant,
                            "cut": cut,
                            "op": "two",
                            "cold_reopen_ok": true,
                            "sigma_before": before,
                            "sigma_after": after,
                            "key": KILL_KEY,
                            "receipt_present": receipt.is_some(),
                            "receipt_tx_seq": receipt.as_ref().map(|r| r.tx_seq),
                            "receipt_event_seq": receipt.as_ref().map(|r| r.event_seq),
                            "snapshot_after_count": snap.members.len(),
                            "new_events_count": new.len(),
                            "expected_new_events": n,
                            "new_event_seqs": new.iter().map(|m| m.event_seq).collect::<Vec<_>>(),
                            "new_tx_seqs": new.iter().map(|m| m.tx_seq).collect::<Vec<_>>(),
                        }),
                    );
                }
                assert_eq!(new.len(), n, "{row}: {cut}: all or none of the transaction");
                match receipt {
                    Some(r) => {
                        assert_eq!(n, 2, "{row}: {cut}: receipt without events");
                        assert_eq!(
                            (new[0].tx_seq, new[1].tx_seq, new[0].event_seq),
                            (r.tx_seq, r.tx_seq, r.event_seq),
                            "{row}: {cut}"
                        );
                    }
                    None => assert_eq!(n, 0, "{row}: {cut}: events without receipt"),
                }
            }
        }
        "full" | "restricted" => {
            let d = Dom::new();
            let rs = d.texts("m", 2);
            let t1 = task("t1", None);
            d.grant(&t1, true);
            let span = Span {
                source: rs[0].source_id.clone(),
                rev: 1,
                start: 0,
                end: 4,
            };
            let step = Entry {
                stream: t1.clone(),
                dependencies: vec![span.clone()],
                causes: vec![rs[0].event_seq],
                ..Entry::main("task step")
            };
            let tx = d.events("task", &[step]);
            let back = Span {
                source: tx.source_id.clone(),
                rev: 1,
                start: 0,
                end: 4,
            };
            let reply = d.events(
                "reply",
                &[Entry {
                    causes: vec![tx.event_seq],
                    dependencies: vec![back],
                    ..Entry::main("main reply")
                }],
            );
            let reply_cause_only = d.events(
                "reply-cause",
                &[Entry {
                    causes: vec![tx.event_seq],
                    ..Entry::main("main cause only")
                }],
            );
            if variant == "restricted" {
                d.grant(&t1, false);
            }
            let p = d.p();
            let snap = d.quiet(row, || p.snapshot(&all)).unwrap();
            let listed = flat(&Src::List(all.clone()).all(row, &p, PAGE).unwrap());
            assert_eq!(
                snap.members, listed,
                "{row}: snapshot equals the authorized list"
            );
            if variant == "full" {
                assert_eq!(
                    keys(&snap.members),
                    ids(&[
                        rs[0].clone(),
                        rs[1].clone(),
                        tx.clone(),
                        reply.clone(),
                        reply_cause_only
                    ]),
                    "{row}"
                );
                let m = &snap.members[2];
                assert_eq!(
                    (&m.stream, &m.causes, &m.dependencies, m.tx_seq),
                    (&t1, &vec![rs[0].event_seq], &vec![span], tx.tx_seq),
                    "{row}: task event references"
                );
                assert_eq!(
                    snap.members[3].causes,
                    vec![tx.event_seq],
                    "{row}: reply cause"
                );
                assert_eq!(
                    snap.members[4].causes,
                    vec![tx.event_seq],
                    "{row}: cause-only reply"
                );
            } else {
                // reply depends on revoked Task tx via Span, so reply is also hidden; cause-only reply stays visible with tx stripped.
                assert_eq!(
                    keys(&snap.members),
                    ids(&[rs[0].clone(), rs[1].clone(), reply_cause_only]),
                    "{row}: span-dependent reply hidden, cause-only visible"
                );
                let leak = snap.members.iter().any(|m| {
                    m.source == tx.source_id
                        || m.source == reply.source_id
                        || m.event_seq == tx.event_seq
                        || m.event_seq == reply.event_seq
                        || m.causes.contains(&tx.event_seq)
                        || m.dependencies.iter().any(|s| s.source == tx.source_id)
                });
                assert!(
                    !leak,
                    "{row}: restricted Task or dependent identity disclosed"
                );
                let r = d.quiet(row, || {
                    p.snapshot(&Filter {
                        stream: Some(t1),
                        ..Filter::default()
                    })
                });
                assert_eq!(r.err(), Some(Error::Denied), "{row}: revoked stream");
                // Restricted projection uses opaque 64-hex markers and watermark.
                let rsnap = d.quiet(row, || p.restricted_snapshot(&all)).unwrap();
                assert_eq!(
                    rsnap.members.len(),
                    3,
                    "{row}: restricted_snapshot member count"
                );
                assert!(
                    is_hex64(&rsnap.watermark),
                    "{row}: restricted watermark is 64-hex opaque"
                );
                for rm in &rsnap.members {
                    assert!(
                        is_hex64(&rm.transaction) && is_hex64(&rm.event) && is_hex64(&rm.source),
                        "{row}: opaque 64-hex markers"
                    );
                    assert!(
                        !rm.source.contains(&tx.source_id.0)
                            && !rm.source.contains(&reply.source_id.0),
                        "{row}: no raw ids"
                    );
                }
                assert_eq!(
                    d.quiet(row, || d.q().restricted_snapshot(&all)).err(),
                    Some(Error::Denied),
                    "{row}: q denied restricted_snapshot"
                );
                let after = d.texts("after", 1);
                let rbatch = d
                    .quiet(row, || p.restricted_sync(&all, &rsnap.watermark, BIG))
                    .unwrap();
                assert!(
                    !rbatch.invalidated
                        && rbatch.transactions.len() == 1
                        && rbatch.transactions[0].len() == 1,
                    "{row}: restricted_sync delivers new tx"
                );
                assert_eq!(
                    rbatch.transactions[0][0].length,
                    body("after", 0).len(),
                    "{row}: restricted_sync length"
                );
                assert!(
                    is_hex64(&rbatch.watermark) && rbatch.watermark != rsnap.watermark,
                    "{row}: restricted_sync watermark advances"
                );
                assert!(
                    !rbatch.watermark.contains(&after[0].source_id.0),
                    "{row}: opaque watermark"
                );
            }
        }
        "wrong_domain" => {
            let d = Dom::new();
            d.texts("m", 2);
            let e = Dom::new();
            let foreign = e.texts("e", 1).remove(0).source_id;
            let p = d.p();
            let r = d.quiet(row, || {
                p.snapshot(&Filter {
                    source: Some(foreign),
                    ..Filter::default()
                })
            });
            assert!(
                !matches!(&r, Ok(s) if !s.members.is_empty()),
                "{row}: foreign source projected"
            );
        }
        _ => {
            // no_grant
            let d = Dom::new();
            d.texts("m", 2);
            let q = d.q();
            assert_eq!(
                d.quiet(row, || q.snapshot(&all)).err(),
                Some(Error::Denied),
                "{row}"
            );
        }
    }
}

// --------------------------------------------------------------- b27 sync

rows!(syncs;
    t01_09_reconnect_scope_b27_sync_valid_none_c_normal_wp04 = "valid",
    t01_09_reconnect_scope_b27_sync_domain_none_c_normal_wp04 = "domain",
    t01_09_reconnect_scope_b27_sync_filter_none_c_normal_wp04 = "filter",
    t01_09_reconnect_scope_b27_sync_grant_none_c_normal_wp04 = "grant",
    t01_09_reconnect_scope_b27_sync_watermark_none_c_normal_wp04 = "watermark",
    t01_09_reconnect_scope_b27_sync_gap_none_c_normal_wp04 = "gap",
    t01_09_reconnect_scope_b27_sync_fork_none_c_normal_wp04 = "fork",
    t01_09_reconnect_scope_b27_sync_duplicate_none_c_normal_wp04 = "duplicate",
    t01_09_reconnect_scope_b27_sync_frame_minus_none_c_normal_wp04 = "frame_minus",
    t01_09_reconnect_scope_b27_sync_frame_exact_none_c_normal_wp04 = "frame_exact",
    t01_09_reconnect_scope_b27_sync_oversized_none_c_normal_wp04 = "oversized",
    t01_09_reconnect_scope_b27_sync_partial_none_c_normal_wp04 = "partial",
    t01_09_reconnect_scope_b27_sync_restore_epoch_none_c_normal_wp04 = "restore_epoch",
    t01_09_reconnect_scope_b27_sync_takeover_id_none_c_normal_wp04 = "takeover_id",
    t01_09_reconnect_scope_b27_sync_principal_none_c_normal_wp04 = "principal",
    t01_09_reconnect_scope_b27_sync_restricted_none_c_normal_wp04 = "restricted",
);

fn copy_dir(from: &Path, to: &Path) {
    std::fs::DirBuilder::new().mode(0o700).create(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dst = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dst);
        } else {
            std::fs::copy(e.path(), &dst).unwrap();
        }
    }
}

/// Isolated internal check on the genuine "sync" watermark token (not a live
/// restore or takeover): confirms trusted view.subject() matches p.binding(),
/// the unaltered token passes, altering one subject component fails with
/// ResyncRequired, current sync remains uninvalidated, preexisting source u
/// reads back its expected bytes under current owner rights, and post-append
/// recovery binds an authenticated fresh snapshot to the expected members.
fn sync_subject_check(
    row: &str,
    d: &Dom,
    p: &Handle<'_>,
    all: &Filter,
    base: &[Receipt],
    w0: &str,
    field: &str,
) {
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
        "{row}: trusted view.subject() matches binding"
    );
    assert!(
        view.verified_payload(view.subject(), "sync", w0).is_ok(),
        "{row}: unaltered sync token accepted"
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
            assert_eq!(
                d.quiet(row, || view.verified_payload(bad, "sync", w0))
                    .err(),
                Some(Error::ResyncRequired),
                "{row}: restore_epoch mismatch"
            );
        }
        "takeover_id" => {
            let e = Dom::new();
            let eb = e.p().binding().unwrap();
            assert_ne!(
                eb.takeover_id, view.identity.takeover_id,
                "{row}: distinct takeover_id"
            );
            let alt_id = crate::types::Identity {
                takeover_id: eb.takeover_id,
                ..view.identity.clone()
            };
            let bad = crate::log::CursorSubject {
                identity: &alt_id,
                ..view.subject()
            };
            assert_eq!(
                d.quiet(row, || view.verified_payload(bad, "sync", w0))
                    .err(),
                Some(Error::ResyncRequired),
                "{row}: takeover_id mismatch"
            );
        }
        "principal" => {
            let e = Dom::new();
            let eb = e.p().binding().unwrap();
            assert_ne!(
                eb.principal, view.principal,
                "{row}: distinct owner principal"
            );
            let bad = crate::log::CursorSubject {
                principal: &eb.principal,
                ..view.subject()
            };
            assert_eq!(
                d.quiet(row, || view.verified_payload(bad, "sync", w0))
                    .err(),
                Some(Error::ResyncRequired),
                "{row}: principal mismatch"
            );
        }
        other => panic!("{row}: unknown subject field {other}"),
    }
    let ok_sync = d.quiet(row, || p.sync(all, w0, BIG)).unwrap();
    assert!(
        !ok_sync.invalidated && ok_sync.transactions.is_empty(),
        "{row}: legitimate current sync must not be invalidated before new work"
    );
    assert_eq!(
        d.quiet(row, || d.q().sync(all, w0, BIG)).err(),
        Some(Error::Denied),
        "{row}: current denial stays distinct"
    );
    let u = &base[0];
    let want_u = body("m", 0);
    let read_u = d
        .quiet(row, || p.read(&u.source_id, 0, want_u.len() + 16))
        .unwrap();
    assert!(
        read_u.done && read_u.bytes == want_u.as_bytes(),
        "{row}: preexisting source u original bytes intact under current owner rights"
    );
    assert_eq!(
        d.quiet(row, || d.q().read(&u.source_id, 0, want_u.len() + 16))
            .err(),
        Some(Error::Denied),
        "{row}: q denied reading preexisting source u"
    );
    let new = d.texts("n", 1);
    let b = p.sync(all, w0, BIG).unwrap();
    assert!(
        !b.invalidated && b.transactions.len() == 1,
        "{row}: fresh sync progresses after append"
    );
    assert_eq!(
        keys(&b.transactions[0]),
        ids(&new),
        "{row}: synced new tx matches receipt"
    );
    let fresh = d.quiet(row, || p.snapshot(all)).unwrap();
    assert_eq!(
        keys(&fresh.members),
        [ids(base), ids(&new)].concat(),
        "{row}: authenticated fresh snapshot matches expected members"
    );
    assert_eq!(
        fresh.watermark, b.watermark,
        "{row}: fresh snapshot watermark matches post-append sync"
    );
    assert_eq!(
        d.quiet(row, || d.q().snapshot(all)).err(),
        Some(Error::Denied),
        "{row}: q denied fresh snapshot"
    );
}

fn syncs(row: &str, variant: &str) {
    let d = Dom::new();
    let base = d.texts("m", 2);
    let all = Filter::default();
    let s0 = d.p().snapshot(&all).unwrap();
    let w0 = s0.watermark.clone();
    let rejected = |d: &Dom, w: &str, f: &Filter| {
        let p = d.p();
        d.quiet(row, || p.sync(f, w, BIG)).err()
    };
    let resync = Some(Error::ResyncRequired);
    match variant {
        "valid" | "duplicate" => {
            let new = d.texts("n", 2);
            let p = d.p();
            let b = d.quiet(row, || p.sync(&all, &w0, BIG)).unwrap();
            assert!(!b.invalidated, "{row}");
            let frames: Vec<Vec<Key>> = b.transactions.iter().map(|t| keys(t)).collect();
            let receipts: Vec<Vec<Key>> =
                new.iter().map(|r| ids(std::slice::from_ref(r))).collect();
            assert_eq!(
                frames, receipts,
                "{row}: whole transactions after the watermark"
            );
            let txs: Vec<u64> = b.transactions.iter().map(|t| t[0].tx_seq).collect();
            assert_eq!(
                txs,
                new.iter().map(|r| r.tx_seq).collect::<Vec<_>>(),
                "{row}: reconciled to receipts"
            );
            let mut cache = Some(s0.clone());
            assert_eq!(
                d.quiet(row, || p.apply_sync(&all, &mut cache, &b)),
                Ok(()),
                "{row}: apply_sync installs suffix atomically"
            );
            let fresh = p.snapshot(&all).unwrap();
            assert_eq!(
                cache.as_ref().unwrap().members,
                fresh.members,
                "{row}: applied cache equals fresh snapshot"
            );
            assert_eq!(
                cache.as_ref().unwrap().watermark,
                b.watermark,
                "{row}: watermark advanced"
            );
            if variant == "duplicate" {
                // Reapplying the identical valid batch through production apply_sync is idempotent.
                assert_eq!(
                    d.quiet(row, || p.apply_sync(&all, &mut cache, &b)),
                    Ok(()),
                    "{row}: duplicate apply_sync is idempotent"
                );
                assert_eq!(
                    cache.as_ref().unwrap().members,
                    fresh.members,
                    "{row}: no duplicate members after redelivery"
                );
                let again = d.quiet(row, || p.sync(&all, &w0, BIG)).unwrap();
                assert_eq!(
                    again.transactions, b.transactions,
                    "{row}: redelivery is identical"
                );
                assert_eq!(
                    d.quiet(row, || p.apply_sync(&all, &mut cache, &again)),
                    Ok(()),
                    "{row}: redelivered batch idempotent"
                );
                assert_eq!(
                    cache.as_ref().unwrap().members.len(),
                    4,
                    "{row}: exact cardinality preserved"
                );
            }
            let tail = p.sync(&all, &b.watermark, BIG).unwrap();
            assert!(
                tail.transactions.is_empty() && !tail.invalidated,
                "{row}: nothing after the new watermark"
            );
        }
        "domain" => {
            let e = Dom::new();
            e.texts("e", 2);
            let foreign = e.p().snapshot(&all).unwrap().watermark;
            assert_eq!(rejected(&d, &foreign, &all), resync, "{row}");
        }
        "filter" => {
            let main = Filter {
                stream: Some(Stream::Main),
                ..Filter::default()
            };
            assert_eq!(rejected(&d, &w0, &main), resync, "{row}");
        }
        "grant" => {
            d.retire_grant_revision();
            assert_eq!(rejected(&d, &w0, &all), resync, "{row}: authority changed");
        }
        "watermark" => {
            let mut w = w0.clone();
            flip(&mut w);
            assert_eq!(rejected(&d, &w, &all), resync, "{row}: tampered watermark");
            assert!(d.p().sync(&all, &w0, BIG).is_ok(), "{row}: control");
        }
        "gap" => {
            let new = d.texts("n", 2);
            let p = d.p();
            let b = d.quiet(row, || p.sync(&all, &w0, BIG)).unwrap();
            assert_eq!(b.transactions.len(), 2, "{row}: two new transactions");
            let mut gapped = b.clone();
            gapped.transactions.remove(0);
            let mut cache = Some(s0.clone());
            assert_eq!(
                d.quiet(row, || p.apply_sync(&all, &mut cache, &gapped)),
                Err(Error::ResyncRequired),
                "{row}: missing transaction rejected"
            );
            assert!(cache.is_none(), "{row}: failed apply_sync clears cache");
            let fresh = p.snapshot(&all).unwrap();
            assert_eq!(
                keys(&fresh.members),
                [ids(&base), ids(&new)].concat(),
                "{row}: fresh resnapshot complete and ordered"
            );
        }
        "fork" => {
            let _ = d.store.checkpoint().unwrap();
            let Dom { tmp, store, creds } = d;
            drop(store);
            copy_dir(&tmp.path().join("d"), &tmp.path().join("f"));
            let d = Dom {
                store: Store::open(&tmp.path().join("d")).unwrap(),
                tmp,
                creds,
            };
            let fork = Store::open(&d.tmp.path().join("f")).expect("open disposable fork");
            let fp = fork.authenticate(&d.creds.p).unwrap();
            fp.append("fork-only", "fork divergent body", None).unwrap();
            let wf = fp.snapshot(&all).unwrap().watermark;
            let fb = fp.sync(&all, &w0, BIG).unwrap();
            let main_new = d.texts("main-only", 1);
            assert_eq!(
                rejected(&d, &wf, &all),
                resync,
                "{row}: watermark from a forked copy"
            );
            let mut cache = Some(s0.clone());
            assert_eq!(
                d.quiet(row, || d.p().apply_sync(&all, &mut cache, &fb)),
                Err(Error::ResyncRequired),
                "{row}: forked batch rejected by apply_sync"
            );
            assert!(cache.is_none(), "{row}: forked apply_sync clears cache");
            let fresh = d.p().snapshot(&all).unwrap();
            assert_eq!(
                keys(&fresh.members),
                [ids(&base), ids(&main_new)].concat(),
                "{row}: fresh snapshot after fork rejection"
            );
            assert!(
                d.p().sync(&all, &w0, BIG).is_ok(),
                "{row}: control on the original"
            );
        }
        "frame_minus" | "frame_exact" | "oversized" => {
            let r = d.texts("n", 1).remove(0);
            let p = d.p();
            let full = p.sync(&all, &w0, BIG).unwrap();
            assert_eq!(full.transactions.len(), 1, "{row}");
            let size = serde_json::to_vec(&full.transactions[0]).unwrap().len();
            let frame = match variant {
                "frame_minus" => size + 1,
                "frame_exact" => size,
                _ => size - 1,
            };
            let b = d.quiet(row, || p.sync(&all, &w0, frame)).unwrap();
            if variant == "oversized" {
                assert!(
                    b.invalidated && b.transactions.is_empty(),
                    "{row}: oversized frame delivered"
                );
                let mut cache = Some(s0.clone());
                assert_eq!(
                    d.quiet(row, || p.apply_sync(&all, &mut cache, &b)),
                    Err(Error::ResyncRequired),
                    "{row}: invalidated batch rejected by apply_sync"
                );
                assert!(
                    cache.is_none(),
                    "{row}: invalidated apply_sync clears cache"
                );
                let fresh = p.snapshot(&all).unwrap();
                assert_eq!(
                    keys(&fresh.members),
                    [ids(&base), ids(&[r])].concat(),
                    "{row}: resnapshot"
                );
            } else {
                assert_eq!(
                    (b.invalidated, &b.transactions),
                    (false, &full.transactions),
                    "{row}: frame of {size} bytes in {frame}"
                );
            }
        }
        "partial" => {
            let r = d.events("pair", &[Entry::main("pair a"), Entry::main("pair b")]);
            let p = d.p();
            let full = p.sync(&all, &w0, BIG).unwrap();
            assert_eq!(full.transactions.len(), 1, "{row}");
            let tx = &full.transactions[0];
            assert!(
                tx.len() == 2 && tx.iter().all(|m| m.tx_seq == r.tx_seq),
                "{row}: one two-event transaction"
            );
            let whole = serde_json::to_vec(tx).unwrap().len();
            let one = serde_json::to_vec(&tx[..1]).unwrap().len();
            assert!(one < whole - 1, "{row}: a single event would fit the frame");
            let b = d.quiet(row, || p.sync(&all, &w0, whole - 1)).unwrap();
            assert!(
                b.invalidated && b.transactions.is_empty(),
                "{row}: partial transaction never emitted"
            );
            // Feed a truncated two-event transaction into real apply_sync: must reject and clear cache.
            let mut partial = full.clone();
            partial.transactions[0].truncate(1);
            let mut cache = Some(s0.clone());
            assert_eq!(
                d.quiet(row, || p.apply_sync(&all, &mut cache, &partial)),
                Err(Error::ResyncRequired),
                "{row}: truncated tx rejected by apply_sync"
            );
            assert!(cache.is_none(), "{row}: partial apply_sync clears cache");
            // After torn frame rejection and before resync, read unrelated authorized source base[0]
            // and verify complete original bytes (read must not mutate DB state).
            let u = &base[0];
            let want_u = body("m", 0);
            let read_u = d
                .quiet(row, || p.read(&u.source_id, 0, want_u.len() + 16))
                .unwrap();
            assert!(
                read_u.done && read_u.bytes == want_u.as_bytes(),
                "{row}: unrelated authorized source base[0] original bytes intact during torn rejection"
            );
            assert_eq!(
                (read_u.start, read_u.end),
                (0, want_u.len()),
                "{row}: base[0] exact byte range intact"
            );
            // Ordered full recovery: refetch complete snapshot and verify old pair result + receipt.
            let fresh = d.quiet(row, || p.snapshot(&all)).unwrap();
            assert_eq!(
                keys(&fresh.members),
                [ids(&base), keys(tx)].concat(),
                "{row}: refetched snapshot complete and ordered"
            );
            let pair_receipt = d
                .quiet(row, || p.receipt("pair"))
                .unwrap()
                .expect("old pair receipt present after recovery");
            assert_eq!(
                (
                    pair_receipt.tx_seq,
                    pair_receipt.event_seq,
                    &pair_receipt.source_id
                ),
                (r.tx_seq, r.event_seq, &r.source_id),
                "{row}: old pair receipt unchanged after recovery"
            );
            let pair_a = d.quiet(row, || p.read(&tx[0].source, 0, 64)).unwrap();
            let pair_b = d.quiet(row, || p.read(&tx[1].source, 0, 64)).unwrap();
            assert!(
                pair_a.done && pair_a.bytes == b"pair a",
                "{row}: old pair event 1 bytes intact"
            );
            assert!(
                pair_b.done && pair_b.bytes == b"pair b",
                "{row}: old pair event 2 bytes intact"
            );
            assert_eq!(
                tx[0].digest,
                sha(b"pair a"),
                "{row}: old pair event 1 digest"
            );
            assert_eq!(
                tx[1].digest,
                sha(b"pair b"),
                "{row}: old pair event 2 digest"
            );
            // Submit a fresh legitimate new command after recovery, read back its bytes,
            // and distinguish it from earlier work (base[0] and pair).
            let after_key = "after-partial-recovery";
            let after_body = "fresh post-recovery payload";
            let after = p.append(after_key, after_body, None).unwrap();
            assert_ne!(
                after.tx_seq, r.tx_seq,
                "{row}: new tx_seq distinct from old pair tx"
            );
            assert_ne!(
                after.event_seq, base[0].event_seq,
                "{row}: new event_seq distinct from base[0]"
            );
            assert!(
                tx.iter()
                    .all(|m| m.event_seq != after.event_seq && m.source != after.source_id),
                "{row}: new command distinct from old pair events"
            );
            let read_after = d
                .quiet(row, || p.read(&after.source_id, 0, after_body.len() + 16))
                .unwrap();
            assert!(
                read_after.done && read_after.bytes == after_body.as_bytes(),
                "{row}: new command bytes read back intact"
            );
            assert_ne!(
                read_after.bytes,
                want_u.as_bytes(),
                "{row}: new command bytes distinct from base[0]"
            );
            assert_ne!(
                read_after.bytes, b"pair a",
                "{row}: new command bytes distinct from pair a"
            );
            assert_ne!(
                read_after.bytes, b"pair b",
                "{row}: new command bytes distinct from pair b"
            );
            let tail = d
                .quiet(row, || p.sync(&all, &fresh.watermark, BIG))
                .unwrap();
            assert!(
                !tail.invalidated && tail.transactions.len() == 1,
                "{row}: post-recovery sync emits only the new command"
            );
            assert_eq!(
                keys(&tail.transactions[0]),
                ids(std::slice::from_ref(&after)),
                "{row}: post-recovery sync matches new receipt"
            );
            let final_snap = d.quiet(row, || p.snapshot(&all)).unwrap();
            assert_eq!(
                keys(&final_snap.members),
                [ids(&base), keys(tx), ids(std::slice::from_ref(&after))].concat(),
                "{row}: final snapshot ordered with base, old pair, and new command"
            );
        }
        "restore_epoch" | "takeover_id" | "principal" => {
            sync_subject_check(row, &d, &d.p(), &all, &base, &w0, variant);
        }
        _ => {
            // restricted
            let t1 = task("t1", None);
            d.grant(&t1, true);
            let main = Filter {
                stream: Some(Stream::Main),
                ..Filter::default()
            };
            let w = d.p().snapshot(&main).unwrap().watermark;
            let rw = d.p().restricted_snapshot(&main).unwrap().watermark;
            let hidden = d.events(
                "task",
                &[Entry {
                    stream: t1,
                    ..Entry::main("task step")
                }],
            );
            let shown = d.texts("n", 1);
            let p = d.p();
            let b = d.quiet(row, || p.sync(&main, &w, BIG)).unwrap();
            let frames: Vec<Vec<Key>> = b.transactions.iter().map(|t| keys(t)).collect();
            assert_eq!(
                frames,
                vec![ids(&shown)],
                "{row}: only the authorized projection"
            );
            let leak = b
                .transactions
                .iter()
                .flatten()
                .any(|m| m.source == hidden.source_id || m.event_seq == hidden.event_seq);
            assert!(
                !leak && !b.watermark.contains(&hidden.source_id.0),
                "{row}: restricted identity disclosed"
            );
            let rb = d.quiet(row, || p.restricted_sync(&main, &rw, BIG)).unwrap();
            assert!(
                !rb.invalidated && rb.transactions.len() == 1 && rb.transactions[0].len() == 1,
                "{row}: restricted_sync hides Task without gap"
            );
            let rm = &rb.transactions[0][0];
            assert!(
                is_hex64(&rm.transaction)
                    && is_hex64(&rm.event)
                    && is_hex64(&rm.source)
                    && is_hex64(&rb.watermark),
                "{row}: opaque 64-hex markers"
            );
            assert_eq!(
                d.quiet(row, || d.q().restricted_sync(&main, &rw, BIG))
                    .err(),
                Some(Error::Denied),
                "{row}: q denied restricted_sync"
            );
            let mut bad_rw = rw.clone();
            flip(&mut bad_rw);
            assert_eq!(
                d.quiet(row, || p.restricted_sync(&main, &bad_rw, BIG))
                    .err(),
                resync,
                "{row}: altered restricted watermark rejected"
            );
            d.retire_grant_revision();
            assert_eq!(
                d.quiet(row, || p.restricted_sync(&main, &rw, BIG)).err(),
                resync,
                "{row}: permission change forces resync"
            );
        }
    }
}

// ------------------------------------------------------ b28/b29 WAL progress

rows!(wal_rows;
    t13_05_wal_progress_b28_checkpoint_writes_stalled_none_c_normal_wp04 = "writes_stalled",
    t13_05_wal_progress_b28_checkpoint_reads_only_none_c_normal_wp04 = "reads_only",
    t13_05_wal_progress_b28_checkpoint_advancing_none_c_normal_wp04 = "advancing",
    t13_05_wal_progress_b28_checkpoint_busy_advancing_none_c_normal_wp04 = "busy_advancing",
    t13_05_wal_progress_b28_checkpoint_busy_stalled_none_c_normal_wp04 = "busy_stalled",
    t13_05_wal_progress_b28_checkpoint_single_short_none_c_normal_wp04 = "single_short",
    t13_05_wal_progress_b28_checkpoint_overlap_short_none_c_normal_wp04 = "overlap_short",
    t13_05_wal_progress_b28_checkpoint_long_consumer_none_c_normal_wp04 = "long_consumer",
    t13_05_wal_progress_b28_checkpoint_size_only_none_c_normal_wp04 = "size_only",
    t13_05_wal_progress_b28_checkpoint_success_only_none_c_normal_wp04 = "success_only",
    t13_05_wal_progress_b28_checkpoint_generation_change_none_c_normal_wp04 = "generation_change",
    t13_05_wal_progress_b28_checkpoint_truncate_none_c_normal_wp04 = "truncate",
);

rows!(window;
    t13_05_wal_progress_b29_checkpoint_within_window_none_c_normal_wp04 = "within_window",
    t13_05_wal_progress_b29_checkpoint_deadline_progress_none_c_normal_wp04 = "deadline_progress",
    t13_05_wal_progress_b29_checkpoint_deadline_still_none_c_normal_wp04 = "deadline_still",
    t13_05_wal_progress_b29_checkpoint_late_progress_none_c_normal_wp04 = "late_progress",
    t13_05_wal_progress_b29_checkpoint_observer_none_c_normal_wp04 = "observer",
    t13_05_wal_progress_b29_checkpoint_list_none_c_normal_wp04 = "list",
    t13_05_wal_progress_b29_checkpoint_write_failure_none_c_normal_wp04 = "write_failure",
);

/// A real external short READ ONLY transaction that pins the current WAL snapshot.
fn reader(d: &Dom) -> rusqlite::Connection {
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY;
    let c = rusqlite::Connection::open_with_flags(d.dir().join("core.sqlite3"), flags).unwrap();
    c.execute_batch("BEGIN").unwrap();
    let _: i64 = c
        .query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
        .unwrap();
    c
}
fn wal(d: &Dom) -> WalSample {
    d.store.checkpoint().unwrap()
}
fn put(d: &Dom, key: &str) {
    d.p().append(key, "wal pressure body", None).unwrap();
}

/// Baseline at t=0, then sustained writes behind a held reader: Limited at t=100.
fn stalled(row: &str) -> (Dom, rusqlite::Connection, WalMonitor, WalSample) {
    let d = Dom::new();
    put(&d, "w0");
    let r = reader(&d);
    put(&d, "w1");
    let s0 = wal(&d);
    let mut m = WalMonitor::default();
    assert_eq!(m.update(s0, 0, W), WalState::Normal, "{row}: baseline");
    put(&d, "w2");
    let s1 = wal(&d);
    assert!(
        s1.tx_head > s0.tx_head
            && s1.generation == s0.generation
            && s1.checkpointed == s0.checkpointed
            && s1.checkpointed < s1.pages,
        "{row}: a held reader stalls reclamation: {s0:?} -> {s1:?}"
    );
    assert_eq!(
        m.update(s1, 100, W),
        WalState::Limited,
        "{row}: writes without progress throttle"
    );
    (d, r, m, s1)
}

fn wal_rows(row: &str, variant: &str) {
    use WalState::*;
    match variant {
        "writes_stalled" | "busy_stalled" | "success_only" => {
            let (d, _r, mut m, s1) = stalled(row);
            put(&d, "w3");
            let s2 = wal(&d);
            assert_eq!(
                s2.checkpointed, s1.checkpointed,
                "{row}: no actual progress"
            );
            // busy is an observation input; the monitor must not treat it as progress.
            let s2 = WalSample {
                busy: s2.busy || variant == "busy_stalled",
                ..s2
            };
            assert_eq!(m.update(s2, 200, W), Limited, "{row}");
            if variant == "success_only" {
                let s3 = d.store.checkpoint_at(300, W).unwrap();
                assert_eq!(
                    s3.checkpointed, s2.checkpointed,
                    "{row}: another successful call, no reclamation"
                );
                assert_eq!(
                    m.update(s3, 300, W),
                    Limited,
                    "{row}: success alone is not progress"
                );
                let obs = d.store.wal_observation().unwrap();
                assert_eq!(
                    obs.backlog,
                    s3.pages - s3.checkpointed,
                    "{row}: observation backlog"
                );
                assert!(
                    obs.backlog > 0 && obs.busy_reason.is_some(),
                    "{row}: busy_reason reported while stalled"
                );
            }
        }
        "size_only" => {
            let d = Dom::new();
            put(&d, "w0");
            let _r = reader(&d);
            put(&d, "w1");
            let s0 = d.store.checkpoint_at(0, W).unwrap();
            put(&d, "w2");
            let s1 = d.store.checkpoint_at(100, W).unwrap();
            let wal_bytes = std::fs::metadata(d.dir().join("core.sqlite3-wal"))
                .unwrap()
                .len();
            assert!(wal_bytes > 0, "{row}: WAL file present");
            assert_eq!(
                d.store.wal_state(),
                Limited,
                "{row}: WAL size/Ok call alone is not progress"
            );
            let obs = d.store.wal_observation().unwrap();
            assert_eq!(
                obs.sample.generation, s0.generation,
                "{row}: same WAL generation"
            );
            assert_eq!(
                obs.backlog,
                s1.pages - s1.checkpointed,
                "{row}: uncheckpointed backlog"
            );
            assert!(
                obs.backlog > 0 && obs.advanced == Some(0),
                "{row}: zero advancement despite Ok checkpoint"
            );
            assert!(
                obs.busy_reason.is_some() && obs.state == Limited,
                "{row}: observation records stall"
            );
            assert_eq!(
                obs.oldest_local_reader_ms, None,
                "{row}: external reader is not misattributed as local"
            );
        }
        "reads_only" => {
            let d = Dom::new();
            put(&d, "w0");
            let _r = reader(&d);
            let s0 = wal(&d);
            let mut m = WalMonitor::default();
            assert_eq!(m.update(s0, 0, W), Normal, "{row}: baseline");
            let p = d.p();
            for _ in 0..3 {
                p.list(&Filter::default(), PAGE, None).unwrap();
            }
            let s1 = wal(&d);
            assert_eq!(s1.tx_head, s0.tx_head, "{row}: no write load");
            assert_eq!(
                m.update(s1, 100, W),
                Normal,
                "{row}: reads alone never throttle"
            );
        }
        "advancing" | "busy_advancing" => {
            let (d, r1, mut m, s1) = stalled(row);
            let r2 = reader(&d);
            drop(r1);
            put(&d, "w3");
            let s2 = wal(&d);
            assert!(
                s2.checkpointed > s1.checkpointed
                    && s2.tx_head > s1.tx_head
                    && s2.generation == s1.generation,
                "{row}: writes continue while the checkpoint advances: {s1:?} -> {s2:?}"
            );
            let s2 = WalSample {
                busy: s2.busy || variant == "busy_advancing",
                ..s2
            };
            assert_eq!(
                m.update(s2, 200, W),
                Normal,
                "{row}: same-generation progress restores capacity"
            );
            drop(r2);
        }
        "single_short" => {
            let (d, r, mut m, s1) = stalled(row);
            drop(r);
            let s2 = wal(&d);
            assert_eq!(
                (s2.checkpointed, s2.generation, s2.tx_head),
                (s2.pages, s1.generation, s1.tx_head),
                "{row}: releasing the only reader lets the checkpoint finish"
            );
            assert!(
                s2.checkpointed > s1.checkpointed,
                "{row}: actual checkpoint delta"
            );
            assert_eq!(m.update(s2, 200, W), Normal, "{row}");
        }
        "overlap_short" => {
            let d = Dom::new();
            put(&d, "w0");
            let (r1, r2) = (reader(&d), reader(&d));
            put(&d, "w1");
            let s0 = wal(&d);
            let mut m = WalMonitor::default();
            assert_eq!(m.update(s0, 0, W), Normal, "{row}: baseline");
            put(&d, "w2");
            drop(r1);
            let s1 = wal(&d);
            assert!(
                s1.checkpointed == s0.checkpointed && s1.checkpointed < s1.pages,
                "{row}: overlapping reader still pins: {s0:?} -> {s1:?}"
            );
            assert_eq!(m.update(s1, 100, W), Limited, "{row}");
            drop(r2);
            let s2 = wal(&d);
            assert_eq!(s2.checkpointed, s2.pages, "{row}: last reader released");
            assert_eq!(m.update(s2, 200, W), Normal, "{row}");
        }
        "long_consumer" => {
            let d = Dom::new();
            let rs = d.texts("m", 21);
            let p = d.p();
            let page = p.list(&Filter::default(), PAGE, None).unwrap();
            let (_, body) = p.read_cursor(&rs[0].source_id, 0, 4, None).unwrap();
            put(&d, "w1");
            put(&d, "w2");
            let s = wal(&d);
            assert_eq!(
                s.checkpointed, s.pages,
                "{row}: a paused consumer holds no read transaction"
            );
            let rest = p
                .list(&Filter::default(), PAGE, page.next.as_deref())
                .unwrap();
            assert_eq!(
                keys(&rest.members),
                ids(&rs[20..]),
                "{row}: list continuation still bound"
            );
            let (tail, _) = p
                .read_cursor(&rs[0].source_id, 4, 4, body.as_deref())
                .unwrap();
            assert_eq!(
                tail.bytes,
                &body_of(0)[4..8],
                "{row}: body continuation still bound"
            );
        }
        "generation_change" => {
            let (d, r, mut m, s1) = stalled(row);
            drop(r);
            let full = wal(&d);
            assert_eq!(
                full.checkpointed, full.pages,
                "{row}: checkpoint completes, withheld from the monitor"
            );
            // Hold a reader before writing w3 so s2 retains uncheckpointed pages in the new generation.
            let _r2 = reader(&d);
            put(&d, "w3");
            let s2 = wal(&d);
            assert_ne!(
                s2.generation, s1.generation,
                "{row}: WAL restarted with a new generation"
            );
            assert!(
                s2.checkpointed < s2.pages,
                "{row}: new generation baseline has uncheckpointed pages"
            );
            assert_eq!(
                m.update(s2, 200, W),
                Normal,
                "{row}: rebaseline, no cross-generation comparison"
            );
            put(&d, "w4");
            let s3 = wal(&d);
            assert_eq!(
                s3.generation, s2.generation,
                "{row}: same generation stalled behind _r2"
            );
            assert_eq!(
                m.update(s3, 300, W),
                Limited,
                "{row}: judged against the new baseline"
            );
        }
        _ => {
            // truncate: closing the last connection checkpoints and removes the WAL.
            let (d, r, mut m, s1) = stalled(row);
            drop(r);
            let d = d.reopen();
            let s2 = wal(&d);
            assert!(
                s2.pages < s1.pages,
                "{row}: WAL truncated across reopen: {s1:?} -> {s2:?}"
            );
            assert_eq!(
                m.update(s2, 200, W),
                Normal,
                "{row}: rebaseline after truncation"
            );
        }
    }
}

fn body_of(i: usize) -> Vec<u8> {
    body("m", i).into_bytes()
}

/// Throttled since t=100 with window W. Deadline at 100 + W.
fn window(row: &str, variant: &str) {
    use WalState::*;
    match variant {
        "observer" => {
            let d = Dom::new();
            put(&d, "w0");
            let dir = d.dir();
            let (hit_tx, hit_rx) = mpsc::channel();
            let (rel_tx, rel_rx) = mpsc::channel();
            let th = std::thread::spawn(move || {
                let _clear = ClearObserve;
                crate::probe::observe(move |stage| {
                    if stage == "snapshot_read" {
                        hit_tx.send(()).expect("notify snapshot_read hit");
                        assert_eq!(
                            rel_rx.recv_timeout(Duration::from_secs(5)),
                            Ok(()),
                            "held reader must remain parked until explicit release"
                        );
                    }
                });
                let _ = Store::snapshot(&dir).unwrap();
            });
            hit_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("snapshot_read hit");
            put(&d, "w1");
            let s0 = d.store.checkpoint_at(0, W).unwrap();
            put(&d, "w2");
            let s1 = d.store.checkpoint_at(100, W).unwrap();
            let obs = d.store.wal_observation().unwrap();
            assert_eq!(obs.state, Limited, "{row}: live Limited state");
            assert_eq!(
                obs.sample.generation, s0.generation,
                "{row}: same generation"
            );
            assert_eq!(
                obs.backlog,
                s1.pages - s1.checkpointed,
                "{row}: backlog reported"
            );
            assert!(
                obs.backlog > 0 && obs.advanced == Some(0),
                "{row}: zero advancement"
            );
            assert!(obs.busy_reason.is_some(), "{row}: busy_reason reported");
            assert!(
                obs.oldest_local_reader_ms.is_some(),
                "{row}: in-process reader age reported"
            );
            rel_tx.send(()).expect("release held reader");
            th.join().unwrap();
            let s2 = d.store.checkpoint_at(200, W).unwrap();
            assert_eq!(
                s2.checkpointed, s2.pages,
                "{row}: WAL drained after reader release"
            );
            let obs2 = d.store.wal_observation().unwrap();
            assert_eq!(
                (obs2.state, obs2.backlog, obs2.oldest_local_reader_ms),
                (Normal, 0, None),
                "{row}: recovered observation"
            );
            return;
        }
        "list" => {
            let d = Dom::new();
            let t = text_t();
            let doc = d.p().append("doc", &t, None).unwrap().source_id;
            let m = d.p().freeze(&Filter::default(), 64, AMPLE).unwrap();
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            d.store
                .trace()
                .configure(Some(Isolation {
                    storage: true,
                    credentials: true,
                    session: true,
                    target: true,
                    until_ms: now_ms + 60_000,
                    revision: 1,
                }))
                .unwrap();
            let principal = d.p().binding().unwrap().principal;
            let grant = d
                .store
                .trace()
                .grant(&principal, "s1", "main", Capability::Observe)
                .unwrap();
            assert!(
                d.store.evidence(&grant, "", None, PAGE).is_ok(),
                "{row}: authorized Store::evidence succeeds in Normal"
            );
            let r = reader(&d);
            put(&d, "w1");
            d.store.checkpoint_at(0, W).unwrap();
            put(&d, "w2");
            d.store.checkpoint_at(100, W).unwrap();
            assert_eq!(d.store.wal_state(), Limited, "{row}: live Limited");
            assert_eq!(
                d.store.admit_list(),
                Err(Error::Busy),
                "{row}: admit_list rejects under Limited"
            );
            assert_eq!(
                d.p().list(&Filter::default(), PAGE, None).err(),
                Some(Error::Busy),
                "{row}: list gated under Limited"
            );
            assert_eq!(
                d.p().evidence_list(&m, PAGE, None).err(),
                Some(Error::Busy),
                "{row}: evidence_list gated under Limited"
            );
            assert_eq!(
                d.store.evidence(&grant, "", None, PAGE).err(),
                Some(Error::Busy),
                "{row}: Store::evidence gated under Limited"
            );
            let page = d.p().read(&doc, 0, 256).unwrap();
            assert_eq!(
                page.bytes,
                &t.as_bytes()[..254],
                "{row}: existing short read unaffected by Limited"
            );
            drop(r);
            d.store.checkpoint_at(200, W).unwrap();
            assert_eq!(d.store.wal_state(), Normal, "{row}: recovered to Normal");
            assert_eq!(d.store.admit_list(), Ok(()), "{row}: admission restored");
            assert!(
                d.p().list(&Filter::default(), PAGE, None).is_ok()
                    && d.p().evidence_list(&m, PAGE, None).is_ok(),
                "{row}: list and evidence_list restored"
            );
            assert!(
                d.store.evidence(&grant, "", None, PAGE).is_ok(),
                "{row}: Store::evidence restored in Normal"
            );
            return;
        }
        "write_failure" => {
            let d = Dom::new();
            put(&d, "base");
            let r = reader(&d);
            put(&d, "w1");
            d.store.checkpoint_at(0, W).unwrap();
            put(&d, "w2");
            d.store.checkpoint_at(100, W).unwrap();
            assert_eq!(
                d.store.wal_state(),
                Limited,
                "{row}: entered Limited before write failure"
            );
            let before = d.sigma();
            let p = d.p();
            crate::probe::fail_next("db_write_failed");
            assert_eq!(
                p.append("fail-key", "will fail", None),
                Err(Error::Storage),
                "{row}: injected write failure under Limited"
            );
            assert_eq!(
                p.append("after-fail", "blocked", None),
                Err(Error::Stopped),
                "{row}: retired handle stops admitting"
            );
            assert_eq!(
                d.store.authenticate(&d.creds.p).err(),
                Some(Error::Stopped),
                "{row}: retired store stops admitting"
            );
            // Note: Store has no independent health-alert API beyond `wal_observation()` and `Error::Stopped`.
            let obs = d.store.wal_observation().unwrap();
            assert_eq!(
                obs.state, Limited,
                "{row}: WAL observation still records Limited stall"
            );
            drop(r);
            let d = d.reopen();
            assert_eq!(d.sigma(), before, "{row}: failed write did not commit");
            let p = d.p();
            assert_eq!(
                p.receipt("fail-key"),
                Ok(None),
                "{row}: original key proves absence"
            );
            let rec = p.append("fail-key", "recovered body", None).unwrap();
            assert_eq!(
                p.read(&rec.source_id, 0, 64).unwrap().bytes,
                b"recovered body",
                "{row}: recovered write readable"
            );
            let drained = d.store.checkpoint_at(200, W).unwrap();
            assert_eq!(
                drained.checkpointed, drained.pages,
                "{row}: WAL drains cleanly after reopen"
            );
            return;
        }
        _ => {}
    }
    let (d, r, mut m, _) = stalled(row);
    let since = 100;
    let more = |key: &str| {
        put(&d, key);
        let s = wal(&d);
        assert!(s.checkpointed < s.pages, "{row}: still stalled: {s:?}");
        s
    };
    match variant {
        "within_window" => {
            assert_eq!(
                m.update(more("w3"), since + W - 1, W),
                Limited,
                "{row}: no premature exhaustion"
            );
        }
        "deadline_still" => {
            assert_eq!(
                m.update(more("w3"), since + W - 1, W),
                Limited,
                "{row}: one tick before"
            );
            assert_eq!(
                m.update(more("w4"), since + W, W),
                Backoff,
                "{row}: stalled at expiry backs off"
            );
        }
        "deadline_progress" => {
            drop(r);
            let s = wal(&d);
            assert_eq!(s.checkpointed, s.pages, "{row}: actual progress");
            assert_eq!(
                m.update(s, since + W, W),
                Normal,
                "{row}: progress at expiry restores quota"
            );
        }
        _ => {
            // late_progress
            assert_eq!(m.update(more("w3"), since + W, W), Backoff, "{row}");
            assert_eq!(
                m.update(more("w4"), since + W + 1, W),
                Backoff,
                "{row}: no fresh progress"
            );
            drop(r);
            let s = wal(&d);
            assert_eq!(s.checkpointed, s.pages, "{row}: fresh progress");
            assert_eq!(
                m.update(s, since + 2 * W, W),
                Normal,
                "{row}: late recovery"
            );
        }
    }
}

// ------------------------------------------------------------ b37 evidence

rows!(evidence;
    t12_05_mutable_snapshot_b37_evidence_list_frozen_none_c_normal_wp04 = "frozen",
    t12_05_mutable_snapshot_b37_evidence_list_latest_changed_none_c_normal_wp04 = "latest_changed",
    t12_05_mutable_snapshot_b37_evidence_list_order_changed_none_c_normal_wp04 = "order_changed",
    t12_05_mutable_snapshot_b37_evidence_list_latest_deleted_none_c_normal_wp04 = "latest_deleted",
    t12_05_mutable_snapshot_b37_evidence_list_version_unavailable_none_c_normal_wp04 = "version_unavailable",
    t12_05_mutable_snapshot_b37_evidence_list_pin_exact_none_c_normal_wp04 = "pin_exact",
    t12_05_mutable_snapshot_b37_evidence_list_pin_excess_none_c_normal_wp04 = "pin_excess",
    t12_05_mutable_snapshot_b37_evidence_list_time_exceeded_none_c_normal_wp04 = "time_exceeded",
);

/// Five correlated evidence events among unrelated history, frozen and paged by 2.
fn evidence(row: &str, variant: &str) {
    let d = Dom::new();
    let ev_entry = |text: String| Entry {
        correlation: Some("ev".into()),
        ..Entry::main(text)
    };
    let ev: Vec<Receipt> = (0..5)
        .map(|i| d.events(&format!("ev{i}"), &[ev_entry(body("ev", i))]))
        .collect();
    d.texts("other", 1);
    let want = ids(&ev);
    let f = Filter {
        correlation: Some("ev".into()),
        ..Filter::default()
    };
    let p = d.p();
    let pinned = |cap: usize, t: Duration| d.quiet(row, || p.freeze(&f, cap, t));
    let fresh = |f: &Filter, cap: usize| {
        Src::Evidence(p.freeze(f, cap, AMPLE).unwrap())
            .all(row, &p, 2)
            .unwrap()
    };
    match variant {
        "frozen" | "pin_exact" => {
            let cap = if variant == "pin_exact" { 5 } else { 64 };
            let m = Src::Evidence(pinned(cap, AMPLE).unwrap());
            audit(row, &d.quiet(row, || m.all(row, &p, 2)).unwrap(), &want, 2);
        }
        "latest_changed" | "order_changed" => {
            let m = Src::Evidence(pinned(64, AMPLE).unwrap());
            let fix = d.events(
                "fix",
                &[Entry {
                    corrects: Some(ev[2].event_seq),
                    ..ev_entry("ev corrected".into())
                }],
            );
            let late = (variant == "order_changed")
                .then(|| d.events("late", &[ev_entry("ev late".into())]));
            let sizes: &[usize] = if late.is_some() { &[1, 2, 5] } else { &[2] };
            for &size in sizes {
                audit(
                    row,
                    &d.quiet(row, || m.all(row, &p, size)).unwrap(),
                    &want,
                    size,
                );
            }
            let now = flat(&fresh(&f, 64));
            let mut expect = [want.clone(), ids(std::slice::from_ref(&fix))].concat();
            expect.extend(late.iter().flat_map(|r| ids(std::slice::from_ref(r))));
            assert_eq!(
                keys(&now),
                expect,
                "{row}: only a fresh freeze sees later rows"
            );
            assert_eq!(
                now[5].corrects,
                Some(ev[2].event_seq),
                "{row}: correction references the old event"
            );
        }
        "latest_deleted" => {
            let m = Src::Evidence(pinned(64, AMPLE).unwrap());
            d.withdraw(&ev[1].source_id, "w-evidence");
            let r = d.quiet(row, || m.page(&p, 2, None));
            assert!(
                matches!(r, Err(Error::Denied | Error::ResyncRequired)),
                "{row}: deleted row substituted: {r:?}"
            );
            let kept: Vec<Key> = want
                .iter()
                .filter(|k| k.1 != ev[1].source_id)
                .cloned()
                .collect();
            audit(row, &fresh(&f, 64), &kept, 2);
        }
        "version_unavailable" => {
            let m = Src::Evidence(pinned(64, AMPLE).unwrap());
            let first = m.page(&p, 2, None).unwrap();
            let exp = p
                .limit_cursor(first.next.as_deref().unwrap(), Duration::ZERO)
                .unwrap();
            assert_eq!(
                d.quiet(row, || m.page(&p, 2, Some(&exp))).err(),
                Some(Error::ResyncRequired),
                "{row}: expired evidence cursor under original authority"
            );
            let cur = scope_of(&p, Stream::Main, first.members[0].session.clone(), 1);
            assert_eq!(
                d.quiet(row, || d.store.freeze_ordered(
                    &d.creds.p,
                    &cur,
                    &cur,
                    &[item_of(&ev[0], 2, None)],
                    64,
                    AMPLE
                ))
                .err(),
                Some(Error::ResyncRequired),
                "{row}: unverifiable member revision under original authority"
            );
            d.retire_grant_revision();
            assert_eq!(
                d.quiet(row, || m.page(&p, 2, None)).err(),
                Some(Error::ResyncRequired),
                "{row}: retired grant revision"
            );
            audit(row, &fresh(&f, 64), &want, 2);
        }
        "pin_excess" => {
            assert_eq!(
                pinned(4, AMPLE).err(),
                Some(Error::ResyncRequired),
                "{row}: five rows, capacity four"
            );
            let narrow = Filter {
                after_seq: Some(ev[0].event_seq),
                ..f.clone()
            };
            audit(row, &fresh(&narrow, 4), &want[1..], 2);
        }
        _ => {
            // time_exceeded
            assert_eq!(
                pinned(64, Duration::ZERO).err(),
                Some(Error::ResyncRequired),
                "{row}"
            );
            audit(
                row,
                &Src::Evidence(pinned(64, AMPLE).unwrap())
                    .all(row, &p, 2)
                    .unwrap(),
                &want,
                2,
            );
        }
    }
}

// ---------------------------------------------------- sys pages (21/20/22)

rows!(sys_pages;
    sys_pages_preserve_grant_b07_b20_log_list_none_c_normal_wp04 = "preserve",
    sys_pages_revoke_s_b07_b20_log_list_none_c_normal_wp04 = "revoke",
    sys_pages_withdraw_s_b07_b20_log_list_none_c_normal_wp04 = "withdraw",
    sys_pages_version_lost_b07_b20_log_list_none_c_normal_wp04 = "version_lost",
);

/// System combination for `pages`: fresh legal domain with distinct unrelated
/// source `u` (ordinal 1), 19 filler Main entries (ordinals 2–20), and target
/// source `s` (ordinal 21, sample T). Take page 1 (20 items), append item 22,
/// then independently apply preserve / revoke `s` / withdraw `s` / version_lost.
fn sys_pages(row: &str, variant: &str) {
    let d = Dom::new();
    let p = d.p();
    let q = d.q();
    let u_body = "unrelated source u distinct payload";
    let u = p.append("u", u_body, None).unwrap();
    let mut rs = vec![u.clone()];
    for i in 1..20 {
        rs.push(p.append(&format!("m-{i}"), &body("m", i), None).unwrap());
    }
    let s_body = text_t();
    let s_digest = sha(s_body.as_bytes());
    let s = p.append("s", &s_body, None).unwrap();
    rs.push(s.clone());
    assert_eq!(rs.len(), 21, "{row}: 21 initial items");
    assert_eq!(rs[0].source_id, u.source_id, "{row}: u is item 1");
    assert_eq!(rs[20].source_id, s.source_id, "{row}: s is item 21");

    let want_21 = ids(&rs);
    let all = Filter::default();
    let list = Src::List(all.clone());

    // Step 1: take page 1 (20 items) before appending item 22.
    let first = d.quiet(row, || list.page(&p, PAGE, None)).unwrap();
    assert_eq!(
        (
            first.start,
            first.end,
            first.total,
            first.done,
            first.next.is_some()
        ),
        (0, 20, 21, false, true),
        "{row}: first page covers 1–20 of 21"
    );
    assert_eq!(
        keys(&first.members),
        &want_21[..20],
        "{row}: first page omits s"
    );
    let cursor = first.next.clone().unwrap();

    // Step 2: append item 22.
    let late_body = "late item 22 distinct payload";
    let late = p.append("late-22", late_body, None).unwrap();
    let want_22 = [want_21.clone(), ids(std::slice::from_ref(&late))].concat();
    let kept_21: Vec<Key> = want_22
        .iter()
        .filter(|k| k.1 != s.source_id)
        .cloned()
        .collect();
    assert_eq!(kept_21.len(), 21, "{row}: 22 minus s leaves 21 items");

    let read_u = |label: &str| {
        let page = d
            .quiet(row, || p.read(&u.source_id, 0, u_body.len() + 16))
            .unwrap();
        assert!(
            page.done && page.bytes == u_body.as_bytes(),
            "{row}: {label}: unrelated source u readable"
        );
    };
    let check_s_hidden = |pages: &[ListPage]| {
        let ms = flat(pages);
        assert!(
            ms.iter().all(|m| {
                m.source != s.source_id
                    && m.event_seq != s.event_seq
                    && m.digest != s_digest
                    && !m.causes.contains(&s.event_seq)
            }),
            "{row}: hidden s identity or digest leaked in list"
        );
        assert!(
            pages.iter().all(|pg| pg.gaps.is_empty()),
            "{row}: hidden s counted in page.gaps"
        );
        assert_eq!(pages[0].total, 21, "{row}: total excludes hidden s");
        let rsnap = d.quiet(row, || p.restricted_snapshot(&all)).unwrap();
        assert_eq!(
            rsnap.members.len(),
            21,
            "{row}: restricted_snapshot excludes hidden s"
        );
        assert!(
            rsnap.members.iter().all(|rm| {
                is_hex64(&rm.transaction)
                    && is_hex64(&rm.event)
                    && is_hex64(&rm.source)
                    && !rm.source.contains(&s.source_id.0)
            }),
            "{row}: restricted_snapshot leaks no raw s id"
        );
        assert!(
            !rsnap.watermark.contains(&s.source_id.0),
            "{row}: restricted watermark leaks no raw s id"
        );
    };
    let check_fresh_write_read = |base_want: &[Key], key: &str, text: &str| {
        let added = p.append(key, text, None).unwrap();
        let got = d
            .quiet(row, || p.read(&added.source_id, 0, text.len() + 16))
            .unwrap();
        assert!(
            got.done && got.bytes == text.as_bytes(),
            "{row}: fresh write in d readable from normal entry"
        );
        let expect = [base_want.to_vec(), ids(std::slice::from_ref(&added))].concat();
        audit(
            row,
            &d.quiet(row, || list.all(row, &p, PAGE)).unwrap(),
            &expect,
            PAGE,
        );
    };

    match variant {
        "preserve" => {
            let old_pages = d.quiet(row, || list.resume(row, &p, first, PAGE)).unwrap();
            assert_eq!(
                keys(&old_pages[1].members),
                ids(std::slice::from_ref(&s)),
                "{row}: old continuation sees only item 21 (s)"
            );
            audit(row, &old_pages, &want_21, PAGE);
            audit(
                row,
                &d.quiet(row, || list.all(row, &p, PAGE)).unwrap(),
                &want_22,
                PAGE,
            );
            read_u("preserve");
            let sp = d
                .quiet(row, || p.read(&s.source_id, 0, s_body.len() + 16))
                .unwrap();
            assert!(
                sp.done && sp.bytes == s_body.as_bytes(),
                "{row}: s readable under preserved grant"
            );
            assert_eq!(
                d.quiet(row, || q.read(&s.source_id, 0, 64)).err(),
                Some(Error::Denied),
                "{row}: q denied reading s"
            );
            assert_eq!(
                d.quiet(row, || q.list(&all, PAGE, None)).err(),
                Some(Error::Denied),
                "{row}: q denied listing"
            );
            check_fresh_write_read(&want_22, "sys-pages-after-preserve", "after preserve body");
        }
        "revoke" => {
            d.g().set_read(&s.source_id, false).unwrap();
            assert_eq!(
                d.quiet(row, || list.page(&p, PAGE, Some(&cursor))).err(),
                Some(Error::Denied),
                "{row}: revoked s denies old continuation"
            );
            assert_eq!(
                d.quiet(row, || p.read(&s.source_id, 0, 64)).err(),
                Some(Error::Denied),
                "{row}: revoked s denies direct read"
            );
            let fresh = d.quiet(row, || list.all(row, &p, PAGE)).unwrap();
            audit(row, &fresh, &kept_21, PAGE);
            check_s_hidden(&fresh);
            read_u("during revoke");

            // Restore read access to s: old cursor stays invalid under retired grant revision.
            d.g().set_read(&s.source_id, true).unwrap();
            assert_eq!(
                d.quiet(row, || list.page(&p, PAGE, Some(&cursor))).err(),
                Some(Error::ResyncRequired),
                "{row}: old cursor requires resync after grant round-trip"
            );
            audit(
                row,
                &d.quiet(row, || list.all(row, &p, PAGE)).unwrap(),
                &want_22,
                PAGE,
            );
            let sp = d
                .quiet(row, || p.read(&s.source_id, 0, s_body.len() + 16))
                .unwrap();
            assert!(
                sp.done && sp.bytes == s_body.as_bytes(),
                "{row}: s readable after grant restored"
            );
            check_fresh_write_read(&want_22, "sys-pages-after-revoke", "after revoke body");
        }
        "withdraw" => {
            d.withdraw(&s.source_id, "w-sys-pages-s");
            let r = d.quiet(row, || list.page(&p, PAGE, Some(&cursor)));
            assert!(
                matches!(r, Err(Error::Denied | Error::ResyncRequired)),
                "{row}: withdrawn s rejects old continuation: {r:?}"
            );
            assert_eq!(
                d.quiet(row, || p.read(&s.source_id, 0, 64)).err(),
                Some(Error::Denied),
                "{row}: withdrawn s denies direct read"
            );
            let fresh = d.quiet(row, || list.all(row, &p, PAGE)).unwrap();
            audit(row, &fresh, &kept_21, PAGE);
            check_s_hidden(&fresh);
            read_u("during withdraw");
            check_fresh_write_read(&kept_21, "sys-pages-after-withdraw", "after withdraw body");
        }
        "version_lost" => {
            let exp = p.limit_cursor(&cursor, Duration::ZERO).unwrap();
            assert_eq!(
                d.quiet(row, || list.page(&p, PAGE, Some(&exp))).err(),
                Some(Error::ResyncRequired),
                "{row}: expired cursor under original authority requires resync"
            );
            d.retire_grant_revision();
            assert_eq!(
                d.quiet(row, || list.page(&p, PAGE, Some(&cursor))).err(),
                Some(Error::ResyncRequired),
                "{row}: retired grant revision requires resync"
            );
            read_u("during version_lost");
            audit(
                row,
                &d.quiet(row, || list.all(row, &p, PAGE)).unwrap(),
                &want_22,
                PAGE,
            );
            let sp = d
                .quiet(row, || p.read(&s.source_id, 0, s_body.len() + 16))
                .unwrap();
            assert!(
                sp.done && sp.bytes == s_body.as_bytes(),
                "{row}: s still readable under current authority"
            );
            check_fresh_write_read(
                &want_22,
                "sys-pages-after-version-lost",
                "after version lost body",
            );
        }
        other => panic!("{row}: unmapped variant {other}"),
    }
}

// ----------------------------------------- edgePages WP04 coverage follow-up

rows!(edge_pages_envelope_and_view;
    edge_pages_b07_short_long_tag_none_c_normal_wp04 = "tag_len",
    edge_pages_b07_check_grant_change_none_c_normal_wp04 = "grant_race",
    edge_pages_b07_check_visibility_change_none_c_normal_wp04 = "visibility_race",
    edge_pages_b18_read_manifest_outside_none_c_normal_wp04 = "read_manifest_outside",
    edge_pages_b18_freeze_ordered_binding_none_c_normal_wp04 = "bad_binding",
    edge_pages_b18_freeze_ordered_empty_session_none_c_normal_wp04 = "empty_session",
    edge_pages_b18_freeze_ordered_dup_event_none_c_normal_wp04 = "dup_event",
    edge_pages_b18_freeze_ordered_wrong_stream_none_c_normal_wp04 = "wrong_stream",
    edge_pages_b18_verify_manifest_mixed_cursor_none_c_normal_wp04 = "mixed_cursor",
    edge_pages_b18_verify_manifest_proof_mismatch_none_c_normal_wp04 = "proof_mismatch",
);

fn edge_pages_envelope_and_view(row: &str, variant: &str) {
    let d = Dom::new();
    let all = Filter::default();
    match variant {
        "tag_len" => {
            let _ = d.texts("m", 21);
            let p = d.p();
            let first = p.list(&all, PAGE, None).unwrap();
            let cursor = first.next.unwrap();
            let mut short_c = cursor.clone();
            short_c.pop();
            let long_c = format!("{cursor}0");
            assert_eq!(
                d.quiet(row, || p.list(&all, PAGE, Some(&short_c))).err(),
                Some(Error::ResyncRequired),
                "{row}: truncated HMAC tag rejected"
            );
            assert_eq!(
                d.quiet(row, || p.list(&all, PAGE, Some(&long_c))).err(),
                Some(Error::ResyncRequired),
                "{row}: extended HMAC tag rejected"
            );
            let w0 = p.snapshot(&all).unwrap().watermark;
            let mut short_w = w0.clone();
            short_w.pop();
            assert_eq!(
                d.quiet(row, || p.sync(&all, &short_w, BIG)).err(),
                Some(Error::ResyncRequired),
                "{row}: truncated sync watermark tag rejected"
            );
            assert!(
                d.quiet(row, || p.list(&all, PAGE, Some(&cursor))).is_ok(),
                "{row}: intact cursor control succeeds"
            );
        }
        "grant_race" | "visibility_race" => {
            let rs = d.texts("m", 2);
            let victim = rs[0].source_id.clone();
            let Dom {
                tmp: _tmp,
                store,
                creds,
            } = d;
            let store = Rc::new(store);
            let p = store.authenticate(&creds.p).unwrap();
            let fired = Rc::new(Cell::new(false));
            let fired_cb = Rc::clone(&fired);
            let store_cb = Rc::clone(&store);
            let g_tok = creds.g.clone();
            let is_grant = variant == "grant_race";
            let _clear = ClearObserve;
            crate::probe::observe(move |stage| {
                if stage == "before_list_release" && !fired_cb.replace(true) {
                    let g = store_cb.authenticate(&g_tok).unwrap();
                    if is_grant {
                        g.set_stream(&task("unrelated", None), true).unwrap();
                    } else {
                        let wtok = g.issue_withdrawer().unwrap();
                        g.set_withdraw(&wtok, &victim, true).unwrap();
                        let w = store_cb.authenticate(&wtok).unwrap();
                        w.withdraw("w-edge-race", &victim, 1, "edge race").unwrap();
                    }
                }
            });
            let r = p.list(&all, PAGE, None);
            drop(_clear);
            assert!(fired.get(), "{row}: before_list_release observer fired");
            assert_eq!(
                r.err(),
                Some(Error::Denied),
                "{row}: concurrent {variant} denies release"
            );
            // Subsequent clean list succeeds under the new state.
            let after = p.list(&all, PAGE, None).unwrap();
            let expect_len = if is_grant { 2 } else { 1 };
            assert_eq!(
                after.members.len(),
                expect_len,
                "{row}: subsequent list reflects committed state"
            );
        }
        "read_manifest_outside" => {
            let rs = d.texts("m", 2);
            let p = d.p();
            let only_a = Filter {
                source: Some(rs[0].source_id.clone()),
                ..Filter::default()
            };
            let m = p.freeze(&only_a, 10, AMPLE).unwrap();
            assert_eq!(
                d.quiet(row, || p.read_manifest(&m, &rs[1].source_id, 0, 64, None))
                    .err(),
                Some(Error::Denied),
                "{row}: authorized source outside manifest denied"
            );
            let (page, _) = d
                .quiet(row, || p.read_manifest(&m, &rs[0].source_id, 0, 64, None))
                .unwrap();
            assert!(
                page.done && page.bytes == body("m", 0).as_bytes(),
                "{row}: member source inside manifest readable"
            );
        }
        "bad_binding" | "empty_session" | "dup_event" | "wrong_stream" => {
            let rs = d.texts("m", 2);
            let p = d.p();
            let session = p.list(&all, 1, None).unwrap().members[0].session.clone();
            let cur = scope_of(&p, Stream::Main, session, 1);
            let ok_items = vec![item_of(&rs[0], 1, None)];
            let err = match variant {
                "bad_binding" => {
                    let e = Dom::new();
                    let foreign_binding = e.p().binding().unwrap();
                    let bad_scope = ManifestScope {
                        binding: foreign_binding,
                        ..cur.clone()
                    };
                    d.quiet(row, || {
                        d.store.freeze_ordered(
                            &d.creds.p, &bad_scope, &bad_scope, &ok_items, 10, AMPLE,
                        )
                    })
                }
                "empty_session" => {
                    let bad_scope = ManifestScope {
                        session: String::new(),
                        ..cur.clone()
                    };
                    d.quiet(row, || {
                        d.store.freeze_ordered(
                            &d.creds.p, &bad_scope, &bad_scope, &ok_items, 10, AMPLE,
                        )
                    })
                }
                "dup_event" => {
                    let dup_items = vec![item_of(&rs[0], 1, None), item_of(&rs[0], 1, None)];
                    d.quiet(row, || {
                        d.store
                            .freeze_ordered(&d.creds.p, &cur, &cur, &dup_items, 10, AMPLE)
                    })
                }
                _ => {
                    d.grant(&task("t-edge", None), true);
                    let task_scope = scope_of(&p, task("t-edge", None), cur.session.clone(), 1);
                    d.quiet(row, || {
                        d.store.freeze_ordered(
                            &d.creds.p,
                            &task_scope,
                            &task_scope,
                            &ok_items,
                            10,
                            AMPLE,
                        )
                    })
                }
            };
            assert_eq!(err.err(), Some(Error::ResyncRequired), "{row}: rejected");
            let ok_m = d
                .store
                .freeze_ordered(&d.creds.p, &cur, &cur, &ok_items, 10, AMPLE)
                .unwrap();
            let pages = Src::Manifest(ok_m.clone()).all(row, &p, PAGE).unwrap();
            assert_eq!(
                p.verify_manifest_pages(&ok_m, &pages),
                Ok(()),
                "{row}: valid control succeeds"
            );
        }
        "mixed_cursor" => {
            let _ = d.texts("m", 3);
            let p = d.p();
            let m = p.freeze(&all, 10, AMPLE).unwrap();
            let mp0 = p.manifest_list(&m, 1, None).unwrap();
            let ep0 = p.evidence_list(&m, 1, None).unwrap();
            let ep1 = p.evidence_list(&m, 1, ep0.next.as_deref()).unwrap();
            let ep2 = p.evidence_list(&m, 1, ep1.next.as_deref()).unwrap();
            assert_eq!(
                d.quiet(row, || p.verify_manifest_pages(&m, &[mp0, ep1, ep2]))
                    .err(),
                Some(Error::ResyncRequired),
                "{row}: mixed manifest_page and evidence_page cursors rejected"
            );
            let good = Src::Manifest(m.clone()).all(row, &p, 1).unwrap();
            assert_eq!(
                d.quiet(row, || p.verify_manifest_pages(&m, &good)),
                Ok(()),
                "{row}: uniform cursor kind control succeeds"
            );
        }
        "proof_mismatch" => {
            let rs = d.texts("m", 2);
            let p = d.p();
            let m1 = p
                .freeze(
                    &Filter {
                        source: Some(rs[0].source_id.clone()),
                        ..Filter::default()
                    },
                    10,
                    AMPLE,
                )
                .unwrap();
            let m2 = p.freeze(&all, 10, AMPLE).unwrap();
            let pages1 = Src::Manifest(m1.clone()).all(row, &p, PAGE).unwrap();
            assert_eq!(
                d.quiet(row, || p.verify_manifest_pages(&m2, &pages1)).err(),
                Some(Error::ResyncRequired),
                "{row}: set_digest/total mismatch against manifest proof rejected"
            );
            let mut bad_upper = pages1.clone();
            bad_upper[0].upper += 1;
            assert_eq!(
                d.quiet(row, || p.verify_manifest_pages(&m1, &bad_upper))
                    .err(),
                Some(Error::ResyncRequired),
                "{row}: upper mismatch against manifest proof rejected"
            );
            assert_eq!(
                d.quiet(row, || p.verify_manifest_pages(&m1, &pages1)),
                Ok(()),
                "{row}: matching manifest proof control succeeds"
            );
        }
        other => panic!("{row}: unmapped variant {other}"),
    }
}

rows!(edge_pages_layout;
    edge_pages_b21_check_progress_reversed_none_c_normal_wp04 = "progress_reversed",
    edge_pages_b21_layout_end_mismatch_none_c_normal_wp04 = "end_mismatch",
    edge_pages_b21_layout_done_vs_len_none_c_normal_wp04 = "done_vs_len",
    edge_pages_b21_layout_empty_next_none_c_normal_wp04 = "empty_next",
    edge_pages_b21_layout_empty_nonzero_total_none_c_normal_wp04 = "empty_nonzero_total",
    edge_pages_b21_layout_upper_overflow_none_c_normal_wp04 = "upper_overflow",
    edge_pages_b21_layout_session_mismatch_none_c_normal_wp04 = "session_mismatch",
    edge_pages_b21_layout_event_seq_order_none_c_normal_wp04 = "event_seq_order",
    edge_pages_b21_layout_tx_seq_order_none_c_normal_wp04 = "tx_seq_order",
    edge_pages_b21_layout_dup_source_none_c_normal_wp04 = "dup_source",
    edge_pages_b21_layout_dup_event_manifest_none_c_normal_wp04 = "dup_event_manifest",
    edge_pages_b21_layout_first_set_digest_none_c_normal_wp04 = "first_set_digest",
);

fn edge_pages_layout(row: &str, variant: &str) {
    if variant == "progress_reversed" {
        assert_eq!(
            check_progress(5, 4, false, Some(5), false),
            Err(Error::NoProgress),
            "{row}"
        );
        assert_eq!(
            check_progress(5, 5, true, None, false),
            Ok(()),
            "{row}: done control"
        );
        return;
    }
    let d = Dom::new();
    let rs = d.texts("m", 2);
    let p = d.p();
    let all = Filter::default();
    let one_page = Src::List(all.clone()).all(row, &p, PAGE).unwrap();
    let two_pages = Src::List(all.clone()).all(row, &p, 1).unwrap();
    assert_eq!(
        verify_pages(&one_page),
        Ok(()),
        "{row}: baseline 1-page valid"
    );
    assert_eq!(
        verify_pages(&two_pages),
        Ok(()),
        "{row}: baseline 2-page valid"
    );
    let before = d.sigma();

    let resign_single = |pages: &mut [ListPage]| {
        pages[0].page_digest = digest_of(&pages[0].members);
        pages[0].set_digest = digest_of(&pages[0].members);
    };

    match variant {
        "end_mismatch" => {
            let mut bad = one_page.clone();
            bad[0].end += 1;
            assert_eq!(verify_pages(&bad), Err(Error::ResyncRequired), "{row}");
        }
        "done_vs_len" => {
            let mut bad = two_pages.clone();
            bad[0].total = 1;
            bad[0].done = true;
            bad[0].next = None;
            bad[1].total = 1;
            assert_eq!(verify_pages(&bad), Err(Error::ResyncRequired), "{row}");
        }
        "empty_next" => {
            let mut bad = two_pages.clone();
            bad[0].next = Some(String::new());
            assert_eq!(verify_pages(&bad), Err(Error::ResyncRequired), "{row}");
        }
        "empty_nonzero_total" => {
            let mut bad = two_pages.clone();
            bad[0].members.clear();
            bad[0].end = 0;
            bad[0].page_digest = digest_of(&[]);
            bad[0].next = Some("x".into());
            assert_eq!(verify_pages(&bad), Err(Error::ResyncRequired), "{row}");
        }
        "upper_overflow" => {
            let mut bad = one_page.clone();
            bad[0].upper = (i64::MAX as u64) + 1;
            assert_eq!(verify_pages(&bad), Err(Error::ResyncRequired), "{row}");
        }
        "session_mismatch" => {
            let e = Dom::new();
            e.texts("e", 1);
            let other_session = e.p().list(&all, 1, None).unwrap().members[0]
                .session
                .clone();
            let mut bad = one_page.clone();
            bad[0].members[1].session = other_session;
            resign_single(&mut bad);
            assert_eq!(verify_pages(&bad), Err(Error::ResyncRequired), "{row}");
        }
        "event_seq_order" => {
            let mut bad = one_page.clone();
            bad[0].members[1].event_seq = bad[0].members[0].event_seq;
            bad[0].members[1].tx_seq = bad[0].members[0].tx_seq;
            resign_single(&mut bad);
            assert_eq!(verify_pages(&bad), Err(Error::ResyncRequired), "{row}");
        }
        "tx_seq_order" => {
            let mut bad = one_page.clone();
            let max_tx = bad[0].members[1].tx_seq;
            let min_tx = bad[0].members[0].tx_seq;
            bad[0].members[0].event_seq = max_tx;
            bad[0].members[0].tx_seq = max_tx;
            bad[0].members[1].event_seq = max_tx + 1;
            bad[0].members[1].tx_seq = min_tx;
            bad[0].upper = max_tx + 1;
            resign_single(&mut bad);
            assert_eq!(verify_pages(&bad), Err(Error::ResyncRequired), "{row}");
        }
        "dup_source" => {
            let mut bad = one_page.clone();
            bad[0].members[1].source = bad[0].members[0].source.clone();
            resign_single(&mut bad);
            assert_eq!(verify_pages(&bad), Err(Error::ResyncRequired), "{row}");
        }
        "dup_event_manifest" => {
            let cur = scope_of(&p, Stream::Main, one_page[0].members[0].session.clone(), 1);
            let m = d
                .store
                .freeze_ordered(
                    &d.creds.p,
                    &cur,
                    &cur,
                    &[item_of(&rs[0], 1, None), item_of(&rs[1], 1, None)],
                    10,
                    AMPLE,
                )
                .unwrap();
            let mut bad = Src::Manifest(m.clone()).all(row, &p, PAGE).unwrap();
            bad[0].members[1].event_seq = bad[0].members[0].event_seq;
            bad[0].members[1].tx_seq = bad[0].members[0].tx_seq;
            resign_single(&mut bad);
            assert_eq!(
                p.verify_manifest_pages(&m, &bad),
                Err(Error::ResyncRequired),
                "{row}"
            );
        }
        "first_set_digest" => {
            let mut bad = one_page.clone();
            flip(&mut bad[0].set_digest);
            assert_eq!(verify_pages(&bad), Err(Error::ResyncRequired), "{row}");
        }
        other => panic!("{row}: unmapped variant {other}"),
    }
    assert_eq!(d.sigma(), before, "{row}: layout verification changed Σ");
}

rows!(edge_pages_member;
    edge_pages_b21_member_session_not_issued_none_c_normal_wp04 = "session_not_issued",
    edge_pages_b21_member_stream_blank_task_none_c_normal_wp04 = "stream_blank_task",
    edge_pages_b21_member_length_zero_none_c_normal_wp04 = "length_zero",
    edge_pages_b21_member_causes_zero_none_c_normal_wp04 = "causes_zero",
    edge_pages_b21_member_causes_current_none_c_normal_wp04 = "causes_current",
    edge_pages_b21_member_causes_duplicate_none_c_normal_wp04 = "causes_duplicate",
    edge_pages_b21_member_corrects_zero_none_c_normal_wp04 = "corrects_zero",
    edge_pages_b21_member_corrects_current_none_c_normal_wp04 = "corrects_current",
    edge_pages_b21_member_dependency_bad_revision_none_c_normal_wp04 = "dep_bad_revision",
    edge_pages_b21_member_dependency_empty_range_none_c_normal_wp04 = "dep_empty_range",
    edge_pages_b21_member_dependency_self_none_c_normal_wp04 = "dep_self",
    edge_pages_b21_member_dependency_bad_id_none_c_normal_wp04 = "dep_bad_id",
    edge_pages_b21_member_length_over_max_none_c_normal_wp04 = "length_over_max",
    edge_pages_b21_member_dependency_end_over_max_none_c_normal_wp04 = "dep_end_over_max",
    edge_pages_b21_member_projection_blank_group_none_c_normal_wp04 = "proj_blank_group",
    edge_pages_b21_member_projection_blank_reason_none_c_normal_wp04 = "proj_blank_reason",
    edge_pages_b21_member_dependency_noncanonical_v4_none_c_normal_wp04 = "dep_noncanonical",
    edge_pages_b21_member_dependency_non_v4_none_c_normal_wp04 = "dep_non_v4",
    edge_pages_b21_member_source_duplicate_none_c_normal_wp04 = "source_duplicate",
);

/// Independent replica of paging.rs `page_ranges`: gap/unavailable members
/// become explicit gaps, every other member covers `[0, length)` at rev 1.
fn ranges_of(ms: &[Member]) -> (Vec<Span>, Vec<SourceId>) {
    let (mut cov, mut gaps) = (Vec::new(), Vec::new());
    for m in ms {
        match m.projection.as_ref().map(|p| &p.state) {
            Some(ProjectionState::Gap | ProjectionState::Unavailable(_)) => {
                gaps.push(m.source.clone())
            }
            _ => cov.push(Span {
                source: m.source.clone(),
                rev: 1,
                start: 0,
                end: m.length,
            }),
        }
    }
    (cov, gaps)
}

/// Structural member checks (paging.rs `valid_member`, `verify_layout`). Each
/// malformed variant differs from an accepted control in exactly one field and
/// carries freshly recomputed page and set digests, so the rejection cannot be
/// stale-digest rejection.
fn edge_pages_member(row: &str, variant: &str) {
    let d = Dom::new();
    d.texts("mv", 3);
    let all = Filter::default();
    let p = d.p();
    let orig = Src::List(all.clone()).all(row, &p, PAGE).unwrap();
    assert_eq!(orig.len(), 1, "{row}");
    assert_eq!(orig[0].members.len(), 3, "{row}");
    // The product digest equals the independent encoding.
    assert_eq!(orig[0].page_digest, digest_of(&orig[0].members), "{row}");
    assert_eq!(orig[0].set_digest, digest_of(&orig[0].members), "{row}");
    assert_eq!(verify_pages(&orig), Ok(()), "{row}: real page valid");
    // The replica agrees with the product on the real page.
    assert_eq!(
        (orig[0].coverage.clone(), orig[0].gaps.clone()),
        ranges_of(&orig[0].members),
        "{row}: ranges replica"
    );
    let before = d.sigma();
    // Coverage and gaps first (they depend on length/projection), then digests,
    // so only the mutated member field can cause rejection.
    let reseal = |pages: &mut Vec<ListPage>| {
        (pages[0].coverage, pages[0].gaps) = ranges_of(&pages[0].members);
        pages[0].page_digest = digest_of(&pages[0].members);
        pages[0].set_digest = digest_of(&pages[0].members);
    };
    let (e0, e1) = (orig[0].members[0].event_seq, orig[0].members[1].event_seq);
    let src0 = orig[0].members[0].source.clone();
    let mut control = orig.clone();
    {
        let t = &mut control[0].members[2];
        assert!(e0 < e1 && e1 < t.event_seq, "{row}: event order");
        t.causes = vec![e0, e1];
        t.corrects = Some(e0);
        t.dependencies = vec![Span {
            source: src0.clone(),
            rev: 1,
            start: 0,
            end: 1,
        }];
    }
    reseal(&mut control);
    assert_eq!(verify_pages(&control), Ok(()), "{row}: control accepted");

    let mut bad = control.clone();
    {
        let ms = &mut bad[0].members;
        let cur = ms[2].event_seq;
        let t = &mut ms[2];
        match variant {
            "session_not_issued" => {
                let up = t.session.to_uppercase();
                assert_ne!(up, t.session, "{row}: mutation must change the id");
                // Same value on every member: only issuance fails, not continuity.
                for m in ms.iter_mut() {
                    m.session = up.clone();
                }
            }
            "stream_blank_task" => t.stream = task(" ", None),
            "length_zero" => t.length = 0,
            "causes_zero" => t.causes = vec![0, e1],
            "causes_current" => t.causes = vec![e0, cur],
            "causes_duplicate" => t.causes = vec![e0, e0],
            "corrects_zero" => t.corrects = Some(0),
            "corrects_current" => t.corrects = Some(cur),
            "dep_bad_revision" => t.dependencies[0].rev = 2,
            "dep_empty_range" => t.dependencies[0].end = t.dependencies[0].start,
            "dep_self" => t.dependencies[0].source = t.source.clone(),
            "dep_bad_id" => {
                let up = SourceId(src0.0.to_uppercase());
                assert_ne!(up, src0, "{row}: mutation must change the id");
                t.dependencies[0].source = up;
            }
            "length_over_max" => t.length = i64::MAX as usize + 1,
            "dep_end_over_max" => t.dependencies[0].end = i64::MAX as usize + 1,
            "proj_blank_group" => {
                t.projection = Some(Projection {
                    group: " ".into(),
                    state: ProjectionState::Present,
                })
            }
            "proj_blank_reason" => {
                t.projection = Some(Projection {
                    group: "g".into(),
                    state: ProjectionState::Forced(" ".into()),
                })
            }
            // Same UUID, valid v4, but the simple (unhyphenated) form.
            "dep_noncanonical" => {
                let simple: String = src0.0.chars().filter(|c| *c != '-').collect();
                assert_eq!(src0.0.as_bytes()[14], b'4', "{row}: control is v4");
                assert_eq!(simple.len(), 32, "{row}: simple form");
                t.dependencies[0].source = SourceId(simple);
            }
            // Canonical lowercase shape, version nibble 1 instead of 4.
            "dep_non_v4" => {
                let mut s = src0.0.clone().into_bytes();
                assert_eq!(s[14], b'4', "{row}: control is v4");
                s[14] = b'1';
                t.dependencies[0].source = SourceId(String::from_utf8(s).unwrap());
            }
            // Duplicate source across members; the dependency moves to another
            // member so dep_self cannot be the reason. Event seq stays unique.
            "source_duplicate" => {
                let (s0, s1) = (ms[0].source.clone(), ms[1].source.clone());
                let t = &mut ms[2];
                t.source = s0;
                t.dependencies[0].source = s1;
            }
            other => panic!("{row}: unmapped variant {other}"),
        }
    }
    reseal(&mut bad);
    assert_ne!(
        bad[0].members, control[0].members,
        "{row}: {variant} mutated"
    );
    assert_eq!(
        bad[0].page_digest,
        digest_of(&bad[0].members),
        "{row}: fresh page digest"
    );
    assert_eq!(
        bad[0].set_digest,
        digest_of(&flat(&bad)),
        "{row}: fresh set digest"
    );
    assert_eq!(
        (bad[0].coverage.clone(), bad[0].gaps.clone()),
        ranges_of(&bad[0].members),
        "{row}: fresh coverage and gaps"
    );
    // Only member 2 differs (session_not_issued deliberately touches all).
    if variant != "session_not_issued" {
        assert_eq!(
            bad[0].members[..2],
            control[0].members[..2],
            "{row}: scoped"
        );
    }
    assert_eq!(
        verify_pages(&bad),
        Err(Error::ResyncRequired),
        "{row}: {variant} must be rejected"
    );
    // The control still passes after the rejection: no hidden state.
    assert_eq!(
        verify_pages(&control),
        Ok(()),
        "{row}: control after reject"
    );
    assert_eq!(d.sigma(), before, "{row}: rejection changed Σ");
    drop(p);

    // Fresh recovery: a cold reopen re-lists the identical set.
    let d = d.reopen();
    let p = d.p();
    let again = Src::List(all.clone()).all(row, &p, PAGE).unwrap();
    assert_eq!(verify_pages(&again), Ok(()), "{row}: recovered");
    assert_eq!(
        keys(&flat(&again)),
        keys(&flat(&orig)),
        "{row}: same members"
    );
    assert_eq!(
        again[0].set_digest, orig[0].set_digest,
        "{row}: same set digest"
    );
    drop(p);
    // Unrelated progress continues.
    let r = d.texts("mv-after", 1);
    let p = d.p();
    let more = Src::List(all).all(row, &p, PAGE).unwrap();
    assert_eq!(verify_pages(&more), Ok(()), "{row}: progress verified");
    let got = keys(&flat(&more));
    assert_eq!(got.len(), 4, "{row}");
    assert_eq!(got[3], ids(&r)[0], "{row}: new event listed last");
    assert_eq!(
        &got[..3],
        &keys(&flat(&orig))[..],
        "{row}: prefix unchanged"
    );
}

rows!(edge_pages_sync_and_wal;
    edge_pages_b27_sync_visibility_changed_none_c_normal_wp04 = "sync_visibility",
    edge_pages_b27_apply_sync_scope_mismatch_none_c_normal_wp04 = "apply_scope",
    edge_pages_b27_apply_sync_grant_mismatch_none_c_normal_wp04 = "apply_grant",
    edge_pages_b27_apply_sync_visibility_mismatch_none_c_normal_wp04 = "apply_visibility",
    edge_pages_b27_apply_sync_prior_tampered_none_c_normal_wp04 = "apply_prior",
    edge_pages_b27_restricted_empty_watermark_none_c_normal_wp04 = "restricted_empty",
    edge_pages_b27_restricted_multi_event_tx_none_c_normal_wp04 = "restricted_multi_tx",
    edge_pages_b27_restricted_oversized_frame_none_c_normal_wp04 = "restricted_oversized",
    edge_pages_b28_wal_monitor_regressions_none_c_normal_wp04 = "wal_regressions",
);

fn edge_pages_sync_and_wal(row: &str, variant: &str) {
    if variant == "wal_regressions" {
        let mut m = WalMonitor::default();
        let base = WalSample {
            busy: false,
            pages: 10,
            checkpointed: 4,
            generation: 1,
            tx_head: 5,
        };
        assert_eq!(m.update(base, 0, W), WalState::Normal, "{row}: baseline");
        // Same tx_head, still uncheckpointed -> stays Normal (no write load).
        assert_eq!(
            m.update(base, 50, W),
            WalState::Normal,
            "{row}: unchanged tx_head stays Normal"
        );
        // Stalled write -> Limited.
        let stalled = WalSample { tx_head: 6, ..base };
        assert_eq!(
            m.update(stalled, 100, W),
            WalState::Limited,
            "{row}: write without progress"
        );
        // Regressed checkpointed -> rebaseline to Normal.
        let reg_ckpt = WalSample {
            checkpointed: 3,
            ..stalled
        };
        assert_eq!(
            m.update(reg_ckpt, 200, W),
            WalState::Normal,
            "{row}: checkpointed regression rebaselines"
        );
        // Regressed pages -> rebaseline to Normal.
        assert_eq!(
            m.update(
                WalSample {
                    tx_head: 7,
                    ..reg_ckpt
                },
                250,
                W
            ),
            WalState::Limited,
            "{row}: re-enter Limited"
        );
        let reg_pages = WalSample {
            pages: 8,
            tx_head: 7,
            ..reg_ckpt
        };
        assert_eq!(
            m.update(reg_pages, 300, W),
            WalState::Normal,
            "{row}: pages regression rebaselines"
        );
        // Regressed tx_head -> rebaseline to Normal.
        assert_eq!(
            m.update(
                WalSample {
                    tx_head: 8,
                    ..reg_pages
                },
                350,
                W
            ),
            WalState::Limited,
            "{row}: re-enter Limited"
        );
        let reg_tx = WalSample {
            tx_head: 6,
            ..reg_pages
        };
        assert_eq!(
            m.update(reg_tx, 400, W),
            WalState::Normal,
            "{row}: tx_head regression rebaselines"
        );
        return;
    }
    let d = Dom::new();
    let all = Filter::default();
    if variant == "restricted_empty" {
        let p = d.p();
        let rs0 = d.quiet(row, || p.restricted_snapshot(&all)).unwrap();
        assert!(
            rs0.members.is_empty() && is_hex64(&rs0.watermark),
            "{row}: empty restricted snapshot"
        );
        let rb0 = d
            .quiet(row, || p.restricted_sync(&all, &rs0.watermark, BIG))
            .unwrap();
        assert!(
            !rb0.invalidated && rb0.transactions.is_empty() && rb0.watermark == rs0.watermark,
            "{row}: initial empty watermark matches"
        );
        let _ = d.texts("n", 1);
        let rb1 = d
            .quiet(row, || p.restricted_sync(&all, &rs0.watermark, BIG))
            .unwrap();
        assert!(
            !rb1.invalidated && rb1.transactions.len() == 1,
            "{row}: advances from empty watermark"
        );
        return;
    }
    let base = d.texts("m", 2);
    let s0 = d.p().snapshot(&all).unwrap();
    let w0 = s0.watermark.clone();
    match variant {
        "sync_visibility" => {
            d.withdraw(&base[0].source_id, "w-edge-sync-vis");
            assert_eq!(
                d.quiet(row, || d.p().sync(&all, &w0, BIG)).err(),
                Some(Error::ResyncRequired),
                "{row}: visibility epoch change invalidates sync watermark"
            );
            let fresh = d.p().snapshot(&all).unwrap();
            assert_eq!(
                keys(&fresh.members),
                ids(&base[1..]),
                "{row}: fresh snapshot omits withdrawn source"
            );
        }
        "apply_scope" => {
            let main = Filter {
                stream: Some(Stream::Main),
                ..Filter::default()
            };
            let sm = d.p().snapshot(&main).unwrap();
            let _ = d.texts("n", 1);
            let bm = d.p().sync(&main, &sm.watermark, BIG).unwrap();
            let mut cache = Some(s0.clone());
            assert_eq!(
                d.quiet(row, || d.p().apply_sync(&all, &mut cache, &bm)),
                Err(Error::ResyncRequired),
                "{row}: scope mismatch rejected"
            );
            assert!(cache.is_none(), "{row}: cache cleared");
        }
        "apply_grant" => {
            let _ = d.texts("n", 1);
            let b = d.p().sync(&all, &w0, BIG).unwrap();
            d.retire_grant_revision();
            let mut cache = Some(s0.clone());
            assert_eq!(
                d.quiet(row, || d.p().apply_sync(&all, &mut cache, &b)),
                Err(Error::ResyncRequired),
                "{row}: grant revision mismatch rejected"
            );
            assert!(cache.is_none(), "{row}: cache cleared");
        }
        "apply_visibility" => {
            let _ = d.texts("n", 1);
            let b = d.p().sync(&all, &w0, BIG).unwrap();
            d.withdraw(&base[0].source_id, "w-edge-apply-vis");
            let mut cache = Some(s0.clone());
            assert_eq!(
                d.quiet(row, || d.p().apply_sync(&all, &mut cache, &b)),
                Err(Error::ResyncRequired),
                "{row}: visibility mismatch rejected"
            );
            assert!(cache.is_none(), "{row}: cache cleared");
        }
        "apply_prior" => {
            let _ = d.texts("n", 1);
            let b = d.p().sync(&all, &w0, BIG).unwrap();
            let mut tampered = s0.clone();
            tampered.members[0].digest = "0".repeat(64);
            let mut cache = Some(tampered);
            assert_eq!(
                d.quiet(row, || d.p().apply_sync(&all, &mut cache, &b)),
                Err(Error::ResyncRequired),
                "{row}: tampered cached member rejected despite valid watermark"
            );
            assert!(cache.is_none(), "{row}: cache cleared");
        }
        "restricted_multi_tx" => {
            let p = d.p();
            let rs0 = p.restricted_snapshot(&all).unwrap();
            let _ = d.events("pair", &[Entry::main("multi a"), Entry::main("multi b")]);
            let rb = d
                .quiet(row, || p.restricted_sync(&all, &rs0.watermark, BIG))
                .unwrap();
            assert!(
                !rb.invalidated && rb.transactions.len() == 1 && rb.transactions[0].len() == 2,
                "{row}: grouped two-event tx"
            );
            assert_eq!(
                rb.transactions[0][0].transaction, rb.transactions[0][1].transaction,
                "{row}: shared opaque tx marker"
            );
            assert_ne!(
                rb.transactions[0][0].event, rb.transactions[0][1].event,
                "{row}: distinct opaque event markers"
            );
        }
        "restricted_oversized" => {
            let p = d.p();
            let rs0 = p.restricted_snapshot(&all).unwrap();
            let _ = d.texts("n", 1);
            let rb = d
                .quiet(row, || p.restricted_sync(&all, &rs0.watermark, 1))
                .unwrap();
            assert!(
                rb.invalidated && rb.transactions.is_empty() && rb.watermark == rs0.watermark,
                "{row}: oversized restricted frame invalidated"
            );
        }
        other => panic!("{row}: unmapped variant {other}"),
    }
}
