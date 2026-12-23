//! WP04 damage system path, independent object-health diagnostics, and lawful
//! repair (A2 + B2 + D).
//!
//! Exercises both queue-routed (`Queue::read`, `Queue::read_binary`,
//! `Queue::repair`, `Queue::object_health`, `Queue::diagnose`,
//! `Queue::supervisor`, `Queue::probe`, `Queue::control`, `Queue::stop`) and
//! direct `Store`/`Handle` (`Handle::read`, `Handle::read_binary`,
//! `Handle::attachment`, `Handle::repair`, `Handle::object_health`) paths over
//! the shared per-domain `reader.health` pending-fault marker on isolated
//! disposable domains `d` and healthy `e`.
//!
//! Scope notes and honest gaps:
//! - No active DB mutation is performed.
//! - Direct `Store`/`Handle` 10 s sample-freshness expiry (`Degraded` ->
//!   `Unknown` after TTL without synthetic clock control) is not slept out;
//!   fresh-sample `Degraded`, cold-reopen `Unknown`, `Recovering`, `Healthy`,
//!   and cleared-reopen `None` are all verified directly across both routes.

use crate::diagnostics::{Category, Component, ObjectHealth, Report, State};
use crate::queue::{Config, Lane, Phase, Queue};
use crate::{Backup, Credentials, Error, Handle, Receipt, SourceId, Status, Store, probe};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const C: &str = "c";
const C2: &str = "c2";
const C_U: &str = "c_u";
const T_LEN: usize = 600;
const TIMEOUT: Duration = Duration::from_secs(10);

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

fn flipped(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[0] ^= 0xFF;
    out
}

fn workspace() -> tempfile::TempDir {
    let mut b = tempfile::Builder::new();
    b.prefix("wp04-damage-");
    match std::env::var_os("WP04_TEST_ROOT").filter(|v| !v.is_empty()) {
        Some(root) => b.tempdir_in(root),
        None => b.tempdir(),
    }
    .expect("private workspace")
}

struct Fx {
    ws: tempfile::TempDir,
    dir: PathBuf,
    creds: Credentials,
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
            .open(dir.with_extension("creds.json"))
            .and_then(|mut f| f.write_all(&serde_json::to_vec(&creds).unwrap()))
            .expect("credentials file");
        (Fx { ws, dir, creds }, store)
    }

    fn obj(&self, digest: &str) -> PathBuf {
        self.dir.join("objects").join(digest)
    }

    fn open_store(&self) -> Store {
        Store::open(&self.dir).unwrap_or_else(|e| panic!("cold open: {e:?}"))
    }

    fn open_queue(&self) -> Queue {
        let cfg = Config {
            ttl: Duration::from_secs(30),
            ..Config::default()
        };
        Queue::open(&self.dir, cfg).unwrap_or_else(|e| panic!("Queue::open: {e:?}"))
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

fn field<'a>(report: &'a Report, name: &str) -> Option<&'a str> {
    report
        .fields
        .iter()
        .find(|f| f.name == name)
        .and_then(|f| f.value.as_deref())
}

fn assert_no_secrets_in_report(n: &str, report: &Report, creds: &Credentials) {
    let raw = serde_json::to_string(report).unwrap();
    for secret in [
        creds.p.as_str(),
        creds.g.as_str(),
        creds.q.as_str(),
        &t()[..32],
        &u()[..32],
    ] {
        assert!(!raw.contains(secret), "{n}: report leaked secret/content");
    }
}

fn read_all_text_pages(n: &str, q: &Queue, token: &str, src: &SourceId, want: &str) {
    let mut got = Vec::with_capacity(want.len());
    let mut off = 0usize;
    let mut pages = 0usize;
    loop {
        let page = q
            .read(token, src, off, 256, TIMEOUT)
            .unwrap_or_else(|e| panic!("{n}: q.read@{off}: {e:?}"));
        assert_eq!(page.start, off, "{n}: page start");
        assert_eq!(page.length, want.len(), "{n}: page length");
        assert_eq!(page.digest, sha(want.as_bytes()), "{n}: page digest");
        assert_eq!(page.end, page.start + page.bytes.len(), "{n}: page end");
        got.extend_from_slice(&page.bytes);
        pages += 1;
        if page.done {
            assert_eq!(page.next, None, "{n}: final next");
            break;
        }
        off = page.next.expect("next offset");
    }
    assert!(pages >= 2, "{n}: expected multi-page read for 600B text");
    assert_eq!(got, want.as_bytes(), "{n}: reassembled text mismatch");
}

fn read_all_binary_pages(n: &str, q: &Queue, token: &str, src: &SourceId, want: &[u8]) {
    let mut got = Vec::with_capacity(want.len());
    let mut off = 0usize;
    let mut pages = 0usize;
    loop {
        let page = q
            .read_binary(token, src, off, 65_536, TIMEOUT)
            .unwrap_or_else(|e| panic!("{n}: q.read_binary@{off}: {e:?}"));
        assert_eq!(page.start, off, "{n}: binary start");
        assert_eq!(page.length, want.len(), "{n}: binary length");
        assert_eq!(page.digest, sha(want), "{n}: binary digest");
        got.extend_from_slice(&page.bytes);
        pages += 1;
        if page.done {
            assert_eq!(page.next, None, "{n}: final binary next");
            break;
        }
        off = page.next.expect("next offset");
    }
    assert!(pages >= 16, "{n}: expected 16 pages for 1 MiB attachment");
    assert!(got == want, "{n}: reassembled binary mismatch");
}

fn emit_fx(n: &str, kind: &str, data: Value) {
    eprintln!("{}", json!({ "test": n, "kind": kind, "data": data }));
}

/// Prepare domain d with (C_U, u, None) and (C, T, Some(X)), verified initial
/// readback, pristine backup, foreign backup from healthy domain e, and a
/// tampered candidate backup (mutated AFTER Backup::open).
struct DamageSetup {
    fx: Fx,
    e: Fx,
    es: Store,
    ru: Receipt,
    r: Receipt,
    status: Status,
    good_bk: Arc<Backup>,
    foreign_bk: Arc<Backup>,
    bad_text_bk: Arc<Backup>,
    bad_att_bk: Arc<Backup>,
}

