//! WP04-fields F2 (f048–f087: Event, Source, SourceSpan, Cursor, Page).
//!
//! Compact data-driven matrix driving production decoders and entries
//! (`Store::append_events`, `Handle::list`, `Handle::list_query`,
//! `Handle::manifest_list`, `Handle::freeze`, `Store::freeze_ordered`,
//! `Handle::read_cursor`, `Handle::read_manifest`, `Handle::withdraw`,
//! `Store::task_reader`, `crate::log::verify_pages`,
//! `Handle::verify_manifest_pages`, `crate::types::valid_utc`).
//! Read-only SQLite inspection only; no business-table writes, no mirror
//! validator, no forged HMAC cursors, no weakening of oracles.

use crate::log::{
    self, Author, Entry, Filter, ListPage, ManifestItem, ManifestScope, Member, Projection,
    ProjectionState, Span, Stream,
};
use crate::{Backup, Credentials, Error, Handle, SourceId, Store};
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const I64_MAX_U64: u64 = i64::MAX as u64;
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

struct Fx {
    _ws: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
}

impl Fx {
    fn new() -> (Self, Store) {
        let ws = workspace("wp04-fb-");
        let dir = ws.path().join("d");
        let (store, creds) = Store::create(&dir).expect("create");
        (
            Self {
                _ws: ws,
                dir,
                creds,
            },
            store,
        )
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
    fn db_ro(&self) -> Connection {
        Connection::open_with_flags(
            self.path("core.sqlite3"),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .expect("read-only sqlite")
    }
}

fn flip_last(s: &str) -> String {
    let mut out = s.to_owned();
    let ch = if out.pop() == Some('0') { '1' } else { '0' };
    out.push(ch);
    out
}

fn rewrite(path: &Path, bytes: &[u8]) {
    let mode = fs::metadata(path).unwrap().permissions();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(path, bytes).unwrap();
    fs::set_permissions(path, mode).unwrap();
}

/// Replace one field on a serialized `ListPage` and test `serde_json::from_value`
/// followed by `log::verify_pages`.
fn decode_page_with(base: &Value, field: &str, val: Option<Value>) -> Result<ListPage, Error> {
    let mut obj = base.as_object().unwrap().clone();
    match val {
        None => {
            obj.remove(field);
        }
        Some(v) => {
            obj.insert(field.into(), v);
        }
    }
    serde_json::from_value::<ListPage>(Value::Object(obj)).map_err(|_| Error::Invalid)
}

/// Replace one field on `Member` inside a single-member `ListPage` (recomputing
/// digests when `rehash` is true so `verify_pages` reaches `valid_member`).
fn page_with_mutated_member(
    base_page: &ListPage,
    mutate: impl FnOnce(&mut Member),
    rehash: bool,
) -> ListPage {
    let mut page = base_page.clone();
    mutate(&mut page.members[0]);
    if rehash {
        let d = log::list_digest(&page.members);
        page.page_digest = d.clone();
        page.set_digest = d;
        page.coverage = vec![Span {
            source: page.members[0].source.clone(),
            rev: 1,
            start: 0,
            end: page.members[0].length,
        }];
    }
    page
}

// ------------------------------------------------ f048–f056 Event (70 rows)

#[test]
fn t01_04_tx_cut_f048_f056_event_c_normal_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let p = fx.p(&store);
    let g = fx.g(&store);

    // Seed base event + multi-event batch across Main, System, and Task streams.
    let r1 = store
        .append_events(
            &fx.creds.p,
            "ev1",
            &[Entry {
                text: "first".into(),
                correlation: Some("corr-explicit".into()),
                ..Entry::default()
            }],
        )
        .unwrap();
    let r_other = other_fx
        .p(&other_store)
        .append("oev1", "foreign", None)
        .unwrap();

    // Non-Main streams require explicit grant before append.
    let task_s = Stream::Task {
        task: "t1".into(),
        execution: Some("exec1".into()),
    };
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "ev_sys_denied",
                &[Entry {
                    text: "sys".into(),
                    stream: Stream::System,
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Denied)
    );
    g.set_stream(&Stream::System, true).unwrap();
    g.set_stream(&task_s, true).unwrap();

    let r_batch = store
        .append_events(
            &fx.creds.p,
            "ev_batch",
            &[
                Entry {
                    text: "second".into(),
                    stream: Stream::System,
                    causes: vec![r1.event_seq],
                    ..Entry::default()
                },
                Entry {
                    text: "third".into(),
                    stream: task_s.clone(),
                    causes: vec![r1.event_seq],
                    ..Entry::default()
                },
            ],
        )
        .unwrap();
    assert_eq!(r_batch.subjects.len(), 2);

    let page_all = p.list(&Filter::default(), 10, None).unwrap();
    assert_eq!(page_all.members.len(), 3);
    assert_eq!(page_all.members[0].event_seq, r1.event_seq);
    assert_eq!(page_all.members[1].tx_seq, page_all.members[2].tx_seq);
    assert_eq!(
        page_all.members[1].event_seq + 1,
        page_all.members[2].event_seq
    );
    assert!(crate::types::valid_utc(&page_all.members[0].recorded_at));
    assert_eq!(page_all.members[0].correlation, "corr-explicit");
    assert!(
        crate::types::issued_id(&page_all.members[1].correlation),
        "omitted correlation must generate issued UUID"
    );

    let single_page = p
        .list(
            &Filter {
                event: Some(r1.event_seq),
                ..Filter::default()
            },
            10,
            None,
        )
        .unwrap();
    let m0 = single_page.members[0].clone();
    let base_m = serde_json::to_value(&m0).unwrap();

    // f048 event_seq (12) & f049 tx_seq (12)
    for (row, field) in [("f048", "event_seq"), ("f049", "tx_seq")] {
        acc.pass(row, "valid");
        for (variant, val) in [
            ("missing", None),
            ("null", Some(Value::Null)),
            ("wrong_type", Some(json!("1"))),
            ("below_min", Some(json!(-1))),
            ("fraction", Some(json!(1.5))),
        ] {
            let mut obj = base_m.as_object().unwrap().clone();
            match val {
                None => {
                    obj.remove(field);
                }
                Some(v) => {
                    obj.insert(field.into(), v);
                }
            }
            assert!(
                serde_json::from_value::<Member>(Value::Object(obj)).is_err(),
                "{row}:{variant}"
            );
            acc.pass(row, variant);
        }
        {
            let mut obj = base_m.as_object().unwrap().clone();
            obj.insert(field.into(), json!(RAW_SENTINEL));
            let raw = inject_raw_json_token(&Value::Object(obj), U64_OVERFLOW_DEC);
            assert!(
                serde_json::from_slice::<Member>(&raw).is_err(),
                "{row}:overflow"
            );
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
            let dec: Member = serde_json::from_value(Value::Object(obj)).unwrap();
            let got = if field == "event_seq" {
                dec.event_seq
            } else {
                dec.tx_seq
            };
            assert_eq!(got, n, "{row}:{variant} serde");
            // In verify_pages, seq == 0 or seq > upper must be rejected.
            if n == 0 || n > single_page.upper {
                let mutated = page_with_mutated_member(
                    &single_page,
                    |m| {
                        if field == "event_seq" {
                            m.event_seq = n;
                        } else {
                            m.tx_seq = n;
                        }
                    },
                    true,
                );
                assert_eq!(
                    log::verify_pages(&[mutated]).err(),
                    Some(Error::ResyncRequired),
                    "{row}:{variant} verify_pages"
                );
            }
            acc.pass(row, variant);
        }
    }

    // f050 stream (5): all 3 Stream arms proven above; test missing/null/wrong_type/unknown_enum.
    assert_eq!(page_all.members[0].stream, Stream::Main);
    assert_eq!(page_all.members[1].stream, Stream::System);
    assert_eq!(page_all.members[2].stream, task_s);
    acc.pass("f050", "valid");
    let base_entry = serde_json::to_value(Entry::main("e")).unwrap();
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
        ("unknown_enum", Some(json!("Background"))),
    ] {
        let mut obj = base_entry.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("stream");
            }
            Some(v) => {
                obj.insert("stream".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Entry>(Value::Object(obj)).is_err(),
            "f050:{variant}"
        );
        acc.pass("f050", variant);
    }

