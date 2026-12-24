//! WP04 test support, independent of the product API, shared by WP05 lane `c`.
//!
//! Covers WP04 cases.en.md §1 (sample S and frozen expectations), §5 (private
//! per-attempt evidence) and the §2/§4 SIGKILL child protocol. No production
//! types appear here. This module has no #[test] of its own; every test lives
//! in `tests/unit/tests.rs` and is a frozen case. WP05 cases (`wp05_*` paths,
//! `_wp05` names) get `"wp": "WP05"` and the WP05 cases §2 expectations; the
//! environment variable names and SIGKILL protocol stay shared. WP06 cases
//! (`wp06_*` paths, `_wp06` names) get `"wp": "WP06"` and record their
//! per-case expectations in `wp06_expectations.json`.
//!
//! Environment variables (all optional):
//! - `WP04_TEST_ROOT`: an existing absolute directory for per-attempt
//!   workspaces. Default: the OS temp dir.
//! - `WP04_EVIDENCE_DIR`: an absolute directory for persisted private evidence
//!   at `<candidate>/<run>/<test_name>/<attempt>/`. When unset, evidence is
//!   written inside the workspace and deleted with it (the CI default).
//! - `WP04_CANDIDATE`, `WP04_RUN`: path labels. Defaults: `uncommitted` and
//!   `run-<unix secs>-<pid>`.
//! - `WP04_CUTOFF_SECS`: the observation cutoff, declared in `start.json`
//!   before the attempt runs. Default: 120. Expiry is UNKNOWN and never
//!   establishes noncommit.
//!
//! Unix only (macOS, Linux): kills are verified as signal 9.
#![allow(dead_code)]

use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const ENV_TEST_ROOT: &str = "WP04_TEST_ROOT";
pub const ENV_EVIDENCE_DIR: &str = "WP04_EVIDENCE_DIR";
pub const ENV_CANDIDATE: &str = "WP04_CANDIDATE";
pub const ENV_RUN: &str = "WP04_RUN";
pub const ENV_CUTOFF_SECS: &str = "WP04_CUTOFF_SECS";
const ENV_CHILD_TEST: &str = "WP04_CHILD_TEST";
const ENV_CHILD_CUT: &str = "WP04_CHILD_CUT";
const ENV_CHILD_DIR: &str = "WP04_CHILD_DIR";
const ENV_CHILD_TOKEN: &str = "WP04_CHILD_TOKEN";
const WITNESS_PREFIX: &[u8] = b"WP04-CUT-HIT ";
const SIGKILL: i32 = 9;
/// Exit code of a parked child whose parent vanished (stdin EOF). Never a kill.
const PARENT_GONE_EXIT: i32 = 86;

// ---------------------------------------------------------------- §1 sample S

pub const T_LEN: usize = 600;
pub const X_LEN: usize = 1_048_576;
pub const U_LEN: usize = 64;
/// "中", T[254..257).
pub const HAN: [u8; 3] = [0xE4, 0xB8, 0xAD];
/// Frozen slices of T: [0,254), [254,257), [254,510), [510,600).
pub const SLICES: [(usize, usize); 4] = [(0, 254), (254, 257), (254, 510), (510, 600)];
/// SHA-256 known answers (FIPS 180-2) that check the digest function itself.
const SHA256_EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const SHA256_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

pub struct Sample {
    /// T, 600 bytes, valid UTF-8.
    pub t: Vec<u8>,
    /// T′: T with T[0] = 0x7A.
    pub t_prime: Vec<u8>,
    /// X, 1 MiB, X[i] = (7i+3) mod 256.
    pub x: Vec<u8>,
    /// u, 64 bytes repeating "0123456789".
    pub u: Vec<u8>,
}

/// Sample S, built once and checked against the golden values before first use.
pub fn sample() -> &'static Sample {
    static S: OnceLock<Sample> = OnceLock::new();
    S.get_or_init(build_checked)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// The construction given by the §1 formulas.
fn build_by_formula() -> Sample {
    let mut t = Vec::with_capacity(T_LEN);
    t.extend((0..254).map(|i| 0x61 + (i % 26) as u8));
    t.extend_from_slice(&HAN);
    t.extend((0..343).map(|j| 0x41 + (j % 26) as u8));
    let mut t_prime = t.clone();
    t_prime[0] = 0x7A;
    let x = (0..X_LEN).map(|i| ((7 * i + 3) % 256) as u8).collect();
    let u = (0..U_LEN).map(|i| b"0123456789"[i % 10]).collect();
    Sample { t, t_prime, x, u }
}

