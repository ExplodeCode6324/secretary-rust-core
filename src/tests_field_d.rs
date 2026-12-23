//! WP04-fields F4 matrix: f125–f144 (Append, Withdraw, List, Read, Snapshot, Sync)
//! plus executable Input & Call storage identity tests (`src/log/original.rs`).
//!
//! Separate accounting for constraints / unavailable branches (never marked PASS):
//! - `f127` (`Append.sources`, 5 negative/empty rows): production creates one
//!   immutable text source per `Entry` (+ optional attachment on `p.append`);
//!   no independent caller-supplied `sources: [Source]` parameter exists.
//! - `f141` (`Snapshot.watermark`, 4 input-watermark rows): `Handle::snapshot`
//!   (`src/log/sync.rs:48`) takes only `&Filter` and issues a fresh watermark;
//!   it has no previous-watermark input parameter.
//! - `f144` (`Sync.watermark`, `missing`/`null`/`wrong_type`): `Handle::sync`
//!   (`src/log/sync.rs:53`) requires mandatory `watermark: &str`; empty `""` is
//!   rejected with `ResyncRequired` (initial load must use `snapshot`).
//! - Typed Rust call parameters (`&Binding`, `&[Entry]`, `&SourceId`, `&str`,
//!   `usize`, `&Filter`, `Option<&str>`, `&Handle`) reject omitted arguments and
//!   `null`/`wrong_type`/`overflow`/`fraction`/`negative`/`malformed_utf8` at
//!   compile time; signed opaque `Manifest` tokens cannot carry an injectable
//!   missing ref or wrong fixed revision without forging the server MAC;
//!   `Handle::snapshot`/`Handle::sync` derive `subject` from `&self` rather
//!   than a caller-supplied `Ref`. All such rows are accounted separately in
//!   `F4_CONSTRAINTS` with adjacent runtime controls and never reported as
//!   passing CSV variants.

use crate::log::{
    Author, CallId, Entry, Filter, InputId, InputRef, ListPage, MAX_PAGE, Manifest, ManifestItem,
    ManifestScope, Snapshot, Span, Stream, SyncBatch, verify_pages,
};
use crate::{Backup, Binding, Credentials, Error, Handle, Receipt, SourceId, Status, Store, probe};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const TEXT: &str = "wp04-f4 payload alpha-beta-gamma 0123456789";
const UTF8_TEXT: &str = "abc中def"; // 'a'(0) 'b'(1) 'c'(2) '中'(3..6) 'd'(6) 'e'(7) 'f'(8), len=9
const REQ_BYTES: &[u8] = b"\x00\xffwp04-synthetic-call-request\xfe\x01{\"op\":\"logical\"}";
const REQ_ALT: &[u8] = b"\x00\xffwp04-synthetic-call-request-alt\xfe\x02";
const BEFORE: &str = "before_commit";
const AFTER: &str = "after_commit_before_receipt";
const HIT_PREFIX: &str = "WP04-F4-HIT ";

/// Reproducible accounting of unavailable / compile-time-constrained F4 rows
/// (65 rows out of 134 total F4 rows; remaining 69 rows are live CSV-named tests).
/// Columns: (row, variants, kind, source, nearest_control, unproved_scope).
#[allow(dead_code)]
const F4_CONSTRAINTS: &[(&str, &str, &str, &str, &str, &str)] = &[
    (
        "f125",
        "missing,null,wrong_type",
        "TYPED_RUST_PARAM",
        "src/application.rs (Handle::append_bound(&Binding, key:&str, text:&str, Option<&[u8]>))",
        "f125_constraint_typed_command_controls: single-field Binding omission + empty key Invalid + empty domain_id Denied",
        "untyped wire Append.command envelope omitting or mistyping command object",
    ),
    (
        "f126",
        "missing,null,wrong_type",
        "TYPED_RUST_PARAM",
        "src/log.rs (Store::append_events(&str, &str, &[Entry]))",
        "f126_constraint_typed_events_param: append_events(&[]) Invalid + empty key Invalid + single-field Entry serde omission",
        "untyped wire Append.events parameter omitting or mistyping events slice",
    ),
    (
        "f127",
        "missing,null,wrong_type,empty,bad_element",
        "UNAVAILABLE",
        "src/log.rs (Batch::decide creates 1 text Object per Entry; no sources arg)",
        "f127 valid + f127_constraint_no_independent_external_source_list",
        "independent caller-supplied Append.sources array",
    ),
    (
        "f128",
        "missing,null,wrong_type",
        "TYPED_RUST_PARAM",
        "src/log.rs (Handle::withdraw(&str, &SourceId, u64, &str))",
        "f128_constraint_typed_withdraw_command_controls: empty key Invalid + rev=0 Invalid + unauthorized p/q Denied",
        "untyped wire Withdraw.command envelope omitting or mistyping command object",
    ),
    (
        "f129",
        "missing",
        "TYPED_RUST_PARAM",
        "src/log.rs (Handle::withdraw mandatory source: &SourceId)",
        "f129_constraint_typed_source_id_controls: empty SourceId(\"\") Denied + valid withdraw recovery",
        "omitting source_id parameter on untyped wire withdraw call",
    ),
    (
        "f130",
        "missing,null,wrong_type,malformed_utf8",
        "TYPED_RUST_PARAM",
        "src/log.rs (Handle::withdraw mandatory reason: &str UTF-8 invariant)",
        "f130_constraint_typed_reason_controls: empty/blank reason Invalid + reason intent Conflict",
        "omitted reason, non-string JSON, or non-UTF8 bytes for reason",
    ),
    (
        "f132",
        "missing_ref,wrong_version_for_fixed_ref",
        "SIGNED_OPAQUE_TOKEN",
        "src/log/paging.rs (Manifest { token } HMAC-signed Selection; freeze_ordered checks source visibility & rev==1)",
        "f132_constraint_manifest_ref_and_version_controls: revoked member Denied, freeze_ordered absent source Denied & rev=2 ResyncRequired, stale grant_revision ResyncRequired, tampered token ResyncRequired",
        "injecting a validly signed Manifest referencing a missing source or wrong fixed content revision directly into list_query",
    ),
    (
        "f133",
        "missing,null,wrong_type,overflow,fraction,negative",
        "TYPED_RUST_PARAM",
        "src/log/paging.rs (Handle::list_query limit: usize)",
        "live limit 0 => Invalid; 1, 2, 16, usize::MAX-1, usize::MAX => Ok",
        "untyped JSON omitted/numeric/non-numeric limit",
    ),
    (
        "f134,f138",
        "null,wrong_type",
        "TYPED_RUST_PARAM",
        "src/log/paging.rs (cursor: Option<&str>)",
        "live None, valid token, tampered token, foreign principal token",
        "non-string JSON cursor payload",
    ),
    (
        "f135",
        "missing",
        "TYPED_RUST_PARAM",
        "src/log/paging.rs (Handle::read_cursor mandatory source: &SourceId)",
        "f135_constraint_typed_source_id_controls: empty SourceId(\"\") Denied + valid read recovery",
        "omitting source_id parameter on untyped wire read call",
    ),
    (
        "f136",
        "missing,null,wrong_type,below_min,overflow,fraction",
        "TYPED_RUST_PARAM",
        "src/log/paging.rs (Handle::read_cursor offset: usize)",
        "live offset 0, 1, interior, mid-UTF8 => Range, len => empty done, len+1/MAX => Range",
        "omitted/negative/fractional/non-integer JSON offset",
    ),
    (
        "f137",
        "missing,null,wrong_type,fraction,negative",
        "TYPED_RUST_PARAM",
        "src/log/paging.rs (Handle::read_cursor max: usize, 1..=MAX_PAGE)",
        "live max 0 => Invalid, 1..=MAX_PAGE, MAX_PAGE+1 => Invalid, Capacity(3)",
        "omitted/fractional/negative/non-integer JSON max_bytes",
    ),
    (
        "f139",
        "missing,null,wrong_type,wrong_ref_type,cross_domain,missing_ref,wrong_version_for_fixed_ref",
        "AUTHENTICATED_HANDLE_SUBJECT",
        "src/log/sync.rs:48 (Handle::snapshot(&self, &Filter) derives subject from authenticated &self bound to Store)",
        "f139_f142_constraint_authenticated_handle_subject_controls: q/g/w Denied, foreign/unknown credential authenticate Denied, other domain isolated empty snapshot",
        "caller-supplied subject Ref parameter on snapshot (untyped, wrong ref type, cross-domain, missing, or stale version)",
    ),
    (
        "f140,f143",
        "missing",
        "TYPED_RUST_PARAM",
        "src/log/sync.rs (Handle::snapshot / Handle::sync mandatory filter: &Filter)",
        "f140_f143_constraint_typed_filter_controls: Filter::default() live snapshot/sync + empty JSON decode failure separated",
        "omitting filter parameter on untyped wire snapshot/sync call",
    ),
    (
        "f141",
        "valid,null,wrong_type,other_view",
        "UNAVAILABLE",
        "src/log/sync.rs:48 (Handle::snapshot(&self, &Filter) has no watermark arg)",
        "f141 missing + f141_constraint_snapshot_has_no_input_watermark",
        "snapshot taking a previous watermark parameter",
    ),
    (
        "f142",
        "missing,null,wrong_type,wrong_ref_type,missing_ref,wrong_version_for_fixed_ref",
        "AUTHENTICATED_HANDLE_SUBJECT",
        "src/log/sync.rs:53 (Handle::sync(&self, &Filter, watermark:&str, usize) derives subject from authenticated &self)",
        "f139_f142_constraint_authenticated_handle_subject_controls + f142 cross_domain watermark ResyncRequired",
        "caller-supplied subject Ref parameter on sync (untyped, wrong ref type, missing, or stale version)",
    ),
    (
        "f144",
        "missing,null,wrong_type",
        "TYPED_MANDATORY",
        "src/log/sync.rs:53 (Handle::sync(&self, &Filter, watermark: &str, usize))",
        "f144_constraint_sync_watermark_mandatory: empty \"\" => ResyncRequired; fresh snapshot required first",
        "optional/omitted/non-string watermark mode on sync",
    ),
];

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn tamper(s: &str) -> String {
    let mut out = s.to_owned();
    let ch = out.pop().expect("non-empty");
    out.push(if ch == '0' { '1' } else { '0' });
    out
}

fn workspace() -> tempfile::TempDir {
    let mut b = tempfile::Builder::new();
    b.prefix("wp04-f4-");
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => b.tempdir_in(root),
        None => b.tempdir(),
    }
    .expect("disposable test directory")
}

