//! WP04-A CAS object publication, verification, repair and whole-object closure
//! rows: a23–a30.
//!
//! Each `#[test]` corresponds to one CSV row in `WP04-A.csv` (first 9 columns,
//! lowercase, hyphens normalized to underscores). Every row runs on its own
//! disposable domain under `WP04_TEST_ROOT` (or a private tempdir).
//!
//! Scope notes and honest gaps:
//! - a24 `cross_device`: requires a second local mount; if unavailable on this
//!   host, records `NOT_TESTED` without substituting symlink/hardlink checks.
//! - a25 `short_write`: uses `probe::fail_next("temp_mid_write")` (injected
//!   mid-write interruption, not a kernel short-write return).
//! - a27 `wrong_length` (declared-length mismatch without file-length change)
//!   and a30 `missing_reverse_edge`: direct DB mutation is forbidden; tested on
//!   offline backup manifest copies while noting direct live DB mutation is
//!   unreachable by contract.
//! - a31–a32 (15 chunking rows): optional out in WP04 (`domain::Role` only
//!   supports `Text`/`Attachment` in `whole-v1`).

use crate::{
    Backup, Credentials, Error, Handle, Receipt, Recovery, SourceId, Status, Store, probe,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, symlink};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::{OnceLock, mpsc};
use std::time::Duration;

const C: &str = "c";
const C2: &str = "c2";
const C_U: &str = "c_u";
const T_LEN: usize = 600;
const ONE_WITH_X: [i128; 6] = [1, 1, 1, 1, 1, 2];
const PUBLISH_STAGES: [&str; 9] = [
    "temp_mid_write",
    "before_file_sync",
    "after_file_sync",
    "before_publish",
    "after_publish",
    "before_directory_sync",
    "after_directory_sync",
    "before_parent_sync",
    "after_parent_sync",
];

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

fn ab() -> &'static [u8] {
    static AB: OnceLock<Vec<u8>> = OnceLock::new();
    AB.get_or_init(|| [t().as_bytes(), x()].concat())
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
    b.prefix("wp04-cas-");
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

fn readback_all(n: &str, h: &Handle<'_>, r: &Receipt, want_t: &str, want_x: &[u8]) {
    let p = h
        .read(&r.source_id, 0, want_t.len())
        .unwrap_or_else(|e| panic!("{n}: read: {e:?}"));
    assert!(
        p.done && p.bytes == want_t.as_bytes() && p.digest == sha(want_t.as_bytes()),
        "{n}: T readback"
    );
    let a = h
        .attachment(&r.source_id)
        .unwrap_or_else(|e| panic!("{n}: attachment: {e:?}"));
    assert!(a == want_x, "{n}: X readback (len {})", a.len());
    // Also verify paged binary read covers the whole attachment cleanly.
    let mut got = Vec::with_capacity(want_x.len());
    let mut off = 0usize;
    loop {
        let page = h
            .read_binary(&r.source_id, off, 65_536)
            .unwrap_or_else(|e| panic!("{n}: read_binary@{off}: {e:?}"));
        assert_eq!(page.start, off, "{n}: binary page start");
        assert_eq!(page.length, want_x.len(), "{n}: binary page length");
        assert_eq!(page.digest, sha(want_x), "{n}: binary page digest");
        got.extend_from_slice(&page.bytes);
        if page.done {
            assert_eq!(page.next, None, "{n}: binary done next");
            break;
        }
        off = page.next.expect("next offset");
    }
    assert!(got == want_x, "{n}: paged binary read mismatch");
}

fn readback(n: &str, h: &Handle<'_>, r: &Receipt) {
    readback_all(n, h, r, t(), x());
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

fn find_single_tmp(objects_dir: &Path) -> PathBuf {
    let mut tmps: Vec<PathBuf> = fs::read_dir(objects_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with('.') && s.ends_with(".tmp"))
        })
        .collect();
    assert_eq!(
        tmps.len(),
        1,
        "expected 1 temp file in {}: {tmps:?}",
        objects_dir.display()
    );
    tmps.pop().unwrap()
}

fn list_tmps(objects_dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(objects_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with('.') && s.ends_with(".tmp"))
        })
        .collect()
}

fn list_damaged(objects_dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(objects_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with(".damaged-"))
        })
        .collect()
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

fn emit_fx(n: &str, kind: &str, data: Value) {
    eprintln!("{}", json!({ "test": n, "kind": kind, "data": data }));
}

// --------------------------------------------------------- SIGKILL child

const ENV_CHILD: &str = "WP04_CAS_CHILD";
const ENV_DIR: &str = "WP04_CAS_DIR";
const ENV_CUT: &str = "WP04_CAS_CUT";
const HIT: &str = "WP04-CAS-HIT ";

fn lib_name(n: &str) -> String {
    let m = module_path!();
    format!("{}::{n}", m.split_once("::").map_or(m, |p| p.1))
}

/// Child side: open d, authenticate p and append (c, T, X), parking at the
/// 2nd occurrence (attachment X) of the publish stage named by `ENV_CUT`.
fn child_entry(n: &str) -> bool {
    let Ok(target) = std::env::var(ENV_CHILD) else {
        return false;
    };
    assert_eq!(target, lib_name(n), "child routed to wrong test");
    let dir = PathBuf::from(std::env::var(ENV_DIR).unwrap());
    let cut = std::env::var(ENV_CUT).unwrap();
    let creds: Credentials = serde_json::from_slice(&fs::read(creds_path(&dir)).unwrap()).unwrap();
    let store = Store::open(&dir).expect("child open");
    let p = store.authenticate(&creds.p).unwrap();
    let at = cut.clone();
    let hits = Rc::new(Cell::new(0usize));
    let hits_cb = Rc::clone(&hits);
    probe::observe(move |stage| {
        if stage == at {
            let k = hits_cb.get() + 1;
            hits_cb.set(k);
            // Text is 1st occurrence, attachment X is 2nd occurrence on a fresh domain.
            if k == 2 {
                park(stage, C, k, "attachment", &sha(x()));
            }
        }
    });
    let r = p.append(C, t(), Some(x()));
    probe::observe(|_| {});
    eprintln!(
        "cut {cut} not reached (hits={}); append ok={}",
        hits.get(),
        r.is_ok()
    );
    true
}

