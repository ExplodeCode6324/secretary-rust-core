//! WP04-fields F1 (f001–f047: Domain, Active_directory, Command, Receipt,
//! ObjectRef, Backup) plus cross-cutting Input/Call storage identities.
//!
//! Data-driven checks through production decoders and entries
//! (`Store::inspect`, `Store::open`, `Handle::append_bound`, `Handle::verify_receipt`,
//! `Handle::withdraw`, `Backup::open`, `Handle::read_backup`, `Trace::configure`,
//! `Store::record_input`, `Store::record_call`, `Handle::input/call`,
//! `Handle::input_original/call_original`).
//! No business-table SQL writes, no mirror validator, no weakening of oracles.
//!
//! Type arguments (not runtime checks, one per property):
//! - Command version (f014) is a positional literal `1` inside `canonical_append`,
//!   `canonical_batch` and `Withdrawal::digest`; callers cannot supply it. The
//!   canonical digest below pins the value.
//! - Operation (f020) is chosen by the Rust method (`append`, `append_events`,
//!   `withdraw`); there is no wire op string. Cross-route key reuse is tested.
//! - Command key, text, target and expected revision (f019, f021–f023) are
//!   `&str`, `&SourceId` and `u64` parameters, so null/missing/wrong JSON type
//!   cannot reach them. Empty and out-of-range values are tested.
//! - `Trace::configure(Option<Isolation>)` (f008) takes a typed struct.
//!
//! These hold while the listed entries take Rust values. Reassess if a wire
//! decoder, optional field or public raw constructor is added.
//! Storage v3 (WP06 S1, cases E17; formerly WP05 v2, cases E15): marker and
//! backup version rows f004, f010–f012 and f040 use the v3 constants below;
//! out-of-range values are `supported + 1`. `supported` carries the writable v3
//! value, while `min` (1), `min_plus_one` (2, former v2), and `interior` (42)
//! are decodable but refused. Object and Command versions stay 1 (f014, f034).
//! Unavailable in WP04 (not covered here): Isolation has no domain field
//! (f008 cross_domain). Receipt `result` is `Option<SourceId>` and `followups`
//! is `Vec<SourceId>` (WP06); here only the WP04 synchronous append is
//! exercised: no result, empty followups, shape rejections and well-formed
//! members refused by binding. Async acceptance locators (f029 valid, f030
//! async_no_locator) are owned by the WP06 tests.

use crate::log::{Author, CallId, Entry, Filter, InputId, Span, Stream};
use crate::trace::Isolation;
use crate::{
    Backup, BackupObject, Binding, Credentials, Error, Handle, Inspection, Manifest, Receipt,
    ReceiptOutcome, SourceId, Store, probe,
};
use serde::de::DeserializeOwned;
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
/// WP06 single writable storage format v3 (plan S1, cases E17), replacing the
/// WP05 v2 values. Controls use these values; out-of-range values use
/// `supported + 1`.
const SCHEMA: u32 = 3;
const FLOOR: u32 = 3;
const OBJECT: u32 = 1;
const CHECKPOINT: u32 = 3;
const BK_SCHEMA: u32 = 3;
/// Floor one below the v3 writer, other fields at v3. E15/E17 freezes a single
/// writable v3 combination, so any lower floor is refused. Keep in step with
/// tests_store.rs.
const FLOOR_BELOW_WRITABLE: bool = false;

// ------------------------------------------------------------------ JSON helpers

fn set_field(m: &mut Map<String, Value>, field: &str, val: Option<Value>) {
    match val {
        None => {
            m.remove(field);
        }
        Some(v) => {
            m.insert(field.into(), v);
        }
    }
}

fn with_field(base: &Value, field: &str, val: Option<Value>) -> Value {
    let mut obj = base.as_object().unwrap().clone();
    set_field(&mut obj, field, val);
    Value::Object(obj)
}

fn rejects<T: DeserializeOwned>(base: &Value, field: &str, val: Option<Value>) -> bool {
    serde_json::from_value::<T>(with_field(base, field, val)).is_err()
}

fn decoded<T: DeserializeOwned>(base: &Value, field: &str, val: Value) -> T {
    serde_json::from_value(with_field(base, field, Some(val))).unwrap()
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

/// `field` = 2^64 written as a raw JSON number must fail to decode.
fn rejects_u64_overflow<T: DeserializeOwned>(base: &Value, field: &str) -> bool {
    let raw = inject_raw_json_token(
        &with_field(base, field, Some(json!(RAW_SENTINEL))),
        U64_OVERFLOW_DEC,
    );
    serde_json::from_slice::<T>(&raw).is_err()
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

/// Recompute `completion` so the edited marker passes its own proof and only
/// the binding to the domain database can refuse it.
fn resign(m: &mut Map<String, Value>) {
    let c = marker_proof(m);
    m.insert("completion".into(), json!(c));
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

/// Copy a backup repository to a fresh disposable directory, apply `mutate`
/// to the current snapshot's `manifest.json` (and optionally its files),
/// optionally replace the single `RAW_SENTINEL` string by a raw JSON token,
/// and return `Backup::open` of the copy.
fn mutate_backup_manifest(
    ws: &Path,
    repo: &Path,
    tag: &str,
    raw_token: Option<&str>,
    mutate: impl FnOnce(&mut Map<String, Value>, &Path),
) -> Result<Backup, Error> {
    let dst = ws.join(format!("bk-{tag}"));
    copy_tree(repo, &dst);
    let snap_name = fs::read_to_string(dst.join("current")).unwrap();
    let snap_dir = dst.join(snap_name.trim());
    let mpath = snap_dir.join("manifest.json");
    let mut obj: Map<String, Value> = serde_json::from_slice(&fs::read(&mpath).unwrap()).unwrap();
    mutate(&mut obj, &snap_dir);
    let bytes = match raw_token {
        Some(token) => inject_raw_json_token(&Value::Object(obj), token),
        None => serde_json::to_vec(&obj).unwrap(),
    };
    rewrite(&mpath, &bytes);
    Backup::open(&dst)
}

fn manifest_set(
    ws: &Path,
    repo: &Path,
    tag: &str,
    field: &str,
    val: Option<Value>,
) -> Result<Backup, Error> {
    mutate_backup_manifest(ws, repo, tag, None, |m, _| set_field(m, field, val))
}

/// Manifest head field (`tx_head`/`event_head`): bad shapes and a u64
/// overflow fail decoding with `Domain`; in-range values decode, but
/// `Backup::open` accepts only the head recovered from the snapshot database.
/// The original repository must still open afterwards.
fn check_manifest_head(ws: &Path, repo: &Path, row: &str, field: &str, actual: u64) {
    let base =
        serde_json::to_value(Backup::open(repo).expect("control backup").manifest()).unwrap();
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("1"))),
        ("below_min", Some(json!(-1))),
        ("fraction", Some(json!(1.5))),
    ] {
        let res = manifest_set(ws, repo, &format!("{row}-{variant}"), field, val);
        assert_eq!(res.err(), Some(Error::Domain), "{row}:{variant}");
    }
    let res = mutate_backup_manifest(
        ws,
        repo,
        &format!("{row}-overflow"),
        Some(U64_OVERFLOW_DEC),
        |m, _| {
            m.insert(field.into(), json!(RAW_SENTINEL));
        },
    );
    assert_eq!(res.err(), Some(Error::Domain), "{row}:overflow");
    for (variant, n) in [
        ("min", 0u64),
        ("min_plus_one", 1u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
        ("actual", actual),
    ] {
        let dec: Manifest = decoded(&base, field, json!(n));
        let got = if field == "tx_head" {
            dec.tx_head
        } else {
            dec.event_head
        };
        assert_eq!(got, n, "{row}:{variant} decode");
        let res = manifest_set(ws, repo, &format!("{row}-{variant}"), field, Some(json!(n)));
        let want = if n == actual {
            None
        } else {
            Some(Error::Domain)
        };
        assert_eq!(res.err(), want, "{row}:{variant} vs snapshot DB");
    }
    assert!(Backup::open(repo).is_ok(), "{row}: original repo untouched");
}

/// Active-marker edits with the original restored and re-proven after each.
struct MarkerCtl<'a> {
    fx: &'a Fx,
    orig: Vec<u8>,
    key: &'a str,
    want: &'a Receipt,
}

