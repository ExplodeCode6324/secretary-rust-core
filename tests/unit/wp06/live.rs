//! WP06 S1 · a51 L7 (cases §5.1 L7, plan "第一包 · a51"): the manual live trial
//! of the independent native loop, its evidence, and its offline rehearsal.
//!
//! Three registrations share one business function, `drive`, which runs the
//! real production path: `fixture::seed` (Store + append of a random original)
//! → `Queue::main_accept` → `Queue::main_claim` → `Runtime::advance` per step →
//! `Queue::turn`, `Calls::call_snapshot`, and the role port
//! `Runtime::new(q, token).role.originals(snapshot)` (the interpreter's own
//! per-slot rechecked read of the frozen wire and Saved stream) → cold reopen.
//! Nothing in this file writes a business table, builds a permit, performs
//! the tool read for the model, or retries a send.
//!
//! Identity rules follow `src/call/provider/step.rs`: the live P1 must yield
//! model `deepseek-v4.1-flash`, adapter_rev 2 and version
//! `DeepSeek V4.1 Flash 1214`; each Saved response must return exactly
//! `deepseek-v4.1-flash` or `deepseek-v4.1-flash-1214`. A turn whose model
//! answers without any read ends in `Yield::Wait("MissingRead")` and is
//! recorded as "autonomous log_read not triggered", never compensated.
//!
//! - `..._live_read_none_l_normal_wp06` (`#[ignore]`, manual): OpenCode
//!   `deepseek-v4.1-flash`, lane `l`. Refuses before any key read, domain or
//!   request unless every gate in `admit` holds.
//! - `..._rehearsal_read_none_c_normal_wp06` (default, offline): same `drive`,
//!   forced to `Endpoint::Loopback` and `fixture::KEY` against the shared
//!   `fixture::Peer`. The Peer scripts one `log_read` call and one answer, so
//!   this lane is controlled (`c`) and never counts as autonomous evidence.
//! - `..._live_gate_refused_c_normal_wp06` (default, offline): runs the live
//!   entry `live_entry` itself with a table of missing or invalid
//!   authorizations routed at a Peer, and proves zero arrivals and an untouched
//!   directory for each. A positive control through the same entry (with a
//!   test-created key file holding `fixture::KEY`) proves the gate can open,
//!   and a second call on the used directory proves the one-shot refusal.
//!
//! Live environment (values never printed or persisted outside private files):
//! - `SECRETARY_WP06_LIVE=a51-live-read`: the explicit manual switch.
//! - `SECRETARY_WP06_LIVE_DIR`: absolute, real (not a symlink), mode 0700 and
//!   EMPTY. A used directory, an existing domain or earlier evidence refuses.
//! - `SECRETARY_WP06_KEY_FILE`: absolute regular 0600 file outside the
//!   directory, one token plus an optional trailing newline. Read once, by
//!   `drive`, only after the one-shot sentinel exists.
//! - `SECRETARY_WP06_CANDIDATE` (optional): candidate SHA label for the record.
//!
//! Rehearsal: `SECRETARY_WP06_REHEARSAL_ROOT` (optional, absolute) keeps the
//! run directory under that root instead of a deleted temporary directory.
//!
//! Evidence (private, mode 0600, under `<dir>/evidence`): `summary.json`
//! (redacted verdict rows), `first_error.txt` (first error only),
//! `source.txt` (the random original), `catalog.bin` (live P1 original),
//! `identity.json`, `wire-<i>.json` and `original-<i>.sse` per step,
//! `snapshots.json`, `turn.json`, `turn-reopen.json`.
use super::fixture::{KEY, Peer, answer, limits, open, seed, tool};
use crate::SourceId;
use crate::call::provider;
use crate::call::{
    CallSlot, CallState, Calls, Endpoint, Layout, Limit, ModelLimits, Snapshot, now_ms,
};
use crate::runtime::{Runtime, Settings, TurnView, Yield};
use crate::tests::support::{write_durable, write_secret};
use crate::types::{digest, issued_id, random_id};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

const MODEL: &str = "deepseek-v4.1-flash";
/// The only returned identities accepted for a Saved step response.
const RETURNED: [&str; 2] = [MODEL, "deepseek-v4.1-flash-1214"];
/// Pinned catalog version for adapter revision two.
const VERSION: &str = "DeepSeek V4.1 Flash 1214";
const MAX_TOKENS: u64 = 2048;
const WAIT: Duration = Duration::from_secs(30);

const ENV_SWITCH: &str = "SECRETARY_WP06_LIVE";
const SWITCH: &str = "a51-live-read";
const ENV_DIR: &str = "SECRETARY_WP06_LIVE_DIR";
const ENV_KEY: &str = "SECRETARY_WP06_KEY_FILE";
const ENV_CANDIDATE: &str = "SECRETARY_WP06_CANDIDATE";
const ENV_R_ROOT: &str = "SECRETARY_WP06_REHEARSAL_ROOT";

const SENTINEL: &str = "wp06-a51.sentinel";
const KEY_ACCEPT: &str = "wp06-a51-accept";
const KEY_CLAIM: &str = "wp06-a51-claim";
/// Rehearsal only: the scripted call id. A live run uses the model's own ids.
const CALL_ID: &str = "call_wp06_a51_1";

/// Frozen user turn. It names neither the tool nor the reference, so a live
/// `log_read` call is the model's own choice. Recorded by digest with PROMPT_REV.
const PROMPT_REV: &str = "wp06-a51-l7-v1";
const USER_TEXT: &str = "The host attached one stored source to this request. \
What is the exact access code written in it? Quote it verbatim and say where you found it.";

/// Host-bound names (fields-store host assignment) that must never appear as
/// model-supplied parameters of an exposed tool.
const FORBIDDEN_FIELDS: [&str; 12] = [
    "author",
    "route",
    "command",
    "command_id",
    "principal",
    "session",
    "scope",
    "tool_key",
    "source_id",
    "correlation",
    "owner",
    "domain_id",
];

// ------------------------------------------------------------------ tests

#[test]
#[ignore = "manual live send: SECRETARY_WP06_LIVE=a51-live-read plus a fresh empty 0700 directory and a private 0600 key file outside it; never in CI"]
fn t02_05_tool_group_order_a51_advance_live_read_none_l_normal_wp06() {
    let env = |k: &str| std::env::var_os(k);
    match live_entry(&env, None) {
        Ok(disposition) => assert_eq!(
            disposition, "PASS",
            "a51 L7 live: {disposition}; see the private evidence summary.json and first_error.txt"
        ),
        Err(code) => {
            panic!("a51 L7 live refused ({code}); no key was read and no request was sent")
        }
    }
}

/// Offline, complete rehearsal of `drive` (the same function the live entry
/// runs). Loopback and `fixture::KEY` only; never reads a live variable.
#[test]
fn t02_05_tool_group_order_a51_advance_rehearsal_read_none_c_normal_wp06() {
    let (_temp, dir) = rehearsal_dir();
    let peer = Peer::new();
    claim_shot(&dir, "c", None);
    let run = Run {
        lane: "c",
        target: Target::Loopback(peer.port()),
        dir,
        key: None,
        label: None,
    };
    let disposition = drive(&run, Some(&peer));
    assert_eq!(
        disposition, "PASS",
        "a51 L7 rehearsal: {disposition}; see the evidence summary.json and first_error.txt"
    );
}

