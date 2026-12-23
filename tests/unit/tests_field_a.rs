//! WP04-fields F1 (f001–f047: Domain, Active_directory, Command, Receipt,
//! ObjectRef, Backup) plus cross-cutting Input/Call storage identities.
//!
//! Compact data-driven matrix driving production decoders and entries
//! (`Store::inspect`, `Store::open`, `Handle::append_bound`, `Handle::verify_receipt`,
//! `Handle::withdraw`, `Backup::open`, `Handle::read_backup`, `Trace::configure`,
//! `Store::record_input`, `Store::record_call`, `Handle::input/call`,
//! `Handle::input_original/call_original`).
//! No business-table SQL writes, no mirror validator, no weakening of oracles.
//! Type-proven constraints and unavailable WP04 branches are accounted
//! separately and never marked PASS as executed runtime checks.

use crate::log::{Author, CallId, Entry, Filter, InputId, Span, Stream};
use crate::trace::Isolation;
use crate::{
    Backup, BackupObject, Binding, Credentials, Error, Handle, Inspection, Manifest, Receipt,
    ReceiptOutcome, SourceId, Status, Store, probe,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const ACTIVE: &str = "active";
const BEFORE: &str = "before_commit";
const AFTER: &str = "after_commit_before_receipt";
const I64_MAX_U64: u64 = i64::MAX as u64;
const I64_OVERFLOW_U64: u64 = (i64::MAX as u64) + 1;
const U64_OVERFLOW_DEC: &str = "18446744073709551616";
const RAW_SENTINEL: &str = "__WP04_RAW_JSON_TOKEN__";

// ------------------------------------------------------------------ accounting

#[derive(Default)]
struct Account {
    seen: std::collections::BTreeSet<(String, String)>,
    executed: Vec<String>,
    constrained: Vec<String>,
    unavailable: Vec<String>,
}

impl Account {
    fn record_key(&mut self, row: &str, variant: &str) {
        assert!(
            self.seen.insert((row.to_string(), variant.to_string())),
            "duplicate accounting for {row}:{variant}"
        );
    }
    fn pass(&mut self, row: &str, variant: &str) {
        self.record_key(row, variant);
        self.executed.push(format!("{row}:{variant}"));
    }
    fn constraint(&mut self, row: &str, variant: &str, proof: &str) {
        self.record_key(row, variant);
        self.constrained.push(format!("{row}:{variant}({proof})"));
    }
    fn gap(&mut self, row: &str, variant: &str, reason: &str) {
        self.record_key(row, variant);
        self.unavailable.push(format!("{row}:{variant}({reason})"));
    }
    fn finish(&self, suite: &str, row_start: u32, row_end: u32, expected_total: usize) {
        let total = self.executed.len() + self.constrained.len() + self.unavailable.len();
        eprintln!(
            "{}",
            json!({
                "suite": suite,
                "row_range": format!("f{row_start:03}..=f{row_end:03}"),
                "executed_count": self.executed.len(),
                "constrained_count": self.constrained.len(),
                "unavailable_count": self.unavailable.len(),
                "total": total,
                "executed": self.executed,
                "constrained": self.constrained,
                "unavailable": self.unavailable,
            })
        );
        assert_eq!(
            total, expected_total,
            "{suite}: accounted {total} != expected {expected_total}"
        );
        assert_eq!(
            self.seen.len(),
            expected_total,
            "{suite}: unique (row, variant) count {} != expected {expected_total}",
            self.seen.len()
        );
        let csv_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("docs/architecture/acceptance/decisions/WP04-fields.csv");
        let csv = fs::read_to_string(&csv_path).expect("read WP04-fields.csv");
        let mut expected_set = std::collections::BTreeSet::new();
        for line in csv.lines().skip(1) {
            if line.trim().is_empty() {
                continue;
            }
            let cols: Vec<&str> = line.split(',').collect();
            if cols.len() < 5 {
                continue;
            }
            let row = cols[2].trim();
            let Ok(num) = row.strip_prefix('f').unwrap_or("").parse::<u32>() else {
                continue;
            };
            if (row_start..=row_end).contains(&num) {
                assert!(
                    expected_set.insert((row.to_string(), cols[4].trim().to_string())),
                    "{suite}: duplicate CSV entry {row}:{}",
                    cols[4].trim()
                );
            }
        }
        assert_eq!(
            expected_set.len(),
            expected_total,
            "{suite}: CSV count {} != expected {expected_total}",
            expected_set.len()
        );
        let missing: Vec<_> = expected_set.difference(&self.seen).collect();
        let extra: Vec<_> = self.seen.difference(&expected_set).collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "{suite}: CSV mismatch missing={missing:?} extra={extra:?}"
        );
    }
}

fn inject_raw_json_token(v: &Value, raw_token: &str) -> Vec<u8> {
    let s = serde_json::to_string(v).unwrap();
    let quoted = format!("\"{RAW_SENTINEL}\"");
    assert_eq!(
        s.matches(&quoted).count(),
        1,
        "raw sentinel must appear exactly once"
    );
    s.replacen(&quoted, raw_token, 1).into_bytes()
}

// ------------------------------------------------------------------ helpers

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn workspace(prefix: &str) -> tempfile::TempDir {
    let mut b = tempfile::Builder::new();
    b.prefix(prefix);
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => b.tempdir_in(root),
        None => b.tempdir(),
    }
    .expect("private workspace")
}

fn creds_path(dir: &Path) -> PathBuf {
    dir.with_extension("creds.json")
}

struct Fx {
    ws: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
}

impl Fx {
    fn new() -> (Self, Store) {
        let ws = workspace("wp04-fa-");
        let dir = ws.path().join("d");
        let (store, creds) = Store::create(&dir).expect("create");
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(creds_path(&dir))
            .and_then(|mut f| f.write_all(&serde_json::to_vec(&creds).unwrap()))
            .expect("creds");
        (Self { ws, dir, creds }, store)
    }
    fn open(&self) -> Store {
        Store::open(&self.dir).expect("open")
    }
    fn p<'s>(&self, s: &'s Store) -> Handle<'s> {
        s.authenticate(&self.creds.p).unwrap()
    }
    fn g<'s>(&self, s: &'s Store) -> Handle<'s> {
        s.authenticate(&self.creds.g).unwrap()
    }
    fn q<'s>(&self, s: &'s Store) -> Handle<'s> {
        s.authenticate(&self.creds.q).unwrap()
    }
    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
}