/// Persists sanitized JSONL evidence (never credentials or raw secret bytes)
/// under `WP04_EVIDENCE_DIR/tests_field_d.jsonl` (mode 0600) when
/// `WP04_EVIDENCE_DIR` is an absolute path, and prints to stderr.
fn emit_evidence(n: &str, kind: &str, data: Value) {
    let line = json!({ "test": n, "kind": kind, "data": data }).to_string();
    eprintln!("{line}");
    if let Some(dir) = std::env::var_os("WP04_EVIDENCE_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        let _ = fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir);
        if let Ok(mut f) = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(dir.join("tests_field_d.jsonl"))
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

struct Env {
    store: Store,
    creds: Credentials,
    root: PathBuf,
    _ws: tempfile::TempDir,
}

impl Env {
    fn new(label: &str) -> Self {
        let ws = workspace();
        let root = ws.path().join(label);
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&root)
            .expect("domain dir");
        let (store, creds) = Store::create(&root).expect("create domain");
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(root.with_extension("creds.json"))
            .and_then(|mut f| f.write_all(&serde_json::to_vec(&creds).unwrap()))
            .expect("creds file");
        Self {
            store,
            creds,
            root,
            _ws: ws,
        }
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
    fn status(&self) -> Status {
        self.store.status().unwrap()
    }
    fn withdrawer_for(&self, src: &SourceId) -> (String, Handle<'_>) {
        let tok = self.g().issue_withdrawer().unwrap();
        self.g().set_withdraw(&tok, src, true).unwrap();
        let w = self.store.authenticate(&tok).unwrap();
        (tok, w)
    }
    fn reopen(self) -> Self {
        let Self {
            store,
            creds,
            root,
            _ws,
        } = self;
        drop(store);
        let store = Store::open(&root).expect("cold reopen");
        Self {
            store,
            creds,
            root,
            _ws,
        }
    }
}

fn assert_progress(n: &str, e: &Env, key: &str) {
    let before = e.status();
    let r = e
        .p()
        .append(key, "unrelated progress after refusal", None)
        .unwrap();
    let after = e.status();
    assert_eq!(after.tx_head, before.tx_head + 1, "{n}: unrelated tx_head");
    assert_eq!(
        after.event_head,
        before.event_head + 1,
        "{n}: unrelated event_head"
    );
    assert_eq!(
        e.p().receipt(key).unwrap(),
        Some(r),
        "{n}: unrelated receipt"
    );
}

fn collect_list(
    h: &Handle<'_>,
    filter: Option<&Filter>,
    manifest: Option<&Manifest>,
    limit: usize,
) -> Result<Vec<ListPage>, Error> {
    let mut pages = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = h.list_query(filter, manifest, limit, cursor.as_deref())?;
        assert!(pages.len() < 4096, "list pagination did not terminate");
        cursor = page.next.clone();
        pages.push(page);
        if cursor.is_none() {
            return Ok(pages);
        }
    }
}

macro_rules! cases {
    ($driver:ident: $($name:ident ($($arg:literal),*);)+) => {$(
        #[test]
        fn $name() {
            $driver(stringify!($name) $(, $arg)*)
        }
    )+};
}

// ============================================================================
// f125–f127: Append
// ============================================================================

#[test]
fn t01_04_tx_cut_f125_append_valid_none_c_normal_wp04() {
    let e = Env::new("f125-valid");
    let p = e.p();
    let bind = p.binding().unwrap();
    let before = e.status();
    let r = p.append_bound(&bind, "f125-k", TEXT, None).unwrap();
    assert_eq!(
        p.verify_receipt("f125-k", &r),
        Ok(()),
        "f125 valid: verified receipt"
    );
    assert_eq!(
        e.status().tx_head,
        before.tx_head + 1,
        "f125 valid: tx_head"
    );
    assert_eq!(
        p.read(&r.source_id, 0, TEXT.len()).unwrap().bytes,
        TEXT.as_bytes()
    );
}

#[test]
fn f125_constraint_typed_command_controls() {
    // Accounts for f125 missing/null/wrong_type: Handle::append_bound takes
    // typed (&Binding, &str, &str, Option<&[u8]>); no untyped wire envelope exists.
    // Nearest controls: empty key, mismatched Binding field, single-field Binding JSON omission.
    let e = Env::new("f125-constraint");
    let p = e.p();
    let bind = p.binding().unwrap();
    let before = e.status();

    assert_eq!(
        p.append_bound(&bind, "", TEXT, None),
        Err(Error::Invalid),
        "empty key rejected"
    );
    let mut bad_bind = bind.clone();
    bad_bind.domain_id.clear();
    assert_eq!(
        p.append_bound(&bad_bind, "f125-bad", TEXT, None),
        Err(Error::Denied),
        "empty domain_id denied"
    );

    // Single-field omission on real serialized Binding (not `{}`).
    let raw_bind = serde_json::to_value(&bind).unwrap();
    for field in ["principal", "domain_id", "restore_epoch", "takeover_id"] {
        let mut obj: Map<String, Value> = raw_bind.as_object().unwrap().clone();
        obj.remove(field);
        assert!(
            serde_json::from_value::<Binding>(Value::Object(obj)).is_err(),
            "Binding missing `{field}` must fail decode"
        );
    }
    assert!(
        serde_json::from_str::<Binding>("null").is_err(),
        "null Binding"
    );
    assert!(
        serde_json::from_str::<Binding>("42").is_err(),
        "wrong_type Binding"
    );

    assert_eq!(e.status(), before, "no side effect after refusals");
    let r = p.append_bound(&bind, "f125-bad", TEXT, None).unwrap();
    assert_eq!(
        p.read(&r.source_id, 0, TEXT.len()).unwrap().bytes,
        TEXT.as_bytes()
    );
    assert_progress("f125-constraint", &e, "f125-next");
}

fn f126_append_events(n: &str, variant: &str) {
    let e = Env::new("f126");
    let before = e.status();
    match variant {
        "valid" => {
            let entries = [Entry::main("e1"), Entry::main("e2")];
            let r = e
                .store
                .append_events(&e.creds.p, "f126-k", &entries)
                .unwrap();
            assert_eq!(r.subjects.len(), 2, "{n}: 1 subject per Entry");
            assert_eq!(
                e.status().tx_head,
                before.tx_head + 1,
                "{n}: 1 tx for batch"
            );
            assert_eq!(
                e.status().event_head,
                before.event_head + 2,
                "{n}: 2 events"
            );
            assert_eq!(
                e.p().verify_receipt("f126-k", &r),
                Ok(()),
                "{n}: receipt verified"
            );
        }
        "empty" => {
            assert_eq!(
                e.store.append_events(&e.creds.p, "f126-empty", &[]),
                Err(Error::Invalid),
                "{n}: empty batch rejected"
            );
            assert_eq!(e.status(), before, "{n}");
            let r = e
                .store
                .append_events(&e.creds.p, "f126-empty", &[Entry::main("ok")])
                .unwrap();
            assert_eq!(e.p().read(&r.source_id, 0, 16).unwrap().bytes, b"ok");
            assert_progress(n, &e, "f126-next");
        }
        "bad_element" => {
            let bad_empty_text = [Entry::main("")];
            assert_eq!(
                e.store
                    .append_events(&e.creds.p, "f126-b1", &bad_empty_text),
                Err(Error::Invalid),
                "{n}: empty text"
            );
            let bad_cause = [Entry {
                causes: vec![0],
                ..Entry::main("x")
            }];
            assert_eq!(
                e.store.append_events(&e.creds.p, "f126-b2", &bad_cause),
                Err(Error::Invalid),
                "{n}: zero cause"
            );
            let bad_dup_cause = [Entry {
                causes: vec![1, 1],
                ..Entry::main("x")
            }];
            assert_eq!(
                e.store.append_events(&e.creds.p, "f126-b3", &bad_dup_cause),
                Err(Error::Invalid),
                "{n}: duplicate cause"
            );
            let bad_span = [Entry {
                dependencies: vec![Span {
                    source: SourceId("00000000-0000-4000-8000-000000000001".into()),
                    rev: 1,
                    start: 4,
                    end: 4,
                }],
                ..Entry::main("x")
            }];
            assert_eq!(
                e.store.append_events(&e.creds.p, "f126-b4", &bad_span),
                Err(Error::Invalid),
                "{n}: empty span"
            );
            assert!(
                serde_json::from_str::<Vec<Entry>>("[{\"unknown\":1}]").is_err(),
                "{n}: unknown Entry field"
            );
            assert_eq!(e.status(), before, "{n}: no state change");
            let r = e
                .store
                .append_events(&e.creds.p, "f126-b1", &[Entry::main("recovered")])
                .unwrap();
            assert_eq!(e.p().read(&r.source_id, 0, 16).unwrap().bytes, b"recovered");
            assert_progress(n, &e, "f126-next");
        }
        other => unreachable!("{other}"),
    }
}

cases! { f126_append_events:
    t01_04_tx_cut_f126_append_valid_none_c_normal_wp04("valid");
    t01_04_tx_cut_f126_append_empty_none_c_normal_wp04("empty");
    t01_04_tx_cut_f126_append_bad_element_none_c_normal_wp04("bad_element");
}

#[test]
fn f126_constraint_typed_events_param() {
    // Accounts for f126 missing/null/wrong_type: Store::append_events takes mandatory `&[Entry]`.
    // Nearest controls: empty slice (`&[]`), empty key, and single-field Entry serde omission.
    let e = Env::new("f126-constraint");
    let before = e.status();
    assert_eq!(
        e.store.append_events(&e.creds.p, "", &[Entry::main("x")]),
        Err(Error::Invalid),
        "empty key"
    );
    assert_eq!(
        e.store.append_events(&e.creds.p, "f126-c-empty", &[]),
        Err(Error::Invalid),
        "empty slice"
    );

    let raw_entry = serde_json::to_value(Entry::main("e1")).unwrap();
    for field in ["text", "stream", "author", "dependencies", "causes"] {
        let mut obj: Map<String, Value> = raw_entry.as_object().unwrap().clone();
        obj.remove(field);
        assert!(
            serde_json::from_value::<Entry>(Value::Object(obj)).is_err(),
            "Entry missing `{field}` must fail decode"
        );
    }
    assert!(
        serde_json::from_str::<Vec<Entry>>("null").is_err(),
        "null Vec<Entry>"
    );
    assert!(
        serde_json::from_str::<Vec<Entry>>("123").is_err(),
        "wrong_type Vec<Entry>"
    );

    assert_eq!(e.status(), before, "unchanged after refusals");
    let r = e
        .store
        .append_events(&e.creds.p, "f126-c-ok", &[Entry::main("ok")])
        .unwrap();
    assert_eq!(e.p().read(&r.source_id, 0, 16).unwrap().bytes, b"ok");
    assert_progress("f126-constraint", &e, "f126-c-next");
}

#[test]
fn t01_04_tx_cut_f127_append_valid_none_c_normal_wp04() {
    let e = Env::new("f127");
    let r = e.p().append("f127-single", TEXT, Some(b"bin")).unwrap();
    assert_eq!(
        r.subjects.len(),
        1,
        "f127 valid: single append creates 1 source"
    );
    assert_eq!(
        e.p().attachment(&r.source_id).unwrap(),
        b"bin",
        "f127 valid: attachment readable"
    );
    let rb = e
        .store
        .append_events(
            &e.creds.p,
            "f127-batch",
            &[Entry::main("a"), Entry::main("b")],
        )
        .unwrap();
    assert_eq!(rb.subjects.len(), 2, "f127 valid: 1 source per Entry");
    assert_ne!(
        rb.subjects[0], rb.subjects[1],
        "f127 valid: distinct sources"
    );
}

#[test]
fn f127_constraint_no_independent_external_source_list() {
    // Accounts for f127 missing/null/wrong_type/empty/bad_element:
    // Store::append_events has no independent sources parameter; every Entry produces exactly 1 text source.
    let e = Env::new("f127-constraint");
    let r = e
        .store
        .append_events(&e.creds.p, "f127-c", &[Entry::main("only")])
        .unwrap();
    assert_eq!(r.subjects, vec![r.source_id.clone()]);
}

// ============================================================================
// f128–f130: Withdraw
// ============================================================================

#[test]
fn t06_05_policy_each_page_f128_withdraw_valid_none_c_normal_wp04() {
    let e = Env::new("f128-valid");
    let s = e.p().append("f128-src", TEXT, None).unwrap().source_id;
    let (_tok, w) = e.withdrawer_for(&s);
    let before = e.status();

    let wr = w.withdraw("f128-w", &s, 1, "valid reason").unwrap();
    assert_eq!(
        w.withdraw_receipt("f128-w").unwrap(),
        Some(wr),
        "f128 valid: withdraw receipt"
    );
    assert_eq!(
        e.status().visibility_epoch,
        before.visibility_epoch + 1,
        "f128 valid: visibility_epoch +1"
    );

    // Separate contract checks:
    // 1. Original read fails visibility/dependency closure with Denied (WP04-B b10).
    assert_eq!(
        e.p().read(&s, 0, 16),
        Err(Error::Denied),
        "f128 valid: withdrawn original read is Denied"
    );
    // 2. Owner's direct old receipt lookup reports terminal Withdrawn (src/sqlite.rs:549-554).
    assert_eq!(
        e.p().receipt("f128-src"),
        Err(Error::Withdrawn),
        "f128 valid: direct withdrawn receipt is Withdrawn"
    );
    // 3. List omits withdrawn source (no leak) and repeat withdraw is terminal Withdrawn.
    assert!(
        e.p()
            .list(&Filter::default(), 16, None)
            .unwrap()
            .members
            .is_empty(),
        "f128 valid: hidden from list"
    );
    assert_eq!(
        w.withdraw("f128-w2", &s, 2, "repeat"),
        Err(Error::Withdrawn),
        "f128 valid: repeat withdraw terminal"
    );
    assert_progress("f128-valid", &e, "f128-valid-next");
}

#[test]
fn f128_constraint_typed_withdraw_command_controls() {
    // Accounts for f128 missing/null/wrong_type: Handle::withdraw takes typed
    // (&str, &SourceId, u64, &str); no untyped wire withdraw envelope exists.
    let e = Env::new("f128-constraint");
    let s = e.p().append("f128-src", TEXT, None).unwrap().source_id;
    let (_tok, w) = e.withdrawer_for(&s);
    let before = e.status();

    assert_eq!(
        w.withdraw("", &s, 1, "reason"),
        Err(Error::Invalid),
        "empty key"
    );
    assert_eq!(
        w.withdraw("f128-rev0", &s, 0, "reason"),
        Err(Error::Invalid),
        "rev 0"
    );
    assert_eq!(
        e.p().withdraw("f128-p", &s, 1, "reason"),
        Err(Error::Denied),
        "owner cannot withdraw"
    );
    assert_eq!(
        e.q().withdraw("f128-q", &s, 1, "reason"),
        Err(Error::Denied),
        "q cannot withdraw"
    );
    assert_eq!(e.status(), before, "unchanged after refusals");
    assert_eq!(
        e.p().read(&s, 0, TEXT.len()).unwrap().bytes,
        TEXT.as_bytes(),
        "original intact"
    );

    let wr = w.withdraw("f128-recover", &s, 1, "valid").unwrap();
    assert_eq!(wr.source_id, s);
    assert_progress("f128-constraint", &e, "f128-next");
}

fn f129_withdraw_source_id(n: &str, variant: &str) {
    let e = Env::new("f129");
    let r = e.p().append("f129-src", TEXT, None).unwrap();
    let s = r.source_id.clone();
    let (_tok, w) = e.withdrawer_for(&s);
    let before = e.status();
    match variant {
        "valid" => {
            let wr = w.withdraw("f129-w", &s, 1, "ok").unwrap();
            assert_eq!(wr.source_id, s, "{n}");
            assert_eq!(
                e.p().read(&s, 0, 16),
                Err(Error::Denied),
                "{n}: withdrawn read Denied"
            );
            assert_eq!(
                e.p().receipt("f129-src"),
                Err(Error::Withdrawn),
                "{n}: direct receipt Withdrawn"
            );
            assert_progress(n, &e, "f129-valid-next");
            return;
        }
        "null" => {
            assert!(
                serde_json::from_str::<SourceId>("null").is_err(),
                "{n}: null SourceId"
            );
        }
        "wrong_type" => {
            assert!(
                serde_json::from_str::<SourceId>("12345").is_err(),
                "{n}: numeric SourceId"
            );
        }
        "wrong_id_type" => {
            // Valid values of other real identity types in the same domain (not malformed strings).
            let m = e
                .p()
                .list(&Filter::default(), 8, None)
                .unwrap()
                .members
                .remove(0);
            let bp = e.p().binding().unwrap();
            let other_ids = [
                ("domain_id", before.domain_id.as_str()),
                ("takeover_id", before.takeover_id.as_str()),
                ("principal", bp.principal.as_str()),
                ("session", m.session.as_str()),
                ("correlation", m.correlation.as_str()),
            ];
            for (kind, id) in other_ids {
                assert_eq!(
                    w.withdraw(
                        &format!("f129-wrong-{kind}"),
                        &SourceId(id.to_owned()),
                        1,
                        "ok"
                    ),
                    Err(Error::Denied),
                    "{n}: {kind} must not authorize withdrawal as SourceId"
                );
            }
        }
        "foreign_binding" => {
            let other = Env::new("f129-other");
            let alien = other.p().append("f129-a", TEXT, None).unwrap().source_id;
            assert_eq!(
                w.withdraw("f129-alien", &alien, 1, "ok"),
                Err(Error::Denied),
                "{n}: foreign source denied"
            );
            let s2 = e
                .p()
                .append("f129-ungranted", TEXT, None)
                .unwrap()
                .source_id;
            assert_eq!(
                w.withdraw("f129-ungr", &s2, 1, "ok"),
                Err(Error::Denied),
                "{n}: ungranted local source denied"
            );
            assert_eq!(
                e.p().read(&s, 0, TEXT.len()).unwrap().bytes,
                TEXT.as_bytes(),
                "{n}: original untouched"
            );
            let wr = w.withdraw("f129-recover", &s, 1, "ok").unwrap();
            assert_eq!(wr.source_id, s, "{n}: intact control succeeds");
            assert_progress(n, &e, "f129-next");
            return;
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}: unchanged after refusal");
    assert_eq!(
        e.p().read(&s, 0, TEXT.len()).unwrap().bytes,
        TEXT.as_bytes(),
        "{n}: original readable"
    );
    let wr = w.withdraw("f129-recover", &s, 1, "ok").unwrap();
    assert_eq!(wr.source_id, s, "{n}: intact control succeeds");
    assert_progress(n, &e, "f129-next");
}

cases! { f129_withdraw_source_id:
    t06_05_policy_each_page_f129_withdraw_valid_none_c_normal_wp04("valid");
    t06_05_policy_each_page_f129_withdraw_null_none_c_normal_wp04("null");
    t06_05_policy_each_page_f129_withdraw_wrong_type_none_c_normal_wp04("wrong_type");
    t06_05_policy_each_page_f129_withdraw_wrong_id_type_none_c_normal_wp04("wrong_id_type");
    t06_05_policy_each_page_f129_withdraw_foreign_binding_none_c_normal_wp04("foreign_binding");
}

#[test]
fn f129_constraint_typed_source_id_controls() {
    // Accounts for f129 missing: Handle::withdraw takes mandatory `&SourceId`.
    let e = Env::new("f129-constraint");
    let s = e.p().append("f129-src", TEXT, None).unwrap().source_id;
    let (_tok, w) = e.withdrawer_for(&s);
    let before = e.status();

    assert_eq!(
        w.withdraw("f129-empty", &SourceId(String::new()), 1, "ok"),
        Err(Error::Denied),
        "empty SourceId denied"
    );
    assert_eq!(e.status(), before, "unchanged");
    assert_eq!(
        e.p().read(&s, 0, TEXT.len()).unwrap().bytes,
        TEXT.as_bytes(),
        "original intact"
    );
    assert_eq!(w.withdraw("f129-ok", &s, 1, "ok").unwrap().source_id, s);
    assert_progress("f129-constraint", &e, "f129-c-next");
}

#[test]
fn t06_05_policy_each_page_f130_withdraw_valid_none_c_normal_wp04() {
    let e = Env::new("f130-valid");
    let s = e.p().append("f130-src", TEXT, None).unwrap().source_id;
    let (_tok, w) = e.withdrawer_for(&s);
    let wr = w.withdraw("f130-w", &s, 1, "policy retention").unwrap();
    // Same key + same reason replays; same key + different reason conflicts (reason is in intent).
    assert_eq!(
        w.withdraw("f130-w", &s, 1, "policy retention"),
        Ok(wr),
        "f130 valid: exact replay"
    );
    let after_w = e.status();
    assert_eq!(
        w.withdraw("f130-w", &s, 1, "altered reason"),
        Err(Error::Conflict),
        "f130 valid: reason bound in intent"
    );
    assert_eq!(
        e.status(),
        after_w,
        "f130 valid: conflict leaves state unchanged"
    );
    assert_eq!(
        e.p().read(&s, 0, 16),
        Err(Error::Denied),
        "f130 valid: withdrawn read Denied"
    );
    assert_eq!(
        e.p().receipt("f130-src"),
        Err(Error::Withdrawn),
        "f130 valid: direct receipt Withdrawn"
    );
    assert_progress("f130-valid", &e, "f130-valid-next");
}

#[test]
fn f130_constraint_typed_reason_controls() {
    // Accounts for f130 missing/null/wrong_type/malformed_utf8: Handle::withdraw takes mandatory `reason: &str`.
    let e = Env::new("f130-constraint");
    let s = e.p().append("f130-src", TEXT, None).unwrap().source_id;
    let (_tok, w) = e.withdrawer_for(&s);
    let before = e.status();

    assert_eq!(
        w.withdraw("f130-e1", &s, 1, ""),
        Err(Error::Invalid),
        "empty reason"
    );
    assert_eq!(
        w.withdraw("f130-e2", &s, 1, "   \t\n"),
        Err(Error::Invalid),
        "whitespace reason"
    );
    assert_eq!(e.status(), before, "unchanged after blank reasons");
    assert_eq!(
        e.p().read(&s, 0, TEXT.len()).unwrap().bytes,
        TEXT.as_bytes(),
        "original intact"
    );

    let wr = w.withdraw("f130-e1", &s, 1, "valid reason").unwrap();
    assert_eq!(wr.source_id, s);
    assert_progress("f130-constraint", &e, "f130-next");
}

// ============================================================================
// f131–f134: List
// ============================================================================

fn seed_list_env(label: &str) -> (Env, Vec<Receipt>, Manifest) {
    let e = Env::new(label);
    let mut rs = Vec::new();
    for i in 0..4 {
        rs.push(
            e.p()
                .append(&format!("k-{i}"), &format!("payload-{i}"), None)
                .unwrap(),
        );
    }
    let m = e
        .p()
        .freeze(&Filter::default(), 64, Duration::from_secs(10))
        .unwrap();
    (e, rs, m)
}

fn f131_list_filters(n: &str, variant: &str) {
    let (e, rs, m) = seed_list_env("f131");
    let p = e.p();
    let before = e.status();
    let f = Filter {
        source: Some(rs[1].source_id.clone()),
        ..Filter::default()
    };
    match variant {
        "valid" => {
            let pg = p.list_query(Some(&f), None, 10, None).unwrap();
            assert_eq!(pg.total, 1, "{n}: filtered to 1");
            assert_eq!(pg.members[0].source, rs[1].source_id, "{n}");
            assert_eq!(e.status(), before, "{n}: read-only");
            return;
        }
        "missing" => {
            let pg = p.list_query(None, None, 10, None).unwrap();
            assert_eq!(
                pg.total,
                rs.len(),
                "{n}: None defaults to authorized history"
            );
            assert_eq!(e.status(), before, "{n}: read-only");
            return;
        }
        "null" => {
            assert!(
                serde_json::from_str::<Filter>("null").is_err(),
                "{n}: null Filter"
            );
        }
        "wrong_type" => {
            assert!(
                serde_json::from_str::<Filter>("123").is_err(),
                "{n}: int Filter"
            );
            assert!(
                serde_json::from_str::<Filter>("{\"unknown\":1}").is_err(),
                "{n}: unknown Filter field"
            );
        }
        "both_modes" => {
            assert_eq!(
                p.list_query(Some(&Filter::default()), Some(&m), 10, None),
                Err(Error::Invalid),
                "{n}: filter + manifest both Some must fail Invalid"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}: read-only");
    let ok = p.list_query(Some(&f), None, 10, None).unwrap();
    assert_eq!(ok.total, 1, "{n}: intact filter control succeeds");
    assert_eq!(
        p.read(&rs[0].source_id, 0, 16).unwrap().bytes,
        b"payload-0",
        "{n}: original readable"
    );
    assert_progress(n, &e, "f131-next");
}

cases! { f131_list_filters:
    t06_03_cursor_binding_f131_list_valid_none_c_normal_wp04("valid");
    t06_03_cursor_binding_f131_list_missing_none_c_normal_wp04("missing");
    t06_03_cursor_binding_f131_list_null_none_c_normal_wp04("null");
    t06_03_cursor_binding_f131_list_wrong_type_none_c_normal_wp04("wrong_type");
    t06_03_cursor_binding_f131_list_both_modes_none_c_normal_wp04("both_modes");
}

fn f132_list_manifest(n: &str, variant: &str) {
    let (e, rs, m) = seed_list_env("f132");
    let p = e.p();
    let before = e.status();
    match variant {
        "valid" => {
            let pages = collect_list(&p, None, Some(&m), 2).unwrap();
            assert_eq!(
                p.verify_manifest_pages(&m, &pages),
                Ok(()),
                "{n}: manifest pages verified"
            );
            assert_eq!(
                pages.iter().map(|pg| pg.members.len()).sum::<usize>(),
                rs.len(),
                "{n}"
            );
            assert_eq!(e.status(), before, "{n}: read-only");
            return;
        }
        "missing" => {
            let pages = collect_list(&p, None, None, 2).unwrap();
            assert_eq!(
                verify_pages(&pages),
                Ok(()),
                "{n}: plain list without manifest"
            );
            assert_eq!(e.status(), before, "{n}: read-only");
            return;
        }
        "null" => {
            assert!(
                serde_json::from_str::<Manifest>("null").is_err(),
                "{n}: null Manifest"
            );
        }
        "wrong_type" => {
            assert!(
                serde_json::from_str::<Manifest>("42").is_err(),
                "{n}: int Manifest"
            );
            assert!(
                serde_json::from_str::<Manifest>("{\"token\":1}").is_err(),
                "{n}: bad token type"
            );
        }
        "wrong_ref_type" => {
            // A list cursor token is not a manifest token.
            let pg = p.list(&Filter::default(), 1, None).unwrap();
            let fake = Manifest {
                token: pg.next.unwrap(),
            };
            assert_eq!(
                p.manifest_list(&fake, 2, None),
                Err(Error::ResyncRequired),
                "{n}: cursor as manifest rejected"
            );
        }
        "cross_domain" => {
            let (_other, _, foreign_m) = seed_list_env("f132-other");
            assert_eq!(
                p.manifest_list(&foreign_m, 2, None),
                Err(Error::ResyncRequired),
                "{n}: foreign manifest rejected"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}: read-only");
    let pages = collect_list(&p, None, Some(&m), 2).unwrap();
    assert_eq!(
        p.verify_manifest_pages(&m, &pages),
        Ok(()),
        "{n}: intact manifest control succeeds"
    );
    assert_progress(n, &e, "f132-next");
}

cases! { f132_list_manifest:
    t06_03_cursor_binding_f132_list_valid_none_c_normal_wp04("valid");
    t06_03_cursor_binding_f132_list_missing_none_c_normal_wp04("missing");
    t06_03_cursor_binding_f132_list_null_none_c_normal_wp04("null");
    t06_03_cursor_binding_f132_list_wrong_type_none_c_normal_wp04("wrong_type");
    t06_03_cursor_binding_f132_list_wrong_ref_type_none_c_normal_wp04("wrong_ref_type");
    t06_03_cursor_binding_f132_list_cross_domain_none_c_normal_wp04("cross_domain");
}

#[test]
fn f132_constraint_manifest_ref_and_version_controls() {
    // Accounts for f132 missing_ref & wrong_version_for_fixed_ref:
    // Manifest.token is HMAC-signed over Selection; callers cannot construct a
    // validly signed manifest referencing a missing source or wrong fixed rev.
    // Nearest legal controls tested separately below:
    let (e, rs, m) = seed_list_env("f132-constraint");
    let p = e.p();
    let first = p
        .list(&Filter::default(), 4, None)
        .unwrap()
        .members
        .remove(0);
    let scope = ManifestScope {
        binding: p.binding().unwrap(),
        stream: Stream::Main,
        session: first.session.clone(),
        residency: 1,
    };

    // 1. freeze_ordered rejects absent source ref (Denied) and wrong fixed rev=2 (ResyncRequired).
    let absent_item = ManifestItem {
        event_seq: first.event_seq,
        source: SourceId("00000000-0000-4000-8000-000000000001".into()),
        rev: 1,
        projection: None,
    };
    assert_eq!(
        e.store.freeze_ordered(
            &e.creds.p,
            &scope,
            &scope,
            &[absent_item],
            64,
            Duration::from_secs(10)
        ),
        Err(Error::Denied),
        "freeze_ordered rejects missing source"
    );
    let wrong_rev_item = ManifestItem {
        event_seq: first.event_seq,
        source: first.source.clone(),
        rev: 2,
        projection: None,
    };
    assert_eq!(
        e.store.freeze_ordered(
            &e.creds.p,
            &scope,
            &scope,
            &[wrong_rev_item],
            64,
            Duration::from_secs(10)
        ),
        Err(Error::ResyncRequired),
        "freeze_ordered rejects wrong fixed rev"
    );

    // 2. Tampered manifest token fails MAC gate (ResyncRequired).
    let mut bad = m.clone();
    bad.token = tamper(&bad.token);
    assert_eq!(
        p.manifest_list(&bad, 2, None),
        Err(Error::ResyncRequired),
        "tampered manifest MAC gate"
    );

    // 3. Revoked member fails authorization gate (Denied); after restore, grant_revision
    //    drift on the authentic untampered manifest fails ResyncRequired (stale epoch).
    e.g().set_read(&rs[0].source_id, false).unwrap();
    assert_eq!(
        p.manifest_list(&m, 2, None),
        Err(Error::Denied),
        "revoked member Denied"
    );
    e.g().set_read(&rs[0].source_id, true).unwrap();
    assert_eq!(
        p.manifest_list(&m, 2, None),
        Err(Error::ResyncRequired),
        "authentic manifest at stale grant_revision"
    );

    // 4. Fresh freeze succeeds and unrelated progress works.
    let fresh_m = p
        .freeze(&Filter::default(), 64, Duration::from_secs(10))
        .unwrap();
    let pages = collect_list(&p, None, Some(&fresh_m), 2).unwrap();
    assert_eq!(p.verify_manifest_pages(&fresh_m, &pages), Ok(()));
    assert_progress("f132-constraint", &e, "f132-c-next");
}

fn f133_list_limit(n: &str, variant: &str) {
    let (e, rs, _) = seed_list_env("f133");
    let p = e.p();
    let f = Filter::default();
    let before = e.status();
    match variant {
        "valid" | "interior" => {
            let pg = p.list(&f, 16, None).unwrap();
            assert_eq!(pg.members.len(), rs.len(), "{n}");
            assert!(pg.done && pg.next.is_none(), "{n}");
        }
        "below_min" => {
            assert_eq!(
                p.list(&f, 0, None),
                Err(Error::Invalid),
                "{n}: limit 0 rejected"
            );
            assert_eq!(e.status(), before, "{n}: read-only");
            assert_eq!(
                p.list(&f, 16, None).unwrap().members.len(),
                rs.len(),
                "{n}: intact control"
            );
            assert_progress(n, &e, "f133-next");
            return;
        }
        "min" => {
            let pages = collect_list(&p, Some(&f), None, 1).unwrap();
            assert_eq!(pages.len(), rs.len(), "{n}: limit 1 yields 1 per page");
            assert_eq!(verify_pages(&pages), Ok(()), "{n}");
        }
        "min_plus_one" => {
            let pages = collect_list(&p, Some(&f), None, 2).unwrap();
            assert_eq!(pages.len(), 2, "{n}: 4 items / 2 = 2 pages");
            assert_eq!(verify_pages(&pages), Ok(()), "{n}");
        }
        "max_minus_one" => {
            let pg = p.list(&f, usize::MAX - 1, None).unwrap();
            assert_eq!(pg.members.len(), rs.len(), "{n}: no artificial u16 cap");
        }
        "max" => {
            let pg = p.list(&f, usize::MAX, None).unwrap();
            assert_eq!(pg.members.len(), rs.len(), "{n}: usize::MAX accepted");
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}: read-only");
}

cases! { f133_list_limit:
    t06_03_cursor_binding_f133_list_valid_none_c_normal_wp04("valid");
    t06_03_cursor_binding_f133_list_below_min_none_c_normal_wp04("below_min");
    t06_03_cursor_binding_f133_list_min_none_c_normal_wp04("min");
    t06_03_cursor_binding_f133_list_min_plus_one_none_c_normal_wp04("min_plus_one");
    t06_03_cursor_binding_f133_list_interior_none_c_normal_wp04("interior");
    t06_03_cursor_binding_f133_list_max_minus_one_none_c_normal_wp04("max_minus_one");
    t06_03_cursor_binding_f133_list_max_none_c_normal_wp04("max");
}

fn f134_list_cursor(n: &str, variant: &str) {
    let (e, _rs, _) = seed_list_env("f134");
    let p = e.p();
    let f = Filter::default();
    let p0 = p.list(&f, 2, None).unwrap();
    let tok = p0.next.clone().expect("non-terminal");
    let before = e.status();
    match variant {
        "valid" => {
            let p1 = p.list(&f, 2, Some(&tok)).unwrap();
            assert_eq!(verify_pages(&[p0, p1]), Ok(()), "{n}: valid continuation");
            assert_eq!(e.status(), before, "{n}");
            return;
        }
        "missing" => {
            let fresh = p.list(&f, 2, None).unwrap();
            assert_eq!(fresh.start, 0, "{n}: None starts from 0");
            assert_eq!(e.status(), before, "{n}");
            return;
        }
        "tampered" => {
            assert_eq!(
                p.list(&f, 2, Some(&tamper(&tok))),
                Err(Error::ResyncRequired),
                "{n}: tampered cursor"
            );
            assert_eq!(
                p.list(&f, 2, Some("")),
                Err(Error::ResyncRequired),
                "{n}: empty cursor"
            );
        }
        "foreign_principal" => {
            assert_eq!(
                e.q().list(&f, 2, Some(&tok)),
                Err(Error::Denied),
                "{n}: q denied"
            );
            let (other, _, _) = seed_list_env("f134-other");
            assert_eq!(
                other.p().list(&f, 2, Some(&tok)),
                Err(Error::ResyncRequired),
                "{n}: foreign domain cursor"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
    let p1 = p.list(&f, 2, Some(&tok)).unwrap();
    assert_eq!(
        verify_pages(&[p0, p1]),
        Ok(()),
        "{n}: intact cursor control succeeds"
    );
    assert_progress(n, &e, "f134-next");
}

cases! { f134_list_cursor:
    t06_03_cursor_binding_f134_list_valid_none_c_normal_wp04("valid");
    t06_03_cursor_binding_f134_list_missing_none_c_normal_wp04("missing");
    t06_03_cursor_binding_f134_list_tampered_none_c_normal_wp04("tampered");
    t06_03_cursor_binding_f134_list_foreign_principal_none_c_normal_wp04("foreign_principal");
}

// ============================================================================
// f135–f138: Read
// ============================================================================

fn f135_read_source_id(n: &str, variant: &str) {
    let e = Env::new("f135");
    let p = e.p();
    let s = p.append("f135-k", UTF8_TEXT, None).unwrap().source_id;
    let before = e.status();
    match variant {
        "valid" => {
            let (pg, _) = p.read_cursor(&s, 0, 16, None).unwrap();
            assert_eq!(pg.bytes, UTF8_TEXT.as_bytes(), "{n}");
            assert_eq!(e.status(), before, "{n}");
            return;
        }
        "null" => {
            assert!(serde_json::from_str::<SourceId>("null").is_err(), "{n}");
        }
        "wrong_type" => {
            assert!(serde_json::from_str::<SourceId>("99").is_err(), "{n}");
        }
        "wrong_id_type" => {
            // Valid values of other real identity types in the same domain (not malformed strings).
            let m = p
                .list(&Filter::default(), 8, None)
                .unwrap()
                .members
                .remove(0);
            let bp = p.binding().unwrap();
            let other_ids = [
                ("domain_id", before.domain_id.as_str()),
                ("takeover_id", before.takeover_id.as_str()),
                ("principal", bp.principal.as_str()),
                ("session", m.session.as_str()),
                ("correlation", m.correlation.as_str()),
            ];
            for (kind, id) in other_ids {
                assert_eq!(
                    p.read_cursor(&SourceId(id.to_owned()), 0, 16, None),
                    Err(Error::Denied),
                    "{n}: {kind} must not read as SourceId"
                );
            }
        }
        "foreign_binding" => {
            let other = Env::new("f135-other");
            let alien = other
                .p()
                .append("f135-a", UTF8_TEXT, None)
                .unwrap()
                .source_id;
            assert_eq!(
                p.read_cursor(&alien, 0, 16, None),
                Err(Error::Denied),
                "{n}: foreign source"
            );
            assert_eq!(
                e.q().read_cursor(&s, 0, 16, None),
                Err(Error::Denied),
                "{n}: q denied"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
    assert_eq!(
        p.read_cursor(&s, 0, 16, None).unwrap().0.bytes,
        UTF8_TEXT.as_bytes(),
        "{n}: intact readback"
    );
    assert_progress(n, &e, "f135-next");
}

cases! { f135_read_source_id:
    t06_01_utf8_offsets_f135_read_valid_none_c_normal_wp04("valid");
    t06_01_utf8_offsets_f135_read_null_none_c_normal_wp04("null");
    t06_01_utf8_offsets_f135_read_wrong_type_none_c_normal_wp04("wrong_type");
    t06_01_utf8_offsets_f135_read_wrong_id_type_none_c_normal_wp04("wrong_id_type");
    t06_01_utf8_offsets_f135_read_foreign_binding_none_c_normal_wp04("foreign_binding");
}

#[test]
fn f135_constraint_typed_source_id_controls() {
    // Accounts for f135 missing: Handle::read_cursor takes mandatory `&SourceId`.
    let e = Env::new("f135-constraint");
    let p = e.p();
    let s = p.append("f135-k", UTF8_TEXT, None).unwrap().source_id;
    let before = e.status();

    assert_eq!(
        p.read_cursor(&SourceId(String::new()), 0, 16, None),
        Err(Error::Denied),
        "empty SourceId denied"
    );
    assert_eq!(e.status(), before, "unchanged");
    assert_eq!(
        p.read_cursor(&s, 0, 16, None).unwrap().0.bytes,
        UTF8_TEXT.as_bytes(),
        "intact readback"
    );
    assert_progress("f135-constraint", &e, "f135-c-next");
}

fn f136_read_offset(n: &str, variant: &str) {
    let e = Env::new("f136");
    let p = e.p();
    let s = p.append("f136-k", UTF8_TEXT, None).unwrap().source_id;
    let len = UTF8_TEXT.len(); // 9
    let before = e.status();
    match variant {
        "valid" | "min" => {
            let (pg, _) = p.read_cursor(&s, 0, 3, None).unwrap();
            assert_eq!(
                (pg.start, pg.end, pg.bytes.as_slice()),
                (0, 3, b"abc".as_slice()),
                "{n}"
            );
        }
        "min_plus_one" => {
            let (pg, _) = p.read_cursor(&s, 1, 2, None).unwrap();
            assert_eq!(
                (pg.start, pg.end, pg.bytes.as_slice()),
                (1, 3, b"bc".as_slice()),
                "{n}"
            );
        }
        "interior" => {
            // Offset 3 is '中' (3 bytes); 4 and 5 split UTF-8 and must return Range.
            let (pg, _) = p.read_cursor(&s, 3, 3, None).unwrap();
            assert_eq!(pg.bytes, "中".as_bytes(), "{n}: valid 3-byte boundary");
            assert_eq!(
                p.read_cursor(&s, 4, 3, None),
                Err(Error::Range),
                "{n}: split utf8 @4"
            );
            assert_eq!(
                p.read_cursor(&s, 5, 3, None),
                Err(Error::Range),
                "{n}: split utf8 @5"
            );
            assert_eq!(e.status(), before, "{n}");
            assert_eq!(
                p.read_cursor(&s, 0, 16, None).unwrap().0.bytes,
                UTF8_TEXT.as_bytes(),
                "{n}: intact readback"
            );
            assert_progress(n, &e, "f136-int-next");
            return;
        }
        "max_minus_one" => {
            let (pg, _) = p.read_cursor(&s, len - 1, 3, None).unwrap();
            assert_eq!(
                (pg.start, pg.end, pg.done, pg.bytes.as_slice()),
                (8, 9, true, b"f".as_slice()),
                "{n}"
            );
            let (eof, tok) = p.read_cursor(&s, len, 3, None).unwrap();
            assert!(
                eof.bytes.is_empty() && eof.done && tok.is_none(),
                "{n}: exact end empty terminal"
            );
        }
        "max" => {
            assert_eq!(
                p.read_cursor(&s, len + 1, 3, None),
                Err(Error::Range),
                "{n}: past end"
            );
            assert_eq!(
                p.read_cursor(&s, usize::MAX, 3, None),
                Err(Error::Range),
                "{n}: usize::MAX past end"
            );
            assert_eq!(e.status(), before, "{n}");
            assert_eq!(
                p.read_cursor(&s, 0, 16, None).unwrap().0.bytes,
                UTF8_TEXT.as_bytes(),
                "{n}: intact readback"
            );
            assert_progress(n, &e, "f136-max-next");
            return;
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
}

cases! { f136_read_offset:
    t06_01_utf8_offsets_f136_read_valid_none_c_normal_wp04("valid");
    t06_01_utf8_offsets_f136_read_min_none_c_normal_wp04("min");
    t06_01_utf8_offsets_f136_read_min_plus_one_none_c_normal_wp04("min_plus_one");
    t06_01_utf8_offsets_f136_read_interior_none_c_normal_wp04("interior");
    t06_01_utf8_offsets_f136_read_max_minus_one_none_c_normal_wp04("max_minus_one");
    t06_01_utf8_offsets_f136_read_max_none_c_normal_wp04("max");
}

fn f137_read_max_bytes(n: &str, variant: &str) {
    let e = Env::new("f137");
    let p = e.p();
    let s = p.append("f137-k", UTF8_TEXT, None).unwrap().source_id;
    let before = e.status();
    let mut refused = false;
    match variant {
        "valid" | "interior" => {
            let (pg, _) = p.read_cursor(&s, 0, 256, None).unwrap();
            assert_eq!(pg.bytes, UTF8_TEXT.as_bytes(), "{n}");
        }
        "below_min" => {
            assert_eq!(
                p.read_cursor(&s, 0, 0, None),
                Err(Error::Invalid),
                "{n}: max 0 rejected"
            );
            refused = true;
        }
        "min" => {
            let (pg, _) = p.read_cursor(&s, 0, 1, None).unwrap();
            assert_eq!(pg.bytes, b"a", "{n}: 1 byte ASCII");
            assert_eq!(
                p.read_cursor(&s, 3, 1, None),
                Err(Error::Capacity(3)),
                "{n}: 1 byte on 3-byte char"
            );
            refused = true;
        }
        "min_plus_one" => {
            assert_eq!(
                p.read_cursor(&s, 3, 2, None),
                Err(Error::Capacity(3)),
                "{n}: 2 bytes on 3-byte char"
            );
            refused = true;
        }
        "max_minus_one" => {
            let (pg, _) = p.read_cursor(&s, 0, MAX_PAGE - 1, None).unwrap();
            assert_eq!(pg.bytes, UTF8_TEXT.as_bytes(), "{n}");
        }
        "max" => {
            let (pg, _) = p.read_cursor(&s, 0, MAX_PAGE, None).unwrap();
            assert_eq!(pg.bytes, UTF8_TEXT.as_bytes(), "{n}");
        }
        "overflow" => {
            assert_eq!(
                p.read_cursor(&s, 0, MAX_PAGE + 1, None),
                Err(Error::Invalid),
                "{n}: MAX_PAGE+1 rejected"
            );
            refused = true;
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
    if refused {
        assert_eq!(
            p.read_cursor(&s, 3, 3, None).unwrap().0.bytes,
            "中".as_bytes(),
            "{n}: intact readback"
        );
        assert_progress(n, &e, "f137-next");
    }
}

cases! { f137_read_max_bytes:
    t06_01_utf8_offsets_f137_read_valid_none_c_normal_wp04("valid");
    t06_01_utf8_offsets_f137_read_below_min_none_c_normal_wp04("below_min");
    t06_01_utf8_offsets_f137_read_min_none_c_normal_wp04("min");
    t06_01_utf8_offsets_f137_read_min_plus_one_none_c_normal_wp04("min_plus_one");
    t06_01_utf8_offsets_f137_read_interior_none_c_normal_wp04("interior");
    t06_01_utf8_offsets_f137_read_max_minus_one_none_c_normal_wp04("max_minus_one");
    t06_01_utf8_offsets_f137_read_max_none_c_normal_wp04("max");
    t06_01_utf8_offsets_f137_read_overflow_none_c_normal_wp04("overflow");
}

fn f138_read_cursor(n: &str, variant: &str) {
    let e = Env::new("f138");
    let p = e.p();
    let s = p.append("f138-k", UTF8_TEXT, None).unwrap().source_id;
    let (p0, tok) = p.read_cursor(&s, 0, 3, None).unwrap();
    let tok = tok.expect("needs continuation");
    let next_off = p0.next.unwrap();
    let before = e.status();
    match variant {
        "valid" => {
            let (p1, _) = p.read_cursor(&s, next_off, 3, Some(&tok)).unwrap();
            assert_eq!(p1.bytes, "中".as_bytes(), "{n}: valid continuation");
            // Wrong offset with valid token fails ResyncRequired.
            assert_eq!(
                p.read_cursor(&s, 0, 3, Some(&tok)),
                Err(Error::ResyncRequired),
                "{n}: mismatched offset"
            );
        }
        "missing" => {
            let (pg, _) = p.read_cursor(&s, next_off, 3, None).unwrap();
            assert_eq!(pg.bytes, "中".as_bytes(), "{n}: direct read without cursor");
            assert_eq!(e.status(), before, "{n}");
            return;
        }
        "tampered" => {
            assert_eq!(
                p.read_cursor(&s, next_off, 3, Some(&tamper(&tok))),
                Err(Error::ResyncRequired),
                "{n}"
            );
        }
        "foreign_principal" => {
            assert_eq!(
                e.q().read_cursor(&s, next_off, 3, Some(&tok)),
                Err(Error::Denied),
                "{n}: q denied"
            );
            let other = Env::new("f138-other");
            let s2 = other
                .p()
                .append("f138-k", UTF8_TEXT, None)
                .unwrap()
                .source_id;
            assert_eq!(
                other.p().read_cursor(&s2, next_off, 3, Some(&tok)),
                Err(Error::ResyncRequired),
                "{n}: foreign domain cursor"
            );
        }
        other => unreachable!("{other}"),
    }
    assert_eq!(e.status(), before, "{n}");
    assert_eq!(
        p.read_cursor(&s, next_off, 3, Some(&tok)).unwrap().0.bytes,
        "中".as_bytes(),
        "{n}: intact continuation"
    );
    assert_progress(n, &e, "f138-next");
}

cases! { f138_read_cursor:
    t06_01_utf8_offsets_f138_read_valid_none_c_normal_wp04("valid");
    t06_01_utf8_offsets_f138_read_missing_none_c_normal_wp04("missing");
    t06_01_utf8_offsets_f138_read_tampered_none_c_normal_wp04("tampered");
    t06_01_utf8_offsets_f138_read_foreign_principal_none_c_normal_wp04("foreign_principal");
}

// ============================================================================
// f139–f144: Snapshot & Sync
// ============================================================================

fn f139_f142_subject(n: &str, op: &str, variant: &str) {
    let e = Env::new("f139-subj");
    let p = e.p();
    p.append("k1", TEXT, None).unwrap();
    let f = Filter::default();
    let snap = p.snapshot(&f).unwrap();
    let before = e.status();
    match (op, variant) {
        ("snapshot", "valid") => {
            assert_eq!(snap.members.len(), 1, "{n}");
            assert!(!snap.watermark.is_empty(), "{n}");
            assert_eq!(e.status(), before, "{n}");
        }
        ("sync", "valid") => {
            p.append("k2", "second", None).unwrap();
            let batch = p.sync(&f, &snap.watermark, 65_536).unwrap();
            assert!(!batch.invalidated && batch.transactions.len() == 1, "{n}");
            let mut cache = Some(snap);
            assert_eq!(
                p.apply_sync(&f, &mut cache, &batch),
                Ok(()),
                "{n}: apply_sync succeeded"
            );
            assert_eq!(cache.unwrap().members.len(), 2, "{n}");
        }
        ("sync", "cross_domain") => {
            let other = Env::new("f142-other");
            assert_eq!(
                e.store.authenticate(&other.creds.p).err(),
                Some(Error::Denied),
                "{n}: foreign credential denied"
            );
            assert_eq!(
                other.p().sync(&f, &snap.watermark, 65_536),
                Err(Error::ResyncRequired),
                "{n}: foreign domain watermark"
            );
            assert_eq!(e.status(), before, "{n}");
            assert!(
                !p.sync(&f, &snap.watermark, 65_536).unwrap().invalidated,
                "{n}: intact sync control"
            );
            assert_progress(n, &e, "f142-next");
        }
        other => unreachable!("{other:?}"),
    }
}

cases! { f139_f142_subject:
    t01_09_reconnect_scope_f139_snapshot_valid_none_c_normal_wp04("snapshot", "valid");
    t01_09_reconnect_scope_f142_sync_valid_none_c_normal_wp04("sync", "valid");
    t01_09_reconnect_scope_f142_sync_cross_domain_none_c_normal_wp04("sync", "cross_domain");
}

#[test]
fn f139_f142_constraint_authenticated_handle_subject_controls() {
    // Accounts for f139 missing/null/wrong_type/wrong_ref_type/cross_domain/missing_ref/wrong_version_for_fixed_ref
    // and f142 missing/null/wrong_type/wrong_ref_type/missing_ref/wrong_version_for_fixed_ref:
    // Handle::snapshot(&self, &Filter) and Handle::sync(&self, &Filter, &str, usize)
    // derive subject from authenticated `&self` bound to `Store`, with no caller-supplied subject Ref.
    let e = Env::new("f139-f142-constraint");
    let p = e.p();
    let s = p.append("k1", TEXT, None).unwrap().source_id;
    let (_wtok, w) = e.withdrawer_for(&s);
    let f = Filter::default();
    let snap = p.snapshot(&f).unwrap();
    let before = e.status();

    // Non-owner handles are denied on both snapshot and sync.
    assert_eq!(e.q().snapshot(&f), Err(Error::Denied), "q denied snapshot");
    assert_eq!(e.g().snapshot(&f), Err(Error::Denied), "g denied snapshot");
    assert_eq!(w.snapshot(&f), Err(Error::Denied), "w denied snapshot");
    assert_eq!(
        e.q().sync(&f, &snap.watermark, 65_536),
        Err(Error::Denied),
        "q denied sync"
    );
    assert_eq!(
        e.g().sync(&f, &snap.watermark, 65_536),
        Err(Error::Denied),
        "g denied sync"
    );
    assert_eq!(
        w.sync(&f, &snap.watermark, 65_536),
        Err(Error::Denied),
        "w denied sync"
    );

    // Unknown or foreign-domain credentials cannot mint a Handle on `e`; other domain is isolated.
    let other = Env::new("f139-other");
    assert_eq!(
        e.store.authenticate("not-a-credential").err(),
        Some(Error::Denied),
        "unknown cred denied"
    );
    assert_eq!(
        e.store.authenticate(&other.creds.p).err(),
        Some(Error::Denied),
        "foreign cred denied"
    );
    assert!(
        other.p().snapshot(&f).unwrap().members.is_empty(),
        "isolated foreign domain snapshot"
    );

    assert_eq!(e.status(), before, "unchanged after refusals");
    assert_eq!(
        p.snapshot(&f).unwrap().members.len(),
        1,
        "intact snapshot control"
    );
    assert!(
        !p.sync(&f, &snap.watermark, 65_536).unwrap().invalidated,
        "intact sync control"
    );
    assert_progress("f139-f142-constraint", &e, "f139-c-next");
}

fn f140_f143_filter(n: &str, op: &str, variant: &str) {
    let e = Env::new("f140-filt");
    let p = e.p();
    let r1 = p.append("k1", TEXT, None).unwrap();
    let f_all = Filter::default();
    let f_one = Filter {
        source: Some(r1.source_id.clone()),
        ..Filter::default()
    };
    let before = e.status();
    match (op, variant) {
        ("snapshot", "valid") => {
            assert_eq!(p.snapshot(&f_all).unwrap().members.len(), 1, "{n}");
            assert_eq!(p.snapshot(&f_one).unwrap().members.len(), 1, "{n}");
            assert_eq!(e.status(), before, "{n}");
            return;
        }
        ("sync", "valid") => {
            let snap = p.snapshot(&f_all).unwrap();
            assert!(
                !p.sync(&f_all, &snap.watermark, 65_536).unwrap().invalidated,
                "{n}"
            );
            assert_eq!(
                p.sync(&f_one, &snap.watermark, 65_536),
                Err(Error::ResyncRequired),
                "{n}: changed filter invalidated"
            );
        }
        (_, "null") => {
            assert!(serde_json::from_str::<Filter>("null").is_err(), "{n}");
        }
        (_, "wrong_type") => {
            assert!(serde_json::from_str::<Filter>("[1]").is_err(), "{n}");
            assert!(
                serde_json::from_str::<Filter>("{\"extra\":true}").is_err(),
                "{n}"
            );
        }
        other => unreachable!("{other:?}"),
    }
    assert_eq!(e.status(), before, "{n}");
    let snap = p.snapshot(&f_all).unwrap();
    assert_eq!(snap.members.len(), 1, "{n}: intact snapshot control");
    assert!(
        !p.sync(&f_all, &snap.watermark, 65_536).unwrap().invalidated,
        "{n}: intact sync control"
    );
    assert_progress(n, &e, "f140-next");
}

cases! { f140_f143_filter:
    t01_09_reconnect_scope_f140_snapshot_valid_none_c_normal_wp04("snapshot", "valid");
    t01_09_reconnect_scope_f140_snapshot_null_none_c_normal_wp04("snapshot", "null");
    t01_09_reconnect_scope_f140_snapshot_wrong_type_none_c_normal_wp04("snapshot", "wrong_type");
    t01_09_reconnect_scope_f143_sync_valid_none_c_normal_wp04("sync", "valid");
    t01_09_reconnect_scope_f143_sync_null_none_c_normal_wp04("sync", "null");
    t01_09_reconnect_scope_f143_sync_wrong_type_none_c_normal_wp04("sync", "wrong_type");
}

#[test]
fn f140_f143_constraint_typed_filter_controls() {
    // Accounts for f140/f143 missing: Handle::snapshot and Handle::sync take mandatory `&Filter`.
    // Nearest controls: Filter::default() for unfiltered query, separated from invalid empty JSON decode.
    let e = Env::new("f140-f143-constraint");
    let p = e.p();
    p.append("k1", TEXT, None).unwrap();
    let before = e.status();

    assert!(
        serde_json::from_str::<Filter>("").is_err(),
        "empty input is invalid JSON, not a Filter"
    );
    let snap = p.snapshot(&Filter::default()).unwrap();
    assert_eq!(snap.members.len(), 1);
    assert!(
        !p.sync(&Filter::default(), &snap.watermark, 65_536)
            .unwrap()
            .invalidated
    );
    assert_eq!(e.status(), before);
    assert_progress("f140-f143-constraint", &e, "f140-c-next");
}

#[test]
fn t01_09_reconnect_scope_f141_snapshot_missing_none_c_normal_wp04() {
    let e = Env::new("f141");
    let p = e.p();
    p.append("f141-k", TEXT, None).unwrap();
    let snap = p.snapshot(&Filter::default()).unwrap();
    assert_eq!(snap.members.len(), 1);
    assert!(
        !snap.watermark.is_empty(),
        "f141 missing: snapshot issues fresh watermark"
    );
}

#[test]
fn f141_constraint_snapshot_has_no_input_watermark() {
    // Accounts for f141 valid/null/wrong_type/other_view:
    // Handle::snapshot(&self, &Filter) takes no previous watermark parameter.
    let e = Env::new("f141-constraint");
    let s = e.p().snapshot(&Filter::default()).unwrap();
    let raw = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<Snapshot>(&raw).unwrap(), s);
    assert!(serde_json::from_str::<Snapshot>("{\"members\":[],\"watermark\":null}").is_err());
}

fn f144_sync_watermark(n: &str, variant: &str) {
    let e = Env::new("f144");
    let p = e.p();
    let r1 = p.append("f144-k1", TEXT, None).unwrap();
    let f = Filter::default();
    let snap = p.snapshot(&f).unwrap();
    match variant {
        "valid" => {
            // Multi-event transaction advances atomically; duplicate replay is idempotent; small max_frame invalidates.
            e.store
                .append_events(
                    &e.creds.p,
                    "f144-tx2",
                    &[Entry::main("a"), Entry::main("b")],
                )
                .unwrap();
            let too_small = p.sync(&f, &snap.watermark, 1).unwrap();
            assert!(
                too_small.invalidated && too_small.transactions.is_empty(),
                "{n}: max_frame exceeded invalidates"
            );
            let batch = p.sync(&f, &snap.watermark, 65_536).unwrap();
            assert!(
                !batch.invalidated
                    && batch.transactions.len() == 1
                    && batch.transactions[0].len() == 2,
                "{n}: whole tx frame"
            );
            let mut cache = Some(snap);
            assert_eq!(
                p.apply_sync(&f, &mut cache, &batch),
                Ok(()),
                "{n}: apply_sync"
            );
            assert_eq!(cache.as_ref().unwrap().members.len(), 3, "{n}");
            // Duplicate replay of already-installed batch keeps cache intact.
            assert_eq!(
                p.apply_sync(&f, &mut cache, &batch),
                Ok(()),
                "{n}: duplicate batch accepted"
            );
            assert_eq!(cache.as_ref().unwrap().members.len(), 3, "{n}");
            // Forged/tampered transactions with authentic watermark must fail apply_sync.
            let mut forged = batch.clone();
            forged.transactions[0].pop();
            assert_eq!(
                p.apply_sync(&f, &mut cache, &forged),
                Err(Error::ResyncRequired),
                "{n}: tampered tx rejected"
            );
            // Recovery via fresh snapshot + unrelated progress.
            assert_eq!(
                p.snapshot(&f).unwrap().members.len(),
                3,
                "{n}: fresh snapshot recovery"
            );
            assert_progress(n, &e, "f144-valid-next");
        }
        "other_view" => {
            // Tampered, empty, grant-changed, visibility-changed, or filter-mismatched watermark fails ResyncRequired.
            assert_eq!(
                p.sync(&f, "", 65_536),
                Err(Error::ResyncRequired),
                "{n}: empty watermark"
            );
            assert_eq!(
                p.sync(&f, &tamper(&snap.watermark), 65_536),
                Err(Error::ResyncRequired),
                "{n}: tampered"
            );
            let f_other = Filter {
                source: Some(r1.source_id.clone()),
                ..Filter::default()
            };
            assert_eq!(
                p.sync(&f_other, &snap.watermark, 65_536),
                Err(Error::ResyncRequired),
                "{n}: other filter"
            );
            e.g().set_read(&r1.source_id, false).unwrap();
            assert_eq!(
                p.sync(&f, &snap.watermark, 65_536),
                Err(Error::ResyncRequired),
                "{n}: grant rev changed"
            );
            e.g().set_read(&r1.source_id, true).unwrap();
            assert_eq!(
                p.sync(&f, &snap.watermark, 65_536),
                Err(Error::ResyncRequired),
                "{n}: restored grant rev still > old"
            );
            let fresh = p.snapshot(&f).unwrap();
            let (_tok, w) = e.withdrawer_for(&r1.source_id);
            w.withdraw("f144-w", &r1.source_id, 1, "withdraw").unwrap();
            assert_eq!(
                p.sync(&f, &fresh.watermark, 65_536),
                Err(Error::ResyncRequired),
                "{n}: visibility_epoch changed"
            );
            // Recovery via fresh snapshot after resync refusal + unrelated progress.
            let recovered = p.snapshot(&f).unwrap();
            assert!(
                recovered.members.is_empty(),
                "{n}: fresh snapshot omits withdrawn source"
            );
            assert_progress(n, &e, "f144-other-next");
        }
        other => unreachable!("{other}"),
    }
}

cases! { f144_sync_watermark:
    t01_09_reconnect_scope_f144_sync_valid_none_c_normal_wp04("valid");
    t01_09_reconnect_scope_f144_sync_other_view_none_c_normal_wp04("other_view");
}

#[test]
fn f144_constraint_sync_watermark_mandatory() {
    // Accounts for f144 missing/null/wrong_type: Handle::sync takes mandatory watermark:&str.
    let e = Env::new("f144-constraint");
    assert_eq!(
        e.p().sync(&Filter::default(), "", 65_536),
        Err(Error::ResyncRequired)
    );
    assert!(
        serde_json::from_str::<SyncBatch>(
            "{\"transactions\":[],\"watermark\":null,\"invalidated\":false}"
        )
        .is_err()
    );
    let snap = e.p().snapshot(&Filter::default()).unwrap();
    assert!(
        !e.p()
            .sync(&Filter::default(), &snap.watermark, 65_536)
            .unwrap()
            .invalidated
    );
    assert_progress("f144-constraint", &e, "f144-c-next");
}

// ============================================================================
// Input & Call Storage Identities (assign/fd.md decisions 1–5)
// ============================================================================

#[test]
fn input_call_01_route_separation_replay_conflict_and_distinct_keys() {
    let e = Env::new("ic-01");
    let p = e.p();
    let s0 = e.status();

    // Generic append_events with identical text must NOT satisfy p.input (wrong storage kind -> Conflict).
    let gen_in = e
        .store
        .append_events(&e.creds.p, "k-gen-in", &[Entry::main(TEXT)])
        .unwrap();
    assert_eq!(
        p.input("k-gen-in"),
        Err(Error::Conflict),
        "generic append_events is not Input"
    );
    assert_eq!(
        p.call("k-gen-in"),
        Err(Error::Conflict),
        "generic append_events is not Call"
    );
    assert_eq!(p.input("k-absent"), Ok(None), "proven missing key -> None");
    assert_eq!(p.call("k-absent"), Ok(None), "proven missing key -> None");

    // Generic append of "call.request" + same attachment bytes must NOT satisfy p.call (wrong storage kind -> Conflict).
    let _gen_call = p
        .append("k-gen-call", "call.request", Some(REQ_BYTES))
        .unwrap();
    assert_eq!(
        p.call("k-gen-call"),
        Err(Error::Conflict),
        "generic append is not Call"
    );
    assert_eq!(
        p.input("k-gen-call"),
        Err(Error::Conflict),
        "generic append is not Input"
    );

    // Dedicated Input route.
    let r_in1 = e.store.record_input(&e.creds.p, "k-in-1", TEXT).unwrap();
    let in1 = p.input("k-in-1").unwrap().expect("InputRef");
    assert_eq!(in1.receipt, r_in1);
    assert_eq!(
        p.call("k-in-1"),
        Err(Error::Conflict),
        "p.call on input_key conflicts"
    );
    assert_eq!(p.input_original(&in1).unwrap(), TEXT.as_bytes());

    // Same route + identical intent replays exact receipt with zero head advance.
    let mid = e.status();
    assert_eq!(
        e.store.record_input(&e.creds.p, "k-in-1", TEXT),
        Ok(r_in1.clone())
    );
    assert_eq!(e.status(), mid, "input replay adds nothing");

    // Authorized existing key with different intent or different storage kind -> Conflict.
    assert_eq!(
        e.store.record_input(&e.creds.p, "k-in-1", "other"),
        Err(Error::Conflict)
    );
    assert_eq!(
        e.store
            .append_events(&e.creds.p, "k-in-1", &[Entry::main(TEXT)]),
        Err(Error::Conflict)
    );
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "k-in-1", &in1, &Stream::Main, REQ_BYTES),
        Err(Error::Conflict)
    );
    assert_eq!(e.status(), mid, "conflicts leave state unchanged");

    // Same bytes under an independent key produces a distinct SourceId and InputId.
    let r_in2 = e.store.record_input(&e.creds.p, "k-in-2", TEXT).unwrap();
    let in2 = p.input("k-in-2").unwrap().expect("InputRef 2");
    assert_ne!(in1.id, in2.id, "distinct keys yield distinct InputId");
    assert_ne!(
        r_in1.source_id, r_in2.source_id,
        "distinct SourceId even on identical bytes"
    );

    // Substituted receipt from generic append_events fails verify_input with Denied
    // (separate from Conflict on an existing authorized key). Original key, fresh key,
    // transaction heads, and associations must all remain untouched.
    let before_fake = e.status();
    let mut fake_in = in1.clone();
    fake_in.receipt = gen_in.clone();
    assert_eq!(
        e.store.record_call(
            &e.creds.p,
            "k-bad-parent",
            &fake_in,
            &Stream::Main,
            REQ_BYTES
        ),
        Err(Error::Denied),
        "forged InputRef with generic append receipt rejected by verify_input"
    );
    assert_eq!(e.status(), before_fake, "forged parent left no side effect");
    assert_eq!(
        p.receipt("k-bad-parent").unwrap(),
        None,
        "fresh key not consumed"
    );
    assert_eq!(
        p.call("k-bad-parent").unwrap(),
        None,
        "fresh call not installed"
    );
    assert_eq!(
        p.receipt("k-gen-in").unwrap(),
        Some(gen_in),
        "original generic receipt untouched"
    );
    assert_eq!(
        p.input("k-in-1").unwrap(),
        Some(in1.clone()),
        "original InputRef untouched"
    );
    assert_eq!(
        p.input_original(&in1).unwrap(),
        TEXT.as_bytes(),
        "original input bytes intact"
    );

    // Dedicated Call route (non-UTF8 bytes accepted; empty bytes & Stream::System rejected).
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "k-empty", &in1, &Stream::Main, b""),
        Err(Error::Invalid)
    );
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "k-sys", &in1, &Stream::System, REQ_BYTES),
        Err(Error::Invalid)
    );
    assert_eq!(
        e.status(),
        before_fake,
        "invalid call args leave state unchanged"
    );

    // Previously refused fresh key `k-bad-parent` succeeds when submitted with intact `in1`.
    let r_rec = e
        .store
        .record_call(&e.creds.p, "k-bad-parent", &in1, &Stream::Main, REQ_BYTES)
        .unwrap();
    let call_rec = p.call("k-bad-parent").unwrap().expect("recovered call");
    assert_eq!(call_rec.receipt, r_rec);
    assert_eq!(p.call_original(&call_rec).unwrap(), REQ_BYTES);

    let r_call1 = e
        .store
        .record_call(&e.creds.p, "k-call-1", &in1, &Stream::Main, REQ_BYTES)
        .unwrap();
    let call1 = p.call("k-call-1").unwrap().expect("CallRef");
    assert_eq!(call1.receipt, r_call1);
    assert_eq!(
        p.input("k-call-1"),
        Err(Error::Conflict),
        "p.input on call_key conflicts"
    );
    assert_eq!(p.call_original(&call1).unwrap(), REQ_BYTES);

    // Call replay vs conflict & distinct keys.
    let before_rep = e.status();
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "k-call-1", &in1, &Stream::Main, REQ_BYTES),
        Ok(r_call1.clone())
    );
    assert_eq!(e.status(), before_rep, "call replay adds nothing");
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "k-call-1", &in1, &Stream::Main, REQ_ALT),
        Err(Error::Conflict)
    );
    assert_eq!(
        e.store.record_input(&e.creds.p, "k-call-1", "call.request"),
        Err(Error::Conflict)
    );
    assert_eq!(
        e.status(),
        before_rep,
        "call conflicts leave state unchanged"
    );

    let r_call2 = e
        .store
        .record_call(&e.creds.p, "k-call-2", &in1, &Stream::Main, REQ_BYTES)
        .unwrap();
    let call2 = p.call("k-call-2").unwrap().expect("CallRef 2");
    assert_ne!(
        call1.id, call2.id,
        "distinct call keys yield distinct CallId"
    );
    assert_ne!(r_call1.source_id, r_call2.source_id);
    assert!(e.status().tx_head > s0.tx_head);
    assert_progress("ic-01", &e, "ic1-next");
}

#[test]
fn input_call_02_single_claim_mutations_task_stream_grants_and_serde_shape() {
    let e = Env::new("ic-02");
    let p = e.p();
    let _r1 = e.store.record_input(&e.creds.p, "ic2-in1", TEXT).unwrap();
    let _r2 = e.store.record_input(&e.creds.p, "ic2-in2", TEXT).unwrap();
    let in1 = p.input("ic2-in1").unwrap().unwrap();
    let in2 = p.input("ic2-in2").unwrap().unwrap();
    let other = Env::new("ic-02-foreign");
    other
        .store
        .record_input(&other.creds.p, "ic2-in1", TEXT)
        .unwrap();
    let foreign_in = other.p().input("ic2-in1").unwrap().unwrap();

    // 1. Separate serde shape / deny_unknown_fields checks.
    let raw_in = serde_json::to_string(&in1).unwrap();
    assert_eq!(serde_json::from_str::<InputRef>(&raw_in).unwrap(), in1);
    let mut v_in: Value = serde_json::from_str(&raw_in).unwrap();
    v_in.as_object_mut()
        .unwrap()
        .insert("extra".into(), json!(1));
    assert!(
        serde_json::from_value::<InputRef>(v_in).is_err(),
        "InputRef denies unknown fields"
    );
    assert!(
        serde_json::from_str::<InputId>(&format!("{{\"call\":\"{}\"}}", in1.receipt.source_id.0))
            .is_err(),
        "InputId key is input"
    );
    assert!(
        serde_json::from_str::<CallId>(&format!("{{\"input\":\"{}\"}}", in1.receipt.source_id.0))
            .is_err(),
        "CallId key is call"
    );

    // 2. Single-claim mutations on InputRef (validly typed, wrong binding) must never install anything.
    let before = e.status();
    let mut cases: Vec<(&str, InputRef)> = Vec::new();
    let mut m = in1.clone();
    m.id = in2.id.clone();
    cases.push(("same_text_other_id", m));
    let mut m = in1.clone();
    m.session = tamper(&m.session);
    cases.push(("session", m));
    let mut m = in1.clone();
    m.correlation = tamper(&m.correlation);
    cases.push(("correlation", m));
    let mut m = in1.clone();
    m.length += 1;
    cases.push(("length", m));
    let mut m = in1.clone();
    m.digest = tamper(&m.digest);
    cases.push(("digest", m));
    let mut m = in1.clone();
    m.receipt.command_id = "ic2-in2".into();
    cases.push(("command_id", m));
    let mut m = in1.clone();
    m.receipt.intent_digest = tamper(&m.receipt.intent_digest);
    cases.push(("intent_digest", m));
    let mut m = in1.clone();
    m.receipt.tx_seq += 1;
    cases.push(("tx_seq", m));
    let mut m = in1.clone();
    m.receipt.event_seq += 1;
    cases.push(("event_seq", m));
    let mut m = in1.clone();
    m.receipt.source_id = in2.receipt.source_id.clone();
    cases.push(("source_id", m));
    let mut m = in1.clone();
    m.receipt.domain_id = other.status().domain_id;
    cases.push(("domain_id", m));
    let mut m = in1.clone();
    m.receipt.restore_epoch += 1;
    cases.push(("restore_epoch", m));
    let mut m = in1.clone();
    m.receipt.takeover_id = other.status().takeover_id;
    cases.push(("takeover_id", m));
    let mut m = in1.clone();
    m.receipt.principal = tamper(&m.receipt.principal);
    cases.push(("principal", m));
    cases.push(("foreign_domain_input", foreign_in));
    // Out-of-range receipt sequence numbers (i64::MAX + 1): each must be
    // refused on its own by the range guard in verify_input before any SQL bind.
    let over = i64::MAX as u64 + 1;
    let mut m = in1.clone();
    m.receipt.restore_epoch = over;
    cases.push(("restore_epoch_over_i64", m));
    let mut m = in1.clone();
    m.receipt.tx_seq = over;
    cases.push(("tx_seq_over_i64", m));
    let mut m = in1.clone();
    m.receipt.event_seq = over;
    cases.push(("event_seq_over_i64", m));

    for (idx, (label, bad_in)) in cases.into_iter().enumerate() {
        let ck = format!("ic2-bad-{idx}");
        assert_eq!(
            e.store
                .record_call(&e.creds.p, &ck, &bad_in, &Stream::Main, REQ_BYTES),
            Err(Error::Denied),
            "ic-02 single-claim mutation `{label}` must be Denied"
        );
        assert_eq!(
            p.call(&ck).unwrap(),
            None,
            "ic-02 `{label}` must not install call"
        );
        assert_eq!(
            p.receipt(&ck).unwrap(),
            None,
            "ic-02 `{label}` must not install receipt"
        );
    }
    assert_eq!(
        e.status(),
        before,
        "ic-02 failed claims leave domain untouched"
    );
    assert_eq!(
        p.input_original(&in1).unwrap(),
        TEXT.as_bytes(),
        "ic-02 original input intact"
    );

    // 3. Task/execution stream grant isolation.
    let st_a = Stream::Task {
        task: "task-alpha".into(),
        execution: Some("exec-1".into()),
    };
    let st_b = Stream::Task {
        task: "task-alpha".into(),
        execution: Some("exec-2".into()),
    };
    let st_c = Stream::Task {
        task: "task-beta".into(),
        execution: Some("exec-1".into()),
    };
    let st_spoof = Stream::Task {
        task: in1.receipt.source_id.0.clone(),
        execution: None,
    };
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "ic2-t1", &in1, &st_a, REQ_BYTES),
        Err(Error::Denied),
        "ungranted task denied"
    );
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "ic2-spoof", &in1, &st_spoof, REQ_BYTES),
        Err(Error::Denied),
        "label spelling ID grants nothing"
    );

    e.g().set_stream(&st_a, true).unwrap();
    let rt = e
        .store
        .record_call(&e.creds.p, "ic2-t1", &in1, &st_a, REQ_BYTES)
        .unwrap();
    assert_eq!(p.call("ic2-t1").unwrap().unwrap().stream, st_a);
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "ic2-t2", &in1, &st_b, REQ_BYTES),
        Err(Error::Denied),
        "different execution denied"
    );
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "ic2-t3", &in1, &st_c, REQ_BYTES),
        Err(Error::Denied),
        "different task denied"
    );

    // Newly granted different pair cannot be replayed into a previously committed call key.
    e.g().set_stream(&st_b, true).unwrap();
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "ic2-t1", &in1, &st_b, REQ_BYTES),
        Err(Error::Conflict),
        "cannot replay different stream into existing key"
    );
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "ic2-t1", &in1, &st_a, REQ_BYTES),
        Ok(rt)
    );
    assert_progress("ic-02", &e, "ic2-next");
}