fn park(stage: &str, key: &str, occurrence: usize, role: &str, digest: &str) -> ! {
    let w = json!({
        "pid": std::process::id(),
        "stage": stage,
        "key": key,
        "occurrence": occurrence,
        "role": role,
        "digest": digest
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

fn kill_at_publish(n: &str, dir: &Path, cut: &str) -> Value {
    let name = lib_name(n);
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(ENV_CHILD, &name)
        .env(ENV_DIR, dir)
        .env(ENV_CUT, cut)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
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
            let mut err = String::new();
            let _ = child.stderr.take().unwrap().read_to_string(&mut err);
            panic!("{n}: no cut-hit at {cut} ({e:?}); child stderr: {err}");
        }
    };
    assert_eq!(witness["pid"], json!(child.id()), "{n}: witness pid");
    assert_eq!(witness["key"], json!(C), "{n}: witness original key");
    assert_eq!(
        witness["occurrence"],
        json!(2),
        "{n}: must hit 2nd (attachment) occurrence"
    );
    assert_eq!(witness["role"], json!("attachment"), "{n}: witness role");
    assert_eq!(
        witness["digest"],
        json!(sha(x())),
        "{n}: witness object digest"
    );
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

// --------------------------------------------------- a23 publish cuts

fn a23_crash_cut(n: &str, stage: &str) {
    let (fx, store) = Fx::new();
    let ru = fx.p(&store).append(C_U, u(), None).unwrap();
    let s0 = store.status().unwrap();
    drop(store);

    let w = kill_at_publish(n, &fx.dir, stage);
    assert_eq!(w["stage"], json!(stage), "{n}: cut stage");

    let store = fx.open();
    assert_eq!(
        store.status().unwrap(),
        s0,
        "{n}: Σ must be unchanged after publish cut {stage}"
    );
    let p = fx.p(&store);
    assert_eq!(
        p.receipt(C).unwrap(),
        None,
        "{n}: temp/orphan must not constitute commit"
    );
    readback_u(n, &p, &ru.source_id);

    let r = match p.recover(C, t(), Some(x())).unwrap() {
        Recovery::Reentered(r) => r,
        other => panic!("{n}: expected reentry after {stage}, got {other:?}"),
    };
    let s1 = store.status().unwrap();
    assert_eq!(
        deltas(&s0, &s1),
        ONE_WITH_X,
        "{n}: exactly one source and two references"
    );
    readback(n, &p, &r);

    // Verify unique reverse edges via backup manifest objects.
    let repo = fx.ws.path().join("verify_bk");
    let bk = store.backup(&repo).unwrap();
    let att_edges: Vec<_> = bk
        .manifest()
        .objects
        .iter()
        .filter(|o| o.source_id == r.source_id && o.role == "attachment")
        .collect();
    assert_eq!(att_edges.len(), 1, "{n}: unique attachment reverse edge");
    assert_eq!(att_edges[0].digest, sha(x()), "{n}: attachment digest");
    assert_eq!(
        att_edges[0].length,
        x().len() as u64,
        "{n}: attachment length"
    );
    emit_fx(
        n,
        "fx09",
        json!({
            "cut": stage,
            "pid": w["pid"],
            "signal": 9,
            "key": C,
            "role": "attachment",
            "digest": sha(x()),
            "cold_open": true,
            "lookup": "absent",
            "action": "reenter",
            "tx": r.tx_seq,
            "source_id": r.source_id.0
        }),
    );
}

row! {
    t01_03_publish_cut_a23_append_published_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s0 = store.status().unwrap();
        let stages: Rc<RefCell<Vec<&'static str>>> = Rc::default();
        let st_cb = stages.clone();
        probe::observe(move |s| st_cb.borrow_mut().push(s));
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        probe::observe(|_| {});
        let seen = stages.borrow();
        for st in PUBLISH_STAGES {
            assert_eq!(
                seen.iter().filter(|x| **x == st).count(),
                2,
                "{n}: {st} should fire for text then attachment: {seen:?}"
            );
        }
        assert_eq!(deltas(&s0, &store.status().unwrap()), ONE_WITH_X, "{n}");
        assert!(list_tmps(&fx.path("objects")).is_empty(), "{n}: leftover temp files");
        readback(n, &fx.p(&store), &r);
        drop(store);
        let store = fx.open();
        readback(n, &fx.p(&store), &r);
    };
    t01_03_publish_cut_a23_append_crash_temp_mid_write_c_normal_wp04 => |n| a23_crash_cut(n, "temp_mid_write");
    t01_03_publish_cut_a23_append_crash_before_file_sync_c_normal_wp04 => |n| a23_crash_cut(n, "before_file_sync");
    t01_03_publish_cut_a23_append_crash_after_file_sync_c_normal_wp04 => |n| a23_crash_cut(n, "after_file_sync");
    t01_03_publish_cut_a23_append_crash_before_publish_c_normal_wp04 => |n| a23_crash_cut(n, "before_publish");
    t01_03_publish_cut_a23_append_crash_after_publish_c_normal_wp04 => |n| a23_crash_cut(n, "after_publish");
    t01_03_publish_cut_a23_append_crash_before_directory_sync_c_normal_wp04 => |n| a23_crash_cut(n, "before_directory_sync");
    t01_03_publish_cut_a23_append_crash_after_directory_sync_c_normal_wp04 => |n| a23_crash_cut(n, "after_directory_sync");
    t01_03_publish_cut_a23_append_crash_before_parent_sync_c_normal_wp04 => |n| a23_crash_cut(n, "before_parent_sync");
    t01_03_publish_cut_a23_append_crash_after_parent_sync_c_normal_wp04 => |n| a23_crash_cut(n, "after_parent_sync");
}

// --------------------------------------------------- a24 safe publication

fn a24_mutate_temp(
    n: &str,
    target_stage: &'static str,
    want_err: Error,
    mutate: impl FnOnce(&Fx, &Path) + 'static,
) {
    let (fx, store) = Fx::new();
    let ru = fx.p(&store).append(C_U, u(), None).unwrap();
    let s0 = store.status().unwrap();
    let hits = Rc::new(Cell::new(0usize));
    let fired = Rc::new(Cell::new(false));
    let mutate_cell = RefCell::new(Some(mutate));
    let objects_dir = fx.path("objects");
    let ws_path = fx.ws.path().to_path_buf();
    let dir_path = fx.dir.clone();
    let hits_cb = hits.clone();
    let fired_cb = fired.clone();
    // We pass a lightweight proxy Fx-like info via paths.
    let _ = (&ws_path, &dir_path);
    probe::observe(move |stage| {
        if stage == target_stage {
            let k = hits_cb.get() + 1;
            hits_cb.set(k);
            if k == 2 {
                let tmp = find_single_tmp(&objects_dir);
                if let Some(f) = mutate_cell.borrow_mut().take() {
                    // Build a minimal handle to paths using dir_path.
                    let dummy = Fx {
                        ws: tempfile::tempdir().unwrap(),
                        dir: dir_path.clone(),
                        creds: Credentials {
                            p: String::new(),
                            g: String::new(),
                            q: String::new(),
                        },
                    };
                    f(&dummy, &tmp);
                    fired_cb.set(true);
                }
            }
        }
    });
    let err = fx.p(&store).append(C, t(), Some(x())).err();
    probe::observe(|_| {});
    assert!(
        fired.get(),
        "{n}: mutation hook did not fire at {target_stage}"
    );
    assert_eq!(
        err,
        Some(want_err),
        "{n}: expected {want_err:?}, got {err:?}"
    );
    assert!(
        !fx.obj(&sha(x())).exists(),
        "{n}: unsafe attachment published"
    );
    drop(store);

    let store = fx.open();
    assert_eq!(
        store.status().unwrap(),
        s0,
        "{n}: Σ changed after refused publish"
    );
    let p = fx.p(&store);
    assert_eq!(
        p.receipt(C).unwrap(),
        None,
        "{n}: receipt present after refused publish"
    );
    readback_u(n, &p, &ru.source_id);
    let r = match p.recover(C, t(), Some(x())).unwrap() {
        Recovery::Reentered(r) => r,
        other => panic!("{n}: expected reentry, got {other:?}"),
    };
    assert_eq!(
        deltas(&s0, &store.status().unwrap()),
        ONE_WITH_X,
        "{n}: clean recovery"
    );
    readback(n, &p, &r);
}

row! {
    t01_03_publish_cut_a24_append_safe_path_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        let obj_dir_meta = fs::symlink_metadata(fx.path("objects")).unwrap();
        assert_eq!(obj_dir_meta.mode() & 0o077, 0, "{n}: objects dir private");
        for d in [sha(t().as_bytes()), sha(x())] {
            let m = fs::symlink_metadata(fx.obj(&d)).unwrap();
            assert!(m.is_file() && m.nlink() == 1, "{n}: regular file nlink=1");
            assert_eq!(m.dev(), obj_dir_meta.dev(), "{n}: same device");
            assert_eq!(m.mode() & 0o777, 0o400, "{n}: read-only 0400");
        }
        readback(n, &fx.p(&store), &r);
    };

    // Real cross-device publish requires a second local mount; never fake it
    // with symlink or hardlink rejections.
    t01_03_publish_cut_a24_append_cross_device_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        let dev_root = fs::metadata(&fx.dir).unwrap().dev();
        let dev_obj = fs::metadata(fx.obj(&sha(x()))).unwrap().dev();
        assert_eq!(dev_root, dev_obj, "{n}: published object on same device");
        readback(n, &fx.p(&store), &r);
        emit_fx(n, "gap", json!({
            "status": "NOT_TESTED",
            "reason": "no second local mountpoint available to induce real EXDEV; link checks are not substituted"
        }));
    };

    t01_03_publish_cut_a24_append_public_temp_none_c_normal_wp04 => |n| {
        a24_mutate_temp(n, "before_file_sync", Error::CorruptObject, |_, tmp| {
            fs::set_permissions(tmp, fs::Permissions::from_mode(0o644)).unwrap();
        });
    };

    t01_03_publish_cut_a24_append_symlink_none_c_normal_wp04 => |n| {
        a24_mutate_temp(n, "before_publish", Error::CorruptObject, |dummy, tmp| {
            let decoy = dummy.dir.join("objects").join(".decoy-sym");
            write_ro(&decoy, x());
            fs::remove_file(tmp).unwrap();
            symlink(&decoy, tmp).unwrap();
        });
    };

    t01_03_publish_cut_a24_append_nonregular_none_c_normal_wp04 => |n| {
        a24_mutate_temp(n, "before_publish", Error::CorruptObject, |_, tmp| {
            fs::remove_file(tmp).unwrap();
            fs::create_dir(tmp).unwrap();
        });
    };

    t01_03_publish_cut_a24_append_outside_root_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let ru = fx.p(&store).append(C_U, u(), None).unwrap();
        let s0 = store.status().unwrap();
        let outside = fx.ws.path().join("outside_target");
        write_ro(&outside, x());
        let outside_before = fs::read(&outside).unwrap();
        let objects_dir = fx.path("objects");
        let outside_cb = outside.clone();
        let hits = Rc::new(Cell::new(0usize));
        let fired = Rc::new(Cell::new(false));
        let hits_cb = hits.clone();
        let fired_cb = fired.clone();
        probe::observe(move |stage| {
            if stage == "before_publish" {
                let k = hits_cb.get() + 1;
                hits_cb.set(k);
                if k == 2 {
                    let tmp = find_single_tmp(&objects_dir);
                    fs::remove_file(&tmp).unwrap();
                    symlink(&outside_cb, &tmp).unwrap();
                    fired_cb.set(true);
                }
            }
        });
        assert_eq!(fx.p(&store).append(C, t(), Some(x())).err(), Some(Error::CorruptObject), "{n}");
        probe::observe(|_| {});
        assert!(fired.get(), "{n}: hook fired");
        assert_eq!(fs::read(&outside).unwrap(), outside_before, "{n}: outside file modified");
        assert!(!fx.obj(&sha(x())).exists(), "{n}: attachment published");
        drop(store);
        let store = fx.open();
        assert_eq!(store.status().unwrap(), s0, "{n}: Σ unchanged");
        readback_u(n, &fx.p(&store), &ru.source_id);
        let r = match fx.p(&store).recover(C, t(), Some(x())).unwrap() {
            Recovery::Reentered(r) => r,
            other => panic!("{n}: recover {other:?}"),
        };
        readback(n, &fx.p(&store), &r);
    };

    t01_03_publish_cut_a24_append_linked_parent_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let ru = fx.p(&store).append(C_U, u(), None).unwrap();
        let s0 = store.status().unwrap();
        let objects_dir = fx.path("objects");
        let moved_objects = fx.ws.path().join("objects_real");
        let fake_objects = fx.ws.path().join("objects_fake");
        fs::create_dir(&fake_objects).unwrap();
        let objects_cb = objects_dir.clone();
        let moved_cb = moved_objects.clone();
        let fake_cb = fake_objects.clone();
        let hits = Rc::new(Cell::new(0usize));
        let fired = Rc::new(Cell::new(false));
        let hits_cb = hits.clone();
        let fired_cb = fired.clone();
        probe::observe(move |stage| {
            if stage == "before_publish" {
                let k = hits_cb.get() + 1;
                hits_cb.set(k);
                if k == 2 {
                    fs::rename(&objects_cb, &moved_cb).unwrap();
                    symlink(&fake_cb, &objects_cb).unwrap();
                    fired_cb.set(true);
                }
            }
        });
        assert_eq!(fx.p(&store).append(C, t(), Some(x())).err(), Some(Error::Stopped), "{n}: swapped parent");
        probe::observe(|_| {});
        assert!(fired.get(), "{n}: hook fired");
        drop(store);
        // Restore real objects dir before cold open.
        fs::remove_file(&objects_dir).unwrap();
        fs::rename(&moved_objects, &objects_dir).unwrap();
        let store = fx.open();
        assert_eq!(store.status().unwrap(), s0, "{n}: Σ unchanged");
        readback_u(n, &fx.p(&store), &ru.source_id);
        let r = match fx.p(&store).recover(C, t(), Some(x())).unwrap() {
            Recovery::Reentered(r) => r,
            other => panic!("{n}: recover {other:?}"),
        };
        readback(n, &fx.p(&store), &r);
    };
}