fn setup_damage(n: &str) -> DamageSetup {
    probe::observe(|_| {});
    probe::on_boundary(|_, _| {});

    let (fx, store) = Fx::new();
    let p = fx.p(&store);
    let ru = p.append(C_U, u(), None).unwrap();
    let r = p.append(C, t(), Some(x())).unwrap();
    // Initial read succeeds before damage.
    assert_eq!(
        p.read(&r.source_id, 0, T_LEN).unwrap().bytes,
        t().as_bytes(),
        "{n}: initial T"
    );
    assert!(p.attachment(&r.source_id).unwrap() == x(), "{n}: initial X");
    let status = store.status().unwrap();

    let good_repo = fx.ws.path().join("bk_good");
    store.backup(&good_repo).unwrap();
    let good_bk = Arc::new(Backup::open(&good_repo).unwrap());

    // Tampered text candidate (mutated after Backup::open).
    let bad_text_repo = fx.ws.path().join("bk_bad_text");
    copy_tree(&good_repo, &bad_text_repo);
    let bad_text_bk = Arc::new(Backup::open(&bad_text_repo).unwrap());
    let snap = fs::read_to_string(bad_text_repo.join("current")).unwrap();
    rewrite_keep_mode(
        &bad_text_repo
            .join(&snap)
            .join("objects")
            .join(sha(t().as_bytes())),
        &flipped(t().as_bytes()),
    );

    // Tampered attachment candidate (mutated after Backup::open).
    let bad_att_repo = fx.ws.path().join("bk_bad_att");
    copy_tree(&good_repo, &bad_att_repo);
    let bad_att_bk = Arc::new(Backup::open(&bad_att_repo).unwrap());
    rewrite_keep_mode(
        &bad_att_repo.join(&snap).join("objects").join(sha(x())),
        &flipped(x()),
    );

    drop(store);

    // Independent healthy domain e with identical (T, X) bytes.
    let (e, es) = Fx::new();
    e.p(&es).append(C, t(), Some(x())).unwrap();
    let foreign_repo = e.ws.path().join("bk_foreign");
    es.backup(&foreign_repo).unwrap();
    let foreign_bk = Arc::new(Backup::open(&foreign_repo).unwrap());

    DamageSetup {
        fx,
        e,
        es,
        ru,
        r,
        status,
        good_bk,
        foreign_bk,
        bad_text_bk,
        bad_att_bk,
    }
}

#[test]
fn system_damage_missing_object_diagnose_repair_and_reread_wp04() {
    let n = "system_damage_missing_object_diagnose_repair_and_reread_wp04";
    let s = setup_damage(n);

    // Remove text object while Store is closed.
    fs::remove_file(s.fx.obj(&sha(t().as_bytes()))).unwrap();

    let q = s.fx.open_queue();
    assert_eq!(q.control().phase, Phase::Ready, "{n}: queue ready");
    // Authorization boundary on object_health: g only.
    assert_eq!(
        q.object_health(&s.fx.creds.p, &s.r.source_id, false).err(),
        Some(Error::Denied),
        "{n}: p denied"
    );
    assert_eq!(
        q.object_health(&s.fx.creds.q, &s.r.source_id, false).err(),
        Some(Error::Denied),
        "{n}: q denied"
    );
    assert!(
        q.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .is_none(),
        "{n}: none prior to fault"
    );

    // 1. Trigger MissingObject via authorized queue read.
    assert_eq!(
        q.read(&s.fx.creds.p, &s.r.source_id, 0, 256, TIMEOUT).err(),
        Some(Error::MissingObject),
        "{n}: missing text"
    );
    // Guest never learns about damage.
    assert_eq!(
        q.read(&s.fx.creds.q, &s.r.source_id, 0, 256, TIMEOUT).err(),
        Some(Error::Denied),
        "{n}: guest denied"
    );
    // Unrelated u remains readable; healthy domain e remains writable/readable; heads unchanged.
    assert_eq!(
        q.read(&s.fx.creds.p, &s.ru.source_id, 0, 64, TIMEOUT)
            .unwrap()
            .bytes,
        u().as_bytes(),
        "{n}: u readable"
    );
    let re = s.e.p(&s.es).append("c_e_live", u(), None).unwrap();
    assert_eq!(
        s.e.p(&s.es).read(&re.source_id, 0, 64).unwrap().bytes,
        u().as_bytes(),
        "{n}: e live"
    );
    assert_eq!(
        q.probe(TIMEOUT).unwrap().tx_head,
        s.status.tx_head,
        "{n}: business heads unchanged"
    );

    // 2. Independent diagnostics locate the fault without leaking content/secrets.
    let oh = q
        .object_health(&s.fx.creds.g, &s.r.source_id, false)
        .unwrap()
        .expect("object_health present");
    assert_eq!(oh.cause, "missing_object", "{n}: cause");
    assert!(!oh.attachment, "{n}: text role");
    assert_eq!(oh.health.state, State::Degraded, "{n}: degraded");
    assert_eq!(oh.health.recoveries, 0, "{n}: zero recoveries");
    assert_eq!(oh.object.len(), 64, "{n}: opaque object digest");

    let rep1 = q.diagnose(&s.fx.creds.g, None, 128).unwrap();
    assert_no_secrets_in_report(n, &rep1, &s.fx.creds);
    assert_eq!(
        field(&rep1, "damaged_objects"),
        Some("1"),
        "{n}: damaged_objects=1"
    );
    assert_eq!(
        field(&rep1, "damage_gap"),
        Some("false"),
        "{n}: damage_gap=false"
    );
    assert_eq!(
        field(&rep1, "damage_marker"),
        Some("persistent"),
        "{n}: damage_marker=persistent"
    );
    assert!(
        rep1.incidents.iter().any(|inc| {
            inc.component == Component::Reader
                && inc.category == Category::Failure
                && inc.object == oh.object
        }),
        "{n}: Reader Failure incident missing"
    );

    // 3. Wrong candidates never clear Degraded and never kill the authoritative store.
    assert_eq!(
        q.repair(
            &s.fx.creds.p,
            Arc::clone(&s.foreign_bk),
            &s.r.source_id,
            false,
            TIMEOUT
        )
        .err(),
        Some(Error::Domain),
        "{n}: foreign backup rejected"
    );
    assert_eq!(
        q.control().phase,
        Phase::Ready,
        "{n}: foreign backup must not fail queue"
    );
    assert_eq!(
        q.repair(
            &s.fx.creds.p,
            Arc::clone(&s.bad_text_bk),
            &s.r.source_id,
            false,
            TIMEOUT
        )
        .err(),
        Some(Error::CorruptObject),
        "{n}: corrupt backup rejected"
    );
    assert_eq!(
        q.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Degraded,
        "{n}: wrong repair must not clear Degraded"
    );

    // 4. Lawful repair transitions to Recovering only (not Healthy yet).
    q.repair(
        &s.fx.creds.p,
        Arc::clone(&s.good_bk),
        &s.r.source_id,
        false,
        TIMEOUT,
    )
    .unwrap();
    let oh_rec = q
        .object_health(&s.fx.creds.g, &s.r.source_id, false)
        .unwrap()
        .unwrap();
    assert_eq!(
        oh_rec.health.state,
        State::Recovering,
        "{n}: Recovering after repair"
    );

    // Denied read or empty EOF page does NOT clear Recovering.
    assert_eq!(
        q.read(&s.fx.creds.q, &s.r.source_id, 0, 64, TIMEOUT).err(),
        Some(Error::Denied),
        "{n}: guest denied"
    );
    let eof = q
        .read(&s.fx.creds.p, &s.r.source_id, T_LEN, 16, TIMEOUT)
        .unwrap();
    assert!(eof.bytes.is_empty() && eof.done, "{n}: empty EOF page");
    assert_eq!(
        q.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Recovering,
        "{n}: empty EOF page must not clear Recovering"
    );

    // 5. Authorized nonempty paged read of all 600 bytes clears fault to Healthy.
    read_all_text_pages(n, &q, &s.fx.creds.p, &s.r.source_id, t());
    let oh_ok = q
        .object_health(&s.fx.creds.g, &s.r.source_id, false)
        .unwrap()
        .unwrap();
    assert_eq!(
        oh_ok.health.state,
        State::Healthy,
        "{n}: Healthy after nonempty read"
    );
    assert_eq!(oh_ok.health.recoveries, 1, "{n}: recoveries incremented");

    let rep2 = q.diagnose(&s.fx.creds.g, None, 128).unwrap();
    assert_no_secrets_in_report(n, &rep2, &s.fx.creds);
    assert_eq!(
        field(&rep2, "damaged_objects"),
        Some("0"),
        "{n}: damaged_objects=0"
    );
    assert!(
        rep2.incidents.iter().any(|inc| {
            inc.component == Component::Reader
                && inc.category == Category::Recovery
                && inc.object == oh.object
        }),
        "{n}: Reader Recovery incident missing"
    );

    // 6. Stop and cold reopen: cleared fault is absent from next boot's fault table.
    q.stop(TIMEOUT).unwrap();
    let q2 = s.fx.open_queue();
    assert!(
        q2.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .is_none(),
        "{n}: cleared fault absent after restart"
    );
    read_all_text_pages(n, &q2, &s.fx.creds.p, &s.r.source_id, t());
    read_all_binary_pages(n, &q2, &s.fx.creds.p, &s.r.source_id, x());
    // Next write and read succeed.
    let tkt = q2
        .submit(Lane::Normal, &s.fx.creds.p, C2, "post-repair-write", None)
        .unwrap();
    let r2 = tkt.wait(TIMEOUT).unwrap();
    assert_eq!(
        q2.read(&s.fx.creds.p, &r2.source_id, 0, 64, TIMEOUT)
            .unwrap()
            .bytes,
        b"post-repair-write",
        "{n}"
    );
    q2.stop(TIMEOUT).unwrap();
}