/// Reverse check of the live entry: every missing or invalid authorization is
/// refused before any key read, sentinel, domain or arrival. The Peer is the
/// target, so a gate that wrongly opened would be counted, not hidden.
#[test]
fn t02_05_tool_group_order_a51_advance_live_gate_refused_c_normal_wp06() {
    let peer = Peer::new();
    let tmp = tempfile::tempdir().expect("gate workspace");
    let base = tmp.path();
    let mkdir = |name: &str, mode: u32| {
        let p = base.join(name);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&p)
            .expect("gate dir");
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).expect("gate dir mode");
        p
    };
    let mkkey = |dir: &Path, mode: u32| {
        let p = dir.join("controlled.key");
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&p)
            .and_then(|mut f| f.write_all(format!("{KEY}\n").as_bytes()))
            .expect("controlled key file");
        fs::set_permissions(&p, fs::Permissions::from_mode(mode)).expect("key mode");
        p
    };
    let good = mkdir("good", 0o700);
    let keys = mkdir("keys", 0o700);
    let key = mkkey(&keys, 0o600);
    let loose_dir = mkdir("loose", 0o755);
    let used = mkdir("used", 0o700);
    write_secret(&used.join("domain.marker"), b"existing domain");
    let link_dir = base.join("link");
    std::os::unix::fs::symlink(&good, &link_dir).expect("dir symlink");
    let loose_keys = mkdir("loose-keys", 0o700);
    let loose_key = mkkey(&loose_keys, 0o644);
    let inside = mkdir("inside", 0o700);
    let inside_key = mkkey(&inside, 0o600);
    let link_key = keys.join("link.key");
    std::os::unix::fs::symlink(&key, &link_key).expect("key symlink");

    let os = |p: &Path| p.as_os_str().to_owned();
    let full = |dir: &Path, key: &Path| -> BTreeMap<&'static str, OsString> {
        BTreeMap::from([
            (ENV_SWITCH, OsString::from(SWITCH)),
            (ENV_DIR, os(dir)),
            (ENV_KEY, os(key)),
        ])
    };
    let without = |k: &str| {
        let mut m = full(&good, &key);
        m.remove(k);
        m
    };
    let with = |k: &'static str, v: OsString| {
        let mut m = full(&good, &key);
        m.insert(k, v);
        m
    };
    let variants: Vec<(&str, BTreeMap<&'static str, OsString>, &str)> = vec![
        ("none", BTreeMap::new(), "switch"),
        ("switch_missing", without(ENV_SWITCH), "switch"),
        (
            "switch_wrong",
            with(ENV_SWITCH, "a01-send-once".into()),
            "switch",
        ),
        ("dir_missing", without(ENV_DIR), "dir"),
        ("dir_empty_value", with(ENV_DIR, OsString::new()), "dir"),
        ("dir_relative", with(ENV_DIR, "relative/live".into()), "dir"),
        (
            "dir_parent_component",
            with(ENV_DIR, os(&good.join("..").join("good"))),
            "dir",
        ),
        ("dir_absent", with(ENV_DIR, os(&base.join("absent"))), "dir"),
        ("dir_symlink", with(ENV_DIR, os(&link_dir)), "dir"),
        ("dir_mode", full(&loose_dir, &key), "dir_mode"),
        ("key_missing", without(ENV_KEY), "key"),
        (
            "key_absent",
            with(ENV_KEY, os(&keys.join("absent.key"))),
            "key",
        ),
        ("key_symlink", with(ENV_KEY, os(&link_key)), "key"),
        ("key_directory", with(ENV_KEY, os(&keys)), "key"),
        ("key_mode", with(ENV_KEY, os(&loose_key)), "key_mode"),
        ("key_inside", full(&inside, &inside_key), "key_inside"),
        ("dir_used", full(&used, &key), "dir_used"),
    ];
    let watched = [&good, &loose_dir, &used, &inside];
    for (variant, env, want) in &variants {
        let before: Vec<Vec<String>> = watched.iter().map(|d| listing(d)).collect();
        let got = live_entry(&|k: &str| env.get(k).cloned(), Some(&peer));
        assert_eq!(got.err(), Some(*want), "{variant}: refusal code");
        let after: Vec<Vec<String>> = watched.iter().map(|d| listing(d)).collect();
        assert_eq!(
            before, after,
            "{variant}: a refused entry changed a directory"
        );
        assert!(
            peer.bodies().is_empty(),
            "{variant}: a refused entry reached the target"
        );
    }

    // Positive control through the same entry: the gate opens, the shot is
    // consumed and exactly the two scripted steps arrive.
    let env = full(&good, &key);
    let got = live_entry(&|k: &str| env.get(k).cloned(), Some(&peer));
    assert_eq!(got, Ok("PASS"), "positive control through live_entry");
    assert_eq!(peer.bodies().len(), 2, "positive control arrivals");
    assert!(
        listing(&good).iter().any(|n| n == SENTINEL),
        "positive control consumed the one-shot sentinel"
    );
    // One shot per directory: the used directory refuses with zero arrivals.
    let again = live_entry(&|k: &str| env.get(k).cloned(), Some(&peer));
    assert_eq!(
        again.err(),
        Some("dir_used"),
        "second shot on a used directory"
    );
    assert_eq!(peer.bodies().len(), 2, "second shot reached the target");
}

// ------------------------------------------------------------- live entry

type Env<'a> = &'a dyn Fn(&str) -> Option<OsString>;

struct Admitted {
    dir: PathBuf,
    key: PathBuf,
    label: Option<String>,
}

/// Side-effect free: never reads the key content, never creates anything.
/// Checks run in a fixed order so each refusal reports one stable code.
fn admit(env: Env<'_>) -> Result<Admitted, &'static str> {
    if env(ENV_SWITCH).as_deref() != Some(OsStr::new(SWITCH)) {
        return Err("switch");
    }
    let path = |k: &str| {
        env(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && !p.components().any(|c| c == Component::ParentDir))
    };
    let dir = path(ENV_DIR).ok_or("dir")?;
    let dm = fs::symlink_metadata(&dir).map_err(|_| "dir")?;
    if !dm.is_dir() {
        return Err("dir");
    }
    if dm.permissions().mode() & 0o077 != 0 {
        return Err("dir_mode");
    }
    let key = path(ENV_KEY).ok_or("key")?;
    let km = fs::symlink_metadata(&key).map_err(|_| "key")?;
    if !km.is_file() {
        return Err("key");
    }
    if km.permissions().mode() & 0o777 != 0o600 {
        return Err("key_mode");
    }
    let real_dir = fs::canonicalize(&dir).map_err(|_| "dir")?;
    let real_key = fs::canonicalize(&key).map_err(|_| "key")?;
    if real_key.starts_with(&real_dir) {
        return Err("key_inside");
    }
    if fs::read_dir(&dir).map_err(|_| "dir")?.next().is_some() {
        return Err("dir_used");
    }
    Ok(Admitted {
        dir,
        key,
        label: env(ENV_CANDIDATE).and_then(|v| v.into_string().ok()),
    })
}

/// The manual entry. `peer` is `None` for the real trial; the gate test routes
/// the very same entry at a loopback Peer (lane `c`).
fn live_entry(env: Env<'_>, peer: Option<&Peer>) -> Result<&'static str, &'static str> {
    let gate = admit(env)?;
    let lane = if peer.is_some() { "c" } else { "l" };
    claim_shot(&gate.dir, lane, gate.label.as_deref());
    let run = Run {
        lane,
        target: peer.map_or(Target::OpenCode, |p| Target::Loopback(p.port())),
        dir: gate.dir,
        key: Some(gate.key),
        label: gate.label,
    };
    Ok(drive(&run, peer))
}

/// The single shot is consumed before any key read, domain or request.
fn claim_shot(dir: &Path, lane: &str, label: Option<&str>) {
    let sentinel = json!({
        "case": "a51-L7", "lane": lane, "prompt_rev": PROMPT_REV, "token": random_id(),
        "created_ms": now_ms().expect("clock"), "pid": std::process::id(), "candidate": label,
    });
    write_durable(
        &dir.join(SENTINEL),
        &serde_json::to_vec(&sentinel).expect("sentinel"),
    );
}

#[derive(Clone, Copy)]
enum Target {
    OpenCode,
    Loopback(u16),
}

struct Run {
    lane: &'static str,
    target: Target,
    dir: PathBuf,
    /// `None` only for the direct rehearsal, which uses `fixture::KEY`.
    key: Option<PathBuf>,
    label: Option<String>,
}

impl Run {
    fn endpoint(&self) -> Endpoint {
        match self.target {
            Target::OpenCode => Endpoint::OpenCode,
            Target::Loopback(port) => Endpoint::Loopback(port),
        }
    }

    fn credential(&self) -> String {
        match (&self.key, self.target) {
            (Some(path), _) => read_key(path),
            (None, Target::Loopback(_)) => KEY.to_owned(),
            (None, Target::OpenCode) => panic!("live run without a key file; no request was sent"),
        }
    }
}

fn read_key(path: &Path) -> String {
    let raw = fs::read_to_string(path).unwrap_or_else(|_| panic!("{ENV_KEY} unreadable"));
    let key = raw.trim_end_matches(['\r', '\n']).to_owned();
    assert!(
        !key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic()),
        "{ENV_KEY} content rejected; no request was sent"
    );
    key
}

fn rehearsal_dir() -> (Option<tempfile::TempDir>, PathBuf) {
    match std::env::var_os(ENV_R_ROOT).filter(|v| !v.is_empty()) {
        Some(root) => {
            let root = PathBuf::from(root);
            assert!(root.is_absolute(), "{ENV_R_ROOT} must be absolute");
            let dir = root.join(format!("wp06-a51-rehearsal-{}", random_id()));
            fs::DirBuilder::new()
                .mode(0o700)
                .create(&dir)
                .expect("create rehearsal directory");
            (None, dir)
        }
        None => {
            let temp = tempfile::tempdir().expect("rehearsal directory");
            let dir = temp.path().to_path_buf();
            (Some(temp), dir)
        }
    }
}