#[test]
fn input_call_03_atomic_installation_list_projection_sha256_and_head_deltas() {
    let e = Env::new("ic-03");
    let p = e.p();
    let s0 = e.status();

    let r_in = e.store.record_input(&e.creds.p, "ic3-in", TEXT).unwrap();
    let s1 = e.status();
    assert_eq!(
        (
            s1.tx_head - s0.tx_head,
            s1.event_head - s0.event_head,
            s1.references - s0.references
        ),
        (1, 1, 1)
    );
    let in_ref = p.input("ic3-in").unwrap().unwrap();
    assert_eq!(in_ref.length, TEXT.len());
    assert_eq!(in_ref.digest, sha256_hex(TEXT.as_bytes()));

    let r_call = e
        .store
        .record_call(&e.creds.p, "ic3-call", &in_ref, &Stream::Main, REQ_BYTES)
        .unwrap();
    let s2 = e.status();
    assert_eq!(
        (
            s2.tx_head - s1.tx_head,
            s2.event_head - s1.event_head,
            s2.references - s1.references
        ),
        (1, 1, 2)
    );
    let call_ref = p.call("ic3-call").unwrap().unwrap();
    assert_eq!(call_ref.length, REQ_BYTES.len());
    assert_eq!(call_ref.digest, sha256_hex(REQ_BYTES));
    assert_eq!(p.call_original(&call_ref).unwrap(), REQ_BYTES);

    // Verify exact list projection for the installed call event.
    let pg = p
        .list(
            &Filter {
                source: Some(r_call.source_id.clone()),
                ..Filter::default()
            },
            8,
            None,
        )
        .unwrap();
    assert_eq!(pg.members.len(), 1);
    let m = &pg.members[0];
    assert_eq!(m.stream, Stream::Main);
    assert_eq!(m.author, Author::Environment);
    assert_eq!(m.correlation, in_ref.correlation);
    assert_eq!(m.session, in_ref.session);
    assert_eq!(m.causes, vec![r_in.event_seq]);
    assert_eq!(
        m.dependencies,
        vec![Span {
            source: r_in.source_id.clone(),
            rev: 1,
            start: 0,
            end: in_ref.length
        }]
    );
    assert_eq!(
        m.digest,
        sha256_hex(b"call.request"),
        "text descriptor is call.request"
    );
    assert_eq!(
        p.read(&r_call.source_id, 0, 64).unwrap().bytes,
        b"call.request"
    );

    // Replays add nothing.
    assert_eq!(e.store.record_input(&e.creds.p, "ic3-in", TEXT), Ok(r_in));
    assert_eq!(
        e.store
            .record_call(&e.creds.p, "ic3-call", &in_ref, &Stream::Main, REQ_BYTES),
        Ok(r_call)
    );
    assert_eq!(e.status(), s2);
}