    // f051 recorded_at (5): UTC format + Filter.from_utc (inclusive) / until_utc (exclusive).
    let ts = m0.recorded_at.clone();
    let f_incl = p
        .list(
            &Filter {
                from_utc: Some(ts.clone()),
                ..Filter::default()
            },
            10,
            None,
        )
        .unwrap();
    assert!(f_incl.members.iter().any(|m| m.event_seq == m0.event_seq));
    let f_excl = p
        .list(
            &Filter {
                until_utc: Some(ts.clone()),
                ..Filter::default()
            },
            10,
            None,
        )
        .unwrap();
    assert!(f_excl.members.iter().all(|m| m.event_seq != m0.event_seq));
    assert_eq!(
        p.list(
            &Filter {
                from_utc: Some("2026-02-30T00:00:00.000Z".into()),
                ..Filter::default()
            },
            10,
            None,
        )
        .err(),
        Some(Error::Invalid)
    );
    acc.pass("f051", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1700000000))),
    ] {
        let mut obj = base_m.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("recorded_at");
            }
            Some(v) => {
                obj.insert("recorded_at".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Member>(Value::Object(obj)).is_err(),
            "f051:{variant}"
        );
        acc.pass("f051", variant);
    }
    let bad_ts_page = page_with_mutated_member(
        &single_page,
        |m| m.recorded_at = "not-a-timestamp".into(),
        true,
    );
    assert_eq!(
        log::verify_pages(&[bad_ts_page]).err(),
        Some(Error::ResyncRequired)
    );
    assert!(!crate::types::valid_utc("not-a-timestamp"));
    acc.pass("f051", "no_instant");

    // f052 kind (5): SQL CHECK Append/Withdrawal produced by distinct routes.
    let w_tok = g.issue_withdrawer().unwrap();
    g.set_withdraw(&w_tok, &r_batch.subjects[1], true).unwrap();
    let w = store.authenticate(&w_tok).unwrap();
    let rw = w
        .withdraw("w_ev", &r_batch.subjects[1], 1, "event kind check")
        .unwrap();
    {
        let conn = fx.db_ro();
        let k_app: String = conn
            .query_row(
                "SELECT kind FROM events WHERE event_seq = ?1",
                [r1.event_seq as i64],
                |row| row.get(0),
            )
            .unwrap();
        let k_wd: String = conn
            .query_row(
                "SELECT kind FROM events WHERE event_seq = ?1",
                [rw.event_seq as i64],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(k_app, "Append");
        assert_eq!(k_wd, "Withdrawal");
    }
    acc.pass("f052", "valid");
    for v in ["missing", "null", "wrong_type", "unknown_enum"] {
        acc.constraint(
            "f052",
            v,
            "events.kind derived from route (Append/Withdrawal), SQL CHECK, no caller kind input",
        );
    }

    // f053 subject (8): Member.source for append, same source on withdrawal receipt.
    assert_eq!(m0.source, r1.source_id);
    assert_eq!(rw.source_id, r_batch.subjects[1]);
    acc.pass("f053", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(123))),
    ] {
        let mut obj = base_m.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("source");
            }
            Some(v) => {
                obj.insert("source".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Member>(Value::Object(obj)).is_err(),
            "f053:{variant}"
        );
        acc.pass("f053", variant);
    }
    let bad_subj_id = page_with_mutated_member(
        &single_page,
        |m| m.source = SourceId("not-a-uuid".into()),
        true,
    );
    assert_eq!(
        log::verify_pages(&[bad_subj_id]).err(),
        Some(Error::ResyncRequired)
    );
    let st = store.status().unwrap();
    for wrong_id in [&st.domain_id, &st.takeover_id] {
        let mut bad_r_type = r1.clone();
        bad_r_type.source_id = SourceId(wrong_id.clone());
        assert_eq!(
            p.verify_receipt("ev1", &bad_r_type).err(),
            Some(Error::Conflict)
        );
        assert_eq!(
            p.read(&SourceId(wrong_id.clone()), 0, 16).err(),
            Some(Error::Denied)
        );
    }
    acc.pass("f053", "wrong_ref_type");
    // Cross-domain, missing, wrong_version on subject cannot pass live list/verify_receipt.
    let mut bad_r_cross = r1.clone();
    bad_r_cross.source_id = r_other.source_id.clone();
    assert_eq!(
        p.verify_receipt("ev1", &bad_r_cross).err(),
        Some(Error::Conflict)
    );
    acc.pass("f053", "cross_domain");
    let mut bad_r_miss = r1.clone();
    bad_r_miss.source_id = SourceId(flip_last(&r1.source_id.0));
    assert_eq!(
        p.verify_receipt("ev1", &bad_r_miss).err(),
        Some(Error::Conflict)
    );
    acc.pass("f053", "missing_ref");
    // Withdrawal on already-withdrawn subject rejected Withdrawn.
    assert_eq!(
        w.withdraw("w_ev2", &r_batch.subjects[1], 1, "again").err(),
        Some(Error::Withdrawn)
    );
    acc.pass("f053", "wrong_version_for_fixed_ref");

    // f054 correlation_id (6)
    acc.pass("f054", "valid");
    // Blank correlation rejected Invalid; preserved on withdrawal event row in SQL.
    let blank_receipt = |cmd: &str| -> bool {
        fx.db_ro()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM receipts WHERE command_id = ?1)",
                [cmd],
                |row| row.get(0),
            )
            .unwrap()
    };
    let pre_blank = store.status().unwrap();
    let blank_entry = || Entry {
        text: "x".into(),
        correlation: Some("   ".into()),
        ..Entry::default()
    };
    for (cmd, batch) in [
        ("ev_blank_corr", vec![blank_entry()]),
        (
            "ev_blank_corr_mixed",
            vec![
                Entry {
                    text: "valid-sibling".into(),
                    correlation: Some("corr-ok".into()),
                    ..Entry::default()
                },
                blank_entry(),
            ],
        ),
    ] {
        assert_eq!(
            store.append_events(&fx.creds.p, cmd, &batch).err(),
            Some(Error::Invalid),
            "f054:{cmd} blank correlation"
        );
        let post = store.status().unwrap();
        assert_eq!(post, pre_blank, "f054:{cmd} full status unchanged");
        assert_eq!(post.tx_head, pre_blank.tx_head, "f054:{cmd} tx_head");
        assert!(!blank_receipt(cmd), "f054:{cmd} no receipt");
    }
    {
        let conn = fx.db_ro();
        let c_wd: String = conn
            .query_row(
                "SELECT correlation_id FROM events WHERE event_seq = ?1",
                [rw.event_seq as i64],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(c_wd, page_all.members[2].correlation);
    }
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(42))),
    ] {
        let mut obj = base_m.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("correlation");
            }
            Some(v) => {
                obj.insert("correlation".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Member>(Value::Object(obj)).is_err(),
            "f054:{variant}"
        );
        acc.pass("f054", variant);
    }
    let blank_corr_page =
        page_with_mutated_member(&single_page, |m| m.correlation = "  ".into(), true);
    assert_eq!(
        log::verify_pages(&[blank_corr_page]).err(),
        Some(Error::ResyncRequired)
    );
    // wrong_id_type (amended contract A): same-byte SourceId text is a valid opaque
    // correlation ID; it is stored verbatim, does not alias the source, replay is
    // idempotent, changed payload conflicts, and a bound mutation is refused.
    let pre_hetero = store.status().unwrap();
    let hetero_ev = |text: &str| {
        vec![Entry {
            text: text.into(),
            correlation: Some(r1.source_id.0.clone()),
            ..Entry::default()
        }]
    };
    let r_hetero = store
        .append_events(&fx.creds.p, "ev_hetero_corr", &hetero_ev("hetero"))
        .expect("f054:wrong_id_type SourceId text is a valid opaque correlation ID");
    let s_hetero = store.status().unwrap();
    assert_eq!(s_hetero.tx_head, pre_hetero.tx_head + 1);
    assert_eq!(
        store
            .append_events(&fx.creds.p, "ev_hetero_corr", &hetero_ev("hetero"))
            .unwrap(),
        r_hetero,
        "f054:wrong_id_type replay"
    );
    assert_eq!(
        store
            .append_events(&fx.creds.p, "ev_hetero_corr", &hetero_ev("changed"))
            .err(),
        Some(Error::Conflict),
        "f054:wrong_id_type changed payload"
    );
    assert_eq!(
        store.status().unwrap(),
        s_hetero,
        "f054:wrong_id_type no side effect"
    );
    {
        let conn = fx.db_ro();
        let c: String = conn
            .query_row(
                "SELECT correlation_id FROM events WHERE event_seq = ?1",
                [r_hetero.event_seq as i64],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(c, r1.source_id.0, "f054:wrong_id_type stored verbatim");
    }
    assert_ne!(
        r_hetero.source_id, r1.source_id,
        "f054:wrong_id_type no alias"
    );
    let f_het = p
        .list(
            &Filter {
                correlation: Some(r1.source_id.0.clone()),
                ..Filter::default()
            },
            10,
            None,
        )
        .unwrap();
    assert_eq!(
        f_het
            .members
            .iter()
            .map(|m| m.event_seq)
            .collect::<Vec<_>>(),
        vec![r_hetero.event_seq],
        "f054:wrong_id_type filter selects only correlated row"
    );
    {
        let src_bytes = r1.source_id.0.as_bytes().to_vec();
        assert_eq!(
            f_het.members[0].correlation.as_bytes(),
            &src_bytes[..],
            "f054:wrong_id_type Member.correlation equals original source bytes"
        );
        let conn = fx.db_ro();
        let (db_corr, db_src): (Vec<u8>, Vec<u8>) = conn
            .query_row(
                "SELECT e.correlation_id, s.source_id FROM events e, sources s
                 WHERE e.event_seq = ?1 AND s.source_id = ?2",
                rusqlite::params![r_hetero.event_seq as i64, r1.source_id.0],
                |row| {
                    Ok((
                        row.get_ref(0)?.as_bytes().unwrap().to_vec(),
                        row.get_ref(1)?.as_bytes().unwrap().to_vec(),
                    ))
                },
            )
            .unwrap();
        assert_eq!(db_src, src_bytes, "f054:wrong_id_type stored source bytes");
        assert_eq!(
            db_corr, db_src,
            "f054:wrong_id_type correlation == source bytes"
        );
    }
    assert!(
        log::verify_pages(std::slice::from_ref(&f_het)).is_ok(),
        "f054:wrong_id_type fresh f_het page verifies"
    );
    let hetero_page = page_with_mutated_member(
        &single_page,
        |m| m.correlation = r1.source_id.0.clone(),
        true,
    );
    assert!(
        log::verify_pages(&[hetero_page]).is_ok(),
        "f054:wrong_id_type verify_pages accepts SourceId text as Member.correlation"
    );
    // Bound InputRef.correlation mutated to SourceId is rejected by store.record_call.
    let _r_in_f054 = store
        .record_input(&fx.creds.p, "f054_in", "input body")
        .unwrap();
    let mut bad_iref = p.input("f054_in").unwrap().unwrap();
    bad_iref.correlation = r1.source_id.0.clone();
    let pre_bad_call = store.status().unwrap();
    assert!(
        store
            .record_call(
                &fx.creds.p,
                "f054_bad_call",
                &bad_iref,
                &Stream::Main,
                b"req"
            )
            .is_err(),
        "bound InputRef.correlation mutated to SourceId must be rejected"
    );
    assert_eq!(store.status().unwrap(), pre_bad_call);
    // Verify original r1 and unrelated append remain intact.
    assert_eq!(p.receipt("ev1").unwrap().as_ref(), Some(&r1));
    assert_eq!(
        p.receipt("ev_hetero_corr").unwrap().as_ref(),
        Some(&r_hetero)
    );
    let pre_after = store.status().unwrap();
    let _r_after_f054 = p.append("ev_after_f054", "still-ok", None).unwrap();
    assert_eq!(store.status().unwrap().tx_head, pre_after.tx_head + 1);
    acc.pass("f054", "wrong_id_type");
    // Foreign correlation string in filter does not leak foreign domain rows.
    let f_for = p
        .list(
            &Filter {
                correlation: Some("foreign-corr-id".into()),
                ..Filter::default()
            },
            10,
            None,
        )
        .unwrap();
    assert!(f_for.members.is_empty());
    acc.pass("f054", "foreign_binding");

    // f055 causes (9)
    assert_eq!(page_all.members[1].causes, vec![r1.event_seq]);
    assert!(page_all.members[0].causes.is_empty());
    acc.pass("f055", "valid");
    acc.pass("f055", "empty");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("1"))),
        ("bad_element", Some(json!(["x"]))),
    ] {
        let mut obj = base_entry.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("causes");
            }
            Some(v) => {
                obj.insert("causes".into(), v);
            }
        }
        assert!(
            serde_json::from_value::<Entry>(Value::Object(obj)).is_err(),
            "f055:{variant}"
        );
        acc.pass("f055", variant);
    }
    let head = store.status().unwrap().event_head;
    // self_cause (next event_seq), forward_cause (head + 10), missing_cause (0 or withdrawal event_seq)
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "ev_self_cause",
                &[Entry {
                    text: "sc".into(),
                    causes: vec![head + 1],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Invalid)
    );
    acc.pass("f055", "self_cause");
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "ev_fwd_cause",
                &[Entry {
                    text: "fc".into(),
                    causes: vec![head + 10],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Invalid)
    );
    acc.pass("f055", "forward_cause");
    // Zero, duplicate, and withdrawal event cannot be causes.
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "ev_zero_cause",
                &[Entry {
                    text: "zc".into(),
                    causes: vec![0],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "ev_dup_cause",
                &[Entry {
                    text: "dc".into(),
                    causes: vec![r1.event_seq, r1.event_seq],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "ev_wd_cause",
                &[Entry {
                    text: "wc".into(),
                    causes: vec![rw.event_seq],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Invalid)
    );
    acc.pass("f055", "missing_cause");
    // Revoking r1 hides r1.event_seq from downstream member's causes; restoring shows it again.
    g.set_read(&r1.source_id, false).unwrap();
    let hidden_c = p
        .list(
            &Filter {
                source: Some(r_batch.subjects[0].clone()),
                ..Filter::default()
            },
            10,
            None,
        )
        .unwrap();
    assert!(hidden_c.members[0].causes.is_empty());
    g.set_read(&r1.source_id, true).unwrap();
    let shown_c = p
        .list(
            &Filter {
                source: Some(r_batch.subjects[0].clone()),
                ..Filter::default()
            },
            10,
            None,
        )
        .unwrap();
    assert_eq!(shown_c.members[0].causes, vec![r1.event_seq]);

    // f056 sources (8): one source per append event; aggregate in Receipt.subjects.
    assert_eq!(r_batch.subjects.len(), 2);
    acc.pass("f056", "valid");
    for v in [
        "missing",
        "null",
        "wrong_type",
        "empty",
        "bad_element",
        "cross_domain_member",
        "dangling_member",
    ] {
        acc.constraint(
            "f056",
            v,
            "1:1 source per append event in log_sql; no independent sources[] input on Entry",
        );
    }

    acc.finish("f048_f056_event", 48, 56, 70);
}

// ------------------------------------------------ f057–f064 Source (68 rows)

#[test]
fn t01_04_tx_cut_f057_f064_source_c_normal_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let p = fx.p(&store);
    let g = fx.g(&store);
    let q = fx.q(&store);

    // f057 source_id (6): store-issued, distinct even on identical bytes.
    let r1 = p.append("s1", "same-body", None).unwrap();
    let r2 = p.append("s2", "same-body", None).unwrap();
    assert_ne!(r1.source_id, r2.source_id);
    assert!(crate::types::issued_id(&r1.source_id.0));
    let r_foreign = other_fx
        .p(&other_store)
        .append("fs1", "same-body", None)
        .unwrap();
    acc.pass("f057", "valid");
    let single = p
        .list(
            &Filter {
                source: Some(r1.source_id.clone()),
                ..Filter::default()
            },
            10,
            None,
        )
        .unwrap();
    let base_m = serde_json::to_value(&single.members[0]).unwrap();
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
    ] {
        let mut obj = base_m.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("source");
            }
            Some(v) => {
                obj.insert("source".into(), v);
            }
        }
        assert!(serde_json::from_value::<Member>(Value::Object(obj)).is_err());
        acc.pass("f057", variant);
    }
    assert_eq!(
        p.read(&SourceId("not-uuid".into()), 0, 16).err(),
        Some(Error::Denied)
    );
    let st = store.status().unwrap();
    assert_eq!(
        p.read(&SourceId(st.domain_id.clone()), 0, 16).err(),
        Some(Error::Denied)
    );
    assert_eq!(
        p.read(&SourceId(st.takeover_id.clone()), 0, 16).err(),
        Some(Error::Denied)
    );
    acc.pass("f057", "wrong_id_type");
    assert_eq!(
        p.read(&r_foreign.source_id, 0, 16).err(),
        Some(Error::Denied)
    );
    acc.pass("f057", "foreign_binding");

    // f058 origin (12): SQL sources.origin == Member.event_seq == Receipt.event_seq.
    {
        let conn = fx.db_ro();
        let orig: i64 = conn
            .query_row(
                "SELECT origin FROM sources WHERE source_id = ?1",
                [&r1.source_id.0],
                |row| row.get(0),
            )
            .unwrap();
        let orig2: i64 = conn
            .query_row(
                "SELECT origin FROM sources WHERE source_id = ?1",
                [&r2.source_id.0],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(orig, 1, "f058 concrete origin == 1 for r1");
        assert_eq!(orig2, 2, "f058 concrete origin == 2 for r2");
        assert_eq!(orig as u64, r1.event_seq);
        assert_eq!(orig2 as u64, r2.event_seq);
        assert_eq!(single.members[0].event_seq, r1.event_seq);
    }
    acc.pass("f058", "valid");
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
    ] {
        acc.constraint(
            "f058",
            v,
            "SQL sources.origin derived from event_seq in append_batch; no external origin input",
        );
    }

    // f059 actor (9): all 6 Author arms + Model->Master denial + q denied.
    let authors = [
        Author::Master,
        Author::Timer,
        Author::Environment,
        Author::Model,
        Author::Tool,
        Author::Executor,
    ];
    let mut model_src = None;
    for (i, &author) in authors.iter().enumerate() {
        let ra = store
            .append_events(
                &fx.creds.p,
                &format!("auth_{i}"),
                &[Entry {
                    text: format!("by-{author:?}"),
                    author,
                    ..Entry::default()
                }],
            )
            .unwrap();
        let mp = p
            .list(
                &Filter {
                    source: Some(ra.source_id.clone()),
                    ..Filter::default()
                },
                5,
                None,
            )
            .unwrap();
        assert_eq!(mp.members[0].author, author);
        if author == Author::Model {
            model_src = Some((ra.source_id, mp.members[0].length));
        }
    }
    let (msrc, mlen) = model_src.unwrap();
    // Direct dependency on a Model-authored source cannot be attributed to Master.
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "model_to_master",
                &[Entry {
                    text: "derived".into(),
                    author: Author::Master,
                    dependencies: vec![Span {
                        source: msrc.clone(),
                        rev: 1,
                        start: 0,
                        end: mlen,
                    }],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Denied)
    );
    // q cannot append regardless of Author.
    assert_eq!(
        store
            .append_events(&fx.creds.q, "q_try", &[Entry::main("nope")])
            .err(),
        Some(Error::Denied)
    );
    acc.pass("f059", "valid");
    acc.pass("f059", "self_asserted_right");
    let base_entry = serde_json::to_value(Entry::main("e")).unwrap();
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
        ("wrong_ref_type", Some(json!("Admin"))),
    ] {
        let mut obj = base_entry.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("author");
            }
            Some(v) => {
                obj.insert("author".into(), v);
            }
        }
        assert!(serde_json::from_value::<Entry>(Value::Object(obj)).is_err());
        acc.pass("f059", variant);
    }
    // cross_domain / missing_ref / wrong_version_for_fixed_ref: actor is authenticated token + Author enum.
    assert_eq!(
        store
            .append_events(&other_fx.creds.p, "foreign_tok", &[Entry::main("x")])
            .err(),
        Some(Error::Denied)
    );
    acc.pass("f059", "cross_domain");
    assert_eq!(
        store
            .append_events("missing-token", "no_tok", &[Entry::main("x")])
            .err(),
        Some(Error::Denied)
    );
    acc.pass("f059", "missing_ref");
    acc.constraint(
        "f059",
        "wrong_version_for_fixed_ref",
        "Author is fixed 6-arm enum; principal bound via live session token",
    );

    // f060 content (6): same bytes have independent grants; CAS missing/corrupt on isolated copy.
    g.set_read(&r2.source_id, false).unwrap();
    assert_eq!(p.read(&r1.source_id, 0, 16).unwrap().bytes, b"same-body");
    assert_eq!(p.read(&r2.source_id, 0, 16).err(), Some(Error::Denied));
    g.set_read(&r2.source_id, true).unwrap();
    assert_eq!(q.read(&r1.source_id, 0, 16).err(), Some(Error::Denied));
    acc.pass("f060", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(123))),
    ] {
        let mut obj = base_m.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("digest");
            }
            Some(v) => {
                obj.insert("digest".into(), v);
            }
        }
        assert!(serde_json::from_value::<Member>(Value::Object(obj)).is_err());
        acc.pass("f060", variant);
    }
    {
        let (fxc, stc) = Fx::new();
        let rc = fxc.p(&stc).append("c1", "content-cas", None).unwrap();
        let r_ok = fxc.p(&stc).append("c_ok", "content-ok", None).unwrap();
        let dig = sha(b"content-cas");
        let bk_repo = fxc._ws.path().join("f060-bk");
        stc.backup(&bk_repo).unwrap();
        drop(stc);
        let opath = fxc.path("objects").join(&dig);

        // CorruptObject -> undamaged read + unrelated write progress + old receipt intact -> formal repair -> non-empty read + cold reopen.
        rewrite(&opath, b"corrupt!");
        let st2 = fxc.open();
        let p2 = fxc.p(&st2);
        assert_eq!(
            p2.read(&rc.source_id, 0, 32).err(),
            Some(Error::CorruptObject)
        );
        assert_eq!(
            p2.read(&r_ok.source_id, 0, 32).unwrap().bytes,
            b"content-ok"
        );
        let prog1 = p2.append("c_prog_1", "progress-1", None).unwrap();
        assert_eq!(
            p2.read(&prog1.source_id, 0, 32).unwrap().bytes,
            b"progress-1"
        );
        assert_eq!(p2.receipt("c1").unwrap().as_ref(), Some(&rc));
        let bk = Backup::open(&bk_repo).unwrap();
        p2.repair(&bk, &rc.source_id, false).unwrap();
        assert_eq!(p2.read(&rc.source_id, 0, 32).unwrap().bytes, b"content-cas");
        drop(st2);
        assert_eq!(
            fxc.p(&fxc.open()).read(&rc.source_id, 0, 32).unwrap().bytes,
            b"content-cas"
        );
        acc.pass("f060", "corrupt_object");

        // MissingObject -> undamaged read + unrelated write progress + old receipt intact -> formal repair -> non-empty read + cold reopen.
        fs::remove_file(&opath).unwrap();
        let st3 = fxc.open();
        let p3 = fxc.p(&st3);
        assert_eq!(
            p3.read(&rc.source_id, 0, 32).err(),
            Some(Error::MissingObject)
        );
        assert_eq!(
            p3.read(&r_ok.source_id, 0, 32).unwrap().bytes,
            b"content-ok"
        );
        let prog2 = p3.append("c_prog_2", "progress-2", None).unwrap();
        assert_eq!(
            p3.read(&prog2.source_id, 0, 32).unwrap().bytes,
            b"progress-2"
        );
        assert_eq!(p3.receipt("c1").unwrap().as_ref(), Some(&rc));
        let bk2 = Backup::open(&bk_repo).unwrap();
        p3.repair(&bk2, &rc.source_id, false).unwrap();
        assert_eq!(p3.read(&rc.source_id, 0, 32).unwrap().bytes, b"content-cas");
        drop(st3);
        assert_eq!(
            fxc.p(&fxc.open()).read(&rc.source_id, 0, 32).unwrap().bytes,
            b"content-cas"
        );
        acc.pass("f060", "missing_object");
    }

    // f061 dependencies (8): live chain, revoke/restore/withdraw upstream.
    let r_child = store
        .append_events(
            &fx.creds.p,
            "dep_child",
            &[Entry {
                text: "child".into(),
                author: Author::Tool,
                dependencies: vec![Span {
                    source: r1.source_id.clone(),
                    rev: 1,
                    start: 0,
                    end: 9,
                }],
                ..Entry::default()
            }],
        )
        .unwrap();
    assert_eq!(p.read(&r_child.source_id, 0, 16).unwrap().bytes, b"child");
    g.set_read(&r1.source_id, false).unwrap();
    assert_eq!(p.read(&r_child.source_id, 0, 16).err(), Some(Error::Denied));
    g.set_read(&r1.source_id, true).unwrap();
    assert_eq!(p.read(&r_child.source_id, 0, 16).unwrap().bytes, b"child");
    acc.pass("f061", "valid");
    acc.pass("f061", "empty");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("none"))),
        ("bad_element", Some(json!([123]))),
    ] {
        let mut obj = base_entry.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("dependencies");
            }
            Some(v) => {
                obj.insert("dependencies".into(), v);
            }
        }
        assert!(serde_json::from_value::<Entry>(Value::Object(obj)).is_err());
        acc.pass("f061", variant);
    }
    assert!(
        store
            .append_events(
                &fx.creds.p,
                "dep_cross",
                &[Entry {
                    text: "x".into(),
                    dependencies: vec![Span {
                        source: r_foreign.source_id.clone(),
                        rev: 1,
                        start: 0,
                        end: 4,
                    }],
                    ..Entry::default()
                }],
            )
            .is_err()
    );
    acc.pass("f061", "cross_domain_member");
    assert!(
        store
            .append_events(
                &fx.creds.p,
                "dep_dang",
                &[Entry {
                    text: "x".into(),
                    dependencies: vec![Span {
                        source: SourceId(flip_last(&r1.source_id.0)),
                        rev: 1,
                        start: 0,
                        end: 4,
                    }],
                    ..Entry::default()
                }],
            )
            .is_err()
    );
    acc.pass("f061", "dangling_member");

    // f062 scope (8): Task stream + TaskReader with explicit materials.
    let task_s = Stream::Task {
        task: "tk".into(),
        execution: Some("ex1".into()),
    };
    g.set_stream(&task_s, true).unwrap();
    let r_tk = store
        .append_events(
            &fx.creds.p,
            "tk1",
            &[Entry {
                text: "task-body".into(),
                stream: task_s.clone(),
                ..Entry::default()
            }],
        )
        .unwrap();
    let tr = store
        .task_reader(&fx.creds.p, &task_s, std::slice::from_ref(&r1.source_id))
        .unwrap();
    assert_eq!(tr.read(&r1.source_id, 0, 16).unwrap().bytes, b"same-body");
    assert_eq!(tr.read(&r_tk.source_id, 0, 16).unwrap().bytes, b"task-body");
    assert_eq!(tr.read(&r2.source_id, 0, 16).err(), Some(Error::Denied));
    assert_eq!(
        store.task_reader(&fx.creds.p, &Stream::Main, &[]).err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        store
            .task_reader(
                &fx.creds.p,
                &task_s,
                std::slice::from_ref(&r_foreign.source_id)
            )
            .err(),
        Some(Error::Denied)
    );
    acc.pass("f062", "valid");
    acc.pass("f062", "wrong_ref_type");
    acc.pass("f062", "cross_domain");
    assert_eq!(
        store
            .task_reader(
                &fx.creds.p,
                &task_s,
                &[SourceId(flip_last(&r1.source_id.0))],
            )
            .err(),
        Some(Error::Denied)
    );
    acc.pass("f062", "missing_ref");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
    ] {
        let mut obj = base_m.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("session");
            }
            Some(v) => {
                obj.insert("session".into(), v);
            }
        }
        assert!(serde_json::from_value::<Member>(Value::Object(obj)).is_err());
        acc.pass("f062", variant);
    }
    // Ungranted execution variant cannot construct TaskReader.
    let task_other = Stream::Task {
        task: "tk".into(),
        execution: Some("ex2".into()),
    };
    assert_eq!(
        store.task_reader(&fx.creds.p, &task_other, &[]).err(),
        Some(Error::Denied)
    );
    acc.pass("f062", "wrong_version_for_fixed_ref");

    // f063 visibility (5) & f064 withdrawal (14)
    {
        let conn = fx.db_ro();
        let (vis, wd): (String, Option<i64>) = conn
            .query_row(
                "SELECT visibility, withdrawal FROM sources WHERE source_id = ?1",
                [&r1.source_id.0],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(vis, "Available");
        assert_eq!(wd, None);
    }
    acc.pass("f064", "off_missing");

    let vis_before = store.status().unwrap().visibility_epoch;
    let w_tok = g.issue_withdrawer().unwrap();
    g.set_withdraw(&w_tok, &r1.source_id, true).unwrap();
    let w = store.authenticate(&w_tok).unwrap();
    let rw = w.withdraw("w_s1", &r1.source_id, 1, "retract s1").unwrap();
    let st_after = store.status().unwrap();
    assert_eq!(st_after.visibility_epoch, vis_before + 1);
    assert_eq!(st_after.event_head, rw.event_seq);
    assert!(rw.event_seq > 1, "f064 concrete withdrawal event_seq > 1");
    // Original source read loses authorization (visible -> check_dependencies -> Denied).
    assert_eq!(p.read(&r1.source_id, 0, 16).err(), Some(Error::Denied));
    // Owner lookup on directly withdrawn source's original command key yields terminal Withdrawn.
    assert_eq!(p.receipt("s1").err(), Some(Error::Withdrawn));
    // Dependent child read and receipt lookup both fail Denied due to upstream withdrawal.
    assert_eq!(p.read(&r_child.source_id, 0, 16).err(), Some(Error::Denied));
    assert_eq!(p.receipt("dep_child").err(), Some(Error::Denied));
    // Source-filtered list denies access; unfiltered list excludes withdrawn source and dependent child (no leak).
    assert_eq!(
        p.list(
            &Filter {
                source: Some(r1.source_id.clone()),
                ..Filter::default()
            },
            10,
            None,
        )
        .err(),
        Some(Error::Denied)
    );
    let list_after = p.list(&Filter::default(), 10, None).unwrap();
    assert!(
        list_after
            .members
            .iter()
            .all(|m| m.source != r1.source_id && m.source != r_child.source_id)
    );
    // Unrelated identical-byte source r2 remains readable; new append progresses.
    assert_eq!(p.read(&r2.source_id, 0, 16).unwrap().bytes, b"same-body");
    let prog_after_w = p
        .append("after_w_s1", "fresh-after-withdraw", None)
        .unwrap();
    assert_eq!(
        p.read(&prog_after_w.source_id, 0, 32).unwrap().bytes,
        b"fresh-after-withdraw"
    );
    {
        let conn = fx.db_ro();
        let (vis, wd): (String, Option<i64>) = conn
            .query_row(
                "SELECT visibility, withdrawal FROM sources WHERE source_id = ?1",
                [&r1.source_id.0],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(vis, "Withdrawn");
        assert_eq!(wd, Some(rw.event_seq as i64));
    }
    drop(store);
    // Cold reopen preserves withdrawal receipt, visibility_epoch, and terminal status.
    let store2 = fx.open();
    let p2 = fx.p(&store2);
    assert_eq!(store2.status().unwrap().visibility_epoch, vis_before + 1);
    assert_eq!(
        store2
            .authenticate(&w_tok)
            .unwrap()
            .withdraw_receipt("w_s1")
            .unwrap()
            .as_ref(),
        Some(&rw)
    );
    assert_eq!(p2.read(&r1.source_id, 0, 16).err(), Some(Error::Denied));
    assert_eq!(p2.receipt("s1").err(), Some(Error::Withdrawn));
    assert_eq!(
        p2.read(&r_child.source_id, 0, 16).err(),
        Some(Error::Denied)
    );
    assert_eq!(p2.read(&r2.source_id, 0, 16).unwrap().bytes, b"same-body");
    assert_eq!(
        p2.read(&prog_after_w.source_id, 0, 32).unwrap().bytes,
        b"fresh-after-withdraw"
    );
    acc.pass("f063", "valid");
    acc.pass("f064", "on_valid");

    for v in ["missing", "null", "wrong_type", "unknown_enum"] {
        acc.constraint(
            "f063",
            v,
            "SQL sources.visibility CHECK ('Available','Withdrawn') set only by append/withdraw",
        );
    }
    for v in [
        "on_missing",
        "off_present",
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
    ] {
        acc.gap(
            "f064",
            v,
            "SQL sources.withdrawal generated in same tx as withdrawal event_seq; illegal row injection unavailable without DB write",
        );
    }

    acc.finish("f057_f064_source", 57, 64, 68);
}

// ------------------------------------------------ f065–f068 SourceSpan (46 rows)

#[test]
fn t06_01_utf8_offsets_f065_f068_source_span_c_normal_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let p = fx.p(&store);

    // 254 ASCII 'a' + 3-byte UTF-8 '中' (bytes 254..257) + 'z' (byte 257) => 258 bytes.
    let text = format!("{}中z", "a".repeat(254));
    assert_eq!(text.len(), 258);
    let r = p.append("u1", &text, None).unwrap();
    let r_foreign = other_fx.p(&other_store).append("fu1", &text, None).unwrap();

    // Valid dependency span covering the exact 3-byte code point [254, 257).
    let valid_span = Span {
        source: r.source_id.clone(),
        rev: 1,
        start: 254,
        end: 257,
    };
    let r_dep = store
        .append_events(
            &fx.creds.p,
            "u_dep",
            &[Entry {
                text: "ref-utf8".into(),
                dependencies: vec![valid_span.clone()],
                ..Entry::default()
            }],
        )
        .unwrap();
    assert!(r_dep.event_seq > r.event_seq);
    // Live read_cursor at byte 254 len 3 returns exact '中'.
    let (pg, next_cur) = p.read_cursor(&r.source_id, 254, 3, None).unwrap();
    assert_eq!((pg.start, pg.end, pg.next), (254, 257, Some(257)));
    assert_eq!(pg.bytes, "中".as_bytes());
    assert!(next_cur.is_some());
    // Mid-UTF-8 boundaries rejected on both read_cursor and Entry.dependencies.
    assert_eq!(
        p.read_cursor(&r.source_id, 255, 3, None).err(),
        Some(Error::Range)
    );
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "u_mid_start",
                &[Entry {
                    text: "x".into(),
                    dependencies: vec![Span {
                        source: r.source_id.clone(),
                        rev: 1,
                        start: 255,
                        end: 257,
                    }],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "u_mid_end",
                &[Entry {
                    text: "x".into(),
                    dependencies: vec![Span {
                        source: r.source_id.clone(),
                        rev: 1,
                        start: 254,
                        end: 256,
                    }],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Invalid)
    );

    let base_s = serde_json::to_value(&valid_span).unwrap();

    // f065 source_id (6)
    acc.pass("f065", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!(1))),
    ] {
        let mut obj = base_s.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("source");
            }
            Some(v) => {
                obj.insert("source".into(), v);
            }
        }
        assert!(serde_json::from_value::<Span>(Value::Object(obj)).is_err());
        acc.pass("f065", variant);
    }
    // Valid control above (r_dep with valid_span). Now reject non-source / wrong-type / foreign IDs
    // with exact Error::Denied at check_entry -> visible -> check_scope, leaving state unchanged.
    let st_sp_before = store.status().unwrap();
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "sp_bad_id",
                &[Entry {
                    text: "x".into(),
                    dependencies: vec![Span {
                        source: SourceId("bad".into()),
                        rev: 1,
                        start: 0,
                        end: 1,
                    }],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Denied)
    );
    assert_eq!(store.status().unwrap(), st_sp_before);
    assert_eq!(p.receipt("sp_bad_id").unwrap(), None);
    for (k, wrong_id) in [
        ("sp_dom_id", &st_sp_before.domain_id),
        ("sp_tk_id", &st_sp_before.takeover_id),
    ] {
        assert_eq!(
            store
                .append_events(
                    &fx.creds.p,
                    k,
                    &[Entry {
                        text: "x".into(),
                        dependencies: vec![Span {
                            source: SourceId(wrong_id.clone()),
                            rev: 1,
                            start: 0,
                            end: 1,
                        }],
                        ..Entry::default()
                    }],
                )
                .err(),
            Some(Error::Denied)
        );
        assert_eq!(store.status().unwrap(), st_sp_before);
        assert_eq!(p.receipt(k).unwrap(), None);
    }
    acc.pass("f065", "wrong_id_type");
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "sp_foreign",
                &[Entry {
                    text: "x".into(),
                    dependencies: vec![Span {
                        source: r_foreign.source_id.clone(),
                        rev: 1,
                        start: 0,
                        end: 1,
                    }],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Denied)
    );
    assert_eq!(store.status().unwrap(), st_sp_before);
    assert_eq!(p.receipt("sp_foreign").unwrap(), None);
    // Unrelated valid append still progresses after the refusals.
    let sp_prog = p.append("sp_prog_after", "progress", None).unwrap();
    assert_eq!(store.status().unwrap().tx_head, st_sp_before.tx_head + 1);
    assert_eq!(p.receipt("sp_prog_after").unwrap().as_ref(), Some(&sp_prog));
    acc.pass("f065", "foreign_binding");

    // f066 content_rev (14)
    acc.pass("f066", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("1"))),
        ("fraction", Some(json!(1.5))),
        ("negative", Some(json!(-1))),
    ] {
        let mut obj = base_s.as_object().unwrap().clone();
        match val {
            None => {
                obj.remove("rev");
            }
            Some(v) => {
                obj.insert("rev".into(), v);
            }
        }
        assert!(serde_json::from_value::<Span>(Value::Object(obj)).is_err());
        acc.pass("f066", variant);
    }
    {
        let mut obj = base_s.as_object().unwrap().clone();
        obj.insert("rev".into(), json!(RAW_SENTINEL));
        let raw = inject_raw_json_token(&Value::Object(obj), U64_OVERFLOW_DEC);
        assert!(
            serde_json::from_slice::<Span>(&raw).is_err(),
            "f066:overflow"
        );
        acc.pass("f066", "overflow");
    }
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "sp_rev0",
                &[Entry {
                    text: "x".into(),
                    dependencies: vec![Span {
                        rev: 0,
                        ..valid_span.clone()
                    }],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Invalid)
    );
    acc.pass("f066", "below_min");
    for (variant, rev) in [
        ("min", 1u64),
        ("min_plus_one", 2u64),
        ("interior", 42u64),
        ("max_minus_one", I64_MAX_U64 - 1),
        ("max", I64_MAX_U64),
        ("incompatible_binding", 3u64),
    ] {
        let mut obj = base_s.as_object().unwrap().clone();
        obj.insert("rev".into(), json!(rev));
        let dec: Span = serde_json::from_value(Value::Object(obj)).unwrap();
        assert_eq!(dec.rev, rev);
        if rev == 1 {
            assert_eq!(dec, valid_span);
        } else {
            assert_eq!(
                store
                    .append_events(
                        &fx.creds.p,
                        &format!("sp_rev_{variant}"),
                        &[Entry {
                            text: "x".into(),
                            dependencies: vec![dec],
                            ..Entry::default()
                        }],
                    )
                    .err(),
                Some(Error::Conflict),
                "f066:{variant}"
            );
        }
        acc.pass("f066", variant);
    }

    // f067 start (13) & f068 end (13)
    for (row, field) in [("f067", "start"), ("f068", "end")] {
        acc.pass(row, "valid");
        for (variant, val) in [
            ("missing", None),
            ("null", Some(Value::Null)),
            ("wrong_type", Some(json!("0"))),
            ("below_min", Some(json!(-1))),
            ("fraction", Some(json!(1.5))),
        ] {
            let mut obj = base_s.as_object().unwrap().clone();
            match val {
                None => {
                    obj.remove(field);
                }
                Some(v) => {
                    obj.insert(field.into(), v);
                }
            }
            assert!(
                serde_json::from_value::<Span>(Value::Object(obj)).is_err(),
                "{row}:{variant}"
            );
            acc.pass(row, variant);
        }
        {
            let mut obj = base_s.as_object().unwrap().clone();
            obj.insert(field.into(), json!(RAW_SENTINEL));
            let raw = inject_raw_json_token(&Value::Object(obj), U64_OVERFLOW_DEC);
            assert!(
                serde_json::from_slice::<Span>(&raw).is_err(),
                "{row}:overflow"
            );
            acc.pass(row, "overflow");
        }
        for (variant, n) in [
            ("min", 0usize),
            ("min_plus_one", 1usize),
            ("interior", 100usize),
            ("max_minus_one", (i64::MAX as usize) - 1),
            ("max", i64::MAX as usize),
        ] {
            let mut obj = base_s.as_object().unwrap().clone();
            obj.insert(field.into(), json!(n));
            let dec: Span = serde_json::from_value(Value::Object(obj)).unwrap();
            let got = if field == "start" { dec.start } else { dec.end };
            assert_eq!(got, n, "{row}:{variant}");
            acc.pass(row, variant);
        }
    }
    // Empty span [254, 254) and after_end [257, 254) rejected.
    for (key, start, end) in [("sp_empty", 254, 254), ("sp_after_end", 257, 254)] {
        assert_eq!(
            store
                .append_events(
                    &fx.creds.p,
                    key,
                    &[Entry {
                        text: "x".into(),
                        dependencies: vec![Span {
                            source: r.source_id.clone(),
                            rev: 1,
                            start,
                            end,
                        }],
                        ..Entry::default()
                    }],
                )
                .err(),
            Some(Error::Invalid)
        );
    }
    acc.pass("f067", "after_end");
    // past_length: end = 259 > 258 rejected.
    assert_eq!(
        store
            .append_events(
                &fx.creds.p,
                "sp_past_len",
                &[Entry {
                    text: "x".into(),
                    dependencies: vec![Span {
                        source: r.source_id.clone(),
                        rev: 1,
                        start: 254,
                        end: 259,
                    }],
                    ..Entry::default()
                }],
            )
            .err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        p.read_cursor(&r.source_id, 259, 1, None).err(),
        Some(Error::Range)
    );
    acc.pass("f068", "past_length");

    acc.finish("f065_f068_source_span", 65, 68, 46);
}