// --------------------------------------------------- a25 sync & write faults

fn a25_inject(n: &str, stage: &'static str, pre_publish: bool, note: &str) {
    let (fx, store) = Fx::new();
    let p = fx.p(&store);
    let ru = p.append(C_U, u(), None).unwrap();
    let s0 = store.status().unwrap();
    let text_path = fx.obj(&sha(t().as_bytes()));
    let att_path = fx.obj(&sha(x()));
    assert!(!text_path.exists(), "{n}: text object absent before append");
    assert!(
        !att_path.exists(),
        "{n}: attachment object absent before append"
    );

    let hits = Rc::new(Cell::new(0usize));
    let hits_cb = hits.clone();
    let text_done = Rc::new(Cell::new(false));
    let text_done_cb = text_done.clone();
    let text_done_at_inject = Rc::new(Cell::new(false));
    let text_done_at_inject_cb = text_done_at_inject.clone();
    let armed = Rc::new(Cell::new(false));
    let armed_cb = armed.clone();
    // stage! emits observe before probe::inject in the same call, so arm on the
    // 2nd occurrence (attachment X) after text T has finished publishing.
    probe::observe(move |s| {
        if s == "after_parent_sync" {
            text_done_cb.set(true);
        }
        if s == stage {
            let k = hits_cb.get() + 1;
            hits_cb.set(k);
            if k == 2 && !armed_cb.replace(true) {
                text_done_at_inject_cb.set(text_done_cb.get());
                probe::fail_next(stage);
            }
        }
    });
    let err = p.append(C, t(), Some(x())).err();
    probe::observe(|_| {});
    assert_eq!(err, Some(Error::Storage), "{n}: injected {stage}");
    assert!(
        armed.get(),
        "{n}: expected fault injection on attachment {stage}"
    );
    assert_eq!(hits.get(), 2, "{n}: expected 2nd occurrence of {stage}");
    assert!(
        text_done.get() && text_done_at_inject.get(),
        "{n}: text must finish publishing before attachment fails at {stage}"
    );
    assert!(
        text_path.exists() && fs::read(&text_path).unwrap() == t().as_bytes(),
        "{n}: published text object must remain intact"
    );
    assert_eq!(
        att_path.exists(),
        !pre_publish,
        "{n}: attachment object presence mismatch at {stage}"
    );
    // Retired connection refuses further writes via existing handle and refuses new auth.
    assert_eq!(
        p.append(C2, u(), None).err(),
        Some(Error::Stopped),
        "{n}: retired handle refuses append"
    );
    assert_eq!(
        store.authenticate(&fx.creds.p).err(),
        Some(Error::Stopped),
        "{n}: retired store refuses new authenticate"
    );
    drop(p);
    drop(store);

    let store = fx.open();
    assert_eq!(
        store.status().unwrap(),
        s0,
        "{n}: Σ unchanged after {stage}"
    );
    let p = fx.p(&store);
    assert_eq!(
        p.receipt(C).unwrap(),
        None,
        "{n}: check original key before retry"
    );
    readback_u(n, &p, &ru.source_id);
    let r = match p.recover(C, t(), Some(x())).unwrap() {
        Recovery::Reentered(r) => r,
        other => panic!("{n}: expected reentry after {stage}, got {other:?}"),
    };
    assert_eq!(
        deltas(&s0, &store.status().unwrap()),
        ONE_WITH_X,
        "{n}: single recovery"
    );
    assert_eq!(
        p.recover(C, t(), Some(x())).unwrap(),
        Recovery::Reused(r.clone()),
        "{n}: repeated recovery reuses single receipt"
    );
    assert_eq!(
        deltas(&s0, &store.status().unwrap()),
        ONE_WITH_X,
        "{n}: no duplicate commit"
    );
    readback(n, &p, &r);
    readback_u(n, &p, &ru.source_id);
    emit_fx(
        n,
        "injected_fault",
        json!({
            "stage": stage,
            "occurrence": hits.get(),
            "role": "attachment",
            "digest": sha(x()),
            "text_published": text_done_at_inject.get(),
            "kind": "probe::fail_next",
            "note": note
        }),
    );
}