fn rewrite(path: &Path, bytes: &[u8]) {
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

fn flip_last(s: &str) -> String {
    let mut out = s.to_owned();
    let ch = if out.pop() == Some('0') { '1' } else { '0' };
    out.push(ch);
    out
}

fn marker_proof(m: &Map<String, Value>) -> String {
    let bytes = serde_json::to_vec(&(
        m["directory_id"].as_str().unwrap(),
        m["domain_id"].as_str().unwrap(),
        m["takeover_id"].as_str().unwrap(),
        m["restore_epoch"].as_u64().unwrap(),
        m["profile"].as_str().unwrap(),
        m["schema_version"].as_u64().unwrap() as u32,
        m["writer_floor"].as_u64().unwrap() as u32,
        m["object_version"].as_u64().unwrap() as u32,
        m["checkpoint_version"].as_u64().unwrap() as u32,
    ))
    .unwrap();
    sha(&bytes)
}

fn edit_marker(orig: &[u8], f: impl FnOnce(&mut Map<String, Value>)) -> Vec<u8> {
    let mut m: Map<String, Value> = serde_json::from_slice(orig).unwrap();
    f(&mut m);
    serde_json::to_vec(&m).unwrap()
}

fn iso(revision: u64, until_ms: u64) -> Isolation {
    Isolation {
        storage: true,
        credentials: true,
        session: true,
        target: true,
        until_ms,
        revision,
    }
}

/// Clone a backup repository to a fresh disposable directory and apply a
/// mutation to `manifest.json` (and optionally to the snapshot directory),
/// returning the `Backup::open` result.
fn mutate_backup_manifest(
    ws: &Path,
    repo: &Path,
    tag: &str,
    mutate: impl FnOnce(&mut Map<String, Value>, &Path),
) -> Result<Backup, Error> {
    let dst = ws.join(format!("bk-{tag}"));
    copy_tree(repo, &dst);
    let snap_name = fs::read_to_string(dst.join("current")).unwrap();
    let snap_dir = dst.join(snap_name.trim());
    let mpath = snap_dir.join("manifest.json");
    let mut obj: Map<String, Value> = serde_json::from_slice(&fs::read(&mpath).unwrap()).unwrap();
    mutate(&mut obj, &snap_dir);
    rewrite(&mpath, &serde_json::to_vec(&obj).unwrap());
    Backup::open(&dst)
}

fn mutate_backup_manifest_raw(
    ws: &Path,
    repo: &Path,
    tag: &str,
    raw_token: &str,
    mutate: impl FnOnce(&mut Map<String, Value>, &Path),
) -> Result<Backup, Error> {
    let dst = ws.join(format!("bk-{tag}"));
    copy_tree(repo, &dst);
    let snap_name = fs::read_to_string(dst.join("current")).unwrap();
    let snap_dir = dst.join(snap_name.trim());
    let mpath = snap_dir.join("manifest.json");
    let mut obj: Map<String, Value> = serde_json::from_slice(&fs::read(&mpath).unwrap()).unwrap();
    mutate(&mut obj, &snap_dir);
    let raw = inject_raw_json_token(&Value::Object(obj), raw_token);
    rewrite(&mpath, &raw);
    Backup::open(&dst)
}

fn check_active_control(fx: &Fx, orig: &[u8], key: &str, want: &Receipt) {
    rewrite(&fx.path(ACTIVE), orig);
    let i = Store::inspect(&fx.dir).expect("control inspect");
    assert!(i.writable_format);
    let s = fx.open();
    assert_eq!(fx.p(&s).receipt(key).unwrap().as_ref(), Some(want));
}

// ------------------------------------------------ f001–f007 Domain (70 rows)

#[test]
fn t01_10_format_floor_f001_f007_open_domain_c_normal_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let other_status = other_store.status().unwrap();
    let r = fx.p(&store).append("k1", "alpha", Some(b"bin")).unwrap();
    let s1 = store.status().unwrap();
    drop(store);
    let orig = fs::read(fx.path(ACTIVE)).unwrap();

    // f001 Domain.domain_id (7 variants)
    type F001Case = (&'static str, fn(&mut Map<String, Value>, &Status), bool);
    let f001_cases: &[F001Case] = &[
        (
            "missing",
            |m, _| {
                m.remove("domain_id");
            },
            false,
        ),
        (
            "null",
            |m, _| {
                m.insert("domain_id".into(), Value::Null);
            },
            false,
        ),
        (
            "wrong_type",
            |m, _| {
                m.insert("domain_id".into(), json!(12345));
            },
            false,
        ),
        (
            "wrong_id_type",
            |m, _| {
                m.insert("domain_id".into(), json!("not-a-uuid"));
            },
            false,
        ),
        (
            "foreign_binding",
            |m, o| {
                m.insert("domain_id".into(), json!(o.domain_id));
                m.insert("directory_id".into(), json!(o.domain_id));
                let c = marker_proof(m);
                m.insert("completion".into(), json!(c));
            },
            true,
        ),
        (
            "forged_binding",
            |m, _| {
                let f = flip_last(m["domain_id"].as_str().unwrap());
                m.insert("domain_id".into(), json!(f));
                m.insert("directory_id".into(), json!(f));
                let c = marker_proof(m);
                m.insert("completion".into(), json!(c));
            },
            true,
        ),
    ];
    check_active_control(&fx, &orig, "k1", &r);
    acc.pass("f001", "valid");
    for &(variant, f, inspect_ok) in f001_cases {
        rewrite(
            &fx.path(ACTIVE),
            &edit_marker(&orig, |m| f(m, &other_status)),
        );
        assert_eq!(
            Store::inspect(&fx.dir).is_ok(),
            inspect_ok,
            "f001:{variant} inspect"
        );
        assert_eq!(
            Store::open(&fx.dir).err(),
            Some(Error::Domain),
            "f001:{variant} open"
        );
        check_active_control(&fx, &orig, "k1", &r);
        if variant == "wrong_id_type" {
            for cross_id in [&r.source_id.0, &s1.takeover_id] {
                rewrite(
                    &fx.path(ACTIVE),
                    &edit_marker(&orig, |m| {
                        m.insert("domain_id".into(), json!(cross_id));
                        m.insert("directory_id".into(), json!(cross_id));
                        let c = marker_proof(m);
                        m.insert("completion".into(), json!(c));
                    }),
                );
                assert!(
                    Store::inspect(&fx.dir).is_ok(),
                    "f001:wrong_id_type cross inspect"
                );
                assert_eq!(
                    Store::open(&fx.dir).err(),
                    Some(Error::Domain),
                    "f001:wrong_id_type cross open"
                );
                check_active_control(&fx, &orig, "k1", &r);
            }
        }
        acc.pass("f001", variant);
    }

    // f002 Domain.restore_epoch (13 variants)
    assert_eq!(s1.restore_epoch, 0);
    acc.pass("f002", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("0"))),
        ("below_min", Some(json!(-1))),
        ("overflow", Some(json!(I64_OVERFLOW_U64))),
        ("fraction", Some(json!(1.5))),
    ] {
        rewrite(
            &fx.path(ACTIVE),
            &edit_marker(&orig, |m| match val {
                None => {
                    m.remove("restore_epoch");
                }
                Some(v) => {
                    m.insert("restore_epoch".into(), v);
                }
            }),
        );
        assert_eq!(
            Store::inspect(&fx.dir).err(),
            Some(Error::Domain),
            "f002:{variant} inspect"
        );
        assert_eq!(
            Store::open(&fx.dir).err(),
            Some(Error::Domain),
            "f002:{variant} open"
        );
        check_active_control(&fx, &orig, "k1", &r);
        acc.pass("f002", variant);
    }
    for (variant, epoch) in [
        ("min", 0u64),
        ("min_plus_one", 1u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
        ("incompatible_binding", 7u64),
    ] {
        rewrite(
            &fx.path(ACTIVE),
            &edit_marker(&orig, |m| {
                m.insert("restore_epoch".into(), json!(epoch));
                let c = marker_proof(m);
                m.insert("completion".into(), json!(c));
            }),
        );
        let insp =
            Store::inspect(&fx.dir).unwrap_or_else(|e| panic!("f002:{variant} inspect {e:?}"));
        assert!(insp.writable_format, "f002:{variant} marker shape_ok");
        if epoch == 0 {
            let s = fx.open();
            assert_eq!(s.status().unwrap().restore_epoch, 0);
        } else {
            assert_eq!(
                Store::open(&fx.dir).err(),
                Some(Error::Domain),
                "f002:{variant} db mismatch"
            );
        }
        check_active_control(&fx, &orig, "k1", &r);
        acc.pass("f002", variant);
    }

    // f003 Domain.takeover_id (7 variants)
    acc.pass("f003", "valid");
    for (variant, val, resign) in [
        ("missing", None, false),
        ("null", Some(Value::Null), false),
        ("wrong_type", Some(json!(99)), false),
        ("wrong_id_type", Some(json!("bad-uuid")), false),
        (
            "foreign_binding",
            Some(json!(other_status.takeover_id)),
            true,
        ),
        (
            "forged_binding",
            Some(json!(flip_last(&s1.takeover_id))),
            true,
        ),
    ] {
        rewrite(
            &fx.path(ACTIVE),
            &edit_marker(&orig, |m| {
                match val {
                    None => {
                        m.remove("takeover_id");
                    }
                    Some(v) => {
                        m.insert("takeover_id".into(), v);
                    }
                }
                if resign {
                    let c = marker_proof(m);
                    m.insert("completion".into(), json!(c));
                }
            }),
        );
        assert_eq!(
            Store::inspect(&fx.dir).is_ok(),
            resign,
            "f003:{variant} inspect"
        );
        assert_eq!(
            Store::open(&fx.dir).err(),
            Some(Error::Domain),
            "f003:{variant} open"
        );
        check_active_control(&fx, &orig, "k1", &r);
        if variant == "wrong_id_type" {
            for cross_id in [&r.source_id.0, &s1.domain_id] {
                rewrite(
                    &fx.path(ACTIVE),
                    &edit_marker(&orig, |m| {
                        m.insert("takeover_id".into(), json!(cross_id));
                        let c = marker_proof(m);
                        m.insert("completion".into(), json!(c));
                    }),
                );
                assert!(
                    Store::inspect(&fx.dir).is_ok(),
                    "f003:wrong_id_type cross inspect"
                );
                assert_eq!(
                    Store::open(&fx.dir).err(),
                    Some(Error::Domain),
                    "f003:wrong_id_type cross open"
                );
                check_active_control(&fx, &orig, "k1", &r);
            }
        }
        acc.pass("f003", variant);
    }

    // f004 Domain.schema_version (14 variants)
    acc.pass("f004", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("1"))),
        ("below_min", Some(json!(0))),
        ("overflow", Some(json!(u64::from(u32::MAX) + 1))),
        ("fraction", Some(json!(1.5))),
        ("negative", Some(json!(-1))),
    ] {
        rewrite(
            &fx.path(ACTIVE),
            &edit_marker(&orig, |m| match val {
                None => {
                    m.remove("schema_version");
                }
                Some(v) => {
                    m.insert("schema_version".into(), v);
                }
            }),
        );
        assert_eq!(
            Store::inspect(&fx.dir).err(),
            Some(Error::Domain),
            "f004:{variant}"
        );
        assert_eq!(
            Store::open(&fx.dir).err(),
            Some(Error::Domain),
            "f004:{variant} open"
        );
        check_active_control(&fx, &orig, "k1", &r);
        acc.pass("f004", variant);
    }
    for (variant, ver) in [
        ("min", 1u32),
        ("min_plus_one", 2u32),
        ("interior", 42u32),
        ("max_minus_one", u32::MAX - 1),
        ("max", u32::MAX),
        ("incompatible_binding", 3u32),
    ] {
        rewrite(
            &fx.path(ACTIVE),
            &edit_marker(&orig, |m| {
                m.insert("schema_version".into(), json!(ver));
                let c = marker_proof(m);
                m.insert("completion".into(), json!(c));
            }),
        );
        let insp = Store::inspect(&fx.dir).unwrap_or_else(|e| panic!("f004:{variant} {e:?}"));
        assert_eq!(insp.schema_version, ver, "f004:{variant}");
        assert_eq!(insp.writable_format, ver == 1, "f004:{variant} writable");
        if ver == 1 {
            let s = fx.open();
            assert_eq!(s.status().unwrap().domain_id, s1.domain_id);
        } else {
            assert_eq!(
                Store::open(&fx.dir).err(),
                Some(Error::Domain),
                "f004:{variant} open"
            );
        }
        check_active_control(&fx, &orig, "k1", &r);
        acc.pass("f004", variant);
    }

    // f005 Domain.tx_head (12 variants) & f006 Domain.event_head (12 variants)
    // Derived heads in Status (u64); verify multi-event batch (+1 tx_head, +2 event_head)
    // and withdrawal (+1 tx_head, +1 event_head), plus Manifest decoder shape/bounds.
    {
        let store = fx.open();
        let before = store.status().unwrap();
        assert_eq!(
            (before.tx_head, before.event_head),
            (1, 1),
            "f005/f006 concrete low values after k1"
        );
        let batch = store
            .append_events(
                &fx.creds.p,
                "k_batch",
                &[Entry::main("e1"), Entry::main("e2")],
            )
            .unwrap();
        let after = store.status().unwrap();
        assert_eq!(
            after.tx_head,
            before.tx_head + 1,
            "f005 multi-event tx_head +1"
        );
        assert_eq!(
            after.event_head,
            before.event_head + 2,
            "f006 multi-event event_head +2"
        );
        assert_eq!(
            (after.tx_head, after.event_head),
            (2, 3),
            "f005/f006 concrete values after 2-event batch"
        );
        let g = fx.g(&store);
        let w_tok = g.issue_withdrawer().unwrap();
        g.set_withdraw(&w_tok, &batch.subjects[1], true).unwrap();
        let w = store.authenticate(&w_tok).unwrap();
        w.withdraw("w_head", &batch.subjects[1], 1, "head check")
            .unwrap();
        let after_w = store.status().unwrap();
        assert_eq!(
            after_w.tx_head,
            after.tx_head + 1,
            "f005 withdraw tx_head +1"
        );
        assert_eq!(
            after_w.event_head,
            after.event_head + 1,
            "f006 withdraw event_head +1"
        );
        assert_eq!(
            (after_w.tx_head, after_w.event_head),
            (3, 4),
            "f005/f006 concrete values after withdraw"
        );
        let repo = fx.ws.path().join("bk-heads");
        let bk = store.backup(&repo).unwrap();
        assert_eq!(bk.manifest().tx_head, after_w.tx_head);
        assert_eq!(bk.manifest().event_head, after_w.event_head);
        drop(bk);
        drop(store);
        acc.pass("f005", "valid");
        acc.pass("f006", "valid");
        for (row, field) in [("f005", "tx_head"), ("f006", "event_head")] {
            for (variant, val) in [
                ("missing", None),
                ("null", Some(Value::Null)),
                ("wrong_type", Some(json!("1"))),
                ("below_min", Some(json!(-1))),
                ("fraction", Some(json!(1.5))),
            ] {
                let res = mutate_backup_manifest(
                    fx.ws.path(),
                    &repo,
                    &format!("{row}-{variant}"),
                    |m, _| match val {
                        None => {
                            m.remove(field);
                        }
                        Some(v) => {
                            m.insert(field.into(), v);
                        }
                    },
                );
                assert_eq!(res.err(), Some(Error::Domain), "{row}:{variant}");
                acc.pass(row, variant);
            }
            {
                let res = mutate_backup_manifest_raw(
                    fx.ws.path(),
                    &repo,
                    &format!("{row}-overflow"),
                    U64_OVERFLOW_DEC,
                    |m, _| {
                        m.insert(field.into(), json!(RAW_SENTINEL));
                    },
                );
                assert_eq!(res.err(), Some(Error::Domain), "{row}:overflow");
                acc.pass(row, "overflow");
            }
            for (variant, n) in [
                ("min", 0u64),
                ("min_plus_one", 1u64),
                ("interior", 42u64),
                ("max_minus_one", I64_MAX_U64 - 1),
                ("max", I64_MAX_U64),
            ] {
                // Manifest serde accepts u64 shape; Backup::open rejects mismatch vs recovered DB.
                let res = mutate_backup_manifest(
                    fx.ws.path(),
                    &repo,
                    &format!("{row}-{variant}"),
                    |m, _| {
                        m.insert(field.into(), json!(n));
                    },
                );
                assert_eq!(res.err(), Some(Error::Domain), "{row}:{variant} vs real DB");
                acc.constraint(
                    row,
                    variant,
                    "Status.tx_head/event_head:u64 derived from SQLite",
                );
            }
        }
        // Cold reopen confirms heads persisted identically.
        let s_re = fx.open();
        assert_eq!(s_re.status().unwrap().tx_head, after_w.tx_head);
        assert_eq!(s_re.status().unwrap().event_head, after_w.event_head);
    }

    // f007 Domain.profile (5 variants)
    acc.pass("f007", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
        ("unknown_enum", Some(json!("staging"))),
    ] {
        rewrite(
            &fx.path(ACTIVE),
            &edit_marker(&orig, |m| match val {
                None => {
                    m.remove("profile");
                }
                Some(v) => {
                    m.insert("profile".into(), v);
                }
            }),
        );
        assert_eq!(
            Store::inspect(&fx.dir).err(),
            Some(Error::Domain),
            "f007:{variant}"
        );
        assert_eq!(
            Store::open(&fx.dir).err(),
            Some(Error::Domain),
            "f007:{variant} open"
        );
        check_active_control(&fx, &orig, "k1", &r);
        acc.pass("f007", variant);
    }
    // Persistent fixture-profile marker is rejected; fixture is host-activated only.
    rewrite(
        &fx.path(ACTIVE),
        &edit_marker(&orig, |m| {
            m.insert("profile".into(), json!("fixture"));
            let c = marker_proof(m);
            m.insert("completion".into(), json!(c));
        }),
    );
    assert_eq!(
        Store::open(&fx.dir).err(),
        Some(Error::Domain),
        "f007 persistent fixture marker"
    );
    check_active_control(&fx, &orig, "k1", &r);
    {
        let store = fx.open();
        assert!(!store.trace().ready().fixture);
        store.trace().configure(Some(iso(1, u64::MAX))).unwrap();
        assert!(store.trace().ready().fixture);
    }
    let _ = other_fx;
    acc.finish("f001_f007_domain", 1, 7, 70);
}

// ------------------------------------------------ f008 Isolation (10 rows)