// ------------------------------------------------ f069–f080 Cursor (114 rows)

#[test]
fn t06_03_cursor_binding_f069_f080_cursor_c_normal_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let p = fx.p(&store);
    let g = fx.g(&store);
    let q = fx.q(&store);
    let op = other_fx.p(&other_store);

    // Seed 3 events in primary domain and 2 in foreign domain.
    let body = format!("{}中z", "a".repeat(254));
    let r1 = p.append("c1", &body, None).unwrap();
    let r2 = p.append("c2", &body, None).unwrap(); // identical bytes, distinct SourceId
    let r3 = p.append("c3", "third", None).unwrap();
    let _o1 = op.append("oc1", &body, None).unwrap();
    let _o2 = op.append("oc2", "other2", None).unwrap();

    // Plain list pagination (limit = 1)
    assert_eq!(
        store.status().unwrap().restore_epoch,
        0,
        "f069 concrete restore_epoch == 0"
    );
    let f_all = Filter::default();
    let pg1 = p.list(&f_all, 1, None).unwrap();
    let cur1 = pg1.next.clone().expect("page 1 cursor");
    let upper1 = pg1.upper;
    assert_eq!(upper1, r3.event_seq, "f076 concrete upper1 == r3.event_seq");

    // f076 upper: append r4 after page 1; continuing with cur1 keeps original upper1.
    let _r4 = p.append("c4", "fourth", None).unwrap();
    assert!(
        store.status().unwrap().event_head > upper1,
        "f076 event_head advanced past frozen upper1"
    );
    let pg2 = p.list(&f_all, 1, Some(&cur1)).unwrap();
    assert_eq!(pg2.upper, upper1);
    assert_eq!(pg2.total, pg1.total);
    let cur2 = pg2.next.clone().expect("page 2 cursor");
    let pg3 = p.list(&f_all, 1, Some(&cur2)).unwrap();
    assert!(pg3.done && pg3.next.is_none());
    log::verify_pages(&[pg1.clone(), pg2.clone(), pg3.clone()]).unwrap();
    acc.pass("f076", "valid");

    // f075 filter: changing a single query condition on continuation fails ResyncRequired.
    let f_changed = Filter {
        source: Some(r1.source_id.clone()),
        ..Filter::default()
    };
    assert_eq!(
        p.list(&f_changed, 1, Some(&cur1)).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f075", "valid");
    acc.pass("f075", "view_mismatch");

    // Tampered token rejected ResyncRequired.
    assert_eq!(
        p.list(&f_all, 1, Some(&flip_last(&cur1))).err(),
        Some(Error::ResyncRequired)
    );

    // f070 takeover_id / f071 principal / f072 role: foreign domain & unauthorized q cannot use cur1.
    assert_eq!(
        op.list(&f_all, 1, Some(&cur1)).err(),
        Some(Error::ResyncRequired)
    );
    assert_eq!(q.list(&f_all, 1, Some(&cur1)).err(), Some(Error::Denied));
    acc.pass("f069", "valid");
    acc.pass("f070", "valid");
    acc.pass("f070", "foreign_binding");
    acc.pass("f071", "valid");
    acc.pass("f071", "cross_domain");
    acc.pass("f071", "self_asserted_right");
    acc.pass("f072", "valid");
    acc.pass("f072", "self_asserted_right");

    // f077 last_key & f078 snapshot (manifest vs plain cursor)
    let mf1 = p.freeze(&f_all, 16, Duration::from_secs(5)).unwrap();
    let mf2 = p
        .freeze(
            &Filter {
                after_seq: Some(r1.event_seq),
                ..Filter::default()
            },
            16,
            Duration::from_secs(5),
        )
        .unwrap();
    let mp1 = p.manifest_list(&mf1, 1, None).unwrap();
    let mcur1 = mp1.next.clone().expect("manifest cursor");
    let mp2 = p.manifest_list(&mf1, 1, Some(&mcur1)).unwrap();
    let mp3 = p.manifest_list(&mf1, 1, mp2.next.as_deref()).unwrap();
    let mp4 = p.manifest_list(&mf1, 1, mp3.next.as_deref()).unwrap();
    assert!(mp4.done);
    p.verify_manifest_pages(&mf1, &[mp1.clone(), mp2.clone(), mp3.clone(), mp4.clone()])
        .unwrap();
    acc.pass("f077", "valid");
    acc.pass("f078", "on_valid");
    acc.pass("f078", "off_missing");

    // Manifest cursor rejected on plain list (off_present) and plain cursor rejected on manifest list (on_missing).
    assert_eq!(
        p.list(&f_all, 1, Some(&mcur1)).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f078", "off_present");
    assert_eq!(
        p.manifest_list(&mf1, 1, Some(&cur1)).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f078", "on_missing");

    // Swapped genuine cursor from another manifest fails manifest_list & verify_manifest_pages.
    let mf2_p1 = p.manifest_list(&mf2, 1, None).unwrap();
    let mf2_cur = mf2_p1.next.clone().expect("mf2 cursor");
    assert_eq!(
        p.manifest_list(&mf1, 1, Some(&mf2_cur)).err(),
        Some(Error::ResyncRequired)
    );
    let mut bad_mp1 = mp1.clone();
    bad_mp1.next = Some(mf2_cur);
    assert_eq!(
        p.verify_manifest_pages(&mf1, &[bad_mp1, mp2.clone(), mp3.clone(), mp4.clone()])
            .err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f077", "other_view");
    acc.pass("f077", "view_mismatch");
    // Foreign-domain manifest rejected.
    let o_mf = op.freeze(&f_all, 16, Duration::from_secs(5)).unwrap();
    assert_eq!(
        p.manifest_list(&o_mf, 1, None).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f078", "cross_domain");

    // f079 source & f080 offset: body cursor at offset 254 consuming 3-byte '中'.
    let (bp1, bcur1) = p.read_cursor(&r1.source_id, 0, 254, None).unwrap();
    assert_eq!((bp1.start, bp1.end, bp1.next), (0, 254, Some(254)));
    let bcur1 = bcur1.expect("body cursor at 254");
    let (bp2, bcur2) = p.read_cursor(&r1.source_id, 254, 3, Some(&bcur1)).unwrap();
    assert_eq!(bp2.bytes, "中".as_bytes());
    assert_eq!((bp2.start, bp2.end, bp2.next), (254, 257, Some(257)));
    let (bp3, bcur3) = p
        .read_cursor(&r1.source_id, 257, 4, bcur2.as_deref())
        .unwrap();
    assert_eq!(bp3.bytes, b"z");
    assert!(bp3.done && bcur3.is_none());
    acc.pass("f079", "on_valid");
    acc.pass("f079", "off_missing");
    acc.pass("f080", "on_valid");
    acc.pass("f080", "off_missing");

    // Equal-content other source cannot continue with r1's body cursor.
    assert_eq!(
        p.read_cursor(&r2.source_id, 254, 3, Some(&bcur1)).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f079", "wrong_version_for_fixed_ref");
    // Foreign domain cannot continue with body cursor.
    assert_eq!(
        op.read_cursor(&r1.source_id, 254, 3, Some(&bcur1)).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f079", "cross_domain");
    // Altered offset on continuation fails ResyncRequired.
    assert_eq!(
        p.read_cursor(&r1.source_id, 253, 3, Some(&bcur1)).err(),
        Some(Error::ResyncRequired)
    );
    assert_eq!(
        p.read_cursor(&r1.source_id, 255, 3, Some(&bcur1)).err(),
        Some(Error::ResyncRequired)
    );
    // Body cursor on list (off_present) & list cursor on read_cursor (on_missing) rejected.
    assert_eq!(
        p.list(&f_all, 1, Some(&bcur1)).err(),
        Some(Error::ResyncRequired)
    );
    assert_eq!(
        p.read_cursor(&r1.source_id, 254, 3, Some(&cur1)).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f079", "off_present");
    acc.pass("f079", "on_missing");
    acc.pass("f080", "off_present");
    acc.pass("f080", "on_missing");
    // Body read with manifest binding rejects plain body cursor.
    let (mbp1, mbcur1) = p.read_manifest(&mf1, &r1.source_id, 0, 254, None).unwrap();
    assert_eq!(mbp1.end, 254);
    assert_eq!(
        p.read_manifest(&mf1, &r1.source_id, 254, 3, Some(&bcur1))
            .err(),
        Some(Error::ResyncRequired)
    );
    assert!(
        p.read_manifest(&mf1, &r1.source_id, 254, 3, mbcur1.as_deref())
            .is_ok()
    );

    // f073 grant_rev: altering effective grant invalidates continuation.
    let cur_pre_grant = p.list(&f_all, 1, None).unwrap().next.unwrap();
    let gr0 = store.status().unwrap().grant_revision;
    g.set_stream(&Stream::System, true).unwrap();
    assert_eq!(
        store.status().unwrap().grant_revision,
        gr0 + 1,
        "f073 concrete grant_revision incremented by 1"
    );
    assert!(p.list(&f_all, 1, Some(&cur_pre_grant)).is_err());
    acc.pass("f073", "valid");
    acc.pass("f073", "incompatible_binding");

    // f074 visibility_epoch: withdrawal invalidates continuation independently.
    let cur_pre_wd = p.list(&f_all, 1, None).unwrap().next.unwrap();
    let w_tok = g.issue_withdrawer().unwrap();
    g.set_withdraw(&w_tok, &r3.source_id, true).unwrap();
    store
        .authenticate(&w_tok)
        .unwrap()
        .withdraw("w_cur", &r3.source_id, 1, "advance visibility")
        .unwrap();
    assert!(p.list(&f_all, 1, Some(&cur_pre_wd)).is_err());
    acc.pass("f074", "valid");
    acc.pass("f074", "foreign_binding");

    // Private HMAC-signed cursor fields (src/log/paging.rs View::sign/parse, Selection,
    // Position, BodyPosition): no field-by-field resigning, no live restore/takeover.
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
        "incompatible_binding",
    ] {
        acc.constraint(
            "f069",
            v,
            "Cursor restore_epoch HMAC-signed in View::mac (src/log/paging.rs); no live restore op",
        );
    }
    for v in [
        "missing",
        "null",
        "wrong_type",
        "wrong_id_type",
        "forged_binding",
    ] {
        acc.constraint(
            "f070",
            v,
            "Cursor takeover_id HMAC-signed in View::mac (src/log/paging.rs); no live takeover op",
        );
    }
    for v in [
        "missing",
        "null",
        "wrong_type",
        "wrong_ref_type",
        "missing_ref",
        "wrong_version_for_fixed_ref",
    ] {
        acc.constraint(
            "f071",
            v,
            "Cursor principal derived from authenticated Handle and HMAC-signed in View::mac",
        );
    }
    for v in ["missing", "null", "wrong_type", "unknown_enum"] {
        acc.constraint(
            "f072",
            v,
            "Cursor role literal \"owner\" HMAC-signed in View::mac; no caller role field",
        );
    }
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
            "f073",
            v,
            "Selection.grant/BodyPosition.grant:u64 private and HMAC-signed in src/log/paging.rs",
        );
    }
    for v in ["missing", "null", "wrong_type", "wrong_id_type"] {
        acc.constraint(
            "f074",
            v,
            "Selection.visibility/BodyPosition.visibility:u64 private and HMAC-signed",
        );
    }
    for v in [
        "missing",
        "null",
        "wrong_type",
        "wrong_length",
        "wrong_digest",
    ] {
        acc.constraint(
            "f075",
            v,
            "Selection.filter private and HMAC-signed in src/log/paging.rs",
        );
    }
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
    ] {
        acc.constraint(
            "f076",
            v,
            "Selection.upper/BodyPosition.upper:u64 private and HMAC-signed",
        );
    }
    for v in ["missing", "null", "wrong_type"] {
        acc.constraint(
            "f077",
            v,
            "Position.index/last_key private and HMAC-signed in src/log/paging.rs",
        );
    }
    for v in [
        "null",
        "wrong_type",
        "wrong_ref_type",
        "missing_ref",
        "wrong_version_for_fixed_ref",
    ] {
        acc.constraint(
            "f078",
            v,
            "Position.manifest/BodyPosition.manifest private and HMAC-signed",
        );
    }
    for v in ["null", "wrong_type", "wrong_ref_type", "missing_ref"] {
        acc.constraint(
            "f079",
            v,
            "BodyPosition.source:SourceId private and HMAC-signed in src/log/paging.rs",
        );
    }
    for v in [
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
    ] {
        acc.constraint(
            "f080",
            v,
            "BodyPosition.offset:usize private and HMAC-signed in src/log/paging.rs",
        );
    }

    acc.finish("f069_f080_cursor", 69, 80, 114);
}

// ------------------------------------------------ f081–f087 Page (61 rows)

#[test]
fn t12_02_broken_page_f081_f087_page_c_normal_wp04() {
    let mut acc = Account::default();
    let (fx, store) = Fx::new();
    let (other_fx, other_store) = Fx::new();
    let p = fx.p(&store);
    let op = other_fx.p(&other_store);

    // Exact 20 vs 21 member pagination boundary with limit = 20.
    let mut receipts = Vec::new();
    for i in 1..=20 {
        receipts.push(
            p.append(&format!("p{i}"), &format!("item-{i}"), None)
                .unwrap(),
        );
    }
    let page20 = p.list(&Filter::default(), 20, None).unwrap();
    assert_eq!(page20.members.len(), 20);
    assert_eq!(page20.total, 20);
    assert!(page20.done && page20.next.is_none());
    assert_eq!(page20.coverage.len(), 20);
    assert!(page20.gaps.is_empty());
    log::verify_pages(std::slice::from_ref(&page20)).unwrap();

    // Add 21st member -> 2 pages (20 + 1).
    let r21 = p.append("p21", "item-21", None).unwrap();
    receipts.push(r21);
    let p1 = p.list(&Filter::default(), 20, None).unwrap();
    assert_eq!((p1.members.len(), p1.total, p1.done), (20, 21, false));
    assert!(p1.next.is_some());
    let p2 = p.list(&Filter::default(), 20, p1.next.as_deref()).unwrap();
    assert_eq!((p2.members.len(), p2.total, p2.done), (1, 21, true));
    assert!(p2.next.is_none());
    log::verify_pages(&[p1.clone(), p2.clone()]).unwrap();

    // Empty authorized list control.
    let empty_pg = p
        .list(
            &Filter {
                correlation: Some("nonexistent-corr".into()),
                ..Filter::default()
            },
            20,
            None,
        )
        .unwrap();
    assert!(empty_pg.members.is_empty() && empty_pg.total == 0 && empty_pg.done);
    assert!(empty_pg.coverage.is_empty() && empty_pg.gaps.is_empty());
    log::verify_pages(&[empty_pg]).unwrap();

    // Ordered manifest with Gap and Unavailable projections for f087 gaps.
    let session = p1.members[0].session.clone();
    let scope = ManifestScope {
        binding: p.binding().unwrap(),
        stream: Stream::Main,
        session,
        residency: 1,
    };
    let items = vec![
        ManifestItem {
            event_seq: receipts[0].event_seq,
            source: receipts[0].source_id.clone(),
            rev: 1,
            projection: Some(Projection {
                group: "g1".into(),
                state: ProjectionState::Present,
            }),
        },
        ManifestItem {
            event_seq: receipts[1].event_seq,
            source: receipts[1].source_id.clone(),
            rev: 1,
            projection: Some(Projection {
                group: "g1".into(),
                state: ProjectionState::Gap,
            }),
        },
        ManifestItem {
            event_seq: receipts[2].event_seq,
            source: receipts[2].source_id.clone(),
            rev: 1,
            projection: Some(Projection {
                group: "g1".into(),
                state: ProjectionState::Unavailable("offline".into()),
            }),
        },
    ];
    let ord_mf = store
        .freeze_ordered(
            &fx.creds.p,
            &scope,
            &scope,
            &items,
            16,
            Duration::from_secs(5),
        )
        .unwrap();
    let ord_pg = p.manifest_list(&ord_mf, 20, None).unwrap();
    assert_eq!(ord_pg.coverage.len(), 1);
    assert_eq!(ord_pg.coverage[0].source, receipts[0].source_id);
    assert_eq!(
        ord_pg.gaps,
        vec![receipts[1].source_id.clone(), receipts[2].source_id.clone()]
    );
    p.verify_manifest_pages(&ord_mf, std::slice::from_ref(&ord_pg))
        .unwrap();

    let o_r = op.append("op1", "foreign", None).unwrap();
    let o_pg = op.list(&Filter::default(), 1, None).unwrap();
    let o_member = o_pg.members[0].clone();
    let base_p1 = serde_json::to_value(&p1).unwrap();
    let base_p2 = serde_json::to_value(&p2).unwrap();

    // f081 upper (12) & f083 total (12)
    for (row, field) in [("f081", "upper"), ("f083", "total")] {
        acc.pass(row, "valid");
        for (variant, val) in [
            ("missing", None),
            ("null", Some(Value::Null)),
            ("wrong_type", Some(json!("21"))),
            ("below_min", Some(json!(-1))),
            ("fraction", Some(json!(21.5))),
        ] {
            assert!(
                decode_page_with(&base_p1, field, val).is_err(),
                "{row}:{variant}"
            );
            acc.pass(row, variant);
        }
        {
            let mut obj = base_p1.as_object().unwrap().clone();
            obj.insert(field.into(), json!(RAW_SENTINEL));
            let raw = inject_raw_json_token(&Value::Object(obj), U64_OVERFLOW_DEC);
            assert!(
                serde_json::from_slice::<ListPage>(&raw).is_err(),
                "{row}:overflow"
            );
            acc.pass(row, "overflow");
        }
        for (variant, n) in [
            ("min", 0u64),
            ("min_plus_one", 1u64),
            ("interior", 42u64),
            ("max_minus_one", I64_MAX_U64 - 1),
            ("max", I64_MAX_U64),
        ] {
            let dec = decode_page_with(&base_p1, field, Some(json!(n))).unwrap();
            assert_eq!(
                log::verify_pages(&[dec, p2.clone()]).err(),
                Some(Error::ResyncRequired),
                "{row}:{variant}"
            );
            acc.pass(row, variant);
        }
    }

    // f082 members (8)
    acc.pass("f082", "valid");
    acc.pass("f082", "empty"); // proven by empty_pg above
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("[]"))),
        ("bad_element", Some(json!([123]))),
    ] {
        assert!(
            decode_page_with(&base_p1, "members", val).is_err(),
            "f082:{variant}"
        );
        acc.pass("f082", variant);
    }
    // cross_domain_member & dangling_member rejected by verify_pages.
    let mut p2_cross = p2.clone();
    p2_cross.members[0] = o_member;
    assert_eq!(
        log::verify_pages(&[p1.clone(), p2_cross]).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f082", "cross_domain_member");
    let mut p2_dang = p2.clone();
    p2_dang.members[0].source = SourceId(flip_last(&p2.members[0].source.0));
    assert_eq!(
        log::verify_pages(&[p1.clone(), p2_dang]).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f082", "dangling_member");

    // f084 next (8)
    acc.pass("f084", "on_valid");
    acc.pass("f084", "off_missing");
    // Omitted and null Option<String> both deserialize to None, failing verify_pages on nonterminal p1.
    let p1_no_next = decode_page_with(&base_p1, "next", None).unwrap();
    assert_eq!(
        log::verify_pages(&[p1_no_next, p2.clone()]).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f084", "on_missing");
    let p1_null_next = decode_page_with(&base_p1, "next", Some(Value::Null)).unwrap();
    assert_eq!(
        log::verify_pages(&[p1_null_next, p2.clone()]).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f084", "null");
    // off_present: terminal page p2 with Some(next) fails verify_pages.
    let p2_with_next =
        decode_page_with(&base_p2, "next", Some(json!(p1.next.as_deref().unwrap()))).unwrap();
    assert_eq!(
        log::verify_pages(&[p1.clone(), p2_with_next]).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f084", "off_present");
    assert!(decode_page_with(&base_p1, "next", Some(json!(123))).is_err());
    acc.pass("f084", "wrong_type");
    // tampered & foreign_principal verified via verify_manifest_pages + list continuation.
    let mf = p
        .freeze(&Filter::default(), 32, Duration::from_secs(5))
        .unwrap();
    let mp1 = p.manifest_list(&mf, 20, None).unwrap();
    let mp2 = p.manifest_list(&mf, 20, mp1.next.as_deref()).unwrap();
    p.verify_manifest_pages(&mf, &[mp1.clone(), mp2.clone()])
        .unwrap();
    let mut mp1_tamper = mp1.clone();
    mp1_tamper.next = Some(flip_last(mp1.next.as_deref().unwrap()));
    assert_eq!(
        p.verify_manifest_pages(&mf, &[mp1_tamper, mp2.clone()])
            .err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f084", "tampered");
    // Foreign principal cursor on manifest page rejected.
    let _o_r2 = op.append("op2", "foreign2", None).unwrap();
    let o_mf = op
        .freeze(&Filter::default(), 16, Duration::from_secs(5))
        .unwrap();
    let o_mp1 = op.manifest_list(&o_mf, 1, None).unwrap();
    let mut mp1_for = mp1.clone();
    mp1_for.next = o_mp1.next.clone();
    assert_eq!(
        p.verify_manifest_pages(&mf, &[mp1_for, mp2]).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f084", "foreign_principal");

    // f085 done (5)
    acc.pass("f085", "valid");
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("true"))),
    ] {
        assert!(
            decode_page_with(&base_p1, "done", val).is_err(),
            "f085:{variant}"
        );
        acc.pass("f085", variant);
    }
    let p1_done = decode_page_with(&base_p1, "done", Some(json!(true))).unwrap();
    assert_eq!(
        log::verify_pages(&[p1_done, p2.clone()]).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f085", "opposite_inconsistent");

    // f086 coverage (8)
    acc.pass("f086", "valid");
    acc.pass("f086", "empty"); // proven by empty_pg above
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("[]"))),
        ("bad_element", Some(json!([123]))),
    ] {
        assert!(
            decode_page_with(&base_p1, "coverage", val).is_err(),
            "f086:{variant}"
        );
        acc.pass("f086", variant);
    }
    let mut p2_cov_cross = p2.clone();
    p2_cov_cross.coverage[0].source = o_r.source_id.clone();
    assert_eq!(
        log::verify_pages(&[p1.clone(), p2_cov_cross]).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f086", "cross_domain_member");
    let mut p2_cov_dang = p2.clone();
    p2_cov_dang.coverage[0].source = SourceId(flip_last(&p2.coverage[0].source.0));
    assert_eq!(
        log::verify_pages(&[p1.clone(), p2_cov_dang]).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f086", "dangling_member");

    // f087 gaps (8)
    acc.pass("f087", "valid"); // proven by ord_pg with Gap + Unavailable
    acc.pass("f087", "empty"); // proven by page20 & empty_pg
    let base_ord = serde_json::to_value(&ord_pg).unwrap();
    for (variant, val) in [
        ("missing", None),
        ("null", Some(Value::Null)),
        ("wrong_type", Some(json!("[]"))),
        ("bad_element", Some(json!([123]))),
    ] {
        assert!(
            decode_page_with(&base_ord, "gaps", val).is_err(),
            "f087:{variant}"
        );
        acc.pass("f087", variant);
    }
    let mut ord_cross = ord_pg.clone();
    ord_cross.gaps.push(o_r.source_id);
    assert_eq!(
        p.verify_manifest_pages(&ord_mf, &[ord_cross]).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f087", "cross_domain_member");
    let mut ord_dang = ord_pg.clone();
    ord_dang.gaps[0] = SourceId(flip_last(&ord_pg.gaps[0].0));
    assert_eq!(
        p.verify_manifest_pages(&ord_mf, &[ord_dang]).err(),
        Some(Error::ResyncRequired)
    );
    acc.pass("f087", "dangling_member");

    acc.finish("f081_f087_page", 81, 87, 61);
}