// --------------------------------------------------------------- evidence

fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut f| f.write_all(bytes))
}

fn ensure(ok: bool, why: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(why()) }
}

fn first_false(checks: &[(bool, &str)]) -> Result<(), String> {
    match checks.iter().find(|(ok, _)| !ok) {
        Some((_, what)) => Err(format!("{what} not satisfied")),
        None => Ok(()),
    }
}

/// Redacted verdict rows. The original, the code, keys and private paths
/// never enter a row; messages carry counts, labels and digests only.
struct Ledger {
    dir: PathBuf,
    lane: &'static str,
    rows: RefCell<Vec<Value>>,
    failed: Cell<bool>,
    blocked: Cell<bool>,
}

impl Ledger {
    fn new(dir: PathBuf, lane: &'static str) -> Ledger {
        Ledger {
            dir,
            lane,
            rows: RefCell::default(),
            failed: Cell::new(false),
            blocked: Cell::new(false),
        }
    }
    fn first_error(&self, msg: &str) {
        let _ = write_new(
            &self.dir.join("first_error.txt"),
            format!("{msg}\n").as_bytes(),
        );
    }
    fn row(&self, id: &str, outcome: &str, detail: Value) {
        self.rows
            .borrow_mut()
            .push(json!({ "id": id, "outcome": outcome, "detail": detail }));
    }
    fn note(&self, id: &str, detail: Value) {
        self.row(id, "NOTE", detail);
    }
    fn check(&self, id: &str, r: Result<(), String>) {
        match r {
            Ok(()) => self.row(id, "PASS", Value::Null),
            Err(m) => {
                self.first_error(&format!("{id}: {m}"));
                self.failed.set(true);
                self.row(id, "FAIL", json!(m));
            }
        }
    }
    fn unknown(&self, id: &str, why: &str, blocking: bool) {
        if blocking {
            self.blocked.set(true);
            self.first_error(&format!("{id}: UNKNOWN: {why}"));
        }
        self.row(id, "UNKNOWN", json!({ "why": why, "blocking": blocking }));
    }
    /// A dependent row that could not be evaluated because its premise failed.
    fn not_tested(&self, id: &str, why: &str) {
        self.row(id, "NOT_TESTED", json!(why));
    }
    fn stop(&self, id: &str, msg: &str) -> ! {
        self.check(id, Err(msg.to_owned()));
        self.finish();
        panic!("{id}: {msg}");
    }
    fn finish(&self) -> &'static str {
        let disposition = if self.failed.get() {
            "FAIL"
        } else if self.blocked.get() {
            "UNKNOWN"
        } else {
            "PASS"
        };
        let summary = json!({
            "case": "a51-L7", "lane": self.lane, "profile": "normal", "prompt_rev": PROMPT_REV,
            "disposition": disposition, "rows": self.rows.borrow().clone(),
        });
        let _ = write_new(
            &self.dir.join("summary.json"),
            &serde_json::to_vec_pretty(&summary).unwrap_or_default(),
        );
        disposition
    }
}

fn must<T, E: std::fmt::Debug>(l: &Ledger, id: &str, r: Result<T, E>) -> T {
    r.unwrap_or_else(|e| l.stop(id, &format!("{e:?}")))
}