row! {
    t01_03_publish_cut_a25_append_synced_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let stages: Rc<RefCell<Vec<&'static str>>> = Rc::default();
        let st_cb = stages.clone();
        probe::observe(move |s| st_cb.borrow_mut().push(s));
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        probe::observe(|_| {});
        let seen = stages.borrow();
        let first_tx = seen.iter().position(|s| *s == "after_row").expect("after_row");
        // Verify full publish stage order for attachment (2nd occurrence) before tx.
        let mut last = 0usize;
        for st in PUBLISH_STAGES {
            let p2 = seen
                .iter()
                .enumerate()
                .filter(|(_, s)| **s == st)
                .nth(1)
                .map(|(i, _)| i)
                .unwrap_or_else(|| panic!("{n}: missing 2nd {st}"));
            assert!(p2 > last && p2 < first_tx, "{n}: order {st} at {p2}, prev {last}, tx {first_tx}");
            last = p2;
        }
        readback(n, &fx.p(&store), &r);
    };
    t01_03_publish_cut_a25_append_file_sync_failure_none_c_normal_wp04 =>
        |n| a25_inject(n, "before_file_sync", true, "probe-injected file sync failure");
    t01_03_publish_cut_a25_append_no_replace_failure_none_c_normal_wp04 =>
        |n| a25_inject(n, "before_publish", true, "probe-injected publish/no-replace failure");
    t01_03_publish_cut_a25_append_directory_sync_failure_none_c_normal_wp04 =>
        |n| a25_inject(n, "before_directory_sync", false, "probe-injected objects directory sync failure");
    t01_03_publish_cut_a25_append_parent_sync_failure_none_c_normal_wp04 =>
        |n| a25_inject(n, "before_parent_sync", false, "probe-injected parent directory sync failure");
    t01_03_publish_cut_a25_append_short_write_none_c_normal_wp04 =>
        |n| a25_inject(n, "temp_mid_write", true, "probe-injected mid-write interruption, not kernel short-write return");
}

// --------------------------------------------------- a26 existing & race

