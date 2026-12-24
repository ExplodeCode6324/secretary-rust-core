//! WP04-A offline collection (a33–a34), online backup and verification
//! (a35–a39), and the A2+A1 `backup` system path.
//!
//! Each CSV test is named from the first 9 columns of `WP04-A.csv` (lowercase,
//! hyphens normalized to underscores). Every test uses its own disposable
//! domain under `WP04_TEST_ROOT` (or a private tempdir). No DB writes are
//! issued; rusqlite is used strictly read-only where cursor_key rotation is
//! verified.
//!
//! Honest gaps recorded explicitly:
//! - a33 `reader_active`: active `Handle` read blocks via `Directory::acquire`
//!   exclusive lock; offline `Store::collect` has no separate reader-table
//!   lock against an independent `Store::snapshot` reader.
//! - a34 `missing_reference_table`, a36 `foreign_key_error`, and inner-DB row
//!   deletion for a36 `missing_history` / `dangling_dependency`: direct DB
//!   mutation is prohibited, so inner-DB table/FK deletion without outer
//!   manifest/digest tampering is recorded as `NOT_TESTED`.
//! - a39 `attempted_write` / `attempted_timer` / `attempted_dispatch`: `Backup`
//!   exposes no write, timer, or dispatch API (static absence), paired with
//!   runtime proof that `Store::open` refuses the backup directory.
//!
//! WP06 S1 / cases E17 retargets the backup constants to v3 (`whole-v3`,
//! schema and decoder 3, user_version 3); refusing a real v2 backup is owned by
//! the WP06 tests (V1), not here.
//!
//! WP05 T01-10 / cases E15: only current backups open (`Manifest.schema_version`,
//! `decoder_version`, `format`, inner SQLite user_version = the constants below).
//! Former v1 controls use those constants; former `2`/`whole-v2`
//! counterexamples use `supported + 1`. `e15` rows refuse v1, mixed and
//! supported+1 packages on disposable copies, keep the refused copy byte-for-
//! byte, and reverify the pristine repository. Every domain here has no Call
//! records; Call-bearing transition backups are owned by another package.
//! Current `decoder.sql` and `FORMAT.txt` bytes are product-owned, so only their
//! exact-match refusal and the WP04 v1 bytes are pinned here. A package
//! written by the WP04 binary itself is not available (joint verification).

use crate::diagnostics::{StartMode, inspect_start};
use crate::log::{Entry, Span};
use crate::{
    Backup, Credentials, Error, Handle, Receipt, Recovery, SourceId, Status, Store, probe,
};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, SystemTime};

const C: &str = "c";
const C2: &str = "c2";
const C_U: &str = "c_u";
const DB: &str = "core.sqlite3";
const ACTIVE: &str = "active";
const T_LEN: usize = 600;
const ONE_TEXT: [i128; 6] = [1, 1, 1, 1, 1, 1];
/// WP06 single readable backup format v3 (plan S1, cases E17), replacing the
/// WP05 v2 values (cases E15). `BK_FORMAT_NEXT` is the deliberately invalid
/// next whole format, so it moves from "whole-v3" (now valid) to "whole-v4".
const BK_SCHEMA: u32 = 3;
const BK_DECODER: u32 = 3;
const BK_FORMAT: &str = "whole-v3";
const BK_FORMAT_NEXT: &str = "whole-v4";
const USER_VERSION: u32 = 3;
/// Exact WP04 v1 package artifacts (`src/backup.rs` at be9e327).
const V1_DECODER:&[u8]=b"SELECT e.event_seq,e.tx_seq,e.kind,r.source_id,r.role,r.digest,r.length FROM events e JOIN object_refs r USING(source_id) ORDER BY e.event_seq,r.role;";
const V1_FORMAT:&[u8]=b"WP04 v1. Open core.sqlite3 read-only. decoder.sql lists historical references. Each objects/<sha256> is one immutable binary or UTF-8 object. No activation, clock or network authority. Read content only with live authorization. Continuation signing keys are rotated in this copy.";

macro_rules! row {
    ($($(#[$m:meta])* $name:ident => $body:expr;)*) => {$(
        $(#[$m])*
        #[test]
        fn $name() {
            let n = stringify!($name);
            if child_entry(n) {
                return;
            }
            probe::observe(|_| {});
            probe::on_boundary(|_, _| {});
            run(n, $body);
        }
    )*};
}

fn run(n: &str, body: impl FnOnce(&str)) {
    body(n)
}

// ------------------------------------------------------------------ sample

fn t() -> &'static str {
    static T: OnceLock<String> = OnceLock::new();
    T.get_or_init(|| {
        let mut s: String = (0..254u8).map(|i| (b'a' + i % 26) as char).collect();
        s.push('中');
        s.extend((0..343u32).map(|j| (b'A' + (j % 26) as u8) as char));
        assert_eq!(
            (s.len(), &s.as_bytes()[254..257]),
            (T_LEN, &[0xE4, 0xB8, 0xAD][..])
        );
        s
    })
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
    &U.get_or_init(|| "0123456789".repeat(7))[..64]
}

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn sha_file(p: &Path) -> String {
    sha(&fs::read(p).unwrap_or_else(|e| panic!("read {}: {e}", p.display())))
}

fn flipped(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[0] ^= 0xFF;
    out
}

// ----------------------------------------------------------------- fixture

struct Fx {
    ws: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
}

fn workspace() -> tempfile::TempDir {
    let mut b = tempfile::Builder::new();
    b.prefix("wp04-backup-");
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => b.tempdir_in(root),
        None => b.tempdir(),
    }
    .expect("private workspace")
}

fn creds_path(dir: &Path) -> PathBuf {
    dir.with_extension("creds.json")
}

impl Fx {
    fn new() -> (Fx, Store) {
        let ws = workspace();
        let dir = ws.path().join("d");
        let (store, creds) = Store::create(&dir).expect("create");
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(creds_path(&dir))
            .and_then(|mut f| f.write_all(&serde_json::to_vec(&creds).unwrap()))
            .expect("credentials file");
        (Fx { ws, dir, creds }, store)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn obj(&self, digest: &str) -> PathBuf {
        self.dir.join("objects").join(digest)
    }

    fn open(&self) -> Store {
        Store::open(&self.dir).unwrap_or_else(|e| panic!("cold open: {e:?}"))
    }

    fn p<'s>(&self, store: &'s Store) -> Handle<'s> {
        store.authenticate(&self.creds.p).unwrap()
    }

    fn g<'s>(&self, store: &'s Store) -> Handle<'s> {
        store.authenticate(&self.creds.g).unwrap()
    }

    fn q<'s>(&self, store: &'s Store) -> Handle<'s> {
        store.authenticate(&self.creds.q).unwrap()
    }
}

fn deltas(b: &Status, a: &Status) -> [i128; 6] {
    let d = |x: u64, y: u64| y as i128 - x as i128;
    [
        d(b.tx_head, a.tx_head),
        d(b.event_head, a.event_head),
        d(b.events, a.events),
        d(b.receipts, a.receipts),
        d(b.sources, a.sources),
        d(b.references, a.references),
    ]
}

fn readback(n: &str, h: &Handle<'_>, r: &Receipt) {
    let p = h
        .read(&r.source_id, 0, T_LEN)
        .unwrap_or_else(|e| panic!("{n}: read: {e:?}"));
    assert!(p.done && p.bytes == t().as_bytes(), "{n}: T readback");
    let a = h
        .attachment(&r.source_id)
        .unwrap_or_else(|e| panic!("{n}: attachment: {e:?}"));
    assert!(a == x(), "{n}: X readback");
}

fn readback_u(n: &str, h: &Handle<'_>, src: &SourceId) {
    let p = h
        .read(src, 0, 64)
        .unwrap_or_else(|e| panic!("{n}: read u: {e:?}"));
    assert!(p.done && p.bytes == u().as_bytes(), "{n}: u readback");
}

fn write_ro(path: &Path, bytes: &[u8]) {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .and_then(|mut f| f.write_all(bytes))
        .unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o400)).unwrap();
}

fn rewrite_keep_mode(path: &Path, bytes: &[u8]) {
    let mode = fs::metadata(path).unwrap().permissions();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(path, bytes).unwrap();
    fs::set_permissions(path, mode).unwrap();
}

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    fs::set_permissions(dst, fs::Permissions::from_mode(0o700)).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&from).unwrap();
        if meta.is_dir() {
            copy_tree(&from, &to);
        } else {
            fs::copy(&from, &to).unwrap();
            fs::set_permissions(&to, meta.permissions()).unwrap();
        }
    }
}

fn clone_repo(repo: &Path, dst: &Path) -> (PathBuf, String) {
    let snap = fs::read_to_string(repo.join("current")).unwrap();
    fs::create_dir_all(dst).unwrap();
    fs::set_permissions(dst, fs::Permissions::from_mode(0o700)).unwrap();
    fs::copy(repo.join("current"), dst.join("current")).unwrap();
    fs::set_permissions(dst.join("current"), fs::Permissions::from_mode(0o400)).unwrap();
    copy_tree(&repo.join(&snap), &dst.join(&snap));
    (dst.join(&snap), snap)
}

fn emit_fx(n: &str, kind: &str, data: Value) {
    eprintln!("{}", json!({ "test": n, "kind": kind, "data": data }));
}

fn wait_past(target: SystemTime) {
    while SystemTime::now() < target {
        std::thread::sleep(Duration::from_millis(1));
    }
}

// --------------------------------------------------------- SIGKILL child

const ENV_CHILD: &str = "WP04_BK_CHILD";
const ENV_MODE: &str = "WP04_BK_MODE";
const ENV_DIR: &str = "WP04_BK_DIR";
const ENV_REPO: &str = "WP04_BK_REPO";
const ENV_CUT: &str = "WP04_BK_CUT";
const HIT: &str = "WP04-BK-HIT ";
const C_ORPHAN: &str = "c_orphan";
const ORPHAN_TEXT: &str = "orphan-text-payload";
const ORPHAN_BIN: &[u8] = b"orphan-binary-payload-bytes";

fn lib_name(n: &str) -> String {
    let m = module_path!();
    format!("{}::{n}", m.split_once("::").map_or(m, |p| p.1))
}

fn child_entry(n: &str) -> bool {
    let Ok(target) = std::env::var(ENV_CHILD) else {
        return false;
    };
    assert_eq!(target, lib_name(n), "child routed to wrong test");
    let mode = std::env::var(ENV_MODE).unwrap();
    let dir = PathBuf::from(std::env::var(ENV_DIR).unwrap());
    let cut = std::env::var(ENV_CUT).unwrap();
    let creds: Credentials = serde_json::from_slice(&fs::read(creds_path(&dir)).unwrap()).unwrap();
    let store = Store::open(&dir).expect("child open");
    if mode == "orphan" {
        let p = store.authenticate(&creds.p).unwrap();
        let at = cut.clone();
        let hits = Rc::new(Cell::new(0usize));
        let hits_cb = Rc::clone(&hits);
        probe::observe(move |stage| {
            if stage == at {
                let k = hits_cb.get() + 1;
                hits_cb.set(k);
                if k == 2 {
                    park(
                        "append",
                        stage,
                        Some(C_ORPHAN),
                        json!({
                            "occurrence": k,
                            "role": "attachment",
                            "text_digest": sha(ORPHAN_TEXT.as_bytes()),
                            "attachment_digest": sha(ORPHAN_BIN)
                        }),
                    );
                }
            }
        });
        let r = p.append(C_ORPHAN, ORPHAN_TEXT, Some(ORPHAN_BIN));
        probe::observe(|_| {});
        eprintln!(
            "orphan cut {cut} not reached (hits={}); ok={}",
            hits.get(),
            r.is_ok()
        );
        return true;
    }
    if mode == "backup" {
        let repo = PathBuf::from(std::env::var(ENV_REPO).unwrap());
        let prev_snapshot = fs::read_to_string(repo.join("current")).ok();
        let repo_name = repo
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("repo")
            .to_owned();
        let at = cut.clone();
        probe::observe(move |stage| {
            if stage == at {
                park(
                    "backup",
                    stage,
                    None,
                    json!({
                        "repo": repo_name,
                        "prev_snapshot": prev_snapshot
                    }),
                );
            }
        });
        let r = store.backup(&repo);
        probe::observe(|_| {});
        eprintln!("backup cut {cut} not reached; ok={}", r.is_ok());
        return true;
    }
    panic!("unknown child mode {mode}");
}

fn park(op: &str, stage: &str, key: Option<&str>, target: Value) -> ! {
    let w = json!({
        "pid": std::process::id(),
        "op": op,
        "stage": stage,
        "key": key,
        "target": target
    });
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "\n{HIT}{w}");
    let _ = out.flush();
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    std::process::exit(86)
}