#[test]
fn input_call_04_cold_reopen_revocation_withdrawal_foreign_and_cas_backup_repair() {
    let e = Env::new("ic-04");
    let st_task = Stream::Task {
        task: "t4".into(),
        execution: Some("e4".into()),
    };
    e.g().set_stream(&st_task, true).unwrap();
    let r_in = e.store.record_input(&e.creds.p, "ic4-in", TEXT).unwrap();
    let in_ref = e.p().input("ic4-in").unwrap().unwrap();
    let r_call = e
        .store
        .record_call(&e.creds.p, "ic4-call", &in_ref, &st_task, REQ_BYTES)
        .unwrap();
    let call_ref = e.p().call("ic4-call").unwrap().unwrap();

    // Capture verified backup before any fault.
    let repo = e.root.with_extension("backup");
    let backup = e.store.backup(&repo).unwrap();
    let att_obj = backup
        .manifest()
        .objects
        .iter()
        .find(|o| o.source_id == r_call.source_id && o.role == "attachment")
        .expect("BackupObject role=attachment for call source");
    assert_eq!(att_obj.digest, call_ref.digest);
    assert_eq!(att_obj.length, REQ_BYTES.len() as u64);

    // Cold reopen: reauthenticate and verify complete typed refs, receipts, and bytes.
    let e = e.reopen();
    let p = e.p();
    assert_eq!(p.input("ic4-in").unwrap(), Some(in_ref.clone()));
    assert_eq!(p.call("ic4-call").unwrap(), Some(call_ref.clone()));
    assert_eq!(p.input_original(&in_ref).unwrap(), TEXT.as_bytes());
    assert_eq!(p.call_original(&call_ref).unwrap(), REQ_BYTES);

    // Single-field tampering on saved CallRef must never return bytes.
    let mut bad_calls = Vec::new();
    let mut c = call_ref.clone();
    c.id = serde_json::from_value(json!({"call": r_in.source_id.0})).unwrap();
    bad_calls.push(c);
    let mut c = call_ref.clone();
    c.input.digest = tamper(&c.input.digest);
    bad_calls.push(c);
    let mut c = call_ref.clone();
    c.stream = Stream::Main;
    bad_calls.push(c);
    let mut c = call_ref.clone();
    c.receipt.intent_digest = tamper(&c.receipt.intent_digest);
    bad_calls.push(c);
    let mut c = call_ref.clone();
    c.digest = tamper(&c.digest);
    bad_calls.push(c);
    for c in &bad_calls {
        assert_eq!(
            p.call_original(c),
            Err(Error::Conflict),
            "tampered CallRef must not return bytes"
        );
    }

    // q and foreign domain with identical key names are denied / isolated.
    assert_eq!(e.q().call("ic4-call"), Err(Error::Denied));
    assert_eq!(e.q().call_original(&call_ref), Err(Error::Denied));
    let other = Env::new("ic-04-foreign");
    other
        .store
        .record_input(&other.creds.p, "ic4-in", TEXT)
        .unwrap();
    assert_eq!(other.p().input_original(&in_ref), Err(Error::Conflict));
    assert_eq!(other.p().call_original(&call_ref), Err(Error::Conflict));

    // Revoke call source read, input read, and task stream individually; restore each time.
    e.g().set_read(&r_call.source_id, false).unwrap();
    assert_eq!(p.call_original(&call_ref), Err(Error::Denied));
    e.g().set_read(&r_call.source_id, true).unwrap();
    assert_eq!(p.call_original(&call_ref).unwrap(), REQ_BYTES);

    e.g().set_read(&r_in.source_id, false).unwrap();
    assert_eq!(p.input_original(&in_ref), Err(Error::Denied));
    assert_eq!(
        p.call_original(&call_ref),
        Err(Error::Denied),
        "revoked upstream input blocks call_original"
    );
    e.g().set_read(&r_in.source_id, true).unwrap();
    assert_eq!(p.call_original(&call_ref).unwrap(), REQ_BYTES);

    e.g().set_stream(&st_task, false).unwrap();
    assert_eq!(
        p.call_original(&call_ref),
        Err(Error::Denied),
        "revoked task stream blocks call_original"
    );
    e.g().set_stream(&st_task, true).unwrap();
    assert_eq!(p.call_original(&call_ref).unwrap(), REQ_BYTES);

    // Tamper & remove request CAS file in isolated domain -> read fails -> repair via verified backup.
    let cas_path = e.root.join("objects").join(&call_ref.digest);
    fs::set_permissions(&cas_path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&cas_path, b"corrupted-bytes").unwrap();
    assert_eq!(
        p.call_original(&call_ref),
        Err(Error::CorruptObject),
        "tampered CAS detected"
    );
    fs::remove_file(&cas_path).unwrap();
    assert_eq!(
        p.call_original(&call_ref),
        Err(Error::MissingObject),
        "missing CAS detected"
    );
    let opened_backup = Backup::open(&repo).unwrap();
    assert_eq!(
        p.read_backup(&opened_backup, &r_call.source_id, true)
            .unwrap(),
        REQ_BYTES
    );
    p.repair(&opened_backup, &r_call.source_id, true).unwrap();
    assert_eq!(
        p.call_original(&call_ref).unwrap(),
        REQ_BYTES,
        "repaired from verified backup"
    );

    // Withdraw upstream input:
    // - Direct source receipt lookup (p.input_original -> p.input -> lookup) reports Withdrawn.
    // - Downstream retained CallRef (p.call_original -> p.call -> visible/check_dependencies)
    //   hides the withdrawn upstream dependency behind Denied (no leak of upstream withdrawal).
    // - Direct reads of both sources also return Denied.
    let (_wtok, w) = e.withdrawer_for(&r_in.source_id);
    w.withdraw("ic4-w", &r_in.source_id, 1, "upstream withdrawn")
        .unwrap();
    assert_eq!(
        p.input_original(&in_ref),
        Err(Error::Withdrawn),
        "direct withdrawn input receipt is Withdrawn"
    );
    assert_eq!(
        p.call_original(&call_ref),
        Err(Error::Denied),
        "retained CallRef with withdrawn upstream is Denied"
    );
    assert_eq!(
        p.read(&r_in.source_id, 0, 16),
        Err(Error::Denied),
        "withdrawn input read is Denied"
    );
    assert_eq!(
        p.attachment(&r_call.source_id),
        Err(Error::Denied),
        "call attachment with withdrawn upstream is Denied"
    );

    // Cold reopen: verify both terminal receipt status (Withdrawn) and hidden upstream dependency (Denied).
    let e = e.reopen();
    assert_eq!(
        e.p().input_original(&in_ref),
        Err(Error::Withdrawn),
        "cold reopen: direct input is Withdrawn"
    );
    assert_eq!(
        e.p().call_original(&call_ref),
        Err(Error::Denied),
        "cold reopen: retained CallRef is Denied"
    );
    assert_eq!(
        e.p().read(&r_in.source_id, 0, 16),
        Err(Error::Denied),
        "cold reopen: withdrawn input read Denied"
    );
    assert_eq!(
        e.p().attachment(&r_call.source_id),
        Err(Error::Denied),
        "cold reopen: call attachment Denied"
    );

    let repo2 = e.root.with_extension("backup2");
    let b2 = e.store.backup(&repo2).unwrap();
    assert!(
        b2.manifest().complete,
        "post-withdrawal backup validates cleanly"
    );
    assert!(Backup::open(&repo2).is_ok());
    assert_progress("ic-04", &e, "ic4-next");
}