impl MarkerCtl<'_> {
    /// Restore the original marker: inspect is writable, the domain opens and
    /// the control receipt is still readable.
    fn restore(&self) {
        rewrite(&self.fx.path(ACTIVE), &self.orig);
        let i = Store::inspect(&self.fx.dir).expect("control inspect");
        assert!(i.writable_format);
        let s = self.fx.open();
        assert_eq!(
            self.fx.p(&s).receipt(self.key).unwrap().as_ref(),
            Some(self.want)
        );
    }

    /// Publish an edited marker that must never open. `inspect_ok` says
    /// whether the format decoder alone accepts it; otherwise inspect fails
    /// with `Domain`. Returns the inspection when accepted.
    fn reject(
        &self,
        label: &str,
        inspect_ok: bool,
        edit: impl FnOnce(&mut Map<String, Value>),
    ) -> Option<Inspection> {
        rewrite(&self.fx.path(ACTIVE), &edit_marker(&self.orig, edit));
        let insp = Store::inspect(&self.fx.dir);
        if inspect_ok {
            assert!(insp.is_ok(), "{label} inspect {insp:?}");
        } else {
            assert_eq!(insp.as_ref().err(), Some(&Error::Domain), "{label} inspect");
        }
        assert_eq!(
            Store::open(&self.fx.dir).err(),
            Some(Error::Domain),
            "{label} open"
        );
        self.restore();
        insp.ok()
    }

    /// Publish a resigned in-range value. Inspect must decode it. When
    /// `opens`, the domain opens and `check` runs on it; otherwise open fails
    /// with `Domain`.
    fn in_range(
        &self,
        label: &str,
        opens: bool,
        edit: impl FnOnce(&mut Map<String, Value>),
        check: impl FnOnce(&Store),
    ) -> Inspection {
        rewrite(
            &self.fx.path(ACTIVE),
            &edit_marker(&self.orig, |m| {
                edit(m);
                resign(m);
            }),
        );
        let insp = Store::inspect(&self.fx.dir).unwrap_or_else(|e| panic!("{label} inspect {e:?}"));
        if opens {
            check(&Store::open(&self.fx.dir).unwrap_or_else(|e| panic!("{label} open {e:?}")));
        } else {
            assert_eq!(
                Store::open(&self.fx.dir).err(),
                Some(Error::Domain),
                "{label} open"
            );
        }
        self.restore();
        insp
    }
}

// ------------------------------------------------ f001–f007 Domain