fn cutoff() -> Duration {
    Duration::from_secs(
        std::env::var("WP04_CUTOFF_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(120),
    )
}

fn kill_child(n: &str, mode: &str, dir: &Path, repo: Option<&Path>, cut: &str) -> Value {
    let name = lib_name(n);
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(ENV_CHILD, &name)
        .env(ENV_MODE, mode)
        .env(ENV_DIR, dir)
        .env(ENV_CUT, cut)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(r) = repo {
        cmd.env(ENV_REPO, r);
    }
    let mut child = cmd.spawn().expect("spawn child");
    let stdin = child.stdin.take();
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(i) = line.find(HIT) {
                let _ = tx.send(line[i + HIT.len()..].to_owned());
            }
        }
    });
    let mut witness: Value = match rx.recv_timeout(cutoff()) {
        Ok(line) => serde_json::from_str(&line).expect("witness"),
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            drop(stdin);
            let mut err = String::new();
            let _ = child.stderr.take().unwrap().read_to_string(&mut err);
            panic!("{n}: no cut-hit at {cut} ({e:?}); child stderr: {err}");
        }
    };
    assert_eq!(witness["pid"], json!(child.id()), "{n}: witness pid");
    assert_eq!(witness["stage"], json!(cut), "{n}: witness stage");
    assert!(child.try_wait().unwrap().is_none(), "{n}: child not parked");
    child.kill().unwrap();
    let status = child.wait().unwrap();
    drop(stdin);
    assert_eq!(status.signal(), Some(9), "{n}: not SIGKILLed: {status:?}");
    if let Some(obj) = witness.as_object_mut() {
        obj.insert("signal".into(), json!(9));
    }
    emit_fx(n, "cut_hit", witness.clone());
    witness
}

/// Produce real orphan CAS files via SIGKILL after object publish, before COMMIT.
fn make_real_orphan(n: &str, fx: &Fx) -> (String, String, Value) {
    let w = kill_child(n, "orphan", &fx.dir, None, "after_publish");
    let d1 = sha(ORPHAN_TEXT.as_bytes());
    let d2 = sha(ORPHAN_BIN);
    assert_eq!(w["op"], json!("append"), "{n}: orphan cut op");
    assert_eq!(w["key"], json!(C_ORPHAN), "{n}: orphan actual business key");
    assert_eq!(
        w["target"]["occurrence"],
        json!(2),
        "{n}: orphan attachment occurrence"
    );
    assert_eq!(
        w["target"]["text_digest"],
        json!(d1),
        "{n}: orphan text digest"
    );
    assert_eq!(
        w["target"]["attachment_digest"],
        json!(d2),
        "{n}: orphan attachment digest"
    );
    assert!(
        fx.obj(&d1).exists() && fx.obj(&d2).exists(),
        "{n}: real orphans published"
    );
    (d1, d2, w)
}

// --------------------------------------------------- a33 collection guards

row! {
    t01_03_publish_cut_a33_collect_offline_idle_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        drop(store);
        let (d1, d2, w) = make_real_orphan(n, &fx);
        let mut expected_orphans = vec![d1.clone(), d2.clone()];
        expected_orphans.sort();

        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert_eq!(c1.quarantined, expected_orphans, "{n}: pass 1 quarantines orphans");
        assert!(c1.removed.is_empty(), "{n}: pass 1 never deletes");
        assert!(c1.retained.contains(&sha(t().as_bytes())) && c1.retained.contains(&sha(x())), "{n}: live retained");

        let c2 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert_eq!(c2.removed, expected_orphans, "{n}: pass 2 deletes expired orphans");
        assert!(!fx.path("quarantine").join(&d1).exists() && !fx.path("quarantine").join(&d2).exists(), "{n}: files gone");
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.receipt(C_ORPHAN).unwrap(), None, "{n}: cut key c_orphan absent on cold open");
        readback(n, &p, &r);
        emit_fx(
            n,
            "cold_open_verified",
            json!({
                "pid": w["pid"],
                "op": w["op"],
                "key": C_ORPHAN,
                "stage": w["stage"],
                "signal": 9,
                "orphans": [&d1, &d2],
                "receipt": "absent"
            }),
        );
    };

    t01_03_publish_cut_a33_collect_writer_active_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        assert_eq!(Store::collect(&fx.dir, Duration::ZERO).err(), Some(Error::Busy), "{n}: active writer lock");
        readback(n, &fx.p(&store), &r);
    };

    t01_03_publish_cut_a33_collect_publication_active_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let dir_cb = fx.dir.clone();
        let checked = Rc::new(Cell::new(false));
        let checked_cb = checked.clone();
        probe::observe(move |stage| {
            if stage == "before_publish" && !checked_cb.replace(true) {
                assert_eq!(
                    Store::collect(&dir_cb, Duration::ZERO).err(),
                    Some(Error::Busy),
                    "collect during publication must be Busy"
                );
            }
        });
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        probe::observe(|_| {});
        assert!(checked.get(), "{n}: before_publish observer fired");
        readback(n, &fx.p(&store), &r);
    };

    t01_03_publish_cut_a33_collect_backup_active_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        let dir_cb = fx.dir.clone();
        let checked = Rc::new(Cell::new(false));
        let checked_cb = checked.clone();
        probe::observe(move |stage| {
            if stage == "backup_copy" && !checked_cb.replace(true) {
                assert_eq!(
                    Store::collect(&dir_cb, Duration::ZERO).err(),
                    Some(Error::Busy),
                    "collect during backup must be Busy"
                );
            }
        });
        let repo = fx.ws.path().join("bk");
        let bk = store.backup(&repo).unwrap();
        probe::observe(|_| {});
        assert!(checked.get(), "{n}: backup_copy observer fired");
        assert!(bk.manifest().complete, "{n}: backup completed");
        readback(n, &fx.p(&store), &r);
    };

    // Separate live-Store reader exclusion (writer lock Busy) from the absence
    // of an independent offline reader registry during Store::snapshot.
    t01_03_publish_cut_a33_collect_reader_active_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        let dir_cb = fx.dir.clone();
        let checked = Rc::new(Cell::new(false));
        let checked_cb = checked.clone();
        probe::observe(move |stage| {
            if stage == "before_cas_read" && !checked_cb.replace(true) {
                assert_eq!(
                    Store::collect(&dir_cb, Duration::ZERO).err(),
                    Some(Error::Busy),
                    "collect during live read must be Busy"
                );
            }
        });
        let _ = fx.p(&store).read(&r.source_id, 0, T_LEN).unwrap();
        probe::observe(|_| {});
        assert!(checked.get(), "{n}: before_cas_read fired");
        drop(store);
        emit_fx(n, "scope", json!({
            "live_reader_protection": "Directory::acquire exclusive lock returns Busy",
            "offline_independent_reader_gap": "no independent reader registry blocks offline Store::collect when Store is dropped"
        }));
    };

    t01_03_publish_cut_a33_collect_uncertain_commit_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let ru = fx.p(&store).append(C_U, u(), None).unwrap();
        probe::fail_next("commit_failed");
        assert_eq!(fx.p(&store).append(C, t(), Some(x())).err(), Some(Error::Unknown), "{n}: ambiguous commit");
        assert_eq!(Store::collect(&fx.dir, Duration::ZERO).err(), Some(Error::Busy), "{n}: live owner Busy");
        drop(store);
        // Closed with reconcile hold -> collect refuses with Unknown!
        assert_eq!(Store::collect(&fx.dir, Duration::ZERO).err(), Some(Error::Unknown), "{n}: closed uncertain Unknown");
        let store = fx.open();
        let r = match fx.p(&store).recover(C, t(), Some(x())).unwrap() {
            Recovery::Reentered(r) => r,
            other => panic!("{n}: recover {other:?}"),
        };
        readback(n, &fx.p(&store), &r);
        readback_u(n, &fx.p(&store), &ru.source_id);
        drop(store);
        // Once reconciled, offline collection succeeds.
        let c = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert!(c.retained.contains(&sha(t().as_bytes())) && c.retained.contains(&sha(x())), "{n}: retained after reconcile");
    };
}

// --------------------------------------------------- a34 quarantine & retention

