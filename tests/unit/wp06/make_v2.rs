//! WP06 #16 V1 input generator (cases §5.16, E17). One-off test source for the
//! v2 baseline snapshot b9b061b. It is never compiled into the candidate.
//!
//! Install on a separate baseline checkout only: copy this file to
//! `tests/unit/wp06/make_v2.rs` and append to that checkout's `src/lib.rs`:
//!
//! ```text
//! #[cfg(test)]
//! #[path = "../tests/unit/wp06/make_v2.rs"]
//! mod make_v2;
//! ```
//!
//! Run (one manual entry, ignored by default):
//!
//! ```text
//! SECRETARY_WP06_V2_OUT=<absolute empty dir> SECRETARY_WP06_V2_BASELINE=<baseline sha> \
//!   cargo test --locked --lib -- --exact make_v2::generate_v2_fixture_wp06 \
//!   --ignored --nocapture --test-threads=1
//! ```
//!
//! Output, all inside `$SECRETARY_WP06_V2_OUT`:
//! - `domain/` A real v2 domain written only through `Store` and `Queue`. Its
//!   writer process is SIGKILLed with the Queue open, so `core.sqlite3-wal`
//!   holds committed frames that `core.sqlite3` alone does not contain.
//! - `backup/` A whole-v2 repository from `Store::backup`, verified with
//!   `Backup::open` on a disposable copy.
//! - `manifest.json` Kind, mode, length, SHA-256 and mtime of every entry under
//!   `domain/` and `backup/`, plus marker, WAL, CAS and backup summaries. Paths
//!   are relative. No credential, absolute path or user data is recorded.
//!
//! Every check that would open SQLite or the Store runs on a disposable copy.
//! The originals are only read, and the parent re-hashes them at the end.
use crate::queue::{Config as QueueConfig, Lane, Queue};
use crate::{Backup, Receipt, SourceId, Store};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ENV_OUT: &str = "SECRETARY_WP06_V2_OUT";
const ENV_BASELINE: &str = "SECRETARY_WP06_V2_BASELINE";
const ENV_CHILD_OUT: &str = "SECRETARY_WP06_V2_CHILD_OUT";
const ENV_CHILD_TOKEN: &str = "SECRETARY_WP06_V2_CHILD_TOKEN";
const WITNESS: &str = "WP06-V2-READY ";
const MANIFEST_FORMAT: &str = "secretary-wp06-v2-fixture/1";
const DOMAIN: &str = "domain";
const BACKUP: &str = "backup";
const WITNESS_TIMEOUT: Duration = Duration::from_secs(180);
const TICKET_TIMEOUT: Duration = Duration::from_secs(30);
/// Exit code of a parked child whose parent closed stdin. Never a kill.
const PARENT_GONE: i32 = 86;

const KEY_A: &str = "wp06-v2-a";
const KEY_B: &str = "wp06-v2-b";
const KEY_C: &str = "wp06-v2-c";
const KEY_D: &str = "wp06-v2-d";
/// A and B are committed through Store and captured by the backup. C and D
/// are committed through Queue afterwards and remain only in the WAL.
const TEXT_A: &str = "WP06 V1 fixture A: committed before backup. 中文 🙂";
const TEXT_B: &str = "WP06 V1 fixture B: last commit captured by the whole-v2 backup.";
const TEXT_C: &str = "WP06 V1 fixture C: Queue commit after backup, WAL only. 再见 🙂";
const TEXT_D: &str = "WP06 V1 fixture D: final Queue commit before SIGKILL.";
const SEED_A: u8 = 3;
const SEED_C: u8 = 7;

/// Deterministic binary attachment, so each text gets a second CAS original.
fn attachment(seed: u8) -> Vec<u8> {
    (0..8192u32)
        .map(|i| ((i * 31 + u32::from(seed)) % 251) as u8)
        .collect()
}

fn sha_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// libtest name for `--exact`, without the crate prefix.
fn libtest_name() -> String {
    let path = module_path!();
    let module = path.split_once("::").map_or(path, |(_, rest)| rest);
    format!("{module}::generate_v2_fixture_wp06")
}

#[test]
#[ignore = "manual: run on the v2 baseline snapshot with SECRETARY_WP06_V2_OUT"]
fn generate_v2_fixture_wp06() {
    if let (Some(out), Ok(token)) = (
        std::env::var_os(ENV_CHILD_OUT),
        std::env::var(ENV_CHILD_TOKEN),
    ) {
        child(Path::new(&out), &token);
    }
    parent();
}

// ------------------------------------------------------------------ child