#[test]
fn fx_01_profile_isolation_f008_open_isolation_proof_c_fixture_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let t = store.trace();

    // off_missing: normal domain starts with fixture disabled.
    assert!(!t.ready().fixture);
    acc.pass("f008", "off_missing");

    // on_valid: valid Isolation activates fixture.
    t.configure(Some(iso(1, u64::MAX))).unwrap();
    assert!(t.ready().fixture);
    assert_eq!(t.ready().config, 1);
    acc.pass("f008", "on_valid");

    // on_missing: configuring None revokes fixture.
    t.configure(None).unwrap();
    assert!(!t.ready().fixture);
    acc.pass("f008", "on_missing");

    // null: Option::None disables fixture (no activation).
    t.configure(Some(iso(2, u64::MAX))).unwrap();
    t.configure(None).unwrap();
    assert!(!t.ready().fixture);
    acc.constraint(
        "f008",
        "null",
        "configure(Option<Isolation>) None revokes fixture",
    );

    // Invalid proofs fail Denied and revoke any previously active fixture.
    t.configure(Some(iso(3, u64::MAX))).unwrap();
    assert!(t.ready().fixture);
    let mut bad_storage = iso(4, u64::MAX);
    bad_storage.storage = false;
    assert_eq!(t.configure(Some(bad_storage)).err(), Some(Error::Denied));
    assert!(
        !t.ready().fixture,
        "failed configure must revoke active fixture"
    );
    acc.pass("f008", "missing_ref");

    let mut expired = iso(5, 1);
    expired.until_ms = 1;
    assert_eq!(t.configure(Some(expired)).err(), Some(Error::Denied));
    assert!(!t.ready().fixture);
    let mut rev_zero = iso(0, u64::MAX);
    rev_zero.revision = 0;
    assert_eq!(t.configure(Some(rev_zero)).err(), Some(Error::Denied));
    acc.pass("f008", "wrong_version_for_fixed_ref");

    // off_present: configuring valid proof does not elevate normal business grants (q still denied).
    t.configure(Some(iso(6, u64::MAX))).unwrap();
    let r = fx.p(&store).append("k_iso", "body", None).unwrap();
    assert_eq!(
        fx.q(&store).read(&r.source_id, 0, 16).err(),
        Some(Error::Denied)
    );
    acc.pass("f008", "off_present");

    // Cold reopen never inherits fixture activation.
    drop(store);
    let store2 = fx.open();
    assert!(
        !store2.trace().ready().fixture,
        "fresh proof required after reopen"
    );

    // Second-domain activation isolation and foreign Grant denial.
    let (fx2, store_dom2) = Fx::new();
    let t1 = store2.trace();
    let t2 = store_dom2.trace();
    t1.configure(Some(iso(7, u64::MAX))).unwrap();
    assert!(t1.ready().fixture);
    assert!(
        !t2.ready().fixture,
        "domain 1 activation must not enable domain 2 fixture"
    );
    t2.configure(Some(iso(1, u64::MAX))).unwrap();
    assert!(t2.ready().fixture);

    let p1 = fx.p(&store2);
    let p2 = fx2.p(&store_dom2);
    let r1_dom = p1.append("k_iso_d1", "dom1-body", None).unwrap();
    let pr1 = p1.binding().unwrap().principal;
    let pr2 = p2.binding().unwrap().principal;
    let own_obs = t1
        .grant(&pr1, "iso-sess", "main", crate::trace::Capability::Observe)
        .unwrap();
    let own_spk = t1
        .grant(&pr1, "iso-sess", "main", crate::trace::Capability::Speak)
        .unwrap();
    let foreign_obs = t2
        .grant(&pr2, "iso-sess", "main", crate::trace::Capability::Observe)
        .unwrap();
    let foreign_spk = t2
        .grant(&pr2, "iso-sess", "main", crate::trace::Capability::Speak)
        .unwrap();

    assert!(!t1.permits(&foreign_obs, crate::trace::Capability::Observe));
    assert!(!t1.permits(&foreign_spk, crate::trace::Capability::Speak));
    assert_eq!(
        store2.evidence(&foreign_obs, "", None, 16).err(),
        Some(Error::Denied)
    );
    assert_eq!(
        p1.fixture_receipt(&foreign_spk, "k_iso_d1").err(),
        Some(Error::Denied)
    );
    // Domain 1's own grant still works.
    assert!(t1.permits(&own_obs, crate::trace::Capability::Observe));
    assert!(t1.permits(&own_spk, crate::trace::Capability::Speak));
    assert!(store2.evidence(&own_obs, "", None, 16).is_ok());
    assert_eq!(
        p1.fixture_receipt(&own_spk, "k_iso_d1").unwrap().as_ref(),
        Some(&r1_dom)
    );
    // Cold reopen invalidates both fixture activation and prior grant.
    drop(store2);
    let store3 = fx.open();
    assert!(!store3.trace().ready().fixture);
    assert!(
        !store3
            .trace()
            .permits(&own_obs, crate::trace::Capability::Observe)
    );
    assert!(
        !store3
            .trace()
            .permits(&own_spk, crate::trace::Capability::Speak)
    );

    // Rust typed Option<Isolation> prevents wrong_type/wrong_ref_type; cross_domain has no external ref ID.
    acc.constraint(
        "f008",
        "wrong_type",
        "Rust Option<Isolation> typed parameter",
    );
    acc.constraint(
        "f008",
        "wrong_ref_type",
        "Rust Isolation struct, no raw Ref string",
    );
    acc.gap(
        "f008",
        "cross_domain",
        "Isolation proof has no domain_id field; bound to host Trace instance",
    );

    acc.finish("f008_isolation", 8, 8, 10);
}

// ------------------------------------------------ f009–f013 Active_directory (50 rows)

#[test]
fn t01_10_format_floor_f009_f013_open_active_directory_c_normal_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let other_status = other_store.status().unwrap();
    let r = fx.p(&store).append("k_ad", "active-dir", None).unwrap();
    drop(store);
    drop(other_store);
    let orig = fs::read(fx.path(ACTIVE)).unwrap();
    let other_orig = fs::read(other_fx.path(ACTIVE)).unwrap();
    let other_map: Map<String, Value> = serde_json::from_slice(&other_orig).unwrap();

    // f009 directory_id (6 variants)
    acc.pass("f009", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(42))),
        ("wrong_id_type", Some(json!("not-uuid"))),
        ("foreign_binding", Some(json!(other_status.domain_id))),
    ] {
        rewrite(
            &fx.path(ACTIVE),
            &edit_marker(&orig, |m| match val {
                None => {
                    m.remove("directory_id");
                }
                Some(v) => {
                    m.insert("directory_id".into(), v);
                }
            }),
        );
        assert_eq!(
            Store::inspect(&fx.dir).err(),
            Some(Error::Domain),
            "f009:{variant}"
        );
        assert_eq!(
            Store::open(&fx.dir).err(),
            Some(Error::Domain),
            "f009:{variant} open"
        );
        check_active_control(&fx, &orig, "k_ad", &r);
        if variant == "wrong_id_type" {
            rewrite(
                &fx.path(ACTIVE),
                &edit_marker(&orig, |m| {
                    m.insert("directory_id".into(), json!(r.source_id.0));
                    let c = marker_proof(m);
                    m.insert("completion".into(), json!(c));
                }),
            );
            assert_eq!(
                Store::inspect(&fx.dir).err(),
                Some(Error::Domain),
                "f009:wrong_id_type cross inspect"
            );
            assert_eq!(
                Store::open(&fx.dir).err(),
                Some(Error::Domain),
                "f009:wrong_id_type cross open"
            );
            check_active_control(&fx, &orig, "k_ad", &r);
        }
        acc.pass("f009", variant);
    }

    // f010 writer_floor (14 variants) & f011 schema_version (14 variants)
    for (row, field) in [("f010", "writer_floor"), ("f011", "schema_version")] {
        acc.pass(row, "valid");
        for (variant, val) in [
            ("missing", None),
            ("null", Some(Value::Null)),
            ("wrong_type", Some(json!("v1"))),
            ("below_min", Some(json!(0))),
            ("overflow", Some(json!(u64::from(u32::MAX) + 1))),
            ("fraction", Some(json!(1.5))),
            ("negative", Some(json!(-1))),
        ] {
            rewrite(
                &fx.path(ACTIVE),
                &edit_marker(&orig, |m| match val {
                    None => {
                        m.remove(field);
                    }
                    Some(v) => {
                        m.insert(field.into(), v);
                    }
                }),
            );
            assert_eq!(
                Store::inspect(&fx.dir).err(),
                Some(Error::Domain),
                "{row}:{variant}"
            );
            assert_eq!(
                Store::open(&fx.dir).err(),
                Some(Error::Domain),
                "{row}:{variant} open"
            );
            check_active_control(&fx, &orig, "k_ad", &r);
            acc.pass(row, variant);
        }
        for (variant, v) in [
            ("min", 1u32),
            ("min_plus_one", 2u32),
            ("interior", 42u32),
            ("max_minus_one", u32::MAX - 1),
            ("max", u32::MAX),
            ("incompatible_binding", 5u32),
        ] {
            rewrite(
                &fx.path(ACTIVE),
                &edit_marker(&orig, |m| {
                    m.insert(field.into(), json!(v));
                    let c = marker_proof(m);
                    m.insert("completion".into(), json!(c));
                }),
            );
            let i = Store::inspect(&fx.dir).unwrap_or_else(|e| panic!("{row}:{variant} {e:?}"));
            assert_eq!(i.writable_format, v == 1, "{row}:{variant}");
            if v == 1 {
                assert!(fx.open().status().is_ok());
            } else {
                assert_eq!(
                    Store::open(&fx.dir).err(),
                    Some(Error::Domain),
                    "{row}:{variant}"
                );
            }
            check_active_control(&fx, &orig, "k_ad", &r);
            acc.pass(row, variant);
        }
    }

    // f012 formats (object_version & checkpoint_version, 8 variants)
    acc.pass("f012", "valid");
    for (variant, f, want_insp_ok) in [
        (
            "missing",
            Box::new(|m: &mut Map<String, Value>| {
                m.remove("object_version");
            }) as Box<dyn FnOnce(&mut Map<String, Value>)>,
            false,
        ),
        (
            "null",
            Box::new(|m| {
                m.insert("checkpoint_version".into(), Value::Null);
            }),
            false,
        ),
        (
            "wrong_type",
            Box::new(|m| {
                m.insert("object_version".into(), json!("1"));
            }),
            false,
        ),
        (
            "wrong_ref_type",
            Box::new(|m| {
                m.insert("checkpoint_version".into(), json!("v1"));
            }),
            false,
        ),
        (
            "cross_domain",
            Box::new(|m| {
                m.insert("object_version".into(), json!(2));
                m.insert("checkpoint_version".into(), json!(2));
            }),
            true,
        ),
        (
            "missing_ref",
            Box::new(|m| {
                m.insert("object_version".into(), json!(0));
            }),
            false,
        ),
        (
            "wrong_version_for_fixed_ref",
            Box::new(|m| {
                m.insert("checkpoint_version".into(), json!(2));
            }),
            true,
        ),
    ] {
        rewrite(&fx.path(ACTIVE), &edit_marker(&orig, f));
        let insp = Store::inspect(&fx.dir);
        assert_eq!(insp.is_ok(), want_insp_ok, "f012:{variant} inspect");
        if let Ok(Inspection {
            writable_format, ..
        }) = insp
        {
            assert!(!writable_format, "f012:{variant} must not be writable");
        }
        assert_eq!(
            Store::open(&fx.dir).err(),
            Some(Error::Domain),
            "f012:{variant} open"
        );
        check_active_control(&fx, &orig, "k_ad", &r);
        acc.pass("f012", variant);
    }

    // f013 completion (8 variants)
    acc.pass("f013", "valid");
    let other_completion = other_map["completion"].clone();
    for (variant, f) in [
        (
            "missing",
            Box::new(|m: &mut Map<String, Value>| {
                m.remove("completion");
            }) as Box<dyn FnOnce(&mut Map<String, Value>)>,
        ),
        (
            "null",
            Box::new(|m| {
                m.insert("completion".into(), Value::Null);
            }),
        ),
        (
            "wrong_type",
            Box::new(|m| {
                m.insert("completion".into(), json!(123));
            }),
        ),
        (
            "wrong_ref_type",
            Box::new(|m| {
                m.insert("completion".into(), json!("not-hex"));
            }),
        ),
        (
            "cross_domain",
            Box::new(move |m| {
                m.insert("completion".into(), other_completion);
            }),
        ),
        (
            "missing_ref",
            Box::new(|m| {
                m.insert("completion".into(), json!("0".repeat(64)));
            }),
        ),
        (
            "wrong_version_for_fixed_ref",
            Box::new(|m| {
                let flipped = flip_last(m["completion"].as_str().unwrap());
                m.insert("completion".into(), json!(flipped));
            }),
        ),
    ] {
        rewrite(&fx.path(ACTIVE), &edit_marker(&orig, f));
        assert_eq!(
            Store::inspect(&fx.dir).err(),
            Some(Error::Domain),
            "f013:{variant}"
        );
        assert_eq!(
            Store::open(&fx.dir).err(),
            Some(Error::Domain),
            "f013:{variant} open"
        );
        check_active_control(&fx, &orig, "k_ad", &r);
        acc.pass("f013", variant);
    }

    acc.finish("f009_f013_active_directory", 9, 13, 50);
}

// ------------------------------------------------ f014–f023 Command (92 rows)

