//! WP06 #16 V1 (cases §5.16, plan S1, frozen expectation E17, risk R0).
//!
//! The candidate must refuse a v2 domain and a whole-v2 backup with a typed
//! answer and leave every byte and timestamp unchanged: no initialization,
//! downgrade, rewrite, WAL replay, checkpoint, migration or new backup.
//!
//! Frozen criteria (before the candidate exists):
//! - `Store::inspect` decodes the v2 marker as `writable_format == false`,
//!   `schema_version == 2`, `writer_floor == 2`. This is the typed version
//!   answer. Every opening or maintenance entry returns `Error::Domain`
//!   ("unsafe or incompatible domain"), as for every other unsupported format.
//!   Entries: `Store::open`, `Queue::open`, `Store::create`, `Store::snapshot`,
//!   `inspect_start` (Reopen, Upgrade, OfflineRestore), `Store::damaged_objects`,
//!   `Store::collect`, `Store::collect_until`, `Backup::open`.
//! - A healthy v3 domain `e` cannot capture into the v2 repository. It keeps
//!   committing, reading and backing up as `whole-v3` (plan S1 marker 3/1/3/3,
//!   `user_version=3`, `whole-v3`).
//! - Zero change: every entry under the domain and the repository keeps its
//!   kind, mode, length, SHA-256, mtime, ctime, inode and link count.
//!
//! Two tests:
//! - `v1_storage_v2_fixture_refused_zero_change_c_normal_wp06` (manual,
//!   ignored) is V1 proper. It reads the fixture produced on the v2 baseline by
//!   `make_v2::generate_v2_fixture_wp06` from `$SECRETARY_WP06_V2_FIXTURE`,
//!   checks the fixture against its manifest, and runs everything on a
//!   disposable copy. The fixture holds a real WAL left by a SIGKILLed writer.
//!   A missing, empty or drifted fixture fails explicitly.
//! - `v1_storage_v2_label_control_refused_zero_change_c_normal_wp06` (default,
//!   offline) is an applicable small control, not V1. The candidate writes a v3
//!   domain and backup through production entries. Only the version labels
//!   (marker versions, SQLite header user_version, backup manifest versions)
//!   on the closed disposable copy are set to v2. It shows that the version
//!   decision alone refuses with zero change. Restoring the original bytes
//!   must reopen, so the control is not vacuous. It has no WAL and no
//!   baseline-written rows, so it cannot replace V1.
use crate::diagnostics::{StartMode, inspect_start};
use crate::queue::{Config as QueueConfig, Queue};
use crate::{Backup, Error, Receipt, Store};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const ENV_FIXTURE: &str = "SECRETARY_WP06_V2_FIXTURE";
const FIXTURE_FORMAT: &str = "secretary-wp06-v2-fixture/1";
const DOMAIN: &str = "domain";
const BACKUP: &str = "backup";
const MARKER_KEYS: [&str; 4] = [
    "schema_version",
    "writer_floor",
    "object_version",
    "checkpoint_version",
];
/// (schema, floor, object, checkpoint) in `MARKER_KEYS` order.
const V2_MARKER: [u64; 4] = [2, 2, 1, 2];
const V3_MARKER: [u64; 4] = [3, 3, 1, 3];
const V2_USER_VERSION: u32 = 2;
const V3_USER_VERSION: u32 = 3;
const V2_BACKUP: &str = "whole-v2";
const V3_BACKUP: &str = "whole-v3";

fn sha_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

// ------------------------------------------------------------ file state

/// Sorted relative listing of `tops` under `base`. `strict` adds inode, link
/// count and ctime, which a copy cannot reproduce but a refusal must keep.
fn state(base: &Path, tops: &[&str], strict: bool) -> Vec<Value> {
    let mut out = Vec::new();
    for top in tops {
        walk(base, Path::new(top), strict, &mut out);
    }
    out
}