fn receipt_json(r: &Receipt) -> Value {
    json!({ "source": r.source_id.0, "tx_seq": r.tx_seq, "event_seq": r.event_seq })
}

/// Production writes, then park with the Queue writer open until SIGKILL.
/// `queue` stays in scope and is never dropped, so no clean close or
/// checkpoint runs after C and D commit.
fn child(out: &Path, token: &str) -> ! {
    let domain = out.join(DOMAIN);
    let repo = out.join(BACKUP);
    let (store, creds) = Store::create(&domain).expect("child: Store::create");
    let (ra, rb) = {
        let p = store
            .authenticate(&creds.p)
            .expect("child: authenticate owner");
        let ra = p
            .append(KEY_A, TEXT_A, Some(&attachment(SEED_A)))
            .expect("child: append A");
        let rb = p.append(KEY_B, TEXT_B, None).expect("child: append B");
        (ra, rb)
    };
    let snapshot_id = store
        .backup(&repo)
        .expect("child: Store::backup")
        .manifest()
        .snapshot_id
        .clone();
    // Clean close folds A and B into core.sqlite3 before the WAL phase.
    drop(store);
    let queue = Queue::open(&domain, QueueConfig::default()).expect("child: Queue::open");
    let rc = queue
        .submit(
            Lane::Normal,
            &creds.p,
            KEY_C,
            TEXT_C,
            Some(&attachment(SEED_C)),
        )
        .expect("child: submit C")
        .wait(TICKET_TIMEOUT)
        .expect("child: C committed");
    let rd = queue
        .submit(Lane::Normal, &creds.p, KEY_D, TEXT_D, None)
        .expect("child: submit D")
        .wait(TICKET_TIMEOUT)
        .expect("child: D committed");
    // The owner token only travels over the private stdout pipe to the parent,
    // which uses it in memory for readback on a disposable copy.
    let witness = json!({
        "token": token,
        "pid": std::process::id(),
        "owner": creds.p,
        "snapshot_id": snapshot_id,
        "a": receipt_json(&ra),
        "b": receipt_json(&rb),
        "c": receipt_json(&rc),
        "d": receipt_json(&rd),
    });
    {
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "\n{WITNESS}{witness}");
        let _ = stdout.flush();
    }
    let mut buf = [0u8; 64];
    let mut stdin = std::io::stdin().lock();
    loop {
        match stdin.read(&mut buf) {
            Ok(0) => std::process::exit(PARENT_GONE),
            Err(e) if e.kind() != std::io::ErrorKind::Interrupted => {
                std::process::exit(PARENT_GONE)
            }
            _ => {}
        }
    }
}

// ----------------------------------------------------------------- parent

/// Kills and reaps an unreaped child, so no orphan survives a failed check.
struct Guard {
    child: Child,
    _stdin: Option<ChildStdin>,
    reaped: bool,
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

fn require_output() -> (PathBuf, String) {
    let out = std::env::var_os(ENV_OUT)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("{ENV_OUT} must name an existing, empty, absolute directory"));
    assert!(out.is_absolute(), "{ENV_OUT} must be absolute");
    assert!(out.is_dir(), "{ENV_OUT} must be an existing directory");
    assert!(
        fs::read_dir(&out)
            .expect("read output directory")
            .next()
            .is_none(),
        "{ENV_OUT} must be empty; refusing to write over existing files"
    );
    let baseline = std::env::var(ENV_BASELINE).unwrap_or_default();
    assert!(
        (7..=40).contains(&baseline.len())
            && baseline
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "{ENV_BASELINE} must be the lowercase hex baseline commit (7 to 40 digits)"
    );
    (out, baseline)
}