row! {
    t01_03_publish_cut_a34_collect_rescan_clear_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        drop(store);
        let (d1, d2, w) = make_real_orphan(n, &fx);
        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert!(c1.removed.is_empty() && c1.quarantined.len() == 2, "{n}: pass 1 move only");
        for d in [&d1, &d2] {
            assert!(fx.path("quarantine").join(d).exists(), "{n}: quarantined {d}");
            assert!(fx.path("quarantine").join(format!(".{d}.pin")).exists(), "{n}: pin proof {d}");
        }
        let c2 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert_eq!(c2.removed.len(), 2, "{n}: pass 2 deletes both");
        for d in [&d1, &d2] {
            assert!(!fx.path("quarantine").join(d).exists(), "{n}: deleted {d}");
            assert!(!fx.path("quarantine").join(format!(".{d}.pin")).exists(), "{n}: deleted pin {d}");
        }
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.receipt(C_ORPHAN).unwrap(), None, "{n}: cut key c_orphan absent on cold open");
        readback(n, &p, &r);
        emit_fx(
            n,
            "cold_open_verified",
            json!({
                "pid": w["pid"],
                "op": w["op"],
                "key": C_ORPHAN,
                "stage": w["stage"],
                "signal": 9,
                "orphans": [&d1, &d2],
                "receipt": "absent"
            }),
        );
    };

    t01_03_publish_cut_a34_collect_missing_reference_table_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), Some(x())).unwrap();
        drop(store);
        let orphan = b"orphan-kept-when-db-missing";
        let d_o = sha(orphan);
        write_ro(&fx.obj(&d_o), orphan);
        let db_bak = fx.ws.path().join("core.bak");
        fs::rename(fx.path(DB), &db_bak).unwrap();
        assert_eq!(Store::collect(&fx.dir, Duration::ZERO).err(), Some(Error::Domain), "{n}: refuses without valid DB");
        assert!(fx.obj(&d_o).exists(), "{n}: orphan untouched on refusal");
        fs::rename(&db_bak, fx.path(DB)).unwrap();
        emit_fx(n, "gap", json!({
            "status": "NOT_REACHABLE",
            "reason": "direct DROP TABLE object_refs is forbidden by no-DB-mutation rule; verified refusal when DB unavailable"
        }));
    };

    t01_03_publish_cut_a34_collect_ambiguous_graph_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), Some(x())).unwrap();
        drop(store);
        let orphan = b"orphan-kept-on-corrupt-ref";
        let d_o = sha(orphan);
        write_ro(&fx.obj(&d_o), orphan);
        // Corrupt a referenced object so graph verification fails.
        rewrite_keep_mode(&fx.obj(&sha(x())), &flipped(x()));
        assert_eq!(Store::collect(&fx.dir, Duration::ZERO).err(), Some(Error::CorruptObject), "{n}: corrupt ref refuses collect");
        assert!(fx.obj(&d_o).exists(), "{n}: orphan must not be quarantined or deleted");
    };

    t01_03_publish_cut_a34_collect_direct_ref_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        drop(store);
        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        let c2 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        for d in [sha(t().as_bytes()), sha(x())] {
            assert!(c1.retained.contains(&d) && c2.retained.contains(&d), "{n}: direct ref retained");
            assert!(fx.obj(&d).exists(), "{n}: object still present");
        }
        assert!(c1.quarantined.is_empty() && c2.removed.is_empty(), "{n}");
        let store = fx.open();
        readback(n, &fx.p(&store), &r);
    };

    t01_03_publish_cut_a34_collect_retained_period_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), None).unwrap();
        drop(store);
        let orphan = b"orphan-within-retention";
        let d_o = sha(orphan);
        write_ro(&fx.obj(&d_o), orphan);
        let c1 = Store::collect(&fx.dir, Duration::from_secs(3600)).unwrap();
        assert_eq!(c1.quarantined, vec![d_o.clone()], "{n}: quarantined");
        let c2 = Store::collect(&fx.dir, Duration::from_secs(3600)).unwrap();
        assert!(c2.removed.is_empty(), "{n}: still within retention period");
        assert!(fx.path("quarantine").join(&d_o).exists(), "{n}: kept in quarantine");
    };

    t01_03_publish_cut_a34_collect_not_quarantined_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), None).unwrap();
        drop(store);
        let orphan = b"fresh-orphan-not-yet-quarantined";
        let d_o = sha(orphan);
        write_ro(&fx.obj(&d_o), orphan);
        // Unknown files, .tmp, .damaged-* must remain untouched.
        let tmp_file = fx.path("objects").join(".keep.tmp");
        let dmg_file = fx.path("objects").join(".damaged-keep");
        let unk_file = fx.path("objects").join("unknown-artifact");
        for f in [&tmp_file, &dmg_file, &unk_file] {
            write_ro(f, b"keep");
        }
        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert_eq!(c1.quarantined, vec![d_o.clone()], "{n}: only moves on 1st pass");
        assert!(c1.removed.is_empty(), "{n}: never deletes unquarantined object directly");
        assert!(fx.path("quarantine").join(&d_o).exists(), "{n}: in quarantine");
        for f in [&tmp_file, &dmg_file, &unk_file] {
            assert!(f.exists(), "{n}: protected artifact {} removed", f.display());
        }
    };

    t01_03_publish_cut_a34_collect_not_rescanned_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), None).unwrap();
        drop(store);
        // Unproven file placed directly in quarantine without .pin proof.
        let qdir = fx.path("quarantine");
        fs::create_dir(&qdir).unwrap();
        fs::set_permissions(&qdir, fs::Permissions::from_mode(0o700)).unwrap();
        let unproven = b"unproven-quarantine-file";
        let d_u = sha(unproven);
        write_ro(&qdir.join(&d_u), unproven);

        let c = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert!(c.removed.is_empty(), "{n}: unproven quarantine file must not be deleted");
        assert!(qdir.join(&d_u).exists(), "{n}: unproven file preserved");
    };

    t01_03_publish_cut_a34_collect_reference_on_rescan_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), None).unwrap();
        drop(store);
        let revived = "revived-text-payload-on-rescan";
        let d_r = sha(revived.as_bytes());
        write_ro(&fx.obj(&d_r), revived.as_bytes());

        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert_eq!(c1.quarantined, vec![d_r.clone()], "{n}: quarantined on pass 1");

        // Reopen and create a real reference to the same bytes before pass 2.
        let r_new = {
            let store = fx.open();
            fx.p(&store).append(C2, revived, None).unwrap()
        };
        let c2 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert!(c2.retained.contains(&d_r), "{n}: newly referenced digest retained");
        assert!(!c2.removed.contains(&d_r), "{n}: newly referenced digest not removed");
        let store = fx.open();
        let p = fx.p(&store).read(&r_new.source_id, 0, revived.len()).unwrap();
        assert_eq!(p.bytes, revived.as_bytes(), "{n}: revived source readable");
    };

    t01_03_publish_cut_a34_collect_indirect_ref_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r1 = fx.p(&store).append(C, t(), None).unwrap();
        let dep_entry = Entry {
            dependencies: vec![Span {
                source: r1.source_id.clone(),
                rev: 1,
                start: 0,
                end: 16,
            }],
            ..Entry::main("downstream-entry-with-span")
        };
        let r2 = store.append_events(&fx.creds.p, C2, &[dep_entry]).unwrap();
        drop(store);
        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        let c2 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        let d_up = sha(t().as_bytes());
        let d_dn = sha(b"downstream-entry-with-span");
        assert!(c1.retained.contains(&d_up) && c1.retained.contains(&d_dn), "{n}: pass 1 retained");
        assert!(c2.removed.is_empty(), "{n}: pass 2 removes nothing");
        let store = fx.open();
        assert!(fx.p(&store).read(&r2.source_id, 0, 64).is_ok(), "{n}: downstream readable");
    };

    t01_03_publish_cut_a34_collect_shared_ref_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let (p, g) = (fx.p(&store), fx.g(&store));
        let r1 = p.append(C, t(), Some(x())).unwrap();
        let r2 = p.append(C2, t(), Some(x())).unwrap();
        let w_tok = g.issue_withdrawer().unwrap();
        g.set_withdraw(&w_tok, &r1.source_id, true).unwrap();
        store.authenticate(&w_tok).unwrap().withdraw("w_a34", &r1.source_id, 1, "withdraw one").unwrap();
        drop(store);
        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        let c2 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert!(c1.retained.contains(&sha(x())) && c2.retained.contains(&sha(x())), "{n}: shared kept");
        assert!(c2.removed.is_empty(), "{n}");
        let store = fx.open();
        readback(n, &fx.p(&store), &r2);
    };

    t01_03_publish_cut_a34_collect_retention_before_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), None).unwrap();
        drop(store);
        let orphan = b"orphan-boundary-before";
        let d_o = sha(orphan);
        write_ro(&fx.obj(&d_o), orphan);
        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert_eq!(c1.quarantined, vec![d_o.clone()], "{n}: quarantined");
        let qpath = fx.path("quarantine").join(&d_o);
        let m = fs::metadata(&qpath).unwrap().modified().unwrap();
        // Future cutoff is Invalid.
        assert_eq!(
            Store::collect_until(&fx.dir, SystemTime::now() + Duration::from_secs(60)).err(),
            Some(Error::Invalid),
            "{n}: future cutoff rejected"
        );
        wait_past(m + Duration::from_nanos(1));
        let c2 = Store::collect_until(&fx.dir, m - Duration::from_nanos(1)).unwrap();
        assert!(c2.removed.is_empty(), "{n}: m - 1ns must NOT remove");
        assert!(qpath.exists(), "{n}: quarantined file retained");
    };

    t01_03_publish_cut_a34_collect_retention_equal_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), None).unwrap();
        drop(store);
        let orphan = b"orphan-boundary-equal";
        let d_o = sha(orphan);
        write_ro(&fx.obj(&d_o), orphan);
        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert_eq!(c1.quarantined, vec![d_o.clone()], "{n}: quarantined");
        let qpath = fx.path("quarantine").join(&d_o);
        let m = fs::metadata(&qpath).unwrap().modified().unwrap();
        wait_past(m + Duration::from_nanos(1));
        let c2 = Store::collect_until(&fx.dir, m).unwrap();
        assert_eq!(c2.removed, vec![d_o], "{n}: m (inclusive) must remove");
        assert!(!qpath.exists(), "{n}: file removed at equality");
    };

    t01_03_publish_cut_a34_collect_retention_after_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), None).unwrap();
        drop(store);
        let orphan = b"orphan-boundary-after";
        let d_o = sha(orphan);
        write_ro(&fx.obj(&d_o), orphan);
        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert_eq!(c1.quarantined, vec![d_o.clone()], "{n}: quarantined");
        let qpath = fx.path("quarantine").join(&d_o);
        let m = fs::metadata(&qpath).unwrap().modified().unwrap();
        let after = m + Duration::from_nanos(1);
        wait_past(after);
        let c2 = Store::collect_until(&fx.dir, after).unwrap();
        assert_eq!(c2.removed, vec![d_o], "{n}: m + 1ns must remove");
        assert!(!qpath.exists(), "{n}: file removed after retention");
    };
}

// --------------------------------------------------- a35 online backup copy

fn a35_fail_stage(n: &str, stage: &'static str) {
    let (fx, store) = Fx::new();
    fx.p(&store).append(C, t(), Some(x())).unwrap();
    let repo = fx.ws.path().join("repo");
    let b1 = store.backup(&repo).unwrap();
    let snap1 = b1.manifest().snapshot_id.clone();

    fx.p(&store).append(C2, u(), None).unwrap();
    probe::fail_next(stage);
    assert_eq!(
        store.backup(&repo).err(),
        Some(Error::Storage),
        "{n}: injected {stage}"
    );
    assert_eq!(
        fs::read_to_string(repo.join("current")).unwrap(),
        snap1,
        "{n}: current preserved"
    );
    let reopened = Backup::open(&repo).unwrap();
    assert_eq!(
        reopened.manifest(),
        b1.manifest(),
        "{n}: previous complete snapshot intact"
    );
}

row! {
    t01_07_concurrent_manifest_a35_backup_online_copy_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        let s = store.status().unwrap();
        let repo = fx.ws.path().join("repo");
        let bk = store.backup(&repo).unwrap();
        let cur = fs::read_to_string(repo.join("current")).unwrap();
        assert!(!cur.contains('\n'), "{n}: current raw no newline");
        assert_eq!(cur, bk.manifest().snapshot_id, "{n}: current matches snapshot_id");
        assert!(!repo.join(ACTIVE).exists() && !repo.join(&cur).join(ACTIVE).exists(), "{n}: no active marker");
        let offline = Backup::open(&repo).unwrap();
        assert_eq!(offline.manifest(), bk.manifest(), "{n}: offline verify matches");
        assert_eq!((offline.manifest().tx_head, offline.manifest().event_head), (s.tx_head, s.event_head), "{n}: heads");
        assert_eq!(fx.p(&store).read_backup(&offline, &r.source_id, true).unwrap(), x(), "{n}: read_backup");
    };

    t01_07_concurrent_manifest_a35_backup_pin_failed_none_c_normal_wp04 => |n| a35_fail_stage(n, "pin_failed");
    t01_07_concurrent_manifest_a35_backup_collector_not_paused_none_c_normal_wp04 => |n| a35_fail_stage(n, "collector_not_paused");
    t01_07_concurrent_manifest_a35_backup_copy_failed_none_c_normal_wp04 => |n| a35_fail_stage(n, "copy_failed");

    t01_07_concurrent_manifest_a35_backup_append_before_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        let s = store.status().unwrap();
        let repo = fx.ws.path().join("repo");
        let bk = store.backup(&repo).unwrap();
        assert_eq!((bk.manifest().tx_head, bk.manifest().event_head), (s.tx_head, s.event_head), "{n}: included");
        assert!(bk.manifest().objects.iter().any(|o| o.source_id == r.source_id && o.role == "attachment"), "{n}");
    };

    t01_07_concurrent_manifest_a35_backup_append_during_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r1 = fx.p(&store).append(C, t(), Some(x())).unwrap();
        let s1 = store.status().unwrap();
        let store = Rc::new(store);
        let store_cb = Rc::clone(&store);
        let p_tok = fx.creds.p.clone();
        let fired = Rc::new(Cell::new(false));
        let fired_cb = fired.clone();
        let during_receipt: Rc<std::cell::RefCell<Option<Receipt>>> = Rc::default();
        let during_cb = during_receipt.clone();

        probe::observe(move |stage| {
            if stage == "backup_copy" && !fired_cb.replace(true) {
                let h = store_cb.authenticate(&p_tok).unwrap();
                let r_during = h.append(C2, u(), None).unwrap();
                *during_cb.borrow_mut() = Some(r_during);
            }
        });
        let repo = fx.ws.path().join("repo");
        let bk = store.backup(&repo).unwrap();
        probe::observe(|_| {});
        assert!(fired.get(), "{n}: backup_copy hook fired");
        let r2 = during_receipt.borrow().clone().expect("during append committed");
        let s2 = store.status().unwrap();
        assert_eq!(deltas(&s1, &s2), ONE_TEXT, "{n}: live store advanced");

        let m = bk.manifest();
        let has_r2_obj = m.objects.iter().any(|o| o.source_id == r2.source_id);
        let has_r1_obj = m.objects.iter().any(|o| o.source_id == r1.source_id);
        assert!(has_r1_obj, "{n}: prior record always present");
        if m.tx_head == s2.tx_head {
            assert!(m.event_head == s2.event_head && has_r2_obj, "{n}: included wholly");
        } else {
            assert!(m.tx_head == s1.tx_head && m.event_head == s1.event_head && !has_r2_obj, "{n}: excluded wholly");
        }
        let offline = Backup::open(&repo).unwrap();
        assert_eq!(offline.manifest(), m, "{n}: offline verify consistent");
    };

    t01_07_concurrent_manifest_a35_backup_append_after_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), Some(x())).unwrap();
        let s1 = store.status().unwrap();
        let repo = fx.ws.path().join("repo");
        let bk = store.backup(&repo).unwrap();
        let r2 = fx.p(&store).append(C2, u(), None).unwrap();
        assert_eq!((bk.manifest().tx_head, bk.manifest().event_head), (s1.tx_head, s1.event_head), "{n}: excludes after");
        assert!(!bk.manifest().objects.iter().any(|o| o.source_id == r2.source_id), "{n}: r2 absent from snapshot");
        assert_eq!(Backup::open(&repo).unwrap().manifest(), bk.manifest(), "{n}: offline unchanged");
    };
}

// --------------------------------------------------- a36 backup verification

fn setup_backup_repo() -> (Fx, Receipt, Receipt, PathBuf) {
    let (fx, store) = Fx::new();
    let p = fx.p(&store);
    let ru = p.append(C_U, u(), None).unwrap();
    let r = p.append(C, t(), Some(x())).unwrap();
    let repo = fx.ws.path().join("pristine_repo");
    store.backup(&repo).unwrap();
    drop(store);
    (fx, ru, r, repo)
}