#[test]
fn system_damage_corrupt_object_attachment_and_text_wp04() {
    let n = "system_damage_corrupt_object_attachment_and_text_wp04";
    let s = setup_damage(n);

    // Corrupt 1 MiB attachment in place (same length, flipped byte, 0400).
    rewrite_keep_mode(&s.fx.obj(&sha(x())), &flipped(x()));

    let q = s.fx.open_queue();
    assert_eq!(
        q.read_binary(&s.fx.creds.p, &s.r.source_id, 0, 65_536, TIMEOUT)
            .err(),
        Some(Error::CorruptObject),
        "{n}: corrupt attachment"
    );
    let oh = q
        .object_health(&s.fx.creds.g, &s.r.source_id, true)
        .unwrap()
        .expect("attachment object_health");
    assert_eq!(oh.cause, "corrupt_object", "{n}: corrupt cause");
    assert!(oh.attachment, "{n}: attachment role");
    assert_eq!(oh.health.state, State::Degraded, "{n}: degraded");
    // Text role on same source is unaffected.
    assert!(
        q.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .is_none(),
        "{n}: text role clean"
    );
    assert_eq!(
        q.read(&s.fx.creds.p, &s.r.source_id, 0, 256, TIMEOUT)
            .unwrap()
            .bytes,
        &t().as_bytes()[..254],
        "{n}: text intact"
    );

    // Store supervisor remains independent of per-object health.
    let _ = q.probe(TIMEOUT).unwrap();
    assert_eq!(
        q.supervisor().state,
        State::Healthy,
        "{n}: store supervisor healthy"
    );

    // Wrong attachment repair fails and preserves Degraded.
    assert_eq!(
        q.repair(
            &s.fx.creds.p,
            Arc::clone(&s.bad_att_bk),
            &s.r.source_id,
            true,
            TIMEOUT
        )
        .err(),
        Some(Error::CorruptObject),
        "{n}: bad attachment candidate"
    );
    assert_eq!(
        q.object_health(&s.fx.creds.g, &s.r.source_id, true)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Degraded,
        "{n}: stays Degraded"
    );

    // Lawful repair quarantines damaged object and transitions to Recovering.
    q.repair(
        &s.fx.creds.p,
        Arc::clone(&s.good_bk),
        &s.r.source_id,
        true,
        TIMEOUT,
    )
    .unwrap();
    let damaged_count = fs::read_dir(s.fx.dir.join("objects"))
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .ok()
                .and_then(|de| de.file_name().into_string().ok())
                .is_some_and(|name| name.starts_with(".damaged-"))
        })
        .count();
    assert_eq!(damaged_count, 1, "{n}: old damaged attachment quarantined");
    assert_eq!(
        q.object_health(&s.fx.creds.g, &s.r.source_id, true)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Recovering,
        "{n}: Recovering"
    );

    // Full 1 MiB binary paged readback transitions to Healthy.
    read_all_binary_pages(n, &q, &s.fx.creds.p, &s.r.source_id, x());
    let oh_ok = q
        .object_health(&s.fx.creds.g, &s.r.source_id, true)
        .unwrap()
        .unwrap();
    assert_eq!(oh_ok.health.state, State::Healthy, "{n}: Healthy");
    assert_eq!(oh_ok.health.recoveries, 1, "{n}: recoveries=1");
    q.stop(TIMEOUT).unwrap();

    // Cold reopen confirms persistence and absence of fault.
    let q2 = s.fx.open_queue();
    assert!(
        q2.object_health(&s.fx.creds.g, &s.r.source_id, true)
            .unwrap()
            .is_none(),
        "{n}: cleared on reboot"
    );
    read_all_binary_pages(n, &q2, &s.fx.creds.p, &s.r.source_id, x());
    q2.stop(TIMEOUT).unwrap();
}