fn parent() {
    let (out, baseline) = require_output();
    let name = libtest_name();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let token = format!("{}-{nanos}", std::process::id());
    let mut child = Command::new(std::env::current_exe().expect("current_exe"))
        .args([
            name.as_str(),
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(ENV_CHILD_OUT, &out)
        .env(ENV_CHILD_TOKEN, &token)
        .env_remove(ENV_OUT)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn generator child");
    let stdout = child.stdout.take().expect("child stdout");
    let mut stderr = child.stderr.take().expect("child stderr");
    let stdin = child.stdin.take();
    let mut guard = Guard {
        child,
        _stdin: stdin,
        reaped: false,
    };
    let (tx, rx) = mpsc::channel::<Option<String>>();
    let out_thread = thread::spawn(move || {
        let mut sent = false;
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if !sent && let Some(i) = line.find(WITNESS) {
                sent = true;
                let _ = tx.send(Some(line[i + WITNESS.len()..].trim_end().to_owned()));
            }
        }
        let _ = tx.send(None);
    });
    let err_thread = thread::spawn(move || {
        let mut v = Vec::new();
        let _ = stderr.read_to_end(&mut v);
        v
    });
    let line = match rx.recv_timeout(WITNESS_TIMEOUT) {
        Ok(Some(line)) => line,
        other => {
            drop(guard);
            let err = err_thread.join().unwrap_or_default();
            panic!(
                "generator child gave no witness ({other:?}); child stderr:\n{}",
                String::from_utf8_lossy(&err)
            );
        }
    };
    let witness: Value = serde_json::from_str(&line).expect("witness JSON");
    assert_eq!(witness["token"], json!(token), "witness token");
    assert_eq!(witness["pid"], json!(guard.child.id()), "witness pid");
    assert!(
        matches!(guard.child.try_wait(), Ok(None)),
        "child must still be parked with the Queue open when killed"
    );
    guard.child.kill().expect("SIGKILL child");
    let status = guard.child.wait().expect("reap child");
    guard.reaped = true;
    drop(guard);
    let _ = out_thread.join();
    let _ = err_thread.join();
    assert_eq!(
        (status.signal(), status.code()),
        (Some(9), None),
        "child must end by SIGKILL"
    );

    // Freeze the generated state before any further check.
    let entries = tree(&out, &[DOMAIN, BACKUP]);
    let domain = out.join(DOMAIN);
    let wal = wal_summary(&fs::read(domain.join("core.sqlite3-wal")).expect("WAL present"));
    assert!(
        wal["commit_frames"].as_u64().unwrap() >= 1,
        "WAL must hold at least one committed frame: {wal}"
    );
    assert!(
        domain.join("core.sqlite3-shm").is_file(),
        "WAL index must be present after the kill"
    );
    let active = fs::read(domain.join("active")).expect("marker");
    let marker: Value = serde_json::from_slice(&active).expect("marker JSON");
    let versions = [
        "schema_version",
        "writer_floor",
        "object_version",
        "checkpoint_version",
    ]
    .map(|k| marker[k].as_u64().unwrap_or(0));
    assert_eq!(
        versions,
        [2, 2, 1, 2],
        "baseline marker must be v2 (schema, floor, object, checkpoint)"
    );
    let db = fs::read(domain.join("core.sqlite3")).expect("database");
    let user_version = u32::from_be_bytes(db[60..64].try_into().unwrap());
    assert_eq!(user_version, 2, "SQLite header user_version");
    assert_eq!(&db[18..20], &[2, 2], "database header must be in WAL mode");
    let cas: Vec<String> = entries
        .iter()
        .filter_map(|e| e["path"].as_str())
        .filter_map(|p| p.strip_prefix("domain/objects/"))
        .filter(|n| n.len() == 64 && n.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_owned)
        .collect();
    let originals: BTreeSet<String> = [
        sha_hex(TEXT_A.as_bytes()),
        sha_hex(&attachment(SEED_A)),
        sha_hex(TEXT_B.as_bytes()),
        sha_hex(TEXT_C.as_bytes()),
        sha_hex(&attachment(SEED_C)),
        sha_hex(TEXT_D.as_bytes()),
    ]
    .into();
    assert_eq!(
        cas.iter().cloned().collect::<BTreeSet<_>>(),
        originals,
        "domain CAS must hold exactly the six produced originals"
    );

    let checks = verify_copies(&out, &witness);

    // The originals must be byte- and metadata-identical after every check.
    assert_eq!(
        tree(&out, &[DOMAIN, BACKUP]),
        entries,
        "generated state changed while it was verified"
    );
    let texts: serde_json::Map<String, Value> = [
        ("a", TEXT_A.as_bytes().to_vec()),
        ("a_attachment", attachment(SEED_A)),
        ("b", TEXT_B.as_bytes().to_vec()),
        ("c", TEXT_C.as_bytes().to_vec()),
        ("c_attachment", attachment(SEED_C)),
        ("d", TEXT_D.as_bytes().to_vec()),
    ]
    .into_iter()
    .map(|(k, v)| {
        (
            k.to_owned(),
            json!({ "len": v.len(), "sha256": sha_hex(&v) }),
        )
    })
    .collect();
    let manifest = json!({
        "format": MANIFEST_FORMAT,
        "baseline": baseline,
        "generator": name,
        "writes": {
            "store": [KEY_A, KEY_B],
            "backup_after": KEY_B,
            "queue": [KEY_C, KEY_D],
            "end": "SIGKILL with Queue open",
        },
        "originals": texts,
        "marker": {
            "schema_version": versions[0],
            "writer_floor": versions[1],
            "object_version": versions[2],
            "checkpoint_version": versions[3],
            "sha256": sha_hex(&active),
        },
        "user_version": user_version,
        "wal": wal,
        "cas_objects": cas,
        "verified": checks,
        "entries": entries,
    });
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(out.join("manifest.json"))
        .expect("create manifest.json");
    f.write_all(&serde_json::to_vec_pretty(&manifest).unwrap())
        .and_then(|()| f.sync_all())
        .expect("write manifest.json");
    println!(
        "WP06-V2-FIXTURE manifest_sha256={} entries={} wal_commit_frames={} backup={}",
        sha_hex(&fs::read(out.join("manifest.json")).unwrap()),
        manifest["entries"].as_array().unwrap().len(),
        manifest["wal"]["commit_frames"],
        manifest["verified"]["backup"]["snapshot_id"],
    );
}

/// Baseline-side proof that the fixture is a replayable v2 domain and a valid
/// whole-v2 backup. Runs on disposable copies only.
fn verify_copies(out: &Path, w: &Value) -> Value {
    let ws = tempfile::Builder::new()
        .prefix("wp06-v2-verify-")
        .tempdir()
        .expect("verification workspace");
    let tx = |k: &str| w[k]["tx_seq"].as_u64().unwrap();
    let ev = |k: &str| w[k]["event_seq"].as_u64().unwrap();
    let src = |k: &str| SourceId(w[k]["source"].as_str().unwrap().to_owned());

    // The main database file alone lacks the Queue commits held in the WAL.
    let main_only = ws.path().join("main_only");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&main_only)
        .unwrap();
    fs::copy(
        out.join(DOMAIN).join("core.sqlite3"),
        main_only.join("core.sqlite3"),
    )
    .unwrap();
    // A read query on the disposable copy only; no business row is written.
    let main_tx: u64 = {
        let db = rusqlite::Connection::open(main_only.join("core.sqlite3"))
            .expect("open main-file-only copy");
        db.query_row("SELECT tx_head FROM domain WHERE singleton=1", [], |r| {
            r.get(0)
        })
        .expect("main-file-only tx_head")
    };
    assert_eq!(main_tx, tx("b"), "main file alone must end at B");

    // Backup: Backup::open verifies database digest, inventory and objects.
    copy_tree(&out.join(BACKUP), &ws.path().join(BACKUP));
    let backup = Backup::open(&ws.path().join(BACKUP)).expect("Backup::open on copy");
    let m = backup.manifest();
    assert_eq!(
        (m.format.as_str(), m.schema_version, m.decoder_version),
        ("whole-v2", 2, 2),
        "backup format"
    );
    assert!(m.complete && m.missing.is_empty(), "backup complete");
    assert_eq!(
        (m.tx_head, m.event_head),
        (tx("b"), ev("b")),
        "backup heads at B"
    );
    assert_eq!(json!(m.snapshot_id), w["snapshot_id"], "published snapshot");
    let objects: BTreeSet<&str> = m.objects.iter().map(|o| o.digest.as_str()).collect();
    let expected = [
        sha_hex(TEXT_A.as_bytes()),
        sha_hex(&attachment(SEED_A)),
        sha_hex(TEXT_B.as_bytes()),
    ];
    assert_eq!(
        objects,
        expected
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<&str>>(),
        "backup objects are A, A attachment and B"
    );
    let backup_summary = json!({
        "snapshot_id": m.snapshot_id,
        "format": m.format,
        "schema_version": m.schema_version,
        "decoder_version": m.decoder_version,
        "tx_head": m.tx_head,
        "event_head": m.event_head,
        "database_digest": m.database_digest,
        "objects": objects,
    });
    let domain_id = m.domain_id.clone();
    drop(backup);

    // Domain: inspect, then a cold open that replays the WAL on the copy.
    copy_tree(&out.join(DOMAIN), &ws.path().join(DOMAIN));
    let copy = ws.path().join(DOMAIN);
    let i = Store::inspect(&copy).expect("Store::inspect on copy");
    assert_eq!(
        (i.writable_format, i.schema_version, i.writer_floor),
        (true, 2, 2),
        "baseline inspection"
    );
    let store = Store::open(&copy).expect("baseline cold open of the WAL copy");
    let status = store.status().expect("status");
    assert_eq!(status.domain_id, domain_id, "backup belongs to this domain");
    assert_eq!(
        (status.tx_head, status.event_head),
        (tx("d"), ev("d")),
        "replayed heads at D"
    );
    let owner = w["owner"].as_str().expect("owner token");
    let p = store.authenticate(owner).expect("authenticate owner");
    for (k, text) in [("a", TEXT_A), ("b", TEXT_B), ("c", TEXT_C), ("d", TEXT_D)] {
        let page = p.read(&src(k), 0, crate::log::MAX_PAGE).expect("read");
        assert!(
            page.bytes == text.as_bytes() && page.done,
            "readback {k} from replayed copy"
        );
    }
    assert_eq!(
        p.attachment(&src("c")).expect("attachment C"),
        attachment(SEED_C),
        "WAL-only attachment C"
    );
    let rc = p
        .receipt(KEY_C)
        .expect("receipt C")
        .expect("receipt C present");
    assert_eq!(
        (rc.tx_seq, rc.source_id.0.as_str()),
        (tx("c"), w["c"]["source"].as_str().unwrap()),
        "receipt C by original key"
    );
    json!({
        "main_file_tx_head": main_tx,
        "replayed": { "tx_head": status.tx_head, "event_head": status.event_head },
        "readback": ["a", "b", "c", "d", "c_attachment"],
        "backup": backup_summary,
    })
}