#[test]
fn t01_10_format_floor_f001_f007_open_domain_c_normal_wp04() {
    let (fx, store) = Fx::new();
    let (_other_fx, other_store) = Fx::new();
    let other_status = other_store.status().unwrap();
    let r = fx.p(&store).append("k1", "alpha", Some(b"bin")).unwrap();
    let s1 = store.status().unwrap();
    drop(store);
    let ctl = MarkerCtl {
        fx: &fx,
        orig: fs::read(fx.path(ACTIVE)).unwrap(),
        key: "k1",
        want: &r,
    };
    ctl.restore();

    // f001 domain_id. Signed variants pass the marker proof (directory_id kept
    // equal) and must still be refused against the domain database.
    for (variant, val, signed) in [
        ("missing", None, false),
        ("null", Some(Value::Null), false),
        ("wrong_type", Some(json!(12345)), false),
        ("wrong_id_type", Some(json!("not-a-uuid")), false),
        ("foreign_binding", Some(json!(other_status.domain_id)), true),
        (
            "forged_binding",
            Some(json!(flip_last(&s1.domain_id))),
            true,
        ),
        ("wrong_id_type_source", Some(json!(r.source_id.0)), true),
        ("wrong_id_type_takeover", Some(json!(s1.takeover_id)), true),
    ] {
        ctl.reject(&format!("f001:{variant}"), signed, |m| {
            if signed {
                m.insert("directory_id".into(), val.clone().unwrap());
            }
            set_field(m, "domain_id", val);
            if signed {
                resign(m);
            }
        });
    }

    // f002 restore_epoch
    assert_eq!(s1.restore_epoch, 0);
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("0"))),
        ("below_min", Some(json!(-1))),
        ("overflow", Some(json!(I64_OVERFLOW_U64))),
        ("fraction", Some(json!(1.5))),
    ] {
        ctl.reject(&format!("f002:{variant}"), false, |m| {
            set_field(m, "restore_epoch", val)
        });
    }
    for (variant, epoch) in [
        ("min", 0u64),
        ("min_plus_one", 1u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
        ("incompatible_binding", 7u64),
    ] {
        let insp = ctl.in_range(
            &format!("f002:{variant}"),
            epoch == 0,
            |m| {
                m.insert("restore_epoch".into(), json!(epoch));
            },
            |s| assert_eq!(s.status().unwrap().restore_epoch, 0),
        );
        assert!(insp.writable_format, "f002:{variant} marker shape_ok");
    }

    // f003 takeover_id
    for (variant, val, signed) in [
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
        ("wrong_id_type_source", Some(json!(r.source_id.0)), true),
        ("wrong_id_type_domain", Some(json!(s1.domain_id)), true),
    ] {
        ctl.reject(&format!("f003:{variant}"), signed, |m| {
            set_field(m, "takeover_id", val);
            if signed {
                resign(m);
            }
        });
    }

    // f004 schema_version
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("1"))),
        ("below_min", Some(json!(0))),
        ("overflow", Some(json!(u64::from(u32::MAX) + 1))),
        ("fraction", Some(json!(1.5))),
        ("negative", Some(json!(-1))),
    ] {
        ctl.reject(&format!("f004:{variant}"), false, |m| {
            set_field(m, "schema_version", val)
        });
    }
    // v3: min (1), min_plus_one (2, former v2), and interior (42) decode but
    // are refused; supported carries the writable v3 value; incompatible_binding
    // is supported + 1.
    for (variant, ver) in [
        ("min", 1u32),
        ("min_plus_one", 2u32),
        ("supported", SCHEMA),
        ("interior", 42u32),
        ("max_minus_one", u32::MAX - 1),
        ("max", u32::MAX),
        ("incompatible_binding", SCHEMA + 1),
    ] {
        let insp = ctl.in_range(
            &format!("f004:{variant}"),
            ver == SCHEMA,
            |m| {
                m.insert("schema_version".into(), json!(ver));
            },
            |s| assert_eq!(s.status().unwrap().domain_id, s1.domain_id),
        );
        assert_eq!(insp.schema_version, ver, "f004:{variant}");
        assert_eq!(
            insp.writable_format,
            ver == SCHEMA,
            "f004:{variant} writable"
        );
    }

    // f005 Domain.tx_head & f006 Domain.event_head: derived heads advance by
    // transaction and by event (2-event batch, withdrawal), match the backup
    // manifest and survive cold reopen. The manifest copy of each head is
    // checked against the snapshot database.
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
        check_manifest_head(fx.ws.path(), &repo, "f005", "tx_head", after_w.tx_head);
        check_manifest_head(
            fx.ws.path(),
            &repo,
            "f006",
            "event_head",
            after_w.event_head,
        );
        let s_re = fx.open();
        assert_eq!(s_re.status().unwrap().tx_head, after_w.tx_head);
        assert_eq!(s_re.status().unwrap().event_head, after_w.event_head);
    }

    // f007 profile. A persisted, correctly signed "fixture" profile is
    // refused too; fixture mode is host-activated only.
    for (variant, val, signed) in [
        ("missing", None, false),
        ("null", Some(Value::Null), false),
        ("wrong_type", Some(json!(1)), false),
        ("unknown_enum", Some(json!("staging")), false),
        ("persistent_fixture", Some(json!("fixture")), true),
    ] {
        ctl.reject(&format!("f007:{variant}"), false, |m| {
            set_field(m, "profile", val);
            if signed {
                resign(m);
            }
        });
    }
    {
        let store = fx.open();
        assert!(!store.trace().ready().fixture);
        store.trace().configure(Some(iso(1, u64::MAX))).unwrap();
        assert!(store.trace().ready().fixture);
    }
}

// ------------------------------------------------ f008 Isolation

#[test]
fn fx_01_profile_isolation_f008_open_isolation_proof_c_fixture_wp04() {
    let (fx, store) = Fx::new();
    let t = store.trace();

    // off_missing: normal domain starts with fixture disabled.
    assert!(!t.ready().fixture);

    // on_valid: valid Isolation activates fixture.
    t.configure(Some(iso(1, u64::MAX))).unwrap();
    assert!(t.ready().fixture);
    assert_eq!(t.ready().config, 1);

    // on_missing / null: configuring None revokes fixture.
    t.configure(None).unwrap();
    assert!(!t.ready().fixture);
    t.configure(Some(iso(2, u64::MAX))).unwrap();
    t.configure(None).unwrap();
    assert!(!t.ready().fixture);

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

    // wrong_version_for_fixed_ref: expired proof and revision 0.
    assert_eq!(t.configure(Some(iso(5, 1))).err(), Some(Error::Denied));
    assert!(!t.ready().fixture);
    assert_eq!(
        t.configure(Some(iso(0, u64::MAX))).err(),
        Some(Error::Denied)
    );

    // off_present: configuring valid proof does not elevate normal business grants (q still denied).
    t.configure(Some(iso(6, u64::MAX))).unwrap();
    let r = fx.p(&store).append("k_iso", "body", None).unwrap();
    assert_eq!(
        fx.q(&store).read(&r.source_id, 0, 16).err(),
        Some(Error::Denied)
    );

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
}

// ------------------------------------------------ f009–f013 Active_directory