/// An independent second construction from literals and a recurrence.
fn build_by_literals() -> Sample {
    const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
    const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    // 254 = 26*9 + 20, 343 = 26*13 + 5.
    let t = format!(
        "{}{}中{}{}",
        LOWER.repeat(9),
        &LOWER[..20],
        UPPER.repeat(13),
        &UPPER[..5]
    );
    let t_prime = format!("z{}", &t[1..]);
    let mut x = Vec::with_capacity(X_LEN);
    let mut b: u8 = 3;
    for _ in 0..X_LEN {
        x.push(b);
        b = b.wrapping_add(7);
    }
    let u = format!("{}0123", "0123456789".repeat(6));
    Sample {
        t: t.into_bytes(),
        t_prime: t_prime.into_bytes(),
        x,
        u: u.into_bytes(),
    }
}

fn build_checked() -> Sample {
    assert_eq!(sha256_hex(b""), SHA256_EMPTY, "sha256 known answer (empty)");
    assert_eq!(sha256_hex(b"abc"), SHA256_ABC, "sha256 known answer (abc)");
    let s = build_by_formula();
    let l = build_by_literals();
    for (name, a, b) in [
        ("T", &s.t, &l.t),
        ("T'", &s.t_prime, &l.t_prime),
        ("X", &s.x, &l.x),
        ("u", &s.u, &l.u),
    ] {
        assert!(a == b, "{name}: formula and literal constructions differ");
    }
    // Precomputed lengths and golden bytes, worked out by hand from §1.
    assert_eq!(
        (s.t.len(), s.t_prime.len(), s.x.len(), s.u.len()),
        (T_LEN, T_LEN, X_LEN, U_LEN)
    );
    let lens: Vec<usize> = SLICES.iter().map(|(a, b)| b - a).collect();
    assert_eq!(lens, [254usize, 3, 256, 90]);
    assert_eq!(
        (s.t[0], s.t[253], &s.t[254..257], s.t[257], s.t[599]),
        (b'a', b't', &HAN[..], b'A', b'E')
    );
    assert_eq!(
        [s.x[0], s.x[1], s.x[255], s.x[256], s.x[X_LEN - 1]],
        [3u8, 10, 252, 3, 252]
    );
    assert!(std::str::from_utf8(&s.t).is_ok() && std::str::from_utf8(&s.t_prime).is_ok());
    let diffs: Vec<usize> = (0..T_LEN).filter(|&i| s.t[i] != s.t_prime[i]).collect();
    assert_eq!(
        (diffs, s.t_prime[0]),
        (vec![0], 0x7A),
        "T' differs from T only at byte 0"
    );
    assert!(
        s.u.iter().all(|b| !s.t.contains(b)),
        "u shares bytes with T"
    );
    assert!(
        !s.x.windows(U_LEN).any(|w| w == &s.u[..]),
        "u occurs inside X"
    );
    s
}

/// Lengths and SHA-256 of T, T′, X, u and the frozen slices of T. Each attempt
/// stores this in `expectations.json` before running.
pub fn frozen_expectations() -> Value {
    let s = sample();
    let mut m = serde_json::Map::new();
    let mut put = |k: String, b: &[u8]| {
        m.insert(k, json!({ "len": b.len(), "sha256": sha256_hex(b) }));
    };
    put("T".into(), &s.t);
    put("T_prime".into(), &s.t_prime);
    put("X".into(), &s.x);
    put("u".into(), &s.u);
    for (a, b) in SLICES {
        put(format!("T[{a},{b})"), &s.t[a..b]);
    }
    Value::Object(m)
}

// ------------------------------------------------- work package of an attempt

/// The work package that owns an attempt. Read from `Meta::path`: WP05 cases
/// use `wp05_*` paths (`tests_call.rs` `wp05_k0`, `call_controlled/recover.rs`
/// `wp05_path2`), WP06 cases use `wp06_*` paths (`wp06/recovery.rs`
/// `wp06_l4`). Every other path is a WP04 case, and its index and
/// expectations stay byte-for-byte as before.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Package {
    Wp04,
    Wp05,
    Wp06,
}