// ---------------------------------------------------------------- helpers

/// Sorted, relative, metadata-plus-content listing. Fails on any entry that
/// is neither a regular file nor a directory.
fn tree(base: &Path, tops: &[&str]) -> Vec<Value> {
    let mut out = Vec::new();
    for top in tops {
        walk(base, Path::new(top), &mut out);
    }
    out
}

fn walk(base: &Path, rel: &Path, out: &mut Vec<Value>) {
    let path = base.join(rel);
    let meta = fs::symlink_metadata(&path).expect("entry metadata");
    let rel_s = rel.to_str().expect("UTF-8 entry name").to_owned();
    let mut e = json!({
        "path": rel_s,
        "mode": meta.mode() & 0o7777,
        "mtime_s": meta.mtime(),
        "mtime_ns": meta.mtime_nsec(),
    });
    if meta.is_dir() {
        e["kind"] = json!("dir");
        out.push(e);
        let mut names: Vec<_> = fs::read_dir(&path)
            .expect("read dir")
            .map(|d| d.expect("dir entry").file_name())
            .collect();
        names.sort();
        for name in names {
            walk(base, &rel.join(name), out);
        }
    } else if meta.is_file() {
        let bytes = fs::read(&path).expect("read entry");
        e["kind"] = json!("file");
        e["len"] = json!(bytes.len());
        e["sha256"] = json!(sha_hex(&bytes));
        out.push(e);
    } else {
        panic!("unexpected entry kind at {rel_s}");
    }
}