#[test]
fn t01_10_format_floor_f009_f013_open_active_directory_c_normal_wp04() {
    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let other_status = other_store.status().unwrap();
    let r = fx.p(&store).append("k_ad", "active-dir", None).unwrap();
    drop(store);
    drop(other_store);
    let ctl = MarkerCtl {
        fx: &fx,
        orig: fs::read(fx.path(ACTIVE)).unwrap(),
        key: "k_ad",
        want: &r,
    };
    ctl.restore();
    let other_map: Map<String, Value> =
        serde_json::from_slice(&fs::read(other_fx.path(ACTIVE)).unwrap()).unwrap();

    // f009 directory_id: any value other than domain_id is refused, even resigned.
    for (variant, val, signed) in [
        ("missing", None, false),
        ("null", Some(Value::Null), false),
        ("wrong_type", Some(json!(42)), false),
        ("wrong_id_type", Some(json!("not-uuid")), false),
        (
            "foreign_binding",
            Some(json!(other_status.domain_id)),
            false,
        ),
        ("wrong_id_type_source", Some(json!(r.source_id.0)), true),
    ] {
        ctl.reject(&format!("f009:{variant}"), false, |m| {
            set_field(m, "directory_id", val);
            if signed {
                resign(m);
            }
        });
    }

    // f010 writer_floor & f011 schema_version. v3: writable only at the v3
    // value of each field (`supported`); `min` (1), `min_plus_one` (2, see
    // FLOOR_BELOW_WRITABLE), and `interior` (42) decode but are refused;
    // `incompatible_binding` is supported + 1.
    for (row, field, supported) in [
        ("f010", "writer_floor", FLOOR),
        ("f011", "schema_version", SCHEMA),
    ] {
        let below_ok = field == "writer_floor" && FLOOR_BELOW_WRITABLE;
        let writable = |v: u32| v == supported || (below_ok && v == FLOOR - 1);
        for (variant, val) in [
            ("missing", None),
            ("null", Some(Value::Null)),
            ("wrong_type", Some(json!("v1"))),
            ("below_min", Some(json!(0))),
            ("overflow", Some(json!(u64::from(u32::MAX) + 1))),
            ("fraction", Some(json!(1.5))),
            ("negative", Some(json!(-1))),
        ] {
            ctl.reject(&format!("{row}:{variant}"), false, |m| {
                set_field(m, field, val)
            });
        }
        for (variant, v) in [
            ("min", 1u32),
            ("min_plus_one", 2u32),
            ("supported", supported),
            ("interior", 42u32),
            ("max_minus_one", u32::MAX - 1),
            ("max", u32::MAX),
            ("incompatible_binding", supported + 1),
        ] {
            let i = ctl.in_range(
                &format!("{row}:{variant}"),
                writable(v),
                |m| {
                    m.insert(field.into(), json!(v));
                },
                |s| assert!(s.status().is_ok()),
            );
            assert_eq!(i.writable_format, writable(v), "{row}:{variant}");
        }
    }

    // f012 formats (object_version & checkpoint_version). Decodable but
    // unsupported versions are reported, never writable, never opened.
    for (variant, field, val, inspect_ok) in [
        ("missing", "object_version", None, false),
        ("null", "checkpoint_version", Some(Value::Null), false),
        ("wrong_type", "object_version", Some(json!("1")), false),
        (
            "wrong_ref_type",
            "checkpoint_version",
            Some(json!("v1")),
            false,
        ),
        // v3: supported + 1 for object (1 -> 2) and checkpoint (3 -> 4).
        (
            "cross_domain",
            "object_version",
            Some(json!(OBJECT + 1)),
            true,
        ),
        ("missing_ref", "object_version", Some(json!(0)), false),
        (
            "wrong_version_for_fixed_ref",
            "checkpoint_version",
            Some(json!(CHECKPOINT + 1)),
            true,
        ),
    ] {
        let insp = ctl.reject(&format!("f012:{variant}"), inspect_ok, |m| {
            set_field(m, field, val);
            if variant == "cross_domain" {
                m.insert("checkpoint_version".into(), json!(CHECKPOINT + 1));
            }
        });
        if let Some(i) = insp {
            assert!(!i.writable_format, "f012:{variant} must not be writable");
        }
    }

    // f013 completion
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(123))),
        ("wrong_ref_type", Some(json!("not-hex"))),
        ("cross_domain", Some(other_map["completion"].clone())),
        ("missing_ref", Some(json!("0".repeat(64)))),
    ] {
        ctl.reject(&format!("f013:{variant}"), false, |m| {
            set_field(m, "completion", val)
        });
    }
    ctl.reject("f013:wrong_version_for_fixed_ref", false, |m| {
        let flipped = flip_last(m["completion"].as_str().unwrap());
        m.insert("completion".into(), json!(flipped));
    });
}

// ------------------------------------------------ f014–f023 Command