#[test]
fn t01_02_intent_route_target_rev_f014_f023_command_c_normal_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let p = fx.p(&store);
    let q = fx.q(&store);
    let g = fx.g(&store);
    let pb = p.binding().unwrap();
    let qb = q.binding().unwrap();
    let ob = other_fx.p(&other_store).binding().unwrap();

    // Control append_bound
    let r = p.append_bound(&pb, "cmd1", "hello", Some(b"att")).unwrap();
    let s1 = store.status().unwrap();

    // f014 Command.v (13 variants): positional version 1 in canonical intent.
    // Independently verify canonical_append 5-tuple starts with 1 and matches intent_digest.
    #[derive(serde::Serialize)]
    struct ObjCanon<'a> {
        role: &'a str,
        length: usize,
        digest: String,
        format: &'a str,
        version: u32,
    }
    let text_obj = ObjCanon {
        role: "text",
        length: 5,
        digest: sha(b"hello"),
        format: "utf8",
        version: 1,
    };
    let att_obj = ObjCanon {
        role: "attachment",
        length: 3,
        digest: sha(b"att"),
        format: "binary",
        version: 1,
    };
    let canonical =
        serde_json::to_vec(&(1, "log.append", "Main", &text_obj, Some(&att_obj))).unwrap();
    assert_eq!(sha(&canonical), r.intent_digest, "f014:valid canonical v=1");
    acc.pass("f014", "valid");
    for v in [
        "missing",
        "null",
        "wrong_type",
        "below_min",
        "min",
        "min_plus_one",
        "interior",
        "max_minus_one",
        "max",
        "overflow",
        "fraction",
        "negative",
    ] {
        acc.constraint(
            "f014",
            v,
            "positional v=1 fixed in canonical_append/canonical_batch/Withdrawal::digest",
        );
    }

    // f015–f018 Binding fields (domain_id, restore_epoch, takeover_id, principal)
    let base_b = serde_json::to_value(&pb).unwrap();
    // f015 domain_id (7)
    acc.pass("f015", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
    ] {
        let mut obj = base_b.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("domain_id");
            }
            Some(v) => {
                obj.insert("domain_id".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Binding>(Value::Object(obj)).is_err(),
            "f015:{variant}"
        );
        acc.pass("f015", variant);
    }
    for (variant, dom) in [
        ("wrong_id_type", "not-a-uuid".to_owned()),
        ("foreign_binding", ob.domain_id.clone()),
        ("forged_binding", flip_last(&pb.domain_id)),
    ] {
        let mut bad = pb.clone();
        bad.domain_id = dom;
        assert_eq!(
            p.append_bound(&bad, "cmd_f15", "x", None).err(),
            Some(Error::Denied),
            "f015:{variant}"
        );
        assert_eq!(store.status().unwrap(), s1);
        if variant == "wrong_id_type" {
            for cross_id in [&r.source_id.0, &pb.takeover_id] {
                let mut bad_c = pb.clone();
                bad_c.domain_id = cross_id.clone();
                assert_eq!(
                    p.append_bound(&bad_c, "cmd_f15_cross", "x", None).err(),
                    Some(Error::Denied),
                    "f015:wrong_id_type cross"
                );
                assert_eq!(store.status().unwrap(), s1);
            }
        }
        acc.pass("f015", variant);
    }

    // f016 restore_epoch (13)
    acc.pass("f016", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("0"))),
        ("below_min", Some(json!(-1))),
        ("fraction", Some(json!(1.5))),
    ] {
        let mut obj = base_b.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("restore_epoch");
            }
            Some(v) => {
                obj.insert("restore_epoch".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Binding>(Value::Object(obj)).is_err(),
            "f016:{variant}"
        );
        acc.pass("f016", variant);
    }
    {
        let mut obj = base_b.as_object().unwrap().clone();
        obj.insert("restore_epoch".into(), json!(RAW_SENTINEL));
        let raw = inject_raw_json_token(&Value::Object(obj), U64_OVERFLOW_DEC);
        assert!(
            serde_json::from_slice::<Binding>(&raw).is_err(),
            "f016:overflow"
        );
        acc.pass("f016", "overflow");
    }
    for (variant, ep) in [
        ("min", 0u64),
        ("min_plus_one", 1u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
        ("incompatible_binding", 9u64),
    ] {
        let mut obj = base_b.as_object().unwrap().clone();
        obj.insert("restore_epoch".into(), json!(ep));
        let dec: Binding = serde_json::from_value(Value::Object(obj)).unwrap();
        if ep == pb.restore_epoch {
            assert_eq!(
                p.append_bound(&dec, "cmd1", "hello", Some(b"att")).unwrap(),
                r
            );
        } else {
            assert_eq!(
                p.append_bound(&dec, "cmd_f16", "x", None).err(),
                Some(Error::Denied),
                "f016:{variant}"
            );
        }
        acc.pass("f016", variant);
    }

    // f017 takeover_id (7)
    acc.pass("f017", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
    ] {
        let mut obj = base_b.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("takeover_id");
            }
            Some(v) => {
                obj.insert("takeover_id".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Binding>(Value::Object(obj)).is_err(),
            "f017:{variant}"
        );
        acc.pass("f017", variant);
    }
    for (variant, tk) in [
        ("wrong_id_type", "bad".to_owned()),
        ("foreign_binding", ob.takeover_id.clone()),
        ("forged_binding", flip_last(&pb.takeover_id)),
    ] {
        let mut bad = pb.clone();
        bad.takeover_id = tk;
        assert_eq!(
            p.append_bound(&bad, "cmd_f17", "x", None).err(),
            Some(Error::Denied),
            "f017:{variant}"
        );
        if variant == "wrong_id_type" {
            for cross_id in [&r.source_id.0, &pb.domain_id] {
                let mut bad_c = pb.clone();
                bad_c.takeover_id = cross_id.clone();
                assert_eq!(
                    p.append_bound(&bad_c, "cmd_f17_cross", "x", None).err(),
                    Some(Error::Denied),
                    "f017:wrong_id_type cross"
                );
            }
        }
        acc.pass("f017", variant);
    }

    // f018 principal (8)
    acc.pass("f018", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
    ] {
        let mut obj = base_b.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("principal");
            }
            Some(v) => {
                obj.insert("principal".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Binding>(Value::Object(obj)).is_err(),
            "f018:{variant}"
        );
        acc.pass("f018", variant);
    }
    for (variant, pr) in [
        ("wrong_id_type", "not-uuid".to_owned()),
        ("foreign_binding", ob.principal.clone()),
        ("forged_binding", flip_last(&pb.principal)),
    ] {
        let mut bad = pb.clone();
        bad.principal = pr;
        assert_eq!(
            p.append_bound(&bad, "cmd_f18", "x", None).err(),
            Some(Error::Denied),
            "f018:{variant}"
        );
        if variant == "wrong_id_type" {
            for cross_id in [&r.source_id.0, &pb.domain_id] {
                let mut bad_c = pb.clone();
                bad_c.principal = cross_id.clone();
                assert_eq!(
                    p.append_bound(&bad_c, "cmd_f18_cross", "x", None).err(),
                    Some(Error::Denied),
                    "f018:wrong_id_type cross"
                );
            }
        }
        acc.pass("f018", variant);
    }
    // self_asserted_right: q cannot borrow p's Binding or assert own Binding to append.
    assert_eq!(
        q.append_bound(&pb, "cmd_q1", "x", None).err(),
        Some(Error::Denied)
    );
    assert_eq!(
        q.append_bound(&qb, "cmd_q2", "x", None).err(),
        Some(Error::Denied)
    );
    assert_eq!(store.status().unwrap(), s1);
    acc.pass("f018", "self_asserted_right");

    // f019 command_id (6)
    assert_eq!(p.append("", "hello", None).err(), Some(Error::Invalid));
    assert_eq!(p.append("cmd1", "hello", Some(b"att")).unwrap(), r);
    assert_eq!(p.append("cmd1", "other", None).err(), Some(Error::Conflict));
    acc.pass("f019", "valid");
    acc.pass("f019", "missing");
    // Same command_id in foreign domain does not collide or elevate.
    let ro = other_fx
        .p(&other_store)
        .append("cmd1", "other-dom", None)
        .unwrap();
    assert_ne!(ro.domain_id, r.domain_id);
    acc.pass("f019", "foreign_binding");
    acc.constraint("f019", "null", "Rust key:&str non-nullable");
    acc.constraint("f019", "wrong_type", "Rust key:&str typed");
    // wrong_id_type (amended contract A): same-byte SourceId/domain_id text is a valid
    // fresh opaque command key. First use commits once, replay is idempotent, changed
    // payload / tampered receipt / foreign authority cannot reuse the protected receipt.
    let pre_f19 = store.status().unwrap();
    let r_hetero_src = p
        .append(&r.source_id.0, "hetero-key-src", None)
        .expect("f019:wrong_id_type SourceId text is a valid fresh opaque command key");
    assert_eq!(store.status().unwrap().tx_head, pre_f19.tx_head + 1);
    let r_hetero_dom = p
        .append(&pb.domain_id, "hetero-key-dom", None)
        .expect("f019:wrong_id_type domain_id text is a valid fresh opaque command key");
    let s_f19 = store.status().unwrap();
    assert_eq!(s_f19.tx_head, pre_f19.tx_head + 2);
    assert_eq!(r_hetero_src.command_id, r.source_id.0);
    assert_eq!(r_hetero_dom.command_id, pb.domain_id);
    assert_ne!(
        r_hetero_src.source_id, r.source_id,
        "f019:wrong_id_type no alias"
    );
    assert_ne!(r_hetero_src.source_id, r_hetero_dom.source_id);
    for (k, txt, rc) in [
        (&r.source_id.0, "hetero-key-src", &r_hetero_src),
        (&pb.domain_id, "hetero-key-dom", &r_hetero_dom),
    ] {
        assert_eq!(
            p.append(k, txt, None).unwrap(),
            *rc,
            "f019:wrong_id_type replay"
        );
        assert_eq!(
            p.append(k, "changed-intent", None).err(),
            Some(Error::Conflict)
        );
        assert_eq!(p.append(k, txt, Some(b"att")).err(), Some(Error::Conflict));
        assert_eq!(p.verify_receipt(k, rc), Ok(()));
        let mut t = rc.clone();
        t.command_id = "cmd1".into();
        assert_eq!(p.verify_receipt(k, &t).err(), Some(Error::Conflict));
        assert_eq!(
            other_fx.p(&other_store).receipt(k).unwrap(),
            None,
            "f019:wrong_id_type authority mismatch"
        );
        assert_eq!(
            store.status().unwrap(),
            s_f19,
            "f019:wrong_id_type no side effect"
        );
    }
    assert_eq!(
        p.verify_receipt(&r.source_id.0, &r).err(),
        Some(Error::Conflict)
    );
    let mut r_bad_key = r.clone();
    r_bad_key.command_id = r.source_id.0.clone();
    assert_eq!(
        p.verify_receipt("cmd1", &r_bad_key).err(),
        Some(Error::Conflict)
    );
    assert_eq!(p.receipt("cmd1").unwrap().as_ref(), Some(&r));
    assert_eq!(
        p.receipt(&r.source_id.0).unwrap().as_ref(),
        Some(&r_hetero_src)
    );
    assert_eq!(
        p.receipt(&pb.domain_id).unwrap().as_ref(),
        Some(&r_hetero_dom)
    );
    // Unrelated progress continues after the probe.
    p.append("cmd_f19_after", "still-ok", None).unwrap();
    assert_eq!(store.status().unwrap().tx_head, s_f19.tx_head + 1);
    acc.pass("f019", "wrong_id_type");

    // f020 op (6): typed method dispatch
    // Cross-route with same key conflicts (append vs append_events).
    assert_eq!(
        store
            .append_events(&fx.creds.p, "cmd1", &[Entry::main("hello")])
            .err(),
        Some(Error::Conflict)
    );
    acc.pass("f020", "valid");
    for v in [
        "missing",
        "null",
        "wrong_type",
        "malformed_utf8",
        "unsupported_op",
    ] {
        acc.constraint(
            "f020",
            v,
            "op selected by Rust method (append/append_events/withdraw), no wire op string",
        );
    }

    // f021 target (10) & f022 expected_rev (16)
    let r_t = p.append("cmd_target", "to-withdraw", None).unwrap();
    let w_tok = g.issue_withdrawer().unwrap();
    g.set_withdraw(&w_tok, &r_t.source_id, true).unwrap();
    let w = store.authenticate(&w_tok).unwrap();
    // f021: append has no target (off_missing); withdraw requires &SourceId (on_valid).
    acc.pass("f021", "off_missing");
    assert_eq!(
        w.withdraw("w_bad_id", &SourceId("not-uuid".into()), 1, "r")
            .err(),
        Some(Error::Denied)
    );
    assert_eq!(
        w.withdraw("w_bad_dom", &SourceId(s1.domain_id.clone()), 1, "r")
            .err(),
        Some(Error::Denied)
    );
    assert_eq!(
        w.withdraw("w_bad_pr", &SourceId(pb.principal.clone()), 1, "r")
            .err(),
        Some(Error::Denied)
    );
    acc.pass("f021", "wrong_ref_type");
    assert_eq!(
        w.withdraw("w_foreign", &ro.source_id, 1, "r").err(),
        Some(Error::Denied)
    );
    acc.pass("f021", "cross_domain");
    assert_eq!(
        w.withdraw("w_missing", &SourceId(flip_last(&r_t.source_id.0)), 1, "r")
            .err(),
        Some(Error::Denied)
    );
    acc.pass("f021", "missing_ref");
    // f022: expected_rev=0 rejected Invalid; stale rev=2/42/u64::MAX-1/u64::MAX rejected Conflict; rev=1 succeeds; second withdraw Withdrawn.
    acc.pass("f022", "off_missing");
    assert_eq!(
        w.withdraw("w_zero", &r_t.source_id, 0, "r").err(),
        Some(Error::Invalid)
    );
    acc.pass("f022", "below_min");
    let pre_f22 = store.status().unwrap();
    for (variant, key, rev) in [
        ("min_plus_one", "w_rev_2", 2u64),
        ("interior", "w_rev_42", 42u64),
        ("max_minus_one", "w_rev_max_m1", u64::MAX - 1),
        ("max", "w_rev_max", u64::MAX),
    ] {
        assert_eq!(
            w.withdraw(key, &r_t.source_id, rev, "stale").err(),
            Some(Error::Conflict),
            "f022:{variant} expected_rev={rev}"
        );
        assert_eq!(
            store.status().unwrap(),
            pre_f22,
            "f022:{variant} status unchanged"
        );
        assert_eq!(
            w.withdraw_receipt(key).unwrap(),
            None,
            "f022:{variant} no receipt"
        );
        acc.pass("f022", variant);
    }
    assert_eq!(
        w.withdraw("w_stale", &r_t.source_id, 2, "r").err(),
        Some(Error::Conflict)
    );
    acc.pass("f022", "incompatible_binding");
    let rw = w.withdraw("w_ok", &r_t.source_id, 1, "done").unwrap();
    assert_eq!(rw.source_id, r_t.source_id);
    acc.pass("f021", "on_valid");
    acc.pass("f022", "on_valid");
    acc.pass("f022", "min");
    // After withdrawal, rev=1 is terminal (Withdrawn).
    assert_eq!(
        w.withdraw("w_again", &r_t.source_id, 1, "again").err(),
        Some(Error::Withdrawn)
    );
    acc.pass("f021", "wrong_version_for_fixed_ref");
    for v in ["on_missing", "off_present", "null", "wrong_type"] {
        acc.constraint(
            "f021",
            v,
            "Rust withdraw(&SourceId) required; append has no target parameter",
        );
    }
    for v in [
        "on_missing",
        "off_present",
        "null",
        "wrong_type",
        "overflow",
        "fraction",
        "negative",
    ] {
        acc.constraint(
            "f022",
            v,
            "Rust withdraw(expected_rev:u64) typed API (persisted revision range is i64; no raw JSON wire decode); first update rev=1 terminal on withdraw",
        );
    }

    // f023 args (6)
    assert_eq!(
        p.read(&r.source_id, 0, 16).unwrap().bytes,
        b"hello",
        "f023:valid control read"
    );
    acc.pass("f023", "valid");
    let before_empty = store.status().unwrap();
    assert_eq!(
        p.append("cmd_empty_text", "", None).err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        store.status().unwrap(),
        before_empty,
        "f023 empty text leaves status unchanged"
    );
    assert_eq!(
        p.read(&r.source_id, 0, 16).unwrap().bytes,
        b"hello",
        "f023 control intact"
    );
    acc.constraint(
        "f023",
        "missing",
        "Rust Handle::append(&self, key: &str, text: &str, attachment: Option<&[u8]>) requires text parameter; empty string != missing field",
    );
    acc.constraint("f023", "null", "Rust text:&str non-nullable");
    acc.constraint(
        "f023",
        "wrong_type",
        "Rust text:&str, attachment:Option<&[u8]>",
    );
    // missing_object / corrupt_object on args verified via CAS damage + formal backup + Handle::repair.
    {
        let (fx_c, st_c) = Fx::new();
        let rc = fx_c.p(&st_c).append("kc", "payload-c", None).unwrap();
        let r_ok = fx_c.p(&st_c).append("k_ok", "payload-ok", None).unwrap();
        let digest_c = sha(b"payload-c");
        let bk_repo = fx_c.ws.path().join("f023-bk");
        st_c.backup(&bk_repo).unwrap();
        drop(st_c);
        let obj_path = fx_c.path("objects").join(&digest_c);

        // CorruptObject -> undamaged read + unrelated write progress + old receipt intact -> formal repair -> non-empty read + cold reopen.
        rewrite(&obj_path, b"corrupted");
        let st2 = fx_c.open();
        let p2 = fx_c.p(&st2);
        assert_eq!(
            p2.read(&rc.source_id, 0, 16).err(),
            Some(Error::CorruptObject)
        );
        assert_eq!(
            p2.read(&r_ok.source_id, 0, 16).unwrap().bytes,
            b"payload-ok"
        );
        let prog1 = p2.append("k_prog_1", "progress-1", None).unwrap();
        assert_eq!(
            p2.read(&prog1.source_id, 0, 16).unwrap().bytes,
            b"progress-1"
        );
        assert_eq!(p2.receipt("kc").unwrap().as_ref(), Some(&rc));
        let bk = Backup::open(&bk_repo).unwrap();
        p2.repair(&bk, &rc.source_id, false).unwrap();
        assert_eq!(p2.read(&rc.source_id, 0, 16).unwrap().bytes, b"payload-c");
        drop(st2);
        assert_eq!(
            fx_c.p(&fx_c.open())
                .read(&rc.source_id, 0, 16)
                .unwrap()
                .bytes,
            b"payload-c"
        );
        acc.pass("f023", "corrupt_object");

        // MissingObject -> undamaged read + unrelated write progress + old receipt intact -> formal repair -> non-empty read + cold reopen.
        fs::remove_file(&obj_path).unwrap();
        let st3 = fx_c.open();
        let p3 = fx_c.p(&st3);
        assert_eq!(
            p3.read(&rc.source_id, 0, 16).err(),
            Some(Error::MissingObject)
        );
        assert_eq!(
            p3.read(&r_ok.source_id, 0, 16).unwrap().bytes,
            b"payload-ok"
        );
        let prog2 = p3.append("k_prog_2", "progress-2", None).unwrap();
        assert_eq!(
            p3.read(&prog2.source_id, 0, 16).unwrap().bytes,
            b"progress-2"
        );
        assert_eq!(p3.receipt("kc").unwrap().as_ref(), Some(&rc));
        let bk2 = Backup::open(&bk_repo).unwrap();
        p3.repair(&bk2, &rc.source_id, false).unwrap();
        assert_eq!(p3.read(&rc.source_id, 0, 16).unwrap().bytes, b"payload-c");
        drop(st3);
        assert_eq!(
            fx_c.p(&fx_c.open())
                .read(&rc.source_id, 0, 16)
                .unwrap()
                .bytes,
            b"payload-c"
        );
        acc.pass("f023", "missing_object");
    }

    acc.finish("f014_f023_command", 14, 23, 92);
}