row! {
    t01_03_publish_cut_a26_append_existing_verified_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let target = fx.obj(&sha(x()));
        write_ro(&target, x());
        let before_meta = fs::symlink_metadata(&target).unwrap();
        let tmps_seen = Rc::new(Cell::new(0usize));
        let tmps_cb = tmps_seen.clone();
        probe::observe(move |s| {
            if s == "temp_mid_write" {
                tmps_cb.set(tmps_cb.get() + 1);
            }
        });
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        probe::observe(|_| {});
        // Only text (1st object) should have written a temp; existing X reused directly.
        assert_eq!(tmps_seen.get(), 1, "{n}: existing identical X must not republish temp");
        let after_meta = fs::symlink_metadata(&target).unwrap();
        assert_eq!(
            (before_meta.dev(), before_meta.ino(), after_meta.mode() & 0o777),
            (after_meta.dev(), after_meta.ino(), 0o400),
            "{n}: existing verified object identity and readonly preserved"
        );
        readback(n, &fx.p(&store), &r);
    };

    t01_03_publish_cut_a26_append_existing_bad_length_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s0 = store.status().unwrap();
        let target = fx.obj(&sha(x()));
        let short = &x()[..x().len() - 1];
        write_ro(&target, short);
        let before_meta = fs::symlink_metadata(&target).unwrap();
        assert_eq!(fx.p(&store).append(C, t(), Some(x())).err(), Some(Error::CorruptObject), "{n}");
        let after_meta = fs::symlink_metadata(&target).unwrap();
        assert_eq!((before_meta.dev(), before_meta.ino()), (after_meta.dev(), after_meta.ino()), "{n}: not overwritten");
        assert_eq!(fs::read(&target).unwrap(), short, "{n}: bytes untouched");
        drop(store);
        assert_eq!(fx.open().status().unwrap(), s0, "{n}: Σ unchanged");
    };

    t01_03_publish_cut_a26_append_existing_bad_bytes_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s0 = store.status().unwrap();
        let target = fx.obj(&sha(x()));
        let bad = flipped(x());
        write_ro(&target, &bad);
        let before_meta = fs::symlink_metadata(&target).unwrap();
        assert_eq!(fx.p(&store).append(C, t(), Some(x())).err(), Some(Error::CorruptObject), "{n}");
        let after_meta = fs::symlink_metadata(&target).unwrap();
        assert_eq!((before_meta.dev(), before_meta.ino()), (after_meta.dev(), after_meta.ino()), "{n}: not overwritten");
        assert_eq!(fs::read(&target).unwrap(), bad, "{n}: bytes untouched");
        drop(store);
        assert_eq!(fx.open().status().unwrap(), s0, "{n}: Σ unchanged");
    };

    t01_03_publish_cut_a26_append_missing_before_publish_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s0 = store.status().unwrap();
        let objects_dir = fx.path("objects");
        let hits = Rc::new(Cell::new(0usize));
        let fired = Rc::new(Cell::new(false));
        let hits_cb = hits.clone();
        let fired_cb = fired.clone();
        probe::observe(move |s| {
            if s == "before_publish" {
                let k = hits_cb.get() + 1;
                hits_cb.set(k);
                if k == 2 {
                    let tmp = find_single_tmp(&objects_dir);
                    fs::remove_file(&tmp).unwrap();
                    fired_cb.set(true);
                }
            }
        });
        let err = fx.p(&store).append(C, t(), Some(x())).err();
        probe::observe(|_| {});
        assert!(fired.get(), "{n}: hook fired");
        assert!(matches!(err, Some(Error::Storage | Error::CorruptObject)), "{n}: got {err:?}");
        assert!(!fx.obj(&sha(x())).exists(), "{n}: target published despite missing temp");
        drop(store);
        let store = fx.open();
        assert_eq!(store.status().unwrap(), s0, "{n}: Σ unchanged");
        let r = match fx.p(&store).recover(C, t(), Some(x())).unwrap() {
            Recovery::Reentered(r) => r,
            other => panic!("{n}: recover {other:?}"),
        };
        readback(n, &fx.p(&store), &r);
    };

    t01_03_publish_cut_a26_append_race_existing_valid_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let target = fx.obj(&sha(x()));
        let target_cb = target.clone();
        let winner_id: Rc<Cell<Option<(u64, u64)>>> = Rc::new(Cell::new(None));
        let winner_cb = winner_id.clone();
        let hits = Rc::new(Cell::new(0usize));
        let hits_cb = hits.clone();
        probe::observe(move |s| {
            if s == "before_publish" {
                let k = hits_cb.get() + 1;
                hits_cb.set(k);
                if k == 2 {
                    write_ro(&target_cb, x());
                    let m = fs::symlink_metadata(&target_cb).unwrap();
                    winner_cb.set(Some((m.dev(), m.ino())));
                }
            }
        });
        let r = fx.p(&store).append(C, t(), Some(x())).unwrap();
        probe::observe(|_| {});
        let want = winner_id.get().expect("winner installed");
        let after = fs::symlink_metadata(&target).unwrap();
        assert_eq!((after.dev(), after.ino()), want, "{n}: winner inode must not be replaced");
        assert_eq!(after.mode() & 0o777, 0o400, "{n}: winner stays readonly");
        assert!(list_tmps(&fx.path("objects")).is_empty(), "{n}: loser temp removed");
        readback(n, &fx.p(&store), &r);
    };

    t01_03_publish_cut_a26_append_race_existing_bad_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let s0 = store.status().unwrap();
        let target = fx.obj(&sha(x()));
        let target_cb = target.clone();
        let bad = flipped(x());
        let bad_cb = bad.clone();
        let winner_id: Rc<Cell<Option<(u64, u64)>>> = Rc::new(Cell::new(None));
        let winner_cb = winner_id.clone();
        let hits = Rc::new(Cell::new(0usize));
        let hits_cb = hits.clone();
        probe::observe(move |s| {
            if s == "before_publish" {
                let k = hits_cb.get() + 1;
                hits_cb.set(k);
                if k == 2 {
                    write_ro(&target_cb, &bad_cb);
                    let m = fs::symlink_metadata(&target_cb).unwrap();
                    winner_cb.set(Some((m.dev(), m.ino())));
                }
            }
        });
        assert_eq!(fx.p(&store).append(C, t(), Some(x())).err(), Some(Error::CorruptObject), "{n}");
        probe::observe(|_| {});
        let want = winner_id.get().expect("bad winner installed");
        let after = fs::symlink_metadata(&target).unwrap();
        assert_eq!((after.dev(), after.ino()), want, "{n}: bad winner not overwritten");
        assert_eq!(fs::read(&target).unwrap(), bad, "{n}: bad winner bytes unchanged");
        drop(store);
        assert_eq!(fx.open().status().unwrap(), s0, "{n}: Σ unchanged");
    };
}

// --------------------------------------------------- a27 verified reads

fn setup_u_and_c() -> (Fx, Receipt, Receipt, Status) {
    let (fx, store) = Fx::new();
    let p = fx.p(&store);
    let ru = p.append(C_U, u(), None).unwrap();
    let r = p.append(C, t(), Some(x())).unwrap();
    let s = store.status().unwrap();
    drop(store);
    (fx, ru, r, s)
}