impl Package {
    /// Fails if the path and the `_wp05` / `_wp06` test-name suffix disagree,
    /// so a WP05 or WP06 case can never be filed under another package (and
    /// the reverse).
    fn of(meta: &Meta, test_name: &str) -> Package {
        let pkg = if meta.path.starts_with("wp05_") {
            Package::Wp05
        } else if meta.path.starts_with("wp06_") {
            Package::Wp06
        } else {
            Package::Wp04
        };
        for (p, suffix) in [(Package::Wp05, "_wp05"), (Package::Wp06, "_wp06")] {
            assert_eq!(
                pkg == p,
                test_name.ends_with(suffix),
                "{test_name}: path {:?} and the {suffix} name suffix disagree on the work package",
                meta.path
            );
        }
        pkg
    }

    fn label(self) -> &'static str {
        match self {
            Package::Wp04 => "WP04",
            Package::Wp05 => "WP05",
            Package::Wp06 => "WP06",
        }
    }

    fn expectations(self) -> Value {
        match self {
            Package::Wp04 => frozen_expectations(),
            Package::Wp05 => wp05_expectations(),
            Package::Wp06 => wp06_expectations(),
        }
    }
}

/// WP06 package-level frozen values. Sample S and the WP05 texts do not
/// apply. Each WP06 case stores its own frozen per-case expectations in
/// `wp06_expectations.json` before it runs; this file only names the source.
pub fn wp06_expectations() -> Value {
    json!({
        "source": "docs/fix/2026-12-24-issue16-wp06/cases.zh-CN.md @ b9b061b",
        "lane": "c",
        "endpoint": "loopback",
        "model": "deepseek-v4.1-flash",
        "per_case": "wp06_expectations.json",
        "credential": "excluded",
    })
}

/// WP05 lane `c` frozen values (docs/fix/2026-12-23-issue14-wp05/cases.zh-CN.md
/// §2 at 76b9bc4). Texts are those in `call_controlled/fixture.rs` and
/// `receiver.rs`, recorded as length and SHA-256 only. Sample S does not apply.
/// The controlled credential is never recorded.
const WP05_TEXTS: [(&str, &str); 9] = [
    ("history_0", "history question one"),
    ("history_1", "history answer one"),
    ("history_2", "history question two"),
    ("history_3", "history answer two"),
    ("current", "current short question"),
    ("current_u", "independent work question"),
    ("rules", "Answer in one short sentence."),
    ("trusted", "Host state: controlled trial, no tools."),
    ("output", "MK-OUT-1 controlled answer"),
];
const WP05_MODEL: &str = "deepseek-v4.1-flash";
const WP05_T0_MS: u64 = 1_900_000_000_000;

/// Each WP05 attempt stores this in `expectations.json` before running.
pub fn wp05_expectations() -> Value {
    // cases §2 budget: W=16384, I=14000, O=2048, R=0, G=S=512.
    let (w, i, o, r, g, s) = (16_384u64, 14_000u64, 2_048u64, 0u64, 512u64, 512u64);
    let u = i.min(w - o - r) - g - s;
    assert_eq!(u, 12_976, "cases §2 usable input U");
    let mut texts = serde_json::Map::new();
    for (k, v) in WP05_TEXTS {
        texts.insert(
            k.into(),
            json!({ "len": v.len(), "sha256": sha256_hex(v.as_bytes()) }),
        );
    }
    json!({
        "source": "docs/fix/2026-12-23-issue14-wp05/cases.zh-CN.md §2 @ 76b9bc4",
        "lane": "c",
        "endpoint": "loopback",
        "model": WP05_MODEL,
        "texts": texts,
        "clock_ms": {
            "t0": WP05_T0_MS,
            "deadline": WP05_T0_MS + 1_000,
            "capability_valid_until": WP05_T0_MS + 3_600_000,
        },
        "attempts": { "retry_limit": 1, "max_sends": 2, "credit": 2, "timeout_ms": 1_000 },
        "budget": { "W": w, "I": i, "O": o, "R": r, "G": g, "S": s, "U": u },
        "credential": "excluded",
    })
}

// ------------------------------------------------------------ pure checks