fn ms(t: Instant) -> u64 {
    u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

fn listing(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .map(|it| {
            it.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Records only whether each needle occurs. Never follows symlinks.
fn scan(root: &Path, needles: &[(&str, &[u8])]) -> std::io::Result<Value> {
    let mut hits: BTreeMap<&str, bool> = needles.iter().map(|(k, _)| (*k, false)).collect();
    let mut files = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(p) = stack.pop() {
        let meta = fs::symlink_metadata(&p)?;
        if meta.is_dir() {
            for entry in fs::read_dir(&p)? {
                stack.push(entry?.path());
            }
        } else if meta.is_file() {
            files += 1;
            let bytes = fs::read(&p)?;
            for (k, n) in needles {
                if contains(&bytes, n) {
                    hits.insert(*k, true);
                }
            }
        }
    }
    Ok(json!({ "files": files, "hits": hits }))
}

// ------------------------------------------------------------------ drive

enum End {
    Output(String),
    Wait(String),
    Error(crate::Error),
    /// The test refused to advance a slot it had already advanced.
    Repeat,
    Exhausted,
}

struct StepEv {
    slot: CallSlot,
    elapsed_ms: u64,
    snap: Option<Snapshot>,
    wire: Option<Vec<u8>>,
    original_digest: Option<String>,
    body: Option<Value>,
    sse: Option<Sse>,
    error: Option<String>,
}

/// Everything the checks compare against, fixed before the first send.
struct Frozen {
    code: String,
    original: String,
    source: SourceId,
    turn: SourceId,
    token: String,
    credential: String,
    candidate: String,
    domain_id: String,
}

/// The business function shared by the live trial, the gate positive control
/// and the rehearsal. Only the target, the credential source and the Peer
/// script differ; every product call and every check is the same.
fn drive(run: &Run, peer: Option<&Peer>) -> &'static str {
    let ev = run.dir.join("evidence");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&ev)
        .expect("create evidence directory");
    let l = Ledger::new(ev.clone(), run.lane);
    let started = Instant::now();
    l.note(
        "run",
        json!({
            "lane": run.lane, "candidate": run.label, "prompt_rev": PROMPT_REV,
            "user_text_sha256": digest(USER_TEXT.as_bytes()),
            "started_ms": now_ms().ok(), "autonomy_lane": peer.is_none(),
        }),
    );

    // A fresh random original per run, reachable only through log_read.
    let code = format!(
        "QX-{}",
        random_id().replace('-', "")[..12].to_ascii_uppercase()
    );
    let original = format!("访问代码 access code: {code}\n备注 🙂 {}\n", random_id());
    write_secret(&ev.join("source.txt"), original.as_bytes());
    l.note(
        "source",
        json!({ "len": original.len(), "sha256": digest(original.as_bytes()) }),
    );

    // Target and capability proof before any domain or intent. Unsupported
    // stops here: no intent, no request, report to Master.
    let credential = run.credential();
    let model_limits = target_limits(&l, run, &credential);
    if let Err(e) = check_limits(run, &model_limits) {
        l.stop("p1_target", &format!("{e}; no intent was created"));
    }
    l.check("p1_target", Ok(()));

    // Fresh domain through production entries only.
    let domain = run.dir.join("domain");
    let (token, source) = seed(&domain, &original);
    let q = open(&domain);
    let status = must(&l, "identity", q.probe(WAIT));
    write_secret(
        &ev.join("identity.json"),
        &serde_json::to_vec_pretty(&status).expect("identity"),
    );
    let receipt = must(
        &l,
        "main_accept",
        q.main_accept(&token, KEY_ACCEPT, USER_TEXT, &source),
    );
    l.check(
        "main_accept_receipt",
        first_false(&[
            (receipt.followups.len() == 1, "one durable turn followup"),
            (receipt.result.is_none(), "no result before the turn runs"),
            (
                receipt.source_id != source,
                "turn id distinct from the original",
            ),
        ]),
    );
    let settings = Settings::new(model_limits.clone());
    let allowance = settings.allowance;
    l.check(
        "settings_frozen",
        first_false(&[
            (settings.budget.output == MAX_TOKENS, "output budget 2048"),
            (settings.budget.reasoning == 0, "reasoning budget 0"),
            (
                allowance >= 2,
                "allowance admits a tool step and an answer step",
            ),
        ]),
    );
    l.note(
        "settings",
        json!({
            "allowance": allowance, "timeout_ms": settings.timeout_ms,
            "page_bytes": settings.page_bytes, "retained_groups": settings.retained_groups,
            "instructions_len": settings.instructions.len(),
            "instructions_sha256": digest(settings.instructions.as_bytes()),
        }),
    );
    let step0 = must(
        &l,
        "main_claim",
        q.main_claim(&token, KEY_CLAIM, &receipt.source_id, settings),
    );
    let view0 = must(&l, "turn_before", q.turn(&token, &receipt.source_id));
    l.check(
        "claim_step",
        first_false(&[
            (step0.role == "Main", "role Main"),
            (
                step0.owner == receipt.source_id,
                "owner is the accepted turn",
            ),
            (step0.ordinal == 0, "first step ordinal 0"),
            (
                (
                    view0.step.ordinal,
                    view0.step.generation,
                    view0.step.revision,
                ) == (step0.ordinal, step0.generation, step0.revision),
                "turn view returns the claimed step",
            ),
            (
                view0.reads.is_empty() && view0.groups.is_empty(),
                "no reads or groups yet",
            ),
            (
                view0.output.is_none() && view0.used == 0,
                "no output, no allowance used",
            ),
        ]),
    );
    let fz = Frozen {
        code: code.clone(),
        original: original.clone(),
        source: source.clone(),
        turn: receipt.source_id.clone(),
        token: token.clone(),
        credential: credential.clone(),
        candidate: view0.candidate.clone(),
        domain_id: status.domain_id.clone(),
    };
    l.check(
        "h6_candidate_opaque",
        first_false(&[
            (issued_id(&fz.candidate), "candidate is a host-issued UUID"),
            (
                fz.candidate != fz.source.0,
                "candidate is not the original's SourceId",
            ),
            (fz.candidate != fz.turn.0, "candidate is not the turn id"),
        ]),
    );

    // Controlled script only: one log_read on the host-issued candidate, then
    // one answer. Never present on the live lane.
    if let Some(p) = peer {
        p.reply(tool(CALL_ID, &json!({ "ref": fz.candidate }).to_string()));
        p.reply(answer(&format!("The access code is {code}.")));
    }

    // One advance per step. A slot is never advanced twice, and any Wait or
    // error ends the run: an uncertain attempt is checked, never resent.
    let rt = Runtime::new(&q, &token);
    let mut advanced: Vec<(CallSlot, u64)> = Vec::new();
    let mut current = step0;
    let end = loop {
        if advanced.len() as u64 >= allowance {
            break End::Exhausted;
        }
        let slot = current.slot();
        if advanced.iter().any(|(s, _)| *s == slot) {
            break End::Repeat;
        }
        let t = Instant::now();
        let r = rt.advance(&current, credential.clone());
        advanced.push((slot, ms(t)));
        match r {
            Ok(Yield::Next(next)) => current = next,
            Ok(Yield::Output(id)) => break End::Output(id),
            Ok(Yield::Wait(why)) => break End::Wait(why),
            Err(e) => break End::Error(e),
        }
    };
    drop(rt);
    match &end {
        End::Output(_) => l.check("run_outcome", Ok(())),
        End::Wait(w) if w == "Uncertain" => l.unknown(
            "run_outcome",
            "Wait(Uncertain): only the original attempt may be checked; nothing was resent",
            true,
        ),
        End::Wait(w) => l.check(
            "run_outcome",
            Err(format!("Wait({w}) before a formal answer")),
        ),
        End::Error(crate::Error::Unsupported) => l.check(
            "run_outcome",
            Err("Unsupported: sending stopped; report to Master".into()),
        ),
        End::Error(e) => l.check("run_outcome", Err(format!("advance error {e:?}"))),
        End::Repeat => l.check(
            "run_outcome",
            Err("Next returned an already advanced slot; not resent".into()),
        ),
        End::Exhausted => l.check(
            "run_outcome",
            Err(format!("no formal answer within allowance {allowance}")),
        ),
    }

    // Per-step evidence from the authorized owner reads. A fresh Runtime is
    // used only for its role port; it never advances.
    let reader = Runtime::new(&q, &token);
    let steps: Vec<StepEv> = advanced
        .iter()
        .enumerate()
        .map(|(i, (slot, elapsed_ms))| {
            collect_step(&q, &reader, &fz.token, &ev, i, slot, *elapsed_ms)
        })
        .collect();
    drop(reader);
    let snaps: Vec<Value> = steps
        .iter()
        .map(|s| json!({ "slot": s.slot, "elapsed_ms": s.elapsed_ms, "snapshot": s.snap, "error": s.error }))
        .collect();
    write_secret(
        &ev.join("snapshots.json"),
        &serde_json::to_vec_pretty(&snaps).expect("snapshots"),
    );
    let view = must(&l, "turn_after", q.turn(&token, &receipt.source_id));
    write_secret(
        &ev.join("turn.json"),
        &serde_json::to_vec_pretty(&turn_json(&view)).expect("turn"),
    );

    verify(&l, run, &fz, &steps, &view, &end, peer);

    // Role acceptance persists: a cold reopen returns the same turn.
    must(&l, "stop", q.stop(WAIT));
    drop(q);
    let q2 = open(&domain);
    let reopened = must(&l, "turn_reopen", q2.turn(&token, &receipt.source_id));
    write_secret(
        &ev.join("turn-reopen.json"),
        &serde_json::to_vec_pretty(&turn_json(&reopened)).expect("turn reopen"),
    );
    l.check(
        "reopen_persisted",
        ensure(turn_json(&reopened) == turn_json(&view), || {
            "the reopened turn differs from the committed turn".into()
        }),
    );
    let _ = q2.stop(WAIT);
    drop(q2);

    // Authentication never persists in the run directory.
    match scan(&run.dir, &[("credential", credential.as_bytes())]) {
        Ok(v) => l.check(
            "credential_not_persisted",
            ensure(
                v["files"].as_u64().is_some_and(|n| n > 0) && v["hits"]["credential"] == false,
                || format!("credential scan {v}"),
            ),
        ),
        Err(e) => l.unknown(
            "credential_not_persisted",
            &format!("scan failed: {e}"),
            true,
        ),
    }
    l.note(
        "timing",
        json!({ "total_ms": ms(started), "finished_ms": now_ms().ok() }),
    );
    l.finish()
}

fn target_limits(l: &Ledger, run: &Run, credential: &str) -> ModelLimits {
    match run.target {
        Target::Loopback(port) => limits(port),
        Target::OpenCode => match provider::fetch_step_capabilities(Endpoint::OpenCode, credential)
        {
            Ok(s) => {
                write_durable(&l.dir.join("catalog.bin"), &s.raw);
                l.note(
                    "p1",
                    json!({
                        "observed_ms": s.observed_ms, "raw_len": s.raw.len(),
                        "raw_sha256": digest(&s.raw), "valid_until_ms": s.limits.valid_until_ms,
                        "model": s.limits.model, "version": s.limits.version,
                        "adapter_rev": s.limits.adapter_rev,
                    }),
                );
                s.limits
            }
            Err(provider::CatalogError::Unsupported) => l.stop(
                "p1",
                "Unsupported: no intent was created; sending stopped; report to Master",
            ),
            Err(e) => l.stop("p1", &format!("{e:?}: no intent was created; no retry")),
        },
    }
}

/// Plan "全部实试的准入与停发" items 1 and 4 as seen by the caller: exact
/// target, single model, pinned live version, adapter_rev 2, tools,
/// AfterHistory, derived no_truncation, fresh evidence and an output limit
/// covering 2048. Loopback rehearsal permits an absent scripted version.
fn check_limits(run: &Run, m: &ModelLimits) -> Result<(), String> {
    let now = now_ms().map_err(|e| format!("clock {e:?}"))?;
    let live = matches!(run.target, Target::OpenCode);
    first_false(&[
        (
            m.endpoint == run.endpoint(),
            "endpoint is this run's target",
        ),
        (m.model == MODEL, "model deepseek-v4.1-flash"),
        (
            if live {
                m.version.as_deref() == Some(VERSION)
            } else {
                m.version.as_deref().is_none_or(|v| v == VERSION)
            },
            "version matches DeepSeek V4.1 Flash 1214",
        ),
        (m.adapter_rev == 2, "adapter_rev 2"),
        (m.tools, "tools supported"),
        (m.layout == Layout::AfterHistory, "AfterHistory layout"),
        (m.no_truncation, "no_truncation derived"),
        (now < m.valid_until_ms, "capability evidence fresh"),
        (
            matches!(m.native.output, Limit::Known(n) if n >= MAX_TOKENS),
            "native output limit >= 2048",
        ),
        (
            if live {
                !m.evidence.starts_with("controlled")
            } else {
                m.evidence == "controlled-v2"
            },
            "evidence kind matches the target",
        ),
    ])
}

fn collect_step(
    q: &crate::queue::Queue,
    reader: &Runtime<'_>,
    token: &str,
    ev: &Path,
    i: usize,
    slot: &CallSlot,
    elapsed_ms: u64,
) -> StepEv {
    let mut s = StepEv {
        slot: slot.clone(),
        elapsed_ms,
        snap: None,
        wire: None,
        original_digest: None,
        body: None,
        sse: None,
        error: None,
    };
    match q.call_snapshot(token, slot) {
        Ok(snap) => s.snap = snap,
        Err(e) => s.error = Some(format!("call_snapshot: {e:?}")),
    }
    if let Some(snap) = &s.snap {
        match reader.role.originals(snap) {
            Ok((wire, original)) => {
                let _ = write_new(&ev.join(format!("wire-{i}.json")), &wire);
                let _ = write_new(&ev.join(format!("original-{i}.sse")), &original);
                s.original_digest = Some(digest(&original));
                match serde_json::from_slice(&wire) {
                    Ok(v) => s.body = Some(v),
                    Err(e) => {
                        if s.error.is_none() {
                            s.error = Some(format!("wire json: {e}"));
                        }
                    }
                }
                match parse_sse(&original) {
                    Ok(v) => s.sse = Some(v),
                    Err(e) => {
                        if s.error.is_none() {
                            s.error = Some(format!("parse_sse: {e}"));
                        }
                    }
                }
                s.wire = Some(wire);
            }
            Err(e) => s.error = Some(format!("role.originals: {e:?}")),
        }
    }
    s
}

fn turn_json(v: &TurnView) -> Value {
    let reads: Vec<Value> = v
        .reads
        .iter()
        .map(|r| {
            json!({
                "response_id": r.response_id, "ordinal": r.ordinal, "call_id": r.call_id,
                "command_id": r.command_id, "attempts": r.attempts, "paired": r.paired,
                "result": r.result.as_ref().map(|n| json!({
                    "call_id": n.call_id, "source": n.source,
                    "content_len": n.content.len(), "content_sha256": digest(n.content.as_bytes()),
                })),
            })
        })
        .collect();
    let groups: Vec<Value> = v
        .groups
        .iter()
        .map(|g| {
            json!({
                "calls": g.calls,
                "results": g.results.iter().map(|n| json!({
                    "call_id": n.call_id, "source": n.source,
                    "content_sha256": digest(n.content.as_bytes()),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "step": {
            "owner": v.step.owner, "ordinal": v.step.ordinal, "generation": v.step.generation,
            "revision": v.step.revision, "role": v.step.role,
        },
        "candidate_sha256": digest(v.candidate.as_bytes()),
        "used": v.used, "reads": reads, "groups": groups,
        "output_len": v.output.as_ref().map(String::len),
        "output_sha256": v.output.as_ref().map(|o| digest(o.as_bytes())),
        "parked": v.parked, "revision": v.revision,
    })
}

// ----------------------------------------------------------------- checks

fn verify(
    l: &Ledger,
    run: &Run,
    fz: &Frozen,
    steps: &[StepEv],
    view: &TurnView,
    end: &End,
    peer: Option<&Peer>,
) {
    let live = matches!(run.target, Target::OpenCode);
    let complete = !steps.is_empty()
        && steps.iter().all(|s| {
            s.snap.is_some()
                && s.wire.is_some()
                && s.original_digest.is_some()
                && s.body.is_some()
                && s.sse.is_some()
        });
    l.check(
        "step_evidence",
        ensure(complete, || {
            let errs: Vec<&str> = steps.iter().filter_map(|s| s.error.as_deref()).collect();
            format!("{} steps, incomplete owner evidence {errs:?}", steps.len())
        }),
    );
    for (i, s) in steps.iter().enumerate() {
        l.note(
            &format!("step_{i}_identity"),
            json!({
                "ordinal": s.slot.ordinal, "generation": s.slot.generation, "elapsed_ms": s.elapsed_ms,
                "request_id": s.snap.as_ref().map(|x| &x.request_id),
                "response_id": s.snap.as_ref().and_then(|x| x.saved.as_ref()).map(|v| &v.response_id),
                "remote_id": s.snap.as_ref().and_then(|x| x.saved.as_ref()).and_then(|v| v.remote_id.clone()),
                "model": s.snap.as_ref().and_then(|x| x.saved.as_ref()).and_then(|v| v.model.clone()),
                "usage": s.snap.as_ref().and_then(|x| x.saved.as_ref()).map(|v| &v.usage),
                "stream": s.sse.as_ref().map(Sse::observation),
            }),
        );
    }
    if !complete {
        for id in [
            "call_snapshots",
            "request_shape",
            "first_request_no_leak",
            "l7_autonomy",
            "final_answer",
        ] {
            l.not_tested(id, "owner evidence for at least one step is missing");
        }
        return;
    }
    let body = |i: usize| steps[i].body.as_ref().expect("checked");
    let wire = |i: usize| steps[i].wire.as_deref().expect("checked");
    let sse = |i: usize| steps[i].sse.as_ref().expect("checked");

    // One send, one debit, no retry, Saved, and stored wire/original/stream agree.
    l.check(
        "call_snapshots",
        steps.iter().enumerate().try_for_each(|(i, s)| {
            let snap = s.snap.as_ref().expect("checked");
            let saved = snap
                .saved
                .as_ref()
                .ok_or_else(|| format!("step {i}: missing Saved record"))?;
            let stream = sse(i);
            let orig_digest = s.original_digest.as_deref().expect("checked");
            ensure(
                snap.state == CallState::Saved
                    && snap.slot == s.slot
                    && (snap.attempts, snap.max_attempts, snap.debits) == (1, 1, 1)
                    && snap.wire_digest == digest(wire(i))
                    && saved.original_digest == orig_digest
                    && saved.output_digest == digest(stream.content.as_bytes())
                    && stream.done
                    && stream.errors == 0
                    && stream.ids.len() <= 1
                    && stream.ids.iter().next().map(String::as_str) == saved.remote_id.as_deref()
                    && stream.finish.len() == 1
                    && stream.finish.first().map(String::as_str) == saved.native_stop.as_deref(),
                || {
                    format!(
                        "step {i}: state {:?} attempts {} max {} debits {} done {} errors {}",
                        snap.state,
                        snap.attempts,
                        snap.max_attempts,
                        snap.debits,
                        stream.done,
                        stream.errors
                    )
                },
            )
        }),
    );
    l.check(
        "request_shape",
        (0..steps.len())
            .try_for_each(|i| check_request(body(i)).map_err(|e| format!("step {i}: {e}"))),
    );
    l.check(
        "h1_tools_stable",
        ensure(
            (1..steps.len()).all(|i| body(i)["tools"] == body(0)["tools"]),
            || "tool definitions changed between steps".into(),
        ),
    );

    // First request: the candidate is offered, nothing private leaks.
    let needles: [(&str, &[u8]); 9] = [
        ("code", fz.code.as_bytes()),
        ("original", fz.original.as_bytes()),
        ("source_id", fz.source.0.as_bytes()),
        ("turn_id", fz.turn.0.as_bytes()),
        ("domain_id", fz.domain_id.as_bytes()),
        ("token", fz.token.as_bytes()),
        ("credential", fz.credential.as_bytes()),
        ("accept_key", KEY_ACCEPT.as_bytes()),
        ("claim_key", KEY_CLAIM.as_bytes()),
    ];
    let leaks = |w: &[u8], from: usize| -> Vec<&str> {
        needles[from..]
            .iter()
            .filter(|(_, n)| contains(w, n))
            .map(|(k, _)| *k)
            .collect()
    };
    let first = leaks(wire(0), 0);
    l.check(
        "first_request_no_leak",
        ensure(first.is_empty(), || {
            format!("first request contains {first:?}")
        }),
    );
    l.check(
        "h6_candidate_offered",
        ensure(contains(wire(0), fz.candidate.as_bytes()), || {
            "the first request does not offer the host-issued candidate".into()
        }),
    );
    // Host identifiers never reach any request (the code may, after the read).
    let later: Vec<(usize, Vec<&str>)> = (1..steps.len())
        .map(|i| (i, leaks(wire(i), 2)))
        .filter(|(_, v)| !v.is_empty())
        .collect();
    l.check(
        "requests_no_host_identifiers",
        ensure(later.is_empty(), || {
            format!("host identifiers in requests {later:?}")
        }),
    );

    // The model's own tool call, read from the Saved original stream.
    let k = (0..steps.len()).find(|&i| !sse(i).calls.is_empty());
    match (k, peer) {
        (None, _) => {
            l.check(
                "l7_autonomy",
                Err("autonomous log_read not triggered; no scripted substitution".into()),
            );
            for id in [
                "h6_candidate_ref",
                "read_page",
                "group_pairing",
                "next_request_carries_page",
                "no_leak_before_read",
            ] {
                l.not_tested(id, "no tool call to follow");
            }
        }
        (Some(k), Some(_)) => {
            l.note(
                "l7_autonomy",
                json!({ "kind": "scripted", "counts_as_autonomous": false, "step": k }),
            );
            check_group(l, fz, steps, view, k);
        }
        (Some(k), None) => {
            l.check("l7_autonomy", Ok(()));
            l.note(
                "l7_autonomy_detail",
                json!({ "kind": "model-originated", "step": k, "calls": sse(k).calls.len() }),
            );
            check_group(l, fz, steps, view, k);
        }
    }

    // Formal answer: the last step's Saved stream is the draft, the turn
    // output is the formal answer; both are kept and must agree.
    let last = steps.len() - 1;
    match end {
        End::Output(id) => {
            let saved = steps[last].snap.as_ref().and_then(|s| s.saved.as_ref());
            let draft = &sse(last).content;
            l.check(
                "final_answer",
                first_false(&[
                    (
                        saved.is_some_and(|s| &s.response_id == id),
                        "Output names the last Saved response",
                    ),
                    (
                        sse(last).calls.is_empty(),
                        "final step carries no tool call",
                    ),
                    (sse(last).finish == ["stop"], "natural stop"),
                    (
                        view.output.as_ref().is_some_and(|o| !o.trim().is_empty()),
                        "formal answer published",
                    ),
                    (
                        view.output.as_deref() == Some(draft.as_str()),
                        "formal answer equals the saved draft",
                    ),
                    (view.parked.is_none(), "turn not parked"),
                ]),
            );
            // Auxiliary only (cases §5.1 L7): a correct answer never proves a read.
            l.note(
                "answer_matches_original",
                json!({ "auxiliary": true, "contains_code": view.output.as_deref().is_some_and(|o| o.contains(&fz.code)) }),
            );
        }
        _ => l.not_tested("final_answer", "the run ended without Output"),
    }
    l.check(
        "allowance_used",
        ensure(view.used == steps.len() as u64, || {
            format!("used {} for {} sends", view.used, steps.len())
        }),
    );

    // Arrivals: exact on loopback, not independently observable live.
    match peer {
        Some(p) => {
            let bodies = p.bodies();
            l.check(
                "loopback_arrivals",
                ensure(
                    p.authorized()
                        && bodies.len() == steps.len()
                        && bodies.iter().enumerate().all(|(i, b)| b == body(i)),
                    || {
                        format!(
                            "authorized={} {} arrivals for {} advances",
                            p.authorized(),
                            bodies.len(),
                            steps.len()
                        )
                    },
                ),
            );
        }
        None => l.unknown(
            "gateway_receipts",
            "no independent server-side evidence binds the gateway receive count",
            false,
        ),
    }
    l.check(
        "returned_model",
        steps.iter().enumerate().try_for_each(|(i, s)| {
            let m = s
                .snap
                .as_ref()
                .and_then(|x| x.saved.as_ref())
                .and_then(|v| v.model.as_deref());
            check_returned_model(live, m, &sse(i).models).map_err(|e| format!("step {i}: {e}"))
        }),
    );
    if live {
        l.check(
            "reasoning_disabled",
            ensure((0..steps.len()).all(|i| !sse(i).reasoning), || {
                "reasoning content appeared although thinking.type=disabled".into()
            }),
        );
    }
}

/// Live responses must return one of `RETURNED` and agree with the single
/// model observed in the SSE stream. Scripted loopback responses may omit
/// model identity, but any present identity must still match `RETURNED` and
/// agree between the committed snapshot and the SSE stream.
fn check_returned_model(
    live: bool,
    snap_model: Option<&str>,
    sse_models: &BTreeSet<String>,
) -> Result<(), String> {
    match (live, snap_model) {
        (false, None) => ensure(sse_models.is_empty(), || {
            format!("snapshot model absent, but stream reported {sse_models:?}")
        }),
        (true, None) => Err(format!(
            "returned model missing on live lane; stream models {sse_models:?}"
        )),
        (_, Some(m)) => ensure(
            RETURNED.contains(&m)
                && sse_models.len() == 1
                && sse_models.iter().next().map(String::as_str) == Some(m),
            || format!("returned model {m:?}, stream models {sse_models:?}"),
        ),
    }
}

/// Tool uptake for the step `k` whose Saved stream holds the call(s).
fn check_group(l: &Ledger, fz: &Frozen, steps: &[StepEv], view: &TurnView, k: usize) {
    let sse = steps[k].sse.as_ref().expect("checked");
    let calls: Vec<&ToolCall> = sse.calls.values().collect();
    let ids: Vec<&str> = calls.iter().map(|c| c.id.as_str()).collect();
    let response_id = steps[k]
        .snap
        .as_ref()
        .and_then(|s| s.saved.as_ref())
        .map(|s| s.response_id.clone());

    // H6: the only argument the model supplies is the host-issued candidate.
    l.check(
        "h6_candidate_ref",
        calls.iter().try_for_each(|c| {
            let args: Value = serde_json::from_str(&c.args)
                .map_err(|_| format!("call {}: arguments not JSON", c.id))?;
            let o = args
                .as_object()
                .ok_or_else(|| format!("call {}: arguments not an object", c.id))?;
            first_false(&[
                (!c.conflict && !c.id.is_empty(), "stable call id"),
                (c.name == "log_read", "tool name log_read"),
                (
                    o.keys().all(|k| k == "ref" || k == "offset"),
                    "only ref and offset",
                ),
                (
                    o.get("ref").and_then(Value::as_str) == Some(fz.candidate.as_str()),
                    "ref is the host-issued candidate",
                ),
                (
                    o.get("offset").is_none_or(|v| v.as_u64().is_some()),
                    "offset nonnegative integer",
                ),
            ])
            .map_err(|e| format!("call {}: {e}", c.id))
        }),
    );

    // The actual read: one paired result per call id, attempt 1, the seeded
    // source, and a page that really contains the original bytes.
    let mut contents: Vec<String> = Vec::new();
    let read = calls.iter().try_for_each(|c| {
        let matching: Vec<_> = view.reads.iter().filter(|r| r.call_id == c.id).collect();
        let [r] = matching.as_slice() else {
            return Err(format!("call {}: {} read records", c.id, matching.len()));
        };
        let n = r
            .result
            .as_ref()
            .ok_or_else(|| format!("call {}: no result", c.id))?;
        let span = n
            .source
            .as_ref()
            .ok_or_else(|| format!("call {}: result without source span", c.id))?;
        let slice = fz.original.get(span.start..span.end).unwrap_or_default();
        first_false(&[
            (r.paired, "paired"),
            (r.attempts == 1, "one read attempt"),
            (
                Some(&r.response_id) == response_id.as_ref(),
                "read bound to the Saved response",
            ),
            (n.call_id == c.id, "result call id"),
            (span.source == fz.source, "page from the seeded original"),
            (
                !slice.is_empty() && n.content.contains(slice),
                "result carries the page bytes",
            ),
            (slice.contains(&fz.code), "page covers the code"),
        ])
        .map_err(|e| format!("call {}: {e}", c.id))?;
        contents.push(n.content.clone());
        Ok(())
    });
    let read_ok = read.is_ok();
    l.check("read_page", read);

    // Host group record: one group with exactly these calls, results in order.
    let groups: Vec<_> = view
        .groups
        .iter()
        .filter(|g| {
            g.calls
                .iter()
                .any(|c| ids.contains(&c["id"].as_str().unwrap_or_default()))
        })
        .collect();
    l.check(
        "group_pairing",
        match groups.as_slice() {
            [g] => {
                let call_ids: Vec<&str> = g
                    .calls
                    .iter()
                    .map(|c| c["id"].as_str().unwrap_or_default())
                    .collect();
                let result_ids: Vec<&str> = g.results.iter().map(|r| r.call_id.as_str()).collect();
                first_false(&[
                    (
                        call_ids == ids,
                        "group calls are the model's calls in order",
                    ),
                    (result_ids == ids, "results paired in call order"),
                    (
                        !read_ok || g.results.iter().map(|r| &r.content).eq(contents.iter()),
                        "group results equal the read results",
                    ),
                ])
            }
            other => Err(format!("{} groups hold these calls", other.len())),
        },
    );

    // The next actual request carries the closed group and the page.
    match steps.get(k + 1).and_then(|s| s.body.as_ref()) {
        None => l.check(
            "next_request_carries_page",
            Err("no request after the tool step".into()),
        ),
        Some(next) => l.check(
            "next_request_carries_page",
            check_next(
                next,
                &calls,
                if read_ok { Some(&contents) } else { None },
                groups.first().map(|g| &g.calls),
            ),
        ),
    }
    let early: Vec<usize> = (0..=k)
        .filter(|&i| {
            steps[i]
                .wire
                .as_deref()
                .is_some_and(|w| contains(w, fz.code.as_bytes()))
        })
        .collect();
    l.check(
        "no_leak_before_read",
        ensure(early.is_empty(), || {
            format!("code present in requests {early:?} before the read")
        }),
    );
}

fn check_request(body: &Value) -> Result<(), String> {
    first_false(&[
        (body["model"] == MODEL, "bare model id"),
        (body["stream"] == true, "stream=true"),
        (
            body["thinking"] == json!({ "type": "disabled" }),
            "thinking.type=disabled",
        ),
        (body["max_tokens"] == MAX_TOKENS, "max_tokens=2048"),
        (
            body["messages"].as_array().is_some_and(|m| !m.is_empty()),
            "messages present",
        ),
    ])?;
    check_tools(body)
}

/// H1 on the actual encoded request: log_read only, minimal model fields,
/// every object schema closed, no host-bound names.
fn check_tools(body: &Value) -> Result<(), String> {
    let tools = body["tools"].as_array().ok_or("tools missing")?;
    if tools.len() != 1 {
        return Err(format!(
            "{} tools exposed; S1 exposes log_read only",
            tools.len()
        ));
    }
    let f = &tools[0];
    let params = &f["function"]["parameters"];
    let props: BTreeSet<&str> = params["properties"]
        .as_object()
        .map(|o| o.keys().map(String::as_str).collect())
        .unwrap_or_default();
    let mut names = Vec::new();
    property_names(params, &mut names);
    first_false(&[
        (f["type"] == "function", "function tool"),
        (f["function"]["name"] == "log_read", "tool name log_read"),
        (params["type"] == "object", "object parameters"),
        (params["required"] == json!(["ref"]), "only ref is required"),
        (
            props.contains("ref") && props.iter().all(|p| matches!(*p, "ref" | "offset")),
            "properties within ref and offset",
        ),
        (
            strict_objects(params),
            "additionalProperties=false on every object schema",
        ),
        (
            !names.iter().any(|n| FORBIDDEN_FIELDS.contains(&n.as_str())),
            "no host-bound field names",
        ),
    ])
}

fn strict_objects(v: &Value) -> bool {
    match v {
        Value::Object(o) => {
            let object = o.get("type").is_some_and(|t| {
                t == "object"
                    || t.as_array()
                        .is_some_and(|a| a.iter().any(|x| x == "object"))
            });
            (!object || o.get("additionalProperties") == Some(&Value::Bool(false)))
                && o.values().all(strict_objects)
        }
        Value::Array(a) => a.iter().all(strict_objects),
        _ => true,
    }
}

fn property_names(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            if let Some(Value::Object(p)) = o.get("properties") {
                out.extend(p.keys().cloned());
            }
            o.values().for_each(|x| property_names(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| property_names(x, out)),
        _ => {}
    }
}

/// The next request holds exactly one assistant(tool_calls) message with the
/// model's calls in order, immediately followed by one tool message per call
/// in the same order, after the current user input. Its tool_calls equal the
/// host group record, and each tool content equals the paired read result.
fn check_next(
    next: &Value,
    calls: &[&ToolCall],
    contents: Option<&Vec<String>>,
    group: Option<&Vec<Value>>,
) -> Result<(), String> {
    let msgs = next["messages"].as_array().ok_or("messages missing")?;
    let ids: Vec<&str> = calls.iter().map(|c| c.id.as_str()).collect();
    let holders: Vec<usize> = msgs
        .iter()
        .enumerate()
        .filter(|(_, m)| {
            m["role"] == "assistant"
                && m["tool_calls"].as_array().is_some_and(|tc| {
                    tc.iter()
                        .any(|t| ids.contains(&t["id"].as_str().unwrap_or_default()))
                })
        })
        .map(|(i, _)| i)
        .collect();
    let [a] = holders.as_slice() else {
        return Err(format!(
            "{} assistant messages hold these calls",
            holders.len()
        ));
    };
    let a = *a;
    let tc = msgs[a]["tool_calls"]
        .as_array()
        .ok_or("tool_calls missing")?;
    let tc_ids: Vec<&str> = tc
        .iter()
        .map(|t| t["id"].as_str().unwrap_or_default())
        .collect();
    if tc_ids != ids {
        return Err(format!(
            "tool_calls ids {} differ from the model's {}",
            tc_ids.len(),
            ids.len()
        ));
    }
    for (t, c) in tc.iter().zip(calls) {
        let args: Option<Value> = t["function"]["arguments"]
            .as_str()
            .and_then(|s| serde_json::from_str(s).ok());
        let model: Option<Value> = serde_json::from_str(&c.args).ok();
        first_false(&[
            (t["type"] == "function", "function call"),
            (t["function"]["name"] == c.name.as_str(), "same tool name"),
            (args.is_some() && args == model, "same arguments"),
        ])
        .map_err(|e| format!("call {}: {e}", c.id))?;
    }
    if let Some(g) = group {
        ensure(g == tc, || {
            "host group calls differ from the sent tool_calls".into()
        })?;
    }
    let last_user = msgs.iter().rposition(|m| m["role"] == "user");
    ensure(last_user.is_some_and(|u| u < a), || {
        "the tool group does not follow the current input".into()
    })?;
    for (j, id) in ids.iter().enumerate() {
        let m = msgs.get(a + 1 + j).ok_or("tool message missing")?;
        first_false(&[
            (m["role"] == "tool", "tool role right after the call"),
            (m["tool_call_id"] == *id, "tool_call_id in call order"),
        ])
        .map_err(|e| format!("result {j}: {e}"))?;
        if let Some(c) = contents {
            ensure(m["content"].as_str() == Some(c[j].as_str()), || {
                format!("result {j}: sent content differs from the paired read result")
            })?;
        }
    }
    let tool_msgs = msgs
        .iter()
        .filter(|m| {
            m["role"] == "tool" && ids.contains(&m["tool_call_id"].as_str().unwrap_or_default())
        })
        .count();
    ensure(tool_msgs == ids.len(), || {
        format!("{tool_msgs} tool messages for {} calls", ids.len())
    })?;
    ensure(contents.is_some(), || {
        "read result unavailable for comparison".into()
    })
}

// --------------------------------------------------------- stream parsing

#[derive(Default)]
struct ToolCall {
    id: String,
    name: String,
    args: String,
    /// The stream changed this call's id or name mid-way.
    conflict: bool,
}

#[derive(Default)]
struct Sse {
    frames: usize,
    ids: BTreeSet<String>,
    models: BTreeSet<String>,
    content: String,
    finish: Vec<String>,
    usage: Vec<Value>,
    reasoning: bool,
    errors: usize,
    done: bool,
    /// Keyed by the stream's tool_call index, in index order.
    calls: BTreeMap<u64, ToolCall>,
}

impl Sse {
    /// Redacted: counts, names and digests, never content or arguments.
    fn observation(&self) -> Value {
        json!({
            "frames": self.frames, "response_ids": self.ids.len(), "models": self.models,
            "finish": self.finish, "content_len": self.content.len(),
            "content_sha256": digest(self.content.as_bytes()),
            "calls": self.calls.values().map(|c| json!({
                "name": c.name, "args_sha256": digest(c.args.as_bytes()), "conflict": c.conflict,
            })).collect::<Vec<_>>(),
            "reasoning_content_seen": self.reasoning, "error_frames": self.errors,
            "done": self.done, "usage_frames": self.usage,
        })
    }
}

/// Chat Completions SSE including streamed tool_calls, parsed independently
/// of the product decoder.
fn parse_sse(raw: &[u8]) -> Result<Sse, String> {
    let text = std::str::from_utf8(raw)
        .map_err(|_| "stream is not UTF-8".to_owned())?
        .replace("\r\n", "\n");
    let mut s = Sse::default();
    for event in text.split("\n\n") {
        let data: Vec<&str> = event
            .lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .map(|d| d.strip_prefix(' ').unwrap_or(d))
            .collect();
        if data.is_empty() {
            continue;
        }
        if s.done {
            return Err("data after [DONE]".into());
        }
        let payload = data.join("\n");
        if payload == "[DONE]" {
            s.done = true;
            continue;
        }
        let v: Value = serde_json::from_str(&payload)
            .map_err(|_| format!("frame {} is not JSON", s.frames))?;
        s.frames += 1;
        if v.get("error").is_some_and(|e| !e.is_null()) {
            s.errors += 1;
        }
        if let Some(id) = v["id"].as_str() {
            s.ids.insert(id.to_owned());
        }
        if let Some(m) = v["model"].as_str() {
            s.models.insert(m.to_owned());
        }
        if let Some(choices) = v["choices"].as_array() {
            if choices.len() > 1 {
                return Err("more than one choice in frame".into());
            }
            for c in choices {
                if c["index"].as_u64() != Some(0) {
                    return Err("a choice other than index 0".into());
                }
                let delta = &c["delta"];
                if delta
                    .get("role")
                    .and_then(Value::as_str)
                    .is_some_and(|r| r != "assistant")
                {
                    return Err("non-assistant delta role".into());
                }
                if let Some(t) = delta["content"].as_str() {
                    s.content.push_str(t);
                }
                if ["reasoning_content", "reasoning"]
                    .into_iter()
                    .any(|k| delta.get(k).is_some_and(|r| !r.is_null() && r != ""))
                {
                    s.reasoning = true;
                }
                for t in delta["tool_calls"].as_array().into_iter().flatten() {
                    let call = s.calls.entry(t["index"].as_u64().unwrap_or(0)).or_default();
                    if let Some(id) = t["id"].as_str().filter(|x| !x.is_empty()) {
                        if call.id.is_empty() {
                            call.id = id.to_owned();
                        } else if call.id != id {
                            call.conflict = true;
                        }
                    }
                    if let Some(n) = t["function"]["name"].as_str().filter(|x| !x.is_empty()) {
                        if call.name.is_empty() {
                            call.name = n.to_owned();
                        } else if call.name != n {
                            call.conflict = true;
                        }
                    }
                    if let Some(a) = t["function"]["arguments"].as_str() {
                        call.args.push_str(a);
                    }
                }
                if let Some(f) = c["finish_reason"].as_str() {
                    s.finish.push(f.to_owned());
                }
            }
        }
        if v.get("usage").is_some_and(|u| !u.is_null()) {
            if v.pointer("/usage/completion_tokens_details/reasoning_tokens")
                .and_then(Value::as_u64)
                .is_some_and(|n| n > 0)
            {
                s.reasoning = true;
            }
            s.usage.push(v["usage"].clone());
        }
    }
    Ok(s)
}

/// The independent parser must accumulate split tool-call arguments, keep
/// visible text apart, and flag an id change; otherwise L7 uptake checks
/// would compare against a wrong reconstruction.
#[test]
fn t02_05_tool_group_order_a51_advance_sse_parser_c_normal_wp06() {
    let frame = |v: Value| format!("data: {v}\n\n");
    let mut raw = String::new();
    raw += &frame(
        json!({"id":"r-1","model":MODEL,"choices":[{"index":0,"delta":{"role":"assistant","content":"look "},"finish_reason":null}]}),
    );
    raw += &frame(
        json!({"id":"r-1","model":MODEL,"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"c-1","type":"function","function":{"name":"log_read","arguments":"{\"ref\":"}}]},"finish_reason":null}]}),
    );
    raw += &frame(
        json!({"id":"r-1","model":MODEL,"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"abc\"}"}}]},"finish_reason":"tool_calls"}]}),
    );
    raw +=
        &frame(json!({"id":"r-1","choices":[],"usage":{"prompt_tokens":10,"completion_tokens":3}}));
    raw += "data: [DONE]\n\n";
    let s = parse_sse(raw.as_bytes()).expect("tool stream");
    assert_eq!(s.calls.len(), 1);
    let c = &s.calls[&0];
    assert_eq!(
        (c.id.as_str(), c.name.as_str(), c.args.as_str(), c.conflict),
        ("c-1", "log_read", "{\"ref\":\"abc\"}", false)
    );
    assert_eq!(s.content, "look ");
    assert_eq!(s.finish, ["tool_calls"]);
    assert!(s.done && s.usage.len() == 1 && s.models.len() == 1 && s.ids.len() == 1);

    let mut changed = String::new();
    changed += &frame(
        json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"c-1","function":{"name":"log_read","arguments":"{}"}}]}}]}),
    );
    changed +=
        &frame(json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"id":"c-2"}]}}]}));
    assert!(parse_sse(changed.as_bytes()).expect("changed id").calls[&0].conflict);
    assert!(
        parse_sse(b"data: [DONE]\n\ndata: {}\n\n").is_err(),
        "data after [DONE]"
    );
    assert!(
        parse_sse(b"data: {not json}\n\n").is_err(),
        "non-JSON frame"
    );

    // H1 checker sanity on both sides: a closed log_read schema passes, an
    // open object or a host-bound property fails.
    let tool = |params: Value| json!({ "tools": [{ "type": "function", "function": { "name": "log_read", "parameters": params } }] });
    let closed = json!({"type":"object","properties":{"ref":{"type":"string"},"offset":{"type":"integer","minimum":0}},"required":["ref"],"additionalProperties":false});
    assert!(check_tools(&tool(closed.clone())).is_ok());
    let mut open_schema = closed.clone();
    open_schema["additionalProperties"] = json!(true);
    assert!(check_tools(&tool(open_schema)).is_err());
    let mut forged = closed;
    forged["properties"]["author"] = json!({"type":"string"});
    assert!(check_tools(&tool(forged)).is_err());

    // P1 live admission requires exact VERSION; loopback permits absent version.
    let live_run = Run {
        lane: "l",
        target: Target::OpenCode,
        dir: PathBuf::new(),
        key: None,
        label: None,
    };
    let mut live_limits = limits(1);
    live_limits.endpoint = Endpoint::OpenCode;
    live_limits.evidence = "authenticated-proof".into();
    live_limits.version = Some(VERSION.into());
    assert!(check_limits(&live_run, &live_limits).is_ok());
    let mut missing_version = live_limits.clone();
    missing_version.version = None;
    assert!(check_limits(&live_run, &missing_version).is_err());
    let mut wrong_version = live_limits.clone();
    wrong_version.version = Some("DeepSeek V4.1 Flash 1215".into());
    assert!(check_limits(&live_run, &wrong_version).is_err());

    let loopback_run = Run {
        lane: "c",
        target: Target::Loopback(1),
        dir: PathBuf::new(),
        key: None,
        label: None,
    };
    let mut loopback_limits = limits(1);
    assert!(check_limits(&loopback_run, &loopback_limits).is_ok());
    loopback_limits.version = Some(VERSION.into());
    assert!(check_limits(&loopback_run, &loopback_limits).is_ok());
    loopback_limits.version = Some("DeepSeek V4.1 Flash 1215".into());
    assert!(check_limits(&loopback_run, &loopback_limits).is_err());

    // Exact returned model ID against RETURNED and exact agreement with SSE.
    let one = |m: &str| BTreeSet::from([m.to_owned()]);
    assert!(check_returned_model(true, Some(RETURNED[0]), &one(RETURNED[0])).is_ok());
    assert!(check_returned_model(true, Some(RETURNED[1]), &one(RETURNED[1])).is_ok());
    assert!(
        check_returned_model(
            true,
            Some("deepseek-v4.1-flash-9999"),
            &one("deepseek-v4.1-flash-9999")
        )
        .is_err()
    );
    assert!(check_returned_model(true, Some(RETURNED[0]), &one(RETURNED[1])).is_err());
    assert!(
        check_returned_model(
            true,
            Some(RETURNED[0]),
            &BTreeSet::from([RETURNED[0].into(), RETURNED[1].into()])
        )
        .is_err()
    );
    assert!(check_returned_model(true, None, &BTreeSet::new()).is_err());
    assert!(check_returned_model(false, None, &BTreeSet::new()).is_ok());
    assert!(check_returned_model(false, Some(RETURNED[0]), &one(RETURNED[0])).is_ok());
    assert!(
        check_returned_model(
            false,
            Some("deepseek-v4.1-flash-9999"),
            &one("deepseek-v4.1-flash-9999")
        )
        .is_err()
    );
    assert!(check_returned_model(false, Some(RETURNED[0]), &BTreeSet::new()).is_err());
    assert!(check_returned_model(false, None, &one(RETURNED[0])).is_err());

    // Reasoning detection matches production Transmission::unexpected_reasoning.
    let empty_reasoning = format!(
        "{}data: [DONE]\n\n",
        frame(
            json!({"choices":[{"index":0,"delta":{"reasoning_content":""},"finish_reason":"stop"}]})
        )
    );
    assert!(
        !parse_sse(empty_reasoning.as_bytes())
            .expect("empty reasoning")
            .reasoning
    );
    let text_reasoning = format!(
        "{}data: [DONE]\n\n",
        frame(json!({"choices":[{"index":0,"delta":{"reasoning":"step"},"finish_reason":"stop"}]}))
    );
    assert!(
        parse_sse(text_reasoning.as_bytes())
            .expect("reasoning field")
            .reasoning
    );
    let token_reasoning = format!(
        "{}data: [DONE]\n\n",
        frame(json!({"choices":[],"usage":{"completion_tokens_details":{"reasoning_tokens":2}}}))
    );
    assert!(
        parse_sse(token_reasoning.as_bytes())
            .expect("reasoning tokens")
            .reasoning
    );
}