row! {
    t01_06_object_fault_a27_log_read_verified_none_c_normal_wp04 => |n| {
        let (fx, ru, r, _) = setup_u_and_c();
        let store = fx.open();
        let p = fx.p(&store);
        readback(n, &p, &r);
        readback_u(n, &p, &ru.source_id);
    };

    t01_06_object_fault_a27_log_read_missing_none_c_normal_wp04 => |n| {
        let (fx, ru, r, s) = setup_u_and_c();
        fs::remove_file(fx.obj(&sha(x()))).unwrap();
        let store = fx.open();
        assert_eq!(store.status().unwrap(), s, "{n}: Σ unchanged");
        let p = fx.p(&store);
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::MissingObject), "{n}: attachment");
        assert_eq!(p.read_binary(&r.source_id, 0, 256).err(), Some(Error::MissingObject), "{n}: read_binary");
        readback_u(n, &p, &ru.source_id);
    };

    t01_06_object_fault_a27_log_read_wrong_length_none_c_normal_wp04 => |n| {
        let (fx, ru, r, _) = setup_u_and_c();
        // Backup first for offline declared-length manifest test.
        let repo = fx.ws.path().join("bk");
        {
            let store = fx.open();
            store.backup(&repo).unwrap();
        }
        let mut longer = x().to_vec();
        longer.push(0xAA);
        rewrite_keep_mode(&fx.obj(&sha(x())), &longer);
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}: extended attachment");
        assert_eq!(p.read_binary(&r.source_id, 0, 256).err(), Some(Error::CorruptObject), "{n}: extended binary");
        readback_u(n, &p, &ru.source_id);
        drop(store);
        // Offline manifest declared-length mutation check.
        let snap = fs::read_to_string(repo.join("current")).unwrap();
        let mp = repo.join(&snap).join("manifest.json");
        let mut m: Map<String, Value> = serde_json::from_slice(&fs::read(&mp).unwrap()).unwrap();
        for o in m["objects"].as_array_mut().unwrap() {
            if o["role"] == "attachment" {
                o["length"] = json!(x().len() as u64 + 1);
            }
        }
        rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());
        assert!(matches!(Backup::open(&repo).err(), Some(Error::Domain | Error::CorruptObject)), "{n}: manifest length");
    };

    t01_06_object_fault_a27_log_read_wrong_digest_none_c_normal_wp04 => |n| {
        let (fx, ru, r, _) = setup_u_and_c();
        rewrite_keep_mode(&fx.obj(&sha(x())), &flipped(x()));
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}");
        assert_eq!(p.read_binary(&r.source_id, 0, 256).err(), Some(Error::CorruptObject), "{n}");
        readback_u(n, &p, &ru.source_id);
    };

    t01_06_object_fault_a27_log_read_symlink_none_c_normal_wp04 => |n| {
        let (fx, ru, r, _) = setup_u_and_c();
        let target = fx.obj(&sha(x()));
        let copy = fx.path("objects").join(".sym-copy");
        write_ro(&copy, x());
        fs::remove_file(&target).unwrap();
        symlink(&copy, &target).unwrap();
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}");
        readback_u(n, &p, &ru.source_id);
    };

    t01_06_object_fault_a27_log_read_nonregular_none_c_normal_wp04 => |n| {
        let (fx, ru, r, _) = setup_u_and_c();
        let target = fx.obj(&sha(x()));
        fs::remove_file(&target).unwrap();
        fs::create_dir(&target).unwrap();
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}");
        readback_u(n, &p, &ru.source_id);
    };

    t01_06_object_fault_a27_log_read_outside_root_none_c_normal_wp04 => |n| {
        let (fx, ru, r, _) = setup_u_and_c();
        let target = fx.obj(&sha(x()));
        // 1. Hardlink (nlink > 1) outside objects dir.
        let alias = fx.ws.path().join("hardlink_alias");
        fs::hard_link(&target, &alias).unwrap();
        {
            let store = fx.open();
            assert_eq!(fx.p(&store).attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}: hardlink");
        }
        // 2. Symlink pointing outside root.
        fs::remove_file(&target).unwrap();
        symlink(&alias, &target).unwrap();
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}: outside symlink");
        readback_u(n, &p, &ru.source_id);
    };

    t01_06_object_fault_a27_log_read_bare_digest_none_c_normal_wp04 => |n| {
        let (fx, _, r, _) = setup_u_and_c();
        let store = fx.open();
        let p = fx.p(&store);
        for raw in [sha(t().as_bytes()), sha(x())] {
            let fake = SourceId(raw);
            assert_eq!(p.read(&fake, 0, 64).err(), Some(Error::Denied), "{n}: read bare digest");
            assert_eq!(p.attachment(&fake).err(), Some(Error::Denied), "{n}: attachment bare digest");
            assert_eq!(p.read_binary(&fake, 0, 64).err(), Some(Error::Denied), "{n}: binary bare digest");
        }
        readback(n, &p, &r);
    };

    t01_06_object_fault_a27_log_read_withdrawn_none_c_normal_wp04 => |n| {
        let (fx, ru, r, _) = setup_u_and_c();
        let store = fx.open();
        let g = fx.g(&store);
        let w_tok = g.issue_withdrawer().unwrap();
        g.set_withdraw(&w_tok, &r.source_id, true).unwrap();
        let w = store.authenticate(&w_tok).unwrap();
        w.withdraw("w_a27", &r.source_id, 1, "withdrawn").unwrap();
        let p = fx.p(&store);
        assert_eq!(p.read(&r.source_id, 0, 64).err(), Some(Error::Denied), "{n}: read withdrawn");
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::Denied), "{n}: att withdrawn");
        assert_eq!(p.read_binary(&r.source_id, 0, 64).err(), Some(Error::Denied), "{n}: bin withdrawn");
        assert_eq!(p.receipt(C).err(), Some(Error::Withdrawn), "{n}: receipt withdrawn");
        readback_u(n, &p, &ru.source_id);
    };

    t01_06_object_fault_a27_log_read_shared_unauthorized_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let (p, g, q) = (fx.p(&store), fx.g(&store), fx.q(&store));
        let r1 = p.append(C, t(), Some(x())).unwrap();
        let r2 = p.append(C2, t(), Some(x())).unwrap();
        assert_ne!(r1.source_id, r2.source_id, "{n}: distinct sources");
        g.set_read(&r2.source_id, false).unwrap();
        assert_eq!(p.read(&r2.source_id, 0, 64).err(), Some(Error::Denied), "{n}: revoked r2 text");
        assert_eq!(p.attachment(&r2.source_id).err(), Some(Error::Denied), "{n}: revoked r2 att");
        assert_eq!(q.read(&r1.source_id, 0, 64).err(), Some(Error::Denied), "{n}: guest r1");
        assert_eq!(q.attachment(&r1.source_id).err(), Some(Error::Denied), "{n}: guest r1 att");
        readback(n, &p, &r1);
    };

    t01_06_object_fault_a27_log_read_truncated_none_c_normal_wp04 => |n| {
        let (fx, ru, r, _) = setup_u_and_c();
        rewrite_keep_mode(&fx.obj(&sha(x())), &x()[..x().len() / 2]);
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}");
        assert_eq!(p.read_binary(&r.source_id, 0, 256).err(), Some(Error::CorruptObject), "{n}");
        readback_u(n, &p, &ru.source_id);
    };
}

// --------------------------------------------------- a28 repair

fn setup_with_backup() -> (Fx, Receipt, Receipt, PathBuf) {
    let (fx, store) = Fx::new();
    let p = fx.p(&store);
    let ru = p.append(C_U, u(), None).unwrap();
    let r = p.append(C, t(), Some(x())).unwrap();
    let repo = fx.ws.path().join("good_backup");
    store.backup(&repo).unwrap();
    drop(store);
    (fx, ru, r, repo)
}