/// Byte equality. The error reports lengths and digests, never raw content.
pub fn bytes_eq(label: &str, got: &[u8], want: &[u8]) -> Result<(), String> {
    if got == want {
        return Ok(());
    }
    Err(format!(
        "{label}: got len {} sha256 {}, want len {} sha256 {}",
        got.len(),
        sha256_hex(got),
        want.len(),
        sha256_hex(want)
    ))
}

/// §8 item 3: `(offset, bytes)` pages in read order must tile [0, len) with no
/// gap or overlap, and the union must match `expected` byte for byte.
pub fn pages_union<B: AsRef<[u8]>>(pages: &[(u64, B)], expected: &[u8]) -> Result<(), String> {
    let mut next = 0u64;
    let mut all = Vec::with_capacity(expected.len());
    for (i, (off, bytes)) in pages.iter().enumerate() {
        if *off != next {
            return Err(format!(
                "page {i} starts at {off}, expected {next} (gap or overlap)"
            ));
        }
        next += bytes.as_ref().len() as u64;
        all.extend_from_slice(bytes.as_ref());
    }
    bytes_eq("page union", &all, expected)
}

/// Compares Σ snapshots, which are JSON objects keyed by component, ignoring
/// `except` (for example the grant revision after a grant change). The error
/// names the keys that differ.
pub fn sigma_diff(before: &Value, after: &Value, except: &[&str]) -> Result<(), String> {
    let (Some(b), Some(a)) = (before.as_object(), after.as_object()) else {
        return Err("Σ snapshots must be JSON objects".into());
    };
    let mut diff: Vec<&str> = b
        .keys()
        .chain(a.keys())
        .map(String::as_str)
        .filter(|k| !except.contains(k) && b.get(*k) != a.get(*k))
        .collect();
    diff.sort_unstable();
    diff.dedup();
    if diff.is_empty() {
        Ok(())
    } else {
        Err(format!("Σ changed in {diff:?}"))
    }
}

/// Writes a secret, such as credentials, to a new 0600 file. Use a path in the
/// workspace, outside the evidence tree, and never log its contents.
pub fn write_secret(path: &Path, bytes: &[u8]) {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut f| f.write_all(bytes))
        .unwrap_or_else(|e| panic!("write secret {}: {e}", path.display()));
}

/// Like `write_secret`, then fsyncs the file and its directory before
/// returning. Used by a caller witness that must exist before a SIGKILL.
pub fn write_durable(path: &Path, bytes: &[u8]) {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .and_then(|()| match path.parent() {
            Some(d) => fs::File::open(d)?.sync_all(),
            None => Ok(()),
        })
        .unwrap_or_else(|e| panic!("write durable {}: {e}", path.display()));
}

// ------------------------------------------------------- §5 evidence attempt

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Outcome {
    Pass,
    Fail,
    Unknown,
    NotTested,
}

/// Per-run index labels (system-tests item 4).
pub struct Meta {
    pub path: &'static str,
    pub variant: &'static str,
    pub family_row: &'static str,
    /// For example `normal` or `fixture`.
    pub profile: &'static str,
}

/// One test attempt: a fresh private workspace plus a private evidence directory.
/// Drop writes `index.json` with the disposition, before the workspace is removed.
pub struct Attempt {
    test_name: String,
    number: u32,
    evidence: PathBuf,
    meta: Meta,
    package: Package,
    cutoff: Duration,
    seq: Cell<u32>,
    stopped_unknown: Cell<bool>,
    files: RefCell<Vec<String>>,
    outcomes: RefCell<Vec<Outcome>>,
    workspace: tempfile::TempDir,
}