// ============================================================================
// Real SIGKILL (signal 9) boundary tests for record_input & record_call
// ============================================================================

fn libtest_name(module_path: &str, test_name: &str) -> String {
    match module_path.split_once("::") {
        Some((_, rest)) => format!("{rest}::{test_name}"),
        None => test_name.to_owned(),
    }
}

fn cutoff() -> Duration {
    Duration::from_secs(
        std::env::var("WP04_CUTOFF_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(120),
    )
}

/// Spawns THIS test binary for `full_name`, waits with a bounded deadline for
/// the child's structured JSON witness, verifies child PID/cut/key and parked
/// state, sends SIGKILL strictly to our own spawned `Child`, reaps it, and
/// requires exit signal 9.
fn run_sigkill_child(full_name: &str, cut: &str, dir: &Path, target_key: &str) -> Value {
    let mut child = Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", full_name, "--nocapture", "--test-threads=1"])
        .env("WP04_F4_CHILD_TEST", full_name)
        .env("WP04_F4_CHILD_CUT", cut)
        .env("WP04_F4_CHILD_DIR", dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn child");

    let child_pid = child.id();
    let stdin = child.stdin.take();
    let stdout = child.stdout.take().expect("child stdout");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(i) = line.find(HIT_PREFIX) {
                let _ = tx.send(line[i + HIT_PREFIX.len()..].to_owned());
                break;
            }
        }
    });

    let witness: Value = match rx.recv_timeout(cutoff()) {
        Ok(raw) => serde_json::from_str(&raw).expect("parse child witness JSON"),
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            drop(stdin);
            let mut stderr = String::new();
            if let Some(mut s) = child.stderr.take() {
                let _ = s.read_to_string(&mut stderr);
            }
            panic!(
                "{full_name}: timed out or exited before boundary `{cut}` ({err:?}); stderr: {stderr}"
            );
        }
    };

    assert_eq!(
        witness["pid"],
        json!(child_pid),
        "{full_name}: witness PID mismatch"
    );
    assert_eq!(
        witness["cut"],
        json!(cut),
        "{full_name}: witness cut mismatch"
    );
    assert_eq!(
        witness["key"],
        json!(target_key),
        "{full_name}: witness key mismatch"
    );
    assert!(
        child.try_wait().expect("try_wait").is_none(),
        "{full_name}: child exited before SIGKILL"
    );

    child.kill().expect("SIGKILL child");
    let status = child.wait().expect("reap killed child");
    drop(stdin);
    assert_eq!(
        status.signal(),
        Some(9),
        "{full_name}: expected real SIGKILL (signal 9), got {status:?}"
    );
    witness
}