row! {
    t01_07_concurrent_manifest_a36_backup_complete_none_c_normal_wp04 => |n| {
        let (fx, _, r, repo) = setup_backup_repo();
        let bk = Backup::open(&repo).unwrap();
        assert!(bk.manifest().complete && bk.manifest().missing.is_empty(), "{n}");
        let store = fx.open();
        assert_eq!(fx.p(&store).read_backup(&bk, &r.source_id, true).unwrap(), x(), "{n}");
    };

    // Dynamically locate page_size, domain rootpage (early Storage stage), and
    // a non-domain index rootpage (inner PRAGMA integrity_check -> Domain) via
    // strictly read-only inspection on isolated offline copies. No SQL writes.
    t01_07_concurrent_manifest_a36_backup_db_integrity_error_none_c_normal_wp04 => |n| {
        let (fx, _, r, repo) = setup_backup_repo();
        let (page_size, domain_page, target_name, target_page) = {
            let snap = fs::read_to_string(repo.join("current")).unwrap();
            let db = Connection::open_with_flags(
                repo.join(&snap).join(DB),
                OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .unwrap();
            let ps: i64 = db.pragma_query_value(None, "page_size", |row| row.get(0)).unwrap();
            let domain_root: i64 = db
                .query_row(
                    "SELECT rootpage FROM sqlite_schema WHERE type='table' AND name='domain'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            let (idx_name, idx_root): (String, i64) = db
                .query_row(
                    "SELECT name, rootpage FROM sqlite_schema
                     WHERE type='index' AND rootpage > 1 AND rootpage != ?1
                     ORDER BY rootpage LIMIT 1",
                    [domain_root],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
                .unwrap();
            (
                usize::try_from(ps).unwrap(),
                usize::try_from(domain_root).unwrap(),
                idx_name,
                usize::try_from(idx_root).unwrap(),
            )
        };
        assert!(
            page_size >= 512 && domain_page > 1 && target_page > 1 && target_page != domain_page,
            "{n}: dynamic SQLite page layout"
        );

        // 1. Preserve early-stage rejection: corrupting domain's page fails the
        // pre-validate domain query (rusqlite::Error -> Error::Storage).
        let detached_early = fx.ws.path().join("detached_early_domain");
        let (early_snap, _) = clone_repo(&repo, &detached_early);
        let early_db_path = early_snap.join(DB);
        let mut early_bytes = fs::read(&early_db_path).unwrap();
        let early_start = (domain_page - 1) * page_size;
        let early_end = early_start + 128.min(page_size);
        assert!(early_bytes.len() >= early_end, "{n}: early db size");
        for b in &mut early_bytes[early_start..early_end] {
            *b ^= 0xFF;
        }
        rewrite_keep_mode(&early_db_path, &early_bytes);
        let early_mp = early_snap.join("manifest.json");
        let mut early_m: Map<String, Value> =
            serde_json::from_slice(&fs::read(&early_mp).unwrap()).unwrap();
        early_m.insert("database_digest".into(), json!(sha(&early_bytes)));
        rewrite_keep_mode(&early_mp, &serde_json::to_vec(&early_m).unwrap());
        {
            let ro =
                Connection::open_with_flags(&early_db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
                    .unwrap();
            let dom_res: rusqlite::Result<(u64, u64)> =
                ro.query_row("SELECT grant_revision, visibility_epoch FROM domain", [], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                });
            assert!(
                dom_res.is_err(),
                "{n}: read-only pre-check confirms domain page corruption fails before validate"
            );
        }
        assert_eq!(
            Backup::open(&detached_early).err(),
            Some(Error::Storage),
            "{n}: early domain-query corruption maps to Storage"
        );

        // 2. Inner PRAGMA integrity_check rejection: corrupt a non-domain index
        // page and recompute database_digest so domain query + user_version pass
        // and PRAGMA integrity_check returns non-"ok" -> Error::Domain.
        let detached = fx.ws.path().join("detached_integrity");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        let db_path = snap_dir.join(DB);
        let mp = snap_dir.join("manifest.json");
        let orig_db = fs::read(&db_path).unwrap();
        let orig_manifest = fs::read(&mp).unwrap();

        let mut bytes = orig_db.clone();
        let start = (target_page - 1) * page_size;
        let end = start + 128.min(page_size);
        assert!(bytes.len() >= end, "{n}: target db size");
        for b in &mut bytes[start..end] {
            *b ^= 0xFF;
        }
        rewrite_keep_mode(&db_path, &bytes);
        let mut m: Map<String, Value> = serde_json::from_slice(&orig_manifest).unwrap();
        m.insert("database_digest".into(), json!(sha(&bytes)));
        rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());

        let integrity_report: String = {
            let ro = Connection::open_with_flags(&db_path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            let _dom: (u64, u64) = ro
                .query_row("SELECT grant_revision, visibility_epoch FROM domain", [], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
                .expect("read-only pre-check: domain query must pass before PRAGMA integrity_check");
            let uv: i64 = ro
                .pragma_query_value(None, "user_version", |row| row.get(0))
                .unwrap();
            assert_eq!(uv, i64::from(USER_VERSION), "{n}: read-only pre-check user_version");
            let chk: String = ro
                .pragma_query_value(None, "integrity_check", |row| row.get(0))
                .unwrap();
            assert_ne!(
                chk, "ok",
                "{n}: read-only pre-check must observe non-ok PRAGMA integrity_check"
            );
            chk
        };
        assert_eq!(
            Backup::open(&detached).err(),
            Some(Error::Domain),
            "{n}: inner SQLite integrity_check"
        );

        // 3. Restore detached copy and re-verify completely.
        rewrite_keep_mode(&db_path, &orig_db);
        rewrite_keep_mode(&mp, &orig_manifest);
        let restored = Backup::open(&detached).unwrap();
        assert!(
            restored.manifest().complete && restored.manifest().missing.is_empty(),
            "{n}: restored backup complete"
        );

        // 4. Original pristine package untouched and fully verifiable.
        let pristine = Backup::open(&repo).unwrap();
        assert_eq!(pristine.manifest(), restored.manifest(), "{n}: pristine matches restored");
        let store = fx.open();
        assert_eq!(
            fx.p(&store).read_backup(&pristine, &r.source_id, true).unwrap(),
            x(),
            "{n}: pristine backup readback"
        );
        emit_fx(
            n,
            "db_integrity_stages",
            json!({
                "page_size": page_size,
                "early_domain_page": domain_page,
                "early_error": "Storage",
                "target_index": target_name,
                "target_page": target_page,
                "integrity_check_non_ok": !integrity_report.is_empty(),
                "inner_error": "Domain",
                "restored_verified": true
            }),
        );
    };

    // Inner FK violation requires mutating SQLite rows, which is prohibited.
    // Record honest gap without conflating outer digest/manifest tampering.
    t01_07_concurrent_manifest_a36_backup_foreign_key_error_none_c_normal_wp04 => |n| {
        let (_fx, _, _, repo) = setup_backup_repo();
        assert!(Backup::open(&repo).is_ok(), "{n}: pristine backup verifies");
        emit_fx(n, "gap", json!({
            "status": "NOT_TESTED",
            "reason": "no independent inner-FK fault hook without mutating SQLite rows; outer digest/manifest defects cannot substitute"
        }));
    };

    t01_07_concurrent_manifest_a36_backup_missing_object_none_c_normal_wp04 => |n| {
        let (fx, _, _, repo) = setup_backup_repo();
        let detached = fx.ws.path().join("detached_missing");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        let obj = snap_dir.join("objects").join(sha(x()));
        let saved = fs::read(&obj).unwrap();
        fs::remove_file(&obj).unwrap();
        assert_eq!(Backup::open(&detached).err(), Some(Error::MissingObject), "{n}: missing object");
        write_ro(&obj, &saved);
        assert!(Backup::open(&detached).is_ok(), "{n}: restored and reverified");
    };

    t01_07_concurrent_manifest_a36_backup_bad_digest_none_c_normal_wp04 => |n| {
        let (fx, _, _, repo) = setup_backup_repo();
        let detached = fx.ws.path().join("detached_bad_digest");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        let obj = snap_dir.join("objects").join(sha(x()));
        rewrite_keep_mode(&obj, &flipped(x()));
        assert_eq!(Backup::open(&detached).err(), Some(Error::CorruptObject), "{n}: bad digest");
        rewrite_keep_mode(&obj, x());
        assert!(Backup::open(&detached).is_ok(), "{n}: restored");
    };

    t01_07_concurrent_manifest_a36_backup_bad_length_none_c_normal_wp04 => |n| {
        let (fx, _, _, repo) = setup_backup_repo();
        let detached = fx.ws.path().join("detached_bad_len");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        let obj = snap_dir.join("objects").join(sha(x()));
        rewrite_keep_mode(&obj, &x()[..x().len() - 10]);
        assert_eq!(Backup::open(&detached).err(), Some(Error::CorruptObject), "{n}: bad length");
        rewrite_keep_mode(&obj, x());
        assert!(Backup::open(&detached).is_ok(), "{n}: restored");
    };

    t01_07_concurrent_manifest_a36_backup_absent_reverse_edge_none_c_normal_wp04 => |n| {
        let (fx, _, _, repo) = setup_backup_repo();
        let detached = fx.ws.path().join("detached_rev");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        let mp = snap_dir.join("manifest.json");
        let orig = fs::read(&mp).unwrap();
        let mut m: Map<String, Value> = serde_json::from_slice(&orig).unwrap();
        m["objects"].as_array_mut().unwrap().pop();
        rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());
        assert_eq!(Backup::open(&detached).err(), Some(Error::Domain), "{n}: reverse edge mismatch");
        rewrite_keep_mode(&mp, &orig);
        assert!(Backup::open(&detached).is_ok(), "{n}: restored");
    };

    t01_07_concurrent_manifest_a36_backup_offline_sample_failed_none_c_normal_wp04 => |n| {
        let (fx, _, _, repo) = setup_backup_repo();
        let detached = fx.ws.path().join("detached_decoder");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        let dec = snap_dir.join("decoder.sql");
        let orig = fs::read(&dec).unwrap();
        rewrite_keep_mode(&dec, b"SELECT * FROM nonexistent_table;");
        assert_eq!(Backup::open(&detached).err(), Some(Error::Domain), "{n}: broken decoder.sql");
        rewrite_keep_mode(&dec, &orig);
        assert!(Backup::open(&detached).is_ok(), "{n}: restored");
    };

    t01_07_concurrent_manifest_a36_backup_missing_history_none_c_normal_wp04 => |n| {
        let (fx, _, _, repo) = setup_backup_repo();
        let detached = fx.ws.path().join("detached_hist");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        let mp = snap_dir.join("manifest.json");
        let orig = fs::read(&mp).unwrap();
        let mut m: Map<String, Value> = serde_json::from_slice(&orig).unwrap();
        m.insert("event_head".into(), json!(999));
        rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());
        assert_eq!(Backup::open(&detached).err(), Some(Error::Domain), "{n}: manifest head mismatch");
        rewrite_keep_mode(&mp, &orig);
        assert!(Backup::open(&detached).is_ok(), "{n}: restored");
        emit_fx(n, "gap", json!({
            "status": "PARTIAL",
            "reason": "manifest head mismatch verified; inner DB row deletion from events table forbidden without DB mutation"
        }));
    };

    t01_07_concurrent_manifest_a36_backup_missing_withdrawn_ref_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        let g = fx.g(&store);
        let w_tok = g.issue_withdrawer().unwrap();
        g.set_withdraw(&w_tok, &r.source_id, true).unwrap();
        store.authenticate(&w_tok).unwrap().withdraw("w_a36", &r.source_id, 1, "withdrawn").unwrap();
        let repo = fx.ws.path().join("withdrawn_repo");
        store.backup(&repo).unwrap();
        drop(store);

        let detached = fx.ws.path().join("detached_withdrawn");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        let obj = snap_dir.join("objects").join(sha(x()));
        let saved = fs::read(&obj).unwrap();
        fs::remove_file(&obj).unwrap();
        assert_eq!(Backup::open(&detached).err(), Some(Error::MissingObject), "{n}: missing withdrawn object");
        write_ro(&obj, &saved);
        assert!(Backup::open(&detached).is_ok(), "{n}: restored");
    };

    t01_07_concurrent_manifest_a36_backup_dangling_dependency_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let ru = fx.p(&store).append(C_U, u(), None).unwrap();
        let r1 = fx.p(&store).append(C, t(), None).unwrap();
        let dep = Entry {
            dependencies: vec![Span {
                source: r1.source_id.clone(),
                rev: 1,
                start: 0,
                end: 16,
            }],
            ..Entry::main("dependent-on-r1")
        };
        let r2 = store.append_events(&fx.creds.p, C2, &[dep]).unwrap();
        let repo = fx.ws.path().join("dep_repo");
        store.backup(&repo).unwrap();

        let detached = fx.ws.path().join("detached_dep");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        let d_r1 = sha(t().as_bytes());
        fs::remove_file(snap_dir.join("objects").join(&d_r1)).unwrap();
        let mp = snap_dir.join("manifest.json");
        let mut m: Map<String, Value> = serde_json::from_slice(&fs::read(&mp).unwrap()).unwrap();
        m.insert("missing".into(), json!([d_r1]));
        m.insert("complete".into(), json!(false));
        rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());

        let partial = Backup::open(&detached).unwrap();
        assert!(!partial.manifest().complete, "{n}: partial backup");
        let p = fx.p(&store);
        assert_eq!(p.read_backup(&partial, &ru.source_id, false).unwrap(), u().as_bytes(), "{n}: independent ok");
        assert_eq!(p.read_backup(&partial, &r2.source_id, false).err(), Some(Error::MissingObject), "{n}: upstream gap blocks dependent");
    };
}

// --------------------------------------------------- a37 manifest & artifacts