#[test]
fn system_damage_pending_fault_persists_across_restart_wp04() {
    let n = "system_damage_pending_fault_persists_across_restart_wp04";
    let s = setup_damage(n);
    fs::remove_file(s.fx.obj(&sha(t().as_bytes()))).unwrap();

    // Detect fault and stop WITHOUT repairing.
    let q1 = s.fx.open_queue();
    assert_eq!(
        q1.read(&s.fx.creds.p, &s.r.source_id, 0, 256, TIMEOUT)
            .err(),
        Some(Error::MissingObject),
        "{n}: fault detected"
    );
    assert_eq!(
        q1.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Degraded,
        "{n}: degraded before stop"
    );
    q1.stop(TIMEOUT).unwrap();

    // Reopen Queue: pending fault is restored in State::Unknown.
    let q2 = s.fx.open_queue();
    let restored = q2
        .object_health(&s.fx.creds.g, &s.r.source_id, false)
        .unwrap()
        .expect("pending fault restored across restart");
    assert_eq!(restored.cause, "missing_object", "{n}: restored cause");
    assert_eq!(
        restored.health.state,
        State::Unknown,
        "{n}: restored state Unknown"
    );
    let rep = q2.diagnose(&s.fx.creds.g, None, 128).unwrap();
    assert_eq!(
        field(&rep, "damaged_objects"),
        Some("1"),
        "{n}: still 1 damaged"
    );

    // Lawful repair + authorized nonempty read clears the restored fault.
    q2.repair(
        &s.fx.creds.p,
        Arc::clone(&s.good_bk),
        &s.r.source_id,
        false,
        TIMEOUT,
    )
    .unwrap();
    assert_eq!(
        q2.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Recovering,
        "{n}: Recovering"
    );
    read_all_text_pages(n, &q2, &s.fx.creds.p, &s.r.source_id, t());
    let cleared = q2
        .object_health(&s.fx.creds.g, &s.r.source_id, false)
        .unwrap()
        .unwrap();
    assert_eq!(
        (cleared.health.state, cleared.health.recoveries),
        (State::Healthy, 1),
        "{n}: cleared"
    );
    q2.stop(TIMEOUT).unwrap();

    // Third boot: cleared fault is absent.
    let q3 = s.fx.open_queue();
    assert!(
        q3.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .is_none(),
        "{n}: absent after clear"
    );
    q3.stop(TIMEOUT).unwrap();
}

#[test]
fn system_damage_negative_control_undeclared_attachment_wp04() {
    let n = "system_damage_negative_control_undeclared_attachment_wp04";
    let s = setup_damage(n);
    let q = s.fx.open_queue();

    // u was committed with attachment: None.
    assert_eq!(
        q.read_binary(&s.fx.creds.p, &s.ru.source_id, 0, 256, TIMEOUT)
            .err(),
        Some(Error::MissingObject),
        "{n}: undeclared attachment returns MissingObject"
    );
    // Must NOT register as a damaged reference!
    assert!(
        q.object_health(&s.fx.creds.g, &s.ru.source_id, true)
            .unwrap()
            .is_none(),
        "{n}: undeclared attachment must not create ObjectHealth fault"
    );
    let rep = q.diagnose(&s.fx.creds.g, None, 128).unwrap();
    assert_eq!(
        field(&rep, "damaged_objects"),
        Some("0"),
        "{n}: zero damaged objects"
    );
    assert!(
        !rep.incidents
            .iter()
            .any(|i| i.component == Component::Reader && i.category == Category::Failure),
        "{n}: no Reader Failure incident for undeclared attachment"
    );
    // Guest never learns whether attachment exists.
    assert_eq!(
        q.read_binary(&s.fx.creds.q, &s.ru.source_id, 0, 256, TIMEOUT)
            .err(),
        Some(Error::Denied),
        "{n}: guest denied"
    );
    q.stop(TIMEOUT).unwrap();
}

#[test]
fn system_damage_revoked_grant_blocks_repair_and_reread_wp04() {
    let n = "system_damage_revoked_grant_blocks_repair_and_reread_wp04";
    let s = setup_damage(n);
    // Revoke read grant before damaging and opening Queue.
    {
        let store = s.fx.open_store();
        s.fx.g(&store).set_read(&s.r.source_id, false).unwrap();
    }
    rewrite_keep_mode(&s.fx.obj(&sha(t().as_bytes())), &flipped(t().as_bytes()));

    let q = s.fx.open_queue();
    assert_eq!(
        q.read(&s.fx.creds.p, &s.r.source_id, 0, 256, TIMEOUT).err(),
        Some(Error::Denied),
        "{n}: read denied"
    );
    assert_eq!(
        q.repair(
            &s.fx.creds.p,
            Arc::clone(&s.good_bk),
            &s.r.source_id,
            false,
            TIMEOUT
        )
        .err(),
        Some(Error::Denied),
        "{n}: repair denied while revoked"
    );
    assert!(
        q.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .is_none(),
        "{n}: denied read did not record damage"
    );
    q.stop(TIMEOUT).unwrap();

    // Restore grant, then detect -> repair -> reread succeeds.
    {
        let store = s.fx.open_store();
        s.fx.g(&store).set_read(&s.r.source_id, true).unwrap();
    }
    let q2 = s.fx.open_queue();
    assert_eq!(
        q2.read(&s.fx.creds.p, &s.r.source_id, 0, 256, TIMEOUT)
            .err(),
        Some(Error::CorruptObject),
        "{n}: corrupt detected"
    );
    q2.repair(
        &s.fx.creds.p,
        Arc::clone(&s.good_bk),
        &s.r.source_id,
        false,
        TIMEOUT,
    )
    .unwrap();
    read_all_text_pages(n, &q2, &s.fx.creds.p, &s.r.source_id, t());
    assert_eq!(
        q2.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Healthy,
        "{n}: recovered after lawful regrant"
    );
    q2.stop(TIMEOUT).unwrap();
}