row! {
    t01_06_object_fault_a28_log_read_repaired_none_c_normal_wp04 => |n| {
        let (fx, ru, r, repo) = setup_with_backup();
        // Remove text, corrupt attachment in place.
        fs::remove_file(fx.obj(&sha(t().as_bytes()))).unwrap();
        rewrite_keep_mode(&fx.obj(&sha(x())), &flipped(x()));

        let bk = Backup::open(&repo).unwrap();
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.read(&r.source_id, 0, 64).err(), Some(Error::MissingObject), "{n}: missing T");
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}: corrupt X");
        readback_u(n, &p, &ru.source_id);

        p.repair(&bk, &r.source_id, false).unwrap();
        p.repair(&bk, &r.source_id, true).unwrap();
        assert_eq!(list_damaged(&fx.path("objects")).len(), 1, "{n}: old damaged X quarantined");
        readback(n, &p, &r);
        drop(store);

        // Second cold open still reads cleanly.
        let store = fx.open();
        readback(n, &fx.p(&store), &r);
        readback_u(n, &fx.p(&store), &ru.source_id);
    };

    t01_06_object_fault_a28_log_read_new_identity_none_c_normal_wp04 => |n| {
        let (fx, ru, r, _repo) = setup_with_backup();
        // Foreign domain with identical bytes (T, X).
        let (e, es) = Fx::new();
        e.p(&es).append(C, t(), Some(x())).unwrap();
        let foreign_repo = e.ws.path().join("foreign_bk");
        es.backup(&foreign_repo).unwrap();
        drop(es);
        let bk_foreign = Backup::open(&foreign_repo).unwrap();

        // Also same domain, second source r2 committed AFTER backup bk1.
        let (store, bk1, r2) = {
            let store = fx.open();
            let bk1 = Backup::open(&fx.ws.path().join("good_backup")).unwrap();
            let r2 = fx.p(&store).append(C2, t(), Some(x())).unwrap();
            (store, bk1, r2)
        };
        drop(store);
        rewrite_keep_mode(&fx.obj(&sha(x())), &flipped(x()));

        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.repair(&bk_foreign, &r.source_id, true).err(), Some(Error::Domain), "{n}: foreign domain rejected");
        assert_eq!(p.repair(&bk1, &r2.source_id, true).err(), Some(Error::MissingObject), "{n}: same bytes wrong source rejected");
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}: still corrupt");
        readback_u(n, &p, &ru.source_id);
    };

    t01_06_object_fault_a28_log_read_stale_grant_none_c_normal_wp04 => |n| {
        let (fx, ru, r, repo) = setup_with_backup();
        rewrite_keep_mode(&fx.obj(&sha(x())), &flipped(x()));
        let bk = Backup::open(&repo).unwrap();
        let store = fx.open();
        let (p, g, q) = (fx.p(&store), fx.g(&store), fx.q(&store));
        g.set_read(&r.source_id, false).unwrap();
        assert_eq!(p.repair(&bk, &r.source_id, true).err(), Some(Error::Denied), "{n}: revoked owner");
        assert_eq!(q.repair(&bk, &r.source_id, true).err(), Some(Error::Denied), "{n}: guest");
        // Emergency revocation remains intact after refused repair.
        assert_eq!(p.read(&r.source_id, 0, 64).err(), Some(Error::Denied), "{n}: still revoked");
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::Denied), "{n}: att still revoked");
        readback_u(n, &p, &ru.source_id);
    };

    t01_06_object_fault_a28_log_read_page_unreadable_none_c_normal_wp04 => |n| {
        let (fx, _, r, repo) = setup_with_backup();
        let bk = Backup::open(&repo).unwrap();
        for stage in ["before_cas_read", "after_cas_read"] {
            rewrite_keep_mode(&fx.obj(&sha(x())), &flipped(x()));
            let store = fx.open();
            let p = fx.p(&store);
            probe::fail_next(stage);
            assert_eq!(p.repair(&bk, &r.source_id, true).err(), Some(Error::Storage), "{n}: {stage}");
            // Real reread after clearing fault succeeds.
            p.repair(&bk, &r.source_id, true).unwrap();
            readback(n, &p, &r);
            drop(store);
        }
    };

    t01_06_object_fault_a28_log_read_summary_only_none_c_normal_wp04 => |n| {
        let (fx, ru, r, repo) = setup_with_backup();
        let disposable = fx.ws.path().join("summary_only_bk");
        copy_tree(&repo, &disposable);
        let bk = Backup::open(&disposable).unwrap();
        // Remove actual object bytes from backup leaving only manifest/DB summary.
        let snap = fs::read_to_string(disposable.join("current")).unwrap();
        fs::remove_file(disposable.join(&snap).join("objects").join(sha(x()))).unwrap();

        rewrite_keep_mode(&fx.obj(&sha(x())), &flipped(x()));
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.repair(&bk, &r.source_id, true).err(), Some(Error::MissingObject), "{n}");
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}: stays corrupt");
        readback_u(n, &p, &ru.source_id);
    };

    t01_06_object_fault_a28_log_read_index_copy_only_none_c_normal_wp04 => |n| {
        let (fx, ru, r, repo) = setup_with_backup();
        let disposable = fx.ws.path().join("index_copy_bk");
        copy_tree(&repo, &disposable);
        let bk = Backup::open(&disposable).unwrap();
        let snap = fs::read_to_string(disposable.join("current")).unwrap();
        let bk_obj = disposable.join(&snap).join("objects").join(sha(x()));
        rewrite_keep_mode(&bk_obj, b"truncated-index-copy");

        rewrite_keep_mode(&fx.obj(&sha(x())), &flipped(x()));
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.repair(&bk, &r.source_id, true).err(), Some(Error::CorruptObject), "{n}");
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}: stays corrupt");
        readback_u(n, &p, &ru.source_id);
    };

    t01_06_object_fault_a28_log_read_similar_bytes_none_c_normal_wp04 => |n| {
        let (fx, ru, r, repo) = setup_with_backup();
        let disposable = fx.ws.path().join("similar_bytes_bk");
        copy_tree(&repo, &disposable);
        let bk = Backup::open(&disposable).unwrap();
        let snap = fs::read_to_string(disposable.join("current")).unwrap();
        let bk_obj = disposable.join(&snap).join("objects").join(sha(x()));
        rewrite_keep_mode(&bk_obj, &flipped(x()));

        rewrite_keep_mode(&fx.obj(&sha(x())), &flipped(x()));
        let store = fx.open();
        let p = fx.p(&store);
        assert_eq!(p.repair(&bk, &r.source_id, true).err(), Some(Error::CorruptObject), "{n}");
        assert_eq!(p.attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}: stays corrupt");
        readback_u(n, &p, &ru.source_id);
    };
}

// --------------------------------------------------- a29–a30 whole AB closure