fn a37_mutate_manifest(n: &str, want: Error, edit: impl FnOnce(&mut Map<String, Value>)) {
    let (fx, _, _, repo) = setup_backup_repo();
    let detached = fx.ws.path().join("detached_m");
    let (snap_dir, _) = clone_repo(&repo, &detached);
    let mp = snap_dir.join("manifest.json");
    let orig = fs::read(&mp).unwrap();
    let mut m: Map<String, Value> = serde_json::from_slice(&orig).unwrap();
    edit(&mut m);
    rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());
    assert_eq!(Backup::open(&detached).err(), Some(want), "{n}");
    rewrite_keep_mode(&mp, &orig);
    assert!(Backup::open(&detached).is_ok(), "{n}: restored");
}

row! {
    t01_07_concurrent_manifest_a37_backup_usable_manifest_none_c_normal_wp04 => |n| {
        let (_fx, _, _, repo) = setup_backup_repo();
        let bk = Backup::open(&repo).unwrap();
        let m = bk.manifest();
        assert_eq!((m.schema_version, m.decoder_version), (BK_SCHEMA, BK_DECODER), "{n}: versions");
        assert_eq!(m.format, BK_FORMAT, "{n}: format");
        assert_eq!(m.settings, "normal/WAL/FULL/FK", "{n}: settings");
        assert!(m.complete && m.missing.is_empty(), "{n}: complete");
        let snap_dir = repo.join(&m.snapshot_id);
        assert_ne!(fs::read(snap_dir.join("FORMAT.txt")).unwrap(), V1_FORMAT, "{n}: FORMAT.txt still describes v1");
        let db = fs::read(snap_dir.join(DB)).unwrap();
        assert_eq!(u32::from_be_bytes(db[60..64].try_into().unwrap()), USER_VERSION, "{n}: inner user_version");
    };
    t01_07_concurrent_manifest_a37_backup_database_digest_missing_none_c_normal_wp04 =>
        |n| a37_mutate_manifest(n, Error::Domain, |m| { m.remove("database_digest"); });
    t01_07_concurrent_manifest_a37_backup_database_digest_wrong_none_c_normal_wp04 =>
        |n| a37_mutate_manifest(n, Error::CorruptObject, |m| {
            let mut s = m["database_digest"].as_str().unwrap().to_owned();
            let c = if s.pop() == Some('0') { '1' } else { '0' };
            s.push(c);
            m.insert("database_digest".into(), json!(s));
        });
    t01_07_concurrent_manifest_a37_backup_format_missing_none_c_normal_wp04 =>
        |n| a37_mutate_manifest(n, Error::Domain, |m| { m.remove("format"); });
    t01_07_concurrent_manifest_a37_backup_decoder_version_missing_none_c_normal_wp04 =>
        |n| a37_mutate_manifest(n, Error::Domain, |m| { m.remove("decoder_version"); });
    t01_07_concurrent_manifest_a37_backup_settings_missing_none_c_normal_wp04 =>
        |n| a37_mutate_manifest(n, Error::Domain, |m| { m.remove("settings"); });
    t01_07_concurrent_manifest_a37_backup_missing_list_absent_none_c_normal_wp04 =>
        |n| a37_mutate_manifest(n, Error::Domain, |m| { m.remove("missing"); });

    t01_07_concurrent_manifest_a37_backup_credentials_marker_none_c_normal_wp04 => |n| {
        let (fx, _, _, repo) = setup_backup_repo();
        let snap = fs::read_to_string(repo.join("current")).unwrap();
        let snap_dir = repo.join(&snap);
        // Only declared artifacts exist in snapshot.
        let mut names: Vec<String> = fs::read_dir(&snap_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, vec!["FORMAT.txt", "core.sqlite3", "decoder.sql", "manifest.json", "objects"], "{n}");
        // Verify cursor_key was rotated in backup core.sqlite3 (read-only query).
        let live_db = Connection::open_with_flags(fx.path(DB), OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let bk_db = Connection::open_with_flags(snap_dir.join(DB), OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let k_live: Vec<u8> = live_db.query_row("SELECT cursor_key FROM domain WHERE singleton=1", [], |r| r.get(0)).unwrap();
        let k_bk: Vec<u8> = bk_db.query_row("SELECT cursor_key FROM domain WHERE singleton=1", [], |r| r.get(0)).unwrap();
        assert_ne!(k_live, k_bk, "{n}: cursor_key must be rotated in portable image");
        // Adding an undeclared credentials file or active marker into a detached copy is rejected.
        let detached = fx.ws.path().join("detached_extra");
        let (det_snap, _) = clone_repo(&repo, &detached);
        write_ro(&det_snap.join("creds.json"), b"{\"p\":\"x\"}");
        assert_eq!(Backup::open(&detached).err(), Some(Error::Domain), "{n}: undeclared creds file rejected");
        fs::remove_file(det_snap.join("creds.json")).unwrap();
        write_ro(&det_snap.join(ACTIVE), b"{}");
        assert_eq!(Backup::open(&detached).err(), Some(Error::Domain), "{n}: active marker rejected");
    };

    t01_07_concurrent_manifest_a37_backup_decoder_missing_none_c_normal_wp04 => |n| {
        let (fx, _, _, repo) = setup_backup_repo();
        let detached = fx.ws.path().join("detached_no_dec");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        fs::remove_file(snap_dir.join("decoder.sql")).unwrap();
        assert!(matches!(Backup::open(&detached).err(), Some(Error::MissingObject | Error::Domain)), "{n}");
    };

    t01_07_concurrent_manifest_a37_backup_format_notes_missing_none_c_normal_wp04 => |n| {
        let (fx, _, _, repo) = setup_backup_repo();
        let detached = fx.ws.path().join("detached_no_fmt");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        fs::remove_file(snap_dir.join("FORMAT.txt")).unwrap();
        assert!(matches!(Backup::open(&detached).err(), Some(Error::MissingObject | Error::Domain)), "{n}");
    };
}

// ------------------------------------------- WP05 E15 backup v2 boundaries

/// Every file below `root` with its digest, by relative path.
fn tree_digests(root: &Path) -> Vec<(PathBuf, String)> {
    let mut out = vec![];
    let mut dirs = vec![root.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if fs::symlink_metadata(&p).unwrap().is_dir() {
                dirs.push(p);
            } else {
                out.push((p.strip_prefix(root).unwrap().to_path_buf(), sha_file(&p)));
            }
        }
    }
    out.sort();
    out
}

fn edit_manifest(snap: &Path, f: impl FnOnce(&mut Map<String, Value>)) {
    let mp = snap.join("manifest.json");
    let mut m: Map<String, Value> = serde_json::from_slice(&fs::read(&mp).unwrap()).unwrap();
    f(&mut m);
    rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());
}

/// Set the inner SQLite header user_version and re-declare the database
/// digest, so only the version decision can refuse the package.
fn set_inner_user_version(snap: &Path, v: u32) {
    let path = snap.join(DB);
    let mut db = fs::read(&path).unwrap();
    db[60..64].copy_from_slice(&v.to_be_bytes());
    rewrite_keep_mode(&path, &db);
    let d = sha(&db);
    edit_manifest(snap, |m| {
        m.insert("database_digest".into(), json!(d));
    });
}

fn set_v1_manifest(m: &mut Map<String, Value>) {
    m.insert("schema_version".into(), json!(1));
    m.insert("decoder_version".into(), json!(1));
    m.insert("format".into(), json!("whole-v1"));
}

/// E15: edit a disposable copy of a v2 package from a domain without Call
/// records. `Backup::open` refuses with `want`, the copy gets no runtime
/// authority, the refusal leaves the copy byte-for-byte as edited, and the
/// pristine repository still verifies to the same manifest.
fn e15_refused(n: &str, want: Error, edit: impl FnOnce(&Path)) {
    let (fx, _, r, repo) = setup_backup_repo();
    let pristine = Backup::open(&repo).unwrap().manifest().clone();
    assert_eq!(
        (
            pristine.schema_version,
            pristine.decoder_version,
            pristine.format.as_str()
        ),
        (BK_SCHEMA, BK_DECODER, BK_FORMAT),
        "{n}: v3 control"
    );
    let pristine_files = tree_digests(&repo.join(&pristine.snapshot_id));
    let detached = fx.ws.path().join("detached_e15");
    let (snap_dir, _) = clone_repo(&repo, &detached);
    edit(&snap_dir);
    let edited = tree_digests(&snap_dir);
    assert_ne!(edited, pristine_files, "{n}: the edit changed no byte");
    assert_eq!(Backup::open(&detached).err(), Some(want), "{n}: refused");
    let as_store = Store::open(&detached).err();
    assert_eq!(
        as_store,
        Some(Error::Domain),
        "{n}: copy has no runtime authority"
    );
    assert_eq!(
        tree_digests(&snap_dir),
        edited,
        "{n}: refusal converted or rewrote the copy"
    );
    let pristine_now = tree_digests(&repo.join(&pristine.snapshot_id));
    assert_eq!(pristine_now, pristine_files, "{n}: pristine bytes");
    let again = Backup::open(&repo).unwrap_or_else(|e| panic!("{n}: pristine reopen {e:?}"));
    assert_eq!(again.manifest(), &pristine, "{n}: pristine manifest");
    let store = fx.open();
    let body = fx
        .p(&store)
        .read_backup(&again, &r.source_id, true)
        .unwrap();
    assert!(body == x(), "{n}: pristine readback");
}

row! {
    // Old or mixed manifest fields on otherwise v2 bytes. supported + 1 for
    // decoder_version and format is in `a37_backup_pointer_and_manifest_fields`
    // and for schema_version in tests_field_a f040.
    t01_07_concurrent_manifest_e15_backup_schema_v1_none_c_normal_wp05 =>
        |n| e15_refused(n, Error::Domain, |s| edit_manifest(s, |m| { m.insert("schema_version".into(), json!(1)); }));
    t01_07_concurrent_manifest_e15_backup_decoder_v1_none_c_normal_wp05 =>
        |n| e15_refused(n, Error::Domain, |s| edit_manifest(s, |m| { m.insert("decoder_version".into(), json!(1)); }));
    t01_07_concurrent_manifest_e15_backup_format_v1_none_c_normal_wp05 =>
        |n| e15_refused(n, Error::Domain, |s| edit_manifest(s, |m| { m.insert("format".into(), json!("whole-v1")); }));
    t01_07_concurrent_manifest_e15_backup_v1_manifest_none_c_normal_wp05 =>
        |n| e15_refused(n, Error::Domain, |s| edit_manifest(s, set_v1_manifest));
    // Exact WP04 v1 artifacts inside a v2 package.
    t01_07_concurrent_manifest_e15_backup_v1_format_notes_none_c_normal_wp05 =>
        |n| e15_refused(n, Error::Domain, |s| rewrite_keep_mode(&s.join("FORMAT.txt"), V1_FORMAT));
    t01_07_concurrent_manifest_e15_backup_v1_decoder_none_c_normal_wp05 =>
        |n| e15_refused(n, Error::Domain, |s| rewrite_keep_mode(&s.join("decoder.sql"), V1_DECODER));
    // Inner database version with a consistent declared digest.
    t01_07_concurrent_manifest_e15_backup_user_version_plus_one_none_c_normal_wp05 =>
        |n| e15_refused(n, Error::Domain, |s| set_inner_user_version(s, USER_VERSION + 1));
    t01_07_concurrent_manifest_e15_backup_user_version_v1_none_c_normal_wp05 =>
        |n| e15_refused(n, Error::Domain, |s| set_inner_user_version(s, 1));
    // A whole v1 package opened as v2: manifest, artifacts and header all v1.
    // Synthesized from a v2 table set; not a package written by WP04.
    t01_07_concurrent_manifest_e15_backup_v1_package_none_c_normal_wp05 =>
        |n| e15_refused(n, Error::Domain, |s| {
            rewrite_keep_mode(&s.join("FORMAT.txt"), V1_FORMAT);
            rewrite_keep_mode(&s.join("decoder.sql"), V1_DECODER);
            set_inner_user_version(s, 1);
            edit_manifest(s, set_v1_manifest);
        });
}

// --------------------------------------------------- a38 backup publish cuts