#[test]
fn system_damage_direct_store_to_queue_lifecycle_wp04() {
    let n = "system_damage_direct_store_to_queue_lifecycle_wp04";
    let s = setup_damage(n);

    // Commit a second source r2 with identical (T, X) bytes so we prove
    // per-object health is keyed by (source_id, role), never by content digest.
    let r2 = {
        let store = s.fx.open_store();
        s.fx.p(&store)
            .append("c_same_bytes", t(), Some(x()))
            .unwrap()
    };
    assert_ne!(
        s.r.source_id, r2.source_id,
        "{n}: distinct source identities"
    );

    // Remove shared text CAS object while Store is closed.
    fs::remove_file(s.fx.obj(&sha(t().as_bytes()))).unwrap();

    // 1. Direct Store/Handle route detects MissingObject and records shared reader.health.
    let direct_obj_id = {
        let store = s.fx.open_store();
        let (p, g, q_h) = (s.fx.p(&store), s.fx.g(&store), s.fx.q(&store));

        // Only g (manage_read) may inspect per-object health.
        assert_eq!(
            p.object_health(&s.r.source_id, false).err(),
            Some(Error::Denied),
            "{n}: p denied"
        );
        assert_eq!(
            q_h.object_health(&s.r.source_id, false).err(),
            Some(Error::Denied),
            "{n}: q denied"
        );
        assert!(
            g.object_health(&s.r.source_id, false).unwrap().is_none(),
            "{n}: none prior to fault"
        );

        // Trigger MissingObject on s.r text via authorized direct Handle::read.
        assert_eq!(
            p.read(&s.r.source_id, 0, 256).err(),
            Some(Error::MissingObject),
            "{n}: direct Handle::read sees MissingObject"
        );
        let oh: ObjectHealth = g
            .object_health(&s.r.source_id, false)
            .unwrap()
            .expect("direct Handle::object_health present");
        assert_eq!(oh.cause, "missing_object", "{n}: direct cause");
        assert!(!oh.attachment, "{n}: text role");
        assert_eq!(
            oh.health.state,
            State::Degraded,
            "{n}: fresh 10s sample is Degraded"
        );
        assert_eq!(oh.health.recoveries, 0, "{n}: zero recoveries");
        assert_eq!(oh.object.len(), 64, "{n}: opaque object id");

        // Same bytes under r2 and different role (attachment) on s.r are NOT the same lease.
        assert!(
            g.object_health(&r2.source_id, false).unwrap().is_none(),
            "{n}: r2 unaffected"
        );
        assert!(
            g.object_health(&s.r.source_id, true).unwrap().is_none(),
            "{n}: attachment role unaffected"
        );

        // Unauthorized read and never-declared attachment must not raise physical faults.
        assert_eq!(
            q_h.read(&r2.source_id, 0, 256).err(),
            Some(Error::Denied),
            "{n}: guest denied"
        );
        assert!(
            g.object_health(&r2.source_id, false).unwrap().is_none(),
            "{n}: guest read raises no fault"
        );
        assert_eq!(
            p.read_binary(&s.ru.source_id, 0, 256).err(),
            Some(Error::MissingObject),
            "{n}: undeclared att binary"
        );
        assert_eq!(
            p.attachment(&s.ru.source_id).err(),
            Some(Error::MissingObject),
            "{n}: undeclared att whole"
        );
        assert!(
            g.object_health(&s.ru.source_id, true).unwrap().is_none(),
            "{n}: undeclared att raises no fault"
        );

        // Unrelated progress (reading u, reading s.r attachment, new append on d, healthy domain e)
        // succeeds without clearing s.r text Degraded state.
        assert_eq!(
            p.read(&s.ru.source_id, 0, 64).unwrap().bytes,
            u().as_bytes(),
            "{n}: u readable"
        );
        assert!(
            p.attachment(&s.r.source_id).unwrap() == x(),
            "{n}: s.r attachment readable"
        );
        let r_unrel = p
            .append("c_direct_unrel", "unrelated-direct-progress", None)
            .unwrap();
        assert_eq!(
            p.read(&r_unrel.source_id, 0, 64).unwrap().bytes,
            b"unrelated-direct-progress",
            "{n}: unrelated append/read on d"
        );
        let re = s.e.p(&s.es).append("c_e_direct_unrel", u(), None).unwrap();
        assert_eq!(
            s.e.p(&s.es).read(&re.source_id, 0, 64).unwrap().bytes,
            u().as_bytes(),
            "{n}: e live"
        );
        assert_eq!(
            g.object_health(&s.r.source_id, false)
                .unwrap()
                .unwrap()
                .health
                .state,
            State::Degraded,
            "{n}: unrelated progress must not clear Degraded"
        );
        oh.object
    };

    // 2. Cold reopen via Queue (direct -> queue) sees Unknown with original cause,
    // role-specific reconstruction, damaged_objects=1, and no fabricated prior-boot incidents.
    let q = s.fx.open_queue();
    assert_eq!(
        q.object_health(&s.fx.creds.p, &s.r.source_id, false).err(),
        Some(Error::Denied),
        "{n}: queue p denied"
    );
    assert_eq!(
        q.object_health(&s.fx.creds.q, &s.r.source_id, false).err(),
        Some(Error::Denied),
        "{n}: queue q denied"
    );
    let oh_q = q
        .object_health(&s.fx.creds.g, &s.r.source_id, false)
        .unwrap()
        .expect("direct fault reconstructed on Queue reopen");
    assert_eq!(
        oh_q.object, direct_obj_id,
        "{n}: same object identity across routes"
    );
    assert_eq!(
        oh_q.cause, "missing_object",
        "{n}: original cause preserved"
    );
    assert!(!oh_q.attachment, "{n}: text role preserved");
    assert_eq!(
        oh_q.health.state,
        State::Unknown,
        "{n}: cold reopen unresolved state is Unknown"
    );
    assert!(
        q.object_health(&s.fx.creds.g, &s.r.source_id, true)
            .unwrap()
            .is_none(),
        "{n}: attachment role clean"
    );
    assert!(
        q.object_health(&s.fx.creds.g, &r2.source_id, false)
            .unwrap()
            .is_none(),
        "{n}: r2 clean"
    );

    let rep = q.diagnose(&s.fx.creds.g, None, 128).unwrap();
    assert_no_secrets_in_report(n, &rep, &s.fx.creds);
    assert_eq!(
        field(&rep, "damaged_objects"),
        Some("1"),
        "{n}: damaged_objects=1"
    );
    assert_eq!(
        field(&rep, "damage_gap"),
        Some("false"),
        "{n}: damage_gap=false"
    );
    assert_eq!(
        field(&rep, "damage_marker"),
        Some("persistent"),
        "{n}: damage_marker=persistent"
    );
    assert!(
        !rep.incidents
            .iter()
            .any(|inc| inc.component == Component::Reader && inc.category == Category::Failure),
        "{n}: cold reopen must not reconstruct previous boot incident history"
    );

    // Wrong backups cannot clear the reconstructed fault.
    assert_eq!(
        q.repair(
            &s.fx.creds.p,
            Arc::clone(&s.foreign_bk),
            &s.r.source_id,
            false,
            TIMEOUT
        )
        .err(),
        Some(Error::Domain),
        "{n}: foreign backup rejected"
    );
    assert_eq!(
        q.repair(
            &s.fx.creds.p,
            Arc::clone(&s.bad_text_bk),
            &s.r.source_id,
            false,
            TIMEOUT
        )
        .err(),
        Some(Error::CorruptObject),
        "{n}: bad backup rejected"
    );
    assert_eq!(
        q.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Unknown,
        "{n}: wrong repair leaves Unknown"
    );

    // Lawful repair -> Recovering; zero-byte EOF page stays Recovering; authorized nonempty read -> Healthy.
    q.repair(
        &s.fx.creds.p,
        Arc::clone(&s.good_bk),
        &s.r.source_id,
        false,
        TIMEOUT,
    )
    .unwrap();
    assert_eq!(
        q.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Recovering,
        "{n}: installation alone is Recovering"
    );
    let eof = q
        .read(&s.fx.creds.p, &s.r.source_id, T_LEN, 16, TIMEOUT)
        .unwrap();
    assert!(eof.bytes.is_empty() && eof.done, "{n}: zero-byte EOF page");
    assert_eq!(
        q.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .unwrap()
            .health
            .state,
        State::Recovering,
        "{n}: zero-byte page cannot clear Recovering"
    );
    read_all_text_pages(n, &q, &s.fx.creds.p, &s.r.source_id, t());
    let oh_ok = q
        .object_health(&s.fx.creds.g, &s.r.source_id, false)
        .unwrap()
        .unwrap();
    assert_eq!(
        (oh_ok.health.state, oh_ok.health.recoveries),
        (State::Healthy, 1),
        "{n}: Healthy after nonempty read"
    );
    let rep_clear = q.diagnose(&s.fx.creds.g, None, 128).unwrap();
    assert_eq!(
        field(&rep_clear, "damaged_objects"),
        Some("0"),
        "{n}: damaged_objects=0"
    );
    // Same-bytes r2 also reads cleanly without raising any alert.
    read_all_text_pages(n, &q, &s.fx.creds.p, &r2.source_id, t());
    assert!(
        q.object_health(&s.fx.creds.g, &r2.source_id, false)
            .unwrap()
            .is_none(),
        "{n}: no false alert on r2"
    );
    q.stop(TIMEOUT).unwrap();

    // 3. Cold reopen on direct Store after clear => None.
    let store = s.fx.open_store();
    assert!(
        s.fx.g(&store)
            .object_health(&s.r.source_id, false)
            .unwrap()
            .is_none(),
        "{n}: cleared fault is None on direct reopen"
    );
    assert_eq!(
        s.fx.p(&store).read(&s.r.source_id, 0, T_LEN).unwrap().bytes,
        t().as_bytes(),
        "{n}: direct reread ok"
    );
    emit_fx(
        n,
        "direct_to_queue_lifecycle",
        json!({
            "route": "direct->queue->direct",
            "cause": "missing_object",
            "role": "text",
            "reopen_state": "Unknown",
            "cleared_reopen": "None"
        }),
    );
}