#[test]
fn t01_02_intent_route_target_rev_f014_f023_command_c_normal_wp04() {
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

    // f014 Command.v: independently rebuild the canonical intent with
    // positional version 1 and match the receipt's intent_digest.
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

    // f015 domain_id, f017 takeover_id, f018 principal: shape errors fail
    // decoding; a well-formed but wrong id (non-issued, foreign, forged, or
    // another identity's id) is refused with Denied and writes nothing.
    let base_b = serde_json::to_value(&pb).unwrap();
    type SetId = fn(&mut Binding, String);
    type IdRow<'a> = (&'a str, &'a str, SetId, String, String, [String; 2]);
    let id_rows: [IdRow; 3] = [
        (
            "f015",
            "domain_id",
            |b, v| b.domain_id = v,
            ob.domain_id.clone(),
            flip_last(&pb.domain_id),
            [r.source_id.0.clone(), pb.takeover_id.clone()],
        ),
        (
            "f017",
            "takeover_id",
            |b, v| b.takeover_id = v,
            ob.takeover_id.clone(),
            flip_last(&pb.takeover_id),
            [r.source_id.0.clone(), pb.domain_id.clone()],
        ),
        (
            "f018",
            "principal",
            |b, v| b.principal = v,
            ob.principal.clone(),
            flip_last(&pb.principal),
            [r.source_id.0.clone(), pb.domain_id.clone()],
        ),
    ];
    for (row, field, set, foreign, forged, [cross_src, cross_other]) in id_rows {
        for (variant, val) in [
            ("missing", None),
            ("null", Some(Value::Null)),
            ("wrong_type", Some(json!(1))),
        ] {
            assert!(rejects::<Binding>(&base_b, field, val), "{row}:{variant}");
        }
        for (variant, id) in [
            ("wrong_id_type", "not-a-uuid".to_owned()),
            ("wrong_id_type_source", cross_src),
            ("wrong_id_type_other", cross_other),
            ("foreign_binding", foreign),
            ("forged_binding", forged),
        ] {
            let mut bad = pb.clone();
            set(&mut bad, id);
            assert_eq!(
                p.append_bound(&bad, &format!("cmd_{row}_{variant}"), "x", None)
                    .err(),
                Some(Error::Denied),
                "{row}:{variant}"
            );
            assert_eq!(store.status().unwrap(), s1, "{row}:{variant} no write");
        }
    }

    // f016 restore_epoch
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("0"))),
        ("below_min", Some(json!(-1))),
        ("fraction", Some(json!(1.5))),
    ] {
        assert!(
            rejects::<Binding>(&base_b, "restore_epoch", val),
            "f016:{variant}"
        );
    }
    assert!(
        rejects_u64_overflow::<Binding>(&base_b, "restore_epoch"),
        "f016:overflow"
    );
    for (variant, ep) in [
        ("min", 0u64),
        ("min_plus_one", 1u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
        ("incompatible_binding", 9u64),
    ] {
        let dec: Binding = decoded(&base_b, "restore_epoch", json!(ep));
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
    }

    // f018 self_asserted_right: q cannot borrow p's Binding or assert own Binding to append.
    assert_eq!(
        q.append_bound(&pb, "cmd_q1", "x", None).err(),
        Some(Error::Denied)
    );
    assert_eq!(
        q.append_bound(&qb, "cmd_q2", "x", None).err(),
        Some(Error::Denied)
    );
    assert_eq!(store.status().unwrap(), s1);

    // f019 command_id
    assert_eq!(p.append("", "hello", None).err(), Some(Error::Invalid));
    assert_eq!(p.append("cmd1", "hello", Some(b"att")).unwrap(), r);
    assert_eq!(p.append("cmd1", "other", None).err(), Some(Error::Conflict));
    // Same command_id in foreign domain does not collide or elevate.
    let ro = other_fx
        .p(&other_store)
        .append("cmd1", "other-dom", None)
        .unwrap();
    assert_ne!(ro.domain_id, r.domain_id);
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

    // f020 op: cross-route with same key conflicts (append vs append_events).
    assert_eq!(
        store
            .append_events(&fx.creds.p, "cmd1", &[Entry::main("hello")])
            .err(),
        Some(Error::Conflict)
    );

    // f021 target & f022 expected_rev. append has no target (off_missing);
    // withdraw requires an existing own &SourceId.
    let r_t = p.append("cmd_target", "to-withdraw", None).unwrap();
    let w_tok = g.issue_withdrawer().unwrap();
    g.set_withdraw(&w_tok, &r_t.source_id, true).unwrap();
    let w = store.authenticate(&w_tok).unwrap();
    for (key, target) in [
        ("w_bad_id", SourceId("not-uuid".into())),
        ("w_bad_dom", SourceId(s1.domain_id.clone())),
        ("w_bad_pr", SourceId(pb.principal.clone())),
        ("w_foreign", ro.source_id.clone()),
        ("w_missing", SourceId(flip_last(&r_t.source_id.0))),
    ] {
        assert_eq!(
            w.withdraw(key, &target, 1, "r").err(),
            Some(Error::Denied),
            "f021:{key}"
        );
    }
    // f022: expected_rev=0 rejected Invalid; stale revs rejected Conflict
    // without effect; rev=1 succeeds; second withdraw is Withdrawn.
    assert_eq!(
        w.withdraw("w_zero", &r_t.source_id, 0, "r").err(),
        Some(Error::Invalid)
    );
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
    }
    assert_eq!(
        w.withdraw("w_stale", &r_t.source_id, 2, "r").err(),
        Some(Error::Conflict)
    );
    let rw = w.withdraw("w_ok", &r_t.source_id, 1, "done").unwrap();
    assert_eq!(rw.source_id, r_t.source_id);
    assert_eq!(
        w.withdraw("w_again", &r_t.source_id, 1, "again").err(),
        Some(Error::Withdrawn)
    );

    // f023 args
    assert_eq!(
        p.read(&r.source_id, 0, 16).unwrap().bytes,
        b"hello",
        "f023:valid control read"
    );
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
    // corrupt_object then missing_object on the same CAS file. Each: damaged
    // read fails exactly, undamaged read and new writes progress, the old
    // receipt is intact, formal repair from the backup restores the bytes,
    // and they survive cold reopen.
    {
        let (fx_c, st_c) = Fx::new();
        let rc = fx_c.p(&st_c).append("kc", "payload-c", None).unwrap();
        let r_ok = fx_c.p(&st_c).append("k_ok", "payload-ok", None).unwrap();
        let bk_repo = fx_c.ws.path().join("f023-bk");
        st_c.backup(&bk_repo).unwrap();
        drop(st_c);
        let obj_path = fx_c.path("objects").join(sha(b"payload-c"));
        let damage_then_repair = |want: Error, prog_key: &str, prog_text: &str| {
            let st = fx_c.open();
            let p = fx_c.p(&st);
            assert_eq!(p.read(&rc.source_id, 0, 16).err(), Some(want), "{prog_key}");
            assert_eq!(p.read(&r_ok.source_id, 0, 16).unwrap().bytes, b"payload-ok");
            let prog = p.append(prog_key, prog_text, None).unwrap();
            assert_eq!(
                p.read(&prog.source_id, 0, 16).unwrap().bytes,
                prog_text.as_bytes()
            );
            assert_eq!(p.receipt("kc").unwrap().as_ref(), Some(&rc));
            let bk = Backup::open(&bk_repo).unwrap();
            p.repair(&bk, &rc.source_id, false).unwrap();
            assert_eq!(p.read(&rc.source_id, 0, 16).unwrap().bytes, b"payload-c");
            drop(st);
            assert_eq!(
                fx_c.p(&fx_c.open())
                    .read(&rc.source_id, 0, 16)
                    .unwrap()
                    .bytes,
                b"payload-c"
            );
        };
        rewrite(&obj_path, b"corrupted");
        damage_then_repair(Error::CorruptObject, "k_prog_1", "progress-1");
        fs::remove_file(&obj_path).unwrap();
        damage_then_repair(Error::MissingObject, "k_prog_2", "progress-2");
    }
}

// ------------------------------------------------ f024–f030 Receipt