fn a38_crash_cut(n: &str, stage: &str, expect_new: bool) {
    let (fx, store) = Fx::new();
    let r1 = fx.p(&store).append(C, t(), Some(x())).unwrap();
    let s1 = store.status().unwrap();
    let repo = fx.ws.path().join("repo");
    let b1 = store.backup(&repo).unwrap();
    let snap1 = b1.manifest().snapshot_id.clone();

    let r2 = fx.p(&store).append(C2, u(), None).unwrap();
    let s2 = store.status().unwrap();
    drop(store);

    let w = kill_child(n, "backup", &fx.dir, Some(&repo), stage);
    assert_eq!(w["op"], json!("backup"), "{n}: backup op");
    assert!(w["key"].is_null(), "{n}: backup cut has no business key");
    assert_eq!(w["stage"], json!(stage), "{n}: cut stage");
    assert_eq!(
        w["target"]["prev_snapshot"],
        json!(snap1),
        "{n}: prev snapshot"
    );

    let cur = fs::read_to_string(repo.join("current")).unwrap();
    let opened = Backup::open(&repo).unwrap();
    let m = opened.manifest();
    assert_eq!(cur, m.snapshot_id, "{n}: current matches verified manifest");
    if expect_new {
        assert_ne!(cur, snap1, "{n}: new snapshot published at {stage}");
        assert_eq!(
            (m.tx_head, m.event_head),
            (s2.tx_head, s2.event_head),
            "{n}: new heads"
        );
        assert!(
            m.objects.iter().any(|o| o.source_id == r2.source_id),
            "{n}: r2 in new backup"
        );
    } else {
        assert_eq!(
            cur, snap1,
            "{n}: previous complete snapshot retained at {stage}"
        );
        assert_eq!(
            (m.tx_head, m.event_head),
            (s1.tx_head, s1.event_head),
            "{n}: old heads"
        );
        assert!(
            m.objects.iter().any(|o| o.source_id == r1.source_id),
            "{n}: r1 in old backup"
        );
        assert!(
            !m.objects.iter().any(|o| o.source_id == r2.source_id),
            "{n}: r2 not in old backup"
        );
    }
    let store = fx.open();
    readback(n, &fx.p(&store), &r1);
    readback_u(n, &fx.p(&store), &r2.source_id);
    emit_fx(
        n,
        "cold_open_verified",
        json!({
            "pid": w["pid"],
            "op": w["op"],
            "stage": stage,
            "signal": 9,
            "prev_snapshot": snap1,
            "active_snapshot": cur,
            "tx_head": m.tx_head
        }),
    );
}

row! {
    t01_07_concurrent_manifest_a38_backup_published_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), Some(x())).unwrap();
        let repo = fx.ws.path().join("repo");
        let b1 = store.backup(&repo).unwrap();
        fx.p(&store).append(C2, u(), None).unwrap();
        let b2 = store.backup(&repo).unwrap();
        assert_ne!(b1.manifest().snapshot_id, b2.manifest().snapshot_id, "{n}: new snapshot id");
        assert!(repo.join(&b1.manifest().snapshot_id).is_dir(), "{n}: previous snapshot path retained");
        assert_eq!(Backup::open(&repo).unwrap().manifest(), b2.manifest(), "{n}: current is b2");
    };
    t01_07_concurrent_manifest_a38_backup_crash_before_backup_sync_c_normal_wp04 =>
        |n| a38_crash_cut(n, "before_backup_sync", false);
    t01_07_concurrent_manifest_a38_backup_crash_after_backup_sync_c_normal_wp04 =>
        |n| a38_crash_cut(n, "after_backup_sync", false);
    t01_07_concurrent_manifest_a38_backup_crash_before_manifest_publish_c_normal_wp04 =>
        |n| a38_crash_cut(n, "before_manifest_publish", false);
    t01_07_concurrent_manifest_a38_backup_crash_after_manifest_publish_c_normal_wp04 =>
        |n| a38_crash_cut(n, "after_manifest_publish", true);
    t01_07_concurrent_manifest_a38_backup_sync_failed_backup_sync_c_normal_wp04 =>
        |n| a35_fail_stage(n, "backup_sync");
}

// --------------------------------------------------- a39 offline backup rules

row! {
    t01_07_concurrent_manifest_a39_backup_verified_offline_none_c_normal_wp04 => |n| {
        let (fx, _, r, repo) = setup_backup_repo();
        let bk = Backup::open(&repo).unwrap();
        assert_eq!(Store::open(&repo).err(), Some(Error::Domain), "{n}: cannot open repo as live Store");
        let store = fx.open();
        assert_eq!(fx.p(&store).read_backup(&bk, &r.source_id, false).unwrap(), t().as_bytes(), "{n}: text");
        assert_eq!(fx.p(&store).read_backup(&bk, &r.source_id, true).unwrap(), x(), "{n}: att");
    };

    t01_07_concurrent_manifest_a39_backup_unconfirmed_withdrawals_none_c_normal_wp04 => |n| {
        let (fx, _, r, repo) = setup_backup_repo();
        let bk = Backup::open(&repo).unwrap();
        let store = fx.open();
        let g = fx.g(&store);
        let w_tok = g.issue_withdrawer().unwrap();
        g.set_withdraw(&w_tok, &r.source_id, true).unwrap();
        store.authenticate(&w_tok).unwrap().withdraw("w_a39", &r.source_id, 1, "withdrawn after backup").unwrap();
        assert_eq!(fx.p(&store).read_backup(&bk, &r.source_id, false).err(), Some(Error::Denied), "{n}: newer withdrawal blocks read_backup");
    };

    t01_07_concurrent_manifest_a39_backup_lost_access_none_c_normal_wp04 => |n| {
        let (fx, _, r, repo) = setup_backup_repo();
        let bk = Backup::open(&repo).unwrap();
        let store = fx.open();
        fx.g(&store).set_read(&r.source_id, false).unwrap();
        assert_eq!(fx.p(&store).read_backup(&bk, &r.source_id, false).err(), Some(Error::Denied), "{n}: revoked owner");
        assert_eq!(fx.q(&store).read_backup(&bk, &r.source_id, false).err(), Some(Error::Denied), "{n}: guest");
    };

    t01_07_concurrent_manifest_a39_backup_explicit_gap_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let ru = fx.p(&store).append(C_U, u(), None).unwrap();
        let r1 = fx.p(&store).append(C, t(), None).unwrap();
        let dep = Entry {
            dependencies: vec![Span {
                source: r1.source_id.clone(),
                rev: 1,
                start: 0,
                end: 16,
            }],
            ..Entry::main("dependent-on-gap")
        };
        let r2 = store.append_events(&fx.creds.p, C2, &[dep]).unwrap();
        let repo = fx.ws.path().join("gap_repo");
        store.backup(&repo).unwrap();

        let detached = fx.ws.path().join("detached_gap");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        let d_r1 = sha(t().as_bytes());
        fs::remove_file(snap_dir.join("objects").join(&d_r1)).unwrap();
        let mp = snap_dir.join("manifest.json");
        let mut m: Map<String, Value> = serde_json::from_slice(&fs::read(&mp).unwrap()).unwrap();
        m.insert("missing".into(), json!([d_r1.clone()]));
        m.insert("complete".into(), json!(false));
        rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());

        let bk = Backup::open(&detached).unwrap();
        assert!(!bk.manifest().complete && bk.manifest().missing == vec![d_r1], "{n}: explicit gap");
        let p = fx.p(&store);
        assert_eq!(p.read_backup(&bk, &ru.source_id, false).unwrap(), u().as_bytes(), "{n}: independent ok");
        assert_eq!(p.read_backup(&bk, &r1.source_id, false).err(), Some(Error::MissingObject), "{n}: missing object");
        assert_eq!(p.read_backup(&bk, &r2.source_id, false).err(), Some(Error::MissingObject), "{n}: dependent blocked");
    };

    t01_07_concurrent_manifest_a39_backup_tampered_after_copy_none_c_normal_wp04 => |n| {
        let (fx, _, r, repo) = setup_backup_repo();
        let detached = fx.ws.path().join("detached_tamper");
        let (snap_dir, _) = clone_repo(&repo, &detached);
        let bk = Backup::open(&detached).unwrap();
        // Tamper object on disk AFTER Backup::open succeeded.
        rewrite_keep_mode(&snap_dir.join("objects").join(sha(x())), &flipped(x()));
        let store = fx.open();
        assert_eq!(fx.p(&store).read_backup(&bk, &r.source_id, true).err(), Some(Error::CorruptObject), "{n}: re-verified on read");
    };

    t01_07_concurrent_manifest_a39_backup_attempted_write_none_c_normal_wp04 => |n| {
        let (_fx, _, _, repo) = setup_backup_repo();
        let snap = fs::read_to_string(repo.join("current")).unwrap();
        let _bk = Backup::open(&repo).unwrap();
        assert_eq!(Store::open(&repo).err(), Some(Error::Domain), "{n}: repo cannot open as Store");
        assert_eq!(Store::open(&repo.join(&snap)).err(), Some(Error::Domain), "{n}: snapshot cannot open as Store");
        assert!(!repo.join(ACTIVE).exists() && !repo.join(&snap).join(ACTIVE).exists(), "{n}: no active");
        emit_fx(n, "static_proof", json!({ "capability": "write", "backup_api": "absent", "runtime_store_open": "Domain" }));
    };

    t01_07_concurrent_manifest_a39_backup_attempted_timer_none_c_normal_wp04 => |n| {
        let (_fx, _, _, repo) = setup_backup_repo();
        let _bk = Backup::open(&repo).unwrap();
        assert_eq!(Store::open(&repo).err(), Some(Error::Domain), "{n}: repo cannot start runtime");
        emit_fx(n, "static_proof", json!({ "capability": "timer", "backup_api": "absent", "runtime_store_open": "Domain" }));
    };

    t01_07_concurrent_manifest_a39_backup_attempted_dispatch_none_c_normal_wp04 => |n| {
        let (_fx, _, _, repo) = setup_backup_repo();
        let _bk = Backup::open(&repo).unwrap();
        assert_eq!(Store::open(&repo).err(), Some(Error::Domain), "{n}: repo cannot dispatch");
        emit_fx(n, "static_proof", json!({ "capability": "dispatch", "backup_api": "absent", "runtime_store_open": "Domain" }));
    };
}

// --------------------------------------------------- System path: backup (A2+A1)