fn maybe_run_child(full_name: &str, is_call: bool, target_key: &str) -> bool {
    if std::env::var("WP04_F4_CHILD_TEST").ok().as_deref() != Some(full_name) {
        return false;
    }
    let cut = std::env::var("WP04_F4_CHILD_CUT").expect("cut env");
    let dir = PathBuf::from(std::env::var("WP04_F4_CHILD_DIR").expect("dir env"));
    let creds: Credentials =
        serde_json::from_slice(&fs::read(dir.with_extension("creds.json")).unwrap()).unwrap();
    let store = Store::open(&dir).expect("child open");
    let key_owned = target_key.to_owned();
    probe::on_boundary(move |site, key| {
        if site == cut && key == key_owned {
            let w = json!({ "pid": std::process::id(), "cut": site, "key": key });
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "\n{HIT_PREFIX}{w}");
            let _ = out.flush();
            // Park until killed by parent; exit cleanly if parent closes stdin.
            let _ = std::io::stdin().read_to_end(&mut Vec::new());
            std::process::exit(86);
        }
    });
    if is_call {
        let in_ref: InputRef =
            serde_json::from_slice(&fs::read(dir.with_extension("input_ref.json")).unwrap())
                .unwrap();
        let _ = store.record_call(&creds.p, target_key, &in_ref, &Stream::Main, REQ_BYTES);
    } else {
        let _ = store.record_input(&creds.p, target_key, TEXT);
    }
    true
}