// ------------------------------------------------ f024–f030 Receipt (54 rows)

#[test]
fn t01_05_commit_unknown_f024_f030_receipt_c_normal_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let p = fx.p(&store);
    let g = fx.g(&store);
    let r = store
        .append_events(&fx.creds.p, "rc1", &[Entry::main("m1"), Entry::main("m2")])
        .unwrap();
    let other_r = other_fx
        .p(&other_store)
        .append("rc1", "other", None)
        .unwrap();
    let base = serde_json::to_value(&r).unwrap();

    // Control verification
    p.verify_receipt("rc1", &r).unwrap();

    // f024 Receipt.command (8)
    acc.pass("f024", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
    ] {
        let mut obj = base.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("command_id");
            }
            Some(v) => {
                obj.insert("command_id".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Receipt>(Value::Object(obj)).is_err(),
            "f024:{variant}"
        );
        acc.pass("f024", variant);
    }
    let mut r_wrong_cmd = r.clone();
    r_wrong_cmd.command_id = "other_key".into();
    assert_eq!(
        p.verify_receipt("rc1", &r_wrong_cmd).err(),
        Some(Error::Conflict)
    );
    acc.pass("f024", "wrong_ref_type");
    assert_eq!(
        p.verify_receipt("rc1", &other_r).err(),
        Some(Error::Conflict)
    );
    acc.pass("f024", "cross_domain");
    assert_eq!(
        p.verify_receipt("absent_key", &r).err(),
        Some(Error::Conflict)
    );
    acc.pass("f024", "missing_ref");
    let mut r_ep = r.clone();
    r_ep.restore_epoch += 1;
    assert_eq!(p.verify_receipt("rc1", &r_ep).err(), Some(Error::Conflict));
    acc.pass("f024", "wrong_version_for_fixed_ref");

    // f025 Receipt.intent_digest (6)
    acc.pass("f025", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
    ] {
        let mut obj = base.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("intent_digest");
            }
            Some(v) => {
                obj.insert("intent_digest".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Receipt>(Value::Object(obj)).is_err(),
            "f025:{variant}"
        );
        acc.pass("f025", variant);
    }
    let mut r_short = r.clone();
    r_short.intent_digest = "abcd".into();
    assert_eq!(
        p.verify_receipt("rc1", &r_short).err(),
        Some(Error::Conflict)
    );
    acc.pass("f025", "wrong_length");
    let mut r_bad_d = r.clone();
    r_bad_d.intent_digest = flip_last(&r.intent_digest);
    assert_eq!(
        p.verify_receipt("rc1", &r_bad_d).err(),
        Some(Error::Conflict)
    );
    acc.pass("f025", "wrong_digest");

    // f026 Receipt.tx_seq (12)
    acc.pass("f026", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("1"))),
        ("below_min", Some(json!(-1))),
        ("fraction", Some(json!(1.5))),
    ] {
        let mut obj = base.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("tx_seq");
            }
            Some(v) => {
                obj.insert("tx_seq".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Receipt>(Value::Object(obj)).is_err(),
            "f026:{variant}"
        );
        acc.pass("f026", variant);
    }
    {
        let mut obj = base.as_object().unwrap().clone();
        obj.insert("tx_seq".into(), json!(RAW_SENTINEL));
        let raw = inject_raw_json_token(&Value::Object(obj), U64_OVERFLOW_DEC);
        assert!(
            serde_json::from_slice::<Receipt>(&raw).is_err(),
            "f026:overflow"
        );
        acc.pass("f026", "overflow");
    }
    for (variant, n) in [
        ("min", 0u64),
        ("min_plus_one", 1u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
    ] {
        let mut obj = base.as_object().unwrap().clone();
        obj.insert("tx_seq".into(), json!(n));
        let dec: Receipt = serde_json::from_value(Value::Object(obj)).unwrap();
        if n == r.tx_seq {
            p.verify_receipt("rc1", &dec).unwrap();
        } else {
            assert_eq!(
                p.verify_receipt("rc1", &dec).err(),
                Some(Error::Conflict),
                "f026:{variant}"
            );
        }
        acc.pass("f026", variant);
    }

    // f027 Receipt.outcome (5)
    assert_eq!(r.outcome, ReceiptOutcome::Committed);
    acc.pass("f027", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
        ("unknown_enum", Some(json!("Unknown"))),
    ] {
        let mut obj = base.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("outcome");
            }
            Some(v) => {
                obj.insert("outcome".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Receipt>(Value::Object(obj)).is_err(),
            "f027:{variant}"
        );
        acc.pass("f027", variant);
    }

    // f028 Receipt.subjects (8)
    assert_eq!(r.subjects.len(), 2);
    assert_eq!(r.subjects[0], r.source_id);
    acc.pass("f028", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("s"))),
        ("bad_element", Some(json!([123]))),
    ] {
        let mut obj = base.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("subjects");
            }
            Some(v) => {
                obj.insert("subjects".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Receipt>(Value::Object(obj)).is_err(),
            "f028:{variant}"
        );
        acc.pass("f028", variant);
    }
    let mut r_empty = r.clone();
    r_empty.subjects.clear();
    assert_eq!(
        p.verify_receipt("rc1", &r_empty).err(),
        Some(Error::Conflict)
    );
    acc.pass("f028", "empty");
    let mut r_cross = r.clone();
    r_cross.subjects[1] = other_r.source_id.clone();
    assert_eq!(
        p.verify_receipt("rc1", &r_cross).err(),
        Some(Error::Conflict)
    );
    acc.pass("f028", "cross_domain_member");
    let mut r_dang = r.clone();
    r_dang.subjects[1] = SourceId(flip_last(&r.subjects[1].0));
    assert_eq!(
        p.verify_receipt("rc1", &r_dang).err(),
        Some(Error::Conflict)
    );
    acc.pass("f028", "dangling_member");
    // Revoking one batch member denies verify_receipt; restoring re-enables it.
    g.set_read(&r.subjects[1], false).unwrap();
    assert_eq!(p.verify_receipt("rc1", &r).err(), Some(Error::Denied));
    g.set_read(&r.subjects[1], true).unwrap();
    p.verify_receipt("rc1", &r).unwrap();

    // f029 Receipt.result (6): unavailable in WP04 (no separate result object).
    // Receipt has deny_unknown_fields: omitting "result" passes serde + verify_receipt,
    // while injecting "result" (object, null, or 123) fails serde.
    let dec_base: Receipt = serde_json::from_value(base.clone()).unwrap();
    p.verify_receipt("rc1", &dec_base).unwrap();
    for bad_res in [json!({"digest": sha(b"m1")}), Value::Null, json!(123)] {
        let mut with_res = base.as_object().unwrap().clone();
        with_res.insert("result".into(), bad_res);
        assert!(serde_json::from_value::<Receipt>(Value::Object(with_res)).is_err());
    }
    for v in [
        "valid",
        "missing",
        "null",
        "wrong_type",
        "missing_object",
        "corrupt_object",
    ] {
        acc.gap(
            "f029",
            v,
            "no separate result object in WP04 synchronous Receipt (deny_unknown_fields)",
        );
    }

    // f030 Receipt.followups (9): always [SourceId; 0].
    assert!(r.followups.is_empty());
    acc.pass("f030", "valid");
    acc.pass("f030", "empty");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("none"))),
        ("bad_element", Some(json!([123]))),
        ("cross_domain_member", Some(json!([other_r.source_id]))),
        ("dangling_member", Some(json!([flip_last(&r.source_id.0)]))),
    ] {
        let mut obj = base.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("followups");
            }
            Some(v) => {
                obj.insert("followups".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Receipt>(Value::Object(obj)).is_err(),
            "f030:{variant}"
        );
        acc.pass("f030", variant);
    }
    acc.gap(
        "f030",
        "async_no_locator",
        "no async command acceptance in WP04",
    );

    acc.finish("f024_f030_receipt", 24, 30, 54);
}

// ------------------------------------------------ f031–f035 ObjectRef (43 rows)