/// Copy preserving mode and mtime. Directory metadata is set after children.
fn copy_tree(src: &Path, dst: &Path) {
    let meta = fs::symlink_metadata(src).expect("source metadata");
    if meta.is_dir() {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(dst)
            .expect("mkdir");
        let mut names: Vec<_> = fs::read_dir(src)
            .expect("read dir")
            .map(|d| d.expect("dir entry").file_name())
            .collect();
        names.sort();
        for name in names {
            copy_tree(&src.join(&name), &dst.join(&name));
        }
    } else if meta.is_file() {
        fs::copy(src, dst).expect("copy file");
    } else {
        panic!("unexpected entry kind in fixture");
    }
    fs::set_permissions(dst, fs::Permissions::from_mode(meta.mode() & 0o7777)).expect("chmod");
    File::open(dst)
        .and_then(|f| f.set_modified(meta.modified()?))
        .expect("set mtime");
}

/// Header and current-generation frame counts of a SQLite WAL image.
fn wal_summary(bytes: &[u8]) -> Value {
    assert!(bytes.len() > 32, "WAL must contain frames");
    let be = |r: std::ops::Range<usize>| u32::from_be_bytes(bytes[r].try_into().unwrap());
    assert!(matches!(be(0..4), 0x377f0682 | 0x377f0683), "WAL magic");
    let page = be(8..12) as usize;
    assert!(
        (512..=65536).contains(&page) && page.is_power_of_two(),
        "WAL page size"
    );
    let salt = &bytes[16..24];
    let (mut frames, mut commits) = (0u64, 0u64);
    for f in bytes[32..].chunks_exact(24 + page) {
        if &f[8..16] != salt {
            break;
        }
        frames += 1;
        if f[4..8] != [0; 4] {
            commits += 1;
        }
    }
    json!({
        "len": bytes.len(),
        "page_size": page,
        "current_frames": frames,
        "commit_frames": commits,
        "sha256": sha_hex(bytes),
    })
}