fn sigkill_record_input(test_name: &str, cut: &str) {
    let full = libtest_name(module_path!(), test_name);
    let key = "sk-input";
    if maybe_run_child(&full, false, key) {
        return;
    }
    probe::observe(|_| {});
    probe::on_boundary(|_, _| {});
    let e = Env::new(test_name);
    let s0 = e.status();
    let Env {
        store,
        creds,
        root,
        _ws,
    } = e;
    drop(store);

    let witness = run_sigkill_child(&full, cut, &root, key);

    let store = Store::open(&root).expect("cold reopen after SIGKILL");
    assert_eq!(
        Store::open(&root).err(),
        Some(Error::Busy),
        "{test_name}: lock held"
    );
    let p = store.authenticate(&creds.p).unwrap();
    let found = p.input(key).unwrap();
    let s1 = store.status().unwrap();
    let lookup_outcome = if cut == BEFORE {
        assert_eq!(found, None, "{test_name}: rolled back before_commit");
        assert_eq!(s1, s0, "{test_name}: status unchanged before_commit");
        // Justified local replay on dedicated route (never generic append).
        let r = store.record_input(&creds.p, key, TEXT).unwrap();
        let in_ref = p.input(key).unwrap().expect("committed after replay");
        assert_eq!(in_ref.receipt, r);
        assert_eq!(p.input_original(&in_ref).unwrap(), TEXT.as_bytes());
        "absent_reentered"
    } else {
        let in_ref = found.expect("committed after_commit_before_receipt");
        assert_eq!(
            (s1.tx_head - s0.tx_head, s1.event_head - s0.event_head),
            (1, 1)
        );
        assert_eq!(p.input_original(&in_ref).unwrap(), TEXT.as_bytes());
        assert_eq!(
            store.record_input(&creds.p, key, TEXT),
            Ok(in_ref.receipt),
            "{test_name}: idempotent replay"
        );
        assert_eq!(
            store.status().unwrap(),
            s1,
            "{test_name}: replay adds nothing"
        );
        assert_eq!(
            store.record_input(&creds.p, key, "changed"),
            Err(Error::Conflict)
        );
        "committed_reused"
    };
    let env_after = Env {
        store,
        creds,
        root,
        _ws,
    };
    assert_progress(test_name, &env_after, "sk-in-next");
    let final_s = env_after.status();
    emit_evidence(
        test_name,
        "sigkill_boundary",
        json!({
            "route": "record_input",
            "witness": witness,
            "signal": 9,
            "lookup": lookup_outcome,
            "tx_head": final_s.tx_head,
            "event_head": final_s.event_head,
            "progress_key": "sk-in-next",
        }),
    );
}