#[test]
fn t01_06_object_fault_f031_f035_read_object_ref_c_normal_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let p = fx.p(&store);
    let q = fx.q(&store);
    let r1 = p.append("o1", "hello-utf8", Some(b"binary-data")).unwrap();
    let r2 = p.append("o2", "hello-utf8", Some(b"")).unwrap(); // empty attachment valid
    let repo = fx.ws.path().join("repo");
    let bk = store.backup(&repo).unwrap();
    assert_eq!(
        p.read_backup(&bk, &r1.source_id, false).unwrap(),
        b"hello-utf8"
    );
    assert_eq!(
        p.read_backup(&bk, &r1.source_id, true).unwrap(),
        b"binary-data"
    );
    assert_eq!(p.read_backup(&bk, &r2.source_id, true).unwrap(), b"");
    // Digest alone grants no read permission.
    assert_eq!(
        q.read_backup(&bk, &r1.source_id, false).err(),
        Some(Error::Denied)
    );
    assert!(Backup::open(&repo).is_ok());

    let text_idx = bk
        .manifest()
        .objects
        .iter()
        .position(|o| o.source_id == r1.source_id && o.role == "text")
        .unwrap();
    let base_obj = serde_json::to_value(&bk.manifest().objects[text_idx]).unwrap();

    // f031 digest (6)
    acc.pass("f031", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
        ("wrong_length", Some(json!("abcd"))),
        ("wrong_digest", Some(json!(flip_last(&sha(b"hello-utf8"))))),
    ] {
        let res =
            mutate_backup_manifest(fx.ws.path(), &repo, &format!("f031-{variant}"), |m, _| {
                let arr = m["objects"].as_array_mut().unwrap();
                let o = arr[text_idx].as_object_mut().unwrap();
                match val {
                    None => {
                        o.remove("digest");
                    }
                    Some(v) => {
                        o.insert("digest".into(), v);
                    }
                }
            });
        assert!(res.is_err(), "f031:{variant}");
        acc.pass("f031", variant);
    }

    // f032 length (13)
    acc.pass("f032", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("10"))),
        ("below_min", Some(json!(-1))),
        ("fraction", Some(json!(10.5))),
        ("length_mismatch", Some(json!(999))),
    ] {
        let res =
            mutate_backup_manifest(fx.ws.path(), &repo, &format!("f032-{variant}"), |m, _| {
                let arr = m["objects"].as_array_mut().unwrap();
                let o = arr[text_idx].as_object_mut().unwrap();
                match val {
                    None => {
                        o.remove("length");
                    }
                    Some(v) => {
                        o.insert("length".into(), v);
                    }
                }
            });
        assert!(res.is_err(), "f032:{variant}");
        acc.pass("f032", variant);
    }
    {
        let res = mutate_backup_manifest_raw(
            fx.ws.path(),
            &repo,
            "f032-overflow",
            U64_OVERFLOW_DEC,
            |m, _| {
                let arr = m["objects"].as_array_mut().unwrap();
                let o = arr[text_idx].as_object_mut().unwrap();
                o.insert("length".into(), json!(RAW_SENTINEL));
            },
        );
        assert!(res.is_err(), "f032:overflow");
        acc.pass("f032", "overflow");
    }
    for (variant, n) in [
        ("min", 0u64),
        ("min_plus_one", 1u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
    ] {
        // Serde accepts u64 shape; Backup::open rejects mismatch vs DB/bytes (empty attachment min=0 already proven above).
        let mut obj = base_obj.as_object().unwrap().clone();
        obj.insert("length".into(), json!(n));
        let dec: BackupObject = serde_json::from_value(Value::Object(obj)).unwrap();
        assert_eq!(dec.length, n);
        let res =
            mutate_backup_manifest(fx.ws.path(), &repo, &format!("f032-{variant}"), |m, _| {
                m["objects"].as_array_mut().unwrap()[text_idx]
                    .as_object_mut()
                    .unwrap()
                    .insert("length".into(), json!(n));
            });
        assert!(res.is_err(), "f032:{variant} backup mismatch");
        acc.pass("f032", variant);
    }

    // f033 format (5)
    acc.pass("f033", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
        ("malformed_utf8", Some(json!("binary"))), // wrong format for text role
    ] {
        let res =
            mutate_backup_manifest(fx.ws.path(), &repo, &format!("f033-{variant}"), |m, _| {
                let o = m["objects"].as_array_mut().unwrap()[text_idx]
                    .as_object_mut()
                    .unwrap();
                match val {
                    None => {
                        o.remove("format");
                    }
                    Some(v) => {
                        o.insert("format".into(), v);
                    }
                }
            });
        assert!(res.is_err(), "f033:{variant}");
        acc.pass("f033", variant);
    }

    // f034 version (14)
    acc.pass("f034", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("1"))),
        ("below_min", Some(json!(0))),
        ("overflow", Some(json!(u64::from(u32::MAX) + 1))),
        ("fraction", Some(json!(1.5))),
        ("negative", Some(json!(-1))),
        ("incompatible_binding", Some(json!(2))),
    ] {
        let res =
            mutate_backup_manifest(fx.ws.path(), &repo, &format!("f034-{variant}"), |m, _| {
                let o = m["objects"].as_array_mut().unwrap()[text_idx]
                    .as_object_mut()
                    .unwrap();
                match val {
                    None => {
                        o.remove("version");
                    }
                    Some(v) => {
                        o.insert("version".into(), v);
                    }
                }
            });
        assert!(res.is_err(), "f034:{variant}");
        acc.pass("f034", variant);
    }
    for (variant, v) in [
        ("min", 1u32),
        ("min_plus_one", 2u32),
        ("interior", 42u32),
        ("max_minus_one", u32::MAX - 1),
        ("max", u32::MAX),
    ] {
        let mut obj = base_obj.as_object().unwrap().clone();
        obj.insert("version".into(), json!(v));
        let dec: BackupObject = serde_json::from_value(Value::Object(obj)).unwrap();
        assert_eq!(dec.version, v);
        let res =
            mutate_backup_manifest(fx.ws.path(), &repo, &format!("f034-{variant}"), |m, _| {
                m["objects"].as_array_mut().unwrap()[text_idx]
                    .as_object_mut()
                    .unwrap()
                    .insert("version".into(), json!(v));
            });
        assert_eq!(res.is_ok(), v == 1, "f034:{variant}");
        acc.pass("f034", variant);
    }

    // f035 role (5)
    acc.pass("f035", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
        ("unknown_enum", Some(json!("metadata"))),
    ] {
        let res =
            mutate_backup_manifest(fx.ws.path(), &repo, &format!("f035-{variant}"), |m, _| {
                let o = m["objects"].as_array_mut().unwrap()[text_idx]
                    .as_object_mut()
                    .unwrap();
                match val {
                    None => {
                        o.remove("role");
                    }
                    Some(v) => {
                        o.insert("role".into(), v);
                    }
                }
            });
        assert!(res.is_err(), "f035:{variant}");
        acc.pass("f035", variant);
    }

    acc.finish("f031_f035_object_ref", 31, 35, 43);
}

// ------------------------------------------------ f036–f047 Backup (107 rows)