impl Attempt {
    pub fn new(test_name: &str, meta: Meta) -> Attempt {
        assert!(
            std::env::var_os(ENV_CHILD_TEST).is_none(),
            "Attempt::new inside a SIGKILL child"
        );
        let package = Package::of(&meta, test_name);
        let root = match env_abs(ENV_TEST_ROOT) {
            Some(p) => {
                assert!(p.is_dir(), "{ENV_TEST_ROOT} must be an existing directory");
                p
            }
            None => std::env::temp_dir(),
        };
        let workspace = tempfile::Builder::new()
            .prefix("wp04-")
            .tempdir_in(&root)
            .unwrap_or_else(|e| panic!("create workspace under {}: {e}", root.display()));
        let base = match env_abs(ENV_EVIDENCE_DIR) {
            Some(dir) => dir
                .join(component(&candidate()))
                .join(component(run_id()))
                .join(component(test_name)),
            None => workspace.path().join("evidence").join(component(test_name)),
        };
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&base)
            .expect("create evidence base");
        let mut number = 1;
        let evidence = loop {
            let p = base.join(format!("{number:03}"));
            match fs::DirBuilder::new().mode(0o700).create(&p) {
                Ok(()) => break p,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => number += 1,
                Err(e) => panic!("create attempt dir {}: {e}", p.display()),
            }
        };
        let cutoff = Duration::from_secs(
            std::env::var(ENV_CUTOFF_SECS)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(120),
        );
        let att = Attempt {
            test_name: test_name.to_string(),
            number,
            evidence,
            meta,
            package,
            cutoff,
            seq: Cell::new(0),
            stopped_unknown: Cell::new(false),
            files: RefCell::new(Vec::new()),
            outcomes: RefCell::new(Vec::new()),
            workspace,
        };
        att.record_json("start.json", &att.header());
        att.record_json("expectations.json", &package.expectations());
        att
    }

    pub fn test_name(&self) -> &str {
        &self.test_name
    }

    /// A new, empty private directory in this attempt's workspace. Use one per copy.
    pub fn fresh_dir(&self, label: &str) -> PathBuf {
        let p = self.workspace.path().join(component(label));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&p)
            .unwrap_or_else(|e| panic!("fresh dir {label}: {e}"));
        p
    }

    pub fn record_json<T: Serialize + ?Sized>(&self, name: &str, value: &T) {
        let bytes = serde_json::to_vec_pretty(value).expect("serialize evidence");
        self.write_file(name, &bytes);
    }

    /// Private byte capture plus a `digests.jsonl` line with its length and SHA-256.
    pub fn capture_bytes(&self, name: &str, bytes: &[u8]) {
        self.write_file(&format!("{}.bin", component(name)), bytes);
        self.append_jsonl(
            "digests.jsonl",
            &json!({ "name": name, "len": bytes.len(), "sha256": sha256_hex(bytes) }),
        );
    }

    /// Appends an ordered event, such as a cut-hit, a Σ label, a lookup result
    /// or FX-07–09 observations, to `events.jsonl`.
    pub fn note(&self, kind: &str, data: Value) {
        let seq = self.next_seq();
        self.append_jsonl(
            "events.jsonl",
            &json!({ "seq": seq, "kind": kind, "data": data }),
        );
    }

    /// Records PASS, or FAIL with the first error, then panics on FAIL.
    pub fn check(&self, id: &str, result: Result<(), String>) {
        match result {
            Ok(()) => self.outcome(id, Outcome::Pass, ""),
            Err(msg) => self.fail(id, &msg),
        }
    }

    pub fn fail(&self, id: &str, msg: &str) -> ! {
        self.outcome(id, Outcome::Fail, msg);
        self.first_error(&format!("{id}: {msg}"));
        panic!("{id}: {msg}");
    }

    /// Evidence is insufficient but the attempt can continue (for example an
    /// optional witness that cannot be read).
    pub fn unknown(&self, id: &str, why: &str) {
        self.outcome(id, Outcome::Unknown, why);
    }

    /// Evidence is insufficient and the attempt cannot continue (for example the
    /// cutoff expired). The disposition stays UNKNOWN; the test still fails.
    pub fn stop_unknown(&self, id: &str, why: &str) -> ! {
        self.outcome(id, Outcome::Unknown, why);
        self.stopped_unknown.set(true);
        self.first_error(&format!("{id}: UNKNOWN: {why}"));
        panic!("{id}: UNKNOWN: {why}");
    }

    pub fn not_tested(&self, id: &str, why: &str) {
        self.outcome(id, Outcome::NotTested, why);
    }

    /// Runs the case body and keeps a panic message as the first error.
    pub fn guard<R>(&self, f: impl FnOnce() -> R) -> R {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
            Ok(r) => r,
            Err(p) => {
                let msg = p
                    .downcast_ref::<&str>()
                    .map(|s| s.to_string())
                    .or_else(|| p.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "non-string panic".into());
                self.first_error(&msg);
                std::panic::resume_unwind(p)
            }
        }
    }

    fn header(&self) -> Value {
        let mut args = std::env::args();
        let exe = args.next().map(|a| {
            Path::new(&a)
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
        });
        json!({
            "wp": self.package.label(),
            "path": self.meta.path,
            "variant": self.meta.variant,
            "profile": self.meta.profile,
            "dependency": "controlled",
            "test_name": self.test_name,
            "family_row": self.meta.family_row,
            "candidate": candidate(),
            "command": { "exe": exe.flatten(), "args": args.collect::<Vec<_>>() },
            "run": run_id(),
            "attempt": self.number,
            "cutoff_secs": self.cutoff.as_secs(),
            "evidence_persisted": env_abs(ENV_EVIDENCE_DIR).is_some(),
        })
    }

    fn outcome(&self, id: &str, o: Outcome, detail: &str) {
        self.outcomes.borrow_mut().push(o);
        self.append_jsonl(
            "assertions.jsonl",
            &json!({ "id": id, "outcome": o, "detail": detail }),
        );
    }

    /// Keeps only the first error. Never panics, so Drop can call it safely.
    fn first_error(&self, msg: &str) {
        let p = self.evidence.join("first_error.txt");
        if let Ok(mut f) = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(p)
        {
            let _ = writeln!(f, "{msg}");
            self.add_file("first_error.txt");
        }
    }

    fn next_seq(&self) -> u32 {
        let n = self.seq.get() + 1;
        self.seq.set(n);
        n
    }

    fn add_file(&self, name: &str) {
        let mut f = self.files.borrow_mut();
        if !f.iter().any(|x| x == name) {
            f.push(name.to_string());
        }
    }

    fn write_file(&self, name: &str, bytes: &[u8]) {
        let name = component(name);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(self.evidence.join(&name))
            .and_then(|mut f| f.write_all(bytes))
            .unwrap_or_else(|e| panic!("write evidence {name}: {e}"));
        self.add_file(&name);
    }

    fn append_jsonl(&self, name: &str, v: &Value) {
        OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(self.evidence.join(name))
            .and_then(|mut f| writeln!(f, "{v}"))
            .unwrap_or_else(|e| panic!("append evidence {name}: {e}"));
        self.add_file(name);
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        let panicking = thread::panicking();
        if panicking {
            self.first_error("panic (message not captured; wrap the body in Attempt::guard)");
        }
        let has = |x: Outcome| self.outcomes.borrow().contains(&x);
        let disposition = if has(Outcome::Fail) {
            "FAIL"
        } else if self.stopped_unknown.get() {
            "UNKNOWN"
        } else if panicking {
            "FAIL"
        } else if has(Outcome::Unknown) {
            "UNKNOWN"
        } else if has(Outcome::Pass) {
            "PASS"
        } else {
            "NOT_TESTED"
        };
        // Redacted index: labels and file names only, never content.
        let mut index = self.header();
        index["evidence"] = json!(self.files.borrow().clone());
        index["disposition"] = json!(disposition);
        if let Ok(bytes) = serde_json::to_vec_pretty(&index) {
            let p = self.evidence.join("index.json");
            if let Ok(mut f) = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(p)
            {
                let _ = f.write_all(&bytes);
            }
        }
    }
}