#[test]
fn system_damage_direct_corrupt_repair_and_queue_to_direct_wp04() {
    let n = "system_damage_direct_corrupt_repair_and_queue_to_direct_wp04";
    let s = setup_damage(n);

    // Part A: Direct Store/Handle CorruptObject detection, wrong/revoked rejections,
    // lawful repair -> Recovering, zero-byte/unrelated non-clearance, nonempty read_binary -> Healthy.
    rewrite_keep_mode(&s.fx.obj(&sha(x())), &flipped(x()));
    {
        let store = s.fx.open_store();
        let (p, g, q_h) = (s.fx.p(&store), s.fx.g(&store), s.fx.q(&store));

        assert_eq!(
            p.attachment(&s.r.source_id).err(),
            Some(Error::CorruptObject),
            "{n}: direct attachment corrupt"
        );
        assert_eq!(
            p.read_binary(&s.r.source_id, 0, 65_536).err(),
            Some(Error::CorruptObject),
            "{n}: direct read_binary corrupt"
        );
        let oh = g
            .object_health(&s.r.source_id, true)
            .unwrap()
            .expect("direct attachment ObjectHealth");
        assert_eq!(oh.cause, "corrupt_object", "{n}: corrupt_object cause");
        assert!(oh.attachment, "{n}: attachment role");
        assert_eq!(oh.health.state, State::Degraded, "{n}: Degraded");
        assert_eq!(oh.health.recoveries, 0, "{n}: zero recoveries");
        assert!(
            g.object_health(&s.r.source_id, false).unwrap().is_none(),
            "{n}: text role unaffected"
        );
        assert_eq!(
            p.read(&s.r.source_id, 0, T_LEN).unwrap().bytes,
            t().as_bytes(),
            "{n}: text intact"
        );
        assert_eq!(
            p.object_health(&s.r.source_id, true).err(),
            Some(Error::Denied),
            "{n}: p denied"
        );
        assert_eq!(
            q_h.object_health(&s.r.source_id, true).err(),
            Some(Error::Denied),
            "{n}: q denied"
        );

        // Wrong backup candidates and revoked access cannot clear Degraded.
        assert_eq!(
            p.repair(s.foreign_bk.as_ref(), &s.r.source_id, true).err(),
            Some(Error::Domain),
            "{n}: foreign bk"
        );
        assert_eq!(
            p.repair(s.bad_att_bk.as_ref(), &s.r.source_id, true).err(),
            Some(Error::CorruptObject),
            "{n}: bad att bk"
        );
        g.set_read(&s.r.source_id, false).unwrap();
        assert_eq!(
            p.repair(s.good_bk.as_ref(), &s.r.source_id, true).err(),
            Some(Error::Denied),
            "{n}: revoked repair"
        );
        assert_eq!(
            g.object_health(&s.r.source_id, true)
                .unwrap()
                .unwrap()
                .health
                .state,
            State::Degraded,
            "{n}: stays Degraded under wrong/revoked repair"
        );
        g.set_read(&s.r.source_id, true).unwrap();

        // Lawful repair installation alone transitions to Recovering (not Healthy).
        p.repair(s.good_bk.as_ref(), &s.r.source_id, true).unwrap();
        assert_eq!(
            g.object_health(&s.r.source_id, true)
                .unwrap()
                .unwrap()
                .health
                .state,
            State::Recovering,
            "{n}: direct repair alone gives Recovering, not Healthy"
        );

        // Zero-byte EOF binary page, different-role read, and unrelated source read cannot clear Recovering.
        let eof = p.read_binary(&s.r.source_id, x().len(), 16).unwrap();
        assert!(
            eof.bytes.is_empty() && eof.done,
            "{n}: zero-byte binary EOF"
        );
        assert_eq!(
            p.read(&s.r.source_id, 0, 64).unwrap().bytes,
            &t().as_bytes()[..64],
            "{n}: text role read"
        );
        assert_eq!(
            p.read(&s.ru.source_id, 0, 64).unwrap().bytes,
            u().as_bytes(),
            "{n}: unrelated u read"
        );
        assert_eq!(
            g.object_health(&s.r.source_id, true)
                .unwrap()
                .unwrap()
                .health
                .state,
            State::Recovering,
            "{n}: zero-byte / other-role / unrelated reads cannot clear Recovering"
        );

        // First authorized nonempty read_binary page clears Recovering -> Healthy.
        let first_page = p.read_binary(&s.r.source_id, 0, 65_536).unwrap();
        assert!(
            !first_page.bytes.is_empty() && first_page.bytes == x()[..65_536],
            "{n}: nonempty binary page"
        );
        let oh_ok = g.object_health(&s.r.source_id, true).unwrap().unwrap();
        assert_eq!(
            (oh_ok.health.state, oh_ok.health.recoveries),
            (State::Healthy, 1),
            "{n}: Healthy after nonempty page"
        );
    }

    // Cold reopen on direct Store after clear => None.
    {
        let store = s.fx.open_store();
        assert!(
            s.fx.g(&store)
                .object_health(&s.r.source_id, true)
                .unwrap()
                .is_none(),
            "{n}: cleared attachment fault absent on reopen"
        );
    }

    // Part B: Queue -> Direct cold reopen with an unresolved fault.
    fs::remove_file(s.fx.obj(&sha(t().as_bytes()))).unwrap();
    let queue_obj_id = {
        let q1 = s.fx.open_queue();
        assert_eq!(
            q1.read(&s.fx.creds.p, &s.r.source_id, 0, 256, TIMEOUT)
                .err(),
            Some(Error::MissingObject),
            "{n}: queue detects missing text"
        );
        let oh_q = q1
            .object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .expect("queue fault");
        assert_eq!(
            (oh_q.cause, oh_q.health.state),
            ("missing_object", State::Degraded),
            "{n}: queue degraded"
        );
        q1.stop(TIMEOUT).unwrap();
        oh_q.object
    };

    // Reopen on direct Store without repairing: g.object_health sees Unknown with original cause.
    {
        let store = s.fx.open_store();
        let (p, g, q_h) = (s.fx.p(&store), s.fx.g(&store), s.fx.q(&store));
        assert_eq!(
            p.object_health(&s.r.source_id, false).err(),
            Some(Error::Denied),
            "{n}: p denied"
        );
        assert_eq!(
            q_h.object_health(&s.r.source_id, false).err(),
            Some(Error::Denied),
            "{n}: q denied"
        );
        let oh_d = g
            .object_health(&s.r.source_id, false)
            .unwrap()
            .expect("queue fault reconstructed on direct Store reopen");
        assert_eq!(oh_d.object, queue_obj_id, "{n}: same object id");
        assert_eq!(
            oh_d.cause, "missing_object",
            "{n}: original cause preserved"
        );
        assert!(!oh_d.attachment, "{n}: text role");
        assert_eq!(
            oh_d.health.state,
            State::Unknown,
            "{n}: unresolved state is Unknown"
        );
        assert!(
            g.object_health(&s.r.source_id, true).unwrap().is_none(),
            "{n}: attachment role clean"
        );
        assert_eq!(
            p.read_binary(&s.r.source_id, 0, 65_536).unwrap().bytes,
            &x()[..65_536],
            "{n}: attachment still readable"
        );

        // Lawful direct repair -> Recovering; zero-byte EOF stays Recovering; nonempty read -> Healthy.
        p.repair(s.good_bk.as_ref(), &s.r.source_id, false).unwrap();
        assert_eq!(
            g.object_health(&s.r.source_id, false)
                .unwrap()
                .unwrap()
                .health
                .state,
            State::Recovering,
            "{n}: direct Recovering"
        );
        let eof = p.read(&s.r.source_id, T_LEN, 16).unwrap();
        assert!(eof.bytes.is_empty() && eof.done, "{n}: zero-byte text EOF");
        assert_eq!(
            g.object_health(&s.r.source_id, false)
                .unwrap()
                .unwrap()
                .health
                .state,
            State::Recovering,
            "{n}: zero-byte EOF stays Recovering"
        );
        let first_text = p.read(&s.r.source_id, 0, 256).unwrap();
        assert!(!first_text.bytes.is_empty(), "{n}: nonempty text page");
        let oh_ok = g.object_health(&s.r.source_id, false).unwrap().unwrap();
        assert_eq!(
            (oh_ok.health.state, oh_ok.health.recoveries),
            (State::Healthy, 1),
            "{n}: direct Healthy"
        );
    }

    // Final Queue reopen confirms cleared fault is None and both roles + new write succeed.
    let q2 = s.fx.open_queue();
    assert!(
        q2.object_health(&s.fx.creds.g, &s.r.source_id, false)
            .unwrap()
            .is_none(),
        "{n}: cleared on queue reopen"
    );
    assert_eq!(
        field(
            &q2.diagnose(&s.fx.creds.g, None, 128).unwrap(),
            "damaged_objects"
        ),
        Some("0"),
        "{n}: damaged_objects=0"
    );
    read_all_text_pages(n, &q2, &s.fx.creds.p, &s.r.source_id, t());
    read_all_binary_pages(n, &q2, &s.fx.creds.p, &s.r.source_id, x());
    let r_next = q2
        .submit(
            Lane::Normal,
            &s.fx.creds.p,
            C2,
            "post-queue-to-direct-write",
            None,
        )
        .unwrap()
        .wait(TIMEOUT)
        .unwrap();
    assert_eq!(
        q2.read(&s.fx.creds.p, &r_next.source_id, 0, 64, TIMEOUT)
            .unwrap()
            .bytes,
        b"post-queue-to-direct-write",
        "{n}: post-recovery write/read"
    );
    q2.stop(TIMEOUT).unwrap();

    emit_fx(
        n,
        "queue_to_direct_lifecycle",
        json!({
            "direct_corrupt_role": "attachment",
            "cross_route": "queue->direct->queue",
            "reopen_state": "Unknown",
            "cleared_reopen": "None"
        }),
    );
}