row! {
    system_path_backup_a2_a1_end_to_end_wp04 => |n| {
        const C_MID: &str = "c_mid";
        const MID_TEXT: &str = "concurrent-backup-copy-mid-payload-distinct";

        let (fx, store) = Fx::new();
        let (e, es) = Fx::new();
        let ru = fx.p(&store).append(C_U, u(), None).unwrap();
        let r1 = fx.p(&store).append(C, t(), Some(x())).unwrap();
        let s1 = store.status().unwrap();
        let repo = fx.ws.path().join("sys_repo");
        let b1 = store.backup(&repo).unwrap();
        let snap1 = b1.manifest().snapshot_id.clone();

        // 1. Concurrent append during backup_copy with distinct body -> all-or-nothing snapshot b2.
        let store = Rc::new(store);
        let store_cb = Rc::clone(&store);
        let p_tok = fx.creds.p.clone();
        let fired = Rc::new(Cell::new(false));
        let fired_cb = fired.clone();
        let mid_receipt: Rc<std::cell::RefCell<Option<Receipt>>> = Rc::default();
        let mid_cb = mid_receipt.clone();
        probe::observe(move |stage| {
            if stage == "backup_copy" && !fired_cb.replace(true) {
                let r_m = store_cb
                    .authenticate(&p_tok)
                    .unwrap()
                    .append(C_MID, MID_TEXT, None)
                    .unwrap();
                *mid_cb.borrow_mut() = Some(r_m);
            }
        });
        let b2 = store.backup(&repo).unwrap();
        probe::observe(|_| {});
        assert!(fired.get(), "{n}: backup_copy hook fired");
        let r_mid = mid_receipt.borrow().clone().expect("c_mid committed");
        let s2 = store.status().unwrap();
        assert_eq!(deltas(&s1, &s2), ONE_TEXT, "{n}: c_mid committed on live store");
        assert_eq!(
            (r_mid.tx_seq, r_mid.event_seq),
            (s2.tx_head, s2.event_head),
            "{n}: c_mid receipt heads"
        );
        let m2 = b2.manifest();
        assert!(m2.complete && m2.missing.is_empty(), "{n}: concurrent backup_copy complete");
        let snap2 = m2.snapshot_id.clone();
        assert_ne!(snap1, snap2, "{n}: new snapshot published");
        assert!(
            m2.objects.iter().any(|o| o.source_id == ru.source_id && o.role == "text"),
            "{n}: ru present in b2"
        );
        assert!(
            m2.objects.iter().any(|o| o.source_id == r1.source_id && o.role == "attachment"),
            "{n}: r1 attachment present in b2"
        );
        let d_mid = sha(MID_TEXT.as_bytes());
        let has_mid_ref = m2.objects.iter().any(|o| {
            o.source_id == r_mid.source_id
                && o.role == "text"
                && o.digest == d_mid
                && o.length == MID_TEXT.len() as u64
        });
        let has_mid_digest = m2.objects.iter().any(|o| o.digest == d_mid);
        let mid_obj_exists = repo.join(&snap2).join("objects").join(&d_mid).exists();
        let snap2_db = Connection::open_with_flags(
            repo.join(&snap2).join(DB),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let has_mid_receipt: bool = snap2_db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM receipts WHERE command_id = ?1)",
                [C_MID],
                |row| row.get(0),
            )
            .unwrap();
        drop(snap2_db);
        let mid_in_b2 = m2.tx_head == s2.tx_head;
        if mid_in_b2 {
            assert!(
                m2.event_head == s2.event_head && has_mid_ref && mid_obj_exists && has_mid_receipt,
                "{n}: c_mid must be wholly included in b2"
            );
            assert_eq!(
                store
                    .authenticate(&fx.creds.p)
                    .unwrap()
                    .read_backup(&b2, &r_mid.source_id, false)
                    .unwrap(),
                MID_TEXT.as_bytes(),
                "{n}: c_mid readable from b2"
            );
        } else {
            assert!(
                m2.tx_head == s1.tx_head
                    && m2.event_head == s1.event_head
                    && !has_mid_ref
                    && !has_mid_digest
                    && !mid_obj_exists
                    && !has_mid_receipt,
                "{n}: c_mid must be wholly excluded from b2"
            );
            assert_eq!(
                store
                    .authenticate(&fx.creds.p)
                    .unwrap()
                    .read_backup(&b2, &r_mid.source_id, false)
                    .err(),
                Some(Error::MissingObject),
                "{n}: excluded c_mid absent from b2"
            );
        }
        drop(store);

        // 2. SIGKILL before_manifest_publish -> current stays at snap2.
        let cut_w = kill_child(n, "backup", &fx.dir, Some(&repo), "before_manifest_publish");
        assert_eq!(cut_w["op"], json!("backup"), "{n}: backup cut op");
        assert!(cut_w["key"].is_null(), "{n}: backup cut has no business key");
        assert_eq!(cut_w["target"]["prev_snapshot"], json!(snap2), "{n}: prev snapshot");
        assert_eq!(fs::read_to_string(repo.join("current")).unwrap(), snap2, "{n}: current unchanged on cut");
        assert_eq!(Backup::open(&repo).unwrap().manifest(), b2.manifest(), "{n}: snap2 intact");

        // 3. Known missing DB + high writer_floor never auto-init, downgrade, or write.
        let db_saved = fx.ws.path().join("db_saved");
        fs::rename(fx.path(DB), &db_saved).unwrap();
        assert!(matches!(Store::open(&fx.dir).err(), Some(Error::Domain | Error::Storage)), "{n}: missing db refused");
        assert_eq!(Store::create(&fx.dir).err(), Some(Error::Domain), "{n}: no auto-init");
        assert!(!fx.path(DB).exists(), "{n}: db not recreated");
        let diag = inspect_start(&fx.dir, StartMode::Reopen);
        assert!(!diag.ready && diag.error.is_some(), "{n}: inspect_start reports fault");
        // Unrelated healthy domain e continues writing and reading.
        let re = e.p(&es).append(C, u(), None).unwrap();
        readback_u(n, &e.p(&es), &re.source_id);

        // Detached offline verification of backup (no active, no runtime authority).
        let detached = fx.ws.path().join("detached_sys");
        let (det_snap, _) = clone_repo(&repo, &detached);
        assert!(!detached.join(ACTIVE).exists() && !det_snap.join(ACTIVE).exists(), "{n}: no active");
        assert_eq!(Store::open(&detached).err(), Some(Error::Domain), "{n}: no runtime authority");
        let off = Backup::open(&detached).unwrap();
        assert_eq!(off.manifest(), b2.manifest(), "{n}: detached manifest matches b2");
        assert_eq!(sha_file(&det_snap.join(DB)), off.manifest().database_digest, "{n}: db digest");

        // High writer_floor check on restored DB.
        fs::rename(&db_saved, fx.path(DB)).unwrap();
        let orig_active = fs::read(fx.path(ACTIVE)).unwrap();
        // v3: the writer floor is 3 (formerly 2 in WP05); `supported + 1` stays incompatible.
        let mut am: Map<String, Value> = serde_json::from_slice(&orig_active).unwrap();
        assert_eq!(am["writer_floor"], json!(3), "{n}: v3 writer_floor control");
        am.insert("writer_floor".into(), json!(4));
        rewrite_keep_mode(&fx.path(ACTIVE), &serde_json::to_vec(&am).unwrap());
        let insp = Store::inspect(&fx.dir).unwrap();
        assert!(!insp.writable_format && insp.writer_floor == 4, "{n}: high floor decodable read-only");
        assert_eq!(Store::open(&fx.dir).err(), Some(Error::Domain), "{n}: high floor refused");
        // Unrelated healthy domain e continues writing and reading specifically during writer-floor refusal.
        const E_FLOOR_KEY: &str = "c_e_during_high_floor";
        const E_FLOOR_TEXT: &str = "healthy-domain-e-during-writer-floor-refusal";
        let e_s_before_floor = es.status().unwrap();
        let pe_floor = e.p(&es);
        let re_floor = pe_floor.append(E_FLOOR_KEY, E_FLOOR_TEXT, None).unwrap();
        assert_eq!(
            deltas(&e_s_before_floor, &es.status().unwrap()),
            ONE_TEXT,
            "{n}: independent e write during high writer_floor refusal"
        );
        let re_floor_body = pe_floor
            .read(&re_floor.source_id, 0, E_FLOOR_TEXT.len())
            .unwrap();
        assert!(
            re_floor_body.done && re_floor_body.bytes == E_FLOOR_TEXT.as_bytes(),
            "{n}: independent e readback during high writer_floor refusal"
        );
        rewrite_keep_mode(&fx.path(ACTIVE), &orig_active);

        // 4. Original domain recovers, verifies original + c_mid receipts and idempotent replay, and accepts next write/read.
        let store = fx.open();
        assert_eq!(store.status().unwrap(), s2, "{n}: exact heads preserved across reopen");
        let p = fx.p(&store);
        assert_eq!(p.receipt(C).unwrap(), Some(r1.clone()), "{n}: original receipt");
        assert_eq!(p.receipt(C_U).unwrap(), Some(ru.clone()), "{n}: ru receipt");
        assert_eq!(p.receipt(C_MID).unwrap(), Some(r_mid.clone()), "{n}: c_mid receipt after reopen");
        assert_eq!(
            p.append(C_MID, MID_TEXT, None).unwrap(),
            r_mid,
            "{n}: c_mid same-key replay after reopen"
        );
        assert_eq!(store.status().unwrap(), s2, "{n}: c_mid replay did not advance heads");
        assert_eq!(
            p.read(&r_mid.source_id, 0, MID_TEXT.len()).unwrap().bytes,
            MID_TEXT.as_bytes(),
            "{n}: c_mid readback"
        );
        if mid_in_b2 {
            assert_eq!(
                p.read_backup(&off, &r_mid.source_id, false).unwrap(),
                MID_TEXT.as_bytes(),
                "{n}: detached backup has c_mid"
            );
        } else {
            assert_eq!(
                p.read_backup(&off, &r_mid.source_id, false).err(),
                Some(Error::MissingObject),
                "{n}: detached backup excludes c_mid"
            );
        }
        readback(n, &p, &r1);
        readback_u(n, &p, &ru.source_id);
        emit_fx(
            n,
            "cold_open_verified",
            json!({
                "pid": cut_w["pid"],
                "op": cut_w["op"],
                "stage": "before_manifest_publish",
                "signal": 9,
                "active_snapshot": snap2,
                "mid_key": C_MID,
                "mid_in_b2": mid_in_b2,
                "mid_tx": r_mid.tx_seq,
                "live_tx_head": s2.tx_head
            }),
        );
        let r_next = p.append("c_after_sys", "post-recovery-entry", None).unwrap();
        assert_eq!(p.read(&r_next.source_id, 0, 64).unwrap().bytes, b"post-recovery-entry", "{n}: next write/read");
    };
}

// -------------------------------------------- edgeBackup coverage follow-up