// --------------------------------------------------- §2/§4 SIGKILL children

/// Strips the crate name from `module_path!()` to give the libtest name
/// `tests::...::fn_name` that `--exact` expects.
pub fn libtest_name(module_path: &str, fn_name: &str) -> String {
    match module_path.split_once("::") {
        Some((_, rest)) => format!("{rest}::{fn_name}"),
        None => fn_name.to_string(),
    }
}

/// Child side. `Some` only inside a child that `run_child_and_kill` spawned for
/// this test. The test then drives the real production path in `dir`, and its
/// cfg(test) cut callback calls `hit_and_park` when `cut` is reached.
pub struct ChildCtx {
    pub cut: String,
    pub dir: PathBuf,
    test: String,
    token: String,
}

impl ChildCtx {
    pub fn from_env(libtest_name: &str) -> Option<ChildCtx> {
        let test = std::env::var(ENV_CHILD_TEST).ok()?;
        assert_eq!(test, libtest_name, "SIGKILL child routed to the wrong test");
        let get =
            |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("SIGKILL child missing {k}"));
        Some(ChildCtx {
            cut: get(ENV_CHILD_CUT),
            dir: PathBuf::from(get(ENV_CHILD_DIR)),
            test,
            token: get(ENV_CHILD_TOKEN),
        })
    }

    /// Emits the cut-hit witness, then blocks without returning to production
    /// until SIGKILL. If the parent goes away (stdin EOF), the child exits
    /// instead of becoming an orphan.
    pub fn hit_and_park(&self, detail: Value) -> ! {
        let w = json!({ "token": self.token, "cut": self.cut, "test": self.test, "pid": std::process::id(), "detail": detail });
        {
            // Writes to the fd directly, bypassing libtest capture. The leading
            // newline keeps the witness off libtest's "test ... " line.
            let mut out = io::stdout().lock();
            let _ = out.write_all(b"\n");
            let _ = out.write_all(WITNESS_PREFIX);
            let _ = writeln!(out, "{w}");
            let _ = out.flush();
        }
        let mut buf = [0u8; 64];
        let mut stdin = io::stdin().lock();
        loop {
            match stdin.read(&mut buf) {
                Ok(0) => std::process::exit(PARENT_GONE_EXIT),
                Err(e) if e.kind() != io::ErrorKind::Interrupted => {
                    std::process::exit(PARENT_GONE_EXIT)
                }
                _ => {}
            }
        }
    }
}