// ---- Upstream byte loss: dependent hiding and link redaction (log_sql.rs:796-821) ----

use crate::log::{Entry, Filter, Member, Span};

const LINK_TAG: &str = "dmg-link";

fn tagged(text: &str) -> Entry {
    Entry {
        correlation: Some(LINK_TAG.into()),
        ..Entry::main(text)
    }
}

/// Fresh, fully paged listing of every member correlated `LINK_TAG`.
fn fetch_links(n: &str, h: &Handle<'_>) -> Vec<Member> {
    let f = Filter {
        correlation: Some(LINK_TAG.into()),
        ..Default::default()
    };
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..64 {
        let page = h
            .list(&f, 2, cursor.as_deref())
            .unwrap_or_else(|e| panic!("{n}: list: {e:?}"));
        out.extend(page.members);
        if page.done {
            return out;
        }
        cursor = Some(page.next.expect("next cursor"));
    }
    panic!("{n}: listing does not terminate");
}

fn find(ms: &[Member], ev: u64) -> Option<&Member> {
    ms.iter().find(|m| m.event_seq == ev)
}

/// A (root text) -> B (dependency span on A's bytes); C cites B only via
/// causes/corrects and has no byte dependency; D is unrelated.
fn upstream_loss_case(n: &str, variant: &str) {
    probe::observe(|_| {});
    probe::on_boundary(|_, _| {});
    let (fx, store) = Fx::new();
    let a_text = "upstream-A-bytes-0123456789";
    let ra = store
        .append_events(&fx.creds.p, "k-a", &[tagged(a_text)])
        .unwrap();
    let rb = store
        .append_events(
            &fx.creds.p,
            "k-b",
            &[Entry {
                dependencies: vec![Span {
                    source: ra.source_id.clone(),
                    rev: 1,
                    start: 0,
                    end: 8,
                }],
                ..tagged("dependent-B")
            }],
        )
        .unwrap();
    let rc = store
        .append_events(
            &fx.creds.p,
            "k-c",
            &[Entry {
                causes: vec![rb.event_seq],
                corrects: Some(rb.event_seq),
                ..tagged("independent-C")
            }],
        )
        .unwrap();
    let rd = fx.p(&store).append(C_U, u(), None).unwrap();
    // Normal control: before damage every member and link is visible.
    let pre = fetch_links(n, &fx.p(&store));
    assert!(find(&pre, ra.event_seq).is_some(), "{n}/{variant}: A pre");
    assert!(find(&pre, rb.event_seq).is_some(), "{n}/{variant}: B pre");
    let c_pre = find(&pre, rc.event_seq).expect("C pre");
    assert_eq!(
        (c_pre.causes.clone(), c_pre.corrects),
        (vec![rb.event_seq], Some(rb.event_seq)),
        "{n}/{variant}: C links pre-damage"
    );
    let repo = fx.ws.path().join("bk_link");
    store.backup(&repo).unwrap();
    let bk = Backup::open(&repo).unwrap();
    let head = store.status().unwrap().tx_head;
    drop(store);

    // Isolated controlled damage of A's CAS object only, store closed.
    let a_obj = fx.obj(&sha(a_text.as_bytes()));
    let want_err = match variant {
        "missing_denied" => {
            fs::remove_file(&a_obj).unwrap();
            Error::MissingObject
        }
        "corrupt_denied" => {
            rewrite_keep_mode(&a_obj, &flipped(a_text.as_bytes()));
            Error::CorruptObject
        }
        v => panic!("unknown variant {v}"),
    };

    let store = fx.open_store();
    let (p, g) = (fx.p(&store), fx.g(&store));
    let post = fetch_links(n, &p);
    // Affected original: A's own bytes report the damage kind.
    assert_eq!(
        p.read(&ra.source_id, 0, 64).err(),
        Some(want_err),
        "{n}/{variant}: A read"
    );
    // Forbidden: B (needs A's bytes) is hidden from listing and direct read.
    assert!(
        find(&post, rb.event_seq).is_none(),
        "{n}/{variant}: B must be hidden"
    );
    assert_eq!(
        p.read(&rb.source_id, 0, 64).err(),
        Some(Error::Denied),
        "{n}/{variant}: B read"
    );
    // Independent C stays listed and readable, but never names hidden B.
    let c = find(&post, rc.event_seq).expect("C must stay listed");
    assert!(
        !c.causes.contains(&rb.event_seq) && c.corrects.is_none(),
        "{n}/{variant}: C links to B must be redacted, got causes={:?} corrects={:?}",
        c.causes,
        c.corrects
    );
    assert!(
        post.iter().all(|m| m.event_seq != rb.event_seq
            && !m.causes.contains(&rb.event_seq)
            && m.corrects != Some(rb.event_seq)),
        "{n}/{variant}: no member exposes B identity"
    );
    assert_eq!(
        p.read(&rc.source_id, 0, 64).unwrap().bytes,
        b"independent-C",
        "{n}/{variant}: C read"
    );
    // Unrelated progress: old source readable, new append lands at head+1.
    assert_eq!(
        p.read(&rd.source_id, 0, 64).unwrap().bytes,
        u().as_bytes(),
        "{n}/{variant}: D read"
    );
    let rn = p.append(C2, "unrelated-after-loss", None).unwrap();
    assert_eq!(rn.tx_seq, head + 1, "{n}/{variant}: unrelated tx advance");
    assert_eq!(
        p.read(&rn.source_id, 0, 64).unwrap().bytes,
        b"unrelated-after-loss",
        "{n}/{variant}: unrelated read"
    );

    // Legal recovery: repair A from the pre-damage backup, then fresh fetch.
    p.repair(&bk, &ra.source_id, false).unwrap();
    assert_eq!(
        g.object_health(&ra.source_id, false)
            .unwrap()
            .map(|o| o.health.state),
        Some(State::Recovering),
        "{n}/{variant}: Recovering"
    );
    assert_eq!(
        p.read(&ra.source_id, 0, 64).unwrap().bytes,
        a_text.as_bytes(),
        "{n}/{variant}: A reread"
    );
    let fresh = fetch_links(n, &p);
    assert!(
        find(&fresh, rb.event_seq).is_some(),
        "{n}/{variant}: B restored"
    );
    let c2 = find(&fresh, rc.event_seq).expect("C after repair");
    assert_eq!(
        (c2.causes.clone(), c2.corrects),
        (vec![rb.event_seq], Some(rb.event_seq)),
        "{n}/{variant}: C links restored"
    );
    assert_eq!(
        p.read(&rb.source_id, 0, 64).unwrap().bytes,
        b"dependent-B",
        "{n}/{variant}: B reread"
    );
    emit_fx(
        n,
        "upstream_loss_redaction",
        json!({"variant": variant, "a": ra.event_seq, "b": rb.event_seq,
               "c": rc.event_seq, "b_hidden": true, "c_links_redacted": true,
               "repaired_causes": c2.causes, "unrelated_tx": rn.tx_seq}),
    );
}