fn walk(base: &Path, rel: &Path, strict: bool, out: &mut Vec<Value>) {
    let path = base.join(rel);
    let meta = fs::symlink_metadata(&path)
        .unwrap_or_else(|e| panic!("metadata of {}: {e}", rel.display()));
    let rel_s = rel.to_str().expect("UTF-8 entry name").to_owned();
    let mut e = json!({
        "path": rel_s,
        "mode": meta.mode() & 0o7777,
        "mtime_s": meta.mtime(),
        "mtime_ns": meta.mtime_nsec(),
    });
    if strict {
        e["ino"] = json!(meta.ino());
        e["nlink"] = json!(meta.nlink());
        e["ctime_s"] = json!(meta.ctime());
        e["ctime_ns"] = json!(meta.ctime_nsec());
    }
    if meta.is_dir() {
        e["kind"] = json!("dir");
        out.push(e);
        let mut names: Vec<_> = fs::read_dir(&path)
            .expect("read dir")
            .map(|d| d.expect("dir entry").file_name())
            .collect();
        names.sort();
        for name in names {
            walk(base, &rel.join(name), strict, out);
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

/// Paths that were added, removed or changed in any recorded field.
fn changed(before: &[Value], after: &[Value]) -> Vec<String> {
    let index = |v: &[Value]| -> BTreeMap<String, Value> {
        v.iter()
            .map(|e| (e["path"].as_str().unwrap().to_owned(), e.clone()))
            .collect()
    };
    let (b, a) = (index(before), index(after));
    let mut paths: Vec<String> = b
        .keys()
        .chain(a.keys())
        .filter(|p| b.get(*p) != a.get(*p))
        .cloned()
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

fn assert_unchanged(n: &str, label: &str, before: &[Value], after: &[Value]) {
    assert!(!before.is_empty(), "{n}: {label}: empty state listing");
    let diff = changed(before, after);
    assert!(diff.is_empty(), "{n}: {label}: changed entries {diff:?}");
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

/// Rewrite a closed disposable file in place, keeping its mode.
fn rewrite(path: &Path, bytes: &[u8]) {
    let mode = fs::metadata(path).expect("metadata").permissions();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).expect("chmod rw");
    fs::write(path, bytes).expect("rewrite");
    fs::set_permissions(path, mode).expect("restore mode");
}

/// SQLite header field "user version": 4 bytes big-endian at offset 60.
fn header_user_version(db: &[u8]) -> u32 {
    u32::from_be_bytes(db[60..64].try_into().unwrap())
}

fn marker_versions(raw: &[u8]) -> [u64; 4] {
    let m: Value = serde_json::from_slice(raw).expect("marker JSON");
    MARKER_KEYS.map(|k| m[k].as_u64().unwrap_or(0))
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

fn snapshot_dir(repo: &Path) -> PathBuf {
    let name = fs::read_to_string(repo.join("current")).expect("backup current pointer");
    repo.join(name.trim())
}

// ------------------------------------------------------ healthy domain e

/// An independent v3 domain kept open across the refusals. Fields drop in
/// order, so the Store closes before its workspace is removed.
struct Healthy {
    store: Store,
    owner: String,
    first: Receipt,
    _ws: tempfile::TempDir,
}

fn healthy(n: &str) -> Healthy {
    let ws = tempfile::Builder::new()
        .prefix("wp06-v1-e-")
        .tempdir()
        .expect("e workspace");
    let (store, creds) =
        Store::create(&ws.path().join("e")).unwrap_or_else(|err| panic!("{n}: create e {err:?}"));
    let first = store
        .authenticate(&creds.p)
        .and_then(|p| p.append("v1-e-before", "e before the v2 refusals", None))
        .unwrap_or_else(|err| panic!("{n}: e first append {err:?}"));
    Healthy {
        store,
        owner: creds.p,
        first,
        _ws: ws,
    }
}

/// e commits, reads back and backs up as v3 after the refusals.
fn healthy_progress(n: &str, e: &Healthy) -> Value {
    let s0 = e.store.status().expect("e status");
    assert_eq!(s0.tx_head, e.first.tx_seq, "{n}: e unchanged by refusals");
    let p = e.store.authenticate(&e.owner).expect("e owner");
    let text = "e after the v2 refusals";
    let r = p
        .append("v1-e-after", text, None)
        .unwrap_or_else(|err| panic!("{n}: e append after refusals {err:?}"));
    assert_eq!(r.tx_seq, s0.tx_head + 1, "{n}: e advanced by one");
    let page = p
        .read(&r.source_id, 0, crate::log::MAX_PAGE)
        .expect("e read");
    assert!(
        page.bytes == text.as_bytes() && page.done,
        "{n}: e readback"
    );
    let repo = tempfile::Builder::new()
        .prefix("wp06-v1-e-backup-")
        .tempdir()
        .expect("e backup workspace");
    let b = e
        .store
        .backup(&repo.path().join("repo"))
        .unwrap_or_else(|err| panic!("{n}: e backup {err:?}"));
    let m = b.manifest();
    assert_eq!(
        (m.format.as_str(), m.schema_version, m.tx_head),
        (V3_BACKUP, 3, r.tx_seq),
        "{n}: e backs up as whole-v3"
    );
    json!({ "e_tx_head": r.tx_seq, "e_backup_format": m.format })
}

// ------------------------------------------------------------- refusals

/// Every opening, diagnostic and maintenance entry against the v2 domain and
/// repository. Returns the observed answers in call order.
fn refuse(n: &str, domain: &Path, repo: &Path, e: &Healthy) -> Value {
    let mut seen = Map::new();
    let i = Store::inspect(domain);
    seen.insert("Store::inspect".into(), json!(format!("{i:?}")));
    assert!(
        matches!(&i, Ok(x) if !x.writable_format && x.schema_version == 2 && x.writer_floor == 2),
        "{n}: Store::inspect must decode v2 as not writable, got {i:?}"
    );
    let mut expect_domain = |name: &str, got: Option<Error>| {
        seen.insert(name.into(), json!(format!("{got:?}")));
        assert_eq!(got, Some(Error::Domain), "{n}: {name} on v2");
    };
    expect_domain("Store::open", Store::open(domain).err());
    expect_domain(
        "Queue::open",
        Queue::open(domain, QueueConfig::default()).err(),
    );
    expect_domain("Store::create", Store::create(domain).err());
    expect_domain("Store::snapshot", Store::snapshot(domain).err());
    for mode in [
        StartMode::Reopen,
        StartMode::Upgrade,
        StartMode::OfflineRestore,
    ] {
        let s = inspect_start(domain, mode);
        assert!(
            !s.ready && s.status.is_none(),
            "{n}: inspect_start {mode:?} must not report a ready v2 domain"
        );
        expect_domain(&format!("inspect_start::{mode:?}"), s.error);
    }
    expect_domain(
        "Store::damaged_objects",
        Store::damaged_objects(domain).err(),
    );
    expect_domain(
        "Store::collect",
        Store::collect(domain, Duration::ZERO).err(),
    );
    expect_domain(
        "Store::collect_until",
        Store::collect_until(domain, SystemTime::now() - Duration::from_secs(1)).err(),
    );
    expect_domain("Backup::open", Backup::open(repo).err());
    // Capture by a healthy v3 writer must not publish into the v2 repository.
    let captured = e.store.backup(repo).err();
    seen.insert("e.backup(v2 repo)".into(), json!(format!("{captured:?}")));
    assert!(
        captured.is_some(),
        "{n}: a v3 writer must not capture into a v2 repository"
    );
    Value::Object(seen)
}

// ------------------------------------------------------------------ V1

fn require_fixture() -> PathBuf {
    let raw = std::env::var_os(ENV_FIXTURE).unwrap_or_else(|| {
        panic!("{ENV_FIXTURE} is unset; point it at the baseline generator output directory")
    });
    assert!(!raw.is_empty(), "{ENV_FIXTURE} is empty");
    let dir = PathBuf::from(raw);
    assert!(dir.is_absolute(), "{ENV_FIXTURE} must be absolute");
    assert!(dir.is_dir(), "{ENV_FIXTURE} is not a directory");
    assert!(
        fs::read_dir(&dir).expect("read fixture").next().is_some(),
        "{ENV_FIXTURE} is an empty directory; run the baseline generator first"
    );
    for name in ["manifest.json", DOMAIN, BACKUP] {
        assert!(
            dir.join(name).exists(),
            "{ENV_FIXTURE} lacks {name}; not a generator output"
        );
    }
    dir
}

#[test]
#[ignore = "manual: needs SECRETARY_WP06_V2_FIXTURE from make_v2 on the v2 baseline"]
fn v1_storage_v2_fixture_refused_zero_change_c_normal_wp06() {
    let n = "v1_storage_v2_fixture_refused_zero_change_c_normal_wp06";
    let fixture = require_fixture();
    let manifest_bytes = fs::read(fixture.join("manifest.json")).expect("read manifest.json");
    let manifest: Value = serde_json::from_slice(&manifest_bytes).expect("manifest JSON");
    assert_eq!(
        manifest["format"],
        json!(FIXTURE_FORMAT),
        "{n}: manifest format"
    );
    let entries: Vec<Value> = manifest["entries"].as_array().cloned().unwrap_or_default();
    assert!(!entries.is_empty(), "{n}: manifest lists no entries");
    assert!(
        manifest["wal"]["commit_frames"].as_u64().unwrap_or(0) >= 1,
        "{n}: fixture manifest records no committed WAL frame"
    );

    // The original matches its manifest. A drifted copy (for example without
    // `cp -Rp`) is not the verified fixture.
    assert_unchanged(
        n,
        "fixture vs manifest",
        &entries,
        &state(&fixture, &[DOMAIN, BACKUP], false),
    );

    let ws = tempfile::Builder::new()
        .prefix("wp06-v1-")
        .tempdir()
        .expect("workspace");
    copy_tree(&fixture.join(DOMAIN), &ws.path().join(DOMAIN));
    copy_tree(&fixture.join(BACKUP), &ws.path().join(BACKUP));
    assert_unchanged(
        n,
        "copy vs manifest",
        &entries,
        &state(ws.path(), &[DOMAIN, BACKUP], false),
    );
    let domain = ws.path().join(DOMAIN);
    let repo = ws.path().join(BACKUP);

    // Independent recheck of the copy's version labels, WAL and CAS.
    let active = fs::read(domain.join("active")).expect("marker");
    assert_eq!(marker_versions(&active), V2_MARKER, "{n}: v2 marker");
    let db = fs::read(domain.join("core.sqlite3")).expect("database");
    assert_eq!(
        header_user_version(&db),
        V2_USER_VERSION,
        "{n}: user_version"
    );
    assert_eq!(&db[18..20], &[2, 2], "{n}: database in WAL mode");
    let wal = wal_summary(&fs::read(domain.join("core.sqlite3-wal")).expect("WAL present"));
    assert!(
        wal["commit_frames"].as_u64().unwrap() >= 1 && wal == manifest["wal"],
        "{n}: WAL {wal} differs from manifest {}",
        manifest["wal"]
    );
    let cas: Vec<&str> = manifest["cas_objects"]
        .as_array()
        .map(|v| v.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    assert!(!cas.is_empty(), "{n}: manifest lists no CAS originals");
    for d in &cas {
        let bytes = fs::read(domain.join("objects").join(d)).expect("CAS original");
        assert_eq!(&sha_hex(&bytes), d, "{n}: CAS original content address");
    }
    let snap = snapshot_dir(&repo);
    let bm: Value =
        serde_json::from_slice(&fs::read(snap.join("manifest.json")).expect("backup manifest"))
            .expect("backup manifest JSON");
    assert_eq!(
        (&bm["format"], &bm["schema_version"]),
        (&json!(V2_BACKUP), &json!(2)),
        "{n}: whole-v2 backup"
    );
    let backup_db = fs::read(snap.join("core.sqlite3")).expect("backup database");
    assert_eq!(
        json!(sha_hex(&backup_db)),
        bm["database_digest"],
        "{n}: backup database digest"
    );

    let e = healthy(n);
    let before = state(ws.path(), &[DOMAIN, BACKUP], true);
    let refusals = refuse(n, &domain, &repo, &e);
    let after = state(ws.path(), &[DOMAIN, BACKUP], true);
    assert_unchanged(n, "v2 domain and backup across refusals", &before, &after);
    let progress = healthy_progress(n, &e);
    assert_unchanged(
        n,
        "original fixture after the run",
        &entries,
        &state(&fixture, &[DOMAIN, BACKUP], false),
    );

    let snap_rel = format!(
        "{BACKUP}/{}/core.sqlite3",
        snap.file_name().unwrap().to_str().unwrap()
    );
    let key: Map<String, Value> = before
        .iter()
        .filter(|x| {
            matches!(
                x["path"].as_str(),
                Some(p) if p == "domain/active"
                    || p == "domain/core.sqlite3"
                    || p == "domain/core.sqlite3-wal"
                    || p == snap_rel
            )
        })
        .map(|x| {
            (
                x["path"].as_str().unwrap().to_owned(),
                json!({
                    "sha256": x["sha256"], "len": x["len"],
                    "mtime_s": x["mtime_s"], "mtime_ns": x["mtime_ns"],
                }),
            )
        })
        .collect();
    assert_eq!(key.len(), 4, "{n}: key files present");
    println!(
        "WP06-V1-EVIDENCE {}",
        json!({
            "test": n,
            "fixture_manifest_sha256": sha_hex(&manifest_bytes),
            "baseline": manifest["baseline"],
            "marker": { "versions": V2_MARKER, "sha256": sha_hex(&active) },
            "user_version": V2_USER_VERSION,
            "wal": wal,
            "cas_objects": cas,
            "backup": { "format": bm["format"], "snapshot_id": bm["snapshot_id"],
                        "database_digest": bm["database_digest"] },
            "key_files": key,
            "refusals": refusals,
            "zero_change_entries": before.len(),
            "healthy": progress,
        })
    );
}

// ------------------------------------------------------ default control

/// Set the four marker versions and recompute `completion` with the b4ec206
/// proof (SHA-256 of the JSON tuple). An unsupported marker's proof is not
/// what this control relies on; it only keeps the marker close to a real one.
fn relabel_marker(raw: &[u8], v: [u64; 4]) -> Vec<u8> {
    let mut m: Map<String, Value> = serde_json::from_slice(raw).expect("marker object");
    for (k, x) in MARKER_KEYS.iter().zip(v) {
        m.insert((*k).to_owned(), json!(x));
    }
    let proof = serde_json::to_vec(&(
        m["directory_id"].as_str().unwrap(),
        m["domain_id"].as_str().unwrap(),
        m["takeover_id"].as_str().unwrap(),
        m["restore_epoch"].as_u64().unwrap(),
        m["profile"].as_str().unwrap(),
        v[0] as u32,
        v[1] as u32,
        v[2] as u32,
        v[3] as u32,
    ))
    .unwrap();
    m.insert("completion".into(), json!(sha_hex(&proof)));
    serde_json::to_vec(&m).unwrap()
}

fn with_user_version(db: &[u8], v: u32) -> Vec<u8> {
    let mut out = db.to_vec();
    out[60..64].copy_from_slice(&v.to_be_bytes());
    out
}

#[test]
fn v1_storage_v2_label_control_refused_zero_change_c_normal_wp06() {
    let n = "v1_storage_v2_label_control_refused_zero_change_c_normal_wp06";
    let ws = tempfile::Builder::new()
        .prefix("wp06-v1-control-")
        .tempdir()
        .expect("workspace");
    let domain = ws.path().join(DOMAIN);
    let repo = ws.path().join(BACKUP);
    let attachment: Vec<u8> = (0..4096u32).map(|i| (i % 251) as u8).collect();
    let tx_head = {
        let (store, creds) = Store::create(&domain).unwrap_or_else(|e| panic!("{n}: create {e:?}"));
        let p = store.authenticate(&creds.p).expect("owner");
        p.append("v1-control-a", "control A 中文 🙂", Some(&attachment))
            .unwrap_or_else(|e| panic!("{n}: append A {e:?}"));
        let rb = p
            .append("v1-control-b", "control B", None)
            .unwrap_or_else(|e| panic!("{n}: append B {e:?}"));
        let b = store
            .backup(&repo)
            .unwrap_or_else(|e| panic!("{n}: backup {e:?}"));
        assert_eq!(
            (b.manifest().format.as_str(), b.manifest().schema_version),
            (V3_BACKUP, 3),
            "{n}: candidate backs up as whole-v3"
        );
        rb.tx_seq
    };
    assert!(
        !domain.join("core.sqlite3-wal").exists(),
        "{n}: no WAL after clean close, so the header edit is authoritative"
    );
    let i = Store::inspect(&domain).unwrap_or_else(|e| panic!("{n}: inspect {e:?}"));
    assert_eq!(
        (i.writable_format, i.schema_version, i.writer_floor),
        (true, V3_MARKER[0] as u32, V3_MARKER[1] as u32),
        "{n}: candidate writes a v3 marker"
    );
    let active_path = domain.join("active");
    let db_path = domain.join("core.sqlite3");
    let orig_active = fs::read(&active_path).unwrap();
    let orig_db = fs::read(&db_path).unwrap();
    assert_eq!(marker_versions(&orig_active), V3_MARKER, "{n}: v3 marker");
    assert_eq!(
        header_user_version(&orig_db),
        V3_USER_VERSION,
        "{n}: v3 user_version"
    );
    let snap = snapshot_dir(&repo);
    let manifest_path = snap.join("manifest.json");
    let snap_db_path = snap.join("core.sqlite3");
    let orig_manifest = fs::read(&manifest_path).unwrap();
    let orig_snap_db = fs::read(&snap_db_path).unwrap();

    // Version labels only, on closed disposable files.
    rewrite(&active_path, &relabel_marker(&orig_active, V2_MARKER));
    rewrite(&db_path, &with_user_version(&orig_db, V2_USER_VERSION));
    let snap_db = with_user_version(&orig_snap_db, V2_USER_VERSION);
    rewrite(&snap_db_path, &snap_db);
    let mut m: Map<String, Value> = serde_json::from_slice(&orig_manifest).unwrap();
    m.insert("schema_version".into(), json!(2));
    m.insert("decoder_version".into(), json!(2));
    m.insert("format".into(), json!(V2_BACKUP));
    m.insert("database_digest".into(), json!(sha_hex(&snap_db)));
    rewrite(&manifest_path, &serde_json::to_vec(&m).unwrap());

    let e = healthy(n);
    let before = state(ws.path(), &[DOMAIN, BACKUP], true);
    let refusals = refuse(n, &domain, &repo, &e);
    let after = state(ws.path(), &[DOMAIN, BACKUP], true);
    assert_unchanged(n, "relabelled domain and backup", &before, &after);
    let progress = healthy_progress(n, &e);

    // The same bytes with their v3 labels open again.
    rewrite(&active_path, &orig_active);
    rewrite(&db_path, &orig_db);
    rewrite(&snap_db_path, &orig_snap_db);
    rewrite(&manifest_path, &orig_manifest);
    let store = Store::open(&domain).unwrap_or_else(|e| panic!("{n}: reopen v3 {e:?}"));
    assert_eq!(
        store.status().expect("status").tx_head,
        tx_head,
        "{n}: restored v3 domain intact"
    );
    drop(store);
    let b = Backup::open(&repo).unwrap_or_else(|e| panic!("{n}: reopen v3 backup {e:?}"));
    assert_eq!(b.manifest().format, V3_BACKUP, "{n}: restored v3 backup");
    println!(
        "WP06-V1-CONTROL {}",
        json!({ "test": n, "refusals": refusals, "zero_change_entries": before.len(),
                "healthy": progress })
    );
}