pub struct KillReport {
    /// The verified cut-hit witness, including the child's `detail`.
    pub witness: Value,
    pub signal: Option<i32>,
}

/// Parent side. Spawns `current_exe <libtest_name> --exact`, waits up to the
/// declared cutoff for that child's cut-hit witness (no sleeps), confirms that
/// the child is still parked, `Child::kill`s it (SIGKILL), reaps it and checks
/// for signal 9. A failure or expiry kills and reaps the child before
/// panicking, so no orphan is left. Cut-hit, exit status and the raw child
/// stdout and stderr go to private evidence.
///
/// The domain in `dir` must not be open in this process. Cold open after the
/// kill in this (new) process with a fresh authenticated handle.
pub fn run_child_and_kill(att: &Attempt, libtest_name: &str, cut: &str, dir: &Path) -> KillReport {
    assert!(
        std::env::var_os(ENV_CHILD_TEST).is_none(),
        "nested SIGKILL child"
    );
    let n = att.next_seq();
    let token = unique_token();
    let exe = std::env::current_exe().expect("current_exe");
    let args = [libtest_name, "--exact", "--nocapture", "--test-threads=1"];
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .env(ENV_CHILD_TEST, libtest_name)
        .env(ENV_CHILD_CUT, cut)
        .env(ENV_CHILD_DIR, dir)
        .env(ENV_CHILD_TOKEN, &token)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    att.note(
        "child_spawn",
        json!({ "child": n, "args": args, "cut": cut, "cutoff_secs": att.cutoff.as_secs() }),
    );

    let mut child = cmd
        .spawn()
        .unwrap_or_else(|e| att.fail("child_spawn", &e.to_string()));
    let stdout = child.stdout.take().expect("child stdout");
    let mut stderr = child.stderr.take().expect("child stderr");
    let stdin = child.stdin.take();
    let mut guard = ChildGuard {
        child,
        _stdin: stdin,
        reaped: false,
    };

    let (tx, rx) = mpsc::channel::<Option<String>>();
    let out_t = thread::spawn(move || {
        let mut r = BufReader::new(stdout);
        let (mut all, mut line, mut sent) = (Vec::new(), Vec::new(), false);
        loop {
            line.clear();
            match r.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => all.extend_from_slice(&line),
            }
            if !sent
                && let Some(i) = line
                    .windows(WITNESS_PREFIX.len())
                    .position(|w| w == WITNESS_PREFIX)
            {
                sent = true;
                let rest = String::from_utf8_lossy(&line[i + WITNESS_PREFIX.len()..])
                    .trim_end()
                    .to_string();
                let _ = tx.send(Some(rest));
            }
        }
        let _ = tx.send(None);
        all
    });
    let err_t = thread::spawn(move || {
        let mut v = Vec::new();
        let _ = stderr.read_to_end(&mut v);
        v
    });
    let threads = (out_t, err_t);

    let line = match rx.recv_timeout(att.cutoff) {
        Ok(Some(l)) => l,
        Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => child_failed(
            att,
            n,
            guard,
            threads,
            false,
            "child exited before cut-hit".into(),
        ),
        Err(mpsc::RecvTimeoutError::Timeout) => child_failed(
            att,
            n,
            guard,
            threads,
            true,
            "observation cutoff expired before cut-hit".into(),
        ),
    };
    let witness: Value = match serde_json::from_str(&line) {
        Ok(v) => v,
        Err(e) => child_failed(
            att,
            n,
            guard,
            threads,
            false,
            format!("malformed cut-hit witness: {e}"),
        ),
    };
    let expect = [
        ("token", json!(token)),
        ("cut", json!(cut)),
        ("test", json!(libtest_name)),
        ("pid", json!(guard.child.id())),
    ];
    if let Some((k, _)) = expect.iter().find(|(k, v)| witness.get(*k) != Some(v)) {
        let msg = format!("cut-hit witness field {k} does not match this spawn");
        child_failed(att, n, guard, threads, false, msg);
    }
    att.note("cut_hit", witness.clone());
    match guard.child.try_wait() {
        Ok(None) => {}
        other => {
            let msg = format!("child not parked at kill time: {other:?}");
            child_failed(att, n, guard, threads, false, msg)
        }
    }
    if let Err(e) = guard.child.kill() {
        child_failed(att, n, guard, threads, false, format!("Child::kill: {e}"));
    }
    let status = reap(att, n, guard, threads);
    let signal = status.as_ref().ok().and_then(|s| s.signal());
    att.check(
        "child_sigkill",
        match &status {
            Ok(s) if s.signal() == Some(SIGKILL) && s.code().is_none() => Ok(()),
            other => Err(format!("expected termination by signal 9, got {other:?}")),
        },
    );
    KillReport { witness, signal }
}