fn sigkill_record_call(test_name: &str, cut: &str) {
    let full = libtest_name(module_path!(), test_name);
    let key = "sk-call";
    if maybe_run_child(&full, true, key) {
        return;
    }
    probe::observe(|_| {});
    probe::on_boundary(|_, _| {});
    let e = Env::new(test_name);
    e.store
        .record_input(&e.creds.p, "sk-parent-in", TEXT)
        .unwrap();
    let in_ref = e.p().input("sk-parent-in").unwrap().unwrap();
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(e.root.with_extension("input_ref.json"))
        .and_then(|mut f| f.write_all(&serde_json::to_vec(&in_ref).unwrap()))
        .unwrap();
    let s0 = e.status();
    let Env {
        store,
        creds,
        root,
        _ws,
    } = e;
    drop(store);

    let witness = run_sigkill_child(&full, cut, &root, key);

    let store = Store::open(&root).expect("cold reopen after SIGKILL");
    assert_eq!(
        Store::open(&root).err(),
        Some(Error::Busy),
        "{test_name}: lock held"
    );
    let p = store.authenticate(&creds.p).unwrap();
    let found = p.call(key).unwrap();
    let s1 = store.status().unwrap();
    let lookup_outcome = if cut == BEFORE {
        assert_eq!(found, None, "{test_name}: rolled back before_commit");
        assert_eq!(s1, s0, "{test_name}: status unchanged before_commit");
        let r = store
            .record_call(&creds.p, key, &in_ref, &Stream::Main, REQ_BYTES)
            .unwrap();
        let call_ref = p.call(key).unwrap().expect("committed after replay");
        assert_eq!(call_ref.receipt, r);
        assert_eq!(p.call_original(&call_ref).unwrap(), REQ_BYTES);
        "absent_reentered"
    } else {
        let call_ref = found.expect("committed after_commit_before_receipt");
        assert_eq!(
            (s1.tx_head - s0.tx_head, s1.event_head - s0.event_head),
            (1, 1)
        );
        assert_eq!(p.call_original(&call_ref).unwrap(), REQ_BYTES);
        assert_eq!(
            store.record_call(&creds.p, key, &in_ref, &Stream::Main, REQ_BYTES),
            Ok(call_ref.receipt),
            "{test_name}: idempotent replay"
        );
        assert_eq!(
            store.status().unwrap(),
            s1,
            "{test_name}: replay adds nothing"
        );
        assert_eq!(
            store.record_call(&creds.p, key, &in_ref, &Stream::Main, REQ_ALT),
            Err(Error::Conflict)
        );
        "committed_reused"
    };
    let env_after = Env {
        store,
        creds,
        root,
        _ws,
    };
    assert_progress(test_name, &env_after, "sk-call-next");
    let final_s = env_after.status();
    emit_evidence(
        test_name,
        "sigkill_boundary",
        json!({
            "route": "record_call",
            "witness": witness,
            "signal": 9,
            "lookup": lookup_outcome,
            "tx_head": final_s.tx_head,
            "event_head": final_s.event_head,
            "progress_key": "sk-call-next",
        }),
    );
}

#[test]
fn input_call_05_sigkill_record_input_before_commit() {
    sigkill_record_input("input_call_05_sigkill_record_input_before_commit", BEFORE);
}

#[test]
fn input_call_06_sigkill_record_input_after_commit_before_receipt() {
    sigkill_record_input(
        "input_call_06_sigkill_record_input_after_commit_before_receipt",
        AFTER,
    );
}

#[test]
fn input_call_07_sigkill_record_call_before_commit() {
    sigkill_record_call("input_call_07_sigkill_record_call_before_commit", BEFORE);
}

#[test]
fn input_call_08_sigkill_record_call_after_commit_before_receipt() {
    sigkill_record_call(
        "input_call_08_sigkill_record_call_after_commit_before_receipt",
        AFTER,
    );
}