#[test]
fn t01_07_concurrent_manifest_f036_f047_backup_c_normal_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let other_status = other_store.status().unwrap();
    let p = fx.p(&store);
    let r1 = p.append("b1", "same-text", Some(b"att1")).unwrap();
    let _r2 = p.append("b2", "same-text", None).unwrap(); // multi-reference same-bytes control
    let repo = fx.ws.path().join("repo");
    let bk = store.backup(&repo).unwrap();
    let m0 = bk.manifest().clone();
    let base_m = serde_json::to_value(&m0).unwrap();

    // Empty authorized domain control
    let (empty_fx, empty_store) = Fx::new();
    let empty_repo = empty_fx.ws.path().join("empty-repo");
    let empty_bk = empty_store.backup(&empty_repo).unwrap();
    assert!(empty_bk.manifest().objects.is_empty() && empty_bk.manifest().complete);
    assert!(Backup::open(&empty_repo).is_ok());

    // Offline DB never opens as Store.
    let snap_name = fs::read_to_string(repo.join("current")).unwrap();
    assert_eq!(
        Store::open(&repo.join(snap_name.trim())).err(),
        Some(Error::Domain)
    );

    // f036 snapshot_id (6)
    acc.pass("f036", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
        ("wrong_id_type", Some(json!("not-uuid"))),
        ("foreign_binding", Some(json!(flip_last(&m0.snapshot_id)))),
    ] {
        let res = mutate_backup_manifest(
            fx.ws.path(),
            &repo,
            &format!("f036-{variant}"),
            |m, _| match val {
                None => {
                    m.remove("snapshot_id");
                }
                Some(v) => {
                    m.insert("snapshot_id".into(), v);
                }
            },
        );
        assert_eq!(res.err(), Some(Error::Domain), "f036:{variant}");
        if variant == "wrong_id_type" {
            for (tag, cross_id) in [("src", &r1.source_id.0), ("dom", &m0.domain_id)] {
                let res_c = mutate_backup_manifest(
                    fx.ws.path(),
                    &repo,
                    &format!("f036-wrong-id-{tag}"),
                    |m, _| {
                        m.insert("snapshot_id".into(), json!(cross_id));
                    },
                );
                assert_eq!(
                    res_c.err(),
                    Some(Error::Domain),
                    "f036:wrong_id_type cross {tag}"
                );
            }
        }
        acc.pass("f036", variant);
    }

    // f037 domain_id (7) & f039 takeover_id (7)
    for (row, field, foreign, forged) in [
        (
            "f037",
            "domain_id",
            other_status.domain_id.as_str(),
            flip_last(&m0.domain_id),
        ),
        (
            "f039",
            "takeover_id",
            other_status.takeover_id.as_str(),
            flip_last(&m0.takeover_id),
        ),
    ] {
        acc.pass(row, "valid");
        for (variant, val) in [
            ("missing", None),
            ("null", Some(Value::Null)),
            ("wrong_type", Some(json!(1))),
            ("wrong_id_type", Some(json!("bad"))),
            ("foreign_binding", Some(json!(foreign))),
            ("forged_binding", Some(json!(forged))),
        ] {
            let res =
                mutate_backup_manifest(fx.ws.path(), &repo, &format!("{row}-{variant}"), |m, _| {
                    match val {
                        None => {
                            m.remove(field);
                        }
                        Some(v) => {
                            m.insert(field.into(), v);
                        }
                    }
                });
            assert_eq!(res.err(), Some(Error::Domain), "{row}:{variant}");
            if variant == "wrong_id_type" {
                for (tag, cross_id) in [("src", &r1.source_id.0), ("snap", &m0.snapshot_id)] {
                    let res_c = mutate_backup_manifest(
                        fx.ws.path(),
                        &repo,
                        &format!("{row}-wrong-id-{tag}"),
                        |m, _| {
                            m.insert(field.into(), json!(cross_id));
                        },
                    );
                    assert_eq!(
                        res_c.err(),
                        Some(Error::Domain),
                        "{row}:wrong_id_type cross {tag}"
                    );
                }
            }
            acc.pass(row, variant);
        }
    }

    // f038 restore_epoch (13)
    acc.pass("f038", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("0"))),
        ("below_min", Some(json!(-1))),
        ("fraction", Some(json!(1.5))),
    ] {
        let res = mutate_backup_manifest(
            fx.ws.path(),
            &repo,
            &format!("f038-{variant}"),
            |m, _| match val {
                None => {
                    m.remove("restore_epoch");
                }
                Some(v) => {
                    m.insert("restore_epoch".into(), v);
                }
            },
        );
        assert_eq!(res.err(), Some(Error::Domain), "f038:{variant}");
        acc.pass("f038", variant);
    }
    {
        let res = mutate_backup_manifest_raw(
            fx.ws.path(),
            &repo,
            "f038-overflow",
            U64_OVERFLOW_DEC,
            |m, _| {
                m.insert("restore_epoch".into(), json!(RAW_SENTINEL));
            },
        );
        assert_eq!(res.err(), Some(Error::Domain), "f038:overflow");
        acc.pass("f038", "overflow");
    }
    for (variant, n) in [
        ("min", 0u64),
        ("min_plus_one", 1u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
        ("incompatible_binding", 3u64),
    ] {
        let mut obj = base_m.as_object().unwrap().clone();
        obj.insert("restore_epoch".into(), json!(n));
        let dec: Manifest = serde_json::from_value(Value::Object(obj)).unwrap();
        assert_eq!(dec.restore_epoch, n);
        let res =
            mutate_backup_manifest(fx.ws.path(), &repo, &format!("f038-{variant}"), |m, _| {
                m.insert("restore_epoch".into(), json!(n));
            });
        assert_eq!(res.is_ok(), n == 0, "f038:{variant}");
        acc.pass("f038", variant);
    }

    // f040 schema_version (14)
    acc.pass("f040", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("1"))),
        ("below_min", Some(json!(0))),
        ("overflow", Some(json!(u64::from(u32::MAX) + 1))),
        ("fraction", Some(json!(1.5))),
        ("negative", Some(json!(-1))),
        ("incompatible_binding", Some(json!(2))),
    ] {
        let res = mutate_backup_manifest(
            fx.ws.path(),
            &repo,
            &format!("f040-{variant}"),
            |m, _| match val {
                None => {
                    m.remove("schema_version");
                }
                Some(v) => {
                    m.insert("schema_version".into(), v);
                }
            },
        );
        assert_eq!(res.err(), Some(Error::Domain), "f040:{variant}");
        acc.pass("f040", variant);
    }
    for (variant, v) in [
        ("min", 1u32),
        ("min_plus_one", 2u32),
        ("interior", 42u32),
        ("max_minus_one", u32::MAX - 1),
        ("max", u32::MAX),
    ] {
        let mut obj = base_m.as_object().unwrap().clone();
        obj.insert("schema_version".into(), json!(v));
        let dec: Manifest = serde_json::from_value(Value::Object(obj)).unwrap();
        assert_eq!(dec.schema_version, v);
        let res =
            mutate_backup_manifest(fx.ws.path(), &repo, &format!("f040-{variant}"), |m, _| {
                m.insert("schema_version".into(), json!(v));
            });
        assert_eq!(res.is_ok(), v == 1, "f040:{variant}");
        acc.pass("f040", variant);
    }

    // f041 database_digest (6)
    acc.pass("f041", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
        ("wrong_length", Some(json!("abcd"))),
        ("wrong_digest", Some(json!(flip_last(&m0.database_digest)))),
    ] {
        let res = mutate_backup_manifest(
            fx.ws.path(),
            &repo,
            &format!("f041-{variant}"),
            |m, _| match val {
                None => {
                    m.remove("database_digest");
                }
                Some(v) => {
                    m.insert("database_digest".into(), v);
                }
            },
        );
        assert!(res.is_err(), "f041:{variant}");
        acc.pass("f041", variant);
    }

    // f042 tx_head (12) & f043 event_head (12)
    for (row, field, actual) in [
        ("f042", "tx_head", m0.tx_head),
        ("f043", "event_head", m0.event_head),
    ] {
        acc.pass(row, "valid");
        for (variant, val) in [
            ("missing", None),
            ("null", Some(Value::Null)),
            ("wrong_type", Some(json!("2"))),
            ("below_min", Some(json!(-1))),
            ("fraction", Some(json!(2.5))),
        ] {
            let res =
                mutate_backup_manifest(fx.ws.path(), &repo, &format!("{row}-{variant}"), |m, _| {
                    match val {
                        None => {
                            m.remove(field);
                        }
                        Some(v) => {
                            m.insert(field.into(), v);
                        }
                    }
                });
            assert_eq!(res.err(), Some(Error::Domain), "{row}:{variant}");
            acc.pass(row, variant);
        }
        {
            let res = mutate_backup_manifest_raw(
                fx.ws.path(),
                &repo,
                &format!("{row}-overflow"),
                U64_OVERFLOW_DEC,
                |m, _| {
                    m.insert(field.into(), json!(RAW_SENTINEL));
                },
            );
            assert_eq!(res.err(), Some(Error::Domain), "{row}:overflow");
            acc.pass(row, "overflow");
        }
        for (variant, n) in [
            ("min", 0u64),
            ("min_plus_one", 1u64),
            ("interior", 42u64),
            ("max_minus_one", I64_MAX_U64 - 1),
            ("max", I64_MAX_U64),
        ] {
            let mut obj = base_m.as_object().unwrap().clone();
            obj.insert(field.into(), json!(n));
            let dec: Manifest = serde_json::from_value(Value::Object(obj)).unwrap();
            let got = if field == "tx_head" {
                dec.tx_head
            } else {
                dec.event_head
            };
            assert_eq!(got, n);
            let res =
                mutate_backup_manifest(fx.ws.path(), &repo, &format!("{row}-{variant}"), |m, _| {
                    m.insert(field.into(), json!(n));
                });
            assert_eq!(res.is_ok(), n == actual, "{row}:{variant}");
            acc.pass(row, variant);
        }
    }

    // f044 settings (8)
    acc.pass("f044", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
        ("wrong_ref_type", Some(json!("WAL"))),
        ("cross_domain", Some(json!("fixture/WAL/FULL/FK"))),
        ("missing_ref", Some(json!(""))),
        (
            "wrong_version_for_fixed_ref",
            Some(json!("normal/DELETE/FULL/FK")),
        ),
    ] {
        let res = mutate_backup_manifest(
            fx.ws.path(),
            &repo,
            &format!("f044-{variant}"),
            |m, _| match val {
                None => {
                    m.remove("settings");
                }
                Some(v) => {
                    m.insert("settings".into(), v);
                }
            },
        );
        assert_eq!(res.err(), Some(Error::Domain), "f044:{variant}");
        acc.pass("f044", variant);
    }

    // f045 objects (8)
    acc.pass("f045", "valid");
    acc.pass("f045", "empty"); // proven by empty_bk above
    let other_r = other_fx
        .p(&other_store)
        .append("ob", "other", None)
        .unwrap();
    let other_obj = json!({
        "source_id": other_r.source_id, "role": "text", "digest": sha(b"other"),
        "length": 5, "format": "utf8", "version": 1
    });
    let dangling_obj = json!({
        "source_id": flip_last(&r1.source_id.0), "role": "text", "digest": sha(b"same-text"),
        "length": 9, "format": "utf8", "version": 1
    });
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("[]"))),
        ("bad_element", Some(json!([123]))),
        ("cross_domain_member", Some(json!([other_obj]))),
        ("dangling_member", Some(json!([dangling_obj]))),
    ] {
        let res = mutate_backup_manifest(
            fx.ws.path(),
            &repo,
            &format!("f045-{variant}"),
            |m, _| match val {
                None => {
                    m.remove("objects");
                }
                Some(v) => {
                    m.insert("objects".into(), v);
                }
            },
        );
        assert_eq!(res.err(), Some(Error::Domain), "f045:{variant}");
        acc.pass("f045", variant);
    }

    // f046 missing (9) & f047 complete (5)
    acc.pass("f046", "empty");
    acc.pass("f047", "valid");
    // Real partial backup: physically remove attachment object, declare its digest in missing[], complete=false.
    let att_digest = sha(b"att1");
    let partial_bk =
        mutate_backup_manifest(fx.ws.path(), &repo, "f046-partial-valid", |m, snap| {
            fs::remove_file(snap.join("objects").join(&att_digest)).unwrap();
            m.insert("missing".into(), json!([att_digest]));
            m.insert("complete".into(), json!(false));
        })
        .expect("valid partial backup must open");
    assert!(
        !partial_bk.manifest().complete
            && partial_bk.manifest().missing == vec![att_digest.clone()]
    );
    // Present text object still readable; missing attachment returns MissingObject.
    assert_eq!(
        p.read_backup(&partial_bk, &r1.source_id, false).unwrap(),
        b"same-text"
    );
    assert_eq!(
        p.read_backup(&partial_bk, &r1.source_id, true).err(),
        Some(Error::MissingObject)
    );
    acc.pass("f046", "valid");

    // nonempty_complete: missing=[att_digest] with complete=true must be rejected!
    let res_nc =
        mutate_backup_manifest(fx.ws.path(), &repo, "f046-nonempty-complete", |m, snap| {
            fs::remove_file(snap.join("objects").join(&att_digest)).unwrap();
            m.insert("missing".into(), json!([att_digest]));
            m.insert("complete".into(), json!(true));
        });
    assert_eq!(res_nc.err(), Some(Error::Domain), "f046:nonempty_complete");
    acc.pass("f046", "nonempty_complete");

    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("[]"))),
        ("bad_element", Some(json!([123]))),
        ("cross_domain_member", Some(json!([sha(b"other")]))),
        ("dangling_member", Some(json!([flip_last(&att_digest)]))),
    ] {
        let res =
            mutate_backup_manifest(fx.ws.path(), &repo, &format!("f046-{variant}"), |m, _| {
                match val {
                    None => {
                        m.remove("missing");
                    }
                    Some(v) => {
                        m.insert("missing".into(), v);
                    }
                }
                if matches!(variant, "cross_domain_member" | "dangling_member") {
                    m.insert("complete".into(), json!(false));
                }
            });
        assert!(res.is_err(), "f046:{variant}");
        acc.pass("f046", variant);
    }

    // f047 complete: missing, null, wrong_type, opposite_inconsistent (complete=false with missing=[])
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("true"))),
        ("opposite_inconsistent", Some(json!(false))),
    ] {
        let res = mutate_backup_manifest(
            fx.ws.path(),
            &repo,
            &format!("f047-{variant}"),
            |m, _| match val {
                None => {
                    m.remove("complete");
                }
                Some(v) => {
                    m.insert("complete".into(), v);
                }
            },
        );
        assert_eq!(res.err(), Some(Error::Domain), "f047:{variant}");
        acc.pass("f047", variant);
    }

    acc.finish("f036_f047_backup", 36, 47, 107);
}

// ------------------------------------------------ Input & Call storage identities

const ENV_IC_CHILD: &str = "WP04_FA_IC_CHILD";
const ENV_IC_DIR: &str = "WP04_FA_IC_DIR";
const ENV_IC_CUT: &str = "WP04_FA_IC_CUT";
const ENV_IC_ROUTE: &str = "WP04_FA_IC_ROUTE";
const IC_HIT: &str = "WP04-FA-IC-HIT ";

fn ic_lib_name(n: &str) -> String {
    let m = module_path!();
    format!("{}::{n}", m.split_once("::").map_or(m, |p| p.1))
}

fn ic_park(stage: &str, key: &str) -> ! {
    let w = json!({"pid": std::process::id(), "stage": stage, "key": key});
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "\n{IC_HIT}{w}");
    let _ = out.flush();
    let _ = std::io::stdin().read_to_end(&mut Vec::new());
    std::process::exit(86)
}

fn run_ic_child_and_kill(test_fn: &str, dir: &Path, route: &str, cut: &str, expected_key: &str) {
    let name = ic_lib_name(test_fn);
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"])
        .env(ENV_IC_CHILD, &name)
        .env(ENV_IC_DIR, dir)
        .env(ENV_IC_ROUTE, route)
        .env(ENV_IC_CUT, cut)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("spawn ic child");
    let child_pid = child.id();
    let stdin = child.stdin.take();
    let out = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(i) = line.find(IC_HIT) {
                let _ = tx.send(line[i + IC_HIT.len()..].to_owned());
            }
        }
    });
    let line = rx
        .recv_timeout(Duration::from_secs(60))
        .expect("ic cut hit");
    let witness: Value = serde_json::from_str(&line).expect("ic witness");
    assert_eq!(
        witness["pid"].as_u64(),
        Some(u64::from(child_pid)),
        "ic witness pid"
    );
    assert_eq!(
        witness["key"].as_str(),
        Some(expected_key),
        "ic witness key"
    );
    assert_eq!(witness["stage"].as_str(), Some(cut), "ic witness stage");
    child.kill().unwrap();
    let st = child.wait().unwrap();
    drop(stdin);
    assert_eq!(st.signal(), Some(9), "ic child must be SIGKILLed");
}