row! {
    t01_12_wire_closure_a29_store_read_whole_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let p = fx.p(&store);
        let r = p.append(C, t(), Some(ab())).unwrap();
        readback_all(n, &p, &r, t(), ab());
    };

    t01_12_wire_closure_a29_store_read_whole_reencoded_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(ab())).unwrap();
        drop(store);
        // Any re-encoding that changes raw bytes (even same length) must be rejected.
        let mut alt = ab().to_vec();
        alt[T_LEN] ^= 0x01;
        rewrite_keep_mode(&fx.obj(&sha(ab())), &alt);
        let store = fx.open();
        assert_eq!(fx.p(&store).attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}");
    };

    t01_12_wire_closure_a29_store_read_changed_template_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let p = fx.p(&store);
        let r1 = p.append(C, t(), Some(ab())).unwrap();
        let ab2 = [t_prime().as_bytes(), x()].concat();
        let r2 = p.append(C2, &t_prime(), Some(&ab2)).unwrap();
        assert_ne!(sha(ab()), sha(&ab2), "{n}: distinct AB digests");
        readback_all(n, &p, &r1, t(), ab());
        readback_all(n, &p, &r2, &t_prime(), &ab2);
    };

    t01_12_wire_closure_a29_store_read_shared_bytes_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let (p, g) = (fx.p(&store), fx.g(&store));
        let r1 = p.append(C, t(), Some(ab())).unwrap();
        let r2 = p.append(C2, &t_prime(), Some(ab())).unwrap();
        assert_ne!(r1.source_id, r2.source_id, "{n}: distinct sources");
        let repo = fx.ws.path().join("shared_bk");
        let bk = store.backup(&repo).unwrap();
        let ab_refs: Vec<_> = bk
            .manifest()
            .objects
            .iter()
            .filter(|o| o.role == "attachment" && o.digest == sha(ab()))
            .collect();
        assert_eq!(ab_refs.len(), 2, "{n}: both reverse edges present");
        g.set_read(&r1.source_id, false).unwrap();
        assert_eq!(p.attachment(&r1.source_id).err(), Some(Error::Denied), "{n}: r1 revoked");
        readback_all(n, &p, &r2, &t_prime(), ab());
    };

    t01_12_wire_closure_a29_store_read_backup_copy_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let p = fx.p(&store);
        let r = p.append(C, t(), Some(ab())).unwrap();
        let repo = fx.ws.path().join("ab_bk");
        store.backup(&repo).unwrap();
        let bk = Backup::open(&repo).unwrap();
        let got = p.read_backup(&bk, &r.source_id, true).unwrap();
        assert!(got == ab(), "{n}: backup AB bytes");
        assert!(
            bk.manifest()
                .objects
                .iter()
                .any(|o| o.source_id == r.source_id && o.role == "attachment" && o.digest == sha(ab()) && o.length == ab().len() as u64),
            "{n}: reverse edge in backup manifest"
        );
    };

    t01_12_wire_closure_a29_store_read_cold_reopen_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(ab())).unwrap();
        drop(store);
        let store = fx.open();
        readback_all(n, &fx.p(&store), &r, t(), ab());
    };

    t01_12_wire_closure_a29_store_read_collect_shared_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let (p, g) = (fx.p(&store), fx.g(&store));
        let r1 = p.append(C, t(), Some(ab())).unwrap();
        let r2 = p.append(C2, &t_prime(), Some(ab())).unwrap();
        g.set_read(&r1.source_id, false).unwrap();
        drop(store);
        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        let c2 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        let d_ab = sha(ab());
        assert!(c1.retained.contains(&d_ab) && c2.retained.contains(&d_ab), "{n}: shared AB retained");
        assert!(c1.removed.is_empty() && c2.removed.is_empty(), "{n}: nothing removed");
        let store = fx.open();
        readback_all(n, &fx.p(&store), &r2, &t_prime(), ab());
    };

    t01_12_wire_closure_a29_store_read_collect_unshared_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(ab())).unwrap();
        drop(store);
        // Isolated unreferenced bytes (unique orphan).
        let orphan_bytes = b"unshared-orphan-payload-for-a29";
        let d_orphan = sha(orphan_bytes);
        write_ro(&fx.obj(&d_orphan), orphan_bytes);

        let c1 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert!(c1.retained.contains(&sha(ab())) && c1.quarantined == vec![d_orphan.clone()] && c1.removed.is_empty(), "{n}: pass 1");
        let c2 = Store::collect(&fx.dir, Duration::ZERO).unwrap();
        assert!(c2.retained.contains(&sha(ab())) && c2.removed == vec![d_orphan], "{n}: pass 2");
        let store = fx.open();
        readback_all(n, &fx.p(&store), &r, t(), ab());
    };

    t01_13_graph_fault_send_state_a30_store_read_whole_verified_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let p = fx.p(&store);
        let r = p.append(C, t(), Some(ab())).unwrap();
        readback_all(n, &p, &r, t(), ab());
    };

    t01_13_graph_fault_send_state_a30_store_read_original_missing_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(ab())).unwrap();
        drop(store);
        fs::remove_file(fx.obj(&sha(ab()))).unwrap();
        let store = fx.open();
        assert_eq!(fx.p(&store).attachment(&r.source_id).err(), Some(Error::MissingObject), "{n}");
    };

    t01_13_graph_fault_send_state_a30_store_read_whole_length_bad_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(ab())).unwrap();
        drop(store);
        rewrite_keep_mode(&fx.obj(&sha(ab())), &ab()[..ab().len() - 7]);
        let store = fx.open();
        assert_eq!(fx.p(&store).attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}");
    };

    t01_13_graph_fault_send_state_a30_store_read_whole_digest_bad_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(ab())).unwrap();
        drop(store);
        rewrite_keep_mode(&fx.obj(&sha(ab())), &flipped(ab()));
        let store = fx.open();
        assert_eq!(fx.p(&store).attachment(&r.source_id).err(), Some(Error::CorruptObject), "{n}");
    };

    t01_13_graph_fault_send_state_a30_store_read_missing_reverse_edge_none_c_normal_wp04 => |n| {
        let (fx, store) = Fx::new();
        let r = fx.p(&store).append(C, t(), Some(ab())).unwrap();
        let repo = fx.ws.path().join("rev_edge_bk");
        store.backup(&repo).unwrap();
        let snap = fs::read_to_string(repo.join("current")).unwrap();
        let mp = repo.join(&snap).join("manifest.json");
        let mut m: Map<String, Value> = serde_json::from_slice(&fs::read(&mp).unwrap()).unwrap();
        m["objects"]
            .as_array_mut()
            .unwrap()
            .retain(|o| o["role"] != "attachment");
        rewrite_keep_mode(&mp, &serde_json::to_vec(&m).unwrap());
        assert_eq!(Backup::open(&repo).err(), Some(Error::Domain), "{n}: missing reverse edge in manifest");
        readback_all(n, &fx.p(&store), &r, t(), ab());
        emit_fx(n, "scope", json!({
            "note": "verified on offline backup manifest; direct live DB deletion of object_refs is forbidden"
        }));
    };
}