/// Kills and reaps the child if it is still unreaped, so a panic between spawn
/// and kill leaves no orphan. stdin closes last.
struct ChildGuard {
    child: Child,
    _stdin: Option<ChildStdin>,
    reaped: bool,
}

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

type Pipes = (JoinHandle<Vec<u8>>, JoinHandle<Vec<u8>>);

/// Kill (idempotent), wait, join the pipe readers and store the private raw output.
fn reap(att: &Attempt, n: u32, mut g: ChildGuard, (out_t, err_t): Pipes) -> io::Result<ExitStatus> {
    let _ = g.child.kill();
    let status = g.child.wait();
    g.reaped = true;
    drop(g);
    att.write_file(
        &format!("child-{n}.stdout"),
        &out_t.join().unwrap_or_default(),
    );
    att.write_file(
        &format!("child-{n}.stderr"),
        &err_t.join().unwrap_or_default(),
    );
    let exit = match &status {
        Ok(s) => {
            json!({ "status": s.to_string(), "code": s.code(), "signal": s.signal(), "core_dumped": s.core_dumped() })
        }
        Err(e) => json!({ "wait_error": e.to_string() }),
    };
    att.record_json(&format!("child-{n}-exit.json"), &exit);
    status
}

fn child_failed(
    att: &Attempt,
    n: u32,
    g: ChildGuard,
    pipes: Pipes,
    unknown: bool,
    msg: String,
) -> ! {
    let _ = reap(att, n, g, pipes);
    if unknown {
        att.stop_unknown("cut_hit", &msg)
    } else {
        att.fail("cut_hit", &msg)
    }
}

// ------------------------------------------------------------------ private

fn env_abs(name: &str) -> Option<PathBuf> {
    let v = std::env::var_os(name).filter(|v| !v.is_empty())?;
    let p = PathBuf::from(v);
    assert!(p.is_absolute(), "{name} must be an absolute path");
    Some(p)
}

fn candidate() -> String {
    std::env::var(ENV_CANDIDATE)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "uncommitted".into())
}

fn run_id() -> &'static str {
    static RUN: OnceLock<String> = OnceLock::new();
    RUN.get_or_init(|| {
        std::env::var(ENV_RUN)
            .ok()
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| {
                let secs = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                format!("run-{secs}-{}", std::process::id())
            })
    })
}

fn unique_token() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!(
        "{}-{nanos}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}

/// A single safe path component: [A-Za-z0-9._-], never "." or "..".
fn component(s: &str) -> String {
    let c: String = s
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || "._-".contains(ch) {
                ch
            } else {
                '_'
            }
        })
        .collect();
    assert!(
        !c.is_empty() && c != "." && c != "..",
        "invalid path label {s:?}"
    );
    c
}