#[test]
fn input_call_storage_identities_cross_cutting_wp04() {
    let fn_name = "input_call_storage_identities_cross_cutting_wp04";
    if let Ok(target) = std::env::var(ENV_IC_CHILD) {
        assert_eq!(target, ic_lib_name(fn_name));
        let dir = PathBuf::from(std::env::var(ENV_IC_DIR).unwrap());
        let route = std::env::var(ENV_IC_ROUTE).unwrap();
        let cut = std::env::var(ENV_IC_CUT).unwrap();
        let creds: Credentials =
            serde_json::from_slice(&fs::read(creds_path(&dir)).unwrap()).unwrap();
        let store = Store::open(&dir).expect("child open");
        let at = cut.clone();
        probe::on_boundary(move |stage, key| {
            if stage == at {
                ic_park(stage, key);
            }
        });
        if route == "input" {
            let _ = store.record_input(&creds.p, "kill_in", "input-under-kill");
        } else {
            let iref = store
                .authenticate(&creds.p)
                .unwrap()
                .input("base_in")
                .unwrap()
                .unwrap();
            let _ = store.record_call(
                &creds.p,
                "kill_call",
                &iref,
                &Stream::Main,
                b"\x00\xFFcall-kill",
            );
        }
        eprintln!("ic child missed cut {route}:{cut}");
        return;
    }

    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let p = fx.p(&store);
    let g = fx.g(&store);
    let s0 = store.status().unwrap();

    // 1. Route separation, InputId/CallId serde, replay/conflict, independent keys.
    let in_text = "user prompt text";
    let r_in = store.record_input(&fx.creds.p, "in1", in_text).unwrap();
    let s_in = store.status().unwrap();
    assert_eq!(
        (s_in.tx_head, s_in.event_head),
        (s0.tx_head + 1, s0.event_head + 1)
    );
    assert_eq!(
        store.record_input(&fx.creds.p, "in1", in_text).unwrap(),
        r_in
    );
    assert_eq!(store.status().unwrap(), s_in, "replay adds nothing");
    assert_eq!(
        store.record_input(&fx.creds.p, "in1", "changed").err(),
        Some(Error::Conflict)
    );

    let iref = p.input("in1").unwrap().expect("InputRef");
    assert_eq!(p.input_original(&iref).unwrap(), in_text.as_bytes());
    assert_eq!(
        p.call("in1").err(),
        Some(Error::Conflict),
        "p.call(input_key) conflicts"
    );
    assert_eq!(p.input("missing_k").unwrap(), None);
    assert_eq!(p.call("missing_k").unwrap(), None);

    // InputId/CallId serialize under "input"/"call" and deny unknown fields.
    let id_json = serde_json::to_value(&iref.id).unwrap();
    assert_eq!(id_json, json!({"input": r_in.source_id}));
    assert!(serde_json::from_value::<CallId>(id_json).is_err());
    assert!(
        serde_json::from_value::<InputId>(json!({"input": r_in.source_id, "extra": 1})).is_err()
    );

    // Generic append_events with same text must not pass p.input().
    let r_gen = store
        .append_events(&fx.creds.p, "gen_in", &[Entry::main(in_text)])
        .unwrap();
    assert_eq!(p.input("gen_in").err(), Some(Error::Conflict));
    // Same text under independent input key has distinct source_id and InputId.
    let r_in2 = store.record_input(&fx.creds.p, "in2", in_text).unwrap();
    let iref2 = p.input("in2").unwrap().unwrap();
    assert_ne!(iref2.id, iref.id);
    assert_ne!(r_in2.source_id, r_in.source_id);

    // Generic append of "call.request" + attachment must not pass p.call().
    let req_bytes: &[u8] = b"\x00\xFE\xFFsynthetic-request-bytes";
    let _r_gencall = p
        .append("gen_call", "call.request", Some(req_bytes))
        .unwrap();
    assert_eq!(p.call("gen_call").err(), Some(Error::Conflict));

    // 2. Single-claim mutations on InputRef passed to record_call + Task/execution grants.
    let foreign_in_r = other_store
        .record_input(&other_fx.creds.p, "in1", in_text)
        .unwrap();
    let foreign_iref = other_fx.p(&other_store).input("in1").unwrap().unwrap();
    assert_ne!(foreign_in_r.domain_id, r_in.domain_id);

    let s_pre_bad = store.status().unwrap();
    // Mutate one claim at a time on InputRef.
    let mut bad_session = iref.clone();
    bad_session.session = flip_last(&iref.session);
    let mut bad_corr = iref.clone();
    bad_corr.correlation = "wrong-corr".into();
    let mut bad_len = iref.clone();
    bad_len.length += 1;
    let mut bad_dig = iref.clone();
    bad_dig.digest = flip_last(&iref.digest);
    let mut bad_id_swap = iref.clone();
    bad_id_swap.id = iref2.id.clone();
    let mut bad_gen_rcpt = iref.clone();
    bad_gen_rcpt.receipt = r_gen.clone();
    for (label, bad_ref) in [
        ("same_text_other_id", &bad_id_swap),
        ("wrong_kind_receipt", &bad_gen_rcpt),
        ("foreign_domain", &foreign_iref),
        ("bad_session", &bad_session),
        ("bad_correlation", &bad_corr),
        ("bad_length", &bad_len),
        ("bad_digest", &bad_dig),
    ] {
        assert!(
            store
                .record_call(
                    &fx.creds.p,
                    &format!("bad_{label}"),
                    bad_ref,
                    &Stream::Main,
                    req_bytes
                )
                .is_err(),
            "inconsistent InputRef {label} must fail"
        );
    }
    // Empty request and System stream rejected.
    assert_eq!(
        store
            .record_call(&fx.creds.p, "c_empty", &iref, &Stream::Main, b"")
            .err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        store
            .record_call(&fx.creds.p, "c_sys", &iref, &Stream::System, req_bytes)
            .err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        store.status().unwrap(),
        s_pre_bad,
        "no rejected call may install anything"
    );

    // Task stream requires exact (task, execution) grant.
    let task_s = Stream::Task {
        task: "t1".into(),
        execution: Some("e1".into()),
    };
    let task_other_e = Stream::Task {
        task: "t1".into(),
        execution: Some("e2".into()),
    };
    let task_other_t = Stream::Task {
        task: "t2".into(),
        execution: Some("e1".into()),
    };
    assert_eq!(
        store
            .record_call(&fx.creds.p, "c_task", &iref, &task_s, req_bytes)
            .err(),
        Some(Error::Denied)
    );
    g.set_stream(&task_s, true).unwrap();
    assert_eq!(
        store
            .record_call(&fx.creds.p, "c_task_e2", &iref, &task_other_e, req_bytes)
            .err(),
        Some(Error::Denied)
    );
    assert_eq!(
        store
            .record_call(&fx.creds.p, "c_task_t2", &iref, &task_other_t, req_bytes)
            .err(),
        Some(Error::Denied)
    );

    // 3. Valid record_call on Main and granted Task; verify p.list linkage and heads.
    let s_before_call = store.status().unwrap();
    let r_call = store
        .record_call(&fx.creds.p, "call_main", &iref, &Stream::Main, req_bytes)
        .unwrap();
    let s_after_call = store.status().unwrap();
    assert_eq!(
        (s_after_call.tx_head, s_after_call.event_head),
        (s_before_call.tx_head + 1, s_before_call.event_head + 1)
    );
    assert_eq!(
        store
            .record_call(&fx.creds.p, "call_main", &iref, &Stream::Main, req_bytes)
            .unwrap(),
        r_call
    );
    assert_eq!(p.input("call_main").err(), Some(Error::Conflict));

    let cref = p.call("call_main").unwrap().expect("CallRef");
    assert_eq!(p.call_original(&cref).unwrap(), req_bytes);
    assert_eq!(cref.length, req_bytes.len());
    assert_eq!(cref.digest, sha(req_bytes));

    let r_tcall = store
        .record_call(&fx.creds.p, "call_task", &iref, &task_s, req_bytes)
        .unwrap();
    g.set_stream(&task_other_e, true).unwrap();
    assert_eq!(
        store
            .record_call(&fx.creds.p, "call_task", &iref, &task_other_e, req_bytes)
            .err(),
        Some(Error::Conflict),
        "newly granted different pair cannot replay into committed call_key"
    );

    let list_page = p
        .list(
            &Filter {
                source: Some(r_call.source_id.clone()),
                ..Filter::default()
            },
            10,
            None,
        )
        .unwrap();
    assert_eq!(list_page.members.len(), 1);
    let m = &list_page.members[0];
    assert_eq!(m.author, Author::Environment);
    assert_eq!(m.stream, Stream::Main);
    assert_eq!(m.correlation, iref.correlation);
    assert_eq!(m.session, iref.session);
    assert_eq!(m.causes, vec![iref.receipt.event_seq]);
    assert_eq!(
        m.dependencies,
        vec![Span {
            source: iref.receipt.source_id.clone(),
            rev: 1,
            start: 0,
            end: iref.length
        }]
    );

    // 4. Cold reopen, CallRef tamper, revoke/restore, withdraw upstream, q/foreign, CAS tamper + backup repair.
    let bk_repo = fx.ws.path().join("ic-backup");
    let bk = store.backup(&bk_repo).unwrap();
    assert!(
        bk.manifest()
            .objects
            .iter()
            .any(|o| o.source_id == r_call.source_id
                && o.role == "attachment"
                && o.digest == sha(req_bytes))
    );
    drop(bk);
    drop(store);

    let store = fx.open();
    let p = fx.p(&store);
    let g = fx.g(&store);
    let q = fx.q(&store);
    assert_eq!(p.input("in1").unwrap().as_ref(), Some(&iref));
    assert_eq!(p.call("call_main").unwrap().as_ref(), Some(&cref));
    assert_eq!(p.call_original(&cref).unwrap(), req_bytes);
    assert_eq!(q.call_original(&cref).err(), Some(Error::Denied));
    assert_eq!(
        other_fx.p(&other_store).call_original(&cref).err(),
        Some(Error::Conflict)
    );

    // Mutate saved CallRef fields one at a time.
    let mut bad_c_stream = cref.clone();
    bad_c_stream.stream = task_s.clone();
    let mut bad_c_dig = cref.clone();
    bad_c_dig.digest = flip_last(&cref.digest);
    let mut bad_c_in = cref.clone();
    bad_c_in.input = iref2.clone();
    assert_eq!(p.call_original(&bad_c_stream).err(), Some(Error::Conflict));
    assert_eq!(p.call_original(&bad_c_dig).err(), Some(Error::Conflict));
    assert_eq!(p.call_original(&bad_c_in).err(), Some(Error::Conflict));

    // Revoke call source read, input read, or task stream -> denied; restore -> readable.
    g.set_read(&r_call.source_id, false).unwrap();
    assert_eq!(p.call_original(&cref).err(), Some(Error::Denied));
    g.set_read(&r_call.source_id, true).unwrap();
    assert_eq!(p.call_original(&cref).unwrap(), req_bytes);

    g.set_read(&r_in.source_id, false).unwrap();
    assert_eq!(p.call_original(&cref).err(), Some(Error::Denied));
    g.set_read(&r_in.source_id, true).unwrap();
    assert_eq!(p.call_original(&cref).unwrap(), req_bytes);

    let tcref = p.call("call_task").unwrap().unwrap();
    assert_eq!(tcref.receipt, r_tcall);
    g.set_stream(&task_s, false).unwrap();
    assert_eq!(p.call_original(&tcref).err(), Some(Error::Denied));
    g.set_stream(&task_s, true).unwrap();
    assert_eq!(p.call_original(&tcref).unwrap(), req_bytes);

    // Tamper request CAS file -> call_original fails CorruptObject; repair via verified backup restores.
    let cas_req = fx.path("objects").join(sha(req_bytes));
    rewrite(&cas_req, b"tampered-req-bytes");
    assert_eq!(p.call_original(&cref).err(), Some(Error::CorruptObject));
    let opened_bk = Backup::open(&bk_repo).unwrap();
    p.repair(&opened_bk, &r_call.source_id, true).unwrap();
    assert_eq!(p.call_original(&cref).unwrap(), req_bytes);

    // Withdraw upstream input -> retained CallRef cannot bypass historical dependency.
    let w_tok = g.issue_withdrawer().unwrap();
    g.set_withdraw(&w_tok, &r_in.source_id, true).unwrap();
    store
        .authenticate(&w_tok)
        .unwrap()
        .withdraw("w_in1", &r_in.source_id, 1, "retract")
        .unwrap();
    assert!(p.call_original(&cref).is_err());
    drop(store);
    // Cold reopen still validates historical input+call receipt graph after withdrawal.
    assert!(fx.open().status().is_ok());

    // 5. Real SIGKILL at before_commit and after_commit_before_receipt on record_input & record_call.
    for (route, cut) in [
        ("input", BEFORE),
        ("input", AFTER),
        ("call", BEFORE),
        ("call", AFTER),
    ] {
        let (kfx, kstore) = Fx::new();
        if route == "call" {
            kstore
                .record_input(&kfx.creds.p, "base_in", "base-input")
                .unwrap();
        }
        let s_pre = kstore.status().unwrap();
        drop(kstore);
        let expected_key = if route == "input" {
            "kill_in"
        } else {
            "kill_call"
        };
        run_ic_child_and_kill(fn_name, &kfx.dir, route, cut, expected_key);
        let kstore = kfx.open();
        let kp = kfx.p(&kstore);
        match (route, cut) {
            ("input", BEFORE) => {
                assert_eq!(kstore.status().unwrap(), s_pre);
                assert_eq!(kp.input("kill_in").unwrap(), None);
                let r_re = kstore
                    .record_input(&kfx.creds.p, "kill_in", "input-under-kill")
                    .unwrap();
                let ir = kp.input("kill_in").unwrap().unwrap();
                assert_eq!(ir.receipt, r_re);
                assert_eq!(kp.input_original(&ir).unwrap(), b"input-under-kill");
            }
            ("input", AFTER) => {
                let ir = kp
                    .input("kill_in")
                    .unwrap()
                    .expect("committed input after kill");
                assert_eq!(kp.input_original(&ir).unwrap(), b"input-under-kill");
                let s_mid = kstore.status().unwrap();
                assert_eq!(
                    kstore
                        .record_input(&kfx.creds.p, "kill_in", "input-under-kill")
                        .unwrap(),
                    ir.receipt
                );
                assert_eq!(kstore.status().unwrap(), s_mid);
            }
            ("call", BEFORE) => {
                assert_eq!(kstore.status().unwrap(), s_pre);
                assert_eq!(kp.call("kill_call").unwrap(), None);
                let base_ir = kp.input("base_in").unwrap().unwrap();
                let r_re = kstore
                    .record_call(
                        &kfx.creds.p,
                        "kill_call",
                        &base_ir,
                        &Stream::Main,
                        b"\x00\xFFcall-kill",
                    )
                    .unwrap();
                let cr = kp.call("kill_call").unwrap().unwrap();
                assert_eq!(cr.receipt, r_re);
                assert_eq!(kp.call_original(&cr).unwrap(), b"\x00\xFFcall-kill");
            }
            ("call", AFTER) => {
                let cr = kp
                    .call("kill_call")
                    .unwrap()
                    .expect("committed call after kill");
                assert_eq!(kp.call_original(&cr).unwrap(), b"\x00\xFFcall-kill");
                let s_mid = kstore.status().unwrap();
                let base_ir = kp.input("base_in").unwrap().unwrap();
                assert_eq!(
                    kstore
                        .record_call(
                            &kfx.creds.p,
                            "kill_call",
                            &base_ir,
                            &Stream::Main,
                            b"\x00\xFFcall-kill"
                        )
                        .unwrap(),
                    cr.receipt
                );
                assert_eq!(kstore.status().unwrap(), s_mid);
            }
            _ => unreachable!(),
        }
    }
}