#[test]
fn t01_05_commit_unknown_f024_f030_receipt_c_normal_wp04() {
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

    // Shape errors of each Receipt field fail decoding.
    for (row, field, variant, val) in [
        ("f024", "command_id", "missing", None),
        ("f024", "command_id", "null", Some(Value::Null)),
        ("f024", "command_id", "wrong_type", Some(json!(1))),
        ("f025", "intent_digest", "missing", None),
        ("f025", "intent_digest", "null", Some(Value::Null)),
        ("f025", "intent_digest", "wrong_type", Some(json!(1))),
        ("f026", "tx_seq", "missing", None),
        ("f026", "tx_seq", "null", Some(Value::Null)),
        ("f026", "tx_seq", "wrong_type", Some(json!("1"))),
        ("f026", "tx_seq", "below_min", Some(json!(-1))),
        ("f026", "tx_seq", "fraction", Some(json!(1.5))),
        ("f027", "outcome", "missing", None),
        ("f027", "outcome", "null", Some(Value::Null)),
        ("f027", "outcome", "wrong_type", Some(json!(1))),
        ("f027", "outcome", "unknown_enum", Some(json!("Unknown"))),
        ("f028", "subjects", "missing", None),
        ("f028", "subjects", "null", Some(Value::Null)),
        ("f028", "subjects", "wrong_type", Some(json!("s"))),
        ("f028", "subjects", "bad_element", Some(json!([123]))),
        ("f030", "followups", "missing", None),
        ("f030", "followups", "null", Some(Value::Null)),
        ("f030", "followups", "wrong_type", Some(json!("none"))),
        ("f030", "followups", "bad_element", Some(json!([123]))),
    ] {
        assert!(rejects::<Receipt>(&base, field, val), "{row}:{variant}");
    }
    assert!(
        rejects_u64_overflow::<Receipt>(&base, "tx_seq"),
        "f026:overflow"
    );

    // f030 members. `followups` is `Vec<SourceId>`, so a member with a valid
    // UUID shape decodes; the element type no longer refuses it. WP04-fields
    // freezes `cross_domain_member` as `no_elevation` and `dangling_member` as
    // `binding`: the decoded receipt must not verify against the stored one,
    // and the foreign domain must observe no change.
    let uuid_shape = |s: &str| {
        s.len() == 36
            && s.char_indices().all(|(i, c)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    c == '-'
                } else {
                    c.is_ascii_hexdigit()
                }
            })
    };
    let other_before = other_store.status().unwrap();
    for (variant, member) in [
        ("cross_domain_member", other_r.source_id.0.clone()),
        ("dangling_member", flip_last(&r.source_id.0)),
    ] {
        assert!(uuid_shape(&member), "f030:{variant} member shape");
        assert_ne!(
            member, r.source_id.0,
            "f030:{variant} differs from own source"
        );
        let dec: Receipt = decoded(&base, "followups", json!([&member]));
        assert_eq!(
            dec.followups,
            vec![SourceId(member.clone())],
            "f030:{variant} decodes"
        );
        assert_eq!(
            p.verify_receipt("rc1", &dec).err(),
            Some(Error::Conflict),
            "f030:{variant} binding"
        );
    }
    assert_eq!(
        other_store.status().unwrap(),
        other_before,
        "f030:cross_domain_member must not touch the foreign domain"
    );
    p.verify_receipt("rc1", &r).unwrap();

    // Well-formed but tampered receipts are refused with Conflict.
    type Tampered<'a> = (&'a str, Box<dyn Fn(&mut Receipt) + 'a>);
    let tampered: [Tampered; 8] = [
        (
            "f024:wrong_ref_type",
            Box::new(|t: &mut Receipt| t.command_id = "other_key".into()),
        ),
        (
            "f024:wrong_version_for_fixed_ref",
            Box::new(|t: &mut Receipt| t.restore_epoch += 1),
        ),
        (
            "f025:wrong_length",
            Box::new(|t: &mut Receipt| t.intent_digest = "abcd".into()),
        ),
        (
            "f025:wrong_digest",
            Box::new(|t: &mut Receipt| t.intent_digest = flip_last(&t.intent_digest)),
        ),
        ("f028:empty", Box::new(|t: &mut Receipt| t.subjects.clear())),
        (
            "f028:cross_domain_member",
            Box::new(|t: &mut Receipt| t.subjects[1] = other_r.source_id.clone()),
        ),
        (
            "f028:dangling_member",
            Box::new(|t: &mut Receipt| t.subjects[1] = SourceId(flip_last(&t.subjects[1].0))),
        ),
        (
            "f024:cross_domain",
            Box::new(|t: &mut Receipt| *t = other_r.clone()),
        ),
    ];
    for (label, tamper) in &tampered {
        let mut t = r.clone();
        tamper(&mut t);
        assert_eq!(
            p.verify_receipt("rc1", &t).err(),
            Some(Error::Conflict),
            "{label}"
        );
    }
    assert_eq!(
        p.verify_receipt("absent_key", &r).err(),
        Some(Error::Conflict),
        "f024:missing_ref"
    );

    // f026 tx_seq in range: decodes; only the stored value verifies.
    for (variant, n) in [
        ("min", 0u64),
        ("min_plus_one", 1u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
    ] {
        let dec: Receipt = decoded(&base, "tx_seq", json!(n));
        if n == r.tx_seq {
            p.verify_receipt("rc1", &dec).unwrap();
        } else {
            assert_eq!(
                p.verify_receipt("rc1", &dec).err(),
                Some(Error::Conflict),
                "f026:{variant}"
            );
        }
    }

    // f027 outcome and f028 subjects controls.
    assert_eq!(r.outcome, ReceiptOutcome::Committed);
    assert_eq!(r.subjects.len(), 2);
    assert_eq!(r.subjects[0], r.source_id);
    // Revoking one batch member denies verify_receipt; restoring re-enables it.
    g.set_read(&r.subjects[1], false).unwrap();
    assert_eq!(p.verify_receipt("rc1", &r).err(), Some(Error::Denied));
    g.set_read(&r.subjects[1], true).unwrap();
    p.verify_receipt("rc1", &r).unwrap();

    // f029 result: `Option<SourceId>`, absent on a WP04 append. The receipt
    // serializes without the key (`missing` is valid) and the decoded control
    // verifies. An explicit null, an object or a number fails decoding.
    assert_eq!(r.result, None, "f029:missing on a synchronous append");
    assert!(
        base.get("result").is_none(),
        "f029:absent key is not serialized"
    );
    let dec_base: Receipt = serde_json::from_value(base.clone()).unwrap();
    p.verify_receipt("rc1", &dec_base).unwrap();
    for bad_res in [json!({"digest": sha(b"m1")}), Value::Null, json!(123)] {
        assert!(rejects::<Receipt>(&base, "result", Some(bad_res)));
    }

    // f030 followups: always empty for a WP04 append (synchronous).
    assert!(r.followups.is_empty());
}

// ------------------------------------------------ f031–f035 ObjectRef