row! {
    t01_07_concurrent_manifest_a35_backup_repo_parent_overlap_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        let s0 = store.status().unwrap();
        let good_repo = fx.ws.path().join("good_repo");
        let b1 = store.backup(&good_repo).unwrap();

        // Self directory overlap: root.starts_with(&dir.root) && dir.root.starts_with(&root).
        assert_eq!(store.backup(&fx.dir).err(), Some(Error::Domain), "{n}: repo == live dir");
        assert!(!fx.dir.join(".capture").exists() && !fx.dir.join("current").exists(), "{n}: live dir untouched on self");

        // Nested child overlap: root.starts_with(&dir.root).
        let nested = fx.dir.join("nested_repo");
        assert_eq!(store.backup(&nested).err(), Some(Error::Domain), "{n}: repo inside live dir");
        assert!(!nested.exists(), "{n}: nested repo not created");

        // Parent directory overlap: dir.root.starts_with(&root).
        let parent = fx.dir.parent().unwrap().to_path_buf();
        assert_eq!(store.backup(&parent).err(), Some(Error::Domain), "{n}: repo is parent of live dir");
        assert!(!parent.join(".capture").exists() && !parent.join("current").exists(), "{n}: parent untouched");

        assert_eq!(store.status().unwrap(), s0, "{n}: live status unchanged");
        assert_eq!(Backup::open(&good_repo).unwrap().manifest(), b1.manifest(), "{n}: prior good backup preserved");
        let b2 = store.backup(&good_repo).unwrap();
        assert_eq!(fx.p(&store).read_backup(&b2, &r.source_id, true).unwrap(), x(), "{n}: subsequent backup ok");
    };

    t01_07_concurrent_manifest_a35_backup_repo_privacy_and_nonempty_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();

        // Empty caller-supplied non-private directory is tightened to 0o700 and initialized.
        let empty_pub = fx.ws.path().join("empty_pub");
        fs::create_dir(&empty_pub).unwrap();
        fs::set_permissions(&empty_pub, fs::Permissions::from_mode(0o755)).unwrap();
        let b_empty = store.backup(&empty_pub).unwrap();
        assert_eq!(
            fs::metadata(&empty_pub).unwrap().permissions().mode() & 0o777,
            0o700,
            "{n}: empty non-private dir tightened to 0o700"
        );
        assert_eq!(Backup::open(&empty_pub).unwrap().manifest(), b_empty.manifest(), "{n}: empty repo verified");

        // Non-empty non-private directory is rejected without tightening or deleting files.
        let nonempty_pub = fx.ws.path().join("nonempty_pub");
        fs::create_dir(&nonempty_pub).unwrap();
        fs::set_permissions(&nonempty_pub, fs::Permissions::from_mode(0o755)).unwrap();
        let keep = nonempty_pub.join("keep.txt");
        fs::write(&keep, b"unrelated-caller-file").unwrap();
        assert_eq!(store.backup(&nonempty_pub).err(), Some(Error::Domain), "{n}: nonempty non-private rejected");
        assert_eq!(
            fs::metadata(&nonempty_pub).unwrap().permissions().mode() & 0o077,
            0o055,
            "{n}: rejected dir mode preserved"
        );
        assert_eq!(fs::read(&keep).unwrap(), b"unrelated-caller-file", "{n}: unrelated file preserved");
        assert!(!nonempty_pub.join(".capture").exists() && !nonempty_pub.join("current").exists(), "{n}: no repo artifacts");

        // Existing valid backup repo with widened permissions rejects new backup and preserves prior good backup.
        let snap1 = b_empty.manifest().snapshot_id.clone();
        fs::set_permissions(&empty_pub, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(store.backup(&empty_pub).err(), Some(Error::Domain), "{n}: widened existing repo rejected");
        assert_eq!(fs::read_to_string(empty_pub.join("current")).unwrap(), snap1, "{n}: current preserved");
        fs::set_permissions(&empty_pub, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(Backup::open(&empty_pub).unwrap().manifest(), b_empty.manifest(), "{n}: prior backup intact");
        let b_after = store.backup(&empty_pub).unwrap();
        assert_eq!(fx.p(&store).read_backup(&b_after, &r.source_id, true).unwrap(), x(), "{n}: follow-up backup ok");
    };

    t01_07_concurrent_manifest_a35_backup_repo_existing_marker_or_db_wp04 => |n| {
        let (fx, store) = Fx::new();
        fx.p(&store).append(C, t(), Some(x())).unwrap();

        // Private dir containing an existing `active` marker is refused untouched.
        let with_active = fx.ws.path().join("with_active");
        fs::create_dir(&with_active).unwrap();
        fs::set_permissions(&with_active, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(with_active.join(ACTIVE), b"existing-active-marker").unwrap();
        assert_eq!(store.backup(&with_active).err(), Some(Error::Domain), "{n}: existing active marker refused");
        assert_eq!(fs::read(with_active.join(ACTIVE)).unwrap(), b"existing-active-marker", "{n}: active untouched");
        assert!(!with_active.join(".capture").exists() && !with_active.join("current").exists(), "{n}: no artifacts");

        // Private dir containing an existing `core.sqlite3` is refused untouched.
        let with_db = fx.ws.path().join("with_db");
        fs::create_dir(&with_db).unwrap();
        fs::set_permissions(&with_db, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(with_db.join(DB), b"existing-db-bytes").unwrap();
        assert_eq!(store.backup(&with_db).err(), Some(Error::Domain), "{n}: existing db refused");
        assert_eq!(fs::read(with_db.join(DB)).unwrap(), b"existing-db-bytes", "{n}: db untouched");
        assert!(!with_db.join(".capture").exists() && !with_db.join("current").exists(), "{n}: no artifacts");

        // Hard-linked `.capture` lease (nlink != 1) is refused and preserves prior good backup.
        let repo = fx.ws.path().join("lease_repo");
        let b1 = store.backup(&repo).unwrap();
        let snap1 = b1.manifest().snapshot_id.clone();
        let alias = fx.ws.path().join("capture_alias");
        fs::hard_link(repo.join(".capture"), &alias).unwrap();
        assert_eq!(store.backup(&repo).err(), Some(Error::Domain), "{n}: hard-linked .capture refused");
        assert_eq!(fs::read_to_string(repo.join("current")).unwrap(), snap1, "{n}: current preserved");
        assert_eq!(Backup::open(&repo).unwrap().manifest(), b1.manifest(), "{n}: prior backup intact");
        fs::remove_file(&alias).unwrap();
        let b2 = store.backup(&repo).unwrap();
        assert_ne!(b2.manifest().snapshot_id, snap1, "{n}: subsequent backup succeeds after unlinking alias");
    };

    t01_07_concurrent_manifest_a35_backup_repo_wrong_domain_reuse_wp04 => |n| {
        let (fx1, store1) = Fx::new();
        let (fx2, store2) = Fx::new();
        let r1 = fx1.p(&store1).append(C, t(), Some(x())).unwrap();
        let _r2 = fx2.p(&store2).append(C, u(), None).unwrap();
        let s2 = store2.status().unwrap();

        let repo = fx1.ws.path().join("domain1_repo");
        let b1 = store1.backup(&repo).unwrap();
        let snap1 = b1.manifest().snapshot_id.clone();

        // Wrong-domain reuse is rejected without touching fx1's snapshot or fx2's state.
        assert_eq!(store2.backup(&repo).err(), Some(Error::Domain), "{n}: wrong-domain repo reuse refused");
        assert_eq!(fs::read_to_string(repo.join("current")).unwrap(), snap1, "{n}: fx1 current preserved");
        assert_eq!(Backup::open(&repo).unwrap().manifest(), b1.manifest(), "{n}: fx1 manifest preserved");
        assert_eq!(store2.status().unwrap(), s2, "{n}: fx2 live status unchanged");
        assert_eq!(fx1.p(&store1).read_backup(&b1, &r1.source_id, true).unwrap(), x(), "{n}: fx1 read_backup ok");

        // fx1 can still publish a follow-up backup to its own repo.
        let b1_next = store1.backup(&repo).unwrap();
        assert_ne!(b1_next.manifest().snapshot_id, snap1, "{n}: fx1 follow-up backup published");
    };

    t01_07_concurrent_manifest_a37_backup_pointer_and_manifest_fields_wp04 => |n| {
        let (fx, _, _, repo) = setup_backup_repo();
        let detached = fx.ws.path().join("detached_fields");
        let (snap_dir, snap_id) = clone_repo(&repo, &detached);

        // Invalid `current` pointer (not an issued_id).
        rewrite_keep_mode(&detached.join("current"), b"not-an-issued-id");
        assert_eq!(Backup::open(&detached).err(), Some(Error::Domain), "{n}: non-issued current pointer");
        rewrite_keep_mode(&detached.join("current"), snap_id.as_bytes());
        assert!(Backup::open(&detached).is_ok(), "{n}: restored current");

        // Bad decoder_version (WP05: supported + 1).
        let mp = snap_dir.join("manifest.json");
        let orig_m = fs::read(&mp).unwrap();
        let mut m: Map<String, Value> = serde_json::from_slice(&orig_m).unwrap();
        m.insert("decoder_version".into(), json!(BK_DECODER + 1));
        rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());
        assert_eq!(Backup::open(&detached).err(), Some(Error::Domain), "{n}: decoder_version != {BK_DECODER}");
        rewrite_keep_mode(&mp, &orig_m);

        // Bad format string (the next whole format after the current v3).
        let mut m: Map<String, Value> = serde_json::from_slice(&orig_m).unwrap();
        m.insert("format".into(), json!(BK_FORMAT_NEXT));
        rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());
        assert_eq!(Backup::open(&detached).err(), Some(Error::Domain), "{n}: format != {BK_FORMAT}");
        rewrite_keep_mode(&mp, &orig_m);

        // Tampered FORMAT.txt contents.
        let fmt_path = snap_dir.join("FORMAT.txt");
        let orig_fmt = fs::read(&fmt_path).unwrap();
        rewrite_keep_mode(&fmt_path, b"corrupted format notes");
        assert_eq!(Backup::open(&detached).err(), Some(Error::Domain), "{n}: FORMAT.txt mismatch");
        rewrite_keep_mode(&fmt_path, &orig_fmt);

        assert!(Backup::open(&detached).is_ok(), "{n}: restored detached copy verifies");
        assert!(Backup::open(&repo).is_ok(), "{n}: pristine repo untouched");
    };

    t01_07_concurrent_manifest_a36_backup_header_and_file_guards_wp04 => |n| {
        let (fx, _, _, repo) = setup_backup_repo();

        // 1. Symlinked object triggers O_NOFOLLOW (e.kind() != NotFound -> Error::Storage).
        let det_sym = fx.ws.path().join("detached_symlink");
        let (sym_snap, _) = clone_repo(&repo, &det_sym);
        let target_obj = sym_snap.join("objects").join(sha(x()));
        let outside = fx.ws.path().join("outside_target");
        fs::write(&outside, x()).unwrap();
        fs::remove_file(&target_obj).unwrap();
        std::os::unix::fs::symlink(&outside, &target_obj).unwrap();
        assert_eq!(Backup::open(&det_sym).err(), Some(Error::Storage), "{n}: symlinked object -> Storage");

        // 2. Hard-linked object (meta.nlink() != 1 -> Error::CorruptObject).
        let det_link = fx.ws.path().join("detached_hardlink");
        let (link_snap, _) = clone_repo(&repo, &det_link);
        let link_obj = link_snap.join("objects").join(sha(x()));
        let alias = fx.ws.path().join("obj_alias");
        fs::hard_link(&link_obj, &alias).unwrap();
        assert_eq!(Backup::open(&det_link).err(), Some(Error::CorruptObject), "{n}: hard-linked object -> CorruptObject");
        fs::remove_file(&alias).unwrap();
        assert!(Backup::open(&det_link).is_ok(), "{n}: unlinked object verifies");

        // 3. Non-SQLite header bytes (with matching database_digest -> Error::Domain).
        let det_hdr = fx.ws.path().join("detached_bad_hdr");
        let (hdr_snap, _) = clone_repo(&repo, &det_hdr);
        let db_path = hdr_snap.join(DB);
        let mp = hdr_snap.join("manifest.json");
        let orig_db = fs::read(&db_path).unwrap();
        let orig_m = fs::read(&mp).unwrap();
        let fake_db = b"NOT-SQLITE-HEADER-0123456789";
        rewrite_keep_mode(&db_path, fake_db);
        let mut m: Map<String, Value> = serde_json::from_slice(&orig_m).unwrap();
        m.insert("database_digest".into(), json!(sha(fake_db)));
        rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());
        assert_eq!(Backup::open(&det_hdr).err(), Some(Error::Domain), "{n}: invalid SQLite magic header");

        // 4. WAL journal version bytes [2, 2] at header[18..20] (with matching database_digest -> Error::Domain).
        let mut wal_db = orig_db.clone();
        wal_db[18] = 2;
        wal_db[19] = 2;
        rewrite_keep_mode(&db_path, &wal_db);
        let mut m: Map<String, Value> = serde_json::from_slice(&orig_m).unwrap();
        m.insert("database_digest".into(), json!(sha(&wal_db)));
        rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());
        assert_eq!(Backup::open(&det_hdr).err(), Some(Error::Domain), "{n}: non-DELETE header[18..20] refused");

        rewrite_keep_mode(&db_path, &orig_db);
        rewrite_keep_mode(&mp, &orig_m);
        assert!(Backup::open(&det_hdr).is_ok(), "{n}: restored detached copy verifies");
        assert!(Backup::open(&repo).is_ok(), "{n}: pristine repo untouched");
    };

    t01_07_concurrent_manifest_a39_backup_stale_live_and_swapped_manifest_wp04 => |n| {
        // 1. Swapped snapshot on disk after Backup::open (m.database_digest != self.manifest.database_digest).
        let (fx, store) = Fx::new();
        let r1 = fx.p(&store).append(C, t(), Some(x())).unwrap();
        let repo1 = fx.ws.path().join("repo1");
        let _b1 = store.backup(&repo1).unwrap();
        let detached = fx.ws.path().join("detached_swap");
        let (det_snap, snap1) = clone_repo(&repo1, &detached);
        let bk1 = Backup::open(&detached).unwrap();

        let _r2 = fx.p(&store).append(C2, u(), None).unwrap();
        let repo2 = fx.ws.path().join("repo2");
        let b2 = store.backup(&repo2).unwrap();
        let snap2_dir = repo2.join(&b2.manifest().snapshot_id);
        let new_db = fs::read(snap2_dir.join(DB)).unwrap();
        rewrite_keep_mode(&det_snap.join(DB), &new_db);
        for entry in fs::read_dir(snap2_dir.join("objects")).unwrap() {
            let entry = entry.unwrap();
            let dst = det_snap.join("objects").join(entry.file_name());
            if !dst.exists() {
                fs::copy(entry.path(), &dst).unwrap();
                fs::set_permissions(&dst, fs::Permissions::from_mode(0o400)).unwrap();
            }
        }
        let mut m2: Map<String, Value> =
            serde_json::from_slice(&fs::read(snap2_dir.join("manifest.json")).unwrap()).unwrap();
        m2.insert("snapshot_id".into(), json!(snap1));
        rewrite_keep_mode(&det_snap.join("manifest.json"), &serde_json::to_vec(&m2).unwrap());
        assert_eq!(
            fx.p(&store).read_backup(&bk1, &r1.source_id, false).err(),
            Some(Error::Domain),
            "{n}: swapped valid snapshot with different database_digest refused"
        );
        drop(store);

        // 2. Stale live domain (live.tx_head < m.tx_head / live.event_head < m.event_head).
        let (fx_t, store_t) = Fx::new();
        let rt1 = fx_t.p(&store_t).append(C, t(), Some(x())).unwrap();
        drop(store_t);
        let stale_tx_dir = fx_t.ws.path().join("stale_tx_dir");
        copy_tree(&fx_t.dir, &stale_tx_dir);
        let store_t = fx_t.open();
        let _rt2 = fx_t.p(&store_t).append(C2, u(), None).unwrap();
        let repo_t = fx_t.ws.path().join("repo_t");
        let bk_t = store_t.backup(&repo_t).unwrap();
        drop(store_t);
        let stale_tx_store = Store::open(&stale_tx_dir).unwrap();
        assert!(stale_tx_store.status().unwrap().tx_head < bk_t.manifest().tx_head, "{n}: live tx_head older");
        assert!(stale_tx_store.status().unwrap().event_head < bk_t.manifest().event_head, "{n}: live event_head older");
        assert_eq!(
            stale_tx_store
                .authenticate(&fx_t.creds.p)
                .unwrap()
                .read_backup(&bk_t, &rt1.source_id, false)
                .err(),
            Some(Error::Domain),
            "{n}: stale live tx/event head rejected against newer backup"
        );
        drop(stale_tx_store);

        // 3. Stale grant_revision with identical tx_head and event_head (live.grant_revision < verified.grant_revision).
        let (fx_g, store_g) = Fx::new();
        let rg1 = fx_g.p(&store_g).append(C, t(), Some(x())).unwrap();
        drop(store_g);
        let stale_g_dir = fx_g.ws.path().join("stale_g_dir");
        copy_tree(&fx_g.dir, &stale_g_dir);
        let store_g = fx_g.open();
        fx_g.g(&store_g).set_read(&rg1.source_id, false).unwrap();
        fx_g.g(&store_g).set_read(&rg1.source_id, true).unwrap();
        let repo_g = fx_g.ws.path().join("repo_g");
        let bk_g = store_g.backup(&repo_g).unwrap();
        let s_after_g = store_g.status().unwrap();
        drop(store_g);
        let stale_g_store = Store::open(&stale_g_dir).unwrap();
        let s_stale_g = stale_g_store.status().unwrap();
        assert_eq!(
            (s_stale_g.tx_head, s_stale_g.event_head),
            (bk_g.manifest().tx_head, bk_g.manifest().event_head),
            "{n}: heads identical to isolate grant_revision"
        );
        assert!(s_stale_g.grant_revision < s_after_g.grant_revision, "{n}: stale grant_revision strictly lower");
        assert_eq!(
            stale_g_store
                .authenticate(&fx_g.creds.p)
                .unwrap()
                .read_backup(&bk_g, &rg1.source_id, false)
                .err(),
            Some(Error::Domain),
            "{n}: stale live grant_revision rejected against newer backup"
        );
    };
}