#[test]
fn t06_05_policy_each_page_b13_log_read_missing_denied_none_c_normal_wp04() {
    upstream_loss_case(
        "t06_05_policy_each_page_b13_log_read_missing_denied_none_c_normal_wp04",
        "missing_denied",
    );
}

#[test]
fn t06_05_policy_each_page_b13_log_read_corrupt_denied_none_c_normal_wp04() {
    upstream_loss_case(
        "t06_05_policy_each_page_b13_log_read_corrupt_denied_none_c_normal_wp04",
        "corrupt_denied",
    );
}

/// log.rs:179-180: zero event references are rejected before any commit.
#[test]
fn system_damage_illegal_zero_reference_no_tx_advance_wp04() {
    let n = "system_damage_illegal_zero_reference_no_tx_advance_wp04";
    let (fx, store) = Fx::new();
    let r0 = store
        .append_events(&fx.creds.p, "k-0", &[tagged("base")])
        .unwrap();
    let head = store.status().unwrap().tx_head;
    for (variant, e) in [
        (
            "corrects_zero",
            Entry {
                corrects: Some(0),
                ..tagged("bad")
            },
        ),
        (
            "causes_zero",
            Entry {
                causes: vec![0],
                ..tagged("bad")
            },
        ),
    ] {
        assert_eq!(
            store
                .append_events(&fx.creds.p, &format!("k-{variant}"), &[e])
                .err(),
            Some(Error::Invalid),
            "{n}/{variant}: rejected"
        );
        assert_eq!(
            store.status().unwrap().tx_head,
            head,
            "{n}/{variant}: no tx advance"
        );
    }
    assert_eq!(
        fetch_links(n, &fx.p(&store)).len(),
        1,
        "{n}: no member added"
    );
    // Legal control referencing a real event commits at head+1.
    let ok = store
        .append_events(
            &fx.creds.p,
            "k-ok",
            &[Entry {
                corrects: Some(r0.event_seq),
                ..tagged("fix")
            }],
        )
        .unwrap();
    assert_eq!(
        (ok.tx_seq, store.status().unwrap().tx_head),
        (head + 1, head + 1),
        "{n}: legal control"
    );
}