#[test]
fn t01_06_object_fault_f031_f035_read_object_ref_c_normal_wp04() {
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
    let ws = fx.ws.path();
    let object_set = |tag: &str, raw: Option<&str>, field: &str, val: Option<Value>| {
        mutate_backup_manifest(ws, &repo, tag, raw, |m, _| {
            let o = m["objects"].as_array_mut().unwrap()[text_idx]
                .as_object_mut()
                .unwrap();
            set_field(o, field, val)
        })
    };

    // Any manifest object entry that disagrees with the database or bytes is refused.
    for (row, field, variant, val) in [
        ("f031", "digest", "missing", None),
        ("f031", "digest", "null", Some(Value::Null)),
        ("f031", "digest", "wrong_type", Some(json!(1))),
        ("f031", "digest", "wrong_length", Some(json!("abcd"))),
        (
            "f031",
            "digest",
            "wrong_digest",
            Some(json!(flip_last(&sha(b"hello-utf8")))),
        ),
        ("f032", "length", "missing", None),
        ("f032", "length", "null", Some(Value::Null)),
        ("f032", "length", "wrong_type", Some(json!("10"))),
        ("f032", "length", "below_min", Some(json!(-1))),
        ("f032", "length", "fraction", Some(json!(10.5))),
        ("f032", "length", "length_mismatch", Some(json!(999))),
        ("f033", "format", "missing", None),
        ("f033", "format", "null", Some(Value::Null)),
        ("f033", "format", "wrong_type", Some(json!(1))),
        // wrong format for the text role
        ("f033", "format", "malformed_utf8", Some(json!("binary"))),
        ("f034", "version", "missing", None),
        ("f034", "version", "null", Some(Value::Null)),
        ("f034", "version", "wrong_type", Some(json!("1"))),
        ("f034", "version", "below_min", Some(json!(0))),
        (
            "f034",
            "version",
            "overflow",
            Some(json!(u64::from(u32::MAX) + 1)),
        ),
        ("f034", "version", "fraction", Some(json!(1.5))),
        ("f034", "version", "negative", Some(json!(-1))),
        ("f034", "version", "incompatible_binding", Some(json!(2))),
        ("f035", "role", "missing", None),
        ("f035", "role", "null", Some(Value::Null)),
        ("f035", "role", "wrong_type", Some(json!(1))),
        ("f035", "role", "unknown_enum", Some(json!("metadata"))),
    ] {
        let res = object_set(&format!("{row}-{variant}"), None, field, val);
        assert!(res.is_err(), "{row}:{variant}");
    }
    let res = object_set(
        "f032-overflow",
        Some(U64_OVERFLOW_DEC),
        "length",
        Some(json!(RAW_SENTINEL)),
    );
    assert!(res.is_err(), "f032:overflow");

    // f032 length in range: decodes, but the backup refuses any mismatch
    // (empty attachment min=0 is proven above).
    for (variant, n) in [
        ("min", 0u64),
        ("min_plus_one", 1u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
    ] {
        let dec: BackupObject = decoded(&base_obj, "length", json!(n));
        assert_eq!(dec.length, n);
        let res = object_set(&format!("f032-{variant}"), None, "length", Some(json!(n)));
        assert!(res.is_err(), "f032:{variant} backup mismatch");
    }

    // f034 version in range: decodes; only version 1 opens.
    for (variant, v) in [
        ("min", 1u32),
        ("min_plus_one", 2u32),
        ("interior", 42u32),
        ("max_minus_one", u32::MAX - 1),
        ("max", u32::MAX),
    ] {
        let dec: BackupObject = decoded(&base_obj, "version", json!(v));
        assert_eq!(dec.version, v);
        let res = object_set(&format!("f034-{variant}"), None, "version", Some(json!(v)));
        assert_eq!(res.is_ok(), v == 1, "f034:{variant}");
    }

    // Object-to-source binding: r1 and r2 have byte-identical text, so moving
    // r1's text entry to r2 keeps every digest, length, format, version, role
    // and object file valid (attachments included). Only the comparison with
    // the snapshot database's object_refs can refuse it.
    let objs = &bk.manifest().objects;
    assert_eq!(objs.len(), 4, "r1/r2 text + attachment");
    let r2_text = objs
        .iter()
        .find(|o| o.source_id == r2.source_id && o.role == "text")
        .unwrap();
    assert_eq!(
        (&r2_text.digest, r2_text.length),
        (&objs[text_idx].digest, objs[text_idx].length),
        "same bytes, digest and length"
    );
    let res = mutate_backup_manifest(ws, &repo, "f031-identity", None, |_, _| {});
    assert!(res.is_ok(), "f031:reserialised manifest opens");
    let r2_id = serde_json::to_value(&r2.source_id).unwrap();
    let res = mutate_backup_manifest(ws, &repo, "f031-source-swap", None, |m, _| {
        let objects = m["objects"].as_array_mut().unwrap();
        objects[text_idx]["source_id"] = r2_id;
        let declared: Vec<BackupObject> = serde_json::from_value(json!(objects)).unwrap();
        assert_eq!(declared.len(), 4, "full set kept");
        assert!(
            declared
                .iter()
                .any(|o| o.source_id == r1.source_id && o.role == "attachment"),
            "r1 attachment kept"
        );
    });
    assert_eq!(res.err(), Some(Error::Domain), "f031:source_id swap");
    assert_eq!(
        p.read_backup(&bk, &r1.source_id, false).unwrap(),
        b"hello-utf8"
    );
    assert_eq!(p.read_backup(&bk, &r2.source_id, true).unwrap(), b"");
    assert!(Backup::open(&repo).is_ok(), "original repo untouched");
}

// ------------------------------------------------ f036–f047 Backup

#[test]
fn t01_07_concurrent_manifest_f036_f047_backup_c_normal_wp04() {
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
    let ws = fx.ws.path();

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

    // f036 snapshot_id, f037 domain_id, f039 takeover_id: shape errors and
    // any other identity's id are refused with Domain.
    for (row, field, variant, val) in [
        ("f036", "snapshot_id", "missing", None),
        ("f036", "snapshot_id", "null", Some(Value::Null)),
        ("f036", "snapshot_id", "wrong_type", Some(json!(1))),
        (
            "f036",
            "snapshot_id",
            "wrong_id_type",
            Some(json!("not-uuid")),
        ),
        (
            "f036",
            "snapshot_id",
            "wrong_id_type_src",
            Some(json!(r1.source_id.0)),
        ),
        (
            "f036",
            "snapshot_id",
            "wrong_id_type_dom",
            Some(json!(m0.domain_id)),
        ),
        (
            "f036",
            "snapshot_id",
            "foreign_binding",
            Some(json!(flip_last(&m0.snapshot_id))),
        ),
        ("f037", "domain_id", "missing", None),
        ("f037", "domain_id", "null", Some(Value::Null)),
        ("f037", "domain_id", "wrong_type", Some(json!(1))),
        ("f037", "domain_id", "wrong_id_type", Some(json!("bad"))),
        (
            "f037",
            "domain_id",
            "wrong_id_type_src",
            Some(json!(r1.source_id.0)),
        ),
        (
            "f037",
            "domain_id",
            "wrong_id_type_snap",
            Some(json!(m0.snapshot_id)),
        ),
        (
            "f037",
            "domain_id",
            "foreign_binding",
            Some(json!(other_status.domain_id)),
        ),
        (
            "f037",
            "domain_id",
            "forged_binding",
            Some(json!(flip_last(&m0.domain_id))),
        ),
        ("f039", "takeover_id", "missing", None),
        ("f039", "takeover_id", "null", Some(Value::Null)),
        ("f039", "takeover_id", "wrong_type", Some(json!(1))),
        ("f039", "takeover_id", "wrong_id_type", Some(json!("bad"))),
        (
            "f039",
            "takeover_id",
            "wrong_id_type_src",
            Some(json!(r1.source_id.0)),
        ),
        (
            "f039",
            "takeover_id",
            "wrong_id_type_snap",
            Some(json!(m0.snapshot_id)),
        ),
        (
            "f039",
            "takeover_id",
            "foreign_binding",
            Some(json!(other_status.takeover_id)),
        ),
        (
            "f039",
            "takeover_id",
            "forged_binding",
            Some(json!(flip_last(&m0.takeover_id))),
        ),
    ] {
        let res = manifest_set(ws, &repo, &format!("{row}-{variant}"), field, val);
        assert_eq!(res.err(), Some(Error::Domain), "{row}:{variant}");
    }

    // f038 restore_epoch & f040 schema_version: bad shapes refused with
    // Domain; in-range values decode, only the snapshot's value opens.
    for (row, field, variant, val) in [
        ("f038", "restore_epoch", "missing", None),
        ("f038", "restore_epoch", "null", Some(Value::Null)),
        ("f038", "restore_epoch", "wrong_type", Some(json!("0"))),
        ("f038", "restore_epoch", "below_min", Some(json!(-1))),
        ("f038", "restore_epoch", "fraction", Some(json!(1.5))),
        ("f040", "schema_version", "missing", None),
        ("f040", "schema_version", "null", Some(Value::Null)),
        ("f040", "schema_version", "wrong_type", Some(json!("1"))),
        ("f040", "schema_version", "below_min", Some(json!(0))),
        (
            "f040",
            "schema_version",
            "overflow",
            Some(json!(u64::from(u32::MAX) + 1)),
        ),
        ("f040", "schema_version", "fraction", Some(json!(1.5))),
        ("f040", "schema_version", "negative", Some(json!(-1))),
        (
            "f040",
            "schema_version",
            "incompatible_binding",
            Some(json!(BK_SCHEMA + 1)),
        ),
    ] {
        let res = manifest_set(ws, &repo, &format!("{row}-{variant}"), field, val);
        assert_eq!(res.err(), Some(Error::Domain), "{row}:{variant}");
    }
    let res = mutate_backup_manifest(
        ws,
        &repo,
        "f038-overflow",
        Some(U64_OVERFLOW_DEC),
        |m, _| {
            m.insert("restore_epoch".into(), json!(RAW_SENTINEL));
        },
    );
    assert_eq!(res.err(), Some(Error::Domain), "f038:overflow");
    for (variant, n) in [
        ("min", 0u64),
        ("min_plus_one", 1u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
        ("incompatible_binding", 3u64),
    ] {
        let dec: Manifest = decoded(&base_m, "restore_epoch", json!(n));
        assert_eq!(dec.restore_epoch, n);
        let res = manifest_set(
            ws,
            &repo,
            &format!("f038-{variant}"),
            "restore_epoch",
            Some(json!(n)),
        );
        assert_eq!(res.is_ok(), n == 0, "f038:{variant}");
    }
    // v3: supported carries the writable backup schema, the only value that
    // opens; min (1), min_plus_one (2, former v2), and interior (42) decode
    // but are refused.
    for (variant, v) in [
        ("min", 1u32),
        ("min_plus_one", 2u32),
        ("supported", BK_SCHEMA),
        ("interior", 42u32),
        ("max_minus_one", u32::MAX - 1),
        ("max", u32::MAX),
    ] {
        let dec: Manifest = decoded(&base_m, "schema_version", json!(v));
        assert_eq!(dec.schema_version, v);
        let res = manifest_set(
            ws,
            &repo,
            &format!("f040-{variant}"),
            "schema_version",
            Some(json!(v)),
        );
        assert_eq!(res.is_ok(), v == BK_SCHEMA, "f040:{variant}");
    }

    // f041 database_digest
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
        ("wrong_length", Some(json!("abcd"))),
        ("wrong_digest", Some(json!(flip_last(&m0.database_digest)))),
    ] {
        let res = manifest_set(
            ws,
            &repo,
            &format!("f041-{variant}"),
            "database_digest",
            val,
        );
        assert!(res.is_err(), "f041:{variant}");
    }

    // f042 tx_head & f043 event_head
    check_manifest_head(ws, &repo, "f042", "tx_head", m0.tx_head);
    check_manifest_head(ws, &repo, "f043", "event_head", m0.event_head);

    // f044 settings, f045 objects, f047 complete: refused with Domain.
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
    for (row, field, variant, val) in [
        ("f044", "settings", "missing", None),
        ("f044", "settings", "null", Some(Value::Null)),
        ("f044", "settings", "wrong_type", Some(json!(1))),
        ("f044", "settings", "wrong_ref_type", Some(json!("WAL"))),
        (
            "f044",
            "settings",
            "cross_domain",
            Some(json!("fixture/WAL/FULL/FK")),
        ),
        ("f044", "settings", "missing_ref", Some(json!(""))),
        (
            "f044",
            "settings",
            "wrong_version_for_fixed_ref",
            Some(json!("normal/DELETE/FULL/FK")),
        ),
        ("f045", "objects", "missing", None),
        ("f045", "objects", "null", Some(Value::Null)),
        ("f045", "objects", "wrong_type", Some(json!("[]"))),
        ("f045", "objects", "bad_element", Some(json!([123]))),
        (
            "f045",
            "objects",
            "cross_domain_member",
            Some(json!([other_obj])),
        ),
        (
            "f045",
            "objects",
            "dangling_member",
            Some(json!([dangling_obj])),
        ),
        ("f047", "complete", "missing", None),
        ("f047", "complete", "null", Some(Value::Null)),
        ("f047", "complete", "wrong_type", Some(json!("true"))),
        // complete=false with missing=[]
        (
            "f047",
            "complete",
            "opposite_inconsistent",
            Some(json!(false)),
        ),
    ] {
        let res = manifest_set(ws, &repo, &format!("{row}-{variant}"), field, val);
        assert_eq!(res.err(), Some(Error::Domain), "{row}:{variant}");
    }

    // f046 missing & f047 complete. Real partial backup: physically remove the
    // attachment object, declare its digest in missing[], complete=false.
    let att_digest = sha(b"att1");
    let partial_bk = mutate_backup_manifest(ws, &repo, "f046-partial-valid", None, |m, snap| {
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

    // nonempty_complete: missing=[att_digest] with complete=true must be rejected.
    let res_nc = mutate_backup_manifest(ws, &repo, "f046-nonempty-complete", None, |m, snap| {
        fs::remove_file(snap.join("objects").join(&att_digest)).unwrap();
        m.insert("missing".into(), json!([att_digest]));
        m.insert("complete".into(), json!(true));
    });
    assert_eq!(res_nc.err(), Some(Error::Domain), "f046:nonempty_complete");

    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("[]"))),
        ("bad_element", Some(json!([123]))),
        ("cross_domain_member", Some(json!([sha(b"other")]))),
        ("dangling_member", Some(json!([flip_last(&att_digest)]))),
    ] {
        let res = mutate_backup_manifest(ws, &repo, &format!("f046-{variant}"), None, |m, _| {
            set_field(m, "missing", val);
            if matches!(variant, "cross_domain_member" | "dangling_member") {
                m.insert("complete".into(), json!(false));
            }
        });
        assert!(res.is_err(), "f046:{variant}");
    }
    assert!(Backup::open(&repo).is_ok(), "original repo untouched");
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
